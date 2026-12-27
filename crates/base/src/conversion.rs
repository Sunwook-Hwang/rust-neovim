//! Text in another encoding: `vimconv_T` of mbyte.c, and the iconv() descriptor that it may own.
use crate::{
    cells::{char_cells, utf_first_cells},
    encoding::{self, ENC_LATIN1, ENC_LATIN9, ENC_UNICODE},
    errno::current_errno,
    libc_ext::{iconv, iconv_close, iconv_open},
    mbyte::cluster_len,
    text_unicode::ascii_run_bytes,
    utf8::{byte_length_slice, decode_with_length_slice, lead_length},
};
use std::{
    cell::Cell,
    ffi::{CString, c_void},
    ptr,
};

const E2BIG: i32 = 7;
const EINVAL: i32 = 22;
#[cfg(target_os = "macos")]
const EILSEQ: i32 = 92;
#[cfg(target_os = "linux")]
const EILSEQ: i32 = 84;
#[cfg(windows)]
const EILSEQ: i32 = 42;

/// Why iconv() stopped before the end of the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    /// There is no more room for the result.
    Full,
    /// The text ends in the middle of a character.
    Incomplete,
    /// The bytes that come next are no character of the encoding.
    Illegal,
    Other,
}

/// What one call of iconv() did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    /// How many bytes of the text it read.
    pub read: usize,
    /// How many bytes of the result it wrote.
    pub written: usize,
    pub stop: Option<Stop>,
}

/// A descriptor of iconv(), closed when it is dropped.
#[derive(Debug)]
pub struct Iconv(ptr::NonNull<c_void>);

thread_local! {
    /// Whether iconv() is known to work here. `None` before the first descriptor.
    static WORKS: Cell<Option<bool>> = const { Cell::new(None) };
}

impl Iconv {
    /// `my_iconv_open()`: a converter to the encoding `to`. `None` when the system has none.
    pub fn open(to: &[u8], from: &[u8]) -> Option<Self> {
        if WORKS.get() == Some(false) {
            return None;
        }
        let to = CString::new(encoding::without_kind(to)).ok()?;
        let from = CString::new(encoding::without_kind(from)).ok()?;
        // SAFETY: Both names end in a NUL.
        let descriptor = unsafe { iconv_open(to.as_ptr().cast(), from.as_ptr().cast()) };
        if descriptor.addr() == usize::MAX {
            return None;
        }
        let opened = Self(ptr::NonNull::new(descriptor)?);
        if WORKS.get().is_none() {
            // The iconv() of an old system clears the place of the result here and then does not
            // write anything.
            let (_, lost) = opened.call(None, &mut [0; 400]);
            WORKS.set(Some(!lost));
            if lost {
                return None;
            }
        }
        Some(opened)
    }

    /// Converts from the start of `text` into `result`, until one of them ends.
    pub fn step(&self, text: &[u8], result: &mut [u8]) -> Step {
        self.call(Some(text), result).0
    }

    /// Ends the text: writes what brings the result back to its first shift state.
    pub fn finish(&self, result: &mut [u8]) -> Step {
        self.call(None, result).0
    }

    /// The step, and whether iconv() lost the place of the result.
    fn call(&self, text: Option<&[u8]>, result: &mut [u8]) -> (Step, bool) {
        let mut left = text.map_or(0, <[u8]>::len);
        let mut room = result.len();
        let mut from = text.map_or(ptr::null(), <[u8]>::as_ptr);
        let mut to = result.as_mut_ptr();
        let (from_place, left_place) = if text.is_some() {
            (&raw mut from, &raw mut left)
        } else {
            (ptr::null_mut(), ptr::null_mut())
        };
        // SAFETY: The descriptor is open, and iconv() reads `left` bytes at `from` and writes
        // `room` bytes at `to` at most, which are the lengths of the slices.
        let done = unsafe { iconv(self.0.as_ptr(), from_place, left_place, &mut to, &mut room) };
        let stop = (done == usize::MAX).then(|| match current_errno() {
            E2BIG => Stop::Full,
            EINVAL => Stop::Incomplete,
            EILSEQ => Stop::Illegal,
            _ => Stop::Other,
        });
        let step = Step {
            read: text.map_or(0, |text| text.len() - left),
            written: result.len() - room,
            stop,
        };
        (step, to.is_null())
    }
}

