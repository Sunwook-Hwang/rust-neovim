//! Rust `luv` async handle (`uv_async`).

use core::ffi::c_void;
use std::sync::Mutex;

use crate::ffi::{libuv, luajit};
use crate::lua::converter::State;

use super::thread_arg::{ThreadArg, capture_args, clear_pushed_userdata, push_args};
use super::{CallbackSlot, HandleKind, Method, context, error, handle, result};

type Payload = Mutex<Vec<ThreadArg>>;

unsafe extern "C-unwind" fn payload_gc(raw: *mut c_void) {
    // SAFETY: The async handle sidecar allocates and owns this payload.
    unsafe { drop(Box::from_raw(raw.cast::<Payload>())) };
}

pub(super) const FUNCTIONS: &[Method] = &[
    (c"new_async", luv_new_async),
    (c"async_send", luv_async_send),
];

const METHODS: &[Method] = &[(c"send", luv_async_send)];

/// Register `uv_async` metatable and module functions.
///
/// # Safety
/// `l` must be a valid Lua state with the `luv` module table at the top of the stack.
pub(super) unsafe fn register(l: *mut State) {
    // SAFETY: Caller guarantees `l` is valid with module table at stack top.
    unsafe {
        handle::register_metatable(l, HandleKind::Async, METHODS);
        super::register_functions(l, FUNCTIONS);
    }
}

unsafe extern "C" fn async_cb(raw: *mut c_void) {
    // SAFETY: `raw` is an initialized `uv_async_t` whose data was set by `handle::setup`.
    unsafe {
        let data = handle::data(raw);
        if data.is_null() {
            return;
        }
        let payload = &*(*data).extra.cast::<Payload>();
        let args = core::mem::take(
            &mut *payload
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        );
        let l = (*(*data).ctx).state;
        let (nargs, ud_refs) = push_args(l, &args);
        handle::call_callback(data, CallbackSlot::Event, nargs);
        clear_pushed_userdata(l, &ud_refs);
    }
}

unsafe extern "C-unwind" fn luv_new_async(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; arg 1 must be a Lua function.
    unsafe {
        let ctx = context(l);
        luajit::luaL_checktype(l, 1, 6); // LUA_TFUNCTION
        let raw = handle::alloc(l, HandleKind::Async);
        let ret = libuv::uv_async_init((*ctx).loop_, raw, async_cb);
        if ret < 0 {
            handle::discard_uninitialized(l, raw);
            return error(l, ret);
        }
        let data = handle::setup(l, ctx, raw, HandleKind::Async);
        (*data).extra = Box::into_raw(Box::new(Payload::default())).cast();
        (*data).extra_gc = Some(payload_gc);
        handle::set_callback(l, data, CallbackSlot::Event, 1);
        1
    }
}

unsafe extern "C-unwind" fn luv_async_send(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; `handle::check_kind` validates `uv_async`.
    unsafe {
        let raw = handle::check_kind(l, 1, HandleKind::Async);
        let top = luajit::lua_gettop(l);
        let args = match capture_args(l, 2, top, false) {
            Ok(captured) => captured.args,
            Err((_, position)) => capture_args(l, 2, position, false)
                .map_or_else(|_| Vec::new(), |captured| captured.args),
        };
        let data = handle::data(raw);
        let payload = &*(*data).extra.cast::<Payload>();
        *payload
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = args;
        result(l, libuv::uv_async_send(raw))
    }
}
