//! Allocation recovery on native memory, and the C names of memory.c.
use crate::cstr_arg::CStrArg;
use core::{cell::Cell, ffi::c_void};

pub use crate::api_arena::Arena;

#[cfg(test)]
static TEST_FREE_CALLS: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);

pub mod ops {
    #[cfg(test)]
    use super::TEST_FREE_CALLS;
    use core::ffi::{CStr, c_void};
    #[cfg(test)]
    use core::{
        cell::Cell,
        ptr,
        sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering},
    };

    #[cfg(test)]
    pub(super) struct TestAllocState {
        pub(super) trying: AtomicBool,
        pub(super) reported: AtomicBool,
        pub(super) silent: AtomicI32,
        pub(super) allocated: AtomicUsize,
    }

    #[cfg(test)]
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

    #[cfg(test)]
    static TEST_STATE: TestAllocState = TestAllocState::new();
    #[cfg(test)]
    pub(super) static MOCK_STATE: TestAllocState = TestAllocState::new();

    #[cfg(test)]
    std::thread_local! {
        static MOCK_MODE: Cell<bool> = const { Cell::new(false) };
    }

    #[cfg(test)]
    pub(super) struct MockGuard;
    #[cfg(test)]
    impl MockGuard {
        pub(super) fn enter() -> Self {
            MOCK_MODE.with(|m| m.set(true));
            Self
        }
    }
    #[cfg(test)]
    impl Drop for MockGuard {
        fn drop(&mut self) {
            MOCK_MODE.with(|m| m.set(false));
        }
    }

    #[cfg(test)]
    #[inline(always)]
    pub(super) fn is_mock() -> bool {
        MOCK_MODE.with(|m| m.get())
    }

    #[cfg(test)]
    #[inline(always)]
    pub(super) fn record_free() {
        if is_mock() {
            super::tests::record_mock_free();
        } else {
            TEST_FREE_CALLS.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[cfg(test)]
    #[inline(always)]
    fn state() -> &'static TestAllocState {
        if is_mock() { &MOCK_STATE } else { &TEST_STATE }
    }

    #[inline(always)]
    pub fn malloc(n: usize) -> *mut c_void {
        #[cfg(test)]
        if is_mock() {
            return ptr::null_mut();
        }
        // SAFETY: `malloc()` takes any size. It is not declared as safe, because rustc knows its type.
        unsafe { crate::ffi::libc_ext::malloc(n) }
    }

    #[inline(always)]
    pub fn calloc(n: usize, size: usize) -> *mut c_void {
        #[cfg(test)]
        if is_mock() {
            return ptr::null_mut();
        }
        crate::ffi::libc_ext::calloc(n, size)
    }

    #[inline(always)]
    pub fn release_scrollback(force: bool) {
        #[cfg(not(test))]
        {
            crate::upcalls::clear_sb_text(force)
        }
        #[cfg(test)]
        if is_mock() {
            super::tests::mock_release_scrollback(force);
        }
    }

    #[inline(always)]
    pub fn release_memfiles() -> bool {
        #[cfg(not(test))]
        {
            crate::upcalls::mf_release_all()
        }
        #[cfg(test)]
        if is_mock() {
            super::tests::mock_release_memfiles()
        } else {
            false
        }
    }

    #[inline(always)]
    pub fn exit(msg: &CStr) -> ! {
        #[cfg(not(test))]
        {
            crate::upcalls::preserve_exit(Some(crate::cstr_arg::CStrArg::new(msg)))
        }
        #[cfg(test)]
        {
            let _ = msg;
            if is_mock() {
                panic!("unexpected oom exit");
            }
            std::process::abort();
        }
    }

    #[inline(always)]
    pub fn report(size: usize) {
        #[cfg(not(test))]
        {
            crate::foundations::memory_retired::reovim_allocation_report(size)
        }
        #[cfg(test)]
        {
            let _ = size;
        }
    }

    #[inline(always)]
    pub fn out_of_memory() -> &'static CStr {
        #[cfg(not(test))]
        {
            crate::errors::E_OUTOFMEM
        }
        #[cfg(test)]
        {
            c"out of memory"
        }
    }

    #[inline(always)]
    pub fn too_large() -> &'static CStr {
        #[cfg(not(test))]
        {
            c"Nvim: Data too large to fit into virtual memory space\n"
        }
        #[cfg(test)]
        {
            c"too large"
        }
    }

    #[inline(always)]
    pub fn try_enter_free() -> bool {
        #[cfg(not(test))]
        {
            crate::foundations::memory_retired::try_enter_free()
        }
        #[cfg(test)]
        {
            !state().trying.swap(true, Ordering::AcqRel)
        }
    }

    #[inline(always)]
    pub fn leave_free() {
        #[cfg(not(test))]
        {
            crate::foundations::memory_retired::leave_free()
        }
        #[cfg(test)]
        {
            state().trying.store(false, Ordering::Release);
        }
    }

    #[inline(always)]
    pub fn mark_outofmem_reported() -> bool {
        #[cfg(not(test))]
        {
            if crate::editor_globals::did_outofmem_msg() {
                return false;
            }
            crate::editor_globals::set_emsg_silent(0);
            crate::editor_globals::set_did_outofmem_msg(true);
            true
        }
        #[cfg(test)]
        {
            let state = state();
            if state.reported.swap(true, Ordering::AcqRel) {
                return false;
            }
            state.silent.store(0, Ordering::Release);
            true
        }
    }

    #[inline(always)]
    pub fn inc_allocated() {
        #[cfg(not(test))]
        {
            crate::editor_globals::inc_arena_alloc_count();
        }
        #[cfg(test)]
        {
            state().allocated.fetch_add(1, Ordering::Relaxed);
        }
    }
}

