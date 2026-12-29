//! Line movement, Ex insertion and character display controllers.
use super::{
    ex_cmds_retired::{set_append_indent, take_append_indent},
    ranges::lines,
};
use crate::command::ex_docmd_retired::normal_native;
use crate::value::mbyte::Position;
use core::{
    ffi::{CStr, c_void},
    mem,
};
use reovim_base::window_cursor;
use reovim_features::ex_command::ExCommand;
use reovim_state::typed_refs::{WindowRef, buf, win};

const IOSIZE: usize = 1025;
const IDS: [i32; 14] = [0, 1, 2048, 1, 1, 43, 0, 16, 1, 32, 8, 1, 6, 2];

use super::ex_cmds_retired::{
    check_cursor_lnum, get_digraph_for_char, get_indent_lnum, mark_adjust_nofold,
    transchar_nonprint, utf_iscomposing_first, vim_isprintc,
};

fn move_folds(first: i32, last: i32, dest: i32) {
    for win in super::ranges::live_buffer().windows() {
        crate::fold::move_range(win, first, last, dest);
    }
}

/// Changes the marks `'[` and `']` of the current buffer.
fn change_marks(change: impl FnOnce(&mut Position, &mut Position)) {
    let mut buffer = super::ranges::live_buffer_mut();
    let (mut start, mut end) = (
        buffer.as_ref().read(buf::OP_START),
        buffer.as_ref().read(buf::OP_END),
    );
    change(&mut start, &mut end);
    buffer.write(buf::OP_START, start);
    buffer.write(buf::OP_END, end);
}

pub(crate) fn reovim_do_move(first: i32, last: i32, mut dest: i32) -> i32 {
    if dest >= first && dest < last {
        crate::message::emsg_cstr(c"E134: Cannot move a range of lines into itself");
        return 0;
    }
    if dest == first - 1 || dest == last {
        window_cursor::set_cursor_line(if dest >= first {
            dest
        } else {
            dest + (last - first) + 1
        });
        return 1;
    }
    let buffer = crate::value::window::host::curbuf_live().expect("live curbuf");
    let start = crate::storage::memline::find_line_or_offset(buffer, first, None, true) as isize;
    let end = crate::storage::memline::find_line_or_offset(buffer, last + 1, None, true) as isize;
    let extent = end - start;
    let target =
        crate::storage::memline::find_line_or_offset(buffer, dest + 1, None, true) as isize;
    let count = last - first + 1;
    if crate::storage::undo::reovim_undo_save_current(dest, dest + 1) == 0 {
        return 0;
    }
    // A FileChangedRO that went to another window leaves another current buffer.
    let buffer = crate::value::window::host::curbuf_live().expect("live curbuf");
    let mut extra = 0;
    for line in first..=last {
        let mut current = buffer.to_mut();
        let text = crate::storage::memline::ml_get_line_bytes(&mut current, line + extra);
        let copied = crate::storage::memline::line_text(&text).to_vec();
        drop(text);
        crate::storage::memline::append_current_line(dest + line - first, &copied);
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
            change_marks(|start, end| (start.line, end.line) = (dest - count + 1, dest));
        }
        line_offset = -count;
        byte_offset = -extent;
    } else {
        mark_adjust_nofold(dest + 1, first - 1, count, 0, IDS[0]);
        move_folds(dest + 1, first - 1, last);
        if super::ex_cmds_retired::printing_native::modifier_flags() & IDS[2] == 0 {
            change_marks(|start, end| (start.line, end.line) = (dest + 1, dest + count));
        }
    }
    if super::ex_cmds_retired::printing_native::modifier_flags() & IDS[2] == 0 {
        change_marks(|start, end| (start.col, end.col) = (0, 0));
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
        super::ranges::live_buffer_mut(),
        dest + 1,
        i64::from(count),
        0,
    );
    if crate::storage::undo::reovim_undo_save_current(first + extra - 1, last + extra + 1) == 0 {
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
            fmt,
            &[crate::message::FormatArg::Unsigned(i64::from(count) as u64)],
        );
    }
    reovim_display::extmark::extmark_move_region(
        &mut reovim_base::live_state::current_buffer_mut().expect("a current buffer"),
        crate::storage::undo::extmark::Move {
            start_row: first - 1,
            start_col: 0,
            start_byte: start,
            extent_row: last - first + 1,
            extent_col: 0,
            extent_byte: extent,
            new_row: dest + line_offset,
            new_col: 0,
            new_byte: target + byte_offset,
        },
        IDS[1],
    );
    window_cursor::set_cursor_line(if dest >= first {
        dest
    } else {
        dest + (last - first) + 1
    });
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
        super::ranges::live_buffer_mut(),
        first + extra,
        0,
        i64::from(count),
    );
    1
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
    let Some(mut buf) = reovim_base::live_state::current_buffer_mut() else {
        return;
    };
    let extent = |of: Extent| crate::storage::undo::extmark::Extent {
        rows: of.lines,
        cols: of.columns,
        bytes: of.bytes,
    };
    let (old, new) = (extent(old), extent(new));
    crate::upcalls_l4_display::reovim_upcall_l4d_em_splice(
        &mut buf, row, column, old, new, FOR_UNDO,
    );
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
        LineChange::Text(line) => crate::storage::change::views::changed_bytes(
            reovim_base::live_state::CurrentView::get(),
            line,
            0,
        ),
        LineChange::Replaced(first, end, more) => {
            let added = i64::from(end - first);
            crate::storage::change::views::changed_lines(buffer, first, 0, end - more, more, false);
            crate::storage::updates::buf_updates_send_changes(
                super::ranges::live_buffer_mut(),
                first,
                added,
                added - i64::from(more),
            );
        }
    }
}

