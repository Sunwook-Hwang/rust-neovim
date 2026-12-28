//! The parts of the messages about reading and writing a file: its name, its format and its size.
use crate::environment::home::shown_buffer_name;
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

pub(crate) fn append_cstr_bytes(dst: &mut [u8], text: &[u8]) {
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
