//! Decode one readfile input block and preserve incomplete code units across reads.
use crate::fileio_read_block::Block;
use reovim_base::conversion::{Iconv, Stop};
use reovim_base::mbyte::{char_value, head_off};
use reovim_base::typed_refs::buf;
use reovim_base::{
    grapheme::reovim_utf_byte2len,
    unicode::char2bytes_slice,
    utf8::{byte_length_slice, skip_valid_utf8},
};

const LATIN1: i32 = 1;
const UTF8: i32 = 2;
const UCS2: i32 = 4;
const UCS4: i32 = 8;
const UTF16: i32 = 16;
const LITTLE: i32 = 0x80;

const KEEP: i32 = -1;
const DROP: i32 = -2;

fn count_line_number(before: i32, bytes: &[u8], current: i32) -> i32 {
    let newlines = memchr::memchr_iter(b'\n', bytes).count() as i32;
    current - before + 1 + newlines
}

#[inline]
fn decode_u16(pair: [u8; 2], little: bool) -> u16 {
    if little {
        u16::from_le_bytes(pair)
    } else {
        u16::from_be_bytes(pair)
    }
}

#[inline]
fn decode_u32(bytes: [u8; 4], little: bool) -> u32 {
    if little {
        u32::from_le_bytes(bytes)
    } else {
        u32::from_be_bytes(bytes)
    }
}

/// Decodes one UTF-16 or UCS-2 code point backwards from `data[..*end]`, updating `*end`
/// and returning `(codepoint, is_invalid)`.
fn decode_utf16_or_ucs2_back(
    data: &[u8],
    end: &mut usize,
    is_utf16: bool,
    little: bool,
) -> (u32, bool) {
    *end -= 2;
    let low = decode_u16([data[*end], data[*end + 1]], little);
    if is_utf16 && (0xdc00..=0xdfff).contains(&low) {
        if *end < 2 {
            // Kept as half of a pair, like a low word behind any other word.
            (0x10000 + (u32::from(low) & 0x3ff), true)
        } else {
            *end -= 2;
            let high = decode_u16([data[*end], data[*end + 1]], little);
            let invalid = !(0xd800..=0xdbff).contains(&high);
            let cp = 0x10000 + ((u32::from(high) & 0x3ff) << 10) + (u32::from(low) & 0x3ff);
            (cp, invalid)
        }
    } else {
        (u32::from(low), false)
    }
}

/// Decodes one UCS-4 code point backwards from `data[..*end]`, clamping values above `i32::MAX` to U+FFFD.
fn decode_ucs4_back(data: &[u8], end: &mut usize, little: bool) -> u32 {
    *end -= 4;
    let value = decode_u32(
        [data[*end], data[*end + 1], data[*end + 2], data[*end + 3]],
        little,
    );
    if value > i32::MAX as u32 {
        0xfffd
    } else {
        value
    }
}

/// Applies the `bad` byte replacement/drop policy at `rem[0]`, returning `(advance_bytes, shrink_bytes)`.
#[inline]
fn apply_bad_byte(rem: &mut [u8], bad: i32) -> (usize, usize) {
    if bad == DROP {
        rem.copy_within(1.., 0);
        (0, 1)
    } else {
        if bad != KEEP {
            rem[0] = bad as u8;
        }
        (1, 0)
    }
}

/// Computes the byte length of the complete leading code-unit prefix in `data`,
/// leaving any trailing incomplete sequence to be carried into the next read.
fn complete_prefix_len(data: &[u8], flags: i32, utf8_byte_len: impl Fn(u8) -> usize) -> usize {
    let size = data.len();
    if size == 0 {
        return 0;
    }
    let little = flags & LITTLE != 0;
    match flags {
        LATIN1 => size,
        UTF8 => {
            let mut index = size - 1;
            while index > 0 && data[index] & 0xc0 == 0x80 {
                index -= 1;
            }
            if utf8_byte_len(data[index]) > size - index {
                index
            } else {
                size
            }
        }
        _ if flags & (UCS2 | UTF16) != 0 => {
            let aligned = size & !1;
            if flags & UTF16 != 0
                && aligned >= 2
                && (0xd800..=0xdbff)
                    .contains(&decode_u16([data[aligned - 2], data[aligned - 1]], little))
            {
                aligned - 2
            } else {
                aligned
            }
        }
        _ => size & !3,
    }
}

