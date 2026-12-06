//! Compatibility operations for libuv objects embedded in editor C-layout owners.
//!
//! New handles use the typed registry. These calls borrow an existing editor object or
//! a caller-owned scratch loop, so none of them acquires ownership of native storage.

use super::ffi;
use core::ffi::c_void;
use reovim_base::typed_refs::TypedRef;

/// Marker tag for raw `uv_loop_t` pointers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UvLoopTag;

/// Zero-overhead typed non-null handle to a live `uv_loop_t`.
pub type UvLoopRef = TypedRef<UvLoopTag>;

/// Marker tag for raw `uv_handle_t` pointers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UvHandleTag;

/// Zero-overhead typed non-null handle to a live `uv_handle_t`.
pub type UvHandleRef = TypedRef<UvHandleTag>;

mod callbacks;
pub use callbacks::*;

mod io;
pub use io::*;
mod process;
pub use process::{process_env, process_slot, spawn, stdio};

// Loop and wakeup.

pub use ffi::{
    uv_accept as accept_stream, uv_async_init as init_wakeup, uv_async_send as wake_loop,
    uv_close as close_handle, uv_freeaddrinfo as free_addresses, uv_handle_get_data as handle_data,
    uv_idle_init as init_idle, uv_idle_start as start_idle, uv_idle_stop as stop_idle,
    uv_is_closing as handle_is_closing, uv_listen as listen_stream, uv_loop_close as close_loop,
    uv_loop_init as init_loop, uv_pipe_bind2 as bind_pipe, uv_pipe_connect as connect_pipe,
    uv_pipe_init as init_pipe, uv_pipe_open as open_pipe, uv_read_start as start_read,
    uv_read_stop as stop_read, uv_recv_buffer_size as receive_buffer_size, uv_run as run_loop,
    uv_signal_init as init_signal, uv_signal_start as start_signal, uv_signal_stop as stop_signal,
    uv_spawn as spawn_process, uv_stop as stop_loop,
    uv_stream_get_write_queue_size as pending_write_bytes, uv_tcp_bind as bind_tcp,
    uv_tcp_connect as connect_tcp, uv_tcp_init as init_tcp, uv_tcp_nodelay as set_tcp_nodelay,
    uv_timer_get_due_in as timer_due_in, uv_timer_init as init_timer,
    uv_timer_start as start_timer, uv_timer_stop as stop_timer, uv_tty_get_winsize as tty_size,
    uv_tty_init as init_tty, uv_tty_set_mode as set_tty_mode, uv_unref as unref_handle,
    uv_walk as walk_handles,
};

#[cfg(windows)]
pub use ffi::{uv_thread_create as create_thread, uv_thread_detach as detach_thread};

pub use crate::runtime_rs::uv::native::helpers::{
    uv_disable_stdio_inheritance as disable_stdio_inheritance, uv_guess_handle as guess_handle,
    uv_pipe as make_pipe,
};

use ffi::{
    uv_getaddrinfo as lookup_native_addresses, uv_stream_set_blocking as set_stream_blocking,
    uv_tcp_getsockname as tcp_socket_name, uv_write as write_native_buffers,
};

fn loop_size() -> usize {
    // SAFETY: libuv accepts scalar inputs here and does not dereference caller pointers.
    unsafe { ffi::uv_loop_size() }
}

fn handle_size(kind: i32) -> usize {
    // SAFETY: libuv accepts scalar inputs here and does not dereference caller pointers.
    unsafe { ffi::uv_handle_size(kind) }
}

fn request_size(kind: i32) -> usize {
    // SAFETY: libuv accepts scalar inputs here and does not dereference caller pointers.
    unsafe { ffi::uv_req_size(kind) }
}

pub fn reset_tty_mode() -> i32 {
    // SAFETY: libuv accepts scalar inputs here and does not dereference caller pointers.
    unsafe { ffi::uv_tty_reset_mode() }
}

#[cfg(windows)]
pub fn set_tty_vterm_state(state: i32) {
    // SAFETY: libuv accepts scalar inputs here and does not dereference caller pointers.
    unsafe { ffi::uv_tty_set_vterm_state(state) }
}

/// # Safety
/// `owner` points to a live editor Loop (not to a standalone scratch loop).
pub unsafe fn raw_loop(owner: *mut c_void) -> *mut c_void {
    // SAFETY: uv_loop_t is the first field of the editor's Loop.
    unsafe { owner.byte_add(0) }
}

/// # Safety
/// `loop_` is a valid native loop and `stream` is a writable FILE.
pub unsafe extern "C" fn print_all_handles(loop_: *mut c_void, stream: *mut c_void) {
    // SAFETY: Both parameters use the C layout and lifetime specified above.
    unsafe { ffi::uv_print_all_handles(loop_, stream) };
}

pub unsafe fn set_loop_owner_ref(loop_: UvLoopRef, owner: *mut c_void) {
    // SAFETY: `loop_` is a live `uv_loop_t`; `uv_loop_t.data` is its first field.
    unsafe { loop_.as_ptr().cast::<*mut c_void>().write(owner) };
}

pub unsafe fn set_loop_owner(loop_: *mut c_void, owner: *mut c_void) {
    // SAFETY: The caller provides a non-null native loop.
    unsafe { set_loop_owner_ref(UvLoopRef::from_raw_unchecked(loop_), owner) };
}

pub unsafe fn handle_loop_ref(handle: UvHandleRef) -> *mut c_void {
    // SAFETY: `handle` is an initialized `uv_handle_t` whose `loop` pointer follows `data`.
    unsafe { handle.as_ptr().byte_add(8).cast::<*mut c_void>().read() }
}

