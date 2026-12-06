//! Lua pipe handles, named connections, and descriptor pairs.

use super::{
    HandleKind, Method, ReqKind, context, error, handle, register_functions, req, result, stream,
};
use crate::{
    ffi::luajit as lua,
    lua::converter::State,
    runtime_rs::uv::{luv_handle, luv_pipe_tty as uv},
};
use core::ptr;

const KIND: HandleKind = HandleKind::Pipe;
const LUA_TBOOLEAN: i32 = 1;
const LUA_TLIGHTUSERDATA: i32 = 2;
const LUA_TNUMBER: i32 = 3;
const LUA_TSTRING: i32 = 4;
const LUA_TTABLE: i32 = 5;

unsafe extern "C-unwind" fn new(l: *mut State) -> i32 {
    // SAFETY: The Lua stack owns all arguments and the userdata anchors aligned pipe storage.
    unsafe {
        let ctx = context(l);
        let ipc_type = lua::lua_type(l, 1);
        if ipc_type > 0 && ipc_type != LUA_TBOOLEAN {
            return lua::luaL_argerror(l, 1, c"Expected boolean or nil".as_ptr().cast());
        }
        let ipc = lua::lua_toboolean(l, 1);
        let h = handle::alloc(l, KIND);
        let status = uv::pipe_init((*ctx).loop_, h, ipc);
        if status < 0 {
            handle::discard_uninitialized(l, h);
            return error(l, status);
        }
        handle::setup(l, ctx, h, KIND);
        1
    }
}

unsafe extern "C-unwind" fn open(l: *mut State) -> i32 {
    // SAFETY: The handle and descriptor are checked; libuv owns the descriptor on success.
    unsafe {
        let h = handle::check_kind(l, 1, KIND);
        let fd = lua::luaL_checkinteger(l, 2) as i32;
        result(l, uv::pipe_open(h, fd))
    }
}

unsafe extern "C-unwind" fn bind(l: *mut State) -> i32 {
    // SAFETY: The live pipe and its NUL-terminated name remain valid through the native call.
    unsafe {
        let h = handle::check_kind(l, 1, KIND);
        let name = lua::luaL_checklstring(l, 2, ptr::null_mut());
        result(l, uv::pipe_bind(h, name))
    }
}

unsafe extern "C-unwind" fn connect(l: *mut State) -> i32 {
    // SAFETY: Lua validates h and name. The registration roots the request until completion.
    unsafe {
        let ctx = context(l);
        let h = handle::check_kind(l, 1, KIND);
        let name = lua::luaL_checklstring(l, 2, ptr::null_mut());
        let continuation = req::continuation(l, 3);
        let r = req::alloc(l, ctx, ReqKind::Connect, continuation);
        uv::pipe_connect(r, h, name, stream::complete);
        1
    }
}

unsafe fn opt_flags(l: *mut State, index: i32) -> u32 {
    // SAFETY: l is live and index denotes the optional flags argument.
    unsafe {
        match lua::lua_type(l, index) {
            ..=0 => 0,
            LUA_TNUMBER => lua::luaL_checkinteger(l, index) as u32,
            LUA_TTABLE => {
                lua::lua_getfield(l, index, c"no_truncate".as_ptr().cast());
                let enabled = lua::lua_toboolean(l, -1) != 0;
                lua::lua_settop(l, -2);
                if enabled { uv::PIPE_NO_TRUNCATE } else { 0 }
            }
            _ => lua::luaL_argerror(l, index, c"expected nil, integer, or table".as_ptr().cast())
                as u32,
        }
    }
}

unsafe extern "C-unwind" fn bind2(l: *mut State) -> i32 {
    // SAFETY: Lua owns the name and its length; libuv reads it before returning.
    unsafe {
        let h = handle::check_kind(l, 1, KIND);
        let mut len = 0;
        let name = lua::luaL_checklstring(l, 2, &mut len);
        let flags = opt_flags(l, 3);
        result(l, uv::pipe_bind2(h, name, len, flags))
    }
}

