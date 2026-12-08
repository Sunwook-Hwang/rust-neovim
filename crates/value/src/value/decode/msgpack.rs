//! MessagePack token assembly uses Native traversal with Rust value ownership.
use super::*;

pub use crate::mpack::{
    Node, NodeData, Parser, Token, TokenData, UnpackerReader as TokenBuffer, Value as Parts,
};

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
    Bin,
    Str,
    Ext,
}

impl MpackTokenKind {
    #[inline]
    fn from_raw(kind: i32) -> Option<Self> {
        match kind {
            crate::mpack::MPACK_TOKEN_NIL => Some(Self::Nil),
            crate::mpack::MPACK_TOKEN_BOOLEAN => Some(Self::Boolean),
            crate::mpack::MPACK_TOKEN_UINT => Some(Self::Uint),
            crate::mpack::MPACK_TOKEN_SINT => Some(Self::Sint),
            crate::mpack::MPACK_TOKEN_FLOAT => Some(Self::Float),
            crate::mpack::MPACK_TOKEN_CHUNK => Some(Self::Chunk),
            crate::mpack::MPACK_TOKEN_ARRAY => Some(Self::Array),
            crate::mpack::MPACK_TOKEN_MAP => Some(Self::Map),
            crate::mpack::MPACK_TOKEN_BIN => Some(Self::Bin),
            crate::mpack::MPACK_TOKEN_STR => Some(Self::Str),
            crate::mpack::MPACK_TOKEN_EXT => Some(Self::Ext),
            _ => None,
        }
    }

    #[inline]
    fn is_temp_buffer(self) -> bool {
        matches!(self, Self::Map | Self::Str | Self::Bin | Self::Ext)
    }
}

