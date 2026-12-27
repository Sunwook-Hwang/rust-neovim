//! A handle with which other threads wake the main loop.

use super::{
    EventCallback, HandleKind, dispatch, fast_callback_boundary, ffi, handle_id, register_handle,
    update_callback, with_active,
};
use crate::runtime_rs::uv::error::UvResult;
use core::{ffi::c_void, ptr::NonNull};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

const KIND: HandleKind = HandleKind::Async;

/// The address of a `uv_async_t` that is open.
struct OpenAsync(NonNull<c_void>);

// SAFETY: `uv_async_send` is the one function of libuv that any thread may call, and `Waker::wake` calls no other.
unsafe impl Send for OpenAsync {}

/// Wakes the main loop from any thread. The registry takes the address out before it closes the handle, so that a
/// waker that lives longer does nothing.
#[derive(Clone)]
pub struct Waker(Arc<Mutex<Option<OpenAsync>>>);

impl Waker {
    fn target(&self) -> MutexGuard<'_, Option<OpenAsync>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn wake(&self) {
        if let Some(handle) = &*self.target() {
            // SAFETY: the handle is open while its address is here, and the lock keeps it here during the call.
            unsafe { ffi::uv_async_send(handle.0.as_ptr()) };
        }
    }

    pub(super) fn disarm(&self) {
        *self.target() = None;
    }
}

unsafe extern "C" fn woken(handle: *mut c_void) {
    fast_callback_boundary(|| {
        // SAFETY: libuv passed our initialized handle and its stored ID.
        let Some(id) = (unsafe { handle_id(handle) }) else {
            return;
        };
        dispatch(
            id,
            KIND,
            |entry| &mut entry.event,
            |event| {
                if let EventCallback::Wakeup(callback) = event {
                    callback();
                }
            },
        );
    });
}

/// Calls `callback` in the main loop after each wake, once for wakes that come together. The handle lives until the
/// loop closes.
pub fn wakeup(callback: impl FnMut() + 'static) -> UvResult<Waker> {
    let id = register_handle(KIND, |loop_, handle| {
        // SAFETY: register_handle provides a live loop and stable storage.
        unsafe { ffi::uv_async_init(loop_, handle, woken) }
    })?;
    let event = EventCallback::Wakeup(Box::new(callback));
    update_callback(id, KIND, |entry| &mut entry.event, Some(event))?;
    with_active(id, KIND, |entry| {
        let target = NonNull::new(entry.raw.ptr()).map(OpenAsync);
        entry
            .waker
            .insert(Waker(Arc::new(Mutex::new(target))))
            .clone()
    })
}
