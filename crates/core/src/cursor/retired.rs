//! Retired `cursor.c` (REOVIM_RUST_CORE): its C entry points and the
//! `reovim_cursor_host` table now live here. Every scalar is the value of the original
//! C initializer and every pointer names the same object or function (checked by
//! `tests/display_retired_cursor_verify.py`).
#![allow(non_upper_case_globals)]
use super::{CursorHost, plines};
use crate::{input::edit::text::CharacterSizeContext, value::mbyte::Position};
use core::{
    ffi::{c_char, c_void},
    mem::MaybeUninit,
};

unsafe extern "C" {
    static reovim_value_host: u8;
    static reovim_memline_host: u8;
    static reovim_plines_host: u8;
    static reovim_mbyte_host: u8;
    static mut curwin: *mut c_void;
    static mut curbuf: *mut c_void;
    static State: i32;
    static restart_edit: i32;
    static VIsual_active: bool;
    static p_sel: *const u8;
    static mut VIsual: Position;

    fn get_ve_flags(window: *mut c_void) -> u32;
    fn virtual_active(window: *mut c_void) -> bool;
    fn utf8proc_grapheme_break_stateful(a: i32, b: i32, state: *mut i32) -> bool;
    fn get_sidescrolloff_value(window: *mut c_void) -> i64;
}
use crate::fold::retired::{entry_hasAnyFolding as hasAnyFolding, entry_hasFolding as hasFolding};
use crate::screen::retired::redraw_later;
use crate::storage::change::retired::inserted_bytes;
use crate::value::marks::retired::entry_mark_mb_adjustpos as mark_mb_adjustpos;

/// `CharsizeArg` scratch the C entry points kept on their stack.
const _: () =
    assert!(size_of::<CharacterSizeContext>() == 256 && align_of::<CharacterSizeContext>() == 8);

// Static C callbacks of the retired file whose C signature differs from the host field.
/// `static bool reovim_cursor_anyfold(void *w) { return hasAnyFolding(w); }`
unsafe extern "C" fn any_fold(window: *mut c_void) -> bool {
    unsafe { hasAnyFolding(window) != 0 }
}
/// `static void reovim_cursor_redraw(void *w) { redraw_later(w, UPD_NOT_VALID); }`
unsafe extern "C" fn redraw(window: *mut c_void) {
    // UPD_NOT_VALID
    unsafe { redraw_later(window, 40) }
}

// SAFETY: the table is immutable; its pointers name process-lifetime Native objects.
unsafe impl Sync for CursorHost {}

/// `reovim_cursor_host` of the retired `cursor.c`.
#[unsafe(no_mangle)]
pub static reovim_cursor_host: CursorHost = CursorHost {
    values: (&raw const reovim_value_host).cast(),
    memline: (&raw const reovim_memline_host).cast(),
    plines: (&raw const reovim_plines_host).cast::<plines::Host>(),
    mbyte: (&raw const reovim_mbyte_host).cast(),
    current_win: &raw mut curwin,
    current_buf: &raw mut curbuf,
    state: &raw const State,
    restart: &raw const restart_edit,
    visual_active: &raw const VIsual_active,
    selection: (&raw const p_sel).cast(),
    visual: &raw mut VIsual,
    // offsetof(win_T, w_cursor / w_buffer / w_valid / w_virtcol / w_curswant /
    // w_set_curswant / w_view_width / w_p_wrap / w_leftcol), offsetof(buf_T, b_ml.ml_line_count)
    win_cursor: 136,
    win_buffer: 8,
    win_valid: 540,
    win_virtcol: 596,
    win_curswant: 148,
    win_set_curswant: 152,
    win_view_width: 504,
    win_wrap: 1108,
    win_leftcol: 384,
    buf_lines: 8,
    ve_flags: get_ve_flags,
    virtual_active,
    breaks: utf8proc_grapheme_break_stateful,
    // `ml_replace` is exported from Rust as "C-unwind"; same function, C host field type.
    replace: unsafe {
        core::mem::transmute::<
            unsafe extern "C-unwind" fn(i32, *mut u8, bool) -> i32,
            unsafe extern "C" fn(i32, *mut u8, bool) -> i32,
        >(crate::storage::memline::native::ml_replace)
    },
    inserted: unsafe {
        core::mem::transmute::<
            unsafe extern "C-unwind" fn(i32, i32, i32, i32),
            unsafe extern "C" fn(i32, i32, i32, i32),
        >(inserted_bytes)
    },
    adjust: mark_mb_adjustpos,
    any_fold,
    fold: unsafe {
        core::mem::transmute::<
            unsafe extern "C-unwind" fn(*mut c_void, i32, *mut i32, *mut i32) -> bool,
            unsafe extern "C" fn(*mut c_void, i32, *mut i32, *mut i32) -> bool,
        >(hasFolding)
    },
    sidescroll: get_sidescrolloff_value,
    redraw,
};

