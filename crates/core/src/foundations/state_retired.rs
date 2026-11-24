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

unsafe extern "C" {
    static reovim_input_buffer_host: u8;
    static reovim_value_host: u8;
    static reovim_evaluator_host: u8;
    static motion_force: i32;
    static restart_edit: i32;
    static mut last_mode: [u8; 4];
    static global_busy: i32;
    static debug_mode: bool;
}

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
pub static reovim_state_host: StateHost = StateHost {
    buffers: (&raw const reovim_input_buffer_host).cast(),
    values: (&raw const reovim_value_host).cast(),
    evaluator: (&raw const reovim_evaluator_host).cast(),
    events: ((&raw const crate::startup::globals_retired::main_loop).cast::<u8>())
        .wrapping_byte_add(LOOP_EVENTS)
        .cast(),
    typeahead_length: ((&raw const crate::startup::globals_retired::typebuf).cast::<u8>())
        .wrapping_byte_add(TYPEBUF_LEN)
        .cast(),
    typeahead_change: ((&raw const crate::startup::globals_retired::typebuf).cast::<u8>())
        .wrapping_byte_add(TYPEBUF_CHANGE)
        .cast(),
    redraw: (&raw const crate::startup::globals_retired::must_redraw).cast::<i32>(),
    wait_return: (&raw const crate::startup::globals_retired::need_wait_return).cast::<bool>(),
    mode: (&raw const crate::startup::globals_retired::State).cast::<i32>(),
    interrupted: (&raw const crate::startup::globals_retired::got_int).cast::<bool>(),
    virtual_operation: (&raw const crate::startup::globals_retired::virtual_op).cast::<i32>(),
    visual_active: (&raw const crate::startup::globals_retired::VIsual_active).cast::<bool>(),
    visual_select: (&raw const crate::startup::globals_retired::VIsual_select).cast::<bool>(),
    visual_mode: (&raw const crate::startup::globals_retired::VIsual_mode).cast::<i32>(),
    finish_operation: (&raw const crate::startup::globals_retired::finish_op).cast::<bool>(),
    restart_visual_select: (&raw const crate::startup::globals_retired::restart_VIsual_select)
        .cast::<i32>(),
    ex_mode: (&raw const crate::startup::globals_retired::exmode_active).cast::<bool>(),
    motion_force: &raw const motion_force,
    restart_edit: &raw const restart_edit,
    buffer: (&raw const crate::startup::globals_retired::curbuf).cast::<*mut c_void>(),
    // offsetof(buf_T, terminal)
    terminal_offset: 12480,
    previous_mode: (&raw mut last_mode).cast(),
    global_busy: &raw const global_busy,
    debug_mode: &raw const debug_mode,
    was_safe: &raw mut was_safe,
    // K_EVENT, EVENT_MODECHANGED, EVENT_SAFESTATE
    event_key: -26365,
    mode_changed_event: 84,
    safe_state_event: 95,
    // kOptVeFlagAll, kOptVeFlagBlock, kOptVeFlagInsert
    virtual_all: 4,
    virtual_block: 5,
    virtual_insert: 6,
    log_safe_transition: reovim_state_native_log_safe_transition,
    log_safe_reset: reovim_state_native_log_safe_reset,
    // NVIM_LOG_DEBUG is not defined: `.log_key_name = NULL`.
    log_key_name: None,
};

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
