//! Retired `memory.c` (REOVIM_RUST_CORE): its C entry points (`xmalloc` and friends, the
//! arena), the `reovim_allocation_host` table, the `static` callbacks and file-scope state
//! the table named and the `UNIT_TESTING` allocator hooks. The kernels stay in `crate::allocation`; every entry point calls them
//! with this table, exactly as the C wrappers did (checked by
//! `tests/core_retired_garray_memory_verify.py`).
#![allow(non_upper_case_globals)]
use crate::SyncCell;
#[cfg(not(test))]
use crate::allocation::ReusePool;
use crate::allocation::{
    Arena, Block, Compare, Get, Set, reovim_alloc_block, reovim_arena_alloc,
    reovim_arena_alloc_block, reovim_arena_allocz, reovim_arena_finish, reovim_arena_mem_free,
    reovim_arena_memdupz, reovim_arena_strdup, reovim_free_block, reovim_mergesort_list,
    reovim_strequal, reovim_strnequal, reovim_time_to_bytes, reovim_try_malloc,
    reovim_verbose_try_malloc, reovim_xcalloc, reovim_xfree, reovim_xmalloc, reovim_xmallocz,
    reovim_xmemcpyz, reovim_xmemdup, reovim_xmemdupz, reovim_xmemrchr, reovim_xrealloc,
    reovim_xstpcpy, reovim_xstrdup, reovim_xstrdupnul, reovim_xstrndup,
};
use core::ffi::c_void;
#[cfg(not(test))]
use core::sync::atomic::{AtomicBool, Ordering};
#[cfg(not(test))]
use std::sync::Mutex;

use crate::ffi::libc_ext::{calloc, free, malloc, realloc};

/// `MemMalloc`/`MemCalloc`/`MemRealloc`/`MemFree` of `memory.h`.
pub type MemMalloc = unsafe extern "C" fn(usize) -> *mut c_void;
pub type MemCalloc = unsafe extern "C" fn(usize, usize) -> *mut c_void;
pub type MemRealloc = unsafe extern "C" fn(*mut c_void, usize) -> *mut c_void;
pub type MemFree = unsafe extern "C" fn(*mut c_void);

// The ON build compiles memory.c with `UNIT_TESTING` (nvim_bin, LuaJIT builds), which routes
// `malloc`/`calloc`/`realloc`/`free` through these replaceable hooks for the unit tests.
pub static mem_malloc: SyncCell<MemMalloc> = SyncCell::new(malloc);
pub static mem_free: SyncCell<MemFree> = SyncCell::new(free);
pub static mem_calloc: SyncCell<MemCalloc> = SyncCell::new(calloc);
pub static mem_realloc: SyncCell<MemRealloc> = SyncCell::new(realloc);

// File-scope `static` state of the retired file.
#[cfg(not(test))]
static ALLOCATION_TRYING: AtomicBool = AtomicBool::new(false);
#[cfg(not(test))]
static ARENA_REUSE_POOL: Mutex<ReusePool> = Mutex::new(ReusePool::new());

#[cfg(not(test))]
#[inline(always)]
pub(crate) fn try_enter_free() -> bool {
    !ALLOCATION_TRYING.swap(true, Ordering::AcqRel)
}

#[cfg(not(test))]
#[inline(always)]
pub(crate) fn leave_free() {
    ALLOCATION_TRYING.store(false, Ordering::Release);
}

#[cfg(not(test))]
#[inline(always)]
pub(crate) fn pop_reuse_block() -> Option<*mut Block> {
    ARENA_REUSE_POOL
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .pop()
}

#[cfg(not(test))]
#[inline(always)]
pub(crate) fn push_reuse_block(block: *mut Block) -> bool {
    ARENA_REUSE_POOL
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(block)
}

