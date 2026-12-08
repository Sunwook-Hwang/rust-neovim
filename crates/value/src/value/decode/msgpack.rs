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

enum ParseFrame {
    Array {
        list: Option<&'static mut List>,
        remaining: u32,
    },
    Map {
        entries: Vec<Value>,
        remaining: usize,
    },
    Bytes {
        kind: MpackTokenKind,
        ext_type: i32,
        buf: Vec<u8>,
        remaining: u32,
    },
}

#[derive(Default)]
struct MpackStreamState {
    frames: Vec<ParseFrame>,
}

impl Drop for MpackStreamState {
    fn drop(&mut self) {
        while let Some(frame) = self.frames.pop() {
            match frame {
                ParseFrame::Array {
                    list: Some(list), ..
                } => {
                    Value {
                        kind: LIST,
                        lock: 0,
                        data: Payload { list },
                    }
                    .clear();
                }
                ParseFrame::Map { mut entries, .. } => {
                    for val in &mut entries {
                        val.clear();
                    }
                }
                ParseFrame::Array { list: None, .. } | ParseFrame::Bytes { .. } => {}
            }
        }
    }
}

fn deliver_value(frames: &mut [ParseFrame], root: &mut Value, value: Value) {
    match frames.last_mut() {
        None => *root = value,
        Some(ParseFrame::Array { list, remaining }) => {
            if let Some(list) = list.as_deref_mut() {
                list.append_owned(value);
            } else {
                let mut discarded = value;
                discarded.clear();
            }
            *remaining -= 1;
        }
        Some(ParseFrame::Map { entries, remaining }) => {
            entries.push(value);
            *remaining -= 1;
        }
        Some(ParseFrame::Bytes { .. }) => unreachable!("bytes frame only accepts chunks"),
    }
}

fn finish_completed_frames(frames: &mut Vec<ParseFrame>, root: &mut Value) {
    while let Some(last) = frames.last() {
        let done = match last {
            ParseFrame::Array { remaining, .. } => *remaining == 0,
            ParseFrame::Map { remaining, .. } => *remaining == 0,
            ParseFrame::Bytes { remaining, .. } => *remaining == 0,
        };
        if !done {
            break;
        }
        let value = match frames.pop().unwrap() {
            ParseFrame::Array { list, .. } => match list {
                Some(list) => Value {
                    kind: LIST,
                    lock: 0,
                    data: Payload { list },
                },
                None => Value::unknown(),
            },
            ParseFrame::Map { mut entries, .. } => {
                let mut value = Value::unknown();
                mpack_exit_map(&mut value, &mut entries);
                value
            }
            ParseFrame::Bytes {
                kind,
                ext_type,
                buf,
                ..
            } => match kind {
                MpackTokenKind::Str | MpackTokenKind::Bin => decode_bytes(Some(&buf), false),
                MpackTokenKind::Ext => {
                    let mut value = Value::unknown();
                    mpack_exit_ext(&mut value, ext_type, &buf);
                    value
                }
                _ => Value::unknown(),
            },
        };
        deliver_value(frames, root, value);
    }
}

fn mpack_scalar_or_empty_value(kind: MpackTokenKind, tok: Token) -> Value {
    match kind {
        MpackTokenKind::Nil => Value::from_scalar(ScalarSnapshot::Special(0), 0),
        MpackTokenKind::Boolean => Value::from_scalar(
            ScalarSnapshot::Bool(i32::from(crate::mpack::unpack_boolean(tok))),
            0,
        ),
        MpackTokenKind::Uint => {
            let mut v = Value::unknown();
            json::decode_positive(&mut v, crate::mpack::unpack_uint(tok));
            v
        }
        MpackTokenKind::Sint => {
            Value::from_scalar(ScalarSnapshot::Number(crate::mpack::unpack_sint(tok)), 0)
        }
        MpackTokenKind::Float => Value::from_scalar(
            ScalarSnapshot::Float(crate::mpack::unpack_float_fast(tok)),
            0,
        ),
        MpackTokenKind::Array => match List::alloc_new(0) {
            Some(list) => {
                list.refs += 1;
                Value {
                    kind: LIST,
                    lock: 0,
                    data: Payload { list },
                }
            }
            None => Value::unknown(),
        },
        MpackTokenKind::Map => {
            let mut v = Value::unknown();
            mpack_exit_map(&mut v, &mut []);
            v
        }
        MpackTokenKind::Str | MpackTokenKind::Bin => decode_bytes(Some(&[]), false),
        MpackTokenKind::Ext => {
            let mut v = Value::unknown();
            mpack_exit_ext(&mut v, crate::mpack::token_ext_type(tok), &[]);
            v
        }
        MpackTokenKind::Chunk => unreachable!("chunk tokens must be handled on active bytes frame"),
    }
}

