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

fn error_slice(format: &core::ffi::CStr, slice: &[u8]) {
    // SAFETY: `format` is a NUL-terminated format string and `slice` is a valid byte range.
    unsafe {
        retired::reovim_json_sized_error(
            format.as_ptr().cast(),
            slice.len() as i32,
            slice.as_ptr(),
        );
    }
}

struct JsonDecoder<'a> {
    buf: &'a [u8],
    pos: usize,
    stack: Vec<JsonValue>,
    containers: Vec<Container>,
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

    fn pop(&mut self, mut object: JsonValue) -> i32 {
        if self.containers.is_empty() {
            self.stack.push(object);
            return 1;
        }
        // SAFETY: `self.stack`, `self.containers`, and `object` hold live Neovim `Value`s owned by this decoder on the main thread.
        unsafe {
            let mut container = *self.containers.last().unwrap();
            let mut location = self.buf[self.pos..].as_ptr();
            if object.value.kind == container.value.kind
                && object.value.data.pointer == container.value.data.pointer
            {
                self.containers.pop();
                location = container.start;
                container = *self.containers.last().unwrap();
            }
            if container.value.kind == LIST {
                let list = container.value.data.list;
                if !list.is_null() && (*list).len != 0 && !object.comma {
                    (crate::value::typval_retired::reovim_value_string_error)(
                        c"E474: Expected comma before list item: %s".as_ptr().cast(),
                        location,
                    );
                    crate::value::typval_retired::entry_tv_clear(&mut object.value);
                    return 0;
                }
                assert!(container.special.is_null());
                reovim_tv_list_append_owned_tv(list, object.value);
            } else if container.index == self.stack.len().wrapping_sub(2) {
                if !object.colon {
                    (crate::value::typval_retired::reovim_value_string_error)(
                        c"E474: Expected colon before dictionary value: %s"
                            .as_ptr()
                            .cast(),
                        location,
                    );
                    crate::value::typval_retired::entry_tv_clear(&mut object.value);
                    return 0;
                }
                let mut key = self.stack.pop().unwrap();
                if container.special.is_null() {
                    assert!(!key.special && !key.value.data.string.is_null());
                    let text = key.value.data.string;
                    let item = reovim_tv_dict_item_alloc_len(text, garray::string_len(text));
                    crate::value::typval_retired::entry_tv_clear(&mut key.value);
                    if reovim_tv_dict_add(container.value.data.dict, item) == 0 {
                        std::process::abort();
                    }
                    (*item).value = object.value;
                } else {
                    let pair = reovim_tv_list_alloc(2);
                    reovim_tv_list_append_list(container.special, pair);
                    reovim_tv_list_append_owned_tv(pair, key.value);
                    reovim_tv_list_append_owned_tv(pair, object.value);
                }
            } else {
                if !object.special && object.value.kind != STRING {
                    (crate::value::typval_retired::reovim_value_string_error)(
                        c"E474: Expected string key: %s".as_ptr().cast(),
                        self.buf[self.pos..].as_ptr(),
                    );
                    crate::value::typval_retired::entry_tv_clear(&mut object.value);
                    return 0;
                } else if !object.comma
                    && container.special.is_null()
                    && container
                        .value
                        .data
                        .dict
                        .as_ref()
                        .is_some_and(|d| d.table.used != 0)
                {
                    (crate::value::typval_retired::reovim_value_string_error)(
                        c"E474: Expected comma before dictionary key: %s"
                            .as_ptr()
                            .cast(),
                        location,
                    );
                    crate::value::typval_retired::entry_tv_clear(&mut object.value);
                    return 0;
                }
                if container.special.is_null()
                    && (object.special
                        || object.value.data.string.is_null()
                        || !reovim_tv_dict_find(
                            container.value.data.dict,
                            object.value.data.string,
                            -1,
                        )
                        .is_null())
                {
                    crate::value::typval_retired::entry_tv_clear(&mut object.value);
                    self.containers.pop();
                    let previous = self.stack[container.index];
                    while self.stack.len() > container.index {
                        let mut discarded = self.stack.pop().unwrap();
                        crate::value::typval_retired::entry_tv_clear(&mut discarded.value);
                    }
                    self.pos = container.start as usize - self.buf.as_ptr() as usize;
                    self.comma = previous.comma;
                    self.colon = previous.colon;
                    self.next = true;
                    return 1;
                }
                self.stack.push(object);
            }
            1
        }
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
                let start_ptr = remaining.as_ptr();
                let mut value = Value {
                    kind: NUMBER,
                    lock: 0,
                    data: Payload { number: 0 },
                };
                // SAFETY: `remaining` is a readable slice of `self.buf` and `span.len <= remaining.len()`.
                unsafe {
                    if span.is_float {
                        let consumed = crate::upcalls_l4_eval::reovim_upcall_l4e_e_string2float(
                            start_ptr,
                            ptr::addr_of_mut!(value.data.float),
                        );
                        if consumed != span.len {
                            retired::reovim_json_conversion_error(
                                true,
                                span.len as i32,
                                start_ptr,
                                consumed,
                                span.len,
                            );
                        }
                        value.kind = FLOAT;
                    } else {
                        let mut consumed = 0;
                        crate::text::reovim_text_str2nr(
                            start_ptr,
                            ptr::null_mut(),
                            &mut consumed,
                            0,
                            ptr::addr_of_mut!(value.data.number),
                            ptr::null_mut(),
                            span.len as i32,
                            true,
                            ptr::null_mut(),
                        );
                        if consumed != span.len as i32 {
                            retired::reovim_json_conversion_error(
                                false,
                                span.len as i32,
                                start_ptr,
                                consumed as usize,
                                span.len,
                            );
                        }
                    }
                }
                self.pos = start + span.len;
                let status = self.pop(JsonValue {
                    special: false,
                    comma: self.comma,
                    colon: self.colon,
                    value,
                });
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
        let status;
        // SAFETY: `self.buf` is a NUL-terminated JSON input slice on the main thread; `xmalloc`/`reovim_decode_string` follow Neovim string ownership.
        unsafe {
            'parse: {
                while p < end && self.buf[p] != b'"' {
                    if self.buf[p] == b'\\' {
                        escaped = true;
                        p += 1;
                        if p == end {
                            error_slice(c"E474: Unfinished escape sequence: %.*s", self.buf);
                            status = 0;
                            break 'parse;
                        }
                        match self.buf[p] {
                            b'u' => {
                                if end - p <= 4 {
                                    error_slice(
                                        c"E474: Unfinished unicode escape sequence: %.*s",
                                        self.buf,
                                    );
                                    status = 0;
                                    break 'parse;
                                }
                                if !self.buf[p + 1..=p + 4].iter().all(u8::is_ascii_hexdigit) {
                                    error_slice(
                                        c"E474: Expected four hex digits after \\u: %.*s",
                                        &self.buf[p - 1..],
                                    );
                                    status = 0;
                                    break 'parse;
                                }
                                size += 3;
                                p += 5;
                            }
                            b'\\' | b'/' | b'"' | b't' | b'b' | b'n' | b'r' | b'f' => {
                                size += 1;
                                p += 1;
                            }
                            _ => {
                                error_slice(
                                    c"E474: Unknown escape sequence: %.*s",
                                    &self.buf[p - 1..],
                                );
                                status = 0;
                                break 'parse;
                            }
                        }
                    } else {
                        let byte = self.buf[p];
                        if byte < 0x20 {
                            error_slice(
                                c"E474: ASCII control characters cannot be present inside string: %.*s",
                                &self.buf[p..],
                            );
                            status = 0;
                            break 'parse;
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
                        let ch = crate::utf8::reovim_utf_ptr2char(self.buf[p..].as_ptr());
                        if ch >= 0x80
                            && i32::from(byte) == ch
                            && !(ch == 0xc3 && self.buf.get(p + 1) == Some(&0x83))
                        {
                            error_slice(c"E474: Only UTF-8 strings allowed: %.*s", &self.buf[p..]);
                            status = 0;
                            break 'parse;
                        } else if ch > 0x10ffff {
                            error_slice(
                                c"E474: Only UTF-8 code points up to U+10FFFF are allowed to appear unescaped: %.*s",
                                &self.buf[p..],
                            );
                            status = 0;
                            break 'parse;
                        }
                        let bytes = crate::text_unicode::reovim_text_charlen(ch) as usize;
                        size += bytes;
                        p += bytes;
                    }
                }
                if p >= end || self.buf[p] != b'"' {
                    error_slice(c"E474: Expected string end: %.*s", self.buf);
                    status = 0;
                    break 'parse;
                }
                let text = crate::allocation::xmalloc(size + 1).cast::<u8>();
                let raw = &self.buf[start..p];
                let dst = core::slice::from_raw_parts_mut(text, size + 1);
                let written = if !escaped {
                    dst[..raw.len()].copy_from_slice(raw);
                    raw.len()
                } else {
                    decode_escaped_json_bytes(raw, &mut dst[..size])
                };
                dst[written] = 0;
                let value = reovim_decode_string(text, written, false, true);
                self.pos = p;
                return self.pop(JsonValue {
                    special: value.kind != STRING,
                    comma: self.comma,
                    colon: self.colon,
                    value,
                });
            }
        }
        self.pos = p;
        status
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

/// # Safety
/// Output is writable and the msgpack type table remains alive.
pub unsafe extern "C" fn reovim_decode_positive(output: *mut Value, number: u64) {
    // SAFETY: Caller guarantees `output` is writable and msgpack type tables are initialized.
    unsafe {
        if number <= i64::MAX as u64 {
            *output = Value {
                kind: NUMBER,
                lock: 0,
                data: Payload {
                    number: number as i64,
                },
            };
        } else {
            let list = reovim_tv_list_alloc(4);
            (*list).refs += 1;
            reovim_decode_special(
                output,
                MP_INTEGER,
                Value {
                    kind: LIST,
                    lock: 0,
                    data: Payload { list },
                },
            );
            for piece in split_u64_mp_integer(number) {
                reovim_tv_list_append_number(list, piece);
            }
        }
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
/// # Safety
/// Backing bytes follow Native JSON decoder bounds and termination rules; output is writable.
pub unsafe extern "C" fn reovim_json_decode(
    buffer: *const u8,
    length: usize,
    result: *mut Value,
) -> i32 {
    // SAFETY: `buffer[..length]` is readable and `result` is a writable `Value`.
    unsafe {
        let buf = core::slice::from_raw_parts(buffer, length);
        let initial_pos = skip_json_whitespace(buf);
        if initial_pos == buf.len() {
            (crate::value::typval_retired::reovim_value_message)(
                c"E474: Attempt to decode a blank string".as_ptr().cast(),
            );
            return 0;
        }
        let mut dec = JsonDecoder::new(buf, initial_pos);
        (*result).kind = UNKNOWN;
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
                        let last = *dec.containers.last().unwrap();
                        let error = if ch == b'}' && last.value.kind != DICT {
                            Some(c"E474: Closing list with curly bracket: %.*s")
                        } else if ch == b']' && last.value.kind != LIST {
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
                        if dec.stack.len() == 1 {
                            dec.pos += 1;
                            dec.containers.pop();
                            break 'cycle;
                        }
                        let value = dec.stack.pop().unwrap();
                        if dec.pop(value) == 0 {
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
                        let last = *dec.containers.last().unwrap();
                        let empty = if last.special.is_null() {
                            if last.value.kind == DICT {
                                last.value
                                    .data
                                    .dict
                                    .as_ref()
                                    .is_none_or(|d| d.table.used == 0)
                            } else {
                                last.value.data.list.as_ref().is_none_or(|l| l.len == 0)
                            }
                        } else {
                            last.special.as_ref().is_none_or(|l| l.len == 0)
                        };
                        let error = if dec.comma {
                            Some(c"E474: Duplicate comma: %.*s")
                        } else if dec.colon {
                            Some(c"E474: Comma after colon: %.*s")
                        } else if last.value.kind == DICT && last.index != dec.stack.len() - 1 {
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
                        let last = *dec.containers.last().unwrap();
                        let error = if last.value.kind != DICT {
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
                        let (literal, kind, small, error): (&[u8], i32, i32, &core::ffi::CStr) =
                            match ch {
                                b'n' => (b"null", SPECIAL, 0, c"E474: Expected null: %.*s"),
                                b't' => (b"true", BOOL, 1, c"E474: Expected true: %.*s"),
                                _ => (b"false", BOOL, 0, c"E474: Expected false: %.*s"),
                            };
                        if !dec.buf[dec.pos..].starts_with(literal) {
                            error_slice(error, &dec.buf[dec.pos..]);
                            status = 0;
                            break 'decode;
                        }
                        dec.pos += literal.len() - 1;
                        let value = Value {
                            kind,
                            lock: 0,
                            data: Payload { small },
                        };
                        if dec.pop(JsonValue {
                            special: false,
                            comma: dec.comma,
                            colon: dec.colon,
                            value,
                        }) == 0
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
                        let list = reovim_tv_list_alloc(-3);
                        (*list).refs += 1;
                        let value = Value {
                            kind: LIST,
                            lock: 0,
                            data: Payload { list },
                        };
                        dec.containers.push(Container {
                            index: dec.stack.len(),
                            special: ptr::null_mut(),
                            start: dec.buf[dec.pos..].as_ptr(),
                            value,
                        });
                        dec.stack.push(JsonValue {
                            special: false,
                            comma: dec.comma,
                            colon: dec.colon,
                            value,
                        });
                    }
                    b'{' => {
                        let mut value = Value {
                            kind: UNKNOWN,
                            lock: 0,
                            data: Payload { number: 0 },
                        };
                        let special;
                        if dec.next {
                            dec.next = false;
                            special = reovim_decode_map(&mut value, -3);
                        } else {
                            let dict = reovim_tv_dict_alloc();
                            (*dict).refs += 1;
                            value = Value {
                                kind: DICT,
                                lock: 0,
                                data: Payload { dict },
                            };
                            special = ptr::null_mut();
                        }
                        dec.containers.push(Container {
                            index: dec.stack.len(),
                            special,
                            start: dec.buf[dec.pos..].as_ptr(),
                            value,
                        });
                        dec.stack.push(JsonValue {
                            special: false,
                            comma: dec.comma,
                            colon: dec.colon,
                            value,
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
                *result = dec.stack.pop().unwrap().value;
                status = 1;
                break 'decode;
            }
            error_slice(c"E474: Unexpected end of input: %.*s", dec.buf);
            status = 0;
        }
        if status == 0 {
            while let Some(mut discarded) = dec.stack.pop() {
                crate::value::typval_retired::entry_tv_clear(&mut discarded.value);
            }
        }
        status
    }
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
}
