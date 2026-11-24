//! Format specifier and field-width parsing, with host diagnostics kept in C.
// C can borrow the single-byte classification table without an ABI call per specifier.
pub mod output;

const fn format_types() -> [i8; 256] {
    let mut table = [-1; 256];
    let mut i = 0;
    while i < 256 {
        table[i] = match i as u8 {
            b'd' | b'i' | b'*' => 0,
            b'D' => 1,
            b'u' | b'o' | b'x' | b'X' => 4,
            b'U' | b'O' => 5,
            b'b' | b'B' => 6,
            b'p' => 8,
            b'%' => 9,
            b'c' => 10,
            b's' | b'S' => 11,
            b'f' | b'F' | b'e' | b'E' | b'g' | b'G' => 12,
            _ => -1,
        };
        i += 1;
    }
    table
}
#[unsafe(no_mangle)]
pub static reovim_format_types: [i8; 256] = format_types();

/// # Safety
/// p points at a terminated format substring.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_format_type(p: *const u8) -> i32 {
    // SAFETY: modifier lookahead follows non-NUL h/l/z bytes.
    unsafe {
        if !matches!(*p, b'h' | b'l' | b'z') {
            return i32::from(reovim_format_types[*p as usize]);
        }
        let mut p = p;
        let mut modifier = 0;
        if matches!(*p, b'h' | b'l' | b'z') {
            modifier = *p;
            p = p.add(1);
            if modifier == b'l' && *p == b'l' {
                modifier = b'L';
                p = p.add(1);
            }
        }
        let mut spec = *p;
        match spec {
            b'i' => spec = b'd',
            b'*' => {
                spec = b'd';
                modifier = b'h';
            }
            b'D' => {
                spec = b'd';
                modifier = b'l';
            }
            b'U' => {
                spec = b'u';
                modifier = b'l';
            }
            b'O' => {
                spec = b'o';
                modifier = b'l';
            }
            _ => {}
        }
        match spec {
            b'%' => 9,
            b'c' => 10,
            b's' | b'S' => 11,
            b'p' => 8,
            b'b' | b'B' => 6,
            b'd' => match modifier {
                0 | b'h' => 0,
                b'l' => 1,
                b'L' => 2,
                b'z' => 3,
                _ => -1,
            },
            b'u' | b'o' | b'x' | b'X' => match modifier {
                0 | b'h' => 4,
                b'l' => 5,
                b'L' => 6,
                b'z' => 7,
                _ => -1,
            },
            b'f' | b'F' | b'e' | b'E' | b'g' | b'G' => 12,
            _ => -1,
        }
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn reovim_text_infinity(
    positive: bool,
    spec: std::ffi::c_char,
    sign: i32,
    space: i32,
) -> *const std::ffi::c_char {
    let index = i32::from(positive) * (1 + sign + sign * space)
        + if (65..=90).contains(&(spec as i32)) {
            4
        } else {
            0
        };
    // The host passes boolean sign/space flags, making index 0..=7.
    let table = [
        c"-inf", c"inf", c"+inf", c" inf", c"-INF", c"INF", c"+INF", c" INF",
    ];
    table[index as usize].as_ptr()
}
/// # Safety
/// pp addresses the first format-width digit and is writable; value is a disjoint
/// writable output. Source is terminated and max is MAX_ALLOWED_STRING_WIDTH.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_text_format_uint(
    pp: *mut *const u8,
    value: *mut u32,
    max: u32,
    error: bool,
) -> i32 {
    // SAFETY: parsing stops at NUL/non-digit or the original field-width threshold.
    unsafe {
        let mut p = *pp;
        let mut v = ((*p as std::ffi::c_char as i32).wrapping_sub(48)) as u32;
        p = p.add(1);
        while (*p).is_ascii_digit() && v < max {
            v = v.wrapping_mul(10).wrapping_add(u32::from(*p - b'0'));
            p = p.add(1);
        }
        *pp = p;
        if v > max {
            if error {
                *value = v;
                return 0;
            }
            v = max;
        }
        *value = v;
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::ffi::CStr;

    #[test]
    fn test_format_type_classification() {
        unsafe {
            assert_eq!(reovim_text_format_type(c"d".as_ptr().cast()), 0);
            assert_eq!(reovim_text_format_type(c"ld".as_ptr().cast()), 1);
            assert_eq!(reovim_text_format_type(c"lld".as_ptr().cast()), 2);
            assert_eq!(reovim_text_format_type(c"zd".as_ptr().cast()), 3);
            assert_eq!(reovim_text_format_type(c"u".as_ptr().cast()), 4);
            assert_eq!(reovim_text_format_type(c"lx".as_ptr().cast()), 5);
            assert_eq!(reovim_text_format_type(c"llx".as_ptr().cast()), 6);
            assert_eq!(reovim_text_format_type(c"zu".as_ptr().cast()), 7);
            assert_eq!(reovim_text_format_type(c"p".as_ptr().cast()), 8);
            assert_eq!(reovim_text_format_type(c"%".as_ptr().cast()), 9);
            assert_eq!(reovim_text_format_type(c"c".as_ptr().cast()), 10);
            assert_eq!(reovim_text_format_type(c"s".as_ptr().cast()), 11);
            assert_eq!(reovim_text_format_type(c"f".as_ptr().cast()), 12);
            assert_eq!(reovim_text_format_type(c"q".as_ptr().cast()), -1);
            assert_eq!(reovim_format_types[b'd' as usize], 0);
            assert_eq!(reovim_format_types[b's' as usize], 11);
        }
    }

    #[test]
    fn test_format_infinity_strings() {
        let s = |pos, spec: u8, sign, space| unsafe {
            CStr::from_ptr(reovim_text_infinity(
                pos,
                spec as std::ffi::c_char,
                sign,
                space,
            ))
            .to_str()
            .unwrap()
        };
        assert_eq!(s(false, b'f', 0, 0), "-inf");
        assert_eq!(s(true, b'f', 0, 0), "inf");
        assert_eq!(s(true, b'f', 1, 0), "+inf");
        assert_eq!(s(true, b'f', 1, 1), " inf");
        assert_eq!(s(false, b'F', 0, 0), "-INF");
        assert_eq!(s(true, b'F', 0, 0), "INF");
        assert_eq!(s(true, b'F', 1, 0), "+INF");
        assert_eq!(s(true, b'F', 1, 1), " INF");
    }

    #[test]
    fn test_format_uint_parsing_and_overflow() {
        let mut val = 0u32;
        let src = c"12345x";
        let mut p: *const u8 = src.as_ptr().cast();
        assert_eq!(
            unsafe { reovim_text_format_uint(&mut p, &mut val, 100_000, true) },
            1
        );
        assert_eq!(val, 12345);
        assert_eq!(unsafe { *p }, b'x');

        let big = c"999999";
        let mut p_err: *const u8 = big.as_ptr().cast();
        assert_eq!(
            unsafe { reovim_text_format_uint(&mut p_err, &mut val, 1000, true) },
            0
        );

        let mut p_clamp: *const u8 = big.as_ptr().cast();
        assert_eq!(
            unsafe { reovim_text_format_uint(&mut p_clamp, &mut val, 1000, false) },
            1
        );
        assert_eq!(val, 1000);
    }
}
