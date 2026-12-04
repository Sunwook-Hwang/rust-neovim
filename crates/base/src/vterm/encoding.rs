//! Character-set decoders, ported from libvterm `encoding.c`: UTF-8, US-ASCII
//! and the DEC Special Graphics line-drawing set.

const UNICODE_INVALID: u32 = 0xfffd;

/// `VTermEncodingType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EncodingType {
    Utf8,
    Single94,
}

/// One of the encodings libvterm knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Encoding {
    Utf8,
    UsAscii,
    DecDrawing,
}

/// `vterm_lookup_encoding`.
pub(crate) fn lookup_encoding(kind: EncodingType, designation: u8) -> Option<Encoding> {
    match (kind, designation) {
        (EncodingType::Utf8, b'u') => Some(Encoding::Utf8),
        (EncodingType::Single94, b'0') => Some(Encoding::DecDrawing),
        (EncodingType::Single94, b'B') => Some(Encoding::UsAscii),
        _ => None,
    }
}

/// UTF-8 decoder state that persists across writes (`struct UTF8DecoderData`).
#[derive(Clone, Copy, Debug, Default)]
struct Utf8State {
    /// Bytes still missing from the current codepoint.
    bytes_remaining: u32,
    /// Total length of the current codepoint, for overlong detection.
    bytes_total: u32,
    this_cp: u32,
}

/// An encoding plus its decoder state (`VTermEncodingInstance`).
#[derive(Clone, Copy, Debug)]
pub(crate) struct EncodingInstance {
    pub(crate) enc: Encoding,
    utf8: Utf8State,
}

impl EncodingInstance {
    /// Creates an instance and runs the encoding's `init`.
    pub(crate) fn new(enc: Encoding) -> Self {
        Self {
            enc,
            utf8: Utf8State::default(),
        }
    }

    /// True when the instance is UTF-8 with no incomplete multi-byte sequence pending.
    pub(crate) fn is_utf8_idle(&self) -> bool {
        self.enc == Encoding::Utf8 && self.utf8.bytes_remaining == 0
    }

    /// Decodes `bytes[*pos..]` into `cp`, stopping at a C0 control or DEL, or
    /// once `cp` holds `cplen` codepoints. Advances `*pos` past consumed bytes.
    ///
    /// Like the C, a UTF-8 step may append two codepoints (U+FFFD for an
    /// interrupted sequence, then the new character), so `cp` can end up with
    /// `cplen + 1` entries.
    pub(crate) fn decode(
        &mut self,
        cp: &mut Vec<u32>,
        cplen: usize,
        bytes: &[u8],
        pos: &mut usize,
    ) {
        match self.enc {
            Encoding::Utf8 => decode_utf8(&mut self.utf8, cp, cplen, bytes, pos),
            Encoding::UsAscii => decode_table(None, cp, cplen, bytes, pos),
            Encoding::DecDrawing => decode_table(Some(&DEC_DRAWING), cp, cplen, bytes, pos),
        }
    }
}

