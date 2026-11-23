//! Reload a buffer with undo, recover its old content on failure and restore window views.
use super::read_support::ReadHost;
use crate::{
    allocation::reovim_xfree,
    autocmd::context::{self, ContextHost},
    command::ranges::Exarg,
    cursor::{
        self, CursorHost,
        viewport::scroll::{self, ScrollHost},
    },
    diff::{self, DiffTabs},
    fold::{self, MutationHost},
    options::{field, reovim_shortmess},
    storage::{
        buffer,
        change::{self, ChangeHost},
        memline::{
            self,
            lifecycle::{self, LifecycleHost},
        },
        undo::{
            self, UndoHost,
            save::{self, SaveHost},
        },
        updates::{self, UpdateHost},
    },
    value::{
        expression::evaluator::AutoCommandSave,
        mbyte::Position,
        window::{self, BufferRef},
    },
};
use core::{ffi::c_void, mem::MaybeUninit, ptr};

unsafe extern "C" {
    static reovim_autocmd_context_host: ContextHost;
    static reovim_storage_buffer_host: buffer::Host;
    static reovim_storage_change_host: ChangeHost;
    static reovim_storage_undo_host: UndoHost;
    static reovim_storage_undo_save_host: SaveHost;
    static reovim_storage_lifecycle_host: LifecycleHost;
    static reovim_storage_update_host: UpdateHost;
    static reovim_diff_tabs: DiffTabs;
    static reovim_cursor_host: CursorHost;
    static reovim_scroll_host: ScrollHost;
    static reovim_fold_host: fold::Host;
    static reovim_fold_mutation_host: MutationHost;
    fn readfile(
        name: *mut core::ffi::c_char,
        short: *mut core::ffi::c_char,
        from: i32,
        skip: i32,
        count: i32,
        ea: *mut c_void,
        flags: i32,
        silent: bool,
    ) -> i32;
}
#[repr(C)]
pub(crate) struct ReloadHost {
    pub(crate) read: *const ReadHost,
    undo_limit: *const i64,
    bad_char: usize,
    keep_filetype: usize,
    modified_region: usize,
    pub(crate) mode: usize,
    error: unsafe extern "C-unwind" fn(i32, *const u8),
}

