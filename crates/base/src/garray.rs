//! C-owned growing arrays. Allocation and path comparison remain host services.
use core::ffi::c_void;
use core::ptr;

pub use crate::array_host::GArray;

#[cfg(not(test))]
mod ops {
    pub use crate::array_host::free as ga_free;
    pub(super) use crate::array_host::{alloc as ga_alloc, realloc as ga_realloc, sort as ga_sort};

    #[inline(always)]
    pub(super) fn ga_compare(a: &core::ffi::CStr, b: &core::ffi::CStr) -> i32 {
        // SAFETY: `a` and `b` are valid NUL-terminated path C strings.
        unsafe { crate::upcalls::path_fnamecmp(a.as_ptr().cast(), b.as_ptr().cast()) }
    }

    #[inline(always)]
    pub(super) fn ga_warn(kind: i32, a: usize, b: usize) {
        crate::upcalls::reovim_upcall_l0_array_warn(kind, a, b)
    }
}

#[cfg(test)]
mod ops {
    pub use crate::array_host::free as ga_free;
    pub(super) use crate::array_host::{alloc as ga_alloc, realloc as ga_realloc, sort as ga_sort};

    pub(super) fn compare_bytes(sa: &[u8], sb: &[u8], ignore_case: bool) -> i32 {
        if !ignore_case {
            match sa.cmp(sb) {
                core::cmp::Ordering::Less => -1,
                core::cmp::Ordering::Equal => 0,
                core::cmp::Ordering::Greater => 1,
            }
        } else {
            for (&a, &b) in sa.iter().zip(sb.iter()) {
                let x = a.to_ascii_lowercase();
                let y = b.to_ascii_lowercase();
                if x != y {
                    return i32::from(x) - i32::from(y);
                }
            }
            let min_len = sa.len().min(sb.len());
            let x = sa.get(min_len).copied().unwrap_or(0);
            let y = sb.get(min_len).copied().unwrap_or(0);
            i32::from(x) - i32::from(y)
        }
    }

    #[inline(always)]
    pub(super) fn ga_compare(_a: &core::ffi::CStr, _b: &core::ffi::CStr) -> i32 {
        0
    }

    #[inline(always)]
    pub(super) fn ga_warn(_kind: i32, _a: usize, _b: usize) {}
}

/// Whether two file names are the same, with `'fileignorecase'`.
pub(crate) fn same_file_name(a: &core::ffi::CStr, b: &core::ffi::CStr) -> bool {
    a == b || ops::ga_compare(a, b) == 0
}

pub use crate::array_host::string_len;
pub use ops::ga_free;
pub use reovim_ga_append as ga_append;
pub use reovim_ga_append_via_ptr as ga_append_via_ptr;
pub use reovim_ga_clear as ga_clear;
pub use reovim_ga_clear_strings as ga_clear_strings;
pub use reovim_ga_concat as ga_concat;
pub use reovim_ga_concat_len as ga_concat_len;
#[cfg(test)]
pub use reovim_ga_concat_strings as ga_concat_strings;
pub use reovim_ga_grow as ga_grow;
pub use reovim_ga_init as ga_init;
pub use reovim_ga_remove_duplicate_strings as ga_remove_duplicate_strings;
pub use reovim_ga_set_growsize as ga_set_growsize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct GrowPlan {
    warn_invalid_growsize: bool,
    new_maxlen: i32,
    old_bytes: usize,
    new_bytes: usize,
}

/// Computes the next allocation parameters for a `GArray`, returning `None` when
/// existing spare capacity already satisfies `needed`.
#[inline]
fn plan_grow(len: i32, maxlen: i32, itemsize: i32, growsize: i32, needed: i32) -> Option<GrowPlan> {
    if maxlen - len >= needed {
        return None;
    }
    let delta = needed.max(growsize).max(len / 2);
    let new_maxlen = len + delta;
    let item_bytes = itemsize as usize;
    Some(GrowPlan {
        warn_invalid_growsize: growsize < 1,
        new_maxlen,
        old_bytes: item_bytes * maxlen as usize,
        new_bytes: item_bytes * new_maxlen as usize,
    })
}

