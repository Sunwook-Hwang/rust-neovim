//! An option as an expression, `:let` and setbufvar() see it: a Boolean, a Number or text.
use super::userfunc::OwnedXString;
use super::*;
use core::ffi::CStr;
use reovim_features::safe_facade::TypvalRef;

/// An option or terminal code, looked up by name.
#[derive(Clone, Copy)]
pub(super) struct OptionRef<'n> {
    name: &'n CStr,
    /// Index in the option table; means nothing for a terminal code.
    index: i32,
    /// Which value is meant: `0` the effective one, else the global or the local one.
    scope: i32,
    /// A terminal code, `t_xx` and the like.
    tty: bool,
}

pub(super) enum OptionVal {
    /// 1, 0 or -1 for a local value that is not set.
    Boolean(i32),
    Number(i64),
    Text(OwnedXString),
}

impl<'n> OptionRef<'n> {
    pub(super) fn new(name: &'n CStr, index: i32, scope: i32) -> Self {
        let text = name.as_ptr().cast();
        // SAFETY: `name` is NUL-terminated.
        let tty = unsafe { vars::retired::reovim_evaluator_option_tty(text) };
        Self {
            name,
            index,
            scope,
            tty,
        }
    }

    pub(super) const fn is_tty(&self) -> bool {
        self.tty
    }

    /// The value now; `None` when there is no such option.
    pub(super) fn current(&self) -> Option<OptionVal> {
        if self.tty {
            // SAFETY: `name` is NUL-terminated.
            OptionVal::from_native(unsafe {
                crate::options::reovim_get_tty_option(self.name.as_ptr().cast())
            })
        } else {
            OptionVal::from_native(crate::options::reovim_get_option_value(
                self.index, self.scope,
            ))
        }
    }

    /// `value` as this option takes it. An error was reported; `Ok(None)` is a value that a
    /// terminal code ignores.
    pub(super) fn convert(&self, value: &Value) -> Result<Option<OptionVal>, ()> {
        let has_type = |kind| vars::retired::reovim_evaluator_option_type(self.index, kind);
        if !self.tty
            && matches!(value.kind, FUNC | PARTIAL)
            && vars::retired::reovim_evaluator_option_func(self.index)
        {
            // SAFETY: a live value; the text returned is allocated for the caller.
            let text = OwnedXString::from_raw(unsafe {
                eval_host::encode_string(ptr::from_ref(value).cast_mut(), ptr::null_mut())
            });
            return if text.is_null() {
                Err(())
            } else {
                Ok(Some(OptionVal::Text(text)))
            };
        }
        if !self.tty && has_type(1) {
            let (number, failed) = safe_tv::get_number_checked(value);
            self.check_number(value, number, failed)?;
            return Ok(Some(OptionVal::Number(number)));
        }
        if !self.tty && has_type(0) {
            let (number, failed) = safe_tv::get_bool_checked(value);
            self.check_number(value, number, failed)?;
            return Ok(Some(OptionVal::Boolean(coerce_optval_bool(number))));
        }
        if matches!(value.kind, BOOL | SPECIAL) {
            if self.tty {
                return Ok(None);
            }
            safe_tv::emit_error(c"E928: String required");
            return Err(());
        }
        let mut buffer = [0u8; 65];
        let text = safe_tv::get_string_buf(value, &mut buffer).ok_or(())?;
        Ok(Some(OptionVal::Text(OwnedXString::from_bytes(
            text.to_bytes(),
        ))))
    }

    /// A String is a number only when it has digits: any other one reads as 0.
    fn check_number(&self, value: &Value, number: i64, failed: bool) -> Result<(), ()> {
        if failed {
            return Err(());
        }
        if value.kind != STRING || number != 0 {
            return Ok(());
        }
        let mut buffer = [0u8; 65];
        let text = safe_tv::get_string_buf(value, &mut buffer).unwrap_or(c"");
        if is_all_zero_ascii(text.to_bytes()) {
            return Ok(());
        }
        // SAFETY: the format takes two NUL-terminated strings.
        unsafe {
            crate::message::semsg_fmt(
                crate::value::typval_retired::reovim_value_translate(
                    c"E521: Number required: &%s = '%s'".as_ptr().cast(),
                ),
                &[
                    crate::message::FormatArg::Str(self.name.as_ptr().cast()),
                    crate::message::FormatArg::Str(text.as_ptr().cast()),
                ],
            );
        }
        Err(())
    }

