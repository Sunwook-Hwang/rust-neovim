//! Persistent undo records share scalar encoding and Native allocation ownership.
use super::{io::*, retired, *};

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Extmark {
    pub kind: i32,
    pub data: [u64; 6],
}

/// Converts an `Extmark`'s 6x `u64` payload into its 48-byte native-endian representation.
#[inline]
pub fn extmark_data_to_bytes(data: &[u64; 6]) -> [u8; 48] {
    let mut out = [0u8; 48];
    for (chunk, &word) in out.as_chunks_mut::<8>().0.iter_mut().zip(data.iter()) {
        *chunk = word.to_ne_bytes();
    }
    out
}

/// Reconstructs an `Extmark`'s 6x `u64` payload from 48 native-endian bytes.
#[inline]
pub fn extmark_data_from_bytes(bytes: &[u8; 48]) -> [u64; 6] {
    let mut data = [0u64; 6];
    for (word, chunk) in data.iter_mut().zip(bytes.as_chunks::<8>().0) {
        *word = u64::from_ne_bytes(*chunk);
    }
    data
}

/// Serializes a splice/move extmark record (kinds 0 and 1); unknown kinds are ignored.
pub fn serialize_extmark(stream: &mut BufferInfo, extmark: &Extmark) -> bool {
    if extmark.kind == 0 || extmark.kind == 1 {
        stream.write_i64(i64::from(ENTRY_MAGIC), 2);
        stream.write_i64(i64::from(extmark.kind), 4);
        let payload = extmark_data_to_bytes(&extmark.data);
        return stream.write_bytes(&payload);
    }
    true
}

/// Deserializes a splice/move extmark record by value, returning `None` on invalid kind or EOF.
pub fn decode_extmark(stream: &mut BufferInfo) -> Option<Extmark> {
    let kind = stream.read_i32(NumberWidth::U32);
    if kind == 0 || kind == 1 {
        let mut payload = [0u8; 48];
        if stream.read_exact_or_zero(&mut payload) {
            return Some(Extmark {
                kind,
                data: extmark_data_from_bytes(&payload),
            });
        }
    }
    None
}

/// Reads the TLV extra-fields section of an undo header, returning `Some(save_number)` or `None`
/// if the stream is truncated before the zero terminator.
pub fn read_header_extra_fields(stream: &mut BufferInfo) -> Option<i32> {
    let mut save_number = 0;
    loop {
        let mut len = stream.read_i32(NumberWidth::U8);
        if len == -1 {
            return None;
        }
        if len == 0 {
            return Some(save_number);
        }
        if stream.read_i32(NumberWidth::U8) == 1 {
            save_number = stream.read_i32(NumberWidth::U32);
        } else {
            while {
                len -= 1;
                len >= 0
            } {
                stream.read_i32(NumberWidth::U8);
            }
        }
    }
}

pub fn serialize_buffer(b: &mut BufferInfo, hash: &[u8; 32]) -> bool {
    let buffer = b.buffer;
    if !b.write_bytes(&MAGIC) {
        return false;
    }
    b.write_i64(i64::from(VERSION), 2);
    if !b.write_bytes(hash) {
        return false;
    }
    // SAFETY: Caller guarantees `b.buffer` is a live `buf_T*` with initialized undo and memline
    // fields, and `U_LINE_PTR` is either null or a NUL-terminated string.
    let snap = unsafe {
        let buf = BufferRef::from_raw_unchecked(buffer);
        let text = buf.read(buf::U_LINE_PTR);
        let line_bytes = if text.is_null() {
            &[][..]
        } else {
            core::slice::from_raw_parts(text, string_len(text))
        };
        let head_seq = |p: *mut c_void| {
            let p = p.cast::<Header>();
            if p.is_null() {
                None
            } else {
                Some((*p).sequence)
            }
        };
        (
            (*state(buffer)).count,
            line_bytes,
            buf.read(buf::U_LINE_LNUM),
            buf.read(buf::U_LINE_COLNR),
            [
                head_seq(buf.read(buf::U_OLDHEAD)),
                head_seq(buf.read(buf::U_NEWHEAD)),
                head_seq(buf.read(buf::U_CURHEAD)),
            ],
            buf.read(buf::U_NUMHEAD),
            buf.read(buf::U_SEQ_LAST),
            buf.read(buf::U_SEQ_CUR),
            buf.read(buf::U_TIME_CUR),
            buf.read(buf::U_SAVE_NR_LAST),
        )
    };
    let (
        line_count,
        saved_line_bytes,
        u_line_lnum,
        u_line_colnr,
        head_seqs,
        numhead,
        seq_last,
        seq_cur,
        time_cur,
        save_nr_last,
    ) = snap;
    b.write_i64(i64::from(line_count), 4);
    b.write_i64(saved_line_bytes.len() as i64, 4);
    if !saved_line_bytes.is_empty() && !b.write_bytes(saved_line_bytes) {
        return false;
    }
    b.write_i64(i64::from(u_line_lnum), 4);
    b.write_i64(i64::from(u_line_colnr), 4);
    for seq in head_seqs {
        b.write_header_sequence(seq);
    }
    for n in [numhead, seq_last, seq_cur] {
        b.write_i64(i64::from(n), 4);
    }
    b.write_i64(time_cur, 8);
    b.write_i64(4, 1);
    b.write_i64(1, 1);
    b.write_i64(i64::from(save_nr_last), 4);
    b.write_i64(0, 1);
    true
}

