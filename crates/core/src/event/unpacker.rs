//! MessagePack streaming, RPC/redraw state and borrowed keydict decoding.
use super::unpacker_retired::{
    EXT_OBJECT_TYPE_MAX, EXT_OBJECT_TYPE_SHIFT, K_ERROR_TYPE_EXCEPTION, K_ERROR_TYPE_NONE,
    K_ERROR_TYPE_VALIDATION, grid_line_buf_attr, grid_line_buf_char, grid_line_buf_size,
    is_grid_line_handler, is_redraw_handler, mpack_read, mpack_rtoken, mpack_tokbuf_init,
    parse as mpack_parse, parser_init as mpack_parser_init, reovim_unpacker_key_error,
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
use core::{
    ffi::c_void,
    mem::{self, MaybeUninit},
    ptr,
};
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
#[repr(C)]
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
#[repr(C)]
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
#[repr(C)]
#[derive(Clone, Copy)]
pub struct UiHandler {
    pub name: *const u8,
    pub function: Option<UiDispatch>,
}
#[repr(C)]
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
pub type Host = u8;
pub(crate) mod unpacker_hf {}
pub unsafe fn native_host() -> &'static Host {
    &0
}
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
unsafe fn unsigned(t: Token) -> u64 {
    // SAFETY: Caller passes a numeric token whose `data.value` variant is active.
    decode_unsigned(unsafe { t.data.value })
}
unsafe fn signed(t: Token) -> i64 {
    // SAFETY: Caller passes a signed integer token whose `data.value` variant is active.
    decode_signed(unsafe { t.data.value }, t.len)
}
unsafe fn boolean(t: Token) -> bool {
    // SAFETY: Caller passes a boolean token whose `data.value` variant is active.
    decode_boolean(unsafe { t.data.value })
}
unsafe fn floating(t: Token) -> f64 {
    // SAFETY: Caller passes a float token whose `data.value` variant is active.
    decode_floating(unsafe { t.data.value }, t.len)
}
// Complete one-byte tokens have no pending payload. Keep multibyte and
// fragmented tokens in the canonical reader; no borrowed state crosses callbacks.
#[inline]
unsafe fn short_token(data: *mut *const u8, size: *mut usize) -> Option<Token> {
    // SAFETY: Caller provides valid `data`/`size` cursors pointing to `*size` readable bytes.
    unsafe {
        if *size == 0 {
            return None;
        }
        let (kind, len, value) = decode_short_token_parts(**data)?;
        *data = (*data).add(1);
        *size -= 1;
        Some(Token {
            kind,
            len,
            data: TokenData { value },
        })
    }
}
unsafe fn read(data: *mut *const u8, size: *mut usize, _h: &Host) -> Result<Token, i32> {
    // SAFETY: Caller provides valid `data`/`size` cursors for `mpack_rtoken`.
    unsafe {
        let mut t = mem::zeroed();
        let status = mpack_rtoken(data, size, &mut t);
        if status == 0 { Ok(t) } else { Err(status) }
    }
}
unsafe fn next(
    reader: *mut Reader,
    data: *mut *const u8,
    size: *mut usize,
    _h: &Host,
) -> Result<Token, i32> {
    // SAFETY: Caller provides a valid initialized `Reader` and `data`/`size` input cursors.
    unsafe {
        if (*reader).length == 0
            && (*reader).position == 0
            && (*reader).passthrough == 0
            && let Some(t) = short_token(data, size)
        {
            if t.kind > MAP {
                (*reader).passthrough = t.len;
            }
            return Ok(t);
        }
        let mut t = mem::zeroed();
        let status = mpack_read(reader, data, size, &mut t);
        if status == 0 { Ok(t) } else { Err(status) }
    }
}
unsafe fn enter(parser: *mut Parser, node: *mut Node, h: &Host) {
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
        match t.kind {
            NIL => result.write(nil()),
            BOOL => result.write(Object {
                kind: 1,
                data: ApiData {
                    boolean: boolean(t),
                },
            }),
            SINT => result.write(Object {
                kind: 2,
                data: ApiData { integer: signed(t) },
            }),
            UINT => result.write(Object {
                kind: 2,
                data: ApiData {
                    integer: unsigned(t) as i64,
                },
            }),
            FLOAT => result.write(Object {
                kind: 3,
                data: ApiData {
                    floating: floating(t),
                },
            }),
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
                    let mut buf = (*p).extension.as_ptr();
                    let mut size = pt.len as usize;
                    if let Ok(ext) = read(&mut buf, &mut size, h) {
                        let kind = pt.data.extension;
                        if ext.kind == UINT && (0..=EXT_OBJECT_TYPE_MAX).contains(&kind) {
                            res.write(Object {
                                kind: kind + EXT_OBJECT_TYPE_SHIFT,
                                data: ApiData {
                                    integer: unsigned(ext) as i64,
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
unsafe extern "C" fn enter_native(parser: *mut Parser, node: *mut Node) {
    // SAFETY: Called by `mpack_parse` with valid `parser` and `node` pointers.
    unsafe {
        enter(parser, node, &0);
    }
}
unsafe extern "C" fn nop(_parser: *mut Parser, _node: *mut Node) {}
unsafe fn init(p: *mut Unpacker, _h: &Host) {
    // SAFETY: Caller passes writable `Unpacker` storage.
    unsafe {
        mpack_parser_init(ptr::addr_of_mut!((*p).parser), 0);
        (*p).parser.data.pointer = p.cast();
        mpack_tokbuf_init(ptr::addr_of_mut!((*p).reader));
        (*p).unpack_error = Error {
            kind: K_ERROR_TYPE_NONE,
            message: ptr::null_mut(),
        };
        (*p).arena = Arena {
            block: ptr::null_mut(),
            position: 0,
            size: 0,
        };
        (*p).has_line = false;
    }
}
unsafe fn teardown(p: *mut Unpacker, _h: &Host) {
    // SAFETY: Caller passes an `Unpacker` initialized by `init`.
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
#[inline(never)]
unsafe fn compact_object(
    data: *const u8,
    size: usize,
    arena: *mut Arena,
    _h: &Host,
) -> Option<Object> {
    // SAFETY: Caller passes valid `data`/`size` cursors and a live `Arena`.
    unsafe {
        if size == 0 {
            return None;
        }
        let tag = *data;
        if size == 1
            && let Some(value) = compact_scalar(tag)
        {
            return Some(value);
        }
        if (0xa0..=0xbf).contains(&tag) && size == (tag & 31) as usize + 1 {
            let len = size - 1;
            let text = reovim_arena_alloc(arena, len + 1, false).cast::<u8>();
            ptr::copy_nonoverlapping(data.add(1), text, len);
            *text.add(len) = 0;
            return Some(Object {
                kind: 4,
                data: ApiData {
                    string: String {
                        data: text,
                        size: len,
                    },
                },
            });
        }
        if (0x90..=0x9f).contains(&tag) && size == (tag & 15) as usize + 1 {
            let count = size - 1;
            for i in 0..count {
                compact_scalar(*data.add(i + 1))?;
            }
            let items =
                reovim_arena_alloc(arena, count * mem::size_of::<Object>(), true).cast::<Object>();
            for i in 0..count {
                items
                    .add(i)
                    .write(compact_scalar(*data.add(i + 1)).unwrap());
            }
            return Some(Object {
                kind: 5,
                data: ApiData {
                    array: Array {
                        items,
                        size: count,
                        capacity: count,
                    },
                },
            });
        }
        None
    }
}
unsafe fn unpack(
    mut data: *const u8,
    mut size: usize,
    arena: *mut Arena,
    error: *mut Error,
    h: &Host,
) -> Object {
    // SAFETY: Caller passes readable `data[..size]`, live `Arena`, and writable `Error`.
    unsafe {
        if let Some(value) = compact_object(data, size, arena, h) {
            return value;
        }
        // The mpack initializer clears its own nodes; only fields read by Object callbacks need initialization.
        let mut storage = MaybeUninit::<Unpacker>::uninit();
        let p = storage.as_mut_ptr();
        mpack_parser_init(ptr::addr_of_mut!((*p).parser), 0);
        (*p).parser.data.pointer = p.cast();
        ptr::copy_nonoverlapping(arena, ptr::addr_of_mut!((*p).arena), 1);
        (*p).result = nil();
        let status = mpack_parse(
            ptr::addr_of_mut!((*p).parser),
            &mut data,
            &mut size,
            enter_native,
            nop,
        );
        ptr::copy_nonoverlapping(ptr::addr_of!((*p).arena), arena, 1);
        let message = match status {
            3 => Some(c"object was too deep to unpack"),
            1 => Some(c"incomplete msgpack string"),
            2 => Some(c"invalid msgpack string"),
            0 if size != 0 => Some(c"trailing data in msgpack string"),
            _ => None,
        };
        if let Some(m) = message {
            reovim_api_indirect_reovim_unpacker_error(
                error,
                K_ERROR_TYPE_EXCEPTION,
                m.as_ptr().cast(),
            );
        }
        (*p).result
    }
}
unsafe fn header(p: *mut Unpacker, h: &Host) -> bool {
    // SAFETY: Caller passes an initialized `Unpacker` with valid input cursor.
    unsafe {
        assert_eq!((*p).unpack_error.kind, K_ERROR_TYPE_NONE);
        let mut data = (*p).data;
        let mut size = (*p).size;
        let reader = ptr::addr_of_mut!((*p).reader);
        let parsed = (|| -> Result<(), i32> {
            let t = next(reader, &mut data, &mut size, h)?;
            if t.kind != ARRAY || !(3..=4).contains(&t.len) {
                return Err(0);
            }
            let count = t.len;
            let t = next(reader, &mut data, &mut size, h)?;
            if t.kind != UINT {
                return Err(0);
            }
            let kind = unsigned(t) as u32;
            if if count == 3 { kind != 2 } else { kind >= 2 } {
                return Err(0);
            }
            (*p).kind = kind as i32;
            (*p).request = 0;
            if kind != 2 {
                let t = next(reader, &mut data, &mut size, h)?;
                if t.kind != UINT {
                    return Err(0);
                }
                (*p).request = unsigned(t) as u32;
            }
            if kind != 1 {
                let mut t = next(reader, &mut data, &mut size, h)?;
                if !matches!(t.kind, STR | BIN) || t.len > 100 {
                    return Err(0);
                }
                (*p).method_len = t.len as usize;
                if (*p).method_len > 0 {
                    t = next(reader, &mut data, &mut size, h)?;
                    assert_eq!(t.kind, CHUNK);
                }
                if (t.len as usize) < (*p).method_len {
                    return Err(1);
                }
                (*p).handler = reovim_api_dispatch_native(
                    if t.len == 0 {
                        c"".as_ptr().cast()
                    } else {
                        t.data.chunk
                    },
                    t.len as usize,
                    ptr::addr_of_mut!((*p).unpack_error),
                );
            }
            Ok(())
        })();
        match parsed {
            Ok(()) => {
                (*p).data = data;
                (*p).size = size;
                true
            }
            Err(1) => {
                mpack_tokbuf_init(reader);
                false
            }
            Err(_) => {
                reovim_api_indirect_reovim_unpacker_error(
                    ptr::addr_of_mut!((*p).unpack_error),
                    K_ERROR_TYPE_VALIDATION,
                    c"failed to decode msgpack".as_ptr().cast(),
                );
                (*p).state = -1;
                false
            }
        }
    }
}
// Token reads advance only the local cursor; each state commits the original checkpoints.
unsafe fn typed(data: *mut *const u8, size: *mut usize, kind: i32, h: &Host) -> Result<Token, i32> {
    // SAFETY: Caller passes valid `data`/`size` input cursors.
    unsafe {
        let t = read(data, size, h)?;
        if t.kind == kind || (kind == STR && t.kind == BIN) || (kind == SINT && t.kind == UINT) {
            Ok(t)
        } else {
            Err(2)
        }
    }
}
unsafe fn redraw(p: *mut Unpacker, h: &Host) -> bool {
    // SAFETY: Caller passes an initialized `Unpacker` on the main thread.
    unsafe {
        let mut data = (*p).data;
        let mut size = (*p).size;
        let g = ptr::addr_of_mut!((*p).line);
        let parsed = (|| -> Result<(), i32> {
            if (*p).state == 10 {
                (*p).events = typed(&mut data, &mut size, ARRAY, h)?.len as i32;
            }
            if matches!((*p).state, 10 | 11) {
                (*p).calls = typed(&mut data, &mut size, ARRAY, h)?.len as i32;
                let old = (*p).calls;
                (*p).calls = old.wrapping_sub(1);
                if old == 0 {
                    return Err(2);
                }
                let t = typed(&mut data, &mut size, STR, h)?;
                if t.len as usize > size {
                    return Err(1);
                }
                (*p).ui = ui_client_get_redraw_handler(data, t.len as usize, ptr::null_mut());
                data = data.add(t.len as usize);
                size -= t.len as usize;
                (*p).events = (*p).events.wrapping_sub(1);
                (*p).data = data;
                (*p).size = size;
                if !(*p)
                    .ui
                    .function
                    .is_some_and(|f| is_grid_line_handler(f as *const c_void))
                {
                    (*p).state = 12;
                    return Ok(());
                }
                (*p).state = 14;
                (*p).arena = Arena {
                    block: ptr::null_mut(),
                    position: 0,
                    size: 0,
                };
            }
            if (*p).state == 14 {
                if typed(&mut data, &mut size, ARRAY, h)?.len as i32 != 5 {
                    return Err(2);
                }
                for i in 0..3 {
                    (*g).args[i] = typed(&mut data, &mut size, UINT, h)?.data.value.low as i32;
                }
                // Upstream casts to int and only asserts in debug builds; a count past
                // i32::MAX can never be satisfied, so reject it as a decode error.
                (*g).count =
                    i32::try_from(typed(&mut data, &mut size, ARRAY, h)?.len).map_err(|_| 2)?;
                (*g).cell = 0;
                (*g).column = 0;
                (*g).attr = -1;
                (*p).data = data;
                (*p).size = size;
                (*p).state = 15;
            }
            if (*p).state == 15 {
                while (*g).cell != (*g).count {
                    assert!((*g).cell < (*g).count);
                    let count = typed(&mut data, &mut size, ARRAY, h)?.len as i32;
                    if !(1..=3).contains(&count) {
                        return Err(2);
                    }
                    let t = typed(&mut data, &mut size, STR, h)?;
                    if t.len as usize > size {
                        return Err(1);
                    }
                    let cell = data;
                    let len = t.len as usize;
                    data = data.add(len);
                    size -= len;
                    if count >= 2 {
                        (*g).attr = typed(&mut data, &mut size, SINT, h)?.data.value.low as i32;
                    }
                    let repeat = if count >= 3 {
                        typed(&mut data, &mut size, UINT, h)?.data.value.low as i32
                    } else {
                        1
                    };
                    (*g).clear = 0;
                    if (*g).cell == (*g).count - 1 && len == 1 && *cell == b' ' && repeat > 1 {
                        (*g).clear = repeat;
                    } else if repeat == 0
                        && len >= 2
                        && reovim_upcall_l6u_cl_ascii_runs_negotiated()
                    {
                        // rvi `[text, attr, 0]` run: one printable ASCII cell per byte.
                        let column = (*g).column as usize;
                        if column + len > grid_line_buf_size() {
                            return Err(2);
                        }
                        let bytes = core::slice::from_raw_parts(cell, len);
                        for (offset, &byte) in bytes.iter().enumerate() {
                            if !(0x20..0x7f).contains(&byte) {
                                return Err(2);
                            }
                            let sc = u32::from_ne_bytes([byte, 0, 0, 0]);
                            grid_line_buf_char().add(column + offset).write(sc);
                            grid_line_buf_attr().add(column + offset).write((*g).attr);
                        }
                        (*g).column += len as i32;
                    } else {
                        let sc =
                            crate::upcalls_l6_grid::reovim_upcall_l6g_schar_from_buf(cell, len);
                        for _ in 0..repeat {
                            if (*g).column >= grid_line_buf_size() as i32 {
                                return Err(2);
                            }
                            grid_line_buf_char().add((*g).column as usize).write(sc);
                            grid_line_buf_attr()
                                .add((*g).column as usize)
                                .write((*g).attr);
                            (*g).column += 1;
                        }
                    }
                    (*p).data = data;
                    (*p).size = size;
                    (*g).cell += 1;
                }
                (*p).state = 16;
            }
            if (*p).state == 16 {
                (*g).wrap = boolean(typed(&mut data, &mut size, BOOL, h)?);
                (*p).data = data;
                (*p).size = size;
                return Ok(());
            }
            if (*p).state == 12 {
                return Ok(());
            }
            std::process::abort();
        })();
        match parsed {
            Ok(()) => true,
            Err(1) => false,
            Err(_) => {
                (*p).state = -1;
                false
            }
        }
    }
}
unsafe fn advance(p: *mut Unpacker, h: &Host) -> bool {
    // SAFETY: Caller passes an initialized `Unpacker` on the main thread.
    unsafe {
        assert!((*p).state >= 0);
        (*p).has_line = false;
        if (*p).state == 0 {
            if !header(p, h) {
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
            if !redraw(p, h) {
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
                    enter_native,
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
                    (*p).calls = (*p).calls.wrapping_sub(1);
                    (*p).state = if (*p).calls > 0 {
                        if (*p).state == 16 { 14 } else { 12 }
                    } else if (*p).events > 0 {
                        11
                    } else {
                        0
                    };
                }
                _ => std::process::abort(),
            }
            return true;
        }
    }
}
unsafe fn string(data: *mut *const u8, size: *mut usize, h: &Host) -> String {
    // SAFETY: Caller passes valid `data`/`size` input cursors.
    unsafe {
        let mut cursor = *data;
        let mut remaining = *size;
        if let Ok(t) = read(&mut cursor, &mut remaining, h)
            && matches!(t.kind, STR | BIN)
            && remaining >= t.len as usize
        {
            *data = cursor.add(t.len as usize);
            *size = remaining - t.len as usize;
            return String {
                data: cursor.cast_mut(),
                size: t.len as usize,
            };
        }
        String {
            data: ptr::null_mut(),
            size: 0,
        }
    }
}
unsafe fn array(data: *mut *const u8, size: *mut usize, h: &Host) -> isize {
    // SAFETY: Caller passes valid `data`/`size` input cursors.
    unsafe {
        match read(data, size, h) {
            Ok(t) if t.kind == ARRAY => t.len as isize,
            _ => -1,
        }
    }
}
unsafe fn integer_token(t: Token, result: *mut i64, _h: &Host) -> bool {
    // SAFETY: Caller passes a valid writable `result` pointer.
    unsafe {
        match t.kind {
            UINT => {
                *result = unsigned(t) as i64;
                true
            }
            SINT => {
                *result = signed(t);
                true
            }
            _ => false,
        }
    }
}
unsafe fn integer(data: *mut *const u8, size: *mut usize, result: *mut i64, h: &Host) -> bool {
    // SAFETY: Caller passes valid `data`/`size` cursors and writable `result`.
    unsafe {
        match read(data, size, h) {
            Ok(t) => integer_token(t, result, h),
            Err(_) => false,
        }
    }
}
unsafe fn skip(data: *mut *const u8, size: *mut usize, _h: &Host) -> i32 {
    // SAFETY: Caller passes valid `data`/`size` input cursors.
    unsafe {
        // mpack_parser_init initializes the parser and its complete node storage.
        let mut storage = MaybeUninit::<Parser>::uninit();
        let parser = storage.as_mut_ptr();
        mpack_parser_init(parser, 0);
        mpack_parse(parser, data, size, nop, nop)
    }
}
fn capacity(mut n: usize) -> usize {
    n = n.wrapping_sub(1);
    for shift in [1, 2, 4, 8, 16] {
        n |= n >> shift;
    }
    n.wrapping_add(1)
}
unsafe fn append(ad: *mut Bytes, data: *const u8, len: usize, _h: &Host) {
    // SAFETY: Caller passes valid `Bytes` builder and `data[..len]` readable bytes.
    unsafe {
        if len == 0 {
            return;
        }
        let needed = (*ad).size + len;
        if (*ad).capacity < needed {
            (*ad).capacity = capacity(needed);
            (*ad).items = reovim_xrealloc((*ad).items.cast(), (*ad).capacity).cast();
        }
        ptr::copy_nonoverlapping(data, (*ad).items.add((*ad).size), len);
        (*ad).size += len;
    }
}
unsafe fn additional(ad: *mut Bytes, data: *const u8, size: usize, h: &Host) {
    // SAFETY: Caller passes valid `Bytes` builder and `data[..size]` readable bytes.
    unsafe {
        if (*ad).size == 0 {
            append(ad, [0u8; 8].as_ptr(), 8, h);
        }
        let header = (*ad).items.cast::<u32>();
        header.write(header.read().wrapping_add(1));
        header
            .add(1)
            .write(header.add(1).read().wrapping_add(size as u32));
        append(ad, data, size, h);
    }
}
unsafe fn keydict(
    value: *mut c_void,
    hash: Hash,
    ad: *mut Bytes,
    data: *mut *const u8,
    size: *mut usize,
    error: *mut *mut u8,
    h: &Host,
) -> bool {
    // SAFETY: Caller passes valid keydict struct pointer, hash callback, input cursors, and error out-pointer.
    unsafe {
        let count = match read(data, size, h) {
            Ok(t) if t.kind == MAP => t.len as usize,
            _ => {
                *error = reovim_xstrdup(c"is not a dict".as_ptr().cast());
                return false;
            }
        };
        for _ in 0..count {
            let begin = *data;
            let key = string(data, size, h);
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
                if skip(data, size, h) != 0 {
                    return false;
                }
                if !ad.is_null() {
                    additional(ad, begin, (*data).offset_from(begin) as usize, h);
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
            let invalid = match (*field).kind {
                1 => {
                    if *size == 0 || **data & 0xfe != 0xc2 {
                        Some(0)
                    } else {
                        mem.cast::<bool>().write(**data & 1 != 0);
                        *data = (*data).add(1);
                        *size -= 1;
                        None
                    }
                }
                2 => {
                    if integer(data, size, mem.cast(), h) {
                        None
                    } else {
                        Some(1)
                    }
                }
                4 => {
                    let val = string(data, size, h);
                    if val.data.is_null() {
                        Some(2)
                    } else {
                        mem.cast::<String>().write(val);
                        None
                    }
                }
                -1 => {
                    let count = array(data, size, h);
                    if count < 0 {
                        Some(3)
                    } else {
                        let a = mem.cast::<Strings>();
                        let needed = (*a).size + count as usize;
                        if (*a).capacity < needed {
                            (*a).capacity = capacity(needed);
                            (*a).items = reovim_xrealloc(
                                (*a).items.cast(),
                                (*a).capacity * mem::size_of::<String>(),
                            )
                            .cast();
                        }
                        let mut bad = false;
                        for _ in 0..count {
                            let item = string(data, size, h);
                            if item.data.is_null() {
                                bad = true;
                                break;
                            }
                            if (*a).size == (*a).capacity {
                                (*a).capacity = if (*a).capacity == 0 {
                                    8
                                } else {
                                    (*a).capacity * 2
                                };
                                (*a).items = reovim_xrealloc(
                                    (*a).items.cast(),
                                    (*a).capacity * mem::size_of::<String>(),
                                )
                                .cast();
                            }
                            (*a).items.add((*a).size).write(item);
                            (*a).size += 1;
                        }
                        if bad { Some(4) } else { None }
                    }
                }
                _ => std::process::abort(),
            };
            if let Some(kind) = invalid {
                *error = reovim_unpacker_key_error(kind, key.data, key.size);
                return false;
            }
        }
        true
    }
}
macro_rules! export{($name:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Native layouts, parser callbacks, arena/borrowed input and field ownership obey the original contract.
 pub unsafe extern "C" fn $name($($arg: $ty),*)->$ret{
     // SAFETY: Caller upholds the `# Safety` contract for this exported unpacker entry point.
     unsafe{$kernel($($arg,)*&0)}
 }
}}
export!(reovim_unpack,unpack,(data:*const u8,size:usize,arena:*mut Arena,error:*mut Error)->Object);
export!(reovim_unpacker_init,init,(p:*mut Unpacker)->());
export!(reovim_unpacker_teardown,teardown,(p:*mut Unpacker)->());
export!(reovim_unpacker_parse_header,header,(p:*mut Unpacker)->bool);
export!(reovim_unpacker_advance,advance,(p:*mut Unpacker)->bool);
export!(reovim_unpacker_parse_redraw,redraw,(p:*mut Unpacker)->bool);
export!(reovim_unpack_string,string,(data:*mut *const u8,size:*mut usize)->String);
export!(reovim_unpack_array,array,(data:*mut *const u8,size:*mut usize)->isize);
export!(reovim_unpack_integer,integer,(data:*mut *const u8,size:*mut usize,result:*mut i64)->bool);
export!(reovim_unpack_uint_or_sint,integer_token,(token:Token,result:*mut i64)->bool);
export!(reovim_unpack_skip,skip,(data:*mut *const u8,size:*mut usize)->i32);
export!(reovim_unpacker_push_additional_data,additional,(ad:*mut Bytes,data:*const u8,size:usize)->());
export!(reovim_unpack_keydict,keydict,(value:*mut c_void,hash:Hash,ad:*mut Bytes,data:*mut *const u8,size:*mut usize,error:*mut *mut u8)->bool);
/// # Safety
/// Callback ABI matches Native mpack nodes.
pub unsafe extern "C" fn reovim_unpacker_api_parse_exit(
    _parser: *mut Parser,
    _node: *mut Node,
    _h: *const Host,
) {
}
/// # Safety
/// Callback ABI matches Native mpack nodes.
pub unsafe extern "C" fn reovim_unpacker_parse_nop(
    _parser: *mut Parser,
    _node: *mut Node,
    _h: *const Host,
) {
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
}
