//! JSON container assembly preserves Native ownership and restart semantics.
use super::*;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct JsonValue {
    special: bool,
    comma: bool,
    colon: bool,
    value: Value,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Container {
    index: usize,
    special: *mut List,
    start: *const u8,
    value: Value,
}
#[repr(C)]
pub struct NativeVec<T> {
    size: usize,
    capacity: usize,
    items: *mut T,
}

fn cstr_prefix(bytes: &[u8]) -> &[u8] {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    &bytes[..end]
}

fn format_error_prefix_slice<'a, const N: usize>(
    buf: &'a mut [u8; N],
    format: &core::ffi::CStr,
    slice: &[u8],
) -> &'a core::ffi::CStr {
    let prefix = format
        .to_bytes()
        .strip_suffix(b"%.*s")
        .unwrap_or(format.to_bytes());
    let mut pos = crate::message::copy_fixed_message(buf, prefix);
    if pos < buf.len().saturating_sub(1) {
        let avail = buf.len() - 1 - pos;
        let bound = slice.len().min(avail);
        let end = slice[..bound]
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(bound);
        buf[pos..pos + end].copy_from_slice(&slice[..end]);
        pos += end;
        buf[pos] = 0;
    }
    core::ffi::CStr::from_bytes_until_nul(&buf[..=pos]).unwrap_or(c"")
}

fn error_slice(format: &core::ffi::CStr, slice: &[u8]) {
    let mut buf = [0u8; 1025];
    let msg = format_error_prefix_slice(&mut buf, format, slice);
    crate::message::emsg_cstr(msg);
}

#[derive(Clone, Copy)]
enum StackEntry {
    Value(JsonValue),
    OpenContainer { comma: bool, colon: bool },
}

impl StackEntry {
    fn comma(self) -> bool {
        match self {
            Self::Value(v) => v.comma,
            Self::OpenContainer { comma, .. } => comma,
        }
    }

    fn colon(self) -> bool {
        match self {
            Self::Value(v) => v.colon,
            Self::OpenContainer { colon, .. } => colon,
        }
    }

    fn clear(&mut self) {
        if let Self::Value(v) = self {
            v.value.clear();
        }
    }
}

enum ContainerKind {
    List(&'static mut List),
    Dict(&'static mut Dict),
    SpecialMap {
        outer: Value,
        list: &'static mut List,
    },
}

impl ContainerKind {
    fn is_list(&self) -> bool {
        matches!(self, Self::List(_))
    }

    fn is_dict(&self) -> bool {
        matches!(self, Self::Dict(_) | Self::SpecialMap { .. })
    }

    fn is_empty(&self) -> bool {
        match self {
            Self::List(list) => list.len == 0,
            Self::Dict(dict) => dict.table.used == 0,
            Self::SpecialMap { list, .. } => list.len == 0,
        }
    }

    fn into_value(self) -> Value {
        match self {
            Self::List(list) => Value {
                kind: LIST,
                lock: 0,
                data: Payload { list },
            },
            Self::Dict(dict) => Value {
                kind: DICT,
                lock: 0,
                data: Payload { dict },
            },
            Self::SpecialMap { outer, .. } => outer,
        }
    }
}

struct DecoderContainer {
    index: usize,
    start_pos: usize,
    kind: ContainerKind,
}

struct JsonDecoder<'a> {
    buf: &'a [u8],
    pos: usize,
    stack: Vec<StackEntry>,
    containers: Vec<DecoderContainer>,
    comma: bool,
    colon: bool,
    next: bool,
}

impl<'a> JsonDecoder<'a> {
    fn new(buf: &'a [u8], pos: usize) -> Self {
        Self {
            buf,
            pos,
            stack: Vec::new(),
            containers: Vec::new(),
            comma: false,
            colon: false,
            next: false,
        }
    }

    fn slice_error_at(&self, format: &core::ffi::CStr, pos: usize) {
        let tail = self.buf.get(pos..).unwrap_or(&[]);
        error_slice(format, cstr_prefix(tail));
    }

