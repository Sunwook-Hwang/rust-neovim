//! Undo entry reversal splices saved lines through Rust text storage.
use super::{retired, *};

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

pub fn undo_apply(undo: bool, event: bool) {
    let mut buf = current_live_mut();
    let curwin = current_window_mut().map_or(ptr::null_mut(), |w| w.as_ptr());
    // SAFETY: Current buffer, window, and `U_CURHEAD` undo tree are live on the main editor thread.
    unsafe {
        let mut new_line = i32::MAX;
        let mut new_cursor = *cursor();
        let mut new_list: *mut Entry = ptr::null_mut();
        let header = buf.as_ref().read(buf::U_CURHEAD).cast::<Header>();
        retired::block_autocmds();
        let old_flags = (*header).flags;
        let new_flags = compute_header_flags(
            buf.as_ref().read(buf::CHANGED) != 0,
            buf.as_ref().read(buf::MLFLAGS) & 1 != 0,
            old_flags,
        );
        crate::upcalls::reovim_upcall_l5e_m_setpcmark();
        let marks = buf.field_ptr(buf::NAMED_MARKS).cast::<[Mark; 26]>();
        clear_mark_data(&mut *marks);
        let saved_marks = *marks;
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
            let saved_line = (*header).cursor.line;
            if saved_line >= top && saved_line <= top + new_size + 1 {
                new_cursor = (*header).cursor;
                new_line = -1;
            } else if top < new_line {
                let mut i = 0;
                while i < new_size && i < old_size {
                    let old = memline::ml_get_line_bytes(&mut buf, top + 1 + i);
                    if CStr::from_ptr(entry_lines[i as usize].cast()).to_bytes() != old {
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
            // Line 1 outlives the deletion of all lines, with its `:global` mark.
            let empties = old_size > 0 && old_size >= buf.as_ref().line_count();
            let first_marked = empties && memline::is_marked(&mut buf, 1);
            // Lines are replaced in place when nothing can see the state between deleting the old
            // and adding the new ones. A cursor left behind the end can: it moves to the start of
            // the closed fold there, and finding that fold evaluates 'foldexpr'.
            let lines_between = (buf.as_ref().line_count() - old_size).max(1);
            let cursor_behind = (*cursor()).line > lines_between;
            let new_array = if old_size > 0
                && old_size == new_size
                && !crate::large_file::is_active(buf.as_ref())
                && !(cursor_behind
                    && crate::upcalls::reovim_upcall_feat_fold_has_any_folding(curwin) != 0)
            {
                let array = allocation::reovim_xmalloc(size_of::<*mut u8>() * old_size as usize)
                    .cast::<*mut u8>();
                let array_slice = core::slice::from_raw_parts_mut(array, old_size as usize);
                memline::store_first_edit(&mut buf);
                for (i, (slot, &text)) in array_slice.iter_mut().zip(entry_lines.iter()).enumerate()
                {
                    let line = top + 1 + i as i32;
                    *slot = memline::ml_dup_line(&mut buf, line);
                    memline::reovim_ml_replace_current(line, text, true);
                    allocation::reovim_xfree(text.cast());
                }
                allocation::reovim_xfree((*entry).lines.cast());
                memline::unmark_new_lines(&mut buf, top + 1, old_size);
                if empties {
                    memline::count_emptied_buffer(&mut buf);
                }
                if cursor_behind {
                    (*cursor()).line = lines_between;
                }
                array
            } else {
                let array = if old_size > 0 {
                    let array =
                        allocation::reovim_xmalloc(size_of::<*mut u8>() * old_size as usize)
                            .cast::<*mut u8>();
                    let array_slice = core::slice::from_raw_parts_mut(array, old_size as usize);
                    if old_size > 1 {
                        for (i, slot) in array_slice.iter_mut().enumerate() {
                            *slot = memline::ml_dup_line(&mut buf, top + 1 + i as i32);
                        }
                        if old_size >= buf.as_ref().line_count() {
                            empty = true;
                        }
                        memline::reovim_ml_delete_range(buf.as_ptr(), top + 1, old_size, 0);
                    } else {
                        let line = top + 1;
                        array_slice[0] = memline::ml_dup_line(&mut buf, line);
                        if buf.as_ref().line_count() == 1 {
                            empty = true;
                        }
                        memline::reovim_ml_delete_current(line, 0);
                    }
                    array
                } else {
                    ptr::null_mut()
                };
                retired::check_cursor_lnum(curwin);
                if !entry_lines.is_empty() {
                    for (i, &text) in entry_lines.iter().enumerate() {
                        let line = top + i as i32;
                        if empty && line == 0 {
                            memline::reovim_ml_replace_current(1, text, true);
                        } else {
                            memline::reovim_ml_append_current(line, text, 0, 0);
                        }
                        allocation::reovim_xfree(text.cast());
                    }
                    allocation::reovim_xfree((*entry).lines.cast());
                }
                array
            };
            if empties {
                memline::unmark_new_lines(&mut buf, 1, 1);
                if first_marked {
                    memline::mark_line(&mut buf, 1);
                }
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
        *cursor() = new_cursor;
        retired::check_cursor_lnum(curwin);
        (*header).entry = new_list;
        (*header).flags = new_flags;
        if old_flags & 2 != 0 && retired::buffer_empty(buf.as_ptr()) {
            let ml_flags = buf.as_ref().read(buf::MLFLAGS);
            buf.write(buf::MLFLAGS, ml_flags | 1);
        }
        if old_flags & 1 != 0 {
            retired::changed(buf.as_ptr());
        } else {
            retired::change_unchanged(buf.as_ptr(), false, true);
        }
        if event {
            retired::update_tick(buf.as_ptr());
        }
        let named_marks = &mut *buf.field_ptr(buf::NAMED_MARKS).cast::<[Mark; 26]>();
        for (i, saved) in saved_marks.into_iter().enumerate() {
            if (*header).marks[i].position.line != 0 {
                allocation::reovim_xfree(named_marks[i].additional.cast());
                named_marks[i] = (*header).marks[i];
            }
            if saved.position.line != 0 {
                (*header).marks[i] = saved;
            } else {
                (*header).marks[i].position.line = 0;
            }
        }
        if (*header).visual.start.line != 0 {
            *buf.field_ptr(buf::VISUAL).cast::<Visual>() = (*header).visual;
            (*header).visual = visual;
        }
        if (*header).cursor.line == (*cursor()).line - 1 && (*cursor()).line > 1 {
            (*cursor()).line -= 1;
        }
        if (*cursor()).line <= buf.as_ref().line_count() {
            if (*header).cursor.line == (*cursor()).line {
                (*cursor()).col = (*header).cursor.col;
                if crate::upcalls::reovim_upcall_l5i_st_virtual_active(curwin)
                    && (*header).cursor_column >= 0
                {
                    crate::upcalls::reovim_upcall_l5c_coladvance(curwin, (*header).cursor_column);
                } else {
                    (*cursor()).extra = 0;
                }
            } else {
                retired::beginline(6);
            }
        } else {
            (*cursor()).col = 0;
            (*cursor()).extra = 0;
        }
        crate::upcalls::reovim_upcall_l5c_check_cursor(curwin);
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
