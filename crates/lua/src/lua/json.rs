// Ported from lua-cjson (https://github.com/openresty/lua-cjson) as vendored in Neovim.
//
// Copyright (c) 2010-2012  Mark Pulford <mark@kyne.com.au>
// Copyright (c) Neovim contributors
//
// Permission is hereby granted, free of charge, to any person obtaining
// a copy of this software and associated documentation files (the
// "Software"), to deal in the Software without restriction, including
// without limitation the rights to use, copy, modify, merge, publish,
// distribute, sublicense, and/or sell copies of the Software, and to
// permit persons to whom the Software is furnished to do so, subject to
// the following conditions:
//
// The above copyright notice and this permission notice shall be
// included in all copies or substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
// EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
// MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT.
// IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
// CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT,
// TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE
// SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.

//! Pure-Rust implementation of Neovim's `vim.json` (`lua-cjson`) module.

use core::cell::RefCell;
use core::fmt::Write as _;

use super::State;
use super::executor::retired::{nlua_get_empty_dict_ref, nlua_get_nil_ref, nlua_pushref};
use crate::ffi::luajit::{
    lua_call, lua_checkstack, lua_concat, lua_createtable, lua_error, lua_getfield,
    lua_getmetatable, lua_gettable, lua_gettop, lua_next, lua_objlen, lua_pushboolean,
    lua_pushcclosure, lua_pushinteger, lua_pushlstring, lua_pushnil, lua_pushnumber, lua_pushvalue,
    lua_rawequal, lua_rawgeti, lua_rawset, lua_rawseti, lua_setfield, lua_setmetatable, lua_settop,
    lua_toboolean, lua_tolstring, lua_tonumber, lua_type, luaL_checklstring, luaL_checktype,
    luaL_getmetafield, luaL_where,
};

const CJSON_MODNAME: &[u8] = b"cjson";
const CJSON_VERSION: &[u8] = b"2.1.0.11";

const DEFAULT_SPARSE_RATIO: usize = 2;
const DEFAULT_SPARSE_SAFE: usize = 10;
const DEFAULT_ENCODE_MAX_DEPTH: usize = 1000;
const DEFAULT_DECODE_MAX_DEPTH: usize = 1000;

const LUA_TNIL: i32 = 0;
const LUA_TBOOLEAN: i32 = 1;
const LUA_TLIGHTUSERDATA: i32 = 2;
const LUA_TNUMBER: i32 = 3;
const LUA_TSTRING: i32 = 4;
const LUA_TTABLE: i32 = 5;
const LUA_TFUNCTION: i32 = 6;
const LUA_TUSERDATA: i32 = 7;
const LUA_TTHREAD: i32 = 8;

fn lua_type_name(kind: i32) -> &'static str {
    match kind {
        LUA_TNIL => "nil",
        LUA_TBOOLEAN => "boolean",
        LUA_TLIGHTUSERDATA => "userdata",
        LUA_TNUMBER => "number",
        LUA_TSTRING => "string",
        LUA_TTABLE => "table",
        LUA_TFUNCTION => "function",
        LUA_TUSERDATA => "userdata",
        LUA_TTHREAD => "thread",
        _ => "no value",
    }
}

thread_local! {
    static ENCODE_BUF: RefCell<Vec<u8>> = RefCell::new(Vec::with_capacity(256));
}

#[inline]
unsafe fn lua_pop(state: *mut State, n: i32) {
    unsafe { lua_settop(state, -n - 1) };
}

/// Raise a Lua error the way lua-cjson's `luaL_error` does: `luaL_where(L, 1)`
/// position prefix, then the message (pushed with `lua_pushlstring`, so there is no
/// format-string risk). Callers must drop all local heap allocations before calling this.
unsafe fn raise_lua_error(state: *mut State, msg: &str) -> ! {
    unsafe {
        luaL_where(state, 1);
        lua_pushlstring(state, msg.as_ptr(), msg.len());
        lua_concat(state, 2);
        lua_error(state);
    }
    unreachable!("lua_error never returns")
}

// ============================================================================
// Pure-Rust number formatting (exact C `%.16g` / `fpconv_g_fmt` parity)
// ============================================================================

struct StackFmt<const N: usize> {
    buf: [u8; N],
    len: usize,
}

impl<const N: usize> StackFmt<N> {
    #[inline]
    const fn new() -> Self {
        Self {
            buf: [0; N],
            len: 0,
        }
    }

    #[inline]
    fn as_bytes(&self) -> &[u8] {
        &self.buf[..self.len]
    }
}

impl<const N: usize> core::fmt::Write for StackFmt<N> {
    #[inline]
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let bytes = s.as_bytes();
        let avail = N.saturating_sub(self.len);
        let n = bytes.len().min(avail);
        self.buf[self.len..self.len + n].copy_from_slice(&bytes[..n]);
        self.len += n;
        Ok(())
    }
}

#[inline]
fn push_i64_ascii(n: i64, out: &mut Vec<u8>) {
    let mut digits = [0u8; 20];
    let mut pos = digits.len();
    let neg = n < 0;
    let mut u = n.unsigned_abs();
    loop {
        pos -= 1;
        digits[pos] = b'0' + (u % 10) as u8;
        u /= 10;
        if u == 0 {
            break;
        }
    }
    if neg {
        pos -= 1;
        digits[pos] = b'-';
    }
    out.extend_from_slice(&digits[pos..]);
}

/// Format `num` with C `%.16g` semantics (16 significant digits, locale-independent `.`).
pub(crate) fn format_g16(num: f64, out: &mut Vec<u8>) {
    if num == 0.0 {
        if num.is_sign_negative() {
            out.extend_from_slice(b"-0");
        } else {
            out.push(b'0');
        }
        return;
    }

    // Fast path for exact integers with <= 16 decimal digits:
    // `%.16g` prints integers in [-(10^16 - 1), 10^16 - 1] without scientific notation.
    if num.fract() == 0.0 && num.abs() < 1e16 {
        push_i64_ascii(num as i64, out);
        return;
    }

    // Format with 16 significant digits in scientific notation: `[-]d.ddddddddddddddde±exp`.
    // Rust's `{:.15e}` uses round-half-to-even (matching glibc/Apple libc printf).
    let mut raw = StackFmt::<32>::new();
    let _ = write!(raw, "{:.15e}", num);
    let bytes = raw.as_bytes();

    let (neg, rest) = if bytes.first() == Some(&b'-') {
        (true, &bytes[1..])
    } else {
        (false, bytes)
    };

    let e_pos = rest.iter().position(|&b| b == b'e').expect("e in {:.15e}");
    let mantissa = &rest[..e_pos];
    let exp_str = core::str::from_utf8(&rest[e_pos + 1..]).expect("ascii exp");
    let exp: i32 = exp_str.parse().expect("valid exp");

    // Collect the 16 significant digits without the decimal point.
    let mut digits = [0u8; 16];
    let mut ndigits = 0usize;
    for &b in mantissa {
        if b != b'.' {
            digits[ndigits] = b;
            ndigits += 1;
        }
    }
    // Strip trailing zeros (standard `%g` behavior without `#`).
    while ndigits > 1 && digits[ndigits - 1] == b'0' {
        ndigits -= 1;
    }

    if neg {
        out.push(b'-');
    }

    if (-4..16).contains(&exp) {
        if exp < 0 {
            out.extend_from_slice(b"0.");
            for _ in 0..(-exp - 1) {
                out.push(b'0');
            }
            out.extend_from_slice(&digits[..ndigits]);
        } else {
            let int_len = (exp as usize) + 1;
            if int_len >= ndigits {
                out.extend_from_slice(&digits[..ndigits]);
                for _ in 0..(int_len - ndigits) {
                    out.push(b'0');
                }
            } else {
                out.extend_from_slice(&digits[..int_len]);
                out.push(b'.');
                out.extend_from_slice(&digits[int_len..ndigits]);
            }
        }
    } else {
        out.push(digits[0]);
        if ndigits > 1 {
            out.push(b'.');
            out.extend_from_slice(&digits[1..ndigits]);
        }
        out.push(b'e');
        if exp >= 0 {
            out.push(b'+');
        } else {
            out.push(b'-');
        }
        let abs_exp = exp.unsigned_abs();
        if abs_exp < 10 {
            out.push(b'0');
            out.push(b'0' + abs_exp as u8);
        } else if abs_exp < 100 {
            out.push(b'0' + (abs_exp / 10) as u8);
            out.push(b'0' + (abs_exp % 10) as u8);
        } else {
            out.push(b'0' + (abs_exp / 100) as u8);
            out.push(b'0' + ((abs_exp / 10) % 10) as u8);
            out.push(b'0' + (abs_exp % 10) as u8);
        }
    }
}

