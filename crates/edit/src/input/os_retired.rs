//! Retired `os/input.c`: under REOVIM_RUST_CORE the C file no longer compiles.
//! Its C entry points, file-static state, `reovim_breakcheck_count`, and
//! `reovim_os_input_host` live here.
#![allow(
    dead_code,
    non_upper_case_globals,
    non_snake_case,
    clippy::missing_safety_doc
)]

use super::{reovim_cursorhold_event, reovim_input_read_cb};
use crate::event::multiqueue::Event;
use core::{cell::UnsafeCell, ffi::c_void, ptr};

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

impl ReadStreamStorage {
    pub(super) const fn closed_default() -> Self {
        Self {
            closed: true,
            rest: [0; 463],
        }
    }
}

// Thread-local `RStream` storage (0 `SyncCell`s in `os_retired.rs`).
thread_local! {
    static OS_READ_STREAM: UnsafeCell<ReadStreamStorage> =
        const { UnsafeCell::new(ReadStreamStorage::closed_default()) };
}

#[inline]
pub(super) fn read_stream_ptr() -> *mut c_void {
    OS_READ_STREAM.with(|cell| cell.get().cast())
}

#[inline]
pub(super) fn read_stream_closed_ptr() -> *const bool {
    OS_READ_STREAM.with(|cell| cell.get().cast_const().cast())
}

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
    // SAFETY: Caller upholds the multiqueue event callback contract.
    unsafe { reovim_cursorhold_event(argv) }
}

pub(super) fn reovim_os_stream_start() {
    // SAFETY: Single-threaded editor runtime; global stdin `RStream` was initialized by `stream_initialize`.
    unsafe {
        crate::event::rstream::reovim_event_rstream_rstream_start(
            crate::input::os::os_hf::stream(),
            Some(input_read_cb),
            ptr::null_mut(),
        )
    }
}

pub(super) fn reovim_os_queue_hold() {
    // SAFETY: Single-threaded editor runtime; `main_loop.events` multiqueue is live.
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

pub(super) fn reovim_os_is_terminal(descriptor: i32) -> bool {
    legacy::guess_handle(descriptor) == UV_TTY
}

pub use super::{
    reovim_fast_breakcheck as fast_breakcheck, reovim_input_blocking as input_blocking,
    reovim_input_start as input_start, reovim_line_breakcheck as line_breakcheck,
    reovim_os_breakcheck as os_breakcheck, reovim_os_char_avail as os_char_avail,
    reovim_os_isatty as os_isatty,
};

#[cfg(test)]
mod tests {
    use super::{ReadStreamStorage, read_stream_closed_ptr, read_stream_ptr};

    #[test]
    fn read_stream_storage_defaults_closed_and_stable_address() {
        let storage = ReadStreamStorage::closed_default();
        assert!(storage.closed);
        assert!(storage.rest.iter().all(|&b| b == 0));
        let p = read_stream_ptr();
        assert!(!p.is_null());
        assert_eq!(p.cast_const(), read_stream_closed_ptr().cast());
    }
}
