//! Retired `edit.c` (REOVIM_RUST_CORE): its C entry points, the seventeen insert-mode host
//! tables, the file-scope state they pointed at, the two `static` callbacks they named and
//! the `linetabsize_str` inline whose address one table took now live here (plus a shim
//! that reaches `check_timestamps` through the message host). Every scalar
//! host field is the value of the original C initializer and every pointer names the same
//! object or function, except the fields `tests/edit_retired_edit_verify.py` lists as
//! collapsed: another host the kernels reach already exposes those globals, so the tables
//! leave them NULL and the kernels read them through the accessors below instead of adding
//! extern statics.
#![allow(dead_code, non_upper_case_globals)]
use super::{
    arrow, controller, dispatch, escape, lifecycle, machine, motion, movement, redraw, text, ui,
};
use crate::{decoration::ApiString, host_tables, value::mbyte::Position};
use core::{ffi::c_void, ptr};

/// `e_noinstext` from errors.h (gettext keys on the text, not the address).
pub(crate) static E_NOINSTEXT: &core::ffi::CStr = c"E29: No inserted text yet";

/// `offsetof(buf_T, b_last_insert)`.
const B_LAST_INSERT: usize = 1504;
/// `offsetof(buf_T, b_marktree) + offsetof(MarkTree, meta_root) + kMTMetaInline * 4`.
const B_META_INLINE: usize = 12504 + 8;

// `static` C callbacks of the retired file, ported one to one.
/// `RESET_FMARK(&curbuf->b_last_insert, curwin->w_cursor, curbuf->b_fnum,
/// mark_view_make(curwin, curwin->w_cursor))`.
pub(super) extern "C" fn reovim_insert_exit_mark() {
    // SAFETY: Single-threaded editor runtime; `curwin` and `curbuf` are live.
    unsafe {
        let window = *crate::value::marks::host::current_win();
        let cursor = *window.cast::<u8>().add(136_usize).cast::<Position>();
        let view = crate::value::marks::reovim_mark_view_make(
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(window),
            cursor,
        );
        let buffer = (*crate::value::marks::host::current_buf()).cast::<u8>();
        let mark = buffer
            .add(B_LAST_INSERT)
            .cast::<crate::value::marks::Mark>();
        crate::value::marks::reovim_free_fmark(ptr::read(mark));
        let cursor = *window.cast::<u8>().add(136_usize).cast::<Position>();
        ptr::write(
            mark,
            crate::value::marks::Mark {
                position: cursor,
                number: *buffer.add(0_usize).cast::<i32>(),
                timestamp: crate::os_time::reovim_os_time(),
                view,
                additional: ptr::null_mut(),
            },
        );
    }
}
/// `buf_meta_total(curbuf, kMTMetaInline) > 0`.
pub(super) extern "C" fn reovim_insert_inline_text() -> bool {
    // SAFETY: Single-threaded editor runtime; `curbuf` is live and `B_META_INLINE` is valid.
    unsafe {
        *(*crate::value::marks::host::current_buf())
            .cast::<u8>()
            .add(B_META_INLINE)
            .cast::<u32>()
            > 0
    }
}

/// `linetabsize_str(s)`, the plines.h inline: `linetabsize_col(0, s)`.
pub(super) unsafe extern "C" fn reovim_insert_line_width(s: *mut u8) -> i32 {
    unsafe { crate::cursor::plines::retired::entry_linetabsize_col(0, s) }
}

pub(super) use crate::fileio::retired::c_check_timestamps as reovim_insert_timestamps;

#[repr(transparent)]
pub struct NativeCallback(*const ());
// SAFETY: immutable list of function addresses.
unsafe impl Sync for NativeCallback {}
/// The ported static callbacks, in this order, for `tests/edit_retired_edit_verify.py`.
pub static reovim_edit_native_callbacks: [NativeCallback; 4] = [
    NativeCallback(reovim_insert_exit_mark as *const ()),
    NativeCallback(reovim_insert_inline_text as *const ()),
    NativeCallback(reovim_insert_line_width as *const ()),
    NativeCallback(reovim_insert_timestamps as *const ()),
];

// Globals another host already exposes; the collapsed host fields above read these.
pub(super) use crate::input::buffer::buffer_hf::disable_available as test_disable_char_avail;
pub(super) use crate::input::complete::host::extra_submode as edit_submode_extra;
pub(super) use crate::input::os::os_hf::hold_triggered as did_cursorhold;
pub(super) use crate::options::host::{
    cmdline_allow_reverse as p_ari, keymodel_start as km_startsel,
};
pub(super) use crate::value::normal_mode::host::smarttab as p_sta;
pub(super) use crate::value::window::host::{command_height as p_ch, start_of_line as p_sol};

