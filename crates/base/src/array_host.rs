//! Zero-size host token for C-owned growing arrays and maps (`R1a`).
#![allow(non_upper_case_globals)]

use core::ffi::c_void;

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
