//! Lua pipe handles, named connections, and descriptor pairs.

use super::{HandleKind, LuvStack, ReqKind, SafeMethod, context, handle, req, stream};
use crate::{
    ffi::luajit as lua,
    runtime_rs::uv::{luv_handle, luv_pipe_tty as uv},
};
use core::ptr;

const KIND: HandleKind = HandleKind::Pipe;
const LUA_TBOOLEAN: i32 = 1;
const LUA_TLIGHTUSERDATA: i32 = 2;
const LUA_TNUMBER: i32 = 3;
const LUA_TSTRING: i32 = 4;
const LUA_TTABLE: i32 = 5;

fn new(s: LuvStack) -> i32 {
    let ipc_type = s.type_at(1);
    if ipc_type > 0 && ipc_type != LUA_TBOOLEAN {
        s.arg_error(1, c"Expected boolean or nil");
    }
    let ipc = i32::from(s.to_bool(1));
    // SAFETY: The Lua stack owns all arguments and the userdata anchors aligned pipe storage.
    unsafe {
        let ctx = context(s.raw());
        let h = handle::alloc(s.raw(), KIND);
        let status = uv::pipe_init((*ctx).loop_, h, ipc);
        if status < 0 {
            handle::discard_uninitialized(s.raw(), h);
            return s.push_error(status);
        }
        handle::setup(s.raw(), ctx, h, KIND);
    }
    1
}

fn open(s: LuvStack) -> i32 {
    let fd = s.check_integer(2) as i32;
    // SAFETY: The handle and descriptor are checked; libuv owns the descriptor on success.
    let status = unsafe { uv::pipe_open(handle::check_kind(s.raw(), 1, KIND), fd) };
    s.push_result(status)
}

fn bind(s: LuvStack) -> i32 {
    // SAFETY: The live pipe and its NUL-terminated name remain valid through the native call.
    let status = unsafe {
        let h = handle::check_kind(s.raw(), 1, KIND);
        let name = lua::luaL_checklstring(s.raw(), 2, ptr::null_mut());
        uv::pipe_bind(h, name)
    };
    s.push_result(status)
}

fn connect(s: LuvStack) -> i32 {
    // SAFETY: Lua validates h and name. The registration roots the request until completion.
    unsafe {
        let ctx = context(s.raw());
        let h = handle::check_kind(s.raw(), 1, KIND);
        let name = lua::luaL_checklstring(s.raw(), 2, ptr::null_mut());
        let continuation = req::continuation(s.raw(), 3);
        let r = req::alloc(s.raw(), ctx, ReqKind::Connect, continuation);
        uv::pipe_connect(r, h, name, stream::complete);
    }
    1
}

fn opt_flags(s: LuvStack, index: i32) -> u32 {
    match s.type_at(index) {
        ..=0 => 0,
        LUA_TNUMBER => s.check_integer(index) as u32,
        LUA_TTABLE => {
            s.get_field(index, c"no_truncate");
            let enabled = s.to_bool(-1);
            s.set_top(-2);
            if enabled { uv::PIPE_NO_TRUNCATE } else { 0 }
        }
        _ => s.arg_error(index, c"expected nil, integer, or table"),
    }
}

fn bind2(s: LuvStack) -> i32 {
    let flags = opt_flags(s, 3);
    // SAFETY: Lua owns the name and its length; libuv reads it before returning.
    let status = unsafe {
        let h = handle::check_kind(s.raw(), 1, KIND);
        let mut len = 0;
        let name = lua::luaL_checklstring(s.raw(), 2, &mut len);
        uv::pipe_bind2(h, name, len, flags)
    };
    s.push_result(status)
}

fn connect2(s: LuvStack) -> i32 {
    let flags = opt_flags(s, 3);
    // SAFETY: The request is anchored until asynchronous completion. A synchronous
    // rejection schedules no callback and leaves the request on top for disposal.
    unsafe {
        let ctx = context(s.raw());
        let h = handle::check_kind(s.raw(), 1, KIND);
        let mut len = 0;
        let name = lua::luaL_checklstring(s.raw(), 2, &mut len);
        let continuation = req::continuation(s.raw(), 4);
        let r = req::alloc(s.raw(), ctx, ReqKind::Connect, continuation);
        let status = uv::pipe_connect2(r, h, name, len, flags, stream::complete);
        if status < 0 {
            req::cleanup(s.raw(), req::detach(r));
            s.set_top(-2);
            return s.push_error(status);
        }
    }
    1
}