unsafe extern "C-unwind" fn connect2(l: *mut State) -> i32 {
    // SAFETY: The request is anchored until asynchronous completion. A synchronous
    // rejection schedules no callback and leaves the request on top for disposal.
    unsafe {
        let ctx = context(l);
        let h = handle::check_kind(l, 1, KIND);
        let mut len = 0;
        let name = lua::luaL_checklstring(l, 2, &mut len);
        let flags = opt_flags(l, 3);
        let continuation = req::continuation(l, 4);
        let r = req::alloc(l, ctx, ReqKind::Connect, continuation);
        let status = uv::pipe_connect2(r, h, name, len, flags, stream::complete);
        if status < 0 {
            req::cleanup(l, req::detach(r));
            lua::lua_settop(l, -2);
            return error(l, status);
        }
        1
    }
}

unsafe fn socket_name(l: *mut State, peer: bool) -> i32 {
    // SAFETY: The concrete handle is checked and libuv returns the number of valid bytes.
    unsafe {
        let h = handle::check_kind(l, 1, KIND);
        let mut buf = [0; uv::PATH_CAPACITY];
        match uv::pipe_name(h, &mut buf, peer) {
            Ok(len) => {
                lua::lua_pushlstring(l, buf.as_ptr(), len);
                1
            }
            Err(status) => error(l, status),
        }
    }
}

unsafe extern "C-unwind" fn getsockname(l: *mut State) -> i32 {
    // SAFETY: Lua supplies a live state containing the concrete pipe argument.
    unsafe { socket_name(l, false) }
}

unsafe extern "C-unwind" fn getpeername(l: *mut State) -> i32 {
    // SAFETY: Lua supplies a live state containing the concrete pipe argument.
    unsafe { socket_name(l, true) }
}

unsafe extern "C-unwind" fn pending_instances(l: *mut State) -> i32 {
    // SAFETY: Lua validates the pipe and integer count before the native call.
    unsafe {
        let h = handle::check_kind(l, 1, KIND);
        let count = lua::luaL_checkinteger(l, 2) as i32;
        uv::pipe_pending_instances(h, count);
        0
    }
}

unsafe extern "C-unwind" fn pending_count(l: *mut State) -> i32 {
    // SAFETY: Lua validates the concrete pipe; libuv returns a scalar count.
    unsafe {
        let h = handle::check_kind(l, 1, KIND);
        lua::lua_pushinteger(l, uv::pipe_pending_count(h) as isize);
        1
    }
}

unsafe extern "C-unwind" fn pending_type(l: *mut State) -> i32 {
    // SAFETY: Valid native handle types map to static NUL-terminated names.
    unsafe {
        let h = handle::check_kind(l, 1, KIND);
        let name = luv_handle::kind_name(uv::pipe_pending_type(h));
        if name.is_null() {
            return 0;
        }
        lua::lua_pushstring(l, name);
        1
    }
}

/// Pure Safe Rust mapper from `pipe:chmod` Lua option index (`"r"`, `"w"`, `"rw"`, `"wr"`) to libuv flags.
pub const fn pipe_chmod_flags(option_index: i32) -> i32 {
    match option_index {
        0 => uv::READABLE,
        1 => uv::WRITABLE,
        _ => uv::READABLE | uv::WRITABLE,
    }
}

unsafe extern "C-unwind" fn chmod(l: *mut State) -> i32 {
    // SAFETY: The checked pipe and null-terminated option array are live throughout the call.
    unsafe {
        let h = handle::check_kind(l, 1, KIND);
        let options = [
            c"r".as_ptr().cast(),
            c"w".as_ptr().cast(),
            c"rw".as_ptr().cast(),
            c"wr".as_ptr().cast(),
            ptr::null(),
        ];
        let flags = pipe_chmod_flags(lua::luaL_checkoption(l, 2, ptr::null(), options.as_ptr()));
        result(l, uv::pipe_chmod(h, flags))
    }
}

