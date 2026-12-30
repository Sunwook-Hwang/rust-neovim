//! The text of a buffer or of a file, as the lines that the buffer has or would have.
#![forbid(unsafe_code)]

use crate::text_view::BufferSnapshot;
use reovim_base::text::FileFormat;

/// What belongs to the text of a file besides its lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Facts {
    /// A line break is behind the last line.
    pub ends_with_newline: bool,
    pub has_bom: bool,
    /// The file has no byte. The buffer has an empty line then, as for a file with one line break.
    pub is_empty: bool,
}

/// Lines with a NL for each NUL, as in a buffer.
pub struct OwnedText {
    bytes: Vec<u8>,
    /// Where each line starts and how long it is.
    lines: Vec<(u32, u32)>,
    facts: Facts,
}

pub enum Text {
    Snapshot(BufferSnapshot, Facts),
    Owned(OwnedText),
}

const _: () = {
    const fn is_for_threads<T: Send + Sync>() {}
    is_for_threads::<Text>();
};

impl Text {
    /// The number of lines: at least one.
    pub fn count(&self) -> usize {
        match self {
            Self::Snapshot(snapshot, _) => snapshot.line_count().unsigned_abs() as usize,
            Self::Owned(text) => text.lines.len(),
        }
    }

    /// Line `at`, counted from 0. Empty when there is no such line.
    pub fn line(&self, at: usize) -> &[u8] {
        match self {
            Self::Snapshot(snapshot, _) => i32::try_from(at + 1)
                .ok()
                .and_then(|n| snapshot.line(n))
                .unwrap_or_default(),
            Self::Owned(text) => text.lines.get(at).map_or(&[], |&(start, len)| {
                &text.bytes[start as usize..][..len as usize]
            }),
        }
    }

    pub fn facts(&self) -> Facts {
        match self {
            Self::Snapshot(_, facts) => *facts,
            Self::Owned(text) => text.facts,
        }
    }

    pub fn lines(&self) -> impl Iterator<Item = &[u8]> {
        (0..self.count()).map(|at| self.line(at))
    }

    pub fn is_same(&self, other: &Self) -> bool {
        self.facts() == other.facts()
            && self.count() == other.count()
            && self.lines().eq(other.lines())
    }

    /// Where the texts part, for the log. The text itself is not told: it can be a secret.
    pub fn difference(&self, other: &Self) -> Option<String> {
        if self.facts() != other.facts() {
            return Some(format!("{:?} and {:?}", self.facts(), other.facts()));
        }
        let at = (0..self.count().max(other.count())).find(|&at| {
            at >= self.count() || at >= other.count() || self.line(at) != other.line(at)
        })?;
        let (own, others) = (self.line(at), other.line(at));
        let column = own.iter().zip(others).take_while(|(a, b)| a == b).count();
        Some(format!(
            "line {} of {} and {}, from byte {column} on, {} and {} bytes long",
            at + 1,
            self.count(),
            other.count(),
            own.len(),
            others.len(),
        ))
    }

    fn is_utf8(&self) -> bool {
        self.lines().all(|line| std::str::from_utf8(line).is_ok())
    }
}

impl OwnedText {
    pub fn from_lines<L: AsRef<[u8]>>(lines: impl IntoIterator<Item = L>, facts: Facts) -> Self {
        let mut text = Self {
            bytes: Vec::new(),
            lines: Vec::new(),
            facts,
        };
        for line in lines {
            text.push(line.as_ref());
        }
        if text.lines.is_empty() {
            text.push(b"");
        }
        text
    }

    fn push(&mut self, line: &[u8]) {
        let start = self.bytes.len();
        self.bytes.extend_from_slice(line);
        self.lines.push((offset(start), offset(line.len())));
    }
}

/// Texts are at most [`super::look::MAX_BYTES`] long.
fn offset(at: usize) -> u32 {
    u32::try_from(at).expect("a text below 4 GiB")
}

/// How the buffer read its file.
#[derive(Clone, Debug)]
pub struct Reading {
    pub format: FileFormat,
    pub encoding: Encoding,
    pub is_binary: bool,
    /// 'fileformats' has both `unix` and `dos`: a file with other line endings is read with these.
    pub detects_format: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    Utf8,
    /// UTF-16, UTF-32 and their kin.
    Wide,
    Other,
}

/// What the bytes of a file are for a buffer that was read with a certain [`Reading`].
pub enum Decoded {
    Lines(OwnedText),
    /// The bytes end inside a character: the rest is probably still to come.
    Cut,
    /// The reader of the editor has to turn the bytes into lines.
    Reader,
    /// Another encoding or other line endings than before: the file is to be read as if it were opened now.
    OtherFormat,
    /// To be read by the editor, as always: a binary file.
    Whole,
}

const BOM: &[u8] = b"\xef\xbb\xbf";

/// `before` is the text that the buffer and the file last had in common.
pub fn decode(mut bytes: Vec<u8>, reading: &Reading, before: Option<&Text>) -> Decoded {
    if reading.is_binary {
        return Decoded::Whole;
    }
    let as_utf8 = std::str::from_utf8(&bytes);
    if reading.encoding != Encoding::Utf8 {
        // Many tools write UTF-8 whatever the file had.
        let became_utf8 = as_utf8.is_ok()
            && !bytes.is_empty()
            && !bytes.contains(&0)
            && (reading.encoding == Encoding::Wide || !bytes.is_ascii());
        return if became_utf8 {
            Decoded::OtherFormat
        } else {
            Decoded::Reader
        };
    }
    // A buffer that has such bytes already was asked to keep them.
    if let Err(error) = as_utf8
        && before.is_none_or(Text::is_utf8)
    {
        return if error.error_len().is_none() {
            Decoded::Cut
        } else {
            Decoded::OtherFormat
        };
    }
    let breaks = memchr::memchr_iter(b'\n', &bytes).count();
    let crlf = memchr::memmem::find_iter(&bytes, b"\r\n").count();
    match reading.format {
        // A lone CR inside or CTRL-Z at the end: rare enough for the reader.
        FileFormat::Mac => return Decoded::Reader,
        FileFormat::Dos => {
            if bytes.last() == Some(&26) {
                return Decoded::Reader;
            }
            if breaks > 0 && crlf == 0 && reading.detects_format {
                return Decoded::OtherFormat;
            }
        }
        FileFormat::Unix => {
            let was_dos = before.is_some_and(|text| text.line(0).ends_with(b"\r"));
            if breaks > 0 && crlf == breaks && !was_dos && reading.detects_format {
                return Decoded::OtherFormat;
            }
        }
    }
    let has_bom = bytes.starts_with(BOM);
    let mut start = if has_bom { BOM.len() } else { 0 };
    let is_empty = start == bytes.len();
    let is_dos = reading.format == FileFormat::Dos;
    let mut lines = Vec::with_capacity(breaks + 1);
    for end in memchr::memchr_iter(b'\n', &bytes) {
        let cr = is_dos && end > start && bytes[end - 1] == b'\r';
        lines.push((offset(start), offset(end - usize::from(cr) - start)));
        start = end + 1;
    }
    let ends_with_newline = start == bytes.len();
    if !ends_with_newline || lines.is_empty() {
        lines.push((offset(start), offset(bytes.len() - start)));
    }
    for nul in bytes.iter_mut().filter(|byte| **byte == 0) {
        *nul = b'\n';
    }
    Decoded::Lines(OwnedText {
        bytes,
        lines,
        facts: Facts {
            ends_with_newline,
            has_bom,
            is_empty,
        },
    })
}
