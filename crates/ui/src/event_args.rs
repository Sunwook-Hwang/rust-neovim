//! Typed views of the arguments in a decoded UI event.
//!
//! An `ApiObject` that reaches the UI client was built by the RPC decoder, so its `kind` names the
//! initialized union field and every string, array and dict it holds is `size` live elements.
use crate::decoration::{ApiArray, ApiObject, ApiPair, ApiString};

#[derive(Clone, Copy)]
pub(crate) enum Arg<'a> {
    Bool(bool),
    Int(i64),
    Str(&'a [u8]),
    Array(&'a [ApiObject]),
    Dict(&'a [ApiPair]),
    Other,
}

impl<'a> From<&'a ApiObject> for Arg<'a> {
    fn from(object: &'a ApiObject) -> Self {
        // SAFETY: `kind` names the initialized field, per the module's invariant.
        unsafe {
            match object.kind {
                1 => Self::Bool(object.data.boolean),
                2 => Self::Int(object.data.integer),
                4 => Self::Str(bytes(&object.data.string)),
                5 => Self::Array(items(&object.data.array)),
                6 => Self::Dict(elements(object.data.dict.items, object.data.dict.size)),
                _ => Self::Other,
            }
        }
    }
}

fn elements<'a, T>(data: *const T, len: usize) -> &'a [T] {
    if data.is_null() || len == 0 {
        return &[];
    }
    // SAFETY: a non-null `data` is `len` live elements, per the module's invariant.
    unsafe { core::slice::from_raw_parts(data, len) }
}
fn bytes(text: &ApiString) -> &[u8] {
    elements(text.data, text.size)
}
fn items(array: &ApiArray) -> &[ApiObject] {
    elements(array.items, array.size)
}

/// The first `N` arguments of an event, or `None` when it has fewer.
pub(crate) fn leading<const N: usize>(args: &ApiArray) -> Option<[Arg<'_>; N]> {
    let args: &[ApiObject; N] = items(args).first_chunk()?;
    Some(args.each_ref().map(Arg::from))
}

/// The keys and values of a dict.
pub(crate) fn pairs(dict: &[ApiPair]) -> impl Iterator<Item = (&[u8], Arg<'_>)> {
    dict.iter()
        .map(|pair| (bytes(&pair.key), Arg::from(&pair.value)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decoration::ApiData;

    #[test]
    fn leading_checks_count_and_types_each_argument() {
        let mut objects = [
            ApiObject {
                kind: 1,
                data: ApiData { boolean: true },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: 7 },
            },
        ];
        let args = ApiArray {
            size: 2,
            capacity: 2,
            items: objects.as_mut_ptr(),
        };
        assert!(matches!(
            leading(&args),
            Some([Arg::Bool(true), Arg::Int(7)])
        ));
        assert!(!matches!(leading(&args), Some([Arg::Int(_), Arg::Int(_)])));
        assert!(leading::<3>(&args).is_none());
    }
}
