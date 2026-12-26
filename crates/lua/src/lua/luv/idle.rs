//! Rust `luv` idle handle (`uv_idle`).

use super::native as uv;
use super::{LuvStack, SafeMethod, handle};

pub(super) const FUNCTIONS: &[SafeMethod] = &[
    (c"new_idle", luv_new_idle),
    (c"idle_start", luv_idle_start),
    (c"idle_stop", luv_idle_stop),
];

pub(super) const METHODS: &[SafeMethod] = &[(c"start", luv_idle_start), (c"stop", luv_idle_stop)];

fn luv_new_idle(s: LuvStack) -> i32 {
    handle::new(s, uv::uv_idle_init)
}

fn luv_idle_start(s: LuvStack) -> i32 {
    handle::start_simple(s, uv::uv_idle_start)
}

fn luv_idle_stop(s: LuvStack) -> i32 {
    handle::run(s, uv::uv_idle_stop)
}
