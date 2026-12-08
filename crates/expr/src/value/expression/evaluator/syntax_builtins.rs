//! Syntax builtin dispatch and result traversal use native syntax lookup primitives.
#![allow(non_snake_case)]
#[allow(unused_imports)]
use self::syntax_builtins_funcs_retired::*;
use super::*;
use crate::value::ValueMut;
use crate::value::expression::safe_tv;
use core::ffi::CStr;
use reovim_features::safe_facade::TypvalRef;
use reovim_state::typed_refs::win;

const OFF_WIN_CONCEALCHAR: usize = 272;

const ATTRIBUTES: [i32; 15] = [
    0x8000, 0x02, 0x10000, 0x200, 0x20000, 0x01, 0x04, 0x400, 0x80, 0x40, 0x08, 0x10, 0x28, 0x18,
    0x20,
];
const CONCEAL: i32 = 0x20000;

fn location(args: &[Value]) -> (i32, i32) {
    // SAFETY: `&args[0]` is a valid `Value` reference on the editor main thread.
    let line = unsafe { crate::value::expression::reovim_tv_get_lnum(&raw const args[0]) };
    let col = (TypvalRef::from_ref(&args[1]).get_number_or_minus_one() as i32).wrapping_sub(1);
    (line, col)
}

fn in_lines(line: i32) -> bool {
    line >= 1
        && crate::value::window::host::curbuf_live().is_some_and(|buf| line <= buf.line_count())
}

/// Pure Safe Rust resolver for `synIDattr()`'s optional `{mode}` argument.
#[inline]
pub(crate) fn resolve_syn_attr_mode(mode_byte: Option<u8>, ui_rgb: bool) -> i32 {
    if let Some(raw) = mode_byte {
        let ch = raw.to_ascii_lowercase();
        if matches!(ch, b'c' | b'g') {
            i32::from(ch)
        } else {
            0
        }
    } else if ui_rgb {
        i32::from(b'g')
    } else {
        i32::from(b'c')
    }
}

pub(crate) fn reovim_f_synID(args: &mut [Value], ret: &mut Value) {
    let (line, col) = location(args);
    let id = if let Some(trans) = TypvalRef::from_ref(&args[2]).get_number_checked()
        && in_lines(line)
        && col >= 0
        && let Some(cw) = crate::value::window::host::curwin_live()
    {
        // SAFETY: `cw` is live on the editor main thread and `line`/`col` are bounds-checked.
        unsafe {
            if col < funcs_retired::native::ml_get_len(line) {
                funcs_retired::native::syn_get_id(
                    cw.as_ptr(),
                    line,
                    col,
                    trans as i32,
                    ptr::null_mut(),
                    0,
                )
            } else {
                0
            }
        }
    } else {
        0
    };
    safe_tv::set_number(ret, i64::from(id));
}

/// Pure Safe Rust classification of the `{what}` argument to `synIDattr()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SynAttrQuery {
    Color,
    Name,
    AttrFlag(usize),
    Unknown,
}

/// Pure Safe Rust parser for `synIDattr()`'s `{what}` selector using bounds-checked byte indexing.
pub fn classify_syn_attr_query(what: &[u8]) -> SynAttrQuery {
    let lower = |i: usize| what.get(i).map_or(0, u8::to_ascii_lowercase);
    match lower(0) {
        b'b' => {
            if lower(1) == b'g' {
                SynAttrQuery::Color
            } else {
                SynAttrQuery::AttrFlag(usize::from(lower(1) != b'l'))
            }
        }
        b'c' => SynAttrQuery::AttrFlag(2),
        b'd' => SynAttrQuery::AttrFlag(3),
        b'o' => SynAttrQuery::AttrFlag(4),
        b'f' => SynAttrQuery::Color,
        b'i' => SynAttrQuery::AttrFlag(if lower(1) == b'n' { 5 } else { 6 }),
        b'n' => {
            if lower(1) == b'o' {
                SynAttrQuery::AttrFlag(7)
            } else {
                SynAttrQuery::Name
            }
        }
        b'r' => SynAttrQuery::AttrFlag(5),
        b's' => {
            if lower(1) == b'p' {
                SynAttrQuery::Color
            } else if lower(1) == b't' && lower(2) == b'r' {
                SynAttrQuery::AttrFlag(8)
            } else {
                SynAttrQuery::AttrFlag(9)
            }
        }
        b'u' => {
            if what.len() >= 9 {
                let idx = if lower(5) == b'l' {
                    10
                } else if lower(5) != b'd' {
                    11
                } else if lower(6) != b'o' {
                    12
                } else if lower(7) == b'u' {
                    13
                } else {
                    14
                };
                SynAttrQuery::AttrFlag(idx)
            } else {
                SynAttrQuery::Color
            }
        }
        _ => SynAttrQuery::Unknown,
    }
}

