//! MessagePack byte emission and iterative Object traversal own one Rust boundary.
use crate::{
    allocation::{reovim_xmalloc, reovim_xrealloc},
    script::api_object::{
        ApiArray as Array, ApiObject as Object, ApiPair as KeyValuePair, ApiString as String,
    },
};
use core::{ffi::c_void, ptr};

#[repr(C)]
pub struct Buffer {
    pub start: *mut u8,
    pub cursor: *mut u8,
    pub end: *mut u8,
    pub data: *mut c_void,
    pub integer: i64,
    pub flush: unsafe extern "C" fn(*mut Buffer),
}

pub type Host = u8;

/// Encodes a 32-bit unsigned integer into `buf`, returning bytes written (`1..=5`).
#[inline]
pub fn encode_uint(value: u32, buf: &mut [u8; 9]) -> usize {
    if value > 65535 {
        buf[0] = 0xce;
        buf[1..5].copy_from_slice(&value.to_be_bytes());
        5
    } else if value > 255 {
        buf[0] = 0xcd;
        buf[1..3].copy_from_slice(&(value as u16).to_be_bytes());
        3
    } else if value > 127 {
        buf[0] = 0xcc;
        buf[1] = value as u8;
        2
    } else {
        buf[0] = value as u8;
        1
    }
}

/// Encodes a 64-bit unsigned integer into `buf`, returning bytes written (`1..=9`).
#[inline]
pub fn encode_uint64(value: u64, buf: &mut [u8; 9]) -> usize {
    if value > 0x0fff_ffff {
        buf[0] = 0xcf;
        buf[1..9].copy_from_slice(&value.to_be_bytes());
        9
    } else {
        encode_uint(value as u32, buf)
    }
}

/// Encodes a 64-bit signed integer into `buf`, returning bytes written (`1..=9`).
#[inline]
pub fn encode_integer(value: i64, buf: &mut [u8; 9]) -> usize {
    if value >= 0 {
        encode_uint64(value as u64, buf)
    } else if value < i32::MIN as i64 {
        buf[0] = 0xd3;
        buf[1..9].copy_from_slice(&value.to_be_bytes());
        9
    } else if value < i16::MIN as i64 {
        buf[0] = 0xd2;
        buf[1..5].copy_from_slice(&(value as i32).to_be_bytes());
        5
    } else if value < i8::MIN as i64 {
        buf[0] = 0xd1;
        buf[1..3].copy_from_slice(&(value as i16).to_be_bytes());
        3
    } else if value < -32 {
        buf[0] = 0xd0;
        buf[1] = value as u8;
        2
    } else {
        buf[0] = value as u8;
        1
    }
}

/// Encodes an IEEE-754 `f64` into `buf`, returning bytes written (`9`).
#[inline]
pub fn encode_float8(value: f64, buf: &mut [u8; 9]) -> usize {
    buf[0] = 0xcb;
    buf[1..9].copy_from_slice(&value.to_bits().to_be_bytes());
    9
}

/// Encodes a MessagePack string header for `len` bytes into `buf`, returning bytes written (`1..=5`).
#[inline]
pub fn encode_string_header(len: usize, buf: &mut [u8; 5]) -> usize {
    if len < 32 {
        buf[0] = 0xa0 | len as u8;
        1
    } else if len < 255 {
        buf[0] = 0xd9;
        buf[1] = len as u8;
        2
    } else if len < 65535 {
        buf[0] = 0xda;
        buf[1..3].copy_from_slice(&(len as u16).to_be_bytes());
        3
    } else if len < 0xffff_ffff {
        buf[0] = 0xdb;
        buf[1..5].copy_from_slice(&(len as u32).to_be_bytes());
        5
    } else {
        std::process::abort();
    }
}

/// Encodes a MessagePack binary header for `len` bytes into `buf`, returning bytes written (`2..=5`).
#[inline]
pub fn encode_binary_header(len: usize, buf: &mut [u8; 5]) -> usize {
    if len < 255 {
        buf[0] = 0xc4;
        buf[1] = len as u8;
        2
    } else if len < 65535 {
        buf[0] = 0xc5;
        buf[1..3].copy_from_slice(&(len as u16).to_be_bytes());
        3
    } else if len < 0xffff_ffff {
        buf[0] = 0xc6;
        buf[1..5].copy_from_slice(&(len as u32).to_be_bytes());
        5
    } else {
        std::process::abort();
    }
}

/// Encodes a MessagePack extension header (`len` bytes, type `kind`) into `buf`, returning bytes written (`2..=6`).
#[inline]
pub fn encode_ext_header(len: usize, kind: i8, buf: &mut [u8; 6]) -> usize {
    let prefix = if len == 1 {
        buf[0] = 0xd4;
        1
    } else if len == 2 {
        buf[0] = 0xd5;
        1
    } else if len <= 255 {
        buf[0] = 0xc7;
        buf[1] = len as u8;
        2
    } else if len < 65535 {
        buf[0] = 0xc8;
        buf[1..3].copy_from_slice(&(len as u16).to_be_bytes());
        3
    } else if len < 0xffff_ffff {
        buf[0] = 0xc9;
        buf[1..5].copy_from_slice(&(len as u32).to_be_bytes());
        5
    } else {
        std::process::abort();
    };
    buf[prefix] = kind as u8;
    prefix + 1
}