/// Clamps `growsize` to at least `1`, returning `(clamped, should_warn)`.
#[inline]
const fn clamp_growsize(growsize: i32) -> (i32, bool) {
    if growsize < 1 {
        (1, true)
    } else {
        (growsize, false)
    }
}

/// Compacts a sorted slice in-place, retaining the first item of each equal run
/// and passing dropped duplicates to `on_duplicate`. Returns the new length.
fn dedup_sorted_with<T: Copy>(
    items: &mut [T],
    mut is_equal: impl FnMut(T, T) -> bool,
    mut on_duplicate: impl FnMut(T),
) -> usize {
    if items.len() <= 1 {
        return items.len();
    }
    let mut write = 1usize;
    for read in 1..items.len() {
        let item = items[read];
        if is_equal(items[write - 1], item) {
            on_duplicate(item);
        } else {
            items[write] = item;
            write += 1;
        }
    }
    write
}

/// Computes the total byte length (excluding trailing NUL) of joining `count` parts with `sep_len`.
#[inline]
fn joined_byte_len(
    count: usize,
    lengths: impl IntoIterator<Item = usize>,
    sep_len: usize,
) -> usize {
    if count == 0 {
        return 0;
    }
    lengths.into_iter().sum::<usize>() + (count - 1) * sep_len
}

/// Writes `parts` separated by `sep` followed by a trailing NUL byte into `out`.
fn write_joined_with_nul<'a>(
    out: &mut [u8],
    parts: impl IntoIterator<Item = &'a [u8]>,
    sep: &[u8],
) {
    let mut pos = 0;
    for (i, part) in parts.into_iter().enumerate() {
        if i > 0 {
            out[pos..pos + sep.len()].copy_from_slice(sep);
            pos += sep.len();
        }
        out[pos..pos + part.len()].copy_from_slice(part);
        pos += part.len();
    }
    out[pos] = 0;
}

/// Byte offset for appending one item of `item_size` bytes at slot `len`.
#[inline]
const fn append_slot_offset(len: i32, item_size: usize) -> usize {
    item_size * len as usize
}

/// # Safety
/// valid array metadata, positive item size and representable C allocation sizes.
#[inline]
pub unsafe fn reovim_ga_grow(gap: *mut GArray, n: i32) {
    // SAFETY: gap is live, exclusively mutable and its buffer follows C's growth contract.
    unsafe {
        let Some(plan) = plan_grow(
            (*gap).len,
            (*gap).maxlen,
            (*gap).itemsize,
            (*gap).growsize,
            n,
        ) else {
            return;
        };
        if plan.warn_invalid_growsize {
            ops::ga_warn(1, (*gap).growsize as usize, 0);
        }
        let p = ops::ga_realloc((*gap).data.cast(), plan.new_bytes).cast::<u8>();
        ptr::write_bytes(p.add(plan.old_bytes), 0, plan.new_bytes - plan.old_bytes);
        (*gap).maxlen = plan.new_maxlen;
        (*gap).data = p;
    }
}
pub use reovim_ga_grow as grow;

/// # Safety
/// host and gap are live; gap owns its allocation.
#[inline]
pub unsafe fn reovim_ga_clear(gap: *mut GArray) {
    // SAFETY: free accepts NULL; itemsize/growsize are intentionally retained.
    unsafe {
        ops::ga_free((*gap).data.cast());
        (*gap).data = ptr::null_mut();
        (*gap).maxlen = 0;
        (*gap).len = 0;
    }
}
pub use reovim_ga_clear as clear;

