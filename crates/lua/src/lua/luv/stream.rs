//! Methods shared by Lua pipe, TCP, and TTY userdata.

use super::{
    CallbackSlot, HandleKind, LuvStack, NOREF, RawHandle, RawReq, ReqKind, SafeMethod, handle, req,
};
use crate::ffi::libc_ext as mem;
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

pub(super) fn check(s: LuvStack, index: i32) -> RawHandle {
    handle::check_member(s, index, c"uv_stream", c"Expected uv_stream userdata")
}

/// Complete a write, shutdown, or connect request on the owning loop.
/// The one-argument callback sees a live request until it returns.
pub(super) unsafe extern "C-unwind" fn complete(r: RawReq, status: i32) {
    // SAFETY: request userdata and continuation remain rooted during the callback; Lua may inspect r.
    unsafe {
        let data = req::data(r);
        let s = LuvStack::from_raw((*(*data).ctx).state);
        s.push_status(status);
        req::fulfill(s, &*data, 1);
        req::detach(r);
        req::cleanup(s, data);
    }
}

/// Shared `extern "C"` request completion callback for libuv `uv_connect_cb` / `uv_udp_send_cb`.
pub(super) unsafe extern "C" fn complete_cb(raw_req: *mut c_void, status: i32) {
    // SAFETY: The submission owns its request through this completion callback.
    unsafe { complete(raw_req, status) };
}

fn submitted(s: LuvStack, r: RawReq, status: i32) -> i32 {
    if status < 0 {
        // SAFETY: r is the top userdata; a synchronous rejection schedules no callback.
        unsafe { req::cleanup(s, req::detach(r)) };
        s.set_top(-2);
        return s.push_error(status);
    }
    1
}

fn shutdown(s: LuvStack) -> i32 {
    // SAFETY: Lua owns the checked stream and the new request roots its continuation.
    let (r, status) = unsafe {
        let h = check(s, 1);
        let cb = req::continuation(s, 2);
        let r = req::alloc(s, ReqKind::Shutdown, cb);
        (r, uv::shutdown(r, h, complete))
    };
    submitted(s, r, status)
}

unsafe extern "C-unwind" fn connection(h: RawHandle, status: i32) {
    // SAFETY: libuv supplies the registered live stream on this context's loop.
    unsafe {
        let data = handle::data(h);
        LuvStack::from_raw((*(*data).ctx).state).push_status(status);
        handle::call_callback(data, CallbackSlot::Event, 1);
    }
}

fn listen(s: LuvStack) -> i32 {
    let backlog = s.check_integer(2) as i32;
    // SAFETY: callback registration roots the function for the lifetime of this stream.
    let status = unsafe {
        let h = check(s, 1);
        handle::set_callback(s, &mut *handle::data(h), CallbackSlot::Event, 3);
        uv::listen(h, backlog, connection)
    };
    s.push_result(status)
}

fn accept(s: LuvStack) -> i32 {
    // SAFETY: both stream arguments are checked before invoking libuv.
    let status = unsafe { uv::accept_stream(check(s, 1), check(s, 2)) };
    s.push_result(status)
}

