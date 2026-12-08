//! Decoder value construction shares Native list/dictionary and byte ownership.
use super::*;
/// `kMPInteger`, `kMPMap` and `kMPExt` of `MessagePackType`.
pub(crate) const MP_INTEGER: i32 = 2;
pub(crate) const MP_MAP: i32 = 6;
pub(crate) const MP_EXT: i32 = 7;

#[inline]
fn msgpack_type_list_mut(kind: usize) -> Option<&'static mut List> {
    // SAFETY: `eval_msgpack_type_lists` is initialized on the main thread before decoding.
    unsafe {
        (*json::retired::eval_msgpack_type_lists.get())
            .get(kind)
            .copied()
            .unwrap_or(ptr::null())
            .cast_mut()
            .as_mut()
    }
}

#[inline]
pub fn msgpack_type_list(kind: usize) -> *const List {
    msgpack_type_list_mut(kind)
        .as_deref()
        .map_or(ptr::null(), ptr::from_ref)
}

pub(crate) fn decode_special_list_with(
    out: &mut Value,
    kind: i32,
    len: isize,
    fill: impl FnOnce(&mut List),
) {
    let Some(dict) = Dict::alloc_new(1) else {
        return;
    };
    if let Some(type_list) = msgpack_type_list_mut(kind as usize) {
        dict.add_list(b"_TYPE", type_list);
    }
    if let Some(list) = List::alloc_new(len) {
        fill(list);
        dict.add_list(b"_VAL", list);
    }
    *out = Value {
        kind: DICT,
        lock: 0,
        data: Payload { dict },
    };
}

pub(crate) fn decode_map_parts(length: isize) -> Option<(Value, &'static mut List)> {
    let dict = Dict::alloc_new(1)?;
    if let Some(type_list) = msgpack_type_list_mut(MP_MAP as usize) {
        dict.add_list(b"_TYPE", type_list);
    }
    let list = List::alloc_new(length)?;
    dict.add_list(b"_VAL", list);
    let value = Value {
        kind: DICT,
        lock: 0,
        data: Payload { dict },
    };
    Some((value, list))
}

/// # Safety
/// Output, input value and msgpack type data follow Native decoder ownership.
pub unsafe extern "C" fn reovim_decode_special(output: *mut Value, kind: i32, value: Value) {
    let Some(dict) = Dict::alloc_new(1) else {
        return;
    };
    if let Some(type_list) = msgpack_type_list_mut(kind as usize) {
        dict.add_list(b"_TYPE", type_list);
    }
    // SAFETY: `output` is writable and `value` transfers its existing ownership into `_VAL`.
    unsafe {
        let value_item = reovim_tv_dict_item_alloc_len(b"_VAL".as_ptr(), 4);
        (*value_item).value = value;
        reovim_tv_dict_add(dict, value_item);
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
    // SAFETY: Caller guarantees `output` is a valid writable `Value`.
    let out = unsafe { &mut *output };
    let Some((value, list)) = decode_map_parts(length) else {
        return ptr::null_mut();
    };
    *out = value;
    ptr::from_mut(list)
}
fn should_decode_as_blob(bytes: Option<&[u8]>, force_blob: bool) -> bool {
    force_blob || bytes.is_some_and(|slice| slice.contains(&0))
}

pub(crate) fn decode_bytes(bytes: Option<&[u8]>, force_blob: bool) -> Value {
    let mut result = Value::unknown();
    if should_decode_as_blob(bytes, force_blob) {
        let b = result.alloc_blob();
        if let Some(slice) = bytes
            && !slice.is_empty()
        {
            b.array.data = duplicate_bytes(slice);
            b.array.len = slice.len() as i32;
            b.array.maxlen = slice.len() as i32;
        }
    } else {
        match bytes {
            Some(slice) => result.set_bytes(slice),
            None => result.set_empty_string(),
        }
    }
    result
}

pub(crate) fn decode_allocated_bytes(
    text: *mut u8,
    bytes: Option<&[u8]>,
    force_blob: bool,
) -> Value {
    let mut result = Value::unknown();
    if should_decode_as_blob(bytes, force_blob) {
        let b = result.alloc_blob();
        if let Some(slice) = bytes {
            b.array.data = text;
            b.array.len = slice.len() as i32;
            b.array.maxlen = slice.len() as i32;
        }
    } else {
        result.set_owned_string(text);
    }
    result
}

/// # Safety
/// Source is readable for length bytes; ownership is transferred when allocated.
pub unsafe extern "C" fn reovim_decode_string(
    text: *const u8,
    length: usize,
    force_blob: bool,
    allocated: bool,
) -> Value {
    let bytes = if text.is_null() {
        None
    } else {
        // SAFETY: Caller guarantees `text` is readable for `length` bytes.
        Some(unsafe { core::slice::from_raw_parts(text, length) })
    };
    if allocated {
        decode_allocated_bytes(text.cast_mut(), bytes, force_blob)
    } else {
        decode_bytes(bytes, force_blob)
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
