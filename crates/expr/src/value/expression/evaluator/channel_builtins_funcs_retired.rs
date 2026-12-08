//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_channel_builtin_host`,
//! their static callbacks, and the channel/job builtin table wrappers.
#![allow(non_upper_case_globals)]
pub(super) use super::*;

pub(super) use crate::value::expression::evaluator::funcs_retired::native::*;

/// `offsetof(Loop, events)`.
pub(super) const LOOP_EVENTS: usize = 1072;
/// `offsetof(Proc, status)`, `offsetof(Proc, stopped_time)`.
pub(crate) const PROC_STATUS: usize = 28;
pub(crate) const PROC_STOPPED_TIME: usize = 40;

/// `proc_is_stopped()` (event/proc.h): the process exited or was asked to stop.
pub(super) unsafe fn jobwait_stopped(proc: *mut c_void) -> bool {
    // SAFETY: Caller passes a valid `Proc*` pointer on the main thread.
    unsafe {
        let proc = proc.cast::<u8>();
        let exited = proc.add(PROC_STATUS).cast::<i32>().read() >= 0;
        exited || proc.add(PROC_STOPPED_TIME).cast::<u64>().read() != 0
    }
}
/// `multiqueue_new(loop_on_put, &main_loop)`.
pub(super) fn jobwait_queue() -> *mut c_void {
    // SAFETY: `main_loop` is initialized and `loop_on_put` is a valid queue callback.
    unsafe { multiqueue_new(loop_on_put, main_loop.get().cast()) }
}
/// `emsg(_(e_invarg))`.
pub(super) fn jobwait_invalid() {
    // SAFETY: `e_invarg` is a static NUL-terminated error format string.
    unsafe {
        crate::message::emsg((&raw const e_invarg).cast());
    }
}

/// `main_loop.events`, the queue job-wait drains while it blocks.
pub(super) fn main_events() -> *const *mut c_void {
    main_loop
        .get()
        .cast_const()
        .wrapping_byte_add(LOOP_EVENTS)
        .cast()
}

funcs_retired::builtin_wrappers!(@nohost;
    f_chanclose => super::reovim_f_chanclose,
    f_chansend => super::reovim_f_chansend,
    f_jobpid => super::reovim_f_jobpid,
    f_jobresize => super::reovim_f_jobresize,
    f_jobstop => super::reovim_f_jobstop,
    f_sockconnect => super::reovim_f_sockconnect,
    f_stdioopen => super::reovim_f_stdioopen,
);
funcs_retired::builtin_wrappers!(@nohost;
    f_jobwait => super::reovim_jobwait,
);
