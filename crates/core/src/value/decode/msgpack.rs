//! MessagePack token assembly uses Native traversal with Rust value ownership.
use super::*;
use core::mem::{MaybeUninit, offset_of};
#[repr(C)]
#[derive(Clone, Copy)]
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
#[repr(C)]
#[derive(Clone, Copy)]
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
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Node {
    token: Token,
    position: usize,
    key: i32,
    data: [NodeData; 2],
}
#[repr(C)]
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
type Walk = unsafe extern "C" fn(*mut Parser, *mut Node);
unsafe extern "C" {
    fn mpack_unpack_boolean(token: Token) -> bool;
    fn mpack_unpack_sint(token: Token) -> i64;
    fn mpack_unpack_uint(token: Token) -> u64;
    fn mpack_unpack_float_fast(token: Token) -> f64;
    fn mpack_parser_init(parser: *mut Parser, capacity: u32);
    fn mpack_parse(
        parser: *mut Parser,
        data: *mut *const u8,
        size: *mut usize,
        enter: Walk,
        exit: Walk,
    ) -> i32;
}
unsafe fn allocate_zero_end(_h: &DecodeHost, size: usize) -> *mut u8 {
    unsafe {
        let bytes = (value_host().malloc)(size + 1).cast::<u8>();
        *bytes.add(size) = 0;
        bytes
    }
}
unsafe fn enter(h: &DecodeHost, node: *mut Node, root: *mut Value) {
    unsafe {
        let v = value_host();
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
            match (*parent).token.kind {
                7 => {
                    result = reovim_tv_list_append_owned_tv(
                        v,
                        (*parent).data[1].pointer.cast(),
                        Value {
                            kind: UNKNOWN,
                            lock: 0,
                            data: Payload { number: 0 },
                        },
                    );
                }
                8 => {
                    result = (*parent).data[1]
                        .pointer
                        .cast::<Value>()
                        .add((*parent).position * 2 + (*parent).key as usize);
                }
                9..=11 => assert_eq!((*node).token.kind, 6),
                _ => std::process::abort(),
            }
        }
        (*node).data[0].pointer = result.cast();
        (*node).data[1].pointer = ptr::null_mut();
        let token = (*node).token;
        match token.kind {
            1 => {
                *result = Value {
                    kind: SPECIAL,
                    lock: 0,
                    data: Payload { small: 0 },
                }
            }
            2 => {
                *result = Value {
                    kind: BOOL,
                    lock: 0,
                    data: Payload {
                        small: i32::from(mpack_unpack_boolean(token)),
                    },
                }
            }
            3 => json::reovim_decode_positive(h, result, mpack_unpack_uint(token)),
            4 => {
                *result = Value {
                    kind: NUMBER,
                    lock: 0,
                    data: Payload {
                        number: mpack_unpack_sint(token),
                    },
                }
            }
            5 => {
                *result = Value {
                    kind: FLOAT,
                    lock: 0,
                    data: Payload {
                        float: mpack_unpack_float_fast(token),
                    },
                }
            }
            9..=11 => (*node).data[1].pointer = allocate_zero_end(h, token.length as usize).cast(),
            6 => {
                let bytes = (*parent).data[1]
                    .pointer
                    .cast::<u8>()
                    .add((*parent).position);
                ptr::copy_nonoverlapping(token.data.chunk, bytes, token.length as usize);
            }
            7 => {
                let list = reovim_tv_list_alloc(v, token.length as isize);
                (*list).refs += 1;
                *result = Value {
                    kind: LIST,
                    lock: 0,
                    data: Payload { list },
                };
                (*node).data[1].pointer = list.cast();
            }
            8 => {
                (*node).data[1].pointer =
                    allocate_zero_end(h, token.length as usize * 2 * core::mem::size_of::<Value>())
                        .cast()
            }
            _ => {}
        }
    }
}
unsafe fn free_error(_h: &DecodeHost, parser: *mut Parser) {
    unsafe {
        let v = value_host();
        for i in 0..(*parser).size as usize {
            let node = ptr::addr_of_mut!((*parser).items).cast::<Node>().add(i);
            if matches!((*node).token.kind, 8..=11) {
                (v.free)((*node).data[1].pointer);
                (*node).data[1].pointer = ptr::null_mut();
            }
        }
    }
}
unsafe fn exit(h: &DecodeHost, node: *mut Node) {
    unsafe {
        let v = value_host();
        let result = (*node).data[0].pointer.cast::<Value>();
        let token = (*node).token;
        match token.kind {
            9 | 10 => {
                *result = reovim_decode_string(
                    h,
                    (*node).data[1].pointer.cast(),
                    token.length as usize,
                    false,
                    true,
                );
                (*node).data[1].pointer = ptr::null_mut();
            }
            11 => {
                let list = reovim_tv_list_alloc(v, 2);
                (*list).refs += 1;
                reovim_tv_list_append_number(v, list, i64::from(token.data.extension));
                let bytes = reovim_tv_list_alloc(v, -3);
                reovim_tv_list_append_list(v, list, bytes);
                reovim_decode_special(
                    h,
                    result,
                    MP_EXT,
                    Value {
                        kind: LIST,
                        lock: 0,
                        data: Payload { list },
                    },
                );
                expression::evaluator::parser::reovim_encode_list_write(
                    crate::host_tables::evaluator(),
                    bytes.cast(),
                    (*node).data[1].pointer.cast(),
                    token.length as usize,
                );
                (v.free)((*node).data[1].pointer);
                (*node).data[1].pointer = ptr::null_mut();
            }
            8 => {
                let items = (*node).data[1].pointer.cast::<Value>();
                let count = token.length as usize;
                let mut generic = false;
                for i in 0..count {
                    let key = items.add(i * 2);
                    if (*key).kind != STRING
                        || (*key).data.string.is_null()
                        || *(*key).data.string == 0
                    {
                        generic = true;
                        break;
                    }
                }
                if !generic {
                    let dict = reovim_tv_dict_alloc(v);
                    (*dict).refs += 1;
                    *result = Value {
                        kind: DICT,
                        lock: 0,
                        data: Payload { dict },
                    };
                    for i in 0..count {
                        let key = (*items.add(i * 2)).data.string;
                        // Native xmallocz left item flags uninitialized. The regular item allocator
                        // initializes DI_FLAGS_ALLOC, preventing Rust from reading undefined flags.
                        let item = reovim_tv_dict_item_alloc_len(v, key, garray::string_len(key));
                        (*item).value.kind = UNKNOWN;
                        if reovim_tv_dict_add(v, dict, item) == 0 {
                            let table = ptr::addr_of_mut!((*dict).table);
                            let mut remaining = (*table).used;
                            let mut slot = (*table).array;
                            while remaining != 0 {
                                let key = (*slot).key;
                                if !key.is_null() && key != v.removed {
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
                            (v.clear)(result);
                            (v.free)(item.cast());
                            generic = true;
                            break;
                        }
                        (*item).value = *items.add(i * 2 + 1);
                    }
                    if !generic {
                        for i in 0..count {
                            (v.free)((*items.add(i * 2)).data.string.cast());
                        }
                    }
                }
                if generic {
                    let list = reovim_decode_map(h, result, count as isize);
                    for i in 0..count {
                        let pair = reovim_tv_list_alloc(v, 2);
                        reovim_tv_list_append_list(v, list, pair);
                        reovim_tv_list_append_owned_tv(v, pair, *items.add(i * 2));
                        reovim_tv_list_append_owned_tv(v, pair, *items.add(i * 2 + 1));
                    }
                }
                (v.free)((*node).data[1].pointer);
                (*node).data[1].pointer = ptr::null_mut();
            }
            _ => {}
        }
    }
}
#[repr(C)]
struct Call {
    host: *const DecodeHost,
    root: *mut Value,
}
unsafe extern "C" fn enter_callback(parser: *mut Parser, node: *mut Node) {
    unsafe {
        let call = (*parser).data.pointer.cast::<Call>();
        enter(&*(*call).host, node, (*call).root);
    }
}
unsafe extern "C" fn exit_callback(parser: *mut Parser, node: *mut Node) {
    unsafe {
        let call = (*parser).data.pointer.cast::<Call>();
        exit(&*(*call).host, node);
    }
}
unsafe fn parse(
    h: &DecodeHost,
    parser: *mut Parser,
    data: *mut *const u8,
    size: *mut usize,
) -> i32 {
    unsafe {
        let saved = (*parser).data;
        let mut call = Call {
            host: h,
            root: saved.pointer.cast(),
        };
        (*parser).data.pointer = ptr::addr_of_mut!(call).cast();
        let status = mpack_parse(parser, data, size, enter_callback, exit_callback);
        (*parser).data = saved;
        status
    }
}
/// # Safety
/// Node has the Native sentinel parent and writable token data slots.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mpack_enter(
    host: *const DecodeHost,
    parser: *mut Parser,
    node: *mut Node,
) {
    unsafe { enter(&*host, node, (*parser).data.pointer.cast()) }
}
/// # Safety
/// Completed node owns its temporary arrays and bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mpack_exit(
    host: *const DecodeHost,
    _parser: *mut Parser,
    node: *mut Node,
) {
    unsafe { exit(&*host, node) }
}
/// # Safety
/// Active Native parser nodes contain initialized temporary-storage pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mpack_error_free(host: *const DecodeHost, parser: *mut Parser) {
    unsafe { free_error(&*host, parser) }
}
/// # Safety
/// Native parser retains input cursor and root typval storage across partial calls.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mpack_parse(
    host: *const DecodeHost,
    parser: *mut Parser,
    data: *mut *const u8,
    size: *mut usize,
) -> i32 {
    unsafe { parse(&*host, parser, data, size) }
}
/// # Safety
/// Cursor, remaining byte count and result follow unpack_typval's Native contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mpack_unpack(
    host: *const DecodeHost,
    data: *mut *const u8,
    size: *mut usize,
    result: *mut Value,
) -> i32 {
    unsafe {
        let h = &*host;
        (*result).kind = UNKNOWN;
        let mut storage = MaybeUninit::<Parser>::uninit();
        let parser = storage.as_mut_ptr();
        mpack_parser_init(parser, 0);
        (*parser).data.pointer = result.cast();
        let status = parse(h, parser, data, size);
        if status != 0 {
            free_error(h, parser);
            (value_host().clear)(result);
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

pub(crate) unsafe fn unpack_typval(
    data: *mut *const u8,
    size: *mut usize,
    result: *mut Value,
) -> i32 {
    unsafe { reovim_mpack_unpack(crate::host_tables::decode(), data, size, result) }
}
