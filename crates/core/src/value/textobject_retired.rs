//! Retired `textobject.c` (REOVIM_RUST_CORE): its C entry points, its file-scope
//! `cls_bigword`, the `reovim_textobject_host` table and the `static` callbacks the table
//! named now live here. Every scalar host field is the value of the original C initializer
//! and every pointer names the same object or function (checked by
//! `tests/text_retired_textobject_verify.py`).
#![allow(non_upper_case_globals, non_snake_case)]
use super::textobject::{self as kernel, TextObjectHost};
use crate::value::mbyte::Position;
use core::{ffi::c_void, ptr};

// Declarations mirror the C prototypes; other modules spell some of the same symbols with
// other pointee types or the plain `C` ABI.
#[allow(clashing_extern_declarations)]
unsafe extern "C-unwind" {
    fn incl(lp: *mut Position) -> i32;
    fn decl(lp: *mut Position) -> i32;
    fn inc(lp: *mut Position) -> i32;
    fn dec(lp: *mut Position) -> i32;
    fn gchar_pos(pos: *mut Position) -> i32;
    fn ml_get(lnum: i32) -> *mut u8;
    fn ml_get_len(lnum: i32) -> i32;
    fn ml_get_pos(pos: *mut Position) -> *mut u8;
    fn setpcmark();
    fn gchar_cursor() -> i32;
    fn utf_class(c: i32) -> i32;
    fn inc_cursor() -> i32;
    fn dec_cursor() -> i32;
    fn get_cursor_line_ptr() -> *mut u8;
    fn get_cursor_pos_ptr() -> *mut u8;
    fn adjust_skipcol();
    fn unadjust_for_sel() -> bool;
    fn oneleft() -> i32;
    fn redraw_curbuf_later(kind: i32);
    fn inindent(extra: i32) -> bool;
    fn findmatch(oap: *mut c_void, initc: i32) -> *mut Position;
    fn findmatchlimit(oap: *mut c_void, initc: i32, flags: i32, maxtravel: i64) -> *mut Position;
    fn utfc_ptr2len(p: *const u8) -> i32;
    fn vim_strchr(string: *const u8, c: i32) -> *mut u8;
    #[allow(clippy::too_many_arguments)]
    fn do_searchpair(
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
    fn hasFolding(win: *mut c_void, lnum: i32, firstp: *mut i32, lastp: *mut i32) -> bool;
    fn utf_head_off(base: *const u8, p: *const u8) -> i32;
    fn coladvance(win: *mut c_void, wcol: i32) -> i32;
    fn showmode() -> i32;
    fn linewhite(lnum: i32) -> bool;
    static mut curbuf: *mut c_void;
    static mut curwin: *mut c_void;
    static p_cpo: *const u8;
    static p_sections: *const u8;
    static p_para: *const u8;
    static p_sel: *const u8;
    static VIsual_active: bool;
    static mut VIsual_mode: i32;
    static VIsual_select_exclu_adj: bool;
    static mut VIsual: Position;
    static mut redraw_cmdline: bool;
    static mut p_ws: i32;
}

/// The same function address typed as a `C-unwind` host field (identical call ABI).
macro_rules! unwind {($f:expr,fn($($a:ty),*)$(->$r:ty)?)=>{
    unsafe{core::mem::transmute::<unsafe extern "C" fn($($a),*)$(->$r)?,unsafe extern "C-unwind" fn($($a),*)$(->$r)?>($f)}
}}

/// `static bool cls_bigword;` -- true for "W", "B" or "E".
static mut cls_bigword: bool = false;

/// `MAXCOL` (pos_defs.h).
const MAXCOL: i32 = 0x7fff_ffff;
/// `UPD_INVERTED` (drawscreen.h).
const UPD_INVERTED: i32 = 20;
/// `FM_FORWARD` (search.h).
const FM_FORWARD: i32 = 0x02;

// `win_T`, `buf_T` and `oparg_T` field offsets of the original initializer.
const W_CURSOR: usize = 136;
const B_ML_LINE_COUNT: usize = 8;
const B_P_QE: usize = 10608;
const OA_START: usize = 20;
const OA_MOTION_TYPE: usize = 8;
const OA_INCLUSIVE: usize = 17;

// `static` C callbacks of the retired file, ported one to one. The four that only called
// one function with the same signature (`ml_get`, `ml_get_len`, `utfc_ptr2len`,
// `ml_get_pos`) are replaced by that function in the table.
unsafe extern "C-unwind" fn reovim_textobject_native_has_folding(
    lnum: i32,
    first: *mut i32,
    last: *mut i32,
) -> bool {
    unsafe { hasFolding(curwin, lnum, first, last) }
}
unsafe extern "C-unwind" fn reovim_textobject_native_coladvance_max() {
    unsafe {
        coladvance(curwin, MAXCOL);
    }
}
unsafe extern "C-unwind" fn reovim_textobject_native_unadjust_for_sel() {
    unsafe {
        unadjust_for_sel();
    }
}
unsafe extern "C-unwind" fn reovim_textobject_native_redraw_inverted() {
    unsafe { redraw_curbuf_later(UPD_INVERTED) }
}
unsafe extern "C-unwind" fn reovim_textobject_native_findmatch(what: i32) -> *mut Position {
    unsafe { findmatch(ptr::null_mut(), what) }
}
unsafe extern "C-unwind" fn reovim_textobject_native_findmatch_forward(what: i32) -> *mut Position {
    unsafe { findmatchlimit(ptr::null_mut(), what, FM_FORWARD, 0) }
}
unsafe extern "C-unwind" fn reovim_textobject_native_showmode() {
    unsafe {
        showmode();
    }
}
unsafe extern "C-unwind" fn reovim_textobject_native_searchpair(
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

/// A callback address; immutable and process-lifetime.
#[repr(transparent)]
pub struct Callback(*const ());
// SAFETY: function addresses are immutable.
unsafe impl Sync for Callback {}
/// The ported static callbacks, in this order, for `tests/text_retired_textobject_verify.py`.
#[unsafe(no_mangle)]
pub static reovim_textobject_native_callbacks: [Callback; 8] = [
    Callback(reovim_textobject_native_has_folding as *const ()),
    Callback(reovim_textobject_native_coladvance_max as *const ()),
    Callback(reovim_textobject_native_unadjust_for_sel as *const ()),
    Callback(reovim_textobject_native_redraw_inverted as *const ()),
    Callback(reovim_textobject_native_findmatch as *const ()),
    Callback(reovim_textobject_native_findmatch_forward as *const ()),
    Callback(reovim_textobject_native_showmode as *const ()),
    Callback(reovim_textobject_native_searchpair as *const ()),
];

// SAFETY: the table is immutable; its pointers name process-lifetime objects.
unsafe impl Sync for TextObjectHost {}

#[unsafe(no_mangle)]
pub static reovim_textobject_host: TextObjectHost = TextObjectHost {
    current_buf: &raw mut curbuf,
    current_win: &raw mut curwin,
    cls_bigword: &raw mut cls_bigword,
    cpo: &raw const p_cpo,
    sections: &raw const p_sections,
    para: &raw const p_para,
    sel: &raw const p_sel,
    visual_active: &raw const VIsual_active,
    visual_mode: &raw mut VIsual_mode,
    visual_exclu_adj: &raw const VIsual_select_exclu_adj,
    win_cursor: W_CURSOR,
    buf_lines: B_ML_LINE_COUNT,
    incl,
    decl,
    inc,
    gchar_pos,
    line: ml_get,
    line_len: ml_get_len,
    setpcmark,
    has_folding: reovim_textobject_native_has_folding,
    head_off: unwind!(utf_head_off, fn(*const u8, *const u8) -> i32),
    gchar: gchar_cursor,
    utf_class,
    coladvance_max: reovim_textobject_native_coladvance_max,
    inc_cursor,
    dec_cursor,
    cursor_line: get_cursor_line_ptr,
    adjust_skipcol,
    unadjust_for_sel: reovim_textobject_native_unadjust_for_sel,
    visual: &raw mut VIsual,
    redraw_cmdline: &raw mut redraw_cmdline,
    op_start: OA_START,
    op_motion_type: OA_MOTION_TYPE,
    op_inclusive: OA_INCLUSIVE,
    oneleft,
    redraw_inverted: reovim_textobject_native_redraw_inverted,
    wrapscan: &raw mut p_ws,
    inindent,
    findmatch: reovim_textobject_native_findmatch,
    findmatch_forward: reovim_textobject_native_findmatch_forward,
    showmode: reovim_textobject_native_showmode,
    ptr2len: utfc_ptr2len,
    pos_ptr: ml_get_pos,
    cursor_pos: get_cursor_pos_ptr,
    linewhite: unwind!(linewhite, fn(i32) -> bool),
    buf_qe: B_P_QE,
    dec,
    strchr: vim_strchr,
    searchpair: reovim_textobject_native_searchpair,
};

// C entry points of the retired file; each calls the Rust kernel with the table above.
macro_rules! entry {
    ($($name:ident => $kernel:ident($($arg:ident: $ty:ty),*) -> $ret:ty;)*) => {$(
        /// # Safety
        /// Borrowed editor objects, options, and arguments satisfy the pinned C contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            unsafe { kernel::$kernel($($arg,)* &raw const reovim_textobject_host) }
        }
    )*};
}
entry! {
    findsent => reovim_findsent(dir: i32, count: i32) -> i32;
    findpar => reovim_findpar(pincl: *mut bool, dir: i32, count: i32, what: i32, both: bool) -> bool;
    startPS => reovim_startPS(lnum: i32, para: i32, both: bool) -> bool;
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
