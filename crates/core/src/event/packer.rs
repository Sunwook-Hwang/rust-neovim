//! MessagePack byte emission and iterative Object traversal own one Rust boundary.
use crate::{
    allocation::{AllocationHost, reovim_xfree, reovim_xmalloc, reovim_xrealloc},
    decoration::{ApiArray as Array, ApiData, ApiObject as Object, ApiString as String},
};
use core::{ffi::c_void, mem, ptr};
#[repr(C)]
pub struct Buffer {
    pub start: *mut u8,
    pub cursor: *mut u8,
    pub end: *mut u8,
    pub data: *mut c_void,
    pub integer: i64,
    pub flush: unsafe extern "C" fn(*mut Buffer),
}
#[repr(C)]
pub struct Host {
    pub allocation: *const AllocationHost,
    pub free_luaref: unsafe extern "C" fn(i32),
    pub no_ref: i32,
    pub ext_shift: i32,
}
unsafe extern "C" {
    static reovim_packer_host: Host;
}
unsafe fn native_host() -> &'static Host {
    unsafe { &reovim_packer_host }
}
#[inline]
unsafe fn byte(out: *mut *mut u8, value: u8) {
    unsafe {
        **out = value;
        *out = (*out).add(1);
    }
}
#[inline]
unsafe fn bytes(out: *mut *mut u8, value: &[u8]) {
    unsafe {
        ptr::copy_nonoverlapping(value.as_ptr(), *out, value.len());
        *out = (*out).add(value.len());
    }
}
unsafe fn w8(out: *mut *mut u8, data: *const u8, _h: &Host) {
    unsafe {
        bytes(out, &ptr::read_unaligned(data.cast::<u64>()).to_be_bytes());
    }
}
#[inline]
pub(crate) unsafe fn uint(out: *mut *mut u8, value: u32) {
    unsafe {
        if value > 65535 {
            byte(out, 0xce);
            bytes(out, &value.to_be_bytes());
        } else if value > 255 {
            byte(out, 0xcd);
            bytes(out, &(value as u16).to_be_bytes());
        } else if value > 127 {
            byte(out, 0xcc);
            byte(out, value as u8);
        } else {
            byte(out, value as u8);
        }
    }
}
unsafe fn uint64(out: *mut *mut u8, value: u64, _h: &Host) {
    unsafe {
        if value > 0x0fff_ffff {
            byte(out, 0xcf);
            bytes(out, &value.to_be_bytes());
        } else {
            uint(out, value as u32);
        }
    }
}
unsafe fn integer(out: *mut *mut u8, value: i64, h: &Host) {
    unsafe {
        if value >= 0 {
            uint64(out, value as u64, h);
        } else if value < i32::MIN as i64 {
            byte(out, 0xd3);
            bytes(out, &value.to_be_bytes());
        } else if value < i16::MIN as i64 {
            byte(out, 0xd2);
            bytes(out, &(value as i32).to_be_bytes());
        } else if value < i8::MIN as i64 {
            byte(out, 0xd1);
            bytes(out, &(value as i16).to_be_bytes());
        } else if value < -32 {
            byte(out, 0xd0);
            byte(out, value as u8);
        } else {
            byte(out, value as u8);
        }
    }
}
unsafe fn floating(out: *mut *mut u8, value: f64, _h: &Host) {
    unsafe {
        byte(out, 0xcb);
        bytes(out, &value.to_bits().to_be_bytes());
    }
}
unsafe fn check(buffer: *mut Buffer, _h: &Host) {
    unsafe {
        if (*buffer).end.offset_from((*buffer).cursor) < 18 {
            ((*buffer).flush)(buffer);
        }
    }
}
unsafe fn raw(data: *const u8, len: usize, buffer: *mut Buffer, h: &Host) {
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
        check(buffer, h);
    }
}
#[inline]
unsafe fn string_header(out: *mut *mut u8, len: usize) {
    unsafe {
        if len < 32 {
            byte(out, 0xa0 | len as u8);
        } else if len < 255 {
            byte(out, 0xd9);
            byte(out, len as u8);
        } else if len < 65535 {
            byte(out, 0xda);
            bytes(out, &(len as u16).to_be_bytes());
        } else if len < 0xffff_ffff {
            byte(out, 0xdb);
            bytes(out, &(len as u32).to_be_bytes());
        } else {
            std::process::abort();
        }
    }
}
unsafe fn string(value: String, buffer: *mut Buffer, h: &Host) {
    unsafe {
        string_header(ptr::addr_of_mut!((*buffer).cursor), value.size);
        raw(value.data, value.size, buffer, h);
    }
}
// Caller proves header + payload + trailing18 room, so raw/check cannot flush.
#[inline]
unsafe fn string_ready(value: String, buffer: *mut Buffer) {
    unsafe {
        string_header(ptr::addr_of_mut!((*buffer).cursor), value.size);
        if value.size != 0 {
            ptr::copy_nonoverlapping(value.data, (*buffer).cursor, value.size);
        }
        (*buffer).cursor = (*buffer).cursor.add(value.size);
    }
}
unsafe fn binary(value: String, buffer: *mut Buffer, h: &Host) {
    unsafe {
        let out = ptr::addr_of_mut!((*buffer).cursor);
        let len = value.size;
        if len < 255 {
            byte(out, 0xc4);
            byte(out, len as u8);
        } else if len < 65535 {
            byte(out, 0xc5);
            bytes(out, &(len as u16).to_be_bytes());
        } else if len < 0xffff_ffff {
            byte(out, 0xc6);
            bytes(out, &(len as u32).to_be_bytes());
        } else {
            std::process::abort();
        }
        raw(value.data, len, buffer, h);
    }
}
unsafe fn extension(data: *mut u8, len: usize, kind: i8, buffer: *mut Buffer, h: &Host) {
    unsafe {
        let out = ptr::addr_of_mut!((*buffer).cursor);
        if len == 1 {
            byte(out, 0xd4);
        } else if len == 2 {
            byte(out, 0xd5);
        } else if len <= 255 {
            byte(out, 0xc7);
            byte(out, len as u8);
        } else if len < 65535 {
            byte(out, 0xc8);
            bytes(out, &(len as u16).to_be_bytes());
        } else if len < 0xffff_ffff {
            byte(out, 0xc9);
            bytes(out, &(len as u32).to_be_bytes());
        } else {
            std::process::abort();
        }
        byte(out, kind as u8);
        raw(data, len, buffer, h);
    }
}
unsafe fn handle(kind: i32, value: i32, buffer: *mut Buffer, h: &Host) {
    unsafe {
        let out = ptr::addr_of_mut!((*buffer).cursor);
        let ext = (kind - h.ext_shift) as u8;
        if (-31..=127).contains(&value) {
            byte(out, 0xd4);
            byte(out, ext);
            byte(out, value as u8);
        } else {
            assert!(value >= 0);
            let mut scratch = [0u8; 9];
            let mut pos = scratch.as_mut_ptr();
            uint(&mut pos, value as u32);
            let len = pos.offset_from(scratch.as_ptr()) as usize;
            byte(out, 0xc7);
            byte(out, len as u8);
            byte(out, ext);
            bytes(out, &scratch[..len]);
        }
    }
}
#[inline]
pub(crate) unsafe fn container_header(out: *mut *mut u8, len: u32, map: bool) {
    unsafe {
        if len < 16 {
            byte(out, (if map { 0x80 } else { 0x90 }) | len as u8);
        } else if len < 65536 {
            byte(out, if map { 0xde } else { 0xdc });
            bytes(out, &(len as u16).to_be_bytes());
        } else {
            byte(out, if map { 0xdf } else { 0xdd });
            bytes(out, &len.to_be_bytes());
        }
    }
}
#[derive(Clone, Copy)]
struct Frame {
    container: *mut Object,
    index: usize,
}
struct Stack {
    inline: [mem::MaybeUninit<Frame>; 16],
    heap: *mut Frame,
    len: usize,
    capacity: usize,
}
impl Stack {
    unsafe fn push(&mut self, frame: Frame, h: &Host) {
        unsafe {
            if self.len == self.capacity {
                let capacity = self.capacity * 2;
                if self.heap.is_null() {
                    self.heap =
                        reovim_xmalloc(capacity * mem::size_of::<Frame>(), h.allocation).cast();
                    ptr::copy_nonoverlapping(
                        self.inline.as_ptr().cast::<Frame>(),
                        self.heap,
                        self.len,
                    );
                } else {
                    self.heap = reovim_xrealloc(
                        self.heap.cast(),
                        capacity * mem::size_of::<Frame>(),
                        h.allocation,
                    )
                    .cast();
                }
                self.capacity = capacity;
            }
            let data = if self.heap.is_null() {
                self.inline.as_mut_ptr().cast::<Frame>()
            } else {
                self.heap
            };
            data.add(self.len).write(frame);
            self.len += 1;
        }
    }
    unsafe fn pop(&mut self) -> Frame {
        unsafe {
            self.len -= 1;
            let data = if self.heap.is_null() {
                self.inline.as_ptr().cast::<Frame>()
            } else {
                self.heap
            };
            data.add(self.len).read()
        }
    }
}
#[inline(never)]
unsafe fn inner(
    mut current: *mut Object,
    mut container: *mut Object,
    mut index: usize,
    buffer: *mut Buffer,
    h: &Host,
) {
    unsafe {
        let mut stack = Stack {
            // Only pushed entries are copied or popped; scalar messages need none.
            inline: [mem::MaybeUninit::uninit(); 16],
            heap: ptr::null_mut(),
            len: 0,
            capacity: 16,
        };
        loop {
            check(buffer, h);
            let out = ptr::addr_of_mut!((*buffer).cursor);
            match (*current).kind {
                7 => {
                    (h.free_luaref)((*current).data.lua_ref);
                    (*current).data.lua_ref = h.no_ref;
                    byte(out, 0xc0);
                }
                0 => byte(out, 0xc0),
                1 => byte(out, 0xc2 | u8::from((*current).data.boolean)),
                2 => integer(out, (*current).data.integer, h),
                3 => floating(out, (*current).data.floating, h),
                4 => string((*current).data.string, buffer, h),
                8..=10 => handle((*current).kind, (*current).data.integer as i32, buffer, h),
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
                            stack.push(Frame { container, index }, h);
                        }
                        container = current;
                        index = 0;
                    }
                }
                _ => {}
            }
            if container.is_null() {
                if stack.len == 0 {
                    break;
                }
                let frame = stack.pop();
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
                check(buffer, h);
                string((*pair).key, buffer, h);
                current = ptr::addr_of_mut!((*pair).value);
                if index >= dict.size {
                    container = ptr::null_mut();
                }
            }
        }
        if !stack.heap.is_null() {
            reovim_xfree(stack.heap.cast(), h.allocation);
        }
    }
}
#[inline]
unsafe fn primitive(value: *mut Object, out: *mut *mut u8, h: &Host) -> bool {
    unsafe {
        match (*value).kind {
            0 => byte(out, 0xc0),
            1 => byte(out, 0xc2 | u8::from((*value).data.boolean)),
            2 => integer(out, (*value).data.integer, h),
            3 => floating(out, (*value).data.floating, h),
            _ => return false,
        }
        true
    }
}
#[inline]
unsafe fn array_prefix(value: Array, buffer: *mut Buffer, h: &Host) -> usize {
    unsafe {
        let mut index = 0;
        while index < value.size && (*buffer).end.offset_from((*buffer).cursor) >= 18 {
            if !primitive(
                value.items.add(index),
                ptr::addr_of_mut!((*buffer).cursor),
                h,
            ) {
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
    unsafe {
        if room < 18 {
            return false;
        }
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
unsafe fn leaf_emit(value: *mut Object, buffer: *mut Buffer, h: &Host) {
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
                    // leaf_fits has already proved every type and total room.
                    for i in 0..array.size {
                        primitive(array.items.add(i), out, h);
                    }
                }
            }
            6 => byte(out, 0x80),
            8..=10 => handle((*value).kind, (*value).data.integer as i32, buffer, h),
            _ => {
                primitive(value, out, h);
            }
        }
    }
}
// A string run uses one type/capacity classification per element. Keep this
// dispatcher out of the existing empty/handle/general leaf loop.
#[inline(never)]
unsafe fn array_strings(
    owner: *mut Object,
    array: Array,
    mut index: usize,
    buffer: *mut Buffer,
    h: &Host,
) {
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
                index += array_prefix(tail, buffer, h);
            } else {
                array_remainder(owner, array, index, buffer, h);
                return;
            }
        }
    }
}
#[inline(never)]
unsafe fn array_remainder(
    owner: *mut Object,
    array: Array,
    mut index: usize,
    buffer: *mut Buffer,
    h: &Host,
) {
    unsafe {
        let room = (*buffer).end.offset_from((*buffer).cursor) as usize;
        if index < array.size && room >= 23 {
            let current = array.items.add(index);
            if (*current).kind == 4 && (*current).data.string.size <= room - 23 {
                array_strings(owner, array, index, buffer, h);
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
                inner(
                    current,
                    if index + 1 < array.size {
                        owner
                    } else {
                        ptr::null_mut()
                    },
                    index + 1,
                    buffer,
                    h,
                );
                return;
            }
            leaf_emit(current, buffer, h);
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
                index += array_prefix(remaining, buffer, h);
            }
        }
    }
}
#[inline]
unsafe fn dict_prefix(value: crate::decoration::ApiDict, buffer: *mut Buffer, h: &Host) -> usize {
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
                h,
            );
            index += 1;
        }
        index
    }
}
#[inline(never)]
unsafe fn dictionary_remainder(
    owner: *mut Object,
    dict: crate::decoration::ApiDict,
    mut index: usize,
    buffer: *mut Buffer,
    h: &Host,
) {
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
                check(buffer, h);
                string((*pair).key, buffer, h);
                inner(
                    ptr::addr_of_mut!((*pair).value),
                    if index + 1 < dict.size {
                        owner
                    } else {
                        ptr::null_mut()
                    },
                    index + 1,
                    buffer,
                    h,
                );
                return;
            }
            string_ready((*pair).key, buffer);
            leaf_emit(ptr::addr_of_mut!((*pair).value), buffer, h);
            index += 1;
            let remaining = crate::decoration::ApiDict {
                items: dict.items.add(index),
                size: dict.size - index,
                capacity: dict.size - index,
            };
            index += dict_prefix(remaining, buffer, h);
        }
    }
}
#[inline(never)]
unsafe fn dictionary_ready(value: *mut Object, buffer: *mut Buffer, h: &Host) {
    unsafe {
        let out = ptr::addr_of_mut!((*buffer).cursor);
        let dict = (*value).data.dict;
        container_header(out, dict.size as u32, true);
        let index = dict_prefix(dict, buffer, h);
        if index < dict.size {
            dictionary_remainder(value, dict, index, buffer, h);
        }
    }
}
// Keep nil's established entry free of the traversal/scalar dispatch frame.
#[inline(never)]
unsafe fn object_ready(value: *mut Object, buffer: *mut Buffer, h: &Host) {
    unsafe {
        // No callback runs while this bounded prefix is emitted. Reload state in
        // the general traversal whenever buffer room or a non-leaf requires it.
        let out = ptr::addr_of_mut!((*buffer).cursor);
        match (*value).kind {
            1 => byte(out, 0xc2 | u8::from((*value).data.boolean)),
            2 => integer(out, (*value).data.integer, h),
            3 => floating(out, (*value).data.floating, h),
            4 => string((*value).data.string, buffer, h),
            8..=10 => handle((*value).kind, (*value).data.integer as i32, buffer, h),
            5 => {
                let array = (*value).data.array;
                container_header(out, array.size as u32, false);
                let index = array_prefix(array, buffer, h);
                if index < array.size {
                    array_remainder(value, array, index, buffer, h);
                }
            }
            6 if (*value).data.dict.size == 0 => byte(out, 0x80),
            _ => {
                inner(value, ptr::null_mut(), 0, buffer, h);
            }
        }
    }
}

