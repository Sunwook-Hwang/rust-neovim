//! Centralized `libuv` external C bindings.

use core::ffi::{c_char, c_void};

pub(crate) type FsCallback = Option<unsafe extern "C" fn(*mut c_void)>;

#[allow(clashing_extern_declarations, dead_code)]
#[cfg_attr(test, link(name = "uv"))]
unsafe extern "C" {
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
}

// Clock and diagnostics helpers used by `logging` and `matches` (`uv_timeval64_t` is passed
// untyped).
unsafe extern "C" {
    pub(crate) fn uv_gettimeofday(tv: *mut c_void) -> i32;
    pub(crate) fn uv_print_all_handles(loop_: *mut c_void, stream: *mut c_void);
    pub(crate) fn uv_hrtime() -> u64;
    pub(crate) fn uv_now(loop_state: *const c_void) -> u64;
    pub(crate) fn uv_clock_gettime(id: i32, time: *mut c_void) -> i32;
    pub(crate) fn uv_get_total_memory() -> u64;
    pub(crate) fn uv_timer_get_due_in(timer: *mut c_void) -> u64;
    pub(crate) fn uv_handle_get_data(handle: *mut c_void) -> *mut c_void;
    #[cfg(windows)]
    pub(crate) fn uv_tty_set_vterm_state(state: i32);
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
}
