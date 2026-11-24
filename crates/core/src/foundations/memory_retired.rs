//! Retired `memory.c` (REOVIM_RUST_CORE): its C entry points (`xmalloc` and friends, the
//! arena), the `reovim_allocation_host` table, the `static` callbacks and file-scope state
//! the table named, the `UNIT_TESTING` allocator hooks and, with the `exitfree` feature,
//! `free_all_mem`. The kernels stay in `crate::allocation`; every entry point calls them
//! with this table, exactly as the C wrappers did (checked by
//! `tests/core_retired_garray_memory_verify.py`).
#![allow(non_upper_case_globals)]
use crate::allocation::{
    AllocationHost, Arena, Block, Compare, Get, Set, reovim_alloc_block, reovim_arena_alloc,
    reovim_arena_alloc_block, reovim_arena_allocz, reovim_arena_finish, reovim_arena_mem_free,
    reovim_arena_memdupz, reovim_arena_strdup, reovim_free_block, reovim_mergesort_list,
    reovim_strequal, reovim_strnequal, reovim_time_to_bytes, reovim_try_malloc,
    reovim_verbose_try_malloc, reovim_xcalloc, reovim_xfree, reovim_xmalloc, reovim_xmallocz,
    reovim_xmemcpyz, reovim_xmemdup, reovim_xmemdupz, reovim_xmemrchr, reovim_xrealloc,
    reovim_xstpcpy, reovim_xstrdup, reovim_xstrdupnul, reovim_xstrndup,
};
use core::{ffi::c_void, ptr};

// Declarations mirror the C prototypes; other modules spell some of the same symbols with
// other pointee types.
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    fn malloc(size: usize) -> *mut c_void;
    fn calloc(count: usize, size: usize) -> *mut c_void;
    fn realloc(ptr: *mut c_void, size: usize) -> *mut c_void;
    fn free(ptr: *mut c_void);
    fn clear_sb_text(all: bool);
    fn mf_release_all() -> bool;
    fn preserve_exit(errmsg: *const u8);
    fn semsg(format: *const u8, ...) -> bool;
    static e_outofmem: u8;
    static mut did_outofmem_msg: bool;
    static mut emsg_silent: i32;
    static mut arena_alloc_count: usize;
}

/// `MemMalloc`/`MemCalloc`/`MemRealloc`/`MemFree` of `memory.h`.
pub type MemMalloc = unsafe extern "C" fn(usize) -> *mut c_void;
pub type MemCalloc = unsafe extern "C" fn(usize, usize) -> *mut c_void;
pub type MemRealloc = unsafe extern "C" fn(*mut c_void, usize) -> *mut c_void;
pub type MemFree = unsafe extern "C" fn(*mut c_void);

// The ON build compiles memory.c with `UNIT_TESTING` (nvim_bin, LuaJIT builds), which routes
// `malloc`/`calloc`/`realloc`/`free` through these replaceable hooks for the unit tests.
#[unsafe(no_mangle)]
pub static mut mem_malloc: MemMalloc = malloc;
#[unsafe(no_mangle)]
pub static mut mem_free: MemFree = free;
#[unsafe(no_mangle)]
pub static mut mem_calloc: MemCalloc = calloc;
#[unsafe(no_mangle)]
pub static mut mem_realloc: MemRealloc = realloc;

// File-scope `static` state of the retired file.
static mut reovim_allocation_trying: bool = false;
static mut arena_reuse_blk: *mut Block = ptr::null_mut();
static mut arena_reuse_blk_count: usize = 0;

// `static` C callbacks of the retired file, ported one to one.
unsafe extern "C" fn reovim_allocation_malloc(n: usize) -> *mut c_void {
    unsafe { mem_malloc(n) }
}
unsafe extern "C" fn reovim_allocation_calloc(n: usize, size: usize) -> *mut c_void {
    unsafe { mem_calloc(n, size) }
}
unsafe extern "C" fn reovim_allocation_realloc(p: *mut c_void, n: usize) -> *mut c_void {
    unsafe { mem_realloc(p, n) }
}
unsafe extern "C" fn reovim_allocation_free(p: *mut c_void) {
    unsafe { mem_free(p) }
}
/// `semsg(_("E342: Out of memory!  (allocating %" PRIu64 " bytes)"), (uint64_t)size)`;
/// `_()` does not translate in this build (`ENABLE_LIBINTL=OFF`).
unsafe extern "C" fn reovim_allocation_report(size: usize) {
    #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
    let format = c"E342: Out of memory!  (allocating %lu bytes)";
    #[cfg(not(all(target_os = "linux", target_pointer_width = "64")))]
    let format = c"E342: Out of memory!  (allocating %llu bytes)";
    unsafe { semsg(format.as_ptr().cast(), size as u64) };
}

