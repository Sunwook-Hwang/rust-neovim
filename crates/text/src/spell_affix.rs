//! Affix (.aff) file reader for building spell files.
//! Records live in Native-visible blocks owned by `spellinfo_T`; nothing is cached across calls.
use crate::{
    spell_characters as characters,
    spell_wordtree::{self as wordtree, at},
    upcalls::{
        reovim_upcall_l3_enc_canonize as enc_canonize, reovim_upcall_l3_os_fopen as os_fopen,
        reovim_upcall_l3_regex_free_program as regex_free_program,
        reovim_upcall_l3_spell_affix_conv_setup_failed as reovim_spell_affix_conv_setup_failed,
        reovim_upcall_l3_spell_affix_convert as reovim_spell_affix_convert,
        reovim_upcall_l3_utf_head_off as utf_head_off,
        reovim_upcall_l3_utfc_ptr2len as utfc_ptr2len, reovim_upcall_l3_vim_fgets as vim_fgets,
        reovim_upcall_l3_vim_regcomp as vim_regcomp,
        reovim_upcall_l5i_os_line_breakcheck as line_breakcheck,
    },
};
use core::{
    ffi::{CStr, c_void},
    mem, ptr,
};
use reovim_base::allocation;
use reovim_base::{
    garray::{self, GArray},
    hashtab::{self, HashItem, HashTable},
    hashtab_retired::HASH_REMOVED as hash_removed,
    utf8,
};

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

#[repr(C)]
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
    pub pref: HashTable,
    pub suff: HashTable,
    pub comp: HashTable,
}
#[repr(C)]
pub struct AffEntry {
    pub next: *mut AffEntry,
    pub chop: *mut u8,
    pub add: *mut u8,
    pub flags: *mut u8,
    pub cond: *mut u8,
    pub prog: *mut c_void,
    pub compforbid: u8,
    pub comppermit: u8,
}
#[repr(C)]
pub struct AffHeader {
    pub key: [u8; AH_KEY_LEN],
    pub flag: u32,
    pub new_id: i32,
    pub combine: i32,
    pub follows: i32,
    pub first: *mut AffEntry,
}
#[repr(C)]
pub struct CompItem {
    pub key: [u8; AH_KEY_LEN],
    pub flag: u32,
    pub new_id: i32,
}
#[repr(C)]
pub struct FromTo {
    pub from: *mut u8,
    pub to: *mut u8,
}
// The same numbers are asserted against the Native records in spellfile.c.
const _: () = {
    assert!(mem::offset_of!(AffFile, nosuggest) == 48);
    assert!(mem::offset_of!(AffFile, ignoreextra) == 56);
    assert!(mem::offset_of!(AffFile, pref) == 64);
    assert!(mem::size_of::<AffFile>() == 64 + 3 * mem::size_of::<HashTable>());
    assert!(mem::offset_of!(AffEntry, prog) == 40);
    assert!(mem::offset_of!(AffEntry, comppermit) == 49);
    assert!(mem::size_of::<AffEntry>() == 56);
    assert!(mem::offset_of!(AffHeader, flag) == 20);
    assert!(mem::offset_of!(AffHeader, first) == 40);
    assert!(mem::size_of::<AffHeader>() == 48);
    assert!(mem::offset_of!(CompItem, new_id) == 24);
    assert!(mem::size_of::<CompItem>() == 28);
    assert!(mem::size_of::<FromTo>() == 16);
};

