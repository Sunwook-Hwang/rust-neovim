//! Shell input from buffer ranges, captured byte streams and line-ending handling.
use crate::{
    allocation::xrealloc,
    decoration::NativeVec,
    event::stream,
    format::output::reovim_vsnprintf_typval,
    message::reovim_msg_schedule_semsg,
    storage::memline,
    value::{Payload, Value, window},
};
use core::{ffi::c_void, ptr};

use crate::runtime_rs::uv::error::UvError;

pub(super) unsafe extern "C" fn reovim_system_data_cb(
    buf: *const u8,
    count: usize,
    out: *mut NativeVec<u8>,
) -> usize {
    unsafe {
        if count == 0 {
            return 0;
        }
        let out = &mut *out;
        let size = out.size + count;
        if size > out.capacity {
            // kvec rounds capacity with five shifts, even on 64-bit targets.
            let mut n = size - 1;
            for shift in [1, 2, 4, 8, 16] {
                n |= n >> shift;
            }
            out.capacity = n + 1;
            out.items = xrealloc(out.items.cast(), out.capacity).cast();
        }
        ptr::copy_nonoverlapping(buf, out.items.add(out.size), count);
        out.size = size;
        count
    }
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
    unsafe {
        if data.is_null() {
            return 0;
        }
        let current = crate::value::window::host::current_buf();
        let mut start = 0;
        let mut at = 0;
        while at < size {
            let c = *data.add(at);
            let cr = c == b'\r'
                && reovim_state::typed_refs::BufferRef::from_raw_unchecked(*current)
                    .read(reovim_state::typed_refs::buf::BINARY)
                    == 0;
            if cr || c == b'\n' {
                let skip = if cr && at + 1 < size && *data.add(at + 1) == b'\n' {
                    2
                } else {
                    1
                };
                *data.add(at) = 0;
                append(data.add(start), (at - start + 1) as i32);
                at += skip;
                start = at;
            } else {
                if c == 0 {
                    *data.add(at) = b'\n';
                }
                at += 1;
            }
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
