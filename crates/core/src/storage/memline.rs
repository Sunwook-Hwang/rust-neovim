//! Cached lines and block-tree traversal compose the Rust memfile controller directly.
use super::memfile::{self, Block, Host as MemfileHost, MemFile};
use crate::{
    allocation::{AllocationHost, reovim_xfree, reovim_xmemdup, reovim_xmemdupz, reovim_xrealloc},
    garray::string_len,
    text_unicode::reovim_text_utflen,
};
use core::{ffi::c_void, mem, ptr};
const MARK: u32 = 1 << 31;
const MASK: u32 = !MARK;
const DATA: u16 = 0x6461;
const POINTER: u16 = 0x7074;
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
#[repr(C)]
pub struct Host {
    pub memfile: *const MemfileHost,
    pub allocation: *const AllocationHost,
    pub current: *mut *mut c_void,
    pub lines_offset: usize,
    pub previous_lines: usize,
    pub flush_count: usize,
    pub deleted_bytes: usize,
    pub deleted_bytes2: usize,
    pub deleted_points: usize,
    pub deleted_units: usize,
    pub need_points: usize,
    pub callbacks_size: usize,
    pub inhibit: *const i32,
    pub recursive: *mut i32,
    pub questions: *mut u8,
    pub flushing: *mut bool,
    pub lowest: *mut i32,
    pub last_buffer: *mut *mut c_void,
    pub last_line: *mut i32,
    pub last_chunk_line: *mut i32,
    pub last_chunk: *mut i32,
    pub fixeol: usize,
    pub binary: usize,
    pub eol: usize,
    pub file_format: unsafe extern "C" fn(*mut c_void) -> i32,
    pub allocate_lines: bool,
    pub error: unsafe extern "C-unwind" fn(i32, *mut c_void, i64),
    pub open_buffer: unsafe extern "C-unwind" fn() -> i32,
}
unsafe fn field<T>(b: *mut c_void, o: usize) -> *mut T {
    unsafe { b.cast::<u8>().add(o).cast() }
}
unsafe fn lines(b: *mut c_void, h: &Host) -> *mut Lines {
    unsafe { field(b, h.lines_offset) }
}
unsafe fn indices(d: *mut DataBlock) -> *mut u32 {
    unsafe { ptr::addr_of_mut!((*d).indices).cast() }
}
unsafe fn entries(p: *mut PointerBlock) -> *mut Entry {
    unsafe { ptr::addr_of_mut!((*p).entries).cast() }
}
unsafe fn error_line(b: *mut c_void, n: i32, h: &Host) -> *mut u8 {
    unsafe {
        ptr::copy_nonoverlapping(c"???".as_ptr().cast::<u8>(), h.questions, 4);
        let l = lines(b, h);
        (*l).text_length = 4;
        (*l).number = n;
        h.questions
    }
}
/// # Safety
/// Buffer and host fields are live; cached text may be invalidated by the original flush/read sequence.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ml_get_impl(
    b: *mut c_void,
    n: i32,
    change: bool,
    host: *const Host,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        let l = lines(b, h);
        // The existing cache is valid only after the original range/file checks.
        // Read hits perform no callback, flush, ownership change or retained lookup.
        if !change
            && !(*l).file.is_null()
            && n <= (*l).count
            && (*l).number == n.max(1)
            && (!h.allocate_lines || (*l).flags & (2 | 16) != 0)
        {
            return (*l).text;
        }
        ml_get_impl_slow(b, n, change, h)
    }
}