    /// Sets the option, or reports why that is refused.
    pub(super) fn set(&self, value: &OptionVal) {
        let name = self.name.as_ptr().cast();
        // SAFETY: `name` is NUL-terminated; the option copies the value. A message is static text
        // or in a buffer that stays.
        unsafe {
            let message = crate::options::reovim_set_option_value_handle_tty(
                name,
                self.index,
                value.to_native(),
                self.scope,
            );
            if !message.is_null() {
                (crate::value::typval_retired::reovim_value_message)(message);
            }
        }
    }
}

impl OptionVal {
    /// Takes over an option value; `None` for one that has no type.
    pub(super) const fn from_native(value: OptionValue) -> Option<Self> {
        // SAFETY: the kind tells which member is set, and text in it belongs to the value.
        unsafe {
            match value.kind {
                0 => Some(Self::Boolean(value.data.boolean)),
                1 => Some(Self::Number(value.data.number)),
                2 => Some(Self::Text(OwnedXString::from_raw(value.data.string.data))),
                _ => None,
            }
        }
    }

    /// The same value for the option code, which borrows the text.
    fn to_native(&self) -> OptionValue {
        let (kind, data) = match self {
            Self::Boolean(boolean) => (0, OptionData { boolean: *boolean }),
            Self::Number(number) => (1, OptionData { number: *number }),
            Self::Text(text) => {
                let string = OptionString {
                    data: text.as_ptr().cast_mut(),
                    size: text.as_cstr().map_or(0, |text| text.to_bytes().len()),
                };
                (2, OptionData { string })
            }
        };
        OptionValue { kind, data }
    }

    /// As the value of an expression. With `numeric_bool` a Boolean becomes a Number.
    pub(super) fn into_value(self, numeric_bool: bool) -> Value {
        let (kind, data) = match self {
            Self::Boolean(boolean) => return optval_bool_to_value(boolean, numeric_bool),
            Self::Number(number) => (NUMBER, Payload { number }),
            Self::Text(text) => {
                let string = text.into_raw();
                (STRING, Payload { string })
            }
        };
        Value {
            kind,
            lock: 0,
            data,
        }
    }

    /// Whether `:let &option op= value` makes sense: `.` joins text, the others count.
    pub(super) const fn takes_operator(&self, op: u8) -> bool {
        matches!(self, Self::Text(_)) == (op == b'.')
    }

    /// `self op value`, both being of the type of one option.
    pub(super) fn combine(&self, op: u8, value: Self) -> Self {
        let calculate = |old: i64, number: i64| match op {
            b'+' => old.wrapping_add(number),
            b'-' => old.wrapping_sub(number),
            b'*' => old.wrapping_mul(number),
            b'/' => crate::value::expression::reovim_num_divide(old, number),
            b'%' => crate::value::expression::reovim_num_modulus(old, number),
            _ => number,
        };
        match (self, value) {
            (Self::Number(old), Self::Number(number)) => Self::Number(calculate(*old, number)),
            (Self::Boolean(old), Self::Boolean(number)) => {
                let result = calculate(i64::from(*old), i64::from(number));
                Self::Boolean(coerce_optval_bool(result))
            }
            (Self::Text(old), Self::Text(text)) => match (old.as_cstr(), text.as_cstr()) {
                (Some(old), Some(new)) => {
                    Self::Text(OwnedXString::from_parts(old.to_bytes(), new.to_bytes()))
                }
                _ => Self::Text(text),
            },
            (_, value) => value,
        }
    }
}

pub fn reovim_optval_as_tv(value: OptionValue, numeric_bool: bool) -> Value {
    OptionVal::from_native(value).map_or_else(
        || Value::from_scalar(ScalarSnapshot::Special(0), 0),
        |value| value.into_value(numeric_bool),
    )
}

#[cfg(test)]
mod tests {
    use super::OptionVal;

    #[test]
    fn operators_follow_the_type_of_the_option() {
        let number = OptionVal::Number(7);
        assert!(number.takes_operator(b'+') && !number.takes_operator(b'.'));
        assert!(matches!(
            number.combine(b'-', OptionVal::Number(9)),
            OptionVal::Number(-2)
        ));
        assert!(matches!(
            number.combine(b'%', OptionVal::Number(4)),
            OptionVal::Number(3)
        ));
        let boolean = OptionVal::Boolean(1);
        assert!(matches!(
            boolean.combine(b'+', OptionVal::Boolean(1)),
            OptionVal::Boolean(1)
        ));
        assert!(matches!(
            boolean.combine(b'-', OptionVal::Boolean(1)),
            OptionVal::Boolean(0)
        ));
    }
}
