//! ShaDa record payloads and the MessagePack stream framing used by :wshada and contexts.
use super::{history::*, snapshots::*, *};
use crate::{
    event::packer::{self, Buffer as Packer},
    filesystem::buffered::entry_file_flush,
    maps::{self, Set},
    os_time::reovim_os_time as os_time,
    value::{Value, control::clear::tv_clear, tv_copy},
};
use core::mem;
use reovim_expr::value::expression::evaluator::parser::encoding::retired::retired_encode_vim_to_msgpack;

#[repr(C)]
struct Additional {
    count: u32,
    size: u32,
    bytes: [u8; 0],
}

fn buffer_needs_flush(remaining: isize) -> bool {
    remaining < 36
}

fn encode_msgpack_bool(v: bool) -> u8 {
    0xc2 + u8::from(v)
}

/// Safe growable MessagePack byte encoder backed by `Vec<u8>`.
struct MsgPackVec(Vec<u8>);

impl MsgPackVec {
    fn new() -> Self {
        Self(Vec::with_capacity(64))
    }

    fn as_slice(&self) -> &[u8] {
        &self.0
    }

    fn write_raw(&mut self, bytes: &[u8]) {
        self.0.extend_from_slice(bytes);
    }

    fn write_str(&mut self, bytes: &[u8]) {
        let mut hdr = [0u8; 5];
        let n = packer::encode_string_header(bytes.len(), &mut hdr);
        self.0.extend_from_slice(&hdr[..n]);
        self.0.extend_from_slice(bytes);
    }

    fn write_bin(&mut self, bytes: &[u8]) {
        let mut hdr = [0u8; 5];
        let n = packer::encode_binary_header(bytes.len(), &mut hdr);
        self.0.extend_from_slice(&hdr[..n]);
        self.0.extend_from_slice(bytes);
    }

    fn write_uint(&mut self, value: u32) {
        let mut buf = [0u8; 9];
        let n = packer::encode_uint(value, &mut buf);
        self.0.extend_from_slice(&buf[..n]);
    }

    fn write_uint64(&mut self, value: u64) {
        let mut buf = [0u8; 9];
        let n = packer::encode_uint64(value, &mut buf);
        self.0.extend_from_slice(&buf[..n]);
    }

    fn write_int(&mut self, value: i64) {
        let mut buf = [0u8; 9];
        let n = packer::encode_integer(value, &mut buf);
        self.0.extend_from_slice(&buf[..n]);
    }

    fn write_bool(&mut self, value: bool) {
        self.0.push(encode_msgpack_bool(value));
    }

    fn write_map(&mut self, len: u32) {
        let mut hdr = [0u8; 5];
        let n = packer::encode_container_header(len, true, &mut hdr);
        self.0.extend_from_slice(&hdr[..n]);
    }

    fn write_array(&mut self, len: u32) {
        let mut hdr = [0u8; 5];
        let n = packer::encode_container_header(len, false, &mut hdr);
        self.0.extend_from_slice(&hdr[..n]);
    }
}

