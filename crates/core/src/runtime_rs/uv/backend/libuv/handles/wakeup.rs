//! A handle with which other threads wake the main loop.

use super::{
    EventCallback, HandleKind, HandleMeta, dispatch, fast_callback_boundary,
    ffi::{self, Async, Native, OpenHandle},
    handle_id, register_handle, update_callback, with_active,
};
use crate::runtime_rs::uv::error::UvResult;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

const KIND: HandleKind = HandleKind::Async;

/// The address of a `uv_async_t` that is open.
struct OpenAsync(Native<'static, Async>);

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
            ffi::uv_async_send_typed(handle.0);
        }
    }

    pub(super) fn disarm(&self) {
        *self.target() = None;
    }
}

extern "C" fn woken(handle: Native<'_, Async>) {
    fast_callback_boundary(|| {
        let Some(id) = handle_id(handle.any()) else {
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
    let id = register_handle::<Async>(|loop_| OpenHandle::init_async(loop_, woken))?;
    let event = EventCallback::Wakeup(Box::new(callback));
    update_callback(id, KIND, |entry| &mut entry.event, Some(event))?;
    with_active(id, KIND, |entry| {
        let handle = entry
            .handle
            .as_ref()
            .and_then(Async::borrow_live)
            .expect("active async handle");
        // SAFETY: `entry` is an active `uv_async_t` and `begin_close` disarms the mutex before
        // calling `uv_close`, so the handle is open for every call under the lock.
        let target = Some(OpenAsync(unsafe { handle.detach_async() }));
        entry
            .waker
            .insert(Waker(Arc::new(Mutex::new(target))))
            .clone()
    })
}