/// Encodes a Neovim RPC handle extension (`kind`, `value`) into `buf`, returning bytes written (`3..=8`).
#[inline]
pub fn encode_handle(kind: i32, value: i32, buf: &mut [u8; 12]) -> usize {
    let ext = (kind - super::packer_retired::EXT_OBJECT_TYPE_SHIFT) as u8;
    if (-31..=127).contains(&value) {
        buf[0] = 0xd4;
        buf[1] = ext;
        buf[2] = value as u8;
        3
    } else {
        assert!(value >= 0);
        let mut scratch = [0u8; 9];
        let len = encode_uint(value as u32, &mut scratch);
        buf[0] = 0xc7;
        buf[1] = len as u8;
        buf[2] = ext;
        buf[3..3 + len].copy_from_slice(&scratch[..len]);
        3 + len
    }
}

/// Encodes a MessagePack array or map header for `len` elements into `buf`, returning bytes written (`1..=5`).
#[inline]
pub fn encode_container_header(len: u32, map: bool, buf: &mut [u8; 5]) -> usize {
    if len < 16 {
        buf[0] = (if map { 0x80 } else { 0x90 }) | len as u8;
        1
    } else if len < 65536 {
        buf[0] = if map { 0xde } else { 0xdc };
        buf[1..3].copy_from_slice(&(len as u16).to_be_bytes());
        3
    } else {
        buf[0] = if map { 0xdf } else { 0xdd };
        buf[1..5].copy_from_slice(&len.to_be_bytes());
        5
    }
}

/// Computes the next doubled capacity that is at least `required`.
#[inline]
fn next_doubled_capacity(mut current: usize, required: usize) -> usize {
    while current < required {
        current *= 2;
    }
    current
}

#[inline]
unsafe fn bytes(out: *mut *mut u8, value: &[u8]) {
    // SAFETY: Caller guarantees `*out` points to at least `value.len()` writable bytes non-overlapping with `value`.
    unsafe {
        ptr::copy_nonoverlapping(value.as_ptr(), *out, value.len());
        *out = (*out).add(value.len());
    }
}

/// Safe Rust writer facade over a C-ABI `Buffer` (`start <= cursor <= end`, `flush` callback).
pub(crate) struct PackWriter<'a> {
    buf: &'a mut Buffer,
}

impl<'a> PackWriter<'a> {
    /// Wraps a live `Buffer` reference.
    ///
    /// # Safety
    /// `buf` must maintain `start <= cursor <= end` and a valid `flush` callback for `'a`.
    #[inline]
    pub(crate) unsafe fn new(buf: &'a mut Buffer) -> Self {
        Self { buf }
    }

    #[inline]
    fn room(&self) -> usize {
        // SAFETY: `PackWriter` invariant guarantees `cursor <= end` within the same allocation.
        unsafe { self.buf.end.offset_from(self.buf.cursor) as usize }
    }

    #[inline]
    fn flush(&mut self) {
        // SAFETY: `PackWriter` invariant guarantees `self.buf.flush` is valid for `self.buf`.
        unsafe { (self.buf.flush)(self.buf) };
    }

    #[inline]
    pub(crate) fn ensure_room(&mut self) {
        if self.room() < 18 {
            self.flush();
        }
    }

    #[inline]
    fn write_byte(&mut self, value: u8) {
        debug_assert!(self.room() >= 1);
        // SAFETY: Caller ensured at least 1 byte of room in `self.buf`.
        unsafe {
            *self.buf.cursor = value;
            self.buf.cursor = self.buf.cursor.add(1);
        }
    }

    #[inline]
    fn write_slice(&mut self, value: &[u8]) {
        if value.is_empty() {
            return;
        }
        debug_assert!(self.room() >= value.len());
        // SAFETY: Caller ensured at least `value.len()` bytes of room non-overlapping with `value`.
        unsafe {
            ptr::copy_nonoverlapping(value.as_ptr(), self.buf.cursor, value.len());
            self.buf.cursor = self.buf.cursor.add(value.len());
        }
    }

    #[inline]
    pub(crate) fn write_raw(&mut self, data: &[u8]) {
        let mut pos = 0;
        while pos < data.len() {
            let remaining = self.room();
            let count = (data.len() - pos).min(remaining);
            self.write_slice(&data[pos..pos + count]);
            pos += count;
            if pos < data.len() {
                self.flush();
            }
        }
        self.ensure_room();
    }

    #[inline]
    fn write_integer(&mut self, value: i64) {
        let mut scratch = [0u8; 9];
        let n = encode_integer(value, &mut scratch);
        self.write_slice(&scratch[..n]);
    }

    #[inline]
    fn write_float8(&mut self, value: f64) {
        let mut scratch = [0u8; 9];
        let n = encode_float8(value, &mut scratch);
        self.write_slice(&scratch[..n]);
    }

    #[inline]
    fn write_string_header(&mut self, len: usize) {
        let mut scratch = [0u8; 5];
        let n = encode_string_header(len, &mut scratch);
        self.write_slice(&scratch[..n]);
    }

    #[inline]
    pub(crate) fn write_str(&mut self, data: &[u8]) {
        self.write_string_header(data.len());
        self.write_raw(data);
    }

    // Caller proves header + payload + trailing 18 room, so raw/check cannot flush.
    #[inline]
    fn write_str_ready(&mut self, data: &[u8]) {
        self.write_string_header(data.len());
        self.write_slice(data);
    }

    #[inline]
    pub(crate) fn write_bin(&mut self, data: &[u8]) {
        let mut scratch = [0u8; 5];
        let n = encode_binary_header(data.len(), &mut scratch);
        self.write_slice(&scratch[..n]);
        self.write_raw(data);
    }

