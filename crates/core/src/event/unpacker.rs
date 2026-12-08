//! MessagePack streaming, RPC/redraw state and borrowed keydict decoding.
use super::unpacker_retired::{
    EXT_OBJECT_TYPE_MAX, EXT_OBJECT_TYPE_SHIFT, K_ERROR_TYPE_EXCEPTION, K_ERROR_TYPE_NONE,
    K_ERROR_TYPE_VALIDATION, grid_line_buf_attr, grid_line_buf_char, grid_line_buf_size,
    is_grid_line_handler, is_redraw_handler, parse as mpack_parse,
    parser_init as mpack_parser_init, ui_client_get_redraw_handler,
};
use crate::mpack::{Token, TokenData, UnpackerReader as Reader, Value, read_slice, rtoken_slice};
use crate::upcalls_l6_api::{
    reovim_upcall_l6a_reovim_api_dispatch_native as reovim_api_dispatch_native,
    reovim_upcall_l6a_reovim_api_indirect_reovim_unpacker_error as reovim_api_indirect_reovim_unpacker_error,
};
use crate::{
    allocation::{Arena, reovim_arena_alloc, reovim_arena_finish, reovim_arena_mem_free},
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
            arena: empty_arena(),
            events: 0,
            calls: 0,
            ui: UiHandler::default(),
            line: GridEvent::default(),
            has_line: false,
        }
    }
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

fn empty_arena() -> Arena {
    Arena {
        block: ptr::null_mut(),
        position: 0,
        size: 0,
    }
}

trait ArenaExt {
    fn alloc_uninit_slice<T>(&mut self, count: usize, align: bool) -> &mut [mem::MaybeUninit<T>];
    fn alloc_cstr_uninit(&mut self, len: usize) -> (String, &mut [mem::MaybeUninit<u8>]);
    fn alloc_cstr(&mut self, bytes: &[u8]) -> String;
    fn alloc_array(&mut self, count: usize) -> (Array, &mut [mem::MaybeUninit<Object>]);
    fn alloc_dict(&mut self, count: usize) -> Dict;
}

impl ArenaExt for Arena {
    #[inline]
    fn alloc_uninit_slice<T>(&mut self, count: usize, align: bool) -> &mut [mem::MaybeUninit<T>] {
        let byte_len = count
            .checked_mul(mem::size_of::<T>())
            .expect("arena allocation byte length overflow");
        // SAFETY: `self` is an exclusively borrowed `Arena`; `reovim_arena_alloc` returns a
        // valid non-null pointer (aligned when `align` is true) for `count` `T` slots.
        unsafe {
            let raw = reovim_arena_alloc(self, byte_len, align).cast::<mem::MaybeUninit<T>>();
            core::slice::from_raw_parts_mut(raw, count)
        }
    }

    #[inline]
    fn alloc_cstr_uninit(&mut self, len: usize) -> (String, &mut [mem::MaybeUninit<u8>]) {
        let buf = self.alloc_uninit_slice::<u8>(len + 1, false);
        buf[len].write(0);
        let data = buf.as_mut_ptr().cast::<u8>();
        let (body, _) = buf.split_at_mut(len);
        (String { data, size: len }, body)
    }

    #[inline]
    fn alloc_cstr(&mut self, bytes: &[u8]) -> String {
        let (string, body) = self.alloc_cstr_uninit(bytes.len());
        for (slot, &b) in body.iter_mut().zip(bytes) {
            slot.write(b);
        }
        string
    }

    #[inline]
    fn alloc_array(&mut self, count: usize) -> (Array, &mut [mem::MaybeUninit<Object>]) {
        let items = self.alloc_uninit_slice::<Object>(count, true);
        let array = Array {
            size: count,
            capacity: count,
            items: items.as_mut_ptr().cast::<Object>(),
        };
        (array, items)
    }

