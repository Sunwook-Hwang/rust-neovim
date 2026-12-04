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

unsafe fn read_linenr(before: i32, start: *const u8, end: *const u8, current: i32) -> i32 {
    unsafe {
        let n = if end > start {
            end.offset_from(start) as usize
        } else {
            0
        };
        let newlines = if n == 0 {
            0
        } else {
            slice::from_raw_parts(start, n)
                .iter()
                .filter(|&&b| b == b'\n')
                .count() as i32
        };
        current - before + 1 + newlines
    }
}

struct Decoder {
    read_host: *const c_void,
    lines_before: i32,
    current_line_count: i32,
    retry: bool,
    bad: i32,
}

impl Decoder {
    unsafe fn line(&self, base: *const u8, end: *const u8) -> i32 {
        unsafe { read_linenr(self.lines_before, base, end, self.current_line_count) }
    }

    unsafe fn with_iconv(&self, block: &mut Block, fd: *mut c_void) -> bool {
        unsafe {
            let mut input = block.cursor.cast_const();
            let mut left = block.size as usize;
            block.cursor = block.cursor.add(left);
            let mut output = block.cursor;
            let mut room = block.capacity as usize - left;
            loop {
                let mut incomplete = false;
                let result = reovim_upcall_l2_fileio_iconv_step(
                    self.read_host,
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
                    block.conv_error = self.line(block.cursor, output);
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
        unsafe {
            let base = block.cursor;
            let size = block.size as usize;
            let little = flags & LITTLE != 0;
            let mut end = match flags {
                LATIN1 => size,
                UTF8 => {
                    let mut index = size - 1;
                    while index > 0 && *base.add(index) & 0xc0 == 0x80 {
                        index -= 1;
                    }
                    if reovim_utf_byte2len(i32::from(*base.add(index))) as usize > size - index {
                        index
                    } else {
                        size
                    }
                }
                _ if flags & (UCS2 | UTF16) != 0 => {
                    let aligned = size & !1;
                    if flags & UTF16 != 0
                        && aligned >= 2
                        && (0xd800..=0xdbff).contains(&word(base.add(aligned - 2), little))
                    {
                        aligned - 2
                    } else {
                        aligned
                    }
                }
                _ => size & !3,
            };
            if end < size {
                let tail = size - end;
                ptr::copy(base.add(end), block.carry.as_mut_ptr(), tail);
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
                    let low = word(base.add(end), little);
                    if flags & UTF16 != 0 && (0xdc00..=0xdfff).contains(&low) {
                        if end < 2 {
                            invalid = true;
                            u32::from(low)
                        } else {
                            end -= 2;
                            let high = word(base.add(end), little);
                            invalid = !(0xd800..=0xdbff).contains(&high);
                            0x10000 + ((u32::from(high) & 0x3ff) << 10) + (u32::from(low) & 0x3ff)
                        }
                    } else {
                        u32::from(low)
                    }
                } else if flags & UCS4 != 0 {
                    end -= 4;
                    let bytes = base.add(end).cast::<[u8; 4]>().read();
                    let value = if little {
                        u32::from_le_bytes(bytes)
                    } else {
                        u32::from_be_bytes(bytes)
                    };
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
                        let head = reovim_upcall_l2_fileio_utf_head_off(
                            self.read_host,
                            base,
                            base.add(end),
                        ) as usize;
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
                        block.conv_error = self.line(base, base.add(end));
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
                if converted && block.conv_error == 0 {
                    block.conv_error = self.line(base, p);
                }
                if block.conv_error == 0 && block.illegal == 0 {
                    block.illegal = self.line(base, p);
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

unsafe fn word(p: *const u8, little: bool) -> u16 {
    let pair = unsafe { p.cast::<[u8; 2]>().read() };
    if little {
        u16::from_le_bytes(pair)
    } else {
        u16::from_be_bytes(pair)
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
    read_host: *const c_void,
) -> bool {
    unsafe {
        let mut current_line_count = 0i32;
        let mut is_binary = false;
        reovim_upcall_l2_fileio_decode_context(read_host, &mut current_line_count, &mut is_binary);
        let reader = Decoder {
            read_host,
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
