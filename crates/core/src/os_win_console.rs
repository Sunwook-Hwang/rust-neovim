//! Windows console attachment, terminal detection and saved window state.

#[path = "os_win_console_impl.rs"]
mod imp;
#[cfg(windows)]
#[path = "os_win_console_retired.rs"]
mod retired;

pub(crate) use imp::*;
