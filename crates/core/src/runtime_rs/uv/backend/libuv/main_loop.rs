//! The one `uv_loop_t` that the editor turns, a static. It is reached by functions and not by address, and each of
//! them asks first whether the loop is there.

use super::{
    ffi::{self, Loop, Native},
    raw_main_loop,
};
use core::{
    cell::Cell,
    ffi::c_void,
    ptr::{self, NonNull},
};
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

pub(super) fn with_live<T>(call: impl FnOnce(Loop<'_>) -> T) -> T {
    assert!(LIVE.get(), "the main loop does not run in this thread");
    let raw = NonNull::new(raw_main_loop()).expect("the main loop is a static");
    // SAFETY: `LIVE` guarantees `init` initialized the main loop and `close` has not closed it.
    call(unsafe { Loop::from_raw(raw) })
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
    with_live(|loop_| {
        ffi::uv_run_typed(loop_, mode as i32);
    });
}

/// Ends the turn that runs, or the next one.
pub fn stop() {
    with_live(|loop_| ffi::uv_stop(loop_));
}

/// Reads the clock and returns the milliseconds until something is due: 0 for a due timer, an idle or closing handle,
/// a callback that waits or a descriptor that the kernel does not watch yet, -1 without a timer.
pub fn due_in() -> i32 {
    with_live(|loop_| {
        ffi::uv_update_time(loop_);
        ffi::uv_backend_timeout(loop_)
    })
}

/// The clock of the loop, in milliseconds.
pub fn now() -> u64 {
    with_live(|loop_| ffi::uv_now(loop_))
}

/// The clock of the loop, or `0` before [`init`] has run (matching zeroed static `uv_loop_t`).
pub(super) fn now_or_zero() -> u64 {
    if LIVE.get() { now() } else { 0 }
}

/// Whether the kernel queue of the loop can hold an event. Darwin gives the number of the events that wait in a kqueue
/// as its size, in 0.15 us; `kevent` takes 11 us to answer that there is none, and would take a waiting event away.
#[cfg(target_os = "macos")]
pub fn kernel_event_waits() -> bool {
    let fd = with_live(|loop_| ffi::uv_backend_fd(loop_));
    // SAFETY: the live loop has an open queue, which it keeps: the file is only looked at and never closed.
    let queue = unsafe { ManuallyDrop::new(File::from_raw_fd(fd)) };
    queue.metadata().map_or(true, |stat| stat.len() != 0)
}

/// Closes every handle of the loop that is not closing yet.
pub fn close_handles() {
    with_live(|loop_| ffi::uv_walk(loop_, close_walked, ptr::null_mut()));
}

extern "C" fn close_walked(handle: Native<'_>, _: *mut c_void) {
    if let Some(open) = handle.open() {
        // SAFETY: `uv_walk` passes live handles of the main loop during shutdown.
        unsafe { ffi::uv_close_typed(open, None) };
    }
}

/// Closes the loop and tells whether it could: a loop with handles is busy and stays.
pub fn close() -> bool {
    // SAFETY: the loop is live and does not turn; `run` is over.
    let closed = with_live(|loop_| unsafe { ffi::uv_loop_close_typed(loop_) }) != BUSY;
    LIVE.set(!closed);
    closed
}

/// What `uv_loop_close` returns for a loop with handles.
#[cfg(unix)]
const BUSY: i32 = -16;
#[cfg(windows)]
const BUSY: i32 = -4082;