pub unsafe fn handle_loop(handle: *mut c_void) -> *mut c_void {
    // SAFETY: The caller provides a non-null initialized handle.
    unsafe { handle_loop_ref(UvHandleRef::from_raw_unchecked(handle)) }
}

pub unsafe fn handle_loop_owner(handle: *mut c_void) -> *mut c_void {
    // SAFETY: An initialized handle's loop is live, and data stores its editor Loop owner.
    unsafe { handle_loop(handle).cast::<*mut c_void>().read() }
}

pub unsafe fn set_handle_data_ref(handle: UvHandleRef, data: *mut c_void) {
    // SAFETY: `handle` is a live `uv_handle_t`; its first field is `data`.
    unsafe { handle.as_ptr().cast::<*mut c_void>().write(data) };
}

pub unsafe fn set_handle_data(handle: *mut c_void, data: *mut c_void) {
    // SAFETY: The caller provides a non-null native handle storage slot.
    unsafe { set_handle_data_ref(UvHandleRef::from_raw_unchecked(handle), data) };
}

pub unsafe fn signal_number(handle: *mut c_void) -> i32 {
    // SAFETY: The caller provides the backend's inline uv_signal_t.
    unsafe { handle.byte_add(104).cast::<i32>().read() }
}

pub unsafe fn request_data(request: *mut c_void) -> *mut c_void {
    // SAFETY: The caller provides a native request with an initialized leading data field.
    unsafe { request.cast::<*mut c_void>().read() }
}

pub unsafe fn set_request_data(request: *mut c_void, data: *mut c_void) {
    // SAFETY: The caller provides native request storage; data is its first field.
    unsafe { request.cast::<*mut c_void>().write(data) };
}

pub unsafe fn connect_stream(request: *mut c_void) -> *mut c_void {
    // SAFETY: The caller provides a completed native connect request.
    unsafe { request.byte_add(72).cast::<*mut c_void>().read() }
}

pub unsafe fn handle_kind_ref(handle: UvHandleRef) -> i32 {
    // SAFETY: `handle` is an initialized `uv_handle_t` with `type` at offset 16.
    unsafe { handle.as_ptr().byte_add(16).cast::<i32>().read() }
}

pub unsafe fn handle_kind(handle: *mut c_void) -> i32 {
    // SAFETY: The caller provides a non-null initialized native handle.
    unsafe { handle_kind_ref(UvHandleRef::from_raw_unchecked(handle)) }
}

fn scratch_words(bytes: usize) -> usize {
    bytes.div_ceil(core::mem::size_of::<u128>()).max(1)
}

pub fn with_connect_request<T>(run: impl FnOnce(*mut c_void) -> T) -> T {
    const CONNECT_REQUEST: i32 = 2;
    let mut request = vec![0u128; scratch_words(request_size(CONNECT_REQUEST))];
    run(request.as_mut_ptr().cast())
}

unsafe fn set_blocking_with_scratch(
    fd: i32,
    blocking: bool,
    loop_: UvLoopRef,
    pipe: UvHandleRef,
) -> i32 {
    const RUN_NOWAIT: i32 = 2;
    let loop_ptr = loop_.as_ptr();
    let pipe_ptr = pipe.as_ptr();
    // SAFETY: The caller provides writable native loop and pipe storage. This function
    // initializes and closes both before the caller can release the storage.
    unsafe {
        init_loop(loop_ptr);
        init_pipe(loop_ptr, pipe_ptr, 0);
        open_pipe(pipe_ptr, fd);
        let result = set_stream_blocking(pipe_ptr, i32::from(blocking));
        close_handle(pipe_ptr, None);
        run_loop(loop_ptr, RUN_NOWAIT);
        close_loop(loop_ptr);
        result
    }
}

pub unsafe fn set_blocking(fd: i32, blocking: bool) -> i32 {
    const PIPE_HANDLE: i32 = 7;
    let mut loop_storage = vec![0u128; scratch_words(loop_size())];
    let mut pipe_storage = vec![0u128; scratch_words(handle_size(PIPE_HANDLE))];
    // SAFETY: Buffer sizes come from libuv and u128 supplies native alignment; vec pointers are non-null.
    unsafe {
        set_blocking_with_scratch(
            fd,
            blocking,
            UvLoopRef::from_raw_unchecked(loop_storage.as_mut_ptr().cast()),
            UvHandleRef::from_raw_unchecked(pipe_storage.as_mut_ptr().cast()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{UvHandleRef, UvLoopRef, scratch_words};

    #[test]
    fn scratch_words_rounds_up_to_16_byte_alignment() {
        assert_eq!(scratch_words(0), 1);
        assert_eq!(scratch_words(1), 1);
        assert_eq!(scratch_words(16), 1);
        assert_eq!(scratch_words(17), 2);
        assert_eq!(scratch_words(1024), 64);
    }

    #[test]
    fn typed_uv_refs_reject_null_and_preserve_pointer_size() {
        assert_eq!(
            core::mem::size_of::<Option<UvLoopRef>>(),
            core::mem::size_of::<*mut core::ffi::c_void>()
        );
        assert_eq!(
            core::mem::size_of::<Option<UvHandleRef>>(),
            core::mem::size_of::<*mut core::ffi::c_void>()
        );
        assert!(UvLoopRef::from_raw(core::ptr::null_mut()).is_none());
        assert!(UvHandleRef::from_raw(core::ptr::null_mut()).is_none());
    }
}
