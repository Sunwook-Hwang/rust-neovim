//! Effective 'shiftwidth'/'softtabstop', indent queries and smart-indent gates.
use super::indent::retired;
use crate::value::mbyte::Position;
use core::ffi::CStr;
use reovim_state::typed_refs::{BufferRef, BufferTag, FieldOffset, buf, win};

/// `offsetof(buf_T, b_p_lop)` (`char *`).
const BUF_LISPOPTIONS: FieldOffset<BufferTag, *mut u8> = FieldOffset::new(retired::B_P_LOP);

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
        let mut w = crate::value::window::host::curwin_live_mut().expect("live curwin");
        let saved = w.read(win::CURSOR);
        w.write(win::CURSOR, pos);
        Self { saved }
    }
}

impl Drop for CursorRestoreGuard {
    fn drop(&mut self) {
        if let Some(mut w) = crate::value::window::host::curwin_live_mut() {
            w.write(win::CURSOR, self.saved);
        }
    }
}

/// Effective shiftwidth at a column: 'shiftwidth', or the tabstop there when it is zero.
pub(crate) fn get_sw_value_col(b: BufferRef, col: i32, left: bool) -> i32 {
    // SAFETY: `b` is a live `BufferRef` with initialized `'shiftwidth'`, `'tabstop'`, and
    // `'vartabstop'` option fields for the duration of this call.
    unsafe {
        let live_b = b.as_live();
        resolve_effective_shiftwidth(live_b.read(buf::SHIFTWIDTH), || {
            retired::native_option_tabstop_at(
                col,
                live_b.read(buf::TABSTOP_VALUE),
                live_b.read(buf::TABSTOPS).cast_const(),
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
    let mut pos = crate::value::window::host::curwin_live()
        .expect("live curwin")
        .read(win::CURSOR);
    // SAFETY: Single-threaded editor runtime; `curwin` and `curbuf` are live.
    pos.col = unsafe { retired::getwhitecols_curline() } as i32;
    get_sw_value_pos(b, pos, left)
}

pub(crate) fn get_sts_value() -> i32 {
    let curbuf = crate::value::window::host::curbuf_live().expect("live curbuf");
    let sts = curbuf.read(buf::SOFT_TABSTOP);
    resolve_soft_tabstop(sts, || get_sw_value(curbuf.raw()))
}

fn buffer_indent(b: BufferRef, line: &CStr) -> i32 {
    // SAFETY: `b` is a live `BufferRef` and `line` is a valid NUL-terminated buffer line.
    unsafe {
        let live_b = b.as_live();
        retired::native_option_size(
            line.as_ptr().cast(),
            live_b.read(buf::TABSTOP_VALUE),
            live_b.read(buf::TABSTOPS),
        )
    }
}

pub(crate) fn get_indent() -> i32 {
    let curbuf = crate::value::window::host::curbuf_live()
        .expect("live curbuf")
        .raw();
    // SAFETY: `get_cursor_line_ptr()` returns a valid NUL-terminated cursor line string.
    let line = unsafe { CStr::from_ptr(retired::get_cursor_line_ptr().cast()) };
    buffer_indent(curbuf, line)
}

pub(crate) fn get_indent_lnum(line: i32) -> i32 {
    let curbuf = crate::value::window::host::curbuf_live()
        .expect("live curbuf")
        .raw();
    // SAFETY: `curbuf` is valid and `line` is within buffer bounds per caller contract.
    let line_cstr = unsafe { CStr::from_ptr(retired::ml_get_unwind(line).cast()) };
    buffer_indent(curbuf, line_cstr)
}

pub(crate) fn get_indent_buf(b: BufferRef, line: i32) -> i32 {
    // SAFETY: `b` is a valid `BufferRef` and `line` is within buffer bounds per caller contract.
    let line_cstr = unsafe { CStr::from_ptr(retired::ml_get_buf_unwind(b.as_ptr(), line).cast()) };
    buffer_indent(b, line_cstr)
}

/// Whether a '#' line start keeps preprocessor lines at the left margin.
pub(crate) fn preprocs_left() -> bool {
    let b = crate::value::window::host::curbuf_live().expect("live curbuf");
    let si = b.read(buf::SMARTINDENT) != 0;
    let cin = b.read(buf::CINDENT) != 0;
    if si && !cin {
        return true;
    }
    if !cin || b.read(buf::IND_HASH_COMMENT) != 0 {
        return false;
    }
    retired::in_cinkeys(i32::from(b'#'), i32::from(b' '), true)
}

pub(crate) fn may_do_si() -> bool {
    let b = crate::value::window::host::curbuf_live().expect("live curbuf");
    if b.read(buf::SMARTINDENT) == 0
        || b.read(buf::CINDENT) != 0
        || !b.read_cstr_bytes(buf::INDENTEXPR).is_empty()
    {
        return false;
    }
    // SAFETY: Single-threaded editor runtime; `p_paste` is an initialized `i32` global.
    unsafe {
        *crate::startup::globals_retired::p_paste
            .get()
            .cast_const()
            .cast::<i32>()
            == 0
    }
}

pub(crate) fn emsg_text_too_long() {
    retired::native_option_too_long();
    // When not inside a try/catch set got_int to break out of any loop.
    // SAFETY: Single-threaded editor runtime; `trylevel` and `got_int` globals are initialized.
    unsafe {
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
    let b = crate::value::window::host::curbuf_live().expect("live curbuf");
    let lisp = b.read(buf::LISP) != 0;
    let has_indentexpr = !b.read_cstr_bytes(buf::INDENTEXPR).is_empty();
    let lop_bytes = b.read_cstr_bytes(BUF_LISPOPTIONS);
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
