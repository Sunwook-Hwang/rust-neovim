//! Centralized `libuv` external C bindings.

use core::ffi::c_void;

pub type FsCallback = Option<unsafe extern "C" fn(*mut c_void)>;

#[allow(clashing_extern_declarations, dead_code)]
#[cfg_attr(test, link(name = "uv"))]
unsafe extern "C" {
    pub fn uv_fs_closedir(
        loop_: *mut c_void,
        req: *mut c_void,
        dir: *mut c_void,
        callback: FsCallback,
    ) -> i32;
    pub fn uv_req_get_type(req: *const c_void) -> i32;
    pub fn uv_try_write(stream: *mut c_void, buffers: *const c_void, count: u32) -> i32;
    pub safe fn uv_tty_set_vterm_state(state: i32);
    pub fn uv_tty_get_vterm_state(state: *mut i32) -> i32;
    pub fn uv_fs_access(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        mode: i32,
        callback: FsCallback,
    ) -> i32;
    pub fn uv_fs_copyfile(
        loop_: *mut c_void,
        req: *mut c_void,
        from: *const u8,
        to: *const u8,
        flags: i32,
        callback: FsCallback,
    ) -> i32;
    pub fn uv_fs_fchown(
        loop_: *mut c_void,
        req: *mut c_void,
        fd: i32,
        uid: crate::filesystem::operations::Owner,
        gid: crate::filesystem::operations::Owner,
        callback: FsCallback,
    ) -> i32;
    pub fn uv_fs_fstat(loop_: *mut c_void, req: *mut c_void, fd: i32, callback: FsCallback) -> i32;
    pub fn uv_fs_fsync(loop_: *mut c_void, req: *mut c_void, fd: i32, callback: FsCallback) -> i32;
    pub fn uv_fs_get_path(req: *const c_void) -> *const u8;
    pub fn uv_fs_get_ptr(req: *const c_void) -> *mut c_void;
    pub fn uv_fs_get_statbuf(req: *mut c_void) -> *mut crate::filesystem::Stat;
    pub fn uv_fs_lstat(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        callback: FsCallback,
    ) -> i32;
    pub fn uv_fs_req_cleanup(req: *mut c_void);
    pub fn uv_fs_scandir_next(req: *mut c_void, ent: *mut c_void) -> i32;
    pub fn uv_fs_stat(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        callback: FsCallback,
    ) -> i32;
    pub fn uv_fs_utime(
        loop_: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        atime: f64,
        mtime: f64,
        callback: FsCallback,
    ) -> i32;
    pub fn uv_fileno(handle: *const c_void, fd: *mut c_void) -> i32;
    pub fn uv_pipe_init(loop_: *mut c_void, pipe: *mut c_void, ipc: i32) -> i32;
    pub fn uv_pipe_open(pipe: *mut c_void, fd: i32) -> i32;
    pub fn uv_random(
        loop_: *mut c_void,
        req: *mut c_void,
        buf: *mut c_void,
        buflen: usize,
        flags: u32,
        cb: *mut c_void,
    ) -> i32;
    pub safe fn uv_req_size(kind: i32) -> usize;
    pub fn uv_run(loop_: *mut c_void, mode: i32) -> i32;
    pub fn uv_tty_get_winsize(handle: *mut c_void, width: *mut i32, height: *mut i32) -> i32;
    pub fn uv_tty_init(loop_: *mut c_void, tty: *mut c_void, fd: i32, readable: i32) -> i32;
    pub safe fn uv_tty_reset_mode() -> i32;
    pub fn uv_tty_set_mode(tty: *mut c_void, mode: i32) -> i32;
    pub fn uv_write(
        req: *mut c_void,
        handle: *mut c_void,
        bufs: *const c_void,
        nbufs: u32,
        cb: *const c_void,
    ) -> i32;
    pub fn uv_cpu_info(info: *mut *mut c_void, count: *mut i32) -> i32;
    pub fn uv_free_cpu_info(info: *mut c_void, count: i32);
    pub fn uv_accept(server: *mut c_void, client: *mut c_void) -> i32;
    pub fn uv_async_init(
        loop_: *mut c_void,
        handle: *mut c_void,
        cb: unsafe extern "C" fn(*mut c_void),
    ) -> i32;
    pub fn uv_async_send(handle: *mut c_void) -> i32;
    pub fn uv_close(handle: *mut c_void, cb: Option<unsafe extern "C" fn(*mut c_void)>);
    pub fn uv_freeaddrinfo(ai: *mut c_void);
    pub fn uv_fs_read(
        loop_: *mut c_void,
        req: *mut c_void,
        file: i32,
        bufs: *const c_void,
        nbufs: core::ffi::c_uint,
        offset: i64,
        cb: *const c_void,
    ) -> i32;
    pub fn uv_fs_write(
        loop_: *mut c_void,
        req: *mut c_void,
        file: i32,
        bufs: *const c_void,
        nbufs: core::ffi::c_uint,
        offset: i64,
        cb: *const c_void,
    ) -> i32;
    pub fn uv_getaddrinfo(
        loop_: *mut c_void,
        req: *mut c_void,
        cb: *const c_void,
        node: *const u8,
        service: *const u8,
        hints: *const c_void,
    ) -> i32;
    pub safe fn uv_handle_size(kind: i32) -> usize;
    pub fn uv_idle_init(loop_: *mut c_void, handle: *mut c_void) -> i32;
    pub fn uv_idle_start(idle: *mut c_void, cb: unsafe extern "C" fn(*mut c_void)) -> i32;
    pub fn uv_idle_stop(idle: *mut c_void) -> i32;
    pub fn uv_is_closing(handle: *const c_void) -> i32;
    pub fn uv_listen(
        stream: *mut c_void,
        backlog: i32,
        cb: unsafe extern "C" fn(*mut c_void, i32),
    ) -> i32;
    pub fn uv_loop_close(loop_: *mut c_void) -> i32;
    pub fn uv_loop_init(loop_: *mut c_void) -> i32;
    pub safe fn uv_loop_size() -> usize;
    pub fn uv_pipe_bind2(handle: *mut c_void, name: *const u8, namelen: usize, flags: u32) -> i32;
    pub fn uv_pipe_connect(
        req: *mut c_void,
        handle: *mut c_void,
        name: *const u8,
        cb: unsafe extern "C" fn(*mut c_void, i32),
    );
    pub fn uv_read_start(
        stream: *mut c_void,
        alloc_cb: unsafe extern "C" fn(*mut c_void, usize, *mut c_void),
        read_cb: unsafe extern "C" fn(*mut c_void, isize, *const c_void),
    ) -> i32;
    pub fn uv_read_stop(stream: *mut c_void) -> i32;
    pub fn uv_recv_buffer_size(handle: *mut c_void, value: *mut i32) -> i32;
    pub fn uv_signal_init(loop_: *mut c_void, handle: *mut c_void) -> i32;
    pub fn uv_signal_start(
        handle: *mut c_void,
        cb: unsafe extern "C" fn(*mut c_void, i32),
        signum: i32,
    ) -> i32;
    pub fn uv_signal_stop(handle: *mut c_void) -> i32;
    pub fn uv_process_get_pid(handle: *const c_void) -> i32;
    pub fn uv_spawn(loop_: *mut c_void, handle: *mut c_void, options: *const c_void) -> i32;
    pub fn uv_stop(loop_: *mut c_void);
    pub fn uv_stream_get_write_queue_size(handle: *const c_void) -> usize;
    pub fn uv_stream_set_blocking(handle: *mut c_void, blocking: i32) -> i32;
    pub fn uv_tcp_bind(handle: *mut c_void, addr: *const c_void, flags: u32) -> i32;
    pub fn uv_tcp_connect(
        req: *mut c_void,
        handle: *mut c_void,
        addr: *const c_void,
        cb: unsafe extern "C" fn(*mut c_void, i32),
    ) -> i32;
    pub fn uv_tcp_getsockname(
        handle: *mut c_void,
        name: *mut c_void,
        namelen: *mut core::ffi::c_int,
    ) -> i32;
    pub fn uv_tcp_init(loop_: *mut c_void, handle: *mut c_void) -> i32;
    pub fn uv_tcp_nodelay(handle: *mut c_void, enable: i32) -> i32;
    pub fn uv_timer_init(loop_: *mut c_void, handle: *mut c_void) -> i32;
    pub fn uv_timer_start(
        handle: *mut c_void,
        cb: unsafe extern "C" fn(*mut c_void),
        timeout: u64,
        repeat: u64,
    ) -> i32;
    pub fn uv_timer_stop(handle: *mut c_void) -> i32;
    pub fn uv_unref(handle: *mut c_void);
    pub fn uv_walk(
        loop_: *mut c_void,
        cb: unsafe extern "C" fn(*mut c_void, *mut c_void),
        arg: *mut c_void,
    );
    pub fn uv_fs_open(
        l: *mut c_void,
        req: *mut c_void,
        path: *const u8,
        flags: i32,
        mode: i32,
        cb: FsCallback,
    ) -> i32;
    pub fn uv_fs_close(l: *mut c_void, req: *mut c_void, fd: i32, cb: FsCallback) -> i32;

    // Clock and diagnostics helpers used by `logging` and `matches`.
    pub fn uv_print_all_handles(loop_: *mut c_void, stream: *mut c_void);
    pub fn uv_now(loop_state: *const c_void) -> u64;
    pub fn uv_timer_get_due_in(timer: *mut c_void) -> u64;
    pub fn uv_handle_get_data(handle: *mut c_void) -> *mut c_void;
    #[cfg(windows)]
    pub fn uv_thread_create(
        thread: *mut *mut c_void,
        run: unsafe extern "C" fn(*mut c_void),
        arg: *mut c_void,
    ) -> i32;
    #[cfg(windows)]
    pub fn uv_thread_detach(thread: *mut *mut c_void) -> i32;

    pub fn uv_interface_addresses(addresses: *mut *mut c_void, count: *mut i32) -> i32;
    pub fn uv_free_interface_addresses(addresses: *mut c_void, count: i32);

    pub fn uv_fs_get_type(req: *const c_void) -> i32;
    pub fn uv_fs_get_result(req: *const c_void) -> isize;
    pub fn uv_queue_work(
        loop_: *mut c_void,
        request: *mut c_void,
        work: unsafe extern "C" fn(*mut c_void),
        after: unsafe extern "C" fn(*mut c_void, i32),
    ) -> i32;
    pub fn uv_handle_set_data(handle: *mut c_void, data: *mut c_void);
    pub fn uv_handle_get_type(handle: *const c_void) -> i32;
    pub fn uv_req_set_data(req: *mut c_void, data: *mut c_void);
    pub fn uv_req_get_data(req: *const c_void) -> *mut c_void;

    // f1 luv->Rust: timer/idle/check/prepare/tcp/udp/dns/poll/loop/metrics/sem/misc
    pub fn uv_update_time(loop_: *mut c_void);
    pub fn uv_backend_fd(loop_: *const c_void) -> i32;
    pub fn uv_backend_timeout(loop_: *const c_void) -> i32;
    pub fn uv_print_active_handles(loop_: *mut c_void, stream: *mut c_void);
    pub fn uv_loop_configure(loop_: *mut c_void, option: i32, ...) -> i32;
    pub fn uv_metrics_info(loop_: *mut c_void, metrics: *mut c_void) -> i32;
}

pub use crate::runtime_rs::uv::native::{dl::*, error::*, ip::*, os::*};
