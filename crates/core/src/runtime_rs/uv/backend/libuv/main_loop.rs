//! The one `uv_loop_t` that the editor turns, a static. It is reached by functions and not by address, and each of
//! them asks first whether the loop is there.

use super::{ffi, raw_main_loop};
use core::{cell::Cell, ffi::c_void, ptr};
#[cfg(target_os = "macos")]
use std::{fs::File, mem::ManuallyDrop, os::fd::FromRawFd as _};

/// How long [`run`] stays in the loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum RunMode {
    /// Until no handle is left, or [`stop`].
    Default = 0,
    /// For one turn, which waits for an event.
    Once = 1,
    /// For one turn that does not wait.
    NoWait = 2,
}

thread_local! {
    /// Whether this thread started the loop and did not close it.
    static LIVE: Cell<bool> = const { Cell::new(false) };
}

fn live() -> *mut c_void {
    assert!(LIVE.get(), "the main loop does not run in this thread");
    raw_main_loop()
}

pub fn init() {
    assert!(!LIVE.get(), "the main loop is started twice");
    let loop_ = raw_main_loop();
    // SAFETY: the static has the size of an editor `Loop`, and libuv does not have it yet. `data` is the first field
    // of a `uv_loop_t`; the handles find the `Loop` of the editor there, which begins with the loop.
    unsafe {
        ffi::uv_loop_init(loop_);
        loop_.cast::<*mut c_void>().write(loop_);
    }
    LIVE.set(true);
}

pub fn run(mode: RunMode) {
    // SAFETY: the loop is live, and its callbacks run in this thread.
    unsafe { ffi::uv_run(live(), mode as i32) };
}

/// Ends the turn that runs, or the next one.
pub fn stop() {
    // SAFETY: the loop is live.
    unsafe { ffi::uv_stop(live()) }
}

/// Reads the clock and returns the milliseconds until something is due: 0 for a due timer, an idle or closing handle,
/// a callback that waits or a descriptor that the kernel does not watch yet, -1 without a timer.
pub fn due_in() -> i32 {
    let loop_ = live();
    // SAFETY: the loop is live.
    unsafe {
        ffi::uv_update_time(loop_);
        ffi::uv_backend_timeout(loop_)
    }
}

/// The clock of the loop, in milliseconds.
pub fn now() -> u64 {
    // SAFETY: the loop is live.
    unsafe { ffi::uv_now(live()) }
}

/// Whether the kernel queue of the loop can hold an event. Darwin gives the number of the events that wait in a kqueue
/// as its size, in 0.15 us; `kevent` takes 11 us to answer that there is none, and would take a waiting event away.
#[cfg(target_os = "macos")]
pub fn kernel_event_waits() -> bool {
    // SAFETY: the live loop has an open queue, which it keeps: the file is only looked at and never closed.
    let queue = unsafe { ManuallyDrop::new(File::from_raw_fd(ffi::uv_backend_fd(live()))) };
    queue.metadata().map_or(true, |stat| stat.len() != 0)
}

/// Closes every handle of the loop that is not closing yet.
pub fn close_handles() {
    // SAFETY: the loop is live, and the callback closes only what libuv hands to it.
    unsafe { ffi::uv_walk(live(), close_walked, ptr::null_mut()) };
}

unsafe extern "C" fn close_walked(handle: *mut c_void, _: *mut c_void) {
    // SAFETY: `uv_walk` passes the live handles of the loop.
    unsafe {
        if ffi::uv_is_closing(handle) == 0 {
            ffi::uv_close(handle, None);
        }
    }
}

/// Closes the loop and tells whether it could: a loop with handles is busy and stays.
pub fn close() -> bool {
    // SAFETY: the loop is live and does not turn, `run` is over.
    let closed = unsafe { ffi::uv_loop_close(live()) } != BUSY;
    LIVE.set(!closed);
    closed
}

/// What `uv_loop_close` returns for a loop with handles.
#[cfg(unix)]
const BUSY: i32 = -16;
#[cfg(windows)]
const BUSY: i32 = -4082;