/// # Safety
/// Entry owns its initialized line array; stream is writable.
unsafe fn serialize_entry(b: &mut BufferInfo, e: *const Entry) -> bool {
    // SAFETY: Caller guarantees `e` is a valid `Entry` owning `e.size` NUL-terminated line
    // pointers in `e.lines` (when `e.size > 0`).
    unsafe {
        for n in [(*e).top, (*e).bottom, (*e).line_count, (*e).size] {
            b.write_i64(i64::from(n), 4);
        }
        let count = (*e).size.max(0) as usize;
        let lines = if count == 0 {
            &[][..]
        } else {
            core::slice::from_raw_parts((*e).lines, count)
        };
        for &line in lines {
            let len = string_len(line);
            let bytes = core::slice::from_raw_parts(line, len);
            if !b.write_i64(len as i64, 4) || (!bytes.is_empty() && !b.write_bytes(bytes)) {
                return false;
            }
        }
        true
    }
}

/// Reads one entry record from `b` into a fresh Native allocation; `name` labels corruption
/// reports. Sets `*error` (and returns the partial entry) when a saved line cannot be read.
fn unserialize_entry(b: &mut BufferInfo, error: &mut bool, name: &CStr) -> *mut Entry {
    // SAFETY: `reovim_xcalloc` allocates zeroed Native storage for `Entry` and its `size` line
    // slots, and only that fresh storage is written; `name` is a NUL-terminated `CStr`.
    unsafe {
        let e = allocation::reovim_xcalloc(1, size_of::<Entry>()).cast::<Entry>();
        (*e).top = b.read_i32(NumberWidth::U32);
        (*e).bottom = b.read_i32(NumberWidth::U32);
        (*e).line_count = b.read_i32(NumberWidth::U32);
        (*e).size = b.read_i32(NumberWidth::U32);
        if (*e).size > 0 && ((*e).size as usize) < usize::MAX / size_of::<*mut u8>() {
            (*e).lines =
                allocation::reovim_xcalloc((*e).size as usize, size_of::<*mut u8>()).cast();
        }
        let count = (*e).size.max(0) as usize;
        if count > 0 {
            let lines = core::slice::from_raw_parts_mut((*e).lines, count);
            for slot in lines {
                let len = b.read_i32(NumberWidth::U32);
                let line = if len >= 0 {
                    b.read_string(len as usize)
                } else {
                    retired::reovim_undo_native_corruption(
                        c"line length".as_ptr().cast(),
                        name.as_ptr().cast(),
                    );
                    ptr::null_mut()
                };
                if line.is_null() {
                    *error = true;
                    return e;
                }
                *slot = line;
            }
        }
        e
    }
}

/// # Safety
/// Header and linked entry/extmark arrays are initialized; stream is writable.
pub unsafe fn serialize_header(b: &mut BufferInfo, e: *const Header) -> bool {
    if !b.write_i64(i64::from(HEADER_MAGIC), 2) {
        return false;
    }
    // SAFETY: Caller guarantees `e` is a valid `Header` with valid link pointers, entry chain,
    // and extmark vector.
    unsafe {
        for link in [
            (*e).next,
            (*e).previous,
            (*e).alternate,
            (*e).alternate_previous,
        ] {
            let seq = if link.pointer.is_null() {
                None
            } else {
                Some((*link.pointer).sequence)
            };
            b.write_header_sequence(seq);
        }
        b.write_i64(i64::from((*e).sequence), 4);
        b.serialize_position((*e).cursor);
        b.write_i64(i64::from((*e).cursor_column), 4);
        b.write_i64(i64::from((*e).flags), 2);
        for mark in &(*e).marks {
            b.serialize_position(mark.position);
        }
        b.serialize_visual((*e).visual);
        b.write_i64((*e).time, 8);
        b.write_i64(4, 1);
        b.write_i64(1, 1);
        b.write_i64(i64::from((*e).save_number), 4);
        b.write_i64(0, 1);
        let mut entry = (*e).entry;
        while !entry.is_null() {
            b.write_i64(i64::from(ENTRY_MAGIC), 2);
            if !serialize_entry(b, entry) {
                return false;
            }
            entry = (*entry).next;
        }
        b.write_i64(i64::from(ENTRY_END_MAGIC), 2);
        let v = &*ptr::addr_of!((*e).extmarks).cast::<Vector<Extmark>>();
        let extmarks = if v.size == 0 {
            &[][..]
        } else {
            core::slice::from_raw_parts(v.items, v.size)
        };
        for extmark in extmarks {
            if !serialize_extmark(b, extmark) {
                return false;
            }
        }
        b.write_i64(i64::from(ENTRY_END_MAGIC), 2);
        true
    }
}

