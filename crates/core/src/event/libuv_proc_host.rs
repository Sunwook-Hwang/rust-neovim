//! Libuv process options/stdio metadata, with external OS primitives.
pub const OBJECT_SIZE: usize = 1720;
pub const PROC_CWD: usize = 48;
pub const PROC_EXEPATH: usize = 64;
pub const PROC_ENV: usize = 72;
pub type Host = u8;
pub(crate) mod libuv_proc_hf {
    #[inline(always)]
    pub(crate) fn forward_stdin() -> *const bool {
        crate::startup::globals_retired::ui_client_forward_stdin
            .get()
            .cast_const()
            .cast()
    }
}
pub use super::libuv_proc::retired::{reovim_libuv_is_cmd, reovim_libuv_to_env};
pub unsafe fn native_host() -> &'static Host {
    &0
}
