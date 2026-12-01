//! Lua filesystem poll watchers following luv 1.52.1-0.

use super::{
    CallbackSlot, HandleKind, Method, RawHandle, context, error, handle, push_status,
    register_functions, result, stat::push_stat,
};
use crate::{
    ffi::luajit as lua, filesystem::Stat, lua::converter::State, runtime_rs::uv::luv_watch as uv,
};
use core::ptr;

const KIND: HandleKind = HandleKind::FsPoll;

unsafe extern "C-unwind" fn new(l: *mut State) -> i32 {
    // SAFETY: Lua owns l and the top userdata; failed initialization transfers no libuv ownership.
    unsafe {
        let ctx = context(l);
        let h = handle::alloc(l, KIND);
        let status = uv::fs_poll_init((*ctx).loop_, h);
        if status < 0 {
            handle::discard_uninitialized(l, h);
            return error(l, status);
        }
        handle::setup(l, ctx, h, KIND);
        1
    }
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
        push_status(l, status);
        for stat in [previous, current] {
            if let Some(stat) = stat.as_ref() {
                push_stat(l, stat);
            } else {
                lua::lua_pushnil(l);
            }
        }
        handle::call_callback(data, CallbackSlot::Event, 3);
    }
}

unsafe extern "C-unwind" fn start(l: *mut State) -> i32 {
    // SAFETY: Lua validates the stack arguments; the path remains live through the call.
    unsafe {
        let h = handle::check_kind(l, 1, KIND);
        let path = lua::luaL_checklstring(l, 2, ptr::null_mut());
        let interval = lua::luaL_checkinteger(l, 3) as u32;
        handle::set_callback(l, handle::data(h), CallbackSlot::Event, 4);
        result(l, uv::fs_poll_start(h, callback, path.cast(), interval))
    }
}

unsafe extern "C-unwind" fn stop(l: *mut State) -> i32 {
    // SAFETY: check_kind returns a live filesystem poll handle or raises a Lua error.
    unsafe { result(l, uv::fs_poll_stop(handle::check_kind(l, 1, KIND))) }
}

unsafe extern "C-unwind" fn getpath(l: *mut State) -> i32 {
    // SAFETY: check_kind validates h; libuv returns the initialized byte count on success.
    unsafe {
        let h = handle::check_kind(l, 1, KIND);
        let mut path = [0; uv::PATH_CAPACITY];
        match uv::fs_poll_path(h, &mut path) {
            Ok(len) => {
                lua::lua_pushlstring(l, path.as_ptr(), len);
                1
            }
            Err(status) => error(l, status),
        }
    }
}

pub(super) unsafe fn register(l: *mut State) {
    const FUNCTIONS: &[Method] = &[
        (c"new_fs_poll", new),
        (c"fs_poll_start", start),
        (c"fs_poll_stop", stop),
        (c"fs_poll_getpath", getpath),
    ];
    // SAFETY: The caller initialized common handle membership and left the module on top.
    unsafe {
        register_functions(l, FUNCTIONS);
        handle::register_metatable(
            l,
            KIND,
            &[(c"start", start), (c"stop", stop), (c"getpath", getpath)],
        );
    }
}
