use super::{
    EventCallback, HandleKind, close_handle, close_handle_then, dispatch, fast_callback_boundary,
    ffi, handle_id, handle_ptr, register_handle, status, update_callback,
};
use crate::runtime_rs::uv::{error::UvResult, registry::HandleId};
use core::ffi::c_void;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct TimerId(HandleId);

const KIND: HandleKind = HandleKind::Timer;

pub fn timer_new() -> UvResult<TimerId> {
    register_handle(KIND, |loop_, timer| {
        // SAFETY: register_handle provides a live loop and stable timer storage.
        unsafe { ffi::uv_timer_init(loop_, timer) }
    })
    .map(TimerId)
}

unsafe extern "C" fn tick(timer: *mut c_void) {
    fast_callback_boundary(|| {
        // SAFETY: libuv passed our initialized handle and its stored ID.
        let Some(id) = (unsafe { handle_id(timer) }) else {
            return;
        };
        dispatch(
            id,
            KIND,
            |entry| &mut entry.event,
            |event| {
                if let EventCallback::Timer(callback) = event {
                    callback();
                }
            },
        );
    });
}

pub fn timer_start(
    id: TimerId,
    timeout_ms: u64,
    repeat_ms: u64,
    callback: impl FnMut() + 'static,
) -> UvResult<()> {
    let timer = handle_ptr(id.0, KIND)?;
    // SAFETY: the registry keeps the active timer live and libuv defers tick to the main loop.
    status(unsafe { ffi::uv_timer_start(timer, tick, timeout_ms, repeat_ms) })?;
    update_callback(
        id.0,
        KIND,
        |entry| &mut entry.event,
        Some(EventCallback::Timer(Box::new(callback))),
    )
}

pub fn timer_stop(id: TimerId) -> UvResult<()> {
    let timer = handle_ptr(id.0, KIND)?;
    // SAFETY: the registry keeps the timer live.
    status(unsafe { ffi::uv_timer_stop(timer) })?;
    update_callback(id.0, KIND, |entry| &mut entry.event, None)
}

/// The milliseconds until the timer runs: 0 for a timer that does not run or is due.
pub fn timer_due_in(id: TimerId) -> u64 {
    handle_ptr(id.0, KIND).map_or(0, |timer| {
        // SAFETY: the registry keeps the timer live.
        unsafe { ffi::uv_timer_get_due_in(timer) }
    })
}

pub fn timer_close(id: TimerId) {
    close_handle(id.0, KIND);
}

/// Closes the timer and runs `closed` from the loop when libuv has let go of it.
pub fn timer_close_then(id: TimerId, closed: impl FnOnce() + 'static) {
    close_handle_then(id.0, KIND, Box::new(closed));
}

pub fn timer_once(timeout_ms: u64, callback: impl FnOnce() + 'static) -> UvResult<TimerId> {
    let id = timer_new()?;
    let mut callback = Some(callback);
    let result = timer_start(id, timeout_ms, 0, move || {
        timer_close(id);
        if let Some(callback) = callback.take() {
            callback();
        }
    });
    if result.is_err() {
        timer_close(id);
    }
    result.map(|()| id)
}
