//! Main event loop timers with a typed, generation-checked identity.

pub use super::backend::libuv::handles::timer::{
    TimerId, timer_close, timer_new, timer_once, timer_start,
};
