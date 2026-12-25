//! Allocation recovery, arena ownership and linked-list merging on native memory.
use core::{
    cell::Cell,
    ffi::{CStr, c_void},
    ptr,
};
// C string primitives preserve terminated/bounded reads, including page boundaries.
use crate::ffi::libc_ext::{strcmp, strncmp, strncpy};

#[repr(C)]
pub struct Block {
    pub previous: *mut Block,
}

/// Fixed-capacity reuse stack for 4 KiB arena blocks (matches Neovim's `REUSE_MAX = 4`).
pub(crate) struct ReusePool {
    slots: [*mut Block; 4],
    count: usize,
}

// SAFETY: `ReusePool` exclusively owns the freed arena blocks stored in `slots[..count]`
// and is only ever accessed under a `Mutex`.
unsafe impl Send for ReusePool {}

impl ReusePool {
    pub(crate) const fn new() -> Self {
        Self {
            slots: [ptr::null_mut(); 4],
            count: 0,
        }
    }

    /// Pops one reusable block from the stack, if any.
    pub(crate) fn pop(&mut self) -> Option<*mut Block> {
        if self.count == 0 {
            return None;
        }
        self.count -= 1;
        let block = self.slots[self.count];
        self.slots[self.count] = ptr::null_mut();
        Some(block)
    }

    /// Pushes `block` onto the reuse stack if capacity (`< 4`) remains; returns `true` if kept.
    pub(crate) fn push(&mut self, block: *mut Block) -> bool {
        if self.count >= self.slots.len() {
            return false;
        }
        self.slots[self.count] = block;
        self.count += 1;
        true
    }

    #[cfg(test)]
    pub(crate) fn count(&self) -> usize {
        self.count
    }

    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool {
        self.count == 0 && self.slots.iter().all(|p| p.is_null())
    }

    #[cfg(test)]
    pub(crate) fn clear(&mut self) {
        self.slots = [ptr::null_mut(); 4];
        self.count = 0;
    }
}
#[repr(C)]
pub struct Arena {
    pub block: *mut u8,
    pub position: usize,
    pub size: usize,
}
#[cfg(not(test))]
pub mod ops {
    use super::Block;
    use core::ffi::{CStr, c_void};
    #[inline(always)]
    pub unsafe fn malloc(n: usize) -> *mut c_void {
        // SAFETY: Forwards to the configured editor allocator.
        unsafe {
            #[cfg(feature = "alloc-hooks")]
            {
                (*crate::foundations::memory_retired::mem_malloc.get())(n)
            }
            #[cfg(not(feature = "alloc-hooks"))]
            {
                crate::ffi::libc_ext::malloc(n)
            }
        }
    }

    #[inline(always)]
    pub unsafe fn calloc(n: usize, size: usize) -> *mut c_void {
        // SAFETY: Forwards to the configured editor allocator.
        unsafe {
            #[cfg(feature = "alloc-hooks")]
            {
                (*crate::foundations::memory_retired::mem_calloc.get())(n, size)
            }
            #[cfg(not(feature = "alloc-hooks"))]
            {
                crate::ffi::libc_ext::calloc(n, size)
            }
        }
    }

    #[inline(always)]
    pub unsafe fn realloc(p: *mut c_void, n: usize) -> *mut c_void {
        // SAFETY: Forwards to the configured editor allocator.
        unsafe {
            #[cfg(feature = "alloc-hooks")]
            {
                (*crate::foundations::memory_retired::mem_realloc.get())(p, n)
            }
            #[cfg(not(feature = "alloc-hooks"))]
            {
                crate::ffi::libc_ext::realloc(p, n)
            }
        }
    }

    #[inline(always)]
    pub unsafe fn free(p: *mut c_void) {
        // SAFETY: Forwards to the configured editor allocator.
        unsafe {
            #[cfg(feature = "alloc-hooks")]
            {
                (*crate::foundations::memory_retired::mem_free.get())(p)
            }
            #[cfg(not(feature = "alloc-hooks"))]
            {
                crate::ffi::libc_ext::free(p)
            }
        }
    }

    #[inline(always)]
    pub fn release_scrollback(force: bool) {
        crate::upcalls::clear_sb_text(force)
    }

    #[inline(always)]
    pub fn release_memfiles() -> bool {
        // SAFETY: Caller invokes OOM recovery on the main editor thread.
        unsafe { crate::upcalls::mf_release_all() }
    }

    #[inline(always)]
    pub fn exit(msg: &CStr) -> ! {
        // SAFETY: `msg` is a valid NUL-terminated C string.
        unsafe { crate::upcalls::preserve_exit(msg.as_ptr()) }
    }

    #[inline(always)]
    pub fn report(size: usize) {
        crate::foundations::memory_retired::reovim_allocation_report(size)
    }

