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

#[allow(clippy::too_many_arguments)]
unsafe fn json_pop(
    mut object: JsonValue,
    stack: &mut Vec<JsonValue>,
    containers: &mut Vec<Container>,
    cursor: &mut *const u8,
    next: &mut bool,
    comma: &mut bool,
    colon: &mut bool,
) -> i32 {
    // SAFETY: `object`, `stack`, `containers`, and `cursor` uphold the JSON decoder's container ownership contract.
    unsafe {
        if containers.is_empty() {
            stack.push(object);
            return 1;
        }
        let mut container = *containers.last().unwrap();
        let mut location = *cursor;
        if object.value.kind == container.value.kind
            && object.value.data.pointer == container.value.data.pointer
        {
            containers.pop();
            location = container.start;
            container = *containers.last().unwrap();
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
        } else if container.index == stack.len().wrapping_sub(2) {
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
            let mut key = stack.pop().unwrap();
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
                    *cursor,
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
                containers.pop();
                let previous = stack[container.index];
                while stack.len() > container.index {
                    let mut discarded = stack.pop().unwrap();
                    crate::value::typval_retired::entry_tv_clear(&mut discarded.value);
                }
                *cursor = container.start;
                *comma = previous.comma;
                *colon = previous.colon;
                *next = true;
                return 1;
            }
            stack.push(object);
        }
        1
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
unsafe fn error_slice(format: *const u8, start: *const u8, end: *const u8) {
    // SAFETY: Caller guarantees `format` is a NUL-terminated format string and `start..=end` is a valid slice.
    unsafe {
        retired::reovim_json_sized_error(format, end.offset_from(start) as i32, start);
    }
}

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

/// # Safety
/// Buffer bounds and Native parser stacks follow the JSON number contract.
#[allow(clippy::too_many_arguments)]
unsafe fn json_number(
    buffer: *const u8,
    length: usize,
    cursor: &mut *const u8,
    stack: &mut Vec<JsonValue>,
    containers: &mut Vec<Container>,
    next: &mut bool,
    comma: &mut bool,
    colon: &mut bool,
) -> i32 {
    // SAFETY: `buffer[..length]` is readable and `*cursor` lies within it.
    unsafe {
        let end = buffer.add(length);
        let start = *cursor;
        let remaining = core::slice::from_raw_parts(start, end.offset_from(start) as usize);
        let (p, status) = match scan_json_number(remaining) {
            Err((error, stopped)) => {
                error_slice(error.as_ptr().cast(), start, end);
                (start.add(stopped), 0)
            }
            Ok(span) => {
                let mut p = start.add(span.len);
                let mut value = Value {
                    kind: NUMBER,
                    lock: 0,
                    data: Payload { number: 0 },
                };
                if span.is_float {
                    let consumed = crate::upcalls_l4_eval::reovim_upcall_l4e_e_string2float(
                        start,
                        ptr::addr_of_mut!(value.data.float),
                    );
                    if consumed != span.len {
                        retired::reovim_json_conversion_error(
                            true,
                            span.len as i32,
                            start,
                            consumed,
                            span.len,
                        );
                    }
                    value.kind = FLOAT;
                } else {
                    let mut consumed = 0;
                    crate::text::reovim_text_str2nr(
                        start,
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
                            start,
                            consumed as usize,
                            span.len,
                        );
                    }
                }
                let status = json_pop(
                    JsonValue {
                        special: false,
                        comma: *comma,
                        colon: *colon,
                        value,
                    },
                    stack,
                    containers,
                    &mut p,
                    next,
                    comma,
                    colon,
                );
                if status != 0 && !*next {
                    p = p.sub(1);
                }
                (p, status)
            }
        };
        *cursor = p;
        status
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

#[allow(clippy::too_many_arguments)]
unsafe fn json_string(
    buffer: *const u8,
    length: usize,
    cursor: &mut *const u8,
    stack: &mut Vec<JsonValue>,
    containers: &mut Vec<Container>,
    next: &mut bool,
    comma: &mut bool,
    colon: &mut bool,
) -> i32 {
    // SAFETY: `buffer[..length]` is readable and `*cursor` points to the opening quote within it.
    unsafe {
        let end = buffer.add(length);
        let mut p = (*cursor).add(1);
        let start = p;
        let mut size = 0usize;
        let mut escaped = false;
        let status;
        'parse: {
            while p < end && *p != b'"' {
                if *p == b'\\' {
                    escaped = true;
                    p = p.add(1);
                    if p == end {
                        error_slice(
                            c"E474: Unfinished escape sequence: %.*s".as_ptr().cast(),
                            buffer,
                            end,
                        );
                        status = 0;
                        break 'parse;
                    }
                    match *p {
                        b'u' => {
                            if end.offset_from(p) <= 4 {
                                error_slice(
                                    c"E474: Unfinished unicode escape sequence: %.*s"
                                        .as_ptr()
                                        .cast(),
                                    buffer,
                                    end,
                                );
                                status = 0;
                                break 'parse;
                            }
                            if !(1..=4).all(|i| (*p.add(i)).is_ascii_hexdigit()) {
                                error_slice(
                                    c"E474: Expected four hex digits after \\u: %.*s"
                                        .as_ptr()
                                        .cast(),
                                    p.sub(1),
                                    end,
                                );
                                status = 0;
                                break 'parse;
                            }
                            size += 3;
                            p = p.add(5);
                        }
                        b'\\' | b'/' | b'"' | b't' | b'b' | b'n' | b'r' | b'f' => {
                            size += 1;
                            p = p.add(1);
                        }
                        _ => {
                            error_slice(
                                c"E474: Unknown escape sequence: %.*s".as_ptr().cast(),
                                p.sub(1),
                                end,
                            );
                            status = 0;
                            break 'parse;
                        }
                    }
                } else {
                    let byte = *p;
                    if byte < 0x20 {
                        error_slice(
                            c"E474: ASCII control characters cannot be present inside string: %.*s"
                                .as_ptr()
                                .cast(),
                            p,
                            end,
                        );
                        status = 0;
                        break 'parse;
                    }
                    if byte < 0x80 {
                        // The explicit end bounds every word read; stop before escapes, quotes or UTF-8.
                        let span = if escaped {
                            1
                        } else {
                            plain_ascii_span(core::slice::from_raw_parts(
                                p,
                                end.offset_from(p) as usize,
                            ))
                        };
                        size += span;
                        p = p.add(span);
                        continue;
                    }
                    let ch = crate::utf8::reovim_utf_ptr2char(p);
                    if ch >= 0x80
                        && i32::from(byte) == ch
                        && !(ch == 0xc3 && p.add(1) < end && *p.add(1) == 0x83)
                    {
                        error_slice(
                            c"E474: Only UTF-8 strings allowed: %.*s".as_ptr().cast(),
                            p,
                            end,
                        );
                        status = 0;
                        break 'parse;
                    } else if ch > 0x10ffff {
                        error_slice(c"E474: Only UTF-8 code points up to U+10FFFF are allowed to appear unescaped: %.*s".as_ptr().cast(),p,end);
                        status = 0;
                        break 'parse;
                    }
                    let bytes = crate::text_unicode::reovim_text_charlen(ch) as usize;
                    size += bytes;
                    p = p.add(bytes);
                }
            }
            if p >= end || *p != b'"' {
                error_slice(
                    c"E474: Expected string end: %.*s".as_ptr().cast(),
                    buffer,
                    end,
                );
                status = 0;
                break 'parse;
            }
            let text = crate::allocation::xmalloc(size + 1).cast::<u8>();
            let raw_len = p.offset_from(start) as usize;
            let written = if !escaped {
                // Validation and sizing already completed; plain bytes need no
                // surrogate/escape dispatch and keep the same owned allocation.
                ptr::copy_nonoverlapping(start, text, raw_len);
                raw_len
            } else {
                let src = core::slice::from_raw_parts(start, raw_len);
                let dst = core::slice::from_raw_parts_mut(text, size);
                decode_escaped_json_bytes(src, dst)
            };
            *text.add(written) = 0;
            let value = reovim_decode_string(text, written, false, true);
            status = json_pop(
                JsonValue {
                    special: value.kind != STRING,
                    comma: *comma,
                    colon: *colon,
                    value,
                },
                stack,
                containers,
                &mut p,
                next,
                comma,
                colon,
            );
        }
        *cursor = p;
        status
    }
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
        let end = buffer.add(length);
        let mut p = buffer.add(skip_json_whitespace(core::slice::from_raw_parts(
            buffer, length,
        )));
        if p == end {
            (crate::value::typval_retired::reovim_value_message)(
                c"E474: Attempt to decode a blank string".as_ptr().cast(),
            );
            return 0;
        }
        let mut stack = Vec::<JsonValue>::new();
        let mut containers = Vec::<Container>::new();
        (*result).kind = UNKNOWN;
        let mut comma = false;
        let mut colon = false;
        let mut next = false;
        let status;
        'decode: {
            'cycle: while p < end {
                assert!(*p == b'{' || !next);
                match *p {
                    b'}' | b']' => {
                        if containers.is_empty() {
                            error_slice(
                                c"E474: No container to close: %.*s".as_ptr().cast(),
                                p,
                                end,
                            );
                            status = 0;
                            break 'decode;
                        }
                        let last = *containers.last().unwrap();
                        let error = if *p == b'}' && last.value.kind != DICT {
                            Some(c"E474: Closing list with curly bracket: %.*s")
                        } else if *p == b']' && last.value.kind != LIST {
                            Some(c"E474: Closing dictionary with square bracket: %.*s")
                        } else if comma {
                            Some(c"E474: Trailing comma: %.*s")
                        } else if colon {
                            Some(c"E474: Expected value after colon: %.*s")
                        } else if last.index != stack.len() - 1 {
                            Some(c"E474: Expected value: %.*s")
                        } else {
                            None
                        };
                        if let Some(error) = error {
                            error_slice(error.as_ptr().cast(), p, end);
                            status = 0;
                            break 'decode;
                        }
                        if stack.len() == 1 {
                            p = p.add(1);
                            containers.pop();
                            break 'cycle;
                        }
                        let value = stack.pop().unwrap();
                        if json_pop(
                            value,
                            &mut stack,
                            &mut containers,
                            &mut p,
                            &mut next,
                            &mut comma,
                            &mut colon,
                        ) == 0
                        {
                            status = 0;
                            break 'decode;
                        }
                        assert!(!next);
                    }
                    b',' => {
                        if containers.is_empty() {
                            error_slice(
                                c"E474: Comma not inside container: %.*s".as_ptr().cast(),
                                p,
                                end,
                            );
                            status = 0;
                            break 'decode;
                        }
                        let last = *containers.last().unwrap();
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
                        let error = if comma {
                            Some(c"E474: Duplicate comma: %.*s")
                        } else if colon {
                            Some(c"E474: Comma after colon: %.*s")
                        } else if last.value.kind == DICT && last.index != stack.len() - 1 {
                            Some(c"E474: Using comma in place of colon: %.*s")
                        } else if empty {
                            Some(c"E474: Leading comma: %.*s")
                        } else {
                            None
                        };
                        if let Some(error) = error {
                            error_slice(error.as_ptr().cast(), p, end);
                            status = 0;
                            break 'decode;
                        }
                        comma = true;
                        p = p.add(1);
                        continue;
                    }
                    b':' => {
                        if containers.is_empty() {
                            error_slice(
                                c"E474: Colon not inside container: %.*s".as_ptr().cast(),
                                p,
                                end,
                            );
                            status = 0;
                            break 'decode;
                        }
                        let last = *containers.last().unwrap();
                        let error = if last.value.kind != DICT {
                            Some(c"E474: Using colon not in dictionary: %.*s")
                        } else if last.index != stack.len().wrapping_sub(2) {
                            Some(c"E474: Unexpected colon: %.*s")
                        } else if comma {
                            Some(c"E474: Colon after comma: %.*s")
                        } else if colon {
                            Some(c"E474: Duplicate colon: %.*s")
                        } else {
                            None
                        };
                        if let Some(error) = error {
                            error_slice(error.as_ptr().cast(), p, end);
                            status = 0;
                            break 'decode;
                        }
                        colon = true;
                        p = p.add(1);
                        continue;
                    }
                    b' ' | 9 | 10 | 13 => {
                        p = p.add(skip_json_whitespace(core::slice::from_raw_parts(
                            p,
                            end.offset_from(p) as usize,
                        )));
                        continue;
                    }
                    b'n' | b't' | b'f' => {
                        let (literal, kind, small, error): (&[u8], i32, i32, &core::ffi::CStr) =
                            match *p {
                                b'n' => (b"null", SPECIAL, 0, c"E474: Expected null: %.*s"),
                                b't' => (b"true", BOOL, 1, c"E474: Expected true: %.*s"),
                                _ => (b"false", BOOL, 0, c"E474: Expected false: %.*s"),
                            };
                        if end.offset_from(p) < literal.len() as isize
                            || core::slice::from_raw_parts(p, literal.len()) != literal
                        {
                            error_slice(error.as_ptr().cast(), p, end);
                            status = 0;
                            break 'decode;
                        }
                        p = p.add(literal.len() - 1);
                        let value = Value {
                            kind,
                            lock: 0,
                            data: Payload { small },
                        };
                        if json_pop(
                            JsonValue {
                                special: false,
                                comma,
                                colon,
                                value,
                            },
                            &mut stack,
                            &mut containers,
                            &mut p,
                            &mut next,
                            &mut comma,
                            &mut colon,
                        ) == 0
                        {
                            status = 0;
                            break 'decode;
                        }
                        if next {
                            continue;
                        }
                    }
                    b'"' => {
                        if json_string(
                            buffer,
                            length,
                            &mut p,
                            &mut stack,
                            &mut containers,
                            &mut next,
                            &mut comma,
                            &mut colon,
                        ) == 0
                        {
                            status = 0;
                            break 'decode;
                        }
                        if next {
                            continue;
                        }
                    }
                    b'-' | b'0'..=b'9' => {
                        if json_number(
                            buffer,
                            length,
                            &mut p,
                            &mut stack,
                            &mut containers,
                            &mut next,
                            &mut comma,
                            &mut colon,
                        ) == 0
                        {
                            status = 0;
                            break 'decode;
                        }
                        if next {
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
                        containers.push(Container {
                            index: stack.len(),
                            special: ptr::null_mut(),
                            start: p,
                            value,
                        });
                        stack.push(JsonValue {
                            special: false,
                            comma,
                            colon,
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
                        if next {
                            next = false;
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
                        containers.push(Container {
                            index: stack.len(),
                            special,
                            start: p,
                            value,
                        });
                        stack.push(JsonValue {
                            special: false,
                            comma,
                            colon,
                            value,
                        });
                    }
                    _ => {
                        error_slice(c"E474: Unidentified byte: %.*s".as_ptr().cast(), p, end);
                        status = 0;
                        break 'decode;
                    }
                }
                comma = false;
                colon = false;
                p = p.add(1);
                if containers.is_empty() {
                    break 'cycle;
                }
            }
            p = p.add(skip_json_whitespace(core::slice::from_raw_parts(
                p,
                end.offset_from(p) as usize,
            )));
            if p < end {
                error_slice(c"E474: Trailing characters: %.*s".as_ptr().cast(), p, end);
                status = 0;
                break 'decode;
            }
            if stack.len() == 1 && containers.is_empty() {
                *result = stack.pop().unwrap().value;
                status = 1;
                break 'decode;
            }
            error_slice(
                c"E474: Unexpected end of input: %.*s".as_ptr().cast(),
                buffer,
                end,
            );
            status = 0;
        }
        if status == 0 {
            while let Some(mut discarded) = stack.pop() {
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
