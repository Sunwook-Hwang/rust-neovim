//! Which type of argument a conversion of a format string takes.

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
static REOVIM_FORMAT_TYPES: [i8; 256] = format_types();

fn classify_format_spec(mut modifier: u8, mut spec: u8) -> i32 {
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

/// The argument type of a conversion that starts at its length modifier, -1 for none.
pub fn format_type_bytes(bytes: &[u8]) -> i32 {
    let Some(&first) = bytes.first() else {
        return -1;
    };
    if !matches!(first, b'h' | b'l' | b'z') {
        return i32::from(REOVIM_FORMAT_TYPES[first as usize]);
    }
    let second = bytes.get(1).copied().unwrap_or(0);
    let (modifier, spec) = if first == b'l' && second == b'l' {
        (b'L', bytes.get(2).copied().unwrap_or(0))
    } else {
        (first, second)
    };
    classify_format_spec(modifier, spec)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_type_classification() {
        assert_eq!(format_type_bytes(b"d"), 0);
        assert_eq!(format_type_bytes(b"ld"), 1);
        assert_eq!(format_type_bytes(b"lld"), 2);
        assert_eq!(format_type_bytes(b"zd"), 3);
        assert_eq!(format_type_bytes(b"u"), 4);
        assert_eq!(format_type_bytes(b"lx"), 5);
        assert_eq!(format_type_bytes(b"llx"), 6);
        assert_eq!(format_type_bytes(b"zu"), 7);
        assert_eq!(format_type_bytes(b"p"), 8);
        assert_eq!(format_type_bytes(b"%"), 9);
        assert_eq!(format_type_bytes(b"c"), 10);
        assert_eq!(format_type_bytes(b"s"), 11);
        assert_eq!(format_type_bytes(b"f"), 12);
        assert_eq!(format_type_bytes(b"q"), -1);
        assert_eq!(format_type_bytes(b""), -1);
        assert_eq!(REOVIM_FORMAT_TYPES[b'd' as usize], 0);
        assert_eq!(REOVIM_FORMAT_TYPES[b's' as usize], 11);
    }
}
