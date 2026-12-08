//! Backend stdio/spawn and close/exit callbacks are direct Rust process paths.
#[path = "libuv_proc_retired.rs"]
pub mod retired;
use super::{
    libuv_proc_host,
    loop_state::{read, write},
    proc_host, stream_host,
};
use crate::environment::reovim_os_free_fullenv;
use crate::runtime_rs::uv::legacy;
use core::{ffi::c_void, ptr};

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
    // SAFETY: Invoked by libuv once the process handle finishes closing.
    unsafe {
        let p = legacy::handle_data(handle);
        if let Some(callback) =
            read::<Option<unsafe extern "C" fn(*mut c_void)>>(p, proc_host::INTERNAL_CLOSE_CB)
        {
            callback(p);
        }
        let env = legacy::process_env(p);
        if !env.is_null() {
            reovim_os_free_fullenv(env.cast());
        }
    }
}
pub(crate) unsafe fn handle_process_exited(handle: *mut c_void, status: i64, signal: i32) {
    // SAFETY: Invoked by libuv when the child process exits; `handle->data` points to `LibuvProc`.
    unsafe {
        let p = legacy::handle_data(handle);
        let win_sig = if proc_host::WINDOWS {
            read::<u8>(p, proc_host::EXIT_SIGNAL)
        } else {
            0
        };
        write(
            p,
            proc_host::STATUS,
            compute_exit_status(status, signal, win_sig, proc_host::WINDOWS),
        );
        let callback = read::<unsafe extern "C" fn(*mut c_void)>(p, proc_host::INTERNAL_EXIT_CB);
        callback(p);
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
    unsafe {
        ptr::write_bytes(out.cast::<u8>(), 0, size);
        write(out, proc_host::KIND, kind);
        write(out, proc_host::DATA, data);
        write(out, proc_host::LOOP, loop_);
        write(out, proc_host::STATUS, -1i32);
        write(out.byte_add(proc_host::OUT), stream_host::FD, 1i32);
        write(out.byte_add(proc_host::ERR), stream_host::FD, 2i32);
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
    unsafe {
        init_proc_object(
            out,
            loop_,
            data,
            libuv_proc_host::OBJECT_SIZE,
            proc_host::UV_KIND,
            &*libuv_proc_host::libuv_proc_hf::proc(),
        )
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
