//! Dictionary (.dic) and word-list readers for building spell files, including the generation
//! of affixed words. Words go into the Native-visible word tree; nothing is cached across calls.
use crate::regex_engine::boundaries::reovim_regex_exec_program as regex_exec_program;
use crate::spell_affix::{
    self as affix, AFT_NUM, AH_KEY_LEN, AffEntry, AffFile, AffHeader, CompItem, MAXLINELEN,
    MAXWLEN, OFF_SI_ASCII, OFF_SI_COMPFLAGS, OFF_SI_PREFROOT, strlen,
};
use crate::spell_wordtree::{
    self as wordtree, Node, OFF_SI_FOLDWCOUNT, OFF_SI_KEEPWCOUNT, OFF_SI_MSG_COUNT, OFF_SI_VERBOSE,
    at,
};
use crate::upcalls::{
    reovim_upcall_l2_undo_global_ptr, reovim_upcall_l3_enc_canonize as enc_canonize,
    reovim_upcall_l3_os_fopen as os_fopen,
    reovim_upcall_l3_spell_affix_conv_setup_failed as reovim_spell_affix_conv_setup_failed,
    reovim_upcall_l3_spell_affix_convert as reovim_spell_affix_convert,
    reovim_upcall_l3_spell_wordfile_progress as reovim_spell_wordfile_progress,
    reovim_upcall_l3_utf_head_off as utf_head_off, reovim_upcall_l3_utfc_ptr2len as utfc_ptr2len,
    reovim_upcall_l3_vim_fgets as vim_fgets,
    reovim_upcall_l5i_os_line_breakcheck as line_breakcheck,
};
use core::{
    ffi::{CStr, c_void},
    mem, ptr,
};
use reovim_base::allocation;
use reovim_base::upcalls::os_time_secs as os_time;
use reovim_base::{
    hash::reovim_hash_hash,
    hashtab::{self, HashTable},
    hashtab_retired::HASH_REMOVED as hash_removed,
    libc_ext::fclose,
};

const OK: i32 = 1;
const FAIL: i32 = 0;
const MAXREGIONS: usize = 8;
const CONDIT_COMB: i32 = 1;
const CONDIT_CFIX: i32 = 2;
const CONDIT_SUF: i32 = 4;
const CONDIT_AFF: i32 = 8;
const WF_REGION: i32 = 0x01;
const WF_RARE: i32 = 0x08;
const WF_BANNED: i32 = 0x10;
const WF_FIXCAP: i32 = 0x40;
const WF_KEEPCAP: i32 = 0x80;
const WF_HAS_AFF: i32 = 0x0100;
const WF_NEEDCOMP: i32 = 0x0200;
const WF_NOSUGGEST: i32 = 0x0400;
const WF_COMPROOT: i32 = 0x0800;
const WF_NOCOMPBEF: i32 = 0x1000;
const WF_NOCOMPAFT: i32 = 0x2000;

// Message kinds; the Native side owns the translated format strings.
const M_NOTOPEN: i32 = 1;
const M_NO_COUNT: i32 = 2;
const M_DIC_CONVERSION: i32 = 3;
const M_DUPLICATE: i32 = 4;
const M_FIRST_DUPLICATE: i32 = 5;
const M_DUPLICATE_TOTAL: i32 = 6;
const M_NON_ASCII_TOTAL: i32 = 7;
const M_WORD_CONVERSION: i32 = 8;
const M_ENCODING_DUPLICATE: i32 = 9;
const M_ENCODING_LATE: i32 = 10;
const M_ENCODING_UNSUPPORTED: i32 = 11;
const M_REGIONS_DUPLICATE: i32 = 12;
const M_REGIONS_TOO_MANY: i32 = 13;
const M_SLASH_IGNORED: i32 = 14;
const M_REGION_NUMBER: i32 = 15;
const M_FLAGS: i32 = 16;

pub use crate::spell_models::{OFF_SI_REGION, OFF_SI_REGION_COUNT, OFF_SI_REGION_NAME};

/// Count UTF-8 characters in `bytes` (each invalid byte counts as 1, matching `utf_ptr2len`).
pub(crate) fn utf8_char_count(bytes: &[u8]) -> usize {
    let mut count = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        let step = if b < 0x80 {
            1
        } else if (0xC2..=0xDF).contains(&b) && i + 1 < bytes.len() && (bytes[i + 1] & 0xC0) == 0x80
        {
            2
        } else if (0xE0..=0xEF).contains(&b)
            && i + 2 < bytes.len()
            && (bytes[i + 1] & 0xC0) == 0x80
            && (bytes[i + 2] & 0xC0) == 0x80
            && !(b == 0xE0 && bytes[i + 1] < 0xA0)
            && !(b == 0xED && bytes[i + 1] >= 0xA0)
        {
            3
        } else if (0xF0..=0xF4).contains(&b)
            && i + 3 < bytes.len()
            && (bytes[i + 1] & 0xC0) == 0x80
            && (bytes[i + 2] & 0xC0) == 0x80
            && (bytes[i + 3] & 0xC0) == 0x80
            && !(b == 0xF0 && bytes[i + 1] < 0x90)
            && !(b == 0xF4 && bytes[i + 1] >= 0x90)
        {
            4
        } else {
            1
        };
        i += step;
        count += 1;
    }
    count
}

