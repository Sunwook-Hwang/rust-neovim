//! Compatibility operations for libuv objects embedded in editor C-layout owners.
//!
//! New handles use the typed registry. These calls borrow an existing editor object or
//! a caller-owned scratch loop, so none of them acquires ownership of native storage.

use super::ffi;
use core::ffi::c_void;

mod callbacks;
pub(crate) use callbacks::*;

mod io;
pub(crate) use io::*;
mod process;
pub(crate) use process::{process_env, process_slot, spawn, stdio};

// Loop and wakeup.

pub(crate) unsafe fn close_loop(loop_: *mut c_void) -> i32 {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_loop_close(loop_) }
}

pub(crate) unsafe fn init_loop(loop_: *mut c_void) -> i32 {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_loop_init(loop_) }
}

fn loop_size() -> usize {
    // SAFETY: libuv accepts scalar inputs here and does not dereference caller pointers.
    unsafe { ffi::uv_loop_size() }
}

pub(crate) unsafe fn run_loop(loop_: *mut c_void, mode: i32) -> i32 {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_run(loop_, mode) }
}

pub(crate) unsafe fn stop_loop(loop_: *mut c_void) {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_stop(loop_) }
}

pub(crate) unsafe fn init_wakeup(
    loop_: *mut c_void,
    handle: *mut c_void,
    cb: unsafe extern "C" fn(*mut c_void),
) -> i32 {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_async_init(loop_, handle, cb) }
}

pub(crate) unsafe fn wake_loop(handle: *mut c_void) -> i32 {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_async_send(handle) }
}

pub(crate) unsafe fn walk_handles(
    loop_: *mut c_void,
    cb: unsafe extern "C" fn(*mut c_void, *mut c_void),
    arg: *mut c_void,
) {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_walk(loop_, cb, arg) }
}

// Inline handle lifetime and dispatch.

pub(crate) unsafe fn close_handle(
    handle: *mut c_void,
    cb: Option<unsafe extern "C" fn(*mut c_void)>,
) {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_close(handle, cb) }
}

pub(crate) unsafe fn handle_data(handle: *mut c_void) -> *mut c_void {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_handle_get_data(handle) }
}

pub(crate) unsafe fn handle_is_closing(handle: *const c_void) -> i32 {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_is_closing(handle) }
}

fn handle_size(kind: i32) -> usize {
    // SAFETY: libuv accepts scalar inputs here and does not dereference caller pointers.
    unsafe { ffi::uv_handle_size(kind) }
}

pub(crate) unsafe fn unref_handle(handle: *mut c_void) {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_unref(handle) }
}

pub(crate) unsafe fn init_timer(loop_: *mut c_void, handle: *mut c_void) -> i32 {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_timer_init(loop_, handle) }
}

pub(crate) unsafe fn start_timer(
    handle: *mut c_void,
    cb: unsafe extern "C" fn(*mut c_void),
    timeout: u64,
    repeat: u64,
) -> i32 {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_timer_start(handle, cb, timeout, repeat) }
}

pub(crate) unsafe fn stop_timer(handle: *mut c_void) -> i32 {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_timer_stop(handle) }
}

pub(crate) unsafe fn timer_due_in(timer: *mut c_void) -> u64 {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_timer_get_due_in(timer) }
}

pub(crate) unsafe fn init_signal(loop_: *mut c_void, handle: *mut c_void) -> i32 {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_signal_init(loop_, handle) }
}

pub(crate) unsafe fn start_signal(
    handle: *mut c_void,
    cb: unsafe extern "C" fn(*mut c_void, i32),
    signum: i32,
) -> i32 {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_signal_start(handle, cb, signum) }
}

pub(crate) unsafe fn stop_signal(handle: *mut c_void) -> i32 {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_signal_stop(handle) }
}

// Streams and sockets.

pub(crate) unsafe fn accept_stream(server: *mut c_void, client: *mut c_void) -> i32 {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_accept(server, client) }
}

