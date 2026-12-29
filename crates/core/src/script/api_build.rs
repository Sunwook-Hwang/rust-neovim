//! Building API values in an arena, or on the editor heap when there is none.
use super::api_object::{
    ApiArray, ApiData, ApiDict, ApiObject, ApiPair, ApiString, empty_string, string,
};
use super::api_value::{Container, items_mut, string_bytes};
use crate::allocation::Arena;
use core::ffi::CStr;
use reovim_base::c_memory::{self, CArray};

pub const fn nil() -> ApiObject {
    ApiObject::NIL
}
pub fn empty_array() -> ApiArray {
    ApiArray::EMPTY
}
/// The address of a copy of `items` with `blank` empty ones behind it on the editor heap, for `xfree`: values
/// without an arena belong to who gets them, `crates/lua` and C callers among them.
fn on_heap<T: Copy + Default>(items: &[T], blank: usize) -> *mut T {
    let mut copy = CArray::<T>::NONE;
    copy.append(items.len().saturating_add(blank), |spare| {
        spare.extend_from_slice(items);
        spare.fill_with(T::default());
    });
    copy.into_raw()
}
/// Allocates a NUL-terminated heap copy of `bytes` using the editor's canonical allocator.
pub fn alloc_nul_bytes(bytes: &[u8]) -> *mut u8 {
    c_memory::text(bytes)
}
/// Neovim's `arena_array` entry point: a null `arena` is `None`, the editor heap.
pub extern "C" fn arena_array(arena: Option<&mut Arena>, n: usize) -> ApiArray {
    ApiArray {
        size: 0,
        capacity: n,
        items: arena_zeroed_objects(arena, n),
    }
}
/// Allocates `capacity` nil objects in `arena` (the editor heap when `None`).
pub fn arena_zeroed_objects(arena: Option<&mut Arena>, capacity: usize) -> *mut ApiObject {
    objects_in(arena, &[], capacity)
}
fn objects_in(arena: Option<&mut Arena>, items: &[ApiObject], nils: usize) -> *mut ApiObject {
    match arena {
        Some(arena) => arena.objects(items, nils),
        None => on_heap(items, nils),
    }
}
/// Allocates an `Array` in `arena` (the editor heap when `None`) holding a copy of `items`.
pub fn arena_array_of(arena: Option<&mut Arena>, items: &[ApiObject]) -> ApiArray {
    ApiArray {
        size: items.len(),
        capacity: items.len(),
        items: objects_in(arena, items, 0),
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
    let blank = capacity
        .checked_sub(pairs.len())
        .expect("room for all pairs");
    ApiDict {
        size: pairs.len(),
        capacity,
        items: match arena {
            Some(arena) => arena.pairs(pairs, blank),
            None => on_heap(pairs, blank),
        },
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
        data: match arena {
            Some(arena) => arena.text(bytes),
            None => alloc_nul_bytes(bytes),
        },
        size: bytes.len(),
    }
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

/// What an API array or dict consists of.
pub trait Element: Copy {
    type Container: Container<Item = Self>;
}
impl Element for ApiObject {
    type Container = ApiArray;
}
impl Element for ApiPair {
    type Container = ApiDict;
}

/// An API array or dict that is being built, allocated with a fixed capacity. The allocators below write
/// all its slots, as a nil object or an empty key, and its size says how many of them hold elements.
pub struct Slots<T: Element> {
    built: T::Container,
}

impl<T: Element> Slots<T> {
    /// No slots, and no allocation that must be freed.
    pub const EMPTY: Self = Self {
        built: T::Container::NONE,
    };

    /// Adds an element. A container never gets more elements than it was allocated for.
    #[inline]
    pub fn push(&mut self, element: T) {
        let len = self.count();
        assert!(len < self.built.capacity(), "an element without a slot");
        self.built.set_size(len + 1);
        self.as_mut_slice()[len] = element;
    }

    #[inline]
    pub fn last_mut(&mut self) -> Option<&mut T> {
        self.as_mut_slice().last_mut()
    }

    /// Forgets the last element.
    pub fn give_up_last(&mut self) {
        self.built.set_size(self.count().saturating_sub(1));
    }

    #[inline]
    pub fn count(&self) -> usize {
        self.built.size()
    }

    #[inline]
    pub fn is_full(&self) -> bool {
        self.count() == self.built.capacity()
    }

    #[inline]
    pub fn as_mut_slice(&mut self) -> &mut [T] {
        items_mut(&mut self.built)
    }
}

impl Slots<ApiObject> {
    pub fn objects(arena: Option<&mut Arena>, capacity: usize) -> Self {
        Self {
            built: arena_array(arena, capacity),
        }
    }
    pub fn into_array(self) -> ApiArray {
        self.built
    }
}

impl Slots<ApiPair> {
    pub fn pairs(arena: Option<&mut Arena>, capacity: usize) -> Self {
        Self {
            built: arena_dict_of(arena, capacity, &[]),
        }
    }
    pub fn into_dict(self) -> ApiDict {
        self.built
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_container_grows_up_to_its_capacity() {
        with_scratch_arena(|arena| {
            let mut slots = Slots::objects(Some(arena), 2);
            assert!(slots.last_mut().is_none() && !slots.is_full());
            slots.push(nil());
            slots.last_mut().expect("the element").kind = 3;
            slots.push(nil());
            assert!(slots.is_full());
            slots.give_up_last();
            assert_eq!((slots.count(), slots.as_mut_slice()[0].kind), (1, 3));
            let array = slots.into_array();
            assert_eq!((array.size, array.capacity), (1, 2));
        });
        assert!(Slots::<ApiPair>::EMPTY.is_full());
        assert!(Slots::<ApiPair>::EMPTY.into_dict().items.is_null());
    }

    #[test]
    #[should_panic(expected = "an element without a slot")]
    fn an_element_beyond_the_capacity_is_refused() {
        let mut slots = Slots::<ApiObject>::EMPTY;
        slots.push(nil());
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
