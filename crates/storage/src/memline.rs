//! Cached lines and block-tree traversal compose the Rust memfile controller directly.
use crate::memfile::{self, Block, Host as MemfileHost, MemFile};
use crate::upcalls::{
    reovim_upcall_l2_ml_curbuf_ptr, reovim_upcall_l2_ml_error, reovim_upcall_l2_ml_get_fileformat,
    reovim_upcall_l2_ml_inhibit_ptr, reovim_upcall_l2_ml_open_buffer,
    reovim_upcall_l2_ml_utf_head_off, reovim_upcall_l2_ml_utfc_ptr2len,
};
use reovim_base::{
    Position,
    allocation::{AllocationHost, reovim_xfree, reovim_xmemdup, reovim_xmemdupz, reovim_xrealloc},
    garray::string_len,
    text_unicode::reovim_text_utflen,
};

use core::sync::atomic::{AtomicBool, AtomicI32, AtomicPtr, Ordering};

static LOWEST_MARKED: AtomicI32 = AtomicI32::new(0);
static RECURSIVE: AtomicI32 = AtomicI32::new(0);
static QUESTIONS: [u8; 4] = *b"???\0";
static FLUSHING: AtomicBool = AtomicBool::new(false);
static LAST_BUFFER: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static LAST_LINE: AtomicI32 = AtomicI32::new(0);
static LAST_CHUNK_LINE: AtomicI32 = AtomicI32::new(0);
static LAST_CHUNK: AtomicI32 = AtomicI32::new(0);
use core::{ffi::c_void, mem, ptr};
const MARK: u32 = 1 << 31;
pub const MASK: u32 = !MARK;
pub const DATA: u16 = 0x6461;
pub const POINTER: u16 = 0x7074;
// `buf_T` field offsets (buffer_defs.h).
const B_PREV_LINE_COUNT: usize = 12648;
pub const B_FLUSH_COUNT: usize = 12744;

static EDIT_GENERATION: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

#[inline]
pub fn edit_generation() -> u64 {
    EDIT_GENERATION.load(core::sync::atomic::Ordering::Relaxed)
}

#[inline]
fn bump_edit_generation() {
    EDIT_GENERATION.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
}
const B_DELETED_CODEPOINTS: usize = 12728;
const B_DELETED_CODEUNITS: usize = 12736;
const B_UPDATE_NEED_CODEPOINTS: usize = 12704;
const B_UPDATE_CHANNELS_SIZE: usize = 12656;
const B_UPDATE_CALLBACKS_SIZE: usize = 12680;
pub const B_P_FIXEOL: usize = 10384;
pub const B_P_BIN: usize = 10136;
pub const B_P_EOL: usize = 10380;
#[repr(C)]
pub struct Stack {
    pub number: i64,
    pub low: i32,
    pub high: i32,
    pub index: i32,
}
#[repr(C)]
pub struct Chunk {
    pub lines: i32,
    pub bytes: i32,
}
#[repr(C)]
pub struct Lines {
    pub count: i32,
    pub file: *mut MemFile,
    pub stack: *mut Stack,
    pub top: i32,
    pub capacity: i32,
    pub flags: i32,
    pub text_length: i32,
    pub number: i32,
    pub text: *mut u8,
    pub byte_offset: usize,
    pub fileformat: i32,
    pub locked: *mut Block,
    pub low: i32,
    pub high: i32,
    pub added: i32,
    pub chunks: *mut Chunk,
    pub chunk_capacity: i32,
    pub chunk_count: i32,
}
#[repr(C)]
pub struct Entry {
    pub number: i64,
    pub count: i32,
    pub old_line: i32,
    pub pages: i32,
}
#[repr(C)]
pub struct PointerBlock {
    pub id: u16,
    pub count: u16,
    pub maximum: u16,
    pub entries: [Entry; 0],
}
#[repr(C)]
pub struct DataBlock {
    pub id: u16,
    pub free: u32,
    pub start: u32,
    pub end: u32,
    pub count: i64,
    pub indices: [u32; 0],
}
/// `offsetof(buf_T, b_ml)`.
pub const LINES_OFFSET: usize = 8;
/// `offsetof(buf_T, b_prev_line_count)`.
pub const PREVIOUS_LINES: usize = 12648;
/// `offsetof(buf_T, deleted_bytes)`.
pub const DELETED_BYTES: usize = 12712;
/// `offsetof(buf_T, deleted_bytes2)`.
pub const DELETED_BYTES2: usize = 12720;

#[repr(C)]
pub struct Host(pub u8);

impl Host {
    #[inline(always)]
    pub fn memfile(&self) -> *const MemfileHost {
        &raw const crate::memfile::reovim_memfile_host
    }
    #[inline(always)]
    pub fn allocation(&self) -> *const AllocationHost {
        &raw const reovim_base::memory_retired::reovim_allocation_host
    }
    #[inline(always)]
    pub fn current(&self) -> *mut *mut c_void {
        // SAFETY: Delegates to `reovim_upcall_l2_ml_curbuf_ptr`.
        unsafe { reovim_upcall_l2_ml_curbuf_ptr() }
    }
    #[inline(always)]
    pub fn inhibit(&self) -> *const i32 {
        // SAFETY: Delegates to `reovim_upcall_l2_ml_inhibit_ptr`.
        unsafe { reovim_upcall_l2_ml_inhibit_ptr() }
    }
    #[inline(always)]
    pub fn recursive(&self) -> i32 {
        RECURSIVE.load(Ordering::Relaxed)
    }
    #[inline(always)]
    pub fn add_recursive(&self, delta: i32) {
        RECURSIVE.fetch_add(delta, Ordering::Relaxed);
    }
    #[inline(always)]
    pub fn questions(&self) -> *mut u8 {
        QUESTIONS.as_ptr().cast_mut()
    }
    #[inline(always)]
    pub fn flushing(&self) -> bool {
        FLUSHING.load(Ordering::Relaxed)
    }
    #[inline(always)]
    pub fn set_flushing(&self, v: bool) {
        FLUSHING.store(v, Ordering::Relaxed);
    }
    #[inline(always)]
    pub fn lowest(&self) -> i32 {
        LOWEST_MARKED.load(Ordering::Relaxed)
    }
    #[inline(always)]
    pub fn set_lowest(&self, v: i32) {
        LOWEST_MARKED.store(v, Ordering::Relaxed);
    }
    #[inline(always)]
    pub fn last_buffer(&self) -> *mut c_void {
        LAST_BUFFER.load(Ordering::Relaxed)
    }
    #[inline(always)]
    pub fn set_last_buffer(&self, b: *mut c_void) {
        LAST_BUFFER.store(b, Ordering::Relaxed);
    }
    #[inline(always)]
    pub fn clear_last_buffer(&self) {
        LAST_BUFFER.store(ptr::null_mut(), Ordering::Relaxed);
    }
    #[inline(always)]
    pub fn last_line(&self) -> i32 {
        LAST_LINE.load(Ordering::Relaxed)
    }
    #[inline(always)]
    pub fn set_last_line(&self, v: i32) {
        LAST_LINE.store(v, Ordering::Relaxed);
    }
    #[inline(always)]
    pub fn last_chunk_line(&self) -> i32 {
        LAST_CHUNK_LINE.load(Ordering::Relaxed)
    }
    #[inline(always)]
    pub fn set_last_chunk_line(&self, v: i32) {
        LAST_CHUNK_LINE.store(v, Ordering::Relaxed);
    }
    #[inline(always)]
    pub fn last_chunk(&self) -> i32 {
        LAST_CHUNK.load(Ordering::Relaxed)
    }
    #[inline(always)]
    pub fn set_last_chunk(&self, v: i32) {
        LAST_CHUNK.store(v, Ordering::Relaxed);
    }
    #[inline(always)]
    pub const fn allocate_lines(&self) -> bool {
        false
    }
}
pub unsafe fn field<T>(b: *mut c_void, o: usize) -> *mut T {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe { b.cast::<u8>().add(o).cast() }
}
pub unsafe fn lines(b: *mut c_void, _h: &Host) -> *mut Lines {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe { field(b, LINES_OFFSET) }
}
pub unsafe fn indices(d: *mut DataBlock) -> *mut u32 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe { ptr::addr_of_mut!((*d).indices).cast() }
}
pub unsafe fn entries(p: *mut PointerBlock) -> *mut Entry {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe { ptr::addr_of_mut!((*p).entries).cast() }
}
unsafe fn error_line(b: *mut c_void, n: i32, h: &Host) -> *mut u8 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        let l = lines(b, h);
        (*l).text_length = 4;
        (*l).number = n;
        h.questions()
    }
}
/// # Safety
/// Buffer and host fields are live; cached text may be invalidated by the original flush/read sequence.
pub unsafe extern "C-unwind" fn reovim_ml_get_impl(
    b: *mut c_void,
    n: i32,
    change: bool,
    host: *const Host,
) -> *mut u8 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        let h = &*host;
        let l = lines(b, h);
        // The existing cache is valid only after the original range/file checks.
        // Read hits perform no callback, flush, ownership change or retained lookup.
        // SAFETY: `l` points into the live buffer `b`; the reference ends with this check.
        if !change && read_cache_hit(&*l, n, h) {
            return (*l).text;
        }
        ml_get_impl_slow(b, n, change, h)
    }
}

/// Whether `reovim_ml_get_impl(.., n, false, ..)` would return the cached line as is.
#[inline(always)]
fn read_cache_hit(l: &Lines, n: i32, h: &Host) -> bool {
    !l.file.is_null()
        && n <= l.count
        && l.number == n.max(1)
        && (!h.allocate_lines() || l.flags & (2 | 16) != 0)
}

/// `reovim_ml_get_impl(b, n, false)` followed by `reovim_ml_get_length(b, n)`.
/// When the second lookup would be a read-cache hit (the usual case) its result
/// is read from the cache directly instead of walking the lookup again; every
/// other case runs the original two calls, so results and side effects match.
///
/// # Safety
/// Same contract as `reovim_ml_get_impl` / `reovim_ml_get_length`.
#[inline]
pub unsafe fn ml_get_with_length(b: *mut c_void, n: i32, host: *const Host) -> (*mut u8, i32) {
    // SAFETY: the caller upholds the contract of the two calls this replaces: `b` is a
    // live buffer and `host` a live memline host for the whole call.
    unsafe {
        let h = &*host;
        let text = reovim_ml_get_impl(b, n, false, h);
        let l = lines(b, h);
        if !read_cache_hit(&*l, n, h) {
            return (text, reovim_ml_get_length(b, n, h));
        }
        // Mirrors reovim_ml_get_length, whose own ml_get_impl would return (*l).text.
        // A cache hit means `(*l).text` is the terminated cached line `n`, so its first
        // byte is readable.
        let len = if *(*l).text == 0 {
            0
        } else {
            assert!((*l).text_length > 0);
            (*l).text_length - 1
        };
        (text, len)
    }
}