/// Formats the NUL-terminated E342 OOM message into `report`, returning the total byte count
/// (including the trailing NUL).
fn format_oom_report(size: usize, report: &mut [u8; 96]) -> usize {
    // Longest message: 34 + 20 digits + 8 bytes (with NUL) = 62.
    let mut digits = [0u8; 20];
    let mut n = size as u64;
    let mut start = digits.len();
    loop {
        start -= 1;
        digits[start] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    let parts: [&[u8]; 3] = [
        b"E342: Out of memory!  (allocating ",
        &digits[start..],
        b" bytes)\0",
    ];
    let mut len = 0;
    for part in parts {
        report[len..len + part.len()].copy_from_slice(part);
        len += part.len();
    }
    len
}

/// `semsg(_("E342: Out of memory!  (allocating %" PRIu64 " bytes)"), (uint64_t)size)`;
/// `_()` does not translate in this build (`ENABLE_LIBINTL=OFF`).
#[cfg(not(test))]
pub(crate) fn reovim_allocation_report(size: usize) {
    let mut report = [0u8; 96];
    let len = format_oom_report(size, &mut report);
    if let Ok(msg) = core::ffi::CStr::from_bytes_with_nul(&report[..len]) {
        crate::upcalls::emsg_cstr(msg);
    }
}

// C entry points of the retired file; each calls the Rust kernel with the table above.
macro_rules! entry {
    ($($name:ident => $kernel:ident($($arg:ident: $ty:ty),*) -> $ret:ty;)*) => {$(
        /// # Safety
        /// Arguments satisfy the C contract of the function of the same name in `memory.h`.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: C entry point forwards directly to the Rust kernel under the `memory.h` contract.
            unsafe { $kernel($($arg),*) }
        }
    )*};
}
/// The entry points that take plain sizes: no argument can break the kernel, so they are safe.
macro_rules! entry_safe {
    ($($name:ident => $kernel:ident($($arg:ident: $ty:ty),*) -> $ret:ty;)*) => {$(
        #[unsafe(no_mangle)]
        pub extern "C" fn $name($($arg: $ty),*) -> $ret {
            $kernel($($arg),*)
        }
    )*};
}
entry_safe! {
    try_malloc => reovim_try_malloc(size: usize) -> *mut c_void;
    verbose_try_malloc => reovim_verbose_try_malloc(size: usize) -> *mut c_void;
    xmalloc => reovim_xmalloc(size: usize) -> *mut c_void;
    xcalloc => reovim_xcalloc(count: usize, size: usize) -> *mut c_void;
    xmallocz => reovim_xmallocz(size: usize) -> *mut c_void;
    alloc_block => reovim_alloc_block() -> *mut c_void;
}
entry! {
    xfree => reovim_xfree(ptr: *mut c_void) -> ();
    xrealloc => reovim_xrealloc(ptr: *mut c_void, size: usize) -> *mut c_void;
    xmemdupz => reovim_xmemdupz(data: *const c_void, len: usize) -> *mut c_void;
    xmemcpyz => reovim_xmemcpyz(dst: *mut c_void, src: *const c_void, len: usize) -> *mut c_void;
    xstpcpy => reovim_xstpcpy(dst: *mut u8, src: *const u8) -> *mut u8;
    xstrdup => reovim_xstrdup(str: *const u8) -> *mut u8;
    xstrdupnul => reovim_xstrdupnul(str: *const u8) -> *mut u8;
    xmemrchr => reovim_xmemrchr(src: *const c_void, c: u8, len: usize) -> *mut c_void;
    xstrndup => reovim_xstrndup(str: *const u8, len: usize) -> *mut u8;
    xmemdup => reovim_xmemdup(data: *const c_void, len: usize) -> *mut c_void;
    strequal => reovim_strequal(a: *const u8, b: *const u8) -> bool;
    strnequal => reovim_strnequal(a: *const u8, b: *const u8, n: usize) -> bool;
    time_to_bytes => reovim_time_to_bytes(time_: i64, buf: *mut u8) -> ();
    mergesort_list => reovim_mergesort_list(head: *mut c_void, get_next: Get, set_next: Set,
        get_prev: Get, set_prev: Set, compare: Compare) -> *mut c_void;
    arena_finish => reovim_arena_finish(arena: *mut Arena) -> *mut Block;
    arena_alloc_block => reovim_arena_alloc_block(arena: *mut Arena) -> ();
    arena_alloc => reovim_arena_alloc(arena: *mut Arena, size: usize, align: bool) -> *mut c_void;
    free_block => reovim_free_block(block: *mut c_void) -> ();
    arena_mem_free => reovim_arena_mem_free(mem: *mut Block) -> ();
    arena_allocz => reovim_arena_allocz(arena: *mut Arena, size: usize) -> *mut u8;
    arena_memdupz => reovim_arena_memdupz(arena: *mut Arena, buf: *const u8, size: usize) -> *mut u8;
    arena_strdup => reovim_arena_strdup(arena: *mut Arena, str: *const u8) -> *mut u8;
}

#[cfg(test)]
mod tests {
    use super::format_oom_report;

    #[test]
    fn format_oom_report_formats_zero_normal_and_max_sizes() {
        let mut buf = [0u8; 96];
        let len0 = format_oom_report(0, &mut buf);
        assert_eq!(
            &buf[..len0],
            b"E342: Out of memory!  (allocating 0 bytes)\0"
        );

        let len_n = format_oom_report(123_456, &mut buf);
        assert_eq!(
            &buf[..len_n],
            b"E342: Out of memory!  (allocating 123456 bytes)\0"
        );

        let len_max = format_oom_report(usize::MAX, &mut buf);
        let expected = format!(
            "E342: Out of memory!  (allocating {} bytes)\0",
            usize::MAX as u64
        );
        assert_eq!(&buf[..len_max], expected.as_bytes());
    }
}
