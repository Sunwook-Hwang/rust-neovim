//! Tag presentation shares the canonical message, stack, parser and value owners.
use super::{Pointers, stack::Entry};
use crate::value;
use core::{ffi::c_void, mem::MaybeUninit, ptr};
pub(super) const BUFFER_NUMBER: usize = 0;
const PRIORITY_MASK: usize = 7;
const COMMAND_SIZE: i32 = 1024;
#[inline]
pub unsafe fn translate(text: *const u8) -> *const u8 {
    text
}
#[derive(Debug, Clone, Copy)]
enum TagDisplayRow<'a> {
    StackEntry {
        marker: u8,
        index: i32,
        match_nr: i32,
        name: &'a [u8],
        line: i32,
    },
    MatchChoice {
        marker: u8,
        index: i32,
        name: &'a [u8],
    },
    LocationTitle {
        name: &'a [u8],
    },
}

struct ByteBufWriter<'a> {
    buf: &'a mut [u8],
    pos: usize,
}

impl<'a> ByteBufWriter<'a> {
    fn new(buf: &'a mut [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn max_len(&self) -> usize {
        self.buf.len().saturating_sub(1)
    }

    fn push_byte(&mut self, b: u8) {
        if self.pos < self.max_len() {
            self.buf[self.pos] = b;
            self.pos += 1;
        }
    }

    fn push_bytes(&mut self, bytes: &[u8]) {
        let avail = self.max_len().saturating_sub(self.pos);
        let take = bytes.len().min(avail);
        self.buf[self.pos..self.pos + take].copy_from_slice(&bytes[..take]);
        self.pos += take;
    }

    fn push_spaces(&mut self, count: usize) {
        let avail = self.max_len().saturating_sub(self.pos);
        let take = count.min(avail);
        self.buf[self.pos..self.pos + take].fill(b' ');
        self.pos += take;
    }

    fn push_i32_right(&mut self, value: i32, width: usize) {
        let mut tmp = [0u8; 16];
        let mut start = tmp.len();
        let mut mag = value.unsigned_abs();
        loop {
            start -= 1;
            tmp[start] = b'0' + (mag % 10) as u8;
            mag /= 10;
            if mag == 0 {
                break;
            }
        }
        if value < 0 {
            start -= 1;
            tmp[start] = b'-';
        }
        let digits = &tmp[start..];
        self.push_spaces(width.saturating_sub(digits.len()));
        self.push_bytes(digits);
    }

    fn finish(self) -> usize {
        if !self.buf.is_empty() {
            self.buf[self.pos] = 0;
        }
        self.pos
    }
}

fn format_tag_display_row(dst: &mut [u8], row: TagDisplayRow<'_>) -> usize {
    if dst.is_empty() {
        return 0;
    }
    let mut w = ByteBufWriter::new(dst);
    match row {
        TagDisplayRow::StackEntry {
            marker,
            index,
            match_nr,
            name,
            line,
        } => {
            w.push_byte(marker);
            w.push_i32_right(index, 2);
            w.push_byte(b' ');
            w.push_i32_right(match_nr, 2);
            w.push_byte(b' ');
            w.push_bytes(name);
            w.push_spaces(15usize.saturating_sub(name.len()));
            w.push_byte(b' ');
            w.push_i32_right(line, 5);
            w.push_bytes(b"  ");
        }
        TagDisplayRow::MatchChoice {
            marker,
            index,
            name,
        } => {
            w.push_byte(marker);
            w.push_i32_right(index, 2);
            w.push_byte(b' ');
            w.push_bytes(name);
            w.push_byte(b' ');
        }
        TagDisplayRow::LocationTitle { name } => {
            w.push_bytes(b"ltag ");
            w.push_bytes(name);
        }
    }
    w.finish()
}

