//! OSC 52 terminal clipboard detection and codec
//! (`plugin/osc52.lua` + `vim/tty.lua` + `vim/ui/clipboard/osc52.lua`).

use super::{AutocmdSpec, PluginHost};

pub(crate) const AUGROUP: &str = "nvim.osc52";
pub(crate) const DA1_REQUEST: &str = "\x1b[c";

/// Clipboard selection target for OSC 52 (`+` -> `c`, `*` -> `p`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClipboardTarget {
    Clipboard,
    Primary,
}

impl ClipboardTarget {
    pub(crate) fn from_register(reg: &str) -> Self {
        if reg == "+" {
            Self::Clipboard
        } else {
            Self::Primary
        }
    }

    pub(crate) fn code(self) -> char {
        match self {
            Self::Clipboard => 'c',
            Self::Primary => 'p',
        }
    }
}

/// Parses a Primary Device Attributes (DA1) response `\x1b[?([\d;]+)c`.
pub(crate) fn parse_da1_response(seq: &str) -> Option<Vec<u32>> {
    let body = seq.strip_prefix("\x1b[?")?.strip_suffix('c')?;
    if body.is_empty() || !body.bytes().all(|b| b.is_ascii_digit() || b == b';') {
        return None;
    }
    let mut params = Vec::new();
    for part in body.split(';') {
        if !part.is_empty() {
            params.push(part.parse::<u32>().ok()?);
        }
    }
    Some(params)
}

/// Returns `Some(true)` if `seq` is a DA1 response advertising parameter `52`
/// (OSC 52 support), `Some(false)` if it is a DA1 response without `52`, or
/// `None` if `seq` is not a DA1 response.
pub(crate) fn da1_supports_osc52(seq: &str) -> Option<bool> {
    parse_da1_response(seq).map(|params| params.contains(&52))
}

