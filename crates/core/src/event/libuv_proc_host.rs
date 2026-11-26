//! Libuv process options/stdio metadata, with external OS primitives.
use super::proc_host;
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
pub(crate) unsafe fn native_host() -> &'static Host {
    &super::libuv_proc::retired::reovim_libuv_proc_host
}
