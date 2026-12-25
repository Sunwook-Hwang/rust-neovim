//! Reload a buffer with undo, recover its old content on failure and restore window views.
use super::retired;
use crate::{
    allocation::reovim_xfree,
    autocmd::context,
    storage::{
        buffer,
        change::{self},
        memline::{self, lifecycle},
        undo::{self, save},
        updates,
    },
    upcalls_l6_screen::reovim_upcall_l6s_redraw_curbuf_later,
    value::abi_types::Exarg,
    value::{abi_types::AutoCommandSave, window},
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_base::buffer_store::BufferNumber;

const fn empty_exarg() -> Exarg {
    Exarg {
        arg: ptr::null_mut(),
        args: ptr::null_mut(),
        arglens: ptr::null_mut(),
        argc: 0,
        nextcmd: ptr::null_mut(),
        cmd: ptr::null_mut(),
        cmdlinep: ptr::null_mut(),
        cmdline_tofree: ptr::null_mut(),
        cmdidx: 0,
        argt: 0,
        skip: 0,
        forceit: 0,
        addr_count: 0,
        line1: 0,
        line2: 0,
        addr_type: 0,
        flags: 0,
        do_ecmd_cmd: ptr::null_mut(),
        do_ecmd_lnum: 0,
        append: 0,
        usefilter: 0,
        amount: 0,
        regname: 0,
        force_bin: 0,
        read_edit: 0,
        mkdir_p: 0,
        force_ff: 0,
        force_enc: 0,
        bad_char: 0,
        useridx: 0,
        errmsg: ptr::null_mut(),
        ea_getline: ptr::null(),
        cookie: ptr::null_mut(),
        cstack: ptr::null_mut(),
        line_end: ptr::null_mut(),
        line_kept: ptr::null_mut(),
    }
}
pub(crate) unsafe extern "C-unwind" fn reload(buf: *mut c_void, mode: i32, options: bool) {
    use reovim_base::typed_refs::{
        LiveBuffer, LiveBufferMut, LiveWindow, LiveWindowMut, buf as bf, win as wf,
    };
    // SAFETY: Caller passes a live `buf_T*` on the editor main thread.
    unsafe {
        let Some(live_buf) = LiveBuffer::from_raw(buf) else {
            return;
        };
        let current = crate::value::window::host::current_buf();
        let win = crate::value::window::host::current_win();
        // Reading the file runs autocommands, which can wipe the buffer out.
        let target = BufferNumber::of(live_buf);
        let old_ro = live_buf.read(bf::READONLY);
        let mut context = AutoCommandSave::default();
        context::reovim_autocmd_prepare(&mut context, buf);
        let mut ea = empty_exarg();
        if !options {
            super::encoding::prep_exarg(&mut ea, live_buf);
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
        let mut backup_id = BufferNumber::NONE;
        if !empty(*current) && saved != 0 {
            let backup = window::reovim_buflist_new(ptr::null_mut(), ptr::null_mut(), 1, 4); // BLN_DUMMY
            backup_id = BufferNumber::of_opt(LiveBuffer::from_raw(backup));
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
            let backup_live = LiveBuffer::from_raw(backup);
            if backup_live.is_none()
                || saved == 0
                || buf != *current
                || !backup_live.is_some_and(|to| super::read_support::move_lines(live_buf, to))
            {
                let fname = live_buf.read(bf::FNAME);
                retired::reload_error(
                    retired::ReloadError::PrepareFailed,
                    (!fname.is_null()).then(|| CStr::from_ptr(fname.cast())),
                );
                saved = 0;
            }
        }
        if saved != 0 {
            if let Some(mut cur_b) = LiveBufferMut::from_raw(*current) {
                let bf_flags = cur_b.read(bf::FLAGS);
                cur_b.write(bf::FLAGS, bf_flags | 2); // BF_CHECK_RO
                cur_b.write(bf::KEEP_FILETYPE, true);
            }
            let old_name = live_buf.read_cstr(bf::FNAME).map(CStr::to_owned);
            let status = super::read::reovim_fileio_read(
                live_buf.read(bf::FULL_NAME),
                live_buf.read(bf::FNAME),
                0,
                0,
                i32::MAX,
                (&raw mut ea).cast(),
                flags,
                reovim_base::option_values::shortmess(b'F'),
            );
            let is_current = target.names(LiveBuffer::from_raw(*current));
            if status != 1 {
                if !crate::upcalls_features::reovim_upcall_feat_ex_aborting() {
                    let name = match target.get() {
                        Some(live) => live.read_cstr(bf::FNAME),
                        None => old_name.as_deref(),
                    };
                    retired::reload_error(retired::ReloadError::ReloadFailed, name);
                }
                if let Some(backup_live) = backup_id.get()
                    && is_current
                {
                    while !empty(*current) {
                        if memline::reovim_ml_delete_current(live_buf.read(bf::LINES), 0) == 0 {
                            break;
                        }
                    }
                    super::read_support::move_lines(backup_live, live_buf);
                }
            } else if is_current {
                change::reovim_change_unchanged(buf, true, true);
                if flags & 0x20 == 0 {
                    undo::reovim_undo_clear_and_free(buf);
                } else {
                    undo::reovim_undo_unchanged(*current);
                }
                updates::reovim_update_unload(*current, true);
                if let Some(mut cur_b) = LiveBufferMut::from_raw(*current) {
                    cur_b.write(bf::MOD_SET, true);
                }
                // Reading a file asks for this too, a BufReadCmd handler need not touch a line.
                reovim_upcall_l6s_redraw_curbuf_later(retired::UPD_NOT_VALID);
            }
        }
        reovim_xfree(ea.cmd.cast());
        if let Some(backup) = backup_id.get() {
            window::reovim_wipe_buffer(backup.as_ptr(), false);
        }
        crate::upcalls_l4_display::reovim_upcall_l4d_diff_invalidate(*current);
        if let Some(mut cur_w) = LiveWindowMut::from_raw(*win) {
            cur_w.write(wf::TOPLINE, old_top.min(lines(*current)));
            cur_w.write(wf::CURSOR, old_cursor);
        }
        if let Some(cur_w) = LiveWindow::from_raw(*win) {
            crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor(cur_w);
            crate::upcalls_l5_cursor::reovim_upcall_l5c_update_topline(cur_w);
        }
        if let Some(mut cur_b) = LiveBufferMut::from_raw(*current) {
            cur_b.write(bf::KEEP_FILETYPE, false);
        }
        let cur_win_buf =
            LiveWindow::from_raw(*win).map_or(ptr::null_mut(), |w| w.read(wf::BUFFER));
        reovim_base::live_state::for_each_window_mut(|window| {
            if window.read(wf::BUFFER) == cur_win_buf
                && !crate::upcalls_features::reovim_upcall_feat_fold_method_manual(window.as_ptr())
            {
                crate::upcalls_l2::reovim_upcall_l2_fold_update_all(window);
            }
        });
        if let Some(mut cur_b) = LiveBufferMut::from_raw(*current)
            && mode == cur_b.read(bf::ORIG_MODE)
        {
            let ro = cur_b.read(bf::READONLY);
            cur_b.write(bf::READONLY, ro | old_ro);
        }
        window::reovim_do_modelines(0);
        context::reovim_autocmd_restore(&mut context);
    }
}
