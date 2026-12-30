//! Pure-Rust WTF-8 <-> UTF-16LE conversion helpers matching `luv` (`uv.wtf8_*`, `uv.utf16_*`).

use super::LuvStack;

/// Encode WTF-8 bytes into UTF-16LE code units, preserving lone surrogates. As in libuv, a character
/// of three or four bytes may be longer than it has to be.
pub(crate) fn wtf8_to_utf16_units(input: &[u8]) -> Result<Vec<u16>, ()> {
    let mut out = Vec::with_capacity(input.len());
    let mut bytes = input.iter().copied();
    while let Some(lead) = bytes.next() {
        let more = match lead {
            0..=0x7F => {
                out.push(u16::from(lead));
                continue;
            }
            0xC2..=0xDF => 1,
            0xE0..=0xEF => 2,
            0xF0..=0xF4 => 3,
            _ => return Err(()),
        };
        let mut code_point = u32::from(lead) & (0x3F >> more);
        for _ in 0..more {
            let Some(next @ 0x80..=0xBF) = bytes.next() else {
                return Err(());
            };
            code_point = (code_point << 6) | u32::from(next & 0x3F);
        }
        match code_point {
            0..=0xFFFF => out.push(code_point as u16),
            0x1_0000..=0x10_FFFF => {
                let pair = code_point - 0x1_0000;
                out.push((0xD800 + (pair >> 10)) as u16);
                out.push((0xDC00 + (pair & 0x3FF)) as u16);
            }
            _ => return Err(()),
        }
    }
    Ok(out)
}

/// Decode UTF-16LE code units into WTF-8 bytes, combining surrogate pairs and preserving lone surrogates.
pub(crate) fn utf16_units_to_wtf8(units: &[u16]) -> Vec<u8> {
    let mut out = Vec::with_capacity(units.len() * 2);
    let mut i = 0;
    while i < units.len() {
        let u0 = units[i];
        let cp = if (0xD800..=0xDBFF).contains(&u0)
            && i + 1 < units.len()
            && (0xDC00..=0xDFFF).contains(&units[i + 1])
        {
            let hi = u32::from(u0 - 0xD800);
            let lo = u32::from(units[i + 1] - 0xDC00);
            i += 2;
            0x10000 + ((hi << 10) | lo)
        } else {
            i += 1;
            u32::from(u0)
        };
        if cp < 0x80 {
            out.push(cp as u8);
        } else if cp < 0x800 {
            out.push((0xC0 | (cp >> 6)) as u8);
            out.push((0x80 | (cp & 0x3F)) as u8);
        } else if cp < 0x10000 {
            out.push((0xE0 | (cp >> 12)) as u8);
            out.push((0x80 | ((cp >> 6) & 0x3F)) as u8);
            out.push((0x80 | (cp & 0x3F)) as u8);
        } else {
            out.push((0xF0 | (cp >> 18)) as u8);
            out.push((0x80 | ((cp >> 12) & 0x3F)) as u8);
            out.push((0x80 | ((cp >> 6) & 0x3F)) as u8);
            out.push((0x80 | (cp & 0x3F)) as u8);
        }
    }
    out
}

/// `uv.wtf8_length_as_utf16(str) -> integer`
pub(super) fn luv_wtf8_length_as_utf16(s: LuvStack) -> i32 {
    let bytes = s.check_lstring(1);
    let c_bytes = bytes.split(|&b| b == 0).next().unwrap_or(bytes);
    match wtf8_to_utf16_units(c_bytes) {
        Ok(units) => s.push_integer(units.len() as isize),
        // Match luv: `uv_wtf8_length_as_utf16` returns -1 on invalid input, and luv pushes `len - 1` (-2).
        Err(()) => s.push_integer(-2),
    }
    1
}

/// `uv.wtf8_to_utf16(str) -> string`. Broken text is an error: luv asks for a buffer of -1 units.
pub(super) fn luv_wtf8_to_utf16(s: LuvStack) -> i32 {
    let bytes = s.check_lstring(1);
    let c_bytes = bytes.split(|&b| b == 0).next().unwrap_or(bytes);
    match wtf8_to_utf16_units(c_bytes) {
        Ok(units) => {
            let mut le = Vec::with_capacity(units.len() * 2);
            for u in units {
                le.extend_from_slice(&u.to_le_bytes());
            }
            s.push_bytes(&le);
            1
        }
        Err(()) => s.raise_error("out of memory"),
    }
}

/// `uv.utf16_length_as_wtf8(str) -> integer`
pub(super) fn luv_utf16_length_as_wtf8(s: LuvStack) -> i32 {
    let bytes = s.check_lstring(1);
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&c| u16::from_le_bytes(c))
        .collect();
    let out = utf16_units_to_wtf8(&units);
    s.push_integer(out.len() as isize);
    1
}

/// `uv.utf16_to_wtf8(str) -> string`
pub(super) fn luv_utf16_to_wtf8(s: LuvStack) -> i32 {
    let bytes = s.check_lstring(1);
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&c| u16::from_le_bytes(c))
        .collect();
    let out = utf16_units_to_wtf8(&units);
    s.push_bytes(&out);
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_ascii_bmp_supplementary_and_lone_surrogate() {
        let s = "hello 한글 🚀";
        let units = wtf8_to_utf16_units(s.as_bytes()).unwrap();
        assert_eq!(utf16_units_to_wtf8(&units), s.as_bytes());

        // Lone high surrogate U+D800 in WTF-8: ED A0 80
        let lone = [0xED, 0xA0, 0x80];
        let u = wtf8_to_utf16_units(&lone).unwrap();
        assert_eq!(u, vec![0xD800]);
        assert_eq!(utf16_units_to_wtf8(&u), lone);
    }
}
