//! Constants of libuv's filesystem watchers.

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
