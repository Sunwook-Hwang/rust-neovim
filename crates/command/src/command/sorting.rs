//! Sorting and adjacent duplicate removal keep Native line ownership and interrupted cleanup order.
use super::{
    arguments::reovim_cmd_check_nextcmd,
    ex_cmds_retired::{sort_ic_ptr, sort_lc_ptr},
    operations::cursor,
    printing::reovim_sort_string_compare,
    ranges::Exarg,
};
use crate::{
    allocation::{reovim_xfree, reovim_xmalloc},
    garray::string_len,
    regex::{Match, Prog},
    text::{
        reovim_text_skiptobin, reovim_text_skiptodigit, reovim_text_skiptohex,
        reovim_text_skipwhite, reovim_text_str2nr,
    },
};
use core::{mem, ptr};
use reovim_base::SyncCell;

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

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LineKey {
    pub start: i64,
    pub end: i64,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct NumberKey {
    pub value: i64,
    pub present: bool,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union SortKey {
    pub line: LineKey,
    pub number: NumberKey,
    pub float: f64,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SortRecord {
    pub line: i32,
    pub key: SortKey,
}

const IDS: [i32; 8] = [1, 2, 4, 128, 1, 0, 1, 5];

static SORTBUF1: SyncCell<*mut u8> = SyncCell::new(ptr::null_mut());
static SORTBUF2: SyncCell<*mut u8> = SyncCell::new(ptr::null_mut());
static SORT_NR: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
static SORT_RX: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
static SORT_FLT: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
static SORT_ABORT: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

use super::ex_cmds_retired::{fast_breakcheck, last_search_pat, mark_adjust, strtod, vim_regfree};

fn reset() {
    // SAFETY: Single-threaded editor runtime; sort option globals are valid.
    unsafe {
        SORT_ABORT.store(false, core::sync::atomic::Ordering::Relaxed);
        *sort_lc_ptr() = false;
        *sort_ic_ptr() = false;
        SORT_NR.store(false, core::sync::atomic::Ordering::Relaxed);
        SORT_RX.store(false, core::sync::atomic::Ordering::Relaxed);
        SORT_FLT.store(false, core::sync::atomic::Ordering::Relaxed);
    }
}

fn bounds(line: *mut u8, len: i32, m: *mut Match) -> (i32, i32) {
    // SAFETY: `line` is a NUL-terminated buffer line and `m` is a valid `Match`.
    unsafe {
        let mut start = 0;
        let mut end = len;
        if !(*m).prog.is_null() {
            if crate::regex::reovim_vim_regexec_string(m, line, 0, false) {
                if SORT_RX.load(core::sync::atomic::Ordering::Relaxed) {
                    start = (*m).start[0].offset_from(line) as i32;
                    end = (*m).end[0].offset_from(line) as i32;
                } else {
                    start = (*m).end[0].offset_from(line) as i32;
                }
            } else {
                end = 0;
            }
        }
        (start, end)
    }
}

fn sort_error(kind: i32, text: *const u8) {
    // SAFETY: Static format strings are NUL-terminated; `text` is valid when required by `kind`.
    unsafe {
        match kind {
            0 => {
                crate::message::emsg(c"E35: No previous regular expression".as_ptr().cast());
            }
            1 => {
                crate::message::semsg_fmt(
                    c"E475: Invalid argument: %s".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(text)],
                );
            }
            2 => {
                crate::message::emsg(c"E474: Invalid argument".as_ptr().cast());
            }
            _ => {
                crate::message::emsg((&raw const crate::startup::globals_retired::e_interr).cast());
            }
        }
    }
}

/// # Safety
/// Records contain the key variant selected by Native sort flags; line buffers are allocated for the longest key plus NUL.
pub(crate) unsafe extern "C-unwind" fn reovim_sort_records_compare(
    a: *const SortRecord,
    b: *const SortRecord,
) -> i32 {
    // SAFETY: `a` and `b` point to initialized `SortRecord` values matching the active sort mode; `SORTBUF1`/`SORTBUF2` hold the longest key plus NUL.
    unsafe {
        let left = *a;
        let right = *b;
        if SORT_ABORT.load(core::sync::atomic::Ordering::Relaxed) {
            return 0;
        }
        fast_breakcheck();
        if *super::ex_cmds_retired::printing_native::interrupted() {
            SORT_ABORT.store(true, core::sync::atomic::Ordering::Relaxed);
        }
        let result = if SORT_NR.load(core::sync::atomic::Ordering::Relaxed) {
            compare_number_keys(left.key.number, right.key.number)
        } else if SORT_FLT.load(core::sync::atomic::Ordering::Relaxed) {
            compare_float_keys(left.key.float, right.key.float)
        } else {
            let l = left.key.line;
            let r = right.key.line;
            let line = crate::storage::memline::reovim_ml_get(left.line);
            ptr::copy_nonoverlapping(
                line.add(l.start as usize),
                *SORTBUF1.get(),
                (l.end - l.start + 1) as usize,
            );
            *(*SORTBUF1.get()).add((l.end - l.start) as usize) = 0;
            let line = crate::storage::memline::reovim_ml_get(right.line);
            ptr::copy_nonoverlapping(
                line.add(r.start as usize),
                *SORTBUF2.get(),
                (r.end - r.start + 1) as usize,
            );
            *(*SORTBUF2.get()).add((r.end - r.start) as usize) = 0;
            reovim_sort_string_compare((*SORTBUF1.get()).cast(), (*SORTBUF2.get()).cast())
        };
        compare_sort_tiebreak(result, left.line, right.line)
    }
}

/// # Safety
/// Exarg range is validated; Native regex/line/undo callbacks retain the original mutation and allocation contracts.
pub(crate) extern "C-unwind" fn reovim_ex_sort(e: *mut Exarg) {
    // SAFETY: `e` is a valid Exarg with validated line range; sort records and line buffers are freed before returning.
    unsafe {
        let mut count = ((*e).line2 - (*e).line1) as usize + 1;
        if count <= 1
            || crate::storage::undo::reovim_undo_save_current((*e).line1 - 1, (*e).line2 + 1) == 0
        {
            return;
        }
        *SORTBUF1.get() = ptr::null_mut();
        *SORTBUF2.get() = ptr::null_mut();
        let mut storage = mem::MaybeUninit::<Match>::uninit();
        let regexp = storage.as_mut_ptr();
        ptr::addr_of_mut!((*regexp).prog).write(ptr::null_mut());
        let records = reovim_xmalloc(count * mem::size_of::<SortRecord>()).cast::<SortRecord>();
        reset();
        let mut maximum = 0;
        let mut unique = false;
        let mut numeric_format = 0;
        let mut formats = 0;
        let mut changed = false;
        'sort: {
            let mut arg = (*e).arg;
            while *arg != 0 {
                match classify_sort_flag(*arg) {
                    SortFlagAction::Whitespace => {}
                    SortFlagAction::IgnoreCase => *sort_ic_ptr() = true,
                    SortFlagAction::Locale => *sort_lc_ptr() = true,
                    SortFlagAction::PatternMatch => {
                        SORT_RX.store(true, core::sync::atomic::Ordering::Relaxed)
                    }
                    SortFlagAction::Numeric => {
                        SORT_NR.store(true, core::sync::atomic::Ordering::Relaxed);
                        formats += 1;
                    }
                    SortFlagAction::Float => {
                        SORT_FLT.store(true, core::sync::atomic::Ordering::Relaxed);
                        formats += 1;
                    }
                    SortFlagAction::Binary => {
                        numeric_format = IDS[0] | IDS[3];
                        formats += 1;
                    }
                    SortFlagAction::Octal => {
                        numeric_format = IDS[1] | IDS[3];
                        formats += 1;
                    }
                    SortFlagAction::Hex => {
                        numeric_format = IDS[2] | IDS[3];
                        formats += 1;
                    }
                    SortFlagAction::Unique => unique = true,
                    SortFlagAction::Comment => break,
                    SortFlagAction::Other => {
                        let next = reovim_cmd_check_nextcmd(arg);
                        if !next.is_null() {
                            (*e).nextcmd = reovim_cmd_check_nextcmd(arg);
                            break;
                        }
                        if !(*arg).is_ascii_alphabetic() && (*regexp).prog.is_null() {
                            let end = crate::regex::reovim_skip_regexp_err(
                                arg.add(1),
                                i32::from(*arg as i8),
                                1,
                            );
                            if end.is_null() {
                                break 'sort;
                            }
                            *end = 0;
                            let source = if end == arg.add(1) {
                                if last_search_pat().is_null() {
                                    sort_error(0, ptr::null());
                                    break 'sort;
                                }
                                last_search_pat()
                            } else {
                                arg.add(1)
                            };
                            ptr::addr_of_mut!((*regexp).prog)
                                .write(crate::regex::reovim_vim_regcomp(source, IDS[4]));
                            if (*regexp).prog.is_null() {
                                break 'sort;
                            }
                            arg = end;
                            ptr::addr_of_mut!((*regexp).ic).write(
                                (*crate::startup::globals_retired::p_ic
                                    .get()
                                    .cast_const()
                                    .cast::<i32>())
                                    != 0,
                            );
                        } else {
                            sort_error(1, arg);
                            break 'sort;
                        }
                    }
                }
                arg = arg.add(1);
            }
            if formats > 1 {
                sort_error(2, ptr::null());
                break 'sort;
            }
            if numeric_format != 0 {
                SORT_NR.store(true, core::sync::atomic::Ordering::Relaxed);
            }
            let mut line = (*e).line1;
            while line <= (*e).line2 {
                let mut text = crate::storage::memline::reovim_ml_get(line);
                let len = crate::storage::memline::reovim_ml_length(line);
                maximum = maximum.max(len);
                let (start, end) = bounds(text, len, regexp);
                let record = records.add((line - (*e).line1) as usize);
                if SORT_NR.load(core::sync::atomic::Ordering::Relaxed)
                    || SORT_FLT.load(core::sync::atomic::Ordering::Relaxed)
                {
                    let terminator = text.add(end as usize);
                    let saved = *terminator;
                    *terminator = 0;
                    let begin = text.add(start as usize);
                    if SORT_NR.load(core::sync::atomic::Ordering::Relaxed) {
                        text = if numeric_format & IDS[2] != 0 {
                            reovim_text_skiptohex(begin)
                        } else if numeric_format & IDS[0] != 0 {
                            reovim_text_skiptobin(begin)
                        } else {
                            reovim_text_skiptodigit(begin)
                        };
                        if text > begin && *text.sub(1) == b'-' {
                            text = text.sub(1);
                        }
                        let present = *text != 0;
                        let value = ptr::addr_of_mut!((*record).key.number.value);
                        ptr::addr_of_mut!((*record).key.number.present).write(present);
                        if !present {
                            value.write(0);
                        } else {
                            reovim_text_str2nr(
                                text,
                                ptr::null_mut(),
                                ptr::null_mut(),
                                numeric_format,
                                value,
                                ptr::null_mut(),
                                0,
                                false,
                                ptr::null_mut(),
                            );
                        }
                    } else {
                        text = reovim_text_skipwhite(begin);
                        if *text == b'+' {
                            text = reovim_text_skipwhite(text.add(1));
                        }
                        ptr::addr_of_mut!((*record).key.float).write(if *text == 0 {
                            -f64::MAX
                        } else {
                            strtod(text, ptr::null_mut())
                        });
                    }
                    *terminator = saved;
                } else {
                    ptr::addr_of_mut!((*record).key.line).write(LineKey {
                        start: i64::from(start),
                        end: i64::from(end),
                    });
                }
                ptr::addr_of_mut!((*record).line).write(line);
                if !(*regexp).prog.is_null() {
                    fast_breakcheck();
                }
                if *super::ex_cmds_retired::printing_native::interrupted() {
                    break 'sort;
                }
                line += 1;
            }
            *SORTBUF1.get() = reovim_xmalloc(maximum as usize + 1).cast::<u8>();
            *SORTBUF2.get() = reovim_xmalloc(maximum as usize + 1).cast::<u8>();
            unsafe extern "C" fn sort_records_qsort_cmp(
                a: *const core::ffi::c_void,
                b: *const core::ffi::c_void,
            ) -> i32 {
                // SAFETY: `qsort` passes valid pointers into the `records` array of `SortRecord`.
                unsafe {
                    reovim_sort_records_compare(a.cast::<SortRecord>(), b.cast::<SortRecord>())
                }
            }
            crate::ffi::libc_ext::qsort(
                records.cast(),
                count,
                size_of::<SortRecord>(),
                sort_records_qsort_cmp,
            );
            if SORT_ABORT.load(core::sync::atomic::Ordering::Relaxed) {
                break 'sort;
            }
            let mut old_bytes = 0isize;
            let mut new_bytes = 0isize;
            let mut line = (*e).line2;
            let mut i = 0;
            while i < count {
                let source = (*records.add(sort_source_index(i, count, (*e).forceit != 0))).line;
                if source + count as i32 - 1 != line {
                    changed = true;
                }
                let text = crate::storage::memline::reovim_ml_get(source);
                let bytes = (crate::storage::memline::reovim_ml_length(source) + 1) as isize;
                old_bytes = old_bytes.wrapping_add(bytes);
                if !unique
                    || i == 0
                    || reovim_sort_string_compare(text.cast(), (*SORTBUF1.get()).cast()) != 0
                {
                    ptr::copy_nonoverlapping(text, *SORTBUF1.get(), string_len(text) + 1);
                    let target = line;
                    line += 1;
                    if crate::storage::memline::reovim_ml_append_current(
                        target,
                        *SORTBUF1.get(),
                        0,
                        0,
                    ) == 0
                    {
                        break;
                    }
                    new_bytes = new_bytes.wrapping_add(bytes);
                }
                fast_breakcheck();
                if *super::ex_cmds_retired::printing_native::interrupted() {
                    break 'sort;
                }
                i += 1;
            }
            if i == count {
                for _ in 0..count {
                    crate::storage::memline::reovim_ml_delete_current((*e).line1, 0);
                }
            } else {
                count = 0;
            }
            let deleted = count as i32 - (line - (*e).line2);
            if deleted > 0 {
                mark_adjust((*e).line2 - deleted, (*e).line2, i32::MAX, -deleted, IDS[5]);
                crate::message::reovim_msgmore(-deleted);
            } else if deleted < 0 {
                mark_adjust((*e).line2, i32::MAX, -deleted, 0, IDS[5]);
            }
            if changed || deleted != 0 {
                crate::upcalls_l4_display::reovim_upcall_l4d_em_splice(
                    *super::ranges::buffer(),
                    (*e).line1 - 1,
                    0,
                    count as i32,
                    0,
                    old_bytes,
                    line - (*e).line2,
                    0,
                    new_bytes,
                    IDS[6],
                );
                crate::storage::change::views::changed_lines(
                    *super::ranges::buffer(),
                    (*e).line1,
                    0,
                    (*e).line2 + 1,
                    -deleted,
                    true,
                );
            }
            (*cursor()).line = (*e).line1;
            crate::command::ex_docmd_retired::beginline(IDS[7]);
        }
        reovim_xfree(records.cast());
        reovim_xfree((*SORTBUF1.get()).cast());
        reovim_xfree((*SORTBUF2.get()).cast());
        vim_regfree((*regexp).prog.cast());
        if *super::ex_cmds_retired::printing_native::interrupted() {
            sort_error(3, ptr::null());
        }
    }
}

/// # Safety
/// Mutable line contents permit the temporary key terminator; copies precede deletion and Native callbacks retain buffer ownership.
pub(crate) extern "C-unwind" fn reovim_ex_uniq(e: *mut Exarg) {
    // SAFETY: `e` is a valid Exarg with validated line range; Native callbacks retain buffer ownership.
    unsafe {
        let mut count = (*e).line2 - (*e).line1 + 1;
        let mut maximum = 0;
        let mut unique = false;
        let duplicates = (*e).forceit != 0;
        let mut deleted = 0;
        let mut changed = false;
        if count <= 1
            || crate::storage::undo::reovim_undo_save_current((*e).line1 - 1, (*e).line2 + 1) == 0
        {
            return;
        }
        *SORTBUF1.get() = ptr::null_mut();
        let mut storage = mem::MaybeUninit::<Match>::uninit();
        let regexp = storage.as_mut_ptr();
        ptr::addr_of_mut!((*regexp).prog).write(ptr::null_mut());
        reset();
        'uniq: {
            let mut arg = (*e).arg;
            while *arg != 0 {
                match *arg {
                    b' ' | b'\t' => {}
                    b'i' => *sort_ic_ptr() = true,
                    b'l' => *sort_lc_ptr() = true,
                    b'r' => SORT_RX.store(true, core::sync::atomic::Ordering::Relaxed),
                    b'u' => {
                        if !duplicates {
                            unique = true;
                        }
                    }
                    b'"' => break,
                    _ => {
                        let next = reovim_cmd_check_nextcmd(arg);
                        if (*e).nextcmd.is_null() && !next.is_null() {
                            (*e).nextcmd = reovim_cmd_check_nextcmd(arg);
                            break;
                        }
                        if !(*arg).is_ascii_alphabetic() && (*regexp).prog.is_null() {
                            let end = crate::regex::reovim_skip_regexp_err(
                                arg.add(1),
                                i32::from(*arg as i8),
                                1,
                            );
                            if end.is_null() {
                                break 'uniq;
                            }
                            *end = 0;
                            let source = if end == arg.add(1) {
                                if last_search_pat().is_null() {
                                    sort_error(0, ptr::null());
                                    break 'uniq;
                                }
                                last_search_pat()
                            } else {
                                arg.add(1)
                            };
                            ptr::addr_of_mut!((*regexp).prog)
                                .write(crate::regex::reovim_vim_regcomp(source, IDS[4]));
                            if (*regexp).prog.is_null() {
                                break 'uniq;
                            }
                            arg = end;
                            ptr::addr_of_mut!((*regexp).ic).write(
                                (*crate::startup::globals_retired::p_ic
                                    .get()
                                    .cast_const()
                                    .cast::<i32>())
                                    != 0,
                            );
                        } else {
                            sort_error(1, arg);
                            break 'uniq;
                        }
                    }
                }
                arg = arg.add(1);
            }
            for line in (*e).line1..=(*e).line2 {
                maximum = maximum.max(crate::storage::memline::reovim_ml_length(line));
                if *super::ex_cmds_retired::printing_native::interrupted() {
                    break 'uniq;
                }
            }
            *SORTBUF1.get() = reovim_xmalloc(maximum as usize + 1).cast::<u8>();
            let mut continuing = false;
            let mut next_unmatched = false;
            let mut done = (*e).line1 - 1;
            let mut i = 0;
            while i < count {
                let line = (*e).line1 + i;
                let text = crate::storage::memline::reovim_ml_get(line);
                let len = crate::storage::memline::reovim_ml_length(line);
                let (start, end) = bounds(text, len, regexp);
                let mut saved = 0;
                if end > 0 {
                    saved = *text.add(end as usize);
                    *text.add(end as usize) = 0;
                }
                let mut equal = i > 0
                    && reovim_sort_string_compare(
                        text.add(start as usize).cast(),
                        (*SORTBUF1.get()).cast(),
                    ) == 0;
                let mut remove = 0;
                if next_unmatched {
                    equal = false;
                    next_unmatched = false;
                }
                if !unique && !duplicates {
                    if equal {
                        remove = line;
                    } else {
                        ptr::copy_nonoverlapping(
                            text.add(start as usize),
                            *SORTBUF1.get(),
                            string_len(text.add(start as usize)) + 1,
                        );
                    }
                } else if duplicates {
                    if equal {
                        done = line - 1;
                        remove = line;
                        continuing = true;
                    } else {
                        if i > 0 && !continuing && line - 1 > done {
                            remove = line - 1;
                            next_unmatched = true;
                        } else if i >= count - 1 {
                            remove = line;
                        }
                        continuing = false;
                        ptr::copy_nonoverlapping(
                            text.add(start as usize),
                            *SORTBUF1.get(),
                            string_len(text.add(start as usize)) + 1,
                        );
                    }
                } else {
                    if equal {
                        remove = if !continuing { line - 1 } else { line };
                        continuing = true;
                    } else {
                        if i == 0 && continuing {
                            remove = line;
                        }
                        continuing = false;
                        ptr::copy_nonoverlapping(
                            text.add(start as usize),
                            *SORTBUF1.get(),
                            string_len(text.add(start as usize)) + 1,
                        );
                    }
                }
                if end > 0 {
                    *text.add(end as usize) = saved;
                }
                if remove > 0 {
                    crate::storage::memline::reovim_ml_delete_current(remove, 0);
                    i -= line - remove + 1;
                    count -= 1;
                    deleted += 1;
                    changed = true;
                }
                fast_breakcheck();
                if *super::ex_cmds_retired::printing_native::interrupted() {
                    break 'uniq;
                }
                i += 1;
            }
            mark_adjust(
                (*e).line2 - deleted,
                (*e).line2,
                i32::MAX,
                -deleted,
                IDS[if changed { 6 } else { 5 }],
            );
            crate::message::reovim_msgmore(-deleted);
            if changed {
                crate::storage::change::views::changed_lines(
                    *super::ranges::buffer(),
                    (*e).line1,
                    0,
                    (*e).line2 + 1,
                    -deleted,
                    true,
                );
            }
            (*cursor()).line = (*e).line1;
            crate::command::ex_docmd_retired::beginline(IDS[7]);
        }
        reovim_xfree((*SORTBUF1.get()).cast());
        vim_regfree((*regexp).prog.cast());
        if *super::ex_cmds_retired::printing_native::interrupted() {
            sort_error(3, ptr::null());
        }
    }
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
