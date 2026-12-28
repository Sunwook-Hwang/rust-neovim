//! Quoted strings own `Vec<u8>` payloads and preserve byte offsets in highlighting.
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Comparison {
    pub kind: i32,
    pub case: i32,
    pub inverted: bool,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum TokenData<'a> {
    None,
    Comparison(Comparison),
    Option {
        name: &'a [u8],
        scope: i32,
    },
    Number {
        value: u64,
        base: u8,
        float: bool,
    },
    Closed(bool),
    Scalar(i32),
    Identifier {
        scope: i32,
        autoload: bool,
    },
    Invalid {
        suggested: i32,
        message: &'static CStr,
        scope: i32,
    },
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Token<'a> {
    pub(crate) start: Position,
    pub(crate) length: usize,
    pub(crate) kind: i32,
    pub(crate) data: TokenData<'a>,
}

impl<'a> Token<'a> {
    pub(crate) fn is_closed(&self) -> bool {
        matches!(self.data, TokenData::Closed(true))
    }

    pub(crate) fn scalar(&self) -> i32 {
        match self.data {
            TokenData::Scalar(v) => v,
            _ => 0,
        }
    }

    pub(crate) fn identifier(&self) -> (i32, bool) {
        match self.data {
            TokenData::Identifier { scope, autoload } => (scope, autoload),
            _ => (0, false),
        }
    }

    pub(crate) fn comparison(&self) -> Comparison {
        match self.data {
            TokenData::Comparison(c) => c,
            _ => Comparison {
                kind: 0,
                case: 0,
                inverted: false,
            },
        }
    }

    pub(crate) fn number(&self) -> (u64, u8, bool) {
        match self.data {
            TokenData::Number { value, base, float } => (value, base, float),
            _ => (0, 0, false),
        }
    }

    pub(crate) fn option(&self) -> (i32, &'a [u8]) {
        match self.data {
            TokenData::Option { scope, name } => (scope, name),
            TokenData::Invalid { scope, .. } => (scope, &[]),
            _ => (0, &[]),
        }
    }

    pub(crate) fn invalid(&self) -> (i32, &'static CStr) {
        match self.data {
            TokenData::Invalid {
                suggested, message, ..
            } => (suggested, message),
            _ => (0, c""),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct QuotedToken {
    pub(crate) start: Position,
    pub(crate) length: usize,
    pub(crate) double: bool,
    pub(crate) closed: bool,
}

#[derive(Clone, Copy)]
struct Shift {
    start: usize,
    length: usize,
    unknown: bool,
}

fn highlight(
    state: &mut State<'_>,
    line: usize,
    column: usize,
    length: usize,
    group: &'static CStr,
) {
    state.highlight(Position { line, column }, length, group);
}

fn quoted_cluster_len(bytes: &[u8]) -> usize {
    let arabic = reovim_base::live_state::arabic_shaping();
    reovim_base::grapheme::cluster_len_slice::<true>(bytes, arabic, |c1, c2, st| {
        reovim_base::utf8proc::grapheme_break_stateful(c1, c2, Some(st))
    })
}

fn decode_special_key_escape(src: &[u8], bytes: &mut [u8; 9]) -> Option<(usize, usize)> {
    let flags = 5 | if src.get(1) != Some(&b'*') { 8 } else { 0 };
    crate::keycodes::trans_special_slice(src, flags, false, bytes)
}

fn apply_quote_highlights(
    state: &mut State<'_>,
    token: QuotedToken,
    end: usize,
    shifts: &[Shift],
    groups: &QuoteHighlightGroups,
) {
    let line = token.start.line;
    let start_col = token.start.column;
    if state.has_colors() {
        let mut column = start_col + 1;
        for shift in shifts {
            if shift.start > column {
                highlight(state, line, column, shift.start - column, groups.body);
            }
            highlight(
                state,
                line,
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
        if column - start_col < end {
            highlight(state, line, column, start_col + end - column, groups.body);
        }
    }
    if token.closed {
        highlight(state, line, start_col + token.length - 1, 1, groups.quote);
    }
}

fn decode_double_quoted_escape(src: &[u8], position: &mut usize, buf: &mut Vec<u8>) -> bool {
    let ch = src[*position];
    let mut bytes = [0u8; 9];
    let mut unrecognized = false;
    let length = if let Some(decoded) = decode_simple_escape(ch) {
        bytes[0] = decoded;
        *position += 1;
        1
    } else {
        match ch {
            b'x' | b'X' | b'u' | b'U' => {
                if let Some((number, consumed)) =
                    parse_hex_escape(&src[*position + 1..], hex_escape_max_digits(ch))
                {
                    *position += 1 + consumed;
                    if matches!(ch, b'x' | b'X') {
                        bytes[0] = number as u8;
                        1
                    } else {
                        crate::unicode::char2bytes_slice(number, &mut bytes)
                    }
                } else {
                    bytes[0] = ch;
                    *position += 1;
                    unrecognized = true;
                    1
                }
            }
            b'0'..=b'7' => {
                let (number, consumed) = parse_octal_escape(ch, &src[*position + 1..]);
                *position += 1 + consumed;
                bytes[0] = number;
                1
            }
            b'<' => {
                if let Some((after, written)) =
                    decode_special_key_escape(&src[*position..], &mut bytes)
                {
                    *position += after;
                    written
                } else {
                    unrecognized = true;
                    let cluster = quoted_cluster_len(&src[*position..]);
                    buf.extend_from_slice(&src[*position..*position + cluster]);
                    *position += cluster;
                    0
                }
            }
            _ => {
                unrecognized = true;
                let cluster = quoted_cluster_len(&src[*position..]);
                buf.extend_from_slice(&src[*position..*position + cluster]);
                *position += cluster;
                0
            }
        }
    };
    if length != 0 {
        buf.extend_from_slice(&bytes[..length]);
    }
    unrecognized
}

pub(crate) fn reovim_viml_quoted_string(
    state: &mut State<'_>,
    node: &mut Node<'_>,
    token: QuotedToken,
    invalid: bool,
) {
    let Some(end) = token.length.checked_sub(usize::from(token.closed)) else {
        node.data = Data::Text(Vec::new());
        return;
    };
    let Some(src_end) = token.start.column.checked_add(end) else {
        node.data = Data::Text(Vec::new());
        return;
    };
    let Some(src) = state
        .line_bytes(token.start.line)
        .and_then(|line| line.get(token.start.column..src_end))
    else {
        node.data = Data::Text(Vec::new());
        return;
    };
    let groups = quote_highlight_groups(token.double, invalid);
    highlight(state, token.start.line, token.start.column, 1, groups.quote);
    let mut shifts: Vec<Shift> = Vec::new();
    let mut buf: Vec<u8> = Vec::with_capacity(end.saturating_sub(1));
    let mut position = 1;
    let special = if token.double { b'\\' } else { b'\'' };
    while position < end {
        let start = position;
        position += find_next_special(&src[position..], special);
        if position > start {
            buf.extend_from_slice(&src[start..position]);
        }
        if position == end {
            break;
        }
        let original = position;
        let mut unrecognized = false;
        if !token.double {
            buf.push(src[position]);
            position += 2;
        } else {
            position += 1;
            if position == end {
                buf.push(src[original]);
                break;
            }
            unrecognized = decode_double_quoted_escape(src, &mut position, &mut buf);
        }
        if state.has_colors() {
            shifts.push(Shift {
                start: token.start.column + original,
                length: position - original,
                unknown: unrecognized,
            });
        }
    }
    node.data = Data::Text(buf);
    apply_quote_highlights(state, token, end, &shifts, &groups);
}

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
