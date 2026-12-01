//! Bulk JSON theme snapshot parser and highlight applier for Steel/rvim.
//!
//! Replaces 55k+ LOC of Lua theme data tables with direct Rust JSON parsing and
//! bulk `nvim_set_hl` application, avoiding per-group scripting FFI overhead.
//!
//! Parsing and validation are 100% safe Rust with zero external crate dependencies.
//! Editor mutation (`apply_theme_snapshot`) bridges directly to `api::vim::nvim_set_hl`
//! and `api::vim::nvim_set_var` with explicit `SAFETY` contracts.

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;

use crate::decoration::{ApiData, ApiDict, ApiError, ApiObject, ApiPair, ApiString};
use crate::highlight::core::dictionary::KeyHighlight;
use crate::highlight::core::retired::MASKS;

/// Errors returned while parsing or applying a JSON theme snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeJsonError {
    pub message: String,
}

impl ThemeJsonError {
    fn new(msg: impl Into<String>) -> Self {
        Self {
            message: msg.into(),
        }
    }
}

impl fmt::Display for ThemeJsonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ThemeJsonError {}

/// An RGB color value in a JSON theme highlight definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ColorValue {
    Rgb(i64),
    Name(String),
    None,
}

/// A cterm color value in a JSON theme highlight definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CtermColor {
    Index(i64),
    Name(String),
    None,
}

/// Optional `cterm` boolean attributes nested inside a highlight spec.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CtermAttrs {
    pub bold: Option<bool>,
    pub standout: Option<bool>,
    pub strikethrough: Option<bool>,
    pub underline: Option<bool>,
    pub undercurl: Option<bool>,
    pub underdouble: Option<bool>,
    pub underdotted: Option<bool>,
    pub underdashed: Option<bool>,
    pub italic: Option<bool>,
    pub reverse: Option<bool>,
    pub altfont: Option<bool>,
    pub dim: Option<bool>,
    pub blink: Option<bool>,
    pub conceal: Option<bool>,
    pub overline: Option<bool>,
    pub nocombine: Option<bool>,
}

/// Parsed highlight group attributes corresponding 1:1 to `nvim_set_hl` opts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HighlightSpec {
    pub fg: Option<ColorValue>,
    pub bg: Option<ColorValue>,
    pub sp: Option<ColorValue>,
    pub ctermfg: Option<CtermColor>,
    pub ctermbg: Option<CtermColor>,
    pub blend: Option<i64>,
    pub link: Option<String>,
    pub reverse: Option<bool>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub undercurl: Option<bool>,
    pub underdouble: Option<bool>,
    pub underdotted: Option<bool>,
    pub underdashed: Option<bool>,
    pub standout: Option<bool>,
    pub strikethrough: Option<bool>,
    pub altfont: Option<bool>,
    pub dim: Option<bool>,
    pub blink: Option<bool>,
    pub conceal: Option<bool>,
    pub overline: Option<bool>,
    pub fg_indexed: Option<bool>,
    pub bg_indexed: Option<bool>,
    pub nocombine: Option<bool>,
    pub default: Option<bool>,
    pub fallback: Option<bool>,
    pub cterm: Option<CtermAttrs>,
}

/// A complete parsed JSON theme snapshot.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ThemeSnapshot {
    pub name: Option<String>,
    pub background: Option<String>,
    pub terminal: BTreeMap<u8, String>,
    pub highlights: Vec<(String, HighlightSpec)>,
}

