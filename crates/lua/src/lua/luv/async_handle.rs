//! Rust `luv` async handle (`uv_async`).

use std::sync::Mutex;

use super::handle::{HandleData, HandleExtra};
use super::native::{self as uv, Async, Fresh, Native};
use super::thread_arg::{capture_args, clear_pushed_userdata, push_args};
use super::{CallbackSlot, LuvStack, SafeMethod, handle};

pub(super) const FUNCTIONS: &[SafeMethod] = &[
    (c"new_async", luv_new_async),
    (c"async_send", luv_async_send),
];

pub(super) const METHODS: &[SafeMethod] = &[(c"send", luv_async_send)];

extern "C-unwind" fn async_cb(handle: Native<'_, Async>) {
    let Some(data) = HandleData::of(handle) else {
        return;
    };
    let args = match &data.extra {
        HandleExtra::AsyncArgs(payload) => core::mem::take(
            &mut *payload
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        ),
        _ => Vec::new(),
    };
    let ctx = data.ctx();
    let s = ctx.state;
    let (nargs, ud_refs) = push_args(s, &args);
    data.call_callback_with(ctx, CallbackSlot::Event, nargs);
    clear_pushed_userdata(s, &ud_refs);
}

fn luv_new_async(s: LuvStack) -> i32 {
    s.check_type(1, 6); // LUA_TFUNCTION
    let extra = HandleExtra::AsyncArgs(Mutex::default());
    let handle = handle::create(s, extra, |loop_, handle: Fresh<'_, Async>| {
        uv::uv_async_init(loop_, handle, async_cb)
    });
    if let Ok(handle) = &handle {
        handle::set_callback(s, handle, CallbackSlot::Event, 1);
    }
    handle::created(s, handle)
}

fn luv_async_send(s: LuvStack) -> i32 {
    let top = s.get_top();
    let handle = handle::check(s, 1);
    let args = match capture_args(s, 2, top, false) {
        Ok(captured) => captured.args,
        Err((_, position)) => capture_args(s, 2, position, false)
            .map_or_else(|_| Vec::new(), |captured| captured.args),
    };
    if let HandleExtra::AsyncArgs(payload) = &handle.extra {
        *payload
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = args;
    }
    s.push_result(uv::uv_async_send(handle.native()))
}
