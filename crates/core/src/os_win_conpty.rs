//! Native Windows pseudoconsole lookup, process startup and attribute ownership.

#[path = "os_win_conpty_impl.rs"]
mod imp;
#[cfg(windows)]
#[path = "os_win_conpty_retired.rs"]
mod retired;

pub(crate) use imp::*;
