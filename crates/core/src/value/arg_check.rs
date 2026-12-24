//! Types a builtin function's argument must have, with Neovim's error for a mismatch.
use super::{
    BLOB, BOOL, DICT, FLOAT, FUNC, LIST, NUMBER, PARTIAL, STRING, ScalarSnapshot, UNKNOWN, Value,
    ValueRef,
};
use std::ffi::CString;

/// Type a builtin argument must have (`tv_check_for_*_arg()`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArgType {
    Blob,
    /// Also takes the Numbers 0 and 1.
    Bool,
    Dict,
    FloatOrNumber,
    List,
    ListOrBlob,
    NonNullDict,
    NonemptyString,
    Number,
    String,
    StringOrFunc,
    StringOrList,
    StringOrListOrBlob,
    StringOrNumber,
}

impl ArgType {
    /// Accepted `typval_T` kinds, one bit per kind.
    const fn kinds(self) -> u32 {
        match self {
            Self::Blob => 1 << BLOB,
            Self::Bool => (1 << BOOL) | (1 << NUMBER),
            Self::Dict | Self::NonNullDict => 1 << DICT,
            Self::FloatOrNumber => (1 << FLOAT) | (1 << NUMBER),
            Self::List => 1 << LIST,
            Self::ListOrBlob => (1 << LIST) | (1 << BLOB),
            Self::Number => 1 << NUMBER,
            Self::String | Self::NonemptyString => 1 << STRING,
            Self::StringOrFunc => (1 << STRING) | (1 << FUNC) | (1 << PARTIAL),
            Self::StringOrList => (1 << STRING) | (1 << LIST),
            Self::StringOrListOrBlob => (1 << STRING) | (1 << LIST) | (1 << BLOB),
            Self::StringOrNumber => (1 << STRING) | (1 << NUMBER),
        }
    }

    /// The error for a value of another kind, without the argument number that ends it.
    const fn message(self) -> &'static str {
        match self {
            Self::Blob => "E1238: Blob required for argument",
            Self::Bool => "E1212: Bool required for argument",
            Self::Dict | Self::NonNullDict => "E1206: Dictionary required for argument",
            Self::FloatOrNumber => "E1219: Float or Number required for argument",
            Self::List => "E1211: List required for argument",
            Self::ListOrBlob => "E1226: List or Blob required for argument",
            Self::Number => "E1210: Number required for argument",
            Self::String | Self::NonemptyString => "E1174: String required for argument",
            Self::StringOrFunc => "E1256: String or function required for argument",
            Self::StringOrList => "E1222: String or List required for argument",
            Self::StringOrListOrBlob => "E1252: String, List or Blob required for argument",
            Self::StringOrNumber => "E1220: String or Number required for argument",
        }
    }

    /// The error `tv` gives as an argument of this type, `None` when it has the type.
    #[inline]
    fn mismatch(self, tv: &Value) -> Option<&'static str> {
        if self.kinds() & (1 << tv.kind) == 0 {
            return Some(self.message());
        }
        match self {
            Self::Bool => match tv.scalar_snapshot() {
                Some(ScalarSnapshot::Number(n)) if !matches!(n, 0 | 1) => Some(self.message()),
                _ => None,
            },
            Self::NonemptyString => ValueRef::from_value(tv)
                .str_bytes(&mut [0; 65])
                .is_none_or(<[u8]>::is_empty)
                .then_some("E1175: Non-empty string required for argument"),
            Self::NonNullDict => tv
                .as_dict()
                .is_none()
                .then_some("E1297: Non-NULL Dictionary required for argument"),
            _ => None,
        }
    }

    /// Checks zero-based argument `idx`, reporting a mismatch to the user.
    #[inline]
    pub fn check(self, tv: &Value, idx: usize) -> bool {
        match self.mismatch(tv) {
            None => true,
            Some(message) => {
                report(message, idx);
                false
            }
        }
    }

    /// Checks an argument the caller may omit: `UNKNOWN` is accepted (`tv_check_for_opt_*_arg()`).
    #[inline]
    pub fn check_optional(self, tv: &Value, idx: usize) -> bool {
        tv.kind == UNKNOWN || self.check(tv, idx)
    }

    /// Checks slot `idx` of `args`; an absent argument is a mismatch and is reported.
    #[inline]
    pub fn check_slot(self, args: &[Value], idx: usize) -> bool {
        match args.get(idx) {
            Some(tv) => self.check(tv, idx),
            None => {
                report(self.message(), idx);
                false
            }
        }
    }
}

#[cold]
fn report(message: &str, idx: usize) {
    let text = CString::new(format!("{message} {}", idx + 1)).unwrap_or_default();
    crate::message::emsg_cstr(&text);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn number(n: i64) -> Value {
        Value::from_scalar(ScalarSnapshot::Number(n), 0)
    }

    fn empty_of_kind(kind: i32) -> Value {
        Value {
            kind,
            ..Value::default()
        }
    }

    #[test]
    fn a_value_of_an_accepted_kind_passes() {
        assert_eq!(ArgType::Number.mismatch(&number(7)), None);
        assert_eq!(ArgType::StringOrNumber.mismatch(&number(7)), None);
        assert_eq!(
            ArgType::StringOrFunc.mismatch(&empty_of_kind(PARTIAL)),
            None
        );
        assert_eq!(ArgType::Dict.mismatch(&empty_of_kind(DICT)), None);
    }

    #[test]
    fn a_value_of_another_kind_gives_the_error_of_the_type() {
        for (ty, message) in [
            (ArgType::Blob, "E1238: Blob required for argument"),
            (ArgType::String, "E1174: String required for argument"),
            (
                ArgType::NonemptyString,
                "E1174: String required for argument",
            ),
            (
                ArgType::NonNullDict,
                "E1206: Dictionary required for argument",
            ),
            (
                ArgType::ListOrBlob,
                "E1226: List or Blob required for argument",
            ),
        ] {
            assert_eq!(ty.mismatch(&number(0)), Some(message));
        }
    }

    #[test]
    fn a_bool_is_also_the_number_0_or_1() {
        assert_eq!(ArgType::Bool.mismatch(&number(0)), None);
        assert_eq!(ArgType::Bool.mismatch(&number(1)), None);
        let boolean = Value::from_scalar(ScalarSnapshot::Bool(1), 0);
        assert_eq!(ArgType::Bool.mismatch(&boolean), None);
        assert!(ArgType::Bool.mismatch(&empty_of_kind(FLOAT)).is_some());
        assert_eq!(
            ArgType::Bool.mismatch(&number(2)),
            Some("E1212: Bool required for argument")
        );
    }

    #[test]
    fn a_null_dict_is_a_dict_but_not_a_non_null_one() {
        assert_eq!(
            ArgType::NonNullDict.mismatch(&empty_of_kind(DICT)),
            Some("E1297: Non-NULL Dictionary required for argument")
        );
    }

    #[test]
    fn an_omitted_argument_passes_only_the_optional_check() {
        let unknown = Value::default();
        assert_eq!(unknown.kind, UNKNOWN);
        assert!(ArgType::Number.check_optional(&unknown, 0));
        assert!(ArgType::Number.mismatch(&unknown).is_some());
    }
}
