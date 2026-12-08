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
    decoration::ApiString,
    event::{
        loop_state::{read, write},
        multiqueue::{Event, Queue, reovim_multiqueue_put_event},
    },
    ui::vim_beep,
};
use core::{ffi::c_void, ptr, slice};
pub(crate) use reovim_base::vterm;
use std::borrow::Cow;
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
fn current() -> Terminal {
    crate::value::window::host::curbuf_live().map_or(ptr::null_mut(), |b| {
        b.read(reovim_base::typed_refs::buf::TERMINAL)
    })
}
/// `vterm_keyboard_start_paste` / `vterm_keyboard_end_paste`.
unsafe fn paste_bracket(term: Terminal, start: bool) {
    // SAFETY: `term` is a live `TermData` handle on the main thread.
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
const fn filter_char_flag(c: i32) -> u32 {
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

const fn is_filter_char(c: i32, flags: u32) -> bool {
    filter_char_flag(c) & flags != 0
}

fn tpf_flags() -> u32 {
    // SAFETY: `tpf_flags` is a main-thread-owned `SyncCell<u32>` global; reading through
    // `.get()` produces a valid aligned pointer to its `u32` value.
    unsafe {
        *crate::startup::globals_retired::tpf_flags
            .get()
            .cast::<u32>()
    }
}

fn filter_paste_line(bytes: &[u8], flags: u32, out: &mut Vec<u8>) {
    out.clear();
    let mut rest = bytes.split(|&b| b == 0).next().unwrap_or(&[]);
    while !rest.is_empty() {
        let (len, ch) = crate::utf8::decode_with_length_slice(rest);
        if !is_filter_char(ch, flags) {
            out.extend_from_slice(&rest[..len]);
        }
        rest = &rest[len..];
    }
}

fn normalize_crlf(bytes: &[u8], force_crlf: bool) -> Cow<'_, [u8]> {
    if !force_crlf || !bytes.contains(&b'\n') {
        return Cow::Borrowed(bytes);
    }
    let mut buf = Vec::with_capacity(bytes.len());
    for (i, &byte) in bytes.iter().enumerate() {
        if byte == b'\n' && (i == 0 || bytes[i - 1] != b'\r') {
            buf.push(b'\r');
        }
        buf.push(byte);
    }
    Cow::Owned(buf)
}

const fn theme_response(dark: bool) -> &'static [u8] {
    if dark { b"\x1b[997;1n" } else { b"\x1b[997;2n" }
}

