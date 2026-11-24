//! Retired `mouse.c` (REOVIM_RUST_CORE): its fifteen C entry points, the four host tables
//! (`reovim_mouse_host`, `reovim_mouse_jump_host`, `reovim_mouse_control_host`,
//! `reovim_mouse_click_host`), the file-scope state they pointed at and the two `static`
//! callbacks they named now live here. Every scalar host field is the value of the original
//! C initializer and every pointer names the same object or function (checked by
//! `tests/display_retired_mouse_verify.py`).
#![allow(non_upper_case_globals)]
use super::{Host, click, control, jump};
pub(super) use crate::value::normal_mode::retired::{
    entry_may_start_select as may_start_select, entry_nv_scroll_line as nv_scroll_line,
};
use crate::{
    input::buffer::OperatorArguments,
    value::{Value, mbyte::Position},
};
use core::ffi::c_void;

#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    pub(super) fn clearopbeep(oap: *mut c_void);
    pub(super) fn clearop(oap: *mut c_void);
    pub(super) fn prep_redo(
        regname: i32,
        num: i32,
        cmd1: i32,
        cmd2: i32,
        cmd3: i32,
        cmd4: i32,
        cmd5: i32,
    );
}

// File-scope state of the retired file.
pub(super) static mut orig_topline: i32 = 0;
pub(super) static mut orig_topfill: i32 = 0;
pub(super) static mut got_click: bool = false;
pub(super) static mut dragwin: *mut c_void = core::ptr::null_mut();
pub(super) static mut reovim_mouse_jump_state: jump::State = jump::State {
    status_offset: 0,
    separator_offset: 0,
    status: false,
    separator: false,
    winbar: false,
    statuscolumn: false,
    previous_row: -1,
    previous_col: -1,
    dragged: 0,
};
pub(super) static mut reovim_click_in_tab_line: bool = false;
pub(super) static mut reovim_click_original_cursor: Position = Position {
    line: 0,
    col: 0,
    extra: 0,
};
/// `K_LEFTMOUSE, K_LEFTMOUSE_NM, K_LEFTDRAG, K_LEFTRELEASE, K_LEFTRELEASE_NM, K_MOUSEMOVE,
/// K_MIDDLEMOUSE, K_MIDDLEDRAG, K_MIDDLERELEASE, K_RIGHTMOUSE, K_RIGHTDRAG, K_RIGHTRELEASE,
/// K_MOUSEDOWN, K_MOUSEUP, K_MOUSELEFT, K_MOUSERIGHT, K_X1MOUSE, K_X1DRAG, K_X1RELEASE,
/// K_X2MOUSE, K_X2DRAG, K_X2RELEASE`.
pub(super) static reovim_mouse_keys: [i32; 22] = [
    -11517, -17917, -11773, -12029, -18173, -25853, -12285, -12541, -12797, -13053, -13309, -13565,
    -19453, -19709, -19965, -20221, -23037, -23293, -23549, -23805, -24061, -24317,
];

// `static` C callbacks of the retired file, ported one to one.
pub(super) unsafe extern "C" fn reovim_mouse_invalid_direction(dir: i32) {
    let msg = format!("Invalid ins_mousescroll() argument: {dir}");
    unsafe { crate::message::siemsg_bytes(msg.as_bytes()) }
}
pub(super) unsafe extern "C" fn reovim_mouse_fold(pos: Position, open: bool) {
    unsafe {
        if open {
            crate::fold::retired::entry_openFold(pos, 1);
        } else {
            crate::fold::retired::entry_closeFold(pos, 1);
        }
    }
}

#[repr(transparent)]
pub struct NativeCallback(*const ());
// SAFETY: immutable list of function addresses.
unsafe impl Sync for NativeCallback {}
/// The ported static callbacks, in this order, for `tests/display_retired_mouse_verify.py`.
pub static reovim_mouse_native_callbacks: [NativeCallback; 2] = [
    NativeCallback(reovim_mouse_invalid_direction as *const ()),
    NativeCallback(reovim_mouse_fold as *const ()),
];

#[unsafe(no_mangle)]
pub static reovim_mouse_host: Host = Host(0);

pub static reovim_mouse_jump_host: jump::Host = jump::Host(0);

pub static reovim_mouse_control_host: control::Host = control::Host(0);

pub static reovim_mouse_click_host: click::Host = click::Host(0);

const MOUSE: *const Host = &raw const reovim_mouse_host;
const JUMP: *const jump::Host = &raw const reovim_mouse_jump_host;
const CONTROL: *const control::Host = &raw const reovim_mouse_control_host;
const CLICK: *const click::Host = &raw const reovim_mouse_click_host;

// C entry points of the retired file.
macro_rules! entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
 /// # Safety
 /// Retains the C entry point of the retired `mouse.c`; same contract as the C function.
 #[unsafe(export_name = $c)] pub unsafe extern "C" fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
}}
type Window = *mut c_void;
entry!("do_mouse",entry_do_mouse,(oap:*mut OperatorArguments,c:i32,dir:i32,count:i32,fixindent:bool)->bool,
    click::reovim_do_mouse(oap,c,dir,count,fixindent,CLICK));
entry!("ins_mouse",entry_ins_mouse,(c:i32)->(),click::reovim_ins_mouse(c,CLICK));
entry!("do_mousescroll",entry_do_mousescroll,(cap:*mut control::Command)->(),control::reovim_do_mousescroll(cap,CONTROL));
entry!("ins_mousescroll",entry_ins_mousescroll,(dir:i32)->(),control::reovim_ins_mousescroll(dir,CONTROL));
entry!("is_mouse_key",entry_is_mouse_key,(c:i32)->bool,super::reovim_is_mouse_key(c,MOUSE));
entry!("reset_dragwin",entry_reset_dragwin,()->(),super::reovim_reset_dragwin(MOUSE));
entry!("jump_to_mouse",entry_jump_to_mouse,(flags:i32,inclusive:*mut bool,which_button:i32)->i32,
    jump::reovim_jump_to_mouse(flags,inclusive,which_button,JUMP));
entry!("nv_mousescroll",entry_nv_mousescroll,(cap:*mut control::Command)->(),control::reovim_nv_mousescroll(cap,CONTROL));
entry!("nv_mouse",entry_nv_mouse,(cap:*mut control::Command)->(),click::reovim_nv_mouse(cap,CLICK));
entry!("mouse_comp_pos",entry_mouse_comp_pos,(w:Window,row:*mut i32,col:*mut i32,lnum:*mut i32)->bool,
    super::reovim_mouse_comp_pos(w,row,col,lnum,MOUSE));
entry!("mouse_find_win_inner",entry_mouse_find_win_inner,(grid:*mut i32,row:*mut i32,col:*mut i32)->Window,
    super::reovim_mouse_find_win_inner(grid,row,col,MOUSE));
entry!("mouse_find_win_outer",entry_mouse_find_win_outer,(grid:*mut i32,row:*mut i32,col:*mut i32)->Window,
    super::reovim_mouse_find_win_outer(grid,row,col,MOUSE));
entry!("vcol2col",entry_vcol2col,(w:Window,lnum:i32,vcol:i32,coladd:*mut i32)->i32,
    super::reovim_vcol2col(w,lnum,vcol,coladd,MOUSE));
entry!("setmouse",entry_setmouse,()->(),super::reovim_setmouse(MOUSE));
entry!("f_getmousepos",entry_f_getmousepos,(args:*mut Value,ret:*mut Value,data:*mut c_void)->(),
    super::reovim_f_getmousepos(args,ret,data,MOUSE));
