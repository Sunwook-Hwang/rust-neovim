//! Compatibility operations for libuv objects embedded in editor C-layout owners.
//!
//! New handles use the typed registry. These calls borrow an existing editor object or
//! a caller-owned scratch loop, so none of them acquires ownership of native storage.

use super::ffi;
use core::ffi::c_void;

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
    uv_handle_get_type as handle_kind, uv_handle_set_data as set_handle_data,
    uv_idle_init as init_idle, uv_idle_start as start_idle, uv_idle_stop as stop_idle,
    uv_is_closing as handle_is_closing, uv_listen as listen_stream, uv_loop_close as close_loop,
    uv_loop_init as init_loop, uv_pipe_bind2 as bind_pipe, uv_pipe_connect as connect_pipe,
    uv_pipe_init as init_pipe, uv_pipe_open as open_pipe,
    uv_print_all_handles as print_all_handles, uv_read_start as start_read,
    uv_read_stop as stop_read, uv_recv_buffer_size as receive_buffer_size,
    uv_req_get_data as request_data, uv_req_set_data as set_request_data, uv_run as run_loop,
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

/// The `uv_loop_t` of an editor Loop: its first field, so the same address.
pub fn raw_loop(owner: *mut c_void) -> *mut c_void {
    owner
}

pub unsafe fn set_loop_owner(loop_: *mut c_void, owner: *mut c_void) {
    // SAFETY: The caller provides a live `uv_loop_t`; `uv_loop_t.data` is its first field.
    unsafe { loop_.cast::<*mut c_void>().write(owner) };
}

pub unsafe fn handle_loop(handle: *mut c_void) -> *mut c_void {
    // SAFETY: The caller provides an initialized `uv_handle_t` whose `loop` pointer follows `data`.
    unsafe { handle.byte_add(8).cast::<*mut c_void>().read() }
}

pub unsafe fn handle_loop_owner(handle: *mut c_void) -> *mut c_void {
    // SAFETY: An initialized handle's loop is live, and data stores its editor Loop owner.
    unsafe { handle_loop(handle).cast::<*mut c_void>().read() }
}

pub unsafe fn signal_number(handle: *mut c_void) -> i32 {
    // SAFETY: The caller provides the backend's inline uv_signal_t.
    unsafe { handle.byte_add(104).cast::<i32>().read() }
}

pub unsafe fn connect_stream(request: *mut c_void) -> *mut c_void {
    // SAFETY: The caller provides a completed native connect request.
    unsafe { request.byte_add(72).cast::<*mut c_void>().read() }
}

fn scratch_words(bytes: usize) -> usize {
    bytes.div_ceil(core::mem::size_of::<u128>()).max(1)
}

pub fn with_connect_request<T>(run: impl FnOnce(*mut c_void) -> T) -> T {
    const CONNECT_REQUEST: i32 = 2;
    let mut request = vec![0u128; scratch_words(request_size(CONNECT_REQUEST))];
    run(request.as_mut_ptr().cast())
}

pub unsafe fn set_blocking(fd: i32, blocking: bool) -> i32 {
    const PIPE_HANDLE: i32 = 7;
    const RUN_NOWAIT: i32 = 2;
    let mut loop_storage = vec![0u128; scratch_words(loop_size())];
    let mut pipe_storage = vec![0u128; scratch_words(handle_size(PIPE_HANDLE))];
    let loop_ptr = loop_storage.as_mut_ptr().cast();
    let pipe_ptr = pipe_storage.as_mut_ptr().cast();
    // SAFETY: Buffer sizes come from libuv and u128 supplies native alignment. Both loop and
    // pipe are initialized and closed before the backing Vecs are dropped.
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
