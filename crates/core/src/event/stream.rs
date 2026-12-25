//! Stream initialization and close sequencing share one Rust owner.
use super::{
    loop_state::{read, write},
    stream_host::{self, Host},
};
use crate::runtime_rs::uv::legacy;
use core::{
    ffi::c_void,
    marker::PhantomData,
    ptr::{self, NonNull},
};
type Callback = unsafe extern "C" fn(*mut c_void, *mut c_void);

/// Borrowed typed handle over a live native `Stream`.
#[derive(Clone, Copy)]
pub(crate) struct LiveStream<'a> {
    ptr: NonNull<c_void>,
    _life: PhantomData<&'a mut c_void>,
}

impl<'a> LiveStream<'a> {
    /// # Safety
    /// If non-null, `ptr` must point to a live `Stream` for `'a`.
    #[inline(always)]
    pub(crate) unsafe fn from_raw(ptr: *mut c_void) -> Option<Self> {
        NonNull::new(ptr).map(|ptr| Self {
            ptr,
            _life: PhantomData,
        })
    }

    #[cfg(test)]
    #[inline(always)]
    pub(crate) fn from_test_storage<T>(storage: &'a mut T) -> Self {
        Self {
            ptr: NonNull::from(storage).cast::<c_void>(),
            _life: PhantomData,
        }
    }

    #[inline(always)]
    pub(crate) fn as_ptr(self) -> *mut c_void {
        self.ptr.as_ptr()
    }

    #[inline(always)]
    pub(crate) fn uv_ptr(self) -> *mut c_void {
        self.ptr
            .as_ptr()
            .cast::<u8>()
            .wrapping_add(stream_host::UV)
            .cast()
    }

    #[inline(always)]
    pub(crate) fn read_field<T: Copy>(self, offset: usize) -> T {
        // SAFETY: `LiveStream<'a>` guarantees `self.ptr` is a live `Stream`.
        unsafe { read(self.ptr.as_ptr(), offset) }
    }

    #[inline(always)]
    pub(crate) fn write_field<T>(self, offset: usize, value: T) {
        // SAFETY: `LiveStream<'a>` guarantees `self.ptr` is a live writable `Stream`.
        unsafe { write(self.ptr.as_ptr(), offset, value) }
    }
}

