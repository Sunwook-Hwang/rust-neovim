//! Undo entry reversal splices saved lines through Rust text storage.
use super::{retired, *};
use reovim_base::buffer_marks::{BufferMark, BufferMarks};
use reovim_base::window_cursor::{
    cursor, set_cursor, set_cursor_col, set_cursor_line, update_cursor,
};

/// This many lines of an entry are put back into the large-file store in one operation.
const RESTORED_AT_ONCE: i32 = 4096;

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

/// Adds `texts` below line `line` of a buffer in the large-file store.
#[inline(never)]
fn restore_at_once<'a>(
    buf: &mut LiveBufferMut<'_>,
    line: i32,
    texts: impl Iterator<Item = &'a [u8]>,
) -> Vec<&'a [u8]> {
    let texts: Vec<&[u8]> = texts.collect();
    memline::append_lines_at_once(buf, line, &texts[..], 0..texts.len());
    texts
}

pub fn undo_apply(undo: bool, event: bool) {
    let mut buf = current_live_mut();
    let curwin = current_window_mut().map_or(ptr::null_mut(), |w| w.as_ptr());
    // SAFETY: Current buffer, window, and `U_CURHEAD` undo tree are live on the main editor thread.
    unsafe {
        let mut new_line = i32::MAX;
        let mut new_cursor = cursor();
        let mut new_list: *mut Entry = ptr::null_mut();
        let header = buf.as_ref().read(buf::U_CURHEAD).cast::<Header>();
        retired::block_autocmds();
        let old_flags = (*header).flags;
        let new_flags = compute_header_flags(
            buf.as_ref().read(buf::CHANGED) != 0,
            buf.as_ref().has_no_lines(),
            old_flags,
        );
        crate::upcalls::reovim_upcall_l5e_m_setpcmark();
        let saved_marks = buf.with_marks(BufferMarks::take_named);
        let visual = *buf.field_ptr(buf::VISUAL).cast::<Visual>();
        let op_start = buf.field_ptr(buf::OPERATION_START).cast::<Position>();
        let op_end = buf.field_ptr(buf::OPERATION_END).cast::<Position>();
        (*op_start).line = buf.as_ref().line_count();
        (*op_start).col = 0;
        (*op_end).line = 0;
        (*op_end).col = 0;
        let mut entry = (*header).entry;
        while !entry.is_null() {
            let top = (*entry).top;
            let line_count = buf.as_ref().line_count();
            let bottom = if (*entry).bottom == 0 {
                line_count + 1
            } else {
                (*entry).bottom
            };
            if !validate_entry_bounds(top, bottom, line_count) {
                retired::unblock_autocmds();
                const MSG: &[u8] = b"E438: u_undo: line numbers wrong";
                reovim_base::upcalls::siemsg(MSG);
                retired::changed(buf.as_ptr());
                return;
            }
            let old_size = bottom - top - 1;
            let new_size = (*entry).size;
            let entry_lines = if new_size > 0 {
                core::slice::from_raw_parts((*entry).lines, new_size as usize)
            } else {
                &[]
            };
            // The first text is measured once: most entries of a :global hold one line.
            let first_text = entry_lines
                .first()
                .map_or(c"", |&text| CStr::from_ptr(text.cast()));
            let text_at = |i: i32| match i {
                0 => first_text,
                _ => CStr::from_ptr((*(*entry).lines.add(i as usize)).cast()),
            };
            let saved_line = (*header).cursor.line;
            if saved_line >= top && saved_line <= top + new_size + 1 {
                new_cursor = (*header).cursor;
                new_line = -1;
            } else if top < new_line {
                let mut i = 0;
                while i < new_size && i < old_size {
                    let old = memline::ml_get_line_bytes(&mut buf, top + 1 + i);
                    if text_at(i).to_bytes() != old {
                        break;
                    }
                    i += 1;
                }
                if i == new_size && new_line == i32::MAX && (*entry).next.is_null() {
                    new_line = top;
                    new_cursor.line = new_line + 1;
                } else if i < new_size {
                    new_line = top + i;
                    new_cursor.line = new_line + 1;
                }
            }
            let mut empty = false;
            // One line for one line: the array serves again.
            let kept_array = (old_size, new_size) == (1, 1);
            let new_array = if old_size > 0 {
                let array = if kept_array {
                    (*entry).lines
                } else {
                    allocation::reovim_xmalloc(size_of::<*mut u8>() * old_size as usize).cast()
                };
                let array_slice = core::slice::from_raw_parts_mut(array, old_size as usize);
                for (i, slot) in array_slice.iter_mut().enumerate() {
                    *slot = memline::ml_dup_line(&mut buf, top + 1 + i as i32);
                }
                empty = old_size >= buf.as_ref().line_count();
                memline::delete_lines_backwards(&mut buf, top + 1, old_size);
                array
            } else {
                ptr::null_mut()
            };
            retired::check_cursor_lnum(crate::change::curwin());
            // The large-file store takes all lines behind the first one in a few operations.
            let at_once = new_size > 1 && crate::large_file::is_active(buf.as_ref());
            let one_by_one = if at_once { 1 } else { new_size };
            for i in 0..one_by_one {
                let (line, text) = (top + i, text_at(i));
                if empty && line == 0 {
                    memline::reovim_ml_replace_current(1, text.as_ptr().cast_mut().cast(), true);
                } else {
                    memline::append_line(&mut buf, line, text);
                }
                allocation::reovim_xfree(text.as_ptr().cast_mut().cast());
            }
            let mut i = one_by_one;
            while i < new_size {
                let run = i..new_size.min(i + RESTORED_AT_ONCE);
                let texts = run.map(|i| text_at(i).to_bytes_with_nul());
                let texts = restore_at_once(&mut buf, top + i, texts);
                i += texts.len() as i32;
                // The old copies of a run are freed before the next one is added.
                for text in texts {
                    allocation::reovim_xfree(text.as_ptr().cast_mut().cast());
                }
            }
            if new_size > 0 && !kept_array {
                allocation::reovim_xfree((*entry).lines.cast());
            }
            if old_size != new_size {
                crate::upcalls::reovim_upcall_l5e_m_adjust(
                    top + 1,
                    top + old_size,
                    i32::MAX,
                    new_size - old_size,
                    0,
                );
                for p in [op_start, op_end] {
                    if (*p).line > top + old_size {
                        (*p).line += new_size - old_size;
                    }
                }
            }
            if old_size > 0 || new_size > 0 {
                retired::change_lines(buf.as_ptr(), top + 1, 0, bottom, new_size - old_size, event);
                if crate::upcalls::reovim_upcall_l3_spell_check_window(curwin)
                    && bottom <= buf.as_ref().line_count()
                {
                    retired::redrawWinline(curwin, bottom);
                }
            }
            (*op_start).line = (*op_start).line.min(top + 1);
            (*op_end).line = update_op_end_line((*op_end).line, top, new_size);
            retired::add_u_newcount(new_size);
            retired::add_u_oldcount(old_size);
            (*entry).size = old_size;
            (*entry).lines = new_array;
            (*entry).bottom = top + new_size + 1;
            let next = (*entry).next;
            (*entry).next = new_list;
            new_list = entry;
            entry = next;
        }
        let line_count = buf.as_ref().line_count();
        for p in [op_start, op_end] {
            (*p).line = (*p).line.min(line_count);
        }
        let mut extmarks = core::mem::take(&mut (*header).extmarks);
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
        (*header).extmarks = extmarks;
        if (*header).flags & 4 != 0 {
            retired::update_unload(buf.as_ptr(), true);
        }
        set_cursor(new_cursor);
        retired::check_cursor_lnum(crate::change::curwin());
        (*header).entry = new_list;
        (*header).flags = new_flags;
        if old_flags & 2 != 0 {
            memline::ml_undone_to_no_lines(&mut buf);
        }
        if old_flags & 1 != 0 {
            retired::changed(buf.as_ptr());
        } else {
            retired::change_unchanged(buf.as_ptr(), false, true);
        }
        if event {
            retired::update_tick(buf.as_ptr());
        }
        for ((name, saved), kept) in BufferMark::named()
            .zip(saved_marks)
            .zip(&mut (*header).marks)
        {
            if kept.position.line != 0 {
                buf.set_mark(name, *kept);
            }
            if saved.position.line != 0 {
                *kept = saved;
            } else {
                kept.position.line = 0;
            }
        }
        if (*header).visual.start.line != 0 {
            *buf.field_ptr(buf::VISUAL).cast::<Visual>() = (*header).visual;
            (*header).visual = visual;
        }
        if (*header).cursor.line == cursor().line - 1 && cursor().line > 1 {
            set_cursor_line(cursor().line - 1);
        }
        if cursor().line <= buf.as_ref().line_count() {
            if (*header).cursor.line == cursor().line {
                set_cursor_col((*header).cursor.col);
                if crate::upcalls::reovim_upcall_l5i_st_virtual_active(curwin)
                    && (*header).cursor_column >= 0
                {
                    crate::upcalls::reovim_upcall_l5c_coladvance(
                        crate::change::curwin(),
                        (*header).cursor_column,
                    );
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
        buf.write(buf::U_SEQ_CUR, (*header).sequence);
        if undo {
            buf.write(
                buf::U_SEQ_CUR,
                if (*header).next.pointer.is_null() {
                    0
                } else {
                    (*(*header).next.pointer).sequence
                },
            );
        }
        if (*header).save_number != 0 {
            buf.write(
                buf::U_SAVE_NR_CUR,
                (*header).save_number.wrapping_sub(i32::from(undo)),
            );
        }
        buf.write(buf::U_TIME_CUR, (*header).time);
        retired::unblock_autocmds();
    }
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
