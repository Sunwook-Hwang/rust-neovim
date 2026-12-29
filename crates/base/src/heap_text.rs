//! The texts that our own code makes and keeps.
//!
//! [`HeapText`] is the text of a value, a message or a line that somebody holds on to: counted, so a copy
//! is one more owner, and with its length, so nobody looks for the NUL. A text that is missing is
//! `Option::None`, which is not the empty text.
//!
//! What a C program frees or gave to us is in [`c_memory`](crate::c_memory).

use crate::text_scan::until_nul;
use core::{ffi::CStr, fmt, num::NonZeroU8, ops::Deref};
use std::{ffi::CString, rc::Rc};

/// The longest text that lies beside its count, without memory of its own.
const SHORT: usize = 29;

/// Memory of this size stays with a text that gets a much shorter one.
const KEPT: usize = 1024;

/// `parts` one after the other, which are `length` bytes; `None` when a NUL is in them. Each byte is
/// looked at while it is copied, many at a time: a text of a megabyte is not read again for its NUL.
fn without_nul(parts: &[&[u8]], length: usize) -> Option<CString> {
    // With the room for its NUL the memory becomes that of the `CString`.
    let mut bytes = Vec::with_capacity(length + 1);
    let mut least = u8::MAX;
    for part in parts {
        bytes.extend(part.iter().map(|&byte| {
            least = least.min(byte);
            NonZeroU8::new(byte).unwrap_or(NonZeroU8::MIN)
        }));
    }
    (least != 0).then(|| CString::from(bytes))
}

/// A copy of `text` up to its first NUL that has one owner.
#[must_use]
pub fn c_string(text: &[u8]) -> CString {
    without_nul(&[text], text.len()).unwrap_or_else(|| {
        let text = until_nul(text);
        without_nul(&[text], text.len()).unwrap_or_default()
    })
}

/// The bytes of a text and a NUL behind them. No other NUL is in them: whoever makes a body looks for it.
enum Body {
    Short {
        len: u8,
        bytes: [u8; SHORT + 1],
    },
    Long(CString),
    /// Something was added at the end: there can be room for more.
    Growing(Vec<u8>),
}

impl Body {
    /// `parts` one after the other. No NUL is in them.
    #[inline]
    fn joined(parts: &[&[u8]]) -> Self {
        let length = parts.iter().fold(0, |sum, part| sum + part.len());
        if length <= SHORT {
            let mut bytes = [0; SHORT + 1];
            let mut end = 0;
            for part in parts {
                bytes[end..][..part.len()].copy_from_slice(part);
                end += part.len();
            }
            let len = length as u8;
            return Self::Short { len, bytes };
        }
        Self::long(parts, length)
    }

    /// `parts` one after the other, up to the first NUL, when they have more than [`SHORT`] bytes.
    fn long(parts: &[&[u8]], length: usize) -> Self {
        // Looking at the bytes while they are copied is for long parts.
        let text = if length / parts.len() < 64 && parts.len() > 1 {
            None
        } else {
            without_nul(parts, length)
        };
        text.map_or_else(
            || {
                let mut bytes = Vec::with_capacity(length + 1);
                parts.iter().for_each(|part| bytes.extend_from_slice(part));
                Self::of_vec(bytes)
            },
            Self::Long,
        )
    }

    /// `bytes` up to the first NUL. A long text stays in their memory.
    fn of_vec(mut bytes: Vec<u8>) -> Self {
        bytes.truncate(until_nul(&bytes).len());
        if bytes.len() <= SHORT {
            return Self::joined(&[&bytes]);
        }
        // No byte is changed, and `collect()` leaves them where they are.
        let bytes = bytes.into_iter();
        let bytes = bytes.map(|byte| NonZeroU8::new(byte).unwrap_or(NonZeroU8::MIN));
        Self::Long(CString::from(bytes.collect::<Vec<_>>()))
    }

    const EMPTY: Self = Self::Short {
        len: 0,
        bytes: [0; SHORT + 1],
    };