#[inline(never)]
unsafe fn ml_get_impl_slow(b: *mut c_void, mut n: i32, change: bool, host: *const Host) -> *mut u8 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        let h = &*host;
        let l = lines(b, h);
        if (*l).file.is_null() {
            (*l).text_length = 1;
            return c"".as_ptr().cast_mut().cast();
        }
        if n > (*l).count {
            if h.recursive() == 0 {
                h.add_recursive(1);
                reovim_upcall_l2_ml_error(0, b, i64::from(n));
                h.add_recursive(-1);
            }
            reovim_ml_flush(b, false, h);
            return error_line(b, n, h);
        }
        n = n.max(1);
        if crate::large_file::is_active(b) {
            if (*l).number != n {
                if (*l).flags & (2 | 16) != 0 {
                    reovim_ml_flush(b, false, h);
                }
                let Some((ptr, len_with_nul)) = crate::large_file::get_line(b, n) else {
                    return error_line(b, n, h);
                };
                (*l).text = ptr;
                (*l).text_length = len_with_nul as i32;
                (*l).number = n;
                (*l).byte_offset = 0;
                (*l).flags &= !(2 | 16);
            }
            if change {
                if (*l).flags & (2 | 16) == 0 {
                    (*l).text =
                        reovim_xmemdup((*l).text.cast(), (*l).text_length as usize, h.allocation())
                            .cast();
                }
                (*l).flags |= 2 | 4 | 8 | 16;
                reovim_ml_deleted_len(b, (*l).text, -1, h);
            }
            return (*l).text;
        }
        if (*l).number != n {
            let next_byte_offset = if !h.flushing()
                && (*l).number == n - 1
                && (*l).byte_offset > 0
                && !(*l).chunks.is_null()
                && (*l).chunk_count != -1
                && (*l).text_length > 0
            {
                (*l).byte_offset
                    .checked_add((*l).text_length as usize)
                    .filter(|&off| off <= i32::MAX as usize)
                    .unwrap_or(0)
            } else {
                0
            };
            reovim_ml_flush(b, false, h);
            let block = reovim_ml_find(b, n, 0x13, h);
            if block.is_null() {
                if h.recursive() == 0 {
                    h.add_recursive(1);
                    reovim_upcall_l2_ml_error(1, b, i64::from(n));
                    h.add_recursive(-1);
                }
                return error_line(b, n, h);
            }
            let d = (*block).data.cast::<DataBlock>();
            let index = (n - (*l).low) as usize;
            let start = *indices(d).add(index) & MASK;
            let end = if index == 0 {
                (*d).end
            } else {
                *indices(d).add(index - 1) & MASK
            };
            (*l).text = d.cast::<u8>().add(start as usize);
            (*l).text_length = end.wrapping_sub(start) as i32;
            (*l).number = n;
            (*l).byte_offset = if next_byte_offset > 0
                && !h.flushing()
                && !(*l).chunks.is_null()
                && (*l).chunk_count != -1
            {
                next_byte_offset
            } else {
                0
            };
            (*l).flags &= !(2 | 16);
        }
        if change {
            (*l).flags |= 4 | 8;
            if h.allocate_lines() && (*l).flags & 16 != 0 {
                (*l).flags |= 2;
            }
            reovim_ml_deleted_len(b, (*l).text, -1, h);
        }
        if h.allocate_lines() && (*l).flags & (2 | 16) == 0 {
            (*l).text =
                reovim_xmemdup((*l).text.cast(), (*l).text_length as usize, h.allocation()).cast();
            (*l).flags |= 16;
            if change {
                (*l).flags |= 2;
            }
        }
        (*l).text
    }
}
/// # Safety
/// b is a live buffer; the returned cached line is checked before reading its length.
pub unsafe extern "C-unwind" fn reovim_ml_get_length(
    b: *mut c_void,
    n: i32,
    host: *const Host,
) -> i32 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        let h = &*host;
        let text = reovim_ml_get_impl(b, n, false, h);
        if *text == 0 {
            0
        } else {
            let l = lines(b, h);
            assert!((*l).text_length > 0);
            (*l).text_length - 1
        }
    }
}
/// # Safety
/// b is live; input text is terminated and len follows Native's -1 or nonnegative prefix contract.
pub unsafe extern "C" fn reovim_ml_deleted_len(
    b: *mut c_void,
    text: *mut u8,
    mut len: isize,
    host: *const Host,
) {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        let h = &*host;
        if *h.inhibit() != 0 {
            return;
        }
        if (0..=16).contains(&len) {
            // A short deleted prefix does not require scanning the remaining line.
            let mut prefix = 0;
            while prefix < len && *text.add(prefix as usize) != 0 {
                prefix += 1;
            }
            len = prefix;
        } else if len >= 0 {
            use reovim_base::libc_ext::strnlen;
            len = strnlen(text.cast(), len as usize) as isize;
        } else if len == -1 {
            len = string_len(text) as isize;
        }
        let bytes = (len as usize).wrapping_add(1);
        *field::<usize>(b, DELETED_BYTES) = (*field::<usize>(b, DELETED_BYTES)).wrapping_add(bytes);
        *field::<usize>(b, DELETED_BYTES2) =
            (*field::<usize>(b, DELETED_BYTES2)).wrapping_add(bytes);
        if *field::<bool>(b, B_UPDATE_NEED_CODEPOINTS) {
            reovim_text_utflen(
                text,
                len as usize,
                field(b, B_DELETED_CODEPOINTS),
                field(b, B_DELETED_CODEUNITS),
            );
            *field::<usize>(b, B_DELETED_CODEPOINTS) += 1;
            *field::<usize>(b, B_DELETED_CODEUNITS) += 1;
        }
    }
}
/// # Safety
/// Counter outputs are writable/disjoint and the buffer owns deleted-length counters.
pub unsafe extern "C" fn reovim_ml_flush_deleted(
    b: *mut c_void,
    points: *mut usize,
    units: *mut usize,
    host: *const Host,
) -> usize {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        let _h = &*host;
        let bytes = *field::<usize>(b, DELETED_BYTES);
        *points = *field::<usize>(b, B_DELETED_CODEPOINTS);
        *units = *field::<usize>(b, B_DELETED_CODEUNITS);
        *field::<usize>(b, DELETED_BYTES) = 0;
        *field::<usize>(b, B_DELETED_CODEPOINTS) = 0;
        *field::<usize>(b, B_DELETED_CODEUNITS) = 0;
        bytes
    }
}
/// # Safety
/// Tree stack and Native maps share live ownership; failed insertion/deletion restores original counts.
pub unsafe extern "C-unwind" fn reovim_ml_find(
    b: *mut c_void,
    n: i32,
    action: i32,
    host: *const Host,
) -> *mut Block {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        if crate::large_file::is_active(b) {
            return ptr::null_mut();
        }
        let h = &*host;
        let l = lines(b, h);
        let m = (*l).file;
        if !(*l).locked.is_null() {
            if action & 0x10 != 0 && (*l).low <= n && (*l).high >= n {
                if action == 0x12 {
                    (*l).added += 1;
                    (*l).high += 1;
                } else if action == 0x11 {
                    (*l).added -= 1;
                    (*l).high -= 1;
                }
                return (*l).locked;
            }
            memfile::reovim_mf_put(
                m,
                (*l).locked,
                (*l).flags & 4 != 0,
                (*l).flags & 8 != 0,
                h.memfile(),
            );
            (*l).locked = ptr::null_mut();
            if (*l).added != 0 {
                reovim_ml_lineadd(b, (*l).added, h);
            }
        }
        if action == 2 {
            return ptr::null_mut();
        }
        let mut number = 1i64;
        let mut pages = 1;
        let mut low = 1;
        let mut high = (*l).count;
        if action == 0x13 {
            let mut top = (*l).top - 1;
            while top >= 0 {
                let ip = (*l).stack.add(top as usize);
                if (*ip).low <= n && (*ip).high >= n {
                    number = (*ip).number;
                    low = (*ip).low;
                    high = (*ip).high;
                    (*l).top = top;
                    break;
                }
                top -= 1;
            }
            if top < 0 {
                (*l).top = 0;
            }
        } else {
            (*l).top = 0;
        }
        loop {
            let block = memfile::reovim_mf_get(m, number, pages as u32, h.memfile());
            if block.is_null() {
                break;
            }
            if action == 0x12 {
                high += 1;
            } else if action == 0x11 {
                high -= 1;
            }
            let d = (*block).data.cast::<DataBlock>();
            if (*d).id == DATA {
                (*l).locked = block;
                (*l).low = low;
                (*l).high = high;
                (*l).added = 0;
                (*l).flags &= !(4 | 8);
                return block;
            }
            let p = d.cast::<PointerBlock>();
            if (*p).id != POINTER {
                reovim_upcall_l2_ml_error(2, b, 0);
                memfile::reovim_mf_put(m, block, false, false, h.memfile());
                break;
            }
            let top = reovim_ml_add_stack(b, h);
            let ip = (*l).stack.add(top as usize);
            (*ip).number = number;
            (*ip).low = low;
            (*ip).high = high;
            (*ip).index = -1;
            let mut dirty = false;
            let mut index = 0;
            while index < i32::from((*p).count) {
                let entry = entries(p).add(index as usize);
                let count = (*entry).count;
                low += count;
                if low > n {
                    (*ip).index = index;
                    number = (*entry).number;
                    pages = (*entry).pages;
                    high = low - 1;
                    low -= count;
                    if number < 0 {
                        let translated =
                            memfile::reovim_mf_translate_delete(m, number, h.memfile());
                        if number != translated {
                            number = translated;
                            (*entry).number = number;
                            dirty = true;
                        }
                    }
                    break;
                }
                index += 1;
            }
            if index >= i32::from((*p).count) {
                if n > (*l).count {
                    reovim_upcall_l2_ml_error(3, b, i64::from(n - (*l).count));
                } else {
                    reovim_upcall_l2_ml_error(4, b, number);
                }
                memfile::reovim_mf_put(m, block, false, false, h.memfile());
                break;
            }
            let entry = entries(p).add(index as usize);
            if action == 0x11 {
                (*entry).count -= 1;
                dirty = true;
            } else if action == 0x12 {
                (*entry).count += 1;
                dirty = true;
            }
            memfile::reovim_mf_put(m, block, dirty, false, h.memfile());
        }
        if action == 0x11 {
            reovim_ml_lineadd(b, 1, h);
        } else if action == 0x12 {
            reovim_ml_lineadd(b, -1, h);
        }
        (*l).top = 0;
        ptr::null_mut()
    }
}
/// # Safety
/// The stack is owned by the buffer; reallocation preserves the Native growth increment.
pub unsafe extern "C" fn reovim_ml_add_stack(b: *mut c_void, host: *const Host) -> i32 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        let h = &*host;
        let l = lines(b, h);
        let top = (*l).top;
        if top == (*l).capacity {
            (*l).capacity += 5;
            (*l).stack = reovim_xrealloc(
                (*l).stack.cast(),
                mem::size_of::<Stack>() * (*l).capacity as usize,
                h.allocation(),
            )
            .cast();
        }
        (*l).top += 1;
        top
    }
}
/// # Safety
/// Every active stack entry points to the Native pointer tree and its selected branch.
pub unsafe extern "C-unwind" fn reovim_ml_lineadd(b: *mut c_void, count: i32, host: *const Host) {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        let h = &*host;
        let l = lines(b, h);
        let mut index = (*l).top - 1;
        while index >= 0 {
            let ip = (*l).stack.add(index as usize);
            let block = memfile::reovim_mf_get((*l).file, (*ip).number, 1, h.memfile());
            if block.is_null() {
                break;
            }
            let p = (*block).data.cast::<PointerBlock>();
            if (*p).id != POINTER {
                memfile::reovim_mf_put((*l).file, block, false, false, h.memfile());
                reovim_upcall_l2_ml_error(5, b, 0);
                break;
            }
            (*entries(p).add((*ip).index as usize)).count += count;
            (*ip).high += count;
            memfile::reovim_mf_put((*l).file, block, true, false, h.memfile());
            index -= 1;
        }
    }
}
/// Flushes a dirty cached current line (`ML_LINE_DIRTY`) into `LargeFileStore` and releases
/// the cached line buffer (matching `reovim_ml_flush` invariants) so `large_file::stream_write_fd`
/// observes the latest edit without leaking `(*l).text`.
///
/// # Safety
/// `b` must be a live main-thread `buf_T *`.
pub unsafe fn sync_dirty_large_file_line(b: *mut c_void) {
    // SAFETY: Caller guarantees `b` is a live main-thread `buf_T *`.
    unsafe {
        if !crate::large_file::is_active(b) {
            return;
        }
        let l: *mut Lines = field(b, LINES_OFFSET);
        if (*l).number == 0 || (*l).file.is_null() || ((*l).flags & 2) == 0 || (*l).text.is_null() {
            return;
        }
        *field::<i32>(b, B_FLUSH_COUNT) += 1;
        bump_edit_generation();
        let len = if (*l).text_length > 0 {
            (*l).text_length as usize
        } else {
            core::ffi::CStr::from_ptr((*l).text.cast())
                .to_bytes_with_nul()
                .len()
        };
        let bytes = core::slice::from_raw_parts((*l).text, len);
        let _ = crate::large_file::replace_line(b, (*l).number, bytes);
        (*l).flags |= 4 | 8;
        (*l).chunk_count = -1;
        if (*l).flags & (2 | 16) != 0 {
            reovim_base::allocation::xfree((*l).text.cast());
        }
        (*l).flags &= !(2 | 16);
        (*l).byte_offset = 0;
        (*l).number = 0;
    }
}

