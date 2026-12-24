//! `:sort` and `:uniq`: the argument, the per-line keys and the rewrite of the range.
use super::{
    arguments::check_nextcmd_offset,
    ex_cmds_retired::{ExCmdsRuntimeState, printing_native},
    line_editing::{Extent, append_line, delete_line, save_range, splice_marks},
    operations::cursor,
    printing::compare_text,
    ranges::live_buffer,
};
use crate::{
    regex::Match,
    storage::memline::native::with_buf_line,
    text::{
        reovim_text_skiptobin, reovim_text_skiptodigit, reovim_text_skiptohex,
        reovim_text_skipwhite, reovim_text_str2nr,
    },
};
use core::{
    cell::RefCell,
    ffi::{CStr, c_void},
    ops::Range,
    ptr,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
};
use reovim_features::ex_command::ExCommand;
use std::ffi::CString;

fn compare_number_keys(left: NumberKey, right: NumberKey) -> i32 {
    if left.present != right.present {
        if left.present { 1 } else { -1 }
    } else if left.value == right.value {
        0
    } else if left.value > right.value {
        1
    } else {
        -1
    }
}

fn compare_float_keys(left: f64, right: f64) -> i32 {
    if left == right {
        0
    } else if left > right {
        1
    } else {
        -1
    }
}

