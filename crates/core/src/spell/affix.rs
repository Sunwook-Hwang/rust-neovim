//! Affix (.aff) file reader for building spell files.
//! Records live in Native-visible blocks owned by `spellinfo_T`; nothing is cached across calls.
use super::wordtree::{self, WordTreeHost, at};
use crate::{
    allocation,
    garray::GArray,
    hashtab::{self, HashItem, HashTable},
};
use core::{
    ffi::{CStr, c_void},
    mem, ptr,
};

pub(super) const MAXLINELEN: usize = 500;
const MAXITEMCNT: usize = 30;
pub(super) const MAXWLEN: usize = 254;
pub(super) const AH_KEY_LEN: usize = 17;
const ZERO_FLAG: i32 = 65009;
const AFT_CHAR: i32 = 0;
const AFT_LONG: i32 = 1;
const AFT_CAPLONG: i32 = 2;
pub(super) const AFT_NUM: i32 = 3;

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
    pub(super) enc: *mut u8,
    pub(super) flagtype: i32,
    pub(super) rare: u32,
    pub(super) keepcase: u32,
    pub(super) bad: u32,
    pub(super) needaffix: u32,
    pub(super) circumfix: u32,
    pub(super) needcomp: u32,
    pub(super) comproot: u32,
    pub(super) compforbid: u32,
    pub(super) comppermit: u32,
    pub(super) nosuggest: u32,
    pub(super) pfxpostpone: i32,
    pub(super) ignoreextra: bool,
    pub(super) pref: HashTable,
    pub(super) suff: HashTable,
    pub(super) comp: HashTable,
}
#[repr(C)]
pub struct AffEntry {
    pub(super) next: *mut AffEntry,
    pub(super) chop: *mut u8,
    pub(super) add: *mut u8,
    pub(super) flags: *mut u8,
    pub(super) cond: *mut u8,
    pub(super) prog: *mut c_void,
    pub(super) compforbid: u8,
    pub(super) comppermit: u8,
}
#[repr(C)]
pub struct AffHeader {
    pub(super) key: [u8; AH_KEY_LEN],
    pub(super) flag: u32,
    pub(super) new_id: i32,
    pub(super) combine: i32,
    pub(super) follows: i32,
    pub(super) first: *mut AffEntry,
}
#[repr(C)]
pub struct CompItem {
    pub(super) key: [u8; AH_KEY_LEN],
    pub(super) flag: u32,
    pub(super) new_id: i32,
}
#[repr(C)]
pub struct FromTo {
    pub(super) from: *mut u8,
    pub(super) to: *mut u8,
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

#[repr(C)]
pub struct AffixHost {
    pub tree: *const WordTreeHost,
    pub reading: unsafe extern "C-unwind" fn(*mut c_void, *const u8),
    pub conv_active: unsafe extern "C" fn(*mut c_void) -> bool,
    pub convert: unsafe extern "C" fn(*mut c_void, *mut u8) -> *mut u8,
    pub conv_setup_failed: unsafe extern "C" fn(*mut c_void, *mut u8) -> bool,
    pub conv_fail: unsafe extern "C" fn(*mut c_void),
    pub pfx_flags: i32,
    pub wfp_nc: i32,
    pub wfp_up: i32,
    pub wfp_comppermit: i32,
    pub wfp_compforbid: i32,
    pub comp_checkdup: i32,
    pub comp_checkrep: i32,
    pub comp_checkcase: i32,
    pub comp_checktriple: i32,
    pub ascii: usize,
    pub info: usize,
    pub rep: usize,
    pub repsal: usize,
    pub sal: usize,
    pub map: usize,
    pub comppat: usize,
    pub nobreak: usize,
    pub nosplitsugs: usize,
    pub nocompoundsugs: usize,
    pub nosugfile: usize,
    pub newprefid: usize,
    pub newcompid: usize,
    pub prefcond: usize,
    pub prefroot: usize,
    pub followup: usize,
    pub collapse: usize,
    pub rem_accents: usize,
    pub commonwords: usize,
    pub clear_chartab: usize,
    pub compmax: usize,
    pub compminlen: usize,
    pub compsylmax: usize,
    pub compoptions: usize,
    pub compflags: usize,
    pub syllable: usize,
    pub sofofr: usize,
    pub sofoto: usize,
    pub midword: usize,
}
unsafe extern "C" {
    fn strcmp(a: *const u8, b: *const u8) -> i32;
    fn atoi(s: *const u8) -> i32;
    fn isdigit(c: i32) -> i32;
}
pub(super) unsafe fn strlen(s: *const u8) -> usize {
    unsafe { core::ffi::CStr::from_ptr(s.cast()).count_bytes() }
}
pub(super) unsafe fn getdigits_int(pp: *mut *mut u8) -> i32 {
    unsafe {
        let mut p = *pp;
        let neg = *p == b'-';
        if neg {
            p = p.add(1);
        }
        let mut val: i64 = 0;
        while (*p).is_ascii_digit() {
            val = val.wrapping_mul(10).wrapping_add(i64::from(*p - b'0'));
            p = p.add(1);
        }
        *pp = p;
        if neg { -(val as i32) } else { val as i32 }
    }
}
unsafe fn char_adv(pp: *mut *mut u8) -> i32 {
    unsafe {
        let (len, ch) = crate::utf8::decode_with_length(*pp);
        *pp = (*pp).add(len);
        ch
    }
}
pub(super) unsafe fn hash_find(
    ht: *const HashTable,
    key: *const u8,
    removed: *const u8,
) -> *mut HashItem {
    unsafe { crate::hashtab::reovim_hash_find((*ht).array, (*ht).mask, key, removed) }
}
unsafe fn dict(h: &AffixHost) -> &super::dictionary::DictionaryHost {
    unsafe { &*(*(*(*h.tree).read).language).dictionary }
}
unsafe fn chars(h: &AffixHost) -> &super::characters::CharacterHost {
    unsafe { &*dict(h).characters }
}
unsafe fn regcomp(h: &AffixHost, expr: *const u8, strict: bool) -> *mut c_void {
    unsafe {
        let flags = 1 + 2 + if strict { 4 } else { 0 };
        crate::regex::reovim_vim_regcomp(expr, flags, (*dict(h).regex).regex).cast()
    }
}
unsafe fn regfree(h: &AffixHost, prog: *mut c_void) {
    unsafe {
        crate::regex::boundaries::reovim_regex_free_program(prog.cast(), dict(h).regex);
    }
}
unsafe fn message(h: &AffixHost, kind: i32, fname: *const u8, lnum: i32, text: *const u8) {
    use crate::message::{FormatArg, semsg_fmt, smsg_bytes, smsg_fmt};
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
                let enc = *chars(h).encoding;
                smsg_fmt(
                    0,
                    c"Conversion in %s not supported: from %s to %s"
                        .as_ptr()
                        .cast(),
                    &[s(fname), s(text), s(enc)],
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
pub(super) unsafe fn eq(s: *const u8, name: &CStr) -> bool {
    unsafe { strcmp(s, name.as_ptr().cast()) == 0 }
}
unsafe fn cat(dst: *mut u8, src: *const u8) {
    unsafe { ptr::copy_nonoverlapping(src, dst.add(strlen(dst)), strlen(src) + 1) }
}
pub(super) unsafe fn save(t: &WordTreeHost, spin: *mut c_void, s: *const u8) -> *mut u8 {
    unsafe {
        let size = strlen(s) + 1;
        let p = wordtree::room(t, spin, size, false);
        ptr::copy_nonoverlapping(s, p, size);
        p
    }
}
pub(super) unsafe fn empty(t: &WordTreeHost, hi: *const HashItem) -> bool {
    unsafe { (*hi).key.is_null() || (*hi).key == t.removed }
}
pub(super) unsafe fn non_ascii(s: *const u8) -> bool {
    unsafe {
        if !s.is_null() {
            let mut p = s;
            while *p != 0 {
                if *p >= 128 {
                    return true;
                }
                p = p.add(1);
            }
        }
        false
    }
}
unsafe fn is_rule(items: *const *mut u8, itemcnt: i32, name: *const u8, mincount: i32) -> bool {
    unsafe {
        strcmp(*items, name) == 0
            && (itemcnt == mincount
                || (itemcnt > mincount && **items.add(mincount as usize) == b'#'))
    }
}
unsafe fn info_item(s: *const u8) -> bool {
    unsafe {
        eq(s, c"NAME")
            || eq(s, c"HOME")
            || eq(s, c"VERSION")
            || eq(s, c"AUTHOR")
            || eq(s, c"EMAIL")
            || eq(s, c"COPYRIGHT")
    }
}
unsafe fn str_equal(s1: *const u8, s2: *const u8) -> bool {
    unsafe {
        if s1.is_null() || s2.is_null() {
            return s1 == s2;
        }
        strcmp(s1, s2) == 0
    }
}
unsafe fn sal_bool(s: *const u8) -> bool {
    unsafe { eq(s, c"1") || eq(s, c"true") }
}
pub(super) unsafe fn get_item(_h: &AffixHost, flagtype: i32, pp: *mut *mut u8) -> u32 {
    unsafe {
        let mut res;
        if flagtype == AFT_NUM {
            if !(**pp).is_ascii_digit() {
                *pp = (*pp).add(1);
                return 0;
            }
            res = getdigits_int(pp);
            if res == 0 {
                res = ZERO_FLAG;
            }
        } else {
            res = char_adv(pp);
            if flagtype == AFT_LONG
                || (flagtype == AFT_CAPLONG && (i32::from(b'A')..=i32::from(b'Z')).contains(&res))
            {
                if **pp == 0 {
                    return 0;
                }
                res = char_adv(pp).wrapping_add(res.wrapping_shl(16));
            }
        }
        res as u32
    }
}
unsafe fn item_flag(
    h: &AffixHost,
    flagtype: i32,
    item: *mut u8,
    fname: *const u8,
    lnum: i32,
) -> u32 {
    unsafe {
        let mut p = item;
        let res = get_item(h, flagtype, &mut p);
        if res == 0 {
            let kind = if flagtype == AFT_NUM {
                M_FLAG_NOT_NUMBER
            } else {
                M_ILLEGAL_FLAG
            };
            message(h, kind, fname, lnum, item);
        }
        if *p != 0 {
            message(h, M_NAME_TOO_LONG, fname, lnum, item);
            return 0;
        }
        res
    }
}
pub(super) unsafe fn in_list(_h: &AffixHost, flagtype: i32, afflist: *mut u8, flag: u32) -> bool {
    unsafe {
        match flagtype {
            AFT_CHAR => {
                return !crate::text_unicode::reovim_text_strchr(afflist, flag as i32).is_null();
            }
            AFT_CAPLONG | AFT_LONG => {
                let mut p = afflist;
                while *p != 0 {
                    let mut n = char_adv(&mut p) as u32;
                    if (flagtype == AFT_LONG || (u32::from(b'A')..=u32::from(b'Z')).contains(&n))
                        && *p != 0
                    {
                        n = (char_adv(&mut p) as u32).wrapping_add(n.wrapping_shl(16));
                    }
                    if n == flag {
                        return true;
                    }
                }
            }
            AFT_NUM => {
                let mut p = afflist;
                while *p != 0 {
                    let mut n = getdigits_int(&mut p) as u32;
                    if n == 0 {
                        n = ZERO_FLAG as u32;
                    }
                    if n == flag {
                        return true;
                    }
                    if *p != 0 {
                        p = p.add(1);
                    }
                }
            }
            _ => {}
        }
        false
    }
}
unsafe fn process_flags(h: &AffixHost, affile: *mut AffFile, entry: *mut AffEntry) {
    unsafe {
        if !(*entry).flags.is_null() && ((*affile).compforbid != 0 || (*affile).comppermit != 0) {
            let mut p = (*entry).flags;
            while *p != 0 {
                let prevp = p;
                let flag = get_item(h, (*affile).flagtype, &mut p);
                if flag == (*affile).comppermit || flag == (*affile).compforbid {
                    ptr::copy(p, prevp, strlen(p) + 1);
                    p = prevp;
                    if flag == (*affile).comppermit {
                        (*entry).comppermit = 1;
                    } else {
                        (*entry).compforbid = 1;
                    }
                }
                if (*affile).flagtype == AFT_NUM && *p == b',' {
                    p = p.add(1);
                }
            }
            if *(*entry).flags == 0 {
                (*entry).flags = ptr::null_mut();
            }
        }
    }
}
unsafe fn renumber(h: &AffixHost, spin: *mut c_void) {
    unsafe {
        let pref: *mut i32 = at(spin, h.newprefid);
        let comp: *mut i32 = at(spin, h.newcompid);
        if *pref == *comp && *comp < 128 {
            *pref = 127;
            *comp = 255;
        }
    }
}
unsafe fn compflags(h: &AffixHost, spin: *mut c_void, aff: *mut AffFile, flags: *mut u8) {
    unsafe {
        let t = &*h.tree;
        let slot: *mut *mut u8 = at(spin, h.compflags);
        let mut len = strlen(flags) + 1;
        if !(*slot).is_null() {
            len += strlen(*slot) + 1;
        }
        let out = wordtree::room(t, spin, len, false);
        if !(*slot).is_null() {
            ptr::copy_nonoverlapping(*slot, out, strlen(*slot) + 1);
            cat(out, c"/".as_ptr().cast());
        }
        *slot = out;
        let mut tp = out.add(strlen(out));
        let mut p = flags;
        while *p != 0 {
            if !crate::text_unicode::reovim_text_strchr(c"/?*+[]".as_ptr().cast(), i32::from(*p))
                .is_null()
            {
                *tp = *p;
                tp = tp.add(1);
                p = p.add(1);
            } else {
                let prevp = p;
                let flag = get_item(h, (*aff).flagtype, &mut p);
                if flag != 0 {
                    // The Native key buffer has AH_KEY_LEN bytes; a longer flag text overflows it
                    // there. Keep the copy inside the buffer.
                    let mut key = [0u8; AH_KEY_LEN];
                    let n = (p.offset_from(prevp) as usize).min(AH_KEY_LEN - 1);
                    ptr::copy_nonoverlapping(prevp, key.as_mut_ptr(), n);
                    let hi = hash_find(&(*aff).comp, key.as_ptr(), (*h.tree).removed);
                    let id;
                    if !empty(t, hi) {
                        id = (*(*hi).key.cast::<CompItem>()).new_id;
                    } else {
                        let ci: *mut CompItem =
                            wordtree::room(t, spin, mem::size_of::<CompItem>(), true).cast();
                        (*ci).key = key;
                        (*ci).flag = flag;
                        let comp: *mut i32 = at(spin, h.newcompid);
                        let mut next;
                        loop {
                            renumber(h, spin);
                            next = *comp;
                            *comp -= 1;
                            if crate::text_unicode::reovim_text_strchr(
                                c"/?*+[]\\-^".as_ptr().cast(),
                                next,
                            )
                            .is_null()
                            {
                                break;
                            }
                        }
                        id = next;
                        (*ci).new_id = id;
                        crate::hashtab::reovim_hash_add(
                            &mut (*aff).comp,
                            (*ci).key.as_mut_ptr(),
                            dict(h).hashes,
                        );
                    }
                    *tp = id as u8;
                    tp = tp.add(1);
                }
                if (*aff).flagtype == AFT_NUM && *p == b',' {
                    p = p.add(1);
                }
            }
        }
        *tp = 0;
    }
}
unsafe fn add_fromto(
    h: &AffixHost,
    spin: *mut c_void,
    gap: *mut GArray,
    from: *const u8,
    to: *const u8,
) {
    unsafe {
        let t = &*h.tree;
        let mut word = [0u8; MAXWLEN];
        let ftp: *mut FromTo =
            crate::garray::ga_append_via_ptr(gap, mem::size_of::<FromTo>()).cast();
        let c = chars(h);
        super::characters::reovim_spell_casefold(
            *c.window,
            from,
            strlen(from) as i32,
            word.as_mut_ptr(),
            MAXWLEN as i32,
            dict(h).characters,
        );
        (*ftp).from = save(t, spin, word.as_ptr());
        super::characters::reovim_spell_casefold(
            *c.window,
            to,
            strlen(to) as i32,
            word.as_mut_ptr(),
            MAXWLEN as i32,
            dict(h).characters,
        );
        (*ftp).to = save(t, spin, word.as_ptr());
    }
}
unsafe fn check_number(h: &AffixHost, spinval: i32, affval: i32, name: &CStr) {
    unsafe {
        if spinval != 0 && spinval != affval {
            message(h, M_VALUE_DIFFERS, ptr::null(), 0, name.as_ptr().cast());
        }
    }
}
unsafe fn check_string(h: &AffixHost, spinval: *const u8, affval: *const u8, name: &CStr) {
    unsafe {
        if !spinval.is_null() && strcmp(spinval, affval) != 0 {
            message(h, M_VALUE_DIFFERS, ptr::null(), 0, name.as_ptr().cast());
        }
    }
}
/// `snprintf(buf, MAXLINELEN, "^%s" or "%s$", s)`.
unsafe fn condition(buf: &mut [u8; MAXLINELEN], prefix: bool, s: *const u8) {
    unsafe {
        let len = strlen(s);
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
        for i in 0..len {
            put(*s.add(i));
        }
        if !prefix {
            put(b'$');
        }
        buf[n] = 0;
    }
}
unsafe fn underscores(_t: &WordTreeHost, s: *mut u8) {
    unsafe {
        let mut p = s;
        while *p != 0 {
            if *p == b'_' {
                *p = b' ';
            }
            p = p.add(crate::grapheme::utfc_ptr2len(p) as usize);
        }
    }
}
pub(super) unsafe fn free_aff(h: &AffixHost, aff: *mut AffFile) {
    unsafe {
        let t = &*h.tree;
        allocation::reovim_xfree(
            (*aff).enc.cast(),
            (*(*(*t.read).language).dictionary).allocation,
        );
        for ht in [
            ptr::addr_of_mut!((*aff).pref),
            ptr::addr_of_mut!((*aff).suff),
        ] {
            let mut todo = (*ht).used as i32;
            let mut hi = (*ht).array;
            while todo > 0 {
                if !empty(t, hi) {
                    todo -= 1;
                    let mut ae = (*(*hi).key.cast::<AffHeader>()).first;
                    while !ae.is_null() {
                        regfree(h, (*ae).prog);
                        ae = (*ae).next;
                    }
                }
                hi = hi.add(1);
            }
        }
        let hashes = dict(h).hashes;
        crate::hashtab::reovim_hash_clear(ptr::addr_of_mut!((*aff).pref), hashes);
        crate::hashtab::reovim_hash_clear(ptr::addr_of_mut!((*aff).suff), hashes);
        crate::hashtab::reovim_hash_clear(ptr::addr_of_mut!((*aff).comp), hashes);
    }
}
#[allow(clippy::too_many_lines, clippy::cognitive_complexity)]
pub(super) unsafe fn read(h: &AffixHost, spin: *mut c_void, fname: *const u8) -> *mut AffFile {
    unsafe {
        let t = &*h.tree;
        let allocator = (*(*(*t.read).language).dictionary).allocation;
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

        let fd = crate::filesystem::reovim_os_fopen(fname, c"r".as_ptr().cast());
        if fd.is_null() {
            message(h, M_NOTOPEN, fname, 0, ptr::null());
            return ptr::null_mut();
        }
        (h.reading)(spin, fname);

        // Only the first file's REP, REPSAL, SAL and MAP items are used.
        let rep: *mut GArray = at(spin, h.rep);
        let repsal: *mut GArray = at(spin, h.repsal);
        let sal: *mut GArray = at(spin, h.sal);
        let map: *mut GArray = at(spin, h.map);
        let do_rep = (*rep).len <= 0;
        let do_repsal = (*repsal).len <= 0;
        let do_sal = (*sal).len <= 0;
        let do_mapline = (*map).len <= 0;
        let ascii = *at::<i32>(spin, h.ascii) != 0;
        let newprefid: *mut i32 = at(spin, h.newprefid);

        let aff: *mut AffFile = wordtree::room(t, spin, mem::size_of::<AffFile>(), true).cast();
        hashtab::reovim_hash_init(ptr::addr_of_mut!((*aff).pref));
        hashtab::reovim_hash_init(ptr::addr_of_mut!((*aff).suff));
        hashtab::reovim_hash_init(ptr::addr_of_mut!((*aff).comp));

        while !crate::fileio::vim_fgets(rline.as_mut_ptr(), MAXLINELEN as i32, fd) && !*t.got_int {
            crate::input::os::reovim_line_breakcheck(crate::runtime::os_input_host());
            lnum += 1;
            if rline[0] == b'#' {
                continue;
            }
            allocation::reovim_xfree(pc.cast(), allocator);
            let line;
            if (h.conv_active)(spin) {
                pc = (h.convert)(spin, rline.as_mut_ptr());
                if pc.is_null() {
                    message(h, M_CONV_FAILURE, fname, lnum, rline.as_ptr());
                    continue;
                }
                line = pc;
            } else {
                pc = ptr::null_mut();
                line = rline.as_mut_ptr();
            }

            // Split the line into white-separated items; an info item keeps its inner spaces.
            let mut itemcnt = 0usize;
            let mut p = line;
            loop {
                while *p != 0 && *p <= b' ' {
                    p = p.add(1);
                }
                if *p == 0 || itemcnt == MAXITEMCNT {
                    break;
                }
                items[itemcnt] = p;
                itemcnt += 1;
                if itemcnt == 2 && info_item(items[0]) {
                    while *p >= b' ' || *p == b'\t' {
                        p = p.add(1);
                    }
                } else {
                    while *p > b' ' {
                        p = p.add(1);
                    }
                }
                if *p == 0 {
                    break;
                }
                *p = 0;
                p = p.add(1);
            }
            if itemcnt == 0 {
                continue;
            }
            let cnt = itemcnt as i32;
            let rule =
                |name: &CStr, min: i32| is_rule(items.as_ptr(), cnt, name.as_ptr().cast(), min);
            let flag_of = move |item: *mut u8| item_flag(h, (*aff).flagtype, item, fname, lnum);
            let is_affix = eq(items[0], c"PFX") || eq(items[0], c"SFX");
            let is_prefix = *items[0] == b'P';

            if rule(c"SET", 2) && (*aff).enc.is_null() {
                (*aff).enc = crate::value::mbyte::reovim_enc_canonize(items[1], chars(h).mbyte);
                if !ascii && (h.conv_setup_failed)(spin, (*aff).enc) {
                    message(h, M_CONV_UNSUPPORTED, fname, 0, (*aff).enc);
                }
                (h.conv_fail)(spin);
            } else if rule(c"FLAG", 2) && (*aff).flagtype == AFT_CHAR {
                if eq(items[1], c"long") {
                    (*aff).flagtype = AFT_LONG;
                } else if eq(items[1], c"num") {
                    (*aff).flagtype = AFT_NUM;
                } else if eq(items[1], c"caplong") {
                    (*aff).flagtype = AFT_CAPLONG;
                } else {
                    message(h, M_FLAG_VALUE, fname, lnum, items[1]);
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
                    message(h, M_FLAG_AFTER, fname, lnum, items[1]);
                }
            } else if info_item(items[0]) && itemcnt > 1 {
                let info: *mut *mut u8 = at(spin, h.info);
                let old = if (*info).is_null() { 0 } else { strlen(*info) };
                let p = wordtree::room(
                    t,
                    spin,
                    old + strlen(items[0]) + strlen(items[1]) + 3,
                    false,
                );
                if !(*info).is_null() {
                    ptr::copy_nonoverlapping(*info, p, old + 1);
                    cat(p, c"\n".as_ptr().cast());
                }
                cat(p, items[0]);
                cat(p, c" ".as_ptr().cast());
                cat(p, items[1]);
                *info = p;
            } else if rule(c"MIDWORD", 2) && midword.is_null() {
                midword = save(t, spin, items[1]);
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
                    message(h, M_FORBID_AFTER_PFX, fname, lnum, ptr::null());
                }
            } else if rule(c"COMPOUNDPERMITFLAG", 2) && (*aff).comppermit == 0 {
                (*aff).comppermit = flag_of(items[1]);
                if (*aff).pref.used > 0 {
                    message(h, M_PERMIT_AFTER_PFX, fname, lnum, ptr::null());
                }
            } else if rule(c"COMPOUNDFLAG", 2) && flags.is_null() {
                // Turn "COMPOUNDFLAG f" into the rule "f+".
                let p = wordtree::room(t, spin, strlen(items[1]) + 2, false);
                ptr::copy_nonoverlapping(items[1], p, strlen(items[1]) + 1);
                cat(p, c"+".as_ptr().cast());
                flags = p;
            } else if rule(c"COMPOUNDRULES", 2) {
                if atoi(items[1]) == 0 {
                    message(h, M_COMPOUNDRULES, fname, lnum, items[1]);
                }
            } else if rule(c"COMPOUNDRULE", 2) {
                // A lone number is the old rule count; anything else is a rule.
                let mut digits = items[1].cast_const();
                while (*digits).is_ascii_digit() {
                    digits = digits.add(1);
                }
                if !flags.is_null() || *digits != 0 {
                    let mut l = strlen(items[1]) + 1;
                    if !flags.is_null() {
                        l += strlen(flags) + 1;
                    }
                    let p = wordtree::room(t, spin, l, false);
                    if !flags.is_null() {
                        ptr::copy_nonoverlapping(flags, p, strlen(flags) + 1);
                        cat(p, c"/".as_ptr().cast());
                    }
                    cat(p, items[1]);
                    flags = p;
                }
            } else if rule(c"COMPOUNDWORDMAX", 2) && compmax == 0 {
                compmax = atoi(items[1]);
                if compmax == 0 {
                    message(h, M_COMPOUNDWORDMAX, fname, lnum, items[1]);
                }
            } else if rule(c"COMPOUNDMIN", 2) && compminlen == 0 {
                compminlen = atoi(items[1]);
                if compminlen == 0 {
                    message(h, M_COMPOUNDMIN, fname, lnum, items[1]);
                }
            } else if rule(c"COMPOUNDSYLMAX", 2) && compsylmax == 0 {
                compsylmax = atoi(items[1]);
                if compsylmax == 0 {
                    message(h, M_COMPOUNDSYLMAX, fname, lnum, items[1]);
                }
            } else if rule(c"CHECKCOMPOUNDDUP", 1) {
                compoptions |= h.comp_checkdup;
            } else if rule(c"CHECKCOMPOUNDREP", 1) {
                compoptions |= h.comp_checkrep;
            } else if rule(c"CHECKCOMPOUNDCASE", 1) {
                compoptions |= h.comp_checkcase;
            } else if rule(c"CHECKCOMPOUNDTRIPLE", 1) {
                compoptions |= h.comp_checktriple;
            } else if rule(c"CHECKCOMPOUNDPATTERN", 2) {
                if atoi(items[1]) == 0 {
                    message(h, M_CHECKCOMPOUNDPATTERN, fname, lnum, items[1]);
                }
            } else if rule(c"CHECKCOMPOUNDPATTERN", 3) {
                // Only add the pair when it is not there yet.
                let gap: *mut GArray = at(spin, h.comppat);
                let mut i = 0i32;
                while i < (*gap).len - 1 {
                    let data = (*gap).data.cast::<*mut u8>();
                    if strcmp(*data.add(i as usize), items[1]) == 0
                        && strcmp(*data.add(i as usize + 1), items[2]) == 0
                    {
                        break;
                    }
                    i += 2;
                }
                if i >= (*gap).len {
                    crate::garray::ga_grow(gap, 2);
                    for item in [items[1], items[2]] {
                        let data = (*gap).data.cast::<*mut u8>();
                        *data.add((*gap).len as usize) = save(t, spin, item);
                        (*gap).len += 1;
                    }
                }
            } else if rule(c"SYLLABLE", 2) && syllable.is_null() {
                syllable = save(t, spin, items[1]);
            } else if rule(c"NOBREAK", 1) {
                *at::<u8>(spin, h.nobreak) = 1;
            } else if rule(c"NOSPLITSUGS", 1) {
                *at::<i32>(spin, h.nosplitsugs) = 1;
            } else if rule(c"NOCOMPOUNDSUGS", 1) {
                *at::<i32>(spin, h.nocompoundsugs) = 1;
            } else if rule(c"NOSUGFILE", 1) {
                *at::<i32>(spin, h.nosugfile) = 1;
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
                // The same name may be used for a prefix and a suffix; each has its own table.
                let mut key = [0u8; AH_KEY_LEN];
                let name_len = strlen(items[1]);
                ptr::copy_nonoverlapping(items[1], key.as_mut_ptr(), name_len.min(AH_KEY_LEN - 1));
                let combine = i32::from(*items[2] == b'Y');
                let hi = hash_find(tp, key.as_ptr(), t.removed);
                if !empty(t, hi) {
                    cur = (*hi).key.cast_mut().cast();
                    if (*cur).combine != combine {
                        message(h, M_COMBINING, fname, lnum, items[1]);
                    }
                    if (*cur).follows == 0 {
                        message(h, M_DUPLICATE_AFFIX, fname, lnum, items[1]);
                    }
                } else {
                    cur = wordtree::room(t, spin, mem::size_of::<AffHeader>(), true).cast();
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
                        message(h, M_AFFIX_ALSO_USED, fname, lnum, items[1]);
                    }
                    ptr::copy_nonoverlapping(items[1], (*cur).key.as_mut_ptr(), name_len + 1);
                    crate::hashtab::reovim_hash_add(tp, (*cur).key.as_mut_ptr(), dict(h).hashes);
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
                    message(h, M_TRAILING, fname, lnum, items[lasti]);
                }
                if !eq(items[2], c"Y") && !eq(items[2], c"N") {
                    message(h, M_Y_OR_N, fname, lnum, items[2]);
                }
                if is_prefix && (*aff).pfxpostpone != 0 {
                    if (*cur).new_id == 0 {
                        // Use a new number in the .spl file later, to be able to handle multiple
                        // .aff files.
                        renumber(h, spin);
                        *newprefid += 1;
                        (*cur).new_id = *newprefid;
                        // Remember that no postponed prefix was added yet for this ID.
                        did_postpone_prefix = false;
                    } else {
                        did_postpone_prefix = true;
                    }
                }
                aff_todo = atoi(items[3]);
            } else if is_affix
                && aff_todo > 0
                && strcmp((*cur).key.as_ptr(), items[1]) == 0
                && itemcnt >= 5
            {
                let lasti = 5usize;
                // A "-" as the last item is allowed for Myspell compatibility.
                if itemcnt > lasti
                    && *items[lasti] != b'#'
                    && (!eq(items[lasti], c"-") || itemcnt != lasti + 1)
                {
                    message(h, M_TRAILING, fname, lnum, items[lasti]);
                }
                aff_todo -= 1;
                let e: *mut AffEntry =
                    wordtree::room(t, spin, mem::size_of::<AffEntry>(), true).cast();
                if !eq(items[2], c"0") {
                    (*e).chop = save(t, spin, items[2]);
                }
                if !eq(items[3], c"0") {
                    (*e).add = save(t, spin, items[3]);
                    // Flags after a slash belong to the affix itself.
                    (*e).flags = crate::text_unicode::reovim_text_strchr((*e).add, i32::from(b'/'));
                    if !(*e).flags.is_null() {
                        *(*e).flags = 0;
                        (*e).flags = (*e).flags.add(1);
                        process_flags(h, aff, e);
                    }
                }

                // With "ascii" an affix that has non-ASCII text is not used.
                if !ascii || !(non_ascii((*e).chop) || non_ascii((*e).add)) {
                    (*e).next = (*cur).first;
                    (*cur).first = e;

                    let mut buf = [0u8; MAXLINELEN];
                    if !eq(items[4], c".") {
                        (*e).cond = save(t, spin, items[4]);
                        condition(&mut buf, is_prefix, items[4]);
                        (*e).prog = regcomp(h, buf.as_ptr(), true);
                        if (*e).prog.is_null() {
                            message(h, M_BROKEN_CONDITION, fname, lnum, items[4]);
                        }
                    }

                    // A prefix without chop string, or with a chop string that only changes case,
                    // is stored in the prefix tree and applied when the word is checked.
                    if is_prefix && (*aff).pfxpostpone != 0 && (*e).flags.is_null() {
                        let mut upper = false;
                        if !(*e).chop.is_null()
                            && !(*e).add.is_null()
                            && *(*e)
                                .chop
                                .add(crate::grapheme::utfc_ptr2len((*e).chop) as usize)
                                == 0
                        {
                            let c = crate::utf8::reovim_utf_ptr2char((*e).chop);
                            let c_up = super::characters::capital(chars(h), c);
                            if c_up != c
                                && ((*e).cond.is_null()
                                    || crate::utf8::reovim_utf_ptr2char((*e).cond) == c)
                            {
                                let mut p = (*e).add.add(strlen((*e).add));
                                p = p.sub(
                                    crate::value::mbyte::reovim_utf_head_off(
                                        (*e).add,
                                        p.sub(1),
                                        chars(h).mbyte,
                                    ) as usize
                                        + 1,
                                );
                                if crate::utf8::reovim_utf_ptr2char(p) == c_up {
                                    upper = true;
                                    (*e).chop = ptr::null_mut();
                                    *p = 0;
                                    // The condition starts with the chopped lower-case character;
                                    // make it upper-case, that is what the word starts with then.
                                    if !(*e).cond.is_null() {
                                        super::characters::reovim_spell_onecap(
                                            items[4],
                                            buf.as_mut_ptr(),
                                            true,
                                            dict(h).characters,
                                        );
                                        (*e).cond = save(t, spin, buf.as_ptr());
                                        if !(*e).cond.is_null() {
                                            let cond = (*e).cond;
                                            condition(&mut buf, true, cond);
                                            regfree(h, (*e).prog);
                                            (*e).prog = regcomp(h, buf.as_ptr(), false);
                                        }
                                    }
                                }
                            }
                        }

                        if (*e).chop.is_null() {
                            // Find a previously used condition.
                            let gap: *mut GArray = at(spin, h.prefcond);
                            let mut idx = (*gap).len - 1;
                            while idx >= 0 {
                                let p = *(*gap).data.cast::<*mut u8>().add(idx as usize);
                                if str_equal(p, (*e).cond) {
                                    break;
                                }
                                idx -= 1;
                            }
                            if idx < 0 {
                                idx = (*gap).len;
                                let pp: *mut *mut u8 = crate::garray::ga_append_via_ptr(
                                    gap,
                                    mem::size_of::<*mut u8>(),
                                )
                                .cast();
                                *pp = if (*e).cond.is_null() {
                                    ptr::null_mut()
                                } else {
                                    save(t, spin, (*e).cond)
                                };
                            }

                            // Add the prefix to the prefix tree.
                            let p = if (*e).add.is_null() {
                                c"".as_ptr().cast()
                            } else {
                                (*e).add.cast_const()
                            };
                            let mut n = h.pfx_flags;
                            if (*cur).combine == 0 {
                                n |= h.wfp_nc;
                            }
                            if upper {
                                n |= h.wfp_up;
                            }
                            if (*e).comppermit != 0 {
                                n |= h.wfp_comppermit;
                            }
                            if (*e).compforbid != 0 {
                                n |= h.wfp_compforbid;
                            }
                            wordtree::add_word(
                                t,
                                spin,
                                p,
                                *at::<*mut wordtree::Node>(spin, h.prefroot),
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
                if isdigit(i32::from(*items[1])) == 0 {
                    message(h, M_REP_COUNT, fname, lnum, ptr::null());
                }
            } else if (eq(items[0], c"REP") || eq(items[0], c"REPSAL")) && itemcnt >= 3 {
                let is_sal = *items[0].add(3) == b'S';
                if itemcnt > 3 && *items[3] != b'#' {
                    message(h, M_TRAILING, fname, lnum, items[3]);
                }
                if if is_sal { do_repsal } else { do_rep } {
                    // An underscore stands for a space.
                    underscores(t, items[1]);
                    underscores(t, items[2]);
                    add_fromto(
                        h,
                        spin,
                        if is_sal { repsal } else { rep },
                        items[1],
                        items[2],
                    );
                }
            } else if rule(c"MAP", 2) {
                if !found_map {
                    // The first line is the count.
                    found_map = true;
                    if isdigit(i32::from(*items[1])) == 0 {
                        message(h, M_MAP_COUNT, fname, lnum, ptr::null());
                    }
                } else if do_mapline {
                    // A character may appear in only one MAP item.
                    let mut p = items[1];
                    while *p != 0 {
                        let c = char_adv(&mut p);
                        if ((*map).len > 0
                            && !crate::text_unicode::reovim_text_strchr((*map).data, c).is_null())
                            || !crate::text_unicode::reovim_text_strchr(p, c).is_null()
                        {
                            message(h, M_MAP_DUPLICATE, fname, lnum, ptr::null());
                        }
                    }
                    crate::garray::ga_concat(map, items[1]);
                    crate::garray::ga_append(map, b'/');
                }
            } else if rule(c"SAL", 3) {
                if do_sal {
                    if eq(items[1], c"followup") {
                        *at::<i32>(spin, h.followup) = i32::from(sal_bool(items[2]));
                    } else if eq(items[1], c"collapse_result") {
                        *at::<i32>(spin, h.collapse) = i32::from(sal_bool(items[2]));
                    } else if eq(items[1], c"remove_accents") {
                        *at::<i32>(spin, h.rem_accents) = i32::from(sal_bool(items[2]));
                    } else {
                        let to = if eq(items[2], c"_") {
                            c"".as_ptr().cast()
                        } else {
                            items[2].cast_const()
                        };
                        add_fromto(h, spin, sal, items[1], to);
                    }
                }
            } else if rule(c"SOFOFROM", 2) && sofofrom.is_null() {
                sofofrom = save(t, spin, items[1]);
            } else if rule(c"SOFOTO", 2) && sofoto.is_null() {
                sofoto = save(t, spin, items[1]);
            } else if eq(items[0], c"COMMON") {
                let common: *mut HashTable = at(spin, h.commonwords);
                for item in &items[1..itemcnt] {
                    if empty(t, hash_find(common, *item, t.removed)) {
                        let size = strlen(*item) + 1;
                        let p: *mut u8 = allocation::reovim_xmalloc(size, allocator).cast();
                        ptr::copy_nonoverlapping(*item, p, size);
                        crate::hashtab::reovim_hash_add(common, p, dict(h).hashes);
                    }
                }
            } else {
                message(h, M_UNRECOGNIZED, fname, lnum, items[0]);
            }
        }

        if fol || low || upp {
            let clear: *mut i32 = at(spin, h.clear_chartab);
            if *clear != 0 {
                // Clear the char type tables, don't want to use any of the currently used
                // spell properties.
                super::characters::reovim_spell_table_init(dict(h).characters);
                *clear = 0;
            }
        }

        // Use the compound specifications of the .aff file for the spell info.
        if compmax != 0 {
            let slot: *mut i32 = at(spin, h.compmax);
            check_number(h, *slot, compmax, c"COMPOUNDWORDMAX");
            *slot = compmax;
        }
        if compminlen != 0 {
            let slot: *mut i32 = at(spin, h.compminlen);
            check_number(h, *slot, compminlen, c"COMPOUNDMIN");
            *slot = compminlen;
        }
        if compsylmax != 0 {
            if syllable.is_null() {
                message(h, M_SYLMAX_WITHOUT_SYLLABLE, ptr::null(), 0, ptr::null());
            }
            let slot: *mut i32 = at(spin, h.compsylmax);
            check_number(h, *slot, compsylmax, c"COMPOUNDSYLMAX");
            *slot = compsylmax;
        }
        if compoptions != 0 {
            let slot: *mut i32 = at(spin, h.compoptions);
            check_number(h, *slot, compoptions, c"COMPOUND options");
            *slot |= compoptions;
        }
        if !flags.is_null() {
            compflags(h, spin, aff, flags);
        }

        // Check that we didn't use too many renumbered flags.
        let newcompid = *at::<i32>(spin, h.newcompid);
        if newcompid < *newprefid {
            let kind = if newcompid == 127 || newcompid == 255 {
                M_TOO_MANY_PREFIXES
            } else if *newprefid == 0 || *newprefid == 127 {
                M_TOO_MANY_COMPOUND
            } else {
                M_TOO_MANY_BOTH
            };
            message(h, kind, ptr::null(), 0, ptr::null());
        }

        if !syllable.is_null() {
            let slot: *mut *mut u8 = at(spin, h.syllable);
            check_string(h, *slot, syllable, c"SYLLABLE");
            *slot = syllable;
        }
        if !sofofrom.is_null() || !sofoto.is_null() {
            if sofofrom.is_null() || sofoto.is_null() {
                let which = if sofofrom.is_null() { c"FROM" } else { c"TO" };
                message(h, M_MISSING_SOFO, fname, 0, which.as_ptr().cast());
            } else if (*sal).len > 0 {
                message(h, M_SAL_AND_SOFO, fname, 0, ptr::null());
            } else {
                let from: *mut *mut u8 = at(spin, h.sofofr);
                let to: *mut *mut u8 = at(spin, h.sofoto);
                check_string(h, *from, sofofrom, c"SOFOFROM");
                check_string(h, *to, sofoto, c"SOFOTO");
                *from = sofofrom;
                *to = sofoto;
            }
        }
        if !midword.is_null() {
            let slot: *mut *mut u8 = at(spin, h.midword);
            check_string(h, *slot, midword, c"MIDWORD");
            *slot = midword;
        }

        allocation::reovim_xfree(pc.cast(), allocator);
        super::file_read::close_file(fd);
        aff
    }
}

/// # Safety
/// Arguments and Host satisfy the pinned Native affix reader contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_spell_affix_read(
    spin: *mut c_void,
    fname: *const u8,
    host: *const AffixHost,
) -> *mut AffFile {
    unsafe { read(&*host, spin, fname) }
}
/// # Safety
/// `items` holds at least `mincount + 1` strings when `itemcnt > mincount`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_affix_is_rule(
    items: *const *mut u8,
    itemcnt: i32,
    rulename: *const u8,
    mincount: i32,
) -> bool {
    unsafe { is_rule(items, itemcnt, rulename, mincount) }
}
/// # Safety
/// The records are live affix records and Host is the Native affix Host.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_affix_process_flags(
    affile: *mut AffFile,
    entry: *mut AffEntry,
    host: *const AffixHost,
) {
    unsafe { process_flags(&*host, affile, entry) }
}
/// # Safety
/// `s` is a NUL-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_affix_info_item(s: *const u8) -> bool {
    unsafe { info_item(s) }
}
/// # Safety
/// Strings are NUL-terminated and Host is the Native affix Host.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_spell_affix_item_flag(
    flagtype: i32,
    item: *mut u8,
    fname: *const u8,
    lnum: i32,
    host: *const AffixHost,
) -> u32 {
    unsafe { item_flag(&*host, flagtype, item, fname, lnum) }
}
/// # Safety
/// `pp` points to a NUL-terminated string cursor.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_affix_get_item(
    flagtype: i32,
    pp: *mut *mut u8,
    host: *const AffixHost,
) -> u32 {
    unsafe { get_item(&*host, flagtype, pp) }
}
/// # Safety
/// Arguments and Host satisfy the pinned Native affix reader contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_affix_compflags(
    spin: *mut c_void,
    aff: *mut AffFile,
    flags: *mut u8,
    host: *const AffixHost,
) {
    unsafe { compflags(&*host, spin, aff, flags) }
}
/// # Safety
/// `spin` is a live `spellinfo_T`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_affix_renumber(spin: *mut c_void, host: *const AffixHost) {
    unsafe { renumber(&*host, spin) }
}
/// # Safety
/// `afflist` is a NUL-terminated flag list.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_affix_in_list(
    flagtype: i32,
    afflist: *mut u8,
    flag: u32,
    host: *const AffixHost,
) -> bool {
    unsafe { in_list(&*host, flagtype, afflist, flag) }
}
/// # Safety
/// `name` is a NUL-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_spell_affix_check_number(
    spinval: i32,
    affval: i32,
    name: *const u8,
    host: *const AffixHost,
) {
    unsafe { check_number(&*host, spinval, affval, CStr::from_ptr(name.cast())) }
}
/// # Safety
/// `affval` and `name` are NUL-terminated strings; `spinval` may be NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_spell_affix_check_string(
    spinval: *const u8,
    affval: *const u8,
    name: *const u8,
    host: *const AffixHost,
) {
    unsafe { check_string(&*host, spinval, affval, CStr::from_ptr(name.cast())) }
}
/// # Safety
/// Each argument is NULL or a NUL-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_affix_str_equal(s1: *const u8, s2: *const u8) -> bool {
    unsafe { str_equal(s1, s2) }
}
/// # Safety
/// Arguments and Host satisfy the pinned Native affix reader contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_affix_add_fromto(
    spin: *mut c_void,
    gap: *mut GArray,
    from: *const u8,
    to: *const u8,
    host: *const AffixHost,
) {
    unsafe { add_fromto(&*host, spin, gap, from, to) }
}
/// # Safety
/// `s` is a NUL-terminated string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_affix_sal_bool(s: *const u8) -> bool {
    unsafe { sal_bool(s) }
}
/// # Safety
/// `aff` is a record returned by the affix reader.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_affix_free(aff: *mut AffFile, host: *const AffixHost) {
    unsafe { free_aff(&*host, aff) }
}
