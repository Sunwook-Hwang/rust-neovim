//! Methods shared by Lua pipe, TCP, and TTY userdata.

use super::{
    CallbackSlot, HandleKind, Method, NOREF, REGISTRY, RawHandle, RawReq, ReqKind, check_callable,
    context, error, handle, push_status, register_functions, req, result,
};
use crate::ffi::{libc_ext as mem, luajit as lua};
use crate::lua::converter::State;
use crate::runtime_rs::uv::luv_stream as uv;
use core::{ffi::c_void, ptr};

pub(super) unsafe fn check(l: *mut State, index: i32) -> RawHandle {
    // SAFETY: handle checks the concrete metatable in the VM's stream membership table.
    unsafe { handle::check_member(l, index, c"uv_stream", c"Expected uv_stream userdata") }
}

/// Complete a write, shutdown, or connect request on the owning loop.
/// The one-argument callback sees a live request until it returns.
pub(super) unsafe extern "C-unwind" fn complete(r: RawReq, status: i32) {
    // SAFETY: request userdata and continuation remain rooted during the callback; Lua may inspect r.
    unsafe {
        let data = req::data(r);
        let l = (*(*data).ctx).state;
        push_status(l, status);
        req::fulfill(l, data, 1);
        req::detach(r);
        req::cleanup(l, data);
    }
}

unsafe fn submitted(l: *mut State, r: RawReq, status: i32) -> i32 {
    // SAFETY: r is the top userdata; a synchronous rejection schedules no callback.
    unsafe {
        if status < 0 {
            req::cleanup(l, req::detach(r));
            lua::lua_settop(l, -2);
            return error(l, status);
        }
    }
    1
}

unsafe extern "C-unwind" fn shutdown(l: *mut State) -> i32 {
    // SAFETY: Lua owns the checked stream and the new request roots its continuation.
    unsafe {
        let h = check(l, 1);
        let cb = req::continuation(l, 2);
        let r = req::alloc(l, context(l), ReqKind::Shutdown, cb);
        submitted(l, r, uv::shutdown(r, h, complete))
    }
}

unsafe extern "C-unwind" fn connection(h: RawHandle, status: i32) {
    // SAFETY: libuv supplies the registered live stream on this context's loop.
    unsafe {
        let data = handle::data(h);
        push_status((*(*data).ctx).state, status);
        handle::call_callback(data, CallbackSlot::Event, 1);
    }
}

unsafe extern "C-unwind" fn listen(l: *mut State) -> i32 {
    // SAFETY: callback registration roots the function for the lifetime of this stream.
    unsafe {
        let h = check(l, 1);
        let backlog = lua::luaL_checkinteger(l, 2) as i32;
        handle::set_callback(l, handle::data(h), CallbackSlot::Event, 3);
        result(l, uv::listen(h, backlog, connection))
    }
}

unsafe extern "C-unwind" fn accept(l: *mut State) -> i32 {
    // SAFETY: both stream arguments are checked before invoking libuv.
    unsafe { result(l, uv::accept_stream(check(l, 1), check(l, 2))) }
}

unsafe extern "C-unwind" fn on_read(h: RawHandle, nread: isize, buf: *const c_void) {
    // SAFETY: libuv passes one descriptor from allocate_read; any positive nread fits that buffer.
    unsafe {
        let data = handle::data(h);
        let l = (*(*data).ctx).state;
        let bytes = (*buf.cast::<uv::Buffer>()).base;
        if nread > 0 {
            lua::lua_pushnil(l);
            lua::lua_pushlstring(l, bytes, nread as usize);
        }
        mem::free(bytes.cast());
        let nargs = match nread {
            0 => return,
            uv::EOF => 0,
            n if n < 0 => {
                push_status(l, n as i32);
                1
            }
            _ => 2,
        };
        handle::call_callback(data, CallbackSlot::Event, nargs);
    }
}

unsafe extern "C-unwind" fn read_start(l: *mut State) -> i32 {
    // SAFETY: set_callback anchors the callable and the live stream owns its registration.
    unsafe {
        let h = check(l, 1);
        handle::set_callback(l, handle::data(h), CallbackSlot::Event, 2);
        result(l, uv::start_read(h, on_read))
    }
}

unsafe extern "C-unwind" fn read_stop(l: *mut State) -> i32 {
    // SAFETY: the validated stream belongs to this Lua VM.
    unsafe { result(l, uv::stop_read(check(l, 1))) }
}

