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
use core::{cell::Cell, ffi::c_char};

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

/// Thread-local runtime state for the folding subsystem (replacing the retired C file-scope globals).
pub(super) struct FoldRuntimeState {
    fold_changed: Cell<bool>,
    invalid_top: Cell<i32>,
    invalid_bot: Cell<i32>,
    prev_lnum: Cell<i32>,
    prev_lnum_lvl: Cell<i32>,
    fold_start_marker_len: Cell<usize>,
    fold_end_marker: Cell<*mut u8>,
    fold_end_marker_len: Cell<usize>,
    text_state: Cell<TextState>,
}

impl FoldRuntimeState {
    const fn new() -> Self {
        Self {
            fold_changed: Cell::new(false),
            invalid_top: Cell::new(0),
            invalid_bot: Cell::new(0),
            prev_lnum: Cell::new(0),
            prev_lnum_lvl: Cell::new(-1),
            fold_start_marker_len: Cell::new(0),
            fold_end_marker: Cell::new(ptr::null_mut()),
            fold_end_marker_len: Cell::new(0),
            text_state: Cell::new(TextState {
                error: false,
                window: ptr::null_mut(),
                line: 0,
                entered: false,
            }),
        }
    }
}

std::thread_local! {
    static FOLD_STATE: FoldRuntimeState = const { FoldRuntimeState::new() };
}

#[inline]
pub(super) fn fold_changed() -> bool {
    FOLD_STATE.with(|s| s.fold_changed.get())
}

#[inline]
pub(super) fn set_fold_changed(changed: bool) {
    FOLD_STATE.with(|s| s.fold_changed.set(changed));
}

#[inline]
pub(super) fn invalid_top() -> i32 {
    FOLD_STATE.with(|s| s.invalid_top.get())
}

#[inline]
pub(super) fn invalid_range() -> (i32, i32) {
    FOLD_STATE.with(|s| (s.invalid_top.get(), s.invalid_bot.get()))
}

#[inline]
pub(super) fn set_invalid_range(top: i32, bot: i32) {
    FOLD_STATE.with(|s| {
        s.invalid_top.set(top);
        s.invalid_bot.set(bot);
    });
}

#[inline]
pub(super) fn clear_invalid_range() {
    FOLD_STATE.with(|s| s.invalid_top.set(0));
}

#[inline]
pub(super) fn prev_level() -> (i32, i32) {
    FOLD_STATE.with(|s| (s.prev_lnum.get(), s.prev_lnum_lvl.get()))
}

#[inline]
pub(super) fn set_prev_level(line: i32, level: i32) {
    FOLD_STATE.with(|s| {
        s.prev_lnum.set(line);
        s.prev_lnum_lvl.set(level);
    });
}

#[inline]
pub(super) fn clear_prev_level() {
    FOLD_STATE.with(|s| s.prev_lnum.set(0));
}

#[inline]
pub(super) fn start_marker_len() -> usize {
    FOLD_STATE.with(|s| s.fold_start_marker_len.get())
}

#[inline]
pub(super) fn end_marker() -> (*mut u8, usize) {
    FOLD_STATE.with(|s| (s.fold_end_marker.get(), s.fold_end_marker_len.get()))
}

#[inline]
pub(super) fn set_markers(start_len: usize, end_ptr: *mut u8, end_len: usize) {
    FOLD_STATE.with(|s| {
        s.fold_start_marker_len.set(start_len);
        s.fold_end_marker.set(end_ptr);
        s.fold_end_marker_len.set(end_len);
    });
}

#[inline]
pub(super) fn text_state() -> TextState {
    FOLD_STATE.with(|s| s.text_state.get())
}

#[inline]
pub(super) fn set_text_state(state: TextState) {
    FOLD_STATE.with(|s| s.text_state.set(state));
}

#[inline]
pub(super) fn update_text_state(f: impl FnOnce(&mut TextState)) {
    FOLD_STATE.with(|s| {
        let mut state = s.text_state.get();
        f(&mut state);
        s.text_state.set(state);
    });
}

/// Unwind-safe guard that marks `foldtextresult()` as entered and clears it on drop.
pub(super) struct FoldTextEnteredGuard;

impl FoldTextEnteredGuard {
    pub(super) fn try_enter() -> Option<Self> {
        FOLD_STATE.with(|s| {
            let mut state = s.text_state.get();
            if state.entered {
                None
            } else {
                state.entered = true;
                s.text_state.set(state);
                Some(Self)
            }
        })
    }
}

impl Drop for FoldTextEnteredGuard {
    fn drop(&mut self) {
        update_text_state(|state| state.entered = false);
    }
}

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

