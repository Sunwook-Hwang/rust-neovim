//! Move bytes between the emulator, terminal buffer and channel.
mod cells;
mod keys;
mod mode;
mod owner;
mod refresh;
mod requests;
use crate::{
    allocation::{AllocationHost, reovim_xrealloc},
    api::helpers::reovim_api_helpers_host,
    decoration::ApiString,
    event::{
        loop_state::{read, write},
        multiqueue::{Event, Queue, reovim_multiqueue_put_event},
    },
    format::output::Builder,
    utf8::{reovim_utf_ptr2char, reovim_utf_ptr2len},
};
use core::{ffi::c_void, ptr, slice};
type Terminal = *mut c_void;
type Writer = unsafe extern "C" fn(*const u8, usize, *mut c_void);

#[repr(C)]
struct Transport {
    vt: usize,
    vts: usize,
    closed: usize,
    suspended: usize,
    buf_handle: usize,
    pending_send: usize,
    stream: usize,
    theme: usize,
    crlf: usize,
    sync_pending: usize,
    start: usize,
    end: usize,
    write_cb: usize,
    data: usize,
    buf_term: usize,
    events: *mut *mut Queue,
    refresh: unsafe extern "C" fn(Terminal),
    bell: u32,
}
unsafe extern "C" {
    static reovim_terminal_transport: Transport;
    static reovim_allocation_host: AllocationHost;
    static mut curbuf: *mut c_void;
    static mut tpf_flags: u32;
    static mut State: i32;
    static mut exiting: bool;
    static mut p_bg: *mut u8;
    fn vterm_input_write(vt: Terminal, bytes: *const u8, len: usize) -> usize;
    fn vterm_screen_flush_damage(screen: Terminal);
    fn vterm_get_size(vt: Terminal, rows: *mut i32, cols: *mut i32);
    fn vterm_keyboard_start_paste(vt: Terminal);
    fn vterm_keyboard_end_paste(vt: Terminal);
    fn vterm_obtain_state(vt: Terminal) -> Terminal;
    fn vterm_state_focus_in(state: Terminal);
    fn vterm_state_focus_out(state: Terminal);
    fn block_autocmds();
    fn unblock_autocmds();
    fn vim_beep(flags: u32);
}
unsafe fn current() -> Terminal {
    unsafe { read(curbuf, reovim_terminal_transport.buf_term) }
}
unsafe fn vt(term: Terminal) -> Terminal {
    unsafe { read(term, reovim_terminal_transport.vt) }
}
unsafe fn append(builder: *mut Builder, data: *const u8, len: usize) {
    if len == 0 {
        return;
    }
    unsafe {
        let end = (*builder).size + len;
        if end > (*builder).capacity {
            let mut capacity = end - 1;
            for shift in [1, 2, 4, 8, 16] {
                capacity |= capacity >> shift;
            }
            (*builder).capacity = capacity + 1;
            (*builder).items = reovim_xrealloc(
                (*builder).items.cast(),
                (*builder).capacity,
                &raw const reovim_allocation_host,
            )
            .cast();
        }
        ptr::copy_nonoverlapping(data, (*builder).items.add((*builder).size), len);
        (*builder).size = end;
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_terminal_send(term: Terminal, data: *const u8, len: usize) {
    unsafe {
        let h = &reovim_terminal_transport;
        if read::<bool>(term, h.closed) {
            return;
        }
        let pending = read::<*mut Builder>(term, h.pending_send);
        if pending.is_null() {
            read::<Writer>(term, h.write_cb)(data, len, read(term, h.data));
        } else {
            append(pending, data, len);
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_term_output_callback(data: *const u8, len: usize, term: Terminal) {
    unsafe {
        reovim_terminal_send(term, data, len);
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_terminal_is_filter_char(c: i32) -> bool {
    let flag = match c {
        8 => 1,
        9 => 2,
        10 | 13 => 0,
        12 => 4,
        27 => 8,
        127 => 16,
        ..=31 => 32,
        128..=159 => 64,
        _ => 0,
    };
    unsafe { tpf_flags & flag != 0 }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_terminal_set_streamed_paste(term: Terminal, streamed: bool) {
    unsafe {
        let field = reovim_terminal_transport.stream;
        if read::<bool>(term, field) != streamed {
            if streamed {
                vterm_keyboard_start_paste(vt(current()))
            } else {
                vterm_keyboard_end_paste(vt(current()))
            }
        }
        write(term, field, streamed);
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_terminal_paste(count: i32, lines: *const ApiString, n: usize) {
    if n == 0 {
        return;
    }
    unsafe {
        let stream = reovim_terminal_transport.stream;
        if !read::<bool>(current(), stream) {
            vterm_keyboard_start_paste(vt(current()));
        }
        let mut buffer = Vec::with_capacity((*lines).size);
        for _ in 0..count {
            for (j, line) in slice::from_raw_parts(lines, n).iter().enumerate() {
                if j != 0 {
                    let eol: &[u8] = if cfg!(windows) { b"\r\n" } else { b"\n" };
                    reovim_terminal_send(current(), eol.as_ptr(), eol.len());
                }
                buffer.clear();
                let mut src = line.data.cast_const();
                while *src != 0 {
                    let len = reovim_utf_ptr2len(src) as usize;
                    if !reovim_terminal_is_filter_char(reovim_utf_ptr2char(src)) {
                        buffer.extend_from_slice(slice::from_raw_parts(src, len));
                    }
                    src = src.add(len);
                }
                reovim_terminal_send(current(), buffer.as_ptr(), buffer.len());
            }
        }
        if !read::<bool>(current(), stream) {
            vterm_keyboard_end_paste(vt(current()));
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_terminal_on_sync_flush(argv: *mut *mut c_void) {
    unsafe {
        if exiting {
            return;
        }
        let h = &reovim_terminal_transport;
        let buf = reovim_api_helpers_host.find_buffer(*argv as isize as i32);
        if !buf.is_null() {
            let term: Terminal = read(buf, h.buf_term);
            if !term.is_null() {
                block_autocmds();
                (h.refresh)(term);
                unblock_autocmds();
            }
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_terminal_receive(term: Terminal, data: *const u8, len: usize) {
    if data.is_null() {
        return;
    }
    unsafe {
        let h = &reovim_terminal_transport;
        if read::<bool>(term, h.crlf) {
            let bytes = slice::from_raw_parts(data, len);
            let mut buf = Vec::with_capacity(len);
            for (i, &byte) in bytes.iter().enumerate() {
                if byte == b'\n' && (i == 0 || bytes[i - 1] != b'\r') {
                    buf.push(b'\r');
                }
                buf.push(byte);
            }
            vterm_input_write(
                vt(term),
                if buf.is_empty() {
                    ptr::null()
                } else {
                    buf.as_ptr()
                },
                buf.len(),
            );
        } else {
            vterm_input_write(vt(term), data, len);
        }
        vterm_screen_flush_damage(read(term, h.vts));
        if read::<bool>(term, h.sync_pending) {
            write(term, h.sync_pending, false);
            let mut height = 0;
            vterm_get_size(vt(term), &raw mut height, ptr::null_mut());
            write(term, h.start, 0i32);
            write(term, h.end, height);
            let mut argv = [ptr::null_mut(); 10];
            argv[0] = read::<i32>(term, h.buf_handle) as isize as *mut c_void;
            reovim_multiqueue_put_event(
                *h.events,
                Event {
                    handler: Some(reovim_terminal_on_sync_flush),
                    argv,
                },
                &raw const reovim_allocation_host,
            );
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_terminal_buf(term: Terminal) -> i32 {
    unsafe { read(term, reovim_terminal_transport.buf_handle) }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_terminal_running(term: Terminal) -> bool {
    unsafe { !read::<bool>(term, reovim_terminal_transport.closed) }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_terminal_suspended(term: Terminal) -> bool {
    unsafe { read(term, reovim_terminal_transport.suspended) }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_terminal_notify_theme(term: Terminal, dark: bool) {
    unsafe {
        if read::<bool>(term, reovim_terminal_transport.theme) {
            let response = if dark { b"\x1b[997;1n" } else { b"\x1b[997;2n" };
            reovim_terminal_send(term, response.as_ptr(), response.len());
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_terminal_focus(term: Terminal, focus: bool) {
    unsafe {
        let state = vterm_obtain_state(vt(term));
        if focus {
            vterm_state_focus_in(state)
        } else {
            vterm_state_focus_out(state)
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_terminal_is_focused(term: Terminal) -> bool {
    unsafe { State & 0x80 != 0 && current() == term }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_term_bell(_: Terminal) -> i32 {
    unsafe {
        vim_beep(reovim_terminal_transport.bell);
    }
    1
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_term_theme(dark: *mut bool, _: Terminal) -> i32 {
    unsafe {
        *dark = *p_bg == b'd';
    }
    1
}
