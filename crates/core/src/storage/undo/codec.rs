//! Persistent undo records share scalar encoding and Native allocation ownership.
use super::{io::*, retired, *};
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Extmark {
    pub kind: i32,
    pub data: [u64; 6],
}
unsafe fn number(b: *mut BufferInfo, n: i64, length: usize) -> bool {
    unsafe { write_number(b, n as u64, length) }
}
unsafe fn read_i32(b: *mut BufferInfo, kind: i32) -> i32 {
    unsafe { read_number(b, kind) as i32 }
}
/// # Safety
/// Initialized buffer and writable Native stream; the supplied hash has 32 bytes.
pub unsafe fn serialize_buffer(b: *mut BufferInfo, hash: *mut u8) -> bool {
    unsafe {
        let u = &retired::reovim_storage_undo_host;
        let buffer = (*b).buffer;
        let mut magic = *b"Vim\x9fUnDo\xe5";
        if !write(b, magic.as_mut_ptr(), magic.len()) {
            return false;
        }
        number(b, 3, 2);
        if !write(b, hash, 32) {
            return false;
        }
        number(b, i64::from((*state(buffer, u)).count), 4);
        let text = *field::<*mut u8>(buffer, u.saved_line);
        let len = if text.is_null() { 0 } else { string_len(text) };
        number(b, len as i64, 4);
        if len > 0 && !write(b, text, len) {
            return false;
        }
        number(b, i64::from(*field::<i32>(buffer, u.saved_number)), 4);
        number(b, i64::from(*field::<i32>(buffer, u.saved_column)), 4);
        for offset in [u.oldest, u.newest, u.current] {
            write_header_pointer(b, *field::<*mut Header>(buffer, offset));
        }
        for offset in [u.count, retired::B_U_SEQ_LAST, retired::B_U_SEQ_CUR] {
            number(b, i64::from(*field::<i32>(buffer, offset)), 4);
        }
        number(b, *field::<i64>(buffer, retired::B_U_TIME_CUR), 8);
        number(b, 4, 1);
        number(b, 1, 1);
        number(b, i64::from(*field::<i32>(buffer, u.save_last)), 4);
        number(b, 0, 1);
        true
    }
}
/// # Safety
/// Entry owns its initialized line array; stream is writable.
unsafe fn serialize_entry(b: *mut BufferInfo, e: *mut Entry) -> bool {
    unsafe {
        for n in [(*e).top, (*e).bottom, (*e).line_count, (*e).size] {
            number(b, i64::from(n), 4);
        }
        for i in 0..(*e).size as usize {
            let line = *(*e).lines.add(i);
            let len = string_len(line);
            if !number(b, len as i64, 4) || (len > 0 && !write(b, line, len)) {
                return false;
            }
        }
        true
    }
}
/// # Safety
/// Readable stream; error output is writable and filename is terminated.
unsafe fn unserialize_entry(b: *mut BufferInfo, error: *mut bool, name: *const u8) -> *mut Entry {
    unsafe {
        let u = &retired::reovim_storage_undo_host;
        let e = allocation::reovim_xcalloc(1, size_of::<Entry>(), u.allocation).cast::<Entry>();
        if u.entry_magic != usize::MAX {
            *field::<i32>(e.cast(), u.entry_magic) = 0xabc123;
        }
        (*e).top = read_i32(b, 0);
        (*e).bottom = read_i32(b, 0);
        (*e).line_count = read_i32(b, 0);
        (*e).size = read_i32(b, 0);
        if (*e).size > 0 && ((*e).size as usize) < usize::MAX / size_of::<*mut u8>() {
            (*e).lines =
                allocation::reovim_xcalloc((*e).size as usize, size_of::<*mut u8>(), u.allocation)
                    .cast();
        }
        for i in 0..(*e).size as usize {
            let len = read_i32(b, 0);
            let line = if len >= 0 {
                read_string(b, len as usize)
            } else {
                retired::reovim_undo_native_corruption(c"line length".as_ptr().cast(), name);
                ptr::null_mut()
            };
            if line.is_null() {
                *error = true;
                return e;
            }
            *(*e).lines.add(i) = line;
        }
        e
    }
}
/// # Safety
/// Extmark payload uses the Native 48-byte splice/move record layout.
unsafe fn serialize_extmark(b: *mut BufferInfo, e: *const Extmark) -> bool {
    unsafe {
        if (*e).kind == 0 || (*e).kind == 1 {
            number(b, 0xf518, 2);
            number(b, i64::from((*e).kind), 4);
            return write(b, ptr::addr_of!((*e).data).cast_mut().cast(), 48);
        }
        true
    }
}
/// # Safety
/// Readable stream and writable error flag; successful record is Native-owned.
unsafe fn unserialize_extmark(
    b: *mut BufferInfo,
    error: *mut bool,
    _name: *const u8,
) -> *mut Extmark {
    unsafe {
        let u = &retired::reovim_storage_undo_host;
        let e = allocation::reovim_xmalloc(size_of::<Extmark>(), u.allocation).cast::<Extmark>();
        (*e).kind = read_i32(b, 0);
        if ((*e).kind == 0 || (*e).kind == 1) && read(b, ptr::addr_of_mut!((*e).data).cast(), 48) {
            return e;
        }
        allocation::reovim_xfree(e.cast(), u.allocation);
        *error = true;
        ptr::null_mut()
    }
}
/// # Safety
/// Header and linked entry/extmark arrays are initialized; stream is writable.
pub unsafe fn serialize_header(b: *mut BufferInfo, e: *mut Header) -> bool {
    unsafe {
        if !number(b, 0x5fd0, 2) {
            return false;
        }
        for link in [
            (*e).next,
            (*e).previous,
            (*e).alternate,
            (*e).alternate_previous,
        ] {
            write_header_pointer(b, link.pointer);
        }
        number(b, i64::from((*e).sequence), 4);
        serialize_position(b, (*e).cursor);
        number(b, i64::from((*e).cursor_column), 4);
        number(b, i64::from((*e).flags), 2);
        for mark in &(*e).marks {
            serialize_position(b, mark.position);
        }
        serialize_visual(b, &raw mut (*e).visual);
        number(b, (*e).time, 8);
        number(b, 4, 1);
        number(b, 1, 1);
        number(b, i64::from((*e).save_number), 4);
        number(b, 0, 1);
        let mut entry = (*e).entry;
        while !entry.is_null() {
            number(b, 0xf518, 2);
            if !serialize_entry(b, entry) {
                return false;
            }
            entry = (*entry).next;
        }
        number(b, 0x3581, 2);
        let v = &*ptr::addr_of!((*e).extmarks).cast::<Vector<Extmark>>();
        for i in 0..v.size {
            if !serialize_extmark(b, v.items.add(i)) {
                return false;
            }
        }
        number(b, 0x3581, 2);
        true
    }
}
/// # Safety
/// Native stream contains undo header records; returned tree remains Native-owned.
pub unsafe fn unserialize_header(b: *mut BufferInfo, name: *const u8) -> *mut Header {
    unsafe {
        let u = &retired::reovim_storage_undo_host;
        let e = allocation::reovim_xcalloc(1, size_of::<Header>(), u.allocation).cast::<Header>();
        if u.header_magic != usize::MAX {
            *field::<i32>(e.cast(), u.header_magic) = 0x18dade;
        }
        (*e).next.sequence = read_i32(b, 0);
        (*e).previous.sequence = read_i32(b, 0);
        (*e).alternate.sequence = read_i32(b, 0);
        (*e).alternate_previous.sequence = read_i32(b, 0);
        (*e).sequence = read_i32(b, 0);
        if (*e).sequence <= 0 {
            retired::reovim_undo_native_corruption(c"uh_seq".as_ptr().cast(), name);
            allocation::reovim_xfree(e.cast(), u.allocation);
            return ptr::null_mut();
        }
        unserialize_position(b, &raw mut (*e).cursor);
        (*e).cursor_column = read_i32(b, 0);
        (*e).flags = read_i32(b, 1);
        let timestamp = retired::os_time();
        for mark in &mut (*e).marks {
            unserialize_position(b, &raw mut mark.position);
            mark.timestamp = timestamp;
            mark.number = 0;
        }
        unserialize_visual(b, &raw mut (*e).visual);
        (*e).time = read_number(b, 3);
        loop {
            let mut len = read_i32(b, 2);
            if len == -1 {
                retired::reovim_undo_native_corruption(c"truncated".as_ptr().cast(), name);
                reovim_undo_free_header_data(e, u);
                return ptr::null_mut();
            }
            if len == 0 {
                break;
            }
            if read_i32(b, 2) == 1 {
                (*e).save_number = read_i32(b, 0);
            } else {
                while {
                    len -= 1;
                    len >= 0
                } {
                    read_i32(b, 2);
                }
            }
        }
        let mut last: *mut Entry = ptr::null_mut();
        let mut marker = read_i32(b, 1);
        while marker == 0xf518 {
            let mut error = false;
            let entry = unserialize_entry(b, &raw mut error, name);
            if last.is_null() {
                (*e).entry = entry;
            } else {
                (*last).next = entry;
            }
            last = entry;
            if entry.is_null() || error {
                reovim_undo_free_header_data(e, u);
                return ptr::null_mut();
            }
            marker = read_i32(b, 1);
        }
        if marker != 0x3581 {
            retired::reovim_undo_native_corruption(c"entry end".as_ptr().cast(), name);
            reovim_undo_free_header_data(e, u);
            return ptr::null_mut();
        }
        let v = &mut *ptr::addr_of_mut!((*e).extmarks).cast::<Vector<Extmark>>();
        marker = read_i32(b, 1);
        while marker == 0xf518 {
            let mut error = false;
            let extmark = unserialize_extmark(b, &raw mut error, name);
            if error {
                // Preserve Native's failure ownership: this path frees the vector and record only.
                allocation::reovim_xfree(v.items.cast(), u.allocation);
                allocation::reovim_xfree(extmark.cast(), u.allocation);
                return ptr::null_mut();
            }
            if v.size == v.capacity {
                v.capacity = if v.capacity == 0 { 8 } else { v.capacity * 2 };
                v.items = allocation::reovim_xrealloc(
                    v.items.cast(),
                    v.capacity * size_of::<Extmark>(),
                    u.allocation,
                )
                .cast();
            }
            ptr::copy_nonoverlapping(extmark, v.items.add(v.size), 1);
            v.size += 1;
            allocation::reovim_xfree(extmark.cast(), u.allocation);
            marker = read_i32(b, 1);
        }
        if marker != 0x3581 {
            retired::reovim_undo_native_corruption(c"entry end".as_ptr().cast(), name);
            reovim_undo_free_header_data(e, u);
            return ptr::null_mut();
        }
        e
    }
}
