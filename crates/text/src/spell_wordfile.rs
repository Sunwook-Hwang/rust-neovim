//! Dictionary (.dic) and word-list readers for building spell files, including the generation
//! of affixed words. Words go into the Native-visible word tree; nothing is cached across calls.
use crate::regex_engine::boundaries::reovim_regex_exec_program as regex_exec_program;
use crate::spell_affix::{self as affix, AFT_NUM, AH_KEY_LEN, AffFile, MAXLINELEN, MAXWLEN};
use crate::spell_characters as characters;
use crate::spell_models::SpellInfo;
use crate::spell_wordtree as wordtree;
use crate::upcalls::{
    reovim_upcall_l2_undo_global_ptr, reovim_upcall_l3_enc_canonize as enc_canonize,
    reovim_upcall_l3_os_fopen as os_fopen,
    reovim_upcall_l3_spell_affix_conv_setup_failed as reovim_spell_affix_conv_setup_failed,
    reovim_upcall_l3_spell_affix_convert as reovim_spell_affix_convert,
    reovim_upcall_l3_spell_wordfile_progress as reovim_spell_wordfile_progress,
    reovim_upcall_l3_vim_fgets as vim_fgets,
    reovim_upcall_l5i_os_line_breakcheck as line_breakcheck,
};
use core::ffi::{CStr, c_void};
use reovim_base::allocation;
use reovim_base::libc_ext::fclose;
use reovim_base::upcalls::os_time_secs as os_time;
use std::collections::HashSet;
use wordtree::store_word as store;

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

/// Diagnostic message kinds emitted while reading `.dic` and word-list files.
#[derive(Clone, Copy)]
enum MessageKind {
    NotOpen,
    NoCount,
    DicConversion,
    Duplicate,
    FirstDuplicate,
    DuplicateTotal,
    NonAsciiTotal,
    WordConversion,
    EncodingDuplicate,
    EncodingLate,
    EncodingUnsupported,
    RegionsDuplicate,
    RegionsTooMany,
    SlashIgnored,
    RegionNumber,
    Flags,
}

/// Unwind-safe RAII owner for a C `FILE *` opened with `os_fopen`.
pub(crate) struct CFileGuard(*mut c_void);

impl CFileGuard {
    pub(crate) fn open(fname: &CStr) -> Option<Self> {
        // SAFETY: `fname` and the mode literal are valid NUL-terminated C strings.
        let fd = unsafe { os_fopen(fname.as_ptr().cast(), c"r".as_ptr().cast()) };
        if fd.is_null() { None } else { Some(Self(fd)) }
    }

    pub(crate) fn as_ptr(&self) -> *mut c_void {
        self.0
    }

    /// Read the next line into `buf`; returns `true` at EOF (matching `vim_fgets`).
    fn read_line_eof(&mut self, buf: &mut [u8; MAXLINELEN]) -> bool {
        // SAFETY: `self.0` is an open C `FILE *` and `buf` has capacity `MAXLINELEN`.
        unsafe { vim_fgets(buf.as_mut_ptr(), MAXLINELEN as i32, self.0) }
    }
}

impl Drop for CFileGuard {
    fn drop(&mut self) {
        // SAFETY: `self.0` was opened by `os_fopen` and has not been closed yet.
        unsafe {
            fclose(self.0);
        }
    }
}

/// Unwind-safe RAII owner for a C buffer allocated via Vim's `xmalloc` family.
struct XFreeGuard(*mut u8);

impl Drop for XFreeGuard {
    fn drop(&mut self) {
        // SAFETY: `self.0` is either null or an `xmalloc`-family allocation owned by this guard.
        unsafe {
            allocation::reovim_xfree(self.0.cast());
        }
    }
}

pub(crate) fn got_int() -> bool {
    // SAFETY: Slot 20 is the global `got_int: bool` flag exported by the core runtime.
    unsafe { *reovim_upcall_l2_undo_global_ptr(20).cast::<bool>() }
}

pub(crate) fn verbose_level() -> i64 {
    // SAFETY: Slot 4 is the global `p_verbose: i64` option exported by the core runtime.
    unsafe { *reovim_upcall_l2_undo_global_ptr(4).cast::<i64>() }
}

pub(crate) fn check_interrupt() {
    // SAFETY: `line_breakcheck` polls pending user interrupts without requiring caller invariants.
    unsafe {
        line_breakcheck();
    }
}

fn say_bytes(spin: &SpellInfo, prefix: &[u8], body: &[u8], suffix: &[u8]) {
    let mut msg = Vec::with_capacity(prefix.len() + body.len() + suffix.len() + 1);
    msg.extend_from_slice(prefix);
    msg.extend_from_slice(body);
    msg.extend_from_slice(suffix);
    msg.push(0);
    if let Ok(cstr) = CStr::from_bytes_until_nul(&msg) {
        crate::spell_sugfile::say(spin, cstr);
    }
}

