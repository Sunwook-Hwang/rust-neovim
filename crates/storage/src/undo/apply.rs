//! Undo entry reversal splices saved lines through Rust text storage.
use super::{retired, *};
use reovim_base::Mark;
use reovim_base::buffer_marks::{BufferMark, BufferMarks};
use reovim_base::window_cursor::{
    cursor, set_cursor, set_cursor_col, set_cursor_line, update_cursor,
};

/// This many lines of an entry are put back into the large-file store in one operation.
const RESTORED_AT_ONCE: usize = 4096;

#[inline]
fn compute_header_flags(changed: bool, buf_empty_flag: bool, old_flags: i32) -> i32 {
    i32::from(changed) | if buf_empty_flag { 2 } else { 0 } | (old_flags & 4)
}

#[inline]
fn validate_entry_bounds(top: i32, bottom: i32, line_count: i32) -> bool {
    // A negative line can only come from a damaged undo file.
    (0..=line_count).contains(&top) && top < bottom && bottom <= line_count + 1
}

#[inline]
fn update_op_end_line(end_line: i32, top: i32, new_size: i32) -> i32 {
    let candidate = if new_size == 0 {
        top + 1
    } else {
        top + new_size
    };
    end_line.max(candidate)
}

/// Adds `lines` below line `line` of a buffer in the large-file store.
#[inline(never)]
fn restore_at_once(buf: &mut LiveBufferMut<'_>, line: i32, lines: &[HeapText]) {
    let texts: Vec<&[u8]> = lines.iter().map(|line| line.to_bytes_with_nul()).collect();
    memline::append_lines_at_once(buf, line, &texts[..], 0..texts.len());
}

/// Puts `lines` below line `top` of `buf`. `was_empty` says that the buffer has only the empty line
/// that stands for no lines, which the first one replaces then.
fn restore_lines(buf: &mut LiveBufferMut<'_>, top: i32, lines: Vec<HeapText>, was_empty: bool) {
    // The large-file store takes all lines behind the first one in a few operations.
    let at_once = lines.len() > 1 && crate::large_file::is_active(buf.as_ref());
    let one_by_one = if at_once { 1 } else { lines.len() };
    let mut line = top;
    let mut lines = lines.into_iter();
    for text in lines.by_ref().take(one_by_one) {
        if was_empty && line == 0 {
            memline::replace_current_line(1, text.to_bytes());
        } else {
            memline::append_line(buf, line, &text);
        }
        line += 1;
    }
    while lines.len() > 0 {
        let run = lines.len().min(RESTORED_AT_ONCE);
        restore_at_once(buf, line, &lines.as_slice()[..run]);
        line += run as i32;
        // The old copies of a run are freed before the next one is added.
        lines.by_ref().take(run).for_each(drop);
    }
}

/// Where the cursor goes, which the entry decides that comes first in the text.
struct NewCursor {
    position: Position,
    /// The line above the first changed one so far, -1 when the saved cursor was in an entry.
    line: i32,
}

