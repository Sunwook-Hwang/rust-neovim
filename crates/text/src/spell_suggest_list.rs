//! The list of spelling suggestions: adding, banning, rescoring with sound-alike scores,
//! pruning, and combining the word-based and sound-based lists.
use crate::spell_characters::{self as characters, OFF_B_LANGP};
use crate::spell_lookup as lookup;
use crate::spell_models::{Language, Slang};
use crate::spell_phonetic as phonetic;
use crate::spell_suggest_score as suggest_score;
use crate::spell_suggest_walk::TryState;
use core::{ffi::CStr, mem, ptr};
use reovim_base::{garray::GArray, utf8};
use std::collections::HashSet;

const HLF_COUNT: i32 = 82;
const MAXWLEN: usize = 254;
const SCORE_INS: i32 = 96;
const SCORE_BIG: i32 = SCORE_INS * 3;
const SCORE_MAXMAX: i32 = 999999;
const STATE_START: i32 = 0;

/// Which suggestion list inside [`SugInfo`] to operate on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SugTarget {
    Main,
    Sound,
}

#[derive(Clone, Debug)]
pub struct Suggest {
    /// NUL-terminated UTF-8 byte buffer for zero-copy FFI interop.
    word: Vec<u8>,
    pub wordlen: i32,
    pub orglen: i32,
    pub score: i32,
    pub altscore: i32,
    pub salscore: bool,
    pub had_bonus: bool,
    pub slang: *mut Slang,
}

impl Suggest {
    pub fn new(
        word: &[u8],
        wordlen: i32,
        orglen: i32,
        score: i32,
        altscore: i32,
        had_bonus: bool,
        slang: *mut Slang,
    ) -> Self {
        let mut buf = Vec::with_capacity(word.len() + 1);
        buf.extend_from_slice(word);
        buf.push(0);
        Self {
            word: buf,
            wordlen,
            orglen,
            score,
            altscore,
            salscore: false,
            had_bonus,
            slang,
        }
    }

    #[inline]
    pub fn word_bytes(&self) -> &[u8] {
        match self.word.last() {
            Some(&0) => &self.word[..self.word.len() - 1],
            _ => &self.word,
        }
    }

    #[inline]
    pub fn word_cstr_ptr(&self) -> *const u8 {
        self.word.as_ptr()
    }
}

pub struct SugInfo {
    pub ga: Vec<Suggest>,
    pub maxcount: i32,
    pub maxscore: i32,
    pub sfmaxscore: i32,
    pub sga: Vec<Suggest>,
    pub badptr: *mut u8,
    pub badlen: i32,
    pub badflags: i32,
    pub badword: [u8; MAXWLEN],
    pub fbadword: [u8; MAXWLEN],
    pub sal_badword: [u8; MAXWLEN],
    pub banned: HashSet<Vec<u8>>,
    pub sallang: *mut Slang,
}

impl Default for SugInfo {
    fn default() -> Self {
        Self {
            ga: Vec::new(),
            maxcount: 0,
            maxscore: 0,
            sfmaxscore: 0,
            sga: Vec::new(),
            badptr: ptr::null_mut(),
            badlen: 0,
            badflags: 0,
            badword: [0u8; MAXWLEN],
            fbadword: [0u8; MAXWLEN],
            sal_badword: [0u8; MAXWLEN],
            banned: HashSet::new(),
            sallang: ptr::null_mut(),
        }
    }
}

impl SugInfo {
    #[inline]
    pub fn is_banned(&self, word: &[u8]) -> bool {
        self.banned.contains(word)
    }

    #[inline]
    pub fn add_banned_bytes(&mut self, word: &[u8]) {
        if !self.banned.contains(word) {
            self.banned.insert(word.to_vec());
        }
    }
}

struct BadWordView<'a> {
    badptr: *mut u8,
    badlen: i32,
    sallang: *mut Slang,
    fbadword: &'a [u8; MAXWLEN],
    sal_badword: &'a [u8; MAXWLEN],
}

