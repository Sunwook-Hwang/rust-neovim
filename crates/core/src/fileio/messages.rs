//! File read/write progress and localized file summary text.
use super::retired::{file_message_translation, msg_listdo_overwrite};
use crate::ffi::libc_ext::snprintf;
use crate::{
    environment::reovim_home_replace,
    message::{
        reovim_msg_check_for_delay, reovim_msg_clr_eos, reovim_msg_may_trunc, reovim_msg_outtrans,
        reovim_msg_progress, reovim_msg_putchar, reovim_msg_start,
    },
    options::reovim_shortmess,
    text::{length, reovim_text_strlcat},
};
use core::ffi::c_void;

fn should_add_fileformat(eol: i32, is_windows: bool) -> bool {
    eol == 2 || (eol == 0 && is_windows) || (eol == 1 && !is_windows)
}

pub(super) unsafe fn quoted(dst: *mut u8, cap: usize, buffer: *mut c_void, name: *const u8) {
    // SAFETY: Caller passes writable `dst` of at least `cap` bytes and nullable `buffer`/`name`.
    unsafe {
        if cap == 0 {
            return;
        }
        let help = reovim_base::typed_refs::LiveBuffer::from_raw(buffer)
            .is_some_and(|b| b.read(reovim_base::typed_refs::buf::HELP));
        *dst = b'"';
        reovim_home_replace(
            help,
            if name.is_null() {
                c"-stdin-".as_ptr().cast()
            } else {
                name
            },
            dst.add(1),
            cap.saturating_sub(4),
            true,
        );
        reovim_text_strlcat(dst, c"\" ".as_ptr().cast(), cap);
    }
}

pub(super) unsafe fn message(buf: *mut c_void, name: *const u8, text: *const u8) {
    // SAFETY: Called on the main thread with valid buffer, NUL-terminated `name`, and `text` pointers.
    unsafe {
        let prev = reovim_base::editor_globals::msg_col();
        if reovim_base::editor_globals::msg_silent() != 0 {
            return;
        }
        quoted(
            crate::message::host::io_buffer(),
            crate::message::host::io_capacity() - 100,
            buf,
            name,
        );
        reovim_text_strlcat(
            crate::message::host::io_buffer(),
            text,
            crate::message::host::io_capacity(),
        );
        let scroll = reovim_base::editor_globals::msg_scroll();
        if reovim_shortmess(b'O'.into())
            && msg_listdo_overwrite() == 0
            && !*crate::message::host::exiting()
            && *crate::message::host::verbose_level() == 0
        {
            reovim_base::editor_globals::set_msg_scroll(0);
        }
        if reovim_base::editor_globals::msg_scroll() == 0 {
            reovim_msg_check_for_delay(false);
        }
        reovim_msg_start();
        if prev != 0 && reovim_base::editor_globals::msg_col() == 0 {
            reovim_msg_putchar(i32::from(b'\r'));
        }
        reovim_base::editor_globals::set_msg_scroll(scroll);
        reovim_base::editor_globals::set_msg_scrolled_ign(true);
        if *text == 0 {
            reovim_msg_progress(
                crate::message::host::io_buffer(),
                c"bufwrite".as_ptr().cast(),
                c"running".as_ptr().cast(),
                0,
                false,
                true,
            );
        } else {
            let msg = reovim_msg_may_trunc(false, crate::message::host::io_buffer());
            reovim_msg_outtrans(msg, 0, false);
        }
        reovim_msg_clr_eos();
        reovim_base::editor_globals::set_msg_scrolled_ign(false);
    }
}

pub(super) unsafe fn format(eol: i32) -> bool {
    if !should_add_fileformat(eol, cfg!(windows)) {
        return false;
    }
    // SAFETY: Global message I/O buffer is initialized and NUL-terminated.
    unsafe {
        let word = file_message_translation(eol, 0);
        reovim_text_strlcat(
            crate::message::host::io_buffer(),
            word,
            crate::message::host::io_capacity(),
        );
        true
    }
}

pub(super) unsafe fn count(insert: i32, lines: i32, bytes: i64) {
    // SAFETY: Global message I/O buffer is initialized and NUL-terminated.
    unsafe {
        let sep = if insert != 0 { c" " } else { c"" }.as_ptr();
        let n = length(crate::message::host::io_buffer());
        let io_cap = crate::message::host::io_capacity();
        if n >= io_cap {
            return;
        }
        let tail = crate::message::host::io_buffer().add(n);
        let cap = io_cap - n;
        if reovim_shortmess(b'l'.into()) {
            snprintf(
                tail,
                cap,
                file_message_translation(3, 0),
                sep,
                i64::from(lines),
                bytes,
            );
        } else {
            let written = snprintf(
                tail,
                cap,
                file_message_translation(4, i64::from(lines)),
                sep,
                i64::from(lines),
            );
            if let Ok(used) = usize::try_from(written)
                && used < cap
            {
                snprintf(
                    tail.add(used),
                    cap - used,
                    file_message_translation(5, bytes),
                    bytes,
                );
            }
        }
    }
}