/// Puts the lines of `entry` back and keeps those that were there. False when the text of `buf` is not
/// the one that the entry was saved from.
fn apply_entry(
    buf: &mut LiveBufferMut<'_>,
    entry: &mut Entry,
    is_last: bool,
    saved_cursor: Position,
    new_cursor: &mut NewCursor,
    event: bool,
) -> bool {
    let top = entry.top;
    let line_count = buf.as_ref().line_count();
    let bottom = if entry.bottom == 0 {
        line_count + 1
    } else {
        entry.bottom
    };
    if !validate_entry_bounds(top, bottom, line_count) {
        return false;
    }
    let old_size = bottom - top - 1;
    let new_size = entry.size();
    if saved_cursor.line >= top && saved_cursor.line <= top + new_size + 1 {
        *new_cursor = NewCursor {
            position: saved_cursor,
            line: -1,
        };
    } else if top < new_cursor.line {
        let same = (top + 1..bottom)
            .zip(&entry.lines)
            .take_while(|&(line, text)| memline::ml_get_line_bytes(buf, line) == text.to_bytes())
            .count() as i32;
        if (same == new_size && new_cursor.line == i32::MAX && is_last) || same < new_size {
            new_cursor.line = top + if same < new_size { same } else { 0 };
            new_cursor.position.line = new_cursor.line + 1;
        }
    }
    let mut was_empty = false;
    let mut lines = core::mem::take(&mut entry.lines);
    if (old_size, new_size) == (1, 1) {
        // One line for one line: the list serves again.
        let text = core::mem::replace(&mut lines[0], memline::ml_dup_line(buf, top + 1));
        was_empty = buf.as_ref().line_count() <= 1;
        memline::delete_lines_backwards(buf, top + 1, 1);
        retired::check_cursor_lnum(crate::change::curwin());
        if was_empty && top == 0 {
            memline::replace_current_line(1, text.to_bytes());
        } else {
            memline::append_line(buf, top, &text);
        }
        entry.lines = lines;
    } else {
        if old_size > 0 {
            entry.lines = (top + 1..bottom)
                .map(|line| memline::ml_dup_line(buf, line))
                .collect();
            was_empty = old_size >= buf.as_ref().line_count();
            memline::delete_lines_backwards(buf, top + 1, old_size);
        }
        retired::check_cursor_lnum(crate::change::curwin());
        restore_lines(buf, top, lines, was_empty);
    }
    let added = new_size - old_size;
    if added != 0 {
        crate::upcalls::reovim_upcall_l5e_m_adjust(top + 1, top + old_size, i32::MAX, added, 0);
        for mark in [buf::OP_START, buf::OP_END] {
            buf.update(mark, |at| {
                if at.line > top + old_size {
                    at.line += added;
                }
            });
        }
    }
    if old_size > 0 || new_size > 0 {
        retired::change_lines(buf.as_ptr(), top + 1, 0, bottom, added, event);
        let window = crate::change::curwin();
        if crate::upcalls::reovim_upcall_l3_spell_check_window(window.as_ptr())
            && bottom <= buf.as_ref().line_count()
        {
            retired::redrawWinline(window, bottom);
        }
    }
    buf.update(buf::OP_START, |at| at.line = at.line.min(top + 1));
    buf.update(buf::OP_END, |at| {
        at.line = update_op_end_line(at.line, top, new_size);
    });
    retired::add_u_newcount(new_size);
    retired::add_u_oldcount(old_size);
    entry.bottom = top + new_size + 1;
    true
}

