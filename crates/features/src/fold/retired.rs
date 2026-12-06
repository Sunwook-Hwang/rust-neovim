//! Retired `fold.c`: under REOVIM_RUST_CORE the C file no longer compiles. Its entry
//! points, the eight fold host tables, its file-scope state and the static C callbacks
//! the tables named live here. Every scalar host field is the value of the original C
//! initializer on the build target (checked by `tests/deco_retired_fold_verify.py`).
#![allow(non_upper_case_globals, non_snake_case)]
use super::{text::TextState, *};
use crate::{
    decoration::{NativeVec, VirtChunk},
    startup::globals_retired,
    value::Value,
};
use core::ffi::c_char;
use reovim_base::SyncCell;

use crate::message::emsg;
pub(super) use crate::storage::change::retired::changed_lines;
pub(super) use crate::storage::memline::native::{
    ml_get_buf, ml_get_buf_len, ml_get_len, ml_replace_buf,
};
pub(super) use crate::storage::undo::retired::entry_u_save as u_save;
pub(super) use crate::storage::updates::buf_updates_send_changes;
pub(super) use crate::text_unicode::entry_vim_strchr as vim_strchr;
pub(super) use crate::upcalls_l3::reovim_upcall_l3_syn_get_foldlevel as syn_get_foldlevel;
pub(super) use crate::upcalls_l4_display::reovim_upcall_l4d_diff_infold as diff_infold;
pub(super) use crate::upcalls_l4_display::reovim_upcall_l4d_diff_lnum_win as diff_lnum_win;
pub(super) use crate::upcalls_l4_display::reovim_upcall_l4d_em_splice_cols as extmark_splice_cols;
pub(super) use crate::upcalls_l4_eval::reovim_upcall_l4e_e_eval_foldexpr as eval_foldexpr;
pub(super) use crate::upcalls_l4_eval::reovim_upcall_l4e_t_vim_isprintc as vim_isprintc;
pub(super) use crate::upcalls_l4_eval::{
    reovim_upcall_l4e_v_get_nr as reovim_fold_native_text_number,
    reovim_upcall_l4e_v_get_str as reovim_fold_native_text_string,
    reovim_upcall_l4e_v_set_nr as reovim_fold_native_set_number,
};
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_changed_window_setting as changed_window_setting;
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor_col as check_cursor_col;
pub(super) use crate::upcalls_l5_cursor::reovim_upcall_l5c_plines_win_nofold as plines_win_nofold;
pub(super) use crate::upcalls_l5_edit::reovim_upcall_l5e_m_setpcmark as setpcmark;
pub(super) use crate::upcalls_l5_edit::reovim_upcall_l5e_op_skip_comment as skip_comment;
pub(super) use crate::upcalls_l5_edit::{
    reovim_upcall_l5e_i_get_indent_buf as get_indent_buf,
    reovim_upcall_l5e_i_get_sw_value as get_sw_value,
};
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck as line_breakcheck;
pub(super) use crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_win_range_later as redraw_win_range_later;
pub(super) use crate::upcalls_l6_screen::{
    reovim_upcall_l6s_redraw_buf_later as redraw_buf_later,
    reovim_upcall_l6s_redraw_curbuf_later as redraw_curbuf_later,
    reovim_upcall_l6s_redraw_later as redraw_later,
};
pub(super) use crate::value::mbyte::retired::{mb_adjust_cursor, utfc_ptr2len};

// File-scope state of the retired C file.
/// Set when redrawing is needed.
pub(super) static fold_changed: SyncCell<bool> = SyncCell::new(false);
/// Lines between `invalid_top` and `invalid_bot` have an undefined fold level while the
/// folds of the window being updated are rebuilt.
pub(super) static invalid_top: SyncCell<i32> = SyncCell::new(0);
pub(super) static invalid_bot: SyncCell<i32> = SyncCell::new(0);
/// Line whose fold level is cached in `prev_lnum_lvl`; zero when none is.
pub(super) static prev_lnum: SyncCell<i32> = SyncCell::new(0);
pub(super) static prev_lnum_lvl: SyncCell<i32> = SyncCell::new(-1);
pub(super) static foldstartmarkerlen: SyncCell<usize> = SyncCell::new(0);
pub(super) static foldendmarker: SyncCell<*mut u8> = SyncCell::new(ptr::null_mut());
pub(super) static foldendmarkerlen: SyncCell<usize> = SyncCell::new(0);
pub(super) static reovim_fold_text_state: SyncCell<TextState> = SyncCell::new(TextState {
    error: false,
    window: ptr::null_mut(),
    line: 0,
    entered: false,
});

