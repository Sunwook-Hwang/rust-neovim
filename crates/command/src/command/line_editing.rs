//! Line movement, Ex insertion and character display controllers.
use super::{
    ex_cmds_retired::{set_append_indent, take_append_indent},
    lines::Getter,
    operations::cursor,
    ranges::lines,
};
use crate::command::ex_docmd_retired::normal_native;
use crate::{
    allocation::{reovim_xfree, reovim_xmemdupz, reovim_xstrdup, reovim_xstrnsave},
    garray::string_len,
    unicode::reovim_utf_char2bytes,
    utf8::{reovim_utf_ptr2char, reovim_utf_ptr2len},
    value::mbyte::Position,
};
use core::{
    ffi::{CStr, c_void},
    mem, ptr,
};
use reovim_base::typed_refs::LiveTabpage;
use reovim_features::ex_command::ExCommand;
use reovim_state::typed_refs::{BufferRef, TabpageRef, WindowRef, buf, tab, win};

const IOSIZE: usize = 1025;
const IDS: [i32; 14] = [0, 1, 2048, 1, 1, 43, 0, 16, 1, 32, 8, 1, 6, 2];

use super::ex_cmds_retired::{
    check_cursor_lnum, foldMoveRange, get_cursor_pos_ptr, get_digraph_for_char, get_fileformat,
    get_indent_lnum, mark_adjust_nofold, transchar_nonprint, utf_iscomposing_first, vim_isprintc,
};

fn move_folds(first: i32, last: i32, dest: i32) {
    for win in LiveTabpage::all().flat_map(LiveTabpage::windows) {
        if win.read(win::BUFFER) == super::ranges::cur_buffer() {
            foldMoveRange(
                win.as_ptr(),
                win.field_ptr(win::FOLDS).cast::<crate::garray::GArray>(),
                first,
                last,
                dest,
            );
        }
    }
}