    #[inline]
    pub(crate) fn write_handle(&mut self, kind: i32, value: i32) {
        let mut scratch = [0u8; 12];
        let n = encode_handle(kind, value, &mut scratch);
        self.write_slice(&scratch[..n]);
    }

    #[inline]
    fn write_container_header(&mut self, len: u32, map: bool) {
        let mut scratch = [0u8; 5];
        let n = encode_container_header(len, map, &mut scratch);
        self.write_slice(&scratch[..n]);
    }
}

#[inline]
fn api_string_bytes<'a>(value: String) -> &'a [u8] {
    if value.size == 0 {
        &[]
    } else {
        // SAFETY: Valid `ApiString` carries a readable `data[..size]` slice for `'a`.
        unsafe { core::slice::from_raw_parts(value.data, value.size) }
    }
}

enum ObjectView<'a> {
    Nil,
    Boolean(bool),
    Integer(i64),
    Float(f64),
    String(&'a [u8]),
    Array(&'a [Object]),
    Dict(&'a [KeyValuePair]),
    Handle { kind: i32, value: i32 },
    Other,
}

enum ObjectViewMut<'a> {
    Nil,
    Boolean(bool),
    Integer(i64),
    Float(f64),
    String(&'a [u8]),
    Array(&'a mut [Object]),
    Dict(&'a mut [KeyValuePair]),
    Handle { kind: i32, value: i32 },
    LuaRef(&'a mut Object),
    ScriptRef(&'a mut Object),
    Other,
}

#[inline]
fn view_object(value: &Object) -> ObjectView<'_> {
    // SAFETY: `value.kind` identifies the active union arm of `value.data`.
    unsafe {
        match value.kind {
            0 => ObjectView::Nil,
            1 => ObjectView::Boolean(value.data.boolean),
            2 => ObjectView::Integer(value.data.integer),
            3 => ObjectView::Float(value.data.floating),
            4 => ObjectView::String(api_string_bytes(value.data.string)),
            5 => {
                let array = value.data.array;
                let items = if array.size == 0 {
                    &[]
                } else {
                    core::slice::from_raw_parts(array.items, array.size)
                };
                ObjectView::Array(items)
            }
            6 => {
                let dict = value.data.dict;
                let pairs = if dict.size == 0 {
                    &[]
                } else {
                    core::slice::from_raw_parts(dict.items, dict.size)
                };
                ObjectView::Dict(pairs)
            }
            8..=10 => ObjectView::Handle {
                kind: value.kind,
                value: value.data.integer as i32,
            },
            _ => ObjectView::Other,
        }
    }
}

#[inline]
fn view_object_mut(value: &mut Object) -> ObjectViewMut<'_> {
    // SAFETY: `value.kind` identifies the active union arm of `value.data`.
    unsafe {
        match value.kind {
            0 => ObjectViewMut::Nil,
            1 => ObjectViewMut::Boolean(value.data.boolean),
            2 => ObjectViewMut::Integer(value.data.integer),
            3 => ObjectViewMut::Float(value.data.floating),
            4 => ObjectViewMut::String(api_string_bytes(value.data.string)),
            5 => {
                let array = value.data.array;
                let items = if array.size == 0 {
                    &mut []
                } else {
                    core::slice::from_raw_parts_mut(array.items, array.size)
                };
                ObjectViewMut::Array(items)
            }
            6 => {
                let dict = value.data.dict;
                let pairs = if dict.size == 0 {
                    &mut []
                } else {
                    core::slice::from_raw_parts_mut(dict.items, dict.size)
                };
                ObjectViewMut::Dict(pairs)
            }
            7 => ObjectViewMut::LuaRef(value),
            8..=10 => ObjectViewMut::Handle {
                kind: value.kind,
                value: value.data.integer as i32,
            },
            crate::script::api_object::SCRIPT_REF => ObjectViewMut::ScriptRef(value),
            _ => ObjectViewMut::Other,
        }
    }
}

#[inline]
fn consume_lua_ref(value: &mut Object) {
    // SAFETY: Caller matched `ObjectViewMut::LuaRef` (`kind == 7`), so `lua_ref` is active.
    unsafe {
        super::packer_retired::api_free_luaref(value.data.lua_ref);
        value.data.lua_ref = super::packer_retired::LUA_NOREF;
    }
}

#[inline]
fn consume_script_ref(value: &mut Object) {
    if let Some((engine, id)) = crate::script::api_object::script_ref_parts(value) {
        crate::script::free_ref(engine, id);
    }
    value.kind = 0;
}

/// # Safety
/// `*out` has room for at least 5 bytes.
#[inline]
pub unsafe fn uint(out: *mut *mut u8, value: u32) {
    let mut buf = [0u8; 9];
    let n = encode_uint(value, &mut buf);
    // SAFETY: Caller guarantees `*out` has room for the encoded uint (`<= 5` bytes).
    unsafe { bytes(out, &buf[..n]) };
}

/// # Safety
/// `*out` has room for at least 9 bytes.
pub unsafe extern "C" fn reovim_rpc_mpack_uint64(out: *mut *mut u8, value: u64) {
    let mut buf = [0u8; 9];
    let n = encode_uint64(value, &mut buf);
    // SAFETY: Caller guarantees `*out` has room for at least 9 bytes.
    unsafe { bytes(out, &buf[..n]) };
}

/// # Safety
/// `*out` has room for at least 9 bytes.
pub unsafe extern "C" fn reovim_rpc_mpack_integer(out: *mut *mut u8, value: i64) {
    let mut buf = [0u8; 9];
    let n = encode_integer(value, &mut buf);
    // SAFETY: Caller guarantees `*out` has room for at least 9 bytes.
    unsafe { bytes(out, &buf[..n]) };
}

/// # Safety
/// `*out` has room for at least 9 bytes.
pub unsafe extern "C" fn reovim_rpc_mpack_float8(out: *mut *mut u8, value: f64) {
    let mut buf = [0u8; 9];
    let n = encode_float8(value, &mut buf);
    // SAFETY: Caller guarantees `*out` has room for at least 9 bytes.
    unsafe { bytes(out, &buf[..n]) };
}

/// # Safety
/// `buffer` is a live `Buffer` with valid `cursor`, `end`, and `flush` callback.
pub unsafe extern "C" fn reovim_rpc_mpack_check_buffer(buffer: *mut Buffer) {
    // SAFETY: Caller guarantees `buffer` is a valid `Buffer` with `cursor <= end`.
    let mut writer = unsafe { PackWriter::new(&mut *buffer) };
    writer.ensure_room();
}

/// # Safety
/// `data[..len]` is readable and `buffer` is a live `Buffer`.
pub unsafe extern "C" fn reovim_rpc_mpack_raw(data: *const u8, len: usize, buffer: *mut Buffer) {
    // SAFETY: Caller guarantees `data[..len]` is readable and `buffer` is valid with `cursor <= end`.
    let slice = if len == 0 {
        &[]
    } else {
        // SAFETY: Caller guarantees `data` is valid for `len` bytes for this FFI call.
        unsafe { core::slice::from_raw_parts(data, len) }
    };
    // SAFETY: Caller guarantees `buffer` points to a valid mutable `PackerBuffer`.
    let mut writer = unsafe { PackWriter::new(&mut *buffer) };
    writer.write_raw(slice);
}

/// # Safety
/// `value` is readable and `buffer` is a live `Buffer` with at least 5 bytes of header room.
pub unsafe extern "C" fn reovim_rpc_mpack_str(value: String, buffer: *mut Buffer) {
    // SAFETY: Caller guarantees `buffer` is live with header room and `value.data[..value.size]` is readable.
    let mut writer = unsafe { PackWriter::new(&mut *buffer) };
    writer.write_str(api_string_bytes(value));
}

/// # Safety
/// `value` is readable and `buffer` is a live `Buffer` with at least 5 bytes of header room.
pub unsafe extern "C" fn reovim_rpc_mpack_bin(value: String, buffer: *mut Buffer) {
    // SAFETY: Caller guarantees `buffer` is live with header room and `value.data[..value.size]` is readable.
    let mut writer = unsafe { PackWriter::new(&mut *buffer) };
    writer.write_bin(api_string_bytes(value));
}

/// # Safety
/// `buffer` is a live `Buffer` with at least 12 bytes of room.
pub unsafe extern "C" fn reovim_rpc_mpack_handle(kind: i32, value: i32, buffer: *mut Buffer) {
    // SAFETY: Caller guarantees `buffer` is live with room for the encoded handle (`<= 8` bytes).
    let mut writer = unsafe { PackWriter::new(&mut *buffer) };
    writer.write_handle(kind, value);
}

/// # Safety
/// `*out` has room for at least 5 bytes.
#[inline]
pub unsafe fn container_header(out: *mut *mut u8, len: u32, map: bool) {
    let mut buf = [0u8; 5];
    let n = encode_container_header(len, map, &mut buf);
    // SAFETY: Caller guarantees `*out` has room for the container header (`<= 5` bytes).
    unsafe { bytes(out, &buf[..n]) };
}

enum Frame<'a> {
    Array(&'a mut [Object]),
    Dict(&'a mut [KeyValuePair]),
}

/// Safe small-vector stack avoiding heap allocation for typical nesting depths (<= 16).
struct SmallFrameStack<'a> {
    inline: [Option<Frame<'a>>; 16],
    inline_len: usize,
    overflow: Vec<Frame<'a>>,
}

impl<'a> SmallFrameStack<'a> {
    #[inline]
    fn new() -> Self {
        Self {
            inline: [const { None }; 16],
            inline_len: 0,
            overflow: Vec::new(),
        }
    }

    #[inline]
    fn is_empty(&self) -> bool {
        self.inline_len == 0 && self.overflow.is_empty()
    }

    #[inline]
    fn push(&mut self, frame: Frame<'a>) {
        if self.inline_len < self.inline.len() && self.overflow.is_empty() {
            self.inline[self.inline_len] = Some(frame);
            self.inline_len += 1;
        } else {
            self.overflow.push(frame);
        }
    }

    #[inline]
    fn pop(&mut self) -> Option<Frame<'a>> {
        if let Some(frame) = self.overflow.pop() {
            return Some(frame);
        }
        if self.inline_len > 0 {
            self.inline_len -= 1;
            self.inline[self.inline_len].take()
        } else {
            None
        }
    }
}

#[inline(never)]
fn pack_object_inner<'a>(
    current: &'a mut Object,
    mut active: Option<Frame<'a>>,
    writer: &mut PackWriter<'_>,
) {
    let mut stack = SmallFrameStack::new();
    let mut next = Some(current);
    while let Some(obj) = next.take() {
        writer.ensure_room();
        match view_object_mut(obj) {
            ObjectViewMut::LuaRef(obj) => {
                consume_lua_ref(obj);
                writer.write_byte(0xc0);
            }
            // Native callables serialize as nil, like Lua refs.
            ObjectViewMut::ScriptRef(obj) => {
                consume_script_ref(obj);
                writer.write_byte(0xc0);
            }
            ObjectViewMut::Nil => writer.write_byte(0xc0),
            ObjectViewMut::Boolean(b) => writer.write_byte(0xc2 | u8::from(b)),
            ObjectViewMut::Integer(i) => writer.write_integer(i),
            ObjectViewMut::Float(f) => writer.write_float8(f),
            ObjectViewMut::String(s) => writer.write_str(s),
            ObjectViewMut::Handle { kind, value } => writer.write_handle(kind, value),
            ObjectViewMut::Array(items) => {
                writer.write_container_header(items.len() as u32, false);
                if let Some((first, rest)) = items.split_first_mut() {
                    if !rest.is_empty() {
                        if let Some(prev) = active.take() {
                            stack.push(prev);
                        }
                        active = Some(Frame::Array(rest));
                    }
                    next = Some(first);
                    continue;
                }
            }
            ObjectViewMut::Dict(pairs) => {
                writer.write_container_header(pairs.len() as u32, true);
                if !pairs.is_empty() {
                    if let Some(prev) = active.take() {
                        stack.push(prev);
                    }
                    active = Some(Frame::Dict(pairs));
                }
            }
            ObjectViewMut::Other => {}
        }
        let Some(frame) = active.take().or_else(|| stack.pop()) else {
            break;
        };
        match frame {
            Frame::Array(items) => {
                if let Some((first, rest)) = items.split_first_mut() {
                    if !rest.is_empty() {
                        active = Some(Frame::Array(rest));
                    }
                    next = Some(first);
                }
            }
            Frame::Dict(pairs) => {
                if let Some((first, rest)) = pairs.split_first_mut() {
                    if !rest.is_empty() {
                        active = Some(Frame::Dict(rest));
                    }
                    writer.ensure_room();
                    writer.write_str(api_string_bytes(first.key));
                    next = Some(&mut first.value);
                }
            }
        }
    }
    debug_assert!(stack.is_empty());
}

/// # Safety
/// Native buffer/object layout, header room, flush callback and object ownership remain valid.
#[inline(never)]
pub unsafe extern "C" fn reovim_rpc_mpack_object_inner(
    current: *mut Object,
    container: *mut Object,
    index: usize,
    buffer: *mut Buffer,
) {
    // SAFETY: Caller guarantees `current`, `container` (when non-null), and `buffer` obey Neovim `mpack_object_inner` C ABI.
    let mut writer = unsafe { PackWriter::new(&mut *buffer) };
    let active = if container.is_null() {
        None
    } else {
        // SAFETY: Non-null `container` points to a valid mutable `Object` owned by the caller.
        match view_object_mut(unsafe { &mut *container }) {
            ObjectViewMut::Array(items) if index < items.len() => {
                Some(Frame::Array(&mut items[index..]))
            }
            ObjectViewMut::Dict(pairs) if index < pairs.len() => {
                Some(Frame::Dict(&mut pairs[index..]))
            }
            _ => None,
        }
    };
    // SAFETY: Caller guarantees `current` points to a valid mutable `Object`.
    pack_object_inner(unsafe { &mut *current }, active, &mut writer);
}

#[inline]
fn emit_primitive(value: &Object, writer: &mut PackWriter<'_>) -> bool {
    match view_object(value) {
        ObjectView::Nil => writer.write_byte(0xc0),
        ObjectView::Boolean(b) => writer.write_byte(0xc2 | u8::from(b)),
        ObjectView::Integer(i) => writer.write_integer(i),
        ObjectView::Float(f) => writer.write_float8(f),
        _ => return false,
    }
    true
}

#[inline]
fn pack_array_prefix(items: &[Object], writer: &mut PackWriter<'_>) -> usize {
    let mut index = 0;
    while index < items.len() && writer.room() >= 18 {
        if !emit_primitive(&items[index], writer) {
            break;
        }
        index += 1;
    }
    index
}

// These leaves never call flush at the stated capacity. LuaRef and nonprimitive
// child containers remain in the reentrant general traversal.
#[inline]
fn leaf_fits(value: &Object, room: usize) -> bool {
    if room < 18 {
        return false;
    }
    match view_object(value) {
        ObjectView::Nil
        | ObjectView::Boolean(_)
        | ObjectView::Integer(_)
        | ObjectView::Float(_) => true,
        ObjectView::String(s) => room >= 23 && s.len() <= room - 23,
        ObjectView::Array(items) => {
            if items.is_empty() {
                return true;
            }
            if room < 23 || items.len() > (room - 23) / 9 {
                return false;
            }
            items.iter().all(|item| matches!(item.kind, 0..=3))
        }
        ObjectView::Dict(pairs) => pairs.is_empty(),
        ObjectView::Handle { .. } => room >= 36,
        ObjectView::Other => false,
    }
}

#[inline]
fn emit_leaf(value: &Object, writer: &mut PackWriter<'_>) {
    match view_object(value) {
        ObjectView::String(s) => writer.write_str_ready(s),
        ObjectView::Array(items) => {
            if items.is_empty() {
                writer.write_byte(0x90);
            } else {
                writer.write_container_header(items.len() as u32, false);
                for item in items {
                    emit_primitive(item, writer);
                }
            }
        }
        ObjectView::Dict(_) => writer.write_byte(0x80),
        ObjectView::Handle { kind, value } => writer.write_handle(kind, value),
        _ => {
            emit_primitive(value, writer);
        }
    }
}

// A string run uses one type/capacity classification per element. Keep this
// dispatcher out of the existing empty/handle/general leaf loop.
#[inline(never)]
fn pack_array_strings(mut items: &mut [Object], writer: &mut PackWriter<'_>) {
    while !items.is_empty() {
        let room = writer.room();
        if room >= 23
            && let ObjectView::String(s) = view_object(&items[0])
            && s.len() <= room - 23
        {
            writer.write_str_ready(s);
            items = &mut items[1..];
        } else if room >= 18 && matches!(items[0].kind, 0..=3) {
            let consumed = pack_array_prefix(items, writer);
            items = &mut items[consumed..];
        } else {
            pack_array_remainder(items, writer);
            return;
        }
    }
}

#[inline(never)]
fn pack_array_remainder(mut items: &mut [Object], writer: &mut PackWriter<'_>) {
    let room = writer.room();
    if let Some(first) = items.first()
        && room >= 23
        && let ObjectView::String(s) = view_object(first)
        && s.len() <= room - 23
    {
        pack_array_strings(items, writer);
        return;
    }
    while let Some((current, rest)) = items.split_first_mut() {
        let room = writer.room();
        if room >= 18 {
            let empty = match view_object(current) {
                ObjectView::Array([]) => Some(0x90),
                ObjectView::Dict([]) => Some(0x80),
                _ => None,
            };
            if let Some(tag) = empty {
                writer.write_byte(tag);
                items = rest;
                continue;
            }
        }
        if !leaf_fits(current, room) {
            let next_frame = (!rest.is_empty()).then_some(Frame::Array(rest));
            pack_object_inner(current, next_frame, writer);
            return;
        }
        emit_leaf(current, writer);
        items = rest;
        if let Some(next) = items.first()
            && writer.room() >= 18
            && matches!(next.kind, 0..=3)
        {
            let consumed = pack_array_prefix(items, writer);
            items = &mut items[consumed..];
        }
    }
}

#[inline]
fn pack_dict_prefix(pairs: &[KeyValuePair], writer: &mut PackWriter<'_>) -> usize {
    let mut index = 0;
    while index < pairs.len() {
        let pair = &pairs[index];
        let room = writer.room();
        let key = api_string_bytes(pair.key);
        // Header <= 5 bytes, primitive <= 9; both key/value checks stay ready.
        if room < 23 || key.len() > room - 23 || !matches!(pair.value.kind, 0..=3) {
            break;
        }
        writer.write_str_ready(key);
        emit_primitive(&pair.value, writer);
        index += 1;
    }
    index
}

#[inline(never)]
fn pack_dict_remainder(mut pairs: &mut [KeyValuePair], writer: &mut PackWriter<'_>) {
    while let Some((pair, rest)) = pairs.split_first_mut() {
        let room = writer.room();
        let key = api_string_bytes(pair.key);
        if room < 23 || key.len() > room - 23 || !leaf_fits(&pair.value, room - 5 - key.len()) {
            writer.ensure_room();
            writer.write_str(key);
            let next_frame = (!rest.is_empty()).then_some(Frame::Dict(rest));
            pack_object_inner(&mut pair.value, next_frame, writer);
            return;
        }
        writer.write_str_ready(key);
        emit_leaf(&pair.value, writer);
        let consumed = pack_dict_prefix(rest, writer);
        pairs = &mut rest[consumed..];
    }
}

#[inline(never)]
fn pack_dictionary_ready(pairs: &mut [KeyValuePair], writer: &mut PackWriter<'_>) {
    writer.write_container_header(pairs.len() as u32, true);
    let consumed = pack_dict_prefix(pairs, writer);
    if consumed < pairs.len() {
        pack_dict_remainder(&mut pairs[consumed..], writer);
    }
}

// Keep nil's established entry free of the traversal/scalar dispatch frame.
#[inline(never)]
fn pack_object_ready(value: &mut Object, writer: &mut PackWriter<'_>) {
    match view_object_mut(value) {
        ObjectViewMut::Boolean(b) => writer.write_byte(0xc2 | u8::from(b)),
        ObjectViewMut::Integer(i) => writer.write_integer(i),
        ObjectViewMut::Float(f) => writer.write_float8(f),
        ObjectViewMut::String(s) => writer.write_str(s),
        ObjectViewMut::Handle { kind, value } => writer.write_handle(kind, value),
        ObjectViewMut::Array(items) => {
            writer.write_container_header(items.len() as u32, false);
            let consumed = pack_array_prefix(items, writer);
            if consumed < items.len() {
                pack_array_remainder(&mut items[consumed..], writer);
            }
        }
        ObjectViewMut::Dict([]) => writer.write_byte(0x80),
        _ => pack_object_inner(value, None, writer),
    }
}

pub(crate) fn pack_object(value: &mut Object, writer: &mut PackWriter<'_>) {
    // Nil bypasses even the call frame and host-dependent scalar dispatch.
    if value.kind == 0 && writer.room() >= 18 {
        writer.write_byte(0xc0);
        return;
    }
    if writer.room() < 18 {
        pack_object_inner(value, None, writer);
        return;
    }
    // Nested arrays keep the direct general entry. Dictionaries use a separate
    // frame so their batching does not enlarge the scalar-array dispatcher.
    match view_object_mut(value) {
        ObjectViewMut::Dict(pairs) => {
            if pairs.is_empty() {
                writer.write_byte(0x80);
            } else {
                pack_dictionary_ready(pairs, writer);
            }
            return;
        }
        ObjectViewMut::Array(items) => {
            if items.is_empty() {
                writer.write_byte(0x90);
                return;
            }
            if items.len() == 1 && writer.room() >= 19 {
                match view_object(&items[0]) {
                    ObjectView::Nil
                    | ObjectView::Boolean(_)
                    | ObjectView::Integer(_)
                    | ObjectView::Float(_) => {
                        writer.write_byte(0x91);
                        emit_primitive(&items[0], writer);
                        return;
                    }
                    ObjectView::String(s) if leaf_fits(&items[0], writer.room() - 1) => {
                        writer.write_byte(0x91);
                        writer.write_str_ready(s);
                        return;
                    }
                    ObjectView::Array([]) => {
                        writer.write_slice(&[0x91, 0x90]);
                        return;
                    }
                    ObjectView::Dict([]) => {
                        writer.write_slice(&[0x91, 0x80]);
                        return;
                    }
                    _ => {}
                }
            }
            if !items.is_empty() && writer.room() >= 23 && matches!(items[0].kind, 8..=10) {
                pack_object_inner(value, None, writer);
                return;
            }
        }
        _ => {}
    }
    pack_object_ready(value, writer);
}

fn pack_object_array(items: &mut [Object], writer: &mut PackWriter<'_>) {
    writer.write_container_header(items.len() as u32, false);
    let consumed = pack_array_prefix(items, writer);
    if consumed < items.len() {
        pack_array_remainder(&mut items[consumed..], writer);
    }
}

/// # Safety
/// `value` holds valid `Object`s and `buffer` is a live `Buffer` with header room.
pub unsafe extern "C" fn reovim_rpc_mpack_object_array(value: Array, buffer: *mut Buffer) {
    // SAFETY: Caller guarantees `value.items[..value.size]` and `buffer` are valid.
    let items = if value.size == 0 {
        &mut []
    } else {
        // SAFETY: Caller guarantees `value.items` is valid for `value.size` mutable `Object`s.
        unsafe { core::slice::from_raw_parts_mut(value.items, value.size) }
    };
    // SAFETY: Caller guarantees `buffer` points to a valid mutable `PackerBuffer`.
    let mut writer = unsafe { PackWriter::new(&mut *buffer) };
    pack_object_array(items, &mut writer);
}

/// # Safety
/// Returned `Buffer` owns an `xmalloc`'d backing allocation released via `reovim_rpc_packer_take_string`.
pub unsafe extern "C" fn reovim_rpc_packer_string_buffer() -> Buffer {
    // SAFETY: `reovim_xmalloc(64)` returns a 64-byte allocation owned by the returned `Buffer`.
    unsafe {
        let start = reovim_xmalloc(64).cast::<u8>();
        Buffer {
            start,
            cursor: start,
            end: start.add(64),
            data: ptr::null_mut(),
            integer: 0,
            flush,
        }
    }
}

unsafe extern "C" fn flush(buffer: *mut Buffer) {
    // SAFETY: Installed only by `reovim_rpc_packer_string_buffer` on an `xmalloc`-owned `Buffer`.
    unsafe {
        let capacity = (*buffer).end.offset_from((*buffer).start) as usize;
        let len = (*buffer).cursor.offset_from((*buffer).start) as usize;
        let start = reovim_xrealloc((*buffer).start.cast(), capacity * 2).cast::<u8>();
        (*buffer).start = start;
        (*buffer).cursor = start.add(len);
        (*buffer).end = start.add(capacity * 2);
    }
}

// Only the Rust string-buffer factory installs this flush callback. Streaming
// buffers keep their refill ordering and are never resized by this helper.
/// # Safety
/// `buffer` is a live `Buffer`.
pub unsafe fn reserve_owned_raw(buffer: *mut Buffer, length: usize) -> bool {
    // SAFETY: Caller guarantees `buffer` is valid with `start <= cursor <= end`.
    unsafe {
        if !ptr::fn_addr_eq((*buffer).flush, flush as unsafe extern "C" fn(*mut Buffer)) {
            return false;
        }
        let len = (*buffer).cursor.offset_from((*buffer).start) as usize;
        let capacity = (*buffer).end.offset_from((*buffer).start) as usize;
        let new_capacity = next_doubled_capacity(capacity, len + length + 18);
        let start = reovim_xrealloc((*buffer).start.cast(), new_capacity).cast::<u8>();
        (*buffer).start = start;
        (*buffer).cursor = start.add(len);
        (*buffer).end = start.add(new_capacity);
        true
    }
}

/// # Safety
/// `buffer` was created by `reovim_rpc_packer_string_buffer`.
pub unsafe extern "C" fn reovim_rpc_packer_take_string(buffer: *mut Buffer) -> String {
    // SAFETY: Caller guarantees `buffer` is valid with `start <= cursor`.
    unsafe {
        String {
            data: (*buffer).start,
            size: (*buffer).cursor.offset_from((*buffer).start) as usize,
        }
    }
}

/// # Safety
/// Native object/buffer/host layouts and flush callback lifetime remain valid.
pub unsafe extern "C" fn reovim_rpc_mpack_object(value: *mut Object, buffer: *mut Buffer) {
    // SAFETY: Caller guarantees `buffer` obeys Neovim `mpack_object` C ABI.
    let mut writer = unsafe { PackWriter::new(&mut *buffer) };
    // SAFETY: Caller guarantees `value` points to a valid mutable `Object`.
    pack_object(unsafe { &mut *value }, &mut writer);
}

crate::foundations::layout!(
    reovim_rpc_packer_layout,
    Buffer {
        start,
        cursor,
        end,
        data,
        integer,
        flush
    }
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_uint_and_uint64_boundaries() {
        let mut buf = [0u8; 9];
        let n = encode_uint(0, &mut buf);
        assert_eq!(&buf[..n], &[0x00]);
        let n = encode_uint(127, &mut buf);
        assert_eq!(&buf[..n], &[0x7f]);
        let n = encode_uint(128, &mut buf);
        assert_eq!(&buf[..n], &[0xcc, 0x80]);
        let n = encode_uint(255, &mut buf);
        assert_eq!(&buf[..n], &[0xcc, 0xff]);
        let n = encode_uint(256, &mut buf);
        assert_eq!(&buf[..n], &[0xcd, 0x01, 0x00]);
        let n = encode_uint(65536, &mut buf);
        assert_eq!(&buf[..n], &[0xce, 0x00, 0x01, 0x00, 0x00]);
        let n = encode_uint64(0x1000_0000, &mut buf);
        assert_eq!(&buf[..n], &[0xcf, 0, 0, 0, 0, 0x10, 0, 0, 0]);
    }

    #[test]
    fn encode_integer_signed_boundaries() {
        let mut buf = [0u8; 9];
        let n = encode_integer(-1, &mut buf);
        assert_eq!(&buf[..n], &[0xff]);
        let n = encode_integer(-32, &mut buf);
        assert_eq!(&buf[..n], &[0xe0]);
        let n = encode_integer(-33, &mut buf);
        assert_eq!(&buf[..n], &[0xd0, 0xdf]);
        let n = encode_integer(-128, &mut buf);
        assert_eq!(&buf[..n], &[0xd0, 0x80]);
        let n = encode_integer(-129, &mut buf);
        assert_eq!(&buf[..n], &[0xd1, 0xff, 0x7f]);
        let n = encode_integer(-32769, &mut buf);
        assert_eq!(&buf[..n], &[0xd2, 0xff, 0xff, 0x7f, 0xff]);
        let n = encode_integer(i32::MIN as i64 - 1, &mut buf);
        assert_eq!(
            &buf[..n],
            &[0xd3, 0xff, 0xff, 0xff, 0xff, 0x7f, 0xff, 0xff, 0xff]
        );
    }

    #[test]
    fn encode_headers_and_handles() {
        let mut sbuf = [0u8; 5];
        let n = encode_string_header(5, &mut sbuf);
        assert_eq!(&sbuf[..n], &[0xa5]);
        let n = encode_string_header(32, &mut sbuf);
        assert_eq!(&sbuf[..n], &[0xd9, 32]);
        let n = encode_binary_header(10, &mut sbuf);
        assert_eq!(&sbuf[..n], &[0xc4, 10]);
        let n = encode_container_header(3, false, &mut sbuf);
        assert_eq!(&sbuf[..n], &[0x93]);
        let n = encode_container_header(3, true, &mut sbuf);
        assert_eq!(&sbuf[..n], &[0x83]);

        let mut ebuf = [0u8; 6];
        let n = encode_ext_header(1, 2, &mut ebuf);
        assert_eq!(&ebuf[..n], &[0xd4, 2]);
        let n = encode_ext_header(2, 2, &mut ebuf);
        assert_eq!(&ebuf[..n], &[0xd5, 2]);
        let n = encode_ext_header(3, 2, &mut ebuf);
        assert_eq!(&ebuf[..n], &[0xc7, 3, 2]);

        let mut hbuf = [0u8; 12];
        let n = encode_handle(8, 5, &mut hbuf);
        assert_eq!(&hbuf[..n], &[0xd4, 0, 5]);
        let n = encode_handle(9, 200, &mut hbuf);
        assert_eq!(&hbuf[..n], &[0xc7, 2, 1, 0xcc, 200]);
    }

    #[test]
    fn small_frame_stack_inline_and_overflow_lifo() {
        let mut backing = vec![
            Object {
                kind: 0,
                data: crate::script::api_object::ApiData { integer: 0 },
            };
            24
        ];
        let mut stack = SmallFrameStack::new();
        assert!(stack.is_empty());
        let mut rem: &mut [Object] = &mut backing[..];
        for i in 0..24 {
            let (head, tail) = rem.split_at_mut(1);
            head[0].kind = i as i32;
            stack.push(Frame::Array(head));
            rem = tail;
        }
        assert!(!stack.is_empty());
        for i in (0..24).rev() {
            match stack.pop() {
                Some(Frame::Array(slice)) => assert_eq!(slice[0].kind, i as i32),
                _ => panic!("expected Frame::Array"),
            }
        }
        assert!(stack.is_empty());
        assert!(stack.pop().is_none());
    }

    #[test]
    fn leaf_fits_and_next_doubled_capacity_invariants() {
        let nil = Object {
            kind: 0,
            data: crate::script::api_object::ApiData { integer: 0 },
        };
        assert!(!leaf_fits(&nil, 17));
        assert!(leaf_fits(&nil, 18));

        let handle = Object {
            kind: 8,
            data: crate::script::api_object::ApiData { integer: 1 },
        };
        assert!(!leaf_fits(&handle, 35));
        assert!(leaf_fits(&handle, 36));

        assert_eq!(next_doubled_capacity(64, 64), 64);
        assert_eq!(next_doubled_capacity(64, 65), 128);
        assert_eq!(next_doubled_capacity(64, 260), 512);
    }
}
