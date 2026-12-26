//! Complete the trailing line, restore descriptors, apply changes and run post-read events.
use super::{
    read::{Reader, check_marks_read, close},
    read_lines,
    read_stream::Output,
};
use crate::{
    allocation::reovim_xfree,
    codec::sha256::{reovim_sha256_finish, reovim_sha256_update},
    filesystem::operations::os_remove,
    options::{OptionData, OptionString, OptionValue, reovim_set_option_direct},
    storage::{
        change::{change_save_format, reovim_change_line_marks},
        memline::{reovim_ml_append_current, reovim_ml_delete_current},
        undo::{file::reovim_undo_read_file, reovim_undo_clear_line, reovim_undo_first_changed},
    },
    text::length,
    upcalls_features::reovim_upcall_feat_ex_aborting,
    upcalls_l4_display::reovim_upcall_l4d_diff_invalidate,
    upcalls_l6_screen::reovim_upcall_l6s_redraw_curbuf_later,
};
use core::{ffi::CStr, ptr};
use reovim_base::deleted_text::DeletedText;
impl Reader {
    pub(super) fn finish(&self, mut s: Output) -> i32 {
        use reovim_base::typed_refs::{LiveBuffer, LiveBufferMut, LiveWindowMut, buf, win};
        // SAFETY: Called on the editor main thread with valid `Output` and live `curbuf`/`curwin`.
        unsafe {
            let i = &self.i;
            if s.remaining == 0 {
                s.error = false;
            }
            if s.tail != 0
                && LiveBuffer::from_raw(reovim_base::live_state::current_buffer_ptr())
                    .is_some_and(|b| b.read(buf::BINARY) == 0)
                && s.format == read_lines::DOS
                && *s.cursor.sub(1) == 26
            {
                s.cursor = s.cursor.sub(1);
                s.tail -= 1;
                if i.set_options
                    && let Some(mut cur) =
                        LiveBufferMut::from_raw(reovim_base::live_state::current_buffer_ptr())
                {
                    cur.write(buf::EOF, 1);
                }
            }
            let mut no_eol = 0;
            if !s.error && !reovim_base::editor_globals::got_int() && s.tail != 0 {
                if i.set_options
                    && let Some(mut cur) =
                        LiveBufferMut::from_raw(reovim_base::live_state::current_buffer_ptr())
                {
                    cur.write(buf::EOL, 0);
                }
                *s.cursor = 0;
                let len = s.cursor.offset_from(s.start) + 1;
                if reovim_ml_append_current(s.line, s.start, len as usize, i32::from(i.newfile()))
                    == 0
                {
                    s.error = true;
                } else {
                    reovim_base::text::note_last_line(core::slice::from_raw_parts(
                        s.start,
                        len as usize - 1,
                    ));
                    if s.read_undo {
                        reovim_sha256_update(&mut s.hash, s.start, len as usize);
                    }
                    s.line += 1;
                    no_eol = s.line;
                }
            }
            if i.set_options {
                if let Some(mut buffer) = reovim_base::live_state::current_buffer_mut() {
                    change_save_format(&mut buffer);
                }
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
                os_remove(CStr::from_ptr(s.temp.cast()));
                reovim_xfree(s.temp.cast());
            }
            reovim_base::editor_globals::adjust_no_wait_return(-1);
            if !reovim_base::editor_globals::recoverymode() {
                let mut before = i.lines_before;
                if i.newfile()
                    && self.was_empty
                    && let Some(cur) =
                        LiveBuffer::from_raw(reovim_base::live_state::current_buffer_ptr())
                    && !cur.has_no_lines()
                {
                    reovim_ml_delete_current(cur.read(buf::LINES), 0);
                    before -= 1;
                }
                if let Some(mut cur) =
                    LiveBufferMut::from_raw(reovim_base::live_state::current_buffer_ptr())
                {
                    cur.update(buf::DELETED, |deleted| {
                        deleted.restart(DeletedText::Lines);
                        deleted.restart(DeletedText::Extmarks);
                    });
                }
                let lines = if s.bytes == 0 {
                    0
                } else {
                    LiveBuffer::from_raw(reovim_base::live_state::current_buffer_ptr())
                        .map_or(0, |b| b.read(buf::LINES))
                        - before
                };
                if i.newfile() || i.buffer() {
                    reovim_upcall_l6s_redraw_curbuf_later(super::retired::UPD_NOT_VALID);
                    reovim_upcall_l4d_diff_invalidate(reovim_base::live_state::current_buffer_ptr());
                    if let Some(mut window) = reovim_base::live_state::current_window_mut() {
                        crate::upcalls_l2::reovim_upcall_l2_fold_update_all(&mut window);
                    }
                } else if lines != 0 {
                    reovim_change_line_marks(i.from, lines, false);
                }
                if reovim_base::editor_globals::got_int() {
                    if i.flags & 0x10 == 0 {
                        self.message(
                            (!self.short.is_null()).then(|| CStr::from_ptr(self.short.cast())),
                            super::retired::FileInputMsg::Interrupted,
                        );
                        if i.newfile()
                            && let Some(mut cur) = LiveBufferMut::from_raw(
                                reovim_base::live_state::current_buffer_ptr(),
                            )
                        {
                            cur.write(buf::READONLY, 1);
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
                        (!self.short.is_null()).then(|| CStr::from_ptr(self.short.cast())),
                        lines,
                        no_eol,
                        self.kind,
                    );
                }
                if i.newfile()
                    && (s.error || s.conv_error != 0 || (s.illegal > 0 && s.bad != -1))
                    && let Some(mut cur) =
                        LiveBufferMut::from_raw(reovim_base::live_state::current_buffer_ptr())
                {
                    cur.write(buf::READONLY, 1);
                }
                reovim_undo_clear_line(reovim_base::live_state::current_buffer_ptr());
                if let Some(mut cur_w) =
                    LiveWindowMut::from_raw(reovim_base::live_state::current_window_ptr())
                {
                    let mut cursor = cur_w.read(win::CURSOR);
                    cursor.line = i.from
                        + if reovim_base::editor_globals::exmode_active() {
                            lines
                        } else {
                            1
                        };
                    cur_w.write(win::CURSOR, cursor);
                }
                if let Some(cur_w) = crate::value::window::host::curwin_live() {
                    crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor_lnum(cur_w);
                }
                crate::upcalls_l5_input::reovim_upcall_l5i_edit_beginline(5);
                if super::retired::cmdmod() & crate::value::window::LOCK_MARKS_FLAG == 0
                    && let Some(mut cur) =
                        LiveBufferMut::from_raw(reovim_base::live_state::current_buffer_ptr())
                {
                    for (field_off, lnum) in
                        [(buf::OP_START, i.from + 1), (buf::OP_END, i.from + lines)]
                    {
                        let mut mark = cur.read(field_off);
                        mark.line = lnum;
                        mark.col = 0;
                        cur.write(field_off, mark);
                    }
                }
            }
            reovim_base::editor_globals::set_msg_scroll(self.saved_scroll);
            check_marks_read();
            if let Some(mut cur) =
                LiveBufferMut::from_raw(reovim_base::live_state::current_buffer_ptr())
            {
                cur.write(buf::NOEOL_LINE, no_eol);
            }
            if i.flags & 0x20 != 0 {
                reovim_undo_first_changed();
            }
            if s.read_undo {
                let hash = reovim_sha256_finish(&mut s.hash);
                reovim_undo_read_file(ptr::null_mut(), hash.as_ptr(), i.name);
            }
            if !i.stdin() && !i.fifo() && (!i.buffer() || !self.short.is_null()) {
                let saved = reovim_base::editor_globals::msg_scroll();
                let n = reovim_base::editor_globals::msg_scrolled();
                if i.set_options
                    && let Some(mut buffer) = reovim_base::live_state::current_buffer_mut()
                {
                    change_save_format(&mut buffer);
                }
                reovim_base::editor_globals::set_msg_scroll(1);
                if i.filter() {
                    self.event(
                        super::retired::FileReadEvent::FilterReadPost,
                        None,
                        crate::value::window::host::curbuf_live(),
                    );
                } else if i.newfile() || (i.buffer() && !self.short.is_null()) {
                    self.event(
                        super::retired::FileReadEvent::BufReadPost,
                        None,
                        crate::value::window::host::curbuf_live(),
                    );
                    if let Some(lb) = crate::value::window::host::curbuf_live()
                        && !lb.read(buf::AU_DID_FILETYPE)
                        && let Some(filetype) = lb.read_cstr(buf::FILETYPE)
                        && !filetype.is_empty()
                    {
                        let filetype = filetype.to_owned();
                        let id = super::retired::FileReadEvent::FileType.event_id();
                        crate::autocmd::fire(
                            crate::autocmd::AutoEvent::new(
                                id,
                                reovim_base::buffer_store::BufferNumber::of(lb),
                            )
                            .named(Some(filetype.as_c_str()))
                            .file(crate::autocmd::AutoText::BufferName)
                            .forced(),
                        );
                    }
                } else {
                    self.event(
                        super::retired::FileReadEvent::FileReadPost,
                        (!self.short.is_null()).then(|| CStr::from_ptr(self.short.cast())),
                        None,
                    );
                }
                if reovim_base::editor_globals::msg_scrolled() == n {
                    reovim_base::editor_globals::set_msg_scroll(saved);
                }
                if reovim_upcall_feat_ex_aborting() {
                    return 0;
                }
            }
            self.end(i32::from(
                !(reovim_base::editor_globals::recoverymode() && s.error),
            ))
        }
    }
}