    fn pop_value(&mut self, mut object: JsonValue, closed_start: Option<usize>) -> i32 {
        if self.containers.is_empty() {
            self.stack.push(StackEntry::Value(object));
            return 1;
        }
        let location = closed_start.unwrap_or(self.pos);
        let stack_len = self.stack.len();
        let container = self.containers.last_mut().unwrap();
        match &mut container.kind {
            ContainerKind::List(list) => {
                if list.len != 0 && !object.comma {
                    self.slice_error_at(c"E474: Expected comma before list item: %.*s", location);
                    object.value.clear();
                    return 0;
                }
                list.append_owned(object.value);
            }
            ContainerKind::Dict(dict) if container.index == stack_len.wrapping_sub(2) => {
                if !object.colon {
                    self.slice_error_at(
                        c"E474: Expected colon before dictionary value: %.*s",
                        location,
                    );
                    object.value.clear();
                    return 0;
                }
                let Some(StackEntry::Value(mut key)) = self.stack.pop() else {
                    unreachable!();
                };
                assert!(!key.special);
                let mut numbuf = [0u8; 65];
                let key_bytes = ValueRef::from_value(&key.value)
                    .str_bytes(&mut numbuf)
                    .expect("dictionary key must be a string");
                if dict.add_owned(key_bytes, object.value) == 0 {
                    std::process::abort();
                }
                if matches!(object.value.kind, LIST | DICT) {
                    object.value.clear();
                }
                key.value.clear();
            }
            ContainerKind::SpecialMap { list, .. }
                if container.index == stack_len.wrapping_sub(2) =>
            {
                if !object.colon {
                    self.slice_error_at(
                        c"E474: Expected colon before dictionary value: %.*s",
                        location,
                    );
                    object.value.clear();
                    return 0;
                }
                let Some(StackEntry::Value(key)) = self.stack.pop() else {
                    unreachable!();
                };
                if let Some(pair) = list.append_new_list(2) {
                    pair.append_owned(key.value);
                    pair.append_owned(object.value);
                }
            }
            ContainerKind::Dict(dict) => {
                if !object.special && object.value.kind != STRING {
                    self.slice_error_at(c"E474: Expected string key: %.*s", self.pos);
                    object.value.clear();
                    return 0;
                }
                if !object.comma && dict.table.used != 0 {
                    self.slice_error_at(
                        c"E474: Expected comma before dictionary key: %.*s",
                        location,
                    );
                    object.value.clear();
                    return 0;
                }
                let mut numbuf = [0u8; 65];
                let is_null_str = ValueRef::from_value(&object.value).scalar_snapshot()
                    == Some(ScalarSnapshot::NullContainer(STRING));
                let duplicate = object.special
                    || is_null_str
                    || ValueRef::from_value(&object.value)
                        .str_bytes(&mut numbuf)
                        .is_some_and(|k| dict.find_item(k).is_some());
                if duplicate {
                    object.value.clear();
                    let closed = self.containers.pop().unwrap();
                    let start_pos = closed.start_pos;
                    let previous = self.stack[closed.index];
                    closed.kind.into_value().clear();
                    while self.stack.len() > closed.index {
                        if let Some(mut discarded) = self.stack.pop() {
                            discarded.clear();
                        }
                    }
                    self.pos = start_pos;
                    self.comma = previous.comma();
                    self.colon = previous.colon();
                    self.next = true;
                    return 1;
                }
                self.stack.push(StackEntry::Value(object));
            }
            ContainerKind::SpecialMap { .. } => {
                if !object.special && object.value.kind != STRING {
                    self.slice_error_at(c"E474: Expected string key: %.*s", self.pos);
                    object.value.clear();
                    return 0;
                }
                self.stack.push(StackEntry::Value(object));
            }
        }
        1
    }

    fn parse_number(&mut self) -> i32 {
        let start = self.pos;
        let remaining = &self.buf[start..];
        match scan_json_number(remaining) {
            Err((error, stopped)) => {
                error_slice(error, remaining);
                self.pos = start + stopped;
                0
            }
            Ok(span) => {
                let value = parse_json_number_value(remaining, &span);
                self.pos = start + span.len;
                let status = self.pop_value(
                    JsonValue {
                        special: false,
                        comma: self.comma,
                        colon: self.colon,
                        value,
                    },
                    None,
                );
                if status != 0 && !self.next {
                    self.pos -= 1;
                }
                status
            }
        }
    }

