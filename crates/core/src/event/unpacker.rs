//! MessagePack streaming, RPC/redraw state and borrowed keydict decoding.
use super::grid_row::{Cell, GridRow};
use super::unpacker_retired::{
    EXT_OBJECT_TYPE_MAX, EXT_OBJECT_TYPE_SHIFT, K_ERROR_TYPE_EXCEPTION, K_ERROR_TYPE_VALIDATION,
    ui_client_get_redraw_handler,
};
use crate::mpack::{
    MPACK_EOF, MPACK_ERROR, MPACK_MAX_OBJECT_DEPTH, MPACK_NOMEM, MPACK_OK, Token,
    UnpackerReader as Reader, Value, read_slice, rtoken_slice, token_ext_type,
};
use crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_dispatch_native as find_api_handler;
use crate::{
    allocation::Arena,
    script::api_object::{
        ApiArray as Array, ApiData, ApiError as Error, ApiObject as Object, ApiPair,
        ApiString as String,
    },
    script::{
        api_build::{arena_array_of, arena_dict_of},
        api_own::{OwnedError, set_error},
        api_value::ApiValue,
    },
    upcalls_l6_ui::reovim_upcall_l6u_cl_ascii_runs_negotiated,
};
use core::mem;
use reovim_base::editor_globals::grid_line_buf_size;
const NIL: i32 = 1;
const BOOL: i32 = 2;
const UINT: i32 = 3;
const SINT: i32 = 4;
const FLOAT: i32 = 5;
const CHUNK: i32 = 6;
const ARRAY: i32 = 7;
const MAP: i32 = 8;
const BIN: i32 = 9;
const STR: i32 = 10;
const EXT: i32 = 11;
pub use crate::value::abi_types::UiClientHandler as UiHandler;
/// What an API request handler returns: either a heap-owned value that drops with the reply,
/// or a value borrowed from the call's arena (or a plain scalar).
pub enum ApiReply {
    Owned(crate::script::api_own::OwnedObject),
    Lent(Object),
}
impl ApiReply {
    #[inline]
    pub fn as_object(&self) -> &Object {
        match self {
            Self::Owned(value) => value.get(),
            Self::Lent(value) => value,
        }
    }

    #[inline]
    pub fn as_object_mut(&mut self) -> &mut Object {
        match self {
            Self::Owned(value) => value.get_mut(),
            Self::Lent(value) => value,
        }
    }
}
/// Checks the arguments of a request, runs it and gives its result.
pub type Dispatch = fn(u64, &Array, &mut Arena, &mut Error) -> ApiReply;
pub type UiDispatch = unsafe extern "C" fn(Array);

/// The requests that the channel does not treat like every other one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Role {
    #[default]
    Call,
    GetMode,
    Paste,
    ResizeUi,
    Redraw,
}
#[derive(Clone, Copy, Default)]
pub struct Handler {
    pub name: &'static [u8],
    pub function: Option<Dispatch>,
    pub fast: bool,
    pub role: Role,
}
/// A decoded `grid_line` event: grid, row and start column, then the cells.
#[derive(Default)]
pub struct GridEvent {
    pub args: [i32; 3],
    pub cell: i32,
    pub count: i32,
    pub attr: i32,
    pub clear: i32,
    pub wrap: bool,
    pub row: GridRow,
}
/// What a channel got.
pub enum Message {
    /// A request, or a notification, for `handler`. Without a function `error` says why.
    Request {
        notification: bool,
        request: u32,
        handler: Handler,
        args: Object,
        error: OwnedError,
        arena: Arena,
    },
    Response {
        request: u32,
        errored: bool,
        result: Object,
        arena: Arena,
    },
    /// One call of a redraw event.
    Redraw {
        event: UiHandler,
        args: Object,
        arena: Arena,
    },
    /// One line of the grid. It goes back with [`Unpacker::reuse_line`].
    Line(GridEvent),
}

/// Why there is no message.
pub enum NoMessage {
    /// The bytes end before the message does.
    Incomplete,
    /// The bytes are no message. The channel reads no more.
    Invalid(OwnedError),
}

/// Reads the messages of one channel out of the pieces that its stream gives.
#[derive(Default)]
pub struct Unpacker {
    value: ObjectReader,
    header: Reader,
    state: i32,
    kind: u32,
    request: u32,
    handler: Handler,
    /// The error of a response, while its result is read.
    error: Option<Object>,
    unpack_error: OwnedError,
    arena: Arena,
    events: i32,
    calls: i32,
    ui: Option<UiHandler>,
    line: GridEvent,
}
trait ArenaExt {
    fn alloc_cstr(&mut self, bytes: &[u8]) -> String;
    fn alloc_array(&mut self, count: usize) -> (Array, &mut [mem::MaybeUninit<Object>]);
}

impl ArenaExt for Arena {
    #[inline]
    fn alloc_cstr(&mut self, bytes: &[u8]) -> String {
        let slots = self.slots::<u8>(bytes.len() + 1);
        slots[..bytes.len()].write_copy_of_slice(bytes);
        slots[bytes.len()].write(0);
        String {
            data: slots.as_mut_ptr().cast(),
            size: bytes.len(),
        }
    }