struct Decoder {
    lines_before: i32,
    current_line_count: i32,
    retry: bool,
    bad: i32,
}

impl Decoder {
    fn line_in(&self, bytes: &[u8]) -> i32 {
        count_line_number(self.lines_before, bytes, self.current_line_count)
    }

    fn with_iconv(&self, block: &mut Block, iconv: &Iconv) -> bool {
        // The text lies in front of the room for the result.
        let mut input = block.cursor;
        let result = block.cursor + block.size as usize;
        let mut output = result;
        let mut room = block.capacity - block.size as usize;
        loop {
            let (text, target) = block.text.split_at_mut(result);
            let at = output - result;
            let step = iconv.step(&text[input..], &mut target[at..at + room]);
            input += step.read;
            output += step.written;
            room -= step.written;
            let left = result - input;
            if matches!(step.stop, None | Some(Stop::Incomplete)) && left <= block.carry.len() {
                break;
            }
            if self.retry {
                return true;
            }
            if block.conv_error == 0 {
                block.conv_error = self.line_in(&block.text[result..output]);
            }
            if left == 0 {
                break;
            }
            if self.bad != DROP {
                if room == 0 {
                    // A platform converter can fill the reserved output area before an
                    // invalid byte. Preserve the previous line, unread input and output.
                    room = left.max(64);
                    block.grow_to(output + room + 1);
                }
                block.text[output] = if self.bad == KEEP {
                    block.text[input]
                } else {
                    self.bad as u8
                };
                output += 1;
                room -= 1;
            }
            input += 1;
        }
        block.carry_len = result - input;
        block.carry[..block.carry_len].copy_from_slice(&block.text[input..result]);
        block.size = (output - result) as isize;
        block.join_rest(result);
        false
    }

    fn unicode(&self, block: &mut Block, flags: i32) -> bool {
        let size = block.size as usize;
        let little = flags & LITTLE != 0;
        // The characters are read from the back and written to the end of the room, so that none is
        // overwritten before it is read.
        let limit = block.capacity;
        let text = &mut block.text[block.cursor..block.cursor + limit];
        let mut end = complete_prefix_len(&text[..size], flags, |b| {
            reovim_utf_byte2len(i32::from(b)) as usize
        });
        if end < size {
            block.carry_len = size - end;
            block.carry[..size - end].copy_from_slice(&text[end..size]);
        }
        let mut dest = limit;
        while end > 0 {
            let mut invalid = false;
            let mut code = if flags & LATIN1 != 0 {
                end -= 1;
                u32::from(text[end])
            } else if flags & (UTF16 | UCS2) != 0 {
                let (cp, inv) =
                    decode_utf16_or_ucs2_back(&text[..size], &mut end, flags & UTF16 != 0, little);
                invalid = inv;
                cp
            } else if flags & UCS4 != 0 {
                decode_ucs4_back(&text[..size], &mut end, little)
            } else {
                end -= 1;
                if text[end] < 0x80 {
                    u32::from(text[end])
                } else {
                    let head = head_off(&text[..size], end);
                    end -= head;
                    invalid = head == 0;
                    char_value(&text[end..size]) as u32
                }
            };
            if invalid {
                if self.retry {
                    return true;
                }
                if block.conv_error == 0 {
                    block.conv_error = self.line_in(&text[..end]);
                }
                if self.bad == DROP {
                    continue;
                }
                if self.bad != KEEP {
                    code = self.bad as u32;
                }
            }
            let mut encoded = [0u8; 6];
            let n = char2bytes_slice(code as i32, &mut encoded);
            dest -= n;
            text[dest..dest + n].copy_from_slice(&encoded[..n]);
        }
        block.size = (limit - dest) as isize;
        block.join_rest(block.cursor + dest);
        false
    }