fn decode_utf8(
    data: &mut Utf8State,
    cp: &mut Vec<u32>,
    cplen: usize,
    bytes: &[u8],
    pos: &mut usize,
) {
    while *pos < bytes.len() && cp.len() < cplen {
        let c = bytes[*pos];

        if data.bytes_remaining == 0 && (0x20..0x7f).contains(&c) {
            // A run of printable ASCII outside a sequence decodes 1:1.
            let rest = &bytes[*pos..];
            let run = printable_ascii_len(&rest[..rest.len().min(cplen - cp.len())]);
            cp.extend(rest[..run].iter().map(|&b| u32::from(b)));
            *pos += run;
            continue;
        }

        if c < 0x20 || c == 0x7f {
            // C0, DEL
            return;
        } else if c < 0x7f {
            if data.bytes_remaining != 0 {
                cp.push(UNICODE_INVALID);
            }
            cp.push(u32::from(c));
            data.bytes_remaining = 0;
        } else if c < 0xc0 {
            if data.bytes_remaining == 0 {
                cp.push(UNICODE_INVALID);
                *pos += 1;
                continue;
            }

            data.this_cp = (data.this_cp << 6) | u32::from(c & 0x3f);
            data.bytes_remaining -= 1;

            if data.bytes_remaining == 0 {
                // Check for overlong sequences.
                let min = match data.bytes_total {
                    2 => 0x80,
                    3 => 0x800,
                    4 => 0x1_0000,
                    5 => 0x20_0000,
                    6 => 0x400_0000,
                    _ => 0,
                };
                if data.this_cp < min {
                    data.this_cp = UNICODE_INVALID;
                }
                // Now look for plain invalid ones.
                if (0xd800..=0xdfff).contains(&data.this_cp)
                    || data.this_cp == 0xfffe
                    || data.this_cp == 0xffff
                {
                    data.this_cp = UNICODE_INVALID;
                }
                cp.push(data.this_cp);
            }
        } else if c < 0xfe {
            if data.bytes_remaining != 0 {
                cp.push(UNICODE_INVALID);
            }
            let (mask, total) = match c {
                0xc0..=0xdf => (0x1f, 2),
                0xe0..=0xef => (0x0f, 3),
                0xf0..=0xf7 => (0x07, 4),
                0xf8..=0xfb => (0x03, 5),
                _ => (0x01, 6),
            };
            data.this_cp = u32::from(c & mask);
            data.bytes_total = total;
            data.bytes_remaining = total - 1;
        } else {
            cp.push(UNICODE_INVALID);
        }
        *pos += 1;
    }
}

const LANES_01: u64 = 0x0101_0101_0101_0101;
const LANES_80: u64 = 0x8080_8080_8080_8080;

/// Length of the leading run of printable ASCII (0x20..=0x7e) in `bytes`,
/// checking 8 bytes per step.
pub(crate) fn printable_ascii_len(bytes: &[u8]) -> usize {
    let (chunks, tail) = bytes.as_chunks::<8>();
    let mut n = 0;
    for &chunk in chunks {
        let x = u64::from_le_bytes(chunk);
        let low = x & !LANES_80;
        // Per byte, the high bit marks: a high byte, a low byte < 0x20, or 0x7f.
        // The adds stay inside each byte because `low` bytes are <= 0x7f.
        let below_space = !(low + 0x60 * LANES_01) & LANES_80;
        let del = (low + LANES_01) & LANES_80;
        let bad = (x & LANES_80) | below_space | del;
        if bad != 0 {
            return n + (bad.trailing_zeros() / 8) as usize;
        }
        n += 8;
    }
    n + tail
        .iter()
        .position(|&b| !(0x20..0x7f).contains(&b))
        .unwrap_or(tail.len())
}

/// US-ASCII (`table == None`) and the 94-character table sets. A run that
/// starts with a GR byte (high bit set) is decoded with the high bit stripped.
fn decode_table(
    table: Option<&[u32; 128]>,
    cp: &mut Vec<u32>,
    cplen: usize,
    bytes: &[u8],
    pos: &mut usize,
) {
    let is_gr = bytes.get(*pos).map_or(0, |b| b & 0x80);

    while *pos < bytes.len() && cp.len() < cplen {
        let c = bytes[*pos] ^ is_gr;

        if c < 0x20 || c == 0x7f || c >= 0x80 {
            return;
        }

        let mapped = table.map_or(0, |t| t[usize::from(c)]);
        cp.push(if mapped != 0 { mapped } else { u32::from(c) });
        *pos += 1;
    }
}

