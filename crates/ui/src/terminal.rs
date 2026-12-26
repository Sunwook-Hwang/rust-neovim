//! Move bytes between the emulator, terminal buffer and channel.
pub(crate) mod cells;
mod emulator;
mod keys;
mod mode;
pub(crate) use mode::reovim_terminal_enter;
mod owner;
mod record;
mod refresh;
pub(crate) use refresh::{
    reovim_terminal_init, reovim_terminal_set_state, reovim_terminal_teardown,
};
mod requests;
pub(crate) mod retired;
use crate::cursor::shape_retired::shape_table;
use crate::{
    decoration::ApiString,
    event::multiqueue::{Event, Queue, reovim_multiqueue_put_event},
    ui::vim_beep,
};
use core::{ffi::c_void, ptr, slice};
pub(crate) use reovim_base::vterm;
use std::borrow::Cow;
/// The name of a terminal outside of this module: see [`record`].
type Terminal = *mut c_void;

use crate::startup::globals_retired as globals;
/// `&curbuf`
const CURBUF: *mut *mut c_void = globals::curbuf.get().cast();
/// `&main_loop`
const MAIN_LOOP: *mut [u64; 1] = globals::main_loop.get().cast();
use crate::autocmd::{block_autocmds, unblock_autocmds};
use record::{TermData, current};
/// `vterm_keyboard_start_paste` / `vterm_keyboard_end_paste`.
fn paste_bracket(term: &TermData, start: bool) {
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
    reovim_base::editor_globals::TPF_FLAGS.get()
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

fn reovim_terminal_send(term: &TermData, data: &[u8]) {
    if !term.running() {
        return;
    }
    if let Some(reply) = &*term.pending_send.borrow() {
        reply.borrow_mut().extend_from_slice(data);
        return;
    }
    term.write_to_job(data);
}
pub fn reovim_terminal_set_streamed_paste(term: Terminal, streamed: bool) {
    let Some(term) = record::find(term) else {
        return;
    };
    if term.streamed_paste.get() != streamed
        && let Some(cur) = current()
    {
        paste_bracket(&cur, streamed);
    }
    term.streamed_paste.set(streamed);
}
/// Sends `lines` to the terminal of the current buffer, `count` times. What it writes can run
/// editor code, so each step asks for the current terminal again.
fn paste_lines(count: i32, lines: &[&[u8]]) {
    let Some(first) = lines.first() else {
        return;
    };
    let Some(cur) = current() else {
        return;
    };
    let flags = tpf_flags();
    let eol: &[u8] = if cfg!(windows) { b"\r\n" } else { b"\n" };
    if !cur.streamed_paste.get() {
        paste_bracket(&cur, true);
    }
    let mut buffer = Vec::with_capacity(first.len());
    for _ in 0..count {
        for (j, line) in lines.iter().enumerate() {
            if j != 0
                && let Some(cur) = current()
            {
                reovim_terminal_send(&cur, eol);
            }
            filter_paste_line(line, flags, &mut buffer);
            if let Some(cur) = current() {
                reovim_terminal_send(&cur, &buffer);
            }
        }
    }
    if let Some(cur) = current()
        && !cur.streamed_paste.get()
    {
        paste_bracket(&cur, false);
    }
}
/// The bytes of a C `(pointer, length)` pair, empty for null.
///
/// # Safety
/// A non-null `data` is readable for `len` bytes as long as the result is used.
unsafe fn bytes_of<'a>(data: *const u8, len: usize) -> &'a [u8] {
    if data.is_null() {
        return &[];
    }
    // SAFETY: the caller's contract.
    unsafe { slice::from_raw_parts(data, len) }
}
/// # Safety
/// A non-null `lines` holds `n` strings that live during the call.
pub(crate) unsafe extern "C" fn reovim_terminal_paste(
    count: i32,
    lines: *const ApiString,
    n: usize,
) {
    if lines.is_null() {
        return;
    }
    // SAFETY: the caller's contract.
    let strings = unsafe { slice::from_raw_parts(lines, n) };
    let lines: Vec<&[u8]> = strings
        .iter()
        // SAFETY: as above.
        .map(|line| unsafe { bytes_of(line.data, line.size) })
        .collect();
    paste_lines(count, &lines);
}
/// # Safety
/// A non-null `data` is readable for `len` bytes.
pub(crate) unsafe extern "C" fn reovim_terminal_receive(
    term: Terminal,
    data: *const u8,
    len: usize,
) {
    if data.is_null() {
        return;
    }
    let Some(term) = record::find(term) else {
        return;
    };
    // SAFETY: the caller's contract; the emulator copies what it keeps.
    receive(&term, unsafe { bytes_of(data, len) });
}
fn receive(term: &TermData, bytes: &[u8]) {
    let input = normalize_crlf(bytes, term.force_crlf());
    if !emulator::input(term, &input) {
        return;
    }
    emulator::with(term, |vt, host| vt.screen.flush_damage(host));
    if term.sync_flush_pending.replace(false) {
        let height = emulator::size(term).map_or(0, |(rows, _)| rows);
        term.set_invalid(0, height);
        requests::post(requests::MainWork::SyncFlush(term.buf_handle.get()));
    }
}
pub fn reovim_terminal_buf(term: Terminal) -> i32 {
    record::find(term).map_or(0, |term| term.buf_handle.get())
}
pub fn reovim_terminal_running(term: Terminal) -> bool {
    record::find(term).is_some_and(|term| term.running())
}
pub fn reovim_terminal_suspended(term: Terminal) -> bool {
    record::find(term).is_some_and(|term| term.suspended.get())
}
pub fn reovim_terminal_notify_theme(term: Terminal, dark: bool) {
    if let Some(term) = record::find(term)
        && term.theme_updates.get()
    {
        reovim_terminal_send(&term, theme_response(dark));
    }
}
fn reovim_terminal_focus(term: &TermData, focus: bool) {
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
fn in_terminal_mode() -> bool {
    reovim_base::live_state::mode_state() & 0x80 != 0
}
/// Whether the terminal of the current buffer is `term` and gets the keys.
fn reovim_terminal_is_focused(term: &TermData) -> bool {
    in_terminal_mode()
        && crate::value::window::host::curbuf_live().is_some_and(|buffer| {
            buffer.read(reovim_base::typed_refs::buf::TERMINAL) == term.handle()
        })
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
