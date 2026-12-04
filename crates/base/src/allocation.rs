//! Allocation recovery, arena ownership and linked-list merging on native memory.
use core::{
    ffi::{CStr, c_void},
    ptr,
};
// C string primitives preserve terminated/bounded reads, including page boundaries.
use crate::ffi::libc_ext::{strcmp, strncmp, strncpy};

#[repr(C)]
pub struct Block {
    pub previous: *mut Block,
}
#[repr(C)]
pub struct Arena {
    pub block: *mut u8,
    pub position: usize,
    pub size: usize,
}
#[repr(C)]
pub struct AllocationHost(pub u8);

#[cfg(not(test))]
impl AllocationHost {
    #[inline(always)]
    pub unsafe fn malloc(&self, n: usize) -> *mut c_void {
        #[cfg(feature = "alloc-hooks")]
        unsafe {
            (crate::foundations::memory_retired::mem_malloc)(n)
        }
        #[cfg(not(feature = "alloc-hooks"))]
        unsafe {
            crate::ffi::libc_ext::malloc(n)
        }
    }

    #[inline(always)]
    pub unsafe fn calloc(&self, n: usize, size: usize) -> *mut c_void {
        #[cfg(feature = "alloc-hooks")]
        unsafe {
            (crate::foundations::memory_retired::mem_calloc)(n, size)
        }
        #[cfg(not(feature = "alloc-hooks"))]
        unsafe {
            crate::ffi::libc_ext::calloc(n, size)
        }
    }

    #[inline(always)]
    pub unsafe fn realloc(&self, p: *mut c_void, n: usize) -> *mut c_void {
        #[cfg(feature = "alloc-hooks")]
        unsafe {
            (crate::foundations::memory_retired::mem_realloc)(p, n)
        }
        #[cfg(not(feature = "alloc-hooks"))]
        unsafe {
            crate::ffi::libc_ext::realloc(p, n)
        }
    }

    #[inline(always)]
    pub unsafe fn free(&self, p: *mut c_void) {
        #[cfg(feature = "alloc-hooks")]
        unsafe {
            (crate::foundations::memory_retired::mem_free)(p)
        }
        #[cfg(not(feature = "alloc-hooks"))]
        unsafe {
            crate::ffi::libc_ext::free(p)
        }
    }

    #[inline(always)]
    pub unsafe fn release_scrollback(&self, force: bool) {
        unsafe { crate::foundations::memory_retired::release_scrollback(force) }
    }

    #[inline(always)]
    pub unsafe fn release_memfiles(&self) -> bool {
        unsafe { crate::upcalls::mf_release_all() }
    }

    #[inline(always)]
    pub unsafe fn exit(&self, msg: *const u8) -> ! {
        unsafe { crate::upcalls::preserve_exit(msg.cast()) }
    }

    #[inline(always)]
    pub unsafe fn report(&self, size: usize) {
        unsafe { crate::foundations::memory_retired::reovim_allocation_report(size) }
    }

    #[inline(always)]
    pub fn out_of_memory(&self) -> *const u8 {
        (&raw const crate::startup::globals_retired::e_outofmem).cast::<u8>()
    }

    #[inline(always)]
    pub fn too_large(&self) -> *const u8 {
        c"Nvim: Data too large to fit into virtual memory space\n"
            .as_ptr()
            .cast()
    }

    #[inline(always)]
    pub fn trying(&self) -> *mut bool {
        crate::foundations::memory_retired::trying_ptr()
    }

    #[inline(always)]
    pub fn reported(&self) -> *mut bool {
        (&raw mut crate::startup::globals_retired::did_outofmem_msg).cast::<bool>()
    }

    #[inline(always)]
    pub fn silent(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::emsg_silent).cast::<i32>()
    }

    #[inline(always)]
    pub fn reuse(&self) -> *mut *mut Block {
        crate::foundations::memory_retired::reuse_ptr()
    }

    #[inline(always)]
    pub fn reused(&self) -> *mut usize {
        crate::foundations::memory_retired::reused_ptr()
    }

    #[inline(always)]
    pub fn allocated(&self) -> *mut usize {
        (&raw mut crate::startup::globals_retired::arena_alloc_count).cast::<usize>()
    }
}

#[cfg(test)]
static TEST_FREE_CALLS: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);

