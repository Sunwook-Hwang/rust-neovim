//! Quoted strings own Native allocations and preserve byte offsets in highlighting.
use super::*;
use core::ffi::CStr;

struct QuoteHighlightGroups {
    quote: &'static CStr,
    body: &'static CStr,
    escape: &'static CStr,
    unknown: &'static CStr,
}

fn quote_highlight_groups(double: bool, invalid: bool) -> QuoteHighlightGroups {
    match (double, invalid) {
        (true, false) => QuoteHighlightGroups {
            quote: c"NvimDoubleQuote",
            body: c"NvimDoubleQuotedBody",
            escape: c"NvimDoubleQuotedEscape",
            unknown: c"NvimDoubleQuotedUnknownEscape",
        },
        (true, true) => QuoteHighlightGroups {
            quote: c"NvimInvalidDoubleQuote",
            body: c"NvimInvalidDoubleQuotedBody",
            escape: c"NvimInvalidDoubleQuotedEscape",
            unknown: c"NvimInvalidDoubleQuotedUnknownEscape",
        },
        (false, false) => QuoteHighlightGroups {
            quote: c"NvimSingleQuote",
            body: c"NvimSingleQuotedBody",
            escape: c"NvimSingleQuotedQuote",
            unknown: c"NvimSingleQuotedUnknownEscape",
        },
        (false, true) => QuoteHighlightGroups {
            quote: c"NvimInvalidSingleQuote",
            body: c"NvimInvalidSingleQuotedBody",
            escape: c"NvimInvalidSingleQuotedQuote",
            unknown: c"NvimInvalidSingleQuotedUnknownEscape",
        },
    }
}

fn find_next_special(slice: &[u8], special: u8) -> usize {
    slice
        .iter()
        .position(|&b| b == special)
        .unwrap_or(slice.len())
}

fn decode_simple_escape(ch: u8) -> Option<u8> {
    match ch {
        b'b' => Some(8),
        b'e' => Some(27),
        b'f' => Some(12),
        b'n' => Some(10),
        b'r' => Some(13),
        b't' => Some(9),
        b'"' | b'\\' => Some(ch),
        _ => None,
    }
}

fn hex_escape_max_digits(ch: u8) -> usize {
    match ch {
        b'x' | b'X' => 2,
        b'u' => 4,
        _ => 8,
    }
}

fn parse_hex_escape(rest: &[u8], max_digits: usize) -> Option<(i32, usize)> {
    if !rest.first().is_some_and(u8::is_ascii_hexdigit) {
        return None;
    }
    let mut number = 0i32;
    let mut consumed = 0usize;
    for &digit in rest.iter().take(max_digits) {
        if !digit.is_ascii_hexdigit() {
            break;
        }
        let value = if digit.is_ascii_digit() {
            digit - b'0'
        } else {
            digit.to_ascii_lowercase() - b'a' + 10
        };
        number = number.wrapping_shl(4).wrapping_add(i32::from(value));
        consumed += 1;
    }
    Some((number, consumed))
}