// C entry points of the retired file.
macro_rules! entry {
    ($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,safe $body:expr)=>{
        entry!(@emit $c,$name,($($arg:$ty),*)->$ret,$body);
    };
    ($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
        entry!(@emit $c,$name,($($arg:$ty),*)->$ret,{
            // SAFETY: Caller upholds the C entry-point contract of the retired `edit.c`.
            unsafe{$body}
        });
    };
    (@emit $c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
        /// # Safety
        /// Retains the C entry point of the retired `edit.c`; same contract as the C function.
        #[unsafe(export_name = $c)] pub unsafe extern "C" fn $name($($arg:$ty),*)->$ret{$body}
    };
}
entry!("edit",entry_edit,(cmdchar:i32,startln:bool,count:i32)->bool,safe machine::reovim_edit(cmdchar,startln,count));
#[unsafe(export_name = "ins_need_undo_get")]
pub extern "C" fn entry_ins_need_undo_get() -> bool {
    super::reovim_ins_need_undo_get()
}
entry!("ins_redraw",entry_ins_redraw,(ready:bool)->(),safe redraw::reovim_ins_redraw(ready));
entry!("edit_putchar",entry_edit_putchar,(c:i32,highlight:bool)->(),safe ui::reovim_edit_putchar(c,highlight));
entry!("buf_prompt_text",entry_buf_prompt_text,(buf:*const c_void)->*mut u8,super::reovim_buf_prompt_text(buf));
entry!("prompt_text",entry_prompt_text,()->*mut u8,safe super::reovim_prompt_text());
entry!("prompt_curpos_editable",entry_prompt_curpos_editable,()->bool,safe super::reovim_prompt_curpos_editable());
entry!("edit_unputchar",entry_edit_unputchar,()->(),safe ui::reovim_edit_unputchar());
entry!("display_dollar",entry_display_dollar,(col:i32)->(),safe ui::reovim_display_dollar(col));
entry!("undisplay_dollar",entry_undisplay_dollar,()->(),safe ui::reovim_undisplay_dollar());
entry!("truncate_spaces",entry_truncate_spaces,(line:*mut u8,len:usize)->(),super::reovim_truncate_spaces(line,len));
entry!("backspace_until_column",entry_backspace_until_column,(col:i32)->(),safe lifecycle::reovim_backspace_until_column(col));
entry!("get_literal",entry_get_literal,(no_simplify:bool)->i32,safe super::reovim_get_literal(no_simplify));
entry!("insertchar",entry_insertchar,(c:i32,flags:i32,second_indent:i32)->(),safe text::reovim_insertchar(c,flags,second_indent));
entry!("start_arrow",entry_start_arrow,(end_insert_pos:*mut Position)->(),arrow::reovim_start_arrow(end_insert_pos));
entry!("stop_arrow",entry_stop_arrow,()->i32,safe arrow::reovim_stop_arrow());
entry!("set_last_insert",entry_set_last_insert,(c:i32)->(),safe super::reovim_set_last_insert(c));
#[unsafe(export_name = "free_last_insert")]
pub extern "C" fn entry_free_last_insert() {
    super::reovim_free_last_insert();
}
entry!("beginline",entry_beginline,(flags:i32)->(),safe motion::reovim_beginline(flags));
entry!("oneright",entry_oneright,()->i32,safe motion::reovim_oneright());
entry!("oneleft",entry_oneleft,()->i32,safe motion::reovim_oneleft());
entry!("cursor_up_inner",entry_cursor_up_inner,(wp:*mut c_void,n:i32,skip_conceal:bool)->(),motion::reovim_cursor_up_inner(wp,n,skip_conceal));
entry!("cursor_up",entry_cursor_up,(n:i32,upd_topline:bool)->i32,safe motion::reovim_cursor_up(n,upd_topline));
entry!("cursor_down_inner",entry_cursor_down_inner,(wp:*mut c_void,n:i32,skip_conceal:bool)->(),motion::reovim_cursor_down_inner(wp,n,skip_conceal));
entry!("cursor_down",entry_cursor_down,(n:i32,upd_topline:bool)->i32,safe motion::reovim_cursor_down(n,upd_topline));
entry!("stuff_inserted",entry_stuff_inserted,(c:i32,count:i32,no_esc:i32)->i32,safe text::reovim_stuff_inserted(c,count,no_esc));
#[unsafe(export_name = "get_last_insert")]
pub extern "C" fn entry_get_last_insert() -> ApiString {
    super::reovim_get_last_insert()
}
entry!("get_last_insert_save",entry_get_last_insert_save,()->*mut u8,safe super::reovim_get_last_insert_save());
entry!("replace_push",entry_replace_push,(str:*mut u8,len:usize)->(),super::reovim_replace_push(str,len));
#[unsafe(export_name = "replace_push_nul")]
pub extern "C" fn entry_replace_push_nul() {
    super::reovim_replace_push_nul();
}
#[unsafe(export_name = "replace_join")]
pub extern "C" fn entry_replace_join(off: i32) {
    super::reovim_replace_join(off);
}
entry!("ins_eol",entry_ins_eol,(c:i32)->bool,safe lifecycle::reovim_ins_eol(c));
entry!("ins_copychar",entry_ins_copychar,(lnum:i32)->i32,safe text::reovim_ins_copychar(lnum));
entry!("get_nolist_virtcol",entry_get_nolist_virtcol,()->i32,safe ui::reovim_get_nolist_virtcol());
#[unsafe(export_name = "get_can_cindent")]
pub extern "C" fn entry_get_can_cindent() -> bool {
    super::reovim_get_can_cindent()
}
#[unsafe(export_name = "set_can_cindent")]
pub extern "C" fn entry_set_can_cindent(val: bool) {
    super::reovim_set_can_cindent(val);
}
entry!("ins_apply_autocmds",entry_ins_apply_autocmds,(event:i32)->i32,safe controller::reovim_ins_apply_autocmds(event));
