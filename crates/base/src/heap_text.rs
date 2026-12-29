//! The texts that our own code makes and keeps.
//!
//! [`HeapText`] is the text of a value, a message or a line that somebody holds on to: counted, so a copy
//! is one more owner, and with its length, so nobody looks for the NUL. A text that is missing is
//! `Option::None`, which is not the empty text. [`SizedText`] is one with NULs inside, as a string option
//! gets it through the API.
//!
//! What a C program frees or gave to us is in [`c_memory`](crate::c_memory).

use crate::text_scan::until_nul;
use core::{ffi::CStr, fmt, ops::Deref};
use std::{ffi::CString, rc::Rc};

/// The longest text that lies beside its count, without memory of its own.
const SHORT: usize = 29;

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
        match parts {
            [text] => CString::new(*text),
            parts => CString::new(parts.concat()),
        }
        .map_or(Self::EMPTY, Self::Long)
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
        let bytes = match core::mem::replace(self, Self::EMPTY) {
            Self::Short { len, bytes } => bytes[..=usize::from(len)].to_vec(),
            Self::Long(text) => text.into_bytes_with_nul(),
            Self::Growing(bytes) => bytes,
        };
        *self = Self::Growing(bytes);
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
        Self(Rc::new(Body::joined(&[until_nul(text)])))
    }

    /// `parts` one after the other, up to the first NUL: C `concat_str()`.
    #[must_use]
    pub fn concat(parts: &[&[u8]]) -> Self {
        if parts.iter().any(|part| part.contains(&0)) {
            return Self::copy_of(&parts.concat());
        }
        Self(Rc::new(Body::joined(parts)))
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

/// A text with its length. A NUL can be in it: a reader of the text as a C string stops there, one that
/// asks for the length does not.
#[derive(Clone)]
pub struct SizedText(Vec<u8>);

impl SizedText {
    #[must_use]
    pub fn copy_of(text: &[u8]) -> Self {
        let mut bytes = Vec::with_capacity(text.len() + 1);
        bytes.extend_from_slice(text);
        bytes.push(0);
        Self(bytes)
    }

    #[must_use]
    pub fn copy_cstr(text: &CStr) -> Self {
        Self(text.to_bytes_with_nul().to_vec())
    }

    /// The text up to its first NUL.
    #[inline]
    #[must_use]
    pub fn as_cstr(&self) -> &CStr {
        CStr::from_bytes_until_nul(&self.0).unwrap_or_default()
    }

    /// All of the text, also what is behind a NUL.
    #[inline]
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.0[..self.0.len() - 1]
    }

    /// Declared byte length (may exceed `as_cstr().count_bytes()` if an embedded NUL was passed).
    #[inline]
    #[must_use]
    pub const fn len(&self) -> usize {
        self.0.len() - 1
    }

    #[inline]
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl fmt::Debug for SizedText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.as_bytes().escape_ascii().fmt(f)
    }
}

const _: () = {
    assert!(size_of::<Option<HeapText>>() == size_of::<usize>());
    assert!(size_of::<Body>() == 32);
};

#[cfg(test)]
mod tests {
    use super::{HeapText, SHORT, SizedText};

    #[test]
    fn a_text_ends_at_its_first_nul() {
        assert_eq!(HeapText::copy_of(b"a\0b").to_bytes(), b"a");
        assert_eq!(HeapText::copy_of(b"\0b").to_bytes(), b"");
        assert_eq!(HeapText::concat(&[b"one\0", b"two"]).to_bytes(), b"one");
        let long = [&[b'x'; 50][..], b"\0", &[b'y'; 50]].concat();
        assert_eq!(HeapText::copy_of(&long).to_bytes(), [b'x'; 50]);
        let mut text = HeapText::copy_of(b"a");
        text.append(b"b\0c");
        text.append(b"d");
        assert_eq!(text.to_bytes(), b"abd");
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

    #[test]
    fn sized_text_preserves_embedded_nul_and_size_on_clone() {
        let text = SizedText::copy_of(b"ab\0cd");
        assert_eq!(text.len(), 5);
        assert_eq!(text.as_cstr().to_bytes(), b"ab");
        let cloned = text.clone();
        assert_eq!(cloned.len(), 5);
        assert_eq!(cloned.as_cstr().to_bytes(), b"ab");
        assert_eq!(cloned.as_bytes(), b"ab\0cd");
        assert!(SizedText::copy_cstr(c"").is_empty());
    }
}
