//! Open-line composition retains Native cursor/options while owning split/comment decisions.
use super::*;
use crate::value::indent::{self, IndentEditHost};
#[repr(C)]
pub struct OpenHost {
    pub change: *const ChangeHost,
    pub indent: *const IndentEditHost,
    pub state: *mut i32,
    pub original_lines: *const i32,
    pub vr_lines: *mut i32,
    pub insstart: *const Position,
    pub did_ai: *mut bool,
    pub did_si: *mut bool,
    pub can_si: *mut bool,
    pub can_si_back: *mut bool,
    pub ai_column: *mut i32,
    pub end_comment: *mut i32,
    pub splice_pending: *mut i32,
    pub inhibit_delete: *mut i32,
    pub command_flags: *mut i32,
    pub paste: *const i32,
    pub shift_round: *const i32,
    pub buf_cindent: usize,
    pub buf_indentexpr: usize,
    pub buf_copyindent: usize,
    pub force_forward: i32,
    pub lockmarks: i32,
    pub indent_flags: i32,
    pub extmark_undo: i32,
    pub may_si: unsafe extern "C" fn() -> bool,
    pub cinword: unsafe extern "C" fn(*const u8) -> bool,
    pub in_cinkeys: unsafe extern "C" fn(i32, bool) -> bool,
    pub line_white: unsafe extern "C" fn(i32) -> bool,
    pub no_open_comments: unsafe extern "C" fn() -> bool,
    pub line_comment: unsafe extern "C" fn(*mut u8) -> i32,
    pub screen_size: unsafe extern "C" fn(*const u8, i32) -> i32,
    pub cell_size: unsafe extern "C" fn(*const u8) -> i32,
    pub previous_char: unsafe extern "C" fn(*const u8, *const u8) -> *mut u8,
    pub head_offset: unsafe extern "C" fn(*const u8, *const u8) -> i32,
    pub cluster_size: unsafe extern "C" fn(*const u8) -> i32,
    pub composing: unsafe extern "C" fn(i32) -> bool,
    pub prompt_text: unsafe extern "C" fn() -> *mut u8,
    pub column_adjust: unsafe extern "C" fn(i32, i32, i32, i32, i32),
    pub splice:
        unsafe extern "C-unwind" fn(*mut c_void, i32, i32, i32, i32, i64, i32, i32, i64, i32),
    pub prompt_mark: usize,
    pub shift_width: unsafe extern "C" fn(*mut c_void) -> i32,
    pub lisp_expression: unsafe extern "C" fn() -> bool,
    pub lisp_indent: unsafe extern "C-unwind" fn(),
    pub c_indent: unsafe extern "C-unwind" fn(),
    pub white_columns: unsafe extern "C" fn() -> i32,
}
struct Work {
    saved: *mut u8,
    extra: *mut u8,
    extra_len: i32,
    saved_char: u8,
    next: *mut u8,
    leader: *mut u8,
    allocated: *mut u8,
    lead_len: i32,
    new_column: i32,
    new_indent: i32,
    no_si: bool,
    truncate: bool,
    first_char: u8,
}
fn white(c: u8) -> bool {
    c == b' ' || c == b'\t'
}
unsafe fn skip(mut p: *mut u8) -> *mut u8 {
    unsafe {
        while white(*p) {
            p = p.add(1);
        }
        p
    }
}
unsafe fn option(h: &OpenHost, offset: usize) -> i32 {
    unsafe { *field::<i32>(current(&*h.change), offset) }
}
unsafe fn indentation(text: *mut u8, h: &OpenHost) -> i32 {
    unsafe {
        let i = &*h.indent;
        let b = current(&*h.change);
        indent::reovim_indent_size_ts(
            text,
            *field::<i64>(b, i.buf_ts),
            *field::<*mut i32>(b, i.buf_vts),
            h.indent,
        )
    }
}
unsafe fn current_indent(h: &OpenHost) -> i32 {
    unsafe {
        let c = &*h.change;
        indentation(memline::reovim_ml_get((*cursor(c)).line, c.memline), h)
    }
}
unsafe fn lead(text: *mut u8, flags: *mut *mut u8, backward: bool, h: &OpenHost) -> i32 {
    unsafe { leader::reovim_change_leader_length(text, flags, backward, true, h.change) }
}
unsafe fn smart(w: &mut Work, dir: i32, flags: i32, second: i32, do_si: bool, h: &OpenHost) {
    unsafe {
        let c = &*h.change;
        let i = &*h.indent;
        let forward = dir == h.force_forward;
        if flags & 0x40 != 0 {
            w.new_indent = second;
            return;
        }
        if option(h, i.buf_ai) == 0 && !do_si {
            return;
        }
        w.new_indent = indentation(w.saved, h);
        if w.new_indent == 0 && flags & 0x10 == 0 {
            w.new_indent = second;
        }
        if !w.truncate && do_si && *w.saved != 0 && (w.extra.is_null() || w.first_char != b'{') {
            let old = *cursor(c);
            let mut text = w.saved;
            let mut length = if flags & 2 != 0 {
                lead(text, ptr::null_mut(), false, h)
            } else {
                0
            };
            if forward {
                if length == 0 && *text == b'#' {
                    while *text == b'#' && (*cursor(c)).line > 1 {
                        (*cursor(c)).line -= 1;
                        text = memline::reovim_ml_get((*cursor(c)).line, c.memline);
                    }
                    w.new_indent = current_indent(h);
                }
                length = if flags & 2 != 0 {
                    lead(text, ptr::null_mut(), false, h)
                } else {
                    0
                };
                if length > 0 {
                    let mut p = skip(text);
                    if *p == b'/' && *p.add(1) == b'*' {
                        p = p.add(1);
                    }
                    if *p == b'*' {
                        p = p.add(1);
                        while *p != 0 {
                            if *p == b'/' && *p.sub(1) == b'*' {
                                (*cursor(c)).col = p.offset_from(text) as i32;
                                let matched = (i.findmatch)(0);
                                if !matched.is_null() {
                                    (*cursor(c)).line = (*matched).line;
                                    w.new_indent = current_indent(h);
                                    break;
                                }
                                text = memline::reovim_ml_get((*cursor(c)).line, c.memline);
                                p = text.add((*cursor(c)).col as usize);
                            }
                            p = p.add(1);
                        }
                    }
                } else {
                    let mut p = text.add(string_len(text)).sub(1);
                    while p > text && white(*p) {
                        p = p.sub(1);
                    }
                    let last = *p;
                    if last == b'{' || last == b';' {
                        if p > text {
                            p = p.sub(1);
                        }
                        while p > text && white(*p) {
                            p = p.sub(1);
                        }
                    }
                    if *p == b')' {
                        (*cursor(c)).col = p.offset_from(text) as i32;
                        let matched = (i.findmatch)(i32::from(b'('));
                        if !matched.is_null() {
                            (*cursor(c)).line = (*matched).line;
                            w.new_indent = current_indent(h);
                            text = memline::reovim_ml_get((*cursor(c)).line, c.memline);
                        }
                    }
                    if last == b'{' {
                        *h.did_si = true;
                        w.no_si = true;
                    } else if last != b';' && last != b'}' && (h.cinword)(text) {
                        *h.did_si = true;
                    }
                }
            } else {
                if length == 0 && *text == b'#' {
                    let mut backslash = false;
                    while (*text == b'#' || backslash)
                        && (*cursor(c)).line < (*lines(current(c), c)).count
                    {
                        backslash = *text != 0 && *text.add(string_len(text) - 1) == b'\\';
                        (*cursor(c)).line += 1;
                        text = memline::reovim_ml_get((*cursor(c)).line, c.memline);
                    }
                    w.new_indent = if backslash { 0 } else { current_indent(h) };
                }
                if *skip(text) == b'}' {
                    *h.did_si = true;
                } else {
                    *h.can_si_back = true;
                }
            }
            *cursor(c) = old;
        }
        if do_si {
            *h.can_si = true;
        }
        *h.did_ai = true;
    }
}
unsafe fn part(p: &mut *mut u8, out: *mut u8, h: &OpenHost) -> i32 {
    unsafe {
        crate::options::reovim_copy_option_part(
            p,
            out,
            50,
            c",".as_ptr().cast_mut().cast(),
            (*h.change).options,
        ) as i32
    }
}
#[allow(clippy::too_many_arguments)] // Mirrors the open-line option/state boundary.
unsafe fn comment(
    w: &mut Work,
    dir: i32,
    flags: i32,
    second: i32,
    do_si: bool,
    do_cindent: bool,
    did_comment: *mut bool,
    h: &OpenHost,
) {
    unsafe {
        let c = &*h.change;
        let i = &*h.indent;
        let forward = dir == h.force_forward;
        *h.end_comment = 0;
        let mut lead_flags = ptr::null_mut();
        let mut start = 0;
        w.lead_len = if flags & 2 != 0 {
            lead(w.saved, &mut lead_flags, !forward, h)
        } else {
            0
        };
        if flags & 2 != 0
            && w.lead_len == 0
            && option(h, h.buf_cindent) != 0
            && do_cindent
            && forward
            && (!(h.no_open_comments)() || flags & 0x20 != 0)
        {
            start = (h.line_comment)(w.saved);
            if start != i32::MAX {
                w.lead_len = lead(w.saved.add(start as usize), &mut lead_flags, false, h);
                if w.lead_len != 0 {
                    w.lead_len += start;
                    if !did_comment.is_null() {
                        *did_comment = true;
                    }
                }
            }
        }
        if w.lead_len <= 0 {
            return;
        }
        let mut replacement: *mut u8 = ptr::null_mut();
        let mut replacement_len = 0;
        let mut middle = [0u8; 50];
        let mut ending = [0u8; 50];
        let mut comment_end = ptr::null_mut();
        let mut extra_space = false;
        let mut blank = false;
        let mut p = lead_flags;
        while *p != 0 && *p != b':' {
            let flag = *p;
            if flag == b'b' {
                blank = true;
                p = p.add(1);
                continue;
            }
            if flag == b's' || flag == b'm' {
                if flag == b's' {
                    if !forward {
                        w.lead_len = 0;
                        break;
                    }
                    part(&mut p, middle.as_mut_ptr(), h);
                    blank = false;
                }
                while *p != 0 && *p.sub(1) != b':' {
                    if *p == b'b' {
                        blank = true;
                    }
                    p = p.add(1);
                }
                let middle_len = part(&mut p, middle.as_mut_ptr(), h);
                while *p != 0 && *p.sub(1) != b':' {
                    if *p == b'x' {
                        *h.end_comment = -1;
                    }
                    p = p.add(1);
                }
                let n = part(&mut p, ending.as_mut_ptr(), h);
                if *h.end_comment == -1 {
                    *h.end_comment = i32::from(ending[(n - 1) as usize]);
                }
                if forward {
                    p = w.saved.add(w.lead_len as usize);
                    while *p != 0 {
                        // strncmp stops at NUL, including malformed option parts.
                        let mut k = 0;
                        while k < n as usize && *p.add(k) == ending[k] {
                            if ending[k] == 0 {
                                break;
                            }
                            k += 1;
                        }
                        if k == n as usize || (k < n as usize && *p.add(k) == 0 && ending[k] == 0) {
                            comment_end = p;
                            w.lead_len = 0;
                            break;
                        }
                        p = p.add(1);
                    }
                }
                if w.lead_len > 0 {
                    if flag == b's' {
                        replacement = middle.as_mut_ptr();
                        replacement_len = middle_len;
                    }
                    if !white(*w.saved.add(w.lead_len as usize - 1))
                        && ((!w.extra.is_null() && (*cursor(c)).col == w.lead_len)
                            || (w.extra.is_null() && *w.saved.add(w.lead_len as usize) == 0)
                            || blank)
                    {
                        extra_space = true;
                    }
                }
                break;
            }
            if flag == b'e' {
                if forward {
                    comment_end = skip(w.saved);
                    w.lead_len = 0;
                    break;
                }
                let option = *field::<*mut u8>(current(c), c.comments);
                while p > option && *p != b',' {
                    p = p.sub(1);
                }
                replacement = p;
                while replacement > option && *replacement.sub(1) != b':' {
                    replacement = replacement.sub(1);
                }
                replacement_len = p.offset_from(replacement) as i32;
                extra_space = true;
                let mut end = p;
                while *end != 0 && *end != b':' {
                    if *end == b'x' {
                        *h.end_comment = -1;
                    }
                    end = end.add(1);
                }
                if *h.end_comment == -1 {
                    while *end != 0 && *end != b',' {
                        end = end.add(1);
                    }
                    *h.end_comment = i32::from(*end.sub(1));
                }
                break;
            }
            if flag == b'f' {
                if !forward {
                    w.lead_len = 0;
                } else {
                    replacement = c"".as_ptr().cast_mut().cast();
                    replacement_len = 0;
                }
                break;
            }
            p = p.add(1);
        }
        if w.lead_len > 0 {
            let bytes = w.lead_len
                + replacement_len
                + i32::from(extra_space)
                + w.extra_len
                + second.max(0)
                + 1;
            assert!(bytes >= 0);
            w.leader = allocation::reovim_xmalloc(bytes as usize, c.allocation).cast();
            w.allocated = w.leader;
            ptr::copy_nonoverlapping(w.saved, w.leader, w.lead_len as usize);
            *w.leader.add(w.lead_len as usize) = 0;
            for index in 0..start {
                if !white(*w.leader.add(index as usize)) {
                    *w.leader.add(index as usize) = b' ';
                }
            }
            if !replacement.is_null() {
                let mut alignment = 0;
                let mut offset = 0;
                p = lead_flags;
                while *p != 0 && *p != b':' {
                    if *p == b'r' || *p == b'l' {
                        alignment = *p;
                        p = p.add(1);
                    } else if (*p).is_ascii_digit() || *p == b'-' {
                        offset = crate::value::expression::text::reovim_getdigits_int(
                            (*h.indent).text,
                            &mut p,
                            true,
                            0,
                        );
                    } else {
                        p = p.add(1);
                    }
                }
                if alignment == b'r' {
                    p = w.leader.add(w.lead_len as usize - 1);
                    while p > w.leader && white(*p) {
                        p = p.sub(1);
                    }
                    p = p.add(1);
                    let width = (h.screen_size)(replacement, replacement_len);
                    let mut old = 0;
                    let end = p;
                    while old < width && p > w.leader {
                        p = (h.previous_char)(w.leader, p);
                        old += (h.cell_size)(p);
                    }
                    let delta = replacement_len - end.offset_from(p) as i32;
                    if delta != 0 {
                        ptr::copy(
                            end,
                            end.offset(delta as isize),
                            w.leader.add(w.lead_len as usize).offset_from(end) as usize,
                        );
                    }
                    w.lead_len += delta;
                    ptr::copy(replacement, p, replacement_len as usize);
                    if p.add(replacement_len as usize) > w.leader.add(w.lead_len as usize) {
                        *p.add(replacement_len as usize) = 0;
                    }
                    // Avoid manufacturing a pointer before the allocation for the final decrement.
                    while p > w.leader {
                        p = p.sub(1);
                        let mut length = (h.head_offset)(w.leader, p);
                        if length > 1 {
                            p = p.sub(length as usize);
                            if (h.cell_size)(p) > 1 {
                                *p.add(1) = b' ';
                                length -= 1;
                            }
                            ptr::copy(
                                p.add(length as usize + 1),
                                p.add(1),
                                w.leader
                                    .add(w.lead_len as usize)
                                    .offset_from(p.add(length as usize + 1))
                                    as usize,
                            );
                            w.lead_len -= length;
                            *p = b' ';
                        } else if !white(*p) {
                            *p = b' ';
                        }
                    }
                } else {
                    p = skip(w.leader);
                    let width = (h.screen_size)(replacement, replacement_len);
                    let mut bytes = 0;
                    while bytes < w.lead_len && *p.add(bytes as usize) != 0 {
                        let length = (h.cluster_size)(p.add(bytes as usize));
                        if (h.screen_size)(p, bytes + length) > width {
                            break;
                        }
                        bytes += length;
                    }
                    if bytes != replacement_len {
                        ptr::copy(
                            p.add(bytes as usize),
                            p.add(replacement_len as usize),
                            (w.lead_len - bytes - p.offset_from(w.leader) as i32) as usize,
                        );
                        w.lead_len += replacement_len - bytes;
                    }
                    ptr::copy(replacement, p, replacement_len as usize);
                    p = p.add(replacement_len as usize);
                    while p < w.leader.add(w.lead_len as usize) {
                        if !white(*p) {
                            if p.add(1) < w.leader.add(w.lead_len as usize) && *p.add(1) == b'\t' {
                                w.lead_len -= 1;
                                ptr::copy(
                                    p.add(1),
                                    p,
                                    w.leader.add(w.lead_len as usize).offset_from(p) as usize,
                                );
                            } else {
                                let mut length = (h.cluster_size)(p);
                                if length > 1 {
                                    if (h.cell_size)(p) > 1 {
                                        length -= 1;
                                        *p = b' ';
                                        p = p.add(1);
                                    }
                                    ptr::copy(
                                        p.add(length as usize),
                                        p.add(1),
                                        w.leader.add(w.lead_len as usize).offset_from(p) as usize,
                                    );
                                    w.lead_len -= length - 1;
                                }
                                *p = b' ';
                            }
                        }
                        p = p.add(1);
                    }
                    *p = 0;
                }
                if option(h, i.buf_ai) != 0 || do_si {
                    w.new_indent = indentation(w.leader, h);
                }
                if w.new_indent + offset < 0 {
                    offset = -w.new_indent;
                    w.new_indent = 0;
                } else {
                    w.new_indent += offset;
                }
                while offset > 0 && w.lead_len > 0 && *w.leader.add(w.lead_len as usize - 1) == b' '
                {
                    if CStr::from_ptr(skip(w.leader).cast())
                        .to_bytes()
                        .contains(&b'\t')
                    {
                        break;
                    }
                    w.lead_len -= 1;
                    offset -= 1;
                }
                if w.lead_len > 0 && white(*w.leader.add(w.lead_len as usize - 1)) {
                    extra_space = false;
                }
                *w.leader.add(w.lead_len as usize) = 0;
            }
            if extra_space {
                *w.leader.add(w.lead_len as usize) = b' ';
                w.lead_len += 1;
                *w.leader.add(w.lead_len as usize) = 0;
            }
            w.new_column = w.lead_len;
            if w.new_indent != 0 || *h.did_si {
                while w.lead_len != 0 && white(*w.leader) {
                    w.lead_len -= 1;
                    w.new_column -= 1;
                    w.leader = w.leader.add(1);
                }
            }
            *h.did_si = false;
            *h.can_si = false;
        } else if !comment_end.is_null()
            && *comment_end == b'*'
            && *comment_end.add(1) == b'/'
            && (option(h, i.buf_ai) != 0 || do_si)
        {
            let old = *cursor(c);
            (*cursor(c)).col = comment_end.offset_from(w.saved) as i32;
            let matched = (i.findmatch)(0);
            if !matched.is_null() {
                (*cursor(c)).line = (*matched).line;
                w.new_indent = current_indent(h);
            }
            *cursor(c) = old;
        }
    }
}