// ============================================================================
// Pure-Rust string escaping for JSON encode
// ============================================================================

/// Escape sequence for `b`, with `/` always escaped; only used to build [`ESCAPES`].
const fn escape_sequence(b: u8) -> Option<&'static [u8]> {
    match b {
        0x00 => Some(b"\\u0000"),
        0x01 => Some(b"\\u0001"),
        0x02 => Some(b"\\u0002"),
        0x03 => Some(b"\\u0003"),
        0x04 => Some(b"\\u0004"),
        0x05 => Some(b"\\u0005"),
        0x06 => Some(b"\\u0006"),
        0x07 => Some(b"\\u0007"),
        0x08 => Some(b"\\b"),
        0x09 => Some(b"\\t"),
        0x0a => Some(b"\\n"),
        0x0b => Some(b"\\u000b"),
        0x0c => Some(b"\\f"),
        0x0d => Some(b"\\r"),
        0x0e => Some(b"\\u000e"),
        0x0f => Some(b"\\u000f"),
        0x10 => Some(b"\\u0010"),
        0x11 => Some(b"\\u0011"),
        0x12 => Some(b"\\u0012"),
        0x13 => Some(b"\\u0013"),
        0x14 => Some(b"\\u0014"),
        0x15 => Some(b"\\u0015"),
        0x16 => Some(b"\\u0016"),
        0x17 => Some(b"\\u0017"),
        0x18 => Some(b"\\u0018"),
        0x19 => Some(b"\\u0019"),
        0x1a => Some(b"\\u001a"),
        0x1b => Some(b"\\u001b"),
        0x1c => Some(b"\\u001c"),
        0x1d => Some(b"\\u001d"),
        0x1e => Some(b"\\u001e"),
        0x1f => Some(b"\\u001f"),
        b'"' => Some(b"\\\""),
        b'\\' => Some(b"\\\\"),
        b'/' => Some(b"\\/"),
        0x7f => Some(b"\\u007f"),
        _ => None,
    }
}

/// 256-entry escape table (W2#21). `/` has an entry but is escaped only with `escape_slash`.
static ESCAPES: [Option<&'static [u8]>; 256] = {
    let mut table = [None; 256];
    let mut b = 0;
    while b < 256 {
        table[b] = escape_sequence(b as u8);
        b += 1;
    }
    table
};

#[inline]
fn escape_byte(b: u8, escape_slash: bool) -> Option<&'static [u8]> {
    if b == b'/' && !escape_slash {
        return None;
    }
    ESCAPES[b as usize]
}

/// Whether an 8-byte word may hold a byte that needs escaping: a control byte (< 0x20), `"`,
/// `\`, 0x7f, or `/` with `escape_slash`. Never false for such a word, so a clean word is
/// copied as is.
#[inline]
fn word_needs_escape(word: u64, escape_slash: bool) -> bool {
    const LO: u64 = 0x0101_0101_0101_0101;
    const HI: u64 = 0x8080_8080_8080_8080;
    #[inline]
    fn has_byte(word: u64, b: u8) -> u64 {
        let x = word ^ (LO * u64::from(b));
        x.wrapping_sub(LO) & !x & HI
    }
    let control = word.wrapping_sub(LO * 0x20) & !word & HI;
    let mut found = control | has_byte(word, b'"') | has_byte(word, b'\\') | has_byte(word, 0x7f);
    if escape_slash {
        found |= has_byte(word, b'/');
    }
    found != 0
}

pub(crate) fn append_escaped_bytes(src: &[u8], escape_slash: bool, out: &mut Vec<u8>) {
    out.reserve(src.len());
    let mut start = 0usize;
    let escape_from = |at: usize, bytes: &[u8], start: &mut usize, out: &mut Vec<u8>| {
        for (j, &b) in bytes.iter().enumerate() {
            if let Some(esc) = escape_byte(b, escape_slash) {
                out.extend_from_slice(&src[*start..at + j]);
                out.extend_from_slice(esc);
                *start = at + j + 1;
            }
        }
    };
    let (chunks, rem) = src.as_chunks::<8>();
    for (k, chunk) in chunks.iter().enumerate() {
        if word_needs_escape(u64::from_ne_bytes(*chunk), escape_slash) {
            escape_from(k * 8, chunk, &mut start, out);
        }
    }
    escape_from(chunks.len() * 8, rem, &mut start, out);
    out.extend_from_slice(&src[start..]);
}

// ============================================================================
// Pure-Rust JSON lexer & number parser for decode
// ============================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TokenKind {
    ObjBegin,
    ObjEnd,
    ArrBegin,
    ArrEnd,
    String,
    Number,
    Integer,
    Boolean,
    Null,
    Colon,
    Comma,
    End,
    Error,
}

impl TokenKind {
    fn as_cjson_name(self) -> &'static str {
        match self {
            TokenKind::ObjBegin => "T_OBJ_BEGIN",
            TokenKind::ObjEnd => "T_OBJ_END",
            TokenKind::ArrBegin => "T_ARR_BEGIN",
            TokenKind::ArrEnd => "T_ARR_END",
            TokenKind::String => "T_STRING",
            TokenKind::Number => "T_NUMBER",
            TokenKind::Integer => "T_INTEGER",
            TokenKind::Boolean => "T_BOOLEAN",
            TokenKind::Null => "T_NULL",
            TokenKind::Colon => "T_COLON",
            TokenKind::Comma => "T_COMMA",
            TokenKind::End => "T_END",
            TokenKind::Error => "T_ERROR",
        }
    }
}

#[derive(Debug)]
struct Token {
    kind: TokenKind,
    index: usize,
    number: f64,
    integer: isize,
    boolean: bool,
    err_msg: &'static str,
}

impl Token {
    fn simple(kind: TokenKind, index: usize) -> Self {
        Self {
            kind,
            index,
            number: 0.0,
            integer: 0,
            boolean: false,
            err_msg: "",
        }
    }

    fn error(index: usize, err_msg: &'static str) -> Self {
        Self {
            kind: TokenKind::Error,
            index,
            number: 0.0,
            integer: 0,
            boolean: false,
            err_msg,
        }
    }
}

fn decode_hex4(bytes: &[u8]) -> Option<u32> {
    if bytes.len() < 4 {
        return None;
    }
    let mut val = 0u32;
    for &b in &bytes[..4] {
        let d = match b {
            b'0'..=b'9' => (b - b'0') as u32,
            b'a'..=b'f' => (b - b'a' + 10) as u32,
            b'A'..=b'F' => (b - b'A' + 10) as u32,
            _ => return None,
        };
        val = (val << 4) | d;
    }
    Some(val)
}

fn push_codepoint_utf8(cp: u32, out: &mut Vec<u8>) -> bool {
    if cp <= 0x7f {
        out.push(cp as u8);
        true
    } else if cp <= 0x7ff {
        out.push((0xc0 | (cp >> 6)) as u8);
        out.push((0x80 | (cp & 0x3f)) as u8);
        true
    } else if cp <= 0xffff {
        out.push((0xe0 | (cp >> 12)) as u8);
        out.push((0x80 | ((cp >> 6) & 0x3f)) as u8);
        out.push((0x80 | (cp & 0x3f)) as u8);
        true
    } else if cp <= 0x10_ffff {
        out.push((0xf0 | (cp >> 18)) as u8);
        out.push((0x80 | ((cp >> 12) & 0x3f)) as u8);
        out.push((0x80 | ((cp >> 6) & 0x3f)) as u8);
        out.push((0x80 | (cp & 0x3f)) as u8);
        true
    } else {
        false
    }
}

