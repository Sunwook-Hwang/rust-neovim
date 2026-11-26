//! Rust `luv` idle handle (`uv_idle`).

use core::ffi::c_void;

use crate::ffi::libuv;
use crate::lua::converter::State;

use super::{CallbackSlot, HandleKind, Method, context, error, handle, result};

pub(super) const FUNCTIONS: &[Method] = &[
    (c"new_idle", luv_new_idle),
    (c"idle_start", luv_idle_start),
    (c"idle_stop", luv_idle_stop),
];

const METHODS: &[Method] = &[(c"start", luv_idle_start), (c"stop", luv_idle_stop)];

/// Register `uv_idle` metatable and module functions.
///
/// # Safety
/// `l` must be a valid Lua state with the `luv` module table at the top of the stack.
pub(super) unsafe fn register(l: *mut State) {
    // SAFETY: Caller guarantees `l` is valid with module table at stack top.
    unsafe {
        handle::register_metatable(l, HandleKind::Idle, METHODS);
        super::register_functions(l, FUNCTIONS);
    }
}

unsafe extern "C" fn idle_cb(raw: *mut c_void) {
    // SAFETY: `raw` is an initialized `uv_idle_t` whose data was set by `handle::setup`.
    unsafe {
        let data = handle::data(raw);
        if !data.is_null() {
            handle::call_callback(data, CallbackSlot::Event, 0);
        }
    }
}

unsafe extern "C-unwind" fn luv_new_idle(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        let ctx = context(l);
        let raw = handle::alloc(l, HandleKind::Idle);
        let ret = libuv::uv_idle_init((*ctx).loop_, raw);
        if ret < 0 {
            handle::discard_uninitialized(l, raw);
            return error(l, ret);
        }
        handle::setup(l, ctx, raw, HandleKind::Idle);
        1
    }
}

unsafe extern "C-unwind" fn luv_idle_start(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; `handle::check_kind` validates `uv_idle`.
    unsafe {
        let raw = handle::check_kind(l, 1, HandleKind::Idle);
        handle::set_callback(l, handle::data(raw), CallbackSlot::Event, 2);
        result(l, libuv::uv_idle_start(raw, idle_cb))
    }
}

unsafe extern "C-unwind" fn luv_idle_stop(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; `handle::check_kind` validates `uv_idle`.
    unsafe {
        let raw = handle::check_kind(l, 1, HandleKind::Idle);
        result(l, libuv::uv_idle_stop(raw))
    }
}