pub(crate) fn init_live(loop_: *mut c_void, st: LiveStream<'_>, fd: i32, uvstream: *mut c_void) {
    assert!(if uvstream.is_null() {
        fd >= 0 && !loop_.is_null()
    } else {
        fd < 0 && loop_.is_null()
    });
    st.write_field(stream_host::UVSTREAM, uvstream);
    // SAFETY: `st` is live writable `Stream` storage; `loop_` is live when `uvstream` is null.
    unsafe {
        if fd >= 0 {
            let kind = legacy::guess_handle(fd);
            st.write_field(stream_host::FD, fd);
            let uv = st.uv_ptr();
            if kind == stream_host::FILE_TYPE {
                legacy::init_idle(legacy::raw_loop(loop_), uv);
                legacy::set_handle_data(uv, st.as_ptr());
            } else if stream_host::WINDOWS && kind == stream_host::TTY_TYPE {
                st.write_field(stream_host::UVSTREAM, uv);
            } else {
                assert!(kind == stream_host::PIPE_TYPE || kind == stream_host::TTY_TYPE);
                legacy::init_pipe(legacy::raw_loop(loop_), uv, 0);
                legacy::open_pipe(uv, fd);
                st.write_field(stream_host::UVSTREAM, uv);
            }
        }
        let uv = st.read_field::<*mut c_void>(stream_host::UVSTREAM);
        if !uv.is_null() {
            legacy::set_handle_data(uv, st.as_ptr());
        }
    }
    st.write_field(stream_host::FPOS, 0i64);
    st.write_field(stream_host::INTERNAL_DATA, ptr::null_mut::<c_void>());
    for offset in [
        stream_host::CURMEM,
        stream_host::MAXMEM,
        stream_host::PENDING_REQS,
    ] {
        st.write_field(offset, 0usize);
    }
    // cb_data, before_close_cb and close_cb_data intentionally retain Native initialization semantics.
    st.write_field(
        stream_host::WRITE_CB,
        None::<unsafe extern "C" fn(*mut c_void, *mut c_void, i32)>,
    );
    st.write_field(stream_host::CLOSE_CB, None::<Callback>);
    st.write_field(stream_host::INTERNAL_CLOSE_CB, None::<Callback>);
    st.write_field(stream_host::CLOSED, false);
    st.write_field(stream_host::EVENTS, ptr::null_mut::<c_void>());
}
pub(crate) fn may_close_live(st: LiveStream<'_>) {
    if st.read_field::<bool>(stream_host::CLOSED) {
        return;
    }
    st.write_field(stream_host::CLOSED, true);
    if st.read_field::<usize>(stream_host::PENDING_REQS) == 0 {
        close_live(st);
    }
}
pub unsafe fn may_close(s: *mut c_void, _h: &Host) {
    // SAFETY: Caller passes a live initialized `Stream` on the event loop thread.
    if let Some(st) = unsafe { LiveStream::from_raw(s) } {
        may_close_live(st);
    }
}
pub(crate) fn close_live(st: LiveStream<'_>) {
    let uv = st.read_field::<*mut c_void>(stream_host::UVSTREAM);
    // SAFETY: `st` is a live initialized `Stream` ready to close on the event loop thread.
    unsafe {
        let handle = if uv.is_null() {
            st.uv_ptr()
        } else {
            let size = legacy::pending_write_bytes(uv);
            if size > 0 {
                super::libuv_proc::retired::reovim_stream_log_unwritten(
                    st.as_ptr(),
                    legacy::pending_write_bytes(uv),
                );
            }
            uv
        };
        if let Some(callback) = st.read_field::<Option<Callback>>(stream_host::BEFORE_CLOSE_CB) {
            st.write_field(
                stream_host::PENDING_REQS,
                st.read_field::<usize>(stream_host::PENDING_REQS)
                    .wrapping_add(1),
            );
            callback(st.as_ptr(), st.read_field(stream_host::CLOSE_CB_DATA));
            st.write_field(
                stream_host::PENDING_REQS,
                st.read_field::<usize>(stream_host::PENDING_REQS)
                    .wrapping_sub(1),
            );
        }
        if legacy::handle_is_closing(handle) == 0 {
            legacy::close_handle(handle, Some(legacy::stream_closed));
        }
    }
}
pub(crate) unsafe fn handle_stream_closed(handle: *mut c_void) {
    // SAFETY: Invoked by libuv once the stream handle finishes closing.
    unsafe {
        if let Some(st) = LiveStream::from_raw(legacy::handle_data(handle)) {
            if let Some(callback) = st.read_field::<Option<Callback>>(stream_host::CLOSE_CB) {
                callback(st.as_ptr(), st.read_field(stream_host::CLOSE_CB_DATA));
            }
            // Re-read after the public callback: it may change the internal callback/data.
            if let Some(callback) =
                st.read_field::<Option<Callback>>(stream_host::INTERNAL_CLOSE_CB)
            {
                callback(st.as_ptr(), st.read_field(stream_host::INTERNAL_DATA));
            }
        }
    }
}
pub use legacy::set_blocking;

/// # Safety
/// Retains Neovim's C `stream_set_blocking` entry point contract.
pub use self::set_blocking as entry_stream_set_blocking;

macro_rules! export {
    (init $c_name:literal, $entry:ident, $kernel:ident) => {
        export!(@emit $c_name, $entry, (loop_: *mut c_void, s: *mut c_void, fd: i32, uvstream: *mut c_void), {
            // SAFETY: Caller passes valid `Loop` (when `uvstream` is null) and writable `Stream` storage.
            if let Some(st) = unsafe { LiveStream::from_raw(s) } {
                $kernel(loop_, st, fd, uvstream);
            }
        });
    };
    (op $c_name:literal, $entry:ident, $helper:ident, $kernel:ident) => {
        export!(op $c_name, $entry, $kernel);
        pub use $entry as $helper;
    };
    (op $c_name:literal, $entry:ident, $kernel:ident) => {
        export!(@emit $c_name, $entry, (s: *mut c_void), {
            // SAFETY: Caller passes a live initialized `Stream` on the event loop thread.
            if let Some(st) = unsafe { LiveStream::from_raw(s) } {
                $kernel(st);
            }
        });
    };
    (@emit $c_name:literal, $entry:ident, ($($arg:ident: $ty:ty),*), $body:block) => {
        /// # Safety
        /// Retains Neovim's C stream entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) $body
    };
}
export!(init "stream_init", entry_stream_init, init_live);
export!(op "stream_may_close", entry_stream_may_close, reovim_event_stream_stream_may_close, may_close_live);
export!(op "stream_close_handle", entry_stream_close_handle, close_live);