    #[inline]
    fn alloc_array(&mut self, count: usize) -> (Array, &mut [mem::MaybeUninit<Object>]) {
        let items = self.slots::<Object>(count);
        let array = Array {
            size: count,
            capacity: count,
            items: items.as_mut_ptr().cast::<Object>(),
        };
        (array, items)
    }
}

fn nil() -> Object {
    Object {
        kind: 0,
        data: ApiData { integer: 0 },
    }
}
fn decode_unsigned(v: Value) -> u64 {
    ((v.hi as u64) << 32) | v.lo as u64
}
fn decode_signed(v: Value, len: u32) -> i64 {
    let bits = if len == 8 {
        decode_unsigned(v)
    } else {
        v.lo as u64
    };
    let shift = 64u32.saturating_sub(len.saturating_mul(8)).min(63);
    ((bits << shift) as i64) >> shift
}
fn decode_boolean(v: Value) -> bool {
    v.lo != 0 || v.hi != 0
}
fn decode_floating(v: Value, len: u32) -> f64 {
    if len == 4 {
        f32::from_bits(v.lo) as f64
    } else {
        f64::from_bits(decode_unsigned(v))
    }
}
fn decode_short_token_parts(byte: u8) -> Option<(i32, u32, Value)> {
    let (kind, len, lo) = match byte {
        0x00..=0x7f => (UINT, 1, byte as u32),
        0x80..=0x8f => (MAP, (byte & 15) as u32, 0),
        0x90..=0x9f => (ARRAY, (byte & 15) as u32, 0),
        0xa0..=0xbf => (STR, (byte & 31) as u32, 0),
        0xc0 => (NIL, 0, 0),
        0xc2..=0xc3 => (BOOL, 1, (byte & 1) as u32),
        0xe0..=0xff => (SINT, 1, byte as u32),
        _ => return None,
    };
    Some((kind, len, Value { lo, hi: 0 }))
}

trait TokenExt {
    fn scalar_value(&self) -> Option<Value>;
    fn as_u64(&self) -> Option<u64>;
    fn as_bool(&self) -> Option<bool>;
    fn as_low_i32(&self) -> Option<i32>;
    fn decode_scalar_object(&self) -> Option<Object>;
}

impl TokenExt for Token {
    #[inline]
    fn scalar_value(&self) -> Option<Value> {
        if matches!(self.kind, BOOL | UINT | SINT | FLOAT) {
            Some(self.value)
        } else {
            None
        }
    }

    #[inline]
    fn as_u64(&self) -> Option<u64> {
        (self.kind == UINT).then(|| decode_unsigned(self.scalar_value().unwrap()))
    }

    #[inline]
    fn as_bool(&self) -> Option<bool> {
        (self.kind == BOOL).then(|| decode_boolean(self.scalar_value().unwrap()))
    }

    #[inline]
    fn as_low_i32(&self) -> Option<i32> {
        Some(self.scalar_value()?.lo as i32)
    }

    #[inline]
    fn decode_scalar_object(&self) -> Option<Object> {
        match self.kind {
            NIL => Some(nil()),
            BOOL => Some(Object {
                kind: 1,
                data: ApiData {
                    boolean: decode_boolean(self.scalar_value()?),
                },
            }),
            SINT => Some(Object {
                kind: 2,
                data: ApiData {
                    integer: decode_signed(self.scalar_value()?, self.length),
                },
            }),
            UINT => Some(Object {
                kind: 2,
                data: ApiData {
                    integer: decode_unsigned(self.scalar_value()?) as i64,
                },
            }),
            FLOAT => Some(Object {
                kind: 3,
                data: ApiData {
                    floating: decode_floating(self.scalar_value()?, self.length),
                },
            }),
            _ => None,
        }
    }
}

#[inline]
fn token_matches_kind(actual: i32, expected: i32) -> bool {
    actual == expected || (expected == STR && actual == BIN) || (expected == SINT && actual == UINT)
}

/// Reads tokens from the front of bytes.
struct InputCursor<'a> {
    bytes: &'a [u8],
}

impl<'a> InputCursor<'a> {
    #[inline]
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes }
    }

    #[cfg(test)]
    fn remaining(&self) -> usize {
        self.bytes.len()
    }

    #[inline]
    fn take_bytes(&mut self, len: usize) -> Result<&'a [u8], i32> {
        let (head, tail) = self.bytes.split_at_checked(len).ok_or(1i32)?;
        self.bytes = tail;
        Ok(head)
    }

    #[inline]
    fn advance(&mut self, n: usize) {
        self.bytes = &self.bytes[n..];
    }

    // Complete one-byte tokens have no pending payload. Keep multibyte and
    // fragmented tokens in the canonical reader; no borrowed state crosses callbacks.
    #[inline]
    fn take_short_token(&mut self) -> Option<Token> {
        let byte = *self.bytes.first()?;
        let (kind, len, value) = decode_short_token_parts(byte)?;
        self.advance(1);
        Some(Token {
            kind,
            length: len,
            value,
        })
    }

    #[inline]
    fn read_token(&mut self) -> Result<Token, i32> {
        let (status, consumed, t) = rtoken_slice(self.bytes);
        self.advance(consumed);
        if status == 0 { Ok(t) } else { Err(status) }
    }

    #[inline]
    fn next_token(&mut self, reader: &mut Reader) -> Result<Token, i32> {
        if reader.plen == 0
            && reader.ppos == 0
            && reader.passthrough == 0
            && let Some(t) = self.take_short_token()
        {
            if t.kind > MAP {
                reader.passthrough = t.length;
            }
            return Ok(t);
        }
        let (status, consumed, t) = read_slice(reader, self.bytes);
        self.advance(consumed);
        if status == 0 { Ok(t) } else { Err(status) }
    }

    #[inline]
    fn read_typed(&mut self, kind: i32) -> Result<Token, i32> {
        let t = self.read_token()?;
        if token_matches_kind(t.kind, kind) {
            Ok(t)
        } else {
            Err(2)
        }
    }
}

