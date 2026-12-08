//! Effective 'shiftwidth'/'softtabstop', indent queries and smart-indent gates.
use super::indent::retired;
use crate::cursor::load;
use crate::value::mbyte::Position;
use core::ffi::{CStr, c_char};
use reovim_state::typed_refs::{BufferRef, WindowRef, buf, win};

/// Pure Safe Rust resolution of effective `'shiftwidth'`: uses `'shiftwidth'` when non-zero,
/// otherwise delegates to `tabstop_at`.
fn resolve_effective_shiftwidth(sw: i64, tabstop_at: impl FnOnce() -> i32) -> i32 {
    if sw != 0 { sw as i32 } else { tabstop_at() }
}

/// Pure Safe Rust resolution of effective `'softtabstop'`: negative values fall back to `'shiftwidth'`.
fn resolve_soft_tabstop(sts: i64, shiftwidth: impl FnOnce() -> i32) -> i32 {
    if sts < 0 { shiftwidth() } else { sts as i32 }
}

/// Pure Safe Rust predicate for `'lisp'` + `'indentexpr'` + `'lispoptions' == "expr:1"`.
fn is_lisp_indentexpr_option(lisp: bool, has_indentexpr: bool, lispoptions: &[u8]) -> bool {
    lisp && has_indentexpr && lispoptions == b"expr:1"
}

/// Unwind-safe RAII guard that temporarily swaps `curwin->w_cursor` and restores it on drop.
struct CursorRestoreGuard {
    saved: Position,
}

impl CursorRestoreGuard {
    fn replace_curwin_cursor(pos: Position) -> Self {
        // SAFETY: Single-threaded editor runtime; `curwin` is a valid window with a live `w_cursor` field.
        let saved = unsafe {
            let cursor = retired::curwin()
                .cast::<u8>()
                .add(retired::W_CURSOR)
                .cast::<Position>();
            let saved = *cursor;
            *cursor = pos;
            saved
        };
        Self { saved }
    }
}

impl Drop for CursorRestoreGuard {
    fn drop(&mut self) {
        // SAFETY: Paired with `replace_curwin_cursor`; `curwin` remains current across measurement.
        unsafe {
            let cursor = retired::curwin()
                .cast::<u8>()
                .add(retired::W_CURSOR)
                .cast::<Position>();
            *cursor = self.saved;
        }
    }
}

/// Effective shiftwidth at a column: 'shiftwidth', or the tabstop there when it is zero.
pub(crate) fn get_sw_value_col(b: BufferRef, col: i32, left: bool) -> i32 {
    // SAFETY: `b` is a valid `BufferRef`; `SHIFTWIDTH`, `TABSTOP_VALUE`, and `B_P_VTS_ARRAY`
    // are live option fields on `buf_T`.
    unsafe {
        resolve_effective_shiftwidth(b.read(buf::SHIFTWIDTH), || {
            retired::native_option_tabstop_at(
                col,
                b.read(buf::TABSTOP_VALUE),
                load(b.as_ptr(), retired::B_P_VTS_ARRAY),
                left,
            )
        })
    }
}

pub(crate) fn get_sw_value(b: BufferRef) -> i32 {
    get_sw_value_col(b, 0, false)
}

fn get_sw_value_pos(b: BufferRef, pos: Position, left: bool) -> i32 {
    let _guard = CursorRestoreGuard::replace_curwin_cursor(pos);
    let col = retired::get_nolist_virtcol();
    get_sw_value_col(b, col, left)
}

pub(crate) fn get_sw_value_indent(b: BufferRef, left: bool) -> i32 {
    // SAFETY: Single-threaded editor runtime; `curwin` and cursor line are initialized.
    let pos = unsafe {
        let mut pos = WindowRef::from_raw_unchecked(retired::curwin()).read(win::CURSOR);
        pos.col = retired::getwhitecols_curline() as i32;
        pos
    };
    get_sw_value_pos(b, pos, left)
}

pub(crate) fn get_sts_value() -> i32 {
    // SAFETY: Single-threaded editor runtime; `curbuf` is a valid initialized buffer.
    let (curbuf, sts) = unsafe {
        let curbuf = BufferRef::from_raw_unchecked(retired::curbuf());
        (curbuf, curbuf.read(buf::SOFT_TABSTOP))
    };
    resolve_soft_tabstop(sts, || get_sw_value(curbuf))
}

fn buffer_indent(b: BufferRef, line: &core::ffi::CStr) -> i32 {
    // SAFETY: `line` is a valid NUL-terminated buffer line and `b` is a live `BufferRef`.
    unsafe {
        retired::native_option_size(
            line.as_ptr().cast_mut().cast(),
            b.read(buf::TABSTOP_VALUE),
            load(b.as_ptr(), retired::B_P_VTS_ARRAY),
        )
    }
}

