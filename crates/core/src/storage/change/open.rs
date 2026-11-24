//! Open-line composition retains Native cursor/options while owning split/comment decisions.
use super::*;
use crate::value::indent;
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
unsafe fn option(offset: usize) -> i32 {
    unsafe { *field::<i32>(current(&super::retired::reovim_storage_change_host), offset) }
}
unsafe fn indentation(text: *mut u8) -> i32 {
    unsafe {
        let b = current(&super::retired::reovim_storage_change_host);
        indent::reovim_indent_size_ts(
            text,
            *field::<i64>(b, crate::value::indent::retired::B_P_TS),
            *field::<*mut i32>(b, crate::value::indent::retired::B_P_VTS_ARRAY),
            (&raw const super::retired::reovim_indent_edit_host)
                .cast::<crate::value::indent::IndentEditHost>(),
        )
    }
}
unsafe fn current_indent() -> i32 {
    unsafe {
        let c = &super::retired::reovim_storage_change_host;
        indentation(memline::reovim_ml_get((*cursor(c)).line, c.memline()))
    }
}
unsafe fn lead(text: *mut u8, flags: *mut *mut u8, backward: bool) -> i32 {
    unsafe {
        leader::reovim_change_leader_length(
            text,
            flags,
            backward,
            true,
            (&raw const super::retired::reovim_storage_change_host),
        )
    }
}
unsafe fn smart(w: &mut Work, dir: i32, flags: i32, second: i32, do_si: bool) {
    unsafe {
        let c = &super::retired::reovim_storage_change_host;
        let forward = dir == super::retired::FORWARD;
        if flags & 0x40 != 0 {
            w.new_indent = second;
            return;
        }
        if option(crate::value::indent::retired::B_P_AI) == 0 && !do_si {
            return;
        }
        w.new_indent = indentation(w.saved);
        if w.new_indent == 0 && flags & 0x10 == 0 {
            w.new_indent = second;
        }
        if !w.truncate && do_si && *w.saved != 0 && (w.extra.is_null() || w.first_char != b'{') {
            let old = *cursor(c);
            let mut text = w.saved;
            let mut length = if flags & 2 != 0 {
                lead(text, ptr::null_mut(), false)
            } else {
                0
            };
            if forward {
                if length == 0 && *text == b'#' {
                    while *text == b'#' && (*cursor(c)).line > 1 {
                        (*cursor(c)).line -= 1;
                        text = memline::reovim_ml_get((*cursor(c)).line, c.memline());
                    }
                    w.new_indent = current_indent();
                }
                length = if flags & 2 != 0 {
                    lead(text, ptr::null_mut(), false)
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
                                let matched =
                                    (crate::value::indent::retired::native_edit_findmatch)(0);
                                if !matched.is_null() {
                                    (*cursor(c)).line = (*matched).line;
                                    w.new_indent = current_indent();
                                    break;
                                }
                                text = memline::reovim_ml_get((*cursor(c)).line, c.memline());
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
                        let matched =
                            (crate::value::indent::retired::native_edit_findmatch)(i32::from(b'('));
                        if !matched.is_null() {
                            (*cursor(c)).line = (*matched).line;
                            w.new_indent = current_indent();
                            text = memline::reovim_ml_get((*cursor(c)).line, c.memline());
                        }
                    }
                    if last == b'{' {
                        *(&raw mut super::retired::did_si).cast::<bool>() = true;
                        w.no_si = true;
                    } else if last != b';' && last != b'}' && super::retired::cin_is_cinword(text) {
                        *(&raw mut super::retired::did_si).cast::<bool>() = true;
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
                        text = memline::reovim_ml_get((*cursor(c)).line, c.memline());
                    }
                    w.new_indent = if backslash { 0 } else { current_indent() };
                }
                if *skip(text) == b'}' {
                    *(&raw mut super::retired::did_si).cast::<bool>() = true;
                } else {
                    *(&raw mut super::retired::can_si_back).cast::<bool>() = true;
                }
            }
            *cursor(c) = old;
        }
        if do_si {
            *(&raw mut super::retired::can_si).cast::<bool>() = true;
        }
        *(&raw mut super::retired::did_ai).cast::<bool>() = true;
    }
}
unsafe fn part(p: &mut *mut u8, out: *mut u8) -> i32 {
    unsafe {
        crate::options::reovim_copy_option_part(
            p,
            out,
            50,
            c",".as_ptr().cast_mut().cast(),
            super::retired::reovim_storage_change_host.options(),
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
) {
    unsafe {
        let c = &super::retired::reovim_storage_change_host;
        let forward = dir == super::retired::FORWARD;
        *(&raw mut super::retired::end_comment_pending).cast::<i32>() = 0;
        let mut lead_flags = ptr::null_mut();
        let mut start = 0;
        w.lead_len = if flags & 2 != 0 {
            lead(w.saved, &mut lead_flags, !forward)
        } else {
            0
        };
        if flags & 2 != 0
            && w.lead_len == 0
            && option(10184) != 0
            && do_cindent
            && forward
            && (!super::retired::open_no_comments() || flags & 0x20 != 0)
        {
            start = super::retired::check_linecomment(w.saved);
            if start != i32::MAX {
                w.lead_len = lead(w.saved.add(start as usize), &mut lead_flags, false);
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
                    part(&mut p, middle.as_mut_ptr());
                    blank = false;
                }
                while *p != 0 && *p.sub(1) != b':' {
                    if *p == b'b' {
                        blank = true;
                    }
                    p = p.add(1);
                }
                let middle_len = part(&mut p, middle.as_mut_ptr());
                while *p != 0 && *p.sub(1) != b':' {
                    if *p == b'x' {
                        *(&raw mut super::retired::end_comment_pending).cast::<i32>() = -1;
                    }
                    p = p.add(1);
                }
                let n = part(&mut p, ending.as_mut_ptr());
                if *(&raw mut super::retired::end_comment_pending).cast::<i32>() == -1 {
                    *(&raw mut super::retired::end_comment_pending).cast::<i32>() =
                        i32::from(ending[(n - 1) as usize]);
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
                let option = *field::<*mut u8>(current(c), B_P_COM);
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
                        *(&raw mut super::retired::end_comment_pending).cast::<i32>() = -1;
                    }
                    end = end.add(1);
                }
                if *(&raw mut super::retired::end_comment_pending).cast::<i32>() == -1 {
                    while *end != 0 && *end != b',' {
                        end = end.add(1);
                    }
                    *(&raw mut super::retired::end_comment_pending).cast::<i32>() =
                        i32::from(*end.sub(1));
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
            w.leader = allocation::reovim_xmalloc(bytes as usize, c.allocation()).cast();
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
                            (*(&raw const super::retired::reovim_indent_edit_host)
                                .cast::<crate::value::indent::IndentEditHost>())
                            .text,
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
                    let width = super::retired::vim_strnsize(replacement, replacement_len);
                    let mut old = 0;
                    let end = p;
                    while old < width && p > w.leader {
                        p = super::retired::open_previous(w.leader, p);
                        old += super::retired::ptr2cells(p);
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
                        let mut length = super::retired::open_head(w.leader, p);
                        if length > 1 {
                            p = p.sub(length as usize);
                            if super::retired::ptr2cells(p) > 1 {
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
                    let width = super::retired::vim_strnsize(replacement, replacement_len);
                    let mut bytes = 0;
                    while bytes < w.lead_len && *p.add(bytes as usize) != 0 {
                        let length = super::retired::utfc_ptr2len(p.add(bytes as usize));
                        if super::retired::vim_strnsize(p, bytes + length) > width {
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
                                let mut length = super::retired::utfc_ptr2len(p);
                                if length > 1 {
                                    if super::retired::ptr2cells(p) > 1 {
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
                if option(crate::value::indent::retired::B_P_AI) != 0 || do_si {
                    w.new_indent = indentation(w.leader);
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
            if w.new_indent != 0 || *(&raw mut super::retired::did_si).cast::<bool>() {
                while w.lead_len != 0 && white(*w.leader) {
                    w.lead_len -= 1;
                    w.new_column -= 1;
                    w.leader = w.leader.add(1);
                }
            }
            *(&raw mut super::retired::did_si).cast::<bool>() = false;
            *(&raw mut super::retired::can_si).cast::<bool>() = false;
        } else if !comment_end.is_null()
            && *comment_end == b'*'
            && *comment_end.add(1) == b'/'
            && (option(crate::value::indent::retired::B_P_AI) != 0 || do_si)
        {
            let old = *cursor(c);
            (*cursor(c)).col = comment_end.offset_from(w.saved) as i32;
            let matched = (crate::value::indent::retired::native_edit_findmatch)(0);
            if !matched.is_null() {
                (*cursor(c)).line = (*matched).line;
                w.new_indent = current_indent();
            }
            *cursor(c) = old;
        }
    }
}

unsafe fn normal_replace() -> bool {
    unsafe {
        *(&raw mut super::retired::State).cast::<i32>() & MODE_REPLACE_FLAG != 0
            && *(&raw mut super::retired::State).cast::<i32>() & MODE_VREPLACE_FLAG == 0
    }
}
unsafe fn save_line(line: i32) -> *mut u8 {
    unsafe {
        let c = &super::retired::reovim_storage_change_host;
        let text = memline::reovim_ml_get(line, c.memline());
        let len = memline::reovim_ml_get_length(current(c), line, c.memline()) as usize;
        let copy = allocation::reovim_xmalloc(len + 1, c.allocation()).cast::<u8>();
        ptr::copy_nonoverlapping(text, copy, len);
        *copy.add(len) = 0;
        copy
    }
}
/// # Safety
/// Native cursor, options, replace stack and buffer hosts remain live across ordered edit callbacks.
pub unsafe extern "C-unwind" fn reovim_change_open_line(
    dir: i32,
    flags: i32,
    second: i32,
    did_comment: *mut bool,
) -> bool {
    unsafe {
        let c = &super::retired::reovim_storage_change_host;
        let do_si = super::retired::may_do_si();
        let saved_pi = option(crate::value::indent::retired::B_P_PI);
        let lnum = (*cursor(c)).line;
        let mincol = (*cursor(c)).col + 1;
        let mut w = Work {
            saved: save_line(lnum),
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
        if *(&raw mut super::retired::State).cast::<i32>() & MODE_VREPLACE_FLAG != 0 {
            w.next = if (*cursor(c)).line
                < *(&raw const super::retired::orig_line_count).cast::<i32>()
            {
                save_line((*cursor(c)).line + 1)
            } else {
                let p = allocation::reovim_xmalloc(1, c.allocation()).cast::<u8>();
                *p = 0;
                p
            };
            super::retired::replace_push_nul();
            super::retired::replace_push_nul();
            let tail = w.saved.add((*cursor(c)).col as usize);
            super::retired::replace_push(tail, string_len(tail));
            *tail = 0;
        }
        if *(&raw mut super::retired::State).cast::<i32>() & MODE_INSERT != 0
            && *(&raw mut super::retired::State).cast::<i32>() & MODE_VREPLACE_FLAG == 0
        {
            w.extra = w.saved.add((*cursor(c)).col as usize);
            if do_si {
                w.first_char = *skip(w.extra);
            }
            w.extra_len = string_len(w.extra) as i32;
            w.saved_char = *w.extra;
            *w.extra = 0;
        }
        super::super::undo::reovim_undo_clear_line(current(c), c.undo());
        *(&raw mut super::retired::did_si).cast::<bool>() = false;
        *(&raw mut super::retired::ai_col).cast::<i32>() = 0;
        w.truncate =
            dir == super::retired::FORWARD && *(&raw mut super::retired::did_ai).cast::<bool>();
        smart(&mut w, dir, flags, second, do_si);
        let do_cindent = *(&raw const super::retired::p_paste).cast::<i32>() == 0
            && (option(10184) != 0 || **field::<*mut u8>(current(c), 10488) != 0)
            && super::retired::open_cinkeys(dir, super::retired::linewhite((*cursor(c)).line))
            && flags & 64 == 0;
        comment(&mut w, dir, flags, second, do_si, do_cindent, did_comment);
        let mut less_cols = 0;
        let mut less_off = 0;
        if !w.extra.is_null() {
            *w.extra = w.saved_char;
            if normal_replace() {
                super::retired::replace_push_nul();
            }
            if option(crate::value::indent::retired::B_P_AI) != 0 || flags & 1 != 0 {
                while white(*w.extra)
                    && !super::retired::utf_iscomposing_first(crate::utf8::reovim_utf_ptr2char(
                        w.extra.add(1),
                    ))
                {
                    if normal_replace() {
                        super::retired::replace_push(w.extra, 1);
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
            *(&raw mut super::retired::did_ai).cast::<bool>() = true;
            less_cols -= w.lead_len;
        } else {
            *(&raw mut super::retired::end_comment_pending).cast::<i32>() = 0;
        }
        *(&raw mut super::retired::curbuf_splice_pending).cast::<i32>() += 1;
        let old = *cursor(c);
        let old_flags = *(&raw mut super::retired::cmdmod).cast::<i32>();
        let mut prompt_moved = ptr::null_mut();
        let result = 'edit: {
            if dir != super::retired::FORWARD {
                let b = current(c);
                if super::super::buffer::reovim_buffer_type(b, 4, c.buffer())
                    && (*cursor(c)).line
                        == (*field::<crate::value::marks::Mark>(b, 11224))
                            .position
                            .line
                {
                    let text = memline::reovim_ml_get((*cursor(c)).line, c.memline());
                    let prompt = super::retired::prompt_text();
                    let len = string_len(prompt);
                    let bytes = CStr::from_ptr(text.cast()).to_bytes();
                    let prefix = CStr::from_ptr(prompt.cast()).to_bytes();
                    if bytes.starts_with(prefix) {
                        ptr::copy(text.add(len), text, string_len(text.add(len)) + 1);
                        *(&raw mut super::retired::cmdmod).cast::<i32>() |= 2048;
                        memline::reovim_ml_replace_current(
                            (*cursor(c)).line,
                            text,
                            true,
                            c.memline(),
                        );
                        let extra = string_len(w.extra);
                        prompt_moved = allocation::reovim_xmalloc(len + extra + 1, c.allocation())
                            .cast::<u8>();
                        ptr::copy_nonoverlapping(prompt, prompt_moved, len);
                        ptr::copy_nonoverlapping(w.extra, prompt_moved.add(len), extra + 1);
                        w.extra = prompt_moved;
                    }
                }
                (*cursor(c)).line -= 1;
            }
            let mut appended;
            if *(&raw mut super::retired::State).cast::<i32>() & MODE_VREPLACE_FLAG == 0
                || old.line >= *(&raw const super::retired::orig_line_count).cast::<i32>()
            {
                if memline::reovim_ml_append_current((*cursor(c)).line, w.extra, 0, 0, c.memline())
                    == 0
                {
                    break 'edit false;
                }
                super::retired::mark_adjust((*cursor(c)).line + 1, i32::MAX, 1, 0, 0);
                appended = true;
            } else {
                (*cursor(c)).line += 1;
                if (*cursor(c)).line
                    >= (*(&raw const super::retired::Insstart).cast::<Position>()).line
                        + *(&raw mut super::retired::vr_lines_changed).cast::<i32>()
                {
                    super::super::undo::reovim_undo_save_cursor(c.undo());
                    *(&raw mut super::retired::vr_lines_changed).cast::<i32>() += 1;
                }
                memline::reovim_ml_replace_current((*cursor(c)).line, w.extra, true, c.memline());
                views::reovim_change_bytes((*cursor(c)).line, 0, c.views());
                (*cursor(c)).line -= 1;
                appended = false;
            }
            *(&raw mut super::retired::inhibit_delete_count).cast::<i32>() += 1;
            if w.new_indent != 0 || *(&raw mut super::retired::did_si).cast::<bool>() {
                (*cursor(c)).line += 1;
                if *(&raw mut super::retired::did_si).cast::<bool>() {
                    let sw = super::retired::get_sw_value(current(c));
                    if *(&raw const super::retired::p_sr).cast::<i32>() != 0 {
                        w.new_indent -= w.new_indent % sw;
                    }
                    w.new_indent += sw;
                }
                if option(10132) != 0 {
                    indent::reovim_copy_indent(
                        w.new_indent,
                        w.saved,
                        (&raw const super::retired::reovim_indent_edit_host)
                            .cast::<crate::value::indent::IndentEditHost>(),
                    );
                    *field::<i32>(current(c), crate::value::indent::retired::B_P_PI) = 1;
                } else {
                    indent::reovim_set_indent(
                        w.new_indent,
                        10,
                        (&raw const super::retired::reovim_indent_edit_host)
                            .cast::<crate::value::indent::IndentEditHost>(),
                    );
                }
                less_cols -= (*cursor(c)).col;
                *(&raw mut super::retired::ai_col).cast::<i32>() = (*cursor(c)).col;
                if normal_replace() {
                    for _ in 0..(*cursor(c)).col {
                        super::retired::replace_push_nul();
                    }
                }
                w.new_column += (*cursor(c)).col;
                if w.no_si {
                    *(&raw mut super::retired::did_si).cast::<bool>() = false;
                }
            }
            *(&raw mut super::retired::inhibit_delete_count).cast::<i32>() -= 1;
            if normal_replace() {
                while w.lead_len > 0 {
                    super::retired::replace_push_nul();
                    w.lead_len -= 1;
                }
                w.lead_len -= 1;
            }
            *cursor(c) = old;
            if dir == super::retired::FORWARD {
                if w.truncate || *(&raw mut super::retired::State).cast::<i32>() & MODE_INSERT != 0
                {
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
                        c.memline(),
                    );
                    let new_len = string_len(w.saved) as i32;
                    let mut removed = 0;
                    if new_len < (*cursor(c)).col {
                        super::retired::extmark_splice_cols(
                            current(c),
                            (*cursor(c)).line - 1,
                            new_len,
                            (*cursor(c)).col - new_len,
                            0,
                            1,
                        );
                        removed = (*cursor(c)).col - new_len;
                    }
                    w.saved = ptr::null_mut();
                    if appended {
                        let added = mincol - 1 + less_off - less_cols;
                        super::retired::extmark_splice(
                            current(c),
                            lnum - 1,
                            mincol - 1 - removed,
                            0,
                            less_off,
                            less_off as isize,
                            1,
                            added,
                            (1 + added) as isize,
                            1,
                        );
                        views::reovim_change_lines(
                            current(c),
                            (*cursor(c)).line,
                            (*cursor(c)).col,
                            (*cursor(c)).line + 1,
                            1,
                            true,
                            c.views(),
                        );
                        appended = false;
                        if flags & 8 != 0 {
                            super::retired::mark_col_adjust(
                                (*cursor(c)).line,
                                (*cursor(c)).col + less_off,
                                1,
                                -less_cols,
                                0,
                            );
                        }
                    } else {
                        views::reovim_change_bytes((*cursor(c)).line, (*cursor(c)).col, c.views());
                    }
                }
                (*cursor(c)).line = old.line + 1;
            }
            if appended {
                let extra =
                    memline::reovim_ml_get_length(current(c), (*cursor(c)).line, c.memline());
                super::retired::extmark_splice(
                    current(c),
                    (*cursor(c)).line - 1,
                    0,
                    0,
                    0,
                    0,
                    1,
                    0,
                    1 + extra as isize,
                    1,
                );
                views::reovim_change_lines(
                    current(c),
                    (*cursor(c)).line,
                    0,
                    (*cursor(c)).line,
                    1,
                    true,
                    c.views(),
                );
            }
            *(&raw mut super::retired::curbuf_splice_pending).cast::<i32>() -= 1;
            (*cursor(c)).col = w.new_column;
            (*cursor(c)).extra = 0;
            let virtual_state =
                if *(&raw mut super::retired::State).cast::<i32>() & MODE_VREPLACE_FLAG != 0 {
                    let saved = *(&raw mut super::retired::State).cast::<i32>();
                    *(&raw mut super::retired::State).cast::<i32>() = MODE_INSERT;
                    saved
                } else {
                    0
                };
            if *(&raw const super::retired::p_paste).cast::<i32>() == 0 {
                if w.leader.is_null()
                    && !super::retired::use_indentexpr_for_lisp()
                    && option(crate::value::indent::retired::B_P_LISP) != 0
                    && option(crate::value::indent::retired::B_P_AI) != 0
                {
                    super::retired::open_lisp_indent();
                    *(&raw mut super::retired::ai_col).cast::<i32>() = super::retired::open_white();
                } else if do_cindent
                    || (option(crate::value::indent::retired::B_P_AI) != 0
                        && super::retired::use_indentexpr_for_lisp())
                {
                    super::retired::do_c_expr_indent();
                    *(&raw mut super::retired::ai_col).cast::<i32>() = super::retired::open_white();
                }
            }
            if virtual_state != 0 {
                *(&raw mut super::retired::State).cast::<i32>() = virtual_state;
            }
            if *(&raw mut super::retired::State).cast::<i32>() & MODE_VREPLACE_FLAG != 0 {
                let text = save_line((*cursor(c)).line);
                memline::reovim_ml_replace_current((*cursor(c)).line, w.next, false, c.memline());
                (*cursor(c)).col = 0;
                (*cursor(c)).extra = 0;
                reovim_change_insert_string_bytes(text, c);
                allocation::reovim_xfree(text.cast(), c.allocation());
                w.next = ptr::null_mut();
            }
            true
        };
        *field::<i32>(current(c), crate::value::indent::retired::B_P_PI) = saved_pi;
        allocation::reovim_xfree(w.saved.cast(), c.allocation());
        allocation::reovim_xfree(w.next.cast(), c.allocation());
        allocation::reovim_xfree(w.allocated.cast(), c.allocation());
        allocation::reovim_xfree(prompt_moved.cast(), c.allocation());
        *(&raw mut super::retired::cmdmod).cast::<i32>() = old_flags;
        result
    }
}