// ---------------------------------------------------------------------------
// Zero-dependency RFC 8259 JSON parser (safe Rust)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum JsonVal {
    Null,
    Bool(bool),
    Int(i64),
    Str(String),
    Obj(Vec<(String, JsonVal)>),
    Arr(Vec<JsonVal>),
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            bytes: input.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() {
            match self.bytes[self.pos] {
                b' ' | b'\t' | b'\n' | b'\r' => self.pos += 1,
                _ => break,
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn err(&self, msg: &str) -> ThemeJsonError {
        ThemeJsonError::new(format!("theme JSON error at byte {}: {}", self.pos, msg))
    }

    fn parse_value(&mut self) -> Result<JsonVal, ThemeJsonError> {
        self.skip_ws();
        match self.peek() {
            Some(b'{') => self.parse_object(),
            Some(b'[') => self.parse_array(),
            Some(b'"') => self.parse_string().map(JsonVal::Str),
            Some(b't') => self.parse_literal(b"true", JsonVal::Bool(true)),
            Some(b'f') => self.parse_literal(b"false", JsonVal::Bool(false)),
            Some(b'n') => self.parse_literal(b"null", JsonVal::Null),
            Some(b'-' | b'0'..=b'9') => self.parse_int().map(JsonVal::Int),
            Some(ch) => Err(self.err(&format!("unexpected byte 0x{:02x}", ch))),
            None => Err(self.err("unexpected EOF")),
        }
    }

    fn parse_literal(&mut self, expected: &[u8], val: JsonVal) -> Result<JsonVal, ThemeJsonError> {
        if self.bytes[self.pos..].starts_with(expected) {
            self.pos += expected.len();
            Ok(val)
        } else {
            Err(self.err("invalid literal"))
        }
    }

    fn parse_int(&mut self) -> Result<i64, ThemeJsonError> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        let digits_start = self.pos;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.pos += 1;
        }
        if self.pos == digits_start {
            return Err(self.err("expected integer digits"));
        }
        if matches!(self.peek(), Some(b'.' | b'e' | b'E')) {
            return Err(self.err("floating-point numbers are not supported in theme JSON"));
        }
        let slice = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| self.err("invalid UTF-8 in integer"))?;
        slice
            .parse::<i64>()
            .map_err(|_| self.err("integer out of i64 range"))
    }

    fn parse_hex4(&mut self) -> Result<u16, ThemeJsonError> {
        if self.pos + 4 > self.bytes.len() {
            return Err(self.err("truncated \\u escape"));
        }
        let hex = std::str::from_utf8(&self.bytes[self.pos..self.pos + 4])
            .map_err(|_| self.err("invalid UTF-8 in \\u escape"))?;
        self.pos += 4;
        u16::from_str_radix(hex, 16).map_err(|_| self.err("invalid hex in \\u escape"))
    }

    fn parse_string(&mut self) -> Result<String, ThemeJsonError> {
        if self.peek() != Some(b'"') {
            return Err(self.err("expected '\"'"));
        }
        self.pos += 1;
        let mut out = String::new();
        let mut chunk_start = self.pos;
        while self.pos < self.bytes.len() {
            match self.bytes[self.pos] {
                b'"' => {
                    let tail = std::str::from_utf8(&self.bytes[chunk_start..self.pos])
                        .map_err(|_| self.err("invalid UTF-8 in string"))?;
                    out.push_str(tail);
                    self.pos += 1;
                    return Ok(out);
                }
                b'\\' => {
                    let head = std::str::from_utf8(&self.bytes[chunk_start..self.pos])
                        .map_err(|_| self.err("invalid UTF-8 in string"))?;
                    out.push_str(head);
                    self.pos += 1;
                    let esc = self.peek().ok_or_else(|| self.err("unterminated escape"))?;
                    self.pos += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000C}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let code = self.parse_hex4()?;
                            if (0xD800..=0xDBFF).contains(&code) {
                                if !self.bytes[self.pos..].starts_with(b"\\u") {
                                    return Err(self.err("missing low surrogate"));
                                }
                                self.pos += 2;
                                let low = self.parse_hex4()?;
                                if !(0xDC00..=0xDFFF).contains(&low) {
                                    return Err(self.err("invalid low surrogate"));
                                }
                                let cp = 0x10000
                                    + (((code as u32 - 0xD800) << 10) | (low as u32 - 0xDC00));
                                let ch = char::from_u32(cp)
                                    .ok_or_else(|| self.err("invalid unicode scalar"))?;
                                out.push(ch);
                            } else {
                                let ch = char::from_u32(code as u32)
                                    .ok_or_else(|| self.err("unpaired surrogate"))?;
                                out.push(ch);
                            }
                        }
                        _ => return Err(self.err("invalid escape sequence")),
                    }
                    chunk_start = self.pos;
                }
                0x00..=0x1F => return Err(self.err("unescaped control character in string")),
                _ => self.pos += 1,
            }
        }
        Err(self.err("unterminated string"))
    }

    fn parse_object(&mut self) -> Result<JsonVal, ThemeJsonError> {
        self.pos += 1; // '{'
        self.skip_ws();
        let mut entries = Vec::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonVal::Obj(entries));
        }
        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err(self.err("expected ':' after object key"));
            }
            self.pos += 1;
            let val = self.parse_value()?;
            entries.push((key, val));
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(JsonVal::Obj(entries));
                }
                _ => return Err(self.err("expected ',' or '}' in object")),
            }
        }
    }

    fn parse_array(&mut self) -> Result<JsonVal, ThemeJsonError> {
        self.pos += 1; // '['
        self.skip_ws();
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonVal::Arr(items));
        }
        loop {
            let val = self.parse_value()?;
            items.push(val);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(JsonVal::Arr(items));
                }
                _ => return Err(self.err("expected ',' or ']' in array")),
            }
        }
    }
}

