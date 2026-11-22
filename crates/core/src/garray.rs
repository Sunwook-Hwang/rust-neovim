//! C-owned growing arrays. Allocation and path comparison remain host services.
use core::ffi::c_void;
use core::ptr;
use std::ffi::CStr;

#[repr(C)]
pub struct GArray {
    pub len: i32,
    pub maxlen: i32,
    pub itemsize: i32,
    pub growsize: i32,
    pub data: *mut u8,
}
#[repr(C)]
pub struct ArrayHost {
    pub alloc: unsafe extern "C" fn(usize) -> *mut c_void,
    pub realloc: unsafe extern "C" fn(*mut c_void, usize) -> *mut c_void,
    pub free: unsafe extern "C" fn(*mut c_void),
    pub sort: unsafe extern "C" fn(*mut *mut u8, i32),
    pub compare: unsafe extern "C" fn(*const u8, *const u8) -> i32,
    pub warn: unsafe extern "C" fn(i32, usize, usize),
}
#[inline(always)]
pub(crate) unsafe fn string_len(s: *const u8) -> usize {
    // SAFETY: host strings are terminated; arbitrary non-UTF8 bytes are accepted.
    unsafe { CStr::from_ptr(s.cast()).count_bytes() }
}
#[inline]
pub(crate) unsafe fn grow(host: *const ArrayHost, gap: *mut GArray, mut n: i32) {
    // SAFETY: gap is live, exclusively mutable and its buffer follows C's growth contract.
    unsafe {
        if (*gap).maxlen - (*gap).len >= n {
            return;
        }
        if (*gap).growsize < 1 {
            ((*host).warn)(1, (*gap).growsize as usize, 0);
        }
        n = n.max((*gap).growsize).max((*gap).len / 2);
        let new_maxlen = (*gap).len + n;
        let new_size = (*gap).itemsize as usize * new_maxlen as usize;
        let old_size = (*gap).itemsize as usize * (*gap).maxlen as usize;
        let p = ((*host).realloc)((*gap).data.cast(), new_size).cast::<u8>();
        ptr::write_bytes(p.add(old_size), 0, new_size - old_size);
        (*gap).maxlen = new_maxlen;
        (*gap).data = p;
    }
}
#[inline]
pub(crate) unsafe fn clear(host: *const ArrayHost, gap: *mut GArray) {
    // SAFETY: free accepts NULL; itemsize/growsize are intentionally retained.
    unsafe {
        ((*host).free)((*gap).data.cast());
        (*gap).data = ptr::null_mut();
        (*gap).maxlen = 0;
        (*gap).len = 0;
    }
}
/// # Safety
/// host and gap are live; gap owns its allocation.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ga_clear(host: *const ArrayHost, gap: *mut GArray) {
    // SAFETY: caller provides exclusive access and valid allocator callbacks.
    unsafe { clear(host, gap) }
}
/// # Safety
/// gap contains len independently owned string pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ga_clear_strings(host: *const ArrayHost, gap: *mut GArray) {
    // SAFETY: only the active pointer slots are visited; frees preserve C ownership.
    unsafe {
        if !(*gap).data.is_null() {
            let strings = (*gap).data.cast::<*mut c_void>();
            for i in 0..(*gap).len as usize {
                ((*host).free)(*strings.add(i));
            }
        }
        clear(host, gap);
    }
}
#[inline]
unsafe fn set_growsize(host: *const ArrayHost, gap: *mut GArray, growsize: i32) {
    // SAFETY: exclusive gap; warning is the original host logging facility.
    unsafe {
        if growsize < 1 {
            ((*host).warn)(0, growsize as usize, 0);
        }
        (*gap).growsize = growsize.max(1);
    }
}
/// # Safety
/// host/gap are live; gap is not an allocated array requiring destruction.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ga_init(
    host: *const ArrayHost,
    gap: *mut GArray,
    itemsize: i32,
    growsize: i32,
) {
    // SAFETY: initialization writes the fields without inspecting uninitialized state.
    unsafe {
        (*gap).data = ptr::null_mut();
        (*gap).maxlen = 0;
        (*gap).len = 0;
        (*gap).itemsize = itemsize;
        set_growsize(host, gap, growsize);
    }
}
/// # Safety
/// host and gap are valid and exclusively accessible.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ga_set_growsize(
    host: *const ArrayHost,
    gap: *mut GArray,
    growsize: i32,
) {
    // SAFETY: preserves C's minimum and warning semantics.
    unsafe { set_growsize(host, gap, growsize) }
}
/// # Safety
/// valid array metadata, positive item size and representable C allocation sizes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ga_grow(host: *const ArrayHost, gap: *mut GArray, n: i32) {
    // SAFETY: caller supplies the existing host array invariant.
    unsafe { grow(host, gap, n) }
}
/// # Safety
/// gap contains independently owned terminated file names; host comparison is transitive.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ga_remove_duplicate_strings(
    host: *const ArrayHost,
    gap: *mut GArray,
) {
    // SAFETY: sorting and compaction only touch active pointer slots.
    unsafe {
        let names = (*gap).data.cast::<*mut u8>();
        let len = (*gap).len;
        ((*host).sort)(names, len);
        if len <= 1 {
            return;
        }
        let mut write = 1usize;
        for read in 1..len as usize {
            let name = *names.add(read);
            if ((*host).compare)(*names.add(write - 1), name) == 0 {
                ((*host).free)(name.cast());
            } else {
                *names.add(write) = name;
                write += 1;
            }
        }
        (*gap).len = write as i32;
    }
}
/// # Safety
/// gap contains live terminated strings; sep is terminated, host allocation never returns NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ga_concat_strings(
    host: *const ArrayHost,
    gap: *const GArray,
    sep: *const u8,
) -> *mut u8 {
    // SAFETY: length calculation reserves all copies and one terminator.
    unsafe {
        let nelem = (*gap).len as usize;
        let strings = (*gap).data.cast::<*const u8>();
        if nelem == 1 {
            let text = *strings;
            let size = string_len(text) + 1;
            let copy = ((*host).alloc)(size).cast::<u8>();
            ptr::copy_nonoverlapping(text, copy, size);
            return copy;
        }
        let sep_len = if nelem == 0 { 0 } else { string_len(sep) };
        let mut len = nelem.saturating_sub(1) * sep_len;
        for i in 0..nelem {
            len += string_len(*strings.add(i));
        }
        let result = ((*host).alloc)(len + 1).cast::<u8>();
        let mut out = result;
        for i in 0..nelem {
            if i > 0 {
                ptr::copy_nonoverlapping(sep, out, sep_len);
                out = out.add(sep_len);
            }
            let s = *strings.add(i);
            let n = string_len(s);
            ptr::copy_nonoverlapping(s, out, n);
            out = out.add(n);
        }
        *out = 0;
        result
    }
}
#[inline]
pub(crate) unsafe fn concat(host: *const ArrayHost, gap: *mut GArray, s: *const u8, len: usize) {
    // SAFETY: s is readable for len bytes, disjoint from the array's allocation.
    unsafe {
        if len == 0 {
            return;
        }
        grow(host, gap, len as i32);
        ptr::copy_nonoverlapping(s, (*gap).data.add((*gap).len as usize), len);
        (*gap).len += len as i32;
    }
}
/// # Safety
/// host/gap are live; s is NULL or a terminated, disjoint string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ga_concat(host: *const ArrayHost, gap: *mut GArray, s: *const u8) {
    // SAFETY: NULL is the original no-op; non-NULL input is terminated.
    unsafe {
        if !s.is_null() {
            concat(host, gap, s, string_len(s));
        }
    }
}
/// # Safety
/// s is readable for len bytes and disjoint; all lengths fit C's int metadata.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ga_concat_len(
    host: *const ArrayHost,
    gap: *mut GArray,
    s: *const u8,
    len: usize,
) {
    // SAFETY: explicit length preserves embedded NUL bytes.
    unsafe { concat(host, gap, s, len) }
}
/// # Safety
/// host/gap are valid; gap has byte elements and representable growth sizes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ga_append(host: *const ArrayHost, gap: *mut GArray, c: u8) {
    // SAFETY: growth reserves exactly the next byte before writing.
    unsafe {
        grow(host, gap, 1);
        *(*gap).data.add((*gap).len as usize) = c;
        (*gap).len += 1;
    }
}
/// # Safety
/// host/gap are valid; item_size matches allocated slot capacity and lengths fit C.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ga_append_via_ptr(
    host: *const ArrayHost,
    gap: *mut GArray,
    item_size: usize,
) -> *mut u8 {
    // SAFETY: preserves C's warning and offset semantics even on mismatched item sizes.
    unsafe {
        if item_size as i32 != (*gap).itemsize {
            ((*host).warn)(2, item_size, (*gap).itemsize as usize);
        }
        grow(host, gap, 1);
        let result = (*gap).data.add(item_size * (*gap).len as usize);
        (*gap).len += 1;
        result
    }
}
