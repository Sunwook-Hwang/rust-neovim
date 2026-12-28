//! Decoder value construction shares Native list/dictionary and byte ownership.
use super::*;
use crate::value::TypedPayload;
use crate::value::owned::OwnedDict;
/// `kMPInteger`, `kMPMap` and `kMPExt` of `MessagePackType`.
pub(crate) const MP_INTEGER: i32 = 2;
pub(crate) const MP_MAP: i32 = 6;
pub(crate) const MP_EXT: i32 = 7;

#[inline]
pub fn msgpack_type_kind(list: &List) -> Option<usize> {
    crate::value::abi_types::msgpack_type_kind(list)
}

pub(crate) fn decode_special_list_with(
    out: &mut Value,
    kind: i32,
    len: isize,
    fill: impl FnOnce(&mut List),
) {
    let mut dict = OwnedDict::new();
    if let Some(type_list) = usize::try_from(kind)
        .ok()
        .and_then(crate::value::abi_types::share_msgpack_type_list)
    {
        dict.insert(b"_TYPE", type_list.into());
    }
    let list = List::alloc_new(len);
    fill(list);
    dict.add_list(b"_VAL", list);
    *out = dict.into();
}

pub(crate) fn decode_map_parts(length: isize) -> (Value, &'static mut List) {
    let mut dict = OwnedDict::new();
    if let Some(type_list) = crate::value::abi_types::share_msgpack_type_list(MP_MAP as usize) {
        dict.insert(b"_TYPE", type_list.into());
    }
    let list = List::alloc_new(length);
    dict.add_list(b"_VAL", list);
    (dict.into(), list)
}

pub fn decode_map(out: &mut Value, length: isize) -> &'static mut List {
    let (value, list) = decode_map_parts(length);
    *out = value;
    list
}
fn should_decode_as_blob(bytes: Option<&[u8]>, force_blob: bool) -> bool {
    force_blob || bytes.is_some_and(|slice| slice.contains(&0))
}

/// A string value, or a blob when `bytes` holds a NUL or `force_blob` is set.
pub fn decode_bytes(bytes: Option<&[u8]>, force_blob: bool) -> Value {
    let mut result = Value::unknown();
    if should_decode_as_blob(bytes, force_blob) {
        result.set_blob_bytes(bytes.unwrap_or_default().to_vec());
    } else {
        match bytes {
            Some(slice) => result.set_bytes(slice),
            None => result.set_empty_string(),
        }
    }
    result
}

#[path = "decode/json.rs"]
pub mod json;

#[path = "decode/msgpack.rs"]
pub mod msgpack;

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
