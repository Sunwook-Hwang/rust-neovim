//! Decoder value construction shares Native list/dictionary and byte ownership.
use super::*;
use crate::value::ValueView;
use crate::value::shared::{OwnedDict, OwnedList};
use reovim_base::heap_text::HeapText;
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
    fill: impl FnOnce(&List),
) {
    let dict = OwnedDict::new();
    if let Some(type_list) = usize::try_from(kind)
        .ok()
        .and_then(crate::value::abi_types::share_msgpack_type_list)
    {
        dict.insert(b"_TYPE", type_list.into());
    }
    let mut list = OwnedList::with_capacity(len);
    fill(&mut list);
    dict.add_list(b"_VAL", list);
    *out = dict.into();
}

pub(crate) fn wrap_special_map(list: OwnedList) -> Value {
    let dict = OwnedDict::new();
    if let Some(type_list) = crate::value::abi_types::share_msgpack_type_list(MP_MAP as usize) {
        dict.insert(b"_TYPE", type_list.into());
    }
    dict.insert(b"_VAL", list.into());
    dict.into()
}

pub fn decode_map(out: &mut Value, length: isize) {
    *out = wrap_special_map(OwnedList::with_capacity(length));
}
/// A string value, or a blob when `bytes` holds a NUL or `force_blob` is set.
pub fn decode_bytes(bytes: Option<&[u8]>, force_blob: bool) -> Value {
    let blob = || {
        let mut blob = Value::unknown();
        blob.set_blob_bytes(bytes.unwrap_or_default().to_vec());
        blob
    };
    match bytes {
        _ if force_blob => blob(),
        Some(bytes) => HeapText::without_nul(bytes).map_or_else(blob, |text| Some(text).into()),
        None => None.into(),
    }
}

#[path = "decode/json.rs"]
pub mod json;

#[path = "decode/msgpack.rs"]
pub mod msgpack;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_with_a_nul_are_a_blob() {
        fn kind(bytes: Option<&[u8]>, force_blob: bool) -> i32 {
            decode_bytes(bytes, force_blob).kind()
        }
        assert_eq!(kind(None, true), BLOB);
        assert_eq!(kind(None, false), STRING);
        assert_eq!(kind(Some(b"plain utf8"), false), STRING);
        assert_eq!(kind(Some(b"has\0nul"), false), BLOB);
        assert_eq!(kind(Some(&[[b'x'; 99], [0; 99]].concat()), false), BLOB);
        assert_eq!(kind(Some(b""), true), BLOB);
        assert_eq!(kind(Some(b""), false), STRING);
    }
}
