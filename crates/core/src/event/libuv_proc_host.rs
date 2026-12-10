//! Libuv process options/stdio metadata, with external OS primitives.
pub const OBJECT_SIZE: usize = 1720;
pub const PROC_CWD: usize = 48;
pub const PROC_EXEPATH: usize = 64;
pub const PROC_ENV: usize = 72;
pub type Host = u8;
pub use super::libuv_proc::retired::{reovim_libuv_is_cmd, reovim_libuv_to_env};