fn query_highlight_attr(id: i32, what: &CStr, mode: i32) -> Option<Vec<u8>> {
    let query = classify_syn_attr_query(what.to_bytes());
    if matches!(query, SynAttrQuery::Unknown) {
        return None;
    }
    // SAFETY: `what` is a valid NUL-terminated `CStr`; highlight lookup returns null or a valid NUL-terminated string.
    unsafe {
        let result = match query {
            SynAttrQuery::Color => {
                funcs_retired::native::highlight_color(id, what.as_ptr().cast(), mode)
            }
            SynAttrQuery::Name => {
                syntax_builtins_funcs_retired::syntax_builtin_name(id.wrapping_sub(1))
            }
            SynAttrQuery::AttrFlag(flag) => {
                funcs_retired::native::highlight_has_attr(id, ATTRIBUTES[flag], mode)
            }
            SynAttrQuery::Unknown => ptr::null(),
        };
        (!result.is_null()).then(|| CStr::from_ptr(result.cast()).to_bytes().to_vec())
    }
}

pub(crate) fn reovim_f_synIDattr(args: &mut [Value], ret: &mut Value) {
    let id = TypvalRef::from_ref(&args[0]).get_number_or_minus_one() as i32;
    let mut whatbuf = [0u8; 65];
    let what = safe_tv::get_string_buf(&args[1], &mut whatbuf).unwrap_or(c"");
    let mut modebuf = [0u8; 65];
    let mode_byte = args.get(2).map(|arg2| {
        safe_tv::get_string_buf(arg2, &mut modebuf)
            .unwrap_or(c"")
            .to_bytes()
            .first()
            .copied()
            .unwrap_or(0)
    });
    let ui_rgb = if mode_byte.is_none() {
        // SAFETY: `ui_rgb_attached` reads live UI state on the main editor thread.
        unsafe { funcs_retired::native::ui_rgb_attached() }
    } else {
        false
    };
    let mode = resolve_syn_attr_mode(mode_byte, ui_rgb);
    match query_highlight_attr(id, what, mode) {
        Some(bytes) => safe_tv::set_string_bytes(ret, &bytes),
        None => ValueMut::from_value(ret).set_empty_string(),
    }
}

pub(crate) fn reovim_f_synIDtrans(args: &mut [Value], ret: &mut Value) {
    let id = TypvalRef::from_ref(&args[0]).get_number_or_minus_one() as i32;
    let final_id = if id > 0 {
        // SAFETY: `syn_get_final_id` queries highlight table for valid positive `id`.
        unsafe { funcs_retired::native::syn_get_final_id(id) }
    } else {
        0
    };
    safe_tv::set_number(ret, i64::from(final_id));
}

pub(crate) fn reovim_f_synconcealed(args: &mut [Value], ret: &mut Value) {
    let mut flags = 0;
    let mut matchid = 0;
    let mut text = [0u8; 65];
    let (line, col) = location(args);
    if in_lines(line)
        && col >= 0
        && let Some(cw) = crate::value::window::host::curwin_live()
    {
        let conceallevel = cw.read(win::CONCEAL);
        if conceallevel > 0 {
            // SAFETY: `cw` is live on the main thread and `line` is validated by `in_lines`.
            unsafe {
                if col <= funcs_retired::native::ml_get_len(line) {
                    funcs_retired::native::syn_get_id(
                        cw.as_ptr(),
                        line,
                        col,
                        0,
                        ptr::null_mut(),
                        0,
                    );
                    flags = funcs_retired::native::get_syntax_info(&mut matchid);
                    if flags & CONCEAL != 0 && conceallevel < 3 {
                        let mut ch = funcs_retired::native::schar_from_char(
                            funcs_retired::native::syn_get_sub_char(),
                        );
                        if ch == 0 && conceallevel == 1 {
                            let fallback = *cw
                                .as_ptr()
                                .cast::<u8>()
                                .add(OFF_WIN_CONCEALCHAR)
                                .cast::<u32>();
                            ch = if fallback == 0 {
                                u32::from(b' ')
                            } else {
                                fallback
                            };
                        }
                        if ch != 0 {
                            funcs_retired::native::schar_get(text.as_mut_ptr(), ch);
                        }
                    }
                }
            }
        }
    }
    if let Some(mut list) = ValueMut::from_value(ret).alloc_list(3) {
        list.append_number(i64::from(flags & CONCEAL != 0));
        let text_bytes = CStr::from_bytes_until_nul(&text).map_or(&[][..], CStr::to_bytes);
        list.append_bytes(text_bytes);
        list.append_number(i64::from(matchid));
    }
}

