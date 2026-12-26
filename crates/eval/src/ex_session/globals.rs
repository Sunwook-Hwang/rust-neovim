//! Session global-variable output on the existing Native dictionary and stream writer.
use crate::value::{FLOAT, NUMBER, STRING, ScalarSnapshot, ValueRef};
use std::io::Write;

fn normalize_escaped_string_newlines(bytes: &mut [u8]) {
    for byte in bytes {
        match *byte {
            b'\n' => *byte = b'n',
            b'\r' => *byte = b'r',
            _ => {}
        }
    }
}

fn write_session_scalar(
    out: &mut impl Write,
    key: &[u8],
    is_string: bool,
    escaped: &mut [u8],
) -> bool {
    if is_string {
        normalize_escaped_string_newlines(escaped);
    }
    let quote = if is_string { b"\"" } else { b" " };
    out.write_all(b"let ").is_ok()
        && out.write_all(key).is_ok()
        && out.write_all(b" = ").is_ok()
        && out.write_all(quote).is_ok()
        && out.write_all(escaped).is_ok()
        && out.write_all(quote).is_ok()
        && out.write_all(b"\n").is_ok()
}

fn write_session_float(out: &mut impl Write, key: &[u8], mut value: f64) -> bool {
    let mut sign = b' ';
    if value < 0.0 {
        value = -value;
        sign = b'-';
    }
    if out.write_all(b"let ").is_err()
        || out.write_all(key).is_err()
        || out.write_all(b" = ").is_err()
        || out.write_all(&[sign]).is_err()
    {
        return false;
    }
    let result = if value.is_nan() {
        out.write_all(b"nan\n")
    } else if value.is_infinite() {
        out.write_all(b"inf\n")
    } else {
        writeln!(out, "{value:.6}")
    };
    result.is_ok()
}

pub(super) fn store_session_globals(out: &mut impl Write) -> bool {
    // SAFETY: `g:` lives as long as the editor, and no script runs here.
    let globals = unsafe { &*super::retired::get_globvar_dict() };
    for (item, _) in globals.items() {
        let (name, value) = (item.name_bytes(), &item.value);
        if crate::value::expression::evaluator::parser::classify_variable_bytes(name) != 2 {
            continue;
        }
        let written = match value.kind {
            NUMBER | STRING => {
                let mut number = [0u8; 65];
                let text = value.text(&mut number).unwrap_or_default();
                let arabic = reovim_base::live_state::arabic_shaping();
                let special = b"\\\"\n\r";
                let text = text.to_bytes();
                let mut escaped =
                    reovim_base::text_unicode::escape_chars(text, special, b'\\', arabic);
                write_session_scalar(out, name, value.kind == STRING, &mut escaped)
            }
            FLOAT => match ValueRef::from_value(value).scalar_snapshot() {
                Some(ScalarSnapshot::Float(float)) => write_session_float(out, name, float),
                _ => true,
            },
            _ => true,
        };
        if !written {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::{write_session_float, write_session_scalar};

    #[test]
    fn write_session_scalar_formats_numbers_and_normalizes_strings() {
        let mut out = Vec::new();
        let mut num = b"42".to_vec();
        assert!(write_session_scalar(&mut out, b"Foo", false, &mut num));
        let mut text = b"a\\\n\rb".to_vec();
        assert!(write_session_scalar(&mut out, b"Bar", true, &mut text));
        assert_eq!(out, b"let Foo =  42 \nlet Bar = \"a\\nrb\"\n");
    }

    #[test]
    fn write_session_float_formats_signs_and_special_values() {
        let mut out = Vec::new();
        assert!(write_session_float(&mut out, b"Pos", 1.5));
        assert!(write_session_float(&mut out, b"Neg", -2.25));
        assert!(write_session_float(&mut out, b"Inf", f64::INFINITY));
        assert!(write_session_float(&mut out, b"NegInf", f64::NEG_INFINITY));
        assert!(write_session_float(&mut out, b"Nan", f64::NAN));
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "let Pos =  1.500000\nlet Neg = -2.250000\nlet Inf =  inf\nlet NegInf = -inf\nlet Nan =  nan\n"
        );
    }
}
