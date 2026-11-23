//! Shell input from buffer ranges, captured byte streams and line-ending handling.
use crate::{
    allocation::{AllocationHost, reovim_xrealloc},
    decoration::NativeVec,
    event::{stream, stream_host},
    storage::memline,
    ui::{UiHost, reovim_ui_flush},
    value::window,
};
use core::{ffi::c_void, ptr};

#[repr(C)]
struct Fields {
    op_start: usize,
    op_end: usize,
    binary: usize,
    no_eol: usize,
}
unsafe extern "C" {
    static reovim_shell_io: Fields;
    static reovim_allocation_host: AllocationHost;
    static reovim_window_host: window::WindowHost;
    static reovim_memline_host: memline::Host;
    static reovim_ui_host: UiHost;
    static reovim_stream_host: stream_host::Host;
    fn uv_err_name(status: i32) -> *const u8;
    fn msg_schedule_semsg(fmt: *const u8, ...);
}

#[unsafe(no_mangle)]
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
            out.items = reovim_xrealloc(
                out.items.cast(),
                out.capacity,
                &raw const reovim_allocation_host,
            )
            .cast();
        }
        ptr::copy_nonoverlapping(buf, out.items.add(out.size), count);
        out.size = size;
        count
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_read_input(out: *mut NativeVec<u8>) {
    unsafe {
        let win = &reovim_window_host;
        let buf = *win.current_buf;
        let f = &reovim_shell_io;
        window::reovim_read_buffer_into(
            buf,
            buf.byte_add(f.op_start).cast::<i32>().read(),
            buf.byte_add(f.op_end).cast::<i32>().read(),
            out.cast(),
            win,
        );
    }
}
unsafe fn cursor() -> *mut i32 {
    unsafe {
        (*reovim_window_host.current_win)
            .byte_add(reovim_window_host.win_cursor)
            .cast()
    }
}
unsafe fn append(data: *mut u8, len: i32) {
    unsafe {
        let lnum = cursor();
        let before = *lnum;
        *lnum = before + 1;
        memline::reovim_ml_append_current(before, data, len, 0, &raw const reovim_memline_host);
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_write_output(
    data: *mut u8,
    size: usize,
    eof: bool,
) -> usize {
    unsafe {
        if data.is_null() {
            return 0;
        }
        let current = reovim_window_host.current_buf;
        let f = &reovim_shell_io;
        let mut start = 0;
        let mut at = 0;
        while at < size {
            let c = *data.add(at);
            let cr = c == b'\r' && (*current).byte_add(f.binary).cast::<i32>().read() == 0;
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
            (*current).byte_add(f.no_eol).cast::<i32>().write(lnum);
        }
        reovim_ui_flush(&raw const reovim_ui_host);
        start
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_shell_write_cb(
    stream: *mut c_void,
    status: i32,
    error: *const u8,
) {
    unsafe {
        if status != 0 {
            msg_schedule_semsg(error, uv_err_name(status));
        }
        stream::reovim_event_stream_stream_may_close(stream, &raw const reovim_stream_host);
    }
}