#[cfg(test)]
mod test_impl {
    use super::{AllocationHost, Block, TEST_FREE_CALLS};
    use crate::ffi::libc_ext::{calloc, free, malloc, realloc};
    use core::{ffi::c_void, ptr, sync::atomic::Ordering};

    static mut TRYING: bool = false;
    static mut REPORTED: bool = false;
    static mut SILENT: i32 = 0;
    static mut REUSE: *mut Block = ptr::null_mut();
    static mut REUSED: usize = 0;
    static mut ALLOCATED: usize = 0;

    pub(super) static mut MOCK_TRYING: bool = false;
    pub(super) static mut MOCK_REPORTED: bool = false;
    pub(super) static mut MOCK_SILENT: i32 = 0;
    pub(super) static mut MOCK_REUSE: *mut Block = ptr::null_mut();
    pub(super) static mut MOCK_REUSED: usize = 0;
    pub(super) static mut MOCK_ALLOCATED: usize = 0;

    pub(super) static TEST_HOST: AllocationHost = AllocationHost(0);

    impl AllocationHost {
        #[inline(always)]
        pub(crate) unsafe fn malloc(&self, n: usize) -> *mut c_void {
            if self.0 == 1 {
                ptr::null_mut()
            } else {
                unsafe { malloc(n) }
            }
        }

        #[inline(always)]
        pub(crate) unsafe fn calloc(&self, n: usize, size: usize) -> *mut c_void {
            if self.0 == 1 {
                ptr::null_mut()
            } else {
                unsafe { calloc(n, size) }
            }
        }

        #[inline(always)]
        pub(crate) unsafe fn realloc(&self, p: *mut c_void, n: usize) -> *mut c_void {
            if self.0 == 1 {
                ptr::null_mut()
            } else {
                unsafe { realloc(p, n) }
            }
        }

        #[inline(always)]
        pub(crate) unsafe fn free(&self, p: *mut c_void) {
            if self.0 == 1 {
                unsafe { super::tests::mock_free_block(p) };
            } else {
                TEST_FREE_CALLS.fetch_add(1, Ordering::SeqCst);
                unsafe { free(p) };
            }
        }

        #[inline(always)]
        pub(crate) unsafe fn release_scrollback(&self, force: bool) {
            if self.0 == 1 {
                super::tests::mock_release_scrollback(force);
            }
        }

        #[inline(always)]
        pub(crate) unsafe fn release_memfiles(&self) -> bool {
            if self.0 == 1 {
                super::tests::mock_release_memfiles()
            } else {
                false
            }
        }

        #[inline(always)]
        pub(crate) unsafe fn exit(&self, _msg: *const u8) -> ! {
            if self.0 == 1 {
                panic!("unexpected oom exit");
            }
            std::process::abort();
        }

        #[inline(always)]
        pub(crate) unsafe fn report(&self, _size: usize) {}

        #[inline(always)]
        pub(crate) fn out_of_memory(&self) -> *const u8 {
            c"out of memory".as_ptr().cast()
        }

        #[inline(always)]
        pub(crate) fn too_large(&self) -> *const u8 {
            c"too large".as_ptr().cast()
        }

        #[inline(always)]
        pub(crate) fn trying(&self) -> *mut bool {
            if self.0 == 1 {
                &raw mut MOCK_TRYING
            } else {
                &raw mut TRYING
            }
        }

        #[inline(always)]
        pub(crate) fn reported(&self) -> *mut bool {
            if self.0 == 1 {
                &raw mut MOCK_REPORTED
            } else {
                &raw mut REPORTED
            }
        }

        #[inline(always)]
        pub(crate) fn silent(&self) -> *mut i32 {
            if self.0 == 1 {
                &raw mut MOCK_SILENT
            } else {
                &raw mut SILENT
            }
        }

        #[inline(always)]
        pub(crate) fn reuse(&self) -> *mut *mut Block {
            if self.0 == 1 {
                &raw mut MOCK_REUSE
            } else {
                &raw mut REUSE
            }
        }

        #[inline(always)]
        pub(crate) fn reused(&self) -> *mut usize {
            if self.0 == 1 {
                &raw mut MOCK_REUSED
            } else {
                &raw mut REUSED
            }
        }

