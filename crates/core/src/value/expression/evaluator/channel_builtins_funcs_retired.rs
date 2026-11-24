//! Retired `eval/funcs.c` (REOVIM_RUST_CORE): `reovim_channel_builtin_host`,
//! `reovim_jobwait_host`, their static callbacks, and the channel/job builtin table wrappers.
#![allow(non_upper_case_globals)]
use super::*;

use crate::value::expression::evaluator::funcs_retired::native::*;

/// `offsetof(Loop, events)`.
const LOOP_EVENTS: usize = 1072;
/// `offsetof(Proc, status)`, `offsetof(Proc, stopped_time)`.
pub(crate) const PROC_STATUS: usize = 28;
pub(crate) const PROC_STOPPED_TIME: usize = 40;

/// `proc_is_stopped()` (event/proc.h): the process exited or was asked to stop.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_jobwait_stopped(proc: *mut c_void) -> bool {
    unsafe {
        let proc = proc.cast::<u8>();
        let exited = proc.add(PROC_STATUS).cast::<i32>().read() >= 0;
        exited || proc.add(PROC_STOPPED_TIME).cast::<u64>().read() != 0
    }
}
/// `multiqueue_new(loop_on_put, &main_loop)`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_jobwait_queue() -> *mut c_void {
    unsafe { multiqueue_new(loop_on_put, (&raw mut main_loop).cast()) }
}
/// `emsg(_(e_invarg))`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_jobwait_invalid() {
    unsafe {
        crate::message::emsg(&raw const e_invarg);
    }
}

// SAFETY: the hosts only name immutable tables, C globals and C services.
unsafe impl Sync for ChannelBuiltinHost {}
unsafe impl Sync for JobWaitHost {}

#[unsafe(no_mangle)]
pub static reovim_channel_builtin_host: ChannelBuiltinHost = ChannelBuiltinHost {
    evaluator: &raw const reovim_evaluator_host,
    system: &raw const reovim_system_host,
    unix: cfg!(unix),
    // offsetof(Channel, term / id / is_rpc / stream.proc / stream.pty), offsetof(Proc, type / pid)
    offsets: [1848, 0, 1752, 32, 32, 0, 24],
    // kChannelPartAll, kChannelPartStdin, kChannelPartStdout, kChannelPartStderr,
    // kChannelPartRpc
    parts: [4, 0, 1, 2, 3],
    // kProcTypePty
    pty_type: 1,
    print_callback: (&raw mut on_print).cast(),
};

#[unsafe(no_mangle)]
pub static reovim_jobwait_host: JobWaitHost = JobWaitHost {
    evaluator: &raw const reovim_evaluator_host,
    // offsetof(Channel, streamtype / stream.proc / stream.proc.status / events)
    offsets: [24, 32, 60, 16],
    // kChannelStreamProc
    process_type: 0,
    main_events: (&raw const main_loop).wrapping_byte_add(LOOP_EVENTS).cast(),
};

funcs_retired::builtin_wrappers!(&raw const reovim_channel_builtin_host;
    f_chanclose => super::reovim_f_chanclose,
    f_chansend => super::reovim_f_chansend,
    f_jobpid => super::reovim_f_jobpid,
    f_jobresize => super::reovim_f_jobresize,
    f_jobstop => super::reovim_f_jobstop,
    f_sockconnect => super::reovim_f_sockconnect,
    f_stdioopen => super::reovim_f_stdioopen,
);
funcs_retired::builtin_wrappers!(@last &raw const reovim_jobwait_host;
    f_jobwait => super::reovim_jobwait,
);