/// # Safety
/// gap contains len independently owned string pointers.
pub unsafe fn reovim_ga_clear_strings(gap: *mut GArray) {
    // SAFETY: only the active pointer slots are visited; frees preserve C ownership.
    unsafe {
        if !(*gap).data.is_null() && (*gap).len > 0 {
            let strings =
                core::slice::from_raw_parts((*gap).data.cast::<*mut c_void>(), (*gap).len as usize);
            for &entry in strings {
                ops::ga_free(entry);
            }
        }
        clear(gap);
    }
}
/// # Safety
/// host and gap are valid and exclusively accessible.
#[inline]
pub unsafe fn reovim_ga_set_growsize(gap: *mut GArray, growsize: i32) {
    let (clamped, warn) = clamp_growsize(growsize);
    // SAFETY: exclusive gap; warning is the original host logging facility.
    unsafe {
        if warn {
            ops::ga_warn(0, growsize as usize, 0);
        }
        (*gap).growsize = clamped;
    }
}
/// # Safety
/// host/gap are live; gap is not an allocated array requiring destruction.
pub unsafe fn reovim_ga_init(gap: *mut GArray, itemsize: i32, growsize: i32) {
    // SAFETY: initialization writes the fields without inspecting uninitialized state.
    unsafe {
        (*gap).data = ptr::null_mut();
        (*gap).maxlen = 0;
        (*gap).len = 0;
        (*gap).itemsize = itemsize;
        reovim_ga_set_growsize(gap, growsize);
    }
}
/// # Safety
/// gap contains independently owned terminated file names; host comparison is transitive.
pub unsafe fn reovim_ga_remove_duplicate_strings(gap: *mut GArray) {
    // SAFETY: sorting and compaction only touch active pointer slots.
    unsafe {
        let len = (*gap).len;
        ops::ga_sort((*gap).data.cast::<*mut u8>(), len);
        if len <= 1 {
            return;
        }
        let names = core::slice::from_raw_parts_mut((*gap).data.cast::<*mut u8>(), len as usize);
        let new_len = dedup_sorted_with(
            names,
            |prev, curr| {
                ops::ga_compare(
                    core::ffi::CStr::from_ptr(prev.cast()),
                    core::ffi::CStr::from_ptr(curr.cast()),
                ) == 0
            },
            |dup| ops::ga_free(dup.cast()),
        );
        (*gap).len = new_len as i32;
    }
}
/// # Safety
/// gap contains live terminated strings; sep is terminated, host allocation never returns NULL.
pub unsafe fn reovim_ga_concat_strings(gap: *const GArray, sep: *const u8) -> *mut u8 {
    // SAFETY: length calculation reserves all copies and one terminator.
    unsafe {
        let nelem = (*gap).len as usize;
        if nelem == 0 {
            let result = ops::ga_alloc(1).cast::<u8>();
            *result = 0;
            return result;
        }
        let strings = core::slice::from_raw_parts((*gap).data.cast::<*const u8>(), nelem);
        if nelem == 1 {
            let text = strings[0];
            let size = string_len(text) + 1;
            let copy = ops::ga_alloc(size).cast::<u8>();
            ptr::copy_nonoverlapping(text, copy, size);
            return copy;
        }
        let sep_bytes = core::slice::from_raw_parts(sep, string_len(sep));
        let len = joined_byte_len(
            nelem,
            strings.iter().map(|&s| string_len(s)),
            sep_bytes.len(),
        );
        let result = ops::ga_alloc(len + 1).cast::<u8>();
        let out = core::slice::from_raw_parts_mut(result, len + 1);
        write_joined_with_nul(
            out,
            strings
                .iter()
                .map(|&s| core::slice::from_raw_parts(s, string_len(s))),
            sep_bytes,
        );
        result
    }
}
/// # Safety
/// s is readable for len bytes and disjoint; all lengths fit C's int metadata.
#[inline]
pub unsafe fn reovim_ga_concat_len(gap: *mut GArray, s: *const u8, len: usize) {
    // SAFETY: s is readable for len bytes, disjoint from the array's allocation.
    unsafe {
        if len == 0 {
            return;
        }
        grow(gap, len as i32);
        ptr::copy_nonoverlapping(s, (*gap).data.add((*gap).len as usize), len);
        (*gap).len += len as i32;
    }
}
pub use reovim_ga_concat_len as concat;