/// Buffer descriptors and converted Lua strings are anchored on the caller's stack.
/// Use their addresses while these stack values are live; use retain for deferred I/O.
pub(super) struct Buffers {
    pub(super) descriptors: *const uv::Buffer,
    pub(super) count: u32,
    values: i32,
    table: bool,
}

#[inline(never)]
pub(super) unsafe fn buffers(l: *mut State, index: i32) -> Buffers {
    // SAFETY: Lua owns both the descriptor userdata and the temporary table holding the string
    // conversions. No Rust allocation needs destruction if Lua raises an argument or memory error.
    unsafe {
        let i = if index < 0 {
            lua::lua_gettop(l) + index + 1
        } else {
            index
        };
        let table = lua::lua_type(l, i) == 5;
        let count = if table {
            let n = lua::lua_objlen(l, i);
            if n == 0 {
                lua::luaL_argerror(
                    l,
                    index,
                    c"expected non-empty table of strings".as_ptr().cast(),
                );
            }
            n
        } else {
            if lua::lua_isstring(l, i) == 0 {
                let name = lua::lua_typename(l, lua::lua_type(l, i));
                let msg = lua::lua_pushfstring(
                    l,
                    c"data must be string or table of strings, got %s"
                        .as_ptr()
                        .cast(),
                    name,
                );
                lua::luaL_argerror(l, index, msg);
            }
            1
        };
        if count > i32::MAX as usize || count > usize::MAX / size_of::<uv::Buffer>() {
            lua::luaL_error(l, c"Failed to allocate buffer array".as_ptr().cast());
        }
        let descriptors =
            lua::lua_newuserdata(l, count * size_of::<uv::Buffer>()).cast::<uv::Buffer>();
        let values = if table {
            lua::lua_createtable(l, count as i32, 0);
            lua::lua_gettop(l)
        } else {
            i
        };
        for row in 0..count {
            let source = if table {
                lua::lua_rawgeti(l, i, (row + 1) as i32);
                if lua::lua_isstring(l, -1) == 0 {
                    let name = lua::lua_typename(l, lua::lua_type(l, -1));
                    let msg = lua::lua_pushfstring(
                        l,
                        c"expected table of strings, found %s in the table"
                            .as_ptr()
                            .cast(),
                        name,
                    );
                    lua::luaL_argerror(l, index, msg);
                }
                -1
            } else {
                i
            };
            let mut length = 0;
            let bytes = lua::lua_tolstring(l, source, &mut length);
            descriptors
                .add(row)
                .write(uv::Buffer::new(bytes.cast_mut(), length));
            if table {
                lua::lua_rawseti(l, values, (row + 1) as i32);
            }
        }
        Buffers {
            descriptors,
            count: count as u32,
            values,
            table,
        }
    }
}

impl Buffers {
    #[inline(never)]
    pub(super) unsafe fn retain(&self, l: *mut State, data: *mut req::ReqData) {
        // SAFETY: data is a fresh request in this VM. cleanup owns the NOREF-terminated array
        // and each registry ref; advance the terminator whenever one more reference is added.
        unsafe {
            if !self.table {
                req::root_data(l, data, self.values);
                return;
            }
            let refs = mem::calloc(self.count as usize + 1, size_of::<i32>()).cast::<i32>();
            if refs.is_null() {
                lua::luaL_error(l, c"Failed to allocate refs array".as_ptr().cast());
            }
            refs.write(NOREF);
            (*data).data_ref = req::MULTIREF;
            (*data).data = refs.cast();
            for row in 0..self.count as usize {
                lua::lua_rawgeti(l, self.values, (row + 1) as i32);
                let reference = lua::luaL_ref(l, REGISTRY);
                refs.add(row + 1).write(NOREF);
                refs.add(row).write(reference);
            }
        }
    }
}

