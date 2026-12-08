//! Lua filesystem poll watchers following luv 1.52.1-0.

use super::{
    CallbackSlot, HandleKind, LuvStack, RawHandle, SafeMethod, handle, push_status, stat::push_stat,
};
use crate::{ffi::luajit as lua, filesystem::Stat, runtime_rs::uv::luv_watch as uv};
use core::ptr;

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
        push_status(l, status);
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
    // SAFETY: Lua validates the stack arguments; the path remains live through the call.
    let status = unsafe {
        let h = handle::check_kind(s.raw(), 1, KIND);
        let path = lua::luaL_checklstring(s.raw(), 2, ptr::null_mut());
        handle::set_callback(s.raw(), handle::data(h), CallbackSlot::Event, 4);
        uv::fs_poll_start(h, callback, path.cast(), interval)
    };
    s.push_result(status)
}

fn stop(s: LuvStack) -> i32 {
    // SAFETY: check_kind returns a live filesystem poll handle or raises a Lua error.
    let status = unsafe { uv::fs_poll_stop(handle::check_kind(s.raw(), 1, KIND)) };
    s.push_result(status)
}

fn getpath(s: LuvStack) -> i32 {
    let mut path = [0; uv::PATH_CAPACITY];
    // SAFETY: check_kind validates h; libuv returns the initialized byte count on success.
    match unsafe { uv::fs_poll_path(handle::check_kind(s.raw(), 1, KIND), &mut path) } {
        Ok(len) => {
            s.push_bytes(&path[..len]);
            1
        }
        Err(status) => s.push_error(status),
    }
}

pub(super) const FUNCTIONS: &[SafeMethod] = &[
    (c"new_fs_poll", new),
    (c"fs_poll_start", start),
    (c"fs_poll_stop", stop),
    (c"fs_poll_getpath", getpath),
];
pub(super) const METHODS: &[SafeMethod] =
    &[(c"start", start), (c"stop", stop), (c"getpath", getpath)];
