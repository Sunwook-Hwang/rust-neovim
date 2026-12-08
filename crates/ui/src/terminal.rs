//! Move bytes between the emulator, terminal buffer and channel.
pub(crate) mod cells;
mod emulator;
mod keys;
mod mode;
pub(crate) use mode::reovim_terminal_enter;
mod owner;
mod refresh;
pub(crate) use refresh::{
    reovim_terminal_init, reovim_terminal_set_state, reovim_terminal_teardown,
};
mod requests;
pub(crate) mod retired;
use crate::cursor::shape_retired::shape_table;
use crate::{
    allocation::xrealloc,
    decoration::ApiString,
    event::{
        loop_state::{read, write},
        multiqueue::{Event, Queue, reovim_multiqueue_put_event},
    },
    format::output::Builder,
    ui::vim_beep,
    utf8::{reovim_utf_ptr2char, reovim_utf_ptr2len},
};
use core::{ffi::c_void, ptr, slice};
pub(crate) use reovim_base::vterm;
type Terminal = *mut c_void;
type Writer = unsafe extern "C" fn(*const u8, usize, *mut c_void);

#[repr(C)]
pub(super) struct Transport {
    pub(super) vt: usize,
    pub(super) closed: usize,
    pub(super) suspended: usize,
    pub(super) buf_handle: usize,
    pub(super) pending_send: usize,
    pub(super) stream: usize,
    pub(super) theme: usize,
    pub(super) crlf: usize,
    pub(super) sync_pending: usize,
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) write_cb: usize,
    pub(super) data: usize,
    pub(super) buf_term: usize,
    pub(super) events: *mut *mut Queue,
    pub(super) refresh: unsafe extern "C" fn(Terminal),
    pub(super) bell: u32,
}
use crate::input::buffer::retired::getcmdkeycmd;
use crate::startup::globals_retired as globals;
#[cfg(feature = "exitfree")]
use crate::startup::shutdown::exitfree::entered_free_all_mem;
/// `&curbuf`
const CURBUF: *mut *mut c_void = globals::curbuf.get().cast();
/// `&State`
const STATE: *mut i32 = globals::State.get().cast();
/// `&exiting`
const EXITING: *const bool = globals::exiting.get().cast_const().cast();
/// `&main_loop`
const MAIN_LOOP: *mut [u64; 1] = globals::main_loop.get().cast();
use crate::autocmd::{block_autocmds, unblock_autocmds};
unsafe fn current() -> Terminal {
    unsafe { read(*CURBUF, retired::transport().buf_term) }
}
/// `vterm_keyboard_start_paste` / `vterm_keyboard_end_paste`.
unsafe fn paste_bracket(term: Terminal, start: bool) {
    unsafe {
        emulator::with(term, |vt, host| {
            vt.with_dispatch(host, |st, d| {
                if start {
                    st.keyboard_start_paste(d);
                } else {
                    st.keyboard_end_paste(d);
                }
            });
        });
    }
}
fn next_builder_capacity(required: usize) -> usize {
    required.next_power_of_two()
}

fn filter_char_flag(c: i32) -> u32 {
    match c {
        8 => 1,
        9 => 2,
        10 | 13 => 0,
        12 => 4,
        27 => 8,
        127 => 16,
        ..=31 => 32,
        128..=159 => 64,
        _ => 0,
    }
}