/// Replaces line `n` in-place inside its locked `DataBlock` when `(*d).free >= extra`.
/// Returns `Some((dst, extra))` with the written NUL-terminated line in `d` and the byte-length
/// delta so the caller can update `(*l).text_length` *before* calling `reovim_ml_update_chunk`,
/// or `None` if the block lacks free space and the caller must fall back to append+delete / dirty cache.
#[inline]
#[allow(clippy::too_many_arguments)]
unsafe fn datablock_replace_in_place(
    b: *mut c_void,
    l: *mut Lines,
    d: *mut DataBlock,
    n: i32,
    text: *const u8,
    len_with_nul: i32,
    write_nul_byte: bool,
    record_deleted_if_callbacks: bool,
    h: &Host,
) -> Option<(*mut u8, i32)> {
    // SAFETY: Caller guarantees `b`, `l`, `d`, `h` are live, `n` is within `(*l).low..=(*l).high`,
    // and `text` does not overlap `[d, d + (*d).end)`.
    unsafe {
        let index = (n - (*l).low) as usize;
        let start = (*indices(d).add(index) & MASK) as i32;
        let old = d.cast::<u8>().add(start as usize);
        let old_len = if index == 0 {
            (*d).end as i32 - start
        } else {
            (*indices(d).add(index - 1) & MASK) as i32 - start
        };
        let extra = len_with_nul - old_len;
        if ((*d).free as i32) < extra {
            return None;
        }
        if record_deleted_if_callbacks && *field::<usize>(b, B_UPDATE_CALLBACKS_SIZE) != 0 {
            reovim_ml_deleted_len(b, old, (old_len - 1) as isize, h);
        }
        let count = (*l).high - (*l).low + 1;
        if extra != 0 && (index as i32) < count - 1 {
            ptr::copy(
                d.cast::<u8>().offset((*d).start as isize),
                d.cast::<u8>().offset((*d).start as isize - extra as isize),
                (start - (*d).start as i32) as usize,
            );
            let offsets = core::slice::from_raw_parts_mut(
                indices(d).add(index + 1),
                count as usize - index - 1,
            );
            for value in offsets {
                *value = value.wrapping_sub(extra as u32);
            }
        }
        let slot = indices(d).add(index);
        *slot = (*slot).wrapping_sub(extra as u32);
        (*d).free = (*d).free.wrapping_sub(extra as u32);
        (*d).start = (*d).start.wrapping_sub(extra as u32);
        let dst = old.offset(-(extra as isize));
        if write_nul_byte {
            let body_len = (len_with_nul - 1) as usize;
            ptr::copy_nonoverlapping(text, dst, body_len);
            *dst.add(body_len) = 0;
        } else {
            ptr::copy(text, dst, len_with_nul as usize);
        }
        (*l).flags |= 4 | 8;
        bump_edit_generation();
        Some((dst, extra))
    }
}

