//! Region validation and extraction preserve Native buffer/virtual-selection state.
#[allow(unused_imports)]
use self::region_builtins_funcs_retired::*;
use super::*;
use crate::value::abi_types::{BlockDefinition, OperatorArguments};
use crate::value::mbyte::{self};
use reovim_state::typed_refs::{BufferRef, WindowRef, buf, win};
type Pos = mbyte::Position;
const BUFFER: *mut *mut u8 = curbuf.get().cast();
const WINDOW: *const *mut u8 = curwin.get().cast_const().cast();
const VIRTUAL_MODE: *mut i32 = virtual_op.get().cast();
const SELECTION: *const *const u8 = p_sel.get().cast_const().cast();
const fn zero() -> Pos {
    Pos {
        line: 0,
        col: 0,
        extra: 0,
    }
}
fn less(a: Pos, b: Pos) -> bool {
    (a.line, a.col, a.extra) < (b.line, b.col, b.extra)
}
fn equal(a: Pos, b: Pos) -> bool {
    (a.line, a.col, a.extra) == (b.line, b.col, b.extra)
}
#[allow(clippy::too_many_arguments)]
pub(crate) fn reovim_region_positions(
    args: &mut [Value],
    result: &mut Value,
    first: &mut Pos,
    last: &mut Pos,
    inclusive: &mut bool,
    kind: &mut i32,
    operator: &mut OperatorArguments,
) -> i32 {
    // SAFETY: `args`, `result`, and out-params are valid references on the editor main thread.
    unsafe {
        crate::value::reovim_tv_list_alloc_ret(result, -3);
        if args.len() < 2
            || super::super::reovim_tv_check_for_list_arg(args.as_mut_ptr(), 0) == 0
            || super::super::reovim_tv_check_for_list_arg(args.as_mut_ptr(), 1) == 0
            || (args.len() >= 3
                && super::super::reovim_tv_check_for_dict_arg(args.as_mut_ptr(), 2) == 0)
        {
            return 0;
        }
        let mut number1 = -1;
        let mut number2 = -1;
        if reovim_list2fpos(
            &mut args[0],
            ptr::from_mut(first).cast(),
            &mut number1,
            ptr::null_mut(),
            false,
        ) != 1
            || reovim_list2fpos(
                &mut args[1],
                ptr::from_mut(last).cast(),
                &mut number2,
                ptr::null_mut(),
                false,
            ) != 1
            || number1 != number2
        {
            return 0;
        }
        let exclusive;
        let mut selection_type = c"v".as_ptr().cast::<u8>();
        if let Some(arg2) = args.get(2)
            && arg2.kind == DICT
        {
            let dict = arg2.data.dict;
            exclusive = crate::value::reovim_tv_dict_get_bool(
                dict,
                c"exclusive".as_ptr().cast(),
                i32::from(**SELECTION == b'e'),
            ) != 0;
            let text =
                funcs_retired::native::tv_dict_get_string(dict, c"type".as_ptr().cast(), false);
            if !text.is_null() {
                selection_type = text;
            }
        } else {
            exclusive = **SELECTION == b'e';
        }
        let mut width = 0;
        if *selection_type == b'v' && *selection_type.add(1) == 0 {
            *kind = 0;
        } else if *selection_type == b'V' && *selection_type.add(1) == 0 {
            *kind = 1;
        } else if *selection_type == 22 {
            let mut tail = selection_type.add(1).cast_mut();
            if *tail != 0 {
                width = super::super::text::reovim_getdigits_int(&mut tail, false, 0);
                if width <= 0 || *tail != 0 {
                    region_builtins_funcs_retired::reovim_region_diagnostic(
                        3,
                        0,
                        Some(core::ffi::CStr::from_ptr(selection_type.cast())),
                    );
                    return 0;
                }
            }
            *kind = 2;
        } else {
            region_builtins_funcs_retired::reovim_region_diagnostic(
                3,
                0,
                Some(core::ffi::CStr::from_ptr(selection_type.cast())),
            );
            return 0;
        }
        let buffer = if number1 != 0 {
            funcs_retired::native::buflist_findnr(number1).cast()
        } else {
            *BUFFER
        };
        let Some(buf_ref) = BufferRef::from_raw(buffer.cast()) else {
            region_builtins_funcs_retired::reovim_region_diagnostic(0, 0, None);
            return 0;
        };
        if buf_ref.read(buf::MEMFILE).is_null() {
            region_builtins_funcs_retired::reovim_region_diagnostic(0, 0, None);
            return 0;
        }
        let line_count = buf_ref.read(buf::LINES);
        for position in [&mut *first, &mut *last] {
            if position.line < 1 || position.line > line_count {
                region_builtins_funcs_retired::reovim_region_diagnostic(1, position.line, None);
                return 0;
            }
            if position.col == i32::MAX {
                position.col = funcs_retired::native::ml_get_buf_len(buffer.cast(), position.line)
                    .wrapping_add(1);
            } else if position.col < 1
                || position.col
                    > funcs_retired::native::ml_get_buf_len(buffer.cast(), position.line)
                        .wrapping_add(1)
            {
                region_builtins_funcs_retired::reovim_region_diagnostic(2, position.col, None);
                return 0;
            }
        }
        *BUFFER = buffer;
        WindowRef::from_raw_unchecked((*WINDOW).cast()).write(win::BUFFER, (*BUFFER).cast());
        *VIRTUAL_MODE = i32::from(funcs_retired::native::virtual_active((*WINDOW).cast()));
        first.col = first.col.wrapping_sub(1);
        last.col = last.col.wrapping_sub(1);
        if !less(*first, *last) {
            core::mem::swap(first, last);
        }
        if *kind == 0 {
            if exclusive && !equal(*first, *last) {
                *inclusive =
                    !funcs_retired::native::unadjust_for_sel_inner(ptr::from_mut(last).cast());
            }
            if *inclusive && *VIRTUAL_MODE == 0 && *funcs_retired::native::ml_get_pos(last) == 0 {
                *inclusive = false;
            }
        } else if *kind == 2 {
            let (mut start1, mut end1, mut start2, mut end2) = (0, 0, 0, 0);
            let saved = funcs_retired::native::reset_lbr();
            funcs_retired::native::getvvcol(
                *WINDOW.cast(),
                ptr::from_mut(first).cast(),
                &mut start1,
                ptr::null_mut(),
                &mut end1,
            );
            funcs_retired::native::getvvcol(
                *WINDOW.cast(),
                ptr::from_mut(last).cast(),
                &mut start2,
                ptr::null_mut(),
                &mut end2,
            );
            funcs_retired::native::restore_lbr(saved);
            operator.motion = 2;
            operator.inclusive = true;
            operator.operation = 0;
            operator.start = *first;
            operator.end = *last;
            operator.start_column = start1.min(start2);
            operator.end_column = if width > 0 {
                operator.start_column.wrapping_add(width).wrapping_sub(1)
            } else if exclusive && end1 < start2 && start2 > 0 && end2 > end1 {
                start2 - 1
            } else {
                end1.max(end2)
            };
        }
        let length = crate::grapheme::reovim_utfc_ptr2len(
            funcs_retired::native::ml_get_pos(last),
            crate::value::mbyte::retired::utf_composinglike,
        );
        if length > 1 {
            last.col = last.col.wrapping_add(length - 1);
        }
        1
    }
}
pub(crate) fn reovim_region_strings(args: &mut [Value], result: &mut Value) {
    // SAFETY: `args` and `result` are valid references on the editor main thread.
    unsafe {
        let saved = *BUFFER;
        let virtual_saved = *VIRTUAL_MODE;
        let mut first = zero();
        let mut last = zero();
        let mut inclusive = true;
        let mut kind = -1;
        let mut operator = empty_operator_args();
        if reovim_region_positions(
            args,
            result,
            &mut first,
            &mut last,
            &mut inclusive,
            &mut kind,
            &mut operator,
        ) == 0
        {
            return;
        }
        let mut line = first.line;
        while line <= last.line {
            let data = if kind != 2 && (kind == 1 || (first.line < line && line < last.line)) {
                let text = funcs_retired::native::ml_get(line);
                let length = funcs_retired::native::ml_get_len(line) as usize;
                duplicate(text, length)
            } else {
                let mut block = empty_block_def();
                if kind == 2 {
                    funcs_retired::native::block_prep(
                        (&raw mut operator).cast(),
                        (&raw mut block).cast(),
                        line,
                        false,
                    );
                } else {
                    funcs_retired::native::charwise_block_prep(
                        first,
                        last,
                        (&raw mut block).cast(),
                        line,
                        inclusive,
                    );
                }
                crate::value::builtin::reovim_builtin_block_string(&block).data
            };
            debug_assert!(!data.is_null());
            crate::value::reovim_tv_list_append_allocated_string(result.data.list, data);
            line = line.wrapping_add(1);
        }
        *BUFFER = saved;
        WindowRef::from_raw_unchecked((*WINDOW).cast()).write(win::BUFFER, (*BUFFER).cast());
        *VIRTUAL_MODE = virtual_saved;
    }
}

