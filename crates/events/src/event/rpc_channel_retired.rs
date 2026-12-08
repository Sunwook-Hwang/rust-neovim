//! Retired `msgpack_rpc/channel.c` (`REOVIM_RUST_CORE`): verified layout offsets,
//! static global addresses, and libuv error constants used by `rpc_channel`.
#![allow(non_upper_case_globals, non_snake_case)]

use crate::event::multiqueue as q;
use crate::startup::globals_retired::{main_loop, resize_events};
use core::ffi::c_void;

/// Verified `Loop` and `RemoteUI` field offsets and libuv error code.
const LOOP_EVENTS: usize = 1072;
const LOOP_FAST_EVENTS: usize = 1088;
pub(crate) const REMOTE_UI_INCOMPLETE: usize = 177;
pub(crate) const UV_EPIPE: i32 = -32;

#[inline(always)]
pub fn main_loop_ptr() -> *mut c_void {
    main_loop.get().cast()
}
#[inline(always)]
pub(crate) fn events() -> *mut *mut q::Queue {
    main_loop.get().wrapping_byte_add(LOOP_EVENTS).cast()
}
#[inline(always)]
pub(crate) fn fast_events() -> *mut *mut q::Queue {
    main_loop.get().wrapping_byte_add(LOOP_FAST_EVENTS).cast()
}
#[inline(always)]
pub(crate) fn before_blocking() -> *mut *mut q::Queue {
    crate::startup::globals_retired::ch_before_blocking_events
        .get()
        .cast::<*mut q::Queue>()
}
#[inline(always)]
pub(crate) fn resize_events_ptr() -> *mut *mut q::Queue {
    resize_events.get().cast()
}
#[inline(always)]
pub(crate) fn ui_channel() -> *const u64 {
    crate::startup::globals_retired::ui_client_channel_id
        .get()
        .cast_const()
        .cast::<u64>()
}