/// # Safety
/// Validated ranges and Native undo/line/mark callbacks preserve the buffer lifetime and event ordering.
pub(crate) fn reovim_do_move(first: i32, last: i32, mut dest: i32) -> i32 {
    // SAFETY: Main-thread buffer/undo/mark/fold globals are initialized.
    unsafe {
        if dest >= first && dest < last {
            crate::message::emsg(
                c"E134: Cannot move a range of lines into itself"
                    .as_ptr()
                    .cast(),
            );
            return 0;
        }
        if dest == first - 1 || dest == last {
            (*cursor()).line = if dest >= first {
                dest
            } else {
                dest + (last - first) + 1
            };
            return 1;
        }
        let start = crate::storage::memline::reovim_ml_find_offset(
            super::ranges::cur_buffer(),
            first,
            ptr::null_mut(),
            true,
        ) as isize;
        let end = crate::storage::memline::reovim_ml_find_offset(
            super::ranges::cur_buffer(),
            last + 1,
            ptr::null_mut(),
            true,
        ) as isize;
        let extent = end - start;
        let target = crate::storage::memline::reovim_ml_find_offset(
            super::ranges::cur_buffer(),
            dest + 1,
            ptr::null_mut(),
            true,
        ) as isize;
        let count = last - first + 1;
        if crate::storage::undo::reovim_undo_save_current(dest, dest + 1) == 0 {
            return 0;
        }
        let mut extra = 0;
        for line in first..=last {
            let text = crate::storage::memline::reovim_ml_get(line + extra);
            let len = crate::storage::memline::reovim_ml_length(line + extra);
            let copied = reovim_xstrnsave(text, len as usize);
            crate::storage::memline::reovim_ml_append_current(dest + line - first, copied, 0, 0);
            reovim_xfree(copied.cast());
            if dest < first {
                extra += 1;
            }
        }
        let mut last_line = lines();
        mark_adjust_nofold(first, last, last_line - last, 0, IDS[0]);
        reovim_base::editor_globals::add_disable_fold_update(1);
        crate::storage::change::views::changed_lines(
            super::ranges::cur_buffer(),
            last_line - count + 1,
            0,
            last_line + 1,
            count,
            false,
        );
        reovim_base::editor_globals::add_disable_fold_update(-1);
        let mut line_offset = 0;
        let mut byte_offset = 0;
        if dest >= last {
            mark_adjust_nofold(last + 1, dest, -count, 0, IDS[0]);
            move_folds(first, last, dest);
            if super::ex_cmds_retired::printing_native::modifier_flags() & IDS[2] == 0 {
                let cur_buf = BufferRef::from_raw_unchecked(super::ranges::cur_buffer());
                (*cur_buf.field(buf::OP_START)).line = dest - count + 1;
                (*cur_buf.field(buf::OP_END)).line = dest;
            }
            line_offset = -count;
            byte_offset = -extent;
        } else {
            mark_adjust_nofold(dest + 1, first - 1, count, 0, IDS[0]);
            move_folds(dest + 1, first - 1, last);
            if super::ex_cmds_retired::printing_native::modifier_flags() & IDS[2] == 0 {
                let cur_buf = BufferRef::from_raw_unchecked(super::ranges::cur_buffer());
                (*cur_buf.field(buf::OP_START)).line = dest + 1;
                (*cur_buf.field(buf::OP_END)).line = dest + count;
            }
        }
        if super::ex_cmds_retired::printing_native::modifier_flags() & IDS[2] == 0 {
            let cur_buf = BufferRef::from_raw_unchecked(super::ranges::cur_buffer());
            (*cur_buf.field(buf::OP_START)).col = 0;
            (*cur_buf.field(buf::OP_END)).col = 0;
        }
        mark_adjust_nofold(
            last_line - count + 1,
            last_line,
            -(last_line - dest - extra),
            0,
            IDS[0],
        );
        reovim_base::editor_globals::add_disable_fold_update(1);
        crate::storage::change::views::changed_lines(
            super::ranges::cur_buffer(),
            last_line - count + 1,
            0,
            last_line + 1,
            -extra,
            false,
        );
        reovim_base::editor_globals::add_disable_fold_update(-1);
        crate::storage::updates::buf_updates_send_changes(
            super::ranges::cur_buffer(),
            dest + 1,
            i64::from(count),
            0,
        );
        if crate::storage::undo::reovim_undo_save_current(first + extra - 1, last + extra + 1) == 0
        {
            return 0;
        }
        for _ in first..=last {
            crate::storage::memline::reovim_ml_delete_current(first + extra, IDS[3]);
        }
        if reovim_base::editor_globals::global_busy() == 0
            && i64::from(count) > reovim_base::option_values::REPORT.get()
        {
            let fmt = if count == 1 {
                c"%lld line moved"
            } else {
                c"%lld lines moved"
            };
            crate::message::smsg_fmt(
                0,
                fmt.as_ptr().cast(),
                &[crate::message::FormatArg::Unsigned(i64::from(count) as u64)],
            );
        }
        reovim_display::extmark::native::extmark_move_region(
            super::ranges::cur_buffer(),
            first - 1,
            0,
            start,
            last - first + 1,
            0,
            extent,
            dest + line_offset,
            0,
            target + byte_offset,
            IDS[1],
        );
        (*cursor()).line = if dest >= first {
            dest
        } else {
            dest + (last - first) + 1
        };
        if first < dest {
            dest += count + 1;
            last_line = lines();
            dest = dest.min(last_line + 1);
            crate::storage::change::views::changed_lines(
                super::ranges::cur_buffer(),
                first,
                0,
                dest,
                0,
                false,
            );
        } else {
            crate::storage::change::views::changed_lines(
                super::ranges::cur_buffer(),
                dest + 1,
                0,
                first + count,
                0,
                false,
            );
        }
        crate::storage::updates::buf_updates_send_changes(
            super::ranges::cur_buffer(),
            first + extra,
            0,
            i64::from(count),
        );
        1
    }
}

/// Saves lines `first..=last` for undo; false when the buffer cannot be changed.
pub(super) fn save_range(first: i32, last: i32) -> bool {
    crate::storage::undo::reovim_undo_save_current(first - 1, last + 1) != 0
}

/// How much text a change removes or adds: whole lines, columns of the last one, and bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Extent {
    pub(super) lines: i32,
    pub(super) columns: i32,
    pub(super) bytes: isize,
}

impl Extent {
    /// `len` bytes inside one line.
    pub(super) fn in_line(len: usize) -> Self {
        Self {
            lines: 0,
            columns: len as i32,
            bytes: len as isize,
        }
    }
}

