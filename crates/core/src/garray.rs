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

#[cfg(not(test))]
unsafe extern "C" {
    static reovim_array_host: ArrayHost;
}

#[cfg(test)]
mod test_host {
    use super::ArrayHost;
    use core::ffi::c_void;
    use core::sync::atomic::{AtomicUsize, Ordering};
    use std::alloc::{Layout, alloc, dealloc, realloc};
    use std::collections::HashMap;
    use std::ffi::CStr;
    use std::sync::{LazyLock, Mutex};

    static ALLOCS: LazyLock<Mutex<HashMap<usize, Layout>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));
    pub(super) static WARNINGS: AtomicUsize = AtomicUsize::new(0);

    const ALIGN: usize = 16;

    unsafe extern "C" fn test_alloc(size: usize) -> *mut c_void {
        let layout = Layout::from_size_align(size.max(1), ALIGN).unwrap();
        let ptr = unsafe { alloc(layout) };
        assert!(!ptr.is_null());
        ALLOCS.lock().unwrap().insert(ptr as usize, layout);
        ptr.cast()
    }

    unsafe extern "C" fn test_realloc(ptr: *mut c_void, size: usize) -> *mut c_void {
        if ptr.is_null() {
            return unsafe { test_alloc(size) };
        }
        let new_size = size.max(1);
        let mut map = ALLOCS.lock().unwrap();
        let old_layout = map
            .remove(&(ptr as usize))
            .expect("unknown allocation in test_realloc");
        let new_ptr = unsafe { realloc(ptr.cast(), old_layout, new_size) };
        assert!(!new_ptr.is_null());
        let new_layout = Layout::from_size_align(new_size, ALIGN).unwrap();
        map.insert(new_ptr as usize, new_layout);
        new_ptr.cast()
    }

    unsafe extern "C" fn test_free(ptr: *mut c_void) {
        if ptr.is_null() {
            return;
        }
        let layout = ALLOCS
            .lock()
            .unwrap()
            .remove(&(ptr as usize))
            .expect("unknown allocation in test_free");
        unsafe { dealloc(ptr.cast(), layout) };
    }

    unsafe extern "C" fn test_sort(strings: *mut *mut u8, count: i32) {
        if count <= 1 || strings.is_null() {
            return;
        }
        let slice = unsafe { core::slice::from_raw_parts_mut(strings, count as usize) };
        slice.sort_by(|&a, &b| unsafe {
            CStr::from_ptr(a.cast())
                .to_bytes()
                .cmp(CStr::from_ptr(b.cast()).to_bytes())
        });
    }

    unsafe extern "C" fn test_compare(a: *const u8, b: *const u8) -> i32 {
        let sa = unsafe { CStr::from_ptr(a.cast()).to_bytes() };
        let sb = unsafe { CStr::from_ptr(b.cast()).to_bytes() };
        match sa.cmp(sb) {
            core::cmp::Ordering::Less => -1,
            core::cmp::Ordering::Equal => 0,
            core::cmp::Ordering::Greater => 1,
        }
    }

    unsafe extern "C" fn test_warn(_kind: i32, _a: usize, _b: usize) {
        WARNINGS.fetch_add(1, Ordering::Relaxed);
    }

    pub(super) static TEST_ARRAY_HOST: ArrayHost = ArrayHost {
        alloc: test_alloc,
        realloc: test_realloc,
        free: test_free,
        sort: test_sort,
        compare: test_compare,
        warn: test_warn,
    };
}

#[inline]
pub(crate) fn array_host() -> *const ArrayHost {
    #[cfg(not(test))]
    {
        &raw const reovim_array_host
    }
    #[cfg(test)]
    {
        &raw const test_host::TEST_ARRAY_HOST
    }
}

#[inline]
pub(crate) unsafe fn ga_init(gap: *mut GArray, itemsize: i32, growsize: i32) {
    unsafe { reovim_ga_init(array_host(), gap, itemsize, growsize) }
}

#[inline]
pub(crate) unsafe fn ga_clear(gap: *mut GArray) {
    unsafe { clear(array_host(), gap) }
}

#[inline]
pub(crate) unsafe fn ga_clear_strings(gap: *mut GArray) {
    unsafe { reovim_ga_clear_strings(array_host(), gap) }
}

#[inline]
pub(crate) unsafe fn ga_set_growsize(gap: *mut GArray, growsize: i32) {
    unsafe { set_growsize(array_host(), gap, growsize) }
}

#[inline]
pub(crate) unsafe fn ga_grow(gap: *mut GArray, n: i32) {
    unsafe { grow(array_host(), gap, n) }
}