#[inline]
const fn empty_operator_args() -> OperatorArguments {
    OperatorArguments {
        operation: 0,
        register: 0,
        motion: 0,
        force: 0,
        use_register_one: false,
        inclusive: false,
        end_adjusted: false,
        start: zero(),
        end: zero(),
        cursor_start: zero(),
        line_count: 0,
        empty: false,
        visual: false,
        start_column: 0,
        end_column: 0,
        previous_operator_count: 0,
        previous_count: 0,
        exclude_whitespace: false,
    }
}

#[inline]
const fn empty_block_def() -> BlockDefinition {
    BlockDefinition {
        start_spaces: 0,
        end_spaces: 0,
        text_length: 0,
        text: ptr::null_mut(),
        remaining_fields: [0; 10],
    }
}

pub(crate) fn reovim_region_ranges(args: &mut [Value], result: &mut Value) {
    // SAFETY: `args` and `result` are valid references on the editor main thread.
    unsafe {
        let saved = *BUFFER;
        let virtual_saved = *VIRTUAL_MODE;
        let mut first = zero();
        let mut last = zero();
        let mut inclusive = true;
        let mut kind = -1;
        let mut operator = empty_operator_args();
        if reovim_region_positions(
            args,
            result,
            &mut first,
            &mut last,
            &mut inclusive,
            &mut kind,
            &mut operator,
        ) == 0
        {
            return;
        }
        let allow_eol = args.get(2).is_some_and(|arg2| {
            arg2.kind == DICT
                && crate::value::reovim_tv_dict_get_bool(arg2.data.dict, c"eol".as_ptr().cast(), 0)
                    != 0
        });
        let mut line_number = first.line;
        while line_number <= last.line {
            let mut left = zero();
            let mut right = zero();
            let line = funcs_retired::native::ml_get(line_number);
            let line_length = funcs_retired::native::ml_get_len(line_number);
            if kind == 1 {
                left.col = 1;
                left.extra = 0;
                right.col = i32::MAX;
                right.extra = 0;
            } else {
                let mut storage = empty_block_def();
                let block: *mut BlockDefinition = &mut storage;
                if kind == 2 {
                    funcs_retired::native::block_prep(
                        (&raw mut operator).cast(),
                        block.cast(),
                        line_number,
                        false,
                    );
                } else {
                    funcs_retired::native::charwise_block_prep(
                        first,
                        last,
                        block.cast(),
                        line_number,
                        inclusive,
                    );
                }
                if (*block).remaining_fields[5] != 0 {
                    if kind == 2 {
                        left.col = (mbyte::reovim_mb_prevptr(line, (*block).text).offset_from(line)
                            as i32)
                            .wrapping_add(1);
                        left.extra = (*block).remaining_fields[9].wrapping_sub(
                            (*block).remaining_fields[1].wrapping_sub(operator.start_column),
                        );
                    } else {
                        left.col = first.col.wrapping_add(1);
                        left.extra = first.extra;
                    }
                } else if kind == 2 && operator.start_column > (*block).remaining_fields[1] {
                    left.col = i32::MAX;
                    left.extra = operator
                        .start_column
                        .wrapping_sub((*block).remaining_fields[1]);
                    (*block).remaining_fields[5] = 1;
                } else if (*block).start_spaces > 0 {
                    left.col = (mbyte::reovim_mb_prevptr(line, (*block).text).offset_from(line)
                        as i32)
                        .wrapping_add(1);
                    left.extra = (*block).remaining_fields[9].wrapping_sub((*block).start_spaces);
                } else {
                    left.col = (*block).remaining_fields[0].wrapping_add(1);
                    left.extra = 0;
                }
                if (*block).remaining_fields[5] != 0 {
                    right.col = left.col;
                    right.extra = left
                        .extra
                        .wrapping_add((*block).start_spaces)
                        .wrapping_add((*block).end_spaces);
                } else if (*block).end_spaces > 0 {
                    right.col = (*block).remaining_fields[0]
                        .wrapping_add((*block).text_length)
                        .wrapping_add(1);
                    right.extra = (*block).end_spaces;
                } else {
                    right.col = (*block).remaining_fields[0].wrapping_add((*block).text_length);
                    right.extra = 0;
                }
            }
            if !allow_eol && left.col > line_length {
                left.col = 0;
                left.extra = 0;
            } else if left.col > line_length.wrapping_add(1) {
                left.col = line_length.wrapping_add(1);
            }
            if !allow_eol && right.col > line_length {
                right.col = if left.col == 0 { 0 } else { line_length };
                right.extra = 0;
            } else if right.col > line_length.wrapping_add(1) {
                right.col = line_length.wrapping_add(1);
            }
            left.line = line_number;
            right.line = line_number;
            crate::value::builtin::reovim_builtin_region_range(result, left, right);
            line_number = line_number.wrapping_add(1);
        }
        *BUFFER = saved;
        WindowRef::from_raw_unchecked((*WINDOW).cast()).write(win::BUFFER, (*BUFFER).cast());
        *VIRTUAL_MODE = virtual_saved;
    }
}

#[path = "region_builtins_funcs_retired.rs"]
pub(crate) mod region_builtins_funcs_retired;
