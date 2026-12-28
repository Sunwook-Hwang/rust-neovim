//! Retired `state.c` (REOVIM_RUST_CORE): its C entry points and the `was_safe` flag now live
//! here. Every scalar is the value of the original C
//! initializer and every pointer names the same object or function (checked by
//! `tests/core_retired_state_cmdhist_debugger_verify.py`).
#![allow(non_upper_case_globals)]
use crate::input::state::{
    InputMode, reovim_get_mode, reovim_get_real_state, reovim_get_was_safe_state,
    reovim_may_trigger_modechanged, reovim_may_trigger_safestate, reovim_state_enter,
    reovim_state_handle_k_event, reovim_state_no_longer_safe, reovim_virtual_active,
};
use core::ffi::c_void;

/// `reovim_state_log_safe_transition`: `DLOG(...)` compiles to nothing without
/// NVIM_LOG_DEBUG (only Debug builds of `nvim_bin` define it).
pub extern "C" fn reovim_state_native_log_safe_transition(_safe: bool) {}
/// `reovim_state_log_safe_reset`: `DLOG(...)`, empty without NVIM_LOG_DEBUG.
pub extern "C" fn reovim_state_native_log_safe_reset(_reason: *const u8) {}

/// The mode of a C caller: `VimState` of `state_defs.h`.
#[repr(C)]
pub struct VimState {
    check: Option<extern "C" fn(&mut VimState) -> i32>,
    execute: extern "C" fn(&mut VimState, i32) -> i32,
}

impl InputMode for VimState {
    fn check(&mut self) -> i32 {
        self.check.map_or(1, |check| check(self))
    }

    fn execute(&mut self, key: i32) -> i32 {
        (self.execute)(self, key)
    }
}

macro_rules! entry {
    ($c:literal, $name:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, safe $body:expr) => {
        entry!(@emit [] $c, $name, ($($arg: $ty),*) -> $ret, $body);
    };
    (@emit [$($uns:tt)*] $c:literal, $name:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:expr) => {
        /// # Safety
        /// Retains the C entry point of the retired `state.c`; same contract as the C function.
        #[unsafe(export_name = $c)]
        pub $($uns)* extern "C" fn $name($($arg: $ty),*) -> $ret {
            $body
        }
    };
}
entry!("state_enter", entry_state_enter, (s: &mut VimState) -> (), safe reovim_state_enter(s));
entry!("state_handle_k_event", entry_state_handle_k_event, () -> (), safe reovim_state_handle_k_event());
entry!("virtual_active", entry_virtual_active, (wp: *mut c_void) -> bool, safe reovim_state::typed_refs::LiveWindow::find(wp).is_some_and(reovim_virtual_active));
entry!("get_real_state", entry_get_real_state, () -> i32, safe reovim_get_real_state());
entry!("get_mode", entry_get_mode, (buf: &mut [u8; 4]) -> (), safe reovim_get_mode(buf));
entry!("may_trigger_modechanged", entry_may_trigger_modechanged, () -> (), safe reovim_may_trigger_modechanged());
entry!("may_trigger_safestate", entry_may_trigger_safestate, (safe: bool) -> (), safe reovim_may_trigger_safestate(safe));
entry!("state_no_longer_safe", entry_state_no_longer_safe, (reason: Option<reovim_base::cstr_arg::CStrArg<'_>>) -> (), safe reovim_state_no_longer_safe(reason.map(|text| text.text())));
entry!("get_was_safe_state", entry_get_was_safe_state, () -> bool, safe reovim_get_was_safe_state());