pub(super) fn reovim_fold_native_text_plural(builtin: bool, count: i32) -> *const u8 {
    let text: &CStr = match (builtin, count == 1) {
        (true, true) => c"+-%s%3d line: ",
        (true, false) => c"+-%s%3d lines: ",
        (false, true) => c"+--%3d line folded",
        (false, false) => c"+--%3d lines folded ",
    };
    text.as_ptr().cast()
}
pub(super) fn reovim_fold_native_marker_error() {
    // SAFETY: `e_modifiable` is a valid NUL-terminated global error string.
    unsafe {
        emsg((&raw const globals_retired::e_modifiable).cast());
    }
}
pub(super) fn reovim_fold_native_manual_error(create: bool) {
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
pub(super) fn reovim_fold_native_nofold_error() {
    // SAFETY: Static NUL-terminated error string passed to `emsg` on the editor thread.
    unsafe {
        emsg(s(c"E490: No fold found").cast());
    }
}
// The `foldlevel*` level getters: `foldUpdateIEMSRecurse` callers identify the method by
// these addresses.
pub(super) use super::marker_level as reovim_fold_native_marker_getter;
pub(super) use engine::diff_level as reovim_fold_native_diff_getter;
pub(super) use engine::expr_level as reovim_fold_native_expr_getter;
pub(super) use engine::indent_level as reovim_fold_native_indent_getter;
pub(super) use engine::syntax_level as reovim_fold_native_syntax_getter;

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
macro_rules! safe_entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
 #[unsafe(export_name = $c)] pub extern "C-unwind" fn $name($($arg:$ty),*)->$ret{$body}
}}
macro_rules! entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
 /// # Safety
 /// Retains the C entry point of the retired `fold.c`; same contract as the C function.
 #[unsafe(export_name = $c)] pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)->$ret{
     // SAFETY: Caller upholds the C entry-point contract of the retired `fold.c`.
     unsafe{$body}
 }
}}
type Window = *mut c_void;
safe_entry!("copyFoldingState",entry_copyFoldingState,(from:Window,to:Window)->(),reovim_fold_copy_state(from,to));
entry!("hasAnyFolding",entry_hasAnyFolding,(w:Window)->i32,reovim_fold_any(w));
entry!("hasFolding",entry_hasFolding,(w:Window,line:i32,first:*mut i32,last:*mut i32)->bool,reovim_fold_has(w,line,first,last));
entry!("hasFoldingWin",entry_hasFoldingWin,(w:Window,line:i32,first:*mut i32,last:*mut i32,cache:bool,info:*mut FoldInfo)->bool,
    reovim_fold_has_window(w,line,first,last,cache,info));
safe_entry!("lineFolded",entry_lineFolded,(w:Window,line:i32)->bool,reovim_fold_line_folded(w,line));
safe_entry!("fold_info",entry_fold_info,(w:Window,line:i32)->FoldInfo,fold_info(w,line));
safe_entry!("foldmethodIsManual",entry_foldmethodIsManual,(w:Window)->bool,reovim_fold_method_manual(w));
safe_entry!("foldmethodIsIndent",entry_foldmethodIsIndent,(w:Window)->bool,reovim_fold_method_indent(w));
safe_entry!("foldmethodIsExpr",entry_foldmethodIsExpr,(w:Window)->bool,reovim_fold_method_expr(w));
safe_entry!("foldmethodIsMarker",entry_foldmethodIsMarker,(w:Window)->bool,reovim_fold_method_marker(w));
safe_entry!("foldmethodIsSyntax",entry_foldmethodIsSyntax,(w:Window)->bool,reovim_fold_method_syntax(w));
safe_entry!("foldmethodIsDiff",entry_foldmethodIsDiff,(w:Window)->bool,reovim_fold_method_diff(w));
entry!("closeFold",entry_closeFold,(pos:Position,count:i32)->(),reovim_fold_close(pos,count));
safe_entry!("closeFoldRecurse",entry_closeFoldRecurse,(pos:Position)->(),reovim_fold_close_recursive(pos));
safe_entry!("opFoldRange",entry_opFoldRange,(first:Position,last:Position,opening:i32,recurse:i32,had_visual:bool)->(),
    reovim_fold_range(first,last,opening,recurse,had_visual));
entry!("openFold",entry_openFold,(pos:Position,count:i32)->(),reovim_fold_open(pos,count));
safe_entry!("openFoldRecurse",entry_openFoldRecurse,(pos:Position)->(),reovim_fold_open_recursive(pos));
safe_entry!("foldOpenCursor",entry_foldOpenCursor,()->(),reovim_fold_open_cursor());
safe_entry!("newFoldLevel",entry_newFoldLevel,()->(),reovim_fold_new_level());
safe_entry!("foldCheckClose",entry_foldCheckClose,()->(),reovim_fold_check_close());
safe_entry!("foldManualAllowed",entry_foldManualAllowed,(create:bool)->i32,reovim_fold_manual_allowed(create));
safe_entry!("foldCreate",entry_foldCreate,(w:Window,start:Position,end:Position)->(),reovim_fold_create(w,start,end));
safe_entry!("deleteFold",entry_deleteFold,(w:Window,start:i32,end:i32,recursive:i32,had_visual:bool)->(),
    reovim_fold_delete(w,start,end,recursive,had_visual));