/// # Safety
/// Dirty cached text ownership, noalloc and recursion follow Native's original flush contract.
pub unsafe extern "C-unwind" fn reovim_ml_flush(b: *mut c_void, noalloc: bool, host: *const Host) {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        let h = &*host;
        let l = lines(b, h);
        if (*l).number == 0 || (*l).file.is_null() {
            return;
        }
        if crate::large_file::is_active(b) {
            if (*l).flags & 2 != 0 {
                if h.flushing() {
                    return;
                }
                h.set_flushing(true);
                *field::<i32>(b, B_FLUSH_COUNT) += 1;
                bump_edit_generation();
                let len = if (*l).text_length > 0 {
                    (*l).text_length as usize
                } else {
                    core::ffi::CStr::from_ptr((*l).text.cast())
                        .to_bytes_with_nul()
                        .len()
                };
                let bytes = core::slice::from_raw_parts((*l).text, len);
                let _ = crate::large_file::replace_line(b, (*l).number, bytes);
                (*l).flags |= 4 | 8;
                (*l).chunk_count = -1;
                h.set_flushing(false);
            }
            if !noalloc && (*l).flags & (2 | 16) != 0 {
                reovim_xfree((*l).text.cast(), h.allocation());
            }
            (*l).flags &= !(2 | 16);
            (*l).byte_offset = 0;
            (*l).number = 0;
            return;
        }
        if (*l).flags & 2 != 0 {
            if h.flushing() {
                return;
            }
            h.set_flushing(true);
            *field::<i32>(b, B_FLUSH_COUNT) += 1;
            bump_edit_generation();
            let n = (*l).number;
            let text = (*l).text;
            let block = reovim_ml_find(b, n, 0x13, h);
            if block.is_null() {
                reovim_upcall_l2_ml_error(6, b, i64::from(n));
            } else {
                let d = (*block).data.cast::<DataBlock>();
                let index = (n - (*l).low) as usize;
                let length = (*l).text_length;
                if let Some((_, extra)) =
                    datablock_replace_in_place(b, l, d, n, text, length, false, false, h)
                {
                    if extra != 0 {
                        reovim_ml_update_chunk(b, n, extra, 3, h);
                    }
                } else {
                    reovim_ml_append_impl(
                        b,
                        n,
                        text,
                        length,
                        if *indices(d).add(index) & MARK != 0 {
                            2
                        } else {
                            0
                        },
                        h,
                    );
                    reovim_ml_delete_impl(b, n, 0, h);
                }
            }
            if !noalloc {
                reovim_xfree(text.cast(), h.allocation());
            }
            h.set_flushing(false);
        } else if (*l).flags & 16 != 0 {
            assert!(!noalloc);
            reovim_xfree((*l).text.cast(), h.allocation());
        }
        (*l).flags &= !(2 | 16);
        (*l).number = 0;
        (*l).byte_offset = 0;
    }
}
/// # Safety
/// The page count fits the Native unsigned block size; the allocated block remains locked.
pub unsafe extern "C" fn reovim_ml_new_data(
    m: *mut MemFile,
    negative: bool,
    pages: i64,
    host: *const Host,
) -> *mut Block {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        assert!(pages >= 0);
        let block = memfile::reovim_mf_new(m, negative, pages as u32, (*host).memfile());
        let d = (*block).data.cast::<DataBlock>();
        (*d).id = DATA;
        (*d).start = (pages as u32).wrapping_mul((*m).page_size);
        (*d).end = (*d).start;
        (*d).free = (*d)
            .start
            .wrapping_sub(mem::offset_of!(DataBlock, indices) as u32);
        (*d).count = 0;
        block
    }
}
/// # Safety
/// Native page size can hold the pointer header; the new block remains locked.
pub unsafe extern "C" fn reovim_ml_new_pointer(m: *mut MemFile, host: *const Host) -> *mut Block {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        let block = memfile::reovim_mf_new(m, false, 1, (*host).memfile());
        let p = (*block).data.cast::<PointerBlock>();
        (*p).id = POINTER;
        (*p).count = 0;
        (*p).maximum = (((*m).page_size as usize - mem::offset_of!(PointerBlock, entries))
            / mem::size_of::<Entry>()) as u16;
        block
    }
}
/// # Safety
/// Replacement ownership/copy/noalloc and change callback ordering match Native.
pub unsafe extern "C-unwind" fn reovim_ml_replace(
    b: *mut c_void,
    n: i32,
    mut text: *mut u8,
    length: usize,
    copy: bool,
    noalloc: bool,
    host: *const Host,
) -> i32 {
    // SAFETY: Caller passes valid buffer, line, and host pointers.
    unsafe {
        let h = &*host;
        let l = lines(b, h);
        if text.is_null() {
            return 0;
        }
        if (*l).file.is_null() && reovim_upcall_l2_ml_open_buffer() == 0 {
            return 0;
        }
        if copy && !noalloc && !crate::large_file::is_active(b) {
            if (*l).number != n {
                reovim_ml_flush(b, false, h);
            } else if (*l).flags & (2 | 16) != 0 {
                let prev = (*l).text;
                let aliases_prev = (text as usize) >= (prev as usize)
                    && (text as usize) < (prev as usize) + (*l).text_length.max(0) as usize;
                if !aliases_prev {
                    reovim_xfree(prev.cast(), h.allocation());
                    (*l).flags &= !(2 | 16);
                }
            }
            if (*l).flags & (2 | 16) == 0 {
                let block = reovim_ml_find(b, n, 0x13, h);
                if !block.is_null() {
                    let d = (*block).data.cast::<DataBlock>();
                    let blk_start = d as usize;
                    let blk_end = blk_start + (*d).end as usize;
                    let text_addr = text as usize;
                    let aliases_block = text_addr >= blk_start && text_addr < blk_end;
                    if !aliases_block {
                        let new_len = (length as i32).wrapping_add(1);
                        if let Some((dst, extra)) =
                            datablock_replace_in_place(b, l, d, n, text, new_len, true, true, h)
                        {
                            *field::<i32>(b, B_FLUSH_COUNT) += 1;
                            (*l).text = dst;
                            (*l).text_length = new_len;
                            (*l).number = n;
                            (*l).byte_offset = 0;
                            (*l).flags &= !(1 | 2 | 16);
                            if extra != 0 {
                                reovim_ml_update_chunk(b, n, extra, 3, h);
                            }
                            return 1;
                        }
                    }
                }
            }
        }
        if copy {
            assert!(!noalloc);
            text = reovim_xmemdupz(text.cast(), length, h.allocation()).cast();
        }
        if (*l).number != n {
            reovim_ml_flush(b, false, h);
        }
        if *field::<usize>(b, B_UPDATE_CALLBACKS_SIZE) != 0 {
            let old = reovim_ml_get_impl(b, n, false, h);
            reovim_ml_deleted_len(b, old, -1, h);
        }
        if (*l).flags & (2 | 16) != 0 {
            reovim_xfree((*l).text.cast(), h.allocation());
        }
        (*l).text = text;
        (*l).text_length = (length as i32).wrapping_add(1);
        (*l).number = n;
        (*l).flags = ((*l).flags | 2) & !1;
        bump_edit_generation();
        if noalloc {
            reovim_ml_flush(b, true, h);
        }
        1
    }
}
/// # Safety
/// Current buffer marking cannot switch buffers, as in Native global command traversal.
pub unsafe extern "C-unwind" fn reovim_ml_mark(n: i32, host: *const Host) {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        let h = &*host;
        let b = *h.current();
        let l = lines(b, h);
        if n < 1 || n > (*l).count || (*l).file.is_null() {
            return;
        }
        if h.lowest() == 0 || h.lowest() > n {
            h.set_lowest(n);
        }
        if crate::large_file::set_marked(b, n, true) {
            (*l).flags |= 4;
            return;
        }
        let block = reovim_ml_find(b, n, 0x13, h);
        if block.is_null() {
            return;
        }
        *indices((*block).data.cast()).add((n - (*l).low) as usize) |= MARK;
        (*l).flags |= 4;
    }
}
/// # Safety
/// Current-buffer mark scanning follows the Native lowest-marked and block traversal contracts.
pub unsafe extern "C-unwind" fn reovim_ml_first_marked(host: *const Host) -> i32 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        let h = &*host;
        let b = *h.current();
        let l = lines(b, h);
        if (*l).file.is_null() {
            return 0;
        }
        let mut n = h.lowest();
        if let Some(found) = crate::large_file::pop_first_marked(b, n.max(1)) {
            if found > 0 {
                (*l).flags |= 4;
                h.set_lowest(found + 1);
            }
            return found;
        }
        while n <= (*l).count {
            let block = reovim_ml_find(b, n, 0x13, h);
            if block.is_null() {
                return 0;
            }
            let d = (*block).data.cast();
            let mut index = n - (*l).low;
            while n <= (*l).high {
                let value = indices(d).add(index as usize);
                if *value & MARK != 0 {
                    *value &= MASK;
                    (*l).flags |= 4;
                    h.set_lowest(n + 1);
                    return n;
                }
                index += 1;
                n += 1;
            }
        }
        0
    }
}
/// # Safety
/// Mark scanning operates only on the current live buffer and clears original mark bits.
pub unsafe extern "C-unwind" fn reovim_ml_clear_marked(host: *const Host) {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        let h = &*host;
        let b = *h.current();
        let l = lines(b, h);
        if (*l).file.is_null() {
            return;
        }
        let mut n = h.lowest();
        if crate::large_file::clear_marked(b) {
            (*l).flags |= 4;
            h.set_lowest(0);
            return;
        }
        while n <= (*l).count {
            let block = reovim_ml_find(b, n, 0x13, h);
            if block.is_null() {
                return;
            }
            let d = (*block).data.cast();
            let mut index = n - (*l).low;
            while n <= (*l).high {
                let value = indices(d).add(index as usize);
                if *value & MARK != 0 {
                    *value &= MASK;
                    (*l).flags |= 4;
                }
                index += 1;
                n += 1;
            }
        }
        h.set_lowest(0);
    }
}
#[repr(C)]
pub struct ZeroBlock {
    pub id: [u8; 2],
    pub version: [u8; 10],
    pub page_size: [u8; 4],
    pub mtime: [u8; 4],
    pub inode: [u8; 4],
    pub pid: [u8; 4],
    pub user: [u8; 40],
    pub hostname: [u8; 40],
    pub filename: [u8; 900],
    pub magic_long: i64,
    pub magic_int: i32,
    pub magic_short: i16,
    pub magic_char: i8,
}
/// # Safety
/// Output has four writable bytes and may be unaligned.
pub unsafe extern "C" fn reovim_ml_long_to_bytes(n: i64, s: *mut u8) {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        ptr::copy_nonoverlapping((n as u32).to_le_bytes().as_ptr(), s, 4);
    }
}
/// # Safety
/// Input has four readable bytes and may be unaligned.
pub unsafe extern "C" fn reovim_ml_bytes_to_long(s: *const u8) -> i64 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe { i64::from(u32::from_le_bytes(ptr::read_unaligned(s.cast::<[u8; 4]>()))) }
}
/// # Safety
/// ZeroBlock is the exact Native swap-header layout with initialized discriminator bytes.
pub unsafe extern "C" fn reovim_ml_check_id(z: *const ZeroBlock) -> bool {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe { (*z).id == *b"b0" }
}
/// # Safety
/// Only initialized bounded byte arrays of the disk header are inspected.
pub unsafe extern "C" fn reovim_ml_check_strings(z: *const ZeroBlock) -> bool {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        (*z).version.contains(&0)
            && (*z).user.contains(&0)
            && (*z).hostname.contains(&0)
            && (&(*z).filename)[..890].contains(&0)
    }
}
/// # Safety
/// Initialized magic fields use the Native ABI; signed short conversion preserves the format.
pub unsafe extern "C" fn reovim_ml_magic_wrong(z: *const ZeroBlock) -> i32 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        i32::from(
            (*z).magic_long != 0x30313233
                || (*z).magic_int != 0x20212223
                || (*z).magic_short != 0x1213
                || (*z).magic_char != 0x55,
        )
    }
}
/// # Safety
/// Native current buffer is live and line numbers follow ml_get's contract.
pub unsafe extern "C-unwind" fn reovim_ml_get(n: i32, host: *const Host) -> *mut u8 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe { reovim_ml_get_impl(*(*host).current(), n, false, host) }
}
/// # Safety
/// Buffer and requested line obey ml_get_buf's Native contract.
pub unsafe extern "C-unwind" fn reovim_ml_get_buf(
    b: *mut c_void,
    n: i32,
    host: *const Host,
) -> *mut u8 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe { reovim_ml_get_impl(b, n, false, host) }
}
/// # Safety
/// The mutable line's lifetime ends at the same flush boundary as Native.
pub unsafe extern "C-unwind" fn reovim_ml_get_mut(
    b: *mut c_void,
    n: i32,
    host: *const Host,
) -> *mut u8 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe { reovim_ml_get_impl(b, n, true, host) }
}
/// # Safety
/// Current buffer is live and line number follows ml_get_len's Native contract.
pub unsafe extern "C-unwind" fn reovim_ml_length(n: i32, host: *const Host) -> i32 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe { reovim_ml_get_length(*(*host).current(), n, host) }
}
/// # Safety
/// Current buffer is live and cached-line flags are initialized.
pub unsafe extern "C" fn reovim_ml_allocated(host: *const Host) -> i32 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe { (*lines(*(*host).current(), &*host)).flags & 2 }
}
/// # Safety
/// Current buffer and deleted text obey the Native length-count contract.
pub unsafe extern "C" fn reovim_ml_current_deleted(text: *mut u8, len: isize, host: *const Host) {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe { reovim_ml_deleted_len(*(*host).current(), text, len, host) }
}
/// # Safety
/// Replacement text may be NULL; otherwise it is terminated and follows Native ownership rules.
pub unsafe extern "C-unwind" fn reovim_ml_replace_buf(
    b: *mut c_void,
    n: i32,
    text: *mut u8,
    copy: bool,
    noalloc: bool,
    host: *const Host,
) -> i32 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        let len = if text.is_null() {
            usize::MAX
        } else {
            string_len(text)
        };
        reovim_ml_replace(b, n, text, len, copy, noalloc, host)
    }
}
/// # Safety
/// Current buffer and text ownership obey ml_replace's Native contract.
pub unsafe extern "C-unwind" fn reovim_ml_replace_current(
    n: i32,
    text: *mut u8,
    copy: bool,
    host: *const Host,
) -> i32 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe { reovim_ml_replace_buf(*(*host).current(), n, text, copy, false, host) }
}
/// # Safety
/// Current buffer and text length/ownership obey ml_replace_len's Native contract.
pub unsafe extern "C-unwind" fn reovim_ml_replace_current_len(
    n: i32,
    text: *mut u8,
    len: usize,
    copy: bool,
    host: *const Host,
) -> i32 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe { reovim_ml_replace(*(*host).current(), n, text, len, copy, false, host) }
}
/// Returns whether buffer `b` has any active `nvim_buf_attach` channels or callbacks.
///
/// # Safety
/// `b` points to a live buffer.
#[inline]
pub unsafe fn reovim_ml_has_update_listeners(b: *mut c_void) -> bool {
    // SAFETY: `b` is a live buffer; `size` is the first `usize` field of both `kvec_t` vectors.
    unsafe {
        *field::<usize>(b, B_UPDATE_CHANNELS_SIZE) != 0
            || *field::<usize>(b, B_UPDATE_CALLBACKS_SIZE) != 0
    }
}
/// Overwrites line `n` in place inside its memline data block when its byte length is unchanged
/// and no `on_bytes` update callbacks or dirty/allocated cached line flags are active.
/// Returns `true` if replaced in place, `false` if the caller should fall back to `ml_replace`.
///
/// # Safety
/// Current buffer and host pointers are live; `new_bytes` contains no interior NUL bytes.
pub unsafe fn reovim_ml_replace_same_len_in_place(
    n: i32,
    new_bytes: &[u8],
    host: *const Host,
) -> bool {
    // SAFETY: Caller guarantees `host` and current buffer are live and `new_bytes` is readable.
    unsafe {
        let h = &*host;
        let b = *h.current();
        let l = lines(b, h);
        let expected_len = (new_bytes.len() as i32).wrapping_add(1);
        if (*l).number != n
            || (*l).flags & (2 | 16) != 0
            || (*l).file.is_null()
            || (*l).text_length != expected_len
            || *field::<usize>(b, B_UPDATE_CALLBACKS_SIZE) != 0
        {
            return false;
        }
        let block = reovim_ml_find(b, n, 0x13, h);
        if block.is_null() {
            return false;
        }
        let d = (*block).data.cast::<DataBlock>();
        let index = (n - (*l).low) as usize;
        let start = (*indices(d).add(index) & MASK) as i32;
        let old = d.cast::<u8>().add(start as usize);
        let old_len = if index == 0 {
            (*d).end as i32 - start
        } else {
            (*indices(d).add(index - 1) & MASK) as i32 - start
        };
        if old_len != expected_len {
            return false;
        }
        ptr::copy_nonoverlapping(new_bytes.as_ptr(), old, new_bytes.len());
        *field::<i32>(b, B_FLUSH_COUNT) += 1;
        bump_edit_generation();
        (*l).text = old;
        (*l).flags |= 4 | 8;
        true
    }
}
/// # Safety
/// Buffer tree/cache ownership and append flags obey Native; input text survives block allocation/flush.
pub unsafe extern "C-unwind" fn reovim_ml_append_impl(
    b: *mut c_void,
    n: i32,
    text: *mut u8,
    mut len: i32,
    flags: i32,
    host: *const Host,
) -> i32 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        let h = &*host;
        let l = lines(b, h);
        if n > (*l).count || (*l).file.is_null() {
            return 0;
        }
        if h.lowest() != 0 && h.lowest() > n {
            h.set_lowest(n + 1);
        }
        if len == 0 {
            len = (string_len(text) as i32).wrapping_add(1);
        }
        if crate::large_file::is_active(b) {
            reovim_ml_flush(b, false, h);
            let slice = core::slice::from_raw_parts(text, len.max(1) as usize);
            if !crate::large_file::insert_line(b, n, slice) {
                return 0;
            }
            if flags & 2 != 0 {
                crate::large_file::set_marked(b, n + 1, true);
            }
            (*l).flags = ((*l).flags & !1) | 4 | 8;
            if *field::<i32>(b, B_PREV_LINE_COUNT) == 0 {
                *field::<i32>(b, B_PREV_LINE_COUNT) = (*l).count;
            }
            (*l).count += 1;
            (*l).number = 0;
            (*l).chunk_count = -1;
            return 1;
        }
        let mut needed = i64::from(len) + 4;
        let m = (*l).file;
        let page = i64::from((*m).page_size);
        let mut block = reovim_ml_find(b, if n == 0 { 1 } else { n }, 0x12, h);
        if block.is_null() {
            return 0;
        }
        (*l).flags &= !1;
        let mut index = if n == 0 { -1 } else { n - (*l).low };
        let mut count = (*l).high - (*l).low;
        let mut d = (*block).data.cast::<DataBlock>();
        if i64::from((*d).free) < needed && index == count - 1 && n < (*l).count {
            (*l).added -= 1;
            (*l).high -= 1;
            block = reovim_ml_find(b, n + 1, 0x12, h);
            if block.is_null() {
                return 0;
            }
            index = -1;
            count = (*l).high - (*l).low;
            d = (*block).data.cast();
        }
        if *field::<i32>(b, B_PREV_LINE_COUNT) == 0 {
            *field::<i32>(b, B_PREV_LINE_COUNT) = (*l).count;
        }
        (*l).count += 1;
        if i64::from((*d).free) >= needed {
            (*d).start = (*d).start.wrapping_sub(len as u32);
            (*d).free = (*d).free.wrapping_sub(needed as u32);
            (*d).count += 1;
            if count > index + 1 {
                let offset = if index < 0 {
                    (*d).end as i32
                } else {
                    (*indices(d).add(index as usize) & MASK) as i32
                };
                ptr::copy(
                    d.cast::<u8>().add((*d).start as usize + len as usize),
                    d.cast::<u8>().add((*d).start as usize),
                    offset as usize - ((*d).start as usize + len as usize),
                );
                let moved = (count - index - 1) as usize;
                let destination = indices(d).add((index + 2) as usize);
                if moved < 16 {
                    for i in (0..moved).rev() {
                        *destination.add(i) = (*destination.sub(1).add(i)).wrapping_sub(len as u32);
                    }
                } else {
                    let mut remaining = moved;
                    while remaining >= 4 {
                        remaining -= 4;
                        let values = destination.sub(1).add(remaining).cast::<[u32; 4]>().read();
                        destination
                            .add(remaining)
                            .cast::<[u32; 4]>()
                            .write(values.map(|value| value.wrapping_sub(len as u32)));
                    }
                    for i in (0..remaining).rev() {
                        *destination.add(i) = (*destination.sub(1).add(i)).wrapping_sub(len as u32);
                    }
                }
                *indices(d).add((index + 1) as usize) = (offset - len) as u32;
            } else {
                *indices(d).add((index + 1) as usize) = (*d).start;
            }
            ptr::copy(
                text,
                d.cast::<u8>()
                    .add(*indices(d).add((index + 1) as usize) as usize),
                len as usize,
            );
            if flags & 2 != 0 {
                *indices(d).add((index + 1) as usize) |= MARK;
            }
            (*l).flags |= 4;
            if flags & 1 == 0 {
                (*l).flags |= 8;
            }
        } else {
            let (moved, in_left, data_moved, mut total_moved);
            if index < 0 {
                moved = 0;
                in_left = true;
                data_moved = 0;
                total_moved = 0;
            } else {
                moved = count - index - 1;
                if moved == 0 {
                    in_left = false;
                    data_moved = 0;
                    total_moved = 0;
                } else {
                    data_moved = ((*indices(d).add(index as usize) & MASK) - (*d).start) as i32;
                    total_moved = data_moved + moved * 4;
                    if i64::from((*d).free) + i64::from(total_moved) >= needed {
                        in_left = true;
                        needed = i64::from(total_moved);
                    } else {
                        in_left = false;
                        needed += i64::from(total_moved);
                    }
                }
            }
            let pages = (needed + mem::offset_of!(DataBlock, indices) as i64 + page - 1) / page;
            let new = reovim_ml_new_data(m, flags & 1 != 0, pages, h);
            let (left, right, mut left_count, mut right_count) = if index < 0 {
                (new, block, 0, count)
            } else {
                (block, new, count, 0)
            };
            let dl = (*left).data.cast::<DataBlock>();
            let dr = (*right).data.cast::<DataBlock>();
            let mut left_nr = (*left).number;
            let mut right_nr = (*right).number;
            let mut left_pages = (*left).pages as i32;
            let mut right_pages = (*right).pages as i32;
            if !in_left {
                (*dr).start = (*dr).start.wrapping_sub(len as u32);
                (*dr).free = (*dr).free.wrapping_sub(len as u32 + 4);
                *indices(dr) = (*dr).start;
                if flags & 2 != 0 {
                    *indices(dr) |= MARK;
                }
                ptr::copy(
                    text,
                    dr.cast::<u8>().add((*dr).start as usize),
                    len as usize,
                );
                right_count += 1;
            }
            if moved != 0 {
                (*dr).start = (*dr).start.wrapping_sub(data_moved as u32);
                (*dr).free = (*dr).free.wrapping_sub(total_moved as u32);
                ptr::copy(
                    dl.cast::<u8>().add((*dl).start as usize),
                    dr.cast::<u8>().add((*dr).start as usize),
                    data_moved as usize,
                );
                let offset = (*dr).start.wrapping_sub((*dl).start);
                (*dl).start = (*dl).start.wrapping_add(data_moved as u32);
                (*dl).free = (*dl).free.wrapping_add(total_moved as u32);
                for (to, from) in (right_count..).zip(index + 1..left_count) {
                    *indices(dr).add(to as usize) =
                        (*indices(d).add(from as usize)).wrapping_add(offset);
                }
                right_count += moved;
                left_count -= moved;
            }
            if in_left {
                (*dl).start = (*dl).start.wrapping_sub(len as u32);
                (*dl).free = (*dl).free.wrapping_sub(len as u32 + 4);
                *indices(dl).add(left_count as usize) = (*dl).start;
                if flags & 2 != 0 {
                    *indices(dl).add(left_count as usize) |= MARK;
                }
                ptr::copy(
                    text,
                    dl.cast::<u8>().add((*dl).start as usize),
                    len as usize,
                );
                left_count += 1;
            }
            let (mut old_left, mut old_right) = if index < 0 {
                (n + 1, 0)
            } else {
                (0, if in_left { n + 2 } else { n + 1 })
            };
            (*dl).count = i64::from(left_count);
            (*dr).count = i64::from(right_count);
            if moved != 0 || in_left {
                (*l).flags |= 4;
            }
            if flags & 1 == 0 && index >= 0 && in_left {
                (*l).flags |= 8;
            }
            memfile::reovim_mf_put(m, new, true, false, h.memfile());
            let lineadd = (*l).added;
            (*l).added = 0;
            reovim_ml_find(b, 0, 2, h);
            let mut stack_index = (*l).top - 1;
            while stack_index >= 0 {
                let ip = (*l).stack.add(stack_index as usize);
                let branch = (*ip).index;
                block = memfile::reovim_mf_get(m, (*ip).number, 1, h.memfile());
                if block.is_null() {
                    return 0;
                }
                let mut p = (*block).data.cast::<PointerBlock>();
                if (*p).id != POINTER {
                    reovim_upcall_l2_ml_error(7, b, 0);
                    memfile::reovim_mf_put(m, block, false, false, h.memfile());
                    return 0;
                }
                if (*p).count < (*p).maximum {
                    if branch + 1 < i32::from((*p).count) {
                        ptr::copy(
                            entries(p).add((branch + 1) as usize),
                            entries(p).add((branch + 2) as usize),
                            ((*p).count as i32 - branch - 1) as usize,
                        );
                    }
                    (*p).count += 1;
                    let e = entries(p).add(branch as usize);
                    (*e).count = left_count;
                    (*e).number = left_nr;
                    (*e).pages = left_pages;
                    let e2 = e.add(1);
                    (*e2).count = right_count;
                    (*e2).number = right_nr;
                    (*e2).pages = right_pages;
                    if old_left != 0 {
                        (*e).old_line = old_left;
                    }
                    if old_right != 0 {
                        (*e2).old_line = old_right;
                    }
                    memfile::reovim_mf_put(m, block, true, false, h.memfile());
                    (*l).top = stack_index + 1;
                    if lineadd != 0 {
                        (*l).top -= 1;
                        reovim_ml_lineadd(b, lineadd, h);
                        (*(*l).stack.add((*l).top as usize)).high += lineadd;
                        (*l).top += 1;
                    }
                    break;
                }
                let (new_pointer, np) = loop {
                    let new_pointer = reovim_ml_new_pointer(m, h);
                    if new_pointer.is_null() {
                        return 0;
                    }
                    let np = (*new_pointer).data.cast::<PointerBlock>();
                    if (*block).number != 1 {
                        break (new_pointer, np);
                    }
                    ptr::copy(p.cast::<u8>(), np.cast::<u8>(), page as usize);
                    (*p).count = 1;
                    let e = entries(p);
                    (*e).number = (*new_pointer).number;
                    (*e).count = (*l).count;
                    (*e).old_line = 1;
                    (*e).pages = 1;
                    memfile::reovim_mf_put(m, block, true, false, h.memfile());
                    block = new_pointer;
                    p = np;
                    (*ip).index = 0;
                    stack_index += 1;
                };
                total_moved = i32::from((*p).count) - branch - 1;
                if total_moved != 0 {
                    ptr::copy(
                        entries(p).add((branch + 1) as usize),
                        entries(np),
                        total_moved as usize,
                    );
                    (*np).count = total_moved as u16;
                    (*p).count = ((*p).count as i32 - (total_moved - 1)) as u16;
                    let e = entries(p).add((branch + 1) as usize);
                    (*e).number = right_nr;
                    (*e).count = right_count;
                    (*e).pages = right_pages;
                    if old_right != 0 {
                        (*e).old_line = old_right;
                    }
                } else {
                    (*np).count = 1;
                    let e = entries(np);
                    (*e).number = right_nr;
                    (*e).count = right_count;
                    (*e).pages = right_pages;
                    (*e).old_line = old_right;
                }
                let e = entries(p).add(branch as usize);
                (*e).number = left_nr;
                (*e).count = left_count;
                (*e).pages = left_pages;
                if old_left != 0 {
                    (*e).old_line = old_left;
                }
                old_left = 0;
                old_right = 0;
                right_count = 0;
                for i in 0..(*np).count {
                    right_count += (*entries(np).add(i as usize)).count;
                }
                left_count = 0;
                for i in 0..(*p).count {
                    left_count += (*entries(p).add(i as usize)).count;
                }
                left_nr = (*block).number;
                right_nr = (*new_pointer).number;
                left_pages = 1;
                right_pages = 1;
                memfile::reovim_mf_put(m, block, true, false, h.memfile());
                memfile::reovim_mf_put(m, new_pointer, true, false, h.memfile());
                stack_index -= 1;
            }
            if stack_index < 0 {
                reovim_upcall_l2_ml_error(8, b, 0);
                (*l).top = 0;
            }
        }
        reovim_ml_update_chunk(b, n + 1, len, 1, h);
        bump_edit_generation();
        1
    }
}
/// # Safety
/// Delete follows Native block-tree collapse, cached-count and single-line replacement contracts.
pub unsafe extern "C-unwind" fn reovim_ml_delete_impl(
    b: *mut c_void,
    n: i32,
    flags: i32,
    host: *const Host,
) -> i32 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        let h = &*host;
        let l = lines(b, h);
        if h.lowest() != 0 && h.lowest() > n {
            h.set_lowest(h.lowest() - 1);
        }
        if (*l).count == 1 {
            if flags & 1 != 0 {
                reovim_upcall_l2_ml_error(9, b, 0);
            }
            let ret = reovim_ml_replace_buf(b, 1, c"".as_ptr().cast_mut().cast(), true, false, h);
            (*l).flags |= 1;
            return ret;
        }
        let m = (*l).file;
        if m.is_null() {
            return 0;
        }
        if crate::large_file::is_active(b) {
            reovim_ml_flush(b, false, h);
            if let Some((old_ptr, old_len)) = crate::large_file::get_line(b, n) {
                reovim_ml_deleted_len(b, old_ptr, (old_len.saturating_sub(1)) as isize, h);
            }
            if !crate::large_file::delete_range(b, n, n) {
                return 0;
            }
            if *field::<i32>(b, B_PREV_LINE_COUNT) == 0 {
                *field::<i32>(b, B_PREV_LINE_COUNT) = (*l).count;
            }
            (*l).count -= 1;
            if (*l).count == 0 {
                // `large_file::delete_range` already restores the 1-line empty sentinel.
                (*l).count = 1;
                (*l).flags |= 1;
            }
            (*l).number = 0;
            (*l).flags |= 4 | 8;
            (*l).chunk_count = -1;
            return 1;
        }
        let mut block = reovim_ml_find(b, n, 0x11, h);
        if block.is_null() {
            return 0;
        }
        let d = (*block).data.cast::<DataBlock>();
        let mut count = (*l).high - (*l).low + 2;
        let mut index = n - (*l).low;
        if *field::<i32>(b, B_PREV_LINE_COUNT) == 0 {
            *field::<i32>(b, B_PREV_LINE_COUNT) = (*l).count;
        }
        (*l).count -= 1;
        let start = (*indices(d).add(index as usize) & MASK) as i32;
        let size = if index == 0 {
            (*d).end.wrapping_sub(start as u32)
        } else {
            (*indices(d).add((index - 1) as usize) & MASK).wrapping_sub(start as u32)
        } as i32;
        assert!(size >= 1);
        reovim_ml_deleted_len(
            b,
            d.cast::<u8>().add(start as usize),
            (size - 1) as isize,
            h,
        );
        if count == 1 {
            memfile::reovim_mf_free(m, block, h.memfile());
            (*l).locked = ptr::null_mut();
            let mut stack_index = (*l).top - 1;
            while stack_index >= 0 {
                (*l).top = 0;
                let ip = (*l).stack.add(stack_index as usize);
                index = (*ip).index;
                block = memfile::reovim_mf_get(m, (*ip).number, 1, h.memfile());
                if block.is_null() {
                    return 0;
                }
                let p = (*block).data.cast::<PointerBlock>();
                if (*p).id != POINTER {
                    reovim_upcall_l2_ml_error(10, b, 0);
                    memfile::reovim_mf_put(m, block, false, false, h.memfile());
                    return 0;
                }
                (*p).count -= 1;
                count = i32::from((*p).count);
                if count == 0 {
                    memfile::reovim_mf_free(m, block, h.memfile());
                } else {
                    if count != index {
                        ptr::copy(
                            entries(p).add((index + 1) as usize),
                            entries(p).add(index as usize),
                            (count - index) as usize,
                        );
                    }
                    memfile::reovim_mf_put(m, block, true, false, h.memfile());
                    (*l).top = stack_index;
                    if (*l).added != 0 {
                        reovim_ml_lineadd(b, (*l).added, h);
                        (*(*l).stack.add((*l).top as usize)).high += (*l).added;
                    }
                    (*l).top += 1;
                    break;
                }
                stack_index -= 1;
            }
        } else {
            let text_start = (*d).start as i32;
            ptr::copy(
                d.cast::<u8>().add(text_start as usize),
                d.cast::<u8>().add((text_start + size) as usize),
                (start - text_start) as usize,
            );
            let moved = (count - index - 1) as usize;
            let destination = indices(d).add(index as usize);
            if moved < 16 {
                for i in 0..moved {
                    *destination.add(i) = (*destination.add(i + 1)).wrapping_add(size as u32);
                }
            } else {
                let mut position = 0;
                while position + 4 <= moved {
                    let values = destination.add(position + 1).cast::<[u32; 4]>().read();
                    destination
                        .add(position)
                        .cast::<[u32; 4]>()
                        .write(values.map(|value| value.wrapping_add(size as u32)));
                    position += 4;
                }
                while position < moved {
                    *destination.add(position) =
                        (*destination.add(position + 1)).wrapping_add(size as u32);
                    position += 1;
                }
            }
            (*d).free = (*d).free.wrapping_add(size as u32 + 4);
            (*d).start = (*d).start.wrapping_add(size as u32);
            (*d).count -= 1;
            (*l).flags |= 4 | 8;
        }
        reovim_ml_update_chunk(b, n, size, 2, h);
        bump_edit_generation();
        1
    }
}
/// # Safety
/// Chunk arrays and four Native cache slots belong to the buffer subsystem; traversal preserves cache invalidation.
pub unsafe extern "C-unwind" fn reovim_ml_update_chunk(
    b: *mut c_void,
    line: i32,
    len: i32,
    kind: i32,
    host: *const Host,
) {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        if !add_line_cached(b, line, len, kind, &*host) {
            update_chunk(b, line, len, kind, host);
        }
    }
}
/// The common append case: a line added right after the previous one, in a chunk that
/// neither grows the chunk array nor splits. Returns false, without changing anything,
/// whenever the general update below has more to do.
#[inline]
unsafe fn add_line_cached(b: *mut c_void, line: i32, len: i32, kind: i32, h: &Host) -> bool {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        let l = lines(b, h);
        if kind != 1
            || len == 0
            || (*l).chunk_count == -1
            || (*l).chunks.is_null()
            || b != h.last_buffer()
            || line != h.last_line() + 1
            || (*l).chunk_count + 1 >= (*l).chunk_capacity
        {
            return false;
        }
        let mut current_line = h.last_chunk_line();
        let mut current_index = h.last_chunk();
        if current_index < (*l).chunk_count - 1
            && line >= current_line + (*(*l).chunks.add(current_index as usize)).lines
        {
            current_line += (*(*l).chunks.add(current_index as usize)).lines;
            current_index += 1;
        }
        let chunk = (*l).chunks.add(current_index as usize);
        let added = (*chunk).lines + 1;
        if added >= 800
            || (added >= 400 && current_index == (*l).chunk_count - 1 && (*l).count - line <= 1)
        {
            return false;
        }
        (*chunk).bytes += len;
        (*chunk).lines = added;
        h.set_last_line(line);
        h.set_last_chunk_line(current_line);
        h.set_last_chunk(current_index);
        true
    }
}
#[inline(never)]
unsafe fn update_chunk(b: *mut c_void, line: i32, mut len: i32, kind: i32, host: *const Host) {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        let h = &*host;
        let l = lines(b, h);
        let mut current_line = h.last_chunk_line();
        let mut current_index = h.last_chunk();
        if (*l).chunk_count == -1 || len == 0 {
            return;
        }
        if (*l).chunks.is_null() {
            (*l).chunks = reovim_base::allocation::reovim_xmalloc(
                mem::size_of::<Chunk>() * 100,
                h.allocation(),
            )
            .cast();
            (*l).chunk_capacity = 100;
            (*l).chunk_count = 1;
            (*(*l).chunks).lines = 1;
            (*(*l).chunks).bytes = 1;
        }
        if kind == 3 && (*l).count == 1 {
            (*l).chunk_count = 1;
            (*(*l).chunks).lines = 1;
            (*(*l).chunks).bytes = (*l).text_length;
            return;
        }
        if b != h.last_buffer() || line != h.last_line() + 1 || kind != 1 {
            current_line = 1;
            current_index = 0;
            while current_index < (*l).chunk_count - 1
                && line >= current_line + (*(*l).chunks.add(current_index as usize)).lines
            {
                current_line += (*(*l).chunks.add(current_index as usize)).lines;
                current_index += 1;
            }
        } else if current_index < (*l).chunk_count - 1
            && line >= current_line + (*(*l).chunks.add(current_index as usize)).lines
        {
            current_line += (*(*l).chunks.add(current_index as usize)).lines;
            current_index += 1;
        }
        let mut chunk = (*l).chunks.add(current_index as usize);
        if kind == 2 {
            len = -len;
        }
        (*chunk).bytes += len;
        if kind == 1 {
            (*chunk).lines += 1;
            if (*l).chunk_count + 1 >= (*l).chunk_capacity {
                (*l).chunk_capacity = (*l).chunk_capacity * 3 / 2;
                (*l).chunks = reovim_xrealloc(
                    (*l).chunks.cast(),
                    mem::size_of::<Chunk>() * (*l).chunk_capacity as usize,
                    h.allocation(),
                )
                .cast();
            }
            if (*(*l).chunks.add(current_index as usize)).lines >= 800 {
                ptr::copy(
                    (*l).chunks.add(current_index as usize),
                    (*l).chunks.add(current_index as usize + 1),
                    ((*l).chunk_count - current_index) as usize,
                );
                let mut size = 0;
                let mut line_count = 0;
                while current_line < (*l).count && line_count < 400 {
                    let block = reovim_ml_find(b, current_line, 0x13, h);
                    if block.is_null() {
                        (*l).chunk_count = -1;
                        return;
                    }
                    let d = (*block).data.cast::<DataBlock>();
                    let count = (*l).high - (*l).low + 1;
                    let index = current_line - (*l).low;
                    current_line = (*l).high + 1;
                    let rest = count - index;
                    let end_index;
                    if line_count + rest > 400 {
                        end_index = index + 400 - line_count - 1;
                        line_count = 400;
                    } else {
                        end_index = count - 1;
                        line_count += rest;
                    }
                    let text_end = if index == 0 {
                        (*d).end as i32
                    } else {
                        (*indices(d).add((index - 1) as usize) & MASK) as i32
                    };
                    size += text_end - (*indices(d).add(end_index as usize) & MASK) as i32;
                }
                chunk = (*l).chunks.add(current_index as usize);
                (*chunk).lines = line_count;
                (*chunk.add(1)).lines -= line_count;
                (*chunk).bytes = size;
                (*chunk.add(1)).bytes -= size;
                (*l).chunk_count += 1;
                h.clear_last_buffer();
                return;
            } else if (*(*l).chunks.add(current_index as usize)).lines >= 400
                && current_index == (*l).chunk_count - 1
                && (*l).count - line <= 1
            {
                chunk = (*l).chunks.add(current_index as usize + 1);
                (*l).chunk_count += 1;
                if line == (*l).count {
                    (*chunk).lines = 0;
                    (*chunk).bytes = 0;
                } else {
                    let block = reovim_ml_find(b, (*l).count, 0x13, h);
                    if block.is_null() {
                        (*l).chunk_count = -1;
                        return;
                    }
                    let d = (*block).data.cast::<DataBlock>();
                    let rest = if (*d).count == 1 {
                        ((*d).end - (*d).start) as i32
                    } else {
                        (*indices(d).add(((*d).count - 2) as usize) & MASK) as i32
                            - (*d).start as i32
                    };
                    (*chunk).bytes = rest;
                    (*chunk).lines = 1;
                    (*chunk.sub(1)).bytes -= rest;
                    (*chunk.sub(1)).lines -= 1;
                }
            }
        } else if kind == 2 {
            (*chunk).lines -= 1;
            h.clear_last_buffer();
            if current_index < (*l).chunk_count - 1 && (*chunk).lines + (*chunk.add(1)).lines <= 400
            {
                current_index += 1;
                chunk = (*l).chunks.add(current_index as usize);
            } else if current_index == 0 && (*chunk).lines <= 0 {
                (*l).chunk_count -= 1;
                ptr::copy((*l).chunks.add(1), (*l).chunks, (*l).chunk_count as usize);
                return;
            } else if current_index == 0
                || ((*chunk).lines > 10 && (*chunk).lines + (*chunk.sub(1)).lines > 400)
            {
                return;
            }
            (*chunk.sub(1)).lines += (*chunk).lines;
            (*chunk.sub(1)).bytes += (*chunk).bytes;
            (*l).chunk_count -= 1;
            if current_index < (*l).chunk_count {
                ptr::copy(
                    (*l).chunks.add(current_index as usize + 1),
                    (*l).chunks.add(current_index as usize),
                    ((*l).chunk_count - current_index) as usize,
                );
            }
            return;
        }
        h.set_last_buffer(b);
        h.set_last_line(line);
        h.set_last_chunk_line(current_line);
        h.set_last_chunk(current_index);
    }
}
/// # Safety
/// off is writable when searching by byte offset; fileformat and option fields use Native layouts.
pub unsafe extern "C-unwind" fn reovim_ml_find_offset(
    b: *mut c_void,
    n: i32,
    off: *mut i32,
    no_ff: bool,
    host: *const Host,
) -> i32 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        let h = &*host;
        let l = lines(b, h);
        let dos = i32::from(!no_ff && reovim_upcall_l2_ml_get_fileformat(b) == 1);
        let mut extra = 0;
        let cache = n != 0 && dos == 0 && (*l).number == n;
        if n == 0 || (*l).number < n || !no_ff {
            reovim_ml_flush(*h.current(), false, h);
        } else if cache && (*l).byte_offset > 0 {
            return (*l).byte_offset as i32;
        }
        if crate::large_file::is_active(b) {
            // Ensure any dirty cached line in `b` is flushed before computing offsets.
            if *h.current() != b {
                reovim_ml_flush(b, false, h);
            }
            let no_eol_last = (*field::<i32>(b, B_P_FIXEOL) == 0 || *field::<i32>(b, B_P_BIN) != 0)
                && *field::<i32>(b, B_P_EOL) == 0;
            if let Some(res) = crate::large_file::find_offset(b, n, off, dos, no_eol_last) {
                return res;
            }
        }
        if (*l).chunk_count == -1 || (*l).chunks.is_null() || n < 0 {
            if no_ff && !(*l).file.is_null() && matches!(n, 1 | 2) {
                return n - 1;
            }
            return -1;
        }
        let offset = if off.is_null() { 0 } else { *off };
        if n == 0 && offset <= 0 {
            return 1;
        }
        let mut line = 1;
        let mut index = 0;
        let mut size = 0;
        while index < (*l).chunk_count - 1 {
            let chunk = (*l).chunks.add(index as usize);
            if !((n != 0 && n >= line + (*chunk).lines)
                || (offset != 0 && offset > size + (*chunk).bytes + dos * (*chunk).lines))
            {
                break;
            }
            line += (*chunk).lines;
            size += (*chunk).bytes;
            if offset != 0 && dos != 0 {
                size += (*chunk).lines;
            }
            index += 1;
        }
        while (n != 0 && line < n) || (offset != 0 && size < offset) {
            if line > (*l).count {
                return -1;
            }
            let block = reovim_ml_find(b, line, 0x13, h);
            if block.is_null() {
                return -1;
            }
            let d = (*block).data.cast::<DataBlock>();
            let count = (*l).high - (*l).low + 1;
            let start_index = line - (*l).low;
            let mut i = start_index;
            let text_end = if i == 0 {
                (*d).end as i32
            } else {
                (*indices(d).add((i - 1) as usize) & MASK) as i32
            };
            if n != 0 {
                if line + count - i >= n {
                    i += n - line - 1;
                } else {
                    i = count - 1;
                }
            } else {
                extra = 0;
                loop {
                    if offset < size + text_end - (*indices(d).add(i as usize) & MASK) as i32 + dos
                    {
                        break;
                    }
                    if dos != 0 {
                        size += 1;
                    }
                    if i == count - 1 {
                        extra = 1;
                        break;
                    }
                    i += 1;
                }
            }
            let len = text_end - (*indices(d).add(i as usize) & MASK) as i32;
            size += len;
            if offset != 0 && size >= offset {
                if size + dos == offset {
                    *off = 0;
                } else if i == start_index {
                    *off = offset - size + len;
                } else {
                    *off = offset - size + len
                        - (text_end - (*indices(d).add((i - 1) as usize) & MASK) as i32);
                }
                line += i - start_index + extra;
                if line > (*l).count {
                    return -1;
                }
                return line;
            }
            line = (*l).high + 1;
        }
        if n != 0 {
            if dos != 0 {
                size += n - 1;
            }
            if (*field::<i32>(b, B_P_FIXEOL) == 0 || *field::<i32>(b, B_P_BIN) != 0)
                && *field::<i32>(b, B_P_EOL) == 0
                && n > (*l).count
            {
                size -= dos + 1;
            }
        }
        if cache && size > 0 {
            (*l).byte_offset = size as usize;
        }
        size
    }
}

