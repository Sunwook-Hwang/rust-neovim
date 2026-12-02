//! Thin facade for `crate::event::channel::*` forwarding to `reovim-events`
//! via `crate::upcalls_events`. Implementation lives in `crates/events/src/event/channel*.rs`.
#![allow(
    clippy::missing_safety_doc,
    clippy::too_many_arguments,
    non_upper_case_globals
)]

use crate::allocation::Arena;
use crate::script::api_object::{ApiArray as Array, ApiDict};
use crate::upcalls_events as ue;
use crate::value::{Callback, Dict, abi_types::CallbackReader as Reader};
use core::ffi::c_void;

pub const ID: usize = 0;
pub const INTERNAL_CB: usize = 32;
pub const INTERNAL_CLOSED: usize = 36;
pub const DETACH: usize = 1753;
pub const RPC_OFFSET: usize = 1760;
pub const TERM: usize = 1848;
pub const NO_REF: i32 = -2;
pub type Host = u8;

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

pub mod channel_hf {
    pub fn rpc() -> *const super::super::rpc_channel::Host {
        &raw const super::super::rpc_channel::retired::RPC_CHANNEL_HOST_TOKEN
    }
}

pub unsafe fn reovim_channel_channel_alloc(kind: i32, _h: *const Host) -> *mut c_void {
    // SAFETY: Caller obeys Neovim `channel_alloc` C ABI.
    unsafe { ue::reovim_upcall_ev_ch_alloc(kind) }
}

pub unsafe fn reovim_channel_channel_incref(ch: *mut c_void, _h: *const Host) {
    // SAFETY: Caller passes live `Channel*`.
    unsafe { ue::reovim_upcall_ev_ch_incref_native(ch) }
}

pub unsafe fn reovim_channel_channel_decref(ch: *mut c_void, _h: *const Host) {
    // SAFETY: Caller passes live `Channel*`.
    unsafe { ue::reovim_upcall_ev_ch_decref_native(ch) }
}

pub unsafe fn reovim_channel_channel_send(
    id: u64,
    data: *mut u8,
    len: usize,
    owned: bool,
    error: *mut *const u8,
    _h: *const Host,
) -> usize {
    // SAFETY: Caller obeys Neovim `channel_send` C ABI.
    unsafe { ue::reovim_upcall_ev_ch_send_native(id, data, len, owned, error) }
}

pub unsafe fn reovim_channel_channel_info(id: u64, arena: *mut Arena, _h: *const Host) -> ApiDict {
    // SAFETY: Caller passes valid `Arena*`.
    unsafe { ue::reovim_upcall_ev_ch_info_native(id, arena) }
}

pub unsafe fn reovim_channel_channel_all_info(arena: *mut Arena, _h: *const Host) -> Array {
    // SAFETY: Caller passes valid `Arena*`.
    unsafe { ue::reovim_upcall_ev_ch_all_info_native(arena) }
}

pub unsafe fn native_host() -> &'static Host {
    &retired::CHANNEL_HOST_TOKEN
}

pub unsafe fn find(id: u64, _h: &Host) -> *mut c_void {
    // SAFETY: Main thread channel table lookup.
    unsafe { ue::reovim_upcall_ev_ch_find_native(id) }
}

pub unsafe fn reovim_channel_channel_init(_h: *const Host) {
    // SAFETY: Runs once during editor startup.
    unsafe { ue::reovim_upcall_ev_ch_init() }
}

pub unsafe fn reovim_channel_channel_teardown(_h: *const Host) {
    // SAFETY: Runs once during editor shutdown.
    unsafe { ue::reovim_upcall_ev_ch_teardown() }
}

pub unsafe fn reovim_channel_channel_connect(
    tcp: bool,
    address: *const u8,
    rpc_mode: bool,
    out: *const Reader,
    timeout: i32,
    error: *mut *const u8,
    req: *mut c_void,
    _h: *const Host,
) -> u64 {
    // SAFETY: Caller obeys Neovim `channel_connect` C ABI.
    unsafe { ue::reovim_upcall_ev_ch_connect_raw(tcp, address, rpc_mode, out, timeout, error, req) }
}

pub unsafe extern "C" fn reovim_channel_find_native(id: u64) -> *mut c_void {
    // SAFETY: Main thread channel table lookup.
    unsafe { ue::reovim_upcall_ev_ch_find_native(id) }
}