/// `kExtmarkUndo` (extmark_defs.h).
pub(super) const EXTMARK_UNDO: i32 = 1;
/// `UPD_NOT_VALID` (drawscreen.h).
pub(super) const UPD_NOT_VALID: i32 = 40;
/// `FORWARD` (vim_defs.h).
pub(super) const FORWARD: i32 = 1;
/// `VV_LNUM`, `VV_FOLDSTART`, `VV_FOLDEND`, `VV_FOLDDASHES` and `VV_FOLDLEVEL` (eval.h).
pub(super) const VV_LNUM: i32 = 9;
pub(super) const VV_FOLDSTART: i32 = 23;
pub(super) const VV_FOLDEND: i32 = 24;
pub(super) const VV_FOLDDASHES: i32 = 25;
pub(super) const VV_FOLDLEVEL: i32 = 26;

// `win_T`, `buf_T` and `typval_T` field offsets of the original initializers.
pub(super) const W_CURSOR: usize = 136;
pub(super) const W_P_FDI: usize = 864;
pub(super) const W_P_FDL: usize = 872;
pub(super) const W_P_FMR: usize = 936;
/// `w_p_script_ctx[kWinOptFoldtext]`.
pub(super) const W_P_SCRIPT_CTX_FOLDTEXT: usize = 1752;
pub(super) const TV_NUMBER: usize = 8;

const fn s(text: &CStr) -> *const c_char {
    text.as_ptr()
}
use core::ffi::CStr;

// Static C callbacks of the retired file, ported. `reovim_fold_native_callbacks` lists
// them so the retirement test can compare the host fields against them. `_()` and
// `NGETTEXT()` do not translate in this build (`ENABLE_LIBINTL=OFF`).

