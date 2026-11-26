//! Signal and filesystem watchers on Lua's selected libuv loop.

use crate::{ffi::libuv as uv, filesystem::Stat};
use core::ffi::{c_char, c_void};

pub(crate) const FS_RENAME: i32 = 1;
pub(crate) const FS_CHANGE: i32 = 2;
pub(crate) const FS_EVENT_WATCH_ENTRY: u32 = 1;
pub(crate) const FS_EVENT_STAT: u32 = 2;
pub(crate) const FS_EVENT_RECURSIVE: u32 = 4;

// The Lua binding gives libuv a buffer of twice the target's PATH_MAX.
#[cfg(any(target_os = "linux", target_os = "android"))]
pub(crate) const PATH_CAPACITY: usize = 2 * 4096;
#[cfg(all(unix, not(any(target_os = "linux", target_os = "android"))))]
pub(crate) const PATH_CAPACITY: usize = 2 * 1024;
#[cfg(all(windows, target_env = "gnu"))]
pub(crate) const PATH_CAPACITY: usize = 2 * 260;
#[cfg(all(windows, not(target_env = "gnu")))]
pub(crate) const PATH_CAPACITY: usize = 2 * 8096;

pub(crate) unsafe fn signal_init(loop_: *mut c_void, handle: *mut c_void) -> i32 {
    // SAFETY: The caller supplies a live loop and aligned UV_SIGNAL storage.
    unsafe { uv::uv_signal_init(loop_, handle) }
}

pub(crate) unsafe fn signal_start(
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

pub(crate) unsafe fn signal_stop(handle: *mut c_void) -> i32 {
    // SAFETY: The caller supplies a live UV_SIGNAL handle on its owning loop.
    unsafe { uv::uv_signal_stop(handle) }
}

pub(crate) unsafe fn fs_event_init(loop_: *mut c_void, handle: *mut c_void) -> i32 {
    // SAFETY: The caller supplies a live loop and aligned UV_FS_EVENT storage.
    unsafe { uv::uv_fs_event_init(loop_, handle) }
}

pub(crate) unsafe fn fs_event_start(
    handle: *mut c_void,
    callback: unsafe extern "C-unwind" fn(*mut c_void, *const c_char, i32, i32),
    path: *const c_char,
    flags: u32,
) -> i32 {
    // SAFETY: The caller roots the live UV_FS_EVENT handle; path is a NUL-terminated input.
    unsafe { uv::uv_fs_event_start_unwind(handle, callback, path, flags) }
}

pub(crate) unsafe fn fs_event_stop(handle: *mut c_void) -> i32 {
    // SAFETY: The caller supplies a live UV_FS_EVENT handle on its owning loop.
    unsafe { uv::uv_fs_event_stop(handle) }
}

pub(crate) unsafe fn fs_event_path(handle: *mut c_void, out: &mut [u8]) -> Result<usize, i32> {
    let mut len = out.len();
    // SAFETY: The caller supplies a live UV_FS_EVENT handle and out holds len writable bytes.
    let status = unsafe { uv::uv_fs_event_getpath(handle, out.as_mut_ptr().cast(), &mut len) };
    if status < 0 { Err(status) } else { Ok(len) }
}

pub(crate) unsafe fn fs_poll_init(loop_: *mut c_void, handle: *mut c_void) -> i32 {
    // SAFETY: The caller supplies a live loop and aligned UV_FS_POLL storage.
    unsafe { uv::uv_fs_poll_init(loop_, handle) }
}

pub(crate) unsafe fn fs_poll_start(
    handle: *mut c_void,
    callback: unsafe extern "C-unwind" fn(*mut c_void, i32, *const Stat, *const Stat),
    path: *const c_char,
    interval: u32,
) -> i32 {
    // SAFETY: The caller roots the live UV_FS_POLL handle; path is a NUL-terminated input.
    unsafe { uv::uv_fs_poll_start(handle, callback, path, interval) }
}

pub(crate) unsafe fn fs_poll_stop(handle: *mut c_void) -> i32 {
    // SAFETY: The caller supplies a live UV_FS_POLL handle on its owning loop.
    unsafe { uv::uv_fs_poll_stop(handle) }
}

pub(crate) unsafe fn fs_poll_path(handle: *mut c_void, out: &mut [u8]) -> Result<usize, i32> {
    let mut len = out.len();
    // SAFETY: The caller supplies a live UV_FS_POLL handle and out holds len writable bytes.
    let status = unsafe { uv::uv_fs_poll_getpath(handle, out.as_mut_ptr().cast(), &mut len) };
    if status < 0 { Err(status) } else { Ok(len) }
}
