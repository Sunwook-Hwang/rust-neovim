//! Watches of files and folders delivering callbacks on the editor loop.

pub use super::backend::libuv::handles::fs_event::{FsWatchId, watch_path, watch_stop};