fn is_invalid_json_number_prefix(rest: &[u8]) -> bool {
    let mut p = rest;
    if p.first() == Some(&b'+') {
        return true;
    }
    if p.first() == Some(&b'-') {
        p = &p[1..];
    }
    match p.first().copied() {
        Some(b'0') => {
            if let Some(&ch2) = p.get(1) {
                (ch2 | 0x20) == b'x' || ch2.is_ascii_digit()
            } else {
                false
            }
        }
        Some(b) if b <= b'9' => false,
        Some(_) => {
            (p.len() >= 3 && p[..3].eq_ignore_ascii_case(b"inf"))
                || (p.len() >= 3 && p[..3].eq_ignore_ascii_case(b"nan"))
        }
        None => false,
    }
}

/// Parse a C `strtod`-compatible prefix (decimal floats, `inf`/`infinity`, `nan`, hex floats/ints).
fn parse_c_strtod(rest: &[u8]) -> Option<(f64, usize)> {
    let mut i = 0usize;
    let mut neg = false;
    if i < rest.len() && (rest[i] == b'+' || rest[i] == b'-') {
        neg = rest[i] == b'-';
        i += 1;
    }

    // inf / infinity (case-insensitive)
    if rest[i..].len() >= 3 && rest[i..i + 3].eq_ignore_ascii_case(b"inf") {
        i += 3;
        if rest[i..].len() >= 5 && rest[i..i + 5].eq_ignore_ascii_case(b"inity") {
            i += 5;
        }
        return Some((
            if neg {
                f64::NEG_INFINITY
            } else {
                f64::INFINITY
            },
            i,
        ));
    }

    // nan (case-insensitive)
    if rest[i..].len() >= 3 && rest[i..i + 3].eq_ignore_ascii_case(b"nan") {
        i += 3;
        return Some((f64::NAN, i));
    }

    // Hexadecimal integer / hex-float (0x...)
    if rest[i..].len() >= 2 && rest[i] == b'0' && (rest[i + 1] == b'x' || rest[i + 1] == b'X') {
        let hex_start = i + 2;
        let mut j = hex_start;
        let mut val = 0.0f64;
        while j < rest.len() && rest[j].is_ascii_hexdigit() {
            let d = match rest[j] {
                b'0'..=b'9' => (rest[j] - b'0') as f64,
                b'a'..=b'f' => (rest[j] - b'a' + 10) as f64,
                b'A'..=b'F' => (rest[j] - b'A' + 10) as f64,
                _ => unreachable!(),
            };
            val = val * 16.0 + d;
            j += 1;
        }
        if j > hex_start {
            // Optional binary exponent `p±exp`
            if j < rest.len() && (rest[j] == b'p' || rest[j] == b'P') {
                let p_pos = j;
                j += 1;
                let mut eneg = false;
                if j < rest.len() && (rest[j] == b'+' || rest[j] == b'-') {
                    eneg = rest[j] == b'-';
                    j += 1;
                }
                let exp_start = j;
                let mut exp: i32 = 0;
                while j < rest.len() && rest[j].is_ascii_digit() {
                    exp = exp
                        .saturating_mul(10)
                        .saturating_add((rest[j] - b'0') as i32);
                    j += 1;
                }
                if j > exp_start {
                    val *= 2.0f64.powi(if eneg { -exp } else { exp });
                } else {
                    j = p_pos;
                }
            }
            return Some((if neg { -val } else { val }, j));
        }
        // Just `0` before `x` with no hex digits
        return Some((if neg { -0.0 } else { 0.0 }, i + 1));
    }

    // Standard decimal float: digits [`.` digits] [`e`|`E` [`+`|`-`] digits]
    let num_start = i;
    while i < rest.len() && rest[i].is_ascii_digit() {
        i += 1;
    }
    let has_int_digits = i > num_start;

    let mut has_frac_digits = false;
    if i < rest.len() && rest[i] == b'.' {
        let frac_start = i + 1;
        let mut j = frac_start;
        while j < rest.len() && rest[j].is_ascii_digit() {
            j += 1;
        }
        if j > frac_start || has_int_digits {
            has_frac_digits = j > frac_start;
            i = j;
        }
    }

    if !has_int_digits && !has_frac_digits {
        return None;
    }

    if i < rest.len() && (rest[i] == b'e' || rest[i] == b'E') {
        let mut j = i + 1;
        if j < rest.len() && (rest[j] == b'+' || rest[j] == b'-') {
            j += 1;
        }
        let exp_start = j;
        while j < rest.len() && rest[j].is_ascii_digit() {
            j += 1;
        }
        if j > exp_start {
            i = j;
        }
    }

    let s = core::str::from_utf8(&rest[..i]).ok()?;
    let val: f64 = s.parse().ok()?;
    Some((val, i))
}

/// Find the index of the next `0x00`, `b'"'`, or `b'\\'` byte using 8-byte SWAR.
#[inline]
fn find_string_special(slice: &[u8]) -> Option<usize> {
    const LO: u64 = 0x0101_0101_0101_0101;
    const HI: u64 = 0x8080_8080_8080_8080;
    const QUOTE: u64 = 0x2222_2222_2222_2222;
    const SLASH: u64 = 0x5C5C_5C5C_5C5C_5C5C;

    let mut i = 0;
    let (chunks, rem) = slice.as_chunks::<8>();
    for chunk in chunks {
        let word = u64::from_ne_bytes(*chunk);
        let has_zero = word.wrapping_sub(LO) & !word & HI;
        let xq = word ^ QUOTE;
        let has_quote = xq.wrapping_sub(LO) & !xq & HI;
        let xs = word ^ SLASH;
        let has_slash = xs.wrapping_sub(LO) & !xs & HI;
        if (has_zero | has_quote | has_slash) != 0 {
            for (j, &b) in chunk.iter().enumerate() {
                if b == b'"' || b == b'\\' || b == 0 {
                    return Some(i + j);
                }
            }
        }
        i += 8;
    }
    for (j, &b) in rem.iter().enumerate() {
        if b == b'"' || b == b'\\' || b == 0 {
            return Some(i + j);
        }
    }
    None
}

struct JsonLexer<'a> {
    data: &'a [u8],
    pos: usize,
    skip_comments: bool,
    tmp: Vec<u8>,
    str_slice: Option<(usize, usize)>,
}

impl<'a> JsonLexer<'a> {
    fn new(data: &'a [u8], skip_comments: bool) -> Self {
        Self {
            data,
            pos: 0,
            skip_comments,
            tmp: Vec::new(),
            str_slice: None,
        }
    }

    #[inline]
    fn current_string(&self) -> &[u8] {
        match self.str_slice {
            Some((start, end)) => &self.data[start..end],
            None => &self.tmp,
        }
    }

    fn next_token(&mut self) -> Token {
        loop {
            while self.pos < self.data.len() {
                match self.data[self.pos] {
                    b' ' | b'\t' | b'\n' | b'\r' => self.pos += 1,
                    _ => break,
                }
            }

            if !self.skip_comments {
                break;
            }

            if self.pos + 1 >= self.data.len() || self.data[self.pos] != b'/' {
                break;
            }
            let next = self.data[self.pos + 1];
            if next == b'/' {
                self.pos += 2;
                while self.pos < self.data.len()
                    && self.data[self.pos] != b'\n'
                    && self.data[self.pos] != 0
                {
                    self.pos += 1;
                }
            } else if next == b'*' {
                self.pos += 2;
                loop {
                    if self.pos >= self.data.len() || self.data[self.pos] == 0 {
                        return Token::error(self.pos, "unclosed multi-line comment");
                    }
                    if self.data[self.pos] == b'*'
                        && self.pos + 1 < self.data.len()
                        && self.data[self.pos + 1] == b'/'
                    {
                        self.pos += 2;
                        break;
                    }
                    self.pos += 1;
                }
            } else {
                break;
            }
        }

        let start = self.pos;
        if start >= self.data.len() || self.data[start] == 0 {
            return Token::simple(TokenKind::End, start);
        }

        let ch = self.data[start];
        match ch {
            b'{' => {
                self.pos += 1;
                Token::simple(TokenKind::ObjBegin, start)
            }
            b'}' => {
                self.pos += 1;
                Token::simple(TokenKind::ObjEnd, start)
            }
            b'[' => {
                self.pos += 1;
                Token::simple(TokenKind::ArrBegin, start)
            }
            b']' => {
                self.pos += 1;
                Token::simple(TokenKind::ArrEnd, start)
            }
            b',' => {
                self.pos += 1;
                Token::simple(TokenKind::Comma, start)
            }
            b':' => {
                self.pos += 1;
                Token::simple(TokenKind::Colon, start)
            }
            b'"' => self.next_string_token(),
            b'-' | b'0'..=b'9' => self.next_number_token(),
            b't' => {
                if self.data[start..].starts_with(b"true") {
                    self.pos += 4;
                    let mut tok = Token::simple(TokenKind::Boolean, start);
                    tok.boolean = true;
                    tok
                } else {
                    Token::error(start, "invalid token")
                }
            }
            b'f' => {
                if self.data[start..].starts_with(b"false") {
                    self.pos += 5;
                    let mut tok = Token::simple(TokenKind::Boolean, start);
                    tok.boolean = false;
                    tok
                } else {
                    Token::error(start, "invalid token")
                }
            }
            b'n' => {
                if self.data[start..].starts_with(b"null") {
                    self.pos += 4;
                    Token::simple(TokenKind::Null, start)
                } else if is_invalid_json_number_prefix(&self.data[start..]) {
                    self.next_number_token()
                } else {
                    Token::error(start, "invalid token")
                }
            }
            b'+' | b'i' | b'I' | b'N' => {
                if is_invalid_json_number_prefix(&self.data[start..]) {
                    self.next_number_token()
                } else {
                    Token::error(start, "invalid token")
                }
            }
            _ => Token::error(start, "invalid token"),
        }
    }