pub use crate::spell_models::{
    OFF_SI_ASCII, OFF_SI_CLEAR_CHARTAB, OFF_SI_COLLAPSE, OFF_SI_COMMONWORDS, OFF_SI_COMPFLAGS,
    OFF_SI_COMPMAX, OFF_SI_COMPMINLEN, OFF_SI_COMPOPTIONS, OFF_SI_COMPPAT, OFF_SI_COMPSYLMAX,
    OFF_SI_FOLLOWUP, OFF_SI_INFO, OFF_SI_MAP, OFF_SI_MIDWORD, OFF_SI_NEWCOMPID, OFF_SI_NEWPREFID,
    OFF_SI_NOBREAK, OFF_SI_NOCOMPOUNDSUGS, OFF_SI_NOSPLITSUGS, OFF_SI_NOSUGFILE, OFF_SI_PREFCOND,
    OFF_SI_PREFROOT, OFF_SI_REM_ACCENTS, OFF_SI_REP, OFF_SI_REPSAL, OFF_SI_SAL, OFF_SI_SOFOFR,
    OFF_SI_SOFOTO, OFF_SI_SYLLABLE,
};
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
pub unsafe fn getdigits_int(pp: *mut *mut u8) -> i32 {
    unsafe {
        let p = *pp;
        let (val, consumed) = parse_signed_digits(CStr::from_ptr(p.cast()).to_bytes());
        *pp = p.add(consumed);
        val
    }
}
pub unsafe fn hash_find(ht: *const HashTable, key: *const u8, removed: *const u8) -> *mut HashItem {
    unsafe { hashtab::reovim_hash_find((*ht).array, (*ht).mask, key, removed) }
}
unsafe fn regcomp(expr: *const u8, strict: bool) -> *mut c_void {
    // SAFETY: caller guarantees NUL-terminated `expr`.
    unsafe {
        let flags = 1 + 2 + if strict { 4 } else { 0 };
        vim_regcomp(expr, flags).cast()
    }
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

unsafe fn message(kind: i32, fname: *const u8, lnum: i32, text: *const u8) {
    unsafe fn smsg_bytes(_: i32, b: &[u8]) {
        // SAFETY: slice pointer and length are valid.
        unsafe { crate::upcalls::reovim_upcall_l3_smsg_bytes(b.as_ptr(), b.len()) }
    }
    let s = FormatArg::Str;
    let u = |v: i32| FormatArg::Unsigned(v as u64);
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
                        s(*crate::upcalls::reovim_upcall_l2_undo_global_ptr(24).cast::<*mut u8>()),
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
pub unsafe fn eq(s: *const u8, name: &CStr) -> bool {
    // SAFETY: Caller supplies a valid NUL-terminated string `s`.
    unsafe { CStr::from_ptr(s.cast()).to_bytes() == name.to_bytes() }
}
/// Pure Safe Rust single-pass concatenation of byte slices into `out` with a trailing NUL.
/// Returns the number of bytes written excluding the NUL terminator.
fn join_cstr_parts(out: &mut [u8], parts: &[&[u8]]) -> usize {
    let mut pos = 0usize;
    for part in parts {
        let end = pos + part.len();
        out[pos..end].copy_from_slice(part);
        pos = end;
    }
    out[pos] = 0;
    pos
}

pub unsafe fn save(spin: *mut c_void, s: *const u8) -> *mut u8 {
    unsafe {
        let size = strlen(s) + 1;
        let p = wordtree::room(spin, size, false);
        ptr::copy_nonoverlapping(s, p, size);
        p
    }
}
pub unsafe fn empty(hi: *const HashItem) -> bool {
    unsafe { (*hi).key.is_null() || (*hi).key == &raw const hash_removed }
}
/// Pure Safe Rust check for whether a byte slice contains any non-ASCII byte (`>= 128`).
pub fn has_non_ascii_byte(bytes: &[u8]) -> bool {
    bytes.iter().any(|&b| b >= 128)
}
pub unsafe fn non_ascii(s: *const u8) -> bool {
    // SAFETY: Caller passes either null or a valid NUL-terminated string pointer.
    unsafe { !s.is_null() && has_non_ascii_byte(CStr::from_ptr(s.cast()).to_bytes()) }
}
unsafe fn is_rule(items: *const *mut u8, itemcnt: i32, name: *const u8, mincount: i32) -> bool {
    // SAFETY: Caller supplies valid NUL-terminated `items[0..itemcnt]` and `name`.
    unsafe {
        CStr::from_ptr((*items).cast()).to_bytes() == CStr::from_ptr(name.cast()).to_bytes()
            && (itemcnt == mincount
                || (itemcnt > mincount && **items.add(mincount as usize) == b'#'))
    }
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

pub unsafe fn get_item(flagtype: i32, pp: *mut *mut u8) -> u32 {
    // SAFETY: Caller supplies a valid pointer to a NUL-terminated string pointer.
    unsafe {
        let bytes = CStr::from_ptr((*pp).cast()).to_bytes();
        let (res, consumed) = parse_affix_flag_item(flagtype, bytes);
        *pp = (*pp).add(consumed);
        res
    }
}
unsafe fn item_flag(flagtype: i32, item: *mut u8, fname: *const u8, lnum: i32) -> u32 {
    unsafe {
        let bytes = CStr::from_ptr(item.cast()).to_bytes();
        let (res, consumed) = parse_affix_flag_item(flagtype, bytes);
        if res == 0 {
            let kind = if flagtype == AFT_NUM {
                M_FLAG_NOT_NUMBER
            } else {
                M_ILLEGAL_FLAG
            };
            message(kind, fname, lnum, item);
        }
        if consumed < bytes.len() {
            message(M_NAME_TOO_LONG, fname, lnum, item);
            return 0;
        }
        res
    }
}
pub unsafe fn in_list(flagtype: i32, afflist: *mut u8, flag: u32) -> bool {
    unsafe {
        match flagtype {
            AFT_CHAR => {
                return crate::spell_characters::utf8_contains_codepoint(
                    core::ffi::CStr::from_ptr(afflist.cast()).to_bytes(),
                    flag as i32,
                );
            }
            AFT_CAPLONG | AFT_LONG => {
                return flag_in_long_list(
                    core::ffi::CStr::from_ptr(afflist.cast()).to_bytes(),
                    flagtype,
                    flag,
                );
            }
            AFT_NUM => {
                return flag_in_num_list(
                    core::ffi::CStr::from_ptr(afflist.cast()).to_bytes(),
                    flag,
                );
            }
            _ => {}
        }
        false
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

unsafe fn process_flags(affile: *mut AffFile, entry: *mut AffEntry) {
    unsafe {
        if !(*entry).flags.is_null() && ((*affile).compforbid != 0 || (*affile).comppermit != 0) {
            let len = strlen((*entry).flags);
            let slice = core::slice::from_raw_parts_mut((*entry).flags, len);
            let flagtype = (*affile).flagtype;
            let (new_len, saw_permit, saw_forbid) = process_flags_in_place(
                slice,
                flagtype,
                (*affile).comppermit,
                (*affile).compforbid,
                |tail| parse_affix_flag_item(flagtype, tail),
            );
            *(*entry).flags.add(new_len) = 0;
            if saw_permit {
                (*entry).comppermit = 1;
            }
            if saw_forbid {
                (*entry).compforbid = 1;
            }
            if new_len == 0 {
                (*entry).flags = ptr::null_mut();
            }
        }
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

unsafe fn renumber(spin: *mut c_void) {
    unsafe {
        let pref: *mut i32 = at(spin, OFF_SI_NEWPREFID);
        let comp: *mut i32 = at(spin, OFF_SI_NEWCOMPID);
        renumber_ids(&mut *pref, &mut *comp);
    }
}
unsafe fn compflags(spin: *mut c_void, aff: *mut AffFile, flags: *mut u8) {
    unsafe {
        let slot: *mut *mut u8 = at(spin, OFF_SI_COMPFLAGS);
        let prev = if (*slot).is_null() {
            &[][..]
        } else {
            CStr::from_ptr((*slot).cast()).to_bytes()
        };
        let mut len = strlen(flags) + 1;
        if !prev.is_empty() {
            len += prev.len() + 1;
        }
        let out = wordtree::room(spin, len, false);
        let prefix_len = if !prev.is_empty() {
            join_cstr_parts(core::slice::from_raw_parts_mut(out, len), &[prev, b"/"])
        } else {
            0
        };
        *slot = out;
        let flagtype = (*aff).flagtype;
        let flags_bytes = CStr::from_ptr(flags.cast()).to_bytes();
        let tail_out = core::slice::from_raw_parts_mut(out.add(prefix_len), len - prefix_len);
        encode_compflags_into(flags_bytes, flagtype, tail_out, |key, flag| {
            let hi = hash_find(&(*aff).comp, key.as_ptr(), &raw const hash_removed);
            if !empty(hi) {
                (*(*hi).key.cast::<CompItem>()).new_id as u8
            } else {
                let ci: *mut CompItem =
                    wordtree::room(spin, mem::size_of::<CompItem>(), true).cast();
                (*ci).key = *key;
                (*ci).flag = flag;
                let comp: *mut i32 = at(spin, OFF_SI_NEWCOMPID);
                let mut next;
                loop {
                    renumber(spin);
                    next = *comp;
                    *comp -= 1;
                    if !is_reserved_compid(next) {
                        break;
                    }
                }
                (*ci).new_id = next;
                hashtab::reovim_hash_add(&mut (*aff).comp, (*ci).key.as_mut_ptr());
                next as u8
            }
        });
    }
}
unsafe fn add_fromto(spin: *mut c_void, gap: *mut GArray, from: *const u8, to: *const u8) {
    unsafe {
        let mut word = [0u8; MAXWLEN];
        let ftp: *mut FromTo = garray::ga_append_via_ptr(gap, mem::size_of::<FromTo>()).cast();
        characters::reovim_spell_casefold(
            *crate::upcalls::reovim_upcall_l2_undo_global_ptr(19).cast::<*mut core::ffi::c_void>(),
            from,
            strlen(from) as i32,
            word.as_mut_ptr(),
            MAXWLEN as i32,
        );
        (*ftp).from = save(spin, word.as_ptr());
        characters::reovim_spell_casefold(
            *crate::upcalls::reovim_upcall_l2_undo_global_ptr(19).cast::<*mut core::ffi::c_void>(),
            to,
            strlen(to) as i32,
            word.as_mut_ptr(),
            MAXWLEN as i32,
        );
        (*ftp).to = save(spin, word.as_ptr());
    }
}
unsafe fn check_number(spinval: i32, affval: i32, name: &CStr) {
    unsafe {
        if spinval != 0 && spinval != affval {
            message(M_VALUE_DIFFERS, ptr::null(), 0, name.as_ptr().cast());
        }
    }
}
unsafe fn check_string(spinval: *const u8, affval: *const u8, name: &CStr) {
    unsafe {
        if !spinval.is_null()
            && CStr::from_ptr(spinval.cast()).to_bytes() != CStr::from_ptr(affval.cast()).to_bytes()
        {
            message(M_VALUE_DIFFERS, ptr::null(), 0, name.as_ptr().cast());
        }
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
pub unsafe fn free_aff(aff: *mut AffFile) {
    unsafe {
        allocation::reovim_xfree((*aff).enc.cast());
        for ht in [
            ptr::addr_of_mut!((*aff).pref),
            ptr::addr_of_mut!((*aff).suff),
        ] {
            let mut todo = (*ht).used as i32;
            let mut hi = (*ht).array;
            while todo > 0 {
                if !empty(hi) {
                    todo -= 1;
                    let mut ae = (*(*hi).key.cast::<AffHeader>()).first;
                    while !ae.is_null() {
                        regfree((*ae).prog);
                        ae = (*ae).next;
                    }
                }
                hi = hi.add(1);
            }
        }
        hashtab::reovim_hash_clear(ptr::addr_of_mut!((*aff).pref));
        hashtab::reovim_hash_clear(ptr::addr_of_mut!((*aff).suff));
        hashtab::reovim_hash_clear(ptr::addr_of_mut!((*aff).comp));
    }
}
#[allow(clippy::too_many_lines, clippy::cognitive_complexity)]
pub unsafe fn read(spin: *mut c_void, fname: *const u8) -> *mut AffFile {
    unsafe {
        let mut rline = [0u8; MAXLINELEN];
        let mut pc: *mut u8 = ptr::null_mut();
        let mut items = [ptr::null_mut::<u8>(); MAXITEMCNT];
        let mut lnum = 0i32;
        let mut cur: *mut AffHeader = ptr::null_mut();
        let mut did_postpone_prefix = false;
        let mut aff_todo = 0i32;
        let (mut low, mut fol, mut upp) = (false, false, false);
        let mut found_map = false;
        let (mut compminlen, mut compsylmax, mut compoptions, mut compmax) =
            (0i32, 0i32, 0i32, 0i32);
        let mut flags: *mut u8 = ptr::null_mut();
        let mut midword: *mut u8 = ptr::null_mut();
        let mut syllable: *mut u8 = ptr::null_mut();
        let mut sofofrom: *mut u8 = ptr::null_mut();
        let mut sofoto: *mut u8 = ptr::null_mut();

        let fd = os_fopen(fname, c"r".as_ptr().cast());
        if fd.is_null() {
            message(M_NOTOPEN, fname, 0, ptr::null());
            return ptr::null_mut();
        }
        let mut msg = b"Reading affix file ".to_vec();
        msg.extend_from_slice(core::ffi::CStr::from_ptr(fname.cast()).to_bytes());
        msg.extend_from_slice(b"...\0");
        crate::spell_sugfile::reovim_spell_sugfile_say(spin, msg.as_ptr());

        // Only the first file's REP, REPSAL, SAL and MAP items are used.
        let rep: *mut GArray = at(spin, OFF_SI_REP);
        let repsal: *mut GArray = at(spin, OFF_SI_REPSAL);
        let sal: *mut GArray = at(spin, OFF_SI_SAL);
        let map: *mut GArray = at(spin, OFF_SI_MAP);
        let do_rep = (*rep).len <= 0;
        let do_repsal = (*repsal).len <= 0;
        let do_sal = (*sal).len <= 0;
        let do_mapline = (*map).len <= 0;
        let ascii = *at::<i32>(spin, OFF_SI_ASCII) != 0;
        let newprefid: *mut i32 = at(spin, OFF_SI_NEWPREFID);

        let aff: *mut AffFile = wordtree::room(spin, mem::size_of::<AffFile>(), true).cast();
        hashtab::reovim_hash_init(ptr::addr_of_mut!((*aff).pref));
        hashtab::reovim_hash_init(ptr::addr_of_mut!((*aff).suff));
        hashtab::reovim_hash_init(ptr::addr_of_mut!((*aff).comp));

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
            if *spin.cast::<u8>().add(112).cast::<i32>() != 0 {
                pc = reovim_spell_affix_convert(spin, rline.as_mut_ptr());
                if pc.is_null() {
                    message(M_CONV_FAILURE, fname, lnum, rline.as_ptr());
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
            let cnt = itemcnt as i32;
            let rule =
                |name: &CStr, min: i32| is_rule(items.as_ptr(), cnt, name.as_ptr().cast(), min);
            let flag_of = move |item: *mut u8| item_flag((*aff).flagtype, item, fname, lnum);
            let is_affix = eq(items[0], c"PFX") || eq(items[0], c"SFX");
            let is_prefix = *items[0] == b'P';

            if rule(c"SET", 2) && (*aff).enc.is_null() {
                (*aff).enc = enc_canonize(items[1]);
                if !ascii && reovim_spell_affix_conv_setup_failed(spin, (*aff).enc) {
                    message(M_CONV_UNSUPPORTED, fname, 0, (*aff).enc);
                }
                *spin.cast::<u8>().add(112 + 16).cast::<bool>() = true;
            } else if rule(c"FLAG", 2) && (*aff).flagtype == AFT_CHAR {
                if eq(items[1], c"long") {
                    (*aff).flagtype = AFT_LONG;
                } else if eq(items[1], c"num") {
                    (*aff).flagtype = AFT_NUM;
                } else if eq(items[1], c"caplong") {
                    (*aff).flagtype = AFT_CAPLONG;
                } else {
                    message(M_FLAG_VALUE, fname, lnum, items[1]);
                }
                if (*aff).rare != 0
                    || (*aff).keepcase != 0
                    || (*aff).bad != 0
                    || (*aff).needaffix != 0
                    || (*aff).circumfix != 0
                    || (*aff).needcomp != 0
                    || (*aff).comproot != 0
                    || (*aff).nosuggest != 0
                    || !flags.is_null()
                    || (*aff).suff.used > 0
                    || (*aff).pref.used > 0
                {
                    message(M_FLAG_AFTER, fname, lnum, items[1]);
                }
            } else if is_affix_info_key(CStr::from_ptr(items[0].cast()).to_bytes()) && itemcnt > 1 {
                let info: *mut *mut u8 = at(spin, OFF_SI_INFO);
                let old_bytes = if (*info).is_null() {
                    &[][..]
                } else {
                    CStr::from_ptr((*info).cast()).to_bytes()
                };
                let k = CStr::from_ptr(items[0].cast()).to_bytes();
                let v = CStr::from_ptr(items[1].cast()).to_bytes();
                let cap = old_bytes.len() + k.len() + v.len() + 3;
                let p = wordtree::room(spin, cap, false);
                let out = core::slice::from_raw_parts_mut(p, cap);
                if (*info).is_null() {
                    join_cstr_parts(out, &[k, b" ", v]);
                } else {
                    join_cstr_parts(out, &[old_bytes, b"\n", k, b" ", v]);
                }
                *info = p;
            } else if rule(c"MIDWORD", 2) && midword.is_null() {
                midword = save(spin, items[1]);
            } else if rule(c"TRY", 2) {
                // ignored, the tree is tried instead
            } else if (rule(c"RAR", 2) || rule(c"RARE", 2)) && (*aff).rare == 0 {
                (*aff).rare = flag_of(items[1]);
            } else if (rule(c"KEP", 2) || rule(c"KEEPCASE", 2)) && (*aff).keepcase == 0 {
                (*aff).keepcase = flag_of(items[1]);
            } else if (rule(c"BAD", 2) || rule(c"FORBIDDENWORD", 2)) && (*aff).bad == 0 {
                (*aff).bad = flag_of(items[1]);
            } else if rule(c"NEEDAFFIX", 2) && (*aff).needaffix == 0 {
                (*aff).needaffix = flag_of(items[1]);
            } else if rule(c"CIRCUMFIX", 2) && (*aff).circumfix == 0 {
                (*aff).circumfix = flag_of(items[1]);
            } else if rule(c"NOSUGGEST", 2) && (*aff).nosuggest == 0 {
                (*aff).nosuggest = flag_of(items[1]);
            } else if (rule(c"NEEDCOMPOUND", 2) || rule(c"ONLYINCOMPOUND", 2))
                && (*aff).needcomp == 0
            {
                (*aff).needcomp = flag_of(items[1]);
            } else if rule(c"COMPOUNDROOT", 2) && (*aff).comproot == 0 {
                (*aff).comproot = flag_of(items[1]);
            } else if rule(c"COMPOUNDFORBIDFLAG", 2) && (*aff).compforbid == 0 {
                (*aff).compforbid = flag_of(items[1]);
                if (*aff).pref.used > 0 {
                    message(M_FORBID_AFTER_PFX, fname, lnum, ptr::null());
                }
            } else if rule(c"COMPOUNDPERMITFLAG", 2) && (*aff).comppermit == 0 {
                (*aff).comppermit = flag_of(items[1]);
                if (*aff).pref.used > 0 {
                    message(M_PERMIT_AFTER_PFX, fname, lnum, ptr::null());
                }
            } else if rule(c"COMPOUNDFLAG", 2) && flags.is_null() {
                // Turn "COMPOUNDFLAG f" into the rule "f+".
                let item1 = CStr::from_ptr(items[1].cast()).to_bytes();
                let cap = item1.len() + 2;
                let p = wordtree::room(spin, cap, false);
                join_cstr_parts(core::slice::from_raw_parts_mut(p, cap), &[item1, b"+"]);
                flags = p;
            } else if rule(c"COMPOUNDRULES", 2) {
                if parse_c_atoi_bytes(CStr::from_ptr(items[1].cast()).to_bytes()) == 0 {
                    message(M_COMPOUNDRULES, fname, lnum, items[1]);
                }
            } else if rule(c"COMPOUNDRULE", 2) {
                // A lone number is the old rule count; anything else is a rule.
                let item1 = CStr::from_ptr(items[1].cast()).to_bytes();
                if !flags.is_null() || !item1.iter().all(u8::is_ascii_digit) {
                    let prev = if flags.is_null() {
                        &[][..]
                    } else {
                        CStr::from_ptr(flags.cast()).to_bytes()
                    };
                    let cap = item1.len() + 1 + if flags.is_null() { 0 } else { prev.len() + 1 };
                    let p = wordtree::room(spin, cap, false);
                    let out = core::slice::from_raw_parts_mut(p, cap);
                    if flags.is_null() {
                        join_cstr_parts(out, &[item1]);
                    } else {
                        join_cstr_parts(out, &[prev, b"/", item1]);
                    }
                    flags = p;
                }
            } else if rule(c"COMPOUNDWORDMAX", 2) && compmax == 0 {
                compmax = parse_c_atoi_bytes(CStr::from_ptr(items[1].cast()).to_bytes());
                if compmax == 0 {
                    message(M_COMPOUNDWORDMAX, fname, lnum, items[1]);
                }
            } else if rule(c"COMPOUNDMIN", 2) && compminlen == 0 {
                compminlen = parse_c_atoi_bytes(CStr::from_ptr(items[1].cast()).to_bytes());
                if compminlen == 0 {
                    message(M_COMPOUNDMIN, fname, lnum, items[1]);
                }
            } else if rule(c"COMPOUNDSYLMAX", 2) && compsylmax == 0 {
                compsylmax = parse_c_atoi_bytes(CStr::from_ptr(items[1].cast()).to_bytes());
                if compsylmax == 0 {
                    message(M_COMPOUNDSYLMAX, fname, lnum, items[1]);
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
                    message(M_CHECKCOMPOUNDPATTERN, fname, lnum, items[1]);
                }
            } else if rule(c"CHECKCOMPOUNDPATTERN", 3) {
                // Only add the pair when it is not there yet.
                let gap: *mut GArray = at(spin, OFF_SI_COMPPAT);
                let mut i = 0i32;
                while i < (*gap).len - 1 {
                    let data = (*gap).data.cast::<*mut u8>();
                    if CStr::from_ptr((*data.add(i as usize)).cast()).to_bytes()
                        == CStr::from_ptr(items[1].cast()).to_bytes()
                        && CStr::from_ptr((*data.add(i as usize + 1)).cast()).to_bytes()
                            == CStr::from_ptr(items[2].cast()).to_bytes()
                    {
                        break;
                    }
                    i += 2;
                }
                if i >= (*gap).len {
                    garray::ga_grow(gap, 2);
                    for item in [items[1], items[2]] {
                        let data = (*gap).data.cast::<*mut u8>();
                        *data.add((*gap).len as usize) = save(spin, item);
                        (*gap).len += 1;
                    }
                }
            } else if rule(c"SYLLABLE", 2) && syllable.is_null() {
                syllable = save(spin, items[1]);
            } else if rule(c"NOBREAK", 1) {
                *at::<u8>(spin, OFF_SI_NOBREAK) = 1;
            } else if rule(c"NOSPLITSUGS", 1) {
                *at::<i32>(spin, OFF_SI_NOSPLITSUGS) = 1;
            } else if rule(c"NOCOMPOUNDSUGS", 1) {
                *at::<i32>(spin, OFF_SI_NOCOMPOUNDSUGS) = 1;
            } else if rule(c"NOSUGFILE", 1) {
                *at::<i32>(spin, OFF_SI_NOSUGFILE) = 1;
            } else if rule(c"PFXPOSTPONE", 1) {
                (*aff).pfxpostpone = 1;
            } else if rule(c"IGNOREEXTRA", 1) {
                (*aff).ignoreextra = true;
            } else if is_affix && aff_todo == 0 && itemcnt >= 4 {
                let mut lasti = 4usize;
                let tp = if is_prefix {
                    ptr::addr_of_mut!((*aff).pref)
                } else {
                    ptr::addr_of_mut!((*aff).suff)
                };
                let mut key = [0u8; AH_KEY_LEN];
                let name_len = strlen(items[1]);
                ptr::copy_nonoverlapping(items[1], key.as_mut_ptr(), name_len.min(AH_KEY_LEN - 1));
                let combine = i32::from(*items[2] == b'Y');
                let hi = hash_find(tp, key.as_ptr(), &raw const hash_removed);
                if !empty(hi) {
                    cur = (*hi).key.cast_mut().cast();
                    if (*cur).combine != combine {
                        message(M_COMBINING, fname, lnum, items[1]);
                    }
                    if (*cur).follows == 0 {
                        message(M_DUPLICATE_AFFIX, fname, lnum, items[1]);
                    }
                } else {
                    cur = wordtree::room(spin, mem::size_of::<AffHeader>(), true).cast();
                    (*cur).flag = flag_of(items[1]);
                    if (*cur).flag == 0 || name_len >= AH_KEY_LEN {
                        break;
                    }
                    let flag = (*cur).flag;
                    if flag == (*aff).bad
                        || flag == (*aff).rare
                        || flag == (*aff).keepcase
                        || flag == (*aff).needaffix
                        || flag == (*aff).circumfix
                        || flag == (*aff).nosuggest
                        || flag == (*aff).needcomp
                        || flag == (*aff).comproot
                    {
                        message(M_AFFIX_ALSO_USED, fname, lnum, items[1]);
                    }
                    ptr::copy_nonoverlapping(items[1], (*cur).key.as_mut_ptr(), name_len + 1);
                    hashtab::reovim_hash_add(tp, (*cur).key.as_mut_ptr());
                    (*cur).combine = combine;
                }

                // An "S" after the count means another block for this affix follows.
                if itemcnt > lasti && eq(items[lasti], c"S") {
                    lasti += 1;
                    (*cur).follows = 1;
                } else {
                    (*cur).follows = 0;
                }
                if itemcnt > lasti && !(*aff).ignoreextra && *items[lasti] != b'#' {
                    message(M_TRAILING, fname, lnum, items[lasti]);
                }
                if !eq(items[2], c"Y") && !eq(items[2], c"N") {
                    message(M_Y_OR_N, fname, lnum, items[2]);
                }
                if is_prefix && (*aff).pfxpostpone != 0 {
                    if (*cur).new_id == 0 {
                        renumber(spin);
                        *newprefid += 1;
                        (*cur).new_id = *newprefid;
                        did_postpone_prefix = false;
                    } else {
                        did_postpone_prefix = true;
                    }
                }
                aff_todo = parse_c_atoi_bytes(CStr::from_ptr(items[3].cast()).to_bytes());
            } else if is_affix
                && aff_todo > 0
                && CStr::from_ptr((*cur).key.as_ptr().cast()).to_bytes()
                    == CStr::from_ptr(items[1].cast()).to_bytes()
                && itemcnt >= 5
            {
                let lasti = 5usize;
                // A "-" as the last item is allowed for Myspell compatibility.
                if itemcnt > lasti
                    && *items[lasti] != b'#'
                    && (!eq(items[lasti], c"-") || itemcnt != lasti + 1)
                {
                    message(M_TRAILING, fname, lnum, items[lasti]);
                }
                aff_todo -= 1;
                let e: *mut AffEntry =
                    wordtree::room(spin, mem::size_of::<AffEntry>(), true).cast();
                if !eq(items[2], c"0") {
                    (*e).chop = save(spin, items[2]);
                }
                if !eq(items[3], c"0") {
                    (*e).add = save(spin, items[3]);
                    // Flags after a slash belong to the affix itself.
                    let add_bytes = core::ffi::CStr::from_ptr((*e).add.cast()).to_bytes();
                    if let Some(slash) = find_affix_flags_slash(add_bytes) {
                        let flag_ptr = (*e).add.add(slash);
                        *flag_ptr = 0;
                        (*e).flags = flag_ptr.add(1);
                        process_flags(aff, e);
                    } else {
                        (*e).flags = ptr::null_mut();
                    }
                }

                // With "ascii" an affix that has non-ASCII text is not used.
                if !ascii || !(non_ascii((*e).chop) || non_ascii((*e).add)) {
                    (*e).next = (*cur).first;
                    (*cur).first = e;

                    let mut buf = [0u8; MAXLINELEN];
                    if !eq(items[4], c".") {
                        (*e).cond = save(spin, items[4]);
                        format_affix_condition(
                            &mut buf,
                            is_prefix,
                            CStr::from_ptr(items[4].cast()).to_bytes(),
                        );
                        (*e).prog = regcomp(buf.as_ptr(), true);
                        if (*e).prog.is_null() {
                            message(M_BROKEN_CONDITION, fname, lnum, items[4]);
                        }
                    }

                    // A prefix without chop string, or with a chop string that only changes case,
                    // is stored in the prefix tree and applied when the word is checked.
                    if is_prefix && (*aff).pfxpostpone != 0 && (*e).flags.is_null() {
                        let mut upper = false;
                        if !(*e).chop.is_null()
                            && !(*e).add.is_null()
                            && *(*e).chop.add(utfc_ptr2len((*e).chop) as usize) == 0
                        {
                            let c = utf8::reovim_utf_ptr2char((*e).chop);
                            let c_up = characters::capital(c);
                            if c_up != c
                                && ((*e).cond.is_null()
                                    || utf8::reovim_utf_ptr2char((*e).cond) == c)
                            {
                                let mut p = (*e).add.add(strlen((*e).add));
                                p = p.sub(utf_head_off((*e).add, p.sub(1)) as usize + 1);
                                if utf8::reovim_utf_ptr2char(p) == c_up {
                                    upper = true;
                                    (*e).chop = ptr::null_mut();
                                    *p = 0;
                                    if !(*e).cond.is_null() {
                                        characters::reovim_spell_onecap(
                                            items[4],
                                            buf.as_mut_ptr(),
                                            true,
                                        );
                                        (*e).cond = save(spin, buf.as_ptr());
                                        if !(*e).cond.is_null() {
                                            let cond = (*e).cond;
                                            format_affix_condition(
                                                &mut buf,
                                                true,
                                                CStr::from_ptr(cond.cast()).to_bytes(),
                                            );
                                            regfree((*e).prog);
                                            (*e).prog = regcomp(buf.as_ptr(), false);
                                        }
                                    }
                                }
                            }
                        }

                        if (*e).chop.is_null() {
                            // Find a previously used condition.
                            let gap: *mut GArray = at(spin, OFF_SI_PREFCOND);
                            let mut idx = (*gap).len - 1;
                            while idx >= 0 {
                                let p = *(*gap).data.cast::<*mut u8>().add(idx as usize);
                                let left =
                                    (!p.is_null()).then(|| CStr::from_ptr(p.cast()).to_bytes());
                                let right = (!(*e).cond.is_null())
                                    .then(|| CStr::from_ptr((*e).cond.cast()).to_bytes());
                                if opt_cstr_bytes_eq(left, right) {
                                    break;
                                }
                                idx -= 1;
                            }
                            if idx < 0 {
                                idx = (*gap).len;
                                let pp: *mut *mut u8 =
                                    garray::ga_append_via_ptr(gap, mem::size_of::<*mut u8>())
                                        .cast();
                                *pp = if (*e).cond.is_null() {
                                    ptr::null_mut()
                                } else {
                                    save(spin, (*e).cond)
                                };
                            }

                            // Add the prefix to the prefix tree.
                            let p = if (*e).add.is_null() {
                                c"".as_ptr().cast()
                            } else {
                                (*e).add.cast_const()
                            };
                            let mut n = PFX_FLAGS;
                            if (*cur).combine == 0 {
                                n |= WFP_NC;
                            }
                            if upper {
                                n |= WFP_UP;
                            }
                            if (*e).comppermit != 0 {
                                n |= WFP_COMPPERMIT;
                            }
                            if (*e).compforbid != 0 {
                                n |= WFP_COMPFORBID;
                            }
                            wordtree::add_word(
                                spin,
                                p,
                                *at::<*mut wordtree::Node>(spin, OFF_SI_PREFROOT),
                                n,
                                idx,
                                (*cur).new_id,
                            );
                            did_postpone_prefix = true;
                        }

                        // Did not actually use ah_newID, backup si_newprefID.
                        if aff_todo == 0 && !did_postpone_prefix {
                            *newprefid -= 1;
                            (*cur).new_id = 0;
                        }
                    }
                }
            } else if rule(c"FOL", 2) && !fol {
                fol = true;
            } else if rule(c"LOW", 2) && !low {
                low = true;
            } else if rule(c"UPP", 2) && !upp {
                upp = true;
            } else if rule(c"REP", 2) || rule(c"REPSAL", 2) {
                if !(*items[1]).is_ascii_digit() {
                    message(M_REP_COUNT, fname, lnum, ptr::null());
                }
            } else if (eq(items[0], c"REP") || eq(items[0], c"REPSAL")) && itemcnt >= 3 {
                let is_sal = *items[0].add(3) == b'S';
                if itemcnt > 3 && *items[3] != b'#' {
                    message(M_TRAILING, fname, lnum, items[3]);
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
                    add_fromto(spin, if is_sal { repsal } else { rep }, items[1], items[2]);
                }
            } else if rule(c"MAP", 2) {
                if !found_map {
                    // The first line is the count.
                    found_map = true;
                    if !(*items[1]).is_ascii_digit() {
                        message(M_MAP_COUNT, fname, lnum, ptr::null());
                    }
                } else if do_mapline {
                    // A character may appear in only one MAP item.
                    let existing = if (*map).len > 0 {
                        CStr::from_ptr((*map).data.cast()).to_bytes()
                    } else {
                        &[]
                    };
                    let line_bytes = CStr::from_ptr(items[1].cast()).to_bytes();
                    if map_line_has_duplicate_char(existing, line_bytes) {
                        message(M_MAP_DUPLICATE, fname, lnum, ptr::null());
                    }
                    garray::ga_concat(map, items[1]);
                    garray::ga_append(map, b'/');
                }
            } else if rule(c"SAL", 3) {
                if do_sal {
                    if eq(items[1], c"followup") {
                        *at::<i32>(spin, OFF_SI_FOLLOWUP) =
                            i32::from(is_sal_truthy(CStr::from_ptr(items[2].cast()).to_bytes()));
                    } else if eq(items[1], c"collapse_result") {
                        *at::<i32>(spin, OFF_SI_COLLAPSE) =
                            i32::from(is_sal_truthy(CStr::from_ptr(items[2].cast()).to_bytes()));
                    } else if eq(items[1], c"remove_accents") {
                        *at::<i32>(spin, OFF_SI_REM_ACCENTS) =
                            i32::from(is_sal_truthy(CStr::from_ptr(items[2].cast()).to_bytes()));
                    } else {
                        let to = if eq(items[2], c"_") {
                            c"".as_ptr().cast()
                        } else {
                            items[2].cast_const()
                        };
                        add_fromto(spin, sal, items[1], to);
                    }
                }
            } else if rule(c"SOFOFROM", 2) && sofofrom.is_null() {
                sofofrom = save(spin, items[1]);
            } else if rule(c"SOFOTO", 2) && sofoto.is_null() {
                sofoto = save(spin, items[1]);
            } else if eq(items[0], c"COMMON") {
                let common: *mut HashTable = at(spin, OFF_SI_COMMONWORDS);
                for item in &items[1..itemcnt] {
                    if empty(hash_find(common, *item, &raw const hash_removed)) {
                        let size = strlen(*item) + 1;
                        let p: *mut u8 = allocation::reovim_xmalloc(size).cast();
                        ptr::copy_nonoverlapping(*item, p, size);
                        hashtab::reovim_hash_add(common, p);
                    }
                }
            } else {
                message(M_UNRECOGNIZED, fname, lnum, items[0]);
            }
        }

        if fol || low || upp {
            let clear: *mut i32 = at(spin, OFF_SI_CLEAR_CHARTAB);
            if *clear != 0 {
                characters::reovim_spell_table_init();
                *clear = 0;
            }
        }

        // Use the compound specifications of the .aff file for the spell info.
        if compmax != 0 {
            let slot: *mut i32 = at(spin, OFF_SI_COMPMAX);
            check_number(*slot, compmax, c"COMPOUNDWORDMAX");
            *slot = compmax;
        }
        if compminlen != 0 {
            let slot: *mut i32 = at(spin, OFF_SI_COMPMINLEN);
            check_number(*slot, compminlen, c"COMPOUNDMIN");
            *slot = compminlen;
        }
        if compsylmax != 0 {
            if syllable.is_null() {
                message(M_SYLMAX_WITHOUT_SYLLABLE, ptr::null(), 0, ptr::null());
            }
            let slot: *mut i32 = at(spin, OFF_SI_COMPSYLMAX);
            check_number(*slot, compsylmax, c"COMPOUNDSYLMAX");
            *slot = compsylmax;
        }
        if compoptions != 0 {
            let slot: *mut i32 = at(spin, OFF_SI_COMPOPTIONS);
            check_number(*slot, compoptions, c"COMPOUND options");
            *slot |= compoptions;
        }
        if !flags.is_null() {
            compflags(spin, aff, flags);
        }

        // Check that we didn't use too many renumbered flags.
        let newcompid = *at::<i32>(spin, OFF_SI_NEWCOMPID);
        if newcompid < *newprefid {
            let kind = if newcompid == 127 || newcompid == 255 {
                M_TOO_MANY_PREFIXES
            } else if *newprefid == 0 || *newprefid == 127 {
                M_TOO_MANY_COMPOUND
            } else {
                M_TOO_MANY_BOTH
            };
            message(kind, ptr::null(), 0, ptr::null());
        }

        if !syllable.is_null() {
            let slot: *mut *mut u8 = at(spin, OFF_SI_SYLLABLE);
            check_string(*slot, syllable, c"SYLLABLE");
            *slot = syllable;
        }
        if !sofofrom.is_null() || !sofoto.is_null() {
            if sofofrom.is_null() || sofoto.is_null() {
                let which = if sofofrom.is_null() { c"FROM" } else { c"TO" };
                message(M_MISSING_SOFO, fname, 0, which.as_ptr().cast());
            } else if (*sal).len > 0 {
                message(M_SAL_AND_SOFO, fname, 0, ptr::null());
            } else {
                let from: *mut *mut u8 = at(spin, OFF_SI_SOFOFR);
                let to: *mut *mut u8 = at(spin, OFF_SI_SOFOTO);
                check_string(*from, sofofrom, c"SOFOFROM");
                check_string(*to, sofoto, c"SOFOTO");
                *from = sofofrom;
                *to = sofoto;
            }
        }
        if !midword.is_null() {
            let slot: *mut *mut u8 = at(spin, OFF_SI_MIDWORD);
            check_string(*slot, midword, c"MIDWORD");
            *slot = midword;
        }

        allocation::reovim_xfree(pc.cast());
        fclose(fd);
        aff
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

        let mut joined = [0u8; 32];
        let n = super::join_cstr_parts(&mut joined, &[b"prev", b"/", b"next"]);
        assert_eq!(n, 9);
        assert_eq!(&joined[..10], b"prev/next\0");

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
}