unsafe fn format(mode: i32, index: i32, match_nr: i32, name: *const u8, line: i32, marker: i32) {
    unsafe {
        let cap = crate::message::host::io_capacity();
        let io = super::retired::iobuff_ptr();
        if cap == 0 {
            return;
        }
        let dst = core::slice::from_raw_parts_mut(io, cap);
        let name_bytes = if name.is_null() {
            b"[NULL]".as_slice()
        } else {
            core::ffi::CStr::from_ptr(name.cast()).to_bytes()
        };
        let row = match mode {
            0 => TagDisplayRow::StackEntry {
                marker: marker as u8,
                index,
                match_nr,
                name: name_bytes,
                line,
            },
            1 => TagDisplayRow::MatchChoice {
                marker: marker as u8,
                index,
                name: name_bytes,
            },
            _ => TagDisplayRow::LocationTitle { name: name_bytes },
        };
        format_tag_display_row(dst, row);
    }
}
pub(crate) unsafe fn reovim_tag_show_stack() {
    unsafe {
        let w = (*super::retired::curwin_ptr()).cast::<u8>();
        let entries = w.add(super::function::WINDOW_STACK).cast::<Entry>();
        let index = *w.add(super::function::WINDOW_INDEX).cast::<i32>();
        let len = *w.add(super::function::WINDOW_LENGTH).cast::<i32>();
        let io = super::retired::iobuff_ptr();
        crate::message::reovim_msg_puts_title(translate(
            c"\n  # TO tag         FROM line  in file/text"
                .as_ptr()
                .cast(),
        ));
        for i in 0..len {
            let e = entries.add(i as usize);
            if !(*e).name.is_null() {
                let name =
                    crate::upcalls_l5_edit::reovim_upcall_l5e_m_fm_getname(&raw mut (*e).mark, 30);
                if name.is_null() {
                    continue;
                }
                crate::message::reovim_msg_putchar(10);
                format(
                    0,
                    i + 1,
                    (*e).current.wrapping_add(1),
                    (*e).name,
                    (*e).mark.position.line,
                    if i == index { 62 } else { 32 },
                );
                crate::message::reovim_msg_outtrans(io, 0, false);
                let number = *(*super::retired::curbuf_ptr())
                    .cast::<u8>()
                    .add(BUFFER_NUMBER)
                    .cast::<i32>();
                crate::message::reovim_msg_outtrans(
                    name,
                    if (*e).mark.number == number { 5 } else { 0 },
                    false,
                );
                crate::allocation::xfree(name.cast());
            }
        }
        if index == len {
            crate::message::reovim_msg_puts(c"\n>".as_ptr().cast());
        }
    }
}
use crate::upcalls_l4_eval::reovim_upcall_l4e_t_ptr2cells as cells;
pub(crate) unsafe fn reovim_tag_print_matches(
    new_tag: bool,
    use_stack: bool,
    count: i32,
    matches: *mut *mut u8,
    frame: *mut c_void,
) {
    unsafe {
        let io = super::retired::iobuff_ptr();
        let w = (*super::retired::curwin_ptr()).cast::<u8>();
        let entries = w.add(super::function::WINDOW_STACK).cast::<Entry>();
        let index = *w.add(super::function::WINDOW_INDEX).cast::<i32>();
        let mut t = MaybeUninit::<Pointers>::uninit();
        let t = t.as_mut_ptr();
        super::parse_match(*matches, t);
        let mut taglen = ((*t).name_end.offset_from((*t).name).wrapping_add(2) as i32).max(18);
        if taglen > (*crate::message::host::columns()).wrapping_sub(25) {
            taglen = i32::MAX;
        }
        if reovim_base::editor_globals::msg_col() == 0 {
            reovim_base::editor_globals::set_msg_didout(false);
        }
        crate::message::reovim_msg_ext_set_kind(c"confirm".as_ptr().cast());
        crate::message::reovim_msg_start();
        crate::message::reovim_msg_puts_hl(
            translate(c"  # pri kind tag".as_ptr().cast()),
            23,
            false,
        );
        crate::message::reovim_msg_clr_eos();
        super::results::reovim_tag_length_advance(taglen);
        crate::message::reovim_msg_puts_hl(translate(c"file\n".as_ptr().cast()), 23, false);
        let mut i = 0;
        while i < count && !*crate::message::host::interrupt() {
            let record = *matches.add(i as usize);
            super::parse_match(record, t);
            let selected = !new_tag
                && ((reovim_base::editor_globals::g_do_tagpreview() != 0
                    && i == (*super::retired::ptag_entry.get()).current)
                    || (use_stack && i == (*entries.add(index as usize)).current));
            let priority = super::retired::MT_NAMES[usize::from(*record) & PRIORITY_MASK]
                .as_ptr()
                .cast();
            format(1, i + 1, 0, priority, 0, if selected { 62 } else { 32 });
            crate::message::reovim_msg_puts(io);
            if !(*t).kind.is_null() {
                crate::message::reovim_msg_outtrans_len(
                    (*t).kind,
                    (*t).kind_end.offset_from((*t).kind) as i32,
                    0,
                    false,
                );
            }
            crate::message::reovim_msg_advance(13);
            crate::message::reovim_msg_outtrans_len(
                (*t).name,
                (*t).name_end.offset_from((*t).name) as i32,
                23,
                false,
            );
            crate::message::reovim_msg_putchar(32);
            super::results::reovim_tag_length_advance(taglen);
            let full = super::files::reovim_tag_full_filename(t, frame);
            if !full.is_null() {
                crate::message::reovim_msg_outtrans(full, 5, false);
                crate::regex::free(full.cast());
            }
            if reovim_base::editor_globals::msg_col() > 0 {
                crate::message::reovim_msg_putchar(10);
            }
            if *crate::message::host::interrupt() {
                break;
            }
            crate::message::reovim_msg_advance(15);
            let mut end = (*t).command_end;
            if !end.is_null() {
                let mut p = end.add(3);
                while !matches!(*p, 0 | b'\r' | b'\n') {
                    while *p == b'\t' {
                        p = p.add(1);
                    }
                    if super::results::prefix(p, c"file:".as_ptr().cast(), 5)
                        && matches!(*p.add(5), 9..=13 | 32)
                    {
                        p = p.add(5);
                        continue;
                    }
                    if p == (*t).kind
                        || (p.wrapping_add(5) == (*t).kind
                            && super::results::prefix(p, c"kind:".as_ptr().cast(), 5))
                    {
                        p = (*t).kind_end;
                        continue;
                    }
                    let mut hl = 11;
                    while !matches!(*p, 0 | b'\r' | b'\n') {
                        if (reovim_base::editor_globals::msg_col()).wrapping_add(cells(p))
                            >= *crate::message::host::columns()
                        {
                            crate::message::reovim_msg_putchar(10);
                            if *crate::message::host::interrupt() {
                                break;
                            }
                            crate::message::reovim_msg_advance(15);
                        }
                        p = crate::message::reovim_msg_outtrans_one(p, hl, false).cast_mut();
                        if *p == b'\t' {
                            crate::message::reovim_msg_puts_hl(c" ".as_ptr().cast(), hl, false);
                            break;
                        }
                        if *p == b':' {
                            hl = 0;
                        }
                    }
                }
                if reovim_base::editor_globals::msg_col() > 15 {
                    crate::message::reovim_msg_putchar(10);
                    if *crate::message::host::interrupt() {
                        break;
                    }
                    crate::message::reovim_msg_advance(15);
                }
            } else {
                end = (*t).command;
                while !matches!(*end, 0 | b'\r' | b'\n') {
                    end = end.add(1);
                }
            }
            let mut p = (*t).command;
            if matches!(*p, b'/' | b'?') {
                p = p.add(1);
                if *p == b'^' {
                    p = p.add(1);
                }
            }
            while p != end && matches!(*p, 9..=13 | 32) {
                p = p.add(1);
            }
            while p != end {
                let width = if *p == b'\t' { 1 } else { cells(p) };
                if (reovim_base::editor_globals::msg_col()).wrapping_add(width)
                    > *crate::message::host::columns()
                {
                    crate::message::reovim_msg_putchar(10);
                }
                if *crate::message::host::interrupt() {
                    break;
                }
                crate::message::reovim_msg_advance(15);
                if *p == b'\\' && (*p.add(1) == *(*t).command || *p.add(1) == b'\\') {
                    p = p.add(1);
                }
                if *p == b'\t' {
                    crate::message::reovim_msg_putchar(32);
                    p = p.add(1);
                } else {
                    p = crate::message::reovim_msg_outtrans_one(p, 0, false).cast_mut();
                }
                if p == end.wrapping_sub(2) && *p == b'$' && *p.add(1) == *(*t).command {
                    break;
                }
                if p == end.wrapping_sub(1) && *p == *(*t).command && matches!(*p, b'/' | b'?') {
                    break;
                }
            }
            if reovim_base::editor_globals::msg_col() != 0
                && (!*crate::message::host::ui_ext().add(4) || i < count - 1)
            {
                crate::message::reovim_msg_putchar(10);
            }
            crate::upcalls_l5_input::reovim_upcall_l5i_os_breakcheck();
            i += 1;
        }
        if *crate::message::host::interrupt() {
            *crate::message::host::interrupt() = false;
        }
    }
}
use crate::ffi::libc_ext::atoi;
use crate::ffi::libc_ext::snprintf;
pub(crate) unsafe fn reovim_tag_location_list(
    tag: *const u8,
    count: i32,
    matches: *mut *mut u8,
    frame: *mut c_void,
) -> i32 {
    unsafe {
        let mut name = [0u8; 129];
        let fname = crate::regex::alloc(super::files::MAX_PATH + 1).cast::<u8>();
        let cmd = crate::regex::alloc((COMMAND_SIZE + 1) as usize).cast::<u8>();
        let list = value::reovim_tv_list_alloc(0);
        let mut t = MaybeUninit::<Pointers>::uninit();
        let t = t.as_mut_ptr();
        for i in 0..count {
            super::parse_match(*matches.add(i as usize), t);
            let len = ((*t).name_end.offset_from((*t).name) as i32).min(128) as usize;
            ptr::copy_nonoverlapping((*t).name, name.as_mut_ptr(), len);
            name[len] = 0;
            let full = super::files::reovim_tag_full_filename(t, frame);
            if full.is_null() {
                continue;
            }
            crate::text::reovim_text_strlcpy(fname, full, super::files::MAX_PATH);
            crate::regex::free(full.cast());
            let mut line = 0;
            if (*(*t).command).is_ascii_digit() {
                line = atoi((*t).command.cast());
            } else {
                let mut start = (*t).command;
                let mut end = (*t).command_end;
                if end.is_null() {
                    end = start;
                    while !matches!(*end, 0 | b'\r' | b'\n') {
                        end = end.add(1);
                    }
                }
                end = end.sub(1);
                if matches!(*start, b'/' | b'?') {
                    start = start.add(1);
                }
                if matches!(*end, b'/' | b'?') {
                    end = end.sub(1);
                }
                let mut len = 0;
                *cmd = 0;
                if *start == b'^' {
                    *cmd = b'^';
                    start = start.add(1);
                    len += 1;
                }
                *cmd.add(len) = b'\\';
                *cmd.add(len + 1) = b'V';
                *cmd.add(len + 2) = 0;
                len += 2;
                let n = (end.offset_from(start).wrapping_add(1) as i32).min(COMMAND_SIZE - 5);
                if n >= 0 {
                    // The delimiter scan established this bounded, NUL-free prefix.
                    ptr::copy_nonoverlapping(start, cmd.add(len), n as usize);
                    *cmd.add(len + n as usize) = 0;
                } else {
                    snprintf(
                        cmd.add(len).cast(),
                        (COMMAND_SIZE + 1 - len as i32) as usize,
                        c"%.*s".as_ptr().cast(),
                        n,
                        start,
                    );
                }
                len = (len as i32).wrapping_add(n) as usize;
                if *cmd.add(len - 1) == b'$' {
                    *cmd.add(len - 1) = b'\\';
                    *cmd.add(len) = b'$';
                    len += 1;
                }
                *cmd.add(len) = 0;
            }
            let d = value::reovim_tv_dict_alloc();
            value::reovim_tv_list_append_dict(list, d);
            value::reovim_tv_dict_add_str_len(d, c"text".as_ptr().cast(), 4, name.as_ptr(), -1);
            value::reovim_tv_dict_add_str_len(d, c"filename".as_ptr().cast(), 8, fname, -1);
            value::reovim_tv_dict_add_nr(d, c"lnum".as_ptr().cast(), 4, i64::from(line));
            if line == 0 {
                value::reovim_tv_dict_add_str_len(d, c"pattern".as_ptr().cast(), 7, cmd, -1);
            }
        }
        format(2, 0, 0, tag, 0, 0);
        crate::quickfix::lifecycle::reovim_qf_set_errors(
            *super::retired::curwin_ptr(),
            list,
            i32::from(b' '),
            super::retired::iobuff_ptr(),
            ptr::null_mut(),
        );
        value::reovim_tv_list_free(list);
        crate::regex::free(fname.cast());
        crate::regex::free(cmd.cast());
        1
    }
}

