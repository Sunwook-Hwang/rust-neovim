//! The output terminal: a libuv tty (or pipe) handle on a private loop.
use super::{backlog::Backlog, log, uv_message};
use crate::runtime_rs::uv::TerminalOutput;
use core::ffi::CStr;

const STDOUT_FILENO: i32 = 1;
#[cfg(unix)]
const UV_EINTR: i32 = -4;

pub(super) struct Tty {
    output: Option<TerminalOutput>,
    is_tty: bool,
    closing: bool,
    backlog: Backlog,
}

impl Tty {
    pub(super) fn new() -> Self {
        Self {
            output: None,
            is_tty: false,
            closing: false,
            backlog: Backlog::default(),
        }
    }

    /// Whether stdout is a terminal, as of the last `detect`.
    pub(super) fn is_tty(&self) -> bool {
        self.is_tty
    }
    pub(super) fn detect(&mut self) {
        self.is_tty = crate::input::os::reovim_os_isatty(STDOUT_FILENO);
    }

    /// Open stdout on the write loop, in raw mode when it is a terminal.
    pub(super) fn open(&mut self) {
        self.closing = false;
        let mut output = TerminalOutput::open(STDOUT_FILENO, self.is_tty, check);
        #[cfg(unix)]
        if self.is_tty {
            let mut code = output.set_mode(2);
            for _ in 0..10 {
                if code != UV_EINTR {
                    break;
                }
                code = output.set_mode(2);
            }
            check(c"uv_tty_set_mode", code);
        }
        self.output = Some(output);
    }

    pub(super) fn set_mode(&mut self, mode: i32) -> i32 {
        self.output
            .as_mut()
            .map_or(0, |output| output.set_mode(mode))
    }

    /// The terminal's `(columns, rows)`.
    pub(super) fn size(&mut self) -> Option<(i32, i32)> {
        self.output.as_mut().and_then(TerminalOutput::size)
    }

    /// Write up to three `parts` in one request and wait for it.
    pub(super) fn write(&mut self, parts: &[&[u8]], caller: &CStr) {
        if self.backlog.add(parts) {
            return;
        }
        if let Some(output) = self.output.as_mut() {
            output.write(parts, |code| {
                log(
                    0,
                    caller,
                    format_args!("uv_write failed: {}", uv_message(code)),
                );
            });
        }
    }

    /// Write `bytes`, which can be long, without waiting for the terminal to take them.
    pub(super) fn write_long(&mut self, bytes: &[u8], caller: &CStr) {
        if self.output.is_some() && !self.backlog.start(bytes, stdout) {
            self.write(&[bytes], caller);
        }
    }

    /// Wait for the end of `write_long`.
    pub(super) fn settle(&self) {
        self.backlog.wait();
    }

    pub(super) fn is_closing(&self) -> bool {
        self.closing
    }

    pub(super) fn close(&mut self) {
        self.closing = true;
        self.settle();
        if let Some(output) = self.output.take()
            && output.close() != 0
        {
            std::process::abort();
        }
    }
}

/// Stdout for another thread, past the write loop.
#[cfg(unix)]
fn stdout() -> Option<Box<dyn std::io::Write + Send>> {
    use std::os::fd::AsFd;
    let stdout = std::io::stdout().as_fd().try_clone_to_owned().ok()?;
    Some(Box::new(std::fs::File::from(stdout)))
}
/// A console wants its text converted, which the write loop does.
#[cfg(not(unix))]
fn stdout() -> Option<Box<dyn std::io::Write + Send>> {
    None
}

fn check(operation: &CStr, code: i32) {
    if code != 0 {
        log(
            4,
            c"terminfo_start",
            format_args!(
                "{} failed: {}",
                operation.to_string_lossy(),
                uv_message(code)
            ),
        );
    }
}
