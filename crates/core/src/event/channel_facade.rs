//! Thin facade for `crate::event::channel::*` forwarding to `reovim-events`
//! via `crate::upcalls_events`. Implementation lives in `crates/events/src/event/channel*.rs`.
#![allow(
    clippy::missing_safety_doc,
    clippy::too_many_arguments,
    non_upper_case_globals
)]

use crate::upcalls_events as ue;
use core::ffi::c_void;

pub const ID: usize = 0;
pub const INTERNAL_CB: usize = 32;
pub const INTERNAL_CLOSED: usize = 36;
pub const DETACH: usize = 1753;
pub const RPC_OFFSET: usize = 1760;
pub const TERM: usize = 1848;
pub const NO_REF: i32 = -2;

#[repr(C)]
pub struct TerminalOptions {
    pub data: *mut c_void,
    pub width: u16,
    pub height: u16,
    pub pause: unsafe extern "C" fn(bool, *mut c_void),
    pub write: unsafe extern "C" fn(*const u8, usize, *mut c_void),
    pub resize: unsafe extern "C" fn(u16, u16, *mut c_void),
    pub resume: unsafe extern "C" fn(*mut c_void),
    pub close: unsafe extern "C" fn(*mut c_void),
    pub force_crlf: bool,
}

pub use ue::{
    reovim_upcall_ev_ch_all_info_native as reovim_channel_all_info_native,
    reovim_upcall_ev_ch_all_info_native as reovim_channel_channel_all_info,
    reovim_upcall_ev_ch_alloc as reovim_channel_channel_alloc,
    reovim_upcall_ev_ch_close_native as reovim_channel_close_native,
    reovim_upcall_ev_ch_connect_raw as reovim_channel_channel_connect,
    reovim_upcall_ev_ch_create_event_native as reovim_channel_create_event_native,
    reovim_upcall_ev_ch_decref_native as reovim_channel_channel_decref,
    reovim_upcall_ev_ch_decref_native as reovim_channel_decref_native,
    reovim_upcall_ev_ch_find_native as find,
    reovim_upcall_ev_ch_find_native as reovim_channel_find_native,
    reovim_upcall_ev_ch_for_each_native as for_each,
    reovim_upcall_ev_ch_from_connection_native as reovim_channel_from_connection_native,
    reovim_upcall_ev_ch_from_stdio_native as reovim_channel_from_stdio_native,
    reovim_upcall_ev_ch_incref_native as reovim_channel_channel_incref,
    reovim_upcall_ev_ch_incref_native as reovim_channel_incref_native,
    reovim_upcall_ev_ch_info_native as reovim_channel_channel_info,
    reovim_upcall_ev_ch_info_native as reovim_channel_info_native,
    reovim_upcall_ev_ch_init as reovim_channel_channel_init,
    reovim_upcall_ev_ch_job_running_native as reovim_channel_job_running_native,
    reovim_upcall_ev_ch_job_start_native as reovim_channel_job_start_native,
    reovim_upcall_ev_ch_reader_free_native as reovim_channel_reader_free_native,
    reovim_upcall_ev_ch_send_native as reovim_channel_channel_send,
    reovim_upcall_ev_ch_send_native as reovim_channel_send_native,
    reovim_upcall_ev_ch_teardown as reovim_channel_channel_teardown,
    reovim_upcall_ev_ch_terminal_alloc_native as reovim_channel_terminal_alloc_native,
};

pub mod retired {
    pub use super::{
        reovim_channel_all_info_native as channel_all_info,
        reovim_channel_close_native as channel_close,
        reovim_channel_create_event_native as channel_create_event,
        reovim_channel_decref_native as channel_decref,
        reovim_channel_from_connection_native as channel_from_connection,
        reovim_channel_from_stdio_native as channel_from_stdio,
        reovim_channel_incref_native as channel_incref, reovim_channel_info_native as channel_info,
        reovim_channel_job_running_native as channel_job_running,
        reovim_channel_job_start_native as channel_job_start,
        reovim_channel_send_native as channel_send,
        reovim_channel_terminal_alloc_native as channel_terminal_alloc,
    };
    pub use crate::upcalls_events::{
        reovim_upcall_ev_ch_connect as channel_connect,
        reovim_upcall_ev_ch_free_all_mem as channel_free_all_mem,
        reovim_upcall_ev_ch_init as channel_init, reovim_upcall_ev_ch_teardown as channel_teardown,
    };

    pub use crate::upcalls_l6_grid::{
        reovim_upcall_l6g_terminal_buf as terminal_buf,
        reovim_upcall_l6g_terminal_destroy as terminal_destroy,
    };

    pub unsafe fn terminal_alloc(
        buf: *mut core::ffi::c_void,
        opts: super::TerminalOptions,
    ) -> *mut core::ffi::c_void {
        // SAFETY: `TerminalOptions` has identical `#[repr(C)]` layout to `abi_types::TerminalOptions`.
        unsafe {
            crate::upcalls_l6_grid::reovim_upcall_l6g_terminal_alloc(
                buf,
                core::mem::transmute::<
                    super::TerminalOptions,
                    crate::value::abi_types::TerminalOptions,
                >(opts),
            )
        }
    }

    pub unsafe extern "C" fn reovim_channel_autocmd(
        event: i32,
        pattern: *const u8,
        fname: *const u8,
        force: bool,
        buf: *mut core::ffi::c_void,
    ) -> bool {
        // SAFETY: Caller obeys Neovim `apply_autocmds` C ABI.
        unsafe {
            crate::autocmd::retired::apply_autocmds(
                event,
                pattern.cast_mut(),
                fname.cast_mut(),
                force,
                buf,
            )
        }
    }
}