fn search_flag_entries(s: &Search) -> [(&'static [u8], bool, bool); 8] {
    [
        (b"sm", s.magic, true),
        (b"su", s.last, true),
        (b"sc", s.smartcase, false),
        (b"sl", s.has_offset, false),
        (b"se", s.at_end, false),
        (b"ss", s.substitute, false),
        (b"sh", s.highlight, false),
        (b"sb", s.backward, false),
    ]
}

fn search_map_len(s: &Search, extra: u32) -> u32 {
    let flags = search_flag_entries(s);
    1 + extra
        + u32::from(s.offset != 0)
        + flags
            .iter()
            .filter(|(_, value, default)| value != default)
            .count() as u32
}

fn register_map_len(r: &Register, extra: u32) -> u32 {
    2 + extra + u32::from(r.kind != 0) + u32::from(r.width != 0) + u32::from(r.unnamed)
}

fn mark_default_name(kind: i32) -> u8 {
    if kind == 7 || kind == 10 { b'"' } else { 0 }
}

fn mark_map_len(kind: i32, m: &Mark, extra: u32) -> u32 {
    let [line, col, _] = m.position;
    let default_name = mark_default_name(kind);
    1 + extra + u32::from(line != 1) + u32::from(col != 0) + u32::from(m.name != default_name)
}

fn buffer_map_len(pos: [i32; 3], extra: u32) -> u32 {
    let [line, col, _] = pos;
    1 + u32::from(line != 1) + u32::from(col != 0) + extra
}

fn format_var_description(name_with_nul: &[u8]) -> Vec<u8> {
    let mut description = Vec::with_capacity(b"variable g:".len() + name_with_nul.len());
    description.extend_from_slice(b"variable g:");
    description.extend_from_slice(name_with_nul);
    description
}

fn pack_within_limit(size: usize, limit: usize) -> bool {
    limit == 0 || size <= limit.wrapping_mul(1024)
}

fn pack_search_payload(
    out: &mut MsgPackVec,
    s: &Search,
    pattern: &[u8],
    extra_count: u32,
    extra_bytes: &[u8],
) {
    let flags = search_flag_entries(s);
    out.write_map(search_map_len(s, extra_count));
    out.write_str(b"sp");
    out.write_bin(pattern);
    for (name, value, default) in flags {
        if value != default {
            out.write_str(name);
            out.write_bool(value);
        }
    }
    if s.offset != 0 {
        out.write_str(b"so");
        out.write_int(s.offset);
    }
    out.write_raw(extra_bytes);
}

fn pack_history_payload(
    out: &mut MsgPackVec,
    kind: u8,
    text: &[u8],
    separator: u8,
    extra_count: u32,
    extra_bytes: &[u8],
) {
    let is_search = kind == 1;
    out.write_array(2 + u32::from(is_search) + extra_count);
    out.write_uint(u32::from(kind));
    out.write_bin(text);
    if is_search {
        out.write_uint(u32::from(separator));
    }
    out.write_raw(extra_bytes);
}

fn pack_register_payload(
    out: &mut MsgPackVec,
    r: &Register,
    lines: &[&[u8]],
    extra_count: u32,
    extra_bytes: &[u8],
) {
    out.write_map(register_map_len(r, extra_count));
    out.write_str(b"rc");
    out.write_array(lines.len() as u32);
    for line in lines {
        out.write_bin(line);
    }
    out.write_str(b"n");
    out.write_uint(u32::from(r.name));
    if r.kind != 0 {
        out.write_str(b"rt");
        out.write_uint(u32::from(r.kind as u8));
    }
    if r.width != 0 {
        out.write_str(b"rw");
        out.write_uint64(r.width as u64);
    }
    if r.unnamed {
        out.write_str(b"ru");
        out.write_bool(r.unnamed);
    }
    out.write_raw(extra_bytes);
}

fn pack_mark_payload(
    out: &mut MsgPackVec,
    kind: i32,
    m: &Mark,
    filename: &[u8],
    extra_count: u32,
    extra_bytes: &[u8],
) {
    let [line, col, _] = m.position;
    let default_name = mark_default_name(kind);
    out.write_map(mark_map_len(kind, m, extra_count));
    out.write_str(b"f");
    out.write_bin(filename);
    if line != 1 {
        out.write_str(b"l");
        out.write_int(i64::from(line));
    }
    if col != 0 {
        out.write_str(b"c");
        out.write_int(i64::from(col));
    }
    if m.name != default_name {
        out.write_str(b"n");
        out.write_uint(u32::from(m.name));
    }
    out.write_raw(extra_bytes);
}

fn pack_buffer_item(
    out: &mut MsgPackVec,
    pos: [i32; 3],
    filename: &[u8],
    extra_count: u32,
    extra_bytes: &[u8],
) {
    let [line, col, _] = pos;
    out.write_map(buffer_map_len(pos, extra_count));
    out.write_str(b"f");
    out.write_bin(filename);
    if line != 1 {
        out.write_str(b"l");
        out.write_uint64(line as u64);
    }
    if col != 0 {
        out.write_str(b"c");
        out.write_uint64(col as u64);
    }
    out.write_raw(extra_bytes);
}

fn encode_entry_header(kind: u64, timestamp: u64, payload_len: usize) -> MsgPackVec {
    let mut hdr = MsgPackVec(Vec::with_capacity(27));
    hdr.write_uint64(kind);
    hdr.write_uint64(timestamp);
    if payload_len > 0 {
        hdr.write_uint64(payload_len as u64);
    }
    hdr
}

unsafe fn additional_parts<'a>(p: Native) -> (u32, &'a [u8]) {
    // SAFETY: `p` is either null or points to a valid `Additional` header with `size` trailing bytes.
    unsafe {
        match p.cast::<Additional>().as_ref() {
            Some(a) => (
                a.count,
                core::slice::from_raw_parts(a.bytes.as_ptr(), a.size as usize),
            ),
            None => (0, &[]),
        }
    }
}