pub unsafe extern "C" fn reovim_channel_incref_native(ch: *mut c_void) {
    // SAFETY: Caller passes live `Channel*`.
    unsafe { ue::reovim_upcall_ev_ch_incref_native(ch) }
}

pub unsafe extern "C" fn reovim_channel_decref_native(ch: *mut c_void) {
    // SAFETY: Caller passes live `Channel*`.
    unsafe { ue::reovim_upcall_ev_ch_decref_native(ch) }
}

pub unsafe extern "C" fn reovim_channel_close_native(
    id: u64,
    part: i32,
    error: *mut *const u8,
) -> bool {
    // SAFETY: Caller obeys Neovim `channel_close` C ABI.
    unsafe { ue::reovim_upcall_ev_ch_close_native(id, part, error) }
}

pub unsafe extern "C" fn reovim_channel_from_connection_native(watcher: *mut c_void) {
    // SAFETY: Caller passes live `SocketWatcher*`.
    unsafe { ue::reovim_upcall_ev_ch_from_connection_native(watcher) }
}

pub unsafe extern "C" fn reovim_channel_reader_free_native(r: *mut Reader) {
    // SAFETY: Caller passes live `CallbackReader*`.
    unsafe { ue::reovim_upcall_ev_ch_reader_free_native(r) }
}

pub unsafe extern "C" fn reovim_channel_create_event_native(ch: *mut c_void, source: *const u8) {
    // SAFETY: Caller passes live `Channel*` and NUL-terminated source.
    unsafe { ue::reovim_upcall_ev_ch_create_event_native(ch, source) }
}

pub unsafe extern "C" fn reovim_channel_terminal_alloc_native(buf: *mut c_void, ch: *mut c_void) {
    // SAFETY: Caller passes live `buf_T*` and `Channel*`.
    unsafe { ue::reovim_upcall_ev_ch_terminal_alloc_native(buf, ch) }
}

pub unsafe extern "C" fn reovim_channel_job_running_native(id: u64) -> bool {
    // SAFETY: Main thread channel table lookup.
    unsafe { ue::reovim_upcall_ev_ch_job_running_native(id) }
}

pub unsafe extern "C" fn reovim_channel_send_native(
    id: u64,
    data: *mut u8,
    len: usize,
    owned: bool,
    error: *mut *const u8,
) -> usize {
    // SAFETY: Caller obeys Neovim `channel_send` C ABI.
    unsafe { ue::reovim_upcall_ev_ch_send_native(id, data, len, owned, error) }
}

pub unsafe extern "C" fn reovim_channel_job_start_native(
    argv: *mut *mut u8,
    exepath: *const u8,
    out: Reader,
    err: Reader,
    on_exit: Callback,
    pty: bool,
    rpc_mode: bool,
    overlapped: bool,
    detach: bool,
    stdin: i32,
    cwd: *const u8,
    width: u16,
    height: u16,
    env: *mut Dict,
    status: *mut i64,
) -> *mut c_void {
    // SAFETY: Caller obeys Neovim `channel_job_start` C ABI.
    unsafe {
        ue::reovim_upcall_ev_ch_job_start_native(
            argv, exepath, out, err, on_exit, pty, rpc_mode, overlapped, detach, stdin, cwd, width,
            height, env, status,
        )
    }
}

pub unsafe extern "C" fn reovim_channel_from_stdio_native(
    rpc_mode: bool,
    out: Reader,
    error: *mut *const u8,
) -> u64 {
    // SAFETY: Caller obeys Neovim `channel_from_stdio` C ABI.
    unsafe { ue::reovim_upcall_ev_ch_from_stdio_native(rpc_mode, out, error) }
}

pub unsafe extern "C" fn reovim_channel_info_native(id: u64, arena: *mut Arena) -> ApiDict {
    // SAFETY: Caller passes valid `Arena*`.
    unsafe { ue::reovim_upcall_ev_ch_info_native(id, arena) }
}

pub unsafe extern "C" fn reovim_channel_all_info_native(arena: *mut Arena) -> Array {
    // SAFETY: Caller passes valid `Arena*`.
    unsafe { ue::reovim_upcall_ev_ch_all_info_native(arena) }
}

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

    pub static CHANNEL_HOST_TOKEN: super::Host = 0;
    pub use CHANNEL_HOST_TOKEN as reovim_channel_host;
}
