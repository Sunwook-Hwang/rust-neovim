//! Undo entry reversal splices saved lines through Rust text storage.
use super::updates;
use super::{codec::Extmark, retired, *};
unsafe fn operator(b: *mut c_void, offset: usize) -> *mut Position {
    unsafe { field(b, offset) }
}
/// # Safety
/// Current header/entries own their line arrays; Native autocommands are blocked during reversal.
pub unsafe fn undo_apply(undo: bool, event: bool) {
    unsafe {
        let mut new_line = i32::MAX;
        let mut new_cursor = *cursor();
        let mut new_list: *mut Entry = ptr::null_mut();
        let header = *field::<*mut Header>(current(), B_U_CURHEAD);
        retired::block_autocmds();
        super::retired::reovim_undo_native_check(false);
        let old_flags = (*header).flags;
        let new_flags =
            i32::from(*field::<i32>(current(), super::window::BUFFER_CHANGED_FLAG) != 0)
                | if (*state(current())).flags & 1 != 0 {
                    2
                } else {
                    0
                }
                | (old_flags & 4);
        crate::upcalls::reovim_upcall_l2_undo_setpcmark();
        let marks = field::<Mark>(current(), save::B_NAMEDM);
        reovim_undo_clear_mark_data(marks);
        let mut saved_marks = core::mem::MaybeUninit::<[Mark; 26]>::uninit();
        ptr::copy(marks, saved_marks.as_mut_ptr().cast(), 26);
        let saved_marks = saved_marks.assume_init();
        let visual = *field::<Visual>(current(), save::B_VISUAL);
        (*operator(current(), retired::B_OP_START)).line = (*state(current())).count;
        (*operator(current(), retired::B_OP_START)).col = 0;
        (*operator(current(), retired::B_OP_END)).line = 0;
        (*operator(current(), retired::B_OP_END)).col = 0;
        let mut entry = (*header).entry;
        while !entry.is_null() {
            let top = (*entry).top;
            let bottom = if (*entry).bottom == 0 {
                (*state(current())).count + 1
            } else {
                (*entry).bottom
            };
            if top > (*state(current())).count
                || top >= bottom
                || bottom > (*state(current())).count + 1
            {
                retired::unblock_autocmds();
                retired::reovim_undo_native_apply_error();
                retired::changed(current());
                return;
            }
            let old_size = bottom - top - 1;
            let new_size = (*entry).size;
            let saved_line = (*header).cursor.line;
            if saved_line >= top && saved_line <= top + new_size + 1 {
                new_cursor = (*header).cursor;
                new_line = -1;
            } else if top < new_line {
                let mut i = 0;
                while i < new_size && i < old_size {
                    let old =
                        memline::reovim_ml_get_impl(current(), top + 1 + i, false);
                    if CStr::from_ptr((*(*entry).lines.add(i as usize)).cast())
                        != CStr::from_ptr(old.cast())
                    {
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
            let new_array = if old_size > 0
                && old_size == new_size
                && !crate::large_file::is_active(current())
            {
                let array = allocation::reovim_xmalloc(
                    size_of::<*mut u8>() * old_size as usize,
                )
                .cast::<*mut u8>();
                for i in 0..old_size {
                    let line = top + 1 + i;
                    *array.add(i as usize) = reovim_undo_copy_line(current(), line);
                    let text = *(*entry).lines.add(i as usize);
                    memline::reovim_ml_replace_current(line, text, true);
                    allocation::reovim_xfree(text.cast());
                }
                allocation::reovim_xfree((*entry).lines.cast());
                let post_delete_count = ((*state(current())).count - old_size).max(1);
                if (*cursor()).line > post_delete_count {
                    (*cursor()).line = post_delete_count;
                }
                retired::check_cursor_lnum(*super::window::current_win());
                array
            } else {
                let array = if old_size > 0 {
                    let array = allocation::reovim_xmalloc(
                        size_of::<*mut u8>() * old_size as usize,
                    )
                    .cast::<*mut u8>();
                    if old_size > 1 {
                        for i in 0..old_size {
                            let line = top + 1 + i;
                            *array.add(i as usize) = reovim_undo_copy_line(current(), line);
                        }
                        if old_size >= (*state(current())).count {
                            empty = true;
                        }
                        memline::reovim_ml_delete_range(
                            current(),
                            top + 1,
                            old_size,
                            0,
                        );
                    } else {
                        let line = top + 1;
                        *array = reovim_undo_copy_line(current(), line);
                        if (*state(current())).count == 1 {
                            empty = true;
                        }
                        memline::reovim_ml_delete_current(line, 0);
                    }
                    array
                } else {
                    ptr::null_mut()
                };
                retired::check_cursor_lnum(*super::window::current_win());
                if new_size != 0 {
                    for i in 0..new_size {
                        let text = *(*entry).lines.add(i as usize);
                        let line = top + i;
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
            if old_size != new_size {
                crate::upcalls::reovim_upcall_l5e_m_adjust(
                    top + 1,
                    top + old_size,
                    i32::MAX,
                    new_size - old_size,
                    0,
                );
                for offset in [retired::B_OP_START, retired::B_OP_END] {
                    let p = operator(current(), offset);
                    if (*p).line > top + old_size {
                        (*p).line += new_size - old_size;
                    }
                }
            }
            if old_size > 0 || new_size > 0 {
                change::views::reovim_change_lines(
                    current(),
                    top + 1,
                    0,
                    bottom,
                    new_size - old_size,
                    event,
                );
                if crate::upcalls::reovim_upcall_l3_spell_check_window(*super::window::current_win())
                    && bottom <= (*state(current())).count
                {
                    retired::redrawWinline(*super::window::current_win(), bottom);
                }
            }
            (*operator(current(), retired::B_OP_START)).line =
                (*operator(current(), retired::B_OP_START))
                    .line
                    .min(top + 1);
            let end = operator(current(), retired::B_OP_END);
            if new_size == 0 && top + 1 > (*end).line {
                (*end).line = top + 1;
            } else if top + new_size > (*end).line {
                (*end).line = top + new_size;
            }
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
        for offset in [retired::B_OP_START, retired::B_OP_END] {
            let p = operator(current(), offset);
            (*p).line = (*p).line.min((*state(current())).count);
        }
        let extmarks = ptr::addr_of!((*header).extmarks).cast::<Vector<Extmark>>();
        if undo {
            let mut i = ((*extmarks).size as i32).wrapping_sub(1);
            while i >= 0 {
                retired::reovim_undo_native_extmark((*extmarks).items.add(i as usize).cast(), undo);
                i -= 1;
            }
        } else {
            let mut i = 0;
            while i < (*extmarks).size as i32 {
                retired::reovim_undo_native_extmark((*extmarks).items.add(i as usize).cast(), undo);
                i += 1;
            }
        }
        if (*header).flags & 4 != 0 {
            updates::reovim_update_unload(current(), true);
        }
        *cursor() = new_cursor;
        retired::check_cursor_lnum(*super::window::current_win());
        (*header).entry = new_list;
        (*header).flags = new_flags;
        if old_flags & 2 != 0 && buffer::reovim_buffer_empty(current()) {
            (*state(current())).flags |= 1;
        }
        if old_flags & 1 != 0 {
            retired::changed(current());
        } else {
            change::reovim_change_unchanged(current(), false, true);
        }
        if event {
            updates::reovim_update_tick(current());
        }
        for (i, saved) in saved_marks.into_iter().enumerate() {
            if (*header).marks[i].position.line != 0 {
                let dest = field::<Mark>(current(), save::B_NAMEDM).add(i);
                allocation::reovim_xfree((*dest).additional.cast());
                *dest = (*header).marks[i];
            }
            if saved.position.line != 0 {
                (*header).marks[i] = saved;
            } else {
                (*header).marks[i].position.line = 0;
            }
        }
        if (*header).visual.start.line != 0 {
            *field::<Visual>(current(), save::B_VISUAL) = (*header).visual;
            (*header).visual = visual;
        }
        if (*header).cursor.line + 1 == (*cursor()).line && (*cursor()).line > 1 {
            (*cursor()).line -= 1;
        }
        if (*cursor()).line <= (*state(current())).count {
            if (*header).cursor.line == (*cursor()).line {
                (*cursor()).col = (*header).cursor.col;
                if crate::upcalls::reovim_upcall_l2_undo_virtual_active(
                    *super::window::current_win(),
                ) && (*header).cursor_column >= 0
                {
                    crate::upcalls::reovim_upcall_l5c_coladvance(
                        *super::window::current_win(),
                        (*header).cursor_column,
                    );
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
        crate::upcalls::reovim_upcall_l5c_check_cursor(*super::window::current_win());
        *field::<i32>(current(), save::B_U_SEQ_CUR) = (*header).sequence;
        if undo {
            *field::<i32>(current(), save::B_U_SEQ_CUR) = if (*header).next.pointer.is_null() {
                0
            } else {
                (*(*header).next.pointer).sequence
            };
        }
        if (*header).save_number != 0 {
            *field::<i32>(current(), B_U_SAVE_NR_CUR) = (*header).save_number - i32::from(undo);
        }
        *field::<i64>(current(), save::B_U_TIME_CUR) = (*header).time;
        retired::unblock_autocmds();
        super::retired::reovim_undo_native_check(false);
    }
}
