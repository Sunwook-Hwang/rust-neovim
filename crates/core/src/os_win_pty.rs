//! Windows PTY process support.

mod args;
mod close;
mod process;
#[cfg(windows)]
mod retired;
