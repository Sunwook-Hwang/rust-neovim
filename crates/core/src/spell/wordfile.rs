//! Dictionary (.dic) and word-list readers for building spell files, including the generation
//! of affixed words. Words go into the Native-visible word tree; nothing is cached across calls.
use super::affix::{
    self, AFT_NUM, AH_KEY_LEN, AffEntry, AffFile, AffHeader, AffixHost, CompItem, MAXLINELEN,
    MAXWLEN, strlen,
};
use super::wordtree::{self, Node, at};
use crate::hashtab::{self, HashTable};
use core::{ffi::c_void, mem, ptr};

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

#[repr(C)]
pub struct WordFileHost {
    pub affix: *const AffixHost,
    pub reading_dic: unsafe extern "C-unwind" fn(*mut c_void, *const u8),
    pub reading_words: unsafe extern "C-unwind" fn(*mut c_void, *const u8),
    pub progress: unsafe extern "C-unwind" fn(i32, i32, *const u8),
    pub ignored: unsafe extern "C-unwind" fn(*mut c_void, i32),
    pub region: usize,
    pub region_count: usize,
    pub region_name: usize,
}
unsafe fn dict(h: &WordFileHost) -> &super::dictionary::DictionaryHost {
    unsafe { &*(*(*(*(*h.affix).tree).read).language).dictionary }
}
unsafe fn chars(h: &WordFileHost) -> &super::characters::CharacterHost {
    unsafe { &*dict(h).characters }
}
unsafe fn mb_charlen(mut s: *const u8) -> i32 {
    unsafe {
        if s.is_null() {
            return 0;
        }
        let mut count = 0;
        while *s != 0 {
            let l = crate::utf8::reovim_utf_ptr2len(s);
            s = s.add(l.max(1) as usize);
            count += 1;
        }
        count
    }
}
unsafe fn message(
    h: &WordFileHost,
    kind: i32,
    fname: *const u8,
    lnum: i32,
    text: *const u8,
    count: i32,
) {
    use crate::message::{FormatArg, semsg_fmt, smsg_fmt};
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
                let enc = *chars(h).encoding;
                smsg_fmt(
                    0,
                    c"Conversion in %s not supported: from %s to %s"
                        .as_ptr()
                        .cast(),
                    &[s(fname), s(text), s(enc)],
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
unsafe fn store(
    h: &WordFileHost,
    spin: *mut c_void,
    word: *mut u8,
    flags: i32,
    region: i32,
    pfxlist: *const u8,
    need_affix: bool,
) -> i32 {
    unsafe {
        wordtree::reovim_spell_tree_store_word(
            spin,
            word,
            flags,
            region,
            pfxlist,
            need_affix,
            (*h.affix).tree,
        )
    }
}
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
/// The affix-name key of the item between `from` and `to`. The Native buffer has AH_KEY_LEN
/// bytes and a longer flag text overflows it there; keep the copy inside the buffer.
unsafe fn key_of(from: *const u8, to: *const u8) -> [u8; AH_KEY_LEN] {
    unsafe {
        let mut key = [0u8; AH_KEY_LEN];
        let n = (to.offset_from(from) as usize).min(AH_KEY_LEN - 1);
        ptr::copy_nonoverlapping(from, key.as_mut_ptr(), n);
        key
    }
}
unsafe fn affix_flags(a: &AffixHost, affile: *mut AffFile, afflist: *mut u8) -> i32 {
    unsafe {
        let has = |flag: u32| flag != 0 && affix::in_list(a, (*affile).flagtype, afflist, flag);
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
unsafe fn id_list(
    a: &AffixHost,
    affile: *mut AffFile,
    afflist: *mut u8,
    out: *mut u8,
    compound: bool,
) -> i32 {
    unsafe {
        let t = &*a.tree;
        let mut cnt = 0usize;
        let mut p = afflist;
        while *p != 0 {
            let prevp = p;
            if affix::get_item(a, (*affile).flagtype, &mut p) != 0 {
                let key = key_of(prevp, p);
                let table = if compound {
                    &(*affile).comp
                } else {
                    &(*affile).pref
                };
                let hi = affix::hash_find(table, key.as_ptr(), t.removed);
                if !affix::empty(t, hi) {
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
    h: &WordFileHost,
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
        let a = &*h.affix;
        let t = &*a.tree;
        let mut newword = [0u8; MAXWLEN];
        let mut retval = OK;
        let mut store_afflist = [0u8; MAXWLEN];
        let mut pfx_pfxlist = [0u8; MAXWLEN];
        let wordlen = strlen(word);
        let flagtype = (*affile).flagtype;
        let has_compflags = !(*at::<*mut u8>(spin, a.compflags)).is_null();
        let region = *at::<i32>(spin, h.region);

        let mut todo = (*ht).used as i32;
        let mut hi = (*ht).array;
        while todo > 0 && retval == OK {
            if affix::empty(t, hi) {
                hi = hi.add(1);
                continue;
            }
            todo -= 1;
            let ah: *mut AffHeader = (*hi).key.cast_mut().cast();
            hi = hi.add(1);

            // The affix must be allowed to combine and the word must have its flag.
            if !((condit & CONDIT_COMB == 0 || (*ah).combine != 0)
                && affix::in_list(a, flagtype, afflist, (*ah).flag))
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
                        || crate::regex::boundaries::reovim_regex_exec_program(
                            (&raw mut (*e).prog).cast(),
                            false,
                            word,
                            0,
                            dict(h).regex,
                        ))
                    && ((condit & CONDIT_CFIX == 0)
                        == (condit & CONDIT_AFF == 0
                            || (*e).flags.is_null()
                            || !affix::in_list(a, flagtype, (*e).flags, (*affile).circumfix))))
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
                            p = p.add(crate::grapheme::utfc_ptr2len(p) as usize);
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
                            p = p.sub(
                                crate::value::mbyte::reovim_utf_head_off(
                                    base,
                                    p.sub(1),
                                    chars(h).mbyte,
                                ) as usize
                                    + 1,
                            );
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
                    use_flags |= affix_flags(a, affile, (*e).flags);
                    if (*affile).needaffix != 0
                        && affix::in_list(a, flagtype, (*e).flags, (*affile).needaffix)
                    {
                        need_affix = true;
                    }
                    // With CIRCUMFIX a second affix is required when this is the first one.
                    if (*affile).circumfix != 0
                        && affix::in_list(a, flagtype, (*e).flags, (*affile).circumfix)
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
                            id_list(a, affile, (*e).flags, list, false)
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
                            id_list(a, affile, (*e).flags, comp, true);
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
                let prefroot = *at::<*mut Node>(spin, a.prefroot);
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
                if store(h, spin, new, use_flags, region, use_pfxlist, need_affix) == FAIL {
                    retval = FAIL;
                }

                // A suffix with flags: apply the suffixes those flags name as well.
                if condit & CONDIT_SUF != 0
                    && !(*e).flags.is_null()
                    && aff_word(
                        h,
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
                        h,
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
                                h,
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
pub(super) unsafe fn read_dic(
    h: &WordFileHost,
    spin: *mut c_void,
    fname: *const u8,
    affile: *mut AffFile,
) -> i32 {
    unsafe {
        let a = &*h.affix;
        let t = &*a.tree;
        let allocator = (*(*(*t.read).language).dictionary).allocation;
        let mut line = [0u8; MAXLINELEN];
        let mut store_afflist = [0u8; MAXWLEN];
        let mut lnum = 1i32;
        let mut non_ascii = 0i32;
        let mut retval = OK;
        let mut duplicate = 0i32;
        let mut last_msg_time = 0u64;
        let ascii = *at::<i32>(spin, a.ascii) != 0;

        let fd = crate::filesystem::reovim_os_fopen(fname, c"r".as_ptr().cast());
        if fd.is_null() {
            message(h, M_NOTOPEN, fname, 0, ptr::null(), 0);
            return FAIL;
        }
        // The hashtable is only used to detect duplicated words.
        let mut ht = mem::MaybeUninit::<HashTable>::uninit();
        hashtab::reovim_hash_init(ht.as_mut_ptr());
        let ht = ht.as_mut_ptr();

        (h.reading_dic)(spin, fname);
        // Start with a message for the first line.
        let msg_count: *mut i32 = at(spin, t.msg_count);
        *msg_count = 999_999;

        // The first line is the word count, which is not used.
        let mut first = line.as_ptr();
        let missing = crate::fileio::vim_fgets(line.as_mut_ptr(), MAXLINELEN as i32, fd);
        if !missing {
            while *first == b' ' || *first == b'\t' {
                first = first.add(1);
            }
        }
        if missing || !(*first).is_ascii_digit() {
            message(h, M_NO_COUNT, fname, 0, ptr::null(), 0);
        }

        // The words themselves: "word/flags". Every word is stored, also when it has affixes.
        while !crate::fileio::vim_fgets(line.as_mut_ptr(), MAXLINELEN as i32, fd) && !*t.got_int {
            crate::input::os::reovim_line_breakcheck(crate::runtime::os_input_host());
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
            if (a.conv_active)(spin) {
                pc = (a.convert)(spin, line.as_mut_ptr());
                if pc.is_null() {
                    message(h, M_DIC_CONVERSION, fname, lnum, line.as_ptr(), 0);
                    continue;
                }
                w = pc;
            } else {
                pc = ptr::null_mut();
                w = line.as_mut_ptr();
            }
            let free_pc = || allocation_free(pc, allocator);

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
                p = p.add(crate::grapheme::utfc_ptr2len(p) as usize);
            }

            // Skip non-ASCII words when "ascii" is set.
            if ascii && affix::non_ascii(w) {
                non_ascii += 1;
                free_pc();
                continue;
            }

            // This takes time, print a message every 10000 words, but not more often than
            // once per second.
            if *at::<i32>(spin, t.verbose_flag) != 0 && *msg_count > 10000 {
                *msg_count = 0;
                if crate::os_time::reovim_os_time() > last_msg_time {
                    last_msg_time = crate::os_time::reovim_os_time();
                    let count = *at::<i32>(spin, t.foldwcount) + *at::<i32>(spin, t.keepwcount);
                    (h.progress)(lnum, count, w);
                }
            }

            // Store the word in the hashtable to be able to find duplicates.
            let dw = affix::save(t, spin, w);
            let hash = crate::reovim_hash_hash(dw);
            let hi = hashtab::reovim_hash_lookup(
                (*ht).array,
                (*ht).mask,
                dw,
                strlen(dw),
                hash,
                t.removed,
            );
            if affix::empty(t, hi) {
                hashtab::reovim_hash_add_item_full(ht, hi, dw, hash, dict(h).hashes);
            } else {
                if *t.verbose > 0 {
                    message(h, M_DUPLICATE, fname, lnum, dw, 0);
                } else if duplicate == 0 {
                    message(h, M_FIRST_DUPLICATE, fname, lnum, dw, 0);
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
                flags |= affix_flags(a, affile, afflist);
                if (*affile).needaffix != 0
                    && affix::in_list(a, (*affile).flagtype, afflist, (*affile).needaffix)
                {
                    need_affix = true;
                }
                // The affix list holds the postponed prefix IDs, then the compound IDs.
                if (*affile).pfxpostpone != 0 {
                    pfxlen = id_list(a, affile, afflist, list, false);
                }
                if !(*at::<*mut u8>(spin, a.compflags)).is_null() {
                    id_list(a, affile, afflist, list.add(pfxlen as usize), true);
                }
            }

            // Add the word to the word tree(s).
            let region = *at::<i32>(spin, h.region);
            if store(h, spin, dw, flags, region, list, need_affix) == FAIL {
                retval = FAIL;
            }

            if !afflist.is_null() {
                let suff = ptr::addr_of_mut!((*affile).suff);
                let pref = ptr::addr_of_mut!((*affile).pref);
                // Find all matching suffixes and add the resulting words, with the matching
                // prefixes combined.
                if aff_word(
                    h, spin, dw, afflist, affile, suff, pref, CONDIT_SUF, flags, list, pfxlen,
                ) == FAIL
                {
                    retval = FAIL;
                }
                // Find all matching prefixes and add the resulting words.
                if aff_word(
                    h,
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
            message(h, M_DUPLICATE_TOTAL, fname, 0, ptr::null(), duplicate);
        }
        if ascii && non_ascii > 0 {
            message(h, M_NON_ASCII_TOTAL, fname, 0, ptr::null(), non_ascii);
        }
        hashtab::reovim_hash_clear(ht, dict(h).hashes);
        super::file_read::close_file(fd);
        retval
    }
}
unsafe fn allocation_free(p: *mut u8, allocator: *const crate::allocation::AllocationHost) {
    unsafe { crate::allocation::reovim_xfree(p.cast(), allocator) }
}
unsafe fn starts(s: *const u8, prefix: &[u8]) -> bool {
    unsafe { prefix.iter().enumerate().all(|(i, c)| *s.add(i) == *c) }
}
#[allow(clippy::too_many_lines)]
pub(super) unsafe fn read_words(h: &WordFileHost, spin: *mut c_void, fname: *const u8) -> i32 {
    unsafe {
        let a = &*h.affix;
        let t = &*a.tree;
        let allocator = (*(*(*t.read).language).dictionary).allocation;
        let mut lnum = 0i32;
        let mut rline = [0u8; MAXLINELEN];
        let mut pc: *mut u8 = ptr::null_mut();
        let mut retval = OK;
        let mut did_word = false;
        let mut non_ascii = 0i32;
        let ascii = *at::<i32>(spin, a.ascii) != 0;
        let region: *mut i32 = at(spin, h.region);
        let region_count: *mut i32 = at(spin, h.region_count);

        let fd = crate::filesystem::reovim_os_fopen(fname, c"r".as_ptr().cast());
        if fd.is_null() {
            message(h, M_NOTOPEN, fname, 0, ptr::null(), 0);
            return FAIL;
        }
        (h.reading_words)(spin, fname);

        while !crate::fileio::vim_fgets(rline.as_mut_ptr(), MAXLINELEN as i32, fd) && !*t.got_int {
            crate::input::os::reovim_line_breakcheck(crate::runtime::os_input_host());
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
            allocation_free(pc, allocator);
            let mut line;
            if (a.conv_active)(spin) {
                pc = (a.convert)(spin, rline.as_mut_ptr());
                if pc.is_null() {
                    message(h, M_WORD_CONVERSION, fname, lnum, rline.as_ptr(), 0);
                    continue;
                }
                line = pc;
            } else {
                pc = ptr::null_mut();
                line = rline.as_mut_ptr();
            }

            if *line == b'/' {
                line = line.add(1);
                if starts(line, b"encoding=") {
                    if (a.conv_active)(spin) {
                        message(h, M_ENCODING_DUPLICATE, fname, lnum, line.sub(1), 0);
                    } else if did_word {
                        message(h, M_ENCODING_LATE, fname, lnum, line.sub(1), 0);
                    } else {
                        // Set up conversion from the file's encoding to 'encoding'.
                        line = line.add(9);
                        let enc = crate::value::mbyte::reovim_enc_canonize(line, chars(h).mbyte);
                        if !ascii && (a.conv_setup_failed)(spin, enc) {
                            message(h, M_ENCODING_UNSUPPORTED, fname, 0, line, 0);
                        }
                        allocation_free(enc, allocator);
                        (a.conv_fail)(spin);
                    }
                    continue;
                }
                if starts(line, b"regions=") {
                    if *region_count > 1 {
                        message(h, M_REGIONS_DUPLICATE, fname, lnum, line, 0);
                    } else {
                        line = line.add(8);
                        let len = strlen(line);
                        if len > MAXREGIONS * 2 {
                            message(h, M_REGIONS_TOO_MANY, fname, lnum, line, 0);
                        } else {
                            *region_count = len as i32 / 2;
                            ptr::copy_nonoverlapping(line, at(spin, h.region_name), len + 1);
                            // Adjust the mask for a word valid in all regions.
                            *region = (1 << *region_count) - 1;
                        }
                    }
                    continue;
                }
                message(h, M_SLASH_IGNORED, fname, lnum, line.sub(1), 0);
                continue;
            }

            let mut flags = 0;
            let mut regionmask = *region;

            // Check for flags and region after a slash.
            let mut p = crate::text_unicode::reovim_text_strchr(line, i32::from(b'/'));
            if !p.is_null() {
                *p = 0;
                p = p.add(1);
                while *p != 0 {
                    if *p == b'=' {
                        flags |= WF_KEEPCAP | WF_FIXCAP;
                    } else if *p == b'!' {
                        flags |= WF_BANNED;
                    } else if *p == b'?' {
                        flags |= WF_RARE;
                    } else if (*p).is_ascii_digit() {
                        // The first region number resets the mask to no regions.
                        if flags & WF_REGION == 0 {
                            regionmask = 0;
                        }
                        flags |= WF_REGION;
                        let nr = i32::from(*p - b'0');
                        if nr == 0 || nr > *region_count {
                            message(h, M_REGION_NUMBER, fname, lnum, p, 0);
                            break;
                        }
                        regionmask |= 1 << (nr - 1);
                    } else {
                        message(h, M_FLAGS, fname, lnum, p, 0);
                        break;
                    }
                    p = p.add(1);
                }
            }

            // Skip non-ASCII words when "ascii" is set.
            if ascii && affix::non_ascii(line) {
                non_ascii += 1;
                continue;
            }

            // Normal word: store it.
            if store(h, spin, line, flags, regionmask, ptr::null(), false) == FAIL {
                retval = FAIL;
                break;
            }
            did_word = true;
        }

        allocation_free(pc, allocator);
        super::file_read::close_file(fd);
        if ascii && non_ascii > 0 {
            (h.ignored)(spin, non_ascii);
        }
        retval
    }
}

/// # Safety
/// Arguments and Host satisfy the pinned Native dictionary reader contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_spell_wordfile_read_dic(
    spin: *mut c_void,
    fname: *const u8,
    affile: *mut AffFile,
    host: *const WordFileHost,
) -> i32 {
    unsafe { read_dic(&*host, spin, fname, affile) }
}
/// # Safety
/// `affile` is a live affix record and `afflist` a NUL-terminated flag list.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_wordfile_affix_flags(
    affile: *mut AffFile,
    afflist: *mut u8,
    host: *const WordFileHost,
) -> i32 {
    unsafe { affix_flags(&*(*host).affix, affile, afflist) }
}
/// # Safety
/// `store_afflist` has room for every ID in `afflist` plus a NUL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_wordfile_pfxlist(
    affile: *mut AffFile,
    afflist: *mut u8,
    store_afflist: *mut u8,
    host: *const WordFileHost,
) -> i32 {
    unsafe { id_list(&*(*host).affix, affile, afflist, store_afflist, false) }
}
/// # Safety
/// `store_afflist` has room for every ID in `afflist` plus a NUL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_wordfile_compflags(
    affile: *mut AffFile,
    afflist: *mut u8,
    store_afflist: *mut u8,
    host: *const WordFileHost,
) {
    unsafe {
        id_list(&*(*host).affix, affile, afflist, store_afflist, true);
    }
}
/// # Safety
/// Arguments and Host satisfy the pinned Native dictionary reader contract.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn reovim_spell_wordfile_aff_word(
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
    host: *const WordFileHost,
) -> i32 {
    unsafe {
        aff_word(
            &*host, spin, word, afflist, affile, ht, xht, condit, flags, pfxlist, pfxlen,
        )
    }
}
/// # Safety
/// Arguments and Host satisfy the pinned Native word-list reader contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_spell_wordfile_read_words(
    spin: *mut c_void,
    fname: *const u8,
    host: *const WordFileHost,
) -> i32 {
    unsafe { read_words(&*host, spin, fname) }
}