fn compare_sort_tiebreak(result: i32, left_line: i32, right_line: i32) -> i32 {
    if result == 0 {
        left_line - right_line
    } else {
        result
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SortFlagAction {
    Whitespace,
    IgnoreCase,
    Locale,
    PatternMatch,
    Numeric,
    Float,
    Binary,
    Octal,
    Hex,
    Unique,
    Comment,
    Other,
}

fn classify_sort_flag(b: u8) -> SortFlagAction {
    match b {
        b' ' | b'\t' => SortFlagAction::Whitespace,
        b'i' => SortFlagAction::IgnoreCase,
        b'l' => SortFlagAction::Locale,
        b'r' => SortFlagAction::PatternMatch,
        b'n' => SortFlagAction::Numeric,
        b'f' => SortFlagAction::Float,
        b'b' => SortFlagAction::Binary,
        b'o' => SortFlagAction::Octal,
        b'x' => SortFlagAction::Hex,
        b'u' => SortFlagAction::Unique,
        b'"' => SortFlagAction::Comment,
        _ => SortFlagAction::Other,
    }
}

fn sort_source_index(i: usize, count: usize, reverse: bool) -> usize {
    if reverse { count - i - 1 } else { i }
}

#[derive(Clone, Copy)]
struct NumberKey {
    value: i64,
    present: bool,
}

/// What a line is sorted by.
#[derive(Clone, Copy)]
enum SortKey {
    /// The bytes of the line to compare as text.
    Text {
        start: usize,
        end: usize,
    },
    Number(NumberKey),
    Float(f64),
}

#[derive(Clone, Copy)]
struct SortRecord {
    line: i32,
    key: SortKey,
}

/// How `:sort` reads a line's key. `Number` holds the `STR2NR_*` flags.
#[derive(Clone, Copy, PartialEq, Eq)]
enum KeyKind {
    Text,
    Number(i32),
    Float,
}

const IDS: [i32; 8] = [1, 2, 4, 128, 1, 0, 1, 5];

/// Set when CTRL-C arrives while `qsort` runs: the remaining comparisons then return at once.
static SORT_ABORT: AtomicBool = AtomicBool::new(false);

std::thread_local! {
    /// The two text keys `qsort` is comparing, each ending in a NUL.
    static COMPARED: RefCell<[Vec<u8>; 2]> = const { RefCell::new([Vec::new(), Vec::new()]) };
}

use super::ex_cmds_retired::{fast_breakcheck, last_search_pat, mark_adjust, strtod, vim_regfree};

/// The compiled pattern of `:sort /pat/` or `:uniq /pat/`.
struct KeyPattern(Match);

impl KeyPattern {
    /// Compiles `source`, or reports why it is not a pattern.
    fn compile(source: &CStr) -> Option<Self> {
        // SAFETY: `source` is NUL-terminated and only read.
        let prog =
            unsafe { crate::regex::reovim_vim_regcomp(source.as_ptr().cast_mut().cast(), IDS[4]) };
        let ignore_case = reovim_base::option_values::IGNORECASE.get();
        (!prog.is_null()).then(|| Self(Match::for_prog(prog, ignore_case)))
    }

    /// The first match in `line`.
    fn find(&mut self, line: &CStr) -> Option<Range<usize>> {
        let text = line.as_ptr().cast_mut().cast::<u8>();
        // SAFETY: `self` owns the live program and `line` is NUL-terminated.
        unsafe { crate::regex::reovim_vim_regexec_string(&raw mut self.0, text, 0, false) }.then(
            || self.0.start[0] as usize - text as usize..self.0.end[0] as usize - text as usize,
        )
    }
}

impl Drop for KeyPattern {
    fn drop(&mut self) {
        // SAFETY: The program came from `reovim_vim_regcomp` and is freed only here.
        unsafe { vim_regfree(self.0.prog.cast()) }
    }
}

/// The pattern part of the argument: which piece of a line is its key.
#[derive(Default)]
struct KeySpan {
    pattern: Option<KeyPattern>,
    /// `r`: the key is the match itself, not the text after it.
    match_only: bool,
}

impl KeySpan {
    /// The key's bytes in `line`; empty at the start when the pattern does not match.
    fn of(&mut self, line: &CStr) -> Range<usize> {
        let len = line.count_bytes();
        match &mut self.pattern {
            None => 0..len,
            Some(pattern) => match pattern.find(line) {
                None => 0..0,
                Some(found) if self.match_only => found,
                Some(found) => found.end..len,
            },
        }
    }
}

fn sort_error(message: &CStr) {
    crate::message::emsg_cstr(message);
}

/// Compiles the pattern in `text`, which starts with its delimiter. Returns it with the offset of
/// the closing delimiter, or `None` after reporting an error.
fn read_key_pattern(text: &[u8]) -> Option<(KeyPattern, usize)> {
    let (&delimiter, rest) = text.split_first()?;
    let len = crate::regex::split_pattern(rest, delimiter, true).end;
    if len == rest.len() {
        let message = b"E654: Missing delimiter after search pattern: ";
        crate::message::emsg_bytes(&[message, rest].concat());
        return None;
    }
    let pattern = if len == 0 {
        // SAFETY: The last search pattern is null or NUL-terminated, and compiling it does not
        // replace it.
        let last = unsafe {
            let last = last_search_pat();
            (!last.is_null()).then(|| CStr::from_ptr(last.cast()))
        };
        let Some(last) = last else {
            sort_error(c"E35: No previous regular expression");
            return None;
        };
        KeyPattern::compile(last)
    } else {
        KeyPattern::compile(&CString::new(&rest[..len]).ok()?)
    };
    Some((pattern?, len + 1))
}

/// Walks the argument of `:sort` or `:uniq`. `flag` takes a flag byte and returns whether it knows
/// it. `may_continue` lets a `|` start the next command. Returns `None` after reporting an error.
fn read_key_pattern_and_flags(
    e: &mut ExCommand<'_>,
    may_continue: bool,
    mut flag: impl FnMut(SortFlagAction) -> bool,
) -> Option<Option<KeyPattern>> {
    let text = e.arg().to_vec();
    let mut pattern = None;
    let mut at = 0;
    while let Some(&byte) = text.get(at) {
        let rest = &text[at..];
        match classify_sort_flag(byte) {
            SortFlagAction::Whitespace => {}
            SortFlagAction::Comment => break,
            action if flag(action) => {}
            _ => {
                if may_continue && let Some(next) = check_nextcmd_offset(rest) {
                    e.set_next_in_arg(Some(at + next));
                    break;
                }
                if byte.is_ascii_alphabetic() || pattern.is_some() {
                    super::services::emsg_with_arg(b"E475: Invalid argument: ", rest, b"");
                    return None;
                }
                let (compiled, close) = read_key_pattern(rest)?;
                pattern = Some(compiled);
                at += close;
            }
        }
        at += 1;
    }
    Some(pattern)
}

/// Copies line `lnum` and its NUL into `into`: the next access to the buffer may move the line.
fn copy_line(lnum: i32, into: &mut Vec<u8>) -> &CStr {
    with_buf_line(live_buffer(), lnum, |line| set_text(into, line));
    CStr::from_bytes_until_nul(into).expect("set_text adds the NUL")
}

/// Makes `into` hold `bytes` and a NUL.
fn set_text(into: &mut Vec<u8>, bytes: &[u8]) {
    into.clear();
    into.extend_from_slice(bytes);
    into.push(0);
}

fn terminated(text: &[u8]) -> &CStr {
    CStr::from_bytes_until_nul(text).unwrap_or(c"")
}

/// Reads the number or float `:sort` finds in `text`.
fn value_key(text: &CStr, kind: KeyKind) -> SortKey {
    let begin = text.as_ptr().cast_mut().cast::<u8>();
    // SAFETY: Every scan starts in `text` and stops at its NUL; `value` outlives the call.
    unsafe {
        let KeyKind::Number(format) = kind else {
            let mut at = reovim_text_skipwhite(begin);
            if *at == b'+' {
                at = reovim_text_skipwhite(at.add(1));
            }
            return SortKey::Float(if *at == 0 {
                -f64::MAX
            } else {
                strtod(at, ptr::null_mut())
            });
        };
        let mut at = if format & IDS[2] != 0 {
            reovim_text_skiptohex(begin)
        } else if format & IDS[0] != 0 {
            reovim_text_skiptobin(begin)
        } else {
            reovim_text_skiptodigit(begin)
        };
        if at > begin && *at.sub(1) == b'-' {
            at = at.sub(1);
        }
        let present = *at != 0;
        let mut value = 0;
        if present {
            reovim_text_str2nr(
                at,
                ptr::null_mut(),
                ptr::null_mut(),
                format,
                &raw mut value,
                ptr::null_mut(),
                0,
                false,
                ptr::null_mut(),
            );
        }
        SortKey::Number(NumberKey { value, present })
    }
}

/// Orders two records by key, then by line.
fn compare_records(left: &SortRecord, right: &SortRecord) -> i32 {
    if SORT_ABORT.load(Relaxed) {
        return 0;
    }
    fast_breakcheck();
    if reovim_base::editor_globals::got_int() {
        SORT_ABORT.store(true, Relaxed);
    }
    let result = match (left.key, right.key) {
        (SortKey::Number(l), SortKey::Number(r)) => compare_number_keys(l, r),
        (SortKey::Float(l), SortKey::Float(r)) => compare_float_keys(l, r),
        _ => COMPARED.with_borrow_mut(|[l, r]| compare_text(copy_key(left, l), copy_key(right, r))),
    };
    compare_sort_tiebreak(result, left.line, right.line)
}

/// Copies the text key of `record` into `into`.
fn copy_key<'a>(record: &SortRecord, into: &'a mut Vec<u8>) -> &'a CStr {
    copy_line(record.line, into);
    if let SortKey::Text { start, end } = record.key {
        into.truncate(end);
        into.drain(..start);
        into.push(0);
    }
    terminated(into)
}

