//! Allocation recovery and arena ownership on native memory.
use crate::cstr_arg::CStrArg;
use core::{
    cell::{Cell, RefCell, UnsafeCell},
    ffi::c_void,
    mem::MaybeUninit,
    ptr,
};
use std::rc::Rc;

/// A single 8-byte-aligned arena slab. `Rc` avoids `Box`/`Vec` `noalias` so raw pointers handed
/// out from earlier allocations stay valid while the arena allocates more slices or retires full
/// slabs into `rest`.
type ArenaBlock = Rc<[UnsafeCell<MaybeUninit<u64>>]>;

/// Heap-owned block chain kept behind `Arena`'s single pointer word so `Arena` keeps C's
/// 3-word (`cur_blk`, `pos`, `size`) layout and zero-initialized representation.
struct Chain {
    head: ArenaBlock,
    rest: Vec<ArenaBlock>,
}

const ARENA_BLOCK_SIZE: usize = 4096;
const ARENA_BLOCK_WORDS: usize = ARENA_BLOCK_SIZE / core::mem::size_of::<u64>();
const ARENA_OVERSIZE_THRESHOLD: usize = ARENA_BLOCK_SIZE >> 1;
const REUSE_MAX: usize = 4;

std::thread_local! {
    /// The chains kept for the next arena on this thread (Neovim's `REUSE_MAX = 4`), each with its
    /// 4 KiB `head` slab and an empty `rest`. A thread that ends can drop an arena behind the pool:
    /// whoever asks for the pool has to do without it then.
    static REUSE_POOL: RefCell<[Option<Box<Chain>>; REUSE_MAX]> =
        const { RefCell::new([const { None }; REUSE_MAX]) };
}

fn alloc_arena_words(words: usize) -> ArenaBlock {
    let words = words.max(1);
    check_size(words.saturating_mul(core::mem::size_of::<u64>()));
    Rc::from_iter((0..words).map(|_| UnsafeCell::new(MaybeUninit::uninit())))
}

#[inline]
fn block_base_ptr(block: &ArenaBlock) -> *mut u8 {
    UnsafeCell::raw_get(block.as_ptr()).cast::<u8>()
}

fn pop_reuse_chain() -> Option<Box<Chain>> {
    let kept = |pool: &RefCell<[_; REUSE_MAX]>| pool.borrow_mut().iter_mut().find_map(Option::take);
    REUSE_POOL.try_with(kept).ok().flatten()
}

/// Keeps `chain` for the next arena, or frees it when there are enough.
fn push_reuse_chain(chain: Box<Chain>) {
    let mut chain = Some(chain);
    let _ = REUSE_POOL.try_with(|pool| {
        if let Some(slot) = pool.borrow_mut().iter_mut().find(|slot| slot.is_none()) {
            *slot = chain.take();
        }
    });
}

#[cfg(test)]
fn reuse_pool_count() -> usize {
    REUSE_POOL.with(|pool| pool.borrow().iter().flatten().count())
}

/// Memory for values that go together: owned 8-byte-aligned slabs, of which `head` is being
/// bump-filled. The blocks go when the arena does; the borrow checker keeps every slice of
/// [`Arena::slots`] inside of that time. A raw pointer made from one is dead then, as with any owner.
#[repr(C)]
pub struct Arena {
    chain: Option<Box<Chain>>,
    position: usize,
    size: usize,
}
const _: () = assert!(core::mem::size_of::<Arena>() == 3 * core::mem::size_of::<usize>());
#[cfg(target_pointer_width = "64")]
const _: () = assert!(core::mem::size_of::<Arena>() == 24);
impl Default for Arena {
    fn default() -> Self {
        Self::new()
    }
}
impl Drop for Arena {
    #[inline]
    fn drop(&mut self) {
        if self.chain.is_some() {
            self.release_blocks();
        }
    }
}
impl Arena {
    /// An arena without memory: the first [`Self::slots`] takes a block.
    #[inline]
    pub const fn new() -> Self {
        Self {
            chain: None,
            position: 0,
            size: 0,
        }
    }

    /// Whether no block belongs to the arena.
    pub const fn is_empty(&self) -> bool {
        self.chain.is_none()
    }