    fn next_string_token(&mut self) -> Token {
        let token_start = self.pos;
        self.pos += 1; // skip opening '"'
        self.str_slice = None;

        let mut chunk_start = self.pos;
        let mut escaped = false;
        while let Some(offset) = find_string_special(&self.data[self.pos..]) {
            self.pos += offset;
            let b = self.data[self.pos];
            if b == b'"' {
                if !escaped {
                    self.str_slice = Some((chunk_start, self.pos));
                } else if chunk_start < self.pos {
                    self.tmp
                        .extend_from_slice(&self.data[chunk_start..self.pos]);
                }
                self.pos += 1;
                return Token::simple(TokenKind::String, token_start);
            }
            if b == 0 {
                return Token::error(self.pos, "unexpected end of string");
            }
            if !escaped {
                self.tmp.clear();
                escaped = true;
            }
            if chunk_start < self.pos {
                self.tmp
                    .extend_from_slice(&self.data[chunk_start..self.pos]);
            }
            let esc = if self.pos + 1 < self.data.len() {
                self.data[self.pos + 1]
            } else {
                0
            };
            match esc {
                b'"' => {
                    self.tmp.push(b'"');
                    self.pos += 2;
                }
                b'\\' => {
                    self.tmp.push(b'\\');
                    self.pos += 2;
                }
                b'/' => {
                    self.tmp.push(b'/');
                    self.pos += 2;
                }
                b'b' => {
                    self.tmp.push(0x08);
                    self.pos += 2;
                }
                b't' => {
                    self.tmp.push(b'\t');
                    self.pos += 2;
                }
                b'n' => {
                    self.tmp.push(b'\n');
                    self.pos += 2;
                }
                b'f' => {
                    self.tmp.push(0x0c);
                    self.pos += 2;
                }
                b'r' => {
                    self.tmp.push(b'\r');
                    self.pos += 2;
                }
                b'u' => {
                    if !self.append_unicode_escape() {
                        return Token::error(self.pos, "invalid unicode escape code");
                    }
                }
                _ => {
                    return Token::error(self.pos, "invalid escape code");
                }
            }
            chunk_start = self.pos;
        }

        self.pos = self.data.len();
        Token::error(self.pos, "unexpected end of string")
    }

    fn append_unicode_escape(&mut self) -> bool {
        let rest = &self.data[self.pos..];
        if rest.len() < 6 {
            return false;
        }
        let mut cp = match decode_hex4(&rest[2..6]) {
            Some(v) => v,
            None => return false,
        };
        let mut escape_len = 6usize;

        if (cp & 0xf800) == 0xd800 {
            // High surrogate required first
            if (cp & 0x0400) != 0 {
                return false;
            }
            if rest.len() < 12 || rest[6] != b'\\' || rest[7] != b'u' {
                return false;
            }
            let low = match decode_hex4(&rest[8..12]) {
                Some(v) => v,
                None => return false,
            };
            if (low & 0xfc00) != 0xdc00 {
                return false;
            }
            cp = (((cp & 0x03ff) << 10) | (low & 0x03ff)) + 0x10000;
            escape_len = 12;
        }

        if !push_codepoint_utf8(cp, &mut self.tmp) {
            return false;
        }
        self.pos += escape_len;
        true
    }

    fn next_number_token(&mut self) -> Token {
        let start = self.pos;
        let rest = &self.data[start..];

        // Match C `json_next_number_token`: try base-10 integer first (`strtoll`).
        let mut i = 0usize;
        let mut neg = false;
        if i < rest.len() && (rest[i] == b'+' || rest[i] == b'-') {
            neg = rest[i] == b'-';
            i += 1;
        }
        let digit_start = i;
        let mut acc: u64 = 0;
        let mut overflow = false;
        while i < rest.len() && rest[i].is_ascii_digit() {
            let d = (rest[i] - b'0') as u64;
            if let Some(next) = acc.checked_mul(10).and_then(|v| v.checked_add(d)) {
                acc = next;
            } else {
                overflow = true;
            }
            i += 1;
        }
        let next_ch = if i < rest.len() { rest[i] } else { 0 };

        if i == digit_start
            || next_ch == b'.'
            || next_ch == b'e'
            || next_ch == b'E'
            || next_ch == b'x'
        {
            if let Some((num, consumed)) = parse_c_strtod(rest) {
                self.pos = start + consumed;
                let mut tok = Token::simple(TokenKind::Number, start);
                tok.number = num;
                return tok;
            }
            return Token::error(start, "invalid number");
        }

        self.pos = start + i;

        // C `strtoll` clamps to LLONG_MAX/LLONG_MIN on overflow and fits in ptrdiff_t on 64-bit,
        // matching LuaJIT `lua_pushinteger(isize)`.
        let int_val: isize = if overflow {
            if neg { isize::MIN } else { isize::MAX }
        } else if neg {
            if acc > (isize::MAX as u64) {
                isize::MIN
            } else {
                -(acc as isize)
            }
        } else if acc > (isize::MAX as u64) {
            isize::MAX
        } else {
            acc as isize
        };

        let mut tok = Token::simple(TokenKind::Integer, start);
        tok.integer = int_val;
        tok
    }
}

// ============================================================================
// Lua encode engine
// ============================================================================

struct EncodeOptions<'a> {
    escape_slash: bool,
    indent: Option<&'a [u8]>,
    sort_keys: bool,
}

enum KeyRaw {
    Str(Vec<u8>),
    Num(f64),
}

struct KeyEntry {
    escaped: Vec<u8>,
    order: usize,
    raw: KeyRaw,
}

fn sort_key_entries(entries: &mut [KeyEntry]) {
    entries.sort_unstable_by(|a, b| {
        a.escaped
            .cmp(&b.escaped)
            .then_with(|| a.order.cmp(&b.order))
    });
}

fn append_newline_and_indent(out: &mut Vec<u8>, indent: &[u8], depth: usize) {
    out.push(b'\n');
    for _ in 0..depth {
        out.extend_from_slice(indent);
    }
}

/// Pure Safe Rust validator for 1-based JSON array keys (`1..=i32::MAX`, integral).
pub fn json_array_key(k: f64) -> Option<usize> {
    if k != 0.0 && k.floor() == k && k >= 1.0 && k <= (i32::MAX as f64) {
        Some(k as usize)
    } else {
        None
    }
}

/// Pure Safe Rust check for whether a Lua array exceeds the JSON sparse-array threshold.
pub const fn is_excessively_sparse_array(max: usize, items: usize) -> bool {
    max > items.saturating_mul(DEFAULT_SPARSE_RATIO) && max > DEFAULT_SPARSE_SAFE
}