    #[inline]
    fn alloc_dict(&mut self, count: usize) -> Dict {
        let items = self.alloc_uninit_slice::<ApiPair>(count, true);
        Dict {
            size: count,
            capacity: count,
            items: items.as_mut_ptr().cast::<ApiPair>(),
        }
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

/// Safe slice cursor over a C-ABI `(data, size)` byte stream.
struct InputCursor<'a> {
    bytes: &'a [u8],
}

impl<'a> InputCursor<'a> {
    #[inline]
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes }
    }

    /// Borrows `(data, size)` as a safe slice for `f`, returning `(result, remaining_ptr, remaining_len)`.
    ///
    /// # Safety
    /// When `size > 0`, `data` must point to at least `size` readable bytes for the duration of `f`.
    #[inline]
    unsafe fn with_bytes<R>(
        data: *const u8,
        size: usize,
        f: impl FnOnce(&mut InputCursor<'_>) -> R,
    ) -> (R, *const u8, usize) {
        let slice = if size == 0 {
            &[]
        } else {
            // SAFETY: Caller guarantees `data[..size]` is readable for the duration of `f`.
            unsafe { core::slice::from_raw_parts(data, size) }
        };
        let mut cursor = InputCursor::new(slice);
        let result = f(&mut cursor);
        (result, cursor.as_ptr(), cursor.remaining())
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
    fn checkpoint(&self, data: &mut *const u8, size: &mut usize) {
        *data = self.as_ptr();
        *size = self.remaining();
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
            data: TokenData { value },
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
                let (s, _) = (*p).arena.alloc_cstr_uninit(t.length as usize);
                if !key.is_null() {
                    key.write(s);
                } else {
                    result.write(Object {
                        kind: 4,
                        data: ApiData { string: s },
                    });
                }
                (*node).data[0].pointer = s.data.cast();
            }
            EXT => {
                result.write(nil());
                (*node).data[0].pointer = result.cast();
            }
            CHUNK => {
                assert!(!parent.is_null());
                let pt = (*parent).token;
                let pos = (*parent).position;
                let chunk = if t.length == 0 {
                    &[]
                } else {
                    core::slice::from_raw_parts(t.data.chunk_ptr, t.length as usize)
                };
                if matches!(pt.kind, STR | BIN) {
                    ptr::copy_nonoverlapping(
                        chunk.as_ptr(),
                        (*parent).data[0].pointer.cast::<u8>().add(pos),
                        chunk.len(),
                    );
                } else {
                    let res = (*parent).data[0].pointer.cast::<Object>();
                    let end = pos + chunk.len();
                    if end > (*p).extension.len() {
                        res.write(nil());
                        return;
                    }
                    (&mut (*p).extension)[pos..end].copy_from_slice(chunk);
                    if end < pt.length as usize {
                        return;
                    }
                    let ext_bytes = &(&(*p).extension)[..pt.length as usize];
                    res.write(decode_ext_object(pt.data.ext_type, ext_bytes));
                }
            }
            ARRAY => {
                let (array, _) = (*p).arena.alloc_array(t.length as usize);
                result.write(Object {
                    kind: 5,
                    data: ApiData { array },
                });
                (*node).data[0].pointer = result.cast();
            }
            MAP => {
                let dict = (*p).arena.alloc_dict(t.length as usize);
                result.write(Object {
                    kind: 6,
                    data: ApiData { dict },
                });
                (*node).data[0].pointer = result.cast();
            }
            _ => {}
        }
    }
}
extern "C" fn nop(_parser: *mut Parser, _node: *mut Node) {}
/// # Safety
/// Caller passes writable `Unpacker` storage.
pub unsafe extern "C" fn reovim_unpacker_init(p: *mut Unpacker) {
    // SAFETY: Caller passes valid writable `Unpacker` storage.
    let u = unsafe { &mut *p };
    let self_ptr: *mut Unpacker = u;
    mpack_parser_init(&mut u.parser, 0);
    u.parser.data.pointer = self_ptr.cast();
    u.reader.reset();
    u.unpack_error = Error {
        kind: K_ERROR_TYPE_NONE,
        message: ptr::null_mut(),
    };
    u.arena = empty_arena();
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
        let arena = &mut *arena;
        if size != 0 {
            let bytes = core::slice::from_raw_parts(data, size);
            if let Some(value) = compact_object(bytes, arena) {
                return value;
            }
        }
        let mut unpacker = Unpacker::default();
        mpack_parser_init(&mut unpacker.parser, 0);
        let p = ptr::from_mut(&mut unpacker);
        (*p).parser.data.pointer = p.cast();
        mem::swap(arena, &mut (*p).arena);
        let status = mpack_parse(
            ptr::addr_of_mut!((*p).parser),
            &mut data,
            &mut size,
            enter,
            nop,
        );
        mem::swap(&mut (*p).arena, arena);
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
    let data = u.data;
    let size = u.size;
    // SAFETY: `u` is an initialized `Unpacker` with a valid input buffer `data[..size]`.
    unsafe {
        let (parsed, next_ptr, next_len) =
            InputCursor::with_bytes(data, size, |cursor| -> Result<(), i32> {
                let t = cursor.next_token(&mut u.reader)?;
                if t.kind != ARRAY || !(3..=4).contains(&t.length) {
                    return Err(0);
                }
                let count = t.length;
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
                    if !matches!(t.kind, STR | BIN) || t.length > 100 {
                        return Err(0);
                    }
                    u.method_len = t.length as usize;
                    if u.method_len > 0 {
                        t = cursor.next_token(&mut u.reader)?;
                        assert_eq!(t.kind, CHUNK);
                    }
                    if (t.length as usize) < u.method_len {
                        return Err(1);
                    }
                    u.handler = reovim_api_dispatch_native(
                        if t.length == 0 {
                            c"".as_ptr().cast()
                        } else {
                            t.data.chunk_ptr
                        },
                        t.length as usize,
                        &mut u.unpack_error,
                    );
                }
                Ok(())
            });
        match parsed {
            Ok(()) => {
                u.data = next_ptr;
                u.size = next_len;
                true
            }
            Err(1) => {
                u.reader.reset();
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
    let data = u.data;
    let size = u.size;
    let g = &mut u.line;
    // SAFETY: `u` is an initialized `Unpacker` on the main thread with valid input `data[..size]`,
    // and `grid_line_buf_{char,attr}` hold `grid_line_buf_size()` writable elements.
    unsafe {
        let (parsed, _, _) = InputCursor::with_bytes(data, size, |cursor| -> Result<(), i32> {
            if u.state == 10 {
                u.events = cursor.read_typed(ARRAY)?.length as i32;
            }
            if matches!(u.state, 10 | 11) {
                u.calls = cursor.read_typed(ARRAY)?.length as i32;
                let old = u.calls;
                u.calls = old.wrapping_sub(1);
                if old == 0 {
                    return Err(2);
                }
                let len = cursor.read_typed(STR)?.length as usize;
                let name = cursor.take_bytes(len)?;
                u.ui = ui_client_get_redraw_handler(name, None);
                u.events = u.events.wrapping_sub(1);
                cursor.checkpoint(&mut u.data, &mut u.size);
                if !u
                    .ui
                    .function
                    .is_some_and(|f| is_grid_line_handler(f as *const c_void))
                {
                    u.state = 12;
                    return Ok(());
                }
                u.state = 14;
                u.arena = empty_arena();
            }
            if u.state == 14 {
                if cursor.read_typed(ARRAY)?.length as i32 != 5 {
                    return Err(2);
                }
                for arg in &mut g.args {
                    *arg = cursor.read_typed(UINT)?.as_low_i32().ok_or(2)?;
                }
                // Upstream casts to int and only asserts in debug builds; a count past
                // i32::MAX can never be satisfied, so reject it as a decode error.
                g.count = i32::try_from(cursor.read_typed(ARRAY)?.length).map_err(|_| 2)?;
                g.cell = 0;
                g.column = 0;
                g.attr = -1;
                cursor.checkpoint(&mut u.data, &mut u.size);
                u.state = 15;
            }
            if u.state == 15 {
                let buf_size = grid_line_buf_size();
                let (chars, attrs) = if buf_size == 0 {
                    (&mut [][..], &mut [][..])
                } else {
                    (
                        core::slice::from_raw_parts_mut(grid_line_buf_char(), buf_size),
                        core::slice::from_raw_parts_mut(grid_line_buf_attr(), buf_size),
                    )
                };
                while g.cell != g.count {
                    assert!(g.cell < g.count);
                    let count = cursor.read_typed(ARRAY)?.length as i32;
                    if !(1..=3).contains(&count) {
                        return Err(2);
                    }
                    let len = cursor.read_typed(STR)?.length as usize;
                    let cell_bytes = cursor.take_bytes(len)?;
                    let is_space = cell_bytes == b" ";
                    let is_ascii_run = cell_bytes.iter().all(|&b| (0x20..0x7f).contains(&b));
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
                        let end = column.checked_add(len).ok_or(2)?;
                        if end > chars.len() || !is_ascii_run {
                            return Err(2);
                        }
                        for (offset, &byte) in cell_bytes.iter().enumerate() {
                            chars[column + offset] = u32::from_ne_bytes([byte, 0, 0, 0]);
                            attrs[column + offset] = g.attr;
                        }
                        g.column += len as i32;
                    } else {
                        let sc = crate::upcalls_l6_grid::reovim_upcall_l6g_schar_from_buf(
                            cell_bytes.as_ptr(),
                            cell_bytes.len(),
                        );
                        if repeat > 0 {
                            let start = g.column as usize;
                            let end = start.checked_add(repeat as usize).ok_or(2)?;
                            if end > chars.len() {
                                return Err(2);
                            }
                            chars[start..end].fill(sc);
                            attrs[start..end].fill(g.attr);
                            g.column = end as i32;
                        }
                    }
                    cursor.checkpoint(&mut u.data, &mut u.size);
                    g.cell += 1;
                }
                u.state = 16;
            }
            if u.state == 16 {
                g.wrap = cursor.read_typed(BOOL)?.as_bool().ok_or(2)?;
                cursor.checkpoint(&mut u.data, &mut u.size);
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
                (*p).arena = empty_arena();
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
                (*p).arena = empty_arena();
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
            data: TokenData {
                value: Value { lo: 42, hi: 0 },
            },
        };
        assert_eq!(uint_tok.as_u64(), Some(42));
        assert_eq!(uint_tok.as_bool(), None);
        assert_eq!(uint_tok.as_low_i32(), Some(42));
        assert_eq!(uint_tok.decode_scalar_object().map(|o| o.kind), Some(2));

        let sint_tok = Token {
            kind: SINT,
            length: 1,
            data: TokenData {
                value: Value { lo: 0xff, hi: 0 },
            },
        };
        assert_eq!(sint_tok.as_u64(), None);

        let bool_tok = Token {
            kind: BOOL,
            length: 1,
            data: TokenData {
                value: Value { lo: 1, hi: 0 },
            },
        };
        assert_eq!(bool_tok.as_bool(), Some(true));

        let arr_tok = Token {
            kind: ARRAY,
            length: 3,
            data: TokenData {
                value: Value { lo: 0, hi: 0 },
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
