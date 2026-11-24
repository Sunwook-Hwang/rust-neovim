//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_wait_builtin_host`, its static
//! callbacks, and the `wait()` table wrapper.
#![allow(non_upper_case_globals)]
use super::*;
use crate::message::FormatArg;

use crate::value::expression::evaluator::funcs_retired::native::*;

/// `offsetof(Loop, events)`, `offsetof(Loop, closing)`.
const LOOP_EVENTS: usize = 1072;
const LOOP_CLOSING: usize = 1924;

/// `dummy_timer_due_cb()`: the `wait()` timer tick.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_wait_timer_due(watcher: *mut c_void, _data: *mut c_void) {
    unsafe { super::reovim_wait_due(watcher, &reovim_wait_builtin_host) }
}
/// `dummy_timer_close_cb()`: frees the closed `wait()` timer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_wait_timer_closed(watcher: *mut c_void, _data: *mut c_void) {
    unsafe { super::reovim_wait_closed(watcher, &reovim_wait_builtin_host) }
}
/// `semsg(_(e_invargval), argument)`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_wait_invalid(argument: *const u8) {
    unsafe {
        crate::message::semsg_fmt(&raw const e_invargval, &[FormatArg::Str(argument)]);
    }
}

// SAFETY: the host only names immutable tables, C globals and C services.
unsafe impl Sync for Host {}

#[unsafe(no_mangle)]
pub static reovim_wait_builtin_host: Host = Host {
    evaluator: &raw const reovim_evaluator_host,
    loop_pointer: (&raw mut main_loop).cast(),
    events: (&raw const main_loop).wrapping_add(LOOP_EVENTS).cast(),
    closing: (&raw const main_loop).wrapping_add(LOOP_CLOSING).cast(),
    // sizeof(TimeWatcher), offsetof(TimeWatcher, events)
    watcher_size: 192,
    watcher_events: 176,
    initialize: time_watcher_init,
    start: time_watcher_start,
    stop: time_watcher_stop,
    close: time_watcher_close,
    due: reovim_wait_timer_due,
    closed: reovim_wait_timer_closed,
    queue_empty: multiqueue_empty,
    queue_process: multiqueue_process_events,
    poll: loop_poll_events,
    clock: os_hrtime,
    flush: ui_flush,
    get_character: vgetc,
    called_emsg: &raw const called_emsg,
    got_int: &raw mut got_int,
    invalid: reovim_wait_invalid,
};

funcs_retired::builtin_wrappers!(@last &raw const reovim_wait_builtin_host;
    f_wait => super::reovim_wait_builtin,
);