/// Typed boundary wrapper around a live `lua_State*` for the duration of a Lua C callback.
/// Isolates all Lua C API FFI calls to 1-line boundary methods so the JSON encoder and decoder
/// run in 100% Safe Rust.
#[derive(Clone, Copy)]
struct LuaStack(*mut State);

impl LuaStack {
    /// # Safety
    /// `state` must be a valid, live `lua_State*` for the duration of the enclosing C callback.
    #[inline]
    unsafe fn from_raw(state: *mut State) -> Self {
        Self(state)
    }

    #[inline]
    fn get_top(self) -> i32 {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_gettop(self.0) }
    }

    #[inline]
    fn type_at(self, idx: i32) -> i32 {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_type(self.0, idx) }
    }

    #[inline]
    fn to_number(self, idx: i32) -> f64 {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_tonumber(self.0, idx) }
    }

    #[inline]
    fn to_bool(self, idx: i32) -> bool {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_toboolean(self.0, idx) != 0 }
    }

    #[inline]
    fn bytes_at(&self, idx: i32) -> &[u8] {
        let mut len = 0usize;
        // SAFETY: `self.0` is a live `lua_State*`; returned pointer is valid while value stays on stack.
        unsafe {
            let ptr = lua_tolstring(self.0, idx, &mut len);
            if ptr.is_null() || len == 0 {
                &[]
            } else {
                core::slice::from_raw_parts(ptr, len)
            }
        }
    }

    #[inline]
    fn check_lstring(&self, idx: i32) -> &[u8] {
        let mut len = 0usize;
        // SAFETY: `self.0` is a live `lua_State*`; returned pointer is valid while value stays on stack.
        unsafe {
            let ptr = luaL_checklstring(self.0, idx, &mut len);
            if ptr.is_null() || len == 0 {
                &[]
            } else {
                core::slice::from_raw_parts(ptr, len)
            }
        }
    }

    #[inline]
    fn check_type(self, idx: i32, ty: i32) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { luaL_checktype(self.0, idx, ty) };
    }

    #[inline]
    fn check_stack(self, extra: i32) -> bool {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_checkstack(self.0, extra) != 0 }
    }

    #[inline]
    fn push_nil(self) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_pushnil(self.0) };
    }

    #[inline]
    fn push_bool(self, v: bool) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_pushboolean(self.0, i32::from(v)) };
    }

    #[inline]
    fn push_number(self, n: f64) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_pushnumber(self.0, n) };
    }

    #[inline]
    fn push_integer(self, n: isize) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_pushinteger(self.0, n) };
    }

    #[inline]
    fn push_bytes(self, bytes: &[u8]) {
        // SAFETY: `self.0` is a live `lua_State*` and `bytes` is valid for `bytes.len()`.
        unsafe { lua_pushlstring(self.0, bytes.as_ptr(), bytes.len()) };
    }

    #[inline]
    fn push_value(self, idx: i32) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_pushvalue(self.0, idx) };
    }

    #[inline]
    fn pop(self, n: i32) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_pop(self.0, n) };
    }

    #[inline]
    fn next(self, idx: i32) -> bool {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_next(self.0, idx) != 0 }
    }

    #[inline]
    fn raw_geti(self, idx: i32, n: i32) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_rawgeti(self.0, idx, n) };
    }

    #[inline]
    fn raw_seti(self, idx: i32, n: i32) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_rawseti(self.0, idx, n) };
    }

    #[inline]
    fn raw_set(self, idx: i32) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_rawset(self.0, idx) };
    }

    #[inline]
    fn get_table(self, idx: i32) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_gettable(self.0, idx) };
    }

    #[inline]
    fn get_field(self, idx: i32, name: &core::ffi::CStr) {
        // SAFETY: `self.0` is a live `lua_State*` and `name` is NUL-terminated.
        unsafe { lua_getfield(self.0, idx, name.as_ptr().cast()) };
    }

    #[inline]
    fn create_table(self, narr: i32, nrec: i32) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_createtable(self.0, narr, nrec) };
    }

    #[inline]
    fn get_metatable(self, idx: i32) -> bool {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_getmetatable(self.0, idx) != 0 }
    }

    #[inline]
    fn set_metatable(self, idx: i32) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe {
            lua_setmetatable(self.0, idx);
        }
    }

    #[inline]
    fn get_metafield(self, idx: i32, name: &core::ffi::CStr) -> bool {
        // SAFETY: `self.0` is a live `lua_State*` and `name` is NUL-terminated.
        unsafe { luaL_getmetafield(self.0, idx, name.as_ptr().cast()) != 0 }
    }

    #[inline]
    fn raw_equal(self, a: i32, b: i32) -> bool {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_rawequal(self.0, a, b) != 0 }
    }

    #[inline]
    fn obj_len(self, idx: i32) -> usize {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_objlen(self.0, idx) }
    }

    #[inline]
    fn call(self, nargs: i32, nresults: i32) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { lua_call(self.0, nargs, nresults) };
    }

    #[inline]
    fn push_empty_dict_ref(self) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe {
            let r = nlua_get_empty_dict_ref(self.0);
            nlua_pushref(self.0, r);
        }
    }

    #[inline]
    fn push_nil_ref(self) {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe {
            let r = nlua_get_nil_ref(self.0);
            nlua_pushref(self.0, r);
        }
    }

    #[inline]
    fn raise_error(self, msg: &str) -> ! {
        // SAFETY: `self.0` is a live `lua_State*`.
        unsafe { raise_lua_error(self.0, msg) }
    }
}

fn lua_array_length(lua: LuaStack) -> Result<isize, String> {
    let mut max: usize = 0;
    let mut items: usize = 0;

    lua.push_nil();
    while lua.next(-2) {
        if lua.type_at(-2) == LUA_TNUMBER {
            let k = lua.to_number(-2);
            if let Some(ku) = json_array_key(k) {
                if ku > max {
                    max = ku;
                }
                items += 1;
                lua.pop(1);
                continue;
            }
        }
        lua.pop(2);
        return Ok(-1);
    }

    if is_excessively_sparse_array(max, items) {
        return Err("Cannot serialise table: excessively sparse array".to_string());
    }

    Ok(max as isize)
}

fn encode_number(lua: LuaStack, index: i32, out: &mut Vec<u8>) -> Result<(), String> {
    let num = lua.to_number(index);
    if num.is_nan() || num.is_infinite() {
        return Err(format!(
            "Cannot serialise {}: must not be NaN or Infinity",
            lua_type_name(lua.type_at(index))
        ));
    }
    format_g16(num, out);
    Ok(())
}

fn encode_string(lua: LuaStack, index: i32, escape_slash: bool, out: &mut Vec<u8>) {
    let bytes = lua.bytes_at(index);
    out.push(b'"');
    append_escaped_bytes(bytes, escape_slash, out);
    out.push(b'"');
}

fn encode_array(
    lua: LuaStack,
    opts: &EncodeOptions<'_>,
    depth: usize,
    array_len: usize,
    raw: bool,
    out: &mut Vec<u8>,
) -> Result<(), String> {
    out.push(b'[');
    let mut has_items = false;
    for i in 1..=array_len {
        has_items = true;
        if i > 1 {
            out.push(b',');
        }
        if let Some(indent) = opts.indent {
            append_newline_and_indent(out, indent, depth);
        }
        if raw {
            lua.raw_geti(-1, i as i32);
        } else {
            lua.push_integer(i as isize);
            lua.get_table(-2);
        }
        let res = encode_value(lua, opts, depth, out);
        lua.pop(1);
        res?;
    }
    if has_items && let Some(indent) = opts.indent {
        append_newline_and_indent(out, indent, depth - 1);
    }
    out.push(b']');
    Ok(())
}

