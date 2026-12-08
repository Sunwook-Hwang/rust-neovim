//! Decode one readfile input block and preserve incomplete code units across reads.
use crate::allocation::xrealloc;
use crate::fileio_read_block::Block;
use crate::upcalls::{
    reovim_upcall_l2_fileio_decode_context, reovim_upcall_l2_fileio_iconv_step,
    reovim_upcall_l3_utf_head_off,
};
use core::{ffi::c_void, ptr, slice};
use reovim_base::{
    grapheme::reovim_utf_byte2len,
    unicode::char2bytes_slice,
    utf8::{byte_length_slice, reovim_utf_ptr2char, skip_valid_utf8},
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
            (u32::from(low), true)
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

    fn with_iconv(&self, block: &mut Block, fd: *mut c_void) -> bool {
        // SAFETY: Caller provides a valid `Block` buffer with `cursor..cursor + capacity` writable and live `iconv` handle `fd`.
        unsafe {
            let mut input = block.cursor.cast_const();
            let mut left = block.size as usize;
            block.cursor = block.cursor.add(left);
            let mut output = block.cursor;
            let mut room = block.capacity as usize - left;
            loop {
                let mut incomplete = false;
                let result = reovim_upcall_l2_fileio_iconv_step(
                    fd,
                    &mut input,
                    &mut left,
                    &mut output,
                    &mut room,
                    &mut incomplete,
                );
                if (result != usize::MAX || incomplete) && left <= block.carry.len() {
                    break;
                }
                if self.retry {
                    return true;
                }
                if block.conv_error == 0 {
                    let produced = if output > block.cursor {
                        slice::from_raw_parts(
                            block.cursor,
                            output.offset_from(block.cursor) as usize,
                        )
                    } else {
                        &[]
                    };
                    block.conv_error = self.line_in(produced);
                }
                if left == 0 {
                    break;
                }
                if self.bad != DROP {
                    if room == 0 {
                        // A platform converter can fill the reserved output area before an
                        // invalid byte. Preserve the previous line, unread input and output.
                        let input_at = input.offset_from_unsigned(block.buffer);
                        let start_at = block.cursor.offset_from_unsigned(block.buffer);
                        let output_at = output.offset_from_unsigned(block.buffer);
                        room = left.max(64);
                        block.buffer = xrealloc(block.buffer.cast(), output_at + room + 1).cast();
                        block.start = block.buffer;
                        block.cursor = block.buffer.add(start_at);
                        input = block.buffer.add(input_at);
                        output = block.buffer.add(output_at);
                    }
                    output.write(if self.bad == KEEP {
                        *input
                    } else {
                        self.bad as u8
                    });
                    output = output.add(1);
                    room -= 1;
                }
                input = input.add(1);
                left -= 1;
            }
            ptr::copy(input, block.carry.as_mut_ptr(), left);
            block.carry_len = left as i32;
            block.start = block.cursor.sub(block.linerest as usize);
            ptr::copy(block.buffer, block.start, block.linerest as usize);
            block.size = output.offset_from(block.cursor);
            false
        }
    }

    fn unicode(&self, block: &mut Block, flags: i32) -> bool {
        // SAFETY: Caller provides a valid `Block` with `cursor..cursor + capacity` writable and `size <= capacity`.
        unsafe {
            let base = block.cursor;
            let size = block.size as usize;
            let little = flags & LITTLE != 0;
            let input_slice = slice::from_raw_parts(base, size);
            let mut end = complete_prefix_len(input_slice, flags, |b| {
                reovim_utf_byte2len(i32::from(b)) as usize
            });
            if end < size {
                let tail = size - end;
                block.carry[..tail].copy_from_slice(&input_slice[end..size]);
                block.carry_len = tail as i32;
            }
            let limit = base.add(block.capacity as usize);
            let mut dest = limit;
            while end > 0 {
                let mut invalid = false;
                let mut code = if flags & LATIN1 != 0 {
                    end -= 1;
                    u32::from(input_slice[end])
                } else if flags & (UTF16 | UCS2) != 0 {
                    let (cp, inv) = decode_utf16_or_ucs2_back(
                        input_slice,
                        &mut end,
                        flags & UTF16 != 0,
                        little,
                    );
                    invalid = inv;
                    cp
                } else if flags & UCS4 != 0 {
                    decode_ucs4_back(input_slice, &mut end, little)
                } else {
                    end -= 1;
                    if input_slice[end] < 0x80 {
                        u32::from(input_slice[end])
                    } else {
                        let head = reovim_upcall_l3_utf_head_off(base, base.add(end)) as usize;
                        end -= head;
                        invalid = head == 0;
                        reovim_utf_ptr2char(base.add(end)) as u32
                    }
                };
                if invalid {
                    if self.retry {
                        return true;
                    }
                    if block.conv_error == 0 {
                        block.conv_error = self.line_in(slice::from_raw_parts(base, end));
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
                dest = dest.sub(n);
                ptr::copy_nonoverlapping(encoded.as_ptr(), dest, n);
            }
            block.start = dest.sub(block.linerest as usize);
            ptr::copy(block.buffer, block.start, block.linerest as usize);
            block.cursor = dest;
            block.size = limit.offset_from(dest);
            false
        }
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
                    block.carry_len = left as i32;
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
    iconv: *mut c_void,
    can_retry: bool,
    bad: i32,
    filesize: i64,
    linecnt: i32,
) -> bool {
    // SAFETY: Caller provides a valid `Block`, live `iconv` descriptor (or `usize::MAX`), and valid editor state.
    unsafe {
        let mut current_line_count = 0i32;
        let mut is_binary = false;
        reovim_upcall_l2_fileio_decode_context(&mut current_line_count, &mut is_binary);
        let reader = Decoder {
            lines_before: linecnt,
            current_line_count,
            retry: can_retry,
            bad,
        };
        let converted = iconv.addr() != usize::MAX;
        if converted && reader.with_iconv(block, iconv) {
            return true;
        }
        if flags != 0 {
            reader.unicode(block, flags)
        } else if !is_binary {
            let bytes = if block.size <= 0 {
                &mut []
            } else {
                slice::from_raw_parts_mut(block.cursor, block.size as usize)
            };
            reader.validate_slice(bytes, block, converted, filesize)
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
            (0xde00, true)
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
