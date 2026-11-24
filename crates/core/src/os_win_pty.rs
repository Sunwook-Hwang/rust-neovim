//! Windows PTY process support.

mod args;
mod close;
mod process;
#[cfg(windows)]
mod retired;
pub(crate) use retired::pty_proc_resize;
