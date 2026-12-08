//! Lua filesystem event watchers following luv 1.52.1-0.

use super::{CallbackSlot, HandleKind, LuvStack, RawHandle, SafeMethod, handle};
use crate::runtime_rs::uv::luv_watch as uv;
use core::ffi::{CStr, c_char};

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
        let s = LuvStack::from_raw((*(*data).ctx).state);
        s.push_status(status);
        if filename.is_null() {
            s.push_nil();
        } else {
            s.push_bytes(CStr::from_ptr(filename).to_bytes());
        }
        s.create_table(0, 2);
        for (mask, name) in [(uv::FS_RENAME, c"rename"), (uv::FS_CHANGE, c"change")] {
            if events & mask != 0 {
                s.set_bool_field(name, true);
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
    let h = handle::check_kind(s, 1, KIND);
    let path = s.check_cstr_ptr(2);
    // SAFETY: `check_kind` validated `h` and `path` is a NUL-terminated Lua string rooted on stack.
    let status = unsafe {
        handle::set_callback(s.raw(), handle::data(h), CallbackSlot::Event, 4);
        uv::fs_event_start(h, callback, path.cast(), flags)
    };
    s.push_result(status)
}

fn stop(s: LuvStack) -> i32 {
    handle::run_handle_op(s, KIND, uv::fs_event_stop)
}

fn getpath(s: LuvStack) -> i32 {
    handle::run_handle_path_query::<{ uv::PATH_CAPACITY }>(s, KIND, uv::fs_event_path)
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
