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
pub use reovim_base::array_host::ArrayHost;

trait GArrayHostOps {
    unsafe fn ga_alloc(&self, size: usize) -> *mut c_void;
    unsafe fn ga_realloc(&self, ptr: *mut c_void, size: usize) -> *mut c_void;
    unsafe fn ga_free(&self, ptr: *mut c_void);
    unsafe fn ga_sort(&self, strings: *mut *mut u8, count: i32);
    unsafe fn ga_compare(&self, a: *const u8, b: *const u8) -> i32;
    unsafe fn ga_warn(&self, kind: i32, a: usize, b: usize);
}

#[cfg(not(test))]
impl GArrayHostOps for ArrayHost {
    #[inline(always)]
    unsafe fn ga_alloc(&self, size: usize) -> *mut c_void {
        unsafe { self.alloc(size) }
    }

    #[inline(always)]
    unsafe fn ga_realloc(&self, ptr: *mut c_void, size: usize) -> *mut c_void {
        unsafe { self.realloc(ptr, size) }
    }

    #[inline(always)]
    unsafe fn ga_free(&self, ptr: *mut c_void) {
        unsafe { self.free(ptr) }
    }

    #[inline(always)]
    unsafe fn ga_sort(&self, strings: *mut *mut u8, count: i32) {
        unsafe { crate::text::strings_retired::sort_strings(strings, count) }
    }

    #[inline(always)]
    unsafe fn ga_compare(&self, a: *const u8, b: *const u8) -> i32 {
        unsafe { crate::paths::retired::entry_path_fnamecmp(a, b) }
    }

    #[inline(always)]
    unsafe fn ga_warn(&self, kind: i32, a: usize, b: usize) {
        unsafe { crate::foundations::garray_retired::reovim_array_warn(kind, a, b) }
    }
}

#[cfg(not(test))]
use crate::foundations::garray_retired::reovim_array_host;

#[cfg(test)]
mod test_host {
    use super::ArrayHost;
    use core::ffi::c_void;
    use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::alloc::{Layout, alloc, dealloc, realloc};
    use std::collections::HashMap;
    use std::ffi::CStr;
    use std::sync::{LazyLock, Mutex};

