//! Tag presentation shares the canonical message, stack, parser and value owners.
use super::{
    Pointers,
    results::ResultHost,
    stack::{Entry, StackHost},
};
use crate::value::{self, marks::MarkHost};
use core::{ffi::c_void, mem::MaybeUninit, ptr};
#[repr(C)]
pub struct DisplayHost {
    pub results: *const ResultHost,
    pub stack: *const StackHost,
    pub marks: *const MarkHost,
    pub quickfix: *const crate::quickfix::lifecycle::LifecycleHost,
    pub preview: *const Entry,
    pub preview_mode: *const i32,
    pub buffer_number: usize,
    pub io: *mut u8,
    pub labels: [*const u8; 3],
    pub highlights: [i32; 3],
    pub priorities: *const *const u8,
    pub priority_mask: i32,
    pub command_size: i32,
}
#[inline]
pub(super) unsafe fn translate(h: &DisplayHost, text: *const u8) -> *const u8 {
    unsafe { ((*(*(*h.results).message).prompt_input).translate)(text) }
}
unsafe fn format(
    h: &DisplayHost,
    mode: i32,
    index: i32,
    match_nr: i32,
    name: *const u8,
    line: i32,
    marker: i32,
) {
    unsafe {
        let cap = (*(*h.results).message).io_capacity;
        let arg = if name.is_null() {
            c"[NULL]".as_ptr().cast()
        } else {
            name
        };
        if mode == 0 {
            snprintf(
                h.io,
                cap,
                c"%c%2d %2d %-15s %5d  ".as_ptr().cast(),
                marker,
                index,
                match_nr,
                arg,
                line,
            );
        } else if mode == 1 {
            *h.io = marker as u8;
            snprintf(h.io.add(1), cap - 1, c"%2d %s ".as_ptr().cast(), index, arg);
        } else {
            snprintf(h.io, cap, c"ltag %s".as_ptr().cast(), arg);
        }
    }
}
unsafe fn stack(h: &DisplayHost) {
    unsafe {
        let f = &*(*h.stack).function;
        let w = (*f.window).cast::<u8>();
        let entries = w.add(f.window_stack).cast::<Entry>();
        let index = *w.add(f.window_index).cast::<i32>();
        let len = *w.add(f.window_length).cast::<i32>();
        let r = &*h.results;
        crate::message::reovim_msg_puts_title(translate(h, h.labels[0]), r.message);
        for i in 0..len {
            let e = entries.add(i as usize);
            if !(*e).name.is_null() {
                let name = crate::value::marks::reovim_fm_getname(&raw mut (*e).mark, 30, h.marks);
                if name.is_null() {
                    continue;
                }
                crate::message::reovim_msg_putchar(10, r.message);
                format(
                    h,
                    0,
                    i + 1,
                    (*e).current.wrapping_add(1),
                    (*e).name,
                    (*e).mark.position.line,
                    if i == index { 62 } else { 32 },
                );
                crate::message::reovim_msg_outtrans(h.io, 0, false, r.message);
                let number = *(*f.buffer).cast::<u8>().add(h.buffer_number).cast::<i32>();
                crate::message::reovim_msg_outtrans(
                    name,
                    if (*e).mark.number == number {
                        h.highlights[0]
                    } else {
                        0
                    },
                    false,
                    r.message,
                );
                ((*f.values).free)(name.cast());
            }
        }
        if index == len {
            crate::message::reovim_msg_puts(c"\n>".as_ptr().cast(), r.message);
        }
    }
}
unsafe fn cells(h: &DisplayHost, p: *const u8) -> i32 {
    unsafe { crate::value::expression::text::reovim_ptr2cells((*(*h.results).message).text, p) }
}
unsafe fn print(
    h: &DisplayHost,
    new_tag: bool,
    use_stack: bool,
    count: i32,
    matches: *mut *mut u8,
    frame: *mut c_void,
) {
    unsafe {
        let r = &*h.results;
        let m = &*r.message;
        let f = &*(*h.stack).function;
        let w = (*f.window).cast::<u8>();
        let entries = w.add(f.window_stack).cast::<Entry>();
        let index = *w.add(f.window_index).cast::<i32>();
        let files = (*(*r.search).collect).files;
        let taghost = &*(*files).tag;
        let mut t = MaybeUninit::<Pointers>::uninit();
        let t = t.as_mut_ptr();
        super::parse_match(taghost, *matches, t);
        let mut taglen = ((*t).name_end.offset_from((*t).name).wrapping_add(2) as i32).max(18);
        if taglen > (*m.columns).wrapping_sub(25) {
            taglen = i32::MAX;
        }
        if *m.column == 0 {
            *m.did_out = false;
        }
        crate::message::reovim_msg_ext_set_kind(c"confirm".as_ptr().cast(), r.message);
        crate::message::reovim_msg_start(r.message);
        crate::message::reovim_msg_puts_hl(
            translate(h, h.labels[1]),
            h.highlights[1],
            false,
            r.message,
        );
        crate::message::reovim_msg_clr_eos(r.message);
        super::results::reovim_tag_length_advance(taglen, h.results);
        crate::message::reovim_msg_puts_hl(
            translate(h, h.labels[2]),
            h.highlights[1],
            false,
            r.message,
        );
        let mut i = 0;
        while i < count && !*m.interrupt {
            let record = *matches.add(i as usize);
            super::parse_match(taghost, record, t);
            let selected = !new_tag
                && ((*h.preview_mode != 0 && i == (*h.preview).current)
                    || (use_stack && i == (*entries.add(index as usize)).current));
            let priority = *h
                .priorities
                .add((i32::from(*record) & h.priority_mask) as usize);
            format(h, 1, i + 1, 0, priority, 0, if selected { 62 } else { 32 });
            crate::message::reovim_msg_puts(h.io, r.message);
            if !(*t).kind.is_null() {
                crate::message::reovim_msg_outtrans_len(
                    (*t).kind,
                    (*t).kind_end.offset_from((*t).kind) as i32,
                    0,
                    false,
                    r.message,
                );
            }
            crate::message::reovim_msg_advance(13, r.message);
            crate::message::reovim_msg_outtrans_len(
                (*t).name,
                (*t).name_end.offset_from((*t).name) as i32,
                h.highlights[1],
                false,
                r.message,
            );
            crate::message::reovim_msg_putchar(32, r.message);
            super::results::reovim_tag_length_advance(taglen, h.results);
            let full = super::files::reovim_tag_full_filename(t, frame, files);
            if !full.is_null() {
                crate::message::reovim_msg_outtrans(full, h.highlights[0], false, r.message);
                ((*taghost.regex).free)(full.cast());
            }
            if *m.column > 0 {
                crate::message::reovim_msg_putchar(10, r.message);
            }
            if *m.interrupt {
                break;
            }
            crate::message::reovim_msg_advance(15, r.message);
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
                    let mut hl = h.highlights[2];
                    while !matches!(*p, 0 | b'\r' | b'\n') {
                        if (*m.column).wrapping_add(cells(h, p)) >= *m.columns {
                            crate::message::reovim_msg_putchar(10, r.message);
                            if *m.interrupt {
                                break;
                            }
                            crate::message::reovim_msg_advance(15, r.message);
                        }
                        p = crate::message::reovim_msg_outtrans_one(p, hl, false, r.message)
                            .cast_mut();
                        if *p == b'\t' {
                            crate::message::reovim_msg_puts_hl(
                                c" ".as_ptr().cast(),
                                hl,
                                false,
                                r.message,
                            );
                            break;
                        }
                        if *p == b':' {
                            hl = 0;
                        }
                    }
                }
                if *m.column > 15 {
                    crate::message::reovim_msg_putchar(10, r.message);
                    if *m.interrupt {
                        break;
                    }
                    crate::message::reovim_msg_advance(15, r.message);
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
                let width = if *p == b'\t' { 1 } else { cells(h, p) };
                if (*m.column).wrapping_add(width) > *m.columns {
                    crate::message::reovim_msg_putchar(10, r.message);
                }
                if *m.interrupt {
                    break;
                }
                crate::message::reovim_msg_advance(15, r.message);
                if *p == b'\\' && (*p.add(1) == *(*t).command || *p.add(1) == b'\\') {
                    p = p.add(1);
                }
                if *p == b'\t' {
                    crate::message::reovim_msg_putchar(32, r.message);
                    p = p.add(1);
                } else {
                    p = crate::message::reovim_msg_outtrans_one(p, 0, false, r.message).cast_mut();
                }
                if p == end.wrapping_sub(2) && *p == b'$' && *p.add(1) == *(*t).command {
                    break;
                }
                if p == end.wrapping_sub(1) && *p == *(*t).command && matches!(*p, b'/' | b'?') {
                    break;
                }
            }
            if *m.column != 0 && (!*(*m.ui).extensions.add(4) || i < count - 1) {
                crate::message::reovim_msg_putchar(10, r.message);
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
unsafe fn list(
    h: &DisplayHost,
    tag: *const u8,
    count: i32,
    matches: *mut *mut u8,
    frame: *mut c_void,
) -> i32 {
    unsafe {
        let files = (*(*(*h.results).search).collect).files;
        let th = &*(*files).tag;
        let r = &*th.regex;
        let v = r.values;
        let mut name = [0u8; 129];
        let fname = (r.alloc)((*files).max_path + 1).cast::<u8>();
        let cmd = (r.alloc)((h.command_size + 1) as usize).cast::<u8>();
        let list = value::reovim_tv_list_alloc(v, 0);
        let mut t = MaybeUninit::<Pointers>::uninit();
        let t = t.as_mut_ptr();
        for i in 0..count {
            super::parse_match(th, *matches.add(i as usize), t);
            let len = ((*t).name_end.offset_from((*t).name) as i32).min(128) as usize;
            ptr::copy_nonoverlapping((*t).name, name.as_mut_ptr(), len);
            name[len] = 0;
            let full = super::files::reovim_tag_full_filename(t, frame, files);
            if full.is_null() {
                continue;
            }
            crate::text::reovim_text_strlcpy(fname, full, (*files).max_path);
            (r.free)(full.cast());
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
                let n = (end.offset_from(start).wrapping_add(1) as i32).min(h.command_size - 5);
                if n >= 0 {
                    // The delimiter scan established this bounded, NUL-free prefix.
                    ptr::copy_nonoverlapping(start, cmd.add(len), n as usize);
                    *cmd.add(len + n as usize) = 0;
                } else {
                    snprintf(
                        cmd.add(len).cast(),
                        (h.command_size + 1 - len as i32) as usize,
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
        format(h, 2, 0, 0, tag, 0, 0);
        crate::quickfix::lifecycle::reovim_qf_set_errors(
            *(*(*h.stack).function).window,
            list,
            i32::from(b' '),
            h.io,
            ptr::null_mut(),
            h.quickfix,
        );
        value::reovim_tv_list_free(v, list);
        (r.free)(fname.cast());
        (r.free)(cmd.cast());
        1
    }
}
macro_rules! export{($name:ident,$inner:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
/// # Safety
/// Native live state, packed tag records, stack ownership and expansion frame must remain valid.
#[allow(dead_code)] pub(crate) unsafe extern "C" fn $name($($arg:$ty,)*host:*const DisplayHost)->$ret{unsafe{$inner(&*host,$($arg),*)}}
};}
export!(reovim_tag_show_stack,stack,()->());
export!(reovim_tag_print_matches,print,(new_tag:bool,use_stack:bool,count:i32,matches:*mut *mut u8,frame:*mut c_void)->());
export!(reovim_tag_location_list,list,(tag:*const u8,count:i32,matches:*mut *mut u8,frame:*mut c_void)->i32);
crate::foundations::layout!(
    reovim_tag_display_layout,
    DisplayHost {
        results,
        stack,
        marks,
        quickfix,
        preview,
        preview_mode,
        buffer_number,
        io,
        labels,
        highlights,
        priorities,
        priority_mask,
        command_size
    }
);
