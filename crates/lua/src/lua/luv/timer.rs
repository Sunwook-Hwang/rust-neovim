//! Rust `luv` timer handle (`uv_timer`).

use core::ffi::c_void;

use crate::ffi::{libuv, luajit};
use crate::lua::converter::State;

use super::{CallbackSlot, HandleKind, Method, context, error, handle, result};

pub(super) const FUNCTIONS: &[Method] = &[
    (c"new_timer", luv_new_timer),
    (c"timer_start", luv_timer_start),
    (c"timer_stop", luv_timer_stop),
    (c"timer_again", luv_timer_again),
    (c"timer_set_repeat", luv_timer_set_repeat),
    (c"timer_get_repeat", luv_timer_get_repeat),
    (c"timer_get_due_in", luv_timer_get_due_in),
];

const METHODS: &[Method] = &[
    (c"start", luv_timer_start),
    (c"stop", luv_timer_stop),
    (c"again", luv_timer_again),
    (c"set_repeat", luv_timer_set_repeat),
    (c"get_repeat", luv_timer_get_repeat),
    (c"get_due_in", luv_timer_get_due_in),
];

/// Register `uv_timer` metatable and module functions.
///
/// # Safety
/// `l` must be a valid Lua state with the `luv` module table at the top of the stack.
pub(super) unsafe fn register(l: *mut State) {
    // SAFETY: Caller guarantees `l` is valid with module table at stack top.
    unsafe {
        handle::register_metatable(l, HandleKind::Timer, METHODS);
        super::register_functions(l, FUNCTIONS);
    }
}

unsafe extern "C" fn timer_cb(raw: *mut c_void) {
    // SAFETY: `raw` is an initialized `uv_timer_t` whose data was set by `handle::setup`.
    unsafe {
        let data = handle::data(raw);
        if !data.is_null() {
            handle::call_callback(data, CallbackSlot::Event, 0);
        }
    }
}

unsafe extern "C-unwind" fn luv_new_timer(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        let ctx = context(l);
        let raw = handle::alloc(l, HandleKind::Timer);
        let ret = libuv::uv_timer_init((*ctx).loop_, raw);
        if ret < 0 {
            handle::discard_uninitialized(l, raw);
            return error(l, ret);
        }
        handle::setup(l, ctx, raw, HandleKind::Timer);
        1
    }
}

unsafe extern "C-unwind" fn luv_timer_start(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; `handle::check_kind` validates `uv_timer`.
    unsafe {
        let raw = handle::check_kind(l, 1, HandleKind::Timer);
        let timeout = luajit::luaL_checkinteger(l, 2) as u64;
        let repeat = luajit::luaL_checkinteger(l, 3) as u64;
        handle::set_callback(l, handle::data(raw), CallbackSlot::Event, 4);
        let ret = libuv::uv_timer_start(raw, timer_cb, timeout, repeat);
        result(l, ret)
    }
}

unsafe extern "C-unwind" fn luv_timer_stop(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; `handle::check_kind` validates `uv_timer`.
    unsafe {
        let raw = handle::check_kind(l, 1, HandleKind::Timer);
        result(l, libuv::uv_timer_stop(raw))
    }
}

unsafe extern "C-unwind" fn luv_timer_again(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; `handle::check_kind` validates `uv_timer`.
    unsafe {
        let raw = handle::check_kind(l, 1, HandleKind::Timer);
        result(l, libuv::uv_timer_again(raw))
    }
}

unsafe extern "C-unwind" fn luv_timer_set_repeat(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; `handle::check_kind` validates `uv_timer`.
    unsafe {
        let raw = handle::check_kind(l, 1, HandleKind::Timer);
        let repeat = luajit::luaL_checkinteger(l, 2) as u64;
        libuv::uv_timer_set_repeat(raw, repeat);
        0
    }
}

unsafe extern "C-unwind" fn luv_timer_get_repeat(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; `handle::check_kind` validates `uv_timer`.
    unsafe {
        let raw = handle::check_kind(l, 1, HandleKind::Timer);
        luajit::lua_pushinteger(l, libuv::uv_timer_get_repeat(raw) as isize);
        1
    }
}

unsafe extern "C-unwind" fn luv_timer_get_due_in(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; `handle::check_kind` validates `uv_timer`.
    unsafe {
        let raw = handle::check_kind(l, 1, HandleKind::Timer);
        luajit::lua_pushinteger(l, libuv::uv_timer_get_due_in(raw) as isize);
        1
    }
}
