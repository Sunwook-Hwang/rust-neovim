//! Libuv process options/stdio metadata, with external OS primitives.
use super::proc_host;
pub(super) const OVERLAPPED: usize = 1442;
pub(super) const NOINHERIT: usize = 1444;
pub(super) const OPTIONS: usize = 1592;
pub(super) const STDIO: usize = 1656;
pub(super) const STDIO_SIZE: usize = 16;
pub(super) const STDIO_FLAGS: usize = 0;
pub(super) const STDIO_DATA: usize = 8;
pub(super) const OPTION_FILE: usize = 8;
pub(super) const OPTION_ARGS: usize = 16;
pub(super) const OPTION_FLAGS: usize = 40;
pub(super) const OPTION_EXIT: usize = 0;
pub(super) const OPTION_CWD: usize = 32;
pub(super) const OPTION_STDIO: usize = 48;
pub(super) const OPTION_COUNT: usize = 44;
pub(super) const OPTION_ENV: usize = 24;
pub(super) const HANDLE_PID: usize = 104;
pub(super) const HIDE: u32 = 16;
pub(super) const VERBATIM: u32 = 4;
pub(super) const DETACHED: u32 = 8;
pub(super) const CREATE_PIPE: u32 = 1;
pub(super) const READABLE: u32 = 16;
pub(super) const WRITABLE: u32 = 32;
pub(super) const OVERLAPPED_PIPE: u32 = 64;
pub(super) const NONBLOCK: u32 = 64;
pub(super) const INHERIT_FD: u32 = 2;
pub(super) const IGNORE: u32 = 0;
pub(crate) const OBJECT_SIZE: usize = 1720;
pub(crate) const PROC_CWD: usize = 48;
pub(crate) const PROC_EXEPATH: usize = 64;
pub(crate) const PROC_ENV: usize = 72;
pub type Host = u8;
pub(crate) mod libuv_proc_hf {
    use super::proc_host;
    #[inline(always)]
    pub(crate) fn proc() -> *const proc_host::Host {
        &raw const crate::event::libuv_proc::retired::reovim_proc_host
    }
    #[inline(always)]
    pub(crate) fn forward_stdin() -> *const bool {
        (&raw const crate::startup::globals_retired::ui_client_forward_stdin).cast()
    }
}
pub(crate) use super::libuv_proc::retired::{reovim_libuv_is_cmd, reovim_libuv_to_env};
pub(super) use crate::ffi::libuv::uv_spawn;
pub(crate) unsafe fn native_host() -> &'static Host {
    &super::libuv_proc::retired::reovim_libuv_proc_host
}