/// Convert a NUL-terminated line buffer via `spin.conv_slot` when encoding conversion is active.
/// Returns `Ok(None)` when no conversion is needed, `Ok(Some(vec))` with a NUL-terminated
/// converted copy on success, or `Err(())` when conversion failed.
fn convert_line_if_needed(spin: &mut SpellInfo, line: &mut [u8]) -> Result<Option<Vec<u8>>, ()> {
    if spin.conv_slot.conv_kind == 0 {
        return Ok(None);
    }
    let spin_ptr = spin.conv_slot.as_spin_ptr();
    // SAFETY: `spin.conv_slot` is initialized and `line` is NUL-terminated.
    let raw = unsafe { reovim_spell_affix_convert(spin_ptr, line.as_mut_ptr()) };
    if raw.is_null() {
        return Err(());
    }
    let _guard = XFreeGuard(raw);
    // SAFETY: `raw` is a non-null NUL-terminated string returned by `reovim_spell_affix_convert`.
    let bytes = unsafe { CStr::from_ptr(raw.cast()).to_bytes_with_nul() };
    Ok(Some(bytes.to_vec()))
}

/// Slice up to the first NUL byte in `buf` (or the entire slice if none).
pub(crate) fn cstr_bytes(buf: &[u8]) -> &[u8] {
    let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    &buf[..len]
}

/// Length of `line` without its trailing white space and control characters (`<= b' '`).
fn trimmed_len(line: &[u8]) -> usize {
    let mut l = line.len();
    while l > 0 && line[l - 1] <= b' ' {
        l -= 1;
    }
    l
}

/// Return `true` when `line` starts (after optional ASCII spaces/tabs) with an ASCII digit.
pub(crate) fn has_leading_word_count(line: &[u8]) -> bool {
    line.iter()
        .find(|&&b| b != b' ' && b != b'\t')
        .is_some_and(u8::is_ascii_digit)
}

/// Split a `.dic` entry `"word/flags"` into an unescaped NUL-terminated word buffer and an
/// optional affix flag list slice. `\/` and `\\` in the word unescape to `/` and `\`.
pub(crate) fn split_dic_word_and_affix(line: &[u8]) -> (Vec<u8>, Option<&[u8]>) {
    let mut word = Vec::with_capacity(line.len() + 1);
    let mut i = 0usize;
    let mut afflist = None;
    while i < line.len() {
        if line[i] == b'\\' && i + 1 < line.len() && (line[i + 1] == b'\\' || line[i + 1] == b'/') {
            word.push(line[i + 1]);
            i += 2;
        } else if line[i] == b'/' {
            afflist = Some(&line[i + 1..]);
            break;
        } else {
            word.push(line[i]);
            i += 1;
        }
    }
    word.push(0);
    (word, afflist)
}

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

fn report_message(kind: MessageKind, fname: &CStr, lnum: i32, text: Option<&CStr>, count: i32) {
    use crate::spell_affix::{FormatArg, semsg_fmt, smsg_fmt};
    let s = FormatArg::Bytes;
    let u = |v: i32| FormatArg::Unsigned(v as u64);
    let fname_bytes = fname.to_bytes();
    let text_bytes = text.map_or(&b"(null)"[..], CStr::to_bytes);
    match kind {
        MessageKind::NotOpen => {
            semsg_fmt(b"E484: Can't open file %s", &[s(fname_bytes)]);
        }
        MessageKind::NoCount => {
            semsg_fmt(b"E760: No word count in %s", &[s(fname_bytes)]);
        }
        MessageKind::DicConversion | MessageKind::WordConversion => {
            smsg_fmt(
                0,
                b"Conversion failure for word in %s line %d: %s",
                &[s(fname_bytes), u(lnum), s(text_bytes)],
            );
        }
        MessageKind::Duplicate => {
            smsg_fmt(
                0,
                b"Duplicate word in %s line %d: %s",
                &[s(fname_bytes), u(lnum), s(text_bytes)],
            );
        }
        MessageKind::FirstDuplicate => {
            smsg_fmt(
                0,
                b"First duplicate word in %s line %d: %s",
                &[s(fname_bytes), u(lnum), s(text_bytes)],
            );
        }
        MessageKind::DuplicateTotal => {
            smsg_fmt(
                0,
                b"%d duplicate word(s) in %s",
                &[u(count), s(fname_bytes)],
            );
        }
        MessageKind::NonAsciiTotal => {
            smsg_fmt(
                0,
                b"Ignored %d word(s) with non-ASCII characters in %s",
                &[u(count), s(fname_bytes)],
            );
        }
        MessageKind::EncodingDuplicate => {
            smsg_fmt(
                0,
                b"Duplicate /encoding= line ignored in %s line %d: %s",
                &[s(fname_bytes), u(lnum), s(text_bytes)],
            );
        }
        MessageKind::EncodingLate => {
            smsg_fmt(
                0,
                b"/encoding= line after word ignored in %s line %d: %s",
                &[s(fname_bytes), u(lnum), s(text_bytes)],
            );
        }
        MessageKind::EncodingUnsupported => {
            smsg_fmt(
                0,
                b"Conversion in %s not supported: from %s to %s",
                &[
                    s(fname_bytes),
                    s(text_bytes),
                    s(crate::spell_characters::raw_encoding_cstr().to_bytes()),
                ],
            );
        }
        MessageKind::RegionsDuplicate => {
            smsg_fmt(
                0,
                b"Duplicate /regions= line ignored in %s line %d: %s",
                &[s(fname_bytes), u(lnum), s(text_bytes)],
            );
        }
        MessageKind::RegionsTooMany => {
            smsg_fmt(
                0,
                b"Too many regions in %s line %d: %s",
                &[s(fname_bytes), u(lnum), s(text_bytes)],
            );
        }
        MessageKind::SlashIgnored => {
            smsg_fmt(
                0,
                b"/ line ignored in %s line %d: %s",
                &[s(fname_bytes), u(lnum), s(text_bytes)],
            );
        }
        MessageKind::RegionNumber => {
            smsg_fmt(
                0,
                b"Invalid region nr in %s line %d: %s",
                &[s(fname_bytes), u(lnum), s(text_bytes)],
            );
        }
        MessageKind::Flags => {
            smsg_fmt(
                0,
                b"Unrecognized flags in %s line %d: %s",
                &[s(fname_bytes), u(lnum), s(text_bytes)],
            );
        }
    }
}