unsafe fn api_bytes<'a>(s: ApiString) -> &'a [u8] {
    if s.size == 0 || s.data.is_null() {
        &[]
    } else {
        // SAFETY: Non-empty `ApiString` carries `s.size` readable bytes at `s.data`.
        unsafe { core::slice::from_raw_parts(s.data, s.size) }
    }
}

unsafe extern "C" fn reovim_shada_flush_file_buffer(b: *mut Packer) {
    // SAFETY: `b` is a live file-backed `Packer` whose `data` points to its `File`.
    unsafe {
        let fd = (*b).data.cast::<File>();
        (*fd).write_pos = (*b).cursor;
        (*b).integer = i64::from(entry_file_flush(fd.cast()));
        (*b).cursor = (*fd).write_pos;
    }
}

pub(super) unsafe extern "C" fn reovim_shada_packer_buffer_for_file(fd: *mut File) -> Packer {
    // SAFETY: `fd` points to a valid `File` with a 4096-byte buffer and `write_pos` within it.
    unsafe {
        if buffer_needs_flush((*fd).buffer.add(4096).offset_from((*fd).write_pos)) {
            entry_file_flush(fd.cast());
        }
        Packer {
            start: (*fd).buffer,
            cursor: (*fd).write_pos,
            end: (*fd).buffer.add(4096),
            data: fd.cast(),
            integer: 0,
            flush: reovim_shada_flush_file_buffer,
        }
    }
}

fn str_bytes(s: &[u8]) -> ApiString {
    ApiString {
        data: s.as_ptr().cast_mut(),
        size: s.len(),
    }
}

pub(super) unsafe fn cstring(s: *const u8) -> ApiString {
    // SAFETY: Caller passes a valid NUL-terminated C string.
    unsafe { str_bytes(CStr::from_ptr(s.cast()).to_bytes()) }
}

