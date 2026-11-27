use super::{
    EventCallback, HandleKind, close_handle, dispatch, fast_callback_boundary, ffi, handle_id,
    handle_ptr, is_closing_handle, register_handle, status, update_callback,
};
use crate::runtime_rs::uv::{error::UvResult, registry::HandleId};
use core::ffi::c_void;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) struct TimerId(HandleId);

const KIND: HandleKind = HandleKind::Timer;

pub(crate) fn timer_new() -> UvResult<TimerId> {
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

pub(crate) fn timer_start(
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

pub(crate) fn timer_again(id: TimerId) -> UvResult<()> {
    let timer = handle_ptr(id.0, KIND)?;
    // SAFETY: the registry keeps the active timer live.
    status(unsafe { ffi::uv_timer_again(timer) })
}

pub(crate) fn timer_stop(id: TimerId) -> UvResult<()> {
    let timer = handle_ptr(id.0, KIND)?;
    // SAFETY: the registry keeps the active timer live. The callback remains for timer_again.
    status(unsafe { ffi::uv_timer_stop(timer) })
}

pub(crate) fn timer_set_repeat(id: TimerId, repeat_ms: u64) -> UvResult<()> {
    let timer = handle_ptr(id.0, KIND)?;
    // SAFETY: the registry keeps the active timer live.
    unsafe { ffi::uv_timer_set_repeat(timer, repeat_ms) };
    Ok(())
}

pub(crate) fn timer_get_repeat(id: TimerId) -> UvResult<u64> {
    let timer = handle_ptr(id.0, KIND)?;
    // SAFETY: the registry keeps the active timer live.
    Ok(unsafe { ffi::uv_timer_get_repeat(timer) })
}

pub(crate) fn timer_due_in(id: TimerId) -> UvResult<u64> {
    let timer = handle_ptr(id.0, KIND)?;
    // SAFETY: the registry keeps the active timer live.
    Ok(unsafe { ffi::uv_timer_get_due_in(timer) })
}

pub(crate) fn timer_is_closing(id: TimerId) -> bool {
    is_closing_handle(id.0, KIND)
}

pub(crate) fn timer_close(id: TimerId) {
    close_handle(id.0, KIND);
}

pub(crate) fn timer_once(timeout_ms: u64, callback: impl FnOnce() + 'static) -> UvResult<TimerId> {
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