/// Moves the extmarks of the current buffer, and tells its listeners, when `old` at `row` and
/// `column` (from 0) became `new`. Undo does the same backwards.
pub(super) fn splice_marks((row, column): (i32, i32), old: Extent, new: Extent) {
    const FOR_UNDO: i32 = 1;
    // SAFETY: The current buffer is live; marks outside the splice are only moved.
    unsafe {
        crate::upcalls_l4_display::reovim_upcall_l4d_em_splice(
            super::ranges::cur_buffer(),
            row,
            column,
            old.lines,
            old.columns,
            old.bytes,
            new.lines,
            new.columns,
            new.bytes,
            FOR_UNDO,
        );
    }
}

/// What a command did to a line of the current buffer.
pub(super) enum LineChange {
    /// A line was put in above the line that is now one below.
    Added(i32),
    /// That many lines are gone from this line on.
    Removed(i32, i32),
    /// The text is different.
    Text(i32),
    /// Lines from the first up to the second are different, and there are so many more of them. The
    /// marks have been moved.
    Replaced(i32, i32, i32),
}

/// Moves the marks after `change` and, when it is to be seen `at_once`, has it drawn.
pub(super) fn after_change(change: LineChange, at_once: bool) {
    let buffer = super::ranges::cur_buffer();
    // SAFETY: The current buffer is live and the line was in it.
    unsafe {
        match change {
            LineChange::Added(line) => {
                super::ex_cmds_retired::mark_adjust(line + 1, i32::MAX, 1, 0, 0);
                if at_once {
                    crate::storage::change::reovim_change_appended(buffer, line - 1, 1);
                }
            }
            LineChange::Removed(line, count) => {
                super::ex_cmds_retired::mark_adjust(line, line + count - 1, i32::MAX, -count, 0);
                if at_once {
                    crate::storage::change::reovim_change_deleted(buffer, line, count);
                }
            }
            LineChange::Text(line) => crate::storage::change::views::reovim_change_bytes(line, 0),
            LineChange::Replaced(first, end, more) => {
                let added = i64::from(end - first);
                crate::storage::change::views::changed_lines(
                    buffer,
                    first,
                    0,
                    end - more,
                    more,
                    false,
                );
                crate::storage::updates::buf_updates_send_changes(
                    buffer,
                    first,
                    added,
                    added - i64::from(more),
                );
            }
        }
    }
}

/// Deletes line `lnum` of the current buffer, which undo has saved.
pub(super) fn delete_line(lnum: i32) {
    crate::storage::memline::reovim_ml_delete_current(lnum, 0);
}

/// Inserts `text` below line `after` of the current buffer.
pub(super) fn append_line(after: i32, text: &CStr) -> bool {
    let text = text.as_ptr().cast_mut().cast();
    // SAFETY: The NUL-terminated text is copied; memline refuses a line that is not there.
    unsafe { crate::storage::memline::reovim_ml_append_current(after, text, 0, 0) != 0 }
}

/// The next line `:append` inserts: the text after a `|`, the next line of the command text, or
/// what the source of the command reads. `None` at the end of the input.
fn next_appended_line(e: &mut ExCommand<'_>, indent: i32) -> Option<Vec<u8>> {
    if let Some((b'|', rest)) = e.arg().split_first() {
        let line = rest.to_vec();
        e.split_arg_at(0);
        return Some(line);
    }
    if e.ea_getline.is_null() {
        return e.take_next_line();
    }
    let saved = normal_native::state();
    normal_native::set_state(IDS[10]);
    // SAFETY: A non-null `ea_getline` is the command's line getter and `cookie` its argument;
    // `cstack` is the running condition stack. The getter returns null or an owned C string.
    let line = unsafe {
        let getter: Getter = mem::transmute(e.ea_getline);
        let conditions = &*e.cstack.cast::<crate::ex_eval::cleanup::ConditionalStack>();
        let first_char = if conditions.loop_level > 0 { -1 } else { 0 };
        let line = getter(first_char, e.cookie, indent, true);
        let owned = (!line.is_null()).then(|| CStr::from_ptr(line.cast()).to_bytes().to_vec());
        reovim_xfree(line.cast());
        owned
    };
    normal_native::set_state(saved);
    line
}

/// How many leading blanks of `text` make up `indent` columns.
fn indent_len(text: &[u8], indent: i32) -> usize {
    let mut column = 0;
    text.iter()
        .take_while(|&&byte| {
            let inside = column < indent;
            match byte {
                b' ' => column += 1,
                b'\t' => column += 8 - column % 8,
                _ => return false,
            }
            inside
        })
        .count()
}

fn toggle_autoindent() {
    if let Some(mut buffer) = crate::value::window::host::curbuf_live_mut() {
        let on = buffer.read(buf::AUTOINDENT) != 0;
        buffer.write(buf::AUTOINDENT, i32::from(!on));
    }
}

