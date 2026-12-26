//! Native loop operations for Lua-owned and Lua-borrowed loops.

use super::ffi;

pub use super::legacy::init_loop as init;

pub fn size() -> usize {
    ffi::uv_loop_size()
}