fn encode_object(
    lua: LuaStack,
    opts: &EncodeOptions<'_>,
    depth: usize,
    out: &mut Vec<u8>,
) -> Result<(), String> {
    out.push(b'{');
    let mut has_items = false;

    if opts.sort_keys {
        let mut entries: Vec<KeyEntry> = Vec::new();
        lua.push_nil();
        while lua.next(-2) {
            has_items = true;
            let keytype = lua.type_at(-2);
            let entry = match keytype {
                LUA_TSTRING => {
                    let bytes = lua.bytes_at(-2);
                    let mut escaped = Vec::with_capacity(bytes.len());
                    append_escaped_bytes(bytes, opts.escape_slash, &mut escaped);
                    KeyEntry {
                        escaped,
                        order: entries.len(),
                        raw: KeyRaw::Str(bytes.to_vec()),
                    }
                }
                LUA_TNUMBER => {
                    let mut escaped = Vec::with_capacity(24);
                    if let Err(e) = encode_number(lua, -2, &mut escaped) {
                        lua.pop(2);
                        return Err(e);
                    }
                    let num = lua.to_number(-2);
                    KeyEntry {
                        escaped,
                        order: entries.len(),
                        raw: KeyRaw::Num(num),
                    }
                }
                _ => {
                    let name = lua_type_name(keytype);
                    lua.pop(2);
                    return Err(format!(
                        "Cannot serialise {name}: table key must be number or string"
                    ));
                }
            };
            entries.push(entry);
            lua.pop(1);
        }

        sort_key_entries(&mut entries);

        for (idx, entry) in entries.iter().enumerate() {
            if idx > 0 {
                out.push(b',');
            }
            if let Some(indent) = opts.indent {
                append_newline_and_indent(out, indent, depth);
            }
            out.push(b'"');
            out.extend_from_slice(&entry.escaped);
            out.extend_from_slice(b"\":");
            if opts.indent.is_some() {
                out.push(b' ');
            }
            match &entry.raw {
                KeyRaw::Str(s) => lua.push_bytes(s),
                KeyRaw::Num(n) => lua.push_number(*n),
            }
            lua.get_table(-2);
            let res = encode_value(lua, opts, depth, out);
            lua.pop(1);
            res?;
        }
    } else {
        let mut comma = false;
        lua.push_nil();
        while lua.next(-2) {
            has_items = true;
            if comma {
                out.push(b',');
            }
            comma = true;
            if let Some(indent) = opts.indent {
                append_newline_and_indent(out, indent, depth);
            }
            let keytype = lua.type_at(-2);
            match keytype {
                LUA_TNUMBER => {
                    out.push(b'"');
                    if let Err(e) = encode_number(lua, -2, out) {
                        lua.pop(2);
                        return Err(e);
                    }
                    out.extend_from_slice(b"\":");
                }
                LUA_TSTRING => {
                    encode_string(lua, -2, opts.escape_slash, out);
                    out.push(b':');
                }
                _ => {
                    let name = lua_type_name(keytype);
                    lua.pop(2);
                    return Err(format!(
                        "Cannot serialise {name}: table key must be a number or string"
                    ));
                }
            }
            if opts.indent.is_some() {
                out.push(b' ');
            }
            if let Err(e) = encode_value(lua, opts, depth, out) {
                lua.pop(2);
                return Err(e);
            }
            lua.pop(1);
        }
    }

    if has_items && let Some(indent) = opts.indent {
        append_newline_and_indent(out, indent, depth - 1);
    }
    out.push(b'}');
    Ok(())
}

fn encode_value(
    lua: LuaStack,
    opts: &EncodeOptions<'_>,
    depth: usize,
    out: &mut Vec<u8>,
) -> Result<(), String> {
    let kind = lua.type_at(-1);
    match kind {
        LUA_TSTRING => {
            encode_string(lua, -1, opts.escape_slash, out);
            Ok(())
        }
        LUA_TNUMBER => encode_number(lua, -1, out),
        LUA_TBOOLEAN => {
            if lua.to_bool(-1) {
                out.extend_from_slice(b"true");
            } else {
                out.extend_from_slice(b"false");
            }
            Ok(())
        }
        LUA_TNIL => {
            out.extend_from_slice(b"null");
            Ok(())
        }
        LUA_TTABLE => {
            let next_depth = depth + 1;
            if next_depth > DEFAULT_ENCODE_MAX_DEPTH || !lua.check_stack(3) {
                return Err(format!(
                    "Cannot serialise, excessive nesting ({next_depth})"
                ));
            }

            let mut as_empty_dict = false;
            let mut as_array = false;
            let mut raw = true;

            if lua.get_metatable(-1) {
                lua.push_empty_dict_ref();
                if lua.raw_equal(-2, -1) {
                    as_empty_dict = true;
                }
                raw = false;
                lua.pop(2);

                if lua.get_metafield(-1, c"__len") {
                    lua.push_value(-2);
                    lua.call(1, 1);
                    let _len = lua.to_number(-1);
                    lua.pop(1);
                    as_array = true;
                }
            }

            if as_array {
                let len = lua.obj_len(-1);
                encode_array(lua, opts, next_depth, len, raw, out)
            } else {
                let len = lua_array_length(lua)?;
                if len > 0 || (len == 0 && !as_empty_dict) {
                    encode_array(lua, opts, next_depth, len as usize, raw, out)
                } else {
                    encode_object(lua, opts, next_depth, out)
                }
            }
        }
        LUA_TUSERDATA => {
            lua.push_nil_ref();
            let is_nil = lua.raw_equal(-2, -1);
            lua.pop(1);
            if is_nil {
                out.extend_from_slice(b"null");
                Ok(())
            } else {
                Err(format!(
                    "Cannot serialise {}: type not supported",
                    lua_type_name(kind)
                ))
            }
        }
        _ => Err(format!(
            "Cannot serialise {}: type not supported",
            lua_type_name(kind)
        )),
    }
}

unsafe extern "C-unwind" fn json_encode(state: *mut State) -> i32 {
    // SAFETY: Lua invokes `json_encode` with a live `lua_State*`.
    let lua = unsafe { LuaStack::from_raw(state) };
    let mut escape_slash = false;
    let mut indent_bytes: Option<Vec<u8>> = None;
    let mut sort_keys = false;

    match lua.get_top() {
        1 => {}
        2 => {
            lua.check_type(2, LUA_TTABLE);

            lua.get_field(2, c"escape_slash");
            if lua.type_at(-1) != LUA_TNIL {
                lua.check_type(-1, LUA_TBOOLEAN);
                escape_slash = lua.to_bool(-1);
            }
            lua.pop(1);

            lua.get_field(2, c"indent");
            if lua.type_at(-1) != LUA_TNIL {
                let s = lua.check_lstring(-1);
                if !s.is_empty() && s[0] != 0 {
                    indent_bytes = Some(s.to_vec());
                }
            }
            lua.pop(1);

            lua.get_field(2, c"sort_keys");
            if lua.type_at(-1) != LUA_TNIL {
                lua.check_type(-1, LUA_TBOOLEAN);
                sort_keys = lua.to_bool(-1);
            }
            // Pop sort_keys + opts table so value is at top of stack (-1).
            lua.pop(2);
        }
        _ => lua.raise_error("expected 1 or 2 arguments"),
    }

    struct EncodeBufGuard(Vec<u8>);
    impl Drop for EncodeBufGuard {
        fn drop(&mut self) {
            let mut v = core::mem::take(&mut self.0);
            v.clear();
            let _ = ENCODE_BUF.try_with(|cell| {
                if let Ok(mut slot) = cell.try_borrow_mut()
                    && v.capacity() > slot.capacity()
                {
                    *slot = v;
                }
            });
        }
    }

    // Take the cached buffer out of the RefCell before traversing Lua tables so
    // re-entrant `vim.json.encode` calls from `__len`/`__index` metamethods never
    // collide with an active `RefCell` borrow.
    let mut guard = EncodeBufGuard(ENCODE_BUF.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.capacity() == 0 {
            Vec::with_capacity(256)
        } else {
            core::mem::take(&mut *slot)
        }
    }));
    guard.0.clear();

    let result: Result<(), String> = {
        let opts = EncodeOptions {
            escape_slash,
            indent: indent_bytes.as_deref(),
            sort_keys,
        };
        encode_value(lua, &opts, 0, &mut guard.0)
    };

    if result.is_ok() {
        lua.push_bytes(&guard.0);
    }

    drop(guard);
    drop(indent_bytes);
    if let Err(err) = result {
        lua.raise_error(&err);
    }
    1
}

// ============================================================================
// Lua decode engine
// ============================================================================

