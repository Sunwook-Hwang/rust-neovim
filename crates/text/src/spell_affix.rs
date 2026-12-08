//! Affix (.aff) file reader for building spell files.
//! Records live in Native-visible blocks owned by `spellinfo_T`; nothing is cached across calls.
use crate::{
    spell_characters as characters,
    spell_models::{RepEntry, SpellInfo},
    spell_wordtree as wordtree,
    upcalls::{
        reovim_upcall_l3_enc_canonize as enc_canonize, reovim_upcall_l3_os_fopen as os_fopen,
        reovim_upcall_l3_regex_free_program as regex_free_program,
        reovim_upcall_l3_spell_affix_conv_setup_failed as reovim_spell_affix_conv_setup_failed,
        reovim_upcall_l3_spell_affix_convert as reovim_spell_affix_convert,
        reovim_upcall_l3_vim_fgets as vim_fgets, reovim_upcall_l3_vim_regcomp as vim_regcomp,
        reovim_upcall_l5i_os_line_breakcheck as line_breakcheck,
    },
};
use core::{
    cell::Cell,
    ffi::{CStr, c_void},
    ptr,
};
use reovim_base::{allocation, utf8};
use std::collections::HashMap;

const PFX_FLAGS: i32 = -256;
const WFP_NC: i32 = 2;
const WFP_UP: i32 = 4;
const WFP_COMPPERMIT: i32 = 8;
const WFP_COMPFORBID: i32 = 16;
const COMP_CHECKDUP: i32 = 1;
const COMP_CHECKREP: i32 = 2;
const COMP_CHECKCASE: i32 = 4;
const COMP_CHECKTRIPLE: i32 = 8;

pub const MAXLINELEN: usize = 500;
const MAXITEMCNT: usize = 30;
pub const MAXWLEN: usize = 254;
pub const AH_KEY_LEN: usize = 17;
const ZERO_FLAG: i32 = 65009;
const AFT_CHAR: i32 = 0;
const AFT_LONG: i32 = 1;
const AFT_CAPLONG: i32 = 2;
pub const AFT_NUM: i32 = 3;

// Message kinds; the Native side owns the translated format strings.
const M_NOTOPEN: i32 = 1;
const M_CONV_FAILURE: i32 = 2;
const M_CONV_UNSUPPORTED: i32 = 3;
const M_FLAG_VALUE: i32 = 4;
const M_FLAG_AFTER: i32 = 5;
const M_FORBID_AFTER_PFX: i32 = 6;
const M_PERMIT_AFTER_PFX: i32 = 7;
const M_COMPOUNDRULES: i32 = 8;
const M_COMPOUNDWORDMAX: i32 = 9;
const M_COMPOUNDMIN: i32 = 10;
const M_COMPOUNDSYLMAX: i32 = 11;
const M_CHECKCOMPOUNDPATTERN: i32 = 12;
const M_COMBINING: i32 = 13;
const M_DUPLICATE_AFFIX: i32 = 14;
const M_AFFIX_ALSO_USED: i32 = 15;
const M_TRAILING: i32 = 16;
const M_Y_OR_N: i32 = 17;
const M_BROKEN_CONDITION: i32 = 18;
const M_REP_COUNT: i32 = 19;
const M_MAP_COUNT: i32 = 20;
const M_MAP_DUPLICATE: i32 = 21;
const M_UNRECOGNIZED: i32 = 22;
const M_SYLMAX_WITHOUT_SYLLABLE: i32 = 23;
const M_TOO_MANY_PREFIXES: i32 = 24;
const M_TOO_MANY_COMPOUND: i32 = 25;
const M_TOO_MANY_BOTH: i32 = 26;
const M_MISSING_SOFO: i32 = 27;
const M_SAL_AND_SOFO: i32 = 28;
const M_VALUE_DIFFERS: i32 = 29;
const M_FLAG_NOT_NUMBER: i32 = 30;
const M_ILLEGAL_FLAG: i32 = 31;
const M_NAME_TOO_LONG: i32 = 32;

pub struct AffFile {
    pub enc: *mut u8,
    pub flagtype: i32,
    pub rare: u32,
    pub keepcase: u32,
    pub bad: u32,
    pub needaffix: u32,
    pub circumfix: u32,
    pub needcomp: u32,
    pub comproot: u32,
    pub compforbid: u32,
    pub comppermit: u32,
    pub nosuggest: u32,
    pub pfxpostpone: i32,
    pub ignoreextra: bool,
    pub pref: HashMap<Vec<u8>, AffHeader>,
    pub suff: HashMap<Vec<u8>, AffHeader>,
    pub comp: HashMap<Vec<u8>, i32>,
}

impl Default for AffFile {
    fn default() -> Self {
        Self {
            enc: ptr::null_mut(),
            flagtype: 0,
            rare: 0,
            keepcase: 0,
            bad: 0,
            needaffix: 0,
            circumfix: 0,
            needcomp: 0,
            comproot: 0,
            compforbid: 0,
            comppermit: 0,
            nosuggest: 0,
            pfxpostpone: 0,
            ignoreextra: false,
            pref: HashMap::new(),
            suff: HashMap::new(),
            comp: HashMap::new(),
        }
    }
}

pub struct AffEntry {
    pub chop: Option<Vec<u8>>,
    pub add: Option<Vec<u8>>,
    pub flags: Option<Vec<u8>>,
    pub cond: Option<Vec<u8>>,
    pub prog: Cell<*mut c_void>,
    pub compforbid: u8,
    pub comppermit: u8,
}

impl Default for AffEntry {
    fn default() -> Self {
        Self {
            chop: None,
            add: None,
            flags: None,
            cond: None,
            prog: Cell::new(ptr::null_mut()),
            compforbid: 0,
            comppermit: 0,
        }
    }
}

pub struct AffHeader {
    pub flag: u32,
    pub new_id: i32,
    pub combine: i32,
    pub follows: i32,
    pub entries: Vec<AffEntry>,
}

impl Drop for AffFile {
    fn drop(&mut self) {
        // SAFETY: `enc` was allocated by `enc_canonize` (or null), and each `ae.prog` was
        // compiled by `regcomp` (or null).
        unsafe {
            allocation::reovim_xfree(self.enc.cast());
            for map in [&self.pref, &self.suff] {
                for ah in map.values() {
                    for ae in &ah.entries {
                        regfree(ae.prog.get());
                    }
                }
            }
        }
    }
}

use reovim_base::libc_ext::fclose;

/// Pure Safe Rust `atoi`-compatible ASCII decimal parser (leading whitespace, optional sign, digits).
pub fn parse_c_atoi_bytes(bytes: &[u8]) -> i32 {
    let trimmed = bytes
        .iter()
        .position(|&b| !matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c))
        .map_or(&[][..], |i| &bytes[i..]);
    let (neg, rest) = match trimmed {
        [b'-', tail @ ..] => (true, tail),
        [b'+', tail @ ..] => (false, tail),
        _ => (false, trimmed),
    };
    let mut acc: i64 = 0;
    for &b in rest {
        if !b.is_ascii_digit() {
            break;
        }
        acc = acc.wrapping_mul(10).wrapping_add(i64::from(b - b'0'));
    }
    if neg {
        acc.wrapping_neg() as i32
    } else {
        acc as i32
    }
}
pub unsafe fn strlen(s: *const u8) -> usize {
    // SAFETY: Caller passes a valid NUL-terminated C string `s`.
    unsafe { core::ffi::CStr::from_ptr(s.cast()).count_bytes() }
}
/// Pure Safe Rust parser for a leading optional `-` and ASCII decimal digits.
/// Returns `(parsed_i32, bytes_consumed)`.
pub fn parse_signed_digits(bytes: &[u8]) -> (i32, usize) {
    let mut pos = 0usize;
    let neg = bytes.first() == Some(&b'-');
    if neg {
        pos += 1;
    }
    let mut val: i64 = 0;
    while let Some(&b) = bytes.get(pos) {
        if !b.is_ascii_digit() {
            break;
        }
        val = val.wrapping_mul(10).wrapping_add(i64::from(b - b'0'));
        pos += 1;
    }
    let signed = if neg { -(val as i32) } else { val as i32 };
    (signed, pos)
}
fn regcomp(expr: &CStr, strict: bool) -> *mut c_void {
    let flags = 1 + 2 + if strict { 4 } else { 0 };
    // SAFETY: `expr` is a valid NUL-terminated `CStr` compiled on the main editor thread.
    unsafe { vim_regcomp(expr.as_ptr().cast(), flags).cast() }
}
unsafe fn regfree(prog: *mut c_void) {
    // SAFETY: caller guarantees `prog` is null or a compiled regex program.
    unsafe {
        regex_free_program(prog.cast());
    }
}
pub(crate) enum FormatArg {
    Str(*const u8),
    Unsigned(u64),
}

enum SafeFmtArg<'a> {
    Bytes(&'a [u8]),
    Unsigned(u64),
}

