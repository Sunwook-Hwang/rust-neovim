//! Region validation and extraction preserve Native buffer/virtual-selection state.
use super::super::text::TextHost;
use super::*;
use crate::input::{buffer::OperatorArguments, register::BlockDefinition};
use crate::value::{
    builtin::BuiltinHost,
    mbyte::{self, MbyteHost},
};
type Pos = mbyte::Position;
#[repr(C)]
pub struct Host {
    evaluator: *const EvaluatorHost,
    builtins: *const BuiltinHost,
    text: *const TextHost,
    mbyte: *const MbyteHost,
    buffer: *mut *mut u8,
    window: *const *mut u8,
    virtual_mode: *mut i32,
    selection: *const *const u8,
    offsets: [usize; 3],
}
unsafe fn values(h: &Host) -> *const ValueHost {
    unsafe { (*(*h.evaluator).expression).value }
}
fn zero() -> Pos {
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
/// # Safety
/// Positions and operator scratch are Native records. Only the initialized operator
/// fields are accessed; other Native scratch fields need not contain valid Rust values.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn reovim_region_positions(
    args: *mut Value,
    result: *mut Value,
    first: *mut Pos,
    last: *mut Pos,
    inclusive: *mut bool,
    kind: *mut i32,
    operator: *mut OperatorArguments,
    host: *const Host,
) -> i32 {
    unsafe {
        let h = &*host;
        let v = values(h);
        crate::value::reovim_tv_list_alloc_ret(v, result, -3);
        if super::super::reovim_tv_check_for_list_arg((*h.evaluator).expression, args, 0) == 0
            || super::super::reovim_tv_check_for_list_arg((*h.evaluator).expression, args, 1) == 0
            || ((*args.add(2)).kind != UNKNOWN
                && super::super::reovim_tv_check_for_dict_arg((*h.evaluator).expression, args, 2)
                    == 0)
        {
            return 0;
        }
        let mut number1 = -1;
        let mut number2 = -1;
        if reovim_list2fpos(
            h.evaluator,
            args,
            first.cast(),
            &mut number1,
            ptr::null_mut(),
            false,
        ) != 1
            || reovim_list2fpos(
                h.evaluator,
                args.add(1),
                last.cast(),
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
        if (*args.add(2)).kind == DICT {
            let dict = (*args.add(2)).data.dict;
            exclusive = crate::value::reovim_tv_dict_get_bool(
                v,
                dict,
                c"exclusive".as_ptr().cast(),
                i32::from(**h.selection == b'e'),
            ) != 0;
            let text =
                funcs_retired::native::tv_dict_get_string(dict, c"type".as_ptr().cast(), false);
            if !text.is_null() {
                selection_type = text;
            }
        } else {
            exclusive = **h.selection == b'e';
        }
        let mut width = 0;
        if *selection_type == b'v' && *selection_type.add(1) == 0 {
            *kind = 0;
        } else if *selection_type == b'V' && *selection_type.add(1) == 0 {
            *kind = 1;
        } else if *selection_type == 22 {
            let mut tail = selection_type.add(1).cast_mut();
            if *tail != 0 {
                width = super::super::text::reovim_getdigits_int(h.text, &mut tail, false, 0);
                if width <= 0 || *tail != 0 {
                    region_builtins_funcs_retired::reovim_region_diagnostic(3, 0, selection_type);
                    return 0;
                }
            }
            *kind = 2;
        } else {
            region_builtins_funcs_retired::reovim_region_diagnostic(3, 0, selection_type);
            return 0;
        }
        let buffer = if number1 != 0 {
            funcs_retired::native::buflist_findnr(number1).cast()
        } else {
            *h.buffer
        };
        if buffer.is_null() || (*buffer.add(h.offsets[0]).cast::<*mut c_void>()).is_null() {
            region_builtins_funcs_retired::reovim_region_diagnostic(0, 0, ptr::null());
            return 0;
        }
        for position in [first, last] {
            if (*position).line < 1 || (*position).line > *buffer.add(h.offsets[1]).cast::<i32>() {
                region_builtins_funcs_retired::reovim_region_diagnostic(
                    1,
                    (*position).line,
                    ptr::null(),
                );
                return 0;
            }
            if (*position).col == i32::MAX {
                (*position).col =
                    funcs_retired::native::ml_get_buf_len(buffer, (*position).line).wrapping_add(1);
            } else if (*position).col < 1
                || (*position).col
                    > funcs_retired::native::ml_get_buf_len(buffer, (*position).line)
                        .wrapping_add(1)
            {
                region_builtins_funcs_retired::reovim_region_diagnostic(
                    2,
                    (*position).col,
                    ptr::null(),
                );
                return 0;
            }
        }
        *h.buffer = buffer;
        *(*h.window).add(h.offsets[2]).cast::<*mut u8>() = *h.buffer;
        *h.virtual_mode = i32::from(funcs_retired::native::virtual_active((*h.window).cast()));
        (*first).col = (*first).col.wrapping_sub(1);
        (*last).col = (*last).col.wrapping_sub(1);
        if !less(*first, *last) {
            ptr::swap(first, last);
        }
        if *kind == 0 {
            if exclusive && !equal(*first, *last) {
                *inclusive = !funcs_retired::native::unadjust_for_sel_inner(last);
            }
            if *inclusive && *h.virtual_mode == 0 && *funcs_retired::native::ml_get_pos(last) == 0 {
                *inclusive = false;
            }
        } else if *kind == 2 {
            let (mut start1, mut end1, mut start2, mut end2) = (0, 0, 0, 0);
            let saved = funcs_retired::native::reset_lbr();
            funcs_retired::native::getvvcol(
                *h.window,
                first,
                &mut start1,
                ptr::null_mut(),
                &mut end1,
            );
            funcs_retired::native::getvvcol(
                *h.window,
                last,
                &mut start2,
                ptr::null_mut(),
                &mut end2,
            );
            funcs_retired::native::restore_lbr(saved);
            (*operator).motion = 2;
            (*operator).inclusive = true;
            (*operator).operation = 0;
            (*operator).start = *first;
            (*operator).end = *last;
            (*operator).start_column = start1.min(start2);
            (*operator).end_column = if width > 0 {
                (*operator).start_column.wrapping_add(width).wrapping_sub(1)
            } else if exclusive && end1 < start2 && start2 > 0 && end2 > end1 {
                start2 - 1
            } else {
                end1.max(end2)
            };
        }
        let length = crate::grapheme::reovim_utfc_ptr2len(
            funcs_retired::native::ml_get_pos(last),
            (*h.mbyte).compose,
        );
        if length > 1 {
            (*last).col = (*last).col.wrapping_add(length - 1);
        }
        1
    }
}
/// # Safety
/// Region result receives allocated Native strings; scratch buffers retain their ABI layout.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_region_strings(
    args: *mut Value,
    result: *mut Value,
    host: *const Host,
) {
    unsafe {
        let h = &*host;
        let saved = *h.buffer;
        let virtual_saved = *h.virtual_mode;
        let mut first = zero();
        let mut last = zero();
        let mut inclusive = true;
        let mut kind = -1;
        let mut operator = core::mem::MaybeUninit::<OperatorArguments>::uninit();
        if reovim_region_positions(
            args,
            result,
            &mut first,
            &mut last,
            &mut inclusive,
            &mut kind,
            operator.as_mut_ptr(),
            h,
        ) == 0
        {
            return;
        }
        let mut line = first.line;
        while line <= last.line {
            let data = if kind != 2 && (kind == 1 || (first.line < line && line < last.line)) {
                let text = funcs_retired::native::ml_get(line);
                let length = funcs_retired::native::ml_get_len(line) as usize;
                duplicate(&*values(h), text, length)
            } else {
                let mut block = core::mem::MaybeUninit::<BlockDefinition>::uninit();
                if kind == 2 {
                    funcs_retired::native::block_prep(
                        operator.as_mut_ptr(),
                        block.as_mut_ptr(),
                        line,
                        false,
                    );
                } else {
                    funcs_retired::native::charwise_block_prep(
                        first,
                        last,
                        block.as_mut_ptr(),
                        line,
                        inclusive,
                    );
                }
                crate::value::builtin::reovim_builtin_block_string(
                    h.builtins,
                    block.as_ptr().cast(),
                )
                .data
            };
            region_builtins_funcs_retired::reovim_region_assert(!data.is_null());
            crate::value::reovim_tv_list_append_allocated_string(
                values(h),
                (*result).data.list,
                data,
            );
            line = line.wrapping_add(1);
        }
        *h.buffer = saved;
        *(*h.window).add(h.offsets[2]).cast::<*mut u8>() = *h.buffer;
        *h.virtual_mode = virtual_saved;
    }
}

