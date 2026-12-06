//! Ex print/global/align/copy controllers keep cursor and message state in Rust.
use super::{operations::cursor, ranges::Exarg};
use crate::{
    allocation::{reovim_xfree, reovim_xmalloc, reovim_xstrnsave},
    garray::string_len,
    value::mbyte::Position,
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};

pub(crate) fn parse_c_i64(bytes: &[u8]) -> i64 {
    let mut i = 0;
    while matches!(
        bytes.get(i),
        Some(b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
    ) {
        i += 1;
    }
    let neg = match bytes.get(i) {
        Some(b'-') => {
            i += 1;
            true
        }
        Some(b'+') => {
            i += 1;
            false
        }
        _ => false,
    };
    let mut acc: i64 = 0;
    while let Some(&b) = bytes.get(i) {
        if !b.is_ascii_digit() {
            break;
        }
        let digit = i64::from(b - b'0');
        acc = if neg {
            acc.saturating_mul(10).saturating_sub(digit)
        } else {
            acc.saturating_mul(10).saturating_add(digit)
        };
        i += 1;
    }
    acc
}

fn format_line_number(out: &mut [u8], line: i32, width: usize) -> usize {
    if out.is_empty() {
        return 0;
    }
    let formatted = format!("{line:>width$} ");
    let n = formatted.len().min(out.len() - 1);
    out[..n].copy_from_slice(&formatted.as_bytes()[..n]);
    out[n] = 0;
    n
}

fn trimmed_line_bounds(line: &[u8]) -> (usize, usize, bool) {
    let mut start = 0;
    while matches!(line.get(start), Some(b' ' | b'\t')) {
        start += 1;
    }
    let mut end = line.len();
    while end > start && matches!(line[end - 1], b' ' | b'\t') {
        end -= 1;
    }
    let has_tab = line[start..end].contains(&b'\t');
    (start, end, has_tab)
}

fn should_report_sub_message(
    subs: i64,
    sub_lines: i64,
    report: i64,
    key_typed: bool,
    count_only: bool,
) -> bool {
    (subs > report && (key_typed || sub_lines > 1 || report < 1)) || count_only
}

fn format_sub_message(subs: i64, lines: i64, count_only: bool, interrupted: bool) -> String {
    let noun = if count_only {
        if subs == 1 { "match" } else { "matches" }
    } else if subs == 1 {
        "substitution"
    } else {
        "substitutions"
    };
    let line_word = if lines == 1 { "line" } else { "lines" };
    let prefix = if interrupted { "(Interrupted) " } else { "" };
    format!("{prefix}{subs} {noun} on {lines} {line_word}")
}

fn resolve_align_width(
    arg_width: i32,
    is_left: bool,
    textwidth: i64,
    wrapmargin: i64,
    win_width: i32,
) -> (i32, i32) {
    let mut width = arg_width;
    let mut indent = 0;
    if is_left {
        if width >= 0 {
            indent = width;
        }
    } else {
        if width <= 0 {
            width = textwidth as i32;
        }
        if width == 0 && wrapmargin > 0 {
            width = win_width - wrapmargin as i32;
        }
        if width <= 0 {
            width = 80;
        }
    }
    (width, indent)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ZArgSpec {
    kind: u8,
    explicit_size: Option<i64>,
    distance: i32,
}

fn parse_z_arg(arg: &[u8]) -> Result<ZArgSpec, ()> {
    let kind = arg.first().copied().unwrap_or(0);
    let mut p = usize::from(matches!(kind, b'-' | b'+' | b'=' | b'^' | b'.'));
    while matches!(arg.get(p), Some(b'-' | b'+')) {
        p += 1;
    }
    let explicit_size = if p < arg.len() {
        if !arg[p].is_ascii_digit() {
            return Err(());
        }
        Some(parse_c_i64(&arg[p..]))
    } else {
        None
    };
    let distance = if kind == b'-' || kind == b'+' {
        let mut count = 1;
        while arg.get(count) == Some(&kind) {
            count += 1;
        }
        count as i32
    } else {
        p as i32
    };
    Ok(ZArgSpec {
        kind,
        explicit_size,
        distance,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ZRange {
    start: i32,
    end: i32,
    target: i32,
    separators: bool,
}

fn compute_z_range(
    line: i32,
    total_lines: i32,
    addr_count: i32,
    size: i32,
    kind: u8,
    distance: i32,
) -> ZRange {
    let (mut start, mut end, mut target, separators) = match kind {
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
                + if kind == b'+' {
                    size * (distance - 1) + 1
                } else if addr_count == 0 {
                    1
                } else {
                    0
                };
            (start, start + size - 1, start + size - 1, false)
        }
    };
    start = start.max(1);
    end = end.min(total_lines);
    target = target.max(1).min(total_lines);
    ZRange {
        start,
        end,
        target,
        separators,
    }
}

fn is_sub_join_lines_candidate(pat: &[u8], sub: &[u8], cmd: &[u8]) -> bool {
    pat == b"\\n" && sub.is_empty() && (cmd.is_empty() || matches!(cmd, b"g" | b"l" | b"p" | b"#"))
}
fn id(i: usize) -> i32 {
    super::ex_cmds_retired::reovim_printing_ids[i]
}
use super::ranges::cur_buffer as buffer;
use super::ranges::cur_window as window;
unsafe fn position() -> *mut Position {
    unsafe { cursor() }
}
/// # Safety
/// Native print services borrow the current line only for the duration of each callback.
pub(crate) unsafe extern "C-unwind" fn reovim_print_line_body(line: i32, number: bool, list: bool) {
    // SAFETY: Current window and memline pointers are valid for the synchronous print callbacks.
    unsafe {
        let mut text = [0u8; 30];
        if super::read_at::<i32>(
            window(),
            super::ex_cmds_retired::printing_native::offsets(),
            0,
        ) != 0
            || number
        {
            let width =
                crate::upcalls_l6_screen::reovim_upcall_l6s_number_width(window()).max(0) as usize;
            format_line_number(&mut text, line, width);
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
    // SAFETY: `get_cursor_line_ptr` returns a writable NUL-terminated buffer; temporary NUL is restored before returning.
    unsafe {
        let line = super::ex_cmds_retired::get_cursor_line_ptr();
        if *line == 0 {
            return 0;
        }
        let line_slice = core::slice::from_raw_parts(line, string_len(line));
        let (_start, end, tab_found) = trimmed_line_bounds(line_slice);
        let last = line.add(end);
        let saved = *last;
        *last = 0;
        let len = super::ex_cmds_retired::reovim_linetabsize_str(line);
        if !has_tab.is_null() {
            *has_tab = i32::from(tab_found);
        }
        *last = saved;
        len
    }
}
/// # Safety
/// Substitute counters and messaging services follow Native report and interrupt contracts.
pub(crate) unsafe extern "C-unwind" fn reovim_sub_message(count_only: bool) -> bool {
    // SAFETY: Substitute counter globals and fixed-size message buffer are valid during synchronous message reporting.
    unsafe {
        let subs = i64::from(*super::ex_cmds_retired::printing_native::substitutions());
        let lines = i64::from(*super::ex_cmds_retired::printing_native::sub_lines());
        let report = *super::ex_cmds_retired::printing_native::report();
        let key_typed = *super::ex_cmds_retired::printing_native::key_typed();
        if should_report_sub_message(subs, lines, report, key_typed, count_only)
            && crate::message::reovim_messaging()
        {
            let formatted = format_sub_message(
                subs,
                lines,
                count_only,
                *super::ex_cmds_retired::printing_native::interrupted(),
            );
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
    // SAFETY: `e` and `(*e).arg` are valid NUL-terminated Exarg pointers; buffer/window globals remain live.
    unsafe {
        if super::read_at::<i32>(
            window(),
            super::ex_cmds_retired::printing_native::offsets(),
            1,
        ) != 0
        {
            if (*e).cmdidx == id(0) {
                (*e).cmdidx = id(1);
            } else if (*e).cmdidx == id(1) {
                (*e).cmdidx = id(0);
            }
        }
        let arg_width = parse_c_i64(CStr::from_ptr((*e).arg.cast()).to_bytes()) as i32;
        let saved = *position();
        let (width, indent) = resolve_align_width(
            arg_width,
            (*e).cmdidx == id(1),
            super::read_at::<i64>(
                buffer(),
                super::ex_cmds_retired::printing_native::offsets(),
                2,
            ),
            super::read_at::<i64>(
                buffer(),
                super::ex_cmds_retired::printing_native::offsets(),
                3,
            ),
            super::read_at::<i32>(
                window(),
                super::ex_cmds_retired::printing_native::offsets(),
                4,
            ),
        );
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
            (*super::slot_at::<Position>(
                buffer(),
                super::ex_cmds_retired::printing_native::offsets(),
                5,
            ))
            .line = destination + 1;
            (*super::slot_at::<Position>(
                buffer(),
                super::ex_cmds_retired::printing_native::offsets(),
                6,
            ))
            .line = destination + count;
            (*super::slot_at::<Position>(
                buffer(),
                super::ex_cmds_retired::printing_native::offsets(),
                6,
            ))
            .col = 0;
            (*super::slot_at::<Position>(
                buffer(),
                super::ex_cmds_retired::printing_native::offsets(),
                5,
            ))
            .col = 0;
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
        if super::read_at::<i32>(
            window(),
            super::ex_cmds_retired::printing_native::offsets(),
            7,
        ) != 0
        {
            return false;
        }
        let mut w = *super::ranges::first_window();
        while !w.is_null() {
            if super::read_at::<i32>(w, super::ex_cmds_retired::printing_native::offsets(), 7) != 0
            {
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
            *super::slot_at::<i32>(
                window(),
                super::ex_cmds_retired::printing_native::offsets(),
                index,
            ) = 1;
        }
        for index in [9, 10, 11] {
            *super::slot_at::<i32>(
                window(),
                super::ex_cmds_retired::printing_native::offsets(),
                index,
            ) = 0;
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
    // SAFETY: `e` and `(*e).arg` are valid NUL-terminated Exarg pointers; window and cursor globals remain live.
    unsafe {
        let line = (*e).line2;
        let mut size = if (*e).forceit != 0 {
            i64::from(*super::ex_cmds_retired::printing_native::rows()) - 1
        } else if *super::ranges::first_window() == *super::navigation::last_window() {
            super::read_at::<i64>(
                window(),
                super::ex_cmds_retired::printing_native::offsets(),
                12,
            ) * 2
        } else {
            i64::from(super::read_at::<i32>(
                window(),
                super::ex_cmds_retired::printing_native::offsets(),
                13,
            )) - 3
        };
        size = size.max(1);
        let arg_bytes = CStr::from_ptr((*e).arg.cast()).to_bytes();
        let Ok(spec) = parse_z_arg(arg_bytes) else {
            crate::message::emsg(c"E144: Non-numeric argument to :z".as_ptr().cast());
            return;
        };
        if let Some(explicit) = spec.explicit_size {
            size = explicit;
            let cap = 2 * super::ranges::lines();
            if size > i64::from(cap) || size < 0 {
                size = i64::from(cap);
            }
            *super::ex_cmds_retired::printing_native::window_height() = i64::from(size as i32);
            if spec.kind == b'=' {
                size += 2;
            }
        }
        let range = compute_z_range(
            line,
            super::ranges::lines(),
            (*e).addr_count,
            size as i32,
            spec.kind,
            spec.distance,
        );
        for n in range.start..=range.end {
            if range.separators && n == line {
                separator();
            }
            reovim_print_line(
                n,
                (*e).flags & id(3) != 0,
                (*e).flags & id(4) != 0,
                n == range.start,
            );
            if range.separators && n == line {
                separator();
            }
        }
        if (*position()).line != range.target {
            (*position()).line = range.target;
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
/// Compare two byte slices using either ASCII case-insensitive (`strcasecmp` in C locale)
/// or exact unsigned byte order (`strcmp`), returning `-1`, `0`, or `1`.
pub(crate) fn compare_sort_bytes(a: &[u8], b: &[u8], ignore_case: bool) -> i32 {
    let ord = if ignore_case {
        a.iter()
            .map(u8::to_ascii_lowercase)
            .cmp(b.iter().map(u8::to_ascii_lowercase))
    } else {
        a.cmp(b)
    };
    match ord {
        core::cmp::Ordering::Less => -1,
        core::cmp::Ordering::Equal => 0,
        core::cmp::Ordering::Greater => 1,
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
        } else {
            let a_bytes = core::ffi::CStr::from_ptr(a.cast()).to_bytes();
            let b_bytes = core::ffi::CStr::from_ptr(b.cast()).to_bytes();
            compare_sort_bytes(
                a_bytes,
                b_bytes,
                *super::ex_cmds_retired::printing_native::ignore_case_sort(),
            )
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
        let auto = super::read_at::<i32>(
            buffer(),
            super::ex_cmds_retired::printing_native::offsets(),
            14,
        ) != 0;
        if if (*e).forceit != 0 { !auto } else { auto } {
            *super::ex_cmds_retired::printing_native::append_indent() =
                super::ex_cmds_retired::get_indent_lnum((*e).line1);
        }
        let mut line = (*e).line2;
        while line >= (*e).line1 {
            if super::read_at::<i32>(
                buffer(),
                super::ex_cmds_retired::printing_native::offsets(),
                15,
            ) & id(15)
                != 0
            {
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
    // SAFETY: `e` is valid; `pat` (when non-null), `sub`, and `cmd` are NUL-terminated strings.
    unsafe {
        if pat.is_null() {
            return false;
        }
        let pat_bytes = CStr::from_ptr(pat.cast()).to_bytes();
        let sub_bytes = CStr::from_ptr(sub.cast()).to_bytes();
        let cmd_bytes = CStr::from_ptr(cmd.cast()).to_bytes();
        if !is_sub_join_lines_candidate(pat_bytes, sub_bytes, cmd_bytes) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_c_i64_handles_whitespace_signs_trailing_and_saturation() {
        assert_eq!(parse_c_i64(b"42"), 42);
        assert_eq!(parse_c_i64(b"  \t+123abc"), 123);
        assert_eq!(parse_c_i64(b"\n-99xyz"), -99);
        assert_eq!(parse_c_i64(b""), 0);
        assert_eq!(parse_c_i64(b"abc"), 0);
        assert_eq!(parse_c_i64(b"99999999999999999999999"), i64::MAX);
        assert_eq!(parse_c_i64(b"-99999999999999999999999"), i64::MIN);
    }

    #[test]
    fn format_line_number_pads_and_truncates_safely() {
        let mut buf = [0xAAu8; 16];
        let n = format_line_number(&mut buf, 7, 4);
        assert_eq!(&buf[..n], b"   7 ");
        assert_eq!(buf[n], 0);

        let mut small = [0xAAu8; 4];
        let n = format_line_number(&mut small, 12345, 5);
        assert_eq!(n, 3);
        assert_eq!(&small, b"123\0");

        let mut empty = [];
        assert_eq!(format_line_number(&mut empty, 1, 2), 0);
    }

    #[test]
    fn trimmed_line_bounds_strips_outer_whitespace_and_detects_inner_tabs() {
        assert_eq!(trimmed_line_bounds(b"  \thello\tworld \t "), (3, 14, true));
        assert_eq!(trimmed_line_bounds(b"\t  hello world  \t"), (3, 14, false));
        assert_eq!(trimmed_line_bounds(b"   \t  "), (6, 6, false));
        assert_eq!(trimmed_line_bounds(b""), (0, 0, false));
    }

    #[test]
    fn sub_message_predicate_and_formatting_handle_plurals_and_interrupts() {
        assert!(should_report_sub_message(3, 1, 2, true, false));
        assert!(!should_report_sub_message(2, 1, 2, true, false));
        assert!(!should_report_sub_message(3, 1, 2, false, false));
        assert!(should_report_sub_message(3, 2, 2, false, false));
        assert!(should_report_sub_message(0, 0, 5, false, true));

        assert_eq!(
            format_sub_message(1, 1, false, false),
            "1 substitution on 1 line"
        );
        assert_eq!(
            format_sub_message(4, 2, false, true),
            "(Interrupted) 4 substitutions on 2 lines"
        );
        assert_eq!(format_sub_message(1, 3, true, false), "1 match on 3 lines");
        assert_eq!(format_sub_message(2, 1, true, false), "2 matches on 1 line");
    }

    #[test]
    fn resolve_align_width_applies_left_textwidth_wrapmargin_and_default_80() {
        assert_eq!(resolve_align_width(4, true, 72, 0, 100), (4, 4));
        assert_eq!(resolve_align_width(-3, true, 72, 0, 100), (-3, 0));
        assert_eq!(resolve_align_width(0, false, 72, 10, 100), (72, 0));
        assert_eq!(resolve_align_width(0, false, 0, 10, 100), (90, 0));
        assert_eq!(resolve_align_width(0, false, 0, 0, 100), (80, 0));
        assert_eq!(resolve_align_width(60, false, 72, 10, 100), (60, 0));
    }

    #[test]
    fn parse_z_arg_and_compute_z_range_cover_all_kinds() {
        assert_eq!(
            parse_z_arg(b"---10"),
            Ok(ZArgSpec {
                kind: b'-',
                explicit_size: Some(10),
                distance: 3,
            })
        );
        assert_eq!(
            parse_z_arg(b"=5"),
            Ok(ZArgSpec {
                kind: b'=',
                explicit_size: Some(5),
                distance: 1,
            })
        );
        assert_eq!(parse_z_arg(b"+abc"), Err(()));

        assert_eq!(
            compute_z_range(20, 100, 1, 10, b'=', 1),
            ZRange {
                start: 16,
                end: 24,
                target: 20,
                separators: true,
            }
        );
        assert_eq!(
            compute_z_range(10, 15, 0, 10, 0, 0),
            ZRange {
                start: 11,
                end: 15,
                target: 15,
                separators: false,
            }
        );
        assert_eq!(
            compute_z_range(25, 100, 1, 10, b'^', 1),
            ZRange {
                start: 5,
                end: 15,
                target: 15,
                separators: false,
            }
        );
    }

    #[test]
    fn is_sub_join_lines_candidate_matches_only_newline_empty_sub_and_valid_flags() {
        assert!(is_sub_join_lines_candidate(b"\\n", b"", b""));
        assert!(is_sub_join_lines_candidate(b"\\n", b"", b"g"));
        assert!(is_sub_join_lines_candidate(b"\\n", b"", b"#"));
        assert!(!is_sub_join_lines_candidate(b"\\n", b"x", b"g"));
        assert!(!is_sub_join_lines_candidate(b"\\t", b"", b"g"));
        assert!(!is_sub_join_lines_candidate(b"\\n", b"", b"gl"));
        assert!(!is_sub_join_lines_candidate(b"\\n", b"", b"c"));
    }

    #[test]
    fn compare_sort_bytes_handles_exact_and_ascii_ignore_case() {
        assert_eq!(compare_sort_bytes(b"abc", b"abc", false), 0);
        assert_eq!(compare_sort_bytes(b"abc", b"abd", false), -1);
        assert_eq!(compare_sort_bytes(b"abd", b"abc", false), 1);
        assert_eq!(compare_sort_bytes(b"Abc", b"abc", false), -1);
        assert_eq!(compare_sort_bytes(b"Abc", b"aBC", true), 0);
        assert_eq!(compare_sort_bytes(b"aBc", b"abd", true), -1);
        assert_eq!(compare_sort_bytes(b"a", b"ab", true), -1);
    }
}