impl Drop for Iconv {
    fn drop(&mut self) {
        // SAFETY: The descriptor is open, and nothing uses it after this.
        unsafe { iconv_close(self.0.as_ptr()) };
    }
}

/// How the text of one encoding becomes text of another.
#[derive(Debug, Default)]
pub enum Conversion {
    /// The text stays as it is.
    #[default]
    None,
    Latin1ToUtf8,
    Latin9ToUtf8,
    Utf8ToLatin1,
    Utf8ToLatin9,
    Iconv(Iconv),
}

impl Conversion {
    /// `convert_setup()`: the way between two encodings that have canonical names. Text in any
    /// Unicode encoding is UTF-8 inside of the editor. `None` when there is no way; an empty name,
    /// or twice the same one, needs no conversion.
    pub fn new(from: &[u8], to: &[u8]) -> Option<Self> {
        Self::between(from, to, |props| props & ENC_UNICODE != 0)
    }

    /// `convert_setup_ext()` for text outside of the editor, where UTF-16 and UCS-4 are not UTF-8.
    pub fn of_bytes(from: &[u8], to: &[u8]) -> Option<Self> {
        Self::between(from, to, |props| props == ENC_UNICODE)
    }

    fn between(from: &[u8], to: &[u8], is_utf8: impl Fn(i32) -> bool) -> Option<Self> {
        if from.is_empty() || to.is_empty() || from == to {
            return Some(Self::None);
        }
        let (from_props, to_props) = (encoding::props(from), encoding::props(to));
        let (from_utf8, to_utf8) = (is_utf8(from_props), is_utf8(to_props));
        if from_props & ENC_LATIN1 != 0 && to_utf8 {
            Some(Self::Latin1ToUtf8)
        } else if from_props & ENC_LATIN9 != 0 && to_utf8 {
            Some(Self::Latin9ToUtf8)
        } else if from_utf8 && to_props & ENC_LATIN1 != 0 {
            Some(Self::Utf8ToLatin1)
        } else if from_utf8 && to_props & ENC_LATIN9 != 0 {
            Some(Self::Utf8ToLatin9)
        } else {
            let to = if to_utf8 { b"utf-8" } else { to };
            let from = if from_utf8 { b"utf-8" } else { from };
            Iconv::open(to, from).map(Self::Iconv)
        }
    }

    pub fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }

    /// `string_convert()`: `text` in the other encoding. A character that the encoding does not
    /// have becomes a mark. `None` for a text that is not converted, or not in its encoding.
    pub fn convert(&self, text: &[u8]) -> Option<Vec<u8>> {
        self.converted(text, false)
    }

    /// The same, but `None` also for a text with a character that the encoding does not have
    /// (`vc_fail`).
    pub fn convert_exactly(&self, text: &[u8]) -> Option<Vec<u8>> {
        self.converted(text, true)
    }

    fn converted(&self, text: &[u8], exactly: bool) -> Option<Vec<u8>> {
        if text.is_empty() {
            return Some(Vec::new());
        }
        match self {
            Self::None => None,
            Self::Latin1ToUtf8 => Some(single_byte_to_utf8(text, i32::from)),
            Self::Latin9ToUtf8 => Some(single_byte_to_utf8(text, latin9_to_unicode)),
            Self::Utf8ToLatin1 => utf8_to_single_byte(text, |c| c, exactly),
            Self::Utf8ToLatin9 => utf8_to_single_byte(text, unicode_to_latin9, exactly),
            Self::Iconv(iconv) => converted_by_iconv(iconv, text, exactly),
        }
    }
}

/// The character of a byte of ISO-8859-15.
fn latin9_to_unicode(byte: u8) -> i32 {
    match byte {
        0xa4 => 0x20ac,
        0xa6 => 0x160,
        0xa8 => 0x161,
        0xb4 => 0x17d,
        0xb8 => 0x17e,
        0xbc => 0x152,
        0xbd => 0x153,
        0xbe => 0x178,
        _ => i32::from(byte),
    }
}

