//! Lua filesystem event watchers following luv 1.52.1-0.

use super::{CallbackSlot, HandleKind, LuvStack, RawHandle, SafeMethod, handle};
use crate::{ffi::luajit as lua, runtime_rs::uv::luv_watch as uv};
use core::{ffi::c_char, ptr};

const KIND: HandleKind = HandleKind::FsEvent;

fn new(s: LuvStack) -> i32 {
    handle::init_simple_handle(s, KIND, uv::fs_event_init)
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
        LuvStack::from_raw(l).push_status(status);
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

fn parse_fs_event_flags(s: LuvStack, idx: i32) -> u32 {
    s.check_type(idx, 5); // LUA_TTABLE
    let mut opts = [false; 3];
    for (slot, name) in opts.iter_mut().zip([c"watch_entry", c"stat", c"recursive"]) {
        s.get_field(idx, name);
        *slot = s.to_bool(-1);
        s.set_top(-2);
    }
    fs_event_flags(opts[0], opts[1], opts[2])
}

fn start(s: LuvStack) -> i32 {
    let flags = parse_fs_event_flags(s, 3);
    // SAFETY: Lua validates the stack arguments; the path remains live through the call.
    let status = unsafe {
        let h = handle::check_kind(s.raw(), 1, KIND);
        let path = lua::luaL_checklstring(s.raw(), 2, ptr::null_mut());
        handle::set_callback(s.raw(), handle::data(h), CallbackSlot::Event, 4);
        uv::fs_event_start(h, callback, path.cast(), flags)
    };
    s.push_result(status)
}

fn stop(s: LuvStack) -> i32 {
    // SAFETY: check_kind returns a live filesystem event handle or raises a Lua error.
    let status = unsafe { uv::fs_event_stop(handle::check_kind(s.raw(), 1, KIND)) };
    s.push_result(status)
}

fn getpath(s: LuvStack) -> i32 {
    let mut path = [0; uv::PATH_CAPACITY];
    // SAFETY: check_kind validates h; libuv returns the initialized byte count on success.
    match unsafe { uv::fs_event_path(handle::check_kind(s.raw(), 1, KIND), &mut path) } {
        Ok(len) => {
            s.push_bytes(&path[..len]);
            1
        }
        Err(status) => s.push_error(status),
    }
}

pub(super) const FUNCTIONS: &[SafeMethod] = &[
    (c"new_fs_event", new),
    (c"fs_event_start", start),
    (c"fs_event_stop", stop),
    (c"fs_event_getpath", getpath),
];
pub(super) const METHODS: &[SafeMethod] =
    &[(c"start", start), (c"stop", stop), (c"getpath", getpath)];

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
