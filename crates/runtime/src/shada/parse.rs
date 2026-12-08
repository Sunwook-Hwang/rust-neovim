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
unsafe fn dupz(s: ApiString) -> *mut u8 {
    // SAFETY: Caller passes a valid `ApiString` slice from MessagePack decoding.
    unsafe { xmemdupz(s.data.cast(), s.size).cast() }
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

unsafe fn error(id: Error, pos: u64, detail: *const u8) {
    // SAFETY: `fmt` is a static format string from `parser_message`; `detail` is valid when `error_has_detail(id)`.
    unsafe {
        let fmt = retired::parser_message(id as i32).cast();
        if error_has_detail(id) {
            semsg_fmt(fmt, &[FormatArg::Unsigned(pos), FormatArg::Str(detail)]);
        } else {
            semsg_fmt(fmt, &[FormatArg::Unsigned(pos)]);
        }
    }
}
unsafe extern "C" fn reovim_shada_check_status(pos: u64, status: i32, remaining: usize) -> Status {
    match classify_unpack_status(status, remaining) {
        Ok(()) => Status::Success,
        Err(id) => {
            // SAFETY: Main-thread error reporting with static format string and null detail.
            unsafe { error(id, pos, ptr::null()) };
            Status::NotShaDa
        }
    }
}
struct Reader {
    pos: *const u8,
    len: usize,
    extra: Vector<u8>,
    detail: *mut u8,
}
impl Reader {
    fn new(pos: *const u8, len: usize) -> Self {
        Self {
            pos,
            len,
            extra: Vector::default(),
            detail: ptr::null_mut(),
        }
    }

    fn take_extra(&mut self) -> Native {
        let items = self.extra.items.cast();
        self.extra = Vector::default();
        items
    }
}
impl Drop for Reader {
    fn drop(&mut self) {
        // SAFETY: `detail` and `extra.items` are either null, transferred via `take_extra`, or xmalloc-owned by this `Reader`.
        unsafe {
            xfree(self.detail.cast());
            xfree(self.extra.items.cast());
        }
    }
}
impl Reader {
    unsafe fn dict<T>(&mut self, value: *mut T, kind: usize, extra: *mut Vector<u8>) -> bool {
        unsafe {
            unpack_keydict(
                value.cast(),
                retired::parser_hash(kind),
                extra.cast(),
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
    unsafe fn payload(&mut self, e: &mut Entry) -> Result<usize, Error> {
        // SAFETY: `self.pos`/`self.len` point to a valid MessagePack payload buffer; `e.data` is initialized.
        unsafe {
            let ad = &raw mut self.extra;
            let is_unnamed_mark = matches!(e.data, EntryData::Jump(_) | EntryData::Change(_));
            match &mut e.data {
                EntryData::Header(_) => {}
                EntryData::Search(s) => {
                    if !self.dict(s, 0, ad) {
                        s.pattern = empty_api_string();
                        return Err(Error::SearchDict);
                    }
                    if !has(s.fields, 8) {
                        return Err(Error::SearchPattern);
                    }
                    s.pattern = copy_string(s.pattern, ptr::null_mut());
                }
                EntryData::GlobalMark(m)
                | EntryData::Jump(m)
                | EntryData::LocalMark(m)
                | EntryData::Change(m) => {
                    let mut dict = MarkDict::default();
                    if !self.dict(&raw mut dict, 1, ad) {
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
                        m.filename = dupz(dict.file);
                    }
                    validate_mark_fields(m.position[0], m.position[1], !m.filename.is_null())?;
                }
                EntryData::Register(r) => {
                    let mut d = RegDict::default();
                    if !self.dict(&raw mut d, 2, ad) {
                        xfree(d.lines.items.cast());
                        return Err(Error::RegDict);
                    }
                    if d.lines.size == 0 {
                        return Err(Error::RegLines);
                    }
                    r.count = d.lines.size;
                    r.contents = xmalloc(r.count * size_of::<ApiString>()).cast();
                    for i in 0..r.count {
                        r.contents
                            .add(i)
                            .write(copy_string(*d.lines.items.add(i), ptr::null_mut()));
                    }
                    xfree(d.lines.items.cast());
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
                    let s = self.string();
                    if s.data.is_null() {
                        return Err(Error::HistoryString);
                    }
                    validate_history_text(core::slice::from_raw_parts(s.data, s.size))?;
                    let search = kind == 1;
                    let separator = if search {
                        if n < 3 {
                            return Err(Error::SearchSeparator);
                        }
                        self.integer().ok_or(Error::SeparatorType)? as u8
                    } else {
                        0
                    };
                    let text = xmalloc(s.size + 2).cast::<u8>();
                    ptr::copy_nonoverlapping(s.data, text, s.size);
                    *text.add(s.size) = 0;
                    *text.add(s.size + 1) = separator;
                    *h = History {
                        kind,
                        text,
                        separator,
                    };
                    return Ok(n as usize - 2 - usize::from(search));
                }
                EntryData::Variable(v) => {
                    let n = self.array();
                    if n < 2 {
                        return Err(Error::VariableArray);
                    }
                    let name = self.string();
                    if name.data.is_null() {
                        return Err(Error::VariableName);
                    }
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
                EntryData::Substitution(sub) => {
                    let n = self.array();
                    if n < 1 {
                        return Err(Error::SubArray);
                    }
                    let s = self.string();
                    if s.data.is_null() {
                        return Err(Error::SubType);
                    }
                    *sub = dupz(s);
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
                        if !self.dict(&raw mut d, 3, &raw mut ext) {
                            xfree(ext.items.cast());
                            return Err(Error::BufferDict);
                        }
                        let filename = if has(d.fields, 2) {
                            dupz(d.file)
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
                            extra: ext.items.cast(),
                        });
                        validate_buffer_fields(pos[0], pos[1], !filename.is_null())?;
                    }
                }
                EntryData::Empty | EntryData::Unknown { .. } => std::process::abort(),
            }
            Ok(0)
        }
    }
    unsafe fn body(&mut self, e: &mut Entry, pos: u64) -> bool {
        unsafe {
            let additional = match self.payload(e) {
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
                    (&raw mut self.extra).cast(),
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
pub(super) unsafe fn reovim_shada_read_next_item(
    fp: *mut File,
    out: &mut Entry,
    flags: u32,
    limit: usize,
) -> Status {
    // SAFETY: Caller supplies valid `fp` on the main thread.
    unsafe {
        loop {
            *out = Entry::empty();
            if file_is_eof(&*fp) {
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
            let plan = match plan_item_header(kind, len, flags, limit, pos) {
                Ok(plan) => plan,
                Err(id) => {
                    if id == Error::Missing {
                        out.timestamp = stamp;
                        out.owned = true;
                    }
                    error(id, pos, ptr::null());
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
            let parse_pos = (*fp).bytes_read;
            let buffered = file_try_read_buffered(fp.cast(), len);
            let mut owned_buf = if buffered.is_null() {
                let mut v = vec![0u8; len];
                let result = reovim_shada_fread_len(fp, v.as_mut_ptr(), len);
                if result != Status::Success {
                    return result;
                }
                Some(v)
            } else {
                None
            };
            let buf: *const u8 = match &owned_buf {
                Some(v) => v.as_ptr(),
                None => buffered,
            };
            let mut reader = Reader::new(buf, len);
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
                let bytes = match owned_buf.take() {
                    Some(v) => v,
                    None => core::slice::from_raw_parts(buf, len).to_vec(),
                };
                out.data = EntryData::Unknown { kind, bytes };
                return Status::Success;
            }
            out.data = EntryData::default_for_kind(kind as i32);
            let success = reader.body(out, pos);
            drop(owned_buf);
            if success {
                out.extra = reader.take_extra();
                return Status::Success;
            }
            *out = Entry::empty();
            return Status::Malformed;
        }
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