        #[inline(always)]
        pub(crate) fn allocated(&self) -> *mut usize {
            if self.0 == 1 {
                &raw mut MOCK_ALLOCATED
            } else {
                &raw mut ALLOCATED
            }
        }
    }
}

#[cfg(test)]
unsafe fn test_host() -> *const AllocationHost {
    &raw const test_impl::TEST_HOST
}

#[inline]
pub fn host() -> *const AllocationHost {
    #[cfg(not(test))]
    {
        &raw const crate::foundations::memory_retired::reovim_allocation_host
    }
    #[cfg(test)]
    {
        unsafe { test_host() }
    }
}

#[inline]
pub unsafe fn xmalloc(size: usize) -> *mut c_void {
    unsafe { reovim_xmalloc(size, host()) }
}

#[inline]
pub unsafe fn xcalloc(count: usize, size: usize) -> *mut c_void {
    unsafe { reovim_xcalloc(count, size, host()) }
}

#[inline]
pub unsafe fn xrealloc(ptr: *mut c_void, size: usize) -> *mut c_void {
    unsafe { reovim_xrealloc(ptr, size, host()) }
}

#[inline]
pub unsafe fn xfree(ptr: *mut c_void) {
    if !ptr.is_null() {
        unsafe { reovim_xfree(ptr, host()) };
    }
}

#[inline]
pub unsafe fn xstrdup(s: *const u8) -> *mut u8 {
    unsafe { reovim_xstrdup(s, host()) }
}

#[inline]
pub unsafe fn xmemdup(data: *const c_void, len: usize) -> *mut c_void {
    unsafe { reovim_xmemdup(data, len, host()) }
}

#[inline]
pub unsafe fn xmemdupz(data: *const c_void, len: usize) -> *mut u8 {
    unsafe { reovim_xmemdupz(data, len, host()).cast() }
}