#[inline]
pub unsafe fn win_langs() -> *mut GArray {
    // SAFETY: Upcall slot 19 returns the current window pointer whose syntax buffer holds `b_langp`.
    unsafe {
        characters::syntax(
            *crate::upcalls::reovim_upcall_l2_undo_global_ptr(19).cast::<*mut core::ffi::c_void>(),
        )
        .cast::<u8>()
        .add(OFF_B_LANGP)
        .cast::<GArray>()
    }
}

pub fn clean_count(su: &SugInfo) -> i32 {
    if su.maxcount < 130 {
        150
    } else {
        su.maxcount + 20
    }
}

/// Pure Safe Rust length of leading non-whitespace bytes (stopping before `' '` or `'\t'`).
pub fn skip_non_whitespace_len(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .position(|&b| b == b' ' || b == b'\t')
        .unwrap_or(bytes.len())
}

/// Pure Safe Rust in-place removal of ASCII spaces and tabs (`' '`, `'\t'`) from a NUL-terminated buffer.
pub fn strip_ascii_spaces_in_place(buf: &mut [u8]) {
    let mut read = 0;
    let mut write = 0;
    while read < buf.len() {
        let b = buf[read];
        if b == 0 {
            buf[write] = 0;
            return;
        }
        if b != b' ' && b != b'\t' {
            buf[write] = b;
            write += 1;
        }
        read += 1;
    }
}

/// Pure Safe Rust check for whether a byte slice contains an ASCII space or tab.
pub fn has_ascii_whitespace(bytes: &[u8]) -> bool {
    bytes.iter().any(|&b| b == b' ' || b == b'\t')
}

/// The first language of the current window that has sound folding.
unsafe fn first_sal_lang() -> *mut Slang {
    // SAFETY: `win_langs()` returns the current window's valid `b_langp` `GArray` of `Language`.
    unsafe {
        let langs = win_langs();
        for lpi in 0..(*langs).len {
            let slang = (*(*langs).data.cast::<Language>().add(lpi as usize)).lp_slang;
            if (*slang).sl_sal.len > 0 {
                return slang;
            }
        }
        ptr::null_mut()
    }
}

/// Sound-alike score of suggestion `stp` against the bad word, whose sound-folded form for
/// the default length is `badsound`.
unsafe fn sal_score(
    stp: &Suggest,
    bad: &BadWordView<'_>,
    slang: *mut Slang,
    badsound: *const u8,
) -> i32 {
    // SAFETY: `bad.badptr`, `slang`, and `badsound` are live for the duration of the scoring call.
    unsafe {
        let mut badsound2 = [0u8; MAXWLEN];
        let mut fword = [0u8; MAXWLEN];
        let mut goodsound = [0u8; MAXWLEN];
        let mut goodword = [0u8; MAXWLEN];
        let badptr = bad.badptr;
        let badlen = bad.badlen;

        let lendiff = badlen - stp.orglen;
        let pbad = if lendiff >= 0 {
            badsound
        } else {
            // soundfold the bad word with more characters following
            characters::reovim_spell_casefold(
                *crate::upcalls::reovim_upcall_l2_undo_global_ptr(19)
                    .cast::<*mut core::ffi::c_void>(),
                badptr,
                stp.orglen,
                fword.as_mut_ptr(),
                MAXWLEN as i32,
            );
            // When joining two words the sound often changes a lot. E.g., "t he" sounds like
            // "t h" while "the" sounds like "@". Avoid that by removing the space. Don't do
            // it when the good word also contains a space.
            let after = *badptr.add(badlen as usize);
            if (after == b' ' || after == b'\t') && !has_ascii_whitespace(stp.word_bytes()) {
                strip_ascii_spaces_in_place(&mut fword);
            }
            phonetic::reovim_spell_phonetic_fold(
                slang,
                fword.as_mut_ptr(),
                true,
                badsound2.as_mut_ptr(),
            );
            badsound2.as_ptr()
        };

        let pgood = if lendiff > 0 && stp.wordlen + lendiff < MAXWLEN as i32 {
            // Add part of the bad word to the good word, so that we soundfold what replaces
            // the bad word.
            let word = stp.word_bytes();
            let tail = core::slice::from_raw_parts(
                badptr.add((badlen - lendiff) as usize),
                lendiff as usize,
            );
            let at = stp.wordlen as usize;
            let copy_len = word.len().min(MAXWLEN - 1);
            goodword[..copy_len].copy_from_slice(&word[..copy_len]);
            goodword[at..at + tail.len()].copy_from_slice(tail);
            goodword[at + tail.len()] = 0;
            goodword.as_ptr()
        } else {
            stp.word_cstr_ptr()
        };

        // Sound-fold the word and compute the score for the difference.
        phonetic::reovim_spell_phonetic_fold(
            slang,
            pgood.cast_mut(),
            false,
            goodsound.as_mut_ptr(),
        );
        suggest_score::soundalike_score(goodsound.as_ptr(), pbad)
    }
}

