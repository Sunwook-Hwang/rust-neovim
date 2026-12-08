//! Region validation and extraction preserve Native buffer/virtual-selection state.
#[allow(unused_imports)]
use self::region_builtins_funcs_retired::*;
use super::*;
use crate::value::abi_types::{BlockDefinition, OperatorArguments};
use crate::value::mbyte::{self};
use reovim_features::safe_facade::DictRef as FacadeDictRef;
use reovim_state::typed_refs::{LiveBuffer, win};
type Pos = mbyte::Position;
const BUFFER: *mut *mut u8 = curbuf.get().cast();
const VIRTUAL_MODE: *mut i32 = virtual_op.get().cast();
const SELECTION: *const *const u8 = p_sel.get().cast_const().cast();

/// Pure Safe Rust parser for `getregion()`/`getregionpos()` `{type}` option (`"v"`, `"V"`, or `"\x16[width]"`).
#[inline]
pub(crate) fn parse_region_kind(bytes: &[u8]) -> Option<(i32, i32)> {
    match bytes {
        b"v" => Some((0, 0)),
        b"V" => Some((1, 0)),
        [22] => Some((2, 0)),
        [22, tail @ ..] => {
            let trimmed = tail
                .iter()
                .position(|b| !b.is_ascii_whitespace())
                .map_or(&[][..], |i| &tail[i..]);
            if trimmed.is_empty() {
                return None;
            }
            let mut width: i32 = 0;
            for &b in trimmed {
                if !b.is_ascii_digit() {
                    return None;
                }
                width = width.checked_mul(10)?.checked_add(i32::from(b - b'0'))?;
            }
            (width > 0).then_some((2, width))
        }
        _ => None,
    }
}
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
    safe_tv::ListOut::alloc_ret(result, -3);
    if args.len() < 2 {
        return 0;
    }
    // SAFETY: `args`, `first`, `last`, and editor globals are valid on the main thread.
    unsafe {
        if super::super::reovim_tv_check_for_list_arg(args.as_mut_ptr(), 0) == 0
            || super::super::reovim_tv_check_for_list_arg(args.as_mut_ptr(), 1) == 0
            || (args.len() >= 3 && !safe_tv::check_dict_arg(args, 2))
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
        let default_excl = **SELECTION == b'e';
        let mut type_buf = [0u8; 65];
        let (exclusive, sel_type_cstr) = if let Some(arg2) = args.get(2)
            && let Some(dict) = safe_tv::dict_ref(arg2)
        {
            let dict_ref = FacadeDictRef::from_ref(dict);
            let excl = dict_ref.get_bool(c"exclusive", i32::from(default_excl));
            let sel = dict_ref.find("type").map_or(c"v", |tv| {
                safe_tv::get_string_buf(tv.as_raw(), &mut type_buf).unwrap_or(c"")
            });
            (excl, sel)
        } else {
            (default_excl, c"v")
        };
        let Some((parsed_kind, width)) = parse_region_kind(sel_type_cstr.to_bytes()) else {
            region_builtins_funcs_retired::reovim_region_diagnostic(3, 0, Some(sel_type_cstr));
            return 0;
        };
        *kind = parsed_kind;
        let buffer = if number1 != 0 {
            funcs_retired::native::buflist_findnr(number1).cast()
        } else {
            *BUFFER
        };
        let Some(buf_ref) = LiveBuffer::from_raw(buffer.cast()) else {
            region_builtins_funcs_retired::reovim_region_diagnostic(0, 0, None);
            return 0;
        };
        if !buf_ref.is_loaded() {
            region_builtins_funcs_retired::reovim_region_diagnostic(0, 0, None);
            return 0;
        }
        let line_count = buf_ref.line_count();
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
        if let Some(mut cw) = crate::value::window::host::curwin_live_mut() {
            cw.write(win::BUFFER, buffer.cast());
        }
        let curwin_ptr =
            crate::value::window::host::curwin_live().map_or(ptr::null_mut(), |w| w.as_ptr());
        *VIRTUAL_MODE = i32::from(funcs_retired::native::virtual_active(curwin_ptr.cast()));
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
                curwin_ptr.cast(),
                ptr::from_mut(first).cast(),
                &mut start1,
                ptr::null_mut(),
                &mut end1,
            );
            funcs_retired::native::getvvcol(
                curwin_ptr.cast(),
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
    // SAFETY: `args`, `result`, and buffer globals are valid on the editor main thread.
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
        let out_list = TypvalRef::from_ref(result)
            .as_list_ptr()
            .unwrap_or(ptr::null_mut());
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
            crate::value::reovim_tv_list_append_allocated_string(out_list, data);
            line = line.wrapping_add(1);
        }
        *BUFFER = saved;
        if let Some(mut cw) = crate::value::window::host::curwin_live_mut() {
            cw.write(win::BUFFER, saved.cast());
        }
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
    let allow_eol = args
        .get(2)
        .and_then(safe_tv::dict_ref)
        .is_some_and(|d| FacadeDictRef::from_ref(d).get_bool(c"eol", 0));
    // SAFETY: `args`, `result`, and buffer globals are valid on the editor main thread.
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
                if kind == 2 {
                    funcs_retired::native::block_prep(
                        (&raw mut operator).cast(),
                        (&raw mut storage).cast(),
                        line_number,
                        false,
                    );
                } else {
                    funcs_retired::native::charwise_block_prep(
                        first,
                        last,
                        (&raw mut storage).cast(),
                        line_number,
                        inclusive,
                    );
                }
                if storage.remaining_fields[5] != 0 {
                    if kind == 2 {
                        left.col = (mbyte::reovim_mb_prevptr(line, storage.text).offset_from(line)
                            as i32)
                            .wrapping_add(1);
                        left.extra = storage.remaining_fields[9].wrapping_sub(
                            storage.remaining_fields[1].wrapping_sub(operator.start_column),
                        );
                    } else {
                        left.col = first.col.wrapping_add(1);
                        left.extra = first.extra;
                    }
                } else if kind == 2 && operator.start_column > storage.remaining_fields[1] {
                    left.col = i32::MAX;
                    left.extra = operator
                        .start_column
                        .wrapping_sub(storage.remaining_fields[1]);
                    storage.remaining_fields[5] = 1;
                } else if storage.start_spaces > 0 {
                    left.col = (mbyte::reovim_mb_prevptr(line, storage.text).offset_from(line)
                        as i32)
                        .wrapping_add(1);
                    left.extra = storage.remaining_fields[9].wrapping_sub(storage.start_spaces);
                } else {
                    left.col = storage.remaining_fields[0].wrapping_add(1);
                    left.extra = 0;
                }
                if storage.remaining_fields[5] != 0 {
                    right.col = left.col;
                    right.extra = left
                        .extra
                        .wrapping_add(storage.start_spaces)
                        .wrapping_add(storage.end_spaces);
                } else if storage.end_spaces > 0 {
                    right.col = storage.remaining_fields[0]
                        .wrapping_add(storage.text_length)
                        .wrapping_add(1);
                    right.extra = storage.end_spaces;
                } else {
                    right.col = storage.remaining_fields[0].wrapping_add(storage.text_length);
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
        if let Some(mut cw) = crate::value::window::host::curwin_live_mut() {
            cw.write(win::BUFFER, saved.cast());
        }
        *VIRTUAL_MODE = virtual_saved;
    }
}

#[path = "region_builtins_funcs_retired.rs"]
pub(crate) mod region_builtins_funcs_retired;

#[cfg(test)]
mod tests {
    use super::parse_region_kind;

    #[test]
    fn parse_region_kind_parses_char_line_and_block_widths() {
        assert_eq!(parse_region_kind(b"v"), Some((0, 0)));
        assert_eq!(parse_region_kind(b"V"), Some((1, 0)));
        assert_eq!(parse_region_kind(b"\x16"), Some((2, 0)));
        assert_eq!(parse_region_kind(b"\x1612"), Some((2, 12)));
        assert_eq!(parse_region_kind(b"\x160"), None);
        assert_eq!(parse_region_kind(b"\x16abc"), None);
        assert_eq!(parse_region_kind(b"x"), None);
    }
}
