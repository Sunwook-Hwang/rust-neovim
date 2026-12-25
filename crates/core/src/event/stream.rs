//! Stream initialization and close sequencing share one Rust owner.
use super::{
    loop_state::{read, write},
    multiqueue as q,
    stream_host::{self, Host},
};
use crate::runtime_rs::uv::legacy;
use core::{
    cell::{Cell, UnsafeCell},
    ffi::c_void,
    mem::{self, MaybeUninit, offset_of},
    ptr,
};
pub(crate) type Callback = unsafe extern "C" fn(*mut c_void, *mut c_void);
pub(crate) type WriteCallback = unsafe extern "C" fn(*mut c_void, *mut c_void, i32);

#[repr(C)]
pub(crate) struct NativeStream {
    pub(crate) closed: Cell<bool>,
    _pad0: [u8; 7],
    uv: UnsafeCell<[MaybeUninit<u8>; stream_host::UVSTREAM - stream_host::UV]>,
    pub(crate) uvstream: Cell<*mut c_void>,
    pub(crate) fd: Cell<i32>,
    _pad1: [u8; 4],
    pub(crate) fpos: Cell<i64>,
    pub(crate) cb_data: Cell<*mut c_void>,
    pub(crate) before_close_cb: Cell<Option<Callback>>,
    pub(crate) close_cb: Cell<Option<Callback>>,
    pub(crate) internal_close_cb: Cell<Option<Callback>>,
    pub(crate) close_cb_data: Cell<*mut c_void>,
    pub(crate) internal_data: Cell<*mut c_void>,
    pub(crate) pending_reqs: Cell<usize>,
    pub(crate) events: Cell<*mut q::Queue>,
    pub(crate) write_cb: Cell<Option<WriteCallback>>,
    pub(crate) curmem: Cell<usize>,
    pub(crate) maxmem: Cell<usize>,
}

const _: () = {
    assert!(mem::size_of::<NativeStream>() == 400 && mem::align_of::<NativeStream>() == 8);
    assert!(offset_of!(NativeStream, closed) == stream_host::CLOSED);
    assert!(offset_of!(NativeStream, uv) == stream_host::UV);
    assert!(offset_of!(NativeStream, uvstream) == stream_host::UVSTREAM);
    assert!(offset_of!(NativeStream, fd) == stream_host::FD);
    assert!(offset_of!(NativeStream, fpos) == stream_host::FPOS);
    assert!(offset_of!(NativeStream, cb_data) == stream_host::CB_DATA);
    assert!(offset_of!(NativeStream, before_close_cb) == stream_host::BEFORE_CLOSE_CB);
    assert!(offset_of!(NativeStream, close_cb) == stream_host::CLOSE_CB);
    assert!(offset_of!(NativeStream, internal_close_cb) == stream_host::INTERNAL_CLOSE_CB);
    assert!(offset_of!(NativeStream, close_cb_data) == stream_host::CLOSE_CB_DATA);
    assert!(offset_of!(NativeStream, internal_data) == stream_host::INTERNAL_DATA);
    assert!(offset_of!(NativeStream, pending_reqs) == stream_host::PENDING_REQS);
    assert!(offset_of!(NativeStream, events) == stream_host::EVENTS);
    assert!(offset_of!(NativeStream, write_cb) == stream_host::WRITE_CB);
    assert!(offset_of!(NativeStream, curmem) == stream_host::CURMEM);
    assert!(offset_of!(NativeStream, maxmem) == stream_host::MAXMEM);
};

#[cfg(test)]
impl NativeStream {
    pub(crate) fn zeroed() -> Self {
        Self {
            closed: Cell::new(false),
            _pad0: [0; 7],
            uv: UnsafeCell::new([MaybeUninit::zeroed(); stream_host::UVSTREAM - stream_host::UV]),
            uvstream: Cell::new(ptr::null_mut()),
            fd: Cell::new(0),
            _pad1: [0; 4],
            fpos: Cell::new(0),
            cb_data: Cell::new(ptr::null_mut()),
            before_close_cb: Cell::new(None),
            close_cb: Cell::new(None),
            internal_close_cb: Cell::new(None),
            close_cb_data: Cell::new(ptr::null_mut()),
            internal_data: Cell::new(ptr::null_mut()),
            pending_reqs: Cell::new(0),
            events: Cell::new(ptr::null_mut()),
            write_cb: Cell::new(None),
            curmem: Cell::new(0),
            maxmem: Cell::new(0),
        }
    }
}

mod sealed {
    use core::{ffi::c_void, ptr::NonNull};

