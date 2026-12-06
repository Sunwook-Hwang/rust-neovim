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
        let u = &retired::reovim_storage_undo_host;
        let _s = &*u.save();
        let c = &*u.change();
        let _v = &*c.views();
        let mut new_line = i32::MAX;
        let mut new_cursor = *cursor(u);
        let mut new_list: *mut Entry = ptr::null_mut();
        let header = *field::<*mut Header>(current(u), B_U_CURHEAD);
        retired::block_autocmds();
        super::retired::reovim_undo_native_check(false);
        let old_flags = (*header).flags;
        let new_flags =
            i32::from(*field::<i32>(current(u), super::window::BUFFER_CHANGED_FLAG) != 0)
                | if (*state(current(u), u)).flags & 1 != 0 {
                    2
                } else {
                    0
                }
                | (old_flags & 4);
        crate::upcalls::reovim_upcall_l2_undo_setpcmark();
        let marks = field::<Mark>(current(u), save::B_NAMEDM);
        reovim_undo_clear_mark_data(marks, u);
        let mut saved_marks = core::mem::MaybeUninit::<[Mark; 26]>::uninit();
        ptr::copy(marks, saved_marks.as_mut_ptr().cast(), 26);
        let saved_marks = saved_marks.assume_init();
        let visual = *field::<Visual>(current(u), save::B_VISUAL);
        (*operator(current(u), retired::B_OP_START)).line = (*state(current(u), u)).count;
        (*operator(current(u), retired::B_OP_START)).col = 0;
        (*operator(current(u), retired::B_OP_END)).line = 0;
        (*operator(current(u), retired::B_OP_END)).col = 0;
        let mut entry = (*header).entry;
        while !entry.is_null() {
            let top = (*entry).top;
            let bottom = if (*entry).bottom == 0 {
                (*state(current(u), u)).count + 1
            } else {
                (*entry).bottom
            };
            if top > (*state(current(u), u)).count
                || top >= bottom
                || bottom > (*state(current(u), u)).count + 1
            {
                retired::unblock_autocmds();
                retired::reovim_undo_native_apply_error();
                retired::changed(current(u));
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
                        memline::reovim_ml_get_impl(current(u), top + 1 + i, false, u.memline());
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
                && !crate::large_file::is_active(current(u))
            {
                let array = allocation::reovim_xmalloc(
                    size_of::<*mut u8>() * old_size as usize,
                    u.allocation(),
                )
                .cast::<*mut u8>();
                for i in 0..old_size {
                    let line = top + 1 + i;
                    *array.add(i as usize) = reovim_undo_copy_line(current(u), line, u);
                    let text = *(*entry).lines.add(i as usize);
                    memline::reovim_ml_replace_current(line, text, true, u.memline());
                    allocation::reovim_xfree(text.cast(), u.allocation());
                }
                allocation::reovim_xfree((*entry).lines.cast(), u.allocation());
                let post_delete_count = ((*state(current(u), u)).count - old_size).max(1);
                if (*cursor(u)).line > post_delete_count {
                    (*cursor(u)).line = post_delete_count;
                }
                retired::check_cursor_lnum(*(*u.window()).current_win());
                array
            } else {
                let array = if old_size > 0 {
                    let array = allocation::reovim_xmalloc(
                        size_of::<*mut u8>() * old_size as usize,
                        u.allocation(),
                    )
                    .cast::<*mut u8>();
                    if old_size > 1 {
                        for i in 0..old_size {
                            let line = top + 1 + i;
                            *array.add(i as usize) = reovim_undo_copy_line(current(u), line, u);
                        }
                        if old_size >= (*state(current(u), u)).count {
                            empty = true;
                        }
                        memline::reovim_ml_delete_range(
                            current(u),
                            top + 1,
                            old_size,
                            0,
                            u.memline(),
                        );
                    } else {
                        let line = top + 1;
                        *array = reovim_undo_copy_line(current(u), line, u);
                        if (*state(current(u), u)).count == 1 {
                            empty = true;
                        }
                        memline::reovim_ml_delete_current(line, 0, u.memline());
                    }
                    array
                } else {
                    ptr::null_mut()
                };
                retired::check_cursor_lnum(*(*u.window()).current_win());
                if new_size != 0 {
                    for i in 0..new_size {
                        let text = *(*entry).lines.add(i as usize);
                        let line = top + i;
                        if empty && line == 0 {
                            memline::reovim_ml_replace_current(1, text, true, u.memline());
                        } else {
                            memline::reovim_ml_append_current(line, text, 0, 0, u.memline());
                        }
                        allocation::reovim_xfree(text.cast(), u.allocation());
                    }
                    allocation::reovim_xfree((*entry).lines.cast(), u.allocation());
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
                    let p = operator(current(u), offset);
                    if (*p).line > top + old_size {
                        (*p).line += new_size - old_size;
                    }
                }
            }
            if old_size > 0 || new_size > 0 {
                change::views::reovim_change_lines(
                    current(u),
                    top + 1,
                    0,
                    bottom,
                    new_size - old_size,
                    event,
                    c.views(),
                );
                if crate::upcalls::reovim_upcall_l3_spell_check_window(*(*u.window()).current_win())
                    && bottom <= (*state(current(u), u)).count
                {
                    retired::redrawWinline(*(*u.window()).current_win(), bottom);
                }
            }
            (*operator(current(u), retired::B_OP_START)).line =
                (*operator(current(u), retired::B_OP_START))
                    .line
                    .min(top + 1);
            let end = operator(current(u), retired::B_OP_END);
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
            let p = operator(current(u), offset);
            (*p).line = (*p).line.min((*state(current(u), u)).count);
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
            updates::reovim_update_unload(current(u), true, core::ptr::null());
        }
        *cursor(u) = new_cursor;
        retired::check_cursor_lnum(*(*u.window()).current_win());
        (*header).entry = new_list;
        (*header).flags = new_flags;
        if old_flags & 2 != 0 && buffer::reovim_buffer_empty(current(u), u.buffer()) {
            (*state(current(u), u)).flags |= 1;
        }
        if old_flags & 1 != 0 {
            retired::changed(current(u));
        } else {
            change::reovim_change_unchanged(current(u), false, true, u.change());
        }
        if event {
            updates::reovim_update_tick(current(u), core::ptr::null());
        }
        for (i, saved) in saved_marks.into_iter().enumerate() {
            if (*header).marks[i].position.line != 0 {
                let dest = field::<Mark>(current(u), save::B_NAMEDM).add(i);
                allocation::reovim_xfree((*dest).additional.cast(), u.allocation());
                *dest = (*header).marks[i];
            }
            if saved.position.line != 0 {
                (*header).marks[i] = saved;
            } else {
                (*header).marks[i].position.line = 0;
            }
        }
        if (*header).visual.start.line != 0 {
            *field::<Visual>(current(u), save::B_VISUAL) = (*header).visual;
            (*header).visual = visual;
        }
        if (*header).cursor.line + 1 == (*cursor(u)).line && (*cursor(u)).line > 1 {
            (*cursor(u)).line -= 1;
        }
        if (*cursor(u)).line <= (*state(current(u), u)).count {
            if (*header).cursor.line == (*cursor(u)).line {
                (*cursor(u)).col = (*header).cursor.col;
                if crate::upcalls::reovim_upcall_l2_undo_virtual_active(
                    *(*u.window()).current_win(),
                ) && (*header).cursor_column >= 0
                {
                    crate::upcalls::reovim_upcall_l5c_coladvance(
                        *(*u.window()).current_win(),
                        (*header).cursor_column,
                    );
                } else {
                    (*cursor(u)).extra = 0;
                }
            } else {
                retired::beginline(6);
            }
        } else {
            (*cursor(u)).col = 0;
            (*cursor(u)).extra = 0;
        }
        crate::upcalls::reovim_upcall_l5c_check_cursor(*(*u.window()).current_win());
        *field::<i32>(current(u), save::B_U_SEQ_CUR) = (*header).sequence;
        if undo {
            *field::<i32>(current(u), save::B_U_SEQ_CUR) = if (*header).next.pointer.is_null() {
                0
            } else {
                (*(*header).next.pointer).sequence
            };
        }
        if (*header).save_number != 0 {
            *field::<i32>(current(u), B_U_SAVE_NR_CUR) = (*header).save_number - i32::from(undo);
        }
        *field::<i64>(current(u), save::B_U_TIME_CUR) = (*header).time;
        retired::unblock_autocmds();
        super::retired::reovim_undo_native_check(false);
    }
}