unsafe fn pack_payload(out: &mut MsgPackVec, e: &mut Entry) -> bool {
    // SAFETY: `e` holds a valid union variant matching `e.kind` and valid NUL-terminated strings/slices.
    unsafe {
        let (extra_count, extra_bytes) = additional_parts(e.extra);
        match e.kind {
            -1 => {
                let u = e.data.unknown;
                if u.len > 0 && !u.bytes.is_null() {
                    out.write_raw(core::slice::from_raw_parts(u.bytes, u.len));
                }
            }
            1 => {
                let d = e.data.header;
                out.write_map(d.size as u32);
                for i in 0..d.size {
                    let pair = &*d.items.add(i);
                    out.write_str(api_bytes(pair.key));
                    match pair.value.kind {
                        4 => out.write_bin(api_bytes(pair.value.data.string)),
                        2 => out.write_int(pair.value.data.integer),
                        _ => std::process::abort(),
                    }
                }
            }
            2 => {
                let s = e.data.search;
                pack_search_payload(out, &s, api_bytes(s.pattern), extra_count, extra_bytes);
            }
            3 => {
                out.write_array(1 + extra_count);
                out.write_bin(CStr::from_ptr(e.data.substitution.cast()).to_bytes());
                out.write_raw(extra_bytes);
            }
            4 => {
                let h = e.data.history;
                let text = CStr::from_ptr(h.text.cast()).to_bytes();
                pack_history_payload(out, h.kind, text, h.separator, extra_count, extra_bytes);
            }
            5 => {
                let r = e.data.reg;
                let lines: Vec<&[u8]> = (0..r.count)
                    .map(|i| api_bytes(*r.contents.add(i)))
                    .collect();
                pack_register_payload(out, &r, &lines, extra_count, extra_bytes);
            }
            6 => {
                let var = &mut e.data.variable;
                let blob = var.value.kind == 10;
                let name_cstr = CStr::from_ptr(var.name.cast());
                out.write_array(2 + u32::from(blob) + extra_count);
                out.write_bin(name_cstr.to_bytes());
                let description = format_var_description(name_cstr.to_bytes_with_nul());
                let mut tmp = packer::reovim_rpc_packer_string_buffer();
                let ok = retired_encode_vim_to_msgpack(
                    (&raw mut tmp).cast(),
                    &raw mut var.value,
                    description.as_ptr(),
                ) != 0;
                let encoded = packer::reovim_rpc_packer_take_string(&mut tmp);
                if !ok {
                    xfree(encoded.data.cast());
                    semsg_fmt(
                        (retired::io().message)(Message::FailedVariable as i32).cast(),
                        &[FormatArg::Str(var.name)],
                    );
                    return false;
                }
                if encoded.size > 0 && !encoded.data.is_null() {
                    out.write_raw(core::slice::from_raw_parts(encoded.data, encoded.size));
                }
                xfree(encoded.data.cast());
                if blob {
                    out.write_int(10);
                }
                out.write_raw(extra_bytes);
            }
            7 | 8 | 10 | 11 => {
                let m = e.data.mark;
                let filename = CStr::from_ptr(m.filename.cast()).to_bytes();
                pack_mark_payload(out, e.kind, &m, filename, extra_count, extra_bytes);
            }
            9 => {
                let buffers = e.data.buffers;
                out.write_array(buffers.count as u32);
                for i in 0..buffers.count {
                    let buf = &*buffers.items.add(i);
                    let filename = CStr::from_ptr(buf.filename.cast()).to_bytes();
                    let (buf_extra_count, buf_extra_bytes) = additional_parts(buf.extra);
                    pack_buffer_item(out, buf.pos, filename, buf_extra_count, buf_extra_bytes);
                }
            }
            _ => std::process::abort(),
        }
        true
    }
}

pub(super) unsafe extern "C" fn reovim_shada_pack_entry(
    out: &mut Packer,
    source: *const Entry,
    limit: usize,
) -> i32 {
    // SAFETY: `source` points to a valid `Entry` and `out` is an initialized `Packer`.
    unsafe {
        let mut e = *source;
        let mut payload = MsgPackVec::new();
        if !pack_payload(&mut payload, &mut e) {
            return 3;
        }
        let bytes = payload.as_slice();
        if pack_within_limit(bytes.len(), limit) {
            let kind = if e.kind == -1 {
                e.data.unknown.kind
            } else {
                e.kind as u64
            };
            let header = encode_entry_header(kind, e.timestamp, bytes.len());
            if buffer_needs_flush(out.end.offset_from(out.cursor)) {
                (out.flush)(out);
            }
            packer::reovim_rpc_mpack_raw(header.as_slice().as_ptr(), header.as_slice().len(), out);
            if !bytes.is_empty() {
                packer::reovim_rpc_mpack_raw(bytes.as_ptr(), bytes.len(), out);
            }
            if out.integer != 0 {
                return 2;
            }
        }
        0
    }
}

pub(super) unsafe extern "C" fn reovim_shada_pack_pfreed_entry(
    out: &mut Packer,
    e: *mut Entry,
    limit: usize,
) -> i32 {
    // SAFETY: Caller passes an initialized `Packer` and an owned `Entry` to pack and free.
    unsafe {
        let status = reovim_shada_pack_entry(out, e, limit);
        reovim_shada_free_shada_entry(e);
        status
    }
}

pub(crate) unsafe fn reovim_shada_encode_regs() -> ApiString {
    // SAFETY: Main-thread snapshot and MessagePack encoding of editor registers.
    unsafe {
        let mut regs = [Entry::zeroed(); 37];
        reovim_shada_initialize_registers(&mut regs, -1);
        let mut out = packer::reovim_rpc_packer_string_buffer();
        for e in &mut regs {
            if e.kind == 5 && reovim_shada_pack_pfreed_entry(&mut out, e, 0) == 2 {
                std::process::abort()
            }
        }
        packer::reovim_rpc_packer_take_string(&mut out)
    }
}