    #[inline(always)]
    pub fn out_of_memory() -> &'static CStr {
        crate::errors::E_OUTOFMEM
    }

    #[inline(always)]
    pub fn too_large() -> &'static CStr {
        c"Nvim: Data too large to fit into virtual memory space\n"
    }

    #[inline(always)]
    pub fn try_enter_free() -> bool {
        crate::foundations::memory_retired::try_enter_free()
    }

    #[inline(always)]
    pub fn leave_free() {
        crate::foundations::memory_retired::leave_free()
    }

    #[inline(always)]
    pub fn mark_outofmem_reported() -> bool {
        if crate::editor_globals::did_outofmem_msg() {
            return false;
        }
        crate::editor_globals::set_emsg_silent(0);
        crate::editor_globals::set_did_outofmem_msg(true);
        true
    }

    #[inline(always)]
    pub fn pop_reuse_block() -> Option<*mut Block> {
        crate::foundations::memory_retired::pop_reuse_block()
    }

    #[inline(always)]
    pub fn push_reuse_block(block: *mut Block) -> bool {
        crate::foundations::memory_retired::push_reuse_block(block)
    }

    #[inline(always)]
    pub fn inc_allocated() {
        crate::editor_globals::inc_arena_alloc_count();
    }
}

#[cfg(test)]
static TEST_FREE_CALLS: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);

#[cfg(test)]
pub mod ops {
    use super::{Block, ReusePool, TEST_FREE_CALLS};
    use crate::ffi::libc_ext;
    use core::cell::Cell;
    use core::{
        ffi::{CStr, c_void},
        ptr,
        sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering},
    };
    use std::sync::Mutex;

    pub(super) struct TestAllocState {
        pub(super) trying: AtomicBool,
        pub(super) reported: AtomicBool,
        pub(super) silent: AtomicI32,
        pub(super) reuse: Mutex<ReusePool>,
        pub(super) allocated: AtomicUsize,
    }

    impl TestAllocState {
        const fn new() -> Self {
            Self {
                trying: AtomicBool::new(false),
                reported: AtomicBool::new(false),
                silent: AtomicI32::new(0),
                reuse: Mutex::new(ReusePool::new()),
                allocated: AtomicUsize::new(0),
            }
        }
    }

    static TEST_STATE: TestAllocState = TestAllocState::new();
    pub(super) static MOCK_STATE: TestAllocState = TestAllocState::new();

    std::thread_local! {
        static MOCK_MODE: Cell<bool> = const { Cell::new(false) };
    }

    pub(super) struct MockGuard;
    impl MockGuard {
        pub(super) fn enter() -> Self {
            MOCK_MODE.with(|m| m.set(true));
            Self
        }
    }
    impl Drop for MockGuard {
        fn drop(&mut self) {
            MOCK_MODE.with(|m| m.set(false));
        }
    }

    #[inline(always)]
    fn is_mock() -> bool {
        MOCK_MODE.with(|m| m.get())
    }

    #[inline(always)]
    fn state() -> &'static TestAllocState {
        if is_mock() { &MOCK_STATE } else { &TEST_STATE }
    }
    #[inline(always)]
    pub(crate) unsafe fn malloc(n: usize) -> *mut c_void {
        if is_mock() {
            ptr::null_mut()
        } else {
            // SAFETY: Test host forwards to `libc_ext::malloc`.
            unsafe { libc_ext::malloc(n) }
        }
    }

    #[inline(always)]
    pub(crate) unsafe fn calloc(n: usize, size: usize) -> *mut c_void {
        if is_mock() {
            ptr::null_mut()
        } else {
            // SAFETY: Test host forwards to `libc_ext::calloc`.
            unsafe { libc_ext::calloc(n, size) }
        }
    }

    #[inline(always)]
    pub(crate) unsafe fn realloc(p: *mut c_void, n: usize) -> *mut c_void {
        if is_mock() {
            ptr::null_mut()
        } else {
            // SAFETY: Test host forwards to `libc_ext::realloc`.
            unsafe { libc_ext::realloc(p, n) }
        }
    }

    #[inline(always)]
    pub(crate) unsafe fn free(p: *mut c_void) {
        if is_mock() {
            // SAFETY: Mock host frees test-allocated `Block`.
            unsafe { super::tests::mock_free_block(p) };
        } else {
            TEST_FREE_CALLS.fetch_add(1, Ordering::SeqCst);
            // SAFETY: Test host forwards to `libc_ext::free`.
            unsafe { libc_ext::free(p) };
        }
    }

    #[inline(always)]
    pub(crate) fn release_scrollback(force: bool) {
        if is_mock() {
            super::tests::mock_release_scrollback(force);
        }
    }

    #[inline(always)]
    pub(crate) fn release_memfiles() -> bool {
        if is_mock() {
            super::tests::mock_release_memfiles()
        } else {
            false
        }
    }

    #[inline(always)]
    pub(crate) fn exit(_msg: &CStr) -> ! {
        if is_mock() {
            panic!("unexpected oom exit");
        }
        std::process::abort();
    }

    #[inline(always)]
    pub(crate) fn report(_size: usize) {}

    #[inline(always)]
    pub(crate) fn out_of_memory() -> &'static CStr {
        c"out of memory"
    }

    #[inline(always)]
    pub(crate) fn too_large() -> &'static CStr {
        c"too large"
    }

    #[inline(always)]
    pub(crate) fn try_enter_free() -> bool {
        !state().trying.swap(true, Ordering::AcqRel)
    }

    #[inline(always)]
    pub(crate) fn leave_free() {
        state().trying.store(false, Ordering::Release);
    }

    #[inline(always)]
    pub(crate) fn mark_outofmem_reported() -> bool {
        let state = state();
        if state.reported.swap(true, Ordering::AcqRel) {
            return false;
        }
        state.silent.store(0, Ordering::Release);
        true
    }

    #[inline(always)]
    pub(crate) fn pop_reuse_block() -> Option<*mut Block> {
        state()
            .reuse
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .pop()
    }

    #[inline(always)]
    pub(crate) fn push_reuse_block(block: *mut Block) -> bool {
        state()
            .reuse
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(block)
    }

    #[inline(always)]
    pub(crate) fn inc_allocated() {
        state().allocated.fetch_add(1, Ordering::Relaxed);
    }
}