/// Byte offset after skipping `count` grapheme clusters from the start of `bytes`.
fn skip_prefix_clusters(bytes: &[u8], count: usize, arabic: bool) -> usize {
    if count == 0 || bytes.is_empty() {
        return 0;
    }
    if bytes.iter().all(|&b| b < 0x80) {
        return count.min(bytes.len());
    }
    let mut off = 0usize;
    for _ in 0..count {
        if off >= bytes.len() {
            break;
        }
        let step = characters::cluster_len_spell(&bytes[off..], arabic).max(1);
        off = (off + step).min(bytes.len());
    }
    off
}

/// Byte length remaining after dropping `count` grapheme clusters from the end of `bytes`.
fn drop_suffix_clusters(bytes: &[u8], count: usize, arabic: bool) -> usize {
    if count == 0 || bytes.is_empty() {
        return bytes.len();
    }
    if bytes.iter().all(|&b| b < 0x80) {
        return bytes.len().saturating_sub(count);
    }
    let mut total = 0usize;
    let mut pos = 0usize;
    while pos < bytes.len() {
        let step = characters::cluster_len_spell(&bytes[pos..], arabic).max(1);
        pos = (pos + step).min(bytes.len());
        total += 1;
    }
    let keep = total.saturating_sub(count);
    let mut end = 0usize;
    for _ in 0..keep {
        let step = characters::cluster_len_spell(&bytes[end..], arabic).max(1);
        end = (end + step).min(bytes.len());
    }
    end
}

