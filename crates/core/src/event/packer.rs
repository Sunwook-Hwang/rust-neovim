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
unsafe fn string(value: String, buffer: *mut Buffer, h: &Host) {
    unsafe {
        let out = ptr::addr_of_mut!((*buffer).cursor);
        let len = value.size;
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
        raw(value.data, len, buffer, h);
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
unsafe fn container_header(out: *mut *mut u8, len: u32, map: bool) {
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
    inline: [mem::MaybeUninit<Frame>; 2],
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
                    ptr::copy_nonoverlapping(self.inline.as_ptr().cast::<Frame>(), self.heap, self.len);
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
            inline: [mem::MaybeUninit::uninit(); 2],
            heap: ptr::null_mut(),
            len: 0,
            capacity: 2,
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
unsafe fn object(value: *mut Object, buffer: *mut Buffer, h: &Host) {
    unsafe {
        // Nil needs no traversal. A flush-capable buffer retains the general path,
        // since its callback can change both the buffer and the input object.
        if (*value).kind == 0 && (*buffer).end.offset_from((*buffer).cursor) >= 18 {
            byte(ptr::addr_of_mut!((*buffer).cursor), 0xc0);
            return;
        }
        inner(value, ptr::null_mut(), 0, buffer, h);
    }
}
unsafe fn array(value: Array, buffer: *mut Buffer, h: &Host) {
    unsafe {
        container_header(
            ptr::addr_of_mut!((*buffer).cursor),
            value.size as u32,
            false,
        );
        if value.size > 0 {
            let mut object = Object {
                kind: 5,
                data: ApiData { array: value },
            };
            inner(
                value.items,
                if value.size > 1 {
                    ptr::addr_of_mut!(object)
                } else {
                    ptr::null_mut()
                },
                1,
                buffer,
                h,
            );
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
export!(reovim_rpc_mpack_object,object,(value:*mut Object,buffer:*mut Buffer)->());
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