/// Encodes bytes as lowercase hexadecimal.
pub(crate) fn hex_encode(input: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(input.len() * 2);
    for &b in input {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

/// Decodes a hexadecimal string into raw bytes.
pub(crate) fn hex_decode(input: &str) -> Option<Vec<u8>> {
    let bytes = input.as_bytes();
    if !bytes.len().is_multiple_of(2) {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for chunk in bytes.as_chunks::<2>().0 {
        let hi = hex_nibble(chunk[0])?;
        let lo = hex_nibble(chunk[1])?;
        out.push((hi << 4) | lo);
    }
    Some(out)
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Builds an XTGETTCAP DCS query (`\x1bP+q<hex1>;<hex2>\x1b\\`).
pub(crate) fn build_xtgettcap_query(caps: &[&str]) -> String {
    let encoded: Vec<String> = caps.iter().map(|c| hex_encode(c.as_bytes())).collect();
    format!("\x1bP+q{}\x1b\\", encoded.join(";"))
}

/// Unescapes terminfo-style escapes (`\E`, `%p<digit>`, `\<decimal>`) as in `vim/tty.lua`.
fn unescape_xtgettcap_value(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            if bytes[i + 1] == b'E' {
                out.push(0x1b);
                i += 2;
                continue;
            }
            if bytes[i + 1].is_ascii_digit() {
                let start = i + 1;
                let mut end = start;
                while end < bytes.len() && bytes[end].is_ascii_digit() {
                    end += 1;
                }
                if let Ok(code) = raw[start..end].parse::<u8>() {
                    out.push(code);
                    i = end;
                    continue;
                }
            }
        } else if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && bytes[i + 1] == b'p'
            && bytes[i + 2].is_ascii_digit()
        {
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Parses an XTGETTCAP positive response `\x1bP1+r<hex_cap>[=<hex_val>][\x1b\\]`.
pub(crate) fn parse_xtgettcap_response(seq: &str) -> Option<(String, Option<String>)> {
    let body = seq.strip_prefix("\x1bP1+r")?;
    let body = body.strip_suffix("\x1b\\").unwrap_or(body);
    let (hex_key, rest) = match body.find('=') {
        Some(idx) => (&body[..idx], Some(&body[idx + 1..])),
        None => (body, None),
    };
    if hex_key.is_empty() || !hex_key.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let key = String::from_utf8(hex_decode(hex_key)?).ok()?;
    let val = match rest {
        Some(hex_val) if !hex_val.is_empty() && hex_val.bytes().all(|b| b.is_ascii_hexdigit()) => {
            let decoded = String::from_utf8(hex_decode(hex_val)?).ok()?;
            Some(unescape_xtgettcap_value(&decoded))
        }
        Some(_) => return None,
        None => None,
    };
    Some((key, val))
}

/// Checks whether an XTGETTCAP response for `Ms` advertises an OSC 52 sequence.
pub(crate) fn xtgettcap_ms_supports_osc52(seq: &str) -> Option<bool> {
    let (cap, val) = parse_xtgettcap_response(seq)?;
    if cap != "Ms" {
        return None;
    }
    Some(val.is_some_and(|v| v.starts_with("\x1b]52")))
}

const B64_ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Pure-Rust standard Base64 encoder (RFC 4648).
pub(crate) fn base64_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;

        out.push(B64_ALPHABET[((triple >> 18) & 0x3f) as usize] as char);
        out.push(B64_ALPHABET[((triple >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(B64_ALPHABET[((triple >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(B64_ALPHABET[(triple & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn b64_val(b: u8) -> Option<u8> {
    match b {
        b'A'..=b'Z' => Some(b - b'A'),
        b'a'..=b'z' => Some(b - b'a' + 26),
        b'0'..=b'9' => Some(b - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

/// Pure-Rust standard Base64 decoder (RFC 4648).
pub(crate) fn base64_decode(input: &str) -> Option<Vec<u8>> {
    let bytes = input.as_bytes();
    if bytes.is_empty() {
        return Some(Vec::new());
    }
    if !bytes.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity((bytes.len() / 4) * 3);
    for (idx, chunk) in bytes.as_chunks::<4>().0.iter().enumerate() {
        let is_last = (idx + 1) * 4 == bytes.len();
        let v0 = b64_val(chunk[0])? as u32;
        let v1 = b64_val(chunk[1])? as u32;
        if chunk[2] == b'=' {
            if !is_last || chunk[3] != b'=' {
                return None;
            }
            let triple = (v0 << 18) | (v1 << 12);
            out.push(((triple >> 16) & 0xff) as u8);
        } else if chunk[3] == b'=' {
            if !is_last {
                return None;
            }
            let v2 = b64_val(chunk[2])? as u32;
            let triple = (v0 << 18) | (v1 << 12) | (v2 << 6);
            out.push(((triple >> 16) & 0xff) as u8);
            out.push(((triple >> 8) & 0xff) as u8);
        } else {
            let v2 = b64_val(chunk[2])? as u32;
            let v3 = b64_val(chunk[3])? as u32;
            let triple = (v0 << 18) | (v1 << 12) | (v2 << 6) | v3;
            out.push(((triple >> 16) & 0xff) as u8);
            out.push(((triple >> 8) & 0xff) as u8);
            out.push((triple & 0xff) as u8);
        }
    }
    Some(out)
}

/// Builds an OSC 52 copy escape sequence `\x1b]52;{c|p};{b64}\x1b\\`.
pub(crate) fn build_copy_sequence(target: ClipboardTarget, text: &str) -> String {
    format!(
        "\x1b]52;{};{}\x1b\\",
        target.code(),
        base64_encode(text.as_bytes())
    )
}

/// Builds an OSC 52 paste query escape sequence `\x1b]52;{c|p};?\x1b\\`.
pub(crate) fn build_paste_request(target: ClipboardTarget) -> String {
    format!("\x1b]52;{};?\x1b\\", target.code())
}

/// Parses an OSC 52 paste response matching `\x1b]52;\w?;([A-Za-z0-9+/=]*)`
/// and returns the decoded clipboard contents. Bytes that are not UTF-8 become
/// U+FFFD, so a binary clipboard still answers the paste instead of timing out.
pub(crate) fn parse_paste_response(seq: &str) -> Option<String> {
    let start = seq.find("\x1b]52;")?;
    let rest = &seq[start + 5..];
    let bytes = rest.as_bytes();
    let payload_start = if bytes.first() == Some(&b';') {
        1
    } else if bytes.len() >= 2 && bytes[0].is_ascii_alphanumeric() && bytes[1] == b';' {
        2
    } else {
        return None;
    };
    let payload_rest = &rest[payload_start..];
    let payload_len = payload_rest
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
        .count();
    let decoded = base64_decode(&payload_rest[..payload_len])?;
    Some(String::from_utf8_lossy(&decoded).into_owned())
}

/// Registers the `nvim.osc52` augroup with `UIEnter` and `UILeave` autocmds.
pub(crate) fn register<H: PluginHost>(host: &mut H) {
    host.create_augroup(AUGROUP, true);

    host.create_autocmd(AutocmdSpec {
        group: AUGROUP.to_string(),
        events: vec!["UIEnter".to_string()],
        patterns: Vec::new(),
        buffer: None,
        nested: false,
        once: false,
        desc: Some("Enable OSC 52 feature flag if a supporting TUI is attached".to_string()),
        callback_id: "osc52.ui_enter".to_string(),
    });

    host.create_autocmd(AutocmdSpec {
        group: AUGROUP.to_string(),
        events: vec!["UILeave".to_string()],
        patterns: Vec::new(),
        buffer: None,
        nested: false,
        once: false,
        desc: Some("Reset OSC 52 feature flag if no TUIs are attached".to_string()),
        callback_id: "osc52.ui_leave".to_string(),
    });
}

#[cfg(test)]
mod tests {
    use super::super::test_support::MockPluginEnv;
    use super::*;

    #[test]
    fn register_creates_augroup_and_ui_autocmds() {
        let mut host = MockPluginEnv::default();
        register(&mut host);
        assert_eq!(host.augroups, vec![(AUGROUP.to_string(), true)]);
        assert_eq!(host.autocmds.len(), 2);
        assert_eq!(host.autocmds[0].events, vec!["UIEnter"]);
        assert_eq!(host.autocmds[1].events, vec!["UILeave"]);
    }

    #[test]
    fn da1_response_detection() {
        assert_eq!(da1_supports_osc52("\x1b[?62;4;52c"), Some(true));
        assert_eq!(da1_supports_osc52("\x1b[?62;4c"), Some(false));
        assert_eq!(da1_supports_osc52("\x1b[62;52c"), None);
        assert_eq!(da1_supports_osc52("not-a-da1"), None);
    }

    #[test]
    fn xtgettcap_codec_and_ms_parsing() {
        assert_eq!(hex_encode(b"Ms"), "4d73");
        assert_eq!(hex_decode("4d73"), Some(b"Ms".to_vec()));
        assert_eq!(hex_decode("abc"), None);
        assert_eq!(build_xtgettcap_query(&["Ms"]), "\x1bP+q4d73\x1b\\");

        // \E]52;%p1%s;%p2%s\007 encoded in hex
        let val_hex = hex_encode(br"\E]52;%p1%s;%p2%s\7");
        let resp = format!("\x1bP1+r4d73={val_hex}\x1b\\");
        let (cap, decoded) = parse_xtgettcap_response(&resp).expect("valid Ms response");
        assert_eq!(cap, "Ms");
        assert_eq!(decoded.as_deref(), Some("\x1b]52;%s;%s\x07"));
        assert_eq!(xtgettcap_ms_supports_osc52(&resp), Some(true));

        let non_osc52 = format!("\x1bP1+r4d73={}", hex_encode(b"other"));
        assert_eq!(xtgettcap_ms_supports_osc52(&non_osc52), Some(false));
    }

    #[test]
    fn osc52_copy_and_paste_roundtrip() {
        let seq = build_copy_sequence(ClipboardTarget::Clipboard, "hello\nworld");
        assert_eq!(seq, "\x1b]52;c;aGVsbG8Kd29ybGQ=\x1b\\");
        assert_eq!(parse_paste_response(&seq), Some("hello\nworld".to_string()));

        let primary_req = build_paste_request(ClipboardTarget::Primary);
        assert_eq!(primary_req, "\x1b]52;p;?\x1b\\");

        // Empty selection name is allowed by `\x1b]52;\w?;...`
        assert_eq!(
            parse_paste_response("\x1b]52;;SGk=\x07"),
            Some("Hi".to_string())
        );
        assert_eq!(
            parse_paste_response("\x1b]52;c;\x1b\\"),
            Some(String::new())
        );
        assert_eq!(parse_paste_response("invalid"), None);
        // "\xff\xfe" is not UTF-8.
        assert_eq!(
            parse_paste_response("\x1b]52;c;//4=\x1b\\"),
            Some("\u{fffd}\u{fffd}".to_string())
        );
    }
}
