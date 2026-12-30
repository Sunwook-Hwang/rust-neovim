//! ShaDa record payloads and the MessagePack stream framing used by :wshada and contexts.
use super::{history::*, snapshots::*, *};
use crate::event::packer;
use reovim_expr::value::expression::evaluator::encode;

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

fn pack_register_payload<'a>(
    out: &mut MsgPackVec,
    r: &Register,
    lines: impl ExactSizeIterator<Item = &'a [u8]>,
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

fn pack_payload(out: &mut MsgPackVec, e: &Entry) -> bool {
    let (extra_count, extra_bytes) = ExtraFields::parts(e.extra.as_ref());
    let mark_kind = e.kind_u64() as i32;
    match &e.data {
        EntryData::Unknown { bytes, .. } => {
            if !bytes.is_empty() {
                out.write_raw(bytes);
            }
        }
        EntryData::Header(fields) => {
            out.write_map(fields.len() as u32);
            for (key, value) in fields {
                out.write_str(key);
                match value {
                    HeaderValue::Text(text) => out.write_bin(text.to_bytes()),
                    HeaderValue::Integer(number) => out.write_int(*number),
                }
            }
        }
        EntryData::Search(s) => {
            pack_search_payload(out, s, &s.pattern, extra_count, extra_bytes);
        }
        EntryData::Substitution(sub) => {
            out.write_array(1 + extra_count);
            out.write_bin(sub.to_bytes());
            out.write_raw(extra_bytes);
        }
        EntryData::History(h) => {
            let text = h.text.to_bytes();
            pack_history_payload(out, h.kind, text, h.separator, extra_count, extra_bytes);
        }
        EntryData::Register(r) => {
            pack_register_payload(
                out,
                r,
                r.lines
                    .as_slice()
                    .iter()
                    .map(reovim_base::yank_register::RegisterLine::as_bytes),
                extra_count,
                extra_bytes,
            );
        }
        EntryData::Variable(var) => {
            let blob = var.value.kind() == 10;
            out.write_array(2 + u32::from(blob) + extra_count);
            out.write_bin(var.name.to_bytes());
            let description = format_var_description(var.name.to_bytes_with_nul());
            let mut packed = Vec::new();
            let label = CStr::from_bytes_until_nul(&description).unwrap_or_default();
            if !encode::msgpack(&var.value, label, &mut packed) {
                report_semsg(
                    (retired::io().message)(Message::FailedVariable as i32),
                    &[FormatArg::Str(&var.name)],
                );
                return false;
            }
            out.write_raw(&packed);
            if blob {
                out.write_int(10);
            }
            out.write_raw(extra_bytes);
        }
        EntryData::GlobalMark(m)
        | EntryData::Jump(m)
        | EntryData::LocalMark(m)
        | EntryData::Change(m) => {
            let filename = m.filename.to_bytes();
            pack_mark_payload(out, mark_kind, m, filename, extra_count, extra_bytes);
        }
        EntryData::Buffers(buffers) => {
            out.write_array(buffers.len() as u32);
            for buf in buffers.iter() {
                let filename = buf.filename.to_bytes();
                let (buf_extra_count, buf_extra_bytes) = ExtraFields::parts(buf.extra.as_ref());
                pack_buffer_item(out, buf.pos, filename, buf_extra_count, buf_extra_bytes);
            }
        }
        EntryData::Empty => std::process::abort(),
    }
    true
}

pub(super) fn reovim_shada_pack_entry(out: &mut File, e: &Entry, limit: usize) -> i32 {
    let mut payload = MsgPackVec::new();
    if !pack_payload(&mut payload, e) {
        return 3;
    }
    let bytes = payload.as_slice();
    if pack_within_limit(bytes.len(), limit) {
        let header = encode_entry_header(e.kind_u64(), e.timestamp, bytes.len());
        if out.append(header.as_slice()) < 0 || out.append(bytes) < 0 {
            return 2;
        }
    }
    0
}

