//! Retired `msgpack_rpc/channel.c` (`REOVIM_RUST_CORE`): verified layout offsets,
//! static global addresses, and libuv error constants used by `rpc_channel`.
#![allow(non_upper_case_globals, non_snake_case)]

use crate::event::multiqueue as q;
use crate::startup::globals_retired::{main_loop, resize_events};
use core::ffi::c_void;

/// Verified `Loop`, `Channel`, and `RemoteUI` field offsets and libuv error code.
const LOOP_EVENTS: usize = 1072;
const LOOP_FAST_EVENTS: usize = 1088;
pub(crate) const CHANNEL_ID: usize = 0;
pub(crate) const CHANNEL_RPC: usize = 1760;
pub(crate) const CHANNEL_IS_RPC: usize = 1752;
pub(crate) const CHANNEL_STREAMTYPE: usize = 24;
pub(crate) const CHANNEL_DETACH: usize = 1753;
pub(crate) const CHANNEL_EVENTS: usize = 16;
pub(crate) const CHANNEL_PROC_IN: usize = 112;
pub(crate) const CHANNEL_PROC_OUT: usize = 512;
pub(crate) const CHANNEL_SOCKET: usize = 32;
pub(crate) const CHANNEL_STDIO_IN: usize = 32;
pub(crate) const CHANNEL_STDIO_OUT: usize = 496;
pub(crate) const REMOTE_UI_INCOMPLETE: usize = 177;
pub(crate) const UV_EPIPE: i32 = -32;

#[inline(always)]
pub fn main_loop_ptr() -> *mut c_void {
    (&raw mut main_loop).cast()
}
#[inline(always)]
pub(crate) fn events() -> *mut *mut q::Queue {
    (&raw mut main_loop).wrapping_byte_add(LOOP_EVENTS).cast()
}
#[inline(always)]
pub(crate) fn fast_events() -> *mut *mut q::Queue {
    (&raw mut main_loop)
        .wrapping_byte_add(LOOP_FAST_EVENTS)
        .cast()
}
#[inline(always)]
pub(crate) fn before_blocking() -> *mut *mut q::Queue {
    (&raw mut crate::startup::globals_retired::ch_before_blocking_events).cast::<*mut q::Queue>()
}
#[inline(always)]
pub(crate) fn resize_events_ptr() -> *mut *mut q::Queue {
    (&raw mut resize_events).cast()
}
#[inline(always)]
pub(crate) fn ui_attached() -> *const bool {
    (&raw const crate::startup::globals_retired::ui_client_attached).cast::<bool>()
}
#[inline(always)]
pub(crate) fn ui_channel() -> *const u64 {
    (&raw const crate::startup::globals_retired::ui_client_channel_id).cast::<u64>()
}
#[inline(always)]
pub(crate) fn ui_error_exit() -> *const i32 {
    (&raw const crate::startup::globals_retired::ui_client_error_exit).cast::<i32>()
}
