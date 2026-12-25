//! Decode one framed ShaDa record, preserving unrecognized fields and entries for later writes.
use super::{history::*, *};
use crate::{
    allocation::xmalloc,
    mpack::{
        MPACK_EOF, MPACK_ERROR, MPACK_MAX_OBJECT_DEPTH, MPACK_NOMEM, MPACK_OK, MPACK_TOKEN_ARRAY,
        MPACK_TOKEN_BIN, MPACK_TOKEN_MAP, MPACK_TOKEN_SINT, MPACK_TOKEN_STR, MPACK_TOKEN_UINT,
        Node, UnpackerReader, parser_pop_in_slice, parser_push_in_slice, read_slice, rtoken_slice,
        unpack_sint, unpack_uint,
    },
    value::decode::{decode_string, msgpack::unpack_typval},
};
use core::mem::size_of;

#[derive(Default)]
struct AdditionalBuf {
    count: u32,
    bytes: Vec<u8>,
}

impl AdditionalBuf {
    fn push(&mut self, data: &[u8]) {
        self.count = self.count.wrapping_add(1);
        self.bytes.extend_from_slice(data);
    }

    fn into_native(self) -> Native {
        if self.count == 0 {
            return ptr::null_mut();
        }
        let mut raw = Vec::with_capacity(8 + self.bytes.len());
        raw.extend_from_slice(&self.count.to_ne_bytes());
        raw.extend_from_slice(&(self.bytes.len() as u32).to_ne_bytes());
        raw.extend_from_slice(&self.bytes);
        dupz_bytes(&raw).cast()
    }
}

#[derive(Default)]
struct MarkDict<'a> {
    name: Option<i64>,
    line: Option<i64>,
    col: Option<i64>,
    file: Option<&'a [u8]>,
}

#[derive(Default)]
struct RegDict<'a> {
    lines: Vec<&'a [u8]>,
    unnamed: Option<bool>,
    kind: Option<i64>,
    name: Option<i64>,
    width: Option<i64>,
}

#[derive(Default)]
struct BufDict<'a> {
    line: Option<i64>,
    col: Option<i64>,
    file: Option<&'a [u8]>,
}
#[repr(i32)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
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
pub(super) fn dupz_bytes(bytes: &[u8]) -> *mut u8 {
    // SAFETY: `bytes` is a valid readable slice; `xmemdupz` allocates a NUL-terminated copy.
    unsafe { xmemdupz(bytes.as_ptr().cast(), bytes.len()).cast() }
}
fn dupz_with_sep(bytes: &[u8], sep: u8) -> *mut u8 {
    // SAFETY: Allocate `bytes.len() + 2` bytes for NUL-terminated text plus trailing separator byte.
    unsafe {
        let text = xmalloc(bytes.len() + 2).cast::<u8>();
        ptr::copy_nonoverlapping(bytes.as_ptr(), text, bytes.len());
        *text.add(bytes.len()) = 0;
        *text.add(bytes.len() + 1) = sep;
        text
    }
}
fn decode_str_value(bytes: &[u8], blob: bool) -> crate::value::Value {
    // SAFETY: `bytes` is a valid readable slice for `decode_string`.
    unsafe { decode_string(bytes.as_ptr(), bytes.len(), blob, false) }
}
fn dup_api_string(bytes: &[u8]) -> ApiString {
    ApiString {
        data: dupz_bytes(bytes),
        size: bytes.len(),
    }
}
fn alloc_api_strings(lines: &[&[u8]]) -> *mut ApiString {
    if lines.is_empty() {
        return ptr::null_mut();
    }
    // SAFETY: Allocates `lines.len()` `ApiString` slots via `xmalloc` (freed by `Entry::drop`).
    unsafe {
        let buf = xmalloc(lines.len() * size_of::<ApiString>()).cast::<ApiString>();
        for (slot, line) in core::slice::from_raw_parts_mut(buf, lines.len())
            .iter_mut()
            .zip(lines)
        {
            *slot = dup_api_string(line);
        }
        buf
    }
}
fn has(fields: u64, index: u32) -> bool {
    fields & (1u64 << index) != 0
}
fn error_has_detail(id: Error) -> bool {
    matches!(
        id,
        Error::SearchDict | Error::MarkDict | Error::RegDict | Error::BufferDict
    )
}

