//! Signal and filesystem watchers on Lua's selected libuv loop.

use crate::{ffi::libuv as uv, filesystem::Stat};
use core::ffi::{c_char, c_void};

pub const FS_RENAME: i32 = 1;
pub const FS_CHANGE: i32 = 2;
pub const FS_EVENT_WATCH_ENTRY: u32 = 1;
pub const FS_EVENT_STAT: u32 = 2;
pub const FS_EVENT_RECURSIVE: u32 = 4;

// The Lua binding gives libuv a buffer of twice the target's PATH_MAX.
#[cfg(any(target_os = "linux", target_os = "android"))]
pub const PATH_CAPACITY: usize = 2 * 4096;
#[cfg(all(unix, not(any(target_os = "linux", target_os = "android"))))]
pub const PATH_CAPACITY: usize = 2 * 1024;
#[cfg(all(windows, target_env = "gnu"))]
pub const PATH_CAPACITY: usize = 2 * 260;
#[cfg(all(windows, not(target_env = "gnu")))]
pub const PATH_CAPACITY: usize = 2 * 8096;

pub use uv::{
    uv_fs_event_init as fs_event_init, uv_fs_event_start_unwind as fs_event_start,
    uv_fs_event_stop as fs_event_stop, uv_fs_poll_init as fs_poll_init,
    uv_fs_poll_start as fs_poll_start, uv_fs_poll_stop as fs_poll_stop,
    uv_signal_init as signal_init, uv_signal_stop as signal_stop,
};

pub unsafe fn signal_start(
    handle: *mut c_void,
    callback: unsafe extern "C-unwind" fn(*mut c_void, i32),
    signum: i32,
    oneshot: bool,
) -> i32 {
    // SAFETY: The caller roots the UV_SIGNAL handle and callback data through stop or close.
    unsafe {
        if oneshot {
            uv::uv_signal_start_oneshot(handle, callback, signum)
        } else {
            uv::uv_signal_start_unwind(handle, callback, signum)
        }
    }
}

pub unsafe fn fs_event_path(handle: *mut c_void, out: &mut [u8]) -> Result<usize, i32> {
    let mut len = out.len();
    // SAFETY: The caller supplies a live UV_FS_EVENT handle and out holds len writable bytes.
    let status = unsafe { uv::uv_fs_event_getpath(handle, out.as_mut_ptr().cast(), &mut len) };
    if status < 0 { Err(status) } else { Ok(len) }
}

pub unsafe fn fs_poll_path(handle: *mut c_void, out: &mut [u8]) -> Result<usize, i32> {
    let mut len = out.len();
    // SAFETY: The caller supplies a live UV_FS_POLL handle and out holds len writable bytes.
    let status = unsafe { uv::uv_fs_poll_getpath(handle, out.as_mut_ptr().cast(), &mut len) };
    if status < 0 { Err(status) } else { Ok(len) }
}
