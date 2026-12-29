//! The numbers, positions and texts of an undo file.
use super::*;
use reovim_base::heap_text::c_string;
use std::{
    ffi::CString,
    fs::File,
    io::{BufReader, BufWriter, Read, Write},
};

pub const MAGIC: [u8; 9] = *b"Vim\x9fUnDo\xe5";
pub const VERSION: u16 = 3;
pub const HEADER_MAGIC: i32 = 0x5fd0;
pub const ENTRY_MAGIC: i32 = 0xf518;
pub const ENTRY_END_MAGIC: i32 = 0x3581;
pub const END_MAGIC: u64 = 0xe7aa;
/// Strings up to this length get their memory before they are read.
const STRING_CHUNK: usize = 1 << 20;

/// Fixed-width big-endian integer kinds matching Vim's `get4c`/`get2c`/`getc`/`get8ctime`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NumberWidth {
    U32,
    U16,
    U8,
    I64Time,
}

/// Encodes the lowest `len` (`1..=8`) big-endian bytes of `number` into a fixed buffer.
#[inline]
pub fn encode_be(number: u64, len: usize) -> ([u8; 8], usize) {
    assert!((1..=8).contains(&len));
    (number.to_be_bytes(), 8 - len)
}

/// Encodes a `Position` as three truncated big-endian 32-bit integers (12 bytes).
#[inline]
pub fn encode_position(pos: Position) -> [u8; 12] {
    let mut out = [0u8; 12];
    out[0..4].copy_from_slice(&(pos.line as u32).to_be_bytes());
    out[4..8].copy_from_slice(&(pos.col as u32).to_be_bytes());
    out[8..12].copy_from_slice(&(pos.extra as u32).to_be_bytes());
    out
}

/// Encodes a `Visual` state (start, end, mode, column) as 32 big-endian bytes.
#[inline]
pub fn encode_visual(visual: VisualArea) -> [u8; 32] {
    let mut out = [0u8; 32];
    out[0..12].copy_from_slice(&encode_position(visual.start));
    out[12..24].copy_from_slice(&encode_position(visual.end));
    out[24..28].copy_from_slice(&(visual.mode as u32).to_be_bytes());
    out[28..32].copy_from_slice(&(visual.column as u32).to_be_bytes());
    out
}

/// Clamps negative/EOF coordinates to zero, matching Vim's `unserialize_pos`.
#[inline]
pub fn clamp_position(line: i32, col: i32, extra: i32) -> Position {
    Position {
        line: line.max(0),
        col: col.max(0),
        extra: extra.max(0),
    }
}

/// An undo file that is written.
pub struct UndoWriter(BufWriter<File>);

impl UndoWriter {
    pub fn new(file: File) -> Self {
        Self(BufWriter::new(file))
    }

    /// Hands out what is still in memory; the file itself says whether that worked.
    pub fn flushed(&mut self) -> Option<&File> {
        self.0.flush().ok().map(|()| self.0.get_ref())
    }

    /// Writes `bytes`; false when that failed.
    #[inline]
    pub fn write_bytes(&mut self, bytes: &[u8]) -> bool {
        self.0.write_all(bytes).is_ok()
    }

    /// Writes the lowest `len` (`1..=8`) big-endian bytes of `number`.
    #[inline]
    pub fn write_number(&mut self, number: u64, len: usize) -> bool {
        let (buf, start) = encode_be(number, len);
        self.write_bytes(&buf[start..])
    }

    /// Writes a signed integer truncated to `len` (`1..=8`) big-endian bytes.
    #[inline]
    pub fn write_i64(&mut self, number: i64, len: usize) -> bool {
        self.write_number(number as u64, len)
    }

    /// Writes a header sequence number (0 for `None`, or a nonnegative `i32`) as 4 big-endian bytes.
    #[inline]
    pub fn write_header_sequence(&mut self, sequence: Option<i32>) -> bool {
        let value = match sequence {
            None => 0u64,
            Some(seq) => {
                assert!(seq >= 0);
                seq as u64
            }
        };
        self.write_number(value, 4)
    }

    /// Serializes a `Position` as 12 big-endian bytes.
    #[inline]
    pub fn serialize_position(&mut self, pos: Position) -> bool {
        self.write_bytes(&encode_position(pos))
    }

    /// Serializes a `Visual` state as 32 big-endian bytes.
    #[inline]
    pub fn serialize_visual(&mut self, visual: VisualArea) -> bool {
        self.write_bytes(&encode_visual(visual))
    }
}

