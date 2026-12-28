//! Owned libuv handle and private loop for synchronous terminal output (`ui/src/tui/tty.rs`)
//! and private-loop pipe operations (`legacy::set_blocking`).

use super::{
    ffi::{self, OpenHandle, OwnedLoop, Pipe, Stream, Tty},
    handles::INVALID,
    luv_stream::Buffer,
};
use core::{ffi::CStr, ptr};

const UV_WRITE: i32 = 3;
const RUN_DEFAULT: i32 = 0;
const RUN_NOWAIT: i32 = 2;

enum OutputHandle {
    Tty(OpenHandle<Tty>),
    Pipe(OpenHandle<Pipe>),
}

impl OutputHandle {
    fn init_tty(loop_: ffi::Loop<'_>, fd: i32) -> Result<Self, i32> {
        OpenHandle::init_tty(loop_, fd, 0).map(Self::Tty)
    }

    fn init_pipe(loop_: ffi::Loop<'_>, ipc: i32) -> Result<Self, i32> {
        OpenHandle::init_pipe(loop_, ipc).map(Self::Pipe)
    }

    fn as_tty(&self) -> Option<ffi::Native<'_, Tty>> {
        match self {
            Self::Tty(tty) => Some(tty.as_native()),
            Self::Pipe(_) => None,
        }
    }

    fn as_stream(&self) -> ffi::Native<'_, Stream> {
        match self {
            Self::Tty(tty) => tty.as_stream(),
            Self::Pipe(pipe) => pipe.as_stream(),
        }
    }

    fn open_pipe_fd(&self, fd: i32) -> i32 {
        match self {
            Self::Pipe(pipe) => ffi::uv_pipe_open_typed(pipe.as_open(), fd),
            Self::Tty(_) => INVALID.0,
        }
    }

    fn close_on(self, loop_: ffi::Loop<'_>, run_mode: i32) {
        match self {
            Self::Tty(tty) => tty.close_and_drain(loop_, run_mode),
            Self::Pipe(pipe) => pipe.close_and_drain(loop_, run_mode),
        }
    }
}

/// Sets blocking mode on `fd` via a short-lived private `uv_loop_t` and pipe handle.
pub(super) fn set_pipe_blocking(fd: i32, blocking: bool) -> i32 {
    let loop_ = OwnedLoop::new().expect("uv_loop_init failed");
    let pipe = OutputHandle::init_pipe(loop_.as_loop(), 0).expect("uv_pipe_init failed");
    let _ = pipe.open_pipe_fd(fd);
    let result = ffi::uv_stream_set_blocking_typed(pipe.as_stream(), i32::from(blocking));
    pipe.close_on(loop_.as_loop(), RUN_NOWAIT);
    let _ = loop_.close();
    result
}

/// Owns a private `uv_loop_t`, a terminal or pipe handle attached to it, and a reusable write
/// request. All native storage is heap-allocated so moving `TerminalOutput` never moves libuv
/// objects. Dropping closes the handle and drains the loop before freeing storage.
pub struct TerminalOutput {
    handle: Option<OutputHandle>,
    write_loop: Option<OwnedLoop>,
    write_req: ffi::Storage,
}

impl TerminalOutput {
    /// Opens `fd` on a private write loop as a TTY (`is_tty = true`) or pipe (`is_tty = false`).
    /// Any libuv initialization error is reported via `on_error` with the libuv operation name.
    pub fn open(fd: i32, is_tty: bool, mut on_error: impl FnMut(&CStr, i32)) -> Self {
        let write_loop = OwnedLoop::new()
            .unwrap_or_else(|status| panic!("uv_loop_init failed with status {status}"));
        let write_req = ffi::Storage::new(ffi::uv_req_size(UV_WRITE));
        let loop_ = write_loop.as_loop();

        let handle = if is_tty {
            match OutputHandle::init_tty(loop_, fd) {
                Ok(tty) => Some(tty),
                Err(code) => {
                    on_error(c"uv_tty_init", code);
                    None
                }
            }
        } else {
            match OutputHandle::init_pipe(loop_, 0) {
                Ok(pipe) => {
                    let open_code = pipe.open_pipe_fd(fd);
                    if open_code != 0 {
                        on_error(c"uv_pipe_open", open_code);
                    }
                    Some(pipe)
                }
                Err(init_code) => {
                    on_error(c"uv_pipe_init", init_code);
                    None
                }
            }
        };

        Self {
            handle,
            write_loop: Some(write_loop),
            write_req,
        }
    }

    /// Sets the TTY mode (e.g. raw mode `2`, normal `0`). Returns `INVALID` when not a TTY.
    pub fn set_mode(&mut self, mode: i32) -> i32 {
        let Some(tty) = self.handle.as_ref().and_then(OutputHandle::as_tty) else {
            return INVALID.0;
        };
        ffi::uv_tty_set_mode_typed(tty, mode)
    }

    /// Queries the terminal dimensions `(columns, rows)`. Returns `None` when not a TTY or on error.
    pub fn size(&mut self) -> Option<(i32, i32)> {
        let tty = self.handle.as_ref().and_then(OutputHandle::as_tty)?;
        let (mut columns, mut rows) = (0, 0);
        let code = ffi::uv_tty_get_winsize_typed(tty, &mut columns, &mut rows);
        (code == 0).then_some((columns, rows))
    }

    /// Writes `parts` synchronously on the private loop and calls `on_error` if `uv_write` fails.
    pub fn write(&mut self, parts: &[&[u8]], mut on_error: impl FnMut(i32)) {
        if parts.is_empty() {
            return;
        }
        let Some(write_loop) = self.write_loop.as_ref() else {
            on_error(INVALID.0);
            return;
        };
        let Some(stream) = self.handle.as_ref().map(OutputHandle::as_stream) else {
            on_error(INVALID.0);
            return;
        };
        let loop_ = write_loop.as_loop();
        let req = self.write_req.ptr();
        for chunk in parts.chunks(3) {
            let mut buffers = [Buffer::new(ptr::null_mut(), 0); 3];
            for (dst, part) in buffers.iter_mut().zip(chunk) {
                *dst = Buffer::new(part.as_ptr().cast_mut(), part.len());
            }
            // SAFETY: `stream` and `loop_` are live, `req` has `uv_req_size(UV_WRITE)` bytes, and
            // `uv_run(loop_, RUN_DEFAULT)` drains the write before `buffers` or `parts` end.
            let status = unsafe {
                ffi::uv_write_sync(req, stream, buffers.as_ptr(), chunk.len() as u32, None)
            };
            if status != 0 {
                on_error(status);
            }
            ffi::uv_run_typed(loop_, RUN_DEFAULT);
        }
    }

    fn close_inner(&mut self) -> i32 {
        let Some(write_loop) = self.write_loop.take() else {
            return 0;
        };
        if let Some(handle) = self.handle.take() {
            handle.close_on(write_loop.as_loop(), RUN_DEFAULT);
        }
        write_loop.close()
    }

    /// Closes the handle and its private loop, returning the `uv_loop_close` status.
    pub fn close(mut self) -> i32 {
        self.close_inner()
    }
}

impl Drop for TerminalOutput {
    fn drop(&mut self) {
        let _ = self.close_inner();
    }
}
