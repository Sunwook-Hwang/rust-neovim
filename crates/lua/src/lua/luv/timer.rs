//! Rust `luv` timer handle (`uv_timer`).

use super::native as uv;
use super::{CallbackSlot, LuvStack, SafeMethod, handle};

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
    handle::new(s, uv::uv_timer_init)
}

fn luv_timer_start(s: LuvStack) -> i32 {
    let timer = handle::check(s, 1);
    let timeout = s.check_integer(2) as u64;
    let repeat = s.check_integer(3) as u64;
    handle::set_callback(s, &timer, CallbackSlot::Event, 4);
    let callback = handle::simple_event_cb;
    s.push_result(uv::uv_timer_start(
        timer.native(),
        callback,
        timeout,
        repeat,
    ))
}

fn luv_timer_stop(s: LuvStack) -> i32 {
    handle::run(s, uv::uv_timer_stop)
}

fn luv_timer_again(s: LuvStack) -> i32 {
    handle::run(s, uv::uv_timer_again)
}

fn luv_timer_set_repeat(s: LuvStack) -> i32 {
    let repeat = |s: LuvStack| s.check_integer(2) as u64;
    handle::call_arg(s, repeat, uv::uv_timer_set_repeat);
    0
}

fn luv_timer_get_repeat(s: LuvStack) -> i32 {
    handle::integer(s, uv::uv_timer_get_repeat, |v| v as isize)
}

fn luv_timer_get_due_in(s: LuvStack) -> i32 {
    handle::integer(s, uv::uv_timer_get_due_in, |v| v as isize)
}
