//! Complete the trailing line, restore descriptors, apply changes and run post-read events.
use super::{
    read::{Reader, check_marks_read, close, reovim_storage_change_host},
    read_lines,
    read_stream::Output,
};
use crate::{
    allocation::reovim_xfree,
    autocmd::dispatch::reovim_autocmd_apply,
    codec::sha256::{reovim_sha256_finish, reovim_sha256_update},
    cursor::{reovim_check_cursor_lnum, retired::reovim_cursor_host},
    diff::reovim_diff_invalidate,
    ex_eval::reovim_aborting,
    filesystem::operations::reovim_os_remove,
    fold::{reovim_fold_update_all, retired::reovim_fold_mutation_host},
    input::edit::{motion::reovim_beginline, retired::reovim_insert_motion_host},
    options::{OptionData, OptionString, OptionValue, field, reovim_set_option_direct},
    storage::{
        change::{reovim_change_line_marks, reovim_change_save_format},
        memline::{reovim_ml_append_current, reovim_ml_delete_current},
        undo::{
            file::reovim_undo_read_file, reovim_undo_clear_line, reovim_undo_first_changed,
            retired::reovim_storage_undo_host,
        },
    },
    text::length,
    upcalls_l6_screen::reovim_upcall_l6s_redraw_curbuf_later,
    value::mbyte::Position,
};
use core::ptr;
impl Reader {
    pub(super) unsafe fn finish(&self, mut s: Output) -> i32 {
        unsafe {
            let read = self.read_host();
            let w = read.windows();
            let m = &*read.messages();
            let i = &self.i;
            if s.remaining == 0 {
                s.error = false;
            }
            if s.tail != 0
                && *field::<i32>(*w.current_buf(), crate::value::window::BUFFER_BINARY) == 0
                && s.format == read_lines::DOS
                && *s.cursor.sub(1) == 26
            {
                s.cursor = s.cursor.sub(1);
                s.tail -= 1;
                if i.set_options {
                    *field::<i32>(*w.current_buf(), crate::value::window::BUFFER_EOF) = 1;
                }
            }
            let mut no_eol = 0;
            if !s.error && !*m.interrupt() && s.tail != 0 {
                if i.set_options {
                    *field::<i32>(*w.current_buf(), crate::value::window::BUFFER_EOL) = 0;
                }
                *s.cursor = 0;
                let len = s.cursor.offset_from(s.start) + 1;
                if reovim_ml_append_current(
                    s.line,
                    s.start,
                    len as i32,
                    i32::from(i.newfile()),
                    read.lines(),
                ) == 0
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
                reovim_change_save_format(*w.current_buf(), &raw const reovim_storage_change_host);
                let v = OptionValue {
                    kind: 2,
                    data: OptionData {
                        string: OptionString {
                            data: s.encoding,
                            size: length(s.encoding),
                        },
                    },
                };
                reovim_set_option_direct(super::retired::K_OPT_FILEENCODING, v, 2, 0, m.options());
            }
            if s.owned {
                reovim_xfree(s.encoding.cast(), m.allocation());
            }
            if s.iconv != usize::MAX as *mut _ {
                (*m.mbyte()).iconv_close(s.iconv);
            }
            if !i.buffer() && !i.stdin() {
                close(s.fd);
            } else {
                crate::filesystem::descriptors::os_set_cloexec(s.fd);
            }
            reovim_xfree(s.buffer.cast(), m.allocation());
            if i.stdin() {
                close(s.fd);
                if super::retired::stdin_fd() < 0 {
                    super::retired::file_restore_stdin();
                }
            }
            if !s.temp.is_null() {
                reovim_os_remove(s.temp);
                reovim_xfree(s.temp.cast(), m.allocation());
            }
            *w.no_wait_return() -= 1;
            if !super::retired::recoverymode() {
                let mut before = i.lines_before;
                if i.newfile()
                    && self.was_empty
                    && *field::<i32>(*w.current_buf(), crate::value::window::BUFFER_MLFLAGS)
                        & crate::value::window::EMPTY_ML_FLAG
                        == 0
                {
                    reovim_ml_delete_current(
                        *field::<i32>(*w.current_buf(), crate::value::window::BUF_LINES),
                        0,
                        read.lines(),
                    );
                    before -= 1;
                }
                for offset in super::retired::deleted_offsets() {
                    *field::<usize>(*w.current_buf(), offset) = 0;
                }
                let lines = if s.bytes == 0 {
                    0
                } else {
                    *field::<i32>(*w.current_buf(), crate::value::window::BUF_LINES) - before
                };
                if i.newfile() || i.buffer() {
                    reovim_upcall_l6s_redraw_curbuf_later(super::retired::UPD_NOT_VALID);
                    reovim_diff_invalidate(*w.current_buf(), crate::diff::diff_tabs());
                    reovim_fold_update_all(*w.current_win(), &raw const reovim_fold_mutation_host);
                } else if lines != 0 {
                    reovim_change_line_marks(
                        i.from,
                        lines,
                        false,
                        &raw const reovim_storage_change_host,
                    );
                }
                if *m.interrupt() {
                    if i.flags & 0x10 == 0 {
                        self.message(self.short, 23);
                        if i.newfile() {
                            *field::<i32>(
                                *w.current_buf(),
                                crate::value::window::BUFFER_READONLY,
                            ) = 1;
                        }
                    }
                    *m.scroll() = self.saved_scroll;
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
                    *field::<i32>(*w.current_buf(), crate::value::window::BUFFER_READONLY) = 1;
                }
                reovim_undo_clear_line(*w.current_buf(), &raw const reovim_storage_undo_host);
                (*field::<Position>(*w.current_win(), w.win_cursor())).line =
                    i.from + if *m.exmode() { lines } else { 1 };
                reovim_check_cursor_lnum(*w.current_win(), &raw const reovim_cursor_host);
                reovim_beginline(5, &raw const reovim_insert_motion_host);
                if super::retired::cmdmod() & crate::value::window::LOCK_MARKS_FLAG == 0 {
                    let b = *w.current_buf();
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
            *m.scroll() = self.saved_scroll;
            check_marks_read();
            *field::<i32>(*w.current_buf(), crate::value::window::BUFFER_NOEOL_LINE) = no_eol;
            if i.flags & 0x20 != 0 {
                reovim_undo_first_changed(&raw const reovim_storage_undo_host);
            }
            if s.read_undo {
                let mut hash = [0u8; 32];
                reovim_sha256_finish(&mut s.hash, hash.as_mut_ptr());
                reovim_undo_read_file(ptr::null_mut(), hash.as_ptr(), i.name);
            }
            if !i.stdin() && !i.fifo() && (!i.buffer() || !self.short.is_null()) {
                let saved = *m.scroll();
                let n = *m.scrolled();
                if i.set_options {
                    reovim_change_save_format(
                        *w.current_buf(),
                        &raw const reovim_storage_change_host,
                    );
                }
                *m.scroll() = 1;
                if i.filter() {
                    self.event(7, ptr::null_mut(), *w.current_buf());
                } else if i.newfile() || (i.buffer() && !self.short.is_null()) {
                    self.event(8, ptr::null_mut(), *w.current_buf());
                    let b = *w.current_buf();
                    let ft = *field::<*mut u8>(b, crate::value::window::BUFFER_FILETYPE);
                    if !*read.autocmd_did_filetype(b) && *ft != 0 {
                        reovim_autocmd_apply(
                            super::retired::INPUT_EVENTS[10],
                            ft,
                            *field::<*mut u8>(b, crate::value::window::BUF_FNAME),
                            true,
                            b,
                            read.dispatch(),
                        );
                    }
                } else {
                    self.event(9, self.short, ptr::null_mut());
                }
                if *m.scrolled() == n {
                    *m.scroll() = saved;
                }
                if reovim_aborting(read.exceptions()) {
                    return 0;
                }
            }
            self.end(i32::from(!(super::retired::recoverymode() && s.error)))
        }
    }
}
