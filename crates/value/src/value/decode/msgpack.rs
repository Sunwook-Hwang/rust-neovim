//! MessagePack token assembly uses Native traversal with Rust value ownership.
use super::*;
use core::mem::offset_of;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MpackTokenKind {
    Nil,
    Boolean,
    Uint,
    Sint,
    Float,
    Chunk,
    Array,
    Map,
    Str,
    Bin,
    Ext,
}

impl MpackTokenKind {
    #[inline]
    fn from_raw(kind: i32) -> Option<Self> {
        match kind {
            1 => Some(Self::Nil),
            2 => Some(Self::Boolean),
            3 => Some(Self::Uint),
            4 => Some(Self::Sint),
            5 => Some(Self::Float),
            6 => Some(Self::Chunk),
            7 => Some(Self::Array),
            8 => Some(Self::Map),
            9 => Some(Self::Str),
            10 => Some(Self::Bin),
            11 => Some(Self::Ext),
            _ => None,
        }
    }

    #[inline]
    fn is_temp_buffer(self) -> bool {
        matches!(self, Self::Map | Self::Str | Self::Bin | Self::Ext)
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Parts {
    low: u32,
    high: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union TokenData {
    parts: Parts,
    chunk: *const u8,
    extension: i32,
}
impl Default for TokenData {
    #[inline]
    fn default() -> Self {
        Self {
            parts: Parts::default(),
        }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Token {
    kind: i32,
    length: u32,
    data: TokenData,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union NodeData {
    pointer: *mut c_void,
    unsigned: u64,
    signed: i64,
    float: f64,
}
impl Default for NodeData {
    #[inline]
    fn default() -> Self {
        Self {
            pointer: ptr::null_mut(),
        }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Node {
    token: Token,
    position: usize,
    key: i32,
    pub data: [NodeData; 2],
}
#[repr(C)]
#[derive(Default)]
pub struct TokenBuffer {
    pending: [u8; 9],
    token: Token,
    position: usize,
    length: usize,
    passthrough: u32,
}
#[repr(C)]
pub struct Parser {
    data: NodeData,
    size: u32,
    capacity: u32,
    status: i32,
    exiting: i32,
    tokens: TokenBuffer,
    items: [Node; 33],
}
impl Default for Parser {
    #[inline]
    fn default() -> Self {
        Self {
            data: NodeData::default(),
            size: 0,
            capacity: 0,
            status: 0,
            exiting: 0,
            tokens: TokenBuffer::default(),
            items: [Node::default(); 33],
        }
    }
}

fn is_mpack_temp_buffer_kind(kind: i32) -> bool {
    MpackTokenKind::from_raw(kind).is_some_and(MpackTokenKind::is_temp_buffer)
}

fn mpack_map_slot_index(position: usize, key: i32) -> usize {
    position * 2 + key as usize
}

fn mpack_map_buffer_bytes(count: usize) -> usize {
    count * 2 * core::mem::size_of::<Value>()
}

fn is_valid_dict_key_str(kind: i32, first_byte: Option<u8>) -> bool {
    kind == STRING && first_byte.is_some_and(|b| b != 0)
}

unsafe fn allocate_zero_end(size: usize) -> *mut u8 {
    // SAFETY: `xmalloc` returns a valid allocation of `size + 1` bytes; writing the NUL sentinel at `size` is in bounds.
    unsafe {
        let bytes = crate::allocation::xmalloc(size + 1).cast::<u8>();
        *bytes.add(size) = 0;
        bytes
    }
}
/// # Safety
/// Node has the Native sentinel parent and writable token data slots.
pub unsafe extern "C" fn reovim_mpack_enter(parser: *mut Parser, node: *mut Node) {
    // SAFETY: `parser` holds the root `Value` pointer in `data.pointer` and `node` has a valid sentinel/parent slot at `node.sub(1)`.
    unsafe {
        let root = (*parser).data.pointer.cast::<Value>();
        let candidate = node.sub(1);
        let parent = if (*candidate).position == usize::MAX {
            ptr::null_mut()
        } else {
            candidate
        };
        let mut result = ptr::null_mut();
        if parent.is_null() {
            result = root;
        } else {
            match MpackTokenKind::from_raw((*parent).token.kind) {
                Some(MpackTokenKind::Array) => {
                    result = reovim_tv_list_append_owned_tv(
                        (*parent).data[1].pointer.cast(),
                        Value::default(),
                    );
                }
                Some(MpackTokenKind::Map) => {
                    result = (*parent).data[1]
                        .pointer
                        .cast::<Value>()
                        .add(mpack_map_slot_index((*parent).position, (*parent).key));
                }
                Some(MpackTokenKind::Str | MpackTokenKind::Bin | MpackTokenKind::Ext) => {
                    assert_eq!(
                        MpackTokenKind::from_raw((*node).token.kind),
                        Some(MpackTokenKind::Chunk)
                    );
                }
                _ => std::process::abort(),
            }
        }
        (*node).data[0].pointer = result.cast();
        (*node).data[1].pointer = ptr::null_mut();
        let token = (*node).token;
        // `Token` and `crate::mpack::Token` have identical `#[repr(C)]` layouts.
        let mpack_token = core::mem::transmute::<Token, crate::mpack::Token>(token);
        match MpackTokenKind::from_raw(token.kind) {
            Some(MpackTokenKind::Nil) => {
                *result = Value {
                    kind: SPECIAL,
                    lock: 0,
                    data: Payload { small: 0 },
                }
            }
            Some(MpackTokenKind::Boolean) => {
                *result = Value {
                    kind: BOOL,
                    lock: 0,
                    data: Payload {
                        small: i32::from(crate::mpack::unpack_boolean(mpack_token)),
                    },
                }
            }
            Some(MpackTokenKind::Uint) => {
                json::reovim_decode_positive(result, crate::mpack::unpack_uint(mpack_token))
            }
            Some(MpackTokenKind::Sint) => {
                *result = Value {
                    kind: NUMBER,
                    lock: 0,
                    data: Payload {
                        number: crate::mpack::unpack_sint(mpack_token),
                    },
                }
            }
            Some(MpackTokenKind::Float) => {
                *result = Value {
                    kind: FLOAT,
                    lock: 0,
                    data: Payload {
                        float: crate::mpack::unpack_float_fast(mpack_token),
                    },
                }
            }
            Some(MpackTokenKind::Str | MpackTokenKind::Bin | MpackTokenKind::Ext) => {
                (*node).data[1].pointer = allocate_zero_end(token.length as usize).cast()
            }
            Some(MpackTokenKind::Chunk) => {
                let bytes = (*parent).data[1]
                    .pointer
                    .cast::<u8>()
                    .add((*parent).position);
                ptr::copy_nonoverlapping(token.data.chunk, bytes, token.length as usize);
            }
            Some(MpackTokenKind::Array) => {
                let list = reovim_tv_list_alloc(token.length as isize);
                (*list).refs += 1;
                *result = Value {
                    kind: LIST,
                    lock: 0,
                    data: Payload { list },
                };
                (*node).data[1].pointer = list.cast();
            }
            Some(MpackTokenKind::Map) => {
                (*node).data[1].pointer =
                    allocate_zero_end(mpack_map_buffer_bytes(token.length as usize)).cast()
            }
            None => {}
        }
    }
}
/// # Safety
/// Active Native parser nodes contain initialized temporary-storage pointers.
pub unsafe extern "C" fn reovim_mpack_error_free(parser: *mut Parser) {
    // SAFETY: `parser` is valid and `items[..size]` are initialized parser stack nodes.
    unsafe {
        let parser = &mut *parser;
        let count = (parser.size as usize).min(parser.items.len());
        for node in &mut parser.items[..count] {
            if is_mpack_temp_buffer_kind(node.token.kind) {
                crate::allocation::xfree(node.data[1].pointer);
                node.data[1].pointer = ptr::null_mut();
            }
        }
    }
}
/// # Safety
/// Completed node owns its temporary arrays and bytes.
pub unsafe extern "C" fn reovim_mpack_exit(_parser: *mut Parser, node: *mut Node) {
    // SAFETY: `node` is a completed parser node whose `data[0]` points to the target `Value` and `data[1]` owns its temporary buffer.
    unsafe {
        let result = (*node).data[0].pointer.cast::<Value>();
        let token = (*node).token;
        match MpackTokenKind::from_raw(token.kind) {
            Some(MpackTokenKind::Str | MpackTokenKind::Bin) => {
                *result = reovim_decode_string(
                    (*node).data[1].pointer.cast(),
                    token.length as usize,
                    false,
                    true,
                );
                (*node).data[1].pointer = ptr::null_mut();
            }
            Some(MpackTokenKind::Ext) => {
                let raw_buf = (*node).data[1].pointer;
                (*node).data[1].pointer = ptr::null_mut();
                let list = reovim_tv_list_alloc(2);
                (*list).refs += 1;
                reovim_tv_list_append_number(list, i64::from(token.data.extension));
                let bytes = reovim_tv_list_alloc(-3);
                reovim_tv_list_append_list(list, bytes);
                reovim_decode_special(
                    result,
                    MP_EXT,
                    Value {
                        kind: LIST,
                        lock: 0,
                        data: Payload { list },
                    },
                );
                crate::upcalls_l4_eval::reovim_upcall_l4e_p_encode_list_write(
                    bytes.cast(),
                    raw_buf.cast(),
                    token.length as usize,
                );
                crate::allocation::xfree(raw_buf);
            }
            Some(MpackTokenKind::Map) => {
                let raw_buf = (*node).data[1].pointer;
                (*node).data[1].pointer = ptr::null_mut();
                let count = token.length as usize;
                let entries = if count == 0 {
                    &[][..]
                } else {
                    core::slice::from_raw_parts(raw_buf.cast::<Value>(), count * 2)
                };
                let pairs = entries.as_chunks::<2>().0;
                let mut generic = pairs.iter().any(|[key, _]| {
                    let first_byte = if key.kind == STRING && !key.data.string.is_null() {
                        Some(*key.data.string)
                    } else {
                        None
                    };
                    !is_valid_dict_key_str(key.kind, first_byte)
                });
                if !generic {
                    let dict = reovim_tv_dict_alloc();
                    (*dict).refs += 1;
                    *result = Value {
                        kind: DICT,
                        lock: 0,
                        data: Payload { dict },
                    };
                    for [key_tv, val_tv] in pairs {
                        let key = key_tv.data.string;
                        // Native xmallocz left item flags uninitialized. The regular item allocator
                        // initializes DI_FLAGS_ALLOC, preventing Rust from reading undefined flags.
                        let item = reovim_tv_dict_item_alloc_len(key, garray::string_len(key));
                        (*item).value.kind = UNKNOWN;
                        if reovim_tv_dict_add(dict, item) == 0 {
                            let table = ptr::addr_of_mut!((*dict).table);
                            let mut remaining = (*table).used;
                            let mut slot = (*table).array;
                            while remaining != 0 {
                                let key = (*slot).key;
                                if !key.is_null() && key != crate::value::host::removed() {
                                    remaining -= 1;
                                    let entry = key
                                        .byte_sub(offset_of!(DictItem, key))
                                        .cast_mut()
                                        .cast::<DictItem>();
                                    (*entry).value.kind = SPECIAL;
                                    (*entry).value.data.small = 0;
                                }
                                slot = slot.add(1);
                            }
                            crate::value::typval_retired::entry_tv_clear(result);
                            crate::allocation::xfree(item.cast());
                            generic = true;
                            break;
                        }
                        (*item).value = *val_tv;
                    }
                    if !generic {
                        for [key_tv, _] in pairs {
                            crate::allocation::xfree(key_tv.data.string.cast());
                        }
                    }
                }
                if generic {
                    let list = reovim_decode_map(result, count as isize);
                    for [key_tv, val_tv] in pairs {
                        let kv = reovim_tv_list_alloc(2);
                        reovim_tv_list_append_list(list, kv);
                        reovim_tv_list_append_owned_tv(kv, *key_tv);
                        reovim_tv_list_append_owned_tv(kv, *val_tv);
                    }
                }
                crate::allocation::xfree(raw_buf);
            }
            _ => {}
        }
    }
}
/// # Safety
/// Native parser retains input cursor and root typval storage across partial calls.
pub unsafe extern "C" fn reovim_mpack_parse(
    parser: *mut Parser,
    data: *mut *const u8,
    size: *mut usize,
) -> i32 {
    // SAFETY: `Parser` and `Node` match `crate::mpack`'s `#[repr(C)]` parser/node layouts, and `data`/`size` satisfy `mpack::parse`.
    unsafe {
        crate::mpack::parse(
            parser.cast(),
            data,
            size,
            core::mem::transmute::<unsafe extern "C" fn(*mut Parser, *mut Node), crate::mpack::Walk>(
                reovim_mpack_enter,
            ),
            core::mem::transmute::<unsafe extern "C" fn(*mut Parser, *mut Node), crate::mpack::Walk>(
                reovim_mpack_exit,
            ),
        )
    }
}
/// # Safety
/// Cursor, remaining byte count and result follow unpack_typval's Native contract.
pub unsafe extern "C" fn reovim_mpack_unpack(
    data: *mut *const u8,
    size: *mut usize,
    result: *mut Value,
) -> i32 {
    // SAFETY: `result` is writable, `parser` is initialized by `Parser::default()` and `parser_init`, and `data`/`size` describe readable input.
    unsafe {
        (*result).kind = UNKNOWN;
        let mut parser = Parser::default();
        crate::mpack::parser_init((&raw mut parser).cast(), 0);
        parser.data.pointer = result.cast();
        let status = reovim_mpack_parse(&mut parser, data, size);
        if status != 0 {
            reovim_mpack_error_free(&mut parser);
            crate::value::typval_retired::entry_tv_clear(result);
        }
        status
    }
}
crate::foundations::layout!(
    reovim_msgpack_layout,
    Parts { low, high },
    TokenData {
        parts,
        chunk,
        extension
    },
    Token { kind, length, data },
    NodeData {
        pointer,
        unsigned,
        signed,
        float
    },
    Node {
        token,
        position,
        key,
        data
    },
    TokenBuffer {
        pending,
        token,
        position,
        length,
        passthrough
    },
    Parser {
        data,
        size,
        capacity,
        status,
        exiting,
        tokens,
        items
    }
);

pub unsafe fn unpack_typval(data: *mut *const u8, size: *mut usize, result: *mut Value) -> i32 {
    // SAFETY: Caller guarantees `data`, `size`, and `result` satisfy `reovim_mpack_unpack`'s contract.
    unsafe { reovim_mpack_unpack(data, size, result) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mpack_temp_buffer_kind_matches_map_str_bin_ext() {
        assert!(!is_mpack_temp_buffer_kind(7));
        assert!(is_mpack_temp_buffer_kind(8));
        assert!(is_mpack_temp_buffer_kind(9));
        assert!(is_mpack_temp_buffer_kind(10));
        assert!(is_mpack_temp_buffer_kind(11));
        assert!(!is_mpack_temp_buffer_kind(12));
    }

    #[test]
    fn mpack_map_slot_index_and_buffer_bytes_match_key_value_pairs() {
        assert_eq!(mpack_map_slot_index(0, 0), 0);
        assert_eq!(mpack_map_slot_index(0, 1), 1);
        assert_eq!(mpack_map_slot_index(3, 0), 6);
        assert_eq!(mpack_map_slot_index(3, 1), 7);
        assert_eq!(mpack_map_buffer_bytes(4), 8 * core::mem::size_of::<Value>());
    }

    #[test]
    fn is_valid_dict_key_str_rejects_non_string_null_and_empty_keys() {
        assert!(is_valid_dict_key_str(STRING, Some(b'a')));
        assert!(!is_valid_dict_key_str(STRING, Some(0)));
        assert!(!is_valid_dict_key_str(STRING, None));
        assert!(!is_valid_dict_key_str(NUMBER, Some(b'a')));
    }

    #[test]
    fn mpack_token_kind_and_parser_default_are_consistent() {
        assert_eq!(MpackTokenKind::from_raw(0), None);
        assert_eq!(MpackTokenKind::from_raw(1), Some(MpackTokenKind::Nil));
        assert_eq!(MpackTokenKind::from_raw(7), Some(MpackTokenKind::Array));
        assert_eq!(MpackTokenKind::from_raw(8), Some(MpackTokenKind::Map));
        assert_eq!(MpackTokenKind::from_raw(11), Some(MpackTokenKind::Ext));
        assert_eq!(MpackTokenKind::from_raw(12), None);
        assert!(MpackTokenKind::Map.is_temp_buffer());
        assert!(MpackTokenKind::Ext.is_temp_buffer());
        assert!(!MpackTokenKind::Array.is_temp_buffer());

        let parser = Parser::default();
        assert_eq!(parser.size, 0);
        assert_eq!(parser.capacity, 0);
        assert_eq!(parser.status, 0);
        assert_eq!(parser.items.len(), 33);
    }
}
