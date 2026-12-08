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
const WINDOW: *const *mut u8 = curwin.get().cast_const().cast();
const BUFFER: *const *mut c_void = curbuf.get().cast_const().cast();
const CURSOR: usize = 136;
const WANTED: usize = 152;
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
fn cursor() -> *mut Position {
    // SAFETY: `curwin` is live on the editor main thread and `CURSOR` is `offsetof(win_T, w_cursor)`.
    unsafe { (*WINDOW).add(CURSOR).cast() }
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
#[allow(clippy::too_many_arguments)]
fn fast_search_pair_ascii(
    s_byte: u8,
    e_byte: u8,
    direction: i32,
    skip: Option<&Value>,
    flags: i32,
    matched: Option<&mut Position>,
    stop: i32,
    time: u64,
) -> Option<i32> {
    let skip_ptr = skip.map_or(ptr::null(), ptr::from_ref);
    // SAFETY: Live `curwin`/`curbuf` on the main editor thread; memline pointers are refreshed after any skip eval.
    unsafe {
        let mut returned = 0i32;
        let mut nesting = 1i32;
        let eval_skip = !skip_is_trivially_false(skip.map(TypvalRef::from_ref))
            && reovim_eval_expr_valid_arg(skip_ptr);
        let saved_cursor = *cursor();
        let total_lines = retired::hosts::reovim_system_lines(*BUFFER);
        let mut scanned_bytes = 0usize;

        'scan: {
            if direction == 1 {
                let max_line = if stop > 0 && stop < total_lines {
                    stop
                } else {
                    total_lines
                };
                let mut lnum = saved_cursor.line;
                let mut col = (saved_cursor.column.max(0) as usize).saturating_add(1);
                while lnum <= max_line {
                    let mut text = funcs_retired::native::ml_get(lnum);
                    let mut len = funcs_retired::native::ml_get_len(lnum).max(0) as usize;
                    let mut line_bytes = core::slice::from_raw_parts(text, len);
                    while col < line_bytes.len() {
                        let b = line_bytes[col];
                        if b == s_byte || b == e_byte {
                            if line_bytes.get(col + 1).is_some_and(|&next| next >= 0x80)
                                && funcs_retired::native::utfc_ptr2len(text.add(col)) > 1
                            {
                                col += 1;
                                continue;
                            }
                            let pos = Position {
                                line: lnum,
                                column: col as i32,
                                added: 0,
                            };
                            if eval_skip {
                                if time != 0 && funcs_retired::native::os_hrtime() >= time {
                                    break 'scan;
                                }
                                let old = *cursor();
                                *cursor() = pos;
                                let mut error = false;
                                let skipped = reovim_eval_expr_to_bool(skip_ptr, &mut error);
                                *cursor() = old;
                                if error {
                                    *cursor() = saved_cursor;
                                    returned = -1;
                                    break 'scan;
                                }
                                text = funcs_retired::native::ml_get(lnum);
                                len = funcs_retired::native::ml_get_len(lnum).max(0) as usize;
                                line_bytes = core::slice::from_raw_parts(text, len);
                                if skipped {
                                    col += 1;
                                    continue;
                                }
                            }
                            if b == s_byte {
                                nesting = nesting.wrapping_add(1);
                            } else {
                                nesting = nesting.wrapping_sub(1);
                                if nesting == 0 {
                                    returned = lnum;
                                    if flags & MARK != 0 {
                                        funcs_retired::native::setpcmark();
                                    }
                                    *cursor() = pos;
                                    break 'scan;
                                }
                            }
                        }
                        col += 1;
                        scanned_bytes += 1;
                        if scanned_bytes & 0xFFFF == 0
                            && time != 0
                            && funcs_retired::native::os_hrtime() >= time
                        {
                            break 'scan;
                        }
                    }
                    lnum += 1;
                    col = 0;
                }
            } else {
                let min_line = if stop > 0 { stop.max(1) } else { 1 };
                let mut lnum = saved_cursor.line;
                let mut first_line = true;
                while lnum >= min_line {
                    let mut text = funcs_retired::native::ml_get(lnum);
                    let mut len = funcs_retired::native::ml_get_len(lnum).max(0) as usize;
                    let mut line_bytes = core::slice::from_raw_parts(text, len);
                    let mut col = if first_line {
                        first_line = false;
                        (saved_cursor.column.max(0) as usize).min(line_bytes.len())
                    } else {
                        line_bytes.len()
                    };
                    while col > 0 {
                        col -= 1;
                        let b = line_bytes[col];
                        if b == s_byte || b == e_byte {
                            if line_bytes.get(col + 1).is_some_and(|&next| next >= 0x80)
                                && funcs_retired::native::utfc_ptr2len(text.add(col)) > 1
                            {
                                continue;
                            }
                            let pos = Position {
                                line: lnum,
                                column: col as i32,
                                added: 0,
                            };
                            if eval_skip {
                                if time != 0 && funcs_retired::native::os_hrtime() >= time {
                                    break 'scan;
                                }
                                let old = *cursor();
                                *cursor() = pos;
                                let mut error = false;
                                let skipped = reovim_eval_expr_to_bool(skip_ptr, &mut error);
                                *cursor() = old;
                                if error {
                                    *cursor() = saved_cursor;
                                    returned = -1;
                                    break 'scan;
                                }
                                text = funcs_retired::native::ml_get(lnum);
                                len = funcs_retired::native::ml_get_len(lnum).max(0) as usize;
                                line_bytes = core::slice::from_raw_parts(text, len);
                                if col > line_bytes.len() {
                                    col = line_bytes.len();
                                }
                                if skipped {
                                    continue;
                                }
                            }
                            if b == e_byte {
                                nesting = nesting.wrapping_add(1);
                            } else {
                                nesting = nesting.wrapping_sub(1);
                                if nesting == 0 {
                                    returned = lnum;
                                    if flags & MARK != 0 {
                                        funcs_retired::native::setpcmark();
                                    }
                                    *cursor() = pos;
                                    break 'scan;
                                }
                            }
                        }
                        scanned_bytes += 1;
                        if scanned_bytes & 0xFFFF == 0
                            && time != 0
                            && funcs_retired::native::os_hrtime() >= time
                        {
                            break 'scan;
                        }
                    }
                    lnum -= 1;
                }
            }
        }
        if let Some(m) = matched {
            m.line = (*cursor()).line;
            m.column = (*cursor()).column.wrapping_add(1);
        }
        if flags & NOMOVE != 0 || returned == 0 {
            *cursor() = saved_cursor;
        }
        Some(returned)
    }
}
fn reovim_search_common(
    args: &mut [Value; 5],
    matched: Option<&mut Position>,
    output_flags: &mut i32,
) -> i32 {
    // SAFETY: `args`, `matched`, and `output_flags` are valid references on the main editor thread.
    unsafe {
        let saved_wrap = *WRAPSCAN != 0;
        let mut returned = 0;
        'search: {
            let pattern = funcs_retired::native::tv_get_string(&args[0]);
            let direction =
                remaining_builtins::reovim_remaining_search_flags(&args[1], Some(output_flags));
            if direction == 0 {
                break 'search;
            }
            let flags = *output_flags;
            let mut options = search_options_from_flags(flags);
            let mut stop = 0;
            let mut limit = 0;
            let mut use_skip = false;
            if args[1].kind != UNKNOWN && args[2].kind != UNKNOWN {
                stop = crate::value::reovim_tv_get_number_chk(&args[2], ptr::null_mut()) as i32;
                if stop < 0 {
                    break 'search;
                }
                if args[3].kind != UNKNOWN {
                    limit = crate::value::reovim_tv_get_number_chk(&args[3], ptr::null_mut());
                    if limit < 0 {
                        break 'search;
                    }
                    use_skip = reovim_eval_expr_valid_arg(&args[4]);
                }
            }
            let mut time =
                crate::profile::reovim_profile_setlimit(limit, funcs_retired::native::os_hrtime);
            if invalid_search_flags(flags) {
                crate::value::expression::evaluator::rpc_builtins::rpc_builtins_funcs_retired::rpc_invalid(core::ffi::CStr::from_ptr(funcs_retired::native::tv_get_string(&args[1]).cast()));
                break 'search;
            }
            let saved_cursor = *cursor();
            let mut position = saved_cursor;
            let mut first = zero();
            let mut extra = Arguments {
                stop,
                time: &mut time,
                timed_out: 0,
                wrapped: 0,
            };
            let length = garray::string_len(pattern);
            let mut subpattern;
            loop {
                subpattern = funcs_retired::native::searchit(
                    *WINDOW,
                    *BUFFER,
                    &mut position,
                    ptr::null_mut(),
                    direction,
                    pattern.cast_mut(),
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
                let old = *cursor();
                *cursor() = position;
                let mut error = false;
                let skip = reovim_eval_expr_to_bool(&args[4], &mut error);
                *cursor() = old;
                if error {
                    subpattern = 0;
                    break;
                }
                if !skip {
                    break;
                }
                options &= !SEARCH_START;
            }
            if subpattern != 0 {
                returned = if flags & SUBPAT != 0 {
                    subpattern
                } else {
                    position.line
                };
                if flags & MARK != 0 {
                    funcs_retired::native::setpcmark();
                }
                *cursor() = position;
                if let Some(m) = matched {
                    m.line = position.line;
                    m.column = position.column.wrapping_add(1);
                }
                funcs_retired::native::check_cursor((*WINDOW).cast());
            }
            if flags & NOMOVE != 0 {
                *cursor() = saved_cursor;
            } else {
                *(*WINDOW).add(WANTED).cast::<bool>() = true;
            }
        }
        *WRAPSCAN = i32::from(saved_wrap);
        returned
    }
}
#[allow(clippy::too_many_arguments)]
pub(crate) fn reovim_search_pair(
    start: &core::ffi::CStr,
    middle: &core::ffi::CStr,
    end: &core::ffi::CStr,
    direction: i32,
    skip: Option<&Value>,
    flags: i32,
    mut matched: Option<&mut Position>,
    stop: i32,
    limit: i64,
) -> i32 {
    let start_bytes = start.to_bytes();
    let end_bytes = end.to_bytes();
    let start = start.as_ptr().cast::<u8>();
    let middle_empty = middle.to_bytes().is_empty();
    let middle = middle.as_ptr().cast::<u8>();
    let end = end.as_ptr().cast::<u8>();
    let skip_ptr = skip.map_or(ptr::null(), ptr::from_ref);
    // SAFETY: Patterns and optional `skip`/`matched` are valid references on the main editor thread.
    unsafe {
        let mut returned = 0i32;
        let mut nesting = 1i32;
        let mut options = KEEP;
        let saved_option = *CPOPTIONS;
        *CPOPTIONS = EMPTY_OPTION;
        let mut time =
            crate::profile::reovim_profile_setlimit(limit, funcs_retired::native::os_hrtime);
        if middle_empty
            && (direction == 1 || direction == -1)
            && flags & (START | REPEAT | COUNT) == 0
            && *WRAPSCAN == 0
            && let (Some(s_byte), Some(e_byte)) = (
                single_literal_nonalpha_ascii_bytes(start_bytes),
                single_literal_nonalpha_ascii_bytes(end_bytes),
            )
            && s_byte != e_byte
            && let Some(fast_res) = fast_search_pair_ascii(
                s_byte,
                e_byte,
                direction,
                skip,
                flags,
                matched.as_deref_mut(),
                stop,
                time,
            )
        {
            returned = fast_res;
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
            return returned;
        }
        let start_bytes = core::ffi::CStr::from_ptr(start.cast()).to_bytes();
        let middle_bytes = core::ffi::CStr::from_ptr(middle.cast()).to_bytes();
        let end_bytes = core::ffi::CStr::from_ptr(end.cast()).to_bytes();
        let (mut pair_buf, mut outer_buf, length) =
            build_pair_patterns(start_bytes, middle_bytes, end_bytes);
        if flags & START != 0 {
            options |= SEARCH_START;
        }
        let use_skip = !skip_ptr.is_null() && reovim_eval_expr_valid_arg(skip_ptr);
        let saved_cursor = *cursor();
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
                *WINDOW,
                *BUFFER,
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
            if use_skip {
                let old = *cursor();
                *cursor() = position;
                let mut error = false;
                let skipped = reovim_eval_expr_to_bool(skip_ptr, &mut error);
                *cursor() = old;
                if error {
                    *cursor() = saved_cursor;
                    returned = -1;
                    break;
                }
                if skipped {
                    continue;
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
                *cursor() = position;
                if flags & REPEAT == 0 {
                    break;
                }
                nesting = 1;
            }
        }
        if let Some(m) = matched {
            m.line = (*cursor()).line;
            m.column = (*cursor()).column.wrapping_add(1);
        }
        if flags & NOMOVE != 0 || returned == 0 {
            *cursor() = saved_cursor;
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
fn reovim_search_pair_common(args: &mut [Value; 7], matched: Option<&mut Position>) -> i32 {
    // SAFETY: `args` and optional `matched` are valid references on the main editor thread.
    unsafe {
        let saved = *WRAPSCAN != 0;
        let mut returned = 0;
        'pair: {
            let mut middle_buffer = [0u8; 65];
            let mut end_buffer = [0u8; 65];
            let start = funcs_retired::native::tv_get_string_chk(&args[0]);
            let middle =
                crate::value::reovim_tv_get_string_buf_chk(&args[1], middle_buffer.as_mut_ptr());
            let end = crate::value::reovim_tv_get_string_buf_chk(&args[2], end_buffer.as_mut_ptr());
            if start.is_null() || middle.is_null() || end.is_null() {
                break 'pair;
            }
            let mut flags = 0;
            let direction =
                remaining_builtins::reovim_remaining_search_flags(&args[3], Some(&mut flags));
            if direction == 0 {
                break 'pair;
            }
            if invalid_pair_flags(flags) {
                crate::value::expression::evaluator::rpc_builtins::rpc_builtins_funcs_retired::rpc_invalid(core::ffi::CStr::from_ptr(funcs_retired::native::tv_get_string(&args[3]).cast()));
                break 'pair;
            }
            if flags & REPEAT != 0 {
                *WRAPSCAN = 0;
            }
            let mut stop = 0;
            let mut limit = 0;
            let mut skip: Option<&Value> = None;
            if args[3].kind != UNKNOWN && args[4].kind != UNKNOWN {
                skip = Some(&args[4]);
                if args[5].kind != UNKNOWN {
                    stop = crate::value::reovim_tv_get_number_chk(&args[5], ptr::null_mut()) as i32;
                    if stop < 0 {
                        crate::value::expression::evaluator::rpc_builtins::rpc_builtins_funcs_retired::rpc_invalid(core::ffi::CStr::from_ptr(funcs_retired::native::tv_get_string(&args[5]).cast()));
                        break 'pair;
                    }
                    if args[6].kind != UNKNOWN {
                        limit = crate::value::reovim_tv_get_number_chk(&args[6], ptr::null_mut());
                        if limit < 0 {
                            crate::value::expression::evaluator::rpc_builtins::rpc_builtins_funcs_retired::rpc_invalid(core::ffi::CStr::from_ptr(funcs_retired::native::tv_get_string(&args[6]).cast()));
                            break 'pair;
                        }
                    }
                }
            }
            returned = reovim_search_pair(
                core::ffi::CStr::from_ptr(start.cast()),
                core::ffi::CStr::from_ptr(middle.cast()),
                core::ffi::CStr::from_ptr(end.cast()),
                direction,
                skip,
                flags,
                matched,
                stop,
                limit,
            );
        }
        *WRAPSCAN = i32::from(saved);
        returned
    }
}
/// # Safety
/// Builtin arguments and return value follow the Native search contract.
pub unsafe extern "C" fn reovim_f_search(args: *mut Value, result: *mut Value) {
    // SAFETY: Builtin caller supplies valid 5-slot `args` array and writable `result` Value.
    unsafe {
        let mut flags = 0;
        (*result).data.number = i64::from(reovim_search_common(
            &mut *args.cast::<[Value; 5]>(),
            None,
            &mut flags,
        ));
    }
}
/// # Safety
/// Builtin arguments and return list follow the Native searchpos contract.
pub(crate) unsafe fn reovim_f_searchpos(args: *mut Value, result: *mut Value) {
    // SAFETY: Builtin caller supplies valid 5-slot `args` array and writable `result` Value.
    unsafe {
        let mut matched = zero();
        let mut flags = 0;
        let n = reovim_search_common(
            &mut *args.cast::<[Value; 5]>(),
            Some(&mut matched),
            &mut flags,
        );
        crate::value::reovim_tv_list_alloc_ret(result, 2 + isize::from(flags & SUBPAT != 0));
        let line = if n > 0 { matched.line } else { 0 };
        let col = if n > 0 { matched.column } else { 0 };
        crate::value::reovim_tv_list_append_number((*result).data.list, i64::from(line));
        crate::value::reovim_tv_list_append_number((*result).data.list, i64::from(col));
        if flags & SUBPAT != 0 {
            crate::value::reovim_tv_list_append_number((*result).data.list, i64::from(n));
        }
    }
}
/// # Safety
/// Builtin arguments follow the Native searchpair contract.
pub(crate) unsafe fn reovim_f_searchpair(args: *mut Value, result: *mut Value) {
    // SAFETY: Builtin caller supplies valid 7-slot `args` array and writable `result` Value.
    unsafe {
        (*result).data.number = i64::from(reovim_search_pair_common(
            &mut *args.cast::<[Value; 7]>(),
            None,
        ));
    }
}
/// # Safety
/// Return list is allocated before the paired search, preserving callback-visible order.
pub(crate) unsafe fn reovim_f_searchpairpos(args: *mut Value, result: *mut Value) {
    // SAFETY: Builtin caller supplies valid 7-slot `args` array and writable `result` Value.
    unsafe {
        let mut matched = zero();
        crate::value::reovim_tv_list_alloc_ret(result, 2);
        let success =
            reovim_search_pair_common(&mut *args.cast::<[Value; 7]>(), Some(&mut matched)) > 0;
        let line = if success { matched.line } else { 0 };
        let col = if success { matched.column } else { 0 };
        crate::value::reovim_tv_list_append_number((*result).data.list, i64::from(line));
        crate::value::reovim_tv_list_append_number((*result).data.list, i64::from(col));
    }
}

#[path = "search_builtins_funcs_retired.rs"]
pub mod search_builtins_funcs_retired;

#[cfg(test)]
mod tests {
    use super::{
        COLUMN, COUNT, END, KEEP, MARK, NOMOVE, NUMBER, Payload, REPEAT, SEARCH_COLUMN, SEARCH_END,
        SEARCH_START, START, STRING, SUBPAT, TypvalRef, Value, build_pair_patterns,
        invalid_pair_flags, invalid_search_flags, search_options_from_flags,
        skip_is_trivially_false,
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
}
