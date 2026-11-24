//! Decoder value construction shares Native list/dictionary and byte ownership.
use super::*;
/// `kMPInteger`, `kMPMap` and `kMPExt` of `MessagePackType`.
pub(crate) const MP_INTEGER: i32 = 2;
pub(crate) const MP_MAP: i32 = 6;
pub(crate) const MP_EXT: i32 = 7;

pub type DecodeHost = u8;

#[inline]
pub(crate) unsafe fn value_host() -> &'static ValueHost {
    unsafe { &*crate::host_tables::value() }
}

#[inline]
pub(crate) unsafe fn msgpack_type_list(kind: usize) -> *const List {
    unsafe { json::retired::eval_msgpack_type_lists[kind] }
}

/// # Safety
/// Output, input value and msgpack type data follow Native decoder ownership.
pub unsafe extern "C" fn reovim_decode_special(
    _host: *const DecodeHost,
    output: *mut Value,
    kind: i32,
    value: Value,
) {
    unsafe {
        let v = value_host();
        let dict = reovim_tv_dict_alloc(v);
        let type_item = reovim_tv_dict_item_alloc_len(v, c"_TYPE".as_ptr().cast(), 5);
        let list = json::retired::eval_msgpack_type_lists[kind as usize];
        (*type_item).value = Value {
            kind: LIST,
            lock: 0,
            data: Payload {
                list: list.cast_mut(),
            },
        };
        (*(list.cast_mut())).refs += 1;
        reovim_tv_dict_add(v, dict, type_item);
        let value_item = reovim_tv_dict_item_alloc_len(v, c"_VAL".as_ptr().cast(), 4);
        (*value_item).value = value;
        reovim_tv_dict_add(v, dict, value_item);
        (*dict).refs += 1;
        *output = Value {
            kind: DICT,
            lock: 0,
            data: Payload { dict },
        };
    }
}
/// # Safety
/// Native decoder output is uninitialized and length obeys list allocation limits.
pub unsafe extern "C" fn reovim_decode_map(
    host: *const DecodeHost,
    output: *mut Value,
    length: isize,
) -> *mut List {
    unsafe {
        let list = reovim_tv_list_alloc(value_host(), length);
        (*list).refs += 1;
        reovim_decode_special(
            host,
            output,
            MP_MAP,
            Value {
                kind: LIST,
                lock: 0,
                data: Payload { list },
            },
        );
        list
    }
}
/// # Safety
/// Source is readable for length bytes; ownership is transferred when allocated.
pub unsafe extern "C" fn reovim_decode_string(
    _host: *const DecodeHost,
    text: *const u8,
    length: usize,
    force_blob: bool,
    allocated: bool,
) -> Value {
    unsafe {
        let v = value_host();
        let blob = force_blob
            || (!text.is_null() && core::slice::from_raw_parts(text, length).contains(&0));
        if blob {
            let mut result = Value {
                kind: 0,
                lock: 0,
                data: Payload { number: 0 },
            };
            let b = reovim_tv_blob_alloc_ret(v, &mut result);
            if allocated {
                (*b).array.data = text.cast_mut();
                (*b).array.len = length as i32;
                (*b).array.maxlen = length as i32;
            } else {
                garray::reovim_ga_concat_len(
                    v.array(),
                    ptr::addr_of_mut!((*b).array),
                    text,
                    length,
                );
            }
            result
        } else {
            let data = if text.is_null() || allocated {
                text.cast_mut()
            } else {
                let p = crate::allocation::xmalloc(length + 1).cast::<u8>();
                ptr::copy_nonoverlapping(text, p, length);
                *p.add(length) = 0;
                p
            };
            Value {
                kind: STRING,
                lock: 0,
                data: Payload { string: data },
            }
        }
    }
}

#[path = "decode/json.rs"]
pub mod json;

#[path = "decode/msgpack.rs"]
pub mod msgpack;

pub(crate) unsafe fn decode_string(
    text: *const u8,
    length: usize,
    force_blob: bool,
    allocated: bool,
) -> Value {
    unsafe {
        reovim_decode_string(
            crate::host_tables::decode(),
            text,
            length,
            force_blob,
            allocated,
        )
    }
}
