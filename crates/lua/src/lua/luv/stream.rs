//! Methods shared by Lua pipe, TCP, and TTY userdata.

use super::{
    CallbackSlot, HandleKind, LuvStack, Method, NOREF, REGISTRY, RawHandle, RawReq, ReqKind,
    SafeMethod, context, handle, push_status, req,
};
use crate::ffi::{libc_ext as mem, luajit as lua};
use crate::lua::converter::State;
use crate::runtime_rs::uv::luv_stream as uv;
use core::{ffi::c_void, ptr};

/// Classification of a `uv_read_cb` `nread` status code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ReadAction {
    Ignore,
    Eof,
    Error(i32),
    Data(usize),
}

/// Pure Safe Rust classification of `nread` in `on_read`.
pub(super) fn classify_read_result(nread: isize) -> ReadAction {
    match nread {
        0 => ReadAction::Ignore,
        uv::EOF => ReadAction::Eof,
        n if n < 0 => ReadAction::Error(n as i32),
        n => ReadAction::Data(n as usize),
    }
}

/// Pure Safe Rust bounds check for `uv_buf_t` descriptor array allocation.
pub(super) fn is_valid_buffer_count(count: usize) -> bool {
    count <= i32::MAX as usize && count <= usize::MAX / size_of::<uv::Buffer>()
}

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

fn submitted(s: LuvStack, r: RawReq, status: i32) -> i32 {
    if status < 0 {
        // SAFETY: r is the top userdata; a synchronous rejection schedules no callback.
        unsafe { req::cleanup(s.raw(), req::detach(r)) };
        s.set_top(-2);
        return s.push_error(status);
    }
    1
}

fn shutdown(s: LuvStack) -> i32 {
    // SAFETY: Lua owns the checked stream and the new request roots its continuation.
    let (r, status) = unsafe {
        let h = check(s.raw(), 1);
        let cb = req::continuation(s.raw(), 2);
        let r = req::alloc(s.raw(), context(s.raw()), ReqKind::Shutdown, cb);
        (r, uv::shutdown(r, h, complete))
    };
    submitted(s, r, status)
}

unsafe extern "C-unwind" fn connection(h: RawHandle, status: i32) {
    // SAFETY: libuv supplies the registered live stream on this context's loop.
    unsafe {
        let data = handle::data(h);
        push_status((*(*data).ctx).state, status);
        handle::call_callback(data, CallbackSlot::Event, 1);
    }
}

fn listen(s: LuvStack) -> i32 {
    let backlog = s.check_integer(2) as i32;
    // SAFETY: callback registration roots the function for the lifetime of this stream.
    let status = unsafe {
        let h = check(s.raw(), 1);
        handle::set_callback(s.raw(), handle::data(h), CallbackSlot::Event, 3);
        uv::listen(h, backlog, connection)
    };
    s.push_result(status)
}

fn accept(s: LuvStack) -> i32 {
    // SAFETY: both stream arguments are checked before invoking libuv.
    let status = unsafe { uv::accept_stream(check(s.raw(), 1), check(s.raw(), 2)) };
    s.push_result(status)
}

unsafe extern "C-unwind" fn on_read(h: RawHandle, nread: isize, buf: *const c_void) {
    // SAFETY: libuv passes one descriptor from allocate_read; any positive nread fits that buffer.
    unsafe {
        let data = handle::data(h);
        let l = (*(*data).ctx).state;
        let bytes = (*buf.cast::<uv::Buffer>()).base;
        let action = classify_read_result(nread);
        if let ReadAction::Data(len) = action {
            lua::lua_pushnil(l);
            lua::lua_pushlstring(l, bytes, len);
        }
        mem::free(bytes.cast());
        let nargs = match action {
            ReadAction::Ignore => return,
            ReadAction::Eof => 0,
            ReadAction::Error(code) => {
                push_status(l, code);
                1
            }
            ReadAction::Data(_) => 2,
        };
        handle::call_callback(data, CallbackSlot::Event, nargs);
    }
}

fn read_start(s: LuvStack) -> i32 {
    // SAFETY: set_callback anchors the callable and the live stream owns its registration.
    let status = unsafe {
        let h = check(s.raw(), 1);
        handle::set_callback(s.raw(), handle::data(h), CallbackSlot::Event, 2);
        uv::start_read(h, on_read)
    };
    s.push_result(status)
}