fn pack_entry_into_vec(out: &mut Vec<u8>, e: &Entry) {
    let mut payload = MsgPackVec::new();
    if !pack_payload(&mut payload, e) {
        return;
    }
    let bytes = payload.as_slice();
    let header = encode_entry_header(e.kind_u64(), e.timestamp, bytes.len());
    out.extend_from_slice(header.as_slice());
    out.extend_from_slice(bytes);
}

fn encode_entries(entries: &[Entry]) -> Vec<u8> {
    let mut out = Vec::new();
    for item in entries {
        if !item.is_empty() {
            pack_entry_into_vec(&mut out, item);
        }
    }
    out
}

pub(crate) fn reovim_shada_encode_regs() -> Vec<u8> {
    let mut regs: [Entry; 37] = core::array::from_fn(|_| Entry::empty());
    reovim_shada_initialize_registers(&mut regs, -1);
    encode_entries(&regs)
}

pub(crate) fn reovim_shada_encode_jumps() -> Vec<u8> {
    let mut part = vec![0u8; super::retired::io().maxpath + 1];
    let mut set = std::collections::HashSet::new();
    reovim_shada_find_removable_bufs(&mut set, &mut part);
    let mut jumps: [Entry; 100] = core::array::from_fn(|_| Entry::empty());
    let count = reovim_shada_init_jumps(&mut jumps, &set);
    encode_entries(&jumps[..count])
}

pub(crate) fn reovim_shada_encode_buflist() -> Vec<u8> {
    let mut part = vec![0u8; super::retired::io().maxpath + 1];
    let mut set = std::collections::HashSet::new();
    reovim_shada_find_removable_bufs(&mut set, &mut part);
    let (timestamp, items) = reovim_shada_get_buflist(&set);
    let entry = Entry {
        timestamp,
        extra: None,
        data: EntryData::Buffers(items),
    };
    encode_entries(core::slice::from_ref(&entry))
}

pub(crate) fn reovim_shada_encode_gvars() -> Vec<u8> {
    let timestamp = now_timestamp();
    let mut out = Vec::new();
    for_each_shada_var(7, |name, value| {
        if !matches!(value.kind(), 3 | 9) {
            let e = Entry {
                timestamp,
                extra: None,
                data: EntryData::Variable(Variable { name, value }),
            };
            pack_entry_into_vec(&mut out, &e);
        }
        true
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    #[test]
    fn msgpack_bools_are_one_byte() {
        assert_eq!(encode_msgpack_bool(false), 0xc2);
        assert_eq!(encode_msgpack_bool(true), 0xc3);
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
            filename: Rc::default(),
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
        let defaults = || Search {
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
            pattern: Box::default(),
        };
        assert_eq!(search_map_len(&defaults(), 0), 1);
        assert_eq!(search_map_len(&defaults(), 2), 3);

        let customized = Search {
            magic: false,
            smartcase: true,
            backward: true,
            offset: -3,
            ..defaults()
        };
        // pattern(1) + magic(1) + smartcase(1) + backward(1) + offset(1) + extra(1) = 6
        assert_eq!(search_map_len(&customized, 1), 6);

        let mut out = MsgPackVec::new();
        pack_search_payload(&mut out, &defaults(), b"hi", 0, &[]);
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
            lines: RegisterLines::Owned(Vec::new()),
            unnamed: false,
            width: 0,
        };
        assert_eq!(register_map_len(&minimal, 0), 2);
        let full = Register {
            name: b'a',
            kind: 2,
            lines: RegisterLines::Owned(Vec::new()),
            unnamed: true,
            width: 12,
        };
        assert_eq!(register_map_len(&full, 3), 8);

        let mut out = MsgPackVec::new();
        pack_register_payload(&mut out, &minimal, [b"x".as_slice()].into_iter(), 0, &[]);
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
            filename: Rc::default(),
        };
        assert_eq!(mark_map_len(10, &default_local, 0), 1);
        let custom_jump = Mark {
            name: b'A',
            position: [42, 7, 0],
            filename: Rc::default(),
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
