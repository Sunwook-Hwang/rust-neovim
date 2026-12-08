//! Decoder value construction shares Native list/dictionary and byte ownership.
use super::*;
/// `kMPInteger`, `kMPMap` and `kMPExt` of `MessagePackType`.
pub(crate) const MP_INTEGER: i32 = 2;
pub(crate) const MP_MAP: i32 = 6;
pub(crate) const MP_EXT: i32 = 7;

#[inline]
pub fn msgpack_type_list(kind: usize) -> *const List {
    // SAFETY: `eval_msgpack_type_lists` is initialized on the main thread before decoding.
    unsafe {
        (*json::retired::eval_msgpack_type_lists.get())
            .get(kind)
            .copied()
            .unwrap_or(ptr::null())
    }
}

/// # Safety
/// Output, input value and msgpack type data follow Native decoder ownership.
pub unsafe extern "C" fn reovim_decode_special(output: *mut Value, kind: i32, value: Value) {
    unsafe {
        let dict = reovim_tv_dict_alloc();
        let type_item = reovim_tv_dict_item_alloc_len(c"_TYPE".as_ptr().cast(), 5);
        let list = (*json::retired::eval_msgpack_type_lists.get())[kind as usize];
        (*type_item).value = Value {
            kind: LIST,
            lock: 0,
            data: Payload {
                list: list.cast_mut(),
            },
        };
        (*(list.cast_mut())).refs += 1;
        reovim_tv_dict_add(dict, type_item);
        let value_item = reovim_tv_dict_item_alloc_len(c"_VAL".as_ptr().cast(), 4);
        (*value_item).value = value;
        reovim_tv_dict_add(dict, value_item);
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
pub unsafe extern "C" fn reovim_decode_map(output: *mut Value, length: isize) -> *mut List {
    unsafe {
        let list = reovim_tv_list_alloc(length);
        (*list).refs += 1;
        reovim_decode_special(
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
fn should_decode_as_blob(bytes: Option<&[u8]>, force_blob: bool) -> bool {
    force_blob || bytes.is_some_and(|slice| slice.contains(&0))
}

/// # Safety
/// Source is readable for length bytes; ownership is transferred when allocated.
pub unsafe extern "C" fn reovim_decode_string(
    text: *const u8,
    length: usize,
    force_blob: bool,
    allocated: bool,
) -> Value {
    // SAFETY: Caller guarantees `text` is either null or readable for `length` bytes, and ownership matches `allocated`.
    unsafe {
        let bytes = (!text.is_null()).then(|| core::slice::from_raw_parts(text, length));
        if should_decode_as_blob(bytes, force_blob) {
            let mut result = Value {
                kind: 0,
                lock: 0,
                data: Payload { number: 0 },
            };
            let b = reovim_tv_blob_alloc_ret(&mut result);
            if allocated {
                (*b).array.data = text.cast_mut();
                (*b).array.len = length as i32;
                (*b).array.maxlen = length as i32;
            } else {
                garray::reovim_ga_concat_len(ptr::addr_of_mut!((*b).array), text, length);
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

pub unsafe fn decode_string(
    text: *const u8,
    length: usize,
    force_blob: bool,
    allocated: bool,
) -> Value {
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { reovim_decode_string(text, length, force_blob, allocated) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_decode_as_blob_detects_forced_blob_and_embedded_nuls() {
        assert!(should_decode_as_blob(None, true));
        assert!(!should_decode_as_blob(None, false));
        assert!(!should_decode_as_blob(Some(b"plain utf8"), false));
        assert!(should_decode_as_blob(Some(b"has\0nul"), false));
        assert!(should_decode_as_blob(Some(b""), true));
        assert!(!should_decode_as_blob(Some(b""), false));
    }
}