use crate::c_memory::{self, CArray, CMemory};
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

/// Releases scrollback, memfiles, and arena reuse blocks under re-entrancy guard.
#[cold]
#[inline(never)]
pub fn reovim_try_to_free_memory() {
    if !ops::try_enter_free() {
        return;
    }
    ops::release_scrollback(true);
    ops::release_memfiles();
    crate::api_arena::free_reused();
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
    #[cfg(test)]
    ops::record_free();
    // SAFETY: Caller transfers ownership of `allocation` allocated by the editor allocator.
    unsafe { crate::ffi::libc_ext::free(allocation) };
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
    let try_realloc = || {
        #[cfg(test)]
        if ops::is_mock() {
            return core::ptr::null_mut();
        }
        // SAFETY: Caller transfers ownership of `allocation` to resize via the editor allocator.
        unsafe { crate::ffi::libc_ext::realloc(allocation, size) }
    };
    let mut result = try_realloc();
    if result.is_null() {
        reovim_try_to_free_memory();
        result = try_realloc();
    }
    if result.is_null() {
        exit_out_of_memory();
    }
    result
}
/// Allocates `size` bytes and a NUL after them, exiting on OOM. All of them are zero.
#[unsafe(export_name = "xmallocz")]
pub extern "C" fn reovim_xmallocz(size: usize) -> *mut c_void {
    let Some(total) = checked_nul_alloc_size(size) else {
        ops::exit(ops::too_large());
    };
    reovim_xcalloc(total, 1)
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
#[unsafe(export_name = "xmemdupz")]
pub unsafe extern "C" fn reovim_xmemdupz(source: *const c_void, length: usize) -> *mut c_void {
    let bytes = if length == 0 {
        &[]
    } else {
        // SAFETY: Caller guarantees `source` is readable for `length` bytes.
        unsafe { core::slice::from_raw_parts(source.cast::<u8>(), length) }
    };
    c_memory::text(bytes).cast()
}
/// Duplicates NUL-terminated `text` on the editor heap (`xstrdup`).
#[unsafe(export_name = "xstrdup")]
pub extern "C" fn reovim_xstrdup(text: CStrArg<'_>) -> *mut u8 {
    c_memory::text(text.text().to_bytes())
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
#[unsafe(export_name = "xmemdup")]
pub unsafe extern "C" fn reovim_xmemdup(source: *const c_void, length: usize) -> *mut c_void {
    let bytes = if length == 0 {
        &[]
    } else {
        // SAFETY: Caller guarantees `source` is readable for `length` bytes.
        unsafe { core::slice::from_raw_parts(source.cast::<u8>(), length) }
    };
    let mut copy: CArray<u8> = CArray::NONE;
    copy.append(length, |spare| spare.extend_from_slice(bytes));
    copy.into_raw().cast()
}
/// nvim's `ARENA_BLOCK_SIZE`.
const BLOCK_SIZE: usize = 4096;
/// Allocates one block of that size for C callers (`alloc_block`).
#[unsafe(export_name = "alloc_block")]
pub extern "C" fn reovim_alloc_block() -> *mut c_void {
    ops::inc_allocated();
    alloc_or_exit(BLOCK_SIZE)
}
/// Takes over a block of [`reovim_alloc_block`] and frees it (`free_block`).
#[unsafe(export_name = "free_block")]
pub extern "C" fn reovim_free_block(block: Option<CMemory>) {
    drop(block);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api_arena;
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
        let empty = c_memory::CText::copy_of(b"");
        assert_eq!(empty.to_bytes_with_nul(), b"\0");
        drop(empty);
        assert_eq!(TEST_FREE_CALLS.load(Ordering::SeqCst), free_before + 1);

        let non_empty = c_memory::CText::copy_of(b"reovim");
        assert_eq!(non_empty.to_bytes_with_nul(), b"reovim\0");
        drop(non_empty);
        assert_eq!(TEST_FREE_CALLS.load(Ordering::SeqCst), free_before + 2);

        OOM_EVENTS.lock().unwrap().clear();
        api_arena::free_reused();
        {
            let mut a1 = Arena::new();
            let mut a2 = Arena::new();
            assert!(a1.is_empty());
            assert!(!a1.text(b"one").is_null());
            assert!(!a2.text(b"two").is_null());
            assert!(!a1.is_empty());
        }
        assert_eq!(api_arena::reused_count(), 2);

        ops::MOCK_STATE.trying.store(true, Ordering::SeqCst);
        ops::MOCK_STATE.reported.store(false, Ordering::SeqCst);
        ops::MOCK_STATE.silent.store(0, Ordering::SeqCst);
        let _mock = ops::MockGuard::enter();

        reovim_try_to_free_memory();
        assert!(OOM_EVENTS.lock().unwrap().is_empty());
        assert!(ops::MOCK_STATE.trying.load(Ordering::SeqCst));
        assert_eq!(api_arena::reused_count(), 2);

        ops::MOCK_STATE.trying.store(false, Ordering::SeqCst);
        reovim_try_to_free_memory();
        assert_eq!(*OOM_EVENTS.lock().unwrap(), vec!["scrollback", "memfiles"]);
        assert!(!ops::MOCK_STATE.trying.load(Ordering::SeqCst));
        assert_eq!(api_arena::reused_count(), 0);
    }

    #[test]
    fn sizes_are_never_zero() {
        assert_eq!(normalize_alloc_size(0), 1);
        assert_eq!(normalize_alloc_size(64), 64);
        assert_eq!(normalize_calloc_args(0, 8), (1, 1));
        assert_eq!(normalize_calloc_args(8, 0), (1, 1));
        assert_eq!(normalize_calloc_args(4, 16), (4, 16));
        assert_eq!(checked_nul_alloc_size(0), Some(1));
        assert_eq!(checked_nul_alloc_size(usize::MAX), None);
    }
}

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
    use crate::ffi::libc_ext::{MiOption, NULL_PTR};
    ON_FAILURE.set(OnFailure::PreserveExit);
    exit_on_capacity_overflow();
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        // A 1 GiB reservation costs each QEMU user-mode process about 6 MiB
        // in host bookkeeping. Zero lets mimalloc obtain segments as needed.
        crate::ffi::libc_ext::mi_option_set_default(MiOption::ARENA_RESERVE, 0);
    }
    // The next text of a megabyte takes the pages of the last one. Given back at once, they were asked for and
    // cleared again each time: four times the work of a copy. `give_back()` returns them before a wait.
    crate::ffi::libc_ext::mi_option_set(MiOption::PURGE_DELAY, KEPT_MS);
    _ = GIVE_BACK.set(crate::ffi::libc_ext::mi_collect);
    crate::ffi::libc_ext::mi_register_error(Some(allocation_failed), NULL_PTR);
}

/// How many milliseconds freed memory stays while the editor works.
const KEPT_MS: core::ffi::c_long = 10;

/// `mi_collect()` in an editor. The unit tests of a crate have another allocator and are not linked with mimalloc.
static GIVE_BACK: std::sync::OnceLock<extern "C" fn(bool)> = std::sync::OnceLock::new();

/// Returns freed memory to the system: all of it, or what was freed longer than [`KEPT_MS`] ago.
pub fn give_back(all: bool) {
    if let Some(collect) = GIVE_BACK.get() {
        collect(all);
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
            crate::ffi::libc_ext::mi_option_get(crate::ffi::libc_ext::MiOption::PURGE_DELAY),
            10
        );
    }
}