/// Recompute the score of one suggestion using its sound-alike score.
unsafe fn rescore_one(bad: &BadWordView<'_>, stp: &mut Suggest) {
    // SAFETY: `stp.slang` (when non-null) and `bad` pointers are live for the duration of rescoring.
    unsafe {
        let slang = stp.slang;
        let mut sal_badword = [0u8; MAXWLEN];
        // Only rescore suggestions that have no sal score yet and do have a language.
        if !slang.is_null() && (*slang).sl_sal.len > 0 && !stp.had_bonus {
            let p = if slang == bad.sallang {
                bad.sal_badword.as_ptr()
            } else {
                let mut fbad = *bad.fbadword;
                phonetic::reovim_spell_phonetic_fold(
                    slang,
                    fbad.as_mut_ptr(),
                    true,
                    sal_badword.as_mut_ptr(),
                );
                sal_badword.as_ptr()
            };
            stp.altscore = sal_score(stp, bad, slang, p);
            if stp.altscore == SCORE_MAXMAX {
                stp.altscore = SCORE_BIG;
            }
            stp.score = (3 * stp.score + stp.altscore) / 4;
            stp.had_bonus = true;
        }
    }
}

/// Recompute the score for all suggestions if sound-folding is possible.
pub unsafe fn rescore(su: *mut SugInfo) {
    // SAFETY: Caller passes a live `SugInfo`.
    unsafe {
        let su = &mut *su;
        if !su.sallang.is_null() {
            let bad = BadWordView {
                badptr: su.badptr,
                badlen: su.badlen,
                sallang: su.sallang,
                fbadword: &su.fbadword,
                sal_badword: &su.sal_badword,
            };
            for stp in &mut su.ga {
                rescore_one(&bad, stp);
            }
        }
    }
}

/// Sort the suggestions and keep the best `keep`; returns the new maximum score.
pub fn cleanup(list: &mut Vec<Suggest>, maxscore: i32, keep: i32) -> i32 {
    if list.is_empty() {
        return maxscore;
    }
    list.sort_by(suggest_score::sug_compare);
    let keep_usize = keep.max(0) as usize;
    if list.len() > keep_usize {
        list.truncate(keep_usize);
        if let Some(last) = list.last() {
            return last.score;
        }
    }
    maxscore
}

/// Trim any matching UTF-8 codepoint suffix shared by `good` and `bad`, returning the
/// remaining `(good_len, bad_len)`.
pub fn trim_common_utf8_suffix(good: &[u8], bad: &[u8]) -> (usize, usize) {
    let prev_char_start = |slice: &[u8], end: usize| -> usize {
        let mut i = end - 1;
        while i > 0 && (slice[i] & 0xc0) == 0x80 {
            i -= 1;
        }
        i
    };
    let mut g_end = good.len();
    let mut b_end = bad.len();
    while g_end > 0 && b_end > 0 {
        let g_start = prev_char_start(good, g_end);
        let b_start = prev_char_start(bad, b_end);
        if utf8::decode_with_length_slice(&good[g_start..g_end]).1
            != utf8::decode_with_length_slice(&bad[b_start..b_end]).1
        {
            break;
        }
        g_end = g_start;
        b_end = b_start;
    }
    (g_end, b_end)
}