fn parse_octal_escape(first: u8, rest: &[u8]) -> (u8, usize) {
    let mut number = first - b'0';
    let mut consumed = 0usize;
    for &digit in rest.iter().take(2) {
        if !(b'0'..=b'7').contains(&digit) {
            break;
        }
        number = number.wrapping_shl(3).wrapping_add(digit - b'0');
        consumed += 1;
    }
    (number, consumed)
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Comparison {
    pub kind: i32,
    pub case: i32,
    pub inverted: bool,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct OptionToken {
    pub name: *const u8,
    pub length: usize,
    pub scope: i32,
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
) {
    unsafe {
        let needed = size.wrapping_add(length);
        if needed > *capacity {
            *capacity = needed.max(capacity.saturating_mul(2));
            *output = crate::allocation::xrealloc((*output).cast(), *capacity).cast();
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
    // SAFETY: Caller guarantees `state`, `node`, and `token` span a valid buffered line in the reader.
    unsafe {
        let line = *(*state).reader.lines.items.add(token.start.line);
        let source = line.data.add(token.start.column);
        let closed = token.data.closed;
        let end = token.length - usize::from(closed);
        let src = core::slice::from_raw_parts(source, end);
        let double = token.kind == 16;
        let groups = quote_highlight_groups(double, invalid);
        highlight(state, token, token.start.column, 1, groups.quote);
        let mut storage = MaybeUninit::<Vector<Shift, 16>>::uninit();
        let shifts = storage.as_mut_ptr();
        initialize(shifts);
        let mut capacity = end - 1;
        let mut output = if capacity == 0 {
            ptr::null_mut()
        } else {
            crate::allocation::xmalloc(capacity + usize::from(!double)).cast::<u8>()
        };
        let mut size = 0;
        let mut position = 1;
        let special = if double { b'\\' } else { b'\'' };
        while position < end {
            let start = position;
            position += find_next_special(&src[position..], special);
            if position > start {
                append(
                    &mut output,
                    &mut capacity,
                    &mut size,
                    source.add(start),
                    position - start,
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
                    );
                    break;
                }
                let ch = src[position];
                let mut bytes = [0u8; 9];
                let length;
                if let Some(decoded) = decode_simple_escape(ch) {
                    bytes[0] = decoded;
                    position += 1;
                    length = 1;
                } else {
                    match ch {
                        b'x' | b'X' | b'u' | b'U' => {
                            if let Some((number, consumed)) =
                                parse_hex_escape(&src[position + 1..], hex_escape_max_digits(ch))
                            {
                                position += 1 + consumed;
                                if matches!(ch, b'x' | b'X') {
                                    bytes[0] = number as u8;
                                    length = 1;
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
                            let (number, consumed) = parse_octal_escape(ch, &src[position + 1..]);
                            position += 1 + consumed;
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
                            ) as usize;
                            if written != 0 {
                                position = cursor.offset_from(source) as usize;
                                length = written;
                            } else {
                                unrecognized = true;
                                let cluster = crate::grapheme::reovim_utfc_ptr2len(
                                    source.add(position),
                                    crate::value::mbyte::retired::utf_composinglike,
                                ) as usize;
                                append(
                                    &mut output,
                                    &mut capacity,
                                    &mut size,
                                    source.add(position),
                                    cluster,
                                );
                                position += cluster;
                                length = 0;
                            }
                        }
                        _ => {
                            unrecognized = true;
                            let cluster = crate::grapheme::reovim_utfc_ptr2len(
                                source.add(position),
                                crate::value::mbyte::retired::utf_composinglike,
                            ) as usize;
                            append(
                                &mut output,
                                &mut capacity,
                                &mut size,
                                source.add(position),
                                cluster,
                            );
                            position += cluster;
                            length = 0;
                        }
                    }
                }
                if length != 0 {
                    append(
                        &mut output,
                        &mut capacity,
                        &mut size,
                        bytes.as_ptr(),
                        length,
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
                    highlight(state, token, column, shift.start - column, groups.body)
                }
                highlight(
                    state,
                    token,
                    shift.start,
                    shift.length,
                    if shift.unknown {
                        groups.unknown
                    } else {
                        groups.escape
                    },
                );
                column = shift.start + shift.length;
            }
            if column - token.start.column < end {
                highlight(
                    state,
                    token,
                    column,
                    token.start.column + end - column,
                    groups.body,
                )
            }
        }
        if closed {
            highlight(
                state,
                token,
                token.start.column + token.length - 1,
                1,
                groups.quote,
            )
        }
        destroy(shifts);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_next_special_locates_escape_or_end_including_embedded_nuls() {
        assert_eq!(find_next_special(b"hello\0world\\n", b'\\'), 11);
        assert_eq!(find_next_special(b"no escapes here", b'\\'), 15);
        assert_eq!(find_next_special(b"'quoted''", b'\''), 0);
        assert_eq!(find_next_special(b"", b'\\'), 0);
    }

    #[test]
    fn decode_simple_escape_maps_viml_escapes() {
        assert_eq!(decode_simple_escape(b'b'), Some(8));
        assert_eq!(decode_simple_escape(b'e'), Some(27));
        assert_eq!(decode_simple_escape(b'f'), Some(12));
        assert_eq!(decode_simple_escape(b'n'), Some(10));
        assert_eq!(decode_simple_escape(b'r'), Some(13));
        assert_eq!(decode_simple_escape(b't'), Some(9));
        assert_eq!(decode_simple_escape(b'"'), Some(b'"'));
        assert_eq!(decode_simple_escape(b'\\'), Some(b'\\'));
        assert_eq!(decode_simple_escape(b'z'), None);
    }

    #[test]
    fn parse_hex_escape_respects_max_digits_and_invalid_prefix() {
        assert_eq!(parse_hex_escape(b"", 2), None);
        assert_eq!(parse_hex_escape(b"zz", 2), None);
        assert_eq!(parse_hex_escape(b"41rest", 2), Some((0x41, 2)));
        assert_eq!(parse_hex_escape(b"aZ", 2), Some((0x0a, 1)));
        assert_eq!(parse_hex_escape(b"00E9ff", 4), Some((0x00e9, 4)));
        assert_eq!(parse_hex_escape(b"0001F600!", 8), Some((0x1f600, 8)));
    }

    #[test]
    fn parse_octal_escape_consumes_up_to_three_octal_digits() {
        assert_eq!(parse_octal_escape(b'1', b"01x"), (0o101, 2));
        assert_eq!(parse_octal_escape(b'7', b"89"), (7, 0));
        assert_eq!(parse_octal_escape(b'3', b"777"), (0o377, 2));
        assert_eq!(parse_octal_escape(b'0', b""), (0, 0));
    }

    #[test]
    fn quote_highlight_groups_selects_valid_and_invalid_variants() {
        let dg = quote_highlight_groups(true, false);
        assert_eq!(dg.quote, c"NvimDoubleQuote");
        assert_eq!(dg.escape, c"NvimDoubleQuotedEscape");
        let sg = quote_highlight_groups(false, true);
        assert_eq!(sg.quote, c"NvimInvalidSingleQuote");
        assert_eq!(sg.escape, c"NvimInvalidSingleQuotedQuote");
    }
}
