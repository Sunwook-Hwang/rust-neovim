//! Retired `os/input.c`: under REOVIM_RUST_CORE the C file no longer compiles.
//! Its C entry points, file-static state, `reovim_breakcheck_count`, and
//! `reovim_os_input_host` live here.
#![allow(
    dead_code,
    non_upper_case_globals,
    non_snake_case,
    clippy::missing_safety_doc
)]

use super::{
    MouseClicks, reovim_cursorhold_event, reovim_fast_breakcheck, reovim_input_available,
    reovim_input_blocking, reovim_input_enqueue_raw, reovim_input_read_cb, reovim_input_start,
    reovim_line_breakcheck, reovim_os_breakcheck, reovim_os_char_avail, reovim_os_isatty,
};
use crate::event::multiqueue::Event;
use core::{ffi::c_void, ptr};
use reovim_base::SyncCell;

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

pub(super) static READ_STREAM: SyncCell<ReadStreamStorage> = SyncCell::new(ReadStreamStorage {
    closed: true,
    rest: [0; 463],
});
pub(super) static INPUT_BUFFER: SyncCell<[u8; INPUT_BUFFER_SIZE]> =
    SyncCell::new([0; INPUT_BUFFER_SIZE]);
pub(super) static INPUT_READ_POS: SyncCell<*mut u8> = SyncCell::new(INPUT_BUFFER.get().cast());
pub(super) static INPUT_WRITE_POS: SyncCell<*mut u8> = SyncCell::new(INPUT_BUFFER.get().cast());
pub(super) static INPUT_EOF: SyncCell<bool> = SyncCell::new(false);
pub(super) static BLOCKING: SyncCell<bool> = SyncCell::new(false);
pub(super) static CURSORHOLD_TIME: SyncCell<i32> = SyncCell::new(0);
pub(super) static CURSORHOLD_TB_CHANGE_CNT: SyncCell<i32> = SyncCell::new(0);
pub(super) static MOUSE_CLICKS: SyncCell<MouseClicks> = SyncCell::new(MouseClicks {
    count: 0,
    code: 0,
    grid: 0,
    column: 0,
    row: 0,
    time: 0,
});
pub(super) static EVENT_INDEX: SyncCell<i32> = SyncCell::new(0);

pub static reovim_breakcheck_count: SyncCell<i32> = SyncCell::new(0);

pub(super) use crate::event::lifecycle::leave::getout;

use crate::runtime_rs::uv::legacy;

unsafe extern "C" fn input_read_cb(
    stream: *mut c_void,
    buf: *const u8,
    c: usize,
    data: *mut c_void,
    at_eof: bool,
) -> usize {
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { reovim_input_read_cb(stream, buf, c, data, at_eof) }
}

unsafe extern "C" fn cursorhold_event(argv: *mut *mut c_void) {
    unsafe { reovim_cursorhold_event(argv) }
}

pub(super) unsafe fn reovim_os_stream_start(stream: *mut c_void) {
    unsafe {
        crate::event::rstream::reovim_event_rstream_rstream_start(
            stream,
            Some(input_read_cb),
            ptr::null_mut(),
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
        );
    }
}

pub(super) unsafe fn reovim_os_is_terminal(descriptor: i32) -> bool {
    legacy::guess_handle(descriptor) == UV_TTY
}

pub unsafe extern "C" fn input_start() {
    unsafe { reovim_input_start() }
}

pub unsafe extern "C" fn os_char_avail() -> bool {
    unsafe { reovim_os_char_avail() }
}

pub unsafe extern "C" fn os_breakcheck() {
    unsafe { reovim_os_breakcheck() }
}

pub unsafe extern "C" fn line_breakcheck() {
    unsafe { reovim_line_breakcheck() }
}

pub unsafe extern "C" fn fast_breakcheck() {
    unsafe { reovim_fast_breakcheck() }
}

pub unsafe extern "C" fn os_isatty(fd: i32) -> bool {
    unsafe { reovim_os_isatty(fd) }
}

pub unsafe extern "C" fn input_available() -> usize {
    unsafe { reovim_input_available() }
}

pub unsafe extern "C" fn input_enqueue_raw(data: *const u8, size: usize) {
    unsafe { reovim_input_enqueue_raw(data, size) }
}

pub unsafe extern "C" fn input_blocking() -> bool {
    unsafe { reovim_input_blocking() }
}