fn decode_ext_object(ext_type: i32, ext_bytes: &[u8]) -> Object {
    let mut ext_cursor = InputCursor::new(ext_bytes);
    if let Ok(ext) = ext_cursor.read_token()
        && let Some(handle_id) = ext.as_u64()
        && (0..=EXT_OBJECT_TYPE_MAX).contains(&ext_type)
    {
        return Object {
            kind: ext_type + EXT_OBJECT_TYPE_SHIFT,
            data: ApiData {
                integer: handle_id as i64,
            },
        };
    }
    nil()
}

/// A container or a text whose content is still being read.
struct Open {
    kind: OpenKind,
    /// The items, pairs or bytes that are to come.
    left: usize,
}

enum OpenKind {
    /// Its items are the last ones of the reader, from this one on.
    Array(usize),
    /// Its pairs are the last ones of the reader, from this one on.
    Map(usize, Option<String>),
    Text,
    /// The type, and the length of the content.
    Extension(i32, usize),
}

/// The longest extension that means something: a token.
const EXTENSION_MAX: usize = crate::mpack::MPACK_MAX_TOKEN_LEN;

/// Reads a value whose bytes come in pieces. What is complete lies in the arena; the items of containers that are
/// still open wait here, so a length that a peer only claims takes no memory.
#[derive(Default)]
struct ObjectReader {
    tokens: Reader,
    open: Vec<Open>,
    items: Vec<Object>,
    pairs: Vec<ApiPair>,
    bytes: Vec<u8>,
}

impl ObjectReader {
    /// Reads on in `input`, which moves over what was read. The error is a status of msgpack: with `MPACK_EOF` the
    /// value goes on in the next piece.
    fn read(&mut self, input: &mut &[u8], arena: &mut Arena) -> Result<Object, i32> {
        while !input.is_empty() {
            let before = *input;
            let (status, used, token) = read_slice(&mut self.tokens, before);
            match status {
                MPACK_OK => {}
                MPACK_EOF => {
                    *input = &before[used..];
                    continue;
                }
                _ => return Err(MPACK_ERROR),
            }
            if self.open.len() == MPACK_MAX_OBJECT_DEPTH as usize {
                return Err(MPACK_NOMEM);
            }
            *input = &before[used..];
            let length = token.length as usize;
            let kind = match token.kind {
                CHUNK => {
                    if let Some(value) = self.content(&before[..used], arena)
                        && let Some(done) = self.deliver(value, arena)
                    {
                        return Ok(done);
                    }
                    continue;
                }
                ARRAY => OpenKind::Array(self.items.len()),
                MAP => OpenKind::Map(self.pairs.len(), None),
                STR | BIN => OpenKind::Text,
                EXT => OpenKind::Extension(token_ext_type(token), length),
                _ => {
                    let value = token.decode_scalar_object().unwrap_or(nil());
                    if let Some(done) = self.deliver(value, arena) {
                        return Ok(done);
                    }
                    continue;
                }
            };
            if length > 0 {
                self.open.push(Open { kind, left: length });
                continue;
            }
            let empty = match kind {
                OpenKind::Array(_) => arena_array_of(Some(arena), &[]).into(),
                OpenKind::Map(..) => arena_dict_of(Some(arena), 0, &[]).into(),
                OpenKind::Text => text_object(arena.alloc_cstr(&[])),
                OpenKind::Extension(..) => nil(),
            };
            if let Some(done) = self.deliver(empty, arena) {
                return Ok(done);
            }
        }
        Err(MPACK_EOF)
    }

    /// Takes the next bytes of the open text or extension. Gives its value when they are the last.
    fn content(&mut self, chunk: &[u8], arena: &mut Arena) -> Option<Object> {
        let open = self.open.last_mut().expect("bytes come after their head");
        open.left -= chunk.len();
        let extension = match open.kind {
            OpenKind::Text => None,
            OpenKind::Extension(kind, length) => Some((kind, length)),
            _ => unreachable!("the head before bytes is that of a text or an extension"),
        };
        let kept = extension.is_none_or(|(_, length)| length <= EXTENSION_MAX);
        let whole = open.left == 0 && self.bytes.is_empty();
        if kept && !whole {
            if self.bytes.is_empty() {
                // The rest comes in pieces too: room for a usual one, not for what the length claims.
                self.bytes.reserve((open.left + chunk.len()).min(1 << 20));
            }
            self.bytes.extend_from_slice(chunk);
        }
        if open.left > 0 {
            return None;
        }
        self.open.pop();
        let bytes = if whole { chunk } else { &self.bytes[..] };
        let value = match extension {
            None => text_object(arena.alloc_cstr(bytes)),
            Some((kind, _)) if kept => decode_ext_object(kind, bytes),
            Some(_) => nil(),
        };
        self.bytes.clear();
        Some(value)
    }

