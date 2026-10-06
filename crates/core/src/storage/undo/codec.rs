//! Persistent undo records share scalar encoding and Native allocation ownership.
use super::{io::*, *};
#[repr(C)]
pub struct CodecHost {
    pub io: *const IoHost,
    pub sequence_last: usize,
    pub sequence_current: usize,
    pub time_current: usize,
    pub timestamp: unsafe extern "C" fn() -> u64,
    pub corruption: unsafe extern "C-unwind" fn(*const u8, *const u8),
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Extmark {
    pub kind: i32,
    pub data: [u64; 6],
}
unsafe fn number(b: *mut BufferInfo, n: i64, length: usize, h: &CodecHost) -> bool {
    unsafe { reovim_undo_write_number(b, n as u64, length, h.io) }
}
unsafe fn read(b: *mut BufferInfo, kind: i32, h: &CodecHost) -> i32 {
    unsafe { reovim_undo_read_number(b, kind, h.io) as i32 }
}
/// # Safety
/// Initialized buffer and writable Native stream; the supplied hash has 32 bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_undo_serialize_buffer(
    b: *mut BufferInfo,
    hash: *mut u8,
    host: *const CodecHost,
) -> bool {
    unsafe {
        let h = &*host;
        let u = &*(*h.io).undo;
        let buffer = (*b).buffer;
        let mut magic = *b"Vim\x9fUnDo\xe5";
        if !reovim_undo_write(b, magic.as_mut_ptr(), magic.len(), h.io) {
            return false;
        }
        number(b, 3, 2, h);
        if !reovim_undo_write(b, hash, 32, h.io) {
            return false;
        }
        number(b, i64::from((*state(buffer, u)).count), 4, h);
        let text = *field::<*mut u8>(buffer, u.saved_line);
        let len = if text.is_null() { 0 } else { string_len(text) };
        number(b, len as i64, 4, h);
        if len > 0 && !reovim_undo_write(b, text, len, h.io) {
            return false;
        }
        number(b, i64::from(*field::<i32>(buffer, u.saved_number)), 4, h);
        number(b, i64::from(*field::<i32>(buffer, u.saved_column)), 4, h);
        for offset in [u.oldest, u.newest, u.current] {
            reovim_undo_write_header_pointer(b, *field::<*mut Header>(buffer, offset), h.io);
        }
        for offset in [u.count, h.sequence_last, h.sequence_current] {
            number(b, i64::from(*field::<i32>(buffer, offset)), 4, h);
        }
        number(b, *field::<i64>(buffer, h.time_current), 8, h);
        number(b, 4, 1, h);
        number(b, 1, 1, h);
        number(b, i64::from(*field::<i32>(buffer, u.save_last)), 4, h);
        number(b, 0, 1, h);
        true
    }
}
/// # Safety
/// Entry owns its initialized line array; stream is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_undo_serialize_entry(
    b: *mut BufferInfo,
    e: *mut Entry,
    host: *const CodecHost,
) -> bool {
    unsafe {
        let h = &*host;
        for n in [(*e).top, (*e).bottom, (*e).line_count, (*e).size] {
            number(b, i64::from(n), 4, h);
        }
        for i in 0..(*e).size as usize {
            let line = *(*e).lines.add(i);
            let len = string_len(line);
            if !number(b, len as i64, 4, h) || (len > 0 && !reovim_undo_write(b, line, len, h.io)) {
                return false;
            }
        }
        true
    }
}
/// # Safety
/// Readable stream; error output is writable and filename is terminated.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_undo_unserialize_entry(
    b: *mut BufferInfo,
    error: *mut bool,
    name: *const u8,
    host: *const CodecHost,
) -> *mut Entry {
    unsafe {
        let h = &*host;
        let u = &*(*h.io).undo;
        let e = allocation::reovim_xcalloc(1, size_of::<Entry>(), u.allocation).cast::<Entry>();
        if u.entry_magic != usize::MAX {
            *field::<i32>(e.cast(), u.entry_magic) = 0xabc123;
        }
        (*e).top = read(b, 0, h);
        (*e).bottom = read(b, 0, h);
        (*e).line_count = read(b, 0, h);
        (*e).size = read(b, 0, h);
        if (*e).size > 0 && ((*e).size as usize) < usize::MAX / size_of::<*mut u8>() {
            (*e).lines =
                allocation::reovim_xcalloc((*e).size as usize, size_of::<*mut u8>(), u.allocation)
                    .cast();
        }
        for i in 0..(*e).size as usize {
            let len = read(b, 0, h);
            let line = if len >= 0 {
                reovim_undo_read_string(b, len as usize, h.io)
            } else {
                (h.corruption)(c"line length".as_ptr().cast(), name);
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_undo_serialize_extmark(
    b: *mut BufferInfo,
    e: *const Extmark,
    host: *const CodecHost,
) -> bool {
    unsafe {
        let h = &*host;
        if (*e).kind == 0 || (*e).kind == 1 {
            number(b, 0xf518, 2, h);
            number(b, i64::from((*e).kind), 4, h);
            return reovim_undo_write(b, ptr::addr_of!((*e).data).cast_mut().cast(), 48, h.io);
        }
        true
    }
}
/// # Safety
/// Readable stream and writable error flag; successful record is Native-owned.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_undo_unserialize_extmark(
    b: *mut BufferInfo,
    error: *mut bool,
    _name: *const u8,
    host: *const CodecHost,
) -> *mut Extmark {
    unsafe {
        let h = &*host;
        let u = &*(*h.io).undo;
        let e = allocation::reovim_xmalloc(size_of::<Extmark>(), u.allocation).cast::<Extmark>();
        (*e).kind = read(b, 0, h);
        if ((*e).kind == 0 || (*e).kind == 1)
            && reovim_undo_read(b, ptr::addr_of_mut!((*e).data).cast(), 48, h.io)
        {
            return e;
        }
        allocation::reovim_xfree(e.cast(), u.allocation);
        *error = true;
        ptr::null_mut()
    }
}
/// # Safety
/// Header and linked entry/extmark arrays are initialized; stream is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_undo_serialize_header(
    b: *mut BufferInfo,
    e: *mut Header,
    host: *const CodecHost,
) -> bool {
    unsafe {
        let h = &*host;
        if !number(b, 0x5fd0, 2, h) {
            return false;
        }
        for link in [
            (*e).next,
            (*e).previous,
            (*e).alternate,
            (*e).alternate_previous,
        ] {
            reovim_undo_write_header_pointer(b, link.pointer, h.io);
        }
        number(b, i64::from((*e).sequence), 4, h);
        reovim_undo_serialize_position(b, (*e).cursor, h.io);
        number(b, i64::from((*e).cursor_column), 4, h);
        number(b, i64::from((*e).flags), 2, h);
        for mark in &(*e).marks {
            reovim_undo_serialize_position(b, mark.position, h.io);
        }
        reovim_undo_serialize_visual(b, &raw mut (*e).visual, h.io);
        number(b, (*e).time, 8, h);
        number(b, 4, 1, h);
        number(b, 1, 1, h);
        number(b, i64::from((*e).save_number), 4, h);
        number(b, 0, 1, h);
        let mut entry = (*e).entry;
        while !entry.is_null() {
            number(b, 0xf518, 2, h);
            if !reovim_undo_serialize_entry(b, entry, h) {
                return false;
            }
            entry = (*entry).next;
        }
        number(b, 0x3581, 2, h);
        let v = &*ptr::addr_of!((*e).extmarks).cast::<Vector<Extmark>>();
        for i in 0..v.size {
            if !reovim_undo_serialize_extmark(b, v.items.add(i), h) {
                return false;
            }
        }
        number(b, 0x3581, 2, h);
        true
    }
}
/// # Safety
/// Native stream contains undo header records; returned tree remains Native-owned.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_undo_unserialize_header(
    b: *mut BufferInfo,
    name: *const u8,
    host: *const CodecHost,
) -> *mut Header {
    unsafe {
        let h = &*host;
        let u = &*(*h.io).undo;
        let e = allocation::reovim_xcalloc(1, size_of::<Header>(), u.allocation).cast::<Header>();
        if u.header_magic != usize::MAX {
            *field::<i32>(e.cast(), u.header_magic) = 0x18dade;
        }
        (*e).next.sequence = read(b, 0, h);
        (*e).previous.sequence = read(b, 0, h);
        (*e).alternate.sequence = read(b, 0, h);
        (*e).alternate_previous.sequence = read(b, 0, h);
        (*e).sequence = read(b, 0, h);
        if (*e).sequence <= 0 {
            (h.corruption)(c"uh_seq".as_ptr().cast(), name);
            allocation::reovim_xfree(e.cast(), u.allocation);
            return ptr::null_mut();
        }
        reovim_undo_unserialize_position(b, &raw mut (*e).cursor, h.io);
        (*e).cursor_column = read(b, 0, h);
        (*e).flags = read(b, 1, h);
        let timestamp = (h.timestamp)();
        for mark in &mut (*e).marks {
            reovim_undo_unserialize_position(b, &raw mut mark.position, h.io);
            mark.timestamp = timestamp;
            mark.number = 0;
        }
        reovim_undo_unserialize_visual(b, &raw mut (*e).visual, h.io);
        (*e).time = reovim_undo_read_number(b, 3, h.io);
        loop {
            let mut len = read(b, 2, h);
            if len == -1 {
                (h.corruption)(c"truncated".as_ptr().cast(), name);
                reovim_undo_free_header_data(e, u);
                return ptr::null_mut();
            }
            if len == 0 {
                break;
            }
            if read(b, 2, h) == 1 {
                (*e).save_number = read(b, 0, h);
            } else {
                while {
                    len -= 1;
                    len >= 0
                } {
                    read(b, 2, h);
                }
            }
        }
        let mut last: *mut Entry = ptr::null_mut();
        let mut marker = read(b, 1, h);
        while marker == 0xf518 {
            let mut error = false;
            let entry = reovim_undo_unserialize_entry(b, &raw mut error, name, h);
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
            marker = read(b, 1, h);
        }
        if marker != 0x3581 {
            (h.corruption)(c"entry end".as_ptr().cast(), name);
            reovim_undo_free_header_data(e, u);
            return ptr::null_mut();
        }
        let v = &mut *ptr::addr_of_mut!((*e).extmarks).cast::<Vector<Extmark>>();
        marker = read(b, 1, h);
        while marker == 0xf518 {
            let mut error = false;
            let extmark = reovim_undo_unserialize_extmark(b, &raw mut error, name, h);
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
            marker = read(b, 1, h);
        }
        if marker != 0x3581 {
            (h.corruption)(c"entry end".as_ptr().cast(), name);
            reovim_undo_free_header_data(e, u);
            return ptr::null_mut();
        }
        e
    }
}