    /// `count` slots for a `T`, not initialized.
    #[inline]
    pub fn slots<T>(&mut self, count: usize) -> &mut [MaybeUninit<T>] {
        arena_slots(Some(self), count)
    }

    /// `bytes` and a NUL after them; the slice is without the NUL.
    #[inline]
    pub fn copy_text(&mut self, bytes: &[u8]) -> &mut [u8] {
        let (text, end) = self.slots::<u8>(bytes.len() + 1).split_at_mut(bytes.len());
        end[0].write(0);
        text.write_copy_of_slice(bytes)
    }

    /// The address of `size` new bytes in the arena.
    #[inline]
    fn place(&mut self, size: usize, align: bool) -> *mut u8 {
        if let Some(chain) = &self.chain
            && let Some(placement) = try_bump_place(self.position, self.size, size, align)
        {
            self.position = placement.next_position;
            return block_base_ptr(&chain.head).wrapping_add(placement.offset);
        }
        self.place_slow(size, align)
    }

    #[cold]
    #[inline(never)]
    fn place_slow(&mut self, size: usize, align: bool) -> *mut u8 {
        if self.chain.is_none() {
            let chain = pop_reuse_chain().unwrap_or_else(|| {
                ops::inc_allocated();
                Box::new(Chain {
                    head: alloc_arena_words(ARENA_BLOCK_WORDS),
                    rest: Vec::new(),
                })
            });
            self.chain = Some(chain);
            self.position = 0;
            self.size = ARENA_BLOCK_SIZE;
        }
        let chain = self.chain.as_mut().expect("chain initialized above");
        if size > ARENA_OVERSIZE_THRESHOLD {
            ops::inc_allocated();
            let block = alloc_arena_words(size.div_ceil(core::mem::size_of::<u64>()));
            let ptr = block_base_ptr(&block);
            chain.rest.push(block);
            return ptr;
        }
        if let Some(placement) = try_bump_place(self.position, self.size, size, align) {
            self.position = placement.next_position;
            return block_base_ptr(&chain.head).wrapping_add(placement.offset);
        }
        let fresh = pop_reuse_chain()
            .map(|reused| reused.head)
            .unwrap_or_else(|| {
                ops::inc_allocated();
                alloc_arena_words(ARENA_BLOCK_WORDS)
            });
        let previous = core::mem::replace(&mut chain.head, fresh);
        chain.rest.push(previous);
        let ptr = block_base_ptr(&chain.head);
        self.position = size;
        self.size = ARENA_BLOCK_SIZE;
        ptr
    }

    #[inline(never)]
    fn release_blocks(&mut self) {
        if let Some(mut chain) = self.chain.take() {
            chain.rest.clear();
            push_reuse_chain(chain);
        }
        self.position = 0;
        self.size = 0;
    }
}
/// `count` slots for a `T`, not initialized, in `arena`, or on the editor heap when there is none:
/// then [`reovim_xfree`] releases them.
#[inline]
pub fn arena_slots<T>(arena: Option<&mut Arena>, count: usize) -> &mut [MaybeUninit<T>] {
    const { assert!(align_of::<T>() <= align_of::<u64>()) };
    let size = count
        .checked_mul(size_of::<T>())
        .filter(|&size| size <= isize::MAX as usize)
        .expect("arena allocation byte length overflow");
    let place = match arena {
        Some(arena) => arena.place(size, align_of::<T>() > 1),
        None => arena_malloc(size).cast(),
    };
    // SAFETY: `place` is new memory of `size` bytes with the alignment of `T`, which nobody else
    // refers to; the blocks stay as long as the arena is borrowed.
    unsafe { core::slice::from_raw_parts_mut(place.cast(), count) }
}
// Keep malloc recovery code out of the small normal arena path.
#[inline(never)]
fn arena_malloc(size: usize) -> *mut c_void {
    alloc_or_exit(size)
}
#[cfg(not(test))]
pub mod ops {
    use core::ffi::{CStr, c_void};
    #[inline(always)]
    pub fn malloc(n: usize) -> *mut c_void {
        #[cfg(feature = "alloc-hooks")]
        {
            // SAFETY: The hook has the contract of `malloc`; tests set it before they allocate.
            unsafe { (*crate::foundations::memory_retired::mem_malloc.get())(n) }
        }
        #[cfg(not(feature = "alloc-hooks"))]
        {
            // SAFETY: `malloc()` takes any size.
            unsafe { crate::ffi::libc_ext::malloc(n) }
        }
    }

