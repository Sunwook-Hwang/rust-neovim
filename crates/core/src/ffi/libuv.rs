//! Centralized `libuv` external C bindings.

use core::ffi::c_void;

pub(crate) type FsCallback = Option<unsafe extern "C" fn(*mut c_void)>;

#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C" {
    pub(crate) fn uv_chdir(path: *const u8) -> i32;
    pub(crate) fn uv_dlclose(lib: *mut c_void);
    pub(crate) fn uv_dlerror(lib: *const c_void) -> *const u8;
    pub(crate) fn uv_dlopen(filename: *const u8, lib: *mut c_void) -> i32;
    pub(crate) fn uv_dlsym(lib: *mut c_void, name: *const u8, ptr: *mut *mut c_void) -> i32;
    pub(crate) fn uv_fs_access(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        mode: i32,
        callback: FsCallback,
    ) -> i32;
    pub(crate) fn uv_fs_fstat(
        loop_: *mut c_void,
        req: *mut c_void,
        fd: i32,
        callback: FsCallback,
    ) -> i32;
    pub(crate) fn uv_fs_get_statbuf(req: *mut c_void) -> *mut crate::filesystem::Stat;
    pub(crate) fn uv_fs_lstat(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        callback: FsCallback,
    ) -> i32;
    pub(crate) fn uv_fs_req_cleanup(req: *mut c_void);
    pub(crate) fn uv_fs_stat(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        callback: FsCallback,
    ) -> i32;
    pub(crate) fn uv_pipe_init(loop_: *mut c_void, pipe: *mut c_void, ipc: i32) -> i32;
    pub(crate) fn uv_pipe_open(pipe: *mut c_void, fd: i32) -> i32;
    pub(crate) fn uv_run(loop_: *mut c_void, mode: i32) -> i32;
    pub(crate) fn uv_sleep(ms: u32);
    pub(crate) fn uv_strerror(err: i32) -> *const u8;
    pub(crate) fn uv_tty_get_winsize(handle: *mut c_void, width: *mut i32, height: *mut i32)
    -> i32;
    pub(crate) fn uv_tty_init(loop_: *mut c_void, tty: *mut c_void, fd: i32, readable: i32) -> i32;
    pub(crate) fn uv_tty_reset_mode() -> i32;
    pub(crate) fn uv_tty_set_mode(tty: *mut c_void, mode: i32) -> i32;
    pub(crate) fn uv_write(
        req: *mut c_void,
        handle: *mut c_void,
        bufs: *const crate::tui::retired::UvBuf,
        nbufs: u32,
        cb: *const c_void,
    ) -> i32;
}
