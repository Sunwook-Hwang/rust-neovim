//! Quoted strings own Native allocations and preserve byte offsets in highlighting.
use super::*;
unsafe extern "C" {
    fn memchr(data: *const core::ffi::c_void, byte: i32, length: usize) -> *mut core::ffi::c_void;
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Comparison {
    pub(crate) kind: i32,
    pub(crate) case: i32,
    pub(crate) inverted: bool,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct OptionToken {
    pub(crate) name: *const u8,
    pub(crate) length: usize,
    pub(crate) scope: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct NumberToken {
    pub(super) value: u64,
    pub(super) base: u8,
    pub(super) float: bool,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct Identifier {
    pub(super) scope: i32,
    pub(super) autoload: bool,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct LexError {
    pub(super) kind: i32,
    pub(super) message: *const u8,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(super) union TokenData {
    pub(super) comparison: Comparison,
    pub(super) option: OptionToken,
    pub(super) number: NumberToken,
    pub(super) closed: bool,
    pub(super) scalar: i32,
    pub(super) identifier: Identifier,
    pub(super) error: LexError,
    pub(super) raw: [MaybeUninit<u64>; 3],
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Token {
    pub(super) start: Position,
    pub(super) length: usize,
    pub(super) kind: i32,
    pub(super) data: TokenData,
}
#[derive(Clone, Copy)]
struct Shift {
    start: usize,
    length: usize,
    unknown: bool,
}
unsafe fn append(
    output: *mut *mut u8,
    capacity: &mut usize,
    size: &mut usize,
    bytes: *const u8,
    length: usize,
    reader: &super::super::Host,
) {
    unsafe {
        let needed = size.wrapping_add(length);
        if needed > *capacity {
            *capacity = needed.max(capacity.saturating_mul(2));
            *output = (reader.realloc)((*output).cast(), *capacity).cast();
        }
        ptr::copy_nonoverlapping(bytes, (*output).add(*size), length);
        *size = needed;
    }
}
unsafe fn highlight(
    state: *mut State,
    token: Token,
    column: usize,
    length: usize,
    group: &'static core::ffi::CStr,
    reader: *const super::super::Host,
) {
    unsafe {
        super::super::reovim_viml_highlight(
            state,
            Position {
                line: token.start.line,
                column,
            },
            length,
            group.as_ptr().cast(),
            reader,
        )
    }
}
/// # Safety
/// Token is a string token in the reader's buffered line. Its closed flag and span
/// come from the lexer; node owns its resulting allocation after this call.
pub(crate) unsafe fn reovim_viml_quoted_string(
    state: *mut State,
    node: *mut Node,
    token: Token,
    invalid: bool,
) {
    unsafe {
        let reader = &crate::viml::retired::reovim_viml_reader_host.0;
        let line = *(*state).reader.lines.items.add(token.start.line);
        let source = line.data.add(token.start.column);
        let closed = token.data.closed;
        let end = token.length - usize::from(closed);
        let double = token.kind == 16;
        let quote = match (double, invalid) {
            (true, false) => c"NvimDoubleQuote",
            (true, true) => c"NvimInvalidDoubleQuote",
            (false, false) => c"NvimSingleQuote",
            (false, true) => c"NvimInvalidSingleQuote",
        };
        highlight(
            state,
            token,
            token.start.column,
            1,
            quote,
            &raw const crate::viml::retired::reovim_viml_reader_host.0,
        );
        let body = match (double, invalid) {
            (true, false) => c"NvimDoubleQuotedBody",
            (true, true) => c"NvimInvalidDoubleQuotedBody",
            (false, false) => c"NvimSingleQuotedBody",
            (false, true) => c"NvimInvalidSingleQuotedBody",
        };
        let escape = match (double, invalid) {
            (true, false) => c"NvimDoubleQuotedEscape",
            (true, true) => c"NvimInvalidDoubleQuotedEscape",
            (false, false) => c"NvimSingleQuotedQuote",
            (false, true) => c"NvimInvalidSingleQuotedQuote",
        };
        let unknown = match (double, invalid) {
            (true, false) => c"NvimDoubleQuotedUnknownEscape",
            (true, true) => c"NvimInvalidDoubleQuotedUnknownEscape",
            (false, false) => c"NvimSingleQuotedUnknownEscape",
            (false, true) => c"NvimInvalidSingleQuotedUnknownEscape",
        };
        let mut storage = MaybeUninit::<Vector<Shift, 16>>::uninit();
        let shifts = storage.as_mut_ptr();
        initialize(shifts);
        let mut capacity = end - 1;
        let mut output = if capacity == 0 {
            ptr::null_mut()
        } else {
            (reader.malloc)(capacity + usize::from(!double)).cast::<u8>()
        };
        let mut size = 0;
        let mut position = 1;
        while position < end {
            let start = position;
            let special = if double { b'\\' } else { b'\'' };
            // Short escape-separated spans avoid a libc call. Longer literal
            // spans use bounded byte search, including embedded NUL bytes.
            let prefix_end = end.min(position.saturating_add(16));
            while position < prefix_end && *source.add(position) != special {
                position += 1;
            }
            if position == prefix_end && position < end {
                let found = memchr(
                    source.add(position).cast(),
                    i32::from(special),
                    end - position,
                );
                position = if found.is_null() {
                    end
                } else {
                    found.cast::<u8>().offset_from(source) as usize
                };
            }
            if position > start {
                append(
                    &mut output,
                    &mut capacity,
                    &mut size,
                    source.add(start),
                    position - start,
                    reader,
                )
            }
            if position == end {
                break;
            }
            let original = position;
            let mut unrecognized = false;
            if !double {
                append(
                    &mut output,
                    &mut capacity,
                    &mut size,
                    source.add(position),
                    1,
                    reader,
                );
                position += 2;
            } else {
                position += 1;
                if position == end {
                    append(
                        &mut output,
                        &mut capacity,
                        &mut size,
                        source.add(original),
                        1,
                        reader,
                    );
                    break;
                }
                let ch = *source.add(position);
                let mut bytes = [0u8; 9];
                let length;
                match ch {
                    b'b' | b'e' | b'f' | b'n' | b'r' | b't' | b'"' | b'\\' => {
                        bytes[0] = match ch {
                            b'b' => 8,
                            b'e' => 27,
                            b'f' => 12,
                            b'n' => 10,
                            b'r' => 13,
                            b't' => 9,
                            _ => ch,
                        };
                        position += 1;
                        length = 1;
                    }
                    b'x' | b'X' | b'u' | b'U' => {
                        if position + 1 < end && (*source.add(position + 1)).is_ascii_hexdigit() {
                            let maximum = match ch {
                                b'x' | b'X' => 2,
                                b'u' => 4,
                                _ => 8,
                            };
                            let mut number = 0i32;
                            for _ in 0..maximum {
                                if position + 1 >= end {
                                    break;
                                }
                                let digit = *source.add(position + 1);
                                if !digit.is_ascii_hexdigit() {
                                    break;
                                }
                                position += 1;
                                let value = if digit.is_ascii_digit() {
                                    digit - b'0'
                                } else {
                                    digit.to_ascii_lowercase() - b'a' + 10
                                };
                                number = number.wrapping_shl(4).wrapping_add(i32::from(value));
                            }
                            position += 1;
                            if matches!(ch, b'x' | b'X') {
                                bytes[0] = number as u8;
                                length = 1
                            } else {
                                length = crate::unicode::reovim_utf_char2bytes(
                                    number,
                                    bytes.as_mut_ptr(),
                                ) as usize;
                            }
                        } else {
                            bytes[0] = ch;
                            length = 1;
                            position += 1;
                            unrecognized = true;
                        }
                    }
                    b'0'..=b'7' => {
                        let mut number = ch - b'0';
                        position += 1;
                        for _ in 0..2 {
                            if position >= end || !(b'0'..=b'7').contains(&*source.add(position)) {
                                break;
                            }
                            number = number
                                .wrapping_shl(3)
                                .wrapping_add(*source.add(position) - b'0');
                            position += 1;
                        }
                        bytes[0] = number;
                        length = 1;
                    }
                    b'<' => {
                        let mut cursor = source.add(position);
                        let flags = 5 | if *source.add(position + 1) != b'*' {
                            8
                        } else {
                            0
                        };
                        let written = crate::keycodes::reovim_trans_special(
                            &mut cursor,
                            end - position,
                            bytes.as_mut_ptr(),
                            flags,
                            false,
                            ptr::null_mut(),
                            &raw const crate::viml::retired::reovim_key_host,
                        ) as usize;
                        if written != 0 {
                            position = cursor.offset_from(source) as usize;
                            length = written;
                        } else {
                            unrecognized = true;
                            let cluster = crate::grapheme::reovim_utfc_ptr2len(
                                source.add(position),
                                (*reader.mbyte).compose,
                            ) as usize;
                            append(
                                &mut output,
                                &mut capacity,
                                &mut size,
                                source.add(position),
                                cluster,
                                reader,
                            );
                            position += cluster;
                            length = 0;
                        }
                    }
                    _ => {
                        unrecognized = true;
                        let cluster = crate::grapheme::reovim_utfc_ptr2len(
                            source.add(position),
                            (*reader.mbyte).compose,
                        ) as usize;
                        append(
                            &mut output,
                            &mut capacity,
                            &mut size,
                            source.add(position),
                            cluster,
                            reader,
                        );
                        position += cluster;
                        length = 0;
                    }
                }
                if length != 0 {
                    append(
                        &mut output,
                        &mut capacity,
                        &mut size,
                        bytes.as_ptr(),
                        length,
                        reader,
                    )
                }
            }
            if !(*state).colors.is_null() {
                push(
                    shifts,
                    Shift {
                        start: token.start.column + original,
                        length: position - original,
                        unknown: unrecognized,
                    },
                    reader,
                )
            }
        }
        if !double && !output.is_null() {
            *output.add(size) = 0;
        }
        (*node).data.string = StringValue {
            value: output,
            size,
        };
        if !(*state).colors.is_null() {
            let mut column = token.start.column + 1;
            for index in 0..(*shifts).size {
                let shift = *(*shifts).items.add(index);
                if shift.start > column {
                    highlight(
                        state,
                        token,
                        column,
                        shift.start - column,
                        body,
                        &raw const crate::viml::retired::reovim_viml_reader_host.0,
                    )
                }
                highlight(
                    state,
                    token,
                    shift.start,
                    shift.length,
                    if shift.unknown { unknown } else { escape },
                    &raw const crate::viml::retired::reovim_viml_reader_host.0,
                );
                column = shift.start + shift.length;
            }
            if column - token.start.column < end {
                highlight(
                    state,
                    token,
                    column,
                    token.start.column + end - column,
                    body,
                    &raw const crate::viml::retired::reovim_viml_reader_host.0,
                )
            }
        }
        if closed {
            highlight(
                state,
                token,
                token.start.column + token.length - 1,
                1,
                quote,
                &raw const crate::viml::retired::reovim_viml_reader_host.0,
            )
        }
        destroy(shifts, reader);
    }
}
crate::foundations::layout!(
    reovim_parser_token_layout,
    Token {
        start,
        length,
        kind,
        data
    }
);
