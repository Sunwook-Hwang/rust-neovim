//! Signal watchers delivering callbacks on the editor loop.

pub(crate) use super::backend::libuv::handles::signal::{
    SignalId, signal_close, signal_new, signal_start, signal_stop,
};