    static ALLOCS: LazyLock<Mutex<HashMap<usize, Layout>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));
    pub(super) static WARNINGS: AtomicUsize = AtomicUsize::new(0);
    pub(super) static FREES: AtomicUsize = AtomicUsize::new(0);
    pub(super) static IGNORECASE: AtomicBool = AtomicBool::new(false);

    const ALIGN: usize = 16;

    unsafe fn test_alloc(size: usize) -> *mut c_void {
        let layout = Layout::from_size_align(size.max(1), ALIGN).unwrap();
        let ptr = unsafe { alloc(layout) };
        assert!(!ptr.is_null());
        ALLOCS.lock().unwrap().insert(ptr as usize, layout);
        ptr.cast()
    }

    unsafe fn test_realloc(ptr: *mut c_void, size: usize) -> *mut c_void {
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

    unsafe fn test_free(ptr: *mut c_void) {
        if ptr.is_null() {
            return;
        }
        FREES.fetch_add(1, Ordering::Relaxed);
        let layout = ALLOCS
            .lock()
            .unwrap()
            .remove(&(ptr as usize))
            .expect("unknown allocation in test_free");
        unsafe { dealloc(ptr.cast(), layout) };
    }

    unsafe fn test_sort(strings: *mut *mut u8, count: i32) {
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

    unsafe fn test_compare(a: *const u8, b: *const u8) -> i32 {
        let sa = unsafe { CStr::from_ptr(a.cast()).to_bytes() };
        let sb = unsafe { CStr::from_ptr(b.cast()).to_bytes() };
        if !IGNORECASE.load(Ordering::Relaxed) {
            match sa.cmp(sb) {
                core::cmp::Ordering::Less => -1,
                core::cmp::Ordering::Equal => 0,
                core::cmp::Ordering::Greater => 1,
            }
        } else {
            let mut i = 0;
            while i < sa.len() && i < sb.len() {
                let x = sa[i].to_ascii_lowercase();
                let y = sb[i].to_ascii_lowercase();
                if x != y {
                    return i32::from(x) - i32::from(y);
                }
                i += 1;
            }
            let x = if i < sa.len() { sa[i] } else { 0 };
            let y = if i < sb.len() { sb[i] } else { 0 };
            i32::from(x) - i32::from(y)
        }
    }

    unsafe fn test_warn(_kind: i32, _a: usize, _b: usize) {
        WARNINGS.fetch_add(1, Ordering::Relaxed);
    }

    pub(super) static TEST_ARRAY_HOST: ArrayHost = ArrayHost(0);

    impl super::GArrayHostOps for ArrayHost {
        #[inline(always)]
        unsafe fn ga_alloc(&self, size: usize) -> *mut c_void {
            unsafe { test_alloc(size) }
        }

        #[inline(always)]
        unsafe fn ga_realloc(&self, ptr: *mut c_void, size: usize) -> *mut c_void {
            unsafe { test_realloc(ptr, size) }
        }

        #[inline(always)]
        unsafe fn ga_free(&self, ptr: *mut c_void) {
            unsafe { test_free(ptr) }
        }

        #[inline(always)]
        unsafe fn ga_sort(&self, strings: *mut *mut u8, count: i32) {
            unsafe { test_sort(strings, count) }
        }

        #[inline(always)]
        unsafe fn ga_compare(&self, a: *const u8, b: *const u8) -> i32 {
            unsafe { test_compare(a, b) }
        }

        #[inline(always)]
        unsafe fn ga_warn(&self, kind: i32, a: usize, b: usize) {
            unsafe { test_warn(kind, a, b) }
        }
    }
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
    unsafe { (*array_host()).ga_free(ptr) }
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
            (*host).ga_warn(1, (*gap).growsize as usize, 0);
        }
        n = n.max((*gap).growsize).max((*gap).len / 2);
        let new_maxlen = (*gap).len + n;
        let new_size = (*gap).itemsize as usize * new_maxlen as usize;
        let old_size = (*gap).itemsize as usize * (*gap).maxlen as usize;
        let p = (*host)
            .ga_realloc((*gap).data.cast(), new_size)
            .cast::<u8>();
        ptr::write_bytes(p.add(old_size), 0, new_size - old_size);
        (*gap).maxlen = new_maxlen;
        (*gap).data = p;
    }
}
#[inline]
pub(crate) unsafe fn clear(host: *const ArrayHost, gap: *mut GArray) {
    // SAFETY: free accepts NULL; itemsize/growsize are intentionally retained.
    unsafe {
        (*host).ga_free((*gap).data.cast());
        (*gap).data = ptr::null_mut();
        (*gap).maxlen = 0;
        (*gap).len = 0;
    }
}
/// # Safety
/// host and gap are live; gap owns its allocation.
pub unsafe extern "C" fn reovim_ga_clear(host: *const ArrayHost, gap: *mut GArray) {
    // SAFETY: caller provides exclusive access and valid allocator callbacks.
    unsafe { clear(host, gap) }
}
/// # Safety
/// gap contains len independently owned string pointers.
pub unsafe extern "C" fn reovim_ga_clear_strings(host: *const ArrayHost, gap: *mut GArray) {
    // SAFETY: only the active pointer slots are visited; frees preserve C ownership.
    unsafe {
        if !(*gap).data.is_null() {
            let strings = (*gap).data.cast::<*mut c_void>();
            for i in 0..(*gap).len as usize {
                (*host).ga_free(*strings.add(i));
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
            (*host).ga_warn(0, growsize as usize, 0);
        }
        (*gap).growsize = growsize.max(1);
    }
}
/// # Safety
/// host/gap are live; gap is not an allocated array requiring destruction.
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
pub unsafe extern "C" fn reovim_ga_grow(host: *const ArrayHost, gap: *mut GArray, n: i32) {
    // SAFETY: caller supplies the existing host array invariant.
    unsafe { grow(host, gap, n) }
}
/// # Safety
/// gap contains independently owned terminated file names; host comparison is transitive.
pub unsafe extern "C" fn reovim_ga_remove_duplicate_strings(
    host: *const ArrayHost,
    gap: *mut GArray,
) {
    // SAFETY: sorting and compaction only touch active pointer slots.
    unsafe {
        let names = (*gap).data.cast::<*mut u8>();
        let len = (*gap).len;
        (*host).ga_sort(names, len);
        if len <= 1 {
            return;
        }
        let mut write = 1usize;
        for read in 1..len as usize {
            let name = *names.add(read);
            if (*host).ga_compare(*names.add(write - 1), name) == 0 {
                (*host).ga_free(name.cast());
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
            let copy = (*host).ga_alloc(size).cast::<u8>();
            ptr::copy_nonoverlapping(text, copy, size);
            return copy;
        }
        let sep_len = if nelem == 0 { 0 } else { string_len(sep) };
        let mut len = nelem.saturating_sub(1) * sep_len;
        for i in 0..nelem {
            len += string_len(*strings.add(i));
        }
        let result = (*host).ga_alloc(len + 1).cast::<u8>();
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
pub unsafe extern "C" fn reovim_ga_append_via_ptr(
    host: *const ArrayHost,
    gap: *mut GArray,
    item_size: usize,
) -> *mut u8 {
    // SAFETY: preserves C's warning and offset semantics even on mismatched item sizes.
    unsafe {
        if item_size as i32 != (*gap).itemsize {
            (*host).ga_warn(2, item_size, (*gap).itemsize as usize);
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
                let copy = (*host).ga_alloc(s.len()).cast::<u8>();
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
            (*host).ga_free(joined.cast());

            ga_clear_strings(&mut ga);
            assert!(ga.data.is_null());
            assert_eq!(ga.len, 0);
        }
    }

    #[test]
    fn garray_abi_parity_byte_ops_ptr_append_and_dedup() {
        use core::sync::atomic::Ordering;

        let mut rng: u32 = 0x3141_5926;
        let mut next_random = || {
            rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            rng
        };

        unsafe {
            // 1. Randomized byte append/concat/concat_len/grow/set_growsize/clear + warning parity.
            for _trial in 0..500 {
                let mut ga = GArray {
                    len: 0,
                    maxlen: 0,
                    itemsize: 0,
                    growsize: 0,
                    data: ptr::null_mut(),
                };
                let grow = (next_random() % 20) as i32 - 3;
                let w_before = test_host::WARNINGS.load(Ordering::Relaxed);
                ga_init(&mut ga, 1, grow);
                let w_delta = test_host::WARNINGS.load(Ordering::Relaxed) - w_before;
                assert_eq!(w_delta, usize::from(grow < 1));
                assert_eq!(ga.growsize, grow.max(1));

                let mut model: Vec<u8> = Vec::new();
                for _step in 0..80 {
                    match next_random() % 5 {
                        0 => {
                            let byte = next_random() as u8;
                            ga_append(&mut ga, byte);
                            model.push(byte);
                        }
                        1 => {
                            let n = (next_random() % 33) as usize;
                            let mut bytes = [0u8; 32];
                            for b in &mut bytes[..n] {
                                *b = next_random() as u8;
                            }
                            ga_concat_len(&mut ga, bytes.as_ptr(), n);
                            model.extend_from_slice(&bytes[..n]);
                        }
                        2 => {
                            let n = (next_random() % 40) as i32;
                            ga_grow(&mut ga, n);
                            assert!(ga.maxlen - ga.len >= n);
                        }
                        3 => {
                            if next_random() % 2 == 1 {
                                let s = b"a\xffb\0";
                                ga_concat(&mut ga, s.as_ptr());
                                model.extend_from_slice(b"a\xffb");
                            } else {
                                ga_concat(&mut ga, ptr::null());
                            }
                        }
                        _ => {
                            let g = (next_random() % 13) as i32 - 3;
                            let wb = test_host::WARNINGS.load(Ordering::Relaxed);
                            ga_set_growsize(&mut ga, g);
                            assert_eq!(
                                test_host::WARNINGS.load(Ordering::Relaxed) - wb,
                                usize::from(g < 1)
                            );
                            assert_eq!(ga.growsize, g.max(1));
                        }
                    }
                    assert_eq!(ga.len as usize, model.len());
                    if !model.is_empty() {
                        assert_eq!(
                            core::slice::from_raw_parts(ga.data, ga.len as usize),
                            model.as_slice()
                        );
                    }
                    if !ga.data.is_null() {
                        let tail = core::slice::from_raw_parts(
                            ga.data.add(ga.len as usize),
                            (ga.maxlen - ga.len) as usize,
                        );
                        assert!(tail.iter().all(|&b| b == 0));
                    }
                }
                ga_clear(&mut ga);
                assert!(ga.data.is_null());
                assert_eq!(ga.len, 0);
                assert_eq!(ga.maxlen, 0);
            }

            // 2. ga_append_via_ptr item_size mismatch warning and slot offset parity.
            for _trial in 0..500 {
                let mut ga = GArray {
                    len: 0,
                    maxlen: 0,
                    itemsize: 0,
                    growsize: 0,
                    data: ptr::null_mut(),
                };
                let size = 1i32 << (next_random() % 4);
                ga_init(&mut ga, size, 3);
                for i in 0..50usize {
                    let item_size = if next_random() % 5 != 0 {
                        size as usize
                    } else {
                        0
                    };
                    let wb = test_host::WARNINGS.load(Ordering::Relaxed);
                    let slot = ga_append_via_ptr(&mut ga, item_size);
                    assert_eq!(
                        test_host::WARNINGS.load(Ordering::Relaxed) - wb,
                        usize::from(item_size as i32 != size)
                    );
                    assert_eq!(slot.offset_from(ga.data) as usize, item_size * i);
                    if item_size != 0 {
                        *slot = next_random() as u8;
                    }
                }
                ga_clear(&mut ga);
            }

            // 3. ga_concat_strings, ga_remove_duplicate_strings (case-sensitive & ignorecase),
            //    free accounting, pointer ownership, and ga_clear_strings.
            let host = array_host();
            for trial in 0..300 {
                let n = (next_random() % 64) as usize;
                let ic = trial % 2 == 1;
                test_host::IGNORECASE.store(ic, Ordering::Relaxed);

                let mut ga = GArray {
                    len: n as i32,
                    maxlen: n as i32,
                    itemsize: size_of::<*mut u8>() as i32,
                    growsize: 1,
                    data: (*host).ga_alloc(n * size_of::<*mut u8>()).cast::<u8>(),
                };
                let slots = ga.data.cast::<*mut u8>();
                let mut texts: Vec<Vec<u8>> = Vec::with_capacity(n);
                for i in 0..n {
                    let prefix = if next_random() % 2 == 1 { b'A' } else { b'a' };
                    let text = format!("{}_file_{}", prefix as char, next_random() % 13);
                    let mut bytes = text.into_bytes();
                    bytes.push(0);
                    let p = (*host).ga_alloc(bytes.len()).cast::<u8>();
                    ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
                    *slots.add(i) = p;
                    bytes.pop();
                    texts.push(bytes);
                }

                let sep = b"\xff|\0";
                let joined = ga_concat_strings(&ga, sep.as_ptr());
                let expected_joined: Vec<u8> = texts.join(&b"\xff|"[..]);
                assert_eq!(
                    CStr::from_ptr(joined.cast()).to_bytes(),
                    expected_joined.as_slice()
                );
                (*host).ga_free(joined.cast());

                let mut expected_dedup = texts;
                expected_dedup.sort();
                expected_dedup.dedup_by(|b, a| {
                    if ic {
                        a.eq_ignore_ascii_case(b)
                    } else {
                        a == b
                    }
                });

                let frees_before = test_host::FREES.load(Ordering::Relaxed);
                ga_remove_duplicate_strings(&mut ga);
                let freed = test_host::FREES.load(Ordering::Relaxed) - frees_before;
                assert_eq!(ga.len as usize, expected_dedup.len());
                assert_eq!(freed, n - expected_dedup.len());
                for (i, exp) in expected_dedup.iter().enumerate() {
                    let actual = CStr::from_ptr((*slots.add(i)).cast()).to_bytes();
                    assert_eq!(actual, exp.as_slice());
                }

                ga_clear_strings(&mut ga);
                assert!(ga.data.is_null());
                assert_eq!(ga.len, 0);
            }
            test_host::IGNORECASE.store(false, Ordering::Relaxed);
        }
    }
}
