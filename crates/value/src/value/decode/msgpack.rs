//! MessagePack token assembly uses Native traversal with Rust value ownership.
use super::*;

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

fn allocate_zero_end(size: usize) -> *mut u8 {
    // SAFETY: `xmalloc` returns a valid allocation of `size + 1` bytes; zeroing the trailing sentinel is in bounds.
    unsafe {
        let bytes = crate::allocation::xmalloc(size + 1).cast::<u8>();
        core::slice::from_raw_parts_mut(bytes, size + 1)[size] = 0;
        bytes
    }
}

fn mpack_enter(
    kind: Option<MpackTokenKind>,
    length: u32,
    mpack_token: crate::mpack::Token,
    result: Option<&mut Value>,
    chunk_dst: Option<&mut [u8]>,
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
                    data1 = allocate_zero_end(length as usize).cast();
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
                dst[..src.len()].copy_from_slice(src);
            }
            ptr::null_mut()
        }
    };
    (result_ptr, data1)
}

/// # Safety
/// Node has the Native sentinel parent and writable token data slots.
pub unsafe extern "C" fn reovim_mpack_enter(parser: *mut Parser, node: *mut Node) {
    // SAFETY: `parser` holds the root `Value` pointer in `data.pointer`, `node` has a valid sentinel/parent slot at `node.sub(1)`, and `Token` matches `crate::mpack::Token`.
    let (node, result, chunk_dst, chunk_src, mpack_token) = unsafe {
        let root = (*parser).data.pointer.cast::<Value>();
        let candidate = node.sub(1);
        let parent = if (*candidate).position == usize::MAX {
            None
        } else {
            Some(&mut *candidate)
        };
        let node = &mut *node;
        let mut result: Option<&mut Value> = None;
        let mut chunk_dst: Option<&mut [u8]> = None;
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
                    let slot = mpack_map_slot_index(parent.position, parent.key);
                    let slots = &mut *parent.data[1].pointer.cast::<Vec<Value>>();
                    result = slots.get_mut(slot);
                }
                Some(MpackTokenKind::Str | MpackTokenKind::Bin | MpackTokenKind::Ext) => {
                    assert_eq!(
                        MpackTokenKind::from_raw(node.token.kind),
                        Some(MpackTokenKind::Chunk)
                    );
                    let total = parent.token.length as usize;
                    let buf =
                        core::slice::from_raw_parts_mut(parent.data[1].pointer.cast::<u8>(), total);
                    chunk_dst = buf.get_mut(parent.position..);
                    let len = node.token.length as usize;
                    chunk_src = Some(if len == 0 {
                        &[]
                    } else {
                        core::slice::from_raw_parts(node.token.data.chunk, len)
                    });
                }
                _ => std::process::abort(),
            },
        }
        node.data[1].pointer = ptr::null_mut();
        // `Token` and `crate::mpack::Token` have identical `#[repr(C)]` layouts.
        let mpack_token = core::mem::transmute::<Token, crate::mpack::Token>(node.token);
        (node, result, chunk_dst, chunk_src, mpack_token)
    };
    let (result_ptr, data1) = mpack_enter(
        MpackTokenKind::from_raw(node.token.kind),
        node.token.length,
        mpack_token,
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
    // SAFETY: `parser` is valid and `items[..size]` are initialized parser stack nodes.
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
                Some(kind) if kind.is_temp_buffer() => {
                    crate::allocation::xfree(node.data[1].pointer);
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

fn mpack_exit_bytes(result: &mut Value, raw_buf: *mut u8, bytes_slice: &[u8]) {
    *result = decode_allocated_bytes(raw_buf, Some(bytes_slice), false);
}

fn mpack_exit_ext(result: &mut Value, ext_type: i32, raw_buf: *mut c_void, length: usize) {
    let mut pending_buf = Some(raw_buf);
    decode_special_list_with(result, MP_EXT, 2, |list| {
        list.append_number(i64::from(ext_type));
        let bytes = list.append_new_list(-3);
        if let Some(buf) = pending_buf.take() {
            finish_ext_bytes(bytes, buf, length);
        }
    });
    if let Some(buf) = pending_buf {
        finish_ext_bytes(None, buf, length);
    }
}

fn finish_ext_bytes(bytes: Option<&mut List>, raw_buf: *mut c_void, length: usize) {
    if raw_buf.is_null() {
        return;
    }
    // SAFETY: `raw_buf` was allocated by `allocate_zero_end` for `length` bytes, and `bytes` (when `Some`) is a freshly allocated `List`.
    unsafe {
        if let Some(list) = bytes {
            crate::upcalls_l4_eval::reovim_upcall_l4e_p_encode_list_write(
                ptr::from_mut(list).cast(),
                raw_buf.cast(),
                length,
            );
        }
        crate::allocation::xfree(raw_buf);
    }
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
    // SAFETY: `node` is a completed parser node whose `data[0]` points to the target `Value` and `data[1]` owns its temporary buffer.
    let (kind, length, ext_type, result, raw_buf, bytes_slice, map_entries) = unsafe {
        let node = &mut *node;
        let result = node.data[0].pointer.cast::<Value>().as_mut();
        let token = node.token;
        let kind = MpackTokenKind::from_raw(token.kind);
        let length = token.length as usize;
        let raw_buf = if kind.is_some_and(MpackTokenKind::is_temp_buffer) {
            let p = node.data[1].pointer;
            node.data[1].pointer = ptr::null_mut();
            p
        } else {
            ptr::null_mut()
        };
        let ext_type = if kind == Some(MpackTokenKind::Ext) {
            token.data.extension
        } else {
            0
        };
        let bytes_slice = if matches!(kind, Some(MpackTokenKind::Str | MpackTokenKind::Bin))
            && !raw_buf.is_null()
            && length > 0
        {
            Some(core::slice::from_raw_parts(raw_buf.cast::<u8>(), length))
        } else if matches!(kind, Some(MpackTokenKind::Str | MpackTokenKind::Bin)) {
            Some(&[][..])
        } else {
            None
        };
        let map_entries = if kind == Some(MpackTokenKind::Map) && !raw_buf.is_null() {
            Some(Box::from_raw(raw_buf.cast::<Vec<Value>>()))
        } else {
            None
        };
        (
            kind,
            length,
            ext_type,
            result,
            raw_buf,
            bytes_slice,
            map_entries,
        )
    };
    let Some(result) = result else {
        return;
    };
    match kind {
        Some(MpackTokenKind::Str | MpackTokenKind::Bin) => {
            mpack_exit_bytes(result, raw_buf.cast(), bytes_slice.unwrap_or(&[]));
        }
        Some(MpackTokenKind::Ext) => {
            mpack_exit_ext(result, ext_type, raw_buf, length);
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
        *result = Value::unknown();
        let mut parser = Parser::default();
        crate::mpack::parser_init((&raw mut parser).cast(), 0);
        parser.data.pointer = result.cast();
        let status = reovim_mpack_parse(&mut parser, data, size);
        if status != 0 {
            reovim_mpack_error_free(&mut parser);
            (*result).clear();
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
