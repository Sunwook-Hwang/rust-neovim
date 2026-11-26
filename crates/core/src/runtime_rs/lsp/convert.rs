//! The one place wire JSON meets editor values (`script::Object`).
//!
//! `null` maps to `Nil` both ways, the way `vim.json.decode` with
//! `luanil` turns it into a missing value. `{}` and `[]` stay apart.

use super::json::Json;
use crate::script::Object;

pub(crate) fn json_to_object(value: &Json) -> Object {
    match value {
        Json::Null => Object::Nil,
        Json::Bool(b) => Object::Bool(*b),
        Json::Int(n) => Object::Int(*n),
        Json::Float(f) => Object::Float(*f),
        Json::Str(s) => Object::Str(s.clone()),
        Json::Array(items) => Object::Array(items.iter().map(json_to_object).collect()),
        Json::Object(map) => Object::Dict(
            map.iter()
                .map(|(k, v)| (k.clone(), json_to_object(v)))
                .collect(),
        ),
    }
}

/// Functions have no wire form; like `vim.json.encode` they are an error.
pub(crate) fn object_to_json(value: &Object) -> Result<Json, String> {
    Ok(match value {
        Object::Nil => Json::Null,
        Object::Bool(b) => Json::Bool(*b),
        Object::Int(n) => Json::Int(*n),
        Object::Float(f) => Json::Float(*f),
        Object::Str(s) => Json::Str(s.clone()),
        Object::Array(items) => {
            Json::Array(items.iter().map(object_to_json).collect::<Result<_, _>>()?)
        }
        Object::Dict(pairs) => Json::Object(
            pairs
                .iter()
                .map(|(k, v)| Ok((k.clone(), object_to_json(v)?)))
                .collect::<Result<_, String>>()?,
        ),
        Object::Fn(_) => return Err("Cannot serialise function: type not supported".into()),
    })
}

/// `t[key]` on a dict `Object`.
pub(crate) fn field<'a>(value: &'a Object, key: &str) -> Option<&'a Object> {
    match value {
        Object::Dict(pairs) => pairs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
            .filter(|v| !matches!(v, Object::Nil)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_keeps_empty_dict_and_array_apart() {
        let json = Json::parse(br#"{"a":{},"b":[],"c":[1,2.5,"x",true,null]}"#).unwrap();
        let object = json_to_object(&json);
        assert_eq!(object_to_json(&object).unwrap(), json);
        assert!(matches!(field(&object, "a"), Some(Object::Dict(d)) if d.is_empty()));
        assert!(matches!(field(&object, "b"), Some(Object::Array(a)) if a.is_empty()));
    }
}