pub(crate) unsafe fn bind_tcp(handle: *mut c_void, addr: *const c_void, flags: u32) -> i32 {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_tcp_bind(handle, addr, flags) }
}

pub(crate) unsafe fn connect_tcp(
    req: *mut c_void,
    handle: *mut c_void,
    addr: *const c_void,
    cb: unsafe extern "C" fn(*mut c_void, i32),
) -> i32 {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_tcp_connect(req, handle, addr, cb) }
}

pub(crate) unsafe fn free_addresses(ai: *mut c_void) {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_freeaddrinfo(ai) }
}

unsafe fn lookup_native_addresses(
    loop_: *mut c_void,
    req: *mut c_void,
    cb: *const c_void,
    node: *const u8,
    service: *const u8,
    hints: *const c_void,
) -> i32 {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_getaddrinfo(loop_, req, cb, node, service, hints) }
}

pub(crate) unsafe fn listen_stream(
    stream: *mut c_void,
    backlog: i32,
    cb: unsafe extern "C" fn(*mut c_void, i32),
) -> i32 {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_listen(stream, backlog, cb) }
}

unsafe fn tcp_socket_name(
    handle: *mut c_void,
    name: *mut c_void,
    namelen: *mut core::ffi::c_int,
) -> i32 {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_tcp_getsockname(handle, name, namelen) }
}

pub(crate) unsafe fn init_tcp(loop_: *mut c_void, handle: *mut c_void) -> i32 {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_tcp_init(loop_, handle) }
}

pub(crate) unsafe fn set_tcp_nodelay(handle: *mut c_void, enable: i32) -> i32 {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_tcp_nodelay(handle, enable) }
}

pub(crate) unsafe fn init_idle(loop_: *mut c_void, handle: *mut c_void) -> i32 {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_idle_init(loop_, handle) }
}

pub(crate) unsafe fn start_idle(idle: *mut c_void, cb: unsafe extern "C" fn(*mut c_void)) -> i32 {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_idle_start(idle, cb) }
}

pub(crate) unsafe fn stop_idle(idle: *mut c_void) -> i32 {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_idle_stop(idle) }
}

pub(crate) unsafe fn init_pipe(loop_: *mut c_void, pipe: *mut c_void, ipc: i32) -> i32 {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_pipe_init(loop_, pipe, ipc) }
}

pub(crate) unsafe fn open_pipe(pipe: *mut c_void, fd: i32) -> i32 {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_pipe_open(pipe, fd) }
}

pub(crate) unsafe fn make_pipe(fds: *mut i32, read_flags: i32, write_flags: i32) -> i32 {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_pipe(fds, read_flags, write_flags) }
}

pub(crate) unsafe fn bind_pipe(
    handle: *mut c_void,
    name: *const u8,
    namelen: usize,
    flags: u32,
) -> i32 {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_pipe_bind2(handle, name, namelen, flags) }
}

pub(crate) unsafe fn connect_pipe(
    req: *mut c_void,
    handle: *mut c_void,
    name: *const u8,
    cb: unsafe extern "C" fn(*mut c_void, i32),
) {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_pipe_connect(req, handle, name, cb) }
}

pub(crate) fn guess_handle(fd: i32) -> i32 {
    // SAFETY: libuv accepts scalar inputs here and does not dereference caller pointers.
    unsafe { ffi::uv_guess_handle(fd) }
}

fn request_size(kind: i32) -> usize {
    // SAFETY: libuv accepts scalar inputs here and does not dereference caller pointers.
    unsafe { ffi::uv_req_size(kind) }
}

pub(crate) unsafe fn receive_buffer_size(handle: *mut c_void, value: *mut i32) -> i32 {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_recv_buffer_size(handle, value) }
}

pub(crate) unsafe fn pending_write_bytes(handle: *const c_void) -> usize {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_stream_get_write_queue_size(handle) }
}

