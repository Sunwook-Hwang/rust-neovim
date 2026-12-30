//! Windows PTY process support.

mod args;
mod close;
mod process;
pub(crate) use process::spawn_pty;
