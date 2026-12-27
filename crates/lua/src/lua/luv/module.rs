//! Module registration and Lua-owned event loop cleanup.

use super::native::{self as uv, Loop, Native};
use super::{
    HandleKind, LuvStack, REGISTRY, fs, fs_event, fs_poll, handle, hooks, pipe, process, req,
    signal, stream, tty,
};
use crate::runtime_rs::uv::luv_loop;
use core::ptr;

extern "C-unwind" fn close_walk(handle: Native<'_>, _: LuvStack) {
    if !super::thread::is_notification(handle.as_ptr()) && !handle::is_stand_in(handle) {
        handle::close_native(handle, handle::close_cb);
    }
}

fn loop_gc(s: LuvStack) -> i32 {
    if let Some(loop_) = super::context(s).get().loop_ {
        uv::uv_walk(loop_, close_walk, s);
        // SAFETY: this finalizer is the last use of the loop's userdata.
        while unsafe { uv::uv_loop_close(loop_) } != 0 {
            uv::uv_run(loop_, 0);
        }
    }
    0
}

/// Open the native luv module on a live `LuvStack`.
pub(super) fn open_common_stack(s: LuvStack) -> i32 {
    s.create_table(0, 48);
    if super::context(s).get().loop_.is_none() {
        let storage = s.inner().new_userdata(luv_loop::size());
        // SAFETY: the userdata has the size of a loop.
        let status = unsafe { luv_loop::init(storage) };
        if status < 0 {
            let (name, msg) = super::constants::uv_error_name_and_desc(status);
            s.raise_error(format!("{name}: {msg}\n"));
        }
        let storage = ptr::NonNull::new(storage).expect("Lua raises an error without memory");
        // SAFETY: initialized above. The module table keeps the userdata, and `loop_gc` closes it.
        let loop_ = unsafe { Loop::from_raw(storage) };
        s.new_metatable(c"uv_loop.meta");
        s.register_safe_functions(&[(c"__gc", loop_gc)]);
        s.set_metatable(-2);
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