impl ReloadHost {
    #[unsafe(export_name = "reovim_fileio_reload")]
    pub(crate) unsafe extern "C-unwind" fn reload(
        &self,
        buf: *mut c_void,
        mode: i32,
        options: bool,
    ) {
        unsafe {
            let read = &*self.read;
            let w = read.windows();
            let m = &*read.messages;
            let o = &*m.options;
            let current = w.current_buf;
            let win = w.current_win;
            let old_ro = *field::<i32>(buf, w.buffer_readonly);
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
                    *field::<*mut u8>(buf, o.buffer_encoding),
                    **field::<*mut u8>(buf, o.buffer_format),
                    *field::<i32>(buf, self.bad_char),
                    *field::<i32>(buf, o.buffer_binary) != 0,
                    m.allocation,
                );
            }
            let old_cursor = *field::<Position>(*win, w.win_cursor);
            let old_top = *field::<i32>(*win, w.win_topline);
            let mut saved = 1;
            let mut flags = 1; // READ_NEW
            let lines = |buffer| *field::<i32>(buffer, w.buf_lines);
            if *self.undo_limit < 0 || i64::from(lines(*current)) <= *self.undo_limit {
                undo::reovim_undo_sync(false, &raw const reovim_storage_undo_host);
                saved = save::reovim_undo_save_common(
                    *current,
                    0,
                    lines(*current) + 1,
                    0,
                    true,
                    &raw const reovim_storage_undo_save_host,
                );
                flags |= 0x20; // READ_KEEP_UNDO
            }
            let empty = |b| buffer::reovim_buffer_empty(b, &raw const reovim_storage_buffer_host);
            let mut saved_ref = MaybeUninit::<BufferRef>::uninit();
            let mut backup = ptr::null_mut();
            if !empty(*current) && saved != 0 {
                backup = window::reovim_buflist_new(ptr::null_mut(), ptr::null_mut(), 1, 4, w); // BLN_DUMMY
                buffer::reovim_buffer_reference(
                    saved_ref.as_mut_ptr().cast(),
                    backup,
                    &raw const reovim_storage_buffer_host,
                );
                if !backup.is_null() && buf == *current {
                    *current = backup;
                    *field::<*mut c_void>(*win, w.win_buffer) = backup;
                    saved = lifecycle::reovim_storage_open(
                        *current,
                        &raw const reovim_storage_lifecycle_host,
                    );
                    *current = buf;
                    *field::<*mut c_void>(*win, w.win_buffer) = buf;
                }
                if backup.is_null()
                    || saved == 0
                    || buf != *current
                    || read.move_lines(buf, backup) == 0
                {
                    (self.error)(0, *field::<*mut u8>(buf, w.buf_fname));
                    saved = 0;
                }
            }
            let mut backup_valid =
                || !backup.is_null() && window::reovim_bufref_valid(saved_ref.as_mut_ptr(), w);
            if saved != 0 {
                *field::<i32>(*current, w.buffer_flags) |= 2; // BF_CHECK_RO
                *field::<bool>(*current, self.keep_filetype) = true;
                if readfile(
                    (*field::<*mut u8>(buf, w.buffer_full_name)).cast(),
                    (*field::<*mut u8>(buf, w.buf_fname)).cast(),
                    0,
                    0,
                    i32::MAX,
                    (&raw mut ea).cast(),
                    flags,
                    reovim_shortmess(b'F'.into(), o),
                ) != 1
                {
                    if !crate::ex_eval::reovim_aborting(read.exceptions) {
                        (self.error)(1, *field::<*mut u8>(buf, w.buf_fname));
                    }
                    if backup_valid() && buf == *current {
                        while !empty(*current) {
                            if memline::reovim_ml_delete_current(
                                *field::<i32>(buf, w.buf_lines),
                                0,
                                read.lines,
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
                        &raw const reovim_storage_update_host,
                    );
                    *field::<bool>(*current, self.modified_region) = true;
                }
            }
            reovim_xfree(ea.cmd.cast(), m.allocation);
            if backup_valid() {
                window::reovim_wipe_buffer(backup, false, w);
            }
            diff::reovim_diff_invalidate(*current, &reovim_diff_tabs);
            *field::<i32>(*win, w.win_topline) = old_top.min(lines(*current));
            *field::<Position>(*win, w.win_cursor) = old_cursor;
            cursor::reovim_check_cursor(*win, &raw const reovim_cursor_host);
            scroll::reovim_update_topline(*win, &raw const reovim_scroll_host);
            *field::<bool>(*current, self.keep_filetype) = false;
            let mut tab = *w.first_tab;
            while !tab.is_null() {
                let mut window = if tab == *w.current_tab {
                    *w.first_win
                } else {
                    *field::<*mut c_void>(tab, w.tab_first)
                };
                while !window.is_null() {
                    if *field::<*mut c_void>(window, w.win_buffer)
                        == *field::<*mut c_void>(*win, w.win_buffer)
                        && !fold::reovim_fold_method_manual(window, &raw const reovim_fold_host)
                    {
                        fold::reovim_fold_update_all(window, &raw const reovim_fold_mutation_host);
                    }
                    window = *field::<*mut c_void>(window, w.win_next);
                }
                tab = *field::<*mut c_void>(tab, w.tab_next);
            }
            if mode == *field::<i32>(*current, self.mode) {
                *field::<i32>(*current, w.buffer_readonly) |= old_ro;
            }
            window::reovim_do_modelines(0, w);
            context::reovim_autocmd_restore(
                context.as_mut_ptr(),
                &raw const reovim_autocmd_context_host,
            );
        }
    }
}
