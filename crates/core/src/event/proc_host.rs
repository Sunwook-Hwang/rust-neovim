//! Process layout and external backend services.
use super::rstream_host;
pub(crate) const UV_PROCESS: usize = 1456;
pub(crate) const KIND: usize = 0;
pub(crate) const REFCOUNT: usize = 32;
pub(crate) const CB: usize = 1408;
pub(crate) const CLOSED: usize = 1440;
pub(crate) const DETACH: usize = 1441;
pub(crate) const FWD_ERR: usize = 1443;
pub(crate) const UV_KIND: i32 = 0;
pub(crate) const TERM_SIGNAL: i32 = 15;
pub(crate) const HUP_SIGNAL: i32 = 1;
pub(crate) const LOOP: usize = 8;
pub(crate) const DATA: usize = 16;
pub(crate) const PID: usize = 24;
pub(crate) const EXIT_SIGNAL: usize = 36;
pub(crate) const ARGV: usize = 56;
pub(crate) const INPUT: usize = 80;
pub(crate) const OUT: usize = 480;
pub(crate) const ERR: usize = 944;
pub(crate) const INTERNAL_EXIT_CB: usize = 1424;
pub(crate) const INTERNAL_CLOSE_CB: usize = 1432;
pub(crate) const EVENTS: usize = 1448;
pub(crate) const PTY_KIND: i32 = 1;
pub(crate) const KILL_SIGNAL: i32 = 9;
pub(crate) const STATUS: usize = 28;
pub(crate) const STOPPED_TIME: usize = 40;
pub(crate) const WINDOWS: bool = cfg!(windows);
pub type Host = u8;
pub(crate) mod proc_hf {
    use super::rstream_host;
    use core::ffi::c_void;
    #[inline(always)]
    pub(crate) fn read() -> *const rstream_host::Host {
        &raw const crate::event::libuv_proc::retired::reovim_rstream_host
    }
    #[inline(always)]
    pub(crate) fn tearing_down() -> *mut bool {
        &raw mut crate::event::libuv_proc::retired::REOVIM_PROC_IS_TEARING_DOWN
    }
    #[inline(always)]
    pub(crate) fn exit_delay() -> *mut i32 {
        &raw mut crate::event::libuv_proc::retired::REOVIM_EXIT_NEED_DELAY
    }
    #[inline(always)]
    pub(crate) fn got_int() -> *mut bool {
        (&raw mut crate::startup::globals_retired::got_int).cast()
    }
    #[inline(always)]
    pub(crate) fn exiting() -> *mut bool {
        (&raw mut crate::startup::globals_retired::exiting).cast()
    }
    #[inline(always)]
    pub(crate) fn main_loop() -> *mut c_void {
        (&raw mut crate::startup::globals_retired::main_loop).cast()
    }
    #[inline(always)]
    pub(crate) fn ui_channel() -> *mut u64 {
        (&raw mut crate::startup::globals_retired::ui_client_channel_id).cast()
    }
    #[inline(always)]
    pub(crate) fn ui_status() -> *mut i32 {
        (&raw mut crate::startup::globals_retired::ui_client_exit_status).cast()
    }
}
pub(super) use crate::ffi::libuv::{uv_recv_buffer_size, uv_unref};
pub(crate) unsafe fn native_host() -> &'static Host {
    &super::libuv_proc::retired::reovim_proc_host
}