    /// Puts a complete value into the container that is open, and gives the outermost one when that is complete.
    fn deliver(&mut self, mut value: Object, arena: &mut Arena) -> Option<Object> {
        loop {
            let Some(open) = self.open.last_mut() else {
                return Some(value);
            };
            match &mut open.kind {
                OpenKind::Array(_) => self.items.push(value),
                OpenKind::Map(_, key) => match key.take() {
                    None => {
                        *key = Some(key_text(&value));
                        return None;
                    }
                    Some(key) => self.pairs.push(ApiPair { key, value }),
                },
                _ => unreachable!("a text and an extension hold bytes only"),
            }
            open.left -= 1;
            if open.left > 0 {
                return None;
            }
            value = match self.open.pop()?.kind {
                OpenKind::Array(start) => {
                    let array = arena_array_of(Some(arena), &self.items[start..]);
                    self.items.truncate(start);
                    array.into()
                }
                OpenKind::Map(start, _) => {
                    let pairs = &self.pairs[start..];
                    let dict = arena_dict_of(Some(arena), pairs.len(), pairs);
                    self.pairs.truncate(start);
                    dict.into()
                }
                _ => unreachable!("as above"),
            };
        }
    }
}

fn text_object(string: String) -> Object {
    Object {
        kind: 4,
        data: ApiData { string },
    }
}

/// The key of a pair. What is not a text counts as an empty one.
fn key_text(value: &Object) -> String {
    match ApiValue::decode(value) {
        Some(ApiValue::String(text)) => *text,
        _ => String {
            data: core::ptr::null_mut(),
            size: 0,
        },
    }
}

// Complete compact objects avoid parser stack initialization and walk callbacks.
// Preflight finishes before arena allocation; fragmented/non-flat objects use mpack.
#[inline]
fn compact_scalar(tag: u8) -> Option<Object> {
    match tag {
        0x00..=0x7f => Some(Object {
            kind: 2,
            data: ApiData {
                integer: tag as i64,
            },
        }),
        0xe0..=0xff => Some(Object {
            kind: 2,
            data: ApiData {
                integer: (tag as i8) as i64,
            },
        }),
        0xc0 => Some(nil()),
        0xc2..=0xc3 => Some(Object {
            kind: 1,
            data: ApiData {
                boolean: tag == 0xc3,
            },
        }),
        _ => None,
    }
}

enum CompactPlan<'a> {
    Scalar(Object),
    Str(&'a [u8]),
    ScalarArray(&'a [u8]),
}

#[inline]
fn classify_compact(bytes: &[u8]) -> Option<CompactPlan<'_>> {
    let (&tag, rest) = bytes.split_first()?;
    if rest.is_empty()
        && let Some(value) = compact_scalar(tag)
    {
        return Some(CompactPlan::Scalar(value));
    }
    if (0xa0..=0xbf).contains(&tag) && rest.len() == (tag & 31) as usize {
        return Some(CompactPlan::Str(rest));
    }
    if (0x90..=0x9f).contains(&tag)
        && rest.len() == (tag & 15) as usize
        && rest.iter().all(|&b| compact_scalar(b).is_some())
    {
        return Some(CompactPlan::ScalarArray(rest));
    }
    None
}

#[inline]
fn unpack_status_message(status: i32, trailing: usize) -> Option<&'static core::ffi::CStr> {
    match status {
        3 => Some(c"object was too deep to unpack"),
        1 => Some(c"incomplete msgpack string"),
        2 => Some(c"invalid msgpack string"),
        0 if trailing != 0 => Some(c"trailing data in msgpack string"),
        _ => None,
    }
}

#[inline]
fn next_redraw_advance_state(state: i32, calls: i32, events: i32) -> (i32, i32) {
    let next_calls = calls.wrapping_sub(1);
    let next_state = if next_calls > 0 {
        if state == 16 { 14 } else { 12 }
    } else if events > 0 {
        11
    } else {
        0
    };
    (next_calls, next_state)
}

