//! Retired `textobject.c` (REOVIM_RUST_CORE): its C entry points, its file-scope
//! `cls_bigword`, the `reovim_textobject_host` table and the `static` callbacks the table
//! named now live here. Every scalar host field is the value of the original C initializer
//! and every pointer names the same object or function (checked by
//! `tests/text_retired_textobject_verify.py`).
#![allow(non_upper_case_globals, non_snake_case)]
use super::textobject as kernel;
use crate::value::mbyte::Position;
use core::{ffi::c_void, ptr};

// Declarations mirror the C prototypes; other modules spell some of the same symbols with
// other pointee types or the plain `C` ABI.
#[allow(clashing_extern_declarations)]
unsafe extern "C-unwind" {
    pub(crate) fn incl(lp: *mut Position) -> i32;
    pub(crate) fn decl(lp: *mut Position) -> i32;
    pub(crate) fn inc(lp: *mut Position) -> i32;
    pub(crate) fn dec(lp: *mut Position) -> i32;
    pub(crate) fn gchar_pos(pos: *mut Position) -> i32;
    pub(crate) fn ml_get(lnum: i32) -> *mut u8;
    pub(crate) fn ml_get_len(lnum: i32) -> i32;
    pub(crate) fn ml_get_pos(pos: *mut Position) -> *mut u8;
    pub(crate) fn setpcmark();
    pub(crate) fn gchar_cursor() -> i32;
    pub(crate) fn utf_class(c: i32) -> i32;
    pub(crate) fn inc_cursor() -> i32;
    pub(crate) fn dec_cursor() -> i32;
    pub(crate) fn get_cursor_line_ptr() -> *mut u8;
    pub(crate) fn get_cursor_pos_ptr() -> *mut u8;
    pub(crate) fn adjust_skipcol();
    pub(crate) fn unadjust_for_sel() -> bool;
    pub(crate) fn oneleft() -> i32;
    pub(crate) fn redraw_curbuf_later(kind: i32);
    pub(crate) fn inindent(extra: i32) -> bool;
    pub(crate) fn findmatch(oap: *mut c_void, initc: i32) -> *mut Position;
    pub(crate) fn findmatchlimit(
        oap: *mut c_void,
        initc: i32,
        flags: i32,
        maxtravel: i64,
    ) -> *mut Position;
    pub(crate) fn utfc_ptr2len(p: *const u8) -> i32;
    pub(crate) fn vim_strchr(string: *const u8, c: i32) -> *mut u8;
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn do_searchpair(
        spat: *const u8,
        mpat: *const u8,
        epat: *const u8,
        dir: i32,
        skip: *const c_void,
        flags: i32,
        match_pos: *mut Position,
        lnum_stop: i32,
        time_limit: i64,
    ) -> i32;
}

// C globals the table names, and functions other modules declare with the plain C ABI;
// the host fields take those function addresses as `C-unwind` pointers (see `unwind`).
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    pub(crate) fn hasFolding(
        win: *mut c_void,
        lnum: i32,
        firstp: *mut i32,
        lastp: *mut i32,
    ) -> bool;
    pub(crate) fn utf_head_off(base: *const u8, p: *const u8) -> i32;
    pub(crate) fn coladvance(win: *mut c_void, wcol: i32) -> i32;
    pub(crate) fn showmode() -> i32;
    pub(crate) fn linewhite(lnum: i32) -> bool;
    pub(crate) static mut curbuf: *mut c_void;
    pub(crate) static mut curwin: *mut c_void;
    pub(crate) static p_cpo: *const u8;
    pub(crate) static p_sections: *const u8;
    pub(crate) static p_para: *const u8;
    pub(crate) static p_sel: *const u8;
    pub(crate) static VIsual_active: bool;
    pub(crate) static mut VIsual_mode: i32;
    pub(crate) static VIsual_select_exclu_adj: bool;
    pub(crate) static mut VIsual: Position;
    pub(crate) static mut redraw_cmdline: bool;
    pub(crate) static mut p_ws: i32;
}

/// `static bool cls_bigword;` -- true for "W", "B" or "E".
pub(crate) static mut cls_bigword: bool = false;

/// `MAXCOL` (pos_defs.h).
pub(crate) const MAXCOL: i32 = 0x7fff_ffff;
/// `UPD_INVERTED` (drawscreen.h).
pub(crate) const UPD_INVERTED: i32 = 20;
/// `FM_FORWARD` (search.h).
pub(crate) const FM_FORWARD: i32 = 0x02;

