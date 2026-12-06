//! Handle operations on the loop selected by the Lua luv context.

use crate::ffi::libuv as uv;
use core::ffi::c_void;

pub use super::legacy::{handle_data, handle_is_closing, set_handle_data, unref_handle};
pub use uv::{
    uv_handle_get_type as kind, uv_has_ref as has_ref, uv_is_active as is_active, uv_ref as add_ref,
};

pub fn handle_size(kind: i32) -> usize {
    // SAFETY: the libuv query takes only a scalar handle type.
    unsafe { uv::uv_handle_size(kind) }
}

pub fn kind_name(kind: i32) -> *const u8 {
    crate::runtime_rs::uv::native::helpers::uv_handle_type_name(kind)
}

pub unsafe fn close(h: *mut c_void, cb: unsafe extern "C-unwind" fn(*mut c_void)) {
    // SAFETY: the caller owns the live handle until libuv invokes cb on the handle's loop.
    unsafe { uv::uv_close_unwind(h, Some(cb)) };
}

pub unsafe fn buffer_size(h: *mut c_void, send: bool, value: &mut i32) -> i32 {
    // SAFETY: libuv checks the handle type and writes the result into the live value.
    unsafe {
        if send {
            uv::uv_send_buffer_size(h, value)
        } else {
            uv::uv_recv_buffer_size(h, value)
        }
    }
}

pub fn loop_size() -> usize {
    // SAFETY: the libuv size query takes no arguments and returns the current ABI size.
    unsafe { uv::uv_loop_size() }
}

pub unsafe fn fileno(handle: *mut c_void) -> Result<isize, i32> {
    #[cfg(windows)]
    let mut fd: *mut c_void = core::ptr::null_mut();
    #[cfg(not(windows))]
    let mut fd: i32 = 0;
    // SAFETY: the caller supplies a live handle and fd has the target's uv_os_fd_t layout.
    let status = unsafe { uv::uv_fileno(handle, (&raw mut fd).cast()) };
    if status < 0 {
        Err(status)
    } else {
        Ok(fd as isize)
    }
}