/// The byte of a character in ISO-8859-15, and more than a byte for a character of latin1 that
/// ISO-8859-15 does not have.
fn unicode_to_latin9(c: i32) -> i32 {
    match c {
        0x20ac => 0xa4,
        0x160 => 0xa6,
        0x161 => 0xa8,
        0x17d => 0xb4,
        0x17e => 0xb8,
        0x152 => 0xbc,
        0x153 => 0xbd,
        0x178 => 0xbe,
        0xa4 | 0xa6 | 0xa8 | 0xb4 | 0xb8 | 0xbc | 0xbd | 0xbe => 0x100,
        _ => c,
    }
}

fn single_byte_to_utf8(text: &[u8], character: impl Fn(u8) -> i32) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut rest = text;
    while let Some((&byte, behind)) = rest.split_first() {
        if byte.is_ascii() {
            let (run, behind) = rest.split_at(ascii_run_bytes(rest));
            out.extend_from_slice(run);
            rest = behind;
            continue;
        }
        rest = behind;
        if let Some(character) = char::from_u32(character(byte) as u32) {
            out.extend_from_slice(character.encode_utf8(&mut [0; 4]).as_bytes());
        }
    }
    out
}

fn utf8_to_single_byte(
    text: &[u8],
    byte_of: impl Fn(i32) -> i32,
    exactly: bool,
) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len());
    let mut rest = text;
    while let Some(&first) = rest.first() {
        if first.is_ascii() {
            let (run, behind) = rest.split_at(ascii_run_bytes(rest));
            out.extend_from_slice(run);
            rest = behind;
            continue;
        }
        let len = byte_length_slice(rest);
        if len == 1 {
            // A byte that starts no character ends it all; another one stands for itself.
            if lead_length(first) == 1 {
                return None;
            }
            out.push(first);
        } else {
            // Not only Unicode scalars: a surrogate, an overlong form and a 5 or 6 byte form are
            // characters here, and a sequence cut off by the end stands for its lead byte.
            let c = byte_of(decode_with_length_slice(rest).1);
            if !crate::grapheme::utf_iscomposing_legacy(c) {
                if let Ok(byte) = u8::try_from(c) {
                    out.push(byte);
                } else if exactly {
                    return None;
                } else {
                    out.push(0xbf);
                    if char_cells(c) > 1 {
                        out.push(b'?');
                    }
                }
            }
        }
        rest = &rest[len.min(rest.len())..];
    }
    Some(out)
}

