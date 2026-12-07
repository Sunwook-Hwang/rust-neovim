//! Module registration and Lua-owned event loop cleanup.

use super::{
    HandleKind, REGISTRY, State, context, fs, fs_event, fs_poll, handle, hooks, lua, pipe, process,
    register_functions, req, set_loop, signal, stream, tty,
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

unsafe extern "C-unwind" fn loop_gc(l: *mut State) -> i32 {
    // SAFETY: The active userdata owns the loop recorded in this Lua registry.
    unsafe {
        let ctx = context(l);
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

/// Open the native luv module on the editor or worker Lua state.
///
/// # Safety
/// `l` must have a live Lua stack and registry. Its registry belongs solely to
/// this binding. A non-null borrowed loop outlives its use by the VM.
pub(super) unsafe fn open_common(l: *mut State) -> i32 {
    // SAFETY: The caller supplies a live state with its own registry. The native
    // loop is initialized before it can be used or collected.
    unsafe {
        let ctx = context(l);
        lua::lua_createtable(l, 0, 48);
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
            super::new_metatable(l, c"uv_loop.meta");
            register_functions(l, &[(c"__gc", loop_gc)]);
            lua::lua_setmetatable(l, -2);
            lua::lua_setfield(l, -2, c"_loop".as_ptr().cast());
            set_loop(l, loop_);
        }
        hooks::install_defaults(ctx);

        for class in [c"uv_handle", c"uv_stream"] {
            lua::lua_createtable(l, 0, 0);
            lua::lua_setfield(l, REGISTRY, class.as_ptr().cast());
        }
        handle::register_metatable(l, HandleKind::Handle, &[]);
        handle::register_metatable(l, HandleKind::Stream, &[]);
        super::register_safe_functions(l, handle::METHODS);
        super::register_safe_functions(l, handle::MODULE_FUNCTIONS);
        super::register_safe_functions(l, stream::METHODS);
        super::register_safe_functions(l, stream::MODULE_FUNCTIONS);
        let s = super::LuvStack::from_raw(l);
        super::register_safe_functions(l, signal::FUNCTIONS);
        handle::register_metatable_with_safe(s, HandleKind::Signal, &[], signal::METHODS);
        for (kind, funcs, methods) in [
            (HandleKind::FsEvent, fs_event::FUNCTIONS, fs_event::METHODS),
            (HandleKind::FsPoll, fs_poll::FUNCTIONS, fs_poll::METHODS),
            (HandleKind::Process, process::FUNCTIONS, process::METHODS),
        ] {
            register_functions(l, funcs);
            handle::register_metatable(l, kind, methods);
        }
        req::register_metatables(l, fs::scandir_gc);
        register_functions(
            l,
            &[(c"cancel", req::cancel), (c"req_get_type", req::get_type)],
        );
        fs::register_dir_metatable(l);
        register_functions(l, fs::FUNCTIONS);
        for (kind, funcs, methods) in [
            (HandleKind::Pipe, pipe::FUNCTIONS, pipe::METHODS),
            (HandleKind::Tty, tty::FUNCTIONS, tty::METHODS),
        ] {
            super::register_safe_functions(l, funcs);
            stream::register_metatable_with_safe(s, kind, &[], methods);
        }
        super::f1::register(l);
    }
    1
}
