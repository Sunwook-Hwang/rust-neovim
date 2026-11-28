//! `vim.inspect` for the values the LSP client prints.
//!
//! Blocked on B's engine-neutral `vim.inspect` (request E-8). This is the one
//! adapter every LSP caller goes through; swap its body when E-8 lands. It
//! ports `inspect.lua` 3.1.0 for what a decoded JSON value can be in Lua:
//! `vim.NIL`, booleans, numbers (LuaJIT doubles), strings, sequences and
//! string-keyed tables (an empty object prints `vim.empty_dict()`).

use super::json::Json;

/// `vim.inspect(value, { newline = newline, indent = indent })`.
pub(crate) fn inspect(value: &Json, newline: &str, indent: &str) -> String {
    let mut out = String::new();
    put_value(&mut out, value, 0, newline, indent);
    out
}

/// `vim.inspect(s)` for a Lua string.
pub(crate) fn inspect_str(s: &str) -> String {
    smart_quote(&escape(s))
}

/// Lua `tostring(n)` for a number (`%.14g`).
pub(crate) fn lua_number(x: f64) -> String {
    if x.is_nan() {
        return if x.is_sign_negative() { "-nan" } else { "nan" }.to_string();
    }
    if x.is_infinite() {
        return if x < 0.0 { "-inf" } else { "inf" }.to_string();
    }
    if x == 0.0 {
        return if x.is_sign_negative() { "-0" } else { "0" }.to_string();
    }
    const P: i32 = 14;
    let sci = format!("{:.*e}", (P - 1) as usize, x);
    let (mantissa, exp) = sci.split_once('e').expect("exponent form");
    let exp: i32 = exp.parse().expect("integer exponent");
    if !(-4..P).contains(&exp) {
        let mantissa = strip_zeros(mantissa);
        let sign = if exp < 0 { '-' } else { '+' };
        format!("{mantissa}e{sign}{:02}", exp.abs())
    } else {
        strip_zeros(&format!("{:.*}", (P - 1 - exp) as usize, x)).to_string()
    }
}

fn strip_zeros(s: &str) -> &str {
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.')
    } else {
        s
    }
}

fn smart_quote(s: &str) -> String {
    if s.contains('"') && !s.contains('\'') {
        return format!("'{s}'");
    }
    format!("\"{}\"", s.replace('"', "\\\""))
}

fn is_cntrl(b: u8) -> bool {
    b < 32 || b == 127
}

