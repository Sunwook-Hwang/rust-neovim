//! Write request accounting shares the Stream owner. The bytes of a write are shared: every stream that
//! writes them, and every request that libuv still holds, has a reference of its own.
use super::stream::{self, LiveStream};
use crate::runtime_rs::uv::legacy;
use core::{ffi::c_void, ptr};
use std::rc::Rc;
type WriteCallback = unsafe extern "C" fn(*mut c_void, *mut c_void, i32);
const NO_MEMORY: i32 = -12;
const UNKNOWN: i32 = -4094;
pub type Host = u8;
fn effective_maxmem(maxmem: usize) -> usize {
    if maxmem == 0 {
        2000 * 1024 * 1024
    } else {
        maxmem
    }
}

fn classify_file_write_result(error: i32, result: isize) -> i32 {
    if result > 0 {
        0
    } else if error != 0 {
        error
    } else {
        UNKNOWN
    }
}

fn can_try_write_fast(
    allow_try_write: bool,
    pending_reqs: usize,
    has_write_cb: bool,
    buf_size: usize,
) -> bool {
    allow_try_write
        && pending_reqs == 0
        && !has_write_cb
        && buf_size > 0
        && buf_size <= i32::MAX as usize
}

fn init_live(st: LiveStream<'_>, maxmem: usize) {
    st.raw().maxmem.set(effective_maxmem(maxmem));
}
fn init_fd_live(loop_: *mut c_void, st: LiveStream<'_>, fd: i32, maxmem: usize) {
    stream::init_live(loop_, st, fd, ptr::null_mut());
    init_live(st, maxmem);
}
fn init_stream_live(st: LiveStream<'_>, uv: *mut c_void, maxmem: usize) {
    stream::init_live(ptr::null_mut(), st, -1, uv);
    init_live(st, maxmem);
}
fn set_callback_live(st: LiveStream<'_>, cb: WriteCallback, data: *mut c_void) {
    let raw = st.raw();
    raw.write_cb.set(Some(cb));
    raw.cb_data.set(data);
}
/// Fast-path `wstream_write` for RPC/UI channels that never register a `write_cb` after
/// queuing a write. Standard `wstream_write` must keep the async `uv_write` path because
/// callers such as `os_shell::process` register `wstream_set_write_cb(write_done)` right
/// after `wstream_write` to close child stdin on completion.
///
/// # Safety
/// `s` is null or an initialized `Stream` of the event loop thread.
pub unsafe fn reovim_event_wstream_wstream_write_try(s: *mut c_void, bytes: Rc<[u8]>) -> i32 {
    // SAFETY: as above.
    match unsafe { LiveStream::from_raw(s) } {
        Some(st) => write_live(st, bytes, true),
        None => UNKNOWN,
    }
}
/// `wstream_write`: queues `bytes`, and answers the error of libuv when it took nothing.
///
/// # Safety
/// `s` is null or an initialized `Stream` of the event loop thread.
pub unsafe fn reovim_event_wstream_wstream_write(s: *mut c_void, bytes: Rc<[u8]>) -> i32 {
    // SAFETY: as above.
    match unsafe { LiveStream::from_raw(s) } {
        Some(st) => write_live(st, bytes, false),
        None => UNKNOWN,
    }
}
fn write_live(st: LiveStream<'_>, bytes: Rc<[u8]>, allow_try_write: bool) -> i32 {
    let raw = st.raw();
    assert!(raw.maxmem.get() != 0);
    assert!(!raw.closed.get());
    reovim_base::own_work::done();
    let uv = raw.uvstream.get();
    if uv.is_null() {
        // SAFETY: the idle handle of an open file stream is initialized, and so is its loop.
        let (error, result) = unsafe {
            legacy::write_file(
                legacy::handle_loop(st.uv_ptr()),
                raw.fd.get(),
                &bytes,
                raw.fpos.get(),
            )
        };
        assert!(raw.write_cb.get().is_none());
        raw.fpos
            .set(raw.fpos.get().wrapping_add(result.max(0) as i64));
        return classify_file_write_result(error, result);
    }
    if raw.curmem.get() > raw.maxmem.get() {
        return NO_MEMORY;
    }
    let size = bytes.len();
    let mut offset = 0usize;
    if can_try_write_fast(
        allow_try_write,
        raw.pending_reqs.get(),
        raw.write_cb.get().is_some(),
        size,
    ) {
        // SAFETY: `uv` is the open libuv stream of `st`.
        let tried = unsafe { legacy::try_write_stream(uv, &bytes) };
        if tried == size as i32 {
            return 0;
        }
        offset = tried.max(0) as usize;
    }
    raw.curmem.set(raw.curmem.get().wrapping_add(size));
    let stream = st.as_ptr();
    // SAFETY: `uv` is the open libuv stream of `st`, and `pending_reqs` keeps `st` until the request is done.
    let error = unsafe {
        legacy::write_shared(uv, bytes, offset, move |status| {
            write_complete(stream, size, status)
        })
    };
    if error == 0 {
        raw.pending_reqs.set(raw.pending_reqs.get().wrapping_add(1));
    }
    error
}
/// # Safety
/// `stream` is the live `Stream` that queued the request.
unsafe fn write_complete(stream: *mut c_void, size: usize, status: i32) {
    // SAFETY: as above.
    let Some(st) = (unsafe { LiveStream::from_raw(stream) }) else {
        return;
    };
    let raw = st.raw();
    raw.curmem.set(raw.curmem.get().wrapping_sub(size));
    if let Some(cb) = raw.write_cb.get() {
        // SAFETY: the callback and its data were registered together for this stream.
        unsafe { cb(st.as_ptr(), raw.cb_data.get(), status) };
    }
    raw.pending_reqs.set(raw.pending_reqs.get().wrapping_sub(1));
    if raw.closed.get() && raw.pending_reqs.get() == 0 {
        stream::close_live(st);
    }
}
macro_rules! export {
    (init_fd $c_name:literal, $entry:ident, $helper:ident, $kernel:ident) => {
        export!(@emit $c_name, $entry, (loop_: *mut c_void, s: *mut c_void, fd: i32, maxmem: usize) -> (), {
            // SAFETY: Caller passes valid `Loop` and writable `Stream` storage on the main thread.
            if let Some(st) = unsafe { LiveStream::from_raw(s) } {
                $kernel(loop_, st, fd, maxmem);
            }
        });
        pub use $entry as $helper;
    };
    (void $c_name:literal, $entry:ident, $helper:ident, $kernel:ident, ($($arg:ident: $ty:ty),*)) => {
        export!(void $c_name, $entry, $kernel, ($($arg: $ty),*));
        pub use $entry as $helper;
    };
    (void $c_name:literal, $entry:ident, $kernel:ident, ($($arg:ident: $ty:ty),*)) => {
        export!(@emit $c_name, $entry, (s: *mut c_void $(, $arg: $ty)*) -> (), {
            // SAFETY: Caller passes a live initialized `Stream` on the event loop thread.
            if let Some(st) = unsafe { LiveStream::from_raw(s) } {
                $kernel(st $(, $arg)*);
            }
        });
    };
    (@emit $c_name:literal, $entry:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:block) => {
        /// # Safety
        /// Retains Neovim's C write stream entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret $body
    };
}
export!(init_fd "wstream_init_fd", entry_wstream_init_fd, reovim_event_wstream_wstream_init_fd, init_fd_live);
export!(void "wstream_init_stream", entry_wstream_init_stream, init_stream_live, (uv: *mut c_void, maxmem: usize));
export!(void "wstream_init", entry_wstream_init, reovim_event_wstream_wstream_init, init_live, (maxmem: usize));
export!(void "wstream_set_write_cb", entry_wstream_set_write_cb, reovim_event_wstream_wstream_set_write_cb, set_callback_live, (cb: WriteCallback, data: *mut c_void));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wstream_policy_helpers_cover_defaults_results_and_try_write_gate() {
        assert_eq!(effective_maxmem(0), 2000 * 1024 * 1024);
        assert_eq!(effective_maxmem(4096), 4096);

        assert_eq!(classify_file_write_result(0, 12), 0);
        assert_eq!(classify_file_write_result(-28, -1), -28);
        assert_eq!(classify_file_write_result(0, 0), UNKNOWN);

        assert!(can_try_write_fast(true, 0, false, 64));
        assert!(!can_try_write_fast(false, 0, false, 64));
        assert!(!can_try_write_fast(true, 1, false, 64));
        assert!(!can_try_write_fast(true, 0, true, 64));
        assert!(!can_try_write_fast(true, 0, false, 0));
    }
}