fn parse_color(val: JsonVal, key: &str) -> Result<ColorValue, ThemeJsonError> {
    match val {
        JsonVal::Int(n) if (0..=0xFFFFFF).contains(&n) => Ok(ColorValue::Rgb(n)),
        JsonVal::Str(s) => {
            if s.is_empty() || s.eq_ignore_ascii_case("NONE") {
                Ok(ColorValue::None)
            } else if let Some(hex) = s.strip_prefix('#') {
                if hex.len() == 6 {
                    let n = i64::from_str_radix(hex, 16).map_err(|_| {
                        ThemeJsonError::new(format!("invalid hex color for '{key}': {s}"))
                    })?;
                    Ok(ColorValue::Rgb(n))
                } else {
                    Err(ThemeJsonError::new(format!(
                        "invalid hex color for '{key}': {s}"
                    )))
                }
            } else {
                Ok(ColorValue::Name(s))
            }
        }
        _ => Err(ThemeJsonError::new(format!(
            "invalid color value for '{key}'"
        ))),
    }
}

fn parse_cterm_color(val: JsonVal, key: &str) -> Result<CtermColor, ThemeJsonError> {
    match val {
        JsonVal::Int(n) if (0..=255).contains(&n) => Ok(CtermColor::Index(n)),
        JsonVal::Str(s) => {
            if s.is_empty() || s.eq_ignore_ascii_case("NONE") {
                Ok(CtermColor::None)
            } else {
                Ok(CtermColor::Name(s))
            }
        }
        _ => Err(ThemeJsonError::new(format!(
            "invalid cterm color for '{key}'"
        ))),
    }
}

fn expect_bool(val: JsonVal, key: &str) -> Result<bool, ThemeJsonError> {
    match val {
        JsonVal::Bool(b) => Ok(b),
        _ => Err(ThemeJsonError::new(format!("expected boolean for '{key}'"))),
    }
}

fn parse_cterm(entries: Vec<(String, JsonVal)>) -> Result<CtermAttrs, ThemeJsonError> {
    let mut out = CtermAttrs::default();
    for (k, v) in entries {
        let b = expect_bool(v, &k)?;
        match k.as_str() {
            "bold" => out.bold = Some(b),
            "standout" => out.standout = Some(b),
            "strikethrough" => out.strikethrough = Some(b),
            "underline" => out.underline = Some(b),
            "undercurl" => out.undercurl = Some(b),
            "underdouble" => out.underdouble = Some(b),
            "underdotted" => out.underdotted = Some(b),
            "underdashed" => out.underdashed = Some(b),
            "italic" => out.italic = Some(b),
            "reverse" => out.reverse = Some(b),
            "altfont" => out.altfont = Some(b),
            "dim" => out.dim = Some(b),
            "blink" => out.blink = Some(b),
            "conceal" => out.conceal = Some(b),
            "overline" => out.overline = Some(b),
            "nocombine" => out.nocombine = Some(b),
            other => {
                return Err(ThemeJsonError::new(format!(
                    "unknown cterm attribute '{other}'"
                )));
            }
        }
    }
    Ok(out)
}

