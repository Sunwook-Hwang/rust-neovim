//! Rust `luv` timer handle (`uv_timer`).

use crate::ffi::libuv;

use super::{CallbackSlot, HandleKind, LuvStack, SafeMethod, handle};

pub(super) const FUNCTIONS: &[SafeMethod] = &[
    (c"new_timer", luv_new_timer),
    (c"timer_start", luv_timer_start),
    (c"timer_stop", luv_timer_stop),
    (c"timer_again", luv_timer_again),
    (c"timer_set_repeat", luv_timer_set_repeat),
    (c"timer_get_repeat", luv_timer_get_repeat),
    (c"timer_get_due_in", luv_timer_get_due_in),
];

pub(super) const METHODS: &[SafeMethod] = &[
    (c"start", luv_timer_start),
    (c"stop", luv_timer_stop),
    (c"again", luv_timer_again),
    (c"set_repeat", luv_timer_set_repeat),
    (c"get_repeat", luv_timer_get_repeat),
    (c"get_due_in", luv_timer_get_due_in),
];

fn luv_new_timer(s: LuvStack) -> i32 {
    handle::init_simple_handle(s, HandleKind::Timer, libuv::uv_timer_init)
}

fn luv_timer_start(s: LuvStack) -> i32 {
    let timeout = s.check_integer(2) as u64;
    let repeat = s.check_integer(3) as u64;
    // SAFETY: `handle::check_kind` validates `uv_timer` before setting its callback and starting it.
    let ret = unsafe {
        let raw = handle::check_kind(s, 1, HandleKind::Timer);
        handle::set_callback(s, &mut *handle::data(raw), CallbackSlot::Event, 4);
        libuv::uv_timer_start(raw, handle::simple_event_cb, timeout, repeat)
    };
    s.push_result(ret)
}

fn luv_timer_stop(s: LuvStack) -> i32 {
    handle::run_handle_op(s, HandleKind::Timer, libuv::uv_timer_stop)
}

fn luv_timer_again(s: LuvStack) -> i32 {
    handle::run_handle_op(s, HandleKind::Timer, libuv::uv_timer_again)
}

fn luv_timer_set_repeat(s: LuvStack) -> i32 {
    let repeat = s.check_integer(2) as u64;
    // SAFETY: `handle::check_kind` validates `uv_timer`.
    unsafe {
        let raw = handle::check_kind(s, 1, HandleKind::Timer);
        libuv::uv_timer_set_repeat(raw, repeat);
    }
    0
}

fn timer_u64_query(s: LuvStack, due_in: bool) -> i32 {
    let raw = handle::check_kind(s, 1, HandleKind::Timer);
    // SAFETY: `handle::check_kind` validates `uv_timer`.
    let value = unsafe {
        if due_in {
            libuv::uv_timer_get_due_in(raw)
        } else {
            libuv::uv_timer_get_repeat(raw)
        }
    };
    s.push_integer(value as isize);
    1
}

fn luv_timer_get_repeat(s: LuvStack) -> i32 {
    timer_u64_query(s, false)
}

fn luv_timer_get_due_in(s: LuvStack) -> i32 {
    timer_u64_query(s, true)
}
