//! Retired `textobject.c` (REOVIM_RUST_CORE): its C entry points, its file-scope
//! `cls_bigword`, the `reovim_textobject_host` table and the `static` callbacks the table
//! named now live here. Every scalar host field is the value of the original C initializer
//! and every pointer names the same object or function (checked by
//! `tests/text_retired_textobject_verify.py`).
#![allow(non_upper_case_globals, non_snake_case)]
use super::textobject as kernel;
use crate::value::mbyte::Position;
use core::{ffi::c_void, ptr};
use reovim_base::SyncCell;

pub(crate) use crate::cursor::retired::{
    entry_coladvance as coladvance, entry_dec_cursor as dec_cursor,
    entry_gchar_cursor as gchar_cursor, entry_get_cursor_line_ptr as get_cursor_line_ptr,
    entry_get_cursor_pos_ptr as get_cursor_pos_ptr, entry_inc_cursor as inc_cursor,
};
pub(crate) use crate::cursor::viewport::retired::entry_adjust_skipcol as adjust_skipcol;
pub(crate) use crate::fold::retired::entry_hasFolding as hasFolding;
pub(crate) use crate::os_shell::utfc_ptr2len;
pub(crate) use crate::input::edit::retired::entry_oneleft as oneleft;
pub(crate) use crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_curbuf_later as redraw_curbuf_later;
pub(crate) use crate::upcalls_l6_screen::reovim_upcall_l6s_showmode as showmode;
pub(crate) use crate::search::patterns::retired::{
    entry_findmatch as findmatch, entry_findmatchlimit as findmatchlimit,
    entry_linewhite as linewhite,
};
pub(crate) use crate::storage::memline::native::{
    dec, decl, gchar_pos, inc, incl, ml_get, ml_get_len, ml_get_pos,
};
pub(crate) use crate::text_unicode::entry_vim_strchr as vim_strchr;
pub(crate) use crate::value::expression::evaluator::search_builtins::search_builtins_funcs_retired::do_searchpair;
pub(crate) use crate::value::indent::retired::entry_inindent as inindent;
pub(crate) use crate::value::marks::retired::entry_setpcmark as setpcmark;
pub(crate) use crate::value::mbyte::retired::{utf_class, utf_head_off};

pub(crate) use crate::value::normal_mode::retired::entry_unadjust_for_sel as unadjust_for_sel;

#[inline]
pub(crate) fn curbuf() -> *mut *mut c_void {
    (&raw mut crate::startup::globals_retired::curbuf).cast()
}
#[inline]
pub(crate) fn curwin() -> *mut *mut c_void {
    (&raw mut crate::startup::globals_retired::curwin).cast()
}
#[inline]
pub(crate) fn p_cpo() -> *mut *const u8 {
    (&raw mut crate::startup::globals_retired::p_cpo).cast()
}
#[inline]
pub(crate) fn p_sections() -> *mut *const u8 {
    (&raw mut crate::startup::globals_retired::p_sections).cast()
}
#[inline]
pub(crate) fn p_para() -> *mut *const u8 {
    (&raw mut crate::startup::globals_retired::p_para).cast()
}
#[inline]
pub(crate) fn p_sel() -> *mut *const u8 {
    (&raw mut crate::startup::globals_retired::p_sel).cast()
}
#[allow(non_snake_case)]
#[inline]
pub(crate) fn VIsual_active() -> *mut bool {
    (&raw mut crate::startup::globals_retired::VIsual_active).cast()
}
#[allow(non_snake_case)]
#[inline]
pub(crate) fn VIsual_mode() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::VIsual_mode).cast()
}
#[allow(non_snake_case)]
#[inline]
pub(crate) fn VIsual_select_exclu_adj() -> *mut bool {
    (&raw mut crate::startup::globals_retired::VIsual_select_exclu_adj).cast()
}
#[allow(non_snake_case)]
#[inline]
pub(crate) fn VIsual() -> *mut Position {
    (&raw mut crate::startup::globals_retired::VIsual).cast()
}
#[inline]
pub(crate) fn redraw_cmdline() -> *mut bool {
    (&raw mut crate::startup::globals_retired::redraw_cmdline).cast()
}
#[inline]
pub(crate) fn p_ws() -> *mut i32 {
    (&raw mut crate::startup::globals_retired::p_ws).cast()
}

/// `static bool cls_bigword;` -- true for "W", "B" or "E".
pub(crate) static cls_bigword: SyncCell<bool> = SyncCell::new(false);

/// `MAXCOL` (pos_defs.h).
pub(crate) const MAXCOL: i32 = 0x7fff_ffff;
/// `UPD_INVERTED` (drawscreen.h).
pub(crate) const UPD_INVERTED: i32 = 20;
/// `FM_FORWARD` (search.h).
pub(crate) const FM_FORWARD: i32 = 0x02;

// `win_T`, `buf_T` and `oparg_T` field offsets of the original initializer.
pub(crate) const W_CURSOR: usize = 136;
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
    unsafe { hasFolding(*curwin(), lnum, first, last) }
}
pub(crate) unsafe extern "C-unwind" fn reovim_textobject_native_coladvance_max() {
    unsafe {
        coladvance(*curwin(), MAXCOL);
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
