//! Centralized `libuv` external C bindings.

use crate::filesystem::operations::Owner;
use core::ffi::{c_char, c_void};

pub(crate) type FsCallback = Option<unsafe extern "C" fn(*mut c_void)>;
pub(crate) type LuaFsCallback = Option<unsafe extern "C-unwind" fn(*mut c_void)>;

#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C-unwind" {
    #[link_name = "uv_run"]
    pub(crate) fn uv_run_unwind(loop_: *mut c_void, mode: i32) -> i32;
    #[link_name = "uv_walk"]
    pub(crate) fn uv_walk_unwind(
        loop_: *mut c_void,
        callback: unsafe extern "C-unwind" fn(*mut c_void, *mut c_void),
        data: *mut c_void,
    );
    #[link_name = "uv_close"]
    pub(crate) fn uv_close_unwind(
        handle: *mut c_void,
        callback: Option<unsafe extern "C-unwind" fn(*mut c_void)>,
    );
    #[link_name = "uv_signal_start"]
    pub(crate) fn uv_signal_start_unwind(
        handle: *mut c_void,
        callback: unsafe extern "C-unwind" fn(*mut c_void, i32),
        signum: i32,
    ) -> i32;
    pub(crate) fn uv_signal_start_oneshot(
        handle: *mut c_void,
        callback: unsafe extern "C-unwind" fn(*mut c_void, i32),
        signum: i32,
    ) -> i32;
    #[link_name = "uv_fs_event_start"]
    pub(crate) fn uv_fs_event_start_unwind(
        handle: *mut c_void,
        callback: unsafe extern "C-unwind" fn(*mut c_void, *const c_char, i32, i32),
        path: *const c_char,
        flags: u32,
    ) -> i32;
    pub(crate) fn uv_fs_poll_start(
        handle: *mut c_void,
        callback: unsafe extern "C-unwind" fn(
            *mut c_void,
            i32,
            *const crate::filesystem::Stat,
            *const crate::filesystem::Stat,
        ),
        path: *const c_char,
        interval: u32,
    ) -> i32;
    #[link_name = "uv_listen"]
    pub(crate) fn uv_listen_unwind(
        handle: *mut c_void,
        backlog: i32,
        callback: unsafe extern "C-unwind" fn(*mut c_void, i32),
    ) -> i32;
    #[link_name = "uv_read_start"]
    pub(crate) fn uv_read_start_unwind(
        handle: *mut c_void,
        allocate: unsafe extern "C-unwind" fn(*mut c_void, usize, *mut c_void),
        callback: unsafe extern "C-unwind" fn(*mut c_void, isize, *const c_void),
    ) -> i32;
    #[link_name = "uv_shutdown"]
    pub(crate) fn uv_shutdown_unwind(
        req: *mut c_void,
        stream: *mut c_void,
        callback: unsafe extern "C-unwind" fn(*mut c_void, i32),
    ) -> i32;
    #[cfg(reovim_libuv_1_53)]
    pub(crate) fn uv_write_nwritten(req: *const c_void) -> usize;
    pub(crate) fn uv_write2(
        req: *mut c_void,
        stream: *mut c_void,
        buffers: *const c_void,
        count: u32,
        send_handle: *mut c_void,
        callback: unsafe extern "C-unwind" fn(*mut c_void, i32),
    ) -> i32;
    #[link_name = "uv_pipe_connect"]
    pub(crate) fn uv_pipe_connect_unwind(
        req: *mut c_void,
        handle: *mut c_void,
        name: *const u8,
        callback: unsafe extern "C-unwind" fn(*mut c_void, i32),
    );
    #[link_name = "uv_pipe_connect2"]
    pub(crate) fn uv_pipe_connect2_unwind(
        req: *mut c_void,
        handle: *mut c_void,
        name: *const c_char,
        length: usize,
        flags: u32,
        callback: unsafe extern "C-unwind" fn(*mut c_void, i32),
    ) -> i32;

    // LuaJIT callbacks may unwind through libuv.
    #[link_name = "uv_fs_access"]
    pub(crate) fn fs_access_unwind(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        mode: i32,
        cb: LuaFsCallback,
    ) -> i32;
    #[link_name = "uv_fs_chmod"]
    pub(crate) fn fs_chmod_unwind(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        mode: i32,
        cb: LuaFsCallback,
    ) -> i32;
    #[link_name = "uv_fs_chown"]
    pub(crate) fn fs_chown_unwind(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        uid: Owner,
        gid: Owner,
        cb: LuaFsCallback,
    ) -> i32;
    #[link_name = "uv_fs_close"]
    pub(crate) fn fs_close_unwind(
        loop_: *mut c_void,
        req: *mut c_void,
        fd: i32,
        cb: LuaFsCallback,
    ) -> i32;
    #[link_name = "uv_fs_closedir"]
    pub(crate) fn fs_closedir_unwind(
        loop_: *mut c_void,
        req: *mut c_void,
        dir: *mut c_void,
        cb: LuaFsCallback,
    ) -> i32;
    #[link_name = "uv_fs_copyfile"]
    pub(crate) fn fs_copyfile_unwind(
        loop_: *mut c_void,
        req: *mut c_void,
        from: *const u8,
        to: *const u8,
        flags: i32,
        cb: LuaFsCallback,
    ) -> i32;
    #[link_name = "uv_fs_fchmod"]
    pub(crate) fn fs_fchmod_unwind(
        loop_: *mut c_void,
        req: *mut c_void,
        fd: i32,
        mode: i32,
        cb: LuaFsCallback,
    ) -> i32;
    #[link_name = "uv_fs_fchown"]
    pub(crate) fn fs_fchown_unwind(
        loop_: *mut c_void,
        req: *mut c_void,
        fd: i32,
        uid: Owner,
        gid: Owner,
        cb: LuaFsCallback,
    ) -> i32;
    #[link_name = "uv_fs_fdatasync"]
    pub(crate) fn fs_fdatasync_unwind(
        loop_: *mut c_void,
        req: *mut c_void,
        fd: i32,
        cb: LuaFsCallback,
    ) -> i32;
    #[link_name = "uv_fs_fstat"]
    pub(crate) fn fs_fstat_unwind(
        loop_: *mut c_void,
        req: *mut c_void,
        fd: i32,
        cb: LuaFsCallback,
    ) -> i32;
    #[link_name = "uv_fs_fsync"]
    pub(crate) fn fs_fsync_unwind(
        loop_: *mut c_void,
        req: *mut c_void,
        fd: i32,
        cb: LuaFsCallback,
    ) -> i32;
    #[link_name = "uv_fs_ftruncate"]
    pub(crate) fn fs_ftruncate_unwind(
        loop_: *mut c_void,
        req: *mut c_void,
        fd: i32,
        offset: i64,
        cb: LuaFsCallback,
    ) -> i32;
    #[link_name = "uv_fs_futime"]
    pub(crate) fn fs_futime_unwind(
        loop_: *mut c_void,
        req: *mut c_void,
        fd: i32,
        atime: f64,
        mtime: f64,
        cb: LuaFsCallback,
    ) -> i32;
    #[link_name = "uv_fs_lchown"]
    pub(crate) fn fs_lchown_unwind(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        uid: Owner,
        gid: Owner,
        cb: LuaFsCallback,
    ) -> i32;
    #[link_name = "uv_fs_link"]
    pub(crate) fn fs_link_unwind(
        loop_: *mut c_void,
        req: *mut c_void,
        from: *const u8,
        to: *const u8,
        cb: LuaFsCallback,
    ) -> i32;
    #[link_name = "uv_fs_lstat"]
    pub(crate) fn fs_lstat_unwind(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        cb: LuaFsCallback,
    ) -> i32;
    #[link_name = "uv_fs_lutime"]
    pub(crate) fn fs_lutime_unwind(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        atime: f64,
        mtime: f64,
        cb: LuaFsCallback,
    ) -> i32;
    #[link_name = "uv_fs_mkdir"]
    pub(crate) fn fs_mkdir_unwind(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        mode: i32,
        cb: LuaFsCallback,
    ) -> i32;
    #[link_name = "uv_fs_mkdtemp"]
    pub(crate) fn fs_mkdtemp_unwind(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        cb: LuaFsCallback,
    ) -> i32;
    #[link_name = "uv_fs_mkstemp"]
    pub(crate) fn fs_mkstemp_unwind(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        cb: LuaFsCallback,
    ) -> i32;
    #[link_name = "uv_fs_open"]
    pub(crate) fn fs_open_unwind(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        flags: i32,
        mode: i32,
        cb: LuaFsCallback,
    ) -> i32;
    #[link_name = "uv_fs_opendir"]
    pub(crate) fn fs_opendir_unwind(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        cb: LuaFsCallback,
    ) -> i32;
    #[link_name = "uv_fs_read"]
    pub(crate) fn fs_read_unwind(
        loop_: *mut c_void,
        req: *mut c_void,
        fd: i32,
        buffers: *const c_void,
        nbufs: u32,
        offset: i64,
        cb: LuaFsCallback,
    ) -> i32;
    #[link_name = "uv_fs_readdir"]
    pub(crate) fn fs_readdir_unwind(
        loop_: *mut c_void,
        req: *mut c_void,
        dir: *mut c_void,
        cb: LuaFsCallback,
    ) -> i32;
    #[link_name = "uv_fs_readlink"]
    pub(crate) fn fs_readlink_unwind(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        cb: LuaFsCallback,
    ) -> i32;
    #[link_name = "uv_fs_realpath"]
    pub(crate) fn fs_realpath_unwind(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        cb: LuaFsCallback,
    ) -> i32;
    #[link_name = "uv_fs_rename"]
    pub(crate) fn fs_rename_unwind(
        loop_: *mut c_void,
        req: *mut c_void,
        from: *const u8,
        to: *const u8,
        cb: LuaFsCallback,
    ) -> i32;
    #[link_name = "uv_fs_rmdir"]
    pub(crate) fn fs_rmdir_unwind(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        cb: LuaFsCallback,
    ) -> i32;
    #[link_name = "uv_fs_scandir"]
    pub(crate) fn fs_scandir_unwind(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        flags: i32,
        cb: LuaFsCallback,
    ) -> i32;
    #[link_name = "uv_fs_sendfile"]
    pub(crate) fn fs_sendfile_unwind(
        loop_: *mut c_void,
        req: *mut c_void,
        out_fd: i32,
        in_fd: i32,
        offset: i64,
        length: usize,
        cb: LuaFsCallback,
    ) -> i32;
    #[link_name = "uv_fs_stat"]
    pub(crate) fn fs_stat_unwind(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        cb: LuaFsCallback,
    ) -> i32;
    #[link_name = "uv_fs_statfs"]
    pub(crate) fn fs_statfs_unwind(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        cb: LuaFsCallback,
    ) -> i32;
    #[link_name = "uv_fs_symlink"]
    pub(crate) fn fs_symlink_unwind(
        loop_: *mut c_void,
        req: *mut c_void,
        from: *const u8,
        to: *const u8,
        flags: i32,
        cb: LuaFsCallback,
    ) -> i32;
    #[link_name = "uv_fs_unlink"]
    pub(crate) fn fs_unlink_unwind(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        cb: LuaFsCallback,
    ) -> i32;
    #[link_name = "uv_fs_utime"]
    pub(crate) fn fs_utime_unwind(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        atime: f64,
        mtime: f64,
        cb: LuaFsCallback,
    ) -> i32;
    #[link_name = "uv_fs_write"]
    pub(crate) fn fs_write_unwind(
        loop_: *mut c_void,
        req: *mut c_void,
        fd: i32,
        buffers: *const c_void,
        nbufs: u32,
        offset: i64,
        cb: LuaFsCallback,
    ) -> i32;
}