    fn parse_string(&mut self) -> i32 {
        let end = self.buf.len();
        let mut p = self.pos + 1;
        let start = p;
        let mut size = 0usize;
        let mut escaped = false;
        while p < end && self.buf[p] != b'"' {
            if self.buf[p] == b'\\' {
                escaped = true;
                p += 1;
                if p == end {
                    error_slice(c"E474: Unfinished escape sequence: %.*s", self.buf);
                    self.pos = p;
                    return 0;
                }
                match self.buf[p] {
                    b'u' => {
                        if end - p <= 4 {
                            error_slice(
                                c"E474: Unfinished unicode escape sequence: %.*s",
                                self.buf,
                            );
                            self.pos = p;
                            return 0;
                        }
                        if !self.buf[p + 1..=p + 4].iter().all(u8::is_ascii_hexdigit) {
                            error_slice(
                                c"E474: Expected four hex digits after \\u: %.*s",
                                &self.buf[p - 1..],
                            );
                            self.pos = p;
                            return 0;
                        }
                        size += 3;
                        p += 5;
                    }
                    b'\\' | b'/' | b'"' | b't' | b'b' | b'n' | b'r' | b'f' => {
                        size += 1;
                        p += 1;
                    }
                    _ => {
                        error_slice(c"E474: Unknown escape sequence: %.*s", &self.buf[p - 1..]);
                        self.pos = p;
                        return 0;
                    }
                }
            } else {
                let byte = self.buf[p];
                if byte < 0x20 {
                    error_slice(
                        c"E474: ASCII control characters cannot be present inside string: %.*s",
                        &self.buf[p..],
                    );
                    self.pos = p;
                    return 0;
                }
                if byte < 0x80 {
                    let span = if escaped {
                        1
                    } else {
                        plain_ascii_span(&self.buf[p..])
                    };
                    size += span;
                    p += span;
                    continue;
                }
                let (_, ch) = crate::utf8::decode_with_length_slice(&self.buf[p..]);
                if ch >= 0x80
                    && i32::from(byte) == ch
                    && !(ch == 0xc3 && self.buf.get(p + 1) == Some(&0x83))
                {
                    error_slice(c"E474: Only UTF-8 strings allowed: %.*s", &self.buf[p..]);
                    self.pos = p;
                    return 0;
                } else if ch > 0x10ffff {
                    error_slice(
                        c"E474: Only UTF-8 code points up to U+10FFFF are allowed to appear unescaped: %.*s",
                        &self.buf[p..],
                    );
                    self.pos = p;
                    return 0;
                }
                let bytes = crate::text_unicode::reovim_text_charlen(ch) as usize;
                size += bytes;
                p += bytes;
            }
        }
        if p >= end || self.buf[p] != b'"' {
            error_slice(c"E474: Expected string end: %.*s", self.buf);
            self.pos = p;
            return 0;
        }
        let raw = &self.buf[start..p];
        let value = if !escaped {
            decode_bytes(Some(raw), false)
        } else if size <= 256 {
            let mut buf = [0u8; 256];
            let written = decode_escaped_json_bytes(raw, &mut buf[..size]);
            decode_bytes(Some(&buf[..written]), false)
        } else {
            let mut buf = vec![0u8; size];
            let written = decode_escaped_json_bytes(raw, &mut buf);
            decode_bytes(Some(&buf[..written]), false)
        };
        self.pos = p;
        self.pop_value(
            JsonValue {
                special: value.kind != STRING,
                comma: self.comma,
                colon: self.colon,
                value,
            },
            None,
        )
    }
}

fn parse_json_int(bytes: &[u8]) -> i64 {
    let (negative, digits) = match bytes.strip_prefix(b"-") {
        Some(rest) => (true, rest),
        None => (false, bytes),
    };
    let mut value = 0u64;
    for &b in digits {
        let d = u64::from(b - b'0');
        if value < u64::MAX / 10 || (value == u64::MAX / 10 && d <= u64::MAX % 10) {
            value = value * 10 + d;
        } else {
            value = u64::MAX;
            break;
        }
    }
    if value > i64::MAX as u64 {
        if negative {
            i64::MIN
        } else {
            i64::MAX
        }
    } else if negative {
        -(value as i64)
    } else {
        value as i64
    }
}

fn parse_json_float(bytes: &[u8]) -> f64 {
    core::str::from_utf8(bytes)
        .ok()
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.0)
}

fn parse_json_number_value(remaining: &[u8], span: &JsonNumberSpan) -> Value {
    let token = &remaining[..span.len];
    if span.is_float {
        Value::from_scalar(ScalarSnapshot::Float(parse_json_float(token)), 0)
    } else {
        Value::from_scalar(ScalarSnapshot::Number(parse_json_int(token)), 0)
    }
}

fn split_u64_mp_integer(number: u64) -> [i64; 4] {
    [
        1,
        ((number >> 62) & 3) as i64,
        ((number >> 31) & 0x7fffffff) as i64,
        (number & 0x7fffffff) as i64,
    ]
}

pub(crate) fn decode_positive(out: &mut Value, number: u64) {
    if number <= i64::MAX as u64 {
        *out = Value::from_scalar(ScalarSnapshot::Number(number as i64), 0);
    } else {
        decode_special_list_with(out, MP_INTEGER, 4, |list| {
            for piece in split_u64_mp_integer(number) {
                list.append_number(piece);
            }
        });
    }
}

crate::foundations::layout!(reovim_json_layout,JsonValue{special,comma,colon,value},Container{index,special,start,value},NativeVec<JsonValue>{size,capacity,items},NativeVec<Container>{size,capacity,items});

#[derive(Debug, PartialEq, Eq)]
struct JsonNumberSpan {
    len: usize,
    is_float: bool,
}

