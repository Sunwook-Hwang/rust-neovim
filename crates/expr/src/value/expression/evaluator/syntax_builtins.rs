//! Syntax builtin dispatch and result traversal use native syntax lookup primitives.
#![allow(non_snake_case)]
#[allow(unused_imports)]
use self::syntax_builtins_funcs_retired::*;
use super::*;
use crate::allocation::xmemdupz;
use core::ffi::CStr;
use reovim_features::safe_facade::{TypvalRef, tv_string_or_empty as string};

const WINDOW: *const *mut u8 = curwin.get().cast_const().cast();
const BUFFER: *const *mut u8 = curbuf.get().cast_const().cast();
const OFF_BUF_LINES: usize = 8;
const OFF_WIN_CONCEALLEVEL: usize = 1128;
const OFF_WIN_CONCEALCHAR: usize = 272;

const ATTRIBUTES: [i32; 15] = [
    0x8000, 0x02, 0x10000, 0x200, 0x20000, 0x01, 0x04, 0x400, 0x80, 0x40, 0x08, 0x10, 0x28, 0x18,
    0x20,
];
const CONCEAL: i32 = 0x20000;

fn location(args: &[Value; 2]) -> (i32, i32) {
    // SAFETY: `&args[0]` is a valid `Value` reference on the editor main thread.
    let line = unsafe { crate::value::expression::reovim_tv_get_lnum(&raw const args[0]) };
    let col = (TypvalRef::from_ref(&args[1]).get_number_or_minus_one() as i32).wrapping_sub(1);
    (line, col)
}

fn in_lines(line: i32) -> bool {
    // SAFETY: `curbuf` is live on the editor main thread.
    unsafe { line >= 1 && line <= *(*BUFFER).add(OFF_BUF_LINES).cast::<i32>() }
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

pub(crate) unsafe fn reovim_f_synID(args: *mut Value, ret: *mut Value) {
    // SAFETY: Caller supplies valid Vimscript `args` and `ret` pointers on the main thread.
    unsafe {
        let (line, col) = location(&*args.cast::<[Value; 2]>());
        let id = if let Some(trans) = TypvalRef::from_ref(&*args.add(2)).get_number_checked()
            && in_lines(line)
            && col >= 0
            && col < funcs_retired::native::ml_get_len(line)
        {
            funcs_retired::native::syn_get_id(
                (*WINDOW).cast(),
                line,
                col,
                trans as i32,
                ptr::null_mut(),
                0,
            )
        } else {
            0
        };
        (*ret).data.number = i64::from(id);
    }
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

pub(crate) unsafe fn reovim_f_synIDattr(args: *mut Value, ret: *mut Value) {
    // SAFETY: Caller supplies valid Vimscript `args` and `ret` pointers on the main thread.
    unsafe {
        let id = TypvalRef::from_ref(&*args).get_number_or_minus_one() as i32;
        let mut whatbuf = [0u8; 65];
        let what = string(args.add(1), whatbuf.as_mut_ptr());
        let mode_byte = if (*args.add(2)).kind != UNKNOWN {
            let mut buf = [0u8; 65];
            Some(*string(args.add(2), buf.as_mut_ptr()))
        } else {
            None
        };
        let mode = resolve_syn_attr_mode(mode_byte, funcs_retired::native::ui_rgb_attached());
        let what_bytes = CStr::from_ptr(what.cast()).to_bytes();
        let result = match classify_syn_attr_query(what_bytes) {
            SynAttrQuery::Color => funcs_retired::native::highlight_color(id, what, mode),
            SynAttrQuery::Name => {
                syntax_builtins_funcs_retired::syntax_builtin_name(id.wrapping_sub(1))
            }
            SynAttrQuery::AttrFlag(flag) => {
                funcs_retired::native::highlight_has_attr(id, ATTRIBUTES[flag], mode)
            }
            SynAttrQuery::Unknown => ptr::null(),
        };
        (*ret).kind = STRING;
        (*ret).data.string = if result.is_null() {
            ptr::null_mut()
        } else {
            let len = CStr::from_ptr(result.cast()).to_bytes().len();
            xmemdupz(result.cast(), len)
        };
    }
}

pub(crate) unsafe fn reovim_f_synIDtrans(args: *mut Value, ret: *mut Value) {
    // SAFETY: Caller supplies valid Vimscript `args` and `ret` pointers on the main thread.
    unsafe {
        let id = TypvalRef::from_ref(&*args).get_number_or_minus_one() as i32;
        (*ret).data.number = i64::from(if id > 0 {
            funcs_retired::native::syn_get_final_id(id)
        } else {
            0
        });
    }
}

pub(crate) unsafe fn reovim_f_synconcealed(args: *mut Value, ret: *mut Value) {
    // SAFETY: Caller supplies valid Vimscript `args` and `ret` pointers on the main thread.
    unsafe {
        let mut flags = 0;
        let mut matchid = 0;
        (*ret).kind = LIST;
        (*ret).data.list = ptr::null_mut();
        let (line, col) = location(&*args.cast::<[Value; 2]>());
        let mut text = [0u8; 65];
        let conceallevel = *(*WINDOW).add(OFF_WIN_CONCEALLEVEL).cast::<i64>();
        if in_lines(line)
            && col >= 0
            && col <= funcs_retired::native::ml_get_len(line)
            && conceallevel > 0
        {
            funcs_retired::native::syn_get_id((*WINDOW).cast(), line, col, 0, ptr::null_mut(), 0);
            flags = funcs_retired::native::get_syntax_info(&mut matchid);
            if flags & CONCEAL != 0 && conceallevel < 3 {
                let mut ch = funcs_retired::native::schar_from_char(
                    funcs_retired::native::syn_get_sub_char(),
                );
                if ch == 0 && conceallevel == 1 {
                    let fallback = *(*WINDOW).add(OFF_WIN_CONCEALCHAR).cast::<u32>();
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
        crate::value::reovim_tv_list_alloc_ret(ret, 3);
        let list = (*ret).data.list;
        crate::value::reovim_tv_list_append_number(list, i64::from(flags & CONCEAL != 0));
        crate::value::reovim_tv_list_append_string(list, text.as_ptr(), -1);
        crate::value::reovim_tv_list_append_number(list, i64::from(matchid));
    }
}

pub(crate) unsafe fn reovim_f_synstack(args: *mut Value, ret: *mut Value) {
    // SAFETY: Caller supplies valid Vimscript `args` and `ret` pointers on the main thread.
    unsafe {
        (*ret).kind = LIST;
        (*ret).data.list = ptr::null_mut();
        let (line, col) = location(&*args.cast::<[Value; 2]>());
        if in_lines(line) && col >= 0 && col <= funcs_retired::native::ml_get_len(line) {
            crate::value::reovim_tv_list_alloc_ret(ret, -3);
            funcs_retired::native::syn_get_id((*WINDOW).cast(), line, col, 0, ptr::null_mut(), 1);
            let mut i = 0;
            loop {
                let id = funcs_retired::native::syn_get_stack_item(i);
                i += 1;
                if id < 0 {
                    break;
                }
                crate::value::reovim_tv_list_append_number((*ret).data.list, i64::from(id));
            }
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
