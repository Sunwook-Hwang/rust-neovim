//! Lua filesystem event watchers following luv 1.52.1-0.

use super::{
    CallbackSlot, HandleKind, Method, RawHandle, context, error, handle, push_status,
    register_functions, result,
};
use crate::{ffi::luajit as lua, lua::converter::State, runtime_rs::uv::luv_watch as uv};
use core::{ffi::c_char, ptr};

const KIND: HandleKind = HandleKind::FsEvent;

unsafe extern "C-unwind" fn new(l: *mut State) -> i32 {
    // SAFETY: Lua owns l and the top userdata; failed initialization transfers no libuv ownership.
    unsafe {
        let ctx = context(l);
        let h = handle::alloc(l, KIND);
        let status = uv::fs_event_init((*ctx).loop_, h);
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
    filename: *const c_char,
    events: i32,
    status: i32,
) {
    // SAFETY: The initialized watcher roots its sidecar and context. Libuv's filename
    // is nullable and otherwise a C string valid for this callback.
    unsafe {
        let data = handle::data(h);
        let l = (*(*data).ctx).state;
        push_status(l, status);
        lua::lua_pushstring(l, filename.cast());
        lua::lua_createtable(l, 0, 2);
        for (mask, name) in [(uv::FS_RENAME, c"rename"), (uv::FS_CHANGE, c"change")] {
            if events & mask != 0 {
                lua::lua_pushboolean(l, 1);
                lua::lua_setfield(l, -2, name.as_ptr().cast());
            }
        }
        handle::call_callback(data, CallbackSlot::Event, 3);
    }
}

/// Pure Safe Rust bitmask builder for `uv_fs_event_start` option flags.
pub fn fs_event_flags(watch_entry: bool, stat: bool, recursive: bool) -> u32 {
    let mut flags = 0;
    if watch_entry {
        flags |= uv::FS_EVENT_WATCH_ENTRY;
    }
    if stat {
        flags |= uv::FS_EVENT_STAT;
    }
    if recursive {
        flags |= uv::FS_EVENT_RECURSIVE;
    }
    flags
}

unsafe extern "C-unwind" fn start(l: *mut State) -> i32 {
    // SAFETY: Lua validates the stack arguments; the path remains live through the call.
    unsafe {
        let h = handle::check_kind(l, 1, KIND);
        let path = lua::luaL_checklstring(l, 2, ptr::null_mut());
        lua::luaL_checktype(l, 3, 5); // LUA_TTABLE
        let mut opts = [false; 3];
        for (slot, name) in opts.iter_mut().zip([c"watch_entry", c"stat", c"recursive"]) {
            lua::lua_getfield(l, 3, name.as_ptr().cast());
            *slot = lua::lua_toboolean(l, -1) != 0;
            lua::lua_settop(l, -2);
        }
        let flags = fs_event_flags(opts[0], opts[1], opts[2]);
        handle::set_callback(l, handle::data(h), CallbackSlot::Event, 4);
        result(l, uv::fs_event_start(h, callback, path.cast(), flags))
    }
}

unsafe extern "C-unwind" fn stop(l: *mut State) -> i32 {
    // SAFETY: check_kind returns a live filesystem event handle or raises a Lua error.
    unsafe { result(l, uv::fs_event_stop(handle::check_kind(l, 1, KIND))) }
}

unsafe extern "C-unwind" fn getpath(l: *mut State) -> i32 {
    // SAFETY: check_kind validates h; libuv returns the initialized byte count on success.
    unsafe {
        let h = handle::check_kind(l, 1, KIND);
        let mut path = [0; uv::PATH_CAPACITY];
        match uv::fs_event_path(h, &mut path) {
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
        (c"new_fs_event", new),
        (c"fs_event_start", start),
        (c"fs_event_stop", stop),
        (c"fs_event_getpath", getpath),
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

#[cfg(test)]
mod fs_event_safe_tests {
    use super::{fs_event_flags, uv};

    #[test]
    fn fs_event_flags_combines_all_eight_bit_states() {
        for watch_entry in [false, true] {
            for stat in [false, true] {
                for recursive in [false, true] {
                    let expected = (if watch_entry {
                        uv::FS_EVENT_WATCH_ENTRY
                    } else {
                        0
                    }) | (if stat { uv::FS_EVENT_STAT } else { 0 })
                        | (if recursive { uv::FS_EVENT_RECURSIVE } else { 0 });
                    assert_eq!(fs_event_flags(watch_entry, stat, recursive), expected);
                }
            }
        }
    }
}