    #[inline(always)]
    pub fn calloc(n: usize, size: usize) -> *mut c_void {
        #[cfg(feature = "alloc-hooks")]
        {
            // SAFETY: The hook has the contract of `calloc`; tests set it before they allocate.
            unsafe { (*crate::foundations::memory_retired::mem_calloc.get())(n, size) }
        }
        #[cfg(not(feature = "alloc-hooks"))]
        {
            crate::ffi::libc_ext::calloc(n, size)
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
        crate::upcalls::mf_release_all()
    }

    #[inline(always)]
    pub fn exit(msg: &CStr) -> ! {
        crate::upcalls::preserve_exit(Some(crate::cstr_arg::CStrArg::new(msg)))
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
    pub fn inc_allocated() {
        crate::editor_globals::inc_arena_alloc_count();
    }
}

#[cfg(test)]
static TEST_FREE_CALLS: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);

#[cfg(test)]
pub mod ops {
    use super::TEST_FREE_CALLS;
    use crate::ffi::libc_ext;
    use core::cell::Cell;
    use core::{
        ffi::{CStr, c_void},
        ptr,
        sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering},
    };

    pub(super) struct TestAllocState {
        pub(super) trying: AtomicBool,
        pub(super) reported: AtomicBool,
        pub(super) silent: AtomicI32,
        pub(super) allocated: AtomicUsize,
    }

