//! Decode one readfile input block and preserve incomplete code units across reads.
use crate::allocation::xrealloc;
use crate::fileio_read_block::Block;
use crate::upcalls::{
    reovim_upcall_l2_fileio_decode_context, reovim_upcall_l2_fileio_iconv_step,
    reovim_upcall_l2_fileio_utf_head_off,
};
use core::{ffi::c_void, ptr, slice};
use reovim_base::{
    grapheme::reovim_utf_byte2len,
    unicode::reovim_utf_char2bytes,
    utf8::{reovim_utf_ptr2char, reovim_utf_ptr2len_len, reovim_utf_skip_valid},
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

    unsafe fn with_iconv(&self, block: &mut Block, fd: *mut c_void) -> bool {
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

    unsafe fn unicode(&self, block: &mut Block, flags: i32) -> bool {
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
                    u32::from(*base.add(end))
                } else if flags & (UTF16 | UCS2) != 0 {
                    end -= 2;
                    let low = decode_u16([*base.add(end), *base.add(end + 1)], little);
                    if flags & UTF16 != 0 && (0xdc00..=0xdfff).contains(&low) {
                        if end < 2 {
                            invalid = true;
                            u32::from(low)
                        } else {
                            end -= 2;
                            let high = decode_u16([*base.add(end), *base.add(end + 1)], little);
                            invalid = !(0xd800..=0xdbff).contains(&high);
                            0x10000 + ((u32::from(high) & 0x3ff) << 10) + (u32::from(low) & 0x3ff)
                        }
                    } else {
                        u32::from(low)
                    }
                } else if flags & UCS4 != 0 {
                    end -= 4;
                    let bytes = base.add(end).cast::<[u8; 4]>().read();
                    let value = decode_u32(bytes, little);
                    if value > i32::MAX as u32 {
                        0xfffd
                    } else {
                        value
                    }
                } else {
                    end -= 1;
                    if *base.add(end) < 0x80 {
                        u32::from(*base.add(end))
                    } else {
                        let head =
                            reovim_upcall_l2_fileio_utf_head_off(base, base.add(end)) as usize;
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
                let n = reovim_utf_char2bytes(code as i32, encoded.as_mut_ptr()) as usize;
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

    unsafe fn validate(&self, block: &mut Block, converted: bool, filesize: i64) -> bool {
        // SAFETY: Caller provides a valid `Block` with `cursor..cursor + size` writable.
        unsafe {
            let base = block.cursor;
            let mut p = base;
            let mut incomplete = false;
            loop {
                let end = base.offset(block.size);
                p = reovim_utf_skip_valid(p, end).cast_mut();
                let left = end.offset_from(p) as i32;
                if left == 0 {
                    break;
                }
                let len = reovim_utf_ptr2len_len(p, left);
                if len > left && !incomplete {
                    incomplete = p > base || filesize > 0;
                    if p > base {
                        block.carry_len = left;
                        ptr::copy(p, block.carry.as_mut_ptr(), left as usize);
                        block.size -= left as isize;
                        break;
                    }
                }
                if len > 1 && len <= left {
                    p = p.add(len as usize);
                    continue;
                }
                if self.retry && !incomplete {
                    return true;
                }
                let err_line = || {
                    let n = if p > base {
                        p.offset_from(base) as usize
                    } else {
                        0
                    };
                    self.line_in(slice::from_raw_parts(base, n))
                };
                if converted && block.conv_error == 0 {
                    block.conv_error = err_line();
                }
                if block.conv_error == 0 && block.illegal == 0 {
                    block.illegal = err_line();
                }
                if self.bad == DROP {
                    ptr::copy(p.add(1), p, left as usize - 1);
                    block.size -= 1;
                } else {
                    if self.bad != KEEP {
                        *p = self.bad as u8;
                    }
                    p = p.add(1);
                }
            }
            false
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn decode(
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
            reader.validate(block, converted, filesize)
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
}
