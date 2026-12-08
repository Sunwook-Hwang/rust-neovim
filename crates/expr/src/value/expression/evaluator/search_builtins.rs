//! Search and paired-search control preserve reentrant cursor and option state.
#[allow(unused_imports)]
use self::search_builtins_funcs_retired::*;
use super::*;
#[repr(C)]
pub struct Arguments {
    stop: i32,
    time: *mut u64,
    timed_out: i32,
    wrapped: i32,
}
const WRAPSCAN: *mut i32 = p_ws.get().cast();
const CPOPTIONS: *mut *mut u8 = p_cpo.get().cast();
const EMPTY_OPTION: *mut u8 = empty_string_option.get().cast();
const UNKNOWN_VALUE: Value = Value {
    kind: UNKNOWN,
    lock: 0,
    data: Payload { number: 0 },
};
const NOMOVE: i32 = 1;
const REPEAT: i32 = 2;
const COUNT: i32 = 4;
const MARK: i32 = 8;
const START: i32 = 16;
const SUBPAT: i32 = 32;
const END: i32 = 64;
const COLUMN: i32 = 128;
const KEEP: i32 = 0x400;
const SEARCH_START: i32 = 0x100;
const SEARCH_END: i32 = 0x40;
const SEARCH_COLUMN: i32 = 0x1000;

#[inline]
fn curwin_ptr() -> *mut u8 {
    crate::value::window::host::curwin_live().map_or(ptr::null_mut(), |w| w.as_ptr().cast())
}

#[inline]
fn curbuf_ptr() -> *mut c_void {
    crate::value::window::host::curbuf_live().map_or(ptr::null_mut(), |b| b.as_ptr())
}

#[inline]
fn read_cursor() -> Position {
    let pos = crate::value::window::host::curwin_live()
        .expect("live curwin")
        .read(reovim_state::typed_refs::win::CURSOR);
    Position {
        line: pos.line,
        column: pos.col,
        added: pos.extra,
    }
}

#[inline]
fn write_cursor(pos: Position) {
    crate::value::window::host::curwin_live_mut()
        .expect("live curwin")
        .write(
            reovim_state::typed_refs::win::CURSOR,
            reovim_base::Position {
                line: pos.line,
                col: pos.column,
                extra: pos.added,
            },
        );
}

#[inline]
fn set_curswant_flag() {
    crate::value::window::host::curwin_live_mut()
        .expect("live curwin")
        .write(reovim_state::typed_refs::win::SET_CURSWANT, 1);
}

#[inline]
fn wrapscan_state(next: Option<bool>) -> bool {
    // SAFETY: `WRAPSCAN` points to the initialized main-thread `'wrapscan'` option cell.
    unsafe {
        let prev = *WRAPSCAN != 0;
        if let Some(enabled) = next {
            *WRAPSCAN = i32::from(enabled);
        }
        prev
    }
}

struct WrapscanGuard {
    saved: bool,
}

impl WrapscanGuard {
    #[inline]
    fn enter() -> Self {
        Self {
            saved: wrapscan_state(None),
        }
    }
}

impl Drop for WrapscanGuard {
    #[inline]
    fn drop(&mut self) {
        wrapscan_state(Some(self.saved));
    }
}

#[inline]
fn eval_skip_at(skip: &Value, pos: Position) -> Result<bool, ()> {
    let saved = read_cursor();
    write_cursor(pos);
    let mut error = false;
    // SAFETY: `skip` is a live `Value` reference and `error` is a valid mutable `bool`.
    let skipped = unsafe { reovim_eval_expr_to_bool(skip, &mut error) };
    write_cursor(saved);
    if error { Err(()) } else { Ok(skipped) }
}

fn equal(a: Position, b: Position) -> bool {
    a.line == b.line && a.column == b.column && a.added == b.added
}
fn zero() -> Position {
    Position {
        line: 0,
        column: 0,
        added: 0,
    }
}
/// Pure Safe Rust recognizer for a single literal non-alphabetic ASCII pattern (raw or `\`-escaped).
#[inline]
pub fn single_literal_nonalpha_ascii_bytes(pat: &[u8]) -> Option<u8> {
    match pat {
        [b] if (0x20..0x7F).contains(b)
            && !b.is_ascii_alphabetic()
            && !matches!(b, b'^' | b'$' | b'.' | b'*' | b'[' | b'\\' | b'~') =>
        {
            Some(*b)
        }
        [b'\\', b] if matches!(b, b'[' | b']' | b'.' | b'*' | b'\\' | b'~' | b'^' | b'$') => {
            Some(*b)
        }
        _ => None,
    }
}

