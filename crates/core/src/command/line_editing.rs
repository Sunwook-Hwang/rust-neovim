//! Line movement, Ex insertion and character display controllers.
use super::{
    lines::Getter,
    normal::NormalCommandHost,
    operations::cursor,
    printing::PrintingHost,
    ranges::{Exarg, lines, read},
};
use crate::{
    allocation::{reovim_xfree, reovim_xmemdupz, reovim_xstrdup, reovim_xstrnsave},
    garray::string_len,
    unicode::reovim_utf_char2bytes,
    utf8::{reovim_utf_ptr2char, reovim_utf_ptr2len},
    value::mbyte::Position,
};
use core::{ffi::c_void, mem, ptr};
#[repr(C)]
pub struct LineEditingHost {
    pub printing: *const PrintingHost,
    pub normal: *const NormalCommandHost,
    pub offsets: *const usize,
    pub ids: *const i32,
    pub io: *mut u8,
    pub io_size: usize,
    pub disable_fold: *mut i32,
    pub append_indent: *mut i32,
    pub wait_return: *mut bool,
    pub lines_left: *mut i32,
    pub line_offset: unsafe extern "C" fn(*mut c_void, i32, *mut i32, bool) -> i32,
    pub adjust_nofold: unsafe extern "C-unwind" fn(i32, i32, i32, i32, i32),
    pub fold_move: unsafe extern "C-unwind" fn(*mut c_void, *mut c_void, i32, i32, i32),
    pub send_changes: unsafe extern "C-unwind" fn(*mut c_void, i32, i64, i64),
    pub delete_flags: unsafe extern "C-unwind" fn(i32, i32) -> i32,
    pub move_message: unsafe extern "C-unwind" fn(i64),
    pub move_extmarks: unsafe extern "C-unwind" fn(
        *mut c_void,
        i32,
        i32,
        isize,
        i32,
        i32,
        isize,
        i32,
        i32,
        isize,
        i32,
    ),
    pub indent: unsafe extern "C" fn(i32) -> i32,
    pub appended: unsafe extern "C-unwind" fn(i32, i32),
    pub appended_mark: unsafe extern "C-unwind" fn(i32, i32),
    pub delete: unsafe extern "C-unwind" fn(i32) -> i32,
    pub check_cursor_line: unsafe extern "C" fn(*mut c_void),
    pub cursor_data: unsafe extern "C" fn() -> *mut u8,
    pub cluster_length: unsafe extern "C" fn(*const u8) -> i32,
    pub fileformat: unsafe extern "C" fn(*const c_void) -> i32,
    pub printable: unsafe extern "C" fn(i32) -> bool,
    pub nonprint: unsafe extern "C" fn(*const c_void, *mut u8, i32),
    pub digraph: unsafe extern "C" fn(i32) -> *mut u8,
    pub composing: unsafe extern "C" fn(i32) -> bool,
    pub scroll_eol: unsafe extern "C-unwind" fn(),
    pub message_start: unsafe extern "C-unwind" fn(),
    pub format_ascii: unsafe extern "C" fn(*mut u8, usize, i32, i32, *const u8, *const u8),
    pub format_unicode: unsafe extern "C" fn(*mut u8, usize, i32, *const u8),
    pub multiline: unsafe extern "C-unwind" fn(*const u8, *mut bool),
    pub clear_message: unsafe extern "C-unwind" fn(),
    pub message_end: unsafe extern "C-unwind" fn() -> bool,
    pub error_move: unsafe extern "C-unwind" fn(),
}
unsafe fn id(h: &LineEditingHost, i: usize) -> i32 {
    unsafe { *h.ids.add(i) }
}
unsafe fn field<T>(p: *mut c_void, i: usize, h: &LineEditingHost) -> *mut T {
    unsafe { p.cast::<u8>().add(*h.offsets.add(i)).cast() }
}
unsafe fn allocation(h: &LineEditingHost) -> *const crate::allocation::AllocationHost {
    unsafe { (*(*(*(*h.printing).range).lookup).arguments).allocation }
}
unsafe fn move_folds(first: i32, last: i32, dest: i32, h: &LineEditingHost) {
    unsafe {
        let r = &*(*h.printing).range;
        let mut tab = *r.first_tab;
        while !tab.is_null() {
            let mut win = if tab == *r.tab {
                *r.first_window
            } else {
                *field::<*mut c_void>(tab, 0, h)
            };
            while !win.is_null() {
                if *field::<*mut c_void>(win, 1, h) == *r.buffer {
                    (h.fold_move)(win, field::<c_void>(win, 2, h), first, last, dest);
                }
                win = read(win, 5, r);
            }
            tab = read(tab, 10, r);
        }
    }
}
/// # Safety
/// Validated ranges and Native undo/line/mark callbacks preserve the buffer lifetime and event ordering.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_do_move(
    first: i32,
    last: i32,
    mut dest: i32,
    host: *const LineEditingHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let p = &*h.printing;
        let r = &*p.range;
        let alloc = allocation(h);
        if dest >= first && dest < last {
            (h.error_move)();
            return 0;
        }
        if dest == first - 1 || dest == last {
            (*cursor(&*p.operations)).line = if dest >= first {
                dest
            } else {
                dest + (last - first) + 1
            };
            return 1;
        }
        let start = (h.line_offset)(*r.buffer, first, ptr::null_mut(), true) as isize;
        let end = (h.line_offset)(*r.buffer, last + 1, ptr::null_mut(), true) as isize;
        let extent = end - start;
        let target = (h.line_offset)(*r.buffer, dest + 1, ptr::null_mut(), true) as isize;
        let count = last - first + 1;
        if (p.save)(dest, dest + 1) == 0 {
            return 0;
        }
        let mut extra = 0;
        for line in first..=last {
            let text = (p.line)(line + extra);
            let len = (p.line_length)(line + extra);
            let copied = reovim_xstrnsave(text, len as usize, alloc);
            (p.append)(dest + line - first, copied, 0, false);
            reovim_xfree(copied.cast(), alloc);
            if dest < first {
                extra += 1;
            }
        }
        let mut last_line = lines(r);
        (h.adjust_nofold)(first, last, last_line - last, 0, id(h, 0));
        *h.disable_fold += 1;
        (p.changed_lines)(
            *r.buffer,
            last_line - count + 1,
            0,
            last_line + 1,
            count,
            false,
        );
        *h.disable_fold -= 1;
        let mut line_offset = 0;
        let mut byte_offset = 0;
        if dest >= last {
            (h.adjust_nofold)(last + 1, dest, -count, 0, id(h, 0));
            move_folds(first, last, dest, h);
            if *p.modifier_flags & id(h, 2) == 0 {
                (*field::<Position>(*r.buffer, 3, h)).line = dest - count + 1;
                (*field::<Position>(*r.buffer, 4, h)).line = dest;
            }
            line_offset = -count;
            byte_offset = -extent;
        } else {
            (h.adjust_nofold)(dest + 1, first - 1, count, 0, id(h, 0));
            move_folds(dest + 1, first - 1, last, h);
            if *p.modifier_flags & id(h, 2) == 0 {
                (*field::<Position>(*r.buffer, 3, h)).line = dest + 1;
                (*field::<Position>(*r.buffer, 4, h)).line = dest + count;
            }
        }
        if *p.modifier_flags & id(h, 2) == 0 {
            (*field::<Position>(*r.buffer, 3, h)).col = 0;
            (*field::<Position>(*r.buffer, 4, h)).col = 0;
        }
        (h.adjust_nofold)(
            last_line - count + 1,
            last_line,
            -(last_line - dest - extra),
            0,
            id(h, 0),
        );
        *h.disable_fold += 1;
        (p.changed_lines)(
            *r.buffer,
            last_line - count + 1,
            0,
            last_line + 1,
            -extra,
            false,
        );
        *h.disable_fold -= 1;
        (h.send_changes)(*r.buffer, dest + 1, i64::from(count), 0);
        if (p.save)(first + extra - 1, last + extra + 1) == 0 {
            return 0;
        }
        for _ in first..=last {
            (h.delete_flags)(first + extra, id(h, 3));
        }
        if *p.busy == 0 && i64::from(count) > *p.report {
            (h.move_message)(i64::from(count));
        }
        (h.move_extmarks)(
            *r.buffer,
            first - 1,
            0,
            start,
            last - first + 1,
            0,
            extent,
            dest + line_offset,
            0,
            target + byte_offset,
            id(h, 1),
        );
        (*cursor(&*p.operations)).line = if dest >= first {
            dest
        } else {
            dest + (last - first) + 1
        };
        if first < dest {
            dest += count + 1;
            last_line = lines(r);
            dest = dest.min(last_line + 1);
            (p.changed_lines)(*r.buffer, first, 0, dest, 0, false);
        } else {
            (p.changed_lines)(*r.buffer, dest + 1, 0, first + count, 0, false);
        }
        (h.send_changes)(*r.buffer, first + extra, 0, i64::from(count));
        1
    }
}
/// # Safety
/// Getter owns each returned line; the Ex stack and buffer remain live while the callback may replace current state.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_append(e: *mut Exarg, host: *const LineEditingHost) {
    unsafe {
        let h = &*host;
        let p = &*h.printing;
        let n = &*h.normal;
        let r = &*p.range;
        let alloc = allocation(h);
        let mut undo = false;
        let mut line = (*e).line2;
        let mut indent = 0;
        let mut empty = *field::<i32>(*r.buffer, 5, h) & id(h, 4) != 0;
        if (*e).forceit != 0 {
            let ai = field::<i32>(*r.buffer, 6, h);
            *ai = i32::from(*ai == 0);
        }
        if (*e).cmdidx != id(h, 5) && *field::<i32>(*r.buffer, 6, h) != 0 && line > 0 {
            *h.append_indent = (h.indent)(line);
        }
        if (*e).cmdidx != id(h, 6) {
            line -= 1;
        }
        if empty && line == 1 {
            line = 0;
        }
        *n.state = id(h, 7);
        if *field::<i64>(*r.buffer, 7, h) == i64::from(id(h, 8)) {
            *n.state |= id(h, 9);
        }
        loop {
            *n.scroll = 1;
            *h.wait_return = false;
            if *field::<i32>(*r.buffer, 6, h) != 0 {
                if *h.append_indent >= 0 {
                    indent = *h.append_indent;
                    *h.append_indent = -1;
                } else if line > 0 {
                    indent = (h.indent)(line);
                }
            }
            let text = if *(*e).arg == b'|' {
                let text = reovim_xstrdup((*e).arg.add(1), alloc);
                *(*e).arg = 0;
                text
            } else if (*e).ea_getline.is_null() {
                if (*e).nextcmd.is_null() {
                    break;
                }
                let mut end = (*e).nextcmd;
                while !matches!(*end, 0 | b'\n') {
                    end = end.add(1);
                }
                let text = reovim_xmemdupz(
                    (*e).nextcmd.cast(),
                    end.offset_from((*e).nextcmd) as usize,
                    alloc,
                )
                .cast::<u8>();
                (*e).nextcmd = if *end != 0 {
                    end.add(1)
                } else {
                    ptr::null_mut()
                };
                text
            } else {
                let saved = *n.state;
                *n.state = id(h, 10);
                let getter: Getter = mem::transmute((*e).ea_getline);
                let text = getter(
                    if (*(*e)
                        .cstack
                        .cast::<crate::ex_eval::cleanup::ConditionalStack>())
                    .loop_level
                        > 0
                    {
                        -1
                    } else {
                        0
                    },
                    (*e).cookie,
                    indent,
                    true,
                );
                *n.state = saved;
                text
            };
            *h.lines_left = *p.rows - 1;
            if text.is_null() {
                break;
            }
            let mut position = text;
            let mut column = 0;
            while indent > column {
                match *position {
                    b' ' => column += 1,
                    b'\t' => column += 8 - column % 8,
                    _ => break,
                }
                position = position.add(1);
            }
            if (*position == b'.' && *position.add(1) == 0)
                || (!undo && (p.save)(line, line + 1 + i32::from(empty)) == 0)
            {
                reovim_xfree(text.cast(), alloc);
                break;
            }
            if *position == 0 {
                *text = 0;
            }
            undo = true;
            (p.append)(line, text, 0, false);
            if empty {
                (h.appended)(line, 1);
            } else {
                (h.appended_mark)(line, 1);
            }
            reovim_xfree(text.cast(), alloc);
            line += 1;
            if empty {
                (h.delete)(2);
                empty = false;
            }
        }
        *n.state = id(h, 11);
        (n.shape)();
        if (*e).forceit != 0 {
            let ai = field::<i32>(*r.buffer, 6, h);
            *ai = i32::from(*ai == 0);
        }
        if *p.modifier_flags & id(h, 2) == 0 {
            let start = field::<Position>(*r.buffer, 3, h);
            let end = field::<Position>(*r.buffer, 4, h);
            (*start).line = if (*e).line2 < lines(r) {
                (*e).line2 + 1
            } else {
                lines(r)
            };
            if (*e).cmdidx != id(h, 6) {
                (*start).line -= 1;
            }
            (*end).line = if (*e).line2 < line {
                line
            } else {
                (*start).line
            };
            (*start).col = 0;
            (*end).col = 0;
        }
        (*cursor(&*p.operations)).line = line;
        (h.check_cursor_line)(*r.window);
        ((*p.operations).begin)(id(h, 12));
        *h.wait_return = false;
        *(*p.operations).no_reprint = true;
    }
}
/// # Safety
/// Cursor data is readable through its cluster; Native display/format callbacks preserve message buffer ownership.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_do_ascii(host: *const LineEditingHost) {
    unsafe {
        let h = &*host;
        let p = &*h.printing;
        let r = &*p.range;
        let data = (h.cursor_data)();
        let len = (h.cluster_length)(data) as usize;
        if len == 0 {
            (p.message)(c"NUL".as_ptr().cast(), 0);
            return;
        }
        let mut clear = true;
        (h.scroll_eol)();
        (h.message_start)();
        let mut character = reovim_utf_ptr2char(data);
        let mut offset = 0;
        if character < 0x80 {
            if character == 10 {
                character = 0;
            }
            let value = if character == 13 && (h.fileformat)(*r.buffer) == id(h, 13) {
                10
            } else {
                character
            };
            let mut extra = [0u8; 20];
            if (h.printable)(character) && !(32..=126).contains(&character) {
                let mut nonprint = [0u8; 7];
                (h.nonprint)(*r.buffer, nonprint.as_mut_ptr(), character);
                let len = string_len(nonprint.as_ptr());
                ptr::copy_nonoverlapping(b"  <".as_ptr(), extra.as_mut_ptr(), 3);
                ptr::copy_nonoverlapping(nonprint.as_ptr(), extra.as_mut_ptr().add(3), len);
                extra[3 + len] = b'>';
            }
            let digraph = (h.digraph)(value);
            (h.format_ascii)(h.io, h.io_size, character, value, extra.as_ptr(), digraph);
            (h.multiline)(h.io, &mut clear);
            offset += reovim_utf_ptr2len(data) as usize;
        }
        while offset < len {
            character = reovim_utf_ptr2char(data.add(offset));
            let mut used = 0;
            if offset > 0 {
                *h.io = b' ';
                used += 1;
            }
            *h.io.add(used) = b'<';
            used += 1;
            if (h.composing)(character) {
                *h.io.add(used) = b' ';
                used += 1;
            }
            used += reovim_utf_char2bytes(character, h.io.add(used)) as usize;
            let digraph = (h.digraph)(character);
            (h.format_unicode)(h.io.add(used), h.io_size - used, character, digraph);
            (h.multiline)(h.io, &mut clear);
            offset += reovim_utf_ptr2len(data.add(offset)) as usize;
        }
        if clear {
            (h.clear_message)();
        }
        (h.message_end)();
    }
}

crate::foundations::layout!(
    reovim_line_editing_host_layout,
    LineEditingHost {
        printing,
        normal,
        offsets,
        ids,
        io,
        io_size,
        disable_fold,
        append_indent,
        wait_return,
        lines_left,
        line_offset,
        adjust_nofold,
        fold_move,
        send_changes,
        delete_flags,
        move_message,
        move_extmarks,
        indent,
        appended,
        appended_mark,
        delete,
        check_cursor_line,
        cursor_data,
        cluster_length,
        fileformat,
        printable,
        nonprint,
        digraph,
        composing,
        scroll_eol,
        message_start,
        format_ascii,
        format_unicode,
        multiline,
        clear_message,
        message_end,
        error_move
    }
);
