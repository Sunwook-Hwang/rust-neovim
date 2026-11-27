//! Native `uv_idle_t`, `uv_prepare_t`, `uv_check_t`, and `uv_async_t` handles.

use core::ffi::c_void;
use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use super::handle::NativeHandleHeader;
use super::loop_core::{NativeLoop, SharedLoopSync, wake_shared};

const EINVAL: i32 = 22;
const UV_ASYNC: i32 = 1;
const UV_CHECK: i32 = 2;
const UV_IDLE: i32 = 6;
const UV_PREPARE: i32 = 9;

pub(crate) type SimpleCb = unsafe extern "C" fn(*mut c_void);

#[repr(C)]
pub(crate) struct NativeIdle {
    pub(crate) header: NativeHandleHeader,
    pub(crate) cb: Option<SimpleCb>,
}

#[repr(C)]
pub(crate) struct NativePrepare {
    pub(crate) header: NativeHandleHeader,
    pub(crate) cb: Option<SimpleCb>,
}

#[repr(C)]
pub(crate) struct NativeCheck {
    pub(crate) header: NativeHandleHeader,
    pub(crate) cb: Option<SimpleCb>,
}

#[repr(C)]
pub(crate) struct NativeAsync {
    pub(crate) header: NativeHandleHeader,
    pub(crate) cb: Option<SimpleCb>,
    pub(crate) pending: AtomicBool,
    pub(crate) sync: Mutex<Option<Arc<Mutex<SharedLoopSync>>>>,
}

const _: () = assert!(core::mem::size_of::<NativeAsync>() <= 128);

/// # Safety
/// `loop_` must be an initialized `NativeLoop`; `handle` must point to writable `NativeIdle`.
pub(crate) unsafe fn uv_idle_init(loop_: *mut c_void, handle: *mut c_void) -> i32 {
    if loop_.is_null() || handle.is_null() {
        return -EINVAL;
    }
    // SAFETY: Caller provides valid `NativeLoop` and `NativeIdle` storage.
    unsafe {
        let h = handle.cast::<NativeIdle>();
        NativeHandleHeader::init(&raw mut (*h).header, loop_.cast::<NativeLoop>(), UV_IDLE);
        (*h).cb = None;
    }
    0
}

/// # Safety
/// `handle` must point to an initialized `NativeIdle`.
pub(crate) unsafe fn uv_idle_start(handle: *mut c_void, cb: SimpleCb) -> i32 {
    if handle.is_null() {
        return -EINVAL;
    }
    // SAFETY: Caller supplies an initialized `NativeIdle`.
    unsafe {
        let h = &mut *handle.cast::<NativeIdle>();
        if h.header.is_closing() {
            return -EINVAL;
        }
        h.cb = Some(cb);
        if !h.header.is_active() {
            h.header.set_active(true);
            (*h.header.loop_).add_idle(handle);
        }
    }
    0
}

/// # Safety
/// `handle` must point to an initialized `NativeIdle`.
pub(crate) unsafe fn uv_idle_stop(handle: *mut c_void) -> i32 {
    if handle.is_null() {
        return -EINVAL;
    }
    // SAFETY: Caller supplies an initialized `NativeIdle`.
    unsafe {
        let h = &mut *handle.cast::<NativeIdle>();
        if h.header.is_active() {
            h.header.set_active(false);
            (*h.header.loop_).remove_idle(handle);
        }
    }
    0
}

/// # Safety
/// `loop_` must be an initialized `NativeLoop`; `handle` must point to writable `NativePrepare`.
pub(crate) unsafe fn uv_prepare_init(loop_: *mut c_void, handle: *mut c_void) -> i32 {
    if loop_.is_null() || handle.is_null() {
        return -EINVAL;
    }
    // SAFETY: Caller provides valid `NativeLoop` and `NativePrepare` storage.
    unsafe {
        let h = handle.cast::<NativePrepare>();
        NativeHandleHeader::init(&raw mut (*h).header, loop_.cast::<NativeLoop>(), UV_PREPARE);
        (*h).cb = None;
    }
    0
}

/// # Safety
/// `handle` must point to an initialized `NativePrepare`.
pub(crate) unsafe fn uv_prepare_start(handle: *mut c_void, cb: SimpleCb) -> i32 {
    if handle.is_null() {
        return -EINVAL;
    }
    // SAFETY: Caller supplies an initialized `NativePrepare`.
    unsafe {
        let h = &mut *handle.cast::<NativePrepare>();
        if h.header.is_closing() {
            return -EINVAL;
        }
        h.cb = Some(cb);
        if !h.header.is_active() {
            h.header.set_active(true);
            (*h.header.loop_).add_prepare(handle);
        }
    }
    0
}