// `win_T`, `buf_T` and `oparg_T` field offsets of the original initializer.
pub(crate) const W_CURSOR: usize = 136;
pub(crate) const B_ML_LINE_COUNT: usize = 8;
pub(crate) const B_P_QE: usize = 10608;
pub(crate) const OA_START: usize = 20;
pub(crate) const OA_MOTION_TYPE: usize = 8;
pub(crate) const OA_INCLUSIVE: usize = 17;

// `static` C callbacks of the retired file, ported one to one. The four that only called
// one function with the same signature (`ml_get`, `ml_get_len`, `utfc_ptr2len`,
// `ml_get_pos`) are replaced by that function in the table.
pub(crate) unsafe extern "C-unwind" fn reovim_textobject_native_has_folding(
    lnum: i32,
    first: *mut i32,
    last: *mut i32,
) -> bool {
    unsafe { hasFolding(curwin, lnum, first, last) }
}
pub(crate) unsafe extern "C-unwind" fn reovim_textobject_native_coladvance_max() {
    unsafe {
        coladvance(curwin, MAXCOL);
    }
}
pub(crate) unsafe extern "C-unwind" fn reovim_textobject_native_unadjust_for_sel() {
    unsafe {
        unadjust_for_sel();
    }
}
pub(crate) unsafe extern "C-unwind" fn reovim_textobject_native_redraw_inverted() {
    unsafe { redraw_curbuf_later(UPD_INVERTED) }
}
pub(crate) unsafe extern "C-unwind" fn reovim_textobject_native_findmatch(
    what: i32,
) -> *mut Position {
    unsafe { findmatch(ptr::null_mut(), what) }
}
pub(crate) unsafe extern "C-unwind" fn reovim_textobject_native_findmatch_forward(
    what: i32,
) -> *mut Position {
    unsafe { findmatchlimit(ptr::null_mut(), what, FM_FORWARD, 0) }
}
pub(crate) unsafe extern "C-unwind" fn reovim_textobject_native_showmode() {
    unsafe {
        showmode();
    }
}
pub(crate) unsafe extern "C-unwind" fn reovim_textobject_native_searchpair(
    spat: *const u8,
    epat: *const u8,
    dir: i32,
) -> i32 {
    unsafe {
        do_searchpair(
            spat,
            c"".as_ptr().cast(),
            epat,
            dir,
            ptr::null(),
            0,
            ptr::null_mut(),
            0,
            0,
        )
    }
}

#[unsafe(no_mangle)]
pub static reovim_textobject_host: u8 = 0;

// C entry points of the retired file; each calls the Rust kernel with the table above.
macro_rules! entry {
    ($($name:ident => $kernel:ident($($arg:ident: $ty:ty),*) -> $ret:ty;)*) => {$(
        /// # Safety
        /// Borrowed editor objects, options, and arguments satisfy the pinned C contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            unsafe { kernel::$kernel($($arg),*) }
        }
    )*};
}
entry! {
    findsent => reovim_findsent(dir: i32, count: i32) -> i32;
    findpar => reovim_findpar(pincl: *mut bool, dir: i32, count: i32, what: i32, both: bool) -> bool;
    startPS => reovim_start_ps(lnum: i32, para: i32, both: bool) -> bool;
    fwd_word => reovim_fwd_word(count: i32, bigword: bool, eol: bool) -> i32;
    bck_word => reovim_bck_word(count: i32, bigword: bool, stop: bool) -> i32;
    end_word => reovim_end_word(count: i32, bigword: bool, stop: bool, empty: bool) -> i32;
    bckend_word => reovim_bckend_word(count: i32, bigword: bool, eol: bool) -> i32;
    current_word => reovim_current_word(oap: *mut c_void, count: i32, include: bool, bigword: bool) -> i32;
    current_sent => reovim_current_sent(oap: *mut c_void, count: i32, include: bool) -> i32;
    current_block => reovim_current_block(oap: *mut c_void, count: i32, include: bool, what: i32, other: i32) -> i32;
    current_tagblock => reovim_current_tagblock(oap: *mut c_void, count_arg: i32, include: bool) -> i32;
    current_par => reovim_current_par(oap: *mut c_void, count: i32, include: bool, kind: i32) -> i32;
    current_quote => reovim_current_quote(oap: *mut c_void, count: i32, include: bool, quotechar: i32) -> bool;
}