// Position iteration shares the same cached-line controller as text mutation.
/// # Safety
/// Position references a live current-buffer line and valid byte column.
pub unsafe extern "C-unwind" fn reovim_ml_position(p: *const Position, h: *const Host) -> *mut u8 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe { reovim_ml_get_impl(*(*h).current(), (*p).line, false, h).add((*p).col as usize) }
}
/// # Safety
/// Position references a live current buffer; the column obeys Native length arithmetic.
pub unsafe extern "C-unwind" fn reovim_ml_position_length(
    p: *const Position,
    h: *const Host,
) -> i32 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe { reovim_ml_get_length(*(*h).current(), (*p).line, h) - (*p).col }
}
/// # Safety
/// Position references a live line or the Native MAXCOL sentinel.
pub unsafe extern "C-unwind" fn reovim_ml_position_char(p: *const Position, h: *const Host) -> i32 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        if (*p).col == i32::MAX || (*p).col > reovim_ml_get_length(*(*h).current(), (*p).line, h) {
            0
        } else {
            reovim_base::utf8::reovim_utf_ptr2char(reovim_ml_position(p, h))
        }
    }
}
/// Per-line chunk update for `k` lines at slot `index` of `d`, as `reovim_ml_delete_impl` does.
unsafe fn delete_block_lines_one_by_one(
    b: *mut c_void,
    first: i32,
    k: i32,
    d: *mut DataBlock,
    index: i32,
    h: &Host,
) {
    // SAFETY: Caller guarantees `b`, `d`, and `h` are live and `index..index+k` are valid in `d`.
    unsafe {
        for j in 0..k {
            let slot = (index + j) as usize;
            let start = (*indices(d).add(slot) & MASK) as i32;
            let sz = if slot == 0 {
                (*d).end.wrapping_sub(start as u32)
            } else {
                (*indices(d).add(slot - 1) & MASK).wrapping_sub(start as u32)
            } as i32;
            update_chunk(b, first, sz, 2, h);
        }
    }
}