struct DecodeOptions {
    luanil_object: bool,
    luanil_array: bool,
}

fn format_parse_error(expected: &str, token: &Token) -> String {
    let found = if token.kind == TokenKind::Error {
        token.err_msg
    } else {
        token.kind.as_cjson_name()
    };
    format!(
        "Expected {expected} but found {found} at character {}",
        token.index + 1
    )
}

#[inline]
fn is_utf16_or_utf32_json_bytes(data: &[u8]) -> bool {
    data.len() >= 2 && (data[0] == 0 || data[1] == 0)
}

fn decode_object(
    lua: LuaStack,
    lexer: &mut JsonLexer<'_>,
    opts: &DecodeOptions,
    depth: usize,
) -> Result<(), String> {
    let next_depth = depth + 1;
    if next_depth > DEFAULT_DECODE_MAX_DEPTH || !lua.check_stack(3) {
        return Err(format!(
            "Found too many nested data structures ({next_depth}) at character {}",
            lexer.pos
        ));
    }

    lua.create_table(0, 0);
    let mut token = lexer.next_token();

    if token.kind == TokenKind::ObjEnd {
        lua.push_empty_dict_ref();
        lua.set_metatable(-2);
        return Ok(());
    }

    loop {
        if token.kind != TokenKind::String {
            return Err(format_parse_error("object key string", &token));
        }
        lua.push_bytes(lexer.current_string());

        token = lexer.next_token();
        if token.kind != TokenKind::Colon {
            return Err(format_parse_error("colon", &token));
        }

        token = lexer.next_token();
        decode_value(lua, lexer, opts, next_depth, &token, opts.luanil_object)?;
        lua.raw_set(-3);

        token = lexer.next_token();
        if token.kind == TokenKind::ObjEnd {
            return Ok(());
        }
        if token.kind != TokenKind::Comma {
            return Err(format_parse_error("comma or object end", &token));
        }
        token = lexer.next_token();
    }
}

fn decode_array(
    lua: LuaStack,
    lexer: &mut JsonLexer<'_>,
    opts: &DecodeOptions,
    depth: usize,
) -> Result<(), String> {
    let next_depth = depth + 1;
    if next_depth > DEFAULT_DECODE_MAX_DEPTH || !lua.check_stack(2) {
        return Err(format!(
            "Found too many nested data structures ({next_depth}) at character {}",
            lexer.pos
        ));
    }

    lua.create_table(0, 0);
    let mut token = lexer.next_token();

    if token.kind == TokenKind::ArrEnd {
        return Ok(());
    }

    let mut i: i32 = 1;
    loop {
        decode_value(lua, lexer, opts, next_depth, &token, opts.luanil_array)?;
        lua.raw_seti(-2, i);
        i += 1;

        token = lexer.next_token();
        if token.kind == TokenKind::ArrEnd {
            return Ok(());
        }
        if token.kind != TokenKind::Comma {
            return Err(format_parse_error("comma or array end", &token));
        }
        token = lexer.next_token();
    }
}

fn decode_value(
    lua: LuaStack,
    lexer: &mut JsonLexer<'_>,
    opts: &DecodeOptions,
    depth: usize,
    token: &Token,
    use_luanil: bool,
) -> Result<(), String> {
    match token.kind {
        TokenKind::String => {
            lua.push_bytes(lexer.current_string());
            Ok(())
        }
        TokenKind::Number => {
            lua.push_number(token.number);
            Ok(())
        }
        TokenKind::Integer => {
            lua.push_integer(token.integer);
            Ok(())
        }
        TokenKind::Boolean => {
            lua.push_bool(token.boolean);
            Ok(())
        }
        TokenKind::ObjBegin => decode_object(lua, lexer, opts, depth),
        TokenKind::ArrBegin => decode_array(lua, lexer, opts, depth),
        TokenKind::Null => {
            if use_luanil {
                lua.push_nil();
            } else {
                lua.push_nil_ref();
            }
            Ok(())
        }
        _ => Err(format_parse_error("value", token)),
    }
}

unsafe extern "C-unwind" fn json_decode(state: *mut State) -> i32 {
    // SAFETY: Lua invokes `json_decode` with a live `lua_State*`.
    let lua = unsafe { LuaStack::from_raw(state) };
    let mut skip_comments = false;
    let mut opts = DecodeOptions {
        luanil_object: false,
        luanil_array: false,
    };

    match lua.get_top() {
        1 => {}
        2 => {
            lua.check_type(2, LUA_TTABLE);

            lua.get_field(2, c"skip_comments");
            skip_comments = lua.to_bool(-1);
            lua.pop(1);

            lua.get_field(2, c"luanil");
            if lua.type_at(-1) == LUA_TNIL {
                lua.pop(1);
            } else {
                lua.check_type(-1, LUA_TTABLE);

                lua.get_field(-1, c"object");
                opts.luanil_object = lua.to_bool(-1);
                lua.pop(1);

                lua.get_field(-1, c"array");
                opts.luanil_array = lua.to_bool(-1);
                lua.pop(2);
            }
        }
        _ => lua.raise_error("expected 1 or 2 arguments"),
    }

    let data = lua.check_lstring(1);
    if is_utf16_or_utf32_json_bytes(data) {
        lua.raise_error("JSON parser does not support UTF-16 or UTF-32");
    }

    let result = {
        let mut lexer = JsonLexer::new(data, skip_comments);
        let token = lexer.next_token();
        let r = decode_value(lua, &mut lexer, &opts, 0, &token, opts.luanil_object);
        match r {
            Ok(()) => {
                let end_tok = lexer.next_token();
                if end_tok.kind != TokenKind::End {
                    Err(format_parse_error("the end", &end_tok))
                } else {
                    Ok(())
                }
            }
            Err(e) => Err(e),
        }
    };

    if let Err(err) = result {
        lua.raise_error(&err);
    }
    1
}