/// Formats a C-style `%s`/`%u`/`%d`/`%x` format byte slice into a `Vec<u8>` in Safe Rust.
fn format_c_bytes(fmt: &[u8], args: &[SafeFmtArg<'_>]) -> Vec<u8> {
    use core::fmt::Write as _;
    let mut out = Vec::with_capacity(fmt.len() + 32);
    let mut i = 0;
    let mut arg_idx = 0;
    while i < fmt.len() {
        if fmt[i] != b'%' {
            out.push(fmt[i]);
            i += 1;
            continue;
        }
        i += 1;
        if i >= fmt.len() {
            out.push(b'%');
            break;
        }
        if fmt[i] == b'%' {
            out.push(b'%');
            i += 1;
            continue;
        }
        // Skip optional length modifiers (`l`, `ll`, `z`, `h`).
        while i < fmt.len() && matches!(fmt[i], b'l' | b'z' | b'h') {
            i += 1;
        }
        if i >= fmt.len() {
            break;
        }
        let spec = fmt[i];
        i += 1;
        let arg = args.get(arg_idx);
        arg_idx += 1;
        match (spec, arg) {
            (b's', Some(SafeFmtArg::Bytes(s))) => out.extend_from_slice(s),
            (b'u' | b'd' | b'i', Some(SafeFmtArg::Unsigned(n))) => {
                let mut tmp = String::new();
                let _ = write!(tmp, "{n}");
                out.extend_from_slice(tmp.as_bytes());
            }
            (b'x', Some(SafeFmtArg::Unsigned(n))) => {
                let mut tmp = String::new();
                let _ = write!(tmp, "{n:x}");
                out.extend_from_slice(tmp.as_bytes());
            }
            (b'X', Some(SafeFmtArg::Unsigned(n))) => {
                let mut tmp = String::new();
                let _ = write!(tmp, "{n:X}");
                out.extend_from_slice(tmp.as_bytes());
            }
            _ => {}
        }
    }
    out
}

pub(crate) unsafe fn semsg_fmt(fmt: *const u8, args: &[FormatArg]) {
    // SAFETY: Caller guarantees NUL-terminated format and string arguments.
    unsafe {
        let fmt_bytes = core::ffi::CStr::from_ptr(fmt.cast()).to_bytes();
        let safe_args: Vec<SafeFmtArg<'_>> = args
            .iter()
            .map(|a| match *a {
                FormatArg::Str(p) if !p.is_null() => {
                    SafeFmtArg::Bytes(core::ffi::CStr::from_ptr(p.cast()).to_bytes())
                }
                FormatArg::Str(_) => SafeFmtArg::Bytes(b"(null)"),
                FormatArg::Unsigned(n) => SafeFmtArg::Unsigned(n),
            })
            .collect();
        let formatted = format_c_bytes(fmt_bytes, &safe_args);
        crate::upcalls::reovim_upcall_l0_semsg_bytes(formatted.as_ptr(), formatted.len());
    }
}

pub(crate) unsafe fn smsg_fmt(_: i32, fmt: *const u8, args: &[FormatArg]) {
    // SAFETY: Caller guarantees NUL-terminated format and string arguments.
    unsafe {
        let fmt_bytes = core::ffi::CStr::from_ptr(fmt.cast()).to_bytes();
        let safe_args: Vec<SafeFmtArg<'_>> = args
            .iter()
            .map(|a| match *a {
                FormatArg::Str(p) if !p.is_null() => {
                    SafeFmtArg::Bytes(core::ffi::CStr::from_ptr(p.cast()).to_bytes())
                }
                FormatArg::Str(_) => SafeFmtArg::Bytes(b"(null)"),
                FormatArg::Unsigned(n) => SafeFmtArg::Unsigned(n),
            })
            .collect();
        let formatted = format_c_bytes(fmt_bytes, &safe_args);
        crate::upcalls::reovim_upcall_l3_smsg_bytes(formatted.as_ptr(), formatted.len());
    }
}

fn message(kind: i32, fname: Option<&CStr>, lnum: i32, text: Option<&CStr>) {
    fn smsg_bytes(_: i32, b: &[u8]) {
        // SAFETY: slice pointer and length are valid.
        unsafe { crate::upcalls::reovim_upcall_l3_smsg_bytes(b.as_ptr(), b.len()) }
    }
    let s = |v: Option<&CStr>| FormatArg::Str(v.map_or(ptr::null(), |c| c.as_ptr().cast()));
    let u = |v: i32| FormatArg::Unsigned(v as u64);
    // SAFETY: `fname`/`text` are valid `CStr`s when present, or null when unused by `kind`.
    unsafe {
        match kind {
            M_NOTOPEN => {
                semsg_fmt(c"E484: Can't open file %s".as_ptr().cast(), &[s(fname)]);
            }
            M_CONV_FAILURE => {
                smsg_fmt(
                    0,
                    c"Conversion failure for word in %s line %d: %s"
                        .as_ptr()
                        .cast(),
                    &[s(fname), u(lnum), s(text)],
                );
            }
            M_CONV_UNSUPPORTED => {
                smsg_fmt(
                    0,
                    c"Conversion in %s not supported: from %s to %s"
                        .as_ptr()
                        .cast(),
                    &[
                        s(fname),
                        s(text),
                        FormatArg::Str(
                            *crate::upcalls::reovim_upcall_l2_undo_global_ptr(24).cast::<*mut u8>(),
                        ),
                    ],
                );
            }
            M_FLAG_VALUE => {
                smsg_fmt(
                    0,
                    c"Invalid value for FLAG in %s line %d: %s".as_ptr().cast(),
                    &[s(fname), u(lnum), s(text)],
                );
            }
            M_FLAG_AFTER => {
                smsg_fmt(
                    0,
                    c"FLAG after using flags in %s line %d: %s".as_ptr().cast(),
                    &[s(fname), u(lnum), s(text)],
                );
            }
            M_FORBID_AFTER_PFX => {
                smsg_fmt(
                    0,
                    c"Defining COMPOUNDFORBIDFLAG after PFX item may give wrong results in %s line %d"
                        .as_ptr()
                        .cast(),
                    &[s(fname), u(lnum)],
                );
            }
            M_PERMIT_AFTER_PFX => {
                smsg_fmt(
                    0,
                    c"Defining COMPOUNDPERMITFLAG after PFX item may give wrong results in %s line %d"
                        .as_ptr()
                        .cast(),
                    &[s(fname), u(lnum)],
                );
            }
            M_COMPOUNDRULES => {
                smsg_fmt(
                    0,
                    c"Wrong COMPOUNDRULES value in %s line %d: %s"
                        .as_ptr()
                        .cast(),
                    &[s(fname), u(lnum), s(text)],
                );
            }
            M_COMPOUNDWORDMAX => {
                smsg_fmt(
                    0,
                    c"Wrong COMPOUNDWORDMAX value in %s line %d: %s"
                        .as_ptr()
                        .cast(),
                    &[s(fname), u(lnum), s(text)],
                );
            }
            M_COMPOUNDMIN => {
                smsg_fmt(
                    0,
                    c"Wrong COMPOUNDMIN value in %s line %d: %s".as_ptr().cast(),
                    &[s(fname), u(lnum), s(text)],
                );
            }
            M_COMPOUNDSYLMAX => {
                smsg_fmt(
                    0,
                    c"Wrong COMPOUNDSYLMAX value in %s line %d: %s"
                        .as_ptr()
                        .cast(),
                    &[s(fname), u(lnum), s(text)],
                );
            }
            M_CHECKCOMPOUNDPATTERN => {
                smsg_fmt(
                    0,
                    c"Wrong CHECKCOMPOUNDPATTERN value in %s line %d: %s"
                        .as_ptr()
                        .cast(),
                    &[s(fname), u(lnum), s(text)],
                );
            }
            M_COMBINING => {
                smsg_fmt(
                    0,
                    c"Different combining flag in continued affix block in %s line %d: %s"
                        .as_ptr()
                        .cast(),
                    &[s(fname), u(lnum), s(text)],
                );
            }
            M_DUPLICATE_AFFIX => {
                smsg_fmt(
                    0,
                    c"Duplicate affix in %s line %d: %s".as_ptr().cast(),
                    &[s(fname), u(lnum), s(text)],
                );
            }
            M_AFFIX_ALSO_USED => {
                smsg_fmt(
                    0,
                    c"Affix also used for BAD/RARE/KEEPCASE/NEEDAFFIX/NEEDCOMPOUND/NOSUGGEST in %s line %d: %s"
                        .as_ptr()
                        .cast(),
                    &[s(fname), u(lnum), s(text)],
                );
            }
            M_TRAILING => {
                smsg_fmt(
                    0,
                    c"Trailing text in %s line %d: %s".as_ptr().cast(),
                    &[s(fname), u(lnum), s(text)],
                );
            }
            M_Y_OR_N => {
                smsg_fmt(
                    0,
                    c"Expected Y or N in %s line %d: %s".as_ptr().cast(),
                    &[s(fname), u(lnum), s(text)],
                );
            }
            M_BROKEN_CONDITION => {
                smsg_fmt(
                    0,
                    c"Broken condition in %s line %d: %s".as_ptr().cast(),
                    &[s(fname), u(lnum), s(text)],
                );
            }
            M_REP_COUNT => {
                smsg_fmt(
                    0,
                    c"Expected REP(SAL) count in %s line %d".as_ptr().cast(),
                    &[s(fname), u(lnum)],
                );
            }
            M_MAP_COUNT => {
                smsg_fmt(
                    0,
                    c"Expected MAP count in %s line %d".as_ptr().cast(),
                    &[s(fname), u(lnum)],
                );
            }
            M_MAP_DUPLICATE => {
                smsg_fmt(
                    0,
                    c"Duplicate character in MAP in %s line %d".as_ptr().cast(),
                    &[s(fname), u(lnum)],
                );
            }
            M_UNRECOGNIZED => {
                smsg_fmt(
                    0,
                    c"Unrecognized or duplicate item in %s line %d: %s"
                        .as_ptr()
                        .cast(),
                    &[s(fname), u(lnum), s(text)],
                );
            }
            M_SYLMAX_WITHOUT_SYLLABLE => {
                smsg_bytes(0, b"COMPOUNDSYLMAX used without SYLLABLE");
            }
            M_TOO_MANY_PREFIXES => {
                smsg_bytes(0, b"Too many postponed prefixes");
            }
            M_TOO_MANY_COMPOUND => {
                smsg_bytes(0, b"Too many compound flags");
            }
            M_TOO_MANY_BOTH => {
                smsg_bytes(0, b"Too many postponed prefixes and/or compound flags");
            }
            M_MISSING_SOFO => {
                smsg_fmt(
                    0,
                    c"Missing SOFO%s line in %s".as_ptr().cast(),
                    &[s(text), s(fname)],
                );
            }
            M_SAL_AND_SOFO => {
                smsg_fmt(
                    0,
                    c"Both SAL and SOFO lines in %s".as_ptr().cast(),
                    &[s(fname)],
                );
            }
            M_VALUE_DIFFERS => {
                smsg_fmt(
                    0,
                    c"%s value differs from what is used in another .aff file"
                        .as_ptr()
                        .cast(),
                    &[s(text)],
                );
            }
            M_FLAG_NOT_NUMBER => {
                smsg_fmt(
                    0,
                    c"Flag is not a number in %s line %d: %s".as_ptr().cast(),
                    &[s(fname), u(lnum), s(text)],
                );
            }
            M_ILLEGAL_FLAG => {
                smsg_fmt(
                    0,
                    c"Illegal flag in %s line %d: %s".as_ptr().cast(),
                    &[s(fname), u(lnum), s(text)],
                );
            }
            M_NAME_TOO_LONG => {
                smsg_fmt(
                    0,
                    c"Affix name too long in %s line %d: %s".as_ptr().cast(),
                    &[s(fname), u(lnum), s(text)],
                );
            }
            _ => {}
        }
    }
}
pub fn eq(s: &CStr, name: &CStr) -> bool {
    s.to_bytes() == name.to_bytes()
}
/// Pure Safe Rust check for whether a byte slice contains any non-ASCII byte (`>= 128`).
pub fn has_non_ascii_byte(bytes: &[u8]) -> bool {
    bytes.iter().any(|&b| b >= 128)
}
fn is_rule(
    first: &CStr,
    itemcnt: usize,
    trailing: Option<&CStr>,
    name: &CStr,
    mincount: usize,
) -> bool {
    first.to_bytes() == name.to_bytes()
        && (itemcnt == mincount
            || (itemcnt > mincount
                && trailing.is_some_and(|t| t.to_bytes().first() == Some(&b'#'))))
}
/// Pure Safe Rust classifier for spell `.aff` metadata header keys.
pub fn is_affix_info_key(bytes: &[u8]) -> bool {
    matches!(
        bytes,
        b"NAME" | b"HOME" | b"VERSION" | b"AUTHOR" | b"EMAIL" | b"COPYRIGHT"
    )
}

/// Pure Safe Rust parser for SAL boolean directive values (`"1"` or `"true"`).
pub fn is_sal_truthy(bytes: &[u8]) -> bool {
    matches!(bytes, b"1" | b"true")
}

/// Pure Safe Rust equality on optional byte slices (matches nullable C-string equality).
pub fn opt_cstr_bytes_eq(a: Option<&[u8]>, b: Option<&[u8]>) -> bool {
    a == b
}

/// Pure Safe Rust parser for a single affix flag item (`AFT_CHAR`, `AFT_LONG`, `AFT_CAPLONG`,
/// `AFT_NUM`), returning `(flag, bytes_consumed)`.
pub(crate) fn parse_affix_flag_item(flagtype: i32, bytes: &[u8]) -> (u32, usize) {
    if bytes.is_empty() {
        return (0, 0);
    }
    if flagtype == AFT_NUM {
        if !bytes[0].is_ascii_digit() {
            return (0, 1);
        }
        let (mut res, consumed) = parse_signed_digits(bytes);
        if res == 0 {
            res = ZERO_FLAG;
        }
        return (res as u32, consumed);
    }
    let (step1, mut res) = reovim_base::utf8::decode_with_length_slice(bytes);
    let mut consumed = step1.max(1);
    if flagtype == AFT_LONG
        || (flagtype == AFT_CAPLONG && (i32::from(b'A')..=i32::from(b'Z')).contains(&res))
    {
        if consumed >= bytes.len() {
            return (0, consumed);
        }
        let (step2, c2) = reovim_base::utf8::decode_with_length_slice(&bytes[consumed..]);
        consumed += step2.max(1);
        res = c2.wrapping_add(res.wrapping_shl(16));
    }
    (res as u32, consumed)
}

fn item_flag(flagtype: i32, item: &CStr, fname: &CStr, lnum: i32) -> u32 {
    let bytes = item.to_bytes();
    let (res, consumed) = parse_affix_flag_item(flagtype, bytes);
    if res == 0 {
        let kind = if flagtype == AFT_NUM {
            M_FLAG_NOT_NUMBER
        } else {
            M_ILLEGAL_FLAG
        };
        message(kind, Some(fname), lnum, Some(item));
    }
    if consumed < bytes.len() {
        message(M_NAME_TOO_LONG, Some(fname), lnum, Some(item));
        return 0;
    }
    res
}
/// Pure Safe Rust membership check for `flag` in `afflist` under `flagtype`.
pub fn in_list_bytes(flagtype: i32, afflist: &[u8], flag: u32) -> bool {
    match flagtype {
        AFT_CHAR => crate::spell_characters::utf8_contains_codepoint(afflist, flag as i32),
        AFT_CAPLONG | AFT_LONG => flag_in_long_list(afflist, flagtype, flag),
        AFT_NUM => flag_in_num_list(afflist, flag),
        _ => false,
    }
}
/// Pure Safe Rust membership check for `AFT_LONG` / `AFT_CAPLONG` affix flag lists.
fn flag_in_long_list(afflist: &[u8], flagtype: i32, flag: u32) -> bool {
    let mut i = 0usize;
    while i < afflist.len() {
        let (step, c) = reovim_base::utf8::decode_with_length_slice(&afflist[i..]);
        let mut n = c as u32;
        i += step.max(1);
        if (flagtype == AFT_LONG || (u32::from(b'A')..=u32::from(b'Z')).contains(&n))
            && i < afflist.len()
        {
            let (step2, c2) = reovim_base::utf8::decode_with_length_slice(&afflist[i..]);
            n = (c2 as u32).wrapping_add(n.wrapping_shl(16));
            i += step2.max(1);
        }
        if n == flag {
            return true;
        }
    }
    false
}

/// Pure Safe Rust O(N) single-pass compaction for `process_flags`: strips `comppermit` and
/// `compforbid` flags from `flags` in place, returning `(new_len, saw_permit, saw_forbid)`.
fn process_flags_in_place(
    flags: &mut [u8],
    flagtype: i32,
    comppermit: u32,
    compforbid: u32,
    next_item: impl Fn(&[u8]) -> (u32, usize),
) -> (usize, bool, bool) {
    let len = flags.len();
    let mut read = 0usize;
    let mut write = 0usize;
    let mut saw_permit = false;
    let mut saw_forbid = false;
    while read < len {
        let (flag, consumed) = next_item(&flags[read..]);
        let item_end = (read + consumed).min(len);
        let removed = flag == comppermit || flag == compforbid;
        if removed {
            if flag == comppermit {
                saw_permit = true;
            } else {
                saw_forbid = true;
            }
            read = item_end;
        } else {
            if write != read {
                flags.copy_within(read..item_end, write);
            }
            write += item_end - read;
            read = item_end;
        }
        if flagtype == AFT_NUM && read < len && flags[read] == b',' {
            if !removed {
                flags[write] = b',';
                write += 1;
            }
            read += 1;
        }
    }
    (write, saw_permit, saw_forbid)
}

fn process_flags(affile: &AffFile, entry: &mut AffEntry) {
    if affile.compforbid == 0 && affile.comppermit == 0 {
        return;
    }
    let Some(flags) = entry.flags.as_mut() else {
        return;
    };
    let flagtype = affile.flagtype;
    let (new_len, saw_permit, saw_forbid) = process_flags_in_place(
        flags,
        flagtype,
        affile.comppermit,
        affile.compforbid,
        |tail| parse_affix_flag_item(flagtype, tail),
    );
    if saw_permit {
        entry.comppermit = 1;
    }
    if saw_forbid {
        entry.compforbid = 1;
    }
    if new_len == 0 {
        entry.flags = None;
    } else {
        flags.truncate(new_len);
    }
}
/// Pure Safe Rust ID renumbering when prefix and compound IDs collide below 128.
#[inline]
fn renumber_ids(pref: &mut i32, comp: &mut i32) {
    if *pref == *comp && *comp < 128 {
        *pref = 127;
        *comp = 255;
    }
}

/// Pure Safe Rust encoder for `COMPOUNDRULE` flag strings: preserves operator bytes (`*`, `+`,
/// `?`, `/`, `(`, `)`) and maps each affix flag item through `lookup_or_alloc` into `out` with
/// a trailing NUL terminator. Returns bytes written excluding NUL.
fn encode_compflags_into(
    flags: &[u8],
    flagtype: i32,
    out: &mut [u8],
    mut lookup_or_alloc: impl FnMut(&[u8; AH_KEY_LEN], u32) -> u8,
) -> usize {
    let mut i = 0usize;
    let mut w = 0usize;
    while i < flags.len() {
        if is_comprule_op(flags[i]) {
            out[w] = flags[i];
            w += 1;
            i += 1;
        } else {
            let (flag, consumed) = parse_affix_flag_item(flagtype, &flags[i..]);
            let end = (i + consumed).min(flags.len());
            if flag != 0 {
                let mut key = [0u8; AH_KEY_LEN];
                let n = (end - i).min(AH_KEY_LEN - 1);
                key[..n].copy_from_slice(&flags[i..i + n]);
                out[w] = lookup_or_alloc(&key, flag);
                w += 1;
            }
            i = end;
            if flagtype == AFT_NUM && i < flags.len() && flags[i] == b',' {
                i += 1;
            }
        }
    }
    out[w] = 0;
    w
}

fn compflags(spin: &mut SpellInfo, aff: &mut AffFile, flags: &[u8]) {
    let mut out = if let Some(prev) = spin.compflags.take() {
        let mut v = Vec::with_capacity(prev.len() + 1 + flags.len() + 1);
        v.extend_from_slice(&prev);
        v.push(b'/');
        v
    } else {
        Vec::with_capacity(flags.len() + 1)
    };
    let prefix_len = out.len();
    out.resize(prefix_len + flags.len() + 1, 0);
    let written = encode_compflags_into(flags, aff.flagtype, &mut out[prefix_len..], |key, _| {
        let key_len = key.iter().position(|&b| b == 0).unwrap_or(key.len());
        let key_bytes = &key[..key_len];
        if let Some(&id) = aff.comp.get(key_bytes) {
            id as u8
        } else {
            let mut next;
            loop {
                renumber_ids(&mut spin.newprefid, &mut spin.newcompid);
                next = spin.newcompid;
                spin.newcompid -= 1;
                if !is_reserved_compid(next) {
                    break;
                }
            }
            aff.comp.insert(key_bytes.to_vec(), next);
            next as u8
        }
    });
    out.truncate(prefix_len + written);
    spin.compflags = Some(out);
}
fn add_fromto(list: &mut Vec<RepEntry>, from: &[u8], to: &[u8]) {
    let mut word = [0u8; MAXWLEN];
    let _ = characters::casefold_curwin(from, &mut word);
    let from_len = word.iter().position(|&b| b == 0).unwrap_or(word.len());
    let from_vec = word[..from_len].to_vec();
    let _ = characters::casefold_curwin(to, &mut word);
    let to_len = word.iter().position(|&b| b == 0).unwrap_or(word.len());
    let to_vec = word[..to_len].to_vec();
    list.push(RepEntry {
        from: from_vec,
        to: to_vec,
    });
}
fn check_number(spinval: i32, affval: i32, name: &CStr) {
    if spinval != 0 && spinval != affval {
        message(M_VALUE_DIFFERS, None, 0, Some(name));
    }
}
fn check_string(spinval: Option<&[u8]>, affval: &[u8], name: &CStr) {
    if let Some(prev) = spinval
        && prev != affval
    {
        message(M_VALUE_DIFFERS, None, 0, Some(name));
    }
}
/// Pure Safe Rust equivalent of `snprintf(buf, MAXLINELEN, "^%s" or "%s$", s)`.
fn format_affix_condition(buf: &mut [u8; MAXLINELEN], prefix: bool, s: &[u8]) {
    let mut n = 0;
    let mut put = |c: u8| {
        if n < MAXLINELEN - 1 {
            buf[n] = c;
            n += 1;
        }
    };
    if prefix {
        put(b'^');
    }
    for &b in s {
        put(b);
    }
    if !prefix {
        put(b'$');
    }
    buf[n] = 0;
}

/// Pure Safe Rust in-place replacement of ASCII `_` with space (`_`, 0x5f, never occurs
/// inside multibyte UTF-8 continuation bytes).
fn replace_underscores_with_spaces(bytes: &mut [u8]) {
    for b in bytes {
        if *b == b'_' {
            *b = b' ';
        }
    }
}

/// Returns `true` if any codepoint in `line` already appears in `existing_map` or repeats
/// later in `line`.
fn map_line_has_duplicate_char(existing_map: &[u8], line: &[u8]) -> bool {
    let mut i = 0usize;
    while i < line.len() {
        let (step, c) = reovim_base::utf8::decode_with_length_slice(&line[i..]);
        i += step.max(1);
        if (!existing_map.is_empty()
            && crate::spell_characters::utf8_contains_codepoint(existing_map, c))
            || crate::spell_characters::utf8_contains_codepoint(&line[i..], c)
        {
            return true;
        }
    }
    false
}
#[allow(clippy::too_many_lines, clippy::cognitive_complexity)]
pub fn read(spin: &mut SpellInfo, fname_cstr: &CStr) -> Option<Box<AffFile>> {
    let fname: *const u8 = fname_cstr.as_ptr().cast();
    // SAFETY: `fname` is backed by `fname_cstr` and all file/regex/option upcalls run on the main thread.
    unsafe {
        let mut rline = [0u8; MAXLINELEN];
        let mut pc: *mut u8 = ptr::null_mut();
        let mut items = [ptr::null_mut::<u8>(); MAXITEMCNT];
        let mut lnum = 0i32;
        let mut cur_key: Option<(bool, Vec<u8>)> = None;
        let mut did_postpone_prefix = false;
        let mut aff_todo = 0i32;
        let (mut low, mut fol, mut upp) = (false, false, false);
        let mut found_map = false;
        let (mut compminlen, mut compsylmax, mut compoptions, mut compmax) =
            (0i32, 0i32, 0i32, 0i32);
        let mut flags: Option<Vec<u8>> = None;
        let mut midword: Option<Vec<u8>> = None;
        let mut syllable: Option<Vec<u8>> = None;
        let mut sofofrom: Option<Vec<u8>> = None;
        let mut sofoto: Option<Vec<u8>> = None;

        let fd = os_fopen(fname, c"r".as_ptr().cast());
        if fd.is_null() {
            message(M_NOTOPEN, Some(fname_cstr), 0, None);
            return None;
        }
        let mut msg = b"Reading affix file ".to_vec();
        msg.extend_from_slice(core::ffi::CStr::from_ptr(fname.cast()).to_bytes());
        msg.extend_from_slice(b"...\0");
        if let Ok(msg_cstr) = core::ffi::CStr::from_bytes_until_nul(&msg) {
            crate::spell_sugfile::say(spin, msg_cstr);
        }

        // Only the first file's REP, REPSAL, SAL and MAP items are used.
        let do_rep = spin.rep.is_empty();
        let do_repsal = spin.repsal.is_empty();
        let do_sal = spin.sal.is_empty();
        let do_mapline = spin.map.is_empty();
        let ascii = spin.ascii;

        let mut aff = Box::new(AffFile::default());

        while !vim_fgets(rline.as_mut_ptr(), MAXLINELEN as i32, fd)
            && !*crate::upcalls::reovim_upcall_l2_undo_global_ptr(20).cast::<bool>()
        {
            line_breakcheck();
            lnum += 1;
            if rline[0] == b'#' {
                continue;
            }
            allocation::reovim_xfree(pc.cast());
            let line;
            if spin.conv_slot.conv_kind != 0 {
                pc = reovim_spell_affix_convert(spin.conv_slot.as_spin_ptr(), rline.as_mut_ptr());
                if pc.is_null() {
                    message(
                        M_CONV_FAILURE,
                        Some(fname_cstr),
                        lnum,
                        Some(CStr::from_ptr(rline.as_ptr().cast())),
                    );
                    continue;
                }
                line = pc;
            } else {
                pc = ptr::null_mut();
                line = rline.as_mut_ptr();
            }

            // Split the line into white-separated items; an info item keeps its inner spaces.
            let line_len = strlen(line);
            let mut offsets = [0usize; MAXITEMCNT];
            let itemcnt = split_affix_line_in_place(
                core::slice::from_raw_parts_mut(line, line_len),
                &mut offsets,
            );
            for (dst, &off) in items.iter_mut().zip(offsets.iter()).take(itemcnt) {
                *dst = line.add(off);
            }
            if itemcnt == 0 {
                continue;
            }
            let item_cstr = |i: usize| CStr::from_ptr(items[i].cast());
            let rule = |name: &CStr, min: usize| {
                let trailing = (itemcnt > min).then(|| item_cstr(min));
                is_rule(item_cstr(0), itemcnt, trailing, name, min)
            };
            let flagtype = aff.flagtype;
            let flag_of = move |item: *mut u8| {
                item_flag(flagtype, CStr::from_ptr(item.cast()), fname_cstr, lnum)
            };
            let is_affix = eq(item_cstr(0), c"PFX") || eq(item_cstr(0), c"SFX");
            let is_prefix = *items[0] == b'P';

            if rule(c"SET", 2) && aff.enc.is_null() {
                aff.enc = enc_canonize(items[1]);
                if !ascii
                    && reovim_spell_affix_conv_setup_failed(spin.conv_slot.as_spin_ptr(), aff.enc)
                {
                    let enc_cstr = (!aff.enc.is_null()).then(|| CStr::from_ptr(aff.enc.cast()));
                    message(M_CONV_UNSUPPORTED, Some(fname_cstr), 0, enc_cstr);
                }
                spin.conv_slot.conv_fail = true;
            } else if rule(c"FLAG", 2) && aff.flagtype == AFT_CHAR {
                if eq(item_cstr(1), c"long") {
                    aff.flagtype = AFT_LONG;
                } else if eq(item_cstr(1), c"num") {
                    aff.flagtype = AFT_NUM;
                } else if eq(item_cstr(1), c"caplong") {
                    aff.flagtype = AFT_CAPLONG;
                } else {
                    message(M_FLAG_VALUE, Some(fname_cstr), lnum, Some(item_cstr(1)));
                }
                if aff.rare != 0
                    || aff.keepcase != 0
                    || aff.bad != 0
                    || aff.needaffix != 0
                    || aff.circumfix != 0
                    || aff.needcomp != 0
                    || aff.comproot != 0
                    || aff.nosuggest != 0
                    || flags.is_some()
                    || !aff.suff.is_empty()
                    || !aff.pref.is_empty()
                {
                    message(M_FLAG_AFTER, Some(fname_cstr), lnum, Some(item_cstr(1)));
                }
            } else if is_affix_info_key(CStr::from_ptr(items[0].cast()).to_bytes()) && itemcnt > 1 {
                let k = CStr::from_ptr(items[0].cast()).to_bytes();
                let v = CStr::from_ptr(items[1].cast()).to_bytes();
                spin.append_info(k, v);
            } else if rule(c"MIDWORD", 2) && midword.is_none() {
                midword = Some(CStr::from_ptr(items[1].cast()).to_bytes().to_vec());
            } else if rule(c"TRY", 2) {
                // ignored, the tree is tried instead
            } else if (rule(c"RAR", 2) || rule(c"RARE", 2)) && aff.rare == 0 {
                aff.rare = flag_of(items[1]);
            } else if (rule(c"KEP", 2) || rule(c"KEEPCASE", 2)) && aff.keepcase == 0 {
                aff.keepcase = flag_of(items[1]);
            } else if (rule(c"BAD", 2) || rule(c"FORBIDDENWORD", 2)) && aff.bad == 0 {
                aff.bad = flag_of(items[1]);
            } else if rule(c"NEEDAFFIX", 2) && aff.needaffix == 0 {
                aff.needaffix = flag_of(items[1]);
            } else if rule(c"CIRCUMFIX", 2) && aff.circumfix == 0 {
                aff.circumfix = flag_of(items[1]);
            } else if rule(c"NOSUGGEST", 2) && aff.nosuggest == 0 {
                aff.nosuggest = flag_of(items[1]);
            } else if (rule(c"NEEDCOMPOUND", 2) || rule(c"ONLYINCOMPOUND", 2)) && aff.needcomp == 0
            {
                aff.needcomp = flag_of(items[1]);
            } else if rule(c"COMPOUNDROOT", 2) && aff.comproot == 0 {
                aff.comproot = flag_of(items[1]);
            } else if rule(c"COMPOUNDFORBIDFLAG", 2) && aff.compforbid == 0 {
                aff.compforbid = flag_of(items[1]);
                if !aff.pref.is_empty() {
                    message(M_FORBID_AFTER_PFX, Some(fname_cstr), lnum, None);
                }
            } else if rule(c"COMPOUNDPERMITFLAG", 2) && aff.comppermit == 0 {
                aff.comppermit = flag_of(items[1]);
                if !aff.pref.is_empty() {
                    message(M_PERMIT_AFTER_PFX, Some(fname_cstr), lnum, None);
                }
            } else if rule(c"COMPOUNDFLAG", 2) && flags.is_none() {
                // Turn "COMPOUNDFLAG f" into the rule "f+".
                let item1 = CStr::from_ptr(items[1].cast()).to_bytes();
                let mut v = Vec::with_capacity(item1.len() + 1);
                v.extend_from_slice(item1);
                v.push(b'+');
                flags = Some(v);
            } else if rule(c"COMPOUNDRULES", 2) {
                if parse_c_atoi_bytes(CStr::from_ptr(items[1].cast()).to_bytes()) == 0 {
                    message(M_COMPOUNDRULES, Some(fname_cstr), lnum, Some(item_cstr(1)));
                }
            } else if rule(c"COMPOUNDRULE", 2) {
                // A lone number is the old rule count; anything else is a rule.
                let item1 = CStr::from_ptr(items[1].cast()).to_bytes();
                if flags.is_some() || !item1.iter().all(u8::is_ascii_digit) {
                    let v = flags.get_or_insert_with(Vec::new);
                    if !v.is_empty() {
                        v.push(b'/');
                    }
                    v.extend_from_slice(item1);
                }
            } else if rule(c"COMPOUNDWORDMAX", 2) && compmax == 0 {
                compmax = parse_c_atoi_bytes(CStr::from_ptr(items[1].cast()).to_bytes());
                if compmax == 0 {
                    message(
                        M_COMPOUNDWORDMAX,
                        Some(fname_cstr),
                        lnum,
                        Some(item_cstr(1)),
                    );
                }
            } else if rule(c"COMPOUNDMIN", 2) && compminlen == 0 {
                compminlen = parse_c_atoi_bytes(CStr::from_ptr(items[1].cast()).to_bytes());
                if compminlen == 0 {
                    message(M_COMPOUNDMIN, Some(fname_cstr), lnum, Some(item_cstr(1)));
                }
            } else if rule(c"COMPOUNDSYLMAX", 2) && compsylmax == 0 {
                compsylmax = parse_c_atoi_bytes(CStr::from_ptr(items[1].cast()).to_bytes());
                if compsylmax == 0 {
                    message(M_COMPOUNDSYLMAX, Some(fname_cstr), lnum, Some(item_cstr(1)));
                }
            } else if rule(c"CHECKCOMPOUNDDUP", 1) {
                compoptions |= COMP_CHECKDUP;
            } else if rule(c"CHECKCOMPOUNDREP", 1) {
                compoptions |= COMP_CHECKREP;
            } else if rule(c"CHECKCOMPOUNDCASE", 1) {
                compoptions |= COMP_CHECKCASE;
            } else if rule(c"CHECKCOMPOUNDTRIPLE", 1) {
                compoptions |= COMP_CHECKTRIPLE;
            } else if rule(c"CHECKCOMPOUNDPATTERN", 2) {
                if parse_c_atoi_bytes(CStr::from_ptr(items[1].cast()).to_bytes()) == 0 {
                    message(
                        M_CHECKCOMPOUNDPATTERN,
                        Some(fname_cstr),
                        lnum,
                        Some(item_cstr(1)),
                    );
                }
            } else if rule(c"CHECKCOMPOUNDPATTERN", 3) {
                // Only add the pair when it is not there yet.
                let a = CStr::from_ptr(items[1].cast()).to_bytes();
                let b = CStr::from_ptr(items[2].cast()).to_bytes();
                spin.push_comppat_pair_unique(a, b);
            } else if rule(c"SYLLABLE", 2) && syllable.is_none() {
                syllable = Some(CStr::from_ptr(items[1].cast()).to_bytes().to_vec());
            } else if rule(c"NOBREAK", 1) {
                spin.nobreak = true;
            } else if rule(c"NOSPLITSUGS", 1) {
                spin.nosplitsugs = true;
            } else if rule(c"NOCOMPOUNDSUGS", 1) {
                spin.nocompoundsugs = true;
            } else if rule(c"NOSUGFILE", 1) {
                spin.nosugfile = true;
            } else if rule(c"PFXPOSTPONE", 1) {
                aff.pfxpostpone = 1;
            } else if rule(c"IGNOREEXTRA", 1) {
                aff.ignoreextra = true;
            } else if is_affix && aff_todo == 0 && itemcnt >= 4 {
                let mut lasti = 4usize;
                let item1_bytes = CStr::from_ptr(items[1].cast()).to_bytes();
                let name_len = item1_bytes.len();
                let key_vec = item1_bytes[..name_len.min(AH_KEY_LEN - 1)].to_vec();
                let combine = i32::from(*items[2] == b'Y');
                let map = if is_prefix {
                    &mut aff.pref
                } else {
                    &mut aff.suff
                };
                if let Some(existing) = map.get_mut(&key_vec) {
                    if existing.combine != combine {
                        message(M_COMBINING, Some(fname_cstr), lnum, Some(item_cstr(1)));
                    }
                    if existing.follows == 0 {
                        message(
                            M_DUPLICATE_AFFIX,
                            Some(fname_cstr),
                            lnum,
                            Some(item_cstr(1)),
                        );
                    }
                } else {
                    let flag = flag_of(items[1]);
                    if flag == 0 || name_len >= AH_KEY_LEN {
                        break;
                    }
                    if flag == aff.bad
                        || flag == aff.rare
                        || flag == aff.keepcase
                        || flag == aff.needaffix
                        || flag == aff.circumfix
                        || flag == aff.nosuggest
                        || flag == aff.needcomp
                        || flag == aff.comproot
                    {
                        message(
                            M_AFFIX_ALSO_USED,
                            Some(fname_cstr),
                            lnum,
                            Some(item_cstr(1)),
                        );
                    }
                    let map = if is_prefix {
                        &mut aff.pref
                    } else {
                        &mut aff.suff
                    };
                    map.insert(
                        key_vec.clone(),
                        AffHeader {
                            flag,
                            new_id: 0,
                            combine,
                            follows: 0,
                            entries: Vec::new(),
                        },
                    );
                }
                let map = if is_prefix {
                    &mut aff.pref
                } else {
                    &mut aff.suff
                };
                let cur = map.get_mut(&key_vec).expect("affix header just inserted");
                // An "S" after the count means another block for this affix follows.
                if itemcnt > lasti && eq(item_cstr(lasti), c"S") {
                    lasti += 1;
                    cur.follows = 1;
                } else {
                    cur.follows = 0;
                }
                if itemcnt > lasti && !aff.ignoreextra && *items[lasti] != b'#' {
                    message(M_TRAILING, Some(fname_cstr), lnum, Some(item_cstr(lasti)));
                }
                if !eq(item_cstr(2), c"Y") && !eq(item_cstr(2), c"N") {
                    message(M_Y_OR_N, Some(fname_cstr), lnum, Some(item_cstr(2)));
                }
                if is_prefix && aff.pfxpostpone != 0 {
                    if cur.new_id == 0 {
                        renumber_ids(&mut spin.newprefid, &mut spin.newcompid);
                        spin.newprefid += 1;
                        cur.new_id = spin.newprefid;
                        did_postpone_prefix = false;
                    } else {
                        did_postpone_prefix = true;
                    }
                }
                cur_key = Some((is_prefix, key_vec));
                aff_todo = parse_c_atoi_bytes(CStr::from_ptr(items[3].cast()).to_bytes());
            } else if is_affix
                && aff_todo > 0
                && cur_key.as_ref().is_some_and(|(_, k)| {
                    k.as_slice() == CStr::from_ptr(items[1].cast()).to_bytes()
                })
                && itemcnt >= 5
            {
                let lasti = 5usize;
                // A "-" as the last item is allowed for Myspell compatibility.
                if itemcnt > lasti
                    && *items[lasti] != b'#'
                    && (!eq(item_cstr(lasti), c"-") || itemcnt != lasti + 1)
                {
                    message(M_TRAILING, Some(fname_cstr), lnum, Some(item_cstr(lasti)));
                }
                aff_todo -= 1;
                let mut e = AffEntry::default();
                if !eq(item_cstr(2), c"0") {
                    e.chop = Some(CStr::from_ptr(items[2].cast()).to_bytes().to_vec());
                }
                if !eq(item_cstr(3), c"0") {
                    let add_bytes = CStr::from_ptr(items[3].cast()).to_bytes();
                    // Flags after a slash belong to the affix itself.
                    if let Some(slash) = find_affix_flags_slash(add_bytes) {
                        e.add = Some(add_bytes[..slash].to_vec());
                        e.flags = Some(add_bytes[slash + 1..].to_vec());
                        process_flags(&aff, &mut e);
                    } else {
                        e.add = Some(add_bytes.to_vec());
                        e.flags = None;
                    }
                }

                // With "ascii" an affix that has non-ASCII text is not used.
                let has_non_ascii = e.chop.as_deref().is_some_and(has_non_ascii_byte)
                    || e.add.as_deref().is_some_and(has_non_ascii_byte);
                if !ascii || !has_non_ascii {
                    let mut buf = [0u8; MAXLINELEN];
                    if !eq(item_cstr(4), c".") {
                        let cond_bytes = CStr::from_ptr(items[4].cast()).to_bytes();
                        e.cond = Some(cond_bytes.to_vec());
                        format_affix_condition(&mut buf, is_prefix, cond_bytes);
                        let compiled = regcomp(
                            CStr::from_bytes_until_nul(&buf).expect("NUL-terminated condition"),
                            true,
                        );
                        e.prog.set(compiled);
                        if compiled.is_null() {
                            message(
                                M_BROKEN_CONDITION,
                                Some(fname_cstr),
                                lnum,
                                Some(item_cstr(4)),
                            );
                        }
                    }

                    // A prefix without chop string, or with a chop string that only changes case,
                    // is stored in the prefix tree and applied when the word is checked.
                    let (cur_is_pref, cur_k) = cur_key.as_ref().expect("cur_key set");
                    let cur = if *cur_is_pref {
                        aff.pref.get_mut(cur_k).expect("cur pref exists")
                    } else {
                        aff.suff.get_mut(cur_k).expect("cur suff exists")
                    };
                    if is_prefix && aff.pfxpostpone != 0 && e.flags.is_none() {
                        let mut upper = false;
                        if let (Some(chop), Some(add)) = (e.chop.as_deref(), e.add.as_deref())
                            && !chop.is_empty()
                            && !add.is_empty()
                        {
                            let (chop_step, c) = utf8::decode_with_length_slice(chop);
                            if chop_step == chop.len() {
                                let c_up = characters::capital(c);
                                let cond_matches_c = e.cond.as_deref().is_none_or(|cond| {
                                    !cond.is_empty() && utf8::decode_with_length_slice(cond).1 == c
                                });
                                if c_up != c && cond_matches_c {
                                    let mut last_start = add.len() - 1;
                                    while last_start > 0 && (add[last_start] & 0xc0) == 0x80 {
                                        last_start -= 1;
                                    }
                                    if utf8::decode_with_length_slice(&add[last_start..]).1 == c_up
                                    {
                                        upper = true;
                                        e.chop = None;
                                        if let Some(add_mut) = e.add.as_mut() {
                                            add_mut.truncate(last_start);
                                        }
                                        if e.cond.is_some() {
                                            characters::reovim_spell_onecap(
                                                items[4],
                                                buf.as_mut_ptr(),
                                                true,
                                            );
                                            let new_cond = CStr::from_ptr(buf.as_ptr().cast())
                                                .to_bytes()
                                                .to_vec();
                                            format_affix_condition(&mut buf, true, &new_cond);
                                            e.cond = Some(new_cond);
                                            regfree(e.prog.get());
                                            e.prog.set(regcomp(
                                                CStr::from_bytes_until_nul(&buf)
                                                    .expect("NUL-terminated condition"),
                                                false,
                                            ));
                                        }
                                    }
                                }
                            }
                        }

                        if e.chop.is_none() {
                            // Find a previously used condition.
                            let idx = spin.find_or_insert_prefcond(e.cond.as_deref());

                            // Add the prefix to the prefix tree.
                            let add_slice = e.add.as_deref().unwrap_or(b"");
                            let mut n = PFX_FLAGS;
                            if cur.combine == 0 {
                                n |= WFP_NC;
                            }
                            if upper {
                                n |= WFP_UP;
                            }
                            if e.comppermit != 0 {
                                n |= WFP_COMPPERMIT;
                            }
                            if e.compforbid != 0 {
                                n |= WFP_COMPFORBID;
                            }
                            let prefroot = spin.prefroot;
                            wordtree::add_word_slice(spin, add_slice, prefroot, n, idx, cur.new_id);
                            did_postpone_prefix = true;
                        }

                        // Did not actually use ah_newID, backup si_newprefID.
                        if aff_todo == 0 && !did_postpone_prefix {
                            spin.newprefid -= 1;
                            cur.new_id = 0;
                        }
                    }
                    cur.entries.push(e);
                }
            } else if rule(c"FOL", 2) && !fol {
                fol = true;
            } else if rule(c"LOW", 2) && !low {
                low = true;
            } else if rule(c"UPP", 2) && !upp {
                upp = true;
            } else if rule(c"REP", 2) || rule(c"REPSAL", 2) {
                if !(*items[1]).is_ascii_digit() {
                    message(M_REP_COUNT, Some(fname_cstr), lnum, None);
                }
            } else if (eq(item_cstr(0), c"REP") || eq(item_cstr(0), c"REPSAL")) && itemcnt >= 3 {
                let is_sal = *items[0].add(3) == b'S';
                if itemcnt > 3 && *items[3] != b'#' {
                    message(M_TRAILING, Some(fname_cstr), lnum, Some(item_cstr(3)));
                }
                if if is_sal { do_repsal } else { do_rep } {
                    // An underscore stands for a space.
                    let len1 = strlen(items[1]);
                    replace_underscores_with_spaces(core::slice::from_raw_parts_mut(
                        items[1], len1,
                    ));
                    let len2 = strlen(items[2]);
                    replace_underscores_with_spaces(core::slice::from_raw_parts_mut(
                        items[2], len2,
                    ));
                    let target = if is_sal {
                        &mut spin.repsal
                    } else {
                        &mut spin.rep
                    };
                    add_fromto(
                        target,
                        CStr::from_ptr(items[1].cast()).to_bytes(),
                        CStr::from_ptr(items[2].cast()).to_bytes(),
                    );
                }
            } else if rule(c"MAP", 2) {
                if !found_map {
                    // The first line is the count.
                    found_map = true;
                    if !(*items[1]).is_ascii_digit() {
                        message(M_MAP_COUNT, Some(fname_cstr), lnum, None);
                    }
                } else if do_mapline {
                    // A character may appear in only one MAP item.
                    let line_bytes = CStr::from_ptr(items[1].cast()).to_bytes();
                    if map_line_has_duplicate_char(&spin.map, line_bytes) {
                        message(M_MAP_DUPLICATE, Some(fname_cstr), lnum, None);
                    }
                    spin.map.extend_from_slice(line_bytes);
                    spin.map.push(b'/');
                }
            } else if rule(c"SAL", 3) {
                if do_sal {
                    if eq(item_cstr(1), c"followup") {
                        spin.followup = is_sal_truthy(CStr::from_ptr(items[2].cast()).to_bytes());
                    } else if eq(item_cstr(1), c"collapse_result") {
                        spin.collapse = is_sal_truthy(CStr::from_ptr(items[2].cast()).to_bytes());
                    } else if eq(item_cstr(1), c"remove_accents") {
                        spin.rem_accents =
                            is_sal_truthy(CStr::from_ptr(items[2].cast()).to_bytes());
                    } else {
                        let to = if eq(item_cstr(2), c"_") {
                            &[][..]
                        } else {
                            CStr::from_ptr(items[2].cast()).to_bytes()
                        };
                        add_fromto(
                            &mut spin.sal,
                            CStr::from_ptr(items[1].cast()).to_bytes(),
                            to,
                        );
                    }
                }
            } else if rule(c"SOFOFROM", 2) && sofofrom.is_none() {
                sofofrom = Some(CStr::from_ptr(items[1].cast()).to_bytes().to_vec());
            } else if rule(c"SOFOTO", 2) && sofoto.is_none() {
                sofoto = Some(CStr::from_ptr(items[1].cast()).to_bytes().to_vec());
            } else if eq(item_cstr(0), c"COMMON") {
                for &item in &items[1..itemcnt] {
                    spin.commonwords
                        .insert(CStr::from_ptr(item.cast()).to_bytes().to_vec());
                }
            } else {
                message(M_UNRECOGNIZED, Some(fname_cstr), lnum, Some(item_cstr(0)));
            }
        }

        if (fol || low || upp) && spin.clear_chartab {
            characters::reovim_spell_table_init();
            spin.clear_chartab = false;
        }

        // Use the compound specifications of the .aff file for the spell info.
        if compmax != 0 {
            check_number(spin.compmax, compmax, c"COMPOUNDWORDMAX");
            spin.compmax = compmax;
        }
        if compminlen != 0 {
            check_number(spin.compminlen, compminlen, c"COMPOUNDMIN");
            spin.compminlen = compminlen;
        }
        if compsylmax != 0 {
            if syllable.is_none() {
                message(M_SYLMAX_WITHOUT_SYLLABLE, None, 0, None);
            }
            check_number(spin.compsylmax, compsylmax, c"COMPOUNDSYLMAX");
            spin.compsylmax = compsylmax;
        }
        if compoptions != 0 {
            check_number(spin.compoptions, compoptions, c"COMPOUND options");
            spin.compoptions |= compoptions;
        }
        if let Some(flags_bytes) = flags.as_deref() {
            compflags(spin, &mut aff, flags_bytes);
        }

        // Check that we didn't use too many renumbered flags.
        if spin.newcompid < spin.newprefid {
            let kind = if spin.newcompid == 127 || spin.newcompid == 255 {
                M_TOO_MANY_PREFIXES
            } else if spin.newprefid == 0 || spin.newprefid == 127 {
                M_TOO_MANY_COMPOUND
            } else {
                M_TOO_MANY_BOTH
            };
            message(kind, None, 0, None);
        }

        if let Some(syl) = syllable {
            check_string(spin.syllable.as_deref(), &syl, c"SYLLABLE");
            spin.syllable = Some(syl);
        }
        match (sofofrom, sofoto) {
            (None, None) => {}
            (None, Some(_)) => message(M_MISSING_SOFO, Some(fname_cstr), 0, Some(c"FROM")),
            (Some(_), None) => message(M_MISSING_SOFO, Some(fname_cstr), 0, Some(c"TO")),
            (Some(sf), Some(st)) => {
                if !spin.sal.is_empty() {
                    message(M_SAL_AND_SOFO, Some(fname_cstr), 0, None);
                } else {
                    check_string(spin.sofofr.as_deref(), &sf, c"SOFOFROM");
                    check_string(spin.sofoto.as_deref(), &st, c"SOFOTO");
                    spin.sofofr = Some(sf);
                    spin.sofoto = Some(st);
                }
            }
        }
        if let Some(mw) = midword {
            check_string(spin.midword.as_deref(), &mw, c"MIDWORD");
            spin.midword = Some(mw);
        }

        allocation::reovim_xfree(pc.cast());
        fclose(fd);
        Some(aff)
    }
}

/// Pure Safe Rust check for compound-rule operator bytes (`/?*+[]`).
pub const fn is_comprule_op(byte: u8) -> bool {
    matches!(byte, b'/' | b'?' | b'*' | b'+' | b'[' | b']')
}

/// Pure Safe Rust check for compound-rule IDs reserved by regex/rule syntax (`/?*+[]\-^`).
pub const fn is_reserved_compid(id: i32) -> bool {
    id > 0
        && id < 128
        && matches!(
            id as u8,
            b'/' | b'?' | b'*' | b'+' | b'[' | b']' | b'\\' | b'-' | b'^'
        )
}

/// Pure Safe Rust finder for the `/` separator before affix flags in an affix `add` string.
pub fn find_affix_flags_slash(add: &[u8]) -> Option<usize> {
    add.iter().position(|&b| b == b'/')
}

/// Pure Safe Rust matcher for `AFT_NUM` comma-separated numeric affix flag lists.
/// Zero values map to `ZERO_FLAG` to match Vim's spell affix convention.
pub(crate) fn flag_in_num_list(afflist: &[u8], flag: u32) -> bool {
    let mut i = 0usize;
    while i < afflist.len() {
        let mut val: i64 = 0;
        let neg = afflist[i] == b'-';
        if neg {
            i += 1;
        }
        while i < afflist.len() && afflist[i].is_ascii_digit() {
            val = val
                .saturating_mul(10)
                .saturating_add(i64::from(afflist[i] - b'0'));
            i += 1;
        }
        let signed = if neg { -val } else { val };
        let mut n = signed.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32 as u32;
        if n == 0 {
            n = ZERO_FLAG as u32;
        }
        if n == flag {
            return true;
        }
        if i < afflist.len() {
            i += 1;
        }
    }
    false
}

/// Split a mutable `.aff` line in place into NUL-terminated whitespace-separated items,
/// recording each item's starting byte offset in `offsets` and returning the item count.
/// When the first item is an info key (`is_affix_info_key`), the second item retains
/// embedded spaces and tabs up to the first control character.
pub(crate) fn split_affix_line_in_place(
    line: &mut [u8],
    offsets: &mut [usize; MAXITEMCNT],
) -> usize {
    let mut itemcnt = 0usize;
    let mut i = 0usize;
    let mut first_end = 0usize;
    loop {
        while i < line.len() && line[i] != 0 && line[i] <= b' ' {
            i += 1;
        }
        if i >= line.len() || line[i] == 0 || itemcnt == MAXITEMCNT {
            break;
        }
        offsets[itemcnt] = i;
        itemcnt += 1;
        if itemcnt == 2 && is_affix_info_key(&line[offsets[0]..first_end]) {
            while i < line.len() && (line[i] >= b' ' || line[i] == b'\t') {
                i += 1;
            }
        } else {
            while i < line.len() && line[i] > b' ' {
                i += 1;
            }
            if itemcnt == 1 {
                first_end = i;
            }
        }
        if i >= line.len() || line[i] == 0 {
            break;
        }
        line[i] = 0;
        i += 1;
    }
    itemcnt
}

#[cfg(test)]
mod spell_affix_safe_tests {
    use super::{
        find_affix_flags_slash, has_non_ascii_byte, is_affix_info_key, is_comprule_op,
        is_reserved_compid, is_sal_truthy, opt_cstr_bytes_eq, parse_signed_digits,
    };

    #[test]
    fn comprule_op_and_reserved_compid_classify_ascii_bytes() {
        for &b in b"/?*+[]" {
            assert!(is_comprule_op(b));
            assert!(is_reserved_compid(i32::from(b)));
        }
        for &b in b"\\-^" {
            assert!(!is_comprule_op(b));
            assert!(is_reserved_compid(i32::from(b)));
        }
        assert!(!is_comprule_op(0));
        assert!(!is_comprule_op(b'A'));
        assert!(!is_reserved_compid(0));
        assert!(!is_reserved_compid(-1));
        assert!(!is_reserved_compid(128));
        assert!(!is_reserved_compid(i32::from(b'Z')));

        assert_eq!(find_affix_flags_slash(b"ing/AB"), Some(3));
        assert_eq!(find_affix_flags_slash(b"ing"), None);

        assert_eq!(parse_signed_digits(b"123abc"), (123, 3));
        assert_eq!(parse_signed_digits(b"-42,9"), (-42, 3));
        assert_eq!(parse_signed_digits(b"-x"), (0, 1));
        assert_eq!(parse_signed_digits(b"abc"), (0, 0));

        assert!(!has_non_ascii_byte(b"hello-123"));
        assert!(has_non_ascii_byte("café".as_bytes()));

        for key in [
            b"NAME".as_slice(),
            b"HOME",
            b"VERSION",
            b"AUTHOR",
            b"EMAIL",
            b"COPYRIGHT",
        ] {
            assert!(is_affix_info_key(key));
        }
        assert!(!is_affix_info_key(b"name"));
        assert!(!is_affix_info_key(b"SFX"));

        assert!(is_sal_truthy(b"1"));
        assert!(is_sal_truthy(b"true"));
        assert!(!is_sal_truthy(b"0"));
        assert!(!is_sal_truthy(b"false"));
        assert!(!is_sal_truthy(b"TRUE"));

        assert!(opt_cstr_bytes_eq(None, None));
        assert!(!opt_cstr_bytes_eq(Some(b"a"), None));
        assert!(opt_cstr_bytes_eq(Some(b"cond"), Some(b"cond")));
        assert!(!opt_cstr_bytes_eq(Some(b"a"), Some(b"b")));

        let mut line = *b"SFX A Y 2\n";
        let mut offs = [0usize; super::MAXITEMCNT];
        let n = super::split_affix_line_in_place(&mut line, &mut offs);
        assert_eq!(n, 4);
        assert_eq!(&line[offs[0]..offs[0] + 4], b"SFX\0");
        assert_eq!(&line[offs[1]..offs[1] + 2], b"A\0");
        assert_eq!(&line[offs[2]..offs[2] + 2], b"Y\0");
        assert_eq!(&line[offs[3]..offs[3] + 2], b"2\0");

        let mut info = *b"AUTHOR  Jane Doe\tJr.\n";
        let n = super::split_affix_line_in_place(&mut info, &mut offs);
        assert_eq!(n, 2);
        assert_eq!(&info[offs[0]..offs[0] + 7], b"AUTHOR\0");
        assert_eq!(&info[offs[1]..offs[1] + 13], b"Jane Doe\tJr.\0");

        assert!(super::flag_in_num_list(b"12,34,56", 34));
        assert!(!super::flag_in_num_list(b"12,34,56", 99));
        assert!(super::flag_in_num_list(b"0,7", super::ZERO_FLAG as u32));
        assert!(!super::flag_in_num_list(b"", 1));

        let ab = (u32::from(b'A') << 16) + u32::from(b'b');
        let cd = (u32::from(b'c') << 16) + u32::from(b'd');
        assert!(super::flag_in_long_list(b"Abcd", super::AFT_LONG, ab));
        assert!(super::flag_in_long_list(b"Abcd", super::AFT_LONG, cd));
        assert!(!super::flag_in_long_list(
            b"Abcd",
            super::AFT_LONG,
            u32::from(b'c')
        ));
        assert!(super::flag_in_long_list(b"Abcd", super::AFT_CAPLONG, ab));
        assert!(super::flag_in_long_list(
            b"Abcd",
            super::AFT_CAPLONG,
            u32::from(b'c')
        ));

        let mut flags = *b"APFX";
        let (new_len, permit, forbid) = super::process_flags_in_place(
            &mut flags,
            super::AFT_CHAR,
            u32::from(b'P'),
            u32::from(b'F'),
            |s| (u32::from(s[0]), 1),
        );
        assert_eq!(
            (&flags[..new_len], permit, forbid),
            (&b"AX"[..], true, true)
        );

        let mut cond_buf = [0u8; super::MAXLINELEN];
        super::format_affix_condition(&mut cond_buf, true, b"abc");
        assert_eq!(&cond_buf[..5], b"^abc\0");
        super::format_affix_condition(&mut cond_buf, false, b"xyz");
        assert_eq!(&cond_buf[..5], b"xyz$\0");

        let mut rep = *b"foo_bar_baz";
        super::replace_underscores_with_spaces(&mut rep);
        assert_eq!(&rep, b"foo bar baz");

        assert!(!super::map_line_has_duplicate_char(b"ab", b"cd"));
        assert!(super::map_line_has_duplicate_char(b"ab", b"cb"));
        assert!(super::map_line_has_duplicate_char(b"", b"cc"));
        assert!(super::map_line_has_duplicate_char(
            "éà".as_bytes(),
            "üé".as_bytes()
        ));

        assert_eq!(
            super::parse_affix_flag_item(super::AFT_CHAR, b"ab"),
            (u32::from(b'a'), 1)
        );
        assert_eq!(
            super::parse_affix_flag_item(super::AFT_LONG, b"Abc"),
            (ab, 2)
        );
        assert_eq!(super::parse_affix_flag_item(super::AFT_LONG, b"A"), (0, 1));
        assert_eq!(
            super::parse_affix_flag_item(super::AFT_CAPLONG, b"ab"),
            (u32::from(b'a'), 1)
        );
        assert_eq!(
            super::parse_affix_flag_item(super::AFT_NUM, b"42,9"),
            (42, 2)
        );
        assert_eq!(
            super::parse_affix_flag_item(super::AFT_NUM, b"0,9"),
            (super::ZERO_FLAG as u32, 1)
        );
        assert_eq!(super::parse_affix_flag_item(super::AFT_NUM, b"x"), (0, 1));

        let (mut p, mut c) = (50, 50);
        super::renumber_ids(&mut p, &mut c);
        assert_eq!((p, c), (127, 255));
        let (mut p2, mut c2) = (130, 130);
        super::renumber_ids(&mut p2, &mut c2);
        assert_eq!((p2, c2), (130, 130));

        let mut comp_out = [0u8; 16];
        let written =
            super::encode_compflags_into(b"a+b*", super::AFT_CHAR, &mut comp_out, |_, f| {
                (f as u8).to_ascii_uppercase()
            });
        assert_eq!(written, 4);
        assert_eq!(&comp_out[..5], b"A+B*\0");
    }

    #[test]
    fn format_c_bytes_and_signed_digits_safe() {
        assert_eq!(super::parse_signed_digits(b"-42xyz"), (-42, 3));
        assert_eq!(super::parse_signed_digits(b"0"), (0, 1));
        assert_eq!(super::parse_signed_digits(b"abc"), (0, 0));
        assert_eq!(
            super::format_c_bytes(
                b"E484: %s line %d (0x%x) %%",
                &[
                    super::SafeFmtArg::Bytes(b"foo.aff"),
                    super::SafeFmtArg::Unsigned(12),
                    super::SafeFmtArg::Unsigned(0x2a),
                ],
            ),
            b"E484: foo.aff line 12 (0x2a) %"
        );
    }
}