/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_arena_free_reuse_blks(host: *const AllocationHost) {
    unsafe {
        let h = &*host;
        while *h.reused() > 0 {
            let block = *h.reuse();
            *h.reuse() = (*block).previous;
            h.free(block.cast());
            *h.reused() -= 1;
        }
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_try_to_free_memory(host: *const AllocationHost) {
    unsafe {
        let h = &*host;
        if *h.trying() {
            return;
        }
        *h.trying() = true;
        h.release_scrollback(true);
        h.release_memfiles();
        reovim_arena_free_reuse_blks(h);
        *h.trying() = false;
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_do_outofmem_msg(size: usize, host: *const AllocationHost) {
    unsafe {
        let h = &*host;
        if *h.reported() {
            return;
        }
        *h.silent() = 0;
        *h.reported() = true;
        h.report(size);
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_try_malloc(
    size: usize,
    host: *const AllocationHost,
) -> *mut c_void {
    unsafe {
        let h = &*host;
        let allocated = size.max(1);
        let mut result = h.malloc(allocated);
        if result.is_null() {
            reovim_try_to_free_memory(h);
            result = h.malloc(allocated);
        }
        result
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_verbose_try_malloc(
    size: usize,
    host: *const AllocationHost,
) -> *mut c_void {
    unsafe {
        let h = &*host;
        let result = reovim_try_malloc(size, h);
        if result.is_null() {
            reovim_do_outofmem_msg(size, h);
        }
        result
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_xmalloc(size: usize, host: *const AllocationHost) -> *mut c_void {
    unsafe {
        let h = &*host;
        let result = reovim_try_malloc(size, h);
        if result.is_null() {
            h.exit(h.out_of_memory());
        }
        result
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_xfree(allocation: *mut c_void, host: *const AllocationHost) {
    unsafe {
        let h = &*host;
        h.free(allocation);
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_xcalloc(
    count: usize,
    size: usize,
    host: *const AllocationHost,
) -> *mut c_void {
    unsafe {
        let h = &*host;
        let (count, size) = if count != 0 && size != 0 {
            (count, size)
        } else {
            (1, 1)
        };
        let mut result = h.calloc(count, size);
        if result.is_null() {
            reovim_try_to_free_memory(h);
            result = h.calloc(count, size);
            if result.is_null() {
                h.exit(h.out_of_memory());
            }
        }
        result
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_xrealloc(
    allocation: *mut c_void,
    size: usize,
    host: *const AllocationHost,
) -> *mut c_void {
    unsafe {
        let h = &*host;
        let size = size.max(1);
        let mut result = h.realloc(allocation, size);
        if result.is_null() {
            reovim_try_to_free_memory(h);
            result = h.realloc(allocation, size);
            if result.is_null() {
                h.exit(h.out_of_memory());
            }
        }
        result
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_xmallocz(size: usize, host: *const AllocationHost) -> *mut c_void {
    unsafe {
        let h = &*host;
        let total = size.wrapping_add(1);
        if total < size {
            h.exit(h.too_large());
        }
        let result = reovim_xmalloc(total, h);
        *result.cast::<u8>().add(size) = 0;
        result
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_xmemdupz(
    source: *const c_void,
    length: usize,
    host: *const AllocationHost,
) -> *mut c_void {
    unsafe {
        let h = &*host;
        let result = reovim_xmallocz(length, h);
        if length != 0 {
            ptr::copy_nonoverlapping(source.cast::<u8>(), result.cast::<u8>(), length);
        }
        result
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_xmemcpyz(
    destination: *mut c_void,
    source: *const c_void,
    length: usize,
    host: *const AllocationHost,
) -> *mut c_void {
    unsafe {
        let h = &*host;
        let _ = h;
        if length != 0 {
            ptr::copy_nonoverlapping(source.cast::<u8>(), destination.cast::<u8>(), length);
        }
        *destination.cast::<u8>().add(length) = 0;
        destination
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_xstrnlen(
    text: *const u8,
    maximum: usize,
    host: *const AllocationHost,
) -> usize {
    unsafe {
        let h = &*host;
        let _ = h;
        let mut length = 0;
        while length < maximum && *text.add(length) != 0 {
            length += 1;
        }
        length
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_xstpcpy(
    destination: *mut u8,
    source: *const u8,
    host: *const AllocationHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        let _ = h;
        let length = CStr::from_ptr(source.cast()).count_bytes();
        ptr::copy_nonoverlapping(source, destination, length + 1);
        destination.add(length)
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_xstrdup(text: *const u8, host: *const AllocationHost) -> *mut u8 {
    unsafe {
        let h = &*host;
        reovim_xmemdupz(text.cast(), CStr::from_ptr(text.cast()).count_bytes(), h).cast()
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_xstrdupnul(
    text: *const u8,
    host: *const AllocationHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        if text.is_null() {
            reovim_xmallocz(0, h).cast()
        } else {
            reovim_xstrdup(text, h)
        }
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_xmemrchr(
    source: *const c_void,
    character: u8,
    length: usize,
    host: *const AllocationHost,
) -> *mut c_void {
    unsafe {
        let h = &*host;
        let _ = h;
        for index in (0..length).rev() {
            if *source.cast::<u8>().add(index) == character {
                return source.cast::<u8>().add(index).cast_mut().cast();
            }
        }
        ptr::null_mut()
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_xstrndup(
    text: *const u8,
    length: usize,
    host: *const AllocationHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        reovim_xmemdupz(text.cast(), reovim_xstrnlen(text, length, h), h).cast()
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_xmemdup(
    source: *const c_void,
    length: usize,
    host: *const AllocationHost,
) -> *mut c_void {
    unsafe {
        let h = &*host;
        let result = reovim_xmalloc(length, h);
        if length != 0 {
            ptr::copy_nonoverlapping(source.cast::<u8>(), result.cast::<u8>(), length);
        }
        result
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_strequal(
    a: *const u8,
    b: *const u8,
    host: *const AllocationHost,
) -> bool {
    unsafe {
        let h = &*host;
        let _ = h;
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
pub unsafe extern "C" fn reovim_strnequal(
    a: *const u8,
    b: *const u8,
    maximum: usize,
    host: *const AllocationHost,
) -> bool {
    unsafe {
        let h = &*host;
        let _ = h;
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
pub unsafe extern "C" fn reovim_time_to_bytes(
    time: i64,
    output: *mut u8,
    host: *const AllocationHost,
) {
    unsafe {
        let h = &*host;
        let _ = h;
        ptr::copy_nonoverlapping((time as u64).to_be_bytes().as_ptr(), output, 8);
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_arena_finish(
    arena: *mut Arena,
    host: *const AllocationHost,
) -> *mut Block {
    unsafe {
        let h = &*host;
        let _ = h;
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
pub unsafe extern "C" fn reovim_alloc_block(host: *const AllocationHost) -> *mut c_void {
    unsafe {
        let h = &*host;
        if *h.reused() > 0 {
            let result = *h.reuse();
            *h.reuse() = (*result).previous;
            *h.reused() -= 1;
            result.cast()
        } else {
            *h.allocated() += 1;
            reovim_xmalloc(4096, h)
        }
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_arena_align_offset(
    offset: u64,
    host: *const AllocationHost,
) -> usize {
    unsafe {
        let h = &*host;
        let _ = h;
        let alignment = core::mem::size_of::<*mut c_void>().max(core::mem::size_of::<f64>()) as u64;
        offset.wrapping_add(alignment - 1) as usize & !(alignment as usize - 1)
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_arena_alloc_block(arena: *mut Arena, host: *const AllocationHost) {
    unsafe {
        let h = &*host;
        let previous = (*arena).block.cast::<Block>();
        (*arena).block = reovim_alloc_block(h).cast();
        // A fresh block starts aligned at offset zero; reserve its fixed header directly.
        (*arena).position = core::mem::size_of::<Block>();
        (*arena).size = 4096;
        (*(*arena).block.cast::<Block>()).previous = previous;
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_arena_alloc(
    arena: *mut Arena,
    size: usize,
    align: bool,
    host: *const AllocationHost,
) -> *mut c_void {
    unsafe {
        if arena.is_null() {
            return arena_malloc(size, host);
        }
        if !(*arena).block.is_null() {
            let position = if align {
                reovim_arena_align_offset((*arena).position as u64, host)
            } else {
                (*arena).position
            };
            if position.wrapping_add(size) <= (*arena).size {
                let result = (*arena).block.add(position);
                (*arena).position = position.wrapping_add(size);
                return result.cast();
            }
        }
        arena_alloc_slow(arena, size, align, host)
    }
}

// Keep malloc recovery code out of the small normal arena path.
#[inline(never)]
unsafe fn arena_malloc(size: usize, host: *const AllocationHost) -> *mut c_void {
    unsafe { reovim_xmalloc(size, &*host) }
}

#[cold]
#[inline(never)]
unsafe fn arena_alloc_slow(
    arena: *mut Arena,
    size: usize,
    align: bool,
    host: *const AllocationHost,
) -> *mut c_void {
    unsafe {
        let h = &*host;
        if (*arena).block.is_null() {
            reovim_arena_alloc_block(arena, h);
        }
        let mut position = if align {
            reovim_arena_align_offset((*arena).position as u64, h)
        } else {
            (*arena).position
        };
        if position.wrapping_add(size) > (*arena).size {
            if size > (4096 - core::mem::size_of::<Block>()) >> 1 {
                *h.allocated() += 1;
                let header = if align {
                    reovim_arena_align_offset(core::mem::size_of::<Block>() as u64, h)
                } else {
                    core::mem::size_of::<Block>()
                };
                let allocation = reovim_xmalloc(size.wrapping_add(header), h).cast::<u8>();
                let current = (*arena).block.cast::<Block>();
                let block = allocation.cast::<Block>();
                (*block).previous = (*current).previous;
                (*current).previous = block;
                return allocation.add(header).cast();
            } else {
                reovim_arena_alloc_block(arena, h);
                position = if align {
                    reovim_arena_align_offset((*arena).position as u64, h)
                } else {
                    (*arena).position
                };
            }
        }
        let result = (*arena).block.add(position);
        (*arena).position = position.wrapping_add(size);
        result.cast()
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_free_block(block: *mut c_void, host: *const AllocationHost) {
    unsafe {
        let h = &*host;
        if *h.reused() < 4 {
            let block = block.cast::<Block>();
            (*block).previous = *h.reuse();
            *h.reuse() = block;
            *h.reused() += 1;
        } else {
            h.free(block);
        }
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_arena_mem_free(memory: *mut Block, host: *const AllocationHost) {
    unsafe {
        let h = &*host;
        let mut block = memory;
        if !block.is_null() {
            let first = block;
            block = (*block).previous;
            reovim_free_block(first.cast(), h);
        }
        while !block.is_null() {
            let next = (*block).previous;
            h.free(block.cast());
            block = next;
        }
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_arena_allocz(
    arena: *mut Arena,
    size: usize,
    host: *const AllocationHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        let result = reovim_arena_alloc(arena, size.wrapping_add(1), false, h).cast::<u8>();
        *result.add(size) = 0;
        result
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_arena_memdupz(
    arena: *mut Arena,
    text: *const u8,
    size: usize,
    host: *const AllocationHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        let result = reovim_arena_allocz(arena, size, h);
        ptr::copy_nonoverlapping(text, result, size);
        result
    }
}
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_arena_strdup(
    arena: *mut Arena,
    text: *const u8,
    host: *const AllocationHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        reovim_arena_memdupz(arena, text, CStr::from_ptr(text.cast()).count_bytes(), h)
    }
}
pub type Get = unsafe extern "C" fn(*mut c_void) -> *mut c_void;
pub type Set = unsafe extern "C" fn(*mut c_void, *mut c_void);
pub type Compare = unsafe extern "C" fn(*mut c_void, *mut c_void) -> i32;
/// # Safety
/// Native storage, exclusive state and host services obey this function's ownership contract.
pub unsafe extern "C" fn reovim_mergesort_list(
    head: *mut c_void,
    get_next: Get,
    set_next: Set,
    get_previous: Get,
    set_previous: Set,
    compare: Compare,
    host: *const AllocationHost,
) -> *mut c_void {
    unsafe {
        let h = &*host;
        let _ = h;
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
pub unsafe extern "C" fn reovim_xstrnsave(
    text: *const u8,
    length: usize,
    host: *const AllocationHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        let result = reovim_xmallocz(length, h).cast::<u8>();
        if length > 16 {
            // Copy and pad together instead of scanning the whole prefix before copying it.
            strncpy(result, text, length);
        } else {
            let copied = reovim_xstrnlen(text, length, h);
            ptr::copy_nonoverlapping(text, result, copied);
            result.add(copied).write_bytes(0, length - copied);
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
            test_impl::MOCK_TRYING = true;
            test_impl::MOCK_REPORTED = false;
            test_impl::MOCK_SILENT = 0;
            test_impl::MOCK_REUSE = b2;
            test_impl::MOCK_REUSED = 2;
            test_impl::MOCK_ALLOCATED = 2;
            let host = AllocationHost(1);

            reovim_try_to_free_memory(&raw const host);
            assert!(OOM_EVENTS.lock().unwrap().is_empty());
            assert!(ptr::read(&raw const test_impl::MOCK_TRYING));
            assert_eq!(ptr::read(&raw const test_impl::MOCK_REUSED), 2);

            test_impl::MOCK_TRYING = false;
            reovim_try_to_free_memory(&raw const host);
            assert_eq!(
                *OOM_EVENTS.lock().unwrap(),
                vec!["scrollback", "memfiles", "free", "free"]
            );
            assert!(!ptr::read(&raw const test_impl::MOCK_TRYING));
            assert_eq!(ptr::read(&raw const test_impl::MOCK_REUSED), 0);
            assert!(ptr::read(&raw const test_impl::MOCK_REUSE).is_null());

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
}

/// `mi_option_purge_delay` in mimalloc v2's `mi_option_t` (`include/mimalloc.h`).
/// libmimalloc-sys 0.1.44 binds no constant for it; the test below pins it.
const MI_OPTION_PURGE_DELAY: i32 = 15;
/// `mi_option_arena_reserve` in mimalloc v2's `mi_option_t`, in KiB.
const MI_OPTION_ARENA_RESERVE: i32 = 23;

/// Configures mimalloc before the editor's first Rust allocations.
pub fn configure_startup_allocator() {
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        // A 1 GiB reservation costs each QEMU user-mode process about 6 MiB
        // in host bookkeeping. Zero lets mimalloc obtain segments as needed.
        // SAFETY: this only sets an option default, before other threads start.
        unsafe { crate::ffi::libc_ext::mi_option_set_default(MI_OPTION_ARENA_RESERVE, 0) };
    }
    // Return freed pages immediately rather than after the default 10 ms.
    // SAFETY: setting a mimalloc option only stores an integer.
    unsafe { crate::ffi::libc_ext::mi_option_set(MI_OPTION_PURGE_DELAY, 0) };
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
