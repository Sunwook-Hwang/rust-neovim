//! Dictionary (.dic) and word-list readers for building spell files, including the generation
//! of affixed words. Words go into the Native-visible word tree; nothing is cached across calls.
use crate::regex_engine::boundaries::reovim_regex_exec_program as regex_exec_program;
use crate::spell_affix::{
    self as affix, AFT_NUM, AH_KEY_LEN, AffFile, MAXLINELEN, MAXWLEN, strlen,
};
use crate::spell_models::SpellInfo;
use crate::spell_wordtree as wordtree;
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
use core::{ffi::CStr, ptr};
use reovim_base::allocation;
use reovim_base::libc_ext::fclose;
use reovim_base::upcalls::os_time_secs as os_time;
use std::collections::HashSet;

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
use wordtree::store_word as store;
/// Safe Rust equivalent of `xstrlcpy(dst, src, MAXWLEN)` into a fixed buffer.
fn copy_cstr_buf(dst: &mut [u8], src: &[u8]) {
    if dst.is_empty() {
        return;
    }
    let n = src.len().min(dst.len() - 1);
    dst[..n].copy_from_slice(&src[..n]);
    dst[n] = 0;
}
/// Safe Rust equivalent of `xstrlcat(dst, src, MAXWLEN)` into a NUL-terminated fixed buffer.
fn append_cstr_buf(dst: &mut [u8], src: &[u8]) {
    if dst.is_empty() {
        return;
    }
    let used = dst.iter().position(|&b| b == 0).unwrap_or(dst.len() - 1);
    let n = src.len().min(dst.len() - 1 - used);
    dst[used..used + n].copy_from_slice(&src[..n]);
    dst[used + n] = 0;
}
/// Pure Safe Rust builder for a NUL-terminated fixed-size affix hash key (`AH_KEY_LEN` bytes).
pub fn make_affix_key(bytes: &[u8]) -> [u8; AH_KEY_LEN] {
    let mut key = [0u8; AH_KEY_LEN];
    let n = bytes.len().min(AH_KEY_LEN - 1);
    key[..n].copy_from_slice(&bytes[..n]);
    key
}
fn affix_flags(affile: &AffFile, afflist: &[u8]) -> i32 {
    let has = |flag: u32| flag != 0 && affix::in_list_bytes(affile.flagtype, afflist, flag);
    let mut flags = 0;
    if has(affile.keepcase) {
        flags |= WF_KEEPCAP | WF_FIXCAP;
    }
    if has(affile.rare) {
        flags |= WF_RARE;
    }
    if has(affile.bad) {
        flags |= WF_BANNED;
    }
    if has(affile.needcomp) {
        flags |= WF_NEEDCOMP;
    }
    if has(affile.comproot) {
        flags |= WF_COMPROOT;
    }
    if has(affile.nosuggest) {
        flags |= WF_NOSUGGEST;
    }
    flags
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum AffTable {
    Pref,
    Suff,
}

/// Collect into `out` the IDs of the postponed prefixes or (when `compound`) the compound
/// flags that appear in `afflist`. Returns the number of IDs stored.
fn id_list_bytes(affile: &AffFile, afflist: &[u8], out: &mut [u8], compound: bool) -> usize {
    let mut cnt = 0usize;
    let mut i = 0usize;
    while i < afflist.len() {
        let (flag, consumed) = affix::parse_affix_flag_item(affile.flagtype, &afflist[i..]);
        let end = (i + consumed).min(afflist.len());
        if flag != 0 {
            let raw = &afflist[i..end];
            let key = &raw[..raw.len().min(AH_KEY_LEN - 1)];
            let id_opt = if compound {
                affile.comp.get(key).copied()
            } else {
                affile.pref.get(key).map(|ah| ah.new_id)
            };
            if let Some(id) = id_opt
                && (compound || id != 0)
            {
                out[cnt] = id as u8;
                cnt += 1;
            }
        }
        i = end;
        if affile.flagtype == AFT_NUM && i < afflist.len() && afflist[i] == b',' {
            i += 1;
        }
    }
    out[cnt] = 0;
    cnt
}
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
unsafe fn aff_word(
    spin: &mut SpellInfo,
    word: *mut u8,
    afflist: &[u8],
    affile: &AffFile,
    table: AffTable,
    combine_pref: bool,
    condit: i32,
    flags: i32,
    pfxlist: *mut u8,
    pfxlen: i32,
) -> i32 {
    // SAFETY: `word` and `pfxlist` obey the spell wordfile builder contract.
    unsafe {
        let mut newword = [0u8; MAXWLEN];
        let mut retval = OK;
        let mut store_afflist = [0u8; MAXWLEN];
        let mut pfx_pfxlist = [0u8; MAXWLEN];
        let wordlen = strlen(word);
        let flagtype = affile.flagtype;
        let has_compflags = spin.compflags.is_some();
        let region = spin.region;

        let afflist_bytes = afflist;
        let word_bytes = CStr::from_ptr(word.cast()).to_bytes();
        let map = match table {
            AffTable::Pref => &affile.pref,
            AffTable::Suff => &affile.suff,
        };
        for ah in map.values() {
            if retval != OK {
                break;
            }
            // The affix must be allowed to combine and the word must have its flag.
            if !((condit & CONDIT_COMB == 0 || ah.combine != 0)
                && affix::in_list_bytes(flagtype, afflist_bytes, ah.flag))
            {
                continue;
            }
            for e in ah.entries.iter().rev() {
                // Skip a postponed prefix (no chop string and no flags), a chop string that
                // is not shorter than the word, a condition that does not match and, for a
                // circumfix, a second affix that lacks or has the CIRCUMFIX flag as required.
                let mut prog = e.prog.get();
                let cond_matches = prog.is_null() || {
                    let matched = regex_exec_program((&raw mut prog).cast(), false, word, 0);
                    e.prog.set(prog);
                    matched
                };
                if !((combine_pref
                    || affile.pfxpostpone == 0
                    || e.chop.is_some()
                    || e.flags.is_some())
                    && e.chop.as_deref().is_none_or(|c| c.len() < wordlen)
                    && cond_matches
                    && ((condit & CONDIT_CFIX == 0)
                        == (condit & CONDIT_AFF == 0
                            || e.flags.as_deref().is_none_or(|f| {
                                !affix::in_list_bytes(flagtype, f, affile.circumfix)
                            }))))
                {
                    continue;
                }

                // Match. Remove the chop and add the affix.
                if !combine_pref {
                    // prefix: chop/add at the start of the word
                    if let Some(add) = e.add.as_deref() {
                        copy_cstr_buf(&mut newword, add);
                    } else {
                        newword[0] = 0;
                    }
                    let mut p = word.cast_const();
                    if let Some(chop) = e.chop.as_deref() {
                        let mut i = utf8_char_count(chop);
                        while i > 0 {
                            p = p.add(utfc_ptr2len(p) as usize);
                            i -= 1;
                        }
                    }
                    append_cstr_buf(&mut newword, CStr::from_ptr(p.cast()).to_bytes());
                } else {
                    // suffix: chop/add at the end of the word
                    copy_cstr_buf(&mut newword, word_bytes);
                    if let Some(chop) = e.chop.as_deref() {
                        let base = newword.as_mut_ptr();
                        let mut p = base.add(strlen(base));
                        let mut i = utf8_char_count(chop);
                        while i > 0 {
                            p = p.sub(utf_head_off(base, p.sub(1)) as usize + 1);
                            i -= 1;
                        }
                        *p = 0;
                    }
                    if let Some(add) = e.add.as_deref() {
                        append_cstr_buf(&mut newword, add);
                    }
                }

                let mut use_flags = flags;
                let mut use_pfxlist = pfxlist;
                let mut use_pfxlen = pfxlen;
                let mut need_affix = false;
                let mut use_condit = condit | CONDIT_COMB | CONDIT_AFF;
                if let Some(eflags) = e.flags.as_deref() {
                    // Extra flags from the affix line.
                    use_flags |= affix_flags(affile, eflags);
                    if affile.needaffix != 0
                        && affix::in_list_bytes(flagtype, eflags, affile.needaffix)
                    {
                        need_affix = true;
                    }
                    // With CIRCUMFIX a second affix is required when this is the first one.
                    if affile.circumfix != 0
                        && affix::in_list_bytes(flagtype, eflags, affile.circumfix)
                    {
                        use_condit |= CONDIT_CFIX;
                        if condit & CONDIT_CFIX == 0 {
                            need_affix = true;
                        }
                    }

                    if affile.pfxpostpone != 0 || has_compflags {
                        // Prefix IDs from the affix line, then the ones of the word.
                        use_pfxlen = if affile.pfxpostpone != 0 {
                            id_list_bytes(affile, eflags, &mut store_afflist, false) as i32
                        } else {
                            0
                        };
                        let list = store_afflist.as_mut_ptr();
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
                        let comp_off = use_pfxlen as usize;
                        if has_compflags {
                            id_list_bytes(affile, eflags, &mut store_afflist[comp_off..], true);
                        } else {
                            store_afflist[comp_off] = 0;
                        }
                        let comp = store_afflist.as_mut_ptr().add(comp_off);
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
                if !use_pfxlist.is_null() && e.compforbid != 0 {
                    ptr::copy(use_pfxlist, pfx_pfxlist.as_mut_ptr(), use_pfxlen as usize);
                    pfx_pfxlist[use_pfxlen as usize] = 0;
                    use_pfxlist = pfx_pfxlist.as_mut_ptr();
                }

                // With postponed prefixes the word must be marked as having an affix.
                let prefroot = spin.prefroot;
                if prefroot.is_some_and(|r| spin.arena.node(r).sibling.is_some()) {
                    use_flags |= WF_HAS_AFF;
                    // A non-combining affix drops the prefix IDs, keeps the compound IDs.
                    if ah.combine == 0 && !use_pfxlist.is_null() {
                        use_pfxlist = use_pfxlist.add(use_pfxlen as usize);
                    }
                }

                // Without COMPOUNDPERMITFLAG compounding is not allowed on the affix side.
                if has_compflags && e.comppermit == 0 {
                    use_flags |= if !combine_pref {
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
                    && let Some(eflags) = e.flags.as_deref()
                    && aff_word(
                        spin,
                        new,
                        eflags,
                        affile,
                        AffTable::Suff,
                        combine_pref,
                        use_condit & if !combine_pref { !0 } else { !CONDIT_SUF },
                        use_flags,
                        use_pfxlist,
                        pfxlen,
                    ) == FAIL
                {
                    retval = FAIL;
                }

                // A combining suffix: also apply the prefixes of the word and of the affix.
                if combine_pref
                    && ah.combine != 0
                    && (aff_word(
                        spin,
                        new,
                        afflist,
                        affile,
                        AffTable::Pref,
                        false,
                        use_condit,
                        use_flags,
                        use_pfxlist,
                        pfxlen,
                    ) == FAIL
                        || e.flags.as_deref().is_some_and(|eflags| {
                            aff_word(
                                spin,
                                new,
                                eflags,
                                affile,
                                AffTable::Pref,
                                false,
                                use_condit,
                                use_flags,
                                use_pfxlist,
                                pfxlen,
                            ) == FAIL
                        }))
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
pub unsafe fn read_dic(spin: &mut SpellInfo, fname: *const u8, affile: &AffFile) -> i32 {
    // SAFETY: Caller guarantees `fname` is NUL-terminated.
    unsafe {
        let mut line = [0u8; MAXLINELEN];
        let mut store_afflist = [0u8; MAXWLEN];
        let mut lnum = 1i32;
        let mut non_ascii = 0i32;
        let mut retval = OK;
        let mut duplicate = 0i32;
        let mut last_msg_time = 0u64;
        let ascii = spin.ascii;

        let fd = os_fopen(fname, c"r".as_ptr().cast());
        if fd.is_null() {
            message(M_NOTOPEN, fname, 0, ptr::null(), 0);
            return FAIL;
        }
        // Safe Rust set used to detect duplicated words.
        let mut seen: HashSet<Vec<u8>> = HashSet::new();

        let mut msg = b"Reading dictionary file ".to_vec();
        msg.extend_from_slice(core::ffi::CStr::from_ptr(fname.cast()).to_bytes());
        msg.extend_from_slice(b"...\0");
        crate::spell_sugfile::say(spin, msg.as_ptr());
        // Start with a message for the first line.
        spin.msg_count = 999_999;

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
            if spin.conv_slot.conv_kind != 0 {
                pc = reovim_spell_affix_convert(spin.conv_slot.as_spin_ptr(), line.as_mut_ptr());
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
            if ascii && affix::has_non_ascii_byte(CStr::from_ptr(w.cast()).to_bytes()) {
                non_ascii += 1;
                free_pc();
                continue;
            }

            // This takes time, print a message every 10000 words, but not more often than
            // once per second.
            if spin.verbose && spin.msg_count > 10000 {
                spin.msg_count = 0;
                if os_time() > last_msg_time {
                    last_msg_time = os_time();
                    let count = spin.foldwcount + spin.keepwcount;
                    reovim_spell_wordfile_progress(lnum, count, w);
                }
            }

            // Store the word in the set to detect duplicates.
            let word_bytes = CStr::from_ptr(w.cast()).to_bytes();
            if !seen.insert(word_bytes.to_vec()) {
                if *reovim_upcall_l2_undo_global_ptr(4).cast::<i64>() > 0 {
                    message(M_DUPLICATE, fname, lnum, w, 0);
                } else if duplicate == 0 {
                    message(M_FIRST_DUPLICATE, fname, lnum, w, 0);
                }
                duplicate += 1;
            }

            let mut flags = 0;
            store_afflist[0] = 0;
            let mut pfxlen = 0;
            let mut need_affix = false;
            if !afflist.is_null() {
                let afflist_bytes = CStr::from_ptr(afflist.cast()).to_bytes();
                // Extract flags from the affix list.
                flags |= affix_flags(affile, afflist_bytes);
                if affile.needaffix != 0
                    && affix::in_list_bytes(affile.flagtype, afflist_bytes, affile.needaffix)
                {
                    need_affix = true;
                }
                // The affix list holds the postponed prefix IDs, then the compound IDs.
                if affile.pfxpostpone != 0 {
                    pfxlen = id_list_bytes(affile, afflist_bytes, &mut store_afflist, false) as i32;
                }
                if spin.compflags.is_some() {
                    id_list_bytes(
                        affile,
                        afflist_bytes,
                        &mut store_afflist[pfxlen as usize..],
                        true,
                    );
                }
            }
            let list = store_afflist.as_mut_ptr();

            // Add the word to the word tree(s).
            let region = spin.region;
            if store(spin, w, flags, region, list, need_affix) == FAIL {
                retval = FAIL;
            }

            if !afflist.is_null() {
                let afflist_bytes = CStr::from_ptr(afflist.cast()).to_bytes();
                // Find all matching suffixes and add the resulting words, with the matching
                // prefixes combined.
                if aff_word(
                    spin,
                    w,
                    afflist_bytes,
                    affile,
                    AffTable::Suff,
                    true,
                    CONDIT_SUF,
                    flags,
                    list,
                    pfxlen,
                ) == FAIL
                {
                    retval = FAIL;
                }
                // Find all matching prefixes and add the resulting words.
                if aff_word(
                    spin,
                    w,
                    afflist_bytes,
                    affile,
                    AffTable::Pref,
                    false,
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
        fclose(fd);
        retval
    }
}
#[allow(clippy::too_many_lines)]
pub unsafe fn read_words(spin: &mut SpellInfo, fname: *const u8) -> i32 {
    // SAFETY: Caller guarantees `fname` is NUL-terminated.
    unsafe {
        let mut lnum = 0i32;
        let mut rline = [0u8; MAXLINELEN];
        let mut pc: *mut u8 = ptr::null_mut();
        let mut retval = OK;
        let mut did_word = false;
        let mut non_ascii = 0i32;
        let ascii = spin.ascii;

        let fd = os_fopen(fname, c"r".as_ptr().cast());
        if fd.is_null() {
            message(M_NOTOPEN, fname, 0, ptr::null(), 0);
            return FAIL;
        }
        let mut msg = b"Reading word file ".to_vec();
        msg.extend_from_slice(core::ffi::CStr::from_ptr(fname.cast()).to_bytes());
        msg.extend_from_slice(b"...\0");
        crate::spell_sugfile::say(spin, msg.as_ptr());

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
            if spin.conv_slot.conv_kind != 0 {
                pc = reovim_spell_affix_convert(spin.conv_slot.as_spin_ptr(), rline.as_mut_ptr());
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
                    if spin.conv_slot.conv_kind != 0 {
                        message(M_ENCODING_DUPLICATE, fname, lnum, line.sub(1), 0);
                    } else if did_word {
                        message(M_ENCODING_LATE, fname, lnum, line.sub(1), 0);
                    } else {
                        // Set up conversion from the file's encoding to 'encoding'.
                        line = line.add(9);
                        let enc = enc_canonize(line);
                        if !ascii
                            && reovim_spell_affix_conv_setup_failed(
                                spin.conv_slot.as_spin_ptr(),
                                enc,
                            )
                        {
                            message(M_ENCODING_UNSUPPORTED, fname, 0, line, 0);
                        }
                        allocation::reovim_xfree(enc.cast());
                        spin.conv_slot.conv_fail = true;
                    }
                    continue;
                }
                if crate::spell_suggest_drive::bytes(line).starts_with(b"regions=") {
                    if spin.region_count > 1 {
                        message(M_REGIONS_DUPLICATE, fname, lnum, line, 0);
                    } else {
                        line = line.add(8);
                        let len = strlen(line);
                        if len > MAXREGIONS * 2 {
                            message(M_REGIONS_TOO_MANY, fname, lnum, line, 0);
                        } else {
                            spin.region_count = len as i32 / 2;
                            ptr::copy_nonoverlapping(line, spin.region_name.as_mut_ptr(), len + 1);
                            // Adjust the mask for a word valid in all regions.
                            spin.region = (1 << spin.region_count) - 1;
                        }
                    }
                    continue;
                }
                message(M_SLASH_IGNORED, fname, lnum, line.sub(1), 0);
                continue;
            }

            let mut flags = 0;
            let mut regionmask = spin.region;

            // Check for flags and region after a slash.
            let line_bytes = CStr::from_ptr(line.cast()).to_bytes();
            if let Some(slash_idx) = find_wordfile_slash(line_bytes) {
                let p = line.add(slash_idx);
                *p = 0;
                let suffix_ptr = p.add(1);
                let suffix = &line_bytes[slash_idx + 1..];
                let parsed = parse_wordfile_slash_flags(suffix, regionmask, spin.region_count);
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
            if ascii && affix::has_non_ascii_byte(CStr::from_ptr(line.cast()).to_bytes()) {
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
            crate::spell_sugfile::say(spin, msg.as_ptr());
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

        let mut buf = [0u8; 8];
        super::copy_cstr_buf(&mut buf, b"un");
        super::append_cstr_buf(&mut buf, b"baking");
        assert_eq!(&buf, b"unbakin\0");

        assert!(super::affix::in_list_bytes(0, b"KR", u32::from(b'K')));
        assert!(super::affix::in_list_bytes(0, b"KR", u32::from(b'R')));
        assert!(!super::affix::in_list_bytes(0, b"KR", u32::from(b'B')));
        assert!(super::affix::in_list_bytes(3, b"12,345,7", 345));
        assert!(!super::affix::in_list_bytes(3, b"12,345,7", 34));
    }
}