/// `escape` in inspect.lua: backslashes, then control chars (long form when a
/// digit follows, so the escape stays unambiguous).
fn escape(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    for (i, &b) in bytes.iter().enumerate() {
        if b == b'\\' {
            out.extend_from_slice(b"\\\\");
            continue;
        }
        if !is_cntrl(b) {
            out.push(b);
            continue;
        }
        let short: Option<&[u8]> = match b {
            7 => Some(b"\\a"),
            8 => Some(b"\\b"),
            12 => Some(b"\\f"),
            b'\n' => Some(b"\\n"),
            b'\r' => Some(b"\\r"),
            b'\t' => Some(b"\\t"),
            11 => Some(b"\\v"),
            127 => Some(b"\\127"),
            _ => None,
        };
        let digit_follows = bytes.get(i + 1).is_some_and(u8::is_ascii_digit);
        match short {
            Some(esc) => out.extend_from_slice(esc),
            None if digit_follows => out.extend_from_slice(format!("\\{b:03}").as_bytes()),
            None => out.extend_from_slice(format!("\\{b}").as_bytes()),
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

const KEYWORDS: &[&str] = &[
    "and", "break", "do", "else", "elseif", "end", "false", "for", "function", "goto", "if", "in",
    "local", "nil", "not", "or", "repeat", "return", "then", "true", "until", "while",
];

fn is_identifier(s: &str) -> bool {
    let mut chars = s.bytes();
    chars
        .next()
        .is_some_and(|c| c == b'_' || c.is_ascii_alphabetic())
        && chars.all(|c| c == b'_' || c.is_ascii_alphanumeric())
        && !KEYWORDS.contains(&s)
}

fn tabify(out: &mut String, level: usize, newline: &str, indent: &str) {
    out.push_str(newline);
    for _ in 0..level {
        out.push_str(indent);
    }
}

fn put_value(out: &mut String, value: &Json, level: usize, newline: &str, indent: &str) {
    match value {
        Json::Null => out.push_str("vim.NIL"),
        Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Json::Int(i) => out.push_str(&lua_number(*i as f64)),
        Json::Float(f) => out.push_str(&lua_number(*f)),
        Json::Str(s) => out.push_str(&inspect_str(s)),
        Json::Array(items) => {
            if items.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push('{');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push(' ');
                put_value(out, item, level + 1, newline, indent);
            }
            out.push_str(" }");
        }
        Json::Object(map) => {
            if map.is_empty() {
                out.push_str("vim.empty_dict()");
                return;
            }
            let mut keys: Vec<(usize, &(String, Json))> = map.iter().enumerate().collect();
            keys.sort_unstable_by(|a, b| {
                a.1.0
                    .as_bytes()
                    .cmp(b.1.0.as_bytes())
                    .then_with(|| a.0.cmp(&b.0))
            });
            let mut deduped: Vec<&(String, Json)> = Vec::with_capacity(keys.len());
            for (_, entry) in keys {
                if let Some(last) = deduped.last_mut()
                    && last.0 == entry.0
                {
                    *last = entry;
                } else {
                    deduped.push(entry);
                }
            }
            out.push('{');
            for (i, (k, v)) in deduped.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                tabify(out, level + 1, newline, indent);
                if is_identifier(k) {
                    out.push_str(k);
                } else {
                    out.push('[');
                    out.push_str(&inspect_str(k));
                    out.push(']');
                }
                out.push_str(" = ");
                put_value(out, v, level + 1, newline, indent);
            }
            tabify(out, level, newline, indent);
            out.push('}');
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_vim_inspect_on_decoded_json() {
        // Oracle: nvim --clean -c 'lua print(vim.inspect(vim.json.decode(...), {newline=" ", indent=""}))'.
        let v = Json::parse(
            br#"{"a":{},"b":[],"c":null,"d":1.5,"e":3,"f":1e20,"g":"x\"y","h":[1,{"k-1":true}],"i":12345678901234567, "end":"\u0001a\n"}"#,
        )
        .unwrap();
        assert_eq!(
            inspect(&v, " ", ""),
            r#"{ a = vim.empty_dict(), b = {}, c = vim.NIL, d = 1.5, e = 3, ["end"] = "\1a\n", f = 1e+20, g = 'x"y', h = { 1, { ["k-1"] = true } }, i = 1.2345678901235e+16 }"#
        );
    }

    #[test]
    fn numbers_and_escapes() {
        assert_eq!(lua_number(0.1), "0.1");
        assert_eq!(lua_number(1e-5), "1e-05");
        assert_eq!(lua_number(123456.5), "123456.5");
        assert_eq!(lua_number(-2.0), "-2");
        assert_eq!(inspect_str("a\u{1}2\\"), r#""a\0012\\""#);
    }

    #[test]
    fn duplicate_keys_keep_last_value() {
        // Oracle: nvim --clean --headless -c 'lua print(vim.inspect(vim.json.decode([[{"a":1,"b":2,"a":3,"nested":{"x":true,"x":false}}]]), {newline=" ", indent=""}))'
        let parsed = Json::parse(br#"{"a":1,"b":2,"a":3,"nested":{"x":true,"x":false}}"#).unwrap();
        assert_eq!(
            inspect(&parsed, " ", ""),
            "{ a = 3, b = 2, nested = { x = false } }"
        );
        assert_eq!(parsed.get("a"), Some(&Json::Int(3)));

        // Direct JsonMap construction with duplicate keys must also keep only the last value.
        let manual = Json::Object(vec![
            ("a".to_string(), Json::Int(1)),
            ("b".to_string(), Json::Int(2)),
            ("a".to_string(), Json::Int(3)),
        ]);
        assert_eq!(inspect(&manual, " ", ""), "{ a = 3, b = 2 }");
    }
}