unsafe fn block_word(block: *mut BlockDefinition, index: usize) -> *mut i32 {
    unsafe {
        ptr::addr_of_mut!((*block).remaining_fields)
            .cast::<i32>()
            .add(index)
    }
}
/// # Safety
/// Block-preparation callbacks initialize the exact fields read below; other scratch
/// fields stay unobserved. Return positions are copied into owned Native lists.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_region_ranges(
    args: *mut Value,
    result: *mut Value,
    host: *const Host,
) {
    unsafe {
        let h = &*host;
        let saved = *h.buffer;
        let virtual_saved = *h.virtual_mode;
        let mut first = zero();
        let mut last = zero();
        let mut inclusive = true;
        let mut kind = -1;
        let mut operator = core::mem::MaybeUninit::<OperatorArguments>::uninit();
        if reovim_region_positions(
            args,
            result,
            &mut first,
            &mut last,
            &mut inclusive,
            &mut kind,
            operator.as_mut_ptr(),
            h,
        ) == 0
        {
            return;
        }
        let allow_eol = (*args.add(2)).kind == DICT
            && crate::value::reovim_tv_dict_get_bool(
                values(h),
                (*args.add(2)).data.dict,
                c"eol".as_ptr().cast(),
                0,
            ) != 0;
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
                let mut storage = core::mem::MaybeUninit::<BlockDefinition>::uninit();
                let block = storage.as_mut_ptr();
                if kind == 2 {
                    funcs_retired::native::block_prep(
                        operator.as_mut_ptr(),
                        block,
                        line_number,
                        false,
                    );
                } else {
                    funcs_retired::native::charwise_block_prep(
                        first,
                        last,
                        block,
                        line_number,
                        inclusive,
                    );
                }
                if *block_word(block, 5) != 0 {
                    if kind == 2 {
                        left.col = (mbyte::reovim_mb_prevptr(line, (*block).text, h.mbyte)
                            .offset_from(line) as i32)
                            .wrapping_add(1);
                        left.extra = (*block_word(block, 9)).wrapping_sub(
                            (*block_word(block, 1)).wrapping_sub((*operator.as_ptr()).start_column),
                        );
                    } else {
                        left.col = first.col.wrapping_add(1);
                        left.extra = first.extra;
                    }
                } else if kind == 2 && (*operator.as_ptr()).start_column > *block_word(block, 1) {
                    left.col = i32::MAX;
                    left.extra = (*operator.as_ptr())
                        .start_column
                        .wrapping_sub(*block_word(block, 1));
                    *block_word(block, 5) = 1;
                } else if (*block).start_spaces > 0 {
                    left.col = (mbyte::reovim_mb_prevptr(line, (*block).text, h.mbyte)
                        .offset_from(line) as i32)
                        .wrapping_add(1);
                    left.extra = (*block_word(block, 9)).wrapping_sub((*block).start_spaces);
                } else {
                    left.col = (*block_word(block, 0)).wrapping_add(1);
                    left.extra = 0;
                }
                if *block_word(block, 5) != 0 {
                    right.col = left.col;
                    right.extra = left
                        .extra
                        .wrapping_add((*block).start_spaces)
                        .wrapping_add((*block).end_spaces);
                } else if (*block).end_spaces > 0 {
                    right.col = (*block_word(block, 0))
                        .wrapping_add((*block).text_length)
                        .wrapping_add(1);
                    right.extra = (*block).end_spaces;
                } else {
                    right.col = (*block_word(block, 0)).wrapping_add((*block).text_length);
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
            crate::value::builtin::reovim_builtin_region_range(h.builtins, result, left, right);
            line_number = line_number.wrapping_add(1);
        }
        *h.buffer = saved;
        *(*h.window).add(h.offsets[2]).cast::<*mut u8>() = *h.buffer;
        *h.virtual_mode = virtual_saved;
    }
}

crate::foundations::layout!(
    reovim_final_layout_19,
    Host {
        evaluator,
        builtins,
        text,
        mbyte,
        buffer,
        window,
        virtual_mode,
        selection,
        offsets
    }
);

#[path = "region_builtins_funcs_retired.rs"]
pub(crate) mod region_builtins_funcs_retired;