pub use reovim_xcalloc as xcalloc;
pub use reovim_xmalloc as xmalloc;
pub use reovim_xmemdup as xmemdup;
pub use reovim_xrealloc as xrealloc;
pub use reovim_xstrdup as xstrdup;

#[inline]
pub unsafe fn xfree(ptr: *mut c_void) {
    if !ptr.is_null() {
        // SAFETY: Caller transfers ownership of a live editor allocation.
        unsafe { reovim_xfree(ptr) };
    }
}

#[inline]
pub unsafe fn xmemdupz(data: *const c_void, len: usize) -> *mut u8 {
    // SAFETY: Caller guarantees `data` is readable for `len` bytes.
    unsafe { reovim_xmemdupz(data, len).cast() }
}

const ARENA_BLOCK_SIZE: usize = 4096;
const ARENA_HEADER_SIZE: usize = core::mem::size_of::<Block>();
const ARENA_OVERSIZE_THRESHOLD: usize = (ARENA_BLOCK_SIZE - ARENA_HEADER_SIZE) >> 1;

#[inline]
const fn normalize_alloc_size(size: usize) -> usize {
    if size == 0 { 1 } else { size }
}

#[inline]
const fn normalize_calloc_args(count: usize, size: usize) -> (usize, usize) {
    if count != 0 && size != 0 {
        (count, size)
    } else {
        (1, 1)
    }
}

#[inline]
const fn checked_nul_alloc_size(size: usize) -> Option<usize> {
    size.checked_add(1)
}

#[inline]
fn copy_with_nul(dst: &mut [u8], src: &[u8]) {
    debug_assert_eq!(dst.len(), src.len() + 1);
    dst[..src.len()].copy_from_slice(src);
    dst[src.len()] = 0;
}