#[inline(never)]
fn compact_object(bytes: &[u8], arena: &mut Arena) -> Option<Object> {
    let plan = classify_compact(bytes)?;
    match plan {
        CompactPlan::Scalar(value) => Some(value),
        CompactPlan::Str(src) => Some(Object {
            kind: 4,
            data: ApiData {
                string: arena.alloc_cstr(src),
            },
        }),
        CompactPlan::ScalarArray(tags) => {
            let (array, items) = arena.alloc_array(tags.len());
            for (slot, &b) in items.iter_mut().zip(tags) {
                slot.write(compact_scalar(b).unwrap());
            }
            Some(Object {
                kind: 5,
                data: ApiData { array },
            })
        }
    }
}
/// The value that `bytes` hold in msgpack, in `arena`.
pub fn unpack(bytes: &[u8], arena: &mut Arena, error: &mut Error) -> Object {
    if let Some(value) = compact_object(bytes, arena) {
        return value;
    }
    let mut input = bytes;
    let result = ObjectReader::default().read(&mut input, arena);
    let status = result.err().unwrap_or(MPACK_OK);
    if let Some(m) = unpack_status_message(status, input.len()) {
        set_error(error, K_ERROR_TYPE_EXCEPTION, m.to_bytes());
    }
    result.unwrap_or(nil())
}
/// The kind of a message, its request number, and the handler of a request or notification.
fn read_header(
    cursor: &mut InputCursor<'_>,
    reader: &mut Reader,
    error: &mut Error,
) -> Result<(u32, u32, Option<Handler>), i32> {
    let t = cursor.next_token(reader)?;
    if t.kind != ARRAY || !(3..=4).contains(&t.length) {
        return Err(0);
    }
    let count = t.length;
    let kind = cursor.next_token(reader)?.as_u64().ok_or(0)? as u32;
    if if count == 3 { kind != 2 } else { kind >= 2 } {
        return Err(0);
    }
    let request = match kind {
        2 => 0,
        _ => cursor.next_token(reader)?.as_u64().ok_or(0)? as u32,
    };
    if kind == 1 {
        return Ok((kind, request, None));
    }
    let t = cursor.next_token(reader)?;
    if !matches!(t.kind, STR | BIN) || t.length > 100 {
        return Err(0);
    }
    let name = cursor.take_bytes(t.length as usize)?;
    // The reader waits for the bytes that are taken already.
    reader.reset();
    Ok((kind, request, Some(find_api_handler(name, error))))
}

impl Unpacker {
    fn invalid(&mut self, message: &[u8]) -> NoMessage {
        set_error(self.unpack_error.slot(), K_ERROR_TYPE_VALIDATION, message);
        self.fail()
    }

    fn fail(&mut self) -> NoMessage {
        self.state = -1;
        NoMessage::Invalid(mem::take(&mut self.unpack_error))
    }

    /// Reads the head of a message. One that is not complete is read again from its start.
    fn read_header(&mut self, input: &mut &[u8]) -> Result<(), NoMessage> {
        assert!(!self.unpack_error.has_error());
        let mut cursor = InputCursor::new(input);
        match read_header(&mut cursor, &mut self.header, self.unpack_error.slot()) {
            Ok((kind, request, handler)) => {
                *input = cursor.bytes;
                self.kind = kind;
                self.request = request;
                if let Some(handler) = handler {
                    self.handler = handler;
                }
                Ok(())
            }
            Err(MPACK_EOF) => {
                self.header.reset();
                Err(NoMessage::Incomplete)
            }
            Err(_) => Err(self.invalid(b"failed to decode msgpack")),
        }
    }

    /// Reads on in the redraw events, up to the arguments of a call or the end of a line of the grid.
    fn read_redraw(&mut self, input: &mut &[u8]) -> Result<(), i32> {
        let mut cursor = InputCursor::new(input);
        let g = &mut self.line;
        if self.state == 10 {
            self.events = cursor.read_typed(ARRAY)?.length as i32;
        }
        if matches!(self.state, 10 | 11) {
            let calls = cursor.read_typed(ARRAY)?.length as i32;
            self.calls = calls.wrapping_sub(1);
            if calls == 0 {
                return Err(MPACK_ERROR);
            }
            let len = cursor.read_typed(STR)?.length as usize;
            let name = cursor.take_bytes(len)?;
            let ui = ui_client_get_redraw_handler(name);
            self.events = self.events.wrapping_sub(1);
            *input = cursor.bytes;
            let is_line = name == b"grid_line";
            self.ui = Some(ui);
            if !is_line {
                self.state = 12;
                return Ok(());
            }
            self.state = 14;
        }
        if self.state == 14 {
            if cursor.read_typed(ARRAY)?.length as i32 != 5 {
                return Err(MPACK_ERROR);
            }
            for arg in &mut g.args {
                *arg = cursor.read_typed(UINT)?.as_low_i32().ok_or(MPACK_ERROR)?;
            }
            // Upstream casts to int and only asserts in debug builds; a count past
            // i32::MAX can never be satisfied, so reject it as a decode error.
            g.count = i32::try_from(cursor.read_typed(ARRAY)?.length).map_err(|_| MPACK_ERROR)?;
            g.cell = 0;
            g.row.start(grid_line_buf_size());
            g.attr = -1;
            *input = cursor.bytes;
            self.state = 15;
        }
        if self.state == 15 {
            while g.cell != g.count {
                assert!(g.cell < g.count);
                read_cell(&mut cursor, g)?;
                *input = cursor.bytes;
                g.cell += 1;
            }
            self.state = 16;
        }
        if self.state == 16 {
            g.wrap = cursor.read_typed(BOOL)?.as_bool().ok_or(MPACK_ERROR)?;
            *input = cursor.bytes;
        }
        Ok(())
    }

    /// Gives the storage of a line back, for the next one.
    pub fn reuse_line(&mut self, line: GridEvent) {
        self.line = line;
    }

