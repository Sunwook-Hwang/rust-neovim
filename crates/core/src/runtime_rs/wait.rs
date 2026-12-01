//! Rust `vim.wait` runtime (E-10) and Steel `BuiltInModule "rvim/wait"`.
//!
//! Mirrors Neovim's `vim.wait(time, callback, interval, fast_only)` main-loop
//! polling and return-code contract (`Ok(true)` on truthy predicate, `Err(-1)`
//! on timeout, `Err(-2)` on interrupt, `Err(-3)` on error/fast-callback).
//! Compiles with and without the `steel` feature.

#![allow(dead_code)]

use core::ffi::c_void;
use core::ptr;

use crate::event::loop_state::entry_loop_poll_events as loop_poll_events;
use crate::event::multiqueue::{
    entry_multiqueue_empty as multiqueue_empty,
    entry_multiqueue_process_events as multiqueue_process_events,
};
use crate::event::watchers::{
    TimeCallback, entry_time_watcher_close as time_watcher_close,
    entry_time_watcher_init as time_watcher_init, entry_time_watcher_start as time_watcher_start,
    entry_time_watcher_stop as time_watcher_stop,
};
use crate::input::buffer::retired::vgetc;
use crate::os_time::entry_os_hrtime as os_hrtime;
use crate::startup::globals_retired as globals;
use crate::ui::retired::ui_flush;

const LOOP_EVENTS: usize = 1072;
const LOOP_FAST_EVENTS: usize = 1088;
const TIME_WATCHER_SIZE: usize = 192;
const TIME_WATCHER_EVENTS: usize = 176;

fn main_loop_at(offset: usize) -> *mut c_void {
    (&raw mut globals::main_loop)
        .cast::<u8>()
        .wrapping_add(offset)
        .cast()
}

unsafe extern "C" fn wait_timer_noop(_watcher: *mut c_void, _data: *mut c_void) {}

unsafe fn reovim_lua_timer_init(timer: *mut c_void) {
    // SAFETY: `main_loop` is initialized for the lifetime of the editor process.
    unsafe { time_watcher_init(main_loop_at(0), timer, ptr::null_mut()) }
}

unsafe fn reovim_lua_timer_start(timer: *mut c_void, interval: u64) {
    // SAFETY: `timer` was initialized by `reovim_lua_timer_init` and `wait_timer_noop` matches `TimeCallback`.
    unsafe { time_watcher_start(timer, wait_timer_noop as TimeCallback, interval, 0) }
}

unsafe fn reovim_lua_timer_close_service(timer: *mut c_void) {
    // SAFETY: `timer` was initialized by `reovim_lua_timer_init`.
    unsafe { time_watcher_close(timer, Some(wait_timer_noop as TimeCallback)) }
}

unsafe fn reovim_lua_poll_events(timeout: i64) -> bool {
    // SAFETY: `main_loop` is initialized for the lifetime of the editor process.
    unsafe { loop_poll_events(main_loop_at(0), timeout) }
}

/// Return code when `vim.wait` times out before the predicate becomes true.
pub(crate) const WAIT_TIMEOUT: i32 = -1;
/// Return code when `vim.wait` is interrupted by `got_int` (`<C-c>`).
pub(crate) const WAIT_INTERRUPTED: i32 = -2;
/// Return code when `vim.wait` fails (called in a fast callback, or predicate errored/panicked).
pub(crate) const WAIT_ERROR: i32 = -3;

/// Rust `vim.wait(timeout_ms, interval_ms, predicate)` polling the normal editor event queue.
///
/// Returns:
/// - `Ok(true)` when `predicate()` returns `true`
/// - `Err(-1)` on timeout
/// - `Err(-2)` on user interrupt (`got_int`)
/// - `Err(-3)` on error (invoked inside a fast callback, or predicate panicked)
pub(crate) fn wait(
    timeout_ms: u64,
    interval_ms: u64,
    predicate: &mut dyn FnMut() -> bool,
) -> Result<bool, i32> {
    let mut wrapped = || Ok(predicate());
    wait_ex(timeout_ms, interval_ms, false, &mut wrapped)
}