unsafe fn fd_flags(l: *mut State, index: i32) -> i32 {
    // SAFETY: The live state owns the options and any temporary values pushed by Lua.
    unsafe {
        let kind = lua::lua_type(l, index);
        if kind <= 0 {
            return 0;
        }
        if kind == LUA_TTABLE {
            lua::lua_getfield(l, index, c"nonblock".as_ptr().cast());
            let nonblock = lua::lua_toboolean(l, -1) != 0;
            lua::lua_settop(l, -2);
            return if nonblock { uv::NONBLOCK_PIPE } else { 0 };
        }

        let name = if lua::luaL_getmetafield(l, index, c"__name".as_ptr().cast()) != 0
            && lua::lua_type(l, -1) == LUA_TSTRING
        {
            lua::lua_tolstring(l, -1, ptr::null_mut())
        } else if kind == LUA_TLIGHTUSERDATA {
            c"light userdata".as_ptr().cast()
        } else {
            lua::lua_typename(l, kind)
        };
        let message =
            lua::lua_pushfstring(l, c"table or nil expected, got %s".as_ptr().cast(), name);
        lua::luaL_argerror(l, index, message)
    }
}

unsafe extern "C-unwind" fn pipe(l: *mut State) -> i32 {
    // SAFETY: The options are validated before native descriptor allocation; Lua receives both fds.
    unsafe {
        let read_flags = fd_flags(l, 1);
        let write_flags = fd_flags(l, 2);
        let [read, write] = match uv::pipe_fds(read_flags, write_flags) {
            Ok(fds) => fds,
            Err(status) => return error(l, status),
        };
        lua::lua_createtable(l, 0, 2);
        lua::lua_pushinteger(l, read as isize);
        lua::lua_setfield(l, -2, c"read".as_ptr().cast());
        lua::lua_pushinteger(l, write as isize);
        lua::lua_setfield(l, -2, c"write".as_ptr().cast());
        1
    }
}

pub(super) unsafe fn register(l: *mut State) {
    const FUNCTIONS: &[Method] = &[
        (c"new_pipe", new),
        (c"pipe", pipe),
        (c"pipe_open", open),
        (c"pipe_bind", bind),
        (c"pipe_connect", connect),
        (c"pipe_bind2", bind2),
        (c"pipe_connect2", connect2),
        (c"pipe_getsockname", getsockname),
        (c"pipe_getpeername", getpeername),
        (c"pipe_pending_instances", pending_instances),
        (c"pipe_pending_count", pending_count),
        (c"pipe_pending_type", pending_type),
        (c"pipe_chmod", chmod),
    ];
    const METHODS: &[Method] = &[
        (c"open", open),
        (c"bind", bind),
        (c"connect", connect),
        (c"bind2", bind2),
        (c"connect2", connect2),
        (c"getsockname", getsockname),
        (c"getpeername", getpeername),
        (c"pending_instances", pending_instances),
        (c"pending_count", pending_count),
        (c"pending_type", pending_type),
        (c"chmod", chmod),
    ];
    // SAFETY: The caller initialized common handle and stream membership and left the module on top.
    unsafe {
        register_functions(l, FUNCTIONS);
        stream::register_metatable(l, KIND, METHODS);
    }
}

#[cfg(test)]
mod pipe_safe_tests {
    use super::{pipe_chmod_flags, uv};

    #[test]
    fn pipe_chmod_flags_maps_option_indices() {
        assert_eq!(pipe_chmod_flags(0), uv::READABLE);
        assert_eq!(pipe_chmod_flags(1), uv::WRITABLE);
        assert_eq!(pipe_chmod_flags(2), uv::READABLE | uv::WRITABLE);
        assert_eq!(pipe_chmod_flags(3), uv::READABLE | uv::WRITABLE);
    }
}