/// Concatenate `prefix` and `tail` into `out` with a trailing NUL, truncating to fit.
pub fn concat_cstr_truncated(out: &mut [u8], prefix: &[u8], tail: &[u8]) {
    if out.is_empty() {
        return;
    }
    let cap = out.len() - 1;
    let p_len = prefix.len().min(cap);
    out[..p_len].copy_from_slice(&prefix[..p_len]);
    let t_len = tail.len().min(cap - p_len);
    out[p_len..p_len + t_len].copy_from_slice(&tail[..t_len]);
    out[p_len + t_len] = 0;
}

/// Add a suggestion to the list; when it is already there keep the best score.
#[allow(clippy::too_many_arguments)]
pub unsafe fn add(
    su: *mut SugInfo,
    target: SugTarget,
    goodword: *const u8,
    badlenarg: i32,
    score: i32,
    altscore: i32,
    had_bonus: bool,
    slang: *mut Slang,
    maxsf: bool,
) {
    // SAFETY: Caller passes live `SugInfo`, NUL-terminated `goodword`, and `badlenarg` bytes in `su.badptr`.
    unsafe {
        let su = &mut *su;
        let good_bytes = CStr::from_ptr(goodword.cast()).to_bytes();
        let bad_bytes = core::slice::from_raw_parts(su.badptr, badlenarg.max(0) as usize);
        // Minimize "badlen" for consistency. Avoids that changing "the the" to "thee the" is
        // added next to changing the first "the" to "thee".
        let (good_u, bad_u) = trim_common_utf8_suffix(good_bytes, bad_bytes);
        let (goodlen, badlen) = (good_u as i32, bad_u as i32);
        if badlen == 0 && goodlen == 0 {
            // goodword doesn't change anything; may happen for "the the" changing the first
            // "the" to itself.
            return;
        }

        let clean = clean_count(su);
        let bad = BadWordView {
            badptr: su.badptr,
            badlen: su.badlen,
            sallang: su.sallang,
            fbadword: &su.fbadword,
            sal_badword: &su.sal_badword,
        };
        let list = match target {
            SugTarget::Main => &mut su.ga,
            SugTarget::Sound => &mut su.sga,
        };

        // Check if the word is already there. Also check the length that is being replaced.
        // "thes," -> "these" is a different suggestion from "thes" -> "these".
        let mut found = false;
        for stp in list.iter_mut() {
            if stp.wordlen == goodlen
                && stp.orglen == badlen
                && bytes_prefix_eq(stp.word_bytes(), good_bytes, good_u)
            {
                // Found it. Remember the word with the lowest score.
                if stp.slang.is_null() {
                    stp.slang = slang;
                }
                let mut new_sug = Suggest {
                    word: Vec::new(),
                    wordlen: 0,
                    orglen: 0,
                    score,
                    altscore,
                    salscore: false,
                    had_bonus,
                    slang: ptr::null_mut(),
                };
                if stp.had_bonus != had_bonus {
                    if had_bonus {
                        rescore_one(&bad, stp);
                    } else {
                        new_sug.word = stp.word.clone();
                        new_sug.wordlen = stp.wordlen;
                        new_sug.slang = stp.slang;
                        new_sug.orglen = badlen;
                        rescore_one(&bad, &mut new_sug);
                    }
                }
                if stp.score > new_sug.score {
                    stp.score = new_sug.score;
                    stp.altscore = new_sug.altscore;
                    stp.had_bonus = new_sug.had_bonus;
                }
                found = true;
                break;
            }
        }

        if !found {
            list.push(Suggest::new(
                &good_bytes[..good_u],
                goodlen,
                badlen,
                score,
                altscore,
                had_bonus,
                slang,
            ));

            // If we have too many suggestions now, sort the list and keep the best
            // suggestions.
            if list.len() > (clean + 50).max(0) as usize {
                if maxsf {
                    su.sfmaxscore = cleanup(list, su.sfmaxscore, clean);
                } else {
                    su.maxscore = cleanup(list, su.maxscore, clean);
                }
            }
        }
    }
}

