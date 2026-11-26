//! Shell input from buffer ranges, captured byte streams and line-ending handling.
use crate::{
    allocation::xrealloc,
    decoration::NativeVec,
    decoration_provider::reovim_message_core_host,
    event::stream,
    format::output::reovim_vsnprintf_typval,
    message::reovim_msg_schedule_semsg,
    storage::memline,
    ui::reovim_ui_flush,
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
        let win = &*(&raw const crate::value::window::eval_retired::REOVIM_WINDOW_HOST)
            .cast::<window::WindowHost>();
        let buf = *win.current_buf();
        window::reovim_read_buffer_into(
            buf,
            buf.byte_add(crate::storage::undo::retired::B_OP_START)
                .cast::<i32>()
                .read(),
            buf.byte_add(crate::storage::undo::retired::B_OP_END)
                .cast::<i32>()
                .read(),
            out.cast(),
            win,
        );
    }
}
unsafe fn cursor() -> *mut i32 {
    unsafe {
        let win = &*(&raw const crate::value::window::eval_retired::REOVIM_WINDOW_HOST)
            .cast::<window::WindowHost>();
        (*win.current_win()).byte_add(win.win_cursor()).cast()
    }
}
unsafe fn append(data: *mut u8, len: i32) {
    unsafe {
        let lnum = cursor();
        let before = *lnum;
        *lnum = before + 1;
        memline::reovim_ml_append_current(
            before,
            data,
            len,
            0,
            &raw const crate::storage::memline::native::REOVIM_MEMLINE_HOST.0,
        );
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
        let win = &*(&raw const crate::value::window::eval_retired::REOVIM_WINDOW_HOST)
            .cast::<window::WindowHost>();
        let current = win.current_buf();
        let mut start = 0;
        let mut at = 0;
        while at < size {
            let c = *data.add(at);
            let cr = c == b'\r'
                && (*current)
                    .byte_add(crate::value::window::BUFFER_BINARY)
                    .cast::<i32>()
                    .read()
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
            (*current)
                .byte_add(crate::value::window::BUFFER_NOEOL_LINE)
                .cast::<i32>()
                .write(lnum);
        }
        reovim_ui_flush(&raw const crate::ui::retired::reovim_ui_host);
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
            let msg = &reovim_message_core_host;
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
                msg.io_buffer(),
                msg.io_capacity(),
                error,
                ptr::null_mut(),
                args.as_mut_ptr(),
                msg.formatter(),
            );
            reovim_msg_schedule_semsg(msg);
        }
        stream::reovim_event_stream_stream_may_close(
            stream,
            &raw const crate::event::libuv_proc::retired::reovim_stream_host,
        );
    }
}