unsafe fn write_impl(l: *mut State, transfer: bool, immediate: bool) -> i32 {
    // SAFETY: both streams are checked in argument order. Buffer strings stay on the stack
    // through submission and are registry-rooted before any asynchronous operation starts.
    unsafe {
        let h = check(l, 1);
        let send = if transfer {
            check(l, 3)
        } else {
            ptr::null_mut()
        };
        let cb_index = if transfer { 4 } else { 3 };
        let cb_supplied = !immediate && lua::lua_type(l, cb_index) > 0;
        if cb_supplied {
            check_callable(l, cb_index);
        }
        let buffers = buffers(l, 2);
        if immediate {
            return result(
                l,
                uv::try_write(h, buffers.descriptors, buffers.count, send),
            );
        }
        let reference = if cb_supplied {
            lua::lua_pushvalue(l, cb_index);
            lua::luaL_ref(l, REGISTRY)
        } else {
            NOREF
        };
        let r = req::alloc(l, context(l), ReqKind::Write, reference);
        buffers.retain(l, req::data(r));
        submitted(
            l,
            r,
            uv::write(r, h, buffers.descriptors, buffers.count, send, complete),
        )
    }
}

unsafe extern "C-unwind" fn write(l: *mut State) -> i32 {
    // SAFETY: write_impl validates this Lua entry point's arguments.
    unsafe { write_impl(l, false, false) }
}

unsafe extern "C-unwind" fn write2(l: *mut State) -> i32 {
    // SAFETY: write_impl validates the extra IPC stream in argument 3.
    unsafe { write_impl(l, true, false) }
}

unsafe extern "C-unwind" fn try_write(l: *mut State) -> i32 {
    // SAFETY: write_impl validates the stream and synchronous payload.
    unsafe { write_impl(l, false, true) }
}

unsafe extern "C-unwind" fn try_write2(l: *mut State) -> i32 {
    // SAFETY: write_impl validates both streams and the synchronous payload.
    unsafe { write_impl(l, true, true) }
}

unsafe extern "C-unwind" fn readable(l: *mut State) -> i32 {
    // SAFETY: check validates the handle and Lua accepts a native boolean.
    unsafe { lua::lua_pushboolean(l, uv::readable(check(l, 1))) };
    1
}

unsafe extern "C-unwind" fn writable(l: *mut State) -> i32 {
    // SAFETY: check validates the handle and Lua accepts a native boolean.
    unsafe { lua::lua_pushboolean(l, uv::writable(check(l, 1))) };
    1
}

unsafe extern "C-unwind" fn set_blocking(l: *mut State) -> i32 {
    // SAFETY: both the stream and the boolean flag are checked on this stack.
    unsafe {
        let h = check(l, 1);
        lua::luaL_checktype(l, 2, 1);
        result(l, uv::set_blocking(h, lua::lua_toboolean(l, 2)))
    }
}

unsafe extern "C-unwind" fn queue_size(l: *mut State) -> i32 {
    // SAFETY: the native query receives a live checked stream.
    unsafe { lua::lua_pushinteger(l, uv::pending_write_bytes(check(l, 1)) as isize) };
    1
}

const METHODS: &[Method] = &[
    (c"shutdown", shutdown),
    (c"listen", listen),
    (c"accept", accept),
    (c"read_start", read_start),
    (c"read_stop", read_stop),
    (c"write", write),
    (c"write2", write2),
    (c"try_write", try_write),
    (c"try_write2", try_write2),
    (c"is_readable", readable),
    (c"is_writable", writable),
];

pub(super) unsafe fn register_module(l: *mut State) {
    // SAFETY: the caller places the live module table on top.
    unsafe {
        register_functions(l, METHODS);
        register_functions(
            l,
            &[
                (c"stream_set_blocking", set_blocking),
                (c"stream_get_write_queue_size", queue_size),
            ],
        );
    }
}

#[inline(never)]
pub(super) unsafe fn register_metatable(l: *mut State, kind: HandleKind, methods: &[Method]) {
    // SAFETY: the caller initializes both membership tables and supplies a concrete pipe/TCP/TTY kind.
    unsafe {
        handle::register_metatable(l, kind, methods);
        lua::lua_getfield(l, REGISTRY, c"uv_stream".as_ptr().cast());
        lua::lua_getfield(l, REGISTRY, kind.metatable().as_ptr().cast());
        lua::lua_getfield(l, -1, c"__index".as_ptr().cast());
        register_functions(l, METHODS);
        register_functions(
            l,
            &[
                (c"set_blocking", set_blocking),
                (c"get_write_queue_size", queue_size),
            ],
        );
        lua::lua_settop(l, -2);
        lua::lua_pushboolean(l, 1);
        lua::lua_rawset(l, -3);
        lua::lua_settop(l, -2);
    }
}

#[cfg(test)]
mod tests;
