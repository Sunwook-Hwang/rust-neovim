//! Zero-size host token for C-owned growing arrays and maps (`R1a`).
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

#[repr(C)]
pub struct ArrayHost(pub u8);

impl ArrayHost {
    #[inline(always)]
    pub unsafe fn alloc(&self, size: usize) -> *mut c_void {
        // SAFETY: caller upholds Neovim `xmalloc` allocation contract.
        unsafe { crate::memory_retired::xmalloc(size) }
    }

    #[inline(always)]
    pub unsafe fn realloc(&self, ptr: *mut c_void, size: usize) -> *mut c_void {
        // SAFETY: caller upholds Neovim `xrealloc` allocation contract.
        unsafe { crate::memory_retired::xrealloc(ptr, size) }
    }

    #[inline(always)]
    pub unsafe fn free(&self, ptr: *mut c_void) {
        // SAFETY: caller upholds Neovim `xfree` deallocation contract.
        unsafe { crate::memory_retired::xfree(ptr) }
    }

    #[inline(always)]
    pub unsafe fn sort(&self, strings: *mut *mut u8, count: i32) {
        // SAFETY: caller guarantees `strings` points to `count` NUL-terminated string pointers.
        unsafe { crate::text::reovim_sort_strings(strings, count) }
    }
}

#[unsafe(no_mangle)]
pub static reovim_array_host: ArrayHost = ArrayHost(0);
