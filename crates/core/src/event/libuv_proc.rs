//! Backend stdio/spawn and close/exit callbacks are direct Rust process paths.
#[path = "libuv_proc_retired.rs"]
pub mod retired;
use super::{libuv_proc_host, proc::LiveProc, proc_host, stream_host};
use crate::environment::reovim_os_free_fullenv;
use crate::runtime_rs::uv::legacy;
use core::ffi::c_void;

pub use legacy::stdio as reovim_event_libuv_proc_libuv_proc_stdio;

/// # Safety
/// The editor owns the `LibuvProc` across spawn and the exit callback.
pub unsafe fn reovim_event_libuv_proc_libuv_proc_spawn(p: *mut c_void) -> i32 {
    // SAFETY: The editor still owns the LibuvProc across spawn and the exit callback.
    unsafe { legacy::spawn(p, legacy::process_exited) }
}
pub use self::reovim_event_libuv_proc_libuv_proc_spawn as spawn;

fn compute_exit_status(status: i64, signal: i32, win_exit_signal: u8, windows: bool) -> i32 {
    let effective_signal = if windows {
        i32::from(win_exit_signal)
    } else {
        signal
    };
    if effective_signal != 0 {
        128i32.wrapping_add(effective_signal)
    } else {
        status as i32
    }
}

/// # Safety
/// Caller passes a live `LibuvProc` pointer on the event loop thread.
pub unsafe fn reovim_event_libuv_proc_libuv_proc_close(p: *mut c_void) {
    // SAFETY: Caller passes a live `LibuvProc` pointer on the event loop thread.
    unsafe {
        legacy::close_handle(legacy::process_slot(p), Some(legacy::process_closed));
    }
}
pub use self::reovim_event_libuv_proc_libuv_proc_close as close;

fn handle_process_closed_live(lp: LiveProc<'_>) {
    if let Some(callback) =
        lp.read_field::<Option<unsafe extern "C" fn(*mut c_void)>>(proc_host::INTERNAL_CLOSE_CB)
    {
        // SAFETY: `lp` is a live `LibuvProc` and `INTERNAL_CLOSE_CB` was registered for it.
        unsafe { callback(lp.as_ptr()) };
    }
    // SAFETY: `lp` is a live `LibuvProc` whose process options hold the owned env pointer.
    let env = unsafe { legacy::process_env(lp.as_ptr()) };
    if !env.is_null() {
        // SAFETY: `env` was allocated as a fullenv array owned by `LibuvProc`.
        unsafe { reovim_os_free_fullenv(env.cast()) };
    }
}

pub(crate) unsafe fn handle_process_closed(handle: *mut c_void) {
    // SAFETY: Invoked by libuv once the process handle finishes closing; `handle->data` points to `LibuvProc`.
    let Some(lp) = (unsafe { LiveProc::from_raw(legacy::handle_data(handle)) }) else {
        return;
    };
    handle_process_closed_live(lp);
}

fn handle_process_exited_live(lp: LiveProc<'_>, status: i64, signal: i32) {
    let win_sig = if proc_host::WINDOWS {
        lp.read_field::<u8>(proc_host::EXIT_SIGNAL)
    } else {
        0
    };
    lp.write_field(
        proc_host::STATUS,
        compute_exit_status(status, signal, win_sig, proc_host::WINDOWS),
    );
    let callback = lp.read_field::<unsafe extern "C" fn(*mut c_void)>(proc_host::INTERNAL_EXIT_CB);
    // SAFETY: `lp` is a live `LibuvProc` and `INTERNAL_EXIT_CB` is its registered exit handler.
    unsafe { callback(lp.as_ptr()) };
}

pub(crate) unsafe fn handle_process_exited(handle: *mut c_void, status: i64, signal: i32) {
    // SAFETY: Invoked by libuv when the child process exits; `handle->data` points to `LibuvProc`.
    let Some(lp) = (unsafe { LiveProc::from_raw(legacy::handle_data(handle)) }) else {
        return;
    };
    handle_process_exited_live(lp, status, signal);
}

fn init_proc_live(lp: LiveProc<'_>, loop_: *mut c_void, data: *mut c_void, kind: i32) {
    lp.write_field(proc_host::KIND, kind);
    lp.write_field(proc_host::DATA, data);
    lp.write_field(proc_host::LOOP, loop_);
    lp.write_field(proc_host::STATUS, -1i32);
    lp.write_field(proc_host::OUT + stream_host::FD, 1i32);
    lp.write_field(proc_host::ERR + stream_host::FD, 2i32);
}

pub unsafe fn init_proc_object(
    out: *mut c_void,
    loop_: *mut c_void,
    data: *mut c_void,
    size: usize,
    kind: i32,
    _ph: &super::proc_host::Host,
) {
    // SAFETY: Caller provides writable `out` storage of `size` bytes matching `Proc` layout.
    let storage = unsafe { core::slice::from_raw_parts_mut(out.cast::<u8>(), size) };
    storage.fill(0);
    // SAFETY: `out` is zero-initialized writable `Proc` storage for the duration of this call.
    if let Some(lp) = unsafe { LiveProc::from_raw(out) } {
        init_proc_live(lp, loop_, data, kind);
    }
}
/// # Safety
/// Caller provides writable `LibuvProc` storage of `OBJECT_SIZE` bytes.
pub unsafe fn reovim_event_libuv_proc_init(
    out: *mut c_void,
    loop_: *mut c_void,
    data: *mut c_void,
) {
    // SAFETY: Caller provides writable `LibuvProc` storage of `OBJECT_SIZE` bytes.
    let storage =
        unsafe { core::slice::from_raw_parts_mut(out.cast::<u8>(), libuv_proc_host::OBJECT_SIZE) };
    storage.fill(0);
    // SAFETY: `out` is zero-initialized writable `LibuvProc` storage for the duration of this call.
    if let Some(lp) = unsafe { LiveProc::from_raw(out) } {
        init_proc_live(lp, loop_, data, proc_host::UV_KIND);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compute_exit_status_handles_unix_and_windows_signals() {
        assert_eq!(compute_exit_status(0, 0, 0, false), 0);
        assert_eq!(compute_exit_status(42, 0, 0, false), 42);
        assert_eq!(compute_exit_status(0, 15, 0, false), 143);
        assert_eq!(compute_exit_status(7, 9, 0, true), 7);
        assert_eq!(compute_exit_status(0, 0, 9, true), 137);
    }
}