/// # Safety
/// host/gap are live; s is NULL or a terminated, disjoint string.
pub unsafe fn reovim_ga_concat(gap: *mut GArray, s: *const u8) {
    // SAFETY: NULL is the original no-op; non-NULL input is terminated.
    unsafe {
        if !s.is_null() {
            concat(gap, s, string_len(s));
        }
    }
}
/// # Safety
/// host/gap are valid; gap has byte elements and representable growth sizes.
pub unsafe fn reovim_ga_append(gap: *mut GArray, c: u8) {
    // SAFETY: growth reserves exactly the next byte before writing.
    unsafe {
        grow(gap, 1);
        *(*gap).data.add((*gap).len as usize) = c;
        (*gap).len += 1;
    }
}
/// # Safety
/// host/gap are valid; item_size matches allocated slot capacity and lengths fit C.
pub unsafe fn reovim_ga_append_via_ptr(gap: *mut GArray, item_size: usize) -> *mut u8 {
    // SAFETY: preserves C's warning and offset semantics even on mismatched item sizes.
    unsafe {
        if item_size as i32 != (*gap).itemsize {
            ops::ga_warn(2, item_size, (*gap).itemsize as usize);
        }
        grow(gap, 1);
        let result = (*gap).data.add(append_slot_offset((*gap).len, item_size));
        (*gap).len += 1;
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_grow_and_append_slot_randomized_invariants() {
        let mut rng: u32 = 0x3141_5926;
        let mut next_random = || {
            rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            rng
        };

        for _trial in 0..500 {
            let raw_grow = (next_random() % 20) as i32 - 3;
            let (mut growsize, warned) = clamp_growsize(raw_grow);
            assert_eq!(warned, raw_grow < 1);
            assert_eq!(growsize, raw_grow.max(1));

            let mut buf: Vec<u8> = Vec::new();
            let mut len: i32 = 0;
            let mut maxlen: i32 = 0;

            for _step in 0..80 {
                match next_random() % 4 {
                    0 => {
                        let byte = next_random() as u8;
                        if let Some(plan) = plan_grow(len, maxlen, 1, growsize, 1) {
                            assert!(!plan.warn_invalid_growsize);
                            assert_eq!(plan.old_bytes, maxlen as usize);
                            buf.resize(plan.new_bytes, 0);
                            maxlen = plan.new_maxlen;
                        }
                        buf[len as usize] = byte;
                        len += 1;
                    }
                    1 => {
                        let n = (next_random() % 33) as usize;
                        if n > 0 {
                            if let Some(plan) = plan_grow(len, maxlen, 1, growsize, n as i32) {
                                buf.resize(plan.new_bytes, 0);
                                maxlen = plan.new_maxlen;
                            }
                            for i in 0..n {
                                buf[len as usize + i] = next_random() as u8;
                            }
                            len += n as i32;
                        }
                    }
                    2 => {
                        let n = (next_random() % 40) as i32;
                        if let Some(plan) = plan_grow(len, maxlen, 1, growsize, n) {
                            buf.resize(plan.new_bytes, 0);
                            maxlen = plan.new_maxlen;
                        }
                        assert!(maxlen - len >= n);
                    }
                    _ => {
                        let g = (next_random() % 13) as i32 - 3;
                        let (clamped, w) = clamp_growsize(g);
                        assert_eq!(w, g < 1);
                        assert_eq!(clamped, g.max(1));
                        growsize = clamped;
                    }
                }
                assert!(buf[len as usize..maxlen as usize].iter().all(|&b| b == 0));
            }
        }

        for i in 0..50i32 {
            for size in [1usize, 2, 4, 8] {
                assert_eq!(append_slot_offset(i, size), i as usize * size);
            }
        }
    }

    #[test]
    fn safe_dedup_and_join_randomized_invariants() {
        let mut rng: u32 = 0x2718_2818;
        let mut next_random = || {
            rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            rng
        };

        for trial in 0..300 {
            let n = (next_random() % 64) as usize;
            let ic = trial % 2 == 1;
            let mut texts: Vec<Vec<u8>> = (0..n)
                .map(|_| {
                    let prefix = if next_random() % 2 == 1 { b'A' } else { b'a' };
                    format!("{}_file_{}", prefix as char, next_random() % 13).into_bytes()
                })
                .collect();

            let sep = b"\xff|";
            let total = joined_byte_len(texts.len(), texts.iter().map(Vec::len), sep.len());
            let mut out = vec![0xAAu8; total + 1];
            write_joined_with_nul(&mut out, texts.iter().map(Vec::as_slice), sep);
            let expected_joined: Vec<u8> = texts.join(&sep[..]);
            assert_eq!(&out[..total], expected_joined.as_slice());
            assert_eq!(out[total], 0);

            texts.sort();
            let mut expected_dedup = texts.clone();
            expected_dedup.dedup_by(|b, a| {
                if ic {
                    a.eq_ignore_ascii_case(b)
                } else {
                    a == b
                }
            });

            let mut indices: Vec<usize> = (0..texts.len()).collect();
            let mut dropped = 0usize;
            let new_len = dedup_sorted_with(
                &mut indices,
                |prev, curr| ops::compare_bytes(&texts[prev], &texts[curr], ic) == 0,
                |_| dropped += 1,
            );
            assert_eq!(new_len, expected_dedup.len());
            assert_eq!(dropped, n - expected_dedup.len());
            for (i, exp) in expected_dedup.iter().enumerate() {
                assert_eq!(&texts[indices[i]], exp);
            }
        }
    }

    #[test]
    fn safe_helpers_plan_grow_clamp_dedup_join_and_compare() {
        assert_eq!(plan_grow(4, 8, 1, 4, 4), None);
        assert_eq!(
            plan_grow(4, 8, 2, 4, 5),
            Some(GrowPlan {
                warn_invalid_growsize: false,
                new_maxlen: 9,
                old_bytes: 16,
                new_bytes: 18,
            })
        );
        assert_eq!(
            plan_grow(20, 20, 4, 0, 1),
            Some(GrowPlan {
                warn_invalid_growsize: true,
                new_maxlen: 30,
                old_bytes: 80,
                new_bytes: 120,
            })
        );
        assert_eq!(clamp_growsize(0), (1, true));
        assert_eq!(clamp_growsize(-5), (1, true));
        assert_eq!(clamp_growsize(8), (8, false));
        assert_eq!(append_slot_offset(5, 8), 40);

        let mut items = [1, 1, 2, 3, 3, 3, 4];
        let mut dropped = Vec::new();
        let new_len = dedup_sorted_with(&mut items, |a, b| a == b, |d| dropped.push(d));
        assert_eq!(&items[..new_len], &[1, 2, 3, 4]);
        assert_eq!(dropped, vec![1, 3, 3]);

        let parts: [&[u8]; 3] = [b"alpha", b"beta", b"gamma"];
        let total = joined_byte_len(parts.len(), parts.iter().map(|p| p.len()), 2);
        assert_eq!(total, 18);
        let mut out = vec![0xAAu8; total + 1];
        write_joined_with_nul(&mut out, parts, b"::");
        assert_eq!(&out, b"alpha::beta::gamma\0");

        assert_eq!(ops::compare_bytes(b"Abc", b"abc", true), 0);
        assert!(ops::compare_bytes(b"Abc", b"abc", false) < 0);
        assert!(ops::compare_bytes(b"ab", b"abc", true) < 0);
    }
}
