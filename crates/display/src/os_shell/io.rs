//! Shell input from buffer ranges, captured byte streams and line-ending handling.
use crate::{event::stream, message::FormatArg, storage::memline};
use core::ffi::c_void;

use crate::runtime_rs::uv::error::UvError;

/// Splits `data` in place into NUL-terminated lines for buffer insertion, replacing embedded NULs
/// with `\n` and handling `\r`, `\n`, and `\r\n` (respecting `binary` mode for `\r`).
/// Returns `(line_spans, consumed_bytes)` where each span is `(start, len_with_nul)`.
fn split_output_lines(data: &mut [u8], binary: bool) -> (Vec<(usize, usize)>, usize) {
    let mut lines = Vec::new();
    let mut start = 0;
    let mut at = 0;
    while at < data.len() {
        let c = data[at];
        let cr = c == b'\r' && !binary;
        if cr || c == b'\n' {
            let skip = if cr && data.get(at + 1) == Some(&b'\n') {
                2
            } else {
                1
            };
            data[at] = 0;
            lines.push((start, at - start + 1));
            at += skip;
            start = at;
        } else {
            if c == 0 {
                data[at] = b'\n';
            }
            at += 1;
        }
    }
    (lines, start)
}
#[inline]
fn should_append_line_newline(
    line: i32,
    end: i32,
    is_binary: bool,
    fixeol: bool,
    noeol_line: i32,
    line_count: i32,
    eol: bool,
) -> bool {
    line != end || (!is_binary && fixeol) || (line != noeol_line && (line != line_count || eol))
}

#[inline]
fn push_encoded_buffer_line(out: &mut Vec<u8>, input: &[u8], append_nl: bool) {
    out.reserve(input.len() + usize::from(append_nl));
    out.extend(input.iter().map(|&b| if b == b'\n' { 0 } else { b }));
    if append_nl {
        out.push(b'\n');
    }
}

pub(super) fn read_input() -> Vec<u8> {
    use reovim_base::typed_refs::buf;
    let cur = crate::value::window::host::curbuf_live().expect("live curbuf");
    let mut out = Vec::new();
    if cur.has_no_lines() {
        return out;
    }
    let start = cur.read(buf::OP_START).line;
    let end = cur.read(buf::OP_END).line;
    let is_binary = cur.read(buf::BINARY) != 0;
    let fixeol = cur.read(buf::FIXEOL) != 0;
    let noeol_line = cur.read(buf::NOEOL_LINE);
    let line_count = cur.line_count();
    let eol = cur.read(buf::EOL) != 0;
    let mut line = start;
    loop {
        let append_nl =
            should_append_line_newline(line, end, is_binary, fixeol, noeol_line, line_count, eol);
        memline::native::with_buf_line(cur, line, |bytes| {
            if !bytes.is_empty() || append_nl {
                push_encoded_buffer_line(&mut out, bytes, append_nl);
            }
        });
        line = line.wrapping_add(1);
        if line > end {
            break;
        }
    }
    out
}
/// Adds `line`, which ends with its NUL, below the cursor line and moves the cursor to it.
fn append(line: &[u8]) -> i32 {
    use reovim_state::typed_refs::win;
    let mut curwin = crate::value::window::host::curwin_live_mut().expect("live curwin");
    let mut pos = curwin.read(win::CURSOR);
    let before = pos.line;
    pos.line = before + 1;
    curwin.write(win::CURSOR, pos);
    memline::append_current_terminated(before, line);
    pos.line
}
pub(super) fn reovim_write_output(data: &mut [u8], eof: bool) -> usize {
    use reovim_state::typed_refs::buf;
    let size = data.len();
    let binary = crate::value::window::host::curbuf_live()
        .expect("live curbuf")
        .read(buf::BINARY)
        != 0;
    let (lines, mut start) = split_output_lines(data, binary);
    for (line_start, line_len) in lines {
        append(&data[line_start..line_start + line_len]);
    }
    let lnum = if eof && start < size {
        let mut tail = Vec::with_capacity(size - start + 1);
        tail.extend_from_slice(&data[start..size]);
        tail.push(0);
        start = size;
        append(&tail)
    } else {
        0
    };
    if eof {
        crate::value::window::host::curbuf_live_mut()
            .expect("live curbuf")
            .write(buf::NOEOL_LINE, lnum);
    }
    crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
    start
}
pub(super) fn reovim_shell_write_cb(stream: *mut c_void, status: i32) {
    if status != 0 {
        crate::message::schedule_semsg_fmt(
            false,
            c"E5677: Error writing input to shell-command: %s",
            &[FormatArg::Bytes(UvError(status).name().as_bytes())],
        );
    }
    // SAFETY: Caller passes a valid libuv `stream` pointer.
    unsafe { stream::reovim_event_stream_stream_may_close(stream) };
}

#[cfg(test)]
mod tests {
    use super::{push_encoded_buffer_line, should_append_line_newline, split_output_lines};

    #[test]
    fn encode_buffer_line_maps_internal_nl_to_nul_and_appends_optional_newline() {
        let mut out = Vec::new();
        push_encoded_buffer_line(&mut out, b"a\nb", true);
        push_encoded_buffer_line(&mut out, b"end", false);
        assert_eq!(out, b"a\0b\nend");

        assert!(should_append_line_newline(1, 3, true, false, 3, 3, false));
        assert!(should_append_line_newline(3, 3, false, true, 3, 3, false));
        assert!(!should_append_line_newline(3, 3, true, true, 3, 3, false));
        assert!(should_append_line_newline(3, 3, true, false, 0, 3, true));
    }

    #[test]
    fn split_output_lines_handles_lf_crlf_cr_embedded_nul_and_binary() {
        let mut text = b"a\0b\r\nc\rd\ntail".to_vec();
        let (lines, consumed) = split_output_lines(&mut text, false);
        assert_eq!(lines, vec![(0, 4), (5, 2), (7, 2)]);
        assert_eq!(consumed, 9);
        assert_eq!(&text[0..4], b"a\nb\0");
        assert_eq!(&text[5..7], b"c\0");
        assert_eq!(&text[7..9], b"d\0");
        assert_eq!(&text[consumed..], b"tail");

        let mut bin = b"x\ry\n".to_vec();
        let (bin_lines, bin_consumed) = split_output_lines(&mut bin, true);
        assert_eq!(bin_lines, vec![(0, 4)]);
        assert_eq!(bin_consumed, 4);
        assert_eq!(&bin[0..4], b"x\ry\0");
    }
}