pub(super) unsafe extern "C-unwind" fn reovim_fold_native_text_plural(
    builtin: bool,
    count: i32,
) -> *const u8 {
    let text: &CStr = match (builtin, count == 1) {
        (true, true) => c"+-%s%3d line: ",
        (true, false) => c"+-%s%3d lines: ",
        (false, true) => c"+--%3d line folded",
        (false, false) => c"+--%3d lines folded ",
    };
    text.as_ptr().cast()
}
pub(super) unsafe extern "C-unwind" fn reovim_fold_native_marker_error() {
    // SAFETY: `e_modifiable` is a valid NUL-terminated global error string.
    unsafe {
        emsg((&raw const globals_retired::e_modifiable).cast());
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_fold_native_manual_error(create: bool) {
    // SAFETY: Static NUL-terminated error strings passed to `emsg` on the editor thread.
    unsafe {
        emsg(
            if create {
                s(c"E350: Cannot create fold with current 'foldmethod'")
            } else {
                s(c"E351: Cannot delete fold with current 'foldmethod'")
            }
            .cast(),
        );
    }
}
pub(super) unsafe extern "C-unwind" fn reovim_fold_native_nofold_error() {
    // SAFETY: Static NUL-terminated error string passed to `emsg` on the editor thread.
    unsafe {
        emsg(s(c"E490: No fold found").cast());
    }
}
// The `foldlevel*` level getters: `foldUpdateIEMSRecurse` callers identify the method by
// these addresses.
pub(super) unsafe extern "C-unwind" fn reovim_fold_native_indent_getter(info: *mut FoldLine) {
    // SAFETY: Caller passes a valid `FoldLine` pointer from the fold update loop.
    unsafe { engine::reovim_fold_indent_level(info) }
}
pub(super) unsafe extern "C-unwind" fn reovim_fold_native_expr_getter(info: *mut FoldLine) {
    // SAFETY: Caller passes a valid `FoldLine` pointer from the fold update loop.
    unsafe { engine::reovim_fold_expr_level(info) }
}
pub(super) unsafe extern "C-unwind" fn reovim_fold_native_marker_getter(info: *mut FoldLine) {
    // SAFETY: Caller passes a valid `FoldLine` pointer from the fold update loop.
    unsafe { reovim_fold_marker_level(info) }
}
pub(super) unsafe extern "C-unwind" fn reovim_fold_native_syntax_getter(info: *mut FoldLine) {
    // SAFETY: Caller passes a valid `FoldLine` pointer from the fold update loop.
    unsafe { engine::reovim_fold_syntax_level(info) }
}
pub(super) unsafe extern "C-unwind" fn reovim_fold_native_diff_getter(info: *mut FoldLine) {
    // SAFETY: Caller passes a valid `FoldLine` pointer from the fold update loop.
    unsafe { engine::reovim_fold_diff_level(info) }
}

/// A callback address; immutable and process-lifetime.
#[repr(transparent)]
pub struct Callback(*const ());
// SAFETY: function addresses are immutable.
unsafe impl Sync for Callback {}
/// The ported static callbacks, in this order, for `tests/deco_retired_fold_verify.py`.
pub static reovim_fold_native_callbacks: [Callback; 12] = [
    Callback(reovim_fold_native_text_number as *const ()),
    Callback(reovim_fold_native_text_string as *const ()),
    Callback(reovim_fold_native_text_plural as *const ()),
    Callback(reovim_fold_native_set_number as *const ()),
    Callback(reovim_fold_native_marker_error as *const ()),
    Callback(reovim_fold_native_manual_error as *const ()),
    Callback(reovim_fold_native_nofold_error as *const ()),
    Callback(reovim_fold_native_indent_getter as *const ()),
    Callback(reovim_fold_native_expr_getter as *const ()),
    Callback(reovim_fold_native_marker_getter as *const ()),
    Callback(reovim_fold_native_syntax_getter as *const ()),
    Callback(reovim_fold_native_diff_getter as *const ()),
];

pub static reovim_fold_finish_host: u8 = 0;

// C entry points of the retired file.
macro_rules! entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
 /// # Safety
 /// Retains the C entry point of the retired `fold.c`; same contract as the C function.
 #[unsafe(export_name = $c)] pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
}}
type Window = *mut c_void;
entry!("copyFoldingState",entry_copyFoldingState,(from:Window,to:Window)->(),reovim_fold_copy_state(from,to));
entry!("hasAnyFolding",entry_hasAnyFolding,(w:Window)->i32,reovim_fold_any(w));
entry!("hasFolding",entry_hasFolding,(w:Window,line:i32,first:*mut i32,last:*mut i32)->bool,reovim_fold_has(w,line,first,last));
entry!("hasFoldingWin",entry_hasFoldingWin,(w:Window,line:i32,first:*mut i32,last:*mut i32,cache:bool,info:*mut FoldInfo)->bool,
    reovim_fold_has_window(w,line,first,last,cache,info));
entry!("lineFolded",entry_lineFolded,(w:Window,line:i32)->bool,reovim_fold_line_folded(w,line));
entry!("fold_info",entry_fold_info,(w:Window,line:i32)->FoldInfo,reovim_fold_info(w,line));
entry!("foldmethodIsManual",entry_foldmethodIsManual,(w:Window)->bool,reovim_fold_method_manual(w));
entry!("foldmethodIsIndent",entry_foldmethodIsIndent,(w:Window)->bool,reovim_fold_method_indent(w));
entry!("foldmethodIsExpr",entry_foldmethodIsExpr,(w:Window)->bool,reovim_fold_method_expr(w));
entry!("foldmethodIsMarker",entry_foldmethodIsMarker,(w:Window)->bool,reovim_fold_method_marker(w));
entry!("foldmethodIsSyntax",entry_foldmethodIsSyntax,(w:Window)->bool,reovim_fold_method_syntax(w));
entry!("foldmethodIsDiff",entry_foldmethodIsDiff,(w:Window)->bool,reovim_fold_method_diff(w));
entry!("closeFold",entry_closeFold,(pos:Position,count:i32)->(),reovim_fold_close(pos,count));
entry!("closeFoldRecurse",entry_closeFoldRecurse,(pos:Position)->(),reovim_fold_close_recursive(pos));
entry!("opFoldRange",entry_opFoldRange,(first:Position,last:Position,opening:i32,recurse:i32,had_visual:bool)->(),
    reovim_fold_range(first,last,opening,recurse,had_visual));