    /// The text with its NUL.
    #[inline]
    fn with_nul(&self) -> &[u8] {
        match self {
            Self::Short { len, bytes } => &bytes[..=usize::from(*len)],
            Self::Long(text) => text.as_bytes_with_nul(),
            Self::Growing(bytes) => bytes,
        }
    }

    /// The memory of a longer text to add to.
    fn growing(&mut self) -> &mut Vec<u8> {
        if !matches!(self, Self::Growing(_)) {
            *self = Self::Growing(match core::mem::replace(self, Self::EMPTY) {
                Self::Short { len, bytes } => bytes[..=usize::from(len)].to_vec(),
                Self::Long(text) => text.into_bytes_with_nul(),
                Self::Growing(bytes) => bytes,
            });
        }
        match self {
            Self::Growing(bytes) => bytes,
            _ => unreachable!("it was made one above"),
        }
    }
}

/// A counted text that does not change while somebody else has it. It ends at its first NUL, as every
/// text does that a script or C reads.
///
/// `to_bytes()`, `count_bytes()` and `is_empty()` know the length. As a `&CStr` a text of up to 29 bytes
/// is checked for its NUL each time.
#[derive(Clone)]
pub struct HeapText(Rc<Body>);

impl HeapText {
    /// A copy of `text` up to its first NUL: C `xstrnsave()` and `xstrdup()`.
    #[inline]
    #[must_use]
    pub fn copy_of(text: &[u8]) -> Self {
        Self(Rc::new(if text.len() > SHORT {
            Body::long(&[text], text.len())
        } else {
            Body::joined(&[until_nul(text)])
        }))
    }

    /// A copy of `text`; `None` when a NUL is in it.
    #[must_use]
    pub fn without_nul(text: &[u8]) -> Option<Self> {
        let body = if text.len() > SHORT {
            Body::Long(without_nul(&[text], text.len())?)
        } else if text.contains(&0) {
            return None;
        } else {
            Body::joined(&[text])
        };
        Some(Self(Rc::new(body)))
    }

    /// `parts` one after the other, up to the first NUL: C `concat_str()`.
    #[must_use]
    pub fn concat(parts: &[&[u8]]) -> Self {
        let length = parts.iter().fold(0, |sum, part| sum + part.len());
        if length > SHORT {
            return Self(Rc::new(Body::long(parts, length)));
        }
        if parts.iter().any(|part| part.contains(&0)) {
            return Self::copy_of(&parts.concat());
        }
        Self(Rc::new(Body::joined(parts)))
    }

    /// `text` `count` times, up to the first NUL.
    #[must_use]
    pub fn repeated(text: &[u8], count: usize) -> Self {
        if text.len() < 64 {
            Self::copy_of(&text.repeat(count))
        } else {
            Self::concat(&vec![text; count])
        }
    }

    /// Adds `tail` up to its first NUL. The text grows in place when nobody else has it, in all in
    /// time that is linear in what was added; whoever has it as well keeps the old one.
    pub fn append(&mut self, tail: &[u8]) {
        let tail = until_nul(tail);
        let length = self.count_bytes() + tail.len();
        let Some(body) = Rc::get_mut(&mut self.0) else {
            *self = Self(Rc::new(Body::joined(&[self.to_bytes(), tail])));
            return;
        };
        match body {
            Body::Short { len, bytes } if length <= SHORT => {
                bytes[usize::from(*len)..][..tail.len()].copy_from_slice(tail);
                *len = length as u8;
            }
            body => {
                let bytes = body.growing();
                bytes.pop();
                bytes.reserve(tail.len() + 1);
                bytes.extend_from_slice(tail);
                bytes.push(0);
            }
        }
    }

    /// Makes this a copy of `text` up to its first NUL, in the memory it has. False, with the text as it
    /// was, when somebody else has it as well.
    pub(crate) fn refill(&mut self, text: &[u8]) -> bool {
        let Some(body) = Rc::get_mut(&mut self.0) else {
            return false;
        };
        let text = until_nul(text);
        if text.len() <= SHORT && !matches!(body, Body::Growing(_)) {
            *body = Body::joined(&[text]);
            return true;
        }
        let bytes = body.growing();
        if bytes.capacity() > KEPT.max(4 * text.len()) {
            *bytes = Vec::new();
        }
        bytes.clear();
        bytes.reserve(text.len() + 1);
        bytes.extend_from_slice(text);
        bytes.push(0);
        true
    }