unsafe fn normal_replace(h: &OpenHost) -> bool {
    unsafe {
        let c = &*h.change;
        *h.state & c.replace_flag != 0 && *h.state & c.virtual_replace_flag == 0
    }
}
unsafe fn save_line(line: i32, h: &OpenHost) -> *mut u8 {
    unsafe {
        let c = &*h.change;
        let text = memline::reovim_ml_get(line, c.memline);
        let len = memline::reovim_ml_get_length(current(c), line, c.memline) as usize;
        let copy = allocation::reovim_xmalloc(len + 1, c.allocation).cast::<u8>();
        ptr::copy_nonoverlapping(text, copy, len);
        *copy.add(len) = 0;
        copy
    }
}
/// # Safety
/// Native cursor, options, replace stack and buffer hosts remain live across ordered edit callbacks.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_change_open_line(
    dir: i32,
    flags: i32,
    second: i32,
    did_comment: *mut bool,
    host: *const OpenHost,
) -> bool {
    unsafe {
        let h = &*host;
        let c = &*h.change;
        let i = &*h.indent;
        let do_si = (h.may_si)();
        let saved_pi = option(h, i.buf_preserveindent);
        let lnum = (*cursor(c)).line;
        let mincol = (*cursor(c)).col + 1;
        let mut w = Work {
            saved: save_line(lnum, h),
            extra: ptr::null_mut(),
            extra_len: 0,
            saved_char: 0,
            next: ptr::null_mut(),
            leader: ptr::null_mut(),
            allocated: ptr::null_mut(),
            lead_len: 0,
            new_column: 0,
            new_indent: 0,
            no_si: false,
            truncate: false,
            first_char: 0,
        };
        if *h.state & c.virtual_replace_flag != 0 {
            w.next = if (*cursor(c)).line < *h.original_lines {
                save_line((*cursor(c)).line + 1, h)
            } else {
                let p = allocation::reovim_xmalloc(1, c.allocation).cast::<u8>();
                *p = 0;
                p
            };
            (c.push_null)();
            (c.push_null)();
            let tail = w.saved.add((*cursor(c)).col as usize);
            (c.push_replaced)(tail, string_len(tail));
            *tail = 0;
        }
        if *h.state & c.insert_flag != 0 && *h.state & c.virtual_replace_flag == 0 {
            w.extra = w.saved.add((*cursor(c)).col as usize);
            if do_si {
                w.first_char = *skip(w.extra);
            }
            w.extra_len = string_len(w.extra) as i32;
            w.saved_char = *w.extra;
            *w.extra = 0;
        }
        super::super::undo::reovim_undo_clear_line(current(c), c.undo);
        *h.did_si = false;
        *h.ai_column = 0;
        w.truncate = dir == h.force_forward && *h.did_ai;
        smart(&mut w, dir, flags, second, do_si, h);
        let do_cindent = *h.paste == 0
            && (option(h, h.buf_cindent) != 0
                || **field::<*mut u8>(current(c), h.buf_indentexpr) != 0)
            && (h.in_cinkeys)(dir, (h.line_white)((*cursor(c)).line))
            && flags & 64 == 0;
        comment(
            &mut w,
            dir,
            flags,
            second,
            do_si,
            do_cindent,
            did_comment,
            h,
        );
        let mut less_cols = 0;
        let mut less_off = 0;
        if !w.extra.is_null() {
            *w.extra = w.saved_char;
            if normal_replace(h) {
                (c.push_null)();
            }
            if option(h, i.buf_ai) != 0 || flags & 1 != 0 {
                while white(*w.extra)
                    && !(h.composing)(crate::utf8::reovim_utf_ptr2char(w.extra.add(1)))
                {
                    if normal_replace(h) {
                        (c.push_replaced)(w.extra, 1);
                    }
                    w.extra = w.extra.add(1);
                    less_off += 1;
                }
            }
            less_cols = w.extra.offset_from(w.saved) as i32;
        } else {
            w.extra = c"".as_ptr().cast_mut().cast();
        }
        if w.lead_len > 0 {
            let mut len = string_len(w.leader);
            if flags & 16 != 0 && second > 0 {
                let padding = second - (w.new_indent + len as i32);
                for _ in 0..padding {
                    *w.leader.add(len) = b' ';
                    len += 1;
                    less_cols -= 1;
                    w.new_column += 1;
                }
            }
            ptr::copy_nonoverlapping(w.extra, w.leader.add(len), string_len(w.extra) + 1);
            w.extra = w.leader;
            *h.did_ai = true;
            less_cols -= w.lead_len;
        } else {
            *h.end_comment = 0;
        }
        *h.splice_pending += 1;
        let old = *cursor(c);
        let old_flags = *h.command_flags;
        let mut prompt_moved = ptr::null_mut();
        let result = 'edit: {
            if dir != h.force_forward {
                let b = current(c);
                if super::super::buffer::reovim_buffer_type(b, 4, c.buffer)
                    && (*cursor(c)).line
                        == (*field::<crate::value::marks::Mark>(b, h.prompt_mark))
                            .position
                            .line
                {
                    let text = memline::reovim_ml_get((*cursor(c)).line, c.memline);
                    let prompt = (h.prompt_text)();
                    let len = string_len(prompt);
                    let bytes = CStr::from_ptr(text.cast()).to_bytes();
                    let prefix = CStr::from_ptr(prompt.cast()).to_bytes();
                    if bytes.starts_with(prefix) {
                        ptr::copy(text.add(len), text, string_len(text.add(len)) + 1);
                        *h.command_flags |= h.lockmarks;
                        memline::reovim_ml_replace_current(
                            (*cursor(c)).line,
                            text,
                            true,
                            c.memline,
                        );
                        let extra = string_len(w.extra);
                        prompt_moved =
                            allocation::reovim_xmalloc(len + extra + 1, c.allocation).cast::<u8>();
                        ptr::copy_nonoverlapping(prompt, prompt_moved, len);
                        ptr::copy_nonoverlapping(w.extra, prompt_moved.add(len), extra + 1);
                        w.extra = prompt_moved;
                    }
                }
                (*cursor(c)).line -= 1;
            }
            let mut appended;
            if *h.state & c.virtual_replace_flag == 0 || old.line >= *h.original_lines {
                if memline::reovim_ml_append_current((*cursor(c)).line, w.extra, 0, 0, c.memline)
                    == 0
                {
                    break 'edit false;
                }
                (c.mark_adjust)((*cursor(c)).line + 1, i32::MAX, 1, 0, 0);
                appended = true;
            } else {
                (*cursor(c)).line += 1;
                if (*cursor(c)).line >= (*h.insstart).line + *h.vr_lines {
                    super::super::undo::reovim_undo_save_cursor(c.undo);
                    *h.vr_lines += 1;
                }
                memline::reovim_ml_replace_current((*cursor(c)).line, w.extra, true, c.memline);
                views::reovim_change_bytes((*cursor(c)).line, 0, c.views);
                (*cursor(c)).line -= 1;
                appended = false;
            }
            *h.inhibit_delete += 1;
            if w.new_indent != 0 || *h.did_si {
                (*cursor(c)).line += 1;
                if *h.did_si {
                    let sw = (h.shift_width)(current(c));
                    if *h.shift_round != 0 {
                        w.new_indent -= w.new_indent % sw;
                    }
                    w.new_indent += sw;
                }
                if option(h, h.buf_copyindent) != 0 {
                    indent::reovim_copy_indent(w.new_indent, w.saved, h.indent);
                    *field::<i32>(current(c), i.buf_preserveindent) = 1;
                } else {
                    indent::reovim_set_indent(w.new_indent, h.indent_flags, h.indent);
                }
                less_cols -= (*cursor(c)).col;
                *h.ai_column = (*cursor(c)).col;
                if normal_replace(h) {
                    for _ in 0..(*cursor(c)).col {
                        (c.push_null)();
                    }
                }
                w.new_column += (*cursor(c)).col;
                if w.no_si {
                    *h.did_si = false;
                }
            }
            *h.inhibit_delete -= 1;
            if normal_replace(h) {
                while w.lead_len > 0 {
                    (c.push_null)();
                    w.lead_len -= 1;
                }
                w.lead_len -= 1;
            }
            *cursor(c) = old;
            if dir == h.force_forward {
                if w.truncate || *h.state & c.insert_flag != 0 {
                    *w.saved.add((*cursor(c)).col as usize) = 0;
                    if w.truncate && flags & 4 == 0 {
                        let mut len = (*cursor(c)).col as usize;
                        while len > 0 && white(*w.saved.add(len - 1)) {
                            len -= 1;
                        }
                        *w.saved.add(len) = 0;
                    }
                    memline::reovim_ml_replace_current(
                        (*cursor(c)).line,
                        w.saved,
                        false,
                        c.memline,
                    );
                    let new_len = string_len(w.saved) as i32;
                    let mut removed = 0;
                    if new_len < (*cursor(c)).col {
                        (c.splice_cols)(
                            current(c),
                            (*cursor(c)).line - 1,
                            new_len,
                            (*cursor(c)).col - new_len,
                            0,
                            h.extmark_undo,
                        );
                        removed = (*cursor(c)).col - new_len;
                    }
                    w.saved = ptr::null_mut();
                    if appended {
                        let added = mincol - 1 + less_off - less_cols;
                        (h.splice)(
                            current(c),
                            lnum - 1,
                            mincol - 1 - removed,
                            0,
                            less_off,
                            i64::from(less_off),
                            1,
                            added,
                            i64::from(1 + added),
                            h.extmark_undo,
                        );
                        views::reovim_change_lines(
                            current(c),
                            (*cursor(c)).line,
                            (*cursor(c)).col,
                            (*cursor(c)).line + 1,
                            1,
                            true,
                            c.views,
                        );
                        appended = false;
                        if flags & 8 != 0 {
                            (h.column_adjust)(
                                (*cursor(c)).line,
                                (*cursor(c)).col + less_off,
                                1,
                                -less_cols,
                                0,
                            );
                        }
                    } else {
                        views::reovim_change_bytes((*cursor(c)).line, (*cursor(c)).col, c.views);
                    }
                }
                (*cursor(c)).line = old.line + 1;
            }
            if appended {
                let extra = memline::reovim_ml_get_length(current(c), (*cursor(c)).line, c.memline);
                (h.splice)(
                    current(c),
                    (*cursor(c)).line - 1,
                    0,
                    0,
                    0,
                    0,
                    1,
                    0,
                    1 + i64::from(extra),
                    h.extmark_undo,
                );
                views::reovim_change_lines(
                    current(c),
                    (*cursor(c)).line,
                    0,
                    (*cursor(c)).line,
                    1,
                    true,
                    c.views,
                );
            }
            *h.splice_pending -= 1;
            (*cursor(c)).col = w.new_column;
            (*cursor(c)).extra = 0;
            let virtual_state = if *h.state & c.virtual_replace_flag != 0 {
                let saved = *h.state;
                *h.state = c.insert_flag;
                saved
            } else {
                0
            };
            if *h.paste == 0 {
                if w.leader.is_null()
                    && !(h.lisp_expression)()
                    && option(h, i.buf_lisp) != 0
                    && option(h, i.buf_ai) != 0
                {
                    (h.lisp_indent)();
                    *h.ai_column = (h.white_columns)();
                } else if do_cindent || (option(h, i.buf_ai) != 0 && (h.lisp_expression)()) {
                    (h.c_indent)();
                    *h.ai_column = (h.white_columns)();
                }
            }
            if virtual_state != 0 {
                *h.state = virtual_state;
            }
            if *h.state & c.virtual_replace_flag != 0 {
                let text = save_line((*cursor(c)).line, h);
                memline::reovim_ml_replace_current((*cursor(c)).line, w.next, false, c.memline);
                (*cursor(c)).col = 0;
                (*cursor(c)).extra = 0;
                reovim_change_insert_string_bytes(text, c);
                allocation::reovim_xfree(text.cast(), c.allocation);
                w.next = ptr::null_mut();
            }
            true
        };
        *field::<i32>(current(c), i.buf_preserveindent) = saved_pi;
        allocation::reovim_xfree(w.saved.cast(), c.allocation);
        allocation::reovim_xfree(w.next.cast(), c.allocation);
        allocation::reovim_xfree(w.allocated.cast(), c.allocation);
        allocation::reovim_xfree(prompt_moved.cast(), c.allocation);
        *h.command_flags = old_flags;
        result
    }
}
