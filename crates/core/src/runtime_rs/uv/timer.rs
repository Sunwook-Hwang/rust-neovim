//! Main event loop timers with a typed, generation-checked identity.

pub use super::backend::libuv::handles::timer::{
    TimerId, timer_close, timer_close_then, timer_due_in, timer_new, timer_once, timer_start,
    timer_stop,
};