fn parse_highlight_spec(entries: Vec<(String, JsonVal)>) -> Result<HighlightSpec, ThemeJsonError> {
    let mut spec = HighlightSpec::default();
    for (k, v) in entries {
        match k.as_str() {
            "fg" | "foreground" => spec.fg = Some(parse_color(v, &k)?),
            "bg" | "background" => spec.bg = Some(parse_color(v, &k)?),
            "sp" | "special" => spec.sp = Some(parse_color(v, &k)?),
            "ctermfg" => spec.ctermfg = Some(parse_cterm_color(v, &k)?),
            "ctermbg" => spec.ctermbg = Some(parse_cterm_color(v, &k)?),
            "blend" => match v {
                JsonVal::Int(n) if (0..=100).contains(&n) => spec.blend = Some(n),
                _ => return Err(ThemeJsonError::new("blend must be an integer in 0..=100")),
            },
            "link" => match v {
                JsonVal::Str(s) => spec.link = Some(s),
                _ => return Err(ThemeJsonError::new("link must be a string")),
            },
            "reverse" => spec.reverse = Some(expect_bool(v, &k)?),
            "bold" => spec.bold = Some(expect_bool(v, &k)?),
            "italic" => spec.italic = Some(expect_bool(v, &k)?),
            "underline" => spec.underline = Some(expect_bool(v, &k)?),
            "undercurl" => spec.undercurl = Some(expect_bool(v, &k)?),
            "underdouble" => spec.underdouble = Some(expect_bool(v, &k)?),
            "underdotted" => spec.underdotted = Some(expect_bool(v, &k)?),
            "underdashed" => spec.underdashed = Some(expect_bool(v, &k)?),
            "standout" => spec.standout = Some(expect_bool(v, &k)?),
            "strikethrough" => spec.strikethrough = Some(expect_bool(v, &k)?),
            "altfont" => spec.altfont = Some(expect_bool(v, &k)?),
            "dim" => spec.dim = Some(expect_bool(v, &k)?),
            "blink" => spec.blink = Some(expect_bool(v, &k)?),
            "conceal" => spec.conceal = Some(expect_bool(v, &k)?),
            "overline" => spec.overline = Some(expect_bool(v, &k)?),
            "fg_indexed" => spec.fg_indexed = Some(expect_bool(v, &k)?),
            "bg_indexed" => spec.bg_indexed = Some(expect_bool(v, &k)?),
            "nocombine" => spec.nocombine = Some(expect_bool(v, &k)?),
            "default" => spec.default = Some(expect_bool(v, &k)?),
            "fallback" => spec.fallback = Some(expect_bool(v, &k)?),
            "cterm" => match v {
                JsonVal::Obj(ct) => spec.cterm = Some(parse_cterm(ct)?),
                _ => return Err(ThemeJsonError::new("cterm must be an object")),
            },
            other => {
                return Err(ThemeJsonError::new(format!(
                    "unknown highlight attribute '{other}'"
                )));
            }
        }
    }
    Ok(spec)
}

/// Parse a JSON theme snapshot string into a validated [`ThemeSnapshot`].
pub fn parse_theme_json(input: &str) -> Result<ThemeSnapshot, ThemeJsonError> {
    let mut parser = Parser::new(input);
    let root = parser.parse_value()?;
    parser.skip_ws();
    if parser.pos != parser.bytes.len() {
        return Err(parser.err("trailing data after JSON root"));
    }
    let entries = match root {
        JsonVal::Obj(e) => e,
        _ => return Err(ThemeJsonError::new("theme JSON root must be an object")),
    };
    let mut snapshot = ThemeSnapshot::default();
    for (k, v) in entries {
        match k.as_str() {
            "name" => match v {
                JsonVal::Str(s) => snapshot.name = Some(s),
                _ => return Err(ThemeJsonError::new("'name' must be a string")),
            },
            "background" => match v {
                JsonVal::Str(s) if s == "dark" || s == "light" => snapshot.background = Some(s),
                _ => {
                    return Err(ThemeJsonError::new(
                        "'background' must be \"dark\" or \"light\"",
                    ));
                }
            },
            "terminal" => match v {
                JsonVal::Obj(term_entries) => {
                    for (tk, tv) in term_entries {
                        let idx: u8 = tk.parse().map_err(|_| {
                            ThemeJsonError::new(format!("invalid terminal index '{tk}'"))
                        })?;
                        if idx > 15 {
                            return Err(ThemeJsonError::new(format!(
                                "terminal index {idx} out of range 0..=15"
                            )));
                        }
                        match tv {
                            JsonVal::Str(color) => {
                                snapshot.terminal.insert(idx, color);
                            }
                            _ => {
                                return Err(ThemeJsonError::new(format!(
                                    "terminal[{idx}] must be a string"
                                )));
                            }
                        }
                    }
                }
                _ => return Err(ThemeJsonError::new("'terminal' must be an object")),
            },
            "highlights" => match v {
                JsonVal::Obj(hl_entries) => {
                    snapshot.highlights.reserve(hl_entries.len());
                    for (group, spec_val) in hl_entries {
                        let spec_obj = match spec_val {
                            JsonVal::Obj(o) => o,
                            _ => {
                                return Err(ThemeJsonError::new(format!(
                                    "highlight '{group}' must be an object"
                                )));
                            }
                        };
                        snapshot
                            .highlights
                            .push((group, parse_highlight_spec(spec_obj)?));
                    }
                }
                _ => return Err(ThemeJsonError::new("'highlights' must be an object")),
            },
            _ => {}
        }
    }
    Ok(snapshot)
}

