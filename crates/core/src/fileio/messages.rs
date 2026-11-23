//! File read/write progress and localized file summary text.
use crate::{
    environment::reovim_home_replace,
    message::{
        Host, reovim_msg_check_for_delay, reovim_msg_clr_eos, reovim_msg_may_trunc,
        reovim_msg_outtrans, reovim_msg_progress, reovim_msg_putchar, reovim_msg_start,
    },
    options::{field, reovim_shortmess},
    text::{length, reovim_text_strlcat},
};
use core::ffi::c_void;
unsafe extern "C" {
    fn snprintf(dst: *mut u8, len: usize, format: *const u8, ...) -> i32;
}

#[repr(C)]
pub(super) struct MessageHost {
    pub(super) messages: *const Host,
    pub(super) list_overwrite: *const i32,
    crnl: bool,
    translate: unsafe extern "C" fn(i32, i64) -> *const u8,
}

impl MessageHost {
    #[unsafe(export_name = "reovim_fileio_quoted_name")]
    pub(super) unsafe extern "C-unwind" fn quoted(
        &self,
        dst: *mut u8,
        cap: usize,
        buffer: *mut c_void,
        name: *const u8,
    ) {
        unsafe {
            let h = &*self.messages;
            let w = &*(*h.options).windows;
            let help = !buffer.is_null() && *field::<bool>(buffer, w.buffer_help);
            *dst = b'"';
            reovim_home_replace(
                help,
                if name.is_null() {
                    c"-stdin-".as_ptr().cast()
                } else {
                    name
                },
                dst.add(1),
                cap - 4,
                true,
            );
            reovim_text_strlcat(dst, c"\" ".as_ptr().cast(), cap);
        }
    }

    #[unsafe(export_name = "reovim_fileio_message")]
    pub(super) unsafe extern "C-unwind" fn message(
        &self,
        buf: *mut c_void,
        name: *const u8,
        text: *const u8,
    ) {
        unsafe {
            let h = &*self.messages;
            let prev = *h.column;
            if *h.silent != 0 {
                return;
            }
            self.quoted(h.io_buffer, h.io_capacity - 100, buf, name);
            reovim_text_strlcat(h.io_buffer, text, h.io_capacity);
            let scroll = *h.scroll;
            if reovim_shortmess(b'O'.into(), h.options)
                && *self.list_overwrite == 0
                && !*h.exiting
                && *h.verbose_level == 0
            {
                *h.scroll = 0;
            }
            if *h.scroll == 0 {
                reovim_msg_check_for_delay(false, h);
            }
            reovim_msg_start(h);
            if prev != 0 && *h.column == 0 {
                reovim_msg_putchar(i32::from(b'\r'), h);
            }
            *h.scroll = scroll;
            *h.scrolled_ignore = true;
            if *text == 0 {
                reovim_msg_progress(
                    h.io_buffer,
                    c"bufwrite".as_ptr().cast(),
                    c"running".as_ptr().cast(),
                    0,
                    false,
                    true,
                    h,
                );
            } else {
                let message = reovim_msg_may_trunc(false, h.io_buffer, h);
                reovim_msg_outtrans(message, 0, false, h);
            }
            reovim_msg_clr_eos(h);
            *h.scrolled_ignore = false;
        }
    }

    #[unsafe(export_name = "reovim_fileio_format_message")]
    pub(super) unsafe extern "C-unwind" fn format(&self, eol: i32) -> bool {
        unsafe {
            if !(eol == 2 || (eol == 0 && self.crnl) || (eol == 1 && !self.crnl)) {
                return false;
            }
            let h = &*self.messages;
            let word = (self.translate)(eol, 0);
            reovim_text_strlcat(h.io_buffer, word, h.io_capacity);
            true
        }
    }
    #[unsafe(export_name = "reovim_fileio_count_message")]
    pub(super) unsafe extern "C-unwind" fn count(&self, insert: i32, lines: i32, bytes: i64) {
        unsafe {
            let h = &*self.messages;
            let sep = if insert != 0 { c" " } else { c"" }.as_ptr();
            let n = length(h.io_buffer);
            let tail = h.io_buffer.add(n);
            let cap = h.io_capacity - n;
            if reovim_shortmess(b'l'.into(), h.options) {
                snprintf(
                    tail,
                    cap,
                    (self.translate)(3, 0),
                    sep,
                    i64::from(lines),
                    bytes,
                );
            } else {
                let written = snprintf(
                    tail,
                    cap,
                    (self.translate)(4, i64::from(lines)),
                    sep,
                    i64::from(lines),
                );
                if let Ok(used) = usize::try_from(written)
                    && used < cap
                {
                    snprintf(
                        tail.add(used),
                        cap - used,
                        (self.translate)(5, bytes),
                        bytes,
                    );
                }
            }
        }
    }
}