/// `:append`, `:insert` and the second half of `:change`.
pub(crate) fn reovim_ex_append(e: &mut ExCommand<'_>) {
    let autoindent = || super::ranges::live_buffer().read(buf::AUTOINDENT) != 0;
    let mut undo = false;
    let mut line = e.line2;
    let mut indent = 0;
    let mut empty = super::ranges::live_buffer().read(buf::MLFLAGS) & IDS[4] != 0;
    if e.forceit != 0 {
        toggle_autoindent();
    }
    if e.cmdidx != IDS[5] && autoindent() && line > 0 {
        set_append_indent(get_indent_lnum(line));
    }
    if e.cmdidx != IDS[6] {
        line -= 1;
    }
    if empty && line == 1 {
        line = 0;
    }
    normal_native::set_state(IDS[7]);
    if super::ranges::live_buffer().read(buf::INSERT_MODE) == i64::from(IDS[8]) {
        normal_native::set_state(normal_native::state() | IDS[9]);
    }
    loop {
        reovim_base::editor_globals::set_msg_scroll(1);
        reovim_base::editor_globals::set_need_wait_return(false);
        if autoindent() {
            if let Some(left) = take_append_indent() {
                indent = left;
            } else if line > 0 {
                indent = get_indent_lnum(line);
            }
        }
        let read = next_appended_line(e, indent);
        if read.is_some() || !e.ea_getline.is_null() {
            reovim_base::editor_globals::set_lines_left(
                super::ex_cmds_retired::printing_native::rows() - 1,
            );
        }
        let Some(mut text) = read else {
            break;
        };
        let content = &text[indent_len(&text, indent)..];
        if content == b"." || (!undo && !save_range(line + 1, line + i32::from(empty))) {
            break;
        }
        if content.is_empty() {
            text.clear();
        }
        undo = true;
        text.push(0);
        append_line(line, CStr::from_bytes_until_nul(&text).unwrap_or(c""));
        if empty {
            // SAFETY: The current buffer is live and now holds the line after `line`.
            unsafe {
                crate::storage::change::reovim_change_appended(
                    super::ranges::cur_buffer(),
                    line,
                    1,
                );
            }
        } else {
            // SAFETY: As above.
            unsafe { crate::storage::change::reovim_change_line_marks(line, 1, false) };
        }
        line += 1;
        if empty {
            delete_line(2);
            empty = false;
        }
    }
    normal_native::set_state(IDS[11]);
    super::ex_docmd_retired::ui_cursor_shape();
    if e.forceit != 0 {
        toggle_autoindent();
    }
    if super::ex_cmds_retired::printing_native::modifier_flags() & IDS[2] == 0
        && let Some(mut buffer) = crate::value::window::host::curbuf_live_mut()
    {
        let mut start = (e.line2 + 1).min(lines());
        if e.cmdidx != IDS[6] {
            start -= 1;
        }
        let end = if e.line2 < line { line } else { start };
        for (mark, line) in [(buf::OP_START, start), (buf::OP_END, end)] {
            let mut position = buffer.read(mark);
            position.line = line;
            position.col = 0;
            buffer.write(mark, position);
        }
    }
    // SAFETY: The current window is live and `line` is in its buffer.
    unsafe {
        (*cursor()).line = line;
        check_cursor_lnum(super::ranges::cur_window());
        crate::command::ex_docmd_retired::beginline(IDS[12]);
    }
    reovim_base::editor_globals::set_need_wait_return(false);
    reovim_base::editor_globals::set_ex_no_reprint(true);
}

