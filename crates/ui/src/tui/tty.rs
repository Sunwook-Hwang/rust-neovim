//! The output terminal: a libuv tty (or pipe) handle on a private loop.
use super::{log, uv_message};
use crate::runtime_rs::uv::TerminalOutput;
use core::ffi::CStr;

const STDOUT_FILENO: i32 = 1;
#[cfg(unix)]
const UV_EINTR: i32 = -4;

pub(super) struct Tty {
    output: Option<TerminalOutput>,
    is_tty: bool,
    closing: bool,
}

impl Tty {
    pub(super) const fn new() -> Self {
        Self {
            output: None,
            is_tty: false,
            closing: false,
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

    pub(super) fn is_closing(&self) -> bool {
        self.closing
    }

    pub(super) fn close(&mut self) {
        self.closing = true;
        if let Some(output) = self.output.take()
            && output.close() != 0
        {
            std::process::abort();
        }
    }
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
