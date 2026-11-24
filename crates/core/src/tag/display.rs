//! Tag presentation shares the canonical message, stack, parser and value owners.
use super::{Pointers, stack::Entry};
use crate::value;
use core::{ffi::c_void, mem::MaybeUninit, ptr};
pub(super) const BUFFER_NUMBER: usize = 0;
const PRIORITY_MASK: usize = 7;
const COMMAND_SIZE: i32 = 1024;
#[inline]
pub(super) unsafe fn translate(text: *const u8) -> *const u8 {
    unsafe { ((*super::retired::reovim_message_core_host.prompt_input).translate)(text) }
}
unsafe fn format(mode: i32, index: i32, match_nr: i32, name: *const u8, line: i32, marker: i32) {
    unsafe {
        let cap = super::retired::reovim_message_core_host.io_capacity;
        let io = super::retired::iobuff_ptr();
        let arg = if name.is_null() {
            c"[NULL]".as_ptr().cast()
        } else {
            name
        };
        if mode == 0 {
            snprintf(
                io,
                cap,
                c"%c%2d %2d %-15s %5d  ".as_ptr().cast(),
                marker,
                index,
                match_nr,
                arg,
                line,
            );
        } else if mode == 1 {
            *io = marker as u8;
            snprintf(io.add(1), cap - 1, c"%2d %s ".as_ptr().cast(), index, arg);
        } else {
            snprintf(io, cap, c"ltag %s".as_ptr().cast(), arg);
        }
    }
}
pub(crate) unsafe fn reovim_tag_show_stack() {
    unsafe {
        let w = (*super::retired::curwin_ptr()).cast::<u8>();
        let entries = w.add(super::function::WINDOW_STACK).cast::<Entry>();
        let index = *w.add(super::function::WINDOW_INDEX).cast::<i32>();
        let len = *w.add(super::function::WINDOW_LENGTH).cast::<i32>();
        let message = &raw const super::retired::reovim_message_core_host;
        let io = super::retired::iobuff_ptr();
        crate::message::reovim_msg_puts_title(
            translate(
                c"\n  # TO tag         FROM line  in file/text"
                    .as_ptr()
                    .cast(),
            ),
            message,
        );
        for i in 0..len {
            let e = entries.add(i as usize);
            if !(*e).name.is_null() {
                let name = crate::value::marks::reovim_fm_getname(
                    &raw mut (*e).mark,
                    30,
                    &raw const super::retired::reovim_mark_host,
                );
                if name.is_null() {
                    continue;
                }
                crate::message::reovim_msg_putchar(10, message);
                format(
                    0,
                    i + 1,
                    (*e).current.wrapping_add(1),
                    (*e).name,
                    (*e).mark.position.line,
                    if i == index { 62 } else { 32 },
                );
                crate::message::reovim_msg_outtrans(io, 0, false, message);
                let number = *(*super::retired::curbuf_ptr())
                    .cast::<u8>()
                    .add(BUFFER_NUMBER)
                    .cast::<i32>();
                crate::message::reovim_msg_outtrans(
                    name,
                    if (*e).mark.number == number { 5 } else { 0 },
                    false,
                    message,
                );
                (super::retired::reovim_value_host.free)(name.cast());
            }
        }
        if index == len {
            crate::message::reovim_msg_puts(c"\n>".as_ptr().cast(), message);
        }
    }
}
unsafe fn cells(p: *const u8) -> i32 {
    unsafe {
        crate::value::expression::text::reovim_ptr2cells(
            super::retired::reovim_message_core_host.text,
            p,
        )
    }
}
pub(crate) unsafe fn reovim_tag_print_matches(
    new_tag: bool,
    use_stack: bool,
    count: i32,
    matches: *mut *mut u8,
    frame: *mut c_void,
) {
    unsafe {
        let m = &super::retired::reovim_message_core_host;
        let message = &raw const super::retired::reovim_message_core_host;
        let io = super::retired::iobuff_ptr();
        let w = (*super::retired::curwin_ptr()).cast::<u8>();
        let entries = w.add(super::function::WINDOW_STACK).cast::<Entry>();
        let index = *w.add(super::function::WINDOW_INDEX).cast::<i32>();
        let mut t = MaybeUninit::<Pointers>::uninit();
        let t = t.as_mut_ptr();
        super::parse_match(*matches, t);
        let mut taglen = ((*t).name_end.offset_from((*t).name).wrapping_add(2) as i32).max(18);
        if taglen > (*m.columns).wrapping_sub(25) {
            taglen = i32::MAX;
        }
        if *m.column == 0 {
            *m.did_out = false;
        }
        crate::message::reovim_msg_ext_set_kind(c"confirm".as_ptr().cast(), message);
        crate::message::reovim_msg_start(message);
        crate::message::reovim_msg_puts_hl(
            translate(c"  # pri kind tag".as_ptr().cast()),
            23,
            false,
            message,
        );
        crate::message::reovim_msg_clr_eos(message);
        super::results::reovim_tag_length_advance(taglen);
        crate::message::reovim_msg_puts_hl(
            translate(c"file\n".as_ptr().cast()),
            23,
            false,
            message,
        );
        let mut i = 0;
        while i < count && !*m.interrupt {
            let record = *matches.add(i as usize);
            super::parse_match(record, t);
            let selected = !new_tag
                && ((*super::retired::g_do_tagpreview_ptr() != 0
                    && i == super::retired::ptag_entry.current)
                    || (use_stack && i == (*entries.add(index as usize)).current));
            let priority = super::retired::MT_NAMES[usize::from(*record) & PRIORITY_MASK]
                .as_ptr()
                .cast();
            format(1, i + 1, 0, priority, 0, if selected { 62 } else { 32 });
            crate::message::reovim_msg_puts(io, message);
            if !(*t).kind.is_null() {
                crate::message::reovim_msg_outtrans_len(
                    (*t).kind,
                    (*t).kind_end.offset_from((*t).kind) as i32,
                    0,
                    false,
                    message,
                );
            }
            crate::message::reovim_msg_advance(13, message);
            crate::message::reovim_msg_outtrans_len(
                (*t).name,
                (*t).name_end.offset_from((*t).name) as i32,
                23,
                false,
                message,
            );
            crate::message::reovim_msg_putchar(32, message);
            super::results::reovim_tag_length_advance(taglen);
            let full = super::files::reovim_tag_full_filename(t, frame);
            if !full.is_null() {
                crate::message::reovim_msg_outtrans(full, 5, false, message);
                super::retired::reovim_regex_host.free(full.cast());
            }
            if *m.column > 0 {
                crate::message::reovim_msg_putchar(10, message);
            }
            if *m.interrupt {
                break;
            }
            crate::message::reovim_msg_advance(15, message);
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
                        if (*m.column).wrapping_add(cells(p)) >= *m.columns {
                            crate::message::reovim_msg_putchar(10, message);
                            if *m.interrupt {
                                break;
                            }
                            crate::message::reovim_msg_advance(15, message);
                        }
                        p = crate::message::reovim_msg_outtrans_one(p, hl, false, message)
                            .cast_mut();
                        if *p == b'\t' {
                            crate::message::reovim_msg_puts_hl(
                                c" ".as_ptr().cast(),
                                hl,
                                false,
                                message,
                            );
                            break;
                        }
                        if *p == b':' {
                            hl = 0;
                        }
                    }
                }
                if *m.column > 15 {
                    crate::message::reovim_msg_putchar(10, message);
                    if *m.interrupt {
                        break;
                    }
                    crate::message::reovim_msg_advance(15, message);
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
                if (*m.column).wrapping_add(width) > *m.columns {
                    crate::message::reovim_msg_putchar(10, message);
                }
                if *m.interrupt {
                    break;
                }
                crate::message::reovim_msg_advance(15, message);
                if *p == b'\\' && (*p.add(1) == *(*t).command || *p.add(1) == b'\\') {
                    p = p.add(1);
                }
                if *p == b'\t' {
                    crate::message::reovim_msg_putchar(32, message);
                    p = p.add(1);
                } else {
                    p = crate::message::reovim_msg_outtrans_one(p, 0, false, message).cast_mut();
                }
                if p == end.wrapping_sub(2) && *p == b'$' && *p.add(1) == *(*t).command {
                    break;
                }
                if p == end.wrapping_sub(1) && *p == *(*t).command && matches!(*p, b'/' | b'?') {
                    break;
                }
            }
            if *m.column != 0 && (!*(*m.ui).extensions.add(4) || i < count - 1) {
                crate::message::reovim_msg_putchar(10, message);
            }
            crate::input::os::reovim_os_breakcheck((*m.prompt_input).os);
            i += 1;
        }
        if *m.interrupt {
            *m.interrupt = false;
        }
    }
}
unsafe extern "C" {
    fn atoi(p: *const u8) -> i32;
    fn snprintf(output: *mut u8, capacity: usize, format: *const u8, ...) -> i32;
}
pub(crate) unsafe fn reovim_tag_location_list(
    tag: *const u8,
    count: i32,
    matches: *mut *mut u8,
    frame: *mut c_void,
) -> i32 {
    unsafe {
        let r = &super::retired::reovim_regex_host;
        let v = r.values;
        let mut name = [0u8; 129];
        let fname = r.alloc(super::files::MAX_PATH + 1).cast::<u8>();
        let cmd = r.alloc((COMMAND_SIZE + 1) as usize).cast::<u8>();
        let list = value::reovim_tv_list_alloc(v, 0);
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
            r.free(full.cast());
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
            let d = value::reovim_tv_dict_alloc(v);
            value::reovim_tv_list_append_dict(v, list, d);
            value::reovim_tv_dict_add_str_len(v, d, c"text".as_ptr().cast(), 4, name.as_ptr(), -1);
            value::reovim_tv_dict_add_str_len(v, d, c"filename".as_ptr().cast(), 8, fname, -1);
            value::reovim_tv_dict_add_nr(v, d, c"lnum".as_ptr().cast(), 4, i64::from(line));
            if line == 0 {
                value::reovim_tv_dict_add_str_len(v, d, c"pattern".as_ptr().cast(), 7, cmd, -1);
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
        value::reovim_tv_list_free(v, list);
        r.free(fname.cast());
        r.free(cmd.cast());
        1
    }
}