unsafe fn set_stream_blocking(handle: *mut c_void, blocking: i32) -> i32 {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_stream_set_blocking(handle, blocking) }
}

pub(crate) unsafe fn start_read(
    stream: *mut c_void,
    alloc_cb: unsafe extern "C" fn(*mut c_void, usize, *mut c_void),
    read_cb: unsafe extern "C" fn(*mut c_void, isize, *const c_void),
) -> i32 {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_read_start(stream, alloc_cb, read_cb) }
}

pub(crate) unsafe fn stop_read(stream: *mut c_void) -> i32 {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_read_stop(stream) }
}

unsafe fn write_native_buffers(
    req: *mut c_void,
    handle: *mut c_void,
    bufs: *const c_void,
    nbufs: u32,
    cb: *const c_void,
) -> i32 {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_write(req, handle, bufs, nbufs, cb) }
}

// TTY and process.

pub(crate) unsafe fn tty_size(handle: *mut c_void, width: *mut i32, height: *mut i32) -> i32 {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_tty_get_winsize(handle, width, height) }
}

pub(crate) unsafe fn init_tty(loop_: *mut c_void, tty: *mut c_void, fd: i32, readable: i32) -> i32 {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_tty_init(loop_, tty, fd, readable) }
}

pub(crate) fn reset_tty_mode() -> i32 {
    // SAFETY: libuv accepts scalar inputs here and does not dereference caller pointers.
    unsafe { ffi::uv_tty_reset_mode() }
}

pub(crate) unsafe fn set_tty_mode(tty: *mut c_void, mode: i32) -> i32 {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_tty_set_mode(tty, mode) }
}

#[cfg(windows)]
pub(crate) fn set_tty_vterm_state(state: i32) {
    // SAFETY: libuv accepts scalar inputs here and does not dereference caller pointers.
    unsafe { ffi::uv_tty_set_vterm_state(state) }
}

pub(crate) fn disable_stdio_inheritance() {
    // SAFETY: libuv accepts scalar inputs here and does not dereference caller pointers.
    unsafe { ffi::uv_disable_stdio_inheritance() }
}

pub(crate) unsafe fn spawn_process(
    loop_: *mut c_void,
    handle: *mut c_void,
    options: *const c_void,
) -> i32 {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_spawn(loop_, handle, options) }
}

#[cfg(windows)]
pub(crate) unsafe fn create_thread(
    thread: *mut *mut c_void,
    run: unsafe extern "C" fn(*mut c_void),
    arg: *mut c_void,
) -> i32 {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_thread_create(thread, run, arg) }
}

#[cfg(windows)]
pub(crate) unsafe fn detach_thread(thread: *mut *mut c_void) -> i32 {
    // SAFETY: The caller upholds the native layout and lifetime contract.
    unsafe { ffi::uv_thread_detach(thread) }
}

/// # Safety
/// `owner` points to a live editor Loop (not to a standalone scratch loop).
pub(crate) unsafe fn raw_loop(owner: *mut c_void) -> *mut c_void {
    // SAFETY: uv_loop_t is the first field of the editor's Loop.
    unsafe { owner.byte_add(0) }
}

/// # Safety
/// `loop_` is a valid native loop and `stream` is a writable FILE.
pub(crate) unsafe extern "C" fn print_all_handles(loop_: *mut c_void, stream: *mut c_void) {
    // SAFETY: Both parameters use the C layout and lifetime specified above.
    unsafe { ffi::uv_print_all_handles(loop_, stream) };
}

pub(crate) unsafe fn set_loop_owner(loop_: *mut c_void, owner: *mut c_void) {
    // SAFETY: The caller provides a native loop. uv_loop_t.data is its first field.
    unsafe { loop_.cast::<*mut c_void>().write(owner) };
}