/// Updates `(*l).chunks` when deleting `k` contiguous lines starting at `first`
/// from `DataBlock` `d` at slot `index` (`RS-088`).
unsafe fn update_chunk_delete_block(
    b: *mut c_void,
    first: i32,
    k: i32,
    total_bytes: i32,
    d: *mut DataBlock,
    index: i32,
    h: &Host,
) {
    // SAFETY: Caller guarantees `b`, `d`, and `h` are live and `index..index+k` are valid in `d`.
    unsafe {
        let l = lines(b, h);
        if (*l).chunk_count == -1 || total_bytes == 0 {
            return;
        }
        if (*l).chunks.is_null() || (*l).chunk_count <= 0 {
            // `update_chunk` allocates the chunk array on first use; preserve parity.
            delete_block_lines_one_by_one(b, first, k, d, index, h);
            return;
        }
        h.clear_last_buffer();
        let mut current_line = 1;
        let mut current_index = 0;
        while current_index < (*l).chunk_count - 1
            && first >= current_line + (*(*l).chunks.add(current_index as usize)).lines
        {
            current_line += (*(*l).chunks.add(current_index as usize)).lines;
            current_index += 1;
        }
        let chunk = (*l).chunks.add(current_index as usize);
        if first + k <= current_line + (*chunk).lines {
            // Fast path: all `k` deleted lines lie within one chunk.
            (*chunk).lines -= k;
            (*chunk).bytes -= total_bytes;
            let mut idx = current_index;
            let mut c = chunk;
            if idx < (*l).chunk_count - 1 && (*c).lines + (*c.add(1)).lines <= 400 {
                idx += 1;
                c = (*l).chunks.add(idx as usize);
            } else if idx == 0 && (*c).lines <= 0 {
                (*l).chunk_count -= 1;
                if (*l).chunk_count > 0 {
                    ptr::copy((*l).chunks.add(1), (*l).chunks, (*l).chunk_count as usize);
                }
                return;
            } else if idx == 0 || ((*c).lines > 10 && (*c).lines + (*c.sub(1)).lines > 400) {
                return;
            }
            (*c.sub(1)).lines += (*c).lines;
            (*c.sub(1)).bytes += (*c).bytes;
            (*l).chunk_count -= 1;
            if idx < (*l).chunk_count {
                ptr::copy(
                    (*l).chunks.add(idx as usize + 1),
                    (*l).chunks.add(idx as usize),
                    ((*l).chunk_count - idx) as usize,
                );
            }
            return;
        }
        // Straddle fallback: update each line across the chunk boundary.
        delete_block_lines_one_by_one(b, first, k, d, index, h);
    }
}

