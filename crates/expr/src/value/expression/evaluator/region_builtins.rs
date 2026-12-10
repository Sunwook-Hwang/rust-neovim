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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RegionKind {
    Charwise,
    Linewise,
    Blockwise { width: i32 },
}

impl RegionKind {
    const fn from_parsed(kind: i32, width: i32) -> Self {
        match kind {
            1 => Self::Linewise,
            2 => Self::Blockwise { width },
            _ => Self::Charwise,
        }
    }
}

struct RegionSetup {
    first: Pos,
    last: Pos,
    inclusive: bool,
    kind: RegionKind,
    operator: OperatorArguments,
}

struct RegionBlock<'a> {
    start_spaces: i32,
    end_spaces: i32,
    text_length: i32,
    text_col: i32,
    start_vcol: i32,
    is_one_char: bool,
    start_char_vcols: i32,
    text_bytes: &'a [u8],
    text_offset: usize,
}

#[inline]
fn format_block_bytes(start_spaces: i32, text: &[u8], end_spaces: i32) -> Vec<u8> {
    let start = usize::try_from(start_spaces).unwrap_or(0);
    let end = usize::try_from(end_spaces).unwrap_or(0);
    let mut bytes = Vec::with_capacity(start + text.len() + end);
    bytes.resize(start, b' ');
    bytes.extend_from_slice(text);
    bytes.resize(bytes.len() + end, b' ');
    bytes
}

#[inline]
fn prev_char_col(line_bytes: &[u8], text_offset: usize) -> i32 {
    let clamped = text_offset.min(line_bytes.len());
    let prev_byte = if clamped > 0 {
        let pos = clamped - 1;
        pos.saturating_sub(mbyte::utf_head_off_slice(line_bytes, pos))
    } else {
        0
    };
    (prev_byte as i32).wrapping_add(1)
}

