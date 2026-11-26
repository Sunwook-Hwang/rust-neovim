//! Rust `vim.wait` runtime (E-10) and Steel `BuiltInModule "rvim/wait"`.
//!
//! Mirrors Neovim's `vim.wait(time, callback, interval, fast_only)` main-loop
//! polling and return-code contract (`Ok(true)` on truthy predicate, `Err(-1)`
//! on timeout, `Err(-2)` on interrupt, `Err(-3)` on error/fast-callback).
//! Compiles with and without the `steel` feature.

#![allow(dead_code)]

use core::ffi::c_void;
use core::ptr;

use crate::event::multiqueue::{
    entry_multiqueue_empty as multiqueue_empty,
    entry_multiqueue_process_events as multiqueue_process_events,
};
use crate::event::watchers::entry_time_watcher_stop as time_watcher_stop;
use crate::input::buffer::retired::vgetc;
use crate::lua::converter::executor::retired::{
    LOOP_EVENTS, LOOP_FAST_EVENTS, TIME_WATCHER_EVENTS, TIME_WATCHER_SIZE, main_loop_at,
    reovim_lua_poll_events, reovim_lua_timer_close_service, reovim_lua_timer_init,
    reovim_lua_timer_start,
};
use crate::os_time::entry_os_hrtime as os_hrtime;
use crate::ui::retired::ui_flush;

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

// ---------------------------------------------------------------------------
// Steel BuiltInModule `"rvim/wait"`
// ---------------------------------------------------------------------------

#[cfg(feature = "steel")]
mod steel_bindings {
    use steel::rerrs::ErrorKind;
    use steel::rvals::SteelVector;
    use steel::steel_vm::VmCore;
    use steel::steel_vm::builtin::{
        Arity, BuiltInFunctionType, BuiltInModule, NativeFunctionDefinition,
    };
    use steel::{SteelErr, SteelVal};

    use super::{WAIT_ERROR, WAIT_INTERRUPTED, WAIT_TIMEOUT, wait_ex};

    fn is_callable(v: &SteelVal) -> bool {
        matches!(
            v,
            SteelVal::Closure(_)
                | SteelVal::FuncV(_)
                | SteelVal::MutFunc(_)
                | SteelVal::BuiltIn(_)
                | SteelVal::BoxedFunction(_)
        )
    }

    fn is_truthy(v: &SteelVal) -> bool {
        !matches!(v, SteelVal::BoolV(false) | SteelVal::Void)
    }

    /// `(wait-until timeout-ms [predicate [interval-ms [fast-only]]])`
    ///
    /// Returns `#(#t)` when `predicate` returns truthy, `#(#f -1)` on timeout,
    /// `#(#f -2)` on interrupt, or raises an error on invalid args / fast callback / predicate error.
    fn steel_wait_until(
        ctx: &mut VmCore<'_>,
        args: &[SteelVal],
    ) -> Option<Result<SteelVal, SteelErr>> {
        let _vm_guard = crate::steel::push_vm_core(ctx);
        Some(steel_wait_until_inner(args))
    }

    fn steel_wait_until_inner(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
        if args.is_empty() || args.len() > 4 {
            return Err(SteelErr::new(
                ErrorKind::ArityMismatch,
                "wait-until: expected 1 to 4 arguments (timeout-ms [predicate [interval-ms [fast-only]]])".into(),
            ));
        }
        let timeout_ms: u64 = match args[0] {
            SteelVal::IntV(n) if n >= 0 => n as u64,
            SteelVal::NumV(f) if f >= 0.0 => {
                if f.is_nan() || f > i64::MAX as f64 {
                    i64::MAX as u64
                } else {
                    f as u64
                }
            }
            _ => {
                return Err(SteelErr::new(
                    ErrorKind::TypeMismatch,
                    "wait-until: timeout must be >= 0".into(),
                ));
            }
        };

        let pred_ref: Option<i32> = match args.get(1) {
            None | Some(SteelVal::Void) | Some(SteelVal::BoolV(false)) => None,
            Some(v) if is_callable(v) => Some(crate::steel::register_ref(v.clone())?),
            Some(_) => {
                return Err(SteelErr::new(
                    ErrorKind::TypeMismatch,
                    "wait-until: predicate must be callable or #f".into(),
                ));
            }
        };

        let interval_ms: u64 = match args.get(2) {
            None | Some(SteelVal::Void) => 200,
            Some(SteelVal::IntV(n)) if *n >= 0 => *n as u64,
            Some(_) => {
                if let Some(id) = pred_ref {
                    crate::steel::free_ref(id);
                }
                return Err(SteelErr::new(
                    ErrorKind::TypeMismatch,
                    "wait-until: interval must be >= 0".into(),
                ));
            }
        };

        let fast_only = matches!(args.get(3), Some(SteelVal::BoolV(true)));
        let mut last_err: Option<String> = None;

        let mut pred = || -> Result<bool, String> {
            let Some(id) = pred_ref else {
                return Ok(false);
            };
            match crate::steel::call_ref(id, &[]) {
                Ok(val) => Ok(is_truthy(&val)),
                Err(e) => {
                    let msg = crate::steel::error_text(&e);
                    last_err = Some(msg.clone());
                    Err(msg)
                }
            }
        };

        let res = wait_ex(timeout_ms, interval_ms, fast_only, &mut pred);
        if let Some(id) = pred_ref {
            crate::steel::free_ref(id);
        }

        match res {
            Ok(true) => Ok(SteelVal::VectorV(SteelVector::from_iter([
                SteelVal::BoolV(true),
            ]))),
            Ok(false) | Err(WAIT_TIMEOUT) => Ok(SteelVal::VectorV(SteelVector::from_iter([
                SteelVal::BoolV(false),
                SteelVal::IntV(WAIT_TIMEOUT as isize),
            ]))),
            Err(WAIT_INTERRUPTED) => Ok(SteelVal::VectorV(SteelVector::from_iter([
                SteelVal::BoolV(false),
                SteelVal::IntV(WAIT_INTERRUPTED as isize),
            ]))),
            Err(WAIT_ERROR) => Err(SteelErr::new(
                ErrorKind::Generic,
                last_err.unwrap_or_else(|| {
                    "vim.wait: disabled in fast event or predicate failed".into()
                }),
            )),
            Err(code) => Ok(SteelVal::VectorV(SteelVector::from_iter([
                SteelVal::BoolV(false),
                SteelVal::IntV(code as isize),
            ]))),
        }
    }

    pub(crate) fn build_wait_module() -> BuiltInModule {
        let mut module = BuiltInModule::new("rvim/wait");
        module.register_native_fn_definition(NativeFunctionDefinition {
            name: "wait-until",
            aliases: &["wait"],
            func: BuiltInFunctionType::Context(steel_wait_until),
            arity: Arity::Range(1, 4),
            doc: None,
            is_const: false,
            signature: None,
        });
        module
    }
}

#[cfg(feature = "steel")]
pub(crate) use steel_bindings::build_wait_module;

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    // Serialize tests that touch the process-global `in_fast_callback` counter.
    static FAST_CALLBACK_LOCK: Mutex<()> = Mutex::new(());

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