unsafe extern "C" fn compare_records_qsort(a: *const c_void, b: *const c_void) -> i32 {
    // SAFETY: `qsort` passes pointers to two elements of the record array.
    let (a, b) = unsafe { (&*a.cast::<SortRecord>(), &*b.cast::<SortRecord>()) };
    compare_records(a, b)
}

/// Redraws after the range lost `deleted` lines and puts the cursor on its first line.
fn finish_range(first: i32, last: i32, deleted: i32, changed: bool) {
    // SAFETY: The current buffer and window are live; the line numbers are those of the range.
    unsafe {
        if changed {
            crate::storage::change::views::changed_lines(
                super::ranges::cur_buffer(),
                first,
                0,
                last + 1,
                -deleted,
                true,
            );
        }
        (*cursor()).line = first;
        crate::command::ex_docmd_retired::beginline(IDS[7]);
    }
}

pub(crate) fn reovim_ex_sort(e: &mut ExCommand<'_>) {
    if e.line2 <= e.line1 || !save_range(e.line1, e.line2) {
        return;
    }
    ExCmdsRuntimeState::reset_sort_mode();
    sort_range(e);
    if reovim_base::editor_globals::got_int() {
        sort_error(reovim_base::errors::E_INTERR);
    }
}

/// Runs `:sort` once undo is saved. Returns early, with the range as it was, on an error or CTRL-C.
fn sort_range(e: &mut ExCommand<'_>) -> Option<()> {
    let interrupted = reovim_base::editor_globals::got_int;
    let mut span = KeySpan::default();
    let mut unique = false;
    let mut kind = KeyKind::Text;
    let mut numeric_format = 0;
    let mut formats = 0;
    span.pattern = read_key_pattern_and_flags(e, true, |action| {
        match action {
            SortFlagAction::IgnoreCase => ExCmdsRuntimeState::set_sort_ignore_case(),
            SortFlagAction::Locale => ExCmdsRuntimeState::set_sort_locale(),
            SortFlagAction::PatternMatch => span.match_only = true,
            SortFlagAction::Unique => unique = true,
            SortFlagAction::Numeric => kind = KeyKind::Number(0),
            SortFlagAction::Float => kind = KeyKind::Float,
            SortFlagAction::Binary => numeric_format = IDS[0] | IDS[3],
            SortFlagAction::Octal => numeric_format = IDS[1] | IDS[3],
            SortFlagAction::Hex => numeric_format = IDS[2] | IDS[3],
            _ => return false,
        }
        formats += i32::from(matches!(
            action,
            SortFlagAction::Numeric
                | SortFlagAction::Float
                | SortFlagAction::Binary
                | SortFlagAction::Octal
                | SortFlagAction::Hex
        ));
        true
    })?;
    if formats > 1 {
        sort_error(c"E474: Invalid argument");
        return None;
    }
    if numeric_format != 0 {
        kind = KeyKind::Number(numeric_format);
    }

    let (first, last) = (e.line1, e.line2);
    let count = (last - first + 1) as usize;
    let mut text = Vec::new();
    let mut records = Vec::with_capacity(count);
    for line in first..=last {
        let bytes = span.of(copy_line(line, &mut text));
        let key = if kind == KeyKind::Text {
            SortKey::Text {
                start: bytes.start,
                end: bytes.end,
            }
        } else {
            text[bytes.end] = 0;
            value_key(terminated(&text[bytes.start..]), kind)
        };
        records.push(SortRecord { line, key });
        if span.pattern.is_some() {
            fast_breakcheck();
        }
        if interrupted() {
            return None;
        }
    }

    SORT_ABORT.store(false, Relaxed);
    // `qsort` rather than a slice sort: keys such as NaN and an interrupted run have no total
    // order, which `qsort` accepts and `sort_by` may answer with a panic.
    // SAFETY: `records` holds `count` elements of the size and type the comparison expects.
    unsafe {
        crate::ffi::libc_ext::qsort(
            records.as_mut_ptr().cast(),
            count,
            size_of::<SortRecord>(),
            compare_records_qsort,
        );
    }
    if SORT_ABORT.load(Relaxed) {
        return None;
    }

    let mut changed = false;
    let (mut old_bytes, mut new_bytes) = (0isize, 0isize);
    let mut target = last;
    let mut previous = Vec::new();
    let mut complete = true;
    for i in 0..count {
        let source = records[sort_source_index(i, count, e.forceit != 0)].line;
        changed |= source + count as i32 - 1 != target;
        let line = copy_line(source, &mut text);
        let bytes = line.count_bytes() as isize + 1;
        old_bytes += bytes;
        if !unique || i == 0 || compare_text(line, terminated(&previous)) != 0 {
            let appended = append_line(target, line);
            target += 1;
            if !appended {
                complete = false;
                break;
            }
            new_bytes += bytes;
            core::mem::swap(&mut text, &mut previous);
        }
        fast_breakcheck();
        if interrupted() {
            return None;
        }
    }
    let removed = if complete { count as i32 } else { 0 };
    for _ in 0..removed {
        delete_line(first);
    }
    let deleted = removed - (target - last);
    if deleted > 0 {
        mark_adjust(last - deleted, last, i32::MAX, -deleted, IDS[5]);
        crate::message::msgmore_safe(-deleted);
    } else if deleted < 0 {
        mark_adjust(last, i32::MAX, -deleted, 0, IDS[5]);
    }
    let changed = changed || deleted != 0;
    if changed {
        let extent = |lines, bytes| Extent {
            lines,
            columns: 0,
            bytes,
        };
        splice_marks(
            (first - 1, 0),
            extent(removed, old_bytes),
            extent(target - last, new_bytes),
        );
    }
    finish_range(first, last, deleted, changed);
    Some(())
}

