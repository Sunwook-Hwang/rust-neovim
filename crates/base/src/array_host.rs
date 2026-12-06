//! Growing array layout and allocation/sort helpers (`R1a`).

use core::ffi::CStr;

#[inline(always)]
pub unsafe fn string_len(s: *const u8) -> usize {
    // SAFETY: host strings are terminated; arbitrary non-UTF8 bytes are accepted.
    unsafe { CStr::from_ptr(s.cast()).count_bytes() }
}

#[repr(C)]
pub struct GArray {
    pub len: i32,
    pub maxlen: i32,
    pub itemsize: i32,
    pub growsize: i32,
    pub data: *mut u8,
}

pub use crate::allocation::{
    reovim_xfree as free, reovim_xmalloc as alloc, reovim_xrealloc as realloc,
};
pub use crate::text::reovim_sort_strings as sort;