/// `iconv_string()`.
fn converted_by_iconv(iconv: &Iconv, text: &[u8], exactly: bool) -> Option<Vec<u8>> {
    let mut rest = text;
    let mut out = Vec::new();
    let mut done = 0;
    let mut full = false;
    loop {
        // Two bytes stay free for the marks of a character that cannot be converted.
        if full || out.len() < done + 4 {
            out.resize(out.len() + rest.len() * 2 + 40, 0);
        }
        let end = out.len() - 2;
        let step = iconv.step(rest, &mut out[done..end]);
        rest = &rest[step.read..];
        done += step.written;
        match step.stop {
            None => break,
            Some(Stop::Illegal | Stop::Incomplete) if !exactly => {
                out[done] = b'?';
                done += 1;
                if utf_first_cells(rest) > 1 {
                    out[done] = b'?';
                    done += 1;
                }
                // The length is 0 at a NUL.
                rest = &rest[cluster_len(rest).max(1).min(rest.len())..];
            }
            Some(Stop::Full) => {}
            Some(_) => return None,
        }
        full = step.stop == Some(Stop::Full);
    }
    out.truncate(done);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn way(from: &[u8], to: &[u8]) -> Conversion {
        Conversion::new(from, to).expect("a conversion")
    }

    #[test]
    fn the_way_comes_from_the_names() {
        assert!(matches!(way(b"latin1", b"utf-8"), Conversion::Latin1ToUtf8));
        assert!(matches!(
            way(b"iso-8859-15", b"utf-8"),
            Conversion::Latin9ToUtf8
        ));
        assert!(matches!(way(b"utf-8", b"latin1"), Conversion::Utf8ToLatin1));
        assert!(matches!(
            way(b"utf-8", b"iso-8859-15"),
            Conversion::Utf8ToLatin9
        ));
        assert!(way(b"", b"utf-8").is_none());
        assert!(way(b"utf-8", b"").is_none());
        assert!(way(b"cp932", b"cp932").is_none());
        // Text in UTF-16 is UTF-8 inside of the editor, but not outside of it.
        assert!(matches!(
            way(b"latin1", b"utf-16"),
            Conversion::Latin1ToUtf8
        ));
        assert!(!matches!(
            Conversion::of_bytes(b"latin1", b"utf-16"),
            Some(Conversion::Latin1ToUtf8)
        ));
        assert!(Conversion::new(b"utf-8", b"no-such-encoding").is_none());
    }

    #[test]
    fn single_byte_encodings_and_utf8() {
        let latin9 = "\u{20ac}\u{160}\u{161}\u{17d}\u{17e}\u{152}\u{153}\u{178}";
        let bytes = b"\xa4\xa6\xa8\xb4\xb8\xbc\xbd\xbe";
        assert_eq!(
            way(b"iso-8859-15", b"utf-8").convert(bytes),
            Some(latin9.into())
        );
        assert_eq!(
            way(b"utf-8", b"iso-8859-15").convert(latin9.as_bytes()),
            Some(bytes.to_vec())
        );
        assert_eq!(
            way(b"latin1", b"utf-8").convert(b"abc\xa4"),
            Some("abc\u{a4}".into())
        );
        assert_eq!(Conversion::None.convert(b""), Some(Vec::new()));
        assert_eq!(Conversion::None.convert(b"a"), None);
    }

    #[test]
    fn characters_without_a_byte_become_marks_or_fail() {
        let latin1 = way(b"utf-8", b"latin1");
        let mark = |text: &str| latin1.convert(text.as_bytes());
        assert_eq!(mark("a\0\u{e9}"), Some(b"a\0\xe9".to_vec()));
        // A composing character is left out, and a wide one counts two marks.
        assert_eq!(mark("e\u{301}x"), Some(b"ex".to_vec()));
        assert_eq!(mark("\u{d55c}"), Some(b"\xbf?".to_vec()));
        assert_eq!(latin1.convert_exactly("\u{d55c}".as_bytes()), None);
        assert_eq!(
            latin1.convert_exactly("\u{e9}".as_bytes()),
            Some(vec![0xe9])
        );
        // A character that the end cuts off, or that a wrong byte ends, stands for its first byte.
        assert_eq!(latin1.convert(b"ok\xe2\x82"), Some(b"ok\xe2".to_vec()));
        assert_eq!(latin1.convert(b"ok\xe2x"), Some(b"ok\xe2x".to_vec()));
        assert_eq!(latin1.convert(b"ok\xff"), None);
        assert_eq!(latin1.convert(b"ok\x80"), None);
    }

    #[test]
    fn iconv_goes_over_what_it_cannot_convert() {
        let wide = way(b"euc-jp", b"utf-8");
        assert!(matches!(wide, Conversion::Iconv(_)));
        assert_eq!(wide.convert(b"a\xa4\xa2b"), Some("a\u{3042}b".into()));
        // The end cuts the second character off.
        assert_eq!(wide.convert(b"\xa4\xa2\xa4"), Some("\u{3042}??".into()));
        assert_eq!(wide.convert_exactly(b"\xa4\xa2\xa4"), None);
        // The result needs more room than the first guess.
        let long = b"\xa4\xa2".repeat(3000);
        assert_eq!(
            wide.convert(&long).map(|text| text.len()),
            Some("\u{3042}".len() * 3000)
        );
    }

    #[test]
    fn a_step_tells_why_it_stopped() {
        let iconv = Iconv::open(b"utf-8", b"euc-jp").expect("euc-jp");
        let mut result = [0; 4];
        let step = iconv.step(b"\xa4\xa2\xa4\xa2", &mut result);
        assert_eq!(
            (step.read, step.written, step.stop),
            (2, 3, Some(Stop::Full))
        );
        let step = iconv.step(b"a\xa4", &mut result);
        assert_eq!(
            (step.read, step.written, step.stop),
            (1, 1, Some(Stop::Incomplete))
        );
        assert_eq!(iconv.finish(&mut result).written, 0);
    }
}
