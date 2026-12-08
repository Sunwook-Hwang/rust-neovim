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
use core::{
    ffi::{CStr, c_void},
    ptr,
};

const fn empty_buffer_ref() -> BufferRef {
    BufferRef {
        buffer: ptr::null_mut(),
        number: 0,
        free_count: 0,
    }
}

const fn empty_autocmd_save() -> AutoCommandSave {
    AutoCommandSave {
        window_index: 0,
        window_handle: 0,
        new_window: 0,
        previous_window: 0,
        buffer: crate::value::abi_types::BufferReference {
            buffer: ptr::null_mut(),
            number: 0,
            free_count: 0,
        },
        tab_dir: ptr::null_mut(),
        global_dir: ptr::null_mut(),
        visual: false,
        prompt: 0,
    }
}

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
    }
}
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
        let mut context = empty_autocmd_save();
        context::reovim_autocmd_prepare(&mut context, buf);
        let mut ea = empty_exarg();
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
        let mut saved_ref = empty_buffer_ref();
        let mut backup = ptr::null_mut();
        if !empty(*current) && saved != 0 {
            backup = window::reovim_buflist_new(ptr::null_mut(), ptr::null_mut(), 1, 4); // BLN_DUMMY
            buffer::reovim_buffer_reference((&raw mut saved_ref).cast(), backup);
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
        let mut backup_valid =
            || !backup.is_null() && window::reovim_bufref_valid(&raw mut saved_ref);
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
                    let fname = live_buf.read(bf::FNAME);
                    retired::reload_error(
                        retired::ReloadError::ReloadFailed,
                        (!fname.is_null()).then(|| CStr::from_ptr(fname.cast())),
                    );
                }
                if backup_valid() && buf == *current {
                    while !empty(*current) {
                        if memline::reovim_ml_delete_current(live_buf.read(bf::LINES), 0) == 0 {
                            break;
                        }
                    }
                    if let Some(backup_live) = LiveBuffer::from_raw(backup) {
                        super::read_support::move_lines(backup_live, live_buf);
                    }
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
        context::reovim_autocmd_restore(&mut context);
    }
}
