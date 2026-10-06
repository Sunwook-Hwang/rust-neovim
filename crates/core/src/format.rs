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
