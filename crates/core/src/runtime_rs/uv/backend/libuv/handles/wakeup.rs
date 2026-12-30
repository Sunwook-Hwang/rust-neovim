//! A handle with which other threads wake the main loop.

use super::{
    EventCallback, HandleKind, dispatch, fast_callback_boundary,
    ffi::{Async, AsyncHandle, Native},
    handle_id, register_async, update_callback,
};
use crate::runtime_rs::uv::error::UvResult;

pub use super::ffi::AsyncWaker as Waker;

const KIND: HandleKind = HandleKind::Async;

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
    let (id, waker) = register_async(|loop_| AsyncHandle::init(loop_, woken))?;
    let event = EventCallback::Wakeup(Box::new(callback));
    update_callback(id, KIND, |entry| &mut entry.event, Some(event))?;
    Ok(waker)
}
