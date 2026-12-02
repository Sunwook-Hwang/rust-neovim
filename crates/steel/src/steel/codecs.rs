//! Native Steel builtins (`rvim/codecs`) for `vim.base64`, `vim.mpack`,
//! `vim.regex`, and `vim.spell` — reusing the pure-Rust Neovim core engines
//! without routing through LuaJIT.

use core::ffi::c_void;
use core::ptr;
use std::ffi::CString;

use steel::rerrs::ErrorKind;
use steel::rvals::{SteelByteVector, SteelHashMap, SteelString, SteelVector};
use steel::steel_vm::builtin::{
    Arity, BuiltInFunctionType, BuiltInModule, NativeFunctionDefinition,
};
use steel::{SteelErr, SteelVal};

use crate::steel::convert::{bytes_to_steel_string, steel_str_to_bytes};

use crate::codec;
use crate::regex::{Match as RegexMatch, entry_vim_regcomp, entry_vim_regexec, entry_vim_regfree};
use crate::spell::{
    characters::{OFF_B_P_SPL, OFF_W_P_SPELL, OFF_W_S},
    retired::{HLF_SPB, HLF_SPC, HLF_SPL, HLF_SPR},
};

/// `RE_AUTO | RE_MAGIC | RE_STRICT | RE_NOBREAK` matching `vim.regex` (`lua/stdlib_retired.rs`).
const REGCOMP_FLAGS: i32 = 8 | 1 | 4 | 16;
const HLF_COUNT: i32 = 76;

fn err_generic(msg: impl Into<String>) -> SteelErr {
    SteelErr::new(ErrorKind::Generic, msg.into())
}

fn err_type(msg: impl Into<String>) -> SteelErr {
    SteelErr::new(ErrorKind::TypeMismatch, msg.into())
}

fn extract_bytes(val: &SteelVal, label: &str) -> Result<Vec<u8>, SteelErr> {
    match val {
        SteelVal::StringV(s) => Ok(steel_str_to_bytes(s.as_str()).into_owned()),
        SteelVal::ByteVector(bv) => Ok(bv.to_vec()),
        SteelVal::ListV(list) => {
            let mut out = Vec::with_capacity(list.len());
            for item in list.iter() {
                let SteelVal::IntV(b) = item else {
                    return Err(err_type(format!(
                        "{label}: list must contain byte integers"
                    )));
                };
                if !(0..=255).contains(b) {
                    return Err(err_type(format!("{label}: byte out of range 0..=255")));
                }
                out.push(*b as u8);
            }
            Ok(out)
        }
        _ => Err(err_type(format!(
            "{label}: expected string, bytevector, or byte list"
        ))),
    }
}

// ---------------------------------------------------------------------------
// Base64 (`vim.base64.encode` / `vim.base64.decode`)
// ---------------------------------------------------------------------------

fn steel_base64_encode(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let bytes = extract_bytes(&args[0], "base64-encode")?;
    // SAFETY: `bytes` is a valid buffer of length `bytes.len()`.
    let encoded = unsafe { codec::reovim_base64_encode(bytes.as_ptr(), bytes.len()) };
    if encoded.is_null() {
        return Err(err_generic("base64-encode: allocation failed"));
    }
    let out_len = bytes.len().div_ceil(3) * 4;
    // SAFETY: `reovim_base64_encode` writes `out_len` ASCII base64 bytes and
    // transfers ownership to the caller to release via `codec::free`.
    let out = unsafe {
        let slice = core::slice::from_raw_parts(encoded, out_len);
        let s = String::from_utf8_lossy(slice).into_owned();
        codec::free(encoded.cast());
        s
    };
    Ok(SteelVal::StringV(SteelString::from(out.as_str())))
}