// SAFETY: the table is never mutated; its pointers name process-global C/Rust state that the
// single-threaded editor core accesses exactly as it did through the C table.
unsafe impl Sync for AllocationHost {}

#[unsafe(no_mangle)]
pub static reovim_allocation_host: AllocationHost = AllocationHost {
    malloc: reovim_allocation_malloc,
    calloc: reovim_allocation_calloc,
    realloc: reovim_allocation_realloc,
    free: reovim_allocation_free,
    release_scrollback: clear_sb_text,
    release_memfiles: mf_release_all,
    exit: preserve_exit,
    report: reovim_allocation_report,
    out_of_memory: &raw const e_outofmem,
    too_large: c"Nvim: Data too large to fit into virtual memory space\n"
        .as_ptr()
        .cast(),
    trying: &raw mut reovim_allocation_trying,
    reported: &raw mut did_outofmem_msg,
    silent: &raw mut emsg_silent,
    reuse: &raw mut arena_reuse_blk,
    reused: &raw mut arena_reuse_blk_count,
    allocated: &raw mut arena_alloc_count,
};

// C entry points of the retired file; each calls the Rust kernel with the table above.
macro_rules! entry {
    ($($name:ident => $kernel:ident($($arg:ident: $ty:ty),*) -> $ret:ty;)*) => {$(
        /// # Safety
        /// Arguments satisfy the C contract of the function of the same name in `memory.h`.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            unsafe { $kernel($($arg,)* &raw const reovim_allocation_host) }
        }
    )*};
}
entry! {
    try_malloc => reovim_try_malloc(size: usize) -> *mut c_void;
    verbose_try_malloc => reovim_verbose_try_malloc(size: usize) -> *mut c_void;
    xmalloc => reovim_xmalloc(size: usize) -> *mut c_void;
    xfree => reovim_xfree(ptr: *mut c_void) -> ();
    xcalloc => reovim_xcalloc(count: usize, size: usize) -> *mut c_void;
    xrealloc => reovim_xrealloc(ptr: *mut c_void, size: usize) -> *mut c_void;
    xmallocz => reovim_xmallocz(size: usize) -> *mut c_void;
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
    alloc_block => reovim_alloc_block() -> *mut c_void;
    arena_alloc_block => reovim_arena_alloc_block(arena: *mut Arena) -> ();
    arena_alloc => reovim_arena_alloc(arena: *mut Arena, size: usize, align: bool) -> *mut c_void;
    free_block => reovim_free_block(block: *mut c_void) -> ();
    arena_mem_free => reovim_arena_mem_free(mem: *mut Block) -> ();
    arena_allocz => reovim_arena_allocz(arena: *mut Arena, size: usize) -> *mut u8;
    arena_memdupz => reovim_arena_memdupz(arena: *mut Arena, buf: *const u8, size: usize) -> *mut u8;
    arena_strdup => reovim_arena_strdup(arena: *mut Arena, str: *const u8) -> *mut u8;
}

/// `#if defined(EXITFREE)` part of the retired file. Enabled by the `exitfree` cargo feature,
/// which CMake passes when `main_lib` carries the `EXITFREE` definition (sanitizer / IWYU
/// builds); the C functions it names exist only in those builds.
#[cfg(feature = "exitfree")]
mod exitfree {
    use crate::allocation::shutdown::reovim_free_all_mem;

    #[unsafe(no_mangle)]
    pub static mut entered_free_all_mem: bool = false;

    /// Free everything that we allocated (`EXITFREE` builds only).
    ///
    /// # Safety
    /// Called once at exit by `main.c`, on the main thread.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn free_all_mem() {
        unsafe { reovim_free_all_mem() }
    }
}