/// Bulk-deletes up to `count` contiguous lines starting at 1-based `first` (`RS-088`).
/// Returns the number of lines deleted.
/// # Safety
/// `b` and `host` are live and follow Native memline delete ownership contracts.
pub unsafe fn reovim_ml_delete_range(
    b: *mut c_void,
    first: i32,
    count: i32,
    flags: i32,
    host: *const Host,
) -> i32 {
    // SAFETY: Caller guarantees live `b` and `host` on the main editor thread.
    unsafe {
        if count <= 0 || first < 1 {
            return 0;
        }
        bump_edit_generation();
        let h = &*host;
        reovim_ml_flush(b, false, h);
        let l = lines(b, h);
        if crate::large_file::is_active(b) {
            if (*l).flags & 1 != 0 || first > (*l).count {
                return 0;
            }
            let avail = ((*l).count - first + 1).min(count);
            let mut k = avail;
            if k >= (*l).count {
                // Leave 1 line for `reovim_ml_delete_impl` to handle the empty-buffer sentinel.
                k = (*l).count - 1;
            }
            let mut deleted = 0;
            if k > 0 {
                let end = first + k - 1;
                if *field::<usize>(b, B_UPDATE_CALLBACKS_SIZE) != 0 {
                    for ln in first..=end {
                        if let Some((old_ptr, old_len)) = crate::large_file::get_line(b, ln) {
                            reovim_ml_deleted_len(
                                b,
                                old_ptr,
                                (old_len.saturating_sub(1)) as isize,
                                h,
                            );
                        }
                    }
                }
                if crate::large_file::delete_range(b, first, end) {
                    if h.lowest() != 0 && h.lowest() > first {
                        h.set_lowest((h.lowest() - k).max(first));
                    }
                    if *field::<i32>(b, B_PREV_LINE_COUNT) == 0 {
                        *field::<i32>(b, B_PREV_LINE_COUNT) = (*l).count;
                    }
                    (*l).count -= k;
                    if (*l).count == 0 {
                        // `large_file::delete_range` already restores the 1-line empty sentinel.
                        (*l).count = 1;
                        (*l).flags |= 1;
                    }
                    (*l).number = 0;
                    (*l).flags |= 4 | 8;
                    (*l).chunk_count = -1;
                    deleted += k;
                }
            }
            if deleted < avail && reovim_ml_delete_impl(b, first, flags, h) != 0 {
                deleted += 1;
            }
            return deleted;
        }
        let mut deleted = 0;
        while deleted < count {
            if (*l).flags & 1 != 0 || first > (*l).count {
                break;
            }
            let remaining = count - deleted;
            if (*l).count == 1 || remaining == 1 {
                if reovim_ml_delete_impl(b, first, flags, h) == 0 {
                    break;
                }
                deleted += 1;
                continue;
            }
            let m = (*l).file;
            if m.is_null() {
                break;
            }
            let block = reovim_ml_find(b, first, 0x01, h);
            if block.is_null() {
                break;
            }
            let d = (*block).data.cast::<DataBlock>();
            let blk_count = (*l).high - (*l).low + 1;
            let index = first - (*l).low;
            // Leave at least 1 line for `reovim_ml_delete_impl` to handle the empty-buffer sentinel.
            let k = remaining.min(blk_count - index).min((*l).count - 1);
            if k <= 1 {
                if reovim_ml_delete_impl(b, first, flags, h) == 0 {
                    break;
                }
                deleted += 1;
                continue;
            }
            let hi_end = if index == 0 {
                (*d).end
            } else {
                *indices(d).add((index - 1) as usize) & MASK
            };
            let lo_start = *indices(d).add((index + k - 1) as usize) & MASK;
            let total_bytes = hi_end.wrapping_sub(lo_start);
            if *h.inhibit() == 0 {
                if !*field::<bool>(b, B_UPDATE_NEED_CODEPOINTS) {
                    let bytes = total_bytes as usize;
                    *field::<usize>(b, DELETED_BYTES) =
                        (*field::<usize>(b, DELETED_BYTES)).wrapping_add(bytes);
                    *field::<usize>(b, DELETED_BYTES2) =
                        (*field::<usize>(b, DELETED_BYTES2)).wrapping_add(bytes);
                } else {
                    for j in 0..k {
                        let slot = (index + j) as usize;
                        let s = (*indices(d).add(slot) & MASK) as usize;
                        let sz = if slot == 0 {
                            (*d).end.wrapping_sub(s as u32)
                        } else {
                            (*indices(d).add(slot - 1) & MASK).wrapping_sub(s as u32)
                        } as isize;
                        reovim_ml_deleted_len(b, d.cast::<u8>().add(s), sz - 1, h);
                    }
                }
            }
            // Update chunks BEFORE mutating `DataBlock` indices (needed if straddling a chunk).
            update_chunk_delete_block(b, first, k, total_bytes as i32, d, index, h);
            if h.lowest() != 0 && h.lowest() > first {
                h.set_lowest((h.lowest() - k).max(first));
            }
            if *field::<i32>(b, B_PREV_LINE_COUNT) == 0 {
                *field::<i32>(b, B_PREV_LINE_COUNT) = (*l).count;
            }
            (*l).count -= k;
            (*l).added -= k;
            (*l).high -= k;
            if k == blk_count {
                memfile::reovim_mf_free(m, block, h.memfile());
                (*l).locked = ptr::null_mut();
                let mut stack_index = (*l).top - 1;
                while stack_index >= 0 {
                    (*l).top = 0;
                    let ip = (*l).stack.add(stack_index as usize);
                    let p_idx = (*ip).index;
                    let p_block = memfile::reovim_mf_get(m, (*ip).number, 1, h.memfile());
                    if p_block.is_null() {
                        return deleted;
                    }
                    let p = (*p_block).data.cast::<PointerBlock>();
                    if (*p).id != POINTER {
                        reovim_upcall_l2_ml_error(10, b, 0);
                        memfile::reovim_mf_put(m, p_block, false, false, h.memfile());
                        return deleted;
                    }
                    (*p).count -= 1;
                    let p_count = i32::from((*p).count);
                    if p_count == 0 {
                        memfile::reovim_mf_free(m, p_block, h.memfile());
                    } else {
                        if p_count != p_idx {
                            ptr::copy(
                                entries(p).add((p_idx + 1) as usize),
                                entries(p).add(p_idx as usize),
                                (p_count - p_idx) as usize,
                            );
                        }
                        memfile::reovim_mf_put(m, p_block, true, false, h.memfile());
                        (*l).top = stack_index;
                        if (*l).added != 0 {
                            reovim_ml_lineadd(b, (*l).added, h);
                            (*(*l).stack.add((*l).top as usize)).high += (*l).added;
                        }
                        (*l).top += 1;
                        break;
                    }
                    stack_index -= 1;
                }
            } else {
                let text_start = (*d).start as usize;
                ptr::copy(
                    d.cast::<u8>().add(text_start),
                    d.cast::<u8>().add(text_start + total_bytes as usize),
                    (lo_start as usize).saturating_sub(text_start),
                );
                let moved = (blk_count - index - k) as usize;
                let dst = indices(d).add(index as usize);
                let src = indices(d).add((index + k) as usize);
                for j in 0..moved {
                    *dst.add(j) = (*src.add(j)).wrapping_add(total_bytes);
                }
                (*d).free = (*d).free.wrapping_add(total_bytes + 4 * k as u32);
                (*d).start = (*d).start.wrapping_add(total_bytes);
                (*d).count -= i64::from(k);
                (*l).flags |= 4 | 8;
            }
            deleted += k;
        }
        deleted
    }
}

/// Appends a slice of `(text_ptr, len_with_nul)` lines after 0-based `after_lnum` with
/// a single upfront flush and open check (`RS-097`/`RS-130`).
/// Returns the number of lines successfully appended.
/// # Safety
/// Every `(ptr, len)` entry is a valid NUL-terminated buffer of `len` bytes (`len > 0`).
pub unsafe fn reovim_ml_append_bulk_ptrs(
    b: *mut c_void,
    after_lnum: i32,
    items: &[(*mut u8, i32)],
    flags: i32,
    host: *const Host,
) -> usize {
    // SAFETY: Caller guarantees live `b`, `host`, and valid `(ptr, len)` slices.
    unsafe {
        if items.is_empty() {
            return 0;
        }
        let h = &*host;
        let l = lines(b, h);
        if (*l).file.is_null() {
            if b == *h.current() {
                if reovim_upcall_l2_ml_open_buffer() == 0 {
                    return 0;
                }
            } else {
                return 0;
            }
        }
        if after_lnum > (*l).count {
            return 0;
        }
        if (*l).number != 0 {
            reovim_ml_flush(b, false, h);
        }
        let mut appended = 0usize;
        for (n, &(text, len)) in (after_lnum..).zip(items.iter()) {
            if reovim_ml_append_impl(b, n, text, len, flags, h) == 0 {
                break;
            }
            appended += 1;
        }
        appended
    }
}

/// # Safety
/// Buffer, input text and host callbacks obey the append controller's ownership contract.
pub unsafe extern "C-unwind" fn reovim_ml_append_flush(
    b: *mut c_void,
    n: i32,
    text: *mut u8,
    len: i32,
    flags: i32,
    host: *const Host,
) -> i32 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        let h = &*host;
        let l = lines(b, h);
        if n > (*l).count {
            return 0;
        }
        if (*l).number != 0 {
            reovim_ml_flush(b, false, h);
        }
        reovim_ml_append_impl(b, n, text, len, flags, h)
    }
}
/// # Safety
/// Current-buffer globals remain live through open/flush callbacks; input survives those callbacks.
pub unsafe extern "C-unwind" fn reovim_ml_append_current(
    n: i32,
    text: *mut u8,
    len: i32,
    flags: i32,
    host: *const Host,
) -> i32 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        let h = &*host;
        if (*lines(*h.current(), h)).file.is_null() && reovim_upcall_l2_ml_open_buffer() == 0 {
            return 0;
        }
        reovim_ml_append_flush(*h.current(), n, text, len, flags, h)
    }
}
/// # Safety
/// Buffer and text obey the append controller's ownership contract.
pub unsafe extern "C-unwind" fn reovim_ml_append_buffer(
    b: *mut c_void,
    n: i32,
    text: *mut u8,
    len: i32,
    newfile: bool,
    host: *const Host,
) -> i32 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        if (*lines(b, &*host)).file.is_null() {
            return 0;
        }
        reovim_ml_append_flush(b, n, text, len, i32::from(newfile), host)
    }
}
/// # Safety
/// Current buffer and line number obey Native delete flags and cache ownership.
pub unsafe extern "C-unwind" fn reovim_ml_delete_current(
    n: i32,
    flags: i32,
    host: *const Host,
) -> i32 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        let h = &*host;
        reovim_ml_flush(*h.current(), false, h);
        if n < 1 || n > (*lines(*h.current(), h)).count {
            return 0;
        }
        reovim_ml_delete_impl(*h.current(), n, flags, h)
    }
}
/// # Safety
/// Buffer and flags obey Native delete ownership; flush may update buffer cache fields.
pub unsafe extern "C-unwind" fn reovim_ml_delete_buffer(
    b: *mut c_void,
    n: i32,
    message: bool,
    host: *const Host,
) -> i32 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        reovim_ml_flush(b, false, host);
        reovim_ml_delete_impl(b, n, i32::from(message), host)
    }
}
/// # Safety
/// Writable position and current buffer obey Native byte-column and cluster contracts.
pub unsafe extern "C-unwind" fn reovim_ml_increment(p: *mut Position, host: *const Host) -> i32 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        if (*p).col != i32::MAX {
            let text = reovim_ml_position(p, host);
            if *text != 0 {
                let len = reovim_upcall_l2_ml_utfc_ptr2len(text);
                (*p).col += len;
                return if *text.add(len as usize) != 0 { 0 } else { 2 };
            }
        }
        if (*p).line != (*lines(*(*host).current(), &*host)).count {
            (*p).col = 0;
            (*p).line += 1;
            (*p).extra = 0;
            1
        } else {
            -1
        }
    }
}
/// # Safety
/// Writable position and buffer obey increment's cluster ownership contract.
pub unsafe extern "C-unwind" fn reovim_ml_increment_skip(p: *mut Position, h: *const Host) -> i32 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        let r = reovim_ml_increment(p, h);
        if r >= 1 && (*p).col != 0 {
            reovim_ml_increment(p, h)
        } else {
            r
        }
    }
}
/// # Safety
/// Writable position and current buffer obey Native column/sentinel contracts.
pub unsafe extern "C-unwind" fn reovim_ml_decrement(p: *mut Position, h: *const Host) -> i32 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        (*p).extra = 0;
        let result = if (*p).col == i32::MAX {
            0
        } else if (*p).col > 0 {
            (*p).col -= 1;
            0
        } else if (*p).line > 1 {
            (*p).line -= 1;
            1
        } else {
            return -1;
        };
        let text = reovim_ml_get_impl(*(*h).current(), (*p).line, false, h);
        if (*p).col == i32::MAX || result == 1 {
            (*p).col = reovim_ml_get_length(*(*h).current(), (*p).line, h);
        }
        (*p).col -= reovim_upcall_l2_ml_utf_head_off(text, text.add((*p).col as usize));
        result
    }
}
/// # Safety
/// Writable position and current buffer obey decrement's ownership contract.
pub unsafe extern "C-unwind" fn reovim_ml_decrement_skip(p: *mut Position, h: *const Host) -> i32 {
    // SAFETY: Caller upholds memline buffer, block, and host pointer invariants.
    unsafe {
        let r = reovim_ml_decrement(p, h);
        if r == 1 && (*p).col != 0 {
            reovim_ml_decrement(p, h)
        } else {
            r
        }
    }
}

