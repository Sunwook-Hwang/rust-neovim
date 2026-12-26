//! Lua pipe handles, named connections, and descriptor pairs.

use super::native;
use super::{HandleKind, LuvStack, ReqKind, SafeMethod, handle, req, stream};
use crate::runtime_rs::uv::luv_pipe_tty as uv;

const LUA_TBOOLEAN: i32 = 1;
const LUA_TNUMBER: i32 = 3;
const LUA_TTABLE: i32 = 5;

fn new(s: LuvStack) -> i32 {
    let ipc_type = s.type_at(1);
    if ipc_type > 0 && ipc_type != LUA_TBOOLEAN {
        s.arg_error(1, c"Expected boolean or nil");
    }
    let ipc = i32::from(s.to_bool(1));
    handle::new_with(s, |loop_, pipe| native::uv_pipe_init(loop_, pipe, ipc))
}

fn open(s: LuvStack) -> i32 {
    let fd = |s: LuvStack| s.check_integer(2) as i32;
    handle::run_open_with(s, fd, |pipe, fd| native::uv_pipe_open(pipe, fd))
}

fn bind(s: LuvStack) -> i32 {
    let pipe = handle::check(s, 1);
    s.push_result(native::uv_pipe_bind(pipe.native(), s.check_cstr(2).into()))
}

fn connect(s: LuvStack) -> i32 {
    let pipe = handle::check(s, 1);
    let name = s.check_cstr(2).into();
    let continuation = req::continuation(s, 3);
    let r = req::alloc(s, ReqKind::Connect, continuation);
    let status = pipe.native().submit(|pipe| {
        // SAFETY: the request is new, and rooted until `complete`.
        unsafe { native::uv_pipe_connect(r.native(), pipe, name, stream::complete) };
        0
    });
    req::finish_submit(s, &r, status)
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
    let pipe = handle::check(s, 1);
    let name = s.check_lstring(2);
    let flags = opt_flags(s, 3);
    // SAFETY: `name` is a string of this length, on the stack.
    let status = unsafe { native::uv_pipe_bind2(pipe.native(), name.as_ptr(), name.len(), flags) };
    s.push_result(status)
}

fn connect2(s: LuvStack) -> i32 {
    let pipe = handle::check(s, 1);
    let name = s.check_lstring(2);
    let flags = opt_flags(s, 3);
    let continuation = req::continuation(s, 4);
    let r = req::alloc(s, ReqKind::Connect, continuation);
    // SAFETY: the request is new, and rooted until `complete`. `name` is a string of this length,
    // on the stack.
    let status = pipe.native().submit(|pipe| unsafe {
        native::uv_pipe_connect2(
            r.native(),
            pipe,
            name.as_ptr(),
            name.len(),
            flags,
            stream::complete,
        )
    });
    req::finish_submit(s, &r, status)
}

fn socket_name(s: LuvStack, peer: bool) -> i32 {
    let name: native::PathOf<_> = if peer {
        native::uv_pipe_getpeername
    } else {
        native::uv_pipe_getsockname
    };
    handle::push_path(s, name)
}

fn getsockname(s: LuvStack) -> i32 {
    socket_name(s, false)
}

fn getpeername(s: LuvStack) -> i32 {
    socket_name(s, true)
}

fn pending_instances(s: LuvStack) -> i32 {
    let count = |s: LuvStack| s.check_integer(2) as i32;
    handle::call_arg(s, count, native::uv_pipe_pending_instances);
    0
}

fn pending_count(s: LuvStack) -> i32 {
    handle::integer(s, native::uv_pipe_pending_count, |n| n as isize)
}

fn pending_type(s: LuvStack) -> i32 {
    let kind = handle::call(s, native::uv_pipe_pending_type);
    let Some(name) = HandleKind::name_from_raw(kind) else {
        return 0;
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
    let flags = |s: LuvStack| pipe_chmod_flags(s.check_option(2, &[c"r", c"w", c"rw", c"wr"]));
    handle::run_arg(s, flags, native::uv_pipe_chmod)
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
    s.arg_type_error(index, "table or nil expected");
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
