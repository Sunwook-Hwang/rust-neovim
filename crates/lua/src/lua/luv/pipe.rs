//! Lua pipe handles, named connections, and descriptor pairs.

use super::{HandleKind, LuvStack, ReqKind, SafeMethod, context, handle, req, stream};
use crate::runtime_rs::uv::{luv_handle, luv_pipe_tty as uv};
use core::ffi::CStr;

const KIND: HandleKind = HandleKind::Pipe;
const LUA_TBOOLEAN: i32 = 1;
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
    handle::run_handle_op_i32(s, KIND, fd, uv::pipe_open)
}

fn bind(s: LuvStack) -> i32 {
    let h = handle::check_kind(s, 1, KIND);
    let name = s.check_cstr_ptr(2);
    // SAFETY: The live pipe and its NUL-terminated name remain valid through the native call.
    let status = unsafe { uv::pipe_bind(h, name) };
    s.push_result(status)
}

fn connect(s: LuvStack) -> i32 {
    let h = handle::check_kind(s, 1, KIND);
    let name = s.check_cstr_ptr(2);
    let continuation = req::continuation(s, 3);
    // SAFETY: Lua validates `h` and `name`. The registration roots the request until completion.
    unsafe {
        let ctx = context(s.raw());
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
    let h = handle::check_kind(s, 1, KIND);
    let name = s.check_lstring(2);
    // SAFETY: Lua owns `name` on the stack; libuv reads it before returning.
    let status = unsafe { uv::pipe_bind2(h, name.as_ptr(), name.len(), flags) };
    s.push_result(status)
}

fn connect2(s: LuvStack) -> i32 {
    let flags = opt_flags(s, 3);
    let h = handle::check_kind(s, 1, KIND);
    let name = s.check_lstring(2);
    let (name_ptr, name_len) = (name.as_ptr(), name.len());
    let continuation = req::continuation(s, 4);
    // SAFETY: The request is anchored until asynchronous completion. A synchronous
    // rejection schedules no callback and leaves the request on top for disposal.
    unsafe {
        let ctx = context(s.raw());
        let r = req::alloc(s.raw(), ctx, ReqKind::Connect, continuation);
        let status = uv::pipe_connect2(r, h, name_ptr, name_len, flags, stream::complete);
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
    match unsafe { uv::pipe_name(handle::check_kind(s, 1, KIND), &mut buf, peer) } {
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
    unsafe { uv::pipe_pending_instances(handle::check_kind(s, 1, KIND), count) };
    0
}

fn pending_count(s: LuvStack) -> i32 {
    // SAFETY: Lua validates the concrete pipe; libuv returns a scalar count.
    let count = unsafe { uv::pipe_pending_count(handle::check_kind(s, 1, KIND)) };
    s.push_integer(count as isize);
    1
}

fn pending_type(s: LuvStack) -> i32 {
    let h = handle::check_kind(s, 1, KIND);
    // SAFETY: Valid native handle types map to static NUL-terminated names.
    let name = unsafe {
        let ptr = luv_handle::kind_name(uv::pipe_pending_type(h));
        if ptr.is_null() {
            return 0;
        }
        CStr::from_ptr(ptr.cast())
    };
    s.push_cstr(name);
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
    handle::run_handle_op_i32(s, KIND, flags, uv::pipe_chmod)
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
    let got = if s.get_metafield(index, c"__name") && s.type_at(-1) == LUA_TSTRING {
        let name = String::from_utf8_lossy(s.bytes_at(-1)).into_owned();
        s.pop(1);
        name
    } else {
        super::lua_type_name(kind).to_owned()
    };
    let msg = std::ffi::CString::new(format!("table or nil expected, got {got}"))
        .unwrap_or_else(|_| std::ffi::CString::new("table or nil expected").unwrap());
    s.arg_error(index, &msg);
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
