//! Native `uv_handle_t` header and common handle lifecycle operations.

use core::ffi::{CStr, c_void};
use core::sync::atomic::{AtomicU32, Ordering};

use super::loop_core::NativeLoop;

pub(crate) const HANDLE_ACTIVE: u32 = 1 << 0;
pub(crate) const HANDLE_REF: u32 = 1 << 1;
pub(crate) const HANDLE_CLOSING: u32 = 1 << 2;
pub(crate) const HANDLE_CLOSED: u32 = 1 << 3;

pub(crate) type CloseCb = unsafe extern "C-unwind" fn(*mut c_void);

/// Common `#[repr(C)]` header at offset 0 of every native `uv_*_t` handle.
#[repr(C)]
pub(crate) struct NativeHandleHeader {
    pub(crate) data: *mut c_void,
    pub(crate) loop_: *mut NativeLoop,
    pub(crate) kind: i32,
    pub(crate) flags: AtomicU32,
    pub(crate) close_cb: Option<CloseCb>,
}

impl NativeHandleHeader {
    pub(crate) unsafe fn init(h: *mut Self, loop_: *mut NativeLoop, kind: i32) {
        // SAFETY: Caller provides writable handle storage and an initialized `NativeLoop`.
        unsafe {
            h.write(Self {
                data: core::ptr::null_mut(),
                loop_,
                kind,
                flags: AtomicU32::new(HANDLE_REF),
                close_cb: None,
            });
            (*loop_).register_handle(h);
        }
    }

    #[inline]
    pub(crate) fn is_active(&self) -> bool {
        (self.flags.load(Ordering::Acquire) & HANDLE_ACTIVE) != 0
    }

    #[inline]
    pub(crate) fn is_closing(&self) -> bool {
        (self.flags.load(Ordering::Acquire) & (HANDLE_CLOSING | HANDLE_CLOSED)) != 0
    }

    #[inline]
    pub(crate) fn has_ref(&self) -> bool {
        (self.flags.load(Ordering::Acquire) & HANDLE_REF) != 0
    }

    pub(crate) unsafe fn set_active(&mut self, active: bool) {
        let was_active = self.is_active();
        if was_active == active {
            return;
        }
        if active {
            self.flags.fetch_or(HANDLE_ACTIVE, Ordering::AcqRel);
            if self.has_ref() && !self.loop_.is_null() {
                // SAFETY: `self.loop_` is a live `NativeLoop`.
                unsafe { (*self.loop_).inc_active_handles() };
            }
        } else {
            self.flags.fetch_and(!HANDLE_ACTIVE, Ordering::AcqRel);
            if self.has_ref() && !self.loop_.is_null() {
                // SAFETY: `self.loop_` is a live `NativeLoop`.
                unsafe { (*self.loop_).dec_active_handles() };
            }
        }
    }
}

/// Conservative allocation sizes fitting all native handle structs AND Neovim's `event/runtime.rs` offsets.
pub(crate) fn uv_handle_size(kind: i32) -> usize {
    match kind {
        1 => core::mem::size_of::<super::callbacks::NativeAsync>().max(96),
        2 => core::mem::size_of::<super::callbacks::NativeCheck>().max(96),
        6 => core::mem::size_of::<super::callbacks::NativeIdle>().max(96),
        9 => core::mem::size_of::<super::callbacks::NativePrepare>().max(96),
        13 => core::mem::size_of::<super::timer::NativeTimer>().max(128),
        // Reserve generous space for stream/tcp/pipe/tty/udp/process/fs_event/fs_poll/signal/poll
        _ => 256,
    }
}

pub(crate) fn uv_handle_type_name(kind: i32) -> *const u8 {
    let name: &CStr = match kind {
        1 => c"async",
        2 => c"check",
        3 => c"fs_event",
        4 => c"fs_poll",
        5 => c"handle",
        6 => c"idle",
        7 => c"pipe",
        8 => c"poll",
        9 => c"prepare",
        10 => c"process",
        11 => c"stream",
        12 => c"tcp",
        13 => c"timer",
        14 => c"tty",
        15 => c"udp",
        16 => c"signal",
        _ => return core::ptr::null(),
    };
    name.as_ptr().cast()
}

