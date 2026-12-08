//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_wait_builtin_host`, its static
//! callbacks, and the `wait()` table wrapper.
#![allow(non_upper_case_globals)]
pub(super) use super::*;
pub(super) use crate::message::FormatArg;

pub(super) use crate::value::expression::evaluator::funcs_retired::native::*;

/// `offsetof(Loop, events)`, `offsetof(Loop, closing)`.
pub(super) const LOOP_EVENTS: usize = 1072;
pub(super) const LOOP_CLOSING: usize = 1924;

/// `dummy_timer_due_cb()`: the `wait()` timer tick.
pub unsafe extern "C" fn reovim_wait_timer_due(watcher: *mut c_void, _data: *mut c_void) {
    // SAFETY: Native loop close state and watcher lifetime are accessed on the event loop thread.
    unsafe {
        if *super::CLOSING {
            funcs_retired::native::time_watcher_stop(watcher);
            funcs_retired::native::time_watcher_close(watcher, reovim_wait_timer_closed);
        }
    }
}
/// `dummy_timer_close_cb()`: frees the closed `wait()` timer.
pub unsafe extern "C" fn reovim_wait_timer_closed(watcher: *mut c_void, _data: *mut c_void) {
    // SAFETY: `watcher` was allocated with `xmalloc` in `reovim_wait_builtin` and is freed once on close.
    unsafe {
        crate::allocation::xfree(watcher);
    }
}
/// `semsg(_(e_invargval), argument)`.
pub(super) fn wait_invalid(argument: &'static core::ffi::CStr) {
    // SAFETY: `e_invargval` and `argument` are static NUL-terminated format/argument strings.
    unsafe {
        crate::message::semsg_fmt(
            (&raw const e_invargval).cast(),
            &[FormatArg::Str(argument.as_ptr().cast())],
        );
    }
}

funcs_retired::builtin_wrappers!(@nohost;
    f_wait => super::reovim_wait_builtin,
);