unsafe fn mb_charlen(s: *const u8) -> i32 {
    if s.is_null() {
        return 0;
    }
    // SAFETY: Caller guarantees `s` is a valid NUL-terminated string.
    let bytes = unsafe { core::ffi::CStr::from_ptr(s.cast()).to_bytes() };
    utf8_char_count(bytes) as i32
}
unsafe fn message(kind: i32, fname: *const u8, lnum: i32, text: *const u8, count: i32) {
    use crate::spell_affix::{FormatArg, semsg_fmt, smsg_fmt};
    let s = FormatArg::Str;
    let u = |v: i32| FormatArg::Unsigned(v as u64);
    unsafe {
        match kind {
            M_NOTOPEN => {
                semsg_fmt(c"E484: Can't open file %s".as_ptr().cast(), &[s(fname)]);
            }
            M_NO_COUNT => {
                semsg_fmt(c"E760: No word count in %s".as_ptr().cast(), &[s(fname)]);
            }
            M_DIC_CONVERSION | M_WORD_CONVERSION => {
                smsg_fmt(
                    0,
                    c"Conversion failure for word in %s line %d: %s"
                        .as_ptr()
                        .cast(),
                    &[s(fname), u(lnum), s(text)],
                );
            }
            M_DUPLICATE => {
                smsg_fmt(
                    0,
                    c"Duplicate word in %s line %d: %s".as_ptr().cast(),
                    &[s(fname), u(lnum), s(text)],
                );
            }
            M_FIRST_DUPLICATE => {
                smsg_fmt(
                    0,
                    c"First duplicate word in %s line %d: %s".as_ptr().cast(),
                    &[s(fname), u(lnum), s(text)],
                );
            }
            M_DUPLICATE_TOTAL => {
                smsg_fmt(
                    0,
                    c"%d duplicate word(s) in %s".as_ptr().cast(),
                    &[u(count), s(fname)],
                );
            }
            M_NON_ASCII_TOTAL => {
                smsg_fmt(
                    0,
                    c"Ignored %d word(s) with non-ASCII characters in %s"
                        .as_ptr()
                        .cast(),
                    &[u(count), s(fname)],
                );
            }
            M_ENCODING_DUPLICATE => {
                smsg_fmt(
                    0,
                    c"Duplicate /encoding= line ignored in %s line %d: %s"
                        .as_ptr()
                        .cast(),
                    &[s(fname), u(lnum), s(text)],
                );
            }
            M_ENCODING_LATE => {
                smsg_fmt(
                    0,
                    c"/encoding= line after word ignored in %s line %d: %s"
                        .as_ptr()
                        .cast(),
                    &[s(fname), u(lnum), s(text)],
                );
            }
            M_ENCODING_UNSUPPORTED => {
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
            M_REGIONS_DUPLICATE => {
                smsg_fmt(
                    0,
                    c"Duplicate /regions= line ignored in %s line %d: %s"
                        .as_ptr()
                        .cast(),
                    &[s(fname), u(lnum), s(text)],
                );
            }
            M_REGIONS_TOO_MANY => {
                smsg_fmt(
                    0,
                    c"Too many regions in %s line %d: %s".as_ptr().cast(),
                    &[s(fname), u(lnum), s(text)],
                );
            }
            M_SLASH_IGNORED => {
                smsg_fmt(
                    0,
                    c"/ line ignored in %s line %d: %s".as_ptr().cast(),
                    &[s(fname), u(lnum), s(text)],
                );
            }
            M_REGION_NUMBER => {
                smsg_fmt(
                    0,
                    c"Invalid region nr in %s line %d: %s".as_ptr().cast(),
                    &[s(fname), u(lnum), s(text)],
                );
            }
            M_FLAGS => {
                smsg_fmt(
                    0,
                    c"Unrecognized flags in %s line %d: %s".as_ptr().cast(),
                    &[s(fname), u(lnum), s(text)],
                );
            }
            _ => {}
        }
    }
}
use wordtree::reovim_spell_tree_store_word as store;
/// `xstrlcpy(dst, src, MAXWLEN)`.
unsafe fn lcpy(dst: *mut u8, src: *const u8) {
    unsafe {
        let n = strlen(src).min(MAXWLEN - 1);
        ptr::copy(src, dst, n);
        *dst.add(n) = 0;
    }
}
/// `xstrlcat(dst, src, MAXWLEN)`.
unsafe fn lcat(dst: *mut u8, src: *const u8) {
    unsafe {
        let used = strlen(dst);
        let n = strlen(src).min(MAXWLEN - 1 - used);
        ptr::copy(src, dst.add(used), n);
        *dst.add(used + n) = 0;
    }
}
/// Pure Safe Rust builder for a NUL-terminated fixed-size affix hash key (`AH_KEY_LEN` bytes).
pub fn make_affix_key(bytes: &[u8]) -> [u8; AH_KEY_LEN] {
    let mut key = [0u8; AH_KEY_LEN];
    let n = bytes.len().min(AH_KEY_LEN - 1);
    key[..n].copy_from_slice(&bytes[..n]);
    key
}
unsafe fn affix_flags(affile: *mut AffFile, afflist: *mut u8) -> i32 {
    unsafe {
        let has = |flag: u32| flag != 0 && affix::in_list((*affile).flagtype, afflist, flag);
        let mut flags = 0;
        if has((*affile).keepcase) {
            flags |= WF_KEEPCAP | WF_FIXCAP;
        }
        if has((*affile).rare) {
            flags |= WF_RARE;
        }
        if has((*affile).bad) {
            flags |= WF_BANNED;
        }
        if has((*affile).needcomp) {
            flags |= WF_NEEDCOMP;
        }
        if has((*affile).comproot) {
            flags |= WF_COMPROOT;
        }
        if has((*affile).nosuggest) {
            flags |= WF_NOSUGGEST;
        }
        flags
    }
}
/// Collect into `out` the IDs of the postponed prefixes or (when `compound`) the compound
/// flags that appear in `afflist`. Returns the number of IDs stored.
unsafe fn id_list(affile: *mut AffFile, afflist: *mut u8, out: *mut u8, compound: bool) -> i32 {
    unsafe {
        let mut cnt = 0usize;
        let mut p = afflist;
        while *p != 0 {
            let prevp = p;
            if affix::get_item((*affile).flagtype, &mut p) != 0 {
                let key = make_affix_key(core::slice::from_raw_parts(
                    prevp,
                    p.offset_from(prevp) as usize,
                ));
                let table = if compound {
                    &(*affile).comp
                } else {
                    &(*affile).pref
                };
                let hi = affix::hash_find(table, key.as_ptr(), &raw const hash_removed);
                if !affix::empty(hi) {
                    let id = if compound {
                        (*(*hi).key.cast::<CompItem>()).new_id
                    } else {
                        (*(*hi).key.cast::<AffHeader>()).new_id
                    };
                    // A prefix without a postponed ID is applied to the word instead.
                    if compound || id != 0 {
                        *out.add(cnt) = id as u8;
                        cnt += 1;
                    }
                }
            }
            if (*affile).flagtype == AFT_NUM && *p == b',' {
                p = p.add(1);
            }
        }
        *out.add(cnt) = 0;
        cnt as i32
    }
}
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
unsafe fn aff_word(
    spin: *mut c_void,
    word: *mut u8,
    afflist: *mut u8,
    affile: *mut AffFile,
    ht: *mut HashTable,
    xht: *mut HashTable,
    condit: i32,
    flags: i32,
    pfxlist: *mut u8,
    pfxlen: i32,
) -> i32 {
    unsafe {
        let mut newword = [0u8; MAXWLEN];
        let mut retval = OK;
        let mut store_afflist = [0u8; MAXWLEN];
        let mut pfx_pfxlist = [0u8; MAXWLEN];
        let wordlen = strlen(word);
        let flagtype = (*affile).flagtype;
        let has_compflags = !(*at::<*mut u8>(spin, OFF_SI_COMPFLAGS)).is_null();
        let region = *at::<i32>(spin, OFF_SI_REGION);

        let mut todo = (*ht).used as i32;
        let mut hi = (*ht).array;
        while todo > 0 && retval == OK {
            if affix::empty(hi) {
                hi = hi.add(1);
                continue;
            }
            todo -= 1;
            let ah: *mut AffHeader = (*hi).key.cast_mut().cast();
            hi = hi.add(1);

            // The affix must be allowed to combine and the word must have its flag.
            if !((condit & CONDIT_COMB == 0 || (*ah).combine != 0)
                && affix::in_list(flagtype, afflist, (*ah).flag))
            {
                continue;
            }
            let mut ae: *mut AffEntry = (*ah).first;
            while !ae.is_null() {
                let e = ae;
                ae = (*e).next;
                // Skip a postponed prefix (no chop string and no flags), a chop string that
                // is not shorter than the word, a condition that does not match and, for a
                // circumfix, a second affix that lacks or has the CIRCUMFIX flag as required.
                if !((!xht.is_null()
                    || (*affile).pfxpostpone == 0
                    || !(*e).chop.is_null()
                    || !(*e).flags.is_null())
                    && ((*e).chop.is_null() || strlen((*e).chop) < wordlen)
                    && ((*e).prog.is_null()
                        || regex_exec_program((&raw mut (*e).prog).cast(), false, word, 0))
                    && ((condit & CONDIT_CFIX == 0)
                        == (condit & CONDIT_AFF == 0
                            || (*e).flags.is_null()
                            || !affix::in_list(flagtype, (*e).flags, (*affile).circumfix))))
                {
                    continue;
                }

                // Match. Remove the chop and add the affix.
                if xht.is_null() {
                    // prefix: chop/add at the start of the word
                    if (*e).add.is_null() {
                        newword[0] = 0;
                    } else {
                        lcpy(newword.as_mut_ptr(), (*e).add);
                    }
                    let mut p = word.cast_const();
                    if !(*e).chop.is_null() {
                        let mut i = mb_charlen((*e).chop);
                        while i > 0 {
                            p = p.add(utfc_ptr2len(p) as usize);
                            i -= 1;
                        }
                    }
                    lcat(newword.as_mut_ptr(), p);
                } else {
                    // suffix: chop/add at the end of the word
                    lcpy(newword.as_mut_ptr(), word);
                    if !(*e).chop.is_null() {
                        let base = newword.as_mut_ptr();
                        let mut p = base.add(strlen(base));
                        let mut i = mb_charlen((*e).chop);
                        while i > 0 {
                            p = p.sub(utf_head_off(base, p.sub(1)) as usize + 1);
                            i -= 1;
                        }
                        *p = 0;
                    }
                    if !(*e).add.is_null() {
                        lcat(newword.as_mut_ptr(), (*e).add);
                    }
                }

                let mut use_flags = flags;
                let mut use_pfxlist = pfxlist;
                let mut use_pfxlen = pfxlen;
                let mut need_affix = false;
                let mut use_condit = condit | CONDIT_COMB | CONDIT_AFF;
                if !(*e).flags.is_null() {
                    // Extra flags from the affix line.
                    use_flags |= affix_flags(affile, (*e).flags);
                    if (*affile).needaffix != 0
                        && affix::in_list(flagtype, (*e).flags, (*affile).needaffix)
                    {
                        need_affix = true;
                    }
                    // With CIRCUMFIX a second affix is required when this is the first one.
                    if (*affile).circumfix != 0
                        && affix::in_list(flagtype, (*e).flags, (*affile).circumfix)
                    {
                        use_condit |= CONDIT_CFIX;
                        if condit & CONDIT_CFIX == 0 {
                            need_affix = true;
                        }
                    }

                    if (*affile).pfxpostpone != 0 || has_compflags {
                        // Prefix IDs from the affix line, then the ones of the word.
                        let list = store_afflist.as_mut_ptr();
                        use_pfxlen = if (*affile).pfxpostpone != 0 {
                            id_list(affile, (*e).flags, list, false)
                        } else {
                            0
                        };
                        use_pfxlist = list;
                        for i in 0..pfxlen as usize {
                            let id = *pfxlist.add(i);
                            let mut j = 0;
                            while j < use_pfxlen && *list.add(j as usize) != id {
                                j += 1;
                            }
                            if j == use_pfxlen {
                                *list.add(use_pfxlen as usize) = id;
                                use_pfxlen += 1;
                            }
                        }
                        // Compound flags from the affix line, then the ones of the word.
                        let comp = list.add(use_pfxlen as usize);
                        if has_compflags {
                            id_list(affile, (*e).flags, comp, true);
                        } else {
                            *comp = 0;
                        }
                        let mut i = pfxlen as usize;
                        while *pfxlist.add(i) != 0 {
                            let id = *pfxlist.add(i);
                            let mut j = 0;
                            while *comp.add(j) != 0 && *comp.add(j) != id {
                                j += 1;
                            }
                            if *comp.add(j) == 0 {
                                *comp.add(j) = id;
                                *comp.add(j + 1) = 0;
                            }
                            i += 1;
                        }
                    }
                }

                // With COMPOUNDFORBIDFLAG the word gets no compound IDs.
                if !use_pfxlist.is_null() && (*e).compforbid != 0 {
                    ptr::copy(use_pfxlist, pfx_pfxlist.as_mut_ptr(), use_pfxlen as usize);
                    pfx_pfxlist[use_pfxlen as usize] = 0;
                    use_pfxlist = pfx_pfxlist.as_mut_ptr();
                }

                // With postponed prefixes the word must be marked as having an affix.
                let prefroot = *at::<*mut Node>(spin, OFF_SI_PREFROOT);
                if !prefroot.is_null() && !(*prefroot).sibling.is_null() {
                    use_flags |= WF_HAS_AFF;
                    // A non-combining affix drops the prefix IDs, keeps the compound IDs.
                    if (*ah).combine == 0 && !use_pfxlist.is_null() {
                        use_pfxlist = use_pfxlist.add(use_pfxlen as usize);
                    }
                }

                // Without COMPOUNDPERMITFLAG compounding is not allowed on the affix side.
                if has_compflags && (*e).comppermit == 0 {
                    use_flags |= if xht.is_null() {
                        WF_NOCOMPBEF
                    } else {
                        WF_NOCOMPAFT
                    };
                }

                let new = newword.as_mut_ptr();
                if store(spin, new, use_flags, region, use_pfxlist, need_affix) == FAIL {
                    retval = FAIL;
                }

                // A suffix with flags: apply the suffixes those flags name as well.
                if condit & CONDIT_SUF != 0
                    && !(*e).flags.is_null()
                    && aff_word(
                        spin,
                        new,
                        (*e).flags,
                        affile,
                        ptr::addr_of_mut!((*affile).suff),
                        xht,
                        use_condit & if xht.is_null() { !0 } else { !CONDIT_SUF },
                        use_flags,
                        use_pfxlist,
                        pfxlen,
                    ) == FAIL
                {
                    retval = FAIL;
                }

                // A combining suffix: also apply the prefixes of the word and of the affix.
                if !xht.is_null()
                    && (*ah).combine != 0
                    && (aff_word(
                        spin,
                        new,
                        afflist,
                        affile,
                        xht,
                        ptr::null_mut(),
                        use_condit,
                        use_flags,
                        use_pfxlist,
                        pfxlen,
                    ) == FAIL
                        || (!(*e).flags.is_null()
                            && aff_word(
                                spin,
                                new,
                                (*e).flags,
                                affile,
                                xht,
                                ptr::null_mut(),
                                use_condit,
                                use_flags,
                                use_pfxlist,
                                pfxlen,
                            ) == FAIL))
                {
                    retval = FAIL;
                }
            }
        }
        retval
    }
}
/// Length of `line` without its trailing white space and control characters.
fn trimmed(line: &[u8; MAXLINELEN], len: usize) -> usize {
    let mut l = len;
    while l > 0 && line[l - 1] <= b' ' {
        l -= 1;
    }
    l
}
#[allow(clippy::too_many_lines)]
pub unsafe fn read_dic(spin: *mut c_void, fname: *const u8, affile: *mut AffFile) -> i32 {
    unsafe {
        let mut line = [0u8; MAXLINELEN];
        let mut store_afflist = [0u8; MAXWLEN];
        let mut lnum = 1i32;
        let mut non_ascii = 0i32;
        let mut retval = OK;
        let mut duplicate = 0i32;
        let mut last_msg_time = 0u64;
        let ascii = *at::<i32>(spin, OFF_SI_ASCII) != 0;

        let fd = os_fopen(fname, c"r".as_ptr().cast());
        if fd.is_null() {
            message(M_NOTOPEN, fname, 0, ptr::null(), 0);
            return FAIL;
        }
        // The hashtable is only used to detect duplicated words.
        let mut ht = mem::MaybeUninit::<HashTable>::uninit();
        hashtab::reovim_hash_init(ht.as_mut_ptr());
        let ht = ht.as_mut_ptr();

        let mut msg = b"Reading dictionary file ".to_vec();
        msg.extend_from_slice(core::ffi::CStr::from_ptr(fname.cast()).to_bytes());
        msg.extend_from_slice(b"...\0");
        crate::spell_sugfile::reovim_spell_sugfile_say(spin, msg.as_ptr());
        // Start with a message for the first line.
        let msg_count: *mut i32 = at(spin, OFF_SI_MSG_COUNT);
        *msg_count = 999_999;

        // The first line is the word count, which is not used.
        let mut first = line.as_ptr();
        let missing = vim_fgets(line.as_mut_ptr(), MAXLINELEN as i32, fd);
        if !missing {
            while *first == b' ' || *first == b'\t' {
                first = first.add(1);
            }
        }
        if missing || !(*first).is_ascii_digit() {
            message(M_NO_COUNT, fname, 0, ptr::null(), 0);
        }

        // The words themselves: "word/flags". Every word is stored, also when it has affixes.
        while !vim_fgets(line.as_mut_ptr(), MAXLINELEN as i32, fd)
            && !*crate::upcalls::reovim_upcall_l2_undo_global_ptr(20).cast::<bool>()
        {
            line_breakcheck();
            lnum += 1;
            if line[0] == b'#' || line[0] == b'/' {
                continue;
            }
            let l = trimmed(&line, strlen(line.as_ptr()));
            if l == 0 {
                continue;
            }
            line[l] = 0;

            let pc;
            let w;
            if *spin.cast::<u8>().add(112).cast::<i32>() != 0 {
                pc = reovim_spell_affix_convert(spin, line.as_mut_ptr());
                if pc.is_null() {
                    message(M_DIC_CONVERSION, fname, lnum, line.as_ptr(), 0);
                    continue;
                }
                w = pc;
            } else {
                pc = ptr::null_mut();
                w = line.as_mut_ptr();
            }
            let free_pc = || allocation::reovim_xfree(pc.cast());

            // Truncate the word at the "/", set "afflist" to what follows. "\/" and "\\"
            // stand for the second character.
            let mut afflist: *mut u8 = ptr::null_mut();
            let mut p = w;
            while *p != 0 {
                if *p == b'\\' && (*p.add(1) == b'\\' || *p.add(1) == b'/') {
                    ptr::copy(p.add(1), p, strlen(p.add(1)) + 1);
                } else if *p == b'/' {
                    *p = 0;
                    afflist = p.add(1);
                    break;
                }
                p = p.add(utfc_ptr2len(p) as usize);
            }

            // Skip non-ASCII words when "ascii" is set.
            if ascii && affix::non_ascii(w) {
                non_ascii += 1;
                free_pc();
                continue;
            }

            // This takes time, print a message every 10000 words, but not more often than
            // once per second.
            if *at::<i32>(spin, OFF_SI_VERBOSE) != 0 && *msg_count > 10000 {
                *msg_count = 0;
                if os_time() > last_msg_time {
                    last_msg_time = os_time();
                    let count =
                        *at::<i32>(spin, OFF_SI_FOLDWCOUNT) + *at::<i32>(spin, OFF_SI_KEEPWCOUNT);
                    reovim_spell_wordfile_progress(lnum, count, w);
                }
            }

            // Store the word in the hashtable to be able to find duplicates.
            let dw = affix::save(spin, w);
            let hash = reovim_hash_hash(dw);
            let hi = hashtab::reovim_hash_lookup(
                (*ht).array,
                (*ht).mask,
                dw,
                strlen(dw),
                hash,
                &raw const hash_removed,
            );
            if affix::empty(hi) {
                hashtab::reovim_hash_add_item_full(ht, hi, dw, hash);
            } else {
                if *reovim_upcall_l2_undo_global_ptr(4).cast::<i64>() > 0 {
                    message(M_DUPLICATE, fname, lnum, dw, 0);
                } else if duplicate == 0 {
                    message(M_FIRST_DUPLICATE, fname, lnum, dw, 0);
                }
                duplicate += 1;
            }

            let mut flags = 0;
            store_afflist[0] = 0;
            let mut pfxlen = 0;
            let mut need_affix = false;
            let list = store_afflist.as_mut_ptr();
            if !afflist.is_null() {
                // Extract flags from the affix list.
                flags |= affix_flags(affile, afflist);
                if (*affile).needaffix != 0
                    && affix::in_list((*affile).flagtype, afflist, (*affile).needaffix)
                {
                    need_affix = true;
                }
                // The affix list holds the postponed prefix IDs, then the compound IDs.
                if (*affile).pfxpostpone != 0 {
                    pfxlen = id_list(affile, afflist, list, false);
                }
                if !(*at::<*mut u8>(spin, OFF_SI_COMPFLAGS)).is_null() {
                    id_list(affile, afflist, list.add(pfxlen as usize), true);
                }
            }

            // Add the word to the word tree(s).
            let region = *at::<i32>(spin, OFF_SI_REGION);
            if store(spin, dw, flags, region, list, need_affix) == FAIL {
                retval = FAIL;
            }

            if !afflist.is_null() {
                let suff = ptr::addr_of_mut!((*affile).suff);
                let pref = ptr::addr_of_mut!((*affile).pref);
                // Find all matching suffixes and add the resulting words, with the matching
                // prefixes combined.
                if aff_word(
                    spin, dw, afflist, affile, suff, pref, CONDIT_SUF, flags, list, pfxlen,
                ) == FAIL
                {
                    retval = FAIL;
                }
                // Find all matching prefixes and add the resulting words.
                if aff_word(
                    spin,
                    dw,
                    afflist,
                    affile,
                    pref,
                    ptr::null_mut(),
                    CONDIT_SUF,
                    flags,
                    list,
                    pfxlen,
                ) == FAIL
                {
                    retval = FAIL;
                }
            }
            free_pc();
        }

        if duplicate > 0 {
            message(M_DUPLICATE_TOTAL, fname, 0, ptr::null(), duplicate);
        }
        if ascii && non_ascii > 0 {
            message(M_NON_ASCII_TOTAL, fname, 0, ptr::null(), non_ascii);
        }
        hashtab::reovim_hash_clear(ht);
        fclose(fd);
        retval
    }
}
#[allow(clippy::too_many_lines)]
pub unsafe fn read_words(spin: *mut c_void, fname: *const u8) -> i32 {
    unsafe {
        let mut lnum = 0i32;
        let mut rline = [0u8; MAXLINELEN];
        let mut pc: *mut u8 = ptr::null_mut();
        let mut retval = OK;
        let mut did_word = false;
        let mut non_ascii = 0i32;
        let ascii = *at::<i32>(spin, OFF_SI_ASCII) != 0;
        let region: *mut i32 = at(spin, OFF_SI_REGION);
        let region_count: *mut i32 = at(spin, OFF_SI_REGION_COUNT);

        let fd = os_fopen(fname, c"r".as_ptr().cast());
        if fd.is_null() {
            message(M_NOTOPEN, fname, 0, ptr::null(), 0);
            return FAIL;
        }
        let mut msg = b"Reading word file ".to_vec();
        msg.extend_from_slice(core::ffi::CStr::from_ptr(fname.cast()).to_bytes());
        msg.extend_from_slice(b"...\0");
        crate::spell_sugfile::reovim_spell_sugfile_say(spin, msg.as_ptr());

        while !vim_fgets(rline.as_mut_ptr(), MAXLINELEN as i32, fd)
            && !*crate::upcalls::reovim_upcall_l2_undo_global_ptr(20).cast::<bool>()
        {
            line_breakcheck();
            lnum += 1;
            if rline[0] == b'#' {
                continue;
            }
            let l = trimmed(&rline, strlen(rline.as_ptr()));
            if l == 0 {
                continue;
            }
            rline[l] = 0;

            // Convert from "/encoding={encoding}" to 'encoding' when needed.
            allocation::reovim_xfree(pc.cast());
            let mut line;
            if *spin.cast::<u8>().add(112).cast::<i32>() != 0 {
                pc = reovim_spell_affix_convert(spin, rline.as_mut_ptr());
                if pc.is_null() {
                    message(M_WORD_CONVERSION, fname, lnum, rline.as_ptr(), 0);
                    continue;
                }
                line = pc;
            } else {
                pc = ptr::null_mut();
                line = rline.as_mut_ptr();
            }

            if *line == b'/' {
                line = line.add(1);
                if crate::spell_suggest_drive::bytes(line).starts_with(b"encoding=") {
                    if *spin.cast::<u8>().add(112).cast::<i32>() != 0 {
                        message(M_ENCODING_DUPLICATE, fname, lnum, line.sub(1), 0);
                    } else if did_word {
                        message(M_ENCODING_LATE, fname, lnum, line.sub(1), 0);
                    } else {
                        // Set up conversion from the file's encoding to 'encoding'.
                        line = line.add(9);
                        let enc = enc_canonize(line);
                        if !ascii && reovim_spell_affix_conv_setup_failed(spin, enc) {
                            message(M_ENCODING_UNSUPPORTED, fname, 0, line, 0);
                        }
                        allocation::reovim_xfree(enc.cast());
                        *spin.cast::<u8>().add(112 + 16).cast::<bool>() = true;
                    }
                    continue;
                }
                if crate::spell_suggest_drive::bytes(line).starts_with(b"regions=") {
                    if *region_count > 1 {
                        message(M_REGIONS_DUPLICATE, fname, lnum, line, 0);
                    } else {
                        line = line.add(8);
                        let len = strlen(line);
                        if len > MAXREGIONS * 2 {
                            message(M_REGIONS_TOO_MANY, fname, lnum, line, 0);
                        } else {
                            *region_count = len as i32 / 2;
                            ptr::copy_nonoverlapping(line, at(spin, OFF_SI_REGION_NAME), len + 1);
                            // Adjust the mask for a word valid in all regions.
                            *region = (1 << *region_count) - 1;
                        }
                    }
                    continue;
                }
                message(M_SLASH_IGNORED, fname, lnum, line.sub(1), 0);
                continue;
            }

            let mut flags = 0;
            let mut regionmask = *region;

            // Check for flags and region after a slash.
            let line_bytes = CStr::from_ptr(line.cast()).to_bytes();
            if let Some(slash_idx) = find_wordfile_slash(line_bytes) {
                let p = line.add(slash_idx);
                *p = 0;
                let suffix_ptr = p.add(1);
                let suffix = &line_bytes[slash_idx + 1..];
                let parsed = parse_wordfile_slash_flags(suffix, regionmask, *region_count);
                flags = parsed.flags;
                regionmask = parsed.regionmask;
                match parsed.error {
                    Some(WordfileSlashError::InvalidRegion { offset }) => {
                        message(M_REGION_NUMBER, fname, lnum, suffix_ptr.add(offset), 0);
                    }
                    Some(WordfileSlashError::InvalidFlag { offset }) => {
                        message(M_FLAGS, fname, lnum, suffix_ptr.add(offset), 0);
                    }
                    None => {}
                }
            }

            // Skip non-ASCII words when "ascii" is set.
            if ascii && affix::non_ascii(line) {
                non_ascii += 1;
                continue;
            }

            // Normal word: store it.
            if store(spin, line, flags, regionmask, ptr::null(), false) == FAIL {
                retval = FAIL;
                break;
            }
            did_word = true;
        }

        allocation::reovim_xfree(pc.cast());
        fclose(fd);
        if ascii && non_ascii > 0 {
            let msg = format!("Ignored {non_ascii} words with non-ASCII characters\0");
            crate::spell_sugfile::reovim_spell_sugfile_say(spin, msg.as_ptr());
        }
        retval
    }
}

/// Error reported while parsing wordfile `/flags` suffixes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WordfileSlashError {
    InvalidRegion { offset: usize },
    InvalidFlag { offset: usize },
}