#[inline]
fn copy_padded_nul(dst: &mut [u8], src: &[u8]) {
    debug_assert!(dst.len() > src.len());
    dst[..src.len()].copy_from_slice(src);
    dst[src.len()..].fill(0);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct BumpPlacement {
    offset: usize,
    next_position: usize,
}

#[inline]
fn aligned_position(position: usize, align: bool) -> usize {
    if align {
        reovim_arena_align_offset(position as u64)
    } else {
        position
    }
}

#[inline]
fn try_bump_place(
    position: usize,
    capacity: usize,
    size: usize,
    align: bool,
) -> Option<BumpPlacement> {
    let offset = aligned_position(position, align);
    let next_position = offset.wrapping_add(size);
    if next_position <= capacity {
        Some(BumpPlacement {
            offset,
            next_position,
        })
    } else {
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SlowAllocPlan {
    CurrentBlock(BumpPlacement),
    Oversize {
        header_size: usize,
        total_bytes: usize,
    },
    NewBlock(BumpPlacement),
}

#[inline]
fn plan_slow_arena_alloc(
    position: usize,
    capacity: usize,
    size: usize,
    align: bool,
) -> SlowAllocPlan {
    if let Some(placement) = try_bump_place(position, capacity, size, align) {
        return SlowAllocPlan::CurrentBlock(placement);
    }
    if size > ARENA_OVERSIZE_THRESHOLD {
        let header_size = aligned_position(ARENA_HEADER_SIZE, align);
        return SlowAllocPlan::Oversize {
            header_size,
            total_bytes: size.wrapping_add(header_size),
        };
    }
    let offset = aligned_position(ARENA_HEADER_SIZE, align);
    SlowAllocPlan::NewBlock(BumpPlacement {
        offset,
        next_position: offset.wrapping_add(size),
    })
}

/// Frees all cached reusable arena blocks.
pub fn reovim_arena_free_reuse_blks() {
    // SAFETY: lock is released before calling `ops::free` on each popped reuse block.
    unsafe {
        while let Some(block) = ops::pop_reuse_block() {
            ops::free(block.cast());
        }
    }
}
/// Releases scrollback, memfiles, and arena reuse blocks under re-entrancy guard.
pub fn reovim_try_to_free_memory() {
    if !ops::try_enter_free() {
        return;
    }
    ops::release_scrollback(true);
    ops::release_memfiles();
    reovim_arena_free_reuse_blks();
    ops::leave_free();
}
/// Reports an out-of-memory condition at most once.
pub fn reovim_do_outofmem_msg(size: usize) {
    if !ops::mark_outofmem_reported() {
        return;
    }
    ops::report(size);
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_try_malloc(size: usize) -> *mut c_void {
    let allocated = normalize_alloc_size(size);
    // SAFETY: Caller supplies a live `AllocationHost` and upholds allocator contract.
    unsafe {
        let mut result = ops::malloc(allocated);
        if result.is_null() {
            reovim_try_to_free_memory();
            result = ops::malloc(allocated);
        }
        result
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_verbose_try_malloc(size: usize) -> *mut c_void {
    // SAFETY: Allocates `size` bytes via the configured editor allocator.
    let result = unsafe { reovim_try_malloc(size) };
    if result.is_null() {
        reovim_do_outofmem_msg(size);
    }
    result
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_xmalloc(size: usize) -> *mut c_void {
    // SAFETY: Allocates `size` bytes via the configured editor allocator.
    let result = unsafe { reovim_try_malloc(size) };
    if result.is_null() {
        ops::exit(ops::out_of_memory());
    }
    result
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_xfree(allocation: *mut c_void) {
    // SAFETY: Caller transfers ownership of `allocation` allocated by the editor allocator.
    unsafe {
        ops::free(allocation);
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_xcalloc(count: usize, size: usize) -> *mut c_void {
    let (count, size) = normalize_calloc_args(count, size);
    // SAFETY: Allocates zeroed `count * size` bytes via the configured editor allocator.
    let result = unsafe {
        let mut result = ops::calloc(count, size);
        if result.is_null() {
            reovim_try_to_free_memory();
            result = ops::calloc(count, size);
        }
        result
    };
    if result.is_null() {
        ops::exit(ops::out_of_memory());
    }
    result
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_xrealloc(allocation: *mut c_void, size: usize) -> *mut c_void {
    let size = normalize_alloc_size(size);
    // SAFETY: Caller transfers ownership of `allocation` to resize via the editor allocator.
    let result = unsafe {
        let mut result = ops::realloc(allocation, size);
        if result.is_null() {
            reovim_try_to_free_memory();
            result = ops::realloc(allocation, size);
        }
        result
    };
    if result.is_null() {
        ops::exit(ops::out_of_memory());
    }
    result
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_xmallocz(size: usize) -> *mut c_void {
    let Some(total) = checked_nul_alloc_size(size) else {
        ops::exit(ops::too_large());
    };
    // SAFETY: `total == size + 1`, so `reovim_xmalloc(total)` returns `size + 1` writable bytes.
    unsafe {
        let result = reovim_xmalloc(total);
        *result.cast::<u8>().add(size) = 0;
        result
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_xmemdupz(source: *const c_void, length: usize) -> *mut c_void {
    // SAFETY: Caller guarantees `source` is readable for `length` bytes and `host` is live.
    unsafe {
        let result = reovim_xmallocz(length);
        let src = if length == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(source.cast::<u8>(), length)
        };
        let dst = core::slice::from_raw_parts_mut(result.cast::<u8>(), length + 1);
        copy_with_nul(dst, src);
        result
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_xmemcpyz(
    destination: *mut c_void,
    source: *const c_void,
    length: usize,
) -> *mut c_void {
    // SAFETY: Caller guarantees non-overlapping `source[..length]` and writable `destination[..=length]`.
    unsafe {
        let src = if length == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(source.cast::<u8>(), length)
        };
        let dst = core::slice::from_raw_parts_mut(destination.cast::<u8>(), length + 1);
        copy_with_nul(dst, src);
        destination
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_xstrnlen(text: *const u8, maximum: usize) -> usize {
    // SAFETY: Caller guarantees `text` is readable up to NUL or `maximum` bytes.
    unsafe {
        let mut length = 0;
        while length < maximum && *text.add(length) != 0 {
            length += 1;
        }
        length
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_xstpcpy(destination: *mut u8, source: *const u8) -> *mut u8 {
    // SAFETY: Caller guarantees NUL-terminated `source` and non-overlapping writable `destination`.
    unsafe {
        let length = CStr::from_ptr(source.cast()).count_bytes();
        ptr::copy_nonoverlapping(source, destination, length + 1);
        destination.add(length)
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_xstrdup(text: *const u8) -> *mut u8 {
    // SAFETY: Caller guarantees NUL-terminated `text` and live `host`.
    unsafe { reovim_xmemdupz(text.cast(), CStr::from_ptr(text.cast()).count_bytes()).cast() }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_xstrdupnul(text: *const u8) -> *mut u8 {
    // SAFETY: Caller guarantees `text` is null or NUL-terminated and `host` is live.
    unsafe {
        if text.is_null() {
            reovim_xmallocz(0).cast()
        } else {
            reovim_xstrdup(text)
        }
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_xmemrchr(source: *const c_void, character: u8, length: usize) -> *mut c_void {
    if length == 0 {
        return ptr::null_mut();
    }
    // SAFETY: Caller guarantees `source` is readable for `length` bytes.
    let slice = unsafe { core::slice::from_raw_parts(source.cast::<u8>(), length) };
    slice
        .iter()
        .rposition(|&b| b == character)
        .map_or(ptr::null_mut(), |idx| {
            source.cast::<u8>().wrapping_add(idx).cast_mut().cast()
        })
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_xstrndup(text: *const u8, length: usize) -> *mut u8 {
    // SAFETY: Caller guarantees `text` is readable up to NUL or `length` bytes and `host` is live.
    unsafe { reovim_xmemdupz(text.cast(), reovim_xstrnlen(text, length)).cast() }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_xmemdup(source: *const c_void, length: usize) -> *mut c_void {
    // SAFETY: Caller guarantees `source` is readable for `length` bytes and `host` is live.
    unsafe {
        let result = reovim_xmalloc(length);
        if length != 0 {
            ptr::copy_nonoverlapping(source.cast::<u8>(), result.cast::<u8>(), length);
        }
        result
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_strequal(a: *const u8, b: *const u8) -> bool {
    // SAFETY: Caller guarantees `a` and `b` are null or NUL-terminated C strings.
    unsafe {
        if a.is_null() || b.is_null() {
            return a == b;
        }
        let mut index = 0;
        loop {
            let left = *a.add(index);
            if left != *b.add(index) {
                return false;
            }
            if left == 0 {
                return true;
            }
            index += 1;
            if index == 8 {
                return strcmp(a.add(index), b.add(index)) == 0;
            }
        }
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_strnequal(a: *const u8, b: *const u8, maximum: usize) -> bool {
    // SAFETY: Caller guarantees `a` and `b` are null or readable up to NUL / `maximum` bytes.
    unsafe {
        if a.is_null() || b.is_null() {
            return a == b;
        }
        if maximum > 16 {
            return strncmp(a.cast(), b.cast(), maximum) == 0;
        }
        for index in 0..maximum {
            let left = *a.add(index);
            if left != *b.add(index) {
                return false;
            }
            if left == 0 {
                return true;
            }
        }
        true
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_time_to_bytes(time: i64, output: *mut u8) {
    // SAFETY: Caller guarantees `output` is writable for 8 bytes.
    let dst = unsafe { core::slice::from_raw_parts_mut(output, 8) };
    dst.copy_from_slice(&(time as u64).to_be_bytes());
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_arena_finish(arena: *mut Arena) -> *mut Block {
    // SAFETY: Caller supplies a valid writable `Arena`.
    unsafe {
        let result = (*arena).block.cast();
        arena.write(Arena {
            block: ptr::null_mut(),
            position: 0,
            size: 0,
        });
        result
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_alloc_block() -> *mut c_void {
    // SAFETY: caller upholds `host` validity.
    unsafe {
        if let Some(result) = ops::pop_reuse_block() {
            result.cast()
        } else {
            ops::inc_allocated();
            reovim_xmalloc(ARENA_BLOCK_SIZE)
        }
    }
}
/// Pure alignment calculation.
pub fn reovim_arena_align_offset(offset: u64) -> usize {
    let alignment = core::mem::size_of::<*mut c_void>().max(core::mem::size_of::<f64>()) as u64;
    offset.wrapping_add(alignment - 1) as usize & !(alignment as usize - 1)
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_arena_alloc_block(arena: *mut Arena) {
    // SAFETY: Caller supplies a valid writable `Arena` and live `AllocationHost`.
    unsafe {
        let previous = (*arena).block.cast::<Block>();
        (*arena).block = reovim_alloc_block().cast();
        // A fresh block starts aligned at offset zero; reserve its fixed header directly.
        (*arena).position = ARENA_HEADER_SIZE;
        (*arena).size = ARENA_BLOCK_SIZE;
        (*(*arena).block.cast::<Block>()).previous = previous;
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_arena_alloc(arena: *mut Arena, size: usize, align: bool) -> *mut c_void {
    // SAFETY: Caller supplies null or a valid `Arena` and a live `AllocationHost`.
    unsafe {
        if arena.is_null() {
            return arena_malloc(size);
        }
        if !(*arena).block.is_null()
            && let Some(placement) = try_bump_place((*arena).position, (*arena).size, size, align)
        {
            let result = (*arena).block.add(placement.offset);
            (*arena).position = placement.next_position;
            return result.cast();
        }
        arena_alloc_slow(&mut *arena, size, align)
    }
}

// Keep malloc recovery code out of the small normal arena path.
#[inline(never)]
fn arena_malloc(size: usize) -> *mut c_void {
    // SAFETY: Allocates from the editor's live global allocator.
    unsafe { reovim_xmalloc(size) }
}

#[cold]
#[inline(never)]
fn arena_alloc_slow(arena: &mut Arena, size: usize, align: bool) -> *mut c_void {
    // SAFETY: `arena` is an exclusively borrowed live `Arena` backed by the editor allocator.
    unsafe {
        if arena.block.is_null() {
            reovim_arena_alloc_block(arena);
        }
        match plan_slow_arena_alloc(arena.position, arena.size, size, align) {
            SlowAllocPlan::CurrentBlock(placement) => {
                let result = arena.block.add(placement.offset);
                arena.position = placement.next_position;
                result.cast()
            }
            SlowAllocPlan::Oversize {
                header_size,
                total_bytes,
            } => {
                ops::inc_allocated();
                let allocation = reovim_xmalloc(total_bytes).cast::<u8>();
                let current = arena.block.cast::<Block>();
                let block = allocation.cast::<Block>();
                (*block).previous = (*current).previous;
                (*current).previous = block;
                allocation.add(header_size).cast()
            }
            SlowAllocPlan::NewBlock(placement) => {
                reovim_arena_alloc_block(arena);
                let result = arena.block.add(placement.offset);
                arena.position = placement.next_position;
                result.cast()
            }
        }
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_free_block(block: *mut c_void) {
    // SAFETY: caller transfers exclusive ownership of `block`.
    unsafe {
        if !ops::push_reuse_block(block.cast::<Block>()) {
            ops::free(block);
        }
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_arena_mem_free(memory: *mut Block) {
    // SAFETY: Caller transfers ownership of the `Block` linked list allocated by `host`.
    unsafe {
        let mut block = memory;
        if !block.is_null() {
            let first = block;
            block = (*block).previous;
            reovim_free_block(first.cast());
        }
        while !block.is_null() {
            let next = (*block).previous;
            ops::free(block.cast());
            block = next;
        }
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_arena_allocz(arena: *mut Arena, size: usize) -> *mut u8 {
    // SAFETY: Caller supplies null or a valid `Arena` and live `host`; allocation has `size + 1` bytes.
    unsafe {
        let result = reovim_arena_alloc(arena, size.wrapping_add(1), false).cast::<u8>();
        *result.add(size) = 0;
        result
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_arena_memdupz(arena: *mut Arena, text: *const u8, size: usize) -> *mut u8 {
    // SAFETY: Caller guarantees `text` is readable for `size` bytes and `arena`/`host` are valid.
    unsafe {
        let result = reovim_arena_allocz(arena, size);
        let src = if size == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(text, size)
        };
        let dst = core::slice::from_raw_parts_mut(result, size + 1);
        copy_with_nul(dst, src);
        result
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_arena_strdup(arena: *mut Arena, text: *const u8) -> *mut u8 {
    // SAFETY: Caller guarantees NUL-terminated `text` and valid `arena`/`host`.
    unsafe { reovim_arena_memdupz(arena, text, CStr::from_ptr(text.cast()).count_bytes()) }
}
pub type Get = unsafe extern "C" fn(*mut c_void) -> *mut c_void;
pub type Set = unsafe extern "C" fn(*mut c_void, *mut c_void);
pub type Compare = unsafe extern "C" fn(*mut c_void, *mut c_void) -> i32;
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_mergesort_list(
    head: *mut c_void,
    get_next: Get,
    set_next: Set,
    get_previous: Get,
    set_previous: Set,
    compare: Compare,
) -> *mut c_void {
    // SAFETY: Caller guarantees a well-formed doubly-linked list and valid link/compare callbacks.
    unsafe {
        if head.is_null() || get_next(head).is_null() {
            return head;
        }
        let mut head = head;
        let mut size = 1usize;
        loop {
            let mut new_head = ptr::null_mut::<c_void>();
            let mut tail = ptr::null_mut();
            let mut current = head;
            let mut merges = 0usize;
            while !current.is_null() {
                merges += 1;
                let mut left = current;
                let mut right = left;
                for _ in 0..size {
                    if right.is_null() {
                        break;
                    }
                    right = get_next(right);
                }
                let mut next = right;
                for _ in 0..size {
                    if next.is_null() {
                        break;
                    }
                    next = get_next(next);
                }
                let left_end = if right.is_null() {
                    ptr::null_mut()
                } else {
                    get_previous(right)
                };
                if !left_end.is_null() {
                    set_next(left_end, ptr::null_mut());
                }
                if !right.is_null() {
                    set_previous(right, ptr::null_mut());
                }
                let right_end = if next.is_null() {
                    ptr::null_mut()
                } else {
                    get_previous(next)
                };
                if !right_end.is_null() {
                    set_next(right_end, ptr::null_mut());
                }
                if !next.is_null() {
                    set_previous(next, ptr::null_mut());
                }
                let mut merged = ptr::null_mut::<c_void>();
                let mut merged_tail = ptr::null_mut::<c_void>();
                while !left.is_null() || !right.is_null() {
                    let chosen = if left.is_null() {
                        let chosen = right;
                        right = get_next(right);
                        chosen
                    } else if right.is_null() || compare(left, right) <= 0 {
                        let chosen = left;
                        left = get_next(left);
                        chosen
                    } else {
                        let chosen = right;
                        right = get_next(right);
                        chosen
                    };
                    if !merged_tail.is_null() {
                        set_next(merged_tail, chosen);
                        set_previous(chosen, merged_tail);
                        merged_tail = chosen;
                    } else {
                        merged = chosen;
                        merged_tail = chosen;
                        set_previous(chosen, ptr::null_mut());
                    }
                }
                if new_head.is_null() {
                    new_head = merged;
                } else {
                    set_next(tail, merged);
                    set_previous(merged, tail);
                }
                // Both input runs were terminated before merging. The last chosen
                // node is therefore already the tail; no callback traversal is needed.
                tail = merged_tail;
                current = next;
            }
            head = new_head;
            // One merged run covers the entire list, without a preliminary length scan.
            if merges <= 1 {
                break;
            }
            size *= 2;
        }
        head
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe fn reovim_xstrnsave(text: *const u8, length: usize) -> *mut u8 {
    // SAFETY: Caller guarantees `text` is readable up to NUL or `length` bytes and `host` is live.
    unsafe {
        let result = reovim_xmallocz(length).cast::<u8>();
        if length > 16 {
            // Copy and pad together instead of scanning the whole prefix before copying it.
            strncpy(result, text, length);
        } else {
            let copied = reovim_xstrnlen(text, length);
            let src = if copied == 0 {
                &[]
            } else {
                core::slice::from_raw_parts(text, copied)
            };
            let dst = core::slice::from_raw_parts_mut(result, length + 1);
            copy_padded_nul(dst, src);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::sync::atomic::Ordering;
    use std::sync::Mutex;

    static OOM_EVENTS: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

    pub(super) unsafe fn mock_free_block(p: *mut c_void) {
        OOM_EVENTS.lock().unwrap().push("free");
        if !p.is_null() {
            // SAFETY: Test allocates mock blocks via `Box::into_raw(Box::new(Block { .. }))`.
            unsafe {
                drop(Box::from_raw(p.cast::<Block>()));
            }
        }
    }
    pub(super) fn mock_release_scrollback(force: bool) {
        assert!(force);
        OOM_EVENTS.lock().unwrap().push("scrollback");
    }
    pub(super) fn mock_release_memfiles() -> bool {
        OOM_EVENTS.lock().unwrap().push("memfiles");
        true
    }

    #[test]
    fn test_direct_alloc_zero_and_null_and_reentrant_oom() {
        // SAFETY: Exercises direct allocator and mock OOM recovery on test-owned allocations.
        unsafe {
            let free_before = TEST_FREE_CALLS.load(Ordering::SeqCst);
            crate::allocation::xfree(ptr::null_mut());
            assert_eq!(TEST_FREE_CALLS.load(Ordering::SeqCst), free_before);

            let zero_ptr = crate::allocation::xmalloc(0);
            assert!(!zero_ptr.is_null());
            crate::allocation::xfree(zero_ptr);
            assert_eq!(TEST_FREE_CALLS.load(Ordering::SeqCst), free_before + 1);

            OOM_EVENTS.lock().unwrap().clear();
            let b1 = Box::into_raw(Box::new(Block {
                previous: ptr::null_mut(),
            }));
            let b2 = Box::into_raw(Box::new(Block { previous: b1 }));
            ops::MOCK_STATE.trying.store(true, Ordering::SeqCst);
            ops::MOCK_STATE.reported.store(false, Ordering::SeqCst);
            ops::MOCK_STATE.silent.store(0, Ordering::SeqCst);
            {
                let mut pool = ops::MOCK_STATE.reuse.lock().unwrap();
                pool.clear();
                assert!(pool.push(b1));
                assert!(pool.push(b2));
            }
            ops::MOCK_STATE.allocated.store(2, Ordering::SeqCst);
            let _mock = ops::MockGuard::enter();

            reovim_try_to_free_memory();
            assert!(OOM_EVENTS.lock().unwrap().is_empty());
            assert!(ops::MOCK_STATE.trying.load(Ordering::SeqCst));
            assert_eq!(ops::MOCK_STATE.reuse.lock().unwrap().count(), 2);

            ops::MOCK_STATE.trying.store(false, Ordering::SeqCst);
            reovim_try_to_free_memory();
            assert_eq!(
                *OOM_EVENTS.lock().unwrap(),
                vec!["scrollback", "memfiles", "free", "free"]
            );
            assert!(!ops::MOCK_STATE.trying.load(Ordering::SeqCst));
            assert_eq!(ops::MOCK_STATE.reuse.lock().unwrap().count(), 0);
            assert!(ops::MOCK_STATE.reuse.lock().unwrap().is_empty());
            drop(_mock);

            let empty = crate::allocation::xmemdupz(b"".as_ptr().cast(), 0);
            assert!(!empty.is_null());
            assert_eq!(*empty, 0);
            crate::allocation::xfree(empty.cast());

            let non_empty = crate::allocation::xmemdupz(b"reovim".as_ptr().cast(), 6);
            assert!(!non_empty.is_null());
            assert_eq!(core::slice::from_raw_parts(non_empty, 7), b"reovim\0");
            crate::allocation::xfree(non_empty.cast());
        }
    }

    #[test]
    fn safe_sizing_copy_and_arena_planning_helpers() {
        assert_eq!(normalize_alloc_size(0), 1);
        assert_eq!(normalize_alloc_size(64), 64);
        assert_eq!(normalize_calloc_args(0, 8), (1, 1));
        assert_eq!(normalize_calloc_args(8, 0), (1, 1));
        assert_eq!(normalize_calloc_args(4, 16), (4, 16));
        assert_eq!(checked_nul_alloc_size(0), Some(1));
        assert_eq!(checked_nul_alloc_size(usize::MAX), None);

        let mut nul_buf = [0xFFu8; 5];
        copy_with_nul(&mut nul_buf, b"abcd");
        assert_eq!(&nul_buf, b"abcd\0");

        let mut pad_buf = [0xFFu8; 7];
        copy_padded_nul(&mut pad_buf, b"hi");
        assert_eq!(&pad_buf, b"hi\0\0\0\0\0");

        assert_eq!(reovim_arena_align_offset(0), 0);
        assert_eq!(reovim_arena_align_offset(1), 8);
        assert_eq!(reovim_arena_align_offset(8), 8);
        assert_eq!(reovim_arena_align_offset(9), 16);

        assert_eq!(
            try_bump_place(9, ARENA_BLOCK_SIZE, 10, true),
            Some(BumpPlacement {
                offset: 16,
                next_position: 26,
            })
        );
        assert_eq!(
            try_bump_place(9, ARENA_BLOCK_SIZE, 10, false),
            Some(BumpPlacement {
                offset: 9,
                next_position: 19,
            })
        );
        assert_eq!(
            try_bump_place(ARENA_BLOCK_SIZE - 4, ARENA_BLOCK_SIZE, 8, false),
            None
        );

        assert_eq!(
            plan_slow_arena_alloc(ARENA_HEADER_SIZE, ARENA_BLOCK_SIZE, 32, true),
            SlowAllocPlan::CurrentBlock(BumpPlacement {
                offset: aligned_position(ARENA_HEADER_SIZE, true),
                next_position: aligned_position(ARENA_HEADER_SIZE, true) + 32,
            })
        );
        assert_eq!(
            plan_slow_arena_alloc(
                ARENA_BLOCK_SIZE - 8,
                ARENA_BLOCK_SIZE,
                ARENA_OVERSIZE_THRESHOLD + 1,
                true,
            ),
            SlowAllocPlan::Oversize {
                header_size: aligned_position(ARENA_HEADER_SIZE, true),
                total_bytes: ARENA_OVERSIZE_THRESHOLD
                    + 1
                    + aligned_position(ARENA_HEADER_SIZE, true),
            }
        );
        assert_eq!(
            plan_slow_arena_alloc(ARENA_BLOCK_SIZE - 8, ARENA_BLOCK_SIZE, 64, false),
            SlowAllocPlan::NewBlock(BumpPlacement {
                offset: ARENA_HEADER_SIZE,
                next_position: ARENA_HEADER_SIZE + 64,
            })
        );
    }
}

/// `mi_option_purge_delay` in mimalloc v2's `mi_option_t` (`include/mimalloc.h`).
/// libmimalloc-sys 0.1.44 binds no constant for it; the test below pins it.
const MI_OPTION_PURGE_DELAY: i32 = 15;
/// `mi_option_arena_reserve` in mimalloc v2's `mi_option_t`, in KiB.
const MI_OPTION_ARENA_RESERVE: i32 = 23;

const ENOMEM: i32 = 12;
const EOVERFLOW: i32 = if cfg!(windows) {
    132
} else if cfg!(any(target_os = "linux", target_os = "android")) {
    75
} else {
    84
};

/// What a failed allocation of the Rust heap does on this thread.
#[derive(Clone, Copy, PartialEq)]
enum OnFailure {
    /// The runtime aborts the process: only the editor thread can preserve the files.
    Abort,
    /// The editor ends as it does when `xmalloc()` fails: E41, and the files are preserved.
    PreserveExit,
    /// The caller handles it.
    Return,
}

std::thread_local! {
    static ON_FAILURE: Cell<OnFailure> = const { Cell::new(OnFailure::Abort) };
}

fn exit_if_editor_thread() {
    if ON_FAILURE.get() == OnFailure::PreserveExit {
        ops::exit(ops::out_of_memory());
    }
}

/// mimalloc calls this just before it returns NULL, and for the misuse it detects.
extern "C" fn allocation_failed(error: i32, _: *mut c_void) {
    if matches!(error, ENOMEM | EOVERFLOW) {
        exit_if_editor_thread();
    }
}

/// More than any address space holds. mimalloc refuses such a size without calling
/// `allocation_failed`.
const UNADDRESSABLE: usize = 1 << 47;

/// To call before an allocation whose size comes from a number of the user or of a file.
pub fn check_size(size: usize) {
    if size >= UNADDRESSABLE {
        exit_if_editor_thread();
    }
}

/// Runs `attempt`, whose failed allocations are its own to handle (`Vec::try_reserve`).
pub fn fallible<R>(attempt: impl FnOnce() -> R) -> R {
    let before = ON_FAILURE.replace(OnFailure::Return);
    let result = attempt();
    ON_FAILURE.set(before);
    result
}

/// A size no address space holds never reaches the allocator: `Vec` panics.
fn exit_on_capacity_overflow() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if info.payload_as_str() == Some("capacity overflow") {
            exit_if_editor_thread();
        }
        previous(info);
    }));
}

/// Configures mimalloc before the editor's first Rust allocations; the caller is the editor thread.
pub fn configure_startup_allocator() {
    ON_FAILURE.set(OnFailure::PreserveExit);
    exit_on_capacity_overflow();
    // SAFETY: Sets mimalloc integer options at startup before worker threads spawn.
    unsafe {
        if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            // A 1 GiB reservation costs each QEMU user-mode process about 6 MiB
            // in host bookkeeping. Zero lets mimalloc obtain segments as needed.
            crate::ffi::libc_ext::mi_option_set_default(MI_OPTION_ARENA_RESERVE, 0);
        }
        // Return freed pages immediately rather than after the default 10 ms.
        crate::ffi::libc_ext::mi_option_set(MI_OPTION_PURGE_DELAY, 0);
        crate::ffi::libc_ext::mi_register_error(Some(allocation_failed), ptr::null_mut());
    }
}

/// Returns the Rust heap pages freed during startup to the OS.
pub fn release_startup_heap() {
    // SAFETY: `mi_collect` only walks mimalloc's own heap metadata.
    unsafe { crate::ffi::libc_ext::mi_collect(true) };
}

#[cfg(test)]
mod mimalloc_option_tests {
    use mimalloc as _;

    #[test]
    fn purge_delay_index_names_purge_delay() {
        // purge_delay defaults to 10 ms; options 14 and 16 around it default to 1 and 0.
        // SAFETY: reading a mimalloc option only loads an integer.
        assert_eq!(
            unsafe { crate::ffi::libc_ext::mi_option_get(super::MI_OPTION_PURGE_DELAY) },
            10
        );
    }
}
