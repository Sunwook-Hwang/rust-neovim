//! Libuv process options/stdio metadata, with external OS primitives.
use super::proc_host;
use core::ffi::c_void;
#[repr(C)]
pub struct Host {
    pub proc: *const proc_host::Host,
    pub forward_stdin: *const bool,
    pub object_size: usize,
    pub proc_cwd: usize,
    pub proc_exepath: usize,
    pub proc_env: usize,
    pub overlapped: usize,
    pub noinherit: usize,
    pub options: usize,
    pub stdio: usize,
    pub stdio_size: usize,
    pub stdio_flags: usize,
    pub stdio_data: usize,
    pub option_file: usize,
    pub option_args: usize,
    pub option_flags: usize,
    pub option_exit: usize,
    pub option_cwd: usize,
    pub option_stdio: usize,
    pub option_count: usize,
    pub option_env: usize,
    pub handle_pid: usize,
    pub pipe: unsafe extern "C" fn(*mut i32, i32, i32) -> i32,
    pub close_fd: unsafe extern "C" fn(i32) -> i32,
    pub to_env: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    pub is_cmd: unsafe extern "C" fn(*const c_void) -> bool,
    pub log_failure: unsafe extern "C" fn(*mut c_void, i32),
    pub hide: u32,
    pub verbatim: u32,
    pub detached: u32,
    pub create_pipe: u32,
    pub readable: u32,
    pub writable: u32,
    pub overlapped_pipe: u32,
    pub nonblock: u32,
    pub inherit_fd: u32,
    pub ignore: u32,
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
        overlapped,
        noinherit,
        options,
        stdio,
        stdio_size,
        stdio_flags,
        stdio_data,
        option_file,
        option_args,
        option_flags,
        option_exit,
        option_cwd,
        option_stdio,
        option_count,
        option_env,
        handle_pid,
        pipe,
        close_fd,
        to_env,
        is_cmd,
        log_failure,
        hide,
        verbatim,
        detached,
        create_pipe,
        readable,
        writable,
        overlapped_pipe,
        nonblock,
        inherit_fd,
        ignore
    }
);