    /// Reads the next message from `input`, which moves over what was read. Not to be called after
    /// [`NoMessage::Invalid`].
    pub fn next_message(&mut self, input: &mut &[u8]) -> Result<Message, NoMessage> {
        assert!(self.state >= 0);
        if self.state == 0 {
            self.read_header(input)?;
            self.state = if self.kind == 2 && self.handler.role == Role::Redraw {
                10
            } else if self.kind == 1 {
                1
            } else {
                2
            };
            self.arena = Arena::new();
        }
        if self.state >= 10 && self.state != 13 {
            match self.read_redraw(input) {
                Ok(()) => {}
                Err(MPACK_EOF) => return Err(NoMessage::Incomplete),
                // As in Neovim this has no text of its own.
                Err(_) => return Err(self.fail()),
            }
            if self.state == 16 {
                self.next_call();
                return Ok(Message::Line(mem::take(&mut self.line)));
            }
            self.arena = Arena::new();
            self.state = 13;
        }
        loop {
            let value = match self.value.read(input, &mut self.arena) {
                Ok(value) => value,
                Err(MPACK_EOF) => return Err(NoMessage::Incomplete),
                Err(_) => return Err(self.invalid(b"failed to parse msgpack")),
            };
            if self.state == 1 {
                self.error = Some(value);
                self.state = 2;
                continue;
            }
            let arena = mem::take(&mut self.arena);
            if self.state == 13
                && let Some(event) = self.ui
            {
                self.next_call();
                return Ok(Message::Redraw {
                    event,
                    args: value,
                    arena,
                });
            }
            self.state = 0;
            let request = self.request;
            if self.kind == 1 {
                let error = self.error.take().filter(|error| error.kind != 0);
                return Ok(Message::Response {
                    request,
                    errored: error.is_some(),
                    result: error.unwrap_or(value),
                    arena,
                });
            }
            return Ok(Message::Request {
                notification: self.kind == 2,
                request,
                handler: self.handler,
                args: value,
                error: mem::take(&mut self.unpack_error),
                arena,
            });
        }
    }

    /// One call of a redraw event is read.
    fn next_call(&mut self) {
        (self.calls, self.state) = next_redraw_advance_state(self.state, self.calls, self.events);
    }
}

