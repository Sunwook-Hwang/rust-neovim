//! Lua filesystem event watchers following luv 1.52.1-0.

use super::handle::HandleData;
use super::native::{self, FsEvent, Native, OnFsEvent, Text};
use super::{CallbackSlot, LuvStack, SafeMethod, handle};
use crate::runtime_rs::uv::luv_watch as uv;

fn new(s: LuvStack) -> i32 {
    handle::new(s, native::uv_fs_event_init)
}

extern "C-unwind" fn callback(
    h: Native<'_, FsEvent>,
    filename: Option<Text<'_>>,
    events: i32,
    status: i32,
) {
    let Some(data) = HandleData::of(h) else {
        return;
    };
    let ctx = data.ctx();
    let s = ctx.state;
    s.push_status(status);
    match filename {
        Some(filename) => s.push_bytes(filename.to_bytes()),
        None => s.push_nil(),
    }
    s.create_table(0, 2);
    for (mask, name) in [(uv::FS_RENAME, c"rename"), (uv::FS_CHANGE, c"change")] {
        if events & mask != 0 {
            s.set_bool_field(name, true);
        }
    }
    data.call_callback_with(ctx, CallbackSlot::Event, 3);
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
    let flags = |s: LuvStack<'_>| parse_fs_event_flags(s, 3);
    handle::start_path_watcher(s, callback as OnFsEvent, flags, native::uv_fs_event_start)
}

fn stop(s: LuvStack) -> i32 {
    handle::run(s, native::uv_fs_event_stop)
}

fn getpath(s: LuvStack) -> i32 {
    handle::push_path(s, native::uv_fs_event_getpath)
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