entry!("clearFolding",entry_clearFolding,(w:Window)->(),reovim_fold_clear(w));
safe_entry!("foldUpdate",entry_foldUpdate,(w:Window,top:i32,bottom:i32)->(),reovim_fold_update(w,top,bottom));
safe_entry!("foldUpdateAfterInsert",entry_foldUpdateAfterInsert,()->(),reovim_fold_update_after_insert());
entry!("foldUpdateAll",entry_foldUpdateAll,(w:Window)->(),reovim_fold_update_all(w));
safe_entry!("foldMoveTo",entry_foldMoveTo,(updown:bool,dir:i32,count:i32)->i32,reovim_fold_move_to(updown,dir,count));
safe_entry!("foldInitWin",entry_foldInitWin,(w:Window)->(),reovim_fold_init(w));
safe_entry!("find_wl_entry",entry_find_wl_entry,(w:Window,line:i32)->i32,reovim_fold_cache_entry(w,line));
safe_entry!("foldAdjustVisual",entry_foldAdjustVisual,()->(),finish::reovim_fold_visual());
safe_entry!("foldAdjustCursor",entry_foldAdjustCursor,(w:Window)->(),reovim_fold_adjust_cursor(w));
safe_entry!("cloneFoldGrowArray",entry_cloneFoldGrowArray,(from:*mut GArray,to:*mut GArray)->(),reovim_fold_clone(from,to));
safe_entry!("deleteFoldRecurse",entry_deleteFoldRecurse,(buffer:*mut c_void,array:*mut GArray)->(),reovim_fold_delete_tree(buffer,array));
entry!("foldMarkAdjust",entry_foldMarkAdjust,(w:Window,line1:i32,line2:i32,amount:i32,after:i32)->(),
    reovim_fold_adjust(w,line1,line2,amount,after));
entry!("getDeepestNesting",entry_getDeepestNesting,(w:Window)->i32,reovim_fold_deepest_window(w));
safe_entry!("get_foldtext",entry_get_foldtext,(w:Window,line:i32,last:i32,info:FoldInfo,buf:*mut u8,vt:*mut NativeVec<VirtChunk>)->*mut u8,
    text::get_text(w,line,last,info,buf,vt));
safe_entry!("foldMoveRange",entry_foldMoveRange,(w:Window,array:*mut GArray,line1:i32,line2:i32,dest:i32)->(),
    reovim_fold_move_range(w,array,line1,line2,dest));
safe_entry!("put_folds",entry_put_folds,(file:*mut c_void,w:Window)->i32,finish::reovim_fold_put(file,w));
safe_entry!("f_foldclosed",entry_f_foldclosed,(args:*mut c_void,result:*mut c_void,_data:*mut c_void)->(),
    finish::reovim_fold_script_closed(args,result,false));
safe_entry!("f_foldclosedend",entry_f_foldclosedend,(args:*mut c_void,result:*mut c_void,_data:*mut c_void)->(),
    finish::reovim_fold_script_closed(args,result,true));
safe_entry!("f_foldlevel",entry_f_foldlevel,(args:*mut c_void,result:*mut c_void,_data:*mut c_void)->(),
    finish::reovim_fold_script_level(args,result));
safe_entry!("f_foldtext",entry_f_foldtext,(_args:*mut Value,result:*mut Value,_data:*mut c_void)->(),
    text::builtin(result));
safe_entry!("f_foldtextresult",entry_f_foldtextresult,(args:*mut Value,result:*mut Value,_data:*mut c_void)->(),
    text::builtin_result(args,result));

#[cfg(test)]
mod runtime_state_tests {
    use super::*;

    #[test]
    fn fold_runtime_state_tracks_invalid_range_prev_level_and_entered_guard() {
        set_fold_changed(true);
        assert!(fold_changed());
        set_fold_changed(false);
        assert!(!fold_changed());

        set_invalid_range(10, 25);
        assert_eq!(invalid_range(), (10, 25));
        clear_invalid_range();
        assert_eq!(invalid_top(), 0);

        set_prev_level(12, 3);
        assert_eq!(prev_level(), (12, 3));
        clear_prev_level();
        assert_eq!(prev_level().0, 0);

        {
            let _guard = FoldTextEnteredGuard::try_enter().expect("first enter succeeds");
            assert!(text_state().entered);
            assert!(FoldTextEnteredGuard::try_enter().is_none());
        }
        assert!(!text_state().entered);
        assert!(FoldTextEnteredGuard::try_enter().is_some());
    }
}
