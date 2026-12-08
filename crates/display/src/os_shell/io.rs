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
pub(super) unsafe extern "C" fn reovim_read_input(out: *mut NativeVec<u8>) {
    unsafe {
        let buf = *crate::value::window::host::current_buf();
        window::reovim_read_buffer_into(
            buf,
            buf.byte_add(crate::storage::undo::retired::B_OP_START)
                .cast::<i32>()
                .read(),
            buf.byte_add(crate::storage::undo::retired::B_OP_END)
                .cast::<i32>()
                .read(),
            out.cast(),
        );
    }
}
unsafe fn cursor() -> *mut i32 {
    // SAFETY: `current_win()` points to a live `win_T` and `Position::line` is its first `i32` field.
    unsafe {
        reovim_state::typed_refs::WindowRef::from_raw_unchecked(
            *crate::value::window::host::current_win(),
        )
        .field(reovim_state::typed_refs::win::CURSOR)
        .cast()
    }
}
unsafe fn append(data: *mut u8, len: i32) {
    unsafe {
        let lnum = cursor();
        let before = *lnum;
        *lnum = before + 1;
        memline::reovim_ml_append_current(before, data, len, 0);
    }
}
pub(super) unsafe extern "C" fn reovim_write_output(
    data: *mut u8,
    size: usize,
    eof: bool,
) -> usize {
    // SAFETY: Caller provides `data` writable for `size` bytes (or null) on the main thread.
    unsafe {
        if data.is_null() {
            return 0;
        }
        let current = crate::value::window::host::current_buf();
        let binary = reovim_state::typed_refs::BufferRef::from_raw_unchecked(*current)
            .read(reovim_state::typed_refs::buf::BINARY)
            != 0;
        let (lines, mut start) =
            split_output_lines(core::slice::from_raw_parts_mut(data, size), binary);
        for (line_start, line_len) in lines {
            append(data.add(line_start), line_len as i32);
        }
        if eof {
            let lnum = if start < size {
                append(data.add(start), 0);
                start = size;
                *cursor()
            } else {
                0
            };
            reovim_state::typed_refs::BufferRef::from_raw_unchecked(*current)
                .write(reovim_state::typed_refs::buf::NOEOL_LINE, lnum);
        }
        crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
        start
    }
}
pub(super) unsafe extern "C" fn reovim_shell_write_cb(
    stream: *mut c_void,
    status: i32,
    error: *const u8,
) {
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
