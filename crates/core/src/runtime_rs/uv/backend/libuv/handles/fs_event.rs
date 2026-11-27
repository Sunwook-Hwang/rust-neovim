use super::ffi;
use super::{
    EventCallback, HandleKind, INVALID, close_handle, dispatch, fast_callback_boundary, handle_id,
    handle_ptr, is_closing_handle, register_handle, status, update_callback,
};
use crate::runtime_rs::uv::{error::UvResult, registry::HandleId};
use core::ffi::{CStr, c_char, c_void};
use std::{
    ffi::{CString, OsString},
    path::Path,
};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) struct FsEventId(HandleId);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct FsEventFlags {
    pub(crate) watch_entry: bool,
    pub(crate) stat: bool,
    pub(crate) recursive: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct FsEventKind {
    pub(crate) rename: bool,
    pub(crate) change: bool,
}

pub(crate) type FsEventResult = UvResult<(Option<OsString>, FsEventKind)>;

const KIND: HandleKind = HandleKind::FsEvent;

pub(crate) fn fs_event_new() -> UvResult<FsEventId> {
    register_handle(KIND, |loop_, handle| {
        // SAFETY: register_handle provides a live loop and stable watcher storage.
        unsafe { ffi::uv_fs_event_init(loop_, handle) }
    })
    .map(FsEventId)
}

#[cfg(unix)]
fn native_filename(name: &CStr) -> OsString {
    use std::os::unix::ffi::OsStrExt as _;
    std::ffi::OsStr::from_bytes(name.to_bytes()).to_owned()
}

#[cfg(windows)]
fn native_filename(name: &CStr) -> OsString {
    name.to_string_lossy().into_owned().into()
}

fn path_to_cstring(path: &Path) -> UvResult<CString> {
    #[cfg(unix)]
    let bytes = {
        use std::os::unix::ffi::OsStrExt as _;
        path.as_os_str().as_bytes()
    };
    #[cfg(windows)]
    let bytes = path.to_str().ok_or(INVALID)?.as_bytes();
    CString::new(bytes).map_err(|_| INVALID)
}

unsafe extern "C" fn changed(handle: *mut c_void, filename: *const c_char, events: i32, code: i32) {
    fast_callback_boundary(|| {
        // SAFETY: libuv invokes this with our initialized handle.
        let Some(id) = (unsafe { handle_id(handle) }) else {
            return;
        };
        let result = status(code).map(|()| {
            let name = (!filename.is_null()).then(|| {
                // SAFETY: the optional filename is a C string borrowed for this callback.
                native_filename(unsafe { CStr::from_ptr(filename) })
            });
            (
                name,
                FsEventKind {
                    rename: events & 1 != 0,
                    change: events & 2 != 0,
                },
            )
        });
        dispatch(
            id,
            KIND,
            |entry| &mut entry.event,
            |event| {
                if let EventCallback::FsEvent(callback) = event {
                    callback(result);
                }
            },
        );
    });
}

pub(crate) fn fs_event_start(
    id: FsEventId,
    path: &Path,
    flags: FsEventFlags,
    callback: impl FnMut(FsEventResult) + 'static,
) -> UvResult<()> {
    let handle = handle_ptr(id.0, KIND)?;
    let path = path_to_cstring(path)?;
    let flags =
        u32::from(flags.watch_entry) | u32::from(flags.stat) << 1 | u32::from(flags.recursive) << 2;
    // SAFETY: the registry owns the handle, and libuv consumes this C string during start.
    status(unsafe { ffi::uv_fs_event_start(handle, changed, path.as_ptr(), flags) })?;
    update_callback(
        id.0,
        KIND,
        |entry| &mut entry.event,
        Some(EventCallback::FsEvent(Box::new(callback))),
    )
}

pub(crate) fn fs_event_stop(id: FsEventId) -> UvResult<()> {
    let handle = handle_ptr(id.0, KIND)?;
    // SAFETY: the registry owns the active handle.
    status(unsafe { ffi::uv_fs_event_stop(handle) })?;
    update_callback(id.0, KIND, |entry| &mut entry.event, None)
}

pub(crate) fn fs_event_getpath(id: FsEventId) -> UvResult<Vec<u8>> {
    let handle = handle_ptr(id.0, KIND)?;
    let mut size = 4096usize;
    let mut buf = vec![0u8; size];
    // SAFETY: the registry owns the active handle and `buf` has `size` writable bytes.
    let code = unsafe { ffi::uv_fs_event_getpath(handle, buf.as_mut_ptr().cast(), &mut size) };
    status(code)?;
    buf.truncate(size);
    Ok(buf)
}

pub(crate) fn fs_event_is_closing(id: FsEventId) -> bool {
    is_closing_handle(id.0, KIND)
}

pub(crate) fn fs_event_close(id: FsEventId) {
    close_handle(id.0, KIND);
}