use reovim_features::safe_facade::{TypvalKind, TypvalRef};

fn skip_is_trivially_false(skip: Option<TypvalRef<'_>>) -> bool {
    let Some(tv) = skip else {
        return true;
    };
    match tv.kind() {
        TypvalKind::Number => tv.as_number() == Some(0),
        TypvalKind::String => matches!(tv.as_str_bytes(), Some(b"" | b"0")),
        _ => false,
    }
}

#[inline]
fn skip_is_valid_expr(tv: &Value) -> bool {
    let r = TypvalRef::from_ref(tv);
    !r.is_unknown() && r.as_str_bytes() != Some(b"")
}

#[inline]
fn is_multibyte_cluster_at(tail: &[u8], arabic: bool) -> bool {
    tail.get(1).is_some_and(|&next| next >= 0x80)
        && reovim_base::grapheme::cluster_len_slice::<false>(tail, arabic, |a, b, state| {
            reovim_base::utf8proc::grapheme_break_stateful(a, b, Some(state))
        }) > 1
}

/// Pure Safe Rust mapping from Vim `search()` flag bits to `searchit()` option bits.
#[inline]
pub(crate) fn search_options_from_flags(flags: i32) -> i32 {
    let mut options = KEEP;
    if flags & START != 0 {
        options |= SEARCH_START;
    }
    if flags & END != 0 {
        options |= SEARCH_END;
    }
    if flags & COLUMN != 0 {
        options |= SEARCH_COLUMN;
    }
    options
}

/// Pure Safe Rust validation of mutually exclusive/unsupported `search()` flags.
#[inline]
pub(crate) fn invalid_search_flags(flags: i32) -> bool {
    flags & (REPEAT | COUNT) != 0 || (flags & NOMOVE != 0 && flags & MARK != 0)
}

/// Pure Safe Rust validation of mutually exclusive/unsupported `searchpair()` flags.
#[inline]
pub(crate) fn invalid_pair_flags(flags: i32) -> bool {
    flags & (END | SUBPAT) != 0 || (flags & NOMOVE != 0 && flags & MARK != 0)
}