pub(crate) fn reovim_ex_uniq(e: &mut ExCommand<'_>) {
    if e.line2 <= e.line1 || !save_range(e.line1, e.line2) {
        return;
    }
    ExCmdsRuntimeState::reset_sort_mode();
    uniq_range(e);
    if reovim_base::editor_globals::got_int() {
        sort_error(reovim_base::errors::E_INTERR);
    }
}

/// Runs `:uniq` once undo is saved. Returns early on an error or CTRL-C.
fn uniq_range(e: &mut ExCommand<'_>) -> Option<()> {
    let duplicates = e.forceit != 0;
    let mut span = KeySpan::default();
    let mut unique = false;
    let may_continue = e.nextcmd.is_null();
    span.pattern = read_key_pattern_and_flags(e, may_continue, |action| {
        match action {
            SortFlagAction::IgnoreCase => ExCmdsRuntimeState::set_sort_ignore_case(),
            SortFlagAction::Locale => ExCmdsRuntimeState::set_sort_locale(),
            SortFlagAction::PatternMatch => span.match_only = true,
            SortFlagAction::Unique => unique = !duplicates,
            _ => return false,
        }
        true
    })?;
    if reovim_base::editor_globals::got_int() {
        return None;
    }

    let (first, last) = (e.line1, e.line2);
    let mut count = last - first + 1;
    let exact = !printing_native::locale_sort() && !printing_native::ignore_case_sort();
    let mut text = Vec::new();
    let mut previous = Vec::new();
    let mut continuing = false;
    let mut next_unmatched = false;
    let mut deleted = 0;
    let mut done = first - 1;
    let mut i = 0;
    while i < count {
        let line = first + i;
        let equal = with_buf_line(live_buffer(), line, |bytes| {
            let found = if span.pattern.is_some() {
                set_text(&mut text, bytes);
                span.of(terminated(&text))
            } else {
                0..bytes.len()
            };
            // An empty key at the start of the line stands for the whole line.
            let end = if found.end > 0 {
                found.end
            } else {
                bytes.len()
            };
            let key = &bytes[found.start..end];
            let same = if exact {
                previous.strip_suffix(b"\0") == Some(key)
            } else {
                set_text(&mut text, key);
                compare_text(terminated(&text), terminated(&previous)) == 0
            };
            let equal = same && i > 0 && !next_unmatched;
            if !equal {
                set_text(&mut previous, key);
            }
            equal
        });
        next_unmatched = false;
        let mut remove = 0;
        if equal {
            if duplicates {
                done = line - 1;
                remove = line;
            } else if unique {
                remove = if continuing { line } else { line - 1 };
            } else {
                remove = line;
            }
            continuing = true;
        } else {
            if duplicates {
                if i > 0 && !continuing && line - 1 > done {
                    remove = line - 1;
                    next_unmatched = true;
                } else if i >= count - 1 {
                    remove = line;
                }
            } else if unique && i == 0 && continuing {
                remove = line;
            }
            continuing = false;
        }
        if remove > 0 {
            delete_line(remove);
            i -= line - remove + 1;
            count -= 1;
            deleted += 1;
        }
        fast_breakcheck();
        if reovim_base::editor_globals::got_int() {
            return None;
        }
        i += 1;
    }
    let changed = deleted > 0;
    mark_adjust(
        last - deleted,
        last,
        i32::MAX,
        -deleted,
        IDS[if changed { 6 } else { 5 }],
    );
    crate::message::msgmore_safe(-deleted);
    finish_range(first, last, deleted, changed);
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::cmp::Ordering;

    #[test]
    fn compare_number_keys_orders_absent_before_present_and_compares_values() {
        let absent = NumberKey {
            value: 100,
            present: false,
        };
        let neg = NumberKey {
            value: -5,
            present: true,
        };
        let pos = NumberKey {
            value: 10,
            present: true,
        };
        assert_eq!(compare_number_keys(absent, absent), 0);
        assert_eq!(compare_number_keys(absent, neg), -1);
        assert_eq!(compare_number_keys(neg, absent), 1);
        assert_eq!(compare_number_keys(neg, pos), -1);
        assert_eq!(compare_number_keys(pos, neg), 1);
        assert_eq!(compare_number_keys(pos, pos), 0);
    }

    #[test]
    fn compare_float_keys_handles_ordered_values_and_equal() {
        assert_eq!(compare_float_keys(-1.5, 2.25), -1);
        assert_eq!(compare_float_keys(2.25, -1.5), 1);
        assert_eq!(compare_float_keys(0.0, -0.0), 0);
        assert_eq!(compare_float_keys(-f64::MAX, 0.0), -1);
    }

    #[test]
    fn compare_sort_tiebreak_preserves_line_order_on_ties() {
        assert_eq!(compare_sort_tiebreak(0, 3, 7), -4);
        assert_eq!(compare_sort_tiebreak(0, 10, 2), 8);
        assert_eq!(compare_sort_tiebreak(-1, 10, 2), -1);
        assert_eq!(compare_sort_tiebreak(1, 2, 10), 1);
    }

    #[test]
    fn classify_sort_flag_maps_all_known_flags_and_other() {
        assert_eq!(classify_sort_flag(b' '), SortFlagAction::Whitespace);
        assert_eq!(classify_sort_flag(b'\t'), SortFlagAction::Whitespace);
        assert_eq!(classify_sort_flag(b'i'), SortFlagAction::IgnoreCase);
        assert_eq!(classify_sort_flag(b'l'), SortFlagAction::Locale);
        assert_eq!(classify_sort_flag(b'r'), SortFlagAction::PatternMatch);
        assert_eq!(classify_sort_flag(b'n'), SortFlagAction::Numeric);
        assert_eq!(classify_sort_flag(b'f'), SortFlagAction::Float);
        assert_eq!(classify_sort_flag(b'b'), SortFlagAction::Binary);
        assert_eq!(classify_sort_flag(b'o'), SortFlagAction::Octal);
        assert_eq!(classify_sort_flag(b'x'), SortFlagAction::Hex);
        assert_eq!(classify_sort_flag(b'u'), SortFlagAction::Unique);
        assert_eq!(classify_sort_flag(b'"'), SortFlagAction::Comment);
        assert_eq!(classify_sort_flag(b'/'), SortFlagAction::Other);
    }

    #[test]
    fn sort_source_index_handles_forward_and_reverse() {
        assert_eq!(sort_source_index(0, 5, false), 0);
        assert_eq!(sort_source_index(4, 5, false), 4);
        assert_eq!(sort_source_index(0, 5, true), 4);
        assert_eq!(sort_source_index(4, 5, true), 0);
    }

    #[test]
    fn sort_unstable_by_handles_mid_sort_abort_without_panicking() {
        let mut items: Vec<i32> = (0..64).rev().collect();
        let mut calls = 0usize;
        items.sort_unstable_by(|a, b| {
            calls += 1;
            if calls > 10 {
                Ordering::Equal
            } else {
                a.cmp(b)
            }
        });
        assert_eq!(items.len(), 64);
    }
}