pub(crate) unsafe fn reovim_shada_encode_jumps() -> ApiString {
    let mut part = vec![0u8; super::retired::io().maxpath + 1];
    // SAFETY: Main-thread snapshot and MessagePack encoding of editor jump list.
    unsafe {
        let mut set = std::collections::HashSet::new();
        reovim_shada_find_removable_bufs(&mut set, part.as_mut_ptr());
        let mut jumps = [Entry::zeroed(); 100];
        let count = reovim_shada_init_jumps(&mut jumps, &set);
        let mut out = packer::reovim_rpc_packer_string_buffer();
        for item in &mut jumps[..count] {
            if reovim_shada_pack_pfreed_entry(&mut out, item, 0) == 2 {
                std::process::abort()
            }
        }
        packer::reovim_rpc_packer_take_string(&mut out)
    }
}

pub(crate) unsafe fn reovim_shada_encode_buflist() -> ApiString {
    let mut part = vec![0u8; super::retired::io().maxpath + 1];
    // SAFETY: Main-thread snapshot and MessagePack encoding of editor buffer list.
    unsafe {
        let mut set = std::collections::HashSet::new();
        reovim_shada_find_removable_bufs(&mut set, part.as_mut_ptr());
        let (timestamp, mut items) = reovim_shada_get_buflist(&set);
        let entry = Entry {
            kind: 9,
            owned: false,
            timestamp,
            extra: ptr::null_mut(),
            data: Data {
                buffers: Buffers {
                    count: items.len(),
                    items: items.as_mut_ptr(),
                },
            },
        };
        let mut out = packer::reovim_rpc_packer_string_buffer();
        if reovim_shada_pack_entry(&mut out, &raw const entry, 0) == 2 {
            std::process::abort()
        }
        packer::reovim_rpc_packer_take_string(&mut out)
    }
}

