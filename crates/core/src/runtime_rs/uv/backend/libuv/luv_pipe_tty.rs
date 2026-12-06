//! Native pipe and terminal calls for the Lua luv binding.

use crate::ffi::libuv as uv;
use core::ffi::{c_char, c_void};

pub use super::luv_watch::PATH_CAPACITY;

pub const PIPE_NO_TRUNCATE: u32 = 1;
pub const NONBLOCK_PIPE: i32 = 0x40;
pub const READABLE: i32 = 1;
pub const WRITABLE: i32 = 2;

type ConnectCallback = unsafe extern "C-unwind" fn(*mut c_void, i32);

pub use uv::{
    uv_pipe_bind2 as pipe_bind2, uv_pipe_chmod as pipe_chmod,
    uv_pipe_connect_unwind as pipe_connect, uv_pipe_init as pipe_init, uv_pipe_open as pipe_open,
    uv_pipe_pending_count as pipe_pending_count,
    uv_pipe_pending_instances as pipe_pending_instances, uv_pipe_pending_type as pipe_pending_type,
    uv_tty_init as tty_init, uv_tty_set_mode as tty_set_mode,
};

pub unsafe fn pipe_bind(h: *mut c_void, name: *const u8) -> i32 {
    // SAFETY: h is a live UV_NAMED_PIPE handle and name is a NUL-terminated string.
    unsafe { uv::uv_pipe_bind(h, name.cast()) }
}

pub unsafe fn pipe_connect2(
    req: *mut c_void,
    h: *mut c_void,
    name: *const u8,
    len: usize,
    flags: u32,
    callback: ConnectCallback,
) -> i32 {
    // SAFETY: name holds len bytes; the caller anchors the pipe and the request if submission succeeds.
    unsafe { uv::uv_pipe_connect2_unwind(req, h, name.cast(), len, flags, callback) }
}

pub unsafe fn pipe_name(h: *mut c_void, buf: &mut [u8], peer: bool) -> Result<usize, i32> {
    let mut len = buf.len();
    let bytes = buf.as_mut_ptr().cast::<c_char>();
    // SAFETY: h is a live UV_NAMED_PIPE handle and buf provides len writable bytes.
    let status = unsafe {
        if peer {
            uv::uv_pipe_getpeername(h, bytes, &mut len)
        } else {
            uv::uv_pipe_getsockname(h, bytes, &mut len)
        }
    };
    if status < 0 { Err(status) } else { Ok(len) }
}

pub fn pipe_fds(read_flags: i32, write_flags: i32) -> Result<[i32; 2], i32> {
    let mut fds = [-1; 2];
    // SAFETY: fds is writable for two uv_file values; ownership transfers on success.
    let status = unsafe {
        crate::runtime_rs::uv::native::helpers::uv_pipe(fds.as_mut_ptr(), read_flags, write_flags)
    };
    if status < 0 { Err(status) } else { Ok(fds) }
}

pub fn tty_reset_mode() -> i32 {
    // SAFETY: The libuv call takes no pointers or ownership.
    unsafe { uv::uv_tty_reset_mode() }
}

pub unsafe fn tty_winsize(h: *mut c_void) -> Result<(i32, i32), i32> {
    let (mut width, mut height) = (0, 0);
    // SAFETY: h is a live UV_TTY handle; both output pointers are writable.
    let status = unsafe { uv::uv_tty_get_winsize(h, &mut width, &mut height) };
    if status < 0 {
        Err(status)
    } else {
        Ok((width, height))
    }
}

pub fn tty_set_vterm_state(state: i32) {
    // SAFETY: the only caller supplies one of the two uv_tty_vtermstate_t values.
    unsafe { uv::uv_tty_set_vterm_state(state) };
}

pub fn tty_get_vterm_state() -> Result<i32, i32> {
    let mut state = 0;
    // SAFETY: state is writable for the duration of the call.
    let status = unsafe { uv::uv_tty_get_vterm_state(&mut state) };
    if status < 0 { Err(status) } else { Ok(state) }
}