#[inline]
fn empty_parser() -> Parser {
    Parser {
        data: NodeData::default(),
        size: 0,
        capacity: 0,
        status: 0,
        exiting: 0,
        tokbuf: TokenBuffer::default(),
        items: [Node::default(); crate::mpack::MPACK_MAX_OBJECT_DEPTH as usize + 1],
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

fn mpack_enter(
    kind: Option<MpackTokenKind>,
    length: u32,
    mpack_token: crate::mpack::Token,
    result: Option<&mut Value>,
    chunk_dst: Option<&mut Vec<u8>>,
    chunk_src: Option<&[u8]>,
) -> (*mut c_void, *mut c_void) {
    let mut data1 = ptr::null_mut();
    let result_ptr = match result {
        Some(out) => {
            match kind {
                Some(MpackTokenKind::Nil) => {
                    *out = Value::from_scalar(ScalarSnapshot::Special(0), 0);
                }
                Some(MpackTokenKind::Boolean) => {
                    *out = Value::from_scalar(
                        ScalarSnapshot::Bool(i32::from(crate::mpack::unpack_boolean(mpack_token))),
                        0,
                    );
                }
                Some(MpackTokenKind::Uint) => {
                    json::decode_positive(out, crate::mpack::unpack_uint(mpack_token));
                }
                Some(MpackTokenKind::Sint) => {
                    *out = Value::from_scalar(
                        ScalarSnapshot::Number(crate::mpack::unpack_sint(mpack_token)),
                        0,
                    );
                }
                Some(MpackTokenKind::Float) => {
                    *out = Value::from_scalar(
                        ScalarSnapshot::Float(crate::mpack::unpack_float_fast(mpack_token)),
                        0,
                    );
                }
                Some(MpackTokenKind::Str | MpackTokenKind::Bin | MpackTokenKind::Ext) => {
                    data1 =
                        Box::into_raw(Box::new(Vec::<u8>::with_capacity(length as usize))).cast();
                }
                Some(MpackTokenKind::Array) => {
                    if let Some(mut list) = ValueMut::from_value(out).alloc_list(length as isize) {
                        data1 = list.as_ptr().cast();
                    }
                }
                Some(MpackTokenKind::Map) => {
                    data1 =
                        Box::into_raw(Box::new(vec![Value::unknown(); length as usize * 2])).cast();
                }
                Some(MpackTokenKind::Chunk) | None => {}
            }
            ptr::from_mut(out).cast()
        }
        None => {
            if kind == Some(MpackTokenKind::Chunk)
                && let (Some(dst), Some(src)) = (chunk_dst, chunk_src)
            {
                dst.extend_from_slice(src);
            }
            ptr::null_mut()
        }
    };
    (result_ptr, data1)
}

/// # Safety
/// Node has the Native sentinel parent and writable token data slots.
pub unsafe extern "C" fn reovim_mpack_enter(parser: *mut Parser, node: *mut Node) {
    // SAFETY: `parser` holds the root `Value` pointer in `data.pointer`, and `node` has a valid sentinel/parent slot at `node.sub(1)`.
    let (node, result, chunk_dst, chunk_src) = unsafe {
        let root = (*parser).data.pointer.cast::<Value>();
        let candidate = node.sub(1);
        let parent = if (*candidate).position == usize::MAX {
            None
        } else {
            Some(&mut *candidate)
        };
        let node = &mut *node;
        let mut result: Option<&mut Value> = None;
        let mut chunk_dst: Option<&mut Vec<u8>> = None;
        let mut chunk_src: Option<&[u8]> = None;
        match parent {
            None => result = root.as_mut(),
            Some(parent) => match MpackTokenKind::from_raw(parent.token.kind) {
                Some(MpackTokenKind::Array) => {
                    if let Some(list) = parent.data[1].pointer.cast::<List>().as_mut() {
                        result = Some(list.append_owned(Value::unknown()));
                    }
                }
                Some(MpackTokenKind::Map) => {
                    let slot = mpack_map_slot_index(parent.position, parent.key_visited);
                    let slots = &mut *parent.data[1].pointer.cast::<Vec<Value>>();
                    result = slots.get_mut(slot);
                }
                Some(MpackTokenKind::Str | MpackTokenKind::Bin | MpackTokenKind::Ext) => {
                    assert_eq!(
                        MpackTokenKind::from_raw(node.token.kind),
                        Some(MpackTokenKind::Chunk)
                    );
                    chunk_dst = parent.data[1].pointer.cast::<Vec<u8>>().as_mut();
                    let len = node.token.length as usize;
                    chunk_src = Some(if len == 0 {
                        &[]
                    } else {
                        core::slice::from_raw_parts(node.token.data.chunk_ptr, len)
                    });
                }
                _ => std::process::abort(),
            },
        }
        node.data[1].pointer = ptr::null_mut();
        (node, result, chunk_dst, chunk_src)
    };
    let (result_ptr, data1) = mpack_enter(
        MpackTokenKind::from_raw(node.token.kind),
        node.token.length,
        node.token,
        result,
        chunk_dst,
        chunk_src,
    );
    node.data[0].pointer = result_ptr;
    node.data[1].pointer = data1;
}

/// # Safety
/// Active Native parser nodes contain initialized temporary-storage pointers.
pub unsafe extern "C" fn reovim_mpack_error_free(parser: *mut Parser) {
    // SAFETY: `parser` is valid and `items[..size]` are initialized parser stack nodes owning `Box<Vec<_>>` buffers in `data[1].pointer`.
    unsafe {
        let parser = &mut *parser;
        let count = (parser.size as usize).min(parser.items.len());
        for node in &mut parser.items[..count] {
            match MpackTokenKind::from_raw(node.token.kind) {
                Some(MpackTokenKind::Map) if !node.data[1].pointer.is_null() => {
                    let mut entries = Box::from_raw(node.data[1].pointer.cast::<Vec<Value>>());
                    for val in &mut *entries {
                        val.clear();
                    }
                    node.data[1].pointer = ptr::null_mut();
                }
                Some(kind) if kind.is_temp_buffer() && !node.data[1].pointer.is_null() => {
                    drop(Box::from_raw(node.data[1].pointer.cast::<Vec<u8>>()));
                    node.data[1].pointer = ptr::null_mut();
                }
                _ => {}
            }
        }
    }
}

fn key_bytes_if_valid<'a>(key: &'a Value, numbuf: &'a mut [u8; 65]) -> Option<&'a [u8]> {
    if key.kind != STRING
        || ValueRef::from_value(key).scalar_snapshot()
            == Some(ScalarSnapshot::NullContainer(STRING))
    {
        return None;
    }
    let bytes = ValueRef::from_value(key).str_bytes(numbuf)?;
    (!bytes.is_empty()).then_some(bytes)
}

fn can_build_dict(pairs: &[[Value; 2]]) -> bool {
    let mut buf_a = [0u8; 65];
    if pairs.len() <= 16 {
        let mut buf_b = [0u8; 65];
        for (idx, [key, _]) in pairs.iter().enumerate() {
            let Some(k) = key_bytes_if_valid(key, &mut buf_a) else {
                return false;
            };
            for [prev, _] in &pairs[..idx] {
                if key_bytes_if_valid(prev, &mut buf_b) == Some(k) {
                    return false;
                }
            }
        }
        return true;
    }
    let mut seen = std::collections::HashSet::with_capacity(pairs.len());
    for [key, _] in pairs {
        let Some(k) = key_bytes_if_valid(key, &mut buf_a) else {
            return false;
        };
        if !seen.insert(k.to_vec()) {
            return false;
        }
    }
    true
}

fn decode_ext_line(line: &[u8]) -> std::borrow::Cow<'_, [u8]> {
    if line.contains(&0) {
        let mut decoded = line.to_vec();
        for b in &mut decoded {
            if *b == 0 {
                *b = b'\n';
            }
        }
        std::borrow::Cow::Owned(decoded)
    } else {
        std::borrow::Cow::Borrowed(line)
    }
}

fn append_ext_bytes(list: &mut List, bytes: &[u8]) {
    if bytes.is_empty() {
        return;
    }
    for line in bytes.split(|&b| b == b'\n') {
        if line.is_empty() {
            list.append_allocated_string(ptr::null_mut());
        } else {
            list.append_bytes(&decode_ext_line(line));
        }
    }
}

fn mpack_exit_ext(result: &mut Value, ext_type: i32, bytes: &[u8]) {
    decode_special_list_with(result, MP_EXT, 2, |list| {
        list.append_number(i64::from(ext_type));
        if let Some(ext_list) = list.append_new_list(-3) {
            append_ext_bytes(ext_list, bytes);
        }
    });
}

fn mpack_exit_map(result: &mut Value, entries: &mut [Value]) {
    let pairs = entries.as_chunks_mut::<2>().0;
    if can_build_dict(pairs) {
        *result = Value::unknown();
        if let Some(dict) = Dict::alloc_new(1) {
            let mut numbuf = [0u8; 65];
            for [key_tv, val_tv] in pairs {
                let key_bytes = ValueRef::from_value(key_tv)
                    .str_bytes(&mut numbuf)
                    .unwrap_or(&[]);
                dict.add_owned(key_bytes, *val_tv);
                if matches!(val_tv.kind, LIST | DICT) {
                    val_tv.clear();
                }
                key_tv.clear();
            }
            *result = Value {
                kind: DICT,
                lock: 0,
                data: Payload { dict },
            };
        }
        return;
    }
    let count = pairs.len();
    decode_special_list_with(result, MP_MAP, count as isize, |list| {
        for [key_tv, val_tv] in pairs {
            if let Some(kv) = list.append_new_list(2) {
                kv.append_owned(*key_tv);
                kv.append_owned(*val_tv);
            }
        }
    });
}

/// # Safety
/// Completed node owns its temporary arrays and bytes.
pub unsafe extern "C" fn reovim_mpack_exit(_parser: *mut Parser, node: *mut Node) {
    // SAFETY: `node` is a completed parser node whose `data[0]` points to the target `Value` and `data[1]` owns its `Box<Vec<_>>` buffer.
    let (kind, ext_type, result, bytes_buf, map_entries) = unsafe {
        let node = &mut *node;
        let result = node.data[0].pointer.cast::<Value>().as_mut();
        let token = node.token;
        let kind = MpackTokenKind::from_raw(token.kind);
        let raw_buf = if kind.is_some_and(MpackTokenKind::is_temp_buffer) {
            let p = node.data[1].pointer;
            node.data[1].pointer = ptr::null_mut();
            p
        } else {
            ptr::null_mut()
        };
        let ext_type = if kind == Some(MpackTokenKind::Ext) {
            crate::mpack::token_ext_type(token)
        } else {
            0
        };
        let bytes_buf = if matches!(
            kind,
            Some(MpackTokenKind::Str | MpackTokenKind::Bin | MpackTokenKind::Ext)
        ) && !raw_buf.is_null()
        {
            Some(Box::from_raw(raw_buf.cast::<Vec<u8>>()))
        } else {
            None
        };
        let map_entries = if kind == Some(MpackTokenKind::Map) && !raw_buf.is_null() {
            Some(Box::from_raw(raw_buf.cast::<Vec<Value>>()))
        } else {
            None
        };
        (kind, ext_type, result, bytes_buf, map_entries)
    };
    let Some(result) = result else {
        return;
    };
    match kind {
        Some(MpackTokenKind::Str | MpackTokenKind::Bin) => {
            let bytes = bytes_buf.as_deref().map_or(&[][..], Vec::as_slice);
            *result = decode_bytes(Some(bytes), false);
        }
        Some(MpackTokenKind::Ext) => {
            let bytes = bytes_buf.as_deref().map_or(&[][..], Vec::as_slice);
            mpack_exit_ext(result, ext_type, bytes);
        }
        Some(MpackTokenKind::Map) => {
            let mut entries = map_entries.unwrap_or_default();
            mpack_exit_map(result, &mut entries);
        }
        _ => {}
    }
}
/// # Safety
/// Native parser retains input cursor and root typval storage across partial calls.
pub unsafe extern "C" fn reovim_mpack_parse(
    parser: *mut Parser,
    data: *mut *const u8,
    size: *mut usize,
) -> i32 {
    // SAFETY: `parser`, `data`, and `size` satisfy `crate::mpack::parse`, and `reovim_mpack_enter`/`reovim_mpack_exit` match `crate::mpack::Walk`.
    unsafe { crate::mpack::parse(parser, data, size, reovim_mpack_enter, reovim_mpack_exit) }
}
/// # Safety
/// Cursor, remaining byte count and result follow unpack_typval's Native contract.
pub unsafe extern "C" fn reovim_mpack_unpack(
    data: *mut *const u8,
    size: *mut usize,
    result: *mut Value,
) -> i32 {
    // SAFETY: `result` is writable, `parser` is initialized by `parser_init`, and `data`/`size` describe readable input.
    unsafe {
        *result = Value::unknown();
        let mut parser = empty_parser();
        crate::mpack::parser_init(&raw mut parser, 0);
        parser.data.pointer = result.cast();
        let status = reovim_mpack_parse(&raw mut parser, data, size);
        if status != 0 {
            reovim_mpack_error_free(&raw mut parser);
            (*result).clear();
        }
        status
    }
}
crate::foundations::layout!(
    reovim_msgpack_layout,
    Parts { lo, hi },
    TokenData {
        value,
        chunk_ptr,
        ext_type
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
        key_visited,
        data
    },
    TokenBuffer {
        pending,
        pending_tok,
        ppos,
        plen,
        passthrough
    },
    Parser {
        data,
        size,
        capacity,
        status,
        exiting,
        tokbuf,
        items
    }
);

pub use reovim_mpack_unpack as unpack_typval;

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

        let parser = empty_parser();
        assert_eq!(parser.size, 0);
        assert_eq!(parser.capacity, 0);
        assert_eq!(parser.status, 0);
        assert_eq!(parser.items.len(), 33);
    }

    #[test]
    fn decode_ext_line_replaces_embedded_nuls_with_newlines() {
        assert_eq!(decode_ext_line(b"plain").as_ref(), b"plain");
        assert_eq!(decode_ext_line(b"a\0b\0c").as_ref(), b"a\nb\nc");
    }
}