pub(crate) unsafe fn reovim_shada_encode_gvars() -> ApiString {
    // SAFETY: Main-thread snapshot and MessagePack encoding of global variables.
    unsafe {
        let mut out = packer::reovim_rpc_packer_string_buffer();
        let mut iter = ptr::null();
        let timestamp = os_time();
        loop {
            let mut name = ptr::null();
            let mut value = MaybeUninit::uninit();
            iter = reovim_shada_var_shada_iter(iter, &raw mut name, value.as_mut_ptr(), 7);
            if name.is_null() {
                break;
            }
            let mut value = value.assume_init();
            if !matches!(value.kind, 3 | 9) {
                let mut target = MaybeUninit::uninit();
                tv_copy(&raw const value, target.as_mut_ptr());
                let mut e = Entry {
                    kind: 6,
                    timestamp,
                    owned: false,
                    extra: ptr::null_mut(),
                    data: Data {
                        variable: Variable {
                            name: name.cast_mut(),
                            value: target.assume_init(),
                        },
                    },
                };
                if reovim_shada_pack_entry(&mut out, &raw const e, 0) == 2 {
                    std::process::abort()
                }
                tv_clear(&raw mut e.data.variable.value);
            }
            tv_clear(&raw mut value);
            if iter.is_null() {
                break;
            }
        }
        packer::reovim_rpc_packer_take_string(&mut out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_msgpack_bool_and_buffer_flush_threshold() {
        assert_eq!(encode_msgpack_bool(false), 0xc2);
        assert_eq!(encode_msgpack_bool(true), 0xc3);
        assert!(buffer_needs_flush(35));
        assert!(buffer_needs_flush(0));
        assert!(!buffer_needs_flush(36));
        assert!(!buffer_needs_flush(4096));
    }

    #[test]
    fn msgpack_vec_encodes_history_mark_and_entry_headers() {
        let mut out = MsgPackVec::new();
        pack_history_payload(&mut out, 1, b"foo", b'/', 0, &[]);
        // fixarray(3), fixint(1), bin8(3) "foo", fixint('/')
        assert_eq!(
            out.as_slice(),
            &[0x93, 0x01, 0xc4, 0x03, b'f', b'o', b'o', b'/']
        );

        let mut mark_out = MsgPackVec::new();
        let m = Mark {
            name: b'A',
            position: [10, 3, 0],
            filename: ptr::null_mut(),
        };
        pack_mark_payload(&mut mark_out, 8, &m, b"/a", 0, &[]);
        // fixmap(4): "f" -> bin("/a"), "l" -> 10, "c" -> 3, "n" -> 'A'
        assert_eq!(
            mark_out.as_slice(),
            &[
                0x84, 0xa1, b'f', 0xc4, 0x02, b'/', b'a', 0xa1, b'l', 10, 0xa1, b'c', 3, 0xa1,
                b'n', b'A'
            ]
        );

        let hdr = encode_entry_header(4, 100, 8);
        assert_eq!(hdr.as_slice(), &[4, 100, 8]);
        let hdr_empty = encode_entry_header(1, 0, 0);
        assert_eq!(hdr_empty.as_slice(), &[1, 0]);
    }

    #[test]
    fn search_map_len_counts_only_non_default_fields() {
        let defaults = Search {
            fields: 0,
            magic: true,
            smartcase: false,
            has_offset: false,
            at_end: false,
            last: true,
            substitute: false,
            highlight: false,
            backward: false,
            offset: 0,
            pattern: ApiString {
                data: ptr::null_mut(),
                size: 0,
            },
        };
        assert_eq!(search_map_len(&defaults, 0), 1);
        assert_eq!(search_map_len(&defaults, 2), 3);

        let customized = Search {
            magic: false,
            smartcase: true,
            backward: true,
            offset: -3,
            ..defaults
        };
        // pattern(1) + magic(1) + smartcase(1) + backward(1) + offset(1) + extra(1) = 6
        assert_eq!(search_map_len(&customized, 1), 6);

        let mut out = MsgPackVec::new();
        pack_search_payload(&mut out, &defaults, b"hi", 0, &[]);
        // fixmap(1): "sp" -> bin("hi")
        assert_eq!(
            out.as_slice(),
            &[0x81, 0xa2, b's', b'p', 0xc4, 0x02, b'h', b'i']
        );
    }

    #[test]
    fn register_map_len_counts_optional_fields() {
        let minimal = Register {
            name: b'a',
            kind: 0,
            contents: ptr::null_mut(),
            count: 1,
            unnamed: false,
            width: 0,
        };
        assert_eq!(register_map_len(&minimal, 0), 2);
        let full = Register {
            kind: 2,
            unnamed: true,
            width: 12,
            ..minimal
        };
        assert_eq!(register_map_len(&full, 3), 8);

        let mut out = MsgPackVec::new();
        pack_register_payload(&mut out, &minimal, &[b"x"], 0, &[]);
        // fixmap(2): "rc" -> [bin("x")], "n" -> 'a'
        assert_eq!(
            out.as_slice(),
            &[
                0x82, 0xa2, b'r', b'c', 0x91, 0xc4, 0x01, b'x', 0xa1, b'n', b'a'
            ]
        );
    }

    #[test]
    fn mark_and_buffer_map_len_omit_default_values() {
        assert_eq!(mark_default_name(7), b'"');
        assert_eq!(mark_default_name(10), b'"');
        assert_eq!(mark_default_name(8), 0);
        assert_eq!(mark_default_name(11), 0);

        let default_local = Mark {
            name: b'"',
            position: [1, 0, 0],
            filename: ptr::null_mut(),
        };
        assert_eq!(mark_map_len(10, &default_local, 0), 1);
        let custom_jump = Mark {
            name: b'A',
            position: [42, 7, 0],
            filename: ptr::null_mut(),
        };
        assert_eq!(mark_map_len(8, &custom_jump, 2), 6);

        assert_eq!(buffer_map_len([1, 0, 0], 0), 1);
        assert_eq!(buffer_map_len([10, 0, 0], 0), 2);
        assert_eq!(buffer_map_len([10, 5, 0], 1), 4);
    }

    #[test]
    fn format_var_description_prefixes_global_namespace() {
        assert_eq!(format_var_description(b"FOO\0"), b"variable g:FOO\0");
        assert_eq!(format_var_description(b"\0"), b"variable g:\0");
    }

    #[test]
    fn pack_within_limit_handles_unlimited_and_kibibyte_boundary() {
        assert!(pack_within_limit(999_999, 0));
        assert!(pack_within_limit(1024, 1));
        assert!(!pack_within_limit(1025, 1));
        assert!(pack_within_limit(0, 10));
    }
}
