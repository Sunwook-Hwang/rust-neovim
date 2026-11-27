//! Pure terminal response parsers and OSC formatters from
//! `runtime/lua/vim/_core/defaults.lua` (L846-1106).

/// Arbitrary RGB probe triple sent in the SGR + DECRQSS truecolor check (`defaults.lua` L1020-1022).
pub(crate) const DECRQSS_PROBE_RGB: (u8, u8, u8) = (1, 2, 3);

/// OSC 11 background query followed by DSR status request (`defaults.lua` L970-972).
pub(crate) const OSC11_DSR_QUERY: &str = "\x1b]11;?\x07\x1b[5n";

/// Parses a 1..=4 hex-digit color component into a normalized intensity in `0.0..=1.0`
/// (`defaults.lua` L858-870).
///
/// Scales by `0xf`, `0xff`, `0xfff`, or `0xffff` according to the component's length.
pub(crate) fn parse_color(c: &str) -> Option<f64> {
    let len = c.len();
    if len == 0 || len > 4 || !c.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }

    let val = u32::from_str_radix(c, 16).ok()?;
    let max = (1u32 << (4 * len)) - 1;
    Some(f64::from(val) / f64::from(max))
}

fn is_valid_hex_component(s: &str) -> bool {
    !s.is_empty() && s.len() <= 4 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Parses an OSC 11 response in either format (`defaults.lua` L892-908):
/// - `\x1b]11;rgb:<r>/<g>/<b>`
/// - `\x1b]11;rgba:<r>/<g>/<b>/<a>`
///
/// Each component must be 1..=4 ASCII hex digits. Alpha is validated and ignored.
pub(crate) fn parse_osc11(resp: &str) -> Option<(&str, &str, &str)> {
    if let Some(body) = resp.strip_prefix("\x1b]11;rgb:") {
        let mut parts = body.split('/');
        let r = parts.next()?;
        let g = parts.next()?;
        let b = parts.next()?;
        if parts.next().is_some() {
            return None;
        }
        if is_valid_hex_component(r) && is_valid_hex_component(g) && is_valid_hex_component(b) {
            return Some((r, g, b));
        }
        return None;
    }

    if let Some(body) = resp.strip_prefix("\x1b]11;rgba:") {
        let mut parts = body.split('/');
        let r = parts.next()?;
        let g = parts.next()?;
        let b = parts.next()?;
        let a = parts.next()?;
        if parts.next().is_some() {
            return None;
        }
        if is_valid_hex_component(r)
            && is_valid_hex_component(g)
            && is_valid_hex_component(b)
            && is_valid_hex_component(a)
        {
            return Some((r, g, b));
        }
        return None;
    }

    None
}

/// Classifies a normalized RGB color as dark (`true`) or light (`false`) using
/// Rec. 601 luma (`0.299 * r + 0.587 * g + 0.114 * b < 0.5`, `defaults.lua` L940-941).
pub(crate) fn is_dark_rgb(r: f64, g: f64, b: f64) -> bool {
    (0.299 * r) + (0.587 * g) + (0.114 * b) < 0.5
}

/// How the DECRQSS truecolor `TermResponse` callback treats a response (`defaults.lua` L1024-1065).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DecrqssVerdict {
    /// Not a usable DECRQSS SGR reply: keep waiting (Lua returns `nil`/`false`).
    Ignore,
    /// A DECRQSS SGR reply without the probed color: stop waiting (Lua returns `true`).
    Mismatch,
    /// The reply echoes the probed RGB triple: enable 'termguicolors' and stop waiting.
    Truecolor,
}

/// Classifies a DECRQSS SGR response against the probed 24-bit background RGB triple
/// (`defaults.lua` L1029-1065).
pub(crate) fn decrqss_truecolor_verdict(resp: &str, r: u8, g: u8, b: u8) -> DecrqssVerdict {
    let Some(interior) = resp
        .strip_prefix("\x1bP1$r")
        .and_then(|s| s.strip_suffix('m'))
    else {
        return DecrqssVerdict::Ignore;
    };
    if interior.is_empty()
        || !interior
            .bytes()
            .all(|ch| ch.is_ascii_digit() || ch == b';' || ch == b':')
    {
        return DecrqssVerdict::Ignore;
    }

    let attrs: Vec<&str> = interior.split(';').collect();
    if attrs.len() != 1 && !(attrs.len() == 2 && attrs[0] == "0") {
        return DecrqssVerdict::Ignore;
    }

    let Some(sgr) = attrs.last().and_then(|last| last.strip_prefix("48:2:")) else {
        return DecrqssVerdict::Ignore;
    };
    if sgr.is_empty() || !sgr.bytes().all(|ch| ch.is_ascii_digit() || ch == b':') {
        return DecrqssVerdict::Ignore;
    }

    let params: Vec<&str> = sgr.split(':').collect();
    let valid_len =
        params.len() == 3 || (params.len() == 4 && (params[0].is_empty() || params[0] == "1"));
    if !valid_len {
        return DecrqssVerdict::Mismatch;
    }

    let n = params.len();
    let parse_u8 = |s: &str| -> Option<u8> {
        if s.is_empty() || !s.bytes().all(|ch| ch.is_ascii_digit()) {
            return None;
        }
        s.parse::<u8>().ok()
    };

    if parse_u8(params[n - 3]) == Some(r)
        && parse_u8(params[n - 2]) == Some(g)
        && parse_u8(params[n - 1]) == Some(b)
    {
        DecrqssVerdict::Truecolor
    } else {
        DecrqssVerdict::Mismatch
    }
}

/// SGR reset + 24-bit background probe followed by the DECRQSS SGR request (`defaults.lua` L1067-1072).
pub(crate) fn decrqss_probe_query() -> String {
    let (r, g, b) = DECRQSS_PROBE_RGB;
    format!("\x1b[0m\x1b[48;2;{r};{g};{b}m\x1bP$qm\x1b\\")
}

/// XTGETTCAP query for `caps`, hex-encoded upper case and `;`-separated (`tty.lua` query).
pub(crate) fn xtgettcap_query(caps: &[&str]) -> String {
    let encoded: Vec<String> = caps.iter().map(|cap| hex_encode(cap)).collect();
    format!("\x1bP+q{}\x1b\\", encoded.join(";"))
}

/// Capability name from an XTGETTCAP reply `\x1bP1+r<hex>...` (`tty.lua` query callback).
pub(crate) fn parse_xtgettcap_reply(resp: &str) -> Option<String> {
    let rest = resp.strip_prefix("\x1bP1+r")?;
    let hex_len = rest.bytes().take_while(u8::is_ascii_hexdigit).count();
    hex_decode(&rest[..hex_len])
}

fn hex_encode(s: &str) -> String {
    s.bytes().map(|b| format!("{b:02X}")).collect()
}

fn hex_decode(hex: &str) -> Option<String> {
    if hex.is_empty() || !hex.len().is_multiple_of(2) {
        return None;
    }
    let bytes = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).ok())
        .collect::<Option<Vec<u8>>>()?;
    String::from_utf8(bytes).ok()
}

/// Formats an OSC 9;4 native terminal progress sequence (`defaults.lua` L1099-1103).
///
/// - `Some(percent)` -> `"\x1b]9;4;1;<percent>\x1b\\"` (running)
/// - `None` -> `"\x1b]9;4;0;0\x1b\\"` (cleared/idle)
pub(crate) fn format_osc_progress(percent: Option<i64>) -> String {
    match percent {
        Some(p) => format!("\x1b]9;4;1;{p}\x1b\\"),
        None => "\x1b]9;4;0;0\x1b\\".to_string(),
    }
}
