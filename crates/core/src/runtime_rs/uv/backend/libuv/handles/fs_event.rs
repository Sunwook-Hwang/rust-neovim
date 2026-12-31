use super::{
    EventCallback, HandleKind, close_handle, dispatch, fast_callback_boundary,
    ffi::{FsEvent, Native, OpenHandle},
    handle_id, register_handle, status, update_callback, with_active_native,
};
use crate::runtime_rs::uv::{error::UvResult, registry::HandleId};
use core::ffi::CStr;
use reovim_base::cstr_arg::CStrArg;

/// A watch that runs until [`watch_stop`].
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct FsWatchId(HandleId);

const KIND: HandleKind = HandleKind::FsEvent;

extern "C" fn changed(
    handle: Native<'_, FsEvent>,
    name: Option<CStrArg<'_>>,
    _events: i32,
    status: i32,
) {
    fast_callback_boundary(|| {
        let Some(id) = handle_id(handle.any()) else {
            return;
        };
        // After an error anything may have changed.
        let name = name.filter(|_| status == 0).map(CStrArg::text);
        dispatch(
            id,
            KIND,
            |entry| &mut entry.event,
            |event| {
                if let EventCallback::FsEvent(callback) = event {
                    callback(name);
                }
            },
        );
    });
}

/// Calls `callback` with the name of each entry of the folder `path` that changes, or with that of the file `path`
/// itself. The name is `None` when the system does not tell it.
pub fn watch_path(
    path: &CStr,
    callback: impl FnMut(Option<&CStr>) + 'static,
) -> UvResult<FsWatchId> {
    let id = register_handle::<FsEvent>(OpenHandle::init_fs_event)?;
    let started = with_active_native::<FsEvent, _>(id, |handle| handle.start(changed, path))
        .and_then(status)
        .and_then(|()| {
            update_callback(
                id,
                KIND,
                |entry| &mut entry.event,
                Some(EventCallback::FsEvent(Box::new(callback))),
            )
        });
    if started.is_err() {
        close_handle(id, KIND);
    }
    started.map(|()| FsWatchId(id))
}

pub fn watch_stop(id: FsWatchId) {
    close_handle(id.0, KIND);
}
