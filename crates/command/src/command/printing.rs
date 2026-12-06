//! Ex print/global/align/copy controllers keep cursor and message state in Rust.
use super::{operations::cursor, ranges::Exarg};
use crate::{
    allocation::{reovim_xfree, reovim_xmalloc, reovim_xstrnsave},
    garray::string_len,
    value::mbyte::Position,
};
use core::{ffi::c_void, ptr};
unsafe fn id(i: usize) -> i32 {
    unsafe { *super::ex_cmds_retired::printing_native::ids().add(i) }
}
unsafe fn field<T: Copy>(p: *mut c_void, i: usize) -> T {
    unsafe {
        *p.cast::<u8>()
            .add(*super::ex_cmds_retired::printing_native::offsets().add(i))
            .cast::<T>()
    }
}
unsafe fn slot<T>(p: *mut c_void, i: usize) -> *mut T {
    unsafe {
        p.cast::<u8>()
            .add(*super::ex_cmds_retired::printing_native::offsets().add(i))
            .cast()
    }
}
unsafe fn window() -> *mut c_void {
    unsafe { *super::ranges::window() }
}
unsafe fn buffer() -> *mut c_void {
    unsafe { *super::ranges::buffer() }
}
unsafe fn position() -> *mut Position {
    unsafe { cursor() }
}
/// # Safety
/// Native print services borrow the current line only for the duration of each callback.
pub(crate) unsafe extern "C-unwind" fn reovim_print_line_body(line: i32, number: bool, list: bool) {
    unsafe {
        let mut text = [0u8; 30];
        if field::<i32>(window(), 0) != 0 || number {
            let width =
                crate::upcalls_l6_screen::reovim_upcall_l6s_number_width(window()).max(0) as usize;
            let formatted = format!("{line:>width$} ");
            let n = formatted.len().min(text.len() - 1);
            text[..n].copy_from_slice(&formatted.as_bytes()[..n]);
            text[n] = 0;
            crate::message::reovim_msg_puts_hl(text.as_ptr(), id(7), false);
        }
        crate::message::reovim_msg_prt_line(crate::storage::memline::reovim_ml_get(line), list);
    }
}
/// # Safety
/// Message globals are refreshed across Native callbacks and filtering retains early-return behavior.
pub(crate) unsafe extern "C-unwind" fn reovim_print_line(
    line: i32,
    number: bool,
    list: bool,
    first: bool,
) {
    unsafe {
        let saved = *super::ex_cmds_retired::printing_native::silent();
        if crate::message::reovim_message_filtered(crate::storage::memline::reovim_ml_get(line)) {
            return;
        }
        *super::ex_cmds_retired::printing_native::silent() = false;
        *super::ex_cmds_retired::printing_native::info() = true;
        if (*super::ex_cmds_retired::printing_native::busy() == 0
            || *super::ex_cmds_retired::printing_native::need_kind())
            && first
        {
            crate::message::reovim_msg_start();
            crate::message::reovim_msg_ext_set_kind(c"list_cmd".as_ptr().cast());
            *super::ex_cmds_retired::printing_native::need_kind() = false;
        } else if !saved {
            crate::message::msg_putchar(i32::from(b'\n'));
        }
        reovim_print_line_body(line, number, list);
        if saved {
            crate::message::msg_putchar(i32::from(b'\n'));
            *super::ex_cmds_retired::printing_native::silent() = saved;
        }
        *super::ex_cmds_retired::printing_native::info() = false;
    }
}
/// # Safety
/// The cursor line is temporarily writable and remains borrowed until width/tab checks return.
pub(crate) unsafe extern "C-unwind" fn reovim_align_line_length(has_tab: *mut i32) -> i32 {
    unsafe {
        let line = super::ex_cmds_retired::get_cursor_line_ptr();
        if *line == 0 {
            return 0;
        }
        let first = crate::text::reovim_text_skipwhite(line);
        let mut last = first.add(string_len(first));
        while last > first && matches!(*last.sub(1), b' ' | b'\t') {
            last = last.sub(1);
        }
        let saved = *last;
        *last = 0;
        let len = super::ex_cmds_retired::reovim_linetabsize_str(line);
        if !has_tab.is_null() {
            *has_tab = i32::from(
                !crate::text_unicode::reovim_text_strchr(first, i32::from(b'\t')).is_null(),
            );
        }
        *last = saved;
        len
    }
}
/// # Safety
/// Substitute counters and messaging services follow Native report and interrupt contracts.
pub(crate) unsafe extern "C-unwind" fn reovim_sub_message(count_only: bool) -> bool {
    unsafe {
        if ((i64::from(*super::ex_cmds_retired::printing_native::substitutions())
            > *super::ex_cmds_retired::printing_native::report()
            && (*super::ex_cmds_retired::printing_native::key_typed()
                || *super::ex_cmds_retired::printing_native::sub_lines() > 1
                || *super::ex_cmds_retired::printing_native::report() < 1))
            || count_only)
            && crate::message::reovim_messaging()
        {
            let subs = i64::from(*super::ex_cmds_retired::printing_native::substitutions());
            let lines = i64::from(*super::ex_cmds_retired::printing_native::sub_lines());
            let noun = if count_only {
                if subs == 1 { "match" } else { "matches" }
            } else if subs == 1 {
                "substitution"
            } else {
                "substitutions"
            };
            let line_word = if lines == 1 { "line" } else { "lines" };
            let prefix = if *super::ex_cmds_retired::printing_native::interrupted() {
                "(Interrupted) "
            } else {
                ""
            };
            let formatted = format!("{prefix}{subs} {noun} on {lines} {line_word}");
            let dst = core::slice::from_raw_parts_mut(
                super::ex_cmds_retired::printing_native::message_buffer(),
                super::ex_cmds_retired::MSG_BUF_LEN,
            );
            crate::message::copy_fixed_message(dst, formatted.as_bytes());
            if crate::message::reovim_msg(
                super::ex_cmds_retired::printing_native::message_buffer(),
                0,
            ) {
                crate::message::reovim_set_keep_msg(
                    super::ex_cmds_retired::printing_native::message_buffer(),
                    0,
                );
            }
            return true;
        }
        if *super::ex_cmds_retired::printing_native::interrupted() {
            crate::message::emsg((&raw const crate::startup::globals_retired::e_interr).cast());
            return true;
        }
        false
    }
}
/// # Safety
/// Exarg and live cursor/buffer fields are refreshed after indent/undo callbacks.
pub(crate) unsafe extern "C-unwind" fn reovim_ex_align(e: *mut Exarg) {
    unsafe {
        if field::<i32>(window(), 1) != 0 {
            if (*e).cmdidx == id(0) {
                (*e).cmdidx = id(1);
            } else if (*e).cmdidx == id(1) {
                (*e).cmdidx = id(0);
            }
        }
        use crate::ffi::libc_ext::atoi;
        let mut width = atoi((*e).arg);
        let saved = *position();
        let mut indent = 0;
        if (*e).cmdidx == id(1) {
            if width >= 0 {
                indent = width;
            }
        } else {
            if width <= 0 {
                width = field::<i64>(buffer(), 2) as i32;
            }
            if width == 0 && field::<i64>(buffer(), 3) > 0 {
                width = field::<i32>(window(), 4) - field::<i64>(buffer(), 3) as i32;
            }
            if width <= 0 {
                width = 80;
            }
        }
        if crate::storage::undo::reovim_undo_save_current((*e).line1 - 1, (*e).line2 + 1) == 0 {
            return;
        }
        (*position()).line = (*e).line1;
        while (*position()).line <= (*e).line2 {
            let mut new_indent;
            if (*e).cmdidx == id(1) {
                new_indent = indent;
            } else {
                let mut tab = 0;
                let len = reovim_align_line_length(if (*e).cmdidx == id(0) {
                    &mut tab
                } else {
                    ptr::null_mut()
                }) - super::ex_cmds_retired::get_indent();
                if len <= 0 {
                    (*position()).line += 1;
                    continue;
                }
                if (*e).cmdidx == id(2) {
                    new_indent = (width - len) / 2;
                } else {
                    new_indent = width - len;
                    if tab != 0 {
                        while new_indent > 0 {
                            super::ex_cmds_retired::set_indent(new_indent, 0);
                            if reovim_align_line_length(ptr::null_mut()) <= width {
                                loop {
                                    new_indent += 1;
                                    super::ex_cmds_retired::set_indent(new_indent, 0);
                                    if reovim_align_line_length(ptr::null_mut()) > width {
                                        break;
                                    }
                                }
                                new_indent -= 1;
                                break;
                            }
                            new_indent -= 1;
                        }
                    }
                }
            }
            super::ex_cmds_retired::set_indent(new_indent.max(0), 0);
            (*position()).line += 1;
        }
        crate::storage::change::views::changed_lines(
            buffer(),
            (*e).line1,
            0,
            (*e).line2 + 1,
            0,
            true,
        );
        *position() = saved;
        crate::command::ex_docmd_retired::beginline(id(6));
    }
}
/// # Safety
/// Undo/append callbacks preserve borrowed source line lifetimes and refresh current cursor.
pub(crate) unsafe extern "C-unwind" fn reovim_ex_copy(
    mut first: i32,
    mut last: i32,
    destination: i32,
) {
    unsafe {
        let count = last - first + 1;
        if *super::ex_cmds_retired::printing_native::modifier_flags() & id(5) == 0 {
            (*slot::<Position>(buffer(), 5)).line = destination + 1;
            (*slot::<Position>(buffer(), 6)).line = destination + count;
            (*slot::<Position>(buffer(), 6)).col = 0;
            (*slot::<Position>(buffer(), 5)).col = 0;
        }
        if crate::storage::undo::reovim_undo_save_current(destination, destination + 1) == 0 {
            return;
        }
        (*position()).line = destination;
        while first <= last {
            let line = crate::storage::memline::reovim_ml_get(first);
            let len = crate::storage::memline::reovim_ml_length(first);
            let copy = reovim_xstrnsave(line, len as usize);
            crate::storage::memline::reovim_ml_append_current((*position()).line, copy, 0, 0);
            reovim_xfree(copy.cast());
            if first == destination {
                first = (*position()).line;
            }
            first += 1;
            if (*position()).line < first {
                first += 1;
            }
            if (*position()).line < last {
                last += 1;
            }
            (*position()).line += 1;
        }
        crate::storage::change::reovim_change_line_marks(destination, count, false);
        if *super::ex_cmds_retired::printing_native::visual_active() {
            super::ex_cmds_retired::check_pos(
                buffer(),
                super::ex_cmds_retired::printing_native::visual(),
            );
        }
        crate::message::reovim_msgmore(count);
    }
}
/// # Safety
/// Marked-line iteration and command execution may mutate current buffer/window state.
pub(crate) unsafe extern "C-unwind" fn reovim_global_execute_one(cmd: *mut u8, line: i32) {
    unsafe {
        (*position()).line = line;
        (*position()).col = 0;
        super::services::command(
            if *cmd == 0 || *cmd == b'\n' {
                c"p".as_ptr().cast_mut().cast()
            } else {
                cmd
            },
            None,
            ptr::null_mut(),
            id(11),
        );
    }
}
/// # Safety
/// Current buffer may change during global commands; line delta is reported only for the original buffer.
pub(crate) unsafe extern "C-unwind" fn reovim_global_execute(cmd: *mut u8) {
    unsafe {
        let original = buffer();
        crate::command::ex_docmd_retired::setpcmark();
        *super::ex_cmds_retired::printing_native::did_out() = true;
        *super::ex_cmds_retired::printing_native::substitutions() = 0;
        *super::ex_cmds_retired::printing_native::sub_lines() = 0;
        *super::ex_cmds_retired::printing_native::need_kind() = true;
        *super::ex_cmds_retired::printing_native::need_begin() = 0;
        *super::ex_cmds_retired::printing_native::busy() = 1;
        let old_count = super::ranges::lines();
        loop {
            // Native polling/command callbacks can mutate the shared interrupt flag.
            if *super::ex_cmds_retired::printing_native::interrupted() {
                break;
            }
            let line = crate::storage::memline::reovim_ml_first_marked();
            if line == 0 || *super::ex_cmds_retired::printing_native::busy() != 1 {
                break;
            }
            reovim_global_execute_one(cmd, line);
            crate::command::ex_docmd_retired::os_breakcheck();
        }
        *super::ex_cmds_retired::printing_native::busy() = 0;
        if *super::ex_cmds_retired::printing_native::need_begin() != 0 {
            crate::command::ex_docmd_retired::beginline(id(6));
        } else {
            super::ex_cmds_retired::check_cursor(window());
        }
        super::ex_cmds_retired::changed_line_abv_curs();
        if *super::ex_cmds_retired::printing_native::message_col() == 0
            && *super::ex_cmds_retired::printing_native::scrolled() == 0
        {
            *super::ex_cmds_retired::printing_native::did_out() = false;
        }
        if !reovim_sub_message(false) && buffer() == original {
            crate::message::reovim_msgmore(super::ranges::lines() - old_count);
        }
    }
}
/// # Safety
/// Preview-window globals and option services retain Native split/entry contracts.
pub unsafe extern "C-unwind" fn reovim_tag_prepare_preview(undo: bool) -> bool {
    unsafe {
        if field::<i32>(window(), 7) != 0 {
            return false;
        }
        let mut w = *super::ranges::first_window();
        while !w.is_null() {
            if field::<i32>(w, 7) != 0 {
                crate::command::ex_docmd_retired::win_enter(w, undo);
                return false;
            }
            w = super::ranges::read(w, 5);
        }
        let size = (*super::navigation::tag_preview()).max(0);
        if super::help::retired::win_split(size, 0) == 0 {
            return false;
        }
        for index in [7, 8] {
            *slot::<i32>(window(), index) = 1;
        }
        for index in [9, 10, 11] {
            *slot::<i32>(window(), index) = 0;
        }
        super::help::retired::reovim_help_native_set_option(id(8), c"0".as_ptr().cast(), 0, id(9));
        true
    }
}
/// # Safety
/// Swap-command allocations and variable setter retain original borrowed lifetime contracts.
pub(crate) unsafe extern "C-unwind" fn reovim_set_swapcommand(command: *mut u8, line: i32) -> bool {
    unsafe {
        if (command.is_null() && line <= 0) || *super::ex_cmds_retired::get_vim_var_str(id(10)) != 0
        {
            return false;
        }
        let size = if command.is_null() {
            30
        } else {
            string_len(command) + 3
        };
        let text = reovim_xmalloc(size).cast::<u8>();
        let dst = core::slice::from_raw_parts_mut(text, size);
        let len = if command.is_null() {
            let formatted = format!("{}G", i64::from(line));
            crate::message::copy_fixed_message(dst, formatted.as_bytes())
        } else {
            let cmd_bytes = core::slice::from_raw_parts(command, string_len(command));
            let mut buf = Vec::with_capacity(cmd_bytes.len() + 2);
            buf.push(b':');
            buf.extend_from_slice(cmd_bytes);
            buf.push(b'\r');
            crate::message::copy_fixed_message(dst, &buf)
        };
        crate::value::expression::evaluator::reovim_set_vim_var_string(id(10), text, len as isize);
        reovim_xfree(text.cast());
        true
    }
}
/// # Safety
/// Ex ranges satisfy Native line arithmetic constraints; cursor/message state remains live.
pub(crate) unsafe extern "C-unwind" fn reovim_ex_z(e: *mut Exarg) {
    unsafe {
        let line = (*e).line2;
        let mut size = if (*e).forceit != 0 {
            i64::from(*super::ex_cmds_retired::printing_native::rows()) - 1
        } else if *super::ranges::first_window() == *super::navigation::last_window() {
            field::<i64>(window(), 12) * 2
        } else {
            i64::from(field::<i32>(window(), 13)) - 3
        };
        size = size.max(1);
        let kind = (*e).arg;
        let mut p = kind;
        if matches!(*kind, b'-' | b'+' | b'=' | b'^' | b'.') {
            p = p.add(1);
        }
        while matches!(*p, b'-' | b'+') {
            p = p.add(1);
        }
        if *p != 0 {
            if !(*p).is_ascii_digit() {
                crate::message::emsg(c"E144: Non-numeric argument to :z".as_ptr().cast());
                return;
            }
            use crate::ffi::libc_ext::atol;
            size = atol(p) as i64;
            let cap = 2 * super::ranges::lines();
            if size > i64::from(cap) || size < 0 {
                size = i64::from(cap);
            }
            *super::ex_cmds_retired::printing_native::window_height() = i64::from(size as i32);
            if *kind == b'=' {
                size += 2;
            }
        }
        if *kind == b'-' || *kind == b'+' {
            p = kind.add(1);
            while *p == *kind {
                p = p.add(1);
            }
        }
        let size = size as i32;
        let distance = p.offset_from(kind) as i32;
        let (mut start, mut end, mut target, separators) = match *kind {
            b'-' => {
                let start = line - size * distance + 1;
                (start, start + size - 1, start + size - 1, false)
            }
            b'=' => (
                line - (size + 1) / 2 + 1,
                line + (size + 1) / 2 - 1,
                line,
                true,
            ),
            b'^' => (line - size * 2, line - size, line - size, false),
            b'.' => {
                let end = line + (size + 1) / 2 - 1;
                (line - (size + 1) / 2 + 1, end, end, false)
            }
            _ => {
                let start = line
                    + if *kind == b'+' {
                        size * (distance - 1) + 1
                    } else if (*e).addr_count == 0 {
                        1
                    } else {
                        0
                    };
                (start, start + size - 1, start + size - 1, false)
            }
        };
        start = start.max(1);
        end = end.min(super::ranges::lines());
        target = target.max(1).min(super::ranges::lines());
        for n in start..=end {
            if separators && n == line {
                separator();
            }
            reovim_print_line(
                n,
                (*e).flags & id(3) != 0,
                (*e).flags & id(4) != 0,
                n == start,
            );
            if separators && n == line {
                separator();
            }
        }
        if (*position()).line != target {
            (*position()).line = target;
            (*position()).col = 0;
        }
        *super::operations::no_reprint() = true;
    }
}
unsafe fn separator() {
    unsafe {
        crate::message::msg_putchar(i32::from(b'\n'));
        let mut j = 1;
        while j < *super::ex_cmds_retired::printing_native::columns() {
            crate::message::msg_putchar(i32::from(b'-'));
            j += 1;
        }
    }
}
/// # Safety
/// Strings are terminated; locale and case globals are consulted for every comparison.
pub(crate) unsafe extern "C-unwind" fn reovim_sort_string_compare(
    a: *const c_void,
    b: *const c_void,
) -> i32 {
    unsafe {
        use crate::ffi::libc_ext::strcoll;
        if *super::ex_cmds_retired::printing_native::locale_sort() {
            strcoll(a.cast(), b.cast())
        } else if *super::ex_cmds_retired::printing_native::ignore_case_sort() {
            super::help::retired::strcasecmp(a.cast(), b.cast())
        } else {
            super::help::retired::strcmp(a.cast(), b.cast())
        }
    }
}