/// Safe Rust equivalent of `xstrlcpy(dst, src, MAXWLEN)` into a fixed buffer.
pub(crate) fn copy_cstr_buf(dst: &mut [u8], src: &[u8]) {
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

/// Collect into `out` the IDs returned by `lookup` for flags appearing in `afflist`.
/// When `skip_zero` is true, zero IDs (non-postponed prefixes) are skipped.
fn collect_flag_ids(
    flagtype: i32,
    afflist: &[u8],
    out: &mut [u8],
    skip_zero: bool,
    mut lookup: impl FnMut(&[u8]) -> Option<i32>,
) -> usize {
    let mut cnt = 0usize;
    let mut i = 0usize;
    while i < afflist.len() {
        let (flag, consumed) = affix::parse_affix_flag_item(flagtype, &afflist[i..]);
        let end = (i + consumed).min(afflist.len());
        if flag != 0 {
            let raw = &afflist[i..end];
            let key = &raw[..raw.len().min(AH_KEY_LEN - 1)];
            if let Some(id) = lookup(key)
                && (!skip_zero || id != 0)
                && cnt + 1 < out.len()
            {
                out[cnt] = id as u8;
                cnt += 1;
            }
        }
        i = end;
        if flagtype == AFT_NUM && i < afflist.len() && afflist[i] == b',' {
            i += 1;
        }
    }
    if !out.is_empty() {
        out[cnt] = 0;
    }
    cnt
}

/// Collect into `out` the IDs of the postponed prefixes or (when `compound`) the compound
/// flags that appear in `afflist`. Returns the number of IDs stored.
fn id_list_bytes(affile: &AffFile, afflist: &[u8], out: &mut [u8], compound: bool) -> usize {
    collect_flag_ids(affile.flagtype, afflist, out, !compound, |key| {
        if compound {
            affile.comp.get(key).copied()
        } else {
            affile.pref.get(key).map(|ah| ah.new_id)
        }
    })
}

/// Merge postponed prefix IDs (first `pfxlen` bytes of `base`) and NUL-terminated compound IDs
/// (`base[pfxlen..]`) with IDs extracted from `eflags`, writing `[prefix_ids..., compound_ids..., 0]`
/// into `out` and returning the merged prefix ID count.
#[allow(clippy::too_many_arguments)]
fn merge_affix_id_list_with(
    flagtype: i32,
    pfxpostpone: bool,
    eflags: &[u8],
    base: &[u8],
    pfxlen: usize,
    has_compflags: bool,
    out: &mut [u8],
    lookup_pref: impl FnMut(&[u8]) -> Option<i32>,
    lookup_comp: impl FnMut(&[u8]) -> Option<i32>,
) -> usize {
    let mut use_pfxlen = if pfxpostpone {
        collect_flag_ids(flagtype, eflags, out, true, lookup_pref)
    } else {
        0
    };
    for &id in &base[..pfxlen.min(base.len())] {
        if !out[..use_pfxlen].contains(&id) && use_pfxlen + 1 < out.len() {
            out[use_pfxlen] = id;
            use_pfxlen += 1;
        }
    }
    let comp_off = use_pfxlen;
    let mut comp_len = if has_compflags && comp_off < out.len() {
        collect_flag_ids(flagtype, eflags, &mut out[comp_off..], false, lookup_comp)
    } else {
        if comp_off < out.len() {
            out[comp_off] = 0;
        }
        0
    };
    if let Some(base_comp) = base.get(pfxlen..) {
        for &id in base_comp.iter().take_while(|&&b| b != 0) {
            if !out[comp_off..comp_off + comp_len].contains(&id)
                && comp_off + comp_len + 1 < out.len()
            {
                out[comp_off + comp_len] = id;
                comp_len += 1;
            }
        }
    }
    if comp_off + comp_len < out.len() {
        out[comp_off + comp_len] = 0;
    }
    use_pfxlen
}

fn merge_affix_id_list(
    affile: &AffFile,
    eflags: &[u8],
    base: &[u8],
    pfxlen: usize,
    has_compflags: bool,
    out: &mut [u8],
) -> usize {
    merge_affix_id_list_with(
        affile.flagtype,
        affile.pfxpostpone != 0,
        eflags,
        base,
        pfxlen,
        has_compflags,
        out,
        |key| affile.pref.get(key).map(|ah| ah.new_id),
        |key| affile.comp.get(key).copied(),
    )
}

fn store_cstr_word(
    spin: &mut SpellInfo,
    word_z: &mut [u8],
    flags: i32,
    region: i32,
    pfxlist: Option<&[u8]>,
    need_affix: bool,
) -> i32 {
    debug_assert!(word_z.contains(&0));
    store(spin, word_z, flags, region, pfxlist, need_affix)
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn aff_word(
    spin: &mut SpellInfo,
    word_z: &[u8],
    afflist: &[u8],
    affile: &AffFile,
    table: AffTable,
    combine_pref: bool,
    condit: i32,
    flags: i32,
    pfxlist: &[u8],
    pfxlen: usize,
) -> i32 {
    let mut newword = [0u8; MAXWLEN];
    let mut retval = OK;
    let mut store_afflist = [0u8; MAXWLEN];
    let mut pfx_pfxlist = [0u8; MAXWLEN];
    let word_bytes = cstr_bytes(word_z);
    let wordlen = word_bytes.len();
    let flagtype = affile.flagtype;
    let has_compflags = spin.compflags.is_some();
    let region = spin.region;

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
            && affix::in_list_bytes(flagtype, afflist, ah.flag))
        {
            continue;
        }
        for e in ah.entries.iter().rev() {
            // Skip a postponed prefix (no chop string and no flags), a chop string that
            // is not shorter than the word, a condition that does not match and, for a
            // circumfix, a second affix that lacks or has the CIRCUMFIX flag as required.
            let mut prog = e.prog.get();
            let cond_matches = prog.is_null() || {
                // SAFETY: `prog` is a compiled affix regex and `word_z` is NUL-terminated.
                let matched = unsafe {
                    regex_exec_program((&raw mut prog).cast(), false, word_z.as_ptr().cast_mut(), 0)
                };
                e.prog.set(prog);
                matched
            };
            if !((combine_pref || affile.pfxpostpone == 0 || e.chop.is_some() || e.flags.is_some())
                && e.chop.as_deref().is_none_or(|c| c.len() < wordlen)
                && cond_matches
                && ((condit & CONDIT_CFIX == 0)
                    == (condit & CONDIT_AFF == 0
                        || e.flags
                            .as_deref()
                            .is_none_or(|f| !affix::in_list_bytes(flagtype, f, affile.circumfix)))))
            {
                continue;
            }

            // Match. Remove the chop and add the affix.
            let arabic = characters::arabic_shaping();
            if !combine_pref {
                // prefix: chop/add at the start of the word
                if let Some(add) = e.add.as_deref() {
                    copy_cstr_buf(&mut newword, add);
                } else {
                    newword[0] = 0;
                }
                let off = e.chop.as_deref().map_or(0, |chop| {
                    skip_prefix_clusters(word_bytes, utf8_char_count(chop), arabic)
                });
                append_cstr_buf(&mut newword, &word_bytes[off..]);
            } else {
                // suffix: chop/add at the end of the word
                copy_cstr_buf(&mut newword, word_bytes);
                if let Some(chop) = e.chop.as_deref() {
                    let end =
                        drop_suffix_clusters(cstr_bytes(&newword), utf8_char_count(chop), arabic);
                    newword[end] = 0;
                }
                if let Some(add) = e.add.as_deref() {
                    append_cstr_buf(&mut newword, add);
                }
            }

            let mut use_flags = flags;
            let mut use_pfxlist: &[u8] = pfxlist;
            let mut use_pfxlen = pfxlen;
            let mut need_affix = false;
            let mut use_condit = condit | CONDIT_COMB | CONDIT_AFF;
            if let Some(eflags) = e.flags.as_deref() {
                // Extra flags from the affix line.
                use_flags |= affix_flags(affile, eflags);
                if affile.needaffix != 0 && affix::in_list_bytes(flagtype, eflags, affile.needaffix)
                {
                    need_affix = true;
                }
                // With CIRCUMFIX a second affix is required when this is the first one.
                if affile.circumfix != 0 && affix::in_list_bytes(flagtype, eflags, affile.circumfix)
                {
                    use_condit |= CONDIT_CFIX;
                    if condit & CONDIT_CFIX == 0 {
                        need_affix = true;
                    }
                }

                if affile.pfxpostpone != 0 || has_compflags {
                    use_pfxlen = merge_affix_id_list(
                        affile,
                        eflags,
                        pfxlist,
                        pfxlen,
                        has_compflags,
                        &mut store_afflist,
                    );
                    use_pfxlist = &store_afflist;
                }
            }

            // With COMPOUNDFORBIDFLAG the word gets no compound IDs.
            if e.compforbid != 0 {
                let n = use_pfxlen.min(use_pfxlist.len()).min(pfx_pfxlist.len() - 1);
                pfx_pfxlist[..n].copy_from_slice(&use_pfxlist[..n]);
                pfx_pfxlist[n] = 0;
                use_pfxlist = &pfx_pfxlist[..=n];
            }

            // With postponed prefixes the word must be marked as having an affix.
            let prefroot = spin.prefroot;
            if prefroot.is_some_and(|r| spin.arena.node(r).sibling.is_some()) {
                use_flags |= WF_HAS_AFF;
                // A non-combining affix drops the prefix IDs, keeps the compound IDs.
                if ah.combine == 0 {
                    use_pfxlist = use_pfxlist.get(use_pfxlen..).unwrap_or(b"\0");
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

            if store_cstr_word(
                spin,
                &mut newword,
                use_flags,
                region,
                Some(use_pfxlist),
                need_affix,
            ) == FAIL
            {
                retval = FAIL;
            }

            // A suffix with flags: apply the suffixes those flags name as well.
            if condit & CONDIT_SUF != 0
                && let Some(eflags) = e.flags.as_deref()
                && aff_word(
                    spin,
                    &newword,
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
                    &newword,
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
                            &newword,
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

#[allow(clippy::too_many_lines)]
pub fn read_dic(spin: &mut SpellInfo, fname: &CStr, affile: &AffFile) -> i32 {
    let mut line = [0u8; MAXLINELEN];
    let mut store_afflist = [0u8; MAXWLEN];
    let mut lnum = 1i32;
    let mut non_ascii = 0i32;
    let mut retval = OK;
    let mut duplicate = 0i32;
    let mut last_msg_time = 0u64;
    let ascii = spin.ascii;

    let Some(mut fd) = CFileGuard::open(fname) else {
        report_message(MessageKind::NotOpen, fname, 0, None, 0);
        return FAIL;
    };
    // Safe Rust set used to detect duplicated words.
    let mut seen: HashSet<Vec<u8>> = HashSet::new();

    say_bytes(spin, b"Reading dictionary file ", fname.to_bytes(), b"...");
    // Start with a message for the first line.
    spin.msg_count = 999_999;

    // The first line is the word count, which is not used.
    let missing = fd.read_line_eof(&mut line);
    if missing || !has_leading_word_count(cstr_bytes(&line)) {
        report_message(MessageKind::NoCount, fname, 0, None, 0);
    }

    // The words themselves: "word/flags". Every word is stored, also when it has affixes.
    while !fd.read_line_eof(&mut line) && !got_int() {
        check_interrupt();
        lnum += 1;
        if line[0] == b'#' || line[0] == b'/' {
            continue;
        }
        let l = trimmed_len(cstr_bytes(&line));
        if l == 0 {
            continue;
        }
        line[l] = 0;

        let converted = match convert_line_if_needed(spin, &mut line) {
            Ok(v) => v,
            Err(()) => {
                let line_cstr = CStr::from_bytes_until_nul(&line).ok();
                report_message(MessageKind::DicConversion, fname, lnum, line_cstr, 0);
                continue;
            }
        };
        let entry_bytes = match converted.as_deref() {
            Some(buf) => cstr_bytes(buf),
            None => &line[..l],
        };

        // Truncate the word at the "/", set "afflist" to what follows. "\/" and "\\"
        // stand for the second character.
        let (mut word_z, afflist) = split_dic_word_and_affix(entry_bytes);
        let word_bytes = &word_z[..word_z.len() - 1];

        // Skip non-ASCII words when "ascii" is set.
        if ascii && affix::has_non_ascii_byte(word_bytes) {
            non_ascii += 1;
            continue;
        }

        // This takes time, print a message every 10000 words, but not more often than
        // once per second.
        if spin.verbose && spin.msg_count > 10000 {
            spin.msg_count = 0;
            let now = os_time();
            if now > last_msg_time {
                last_msg_time = now;
                let count = spin.foldwcount + spin.keepwcount;
                // SAFETY: `word_z` is NUL-terminated.
                unsafe {
                    reovim_spell_wordfile_progress(lnum, count, word_z.as_ptr());
                }
            }
        }

        // Store the word in the set to detect duplicates.
        if !seen.insert(word_bytes.to_vec()) {
            let word_cstr = CStr::from_bytes_until_nul(&word_z).ok();
            if verbose_level() > 0 {
                report_message(MessageKind::Duplicate, fname, lnum, word_cstr, 0);
            } else if duplicate == 0 {
                report_message(MessageKind::FirstDuplicate, fname, lnum, word_cstr, 0);
            }
            duplicate += 1;
        }

        let mut flags = 0;
        store_afflist[0] = 0;
        let mut pfxlen = 0usize;
        let mut need_affix = false;
        if let Some(afflist_bytes) = afflist {
            // Extract flags from the affix list.
            flags |= affix_flags(affile, afflist_bytes);
            if affile.needaffix != 0
                && affix::in_list_bytes(affile.flagtype, afflist_bytes, affile.needaffix)
            {
                need_affix = true;
            }
            // The affix list holds the postponed prefix IDs, then the compound IDs.
            if affile.pfxpostpone != 0 {
                pfxlen = id_list_bytes(affile, afflist_bytes, &mut store_afflist, false);
            }
            if spin.compflags.is_some() {
                id_list_bytes(affile, afflist_bytes, &mut store_afflist[pfxlen..], true);
            }
        }

        // Add the word to the word tree(s).
        let region = spin.region;
        if store_cstr_word(
            spin,
            &mut word_z,
            flags,
            region,
            Some(&store_afflist),
            need_affix,
        ) == FAIL
        {
            retval = FAIL;
        }

        if let Some(afflist_bytes) = afflist {
            // Find all matching suffixes and add the resulting words, with the matching
            // prefixes combined.
            if aff_word(
                spin,
                &word_z,
                afflist_bytes,
                affile,
                AffTable::Suff,
                true,
                CONDIT_SUF,
                flags,
                &store_afflist,
                pfxlen,
            ) == FAIL
            {
                retval = FAIL;
            }
            // Find all matching prefixes and add the resulting words.
            if aff_word(
                spin,
                &word_z,
                afflist_bytes,
                affile,
                AffTable::Pref,
                false,
                CONDIT_SUF,
                flags,
                &store_afflist,
                pfxlen,
            ) == FAIL
            {
                retval = FAIL;
            }
        }
    }

    if duplicate > 0 {
        report_message(MessageKind::DuplicateTotal, fname, 0, None, duplicate);
    }
    if ascii && non_ascii > 0 {
        report_message(MessageKind::NonAsciiTotal, fname, 0, None, non_ascii);
    }
    retval
}

#[allow(clippy::too_many_lines)]
pub fn read_words(spin: &mut SpellInfo, fname: &CStr) -> i32 {
    let mut lnum = 0i32;
    let mut rline = [0u8; MAXLINELEN];
    let mut retval = OK;
    let mut did_word = false;
    let mut non_ascii = 0i32;
    let ascii = spin.ascii;

    let Some(mut fd) = CFileGuard::open(fname) else {
        report_message(MessageKind::NotOpen, fname, 0, None, 0);
        return FAIL;
    };
    say_bytes(spin, b"Reading word file ", fname.to_bytes(), b"...");

    while !fd.read_line_eof(&mut rline) && !got_int() {
        check_interrupt();
        lnum += 1;
        if rline[0] == b'#' {
            continue;
        }
        let l = trimmed_len(cstr_bytes(&rline));
        if l == 0 {
            continue;
        }
        rline[l] = 0;

        // Convert from "/encoding={encoding}" to 'encoding' when needed.
        let mut converted = match convert_line_if_needed(spin, &mut rline) {
            Ok(v) => v,
            Err(()) => {
                let line_cstr = CStr::from_bytes_until_nul(&rline).ok();
                report_message(MessageKind::WordConversion, fname, lnum, line_cstr, 0);
                continue;
            }
        };
        let line_buf: &mut [u8] = match converted.as_deref_mut() {
            Some(buf) => buf,
            None => &mut rline[..=l],
        };

        if line_buf[0] == b'/' {
            let directive = cstr_bytes(&line_buf[1..]);
            if directive.starts_with(b"encoding=") {
                if spin.conv_slot.conv_kind != 0 {
                    report_message(
                        MessageKind::EncodingDuplicate,
                        fname,
                        lnum,
                        CStr::from_bytes_until_nul(line_buf).ok(),
                        0,
                    );
                } else if did_word {
                    report_message(
                        MessageKind::EncodingLate,
                        fname,
                        lnum,
                        CStr::from_bytes_until_nul(line_buf).ok(),
                        0,
                    );
                } else {
                    // Set up conversion from the file's encoding to 'encoding'.
                    let enc_arg_z = &line_buf[1 + 9..];
                    // SAFETY: `enc_arg_z` is NUL-terminated and `spin.conv_slot` is initialized.
                    let enc = XFreeGuard(unsafe { enc_canonize(enc_arg_z.as_ptr()) });
                    let failed = if ascii {
                        false
                    } else {
                        let spin_ptr = spin.conv_slot.as_spin_ptr();
                        // SAFETY: `spin.conv_slot` is initialized and `enc.0` is from `enc_canonize`.
                        unsafe { reovim_spell_affix_conv_setup_failed(spin_ptr, enc.0) }
                    };
                    if failed {
                        report_message(
                            MessageKind::EncodingUnsupported,
                            fname,
                            0,
                            CStr::from_bytes_until_nul(enc_arg_z).ok(),
                            0,
                        );
                    }
                    spin.conv_slot.conv_fail = true;
                }
                continue;
            }
            if directive.starts_with(b"regions=") {
                if spin.region_count > 1 {
                    report_message(
                        MessageKind::RegionsDuplicate,
                        fname,
                        lnum,
                        CStr::from_bytes_until_nul(&line_buf[1..]).ok(),
                        0,
                    );
                } else {
                    let regions_z = &line_buf[1 + 8..];
                    let regions = cstr_bytes(regions_z);
                    if regions.len() > MAXREGIONS * 2 {
                        report_message(
                            MessageKind::RegionsTooMany,
                            fname,
                            lnum,
                            CStr::from_bytes_until_nul(regions_z).ok(),
                            0,
                        );
                    } else {
                        spin.region_count = regions.len() as i32 / 2;
                        spin.region_name[..regions.len()].copy_from_slice(regions);
                        spin.region_name[regions.len()] = 0;
                        // Adjust the mask for a word valid in all regions.
                        spin.region = (1 << spin.region_count) - 1;
                    }
                }
                continue;
            }
            report_message(
                MessageKind::SlashIgnored,
                fname,
                lnum,
                CStr::from_bytes_until_nul(line_buf).ok(),
                0,
            );
            continue;
        }

        let mut flags = 0;
        let mut regionmask = spin.region;

        // Check for flags and region after a slash.
        let line_len = cstr_bytes(line_buf).len();
        if let Some(slash_idx) = find_wordfile_slash(&line_buf[..line_len]) {
            line_buf[slash_idx] = 0;
            let suffix = &line_buf[slash_idx + 1..line_len];
            let parsed = parse_wordfile_slash_flags(suffix, regionmask, spin.region_count);
            flags = parsed.flags;
            regionmask = parsed.regionmask;
            match parsed.error {
                Some(WordfileSlashError::InvalidRegion { offset }) => {
                    report_message(
                        MessageKind::RegionNumber,
                        fname,
                        lnum,
                        CStr::from_bytes_until_nul(&line_buf[slash_idx + 1 + offset..]).ok(),
                        0,
                    );
                }
                Some(WordfileSlashError::InvalidFlag { offset }) => {
                    report_message(
                        MessageKind::Flags,
                        fname,
                        lnum,
                        CStr::from_bytes_until_nul(&line_buf[slash_idx + 1 + offset..]).ok(),
                        0,
                    );
                }
                None => {}
            }
        }

        // Skip non-ASCII words when "ascii" is set.
        if ascii && affix::has_non_ascii_byte(cstr_bytes(line_buf)) {
            non_ascii += 1;
            continue;
        }

        // Normal word: store it.
        if store_cstr_word(spin, line_buf, flags, regionmask, None, false) == FAIL {
            retval = FAIL;
            break;
        }
        did_word = true;
    }

    if ascii && non_ascii > 0 {
        let msg = format!("Ignored {non_ascii} words with non-ASCII characters");
        say_bytes(spin, msg.as_bytes(), b"", b"");
    }
    retval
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
        WordfileSlashFlags, cstr_bytes, find_wordfile_slash, has_leading_word_count,
        make_affix_key, merge_affix_id_list_with, parse_wordfile_slash_flags,
        split_dic_word_and_affix, trimmed_len,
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

    #[test]
    fn split_dic_word_and_affix_unescapes_slashes_and_backslashes() {
        assert_eq!(
            split_dic_word_and_affix(b"hello"),
            (b"hello\0".to_vec(), None)
        );
        assert_eq!(
            split_dic_word_and_affix(b"hello/MS"),
            (b"hello\0".to_vec(), Some(&b"MS"[..]))
        );
        assert_eq!(
            split_dic_word_and_affix(b"a\\/b/XY"),
            (b"a/b\0".to_vec(), Some(&b"XY"[..]))
        );
        assert_eq!(
            split_dic_word_and_affix(b"a\\\\/XY"),
            (b"a\\\0".to_vec(), Some(&b"XY"[..]))
        );
        assert_eq!(
            split_dic_word_and_affix(b"a\\b/Z"),
            (b"a\\b\0".to_vec(), Some(&b"Z"[..]))
        );
        assert_eq!(
            split_dic_word_and_affix("café/S".as_bytes()),
            ("café\0".as_bytes().to_vec(), Some(&b"S"[..]))
        );
        assert_eq!(
            split_dic_word_and_affix(b"end\\"),
            (b"end\\\0".to_vec(), None)
        );

        assert!(has_leading_word_count(b" \t42"));
        assert!(!has_leading_word_count(b"   "));
        assert!(!has_leading_word_count(b"# comment"));
        assert_eq!(trimmed_len(b"word \t\r\n"), 4);
        assert_eq!(cstr_bytes(b"abc\0def"), b"abc");
    }

    #[test]
    fn merge_affix_id_list_deduplicates_prefix_and_compound_ids() {
        // Existing base list has prefix IDs [11, 12] and compound IDs [22, 44].
        let base = [11u8, 12, 22, 44, 0];
        let mut out = [0u8; 16];
        let new_pfxlen = merge_affix_id_list_with(
            0,
            true,
            b"PCD",
            &base,
            2,
            true,
            &mut out,
            |k| (k == b"P").then_some(11),
            |k| match k {
                b"C" => Some(22),
                b"D" => Some(33),
                _ => None,
            },
        );
        assert_eq!(new_pfxlen, 2);
        assert_eq!(&out[..2], &[11, 12]);
        assert_eq!(&out[2..6], &[22, 33, 44, 0]);
    }

    #[test]
    fn prefix_and_suffix_cluster_chopping_handles_ascii_and_combining_marks() {
        assert_eq!(super::skip_prefix_clusters(b"unhappy", 2, false), 2);
        assert_eq!(super::skip_prefix_clusters(b"hi", 5, false), 2);
        let decomposed = "e\u{0301}clair".as_bytes();
        // First cluster is "e\u{0301}" (3 bytes), second is "c" (1 byte).
        assert_eq!(super::skip_prefix_clusters(decomposed, 1, false), 3);
        assert_eq!(super::skip_prefix_clusters(decomposed, 2, false), 4);

        assert_eq!(super::drop_suffix_clusters(b"walking", 3, false), 4);
        assert_eq!(super::drop_suffix_clusters(b"hi", 5, false), 0);
        let cafe = "cafe\u{0301}".as_bytes();
        // Dropping 1 cluster removes "e\u{0301}" (3 bytes), leaving "caf" (3 bytes).
        assert_eq!(&cafe[..super::drop_suffix_clusters(cafe, 1, false)], b"caf");
        assert_eq!(super::drop_suffix_clusters(cafe, 4, false), 0);
    }
}