    fn validate_slice(
        &self,
        bytes: &mut [u8],
        block: &mut Block,
        converted: bool,
        filesize: i64,
    ) -> bool {
        let mut active_len = bytes.len();
        let mut pos = 0usize;
        let mut incomplete = false;
        loop {
            pos += skip_valid_utf8(&bytes[pos..active_len]);
            let left = active_len - pos;
            if left == 0 {
                break;
            }
            let len = byte_length_slice(&bytes[pos..active_len]);
            if len > left && !incomplete {
                incomplete = pos > 0 || filesize > 0;
                if pos > 0 {
                    block.carry_len = left;
                    block.carry[..left].copy_from_slice(&bytes[pos..active_len]);
                    block.size -= left as isize;
                    break;
                }
            }
            if len > 1 && len <= left {
                pos += len;
                continue;
            }
            if self.retry && !incomplete {
                return true;
            }
            if converted && block.conv_error == 0 {
                block.conv_error = self.line_in(&bytes[..pos]);
            }
            if block.conv_error == 0 && block.illegal == 0 {
                block.illegal = self.line_in(&bytes[..pos]);
            }
            let (advance, shrink) = apply_bad_byte(&mut bytes[pos..active_len], self.bad);
            pos += advance;
            active_len -= shrink;
            block.size -= shrink as isize;
        }
        false
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn decode(
    block: &mut Block,
    flags: i32,
    iconv: Option<&Iconv>,
    can_retry: bool,
    bad: i32,
    filesize: i64,
    linecnt: i32,
) -> bool {
    let (current_line_count, is_binary) = reovim_base::live_state::current_buffer()
        .map_or((0, false), |current| {
            (current.read(buf::LINES), current.read(buf::BINARY) != 0)
        });
    let reader = Decoder {
        lines_before: linecnt,
        current_line_count,
        retry: can_retry,
        bad,
    };
    if iconv.is_some_and(|iconv| reader.with_iconv(block, iconv)) {
        return true;
    }
    if flags != 0 {
        reader.unicode(block, flags)
    } else if !is_binary {
        // The text is out of the block while it is checked: the carry and the counts are changed.
        let mut text = core::mem::take(&mut block.text);
        let unread = block.cursor..block.cursor + block.size.max(0) as usize;
        let retry = reader.validate_slice(&mut text[unread], block, iconv.is_some(), filesize);
        block.text = text;
        retry
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decoder(bad: i32) -> Decoder {
        Decoder {
            lines_before: 1,
            current_line_count: 1,
            retry: false,
            bad,
        }
    }

    /// A block with the incomplete line `rest` and `read` behind it.
    fn block(rest: &[u8], read: &[u8], capacity: usize) -> Block {
        let mut text = [rest, read].concat();
        text.resize(rest.len() + capacity + 1, 0);
        Block {
            text,
            cursor: rest.len(),
            size: read.len() as isize,
            capacity,
            linerest: rest.len(),
            ..Block::default()
        }
    }

    fn line(block: &Block) -> &[u8] {
        &block.text[block.start..block.cursor + block.size as usize]
    }

    #[test]
    fn unicode_joins_the_incomplete_line_and_carries_half_a_character() {
        let mut latin1 = block(b"rest", b"a\xe9", 4);
        assert!(!decoder(KEEP).unicode(&mut latin1, LATIN1));
        assert_eq!(line(&latin1), "restaé".as_bytes());

        let mut utf16 = block(b"x", &[0x41, 0, 0x3d, 0xd8], 6);
        assert!(!decoder(KEEP).unicode(&mut utf16, UTF16 | LITTLE));
        assert_eq!(line(&utf16), b"xA");
        assert_eq!(&utf16.carry[..utf16.carry_len], &[0x3d, 0xd8]);
    }

    #[test]
    fn iconv_joins_the_incomplete_line_and_grows_for_a_bad_byte() {
        let iconv = Iconv::open(b"utf-8", b"euc-jp").expect("the C library knows EUC-JP");
        let mut good = block(b"rest", b"\xa4\xa2\n", 24);
        assert!(!decoder(i32::from(b'?')).with_iconv(&mut good, &iconv));
        assert_eq!(line(&good), "restあ\n".as_bytes());

        let mut bad = block(b"r", b"\xff", 1);
        assert!(!decoder(i32::from(b'?')).with_iconv(&mut bad, &iconv));
        assert_eq!(line(&bad), b"r?");
        assert_eq!(bad.conv_error, 1);
    }

    #[test]
    fn complete_prefix_len_handles_utf8_utf16_ucs4() {
        // UTF-8: trailing incomplete 3-byte sequence (0xe2, 0x82)
        assert_eq!(
            complete_prefix_len(&[b'a', 0xe2, 0x82], UTF8, |b| if b >= 0xe0 { 3 } else { 1 }),
            1
        );
        // UTF-16LE: trailing lone high surrogate 0xD83D (0x3D, 0xD8)
        assert_eq!(
            complete_prefix_len(&[0x41, 0x00, 0x3d, 0xd8], UTF16 | LITTLE, |_| 1),
            2
        );
        // UCS-4: truncates to multiple of 4
        assert_eq!(complete_prefix_len(&[0; 7], UCS4, |_| 1), 4);
    }

    #[test]
    fn count_line_number_counts_newlines() {
        assert_eq!(count_line_number(10, b"a\nb\nc", 12), 5);
        assert_eq!(count_line_number(10, b"", 10), 1);
    }

    #[test]
    fn decode_utf16_or_ucs2_back_handles_bmp_surrogates_and_errors() {
        // U+1F600 (😀) in UTF-16LE: 0xD83D 0xDE00 -> [0x3d, 0xd8, 0x00, 0xde]
        let mut end = 4;
        assert_eq!(
            decode_utf16_or_ucs2_back(&[0x3d, 0xd8, 0x00, 0xde], &mut end, true, true),
            (0x1F600, false)
        );
        assert_eq!(end, 0);

        // Lone low surrogate at start of buffer -> invalid
        let mut end = 2;
        assert_eq!(
            decode_utf16_or_ucs2_back(&[0x00, 0xde], &mut end, true, true),
            (0x10200, true)
        );
        assert_eq!(end, 0);

        // UCS-2 mode does not combine surrogates
        let mut end = 4;
        assert_eq!(
            decode_utf16_or_ucs2_back(&[0x3d, 0xd8, 0x00, 0xde], &mut end, false, true),
            (0xde00, false)
        );
        assert_eq!(end, 2);

        // UTF-16BE BMP 'A' (0x0041)
        let mut end = 2;
        assert_eq!(
            decode_utf16_or_ucs2_back(&[0x00, 0x41], &mut end, true, false),
            (0x41, false)
        );
        assert_eq!(end, 0);
    }

    #[test]
    fn decode_ucs4_back_handles_endianness_and_replacement() {
        let mut end = 4;
        assert_eq!(decode_ucs4_back(&[0x41, 0, 0, 0], &mut end, true), 0x41);
        assert_eq!(end, 0);

        let mut end = 4;
        assert_eq!(decode_ucs4_back(&[0, 0, 0, 0x42], &mut end, false), 0x42);

        // Value > i32::MAX clamps to U+FFFD
        let mut end = 4;
        assert_eq!(decode_ucs4_back(&[0x80, 0, 0, 0], &mut end, false), 0xfffd);
    }

    #[test]
    fn apply_bad_byte_supports_drop_keep_and_replace() {
        let mut buf = *b"Xabc";
        assert_eq!(apply_bad_byte(&mut buf, DROP), (0, 1));
        assert_eq!(&buf[..3], b"abc");

        let mut buf = *b"Xabc";
        assert_eq!(apply_bad_byte(&mut buf, KEEP), (1, 0));
        assert_eq!(&buf, b"Xabc");

        let mut buf = *b"Xabc";
        assert_eq!(apply_bad_byte(&mut buf, i32::from(b'?')), (1, 0));
        assert_eq!(&buf, b"?abc");
    }

    #[test]
    fn validate_slice_carries_incomplete_tail_and_replaces_illegal_bytes() {
        let dec = Decoder {
            lines_before: 1,
            current_line_count: 1,
            retry: false,
            bad: i32::from(b'?'),
        };
        let mut buf = [b'a', b'\n', 0xff, b'b', 0xe2, 0x82];
        let mut block = Block {
            size: buf.len() as isize,
            ..Block::default()
        };
        assert!(!dec.validate_slice(&mut buf, &mut block, false, 0));
        assert_eq!(block.illegal, 2);
        assert_eq!(block.carry_len, 2);
        assert_eq!(&block.carry[..2], &[0xe2, 0x82]);
        assert_eq!(&buf[..block.size as usize], b"a\n?b");
    }
}
