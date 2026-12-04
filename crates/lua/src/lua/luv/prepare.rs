//! Rust `luv` prepare handle (`uv_prepare`).

use core::ffi::c_void;

use crate::ffi::libuv;
use crate::lua::converter::State;

use super::{CallbackSlot, HandleKind, Method, context, error, handle, result};

pub(super) const FUNCTIONS: &[Method] = &[
    (c"new_prepare", luv_new_prepare),
    (c"prepare_start", luv_prepare_start),
    (c"prepare_stop", luv_prepare_stop),
];

const METHODS: &[Method] = &[(c"start", luv_prepare_start), (c"stop", luv_prepare_stop)];

/// Register `uv_prepare` metatable and module functions.
///
/// # Safety
/// `l` must be a valid Lua state with the `luv` module table at the top of the stack.
pub(super) unsafe fn register(l: *mut State) {
    // SAFETY: Caller guarantees `l` is valid with module table at stack top.
    unsafe {
        handle::register_metatable(l, HandleKind::Prepare, METHODS);
        super::register_functions(l, FUNCTIONS);
    }
}

unsafe extern "C" fn prepare_cb(raw: *mut c_void) {
    // SAFETY: `raw` is an initialized `uv_prepare_t` whose data was set by `handle::setup`.
    unsafe {
        let data = handle::data(raw);
        if !data.is_null() {
            handle::call_callback(data, CallbackSlot::Event, 0);
        }
    }
}

unsafe extern "C-unwind" fn luv_new_prepare(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state.
    unsafe {
        let ctx = context(l);
        let raw = handle::alloc(l, HandleKind::Prepare);
        let ret = libuv::uv_prepare_init((*ctx).loop_, raw);
        if ret < 0 {
            handle::discard_uninitialized(l, raw);
            return error(l, ret);
        }
        handle::setup(l, ctx, raw, HandleKind::Prepare);
        1
    }
}

unsafe extern "C-unwind" fn luv_prepare_start(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; `handle::check_kind` validates `uv_prepare`.
    unsafe {
        let raw = handle::check_kind(l, 1, HandleKind::Prepare);
        handle::set_callback(l, handle::data(raw), CallbackSlot::Event, 2);
        result(l, libuv::uv_prepare_start(raw, prepare_cb))
    }
}

unsafe extern "C-unwind" fn luv_prepare_stop(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; `handle::check_kind` validates `uv_prepare`.
    unsafe {
        let raw = handle::check_kind(l, 1, HandleKind::Prepare);
        result(l, libuv::uv_prepare_stop(raw))
    }
}