/// Pure Safe Rust check for whether two NUL-stripped byte slices match across up to `n` bytes
/// (matching C `strncmp(a, b, n) == 0`).
pub fn bytes_prefix_eq(a: &[u8], b: &[u8], n: usize) -> bool {
    let a = &a[..a.len().min(n)];
    let b = &b[..b.len().min(n)];
    a == b
}

/// Remove suggestions that, with the text after the bad word, are still flagged.
pub unsafe fn check(su: *mut SugInfo, target: SugTarget) {
    // SAFETY: Caller passes live `SugInfo` with valid `badptr`.
    unsafe {
        let su = &mut *su;
        let badptr = su.badptr;
        let list = match target {
            SugTarget::Main => &mut su.ga,
            SugTarget::Sound => &mut su.sga,
        };
        if list.is_empty() {
            return;
        }
        let mut longword = [0u8; MAXWLEN + 1];
        list.retain(|item| {
            // Need to append what follows to check for "the the".
            let word_bytes = item.word_bytes();
            let prefix = &word_bytes[..(item.wordlen.max(0) as usize).min(word_bytes.len())];
            let tail = CStr::from_ptr(badptr.add(item.orglen as usize).cast()).to_bytes();
            concat_cstr_truncated(&mut longword, prefix, tail);
            let mut attr = HLF_COUNT;
            lookup::reovim_spell_lookup_check(
                *crate::upcalls::reovim_upcall_l2_undo_global_ptr(19)
                    .cast::<*mut core::ffi::c_void>(),
                longword.as_mut_ptr(),
                &mut attr,
                ptr::null_mut(),
                false,
            );
            attr == HLF_COUNT
        });
    }
}

/// Add a word to the table of banned words.
pub unsafe fn add_banned(su: *mut SugInfo, word: *const u8) {
    // SAFETY: Caller passes live `SugInfo` and NUL-terminated `word`.
    unsafe {
        let bytes = CStr::from_ptr(word.cast()).to_bytes();
        (*su).add_banned_bytes(bytes);
    }
}

/// Free the info put in `su` by the search.
pub fn find_cleanup(su: &mut SugInfo) {
    su.ga.clear();
    su.sga.clear();
    su.banned.clear();
}

/// For the 'spellsuggest' "double" method: add sound-alike scores for the suggestions
/// found by changing the word.
pub unsafe fn score_comp_sal(su: *mut SugInfo) {
    // SAFETY: Caller passes a live `SugInfo` with valid `badptr` and `fbadword`.
    unsafe {
        let su = &mut *su;
        let mut badsound = [0u8; MAXWLEN];
        su.sga.reserve(su.ga.len());
        // Use the sound-folding of the first language that supports it.
        let slang = first_sal_lang();
        if slang.is_null() {
            return;
        }
        // soundfold the bad word
        phonetic::reovim_spell_phonetic_fold(
            slang,
            su.fbadword.as_mut_ptr(),
            true,
            badsound.as_mut_ptr(),
        );
        let bad = BadWordView {
            badptr: su.badptr,
            badlen: su.badlen,
            sallang: su.sallang,
            fbadword: &su.fbadword,
            sal_badword: &su.sal_badword,
        };
        for stp in &su.ga {
            // Case-fold the suggested word, sound-fold it and compute the sound-alike score.
            let score = sal_score(stp, &bad, slang, badsound.as_ptr());
            if score < SCORE_MAXMAX {
                su.sga.push(Suggest {
                    word: stp.word.clone(),
                    wordlen: stp.wordlen,
                    orglen: stp.orglen,
                    score,
                    altscore: 0,
                    salscore: false,
                    had_bonus: false,
                    slang: ptr::null_mut(),
                });
            }
        }
    }
}