const HOST: &CursorHost = &reovim_cursor_host;

macro_rules! entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
 /// # Safety
 /// Retains the C entry point of the retired `cursor.c`; same contract as the C function.
 #[unsafe(export_name = $c)] pub unsafe extern "C" fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
}}
/// C entry points that kept a `CharsizeArg` on their stack for the Rust kernel.
macro_rules! scratch {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$kernel:path,($($pass:expr),*))=>{
 entry!($c,$name,($($arg:$ty),*)->$ret,{
  let mut context=MaybeUninit::<CharacterSizeContext>::uninit();
  $kernel(HOST,$($pass,)*context.as_mut_ptr().cast())
 });
}}
type Window = *mut c_void;
entry!("getviscol",entry_getviscol,()->i32,super::getviscol(HOST));
entry!("getviscol2",entry_getviscol2,(col:i32,coladd:i32)->i32,super::getviscol2(HOST,col,coladd));
scratch!("coladvance_force",entry_coladvance_force,(wcol:i32)->i32,super::coladvance_force,(wcol));
scratch!("coladvance",entry_coladvance,(wp:Window,wcol:i32)->i32,super::coladvance,(wp,wcol));
scratch!("getvpos",entry_getvpos,(wp:Window,pos:*mut Position,wcol:i32)->i32,super::getvpos,(wp,pos,wcol));
entry!("inc_cursor",entry_inc_cursor,()->i32,super::inc_cursor(HOST));
entry!("dec_cursor",entry_dec_cursor,()->i32,super::dec_cursor(HOST));
entry!("get_cursor_rel_lnum",entry_get_cursor_rel_lnum,(wp:Window,lnum:i32)->i32,
    super::get_cursor_rel_lnum(HOST,wp,lnum));
entry!("check_pos",entry_check_pos,(buf:*mut c_void,pos:*mut Position)->(),super::check_pos(HOST,buf,pos));
entry!("check_cursor_lnum",entry_check_cursor_lnum,(win:Window)->(),super::check_cursor_lnum(HOST,win));
entry!("check_cursor_col",entry_check_cursor_col,(win:Window)->(),super::check_cursor_col(HOST,win));
entry!("check_cursor",entry_check_cursor,(wp:Window)->(),super::check_cursor(HOST,wp));
entry!("check_visual_pos",entry_check_visual_pos,()->(),super::check_visual_pos(HOST));
entry!("adjust_cursor_col",entry_adjust_cursor_col,()->(),super::adjust_cursor_col(HOST));
scratch!("set_leftcol",entry_set_leftcol,(leftcol:i32)->bool,super::set_leftcol,(leftcol));
entry!("gchar_cursor",entry_gchar_cursor,()->i32,super::gchar_cursor(HOST));
entry!("char_before_cursor",entry_char_before_cursor,()->i32,super::char_before_cursor(HOST));
entry!("pchar_cursor",entry_pchar_cursor,(c:c_char)->(),super::pchar_cursor(HOST,c as u8));
entry!("get_cursor_line_ptr",entry_get_cursor_line_ptr,()->*mut u8,super::get_cursor_line_ptr(HOST));
entry!("get_cursor_pos_ptr",entry_get_cursor_pos_ptr,()->*mut u8,super::get_cursor_pos_ptr(HOST));
entry!("get_cursor_line_len",entry_get_cursor_line_len,()->i32,super::get_cursor_line_len(HOST));
entry!("get_cursor_pos_len",entry_get_cursor_pos_len,()->i32,super::get_cursor_pos_len(HOST));
