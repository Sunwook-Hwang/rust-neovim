//! Building API values in an arena, or on the editor heap when there is none.
use super::api_object::{
    ApiArray, ApiData, ApiDict, ApiObject, ApiPair, ApiString, empty_string, string,
};
use super::api_value::string_bytes;
use crate::allocation::{Arena, arena_slots};
use core::{ffi::CStr, mem, ptr};

pub const fn nil() -> ApiObject {
    ApiObject {
        kind: 0,
        data: ApiData { integer: 0 },
    }
}
pub fn empty_array() -> ApiArray {
    ApiArray {
        size: 0,
        capacity: 0,
        items: ptr::null_mut(),
    }
}
/// Allocates a NUL-terminated heap copy of `bytes` using the editor's canonical allocator.
pub fn alloc_nul_bytes(bytes: &[u8]) -> *mut u8 {
    text_slots(None, bytes)
}
/// Neovim's `arena_array` entry point: a null `arena` is `None`, the editor heap.
pub extern "C" fn arena_array(arena: Option<&mut Arena>, n: usize) -> ApiArray {
    ApiArray {
        size: 0,
        capacity: n,
        items: arena_zeroed_objects(arena, n),
    }
}
/// Allocates `capacity` zero-initialized `Object` slots in `arena` (the editor heap when `None`).
pub fn arena_zeroed_objects(arena: Option<&mut Arena>, capacity: usize) -> *mut ApiObject {
    let slots = arena_slots::<ApiObject>(arena, capacity);
    slots.fill(mem::MaybeUninit::zeroed());
    slots.as_mut_ptr().cast::<ApiObject>()
}
/// Allocates an `Array` in `arena` (the editor heap when `None`) holding a copy of `items`.
pub fn arena_array_of(arena: Option<&mut Arena>, items: &[ApiObject]) -> ApiArray {
    let slots = arena_slots::<ApiObject>(arena, items.len());
    slots.write_copy_of_slice(items);
    ApiArray {
        size: items.len(),
        capacity: items.len(),
        items: slots.as_mut_ptr().cast::<ApiObject>(),
    }
}
/// Runs `f` with a fresh arena, then frees everything allocated in it: objects built in the
/// arena must be consumed (e.g. sent as a UI event) before `f` returns.
pub fn with_scratch_arena(f: impl FnOnce(&mut Arena)) {
    f(&mut Arena::new());
}
/// A dictionary pair whose key borrows `key`'s bytes: the key must outlive the `Dict` holding it
/// (a literal or an editor-owned name), and the `Dict` must not be freed with `api_free_dict`.
pub const fn pair(key: &CStr, value: ApiObject) -> ApiPair {
    ApiPair {
        key: ApiString {
            data: key.as_ptr().cast_mut().cast(),
            size: key.count_bytes(),
        },
        value,
    }
}
/// Allocates a `Dict` in `arena` (the editor heap when `None`) with room for `capacity` pairs,
/// holding a copy of `pairs`.
pub fn arena_dict_of(arena: Option<&mut Arena>, capacity: usize, pairs: &[ApiPair]) -> ApiDict {
    assert!(pairs.len() <= capacity);
    let slots = arena_slots::<ApiPair>(arena, capacity);
    slots[..pairs.len()].write_copy_of_slice(pairs);
    slots[pairs.len()..].fill(mem::MaybeUninit::zeroed());
    ApiDict {
        size: pairs.len(),
        capacity,
        items: slots.as_mut_ptr().cast::<ApiPair>(),
    }
}
/// Copies `bytes` into `arena` (the editor heap when `None`) as a NUL-terminated `String`.
pub fn arena_bytes(arena: Option<&mut Arena>, bytes: &[u8]) -> ApiString {
    if bytes.is_empty() {
        return ApiString {
            data: if arena.is_none() {
                alloc_nul_bytes(b"")
            } else {
                c"".as_ptr().cast_mut().cast()
            },
            size: 0,
        };
    }
    ApiString {
        data: text_slots(arena, bytes),
        size: bytes.len(),
    }
}
/// The address of a copy of `bytes` and a NUL in `arena` (the editor heap when `None`).
fn text_slots(arena: Option<&mut Arena>, bytes: &[u8]) -> *mut u8 {
    let slots = arena_slots::<u8>(arena, bytes.len() + 1);
    slots[..bytes.len()].write_copy_of_slice(bytes);
    slots[bytes.len()].write(0);
    slots.as_mut_ptr().cast()
}
pub fn copy_string_in(s: &ApiString, arena: Option<&mut Arena>) -> ApiString {
    if s.data.is_null() {
        empty_string()
    } else {
        arena_bytes(arena, string_bytes(s))
    }
}
fn split_line_spans(bytes: &[u8], crlf: bool, mut push_span: impl FnMut((usize, usize))) {
    let mut i = 0;
    while i < bytes.len() {
        let start = i;
        let rel = if crlf {
            bytes[i..].iter().position(|&b| matches!(b, b'\n' | b'\r'))
        } else {
            bytes[i..].iter().position(|&b| b == b'\n')
        };
        i = match rel {
            Some(off) => i + off,
            None => bytes.len(),
        };
        push_span((start, i - start));
        if i < bytes.len() {
            if crlf && bytes[i] == b'\r' && bytes.get(i + 1) == Some(&b'\n') {
                i += 1;
            }
            i += 1;
            if i == bytes.len() {
                push_span((i, 0));
            }
        }
    }
}
/// Replaces embedded NUL bytes with `\n` in-place when converting raw buffer bytes to API lines.
fn replace_nul_with_newline(bytes: &mut [u8]) {
    for b in bytes {
        if *b == 0 {
            *b = b'\n';
        }
    }
}
/// Splits `input` into lines (embedded NULs become `'\n'`) as an `Array` of strings in `arena`
/// (the editor heap when `None`).
pub fn lines_of(input: &[u8], crlf: bool, mut arena: Option<&mut Arena>) -> ApiArray {
    let collected = LineSpans::collect(input, crlf);
    let items: Vec<ApiObject> = collected
        .as_slice()
        .iter()
        .map(|&(start, n)| {
            if start == input.len() {
                return string(empty_string());
            }
            let line = &input[start..start + n];
            if line.contains(&0) {
                let mut owned = line.to_vec();
                replace_nul_with_newline(&mut owned);
                string(arena_bytes(arena.as_deref_mut(), &owned))
            } else {
                string(arena_bytes(arena.as_deref_mut(), line))
            }
        })
        .collect();
    arena_array_of(arena, &items)
}
pub const fn array(a: ApiArray) -> ApiObject {
    ApiObject {
        kind: 5,
        data: ApiData { array: a },
    }
}
/// Inline-first collector for byte `(start, len)` line spans, spilling to `Vec` above 16 lines.
struct LineSpans {
    inline: [(usize, usize); 16],
    len: usize,
    heap: Option<Vec<(usize, usize)>>,
}
impl LineSpans {
    fn collect(input: &[u8], crlf: bool) -> Self {
        let mut spans = Self {
            inline: [(0, 0); 16],
            len: 0,
            heap: None,
        };
        split_line_spans(input, crlf, |span| spans.push(span));
        spans
    }