fn mpack_parse_slice(
    tokbuf: &mut TokenBuffer,
    capacity: u32,
    parser_status: i32,
    state: &mut MpackStreamState,
    root: &mut Value,
    input: &mut &[u8],
) -> i32 {
    if parser_status == crate::mpack::MPACK_EXCEPTION {
        return crate::mpack::MPACK_EXCEPTION;
    }
    let max_depth = if capacity != 0 {
        capacity as usize
    } else {
        crate::mpack::MPACK_MAX_OBJECT_DEPTH as usize
    };
    let mut status = crate::mpack::MPACK_EOF;
    while !input.is_empty() && status != crate::mpack::MPACK_OK {
        let saved_input = *input;
        let (st, n, tok) = crate::mpack::read_slice(tokbuf, input);
        *input = &input[n..];
        status = st;
        if status == crate::mpack::MPACK_EOF {
            continue;
        }
        if status == crate::mpack::MPACK_ERROR {
            *input = saved_input;
            break;
        }
        if state.frames.len() >= max_depth {
            *input = saved_input;
            status = crate::mpack::MPACK_NOMEM;
            break;
        }
        let Some(kind) = MpackTokenKind::from_raw(tok.kind) else {
            *input = saved_input;
            status = crate::mpack::MPACK_ERROR;
            break;
        };
        match kind {
            MpackTokenKind::Chunk => {
                let chunk = &saved_input[..n];
                let Some(ParseFrame::Bytes { buf, remaining, .. }) = state.frames.last_mut() else {
                    std::process::abort();
                };
                buf.extend_from_slice(chunk);
                *remaining -= tok.length;
                finish_completed_frames(&mut state.frames, root);
            }
            MpackTokenKind::Array if tok.length > 0 => {
                let mut list = List::alloc_new(tok.length as isize);
                if let Some(l) = list.as_mut() {
                    l.refs += 1;
                }
                state.frames.push(ParseFrame::Array {
                    list,
                    remaining: tok.length,
                });
            }
            MpackTokenKind::Map if tok.length > 0 => {
                let total = (tok.length as usize).saturating_mul(2);
                state.frames.push(ParseFrame::Map {
                    entries: Vec::with_capacity(total.min(256)),
                    remaining: total,
                });
            }
            MpackTokenKind::Str | MpackTokenKind::Bin | MpackTokenKind::Ext if tok.length > 0 => {
                let ext_type = if kind == MpackTokenKind::Ext {
                    crate::mpack::token_ext_type(tok)
                } else {
                    0
                };
                state.frames.push(ParseFrame::Bytes {
                    kind,
                    ext_type,
                    buf: Vec::with_capacity((tok.length as usize).min(4096)),
                    remaining: tok.length,
                });
            }
            _ => {
                let value = mpack_scalar_or_empty_value(kind, tok);
                deliver_value(&mut state.frames, root, value);
                finish_completed_frames(&mut state.frames, root);
            }
        }
        status = if state.frames.is_empty() {
            crate::mpack::MPACK_OK
        } else {
            crate::mpack::MPACK_EOF
        };
    }
    status
}