fn classify_unpack_status(status: i32, remaining: usize) -> Result<(), Error> {
    match (status, remaining) {
        (0, 0) => Ok(()),
        (0, _) => Err(Error::ExtraMsgpack),
        (1, _) => Err(Error::IncompleteMsgpack),
        _ => Err(Error::Parser),
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
struct ItemHeaderPlan {
    len: usize,
    unknown: bool,
    ignored: bool,
    verify: bool,
}

fn plan_item_header(
    kind: u64,
    len: u64,
    flags: u32,
    limit: usize,
    pos: u64,
) -> Result<ItemHeaderPlan, Error> {
    if len > isize::MAX as u64 {
        return Err(Error::TooLong);
    }
    if kind == 0 {
        return Err(Error::Missing);
    }
    let len = len as usize;
    let unknown = kind > 11;
    let flag_bit = if unknown { 12 } else { kind as u32 };
    let ignored = flags & (1u32 << flag_bit) == 0 || (limit != 0 && len > limit.wrapping_mul(1024));
    let verify = ignored && pos == 0 && (kind == 10 || unknown);
    Ok(ItemHeaderPlan {
        len,
        unknown,
        ignored,
        verify,
    })
}

fn validate_mark_fields(line: i32, col: i32, has_file: bool) -> Result<(), Error> {
    if !has_file {
        return Err(Error::MarkFile);
    }
    if line <= 0 {
        return Err(Error::MarkLine);
    }
    if col < 0 {
        return Err(Error::MarkCol);
    }
    Ok(())
}

fn validate_buffer_fields(line: i32, col: i32, has_file: bool) -> Result<(), Error> {
    if line <= 0 {
        return Err(Error::BufferLine);
    }
    if col < 0 {
        return Err(Error::BufferCol);
    }
    if !has_file {
        return Err(Error::BufferFile);
    }
    Ok(())
}

fn validate_history_text(bytes: &[u8]) -> Result<(), Error> {
    if bytes.contains(&0) {
        return Err(Error::HistoryZero);
    }
    Ok(())
}

fn error(id: Error, pos: u64, detail: Option<&CStr>) {
    let fmt = retired::parser_message(id as i32);
    if error_has_detail(id) {
        let detail_cstr = detail.unwrap_or(c"");
        report_semsg(
            fmt,
            &[FormatArg::Unsigned(pos), FormatArg::Str(detail_cstr)],
        );
    } else {
        report_semsg(fmt, &[FormatArg::Unsigned(pos)]);
    }
}
fn reovim_shada_check_status(pos: u64, status: i32, remaining: usize) -> Status {
    match classify_unpack_status(status, remaining) {
        Ok(()) => Status::Success,
        Err(id) => {
            error(id, pos, None);
            Status::NotShaDa
        }
    }
}
enum Detail {
    Static(&'static CStr),
    Owned(Vec<u8>),
}

enum ExtraSink<'b> {
    SelfExtra,
    Local(&'b mut AdditionalBuf),
}

enum DictError {
    Ok,
    Failed,
    NeedMore(&'static [u8]),
}

struct Reader<'a> {
    bytes: &'a [u8],
    extra: AdditionalBuf,
    detail: Option<Detail>,
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            extra: AdditionalBuf::default(),
            detail: None,
        }
    }

    fn remaining(&self) -> usize {
        self.bytes.len()
    }

    fn take_extra(&mut self) -> Native {
        core::mem::take(&mut self.extra).into_native()
    }

    fn detail_cstr(&self) -> Option<&CStr> {
        match &self.detail {
            Some(Detail::Static(c)) => Some(c),
            Some(Detail::Owned(v)) => CStr::from_bytes_until_nul(v).ok(),
            None => None,
        }
    }

    fn set_key_error(&mut self, key: &[u8], suffix: &[u8]) {
        let mut msg = Vec::with_capacity(4 + key.len() + suffix.len() + 1);
        msg.extend_from_slice(b"has ");
        msg.extend_from_slice(key);
        msg.extend_from_slice(suffix);
        msg.push(0);
        self.detail = Some(Detail::Owned(msg));
    }

    fn read_token(&mut self) -> Result<crate::mpack::Token, i32> {
        let (status, consumed, tok) = rtoken_slice(self.bytes);
        self.bytes = &self.bytes[consumed..];
        if status == MPACK_OK {
            Ok(tok)
        } else {
            Err(status)
        }
    }

    fn boolean(&mut self) -> Option<bool> {
        let (&byte, rest) = self.bytes.split_first()?;
        if byte & 0xfe != 0xc2 {
            return None;
        }
        self.bytes = rest;
        Some(byte & 1 != 0)
    }

    fn array(&mut self) -> isize {
        match self.read_token() {
            Ok(t) if t.kind == MPACK_TOKEN_ARRAY => t.length as isize,
            _ => -1,
        }
    }

    fn string(&mut self) -> Option<&'a [u8]> {
        let (status, consumed, tok) = rtoken_slice(self.bytes);
        if status == MPACK_OK && matches!(tok.kind, MPACK_TOKEN_STR | MPACK_TOKEN_BIN) {
            let rest = &self.bytes[consumed..];
            let len = tok.length as usize;
            if rest.len() >= len {
                let (s, tail) = rest.split_at(len);
                self.bytes = tail;
                return Some(s);
            }
        }
        None
    }

    fn integer(&mut self) -> Option<i64> {
        let t = self.read_token().ok()?;
        match t.kind {
            MPACK_TOKEN_UINT => Some(unpack_uint(t) as i64),
            MPACK_TOKEN_SINT => Some(unpack_sint(t)),
            _ => None,
        }
    }

    fn skip(&mut self) -> i32 {
        let mut tokbuf = UnpackerReader::default();
        let mut items = [Node::default(); MPACK_MAX_OBJECT_DEPTH as usize + 1];
        items[0].position = usize::MAX;
        let mut size = 0u32;
        while !self.bytes.is_empty() {
            let saved = self.bytes;
            let (st, n, tok) = read_slice(&mut tokbuf, self.bytes);
            self.bytes = &self.bytes[n..];
            if st == MPACK_EOF {
                continue;
            }
            if st == MPACK_ERROR {
                self.bytes = saved;
                return MPACK_ERROR;
            }
            if size == MPACK_MAX_OBJECT_DEPTH {
                self.bytes = saved;
                return MPACK_NOMEM;
            }
            let idx = parser_push_in_slice(&mut items, &mut size);
            items[idx].token = tok;
            while parser_pop_in_slice(&mut items, &mut size).is_some() {
                if size == 0 {
                    return MPACK_OK;
                }
            }
        }
        MPACK_EOF
    }

    fn read_str_array(&mut self, key: &[u8], out: &mut Vec<&'a [u8]>) -> DictError {
        let count = self.array();
        if count < 0 {
            self.set_key_error(key, b" key with non-array value");
            return DictError::Failed;
        }
        out.reserve(count as usize);
        for _ in 0..count as usize {
            let Some(item) = self.string() else {
                self.set_key_error(key, b" array with non-binary value");
                return DictError::Failed;
            };
            out.push(item);
        }
        DictError::Ok
    }

    fn unpack_map(
        &mut self,
        mut sink: ExtraSink<'_>,
        mut on_key: impl FnMut(&mut Self, &[u8]) -> Option<(u32, DictError)>,
    ) -> bool {
        let count = match self.read_token() {
            Ok(t) if t.kind == MPACK_TOKEN_MAP => t.length as usize,
            _ => {
                self.detail = Some(Detail::Static(c"is not a dict"));
                return false;
            }
        };
        let mut seen = 0u64;
        for _ in 0..count {
            let entry_start = self.bytes;
            let Some(key) = self.string() else {
                self.detail = Some(Detail::Static(c"has key value which is not a string"));
                return false;
            };
            if key.is_empty() {
                self.detail = Some(Detail::Static(c"has empty key"));
                return false;
            }
            let Some((bit, res)) = on_key(self, key) else {
                if self.skip() != 0 {
                    return false;
                }
                let consumed = entry_start.len() - self.bytes.len();
                let extra = match &mut sink {
                    ExtraSink::SelfExtra => &mut self.extra,
                    ExtraSink::Local(buf) => *buf,
                };
                extra.push(&entry_start[..consumed]);
                continue;
            };
            let flag = 1u64 << bit;
            if seen & flag != 0 {
                self.detail = Some(Detail::Static(c"duplicate key"));
                return false;
            }
            seen |= flag;
            match res {
                DictError::Ok => {}
                DictError::Failed => return false,
                DictError::NeedMore(suffix) => {
                    self.set_key_error(key, suffix);
                    return false;
                }
            }
        }
        true
    }

    fn read_bool_field(&mut self, slot: &mut bool) -> DictError {
        match self.boolean() {
            Some(v) => {
                *slot = v;
                DictError::Ok
            }
            None => DictError::NeedMore(b" key value which is not a boolean"),
        }
    }

    fn read_opt_bool_field(&mut self, slot: &mut Option<bool>) -> DictError {
        match self.boolean() {
            Some(v) => {
                *slot = Some(v);
                DictError::Ok
            }
            None => DictError::NeedMore(b" key value which is not a boolean"),
        }
    }

    fn read_i64_field(&mut self, slot: &mut i64) -> DictError {
        match self.integer() {
            Some(v) => {
                *slot = v;
                DictError::Ok
            }
            None => DictError::NeedMore(b" key value which is not an integer"),
        }
    }

    fn read_opt_i64_field(&mut self, slot: &mut Option<i64>) -> DictError {
        match self.integer() {
            Some(v) => {
                *slot = Some(v);
                DictError::Ok
            }
            None => DictError::NeedMore(b" key value which is not an integer"),
        }
    }

    fn read_opt_str_field(&mut self, slot: &mut Option<&'a [u8]>) -> DictError {
        match self.string() {
            Some(v) => {
                *slot = Some(v);
                DictError::Ok
            }
            None => DictError::NeedMore(b" key value which is not a binary"),
        }
    }

    fn unpack_search(&mut self, s: &mut Search) -> Option<&'a [u8]> {
        let mut pat = None;
        let mut fields = 0u64;
        let ok = self.unpack_map(ExtraSink::SelfExtra, |r, key| {
            let (bit, res) = match key {
                b"sb" => (1, r.read_bool_field(&mut s.backward)),
                b"sc" => (2, r.read_bool_field(&mut s.smartcase)),
                b"se" => (3, r.read_bool_field(&mut s.at_end)),
                b"sh" => (4, r.read_bool_field(&mut s.highlight)),
                b"sl" => (5, r.read_bool_field(&mut s.has_offset)),
                b"sm" => (6, r.read_bool_field(&mut s.magic)),
                b"so" => (7, r.read_i64_field(&mut s.offset)),
                b"sp" => (8, r.read_opt_str_field(&mut pat)),
                b"ss" => (9, r.read_bool_field(&mut s.substitute)),
                b"su" => (10, r.read_bool_field(&mut s.last)),
                _ => return None,
            };
            fields |= 1u64 << bit;
            Some((bit, res))
        });
        s.fields = fields;
        if ok { Some(pat.unwrap_or(&[])) } else { None }
    }

    fn unpack_mark(&mut self, m: &mut MarkDict<'a>) -> bool {
        self.unpack_map(ExtraSink::SelfExtra, |r, key| match key {
            b"c" => Some((1, r.read_opt_i64_field(&mut m.col))),
            b"f" => Some((2, r.read_opt_str_field(&mut m.file))),
            b"l" => Some((3, r.read_opt_i64_field(&mut m.line))),
            b"n" => Some((4, r.read_opt_i64_field(&mut m.name))),
            _ => None,
        })
    }

    fn unpack_register(&mut self, reg: &mut RegDict<'a>) -> bool {
        self.unpack_map(ExtraSink::SelfExtra, |r, key| match key {
            b"n" => Some((1, r.read_opt_i64_field(&mut reg.name))),
            b"rc" => Some((2, r.read_str_array(key, &mut reg.lines))),
            b"rt" => Some((3, r.read_opt_i64_field(&mut reg.kind))),
            b"ru" => Some((4, r.read_opt_bool_field(&mut reg.unnamed))),
            b"rw" => Some((5, r.read_opt_i64_field(&mut reg.width))),
            _ => None,
        })
    }

    fn unpack_buf(&mut self, buf: &mut BufDict<'a>, ext: &mut AdditionalBuf) -> bool {
        self.unpack_map(ExtraSink::Local(ext), |r, key| match key {
            b"c" => Some((1, r.read_opt_i64_field(&mut buf.col))),
            b"f" => Some((2, r.read_opt_str_field(&mut buf.file))),
            b"l" => Some((3, r.read_opt_i64_field(&mut buf.line))),
            _ => None,
        })
    }

    fn payload(&mut self, e: &mut Entry) -> Result<usize, Error> {
        let is_unnamed_mark = matches!(e.data, EntryData::Jump(_) | EntryData::Change(_));
        match &mut e.data {
            EntryData::Header(_) => {}
            EntryData::Search(s) => {
                let Some(pat) = self.unpack_search(s) else {
                    return Err(Error::SearchDict);
                };
                if !has(s.fields, 8) {
                    return Err(Error::SearchPattern);
                }
                s.pattern = dup_api_string(pat);
            }
            EntryData::GlobalMark(m)
            | EntryData::Jump(m)
            | EntryData::LocalMark(m)
            | EntryData::Change(m) => {
                let mut dict = MarkDict::default();
                if !self.unpack_mark(&mut dict) {
                    return Err(Error::MarkDict);
                }
                if let Some(name) = dict.name {
                    if is_unnamed_mark {
                        return Err(Error::MarkName);
                    }
                    m.name = name as u8;
                }
                if let Some(line) = dict.line {
                    m.position[0] = line as i32;
                }
                if let Some(col) = dict.col {
                    m.position[1] = col as i32;
                }
                if let Some(file) = dict.file {
                    m.filename = dupz_bytes(file);
                }
                validate_mark_fields(m.position[0], m.position[1], !m.filename.is_null())?;
            }
            EntryData::Register(r) => {
                let mut d = RegDict::default();
                if !self.unpack_register(&mut d) {
                    return Err(Error::RegDict);
                }
                if d.lines.is_empty() {
                    return Err(Error::RegLines);
                }
                r.count = d.lines.len();
                r.contents = alloc_api_strings(&d.lines);
                if let Some(unnamed) = d.unnamed {
                    r.unnamed = unnamed;
                }
                if let Some(kind) = d.kind {
                    r.kind = i32::from(kind as u8);
                }
                if let Some(name) = d.name {
                    r.name = name as u8;
                }
                if let Some(width) = d.width {
                    r.width = width as usize;
                }
            }
            EntryData::History(h) => {
                let n = self.array();
                if n < 2 {
                    return Err(Error::HistoryArray);
                }
                let kind = self.integer().ok_or(Error::HistoryType)? as u8;
                let s = self.string().ok_or(Error::HistoryString)?;
                validate_history_text(s)?;
                let search = kind == 1;
                let separator = if search {
                    if n < 3 {
                        return Err(Error::SearchSeparator);
                    }
                    self.integer().ok_or(Error::SeparatorType)? as u8
                } else {
                    0
                };
                *h = History {
                    kind,
                    text: dupz_with_sep(s, separator),
                    bytes: s.into(),
                    separator,
                };
                return Ok(n as usize - 2 - usize::from(search));
            }
            EntryData::Variable(v) => {
                let n = self.array();
                if n < 2 {
                    return Err(Error::VariableArray);
                }
                let name = self.string().ok_or(Error::VariableName)?;
                v.name = dupz_bytes(name);
                if let Some(s) = self.string() {
                    let blob = n > 2;
                    if blob && self.integer() != Some(10) {
                        return Err(Error::VariableType);
                    }
                    v.value = decode_str_value(s, blob);
                    return Ok(n as usize - 2 - usize::from(blob));
                }
                let mut pos = self.bytes.as_ptr();
                let mut len = self.bytes.len();
                // SAFETY: `pos` and `len` denote a valid readable slice within `'a`, and `v.value` is writable.
                let status = unsafe { unpack_typval(&raw mut pos, &raw mut len, &raw mut v.value) };
                let consumed = self.bytes.len().saturating_sub(len);
                self.bytes = &self.bytes[consumed..];
                if status != 0 {
                    return Err(Error::VariableValue);
                }
                return Ok(n as usize - 2);
            }
            EntryData::Substitution(sub) => {
                let n = self.array();
                if n < 1 {
                    return Err(Error::SubArray);
                }
                let s = self.string().ok_or(Error::SubType)?;
                *sub = dupz_bytes(s);
                return Ok(n as usize - 1);
            }
            EntryData::Buffers(items) => {
                let n = self.array();
                if n < 0 {
                    return Err(Error::BufferArray);
                }
                if n == 0 {
                    return Ok(0);
                }
                items.reserve(n as usize);
                for _ in 0..n as usize {
                    let mut d = BufDict::default();
                    let mut ext = AdditionalBuf::default();
                    if !self.unpack_buf(&mut d, &mut ext) {
                        return Err(Error::BufferDict);
                    }
                    let filename = d.file.map_or(ptr::null_mut(), dupz_bytes);
                    let pos = [d.line.unwrap_or(1) as i32, d.col.unwrap_or(0) as i32, 0];
                    items.push(Buffer {
                        pos,
                        filename,
                        extra: ext.into_native(),
                    });
                    validate_buffer_fields(pos[0], pos[1], !filename.is_null())?;
                }
            }
            EntryData::Empty | EntryData::Unknown { .. } => std::process::abort(),
        }
        Ok(0)
    }
    fn body(&mut self, e: &mut Entry, pos: u64) -> bool {
        let additional = match self.payload(e) {
            Ok(n) => n,
            Err(id) => {
                error(id, pos, self.detail_cstr());
                return false;
            }
        };
        for _ in 0..additional {
            let start = self.bytes;
            if self.skip() != 0 {
                return false;
            }
            let consumed = start.len() - self.bytes.len();
            self.extra.push(&start[..consumed]);
        }
        if !self.bytes.is_empty() {
            error(Error::ExtraBytes, pos, None);
            return false;
        }
        true
    }
}
pub(super) fn reovim_shada_read_next_item(
    fp: &mut File,
    out: &mut Entry,
    flags: u32,
    limit: usize,
) -> Status {
    loop {
        *out = Entry::empty();
        if file_is_eof(fp) {
            return Status::Finished;
        }
        let pos = fp.bytes_read;
        let kind = match reovim_shada_msgpack_read_uint64(fp, true) {
            Ok(v) => v,
            Err(status) => return status,
        };
        let stamp = match reovim_shada_msgpack_read_uint64(fp, false) {
            Ok(v) => v,
            Err(status) => return status,
        };
        let len = match reovim_shada_msgpack_read_uint64(fp, false) {
            Ok(v) => v,
            Err(status) => return status,
        };
        let plan = match plan_item_header(kind, len, flags, limit, pos) {
            Ok(plan) => plan,
            Err(id) => {
                if id == Error::Missing {
                    out.timestamp = stamp;
                    out.owned = true;
                }
                error(id, pos, None);
                return Status::NotShaDa;
            }
        };
        out.timestamp = stamp;
        out.owned = true;
        let ItemHeaderPlan {
            len,
            unknown,
            ignored,
            verify,
        } = plan;
        if ignored && !verify {
            let result = reovim_shada_sd_reader_skip(fp, len);
            if result != Status::Success {
                return result;
            }
            continue;
        }
        let parse_pos = fp.bytes_read;
        let owned_buf;
        let slice: &[u8] = if let Some(buffered) = file_try_read_slice(fp, len) {
            owned_buf = None;
            buffered
        } else {
            reovim_base::allocation::check_size(len);
            let mut v = vec![0u8; len];
            let result = reovim_shada_fread_len(fp, &mut v);
            if result != Status::Success {
                return result;
            }
            owned_buf = Some(v);
            owned_buf.as_deref().unwrap()
        };
        let mut reader = Reader::new(slice);
        if verify || unknown && pos == 0 {
            let state = reader.skip();
            let status = reovim_shada_check_status(parse_pos, state, reader.remaining());
            if verify || status != Status::Success {
                if status != Status::Success {
                    return status;
                }
                continue;
            }
        }
        if unknown {
            drop(reader);
            let bytes = match owned_buf {
                Some(v) => v,
                None => slice.to_vec(),
            };
            out.data = EntryData::Unknown { kind, bytes };
            return Status::Success;
        }
        out.data = EntryData::default_for_kind(kind as i32);
        let success = reader.body(out, pos);
        if success {
            out.extra = reader.take_extra();
            return Status::Success;
        }
        *out = Entry::empty();
        return Status::Malformed;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_unpack_status_maps_codes_and_remaining_bytes() {
        assert_eq!(classify_unpack_status(0, 0), Ok(()));
        assert_eq!(classify_unpack_status(0, 4), Err(Error::ExtraMsgpack));
        assert_eq!(classify_unpack_status(1, 0), Err(Error::IncompleteMsgpack));
        assert_eq!(classify_unpack_status(1, 7), Err(Error::IncompleteMsgpack));
        assert_eq!(classify_unpack_status(2, 0), Err(Error::Parser));
        assert_eq!(classify_unpack_status(-1, 3), Err(Error::Parser));
    }

    #[test]
    fn error_has_detail_matches_only_dict_errors() {
        assert!(error_has_detail(Error::SearchDict));
        assert!(error_has_detail(Error::MarkDict));
        assert!(error_has_detail(Error::RegDict));
        assert!(error_has_detail(Error::BufferDict));
        assert!(!error_has_detail(Error::Parser));
        assert!(!error_has_detail(Error::TooLong));
        assert!(!error_has_detail(Error::ExtraBytes));
    }

    #[test]
    fn plan_item_header_rejects_missing_and_oversized() {
        assert_eq!(plan_item_header(0, 10, u32::MAX, 0, 0), Err(Error::Missing));
        assert_eq!(
            plan_item_header(2, (isize::MAX as u64) + 1, u32::MAX, 0, 0),
            Err(Error::TooLong)
        );
    }

    #[test]
    fn plan_item_header_computes_unknown_ignored_and_verify() {
        // Known item allowed by flags and within limit.
        assert_eq!(
            plan_item_header(5, 512, 1 << 5, 1, 10),
            Ok(ItemHeaderPlan {
                len: 512,
                unknown: false,
                ignored: false,
                verify: false,
            })
        );
        // Exceeds limit (1 * 1024) -> ignored.
        assert_eq!(
            plan_item_header(5, 1025, 1 << 5, 1, 10),
            Ok(ItemHeaderPlan {
                len: 1025,
                unknown: false,
                ignored: true,
                verify: false,
            })
        );
        // Local mark (kind 10) at pos 0 when ignored requires verification.
        assert_eq!(
            plan_item_header(10, 64, 0, 0, 0),
            Ok(ItemHeaderPlan {
                len: 64,
                unknown: false,
                ignored: true,
                verify: true,
            })
        );
        // Unknown kind (> 11) checks bit 12 and verifies at pos 0 when ignored.
        assert_eq!(
            plan_item_header(42, 16, 0, 0, 0),
            Ok(ItemHeaderPlan {
                len: 16,
                unknown: true,
                ignored: true,
                verify: true,
            })
        );
        assert_eq!(
            plan_item_header(42, 16, 1 << 12, 0, 0),
            Ok(ItemHeaderPlan {
                len: 16,
                unknown: true,
                ignored: false,
                verify: false,
            })
        );
    }

    #[test]
    fn validate_mark_and_buffer_fields_preserve_error_order() {
        assert_eq!(validate_mark_fields(1, 0, true), Ok(()));
        assert_eq!(validate_mark_fields(0, -1, false), Err(Error::MarkFile));
        assert_eq!(validate_mark_fields(0, -1, true), Err(Error::MarkLine));
        assert_eq!(validate_mark_fields(1, -1, true), Err(Error::MarkCol));

        assert_eq!(validate_buffer_fields(1, 0, true), Ok(()));
        assert_eq!(validate_buffer_fields(0, -1, false), Err(Error::BufferLine));
        assert_eq!(validate_buffer_fields(1, -1, false), Err(Error::BufferCol));
        assert_eq!(validate_buffer_fields(1, 0, false), Err(Error::BufferFile));
    }

    #[test]
    fn validate_history_text_rejects_embedded_nul() {
        assert_eq!(validate_history_text(b""), Ok(()));
        assert_eq!(validate_history_text(b":write"), Ok(()));
        assert_eq!(
            validate_history_text(b":write\0extra"),
            Err(Error::HistoryZero)
        );
    }

    #[test]
    fn reader_primitives_and_skip_are_safe() {
        // [ -5, "hi", true ]
        let bytes = [0x93, 0xfb, 0xa2, b'h', b'i', 0xc3];
        let mut r = Reader::new(&bytes);
        assert_eq!(r.array(), 3);
        assert_eq!(r.integer(), Some(-5));
        assert_eq!(r.string(), Some(&b"hi"[..]));
        assert_eq!(r.boolean(), Some(true));
        assert_eq!(r.remaining(), 0);

        // Skip nested map and string, verify trailing bytes preserved.
        let nested = [0x81, 0xa1, b'k', 0x92, 0x01, 0xa2, b'x', b'y', 0x7f];
        let mut r2 = Reader::new(&nested);
        assert_eq!(r2.skip(), MPACK_OK);
        assert_eq!(r2.remaining(), 1);
        assert_eq!(r2.integer(), Some(0x7f));

        // Truncated string and invalid tag.
        let mut trunc = Reader::new(&[0xa5, b'a', b'b']);
        assert_eq!(trunc.skip(), MPACK_EOF);
        let mut invalid = Reader::new(&[0xc1]);
        assert_eq!(invalid.skip(), MPACK_ERROR);
    }

    #[test]
    fn reader_unpack_dicts_and_errors_are_safe() {
        // { "c": 4, "f": "/tmp/a", "l": 12, "x": 99 }
        let buf_item = [
            0x84, 0xa1, b'c', 0x04, 0xa1, b'f', 0xa6, b'/', b't', b'm', b'p', b'/', b'a', 0xa1,
            b'l', 0x0c, 0xa1, b'x', 0x63,
        ];
        let mut r = Reader::new(&buf_item);
        let mut dict = BufDict::default();
        let mut ext = AdditionalBuf::default();
        assert!(r.unpack_buf(&mut dict, &mut ext));
        assert_eq!(r.remaining(), 0);
        assert_eq!(dict.col, Some(4));
        assert_eq!(dict.line, Some(12));
        assert_eq!(dict.file, Some(&b"/tmp/a"[..]));
        assert_eq!(ext.count, 1);
        assert_eq!(ext.bytes, &[0xa1, b'x', 0x63]);

        // Duplicate key error.
        let dup = [0x82, 0xa1, b'c', 0x01, 0xa1, b'c', 0x02];
        let mut r_dup = Reader::new(&dup);
        assert!(!r_dup.unpack_mark(&mut MarkDict::default()));
        assert_eq!(r_dup.detail_cstr(), Some(c"duplicate key"));

        // Non-dict error.
        let mut r_non = Reader::new(&[0x90]);
        assert!(!r_non.unpack_register(&mut RegDict::default()));
        assert_eq!(r_non.detail_cstr(), Some(c"is not a dict"));

        // Type mismatch error formats dynamic CStr detail.
        let bad_type = [0x81, 0xa2, b'r', b'c', 0x01];
        let mut r_bad = Reader::new(&bad_type);
        assert!(!r_bad.unpack_register(&mut RegDict::default()));
        assert_eq!(
            r_bad.detail_cstr(),
            Some(c"has rc key with non-array value")
        );
    }
}