/// Undoes or redoes the current step of the current buffer (`u_undoredo()`).
///
/// The entries and the notes about the marks are taken out of the step while the text changes, and
/// nothing of the steps is borrowed then.
pub fn undo_apply(undo: bool, event: bool) {
    let mut buf = current_live_mut();
    let step = buf.read(buf::U_CURHEAD);
    let taken = steps::with_step_mut(step, |header| {
        let entries = core::mem::take(&mut header.entries);
        (entries, header.cursor, header.flags)
    });
    let Some((mut entries, saved_cursor, old_flags)) = taken else {
        return;
    };
    retired::block_autocmds();
    let new_flags = compute_header_flags(
        buf.read(buf::CHANGED) != 0,
        buf.as_ref().has_no_lines(),
        old_flags,
    );
    let mut new_cursor = NewCursor {
        position: cursor(),
        line: i32::MAX,
    };
    crate::upcalls::reovim_upcall_l5e_m_setpcmark();
    let saved_marks = buf.with_marks(BufferMarks::take_named);
    let visual = buf.read(buf::VISUAL_AREA);
    let line_count = buf.as_ref().line_count();
    for (mark, line) in [(buf::OP_START, line_count), (buf::OP_END, 0)] {
        buf.update(mark, |at| (at.line, at.col) = (line, 0));
    }
    for at in (0..entries.len()).rev() {
        let entry = &mut entries[at];
        if !apply_entry(
            &mut buf,
            entry,
            at == 0,
            saved_cursor,
            &mut new_cursor,
            event,
        ) {
            retired::unblock_autocmds();
            // The step keeps what nvim still finds in it: the entry that was applied first.
            let first = entries.len() - 1;
            if at < first {
                entries.drain(..first);
            }
            steps::with_step_mut(step, |header| {
                header.bottom_entry = header
                    .bottom_entry
                    .filter(|&open| at == first || open == first)
                    .map(|open| open.min(entries.len() - 1));
                header.entries = entries;
            });
            reovim_base::upcalls::siemsg(b"E438: u_undo: line numbers wrong");
            retired::changed(buf.as_ptr());
            return;
        }
    }
    // What was applied last is the first one the other way.
    entries.reverse();
    let line_count = buf.as_ref().line_count();
    for mark in [buf::OP_START, buf::OP_END] {
        buf.update(mark, |at| at.line = at.line.min(line_count));
    }
    let extmarks = steps::with_step_mut(step, |header| core::mem::take(&mut header.extmarks));
    let mut extmarks = extmarks.unwrap_or_default();
    if buf.read(buf::UPDATE_CALLBACKS_SIZE) != 0 {
        extmark::count_old_sizes(buf.as_ref(), &mut extmarks);
    }
    if undo {
        for extmark in extmarks.iter().rev() {
            retired::extmark_apply_undo(*extmark, undo);
        }
    } else {
        for extmark in &extmarks {
            retired::extmark_apply_undo(*extmark, undo);
        }
    }
    if old_flags & 4 != 0 {
        retired::update_unload(&mut buf, true);
    }
    set_cursor(new_cursor.position);
    retired::check_cursor_lnum(crate::change::curwin());
    if old_flags & 2 != 0 {
        memline::ml_undone_to_no_lines(&mut buf);
    }
    if old_flags & 1 != 0 {
        retired::changed(buf.as_ptr());
    } else {
        retired::change_unchanged(buf.as_ref(), false, true);
    }
    if event {
        retired::update_tick(buf.as_ptr());
    }
    let last = entries.len().wrapping_sub(1);
    let applied = steps::with_steps_mut(|steps| {
        let header = steps.get_mut(step)?;
        header.bottom_entry = header.bottom_entry.map(|open| last.saturating_sub(open));
        header.entries = entries;
        header.extmarks = extmarks;
        header.flags = new_flags;
        swap_marks(&mut buf, &mut header.marks, saved_marks);
        if header.visual.start.line != 0 {
            buf.write(buf::VISUAL_AREA, header.visual);
            header.visual = visual;
        }
        let before = header.next;
        let (sequence, time) = (header.sequence, header.time);
        Some(Applied {
            cursor_column: header.cursor_column,
            save_number: header.save_number,
            time,
            sequence: if undo {
                steps.get(before).map_or(0, |header| header.sequence)
            } else {
                sequence
            },
        })
    });
    if saved_cursor.line == cursor().line - 1 && cursor().line > 1 {
        set_cursor_line(cursor().line - 1);
    }
    if cursor().line <= buf.as_ref().line_count() {
        if saved_cursor.line == cursor().line {
            set_cursor_col(saved_cursor.col);
            let window = crate::change::curwin();
            let column = applied.as_ref().map_or(-1, |step| step.cursor_column);
            if crate::upcalls::reovim_upcall_l5i_st_virtual_active(window.as_ptr()) && column >= 0 {
                crate::upcalls::reovim_upcall_l5c_coladvance(window, column);
            } else {
                update_cursor(|pos| pos.extra = 0);
            }
        } else {
            retired::beginline(6);
        }
    } else {
        set_cursor_col(0);
        update_cursor(|pos| pos.extra = 0);
    }
    crate::upcalls::reovim_upcall_l5c_check_cursor(crate::change::curwin());
    if let Some(step) = applied {
        buf.write(buf::U_SEQ_CUR, step.sequence);
        if step.save_number != 0 {
            let number = step.save_number.wrapping_sub(i32::from(undo));
            buf.write(buf::U_SAVE_NR_CUR, number);
        }
        buf.write(buf::U_TIME_CUR, step.time);
    }
    retired::unblock_autocmds();
}

/// What a step that was applied says about the state of the buffer.
struct Applied {
    cursor_column: i32,
    save_number: i32,
    time: i64,
    /// The number of the step that the text is the result of.
    sequence: i32,
}

/// Sets the marks `'a` to `'z` that the step kept, and makes it keep `saved`, those of the buffer.
fn swap_marks(
    buf: &mut LiveBufferMut<'_>,
    kept: &mut Option<Box<[Mark; 26]>>,
    saved: Option<Box<[Mark; 26]>>,
) {
    for (name, mark) in BufferMark::named().zip(kept.iter().flat_map(|marks| marks.iter())) {
        if mark.position.line != 0 {
            buf.set_mark(name, *mark);
        }
    }
    *kept = saved;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_pure_helpers() {
        assert_eq!(compute_header_flags(true, false, 4), 5);
        assert_eq!(compute_header_flags(false, true, 0), 2);
        assert!(validate_entry_bounds(0, 2, 1));
        assert!(!validate_entry_bounds(2, 2, 5));
        assert!(!validate_entry_bounds(0, 7, 5));
        assert!(!validate_entry_bounds(-1, 2, 5));
        assert!(!validate_entry_bounds(i32::MIN, 2, 5));
        assert_eq!(update_op_end_line(0, 3, 0), 4);
        assert_eq!(update_op_end_line(10, 3, 2), 10);
        assert_eq!(update_op_end_line(4, 3, 5), 8);
    }
}
