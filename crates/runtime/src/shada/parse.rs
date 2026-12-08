//! Decode one framed ShaDa record, preserving unrecognized fields and entries for later writes.
use super::{history::*, *};
use crate::{
    allocation::xmalloc,
    event::unpacker::{
        push_additional_data, unpack_array, unpack_integer, unpack_keydict, unpack_skip,
        unpack_string,
    },
    filesystem::buffered::file_try_read_buffered,
    value::decode::{decode_string, msgpack::unpack_typval},
};
use core::mem::size_of;
use reovim_ui::api::helpers::reovim_api_copy_string as copy_string;
#[repr(C)]
struct Vector<T> {
    pub size: usize,
    capacity: usize,
    pub items: *mut T,
}
impl<T> Default for Vector<T> {
    fn default() -> Self {
        Self {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        }
    }
}
impl<T> Vector<T> {
    fn take_items(&mut self) -> *mut T {
        let items = self.items;
        self.items = ptr::null_mut();
        self.size = 0;
        self.capacity = 0;
        items
    }
}
impl<T> Drop for Vector<T> {
    fn drop(&mut self) {
        // SAFETY: `items` is either null, transferred via `take_items`, or xmalloc-allocated by `unpack_keydict`/`push_additional_data`.
        unsafe { xfree(self.items.cast()) };
    }
}
fn empty_api_string() -> ApiString {
    ApiString {
        data: ptr::null_mut(),
        size: 0,
    }
}
#[repr(C)]
struct MarkDict {
    fields: u64,
    name: i64,
    line: i64,
    col: i64,
    file: ApiString,
}
impl Default for MarkDict {
    fn default() -> Self {
        Self {
            fields: 0,
            name: 0,
            line: 0,
            col: 0,
            file: empty_api_string(),
        }
    }
}
#[repr(C)]
#[derive(Default)]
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
impl Default for BufDict {
    fn default() -> Self {
        Self {
            fields: 0,
            line: 0,
            col: 0,
            file: empty_api_string(),
        }
    }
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
fn dupz_bytes(bytes: &[u8]) -> *mut u8 {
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
        report_semsg(fmt, &[MsgArg::Unsigned(pos), MsgArg::Str(detail_cstr)]);
    } else {
        report_semsg(fmt, &[MsgArg::Unsigned(pos)]);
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
struct Reader<'a> {
    pos: *const u8,
    len: usize,
    extra: Vector<u8>,
    detail: *mut u8,
    _lifetime: core::marker::PhantomData<&'a [u8]>,
}
impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self {
            pos: bytes.as_ptr(),
            len: bytes.len(),
            extra: Vector::default(),
            detail: ptr::null_mut(),
            _lifetime: core::marker::PhantomData,
        }
    }

    fn take_extra(&mut self) -> Native {
        self.extra.take_items().cast()
    }

    fn dupz_api(&self, s: ApiString) -> *mut u8 {
        dupz_bytes(if s.size == 0 || s.data.is_null() {
            &[]
        } else {
            // SAFETY: `s` was decoded by `unpack_keydict` from `self`'s live `'a` slice.
            unsafe { core::slice::from_raw_parts(s.data, s.size) }
        })
    }

    fn detail_cstr(&self) -> Option<&CStr> {
        if self.detail.is_null() {
            None
        } else {
            // SAFETY: `self.detail` is set by `unpack_keydict` to a NUL-terminated xmalloc string.
            Some(unsafe { CStr::from_ptr(self.detail.cast()) })
        }
    }
}
impl Drop for Reader<'_> {
    fn drop(&mut self) {
        // SAFETY: `detail` is null or xmalloc-allocated by `unpack_keydict`; `self.extra` drops via `Vector::drop`.
        unsafe { xfree(self.detail.cast()) };
    }
}
enum DictTarget<'b> {
    Search(&'b mut Search),
    Mark(&'b mut MarkDict),
    Reg(&'b mut RegDict),
    Buf(&'b mut BufDict, &'b mut Vector<u8>),
}

impl<'a> Reader<'a> {
    fn unpack_dict(&mut self, target: DictTarget<'_>) -> bool {
        let (value, kind, extra): (*mut c_void, usize, *mut Vector<u8>) = match target {
            DictTarget::Search(v) => ((&raw mut *v).cast(), 0, &raw mut self.extra),
            DictTarget::Mark(v) => ((&raw mut *v).cast(), 1, &raw mut self.extra),
            DictTarget::Reg(v) => ((&raw mut *v).cast(), 2, &raw mut self.extra),
            DictTarget::Buf(v, ext) => ((&raw mut *v).cast(), 3, &raw mut *ext),
        };
        // SAFETY: Each `DictTarget` variant pairs its typed struct pointer with its exact keydict hash index; `self.pos`/`self.len` are a valid `'a` slice.
        unsafe {
            unpack_keydict(
                value,
                retired::parser_hash(kind),
                extra.cast(),
                &raw mut self.pos,
                &raw mut self.len,
                &raw mut self.detail,
            )
        }
    }
    fn array(&mut self) -> isize {
        // SAFETY: `self.pos`/`self.len` denote a valid readable slice within `'a`.
        unsafe { unpack_array(&raw mut self.pos, &raw mut self.len) }
    }
    fn string(&mut self) -> Option<&'a [u8]> {
        // SAFETY: `self.pos`/`self.len` denote a valid readable slice within `'a`; non-null `ApiString` borrows from it.
        unsafe {
            let s = unpack_string(&raw mut self.pos, &raw mut self.len);
            (!s.data.is_null()).then(|| core::slice::from_raw_parts(s.data, s.size))
        }
    }
    fn integer(&mut self) -> Option<i64> {
        let mut n = 0;
        // SAFETY: `self.pos`/`self.len` denote a valid readable slice within `'a`.
        unsafe { unpack_integer(&raw mut self.pos, &raw mut self.len, &raw mut n).then_some(n) }
    }
    fn skip(&mut self) -> i32 {
        // SAFETY: `self.pos`/`self.len` denote a valid readable slice within `'a`.
        unsafe { unpack_skip(&raw mut self.pos, &raw mut self.len) }
    }
    fn payload(&mut self, e: &mut Entry) -> Result<usize, Error> {
        let is_unnamed_mark = matches!(e.data, EntryData::Jump(_) | EntryData::Change(_));
        match &mut e.data {
            EntryData::Header(_) => {}
            EntryData::Search(s) => {
                if !self.unpack_dict(DictTarget::Search(s)) {
                    s.pattern = empty_api_string();
                    return Err(Error::SearchDict);
                }
                if !has(s.fields, 8) {
                    return Err(Error::SearchPattern);
                }
                // SAFETY: `s.pattern` was decoded from `self`'s live MessagePack buffer.
                s.pattern = unsafe { copy_string(s.pattern, ptr::null_mut()) };
            }
            EntryData::GlobalMark(m)
            | EntryData::Jump(m)
            | EntryData::LocalMark(m)
            | EntryData::Change(m) => {
                let mut dict = MarkDict::default();
                if !self.unpack_dict(DictTarget::Mark(&mut dict)) {
                    return Err(Error::MarkDict);
                }
                if has(dict.fields, 4) {
                    if is_unnamed_mark {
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
                    m.filename = self.dupz_api(dict.file);
                }
                validate_mark_fields(m.position[0], m.position[1], !m.filename.is_null())?;
            }
            EntryData::Register(r) => {
                let mut d = RegDict::default();
                if !self.unpack_dict(DictTarget::Reg(&mut d)) {
                    return Err(Error::RegDict);
                }
                if d.lines.size == 0 {
                    return Err(Error::RegLines);
                }
                r.count = d.lines.size;
                // SAFETY: `d.lines.items` has `r.count` decoded `ApiString` entries; `d.lines` frees itself on drop.
                unsafe {
                    r.contents = xmalloc(r.count * size_of::<ApiString>()).cast();
                    for i in 0..r.count {
                        r.contents
                            .add(i)
                            .write(copy_string(*d.lines.items.add(i), ptr::null_mut()));
                    }
                }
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
                // SAFETY: `self.pos`/`self.len` denote a valid readable slice within `'a`.
                if unsafe { unpack_typval(&raw mut self.pos, &raw mut self.len, &raw mut v.value) }
                    != 0
                {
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
                    let mut ext = Vector::<u8>::default();
                    if !self.unpack_dict(DictTarget::Buf(&mut d, &mut ext)) {
                        return Err(Error::BufferDict);
                    }
                    let filename = if has(d.fields, 2) {
                        self.dupz_api(d.file)
                    } else {
                        ptr::null_mut()
                    };
                    let pos = [
                        if has(d.fields, 3) { d.line as i32 } else { 1 },
                        if has(d.fields, 1) { d.col as i32 } else { 0 },
                        0,
                    ];
                    items.push(Buffer {
                        pos,
                        filename,
                        extra: ext.take_items().cast(),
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
            let start = self.pos;
            if self.skip() != 0 {
                return false;
            }
            // SAFETY: `start` and `self.pos` lie within the same `'a` slice; `self.pos >= start`.
            unsafe {
                push_additional_data(
                    (&raw mut self.extra).cast(),
                    start,
                    self.pos.offset_from(start) as usize,
                );
            }
        }
        if self.len != 0 {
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
            let status = reovim_shada_check_status(parse_pos, state, reader.len);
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
}