/// Read and parse a JSON theme snapshot file from disk.
pub fn parse_theme_json_file(path: &Path) -> Result<ThemeSnapshot, ThemeJsonError> {
    let raw = std::fs::read_to_string(path)
        .map_err(|e| ThemeJsonError::new(format!("failed to read {}: {}", path.display(), e)))?;
    parse_theme_json(&raw)
}

// ---------------------------------------------------------------------------
// KeyHighlight builder + bulk editor applier
// ---------------------------------------------------------------------------

fn api_int(v: i64) -> ApiObject {
    ApiObject {
        kind: 2,
        data: ApiData { integer: v },
    }
}

fn api_bool(v: bool) -> ApiObject {
    ApiObject {
        kind: 1,
        data: ApiData { boolean: v },
    }
}

/// Construct a NUL-terminated `ApiString` pointing into `buf` (which MUST end with `\0`).
fn api_str_from_nul(buf: &[u8]) -> ApiString {
    debug_assert!(buf.last() == Some(&0));
    ApiString {
        data: buf.as_ptr().cast_mut(),
        size: buf.len() - 1,
    }
}

fn api_str_obj(buf: &[u8]) -> ApiObject {
    ApiObject {
        kind: 4,
        data: ApiData {
            string: api_str_from_nul(buf),
        },
    }
}

/// Scratch buffers keeping NUL-terminated strings and `cterm` pairs alive across
/// a single `nvim_set_hl` call.
struct HlScratch {
    fg_buf: Vec<u8>,
    bg_buf: Vec<u8>,
    sp_buf: Vec<u8>,
    ctermfg_buf: Vec<u8>,
    ctermbg_buf: Vec<u8>,
    cterm_pairs: Vec<ApiPair>,
}

impl HlScratch {
    fn new() -> Self {
        Self {
            fg_buf: Vec::new(),
            bg_buf: Vec::new(),
            sp_buf: Vec::new(),
            ctermfg_buf: Vec::new(),
            ctermbg_buf: Vec::new(),
            cterm_pairs: Vec::new(),
        }
    }
}

fn fill_nul(buf: &mut Vec<u8>, s: &str) {
    buf.clear();
    buf.extend_from_slice(s.as_bytes());
    buf.push(0);
}

fn color_to_obj(c: &ColorValue, buf: &mut Vec<u8>) -> ApiObject {
    match c {
        ColorValue::Rgb(n) => api_int(*n),
        ColorValue::Name(s) => {
            fill_nul(buf, s);
            api_str_obj(buf)
        }
        ColorValue::None => {
            fill_nul(buf, "NONE");
            api_str_obj(buf)
        }
    }
}

fn cterm_color_to_obj(c: &CtermColor, buf: &mut Vec<u8>) -> ApiObject {
    match c {
        CtermColor::Index(n) => api_int(*n),
        CtermColor::Name(s) => {
            fill_nul(buf, s);
            api_str_obj(buf)
        }
        CtermColor::None => {
            fill_nul(buf, "NONE");
            api_str_obj(buf)
        }
    }
}

