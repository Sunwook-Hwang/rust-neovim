//! Methods shared by Lua pipe, TCP, and TTY userdata.

use super::handle::HandleData;
use super::native::{self as uv, Done, Native, Stream};
use super::posix as libc;
use super::{CallbackSlot, HandleKind, LuvStack, NOREF, ReqKind, SafeMethod, handle, req};
use crate::runtime_rs::uv::luv_stream::{Buffer, EOF};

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
        EOF => ReadAction::Eof,
        n if n < 0 => ReadAction::Error(n as i32),
        n => ReadAction::Data(n as usize),
    }
}

/// Pure Safe Rust bounds check for `uv_buf_t` descriptor array allocation.
pub(super) fn is_valid_buffer_count(count: usize) -> bool {
    count <= i32::MAX as usize && count <= usize::MAX / size_of::<Buffer>()
}

/// Complete a write, shutdown, or connect request on the owning loop.
/// The one-argument callback sees a live request until it returns.
pub(super) extern "C-unwind" fn complete(r: Done<'_>, status: i32) {
    if let Some(data) = req::ReqData::finished(&r) {
        end(&data, status);
    }
}

/// Call the callback of a request that libuv does not use, and release it.
pub(super) fn end(data: &req::ReqData, status: i32) {
    let s = data.stack();
    s.push_status(status);
    data.fulfill(1);
    data.detach();
    data.cleanup(s);
}

fn shutdown(s: LuvStack) -> i32 {
    let stream = handle::check::<Stream>(s, 1);
    let cb = req::continuation(s, 2);
    let r = req::alloc(s, ReqKind::Shutdown, cb);
    let status = (r.request).submit(|r| uv::uv_shutdown(r, stream.native(), complete));
    req::finish_submit(s, &r, status)
}

extern "C-unwind" fn connection(server: Native<'_, Stream>, status: i32) {
    if let Some(data) = HandleData::of(server) {
        data.stack().push_status(status);
        data.call_callback(CallbackSlot::Event, 1);
    }
}

fn listen(s: LuvStack) -> i32 {
    let stream = handle::check(s, 1);
    let backlog = s.check_integer(2) as i32;
    handle::set_callback(s, &stream, CallbackSlot::Event, 3);
    s.push_result(uv::uv_listen(stream.native(), backlog, connection))
}

fn accept(s: LuvStack) -> i32 {
    let server = handle::check::<Stream>(s, 1);
    let client = handle::check::<Stream>(s, 2);
    let accept = |client| uv::uv_accept(server.native(), client);
    s.push_result(client.native().if_open(accept))
}

/// The bytes that `allocate_bytes` gave to a read, freed with this value.
pub(super) struct ReadBytes(crate::lua::OwnedCAlloc<u8>, usize);

impl ReadBytes {
    /// # Safety
    /// `allocate_bytes` gave the memory of `buffer`, and libuv wrote `len` bytes to it. Nothing
    /// else frees it.
    pub(super) unsafe fn new(buffer: &Buffer, len: usize) -> Self {
        // SAFETY: as the caller says.
        Self(
            unsafe { crate::lua::OwnedCAlloc::from_libc(buffer.base) },
            len,
        )
    }

    pub(super) fn as_slice(&self) -> &[u8] {
        if self.1 == 0 || self.0.is_null() {
            return &[];
        }
        // SAFETY: `new` was told that the allocation has this many bytes.
        unsafe { core::slice::from_raw_parts(self.0.as_ptr(), self.1) }
    }
}

/// Give a read `size` bytes that `ReadBytes` frees, or none when there is no memory.
pub(super) fn allocate_bytes(size: usize, buffer: &mut Buffer) {
    // SAFETY: malloc takes any size.
    let bytes: *mut u8 = unsafe { libc::malloc(size) }.cast();
    *buffer = Buffer::new(bytes, if bytes.is_null() { 0 } else { size });
}

extern "C-unwind" fn allocate_read(_: Native<'_, Stream>, size: usize, buffer: &mut Buffer) {
    allocate_bytes(size, buffer);
}

extern "C-unwind" fn on_read(stream: Native<'_, Stream>, nread: isize, buffer: &Buffer) {
    let action = classify_read_result(nread);
    let len = match action {
        ReadAction::Data(len) => len,
        _ => 0,
    };
    // SAFETY: a read ends with the buffer of `allocate_read` and the number of bytes in it.
    let bytes = unsafe { ReadBytes::new(buffer, len) };
    let Some(data) = HandleData::of(stream) else {
        return;
    };
    let s = data.stack();
    if let ReadAction::Data(_) = action {
        s.push_nil();
        s.push_bytes(bytes.as_slice());
    }
    drop(bytes);
    let nargs = match action {
        ReadAction::Ignore => return,
        ReadAction::Eof => 0,
        ReadAction::Error(code) => {
            s.push_status(code);
            1
        }
        ReadAction::Data(_) => 2,
    };
    data.call_callback(CallbackSlot::Event, nargs);
}