fn compute_region_range(
    kind: RegionKind,
    first: Pos,
    start_column: i32,
    line_number: i32,
    line_bytes: &[u8],
    block: Option<&RegionBlock<'_>>,
    allow_eol: bool,
) -> (Pos, Pos) {
    let line_length = line_bytes.len() as i32;
    let mut left = zero();
    let mut right = zero();
    if kind == RegionKind::Linewise {
        left.col = 1;
        left.extra = 0;
        right.col = i32::MAX;
        right.extra = 0;
    } else if let Some(block) = block {
        let is_block = matches!(kind, RegionKind::Blockwise { .. });
        let mut is_one_char = block.is_one_char;
        if is_one_char {
            if is_block {
                left.col = prev_char_col(line_bytes, block.text_offset);
                left.extra = block
                    .start_char_vcols
                    .wrapping_sub(block.start_vcol.wrapping_sub(start_column));
            } else {
                left.col = first.col.wrapping_add(1);
                left.extra = first.extra;
            }
        } else if is_block && start_column > block.start_vcol {
            left.col = i32::MAX;
            left.extra = start_column.wrapping_sub(block.start_vcol);
            is_one_char = true;
        } else if block.start_spaces > 0 {
            left.col = prev_char_col(line_bytes, block.text_offset);
            left.extra = block.start_char_vcols.wrapping_sub(block.start_spaces);
        } else {
            left.col = block.text_col.wrapping_add(1);
            left.extra = 0;
        }
        if is_one_char {
            right.col = left.col;
            right.extra = left
                .extra
                .wrapping_add(block.start_spaces)
                .wrapping_add(block.end_spaces);
        } else if block.end_spaces > 0 {
            right.col = block
                .text_col
                .wrapping_add(block.text_length)
                .wrapping_add(1);
            right.extra = block.end_spaces;
        } else {
            right.col = block.text_col.wrapping_add(block.text_length);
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
    (left, right)
}

fn resolve_region_setup(args: &mut [Value]) -> Option<RegionSetup> {
    if args.len() < 2 {
        return None;
    }
    if super::super::argument::<{ 1 << LIST }, false>(
        &args[0],
        0,
        c"E1211: List required for argument %d",
    ) == 0
        || super::super::argument::<{ 1 << LIST }, false>(
            &args[1],
            1,
            c"E1211: List required for argument %d",
        ) == 0
        || (args.len() >= 3 && !safe_tv::check_dict_arg(args, 2))
    {
        return None;
    }
    let mut first = zero();
    let mut last = zero();
    let mut inclusive = true;
    let mut operator = empty_operator_args();

    // SAFETY: `args` contains validated position lists on the main thread; `reovim_list2fpos`,
    // editor selection/buffer/virtual-mode globals, and memline/cursor queries obey C invariants.
    unsafe {
        let mut number1 = -1;
        let mut number2 = -1;
        if reovim_list2fpos(
            &mut args[0],
            ptr::from_mut(&mut first).cast(),
            &mut number1,
            ptr::null_mut(),
            false,
        ) != 1
            || reovim_list2fpos(
                &mut args[1],
                ptr::from_mut(&mut last).cast(),
                &mut number2,
                ptr::null_mut(),
                false,
            ) != 1
            || number1 != number2
        {
            return None;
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
            return None;
        };
        let kind = RegionKind::from_parsed(parsed_kind, width);
        let buf_ref = if number1 != 0 {
            LiveBuffer::from_raw(funcs_retired::native::buflist_findnr(number1))
        } else {
            crate::value::window::host::curbuf_live()
        };
        let Some(buf_ref) = buf_ref else {
            region_builtins_funcs_retired::reovim_region_diagnostic(0, 0, None);
            return None;
        };
        if !buf_ref.is_loaded() {
            region_builtins_funcs_retired::reovim_region_diagnostic(0, 0, None);
            return None;
        }
        let buffer: *mut u8 = buf_ref.as_ptr().cast();
        let line_count = buf_ref.line_count();
        for position in [&mut first, &mut last] {
            if position.line < 1 || position.line > line_count {
                region_builtins_funcs_retired::reovim_region_diagnostic(1, position.line, None);
                return None;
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
                return None;
            }
        }
        *BUFFER = buffer;
        if let Some(mut cw) = crate::value::window::host::curwin_live_mut() {
            cw.write(win::BUFFER, buffer.cast());
        }
        let curwin_ptr =
            crate::value::window::host::curwin_live().map_or(ptr::null_mut(), |w| w.as_ptr());
        reovim_base::editor_globals::set_virtual_op(i32::from(
            funcs_retired::native::virtual_active(curwin_ptr.cast()),
        ));
        first.col = first.col.wrapping_sub(1);
        last.col = last.col.wrapping_sub(1);
        if !less(first, last) {
            core::mem::swap(&mut first, &mut last);
        }
        match kind {
            RegionKind::Charwise => {
                if exclusive && !equal(first, last) {
                    inclusive = !funcs_retired::native::unadjust_for_sel_inner(
                        ptr::from_mut(&mut last).cast(),
                    );
                }
                if inclusive
                    && reovim_base::editor_globals::virtual_op() == 0
                    && *funcs_retired::native::ml_get_pos(&last) == 0
                {
                    inclusive = false;
                }
            }
            RegionKind::Blockwise { width } => {
                let (mut start1, mut end1, mut start2, mut end2) = (0, 0, 0, 0);
                let saved = funcs_retired::native::reset_lbr();
                funcs_retired::native::getvvcol(
                    curwin_ptr.cast(),
                    ptr::from_mut(&mut first).cast(),
                    &mut start1,
                    ptr::null_mut(),
                    &mut end1,
                );
                funcs_retired::native::getvvcol(
                    curwin_ptr.cast(),
                    ptr::from_mut(&mut last).cast(),
                    &mut start2,
                    ptr::null_mut(),
                    &mut end2,
                );
                funcs_retired::native::restore_lbr(saved);
                operator.motion = 2;
                operator.inclusive = true;
                operator.operation = 0;
                operator.start = first;
                operator.end = last;
                operator.start_column = start1.min(start2);
                operator.end_column = if width > 0 {
                    operator.start_column.wrapping_add(width).wrapping_sub(1)
                } else if exclusive && end1 < start2 && start2 > 0 && end2 > end1 {
                    start2 - 1
                } else {
                    end1.max(end2)
                };
            }
            RegionKind::Linewise => {}
        }
        let length = crate::grapheme::reovim_utfc_ptr2len(
            funcs_retired::native::ml_get_pos(&last),
            crate::value::mbyte::retired::utf_composinglike,
        );
        if length > 1 {
            last.col = last.col.wrapping_add(length - 1);
        }
        Some(RegionSetup {
            first,
            last,
            inclusive,
            kind,
            operator,
        })
    }
}

fn for_each_region_line(
    args: &mut [Value],
    need_block: impl Fn(RegionKind, Pos, Pos, i32) -> bool,
    need_line: impl Fn(bool) -> bool,
    mut visit: impl FnMut(&RegionSetup, i32, &[u8], Option<&RegionBlock<'_>>),
) {
    // SAFETY: Saves/restores main-thread `curbuf`/`virtual_op` around region traversal and
    // reads valid memline buffers and `BlockDefinition` pointers for each validated line.
    unsafe {
        let saved = *BUFFER;
        let virtual_saved = reovim_base::editor_globals::virtual_op();
        let Some(mut setup) = resolve_region_setup(args) else {
            return;
        };
        for line_number in setup.first.line..=setup.last.line {
            let mut storage = empty_block_def();
            let has_block = need_block(setup.kind, setup.first, setup.last, line_number);
            if has_block {
                if matches!(setup.kind, RegionKind::Blockwise { .. }) {
                    funcs_retired::native::block_prep(
                        (&raw mut setup.operator).cast(),
                        (&raw mut storage).cast(),
                        line_number,
                        false,
                    );
                } else {
                    funcs_retired::native::charwise_block_prep(
                        setup.first,
                        setup.last,
                        (&raw mut storage).cast(),
                        line_number,
                        setup.inclusive,
                    );
                }
            }
            let (line_ptr, line_bytes) = if need_line(has_block) {
                let ptr = funcs_retired::native::ml_get(line_number);
                let len = funcs_retired::native::ml_get_len(line_number).max(0) as usize;
                let slice = if ptr.is_null() || len == 0 {
                    &[][..]
                } else {
                    core::slice::from_raw_parts(ptr, len)
                };
                (ptr, slice)
            } else {
                (ptr::null_mut(), &[][..])
            };
            let block = has_block.then(|| {
                let text_len = usize::try_from(storage.text_length).unwrap_or(0);
                let text_bytes = if storage.text.is_null() || text_len == 0 {
                    &[][..]
                } else {
                    core::slice::from_raw_parts(storage.text, text_len)
                };
                let text_offset = if !line_ptr.is_null()
                    && !storage.text.is_null()
                    && storage.text.cast_const() > line_ptr.cast_const()
                {
                    (storage.text.cast_const().offset_from(line_ptr.cast_const()) as usize)
                        .min(line_bytes.len())
                } else {
                    0
                };
                RegionBlock {
                    start_spaces: storage.start_spaces,
                    end_spaces: storage.end_spaces,
                    text_length: storage.text_length,
                    text_col: storage.remaining_fields[0],
                    start_vcol: storage.remaining_fields[1],
                    is_one_char: storage.remaining_fields[5] != 0,
                    start_char_vcols: storage.remaining_fields[9],
                    text_bytes,
                    text_offset,
                }
            });
            visit(&setup, line_number, line_bytes, block.as_ref());
        }
        *BUFFER = saved;
        if let Some(mut cw) = crate::value::window::host::curwin_live_mut() {
            cw.write(win::BUFFER, saved.cast());
        }
        reovim_base::editor_globals::set_virtual_op(virtual_saved);
    }
}

pub(crate) fn reovim_region_strings(args: &mut [Value], result: &mut Value) {
    let mut out_list = result.alloc_list(-3);
    for_each_region_line(
        args,
        |kind, first, last, line| {
            matches!(kind, RegionKind::Blockwise { .. })
                || (kind == RegionKind::Charwise && (line == first.line || line == last.line))
        },
        |has_block| !has_block,
        |_, _, line_bytes, block| {
            let Some(list) = out_list.as_mut() else {
                return;
            };
            match block {
                None => list.append_bytes(line_bytes),
                Some(block) => {
                    let bytes =
                        format_block_bytes(block.start_spaces, block.text_bytes, block.end_spaces);
                    list.append_bytes(&bytes);
                }
            }
        },
    );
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
    safe_tv::ListOut::alloc_ret(result, -3);
    for_each_region_line(
        args,
        |kind, _, _, _| kind != RegionKind::Linewise,
        |_| true,
        |setup, line_number, line_bytes, block| {
            let (left, right) = compute_region_range(
                setup.kind,
                setup.first,
                setup.operator.start_column,
                line_number,
                line_bytes,
                block,
                allow_eol,
            );
            crate::value::builtin::reovim_builtin_region_range(result, left, right);
        },
    );
}

#[path = "region_builtins_funcs_retired.rs"]
pub(crate) mod region_builtins_funcs_retired;

#[cfg(test)]
mod tests {
    use super::{
        Pos, RegionBlock, RegionKind, compute_region_range, format_block_bytes, parse_region_kind,
        prev_char_col,
    };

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

    #[test]
    fn format_block_bytes_pads_spaces_around_slice() {
        assert_eq!(format_block_bytes(2, b"abc", 3), b"  abc   ");
        assert_eq!(format_block_bytes(-1, b"x", -5), b"x");
        assert_eq!(format_block_bytes(3, b"", 0), b"   ");
    }

    #[test]
    fn prev_char_col_steps_back_by_utf8_character() {
        let line = "aé中x".as_bytes();
        assert_eq!(prev_char_col(line, 0), 1);
        assert_eq!(prev_char_col(line, 1), 1);
        assert_eq!(prev_char_col(line, 3), 2);
        assert_eq!(prev_char_col(line, 6), 4);
    }

    #[test]
    fn compute_region_range_handles_linewise_charwise_and_blockwise() {
        let line = b"abcd";
        let first = Pos {
            line: 1,
            col: 1,
            extra: 0,
        };
        let (l, r) = compute_region_range(RegionKind::Linewise, first, 0, 2, line, None, false);
        assert_eq!((l.line, l.col, l.extra), (2, 1, 0));
        assert_eq!((r.line, r.col, r.extra), (2, 4, 0));

        let (_, r_eol) = compute_region_range(RegionKind::Linewise, first, 0, 2, line, None, true);
        assert_eq!((r_eol.line, r_eol.col, r_eol.extra), (2, 5, 0));

        let block = RegionBlock {
            start_spaces: 0,
            end_spaces: 2,
            text_length: 2,
            text_col: 2,
            start_vcol: 2,
            is_one_char: false,
            start_char_vcols: 0,
            text_bytes: b"cd",
            text_offset: 2,
        };
        let (bl, br) = compute_region_range(
            RegionKind::Blockwise { width: 0 },
            first,
            4,
            1,
            line,
            Some(&block),
            false,
        );
        assert_eq!((bl.col, bl.extra), (0, 0));
        assert_eq!((br.col, br.extra), (0, 0));
    }
}
