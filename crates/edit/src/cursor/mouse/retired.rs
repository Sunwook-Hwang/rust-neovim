//! Retired `mouse.c` (REOVIM_RUST_CORE): its fifteen C entry points, the four host tables
//! (`reovim_mouse_host`, `reovim_mouse_jump_host`, `reovim_mouse_control_host`,
//! `reovim_mouse_click_host`), the file-scope state they pointed at and the two `static`
//! callbacks they named now live here. Every scalar host field is the value of the original
//! C initializer and every pointer names the same object or function (checked by
//! `tests/display_retired_mouse_verify.py`).
#![allow(non_upper_case_globals)]
use super::{click, control, jump};
pub(super) use crate::value::normal_mode::retired::entry_may_start_select as may_start_select;
use crate::{
    input::buffer::OperatorArguments,
    value::{Value, mbyte::Position},
};
use core::ffi::c_void;
use reovim_state::typed_refs::LiveWindow;

pub(super) use crate::value::normal_mode::retired::{
    entry_clearop as clearop, entry_clearopbeep as clearopbeep, entry_prep_redo as prep_redo,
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
pub(super) extern "C" fn reovim_mouse_invalid_direction(dir: i32) {
    let msg = format!("Invalid ins_mousescroll() argument: {dir}");
    crate::message::siemsg_bytes(msg.as_bytes())
}
pub(super) extern "C" fn reovim_mouse_fold(pos: Position, open: bool) {
    if open {
        crate::fold::retired::entry_openFold(pos, 1);
    } else {
        crate::fold::retired::entry_closeFold(pos, 1);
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

// C entry points of the retired file.
macro_rules! entry {
    ($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,safe $body:expr)=>{
        entry!(@emit [] $c,$name,($($arg:$ty),*)->$ret,$body);
    };
    ($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
        entry!(@emit [unsafe] $c,$name,($($arg:$ty),*)->$ret,{
            // SAFETY: Caller upholds the C entry-point contract of the retired `mouse.c`.
            unsafe{$body}
        });
    };
    (@emit [$($uns:tt)*] $c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
        /// # Safety
        /// Retains the C entry point of the retired `mouse.c`; same contract as the C function.
        #[unsafe(export_name = $c)] pub $($uns)* extern "C" fn $name($($arg:$ty),*)->$ret{$body}
    };
}
type Window = *mut c_void;
entry!("do_mouse",entry_do_mouse,(oap:*mut OperatorArguments,c:i32,dir:i32,count:i32,fixindent:bool)->bool,
    click::reovim_do_mouse(oap.as_mut(),c,dir,count,fixindent));
entry!("ins_mouse",entry_ins_mouse,(c:i32)->(),safe click::reovim_ins_mouse(c));
entry!("do_mousescroll",entry_do_mousescroll,(cap:*mut control::Command)->(),control::do_mousescroll(&mut *cap));
entry!("ins_mousescroll",entry_ins_mousescroll,(dir:i32)->(),safe control::reovim_ins_mousescroll(dir));
entry!("is_mouse_key",entry_is_mouse_key,(c:i32)->bool,safe super::reovim_is_mouse_key(c));
entry!("reset_dragwin",entry_reset_dragwin,()->(),safe super::reovim_reset_dragwin());
entry!("jump_to_mouse",entry_jump_to_mouse,(flags:i32,inclusive:*mut bool,which_button:i32)->i32,
    jump::reovim_jump_to_mouse(flags,inclusive.as_mut(),which_button));
entry!("nv_mousescroll",entry_nv_mousescroll,(cap:*mut control::Command)->(),control::reovim_nv_mousescroll(&mut *cap));
entry!("nv_mouse",entry_nv_mouse,(cap:*mut control::Command)->(),click::reovim_nv_mouse(&mut *cap));
entry!("mouse_comp_pos",entry_mouse_comp_pos,(w:Window,row:*mut i32,col:*mut i32,lnum:*mut i32)->bool,
    super::reovim_mouse_comp_pos(LiveWindow::from_raw(w).expect("live window pointer"),&mut *row,&mut *col,&mut *lnum));
entry!("mouse_find_win_inner",entry_mouse_find_win_inner,(grid:*mut i32,row:*mut i32,col:*mut i32)->Window,
    super::inner(&mut *grid,&mut *row,&mut *col).map_or(core::ptr::null_mut(),|w| w.as_ptr()));
entry!("mouse_find_win_outer",entry_mouse_find_win_outer,(grid:*mut i32,row:*mut i32,col:*mut i32)->Window,
    super::outer(&mut *grid,&mut *row,&mut *col).map_or(core::ptr::null_mut(),|w| w.as_ptr()));
entry!("vcol2col",entry_vcol2col,(w:Window,lnum:i32,vcol:i32,coladd:*mut i32)->i32,
    super::vcol2col(LiveWindow::from_raw(w).expect("live window pointer"),lnum,vcol,coladd.as_mut()));
entry!("setmouse",entry_setmouse,()->(),safe super::reovim_setmouse());
entry!("f_getmousepos",entry_f_getmousepos,(args:*mut Value,ret:*mut Value,data:*mut c_void)->(),
    super::reovim_f_getmousepos(args,ret,data));
