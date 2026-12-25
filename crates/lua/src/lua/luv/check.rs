//! Rust `luv` check handle (`uv_check`).

use crate::ffi::libuv;

use super::{HandleKind, LuvStack, SafeMethod, handle};

pub(super) const FUNCTIONS: &[SafeMethod] = &[
    (c"new_check", luv_new_check),
    (c"check_start", luv_check_start),
    (c"check_stop", luv_check_stop),
];

pub(super) const METHODS: &[SafeMethod] = &[(c"start", luv_check_start), (c"stop", luv_check_stop)];

fn luv_new_check(s: LuvStack) -> i32 {
    handle::init_simple_handle(s, HandleKind::Check, libuv::uv_check_init)
}

fn luv_check_start(s: LuvStack) -> i32 {
    crate::event::loop_state::see_every_turn();
    handle::start_simple_handle(s, HandleKind::Check, libuv::uv_check_start)
}

fn luv_check_stop(s: LuvStack) -> i32 {
    handle::run_handle_op(s, HandleKind::Check, libuv::uv_check_stop)
}