/// Bulk-appends `\n`-terminated lines from `body` into a freshly opened empty
/// current buffer (`from == 0`, `newfile == true`, `count == 1`, `EMPTY_ML_FLAG`).
///
/// Packs lines directly into the locked `DataBlock` for the common case (~98.5%
/// of lines) and delegates block-boundary and multi-page lines to
/// `reovim_ml_append_impl`, preserving all `PointerBlock`, `ml_stack`, `chunks`,
/// and `B_PREV_LINE_COUNT` invariants.
///
/// Returns `Some((lines_appended, consumed_bytes))` on success, or `None` if
/// preconditions do not hold (caller falls back to the streaming reader).
///
/// # Safety
/// `body` contains valid UTF-8 with no embedded NUL bytes; `hash` is null or a
/// valid initialized SHA-256 context; `host` points to the live memline host.
pub unsafe fn ml_append_bulk_current(
    body: &[u8],
    is_dos: bool,
    hash: *mut reovim_base::sha256::Context,
    host: *const Host,
) -> Option<(i32, usize)> {
    // SAFETY: Caller guarantees `body` is valid NUL-free UTF-8, `hash` is null or an initialized
    // SHA-256 context, and `host` points to the live memline host on the main thread.
    unsafe {
        let h = &*host;
        let b = *h.current();
        let l = lines(b, h);
        if (*l).file.is_null() || (*l).count != 1 || (*l).flags & 1 == 0 || (*l).chunk_count == -1 {
            return None;
        }
        bump_edit_generation();
        let first_nl =
            reovim_base::libc_ext::memchr(body.as_ptr().cast(), i32::from(b'\n'), body.len());
        if first_nl.is_null() {
            return Some((0, 0));
        }
        let first_nl_pos = first_nl.cast::<u8>().offset_from(body.as_ptr()) as usize;
        let first_len =
            if is_dos && first_nl_pos > 0 && *body.as_ptr().add(first_nl_pos - 1) == b'\r' {
                first_nl_pos - 1
            } else {
                first_nl_pos
            };
        let mut block = reovim_ml_find(b, 1, 0x13, h);
        if block.is_null() {
            return None;
        }
        let mut d = (*block).data.cast::<DataBlock>();
        let initial_free = (*d)
            .end
            .wrapping_sub(mem::offset_of!(DataBlock, indices) as u32);
        if (first_len as u64).saturating_add(5) > u64::from(initial_free) {
            return None;
        }
        if h.lowest() != 0 && h.lowest() > 0 {
            h.set_lowest(1);
        }
        if *field::<i32>(b, B_PREV_LINE_COUNT) == 0 {
            *field::<i32>(b, B_PREV_LINE_COUNT) = 1;
        }
        (*d).start = (*d).end;
        (*d).free = initial_free;
        (*d).count = 0;
        (*l).flags &= !1;
        (*l).flags |= 4;
        (*l).count = 0;
        (*l).high = (*l).low - 1;
        (*l).added = -1;

        if (*l).chunks.is_null() {
            (*l).chunks = reovim_base::allocation::reovim_xmalloc(
                mem::size_of::<Chunk>() * 100,
                h.allocation(),
            )
            .cast();
            (*l).chunk_capacity = 100;
        }
        (*l).chunk_count = 1;
        (*(*l).chunks).lines = 0;
        (*(*l).chunks).bytes = 0;
        let mut chunk_idx: i32 = 0;
        let mut chunk_start_line: i32 = 1;

        let mut d_start = (*d).start;
        let mut d_free = (*d).free;
        let mut d_count = 0usize;
        let mut d_indices = indices(d);
        let mut l_count = 0i32;
        let mut l_high = (*l).high;
        let mut l_added = (*l).added;
        let mut pos = 0usize;
        let mut stack_buf = [0u8; 4096];

        while pos < body.len() {
            let nl_ptr = reovim_base::libc_ext::memchr(
                body.as_ptr().add(pos).cast(),
                i32::from(b'\n'),
                body.len() - pos,
            );
            if nl_ptr.is_null() {
                break;
            }
            let nl_pos = nl_ptr.cast::<u8>().offset_from(body.as_ptr()) as usize;
            let line_end = if is_dos && nl_pos > pos && *body.as_ptr().add(nl_pos - 1) == b'\r' {
                nl_pos - 1
            } else {
                nl_pos
            };
            let line_len = line_end - pos;
            let len = line_len + 1;
            let needed = len + 4;

            if (needed as u64) <= u64::from(d_free) {
                d_start -= len as u32;
                d_free -= needed as u32;
                *d_indices.add(d_count) = d_start;
                let dst = d.cast::<u8>().add(d_start as usize);
                ptr::copy_nonoverlapping(body.as_ptr().add(pos), dst, line_len);
                *dst.add(line_len) = 0;
                if !hash.is_null() {
                    reovim_base::sha256::reovim_sha256_update(hash, dst, len);
                }
                d_count += 1;
                l_count += 1;
                l_high += 1;
                l_added += 1;

                let chunk = (*l).chunks.add(chunk_idx as usize);
                (*chunk).lines += 1;
                (*chunk).bytes += len as i32;
                if (*chunk).lines >= 400 {
                    if (*l).chunk_count + 1 >= (*l).chunk_capacity {
                        (*l).chunk_capacity = (*l).chunk_capacity * 3 / 2;
                        (*l).chunks = reovim_xrealloc(
                            (*l).chunks.cast(),
                            mem::size_of::<Chunk>() * (*l).chunk_capacity as usize,
                            h.allocation(),
                        )
                        .cast();
                    }
                    chunk_start_line += (*(*l).chunks.add(chunk_idx as usize)).lines;
                    chunk_idx += 1;
                    (*l).chunk_count = chunk_idx + 1;
                    let next_chunk = (*l).chunks.add(chunk_idx as usize);
                    (*next_chunk).lines = 0;
                    (*next_chunk).bytes = 0;
                }
            } else {
                (*d).start = d_start;
                (*d).free = d_free;
                (*d).count = d_count as i64;
                (*l).count = l_count;
                (*l).high = l_high;
                (*l).added = l_added;
                (*l).flags |= 4;
                h.set_last_buffer(b);
                h.set_last_line(l_count);
                h.set_last_chunk(chunk_idx);
                h.set_last_chunk_line(chunk_start_line);

                let mut heap_buf = Vec::new();
                let line_nul_ptr = if len <= stack_buf.len() {
                    ptr::copy_nonoverlapping(
                        body.as_ptr().add(pos),
                        stack_buf.as_mut_ptr(),
                        line_len,
                    );
                    stack_buf[line_len] = 0;
                    stack_buf.as_mut_ptr()
                } else {
                    heap_buf.reserve_exact(len);
                    heap_buf.extend_from_slice(&body[pos..line_end]);
                    heap_buf.push(0);
                    heap_buf.as_mut_ptr()
                };
                if reovim_ml_append_impl(b, l_count, line_nul_ptr, len as i32, 1, h) == 0 {
                    return None;
                }
                if !hash.is_null() {
                    reovim_base::sha256::reovim_sha256_update(hash, line_nul_ptr, len);
                }
                l_count += 1;
                chunk_idx = (*l).chunk_count - 1;
                if h.last_buffer() == b && h.last_chunk() == chunk_idx {
                    chunk_start_line = h.last_chunk_line();
                } else {
                    chunk_start_line = l_count - (*(*l).chunks.add(chunk_idx as usize)).lines + 1;
                }
                block = reovim_ml_find(b, l_count, 0x13, h);
                if block.is_null() {
                    return None;
                }
                d = (*block).data.cast::<DataBlock>();
                d_start = (*d).start;
                d_free = (*d).free;
                d_count = (*d).count as usize;
                d_indices = indices(d);
                l_high = (*l).high;
                l_added = (*l).added;
            }
            pos = nl_pos + 1;
        }

        (*d).start = d_start;
        (*d).free = d_free;
        (*d).count = d_count as i64;
        (*l).count = l_count;
        (*l).high = l_high;
        (*l).added = l_added;
        (*l).flags |= 4;
        h.clear_last_buffer();

        if reovim_ml_append_impl(b, l_count, c"".as_ptr().cast_mut().cast(), 1, 1, h) == 0 {
            return None;
        }
        Some((l_count, pos))
    }
}

/// Attaches a streaming-indexed `LargeFileStore` to the current empty buffer (`WS-S1`).
///
/// Matches `ml_append_bulk_current`'s post-condition: `(*l).count = line_count + 1` (including the
/// trailing empty placeholder line removed by `readfile` after handling any `tail`).
///
/// # Safety
/// Caller guarantees `host` points to the live memline host on the main editor thread.
pub unsafe fn ml_attach_large_file_current(
    idx: crate::large_file::IndexedFile,
    host: *const Host,
) -> Option<i32> {
    // SAFETY: Main-thread current buffer and memline host are live.
    unsafe {
        let h = &*host;
        let b = *h.current();
        let l = lines(b, h);
        if (*l).file.is_null() || (*l).count != 1 || (*l).flags & 1 == 0 {
            return None;
        }
        bump_edit_generation();
        let line_count = crate::large_file::attach(b, idx);
        (*l).count = line_count + 1;
        (*l).flags = ((*l).flags & !1) | 4;
        (*l).number = 0;
        (*l).chunk_count = -1;
        h.clear_last_buffer();
        Some(line_count)
    }
}

#[cfg(test)]
mod tests {
    fn cached_lines(count: i32, number: i32, file: *mut crate::memfile::MemFile) -> super::Lines {
        super::Lines {
            count,
            file,
            stack: core::ptr::null_mut(),
            top: 0,
            capacity: 0,
            flags: 0,
            text_length: 1,
            number,
            text: core::ptr::null_mut(),
            byte_offset: 0,
            fileformat: 0,
            locked: core::ptr::null_mut(),
            low: 0,
            high: 0,
            added: 0,
            chunks: core::ptr::null_mut(),
            chunk_capacity: 0,
            chunk_count: 0,
        }
    }

    #[test]
    fn read_cache_hit_matches_ml_get_fast_path_conditions() {
        let h = super::Host(0);
        // Never dereferenced: read_cache_hit only checks it for null.
        let file = core::ptr::NonNull::<crate::memfile::MemFile>::dangling().as_ptr();
        // Hit: file open, line in range, cached line is the requested one.
        assert!(super::read_cache_hit(&cached_lines(10, 5, file), 5, &h));
        assert!(super::read_cache_hit(&cached_lines(10, 10, file), 10, &h));
        // Line 0 is looked up as line 1.
        assert!(super::read_cache_hit(&cached_lines(10, 1, file), 0, &h));
        // Misses: no memfile, past the last line, a different cached line.
        assert!(!super::read_cache_hit(
            &cached_lines(10, 5, core::ptr::null_mut()),
            5,
            &h
        ));
        assert!(!super::read_cache_hit(&cached_lines(10, 11, file), 11, &h));
        assert!(!super::read_cache_hit(&cached_lines(10, 4, file), 5, &h));
        assert!(!super::read_cache_hit(&cached_lines(10, 0, file), 0, &h));
    }
}
