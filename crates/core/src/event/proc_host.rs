//! Process layout and external backend services.
use super::rstream_host;
use core::ffi::c_void;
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
#[repr(C)]
pub struct Host {
    pub read: *const rstream_host::Host,
    pub status: usize,
    pub stopped_time: usize,
    pub tearing_down: *mut bool,
    pub exit_delay: *mut i32,
    pub got_int: *mut bool,
    pub exiting: *mut bool,
    pub main_loop: *mut c_void,
    pub ui_channel: *mut u64,
    pub ui_status: *mut i32,
    pub windows: bool,
}
pub(super) use crate::ffi::libuv::{uv_recv_buffer_size, uv_unref};
pub(crate) unsafe fn native_host() -> &'static Host {
    &super::libuv_proc::retired::reovim_proc_host
}
