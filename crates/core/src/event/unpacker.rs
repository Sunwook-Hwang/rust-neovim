//! MessagePack streaming, RPC/redraw state and borrowed keydict decoding.
use super::unpacker_retired::{
    EXT_OBJECT_TYPE_MAX, EXT_OBJECT_TYPE_SHIFT, K_ERROR_TYPE_EXCEPTION, K_ERROR_TYPE_NONE,
    K_ERROR_TYPE_VALIDATION, KeyTypeError, grid_line_buf_attr, grid_line_buf_char,
    grid_line_buf_size, is_grid_line_handler, is_redraw_handler, key_error, mpack_read,
    mpack_rtoken, mpack_tokbuf_init, parse as mpack_parse, parser_init as mpack_parser_init,
    ui_client_get_redraw_handler,
};
use crate::upcalls_l6_api::{
    reovim_upcall_l6a_reovim_api_dispatch_native as reovim_api_dispatch_native,
    reovim_upcall_l6a_reovim_api_indirect_reovim_unpacker_error as reovim_api_indirect_reovim_unpacker_error,
};
use crate::{
    allocation::{
        Arena, reovim_arena_alloc, reovim_arena_finish, reovim_arena_mem_free, reovim_xrealloc,
        reovim_xstrdup,
    },
    script::api_object::{
        ApiArray as Array, ApiData, ApiDict as Dict, ApiError as Error, ApiObject as Object,
        ApiPair, ApiString as String,
    },
    upcalls_l6_ui::reovim_upcall_l6u_cl_ascii_runs_negotiated,
};
use core::{ffi::c_void, mem, ptr};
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
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Value {
    pub low: u32,
    pub high: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union TokenData {
    pub value: Value,
    pub chunk: *const u8,
    pub extension: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Token {
    pub kind: i32,
    pub len: u32,
    pub data: TokenData,
}

impl Default for Token {
    #[inline]
    fn default() -> Self {
        Self {
            kind: 0,
            len: 0,
            data: TokenData {
                value: Value { low: 0, high: 0 },
            },
        }
    }
}
#[repr(C)]
#[derive(Default)]
pub struct Reader {
    pub pending: [u8; 9],
    pub token: Token,
    pub position: usize,
    pub length: usize,
    pub passthrough: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union Data {
    pub pointer: *mut c_void,
    pub unsigned: u64,
    pub signed: i64,
    pub floating: f64,
}
impl Default for Data {
    #[inline]
    fn default() -> Self {
        Self { unsigned: 0 }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Node {
    pub token: Token,
    pub position: usize,
    pub key_visited: i32,
    pub data: [Data; 2],
}
#[repr(C)]
pub struct Parser {
    pub data: Data,
    pub size: u32,
    pub capacity: u32,
    pub status: i32,
    pub exiting: i32,
    pub reader: Reader,
    pub nodes: [Node; 33],
}
impl Default for Parser {
    #[inline]
    fn default() -> Self {
        Self {
            data: Data::default(),
            size: 0,
            capacity: 0,
            status: 0,
            exiting: 0,
            reader: Reader::default(),
            nodes: [Node::default(); 33],
        }
    }
}
pub type Walk = unsafe extern "C" fn(*mut Parser, *mut Node);
pub type Dispatch = unsafe extern "C" fn(u64, Array, *mut Arena, *mut Error) -> Object;
pub type UiDispatch = unsafe extern "C" fn(Array);
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Handler {
    pub name: *const u8,
    pub function: Option<Dispatch>,
    pub fast: bool,
    pub allocated: bool,
}
impl Default for Handler {
    #[inline]
    fn default() -> Self {
        Self {
            name: ptr::null(),
            function: None,
            fast: false,
            allocated: false,
        }
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct UiHandler {
    pub name: *const u8,
    pub function: Option<UiDispatch>,
}
impl Default for UiHandler {
    #[inline]
    fn default() -> Self {
        Self {
            name: ptr::null(),
            function: None,
        }
    }
}
#[repr(C)]
#[derive(Default)]
pub struct GridEvent {
    pub args: [i32; 3],
    pub cell: i32,
    pub count: i32,
    pub column: i32,
    pub attr: i32,
    pub clear: i32,
    pub wrap: bool,
}
#[repr(C)]
pub struct Unpacker {
    pub parser: Parser,
    pub reader: Reader,
    pub data: *const u8,
    pub size: usize,
    pub extension: [u8; 9],
    pub state: i32,
    pub kind: i32,
    pub request: u32,
    pub method_len: usize,
    pub handler: Handler,
    pub error: Object,
    pub result: Object,
    pub unpack_error: Error,
    pub arena: Arena,
    pub events: i32,
    pub calls: i32,
    pub ui: UiHandler,
    pub line: GridEvent,
    pub has_line: bool,
}
impl Default for Unpacker {
    #[inline]
    fn default() -> Self {
        Self {
            parser: Parser::default(),
            reader: Reader::default(),
            data: ptr::null(),
            size: 0,
            extension: [0; 9],
            state: 0,
            kind: 0,
            request: 0,
            method_len: 0,
            handler: Handler::default(),
            error: nil(),
            result: nil(),
            unpack_error: Error {
                kind: K_ERROR_TYPE_NONE,
                message: ptr::null_mut(),
            },
            arena: Arena {
                block: ptr::null_mut(),
                position: 0,
                size: 0,
            },
            events: 0,
            calls: 0,
            ui: UiHandler::default(),
            line: GridEvent::default(),
            has_line: false,
        }
    }
}
#[repr(C)]
pub struct Bytes {
    pub size: usize,
    pub capacity: usize,
    pub items: *mut u8,
}
#[repr(C)]
pub struct Strings {
    pub size: usize,
    pub capacity: usize,
    pub items: *mut String,
}
#[repr(C)]
pub struct Field {
    pub name: *mut u8,
    pub offset: usize,
    pub kind: i32,
    pub index: i32,
    pub highlight: bool,
}
pub type Hash = unsafe extern "C" fn(*const u8, usize) -> *mut Field;

fn nil() -> Object {
    Object {
        kind: 0,
        data: ApiData { integer: 0 },
    }
}
fn decode_unsigned(v: Value) -> u64 {
    ((v.high as u64) << 32) | v.low as u64
}
fn decode_signed(v: Value, len: u32) -> i64 {
    let bits = if len == 8 {
        decode_unsigned(v)
    } else {
        v.low as u64
    };
    let shift = 64u32.saturating_sub(len.saturating_mul(8)).min(63);
    ((bits << shift) as i64) >> shift
}
fn decode_boolean(v: Value) -> bool {
    v.low != 0 || v.high != 0
}
fn decode_floating(v: Value, len: u32) -> f64 {
    if len == 4 {
        f32::from_bits(v.low) as f64
    } else {
        f64::from_bits(decode_unsigned(v))
    }
}
fn decode_short_token_parts(byte: u8) -> Option<(i32, u32, Value)> {
    let (kind, len, low) = match byte {
        0x00..=0x7f => (UINT, 1, byte as u32),
        0x80..=0x8f => (MAP, (byte & 15) as u32, 0),
        0x90..=0x9f => (ARRAY, (byte & 15) as u32, 0),
        0xa0..=0xbf => (STR, (byte & 31) as u32, 0),
        0xc0 => (NIL, 0, 0),
        0xc2..=0xc3 => (BOOL, 1, (byte & 1) as u32),
        0xe0..=0xff => (SINT, 1, byte as u32),
        _ => return None,
    };
    Some((kind, len, Value { low, high: 0 }))
}

impl Token {
    #[inline]
    fn scalar_value(&self) -> Option<Value> {
        if matches!(self.kind, BOOL | UINT | SINT | FLOAT) {
            // SAFETY: `self.kind` guarantees the `data.value` union variant is active.
            Some(unsafe { self.data.value })
        } else {
            None
        }
    }

    #[inline]
    fn as_u64(&self) -> Option<u64> {
        (self.kind == UINT).then(|| decode_unsigned(self.scalar_value().unwrap()))
    }

    #[inline]
    fn as_i64(&self) -> Option<i64> {
        match self.kind {
            UINT => Some(decode_unsigned(self.scalar_value()?) as i64),
            SINT => Some(decode_signed(self.scalar_value()?, self.len)),
            _ => None,
        }
    }

    #[inline]
    fn as_bool(&self) -> Option<bool> {
        (self.kind == BOOL).then(|| decode_boolean(self.scalar_value().unwrap()))
    }

    #[inline]
    fn as_low_i32(&self) -> Option<i32> {
        Some(self.scalar_value()?.low as i32)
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
                    integer: decode_signed(self.scalar_value()?, self.len),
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
                    floating: decode_floating(self.scalar_value()?, self.len),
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

/// Safe slice cursor over a C-ABI `(data, size)` byte stream.
struct InputCursor<'a> {
    bytes: &'a [u8],
}

impl<'a> InputCursor<'a> {
    #[inline]
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes }
    }

    /// Runs `f` over a live C-ABI `(data, size)` cursor pair and writes back consumed bytes.
    ///
    /// # Safety
    /// `data` and `size` must be valid writable pointers, and when `*size > 0`,
    /// `*data` must point to at least `*size` readable bytes.
    #[inline]
    unsafe fn with_raw<R>(
        data: *mut *const u8,
        size: *mut usize,
        f: impl FnOnce(&mut InputCursor<'_>) -> R,
    ) -> R {
        // SAFETY: Caller guarantees `data`/`size` are valid and `*data[..*size]` is readable.
        let (orig_len, slice) = unsafe {
            let len = *size;
            let slice = if len == 0 {
                &[]
            } else {
                core::slice::from_raw_parts(*data, len)
            };
            (len, slice)
        };
        let mut cursor = InputCursor::new(slice);
        let result = f(&mut cursor);
        let consumed = orig_len - cursor.bytes.len();
        if consumed > 0 {
            // SAFETY: `consumed > 0` implies `orig_len > 0`, so `cursor.bytes.as_ptr()` is within `*data[..orig_len]`.
            unsafe {
                *data = cursor.bytes.as_ptr();
                *size = cursor.bytes.len();
            }
        }
        result
    }

    #[inline]
    fn remaining(&self) -> usize {
        self.bytes.len()
    }

    #[inline]
    fn as_ptr(&self) -> *const u8 {
        self.bytes.as_ptr()
    }

    #[inline]
    fn as_slice(&self) -> &'a [u8] {
        self.bytes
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
            len,
            data: TokenData { value },
        })
    }

    #[inline]
    fn read_token(&mut self) -> Result<Token, i32> {
        let mut ptr = self.bytes.as_ptr();
        let mut len = self.bytes.len();
        let mut t = Token::default();
        // SAFETY: `ptr` and `len` describe `self.bytes` for `mpack_rtoken`.
        let status = unsafe { mpack_rtoken(&mut ptr, &mut len, &mut t) };
        let consumed = self.bytes.len() - len;
        self.advance(consumed);
        if status == 0 { Ok(t) } else { Err(status) }
    }

    #[inline]
    fn next_token(&mut self, reader: &mut Reader) -> Result<Token, i32> {
        if reader.length == 0
            && reader.position == 0
            && reader.passthrough == 0
            && let Some(t) = self.take_short_token()
        {
            if t.kind > MAP {
                reader.passthrough = t.len;
            }
            return Ok(t);
        }
        let mut ptr = self.bytes.as_ptr();
        let mut len = self.bytes.len();
        let mut t = Token::default();
        // SAFETY: `reader` is initialized and `ptr`/`len` describe `self.bytes`.
        let status = unsafe { mpack_read(reader, &mut ptr, &mut len, &mut t) };
        let consumed = self.bytes.len() - len;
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

    fn read_string(&mut self) -> String {
        let mut probe = InputCursor::new(self.bytes);
        if let Ok(t) = probe.read_token()
            && matches!(t.kind, STR | BIN)
            && probe.remaining() >= t.len as usize
        {
            let start = probe.as_ptr();
            probe.advance(t.len as usize);
            self.bytes = probe.bytes;
            return String {
                data: start.cast_mut(),
                size: t.len as usize,
            };
        }
        String {
            data: ptr::null_mut(),
            size: 0,
        }
    }

    fn read_array_len(&mut self) -> isize {
        match self.read_token() {
            Ok(t) if t.kind == ARRAY => t.len as isize,
            _ => -1,
        }
    }

    fn read_i64(&mut self) -> Option<i64> {
        self.read_token().ok().and_then(|t| t.as_i64())
    }

    fn read_bool_byte(&mut self) -> Option<bool> {
        let byte = *self.bytes.first()?;
        if byte & 0xfe != 0xc2 {
            return None;
        }
        self.advance(1);
        Some(byte & 1 != 0)
    }

    fn skip_value(&mut self) -> i32 {
        let mut ptr = self.bytes.as_ptr();
        let mut len = self.bytes.len();
        let mut parser = Parser::default();
        mpack_parser_init(&mut parser, 0);
        // SAFETY: `parser` is initialized and `ptr`/`len` point to `self.bytes`.
        let status = unsafe { mpack_parse(&mut parser, &mut ptr, &mut len, nop, nop) };
        let consumed = self.bytes.len() - len;
        self.advance(consumed);
        status
    }
}

unsafe extern "C" fn enter(parser: *mut Parser, node: *mut Node) {
    // SAFETY: Called by `mpack_parse` with valid `parser` and active `node` stack frame.
    unsafe {
        let p = (*parser).data.pointer.cast::<Unpacker>();
        let previous = node.sub(1);
        let parent = if (*previous).position == usize::MAX {
            ptr::null_mut()
        } else {
            previous
        };
        let mut result = ptr::null_mut::<Object>();
        let mut key = ptr::null_mut::<String>();
        if parent.is_null() {
            result = ptr::addr_of_mut!((*p).result);
        } else {
            match (*parent).token.kind {
                ARRAY => {
                    let object = (*parent).data[0].pointer.cast::<Object>();
                    result = (*object).data.array.items.add((*parent).position);
                }
                MAP => {
                    let object = (*parent).data[0].pointer.cast::<Object>();
                    let pair = (*object).data.dict.items.add((*parent).position);
                    if (*parent).key_visited == 0 {
                        (*pair).key = String {
                            data: ptr::null_mut(),
                            size: 0,
                        };
                        key = ptr::addr_of_mut!((*pair).key);
                    }
                    result = ptr::addr_of_mut!((*pair).value);
                }
                STR | BIN | EXT => assert_eq!((*node).token.kind, CHUNK),
                _ => std::process::abort(),
            }
        }
        let t = (*node).token;
        if let Some(scalar) = t.decode_scalar_object() {
            result.write(scalar);
            return;
        }
        match t.kind {
            STR | BIN => {
                let data =
                    reovim_arena_alloc(ptr::addr_of_mut!((*p).arena), t.len as usize + 1, false)
                        .cast::<u8>();
                *data.add(t.len as usize) = 0;
                let s = String {
                    data,
                    size: t.len as usize,
                };
                if !key.is_null() {
                    key.write(s);
                } else {
                    result.write(Object {
                        kind: 4,
                        data: ApiData { string: s },
                    });
                }
                (*node).data[0].pointer = data.cast();
            }
            EXT => {
                result.write(nil());
                (*node).data[0].pointer = result.cast();
            }
            CHUNK => {
                assert!(!parent.is_null());
                let pt = (*parent).token;
                if matches!(pt.kind, STR | BIN) {
                    ptr::copy_nonoverlapping(
                        t.data.chunk,
                        (*parent).data[0]
                            .pointer
                            .cast::<u8>()
                            .add((*parent).position),
                        t.len as usize,
                    );
                } else {
                    let res = (*parent).data[0].pointer.cast::<Object>();
                    let end = (*parent).position + t.len as usize;
                    if end > 9 {
                        res.write(nil());
                        return;
                    }
                    ptr::copy_nonoverlapping(
                        t.data.chunk,
                        (*p).extension.as_mut_ptr().add((*parent).position),
                        t.len as usize,
                    );
                    if end < pt.len as usize {
                        return;
                    }
                    let ext_bytes = core::slice::from_raw_parts(
                        ptr::addr_of!((*p).extension).cast::<u8>(),
                        pt.len as usize,
                    );
                    let mut ext_cursor = InputCursor::new(ext_bytes);
                    if let Ok(ext) = ext_cursor.read_token()
                        && let Some(handle_id) = ext.as_u64()
                    {
                        let kind = pt.data.extension;
                        if (0..=EXT_OBJECT_TYPE_MAX).contains(&kind) {
                            res.write(Object {
                                kind: kind + EXT_OBJECT_TYPE_SHIFT,
                                data: ApiData {
                                    integer: handle_id as i64,
                                },
                            });
                            return;
                        }
                    }
                    res.write(nil());
                }
            }
            ARRAY => {
                let count = t.len as usize;
                let data = reovim_arena_alloc(
                    ptr::addr_of_mut!((*p).arena),
                    count * mem::size_of::<Object>(),
                    true,
                )
                .cast();
                result.write(Object {
                    kind: 5,
                    data: ApiData {
                        array: Array {
                            size: count,
                            capacity: count,
                            items: data,
                        },
                    },
                });
                (*node).data[0].pointer = result.cast();
            }
            MAP => {
                let count = t.len as usize;
                let data = reovim_arena_alloc(
                    ptr::addr_of_mut!((*p).arena),
                    count * mem::size_of::<ApiPair>(),
                    true,
                )
                .cast();
                result.write(Object {
                    kind: 6,
                    data: ApiData {
                        dict: Dict {
                            size: count,
                            capacity: count,
                            items: data,
                        },
                    },
                });
                (*node).data[0].pointer = result.cast();
            }
            _ => {}
        }
    }
}
unsafe extern "C" fn nop(_parser: *mut Parser, _node: *mut Node) {}
/// # Safety
/// Caller passes writable `Unpacker` storage.
pub unsafe extern "C" fn reovim_unpacker_init(p: *mut Unpacker) {
    // SAFETY: Caller passes valid writable `Unpacker` storage.
    let u = unsafe {
        let u = &mut *p;
        mpack_parser_init(&mut u.parser, 0);
        u.parser.data.pointer = p.cast();
        mpack_tokbuf_init(&mut u.reader);
        u
    };
    u.unpack_error = Error {
        kind: K_ERROR_TYPE_NONE,
        message: ptr::null_mut(),
    };
    u.arena = Arena {
        block: ptr::null_mut(),
        position: 0,
        size: 0,
    };
    u.has_line = false;
}

/// # Safety
/// Caller passes an `Unpacker` initialized by `reovim_unpacker_init`.
pub unsafe extern "C" fn reovim_unpacker_teardown(p: *mut Unpacker) {
    // SAFETY: Caller passes an initialized `Unpacker` being torn down.
    unsafe {
        let memory = reovim_arena_finish(ptr::addr_of_mut!((*p).arena));
        reovim_arena_mem_free(memory);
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
    if let CompactPlan::Scalar(value) = plan {
        return Some(value);
    }
    // SAFETY: `arena` is exclusively borrowed and allocates writable backing storage for the compact object.
    unsafe {
        match plan {
            CompactPlan::Scalar(_) => unreachable!(),
            CompactPlan::Str(src) => {
                let text = reovim_arena_alloc(arena, src.len() + 1, false).cast::<u8>();
                ptr::copy_nonoverlapping(src.as_ptr(), text, src.len());
                *text.add(src.len()) = 0;
                Some(Object {
                    kind: 4,
                    data: ApiData {
                        string: String {
                            data: text,
                            size: src.len(),
                        },
                    },
                })
            }
            CompactPlan::ScalarArray(tags) => {
                let count = tags.len();
                let items = reovim_arena_alloc(arena, count * mem::size_of::<Object>(), true)
                    .cast::<Object>();
                for (i, &b) in tags.iter().enumerate() {
                    items.add(i).write(compact_scalar(b).unwrap());
                }
                Some(Object {
                    kind: 5,
                    data: ApiData {
                        array: Array {
                            items,
                            size: count,
                            capacity: count,
                        },
                    },
                })
            }
        }
    }
}
/// # Safety
/// Native layouts, parser callbacks, arena/borrowed input and field ownership obey the original contract.
pub unsafe extern "C" fn reovim_unpack(
    mut data: *const u8,
    mut size: usize,
    arena: *mut Arena,
    error: *mut Error,
) -> Object {
    // SAFETY: Caller passes readable `data[..size]`, live `Arena`, and writable `Error`.
    unsafe {
        if size != 0 {
            let bytes = core::slice::from_raw_parts(data, size);
            if let Some(value) = compact_object(bytes, &mut *arena) {
                return value;
            }
        }
        let mut unpacker = Unpacker::default();
        let p = ptr::from_mut(&mut unpacker);
        mpack_parser_init(&mut unpacker.parser, 0);
        unpacker.parser.data.pointer = p.cast();
        ptr::copy_nonoverlapping(arena, &mut unpacker.arena, 1);
        let status = mpack_parse(&mut unpacker.parser, &mut data, &mut size, enter, nop);
        ptr::copy_nonoverlapping(&unpacker.arena, arena, 1);
        if let Some(m) = unpack_status_message(status, size) {
            reovim_api_indirect_reovim_unpacker_error(
                error,
                K_ERROR_TYPE_EXCEPTION,
                m.as_ptr().cast(),
            );
        }
        unpacker.result
    }
}
fn header(u: &mut Unpacker) -> bool {
    assert_eq!(u.unpack_error.kind, K_ERROR_TYPE_NONE);
    let mut data = u.data;
    let mut size = u.size;
    // SAFETY: `u` is an initialized `Unpacker` with a valid input buffer `data[..size]`.
    unsafe {
        let parsed = InputCursor::with_raw(&mut data, &mut size, |cursor| -> Result<(), i32> {
            let t = cursor.next_token(&mut u.reader)?;
            if t.kind != ARRAY || !(3..=4).contains(&t.len) {
                return Err(0);
            }
            let count = t.len;
            let t = cursor.next_token(&mut u.reader)?;
            let kind = t.as_u64().ok_or(0)? as u32;
            if if count == 3 { kind != 2 } else { kind >= 2 } {
                return Err(0);
            }
            u.kind = kind as i32;
            u.request = 0;
            if kind != 2 {
                let t = cursor.next_token(&mut u.reader)?;
                u.request = t.as_u64().ok_or(0)? as u32;
            }
            if kind != 1 {
                let mut t = cursor.next_token(&mut u.reader)?;
                if !matches!(t.kind, STR | BIN) || t.len > 100 {
                    return Err(0);
                }
                u.method_len = t.len as usize;
                if u.method_len > 0 {
                    t = cursor.next_token(&mut u.reader)?;
                    assert_eq!(t.kind, CHUNK);
                }
                if (t.len as usize) < u.method_len {
                    return Err(1);
                }
                u.handler = reovim_api_dispatch_native(
                    if t.len == 0 {
                        c"".as_ptr().cast()
                    } else {
                        t.data.chunk
                    },
                    t.len as usize,
                    &mut u.unpack_error,
                );
            }
            Ok(())
        });
        match parsed {
            Ok(()) => {
                u.data = data;
                u.size = size;
                true
            }
            Err(1) => {
                mpack_tokbuf_init(&mut u.reader);
                false
            }
            Err(_) => {
                reovim_api_indirect_reovim_unpacker_error(
                    &mut u.unpack_error,
                    K_ERROR_TYPE_VALIDATION,
                    c"failed to decode msgpack".as_ptr().cast(),
                );
                u.state = -1;
                false
            }
        }
    }
}
fn redraw(u: &mut Unpacker) -> bool {
    let mut data = u.data;
    let mut size = u.size;
    let g = &mut u.line;
    // SAFETY: `u` is an initialized `Unpacker` on the main thread with valid input `data[..size]`.
    unsafe {
        let parsed = InputCursor::with_raw(&mut data, &mut size, |cursor| -> Result<(), i32> {
            if u.state == 10 {
                u.events = cursor.read_typed(ARRAY)?.len as i32;
            }
            if matches!(u.state, 10 | 11) {
                u.calls = cursor.read_typed(ARRAY)?.len as i32;
                let old = u.calls;
                u.calls = old.wrapping_sub(1);
                if old == 0 {
                    return Err(2);
                }
                let t = cursor.read_typed(STR)?;
                let len = t.len as usize;
                if len > cursor.remaining() {
                    return Err(1);
                }
                u.ui = ui_client_get_redraw_handler(
                    core::slice::from_raw_parts(cursor.as_ptr(), len),
                    None,
                );
                cursor.advance(len);
                u.events = u.events.wrapping_sub(1);
                u.data = cursor.as_ptr();
                u.size = cursor.remaining();
                if !u
                    .ui
                    .function
                    .is_some_and(|f| is_grid_line_handler(f as *const c_void))
                {
                    u.state = 12;
                    return Ok(());
                }
                u.state = 14;
                u.arena = Arena {
                    block: ptr::null_mut(),
                    position: 0,
                    size: 0,
                };
            }
            if u.state == 14 {
                if cursor.read_typed(ARRAY)?.len as i32 != 5 {
                    return Err(2);
                }
                for arg in &mut g.args {
                    *arg = cursor.read_typed(UINT)?.as_low_i32().ok_or(2)?;
                }
                // Upstream casts to int and only asserts in debug builds; a count past
                // i32::MAX can never be satisfied, so reject it as a decode error.
                g.count = i32::try_from(cursor.read_typed(ARRAY)?.len).map_err(|_| 2)?;
                g.cell = 0;
                g.column = 0;
                g.attr = -1;
                u.data = cursor.as_ptr();
                u.size = cursor.remaining();
                u.state = 15;
            }
            if u.state == 15 {
                while g.cell != g.count {
                    assert!(g.cell < g.count);
                    let count = cursor.read_typed(ARRAY)?.len as i32;
                    if !(1..=3).contains(&count) {
                        return Err(2);
                    }
                    let t = cursor.read_typed(STR)?;
                    let len = t.len as usize;
                    if len > cursor.remaining() {
                        return Err(1);
                    }
                    let cell = cursor.as_ptr();
                    let cell_bytes = &cursor.as_slice()[..len];
                    let is_space = cell_bytes == b" ";
                    let is_ascii_run = cell_bytes.iter().all(|&b| (0x20..0x7f).contains(&b));
                    cursor.advance(len);
                    if count >= 2 {
                        g.attr = cursor.read_typed(SINT)?.as_low_i32().ok_or(2)?;
                    }
                    let repeat = if count >= 3 {
                        cursor.read_typed(UINT)?.as_low_i32().ok_or(2)?
                    } else {
                        1
                    };
                    g.clear = 0;
                    if g.cell == g.count - 1 && is_space && repeat > 1 {
                        g.clear = repeat;
                    } else if repeat == 0
                        && len >= 2
                        && reovim_upcall_l6u_cl_ascii_runs_negotiated()
                    {
                        // rvi `[text, attr, 0]` run: one printable ASCII cell per byte.
                        let column = g.column as usize;
                        if column + len > grid_line_buf_size() || !is_ascii_run {
                            return Err(2);
                        }
                        let bytes = core::slice::from_raw_parts(cell, len);
                        for (offset, &byte) in bytes.iter().enumerate() {
                            let sc = u32::from_ne_bytes([byte, 0, 0, 0]);
                            grid_line_buf_char().add(column + offset).write(sc);
                            grid_line_buf_attr().add(column + offset).write(g.attr);
                        }
                        g.column += len as i32;
                    } else {
                        let sc =
                            crate::upcalls_l6_grid::reovim_upcall_l6g_schar_from_buf(cell, len);
                        for _ in 0..repeat {
                            if g.column >= grid_line_buf_size() as i32 {
                                return Err(2);
                            }
                            grid_line_buf_char().add(g.column as usize).write(sc);
                            grid_line_buf_attr().add(g.column as usize).write(g.attr);
                            g.column += 1;
                        }
                    }
                    u.data = cursor.as_ptr();
                    u.size = cursor.remaining();
                    g.cell += 1;
                }
                u.state = 16;
            }
            if u.state == 16 {
                g.wrap = cursor.read_typed(BOOL)?.as_bool().ok_or(2)?;
                u.data = cursor.as_ptr();
                u.size = cursor.remaining();
                return Ok(());
            }
            if u.state == 12 {
                return Ok(());
            }
            std::process::abort();
        });
        match parsed {
            Ok(()) => true,
            Err(1) => false,
            Err(_) => {
                u.state = -1;
                false
            }
        }
    }
}
/// # Safety
/// Caller passes an initialized `Unpacker` on the main thread.
pub unsafe extern "C" fn reovim_unpacker_advance(p: *mut Unpacker) -> bool {
    // SAFETY: Caller passes an initialized `Unpacker` on the main thread.
    unsafe {
        assert!((*p).state >= 0);
        (*p).has_line = false;
        if (*p).state == 0 {
            if !header(&mut *p) {
                return false;
            }
            if (*p).kind == 2
                && (*p)
                    .handler
                    .function
                    .is_some_and(|f| is_redraw_handler(f as *const c_void))
            {
                (*p).kind = 3;
                (*p).state = 10;
            } else {
                (*p).state = if (*p).kind == 1 { 1 } else { 2 };
                (*p).arena = Arena {
                    block: ptr::null_mut(),
                    position: 0,
                    size: 0,
                };
            }
        }
        let mut ready = false;
        if (*p).state >= 10 && (*p).state != 13 {
            if !redraw(&mut *p) {
                return false;
            }
            if (*p).state == 16 {
                (*p).has_line = true;
                ready = true;
            } else {
                assert_eq!((*p).state, 12);
                (*p).arena = Arena {
                    block: ptr::null_mut(),
                    position: 0,
                    size: 0,
                };
                (*p).state = 13;
            }
        }
        loop {
            if !ready {
                let status = mpack_parse(
                    ptr::addr_of_mut!((*p).parser),
                    ptr::addr_of_mut!((*p).data),
                    ptr::addr_of_mut!((*p).size),
                    enter,
                    nop,
                );
                if status == 1 {
                    return false;
                }
                if status != 0 {
                    reovim_api_indirect_reovim_unpacker_error(
                        ptr::addr_of_mut!((*p).unpack_error),
                        K_ERROR_TYPE_VALIDATION,
                        c"failed to parse msgpack".as_ptr().cast(),
                    );
                    (*p).state = -1;
                    return false;
                }
            }
            match (*p).state {
                1 => {
                    (*p).error = (*p).result;
                    (*p).state = 2;
                    ready = false;
                    continue;
                }
                2 => (*p).state = 0,
                13 | 16 => {
                    let (calls, state) =
                        next_redraw_advance_state((*p).state, (*p).calls, (*p).events);
                    (*p).calls = calls;
                    (*p).state = state;
                }
                _ => std::process::abort(),
            }
            return true;
        }
    }
}
fn capacity(mut n: usize) -> usize {
    n = n.wrapping_sub(1);
    for shift in [1, 2, 4, 8, 16] {
        n |= n >> shift;
    }
    n.wrapping_add(1)
}

impl Bytes {
    fn append_bytes(&mut self, data: &[u8]) {
        if data.is_empty() {
            return;
        }
        let needed = self.size + data.len();
        // SAFETY: `self.items` is a `reovim_xrealloc`-managed buffer of `self.capacity` bytes.
        unsafe {
            if self.capacity < needed {
                self.capacity = capacity(needed);
                self.items = reovim_xrealloc(self.items.cast(), self.capacity).cast();
            }
            ptr::copy_nonoverlapping(data.as_ptr(), self.items.add(self.size), data.len());
        }
        self.size += data.len();
    }

    fn as_mut_slice(&mut self) -> &mut [u8] {
        if self.size == 0 {
            &mut []
        } else {
            // SAFETY: `self.items` holds `self.size` initialized writable bytes.
            unsafe { core::slice::from_raw_parts_mut(self.items, self.size) }
        }
    }

    fn push_additional(&mut self, data: &[u8]) {
        if self.size == 0 {
            self.append_bytes(&[0u8; 8]);
        }
        let hdr = &mut self.as_mut_slice()[..8];
        let count = u32::from_ne_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]).wrapping_add(1);
        let total =
            u32::from_ne_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]).wrapping_add(data.len() as u32);
        hdr[0..4].copy_from_slice(&count.to_ne_bytes());
        hdr[4..8].copy_from_slice(&total.to_ne_bytes());
        self.append_bytes(data);
    }
}

impl Strings {
    fn reserve(&mut self, additional: usize) {
        let needed = self.size + additional;
        if self.capacity < needed {
            self.capacity = capacity(needed);
            // SAFETY: `self.items` is a `reovim_xrealloc`-managed `String` array.
            self.items = unsafe {
                reovim_xrealloc(self.items.cast(), self.capacity * mem::size_of::<String>()).cast()
            };
        }
    }

    fn push(&mut self, item: String) {
        self.reserve(1);
        // SAFETY: `reserve(1)` guarantees `self.size < self.capacity` in `self.items`.
        unsafe {
            self.items.add(self.size).write(item);
        }
        self.size += 1;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeyFieldKind {
    Boolean,
    Integer,
    String,
    StringArray,
}

impl KeyFieldKind {
    const fn from_raw(raw: i32) -> Option<Self> {
        match raw {
            1 => Some(Self::Boolean),
            2 => Some(Self::Integer),
            4 => Some(Self::String),
            -1 => Some(Self::StringArray),
            _ => None,
        }
    }
}

/// # Safety
/// Caller passes valid keydict struct pointer, hash callback, input cursors, and error out-pointer.
pub unsafe extern "C" fn reovim_unpack_keydict(
    value: *mut c_void,
    hash: Hash,
    ad: *mut Bytes,
    data: *mut *const u8,
    size: *mut usize,
    error: *mut *mut u8,
) -> bool {
    // SAFETY: Caller passes valid keydict struct pointer, hash callback, input cursors, and error out-pointer.
    unsafe {
        InputCursor::with_raw(data, size, |cursor| {
            let count = match cursor.read_token() {
                Ok(t) if t.kind == MAP => t.len as usize,
                _ => {
                    *error = reovim_xstrdup(c"is not a dict".as_ptr().cast());
                    return false;
                }
            };
            for _ in 0..count {
                let begin_slice = cursor.as_slice();
                let key = cursor.read_string();
                if key.data.is_null() {
                    *error = reovim_xstrdup(c"has key value which is not a string".as_ptr().cast());
                    return false;
                }
                if key.size == 0 {
                    *error = reovim_xstrdup(c"has empty key".as_ptr().cast());
                    return false;
                }
                let field = hash(key.data, key.size);
                if field.is_null() {
                    if cursor.skip_value() != 0 {
                        return false;
                    }
                    if !ad.is_null() {
                        let consumed = begin_slice.len() - cursor.remaining();
                        (*ad).push_additional(&begin_slice[..consumed]);
                    }
                    continue;
                }
                assert!((0..64).contains(&(*field).index));
                let flag = 1u64 << (*field).index;
                let mask = value.cast::<u64>();
                if mask.read() & flag != 0 {
                    *error = reovim_xstrdup(c"duplicate key".as_ptr().cast());
                    return false;
                }
                mask.write(mask.read() | flag);
                let mem = value.cast::<u8>().add((*field).offset);
                let Some(field_kind) = KeyFieldKind::from_raw((*field).kind) else {
                    std::process::abort();
                };
                let invalid = match field_kind {
                    KeyFieldKind::Boolean => match cursor.read_bool_byte() {
                        Some(b) => {
                            mem.cast::<bool>().write(b);
                            None
                        }
                        None => Some(KeyTypeError::NotBoolean),
                    },
                    KeyFieldKind::Integer => match cursor.read_i64() {
                        Some(v) => {
                            mem.cast::<i64>().write(v);
                            None
                        }
                        None => Some(KeyTypeError::NotInteger),
                    },
                    KeyFieldKind::String => {
                        let val = cursor.read_string();
                        if val.data.is_null() {
                            Some(KeyTypeError::NotBinary)
                        } else {
                            mem.cast::<String>().write(val);
                            None
                        }
                    }
                    KeyFieldKind::StringArray => {
                        let count = cursor.read_array_len();
                        if count < 0 {
                            Some(KeyTypeError::NonArray)
                        } else {
                            let strings = &mut *mem.cast::<Strings>();
                            strings.reserve(count as usize);
                            let mut bad = false;
                            for _ in 0..count {
                                let item = cursor.read_string();
                                if item.data.is_null() {
                                    bad = true;
                                    break;
                                }
                                strings.push(item);
                            }
                            bad.then_some(KeyTypeError::NonBinaryArrayItem)
                        }
                    }
                };
                if let Some(kind) = invalid {
                    let key_bytes = if key.data.is_null() || key.size == 0 {
                        &b""[..]
                    } else {
                        core::slice::from_raw_parts(key.data, key.size)
                    };
                    *error = key_error(kind, key_bytes);
                    return false;
                }
            }
            true
        })
    }
}
/// # Safety
/// Caller passes an initialized `Unpacker` with valid input cursor.
pub unsafe extern "C" fn reovim_unpacker_parse_header(p: *mut Unpacker) -> bool {
    // SAFETY: Caller passes an initialized `Unpacker` with valid input cursor.
    header(unsafe { &mut *p })
}

/// # Safety
/// Caller passes an initialized `Unpacker` on the main thread.
pub unsafe extern "C" fn reovim_unpacker_parse_redraw(p: *mut Unpacker) -> bool {
    // SAFETY: Caller passes an initialized `Unpacker` on the main thread.
    redraw(unsafe { &mut *p })
}

/// # Safety
/// Caller passes valid `data`/`size` input cursors.
pub unsafe extern "C" fn reovim_unpack_string(data: *mut *const u8, size: *mut usize) -> String {
    // SAFETY: Caller passes valid `data`/`size` input cursors.
    unsafe { InputCursor::with_raw(data, size, |c| c.read_string()) }
}

/// # Safety
/// Caller passes valid `data`/`size` input cursors.
pub unsafe extern "C" fn reovim_unpack_array(data: *mut *const u8, size: *mut usize) -> isize {
    // SAFETY: Caller passes valid `data`/`size` input cursors.
    unsafe { InputCursor::with_raw(data, size, |c| c.read_array_len()) }
}

/// # Safety
/// Caller passes valid `data`/`size` input cursors and writable `result`.
pub unsafe extern "C" fn reovim_unpack_integer(
    data: *mut *const u8,
    size: *mut usize,
    result: *mut i64,
) -> bool {
    // SAFETY: Caller passes valid `data`/`size` cursors and writable `result`.
    unsafe {
        if let Some(value) = InputCursor::with_raw(data, size, |c| c.read_i64()) {
            *result = value;
            true
        } else {
            false
        }
    }
}

/// # Safety
/// Caller passes a valid writable `result` pointer.
pub unsafe extern "C" fn reovim_unpack_uint_or_sint(token: Token, result: *mut i64) -> bool {
    if let Some(value) = token.as_i64() {
        // SAFETY: Caller passes a valid writable `result` pointer.
        unsafe { *result = value };
        true
    } else {
        false
    }
}

/// # Safety
/// Caller passes valid `data`/`size` input cursors.
pub unsafe extern "C" fn reovim_unpack_skip(data: *mut *const u8, size: *mut usize) -> i32 {
    // SAFETY: Caller passes valid `data`/`size` input cursors.
    unsafe { InputCursor::with_raw(data, size, |c| c.skip_value()) }
}

/// # Safety
/// Caller passes a valid `Bytes` builder and `data[..size]` readable bytes.
pub unsafe extern "C" fn reovim_unpacker_push_additional_data(
    ad: *mut Bytes,
    data: *const u8,
    size: usize,
) {
    // SAFETY: Caller passes a valid `Bytes` builder and `data[..size]` readable bytes.
    let (builder, slice) = unsafe {
        let slice = if size == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(data, size)
        };
        (&mut *ad, slice)
    };
    builder.push_additional(slice);
}

pub use reovim_unpack_array as unpack_array;
pub use reovim_unpack_integer as unpack_integer;
pub use reovim_unpack_keydict as unpack_keydict;
pub use reovim_unpack_skip as unpack_skip;
pub use reovim_unpack_string as unpack_string;
pub use reovim_unpacker_push_additional_data as push_additional_data;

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
                low: 0x5678_9abc,
                high: 0x0000_1234,
            }),
            0x0000_1234_5678_9abc
        );
        assert_eq!(decode_signed(Value { low: 0x80, high: 0 }, 1), -128);
        assert_eq!(
            decode_signed(
                Value {
                    low: 0x8000,
                    high: 0
                },
                2
            ),
            -32768
        );
        assert_eq!(
            decode_signed(
                Value {
                    low: 0xffff_ffff,
                    high: 0xffff_ffff,
                },
                8
            ),
            -1
        );
        assert_eq!(
            decode_floating(
                Value {
                    low: 2.5f32.to_bits(),
                    high: 0,
                },
                4
            ),
            2.5f64
        );
        let f64_bits = (-3.75f64).to_bits();
        assert_eq!(
            decode_floating(
                Value {
                    low: f64_bits as u32,
                    high: (f64_bits >> 32) as u32,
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
            len: 4,
            data: TokenData {
                value: Value { low: 42, high: 0 },
            },
        };
        assert_eq!(uint_tok.as_u64(), Some(42));
        assert_eq!(uint_tok.as_i64(), Some(42));
        assert_eq!(uint_tok.as_bool(), None);
        assert_eq!(uint_tok.as_low_i32(), Some(42));
        assert_eq!(uint_tok.decode_scalar_object().map(|o| o.kind), Some(2));

        let sint_tok = Token {
            kind: SINT,
            len: 1,
            data: TokenData {
                value: Value { low: 0xff, high: 0 },
            },
        };
        assert_eq!(sint_tok.as_u64(), None);
        assert_eq!(sint_tok.as_i64(), Some(-1));

        let bool_tok = Token {
            kind: BOOL,
            len: 1,
            data: TokenData {
                value: Value { low: 1, high: 0 },
            },
        };
        assert_eq!(bool_tok.as_bool(), Some(true));
        assert_eq!(bool_tok.as_i64(), None);

        let arr_tok = Token {
            kind: ARRAY,
            len: 3,
            data: TokenData {
                value: Value { low: 0, high: 0 },
            },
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
        assert_eq!(capacity(1), 1);
        assert_eq!(capacity(5), 8);
        assert_eq!(capacity(16), 16);
    }

    #[test]
    fn input_cursor_advances_short_tokens_and_bool_bytes_safely() {
        let mut cursor = InputCursor::new(&[0x07, 0xc2, 0xc3, 0xff, 0xc4]);
        assert_eq!(cursor.remaining(), 5);

        let t = cursor.take_short_token().unwrap();
        assert_eq!(t.as_u64(), Some(7));
        assert_eq!(cursor.remaining(), 4);

        assert_eq!(cursor.read_bool_byte(), Some(false));
        assert_eq!(cursor.read_bool_byte(), Some(true));
        assert_eq!(cursor.read_bool_byte(), None);

        let neg = cursor.take_short_token().unwrap();
        assert_eq!(neg.as_i64(), Some(-1));
        assert_eq!(cursor.remaining(), 1);

        // Multi-byte tag leaves cursor untouched for canonical reader.
        assert!(cursor.take_short_token().is_none());
        assert_eq!(cursor.remaining(), 1);
    }

    #[test]
    fn token_default_and_key_field_kind_decode() {
        let t = Token::default();
        assert_eq!(t.kind, 0);
        assert_eq!(t.len, 0);
        assert_eq!(t.as_u64(), None);

        assert_eq!(KeyFieldKind::from_raw(1), Some(KeyFieldKind::Boolean));
        assert_eq!(KeyFieldKind::from_raw(2), Some(KeyFieldKind::Integer));
        assert_eq!(KeyFieldKind::from_raw(4), Some(KeyFieldKind::String));
        assert_eq!(KeyFieldKind::from_raw(-1), Some(KeyFieldKind::StringArray));
        assert_eq!(KeyFieldKind::from_raw(0), None);
        assert_eq!(KeyFieldKind::from_raw(99), None);

        let parser = Parser::default();
        assert_eq!(parser.size, 0);
        assert_eq!(parser.nodes.len(), 33);
        let unpacker = Unpacker::default();
        assert_eq!(unpacker.state, 0);
        assert_eq!(unpacker.result.kind, 0);
        assert_eq!(unpacker.unpack_error.kind, K_ERROR_TYPE_NONE);
        assert!(!unpacker.has_line);
    }
}