fn scan_json_number(bytes: &[u8]) -> Result<JsonNumberSpan, (&'static core::ffi::CStr, usize)> {
    let mut pos = 0usize;
    let mut frac: Option<usize> = None;
    let mut exp: Option<usize> = None;
    let mut exp_start: Option<usize> = None;
    if bytes.first() == Some(&b'-') {
        pos += 1;
    }
    let integers = pos;
    if pos < bytes.len() {
        while pos < bytes.len() && bytes[pos].is_ascii_digit() {
            pos += 1;
        }
        if pos != integers + 1 && bytes[integers] == b'0' {
            return Err((c"E474: Leading zeroes are not allowed: %.*s", pos));
        }
        if pos < bytes.len() && pos != integers {
            let mut check = false;
            if bytes[pos] == b'.' {
                pos += 1;
                frac = Some(pos);
                while pos < bytes.len() && bytes[pos].is_ascii_digit() {
                    pos += 1;
                }
                check = pos >= bytes.len() || frac == Some(pos);
            }
            if !check && matches!(bytes[pos], b'e' | b'E') {
                pos += 1;
                exp_start = Some(pos);
                if pos < bytes.len() && matches!(bytes[pos], b'-' | b'+') {
                    pos += 1;
                }
                exp = Some(pos);
                while pos < bytes.len() && bytes[pos].is_ascii_digit() {
                    pos += 1;
                }
            }
        }
    }
    if pos == integers {
        Err((c"E474: Missing number after minus sign: %.*s", pos))
    } else if frac.is_some_and(|f| pos == f || exp_start == Some(f + 1)) {
        Err((c"E474: Missing number after decimal dot: %.*s", pos))
    } else if exp == Some(pos) {
        Err((c"E474: Missing exponent: %.*s", pos))
    } else {
        Ok(JsonNumberSpan {
            len: pos,
            is_float: frac.is_some() || exp.is_some(),
        })
    }
}

fn parse_hex4(bytes: &[u8; 4]) -> Option<i32> {
    let mut ch = 0i32;
    for &digit in bytes {
        let nibble = match digit {
            b'0'..=b'9' => digit - b'0',
            b'a'..=b'f' => digit - b'a' + 10,
            b'A'..=b'F' => digit - b'A' + 10,
            _ => return None,
        };
        ch = (ch << 4) | i32::from(nibble);
    }
    Some(ch)
}

fn decode_json_escape(ch: u8) -> Option<u8> {
    match ch {
        b'\\' => Some(b'\\'),
        b'/' => Some(b'/'),
        b'"' => Some(b'"'),
        b't' => Some(9),
        b'b' => Some(8),
        b'n' => Some(10),
        b'r' => Some(13),
        b'f' => Some(12),
        _ => None,
    }
}

fn combine_surrogate_pair(high: i32, low: i32) -> i32 {
    (low - 0xdc00) + ((high - 0xd800) << 10) + 0x10000
}

/// Pure Safe Rust UTF-8 / WTF-8 encoder for JSON `\uXXXX` scalars and unpaired surrogates,
/// matching Neovim's `utf_char2bytes`.
#[inline]
fn encode_json_codepoint_into(cp: i32, dst: &mut [u8], pos: &mut usize) {
    let c = cp as u32;
    if c < 0x80 {
        dst[*pos] = c as u8;
        *pos += 1;
    } else if c < 0x800 {
        dst[*pos] = (0xC0 | (c >> 6)) as u8;
        dst[*pos + 1] = (0x80 | (c & 0x3F)) as u8;
        *pos += 2;
    } else if c < 0x10000 {
        dst[*pos] = (0xE0 | (c >> 12)) as u8;
        dst[*pos + 1] = (0x80 | ((c >> 6) & 0x3F)) as u8;
        dst[*pos + 2] = (0x80 | (c & 0x3F)) as u8;
        *pos += 3;
    } else {
        dst[*pos] = (0xF0 | (c >> 18)) as u8;
        dst[*pos + 1] = (0x80 | ((c >> 12) & 0x3F)) as u8;
        dst[*pos + 2] = (0x80 | ((c >> 6) & 0x3F)) as u8;
        dst[*pos + 3] = (0x80 | (c & 0x3F)) as u8;
        *pos += 4;
    }
}

#[inline]
fn flush_surrogate_into(pending: &mut i32, dst: &mut [u8], pos: &mut usize) {
    if *pending != 0 {
        encode_json_codepoint_into(*pending, dst, pos);
        *pending = 0;
    }
}