entry!("openFold",entry_openFold,(pos:Position,count:i32)->(),reovim_fold_open(pos,count));
entry!("openFoldRecurse",entry_openFoldRecurse,(pos:Position)->(),reovim_fold_open_recursive(pos));
entry!("foldOpenCursor",entry_foldOpenCursor,()->(),reovim_fold_open_cursor());
entry!("newFoldLevel",entry_newFoldLevel,()->(),reovim_fold_new_level());
entry!("foldCheckClose",entry_foldCheckClose,()->(),reovim_fold_check_close());
entry!("foldManualAllowed",entry_foldManualAllowed,(create:bool)->i32,reovim_fold_manual_allowed(create));
entry!("foldCreate",entry_foldCreate,(w:Window,start:Position,end:Position)->(),reovim_fold_create(w,start,end));
entry!("deleteFold",entry_deleteFold,(w:Window,start:i32,end:i32,recursive:i32,had_visual:bool)->(),
    reovim_fold_delete(w,start,end,recursive,had_visual));
entry!("clearFolding",entry_clearFolding,(w:Window)->(),reovim_fold_clear(w));
entry!("foldUpdate",entry_foldUpdate,(w:Window,top:i32,bottom:i32)->(),reovim_fold_update(w,top,bottom));
entry!("foldUpdateAfterInsert",entry_foldUpdateAfterInsert,()->(),reovim_fold_update_after_insert());
entry!("foldUpdateAll",entry_foldUpdateAll,(w:Window)->(),reovim_fold_update_all(w));
entry!("foldMoveTo",entry_foldMoveTo,(updown:bool,dir:i32,count:i32)->i32,reovim_fold_move_to(updown,dir,count));
entry!("foldInitWin",entry_foldInitWin,(w:Window)->(),reovim_fold_init(w));
entry!("find_wl_entry",entry_find_wl_entry,(w:Window,line:i32)->i32,reovim_fold_cache_entry(w,line));
entry!("foldAdjustVisual",entry_foldAdjustVisual,()->(),finish::reovim_fold_visual());
entry!("foldAdjustCursor",entry_foldAdjustCursor,(w:Window)->(),reovim_fold_adjust_cursor(w));
entry!("cloneFoldGrowArray",entry_cloneFoldGrowArray,(from:*mut GArray,to:*mut GArray)->(),reovim_fold_clone(from,to));
entry!("deleteFoldRecurse",entry_deleteFoldRecurse,(buffer:*mut c_void,array:*mut GArray)->(),reovim_fold_delete_tree(buffer,array));
entry!("foldMarkAdjust",entry_foldMarkAdjust,(w:Window,line1:i32,line2:i32,amount:i32,after:i32)->(),
    reovim_fold_adjust(w,line1,line2,amount,after));
entry!("getDeepestNesting",entry_getDeepestNesting,(w:Window)->i32,reovim_fold_deepest_window(w));
entry!("get_foldtext",entry_get_foldtext,(w:Window,line:i32,last:i32,info:FoldInfo,buf:*mut u8,vt:*mut NativeVec<VirtChunk>)->*mut u8,
    text::get_text(w,line,last,info,buf,vt));
entry!("foldMoveRange",entry_foldMoveRange,(w:Window,array:*mut GArray,line1:i32,line2:i32,dest:i32)->(),
    reovim_fold_move_range(w,array,line1,line2,dest));
entry!("put_folds",entry_put_folds,(file:*mut c_void,w:Window)->i32,finish::reovim_fold_put(file,w));
entry!("f_foldclosed",entry_f_foldclosed,(args:*mut c_void,result:*mut c_void,_data:*mut c_void)->(),
    finish::reovim_fold_script_closed(args,result,false));
entry!("f_foldclosedend",entry_f_foldclosedend,(args:*mut c_void,result:*mut c_void,_data:*mut c_void)->(),
    finish::reovim_fold_script_closed(args,result,true));
entry!("f_foldlevel",entry_f_foldlevel,(args:*mut c_void,result:*mut c_void,_data:*mut c_void)->(),
    finish::reovim_fold_script_level(args,result));
entry!("f_foldtext",entry_f_foldtext,(_args:*mut Value,result:*mut Value,_data:*mut c_void)->(),
    text::builtin(result));
entry!("f_foldtextresult",entry_f_foldtextresult,(args:*mut Value,result:*mut Value,_data:*mut c_void)->(),
    text::builtin_result(args,result));