pub(crate) fn get_indent() -> i32 {
    // SAFETY: Single-threaded editor runtime; `curbuf` and its cursor line are initialized.
    unsafe {
        buffer_indent(
            BufferRef::from_raw_unchecked(retired::curbuf()),
            core::ffi::CStr::from_ptr(retired::get_cursor_line_ptr().cast()),
        )
    }
}

pub(crate) fn get_indent_lnum(line: i32) -> i32 {
    // SAFETY: Single-threaded editor runtime; `curbuf` is valid and `line` is within buffer bounds.
    unsafe {
        buffer_indent(
            BufferRef::from_raw_unchecked(retired::curbuf()),
            core::ffi::CStr::from_ptr(retired::ml_get_unwind(line).cast()),
        )
    }
}

pub(crate) fn get_indent_buf(b: BufferRef, line: i32) -> i32 {
    // SAFETY: `b` is a valid `BufferRef` and `line` is within buffer bounds.
    unsafe {
        buffer_indent(
            b,
            core::ffi::CStr::from_ptr(retired::ml_get_buf_unwind(b.as_ptr(), line).cast()),
        )
    }
}

/// Whether a '#' line start keeps preprocessor lines at the left margin.
pub(crate) fn preprocs_left() -> bool {
    // SAFETY: Single-threaded editor runtime; `curbuf` is a valid initialized buffer.
    unsafe {
        let b = BufferRef::from_raw_unchecked(retired::curbuf());
        let si = b.read(buf::SMARTINDENT) != 0;
        let cin = b.read(buf::CINDENT) != 0;
        (si && !cin)
            || (cin
                && retired::in_cinkeys(i32::from(b'#'), i32::from(b' '), true)
                && b.read(buf::IND_HASH_COMMENT) == 0)
    }
}

pub(crate) fn may_do_si() -> bool {
    // SAFETY: Single-threaded editor runtime; `curbuf`, its `'indentexpr'` NUL-terminated string,
    // and the `p_paste` global are live.
    unsafe {
        let b = BufferRef::from_raw_unchecked(retired::curbuf());
        b.read(buf::SMARTINDENT) != 0
            && b.read(buf::CINDENT) == 0
            && *b.read(buf::INDENTEXPR).cast_const() == 0
            && *crate::startup::globals_retired::p_paste
                .get()
                .cast_const()
                .cast::<i32>()
                == 0
    }
}

pub(crate) fn emsg_text_too_long() {
    // SAFETY: Single-threaded editor runtime; error reporting, `trylevel`, and `got_int` globals are initialized.
    unsafe {
        retired::native_option_too_long();
        // When not inside a try/catch set got_int to break out of any loop.
        if *crate::startup::globals_retired::trylevel
            .get()
            .cast_const()
            .cast::<i32>()
            == 0
        {
            *crate::startup::globals_retired::got_int
                .get()
                .cast::<bool>() = true;
        }
    }
}

pub(crate) fn use_indentexpr_for_lisp() -> bool {
    // SAFETY: Single-threaded editor runtime; `curbuf` and its option strings are live NUL-terminated strings.
    let (lisp, has_indentexpr, lop_bytes) = unsafe {
        let b = BufferRef::from_raw_unchecked(retired::curbuf());
        let lisp = b.read(buf::LISP) != 0;
        let has_indentexpr = *b.read(buf::INDENTEXPR).cast_const() != 0;
        let lop_bytes =
            CStr::from_ptr(load::<*const c_char>(b.as_ptr(), retired::B_P_LOP)).to_bytes();
        (lisp, has_indentexpr, lop_bytes)
    };
    is_lisp_indentexpr_option(lisp, has_indentexpr, lop_bytes)
}

#[cfg(test)]
mod indent_options_safe_tests {
    use super::{is_lisp_indentexpr_option, resolve_effective_shiftwidth, resolve_soft_tabstop};

    #[test]
    fn resolves_shiftwidth_softtabstop_and_lisp_indentexpr_rules() {
        assert_eq!(resolve_effective_shiftwidth(4, || unreachable!()), 4);
        assert_eq!(resolve_effective_shiftwidth(0, || 8), 8);

        assert_eq!(resolve_soft_tabstop(2, || unreachable!()), 2);
        assert_eq!(resolve_soft_tabstop(0, || unreachable!()), 0);
        assert_eq!(resolve_soft_tabstop(-1, || 4), 4);

        assert!(is_lisp_indentexpr_option(true, true, b"expr:1"));
        assert!(!is_lisp_indentexpr_option(false, true, b"expr:1"));
        assert!(!is_lisp_indentexpr_option(true, false, b"expr:1"));
        assert!(!is_lisp_indentexpr_option(true, true, b"expr:0"));
        assert!(!is_lisp_indentexpr_option(true, true, b""));
    }
}