#[cfg(test)]
mod tag_display_format_tests {
    use super::{TagDisplayRow, format_tag_display_row};

    #[test]
    fn format_tag_display_row_formats_all_variants() {
        let mut buf = [0xffu8; 64];
        let n = format_tag_display_row(
            &mut buf,
            TagDisplayRow::StackEntry {
                marker: b'>',
                index: 1,
                match_nr: 2,
                name: b"foo",
                line: 42,
            },
        );
        assert_eq!(&buf[..n], b"> 1  2 foo                42  ");
        assert_eq!(buf[n], 0);

        let n = format_tag_display_row(
            &mut buf,
            TagDisplayRow::MatchChoice {
                marker: b' ',
                index: 3,
                name: b"bar",
            },
        );
        assert_eq!(&buf[..n], b"  3 bar ");
        assert_eq!(buf[n], 0);

        let n = format_tag_display_row(&mut buf, TagDisplayRow::LocationTitle { name: b"baz" });
        assert_eq!(&buf[..n], b"ltag baz");
        assert_eq!(buf[n], 0);

        // C "%-15s" pads by byte length (6 UTF-8 bytes -> 9 spaces), not char count.
        let mb = "한글".as_bytes();
        let n = format_tag_display_row(
            &mut buf,
            TagDisplayRow::StackEntry {
                marker: b' ',
                index: 1,
                match_nr: 1,
                name: mb,
                line: 7,
            },
        );
        let mut expected = b"  1  1 ".to_vec();
        expected.extend_from_slice(mb);
        // 9 spaces (15 - 6 bytes) + 1 separator space + 4 spaces (width 5 for "7") = 14 spaces.
        expected.extend_from_slice(b"              7  ");
        assert_eq!(&buf[..n], expected.as_slice());

        // Non-UTF-8 raw bytes are preserved verbatim without U+FFFD replacement.
        let n = format_tag_display_row(
            &mut buf,
            TagDisplayRow::LocationTitle {
                name: &[0xff, b'x'],
            },
        );
        assert_eq!(&buf[..n], b"ltag \xffx");
    }
}