fn socket_name(s: LuvStack, peer: bool) -> i32 {
    let mut buf = [0; uv::PATH_CAPACITY];
    // SAFETY: The concrete handle is checked and libuv returns the number of valid bytes.
    match unsafe { uv::pipe_name(handle::check_kind(s.raw(), 1, KIND), &mut buf, peer) } {
        Ok(len) => {
            s.push_bytes(&buf[..len]);
            1
        }
        Err(status) => s.push_error(status),
    }
}

fn getsockname(s: LuvStack) -> i32 {
    socket_name(s, false)
}

fn getpeername(s: LuvStack) -> i32 {
    socket_name(s, true)
}

fn pending_instances(s: LuvStack) -> i32 {
    let count = s.check_integer(2) as i32;
    // SAFETY: Lua validates the pipe and integer count before the native call.
    unsafe { uv::pipe_pending_instances(handle::check_kind(s.raw(), 1, KIND), count) };
    0
}

fn pending_count(s: LuvStack) -> i32 {
    // SAFETY: Lua validates the concrete pipe; libuv returns a scalar count.
    let count = unsafe { uv::pipe_pending_count(handle::check_kind(s.raw(), 1, KIND)) };
    s.push_integer(count as isize);
    1
}

fn pending_type(s: LuvStack) -> i32 {
    // SAFETY: Valid native handle types map to static NUL-terminated names.
    unsafe {
        let h = handle::check_kind(s.raw(), 1, KIND);
        let name = luv_handle::kind_name(uv::pipe_pending_type(h));
        if name.is_null() {
            return 0;
        }
        lua::lua_pushstring(s.raw(), name);
    }
    1
}

/// Pure Safe Rust mapper from `pipe:chmod` Lua option index (`"r"`, `"w"`, `"rw"`, `"wr"`) to libuv flags.
pub const fn pipe_chmod_flags(option_index: i32) -> i32 {
    match option_index {
        0 => uv::READABLE,
        1 => uv::WRITABLE,
        _ => uv::READABLE | uv::WRITABLE,
    }
}

fn chmod(s: LuvStack) -> i32 {
    let flags = pipe_chmod_flags(s.check_option(2, &[c"r", c"w", c"rw", c"wr"]));
    // SAFETY: `handle::check_kind` validates the live `uv_pipe_t` handle.
    let status = unsafe { uv::pipe_chmod(handle::check_kind(s.raw(), 1, KIND), flags) };
    s.push_result(status)
}

fn fd_flags(s: LuvStack, index: i32) -> i32 {
    let kind = s.type_at(index);
    if kind <= 0 {
        return 0;
    }
    if kind == LUA_TTABLE {
        s.get_field(index, c"nonblock");
        let nonblock = s.to_bool(-1);
        s.set_top(-2);
        return if nonblock { uv::NONBLOCK_PIPE } else { 0 };
    }
    // SAFETY: `s.raw()` is a live Lua state for formatting the argument type error.
    unsafe {
        let name = if s.get_metafield(index, c"__name") && s.type_at(-1) == LUA_TSTRING {
            lua::lua_tolstring(s.raw(), -1, ptr::null_mut())
        } else if kind == LUA_TLIGHTUSERDATA {
            c"light userdata".as_ptr().cast()
        } else {
            lua::lua_typename(s.raw(), kind)
        };
        let message = lua::lua_pushfstring(
            s.raw(),
            c"table or nil expected, got %s".as_ptr().cast(),
            name,
        );
        lua::luaL_argerror(s.raw(), index, message)
    }
}

fn pipe(s: LuvStack) -> i32 {
    let read_flags = fd_flags(s, 1);
    let write_flags = fd_flags(s, 2);
    let [read, write] = match uv::pipe_fds(read_flags, write_flags) {
        Ok(fds) => fds,
        Err(status) => return s.push_error(status),
    };
    s.create_table(0, 2);
    s.set_int_field(c"read", read as isize);
    s.set_int_field(c"write", write as isize);
    1
}

pub(super) const FUNCTIONS: &[SafeMethod] = &[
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
pub(super) const METHODS: &[SafeMethod] = &[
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