fn read_stop(s: LuvStack) -> i32 {
    // SAFETY: the validated stream belongs to this Lua VM.
    let status = unsafe { uv::stop_read(check(s.raw(), 1)) };
    s.push_result(status)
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
        if !is_valid_buffer_count(count) {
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

fn write_impl(s: LuvStack, transfer: bool, immediate: bool) -> i32 {
    let cb_index = if transfer { 4 } else { 3 };
    let cb_supplied = !immediate && s.type_at(cb_index) > 0;
    if cb_supplied {
        s.check_callable(cb_index);
    }
    // SAFETY: both streams are checked in argument order. Buffer strings stay on the stack
    // through submission and are registry-rooted before any asynchronous operation starts.
    unsafe {
        let h = check(s.raw(), 1);
        let send = if transfer {
            check(s.raw(), 3)
        } else {
            ptr::null_mut()
        };
        let bufs = buffers(s.raw(), 2);
        if immediate {
            return s.push_result(uv::try_write(h, bufs.descriptors, bufs.count, send));
        }
        let reference = if cb_supplied {
            s.push_value(cb_index);
            s.ref_registry()
        } else {
            NOREF
        };
        let r = req::alloc(s.raw(), context(s.raw()), ReqKind::Write, reference);
        bufs.retain(s.raw(), req::data(r));
        submitted(
            s,
            r,
            uv::write(r, h, bufs.descriptors, bufs.count, send, complete),
        )
    }
}

fn write(s: LuvStack) -> i32 {
    write_impl(s, false, false)
}

fn write2(s: LuvStack) -> i32 {
    write_impl(s, true, false)
}

fn try_write(s: LuvStack) -> i32 {
    write_impl(s, false, true)
}

fn try_write2(s: LuvStack) -> i32 {
    write_impl(s, true, true)
}

fn readable(s: LuvStack) -> i32 {
    // SAFETY: check validates the handle and Lua accepts a native boolean.
    let is_readable = unsafe { uv::readable(check(s.raw(), 1)) != 0 };
    s.push_bool(is_readable);
    1
}

fn writable(s: LuvStack) -> i32 {
    // SAFETY: check validates the handle and Lua accepts a native boolean.
    let is_writable = unsafe { uv::writable(check(s.raw(), 1)) != 0 };
    s.push_bool(is_writable);
    1
}

fn set_blocking(s: LuvStack) -> i32 {
    s.check_type(2, 1);
    let blocking = i32::from(s.to_bool(2));
    // SAFETY: `check` validates the live stream handle on this stack.
    let status = unsafe { uv::set_blocking(check(s.raw(), 1), blocking) };
    s.push_result(status)
}

fn queue_size(s: LuvStack) -> i32 {
    // SAFETY: the native query receives a live checked stream.
    let pending = unsafe { uv::pending_write_bytes(check(s.raw(), 1)) };
    s.push_integer(pending as isize);
    1
}

pub(super) const METHODS: &[SafeMethod] = &[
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

pub(super) const MODULE_FUNCTIONS: &[SafeMethod] = &[
    (c"stream_set_blocking", set_blocking),
    (c"stream_get_write_queue_size", queue_size),
];

pub(super) fn register_metatable_with_safe(
    s: LuvStack,
    kind: HandleKind,
    methods: &[Method],
    safe_methods: &[SafeMethod],
) {
    handle::register_metatable_with_safe(s, kind, methods, safe_methods);
    s.get_registry_field(c"uv_stream");
    s.get_registry_field(kind.metatable());
    s.get_field(-1, c"__index");
    s.register_safe_functions(METHODS);
    s.register_safe_functions(&[
        (c"set_blocking", set_blocking),
        (c"get_write_queue_size", queue_size),
    ]);
    s.set_top(-2);
    s.push_bool(true);
    s.raw_set(-3);
    s.set_top(-2);
}

#[cfg(test)]
#[inline(never)]
pub(super) unsafe fn register_metatable(l: *mut State, kind: HandleKind, methods: &[Method]) {
    // SAFETY: Caller guarantees `l` is a valid live `lua_State*`.
    let s = unsafe { LuvStack::from_raw(l) };
    register_metatable_with_safe(s, kind, methods, &[]);
}

#[cfg(test)]
mod stream_safe_tests {
    use super::{ReadAction, classify_read_result, is_valid_buffer_count, uv};

    #[test]
    fn classify_read_result_maps_zero_eof_error_and_data() {
        assert_eq!(classify_read_result(0), ReadAction::Ignore);
        assert_eq!(classify_read_result(uv::EOF), ReadAction::Eof);
        assert_eq!(classify_read_result(-13), ReadAction::Error(-13));
        assert_eq!(classify_read_result(128), ReadAction::Data(128));
    }

    #[test]
    fn is_valid_buffer_count_enforces_i32_and_overflow_bounds() {
        assert!(is_valid_buffer_count(0));
        assert!(is_valid_buffer_count(1024));
        assert!(!is_valid_buffer_count(usize::MAX));
    }
}

#[cfg(test)]
mod tests;
