//! Retired `state.c` (REOVIM_RUST_CORE): its C entry points, the `was_safe` flag and the
//! `reovim_state_host` table now live here. Every scalar is the value of the original C
//! initializer and every pointer names the same object or function (checked by
//! `tests/core_retired_state_cmdhist_debugger_verify.py`).
#![allow(non_upper_case_globals)]
use crate::input::state::{
    StateHost, VimState, reovim_get_mode, reovim_get_real_state, reovim_get_was_safe_state,
    reovim_may_trigger_modechanged, reovim_may_trigger_safestate, reovim_state_enter,
    reovim_state_handle_k_event, reovim_state_no_longer_safe, reovim_virtual_active,
};
use core::ffi::c_void;

use crate::input::buffer::retired::reovim_input_buffer_host;
use crate::startup::globals_retired::{
    State, VIsual_active, VIsual_mode, VIsual_select, curbuf, debug_mode, exmode_active, finish_op,
    global_busy, got_int, last_mode, main_loop, motion_force, must_redraw, need_wait_return,
    restart_VIsual_select, restart_edit, typebuf, virtual_op,
};
use crate::value::expression::evaluator::vars::retired::reovim_evaluator_host;
use crate::value::typval_retired::reovim_value_host;

// offsetof(Loop, events)
const LOOP_EVENTS: usize = 1072;
// offsetof(typebuf_T, tb_len) / offsetof(typebuf_T, tb_change_cnt)
const TYPEBUF_LEN: usize = 24;
const TYPEBUF_CHANGE: usize = 40;

/// `static bool was_safe` of the retired `state.c`.
static mut was_safe: bool = false;

/// `reovim_state_log_safe_transition`: `DLOG(...)` compiles to nothing without
/// NVIM_LOG_DEBUG (only Debug builds of `nvim_bin` define it).
pub unsafe extern "C" fn reovim_state_native_log_safe_transition(_safe: bool) {}
/// `reovim_state_log_safe_reset`: `DLOG(...)`, empty without NVIM_LOG_DEBUG.
pub unsafe extern "C" fn reovim_state_native_log_safe_reset(_reason: *const u8) {}

// SAFETY: the table is immutable; its pointers name process-lifetime Native objects.
unsafe impl Sync for StateHost {}

/// `reovim_state_host` of the retired `state.c`.
#[unsafe(no_mangle)]
pub static reovim_state_host: StateHost = StateHost(0);

#[allow(unused_unsafe, dead_code)]
pub(crate) mod state_hf {
    use super::*;
    use crate::value::ValueHost;
    use crate::value::expression::evaluator::EvaluatorHost;
    #[inline(always)]
    pub(crate) fn buffers() -> *const crate::input::buffer::BufferHost {
        (&raw const reovim_input_buffer_host).cast()
    }
    #[inline(always)]
    pub(crate) fn values() -> *const ValueHost {
        (&raw const reovim_value_host).cast()
    }
    #[inline(always)]
    pub(crate) fn evaluator() -> *const EvaluatorHost {
        (&raw const reovim_evaluator_host).cast()
    }
    #[inline(always)]
    pub(crate) fn events() -> *const *mut c_void {
        (&raw const main_loop).wrapping_byte_add(LOOP_EVENTS).cast()
    }
    #[inline(always)]
    pub(crate) fn typeahead_length() -> *const i32 {
        (&raw const typebuf).wrapping_byte_add(TYPEBUF_LEN).cast()
    }
    #[inline(always)]
    pub(crate) fn typeahead_change() -> *const i32 {
        (&raw const typebuf)
            .wrapping_byte_add(TYPEBUF_CHANGE)
            .cast()
    }
    #[inline(always)]
    pub(crate) fn redraw() -> *const i32 {
        (&raw const must_redraw).cast()
    }
    #[inline(always)]
    pub(crate) fn wait_return() -> *const bool {
        (&raw const need_wait_return).cast()
    }
    #[inline(always)]
    pub(crate) fn mode() -> *const i32 {
        (&raw const State).cast()
    }
    #[inline(always)]
    pub(crate) fn interrupted() -> *const bool {
        (&raw const got_int).cast()
    }
    #[inline(always)]
    pub(crate) fn virtual_operation() -> *const i32 {
        (&raw const virtual_op).cast()
    }
    #[inline(always)]
    pub(crate) fn visual_active() -> *const bool {
        (&raw const VIsual_active).cast()
    }
    #[inline(always)]
    pub(crate) fn visual_select() -> *const bool {
        (&raw const VIsual_select).cast()
    }
    #[inline(always)]
    pub(crate) fn visual_mode() -> *const i32 {
        (&raw const VIsual_mode).cast()
    }
    #[inline(always)]
    pub(crate) fn finish_operation() -> *const bool {
        (&raw const finish_op).cast()
    }
    #[inline(always)]
    pub(crate) fn restart_visual_select() -> *const i32 {
        (&raw const restart_VIsual_select).cast()
    }
    #[inline(always)]
    pub(crate) fn ex_mode() -> *const bool {
        (&raw const exmode_active).cast()
    }
    #[inline(always)]
    pub(crate) fn motion_force() -> *const i32 {
        (&raw const super::motion_force).cast()
    }
    #[inline(always)]
    pub(crate) fn restart_edit() -> *const i32 {
        (&raw const super::restart_edit).cast()
    }
    #[inline(always)]
    pub(crate) fn buffer() -> *const *mut c_void {
        (&raw const curbuf).cast()
    }
    #[inline(always)]
    pub(crate) fn previous_mode() -> *mut u8 {
        (&raw mut last_mode).cast()
    }
    #[inline(always)]
    pub(crate) fn global_busy() -> *const i32 {
        (&raw const super::global_busy).cast()
    }
    #[inline(always)]
    pub(crate) fn debug_mode() -> *const bool {
        (&raw const super::debug_mode).cast()
    }
    #[inline(always)]
    pub(crate) fn was_safe() -> *mut bool {
        &raw mut super::was_safe
    }
}

const HOST: *const StateHost = &raw const reovim_state_host;

macro_rules! entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
 /// # Safety
 /// Retains the C entry point of the retired `state.c`; same contract as the C function.
 #[unsafe(export_name = $c)] pub unsafe extern "C" fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
}}
entry!("state_enter",entry_state_enter,(s:*mut VimState)->(),reovim_state_enter(s,HOST));
entry!("state_handle_k_event",entry_state_handle_k_event,()->(),reovim_state_handle_k_event(HOST));
entry!("virtual_active",entry_virtual_active,(wp:*mut c_void)->bool,reovim_virtual_active(wp,HOST));
entry!("get_real_state",entry_get_real_state,()->i32,reovim_get_real_state(HOST));
entry!("get_mode",entry_get_mode,(buf:*mut u8)->(),reovim_get_mode(buf,HOST));
entry!("may_trigger_modechanged",entry_may_trigger_modechanged,()->(),reovim_may_trigger_modechanged(HOST));
entry!("may_trigger_safestate",entry_may_trigger_safestate,(safe:bool)->(),
    reovim_may_trigger_safestate(safe,HOST));
entry!("state_no_longer_safe",entry_state_no_longer_safe,(reason:*const u8)->(),
    reovim_state_no_longer_safe(reason,HOST));
entry!("get_was_safe_state",entry_get_was_safe_state,()->bool,reovim_get_was_safe_state(HOST));