/// Build a [`KeyHighlight`] from a [`HighlightSpec`], using `MASKS` indices matching
/// `crates/core/src/highlight/core/retired.rs`.
fn build_key_highlight<F>(
    spec: &HighlightSpec,
    scratch: &mut HlScratch,
    mut resolve_link: F,
) -> KeyHighlight
where
    F: FnMut(&str) -> i64,
{
    // SAFETY: `KeyHighlight` is a `#[repr(C)]` POD struct of bools, ints, and ApiObject unions;
    // zeroed representation is the standard empty keydict state expected by `dict2hlattrs`.
    let mut kh: KeyHighlight = unsafe { core::mem::zeroed() };

    let mut set_flag = |mask_idx: usize, val: Option<bool>, target: &mut bool| {
        if let Some(b) = val {
            kh.present |= MASKS[mask_idx];
            *target = b;
        }
    };

    // Indices 0..19 match `retired::MASKS` order:
    // reverse bold italic underline undercurl underdouble underdotted underdashed standout
    // strikethrough altfont dim blink conceal overline fg_indexed bg_indexed nocombine default
    set_flag(0, spec.reverse, &mut kh.reverse);
    set_flag(1, spec.bold, &mut kh.bold);
    set_flag(2, spec.italic, &mut kh.italic);
    set_flag(3, spec.underline, &mut kh.underline);
    set_flag(4, spec.undercurl, &mut kh.undercurl);
    set_flag(5, spec.underdouble, &mut kh.underdouble);
    set_flag(6, spec.underdotted, &mut kh.underdotted);
    set_flag(7, spec.underdashed, &mut kh.underdashed);
    set_flag(8, spec.standout, &mut kh.standout);
    set_flag(9, spec.strikethrough, &mut kh.strikethrough);
    set_flag(10, spec.altfont, &mut kh.altfont);
    set_flag(11, spec.dim, &mut kh.dim);
    set_flag(12, spec.blink, &mut kh.blink);
    set_flag(13, spec.conceal, &mut kh.conceal);
    set_flag(14, spec.overline, &mut kh.overline);
    set_flag(15, spec.fg_indexed, &mut kh.fg_indexed);
    set_flag(16, spec.bg_indexed, &mut kh.bg_indexed);
    set_flag(17, spec.nocombine, &mut kh.nocombine);
    set_flag(18, spec.default, &mut kh.default);

    // 19=fg, 21=bg, 23=sp, 25=blend, 26=link, 28=cterm, 29=ctermfg, 30=ctermbg, 31=fallback
    if let Some(fg) = &spec.fg {
        kh.present |= MASKS[19];
        kh.fg = color_to_obj(fg, &mut scratch.fg_buf);
    }
    if let Some(bg) = &spec.bg {
        kh.present |= MASKS[21];
        kh.bg = color_to_obj(bg, &mut scratch.bg_buf);
    }
    if let Some(sp) = &spec.sp {
        kh.present |= MASKS[23];
        kh.sp = color_to_obj(sp, &mut scratch.sp_buf);
    }
    if let Some(blend) = spec.blend {
        kh.present |= MASKS[25];
        kh.blend = blend;
    }
    if let Some(link_name) = &spec.link {
        kh.present |= MASKS[26];
        kh.link = resolve_link(link_name);
    }
    if let Some(ct) = &spec.cterm {
        scratch.cterm_pairs.clear();
        let pairs: [(&[u8], Option<bool>); 16] = [
            (b"bold\0", ct.bold),
            (b"standout\0", ct.standout),
            (b"strikethrough\0", ct.strikethrough),
            (b"underline\0", ct.underline),
            (b"undercurl\0", ct.undercurl),
            (b"underdouble\0", ct.underdouble),
            (b"underdotted\0", ct.underdotted),
            (b"underdashed\0", ct.underdashed),
            (b"italic\0", ct.italic),
            (b"reverse\0", ct.reverse),
            (b"altfont\0", ct.altfont),
            (b"dim\0", ct.dim),
            (b"blink\0", ct.blink),
            (b"conceal\0", ct.conceal),
            (b"overline\0", ct.overline),
            (b"nocombine\0", ct.nocombine),
        ];
        for (k_bytes, val) in pairs {
            if let Some(b) = val {
                scratch.cterm_pairs.push(ApiPair {
                    key: api_str_from_nul(k_bytes),
                    value: api_bool(b),
                });
            }
        }
        kh.present |= MASKS[28];
        kh.cterm = ApiDict {
            size: scratch.cterm_pairs.len(),
            capacity: scratch.cterm_pairs.capacity(),
            items: scratch.cterm_pairs.as_mut_ptr(),
        };
    }
    if let Some(ctermfg) = &spec.ctermfg {
        kh.present |= MASKS[29];
        kh.ctermfg = cterm_color_to_obj(ctermfg, &mut scratch.ctermfg_buf);
    }
    if let Some(ctermbg) = &spec.ctermbg {
        kh.present |= MASKS[30];
        kh.ctermbg = cterm_color_to_obj(ctermbg, &mut scratch.ctermbg_buf);
    }
    if let Some(fb) = spec.fallback {
        kh.present |= MASKS[31];
        kh.fallback = fb;
    }

    kh
}

