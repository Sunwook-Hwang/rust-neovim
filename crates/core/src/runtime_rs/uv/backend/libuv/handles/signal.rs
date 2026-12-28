use super::{
    EventCallback, HandleKind, close_handle, dispatch, fast_callback_boundary,
    ffi::{self, Native, Signal},
    handle_id, register_handle, status, update_callback, with_active_open,
};
use crate::runtime_rs::uv::{error::UvResult, registry::HandleId};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct SignalId(HandleId);

const KIND: HandleKind = HandleKind::Signal;

pub fn signal_new() -> UvResult<SignalId> {
    register_handle::<Signal>(|loop_, handle| ffi::uv_signal_init(loop_, handle)).map(SignalId)
}

extern "C" fn received(handle: Native<'_, Signal>, signum: i32) {
    fast_callback_boundary(|| {
        let Some(id) = handle_id(handle.any()) else {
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

pub fn signal_start(
    id: SignalId,
    signum: i32,
    callback: impl FnMut(i32) + 'static,
) -> UvResult<()> {
    let code = with_active_open::<Signal, _>(id.0, |handle| {
        ffi::uv_signal_start(handle, received, signum)
    })?;
    status(code)?;
    update_callback(
        id.0,
        KIND,
        |entry| &mut entry.event,
        Some(EventCallback::Signal(Box::new(callback))),
    )
}

pub fn signal_stop(id: SignalId) -> UvResult<()> {
    let code = with_active_open::<Signal, _>(id.0, |handle| ffi::uv_signal_stop(handle))?;
    status(code)?;
    update_callback(id.0, KIND, |entry| &mut entry.event, None)
}

pub fn signal_close(id: SignalId) {
    close_handle(id.0, KIND);
}