/// Full `vim.wait(timeout_ms, interval_ms, fast_only, predicate)` variant supporting
/// `fast_only` and fallible predicates.
pub(crate) fn wait_ex(
    timeout_ms: u64,
    interval_ms: u64,
    fast_only: bool,
    predicate: &mut dyn FnMut() -> Result<bool, String>,
) -> Result<bool, i32> {
    if !crate::script::is_deferred_safe() {
        return Err(WAIT_ERROR);
    }

    // Fast-path check before touching the event loop/timer: if already interrupted
    // or predicate is immediately satisfied/errors, return without spawning a timer.
    // SAFETY: `got_int` is a main-thread editor global flag.
    if unsafe { *(&raw mut crate::startup::globals_retired::got_int).cast::<bool>() } {
        // SAFETY: Clears `got_int` and consumes the interrupt key, matching `reovim_lua_wait`.
        unsafe {
            *(&raw mut crate::startup::globals_retired::got_int).cast::<bool>() = false;
            vgetc();
        }
        return Err(WAIT_INTERRUPTED);
    }
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(&mut *predicate)) {
        Ok(Ok(true)) => return Ok(true),
        Ok(Ok(false)) => {}
        Ok(Err(_)) | Err(_) => return Err(WAIT_ERROR),
    }

    let timeout = i64::try_from(timeout_ms).unwrap_or(i64::MAX);
    // SAFETY: Main loop globals and allocator are initialized on the editor main thread;
    // `timer` is allocated with `TIME_WATCHER_SIZE`, initialized, started, stopped, and
    // closed via the same service lifecycle as `reovim_lua_wait`.
    unsafe {
        let events = if fast_only {
            *main_loop_at(LOOP_FAST_EVENTS).cast::<*mut c_void>()
        } else {
            *main_loop_at(LOOP_EVENTS).cast::<*mut c_void>()
        };
        let allocator = crate::allocation::host();
        let timer = (*allocator).malloc(TIME_WATCHER_SIZE);
        reovim_lua_timer_init(timer);
        *timer.byte_add(TIME_WATCHER_EVENTS).cast::<*mut c_void>() = ptr::null_mut();
        reovim_lua_timer_start(timer, interval_ms);

        ui_flush();
        let mut remaining = timeout;
        let mut before = if remaining > 0 { os_hrtime() } else { 0 };
        let mut outcome: Result<bool, i32> = Err(WAIT_TIMEOUT);

        loop {
            if !events.is_null() && !multiqueue_empty(events.cast()) {
                multiqueue_process_events(events.cast());
            } else {
                reovim_lua_poll_events(remaining);
            }

            if *(&raw mut crate::startup::globals_retired::got_int).cast::<bool>() {
                outcome = Err(WAIT_INTERRUPTED);
                break;
            }

            match std::panic::catch_unwind(std::panic::AssertUnwindSafe(&mut *predicate)) {
                Ok(Ok(true)) => {
                    outcome = Ok(true);
                    break;
                }
                Ok(Ok(false)) => {}
                Ok(Err(_)) | Err(_) => {
                    outcome = Err(WAIT_ERROR);
                    break;
                }
            }

            if remaining == 0 {
                break;
            }
            if remaining > 0 {
                let now = os_hrtime();
                remaining = remaining.wrapping_sub((now.wrapping_sub(before) / 1_000_000) as i64);
                before = now;
                if remaining <= 0 {
                    break;
                }
            }
        }

        time_watcher_stop(timer);
        reovim_lua_timer_close_service(timer);

        if outcome == Err(WAIT_INTERRUPTED) {
            *(&raw mut crate::startup::globals_retired::got_int).cast::<bool>() = false;
            vgetc();
        }
        outcome
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::script::FAST_CALLBACK_LOCK;

    #[test]
    fn wait_returns_true_immediately_when_predicate_holds() {
        let _lock = FAST_CALLBACK_LOCK.lock().unwrap();
        let mut calls = 0;
        let res = wait(100, 10, &mut || {
            calls += 1;
            true
        });
        assert_eq!(res, Ok(true));
        assert_eq!(calls, 1);
    }

    #[test]
    fn wait_returns_err_minus_3_in_fast_callback() {
        let _lock = FAST_CALLBACK_LOCK.lock().unwrap();
        let _fast = crate::script::FastCallbackGuard::enter();
        let res = wait(100, 10, &mut || true);
        assert_eq!(res, Err(WAIT_ERROR));
    }

    #[test]
    fn wait_ex_returns_err_minus_3_on_predicate_error_or_panic() {
        let _lock = FAST_CALLBACK_LOCK.lock().unwrap();
        let err_res = wait_ex(100, 10, false, &mut || Err("boom".to_owned()));
        assert_eq!(err_res, Err(WAIT_ERROR));

        let panic_res = wait_ex(100, 10, false, &mut || -> Result<bool, String> {
            panic!("predicate panic");
        });
        assert_eq!(panic_res, Err(WAIT_ERROR));
    }
}