    #[inline]
    #[must_use]
    pub fn to_bytes(&self) -> &[u8] {
        let text = self.0.with_nul();
        &text[..text.len().saturating_sub(1)]
    }

    #[inline]
    #[must_use]
    pub fn to_bytes_with_nul(&self) -> &[u8] {
        self.0.with_nul()
    }

    #[inline]
    #[must_use]
    pub fn count_bytes(&self) -> usize {
        self.to_bytes().len()
    }

    #[inline]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.count_bytes() == 0
    }

    /// Whether both are owners of one text, and not only of equal ones.
    #[inline]
    #[must_use]
    pub fn same(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }

    /// The number that `%p` and `id()` show: no other text has it while this one is there.
    #[inline]
    #[must_use]
    pub fn address(&self) -> usize {
        Rc::as_ptr(&self.0).addr()
    }
}

impl Deref for HeapText {
    type Target = CStr;

    #[inline]
    fn deref(&self) -> &CStr {
        match &*self.0 {
            Body::Long(text) => text,
            body => CStr::from_bytes_until_nul(body.with_nul()).unwrap_or_default(),
        }
    }
}

impl From<&CStr> for HeapText {
    #[inline]
    fn from(text: &CStr) -> Self {
        Self(Rc::new(Body::joined(&[text.to_bytes()])))
    }
}

impl From<Vec<u8>> for HeapText {
    /// The text of `bytes` up to the first NUL, in their memory when it is long. With room for one byte more
    /// than the text the NUL behind it has its place.
    fn from(bytes: Vec<u8>) -> Self {
        Self(Rc::new(Body::of_vec(bytes)))
    }
}

impl PartialEq for HeapText {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.to_bytes() == other.to_bytes()
    }
}

impl Eq for HeapText {}

impl fmt::Debug for HeapText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        (**self).fmt(f)
    }
}

const _: () = {
    assert!(size_of::<Option<HeapText>>() == size_of::<usize>());
    assert!(size_of::<Body>() == 32);
};

#[cfg(test)]
mod tests {
    use super::{HeapText, SHORT, c_string};

    #[test]
    fn a_text_ends_at_its_first_nul() {
        assert_eq!(HeapText::copy_of(b"a\0b").to_bytes(), b"a");
        assert_eq!(HeapText::copy_of(b"\0b").to_bytes(), b"");
        assert_eq!(HeapText::concat(&[b"one\0", b"two"]).to_bytes(), b"one");
        let long = [&[b'x'; 50][..], b"\0", &[b'y'; 50]].concat();
        assert_eq!(HeapText::copy_of(&long).to_bytes(), [b'x'; 50]);
        assert_eq!(HeapText::concat(&[&long, &long]).to_bytes(), [b'x'; 50]);
        assert_eq!(HeapText::copy_of(&long[45..]).to_bytes(), [b'x'; 5]);
        assert_eq!(&*c_string(&long[45..]), c"xxxxx");
        let mut text = HeapText::copy_of(b"a");
        text.append(b"b\0c");
        text.append(b"d");
        assert_eq!(text.to_bytes(), b"abd");
    }

    #[test]
    fn a_nul_is_seen_in_every_place() {
        for length in (0..=140).chain([1000]) {
            let mut bytes = vec![0xff; length];
            let text = HeapText::without_nul(&bytes).expect("no NUL is in it");
            assert_eq!(text.to_bytes(), bytes);
            for at in 0..length {
                bytes[at] = 0;
                assert!(HeapText::without_nul(&bytes).is_none());
                assert_eq!(HeapText::copy_of(&bytes).to_bytes(), &bytes[..at]);
                assert_eq!(HeapText::concat(&[&bytes, b"x"]).to_bytes(), &bytes[..at]);
                assert_eq!(HeapText::from(bytes.clone()).to_bytes(), &bytes[..at]);
                bytes[at] = 0xff;
            }
        }
    }

