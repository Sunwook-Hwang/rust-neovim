//! Thin facade for `crate::event::rpc_channel::*` forwarding to `reovim-events`
//! via `crate::upcalls_events`. Implementation lives in `crates/events/src/event/rpc_channel*.rs`.
#![allow(
    clippy::missing_safety_doc,
    clippy::too_many_arguments,
    non_upper_case_globals
)]

use super::{unpacker, wstream};
use crate::script::api_object::{ApiArray as Array, ApiDict as Dict};
use crate::upcalls_events as ue;
use core::ffi::c_void;

#[repr(C)]
pub struct Frames {
    pub size: usize,
    pub capacity: usize,
    pub items: *mut *mut c_void,
}

#[repr(C)]
pub struct State {
    pub closed: bool,
    pub unpacker: *mut unpacker::Unpacker,
    pub ui: *mut c_void,
    pub next_request: u32,
    pub frames: Frames,
    pub info: Dict,
    pub client: i32,
}

pub unsafe fn reovim_rpc_channel_rpc_send_event(id: u64, name: *const u8, args: Array) -> bool {
    // SAFETY: Caller obeys Neovim `rpc_send_event` C ABI.
    unsafe { ue::reovim_upcall_ev_rpc_send_event(id, name, args) }
}

pub unsafe fn reovim_rpc_channel_rpc_write_raw(id: u64, buffer: *mut wstream::Buffer) -> bool {
    // SAFETY: Caller transfers owned `WBuffer`.
    unsafe { ue::reovim_upcall_ev_rpc_write_raw(id, buffer) }
}

pub unsafe fn reovim_rpc_channel_rpc_set_client_info(id: u64, info: Dict) {
    // SAFETY: Caller obeys Neovim `rpc_set_client_info` C ABI.
    unsafe { ue::reovim_upcall_ev_rpc_set_client_info(id, info) }
}

pub mod retired {
    pub use crate::upcalls_events::{
        reovim_upcall_ev_rpc_free_all_mem as rpc_free_all_mem,
        reovim_upcall_ev_rpc_get_client_info as get_client_info,
        reovim_upcall_ev_rpc_send_call as rpc_send_call,
        reovim_upcall_ev_rpc_send_event as rpc_send_event,
    };
}
