//! Rust `luv` prepare handle (`uv_prepare`).

use crate::ffi::libuv;

use super::{HandleKind, LuvStack, SafeMethod, handle};

pub(super) const FUNCTIONS: &[SafeMethod] = &[
    (c"new_prepare", luv_new_prepare),
    (c"prepare_start", luv_prepare_start),
    (c"prepare_stop", luv_prepare_stop),
];

pub(super) const METHODS: &[SafeMethod] =
    &[(c"start", luv_prepare_start), (c"stop", luv_prepare_stop)];

fn luv_new_prepare(s: LuvStack) -> i32 {
    handle::init_simple_handle(s, HandleKind::Prepare, libuv::uv_prepare_init)
}

fn luv_prepare_start(s: LuvStack) -> i32 {
    crate::event::loop_state::see_every_turn();
    handle::start_simple_handle(s, HandleKind::Prepare, libuv::uv_prepare_start)
}

fn luv_prepare_stop(s: LuvStack) -> i32 {
    handle::run_handle_op(s, HandleKind::Prepare, libuv::uv_prepare_stop)
}
