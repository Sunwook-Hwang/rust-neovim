//! Byte lexer shares the Rust reader and numeric/key kernels directly.
use super::{quoted::*, *};
fn identifier(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}
fn case_suffix(token: &mut Token, bytes: &[u8]) {
    if token.length < bytes.len() && matches!(bytes[token.length], 0 | b'?' | b'#') {
        token.data.comparison.case = i32::from(bytes[token.length]);
        token.length += 1;
    } else {
        token.data.comparison.case = 0;
    }
}
fn invalid_token(token: &mut Token, suggested: i32, message: &'static core::ffi::CStr) {
    token.kind = 0;
    token.data.error = LexError {
        kind: suggested,
        message: crate::viml::retired::reovim_text_gettext(message),
    };
}
/// # Safety
/// State and host are initialized. Reader lines provide a trailing terminator
/// for the shared bounded numeric primitive, retaining the original reader ABI.
pub(crate) unsafe fn reovim_viml_next_token(state: &mut State, flags: i32) -> Token {
    // SAFETY: Caller guarantees `state` is initialized and reader lines remain NUL-terminated.
    unsafe {
        let mut token = Token {
            start: state.position,
            length: 0,
            kind: 0,
            data: TokenData {
                raw: [core::mem::MaybeUninit::new(0); 3],
            },
        };
        let Some((line, full_line_size)) = super::super::reovim_viml_remaining_line(state) else {
            token.kind = 3;
            return token;
        };
        let bytes = core::slice::from_raw_parts(line.data, line.size);
        if bytes.is_empty() {
            token.kind = 3;
        } else {
            let ch = bytes[0];
            token.length = 1;
            match ch {
                b'(' | b')' | b'[' | b']' | b'{' | b'}' => {
                    token.kind = match ch {
                        b'(' | b')' => 23,
                        b'[' | b']' => 21,
                        _ => 22,
                    };
                    token.data.closed = matches!(ch, b')' | b']' | b'}');
                }
                b'?' => token.kind = 4,
                b':' => token.kind = 5,
                b',' => token.kind = 24,
                b'*' | b'/' | b'%' => {
                    token.kind = 12;
                    token.data.scalar = match ch {
                        b'*' => 0,
                        b'/' => 1,
                        _ => 2,
                    };
                }
                b' ' | b'\t' => {
                    token.kind = 2;
                    while token.length < bytes.len() && matches!(bytes[token.length], b' ' | b'\t')
                    {
                        token.length += 1;
                    }
                }
                1..=8 | 11..=26 => {
                    while token.length < bytes.len() && (bytes[token.length] as i8) < 32 {
                        token.length += 1;
                    }
                    invalid_token(
                        &mut token,
                        2,
                        c"E15: Invalid control character present in input: %.*s",
                    );
                }
                b'0'..=b'9' => {
                    token.kind = 14;
                    token.data.number = NumberToken {
                        value: 0,
                        base: 10,
                        float: false,
                    };
                    while token.length < bytes.len() && bytes[token.length].is_ascii_digit() {
                        token.length += 1;
                    }
                    let mut fraction_start = 0;
                    let mut fraction_end = 0;
                    let mut exponent_start = 0;
                    let mut negative = false;
                    if flags & 4 != 0 {
                        let original = token;
                        if bytes.len() > token.length + 1
                            && bytes[token.length] == b'.'
                            && bytes[token.length + 1].is_ascii_digit()
                        {
                            token.length += 1;
                            fraction_start = token.length;
                            fraction_end = token.length;
                            token.data.number.float = true;
                            while token.length < bytes.len() && bytes[token.length].is_ascii_digit()
                            {
                                if bytes[token.length] != b'0' {
                                    fraction_end = token.length + 1;
                                }
                                token.length += 1;
                            }
                            if bytes.len() > token.length + 1
                                && matches!(bytes[token.length], b'e' | b'E')
                                && ((bytes.len() > token.length + 2
                                    && matches!(bytes[token.length + 1], b'+' | b'-')
                                    && bytes[token.length + 2].is_ascii_digit())
                                    || bytes[token.length + 1].is_ascii_digit())
                            {
                                token.length += 1;
                                negative = bytes[token.length] == b'-';
                                if bytes[token.length] == b'+' || negative {
                                    token.length += 1;
                                }
                                exponent_start = token.length;
                                while token.length < bytes.len()
                                    && bytes[token.length].is_ascii_digit()
                                {
                                    token.length += 1;
                                }
                            }
                        }
                        if bytes.len() > token.length
                            && (bytes[token.length] == b'.'
                                || bytes[token.length].is_ascii_alphabetic())
                        {
                            token = original;
                        }
                    }
                    if token.data.number.float {
                        let mut significand = 0.0;
                        let mut exponent = 0;
                        let fractional_size = fraction_end - fraction_start;
                        for (index, byte) in bytes.iter().enumerate().take(fraction_end) {
                            if index == fraction_start - 1 {
                                continue;
                            }
                            // Upstream's `significand_part * 10 + digit` is contracted into one
                            // fused multiply-add by the arm64 release build (clang `fmadd`) and
                            // done as mulsd + addsd on x86_64; round the same way per arch.
                            let digit = f64::from(*byte - b'0');
                            significand = if cfg!(target_arch = "aarch64") {
                                f64::mul_add(significand, 10.0, digit)
                            } else {
                                significand * 10.0 + digit
                            };
                        }
                        if exponent_start != 0 {
                            crate::text::reovim_text_str2nr(
                                bytes[exponent_start..].as_ptr(),
                                ptr::null_mut(),
                                ptr::null_mut(),
                                0,
                                ptr::null_mut(),
                                &mut exponent,
                                (token.length - exponent_start) as i32,
                                false,
                                ptr::null_mut(),
                            );
                        }
                        if negative {
                            exponent = exponent.wrapping_add(fractional_size as u64);
                        } else if exponent < fractional_size as u64 {
                            negative = true;
                            exponent = fractional_size as u64 - exponent;
                        } else {
                            exponent -= fractional_size as u64;
                        }
                        token.data.number.value =
                            reovim_viml_scale(significand, 10, exponent, negative).to_bits();
                    } else {
                        let mut length = 0;
                        let mut prefix = 0;
                        let mut value = 0;
                        crate::text::reovim_text_str2nr(
                            bytes.as_ptr(),
                            &mut prefix,
                            &mut length,
                            15,
                            ptr::null_mut(),
                            &mut value,
                            bytes.len() as i32,
                            false,
                            ptr::null_mut(),
                        );
                        token.length = length as usize;
                        token.data.number.value = value;
                        token.data.number.base = match prefix {
                            48 => 8,
                            120 | 88 => 16,
                            98 | 66 => 2,
                            _ => 10,
                        };
                    }
                }
                b'$' => {
                    token.kind = 19;
                    while token.length < bytes.len() && identifier(bytes[token.length]) {
                        token.length += 1;
                    }
                }
                b'a'..=b'z' | b'A'..=b'Z' | b'_' => {
                    token.kind = 20;
                    token.data.identifier = Identifier {
                        scope: 0,
                        autoload: false,
                    };
                    while token.length < bytes.len() && identifier(bytes[token.length]) {
                        token.length += 1;
                    }
                    if flags & 8 == 0 && matches!(&bytes[..token.length], b"is" | b"isnot") {
                        token.kind = 8;
                        token.data.comparison = Comparison {
                            kind: 4,
                            case: 0,
                            inverted: token.length == 5,
                        };
                        case_suffix(&mut token, bytes);
                    } else if token.length == 1
                        && bytes.len() > 1
                        && b"sgvbwtlba".contains(&ch)
                        && bytes[1] == b':'
                        && flags & 2 == 0
                    {
                        token.length += 1;
                        token.data.identifier.scope = i32::from(ch);
                        while token.length < bytes.len()
                            && (identifier(bytes[token.length]) || bytes[token.length] == b'#')
                        {
                            token.length += 1;
                        }
                        token.data.identifier.autoload = bytes[2..token.length].contains(&b'#');
                    } else if bytes.len() > token.length && bytes[token.length] == b'#' {
                        token.data.identifier.autoload = true;
                        while token.length < bytes.len()
                            && (identifier(bytes[token.length]) || bytes[token.length] == b'#')
                        {
                            token.length += 1;
                        }
                    }
                }
                b'&' => {
                    if bytes.get(1) == Some(&b'&') {
                        token.kind = 7;
                        token.length += 1;
                    } else if bytes.len() == 1 || !bytes[1].is_ascii_alphabetic() {
                        invalid_token(&mut token, 17, c"E112: Option name missing: %.*s");
                    } else {
                        token.kind = 17;
                        let (offset, scope) = if bytes.len() > 2
                            && bytes[2] == b':'
                            && matches!(bytes[1], b'g' | b'l')
                        {
                            token.length += 2;
                            (3, i32::from(bytes[1]))
                        } else {
                            (1, 0)
                        };
                        let mut length = 0;
                        if bytes.len() - offset >= 4 && &bytes[offset..offset + 2] == b"t_" {
                            length = 4;
                        } else {
                            while offset + length < bytes.len()
                                && bytes[offset + length].is_ascii_alphabetic()
                            {
                                length += 1;
                            }
                        }
                        token.data.option = OptionToken {
                            name: bytes[offset..].as_ptr(),
                            length,
                            scope,
                        };
                        if length == 0 {
                            invalid_token(&mut token, 17, c"E112: Option name missing: %.*s");
                        } else {
                            token.length += length;
                        }
                    }
                }
                b'@' => {
                    token.kind = 18;
                    token.data.scalar = if bytes.len() > 1 {
                        token.length += 1;
                        i32::from(bytes[1])
                    } else {
                        -1
                    };
                }
                b'\'' | b'"' => {
                    token.kind = if ch == b'\'' { 15 } else { 16 };
                    token.data.closed = false;
                    while token.length < bytes.len() && !token.data.closed {
                        if ch == b'\'' && bytes[token.length] == ch {
                            if token.length + 1 < bytes.len() && bytes[token.length + 1] == ch {
                                token.length += 1;
                            } else {
                                token.data.closed = true;
                            }
                        } else if ch == b'"' {
                            if bytes[token.length] == b'\\' {
                                if token.length + 1 < bytes.len() {
                                    token.length += 1;
                                }
                            } else if bytes[token.length] == ch {
                                token.data.closed = true;
                            }
                        }
                        token.length += 1;
                    }
                }
                b'!' | b'=' => {
                    if bytes.len() == 1 {
                        token.kind = if ch == b'!' { 13 } else { 26 };
                        token.data.scalar = 0;
                    } else {
                        token.kind = 8;
                        token.data.comparison.inverted = ch == b'!';
                        match bytes[1] {
                            b'=' => {
                                token.data.comparison.kind = 0;
                                token.length += 1;
                            }
                            b'~' => {
                                token.data.comparison.kind = 1;
                                token.length += 1;
                            }
                            _ => {
                                if ch == b'!' {
                                    token.kind = 13;
                                } else {
                                    token.kind = 26;
                                    token.data.scalar = 0;
                                }
                            }
                        }
                        case_suffix(&mut token, bytes);
                    }
                }
                b'<' | b'>' => {
                    token.kind = 8;
                    let equal = bytes.get(1) == Some(&b'=');
                    if equal {
                        token.length += 1;
                    }
                    case_suffix(&mut token, bytes);
                    token.data.comparison.inverted = ch == b'<';
                    token.data.comparison.kind = if (ch == b'<') ^ equal { 3 } else { 2 };
                }
                b'-' => {
                    if bytes.get(1) == Some(&b'>') {
                        token.length += 1;
                        token.kind = 25;
                    } else if bytes.get(1) == Some(&b'=') {
                        token.length += 1;
                        token.kind = 26;
                        token.data.scalar = 2;
                    } else {
                        token.kind = 10;
                    }
                }
                b'+' | b'.' => {
                    if bytes.get(1) == Some(&b'=') {
                        token.length += 1;
                        token.kind = 26;
                        token.data.scalar = if ch == b'+' { 1 } else { 3 };
                    } else {
                        token.kind = if ch == b'+' { 9 } else { 11 };
                    }
                }
                0 | b'\n' => {
                    if flags & 16 != 0 {
                        invalid_token(&mut token, 2, c"E15: Unexpected EOC character: %.*s");
                    } else {
                        token.kind = 3;
                    }
                }
                b'|' => {
                    if bytes.get(1) == Some(&b'|') {
                        token.length += 1;
                        token.kind = 6;
                    } else if flags & 16 != 0 {
                        invalid_token(&mut token, 6, c"E15: Unexpected EOC character: %.*s");
                    } else {
                        token.kind = 3;
                    }
                }
                _ => {
                    token.length = crate::grapheme::reovim_utfc_ptr2len_len(
                        bytes.as_ptr(),
                        bytes.len() as i32,
                        crate::value::mbyte::retired::utf_composinglike,
                    ) as usize;
                    invalid_token(&mut token, 20, c"E15: Unidentified character: %.*s");
                }
            }
        }
        if flags & 1 == 0 {
            super::super::reovim_viml_advance(state, full_line_size, token.length);
        }
        token
    }
}
