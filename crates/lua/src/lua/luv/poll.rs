//! Rust `luv` poll handle (`uv_poll`).

use core::ffi::{CStr, c_void};

use crate::ffi::{libuv, luajit};

use super::{CallbackSlot, HandleKind, LuvStack, SafeMethod, handle};

const UV_READABLE: i32 = 1;
const UV_WRITABLE: i32 = 2;
const UV_DISCONNECT: i32 = 4;
const UV_PRIORITIZED: i32 = 8;

pub(super) const FUNCTIONS: &[SafeMethod] = &[
    (c"new_poll", luv_new_poll),
    (c"new_socket_poll", luv_new_socket_poll),
    (c"poll_start", luv_poll_start),
    (c"poll_stop", luv_poll_stop),
];

pub(super) const METHODS: &[SafeMethod] = &[(c"start", luv_poll_start), (c"stop", luv_poll_stop)];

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

fn luv_new_poll(s: LuvStack) -> i32 {
    handle::init_fd_handle(s, HandleKind::Poll, libuv::uv_poll_init)
}

fn luv_new_socket_poll(s: LuvStack) -> i32 {
    handle::init_fd_handle(s, HandleKind::Poll, libuv::uv_poll_init_socket)
}

fn luv_poll_start(s: LuvStack) -> i32 {
    let events = if s.type_at(2) <= 0 {
        UV_READABLE | UV_WRITABLE
    } else {
        let spec = s.check_lstring(2);
        match parse_poll_events(spec) {
            Some(ev) => ev,
            None => s.arg_error(2, c"invalid poll event option"),
        }
    };
    // SAFETY: `handle::check_kind` validates `uv_poll` before setting its callback and starting it.
    let status = unsafe {
        let raw = handle::check_kind(s.raw(), 1, HandleKind::Poll);
        handle::set_callback(s.raw(), handle::data(raw), CallbackSlot::Event, 3);
        libuv::uv_poll_start(raw, events, poll_cb)
    };
    s.push_result(status)
}

fn luv_poll_stop(s: LuvStack) -> i32 {
    handle::run_handle_op(s, HandleKind::Poll, libuv::uv_poll_stop)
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
