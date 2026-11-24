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
impl<T: Copy> NativeVec<T> {
    unsafe fn push(&mut self, _h: &DecodeHost, item: T) {
        unsafe {
            if self.size == self.capacity {
                self.capacity = if self.capacity == 0 {
                    8
                } else {
                    self.capacity * 2
                };
                self.items =
                    retired::xrealloc(self.items.cast(), self.capacity * core::mem::size_of::<T>())
                        .cast();
            }
            self.items.add(self.size).write(item);
            self.size += 1;
        }
    }
    unsafe fn pop(&mut self) -> T {
        unsafe {
            self.size -= 1;
            self.items.add(self.size).read()
        }
    }
    unsafe fn last(&self) -> T {
        unsafe { self.items.add(self.size - 1).read() }
    }
}
unsafe fn dictionary_len(dict: *const Dict) -> usize {
    unsafe {
        if dict.is_null() {
            0
        } else {
            (*dict).table.used
        }
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn pop_value(
    h: &DecodeHost,
    mut object: JsonValue,
    stack: *mut NativeVec<JsonValue>,
    containers: *mut NativeVec<Container>,
    cursor: *mut *const u8,
    next: *mut bool,
    comma: *mut bool,
    colon: *mut bool,
) -> i32 {
    unsafe {
        let v = value_host();
        if (*containers).size == 0 {
            (*stack).push(h, object);
            return 1;
        }
        let mut container = (*containers).last();
        let mut location = *cursor;
        if object.value.kind == container.value.kind
            && object.value.data.pointer == container.value.data.pointer
        {
            (*containers).pop();
            location = container.start;
            container = (*containers).last();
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
            reovim_tv_list_append_owned_tv(v, list, object.value);
        } else if container.index == (*stack).size.wrapping_sub(2) {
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
            let mut key = (*stack).pop();
            if container.special.is_null() {
                assert!(!key.special && !key.value.data.string.is_null());
                let text = key.value.data.string;
                let item = reovim_tv_dict_item_alloc_len(v, text, garray::string_len(text));
                crate::value::typval_retired::entry_tv_clear(&mut key.value);
                if reovim_tv_dict_add(v, container.value.data.dict, item) == 0 {
                    std::process::abort();
                }
                (*item).value = object.value;
            } else {
                let pair = reovim_tv_list_alloc(v, 2);
                reovim_tv_list_append_list(v, container.special, pair);
                reovim_tv_list_append_owned_tv(v, pair, key.value);
                reovim_tv_list_append_owned_tv(v, pair, object.value);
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
                && dictionary_len(container.value.data.dict) != 0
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
                        v,
                        container.value.data.dict,
                        object.value.data.string,
                        -1,
                    )
                    .is_null())
            {
                crate::value::typval_retired::entry_tv_clear(&mut object.value);
                (*containers).pop();
                let previous = *(*stack).items.add(container.index);
                while (*stack).size > container.index {
                    let mut discarded = (*stack).pop();
                    crate::value::typval_retired::entry_tv_clear(&mut discarded.value);
                }
                *cursor = container.start;
                *comma = previous.comma;
                *colon = previous.colon;
                *next = true;
                return 1;
            }
            (*stack).push(h, object);
        }
        1
    }
}
/// # Safety
/// Native stacks and output cursor satisfy the decoder's container ownership contract.
pub unsafe extern "C" fn reovim_json_pop(
    host: *const DecodeHost,
    object: JsonValue,
    stack: *mut NativeVec<JsonValue>,
    containers: *mut NativeVec<Container>,
    cursor: *mut *const u8,
    next: *mut bool,
    comma: *mut bool,
    colon: *mut bool,
) -> i32 {
    unsafe {
        pop_value(
            &*host, object, stack, containers, cursor, next, comma, colon,
        )
    }
}
/// # Safety
/// Output is writable and the msgpack type table remains alive.
pub unsafe extern "C" fn reovim_decode_positive(
    host: *const DecodeHost,
    output: *mut Value,
    number: u64,
) {
    unsafe {
        let h = &*host;
        let v = value_host();
        if number <= i64::MAX as u64 {
            *output = Value {
                kind: NUMBER,
                lock: 0,
                data: Payload {
                    number: number as i64,
                },
            };
        } else {
            let list = reovim_tv_list_alloc(v, 4);
            (*list).refs += 1;
            reovim_decode_special(
                h,
                output,
                MP_INTEGER,
                Value {
                    kind: LIST,
                    lock: 0,
                    data: Payload { list },
                },
            );
            for piece in [
                1,
                (number >> 62) & 3,
                (number >> 31) & 0x7fffffff,
                number & 0x7fffffff,
            ] {
                reovim_tv_list_append_number(v, list, piece as i64);
            }
        }
    }
}
crate::foundations::layout!(reovim_json_layout,JsonValue{special,comma,colon,value},Container{index,special,start,value},NativeVec<JsonValue>{size,capacity,items},NativeVec<Container>{size,capacity,items});
unsafe fn error_slice(_h: &DecodeHost, format: *const u8, start: *const u8, end: *const u8) {
    unsafe {
        retired::reovim_json_sized_error(format, end.offset_from(start) as i32, start);
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn parse_number(
    h: &DecodeHost,
    buffer: *const u8,
    length: usize,
    cursor: *mut *const u8,
    stack: *mut NativeVec<JsonValue>,
    containers: *mut NativeVec<Container>,
    next: *mut bool,
    comma: *mut bool,
    colon: *mut bool,
) -> i32 {
    unsafe {
        let end = buffer.add(length);
        let mut p = *cursor;
        let start = p;
        let mut frac = ptr::null();
        let mut exp = ptr::null();
        let mut exp_start = ptr::null();
        let status;
        'parse: {
            if *p == b'-' {
                p = p.add(1);
            }
            let integers = p;
            if p < end {
                while p < end && (*p).is_ascii_digit() {
                    p = p.add(1);
                }
                if p != integers.add(1) && *integers == b'0' {
                    error_slice(
                        h,
                        c"E474: Leading zeroes are not allowed: %.*s"
                            .as_ptr()
                            .cast(),
                        start,
                        end,
                    );
                    status = 0;
                    break 'parse;
                }
                if p < end && p != integers {
                    let mut check = false;
                    if *p == b'.' {
                        p = p.add(1);
                        frac = p;
                        while p < end && (*p).is_ascii_digit() {
                            p = p.add(1);
                        }
                        check = p >= end || p == frac;
                    }
                    if !check && matches!(*p, b'e' | b'E') {
                        p = p.add(1);
                        exp_start = p;
                        if p < end && matches!(*p, b'-' | b'+') {
                            p = p.add(1);
                        }
                        exp = p;
                        while p < end && (*p).is_ascii_digit() {
                            p = p.add(1);
                        }
                    }
                }
            }
            let error = if p == integers {
                Some(c"E474: Missing number after minus sign: %.*s")
            } else if p == frac || (!frac.is_null() && exp_start == frac.add(1)) {
                Some(c"E474: Missing number after decimal dot: %.*s")
            } else if p == exp {
                Some(c"E474: Missing exponent: %.*s")
            } else {
                None
            };
            if let Some(error) = error {
                error_slice(h, error.as_ptr().cast(), start, end);
                status = 0;
                break 'parse;
            }
            let mut value = Value {
                kind: NUMBER,
                lock: 0,
                data: Payload { number: 0 },
            };
            let expected = p.offset_from(start) as usize;
            if !frac.is_null() || !exp.is_null() {
                let consumed = expression::reovim_string2float(
                    (*crate::host_tables::evaluator()).expression(),
                    start,
                    ptr::addr_of_mut!(value.data.float),
                );
                if consumed != expected {
                    retired::reovim_json_conversion_error(
                        true,
                        expected as i32,
                        start,
                        consumed,
                        expected,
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
                    expected as i32,
                    true,
                    ptr::null_mut(),
                );
                if consumed != expected as i32 {
                    retired::reovim_json_conversion_error(
                        false,
                        expected as i32,
                        start,
                        consumed as usize,
                        expected,
                    );
                }
            }
            status = pop_value(
                h,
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
        }
        *cursor = p;
        status
    }
}
/// # Safety
/// Buffer bounds and Native parser stacks follow the JSON number contract.
pub unsafe extern "C" fn reovim_json_number(
    host: *const DecodeHost,
    buffer: *const u8,
    length: usize,
    cursor: *mut *const u8,
    stack: *mut NativeVec<JsonValue>,
    containers: *mut NativeVec<Container>,
    next: *mut bool,
    comma: *mut bool,
    colon: *mut bool,
) -> i32 {
    unsafe {
        parse_number(
            &*host, buffer, length, cursor, stack, containers, next, comma, colon,
        )
    }
}
unsafe fn flush_surrogate(pending: &mut i32, out: &mut *mut u8) {
    unsafe {
        if *pending != 0 {
            *out = (*out).add(crate::unicode::reovim_utf_char2bytes(*pending, *out) as usize);
            *pending = 0;
        }
    }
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
unsafe fn parse_string(
    h: &DecodeHost,
    buffer: *const u8,
    length: usize,
    cursor: *mut *const u8,
    stack: *mut NativeVec<JsonValue>,
    containers: *mut NativeVec<Container>,
    next: *mut bool,
    comma: *mut bool,
    colon: *mut bool,
) -> i32 {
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
                            h,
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
                                    h,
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
                                    h,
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
                                h,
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
                            h,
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
                            h,
                            c"E474: Only UTF-8 strings allowed: %.*s".as_ptr().cast(),
                            p,
                            end,
                        );
                        status = 0;
                        break 'parse;
                    } else if ch > 0x10ffff {
                        error_slice(h,c"E474: Only UTF-8 code points up to U+10FFFF are allowed to appear unescaped: %.*s".as_ptr().cast(),p,end);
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
                    h,
                    c"E474: Expected string end: %.*s".as_ptr().cast(),
                    buffer,
                    end,
                );
                status = 0;
                break 'parse;
            }
            let text = crate::allocation::xmalloc(size + 1).cast::<u8>();
            let mut output = text;
            let mut pending = 0;
            let mut t = start;
            if !escaped {
                // Validation and sizing already completed; plain bytes need no
                // surrogate/escape dispatch and keep the same owned allocation.
                let length = p.offset_from(start) as usize;
                ptr::copy_nonoverlapping(start, output, length);
                output = output.add(length);
            } else {
                let length = p.offset_from(start) as usize;
                if length >= 16 && *start != b'\\' {
                    let first = crate::text::reovim_text_memscan(start, b'\\' as _, length);
                    let prefix = first.offset_from(start) as usize;
                    ptr::copy_nonoverlapping(start, output, prefix);
                    output = output.add(prefix);
                    t = first;
                }
                while t < p {
                    if *t != b'\\' || *t.add(1) != b'u' {
                        flush_surrogate(&mut pending, &mut output);
                    }
                    if *t == b'\\' {
                        t = t.add(1);
                        if *t == b'u' {
                            let mut ch = 0i32;
                            for i in 1..=4 {
                                let digit = *t.add(i);
                                ch = (ch << 4)
                                    | i32::from(match digit {
                                        b'0'..=b'9' => digit - b'0',
                                        b'a'..=b'f' => digit - b'a' + 10,
                                        _ => digit - b'A' + 10,
                                    });
                            }
                            t = t.add(4);
                            if (0xd800..=0xdbff).contains(&ch) {
                                flush_surrogate(&mut pending, &mut output);
                                pending = ch;
                            } else if (0xdc00..=0xdfff).contains(&ch) && pending != 0 {
                                let full = (ch - 0xdc00) + ((pending - 0xd800) << 10) + 0x10000;
                                output = output
                                    .add(crate::unicode::reovim_utf_char2bytes(full, output)
                                        as usize);
                                pending = 0;
                            } else {
                                flush_surrogate(&mut pending, &mut output);
                                output =
                                    output
                                        .add(crate::unicode::reovim_utf_char2bytes(ch, output)
                                            as usize);
                            }
                        } else {
                            *output = match *t {
                                b'\\' => b'\\',
                                b'/' => b'/',
                                b'"' => b'"',
                                b't' => 9,
                                b'b' => 8,
                                b'n' => 10,
                                b'r' => 13,
                                b'f' => 12,
                                _ => std::process::abort(),
                            };
                            output = output.add(1);
                        }
                    } else {
                        *output = *t;
                        output = output.add(1);
                    }
                    t = t.add(1);
                }
                flush_surrogate(&mut pending, &mut output);
            }
            *output = 0;
            let value =
                reovim_decode_string(h, text, output.offset_from(text) as usize, false, true);
            status = pop_value(
                h,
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
/// # Safety
/// Bounds, terminated backing storage and parser stacks obey the Native JSON string contract.
pub unsafe extern "C" fn reovim_json_string(
    host: *const DecodeHost,
    buffer: *const u8,
    length: usize,
    cursor: *mut *const u8,
    stack: *mut NativeVec<JsonValue>,
    containers: *mut NativeVec<Container>,
    next: *mut bool,
    comma: *mut bool,
    colon: *mut bool,
) -> i32 {
    unsafe {
        parse_string(
            &*host, buffer, length, cursor, stack, containers, next, comma, colon,
        )
    }
}
unsafe fn list_len(list: *const List) -> i32 {
    unsafe { if list.is_null() { 0 } else { (*list).len } }
}
#[inline]
unsafe fn skip_json_whitespace(mut p: *const u8, end: *const u8) -> *const u8 {
    unsafe {
        while p < end && matches!(*p, b' ' | 9 | 10 | 13) {
            if *p == b' ' && end.offset_from(p) >= 8 && p.cast::<[u8; 8]>().read() == [b' '; 8] {
                p = p.add(8);
            } else {
                p = p.add(1);
            }
        }
        p
    }
}
unsafe fn decode_json(h: &DecodeHost, buffer: *const u8, length: usize, result: *mut Value) -> i32 {
    unsafe {
        let v = value_host();
        let end = buffer.add(length);
        let mut p = skip_json_whitespace(buffer, end);
        if p == end {
            (crate::value::typval_retired::reovim_value_message)(
                c"E474: Attempt to decode a blank string".as_ptr().cast(),
            );
            return 0;
        }
        let mut stack = NativeVec::<JsonValue> {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        };
        let mut containers = NativeVec::<Container> {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        };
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
                        if containers.size == 0 {
                            error_slice(
                                h,
                                c"E474: No container to close: %.*s".as_ptr().cast(),
                                p,
                                end,
                            );
                            status = 0;
                            break 'decode;
                        }
                        let last = containers.last();
                        let error = if *p == b'}' && last.value.kind != DICT {
                            Some(c"E474: Closing list with curly bracket: %.*s")
                        } else if *p == b']' && last.value.kind != LIST {
                            Some(c"E474: Closing dictionary with square bracket: %.*s")
                        } else if comma {
                            Some(c"E474: Trailing comma: %.*s")
                        } else if colon {
                            Some(c"E474: Expected value after colon: %.*s")
                        } else if last.index != stack.size - 1 {
                            Some(c"E474: Expected value: %.*s")
                        } else {
                            None
                        };
                        if let Some(error) = error {
                            error_slice(h, error.as_ptr().cast(), p, end);
                            status = 0;
                            break 'decode;
                        }
                        if stack.size == 1 {
                            p = p.add(1);
                            containers.pop();
                            break 'cycle;
                        }
                        let value = stack.pop();
                        if pop_value(
                            h,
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
                        if containers.size == 0 {
                            error_slice(
                                h,
                                c"E474: Comma not inside container: %.*s".as_ptr().cast(),
                                p,
                                end,
                            );
                            status = 0;
                            break 'decode;
                        }
                        let last = containers.last();
                        let empty = if last.special.is_null() {
                            if last.value.kind == DICT {
                                dictionary_len(last.value.data.dict) == 0
                            } else {
                                list_len(last.value.data.list) == 0
                            }
                        } else {
                            list_len(last.special) == 0
                        };
                        let error = if comma {
                            Some(c"E474: Duplicate comma: %.*s")
                        } else if colon {
                            Some(c"E474: Comma after colon: %.*s")
                        } else if last.value.kind == DICT && last.index != stack.size - 1 {
                            Some(c"E474: Using comma in place of colon: %.*s")
                        } else if empty {
                            Some(c"E474: Leading comma: %.*s")
                        } else {
                            None
                        };
                        if let Some(error) = error {
                            error_slice(h, error.as_ptr().cast(), p, end);
                            status = 0;
                            break 'decode;
                        }
                        comma = true;
                        p = p.add(1);
                        continue;
                    }
                    b':' => {
                        if containers.size == 0 {
                            error_slice(
                                h,
                                c"E474: Colon not inside container: %.*s".as_ptr().cast(),
                                p,
                                end,
                            );
                            status = 0;
                            break 'decode;
                        }
                        let last = containers.last();
                        let error = if last.value.kind != DICT {
                            Some(c"E474: Using colon not in dictionary: %.*s")
                        } else if last.index != stack.size.wrapping_sub(2) {
                            Some(c"E474: Unexpected colon: %.*s")
                        } else if comma {
                            Some(c"E474: Colon after comma: %.*s")
                        } else if colon {
                            Some(c"E474: Duplicate colon: %.*s")
                        } else {
                            None
                        };
                        if let Some(error) = error {
                            error_slice(h, error.as_ptr().cast(), p, end);
                            status = 0;
                            break 'decode;
                        }
                        colon = true;
                        p = p.add(1);
                        continue;
                    }
                    b' ' | 9 | 10 | 13 => {
                        p = skip_json_whitespace(p, end);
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
                            error_slice(h, error.as_ptr().cast(), p, end);
                            status = 0;
                            break 'decode;
                        }
                        p = p.add(literal.len() - 1);
                        let value = Value {
                            kind,
                            lock: 0,
                            data: Payload { small },
                        };
                        if pop_value(
                            h,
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
                        if parse_string(
                            h,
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
                        if parse_number(
                            h,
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
                        let list = reovim_tv_list_alloc(v, -3);
                        (*list).refs += 1;
                        let value = Value {
                            kind: LIST,
                            lock: 0,
                            data: Payload { list },
                        };
                        containers.push(
                            h,
                            Container {
                                index: stack.size,
                                special: ptr::null_mut(),
                                start: p,
                                value,
                            },
                        );
                        stack.push(
                            h,
                            JsonValue {
                                special: false,
                                comma,
                                colon,
                                value,
                            },
                        );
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
                            special = reovim_decode_map(h, &mut value, -3);
                        } else {
                            let dict = reovim_tv_dict_alloc(v);
                            (*dict).refs += 1;
                            value = Value {
                                kind: DICT,
                                lock: 0,
                                data: Payload { dict },
                            };
                            special = ptr::null_mut();
                        }
                        containers.push(
                            h,
                            Container {
                                index: stack.size,
                                special,
                                start: p,
                                value,
                            },
                        );
                        stack.push(
                            h,
                            JsonValue {
                                special: false,
                                comma,
                                colon,
                                value,
                            },
                        );
                    }
                    _ => {
                        error_slice(h, c"E474: Unidentified byte: %.*s".as_ptr().cast(), p, end);
                        status = 0;
                        break 'decode;
                    }
                }
                comma = false;
                colon = false;
                p = p.add(1);
                if containers.size == 0 {
                    break 'cycle;
                }
            }
            p = skip_json_whitespace(p, end);
            if p < end {
                error_slice(
                    h,
                    c"E474: Trailing characters: %.*s".as_ptr().cast(),
                    p,
                    end,
                );
                status = 0;
                break 'decode;
            }
            if stack.size == 1 && containers.size == 0 {
                *result = stack.pop().value;
                status = 1;
                break 'decode;
            }
            error_slice(
                h,
                c"E474: Unexpected end of input: %.*s".as_ptr().cast(),
                buffer,
                end,
            );
            status = 0;
        }
        if status == 0 {
            while stack.size != 0 {
                let mut discarded = stack.pop();
                crate::value::typval_retired::entry_tv_clear(&mut discarded.value);
            }
        }
        crate::allocation::xfree(stack.items.cast());
        crate::allocation::xfree(containers.items.cast());
        status
    }
}
/// # Safety
/// Backing bytes follow Native JSON decoder bounds and termination rules; output is writable.
pub unsafe extern "C" fn reovim_json_decode(
    host: *const DecodeHost,
    buffer: *const u8,
    length: usize,
    result: *mut Value,
) -> i32 {
    unsafe { decode_json(&*host, buffer, length, result) }
}

#[path = "json/retired.rs"]
pub(crate) mod retired;