    /// Borrowed typed handle over a live native `Stream` or `RStream`.
    pub(crate) struct LiveHandle<'a, T> {
        inner: &'a T,
    }

    impl<T> Copy for LiveHandle<'_, T> {}
    impl<T> Clone for LiveHandle<'_, T> {
        #[inline(always)]
        fn clone(&self) -> Self {
            *self
        }
    }

    impl<'a, T> LiveHandle<'a, T> {
        /// # Safety
        /// If non-null, `ptr` must point to a live `T` for `'a`.
        #[inline(always)]
        pub(crate) unsafe fn from_raw(ptr: *mut c_void) -> Option<Self> {
            NonNull::new(ptr.cast::<T>()).map(|p| Self {
                // SAFETY: Caller guarantees `ptr` points to a live `T` for `'a`.
                inner: unsafe { &*p.as_ptr() },
            })
        }

        #[inline(always)]
        pub(crate) const fn from_ref(inner: &'a T) -> Self {
            Self { inner }
        }

        #[inline(always)]
        pub(crate) const fn raw(self) -> &'a T {
            self.inner
        }
    }
}
pub(crate) use sealed::LiveHandle;
pub(crate) type LiveStream<'a> = LiveHandle<'a, NativeStream>;

impl<'a, T> LiveHandle<'a, T> {
    #[inline(always)]
    pub(crate) fn as_ptr(self) -> *mut c_void {
        ptr::from_ref(self.raw()).cast_mut().cast()
    }
}

impl<'a> LiveStream<'a> {
    #[cfg(test)]
    #[inline(always)]
    pub(crate) fn from_test_storage<T>(storage: &'a mut T) -> Self {
        // SAFETY: Test-only helper kept until `rstream.rs` migrates to `NativeRStream`.
        unsafe { Self::from_raw(ptr::from_mut(storage).cast()).unwrap() }
    }

    #[inline(always)]
    pub(crate) fn uv_ptr(self) -> *mut c_void {
        self.raw().uv.get().cast()
    }

    #[inline(always)]
    pub(crate) fn read_field<T: Copy>(self, offset: usize) -> T {
        // SAFETY: `LiveStream<'a>` guarantees `self` is a live `Stream`.
        unsafe { read(self.as_ptr(), offset) }
    }

    #[inline(always)]
    pub(crate) fn write_field<T>(self, offset: usize, value: T) {
        // SAFETY: `LiveStream<'a>` guarantees `self` is a live writable `Stream`.
        unsafe { write(self.as_ptr(), offset, value) }
    }
}

pub(crate) fn init_live(loop_: *mut c_void, st: LiveStream<'_>, fd: i32, uvstream: *mut c_void) {
    assert!(if uvstream.is_null() {
        fd >= 0 && !loop_.is_null()
    } else {
        fd < 0 && loop_.is_null()
    });
    let raw = st.raw();
    raw.uvstream.set(uvstream);
    // SAFETY: `st` is live writable `Stream` storage; `loop_` is live when `uvstream` is null.
    unsafe {
        if fd >= 0 {
            let kind = legacy::guess_handle(fd);
            raw.fd.set(fd);
            let uv = st.uv_ptr();
            if kind == stream_host::FILE_TYPE {
                legacy::init_idle(legacy::raw_loop(loop_), uv);
                legacy::set_handle_data(uv, st.as_ptr());
            } else if stream_host::WINDOWS && kind == stream_host::TTY_TYPE {
                raw.uvstream.set(uv);
            } else {
                assert!(kind == stream_host::PIPE_TYPE || kind == stream_host::TTY_TYPE);
                legacy::init_pipe(legacy::raw_loop(loop_), uv, 0);
                legacy::open_pipe(uv, fd);
                raw.uvstream.set(uv);
            }
        }
        let uv = raw.uvstream.get();
        if !uv.is_null() {
            legacy::set_handle_data(uv, st.as_ptr());
        }
    }
    raw.fpos.set(0);
    raw.internal_data.set(ptr::null_mut());
    raw.curmem.set(0);
    raw.maxmem.set(0);
    raw.pending_reqs.set(0);
    // cb_data, before_close_cb and close_cb_data intentionally retain Native initialization semantics.
    raw.write_cb.set(None);
    raw.close_cb.set(None);
    raw.internal_close_cb.set(None);
    raw.closed.set(false);
    raw.events.set(ptr::null_mut());
}
pub(crate) fn may_close_live(st: LiveStream<'_>) {
    let raw = st.raw();
    if raw.closed.get() {
        return;
    }
    raw.closed.set(true);
    if raw.pending_reqs.get() == 0 {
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
    let raw = st.raw();
    let uv = raw.uvstream.get();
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
        if let Some(callback) = raw.before_close_cb.get() {
            raw.pending_reqs.set(raw.pending_reqs.get().wrapping_add(1));
            callback(st.as_ptr(), raw.close_cb_data.get());
            raw.pending_reqs.set(raw.pending_reqs.get().wrapping_sub(1));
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
            let raw = st.raw();
            if let Some(callback) = raw.close_cb.get() {
                callback(st.as_ptr(), raw.close_cb_data.get());
            }
            // Re-read after the public callback: it may change the internal callback/data.
            if let Some(callback) = raw.internal_close_cb.get() {
                callback(st.as_ptr(), raw.internal_data.get());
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
