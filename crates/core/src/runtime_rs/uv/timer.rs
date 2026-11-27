//! Main event loop timers with a typed, generation-checked identity.

pub(crate) use super::backend::libuv::handles::timer::{
    TimerId, timer_again, timer_close, timer_due_in, timer_get_repeat, timer_is_closing, timer_new,
    timer_once, timer_set_repeat, timer_start, timer_stop,
};