/// Pure Safe Rust helper for `score_combine`: interleave `primary` and `secondary`,
/// deduplicating by word text, and truncate to `maxcount`.
pub fn interleave_dedup_truncate(
    primary: Vec<Suggest>,
    secondary: Vec<Suggest>,
    maxcount: usize,
) -> Vec<Suggest> {
    let mut combined: Vec<Suggest> = Vec::with_capacity(primary.len() + secondary.len());
    let mut p_iter = primary.into_iter();
    let mut s_iter = secondary.into_iter();
    loop {
        let p_item = p_iter.next();
        let s_item = s_iter.next();
        if p_item.is_none() && s_item.is_none() {
            break;
        }
        for item in [p_item, s_item].into_iter().flatten() {
            if !combined.iter().any(|k| k.word_bytes() == item.word_bytes()) {
                combined.push(item);
            }
        }
    }
    combined.truncate(maxcount);
    combined
}

/// For the 'spellsuggest' "double" method: combine the results of the two methods into one
/// list, alternating between them.
pub unsafe fn score_combine(su: *mut SugInfo) {
    // SAFETY: Caller passes a live `SugInfo` with valid `badptr`, `badword`, and `fbadword`.
    unsafe {
        let su = &mut *su;
        let mut badsound = [0u8; MAXWLEN];

        // Add the alternate score to su_ga.
        let slang = first_sal_lang();
        if slang.is_null() {
            // Using "double" without sound folding.
            cleanup(&mut su.ga, su.maxscore, su.maxcount);
            return;
        }
        // soundfold the bad word
        phonetic::reovim_spell_phonetic_fold(
            slang,
            su.fbadword.as_mut_ptr(),
            true,
            badsound.as_mut_ptr(),
        );
        let bad = BadWordView {
            badptr: su.badptr,
            badlen: su.badlen,
            sallang: su.sallang,
            fbadword: &su.fbadword,
            sal_badword: &su.sal_badword,
        };
        for stp in &mut su.ga {
            stp.altscore = sal_score(stp, &bad, slang, badsound.as_ptr());
            stp.score = if stp.altscore == SCORE_MAXMAX {
                (stp.score * 3 + SCORE_BIG) / 4
            } else {
                (stp.score * 3 + stp.altscore) / 4
            };
            stp.salscore = false;
        }

        // Add the alternate score to su_sga.
        for stp in &mut su.sga {
            stp.altscore =
                suggest_score::edit_score(slang, su.badword.as_ptr(), stp.word_cstr_ptr());
            stp.score = if stp.score == SCORE_MAXMAX {
                (SCORE_BIG * 7 + stp.altscore) / 8
            } else {
                (stp.score * 7 + stp.altscore) / 8
            };
            stp.salscore = true;
        }

        // Remove bad suggestions, sort the suggestions and truncate at "maxcount" for both
        // lists.
        check(su, SugTarget::Main);
        cleanup(&mut su.ga, su.maxscore, su.maxcount);
        check(su, SugTarget::Sound);
        cleanup(&mut su.sga, su.maxscore, su.maxcount);

        let primary = mem::take(&mut su.ga);
        let secondary = mem::take(&mut su.sga);
        su.ga = interleave_dedup_truncate(primary, secondary, su.maxcount.max(0) as usize);
    }
}

/// Push a copy of the search state one level deeper, starting over at the first byte.
pub unsafe fn go_deeper(stack: *mut u8, depth: i32, score_add: i32) {
    // SAFETY: Caller passes a `TryState` stack with room for `depth + 1`.
    unsafe {
        let from = stack.cast::<TryState>().add(depth as usize);
        let to = from.add(1);
        *to = *from;
        (*to).state = STATE_START;
        (*to).score = (*from).score + score_add;
        (*to).curi = 1; // start just after length byte
        (*to).flags = 0;
    }
}

#[cfg(test)]
mod spell_suggest_list_safe_tests {
    use super::{
        SugInfo, Suggest, bytes_prefix_eq, cleanup, find_cleanup, has_ascii_whitespace,
        interleave_dedup_truncate, skip_non_whitespace_len, strip_ascii_spaces_in_place,
    };
    use core::ptr;

