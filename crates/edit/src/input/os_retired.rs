//! Retired `os/input.c`: under REOVIM_RUST_CORE the C file no longer compiles.
//! Its C entry points, file-static state, `reovim_breakcheck_count`, and
//! `reovim_os_input_host` live here.
#![allow(
    dead_code,
    non_upper_case_globals,
    non_snake_case,
    clippy::missing_safety_doc
)]

use crate::event::stream::StreamId;
use core::cell::Cell;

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

thread_local! {
    /// The input of an editor that reads its keys from a descriptor and not from a terminal.
    pub(crate) static STDIN: Cell<Option<StreamId>> = const { Cell::new(None) };
}

pub(super) use crate::event::lifecycle::leave::getout;

use crate::runtime_rs::uv::legacy;

pub(super) fn reovim_os_is_terminal(descriptor: i32) -> bool {
    legacy::guess_handle(descriptor) == UV_TTY
}

pub use super::{
    reovim_fast_breakcheck as fast_breakcheck, reovim_input_blocking as input_blocking,
    reovim_input_start as input_start, reovim_line_breakcheck as line_breakcheck,
    reovim_os_breakcheck as os_breakcheck, reovim_os_char_avail as os_char_avail,
    reovim_os_isatty as os_isatty,
};
