//! Socket layout and Native platform primitives/scratch owners.
use super::stream_host;
pub(super) const ADDRESS: usize = 0;
pub(super) const ADDRESS_SIZE: usize = 256;
pub(super) const UV: usize = 256;
pub(super) const ADDRINFO: usize = 520;
pub(super) const STREAM: usize = 536;
pub(super) const DATA: usize = 544;
pub(super) const CALLBACK: usize = 552;
pub(super) const CLOSE_CALLBACK: usize = 560;
pub(super) const EVENTS: usize = 568;
pub(super) const READ_SIZE: usize = 464;
pub(super) const TCP_TYPE: i32 = 12;
pub(super) const INVALID: i32 = -22;
pub(super) const ACCESS: i32 = -13;
pub(super) const IN_USE: i32 = -48;
pub(super) const NO_ENTRY: i32 = -2;
pub(super) const NO_TRUNCATE: i32 = 1;
pub type Host = u8;
pub(crate) mod socket_hf {
    use super::stream_host;
    use core::ffi::c_void;
    #[inline(always)]
    pub(crate) fn base() -> *const stream_host::Host {
        &raw const crate::event::libuv_proc::retired::reovim_stream_host
    }
    #[inline(always)]
    pub(crate) fn main_loop() -> *mut c_void {
        (&raw mut crate::startup::globals_retired::main_loop).cast()
    }
}
pub(crate) unsafe fn native_host() -> &'static Host {
    &super::libuv_proc::retired::reovim_socket_host
}
