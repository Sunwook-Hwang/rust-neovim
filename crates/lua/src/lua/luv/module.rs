//! Module registration and Lua-owned event loop cleanup.

use super::native::{self as uv, Loop, Native};
use super::{
    HandleKind, LuvStack, REGISTRY, fs, fs_event, fs_poll, handle, hooks, pipe, process, req,
    signal, stream, tty,
};
use core::ffi::CStr;

pub(super) const OWNED_LOOP_KEY: &CStr = c"luv_owned_loop";
pub(super) const LOOP_META: &CStr = c"uv_loop.meta";

extern "C-unwind" fn close_walk(handle: Native<'_>, _: LuvStack) {
    if !super::thread::is_notification(handle.as_ptr()) && !handle::is_stand_in(handle) {
        handle::close_native(handle, handle::close_cb);
    }
}

fn loop_gc(s: LuvStack) -> i32 {
    let ctx = super::context(s);
    if let Some(mut owned) = s
        .inner()
        .take_boxed::<crate::ffi::libuv::OwnedLoop>(1, LOOP_META)
        && owned.is_open()
    {
        let loop_ = Loop::from_owned(&owned);
        uv::uv_walk(loop_, close_walk, s);
        while owned.try_close() != 0 {
            uv::uv_run(loop_, 0);
        }
        super::set_loop_stack(s, None);
    }
    super::forget_ctx(ctx);
    0
}

/// Open the native luv module on a live `LuvStack`.
pub(super) fn open_common_stack(s: LuvStack) -> i32 {
    s.create_table(0, 48);
    if super::context(s).get().loop_.is_none() {
        let owned = match crate::ffi::libuv::OwnedLoop::new() {
            Ok(owned) => owned,
            Err(status) => {
                let (name, msg) = super::constants::uv_error_name_and_desc(status);
                s.raise_error(format!("{name}: {msg}\n"));
            }
        };
        let loop_ = Loop::from_owned(&owned);
        s.new_metatable(LOOP_META);
        s.register_safe_functions(&[(c"__gc", loop_gc)]);
        s.pop(1);
        s.inner().push_boxed(owned, LOOP_META);
        s.push_value(-1);
        s.set_field(REGISTRY, OWNED_LOOP_KEY);
        s.set_field(-2, c"_loop");
        super::set_loop_stack(s, Some(loop_));
    }
    hooks::install_defaults(s);

    for class in [c"uv_handle", c"uv_stream"] {
        s.create_table(0, 0);
        s.set_field(REGISTRY, class);
    }
    handle::register_metatable(s, HandleKind::Handle, &[]);
    handle::register_metatable(s, HandleKind::Stream, &[]);
    s.register_safe_functions(handle::METHODS);
    s.register_safe_functions(handle::MODULE_FUNCTIONS);
    s.register_safe_functions(stream::METHODS);
    s.register_safe_functions(stream::MODULE_FUNCTIONS);
    for (kind, funcs, methods) in [
        (HandleKind::Signal, signal::FUNCTIONS, signal::METHODS),
        (HandleKind::FsEvent, fs_event::FUNCTIONS, fs_event::METHODS),
        (HandleKind::FsPoll, fs_poll::FUNCTIONS, fs_poll::METHODS),
        (HandleKind::Process, process::FUNCTIONS, process::METHODS),
    ] {
        s.register_safe_functions(funcs);
        handle::register_metatable(s, kind, methods);
    }
    req::register_metatables(s, fs::scandir_gc);
    s.register_safe_functions(&[(c"cancel", req::cancel), (c"req_get_type", req::get_type)]);
    fs::register_dir_metatable(s);
    s.register_safe_functions(fs::FUNCTIONS);
    for (kind, funcs, methods) in [
        (HandleKind::Pipe, pipe::FUNCTIONS, pipe::METHODS),
        (HandleKind::Tty, tty::FUNCTIONS, tty::METHODS),
    ] {
        s.register_safe_functions(funcs);
        stream::register_metatable(s, kind, methods);
    }
    super::f1::register(s);
    1
}