    impl TestAllocState {
        const fn new() -> Self {
            Self {
                trying: AtomicBool::new(false),
                reported: AtomicBool::new(false),
                silent: AtomicI32::new(0),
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
    pub(crate) fn malloc(n: usize) -> *mut c_void {
        if is_mock() {
            ptr::null_mut()
        } else {
            // SAFETY: Test host forwards to `libc_ext::malloc`.
            unsafe { libc_ext::malloc(n) }
        }
    }

    #[inline(always)]
    pub(crate) fn calloc(n: usize, size: usize) -> *mut c_void {
        if is_mock() {
            ptr::null_mut()
        } else {
            libc_ext::calloc(n, size)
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
            super::tests::record_mock_free();
        } else {
            TEST_FREE_CALLS.fetch_add(1, Ordering::SeqCst);
        }
        // SAFETY: Test host frees allocations obtained from `libc_ext::malloc`.
        unsafe { libc_ext::free(p) };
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
    pub(crate) fn inc_allocated() {
        state().allocated.fetch_add(1, Ordering::Relaxed);
    }
}

pub use crate::heap_text::HeapText;
pub use reovim_xcalloc as xcalloc;
pub use reovim_xfree as xfree;
pub use reovim_xmalloc as xmalloc;
pub use reovim_xmemdup as xmemdup;
pub use reovim_xrealloc as xrealloc;
pub use reovim_xstrdup as xstrdup;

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

/// Frees all cached reusable arena blocks on the current thread.
pub fn reovim_arena_free_reuse_blks() {
    let chains = REUSE_POOL.with(|pool| core::mem::take(&mut *pool.borrow_mut()));
    drop(chains);
}
/// Releases scrollback, memfiles, and arena reuse blocks under re-entrancy guard.
#[cold]
#[inline(never)]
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
/// Allocates `size` bytes (normalized to at least 1), retrying once after OOM recovery.
///
/// Never inline: the allocator of macOS chooses a zone by the address that calls it. With calls from
/// many places, blocks of one size lie in many chunks, which are given back and taken again all the time.
#[inline(never)]
#[unsafe(export_name = "try_malloc")]
pub extern "C" fn reovim_try_malloc(size: usize) -> *mut c_void {
    let allocated = normalize_alloc_size(size);
    let mut result = ops::malloc(allocated);
    if result.is_null() {
        reovim_try_to_free_memory();
        result = ops::malloc(allocated);
    }
    result
}
/// [`reovim_try_malloc`], reporting the failure when it returns null.
#[unsafe(export_name = "verbose_try_malloc")]
pub extern "C" fn reovim_verbose_try_malloc(size: usize) -> *mut c_void {
    let result = reovim_try_malloc(size);
    if result.is_null() {
        reovim_do_outofmem_msg(size);
    }
    result
}
/// Ends the editor as a failed allocation does: E41, the files preserved, exit code 1.
#[cold]
pub fn exit_out_of_memory() -> ! {
    ops::exit(ops::out_of_memory())
}
/// `n` as the `int` nvim keeps a length in. A greater one is out of memory.
#[inline]
pub fn int_length(n: usize) -> i32 {
    i32::try_from(n).unwrap_or_else(|_| exit_out_of_memory())
}
/// Allocates `size` bytes (normalized to at least 1), exiting cleanly on OOM.
#[inline]
fn alloc_or_exit(size: usize) -> *mut c_void {
    let result = reovim_try_malloc(size);
    if result.is_null() {
        exit_out_of_memory();
    }
    result
}
/// Allocates `size` bytes for [`reovim_xfree`] to release, exiting on OOM.
#[unsafe(export_name = "xmalloc")]
pub extern "C" fn reovim_xmalloc(size: usize) -> *mut c_void {
    alloc_or_exit(size)
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
#[unsafe(export_name = "xfree")]
pub unsafe extern "C" fn reovim_xfree(allocation: *mut c_void) {
    if allocation.is_null() {
        return;
    }
    // SAFETY: Caller transfers ownership of `allocation` allocated by the editor allocator.
    unsafe {
        ops::free(allocation);
    }
}
/// Allocates `count * size` zeroed bytes for [`reovim_xfree`] to release, exiting on OOM.
#[unsafe(export_name = "xcalloc")]
pub extern "C" fn reovim_xcalloc(count: usize, size: usize) -> *mut c_void {
    let (count, size) = normalize_calloc_args(count, size);
    let mut result = ops::calloc(count, size);
    if result.is_null() {
        reovim_try_to_free_memory();
        result = ops::calloc(count, size);
    }
    if result.is_null() {
        exit_out_of_memory();
    }
    result
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
#[unsafe(export_name = "xrealloc")]
pub unsafe extern "C" fn reovim_xrealloc(allocation: *mut c_void, size: usize) -> *mut c_void {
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
        exit_out_of_memory();
    }
    result
}
/// Allocates `size` bytes and a NUL after them, exiting on OOM.
#[unsafe(export_name = "xmallocz")]
pub extern "C" fn reovim_xmallocz(size: usize) -> *mut c_void {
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
#[unsafe(export_name = "xmemdupz")]
pub unsafe extern "C" fn reovim_xmemdupz(source: *const c_void, length: usize) -> *mut c_void {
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
/// Duplicates NUL-terminated `text` on the editor heap (`xstrdup`).
#[unsafe(export_name = "xstrdup")]
pub extern "C" fn reovim_xstrdup(text: CStrArg<'_>) -> *mut u8 {
    HeapText::copy_of(text.text().to_bytes()).into_raw()
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
#[unsafe(export_name = "xmemdup")]
pub unsafe extern "C" fn reovim_xmemdup(source: *const c_void, length: usize) -> *mut c_void {
    // SAFETY: Caller guarantees `source` is readable for `length` bytes and `host` is live.
    unsafe {
        let result = reovim_xmalloc(length);
        if length != 0 {
            ptr::copy_nonoverlapping(source.cast::<u8>(), result.cast::<u8>(), length);
        }
        result
    }
}
/// Allocates one `ARENA_BLOCK_SIZE` block for C callers (`alloc_block`).
#[unsafe(export_name = "alloc_block")]
pub extern "C" fn reovim_alloc_block() -> *mut c_void {
    ops::inc_allocated();
    alloc_or_exit(ARENA_BLOCK_SIZE)
}
/// Pure alignment calculation.
pub fn reovim_arena_align_offset(offset: u64) -> usize {
    let alignment = core::mem::size_of::<*mut c_void>().max(core::mem::size_of::<f64>()) as u64;
    offset.wrapping_add(alignment - 1) as usize & !(alignment as usize - 1)
}

/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
#[unsafe(export_name = "free_block")]
pub unsafe extern "C" fn reovim_free_block(block: *mut c_void) {
    if block.is_null() {
        return;
    }
    // SAFETY: caller transfers exclusive ownership of `block`.
    unsafe {
        ops::free(block);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::sync::atomic::Ordering;
    use std::sync::Mutex;

    static OOM_EVENTS: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

    pub(super) fn record_mock_free() {
        OOM_EVENTS.lock().unwrap().push("free");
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
        let free_before = TEST_FREE_CALLS.load(Ordering::SeqCst);
        let empty = HeapText::copy_of(b"");
        assert_eq!(empty.to_bytes_with_nul(), b"\0");
        drop(empty);
        assert_eq!(TEST_FREE_CALLS.load(Ordering::SeqCst), free_before + 1);

        let non_empty = HeapText::copy_of(b"reovim");
        assert_eq!(non_empty.to_bytes_with_nul(), b"reovim\0");
        drop(non_empty);
        assert_eq!(TEST_FREE_CALLS.load(Ordering::SeqCst), free_before + 2);

        OOM_EVENTS.lock().unwrap().clear();
        reovim_arena_free_reuse_blks();
        {
            let mut a1 = Arena::new();
            let mut a2 = Arena::new();
            assert!(a1.is_empty());
            assert_eq!(a1.copy_text(b"one"), b"one");
            assert_eq!(a2.copy_text(b"two"), b"two");
            assert!(!a1.is_empty());
        }
        assert_eq!(reuse_pool_count(), 2);

        ops::MOCK_STATE.trying.store(true, Ordering::SeqCst);
        ops::MOCK_STATE.reported.store(false, Ordering::SeqCst);
        ops::MOCK_STATE.silent.store(0, Ordering::SeqCst);
        let _mock = ops::MockGuard::enter();

        reovim_try_to_free_memory();
        assert!(OOM_EVENTS.lock().unwrap().is_empty());
        assert!(ops::MOCK_STATE.trying.load(Ordering::SeqCst));
        assert_eq!(reuse_pool_count(), 2);

        ops::MOCK_STATE.trying.store(false, Ordering::SeqCst);
        reovim_try_to_free_memory();
        assert_eq!(*OOM_EVENTS.lock().unwrap(), vec!["scrollback", "memfiles"]);
        assert!(!ops::MOCK_STATE.trying.load(Ordering::SeqCst));
        assert_eq!(reuse_pool_count(), 0);
    }

    #[test]
    fn an_arena_outlives_the_pool_at_the_end_of_its_thread() {
        std::thread_local! {
            static LATE: RefCell<Arena> = const { RefCell::new(Arena::new()) };
        }
        // The first use of a thread-local value decides when it is dropped: LATE goes after the pool.
        let ended = std::thread::spawn(|| {
            LATE.with(|late| late.borrow_mut().copy_text(b"kept").len());
            Arena::new().copy_text(b"goes to the pool");
        });
        assert!(ended.join().is_ok());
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

        let mut arena = Arena::new();
        let small = arena.copy_text(b"hello").to_vec();
        assert_eq!(small, b"hello");
        let big = vec![b'x'; ARENA_OVERSIZE_THRESHOLD + 17];
        assert_eq!(arena.copy_text(&big), big.as_slice());
        let aligned = arena.slots::<u64>(4);
        assert_eq!(aligned.as_ptr().addr() % core::mem::align_of::<u64>(), 0);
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
        exit_out_of_memory();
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
    crate::ffi::libc_ext::mi_collect(true);
}

#[cfg(test)]
mod mimalloc_option_tests {
    use mimalloc as _;

    #[test]
    fn purge_delay_index_names_purge_delay() {
        // purge_delay defaults to 10 ms; options 14 and 16 around it default to 1 and 0.
        assert_eq!(
            crate::ffi::libc_ext::mi_option_get(super::MI_OPTION_PURGE_DELAY),
            10
        );
    }
}
