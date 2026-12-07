//! ShaDa record payloads and the MessagePack stream framing used by :wshada and contexts.
use super::{history::*, snapshots::*, *};
use crate::{
    event::packer::{self, Buffer as Packer},
    maps::{self, Set},
    os_time::reovim_os_time as os_time,
    value::{Value, control::clear::tv_clear, tv_copy},
};
use core::mem;

#[repr(C)]
struct Additional {
    count: u32,
    size: u32,
    bytes: [u8; 0],
}
use crate::filesystem::buffered::entry_file_flush;
use reovim_expr::value::expression::evaluator::parser::encoding::retired::retired_encode_vim_to_msgpack;
unsafe fn file_flush(file: *mut File) -> i32 {
    unsafe { entry_file_flush(file.cast()) }
}
unsafe fn encode_vim_to_msgpack(
    packer: *mut Packer,
    value: *mut Value,
    description: *const u8,
) -> i32 {
    // SAFETY: caller provides a valid msgpack packer, Value pointer, and NUL-terminated description.
    unsafe { retired_encode_vim_to_msgpack(packer.cast(), value, description) }
}
fn buffer_needs_flush(remaining: isize) -> bool {
    remaining < 36
}

fn encode_msgpack_bool(v: bool) -> u8 {
    0xc2 + u8::from(v)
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

unsafe extern "C" fn reovim_shada_check_buffer(b: *mut Packer) {
    // SAFETY: `b` points to an initialized `Packer` whose `cursor` lies within `[start, end]`.
    unsafe {
        if buffer_needs_flush((*b).end.offset_from((*b).cursor)) {
            ((*b).flush)(b);
        }
    }
}
unsafe extern "C" fn reovim_shada_additional_data_len(p: Native) -> u32 {
    unsafe { p.cast::<Additional>().as_ref().map_or(0, |a| a.count) }
}
unsafe extern "C" fn reovim_shada_dump_additional_data(p: Native, b: *mut Packer) {
    unsafe {
        if let Some(a) = p.cast::<Additional>().as_ref() {
            packer::reovim_rpc_mpack_raw(a.bytes.as_ptr(), a.size as usize, b);
        }
    }
}
unsafe extern "C" fn reovim_shada_flush_file_buffer(b: *mut Packer) {
    unsafe {
        let fd = (*b).data.cast::<File>();
        (*fd).write_pos = (*b).cursor;
        (*b).integer = i64::from(file_flush(fd));
        (*b).cursor = (*fd).write_pos;
    }
}
pub(super) unsafe extern "C" fn reovim_shada_packer_buffer_for_file(fd: *mut File) -> Packer {
    // SAFETY: `fd` points to a valid `File` with a 4096-byte buffer and `write_pos` within it.
    unsafe {
        if buffer_needs_flush((*fd).buffer.add(4096).offset_from((*fd).write_pos)) {
            file_flush(fd);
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
    unsafe { str_bytes(CStr::from_ptr(s.cast()).to_bytes()) }
}
unsafe fn key(out: &mut Packer, name: &[u8]) {
    unsafe {
        packer::reovim_rpc_mpack_str(str_bytes(name), out);
    }
}
unsafe fn bin(out: &mut Packer, s: ApiString) {
    unsafe {
        packer::reovim_rpc_mpack_bin(s, out);
    }
}
unsafe fn int(out: &mut Packer, n: i64) {
    unsafe {
        packer::reovim_rpc_mpack_integer(&raw mut out.cursor, n);
    }
}
unsafe fn uint64(out: &mut Packer, n: u64) {
    unsafe {
        packer::reovim_rpc_mpack_uint64(&raw mut out.cursor, n);
    }
}
unsafe fn bool_value(out: &mut Packer, v: bool) {
    // SAFETY: Caller ensured at least 1 byte of space remains in `out`.
    unsafe {
        *out.cursor = encode_msgpack_bool(v);
        out.cursor = out.cursor.add(1);
    }
}
unsafe fn map(out: &mut Packer, n: u32) {
    unsafe {
        packer::container_header(&raw mut out.cursor, n, true);
    }
}
unsafe fn array(out: &mut Packer, n: u32) {
    unsafe {
        packer::container_header(&raw mut out.cursor, n, false);
    }
}
unsafe fn string_buffer() -> Packer {
    unsafe { packer::reovim_rpc_packer_string_buffer() }
}
unsafe fn take(b: &mut Packer) -> ApiString {
    unsafe { packer::reovim_rpc_packer_take_string(b) }
}
unsafe fn pack_payload(b: &mut Packer, e: &mut Entry) -> bool {
    // SAFETY: `b` is an initialized `Packer` and `e` holds a valid payload matching `e.kind`.
    unsafe {
        let extra = reovim_shada_additional_data_len(e.extra);
        match e.kind {
            -1 => {
                let u = e.data.unknown;
                packer::reovim_rpc_mpack_raw(u.bytes, u.len, b);
            }
            1 => {
                let d = e.data.header;
                map(b, d.size as u32);
                for i in 0..d.size {
                    let pair = &*d.items.add(i);
                    packer::reovim_rpc_mpack_str(pair.key, b);
                    match pair.value.kind {
                        4 => bin(b, pair.value.data.string),
                        2 => int(b, pair.value.data.integer),
                        _ => std::process::abort(),
                    }
                }
            }
            2 => {
                let s = e.data.search;
                let flags = search_flag_entries(&s);
                map(b, search_map_len(&s, extra));
                key(b, b"sp");
                bin(b, s.pattern);
                for (name, value, default) in flags {
                    if value != default {
                        key(b, name);
                        bool_value(b, value);
                    }
                }
                if s.offset != 0 {
                    key(b, b"so");
                    int(b, s.offset);
                }
                reovim_shada_dump_additional_data(e.extra, b);
            }
            3 => {
                array(b, 1 + extra);
                bin(b, cstring(e.data.substitution));
                reovim_shada_dump_additional_data(e.extra, b);
            }
            4 => {
                let h = e.data.history;
                let search = h.kind == 1;
                array(b, 2 + u32::from(search) + extra);
                packer::uint(&raw mut b.cursor, u32::from(h.kind));
                bin(b, cstring(h.text));
                if search {
                    packer::uint(&raw mut b.cursor, u32::from(h.separator));
                }
                reovim_shada_dump_additional_data(e.extra, b);
            }
            5 => {
                let r = e.data.reg;
                map(b, register_map_len(&r, extra));
                key(b, b"rc");
                array(b, r.count as u32);
                for i in 0..r.count {
                    bin(b, *r.contents.add(i));
                }
                key(b, b"n");
                packer::uint(&raw mut b.cursor, u32::from(r.name));
                if r.kind != 0 {
                    key(b, b"rt");
                    packer::uint(&raw mut b.cursor, u32::from(r.kind as u8));
                }
                if r.width != 0 {
                    key(b, b"rw");
                    uint64(b, r.width as u64);
                }
                if r.unnamed {
                    key(b, b"ru");
                    bool_value(b, r.unnamed);
                }
                reovim_shada_dump_additional_data(e.extra, b);
            }
            6 => {
                let var = &mut e.data.variable;
                let blob = var.value.kind == 10;
                array(b, 2 + u32::from(blob) + extra);
                bin(b, cstring(var.name));
                let description =
                    format_var_description(CStr::from_ptr(var.name.cast()).to_bytes_with_nul());
                if encode_vim_to_msgpack(b, &raw mut var.value, description.as_ptr()) == 0 {
                    semsg_fmt(
                        (retired::io().message)(Message::FailedVariable as i32).cast(),
                        &[FormatArg::Str(var.name)],
                    );
                    return false;
                }
                if blob {
                    packer::reovim_rpc_mpack_check_buffer(b);
                    int(b, 10);
                }
                reovim_shada_dump_additional_data(e.extra, b);
            }
            7 | 8 | 10 | 11 => {
                let m = e.data.mark;
                let [line, col, _] = m.position;
                let default_name = mark_default_name(e.kind);
                map(b, mark_map_len(e.kind, &m, extra));
                key(b, b"f");
                bin(b, cstring(m.filename));
                if line != 1 {
                    key(b, b"l");
                    int(b, i64::from(line));
                }
                if col != 0 {
                    key(b, b"c");
                    int(b, i64::from(col));
                }
                if m.name != default_name {
                    key(b, b"n");
                    packer::uint(&raw mut b.cursor, u32::from(m.name));
                }
                reovim_shada_dump_additional_data(e.extra, b);
            }
            9 => {
                let buffers = e.data.buffers;
                array(b, buffers.count as u32);
                for i in 0..buffers.count {
                    let buf = &*buffers.items.add(i);
                    let [line, col, _] = buf.pos;
                    map(
                        b,
                        buffer_map_len(buf.pos, reovim_shada_additional_data_len(buf.extra)),
                    );
                    key(b, b"f");
                    bin(b, cstring(buf.filename));
                    if line != 1 {
                        key(b, b"l");
                        uint64(b, line as u64);
                    }
                    if col != 0 {
                        key(b, b"c");
                        uint64(b, col as u64);
                    }
                    reovim_shada_dump_additional_data(buf.extra, b);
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
        let mut payload = string_buffer();
        reovim_shada_check_buffer(&raw mut payload);
        let mut status = 0;
        if pack_payload(&mut payload, &mut e) {
            let packed = take(&mut payload);
            if pack_within_limit(packed.size, limit) {
                reovim_shada_check_buffer(out);
                uint64(
                    out,
                    if e.kind == -1 {
                        e.data.unknown.kind
                    } else {
                        e.kind as u64
                    },
                );
                uint64(out, e.timestamp);
                if packed.size > 0 {
                    uint64(out, packed.size as u64);
                    packer::reovim_rpc_mpack_raw(packed.data, packed.size, out);
                }
                if out.integer != 0 {
                    status = 2;
                }
            }
        } else {
            status = 3;
        }
        xfree(payload.start.cast());
        status
    }
}
pub(super) unsafe extern "C" fn reovim_shada_pack_pfreed_entry(
    out: &mut Packer,
    e: *mut Entry,
    limit: usize,
) -> i32 {
    unsafe {
        let status = reovim_shada_pack_entry(out, e, limit);
        reovim_shada_free_shada_entry(e);
        status
    }
}
pub(crate) unsafe fn reovim_shada_encode_regs() -> ApiString {
    // SAFETY: Main-thread snapshot and MessagePack encoding of editor registers.
    unsafe {
        let mut regs: [Entry; 37] = mem::zeroed();
        reovim_shada_initialize_registers(regs.as_mut_ptr(), -1);
        let mut out = string_buffer();
        for e in &mut regs {
            if e.kind == 5 && reovim_shada_pack_pfreed_entry(&mut out, e, 0) == 2 {
                std::process::abort()
            }
        }
        take(&mut out)
    }
}
pub(crate) unsafe fn reovim_shada_encode_jumps() -> ApiString {
    let mut part = vec![0u8; super::retired::io().maxpath + 1];
    // SAFETY: Main-thread snapshot and MessagePack encoding of editor jump list.
    unsafe {
        let mut set: Set = mem::zeroed();
        reovim_shada_find_removable_bufs(&raw mut set, part.as_mut_ptr());
        let mut jumps = MaybeUninit::<[Entry; 100]>::uninit();
        let items = jumps.as_mut_ptr().cast::<Entry>();
        let count = reovim_shada_init_jumps(items, &raw mut set);
        maps::reovim_set_destroy(&raw mut set);
        let mut out = string_buffer();
        for i in 0..count {
            if reovim_shada_pack_pfreed_entry(&mut out, items.add(i), 0) == 2 {
                std::process::abort()
            }
        }
        take(&mut out)
    }
}
pub(crate) unsafe fn reovim_shada_encode_buflist() -> ApiString {
    let mut part = vec![0u8; super::retired::io().maxpath + 1];
    // SAFETY: Main-thread snapshot and MessagePack encoding of editor buffer list.
    unsafe {
        let mut set: Set = mem::zeroed();
        reovim_shada_find_removable_bufs(&raw mut set, part.as_mut_ptr());
        let entry = reovim_shada_get_buflist(&raw mut set);
        maps::reovim_set_destroy(&raw mut set);
        let mut out = string_buffer();
        if reovim_shada_pack_entry(&mut out, &raw const entry, 0) == 2 {
            std::process::abort()
        }
        xfree(entry.data.buffers.items.cast());
        take(&mut out)
    }
}
pub(crate) unsafe fn reovim_shada_encode_gvars() -> ApiString {
    // SAFETY: Main-thread snapshot and MessagePack encoding of global variables.
    unsafe {
        let mut out = string_buffer();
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
        take(&mut out)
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