/// Apply all highlights (and terminal palette variables when `ns == 0`) from a parsed
/// [`ThemeSnapshot`] in one bulk Rust loop.
///
/// Returns the number of highlight groups applied.
///
/// # Safety
/// Must be called on the main editor thread after highlight tables and global variable
/// dictionaries have been initialized.
pub unsafe fn apply_theme_snapshot(
    ns: i64,
    snapshot: &ThemeSnapshot,
) -> Result<usize, ThemeJsonError> {
    let mut name_buf = Vec::new();
    let mut link_buf = Vec::new();
    let mut scratch = HlScratch::new();

    for (group, spec) in &snapshot.highlights {
        fill_nul(&mut name_buf, group);
        let mut kh = build_key_highlight(spec, &mut scratch, |link_name| {
            fill_nul(&mut link_buf, link_name);
            // SAFETY: `link_buf` is NUL-terminated and live for this call; main-thread contract
            // is upheld by the caller of `apply_theme_snapshot`.
            unsafe {
                crate::highlight_group::reovim_syn_check_group(
                    link_buf.as_ptr().cast_mut(),
                    link_buf.len() - 1,
                    &raw const crate::highlight_group::retired::reovim_highlight_group_host,
                ) as i64
            }
        });
        let mut err = ApiError {
            kind: -1,
            message: core::ptr::null_mut(),
        };
        // SAFETY: `name_buf` and `scratch` remain live for the duration of `nvim_set_hl`;
        // `err` is initialized to no-error (`kind == -1`).
        unsafe {
            crate::upcalls_l6_api::reovim_upcall_l6a_nvim_set_hl(
                0,
                ns,
                api_str_from_nul(&name_buf),
                &mut kh,
                (&mut err as *mut ApiError).cast(),
            );
        }
        if err.kind != -1 {
            let msg = if err.message.is_null() {
                format!("nvim_set_hl failed for '{group}' (kind={})", err.kind)
            } else {
                // SAFETY: `err.message` is a NUL-terminated error string owned by Neovim error ABI.
                let cstr = unsafe { core::ffi::CStr::from_ptr(err.message.cast()) };
                let text = format!(
                    "nvim_set_hl failed for '{group}': {}",
                    cstr.to_string_lossy()
                );
                // SAFETY: `err` was populated by `nvim_set_hl` and must be cleared once read.
                unsafe {
                    crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_api_clear_error_native(
                        (&mut err as *mut ApiError).cast(),
                    );
                }
                text
            };
            return Err(ThemeJsonError::new(msg));
        }
    }

    if ns == 0 {
        let mut var_buf = Vec::new();
        let mut val_buf = Vec::new();
        for (&idx, color) in &snapshot.terminal {
            fill_nul(&mut var_buf, &format!("terminal_color_{idx}"));
            fill_nul(&mut val_buf, color);
            let mut err = ApiError {
                kind: -1,
                message: core::ptr::null_mut(),
            };
            // SAFETY: `var_buf` and `val_buf` are NUL-terminated and live across `nvim_set_var`.
            unsafe {
                crate::upcalls_l6_api::reovim_upcall_l6a_nvim_set_var(
                    api_str_from_nul(&var_buf),
                    api_str_obj(&val_buf),
                    (&mut err as *mut ApiError).cast(),
                );
            }
            if err.kind != -1 {
                // SAFETY: clear error allocated by `nvim_set_var`.
                unsafe {
                    crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_api_clear_error_native(
                        (&mut err as *mut ApiError).cast(),
                    );
                }
            }
        }
    }

    Ok(snapshot.highlights.len())
}

