//! Retired `os/input.c`: under REOVIM_RUST_CORE the C file no longer compiles.
//! Its C entry points, file-static state, `reovim_breakcheck_count`, and
//! `reovim_os_input_host` live here.
#![allow(non_upper_case_globals, non_snake_case, clippy::missing_safety_doc)]

use super::{
    MouseClicks, OsHost, reovim_cursorhold_event, reovim_fast_breakcheck, reovim_input_available,
    reovim_input_blocking, reovim_input_enqueue_raw, reovim_input_read_cb, reovim_input_start,
    reovim_line_breakcheck, reovim_os_breakcheck, reovim_os_char_avail, reovim_os_isatty,
};
use crate::event::multiqueue::Event;
use core::{ffi::c_void, ptr};

const READ_BUFFER_SIZE: usize = 0xfff;
const MAX_KEY_CODE_LEN: usize = 6;
const INPUT_BUFFER_SIZE: usize = (READ_BUFFER_SIZE * 4) + MAX_KEY_CODE_LEN;

pub(super) const EVENT_CURSORHOLD: i32 = 37;
pub(super) const EVENT_CURSORHOLDI: i32 = 38;

pub(super) const KE_LEFTMOUSE: i32 = 44;
pub(super) const KE_MIDDLEMOUSE: i32 = 47;
pub(super) const KE_RIGHTMOUSE: i32 = 50;
pub(super) const KE_RIGHTRELEASE: i32 = 52;
pub(super) const KE_MOUSEDOWN: i32 = 75;
pub(super) const KE_MOUSERIGHT: i32 = 78;
pub(super) const KE_X1MOUSE: i32 = 89;
pub(super) const KE_X2MOUSE: i32 = 92;
pub(super) const KE_X2RELEASE: i32 = 94;

pub(super) const MOD_MASK_2CLICK: u8 = 32;
pub(super) const MOD_MASK_3CLICK: u8 = 64;
pub(super) const MOD_MASK_4CLICK: u8 = 96;

pub(super) const K_SPECIAL: u8 = 128;
pub(super) const KS_MODIFIER: u8 = 252;
pub(super) const KS_EXTRA: u8 = 253;
pub(super) const KS_SPECIAL: u8 = 254;
pub(super) const KE_FILLER: u8 = 88;
pub(super) const KE_EVENT: u8 = 102;

const UV_TTY: i32 = 14;

/// Storage matching `RStream` (`sizeof(RStream) == 464`, `alignof(RStream) == 8`,
/// `offsetof(RStream, s.closed) == 0`).
#[repr(C, align(8))]
pub(super) struct ReadStreamStorage {
    closed: bool,
    rest: [u8; 463],
}

const _: () = assert!(core::mem::size_of::<ReadStreamStorage>() == 464);
const _: () = assert!(core::mem::align_of::<ReadStreamStorage>() == 8);
const _: () = assert!(core::mem::offset_of!(ReadStreamStorage, closed) == 0);

pub(super) static mut READ_STREAM: ReadStreamStorage = ReadStreamStorage {
    closed: true,
    rest: [0; 463],
};
pub(super) static mut INPUT_BUFFER: [u8; INPUT_BUFFER_SIZE] = [0; INPUT_BUFFER_SIZE];
pub(super) static mut INPUT_READ_POS: *mut u8 = (&raw mut INPUT_BUFFER).cast();
pub(super) static mut INPUT_WRITE_POS: *mut u8 = (&raw mut INPUT_BUFFER).cast();
pub(super) static mut INPUT_EOF: bool = false;
pub(super) static mut BLOCKING: bool = false;
pub(super) static mut CURSORHOLD_TIME: i32 = 0;
pub(super) static mut CURSORHOLD_TB_CHANGE_CNT: i32 = 0;
pub(super) static mut MOUSE_CLICKS: MouseClicks = MouseClicks {
    count: 0,
    code: 0,
    grid: 0,
    column: 0,
    row: 0,
    time: 0,
};
pub(super) static mut EVENT_INDEX: i32 = 0;

#[unsafe(no_mangle)]
pub static mut reovim_breakcheck_count: i32 = 0;

pub(super) use crate::event::lifecycle::leave::getout;

unsafe extern "C" {
    fn uv_guess_handle(file: i32) -> i32;
}

unsafe extern "C" fn input_read_cb(
    stream: *mut c_void,
    buf: *const u8,
    c: usize,
    data: *mut c_void,
    at_eof: bool,
) -> usize {
    unsafe {
        reovim_input_read_cb(
            stream,
            buf,
            c,
            data,
            at_eof,
            &raw const reovim_os_input_host,
        )
    }
}

unsafe extern "C" fn cursorhold_event(argv: *mut *mut c_void) {
    unsafe { reovim_cursorhold_event(argv, &raw const reovim_os_input_host) }
}

pub(super) unsafe fn reovim_os_stream_start(stream: *mut c_void) {
    unsafe {
        crate::event::rstream::reovim_event_rstream_rstream_start(
            stream,
            Some(input_read_cb),
            ptr::null_mut(),
            &raw const crate::input::edit::reovim_rstream_host,
        )
    }
}

pub(super) unsafe fn reovim_os_queue_hold() {
    unsafe {
        let events = *crate::input::state::state_hf::events();
        crate::event::multiqueue::reovim_multiqueue_put_event(
            events.cast(),
            Event {
                handler: Some(cursorhold_event),
                argv: [ptr::null_mut(); 10],
            },
            crate::allocation::host(),
        );
    }
}

pub(super) unsafe fn reovim_os_is_terminal(descriptor: i32) -> bool {
    unsafe { uv_guess_handle(descriptor) == UV_TTY }
}

#[unsafe(no_mangle)]
pub static reovim_os_input_host: OsHost = 0;

#[unsafe(no_mangle)]
pub unsafe extern "C" fn input_start() {
    unsafe { reovim_input_start(&raw const reovim_os_input_host) }
}

pub unsafe extern "C" fn os_char_avail() -> bool {
    unsafe { reovim_os_char_avail(&raw const reovim_os_input_host) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn os_breakcheck() {
    unsafe { reovim_os_breakcheck(&raw const reovim_os_input_host) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn line_breakcheck() {
    unsafe { reovim_line_breakcheck(&raw const reovim_os_input_host) }
}

pub unsafe extern "C" fn fast_breakcheck() {
    unsafe { reovim_fast_breakcheck(&raw const reovim_os_input_host) }
}

pub unsafe extern "C" fn os_isatty(fd: i32) -> bool {
    unsafe { reovim_os_isatty(fd, &raw const reovim_os_input_host) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn input_available() -> usize {
    unsafe { reovim_input_available(&raw const reovim_os_input_host) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn input_enqueue_raw(data: *const u8, size: usize) {
    unsafe { reovim_input_enqueue_raw(data, size, &raw const reovim_os_input_host) }
}

pub unsafe extern "C" fn input_blocking() -> bool {
    unsafe { reovim_input_blocking(&raw const reovim_os_input_host) }
}
