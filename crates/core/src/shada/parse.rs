//! Decode one framed ShaDa record, preserving unrecognized fields and entries for later writes.
use super::{history::*, *};
use crate::{
    allocation::{reovim_xcalloc, reovim_xmalloc, reovim_xmemdup},
    value::Value,
};
use core::mem;
type HashField = unsafe extern "C" fn(*const u8, usize) -> Native;
#[repr(C)]
struct ParserHost {
    defaults: *const Entry,
    hashes: [HashField; 4],
    message: unsafe extern "C" fn(i32) -> *const c_char,
}
#[repr(C)]
struct Vector<T> {
    size: usize,
    capacity: usize,
    items: *mut T,
}
#[repr(C)]
struct MarkDict {
    fields: u64,
    name: i64,
    line: i64,
    col: i64,
    file: ApiString,
}
#[repr(C)]
struct RegDict {
    fields: u64,
    lines: Vector<ApiString>,
    unnamed: bool,
    kind: i64,
    name: i64,
    width: i64,
}
#[repr(C)]
struct BufDict {
    fields: u64,
    line: i64,
    col: i64,
    file: ApiString,
}
#[repr(i32)]
#[derive(Copy, Clone)]
enum Error {
    ExtraMsgpack,
    IncompleteMsgpack,
    Parser,
    TooLong,
    Missing,
    SearchDict,
    SearchPattern,
    MarkDict,
    MarkName,
    MarkFile,
    MarkLine,
    MarkCol,
    RegDict,
    RegLines,
    HistoryArray,
    HistoryType,
    HistoryString,
    HistoryZero,
    SearchSeparator,
    SeparatorType,
    VariableArray,
    VariableName,
    VariableType,
    VariableValue,
    SubArray,
    SubType,
    BufferArray,
    BufferDict,
    BufferLine,
    BufferCol,
    BufferFile,
    ExtraBytes,
}
unsafe extern "C" {
    static reovim_shada_parser: ParserHost;
    fn file_try_read_buffered(file: *mut File, size: usize) -> *mut u8;
    fn unpack_keydict(
        out: Native,
        hash: HashField,
        additional: *mut Vector<u8>,
        p: *mut *const u8,
        n: *mut usize,
        error: *mut *mut u8,
    ) -> bool;
    fn unpack_array(p: *mut *const u8, n: *mut usize) -> isize;
    fn unpack_integer(p: *mut *const u8, n: *mut usize, v: *mut i64) -> bool;
    fn unpack_string(p: *mut *const u8, n: *mut usize) -> ApiString;
    fn unpack_skip(p: *mut *const u8, n: *mut usize) -> i32;
    fn unpack_typval(p: *mut *const u8, n: *mut usize, v: *mut Value) -> i32;
    fn push_additional_data(ad: *mut Vector<u8>, data: *const u8, n: usize);
    fn decode_string(data: *const u8, len: usize, blob: bool, allocated: bool) -> Value;
    fn copy_string(s: ApiString, arena: Native) -> ApiString;
}
unsafe fn deallocate<T>(p: *mut T) {
    unsafe { reovim_xfree(p.cast(), &raw const reovim_allocation_host) }
}
unsafe fn dupz(s: ApiString) -> *mut u8 {
    unsafe { reovim_xmemdupz(s.data.cast(), s.size, &raw const reovim_allocation_host).cast() }
}
fn has(fields: u64, index: u32) -> bool {
    fields & (1u64 << index) != 0
}
unsafe fn error(id: Error, pos: u64, detail: *const u8) {
    unsafe {
        semsg((reovim_shada_parser.message)(id as i32), pos, detail);
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_shada_check_status(pos: u64, status: i32, remaining: usize) -> Status {
    unsafe {
        let id = match (status, remaining) {
            (0, 0) => return Status::Success,
            (0, _) => Error::ExtraMsgpack,
            (1, _) => Error::IncompleteMsgpack,
            _ => Error::Parser,
        };
        error(id, pos, ptr::null());
        Status::NotShaDa
    }
}
struct Reader {
    pos: *const u8,
    len: usize,
    extra: Vector<u8>,
    detail: *mut u8,
}
impl Reader {
    unsafe fn dict<T>(&mut self, value: *mut T, kind: usize, extra: *mut Vector<u8>) -> bool {
        unsafe {
            unpack_keydict(
                value.cast(),
                reovim_shada_parser.hashes[kind],
                extra,
                &raw mut self.pos,
                &raw mut self.len,
                &raw mut self.detail,
            )
        }
    }
    unsafe fn array(&mut self) -> isize {
        unsafe { unpack_array(&raw mut self.pos, &raw mut self.len) }
    }
    unsafe fn string(&mut self) -> ApiString {
        unsafe { unpack_string(&raw mut self.pos, &raw mut self.len) }
    }
    unsafe fn integer(&mut self) -> Option<i64> {
        unsafe {
            let mut n = 0;
            unpack_integer(&raw mut self.pos, &raw mut self.len, &raw mut n).then_some(n)
        }
    }
    unsafe fn skip(&mut self) -> i32 {
        unsafe { unpack_skip(&raw mut self.pos, &raw mut self.len) }
    }
    unsafe fn payload(&mut self, e: &mut Entry, kind: i32) -> Result<usize, Error> {
        unsafe {
            let ad = &raw mut self.extra;
            match kind {
                1 => {}
                2 => {
                    let s = &mut e.data.search;
                    if !self.dict(s, 0, ad) {
                        s.pattern = mem::zeroed();
                        return Err(Error::SearchDict);
                    }
                    if !has(s.fields, 8) {
                        return Err(Error::SearchPattern);
                    }
                    s.pattern = copy_string(s.pattern, ptr::null_mut());
                }
                7 | 8 | 10 | 11 => {
                    let mut dict: MarkDict = mem::zeroed();
                    if !self.dict(&raw mut dict, 1, ad) {
                        return Err(Error::MarkDict);
                    }
                    let m = &mut e.data.mark;
                    if has(dict.fields, 4) {
                        if kind == 8 || kind == 11 {
                            return Err(Error::MarkName);
                        }
                        m.name = dict.name as u8;
                    }
                    if has(dict.fields, 3) {
                        m.position[0] = dict.line as i32;
                    }
                    if has(dict.fields, 1) {
                        m.position[1] = dict.col as i32;
                    }
                    if has(dict.fields, 2) {
                        m.filename = dupz(dict.file);
                    }
                    if m.filename.is_null() {
                        return Err(Error::MarkFile);
                    }
                    if m.position[0] <= 0 {
                        return Err(Error::MarkLine);
                    }
                    if m.position[1] < 0 {
                        return Err(Error::MarkCol);
                    }
                }
                5 => {
                    let mut d: RegDict = mem::zeroed();
                    if !self.dict(&raw mut d, 2, ad) {
                        deallocate(d.lines.items);
                        return Err(Error::RegDict);
                    }
                    if d.lines.size == 0 {
                        return Err(Error::RegLines);
                    }
                    let r = &mut e.data.reg;
                    r.count = d.lines.size;
                    r.contents = reovim_xmalloc(
                        r.count * size_of::<ApiString>(),
                        &raw const reovim_allocation_host,
                    )
                    .cast();
                    for i in 0..r.count {
                        r.contents
                            .add(i)
                            .write(copy_string(*d.lines.items.add(i), ptr::null_mut()));
                    }
                    deallocate(d.lines.items);
                    if has(d.fields, 4) {
                        r.unnamed = d.unnamed;
                    }
                    if has(d.fields, 3) {
                        r.kind = i32::from(d.kind as u8);
                    }
                    if has(d.fields, 1) {
                        r.name = d.name as u8;
                    }
                    if has(d.fields, 5) {
                        r.width = d.width as usize;
                    }
                }
                4 => {
                    let n = self.array();
                    if n < 2 {
                        return Err(Error::HistoryArray);
                    }
                    let kind = self.integer().ok_or(Error::HistoryType)? as u8;
                    let s = self.string();
                    if s.data.is_null() {
                        return Err(Error::HistoryString);
                    }
                    if core::slice::from_raw_parts(s.data, s.size).contains(&0) {
                        return Err(Error::HistoryZero);
                    }
                    let search = kind == 1;
                    let separator = if search {
                        if n < 3 {
                            return Err(Error::SearchSeparator);
                        }
                        self.integer().ok_or(Error::SeparatorType)? as u8
                    } else {
                        0
                    };
                    let text =
                        reovim_xmalloc(s.size + 2, &raw const reovim_allocation_host).cast::<u8>();
                    ptr::copy_nonoverlapping(s.data, text, s.size);
                    *text.add(s.size) = 0;
                    *text.add(s.size + 1) = separator;
                    e.data.history = History {
                        kind,
                        text,
                        separator,
                    };
                    return Ok(n as usize - 2 - usize::from(search));
                }
                6 => {
                    let n = self.array();
                    if n < 2 {
                        return Err(Error::VariableArray);
                    }
                    let name = self.string();
                    if name.data.is_null() {
                        return Err(Error::VariableName);
                    }
                    let v = &mut e.data.variable;
                    v.name = dupz(name);
                    let s = self.string();
                    let blob = !s.data.is_null() && n > 2;
                    if !s.data.is_null() {
                        if blob && self.integer() != Some(10) {
                            return Err(Error::VariableType);
                        }
                        v.value = decode_string(s.data, s.size, blob, false);
                    } else if unpack_typval(&raw mut self.pos, &raw mut self.len, &raw mut v.value)
                        != 0
                    {
                        return Err(Error::VariableValue);
                    }
                    return Ok(n as usize - 2 - usize::from(blob));
                }
                3 => {
                    let n = self.array();
                    if n < 1 {
                        return Err(Error::SubArray);
                    }
                    let s = self.string();
                    if s.data.is_null() {
                        return Err(Error::SubType);
                    }
                    e.data.substitution = dupz(s);
                    return Ok(n as usize - 1);
                }
                9 => {
                    let n = self.array();
                    if n < 0 {
                        return Err(Error::BufferArray);
                    }
                    if n == 0 {
                        return Ok(0);
                    }
                    let buffers = &mut e.data.buffers;
                    buffers.items = reovim_xcalloc(
                        n as usize,
                        size_of::<Buffer>(),
                        &raw const reovim_allocation_host,
                    )
                    .cast();
                    for i in 0..n as usize {
                        buffers.count += 1;
                        let mut d: BufDict = mem::zeroed();
                        let mut ext = mem::zeroed();
                        if !self.dict(&raw mut d, 3, &raw mut ext) {
                            deallocate(ext.items);
                            return Err(Error::BufferDict);
                        }
                        let b = &mut *buffers.items.add(i);
                        b.extra = ext.items.cast();
                        b.pos = [
                            if has(d.fields, 3) { d.line as i32 } else { 1 },
                            if has(d.fields, 1) { d.col as i32 } else { 0 },
                            0,
                        ];
                        if has(d.fields, 2) {
                            b.filename = dupz(d.file);
                        }
                        if b.pos[0] <= 0 {
                            return Err(Error::BufferLine);
                        }
                        if b.pos[1] < 0 {
                            return Err(Error::BufferCol);
                        }
                        if b.filename.is_null() {
                            return Err(Error::BufferFile);
                        }
                    }
                }
                _ => std::process::abort(),
            }
            Ok(0)
        }
    }
    unsafe fn body(&mut self, e: &mut Entry, kind: i32, pos: u64) -> bool {
        unsafe {
            let additional = match self.payload(e, kind) {
                Ok(n) => n,
                Err(id) => {
                    error(id, pos, self.detail);
                    return false;
                }
            };
            for _ in 0..additional {
                let start = self.pos;
                if self.skip() != 0 {
                    return false;
                }
                push_additional_data(
                    &raw mut self.extra,
                    start,
                    self.pos.offset_from(start) as usize,
                );
            }
            if self.len != 0 {
                error(Error::ExtraBytes, pos, ptr::null());
                return false;
            }
            true
        }
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_shada_read_next_item(
    fp: *mut File,
    out: *mut Entry,
    flags: u32,
    limit: usize,
) -> Status {
    unsafe {
        loop {
            out.write(mem::zeroed());
            if eof(fp) {
                return Status::Finished;
            }
            let pos = (*fp).bytes_read;
            let mut kind = 0;
            let mut stamp = 0;
            let mut len = 0;
            for (allow_eof, field) in [(true, &mut kind), (false, &mut stamp), (false, &mut len)] {
                let status = reovim_shada_msgpack_read_uint64(fp, allow_eof, field);
                if status != Status::Success {
                    return status;
                }
            }
            if len > isize::MAX as u64 {
                error(Error::TooLong, pos, ptr::null());
                return Status::NotShaDa;
            }
            (*out).timestamp = stamp;
            (*out).owned = true;
            if kind == 0 {
                error(Error::Missing, pos, ptr::null());
                return Status::NotShaDa;
            }
            let len = len as usize;
            let unknown = kind > 11;
            let ignored = flags & (1 << if unknown { 12 } else { kind as u32 }) == 0
                || limit != 0 && len > limit.wrapping_mul(1024);
            let verify = ignored && pos == 0 && (kind == 10 || unknown);
            if ignored && !verify {
                let result = reovim_shada_sd_reader_skip(fp, len);
                if result != Status::Success {
                    return result;
                }
                continue;
            }
            let parse_pos = (*fp).bytes_read;
            let mut buf = file_try_read_buffered(fp, len);
            let allocated = buf.is_null();
            if allocated {
                buf = reovim_xmalloc(len, &raw const reovim_allocation_host).cast();
                let result = reovim_shada_fread_len(fp, buf, len);
                if result != Status::Success {
                    deallocate(buf);
                    return result;
                }
            }
            let mut reader = Reader {
                pos: buf,
                len,
                extra: mem::zeroed(),
                detail: ptr::null_mut(),
            };
            if verify || unknown && pos == 0 {
                let state = reader.skip();
                let status = reovim_shada_check_status(parse_pos, state, reader.len);
                if verify || status != Status::Success {
                    if allocated {
                        deallocate(buf)
                    }
                    if status != Status::Success {
                        return status;
                    }
                    continue;
                }
            }
            if unknown {
                (*out).kind = -1;
                (*out).data.unknown = Unknown {
                    kind,
                    len,
                    bytes: if allocated {
                        buf
                    } else {
                        reovim_xmemdup(buf.cast(), len, &raw const reovim_allocation_host).cast()
                    },
                };
                return Status::Success;
            }
            (*out).data = (*reovim_shada_parser.defaults.add(kind as usize)).data;
            (*out).kind = kind as i32;
            let success = reader.body(&mut *out, kind as i32, pos);
            if allocated {
                deallocate(buf)
            }
            if success {
                (*out).extra = reader.extra.items.cast();
                return Status::Success;
            }
            reovim_shada_free_shada_entry(out);
            (*out).kind = 0;
            deallocate(reader.detail);
            deallocate(reader.extra.items);
            return Status::Malformed;
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_shada_format_entry(
    source: *const Entry,
    out: *mut u8,
    prefix: *const c_char,
) -> *mut u8 {
    unsafe extern "C" {
        fn vim_snprintf_add(out: *mut u8, limit: usize, fmt: *const u8, ...) -> i32;
    }
    unsafe {
        let e = &*source;
        let prefix = CStr::from_ptr(prefix).to_bytes_with_nul();
        ptr::copy_nonoverlapping(prefix.as_ptr(), out, prefix.len());
        let kind: &CStr = match e.kind {
            -1 => c"Unknown { TODO }",
            0 => c"Missing",
            1 => c"Header { TODO }",
            2 => c"SearchPattern { TODO }",
            3 => c"SubString { TODO }",
            4 => c"HistoryEntry { TODO }",
            5 => c"Register { TODO }",
            6 => c"Variable { TODO }",
            9 => c"BufferList { TODO }",
            7 => c"GlobalMark",
            8 => c"Jump",
            10 => c"LocalMark",
            11 => c"Change",
            _ => c"",
        };
        if matches!(e.kind, 7 | 8 | 10 | 11) {
            let m = e.data.mark;
            let n = CStr::from_ptr(m.filename.cast()).count_bytes();
            let [line, col, coladd] = m.position;
            if matches!(e.kind, 7 | 10) {
                vim_snprintf_add(
                    out,
                    1023,
                    c"%s { name='%c', file=[%zu]\"%.512s\", pos={l=%d,c=%d,a=%d}, }"
                        .as_ptr()
                        .cast(),
                    kind.as_ptr(),
                    i32::from(m.name),
                    n,
                    m.filename,
                    line,
                    col,
                    coladd,
                );
            } else {
                vim_snprintf_add(
                    out,
                    1023,
                    c"%s { file=[%zu]\"%.512s\", pos={l=%d,c=%d,a=%d}, }"
                        .as_ptr()
                        .cast(),
                    kind.as_ptr(),
                    n,
                    m.filename,
                    line,
                    col,
                    coladd,
                );
            }
        } else {
            vim_snprintf_add(out, 1023, c"%s".as_ptr().cast(), kind.as_ptr());
        }
        *out.add(1) = if e.owned { b'T' } else { b'F' };
        out
    }
}
