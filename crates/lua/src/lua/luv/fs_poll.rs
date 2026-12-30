//! Lua filesystem poll watchers following luv 1.52.1-0.

use super::handle::HandleData;
use super::native::{self as uv, FsPoll, Native, OnFsPoll};
use super::{CallbackSlot, LuvStack, SafeMethod, handle, stat::push_stat};
use crate::filesystem::Stat;

fn new(s: LuvStack) -> i32 {
    handle::new(s, uv::uv_fs_poll_init)
}

extern "C-unwind" fn callback(
    h: Native<'_, FsPoll>,
    status: i32,
    previous: Option<&Stat>,
    current: Option<&Stat>,
) {
    let Some(data) = HandleData::of(h) else {
        return;
    };
    let ctx = data.ctx();
    let s = ctx.state;
    s.push_status(status);
    for stat in [previous, current] {
        match stat {
            Some(stat) => push_stat(s, stat),
            None => s.push_nil(),
        }
    }
    data.call_callback_with(ctx, CallbackSlot::Event, 3);
}

fn start(s: LuvStack) -> i32 {
    let interval = |s: LuvStack| s.check_integer(3) as u32;
    handle::start_path_watcher(s, callback as OnFsPoll, interval, uv::uv_fs_poll_start)
}

fn stop(s: LuvStack) -> i32 {
    handle::run(s, uv::uv_fs_poll_stop)
}

fn getpath(s: LuvStack) -> i32 {
    handle::push_path(s, uv::uv_fs_poll_getpath)
}

pub(super) const FUNCTIONS: &[SafeMethod] = &[
    (c"new_fs_poll", new),
    (c"fs_poll_start", start),
    (c"fs_poll_stop", stop),
    (c"fs_poll_getpath", getpath),
];
pub(super) const METHODS: &[SafeMethod] =
    &[(c"start", start), (c"stop", stop), (c"getpath", getpath)];
