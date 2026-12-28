//! Owned libuv handle and private loop for synchronous terminal output (`ui/src/tui/tty.rs`).

use super::{
    ffi::{self, Fresh, FreshLoop, Handle, Loop, Native, Open, Pipe, Stream, Tty},
    handles::{HandleKind, INVALID, Storage},
    luv_stream::Buffer,
};
use core::{ffi::CStr, ptr};

const UV_WRITE: i32 = 3;
const RUN_DEFAULT: i32 = 0;

enum OutputHandle {
    Tty(Storage),
    Pipe(Storage),
}

/// Owns a private `uv_loop_t`, a terminal or pipe handle attached to it, and a reusable write
/// request. All native storage is heap-allocated so moving `TerminalOutput` never moves libuv
/// objects. Dropping closes the handle and drains the loop before freeing storage.
pub struct TerminalOutput {
    handle: Option<OutputHandle>,
    write_loop: Storage,
    write_req: Storage,
    closed: bool,
}

impl TerminalOutput {
    /// Opens `fd` on a private write loop as a TTY (`is_tty = true`) or pipe (`is_tty = false`).
    /// Any libuv initialization error is reported via `on_error` with the libuv operation name.
    pub fn open(fd: i32, is_tty: bool, mut on_error: impl FnMut(&CStr, i32)) -> Self {
        let write_loop = Storage::new(ffi::uv_loop_size());
        let write_req = Storage::new(ffi::uv_req_size(UV_WRITE));
        // SAFETY: `write_loop` is zeroed, 16-byte aligned, sized for `uv_loop_t`, and stays pinned
        // until `close_inner` closes the loop.
        let loop_status =
            ffi::uv_loop_init_typed(unsafe { FreshLoop::from_raw(write_loop.non_null()) });
        assert_eq!(
            loop_status, 0,
            "uv_loop_init failed with status {loop_status}"
        );
        // SAFETY: `uv_loop_init` succeeded above and `write_loop` stays open until `close_inner`.
        let loop_ = unsafe { Loop::from_raw(write_loop.non_null()) };

        let handle = if is_tty {
            let storage = Storage::new(ffi::uv_handle_size(HandleKind::Tty as i32));
            // SAFETY: `storage` is zeroed, 16-byte aligned, sized for `uv_tty_t`, and pinned.
            let code = ffi::uv_tty_init_typed(
                loop_,
                unsafe { Fresh::<Tty>::from_raw(storage.non_null()) },
                fd,
                0,
            );
            if code != 0 {
                on_error(c"uv_tty_init", code);
                None
            } else {
                Some(OutputHandle::Tty(storage))
            }
        } else {
            let storage = Storage::new(ffi::uv_handle_size(HandleKind::Pipe as i32));
            // SAFETY: `storage` is zeroed, 16-byte aligned, sized for `uv_pipe_t`, and pinned.
            let init_code = ffi::uv_pipe_init_typed(
                loop_,
                unsafe { Fresh::<Pipe>::from_raw(storage.non_null()) },
                0,
            );
            if init_code != 0 {
                on_error(c"uv_pipe_init", init_code);
                None
            } else {
                // SAFETY: `uv_pipe_init` succeeded above and the handle is open on `loop_`.
                let pipe = unsafe { Open::<Pipe>::from_raw(storage.non_null()) };
                let open_code = ffi::uv_pipe_open_typed(pipe, fd);
                if open_code != 0 {
                    on_error(c"uv_pipe_open", open_code);
                }
                Some(OutputHandle::Pipe(storage))
            }
        };

        Self {
            handle,
            write_loop,
            write_req,
            closed: false,
        }
    }

    fn loop_handle(&self) -> Loop<'_> {
        debug_assert!(!self.closed);
        // SAFETY: `write_loop` was initialized in `open` and stays open while `!self.closed`.
        unsafe { Loop::from_raw(self.write_loop.non_null()) }
    }

    fn tty_handle(&self) -> Option<Native<'_, Tty>> {
        if self.closed {
            return None;
        }
        let OutputHandle::Tty(storage) = self.handle.as_ref()? else {
            return None;
        };
        // SAFETY: initialized `uv_tty_t` live while `self.handle` is `Some` and `!self.closed`.
        Some(unsafe { Native::<Tty>::from_raw(storage.non_null()) })
    }

    fn stream_handle(&self) -> Option<Native<'_, Stream>> {
        if self.closed {
            return None;
        }
        let raw = match self.handle.as_ref()? {
            OutputHandle::Tty(storage) | OutputHandle::Pipe(storage) => storage.non_null(),
        };
        // SAFETY: both `uv_tty_t` and `uv_pipe_t` are initialized `uv_stream_t` handles live while
        // `self.handle` is `Some` and `!self.closed`.
        Some(unsafe { Native::<Stream>::from_raw(raw) })
    }

    /// Sets the TTY mode (e.g. raw mode `2`, normal `0`). Returns `INVALID` when not a TTY.
    pub fn set_mode(&mut self, mode: i32) -> i32 {
        let Some(tty) = self.tty_handle() else {
            return INVALID.0;
        };
        ffi::uv_tty_set_mode_typed(tty, mode)
    }

    /// Queries the terminal dimensions `(columns, rows)`. Returns `None` when not a TTY or on error.
    pub fn size(&mut self) -> Option<(i32, i32)> {
        let tty = self.tty_handle()?;
        let (mut columns, mut rows) = (0, 0);
        let code = ffi::uv_tty_get_winsize_typed(tty, &mut columns, &mut rows);
        (code == 0).then_some((columns, rows))
    }

    /// Writes `parts` synchronously on the private loop and calls `on_error` if `uv_write` fails.
    pub fn write(&mut self, parts: &[&[u8]], mut on_error: impl FnMut(i32)) {
        if parts.is_empty() {
            return;
        }
        let Some(stream) = self.stream_handle() else {
            on_error(INVALID.0);
            return;
        };
        let loop_ = self.loop_handle();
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
        if self.closed {
            return 0;
        }
        self.closed = true;
        // SAFETY: `write_loop` was initialized in `open` and is closed at the end of this method.
        let loop_ = unsafe { Loop::from_raw(self.write_loop.non_null()) };
        if let Some(handle) = self.handle.take() {
            let raw = match &handle {
                OutputHandle::Tty(storage) | OutputHandle::Pipe(storage) => storage.non_null(),
            };
            // SAFETY: `handle` is open on `loop_`, and `uv_run` finishes closing it before `handle`
            // drops at the end of this block.
            unsafe {
                ffi::uv_close_typed(Open::<Handle>::from_raw(raw), None);
            }
            ffi::uv_run_typed(loop_, RUN_DEFAULT);
        }
        // SAFETY: the sole handle on `loop_` was closed and drained above, and `self.closed = true`
        // prevents any further use of `loop_`.
        unsafe { ffi::uv_loop_close_typed(loop_) }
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