/// # Safety
/// `h` must point to an initialized native handle.
pub(crate) unsafe fn uv_handle_get_type(h: *const c_void) -> i32 {
    // SAFETY: Caller supplies an initialized native handle.
    unsafe { (*h.cast::<NativeHandleHeader>()).kind }
}

/// # Safety
/// `h` must point to an initialized native handle.
pub(crate) unsafe fn uv_handle_get_data(h: *const c_void) -> *mut c_void {
    // SAFETY: Caller supplies an initialized native handle.
    unsafe { (*h.cast::<NativeHandleHeader>()).data }
}

/// # Safety
/// `h` must point to an initialized native handle.
pub(crate) unsafe fn uv_handle_set_data(h: *mut c_void, data: *mut c_void) {
    // SAFETY: Caller supplies an initialized native handle.
    unsafe { (*h.cast::<NativeHandleHeader>()).data = data };
}

/// # Safety
/// `h` must point to an initialized native handle.
pub(crate) unsafe fn uv_is_active(h: *const c_void) -> i32 {
    // SAFETY: Caller supplies an initialized native handle.
    unsafe { i32::from((*h.cast::<NativeHandleHeader>()).is_active()) }
}

/// # Safety
/// `h` must point to an initialized native handle.
pub(crate) unsafe fn uv_is_closing(h: *const c_void) -> i32 {
    // SAFETY: Caller supplies an initialized native handle.
    unsafe { i32::from((*h.cast::<NativeHandleHeader>()).is_closing()) }
}

/// # Safety
/// `h` must point to an initialized native handle.
pub(crate) unsafe fn uv_has_ref(h: *const c_void) -> i32 {
    // SAFETY: Caller supplies an initialized native handle.
    unsafe { i32::from((*h.cast::<NativeHandleHeader>()).has_ref()) }
}

/// # Safety
/// `h` must point to an initialized native handle.
pub(crate) unsafe fn uv_ref(h: *mut c_void) {
    // SAFETY: Caller supplies an initialized native handle.
    unsafe {
        let hdr = &mut *h.cast::<NativeHandleHeader>();
        if !hdr.has_ref() {
            hdr.flags.fetch_or(HANDLE_REF, Ordering::AcqRel);
            if hdr.is_active() && !hdr.is_closing() && !hdr.loop_.is_null() {
                (*hdr.loop_).inc_active_handles();
            }
        }
    }
}

/// # Safety
/// `h` must point to an initialized native handle.
pub(crate) unsafe fn uv_unref(h: *mut c_void) {
    // SAFETY: Caller supplies an initialized native handle.
    unsafe {
        let hdr = &mut *h.cast::<NativeHandleHeader>();
        if hdr.has_ref() {
            hdr.flags.fetch_and(!HANDLE_REF, Ordering::AcqRel);
            if hdr.is_active() && !hdr.is_closing() && !hdr.loop_.is_null() {
                (*hdr.loop_).dec_active_handles();
            }
        }
    }
}

/// # Safety
/// `h` must point to an initialized, non-closing native handle.
pub(crate) unsafe fn uv_close(h: *mut c_void, close_cb: Option<CloseCb>) {
    // SAFETY: Caller supplies an initialized native handle owned by `hdr.loop_`.
    unsafe {
        let hdr = &mut *h.cast::<NativeHandleHeader>();
        if hdr.is_closing() {
            return;
        }
        hdr.set_active(false);
        hdr.flags.fetch_or(HANDLE_CLOSING, Ordering::AcqRel);
        hdr.close_cb = close_cb;
        if !hdr.loop_.is_null() {
            (*hdr.loop_).enqueue_closing(hdr);
        }
    }
}
