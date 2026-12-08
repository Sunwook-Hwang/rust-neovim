//! File read/write progress and localized file summary text.
use super::retired::msg_listdo_overwrite;
use crate::{
    environment::reovim_home_replace,
    message::{
        reovim_msg_check_for_delay, reovim_msg_clr_eos, reovim_msg_may_trunc, reovim_msg_outtrans,
        reovim_msg_progress, reovim_msg_putchar, reovim_msg_start,
    },
    options::reovim_shortmess,
};
use core::ffi::CStr;
use reovim_base::typed_refs::{LiveBuffer, buf};

fn should_add_fileformat(eol: i32, is_windows: bool) -> bool {
    eol == 2 || (eol == 0 && is_windows) || (eol == 1 && !is_windows)
}

pub(super) fn fileformat_tag(eol: i32) -> &'static [u8] {
    match eol {
        0 => b"[unix]",
        1 => b"[dos]",
        _ => b"[mac]",
    }
}

pub(super) fn format_file_count_summary(
    insert: bool,
    short_l: bool,
    lines: i32,
    bytes: i64,
) -> String {
    let sep = if insert { " " } else { "" };
    if short_l {
        format!("{sep}{}L, {bytes}B", i64::from(lines))
    } else {
        let line_word = if lines == 1 { "line" } else { "lines" };
        let byte_word = if bytes == 1 { "byte" } else { "bytes" };
        format!("{sep}{} {line_word}, {bytes} {byte_word}", i64::from(lines))
    }
}

pub(super) fn append_cstr_bytes(dst: &mut [u8], text: &[u8]) {
    if dst.is_empty() {
        return;
    }
    let existing = dst.iter().position(|&b| b == 0).unwrap_or(dst.len() - 1);
    let max_append = (dst.len() - 1).saturating_sub(existing);
    let take = text.len().min(max_append);
    dst[existing..existing + take].copy_from_slice(&text[..take]);
    dst[existing + take] = 0;
}

pub(super) fn quoted(dst: &mut [u8], buffer: Option<LiveBuffer<'_>>, name: Option<&CStr>) {
    if dst.is_empty() {
        return;
    }
    let help = buffer.is_some_and(|b| b.read(buf::HELP));
    dst[0] = b'"';
    let name_ptr = name.unwrap_or(c"-stdin-").as_ptr().cast();
    // SAFETY: `dst` has at least 1 byte; `dst[1..]` has `dst.len() - 1` writable bytes and `name_ptr` is NUL-terminated.
    unsafe {
        reovim_home_replace(
            help,
            name_ptr,
            dst.as_mut_ptr().add(1),
            dst.len().saturating_sub(4),
            true,
        );
    }
    append_cstr_bytes(dst, b"\" ");
}

pub(super) fn message(buf: Option<LiveBuffer<'_>>, name: Option<&CStr>, text: &CStr) {
    let prev = reovim_base::editor_globals::msg_col();
    if reovim_base::editor_globals::msg_silent() != 0 {
        return;
    }
    // SAFETY: Global message I/O buffer is initialized on the main thread for `io_capacity()` bytes.
    let io_buf = unsafe {
        core::slice::from_raw_parts_mut(
            crate::message::host::io_buffer(),
            crate::message::host::io_capacity(),
        )
    };
    let quoted_len = io_buf.len().saturating_sub(100);
    quoted(&mut io_buf[..quoted_len], buf, name);
    append_cstr_bytes(io_buf, text.to_bytes());
    let scroll = reovim_base::editor_globals::msg_scroll();
    // SAFETY: Runs on the editor main thread where message and option globals are initialized.
    unsafe {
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
        if text.to_bytes().is_empty() {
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

pub(super) fn format(eol: i32) -> bool {
    if !should_add_fileformat(eol, cfg!(windows)) {
        return false;
    }
    // SAFETY: Global message I/O buffer is initialized and NUL-terminated for `io_capacity()` bytes.
    let io_buf = unsafe {
        core::slice::from_raw_parts_mut(
            crate::message::host::io_buffer(),
            crate::message::host::io_capacity(),
        )
    };
    append_cstr_bytes(io_buf, fileformat_tag(eol));
    true
}

pub(super) fn count(insert: i32, lines: i32, bytes: i64) {
    // SAFETY: Called on the main thread where `'shortmess'` and the global I/O buffer are initialized.
    let (short_l, io_buf) = unsafe {
        (
            reovim_shortmess(b'l'.into()),
            core::slice::from_raw_parts_mut(
                crate::message::host::io_buffer(),
                crate::message::host::io_capacity(),
            ),
        )
    };
    let summary = format_file_count_summary(insert != 0, short_l, lines, bytes);
    append_cstr_bytes(io_buf, summary.as_bytes());
}

#[cfg(test)]
mod tests {
    use super::{
        append_cstr_bytes, fileformat_tag, format_file_count_summary, should_add_fileformat,
    };

    #[test]
    fn file_count_and_format_helpers_match_vim_messages() {
        assert_eq!(fileformat_tag(0), b"[unix]");
        assert_eq!(fileformat_tag(1), b"[dos]");
        assert_eq!(fileformat_tag(2), b"[mac]");

        assert!(should_add_fileformat(2, false));
        assert!(should_add_fileformat(1, false));
        assert!(!should_add_fileformat(0, false));
        assert!(should_add_fileformat(0, true));

        assert_eq!(format_file_count_summary(true, true, 12, 340), " 12L, 340B");
        assert_eq!(
            format_file_count_summary(false, false, 1, 1),
            "1 line, 1 byte"
        );
        assert_eq!(
            format_file_count_summary(true, false, 3, 42),
            " 3 lines, 42 bytes"
        );

        let mut buf = [0u8; 10];
        buf[..3].copy_from_slice(b"ab\0");
        append_cstr_bytes(&mut buf, b"cdefghijkl");
        assert_eq!(&buf, b"abcdefghi\0");
    }
}
