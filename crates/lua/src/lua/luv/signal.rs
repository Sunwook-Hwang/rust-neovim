//! Lua signal watchers following luv 1.52.1-0.

use super::{
    CallbackSlot, HandleKind, Method, RawHandle, context, error, handle, register_functions, result,
};
use crate::{ffi::luajit as lua, lua::converter::State, runtime_rs::uv::luv_watch as uv};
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
    let matches = |candidate: &CStr| candidate == name;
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

unsafe extern "C-unwind" fn new(l: *mut State) -> i32 {
    // SAFETY: Lua owns l and the top userdata; failed initialization transfers no libuv ownership.
    unsafe {
        let ctx = context(l);
        let h = handle::alloc(l, KIND);
        let status = uv::signal_init((*ctx).loop_, h);
        if status < 0 {
            handle::discard_uninitialized(l, h);
            return error(l, status);
        }
        handle::setup(l, ctx, h, KIND);
        1
    }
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

unsafe fn start_signal(l: *mut State, oneshot: bool) -> i32 {
    // SAFETY: Lua validates the stack args; check_kind yields initialized watcher storage.
    unsafe {
        let h = handle::check_kind(l, 1, KIND);
        let signum = if lua::lua_isnumber(l, 2) != 0 {
            lua::lua_tointeger(l, 2) as i32
        } else if lua::lua_isstring(l, 2) != 0 {
            let name = CStr::from_ptr(lua::luaL_checklstring(l, 2, ptr::null_mut()).cast());
            let Some(number) = signal_number(name) else {
                return lua::luaL_argerror(l, 2, c"Invalid Signal name".as_ptr().cast());
            };
            number
        } else {
            return lua::luaL_argerror(l, 2, c"Missing Signal name".as_ptr().cast());
        };
        if lua::lua_type(l, 3) > 0 {
            handle::set_callback(l, handle::data(h), CallbackSlot::Event, 3);
        }
        result(l, uv::signal_start(h, callback, signum, oneshot))
    }
}

unsafe extern "C-unwind" fn start(l: *mut State) -> i32 {
    // SAFETY: Lua provides the live state and propagates argument errors.
    unsafe { start_signal(l, false) }
}

unsafe extern "C-unwind" fn start_oneshot(l: *mut State) -> i32 {
    // SAFETY: Lua provides the live state and propagates argument errors.
    unsafe { start_signal(l, true) }
}

unsafe extern "C-unwind" fn stop(l: *mut State) -> i32 {
    // SAFETY: check_kind returns a live signal handle or raises a Lua error.
    unsafe { result(l, uv::signal_stop(handle::check_kind(l, 1, KIND))) }
}

pub(super) unsafe fn register(l: *mut State) {
    const FUNCTIONS: &[Method] = &[
        (c"new_signal", new),
        (c"signal_start", start),
        (c"signal_start_oneshot", start_oneshot),
        (c"signal_stop", stop),
    ];
    // SAFETY: The caller initialized common handle membership and left the module on top.
    unsafe {
        register_functions(l, FUNCTIONS);
        handle::register_metatable(l, KIND, &[(c"start", start), (c"stop", stop)]);
    }
}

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
