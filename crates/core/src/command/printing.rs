//! Ex print/global/align/copy controllers keep cursor and message state in Rust.
use super::{
    help::HelpHost,
    navigation::NavigationHost,
    operations::{OperationHost, cursor},
    ranges::{Exarg, RangeHost},
    services::ServiceHost,
};
use crate::{
    allocation::{reovim_xfree, reovim_xmalloc, reovim_xstrnsave},
    garray::string_len,
    value::mbyte::Position,
};
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct PrintingHost {
    pub range: *const RangeHost,
    pub operations: *const OperationHost,
    pub navigation: *const NavigationHost,
    pub help: *const HelpHost,
    pub services: *const ServiceHost,
    pub offsets: *const usize,
    pub ids: *const i32,
    pub silent: *mut bool,
    pub info: *mut bool,
    pub busy: *mut i32,
    pub need_kind: *mut bool,
    pub need_begin: *mut i32,
    pub did_out: *mut bool,
    pub message_col: *const i32,
    pub scrolled: *const i32,
    pub report: *const i64,
    pub key_typed: *const bool,
    pub interrupted: *const bool,
    pub substitutions: *mut i32,
    pub sub_lines: *mut i32,
    pub message_buffer: *mut u8,
    pub message_capacity: usize,
    pub rows: *const i32,
    pub columns: *const i32,
    pub window_height: *mut i64,
    pub modifier_flags: *const i32,
    pub visual_active: *const bool,
    pub visual: *mut Position,
    pub locale_sort: *const bool,
    pub ignore_case_sort: *const bool,
    pub cursor_line: unsafe extern "C" fn() -> *mut u8,
    pub line_width: unsafe extern "C" fn(*mut u8) -> i32,
    pub indent: unsafe extern "C" fn() -> i32,
    pub set_indent: unsafe extern "C" fn(i32, i32) -> bool,
    pub check_position: unsafe extern "C" fn(*mut c_void, *mut Position),
    pub check_cursor: unsafe extern "C" fn(*mut c_void),
    pub changed_above: unsafe extern "C" fn(),
    pub variable: unsafe extern "C" fn(i32) -> *mut u8,
    pub append_indent: *mut i32,
    pub indent_line: unsafe extern "C" fn(i32) -> i32,
    pub check_cursor_line: unsafe extern "C" fn(*mut c_void),
    pub append_command: unsafe extern "C-unwind" fn(*mut Exarg),
    pub save_pattern: unsafe extern "C" fn(i32, *mut u8, usize, i32),
    pub history: unsafe extern "C" fn(i32, *const u8, usize, bool, i32),
}
unsafe fn id(h: &PrintingHost, i: usize) -> i32 {
    unsafe { *h.ids.add(i) }
}
unsafe fn field<T: Copy>(p: *mut c_void, i: usize, h: &PrintingHost) -> T {
    unsafe { *p.cast::<u8>().add(*h.offsets.add(i)).cast::<T>() }
}
unsafe fn slot<T>(p: *mut c_void, i: usize, h: &PrintingHost) -> *mut T {
    unsafe { p.cast::<u8>().add(*h.offsets.add(i)).cast() }
}
unsafe fn window(h: &PrintingHost) -> *mut c_void {
    unsafe { *(*h.range).window }
}
unsafe fn buffer(h: &PrintingHost) -> *mut c_void {
    unsafe { *(*h.range).buffer }
}
unsafe fn position(h: &PrintingHost) -> *mut Position {
    unsafe { cursor(&*h.operations) }
}
unsafe fn allocation(h: &PrintingHost) -> *const crate::allocation::AllocationHost {
    unsafe { (*(*(*h.range).lookup).arguments).allocation }
}
/// # Safety
/// Native print services borrow the current line only for the duration of each callback.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_print_line_body(
    line: i32,
    number: bool,
    list: bool,
    host: *const PrintingHost,
) {
    unsafe {
        let h = &*host;
        let msg_host = (*crate::host_tables::ui()).messages;
        let mut text = [0u8; 30];
        if field::<i32>(window(h), 0, h) != 0 || number {
            let width = crate::screen::reovim_number_width(window(h), crate::host_tables::screen())
                .max(0) as usize;
            let formatted = format!("{line:>width$} ");
            let n = formatted.len().min(text.len() - 1);
            text[..n].copy_from_slice(&formatted.as_bytes()[..n]);
            text[n] = 0;
            crate::message::reovim_msg_puts_hl(text.as_ptr(), id(h, 7), false, msg_host);
        }
        crate::message::reovim_msg_prt_line(
            crate::storage::memline::reovim_ml_get(line, crate::host_tables::memline()),
            list,
            msg_host,
        );
    }
}
/// # Safety
/// Message globals are refreshed across Native callbacks and filtering retains early-return behavior.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_print_line(
    line: i32,
    number: bool,
    list: bool,
    first: bool,
    host: *const PrintingHost,
) {
    unsafe {
        let h = &*host;
        let msg_host = (*crate::host_tables::ui()).messages;
        let saved = *h.silent;
        if crate::message::reovim_message_filtered(
            crate::storage::memline::reovim_ml_get(line, crate::host_tables::memline()),
            msg_host,
        ) {
            return;
        }
        *h.silent = false;
        *h.info = true;
        if (*h.busy == 0 || *h.need_kind) && first {
            crate::message::reovim_msg_start(msg_host);
            crate::message::reovim_msg_ext_set_kind(c"list_cmd".as_ptr().cast(), msg_host);
            *h.need_kind = false;
        } else if !saved {
            crate::message::msg_putchar(i32::from(b'\n'));
        }
        reovim_print_line_body(line, number, list, host);
        if saved {
            crate::message::msg_putchar(i32::from(b'\n'));
            *h.silent = saved;
        }
        *h.info = false;
    }
}
/// # Safety
/// The cursor line is temporarily writable and remains borrowed until width/tab checks return.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_align_line_length(
    has_tab: *mut i32,
    host: *const PrintingHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let line = (h.cursor_line)();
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
        let len = (h.line_width)(line);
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
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_sub_message(
    count_only: bool,
    host: *const PrintingHost,
) -> bool {
    unsafe {
        let h = &*host;
        let msg_host = (*crate::host_tables::ui()).messages;
        if ((i64::from(*h.substitutions) > *h.report
            && (*h.key_typed || *h.sub_lines > 1 || *h.report < 1))
            || count_only)
            && crate::message::reovim_messaging(msg_host)
        {
            let subs = i64::from(*h.substitutions);
            let lines = i64::from(*h.sub_lines);
            let noun = if count_only {
                if subs == 1 { "match" } else { "matches" }
            } else if subs == 1 {
                "substitution"
            } else {
                "substitutions"
            };
            let line_word = if lines == 1 { "line" } else { "lines" };
            let prefix = if *h.interrupted { "(Interrupted) " } else { "" };
            let formatted = format!("{prefix}{subs} {noun} on {lines} {line_word}");
            let dst = core::slice::from_raw_parts_mut(h.message_buffer, h.message_capacity);
            crate::message::copy_fixed_message(dst, formatted.as_bytes());
            if crate::message::reovim_msg(h.message_buffer, 0, msg_host) {
                crate::message::reovim_set_keep_msg(h.message_buffer, 0, msg_host);
            }
            return true;
        }
        if *h.interrupted {
            crate::message::emsg(c"Interrupted".as_ptr().cast());
            return true;
        }
        false
    }
}
/// # Safety
/// Exarg and live cursor/buffer fields are refreshed after indent/undo callbacks.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_align(e: *mut Exarg, host: *const PrintingHost) {
    unsafe {
        let h = &*host;
        if field::<i32>(window(h), 1, h) != 0 {
            if (*e).cmdidx == id(h, 0) {
                (*e).cmdidx = id(h, 1);
            } else if (*e).cmdidx == id(h, 1) {
                (*e).cmdidx = id(h, 0);
            }
        }
        unsafe extern "C" {
            fn atoi(p: *const u8) -> i32;
        }
        let mut width = atoi((*e).arg);
        let saved = *position(h);
        let mut indent = 0;
        if (*e).cmdidx == id(h, 1) {
            if width >= 0 {
                indent = width;
            }
        } else {
            if width <= 0 {
                width = field::<i64>(buffer(h), 2, h) as i32;
            }
            if width == 0 && field::<i64>(buffer(h), 3, h) > 0 {
                width = field::<i32>(window(h), 4, h) - field::<i64>(buffer(h), 3, h) as i32;
            }
            if width <= 0 {
                width = 80;
            }
        }
        if crate::storage::undo::reovim_undo_save_current(
            (*e).line1 - 1,
            (*e).line2 + 1,
            (*crate::host_tables::storage_change()).undo,
        ) == 0
        {
            return;
        }
        (*position(h)).line = (*e).line1;
        while (*position(h)).line <= (*e).line2 {
            let mut new_indent;
            if (*e).cmdidx == id(h, 1) {
                new_indent = indent;
            } else {
                let mut tab = 0;
                let len = reovim_align_line_length(
                    if (*e).cmdidx == id(h, 0) {
                        &mut tab
                    } else {
                        ptr::null_mut()
                    },
                    host,
                ) - (h.indent)();
                if len <= 0 {
                    (*position(h)).line += 1;
                    continue;
                }
                if (*e).cmdidx == id(h, 2) {
                    new_indent = (width - len) / 2;
                } else {
                    new_indent = width - len;
                    if tab != 0 {
                        while new_indent > 0 {
                            (h.set_indent)(new_indent, 0);
                            if reovim_align_line_length(ptr::null_mut(), host) <= width {
                                loop {
                                    new_indent += 1;
                                    (h.set_indent)(new_indent, 0);
                                    if reovim_align_line_length(ptr::null_mut(), host) > width {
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
            (h.set_indent)(new_indent.max(0), 0);
            (*position(h)).line += 1;
        }
        crate::storage::change::views::changed_lines(
            buffer(h),
            (*e).line1,
            0,
            (*e).line2 + 1,
            0,
            true,
        );
        *position(h) = saved;
        ((*h.operations).begin)(id(h, 6));
    }
}
/// # Safety
/// Undo/append callbacks preserve borrowed source line lifetimes and refresh current cursor.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_copy(
    mut first: i32,
    mut last: i32,
    destination: i32,
    host: *const PrintingHost,
) {
    unsafe {
        let h = &*host;
        let count = last - first + 1;
        if *h.modifier_flags & id(h, 5) == 0 {
            (*slot::<Position>(buffer(h), 5, h)).line = destination + 1;
            (*slot::<Position>(buffer(h), 6, h)).line = destination + count;
            (*slot::<Position>(buffer(h), 6, h)).col = 0;
            (*slot::<Position>(buffer(h), 5, h)).col = 0;
        }
        let change = crate::host_tables::storage_change();
        if crate::storage::undo::reovim_undo_save_current(
            destination,
            destination + 1,
            (*change).undo,
        ) == 0
        {
            return;
        }
        let ml = crate::host_tables::memline();
        (*position(h)).line = destination;
        while first <= last {
            let line = crate::storage::memline::reovim_ml_get(first, ml);
            let len = crate::storage::memline::reovim_ml_length(first, ml);
            let copy = reovim_xstrnsave(line, len as usize, allocation(h));
            crate::storage::memline::reovim_ml_append_current((*position(h)).line, copy, 0, 0, ml);
            reovim_xfree(copy.cast(), allocation(h));
            if first == destination {
                first = (*position(h)).line;
            }
            first += 1;
            if (*position(h)).line < first {
                first += 1;
            }
            if (*position(h)).line < last {
                last += 1;
            }
            (*position(h)).line += 1;
        }
        crate::storage::change::reovim_change_line_marks(destination, count, false, change);
        if *h.visual_active {
            (h.check_position)(buffer(h), h.visual);
        }
        crate::message::reovim_msgmore(count, (*crate::host_tables::ui()).messages);
    }
}
/// # Safety
/// Marked-line iteration and command execution may mutate current buffer/window state.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_global_execute_one(
    cmd: *mut u8,
    line: i32,
    host: *const PrintingHost,
) {
    unsafe {
        let h = &*host;
        (*position(h)).line = line;
        (*position(h)).col = 0;
        ((*h.services).command)(
            if *cmd == 0 || *cmd == b'\n' {
                c"p".as_ptr().cast_mut().cast()
            } else {
                cmd
            },
            None,
            ptr::null_mut(),
            id(h, 11),
        );
    }
}
/// # Safety
/// Current buffer may change during global commands; line delta is reported only for the original buffer.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_global_execute(cmd: *mut u8, host: *const PrintingHost) {
    unsafe {
        let h = &*host;
        let original = buffer(h);
        ((*h.operations).mark)();
        *h.did_out = true;
        *h.substitutions = 0;
        *h.sub_lines = 0;
        *h.need_kind = true;
        *h.need_begin = 0;
        *h.busy = 1;
        let old_count = super::ranges::lines(&*h.range);
        let ml = crate::host_tables::memline();
        loop {
            // Native polling/command callbacks can mutate the shared interrupt flag.
            if *h.interrupted {
                break;
            }
            let line = crate::storage::memline::reovim_ml_first_marked(ml);
            if line == 0 || *h.busy != 1 {
                break;
            }
            reovim_global_execute_one(cmd, line, host);
            ((*h.operations).breakcheck)();
        }
        *h.busy = 0;
        if *h.need_begin != 0 {
            ((*h.operations).begin)(id(h, 6));
        } else {
            (h.check_cursor)(window(h));
        }
        (h.changed_above)();
        if *h.message_col == 0 && *h.scrolled == 0 {
            *h.did_out = false;
        }
        if !reovim_sub_message(false, host) && buffer(h) == original {
            crate::message::reovim_msgmore(
                super::ranges::lines(&*h.range) - old_count,
                (*crate::host_tables::ui()).messages,
            );
        }
    }
}
/// # Safety
/// Preview-window globals and option services retain Native split/entry contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_tag_prepare_preview(
    undo: bool,
    host: *const PrintingHost,
) -> bool {
    unsafe {
        let h = &*host;
        if field::<i32>(window(h), 7, h) != 0 {
            return false;
        }
        let mut w = *(*h.range).first_window;
        while !w.is_null() {
            if field::<i32>(w, 7, h) != 0 {
                ((*h.navigation).enter)(w, undo);
                return false;
            }
            w = super::ranges::read(w, 5, &*h.range);
        }
        let size = (*(*h.navigation).tag_preview).max(0);
        if ((*h.help).split)(size, 0) == 0 {
            return false;
        }
        for index in [7, 8] {
            *slot::<i32>(window(h), index, h) = 1;
        }
        for index in [9, 10, 11] {
            *slot::<i32>(window(h), index, h) = 0;
        }
        ((*h.help).set_option)(id(h, 8), c"0".as_ptr().cast(), 0, id(h, 9));
        true
    }
}
/// # Safety
/// Swap-command allocations and variable setter retain original borrowed lifetime contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_set_swapcommand(
    command: *mut u8,
    line: i32,
    host: *const PrintingHost,
) -> bool {
    unsafe {
        let h = &*host;
        if (command.is_null() && line <= 0) || *(h.variable)(id(h, 10)) != 0 {
            return false;
        }
        let size = if command.is_null() {
            30
        } else {
            string_len(command) + 3
        };
        let text = reovim_xmalloc(size, allocation(h)).cast::<u8>();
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
        crate::value::expression::evaluator::reovim_set_vim_var_string(
            crate::host_tables::evaluator(),
            id(h, 10),
            text,
            len as isize,
        );
        reovim_xfree(text.cast(), allocation(h));
        true
    }
}
/// # Safety
/// Ex ranges satisfy Native line arithmetic constraints; cursor/message state remains live.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_z(e: *mut Exarg, host: *const PrintingHost) {
    unsafe {
        let h = &*host;
        let line = (*e).line2;
        let mut size = if (*e).forceit != 0 {
            i64::from(*h.rows) - 1
        } else if *(*h.range).first_window == *(*h.navigation).last_window {
            field::<i64>(window(h), 12, h) * 2
        } else {
            i64::from(field::<i32>(window(h), 13, h)) - 3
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
            unsafe extern "C" {
                fn atol(p: *const u8) -> core::ffi::c_long;
            }
            size = atol(p) as i64;
            let cap = 2 * super::ranges::lines(&*h.range);
            if size > i64::from(cap) || size < 0 {
                size = i64::from(cap);
            }
            *h.window_height = i64::from(size as i32);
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
        end = end.min(super::ranges::lines(&*h.range));
        target = target.max(1).min(super::ranges::lines(&*h.range));
        for n in start..=end {
            if separators && n == line {
                separator(h);
            }
            reovim_print_line(
                n,
                (*e).flags & id(h, 3) != 0,
                (*e).flags & id(h, 4) != 0,
                n == start,
                host,
            );
            if separators && n == line {
                separator(h);
            }
        }
        if (*position(h)).line != target {
            (*position(h)).line = target;
            (*position(h)).col = 0;
        }
        *(*h.operations).no_reprint = true;
    }
}
unsafe fn separator(h: &PrintingHost) {
    unsafe {
        crate::message::msg_putchar(i32::from(b'\n'));
        let mut j = 1;
        while j < *h.columns {
            crate::message::msg_putchar(i32::from(b'-'));
            j += 1;
        }
    }
}
/// # Safety
/// Strings are terminated; locale and case globals are consulted for every comparison.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_sort_string_compare(
    a: *const c_void,
    b: *const c_void,
    host: *const PrintingHost,
) -> i32 {
    unsafe {
        let h = &*host;
        unsafe extern "C" {
            fn strcoll(a: *const u8, b: *const u8) -> i32;
        }
        if *h.locale_sort {
            strcoll(a.cast(), b.cast())
        } else if *h.ignore_case_sort {
            ((*h.help).case_compare)(a.cast(), b.cast())
        } else {
            ((*h.help).compare)(a.cast(), b.cast())
        }
    }
}