/// # Safety
/// `handle` must point to an initialized `NativePrepare`.
pub(crate) unsafe fn uv_prepare_stop(handle: *mut c_void) -> i32 {
    if handle.is_null() {
        return -EINVAL;
    }
    // SAFETY: Caller supplies an initialized `NativePrepare`.
    unsafe {
        let h = &mut *handle.cast::<NativePrepare>();
        if h.header.is_active() {
            h.header.set_active(false);
            (*h.header.loop_).remove_prepare(handle);
        }
    }
    0
}

/// # Safety
/// `loop_` must be an initialized `NativeLoop`; `handle` must point to writable `NativeCheck`.
pub(crate) unsafe fn uv_check_init(loop_: *mut c_void, handle: *mut c_void) -> i32 {
    if loop_.is_null() || handle.is_null() {
        return -EINVAL;
    }
    // SAFETY: Caller provides valid `NativeLoop` and `NativeCheck` storage.
    unsafe {
        let h = handle.cast::<NativeCheck>();
        NativeHandleHeader::init(&raw mut (*h).header, loop_.cast::<NativeLoop>(), UV_CHECK);
        (*h).cb = None;
    }
    0
}

/// # Safety
/// `handle` must point to an initialized `NativeCheck`.
pub(crate) unsafe fn uv_check_start(handle: *mut c_void, cb: SimpleCb) -> i32 {
    if handle.is_null() {
        return -EINVAL;
    }
    // SAFETY: Caller supplies an initialized `NativeCheck`.
    unsafe {
        let h = &mut *handle.cast::<NativeCheck>();
        if h.header.is_closing() {
            return -EINVAL;
        }
        h.cb = Some(cb);
        if !h.header.is_active() {
            h.header.set_active(true);
            (*h.header.loop_).add_check(handle);
        }
    }
    0
}

/// # Safety
/// `handle` must point to an initialized `NativeCheck`.
pub(crate) unsafe fn uv_check_stop(handle: *mut c_void) -> i32 {
    if handle.is_null() {
        return -EINVAL;
    }
    // SAFETY: Caller supplies an initialized `NativeCheck`.
    unsafe {
        let h = &mut *handle.cast::<NativeCheck>();
        if h.header.is_active() {
            h.header.set_active(false);
            (*h.header.loop_).remove_check(handle);
        }
    }
    0
}

/// # Safety
/// `loop_` must be an initialized `NativeLoop`; `handle` must point to writable `NativeAsync`.
pub(crate) unsafe fn uv_async_init(loop_: *mut c_void, handle: *mut c_void, cb: SimpleCb) -> i32 {
    if loop_.is_null() || handle.is_null() {
        return -EINVAL;
    }
    // SAFETY: Caller provides valid `NativeLoop` and `NativeAsync` storage.
    unsafe {
        let lp = loop_.cast::<NativeLoop>();
        let h = handle.cast::<NativeAsync>();
        NativeHandleHeader::init(&raw mut (*h).header, lp, UV_ASYNC);
        (&raw mut (*h).cb).write(Some(cb));
        (&raw mut (*h).pending).write(AtomicBool::new(false));
        (&raw mut (*h).sync).write(Mutex::new(Some((*lp).shared_sync())));
        (*h).header.set_active(true);
        (*lp).add_async(handle);
    }
    0
}

/// Thread-safe async wakeup (coalesced via `AtomicBool` + `Mutex`-guarded `Arc<Mutex<SharedLoopSync>>`).
///
/// # Safety
/// `handle` must point to an initialized, non-closed `NativeAsync`.
pub(crate) unsafe fn uv_async_send(handle: *mut c_void) -> i32 {
    if handle.is_null() {
        return -EINVAL;
    }
    // SAFETY: Caller guarantees `handle` is live until `close_cb` runs on the loop thread;
    // `header.flags` is atomic and `sync` is guarded by a `Mutex` so cloning the `Arc`
    // cannot race with `run_closing` taking it.
    unsafe {
        let h = &*handle.cast::<NativeAsync>();
        if h.header.is_closing() {
            return 0;
        }
        if !h.pending.swap(true, Ordering::AcqRel) {
            let sync = h
                .sync
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .as_ref()
                .map(Arc::clone);
            if let Some(sync) = sync {
                wake_shared(&sync);
            }
        }
    }
    0
}
