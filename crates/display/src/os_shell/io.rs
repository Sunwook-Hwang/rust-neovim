//! Shell input from buffer ranges, captured byte streams and line-ending handling.
use crate::{
    decoration::NativeVec,
    event::stream,
    format::output::reovim_vsnprintf_typval,
    message::reovim_msg_schedule_semsg,
    storage::memline,
    value::{Payload, Value, window},
};
use core::{ffi::c_void, ptr};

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
pub(super) fn reovim_read_input(out: &mut NativeVec<u8>) {
    use reovim_state::typed_refs::buf;
    let cur = crate::value::window::host::curbuf_live().expect("live curbuf");
    // SAFETY: `cur` is a live `buf_T` and `out` is a valid `NativeVec<u8>` out-buffer.
    unsafe {
        window::reovim_read_buffer_into(
            cur.as_ptr(),
            cur.read(buf::OP_START).line,
            cur.read(buf::OP_END).line,
            (out as *mut NativeVec<u8>).cast(),
        );
    }
}
fn append(line: &mut [u8], explicit_len: bool) -> i32 {
    use reovim_state::typed_refs::win;
    let len = if explicit_len { line.len() as i32 } else { 0 };
    let mut curwin = crate::value::window::host::curwin_live_mut().expect("live curwin");
    let mut pos = curwin.read(win::CURSOR);
    let before = pos.line;
    pos.line = before + 1;
    curwin.write(win::CURSOR, pos);
    // SAFETY: `line` is valid for `ml_append_current` on the main editor thread.
    unsafe {
        memline::reovim_ml_append_current(before, line.as_mut_ptr(), len, 0);
    }
    pos.line
}
pub(super) fn reovim_write_output(data: &mut [u8], eof: bool) -> usize {
    let size = data.len();
    // SAFETY: `current_buf()` points to a live `buf_T` on the main thread.
    let binary = unsafe {
        let current = crate::value::window::host::current_buf();
        reovim_state::typed_refs::BufferRef::from_raw_unchecked(*current)
            .read(reovim_state::typed_refs::buf::BINARY)
            != 0
    };
    let (lines, mut start) = split_output_lines(data, binary);
    for (line_start, line_len) in lines {
        append(&mut data[line_start..line_start + line_len], true);
    }
    let lnum = if eof && start < size {
        let mut tail = Vec::with_capacity(size - start + 1);
        tail.extend_from_slice(&data[start..size]);
        tail.push(0);
        start = size;
        append(&mut tail, false)
    } else {
        0
    };
    // SAFETY: `current_buf()` points to a live `buf_T` on the main thread, and `reovim_upcall_l6u_flush()` flushes UI output.
    unsafe {
        if eof {
            let current = crate::value::window::host::current_buf();
            reovim_state::typed_refs::BufferRef::from_raw_unchecked(*current)
                .write(reovim_state::typed_refs::buf::NOEOL_LINE, lnum);
        }
        crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
    }
    start
}
pub(super) fn reovim_shell_write_cb(stream: *mut c_void, status: i32, error: *const u8) {
    // SAFETY: Caller passes a valid libuv `stream` pointer and NUL-terminated `error` format string.
    unsafe {
        if status != 0 {
            let mut args = [
                Value {
                    kind: 2,
                    lock: 0,
                    data: Payload {
                        string: UvError(status).name_ptr().cast_mut(),
                    },
                },
                Value {
                    kind: 0,
                    lock: 0,
                    data: Payload { number: 0 },
                },
            ];
            reovim_vsnprintf_typval(
                crate::message::host::io_buffer(),
                crate::message::host::io_capacity(),
                error,
                ptr::null_mut(),
                args.as_mut_ptr(),
            );
            reovim_msg_schedule_semsg();
        }
        stream::reovim_event_stream_stream_may_close(stream);
    }
}

#[cfg(test)]
mod tests {
    use super::split_output_lines;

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
