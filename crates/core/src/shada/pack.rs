//! ShaDa record payloads and the MessagePack stream framing used by :wshada and contexts.
use super::{history::*, snapshots::*, *};
use crate::{
    event::packer::{self, Buffer as Packer, Host as PackerHost},
    garray::ArrayHost,
    maps::{self, Set},
    value::Value,
};
use core::mem;

#[repr(C)]
struct Additional {
    count: u32,
    size: u32,
    bytes: [u8; 0],
}
unsafe extern "C" {
    static reovim_packer_host: PackerHost;
    static reovim_array_host: ArrayHost;
    fn file_flush(file: *mut File) -> i32;
    fn encode_vim_to_msgpack(packer: *mut Packer, value: *mut Value, description: *const u8)
    -> i32;
    fn os_time() -> u64;
    fn tv_clear(value: *mut Value);
    fn tv_copy(src: *const Value, dst: *mut Value);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_shada_check_buffer(b: *mut Packer) {
    unsafe {
        if (*b).end.offset_from((*b).cursor) < 36 {
            ((*b).flush)(b);
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_shada_additional_data_len(p: Native) -> u32 {
    unsafe { p.cast::<Additional>().as_ref().map_or(0, |a| a.count) }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_shada_dump_additional_data(p: Native, b: *mut Packer) {
    unsafe {
        if let Some(a) = p.cast::<Additional>().as_ref() {
            packer::reovim_rpc_mpack_raw(
                a.bytes.as_ptr(),
                a.size as usize,
                b,
                &raw const reovim_packer_host,
            );
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_shada_flush_file_buffer(b: *mut Packer) {
    unsafe {
        let fd = (*b).data.cast::<File>();
        (*fd).write_pos = (*b).cursor;
        (*b).integer = i64::from(file_flush(fd));
        (*b).cursor = (*fd).write_pos;
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_shada_packer_buffer_for_file(fd: *mut File) -> Packer {
    unsafe {
        if (*fd).buffer.add(4096).offset_from((*fd).write_pos) < 36 {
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
        packer::reovim_rpc_mpack_str(str_bytes(name), out, &raw const reovim_packer_host);
    }
}
unsafe fn bin(out: &mut Packer, s: ApiString) {
    unsafe {
        packer::reovim_rpc_mpack_bin(s, out, &raw const reovim_packer_host);
    }
}
unsafe fn int(out: &mut Packer, n: i64) {
    unsafe {
        packer::reovim_rpc_mpack_integer(&raw mut out.cursor, n, &raw const reovim_packer_host);
    }
}
unsafe fn uint64(out: &mut Packer, n: u64) {
    unsafe {
        packer::reovim_rpc_mpack_uint64(&raw mut out.cursor, n, &raw const reovim_packer_host);
    }
}
unsafe fn bool_value(out: &mut Packer, v: bool) {
    unsafe {
        *out.cursor = 0xc2 + u8::from(v);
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
    unsafe { packer::reovim_rpc_packer_string_buffer(&raw const reovim_packer_host) }
}
unsafe fn take(b: &mut Packer) -> ApiString {
    unsafe { packer::reovim_rpc_packer_take_string(b, &raw const reovim_packer_host) }
}
unsafe fn pack_payload(b: &mut Packer, e: &mut Entry) -> bool {
    unsafe {
        let extra = reovim_shada_additional_data_len(e.extra);
        match e.kind {
            -1 => {
                let u = e.data.unknown;
                packer::reovim_rpc_mpack_raw(u.bytes, u.len, b, &raw const reovim_packer_host);
            }
            1 => {
                let d = e.data.header;
                map(b, d.size as u32);
                for i in 0..d.size {
                    let pair = &*d.items.add(i);
                    packer::reovim_rpc_mpack_str(pair.key, b, &raw const reovim_packer_host);
                    match pair.value.kind {
                        4 => bin(b, pair.value.data.string),
                        2 => int(b, pair.value.data.integer),
                        _ => std::process::abort(),
                    }
                }
            }
            2 => {
                let s = e.data.search;
                let flags: [(&[u8], bool, bool); 8] = [
                    (b"sm", s.magic, true),
                    (b"su", s.last, true),
                    (b"sc", s.smartcase, false),
                    (b"sl", s.has_offset, false),
                    (b"se", s.at_end, false),
                    (b"ss", s.substitute, false),
                    (b"sh", s.highlight, false),
                    (b"sb", s.backward, false),
                ];
                map(
                    b,
                    1 + extra
                        + u32::from(s.offset != 0)
                        + flags
                            .iter()
                            .filter(|(_, value, default)| value != default)
                            .count() as u32,
                );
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
                map(
                    b,
                    2 + extra
                        + u32::from(r.kind != 0)
                        + u32::from(r.width != 0)
                        + u32::from(r.unnamed),
                );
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
                let mut description = b"variable g:".to_vec();
                description.extend_from_slice(CStr::from_ptr(var.name.cast()).to_bytes_with_nul());
                if encode_vim_to_msgpack(b, &raw mut var.value, description.as_ptr()) == 0 {
                    semsg(
                        (reovim_shada_io.message)(Message::FailedVariable as i32),
                        var.name,
                    );
                    return false;
                }
                if blob {
                    packer::reovim_rpc_mpack_check_buffer(b, &raw const reovim_packer_host);
                    int(b, 10);
                }
                reovim_shada_dump_additional_data(e.extra, b);
            }
            7 | 8 | 10 | 11 => {
                let m = e.data.mark;
                let [line, col, _] = m.position;
                let default_name = if e.kind == 7 || e.kind == 10 { b'"' } else { 0 };
                map(
                    b,
                    1 + extra
                        + u32::from(line != 1)
                        + u32::from(col != 0)
                        + u32::from(m.name != default_name),
                );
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
                        1 + u32::from(line != 1)
                            + u32::from(col != 0)
                            + reovim_shada_additional_data_len(buf.extra),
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
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_shada_pack_entry(
    out: &mut Packer,
    source: *const Entry,
    limit: usize,
) -> i32 {
    unsafe {
        let mut e = *source;
        let mut payload = string_buffer();
        reovim_shada_check_buffer(&raw mut payload);
        let mut status = 0;
        if pack_payload(&mut payload, &mut e) {
            let packed = take(&mut payload);
            if limit == 0 || packed.size <= limit.wrapping_mul(1024) {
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
                    packer::reovim_rpc_mpack_raw(
                        packed.data,
                        packed.size,
                        out,
                        &raw const reovim_packer_host,
                    );
                }
                if out.integer != 0 {
                    status = 2;
                }
            }
        } else {
            status = 3;
        }
        reovim_xfree(payload.start.cast(), &raw const reovim_allocation_host);
        status
    }
}
#[unsafe(no_mangle)]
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
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_shada_encode_regs() -> ApiString {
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
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_shada_encode_jumps(part: *mut u8) -> ApiString {
    unsafe {
        let mut set: Set = mem::zeroed();
        reovim_shada_find_removable_bufs(&raw mut set, part);
        let mut jumps = MaybeUninit::<[Entry; 100]>::uninit();
        let items = jumps.as_mut_ptr().cast::<Entry>();
        let count = reovim_shada_init_jumps(items, &raw mut set);
        maps::reovim_set_destroy(&raw mut set, &raw const reovim_array_host);
        let mut out = string_buffer();
        for i in 0..count {
            if reovim_shada_pack_pfreed_entry(&mut out, items.add(i), 0) == 2 {
                std::process::abort()
            }
        }
        take(&mut out)
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_shada_encode_buflist(part: *mut u8) -> ApiString {
    unsafe {
        let mut set: Set = mem::zeroed();
        reovim_shada_find_removable_bufs(&raw mut set, part);
        let entry = reovim_shada_get_buflist(&raw mut set);
        maps::reovim_set_destroy(&raw mut set, &raw const reovim_array_host);
        let mut out = string_buffer();
        if reovim_shada_pack_entry(&mut out, &raw const entry, 0) == 2 {
            std::process::abort()
        }
        reovim_xfree(
            entry.data.buffers.items.cast(),
            &raw const reovim_allocation_host,
        );
        take(&mut out)
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_shada_encode_gvars() -> ApiString {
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
