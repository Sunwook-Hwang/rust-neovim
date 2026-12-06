//! MessagePack byte emission and iterative Object traversal own one Rust boundary.
use crate::{
    allocation::{reovim_xmalloc, reovim_xrealloc},
    script::api_object::{ApiArray as Array, ApiData, ApiObject as Object, ApiString as String},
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
unsafe fn byte(out: *mut *mut u8, value: u8) {
    // SAFETY: Caller guarantees `*out` points to at least 1 writable byte.
    unsafe {
        **out = value;
        *out = (*out).add(1);
    }
}

#[inline]
unsafe fn bytes(out: *mut *mut u8, value: &[u8]) {
    // SAFETY: Caller guarantees `*out` points to at least `value.len()` writable bytes non-overlapping with `value`.
    unsafe {
        ptr::copy_nonoverlapping(value.as_ptr(), *out, value.len());
        *out = (*out).add(value.len());
    }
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
    unsafe {
        if (*buffer).end.offset_from((*buffer).cursor) < 18 {
            ((*buffer).flush)(buffer);
        }
    }
}

/// # Safety
/// `data[..len]` is readable and `buffer` is a live `Buffer`.
pub unsafe extern "C" fn reovim_rpc_mpack_raw(data: *const u8, len: usize, buffer: *mut Buffer) {
    // SAFETY: Caller guarantees `data[..len]` is readable and `buffer` is valid with `cursor <= end`.
    unsafe {
        let mut pos = 0;
        while pos < len {
            let remaining = (*buffer).end.offset_from((*buffer).cursor) as usize;
            let count = (len - pos).min(remaining);
            ptr::copy_nonoverlapping(data.add(pos), (*buffer).cursor, count);
            (*buffer).cursor = (*buffer).cursor.add(count);
            pos += count;
            if pos < len {
                ((*buffer).flush)(buffer);
            }
        }
        reovim_rpc_mpack_check_buffer(buffer);
    }
}

#[inline]
unsafe fn string_header(out: *mut *mut u8, len: usize) {
    let mut buf = [0u8; 5];
    let n = encode_string_header(len, &mut buf);
    // SAFETY: Caller guarantees `*out` has room for the encoded string header (`<= 5` bytes).
    unsafe { bytes(out, &buf[..n]) };
}

/// # Safety
/// `value` is readable and `buffer` is a live `Buffer` with at least 5 bytes of header room.
pub unsafe extern "C" fn reovim_rpc_mpack_str(value: String, buffer: *mut Buffer) {
    // SAFETY: Caller guarantees `buffer` is live with header room and `value.data[..value.size]` is readable.
    unsafe {
        string_header(ptr::addr_of_mut!((*buffer).cursor), value.size);
        reovim_rpc_mpack_raw(value.data, value.size, buffer);
    }
}

// Caller proves header + payload + trailing 18 room, so raw/check cannot flush.
#[inline]
unsafe fn string_ready(value: String, buffer: *mut Buffer) {
    // SAFETY: Caller proved `buffer` has room for header + `value.size` + 18 trailing bytes.
    unsafe {
        string_header(ptr::addr_of_mut!((*buffer).cursor), value.size);
        if value.size != 0 {
            ptr::copy_nonoverlapping(value.data, (*buffer).cursor, value.size);
        }
        (*buffer).cursor = (*buffer).cursor.add(value.size);
    }
}

/// # Safety
/// `value` is readable and `buffer` is a live `Buffer` with at least 5 bytes of header room.
pub unsafe extern "C" fn reovim_rpc_mpack_bin(value: String, buffer: *mut Buffer) {
    let mut buf = [0u8; 5];
    let n = encode_binary_header(value.size, &mut buf);
    // SAFETY: Caller guarantees `buffer` is live with header room and `value.data[..value.size]` is readable.
    unsafe {
        bytes(ptr::addr_of_mut!((*buffer).cursor), &buf[..n]);
        reovim_rpc_mpack_raw(value.data, value.size, buffer);
    }
}

/// # Safety
/// `data[..len]` is readable and `buffer` is a live `Buffer` with at least 6 bytes of header room.
pub unsafe extern "C" fn reovim_rpc_mpack_ext(
    data: *mut u8,
    len: usize,
    kind: i8,
    buffer: *mut Buffer,
) {
    let mut buf = [0u8; 6];
    let n = encode_ext_header(len, kind, &mut buf);
    // SAFETY: Caller guarantees `buffer` is live with header room and `data[..len]` is readable.
    unsafe {
        bytes(ptr::addr_of_mut!((*buffer).cursor), &buf[..n]);
        reovim_rpc_mpack_raw(data, len, buffer);
    }
}

/// # Safety
/// `buffer` is a live `Buffer` with at least 12 bytes of room.
pub unsafe extern "C" fn reovim_rpc_mpack_handle(kind: i32, value: i32, buffer: *mut Buffer) {
    let mut buf = [0u8; 12];
    let n = encode_handle(kind, value, &mut buf);
    // SAFETY: Caller guarantees `buffer` is live with room for the encoded handle (`<= 8` bytes).
    unsafe { bytes(ptr::addr_of_mut!((*buffer).cursor), &buf[..n]) };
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

#[derive(Clone, Copy)]
struct Frame {
    container: *mut Object,
    index: usize,
}

/// Safe small-vector stack avoiding heap allocation for typical nesting depths (<= 16).
struct SmallFrameStack {
    inline: [Frame; 16],
    inline_len: usize,
    overflow: Vec<Frame>,
}

impl SmallFrameStack {
    #[inline]
    fn new() -> Self {
        Self {
            inline: [Frame {
                container: ptr::null_mut(),
                index: 0,
            }; 16],
            inline_len: 0,
            overflow: Vec::new(),
        }
    }

    #[inline]
    fn is_empty(&self) -> bool {
        self.inline_len == 0 && self.overflow.is_empty()
    }

    #[inline]
    fn push(&mut self, frame: Frame) {
        if self.inline_len < self.inline.len() && self.overflow.is_empty() {
            self.inline[self.inline_len] = frame;
            self.inline_len += 1;
        } else {
            self.overflow.push(frame);
        }
    }

    #[inline]
    fn pop(&mut self) -> Option<Frame> {
        if let Some(frame) = self.overflow.pop() {
            return Some(frame);
        }
        if self.inline_len > 0 {
            self.inline_len -= 1;
            Some(self.inline[self.inline_len])
        } else {
            None
        }
    }
}

/// # Safety
/// Native buffer/object layout, header room, flush callback and object ownership remain valid.
#[inline(never)]
pub unsafe extern "C" fn reovim_rpc_mpack_object_inner(
    mut current: *mut Object,
    mut container: *mut Object,
    mut index: usize,
    buffer: *mut Buffer,
) {
    let mut stack = SmallFrameStack::new();
    // SAFETY: Caller guarantees `current`, `container` (when non-null), and `buffer` obey Neovim `mpack_object_inner` C ABI.
    unsafe {
        loop {
            reovim_rpc_mpack_check_buffer(buffer);
            let out = ptr::addr_of_mut!((*buffer).cursor);
            match (*current).kind {
                7 => {
                    super::packer_retired::api_free_luaref((*current).data.lua_ref);
                    (*current).data.lua_ref = super::packer_retired::LUA_NOREF;
                    byte(out, 0xc0);
                }
                // Native callables serialize as nil, like Lua refs.
                crate::script::api_object::SCRIPT_REF => {
                    if let Some((engine, id)) =
                        crate::script::api_object::script_ref_parts(&*current)
                    {
                        crate::script::free_ref(engine, id);
                    }
                    (*current).kind = 0;
                    byte(out, 0xc0);
                }
                0 => byte(out, 0xc0),
                1 => byte(out, 0xc2 | u8::from((*current).data.boolean)),
                2 => reovim_rpc_mpack_integer(out, (*current).data.integer),
                3 => reovim_rpc_mpack_float8(out, (*current).data.floating),
                4 => reovim_rpc_mpack_str((*current).data.string, buffer),
                8..=10 => {
                    reovim_rpc_mpack_handle((*current).kind, (*current).data.integer as i32, buffer)
                }
                5 | 6 => {
                    let array = (*current).kind == 5;
                    let count = if array {
                        (*current).data.array.size
                    } else {
                        (*current).data.dict.size
                    };
                    container_header(out, count as u32, !array);
                    if count > 0 {
                        if array && count == 1 {
                            current = (*current).data.array.items;
                            continue;
                        }
                        if !container.is_null() {
                            stack.push(Frame { container, index });
                        }
                        container = current;
                        index = 0;
                    }
                }
                _ => {}
            }
            if container.is_null() {
                let Some(frame) = stack.pop() else {
                    break;
                };
                container = frame.container;
                index = frame.index;
            }
            if (*container).kind == 5 {
                let arr = (*container).data.array;
                current = arr.items.add(index);
                index += 1;
                if index >= arr.size {
                    container = ptr::null_mut();
                }
            } else {
                let dict = (*container).data.dict;
                let pair = dict.items.add(index);
                index += 1;
                reovim_rpc_mpack_check_buffer(buffer);
                reovim_rpc_mpack_str((*pair).key, buffer);
                current = ptr::addr_of_mut!((*pair).value);
                if index >= dict.size {
                    container = ptr::null_mut();
                }
            }
        }
    }
    debug_assert!(stack.is_empty());
}

#[inline]
unsafe fn primitive(value: *mut Object, out: *mut *mut u8) -> bool {
    // SAFETY: Caller guarantees `value` is a valid `Object` and `*out` has at least 9 writable bytes.
    unsafe {
        match (*value).kind {
            0 => byte(out, 0xc0),
            1 => byte(out, 0xc2 | u8::from((*value).data.boolean)),
            2 => reovim_rpc_mpack_integer(out, (*value).data.integer),
            3 => reovim_rpc_mpack_float8(out, (*value).data.floating),
            _ => return false,
        }
        true
    }
}

#[inline]
unsafe fn array_prefix(value: Array, buffer: *mut Buffer) -> usize {
    // SAFETY: Caller guarantees `value.items[..value.size]` and `buffer` are valid.
    unsafe {
        let mut index = 0;
        while index < value.size && (*buffer).end.offset_from((*buffer).cursor) >= 18 {
            if !primitive(value.items.add(index), ptr::addr_of_mut!((*buffer).cursor)) {
                break;
            }
            index += 1;
        }
        index
    }
}

// These leaves never call flush at the stated capacity. LuaRef and nonprimitive
// child containers remain in the reentrant general traversal.
#[inline]
unsafe fn leaf_fits(value: *mut Object, room: usize) -> bool {
    if room < 18 {
        return false;
    }
    // SAFETY: Caller guarantees `value` and its active union payload are valid.
    unsafe {
        match (*value).kind {
            0..=3 => true,
            4 => room >= 23 && (*value).data.string.size <= room - 23,
            5 => {
                let array = (*value).data.array;
                if array.size == 0 {
                    return true;
                }
                if room < 23 || array.size > (room - 23) / 9 {
                    return false;
                }
                for i in 0..array.size {
                    if !matches!((*array.items.add(i)).kind, 0..=3) {
                        return false;
                    }
                }
                true
            }
            6 => (*value).data.dict.size == 0,
            8..=10 => room >= 36,
            _ => false,
        }
    }
}

#[inline]
unsafe fn leaf_emit(value: *mut Object, buffer: *mut Buffer) {
    // SAFETY: Caller proved `leaf_fits(value, room)` so no flush can occur.
    unsafe {
        let out = ptr::addr_of_mut!((*buffer).cursor);
        match (*value).kind {
            4 => string_ready((*value).data.string, buffer),
            5 => {
                let array = (*value).data.array;
                if array.size == 0 {
                    byte(out, 0x90);
                } else {
                    container_header(out, array.size as u32, false);
                    for i in 0..array.size {
                        primitive(array.items.add(i), out);
                    }
                }
            }
            6 => byte(out, 0x80),
            8..=10 => reovim_rpc_mpack_handle((*value).kind, (*value).data.integer as i32, buffer),
            _ => {
                primitive(value, out);
            }
        }
    }
}

// A string run uses one type/capacity classification per element. Keep this
// dispatcher out of the existing empty/handle/general leaf loop.
#[inline(never)]
unsafe fn array_strings(owner: *mut Object, array: Array, mut index: usize, buffer: *mut Buffer) {
    // SAFETY: Caller guarantees `owner`, `array.items[index..array.size]`, and `buffer` are valid.
    unsafe {
        while index < array.size {
            let room = (*buffer).end.offset_from((*buffer).cursor) as usize;
            let value = array.items.add(index);
            if room >= 23 && (*value).kind == 4 && (*value).data.string.size <= room - 23 {
                string_ready((*value).data.string, buffer);
                index += 1;
            } else if room >= 18 && matches!((*value).kind, 0..=3) {
                let tail = Array {
                    items: value,
                    size: array.size - index,
                    capacity: array.size - index,
                };
                index += array_prefix(tail, buffer);
            } else {
                array_remainder(owner, array, index, buffer);
                return;
            }
        }
    }
}

#[inline(never)]
unsafe fn array_remainder(owner: *mut Object, array: Array, mut index: usize, buffer: *mut Buffer) {
    // SAFETY: Caller guarantees `owner`, `array.items[index..array.size]`, and `buffer` are valid.
    unsafe {
        let room = (*buffer).end.offset_from((*buffer).cursor) as usize;
        if index < array.size && room >= 23 {
            let current = array.items.add(index);
            if (*current).kind == 4 && (*current).data.string.size <= room - 23 {
                array_strings(owner, array, index, buffer);
                return;
            }
        }
        while index < array.size {
            let current = array.items.add(index);
            let room = (*buffer).end.offset_from((*buffer).cursor) as usize;
            if room >= 18 {
                let empty = match (*current).kind {
                    5 if (*current).data.array.size == 0 => Some(0x90),
                    6 if (*current).data.dict.size == 0 => Some(0x80),
                    _ => None,
                };
                if let Some(tag) = empty {
                    byte(ptr::addr_of_mut!((*buffer).cursor), tag);
                    index += 1;
                    continue;
                }
            }
            if !leaf_fits(current, room) {
                reovim_rpc_mpack_object_inner(
                    current,
                    if index + 1 < array.size {
                        owner
                    } else {
                        ptr::null_mut()
                    },
                    index + 1,
                    buffer,
                );
                return;
            }
            leaf_emit(current, buffer);
            index += 1;
            if index < array.size
                && (*buffer).end.offset_from((*buffer).cursor) >= 18
                && matches!((*array.items.add(index)).kind, 0..=3)
            {
                let remaining = Array {
                    items: array.items.add(index),
                    size: array.size - index,
                    capacity: array.size - index,
                };
                index += array_prefix(remaining, buffer);
            }
        }
    }
}

#[inline]
unsafe fn dict_prefix(value: crate::script::api_object::ApiDict, buffer: *mut Buffer) -> usize {
    // SAFETY: Caller guarantees `value.items[..value.size]` and `buffer` are valid.
    unsafe {
        let mut index = 0;
        while index < value.size {
            let pair = value.items.add(index);
            let room = (*buffer).end.offset_from((*buffer).cursor) as usize;
            // Header <= 5 bytes, primitive <= 9; both key/value checks stay ready.
            if room < 23 || (*pair).key.size > room - 23 || !matches!((*pair).value.kind, 0..=3) {
                break;
            }
            string_ready((*pair).key, buffer);
            primitive(
                ptr::addr_of_mut!((*pair).value),
                ptr::addr_of_mut!((*buffer).cursor),
            );
            index += 1;
        }
        index
    }
}

#[inline(never)]
unsafe fn dictionary_remainder(
    owner: *mut Object,
    dict: crate::script::api_object::ApiDict,
    mut index: usize,
    buffer: *mut Buffer,
) {
    // SAFETY: Caller guarantees `owner`, `dict.items[index..dict.size]`, and `buffer` are valid.
    unsafe {
        while index < dict.size {
            let pair = dict.items.add(index);
            let room = (*buffer).end.offset_from((*buffer).cursor) as usize;
            if room < 23
                || (*pair).key.size > room - 23
                || !leaf_fits(
                    ptr::addr_of_mut!((*pair).value),
                    room - 5 - (*pair).key.size,
                )
            {
                reovim_rpc_mpack_check_buffer(buffer);
                reovim_rpc_mpack_str((*pair).key, buffer);
                reovim_rpc_mpack_object_inner(
                    ptr::addr_of_mut!((*pair).value),
                    if index + 1 < dict.size {
                        owner
                    } else {
                        ptr::null_mut()
                    },
                    index + 1,
                    buffer,
                );
                return;
            }
            string_ready((*pair).key, buffer);
            leaf_emit(ptr::addr_of_mut!((*pair).value), buffer);
            index += 1;
            let remaining = crate::script::api_object::ApiDict {
                items: dict.items.add(index),
                size: dict.size - index,
                capacity: dict.size - index,
            };
            index += dict_prefix(remaining, buffer);
        }
    }
}

#[inline(never)]
unsafe fn dictionary_ready(value: *mut Object, buffer: *mut Buffer) {
    // SAFETY: Caller guarantees `value` is a dictionary `Object` and `buffer` has at least 18 bytes of room.
    unsafe {
        let out = ptr::addr_of_mut!((*buffer).cursor);
        let dict = (*value).data.dict;
        container_header(out, dict.size as u32, true);
        let index = dict_prefix(dict, buffer);
        if index < dict.size {
            dictionary_remainder(value, dict, index, buffer);
        }
    }
}

// Keep nil's established entry free of the traversal/scalar dispatch frame.
#[inline(never)]
unsafe fn object_ready(value: *mut Object, buffer: *mut Buffer) {
    // SAFETY: Caller guarantees `value` is a valid `Object` and `buffer` has at least 18 bytes of room.
    unsafe {
        let out = ptr::addr_of_mut!((*buffer).cursor);
        match (*value).kind {
            1 => byte(out, 0xc2 | u8::from((*value).data.boolean)),
            2 => reovim_rpc_mpack_integer(out, (*value).data.integer),
            3 => reovim_rpc_mpack_float8(out, (*value).data.floating),
            4 => reovim_rpc_mpack_str((*value).data.string, buffer),
            8..=10 => reovim_rpc_mpack_handle((*value).kind, (*value).data.integer as i32, buffer),
            5 => {
                let array = (*value).data.array;
                container_header(out, array.size as u32, false);
                let index = array_prefix(array, buffer);
                if index < array.size {
                    array_remainder(value, array, index, buffer);
                }
            }
            6 if (*value).data.dict.size == 0 => byte(out, 0x80),
            _ => {
                reovim_rpc_mpack_object_inner(value, ptr::null_mut(), 0, buffer);
            }
        }
    }
}

/// # Safety
/// `value` holds valid `Object`s and `buffer` is a live `Buffer` with header room.
pub unsafe extern "C" fn reovim_rpc_mpack_object_array(value: Array, buffer: *mut Buffer) {
    // SAFETY: Caller guarantees `value.items[..value.size]` and `buffer` are valid.
    unsafe {
        container_header(
            ptr::addr_of_mut!((*buffer).cursor),
            value.size as u32,
            false,
        );
        let index = array_prefix(value, buffer);
        if index < value.size {
            let mut object = Object {
                kind: 5,
                data: ApiData { array: value },
            };
            array_remainder(ptr::addr_of_mut!(object), value, index, buffer);
        }
    }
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
    // SAFETY: Caller guarantees `value` and `buffer` obey Neovim `mpack_object` C ABI.
    unsafe {
        // Nil bypasses even the call frame and host-dependent scalar dispatch.
        if (*value).kind == 0 && (*buffer).end.offset_from((*buffer).cursor) >= 18 {
            byte(ptr::addr_of_mut!((*buffer).cursor), 0xc0);
            return;
        }
        if (*buffer).end.offset_from((*buffer).cursor) < 18 {
            reovim_rpc_mpack_object_inner(value, ptr::null_mut(), 0, buffer);
            return;
        }
        // Nested arrays keep the direct general entry. Dictionaries use a separate
        // frame so their batching does not enlarge the scalar-array dispatcher.
        if (*value).kind == 6 {
            if (*value).data.dict.size == 0 {
                byte(ptr::addr_of_mut!((*buffer).cursor), 0x80);
            } else {
                dictionary_ready(value, buffer);
            }
            return;
        }
        if (*value).kind == 5 {
            let array = (*value).data.array;
            if array.size == 0 {
                byte(ptr::addr_of_mut!((*buffer).cursor), 0x90);
                return;
            }
            if array.size == 1 && (*buffer).end.offset_from((*buffer).cursor) >= 19 {
                match (*array.items).kind {
                    0..=3 => {
                        byte(ptr::addr_of_mut!((*buffer).cursor), 0x91);
                        primitive(array.items, ptr::addr_of_mut!((*buffer).cursor));
                        return;
                    }
                    4 if leaf_fits(
                        array.items,
                        (*buffer).end.offset_from((*buffer).cursor) as usize - 1,
                    ) =>
                    {
                        byte(ptr::addr_of_mut!((*buffer).cursor), 0x91);
                        string_ready((*array.items).data.string, buffer);
                        return;
                    }
                    5 if (*array.items).data.array.size == 0 => {
                        bytes(ptr::addr_of_mut!((*buffer).cursor), &[0x91, 0x90]);
                        return;
                    }
                    6 if (*array.items).data.dict.size == 0 => {
                        bytes(ptr::addr_of_mut!((*buffer).cursor), &[0x91, 0x80]);
                        return;
                    }
                    _ => {}
                }
            }
            if array.size > 0
                && (*buffer).end.offset_from((*buffer).cursor) >= 23
                && matches!((*array.items).kind, 8..=10)
            {
                reovim_rpc_mpack_object_inner(value, ptr::null_mut(), 0, buffer);
                return;
            }
        }
        object_ready(value, buffer);
    }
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
        let mut stack = SmallFrameStack::new();
        assert!(stack.is_empty());
        for i in 0..24 {
            stack.push(Frame {
                container: ptr::null_mut(),
                index: i,
            });
        }
        assert!(!stack.is_empty());
        for i in (0..24).rev() {
            assert_eq!(stack.pop().unwrap().index, i);
        }
        assert!(stack.is_empty());
        assert!(stack.pop().is_none());
    }
}
