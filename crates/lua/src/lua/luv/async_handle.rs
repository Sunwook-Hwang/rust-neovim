//! Rust `luv` async handle (`uv_async`).

use core::ffi::c_void;
use std::sync::Mutex;

use crate::ffi::libuv;

use super::thread_arg::{ThreadArg, capture_args, clear_pushed_userdata, push_args};
use super::{CallbackSlot, HandleKind, LuvStack, SafeMethod, context, handle};

type Payload = Mutex<Vec<ThreadArg>>;

unsafe extern "C-unwind" fn payload_gc(raw: *mut c_void) {
    // SAFETY: The async handle sidecar allocates and owns this payload.
    unsafe { drop(Box::from_raw(raw.cast::<Payload>())) };
}

pub(super) const FUNCTIONS: &[SafeMethod] = &[
    (c"new_async", luv_new_async),
    (c"async_send", luv_async_send),
];

pub(super) const METHODS: &[SafeMethod] = &[(c"send", luv_async_send)];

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
        clear_pushed_userdata(LuvStack::from_raw(l), &ud_refs);
    }
}

fn luv_new_async(s: LuvStack) -> i32 {
    s.check_type(1, 6); // LUA_TFUNCTION
    // SAFETY: `s.raw()` is a live Lua state; `handle::alloc` and `uv_async_init` initialize the handle.
    unsafe {
        let ctx = context(s.raw());
        let raw = handle::alloc(s.raw(), HandleKind::Async);
        let ret = libuv::uv_async_init((*ctx).loop_, raw, async_cb);
        if ret < 0 {
            handle::discard_uninitialized(s.raw(), raw);
            return s.push_error(ret);
        }
        let data = handle::setup(s.raw(), ctx, raw, HandleKind::Async);
        (*data).extra = Box::into_raw(Box::new(Payload::default())).cast();
        (*data).extra_gc = Some(payload_gc);
        handle::set_callback(s.raw(), data, CallbackSlot::Event, 1);
    }
    1
}

fn luv_async_send(s: LuvStack) -> i32 {
    let top = s.get_top();
    // SAFETY: `handle::check_kind` validates `uv_async`; `capture_args` reads args 2..=top.
    let status = unsafe {
        let raw = handle::check_kind(s.raw(), 1, HandleKind::Async);
        let args = match capture_args(s.raw(), 2, top, false) {
            Ok(captured) => captured.args,
            Err((_, position)) => capture_args(s.raw(), 2, position, false)
                .map_or_else(|_| Vec::new(), |captured| captured.args),
        };
        let data = handle::data(raw);
        let payload = &*(*data).extra.cast::<Payload>();
        *payload
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = args;
        libuv::uv_async_send(raw)
    };
    s.push_result(status)
}