fn mpack_unpack_slice(input: &mut &[u8], result: &mut Value) -> i32 {
    *result = Value::unknown();
    let mut tokbuf = TokenBuffer::default();
    let mut state = MpackStreamState::default();
    let status = mpack_parse_slice(
        &mut tokbuf,
        crate::mpack::MPACK_MAX_OBJECT_DEPTH,
        0,
        &mut state,
        result,
        input,
    );
    if status != crate::mpack::MPACK_OK {
        result.clear();
    }
    status
}

/// # Safety
/// Active Native parser nodes contain an initialized stashed `MpackStreamState` pointer (or null).
pub unsafe extern "C" fn reovim_mpack_error_free(parser: *mut Parser) {
    // SAFETY: `parser` is valid (or null) and `items[0].data[0].pointer`, if non-null, owns a `Box<MpackStreamState>`.
    let state = unsafe {
        let Some(parser) = parser.as_mut() else {
            return;
        };
        let raw_state = parser.items[0].data[0].pointer;
        parser.items[0].data[0].pointer = ptr::null_mut();
        parser.size = 0;
        if raw_state.is_null() {
            None
        } else {
            Some(Box::from_raw(raw_state.cast::<MpackStreamState>()))
        }
    };
    drop(state);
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
/// Native parser retains input cursor and root typval storage across partial calls.
pub unsafe extern "C" fn reovim_mpack_parse(
    parser: *mut Parser,
    data: *mut *const u8,
    size: *mut usize,
) -> i32 {
    // SAFETY: Caller guarantees `parser`, `data`, `size`, `*data` (for `*size` bytes),
    // `parser.data.pointer` (`*mut Value`), and any stashed `MpackStreamState` pointer are valid.
    let (parser, data_ptr, size_ref, mut input, root, mut state) = unsafe {
        let Some(parser) = parser.as_mut() else {
            return crate::mpack::MPACK_ERROR;
        };
        let (Some(data_ptr), Some(size_ref)) = (data.as_mut(), size.as_mut()) else {
            return crate::mpack::MPACK_ERROR;
        };
        let input = if (*data_ptr).is_null() || *size_ref == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(*data_ptr, *size_ref)
        };
        let Some(root) = parser.data.pointer.cast::<Value>().as_mut() else {
            return crate::mpack::MPACK_ERROR;
        };
        let raw_state = parser.items[0].data[0].pointer;
        parser.items[0].data[0].pointer = ptr::null_mut();
        let state = if raw_state.is_null() {
            Box::<MpackStreamState>::default()
        } else {
            Box::from_raw(raw_state.cast::<MpackStreamState>())
        };
        (parser, data_ptr, size_ref, input, root, state)
    };
    let orig_len = input.len();
    let status = mpack_parse_slice(
        &mut parser.tokbuf,
        parser.capacity,
        parser.status,
        &mut state,
        root,
        &mut input,
    );
    let consumed = orig_len - input.len();
    if consumed != 0 {
        *data_ptr = input.as_ptr();
        *size_ref = input.len();
    }
    if status == crate::mpack::MPACK_EOF && !state.frames.is_empty() {
        parser.size = state.frames.len() as u32;
        parser.items[0].data[0].pointer = Box::into_raw(state).cast();
    } else {
        parser.size = 0;
    }
    status
}
/// # Safety
/// Cursor, remaining byte count and result follow unpack_typval's Native contract.
pub unsafe extern "C" fn reovim_mpack_unpack(
    data: *mut *const u8,
    size: *mut usize,
    result: *mut Value,
) -> i32 {
    // SAFETY: `data`, `size`, `*data` (for `*size` bytes), and `result` follow `unpack_typval`'s contract.
    let (data_ptr, size_ref, mut input, out) = unsafe {
        let (Some(data_ptr), Some(size_ref), Some(out)) =
            (data.as_mut(), size.as_mut(), result.as_mut())
        else {
            return crate::mpack::MPACK_ERROR;
        };
        let input = if (*data_ptr).is_null() || *size_ref == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(*data_ptr, *size_ref)
        };
        (data_ptr, size_ref, input, out)
    };
    let orig_len = input.len();
    let status = mpack_unpack_slice(&mut input, out);
    let consumed = orig_len - input.len();
    if consumed != 0 {
        *data_ptr = input.as_ptr();
        *size_ref = input.len();
    }
    status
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

    #[test]
    fn mpack_unpack_slice_decodes_scalars_and_tracks_cursor() {
        let mut input: &[u8] = &[
            0xc0, 0xc3, 0xc2, 0x2a, 0xd0, 0xd6, 0xcb, 0x3f, 0xf8, 0, 0, 0, 0, 0, 0,
        ];
        let mut out = Value::unknown();

        assert_eq!(
            mpack_unpack_slice(&mut input, &mut out),
            crate::mpack::MPACK_OK
        );
        assert_eq!(
            ValueRef::from_value(&out).scalar_snapshot(),
            Some(ScalarSnapshot::Special(0))
        );

        assert_eq!(
            mpack_unpack_slice(&mut input, &mut out),
            crate::mpack::MPACK_OK
        );
        assert_eq!(
            ValueRef::from_value(&out).scalar_snapshot(),
            Some(ScalarSnapshot::Bool(1))
        );

        assert_eq!(
            mpack_unpack_slice(&mut input, &mut out),
            crate::mpack::MPACK_OK
        );
        assert_eq!(
            ValueRef::from_value(&out).scalar_snapshot(),
            Some(ScalarSnapshot::Bool(0))
        );

        assert_eq!(
            mpack_unpack_slice(&mut input, &mut out),
            crate::mpack::MPACK_OK
        );
        assert_eq!(
            ValueRef::from_value(&out).scalar_snapshot(),
            Some(ScalarSnapshot::Number(42))
        );

        assert_eq!(
            mpack_unpack_slice(&mut input, &mut out),
            crate::mpack::MPACK_OK
        );
        assert_eq!(
            ValueRef::from_value(&out).scalar_snapshot(),
            Some(ScalarSnapshot::Number(-42))
        );

        assert_eq!(
            mpack_unpack_slice(&mut input, &mut out),
            crate::mpack::MPACK_OK
        );
        assert_eq!(
            ValueRef::from_value(&out).scalar_snapshot(),
            Some(ScalarSnapshot::Float(1.5))
        );
        assert!(input.is_empty());

        let mut invalid: &[u8] = &[0xc1, 0x01];
        assert_eq!(
            mpack_unpack_slice(&mut invalid, &mut out),
            crate::mpack::MPACK_ERROR
        );
        assert_eq!(invalid, &[0xc1, 0x01]);
    }

    #[test]
    fn mpack_parse_slice_streams_partial_tokens_and_enforces_depth_limit() {
        let mut tokbuf = TokenBuffer::default();
        let mut state = MpackStreamState::default();
        let mut root = Value::unknown();

        let mut c1: &[u8] = &[0xd1];
        assert_eq!(
            mpack_parse_slice(&mut tokbuf, 32, 0, &mut state, &mut root, &mut c1),
            crate::mpack::MPACK_EOF
        );
        assert!(c1.is_empty());

        let mut c2: &[u8] = &[0xff];
        assert_eq!(
            mpack_parse_slice(&mut tokbuf, 32, 0, &mut state, &mut root, &mut c2),
            crate::mpack::MPACK_EOF
        );
        assert!(c2.is_empty());

        let mut c3: &[u8] = &[0xd6, 0x07];
        assert_eq!(
            mpack_parse_slice(&mut tokbuf, 32, 0, &mut state, &mut root, &mut c3),
            crate::mpack::MPACK_OK
        );
        assert_eq!(c3, &[0x07]);
        assert_eq!(
            ValueRef::from_value(&root).scalar_snapshot(),
            Some(ScalarSnapshot::Number(-42))
        );

        state.frames.push(ParseFrame::Array {
            list: None,
            remaining: 1,
        });
        let mut over_depth: &[u8] = &[0x01];
        assert_eq!(
            mpack_parse_slice(&mut tokbuf, 1, 0, &mut state, &mut root, &mut over_depth),
            crate::mpack::MPACK_NOMEM
        );
        assert_eq!(over_depth, &[0x01]);
    }
}