pub(crate) unsafe fn handle_loop(handle: *mut c_void) -> *mut c_void {
    // SAFETY: The caller provides an initialized handle whose loop pointer follows data.
    unsafe { handle.byte_add(8).cast::<*mut c_void>().read() }
}

pub(crate) unsafe fn handle_loop_owner(handle: *mut c_void) -> *mut c_void {
    // SAFETY: An initialized handle's loop is live, and data stores its editor Loop owner.
    unsafe { handle_loop(handle).cast::<*mut c_void>().read() }
}

pub(crate) unsafe fn set_handle_data(handle: *mut c_void, data: *mut c_void) {
    // SAFETY: The caller provides a native handle storage slot. Its first field is data.
    unsafe { handle.cast::<*mut c_void>().write(data) };
}

pub(crate) unsafe fn signal_number(handle: *mut c_void) -> i32 {
    // SAFETY: The caller provides the backend's inline uv_signal_t.
    unsafe { handle.byte_add(104).cast::<i32>().read() }
}

pub(crate) unsafe fn request_data(request: *mut c_void) -> *mut c_void {
    // SAFETY: The caller provides a native request with an initialized leading data field.
    unsafe { request.cast::<*mut c_void>().read() }
}

pub(crate) unsafe fn set_request_data(request: *mut c_void, data: *mut c_void) {
    // SAFETY: The caller provides native request storage; data is its first field.
    unsafe { request.cast::<*mut c_void>().write(data) };
}

pub(crate) unsafe fn connect_stream(request: *mut c_void) -> *mut c_void {
    // SAFETY: The caller provides a completed native connect request.
    unsafe { request.byte_add(72).cast::<*mut c_void>().read() }
}

pub(crate) unsafe fn handle_kind(handle: *mut c_void) -> i32 {
    // SAFETY: The caller provides an initialized native handle.
    unsafe { handle.byte_add(16).cast::<i32>().read() }
}

fn scratch_words(bytes: usize) -> usize {
    bytes.div_ceil(core::mem::size_of::<u128>()).max(1)
}

pub(crate) fn with_connect_request<T>(run: impl FnOnce(*mut c_void) -> T) -> T {
    const CONNECT_REQUEST: i32 = 2;
    let mut request = vec![0u128; scratch_words(request_size(CONNECT_REQUEST))];
    run(request.as_mut_ptr().cast())
}

unsafe fn set_blocking_with_scratch(
    fd: i32,
    blocking: bool,
    loop_: *mut c_void,
    pipe: *mut c_void,
) -> i32 {
    const RUN_NOWAIT: i32 = 2;
    // SAFETY: The caller provides writable native loop and pipe storage. This function
    // initializes and closes both before the caller can release the storage.
    unsafe {
        init_loop(loop_);
        init_pipe(loop_, pipe, 0);
        open_pipe(pipe, fd);
        let result = set_stream_blocking(pipe, i32::from(blocking));
        close_handle(pipe, None);
        run_loop(loop_, RUN_NOWAIT);
        close_loop(loop_);
        result
    }
}

pub(crate) unsafe fn set_blocking(fd: i32, blocking: bool) -> i32 {
    const PIPE_HANDLE: i32 = 7;
    let mut loop_storage = vec![0u128; scratch_words(loop_size())];
    let mut pipe_storage = vec![0u128; scratch_words(handle_size(PIPE_HANDLE))];
    // SAFETY: Buffer sizes come from libuv and u128 supplies native alignment.
    unsafe {
        set_blocking_with_scratch(
            fd,
            blocking,
            loop_storage.as_mut_ptr().cast(),
            pipe_storage.as_mut_ptr().cast(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::scratch_words;

    #[test]
    fn scratch_words_rounds_up_to_16_byte_alignment() {
        assert_eq!(scratch_words(0), 1);
        assert_eq!(scratch_words(1), 1);
        assert_eq!(scratch_words(16), 1);
        assert_eq!(scratch_words(17), 2);
        assert_eq!(scratch_words(1024), 64);
    }
}
