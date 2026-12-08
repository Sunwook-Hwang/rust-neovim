//! Session global-variable output on the existing Native dictionary and stream writer.
use crate::value::{
    DictItem, FLOAT, NUMBER, STRING, ScalarSnapshot, ValueRef, reovim_tv_get_string_buf_chk,
};
use core::{ffi::CStr, mem::offset_of, ptr};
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
    // SAFETY: Global dictionary layout, tombstones, and value/escape services are live on the main thread.
    unsafe {
        let removed = &raw const super::retired::hash_removed;
        let dictionary = super::retired::get_globvar_dict()
            .cast_const()
            .cast::<crate::value::Dict>();
        let table = ptr::addr_of!((*dictionary).table);
        let mut remaining = (*table).used;
        let mut slot = (*table).array;
        while remaining != 0 {
            let key = (*slot).key;
            if !key.is_null() && key != removed {
                remaining -= 1;
                // Flexible key storage can be smaller than sizeof(DictItem).
                let item = key.sub(offset_of!(DictItem, key)).cast::<DictItem>();
                let value = ptr::addr_of!((*item).value);
                let kind = (*value).kind;
                let key_bytes = CStr::from_ptr(key.cast()).to_bytes();
                if crate::value::expression::evaluator::parser::classify_variable_bytes(key_bytes)
                    == 2
                {
                    if matches!(kind, NUMBER | STRING) {
                        let mut number = [0u8; 65];
                        let text = reovim_tv_get_string_buf_chk(value, number.as_mut_ptr());
                        let escaped =
                            crate::completion::escape_text(text, c"\\\"\n\r".as_ptr().cast());
                        let mut escaped_bytes = if escaped.is_null() {
                            Vec::new()
                        } else {
                            let bytes = CStr::from_ptr(escaped.cast()).to_bytes().to_vec();
                            crate::allocation::xfree(escaped.cast());
                            bytes
                        };
                        if !write_session_scalar(
                            out,
                            key_bytes,
                            kind == STRING,
                            &mut escaped_bytes,
                        ) {
                            return false;
                        }
                    } else if kind == FLOAT
                        && let Some(ScalarSnapshot::Float(float_val)) =
                            ValueRef::from_value(&*value).scalar_snapshot()
                        && !write_session_float(out, key_bytes, float_val)
                    {
                        return false;
                    }
                }
            }
            slot = slot.add(1);
        }
        true
    }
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