/// <https://en.wikipedia.org/wiki/DEC_Special_Graphics>
static DEC_DRAWING: [u32; 128] = {
    let mut t = [0u32; 128];
    let chars: [u32; 31] = [
        0x25c6, // 0x60 BLACK DIAMOND
        0x2592, // 0x61 MEDIUM SHADE (checkerboard)
        0x2409, // 0x62 SYMBOL FOR HORIZONTAL TAB
        0x240c, // 0x63 SYMBOL FOR FORM FEED
        0x240d, // 0x64 SYMBOL FOR CARRIAGE RETURN
        0x240a, // 0x65 SYMBOL FOR LINE FEED
        0x00b0, // 0x66 DEGREE SIGN
        0x00b1, // 0x67 PLUS-MINUS SIGN
        0x2424, // 0x68 SYMBOL FOR NEW LINE
        0x240b, // 0x69 SYMBOL FOR VERTICAL TAB
        0x2518, // 0x6a BOX DRAWINGS LIGHT UP AND LEFT
        0x2510, // 0x6b BOX DRAWINGS LIGHT DOWN AND LEFT
        0x250c, // 0x6c BOX DRAWINGS LIGHT DOWN AND RIGHT
        0x2514, // 0x6d BOX DRAWINGS LIGHT UP AND RIGHT
        0x253c, // 0x6e BOX DRAWINGS LIGHT VERTICAL AND HORIZONTAL
        0x23ba, // 0x6f HORIZONTAL SCAN LINE-1
        0x23bb, // 0x70 HORIZONTAL SCAN LINE-3
        0x2500, // 0x71 BOX DRAWINGS LIGHT HORIZONTAL
        0x23bc, // 0x72 HORIZONTAL SCAN LINE-7
        0x23bd, // 0x73 HORIZONTAL SCAN LINE-9
        0x251c, // 0x74 BOX DRAWINGS LIGHT VERTICAL AND RIGHT
        0x2524, // 0x75 BOX DRAWINGS LIGHT VERTICAL AND LEFT
        0x2534, // 0x76 BOX DRAWINGS LIGHT UP AND HORIZONTAL
        0x252c, // 0x77 BOX DRAWINGS LIGHT DOWN AND HORIZONTAL
        0x2502, // 0x78 BOX DRAWINGS LIGHT VERTICAL
        0x2a7d, // 0x79 LESS-THAN OR SLANTED EQUAL-TO
        0x2a7e, // 0x7a GREATER-THAN OR SLANTED EQUAL-TO
        0x03c0, // 0x7b GREEK SMALL LETTER PI
        0x2260, // 0x7c NOT EQUAL TO
        0x00a3, // 0x7d POUND SIGN
        0x00b7, // 0x7e MIDDLE DOT
    ];
    let mut i = 0;
    while i < chars.len() {
        t[0x60 + i] = chars[i];
        i += 1;
    }
    t
};

#[cfg(test)]
mod tests {
    use super::*;

    fn naive_len(bytes: &[u8]) -> usize {
        bytes
            .iter()
            .position(|&b| !(0x20..0x7f).contains(&b))
            .unwrap_or(bytes.len())
    }

    #[test]
    fn printable_ascii_len_matches_bytewise_scan() {
        // Every byte value at every offset of a 20-byte printable run, so each
        // lane of both chunks and the tail is checked.
        let base: Vec<u8> = (0..20).map(|i| b'a' + (i % 26) as u8).collect();
        assert_eq!(printable_ascii_len(&base), 20);
        for at in 0..base.len() {
            for b in 0..=255u8 {
                let mut buf = base.clone();
                buf[at] = b;
                assert_eq!(
                    printable_ascii_len(&buf),
                    naive_len(&buf),
                    "byte {b:#x} at {at}"
                );
            }
        }
        assert_eq!(printable_ascii_len(b""), 0);
    }

    fn decode_bytewise(state: &mut Utf8State, cplen: usize, bytes: &[u8]) -> (Vec<u32>, usize) {
        // The decoder minus the ASCII-run fast path: one byte per step.
        let mut cp = Vec::new();
        let mut pos = 0;
        while pos < bytes.len() && cp.len() < cplen {
            let limit = cp.len() + 1;
            decode_utf8(state, &mut cp, limit, &bytes[..=pos], &mut pos);
            if pos < bytes.len() && (bytes[pos] < 0x20 || bytes[pos] == 0x7f) {
                break;
            }
        }
        (cp, pos)
    }

    #[test]
    fn utf8_ascii_run_matches_bytewise_decode() {
        let input = "ab\u{d55c}cdefghijk\u{1f600}lmnopqrs\x1bt".as_bytes();
        let cut = [&input[..3], &input[3..]]; // splits the Hangul sequence
        for cplen in [1, 2, 7, 64] {
            let (mut fast, mut slow) = (Utf8State::default(), Utf8State::default());
            for part in cut {
                let (mut cp, mut pos) = (Vec::new(), 0);
                decode_utf8(&mut fast, &mut cp, cplen, part, &mut pos);
                assert_eq!(
                    (cp, pos),
                    decode_bytewise(&mut slow, cplen, part),
                    "cplen {cplen}"
                );
            }
        }
    }
}
