//! Rust `luv` poll handle (`uv_poll`).

use core::ffi::{CStr, c_void};

use crate::ffi::{libuv, luajit};
use crate::lua::converter::State;

use super::{CallbackSlot, HandleKind, Method, context, error, handle, result};

const UV_READABLE: i32 = 1;
const UV_WRITABLE: i32 = 2;
const UV_DISCONNECT: i32 = 4;
const UV_PRIORITIZED: i32 = 8;

pub(super) const FUNCTIONS: &[Method] = &[
    (c"new_poll", luv_new_poll),
    (c"new_socket_poll", luv_new_socket_poll),
    (c"poll_start", luv_poll_start),
    (c"poll_stop", luv_poll_stop),
];

const METHODS: &[Method] = &[(c"start", luv_poll_start), (c"stop", luv_poll_stop)];

/// Register `uv_poll` metatable and module functions.
///
/// # Safety
/// `l` must be a valid Lua state with the `luv` module table at the top of the stack.
pub(super) unsafe fn register(l: *mut State) {
    // SAFETY: Caller guarantees `l` is valid with module table at stack top.
    unsafe {
        handle::register_metatable(l, HandleKind::Poll, METHODS);
        super::register_functions(l, FUNCTIONS);
    }
}

pub fn parse_poll_events(spec: &[u8]) -> Option<i32> {
    match spec {
        b"r" => Some(UV_READABLE),
        b"w" => Some(UV_WRITABLE),
        b"rw" => Some(UV_READABLE | UV_WRITABLE),
        b"d" => Some(UV_DISCONNECT),
        b"rd" => Some(UV_READABLE | UV_DISCONNECT),
        b"wd" => Some(UV_WRITABLE | UV_DISCONNECT),
        b"rwd" => Some(UV_READABLE | UV_WRITABLE | UV_DISCONNECT),
        b"p" => Some(UV_PRIORITIZED),
        b"rp" => Some(UV_READABLE | UV_PRIORITIZED),
        b"wp" => Some(UV_WRITABLE | UV_PRIORITIZED),
        b"rwp" => Some(UV_READABLE | UV_WRITABLE | UV_PRIORITIZED),
        b"dp" => Some(UV_DISCONNECT | UV_PRIORITIZED),
        b"rdp" => Some(UV_READABLE | UV_DISCONNECT | UV_PRIORITIZED),
        b"wdp" => Some(UV_WRITABLE | UV_DISCONNECT | UV_PRIORITIZED),
        b"rwdp" => Some(UV_READABLE | UV_WRITABLE | UV_DISCONNECT | UV_PRIORITIZED),
        _ => None,
    }
}

pub fn format_poll_events(events: i32) -> &'static CStr {
    match events {
        x if x == UV_READABLE => c"r",
        x if x == UV_WRITABLE => c"w",
        x if x == (UV_READABLE | UV_WRITABLE) => c"rw",
        x if x == UV_DISCONNECT => c"d",
        x if x == (UV_READABLE | UV_DISCONNECT) => c"rd",
        x if x == (UV_WRITABLE | UV_DISCONNECT) => c"wd",
        x if x == (UV_READABLE | UV_WRITABLE | UV_DISCONNECT) => c"rwd",
        x if x == UV_PRIORITIZED => c"p",
        x if x == (UV_READABLE | UV_PRIORITIZED) => c"rp",
        x if x == (UV_WRITABLE | UV_PRIORITIZED) => c"wp",
        x if x == (UV_READABLE | UV_WRITABLE | UV_PRIORITIZED) => c"rwp",
        x if x == (UV_DISCONNECT | UV_PRIORITIZED) => c"dp",
        x if x == (UV_READABLE | UV_DISCONNECT | UV_PRIORITIZED) => c"rdp",
        x if x == (UV_WRITABLE | UV_DISCONNECT | UV_PRIORITIZED) => c"wdp",
        x if x == (UV_READABLE | UV_WRITABLE | UV_DISCONNECT | UV_PRIORITIZED) => c"rwdp",
        _ => c"",
    }
}

