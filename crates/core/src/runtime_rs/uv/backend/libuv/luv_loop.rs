//! Native loop operations for Lua-owned and Lua-borrowed loops.

use super::ffi;
use core::ffi::c_void;

pub use super::legacy::{close_loop as close, init_loop as init};

pub fn size() -> usize {
    // SAFETY: The libuv ABI size query takes no arguments.
    unsafe { ffi::uv_loop_size() }
}

pub use ffi::uv_run_unwind as run;

pub unsafe fn walk(
    loop_: *mut c_void,
    callback: unsafe extern "C-unwind" fn(*mut c_void, *mut c_void),
    data: *mut c_void,
) {
    // SAFETY: The callback and its data need only stay live through this synchronous traversal.
    unsafe { ffi::uv_walk_unwind(loop_, callback, data) };
}
