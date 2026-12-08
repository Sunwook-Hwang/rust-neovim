//! Lua filesystem poll watchers following luv 1.52.1-0.

use super::{CallbackSlot, HandleKind, LuvStack, RawHandle, SafeMethod, handle, stat::push_stat};
use crate::{filesystem::Stat, runtime_rs::uv::luv_watch as uv};

const KIND: HandleKind = HandleKind::FsPoll;

fn new(s: LuvStack) -> i32 {
    handle::init_simple_handle(s, KIND, uv::fs_poll_init)
}

unsafe extern "C-unwind" fn callback(
    h: RawHandle,
    status: i32,
    previous: *const Stat,
    current: *const Stat,
) {
    // SAFETY: Libuv passes live watcher data and nullable snapshots valid
    // through this callback. Lua receives copies of their fields.
    unsafe {
        let data = handle::data(h);
        let l = (*(*data).ctx).state;
        let s = LuvStack::from_raw(l);
        s.push_status(status);
        for stat in [previous, current] {
            if let Some(stat) = stat.as_ref() {
                push_stat(s, stat);
            } else {
                s.push_nil();
            }
        }
        handle::call_callback(data, CallbackSlot::Event, 3);
    }
}

fn start(s: LuvStack) -> i32 {
    let interval = s.check_integer(3) as u32;
    let h = handle::check_kind(s, 1, KIND);
    let path = s.check_cstr_ptr(2);
    // SAFETY: `check_kind` validated `h` and `path` is a NUL-terminated Lua string rooted on stack.
    let status = unsafe {
        handle::set_callback(s.raw(), handle::data(h), CallbackSlot::Event, 4);
        uv::fs_poll_start(h, callback, path.cast(), interval)
    };
    s.push_result(status)
}

fn stop(s: LuvStack) -> i32 {
    handle::run_handle_op(s, KIND, uv::fs_poll_stop)
}

fn getpath(s: LuvStack) -> i32 {
    handle::run_handle_path_query::<{ uv::PATH_CAPACITY }>(s, KIND, uv::fs_poll_path)
}

pub(super) const FUNCTIONS: &[SafeMethod] = &[
    (c"new_fs_poll", new),
    (c"fs_poll_start", start),
    (c"fs_poll_stop", stop),
    (c"fs_poll_getpath", getpath),
];
pub(super) const METHODS: &[SafeMethod] =
    &[(c"start", start), (c"stop", stop), (c"getpath", getpath)];