/// # Safety
/// Cursor data is readable through its cluster; Native display/format callbacks preserve message buffer ownership.
pub(crate) fn reovim_do_ascii() {
    // SAFETY: Main-thread `IObuff` and cursor line pointer are initialized.
    unsafe {
        let io = crate::startup::globals_retired::IObuff.get().cast::<u8>();
        let data = get_cursor_pos_ptr();
        let len = crate::os_shell::utfc_ptr2len(data) as usize;
        if len == 0 {
            crate::message::reovim_msg(c"NUL".as_ptr().cast(), 0);
            return;
        }
        let mut clear = true;
        crate::message::reovim_msg_sb_eol();
        crate::message::reovim_msg_start();
        let mut character = reovim_utf_ptr2char(data);
        let mut offset = 0;
        if character < 0x80 {
            if character == 10 {
                character = 0;
            }
            let value = if character == 13 && get_fileformat(super::ranges::cur_buffer()) == IDS[13]
            {
                10
            } else {
                character
            };
            let mut extra = [0u8; 20];
            if vim_isprintc(character) && !(32..=126).contains(&character) {
                let mut nonprint = [0u8; 7];
                transchar_nonprint(
                    super::ranges::cur_buffer(),
                    nonprint.as_mut_ptr(),
                    character,
                );
                let len = string_len(nonprint.as_ptr());
                ptr::copy_nonoverlapping(b"  <".as_ptr(), extra.as_mut_ptr(), 3);
                ptr::copy_nonoverlapping(nonprint.as_ptr(), extra.as_mut_ptr().add(3), len);
                extra[3 + len] = b'>';
            }
            let digraph = get_digraph_for_char(value);
            let trans = crate::message::translated(
                character,
                false,
                reovim_base::typed_refs::buffer_file_format(
                    crate::value::window::host::curbuf_live(),
                ),
            );
            let trans_bytes = core::slice::from_raw_parts(trans, string_len(trans));
            let extra_bytes =
                core::slice::from_raw_parts(extra.as_ptr(), string_len(extra.as_ptr()));
            let mut buf = Vec::with_capacity(64);
            buf.push(b'<');
            buf.extend_from_slice(trans_bytes);
            buf.push(b'>');
            buf.extend_from_slice(extra_bytes);
            if !digraph.is_null() {
                let dig_bytes = core::slice::from_raw_parts(digraph, string_len(digraph));
                let _ = std::io::Write::write_fmt(
                    &mut buf,
                    format_args!("  {value},  Hex {value:02x},  Oct {value:03o}, Digr "),
                );
                buf.extend_from_slice(dig_bytes);
            } else {
                let _ = std::io::Write::write_fmt(
                    &mut buf,
                    format_args!("  {value},  Hex {value:02x},  Octal {value:03o}"),
                );
            }
            let dst = core::slice::from_raw_parts_mut(io, IOSIZE);
            let written = crate::message::copy_fixed_message(dst, &buf);
            let borrowed = crate::decoration::ApiString {
                data: io,
                size: written,
            };
            crate::message::reovim_msg_multiline(borrowed, 0, true, false, &mut clear);
            offset += reovim_utf_ptr2len(data) as usize;
        }
        while offset < len {
            character = reovim_utf_ptr2char(data.add(offset));
            let mut used = 0;
            if offset > 0 {
                *io = b' ';
                used += 1;
            }
            *io.add(used) = b'<';
            used += 1;
            if utf_iscomposing_first(character) {
                *io.add(used) = b' ';
                used += 1;
            }
            used += reovim_utf_char2bytes(character, io.add(used)) as usize;
            let digraph = get_digraph_for_char(character);
            let mut buf = Vec::with_capacity(64);
            if !digraph.is_null() {
                let dig_bytes = core::slice::from_raw_parts(digraph, string_len(digraph));
                if character < 0x10000 {
                    let _ = std::io::Write::write_fmt(
                        &mut buf,
                        format_args!(
                            "> {character}, Hex {character:04x}, Oct {character:o}, Digr "
                        ),
                    );
                } else {
                    let _ = std::io::Write::write_fmt(
                        &mut buf,
                        format_args!(
                            "> {character}, Hex {character:08x}, Oct {character:o}, Digr "
                        ),
                    );
                }
                buf.extend_from_slice(dig_bytes);
            } else if character < 0x10000 {
                let _ = std::io::Write::write_fmt(
                    &mut buf,
                    format_args!("> {character}, Hex {character:04x}, Octal {character:o}"),
                );
            } else {
                let _ = std::io::Write::write_fmt(
                    &mut buf,
                    format_args!("> {character}, Hex {character:08x}, Octal {character:o}"),
                );
            }
            let tail = core::slice::from_raw_parts_mut(io.add(used), IOSIZE - used);
            let tail_len = crate::message::copy_fixed_message(tail, &buf);
            let borrowed = crate::decoration::ApiString {
                data: io,
                size: used + tail_len,
            };
            crate::message::reovim_msg_multiline(borrowed, 0, true, false, &mut clear);
            offset += reovim_utf_ptr2len(data.add(offset)) as usize;
        }
        if clear {
            crate::message::reovim_msg_clr_eos();
        }
        crate::message::reovim_msg_end();
    }
}