/// Pure Safe Rust decoder for a pre-validated escaped JSON string body `src` into `dst`.
fn decode_escaped_json_bytes(src: &[u8], dst: &mut [u8]) -> usize {
    let mut pos = 0usize;
    let mut pending = 0i32;
    let mut i = 0usize;
    if src.len() >= 16 && src[0] != b'\\' {
        let prefix = src.iter().position(|&b| b == b'\\').unwrap_or(src.len());
        dst[..prefix].copy_from_slice(&src[..prefix]);
        pos = prefix;
        i = prefix;
    }
    while i < src.len() {
        if src[i] != b'\\' || src.get(i + 1) != Some(&b'u') {
            flush_surrogate_into(&mut pending, dst, &mut pos);
        }
        if src[i] == b'\\' {
            i += 1;
            if src[i] == b'u' {
                let hex: [u8; 4] = src[i + 1..i + 5].try_into().unwrap();
                let ch = parse_hex4(&hex).unwrap_or_else(|| std::process::abort());
                i += 4;
                if (0xd800..=0xdbff).contains(&ch) {
                    flush_surrogate_into(&mut pending, dst, &mut pos);
                    pending = ch;
                } else if (0xdc00..=0xdfff).contains(&ch) && pending != 0 {
                    let full = combine_surrogate_pair(pending, ch);
                    encode_json_codepoint_into(full, dst, &mut pos);
                    pending = 0;
                } else {
                    flush_surrogate_into(&mut pending, dst, &mut pos);
                    encode_json_codepoint_into(ch, dst, &mut pos);
                }
            } else {
                dst[pos] = decode_json_escape(src[i]).unwrap_or_else(|| std::process::abort());
                pos += 1;
            }
        } else {
            dst[pos] = src[i];
            pos += 1;
        }
        i += 1;
    }
    flush_surrogate_into(&mut pending, dst, &mut pos);
    pos
}
#[inline]
fn plain_ascii_span(bytes: &[u8]) -> usize {
    const HIGH: u64 = 0x8080808080808080;
    const ONES: u64 = 0x0101010101010101;
    let mut n = 0;
    while bytes.len() - n >= 8 {
        let word = u64::from_ne_bytes(bytes[n..n + 8].try_into().unwrap());
        let quote = word ^ 0x2222222222222222;
        let slash = word ^ 0x5c5c5c5c5c5c5c5c;
        if word & HIGH != 0
            || word.wrapping_sub(0x2020202020202020) & !word & HIGH != 0
            || quote.wrapping_sub(ONES) & !quote & HIGH != 0
            || slash.wrapping_sub(ONES) & !slash & HIGH != 0
        {
            break;
        }
        n += 8;
    }
    while n < bytes.len()
        && (0x20..0x80).contains(&bytes[n])
        && bytes[n] != b'"'
        && bytes[n] != b'\\'
    {
        n += 1;
    }
    n
}