fn steel_base64_decode(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let bytes = extract_bytes(&args[0], "base64-decode")?;
    let mut out_len = 0usize;
    // SAFETY: `bytes` is a valid buffer of length `bytes.len()` and `out_len` is writable.
    let decoded = unsafe { codec::reovim_base64_decode(bytes.as_ptr(), bytes.len(), &mut out_len) };
    if decoded.is_null() {
        return Err(err_generic("Invalid input"));
    }
    // SAFETY: `reovim_base64_decode` returns an owned buffer of `out_len` bytes
    // that must be freed with `codec::free`.
    let out_bytes = unsafe {
        let slice = core::slice::from_raw_parts(decoded, out_len).to_vec();
        codec::free(decoded.cast());
        slice
    };
    match String::from_utf8(out_bytes) {
        Ok(s) => Ok(SteelVal::StringV(bytes_to_steel_string(s.as_bytes()))),
        Err(e) => Ok(SteelVal::ByteVector(SteelByteVector::new(e.into_bytes()))),
    }
}

// ---------------------------------------------------------------------------
// MessagePack (`vim.mpack.encode` / `vim.mpack.decode`)
// ---------------------------------------------------------------------------

fn mpack_write_val(val: &SteelVal, out: &mut Vec<u8>, depth: usize) -> Result<(), SteelErr> {
    if depth > 64 {
        return Err(err_generic("mpack-encode: maximum nesting depth exceeded"));
    }
    match val {
        SteelVal::Void => out.push(0xc0),
        SteelVal::BoolV(false) => out.push(0xc2),
        SteelVal::BoolV(true) => out.push(0xc3),
        SteelVal::IntV(n) => {
            let v = *n as i64;
            if (0..=127).contains(&v) {
                out.push(v as u8);
            } else if (-32..0).contains(&v) {
                out.push(v as i8 as u8);
            } else if (0..=u8::MAX as i64).contains(&v) {
                out.push(0xcc);
                out.push(v as u8);
            } else if (0..=u16::MAX as i64).contains(&v) {
                out.push(0xcd);
                out.extend_from_slice(&(v as u16).to_be_bytes());
            } else if (0..=u32::MAX as i64).contains(&v) {
                out.push(0xce);
                out.extend_from_slice(&(v as u32).to_be_bytes());
            } else if v >= 0 {
                out.push(0xcf);
                out.extend_from_slice(&(v as u64).to_be_bytes());
            } else if (i8::MIN as i64..=i8::MAX as i64).contains(&v) {
                out.push(0xd0);
                out.push(v as i8 as u8);
            } else if (i16::MIN as i64..=i16::MAX as i64).contains(&v) {
                out.push(0xd1);
                out.extend_from_slice(&(v as i16).to_be_bytes());
            } else if (i32::MIN as i64..=i32::MAX as i64).contains(&v) {
                out.push(0xd2);
                out.extend_from_slice(&(v as i32).to_be_bytes());
            } else {
                out.push(0xd3);
                out.extend_from_slice(&v.to_be_bytes());
            }
        }
        SteelVal::NumV(f) => {
            out.push(0xcb);
            out.extend_from_slice(&f.to_be_bytes());
        }
        SteelVal::StringV(s) => {
            let b = steel_str_to_bytes(s.as_str());
            let len = b.len();
            if len <= 31 {
                out.push(0xa0 | (len as u8));
            } else if len <= u8::MAX as usize {
                out.push(0xd9);
                out.push(len as u8);
            } else if len <= u16::MAX as usize {
                out.push(0xda);
                out.extend_from_slice(&(len as u16).to_be_bytes());
            } else {
                out.push(0xdb);
                out.extend_from_slice(&(len as u32).to_be_bytes());
            }
            out.extend_from_slice(&b);
        }
        SteelVal::ByteVector(bv) => {
            let bytes = bv.to_vec();
            let len = bytes.len();
            if len <= u8::MAX as usize {
                out.push(0xc4);
                out.push(len as u8);
            } else if len <= u16::MAX as usize {
                out.push(0xc5);
                out.extend_from_slice(&(len as u16).to_be_bytes());
            } else {
                out.push(0xc6);
                out.extend_from_slice(&(len as u32).to_be_bytes());
            }
            out.extend_from_slice(&bytes);
        }
        SteelVal::ListV(list) => {
            mpack_write_array_header(list.len(), out);
            for item in list.iter() {
                mpack_write_val(item, out, depth + 1)?;
            }
        }
        SteelVal::VectorV(vec) => {
            mpack_write_array_header(vec.len(), out);
            for item in vec.iter() {
                mpack_write_val(item, out, depth + 1)?;
            }
        }
        SteelVal::HashMapV(map) => {
            let len = map.len();
            if len <= 15 {
                out.push(0x80 | (len as u8));
            } else if len <= u16::MAX as usize {
                out.push(0xde);
                out.extend_from_slice(&(len as u16).to_be_bytes());
            } else {
                out.push(0xdf);
                out.extend_from_slice(&(len as u32).to_be_bytes());
            }
            for (k, v) in map.iter() {
                mpack_write_val(k, out, depth + 1)?;
                mpack_write_val(v, out, depth + 1)?;
            }
        }
        _ => {
            return Err(err_type(format!(
                "mpack-encode: unsupported value type: {val:?}"
            )));
        }
    }
    Ok(())
}

