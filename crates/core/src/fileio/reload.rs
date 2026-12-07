//! Reload a buffer with undo, recover its old content on failure and restore window views.
use super::retired;
use crate::{
    allocation::reovim_xfree,
    autocmd::context,
    options::{field, reovim_shortmess},
    storage::{
        buffer,
        change::{self},
        memline::{self, lifecycle},
        undo::{self, save},
        updates,
    },
    value::abi_types::Exarg,
    value::{
        abi_types::AutoCommandSave,
        mbyte::Position,
        window::{self, BufferRef},
    },
};
use core::{ffi::c_void, mem::MaybeUninit, ptr};
pub(crate) unsafe extern "C-unwind" fn reload(buf: *mut c_void, mode: i32, options: bool) {
    unsafe {
        let current = crate::value::window::host::current_buf();
        let win = crate::value::window::host::current_win();
        let old_ro = *field::<i32>(buf, crate::value::window::BUFFER_READONLY);
        let mut context = MaybeUninit::<AutoCommandSave>::uninit();
        context::reovim_autocmd_prepare(context.as_mut_ptr(), buf);
        let mut ea: Exarg = core::mem::zeroed();
        if !options {
            super::encoding::reovim_fileio_prep_exarg(
                &mut ea,
                *field::<*mut u8>(buf, crate::options::BUFFER_ENCODING),
                **field::<*mut u8>(buf, crate::options::BUFFER_FORMAT),
                *field::<i32>(buf, retired::bad_char_offset()),
                *field::<i32>(buf, crate::options::BUFFER_BINARY) != 0,
            );
        }
        let old_cursor = *field::<Position>(*win, crate::value::window::host::win_cursor());
        let old_top = *field::<i32>(*win, crate::value::window::WIN_TOPLINE);
        let mut saved = 1;
        let mut flags = 1; // READ_NEW
        let lines = |buffer| *field::<i32>(buffer, crate::value::window::BUF_LINES);
        let undo_limit = retired::undo_limit();
        if undo_limit < 0 || i64::from(lines(*current)) <= undo_limit {
            undo::reovim_undo_sync(false);
            saved = save::reovim_undo_save_common(*current, 0, lines(*current) + 1, 0, true);
            flags |= 0x20; // READ_KEEP_UNDO
        }
        let empty = |b| buffer::reovim_buffer_empty(b);
        let mut saved_ref = MaybeUninit::<BufferRef>::uninit();
        let mut backup = ptr::null_mut();
        if !empty(*current) && saved != 0 {
            backup = window::reovim_buflist_new(ptr::null_mut(), ptr::null_mut(), 1, 4); // BLN_DUMMY
            buffer::reovim_buffer_reference(saved_ref.as_mut_ptr().cast(), backup);
            if !backup.is_null() && buf == *current {
                *current = backup;
                *field::<*mut c_void>(*win, crate::value::window::WIN_BUFFER) = backup;
                saved = lifecycle::reovim_storage_open(*current);
                *current = buf;
                *field::<*mut c_void>(*win, crate::value::window::WIN_BUFFER) = buf;
            }
            if backup.is_null()
                || saved == 0
                || buf != *current
                || super::read_support::move_lines(buf, backup) == 0
            {
                retired::reload_error(0, *field::<*mut u8>(buf, crate::value::window::BUF_FNAME));
                saved = 0;
            }
        }
        let mut backup_valid =
            || !backup.is_null() && window::reovim_bufref_valid(saved_ref.as_mut_ptr());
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
                reovim_shortmess(b'F'.into()),
            ) != 1
            {
                if !crate::upcalls_features::reovim_upcall_feat_ex_aborting() {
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
                        ) == 0
                        {
                            break;
                        }
                    }
                    super::read_support::move_lines(backup, buf);
                }
            } else if buf == *current {
                change::reovim_change_unchanged(buf, true, true);
                if flags & 0x20 == 0 {
                    undo::reovim_undo_clear_and_free(buf);
                } else {
                    undo::reovim_undo_unchanged(*current);
                }
                updates::reovim_update_unload(*current, true);
                *field::<bool>(*current, crate::value::window::BUFFER_MODIFIED_SET) = true;
            }
        }
        reovim_xfree(ea.cmd.cast());
        if backup_valid() {
            window::reovim_wipe_buffer(backup, false);
        }
        crate::upcalls_l4_display::reovim_upcall_l4d_diff_invalidate(*current);
        *field::<i32>(*win, crate::value::window::WIN_TOPLINE) = old_top.min(lines(*current));
        *field::<Position>(*win, crate::value::window::host::win_cursor()) = old_cursor;
        crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor(*win);
        crate::upcalls_l5_cursor::reovim_upcall_l5c_update_topline(*win);
        *field::<bool>(*current, retired::keep_filetype_offset()) = false;
        let mut tab = *crate::value::window::host::first_tab();
        while !tab.is_null() {
            let mut window = if tab == *crate::value::window::host::current_tab() {
                *crate::value::window::host::first_win()
            } else {
                *field::<*mut c_void>(tab, crate::value::window::TAB_FIRST)
            };
            while !window.is_null() {
                if *field::<*mut c_void>(window, crate::value::window::WIN_BUFFER)
                    == *field::<*mut c_void>(*win, crate::value::window::WIN_BUFFER)
                    && !crate::upcalls_features::reovim_upcall_feat_fold_method_manual(window)
                {
                    crate::upcalls_features::reovim_upcall_feat_fold_update_all(window);
                }
                window = *field::<*mut c_void>(window, crate::value::window::WIN_NEXT);
            }
            tab = *field::<*mut c_void>(tab, crate::value::window::TAB_NEXT);
        }
        if mode == *field::<i32>(*current, retired::orig_mode_offset()) {
            *field::<i32>(*current, crate::value::window::BUFFER_READONLY) |= old_ro;
        }
        window::reovim_do_modelines(0);
        context::reovim_autocmd_restore(context.as_mut_ptr());
    }
}
