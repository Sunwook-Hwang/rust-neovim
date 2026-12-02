//! Persistent-undo scalar/position encoding operates on Native FILE streams.
use super::{retired, *};
#[repr(C)]
pub struct BufferInfo {
    pub buffer: *mut c_void,
    pub stream: *mut c_void,
}
/// # Safety
/// Native stream accepts length readable bytes; fwrite item-count return is preserved even for length zero.
pub unsafe fn write(info: *mut BufferInfo, bytes: *mut u8, len: usize) -> bool {
    unsafe { retired::fwrite(bytes.cast(), len, 1, (*info).stream) == 1 }
}
/// # Safety
/// Length is in 1..=8 as required by the Native fixed-size encoder.
pub unsafe fn write_number(info: *mut BufferInfo, number: u64, len: usize) -> bool {
    unsafe {
        assert!(len > 0);
        let mut bytes = number.to_be_bytes();
        write(info, bytes[8 - len..].as_mut_ptr(), len)
    }
}
/// # Safety
/// Header is NULL or has a nonnegative sequence number; stream is writable.
pub unsafe fn write_header_pointer(info: *mut BufferInfo, header: *mut Header) {
    unsafe {
        assert!(header.is_null() || (*header).sequence >= 0);
        write_number(
            info,
            if header.is_null() {
                0
            } else {
                (*header).sequence as u64
            },
            4,
        );
    }
}
/// # Safety
/// Stream is readable; kind identifies the original get4c/get2c/getc/get8ctime primitive.
pub unsafe fn read_number(info: *mut BufferInfo, kind: i32) -> i64 {
    unsafe {
        match kind {
            0 => i64::from(retired::get4c((*info).stream)),
            1 => i64::from(retired::get2c((*info).stream)),
            2 => i64::from(retired::getc((*info).stream)),
            _ => retired::get8ctime((*info).stream),
        }
    }
}
/// # Safety
/// Output has size writable bytes. A short/error read zeros the entire requested span as Native does.
pub unsafe fn read(info: *mut BufferInfo, bytes: *mut u8, size: usize) -> bool {
    unsafe {
        let success = retired::fread(bytes.cast(), size, 1, (*info).stream) == 1;
        if !success && size > 0 {
            ptr::write_bytes(bytes, 0, size);
        }
        success
    }
}
/// # Safety
/// Stream is readable and newly allocated string remains Native-owned, including the zero-length result.
pub unsafe fn read_string(info: *mut BufferInfo, len: usize) -> *mut u8 {
    unsafe {
        let allocation = retired::reovim_storage_undo_host.allocation();
        let text = allocation::reovim_xmallocz(len, allocation).cast::<u8>();
        if len > 0 && !read(info, text, len) {
            allocation::reovim_xfree(text.cast(), allocation);
            ptr::null_mut()
        } else {
            text
        }
    }
}
/// # Safety
/// Position fields are serialized as truncated unsigned big-endian 32-bit numbers.
pub unsafe fn serialize_position(info: *mut BufferInfo, pos: Position) {
    unsafe {
        for n in [pos.line, pos.col, pos.extra] {
            write_number(info, n as u64, 4);
        }
    }
}
/// # Safety
/// Position storage is writable; negative/EOF coordinates clamp to zero in the original read order.
pub unsafe fn unserialize_position(info: *mut BufferInfo, pos: *mut Position) {
    unsafe {
        (*pos).line = (read_number(info, 0) as i32).max(0);
        (*pos).col = (read_number(info, 0) as i32).max(0);
        (*pos).extra = (read_number(info, 0) as i32).max(0);
    }
}
/// # Safety
/// Visual state is initialized and stream is writable; failures do not skip subsequent original writes.
pub unsafe fn serialize_visual(info: *mut BufferInfo, visual: *mut Visual) {
    unsafe {
        serialize_position(info, (*visual).start);
        serialize_position(info, (*visual).end);
        write_number(info, (*visual).mode as u64, 4);
        write_number(info, (*visual).column as u64, 4);
    }
}
/// # Safety
/// Visual state is writable and Native EOF/signed coordinate policies are preserved.
pub unsafe fn unserialize_visual(info: *mut BufferInfo, visual: *mut Visual) {
    unsafe {
        unserialize_position(info, &raw mut (*visual).start);
        unserialize_position(info, &raw mut (*visual).end);
        (*visual).mode = read_number(info, 0) as i32;
        (*visual).column = read_number(info, 0) as i32;
    }
}