unsafe fn array(value: Array, buffer: *mut Buffer, h: &Host) {
    unsafe {
        container_header(
            ptr::addr_of_mut!((*buffer).cursor),
            value.size as u32,
            false,
        );
        let index = array_prefix(value, buffer, h);
        if index < value.size {
            let mut object = Object {
                kind: 5,
                data: ApiData { array: value },
            };
            array_remainder(ptr::addr_of_mut!(object), value, index, buffer, h);
        }
    }
}
unsafe fn string_buffer(h: &Host) -> Buffer {
    unsafe {
        let start = reovim_xmalloc(64, h.allocation).cast();
        Buffer {
            start,
            cursor: start,
            end: start.add(64),
            data: ptr::null_mut(),
            integer: 0,
            flush: flush_native,
        }
    }
}
unsafe fn flush(buffer: *mut Buffer, h: &Host) {
    unsafe {
        let capacity = (*buffer).end.offset_from((*buffer).start) as usize;
        let len = (*buffer).cursor.offset_from((*buffer).start) as usize;
        let start =
            reovim_xrealloc((*buffer).start.cast(), capacity * 2, h.allocation).cast::<u8>();
        (*buffer).start = start;
        (*buffer).cursor = start.add(len);
        (*buffer).end = start.add(capacity * 2);
    }
}
// Only the Rust string-buffer factory installs this flush callback. Streaming
// buffers keep their refill ordering and are never resized by this helper.
pub(crate) unsafe fn reserve_owned_raw(buffer: *mut Buffer, length: usize) -> bool {
    unsafe {
        if !ptr::fn_addr_eq(
            (*buffer).flush,
            flush_native as unsafe extern "C" fn(*mut Buffer),
        ) {
            return false;
        }
        let len = (*buffer).cursor.offset_from((*buffer).start) as usize;
        let mut capacity = (*buffer).end.offset_from((*buffer).start) as usize;
        let required = len + length + 18;
        while capacity < required {
            capacity *= 2;
        }
        let start = reovim_xrealloc((*buffer).start.cast(), capacity, native_host().allocation)
            .cast::<u8>();
        (*buffer).start = start;
        (*buffer).cursor = start.add(len);
        (*buffer).end = start.add(capacity);
        true
    }
}
unsafe fn take(buffer: *mut Buffer, _h: &Host) -> String {
    unsafe {
        String {
            data: (*buffer).start,
            size: (*buffer).cursor.offset_from((*buffer).start) as usize,
        }
    }
}
unsafe extern "C" fn flush_native(buffer: *mut Buffer) {
    unsafe {
        flush(buffer, native_host());
    }
}
macro_rules! export{($name:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Native buffer/object layout, header room, flush callback and object ownership remain valid.
 #[unsafe(no_mangle)]pub unsafe extern "C" fn $name($($arg:$ty,)*h:*const Host)->$ret{unsafe{$kernel($($arg,)*&*h)}}
}}
export!(reovim_rpc_mpack_check_buffer,check,(buffer:*mut Buffer)->());
export!(reovim_rpc_mpack_w8,w8,(out:*mut *mut u8,data:*const u8)->());
export!(reovim_rpc_mpack_uint64,uint64,(out:*mut *mut u8,value:u64)->());
export!(reovim_rpc_mpack_integer,integer,(out:*mut *mut u8,value:i64)->());
export!(reovim_rpc_mpack_float8,floating,(out:*mut *mut u8,value:f64)->());
export!(reovim_rpc_mpack_str,string,(value:String,buffer:*mut Buffer)->());
export!(reovim_rpc_mpack_bin,binary,(value:String,buffer:*mut Buffer)->());
export!(reovim_rpc_mpack_raw,raw,(data:*const u8,len:usize,buffer:*mut Buffer)->());
export!(reovim_rpc_mpack_ext,extension,(data:*mut u8,len:usize,kind:i8,buffer:*mut Buffer)->());
export!(reovim_rpc_mpack_handle,handle,(kind:i32,value:i32,buffer:*mut Buffer)->());
/// # Safety
/// Native object/buffer/host layouts and flush callback lifetime remain valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_rpc_mpack_object(
    value: *mut Object,
    buffer: *mut Buffer,
    h: *const Host,
) {
    unsafe {
        // Nil bypasses even the call frame and host-dependent scalar dispatch.
        if (*value).kind == 0 && (*buffer).end.offset_from((*buffer).cursor) >= 18 {
            byte(ptr::addr_of_mut!((*buffer).cursor), 0xc0);
            return;
        }
        if (*buffer).end.offset_from((*buffer).cursor) < 18 {
            inner(value, ptr::null_mut(), 0, buffer, &*h);
            return;
        }
        // Nested arrays keep the direct general entry. Dictionaries use a separate
        // frame so their batching does not enlarge the scalar-array dispatcher.
        if (*value).kind == 6 {
            if (*value).data.dict.size == 0 {
                byte(ptr::addr_of_mut!((*buffer).cursor), 0x80);
            } else {
                dictionary_ready(value, buffer, &*h);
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
                        primitive(array.items, ptr::addr_of_mut!((*buffer).cursor), &*h);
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
                inner(value, ptr::null_mut(), 0, buffer, &*h);
                return;
            }
        }
        object_ready(value, buffer, &*h);
    }
}
export!(reovim_rpc_mpack_object_array,array,(value:Array,buffer:*mut Buffer)->());
export!(reovim_rpc_mpack_object_inner,inner,(value:*mut Object,container:*mut Object,index:usize,buffer:*mut Buffer)->());
export!(reovim_rpc_packer_string_buffer,string_buffer,()->Buffer);
export!(reovim_rpc_flush_string_buffer,flush,(buffer:*mut Buffer)->());
export!(reovim_rpc_packer_take_string,take,(buffer:*mut Buffer)->String);
crate::foundations::layout!(
    reovim_rpc_packer_layout,
    Buffer {
        start,
        cursor,
        end,
        data,
        integer,
        flush
    },
    Host {
        allocation,
        free_luaref,
        no_ref,
        ext_shift
    }
);
