//! Module registration and Lua-owned event loop cleanup.

use super::{
    HandleKind, LuvStack, REGISTRY, State, context, fs, fs_event, fs_poll, handle, hooks, lua,
    pipe, process, register_functions, req, set_loop, signal, stream, tty,
};
use crate::runtime_rs::uv::{error::UvError, luv_handle, luv_loop};
use core::{ffi::c_void, ptr};

unsafe extern "C-unwind" fn close_walk(handle: *mut c_void, _: *mut c_void) {
    // SAFETY: libuv calls this on initialized handles from the owned loop.
    unsafe {
        // The worker signals its notification before the loop can release it.
        if !super::thread::is_notification(handle) && luv_handle::handle_is_closing(handle) == 0 {
            luv_handle::close(handle, handle::close_cb);
        }
    }
}

fn loop_gc(s: LuvStack) -> i32 {
    // SAFETY: The active userdata owns the loop recorded in this Lua registry.
    unsafe {
        let ctx = context(s.raw());
        let loop_ = (*ctx).loop_;
        if !loop_.is_null() {
            luv_loop::walk(loop_, close_walk, ptr::null_mut());
            while luv_loop::close(loop_) != 0 {
                luv_loop::run(loop_, 0);
            }
        }
    }
    0
}

/// Open the native luv module on a live `LuvStack`.
pub(super) fn open_common_stack(s: LuvStack) -> i32 {
    let l = s.raw();
    s.create_table(0, 48);
    // SAFETY: `s` wraps a live Lua state with its own registry; the native loop is initialized
    // before it can be used or collected.
    unsafe {
        let ctx = context(l);
        if (*ctx).loop_.is_null() {
            let loop_ = lua::lua_newuserdata(l, luv_loop::size());
            let status = luv_loop::init(loop_);
            if status < 0 {
                let error = UvError(status);
                return lua::luaL_error(
                    l,
                    c"%s: %s\n".as_ptr().cast(),
                    error.name_ptr(),
                    error.message_ptr(),
                );
            }
            s.new_metatable(c"uv_loop.meta");
            s.register_safe_functions(&[(c"__gc", loop_gc)]);
            s.set_metatable(-2);
            s.set_field(-2, c"_loop");
            set_loop(l, loop_);
        }
        hooks::install_defaults(ctx);
    }

    for class in [c"uv_handle", c"uv_stream"] {
        s.create_table(0, 0);
        s.set_field(REGISTRY, class);
    }
    handle::register_metatable_with_safe(s, HandleKind::Handle, &[], &[]);
    handle::register_metatable_with_safe(s, HandleKind::Stream, &[], &[]);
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
        handle::register_metatable_with_safe(s, kind, &[], methods);
    }
    req::register_metatables(s, fs::scandir_gc);
    s.register_safe_functions(&[(c"cancel", req::cancel), (c"req_get_type", req::get_type)]);
    // SAFETY: `s` has the luv module table at the top of the stack.
    unsafe {
        fs::register_dir_metatable(l);
        register_functions(l, fs::FUNCTIONS);
    }
    for (kind, funcs, methods) in [
        (HandleKind::Pipe, pipe::FUNCTIONS, pipe::METHODS),
        (HandleKind::Tty, tty::FUNCTIONS, tty::METHODS),
    ] {
        s.register_safe_functions(funcs);
        stream::register_metatable_with_safe(s, kind, &[], methods);
    }
    super::f1::register(s);
    1
}

/// Open the native luv module on the editor or worker Lua state.
///
/// # Safety
/// `l` must have a live Lua stack and registry. Its registry belongs solely to
/// this binding. A non-null borrowed loop outlives its use by the VM.
pub(super) unsafe fn open_common(l: *mut State) -> i32 {
    // SAFETY: Caller guarantees `l` is a valid, live `lua_State*`.
    open_common_stack(unsafe { LuvStack::from_raw(l) })
}
