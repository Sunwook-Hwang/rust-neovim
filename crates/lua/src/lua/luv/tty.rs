//! Lua terminal handles and virtual-terminal state.

use super::{HandleKind, Method, context, error, handle, register_functions, result, stream};
use crate::{ffi::luajit as lua, lua::converter::State, runtime_rs::uv::luv_pipe_tty as uv};
use core::ptr;

const KIND: HandleKind = HandleKind::Tty;

unsafe extern "C-unwind" fn new(l: *mut State) -> i32 {
    // SAFETY: Lua validates the args before creating aligned UV_TTY storage.
    unsafe {
        let ctx = context(l);
        let fd = lua::luaL_checkinteger(l, 1) as i32;
        lua::luaL_checktype(l, 2, 1); // LUA_TBOOLEAN
        let readable = lua::lua_toboolean(l, 2);
        let h = handle::alloc(l, KIND);
        let status = uv::tty_init((*ctx).loop_, h, fd, readable);
        if status < 0 {
            handle::discard_uninitialized(l, h);
            return error(l, status);
        }
        handle::setup(l, ctx, h, KIND);
        1
    }
}

unsafe extern "C-unwind" fn set_mode(l: *mut State) -> i32 {
    // SAFETY: Lua validates the handle and mode, and the option array ends in null.
    unsafe {
        let h = handle::check_kind(l, 1, KIND);
        let mode = if lua::lua_isnumber(l, 2) != 0 {
            let mode = lua::lua_tonumber(l, 2) as i32;
            if !(0..=3).contains(&mode) {
                return lua::luaL_argerror(l, 2, c"Unknown tty mode value".as_ptr().cast());
            }
            mode
        } else {
            let options = [
                c"normal".as_ptr().cast(),
                c"raw".as_ptr().cast(),
                c"io".as_ptr().cast(),
                c"raw_vt".as_ptr().cast(),
                ptr::null(),
            ];
            lua::luaL_checkoption(l, 2, ptr::null(), options.as_ptr())
        };
        result(l, uv::tty_set_mode(h, mode))
    }
}

unsafe extern "C-unwind" fn reset_mode(l: *mut State) -> i32 {
    // SAFETY: Lua supplies the live state receiving the native status.
    unsafe { result(l, uv::tty_reset_mode()) }
}

unsafe extern "C-unwind" fn get_winsize(l: *mut State) -> i32 {
    // SAFETY: The concrete TTY handle is validated before the native query.
    unsafe {
        let h = handle::check_kind(l, 1, KIND);
        match uv::tty_winsize(h) {
            Ok((width, height)) => {
                lua::lua_pushinteger(l, width as isize);
                lua::lua_pushinteger(l, height as isize);
                2
            }
            Err(status) => error(l, status),
        }
    }
}

#[unsafe(export_name = "luv_tty_set_vterm_state")]
pub(super) unsafe extern "C-unwind" fn set_vterm_state(l: *mut State) -> i32 {
    // SAFETY: Lua checks the two native enumeration values in a null-terminated option array.
    unsafe {
        let options = [
            c"supported".as_ptr().cast(),
            c"unsupported".as_ptr().cast(),
            ptr::null(),
        ];
        uv::tty_set_vterm_state(lua::luaL_checkoption(l, 1, ptr::null(), options.as_ptr()));
        0
    }
}

#[unsafe(export_name = "luv_tty_get_vterm_state")]
pub(super) unsafe extern "C-unwind" fn get_vterm_state(l: *mut State) -> i32 {
    // SAFETY: Lua supplies the live state receiving either a static name or the error.
    unsafe {
        let name = match uv::tty_get_vterm_state() {
            Ok(0) => c"supported",
            Ok(1) => c"unsupported",
            Ok(value) => {
                return lua::luaL_error(
                    l,
                    c"unexpected uv_tty_vtermstate: %d".as_ptr().cast(),
                    value,
                );
            }
            Err(status) => return error(l, status),
        };
        lua::lua_pushstring(l, name.as_ptr().cast());
        1
    }
}

pub(super) unsafe fn register(l: *mut State) {
    const FUNCTIONS: &[Method] = &[
        (c"new_tty", new),
        (c"tty_set_mode", set_mode),
        (c"tty_reset_mode", reset_mode),
        (c"tty_get_winsize", get_winsize),
        (c"tty_set_vterm_state", set_vterm_state),
        (c"tty_get_vterm_state", get_vterm_state),
    ];
    // SAFETY: The caller initialized common handle and stream membership and left the module on top.
    unsafe {
        register_functions(l, FUNCTIONS);
        stream::register_metatable(
            l,
            KIND,
            &[(c"set_mode", set_mode), (c"get_winsize", get_winsize)],
        );
    }
}