unsafe extern "C" fn reovim_terminal_send(term: Terminal, data: *const u8, len: usize) {
    // SAFETY: `term` is a live `TermData` handle on the main thread; when `len > 0`, `data` is
    // valid for `len` bytes.
    unsafe {
        let h = retired::transport();
        if read::<bool>(term, h.closed) {
            return;
        }
        let pending = read::<*mut Vec<u8>>(term, h.pending_send);
        if pending.is_null() {
            read::<Writer>(term, h.write_cb)(data, len, read(term, h.data));
        } else if len != 0 && !data.is_null() {
            (&mut *pending).extend_from_slice(slice::from_raw_parts(data, len));
        }
    }
}
pub unsafe extern "C" fn reovim_terminal_set_streamed_paste(term: Terminal, streamed: bool) {
    // SAFETY: `term` is a live `TermData` handle on the main thread.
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
    if n == 0 || lines.is_null() || current().is_null() {
        return;
    }
    let flags = tpf_flags();
    let eol: &[u8] = if cfg!(windows) { b"\r\n" } else { b"\n" };
    // SAFETY: `lines` points to `n` valid `ApiString` entries on the main thread, and `current()`
    // returns a live `TermData` handle.
    unsafe {
        let stream = retired::transport().stream;
        if !read::<bool>(current(), stream) {
            paste_bracket(current(), true);
        }
        let raw_lines = slice::from_raw_parts(lines, n);
        let mut buffer = Vec::with_capacity(raw_lines[0].size);
        for _ in 0..count {
            for (j, line) in raw_lines.iter().enumerate() {
                if j != 0 {
                    reovim_terminal_send(current(), eol.as_ptr(), eol.len());
                }
                let bytes = if line.data.is_null() || line.size == 0 {
                    &[]
                } else {
                    slice::from_raw_parts(line.data.cast_const(), line.size)
                };
                filter_paste_line(bytes, flags, &mut buffer);
                reovim_terminal_send(current(), buffer.as_ptr(), buffer.len());
            }
        }
        if !read::<bool>(current(), stream) {
            paste_bracket(current(), false);
        }
    }
}
unsafe extern "C" fn reovim_terminal_on_sync_flush(argv: *mut *mut c_void) {
    if argv.is_null() {
        return;
    }
    // SAFETY: `EXITING` is a main-thread global `bool`, `argv[0]` encodes a buffer handle, and
    // `find_buffer` / `LiveBuffer::from_raw` / `h.refresh` run on the main thread.
    unsafe {
        if *EXITING {
            return;
        }
        let h = retired::transport();
        let buf_handle = *argv as isize as i32;
        if let Some(buf) = reovim_base::typed_refs::LiveBuffer::from_raw(
            crate::api::helpers::find_buffer(buf_handle),
        ) {
            let term: Terminal = buf.read(reovim_base::typed_refs::buf::TERMINAL);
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
    // SAFETY: `term` is a live `TermData` handle on the main thread, `data` is valid for `len`
    // bytes when `len > 0`, and `h.events` points to the main-loop event queue.
    unsafe {
        let h = retired::transport();
        let raw = if len == 0 {
            &[]
        } else {
            slice::from_raw_parts(data, len)
        };
        let input = normalize_crlf(raw, read::<bool>(term, h.crlf));
        if !emulator::input(term, &input) {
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
    // SAFETY: `term` is a live `TermData` handle on the main thread.
    unsafe { read(term, retired::transport().buf_handle) }
}
pub unsafe extern "C" fn reovim_terminal_running(term: Terminal) -> bool {
    // SAFETY: `term` is a live `TermData` handle on the main thread.
    unsafe { !read::<bool>(term, retired::transport().closed) }
}
pub unsafe extern "C" fn reovim_terminal_suspended(term: Terminal) -> bool {
    // SAFETY: `term` is a live `TermData` handle on the main thread.
    unsafe { read(term, retired::transport().suspended) }
}
pub unsafe extern "C" fn reovim_terminal_notify_theme(term: Terminal, dark: bool) {
    // SAFETY: `term` is a live `TermData` handle on the main thread.
    unsafe {
        if read::<bool>(term, retired::transport().theme) {
            let response = theme_response(dark);
            reovim_terminal_send(term, response.as_ptr(), response.len());
        }
    }
}
unsafe extern "C" fn reovim_terminal_focus(term: Terminal, focus: bool) {
    // SAFETY: `term` is a live `TermData` handle on the main thread.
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
    // SAFETY: `STATE` is a main-thread-owned global `i32` state bitmask.
    let in_terminal_mode = unsafe { *STATE & 0x80 != 0 };
    in_terminal_mode && current() == term
}
unsafe extern "C" fn reovim_term_bell(_: Terminal) -> i32 {
    vim_beep(retired::transport().bell);
    1
}
unsafe extern "C" fn reovim_term_theme(dark: *mut bool, _: Terminal) -> i32 {
    if !dark.is_null() {
        // SAFETY: `p_bg` is a main-thread global `*mut u8` option pointer (null or NUL-terminated),
        // and `dark` is a non-null writable `bool` out-pointer.
        unsafe {
            let p_bg_ptr = *crate::startup::globals_retired::p_bg
                .get()
                .cast::<*mut u8>();
            *dark = !p_bg_ptr.is_null() && *p_bg_ptr == b'd';
        }
    }
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_char_flags_match_control_table() {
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

    #[test]
    fn filter_paste_line_strips_masked_controls_and_preserves_utf8() {
        let mut out = Vec::new();
        // Filter ESC (8) and C0 controls (32), keep TAB (2) and printable/UTF-8.
        let flags = 8 | 32;
        filter_paste_line(b"a\x1bb\x07\t\xed\x95\x9c!\0ignored", flags, &mut out);
        assert_eq!(out, b"ab\t\xed\x95\x9c!");

        // C1 control U+0085 (UTF-8: C2 85) is filtered when flag 64 is set.
        filter_paste_line(b"x\xc2\x85y", 64, &mut out);
        assert_eq!(out, b"xy");
    }

    #[test]
    fn normalize_crlf_expands_only_bare_newlines() {
        assert!(matches!(
            normalize_crlf(b"hello\nworld", false),
            Cow::Borrowed(s) if s == b"hello\nworld"
        ));
        assert!(matches!(
            normalize_crlf(b"no newlines", true),
            Cow::Borrowed(s) if s == b"no newlines"
        ));
        assert_eq!(
            normalize_crlf(b"\na\r\nb\nc\n", true).as_ref(),
            b"\r\na\r\nb\r\nc\r\n"
        );
    }

    #[test]
    fn theme_response_formats_dark_and_light() {
        assert_eq!(theme_response(true), b"\x1b[997;1n");
        assert_eq!(theme_response(false), b"\x1b[997;2n");
    }
}
