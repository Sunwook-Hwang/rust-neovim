//! The output terminal: a libuv tty (or pipe) handle on a private loop.
use super::{log, uv_message};
use crate::{decoration::ApiString, runtime_rs::uv::legacy};
use core::ffi::{CStr, c_void};

const STDOUT_FILENO: i32 = 1;
#[cfg(unix)]
const UV_EINTR: i32 = -4;

pub(super) struct Tty {
    handle: [u64; 96],
    write_loop: [u64; 192],
    is_tty: bool,
}

impl Tty {
    pub(super) const fn new() -> Self {
        Self {
            handle: [0; 96],
            write_loop: [0; 192],
            is_tty: false,
        }
    }

    fn handle(&mut self) -> *mut c_void {
        self.handle.as_mut_ptr().cast()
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
        let (loop_, handle) = (self.write_loop.as_mut_ptr().cast(), self.handle());
        // SAFETY: both buffers are large enough for the libuv objects and stay put: the `Tui` that
        // holds them is boxed until after `close`.
        unsafe {
            legacy::init_loop(loop_);
            if self.is_tty {
                check(
                    c"uv_tty_init",
                    legacy::init_tty(loop_, handle, STDOUT_FILENO, 0),
                );
                #[cfg(unix)]
                {
                    let mut code = self.set_mode(2);
                    for _ in 0..10 {
                        if code != UV_EINTR {
                            break;
                        }
                        code = self.set_mode(2);
                    }
                    check(c"uv_tty_set_mode", code);
                }
            } else {
                check(c"uv_pipe_init", legacy::init_pipe(loop_, handle, 0));
                check(c"uv_pipe_open", legacy::open_pipe(handle, STDOUT_FILENO));
            }
        }
    }

    pub(super) fn set_mode(&mut self, mode: i32) -> i32 {
        // SAFETY: called on the tty handle `open` initialized.
        unsafe { legacy::set_tty_mode(self.handle(), mode) }
    }

    /// The terminal's `(columns, rows)`.
    pub(super) fn size(&mut self) -> Option<(i32, i32)> {
        let (mut columns, mut rows) = (0, 0);
        // SAFETY: called on the tty handle `open` initialized.
        let code = unsafe { legacy::tty_size(self.handle(), &mut columns, &mut rows) };
        (code == 0).then_some((columns, rows))
    }

    /// Write up to three `parts` in one request and wait for it.
    pub(super) fn write(&mut self, parts: &[&[u8]], caller: &CStr) {
        let mut buffers = [ApiString {
            data: core::ptr::null_mut(),
            size: 0,
        }; 3];
        for (buffer, part) in buffers.iter_mut().zip(parts) {
            *buffer = ApiString {
                data: part.as_ptr().cast_mut(),
                size: part.len(),
            };
        }
        let (loop_, handle) = (self.write_loop.as_mut_ptr().cast(), self.handle());
        // SAFETY: the loop and handle are the ones `open` initialized; libuv only reads the parts,
        // and is done with them when this returns.
        unsafe {
            legacy::flush_terminal_output(loop_, handle, &buffers[..parts.len()], |code| {
                log(
                    0,
                    caller,
                    format_args!("uv_write failed: {}", uv_message(code)),
                );
            });
        }
    }

    pub(super) fn is_closing(&mut self) -> bool {
        // SAFETY: the handle is zeroed or was initialized by `open`.
        unsafe { legacy::handle_is_closing(self.handle()) != 0 }
    }

    pub(super) fn close(&mut self) {
        let (loop_, handle) = (self.write_loop.as_mut_ptr().cast(), self.handle());
        // SAFETY: `open` initialized both; running the loop finishes the close before it is freed.
        let code = unsafe {
            legacy::close_handle(handle, None);
            legacy::run_loop(loop_, crate::event::runtime::RUN_DEFAULT);
            legacy::close_loop(loop_)
        };
        if code != 0 {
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
