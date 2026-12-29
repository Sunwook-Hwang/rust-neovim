//! The one `uv_loop_t` that the editor turns, a static. It is reached by functions and not by address, and each of
//! them asks first whether the loop is there.

use super::ffi::{self, Loop, MainLoop, Native};
use core::{ffi::c_void, ptr};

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
    /// Lifecycle owner for the static editor `main_loop` on this thread.
    static MAIN: MainLoop = const { MainLoop::new() };
}

pub(super) fn with_live<T>(call: impl FnOnce(Loop<'_>) -> T) -> T {
    MAIN.with(|main| main.with_live(call))
}

pub fn init() {
    MAIN.with(MainLoop::init);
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
    if MAIN.with(MainLoop::is_live) {
        now()
    } else {
        0
    }
}

/// Prints every handle left on the main loop to `stream`, if the main loop is live.
pub(crate) fn print_all_handles(stream: reovim_base::libc_ext::FileStream<'_>) {
    if MAIN.with(MainLoop::is_live) {
        with_live(|loop_| ffi::uv_print_all_handles_typed(loop_, stream));
    }
}

/// Whether the kernel queue of the loop can hold an event. Darwin gives the number of the events that wait in a kqueue
/// as its size, in 0.15 us; `kevent` takes 11 us to answer that there is none, and would take a waiting event away.
/// Other systems do not say it for less than a turn of the loop costs: there one may always wait.
pub fn kernel_event_waits() -> bool {
    #[cfg(target_os = "macos")]
    {
        let fd = with_live(|loop_| ffi::uv_backend_fd(loop_));
        reovim_base::libc_ext::open_size(fd) != Some(0)
    }
    #[cfg(not(target_os = "macos"))]
    {
        true
    }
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
    MAIN.with(|main| main.close(BUSY))
}

/// What `uv_loop_close` returns for a loop with handles.
#[cfg(unix)]
const BUSY: i32 = -16;
#[cfg(windows)]
const BUSY: i32 = -4082;