#[inline]
fn skip_json_whitespace(bytes: &[u8]) -> usize {
    let mut n = 0;
    while n < bytes.len() && matches!(bytes[n], b' ' | 9 | 10 | 13) {
        if bytes[n] == b' ' && bytes.len() - n >= 8 && bytes[n..n + 8] == [b' '; 8] {
            n += 8;
        } else {
            n += 1;
        }
    }
    n
}
fn decode_json_slice(buf: &[u8], result: &mut Value) -> i32 {
    let initial_pos = skip_json_whitespace(buf);
    if initial_pos == buf.len() {
        crate::message::emsg_cstr(c"E474: Attempt to decode a blank string");
        return 0;
    }
    let mut dec = JsonDecoder::new(buf, initial_pos);
    *result = Value::unknown();
    let status;
    'decode: {
        'cycle: while dec.pos < dec.buf.len() {
            let ch = dec.buf[dec.pos];
            assert!(ch == b'{' || !dec.next);
            match ch {
                b'}' | b']' => {
                    if dec.containers.is_empty() {
                        error_slice(c"E474: No container to close: %.*s", &dec.buf[dec.pos..]);
                        status = 0;
                        break 'decode;
                    }
                    let last = dec.containers.last().unwrap();
                    let error = if ch == b'}' && !last.kind.is_dict() {
                        Some(c"E474: Closing list with curly bracket: %.*s")
                    } else if ch == b']' && !last.kind.is_list() {
                        Some(c"E474: Closing dictionary with square bracket: %.*s")
                    } else if dec.comma {
                        Some(c"E474: Trailing comma: %.*s")
                    } else if dec.colon {
                        Some(c"E474: Expected value after colon: %.*s")
                    } else if last.index != dec.stack.len() - 1 {
                        Some(c"E474: Expected value: %.*s")
                    } else {
                        None
                    };
                    if let Some(error) = error {
                        error_slice(error, &dec.buf[dec.pos..]);
                        status = 0;
                        break 'decode;
                    }
                    let closed = dec.containers.pop().unwrap();
                    let entry = dec.stack.pop().unwrap();
                    let value = closed.kind.into_value();
                    if dec.stack.is_empty() {
                        dec.pos += 1;
                        dec.stack.push(StackEntry::Value(JsonValue {
                            special: false,
                            comma: false,
                            colon: false,
                            value,
                        }));
                        break 'cycle;
                    }
                    if dec.pop_value(
                        JsonValue {
                            special: false,
                            comma: entry.comma(),
                            colon: entry.colon(),
                            value,
                        },
                        Some(closed.start_pos),
                    ) == 0
                    {
                        status = 0;
                        break 'decode;
                    }
                    assert!(!dec.next);
                }
                b',' => {
                    if dec.containers.is_empty() {
                        error_slice(
                            c"E474: Comma not inside container: %.*s",
                            &dec.buf[dec.pos..],
                        );
                        status = 0;
                        break 'decode;
                    }
                    let last = dec.containers.last().unwrap();
                    let empty = last.kind.is_empty();
                    let error = if dec.comma {
                        Some(c"E474: Duplicate comma: %.*s")
                    } else if dec.colon {
                        Some(c"E474: Comma after colon: %.*s")
                    } else if last.kind.is_dict() && last.index != dec.stack.len() - 1 {
                        Some(c"E474: Using comma in place of colon: %.*s")
                    } else if empty {
                        Some(c"E474: Leading comma: %.*s")
                    } else {
                        None
                    };
                    if let Some(error) = error {
                        error_slice(error, &dec.buf[dec.pos..]);
                        status = 0;
                        break 'decode;
                    }
                    dec.comma = true;
                    dec.pos += 1;
                    continue;
                }
                b':' => {
                    if dec.containers.is_empty() {
                        error_slice(
                            c"E474: Colon not inside container: %.*s",
                            &dec.buf[dec.pos..],
                        );
                        status = 0;
                        break 'decode;
                    }
                    let last = dec.containers.last().unwrap();
                    let error = if !last.kind.is_dict() {
                        Some(c"E474: Using colon not in dictionary: %.*s")
                    } else if last.index != dec.stack.len().wrapping_sub(2) {
                        Some(c"E474: Unexpected colon: %.*s")
                    } else if dec.comma {
                        Some(c"E474: Colon after comma: %.*s")
                    } else if dec.colon {
                        Some(c"E474: Duplicate colon: %.*s")
                    } else {
                        None
                    };
                    if let Some(error) = error {
                        error_slice(error, &dec.buf[dec.pos..]);
                        status = 0;
                        break 'decode;
                    }
                    dec.colon = true;
                    dec.pos += 1;
                    continue;
                }
                b' ' | 9 | 10 | 13 => {
                    dec.pos += skip_json_whitespace(&dec.buf[dec.pos..]);
                    continue;
                }
                b'n' | b't' | b'f' => {
                    let (literal, scalar, error): (&[u8], ScalarSnapshot, &core::ffi::CStr) =
                        match ch {
                            b'n' => (
                                b"null",
                                ScalarSnapshot::Special(0),
                                c"E474: Expected null: %.*s",
                            ),
                            b't' => (
                                b"true",
                                ScalarSnapshot::Bool(1),
                                c"E474: Expected true: %.*s",
                            ),
                            _ => (
                                b"false",
                                ScalarSnapshot::Bool(0),
                                c"E474: Expected false: %.*s",
                            ),
                        };
                    if !dec.buf[dec.pos..].starts_with(literal) {
                        error_slice(error, &dec.buf[dec.pos..]);
                        status = 0;
                        break 'decode;
                    }
                    dec.pos += literal.len() - 1;
                    let value = Value::from_scalar(scalar, 0);
                    if dec.pop_value(
                        JsonValue {
                            special: false,
                            comma: dec.comma,
                            colon: dec.colon,
                            value,
                        },
                        None,
                    ) == 0
                    {
                        status = 0;
                        break 'decode;
                    }
                    if dec.next {
                        continue;
                    }
                }
                b'"' => {
                    if dec.parse_string() == 0 {
                        status = 0;
                        break 'decode;
                    }
                    if dec.next {
                        continue;
                    }
                }
                b'-' | b'0'..=b'9' => {
                    if dec.parse_number() == 0 {
                        status = 0;
                        break 'decode;
                    }
                    if dec.next {
                        continue;
                    }
                }
                b'[' => {
                    let Some(list) = List::alloc_new(-3) else {
                        status = 0;
                        break 'decode;
                    };
                    list.refs += 1;
                    dec.containers.push(DecoderContainer {
                        index: dec.stack.len(),
                        start_pos: dec.pos,
                        kind: ContainerKind::List(list),
                    });
                    dec.stack.push(StackEntry::OpenContainer {
                        comma: dec.comma,
                        colon: dec.colon,
                    });
                }
                b'{' => {
                    let kind = if dec.next {
                        dec.next = false;
                        let Some((outer, list)) = decode_map_parts(-3) else {
                            status = 0;
                            break 'decode;
                        };
                        ContainerKind::SpecialMap { outer, list }
                    } else {
                        let Some(dict) = Dict::alloc_new(1) else {
                            status = 0;
                            break 'decode;
                        };
                        ContainerKind::Dict(dict)
                    };
                    dec.containers.push(DecoderContainer {
                        index: dec.stack.len(),
                        start_pos: dec.pos,
                        kind,
                    });
                    dec.stack.push(StackEntry::OpenContainer {
                        comma: dec.comma,
                        colon: dec.colon,
                    });
                }
                _ => {
                    error_slice(c"E474: Unidentified byte: %.*s", &dec.buf[dec.pos..]);
                    status = 0;
                    break 'decode;
                }
            }
            dec.comma = false;
            dec.colon = false;
            dec.pos += 1;
            if dec.containers.is_empty() {
                break 'cycle;
            }
        }
        dec.pos += skip_json_whitespace(&dec.buf[dec.pos..]);
        if dec.pos < dec.buf.len() {
            error_slice(c"E474: Trailing characters: %.*s", &dec.buf[dec.pos..]);
            status = 0;
            break 'decode;
        }
        if dec.stack.len() == 1 && dec.containers.is_empty() {
            if let Some(StackEntry::Value(entry)) = dec.stack.pop() {
                *result = entry.value;
            }
            status = 1;
            break 'decode;
        }
        error_slice(c"E474: Unexpected end of input: %.*s", dec.buf);
        status = 0;
    }
    if status == 0 {
        while let Some(container) = dec.containers.pop() {
            container.kind.into_value().clear();
        }
        while let Some(mut discarded) = dec.stack.pop() {
            discarded.clear();
        }
    }
    status
}

