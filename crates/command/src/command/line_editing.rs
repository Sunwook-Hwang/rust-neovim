//! Line movement, Ex insertion and character display controllers.
use super::{
    ex_cmds_retired::append_indent_ptr,
    lines::Getter,
    operations::cursor,
    ranges::{Exarg, lines},
};
use crate::command::ex_docmd_retired::normal_native;
use crate::{
    allocation::{reovim_xfree, reovim_xmemdupz, reovim_xstrdup, reovim_xstrnsave},
    garray::string_len,
    unicode::reovim_utf_char2bytes,
    utf8::{reovim_utf_ptr2char, reovim_utf_ptr2len},
    value::mbyte::Position,
};
use core::{ffi::c_void, mem, ptr};
use reovim_state::typed_refs::{BufferRef, TabpageRef, WindowRef, buf, tab, win};

const IOSIZE: usize = 1025;
const IDS: [i32; 14] = [0, 1, 2048, 1, 1, 43, 0, 16, 1, 32, 8, 1, 6, 2];

use super::ex_cmds_retired::{
    check_cursor_lnum, foldMoveRange, get_cursor_pos_ptr, get_digraph_for_char, get_fileformat,
    get_indent_lnum, mark_adjust_nofold, transchar_nonprint, utf_iscomposing_first, vim_isprintc,
};

fn move_folds(first: i32, last: i32, dest: i32) {
    // SAFETY: Main-thread tab/window lists and fold state are initialized.
    unsafe {
        let mut tab = *super::ranges::first_tab();
        while !tab.is_null() {
            let mut win = if tab == *super::ranges::tab() {
                *super::ranges::first_window()
            } else {
                TabpageRef::from_raw_unchecked(tab).read(tab::FIRST)
            };
            while !win.is_null() {
                let win_ref = WindowRef::from_raw_unchecked(win);
                if win_ref.read(win::BUFFER) == super::ranges::cur_buffer() {
                    foldMoveRange(
                        win,
                        win_ref.field(win::FOLDS).cast::<crate::garray::GArray>(),
                        first,
                        last,
                        dest,
                    );
                }
                win = win_ref.read(win::NEXT);
            }
            tab = TabpageRef::from_raw_unchecked(tab).read(tab::NEXT);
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
            && i64::from(count) > super::ex_cmds_retired::printing_native::report()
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

/// # Safety
/// Getter owns each returned line; the Ex stack and buffer remain live while the callback may replace current state.
pub(crate) fn reovim_ex_append(e: *mut Exarg) {
    // SAFETY: `e` is a valid main-thread `Exarg` pointer for `:append`/`:insert`.
    unsafe {
        let mut undo = false;
        let mut line = (*e).line2;
        let mut indent = 0;
        let mut empty = crate::command::ranges::live_buffer().read(buf::MLFLAGS) & IDS[4] != 0;
        if (*e).forceit != 0 {
            let cur_buf = BufferRef::from_raw_unchecked(super::ranges::cur_buffer());
            cur_buf.write(
                buf::AUTOINDENT,
                i32::from(cur_buf.read(buf::AUTOINDENT) == 0),
            );
        }
        if (*e).cmdidx != IDS[5]
            && crate::command::ranges::live_buffer().read(buf::AUTOINDENT) != 0
            && line > 0
        {
            *append_indent_ptr() = get_indent_lnum(line);
        }
        if (*e).cmdidx != IDS[6] {
            line -= 1;
        }
        if empty && line == 1 {
            line = 0;
        }
        normal_native::set_state(IDS[7]);
        if crate::command::ranges::live_buffer().read(buf::INSERT_MODE) == i64::from(IDS[8]) {
            normal_native::set_state(normal_native::state() | IDS[9]);
        }
        loop {
            reovim_base::editor_globals::set_msg_scroll(1);
            reovim_base::editor_globals::set_need_wait_return(false);
            if crate::command::ranges::live_buffer().read(buf::AUTOINDENT) != 0 {
                if *append_indent_ptr() >= 0 {
                    indent = *append_indent_ptr();
                    *append_indent_ptr() = -1;
                } else if line > 0 {
                    indent = get_indent_lnum(line);
                }
            }
            let text = if *(*e).arg == b'|' {
                let text = reovim_xstrdup((*e).arg.add(1));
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
                let text =
                    reovim_xmemdupz((*e).nextcmd.cast(), end.offset_from((*e).nextcmd) as usize)
                        .cast::<u8>();
                (*e).nextcmd = if *end != 0 {
                    end.add(1)
                } else {
                    ptr::null_mut()
                };
                text
            } else {
                let saved = normal_native::state();
                normal_native::set_state(IDS[10]);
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
                normal_native::set_state(saved);
                text
            };
            reovim_base::editor_globals::set_lines_left(
                super::ex_cmds_retired::printing_native::rows() - 1,
            );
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
                || (!undo
                    && crate::storage::undo::reovim_undo_save_current(
                        line,
                        line + 1 + i32::from(empty),
                    ) == 0)
            {
                reovim_xfree(text.cast());
                break;
            }
            if *position == 0 {
                *text = 0;
            }
            undo = true;
            crate::storage::memline::reovim_ml_append_current(line, text, 0, 0);
            if empty {
                crate::storage::change::reovim_change_appended(
                    super::ranges::cur_buffer(),
                    line,
                    1,
                );
            } else {
                crate::storage::change::reovim_change_line_marks(line, 1, false);
            }
            reovim_xfree(text.cast());
            line += 1;
            if empty {
                crate::storage::memline::reovim_ml_delete_current(2, 0);
                empty = false;
            }
        }
        normal_native::set_state(IDS[11]);
        super::ex_docmd_retired::ui_cursor_shape();
        if (*e).forceit != 0 {
            let cur_buf = BufferRef::from_raw_unchecked(super::ranges::cur_buffer());
            cur_buf.write(
                buf::AUTOINDENT,
                i32::from(cur_buf.read(buf::AUTOINDENT) == 0),
            );
        }
        if super::ex_cmds_retired::printing_native::modifier_flags() & IDS[2] == 0 {
            let cur_buf = BufferRef::from_raw_unchecked(super::ranges::cur_buffer());
            let start = cur_buf.field(buf::OP_START);
            let end = cur_buf.field(buf::OP_END);
            (*start).line = if (*e).line2 < lines() {
                (*e).line2 + 1
            } else {
                lines()
            };
            if (*e).cmdidx != IDS[6] {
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
        (*cursor()).line = line;
        check_cursor_lnum(super::ranges::cur_window());
        crate::command::ex_docmd_retired::beginline(IDS[12]);
        reovim_base::editor_globals::set_need_wait_return(false);
        reovim_base::editor_globals::set_ex_no_reprint(true);
    }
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