/// Reads one cell of a line, with what it repeats.
fn read_cell(cursor: &mut InputCursor<'_>, g: &mut GridEvent) -> Result<(), i32> {
    let count = cursor.read_typed(ARRAY)?.length as i32;
    if !(1..=3).contains(&count) {
        return Err(MPACK_ERROR);
    }
    let len = cursor.read_typed(STR)?.length as usize;
    let cell_bytes = cursor.take_bytes(len)?;
    let is_space = cell_bytes == b" ";
    let is_ascii_run = cell_bytes.iter().all(|&b| (0x20..0x7f).contains(&b));
    if count >= 2 {
        g.attr = cursor.read_typed(SINT)?.as_low_i32().ok_or(MPACK_ERROR)?;
    }
    let repeat = if count >= 3 {
        cursor.read_typed(UINT)?.as_low_i32().ok_or(MPACK_ERROR)?
    } else {
        1
    };
    g.clear = 0;
    if g.cell == g.count - 1 && is_space && repeat > 1 {
        g.clear = repeat;
    } else if repeat == 0 && len >= 2 && reovim_upcall_l6u_cl_ascii_runs_negotiated() {
        // rvi `[text, attr, 0]` run: one printable ASCII cell per byte.
        if !is_ascii_run {
            return Err(MPACK_ERROR);
        }
        g.row.push_ascii(cell_bytes, g.attr).ok_or(MPACK_ERROR)?;
    } else {
        let data = crate::upcalls_l6_grid::reovim_upcall_l6g_schar_from_buf(cell_bytes);
        if repeat > 0 {
            let cell = Cell { data, attr: g.attr };
            g.row
                .push_repeated(cell, repeat as usize)
                .ok_or(MPACK_ERROR)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_short_token_classifies_all_one_byte_msgpack_tags() {
        let (kind, len, val) = decode_short_token_parts(0x00).unwrap();
        assert_eq!((kind, len, decode_unsigned(val)), (UINT, 1, 0));

        let (kind, len, val) = decode_short_token_parts(0x7f).unwrap();
        assert_eq!((kind, len, decode_unsigned(val)), (UINT, 1, 127));

        let (kind, len, _) = decode_short_token_parts(0x83).unwrap();
        assert_eq!((kind, len), (MAP, 3));

        let (kind, len, _) = decode_short_token_parts(0x95).unwrap();
        assert_eq!((kind, len), (ARRAY, 5));

        let (kind, len, _) = decode_short_token_parts(0xa7).unwrap();
        assert_eq!((kind, len), (STR, 7));

        let (kind, len, _) = decode_short_token_parts(0xc0).unwrap();
        assert_eq!((kind, len), (NIL, 0));

        let (kind, len, val) = decode_short_token_parts(0xc2).unwrap();
        assert_eq!((kind, len, decode_boolean(val)), (BOOL, 1, false));

        let (kind, len, val) = decode_short_token_parts(0xc3).unwrap();
        assert_eq!((kind, len, decode_boolean(val)), (BOOL, 1, true));

        let (kind, len, val) = decode_short_token_parts(0xff).unwrap();
        assert_eq!((kind, len, decode_signed(val, len)), (SINT, 1, -1));

        let (kind, len, val) = decode_short_token_parts(0xe0).unwrap();
        assert_eq!((kind, len, decode_signed(val, len)), (SINT, 1, -32));

        // Multi-byte / reserved tags return None for the canonical reader.
        assert!(decode_short_token_parts(0xc1).is_none());
        assert!(decode_short_token_parts(0xc4).is_none());
        assert!(decode_short_token_parts(0xd9).is_none());
    }

    #[test]
    fn decode_scalar_values_handles_widths_and_floats() {
        assert_eq!(
            decode_unsigned(Value {
                lo: 0x5678_9abc,
                hi: 0x0000_1234,
            }),
            0x0000_1234_5678_9abc
        );
        assert_eq!(decode_signed(Value { lo: 0x80, hi: 0 }, 1), -128);
        assert_eq!(decode_signed(Value { lo: 0x8000, hi: 0 }, 2), -32768);
        assert_eq!(
            decode_signed(
                Value {
                    lo: 0xffff_ffff,
                    hi: 0xffff_ffff,
                },
                8
            ),
            -1
        );
        assert_eq!(
            decode_floating(
                Value {
                    lo: 2.5f32.to_bits(),
                    hi: 0,
                },
                4
            ),
            2.5f64
        );
        let f64_bits = (-3.75f64).to_bits();
        assert_eq!(
            decode_floating(
                Value {
                    lo: f64_bits as u32,
                    hi: (f64_bits >> 32) as u32,
                },
                8
            ),
            -3.75f64
        );
    }

    #[test]
    fn token_typed_decoders_handle_scalars_and_reject_mismatched_kinds() {
        let uint_tok = Token {
            kind: UINT,
            length: 4,
            value: Value { lo: 42, hi: 0 },
        };
        assert_eq!(uint_tok.as_u64(), Some(42));
        assert_eq!(uint_tok.as_bool(), None);
        assert_eq!(uint_tok.as_low_i32(), Some(42));
        assert_eq!(uint_tok.decode_scalar_object().map(|o| o.kind), Some(2));

        let sint_tok = Token {
            kind: SINT,
            length: 1,
            value: Value { lo: 0xff, hi: 0 },
        };
        assert_eq!(sint_tok.as_u64(), None);

        let bool_tok = Token {
            kind: BOOL,
            length: 1,
            value: Value { lo: 1, hi: 0 },
        };
        assert_eq!(bool_tok.as_bool(), Some(true));

        let arr_tok = Token {
            kind: ARRAY,
            length: 3,
            value: Value { lo: 0, hi: 0 },
        };
        assert!(arr_tok.scalar_value().is_none());
        assert!(arr_tok.decode_scalar_object().is_none());
    }

    #[test]
    fn classify_compact_handles_scalars_fixstr_and_flat_arrays() {
        assert!(classify_compact(&[]).is_none());
        assert!(matches!(
            classify_compact(&[0x7f]),
            Some(CompactPlan::Scalar(_))
        ));
        assert!(matches!(
            classify_compact(&[0xc0]),
            Some(CompactPlan::Scalar(_))
        ));
        assert!(matches!(
            classify_compact(&[0xc3]),
            Some(CompactPlan::Scalar(_))
        ));
        assert!(matches!(
            classify_compact(&[0xff]),
            Some(CompactPlan::Scalar(_))
        ));
        assert!(classify_compact(&[0x7f, 0x00]).is_none());

        match classify_compact(&[0xa3, b'v', b'i', b'm']) {
            Some(CompactPlan::Str(s)) => assert_eq!(s, b"vim"),
            _ => panic!("expected CompactPlan::Str"),
        }
        assert!(classify_compact(&[0xa3, b'v', b'i']).is_none());

        match classify_compact(&[0x93, 0x01, 0xc3, 0xff]) {
            Some(CompactPlan::ScalarArray(tags)) => assert_eq!(tags, &[0x01, 0xc3, 0xff]),
            _ => panic!("expected CompactPlan::ScalarArray"),
        }
        // Nested array element is not a compact scalar -> falls back to mpack parser.
        assert!(classify_compact(&[0x91, 0x90]).is_none());
    }

    #[test]
    fn unpack_status_and_redraw_state_transitions_match_protocol() {
        assert!(unpack_status_message(0, 0).is_none());
        assert_eq!(
            unpack_status_message(0, 4),
            Some(c"trailing data in msgpack string")
        );
        assert_eq!(
            unpack_status_message(1, 0),
            Some(c"incomplete msgpack string")
        );
        assert_eq!(unpack_status_message(2, 0), Some(c"invalid msgpack string"));
        assert_eq!(
            unpack_status_message(3, 0),
            Some(c"object was too deep to unpack")
        );

        assert_eq!(next_redraw_advance_state(16, 2, 0), (1, 14));
        assert_eq!(next_redraw_advance_state(13, 2, 0), (1, 12));
        assert_eq!(next_redraw_advance_state(16, 1, 3), (0, 11));
        assert_eq!(next_redraw_advance_state(13, 1, 0), (0, 0));

        assert!(token_matches_kind(BIN, STR));
        assert!(token_matches_kind(UINT, SINT));
        assert!(!token_matches_kind(SINT, UINT));
    }

    #[test]
    fn input_cursor_advances_short_tokens_safely() {
        let mut cursor = InputCursor::new(&[0x07, 0xff, 0xc4]);
        assert_eq!(cursor.remaining(), 3);

        let t = cursor.take_short_token().unwrap();
        assert_eq!(t.as_u64(), Some(7));
        assert_eq!(cursor.remaining(), 2);

        let neg = cursor.take_short_token().unwrap();
        assert_eq!(neg.kind, SINT);
        assert_eq!(cursor.remaining(), 1);

        // Multi-byte tag leaves cursor untouched for canonical reader.
        assert!(cursor.take_short_token().is_none());
        assert_eq!(cursor.remaining(), 1);

        assert_eq!(cursor.take_bytes(1).unwrap(), &[0xc4]);
        assert_eq!(cursor.remaining(), 0);
        assert_eq!(cursor.take_bytes(1), Err(1));
    }

    #[test]
    fn decode_ext_object_validates_type_and_handle() {
        let obj = decode_ext_object(0, &[0x2a]);
        assert_eq!(obj.kind, EXT_OBJECT_TYPE_SHIFT);
        let out_of_range = decode_ext_object(EXT_OBJECT_TYPE_MAX + 1, &[0x2a]);
        assert_eq!(out_of_range.kind, 0);
        let bad_payload = decode_ext_object(0, &[0xc1]);
        assert_eq!(bad_payload.kind, 0);
    }

    #[test]
    fn token_and_unpacker_defaults() {
        let t = Token::default();
        assert_eq!(t.kind, 0);
        assert_eq!(t.length, 0);
        assert_eq!(t.as_u64(), None);

        let unpacker = Unpacker::default();
        assert_eq!(unpacker.state, 0);
        assert!(!unpacker.unpack_error.has_error());
    }

    /// Reads `bytes` in pieces of `size`, and shows the value.
    fn read_in_pieces(bytes: &[u8], size: usize) -> Result<std::string::String, i32> {
        let mut arena = Arena::new();
        let mut reader = ObjectReader::default();
        for piece in bytes.chunks(size) {
            let mut input = piece;
            match reader.read(&mut input, &mut arena) {
                Ok(value) => return Ok(shown(&value)),
                Err(MPACK_EOF) => assert!(input.is_empty()),
                Err(status) => return Err(status),
            }
        }
        Err(MPACK_EOF)
    }

    fn shown(value: &Object) -> std::string::String {
        use crate::script::api_value::{array_items, dict_pairs, text_bytes};
        let text =
            |text: &String| std::string::String::from_utf8_lossy(text_bytes(text)).into_owned();
        match ApiValue::decode(value) {
            Some(ApiValue::Integer(number)) => number.to_string(),
            Some(ApiValue::String(string)) => format!("'{}'", text(string)),
            Some(ApiValue::Array(array)) => {
                let items: Vec<_> = array_items(array).iter().map(shown).collect();
                format!("[{}]", items.join(","))
            }
            Some(ApiValue::Dict(dict)) => {
                let pair = |pair: &ApiPair| format!("{}={}", text(&pair.key), shown(&pair.value));
                let pairs: Vec<_> = dict_pairs(dict).iter().map(pair).collect();
                format!("{{{}}}", pairs.join(","))
            }
            Some(ApiValue::Buffer(number)) => format!("buffer {number}"),
            _ => "nil".into(),
        }
    }

    #[test]
    fn a_value_is_the_same_in_pieces_of_any_size() {
        // [1, {"ab": [[], "xyz", {}], 5: 7, "": ""}, buffer 300, an extension that is too long, 2]
        let mut bytes = vec![
            0x95, 1, 0x83, 0xa2, b'a', b'b', 0x93, 0x90, 0xa3, b'x', b'y', b'z', 0x80,
        ];
        bytes.extend([5, 7, 0xa0, 0xa0, 0xc7, 3, 0, 0xcd, 1, 44, 0xc7, 10, 0]);
        bytes.extend([9; 10]);
        bytes.push(2);
        let whole = "[1,{ab=[[],'xyz',{}],=7,=''},buffer 300,nil,2]";
        for size in 1..=bytes.len() {
            assert_eq!(read_in_pieces(&bytes, size).as_deref(), Ok(whole), "{size}");
        }
        assert_eq!(read_in_pieces(&bytes[..bytes.len() - 1], 4), Err(MPACK_EOF));
        assert_eq!(read_in_pieces(&[0x92, 1, 0xc1], 3), Err(MPACK_ERROR));
    }

    #[test]
    fn a_value_is_at_most_32_deep() {
        let nested = |depth: usize, last: &[u8]| {
            let mut bytes = vec![0x91; depth];
            bytes.extend(last);
            read_in_pieces(&bytes, 3)
        };
        assert!(nested(31, &[1]).is_ok());
        assert_eq!(nested(32, &[1]), Err(MPACK_NOMEM));
        assert!(nested(30, &[0xa1, b'x']).is_ok());
        assert_eq!(nested(31, &[0xa1, b'x']), Err(MPACK_NOMEM));
        assert!(nested(31, &[0xa0]).is_ok());
    }
}