/// Entry point registered as `vim.json` (drop-in replacement for C `lua_cjson_new`).
pub(crate) unsafe extern "C-unwind" fn lua_cjson_new(state: *mut State) -> i32 {
    unsafe {
        lua_createtable(state, 0, 5);

        lua_pushcclosure(state, json_encode, 0);
        lua_setfield(state, -2, c"encode".as_ptr().cast());

        lua_pushcclosure(state, json_decode, 0);
        lua_setfield(state, -2, c"decode".as_ptr().cast());

        lua_pushcclosure(state, lua_cjson_new, 0);
        lua_setfield(state, -2, c"new".as_ptr().cast());

        lua_pushlstring(state, CJSON_MODNAME.as_ptr(), CJSON_MODNAME.len());
        lua_setfield(state, -2, c"_NAME".as_ptr().cast());

        lua_pushlstring(state, CJSON_VERSION.as_ptr(), CJSON_VERSION.len());
        lua_setfield(state, -2, c"_VERSION".as_ptr().cast());
    }
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf16_utf32_detection_and_parse_error_formatting() {
        assert!(!is_utf16_or_utf32_json_bytes(b""));
        assert!(!is_utf16_or_utf32_json_bytes(b"{"));
        assert!(!is_utf16_or_utf32_json_bytes(b"{}"));
        assert!(is_utf16_or_utf32_json_bytes(b"\0{"));
        assert!(is_utf16_or_utf32_json_bytes(b"{\0"));

        let tok = Token {
            kind: TokenKind::Colon,
            index: 4,
            integer: 0,
            number: 0.0,
            boolean: false,
            err_msg: "",
        };
        assert_eq!(
            format_parse_error("value", &tok),
            "Expected value but found T_COLON at character 5"
        );
    }

    fn fmt(v: f64) -> String {
        let mut out = Vec::new();
        format_g16(v, &mut out);
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn format_g16_matches_fpconv_golden() {
        assert_eq!(fmt(0.0), "0");
        assert_eq!(fmt(-0.0), "-0");
        assert_eq!(fmt(100000.0), "100000");
        assert_eq!(fmt(-100000.0), "-100000");
        assert_eq!(fmt(0.5), "0.5");
        assert_eq!(fmt(-10.5), "-10.5");
        assert_eq!(fmt(1.0 / 3.0), "0.3333333333333333");
        assert_eq!(fmt(core::f64::consts::PI), "3.141592653589793");
        assert_eq!(fmt(0.1 + 0.2), "0.3");
        assert_eq!(fmt(1.2345678901234), "1.2345678901234");
        assert_eq!(fmt(1.2345678901234567), "1.234567890123457");
        assert_eq!(fmt(1e-4), "0.0001");
        assert_eq!(fmt(1e-5), "1e-05");
        assert_eq!(fmt(-1e-5), "-1e-05");
        assert_eq!(fmt(1e15), "1000000000000000");
        assert_eq!(fmt(1e16), "1e+16");
        assert_eq!(fmt(1e300), "1e+300");
        assert_eq!(fmt(1e-300), "1e-300");
        assert_eq!(fmt(9007199254740991.0), "9007199254740991");
        assert_eq!(fmt(9007199254740992.0), "9007199254740992");
    }

    #[test]
    fn lexer_surrogates_and_comments() {
        let mut lex = JsonLexer::new(br#""\uD800\uDC00""#, false);
        let tok = lex.next_token();
        assert_eq!(tok.kind, TokenKind::String);
        assert_eq!(lex.tmp, &[0xf0, 0x90, 0x80, 0x80]);

        let mut lex2 = JsonLexer::new(b"{/*unclosed", true);
        assert_eq!(lex2.next_token().kind, TokenKind::ObjBegin);
        let err = lex2.next_token();
        assert_eq!(err.kind, TokenKind::Error);
        assert_eq!(err.err_msg, "unclosed multi-line comment");

        // C lua_cjson only treats lowercase `0x` as hex float/int; `0X10` stops at `X`.
        let mut lex3 = JsonLexer::new(b"0X10", false);
        let tok0 = lex3.next_token();
        assert_eq!(tok0.kind, TokenKind::Integer);
        assert_eq!(tok0.integer, 0);
        let tok1 = lex3.next_token();
        assert_eq!(tok1.kind, TokenKind::Error);
        assert_eq!(tok1.err_msg, "invalid token");
        assert_eq!(tok1.index, 1);
    }

    #[test]
    fn lexer_swar_zero_copy_unescaped_and_escaped_strings() {
        // Test unescaped strings across all 8-byte SWAR alignment offsets (0..=24 bytes).
        for len in 0..=24 {
            let mut input = Vec::with_capacity(len + 2);
            input.push(b'"');
            for i in 0..len {
                input.push(b'a' + (i as u8 % 26));
            }
            input.push(b'"');
            let mut lex = JsonLexer::new(&input, false);
            let tok = lex.next_token();
            assert_eq!(tok.kind, TokenKind::String);
            assert!(lex.str_slice.is_some(), "expected zero-copy for len={len}");
            assert!(lex.tmp.is_empty(), "tmp should stay unused for len={len}");
            assert_eq!(lex.current_string(), &input[1..=len]);
        }

        // Test embedded NUL rejection at each offset in an 8-byte word.
        for nul_pos in 0..16 {
            let mut input = vec![b'"'];
            input.extend(core::iter::repeat_n(b'x', nul_pos));
            input.push(0);
            input.push(b'"');
            let mut lex = JsonLexer::new(&input, false);
            let tok = lex.next_token();
            assert_eq!(tok.kind, TokenKind::Error);
            assert_eq!(tok.err_msg, "unexpected end of string");
        }

        // Test escaped string spanning multiple 8-byte chunks.
        let mut lex = JsonLexer::new(br#""0123456789abcdef\n0123456789\"end""#, false);
        let tok = lex.next_token();
        assert_eq!(tok.kind, TokenKind::String);
        assert!(lex.str_slice.is_none());
        assert_eq!(lex.current_string(), b"0123456789abcdef\n0123456789\"end");
    }

    /// The pre-W2#21 per-byte `match` encoder, kept as the oracle for the table/SWAR path.
    fn reference_escape(src: &[u8], escape_slash: bool) -> Vec<u8> {
        let mut out = Vec::new();
        for &b in src {
            match b {
                0x08 => out.extend_from_slice(b"\\b"),
                0x09 => out.extend_from_slice(b"\\t"),
                0x0a => out.extend_from_slice(b"\\n"),
                0x0c => out.extend_from_slice(b"\\f"),
                0x0d => out.extend_from_slice(b"\\r"),
                0x00..=0x1f | 0x7f => out.extend_from_slice(format!("\\u{b:04x}").as_bytes()),
                b'"' => out.extend_from_slice(b"\\\""),
                b'\\' => out.extend_from_slice(b"\\\\"),
                b'/' if escape_slash => out.extend_from_slice(b"\\/"),
                _ => out.push(b),
            }
        }
        out
    }

    fn escaped(src: &[u8], escape_slash: bool) -> Vec<u8> {
        let mut out = b"prefix".to_vec();
        append_escaped_bytes(src, escape_slash, &mut out);
        out.split_off(6)
    }

    #[test]
    fn escape_every_byte_at_every_swar_offset() {
        for slash in [false, true] {
            for b in 0..=255u8 {
                for len in 1..=24 {
                    for at in 0..len {
                        let mut src = vec![b'a'; len];
                        src[at] = b;
                        assert_eq!(
                            escaped(&src, slash),
                            reference_escape(&src, slash),
                            "{b:#x} at {at}/{len}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn escape_fuzz_matches_reference() {
        // xorshift; half the bytes come from the escape set and its SWAR neighbours.
        const HOT: &[u8] = b"\x00\x01\x1f\x20\x21\x22\x23\x2e\x2f\x30\x5b\x5c\x5d\x7e\x7f\x80\xff";
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for _ in 0..200_000 {
            let len = (next() % 70) as usize;
            let src: Vec<u8> = (0..len)
                .map(|_| {
                    let r = next();
                    if r & 1 == 0 {
                        HOT[(r >> 8) as usize % HOT.len()]
                    } else {
                        (r >> 16) as u8
                    }
                })
                .collect();
            let slash = next() & 1 == 0;
            assert_eq!(
                escaped(&src, slash),
                reference_escape(&src, slash),
                "{src:?}"
            );
        }
    }

    #[test]
    fn escape_utf8_and_long_clean_runs_unchanged() {
        let text = "한글🙂 plain ascii text, no escapes at all; ".repeat(40);
        assert_eq!(escaped(text.as_bytes(), true), text.as_bytes());
        assert_eq!(escaped(b"a/b\"c\\d\n", false), br#"a/b\"c\\d\n"#.to_vec());
        assert_eq!(escaped(b"a/b", true), br"a\/b".to_vec());
    }

    #[test]
    fn sort_key_entries_preserves_order_for_colliding_num_and_str_keys() {
        // Numeric key 1 and string key "1" both encode to escaped bytes b"1".
        // Mixing them across >32 entries exercises quicksort partitioning and verifies
        // the original lua_next order tie-breaker is preserved.
        let mut entries = Vec::new();
        for i in 0..40usize {
            let (escaped, raw) = match i {
                5 => (b"1".to_vec(), KeyRaw::Num(1.0)),
                25 => (b"1".to_vec(), KeyRaw::Str(b"1".to_vec())),
                _ => (format!("k{i:02}").into_bytes(), KeyRaw::Num(i as f64)),
            };
            entries.push(KeyEntry {
                escaped,
                order: i,
                raw,
            });
        }
        sort_key_entries(&mut entries);
        let ones: Vec<usize> = entries
            .iter()
            .filter(|e| e.escaped == b"1")
            .map(|e| e.order)
            .collect();
        assert_eq!(ones, vec![5, 25]);
    }

    #[test]
    fn json_array_key_and_sparse_threshold_match_contract() {
        assert_eq!(json_array_key(1.0), Some(1));
        assert_eq!(json_array_key(42.0), Some(42));
        assert_eq!(json_array_key(0.0), None);
        assert_eq!(json_array_key(-1.0), None);
        assert_eq!(json_array_key(1.5), None);
        assert_eq!(json_array_key(f64::NAN), None);
        assert_eq!(json_array_key((i32::MAX as f64) + 1.0), None);

        assert!(!is_excessively_sparse_array(10, 1));
        assert!(is_excessively_sparse_array(11, 1));
        assert!(!is_excessively_sparse_array(20, 10));
        assert!(is_excessively_sparse_array(21, 10));
    }
}