fn collect_synstack(
    cw: reovim_base::typed_refs::LiveWindow<'_>,
    line: i32,
    col: i32,
) -> Option<Vec<i32>> {
    // SAFETY: `cw` is live on the main thread and `line` is validated by `in_lines`.
    unsafe {
        if col > funcs_retired::native::ml_get_len(line) {
            return None;
        }
        funcs_retired::native::syn_get_id(cw.as_ptr(), line, col, 0, ptr::null_mut(), 1);
        let mut ids = Vec::new();
        let mut i = 0;
        loop {
            let id = funcs_retired::native::syn_get_stack_item(i);
            i += 1;
            if id < 0 {
                break;
            }
            ids.push(id);
        }
        Some(ids)
    }
}

pub(crate) fn reovim_f_synstack(args: &mut [Value], ret: &mut Value) {
    ret.kind = LIST;
    ret.data.list = ptr::null_mut();
    let (line, col) = location(args);
    if in_lines(line)
        && col >= 0
        && let Some(cw) = crate::value::window::host::curwin_live()
        && let Some(ids) = collect_synstack(cw, line, col)
        && let Some(mut list) = ValueMut::from_value(ret).alloc_list(-3)
    {
        for id in ids {
            list.append_number(i64::from(id));
        }
    }
}

#[path = "syntax_builtins_funcs_retired.rs"]
pub(crate) mod syntax_builtins_funcs_retired;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_syn_attr_query_covers_colors_name_and_attributes() {
        assert_eq!(classify_syn_attr_query(b"fg"), SynAttrQuery::Color);
        assert_eq!(classify_syn_attr_query(b"BG#"), SynAttrQuery::Color);
        assert_eq!(classify_syn_attr_query(b"sp"), SynAttrQuery::Color);
        assert_eq!(classify_syn_attr_query(b"name"), SynAttrQuery::Name);
        assert_eq!(classify_syn_attr_query(b"bold"), SynAttrQuery::AttrFlag(1));
        assert_eq!(
            classify_syn_attr_query(b"italic"),
            SynAttrQuery::AttrFlag(6)
        );
        assert_eq!(
            classify_syn_attr_query(b"inverse"),
            SynAttrQuery::AttrFlag(5)
        );
        assert_eq!(
            classify_syn_attr_query(b"reverse"),
            SynAttrQuery::AttrFlag(5)
        );
        assert_eq!(
            classify_syn_attr_query(b"strikethrough"),
            SynAttrQuery::AttrFlag(8)
        );
        assert_eq!(
            classify_syn_attr_query(b"standout"),
            SynAttrQuery::AttrFlag(9)
        );
        assert_eq!(
            classify_syn_attr_query(b"underline"),
            SynAttrQuery::AttrFlag(10)
        );
        assert_eq!(
            classify_syn_attr_query(b"undercurl"),
            SynAttrQuery::AttrFlag(11)
        );
        assert_eq!(
            classify_syn_attr_query(b"underdouble"),
            SynAttrQuery::AttrFlag(13)
        );
        assert_eq!(
            classify_syn_attr_query(b"underdotted"),
            SynAttrQuery::AttrFlag(14)
        );
        assert_eq!(
            classify_syn_attr_query(b"underdashed"),
            SynAttrQuery::AttrFlag(12)
        );
        assert_eq!(classify_syn_attr_query(b"ul"), SynAttrQuery::Color);
        assert_eq!(classify_syn_attr_query(b""), SynAttrQuery::Unknown);
    }

    #[test]
    fn resolve_syn_attr_mode_selects_explicit_or_ui_default() {
        assert_eq!(resolve_syn_attr_mode(Some(b'c'), true), i32::from(b'c'));
        assert_eq!(resolve_syn_attr_mode(Some(b'G'), false), i32::from(b'g'));
        assert_eq!(resolve_syn_attr_mode(Some(b'x'), true), 0);
        assert_eq!(resolve_syn_attr_mode(None, true), i32::from(b'g'));
        assert_eq!(resolve_syn_attr_mode(None, false), i32::from(b'c'));
    }
}
