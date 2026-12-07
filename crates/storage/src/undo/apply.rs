//! Undo entry reversal splices saved lines through Rust text storage.
use super::{codec::Extmark, retired, *};
use reovim_base::typed_refs::{BufferTag, FieldOffset};

#[inline]
fn compute_header_flags(changed: bool, buf_empty_flag: bool, old_flags: i32) -> i32 {
    i32::from(changed) | if buf_empty_flag { 2 } else { 0 } | (old_flags & 4)
}

#[inline]
fn validate_entry_bounds(top: i32, bottom: i32, line_count: i32) -> bool {
    top <= line_count && top < bottom && bottom <= line_count + 1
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

unsafe fn operator(b: BufferRef, offset: FieldOffset<BufferTag, c_void>) -> *mut Position {
    // SAFETY: Caller guarantees `b` is a live `BufferRef` and `offset` points to a `Position` field.
    unsafe { b.field(offset).cast() }
}

/// # Safety
/// Current header/entries own their line arrays; Native autocommands are blocked during reversal.
pub unsafe fn undo_apply(undo: bool, event: bool) {
    // SAFETY: Caller guarantees the current buffer, window, and `U_CURHEAD` undo tree are live
    // and well formed on the main editor thread.
    unsafe {
        let mut new_line = i32::MAX;
        let mut new_cursor = *cursor();
        let mut new_list: *mut Entry = ptr::null_mut();
        let header = current_buf().read(buf::U_CURHEAD).cast::<Header>();
        retired::block_autocmds();
        let old_flags = (*header).flags;
        let new_flags = compute_header_flags(
            current_buf().read(buf::CHANGED) != 0,
            (*state(current())).flags & 1 != 0,
            old_flags,
        );
        crate::upcalls::reovim_upcall_l5e_m_setpcmark();
        let marks = current_buf().field(buf::NAMED_MARKS).cast::<Mark>();
        reovim_undo_clear_mark_data(marks);
        let mut saved_marks = core::mem::MaybeUninit::<[Mark; 26]>::uninit();
        ptr::copy(marks, saved_marks.as_mut_ptr().cast(), 26);
        let saved_marks = saved_marks.assume_init();
        let visual = *current_buf().field(buf::VISUAL).cast::<Visual>();
        (*operator(current_buf(), buf::OPERATION_START)).line = (*state(current())).count;
        (*operator(current_buf(), buf::OPERATION_START)).col = 0;
        (*operator(current_buf(), buf::OPERATION_END)).line = 0;
        (*operator(current_buf(), buf::OPERATION_END)).col = 0;
        let mut entry = (*header).entry;
        while !entry.is_null() {
            let top = (*entry).top;
            let line_count = (*state(current())).count;
            let bottom = if (*entry).bottom == 0 {
                line_count + 1
            } else {
                (*entry).bottom
            };
            if !validate_entry_bounds(top, bottom, line_count) {
                retired::unblock_autocmds();
                const MSG: &[u8] = b"E438: u_undo: line numbers wrong";
                crate::upcalls::reovim_upcall_l0_siemsg_bytes(MSG.as_ptr(), MSG.len());
                retired::changed(current());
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
                    let old = memline::reovim_ml_get_impl(current(), top + 1 + i, false);
                    if CStr::from_ptr(entry_lines[i as usize].cast()) != CStr::from_ptr(old.cast())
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
                let array = allocation::reovim_xmalloc(size_of::<*mut u8>() * old_size as usize)
                    .cast::<*mut u8>();
                let array_slice = core::slice::from_raw_parts_mut(array, old_size as usize);
                for (i, (slot, &text)) in array_slice.iter_mut().zip(entry_lines.iter()).enumerate()
                {
                    let line = top + 1 + i as i32;
                    *slot = reovim_undo_copy_line(current(), line);
                    memline::reovim_ml_replace_current(line, text, true);
                    allocation::reovim_xfree(text.cast());
                }
                allocation::reovim_xfree((*entry).lines.cast());
                let post_delete_count = ((*state(current())).count - old_size).max(1);
                if (*cursor()).line > post_delete_count {
                    (*cursor()).line = post_delete_count;
                }
                retired::check_cursor_lnum(
                    *crate::upcalls::reovim_upcall_l2_undo_global_ptr(19)
                        .cast::<*mut core::ffi::c_void>(),
                );
                array
            } else {
                let array = if old_size > 0 {
                    let array =
                        allocation::reovim_xmalloc(size_of::<*mut u8>() * old_size as usize)
                            .cast::<*mut u8>();
                    let array_slice = core::slice::from_raw_parts_mut(array, old_size as usize);
                    if old_size > 1 {
                        for (i, slot) in array_slice.iter_mut().enumerate() {
                            *slot = reovim_undo_copy_line(current(), top + 1 + i as i32);
                        }
                        if old_size >= (*state(current())).count {
                            empty = true;
                        }
                        memline::reovim_ml_delete_range(current(), top + 1, old_size, 0);
                    } else {
                        let line = top + 1;
                        array_slice[0] = reovim_undo_copy_line(current(), line);
                        if (*state(current())).count == 1 {
                            empty = true;
                        }
                        memline::reovim_ml_delete_current(line, 0);
                    }
                    array
                } else {
                    ptr::null_mut()
                };
                retired::check_cursor_lnum(
                    *crate::upcalls::reovim_upcall_l2_undo_global_ptr(19)
                        .cast::<*mut core::ffi::c_void>(),
                );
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
            if old_size != new_size {
                crate::upcalls::reovim_upcall_l5e_m_adjust(
                    top + 1,
                    top + old_size,
                    i32::MAX,
                    new_size - old_size,
                    0,
                );
                for offset in [buf::OPERATION_START, buf::OPERATION_END] {
                    let p = operator(current_buf(), offset);
                    if (*p).line > top + old_size {
                        (*p).line += new_size - old_size;
                    }
                }
            }
            if old_size > 0 || new_size > 0 {
                retired::change_lines(current(), top + 1, 0, bottom, new_size - old_size, event);
                if crate::upcalls::reovim_upcall_l3_spell_check_window(
                    *crate::upcalls::reovim_upcall_l2_undo_global_ptr(19)
                        .cast::<*mut core::ffi::c_void>(),
                ) && bottom <= (*state(current())).count
                {
                    retired::redrawWinline(
                        *crate::upcalls::reovim_upcall_l2_undo_global_ptr(19)
                            .cast::<*mut core::ffi::c_void>(),
                        bottom,
                    );
                }
            }
            (*operator(current_buf(), buf::OPERATION_START)).line =
                (*operator(current_buf(), buf::OPERATION_START))
                    .line
                    .min(top + 1);
            let end = operator(current_buf(), buf::OPERATION_END);
            (*end).line = update_op_end_line((*end).line, top, new_size);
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
        for offset in [buf::OPERATION_START, buf::OPERATION_END] {
            let p = operator(current_buf(), offset);
            (*p).line = (*p).line.min((*state(current())).count);
        }
        let extmarks = &*ptr::addr_of!((*header).extmarks).cast::<Vector<Extmark>>();
        let extmark_slice = if extmarks.size == 0 {
            &[][..]
        } else {
            core::slice::from_raw_parts(extmarks.items, extmarks.size)
        };
        if undo {
            for extmark in extmark_slice.iter().rev() {
                retired::extmark_apply_undo(*extmark, undo);
            }
        } else {
            for extmark in extmark_slice {
                retired::extmark_apply_undo(*extmark, undo);
            }
        }
        if (*header).flags & 4 != 0 {
            retired::update_unload(current(), true);
        }
        *cursor() = new_cursor;
        retired::check_cursor_lnum(
            *crate::upcalls::reovim_upcall_l2_undo_global_ptr(19).cast::<*mut core::ffi::c_void>(),
        );
        (*header).entry = new_list;
        (*header).flags = new_flags;
        if old_flags & 2 != 0 && retired::buffer_empty(current()) {
            (*state(current())).flags |= 1;
        }
        if old_flags & 1 != 0 {
            retired::changed(current());
        } else {
            retired::change_unchanged(current(), false, true);
        }
        if event {
            retired::update_tick(current());
        }
        let named_marks = &mut *current_buf().field(buf::NAMED_MARKS).cast::<[Mark; 26]>();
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
            *current_buf().field(buf::VISUAL).cast::<Visual>() = (*header).visual;
            (*header).visual = visual;
        }
        if (*header).cursor.line + 1 == (*cursor()).line && (*cursor()).line > 1 {
            (*cursor()).line -= 1;
        }
        if (*cursor()).line <= (*state(current())).count {
            if (*header).cursor.line == (*cursor()).line {
                (*cursor()).col = (*header).cursor.col;
                if crate::upcalls::reovim_upcall_l5i_st_virtual_active(
                    *crate::upcalls::reovim_upcall_l2_undo_global_ptr(19)
                        .cast::<*mut core::ffi::c_void>(),
                ) && (*header).cursor_column >= 0
                {
                    crate::upcalls::reovim_upcall_l5c_coladvance(
                        *crate::upcalls::reovim_upcall_l2_undo_global_ptr(19)
                            .cast::<*mut core::ffi::c_void>(),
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
        crate::upcalls::reovim_upcall_l5c_check_cursor(
            *crate::upcalls::reovim_upcall_l2_undo_global_ptr(19).cast::<*mut core::ffi::c_void>(),
        );
        current_buf().write(buf::U_SEQ_CUR, (*header).sequence);
        if undo {
            current_buf().write(
                buf::U_SEQ_CUR,
                if (*header).next.pointer.is_null() {
                    0
                } else {
                    (*(*header).next.pointer).sequence
                },
            );
        }
        if (*header).save_number != 0 {
            current_buf().write(buf::U_SAVE_NR_CUR, (*header).save_number - i32::from(undo));
        }
        current_buf().write(buf::U_TIME_CUR, (*header).time);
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
        assert_eq!(update_op_end_line(0, 3, 0), 4);
        assert_eq!(update_op_end_line(10, 3, 2), 10);
        assert_eq!(update_op_end_line(4, 3, 5), 8);
    }
}
