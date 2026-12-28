//! File read/write progress and localized file summary text.
use super::retired::msg_listdo_overwrite;
use crate::{
    environment::home::shown_buffer_name,
    message::{
        reovim_msg_check_for_delay, reovim_msg_clr_eos, reovim_msg_putchar, reovim_msg_start,
    },
};
use core::ffi::CStr;
use reovim_base::typed_refs::LiveBuffer;

/// The size of a file message with its NUL.
pub(crate) const IOSIZE: usize = 1025;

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

/// The start of a file message: the name of the file in quotes, in a buffer of `IOSIZE` bytes.
pub(crate) fn quoted(
    buffer: Option<LiveBuffer<'_>>,
    name: Option<&CStr>,
    capacity: usize,
) -> [u8; IOSIZE] {
    let mut text = [0; IOSIZE];
    text[0] = b'"';
    let name = shown_buffer_name(buffer, Some(name.unwrap_or(c"-stdin-")), capacity - 4);
    text[1..=name.len()].copy_from_slice(&name);
    append_cstr_bytes(&mut text[..capacity], b"\" ");
    text
}

pub(super) fn message(buf: Option<LiveBuffer<'_>>, name: Option<&CStr>, text: &CStr) {
    let prev = reovim_base::editor_globals::msg_col();
    if reovim_base::editor_globals::msg_silent() != 0 {
        return;
    }
    let mut shown = quoted(buf, name, IOSIZE - 100);
    append_cstr_bytes(&mut shown, text.to_bytes());
    let scroll = reovim_base::editor_globals::msg_scroll();
    if reovim_base::option_values::shortmess(b'O')
        && msg_listdo_overwrite() == 0
        && !reovim_base::editor_globals::exiting()
        && reovim_base::option_values::VERBOSE.get() == 0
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
        crate::message::msg_progress_buf(&mut shown, c"bufwrite", c"running", 0, false, true);
    } else {
        let end = shown.iter().position(|&b| b == 0).unwrap_or(IOSIZE);
        let mut shown = shown[..end].to_vec();
        let start = crate::message::msg_may_trunc_bytes(false, &mut shown);
        crate::message::msg_outtrans_bytes(&shown[start..], 0, false);
    }
    reovim_msg_clr_eos();
    reovim_base::editor_globals::set_msg_scrolled_ign(false);
}

/// `msg_add_fileformat()`: adds a file format to `message` that is not the usual one.
pub(crate) fn format(message: &mut [u8], eol: i32) -> bool {
    if !should_add_fileformat(eol, cfg!(windows)) {
        return false;
    }
    append_cstr_bytes(message, fileformat_tag(eol));
    true
}

/// `msg_add_lines()`: adds the lines and bytes of a file to `message`.
pub(crate) fn count(message: &mut [u8], insert: bool, lines: i32, bytes: i64) {
    let short_l = reovim_base::option_values::shortmess(b'l');
    let summary = format_file_count_summary(insert, short_l, lines, bytes);
    append_cstr_bytes(message, summary.as_bytes());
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
