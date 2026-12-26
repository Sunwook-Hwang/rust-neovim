//! Rust `luv` prepare handle (`uv_prepare`).

use super::native as uv;
use super::{LuvStack, SafeMethod, handle};

pub(super) const FUNCTIONS: &[SafeMethod] = &[
    (c"new_prepare", luv_new_prepare),
    (c"prepare_start", luv_prepare_start),
    (c"prepare_stop", luv_prepare_stop),
];

pub(super) const METHODS: &[SafeMethod] =
    &[(c"start", luv_prepare_start), (c"stop", luv_prepare_stop)];

fn luv_new_prepare(s: LuvStack) -> i32 {
    handle::new_turn(s, uv::uv_prepare_init)
}

fn luv_prepare_start(s: LuvStack) -> i32 {
    handle::start_simple(s, uv::uv_prepare_start)
}

fn luv_prepare_stop(s: LuvStack) -> i32 {
    handle::run(s, uv::uv_prepare_stop)
}