unsafe extern "C" fn poll_cb(raw: *mut c_void, status: i32, events: i32) {
    // SAFETY: `raw` is an initialized `uv_poll_t` whose data was set by `handle::setup`.
    unsafe {
        let data = handle::data(raw);
        if data.is_null() {
            return;
        }
        let l = (*(*data).ctx).state;
        if status < 0 {
            luajit::lua_pushstring(l, libuv::uv_err_name(status).cast());
        } else {
            luajit::lua_pushnil(l);
        }
        luajit::lua_pushstring(l, format_poll_events(events).as_ptr().cast());
        handle::call_callback(data, CallbackSlot::Event, 2);
    }
}

unsafe extern "C-unwind" fn luv_new_poll(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; `luaL_checkinteger` validates fd.
    unsafe {
        let ctx = context(l);
        let fd = luajit::luaL_checkinteger(l, 1) as i32;
        let raw = handle::alloc(l, HandleKind::Poll);
        let ret = libuv::uv_poll_init((*ctx).loop_, raw, fd);
        if ret < 0 {
            handle::discard_uninitialized(l, raw);
            return error(l, ret);
        }
        handle::setup(l, ctx, raw, HandleKind::Poll);
        1
    }
}

unsafe extern "C-unwind" fn luv_new_socket_poll(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; `luaL_checkinteger` validates socket fd.
    unsafe {
        let ctx = context(l);
        let sock = luajit::luaL_checkinteger(l, 1) as i32;
        let raw = handle::alloc(l, HandleKind::Poll);
        let ret = libuv::uv_poll_init_socket((*ctx).loop_, raw, sock);
        if ret < 0 {
            handle::discard_uninitialized(l, raw);
            return error(l, ret);
        }
        handle::setup(l, ctx, raw, HandleKind::Poll);
        1
    }
}

unsafe extern "C-unwind" fn luv_poll_start(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; `handle::check_kind` validates `uv_poll`.
    unsafe {
        let raw = handle::check_kind(l, 1, HandleKind::Poll);
        let events = if luajit::lua_type(l, 2) <= 0 {
            UV_READABLE | UV_WRITABLE
        } else {
            let mut len = 0usize;
            let ptr = luajit::luaL_checklstring(l, 2, &mut len);
            let spec = core::slice::from_raw_parts(ptr, len);
            match parse_poll_events(spec) {
                Some(ev) => ev,
                None => {
                    luajit::luaL_argerror(l, 2, c"invalid poll event option".as_ptr().cast());
                    return 0;
                }
            }
        };
        handle::set_callback(l, handle::data(raw), CallbackSlot::Event, 3);
        result(l, libuv::uv_poll_start(raw, events, poll_cb))
    }
}

unsafe extern "C-unwind" fn luv_poll_stop(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; `handle::check_kind` validates `uv_poll`.
    unsafe {
        let raw = handle::check_kind(l, 1, HandleKind::Poll);
        result(l, libuv::uv_poll_stop(raw))
    }
}

#[cfg(test)]
mod poll_safe_tests {
    use super::{format_poll_events, parse_poll_events};

    #[test]
    fn poll_events_parse_and_format_roundtrip_all_combinations() {
        let specs: &[&[u8]] = &[
            b"r", b"w", b"rw", b"d", b"rd", b"wd", b"rwd", b"p", b"rp", b"wp", b"rwp", b"dp",
            b"rdp", b"wdp", b"rwdp",
        ];
        for &spec in specs {
            let bits = parse_poll_events(spec).expect("valid poll event spec");
            assert_eq!(format_poll_events(bits).to_bytes(), spec);
        }
        assert_eq!(parse_poll_events(b""), None);
        assert_eq!(parse_poll_events(b"wr"), None);
        assert_eq!(format_poll_events(0), c"");
        assert_eq!(format_poll_events(99), c"");
    }
}
