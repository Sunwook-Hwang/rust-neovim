use super::{
    EventCallback, HandleKind, close_handle, dispatch, fast_callback_boundary,
    ffi::{self, Native, OpenHandle, Signal},
    handle_id, register_handle, status, update_callback, with_active_native,
};
use crate::runtime_rs::uv::{error::UvResult, registry::HandleId};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct SignalId(HandleId);

const KIND: HandleKind = HandleKind::Signal;

pub fn signal_new() -> UvResult<SignalId> {
    register_handle::<Signal>(OpenHandle::init_signal).map(SignalId)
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
    let code = with_active_native::<Signal, _>(id.0, |handle| handle.start(received, signum))?;
    status(code)?;
    update_callback(
        id.0,
        KIND,
        |entry| &mut entry.event,
        Some(EventCallback::Signal(Box::new(callback))),
    )
}

pub fn signal_stop(id: SignalId) -> UvResult<()> {
    let code = with_active_native::<Signal, _>(id.0, |handle| ffi::uv_signal_stop(handle))?;
    status(code)?;
    update_callback(id.0, KIND, |entry| &mut entry.event, None)
}

pub fn signal_close(id: SignalId) {
    close_handle(id.0, KIND);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_handle_that_closes_is_not_started_again() {
        let mut owner = ffi::OwnedLoop::new().unwrap();
        let signal = OpenHandle::init_signal(owner.as_loop()).unwrap();
        let handle = signal.as_native();
        assert_eq!(handle.start(received, 1), 0);
        assert!(handle.close(None));
        assert!(!handle.close(None));
        assert_ne!(handle.start(received, 1), 0);
        assert_eq!(owner.run(0), 0);
        assert_eq!(owner.close(), 0);
    }
}