#[inline]
pub(crate) unsafe fn ga_remove_duplicate_strings(gap: *mut GArray) {
    unsafe { reovim_ga_remove_duplicate_strings(array_host(), gap) }
}

#[cfg(test)]
#[inline]
pub(crate) unsafe fn ga_concat_strings(gap: *const GArray, sep: *const u8) -> *mut u8 {
    unsafe { reovim_ga_concat_strings(array_host(), gap, sep) }
}

#[inline]
pub(crate) unsafe fn ga_concat(gap: *mut GArray, s: *const u8) {
    unsafe { reovim_ga_concat(array_host(), gap, s) }
}

#[inline]
pub(crate) unsafe fn ga_concat_len(gap: *mut GArray, s: *const u8, len: usize) {
    unsafe { concat(array_host(), gap, s, len) }
}

#[inline]
pub(crate) unsafe fn ga_append(gap: *mut GArray, c: u8) {
    unsafe { reovim_ga_append(array_host(), gap, c) }
}

#[inline]
pub(crate) unsafe fn ga_append_via_ptr(gap: *mut GArray, item_size: usize) -> *mut u8 {
    unsafe { reovim_ga_append_via_ptr(array_host(), gap, item_size) }
}

#[inline]
pub(crate) unsafe fn ga_free(ptr: *mut c_void) {
    unsafe { ((*array_host()).free)(ptr) }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direct_wrappers_handle_empty_grow_concat_append_and_clear() {
        unsafe {
            let mut ga = GArray {
                len: 99,
                maxlen: 99,
                itemsize: 0,
                growsize: 0,
                data: ptr::null_mut(),
            };
            ga_init(&mut ga, 1, 8);
            assert_eq!(ga.len, 0);
            assert_eq!(ga.maxlen, 0);
            assert_eq!(ga.itemsize, 1);
            assert_eq!(ga.growsize, 8);
            assert!(ga.data.is_null());

            // Empty concat is a no-op and does not allocate.
            ga_concat_len(&mut ga, b"".as_ptr(), 0);
            assert!(ga.data.is_null());
            assert_eq!(ga.len, 0);

            // Growing from empty allocates and zero-initializes.
            ga_grow(&mut ga, 4);
            assert!(!ga.data.is_null());
            assert_eq!(ga.maxlen, 8);
            assert_eq!(core::slice::from_raw_parts(ga.data, 8), &[0u8; 8]);

            // Concat, embedded-NUL concat_len, and append.
            ga_concat(&mut ga, c"ab".as_ptr().cast());
            ga_concat_len(&mut ga, b"\0cd".as_ptr(), 3);
            ga_append(&mut ga, b'!');
            assert_eq!(ga.len, 6);
            assert_eq!(core::slice::from_raw_parts(ga.data, 6), b"ab\0cd!");

            // Clear releases buffer while retaining itemsize/growsize.
            ga_clear(&mut ga);
            assert!(ga.data.is_null());
            assert_eq!(ga.len, 0);
            assert_eq!(ga.maxlen, 0);
            assert_eq!(ga.itemsize, 1);
            assert_eq!(ga.growsize, 8);
        }
    }

    #[test]
    fn direct_wrappers_handle_string_dedup_concat_and_clear_strings() {
        unsafe {
            let host = array_host();
            let mut ga = GArray {
                len: 0,
                maxlen: 0,
                itemsize: 0,
                growsize: 0,
                data: ptr::null_mut(),
            };
            ga_init(&mut ga, size_of::<*mut u8>() as i32, 4);
            for s in [b"beta\0".as_slice(), b"alpha\0", b"beta\0", b"gamma\0"] {
                let copy = ((*host).alloc)(s.len()).cast::<u8>();
                ptr::copy_nonoverlapping(s.as_ptr(), copy, s.len());
                let slot = ga_append_via_ptr(&mut ga, size_of::<*mut u8>()).cast::<*mut u8>();
                slot.write(copy);
            }
            assert_eq!(ga.len, 4);

            ga_remove_duplicate_strings(&mut ga);
            assert_eq!(ga.len, 3);

            let joined = ga_concat_strings(&ga, c",".as_ptr().cast());
            assert_eq!(
                CStr::from_ptr(joined.cast()).to_bytes(),
                b"alpha,beta,gamma"
            );
            ((*host).free)(joined.cast());

            ga_clear_strings(&mut ga);
            assert!(ga.data.is_null());
            assert_eq!(ga.len, 0);
        }
    }
}