unsafe fn append(builder: *mut Builder, data: *const u8, len: usize) {
    if len == 0 {
        return;
    }
    // SAFETY: `builder` is a valid `Builder` and `data` is readable for `len` bytes.
    unsafe {
        let end = (*builder).size + len;
        if end > (*builder).capacity {
            (*builder).capacity = next_builder_capacity(end);
            (*builder).items = xrealloc((*builder).items.cast(), (*builder).capacity).cast();
        }
        ptr::copy_nonoverlapping(data, (*builder).items.add((*builder).size), len);
        (*builder).size = end;
    }
}
unsafe extern "C" fn reovim_terminal_send(term: Terminal, data: *const u8, len: usize) {
    unsafe {
        let h = retired::transport();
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
unsafe extern "C" fn reovim_terminal_is_filter_char(c: i32) -> bool {
    let flag = filter_char_flag(c);
    // SAFETY: `tpf_flags` is a main-thread-owned `SyncCell<u32>` global; reading through
    // `.get()` produces a valid aligned pointer to its `u32` value.
    unsafe {
        *crate::startup::globals_retired::tpf_flags
            .get()
            .cast::<u32>()
            & flag
            != 0
    }
}
pub unsafe extern "C" fn reovim_terminal_set_streamed_paste(term: Terminal, streamed: bool) {
    unsafe {
        let field = retired::transport().stream;
        if read::<bool>(term, field) != streamed {
            paste_bracket(current(), streamed);
        }
        write(term, field, streamed);
    }
}
pub(crate) unsafe extern "C" fn reovim_terminal_paste(
    count: i32,
    lines: *const ApiString,
    n: usize,
) {
    if n == 0 {
        return;
    }
    unsafe {
        let stream = retired::transport().stream;
        if !read::<bool>(current(), stream) {
            paste_bracket(current(), true);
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
            paste_bracket(current(), false);
        }
    }
}
unsafe extern "C" fn reovim_terminal_on_sync_flush(argv: *mut *mut c_void) {
    unsafe {
        if *EXITING {
            return;
        }
        let h = retired::transport();
        let buf = crate::api::helpers::find_buffer(*argv as isize as i32);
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
pub(crate) unsafe extern "C" fn reovim_terminal_receive(
    term: Terminal,
    data: *const u8,
    len: usize,
) {
    if data.is_null() {
        return;
    }
    unsafe {
        let h = retired::transport();
        if read::<bool>(term, h.crlf) {
            let bytes = slice::from_raw_parts(data, len);
            let mut buf = Vec::with_capacity(len);
            for (i, &byte) in bytes.iter().enumerate() {
                if byte == b'\n' && (i == 0 || bytes[i - 1] != b'\r') {
                    buf.push(b'\r');
                }
                buf.push(byte);
            }
            if !emulator::input(term, &buf) {
                return;
            }
        } else if !emulator::input(term, slice::from_raw_parts(data, len)) {
            return;
        }
        emulator::with(term, |vt, host| vt.screen.flush_damage(host));
        if read::<bool>(term, h.sync_pending) {
            write(term, h.sync_pending, false);
            let height = emulator::size(term).map_or(0, |(rows, _)| rows);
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
            );
        }
    }
}
pub unsafe extern "C" fn reovim_terminal_buf(term: Terminal) -> i32 {
    unsafe { read(term, retired::transport().buf_handle) }
}
pub unsafe extern "C" fn reovim_terminal_running(term: Terminal) -> bool {
    unsafe { !read::<bool>(term, retired::transport().closed) }
}
pub unsafe extern "C" fn reovim_terminal_suspended(term: Terminal) -> bool {
    unsafe { read(term, retired::transport().suspended) }
}
pub unsafe extern "C" fn reovim_terminal_notify_theme(term: Terminal, dark: bool) {
    unsafe {
        if read::<bool>(term, retired::transport().theme) {
            let response = if dark { b"\x1b[997;1n" } else { b"\x1b[997;2n" };
            reovim_terminal_send(term, response.as_ptr(), response.len());
        }
    }
}
unsafe extern "C" fn reovim_terminal_focus(term: Terminal, focus: bool) {
    unsafe {
        emulator::with(term, |vt, host| {
            vt.with_dispatch(host, |st, d| {
                if focus {
                    st.focus_in(d);
                } else {
                    st.focus_out(d);
                }
            });
        });
    }
}
unsafe extern "C" fn reovim_terminal_is_focused(term: Terminal) -> bool {
    unsafe { *STATE & 0x80 != 0 && current() == term }
}
unsafe extern "C" fn reovim_term_bell(_: Terminal) -> i32 {
    unsafe {
        vim_beep(retired::transport().bell);
    }
    1
}
unsafe extern "C" fn reovim_term_theme(dark: *mut bool, _: Terminal) -> i32 {
    unsafe {
        *dark = **crate::startup::globals_retired::p_bg
            .get()
            .cast::<*mut u8>()
            == b'd';
    }
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builder_capacity_and_filter_char_flags() {
        assert_eq!(next_builder_capacity(1), 1);
        assert_eq!(next_builder_capacity(2), 2);
        assert_eq!(next_builder_capacity(3), 4);
        assert_eq!(next_builder_capacity(9), 16);

        assert_eq!(filter_char_flag(8), 1);
        assert_eq!(filter_char_flag(9), 2);
        assert_eq!(filter_char_flag(10), 0);
        assert_eq!(filter_char_flag(13), 0);
        assert_eq!(filter_char_flag(12), 4);
        assert_eq!(filter_char_flag(27), 8);
        assert_eq!(filter_char_flag(127), 16);
        assert_eq!(filter_char_flag(0), 32);
        assert_eq!(filter_char_flag(31), 32);
        assert_eq!(filter_char_flag(128), 64);
        assert_eq!(filter_char_flag(159), 64);
        assert_eq!(filter_char_flag(b'a' as i32), 0);
    }
}
