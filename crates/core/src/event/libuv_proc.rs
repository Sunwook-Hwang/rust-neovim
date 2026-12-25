//! Backend stdio/spawn and close/exit callbacks are direct Rust process paths.
#[path = "libuv_proc_retired.rs"]
pub mod retired;
use super::{
    libuv_proc_host,
    proc::{LiveProc, NativeProc},
    proc_host, stream_host,
};
use crate::environment::reovim_os_free_fullenv;
use crate::runtime_rs::uv::legacy;
use core::{
    cell::{Cell, UnsafeCell},
    ffi::c_void,
    mem::{self, MaybeUninit, offset_of},
};

#[repr(C)]
struct NativeLibuvProc {
    _proc: NativeProc,
    _uv_process: UnsafeCell<[MaybeUninit<u8>; 136]>,
    _options_exit_cb: Cell<*mut c_void>,
    _options_file: Cell<*mut c_void>,
    _options_args: Cell<*mut c_void>,
    options_env: Cell<*mut *mut c_void>,
    _options_rest: UnsafeCell<[MaybeUninit<u8>; 32]>,
    _stdio: UnsafeCell<[MaybeUninit<u8>; 64]>,
}

const _: () = {
    assert!(
        mem::size_of::<NativeLibuvProc>() == libuv_proc_host::OBJECT_SIZE
            && mem::align_of::<NativeLibuvProc>() == 8
    );
    assert!(offset_of!(NativeLibuvProc, _uv_process) == 1456);
    assert!(offset_of!(NativeLibuvProc, _options_exit_cb) == 1592);
    assert!(offset_of!(NativeLibuvProc, options_env) == 1592 + 24);
    assert!(offset_of!(NativeLibuvProc, _stdio) == 1656);
};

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

pub(crate) unsafe fn handle_process_closed(handle: *mut c_void) {
    // SAFETY: Invoked by libuv once the process handle finishes closing; `handle->data` points to `LibuvProc`.
    unsafe {
        let Some(lp) = LiveProc::from_raw(legacy::handle_data(handle)) else {
            return;
        };
        if let Some(callback) = lp.raw().internal_close_cb.get() {
            callback(lp.as_ptr());
        }
        let env = (*lp.as_ptr().cast::<NativeLibuvProc>()).options_env.get();
        if !env.is_null() {
            reovim_os_free_fullenv(env.cast());
        }
    }
}

pub(crate) unsafe fn handle_process_exited(handle: *mut c_void, status: i64, signal: i32) {
    // SAFETY: Invoked by libuv when the child process exits; `handle->data` points to `LibuvProc`.
    unsafe {
        let Some(lp) = LiveProc::from_raw(legacy::handle_data(handle)) else {
            return;
        };
        let raw = lp.raw();
        let win_sig = if proc_host::WINDOWS {
            raw.exit_signal.get()
        } else {
            0
        };
        raw.status.set(compute_exit_status(
            status,
            signal,
            win_sig,
            proc_host::WINDOWS,
        ));
        if let Some(callback) = raw.internal_exit_cb.get() {
            callback(lp.as_ptr());
        }
    }
}

fn init_proc_live(lp: LiveProc<'_>, loop_: *mut c_void, data: *mut c_void, kind: i32) {
    let raw = lp.raw();
    raw.kind.set(kind);
    raw.data.set(data);
    raw.loop_.set(loop_);
    raw.status.set(-1);
    if let Some(out) = lp.stream(proc_host::OUT) {
        out.write_field(stream_host::FD, 1i32);
    }
    if let Some(err) = lp.stream(proc_host::ERR) {
        err.write_field(stream_host::FD, 2i32);
    }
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
    let lp = unsafe {
        core::slice::from_raw_parts_mut(out.cast::<u8>(), size).fill(0);
        LiveProc::from_raw(out)
    };
    if let Some(lp) = lp {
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
    let lp = unsafe {
        core::slice::from_raw_parts_mut(out.cast::<u8>(), libuv_proc_host::OBJECT_SIZE).fill(0);
        LiveProc::from_raw(out)
    };
    if let Some(lp) = lp {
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
