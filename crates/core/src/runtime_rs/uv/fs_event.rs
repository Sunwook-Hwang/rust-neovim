//! Filesystem change notifications on the main event loop.

pub(crate) use super::backend::libuv::handles::fs_event::{
    FsEventFlags, FsEventId, FsEventKind, FsEventResult, fs_event_close, fs_event_getpath,
    fs_event_is_closing, fs_event_new, fs_event_start, fs_event_stop,
};
