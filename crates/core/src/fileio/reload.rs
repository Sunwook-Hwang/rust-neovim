//! Reload a buffer with undo, recover its old content on failure and restore window views.
use super::retired;
use crate::{
    allocation::reovim_xfree,
    autocmd::{context, retired::reovim_autocmd_context_host},
    cursor::{
        self,
        retired::reovim_cursor_host,
        viewport::{retired::reovim_scroll_host, scroll},
    },
    diff,
    fold::{
        self,
        retired::{reovim_fold_host, reovim_fold_mutation_host},
    },
    options::{field, reovim_shortmess},
    storage::{
        buffer,
        buffer_retired::reovim_storage_buffer_host,
        change::{self, retired::reovim_storage_change_host},
        memline::{self, lifecycle, native::REOVIM_STORAGE_LIFECYCLE_HOST},
        undo::{self, retired::reovim_storage_undo_host, save},
        updates,
    },
    value::abi_types::Exarg,
    value::{
        expression::evaluator::AutoCommandSave,
        mbyte::Position,
        window::{self, BufferRef},
    },
};
use core::{ffi::c_void, mem::MaybeUninit, ptr};
pub(crate) unsafe extern "C-unwind" fn reload(buf: *mut c_void, mode: i32, options: bool) {
    unsafe {
        let read = retired::read_host();
        let w = read.windows();
        let m = &*read.messages();
        let o = &*m.options();
        let current = w.current_buf();
        let win = w.current_win();
        let old_ro = *field::<i32>(buf, crate::value::window::BUFFER_READONLY);
        let mut context = MaybeUninit::<AutoCommandSave>::uninit();
        context::reovim_autocmd_prepare(
            context.as_mut_ptr(),
            buf,
            &raw const reovim_autocmd_context_host,
        );
        let mut ea: Exarg = core::mem::zeroed();
        if !options {
            super::encoding::reovim_fileio_prep_exarg(
                &mut ea,
                *field::<*mut u8>(buf, crate::options::BUFFER_ENCODING),
                **field::<*mut u8>(buf, crate::options::BUFFER_FORMAT),
                *field::<i32>(buf, retired::bad_char_offset()),
                *field::<i32>(buf, crate::options::BUFFER_BINARY) != 0,
                m.allocation(),
            );
        }
        let old_cursor = *field::<Position>(*win, w.win_cursor());
        let old_top = *field::<i32>(*win, crate::value::window::WIN_TOPLINE);
        let mut saved = 1;
        let mut flags = 1; // READ_NEW
        let lines = |buffer| *field::<i32>(buffer, crate::value::window::BUF_LINES);
        let undo_limit = retired::undo_limit();
        if undo_limit < 0 || i64::from(lines(*current)) <= undo_limit {
            undo::reovim_undo_sync(false, &raw const reovim_storage_undo_host);
            saved = save::reovim_undo_save_common(
                *current,
                0,
                lines(*current) + 1,
                0,
                true,
                &raw const crate::storage::undo::retired::reovim_storage_undo_save_host,
            );
            flags |= 0x20; // READ_KEEP_UNDO
        }
        let empty =
            |b| buffer::reovim_buffer_empty(b, (&raw const reovim_storage_buffer_host).cast());
        let mut saved_ref = MaybeUninit::<BufferRef>::uninit();
        let mut backup = ptr::null_mut();
        if !empty(*current) && saved != 0 {
            backup = window::reovim_buflist_new(ptr::null_mut(), ptr::null_mut(), 1, 4, w); // BLN_DUMMY
            buffer::reovim_buffer_reference(
                saved_ref.as_mut_ptr().cast(),
                backup,
                (&raw const reovim_storage_buffer_host).cast(),
            );
            if !backup.is_null() && buf == *current {
                *current = backup;
                *field::<*mut c_void>(*win, crate::value::window::WIN_BUFFER) = backup;
                saved = lifecycle::reovim_storage_open(
                    *current,
                    &raw const REOVIM_STORAGE_LIFECYCLE_HOST.0,
                );
                *current = buf;
                *field::<*mut c_void>(*win, crate::value::window::WIN_BUFFER) = buf;
            }
            if backup.is_null()
                || saved == 0
                || buf != *current
                || read.move_lines(buf, backup) == 0
            {
                retired::reload_error(0, *field::<*mut u8>(buf, crate::value::window::BUF_FNAME));
                saved = 0;
            }
        }
        let mut backup_valid =
            || !backup.is_null() && window::reovim_bufref_valid(saved_ref.as_mut_ptr(), w);
        if saved != 0 {
            *field::<i32>(*current, crate::value::window::BUFFER_FLAGS) |= 2; // BF_CHECK_RO
            *field::<bool>(*current, retired::keep_filetype_offset()) = true;
            if super::read::reovim_fileio_read(
                *field::<*mut u8>(buf, crate::value::window::BUFFER_FULL_NAME),
                *field::<*mut u8>(buf, crate::value::window::BUF_FNAME),
                0,
                0,
                i32::MAX,
                (&raw mut ea).cast(),
                flags,
                reovim_shortmess(b'F'.into(), o),
            ) != 1
            {
                if !crate::ex_eval::reovim_aborting(read.exceptions()) {
                    retired::reload_error(
                        1,
                        *field::<*mut u8>(buf, crate::value::window::BUF_FNAME),
                    );
                }
                if backup_valid() && buf == *current {
                    while !empty(*current) {
                        if memline::reovim_ml_delete_current(
                            *field::<i32>(buf, crate::value::window::BUF_LINES),
                            0,
                            read.lines(),
                        ) == 0
                        {
                            break;
                        }
                    }
                    read.move_lines(backup, buf);
                }
            } else if buf == *current {
                change::reovim_change_unchanged(
                    buf,
                    true,
                    true,
                    &raw const reovim_storage_change_host,
                );
                if flags & 0x20 == 0 {
                    undo::reovim_undo_clear_and_free(buf, &raw const reovim_storage_undo_host);
                } else {
                    undo::reovim_undo_unchanged(*current, &raw const reovim_storage_undo_host);
                }
                updates::reovim_update_unload(
                    *current,
                    true,
                    &raw const updates::reovim_storage_update_host,
                );
                *field::<bool>(*current, crate::value::window::BUFFER_MODIFIED_SET) = true;
            }
        }
        reovim_xfree(ea.cmd.cast(), m.allocation());
        if backup_valid() {
            window::reovim_wipe_buffer(backup, false, w);
        }
        diff::reovim_diff_invalidate(*current, diff::diff_tabs());
        *field::<i32>(*win, crate::value::window::WIN_TOPLINE) = old_top.min(lines(*current));
        *field::<Position>(*win, w.win_cursor()) = old_cursor;
        cursor::reovim_check_cursor(*win, &raw const reovim_cursor_host);
        scroll::reovim_update_topline(*win, &raw const reovim_scroll_host);
        *field::<bool>(*current, retired::keep_filetype_offset()) = false;
        let mut tab = *w.first_tab();
        while !tab.is_null() {
            let mut window = if tab == *w.current_tab() {
                *w.first_win()
            } else {
                *field::<*mut c_void>(tab, crate::value::window::TAB_FIRST)
            };
            while !window.is_null() {
                if *field::<*mut c_void>(window, crate::value::window::WIN_BUFFER)
                    == *field::<*mut c_void>(*win, crate::value::window::WIN_BUFFER)
                    && !fold::reovim_fold_method_manual(window, &raw const reovim_fold_host)
                {
                    fold::reovim_fold_update_all(window, &raw const reovim_fold_mutation_host);
                }
                window = *field::<*mut c_void>(window, crate::value::window::WIN_NEXT);
            }
            tab = *field::<*mut c_void>(tab, crate::value::window::TAB_NEXT);
        }
        if mode == *field::<i32>(*current, retired::orig_mode_offset()) {
            *field::<i32>(*current, crate::value::window::BUFFER_READONLY) |= old_ro;
        }
        window::reovim_do_modelines(0, w);
        context::reovim_autocmd_restore(
            context.as_mut_ptr(),
            &raw const reovim_autocmd_context_host,
        );
    }
}