/// An undo file that is read.
pub struct UndoReader {
    file: BufReader<File>,
    /// The text that was read last, for the next one to use its memory.
    text: Vec<u8>,
}

impl UndoReader {
    pub fn new(file: File) -> Self {
        Self {
            file: BufReader::new(file),
            text: Vec::new(),
        }
    }

    /// Reads a fixed-width big-endian integer from the stream, returning `-1` on EOF.
    #[inline]
    pub fn read_number(&mut self, width: NumberWidth) -> i64 {
        let len = match width {
            NumberWidth::U32 => 4,
            NumberWidth::U16 => 2,
            NumberWidth::U8 => 1,
            NumberWidth::I64Time => 8,
        };
        let mut bytes = [0; 8];
        if self.file.read_exact(&mut bytes[8 - len..]).is_err() {
            return -1;
        }
        let number = i64::from_be_bytes(bytes);
        match width {
            NumberWidth::U32 => i64::from(number as i32),
            _ => number,
        }
    }

    /// Convenience wrapper reading a fixed-width integer truncated to `i32`.
    #[inline]
    pub fn read_i32(&mut self, width: NumberWidth) -> i32 {
        self.read_number(width) as i32
    }

    /// Reads `buf.len()` bytes from the stream; on short read or error, zeros the entire buffer.
    #[inline]
    pub fn read_exact_or_zero(&mut self, buf: &mut [u8]) -> bool {
        let success = self.file.read_exact(buf).is_ok();
        if !success {
            buf.fill(0);
        }
        success
    }

    /// Reads a text of `len` bytes; `None` when the file does not have them.
    pub fn read_string(&mut self, len: usize) -> Option<CString> {
        let mut text = core::mem::take(&mut self.text);
        text.clear();
        let found = self.read_long(&mut text, len).then(|| c_string(&text));
        self.text = text;
        found
    }

    /// Reads `len` bytes into `text`, which grows only as far as the file has the bytes: a damaged
    /// length must not allocate and clear gigabytes.
    fn read_long(&mut self, text: &mut Vec<u8>, len: usize) -> bool {
        while text.len() < len {
            let have = text.len();
            text.resize(len.min(have + have.max(STRING_CHUNK)), 0);
            if !self.read_exact_or_zero(&mut text[have..]) {
                return false;
            }
        }
        true
    }

    /// Deserializes a `Position`, clamping negative/EOF coordinates to zero.
    #[inline]
    pub fn unserialize_position(&mut self) -> Position {
        let line = self.read_i32(NumberWidth::U32);
        let col = self.read_i32(NumberWidth::U32);
        let extra = self.read_i32(NumberWidth::U32);
        clamp_position(line, col, extra)
    }

    /// Deserializes a `Visual` state, preserving Native EOF/signed coordinate policies.
    #[inline]
    pub fn unserialize_visual(&mut self) -> VisualArea {
        let start = self.unserialize_position();
        let end = self.unserialize_position();
        let mode = self.read_i32(NumberWidth::U32);
        let column = self.read_i32(NumberWidth::U32);
        VisualArea {
            start,
            end,
            mode,
            column,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_be_slices_lowest_bytes() {
        let (buf, start) = encode_be(0x1234_5678, 4);
        assert_eq!(&buf[start..], &[0x12, 0x34, 0x56, 0x78]);
        let (buf, start) = encode_be(0x5fd0, 2);
        assert_eq!(&buf[start..], &[0x5f, 0xd0]);
        let (buf, start) = encode_be(4, 1);
        assert_eq!(&buf[start..], &[4]);
    }

    #[test]
    fn encode_position_and_visual_layout() {
        let p1 = Position {
            line: 10,
            col: 20,
            extra: 3,
        };
        assert_eq!(encode_position(p1), [0, 0, 0, 10, 0, 0, 0, 20, 0, 0, 0, 3]);
        let v = VisualArea {
            start: p1,
            end: Position {
                line: 11,
                col: 0,
                extra: 0,
            },
            mode: 0x16,
            column: -1,
        };
        let encoded = encode_visual(v);
        assert_eq!(&encoded[0..12], &encode_position(p1));
        assert_eq!(&encoded[12..24], &[0, 0, 0, 11, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(&encoded[24..28], &[0, 0, 0, 0x16]);
        assert_eq!(&encoded[28..32], &[0xff, 0xff, 0xff, 0xff]);
    }

    #[test]
    fn clamp_position_clamps_negatives_to_zero() {
        let p = clamp_position(-1, 5, -100);
        assert_eq!(p.line, 0);
        assert_eq!(p.col, 5);
        assert_eq!(p.extra, 0);
    }
}
