//! Libuv process options/stdio metadata, with external OS primitives.
use super::proc_host;
use core::ffi::c_void;
pub(super) const OVERLAPPED: usize = 1442;
pub(super) const NOINHERIT: usize = 1444;
pub(super) const OPTIONS: usize = 1592;
pub(super) const STDIO: usize = 1656;
pub(super) const STDIO_SIZE: usize = 16;
pub(super) const STDIO_FLAGS: usize = 0;
pub(super) const STDIO_DATA: usize = 8;
pub(super) const OPTION_FILE: usize = 8;
pub(super) const OPTION_ARGS: usize = 16;
pub(super) const OPTION_FLAGS: usize = 40;
pub(super) const OPTION_EXIT: usize = 0;
pub(super) const OPTION_CWD: usize = 32;
pub(super) const OPTION_STDIO: usize = 48;
pub(super) const OPTION_COUNT: usize = 44;
pub(super) const OPTION_ENV: usize = 24;
pub(super) const HANDLE_PID: usize = 104;
pub(super) const HIDE: u32 = 16;
pub(super) const VERBATIM: u32 = 4;
pub(super) const DETACHED: u32 = 8;
pub(super) const CREATE_PIPE: u32 = 1;
pub(super) const READABLE: u32 = 16;
pub(super) const WRITABLE: u32 = 32;
pub(super) const OVERLAPPED_PIPE: u32 = 64;
pub(super) const NONBLOCK: u32 = 64;
pub(super) const INHERIT_FD: u32 = 2;
pub(super) const IGNORE: u32 = 0;
#[repr(C)]
pub struct Host {
    pub proc: *const proc_host::Host,
    pub forward_stdin: *const bool,
    pub object_size: usize,
    pub proc_cwd: usize,
    pub proc_exepath: usize,
    pub proc_env: usize,
    pub pipe: unsafe extern "C" fn(*mut i32, i32, i32) -> i32,
    pub close_fd: unsafe extern "C" fn(i32) -> i32,
    pub to_env: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    pub is_cmd: unsafe extern "C" fn(*const c_void) -> bool,
    pub log_failure: unsafe extern "C" fn(*mut c_void, i32),
}
unsafe extern "C" {
    static reovim_libuv_proc_host: Host;
    pub(super) fn uv_spawn(loop_: *mut c_void, handle: *mut c_void, options: *const c_void) -> i32;
}
pub(crate) unsafe fn native_host() -> &'static Host {
    unsafe { &reovim_libuv_proc_host }
}
crate::foundations::layout!(
    reovim_event_libuv_proc_layout,
    Host {
        proc,
        forward_stdin,
        object_size,
        proc_cwd,
        proc_exepath,
        proc_env,
        pipe,
        close_fd,
        to_env,
        is_cmd,
        log_failure
    }
);