/// # Safety
/// Exarg ranges are validated by Native; deletion callbacks may update live buffer state.
pub(crate) unsafe extern "C-unwind" fn reovim_ex_change(e: *mut Exarg) {
    unsafe {
        if (*e).line2 >= (*e).line1
            && crate::storage::undo::reovim_undo_save_current((*e).line1 - 1, (*e).line2 + 1) == 0
        {
            return;
        }
        let auto = field::<i32>(buffer(), 14) != 0;
        if if (*e).forceit != 0 { !auto } else { auto } {
            *super::ex_cmds_retired::printing_native::append_indent() =
                super::ex_cmds_retired::get_indent_lnum((*e).line1);
        }
        let mut line = (*e).line2;
        while line >= (*e).line1 {
            if field::<i32>(buffer(), 15) & id(15) != 0 {
                break;
            }
            crate::storage::memline::reovim_ml_delete_current((*e).line1, 0);
            line -= 1;
        }
        super::ex_cmds_retired::check_cursor_lnum(window());
        crate::storage::change::reovim_change_line_marks((*e).line1, (*e).line2 - line, true);
        (*e).line2 = (*e).line1;
        super::ex_cmds_retired::retired_ex_append(e);
    }
}
/// # Safety
/// Pattern, replacement and command are terminated strings; Native services borrow them synchronously.
pub(crate) unsafe extern "C-unwind" fn reovim_sub_join_lines(
    e: *mut Exarg,
    pat: *mut u8,
    len: usize,
    sub: *const u8,
    cmd: *const u8,
    save: bool,
    keep: bool,
) -> bool {
    unsafe {
        if pat.is_null()
            || *pat != b'\\'
            || *pat.add(1) != b'n'
            || *pat.add(2) != 0
            || *sub != 0
            || (*cmd != 0 && (*cmd.add(1) != 0 || !matches!(*cmd, b'g' | b'l' | b'p' | b'#')))
        {
            return false;
        }
        if (*e).skip != 0 {
            return true;
        }
        (*position()).line = (*e).line1;
        match *cmd {
            b'l' => (*e).flags = id(4),
            b'#' => (*e).flags = id(3),
            b'p' => (*e).flags = id(14),
            _ => {}
        }
        let count = (*e).line2 - (*e).line1 + 1 + i32::from((*e).line2 < super::ranges::lines());
        if count > 1 {
            crate::command::ex_docmd_retired::do_join(count as usize, false, true, false, true);
            *super::ex_cmds_retired::printing_native::substitutions() = count - 1;
            *super::ex_cmds_retired::printing_native::sub_lines() = 1;
            reovim_sub_message(false);
            super::operations::reovim_ex_may_print(e);
        }
        if save {
            if !keep {
                super::ex_cmds_retired::save_re_pat(
                    id(12),
                    pat,
                    len,
                    i32::from(crate::options::magic_isset()),
                );
            }
            super::ex_cmds_retired::add_to_history(id(13), pat, len, true, 0);
        }
        true
    }
}
