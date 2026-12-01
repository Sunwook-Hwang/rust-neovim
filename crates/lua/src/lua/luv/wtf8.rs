//! Pure-Rust WTF-8 <-> UTF-16LE conversion helpers matching `luv` (`uv.wtf8_*`, `uv.utf16_*`).

use crate::ffi::luajit;
use crate::lua::converter::State;

/// Encode WTF-8 bytes into UTF-16LE code units, preserving lone surrogates.
pub(crate) fn wtf8_to_utf16_units(input: &[u8]) -> Result<Vec<u16>, ()> {
    let mut out = Vec::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        let b0 = input[i];
        if b0 < 0x80 {
            out.push(u16::from(b0));
            i += 1;
        } else if (0xC2..=0xDF).contains(&b0) {
            if i + 1 >= input.len() {
                return Err(());
            }
            let b1 = input[i + 1];
            if (b1 & 0xC0) != 0x80 {
                return Err(());
            }
            let cp = ((u32::from(b0 & 0x1F)) << 6) | u32::from(b1 & 0x3F);
            out.push(cp as u16);
            i += 2;
        } else if (0xE0..=0xEF).contains(&b0) {
            if i + 2 >= input.len() {
                return Err(());
            }
            let b1 = input[i + 1];
            let b2 = input[i + 2];
            if (b1 & 0xC0) != 0x80 || (b2 & 0xC0) != 0x80 {
                return Err(());
            }
            let cp = ((u32::from(b0 & 0x0F)) << 12)
                | ((u32::from(b1 & 0x3F)) << 6)
                | u32::from(b2 & 0x3F);
            if cp < 0x800 {
                return Err(());
            }
            out.push(cp as u16);
            i += 3;
        } else if (0xF0..=0xF4).contains(&b0) {
            if i + 3 >= input.len() {
                return Err(());
            }
            let b1 = input[i + 1];
            let b2 = input[i + 2];
            let b3 = input[i + 3];
            if (b1 & 0xC0) != 0x80 || (b2 & 0xC0) != 0x80 || (b3 & 0xC0) != 0x80 {
                return Err(());
            }
            let cp = ((u32::from(b0 & 0x07)) << 18)
                | ((u32::from(b1 & 0x3F)) << 12)
                | ((u32::from(b2 & 0x3F)) << 6)
                | u32::from(b3 & 0x3F);
            if !(0x10000..=0x10FFFF).contains(&cp) {
                return Err(());
            }
            let adj = cp - 0x10000;
            out.push((0xD800 + (adj >> 10)) as u16);
            out.push((0xDC00 + (adj & 0x3FF)) as u16);
            i += 4;
        } else {
            return Err(());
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
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
pub(crate) unsafe extern "C-unwind" fn luv_wtf8_length_as_utf16(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; `luaL_checklstring` validates arg 1.
    unsafe {
        let mut len = 0usize;
        let ptr = luajit::luaL_checklstring(l, 1, &mut len);
        let bytes = core::slice::from_raw_parts(ptr, len);
        match wtf8_to_utf16_units(bytes) {
            Ok(units) => {
                luajit::lua_pushinteger(l, units.len() as isize);
                1
            }
            Err(()) => {
                luajit::lua_pushinteger(l, -1);
                1
            }
        }
    }
}

/// `uv.wtf8_to_utf16(str) -> string | (nil, err)`
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
pub(crate) unsafe extern "C-unwind" fn luv_wtf8_to_utf16(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; `luaL_checklstring` validates arg 1.
    unsafe {
        let mut len = 0usize;
        let ptr = luajit::luaL_checklstring(l, 1, &mut len);
        let bytes = core::slice::from_raw_parts(ptr, len);
        match wtf8_to_utf16_units(bytes) {
            Ok(units) => {
                let mut le = Vec::with_capacity(units.len() * 2);
                for u in units {
                    le.extend_from_slice(&u.to_le_bytes());
                }
                luajit::lua_pushlstring(l, le.as_ptr(), le.len());
                1
            }
            Err(()) => {
                luajit::lua_pushnil(l);
                luajit::lua_pushstring(l, c"invalid WTF-8 input".as_ptr().cast());
                2
            }
        }
    }
}

/// `uv.utf16_length_as_wtf8(str) -> integer`
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
pub(crate) unsafe extern "C-unwind" fn luv_utf16_length_as_wtf8(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; `luaL_checklstring` validates arg 1.
    unsafe {
        let mut len = 0usize;
        let ptr = luajit::luaL_checklstring(l, 1, &mut len);
        let bytes = core::slice::from_raw_parts(ptr, len);
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| u16::from_le_bytes(c))
            .collect();
        let out = utf16_units_to_wtf8(&units);
        luajit::lua_pushinteger(l, out.len() as isize);
        1
    }
}

/// `uv.utf16_to_wtf8(str) -> string`
///
/// # Safety
/// Called by LuaJIT as a `lua_CFunction`.
pub(crate) unsafe extern "C-unwind" fn luv_utf16_to_wtf8(l: *mut State) -> i32 {
    // SAFETY: `l` is a valid Lua state; `luaL_checklstring` validates arg 1.
    unsafe {
        let mut len = 0usize;
        let ptr = luajit::luaL_checklstring(l, 1, &mut len);
        let bytes = core::slice::from_raw_parts(ptr, len);
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| u16::from_le_bytes(c))
            .collect();
        let out = utf16_units_to_wtf8(&units);
        luajit::lua_pushlstring(l, out.as_ptr(), out.len());
        1
    }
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