fn mpack_write_array_header(len: usize, out: &mut Vec<u8>) {
    if len <= 15 {
        out.push(0x90 | (len as u8));
    } else if len <= u16::MAX as usize {
        out.push(0xdc);
        out.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        out.push(0xdd);
        out.extend_from_slice(&(len as u32).to_be_bytes());
    }
}

struct MpackReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> MpackReader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], SteelErr> {
        let end = self
            .pos
            .checked_add(n)
            .ok_or_else(|| err_generic("mpack-decode: integer overflow"))?;
        if end > self.data.len() {
            return Err(err_generic("mpack-decode: unexpected end of input"));
        }
        let slice = &self.data[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn read_u8(&mut self) -> Result<u8, SteelErr> {
        Ok(self.take(1)?[0])
    }

    fn read_u16(&mut self) -> Result<u16, SteelErr> {
        let b = self.take(2)?;
        Ok(u16::from_be_bytes([b[0], b[1]]))
    }

    fn read_u32(&mut self) -> Result<u32, SteelErr> {
        let b = self.take(4)?;
        Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_u64(&mut self) -> Result<u64, SteelErr> {
        let b = self.take(8)?;
        Ok(u64::from_be_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    fn read_val(&mut self, depth: usize) -> Result<SteelVal, SteelErr> {
        if depth > 64 {
            return Err(err_generic("mpack-decode: maximum nesting depth exceeded"));
        }
        let tag = self.read_u8()?;
        match tag {
            0x00..=0x7f => Ok(SteelVal::IntV(tag as isize)),
            0xe0..=0xff => Ok(SteelVal::IntV((tag as i8) as isize)),
            0xc0 => Ok(SteelVal::Void),
            0xc2 => Ok(SteelVal::BoolV(false)),
            0xc3 => Ok(SteelVal::BoolV(true)),
            0xcc => Ok(SteelVal::IntV(self.read_u8()? as isize)),
            0xcd => Ok(SteelVal::IntV(self.read_u16()? as isize)),
            0xce => Ok(SteelVal::IntV(self.read_u32()? as isize)),
            0xcf => Ok(SteelVal::IntV(self.read_u64()? as isize)),
            0xd0 => Ok(SteelVal::IntV((self.read_u8()? as i8) as isize)),
            0xd1 => Ok(SteelVal::IntV((self.read_u16()? as i16) as isize)),
            0xd2 => Ok(SteelVal::IntV((self.read_u32()? as i32) as isize)),
            0xd3 => Ok(SteelVal::IntV((self.read_u64()? as i64) as isize)),
            0xca => {
                let b = self.take(4)?;
                Ok(SteelVal::NumV(f64::from(f32::from_be_bytes([
                    b[0], b[1], b[2], b[3],
                ]))))
            }
            0xcb => {
                let b = self.take(8)?;
                Ok(SteelVal::NumV(f64::from_be_bytes([
                    b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
                ])))
            }
            0xa0..=0xbf => self.read_str((tag & 0x1f) as usize),
            0xd9 => {
                let len = self.read_u8()? as usize;
                self.read_str(len)
            }
            0xda => {
                let len = self.read_u16()? as usize;
                self.read_str(len)
            }
            0xdb => {
                let len = self.read_u32()? as usize;
                self.read_str(len)
            }
            0xc4 => {
                let len = self.read_u8()? as usize;
                Ok(SteelVal::ByteVector(SteelByteVector::new(
                    self.take(len)?.to_vec(),
                )))
            }
            0xc5 => {
                let len = self.read_u16()? as usize;
                Ok(SteelVal::ByteVector(SteelByteVector::new(
                    self.take(len)?.to_vec(),
                )))
            }
            0xc6 => {
                let len = self.read_u32()? as usize;
                Ok(SteelVal::ByteVector(SteelByteVector::new(
                    self.take(len)?.to_vec(),
                )))
            }
            0x90..=0x9f => self.read_array((tag & 0x0f) as usize, depth),
            0xdc => {
                let len = self.read_u16()? as usize;
                self.read_array(len, depth)
            }
            0xdd => {
                let len = self.read_u32()? as usize;
                self.read_array(len, depth)
            }
            0x80..=0x8f => self.read_map((tag & 0x0f) as usize, depth),
            0xde => {
                let len = self.read_u16()? as usize;
                self.read_map(len, depth)
            }
            0xdf => {
                let len = self.read_u32()? as usize;
                self.read_map(len, depth)
            }
            _ => Err(err_generic(format!(
                "mpack-decode: unsupported format byte 0x{tag:02x}"
            ))),
        }
    }

    fn read_str(&mut self, len: usize) -> Result<SteelVal, SteelErr> {
        let bytes = self.take(len)?;
        match core::str::from_utf8(bytes) {
            Ok(_) => Ok(SteelVal::StringV(bytes_to_steel_string(bytes))),
            Err(_) => Ok(SteelVal::ByteVector(SteelByteVector::new(bytes.to_vec()))),
        }
    }

    fn read_array(&mut self, len: usize, depth: usize) -> Result<SteelVal, SteelErr> {
        let mut items = Vec::with_capacity(len.min(1024));
        for _ in 0..len {
            items.push(self.read_val(depth + 1)?);
        }
        Ok(SteelVal::ListV(items.into()))
    }

    fn read_map(&mut self, len: usize, depth: usize) -> Result<SteelVal, SteelErr> {
        let mut map = steel::HashMap::new();
        for _ in 0..len {
            let k = self.read_val(depth + 1)?;
            let v = self.read_val(depth + 1)?;
            map.insert(k, v);
        }
        Ok(SteelVal::HashMapV(SteelHashMap::from(steel::gc::Gc::new(
            map,
        ))))
    }
}

fn steel_mpack_encode(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let mut out = Vec::new();
    mpack_write_val(&args[0], &mut out, 0)?;
    Ok(SteelVal::ByteVector(SteelByteVector::new(out)))
}

fn steel_mpack_decode(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let bytes = extract_bytes(&args[0], "mpack-decode")?;
    let mut reader = MpackReader {
        data: &bytes,
        pos: 0,
    };
    let val = reader.read_val(0)?;
    if reader.pos != reader.data.len() {
        return Err(err_generic("trailing data in msgpack string"));
    }
    Ok(val)
}

// ---------------------------------------------------------------------------
// Vim Regex (`vim.regex`)
// ---------------------------------------------------------------------------

fn steel_vim_regex_match_str(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let SteelVal::StringV(pat) = &args[0] else {
        return Err(err_type("vim-regex-match-str: pattern must be a string"));
    };
    let SteelVal::StringV(text) = &args[1] else {
        return Err(err_type("vim-regex-match-str: text must be a string"));
    };
    let c_pat = CString::new(steel_str_to_bytes(pat.as_str()).into_owned())
        .map_err(|_| err_generic("vim-regex: NUL byte in pattern"))?;
    let c_text = CString::new(steel_str_to_bytes(text.as_str()).into_owned())
        .map_err(|_| err_generic("vim-regex: NUL byte in text"))?;

    // SAFETY: `c_pat` and `c_text` are NUL-terminated strings; `entry_vim_regcomp`
    // returns an owned `Prog` pointer that is unconditionally released via
    // `entry_vim_regfree` before returning.
    unsafe {
        let prog = entry_vim_regcomp(c_pat.as_ptr().cast(), REGCOMP_FLAGS);
        if prog.is_null() {
            return Err(err_generic(format!("vim-regex: failed to compile {pat}")));
        }
        let mut rm = RegexMatch {
            prog,
            start: [ptr::null_mut(); 10],
            end: [ptr::null_mut(); 10],
            col: 0,
            ic: false,
        };
        let base = c_text.as_ptr().cast::<u8>();
        let matched = entry_vim_regexec(&mut rm, base, 0);
        let result = if matched && !rm.start[0].is_null() && !rm.end[0].is_null() {
            let s = rm.start[0].offset_from(base);
            let e = rm.end[0].offset_from(base);
            Ok(SteelVal::VectorV(SteelVector::from_iter([
                SteelVal::IntV(s),
                SteelVal::IntV(e),
            ])))
        } else {
            Ok(SteelVal::Void)
        };
        entry_vim_regfree(rm.prog);
        result
    }
}

// ---------------------------------------------------------------------------
// Spell Check (`vim.spell.check`)
// ---------------------------------------------------------------------------

fn steel_spell_check(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let SteelVal::StringV(input) = &args[0] else {
        return Err(err_type("spell-check: expected string"));
    };
    let c_text = CString::new(steel_str_to_bytes(input.as_str()).into_owned())
        .map_err(|_| err_generic("spell-check: NUL byte in text"))?;

    // SAFETY: Mirrors `crates/core/src/lua/spell.rs::reovim_lua_spell_check`.
    // Runs on the main editor thread with valid `curwin` and audited window/syntax offsets;
    // temporarily enables `w_p_spell` and restores its previous value before returning.
    unsafe {
        let window_ptr = (&raw mut crate::startup::globals_retired::curwin).cast::<*mut c_void>();
        let win = *window_ptr;
        if win.is_null() {
            return Ok(SteelVal::ListV(Vec::new().into()));
        }
        let saved = *win.byte_add(OFF_W_P_SPELL).cast::<i32>();
        if saved == 0 {
            crate::spell::language::reovim_spell_language_parse_direct(win);
            *win.byte_add(OFF_W_P_SPELL).cast::<i32>() = 1;
        }
        let syntax = *win.byte_add(OFF_W_S).cast::<*mut c_void>();
        let language = *syntax.byte_add(OFF_B_P_SPL).cast::<*const u8>();
        if *language == 0 {
            crate::spell::characters::no_spell_error();
            *win.byte_add(OFF_W_P_SPELL).cast::<i32>() = saved;
            return Ok(SteelVal::Void);
        }

        let mut text = c_text.as_ptr().cast::<u8>();
        let mut position = 0usize;
        let mut capital_column = -1i32;
        let mut out: Vec<SteelVal> = Vec::new();

        while *text != 0 {
            let mut attribute = HLF_COUNT;
            let length = crate::spell::incoming::reovim_spell_lookup_check_direct(
                win,
                text.cast_mut(),
                &mut attribute,
                &mut capital_column,
                false,
            );
            if attribute != HLF_COUNT {
                let word_slice = core::slice::from_raw_parts(text, length);
                let kind = if attribute == HLF_SPB {
                    "bad"
                } else if attribute == HLF_SPR {
                    "rare"
                } else if attribute == HLF_SPL {
                    "local"
                } else if attribute == HLF_SPC {
                    "caps"
                } else {
                    "bad"
                };
                out.push(SteelVal::ListV(
                    vec![
                        SteelVal::StringV(bytes_to_steel_string(word_slice)),
                        SteelVal::StringV(SteelString::from(kind)),
                        SteelVal::IntV(position as isize + 1),
                    ]
                    .into(),
                ));
            }
            text = text.add(length);
            position += length;
            capital_column = capital_column.wrapping_sub(length as i32);
        }

        *win.byte_add(OFF_W_P_SPELL).cast::<i32>() = saved;
        Ok(SteelVal::ListV(out.into()))
    }
}

// ---------------------------------------------------------------------------
// JSON (`vim.json.encode` / `rvim/json` native encoder)
// ---------------------------------------------------------------------------

fn json_append_escaped_bytes(src: &[u8], escape_slash: bool, out: &mut Vec<u8>) {
    out.reserve(src.len());
    for &b in src {
        match b {
            b'"' => out.extend_from_slice(b"\\\""),
            b'\\' => out.extend_from_slice(b"\\\\"),
            b'/' if escape_slash => out.extend_from_slice(b"\\/"),
            0x08 => out.extend_from_slice(b"\\b"),
            0x0c => out.extend_from_slice(b"\\f"),
            b'\n' => out.extend_from_slice(b"\\n"),
            b'\r' => out.extend_from_slice(b"\\r"),
            b'\t' => out.extend_from_slice(b"\\t"),
            0x00..=0x1f => {
                use std::io::Write as _;
                let _ = write!(out, "\\u{b:04x}");
            }
            _ => out.push(b),
        }
    }
}

fn json_format_g16(num: f64, out: &mut Vec<u8>) {
    use std::io::Write as _;
    if num == 0.0 {
        out.extend_from_slice(if num.is_sign_negative() { b"-0" } else { b"0" });
        return;
    }
    if num.fract() == 0.0 && num.abs() < 1e16 {
        let _ = write!(out, "{}", num as i64);
        return;
    }
    let raw = format!("{num:.15e}");
    let (neg, rest) = raw
        .strip_prefix('-')
        .map_or((false, raw.as_str()), |r| (true, r));
    let (mantissa, exp_str) = rest.split_once('e').expect("e in {:.15e}");
    let exp: i32 = exp_str.parse().expect("valid exp");
    let mut digits = [0u8; 16];
    let mut ndigits = 0usize;
    for b in mantissa.bytes() {
        if b != b'.' {
            digits[ndigits] = b;
            ndigits += 1;
        }
    }
    while ndigits > 1 && digits[ndigits - 1] == b'0' {
        ndigits -= 1;
    }
    if neg {
        out.push(b'-');
    }
    if (-4..16).contains(&exp) {
        if exp < 0 {
            out.extend_from_slice(b"0.");
            out.resize(out.len() + (-exp - 1) as usize, b'0');
            out.extend_from_slice(&digits[..ndigits]);
        } else {
            let int_len = (exp as usize) + 1;
            if int_len >= ndigits {
                out.extend_from_slice(&digits[..ndigits]);
                out.resize(out.len() + (int_len - ndigits), b'0');
            } else {
                out.extend_from_slice(&digits[..int_len]);
                out.push(b'.');
                out.extend_from_slice(&digits[int_len..ndigits]);
            }
        }
    } else {
        out.push(digits[0]);
        if ndigits > 1 {
            out.push(b'.');
            out.extend_from_slice(&digits[1..ndigits]);
        }
        let _ = write!(out, "e{exp:+03}");
    }
}

fn json_write_string_bytes(bytes: &[u8], escape_slash: bool, out: &mut Vec<u8>) {
    out.push(b'"');
    json_append_escaped_bytes(bytes, escape_slash, out);
    out.push(b'"');
}

fn json_write_val(
    val: &SteelVal,
    escape_slash: bool,
    out: &mut Vec<u8>,
    depth: usize,
) -> Result<(), SteelErr> {
    if depth > 1000 {
        return Err(err_generic("Cannot serialise, excessive nesting (1000)"));
    }
    match val {
        SteelVal::Void => out.extend_from_slice(b"null"),
        SteelVal::BoolV(true) => out.extend_from_slice(b"true"),
        SteelVal::BoolV(false) => out.extend_from_slice(b"false"),
        SteelVal::IntV(n) => {
            use std::io::Write as _;
            let _ = write!(out, "{}", *n);
        }
        SteelVal::NumV(f) => {
            if !f.is_finite() {
                return Err(err_generic(
                    "Cannot serialise number: must not be NaN or Infinity",
                ));
            }
            json_format_g16(*f, out);
        }
        SteelVal::StringV(s) => json_write_string_bytes(s.as_bytes(), escape_slash, out),
        SteelVal::SymbolV(s) => json_write_string_bytes(s.as_bytes(), escape_slash, out),
        SteelVal::CharV(c) => {
            let mut buf = [0u8; 4];
            json_write_string_bytes(c.encode_utf8(&mut buf).as_bytes(), escape_slash, out);
        }
        SteelVal::ByteVector(bv) => {
            let bytes = bv.to_vec();
            json_write_string_bytes(&bytes, escape_slash, out);
        }
        SteelVal::ListV(list) => {
            out.push(b'[');
            for (i, item) in list.iter().enumerate() {
                if i > 0 {
                    out.push(b',');
                }
                json_write_val(item, escape_slash, out, depth + 1)?;
            }
            out.push(b']');
        }
        SteelVal::VectorV(vec) => {
            out.push(b'[');
            for (i, item) in vec.iter().enumerate() {
                if i > 0 {
                    out.push(b',');
                }
                json_write_val(item, escape_slash, out, depth + 1)?;
            }
            out.push(b']');
        }
        SteelVal::MutableVector(mv) => {
            let items: Vec<SteelVal> = mv.borrow(|v| v.to_vec());
            out.push(b'[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(b',');
                }
                json_write_val(item, escape_slash, out, depth + 1)?;
            }
            out.push(b']');
        }
        SteelVal::HashMapV(map) => {
            out.push(b'{');
            let mut entries: Vec<(Vec<u8>, &SteelVal)> = Vec::with_capacity(map.len());
            for (k, v) in map.iter() {
                let key_bytes = match k {
                    SteelVal::StringV(s) => s.as_bytes().to_vec(),
                    SteelVal::SymbolV(s) => s.as_bytes().to_vec(),
                    SteelVal::IntV(n) => n.to_string().into_bytes(),
                    SteelVal::NumV(f) if f.is_finite() => {
                        let mut kb = Vec::new();
                        json_format_g16(*f, &mut kb);
                        kb
                    }
                    _ => {
                        return Err(err_type(
                            "Cannot serialise object key: expected string, symbol, or number",
                        ));
                    }
                };
                entries.push((key_bytes, v));
            }
            entries.sort_unstable_by(|a, b| a.0.cmp(&b.0));
            for (i, (k, v)) in entries.iter().enumerate() {
                if i > 0 {
                    out.push(b',');
                }
                json_write_string_bytes(k, escape_slash, out);
                out.push(b':');
                json_write_val(v, escape_slash, out, depth + 1)?;
            }
            out.push(b'}');
        }
        _ => {
            return Err(err_type(format!(
                "Cannot serialise value of unsupported type: {val:?}"
            )));
        }
    }
    Ok(())
}

fn steel_json_encode(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let mut escape_slash = false;
    if let Some(SteelVal::HashMapV(opts)) = args.get(1) {
        for (k, v) in opts.iter() {
            let key_is_escape_slash = matches!(
                k,
                SteelVal::StringV(s) if s.as_str() == "escape_slash"
            ) || matches!(
                k,
                SteelVal::SymbolV(s) if s.as_str() == "escape_slash"
            );
            if key_is_escape_slash && let SteelVal::BoolV(b) = v {
                escape_slash = *b;
            }
        }
    }
    let mut out = Vec::with_capacity(64);
    json_write_val(&args[0], escape_slash, &mut out, 0)?;
    match String::from_utf8(out) {
        Ok(s) => Ok(SteelVal::StringV(SteelString::from(s.as_str()))),
        Err(e) => Ok(SteelVal::ByteVector(SteelByteVector::new(e.into_bytes()))),
    }
}

type BuiltinFn = fn(&[SteelVal]) -> Result<SteelVal, SteelErr>;

/// Builds the `"rvim/codecs"` Steel builtin module.
pub(crate) fn build_codecs_module() -> BuiltInModule {
    let mut module = BuiltInModule::new("rvim/codecs");
    let defs: &[(&'static str, BuiltinFn, Arity)] = &[
        ("base64-encode", steel_base64_encode, Arity::Exact(1)),
        ("base64-decode", steel_base64_decode, Arity::Exact(1)),
        ("json-encode", steel_json_encode, Arity::Range(1, 2)),
        ("mpack-encode", steel_mpack_encode, Arity::Exact(1)),
        ("mpack-decode", steel_mpack_decode, Arity::Exact(1)),
        (
            "vim-regex-match-str",
            steel_vim_regex_match_str,
            Arity::Exact(2),
        ),
        ("spell-check", steel_spell_check, Arity::Exact(1)),
    ];
    crate::steel::api::register_reference_fns(&mut module, defs);
    module
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_roundtrip_and_invalid_input() {
        let enc = steel_base64_encode(&[SteelVal::StringV("hello world".into())]).unwrap();
        assert_eq!(enc, SteelVal::StringV("aGVsbG8gd29ybGQ=".into()));
        let dec = steel_base64_decode(&[enc]).unwrap();
        assert_eq!(dec, SteelVal::StringV("hello world".into()));
        assert!(steel_base64_decode(&[SteelVal::StringV("!!!".into())]).is_err());
    }

    #[test]
    fn mpack_roundtrip_primitives_and_containers() {
        let sample = SteelVal::ListV(
            vec![
                SteelVal::Void,
                SteelVal::BoolV(true),
                SteelVal::BoolV(false),
                SteelVal::IntV(0),
                SteelVal::IntV(-42),
                SteelVal::IntV(100_000),
                SteelVal::NumV(3.25),
                SteelVal::StringV("neovim".into()),
            ]
            .into(),
        );
        let enc = steel_mpack_encode(std::slice::from_ref(&sample)).unwrap();
        let dec = steel_mpack_decode(&[enc]).unwrap();
        assert_eq!(dec, sample);
    }

    #[test]
    fn json_encode_float_precision_compact_and_raw_bytes() {
        // 16-significant-digit float parity with lua-cjson (not Vimscript 6-digit %g).
        let acos0 = steel_json_encode(&[SteelVal::NumV(0.0_f64.acos())]).unwrap();
        assert_eq!(acos0, SteelVal::StringV("1.570796326794897".into()));
        assert_eq!(
            steel_json_encode(&[SteelVal::NumV(0.1)]).unwrap(),
            SteelVal::StringV("0.1".into())
        );
        assert_eq!(
            steel_json_encode(&[SteelVal::NumV(1e300)]).unwrap(),
            SteelVal::StringV("1e+300".into())
        );

        // Compact arrays and objects without whitespace after ':' or ','.
        let arr =
            SteelVal::ListV(vec![SteelVal::IntV(1), SteelVal::BoolV(true), SteelVal::Void].into());
        assert_eq!(
            steel_json_encode(&[arr]).unwrap(),
            SteelVal::StringV("[1,true,null]".into())
        );

        let mut map = steel::HashMap::new();
        map.insert(SteelVal::StringV("b".into()), SteelVal::IntV(2));
        map.insert(SteelVal::StringV("a".into()), SteelVal::IntV(1));
        assert_eq!(
            steel_json_encode(&[SteelVal::HashMapV(SteelHashMap::from(steel::gc::Gc::new(
                map
            )))])
            .unwrap(),
            SteelVal::StringV(r#"{"a":1,"b":2}"#.into())
        );

        // Escape control chars and optional escape_slash.
        assert_eq!(
            steel_json_encode(&[SteelVal::StringV("a/b\n\t\"\\".into())]).unwrap(),
            SteelVal::StringV(r#""a/b\n\t\"\\""#.into())
        );
        let mut opts = steel::HashMap::new();
        opts.insert(
            SteelVal::StringV("escape_slash".into()),
            SteelVal::BoolV(true),
        );
        assert_eq!(
            steel_json_encode(&[
                SteelVal::StringV("a/b".into()),
                SteelVal::HashMapV(SteelHashMap::from(steel::gc::Gc::new(opts))),
            ])
            .unwrap(),
            SteelVal::StringV(r#""a\/b""#.into())
        );

        // Raw invalid UTF-8 bytes pass through as ByteVector without E474.
        let raw = SteelVal::ByteVector(SteelByteVector::new(vec![b'a', 0x80, b'b']));
        let enc_raw = steel_json_encode(&[raw]).unwrap();
        match enc_raw {
            SteelVal::ByteVector(bv) => assert_eq!(bv.to_vec(), vec![b'"', b'a', 0x80, b'b', b'"']),
            other => panic!("expected ByteVector for raw bytes, got {other:?}"),
        }

        // NaN and Infinity are rejected.
        assert!(steel_json_encode(&[SteelVal::NumV(f64::NAN)]).is_err());
        assert!(steel_json_encode(&[SteelVal::NumV(f64::INFINITY)]).is_err());
    }
}