unsafe extern "C-unwind" fn on_read(h: RawHandle, nread: isize, buf: *const c_void) {
    // SAFETY: libuv passes one descriptor from allocate_read; any positive nread fits that buffer.
    unsafe {
        let data = handle::data(h);
        let s = LuvStack::from_raw((*(*data).ctx).state);
        let bytes = (*buf.cast::<uv::Buffer>()).base;
        let action = classify_read_result(nread);
        if let ReadAction::Data(len) = action {
            s.push_nil();
            let slice = if len == 0 || bytes.is_null() {
                &[]
            } else {
                core::slice::from_raw_parts(bytes, len)
            };
            s.push_bytes(slice);
        }
        mem::free(bytes.cast());
        let nargs = match action {
            ReadAction::Ignore => return,
            ReadAction::Eof => 0,
            ReadAction::Error(code) => {
                s.push_status(code);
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
        let h = check(s, 1);
        handle::set_callback(s, &mut *handle::data(h), CallbackSlot::Event, 2);
        uv::start_read(h, on_read)
    };
    s.push_result(status)
}

fn read_stop(s: LuvStack) -> i32 {
    // SAFETY: the validated stream belongs to this Lua VM.
    let status = unsafe { uv::stop_read(check(s, 1)) };
    s.push_result(status)
}

/// Buffer descriptors and converted Lua strings are anchored on the caller's stack.
/// Use their addresses while these stack values are live; use retain for deferred I/O.
pub(super) struct Buffers {
    descriptors: Vec<uv::Buffer>,
    values: i32,
    table: bool,
}

impl Buffers {
    pub(super) fn as_ptr(&self) -> *const uv::Buffer {
        self.descriptors.as_ptr()
    }

    pub(super) fn count(&self) -> u32 {
        self.descriptors.len() as u32
    }
}

#[inline(never)]
pub(super) fn buffers(s: LuvStack, index: i32) -> Buffers {
    let i = handle::resolve_stack_index(s.get_top(), index);
    let table = s.type_at(i) == 5;
    let count = if table {
        let n = s.obj_len(i);
        if n == 0 {
            s.arg_error(index, c"expected non-empty table of strings");
        }
        n
    } else {
        if !s.is_string(i) {
            let name = super::lua_type_name(s.type_at(i));
            let msg = std::ffi::CString::new(format!(
                "data must be string or table of strings, got {name}"
            ))
            .unwrap_or_else(|_| {
                std::ffi::CString::new("data must be string or table of strings").unwrap()
            });
            s.arg_error(index, &msg);
        }
        1
    };
    if !is_valid_buffer_count(count) {
        s.raise_error("Failed to allocate buffer array");
    }
    let values = if table {
        s.create_table(count as i32, 0);
        s.get_top()
    } else {
        i
    };
    let collected: Result<Vec<uv::Buffer>, std::ffi::CString> = (|| {
        let mut descriptors = Vec::with_capacity(count);
        for row in 0..count {
            let source = if table {
                s.raw_geti(i, (row + 1) as i32);
                if !s.is_string(-1) {
                    let name = super::lua_type_name(s.type_at(-1));
                    let msg = std::ffi::CString::new(format!(
                        "expected table of strings, found {name} in the table"
                    ))
                    .unwrap_or_else(|_| {
                        std::ffi::CString::new("expected table of strings").unwrap()
                    });
                    return Err(msg);
                }
                -1
            } else {
                i
            };
            let bytes = s.bytes_at(source);
            descriptors.push(uv::Buffer::new(bytes.as_ptr().cast_mut(), bytes.len()));
            if table {
                s.raw_seti(values, (row + 1) as i32);
            }
        }
        Ok(descriptors)
    })();
    let descriptors = match collected {
        Ok(d) => d,
        Err(msg) => s.arg_error(index, &msg),
    };
    Buffers {
        descriptors,
        values,
        table,
    }
}

impl Buffers {
    #[inline(never)]
    pub(super) fn retain(&self, s: LuvStack, data: &mut req::ReqData) {
        if !self.table {
            req::root_data(s, data, self.values);
            return;
        }
        let mut refs = Vec::with_capacity(self.descriptors.len());
        for row in 0..self.descriptors.len() {
            s.raw_geti(self.values, (row + 1) as i32);
            refs.push(s.ref_registry());
        }
        data.set_multi_refs(refs);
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
        let h = check(s, 1);
        let send = if transfer {
            check(s, 3)
        } else {
            ptr::null_mut()
        };
        let bufs = buffers(s, 2);
        if immediate {
            return s.push_result(uv::try_write(h, bufs.as_ptr(), bufs.count(), send));
        }
        let reference = if cb_supplied {
            s.push_value(cb_index);
            s.ref_registry()
        } else {
            NOREF
        };
        let r = req::alloc(s, ReqKind::Write, reference);
        bufs.retain(s, &mut *req::data(r));
        submitted(
            s,
            r,
            uv::write(r, h, bufs.as_ptr(), bufs.count(), send, complete),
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

fn stream_bool_query(s: LuvStack, op: unsafe extern "C" fn(*const c_void) -> i32) -> i32 {
    // SAFETY: `check` validates the live stream handle before invoking `op`.
    let flag = unsafe { op(check(s, 1)) != 0 };
    s.push_bool(flag);
    1
}

fn readable(s: LuvStack) -> i32 {
    stream_bool_query(s, uv::readable)
}

fn writable(s: LuvStack) -> i32 {
    stream_bool_query(s, uv::writable)
}

fn set_blocking(s: LuvStack) -> i32 {
    s.check_type(2, 1);
    let blocking = i32::from(s.to_bool(2));
    // SAFETY: `check` validates the live stream handle on this stack.
    let status = unsafe { uv::set_blocking(check(s, 1), blocking) };
    s.push_result(status)
}

pub(super) fn queue_size(s: LuvStack) -> i32 {
    // SAFETY: the native query receives a live checked stream.
    let pending = unsafe { uv::pending_write_bytes(check(s, 1)) };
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

pub(super) fn register_metatable(s: LuvStack, kind: HandleKind, methods: &[SafeMethod]) {
    handle::register_metatable(s, kind, methods);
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
