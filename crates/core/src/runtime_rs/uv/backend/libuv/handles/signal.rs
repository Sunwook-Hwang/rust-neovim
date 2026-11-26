use super::{
    EventCallback, HandleKind, close_handle, dispatch, fast_callback_boundary, ffi, handle_id,
    handle_ptr, register_handle, status, update_callback,
};
use crate::runtime_rs::uv::{error::UvResult, registry::HandleId};
use core::ffi::c_void;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) struct SignalId(HandleId);

const KIND: HandleKind = HandleKind::Signal;

pub(crate) fn signal_new() -> UvResult<SignalId> {
    register_handle(KIND, |loop_, handle| {
        // SAFETY: register_handle provides a live loop and stable signal storage.
        unsafe { ffi::uv_signal_init(loop_, handle) }
    })
    .map(SignalId)
}

unsafe extern "C" fn received(handle: *mut c_void, signum: i32) {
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
                if let EventCallback::Signal(callback) = event {
                    callback(signum);
                }
            },
        );
    });
}

pub(crate) fn signal_start(
    id: SignalId,
    signum: i32,
    callback: impl FnMut(i32) + 'static,
) -> UvResult<()> {
    let handle = handle_ptr(id.0, KIND)?;
    // SAFETY: the registry keeps the signal live and its callback runs on the main loop.
    status(unsafe { ffi::uv_signal_start(handle, received, signum) })?;
    update_callback(
        id.0,
        KIND,
        |entry| &mut entry.event,
        Some(EventCallback::Signal(Box::new(callback))),
    )
}

pub(crate) fn signal_stop(id: SignalId) -> UvResult<()> {
    let handle = handle_ptr(id.0, KIND)?;
    // SAFETY: the registry keeps the signal live.
    status(unsafe { ffi::uv_signal_stop(handle) })?;
    update_callback(id.0, KIND, |entry| &mut entry.event, None)
}

pub(crate) fn signal_close(id: SignalId) {
    close_handle(id.0, KIND);
}