/// # Safety
/// Exarg ranges are validated by Native; deletion callbacks may update live buffer state.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_change(e: *mut Exarg, host: *const PrintingHost) {
    unsafe {
        let h = &*host;
        let change = crate::host_tables::storage_change();
        if (*e).line2 >= (*e).line1
            && crate::storage::undo::reovim_undo_save_current(
                (*e).line1 - 1,
                (*e).line2 + 1,
                (*change).undo,
            ) == 0
        {
            return;
        }
        let auto = field::<i32>(buffer(h), 14, h) != 0;
        if if (*e).forceit != 0 { !auto } else { auto } {
            *h.append_indent = (h.indent_line)((*e).line1);
        }
        let ml = crate::host_tables::memline();
        let mut line = (*e).line2;
        while line >= (*e).line1 {
            if field::<i32>(buffer(h), 15, h) & id(h, 15) != 0 {
                break;
            }
            crate::storage::memline::reovim_ml_delete_current((*e).line1, 0, ml);
            line -= 1;
        }
        (h.check_cursor_line)(window(h));
        crate::storage::change::reovim_change_line_marks(
            (*e).line1,
            (*e).line2 - line,
            true,
            change,
        );
        (*e).line2 = (*e).line1;
        (h.append_command)(e);
    }
}
/// # Safety
/// Pattern, replacement and command are terminated strings; Native services borrow them synchronously.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_sub_join_lines(
    e: *mut Exarg,
    pat: *mut u8,
    len: usize,
    sub: *const u8,
    cmd: *const u8,
    save: bool,
    keep: bool,
    host: *const PrintingHost,
) -> bool {
    unsafe {
        let h = &*host;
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
        (*position(h)).line = (*e).line1;
        match *cmd {
            b'l' => (*e).flags = id(h, 4),
            b'#' => (*e).flags = id(h, 3),
            b'p' => (*e).flags = id(h, 14),
            _ => {}
        }
        let count =
            (*e).line2 - (*e).line1 + 1 + i32::from((*e).line2 < super::ranges::lines(&*h.range));
        if count > 1 {
            ((*h.operations).join)(count as usize, false, true, false, true);
            *h.substitutions = count - 1;
            *h.sub_lines = 1;
            reovim_sub_message(false, host);
            super::operations::reovim_ex_may_print(e, h.operations);
        }
        if save {
            if !keep {
                (h.save_pattern)(
                    id(h, 12),
                    pat,
                    len,
                    i32::from(crate::options::magic_isset()),
                );
            }
            (h.history)(id(h, 13), pat, len, true, 0);
        }
        true
    }
}

crate::foundations::layout!(
    reovim_ex_printing_printinghost_layout,
    PrintingHost {
        range,
        operations,
        navigation,
        help,
        services,
        offsets,
        ids,
        silent,
        info,
        busy,
        need_kind,
        need_begin,
        did_out,
        message_col,
        scrolled,
        report,
        key_typed,
        interrupted,
        substitutions,
        sub_lines,
        message_buffer,
        message_capacity,
        rows,
        columns,
        window_height,
        modifier_flags,
        visual_active,
        visual,
        locale_sort,
        ignore_case_sort,
        cursor_line,
        line_width,
        indent,
        set_indent,
        check_position,
        check_cursor,
        changed_above,
        variable,
        append_indent,
        indent_line,
        check_cursor_line,
        append_command,
        save_pattern,
        history
    }
);