    fn push(&mut self, span: (usize, usize)) {
        if let Some(vec) = &mut self.heap {
            vec.push(span);
        } else if self.len < self.inline.len() {
            self.inline[self.len] = span;
            self.len += 1;
        } else {
            let mut vec = Vec::with_capacity(self.inline.len() * 2);
            vec.extend_from_slice(&self.inline);
            vec.push(span);
            self.heap = Some(vec);
        }
    }

    fn as_slice(&self) -> &[(usize, usize)] {
        match &self.heap {
            Some(vec) => vec.as_slice(),
            None => &self.inline[..self.len],
        }
    }
}

/// The slots of an API array or dict, allocated with a fixed capacity, of which the first `len`
/// hold elements. `finish` hands the slots over to the API value.
pub struct Slots<T> {
    items: *mut T,
    capacity: usize,
    len: usize,
}

impl<T: Copy> Slots<T> {
    /// No slots, and no allocation that must be freed.
    pub const EMPTY: Self = Self {
        items: ptr::null_mut(),
        capacity: 0,
        len: 0,
    };
    /// Every slot: the allocators below return them zeroed, which is a nil object or an empty key.
    #[inline]
    fn all(&mut self) -> &mut [T] {
        if self.capacity == 0 {
            return &mut [];
        }
        // SAFETY: `items` is an exclusively owned allocation of `capacity` initialized elements.
        unsafe { core::slice::from_raw_parts_mut(self.items, self.capacity) }
    }

