//! Complete the trailing line, restore descriptors, apply changes and run post-read events.
use super::{
    read::{Reader, check_marks_read, close},
    read_lines,
    read_stream::Output,
    read_support,
};
use crate::{
    allocation::reovim_xfree,
    autocmd::dispatch::reovim_autocmd_apply,
    codec::sha256::{reovim_sha256_finish, reovim_sha256_update},
    filesystem::operations::reovim_os_remove,
    options::{OptionData, OptionString, OptionValue, field, reovim_set_option_direct},
    storage::{
        change::{reovim_change_line_marks, reovim_change_save_format},
        memline::{reovim_ml_append_current, reovim_ml_delete_current},
        undo::{file::reovim_undo_read_file, reovim_undo_clear_line, reovim_undo_first_changed},
    },
    text::length,
    upcalls_features::reovim_upcall_feat_ex_aborting,
    upcalls_l4_display::reovim_upcall_l4d_diff_invalidate,
    upcalls_l6_screen::reovim_upcall_l6s_redraw_curbuf_later,
    value::mbyte::Position,
};
use core::ptr;
impl Reader {
    pub(super) unsafe fn finish(&self, mut s: Output) -> i32 {
        unsafe {
            let i = &self.i;
            if s.remaining == 0 {
                s.error = false;
            }
            if s.tail != 0
                && *field::<i32>(
                    *crate::value::window::host::current_buf(),
                    crate::value::window::BUFFER_BINARY,
                ) == 0
                && s.format == read_lines::DOS
                && *s.cursor.sub(1) == 26
            {
                s.cursor = s.cursor.sub(1);
                s.tail -= 1;
                if i.set_options {
                    *field::<i32>(
                        *crate::value::window::host::current_buf(),
                        crate::value::window::BUFFER_EOF,
                    ) = 1;
                }
            }
            let mut no_eol = 0;
            if !s.error && !*crate::message::host::interrupt() && s.tail != 0 {
                if i.set_options {
                    *field::<i32>(
                        *crate::value::window::host::current_buf(),
                        crate::value::window::BUFFER_EOL,
                    ) = 0;
                }
                *s.cursor = 0;
                let len = s.cursor.offset_from(s.start) + 1;
                if reovim_ml_append_current(s.line, s.start, len as i32, i32::from(i.newfile()))
                    == 0
                {
                    s.error = true;
                } else {
                    if s.read_undo {
                        reovim_sha256_update(&mut s.hash, s.start, len as usize);
                    }
                    s.line += 1;
                    no_eol = s.line;
                }
            }
            if i.set_options {
                reovim_change_save_format(*crate::value::window::host::current_buf());
                let v = OptionValue {
                    kind: 2,
                    data: OptionData {
                        string: OptionString {
                            data: s.encoding,
                            size: length(s.encoding),
                        },
                    },
                };
                reovim_set_option_direct(super::retired::K_OPT_FILEENCODING, v, 2, 0);
            }
            if s.owned {
                reovim_xfree(s.encoding.cast());
            }
            if s.iconv != usize::MAX as *mut _ {
                crate::value::mbyte::retired::mbyte_hf::iconv_close(s.iconv);
            }
            if !i.buffer() && !i.stdin() {
                close(s.fd);
            } else {
                crate::filesystem::descriptors::os_set_cloexec(s.fd);
            }
            reovim_xfree(s.buffer.cast());
            if i.stdin() {
                close(s.fd);
                if super::retired::stdin_fd() < 0 {
                    super::retired::file_restore_stdin();
                }
            }
            if !s.temp.is_null() {
                reovim_os_remove(s.temp);
                reovim_xfree(s.temp.cast());
            }
            *crate::value::window::host::no_wait_return() -= 1;
            if !super::retired::recoverymode() {
                let mut before = i.lines_before;
                if i.newfile()
                    && self.was_empty
                    && *field::<i32>(
                        *crate::value::window::host::current_buf(),
                        crate::value::window::BUFFER_MLFLAGS,
                    ) & crate::value::window::EMPTY_ML_FLAG
                        == 0
                {
                    reovim_ml_delete_current(
                        *field::<i32>(
                            *crate::value::window::host::current_buf(),
                            crate::value::window::BUF_LINES,
                        ),
                        0,
                    );
                    before -= 1;
                }
                for offset in super::retired::deleted_offsets() {
                    *field::<usize>(*crate::value::window::host::current_buf(), offset) = 0;
                }
                let lines = if s.bytes == 0 {
                    0
                } else {
                    *field::<i32>(
                        *crate::value::window::host::current_buf(),
                        crate::value::window::BUF_LINES,
                    ) - before
                };
                if i.newfile() || i.buffer() {
                    reovim_upcall_l6s_redraw_curbuf_later(super::retired::UPD_NOT_VALID);
                    reovim_upcall_l4d_diff_invalidate(*crate::value::window::host::current_buf());
                    crate::upcalls_features::reovim_upcall_feat_fold_update_all(
                        *crate::value::window::host::current_win(),
                    );
                } else if lines != 0 {
                    reovim_change_line_marks(i.from, lines, false);
                }
                if *crate::message::host::interrupt() {
                    if i.flags & 0x10 == 0 {
                        self.message(self.short, 23);
                        if i.newfile() {
                            *field::<i32>(
                                *crate::value::window::host::current_buf(),
                                crate::value::window::BUFFER_READONLY,
                            ) = 1;
                        }
                    }
                    reovim_base::editor_globals::set_msg_scroll(self.saved_scroll);
                    check_marks_read();
                    return self.end(1);
                }
                if !i.filter() && i.flags & 0x10 == 0 && !self.silent {
                    super::read_report::report(
                        &s,
                        i,
                        self.short,
                        lines,
                        no_eol,
                        self.kind,
                        super::retired::file_input_translation,
                    );
                }
                if i.newfile() && (s.error || s.conv_error != 0 || (s.illegal > 0 && s.bad != -1)) {
                    *field::<i32>(
                        *crate::value::window::host::current_buf(),
                        crate::value::window::BUFFER_READONLY,
                    ) = 1;
                }
                reovim_undo_clear_line(*crate::value::window::host::current_buf());
                (*field::<Position>(
                    *crate::value::window::host::current_win(),
                    crate::value::window::host::win_cursor(),
                ))
                .line = i.from
                    + if reovim_base::editor_globals::exmode_active() {
                        lines
                    } else {
                        1
                    };
                crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor_lnum(
                    *crate::value::window::host::current_win(),
                );
                crate::upcalls_l5_input::reovim_upcall_l5i_edit_beginline(5);
                if super::retired::cmdmod() & crate::value::window::LOCK_MARKS_FLAG == 0 {
                    let b = *crate::value::window::host::current_buf();
                    for (offset, lnum) in [
                        (crate::value::window::BUFFER_OPERATION_START, i.from + 1),
                        (crate::value::window::BUFFER_OPERATION_END, i.from + lines),
                    ] {
                        let mark = field::<Position>(b, offset);
                        (*mark).line = lnum;
                        (*mark).col = 0;
                    }
                }
            }
            reovim_base::editor_globals::set_msg_scroll(self.saved_scroll);
            check_marks_read();
            *field::<i32>(
                *crate::value::window::host::current_buf(),
                crate::value::window::BUFFER_NOEOL_LINE,
            ) = no_eol;
            if i.flags & 0x20 != 0 {
                reovim_undo_first_changed();
            }
            if s.read_undo {
                let mut hash = [0u8; 32];
                reovim_sha256_finish(&mut s.hash, hash.as_mut_ptr());
                reovim_undo_read_file(ptr::null_mut(), hash.as_ptr(), i.name);
            }
            if !i.stdin() && !i.fifo() && (!i.buffer() || !self.short.is_null()) {
                let saved = reovim_base::editor_globals::msg_scroll();
                let n = *crate::message::host::scrolled();
                if i.set_options {
                    reovim_change_save_format(*crate::value::window::host::current_buf());
                }
                reovim_base::editor_globals::set_msg_scroll(1);
                if i.filter() {
                    self.event(
                        7,
                        ptr::null_mut(),
                        *crate::value::window::host::current_buf(),
                    );
                } else if i.newfile() || (i.buffer() && !self.short.is_null()) {
                    self.event(
                        8,
                        ptr::null_mut(),
                        *crate::value::window::host::current_buf(),
                    );
                    let b = *crate::value::window::host::current_buf();
                    let ft = *field::<*mut u8>(b, crate::value::window::BUFFER_FILETYPE);
                    if !*read_support::autocmd_did_filetype(b) && *ft != 0 {
                        reovim_autocmd_apply(
                            super::retired::INPUT_EVENTS[10],
                            ft,
                            *field::<*mut u8>(b, crate::value::window::BUF_FNAME),
                            true,
                            b,
                        );
                    }
                } else {
                    self.event(9, self.short, ptr::null_mut());
                }
                if *crate::message::host::scrolled() == n {
                    reovim_base::editor_globals::set_msg_scroll(saved);
                }
                if reovim_upcall_feat_ex_aborting() {
                    return 0;
                }
            }
            self.end(i32::from(!(super::retired::recoverymode() && s.error)))
        }
    }
}
