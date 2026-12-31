//! The arguments and results of the operations, as Lua and JSON have them.

use std::fmt::Write as _;

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Nil,
    Bool(bool),
    Int(i64),
    Bytes(Vec<u8>),
    List(Vec<Value>),
    Map(Vec<(String, Value)>),
}

impl From<bool> for Value {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}
impl From<u64> for Value {
    fn from(value: u64) -> Self {
        Self::Int(value.try_into().unwrap_or(i64::MAX))
    }
}
impl From<&[u8]> for Value {
    fn from(value: &[u8]) -> Self {
        Self::Bytes(value.to_vec())
    }
}
impl From<Vec<u8>> for Value {
    fn from(value: Vec<u8>) -> Self {
        Self::Bytes(value)
    }
}
impl From<&str> for Value {
    fn from(value: &str) -> Self {
        Self::Bytes(value.into())
    }
}
impl<T: Into<Value>> From<Option<T>> for Value {
    fn from(value: Option<T>) -> Self {
        value.map_or(Self::Nil, Into::into)
    }
}

/// A table; an entry without a value is left out.
pub(crate) fn map<const N: usize>(entries: [(&str, Value); N]) -> Value {
    Value::Map(
        entries
            .into_iter()
            .filter(|(_, value)| *value != Value::Nil)
            .map(|(key, value)| (key.to_owned(), value))
            .collect(),
    )
}

impl Value {
    pub(crate) fn get(&self, key: &str) -> Option<&Self> {
        match self {
            Self::Map(entries) => entries
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value),
            _ => None,
        }
    }

    pub(crate) fn opt_bytes(&self, key: &str) -> Option<&[u8]> {
        match self.get(key) {
            Some(Self::Bytes(bytes)) => Some(bytes),
            _ => None,
        }
    }

    pub(crate) fn bytes(&self, key: &str) -> Result<&[u8], String> {
        self.opt_bytes(key)
            .ok_or_else(|| format!("{key}: expected a string"))
    }

    pub(crate) fn opt_number(&self, key: &str) -> Option<u64> {
        match self.get(key) {
            Some(Self::Int(number)) => u64::try_from(*number).ok(),
            _ => None,
        }
    }

    pub(crate) fn number(&self, key: &str) -> Result<u64, String> {
        self.opt_number(key)
            .ok_or_else(|| format!("{key}: expected a number that is not negative"))
    }

    pub(crate) fn is_set(&self, key: &str) -> bool {
        self.get(key) == Some(&Self::Bool(true))
    }

    /// The items of the list `key`; none if there is no such list. Lua cannot tell an empty list from a table.
    pub(crate) fn items(&self, key: &str) -> &[Self] {
        match self.get(key) {
            Some(Self::List(items)) => items,
            _ => &[],
        }
    }

    /// The strings of the list `key`.
    pub(crate) fn strings(&self, key: &str) -> Vec<&[u8]> {
        self.items(key)
            .iter()
            .filter_map(|item| match item {
                Self::Bytes(bytes) => Some(bytes.as_slice()),
                _ => None,
            })
            .collect()
    }

    /// As JSON. Bytes that are not UTF-8 become U+FFFD.
    pub(crate) fn json(&self) -> String {
        let mut out = String::new();
        self.write_json(&mut out);
        out
    }

    fn write_json(&self, out: &mut String) {
        match self {
            Self::Nil => out.push_str("null"),
            Self::Bool(value) => out.push_str(if *value { "true" } else { "false" }),
            Self::Int(value) => {
                let _ = write!(out, "{value}");
            }
            Self::Bytes(bytes) => write_json_string(out, &String::from_utf8_lossy(bytes)),
            Self::List(items) => {
                out.push('[');
                for (at, item) in items.iter().enumerate() {
                    if at > 0 {
                        out.push(',');
                    }
                    item.write_json(out);
                }
                out.push(']');
            }
            Self::Map(entries) => {
                out.push('{');
                for (at, (key, value)) in entries.iter().enumerate() {
                    if at > 0 {
                        out.push(',');
                    }
                    write_json_string(out, key);
                    out.push(':');
                    value.write_json(out);
                }
                out.push('}');
            }
        }
    }
}

fn write_json_string(out: &mut String, text: &str) {
    out.push('"');
    for letter in text.chars() {
        match letter {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            // DEL and the C1 letters are commands for a terminal too.
            letter if letter.is_control() => {
                let _ = write!(out, "\\u{:04x}", u32::from(letter));
            }
            letter => out.push(letter),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_escapes_what_would_end_a_string_or_reach_a_terminal() {
        let value = map([
            ("text", "a\"b\\c\n\t\u{1b}[2J\u{9b}한".into()),
            ("bytes", Value::Bytes(vec![b'x', 0xff])),
            ("none", Value::Nil),
            (
                "list",
                Value::List(vec![Value::Int(-1), true.into(), Value::Nil]),
            ),
        ]);
        assert_eq!(
            value.json(),
            "{\"text\":\"a\\\"b\\\\c\\n\\t\\u001b[2J\\u009b한\",\"bytes\":\"x\u{fffd}\",\"list\":[-1,true,null]}"
        );
    }
}