/// Deletes line `lnum` of the current buffer, which undo has saved.
pub(super) fn delete_line(lnum: i32) {
    crate::storage::memline::reovim_ml_delete_current(lnum, 0);
}

/// Inserts `text` below line `after` of the current buffer.
pub(super) fn append_line(after: i32, text: &CStr) -> bool {
    crate::storage::memline::append_current_terminated(after, text.to_bytes_with_nul())
}

/// The next line `:append` inserts: the text after a `|`, the next line of the command text, or
/// what the source of the command reads. `None` at the end of the input.
fn next_appended_line(e: &mut ExCommand<'_>, indent: i32) -> Option<Vec<u8>> {
    if let Some((b'|', rest)) = e.arg().split_first() {
        let line = rest.to_vec();
        e.split_arg_at(0);
        return Some(line);
    }
    if e.source().is_none() {
        return e.take_next_line();
    }
    let saved = normal_native::state();
    normal_native::set_state(IDS[10]);
    let in_loop = e.conditionals().loop_level > 0;
    let first_char = if in_loop { -1 } else { 0 };
    let line = e
        .source()
        .and_then(|source| source.next_line(first_char, indent, true))
        .map(|line| line.to_bytes().to_vec());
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
    let mut empty = super::ranges::live_buffer().has_no_lines();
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
        if read.is_some() || e.source().is_some() {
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
            crate::storage::change::reovim_change_appended(super::ranges::cur_buffer(), line, 1);
        } else {
            crate::storage::change::reovim_change_line_marks(line, 1, false);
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
    window_cursor::set_cursor_line(line);
    check_cursor_lnum(super::ranges::live_window());
    crate::command::ex_docmd_retired::beginline(IDS[12]);
    reovim_base::editor_globals::set_need_wait_return(false);
    reovim_base::editor_globals::set_ex_no_reprint(true);
}

/// # Safety
/// Cursor data is readable through its cluster; Native display/format callbacks preserve message buffer ownership.
pub fn reovim_do_ascii() {
    let file_format =
        || reovim_base::typed_refs::buffer_file_format(crate::value::window::host::curbuf_live());
    let mut shown = [0u8; IOSIZE];
    // The character with its composing characters: a copy, since what is shown can run code.
    let data = {
        let at = window_cursor::cursor();
        let mut buffer = super::ranges::live_buffer_mut();
        let line = crate::storage::memline::ml_get_line_bytes(&mut buffer, at.line);
        let line = crate::storage::memline::line_text(&line);
        let rest = &line[(at.col.max(0) as usize).min(line.len())..];
        rest[..reovim_base::mbyte::cluster_len(rest)].to_vec()
    };
    let len = data.len();
    if len == 0 {
        crate::message::msg_cstr(c"NUL", 0);
        return;
    }
    let mut clear = true;
    crate::message::reovim_msg_sb_eol();
    crate::message::reovim_msg_start();
    let (first_len, mut character) = reovim_base::utf8::decode_with_length_slice(&data);
    let mut offset = 0;
    if character < 0x80 {
        if character == 10 {
            character = 0;
        }
        let value = if character == 13 && file_format() == reovim_base::text::FileFormat::Mac {
            10
        } else {
            character
        };
        let mut extra = Vec::new();
        if vim_isprintc(character) && !(32..=126).contains(&character) {
            let mut nonprint = [0u8; 5];
            transchar_nonprint(
                crate::value::window::host::curbuf_live(),
                &mut nonprint,
                character,
            );
            let shown = crate::hashtab::cstr_prefix(&nonprint).0;
            extra = [b"  <", shown, b">"].concat();
        }
        let digraph = get_digraph_for_char(value);
        let trans = crate::message::translated(character, false, file_format());
        let trans_bytes = crate::hashtab::cstr_prefix(&trans).0;
        let mut buf = Vec::with_capacity(64);
        buf.push(b'<');
        buf.extend_from_slice(trans_bytes);
        buf.push(b'>');
        buf.extend_from_slice(&extra);
        if let Some(dig_bytes) = &digraph {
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
        let written = crate::message::copy_fixed_message(&mut shown, &buf);
        crate::message::msg_multiline_bytes(&shown[..written], 0, true, false, &mut clear);
        offset += first_len;
    }
    while offset < len {
        let (length, character) = reovim_base::utf8::decode_with_length_slice(&data[offset..]);
        let mut used = 0;
        if offset > 0 {
            shown[0] = b' ';
            used += 1;
        }
        shown[used] = b'<';
        used += 1;
        if utf_iscomposing_first(character) {
            shown[used] = b' ';
            used += 1;
        }
        used += reovim_base::unicode::char2bytes_slice(character, &mut shown[used..]);
        let digraph = get_digraph_for_char(character);
        let mut buf = Vec::with_capacity(64);
        if let Some(dig_bytes) = &digraph {
            if character < 0x10000 {
                let _ = std::io::Write::write_fmt(
                    &mut buf,
                    format_args!("> {character}, Hex {character:04x}, Oct {character:o}, Digr "),
                );
            } else {
                let _ = std::io::Write::write_fmt(
                    &mut buf,
                    format_args!("> {character}, Hex {character:08x}, Oct {character:o}, Digr "),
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
        let tail_len = crate::message::copy_fixed_message(&mut shown[used..], &buf);
        crate::message::msg_multiline_bytes(&shown[..used + tail_len], 0, true, false, &mut clear);
        offset += length;
    }
    if clear {
        crate::message::reovim_msg_clr_eos();
    }
    crate::message::reovim_msg_end();
}