/// Parse a JSON theme string and apply it in bulk to namespace `ns`.
///
/// # Safety
/// Same main-thread initialization contract as [`apply_theme_snapshot`].
pub unsafe fn apply_theme_json(ns: i64, json: &str) -> Result<usize, ThemeJsonError> {
    let snapshot = parse_theme_json(json)?;
    // SAFETY: forwarded from caller's main-thread contract.
    unsafe { apply_theme_snapshot(ns, &snapshot) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_theme_snapshot() {
        let json = r##"{
            "background": "dark",
            "name": "sample-dark",
            "terminal": { "0": "#000000", "15": "#ffffff" },
            "highlights": {
                "Normal": { "fg": 15790320, "bg": 1118481, "bold": true, "cterm": { "bold": true, "nocombine": true } },
                "Comment": { "fg": "#6c7086", "italic": true, "blend": 25 },
                "Title": { "link": "Function" },
                "Cleared": { "fg": "NONE", "ctermfg": "NONE" }
            }
        }"##;
        let snap = parse_theme_json(json).expect("valid JSON must parse");
        assert_eq!(snap.name.as_deref(), Some("sample-dark"));
        assert_eq!(snap.background.as_deref(), Some("dark"));
        assert_eq!(snap.terminal.get(&0).map(String::as_str), Some("#000000"));
        assert_eq!(snap.terminal.get(&15).map(String::as_str), Some("#ffffff"));
        assert_eq!(snap.highlights.len(), 4);
        assert_eq!(snap.highlights[0].0, "Normal");
        assert_eq!(snap.highlights[0].1.fg, Some(ColorValue::Rgb(15790320)));
        assert_eq!(snap.highlights[0].1.bold, Some(true));
        assert_eq!(
            snap.highlights[0]
                .1
                .cterm
                .as_ref()
                .and_then(|c| c.nocombine),
            Some(true)
        );
        assert_eq!(snap.highlights[1].1.fg, Some(ColorValue::Rgb(0x6c7086)));
        assert_eq!(snap.highlights[1].1.blend, Some(25));
        assert_eq!(snap.highlights[2].1.link.as_deref(), Some("Function"));
        assert_eq!(snap.highlights[3].1.fg, Some(ColorValue::None));
        assert_eq!(snap.highlights[3].1.ctermfg, Some(CtermColor::None));
    }

    #[test]
    fn builds_key_highlight_masks_accurately() {
        let spec = HighlightSpec {
            fg: Some(ColorValue::Rgb(0x112233)),
            bg: Some(ColorValue::Rgb(0x445566)),
            bold: Some(true),
            italic: Some(false),
            nocombine: Some(true),
            blend: Some(50),
            link: Some("Normal".to_string()),
            cterm: Some(CtermAttrs {
                bold: Some(true),
                ..Default::default()
            }),
            ..Default::default()
        };
        let mut scratch = HlScratch::new();
        let kh = build_key_highlight(&spec, &mut scratch, |name| {
            assert_eq!(name, "Normal");
            42
        });
        assert_ne!(kh.present & MASKS[1], 0); // bold
        assert_ne!(kh.present & MASKS[2], 0); // italic
        assert_ne!(kh.present & MASKS[17], 0); // nocombine
        assert_ne!(kh.present & MASKS[19], 0); // fg
        assert_ne!(kh.present & MASKS[21], 0); // bg
        assert_ne!(kh.present & MASKS[25], 0); // blend
        assert_ne!(kh.present & MASKS[26], 0); // link
        assert_ne!(kh.present & MASKS[28], 0); // cterm
        assert!(kh.bold);
        assert!(!kh.italic);
        assert!(kh.nocombine);
        assert_eq!(kh.blend, 50);
        assert_eq!(kh.link, 42);
        assert_eq!(kh.cterm.size, 1);
    }

    #[test]
    fn rejects_invalid_inputs() {
        assert!(parse_theme_json(r##"{"background": "neon"}"##).is_err());
        assert!(parse_theme_json(r##"{"highlights": {"A": {"blend": 101}}}"##).is_err());
        assert!(parse_theme_json(r##"{"highlights": {"A": {"fg": "#12345"}}}"##).is_err());
        assert!(parse_theme_json(r##"{"terminal": {"16": "#000000"}}"##).is_err());
        assert!(parse_theme_json(r##"{"highlights": {"A": {"unknown_key": true}}}"##).is_err());
        assert!(parse_theme_json(r##"{"name": "ok"} trailing"##).is_err());
    }

    #[test]
    fn parses_real_flash_json_themes_when_available() {
        let dir = Path::new("/Users/me/01_code/dotfiles/rvim/.config/rvim/themes/data");
        if !dir.is_dir() {
            return;
        }
        let mut count = 0usize;
        let mut total_groups = 0usize;
        for entry in std::fs::read_dir(dir).expect("read_dir") {
            let path = entry.expect("entry").path();
            if path.extension().and_then(|e| e.to_str()) == Some("json") {
                let snap = parse_theme_json_file(&path)
                    .unwrap_or_else(|e| panic!("failed on {}: {e}", path.display()));
                assert!(snap.name.is_some(), "missing name in {}", path.display());
                assert!(
                    matches!(snap.background.as_deref(), Some("dark" | "light")),
                    "missing background in {}",
                    path.display()
                );
                assert!(
                    !snap.highlights.is_empty(),
                    "empty highlights in {}",
                    path.display()
                );
                total_groups += snap.highlights.len();
                count += 1;
            }
        }
        assert!(count >= 51, "expected 51 FLASH themes, got {count}");
        assert!(
            total_groups > 10_000,
            "expected >10k total highlight groups"
        );
    }
}
