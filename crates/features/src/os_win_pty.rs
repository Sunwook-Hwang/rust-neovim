//! Windows PTY process support.

mod args;
mod close;
mod process;
#[cfg(windows)]
mod retired;
pub(crate) use retired::{
    pty_proc_close, pty_proc_close_master, pty_proc_flush_master, pty_proc_resize, pty_proc_resume,
    pty_proc_spawn, pty_proc_teardown, pty_proc_tty_name,
};

pub(crate) use process::{handle_win_pty_connect_complete, pty_proc_resize_internal};