/// Reads one header record (with its entries and extmarks) from `b` into a fresh Native
/// allocation owned by the caller; `name` labels corruption reports. Returns null on error.
pub fn unserialize_header(b: &mut BufferInfo, name: &CStr) -> *mut Header {
    // SAFETY: Allocates a zeroed Native `Header`, writes only that fresh storage and the entries
    // and extmark vector it owns, and frees partial allocations on any corruption/EOF error;
    // `name` is a NUL-terminated `CStr`.
    unsafe {
        let e = allocation::reovim_xcalloc(1, size_of::<Header>()).cast::<Header>();
        (*e).next.sequence = b.read_i32(NumberWidth::U32);
        (*e).previous.sequence = b.read_i32(NumberWidth::U32);
        (*e).alternate.sequence = b.read_i32(NumberWidth::U32);
        (*e).alternate_previous.sequence = b.read_i32(NumberWidth::U32);
        (*e).sequence = b.read_i32(NumberWidth::U32);
        if (*e).sequence <= 0 {
            retired::reovim_undo_native_corruption(c"uh_seq".as_ptr().cast(), name.as_ptr().cast());
            allocation::reovim_xfree(e.cast());
            return ptr::null_mut();
        }
        (*e).cursor = b.unserialize_position();
        (*e).cursor_column = b.read_i32(NumberWidth::U32);
        (*e).flags = b.read_i32(NumberWidth::U16);
        let timestamp = retired::os_time();
        for mark in &mut (*e).marks {
            mark.position = b.unserialize_position();
            mark.timestamp = timestamp;
            mark.number = 0;
        }
        (*e).visual = b.unserialize_visual();
        (*e).time = b.read_number(NumberWidth::I64Time);
        match read_header_extra_fields(b) {
            Some(save_number) => (*e).save_number = save_number,
            None => {
                retired::reovim_undo_native_corruption(
                    c"truncated".as_ptr().cast(),
                    name.as_ptr().cast(),
                );
                reovim_undo_free_header_data(e);
                return ptr::null_mut();
            }
        }
        let mut last: *mut Entry = ptr::null_mut();
        let mut marker = b.read_i32(NumberWidth::U16);
        while marker == ENTRY_MAGIC {
            let mut error = false;
            let entry = unserialize_entry(b, &mut error, name);
            if last.is_null() {
                (*e).entry = entry;
            } else {
                (*last).next = entry;
            }
            last = entry;
            if entry.is_null() || error {
                reovim_undo_free_header_data(e);
                return ptr::null_mut();
            }
            marker = b.read_i32(NumberWidth::U16);
        }
        if marker != ENTRY_END_MAGIC {
            retired::reovim_undo_native_corruption(
                c"entry end".as_ptr().cast(),
                name.as_ptr().cast(),
            );
            reovim_undo_free_header_data(e);
            return ptr::null_mut();
        }
        let v = &mut *ptr::addr_of_mut!((*e).extmarks).cast::<Vector<Extmark>>();
        marker = b.read_i32(NumberWidth::U16);
        while marker == ENTRY_MAGIC {
            let Some(extmark) = decode_extmark(b) else {
                // Preserve Native's failure ownership: this path frees the vector only.
                allocation::reovim_xfree(v.items.cast());
                return ptr::null_mut();
            };
            if v.size == v.capacity {
                v.capacity = if v.capacity == 0 { 8 } else { v.capacity * 2 };
                v.items =
                    allocation::reovim_xrealloc(v.items.cast(), v.capacity * size_of::<Extmark>())
                        .cast();
            }
            ptr::write(v.items.add(v.size), extmark);
            v.size += 1;
            marker = b.read_i32(NumberWidth::U16);
        }
        if marker != ENTRY_END_MAGIC {
            retired::reovim_undo_native_corruption(
                c"entry end".as_ptr().cast(),
                name.as_ptr().cast(),
            );
            reovim_undo_free_header_data(e);
            return ptr::null_mut();
        }
        e
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extmark_data_roundtrip() {
        let data = [0, 1, 0x0123_4567_89ab_cdef, u64::MAX, 0xdead_beef, 42];
        let bytes = extmark_data_to_bytes(&data);
        assert_eq!(extmark_data_from_bytes(&bytes), data);
    }
}