/// Pure Safe Rust builder for `searchpair()`'s compiled regex patterns:
/// - `pair`: `\m\(<start>\m\)\|\(<end>\m\)\0` (NUL-padded to `outer.len()` so `searchit` with
///   the original `outer_len` never reads out of bounds when switching to `pair`)
/// - `outer`: `\m\(<start>\m\)\|\(<end>\m\)\|\(<middle>\m\)\0` when `middle` is non-empty,
///   otherwise identical to `pair`
///
/// Returns `(pair, outer, outer_len)` where `outer_len == outer.len() - 1`.
pub(crate) fn build_pair_patterns(
    start: &[u8],
    middle: &[u8],
    end: &[u8],
) -> (Vec<u8>, Vec<u8>, usize) {
    let pair_len = 16 + start.len() + end.len();
    let mut pair = Vec::with_capacity(pair_len + 1);
    pair.extend_from_slice(b"\\m\\(");
    pair.extend_from_slice(start);
    pair.extend_from_slice(b"\\m\\)\\|\\(");
    pair.extend_from_slice(end);
    pair.extend_from_slice(b"\\m\\)");
    pair.push(0);

    let outer = if middle.is_empty() {
        pair.clone()
    } else {
        let outer_len = pair_len + 8 + middle.len();
        let mut out = Vec::with_capacity(outer_len + 1);
        out.extend_from_slice(&pair[..pair_len]);
        out.extend_from_slice(b"\\|\\(");
        out.extend_from_slice(middle);
        out.extend_from_slice(b"\\m\\)");
        out.push(0);
        // Keep `pair` NUL-terminated at `pair_len` while guaranteeing at least `outer.len()`
        // readable bytes because Native `searchit` retains `outer_len` after switching to `pair`.
        pair.resize(out.len(), 0);
        out
    };
    let outer_len = outer.len() - 1;
    (pair, outer, outer_len)
}
#[derive(Clone, Copy)]
enum FastPairOutcome {
    Found(Position),
    NotFound,
    SkipError,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LineScanOutcome {
    EndOfLine,
    TimedOut,
    Matched(i32),
    CheckSkip { col: usize, byte: u8 },
}

#[derive(Clone, Copy)]
struct AsciiPairScanConfig {
    s_byte: u8,
    e_byte: u8,
    forward: bool,
    eval_skip: bool,
    time: u64,
    arabic: bool,
}

#[derive(Clone, Copy)]
struct AsciiPairScanState {
    col: usize,
    nesting: i32,
    scanned_bytes: usize,
}

fn scan_line_ascii_pair(
    line_bytes: &[u8],
    cfg: AsciiPairScanConfig,
    state: &mut AsciiPairScanState,
) -> LineScanOutcome {
    let incr_byte = if cfg.forward { cfg.s_byte } else { cfg.e_byte };
    if !cfg.forward {
        state.col = state.col.min(line_bytes.len());
    }
    loop {
        let cur_col = if cfg.forward {
            if state.col >= line_bytes.len() {
                return LineScanOutcome::EndOfLine;
            }
            let cur = state.col;
            state.col += 1;
            cur
        } else {
            if state.col == 0 {
                return LineScanOutcome::EndOfLine;
            }
            state.col -= 1;
            state.col
        };
        let b = line_bytes[cur_col];
        if b == cfg.s_byte || b == cfg.e_byte {
            if is_multibyte_cluster_at(&line_bytes[cur_col..], cfg.arabic) {
                continue;
            }
            if cfg.eval_skip {
                return LineScanOutcome::CheckSkip {
                    col: cur_col,
                    byte: b,
                };
            }
            if b == incr_byte {
                state.nesting = state.nesting.wrapping_add(1);
            } else {
                state.nesting = state.nesting.wrapping_sub(1);
                if state.nesting == 0 {
                    return LineScanOutcome::Matched(cur_col as i32);
                }
            }
        }
        state.scanned_bytes += 1;
        if state.scanned_bytes & 0xFFFF == 0
            && cfg.time != 0
            && crate::runtime_rs::uv::os::hrtime_ns() >= cfg.time
        {
            return LineScanOutcome::TimedOut;
        }
    }
}

fn fast_search_pair_ascii(
    s_byte: u8,
    e_byte: u8,
    direction: i32,
    skip: Option<&Value>,
    stop: i32,
    time: u64,
) -> FastPairOutcome {
    let Some(total_lines) = crate::value::window::host::curbuf_live().map(|b| b.line_count())
    else {
        return FastPairOutcome::NotFound;
    };
    let forward = direction == 1;
    let incr_byte = if forward { s_byte } else { e_byte };
    let eval_skip = skip.is_some_and(skip_is_valid_expr)
        && !skip_is_trivially_false(skip.map(TypvalRef::from_ref));
    let saved_cursor = read_cursor();
    let mut lnum = saved_cursor.line;
    let (limit_line, init_col) = if forward {
        let max_line = if stop > 0 && stop < total_lines {
            stop
        } else {
            total_lines
        };
        (
            max_line,
            (saved_cursor.column.max(0) as usize).saturating_add(1),
        )
    } else {
        let min_line = if stop > 0 { stop.max(1) } else { 1 };
        (min_line, saved_cursor.column.max(0) as usize)
    };
    let mut state = AsciiPairScanState {
        col: init_col,
        nesting: 1,
        scanned_bytes: 0,
    };

    while if forward {
        lnum <= limit_line
    } else {
        lnum >= limit_line
    } {
        let Some(buf) = crate::value::window::host::curbuf_live() else {
            return FastPairOutcome::NotFound;
        };
        let cfg = AsciiPairScanConfig {
            s_byte,
            e_byte,
            forward,
            eval_skip,
            time,
            arabic: crate::value::mbyte::arabic_shaping(),
        };
        let outcome = crate::storage::memline::native::with_buf_line(buf, lnum, |line_bytes| {
            scan_line_ascii_pair(line_bytes, cfg, &mut state)
        });
        match outcome {
            LineScanOutcome::EndOfLine => {
                if forward {
                    lnum += 1;
                    state.col = 0;
                } else {
                    lnum -= 1;
                    state.col = usize::MAX;
                }
            }
            LineScanOutcome::TimedOut => return FastPairOutcome::NotFound,
            LineScanOutcome::Matched(hit_col) => {
                return FastPairOutcome::Found(Position {
                    line: lnum,
                    column: hit_col,
                    added: 0,
                });
            }
            LineScanOutcome::CheckSkip { col: hit_col, byte } => {
                if time != 0 && crate::runtime_rs::uv::os::hrtime_ns() >= time {
                    return FastPairOutcome::NotFound;
                }
                let pos = Position {
                    line: lnum,
                    column: hit_col as i32,
                    added: 0,
                };
                if let Some(skip_val) = skip {
                    match eval_skip_at(skip_val, pos) {
                        Ok(true) => continue,
                        Ok(false) => {}
                        Err(()) => return FastPairOutcome::SkipError,
                    }
                }
                if byte == incr_byte {
                    state.nesting = state.nesting.wrapping_add(1);
                } else {
                    state.nesting = state.nesting.wrapping_sub(1);
                    if state.nesting == 0 {
                        return FastPairOutcome::Found(pos);
                    }
                }
                state.scanned_bytes += 1;
                if state.scanned_bytes & 0xFFFF == 0
                    && time != 0
                    && crate::runtime_rs::uv::os::hrtime_ns() >= time
                {
                    return FastPairOutcome::NotFound;
                }
            }
        }
    }
    FastPairOutcome::NotFound
}

fn reovim_search_common(
    args: &mut [Value],
    matched: Option<&mut Position>,
    output_flags: &mut i32,
) -> i32 {
    let _wrapscan = WrapscanGuard::enter();
    let pattern = safe_tv::get_string(&args[0]);
    let arg1 = args.get(1).unwrap_or(&UNKNOWN_VALUE);
    let direction = remaining_builtins::reovim_remaining_search_flags(arg1, Some(output_flags));
    if direction == 0 {
        return 0;
    }
    let flags = *output_flags;
    let mut options = search_options_from_flags(flags);
    let mut stop = 0;
    let mut limit = 0;
    let mut use_skip = false;
    if let Some(arg2) = args.get(2) {
        stop = safe_tv::get_number(arg2) as i32;
        if stop < 0 {
            return 0;
        }
        if let Some(arg3) = args.get(3) {
            limit = safe_tv::get_number(arg3);
            if limit < 0 {
                return 0;
            }
            use_skip = args.get(4).is_some_and(skip_is_valid_expr);
        }
    }
    let mut time = crate::profile_retired::profile_setlimit(limit);
    if invalid_search_flags(flags) {
        crate::value::expression::evaluator::rpc_builtins::rpc_builtins_funcs_retired::rpc_invalid(
            safe_tv::get_string(arg1),
        );
        return 0;
    }
    let saved_cursor = read_cursor();
    let mut position = saved_cursor;
    let mut first = zero();
    let mut extra = Arguments {
        stop,
        time: &mut time,
        timed_out: 0,
        wrapped: 0,
    };
    let length = pattern.count_bytes();
    let mut subpattern;
    // SAFETY: `curwin`/`curbuf`, `pattern`, `position`, `extra`, and `setpcmark`/`check_cursor`
    // operate on live main-thread editor state.
    unsafe {
        loop {
            subpattern = funcs_retired::native::searchit(
                curwin_ptr(),
                curbuf_ptr(),
                &mut position,
                ptr::null_mut(),
                direction,
                pattern.as_ptr().cast_mut().cast(),
                length,
                1,
                options,
                0,
                &mut extra,
            );
            if first.line != 0 && equal(position, first) {
                subpattern = 0;
            }
            if subpattern == 0 || !use_skip {
                break;
            }
            if first.line == 0 {
                first = position;
            }
            match eval_skip_at(&args[4], position) {
                Ok(false) => break,
                Ok(true) => {}
                Err(()) => {
                    subpattern = 0;
                    break;
                }
            }
            options &= !SEARCH_START;
        }
        if subpattern != 0 {
            if flags & MARK != 0 {
                funcs_retired::native::setpcmark();
            }
            write_cursor(position);
            funcs_retired::native::check_cursor(curwin_ptr().cast());
        }
    }
    let mut returned = 0;
    if subpattern != 0 {
        returned = if flags & SUBPAT != 0 {
            subpattern
        } else {
            position.line
        };
        if let Some(m) = matched {
            m.line = position.line;
            m.column = position.column.wrapping_add(1);
        }
    }
    if flags & NOMOVE != 0 {
        write_cursor(saved_cursor);
    } else {
        set_curswant_flag();
    }
    returned
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn reovim_search_pair(
    start: &core::ffi::CStr,
    middle: &core::ffi::CStr,
    end: &core::ffi::CStr,
    direction: i32,
    skip: Option<&Value>,
    flags: i32,
    matched: Option<&mut Position>,
    stop: i32,
    limit: i64,
) -> i32 {
    let start_bytes = start.to_bytes();
    let middle_bytes = middle.to_bytes();
    let end_bytes = end.to_bytes();
    let middle_empty = middle_bytes.is_empty();
    let mut time = crate::profile_retired::profile_setlimit(limit);
    let fast_pair = if middle_empty
        && (direction == 1 || direction == -1)
        && flags & (START | REPEAT | COUNT) == 0
        && !wrapscan_state(None)
        && let (Some(s_byte), Some(e_byte)) = (
            single_literal_nonalpha_ascii_bytes(start_bytes),
            single_literal_nonalpha_ascii_bytes(end_bytes),
        )
        && s_byte != e_byte
    {
        Some((s_byte, e_byte))
    } else {
        None
    };
    let saved_cursor = read_cursor();
    // SAFETY: `CPOPTIONS`, `saved_option`, `searchit` patterns/positions, `decl`/`incl`, and `setpcmark`
    // operate on live main-thread editor state.
    unsafe {
        let mut returned = 0i32;
        let saved_option = *CPOPTIONS;
        *CPOPTIONS = EMPTY_OPTION;
        if let Some((s_byte, e_byte)) = fast_pair {
            match fast_search_pair_ascii(s_byte, e_byte, direction, skip, stop, time) {
                FastPairOutcome::Found(pos) => {
                    if flags & MARK != 0 {
                        funcs_retired::native::setpcmark();
                    }
                    write_cursor(pos);
                    returned = pos.line;
                }
                FastPairOutcome::NotFound => {}
                FastPairOutcome::SkipError => returned = -1,
            }
        } else {
            let (mut pair_buf, mut outer_buf, length) =
                build_pair_patterns(start_bytes, middle_bytes, end_bytes);
            let mut nesting = 1i32;
            let mut options = KEEP;
            if flags & START != 0 {
                options |= SEARCH_START;
            }
            let use_skip = skip.is_some_and(skip_is_valid_expr);
            let mut position = saved_cursor;
            let mut first = zero();
            let mut found = zero();
            let mut use_pair = false;
            loop {
                let mut extra = Arguments {
                    stop,
                    time: &mut time,
                    timed_out: 0,
                    wrapped: 0,
                };
                let pattern = if use_pair {
                    pair_buf.as_mut_ptr()
                } else {
                    outer_buf.as_mut_ptr()
                };
                // Native intentionally keeps the original outer length after selecting pair.
                let n = funcs_retired::native::searchit(
                    curwin_ptr(),
                    curbuf_ptr(),
                    &mut position,
                    ptr::null_mut(),
                    direction,
                    pattern,
                    length,
                    1,
                    options,
                    0,
                    &mut extra,
                );
                if n == 0 || (first.line != 0 && equal(position, first)) {
                    break;
                }
                if first.line == 0 {
                    first = position;
                }
                if equal(position, found) {
                    if direction == -1 {
                        funcs_retired::native::decl((&raw mut position).cast());
                    } else {
                        funcs_retired::native::incl((&raw mut position).cast());
                    }
                }
                found = position;
                options &= !SEARCH_START;
                if use_skip && let Some(skip_val) = skip {
                    match eval_skip_at(skip_val, position) {
                        Ok(true) => continue,
                        Ok(false) => {}
                        Err(()) => {
                            write_cursor(saved_cursor);
                            returned = -1;
                            break;
                        }
                    }
                }
                if (direction == -1 && n == 3) || (direction == 1 && n == 2) {
                    nesting = nesting.wrapping_add(1);
                    use_pair = true;
                } else {
                    nesting = nesting.wrapping_sub(1);
                    if nesting == 1 {
                        use_pair = false;
                    }
                }
                if nesting == 0 {
                    if flags & COUNT != 0 {
                        returned = returned.wrapping_add(1);
                    } else {
                        returned = position.line;
                    }
                    if flags & MARK != 0 {
                        funcs_retired::native::setpcmark();
                    }
                    write_cursor(position);
                    if flags & REPEAT == 0 {
                        break;
                    }
                    nesting = 1;
                }
            }
        }
        if let Some(m) = matched {
            let cur = read_cursor();
            m.line = cur.line;
            m.column = cur.column.wrapping_add(1);
        }
        if flags & NOMOVE != 0 || returned == 0 {
            write_cursor(saved_cursor);
        }
        if *CPOPTIONS == EMPTY_OPTION {
            *CPOPTIONS = saved_option;
        } else {
            if **CPOPTIONS == 0 {
                search_builtins_funcs_retired::reovim_search_restore_option(
                    (!saved_option.is_null())
                        .then(|| core::ffi::CStr::from_ptr(saved_option.cast())),
                );
            }
            funcs_retired::native::free_string_option(saved_option);
        }
        returned
    }
}

fn reovim_search_pair_common(args: &mut [Value], matched: Option<&mut Position>) -> i32 {
    let _wrapscan = WrapscanGuard::enter();
    let mut middle_buffer = [0u8; 65];
    let mut end_buffer = [0u8; 65];
    let (Some(start), Some(middle), Some(end)) = (
        safe_tv::get_string_checked(&args[0]),
        safe_tv::get_string_buf(&args[1], &mut middle_buffer),
        safe_tv::get_string_buf(&args[2], &mut end_buffer),
    ) else {
        return 0;
    };
    let mut flags = 0;
    let arg3 = args.get(3).unwrap_or(&UNKNOWN_VALUE);
    let direction = remaining_builtins::reovim_remaining_search_flags(arg3, Some(&mut flags));
    if direction == 0 {
        return 0;
    }
    if invalid_pair_flags(flags) {
        crate::value::expression::evaluator::rpc_builtins::rpc_builtins_funcs_retired::rpc_invalid(
            safe_tv::get_string(arg3),
        );
        return 0;
    }
    if flags & REPEAT != 0 {
        wrapscan_state(Some(false));
    }
    let mut stop = 0;
    let mut limit = 0;
    let mut skip: Option<&Value> = None;
    if let Some(arg4) = args.get(4) {
        skip = Some(arg4);
        if let Some(arg5) = args.get(5) {
            stop = safe_tv::get_number(arg5) as i32;
            if stop < 0 {
                crate::value::expression::evaluator::rpc_builtins::rpc_builtins_funcs_retired::rpc_invalid(
                    safe_tv::get_string(arg5),
                );
                return 0;
            }
            if let Some(arg6) = args.get(6) {
                limit = safe_tv::get_number(arg6);
                if limit < 0 {
                    crate::value::expression::evaluator::rpc_builtins::rpc_builtins_funcs_retired::rpc_invalid(
                        safe_tv::get_string(arg6),
                    );
                    return 0;
                }
            }
        }
    }
    reovim_search_pair(
        start, middle, end, direction, skip, flags, matched, stop, limit,
    )
}

pub(crate) fn reovim_f_search(args: &mut [Value], result: &mut Value) {
    let mut flags = 0;
    let line = reovim_search_common(args, None, &mut flags);
    ValueMut::from_value(result).set_number(i64::from(line));
}

pub(crate) fn reovim_f_searchpos(args: &mut [Value], result: &mut Value) {
    let mut matched = zero();
    let mut flags = 0;
    let n = reovim_search_common(args, Some(&mut matched), &mut flags);
    if let Some(mut list) =
        ValueMut::from_value(result).alloc_list(2 + isize::from(flags & SUBPAT != 0))
    {
        let line = if n > 0 { matched.line } else { 0 };
        let col = if n > 0 { matched.column } else { 0 };
        list.append_number(i64::from(line));
        list.append_number(i64::from(col));
        if flags & SUBPAT != 0 {
            list.append_number(i64::from(n));
        }
    }
}

pub(crate) fn reovim_f_searchpair(args: &mut [Value], result: &mut Value) {
    let line = reovim_search_pair_common(args, None);
    ValueMut::from_value(result).set_number(i64::from(line));
}

pub(crate) fn reovim_f_searchpairpos(args: &mut [Value], result: &mut Value) {
    let mut matched = zero();
    let mut ret_val = ValueMut::from_value(result);
    let mut list = ret_val.alloc_list(2);
    let success = reovim_search_pair_common(args, Some(&mut matched)) > 0;
    if let Some(list) = list.as_mut() {
        let line = if success { matched.line } else { 0 };
        let col = if success { matched.column } else { 0 };
        list.append_number(i64::from(line));
        list.append_number(i64::from(col));
    }
}

#[path = "search_builtins_funcs_retired.rs"]
pub mod search_builtins_funcs_retired;

#[cfg(test)]
mod tests {
    use super::{
        AsciiPairScanConfig, AsciiPairScanState, COLUMN, COUNT, END, KEEP, LineScanOutcome, MARK,
        NOMOVE, NUMBER, Payload, REPEAT, SEARCH_COLUMN, SEARCH_END, SEARCH_START, START, STRING,
        SUBPAT, TypvalRef, UNKNOWN_VALUE, Value, build_pair_patterns, invalid_pair_flags,
        invalid_search_flags, is_multibyte_cluster_at, scan_line_ascii_pair,
        search_options_from_flags, skip_is_trivially_false, skip_is_valid_expr,
    };
    use core::ptr;

    #[test]
    fn build_pair_patterns_formats_empty_and_non_empty_middle() {
        let (pair, outer, len) = build_pair_patterns(b"\\<if\\>", b"", b"\\<endif\\>");
        assert_eq!(pair, b"\\m\\(\\<if\\>\\m\\)\\|\\(\\<endif\\>\\m\\)\0");
        assert_eq!(outer, pair);
        assert_eq!(len, outer.len() - 1);

        let (pair, outer, len) = build_pair_patterns(b"{", b"else", b"}");
        assert_eq!(outer, b"\\m\\({\\m\\)\\|\\(}\\m\\)\\|\\(else\\m\\)\0");
        assert_eq!(len, outer.len() - 1);
        assert!(pair.starts_with(b"\\m\\({\\m\\)\\|\\(}\\m\\)\0"));
        assert_eq!(pair.len(), outer.len());
    }

    #[test]
    fn search_flag_helpers_match_vim_rules() {
        assert_eq!(search_options_from_flags(0), KEEP);
        assert_eq!(
            search_options_from_flags(START | END | COLUMN),
            KEEP | SEARCH_START | SEARCH_END | SEARCH_COLUMN
        );
        assert!(invalid_search_flags(REPEAT));
        assert!(invalid_search_flags(COUNT));
        assert!(invalid_search_flags(NOMOVE | MARK));
        assert!(!invalid_search_flags(NOMOVE | START));
        assert!(invalid_pair_flags(END));
        assert!(invalid_pair_flags(SUBPAT));
        assert!(invalid_pair_flags(NOMOVE | MARK));
        assert!(!invalid_pair_flags(REPEAT | COUNT));
    }

    #[test]
    fn skip_is_trivially_false_checks_none_zero_and_empty_strings() {
        assert!(skip_is_trivially_false(None));
        let zero_num = Value {
            kind: NUMBER,
            lock: 0,
            data: Payload { number: 0 },
        };
        let nonzero_num = Value {
            kind: NUMBER,
            lock: 0,
            data: Payload { number: 1 },
        };
        assert!(skip_is_trivially_false(Some(TypvalRef::from_ref(
            &zero_num
        ))));
        assert!(!skip_is_trivially_false(Some(TypvalRef::from_ref(
            &nonzero_num
        ))));

        let s_zero = b"0\0";
        let s_one = b"1\0";
        let str_null = Value {
            kind: STRING,
            lock: 0,
            data: Payload {
                string: ptr::null_mut(),
            },
        };
        let str_zero = Value {
            kind: STRING,
            lock: 0,
            data: Payload {
                string: s_zero.as_ptr().cast_mut(),
            },
        };
        let str_one = Value {
            kind: STRING,
            lock: 0,
            data: Payload {
                string: s_one.as_ptr().cast_mut(),
            },
        };
        assert!(skip_is_trivially_false(Some(TypvalRef::from_ref(
            &str_null
        ))));
        assert!(skip_is_trivially_false(Some(TypvalRef::from_ref(
            &str_zero
        ))));
        assert!(!skip_is_trivially_false(Some(TypvalRef::from_ref(
            &str_one
        ))));
    }

    #[test]
    fn skip_is_valid_expr_rejects_unknown_and_empty_strings() {
        let zero_num = Value {
            kind: NUMBER,
            lock: 0,
            data: Payload { number: 0 },
        };
        let empty_str = Value {
            kind: STRING,
            lock: 0,
            data: Payload {
                string: ptr::null_mut(),
            },
        };
        let empty_lit = b"\0";
        let empty_nonnull = Value {
            kind: STRING,
            lock: 0,
            data: Payload {
                string: empty_lit.as_ptr().cast_mut(),
            },
        };
        let expr_lit = b"1\0";
        let valid_expr = Value {
            kind: STRING,
            lock: 0,
            data: Payload {
                string: expr_lit.as_ptr().cast_mut(),
            },
        };
        assert!(!skip_is_valid_expr(&UNKNOWN_VALUE));
        assert!(!skip_is_valid_expr(&empty_str));
        assert!(!skip_is_valid_expr(&empty_nonnull));
        assert!(skip_is_valid_expr(&zero_num));
        assert!(skip_is_valid_expr(&valid_expr));
    }

    #[test]
    fn is_multibyte_cluster_at_detects_combining_marks_only() {
        assert!(!is_multibyte_cluster_at(b"(abc)", false));
        // `(` followed by U+0301 COMBINING ACUTE ACCENT (0xCC 0x81)
        assert!(is_multibyte_cluster_at(b"(\xCC\x81)", false));
        // `(` followed by UTF-8 `é` (new grapheme cluster)
        assert!(!is_multibyte_cluster_at(b"(\xC3\xA9)", false));
    }

    #[test]
    fn scan_line_ascii_pair_handles_nesting_backward_and_skip_points() {
        let line = b"a (b (c) d) e";
        let cfg = AsciiPairScanConfig {
            s_byte: b'(',
            e_byte: b')',
            forward: true,
            eval_skip: false,
            time: 0,
            arabic: false,
        };
        let mut state = AsciiPairScanState {
            col: 3,
            nesting: 1,
            scanned_bytes: 0,
        };
        assert_eq!(
            scan_line_ascii_pair(line, cfg, &mut state),
            LineScanOutcome::Matched(10)
        );

        let back_cfg = AsciiPairScanConfig {
            forward: false,
            ..cfg
        };
        let mut back_state = AsciiPairScanState {
            col: 10,
            nesting: 1,
            scanned_bytes: 0,
        };
        assert_eq!(
            scan_line_ascii_pair(line, back_cfg, &mut back_state),
            LineScanOutcome::Matched(2)
        );

        let skip_cfg = AsciiPairScanConfig {
            eval_skip: true,
            ..cfg
        };
        let mut skip_state = AsciiPairScanState {
            col: 3,
            nesting: 1,
            scanned_bytes: 0,
        };
        assert_eq!(
            scan_line_ascii_pair(line, skip_cfg, &mut skip_state),
            LineScanOutcome::CheckSkip { col: 5, byte: b'(' }
        );
        // Combining mark on `(` is skipped even when `eval_skip` is active.
        let combined = b"(\xCC\x81)";
        let mut comb_state = AsciiPairScanState {
            col: 0,
            nesting: 1,
            scanned_bytes: 0,
        };
        assert_eq!(
            scan_line_ascii_pair(combined, skip_cfg, &mut comb_state),
            LineScanOutcome::CheckSkip { col: 3, byte: b')' }
        );
    }
}
