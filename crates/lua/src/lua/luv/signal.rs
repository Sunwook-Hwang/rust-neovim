//! Lua signal watchers following luv 1.52.1-0.

use super::{CallbackSlot, HandleKind, LuvStack, RawHandle, SafeMethod, context, handle};
use crate::{ffi::luajit as lua, runtime_rs::uv::luv_watch as uv};
use core::{ffi::CStr, ptr};

const KIND: HandleKind = HandleKind::Signal;

#[cfg(any(target_os = "linux", target_os = "android"))]
const NAMES: &[&CStr] = &[
    c"",
    c"sighup",
    c"sigint",
    c"sigquit",
    c"sigill",
    c"sigtrap",
    c"sigabrt",
    c"sigbus",
    c"sigfpe",
    c"sigkill",
    c"sigusr1",
    c"sigsegv",
    c"sigusr2",
    c"sigpipe",
    c"sigalrm",
    c"sigterm",
    c"sigstkflt",
    c"sigchld",
    c"sigcont",
    c"sigstop",
    c"sigtstp",
    c"sigttin",
    c"sigttou",
    c"sigurg",
    c"sigxcpu",
    c"sigxfsz",
    c"sigvtalrm",
    c"sigprof",
    c"sigwinch",
    c"sigio",
    c"sigpwr",
    c"sigsys",
];

#[cfg(all(unix, not(any(target_os = "linux", target_os = "android"))))]
const NAMES: &[&CStr] = &[
    c"",
    c"sighup",
    c"sigint",
    c"sigquit",
    c"sigill",
    c"sigtrap",
    c"sigabrt",
    c"",
    c"sigfpe",
    c"sigkill",
    c"sigbus",
    c"sigsegv",
    c"sigsys",
    c"sigpipe",
    c"sigalrm",
    c"sigterm",
    c"sigurg",
    c"sigstop",
    c"sigtstp",
    c"sigcont",
    c"sigchld",
    c"sigttin",
    c"sigttou",
    c"sigio",
    c"sigxcpu",
    c"sigxfsz",
    c"sigvtalrm",
    c"sigprof",
    c"sigwinch",
    c"",
    c"sigusr1",
    c"sigusr2",
];

#[cfg(windows)]
const NAMES: &[&CStr] = &[
    c"",
    c"sighup",
    c"sigint",
    c"sigquit",
    c"sigill",
    c"",
    c"",
    c"",
    c"sigfpe",
    c"sigkill",
    c"",
    c"sigsegv",
    c"",
    c"",
    c"",
    c"sigterm",
    c"",
    c"",
    c"",
    c"",
    c"",
    c"sigbreak",
    c"sigabrt",
    c"",
    c"",
    c"",
    c"",
    c"",
    c"sigwinch",
];

pub(super) fn signal_number(name: &CStr) -> Option<i32> {
    signal_number_bytes(name.to_bytes())
}

pub(super) fn signal_number_bytes(name: &[u8]) -> Option<i32> {
    let matches = |candidate: &CStr| candidate.to_bytes() == name;
    #[cfg(unix)]
    if matches(c"sigiot") {
        return Some(6);
    }
    #[cfg(any(target_os = "linux", target_os = "android"))]
    if matches(c"sigpoll") {
        return Some(29);
    }
    NAMES
        .iter()
        .position(|candidate| !candidate.is_empty() && matches(candidate))
        .map(|number| number as i32)
}

fn signal_name(number: i32) -> Option<&'static CStr> {
    NAMES
        .get(number as usize)
        .copied()
        .filter(|name| !name.is_empty())
}

fn new(s: LuvStack) -> i32 {
    // SAFETY: Lua owns `s.raw()` and the top userdata; failed initialization transfers no libuv ownership.
    unsafe {
        let ctx = context(s.raw());
        let h = handle::alloc(s.raw(), KIND);
        let status = uv::signal_init((*ctx).loop_, h);
        if status < 0 {
            handle::discard_uninitialized(s.raw(), h);
            return s.push_error(status);
        }
        handle::setup(s.raw(), ctx, h, KIND);
    }
    1
}

unsafe extern "C-unwind" fn callback(h: RawHandle, signum: i32) {
    // SAFETY: The watcher roots its sidecar; the signum maps to a static C string
    // or null, which lua_pushstring represents as nil.
    unsafe {
        let data = handle::data(h);
        let l = (*(*data).ctx).state;
        let name = signal_name(signum).map_or(ptr::null(), CStr::as_ptr);
        lua::lua_pushstring(l, name.cast());
        handle::call_callback(data, CallbackSlot::Event, 1);
    }
}

fn parse_signal_arg(s: LuvStack) -> i32 {
    if s.is_number(2) {
        s.to_integer(2) as i32
    } else if s.is_string(2) {
        let Some(number) = signal_number_bytes(s.check_lstring(2)) else {
            s.arg_error(2, c"Invalid Signal name");
        };
        number
    } else {
        s.arg_error(2, c"Missing Signal name");
    }
}

fn start_signal(s: LuvStack, oneshot: bool) -> i32 {
    let signum = parse_signal_arg(s);
    let has_cb = s.type_at(3) > 0;
    // SAFETY: `check_kind` yields initialized watcher storage; `set_callback` roots the Lua callback.
    let status = unsafe {
        let h = handle::check_kind(s.raw(), 1, KIND);
        if has_cb {
            handle::set_callback(s.raw(), handle::data(h), CallbackSlot::Event, 3);
        }
        uv::signal_start(h, callback, signum, oneshot)
    };
    s.push_result(status)
}

fn start(s: LuvStack) -> i32 {
    start_signal(s, false)
}

fn start_oneshot(s: LuvStack) -> i32 {
    start_signal(s, true)
}

fn stop(s: LuvStack) -> i32 {
    // SAFETY: check_kind returns a live signal handle or raises a Lua error.
    let status = unsafe { uv::signal_stop(handle::check_kind(s.raw(), 1, KIND)) };
    s.push_result(status)
}

pub(super) const FUNCTIONS: &[SafeMethod] = &[
    (c"new_signal", new),
    (c"signal_start", start),
    (c"signal_start_oneshot", start_oneshot),
    (c"signal_stop", stop),
];
pub(super) const METHODS: &[SafeMethod] = &[(c"start", start), (c"stop", stop)];

#[cfg(test)]
mod signal_safe_tests {
    use super::{signal_name, signal_number};

    #[test]
    fn signal_number_and_name_roundtrip() {
        let sigint = signal_number(c"sigint").expect("sigint exists");
        assert_eq!(signal_name(sigint), Some(c"sigint"));
        #[cfg(unix)]
        {
            assert_eq!(signal_number(c"sigiot"), Some(6));
            let sigterm = signal_number(c"sigterm").expect("sigterm exists");
            assert_eq!(signal_name(sigterm), Some(c"sigterm"));
        }
        assert_eq!(signal_number(c"signotreal"), None);
        assert_eq!(signal_number(c""), None);
        assert_eq!(signal_name(0), None);
        assert_eq!(signal_name(-1), None);
        assert_eq!(signal_name(999), None);
    }
}