    #[test]
    fn a_long_text_stays_in_the_memory_that_it_was_built_in() {
        for length in [0, 1, SHORT, SHORT + 1, 64, 1000, 100_000] {
            let mut bytes = Vec::with_capacity(length + 1);
            bytes.extend((0..length).map(|at| 1 + (at % 255) as u8));
            let (expected, at) = (bytes.clone(), bytes.as_ptr());
            let text = HeapText::from(bytes);
            assert_eq!(text.to_bytes(), expected);
            assert_eq!(text.to_bytes_with_nul().last(), Some(&0));
            assert_eq!(text.to_bytes().as_ptr() == at, length > SHORT);
        }
    }

    #[test]
    fn a_text_is_repeated() {
        for length in [0, 1, 7, 63, 64, 200] {
            let text = vec![b'r'; length];
            for count in [0, 1, 2, 30, 100] {
                let repeated = HeapText::repeated(&text, count);
                assert_eq!(repeated.to_bytes(), vec![b'r'; length * count]);
            }
        }
    }

    #[test]
    fn a_c_string_ends_at_the_first_nul() {
        for (text, copy) in [
            (&b""[..], c""),
            (b"a b", c"a b"),
            (b"a\0b\0", c"a"),
            (b"\0a", c""),
        ] {
            assert_eq!(&*c_string(text), copy);
        }
    }

    #[test]
    fn a_text_of_every_length_is_the_same_in_all_forms() {
        for length in 0..=3 * SHORT {
            let bytes: Vec<u8> = (0..length).map(|at| b'a' + (at % 26) as u8).collect();
            let text = HeapText::copy_of(&bytes);
            assert_eq!(text.to_bytes(), bytes);
            assert_eq!(text.count_bytes(), length);
            assert_eq!(text.is_empty(), length == 0);
            assert_eq!((*text).to_bytes(), bytes);
            assert_eq!(text.to_bytes_with_nul().last(), Some(&0));
            assert_eq!(HeapText::from(&*text), text);
            for middle in [0, length / 2, length] {
                let (head, tail) = bytes.split_at(middle);
                assert_eq!(HeapText::concat(&[head, b"", tail]), text);
                let mut grown = HeapText::copy_of(head);
                grown.append(tail);
                assert_eq!(grown, text);
                assert_eq!((*grown).to_bytes(), bytes);
            }
        }
    }

    #[test]
    fn a_text_is_filled_again_only_by_its_one_owner() {
        let texts = [0, 5, SHORT, SHORT + 1, 200, 3, 5000, 40, 0].map(|len| vec![b'x'; len]);
        for first in &texts {
            let mut text = HeapText::copy_of(first);
            for next in &texts {
                assert!(text.refill(next));
                assert_eq!(text.to_bytes(), next);
                assert_eq!((*text).to_bytes(), next);
            }
            assert!(text.refill(b"a\0b"));
            let other = text.clone();
            assert!(!text.refill(b"new"));
            assert_eq!((text.to_bytes(), other.to_bytes()), (&b"a"[..], &b"a"[..]));
        }
    }

    #[test]
    fn adding_leaves_the_text_of_another_owner_alone() {
        for start in [&b"short"[..], &[b'l'; 2 * SHORT]] {
            let mut text = HeapText::copy_of(start);
            let other = text.clone();
            assert!(text.same(&other) && text.address() == other.address());
            text.append(b"+");
            assert!(!text.same(&other));
            assert_eq!(other.to_bytes(), start);
            assert_eq!(text.to_bytes(), [start, b"+"].concat());
            drop(other);
            let own = text.clone();
            drop(text);
            let mut own = own;
            for _ in 0..100 {
                own.append(b"more");
            }
            assert_eq!(own.count_bytes(), start.len() + 1 + 400);
        }
    }
}