#[allow(clashing_extern_declarations, dead_code)]
#[cfg_attr(test, link(name = "uv"))]
unsafe extern "C" {
    pub(crate) fn uv_cancel(req: *mut c_void) -> i32;
    pub(crate) fn uv_req_get_type(req: *const c_void) -> i32;
    pub(crate) fn uv_req_type_name(kind: i32) -> *const u8;
    pub(crate) fn uv_is_active(handle: *const c_void) -> i32;
    pub(crate) fn uv_has_ref(handle: *const c_void) -> i32;
    pub(crate) fn uv_ref(handle: *mut c_void);
    pub(crate) fn uv_send_buffer_size(handle: *mut c_void, size: *mut i32) -> i32;
    pub(crate) fn uv_handle_type_name(kind: i32) -> *const u8;
    pub(crate) fn uv_fs_event_getpath(
        handle: *mut c_void,
        buffer: *mut c_char,
        length: *mut usize,
    ) -> i32;
    pub(crate) fn uv_fs_poll_getpath(
        handle: *mut c_void,
        buffer: *mut c_char,
        length: *mut usize,
    ) -> i32;
    pub(crate) fn uv_fs_poll_init(loop_: *mut c_void, handle: *mut c_void) -> i32;
    pub(crate) fn uv_fs_poll_stop(handle: *mut c_void) -> i32;
    pub(crate) fn uv_try_write(stream: *mut c_void, buffers: *const c_void, count: u32) -> i32;
    pub(crate) fn uv_try_write2(
        stream: *mut c_void,
        buffers: *const c_void,
        count: u32,
        send_handle: *mut c_void,
    ) -> i32;
    pub(crate) fn uv_is_readable(stream: *const c_void) -> i32;
    pub(crate) fn uv_is_writable(stream: *const c_void) -> i32;
    pub(crate) fn uv_pipe_bind(handle: *mut c_void, name: *const c_char) -> i32;
    pub(crate) fn uv_pipe_getsockname(
        handle: *const c_void,
        buffer: *mut c_char,
        length: *mut usize,
    ) -> i32;
    pub(crate) fn uv_pipe_getpeername(
        handle: *const c_void,
        buffer: *mut c_char,
        length: *mut usize,
    ) -> i32;
    pub(crate) fn uv_pipe_pending_instances(handle: *mut c_void, count: i32);
    pub(crate) fn uv_pipe_pending_count(handle: *mut c_void) -> i32;
    pub(crate) fn uv_pipe_pending_type(handle: *mut c_void) -> i32;
    pub(crate) fn uv_pipe_chmod(handle: *mut c_void, flags: i32) -> i32;
    pub(crate) fn uv_tty_set_vterm_state(state: i32);
    pub(crate) fn uv_tty_get_vterm_state(state: *mut i32) -> i32;
    pub(crate) fn uv_chdir(path: *const u8) -> i32;
    pub(crate) fn uv_cwd(buf: *mut u8, size: *mut usize) -> i32;
    pub(crate) fn uv_dlclose(lib: *mut c_void);
    pub(crate) fn uv_dlerror(lib: *const c_void) -> *const u8;
    pub(crate) fn uv_dlopen(filename: *const u8, lib: *mut c_void) -> i32;
    pub(crate) fn uv_dlsym(lib: *mut c_void, name: *const u8, ptr: *mut *mut c_void) -> i32;
    pub(crate) fn uv_err_name(status: i32) -> *const u8;
    pub(crate) fn uv_exepath(buf: *mut u8, size: *mut usize) -> i32;
    pub(crate) fn uv_fs_access(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        mode: i32,
        callback: FsCallback,
    ) -> i32;
    pub(crate) fn uv_fs_chmod(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        mode: i32,
        callback: FsCallback,
    ) -> i32;
    pub(crate) fn uv_fs_chown(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        uid: crate::filesystem::operations::Owner,
        gid: crate::filesystem::operations::Owner,
        callback: FsCallback,
    ) -> i32;
    pub(crate) fn uv_fs_copyfile(
        loop_: *mut c_void,
        req: *mut c_void,
        from: *const u8,
        to: *const u8,
        flags: i32,
        callback: FsCallback,
    ) -> i32;
    pub(crate) fn uv_fs_fchown(
        loop_: *mut c_void,
        req: *mut c_void,
        fd: i32,
        uid: crate::filesystem::operations::Owner,
        gid: crate::filesystem::operations::Owner,
        callback: FsCallback,
    ) -> i32;
    pub(crate) fn uv_fs_fstat(
        loop_: *mut c_void,
        req: *mut c_void,
        fd: i32,
        callback: FsCallback,
    ) -> i32;
    pub(crate) fn uv_fs_fsync(
        loop_: *mut c_void,
        req: *mut c_void,
        fd: i32,
        callback: FsCallback,
    ) -> i32;
    pub(crate) fn uv_fs_get_path(req: *const c_void) -> *const u8;
    pub(crate) fn uv_fs_get_ptr(req: *const c_void) -> *mut c_void;
    pub(crate) fn uv_fs_get_statbuf(req: *mut c_void) -> *mut crate::filesystem::Stat;
    pub(crate) fn uv_fs_lstat(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        callback: FsCallback,
    ) -> i32;
    pub(crate) fn uv_fs_mkdir(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        mode: i32,
        callback: FsCallback,
    ) -> i32;
    pub(crate) fn uv_fs_mkdtemp(
        loop_: *mut c_void,
        req: *mut c_void,
        template: *const u8,
        callback: FsCallback,
    ) -> i32;
    pub(crate) fn uv_fs_realpath(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        callback: FsCallback,
    ) -> i32;
    pub(crate) fn uv_fs_rename(
        loop_: *mut c_void,
        req: *mut c_void,
        from: *const u8,
        to: *const u8,
        callback: FsCallback,
    ) -> i32;
    pub(crate) fn uv_fs_req_cleanup(req: *mut c_void);
    pub(crate) fn uv_fs_rmdir(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        callback: FsCallback,
    ) -> i32;
    pub(crate) fn uv_fs_scandir(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        flags: i32,
        callback: FsCallback,
    ) -> i32;
    pub(crate) fn uv_fs_scandir_next(req: *mut c_void, ent: *mut c_void) -> i32;
    pub(crate) fn uv_fs_stat(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        callback: FsCallback,
    ) -> i32;
    pub(crate) fn uv_fs_unlink(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        callback: FsCallback,
    ) -> i32;
    pub(crate) fn uv_fs_utime(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        atime: f64,
        mtime: f64,
        callback: FsCallback,
    ) -> i32;
    pub(crate) fn uv_kill(pid: i32, signum: i32) -> i32;
    pub(crate) fn uv_os_getenv(name: *const u8, buf: *mut u8, size: *mut usize) -> i32;
    pub(crate) fn uv_os_setenv(name: *const u8, value: *const u8) -> i32;
    pub(crate) fn uv_os_unsetenv(name: *const u8) -> i32;
    pub(crate) fn uv_fileno(handle: *const c_void, fd: *mut c_void) -> i32;
    pub(crate) fn uv_pipe_init(loop_: *mut c_void, pipe: *mut c_void, ipc: i32) -> i32;
    pub(crate) fn uv_pipe_open(pipe: *mut c_void, fd: i32) -> i32;
    pub(crate) fn uv_random(
        loop_: *mut c_void,
        req: *mut c_void,
        buf: *mut c_void,
        buflen: usize,
        flags: u32,
        cb: *mut c_void,
    ) -> i32;
    pub(crate) fn uv_req_size(kind: i32) -> usize;
    pub(crate) fn uv_run(loop_: *mut c_void, mode: i32) -> i32;
    pub(crate) fn uv_sleep(ms: u32);
    pub(crate) fn uv_strerror(err: i32) -> *const u8;
    pub(crate) fn uv_thread_equal(left: *const usize, right: *const usize) -> i32;
    pub(crate) fn uv_thread_self() -> usize;
    pub(crate) fn uv_thread_create_ex(
        thread: *mut usize,
        options: *const c_void,
        callback: unsafe extern "C" fn(*mut c_void),
        data: *mut c_void,
    ) -> i32;
    pub(crate) fn uv_thread_join(thread: *mut usize) -> i32;
    #[cfg(not(windows))]
    pub(crate) fn uv_thread_detach(thread: *mut usize) -> i32;
    pub(crate) fn uv_tty_get_winsize(handle: *mut c_void, width: *mut i32, height: *mut i32)
    -> i32;
    pub(crate) fn uv_tty_init(loop_: *mut c_void, tty: *mut c_void, fd: i32, readable: i32) -> i32;
    pub(crate) fn uv_tty_reset_mode() -> i32;
    pub(crate) fn uv_tty_set_mode(tty: *mut c_void, mode: i32) -> i32;
    pub(crate) fn uv_write(
        req: *mut c_void,
        handle: *mut c_void,
        bufs: *const c_void,
        nbufs: u32,
        cb: *const c_void,
    ) -> i32;
    pub(crate) fn uv_disable_stdio_inheritance();
    pub(crate) fn uv_os_homedir(buf: *mut u8, size: *mut usize) -> i32;
    pub(crate) fn uv_os_tmpdir(buf: *mut u8, size: *mut usize) -> i32;
    pub(crate) fn uv_os_uname(name: *mut c_void) -> i32;
    pub(crate) fn uv_cpu_info(info: *mut *mut c_void, count: *mut i32) -> i32;
    pub(crate) fn uv_free_cpu_info(info: *mut c_void, count: i32);
    pub(crate) fn uv_uptime(uptime: *mut f64) -> i32;
    pub(crate) fn uv_accept(server: *mut c_void, client: *mut c_void) -> i32;
    pub(crate) fn uv_async_init(
        loop_: *mut c_void,
        handle: *mut c_void,
        cb: unsafe extern "C" fn(*mut c_void),
    ) -> i32;
    pub(crate) fn uv_async_send(handle: *mut c_void) -> i32;
    pub(crate) fn uv_close(handle: *mut c_void, cb: Option<unsafe extern "C" fn(*mut c_void)>);
    pub(crate) fn uv_freeaddrinfo(ai: *mut c_void);
    pub(crate) fn uv_fs_read(
        loop_: *mut c_void,
        req: *mut c_void,
        file: i32,
        bufs: *const c_void,
        nbufs: core::ffi::c_uint,
        offset: i64,
        cb: *const c_void,
    ) -> i32;
    pub(crate) fn uv_fs_write(
        loop_: *mut c_void,
        req: *mut c_void,
        file: i32,
        bufs: *const c_void,
        nbufs: core::ffi::c_uint,
        offset: i64,
        cb: *const c_void,
    ) -> i32;
    pub(crate) fn uv_getaddrinfo(
        loop_: *mut c_void,
        req: *mut c_void,
        cb: *const c_void,
        node: *const u8,
        service: *const u8,
        hints: *const c_void,
    ) -> i32;
    pub(crate) fn uv_guess_handle(fd: i32) -> i32;
    pub(crate) fn uv_handle_size(kind: i32) -> usize;
    pub(crate) fn uv_idle_init(loop_: *mut c_void, handle: *mut c_void) -> i32;
    pub(crate) fn uv_idle_start(idle: *mut c_void, cb: unsafe extern "C" fn(*mut c_void)) -> i32;
    pub(crate) fn uv_idle_stop(idle: *mut c_void) -> i32;
    pub(crate) fn uv_is_closing(handle: *const c_void) -> i32;
    pub(crate) fn uv_listen(
        stream: *mut c_void,
        backlog: i32,
        cb: unsafe extern "C" fn(*mut c_void, i32),
    ) -> i32;
    pub(crate) fn uv_loop_close(loop_: *mut c_void) -> i32;
    pub(crate) fn uv_loop_init(loop_: *mut c_void) -> i32;
    pub(crate) fn uv_loop_size() -> usize;
    pub(crate) fn uv_mutex_destroy(mutex: *mut c_void);
    pub(crate) fn uv_mutex_init(mutex: *mut c_void) -> i32;
    pub(crate) fn uv_mutex_lock(mutex: *mut c_void);
    pub(crate) fn uv_mutex_unlock(mutex: *mut c_void);
    pub(crate) fn uv_pipe(fds: *mut i32, read_flags: i32, write_flags: i32) -> i32;
    pub(crate) fn uv_pipe_bind2(
        handle: *mut c_void,
        name: *const u8,
        namelen: usize,
        flags: u32,
    ) -> i32;
    pub(crate) fn uv_pipe_connect(
        req: *mut c_void,
        handle: *mut c_void,
        name: *const u8,
        cb: unsafe extern "C" fn(*mut c_void, i32),
    );
    pub(crate) fn uv_read_start(
        stream: *mut c_void,
        alloc_cb: unsafe extern "C" fn(*mut c_void, usize, *mut c_void),
        read_cb: unsafe extern "C" fn(*mut c_void, isize, *const c_void),
    ) -> i32;
    pub(crate) fn uv_read_stop(stream: *mut c_void) -> i32;
    pub(crate) fn uv_recv_buffer_size(handle: *mut c_void, value: *mut i32) -> i32;
    pub(crate) fn uv_signal_init(loop_: *mut c_void, handle: *mut c_void) -> i32;
    pub(crate) fn uv_signal_start(
        handle: *mut c_void,
        cb: unsafe extern "C" fn(*mut c_void, i32),
        signum: i32,
    ) -> i32;
    pub(crate) fn uv_signal_stop(handle: *mut c_void) -> i32;
    pub(crate) fn uv_spawn(loop_: *mut c_void, handle: *mut c_void, options: *const c_void) -> i32;
    pub(crate) fn uv_stop(loop_: *mut c_void);
    pub(crate) fn uv_stream_get_write_queue_size(handle: *const c_void) -> usize;
    pub(crate) fn uv_stream_set_blocking(handle: *mut c_void, blocking: i32) -> i32;
    pub(crate) fn uv_tcp_bind(handle: *mut c_void, addr: *const c_void, flags: u32) -> i32;
    pub(crate) fn uv_tcp_connect(
        req: *mut c_void,
        handle: *mut c_void,
        addr: *const c_void,
        cb: unsafe extern "C" fn(*mut c_void, i32),
    ) -> i32;
    pub(crate) fn uv_tcp_getsockname(
        handle: *mut c_void,
        name: *mut c_void,
        namelen: *mut core::ffi::c_int,
    ) -> i32;
    pub(crate) fn uv_tcp_init_ex(loop_: *mut c_void, handle: *mut c_void, flags: u32) -> i32;
    pub(crate) fn uv_tcp_init(loop_: *mut c_void, handle: *mut c_void) -> i32;
    pub(crate) fn uv_tcp_nodelay(handle: *mut c_void, enable: i32) -> i32;
    pub(crate) fn uv_timer_init(loop_: *mut c_void, handle: *mut c_void) -> i32;
    pub(crate) fn uv_timer_start(
        handle: *mut c_void,
        cb: unsafe extern "C" fn(*mut c_void),
        timeout: u64,
        repeat: u64,
    ) -> i32;
    pub(crate) fn uv_timer_stop(handle: *mut c_void) -> i32;
    pub(crate) fn uv_unref(handle: *mut c_void);
    pub(crate) fn uv_walk(
        loop_: *mut c_void,
        cb: unsafe extern "C" fn(*mut c_void, *mut c_void),
        arg: *mut c_void,
    );
    pub(crate) fn uv_fs_open(
        l: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        flags: i32,
        mode: i32,
        cb: FsCallback,
    ) -> i32;
    pub(crate) fn uv_fs_close(l: *mut c_void, req: *mut c_void, fd: i32, cb: FsCallback) -> i32;
    pub(crate) fn uv_translate_sys_error(error: i32) -> i32;

    // Clock and diagnostics helpers used by `logging` and `matches`.
    pub(crate) fn uv_gettimeofday(tv: *mut c_void) -> i32;
    pub(crate) fn uv_print_all_handles(loop_: *mut c_void, stream: *mut c_void);
    pub(crate) fn uv_hrtime() -> u64;
    pub(crate) fn uv_now(loop_state: *const c_void) -> u64;
    pub(crate) fn uv_clock_gettime(id: i32, time: *mut c_void) -> i32;
    pub(crate) fn uv_get_total_memory() -> u64;
    pub(crate) fn uv_timer_get_due_in(timer: *mut c_void) -> u64;
    pub(crate) fn uv_handle_get_data(handle: *mut c_void) -> *mut c_void;
    #[cfg(windows)]
    pub(crate) fn uv_thread_create(
        thread: *mut *mut c_void,
        run: unsafe extern "C" fn(*mut c_void),
        arg: *mut c_void,
    ) -> i32;
    #[cfg(windows)]
    pub(crate) fn uv_thread_detach(thread: *mut *mut c_void) -> i32;

    pub(crate) fn uv_os_gethostname(buffer: *mut u8, size: *mut usize) -> i32;
    pub(crate) fn uv_os_getpid() -> i32;
    pub(crate) fn uv_os_get_passwd(passwd: *mut c_void) -> i32;
    pub(crate) fn uv_os_free_passwd(passwd: *mut c_void);
    pub(crate) fn uv_interface_addresses(addresses: *mut *mut c_void, count: *mut i32) -> i32;
    pub(crate) fn uv_free_interface_addresses(addresses: *mut c_void, count: i32);

    pub(crate) fn uv_fs_get_type(req: *const c_void) -> i32;
    pub(crate) fn uv_fs_get_result(req: *const c_void) -> isize;
    pub(crate) fn uv_fs_link(
        loop_: *mut c_void,
        req: *mut c_void,
        from: *const u8,
        to: *const u8,
        cb: FsCallback,
    ) -> i32;
    pub(crate) fn uv_fs_symlink(
        loop_: *mut c_void,
        req: *mut c_void,
        from: *const u8,
        to: *const u8,
        flags: i32,
        cb: FsCallback,
    ) -> i32;
    pub(crate) fn uv_fs_readlink(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        cb: FsCallback,
    ) -> i32;
    pub(crate) fn uv_fs_fchmod(
        loop_: *mut c_void,
        req: *mut c_void,
        fd: i32,
        mode: i32,
        cb: FsCallback,
    ) -> i32;
    pub(crate) fn uv_fs_event_init(loop_: *mut c_void, handle: *mut c_void) -> i32;
    pub(crate) fn uv_fs_event_start(
        handle: *mut c_void,
        callback: unsafe extern "C" fn(*mut c_void, *const c_char, i32, i32),
        path: *const c_char,
        flags: u32,
    ) -> i32;
    pub(crate) fn uv_fs_event_stop(handle: *mut c_void) -> i32;
    pub(crate) fn uv_ip4_addr(ip: *const c_char, port: i32, address: *mut c_void) -> i32;
    pub(crate) fn uv_ip6_addr(ip: *const c_char, port: i32, address: *mut c_void) -> i32;
    pub(crate) fn uv_pipe_connect2(
        request: *mut c_void,
        handle: *mut c_void,
        name: *const c_char,
        len: usize,
        flags: u32,
        callback: unsafe extern "C" fn(*mut c_void, i32),
    ) -> i32;
    pub(crate) fn uv_tcp_getpeername(
        handle: *const c_void,
        address: *mut c_void,
        len: *mut i32,
    ) -> i32;
    pub(crate) fn uv_shutdown(
        request: *mut c_void,
        handle: *mut c_void,
        callback: unsafe extern "C" fn(*mut c_void, i32),
    ) -> i32;
    pub(crate) fn uv_timer_again(timer: *mut c_void) -> i32;
    pub(crate) fn uv_timer_set_repeat(timer: *mut c_void, repeat: u64);
    pub(crate) fn uv_queue_work(
        loop_: *mut c_void,
        request: *mut c_void,
        work: unsafe extern "C" fn(*mut c_void),
        after: unsafe extern "C" fn(*mut c_void, i32),
    ) -> i32;
    pub(crate) fn uv_handle_set_data(handle: *mut c_void, data: *mut c_void);
    pub(crate) fn uv_handle_get_type(handle: *const c_void) -> i32;
    pub(crate) fn uv_req_set_data(req: *mut c_void, data: *mut c_void);
    pub(crate) fn uv_req_get_data(req: *const c_void) -> *mut c_void;
    pub(crate) fn uv_process_get_pid(handle: *const c_void) -> i32;
    pub(crate) fn uv_process_kill(handle: *mut c_void, signum: i32) -> i32;

    // f1 luv->Rust: timer/idle/check/prepare/tcp/udp/dns/poll/loop/metrics/sem/misc
    pub(crate) fn uv_version() -> u32;
    pub(crate) fn uv_version_string() -> *const c_char;
    pub(crate) fn uv_loop_alive(loop_: *const c_void) -> i32;
    pub(crate) fn uv_update_time(loop_: *mut c_void);
    pub(crate) fn uv_backend_fd(loop_: *const c_void) -> i32;
    pub(crate) fn uv_backend_timeout(loop_: *const c_void) -> i32;
    pub(crate) fn uv_print_active_handles(loop_: *mut c_void, stream: *mut c_void);
    pub(crate) fn uv_timer_get_repeat(handle: *const c_void) -> u64;
    pub(crate) fn uv_prepare_init(loop_: *mut c_void, handle: *mut c_void) -> i32;
    pub(crate) fn uv_prepare_start(
        handle: *mut c_void,
        cb: unsafe extern "C" fn(*mut c_void),
    ) -> i32;
    pub(crate) fn uv_prepare_stop(handle: *mut c_void) -> i32;
    pub(crate) fn uv_check_init(loop_: *mut c_void, handle: *mut c_void) -> i32;
    pub(crate) fn uv_check_start(handle: *mut c_void, cb: unsafe extern "C" fn(*mut c_void))
    -> i32;
    pub(crate) fn uv_check_stop(handle: *mut c_void) -> i32;
    pub(crate) fn uv_poll_init(loop_: *mut c_void, handle: *mut c_void, fd: i32) -> i32;
    pub(crate) fn uv_poll_init_socket(loop_: *mut c_void, handle: *mut c_void, sock: i32) -> i32;
    pub(crate) fn uv_poll_start(
        handle: *mut c_void,
        events: i32,
        cb: unsafe extern "C" fn(*mut c_void, i32, i32),
    ) -> i32;
    pub(crate) fn uv_poll_stop(handle: *mut c_void) -> i32;
    pub(crate) fn uv_tcp_open(handle: *mut c_void, sock: i32) -> i32;
    pub(crate) fn uv_tcp_keepalive(handle: *mut c_void, enable: i32, delay: u32) -> i32;
    pub(crate) fn uv_tcp_simultaneous_accepts(handle: *mut c_void, enable: i32) -> i32;
    pub(crate) fn uv_tcp_close_reset(
        handle: *mut c_void,
        close_cb: Option<unsafe extern "C" fn(*mut c_void)>,
    ) -> i32;
    pub(crate) fn uv_udp_init(loop_: *mut c_void, handle: *mut c_void) -> i32;
    pub(crate) fn uv_udp_init_ex(loop_: *mut c_void, handle: *mut c_void, flags: u32) -> i32;
    pub(crate) fn uv_udp_open_ex(handle: *mut c_void, sock: i32, flags: u32) -> i32;
    pub(crate) fn uv_udp_using_recvmmsg(handle: *const c_void) -> i32;
    pub(crate) fn uv_udp_bind(handle: *mut c_void, addr: *const c_void, flags: u32) -> i32;
    pub(crate) fn uv_udp_connect(handle: *mut c_void, addr: *const c_void) -> i32;
    pub(crate) fn uv_udp_getpeername(
        handle: *const c_void,
        name: *mut c_void,
        namelen: *mut i32,
    ) -> i32;
    pub(crate) fn uv_udp_getsockname(
        handle: *const c_void,
        name: *mut c_void,
        namelen: *mut i32,
    ) -> i32;
    pub(crate) fn uv_udp_set_membership(
        handle: *mut c_void,
        multicast_addr: *const c_char,
        interface_addr: *const c_char,
        membership: i32,
    ) -> i32;
    pub(crate) fn uv_udp_set_source_membership(
        handle: *mut c_void,
        multicast_addr: *const c_char,
        interface_addr: *const c_char,
        source_addr: *const c_char,
        membership: i32,
    ) -> i32;
    pub(crate) fn uv_udp_set_multicast_loop(handle: *mut c_void, on: i32) -> i32;
    pub(crate) fn uv_udp_set_multicast_ttl(handle: *mut c_void, ttl: i32) -> i32;
    pub(crate) fn uv_udp_set_multicast_interface(
        handle: *mut c_void,
        interface_addr: *const c_char,
    ) -> i32;
    pub(crate) fn uv_udp_set_broadcast(handle: *mut c_void, on: i32) -> i32;
    pub(crate) fn uv_udp_set_ttl(handle: *mut c_void, ttl: i32) -> i32;
    pub(crate) fn uv_udp_send(
        req: *mut c_void,
        handle: *mut c_void,
        bufs: *const c_void,
        nbufs: u32,
        addr: *const c_void,
        send_cb: Option<unsafe extern "C" fn(*mut c_void, i32)>,
    ) -> i32;
    pub(crate) fn uv_udp_try_send(
        handle: *mut c_void,
        bufs: *const c_void,
        nbufs: u32,
        addr: *const c_void,
    ) -> i32;
    pub(crate) fn uv_udp_recv_start(
        handle: *mut c_void,
        alloc_cb: unsafe extern "C" fn(*mut c_void, usize, *mut c_void),
        recv_cb: unsafe extern "C" fn(*mut c_void, isize, *const c_void, *const c_void, u32),
    ) -> i32;
    pub(crate) fn uv_udp_recv_stop(handle: *mut c_void) -> i32;
    pub(crate) fn uv_udp_get_send_queue_size(handle: *const c_void) -> usize;
    pub(crate) fn uv_udp_get_send_queue_count(handle: *const c_void) -> usize;
    pub(crate) fn uv_getnameinfo(
        loop_: *mut c_void,
        req: *mut c_void,
        cb: Option<unsafe extern "C" fn(*mut c_void, i32, *const c_char, *const c_char)>,
        addr: *const c_void,
        flags: i32,
    ) -> i32;
    pub(crate) fn uv_ip4_name(src: *const c_void, dst: *mut c_char, size: usize) -> i32;
    pub(crate) fn uv_ip6_name(src: *const c_void, dst: *mut c_char, size: usize) -> i32;
    pub(crate) fn uv_get_process_title(buffer: *mut c_char, size: usize) -> i32;
    pub(crate) fn uv_set_process_title(title: *const c_char) -> i32;
    pub(crate) fn uv_resident_set_memory(rss: *mut usize) -> i32;
    pub(crate) fn uv_getrusage(rusage: *mut c_void) -> i32;
    pub(crate) fn uv_getrusage_thread(rusage: *mut c_void) -> i32;
    pub(crate) fn uv_loop_configure(loop_: *mut c_void, option: i32, ...) -> i32;
    pub(crate) fn uv_udp_try_send2(
        handle: *mut c_void,
        count: u32,
        bufs: *mut *mut c_void,
        nbufs: *mut u32,
        addrs: *mut *mut c_void,
        flags: u32,
    ) -> i32;
    pub(crate) fn uv_thread_getpriority(tid: usize, priority: *mut i32) -> i32;
    pub(crate) fn uv_thread_setpriority(tid: usize, priority: i32) -> i32;
    pub(crate) fn uv_thread_getaffinity(tid: *mut usize, cpumask: *mut u8, mask_size: usize)
    -> i32;
    pub(crate) fn uv_thread_setaffinity(
        tid: *mut usize,
        cpumask: *mut u8,
        oldmask: *mut u8,
        mask_size: usize,
    ) -> i32;
    pub(crate) fn uv_thread_getcpu() -> i32;
    pub(crate) fn uv_thread_getname(tid: *mut usize, name: *mut c_char, size: usize) -> i32;
    pub(crate) fn uv_thread_setname(name: *const c_char) -> i32;
    pub(crate) fn uv_os_getppid() -> i32;
    pub(crate) fn uv_os_getpriority(pid: i32, priority: *mut i32) -> i32;
    pub(crate) fn uv_os_setpriority(pid: i32, priority: i32) -> i32;
    pub(crate) fn uv_available_parallelism() -> u32;
    pub(crate) fn uv_cpumask_size() -> i32;
    pub(crate) fn uv_os_environ(envitems: *mut *mut c_void, count: *mut i32) -> i32;
    pub(crate) fn uv_os_free_environ(envitems: *mut c_void, count: i32);
    pub(crate) fn uv_loadavg(avg: *mut f64);
    pub(crate) fn uv_if_indextoname(ifindex: u32, buffer: *mut c_char, size: *mut usize) -> i32;
    pub(crate) fn uv_if_indextoiid(ifindex: u32, buffer: *mut c_char, size: *mut usize) -> i32;
    pub(crate) fn uv_get_free_memory() -> u64;
    pub(crate) fn uv_get_constrained_memory() -> u64;
    pub(crate) fn uv_get_available_memory() -> u64;
    pub(crate) fn uv_metrics_info(loop_: *mut c_void, metrics: *mut c_void) -> i32;
    pub(crate) fn uv_metrics_idle_time(loop_: *mut c_void) -> u64;
    pub(crate) fn uv_sem_init(sem: *mut c_void, value: u32) -> i32;
    pub(crate) fn uv_sem_destroy(sem: *mut c_void);
    pub(crate) fn uv_sem_post(sem: *mut c_void);
    pub(crate) fn uv_sem_wait(sem: *mut c_void);
    pub(crate) fn uv_sem_trywait(sem: *mut c_void) -> i32;
    pub(crate) fn uv_socketpair(
        kind: i32,
        protocol: i32,
        socket_vector: *mut i32,
        flags0: i32,
        flags1: i32,
    ) -> i32;
}
