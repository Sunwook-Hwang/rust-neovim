//! C-owned growing arrays. Allocation and path comparison remain host services.
use crate::cstr_arg::CStrArg;
use crate::heap_text::{Allocation, HeapSlice, HeapText};
use core::marker::PhantomData;
use core::mem::MaybeUninit;

#[cfg(not(test))]
mod ops {
    #[inline(always)]
    pub(super) fn ga_compare(a: &core::ffi::CStr, b: &core::ffi::CStr) -> i32 {
        crate::upcalls::reovim_upcall_l0_compare_names(a.to_bytes(), b.to_bytes())
    }

    #[inline(always)]
    pub(super) fn ga_warn(kind: i32, a: usize, b: usize) {
        crate::upcalls::reovim_upcall_l0_array_warn(kind, a, b)
    }
}

#[cfg(test)]
mod ops {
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

/// `garray_T`: `len` items of `itemsize` bytes in memory with room for `maxlen` of them. All of that
/// memory is initialized, what holds no item yet with zeros. `T` is the type of the items where the
/// name of a C function says it.
#[repr(C)]
pub struct GArray<T = u8> {
    len: i32,
    maxlen: i32,
    itemsize: i32,
    growsize: i32,
    data: Option<Allocation>,
    items: PhantomData<T>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct GrowPlan {
    warn_invalid_growsize: bool,
    new_maxlen: i32,
    old_bytes: usize,
    new_bytes: usize,
}

/// More items than the `int` of a `GArray` counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TooManyItems;

/// Whether a `GArray` has spare capacity for `needed` more items.
#[inline]
fn has_room(len: i32, maxlen: i32, needed: usize) -> bool {
    (len as usize).saturating_add(needed) <= maxlen as usize
}

/// Computes the next allocation parameters for a `GArray` without room for `needed` more items.
/// The array counts its items in an `int`: an array that cannot hold `needed` more of them is out
/// of memory (`Err`), as nvim's is.
#[inline]
fn plan_grow(
    len: i32,
    maxlen: i32,
    itemsize: i32,
    growsize: i32,
    needed: usize,
) -> Result<GrowPlan, TooManyItems> {
    const LARGEST: usize = i32::MAX as usize;
    let used = len as usize;
    let smallest = used.saturating_add(needed);
    if smallest > LARGEST {
        return Err(TooManyItems);
    }
    let usual = used + growsize.max(len / 2) as usize;
    let new_maxlen = smallest.max(usual).min(LARGEST) as i32;
    let item_bytes = itemsize as usize;
    Ok(GrowPlan {
        warn_invalid_growsize: growsize < 1,
        new_maxlen,
        old_bytes: item_bytes.saturating_mul(maxlen as usize),
        new_bytes: item_bytes.saturating_mul(new_maxlen as usize),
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

/// Byte offset for appending one item of `item_size` bytes at slot `len`.
#[inline]
const fn append_slot_offset(len: i32, item_size: usize) -> usize {
    item_size * len as usize
}

impl GArray {
    /// Moves the memory out, as the bytes that it holds. Whoever takes it sets `maxlen` or gives it back.
    #[inline]
    fn take_bytes(&mut self) -> HeapSlice<u8> {
        let count = self.maxlen as usize * self.itemsize as usize;
        // SAFETY: the array has initialized memory for `maxlen` items, none for no item.
        unsafe { HeapSlice::from_parts(self.data.take(), count) }
    }

    /// Makes room for `n` more items. An array that cannot count them ends the editor with E41.
    #[inline]
    pub fn grow(&mut self, n: usize) {
        if !has_room(self.len, self.maxlen, n) {
            self.allocate_room(n);
        }
    }

    /// Moves the items to memory with room for `n` more of them.
    #[cold]
    #[inline(never)]
    fn allocate_room(&mut self, n: usize) {
        let Ok(plan) = plan_grow(self.len, self.maxlen, self.itemsize, self.growsize, n) else {
            crate::allocation::exit_out_of_memory()
        };
        if plan.warn_invalid_growsize {
            ops::ga_warn(1, self.growsize as usize, 0);
        }
        let mut bytes = self.take_bytes();
        bytes.append(plan.new_bytes - plan.old_bytes, |spare| spare.fill_with(0));
        self.data = bytes.into_allocation();
        self.maxlen = plan.new_maxlen;
    }

    /// Adds `text` to an array of bytes.
    fn append_bytes(&mut self, text: &[u8]) {
        if text.is_empty() {
            return;
        }
        self.grow(text.len());
        let mut bytes = self.take_bytes();
        bytes.as_mut_slice()[self.len as usize..][..text.len()].copy_from_slice(text);
        self.data = bytes.into_allocation();
        self.len += text.len() as i32; // `grow` made room for them
    }

    /// Sets by how many items the array grows at least; a size below 1 is reported and counts as 1.
    #[inline]
    pub fn set_growsize(&mut self, growsize: i32) {
        let (clamped, warn) = clamp_growsize(growsize);
        if warn {
            ops::ga_warn(0, growsize as usize, 0);
        }
        self.growsize = clamped;
    }
}

impl<T> GArray<T> {
    /// Moves the items out; the array is empty then and keeps the sizes.
    fn take_items(&mut self) -> HeapSlice<T> {
        self.maxlen = 0;
        let count = core::mem::take(&mut self.len) as usize;
        // SAFETY: the first `len` slots hold items, and an array without memory has none.
        unsafe { HeapSlice::from_parts(self.data.take(), count) }
    }
}

/// `ga_grow`: room for `n` more items, nothing for a negative number.
#[unsafe(export_name = "ga_grow")]
pub extern "C" fn reovim_ga_grow(gap: &mut GArray, n: i32) {
    gap.grow(usize::try_from(n).unwrap_or(0));
}

/// `ga_clear`: frees the memory. What the items own is not freed; the sizes stay.
#[unsafe(export_name = "ga_clear")]
pub extern "C" fn reovim_ga_clear(gap: &mut GArray) {
    drop(gap.take_items());
}

/// `ga_clear_strings`: frees the texts and the memory.
#[unsafe(export_name = "ga_clear_strings")]
pub extern "C" fn reovim_ga_clear_strings(gap: &mut GArray<Option<HeapText>>) {
    for text in gap.take_items().as_mut_slice() {
        *text = None;
    }
}

/// Initializes `gap` to an empty growarray with `itemsize` and `growsize` (`ga_init`).
#[unsafe(export_name = "ga_init")]
pub extern "C" fn reovim_ga_init(gap: &mut MaybeUninit<GArray>, itemsize: i32, growsize: i32) {
    let initialized = gap.write(GArray {
        len: 0,
        maxlen: 0,
        itemsize,
        growsize: 0,
        data: None,
        items: PhantomData,
    });
    initialized.set_growsize(growsize);
}

/// `ga_concat_strings`: the texts with `sep` between them, in one that the caller frees. The array is
/// `const` in C: it is as before afterwards.
#[unsafe(export_name = "ga_concat_strings")]
pub extern "C" fn reovim_ga_concat_strings(
    gap: &mut GArray<Option<CStrArg<'_>>>,
    sep: CStrArg<'_>,
) -> HeapText {
    let (len, maxlen) = (gap.len, gap.maxlen);
    let texts = gap.take_items();
    let joined = join(texts.as_slice(), sep.text().to_bytes());
    gap.data = texts.into_allocation();
    (gap.len, gap.maxlen) = (len, maxlen);
    joined
}

/// The `texts` with `sep` between them.
fn join(texts: &[Option<CStrArg<'_>>], sep: &[u8]) -> HeapText {
    let mut parts = Vec::with_capacity(2 * texts.len());
    for (i, &text) in texts.iter().enumerate() {
        if i > 0 {
            parts.push(sep);
        }
        parts.push(CStrArg::text_or_empty(text).to_bytes());
    }
    HeapText::concat(&parts)
}

/// # Safety
/// `s` is readable for `len` bytes and not in the array.
#[unsafe(export_name = "ga_concat_len")]
pub unsafe extern "C" fn reovim_ga_concat_len(gap: &mut GArray, s: *const u8, len: usize) {
    if len != 0 {
        // SAFETY: the caller has `len` readable bytes at `s`.
        gap.append_bytes(unsafe { core::slice::from_raw_parts(s, len) });
    }
}

/// `ga_concat`: adds a text, nothing for null.
#[unsafe(export_name = "ga_concat")]
pub extern "C" fn reovim_ga_concat(gap: &mut GArray, s: Option<CStrArg<'_>>) {
    gap.append_bytes(CStrArg::text_or_empty(s).to_bytes());
}

/// `ga_append`: adds a byte.
#[unsafe(export_name = "ga_append")]
pub extern "C" fn reovim_ga_append(gap: &mut GArray, c: u8) {
    gap.append_bytes(&[c]);
}

/// `ga_append_via_ptr`: the address of one more item, which the caller writes. As in C it is counted
/// with `item_size`, also when that is not the size of the items, which is reported.
#[unsafe(export_name = "ga_append_via_ptr")]
pub extern "C" fn reovim_ga_append_via_ptr(gap: &mut GArray, item_size: usize) -> *mut u8 {
    if item_size as i32 != gap.itemsize {
        ops::ga_warn(2, item_size, gap.itemsize as usize);
    }
    gap.grow(1);
    let slot = Allocation::address_or_null(gap.data.as_ref())
        .cast::<u8>()
        .wrapping_add(append_slot_offset(gap.len, item_size));
    gap.len += 1;
    slot
}

const _: () = {
    assert!(size_of::<GArray>() == 24);
    assert!(core::mem::offset_of!(GArray, data) == 16);
};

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
                        if !has_room(len, maxlen, 1) {
                            let plan = plan_grow(len, maxlen, 1, growsize, 1).unwrap();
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
                            if !has_room(len, maxlen, n) {
                                let plan = plan_grow(len, maxlen, 1, growsize, n).unwrap();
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
                        let n = (next_random() % 40) as usize;
                        if !has_room(len, maxlen, n) {
                            let plan = plan_grow(len, maxlen, 1, growsize, n).unwrap();
                            buf.resize(plan.new_bytes, 0);
                            maxlen = plan.new_maxlen;
                        }
                        assert!((maxlen - len) as usize >= n);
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

    fn array<T>(itemsize: usize) -> GArray<T> {
        GArray {
            len: 0,
            maxlen: 0,
            itemsize: itemsize as i32,
            growsize: 3,
            data: None,
            items: PhantomData,
        }
    }

    #[test]
    fn an_array_of_bytes_grows_and_is_cleared() {
        let mut bytes = array::<u8>(1);
        reovim_ga_concat(&mut bytes, None);
        assert!(bytes.data.is_none());
        reovim_ga_concat(&mut bytes, Some(CStrArg::new(c"text")));
        reovim_ga_append(&mut bytes, b'!');
        assert_eq!((bytes.len, bytes.maxlen), (5, 7));
        let memory = bytes.take_bytes();
        assert_eq!(memory.as_slice(), b"text!\0\0");
        bytes.data = memory.into_allocation();
        reovim_ga_clear(&mut bytes);
        assert_eq!((bytes.len, bytes.maxlen, bytes.growsize), (0, 0, 3));
        assert!(bytes.data.is_none());
        reovim_ga_grow(&mut bytes, 1);
        assert_eq!((bytes.len, bytes.maxlen), (0, 3));
    }

    #[test]
    fn a_slot_is_counted_with_the_size_that_is_asked_for() {
        let mut items = array::<u8>(8);
        let first = reovim_ga_append_via_ptr(&mut items, 8);
        assert_eq!(
            reovim_ga_append_via_ptr(&mut items, 8).addr(),
            first.addr() + 8
        );
        assert_eq!((items.len, items.maxlen), (2, 3));
    }

    fn filled<T>(items: impl IntoIterator<Item = T, IntoIter: ExactSizeIterator>) -> GArray<T> {
        let items = items.into_iter();
        let mut array = array::<T>(size_of::<T>());
        array.len = items.len() as i32;
        array.maxlen = array.len;
        let mut slice: HeapSlice<T> = HeapSlice::NONE;
        slice.append(items.len(), |spare| items.for_each(|item| spare.push(item)));
        array.data = slice.into_allocation();
        array
    }

    #[test]
    fn texts_are_joined_and_freed() {
        let text = |text| Some(CStrArg::new(text));
        for (texts, joined) in [
            (&[][..], c""),
            (&[text(c"alpha")][..], c"alpha"),
            (&[text(c"alpha"), None, text(c"b")][..], c"alpha::::b"),
        ] {
            let mut array = filled(texts.iter().copied());
            assert_eq!(
                &*reovim_ga_concat_strings(&mut array, CStrArg::new(c"::")),
                joined
            );
            assert_eq!(array.take_items().len(), texts.len());
        }
        let mut owned = filled([Some(HeapText::copy_of(b"a")), None]);
        reovim_ga_clear_strings(&mut owned);
        assert!(owned.data.is_none() && owned.len == 0 && owned.maxlen == 0);
    }

    #[test]
    fn safe_helpers_plan_grow_and_clamp() {
        assert!(has_room(4, 8, 4) && !has_room(4, 8, 5) && !has_room(4, 8, usize::MAX));
        assert_eq!(
            plan_grow(4, 8, 2, 4, 5),
            Ok(GrowPlan {
                warn_invalid_growsize: false,
                new_maxlen: 9,
                old_bytes: 16,
                new_bytes: 18,
            })
        );
        assert_eq!(
            plan_grow(20, 20, 4, 0, 1),
            Ok(GrowPlan {
                warn_invalid_growsize: true,
                new_maxlen: 30,
                old_bytes: 80,
                new_bytes: 120,
            })
        );
        let big = i32::MAX;
        for (len, maxlen, needed) in [
            (0, 0, 1 << 31),
            (0, 0, (1 << 32) + 1),
            (1, 80, big as usize),
            (big, big, 1),
        ] {
            assert_eq!(plan_grow(len, maxlen, 1, 80, needed), Err(TooManyItems));
        }
        for (len, needed) in [(big - 1, 1), (1 << 30, (1 << 30) - 1), (big / 4 * 3, 1)] {
            let plan = plan_grow(len, len, 1, 80, needed).unwrap();
            assert!(plan.new_bytes >= len as usize + needed);
        }
        assert_eq!(clamp_growsize(0), (1, true));
        assert_eq!(clamp_growsize(-5), (1, true));
        assert_eq!(clamp_growsize(8), (8, false));
        assert_eq!(append_slot_offset(5, 8), 40);

        assert_eq!(ops::compare_bytes(b"Abc", b"abc", true), 0);
        assert!(ops::compare_bytes(b"Abc", b"abc", false) < 0);
        assert!(ops::compare_bytes(b"ab", b"abc", true) < 0);
    }
}
