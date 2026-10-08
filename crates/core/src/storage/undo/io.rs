//! Persistent-undo scalar/position encoding operates on Native FILE streams.
use super::*;
#[repr(C)]
pub struct BufferInfo {
    pub buffer: *mut c_void,
    pub stream: *mut c_void,
}
#[repr(C)]
pub struct IoHost {
    pub undo: *const UndoHost,
    pub write: unsafe extern "C" fn(*const c_void, usize, usize, *mut c_void) -> usize,
    pub read: unsafe extern "C" fn(*mut c_void, usize, usize, *mut c_void) -> usize,
    pub byte: unsafe extern "C" fn(*mut c_void) -> i32,
    pub short: unsafe extern "C" fn(*mut c_void) -> i32,
    pub word: unsafe extern "C" fn(*mut c_void) -> i32,
    pub time: unsafe extern "C" fn(*mut c_void) -> i64,
}
/// # Safety
/// Native stream accepts length readable bytes; fwrite item-count return is preserved even for length zero.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_undo_write(
    info: *mut BufferInfo,
    bytes: *mut u8,
    len: usize,
    host: *const IoHost,
) -> bool {
    unsafe { ((*host).write)(bytes.cast(), len, 1, (*info).stream) == 1 }
}
/// # Safety
/// Length is in 1..=8 as required by the Native fixed-size encoder.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_undo_write_number(
    info: *mut BufferInfo,
    number: u64,
    len: usize,
    host: *const IoHost,
) -> bool {
    unsafe {
        assert!(len > 0);
        let mut bytes = number.to_be_bytes();
        reovim_undo_write(info, bytes[8 - len..].as_mut_ptr(), len, host)
    }
}
/// # Safety
/// Header is NULL or has a nonnegative sequence number; stream is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_undo_write_header_pointer(
    info: *mut BufferInfo,
    header: *mut Header,
    host: *const IoHost,
) {
    unsafe {
        assert!(header.is_null() || (*header).sequence >= 0);
        reovim_undo_write_number(
            info,
            if header.is_null() {
                0
            } else {
                (*header).sequence as u64
            },
            4,
            host,
        );
    }
}
/// # Safety
/// Stream is readable; kind identifies the original get4c/get2c/getc/get8ctime primitive.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_undo_read_number(
    info: *mut BufferInfo,
    kind: i32,
    host: *const IoHost,
) -> i64 {
    unsafe {
        let h = &*host;
        match kind {
            0 => i64::from((h.word)((*info).stream)),
            1 => i64::from((h.short)((*info).stream)),
            2 => i64::from((h.byte)((*info).stream)),
            _ => (h.time)((*info).stream),
        }
    }
}
/// # Safety
/// Output has size writable bytes. A short/error read zeros the entire requested span as Native does.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_undo_read(
    info: *mut BufferInfo,
    bytes: *mut u8,
    size: usize,
    host: *const IoHost,
) -> bool {
    unsafe {
        let success = ((*host).read)(bytes.cast(), size, 1, (*info).stream) == 1;
        if !success && size > 0 {
            ptr::write_bytes(bytes, 0, size);
        }
        success
    }
}
/// # Safety
/// Stream is readable and newly allocated string remains Native-owned, including the zero-length result.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_undo_read_string(
    info: *mut BufferInfo,
    len: usize,
    host: *const IoHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        let allocation = (*h.undo).allocation;
        let text = allocation::reovim_xmallocz(len, allocation).cast::<u8>();
        if len > 0 && !reovim_undo_read(info, text, len, h) {
            allocation::reovim_xfree(text.cast(), allocation);
            ptr::null_mut()
        } else {
            text
        }
    }
}
/// # Safety
/// Position fields are serialized as truncated unsigned big-endian 32-bit numbers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_undo_serialize_position(
    info: *mut BufferInfo,
    pos: Position,
    host: *const IoHost,
) {
    unsafe {
        for n in [pos.line, pos.col, pos.extra] {
            reovim_undo_write_number(info, n as u64, 4, host);
        }
    }
}
/// # Safety
/// Position storage is writable; negative/EOF coordinates clamp to zero in the original read order.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_undo_unserialize_position(
    info: *mut BufferInfo,
    pos: *mut Position,
    host: *const IoHost,
) {
    unsafe {
        (*pos).line = (reovim_undo_read_number(info, 0, host) as i32).max(0);
        (*pos).col = (reovim_undo_read_number(info, 0, host) as i32).max(0);
        (*pos).extra = (reovim_undo_read_number(info, 0, host) as i32).max(0);
    }
}
/// # Safety
/// Visual state is initialized and stream is writable; failures do not skip subsequent original writes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_undo_serialize_visual(
    info: *mut BufferInfo,
    visual: *mut Visual,
    host: *const IoHost,
) {
    unsafe {
        reovim_undo_serialize_position(info, (*visual).start, host);
        reovim_undo_serialize_position(info, (*visual).end, host);
        reovim_undo_write_number(info, (*visual).mode as u64, 4, host);
        reovim_undo_write_number(info, (*visual).column as u64, 4, host);
    }
}
/// # Safety
/// Visual state is writable and Native EOF/signed coordinate policies are preserved.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_undo_unserialize_visual(
    info: *mut BufferInfo,
    visual: *mut Visual,
    host: *const IoHost,
) {
    unsafe {
        reovim_undo_unserialize_position(info, &raw mut (*visual).start, host);
        reovim_undo_unserialize_position(info, &raw mut (*visual).end, host);
        (*visual).mode = reovim_undo_read_number(info, 0, host) as i32;
        (*visual).column = reovim_undo_read_number(info, 0, host) as i32;
    }
}