fn read_start(s: LuvStack) -> i32 {
    let stream = handle::check(s, 1);
    handle::set_callback(s, &stream, CallbackSlot::Event, 2);
    s.push_result(uv::uv_read_start(stream.native(), allocate_read, on_read))
}

fn read_stop(s: LuvStack) -> i32 {
    handle::run(s, uv::uv_read_stop)
}

/// Buffer descriptors and converted Lua strings are anchored on the caller's stack.
/// Use their addresses while these stack values are live; use retain for deferred I/O.
pub(super) struct Buffers {
    descriptors: Vec<Buffer>,
    values: i32,
    table: bool,
}

impl Buffers {
    pub(super) fn as_ptr(&self) -> *const Buffer {
        self.descriptors.as_ptr()
    }

    pub(super) fn count(&self) -> u32 {
        self.descriptors.len() as u32
    }

    pub(super) fn size(&self) -> usize {
        self.descriptors.iter().map(Buffer::size).sum()
    }
}

/// `for_request`: they are written by a request, not at once.
#[inline(never)]
pub(super) fn buffers(s: LuvStack, index: i32, for_request: bool) -> Buffers {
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
            let name = match s.type_at(i) {
                // luv has pushed the request by now and names that.
                -1 if for_request => "userdata",
                kind => super::lua_type_name(kind),
            };
            let expected = b"data must be string or table of strings, got ";
            s.arg_error_bytes(index, &[expected, name.as_bytes()]);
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
    let collected: Result<Vec<Buffer>, std::ffi::CString> = (|| {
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
            descriptors.push(Buffer::new(bytes.as_ptr().cast_mut(), bytes.len()));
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
    pub(super) fn retain(&self, s: LuvStack, data: &req::ReqData) {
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

fn try_write_now(stream: Native<'_, Stream>, bufs: &Buffers) -> i32 {
    // SAFETY: the strings that `bufs` describes are on the stack for this call.
    unsafe { uv::uv_try_write(stream, bufs.as_ptr(), bufs.count()) }
}

/// Whether `stream` is not connected yet, or still has data to write. libuv looks at that before
/// it refuses to write no buffers.
pub(super) fn is_connecting(stream: Native<'_, Stream>) -> bool {
    let nothing = Buffers {
        descriptors: Vec::new(),
        values: 0,
        table: false,
    };
    try_write_now(stream, &nothing) == -libc::EAGAIN
}

fn write_impl(s: LuvStack, transfer: bool, immediate: bool) -> i32 {
    let cb_index = if transfer { 4 } else { 3 };
    let cb_supplied = !immediate && s.type_at(cb_index) > 0;
    let stream = handle::check::<Stream>(s, 1);
    let send = transfer.then(|| handle::check::<Stream>(s, 3));
    if cb_supplied {
        s.check_callable(cb_index);
    }
    let bufs = buffers(s, 2, !immediate);
    let (h, first, count) = (stream.target(), bufs.as_ptr(), bufs.count());
    if immediate {
        let status = match &send {
            None => try_write_now(h, &bufs),
            // SAFETY: the strings that `bufs` describes are on the stack for this call.
            Some(send) => unsafe { uv::uv_try_write2(h, first, count, send.native()) },
        };
        return s.push_result(status);
    }
    let reference = if cb_supplied {
        s.push_value(cb_index);
        s.ref_registry()
    } else {
        NOREF
    };
    let r = req::alloc(s, ReqKind::Write, reference);
    bufs.retain(s, &r);
    let status = match &send {
        // SAFETY: the request roots the strings until `complete`. libuv copies the descriptors.
        None => (r.request).submit(|r| unsafe { uv::uv_write(r, h, first, count, complete) }),
        // SAFETY: as above.
        Some(send) => (r.request)
            .submit(|r| unsafe { uv::uv_write2(r, h, first, count, send.native(), complete) }),
    };
    req::finish_submit(s, &r, status)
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

fn stream_bool_query(s: LuvStack, op: extern "C-unwind" fn(Native<'_, Stream>) -> i32) -> i32 {
    s.push_bool(handle::call(s, op) != 0);
    1
}

fn readable(s: LuvStack) -> i32 {
    stream_bool_query(s, uv::uv_is_readable)
}

fn writable(s: LuvStack) -> i32 {
    stream_bool_query(s, uv::uv_is_writable)
}

fn set_blocking(s: LuvStack) -> i32 {
    let blocking = |s: LuvStack| i32::from(s.check_bool(2));
    handle::run_arg(s, blocking, uv::uv_stream_set_blocking)
}

pub(super) fn queue_size(s: LuvStack) -> i32 {
    handle::queue_length(s, uv::uv_stream_get_write_queue_size)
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
    use super::{EOF, ReadAction, classify_read_result, is_valid_buffer_count};

    #[test]
    fn classify_read_result_maps_zero_eof_error_and_data() {
        assert_eq!(classify_read_result(0), ReadAction::Ignore);
        assert_eq!(classify_read_result(EOF), ReadAction::Eof);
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
