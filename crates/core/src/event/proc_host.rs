//! Process layout and external backend services.
use super::rstream_host;
pub const KIND: usize = 0;
pub(crate) const REFCOUNT: usize = 32;
pub const CB: usize = 1408;
pub const CLOSED: usize = 1440;
pub const DETACH: usize = 1441;
pub const FWD_ERR: usize = 1443;
pub(crate) const UV_KIND: i32 = 0;
pub(crate) const TERM_SIGNAL: i32 = 15;
pub(crate) const HUP_SIGNAL: i32 = 1;
pub const LOOP: usize = 8;
pub const DATA: usize = 16;
pub const PID: usize = 24;
pub(crate) const EXIT_SIGNAL: usize = 36;
pub const ARGV: usize = 56;
pub const INPUT: usize = 80;
pub const OUT: usize = 480;
pub const ERR: usize = 944;
pub const INTERNAL_EXIT_CB: usize = 1424;
pub const INTERNAL_CLOSE_CB: usize = 1432;
pub const EVENTS: usize = 1448;
pub const PTY_KIND: i32 = 1;
pub const KILL_SIGNAL: i32 = 9;
pub const STATUS: usize = 28;
pub const STOPPED_TIME: usize = 40;
pub(crate) const WINDOWS: bool = cfg!(windows);
pub type Host = u8;
pub mod proc_hf {
    use super::rstream_host;
    use core::ffi::c_void;
    #[inline(always)]
    pub fn read() -> *const rstream_host::Host {
        &0u8 as *const u8
    }
    #[inline(always)]
    pub fn tearing_down() -> *mut bool {
        crate::event::libuv_proc::retired::REOVIM_PROC_IS_TEARING_DOWN.get()
    }
    #[inline(always)]
    pub fn exit_delay() -> *mut i32 {
        crate::event::libuv_proc::retired::REOVIM_EXIT_NEED_DELAY.get()
    }
    #[inline(always)]
    pub fn got_int() -> *mut bool {
        crate::startup::globals_retired::got_int.get().cast()
    }
    #[inline(always)]
    pub fn exiting() -> *mut bool {
        crate::startup::globals_retired::exiting.get().cast()
    }
    #[inline(always)]
    pub fn main_loop() -> *mut c_void {
        crate::startup::globals_retired::main_loop.get().cast()
    }
    #[inline(always)]
    pub fn ui_channel() -> *mut u64 {
        crate::startup::globals_retired::ui_client_channel_id
            .get()
            .cast()
    }
    #[inline(always)]
    pub fn ui_status() -> *mut i32 {
        crate::startup::globals_retired::ui_client_exit_status
            .get()
            .cast()
    }
}
pub unsafe fn native_host() -> &'static Host {
    &0
}