/// Parsed wordfile `/flags` and region mask result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WordfileSlashFlags {
    pub flags: i32,
    pub regionmask: i32,
    pub error: Option<WordfileSlashError>,
}

/// Pure Safe Rust finder for the first `/` byte in a wordfile entry line.
pub fn find_wordfile_slash(line: &[u8]) -> Option<usize> {
    line.iter().position(|&b| b == b'/')
}

/// Pure Safe Rust parser for wordfile `/=!?\d` suffixes following a word entry.
pub fn parse_wordfile_slash_flags(
    suffix: &[u8],
    default_region: i32,
    region_count: i32,
) -> WordfileSlashFlags {
    let mut flags = 0;
    let mut regionmask = default_region;
    let mut error = None;
    for (offset, &byte) in suffix.iter().enumerate() {
        match byte {
            b'=' => flags |= WF_KEEPCAP | WF_FIXCAP,
            b'!' => flags |= WF_BANNED,
            b'?' => flags |= WF_RARE,
            b'0'..=b'9' => {
                if flags & WF_REGION == 0 {
                    regionmask = 0;
                }
                flags |= WF_REGION;
                let nr = i32::from(byte - b'0');
                if nr == 0 || nr > region_count {
                    error = Some(WordfileSlashError::InvalidRegion { offset });
                    break;
                }
                regionmask |= 1 << (nr - 1);
            }
            _ => {
                error = Some(WordfileSlashError::InvalidFlag { offset });
                break;
            }
        }
    }
    WordfileSlashFlags {
        flags,
        regionmask,
        error,
    }
}

