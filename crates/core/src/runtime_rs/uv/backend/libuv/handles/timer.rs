use super::{
    EventCallback, HandleKind, close_handle, close_handle_then, dispatch, fast_callback_boundary,
    ffi::{self, Native, Timer},
    handle_id, register_handle, status, update_callback, with_active_native,
};
use crate::runtime_rs::uv::{error::UvResult, registry::HandleId};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct TimerId(HandleId);

const KIND: HandleKind = HandleKind::Timer;

pub fn timer_new() -> UvResult<TimerId> {
    register_handle::<Timer>(|loop_, timer| ffi::uv_timer_init(loop_, timer)).map(TimerId)
}

extern "C" fn tick(timer: Native<'_, Timer>) {
    fast_callback_boundary(|| {
        let Some(id) = handle_id(timer.any()) else {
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
    let code = with_active_native::<Timer, _>(id.0, |timer| {
        ffi::uv_timer_start(timer, tick, timeout_ms, repeat_ms)
    })?;
    status(code)?;
    update_callback(
        id.0,
        KIND,
        |entry| &mut entry.event,
        Some(EventCallback::Timer(Box::new(callback))),
    )
}

pub fn timer_stop(id: TimerId) -> UvResult<()> {
    let code = with_active_native::<Timer, _>(id.0, |timer| ffi::uv_timer_stop(timer))?;
    status(code)?;
    update_callback(id.0, KIND, |entry| &mut entry.event, None)
}

/// The milliseconds until the timer runs: 0 for a timer that does not run or is due.
pub fn timer_due_in(id: TimerId) -> u64 {
    with_active_native::<Timer, _>(id.0, |timer| ffi::uv_timer_get_due_in(timer)).unwrap_or(0)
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
