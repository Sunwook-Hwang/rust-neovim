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
const WRAPSCAN: *mut i32 = (&raw mut p_ws).cast();
const CPOPTIONS: *mut *mut u8 = (&raw mut p_cpo).cast();
const EMPTY_OPTION: *mut u8 = (&raw mut empty_string_option).cast();
const WINDOW: *const *mut u8 = (&raw const curwin).cast();
const BUFFER: *const *mut c_void = (&raw const curbuf).cast();
const CURSOR: usize = 136;
const WANTED: usize = 152;
use crate::ffi::libc_ext::snprintf;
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
unsafe fn values() -> *const ValueHost {
    &raw const crate::value::typval_retired::reovim_value_host
}
unsafe fn cursor() -> *mut Position {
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
/// # Safety
/// Arguments, positions and live Native window/buffer pointers satisfy search's contract.
pub unsafe extern "C" fn reovim_search_common(
    args: *mut Value,
    matched: *mut Position,
    output_flags: *mut i32,
) -> i32 {
    unsafe {
        let saved_wrap = *WRAPSCAN != 0;
        let mut returned = 0;
        'search: {
            let pattern = funcs_retired::native::tv_get_string(args);
            let direction =
                remaining_builtins::reovim_remaining_search_flags(args.add(1), output_flags);
            if direction == 0 {
                break 'search;
            }
            let flags = *output_flags;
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
            let mut stop = 0;
            let mut limit = 0;
            let mut use_skip = false;
            if (*args.add(1)).kind != UNKNOWN && (*args.add(2)).kind != UNKNOWN {
                stop =
                    crate::value::reovim_tv_get_number_chk(values(), args.add(2), ptr::null_mut())
                        as i32;
                if stop < 0 {
                    break 'search;
                }
                if (*args.add(3)).kind != UNKNOWN {
                    limit = crate::value::reovim_tv_get_number_chk(
                        values(),
                        args.add(3),
                        ptr::null_mut(),
                    );
                    if limit < 0 {
                        break 'search;
                    }
                    use_skip = reovim_eval_expr_valid_arg(
                        (&raw const vars::retired::reovim_evaluator_host),
                        args.add(4),
                    );
                }
            }
            let mut time =
                crate::profile::reovim_profile_setlimit(limit, funcs_retired::native::os_hrtime);
            if flags & (REPEAT | COUNT) != 0 || (flags & NOMOVE != 0 && flags & MARK != 0) {
                crate::value::expression::evaluator::rpc_builtins::rpc_builtins_funcs_retired::reovim_rpc_invalid(funcs_retired::native::tv_get_string(args.add(1)));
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
                let skip = reovim_eval_expr_to_bool(
                    (&raw const vars::retired::reovim_evaluator_host),
                    args.add(4),
                    &mut error,
                );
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
                if !matched.is_null() {
                    (*matched).line = position.line;
                    (*matched).column = position.column.wrapping_add(1);
                }
                funcs_retired::native::check_cursor(*WINDOW);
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
/// # Safety
/// Patterns are live NUL-terminated strings; skip may change window and option state.
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn reovim_search_pair(
    start: *const u8,
    middle: *const u8,
    end: *const u8,
    direction: i32,
    skip: *const Value,
    flags: i32,
    matched: *mut Position,
    stop: i32,
    limit: i64,
) -> i32 {
    unsafe {
        let _v = values();
        let mut returned = 0i32;
        let mut nesting = 1i32;
        let mut options = KEEP;
        let saved_option = *CPOPTIONS;
        *CPOPTIONS = EMPTY_OPTION;
        let mut time =
            crate::profile::reovim_profile_setlimit(limit, funcs_retired::native::os_hrtime);
        let start_len = garray::string_len(start);
        let end_len = garray::string_len(end);
        let pair_size = start_len.wrapping_add(end_len).wrapping_add(17);
        let outer_size = start_len
            .wrapping_add(garray::string_len(middle))
            .wrapping_add(end_len)
            .wrapping_add(25);
        let pair = crate::allocation::xmalloc(pair_size).cast::<u8>();
        let outer = crate::allocation::xmalloc(outer_size).cast::<u8>();
        let pair_len = snprintf(
            pair,
            pair_size,
            c"\\m\\(%s\\m\\)\\|\\(%s\\m\\)".as_ptr().cast(),
            start,
            end,
        );
        let outer_len = if *middle == 0 {
            ptr::copy_nonoverlapping(pair, outer, garray::string_len(pair) + 1);
            pair_len
        } else {
            snprintf(
                outer,
                outer_size,
                c"\\m\\(%s\\m\\)\\|\\(%s\\m\\)\\|\\(%s\\m\\)"
                    .as_ptr()
                    .cast(),
                start,
                end,
                middle,
            )
        };
        if flags & START != 0 {
            options |= SEARCH_START;
        }
        let use_skip = !skip.is_null()
            && reovim_eval_expr_valid_arg((&raw const vars::retired::reovim_evaluator_host), skip);
        let saved_cursor = *cursor();
        let mut position = saved_cursor;
        let mut first = zero();
        let mut found = zero();
        let mut pattern = outer;
        search_builtins_funcs_retired::reovim_search_assert(outer_len >= 0);
        let length = outer_len as usize;
        loop {
            let mut extra = Arguments {
                stop,
                time: &mut time,
                timed_out: 0,
                wrapped: 0,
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
                    funcs_retired::native::decl(&mut position);
                } else {
                    funcs_retired::native::incl(&mut position);
                }
            }
            found = position;
            options &= !SEARCH_START;
            if use_skip {
                let old = *cursor();
                *cursor() = position;
                let mut error = false;
                let skipped = reovim_eval_expr_to_bool(
                    (&raw const vars::retired::reovim_evaluator_host),
                    skip,
                    &mut error,
                );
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
                pattern = pair;
            } else {
                nesting = nesting.wrapping_sub(1);
                if nesting == 1 {
                    pattern = outer;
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
        if !matched.is_null() {
            (*matched).line = (*cursor()).line;
            (*matched).column = (*cursor()).column.wrapping_add(1);
        }
        if flags & NOMOVE != 0 || returned == 0 {
            *cursor() = saved_cursor;
        }
        crate::allocation::xfree(pair.cast());
        crate::allocation::xfree(outer.cast());
        if *CPOPTIONS == EMPTY_OPTION {
            *CPOPTIONS = saved_option;
        } else {
            if **CPOPTIONS == 0 {
                search_builtins_funcs_retired::reovim_search_restore_option(saved_option);
            }
            funcs_retired::native::free_string_option(saved_option);
        }
        returned
    }
}
/// # Safety
/// Pair arguments follow Vimscript's optional flags/skip/line/timeout order.
pub unsafe extern "C" fn reovim_search_pair_common(
    args: *mut Value,
    matched: *mut Position,
) -> i32 {
    unsafe {
        let saved = *WRAPSCAN != 0;
        let mut returned = 0;
        'pair: {
            let mut middle_buffer = [0u8; 65];
            let mut end_buffer = [0u8; 65];
            let start = funcs_retired::native::tv_get_string_chk(args);
            let middle = crate::value::reovim_tv_get_string_buf_chk(
                values(),
                args.add(1),
                middle_buffer.as_mut_ptr(),
            );
            let end = crate::value::reovim_tv_get_string_buf_chk(
                values(),
                args.add(2),
                end_buffer.as_mut_ptr(),
            );
            if start.is_null() || middle.is_null() || end.is_null() {
                break 'pair;
            }
            let mut flags = 0;
            let direction =
                remaining_builtins::reovim_remaining_search_flags(args.add(3), &mut flags);
            if direction == 0 {
                break 'pair;
            }
            if flags & (END | SUBPAT) != 0 || (flags & NOMOVE != 0 && flags & MARK != 0) {
                crate::value::expression::evaluator::rpc_builtins::rpc_builtins_funcs_retired::reovim_rpc_invalid(funcs_retired::native::tv_get_string(args.add(3)));
                break 'pair;
            }
            if flags & REPEAT != 0 {
                *WRAPSCAN = 0;
            }
            let mut stop = 0;
            let mut limit = 0;
            let mut skip = ptr::null();
            if (*args.add(3)).kind != UNKNOWN && (*args.add(4)).kind != UNKNOWN {
                skip = args.add(4);
                if (*args.add(5)).kind != UNKNOWN {
                    stop = crate::value::reovim_tv_get_number_chk(
                        values(),
                        args.add(5),
                        ptr::null_mut(),
                    ) as i32;
                    if stop < 0 {
                        crate::value::expression::evaluator::rpc_builtins::rpc_builtins_funcs_retired::reovim_rpc_invalid(funcs_retired::native::tv_get_string(args.add(5)));
                        break 'pair;
                    }
                    if (*args.add(6)).kind != UNKNOWN {
                        limit = crate::value::reovim_tv_get_number_chk(
                            values(),
                            args.add(6),
                            ptr::null_mut(),
                        );
                        if limit < 0 {
                            crate::value::expression::evaluator::rpc_builtins::rpc_builtins_funcs_retired::reovim_rpc_invalid(funcs_retired::native::tv_get_string(args.add(6)));
                            break 'pair;
                        }
                    }
                }
            }
            returned = reovim_search_pair(
                start, middle, end, direction, skip, flags, matched, stop, limit,
            );
        }
        *WRAPSCAN = i32::from(saved);
        returned
    }
}
/// # Safety
/// Builtin arguments and return value follow the Native search contract.
pub unsafe extern "C" fn reovim_f_search(args: *mut Value, result: *mut Value) {
    unsafe {
        let mut flags = 0;
        (*result).data.number = i64::from(reovim_search_common(args, ptr::null_mut(), &mut flags));
    }
}
/// # Safety
/// Builtin arguments and return list follow the Native searchpos contract.
pub unsafe extern "C" fn reovim_f_searchpos(args: *mut Value, result: *mut Value) {
    unsafe {
        let mut matched = zero();
        let mut flags = 0;
        let n = reovim_search_common(args, &mut matched, &mut flags);
        let v = values();
        crate::value::reovim_tv_list_alloc_ret(v, result, 2 + isize::from(flags & SUBPAT != 0));
        let line = if n > 0 { matched.line } else { 0 };
        let col = if n > 0 { matched.column } else { 0 };
        crate::value::reovim_tv_list_append_number(v, (*result).data.list, i64::from(line));
        crate::value::reovim_tv_list_append_number(v, (*result).data.list, i64::from(col));
        if flags & SUBPAT != 0 {
            crate::value::reovim_tv_list_append_number(v, (*result).data.list, i64::from(n));
        }
    }
}
/// # Safety
/// Builtin arguments follow the Native searchpair contract.
pub unsafe extern "C" fn reovim_f_searchpair(args: *mut Value, result: *mut Value) {
    unsafe {
        (*result).data.number = i64::from(reovim_search_pair_common(args, ptr::null_mut()));
    }
}
/// # Safety
/// Return list is allocated before the paired search, preserving callback-visible order.
pub unsafe extern "C" fn reovim_f_searchpairpos(args: *mut Value, result: *mut Value) {
    unsafe {
        let v = values();
        let mut matched = zero();
        crate::value::reovim_tv_list_alloc_ret(v, result, 2);
        let success = reovim_search_pair_common(args, &mut matched) > 0;
        let line = if success { matched.line } else { 0 };
        let col = if success { matched.column } else { 0 };
        crate::value::reovim_tv_list_append_number(v, (*result).data.list, i64::from(line));
        crate::value::reovim_tv_list_append_number(v, (*result).data.list, i64::from(col));
    }
}

#[path = "search_builtins_funcs_retired.rs"]
pub(crate) mod search_builtins_funcs_retired;