/// # Safety
/// Backing bytes follow Native JSON decoder bounds and termination rules; output is writable.
pub unsafe extern "C" fn reovim_json_decode(
    buffer: *const u8,
    length: usize,
    result: *mut Value,
) -> i32 {
    // SAFETY: `buffer[..length]` is readable when non-empty and `result` is a writable `Value`.
    let (buf, out) = unsafe {
        let buf = if buffer.is_null() || length == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(buffer, length)
        };
        let Some(out) = result.as_mut() else {
            return 0;
        };
        (buf, out)
    };
    decode_json_slice(buf, out)
}

#[path = "json/retired.rs"]
pub mod retired;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_json_number_accepts_integers_and_floats() {
        assert_eq!(
            scan_json_number(b"0,"),
            Ok(JsonNumberSpan {
                len: 1,
                is_float: false,
            })
        );
        assert_eq!(
            scan_json_number(b"-42]"),
            Ok(JsonNumberSpan {
                len: 3,
                is_float: false,
            })
        );
        assert_eq!(
            scan_json_number(b"3.14159 "),
            Ok(JsonNumberSpan {
                len: 7,
                is_float: true,
            })
        );
        assert_eq!(
            scan_json_number(b"-1.5e+10}"),
            Ok(JsonNumberSpan {
                len: 8,
                is_float: true,
            })
        );
        assert_eq!(
            scan_json_number(b"2E-3"),
            Ok(JsonNumberSpan {
                len: 4,
                is_float: true,
            })
        );
    }

    #[test]
    fn scan_json_number_rejects_malformed_numbers_with_expected_errors() {
        assert_eq!(
            scan_json_number(b"01"),
            Err((c"E474: Leading zeroes are not allowed: %.*s", 2))
        );
        assert_eq!(
            scan_json_number(b"-"),
            Err((c"E474: Missing number after minus sign: %.*s", 1))
        );
        assert_eq!(
            scan_json_number(b"1."),
            Err((c"E474: Missing number after decimal dot: %.*s", 2))
        );
        assert_eq!(
            scan_json_number(b"1.e5"),
            Err((c"E474: Missing number after decimal dot: %.*s", 2))
        );
        assert_eq!(
            scan_json_number(b"1e+"),
            Err((c"E474: Missing exponent: %.*s", 3))
        );
    }

    #[test]
    fn parse_hex4_decode_escape_and_surrogate_pair_work() {
        assert_eq!(parse_hex4(b"0041"), Some(0x41));
        assert_eq!(parse_hex4(b"d83D"), Some(0xd83d));
        assert_eq!(parse_hex4(b"123g"), None);

        assert_eq!(decode_json_escape(b'n'), Some(b'\n'));
        assert_eq!(decode_json_escape(b'r'), Some(b'\r'));
        assert_eq!(decode_json_escape(b't'), Some(b'\t'));
        assert_eq!(decode_json_escape(b'b'), Some(8));
        assert_eq!(decode_json_escape(b'f'), Some(12));
        assert_eq!(decode_json_escape(b'/'), Some(b'/'));
        assert_eq!(decode_json_escape(b'x'), None);

        // U+1F600 GRINNING FACE = \uD83D\uDE00
        assert_eq!(combine_surrogate_pair(0xd83d, 0xde00), 0x1f600);
    }

    #[test]
    fn plain_ascii_span_and_skip_json_whitespace_handle_swar_boundaries() {
        assert_eq!(plain_ascii_span(b"abcdefgh12345678\"tail"), 16);
        assert_eq!(plain_ascii_span(b"hello\\nworld"), 5);
        assert_eq!(plain_ascii_span(b"abc\x1fdef"), 3);
        assert_eq!(plain_ascii_span(b"abc\xc3\xa9"), 3);

        assert_eq!(skip_json_whitespace(b"          \t\r\n{\"a\":1}"), 13);
        assert_eq!(skip_json_whitespace(b"no_space"), 0);
    }

    #[test]
    fn split_u64_mp_integer_packs_large_unsigned_into_four_parts() {
        assert_eq!(
            split_u64_mp_integer(u64::MAX),
            [1, 3, 0x7fffffff, 0x7fffffff]
        );
        assert_eq!(split_u64_mp_integer((i64::MAX as u64) + 1), [1, 2, 0, 0]);
    }

    #[test]
    fn decode_escaped_json_bytes_handles_escapes_surrogates_and_prefix() {
        let mut out = [0u8; 64];
        let n = decode_escaped_json_bytes(b"0123456789abcdef\\n\\t\\\"\\\\", &mut out);
        assert_eq!(&out[..n], b"0123456789abcdef\n\t\"\\");

        // Surrogate pair U+1F600 (\uD83D\uDE00) -> 4-byte UTF-8 F0 9F 98 80
        let n = decode_escaped_json_bytes(b"\\uD83D\\uDE00", &mut out);
        assert_eq!(&out[..n], "😀".as_bytes());

        // Unpaired high surrogate \uD83D followed by ASCII -> 3-byte WTF-8 ED A0 BD + 'a'
        let n = decode_escaped_json_bytes(b"\\uD83Da", &mut out);
        assert_eq!(&out[..n], &[0xED, 0xA0, 0xBD, b'a']);

        // 2-byte and 3-byte BMP escapes (\u00E9 = é, \uD55C = 한)
        let n = decode_escaped_json_bytes(b"\\u00E9\\uD55C", &mut out);
        assert_eq!(&out[..n], "é한".as_bytes());
    }

    #[test]
    fn cstr_prefix_stops_at_first_nul() {
        assert_eq!(cstr_prefix(b"abc"), b"abc");
        assert_eq!(cstr_prefix(b"abc\0def"), b"abc");
        assert_eq!(cstr_prefix(b"\0rest"), b"");
        assert_eq!(cstr_prefix(b""), b"");
    }

    #[test]
    fn parse_json_int_and_float_match_expected_bounds() {
        assert_eq!(parse_json_int(b"0"), 0);
        assert_eq!(parse_json_int(b"-0"), 0);
        assert_eq!(parse_json_int(b"-42"), -42);
        assert_eq!(parse_json_int(b"9223372036854775807"), i64::MAX);
        assert_eq!(parse_json_int(b"9223372036854775808"), i64::MAX);
        assert_eq!(parse_json_int(b"-9223372036854775808"), i64::MIN);
        assert_eq!(parse_json_int(b"-9223372036854775809"), i64::MIN);
        assert_eq!(parse_json_int(b"99999999999999999999999"), i64::MAX);
        assert_eq!(parse_json_int(b"-99999999999999999999999"), i64::MIN);

        assert_eq!(parse_json_float(b"12.345"), 12.345);
        assert_eq!(parse_json_float(b"-1.5e+10"), -1.5e10);
        assert!(parse_json_float(b"-0.0").is_sign_negative());
        assert_eq!(parse_json_float(b"1e500"), f64::INFINITY);
        assert_eq!(parse_json_float(b"-1e500"), f64::NEG_INFINITY);

        let v_int = parse_json_number_value(
            b"-42]",
            &JsonNumberSpan {
                len: 3,
                is_float: false,
            },
        );
        assert_eq!(
            ValueRef::from_value(&v_int).scalar_snapshot(),
            Some(ScalarSnapshot::Number(-42))
        );
        let v_flt = parse_json_number_value(
            b"2E-3,",
            &JsonNumberSpan {
                len: 4,
                is_float: true,
            },
        );
        assert_eq!(
            ValueRef::from_value(&v_flt).scalar_snapshot(),
            Some(ScalarSnapshot::Float(0.002))
        );
    }

    #[test]
    fn format_error_prefix_slice_formats_and_stops_at_nul() {
        let mut buf = [0u8; 64];
        let msg = format_error_prefix_slice(&mut buf, c"E474: x: %.*s", b"abc\0def");
        assert_eq!(msg.to_bytes(), b"E474: x: abc");

        let mut small = [0u8; 12];
        let truncated = format_error_prefix_slice(&mut small, c"E474: x: %.*s", b"1234567890");
        assert_eq!(truncated.to_bytes(), b"E474: x: 12");
    }
}
