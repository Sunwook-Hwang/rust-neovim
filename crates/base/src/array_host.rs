//! Growing array layout and allocation/sort helpers (`R1a`).
#![allow(non_upper_case_globals)]

use core::ffi::{CStr, c_void};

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

#[inline(always)]
pub unsafe fn alloc(size: usize) -> *mut c_void {
    // SAFETY: caller upholds Neovim `xmalloc` allocation contract.
    unsafe { crate::memory_retired::xmalloc(size) }
}

#[inline(always)]
pub unsafe fn realloc(ptr: *mut c_void, size: usize) -> *mut c_void {
    // SAFETY: caller upholds Neovim `xrealloc` allocation contract.
    unsafe { crate::memory_retired::xrealloc(ptr, size) }
}

#[inline(always)]
pub unsafe fn free(ptr: *mut c_void) {
    // SAFETY: caller upholds Neovim `xfree` deallocation contract.
    unsafe { crate::memory_retired::xfree(ptr) }
}

#[inline(always)]
pub unsafe fn sort(strings: *mut *mut u8, count: i32) {
    // SAFETY: caller guarantees `strings` points to `count` NUL-terminated string pointers.
    unsafe { crate::text::reovim_sort_strings(strings, count) }
}
