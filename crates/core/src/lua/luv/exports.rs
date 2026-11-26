//! The existing Lua module entry point and luv symbols used by LuaJIT FFI.

use super::{CfCpcall, CfPcall, LuvCtx, State, context, hooks, lua, module, set_loop};
use crate::ffi::libc_ext::{fprintf, stderr};
use core::ffi::c_void;

#[unsafe(no_mangle)]
pub(in crate::lua) unsafe extern "C-unwind" fn luaopen_luv(l: *mut State) -> i32 {
    // SAFETY: The caller supplies a live Lua state and its luv registry.
    unsafe { module::open_common(l) }
}

#[unsafe(no_mangle)]
unsafe extern "C-unwind" fn luv_context(l: *mut State) -> *mut LuvCtx {
    // SAFETY: The caller supplies a live Lua state and its luv registry.
    unsafe { context(l) }
}

#[unsafe(no_mangle)]
unsafe extern "C-unwind" fn luv_state(l: *mut State) -> *mut State {
    // SAFETY: The caller supplies a live Lua state whose registry roots the context.
    unsafe { (*context(l)).state }
}

#[unsafe(no_mangle)]
unsafe extern "C-unwind" fn luv_loop(l: *mut State) -> *mut c_void {
    // SAFETY: The caller supplies a live Lua state whose registry roots the context.
    unsafe { (*context(l)).loop_ }
}

#[unsafe(no_mangle)]
pub(in crate::lua) unsafe extern "C-unwind" fn luv_set_loop(l: *mut State, loop_: *mut c_void) {
    // SAFETY: The state is live; a non-null borrowed loop outlives its use by Lua.
    unsafe { set_loop(l, loop_) };
}

#[unsafe(no_mangle)]
pub(in crate::lua) unsafe extern "C-unwind" fn luv_set_callback(
    l: *mut State,
    hook: Option<CfPcall>,
) {
    // SAFETY: The state is live and a supplied hook follows the luv callback ABI.
    unsafe { hooks::set_callback(l, hook) };
}

#[unsafe(no_mangle)]
pub(in crate::lua) unsafe extern "C-unwind" fn luv_set_thread(
    l: *mut State,
    hook: Option<CfPcall>,
) {
    // SAFETY: The state is live and a supplied hook follows the luv callback ABI.
    unsafe { hooks::set_thread(l, hook) };
}

#[unsafe(no_mangle)]
pub(in crate::lua) unsafe extern "C-unwind" fn luv_set_cthread(
    l: *mut State,
    hook: Option<CfCpcall>,
) {
    // SAFETY: The state is live and a supplied hook follows the luv C callback ABI.
    unsafe { hooks::set_cthread(l, hook) };
}

#[unsafe(no_mangle)]
pub(in crate::lua) extern "C-unwind" fn luv_set_thread_cb(
    acquire: Option<hooks::AcquireVm>,
    release: Option<hooks::ReleaseVm>,
) {
    hooks::set_thread_hooks(acquire, release);
}

#[unsafe(no_mangle)]
unsafe extern "C-unwind" fn luv_stack_dump(l: *mut State, name: *const u8) {
    // SAFETY: The caller supplies a live Lua state and C string. The stack roots
    // the displayed strings and userdata; each format matches the C argument ABI.
    unsafe {
        fprintf(
            stderr,
            c"\nAPI STACK DUMP %p %d: %s\n".as_ptr().cast(),
            l.cast::<c_void>(),
            lua::lua_status(l),
            name,
        );
        let top = lua::lua_gettop(l);
        for index in 1..=top {
            let kind = lua::lua_type(l, index);
            let type_name = lua::lua_typename(l, kind);
            match kind {
                4 => fprintf(
                    stderr,
                    c"  %d %s \"%s\"\n".as_ptr().cast(),
                    index,
                    type_name,
                    lua::lua_tolstring(l, index, core::ptr::null_mut()),
                ),
                3 => fprintf(
                    stderr,
                    c"  %d %s %ld\n".as_ptr().cast(),
                    index,
                    type_name,
                    lua::lua_tointeger(l, index) as core::ffi::c_long,
                ),
                7 => fprintf(
                    stderr,
                    c"  %d %s %p\n".as_ptr().cast(),
                    index,
                    type_name,
                    lua::lua_touserdata(l, index),
                ),
                _ => fprintf(stderr, c"  %d %s\n".as_ptr().cast(), index, type_name),
            };
        }
    }
}