#[cfg(test)]
mod spell_wordfile_safe_tests {
    use super::{
        AH_KEY_LEN, WF_BANNED, WF_FIXCAP, WF_KEEPCAP, WF_RARE, WF_REGION, WordfileSlashError,
        WordfileSlashFlags, find_wordfile_slash, make_affix_key, parse_wordfile_slash_flags,
    };

    #[test]
    fn wordfile_slash_flags_parse_valid_and_invalid_suffixes() {
        assert_eq!(find_wordfile_slash(b"hello/=!12"), Some(5));
        assert_eq!(find_wordfile_slash(b"hello"), None);

        assert_eq!(
            parse_wordfile_slash_flags(b"=!?13", 0xff, 4),
            WordfileSlashFlags {
                flags: WF_KEEPCAP | WF_FIXCAP | WF_BANNED | WF_RARE | WF_REGION,
                regionmask: 0b0101,
                error: None,
            }
        );
        assert_eq!(
            parse_wordfile_slash_flags(b"=0", 0xff, 4),
            WordfileSlashFlags {
                flags: WF_KEEPCAP | WF_FIXCAP | WF_REGION,
                regionmask: 0,
                error: Some(WordfileSlashError::InvalidRegion { offset: 1 }),
            }
        );
        assert_eq!(
            parse_wordfile_slash_flags(b"5", 0xff, 4),
            WordfileSlashFlags {
                flags: WF_REGION,
                regionmask: 0,
                error: Some(WordfileSlashError::InvalidRegion { offset: 0 }),
            }
        );
        assert_eq!(
            parse_wordfile_slash_flags(b"?x", 0x0f, 4),
            WordfileSlashFlags {
                flags: WF_RARE,
                regionmask: 0x0f,
                error: Some(WordfileSlashError::InvalidFlag { offset: 1 }),
            }
        );

        let short = make_affix_key(b"AB");
        assert_eq!(&short[..3], b"AB\0");
        let long = make_affix_key(&[b'x'; AH_KEY_LEN + 8]);
        assert_eq!(long[AH_KEY_LEN - 1], 0);
        assert!(long[..AH_KEY_LEN - 1].iter().all(|&b| b == b'x'));

        assert_eq!(super::utf8_char_count(b""), 0);
        assert_eq!(super::utf8_char_count(b"hello"), 5);
        assert_eq!(super::utf8_char_count("café🎉".as_bytes()), 5);
        assert_eq!(super::utf8_char_count(b"\xff\x80a"), 3);
    }
}