#[inline(never)]
unsafe fn ml_get_impl_slow(b: *mut c_void, mut n: i32, change: bool, host: *const Host) -> *mut u8 {
    unsafe {
        let h = &*host;
        let l = lines(b, h);
        if (*l).file.is_null() {
            (*l).text_length = 1;
            return c"".as_ptr().cast_mut().cast();
        }
        if n > (*l).count {
            if *h.recursive == 0 {
                *h.recursive += 1;
                (h.error)(0, b, i64::from(n));
                *h.recursive -= 1;
            }
            reovim_ml_flush(b, false, h);
            return error_line(b, n, h);
        }
        n = n.max(1);
        if (*l).number != n {
            reovim_ml_flush(b, false, h);
            let block = reovim_ml_find(b, n, 0x13, h);
            if block.is_null() {
                if *h.recursive == 0 {
                    *h.recursive += 1;
                    (h.error)(1, b, i64::from(n));
                    *h.recursive -= 1;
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
            (*l).flags &= !(2 | 16);
        }
        if change {
            (*l).flags |= 4 | 8;
            if h.allocate_lines && (*l).flags & 16 != 0 {
                (*l).flags |= 2;
            }
            reovim_ml_deleted_len(b, (*l).text, -1, h);
        }
        if h.allocate_lines && (*l).flags & (2 | 16) == 0 {
            (*l).text =
                reovim_xmemdup((*l).text.cast(), (*l).text_length as usize, h.allocation).cast();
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
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ml_get_length(
    b: *mut c_void,
    n: i32,
    host: *const Host,
) -> i32 {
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ml_deleted_len(
    b: *mut c_void,
    text: *mut u8,
    mut len: isize,
    host: *const Host,
) {
    unsafe {
        let h = &*host;
        if *h.inhibit != 0 {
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
            unsafe extern "C" {
                fn strnlen(text: *const core::ffi::c_char, bound: usize) -> usize;
            }
            len = strnlen(text.cast(), len as usize) as isize;
        } else if len == -1 {
            len = string_len(text) as isize;
        }
        let bytes = (len as usize).wrapping_add(1);
        *field::<usize>(b, h.deleted_bytes) =
            (*field::<usize>(b, h.deleted_bytes)).wrapping_add(bytes);
        *field::<usize>(b, h.deleted_bytes2) =
            (*field::<usize>(b, h.deleted_bytes2)).wrapping_add(bytes);
        if *field::<bool>(b, h.need_points) {
            reovim_text_utflen(
                text,
                len as usize,
                field(b, h.deleted_points),
                field(b, h.deleted_units),
            );
            *field::<usize>(b, h.deleted_points) += 1;
            *field::<usize>(b, h.deleted_units) += 1;
        }
    }
}
/// # Safety
/// Counter outputs are writable/disjoint and the buffer owns deleted-length counters.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ml_flush_deleted(
    b: *mut c_void,
    points: *mut usize,
    units: *mut usize,
    host: *const Host,
) -> usize {
    unsafe {
        let h = &*host;
        let bytes = *field::<usize>(b, h.deleted_bytes);
        *points = *field::<usize>(b, h.deleted_points);
        *units = *field::<usize>(b, h.deleted_units);
        *field::<usize>(b, h.deleted_bytes) = 0;
        *field::<usize>(b, h.deleted_points) = 0;
        *field::<usize>(b, h.deleted_units) = 0;
        bytes
    }
}
/// # Safety
/// Tree stack and Native maps share live ownership; failed insertion/deletion restores original counts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ml_find(
    b: *mut c_void,
    n: i32,
    action: i32,
    host: *const Host,
) -> *mut Block {
    unsafe {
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
                h.memfile,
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
            let block = memfile::reovim_mf_get(m, number, pages as u32, h.memfile);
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
                (h.error)(2, b, 0);
                memfile::reovim_mf_put(m, block, false, false, h.memfile);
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
                        let translated = memfile::reovim_mf_translate_delete(m, number, h.memfile);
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
                    (h.error)(3, b, i64::from(n - (*l).count));
                } else {
                    (h.error)(4, b, number);
                }
                memfile::reovim_mf_put(m, block, false, false, h.memfile);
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
            memfile::reovim_mf_put(m, block, dirty, false, h.memfile);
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ml_add_stack(b: *mut c_void, host: *const Host) -> i32 {
    unsafe {
        let h = &*host;
        let l = lines(b, h);
        let top = (*l).top;
        if top == (*l).capacity {
            (*l).capacity += 5;
            (*l).stack = reovim_xrealloc(
                (*l).stack.cast(),
                mem::size_of::<Stack>() * (*l).capacity as usize,
                h.allocation,
            )
            .cast();
        }
        (*l).top += 1;
        top
    }
}
/// # Safety
/// Every active stack entry points to the Native pointer tree and its selected branch.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ml_lineadd(b: *mut c_void, count: i32, host: *const Host) {
    unsafe {
        let h = &*host;
        let l = lines(b, h);
        let mut index = (*l).top - 1;
        while index >= 0 {
            let ip = (*l).stack.add(index as usize);
            let block = memfile::reovim_mf_get((*l).file, (*ip).number, 1, h.memfile);
            if block.is_null() {
                break;
            }
            let p = (*block).data.cast::<PointerBlock>();
            if (*p).id != POINTER {
                memfile::reovim_mf_put((*l).file, block, false, false, h.memfile);
                (h.error)(5, b, 0);
                break;
            }
            (*entries(p).add((*ip).index as usize)).count += count;
            (*ip).high += count;
            memfile::reovim_mf_put((*l).file, block, true, false, h.memfile);
            index -= 1;
        }
    }
}
/// # Safety
/// Dirty cached text ownership, noalloc and recursion follow Native's original flush contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ml_flush(b: *mut c_void, noalloc: bool, host: *const Host) {
    unsafe {
        let h = &*host;
        let l = lines(b, h);
        if (*l).number == 0 || (*l).file.is_null() {
            return;
        }
        if (*l).flags & 2 != 0 {
            if *h.flushing {
                return;
            }
            *h.flushing = true;
            *field::<i32>(b, h.flush_count) += 1;
            let n = (*l).number;
            let text = (*l).text;
            let block = reovim_ml_find(b, n, 0x13, h);
            if block.is_null() {
                (h.error)(6, b, i64::from(n));
            } else {
                let d = (*block).data.cast::<DataBlock>();
                let index = (n - (*l).low) as usize;
                let start = (*indices(d).add(index) & MASK) as i32;
                let old = d.cast::<u8>().add(start as usize);
                let old_len = if index == 0 {
                    (*d).end as i32 - start
                } else {
                    (*indices(d).add(index - 1) & MASK) as i32 - start
                };
                let length = (*l).text_length;
                let extra = length - old_len;
                if (*d).free as i32 >= extra {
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
                    let value = indices(d).add(index);
                    *value = (*value).wrapping_sub(extra as u32);
                    (*d).free = (*d).free.wrapping_sub(extra as u32);
                    (*d).start = (*d).start.wrapping_sub(extra as u32);
                    ptr::copy(text, old.offset(-(extra as isize)), length as usize);
                    (*l).flags |= 4 | 8;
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
                reovim_xfree(text.cast(), h.allocation);
            }
            *h.flushing = false;
        } else if (*l).flags & 16 != 0 {
            assert!(!noalloc);
            reovim_xfree((*l).text.cast(), h.allocation);
        }
        (*l).flags &= !(2 | 16);
        (*l).number = 0;
        (*l).byte_offset = 0;
    }
}
/// # Safety
/// The page count fits the Native unsigned block size; the allocated block remains locked.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ml_new_data(
    m: *mut MemFile,
    negative: bool,
    pages: i64,
    host: *const Host,
) -> *mut Block {
    unsafe {
        assert!(pages >= 0);
        let block = memfile::reovim_mf_new(m, negative, pages as u32, (*host).memfile);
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ml_new_pointer(m: *mut MemFile, host: *const Host) -> *mut Block {
    unsafe {
        let block = memfile::reovim_mf_new(m, false, 1, (*host).memfile);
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
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ml_replace(
    b: *mut c_void,
    n: i32,
    mut text: *mut u8,
    length: usize,
    copy: bool,
    noalloc: bool,
    host: *const Host,
) -> i32 {
    unsafe {
        let h = &*host;
        let l = lines(b, h);
        if text.is_null() {
            return 0;
        }
        if (*l).file.is_null() && (h.open_buffer)() == 0 {
            return 0;
        }
        if copy {
            assert!(!noalloc);
            text = reovim_xmemdupz(text.cast(), length, h.allocation).cast();
        }
        if (*l).number != n {
            reovim_ml_flush(b, false, h);
        }
        if *field::<usize>(b, h.callbacks_size) != 0 {
            let old = reovim_ml_get_impl(b, n, false, h);
            reovim_ml_deleted_len(b, old, -1, h);
        }
        if (*l).flags & (2 | 16) != 0 {
            reovim_xfree((*l).text.cast(), h.allocation);
        }
        (*l).text = text;
        (*l).text_length = (length as i32).wrapping_add(1);
        (*l).number = n;
        (*l).flags = ((*l).flags | 2) & !1;
        if noalloc {
            reovim_ml_flush(b, true, h);
        }
        1
    }
}
/// # Safety
/// Current buffer marking cannot switch buffers, as in Native global command traversal.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ml_mark(n: i32, host: *const Host) {
    unsafe {
        let h = &*host;
        let b = *h.current;
        let l = lines(b, h);
        if n < 1 || n > (*l).count || (*l).file.is_null() {
            return;
        }
        if *h.lowest == 0 || *h.lowest > n {
            *h.lowest = n;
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
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ml_first_marked(host: *const Host) -> i32 {
    unsafe {
        let h = &*host;
        let b = *h.current;
        let l = lines(b, h);
        if (*l).file.is_null() {
            return 0;
        }
        let mut n = *h.lowest;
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
                    *h.lowest = n + 1;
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
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ml_clear_marked(host: *const Host) {
    unsafe {
        let h = &*host;
        let b = *h.current;
        let l = lines(b, h);
        if (*l).file.is_null() {
            return;
        }
        let mut n = *h.lowest;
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
        *h.lowest = 0;
    }
}
crate::foundations::layout!(
    reovim_memline_layout,
    Lines {
        count,
        file,
        stack,
        top,
        capacity,
        flags,
        text_length,
        number,
        text,
        byte_offset,
        fileformat,
        locked,
        low,
        high,
        added,
        chunks,
        chunk_capacity,
        chunk_count
    }
);
crate::foundations::layout!(
    reovim_memline_stack_layout,
    Stack {
        number,
        low,
        high,
        index
    }
);
crate::foundations::layout!(
    reovim_memline_entry_layout,
    Entry {
        number,
        count,
        old_line,
        pages
    }
);
crate::foundations::layout!(
    reovim_memline_data_layout,
    DataBlock {
        id,
        free,
        start,
        end,
        count,
        indices
    }
);
crate::foundations::layout!(
    reovim_memline_pointer_layout,
    PointerBlock {
        id,
        count,
        maximum,
        entries
    }
);
crate::foundations::layout!(
    reovim_memline_host_layout,
    Host {
        memfile,
        allocation,
        current,
        lines_offset,
        previous_lines,
        flush_count,
        deleted_bytes,
        deleted_bytes2,
        deleted_points,
        deleted_units,
        need_points,
        callbacks_size,
        inhibit,
        recursive,
        questions,
        flushing,
        lowest,
        last_buffer,
        last_line,
        last_chunk_line,
        last_chunk,
        fixeol,
        binary,
        eol,
        file_format,
        allocate_lines,
        error,
        open_buffer
    }
);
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ml_long_to_bytes(n: i64, s: *mut u8) {
    unsafe {
        ptr::copy_nonoverlapping((n as u32).to_le_bytes().as_ptr(), s, 4);
    }
}
/// # Safety
/// Input has four readable bytes and may be unaligned.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ml_bytes_to_long(s: *const u8) -> i64 {
    unsafe { i64::from(u32::from_le_bytes(ptr::read_unaligned(s.cast::<[u8; 4]>()))) }
}
/// # Safety
/// ZeroBlock is the exact Native swap-header layout with initialized discriminator bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ml_check_id(z: *const ZeroBlock) -> bool {
    unsafe { (*z).id == *b"b0" }
}
/// # Safety
/// Only initialized bounded byte arrays of the disk header are inspected.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ml_check_strings(z: *const ZeroBlock) -> bool {
    unsafe {
        (*z).version.contains(&0)
            && (*z).user.contains(&0)
            && (*z).hostname.contains(&0)
            && (&(*z).filename)[..890].contains(&0)
    }
}
/// # Safety
/// Initialized magic fields use the Native ABI; signed short conversion preserves the format.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ml_magic_wrong(z: *const ZeroBlock) -> i32 {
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
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ml_get(n: i32, host: *const Host) -> *mut u8 {
    unsafe { reovim_ml_get_impl(*(*host).current, n, false, host) }
}
/// # Safety
/// Buffer and requested line obey ml_get_buf's Native contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ml_get_buf(
    b: *mut c_void,
    n: i32,
    host: *const Host,
) -> *mut u8 {
    unsafe { reovim_ml_get_impl(b, n, false, host) }
}
/// # Safety
/// The mutable line's lifetime ends at the same flush boundary as Native.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ml_get_mut(
    b: *mut c_void,
    n: i32,
    host: *const Host,
) -> *mut u8 {
    unsafe { reovim_ml_get_impl(b, n, true, host) }
}
/// # Safety
/// Current buffer is live and line number follows ml_get_len's Native contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ml_length(n: i32, host: *const Host) -> i32 {
    unsafe { reovim_ml_get_length(*(*host).current, n, host) }
}
/// # Safety
/// Current buffer is live and cached-line flags are initialized.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ml_allocated(host: *const Host) -> i32 {
    unsafe { (*lines(*(*host).current, &*host)).flags & 2 }
}
/// # Safety
/// Current buffer and deleted text obey the Native length-count contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ml_current_deleted(text: *mut u8, len: isize, host: *const Host) {
    unsafe { reovim_ml_deleted_len(*(*host).current, text, len, host) }
}
/// # Safety
/// Replacement text may be NULL; otherwise it is terminated and follows Native ownership rules.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ml_replace_buf(
    b: *mut c_void,
    n: i32,
    text: *mut u8,
    copy: bool,
    noalloc: bool,
    host: *const Host,
) -> i32 {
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
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ml_replace_current(
    n: i32,
    text: *mut u8,
    copy: bool,
    host: *const Host,
) -> i32 {
    unsafe { reovim_ml_replace_buf(*(*host).current, n, text, copy, false, host) }
}
/// # Safety
/// Current buffer and text length/ownership obey ml_replace_len's Native contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ml_replace_current_len(
    n: i32,
    text: *mut u8,
    len: usize,
    copy: bool,
    host: *const Host,
) -> i32 {
    unsafe { reovim_ml_replace(*(*host).current, n, text, len, copy, false, host) }
}
crate::foundations::layout!(
    reovim_memline_zero_layout,
    ZeroBlock {
        id,
        version,
        page_size,
        mtime,
        inode,
        pid,
        user,
        hostname,
        filename,
        magic_long,
        magic_int,
        magic_short,
        magic_char
    }
);
/// # Safety
/// Buffer tree/cache ownership and append flags obey Native; input text survives block allocation/flush.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ml_append_impl(
    b: *mut c_void,
    n: i32,
    text: *mut u8,
    mut len: i32,
    flags: i32,
    host: *const Host,
) -> i32 {
    unsafe {
        let h = &*host;
        let l = lines(b, h);
        if n > (*l).count || (*l).file.is_null() {
            return 0;
        }
        if *h.lowest != 0 && *h.lowest > n {
            *h.lowest = n + 1;
        }
        if len == 0 {
            len = (string_len(text) as i32).wrapping_add(1);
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
        if *field::<i32>(b, h.previous_lines) == 0 {
            *field::<i32>(b, h.previous_lines) = (*l).count;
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
            memfile::reovim_mf_put(m, new, true, false, h.memfile);
            let lineadd = (*l).added;
            (*l).added = 0;
            reovim_ml_find(b, 0, 2, h);
            let mut stack_index = (*l).top - 1;
            while stack_index >= 0 {
                let ip = (*l).stack.add(stack_index as usize);
                let branch = (*ip).index;
                block = memfile::reovim_mf_get(m, (*ip).number, 1, h.memfile);
                if block.is_null() {
                    return 0;
                }
                let mut p = (*block).data.cast::<PointerBlock>();
                if (*p).id != POINTER {
                    (h.error)(7, b, 0);
                    memfile::reovim_mf_put(m, block, false, false, h.memfile);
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
                    memfile::reovim_mf_put(m, block, true, false, h.memfile);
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
                    memfile::reovim_mf_put(m, block, true, false, h.memfile);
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
                memfile::reovim_mf_put(m, block, true, false, h.memfile);
                memfile::reovim_mf_put(m, new_pointer, true, false, h.memfile);
                stack_index -= 1;
            }
            if stack_index < 0 {
                (h.error)(8, b, 0);
                (*l).top = 0;
            }
        }
        reovim_ml_update_chunk(b, n + 1, len, 1, h);
        1
    }
}
/// # Safety
/// Delete follows Native block-tree collapse, cached-count and single-line replacement contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ml_delete_impl(
    b: *mut c_void,
    n: i32,
    flags: i32,
    host: *const Host,
) -> i32 {
    unsafe {
        let h = &*host;
        let l = lines(b, h);
        if *h.lowest != 0 && *h.lowest > n {
            *h.lowest -= 1;
        }
        if (*l).count == 1 {
            if flags & 1 != 0 {
                (h.error)(9, b, 0);
            }
            let ret = reovim_ml_replace_buf(b, 1, c"".as_ptr().cast_mut().cast(), true, false, h);
            (*l).flags |= 1;
            return ret;
        }
        let m = (*l).file;
        if m.is_null() {
            return 0;
        }
        let mut block = reovim_ml_find(b, n, 0x11, h);
        if block.is_null() {
            return 0;
        }
        let d = (*block).data.cast::<DataBlock>();
        let mut count = (*l).high - (*l).low + 2;
        let mut index = n - (*l).low;
        if *field::<i32>(b, h.previous_lines) == 0 {
            *field::<i32>(b, h.previous_lines) = (*l).count;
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
            memfile::reovim_mf_free(m, block, h.memfile);
            (*l).locked = ptr::null_mut();
            let mut stack_index = (*l).top - 1;
            while stack_index >= 0 {
                (*l).top = 0;
                let ip = (*l).stack.add(stack_index as usize);
                index = (*ip).index;
                block = memfile::reovim_mf_get(m, (*ip).number, 1, h.memfile);
                if block.is_null() {
                    return 0;
                }
                let p = (*block).data.cast::<PointerBlock>();
                if (*p).id != POINTER {
                    (h.error)(10, b, 0);
                    memfile::reovim_mf_put(m, block, false, false, h.memfile);
                    return 0;
                }
                (*p).count -= 1;
                count = i32::from((*p).count);
                if count == 0 {
                    memfile::reovim_mf_free(m, block, h.memfile);
                } else {
                    if count != index {
                        ptr::copy(
                            entries(p).add((index + 1) as usize),
                            entries(p).add(index as usize),
                            (count - index) as usize,
                        );
                    }
                    memfile::reovim_mf_put(m, block, true, false, h.memfile);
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
        1
    }
}
/// # Safety
/// Chunk arrays and four Native cache slots belong to the buffer subsystem; traversal preserves cache invalidation.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ml_update_chunk(
    b: *mut c_void,
    line: i32,
    len: i32,
    kind: i32,
    host: *const Host,
) {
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
    unsafe {
        let l = lines(b, h);
        if kind != 1
            || len == 0
            || (*l).chunk_count == -1
            || (*l).chunks.is_null()
            || b != *h.last_buffer
            || line != *h.last_line + 1
            || (*l).chunk_count + 1 >= (*l).chunk_capacity
        {
            return false;
        }
        let mut current_line = *h.last_chunk_line;
        let mut current_index = *h.last_chunk;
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
        *h.last_line = line;
        *h.last_chunk_line = current_line;
        *h.last_chunk = current_index;
        true
    }
}
#[inline(never)]
unsafe fn update_chunk(b: *mut c_void, line: i32, mut len: i32, kind: i32, host: *const Host) {
    unsafe {
        let h = &*host;
        let l = lines(b, h);
        let mut current_line = *h.last_chunk_line;
        let mut current_index = *h.last_chunk;
        if (*l).chunk_count == -1 || len == 0 {
            return;
        }
        if (*l).chunks.is_null() {
            (*l).chunks =
                crate::allocation::reovim_xmalloc(mem::size_of::<Chunk>() * 100, h.allocation)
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
        if b != *h.last_buffer || line != *h.last_line + 1 || kind != 1 {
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
                    h.allocation,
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
                *h.last_buffer = ptr::null_mut();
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
            *h.last_buffer = ptr::null_mut();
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
        *h.last_buffer = b;
        *h.last_line = line;
        *h.last_chunk_line = current_line;
        *h.last_chunk = current_index;
    }
}
/// # Safety
/// off is writable when searching by byte offset; fileformat and option fields use Native layouts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ml_find_offset(
    b: *mut c_void,
    n: i32,
    off: *mut i32,
    no_ff: bool,
    host: *const Host,
) -> i32 {
    unsafe {
        let h = &*host;
        let l = lines(b, h);
        let dos = i32::from(!no_ff && (h.file_format)(b) == 1);
        let mut extra = 0;
        let cache = n != 0 && dos == 0 && (*l).number == n;
        if n == 0 || (*l).number < n || !no_ff {
            reovim_ml_flush(*h.current, false, h);
        } else if cache && (*l).byte_offset > 0 {
            return (*l).byte_offset as i32;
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
            if (*field::<i32>(b, h.fixeol) == 0 || *field::<i32>(b, h.binary) != 0)
                && *field::<i32>(b, h.eol) == 0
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
unsafe extern "C" {
    static reovim_mbyte_host: crate::value::mbyte::MbyteHost;
}
/// # Safety
/// Position references a live current-buffer line and valid byte column.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ml_position(
    p: *const crate::value::mbyte::Position,
    h: *const Host,
) -> *mut u8 {
    unsafe { reovim_ml_get_impl(*(*h).current, (*p).line, false, h).add((*p).col as usize) }
}
/// # Safety
/// Position references a live current buffer; the column obeys Native length arithmetic.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ml_position_length(
    p: *const crate::value::mbyte::Position,
    h: *const Host,
) -> i32 {
    unsafe { reovim_ml_get_length(*(*h).current, (*p).line, h) - (*p).col }
}
/// # Safety
/// Position references a live line or the Native MAXCOL sentinel.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ml_position_char(
    p: *const crate::value::mbyte::Position,
    h: *const Host,
) -> i32 {
    unsafe {
        if (*p).col == i32::MAX || (*p).col > reovim_ml_get_length(*(*h).current, (*p).line, h) {
            0
        } else {
            crate::utf8::reovim_utf_ptr2char(reovim_ml_position(p, h))
        }
    }
}
/// # Safety
/// Buffer, input text and host callbacks obey the append controller's ownership contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ml_append_flush(
    b: *mut c_void,
    n: i32,
    text: *mut u8,
    len: i32,
    flags: i32,
    host: *const Host,
) -> i32 {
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
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ml_append_current(
    n: i32,
    text: *mut u8,
    len: i32,
    flags: i32,
    host: *const Host,
) -> i32 {
    unsafe {
        let h = &*host;
        if (*lines(*h.current, h)).file.is_null() && (h.open_buffer)() == 0 {
            return 0;
        }
        reovim_ml_append_flush(*h.current, n, text, len, flags, h)
    }
}
/// # Safety
/// Buffer and text obey the append controller's ownership contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ml_append_buffer(
    b: *mut c_void,
    n: i32,
    text: *mut u8,
    len: i32,
    newfile: bool,
    host: *const Host,
) -> i32 {
    unsafe {
        if (*lines(b, &*host)).file.is_null() {
            return 0;
        }
        reovim_ml_append_flush(b, n, text, len, i32::from(newfile), host)
    }
}
/// # Safety
/// Current buffer and line number obey Native delete flags and cache ownership.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ml_delete_current(
    n: i32,
    flags: i32,
    host: *const Host,
) -> i32 {
    unsafe {
        let h = &*host;
        reovim_ml_flush(*h.current, false, h);
        if n < 1 || n > (*lines(*h.current, h)).count {
            return 0;
        }
        reovim_ml_delete_impl(*h.current, n, flags, h)
    }
}
/// # Safety
/// Buffer and flags obey Native delete ownership; flush may update buffer cache fields.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ml_delete_buffer(
    b: *mut c_void,
    n: i32,
    message: bool,
    host: *const Host,
) -> i32 {
    unsafe {
        reovim_ml_flush(b, false, host);
        reovim_ml_delete_impl(b, n, i32::from(message), host)
    }
}
/// # Safety
/// Writable position and current buffer obey Native byte-column and cluster contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ml_increment(
    p: *mut crate::value::mbyte::Position,
    host: *const Host,
) -> i32 {
    unsafe {
        if (*p).col != i32::MAX {
            let text = reovim_ml_position(p, host);
            if *text != 0 {
                let len = crate::grapheme::reovim_utfc_ptr2len(text, reovim_mbyte_host.compose);
                (*p).col += len;
                return if *text.add(len as usize) != 0 { 0 } else { 2 };
            }
        }
        if (*p).line != (*lines(*(*host).current, &*host)).count {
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
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ml_increment_skip(
    p: *mut crate::value::mbyte::Position,
    h: *const Host,
) -> i32 {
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
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ml_decrement(
    p: *mut crate::value::mbyte::Position,
    h: *const Host,
) -> i32 {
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
        let text = reovim_ml_get_impl(*(*h).current, (*p).line, false, h);
        if (*p).col == i32::MAX || result == 1 {
            (*p).col = reovim_ml_get_length(*(*h).current, (*p).line, h);
        }
        (*p).col -= crate::value::mbyte::reovim_utf_head_off(
            text,
            text.add((*p).col as usize),
            &raw const reovim_mbyte_host,
        );
        result
    }
}
/// # Safety
/// Writable position and current buffer obey decrement's ownership contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ml_decrement_skip(
    p: *mut crate::value::mbyte::Position,
    h: *const Host,
) -> i32 {
    unsafe {
        let r = reovim_ml_decrement(p, h);
        if r == 1 && (*p).col != 0 {
            reovim_ml_decrement(p, h)
        } else {
            r
        }
    }
}

pub mod lifecycle;

pub mod discovery;

pub mod report;

pub mod selection;

pub mod recovery;

pub mod native;

pub(crate) unsafe fn ml_append_buf(
    b: *mut c_void,
    n: i32,
    text: *mut u8,
    len: i32,
    newfile: bool,
) -> i32 {
    unsafe { reovim_ml_append_buffer(b, n, text, len, newfile, crate::host_tables::memline()) }
}

pub(crate) unsafe fn ml_delete_buf(b: *mut c_void, n: i32, message: bool) -> i32 {
    unsafe { reovim_ml_delete_buffer(b, n, message, crate::host_tables::memline()) }
}

pub(crate) unsafe fn ml_replace_buf(
    b: *mut c_void,
    n: i32,
    text: *mut u8,
    copy: bool,
    noalloc: bool,
) -> i32 {
    unsafe { reovim_ml_replace_buf(b, n, text, copy, noalloc, crate::host_tables::memline()) }
}

#[cfg(test)]
mod tests {
    use crate::{
        grapheme::reovim_utfc_ptr2len,
        value::mbyte::{MbyteHost, reovim_utf_head_off},
    };
    use core::{ffi::c_void, ptr};

    unsafe extern "C" fn compose_combining(
        _first: *const u8,
        second: *const u8,
        _state: *mut i32,
    ) -> bool {
        // Treat U+0301 COMBINING ACUTE ACCENT (0xCC 0x81) as composing.
        unsafe { *second == 0xcc && *second.add(1) == 0x81 }
    }

    unsafe extern "C" fn boundclass_stub(c: i32) -> i32 {
        // Mark U+0301 as Extend (boundclass 6), others as Other (0).
        if c == 0x0301 { 6 } else { 0 }
    }

    unsafe extern "C" fn i32_id(c: i32) -> i32 {
        c
    }
    unsafe extern "C" fn u32_zero(_: *const u8, _: usize) -> u32 {
        0
    }
    unsafe extern "C" fn null_const() -> *const u8 {
        ptr::null()
    }
    unsafe extern "C" fn null_const_arg(_: *const u8) -> *const u8 {
        ptr::null()
    }
    unsafe extern "C" fn null_line(_: *mut c_void, _: i32) -> *mut u8 {
        ptr::null_mut()
    }
    unsafe extern "C" fn noop_ptr(_: *const u8) {}
    unsafe extern "C" fn false_i32(_: i32) -> bool {
        false
    }
    unsafe extern "C" fn i32_ptr(_: *const u8) -> i32 {
        0
    }
    unsafe extern "C" fn null_iconv_open(_: *const u8, _: *const u8) -> *mut c_void {
        ptr::null_mut()
    }
    unsafe extern "C" fn i32_void(_: *mut c_void) -> i32 {
        0
    }
    unsafe extern "C" fn zero_iconv(
        _: *mut c_void,
        _: *mut *const u8,
        _: *mut usize,
        _: *mut *mut u8,
        _: *mut usize,
    ) -> usize {
        0
    }
    unsafe extern "C" fn i32_zero() -> i32 {
        0
    }
    unsafe extern "C" fn noop() {}
    unsafe extern "C" fn noop_width_err(_: i32, _: i64) {}

    fn mock_mbyte_host(arabic: &i32, bidi: &i32) -> MbyteHost {
        MbyteHost {
            viewport: ptr::null(),
            values: ptr::null(),
            encodings: ptr::null(),
            encodings_len: 0,
            aliases: ptr::null(),
            default_encoding: ptr::null(),
            cmp_flags: ptr::null(),
            ascii_upper: i32_id,
            ascii_lower: i32_id,
            wide_upper: i32_id,
            wide_lower: i32_id,
            unicode_upper: i32_id,
            unicode_lower: i32_id,
            store: u32_zero,
            compose: compose_combining,
            boundclass: boundclass_stub,
            arabic,
            bidi,
            locale_codeset: null_const,
            locale_setting: null_const,
            getenv: null_const_arg,
            current_win: ptr::null(),
            window_cursor: 0,
            window_buffer: 0,
            get_line: null_line,
            show: noop_ptr,
            io: ptr::null_mut(),
            io_size: 0,
            print: false_i32,
            cells: i32_ptr,
            iconv_status: ptr::null_mut(),
            iconv_open: null_iconv_open,
            iconv_close: i32_void,
            iconv: zero_iconv,
            get_errno: i32_zero,
            errnos: ptr::null(),
            utf8_lengths_zero: ptr::null(),
            iscomposing: false_i32,
            char_cells: i32_id,
            current_buf: ptr::null(),
            buffer_encoding: 0,
            buffer_lines: 0,
            internal_encoding: ptr::null(),
            beep: noop,
            locale_alnum: false_i32,
            widths: ptr::null_mut(),
            widths_len: ptr::null_mut(),
            width_error: noop_width_err,
            check_options: null_const,
            redraw: noop,
        }
    }

    #[test]
    fn memline_has_no_utf_extern_trampolines() {
        let src = include_str!("memline.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap();
        assert!(
            !src.contains("fn utf_head_off("),
            "storage/memline.rs must call crate::value::mbyte::reovim_utf_head_off directly"
        );
        assert!(
            !src.contains("fn utfc_ptr2len("),
            "storage/memline.rs must call crate::grapheme::reovim_utfc_ptr2len directly"
        );
    }

    #[test]
    fn direct_utf_head_off_and_utfc_ptr2len_handle_ascii_multibyte_and_invalid() {
        let (arabic, bidi) = (0i32, 0i32);
        let host = mock_mbyte_host(&arabic, &bidi);
        unsafe {
            // ASCII + NUL
            let ascii = b"ab\0";
            assert_eq!(reovim_utfc_ptr2len(ascii.as_ptr(), host.compose), 1);
            assert_eq!(reovim_utfc_ptr2len(ascii.as_ptr().add(2), host.compose), 0);
            assert_eq!(
                reovim_utf_head_off(ascii.as_ptr(), ascii.as_ptr(), &host),
                0
            );
            assert_eq!(
                reovim_utf_head_off(ascii.as_ptr(), ascii.as_ptr().add(1), &host),
                0
            );

            // 2-byte ('é' = C3 A9), 3-byte ('日' = E6 97 A5), 4-byte ('😀' = F0 9F 98 80)
            let multi = "é日😀\0".as_bytes();
            assert_eq!(reovim_utfc_ptr2len(multi.as_ptr(), host.compose), 2);
            assert_eq!(reovim_utfc_ptr2len(multi.as_ptr().add(2), host.compose), 3);
            assert_eq!(reovim_utfc_ptr2len(multi.as_ptr().add(5), host.compose), 4);
            assert_eq!(
                reovim_utf_head_off(multi.as_ptr(), multi.as_ptr(), &host),
                0
            );
            assert_eq!(
                reovim_utf_head_off(multi.as_ptr(), multi.as_ptr().add(1), &host),
                1
            );
            assert_eq!(
                reovim_utf_head_off(multi.as_ptr(), multi.as_ptr().add(4), &host),
                2
            );
            assert_eq!(
                reovim_utf_head_off(multi.as_ptr(), multi.as_ptr().add(8), &host),
                3
            );

            // Composing cluster: 'e' + U+0301 (0x65 0xCC 0x81)
            let cluster = b"e\xcc\x81x\0";
            assert_eq!(reovim_utfc_ptr2len(cluster.as_ptr(), host.compose), 3);
            assert_eq!(
                reovim_utf_head_off(cluster.as_ptr(), cluster.as_ptr().add(1), &host),
                1
            );
            assert_eq!(
                reovim_utf_head_off(cluster.as_ptr(), cluster.as_ptr().add(2), &host),
                2
            );

            // Invalid lead bytes and lone continuation bytes
            let invalid = b"\xff\x80\xe2x\0";
            assert_eq!(reovim_utfc_ptr2len(invalid.as_ptr(), host.compose), 1);
            assert_eq!(
                reovim_utfc_ptr2len(invalid.as_ptr().add(1), host.compose),
                1
            );
            assert_eq!(
                reovim_utfc_ptr2len(invalid.as_ptr().add(2), host.compose),
                1
            );
            assert_eq!(
                reovim_utf_head_off(invalid.as_ptr(), invalid.as_ptr(), &host),
                0
            );
            assert_eq!(
                reovim_utf_head_off(invalid.as_ptr(), invalid.as_ptr().add(1), &host),
                0
            );
            assert_eq!(
                reovim_utf_head_off(invalid.as_ptr(), invalid.as_ptr().add(2), &host),
                0
            );
        }
    }
}
