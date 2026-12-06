//! Retired `state.c` (REOVIM_RUST_CORE): its C entry points, the `was_safe` flag and the
//! `reovim_state_host` table now live here. Every scalar is the value of the original C
//! initializer and every pointer names the same object or function (checked by
//! `tests/core_retired_state_cmdhist_debugger_verify.py`).
#![allow(non_upper_case_globals)]
use crate::input::state::{
    VimState, reovim_get_mode, reovim_get_real_state, reovim_get_was_safe_state,
    reovim_may_trigger_modechanged, reovim_may_trigger_safestate, reovim_state_enter,
    reovim_state_handle_k_event, reovim_state_no_longer_safe, reovim_virtual_active,
};
use core::ffi::c_void;
use reovim_base::SyncCell;

use crate::startup::globals_retired::{
    State, VIsual_active, VIsual_mode, VIsual_select, curbuf, debug_mode, exmode_active, finish_op,
    global_busy, got_int, last_mode, main_loop, motion_force, must_redraw, need_wait_return,
    restart_VIsual_select, restart_edit, typebuf, virtual_op,
};

// offsetof(Loop, events)
const LOOP_EVENTS: usize = 1072;
// offsetof(typebuf_T, tb_len) / offsetof(typebuf_T, tb_change_cnt)
const TYPEBUF_LEN: usize = 24;
const TYPEBUF_CHANGE: usize = 40;

/// `static bool was_safe` of the retired `state.c`.
static was_safe: SyncCell<bool> = SyncCell::new(false);

/// `reovim_state_log_safe_transition`: `DLOG(...)` compiles to nothing without
/// NVIM_LOG_DEBUG (only Debug builds of `nvim_bin` define it).
pub unsafe extern "C" fn reovim_state_native_log_safe_transition(_safe: bool) {}
/// `reovim_state_log_safe_reset`: `DLOG(...)`, empty without NVIM_LOG_DEBUG.
pub unsafe extern "C" fn reovim_state_native_log_safe_reset(_reason: *const u8) {}

/// `reovim_state_host` of the retired `state.c`.
#[allow(unused_unsafe, dead_code)]
pub(crate) mod state_hf {
    use super::*;
    #[inline(always)]
    pub(crate) fn events() -> *const *mut c_void {
        main_loop
            .get()
            .cast_const()
            .wrapping_byte_add(LOOP_EVENTS)
            .cast()
    }
    #[inline(always)]
    pub(crate) fn typeahead_length() -> *const i32 {
        typebuf
            .get()
            .cast_const()
            .wrapping_byte_add(TYPEBUF_LEN)
            .cast()
    }
    #[inline(always)]
    pub(crate) fn typeahead_change() -> *const i32 {
        typebuf
            .get()
            .cast_const()
            .wrapping_byte_add(TYPEBUF_CHANGE)
            .cast()
    }
    #[inline(always)]
    pub(crate) fn redraw() -> *const i32 {
        must_redraw.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn wait_return() -> *const bool {
        need_wait_return.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn mode() -> *const i32 {
        State.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn interrupted() -> *const bool {
        got_int.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn virtual_operation() -> *const i32 {
        virtual_op.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn visual_active() -> *const bool {
        VIsual_active.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn visual_select() -> *const bool {
        VIsual_select.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn visual_mode() -> *const i32 {
        VIsual_mode.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn finish_operation() -> *const bool {
        finish_op.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn restart_visual_select() -> *const i32 {
        restart_VIsual_select.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn ex_mode() -> *const bool {
        exmode_active.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn motion_force() -> *const i32 {
        super::motion_force.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn restart_edit() -> *const i32 {
        super::restart_edit.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn buffer() -> *const *mut c_void {
        curbuf.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn previous_mode() -> *mut u8 {
        last_mode.get().cast()
    }
    #[inline(always)]
    pub(crate) fn global_busy() -> *const i32 {
        super::global_busy.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn debug_mode() -> *const bool {
        super::debug_mode.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn was_safe() -> *mut bool {
        super::was_safe.get()
    }
}

macro_rules! entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
 /// # Safety
 /// Retains the C entry point of the retired `state.c`; same contract as the C function.
 #[unsafe(export_name = $c)] pub unsafe extern "C" fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
}}
entry!("state_enter",entry_state_enter,(s:*mut VimState)->(),reovim_state_enter(s));
entry!("state_handle_k_event",entry_state_handle_k_event,()->(),reovim_state_handle_k_event());
entry!("virtual_active",entry_virtual_active,(wp:*mut c_void)->bool,reovim_virtual_active(wp));
entry!("get_real_state",entry_get_real_state,()->i32,reovim_get_real_state());
entry!("get_mode",entry_get_mode,(buf:*mut u8)->(),reovim_get_mode(buf));
entry!("may_trigger_modechanged",entry_may_trigger_modechanged,()->(),reovim_may_trigger_modechanged());
entry!("may_trigger_safestate",entry_may_trigger_safestate,(safe:bool)->(),
    reovim_may_trigger_safestate(safe));
entry!("state_no_longer_safe",entry_state_no_longer_safe,(reason:*const u8)->(),
    reovim_state_no_longer_safe(reason));
entry!("get_was_safe_state",entry_get_was_safe_state,()->bool,reovim_get_was_safe_state());