    /// Adds an element. A container never gets more elements than it was allocated for.
    #[inline]
    pub fn push(&mut self, element: T) {
        let len = self.len;
        self.all()[len] = element;
        self.len += 1;
    }

    #[inline]
    pub fn last_mut(&mut self) -> Option<&mut T> {
        let last = self.len.checked_sub(1)?;
        self.all().get_mut(last)
    }

    pub const fn count(&self) -> usize {
        self.len
    }

    pub const fn is_full(&self) -> bool {
        self.len == self.capacity
    }

    #[inline]
    pub fn as_mut_slice(&mut self) -> &mut [T] {
        let len = self.len;
        &mut self.all()[..len]
    }
}

impl Slots<ApiObject> {
    pub fn objects(arena: Option<&mut Arena>, capacity: usize) -> Self {
        Self {
            items: arena_zeroed_objects(arena, capacity),
            capacity,
            len: 0,
        }
    }
    pub fn into_array(self) -> ApiArray {
        ApiArray {
            size: self.len,
            capacity: self.capacity,
            items: self.items,
        }
    }
}

impl Slots<ApiPair> {
    pub fn pairs(arena: Option<&mut Arena>, capacity: usize) -> Self {
        let dict = arena_dict_of(arena, capacity, &[]);
        Self {
            items: dict.items,
            capacity,
            len: 0,
        }
    }
    pub fn into_dict(self) -> ApiDict {
        ApiDict {
            size: self.len,
            capacity: self.capacity,
            items: self.items,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arena_slots_stay_apart_over_blocks_and_oversize() {
        let mut arena = Arena::new();
        assert!(arena.is_empty());
        let mut kept = Vec::new();
        for n in 0..600usize {
            let len = if n % 97 == 0 { 3000 + n } else { n % 23 };
            let text = vec![n as u8; len];
            kept.push((arena.copy_text(&text).as_ptr().addr(), len));
            let number = arena.slots::<u64>(1);
            assert_eq!(number.as_ptr().addr() % 8, 0);
            assert_eq!(*number[0].write(n as u64), n as u64);
        }
        kept.sort_unstable();
        assert!(kept.windows(2).all(|w| w[0].0 + w[0].1 < w[1].0));
        assert!(!arena.is_empty());
        assert_eq!(arena_slots::<u64>(Some(&mut arena), 0).len(), 0);
    }

    #[test]
    #[should_panic(expected = "arena allocation byte length overflow")]
    fn arena_refuses_a_length_that_wraps() {
        Arena::new().slots::<u8>(usize::MAX);
    }

    #[test]
    fn split_line_spans_handles_lf_crlf_and_trailing_newline() {
        let mut lf = Vec::new();
        split_line_spans(b"a\nbb\n", false, |s| lf.push(s));
        assert_eq!(lf, vec![(0, 1), (2, 2), (5, 0)]);

        let mut crlf = Vec::new();
        split_line_spans(b"a\r\nbb\rc", true, |s| crlf.push(s));
        assert_eq!(crlf, vec![(0, 1), (3, 2), (6, 1)]);

        let mut empty = Vec::new();
        split_line_spans(b"", false, |s| empty.push(s));
        assert!(empty.is_empty());
    }

    #[test]
    fn line_spans_handles_inline_and_heap_spill() {
        let empty = LineSpans::collect(b"", false);
        assert!(empty.as_slice().is_empty());

        let small = LineSpans::collect(b"a\r\nb\nc", true);
        assert_eq!(small.as_slice(), &[(0, 1), (3, 1), (5, 1)]);

        let input = b"0\n1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12\n13\n14\n15\n16";
        let spilled = LineSpans::collect(input, false);
        assert_eq!(spilled.as_slice().len(), 17);
        assert_eq!(spilled.as_slice()[0], (0, 1));
        assert_eq!(spilled.as_slice()[16], (38, 2));
    }

    #[test]
    fn replace_nul_with_newline_rewrites_embedded_nuls_only() {
        let mut empty = [];
        replace_nul_with_newline(&mut empty);
        assert!(empty.is_empty());

        let mut buf = *b"ab\0cd\0";
        replace_nul_with_newline(&mut buf);
        assert_eq!(&buf, b"ab\ncd\n");

        let mut clean = *b"hello";
        replace_nul_with_newline(&mut clean);
        assert_eq!(&clean, b"hello");
    }
}
