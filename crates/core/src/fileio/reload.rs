//! Reload a buffer with undo, recover its old content on failure and restore window views.
use super::retired;
use crate::{
    allocation::reovim_xfree,
    autocmd::context,
    options::reovim_shortmess,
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
        window::{self, BufferRef},
    },
};
use core::{ffi::c_void, mem::MaybeUninit, ptr};
pub(crate) unsafe extern "C-unwind" fn reload(buf: *mut c_void, mode: i32, options: bool) {
    use reovim_base::typed_refs::{
        LiveBuffer, LiveBufferMut, LiveTabpage, LiveWindow, LiveWindowMut, buf as bf, tab as tb,
        win as wf,
    };
    // SAFETY: Caller passes a live `buf_T*` on the editor main thread.
    unsafe {
        let Some(live_buf) = LiveBuffer::from_raw(buf) else {
            return;
        };
        let current = crate::value::window::host::current_buf();
        let win = crate::value::window::host::current_win();
        let old_ro = live_buf.read(bf::READONLY);
        let mut context = MaybeUninit::<AutoCommandSave>::uninit();
        context::reovim_autocmd_prepare(context.as_mut_ptr(), buf);
        let mut ea: Exarg = core::mem::zeroed();
        if !options {
            super::encoding::reovim_fileio_prep_exarg(
                &mut ea,
                live_buf.read(bf::ENCODING).cast_const(),
                *live_buf.read(bf::FORMAT),
                live_buf.read(bf::BAD_CHAR),
                live_buf.read(bf::BINARY) != 0,
            );
        }
        let (old_cursor, old_top) = LiveWindow::from_raw(*win).map_or(
            (
                reovim_base::Position {
                    line: 1,
                    col: 0,
                    extra: 0,
                },
                1,
            ),
            |w| (w.read(wf::CURSOR), w.read(wf::TOPLINE)),
        );
        let mut saved = 1;
        let mut flags = 1; // READ_NEW
        let lines = |buffer| LiveBuffer::from_raw(buffer).map_or(0, |b| b.read(bf::LINES));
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
                if let Some(mut cur_w) = LiveWindowMut::from_raw(*win) {
                    cur_w.write(wf::BUFFER, backup);
                }
                saved = lifecycle::reovim_storage_open(*current);
                *current = buf;
                if let Some(mut cur_w) = LiveWindowMut::from_raw(*win) {
                    cur_w.write(wf::BUFFER, buf);
                }
            }
            if backup.is_null()
                || saved == 0
                || buf != *current
                || super::read_support::move_lines(buf, backup) == 0
            {
                retired::reload_error(
                    retired::ReloadError::PrepareFailed,
                    live_buf.read(bf::FNAME).cast_const(),
                );
                saved = 0;
            }
        }
        let mut backup_valid =
            || !backup.is_null() && window::reovim_bufref_valid(saved_ref.as_mut_ptr());
        if saved != 0 {
            if let Some(mut cur_b) = LiveBufferMut::from_raw(*current) {
                let bf_flags = cur_b.read(bf::FLAGS);
                cur_b.write(bf::FLAGS, bf_flags | 2); // BF_CHECK_RO
                cur_b.write(bf::KEEP_FILETYPE, true);
            }
            if super::read::reovim_fileio_read(
                live_buf.read(bf::FULL_NAME),
                live_buf.read(bf::FNAME),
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
                        retired::ReloadError::ReloadFailed,
                        live_buf.read(bf::FNAME).cast_const(),
                    );
                }
                if backup_valid() && buf == *current {
                    while !empty(*current) {
                        if memline::reovim_ml_delete_current(live_buf.read(bf::LINES), 0) == 0 {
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
                if let Some(mut cur_b) = LiveBufferMut::from_raw(*current) {
                    cur_b.write(bf::MODIFIED_WAS_SET, true);
                }
            }
        }
        reovim_xfree(ea.cmd.cast());
        if backup_valid() {
            window::reovim_wipe_buffer(backup, false);
        }
        crate::upcalls_l4_display::reovim_upcall_l4d_diff_invalidate(*current);
        if let Some(mut cur_w) = LiveWindowMut::from_raw(*win) {
            cur_w.write(wf::TOPLINE, old_top.min(lines(*current)));
            cur_w.write(wf::CURSOR, old_cursor);
        }
        crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor(*win);
        crate::upcalls_l5_cursor::reovim_upcall_l5c_update_topline(*win);
        if let Some(mut cur_b) = LiveBufferMut::from_raw(*current) {
            cur_b.write(bf::KEEP_FILETYPE, false);
        }
        let cur_win_buf =
            LiveWindow::from_raw(*win).map_or(ptr::null_mut(), |w| w.read(wf::BUFFER));
        let mut tab = *crate::value::window::host::first_tab();
        while let Some(live_tab) = LiveTabpage::from_raw(tab) {
            let mut window = if tab == *crate::value::window::host::current_tab() {
                *crate::value::window::host::first_win()
            } else {
                live_tab.read(tb::FIRST)
            };
            while let Some(live_w) = LiveWindow::from_raw(window) {
                if live_w.read(wf::BUFFER) == cur_win_buf
                    && !crate::upcalls_features::reovim_upcall_feat_fold_method_manual(window)
                {
                    crate::upcalls_features::reovim_upcall_feat_fold_update_all(window);
                }
                window = live_w.read(wf::NEXT);
            }
            tab = live_tab.read(tb::NEXT);
        }
        if let Some(mut cur_b) = LiveBufferMut::from_raw(*current)
            && mode == cur_b.read(bf::ORIG_MODE)
        {
            let ro = cur_b.read(bf::READONLY);
            cur_b.write(bf::READONLY, ro | old_ro);
        }
        window::reovim_do_modelines(0);
        context::reovim_autocmd_restore(context.as_mut_ptr());
    }
}