    fn make_sug(word: &[u8], score: i32, altscore: i32) -> Suggest {
        Suggest::new(
            word,
            word.len() as i32,
            word.len() as i32,
            score,
            altscore,
            false,
            ptr::null_mut(),
        )
    }

    #[test]
    fn bytes_prefix_eq_matches_c_strncmp_semantics() {
        assert!(bytes_prefix_eq(b"hello", b"help", 3));
        assert!(!bytes_prefix_eq(b"hello", b"help", 4));
        assert!(bytes_prefix_eq(b"abc", b"abc", 10));
        assert!(!bytes_prefix_eq(b"ab", b"abc", 10));
        assert!(bytes_prefix_eq(b"x", b"y", 0));

        assert_eq!(skip_non_whitespace_len(b"word rest"), 4);
        assert_eq!(skip_non_whitespace_len(b"word\trest"), 4);
        assert_eq!(skip_non_whitespace_len(b" word"), 0);
        assert_eq!(skip_non_whitespace_len(b"solid"), 5);
        assert_eq!(skip_non_whitespace_len(b""), 0);

        assert!(has_ascii_whitespace(b"a b"));
        assert!(has_ascii_whitespace(b"a\tb"));
        assert!(!has_ascii_whitespace(b"solid"));

        let mut buf = *b"t he\tword\0trailing";
        strip_ascii_spaces_in_place(&mut buf);
        assert_eq!(&buf[..8], b"theword\0");

        assert_eq!(
            super::trim_common_utf8_suffix(b"thee the", b"the the"),
            (4, 3)
        );
        assert_eq!(super::trim_common_utf8_suffix(b"same", b"same"), (0, 0));
        assert_eq!(
            super::trim_common_utf8_suffix("café".as_bytes(), "bafé".as_bytes()),
            (1, 1)
        );

        let mut dst = [0u8; 8];
        super::concat_cstr_truncated(&mut dst, b"hello", b" world");
        assert_eq!(&dst, b"hello w\0");
    }

    #[test]
    fn cleanup_sorts_by_score_altscore_and_case_insensitive_word_then_truncates() {
        let mut list = vec![
            make_sug(b"zeta", 20, 5),
            make_sug(b"Beta", 10, 5),
            make_sug(b"alpha", 10, 5),
            make_sug(b"gamma", 10, 2),
        ];
        let new_max = cleanup(&mut list, 999, 3);
        assert_eq!(new_max, 10);
        let words: Vec<&[u8]> = list.iter().map(Suggest::word_bytes).collect();
        assert_eq!(
            words,
            vec![b"gamma".as_slice(), b"alpha".as_slice(), b"Beta".as_slice()]
        );
    }

    #[test]
    fn interleave_dedup_truncate_alternates_and_removes_duplicates() {
        let primary = vec![
            make_sug(b"one", 10, 0),
            make_sug(b"two", 20, 0),
            make_sug(b"three", 30, 0),
        ];
        let secondary = vec![
            make_sug(b"two", 15, 0),
            make_sug(b"four", 25, 0),
            make_sug(b"five", 35, 0),
        ];
        let out = interleave_dedup_truncate(primary, secondary, 4);
        let words: Vec<&[u8]> = out.iter().map(Suggest::word_bytes).collect();
        assert_eq!(
            words,
            vec![
                b"one".as_slice(),
                b"two".as_slice(),
                b"four".as_slice(),
                b"three".as_slice()
            ]
        );
    }

    #[test]
    fn suginfo_banned_and_find_cleanup_round_trip() {
        let mut su = SugInfo::default();
        assert!(!su.is_banned(b"typo"));
        su.add_banned_bytes(b"typo");
        su.add_banned_bytes(b"typo");
        assert!(su.is_banned(b"typo"));
        assert_eq!(su.banned.len(), 1);
        su.ga.push(make_sug(b"type", 10, 0));
        su.sga.push(make_sug(b"tape", 20, 0));
        find_cleanup(&mut su);
        assert!(su.ga.is_empty());
        assert!(su.sga.is_empty());
        assert!(su.banned.is_empty());
    }
}
