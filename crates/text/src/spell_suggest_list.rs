//! The list of spelling suggestions: adding, banning, rescoring with sound-alike scores,
//! pruning, and combining the word-based and sound-based lists.
use crate::spell_characters::{self as characters, OFF_B_LANGP};
use crate::spell_lookup as lookup;
use crate::spell_models::{Language, Slang};
use crate::spell_phonetic as phonetic;
use crate::spell_suggest_score as suggest_score;
use crate::spell_suggest_walk::TryState;
use reovim_base::{garray::GArray, utf8};
use std::collections::HashSet;

const HLF_COUNT: i32 = 82;
use core::{mem, ptr};

const MAXWLEN: usize = 254;
const SCORE_INS: i32 = 96;
const SCORE_BIG: i32 = SCORE_INS * 3;
const SCORE_MAXMAX: i32 = 999999;
const STATE_START: i32 = 0;

pub struct Suggest {
    pub word: Vec<u8>,
    pub wordlen: i32,
    pub orglen: i32,
    pub score: i32,
    pub altscore: i32,
    pub salscore: bool,
    pub had_bonus: bool,
    pub slang: *mut Slang,
}

impl Suggest {
    /// Build an owned NUL-terminated suggestion word buffer from `bytes`.
    pub fn owned_word(bytes: &[u8]) -> Vec<u8> {
        let mut buf = Vec::with_capacity(bytes.len() + 1);
        buf.extend_from_slice(bytes);
        buf.push(0);
        buf
    }

    /// Return the suggestion word bytes without the trailing NUL terminator.
    #[inline]
    pub fn word_bytes(&self) -> &[u8] {
        let len = self
            .word
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(self.word.len());
        &self.word[..len]
    }

    /// Return a raw pointer to the NUL-terminated suggestion word bytes.
    #[inline]
    pub fn word_ptr(&self) -> *const u8 {
        self.word.as_ptr()
    }
}
pub struct SugInfo {
    pub ga: Vec<Suggest>,
    pub maxcount: i32,
    pub maxscore: i32,
    pub sfmaxscore: i32,
    pub sga: Vec<Suggest>,
    pub badline: Vec<u8>,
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
            badline: Vec::new(),
            badlen: 0,
            badflags: 0,
            badword: [0; MAXWLEN],
            fbadword: [0; MAXWLEN],
            sal_badword: [0; MAXWLEN],
            banned: HashSet::new(),
            sallang: ptr::null_mut(),
        }
    }
}

impl SugInfo {
    pub fn add_banned_bytes(&mut self, word: &[u8]) {
        if !self.banned.contains(word) {
            self.banned.insert(word.to_vec());
        }
    }

    pub fn is_banned_bytes(&self, word: &[u8]) -> bool {
        self.banned.contains(word)
    }

    pub fn clear_lists(&mut self) {
        self.ga.clear();
        self.sga.clear();
        self.banned.clear();
    }

    #[inline]
    pub fn badline_bytes(&self) -> &[u8] {
        characters::cstr_slice(&self.badline)
    }

    #[inline]
    pub fn badword_bytes(&self) -> &[u8] {
        characters::cstr_slice(&self.badword)
    }

    #[inline]
    pub fn fbadword_bytes(&self) -> &[u8] {
        characters::cstr_slice(&self.fbadword)
    }

    #[inline]
    pub fn sal_badword_bytes(&self) -> &[u8] {
        characters::cstr_slice(&self.sal_badword)
    }
}

/// Immutable view of the bad-word metadata on `SugInfo` needed during rescoring,
/// allowing callers to mutate `su.ga`/`su.sga` without raw-pointer aliasing.
#[derive(Clone, Copy)]
struct SalContext<'a> {
    badline: &'a [u8],
    badlen: i32,
    sallang: *mut Slang,
    fbadword: &'a [u8],
    sal_badword: &'a [u8],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SugTarget {
    Main,
    Sound,
}

#[inline]
pub fn win_langs() -> *mut GArray {
    // SAFETY: global slot 19 is `curwin`, a live window on the main editor thread whose
    // `w_s` synblock embeds the `b_langp` array at `OFF_B_LANGP`; only an address is computed.
    unsafe {
        characters::syntax(
            *crate::upcalls::reovim_upcall_l2_undo_global_ptr(19).cast::<*mut core::ffi::c_void>(),
        )
        .cast::<u8>()
        .add(OFF_B_LANGP)
        .cast::<GArray>()
    }
}

/// Safe main-thread slice of the current window's loaded `Language` entries.
pub fn win_lang_slice<'a>() -> &'a [Language] {
    // SAFETY: `win_langs()` points to the current window's live `b_langp` `GArray`.
    unsafe {
        let langs = win_langs();
        if (*langs).len <= 0 || (*langs).data.is_null() {
            &[]
        } else {
            core::slice::from_raw_parts((*langs).data.cast::<Language>(), (*langs).len as usize)
        }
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
fn first_sal_lang() -> Option<*mut Slang> {
    for lp in win_lang_slice() {
        // SAFETY: Each `Language::lp_slang` in `b_langp` points to a live `Slang` on the main thread.
        if unsafe { (*lp.lp_slang).sl_sal.has_rules() } {
            return Some(lp.lp_slang);
        }
    }
    None
}

/// Sound-alike score of suggestion `stp` against the bad word, whose sound-folded form for
/// the default length is `badsound`.
fn sal_score(stp: &Suggest, ctx: SalContext<'_>, slang: &Slang, badsound: &[u8]) -> i32 {
    let mut badsound2 = [0u8; MAXWLEN];
    let mut fword = [0u8; MAXWLEN];
    let mut goodsound = [0u8; MAXWLEN];
    let mut goodword = [0u8; MAXWLEN];
    let badlen = ctx.badlen;

    let lendiff = badlen - stp.orglen;
    let pbad: &[u8] = if lendiff >= 0 {
        badsound
    } else {
        // soundfold the bad word with more characters following
        let extended_len = (stp.orglen.max(0) as usize).min(ctx.badline.len());
        let extended = &ctx.badline[..extended_len];
        let after = ctx
            .badline
            .get(badlen.max(0) as usize)
            .copied()
            .unwrap_or(0);
        characters::casefold_curwin(extended, &mut fword);
        // When joining two words the sound often changes a lot. E.g., "t he" sounds like
        // "t h" while "the" sounds like "@". Avoid that by removing the space. Don't do
        // it when the good word also contains a space.
        let good_word = stp.word_bytes();
        if (after == b' ' || after == b'\t') && !has_ascii_whitespace(good_word) {
            strip_ascii_spaces_in_place(&mut fword);
        }
        phonetic::fold(slang, characters::cstr_slice(&fword), true, &mut badsound2);
        characters::cstr_slice(&badsound2)
    };

    let pgood: &[u8] = if lendiff > 0 && stp.wordlen + lendiff < MAXWLEN as i32 {
        // Add part of the bad word to the good word, so that we soundfold what replaces
        // the bad word.
        let src = stp.word_bytes();
        let copy_len = src.len().min(MAXWLEN - 1);
        goodword[..copy_len].copy_from_slice(&src[..copy_len]);
        let at = stp.wordlen as usize;
        let tail_start = (badlen - lendiff).max(0) as usize;
        let tail = ctx
            .badline
            .get(tail_start..tail_start + lendiff as usize)
            .unwrap_or(&[]);
        goodword[at..at + tail.len()].copy_from_slice(tail);
        goodword[at + tail.len()] = 0;
        &goodword[..at + tail.len()]
    } else {
        stp.word_bytes()
    };

    // Sound-fold the word and compute the score for the difference.
    phonetic::fold(slang, pgood, false, &mut goodsound);
    suggest_score::soundalike_score(characters::cstr_slice(&goodsound), pbad)
}

/// Recompute the score of one suggestion using its sound-alike score.
fn rescore_one(ctx: SalContext<'_>, stp: &mut Suggest) {
    let slang_ptr = stp.slang;
    if slang_ptr.is_null() || stp.had_bonus {
        return;
    }
    // SAFETY: Non-null `stp.slang` points to a live dictionary `Slang` on the main thread.
    let slang = unsafe { &*slang_ptr };
    if !slang.sl_sal.has_rules() {
        return;
    }
    let mut sal_badword = [0u8; MAXWLEN];
    let p: &[u8] = if slang_ptr == ctx.sallang {
        ctx.sal_badword
    } else {
        phonetic::fold(slang, ctx.fbadword, true, &mut sal_badword);
        characters::cstr_slice(&sal_badword)
    };
    stp.altscore = sal_score(stp, ctx, slang, p);
    if stp.altscore == SCORE_MAXMAX {
        stp.altscore = SCORE_BIG;
    }
    stp.score = (3 * stp.score + stp.altscore) / 4;
    stp.had_bonus = true;
}

/// Recompute the score for all suggestions if sound-folding is possible.
pub fn rescore(su: &mut SugInfo) {
    if su.sallang.is_null() {
        return;
    }
    let ctx = SalContext {
        badline: characters::cstr_slice(&su.badline),
        badlen: su.badlen,
        sallang: su.sallang,
        fbadword: characters::cstr_slice(&su.fbadword),
        sal_badword: characters::cstr_slice(&su.sal_badword),
    };
    for stp in &mut su.ga {
        rescore_one(ctx, stp);
    }
}

/// Sort the suggestions and keep the best `keep`; returns the new maximum score.
pub fn cleanup(list: &mut Vec<Suggest>, maxscore: i32, keep: i32) -> i32 {
    if list.is_empty() {
        return maxscore;
    }
    // SAFETY: `Suggest` is bitwise movable (`Unpin`) for in-place `qsort` swaps and `sug_compare` only reads `&Suggest`.
    unsafe {
        // Sort the list using libc qsort to preserve exact C tie-breaking before truncation.
        unsafe extern "C" fn sug_qsort_cmp(
            a: *const core::ffi::c_void,
            b: *const core::ffi::c_void,
        ) -> i32 {
            // SAFETY: `qsort` passes pointers to live `Suggest` elements inside `list`.
            unsafe { suggest_score::sug_compare(&*a.cast::<Suggest>(), &*b.cast::<Suggest>()) }
        }
        reovim_base::libc_ext::qsort(
            list.as_mut_ptr().cast(),
            list.len(),
            size_of::<Suggest>(),
            sug_qsort_cmp,
        );
    }
    // Truncate the list to the number of suggestions that will be displayed.
    let keep_u = keep.max(0) as usize;
    if list.len() > keep_u {
        list.truncate(keep_u);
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
pub fn add(
    su: &mut SugInfo,
    target: SugTarget,
    good_bytes: &[u8],
    badlenarg: i32,
    score: i32,
    altscore: i32,
    had_bonus: bool,
    slang: *mut Slang,
    maxsf: bool,
) {
    // Minimize "badlen" for consistency. Avoids that changing "the the" to "thee the" is
    // added next to changing the first "the" the "thee".
    let bad_line = characters::cstr_slice(&su.badline);
    let bad_bytes = &bad_line[..(badlenarg.max(0) as usize).min(bad_line.len())];
    let (good_u, bad_u) = trim_common_utf8_suffix(good_bytes, bad_bytes);
    let (goodlen, badlen) = (good_u as i32, bad_u as i32);
    if badlen == 0 && goodlen == 0 {
        // goodword doesn't change anything; may happen for "the the" changing the first
        // "the" to itself.
        return;
    }

    let ctx = SalContext {
        badline: characters::cstr_slice(&su.badline),
        badlen: su.badlen,
        sallang: su.sallang,
        fbadword: characters::cstr_slice(&su.fbadword),
        sal_badword: characters::cstr_slice(&su.sal_badword),
    };
    let clean = clean_count(su);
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
            && bytes_prefix_eq(stp.word_bytes(), good_bytes, goodlen as usize)
        {
            // Found it. Remember the word with the lowest score.
            if stp.slang.is_null() {
                stp.slang = slang;
            }
            let (mut new_score, mut new_altscore, mut new_had_bonus) = (score, altscore, had_bonus);
            if stp.had_bonus != had_bonus {
                if had_bonus {
                    rescore_one(ctx, stp);
                } else {
                    let mut new_sug = Suggest {
                        word: stp.word.clone(),
                        wordlen: stp.wordlen,
                        orglen: badlen,
                        score,
                        altscore,
                        salscore: false,
                        had_bonus,
                        slang: stp.slang,
                    };
                    rescore_one(ctx, &mut new_sug);
                    new_score = new_sug.score;
                    new_altscore = new_sug.altscore;
                    new_had_bonus = new_sug.had_bonus;
                }
            }
            if stp.score > new_score {
                stp.score = new_score;
                stp.altscore = new_altscore;
                stp.had_bonus = new_had_bonus;
            }
            found = true;
            break;
        }
    }

    if !found {
        // Add a suggestion.
        list.push(Suggest {
            word: Suggest::owned_word(&good_bytes[..goodlen as usize]),
            wordlen: goodlen,
            orglen: badlen,
            score,
            altscore,
            salscore: false,
            had_bonus,
            slang,
        });

        // If we have too many suggestions now, sort the list and keep the best
        // suggestions.
        if list.len() as i32 > clean + 50 {
            if maxsf {
                su.sfmaxscore = cleanup(list, su.sfmaxscore, clean);
            } else {
                su.maxscore = cleanup(list, su.maxscore, clean);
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
pub fn check(su: &mut SugInfo, target: SugTarget) {
    let badline_bytes = characters::cstr_slice(&su.badline);
    let list = match target {
        SugTarget::Main => &mut su.ga,
        SugTarget::Sound => &mut su.sga,
    };
    if list.is_empty() {
        return;
    }
    let mut longword = [0u8; MAXWLEN + 1];
    let mut i = list.len();
    while i > 0 {
        i -= 1;
        let item = &list[i];
        // Need to append what follows to check for "the the".
        let word_bytes = item.word_bytes();
        let prefix = &word_bytes[..(item.wordlen.max(0) as usize).min(word_bytes.len())];
        let tail = badline_bytes
            .get(item.orglen.max(0) as usize..)
            .unwrap_or(&[]);
        concat_cstr_truncated(&mut longword, prefix, tail);
        let mut attr = HLF_COUNT;
        // SAFETY: Main-thread call to `reovim_spell_lookup_check` with NUL-terminated `longword`.
        unsafe {
            lookup::reovim_spell_lookup_check(
                *crate::upcalls::reovim_upcall_l2_undo_global_ptr(19)
                    .cast::<*mut core::ffi::c_void>(),
                longword.as_mut_ptr(),
                &mut attr,
                ptr::null_mut(),
                false,
            );
        }
        if attr != HLF_COUNT {
            // Remove this entry.
            list.remove(i);
        }
    }
}
/// Free the info put in `su` by the search.
pub fn find_cleanup(su: &mut SugInfo) {
    su.clear_lists();
}
/// For the 'spellsuggest' "double" method: add sound-alike scores for the suggestions
/// found by changing the word.
pub fn score_comp_sal(su: &mut SugInfo) {
    let mut badsound = [0u8; MAXWLEN];
    su.sga.reserve(su.ga.len());
    // Use the sound-folding of the first language that supports it.
    let Some(slang_ptr) = first_sal_lang() else {
        return;
    };
    // SAFETY: `first_sal_lang` returned a live `Slang` from the current window's `b_langp`.
    let slang = unsafe { &*slang_ptr };
    // soundfold the bad word
    phonetic::fold(slang, su.fbadword_bytes(), true, &mut badsound);
    let badsound_bytes = characters::cstr_slice(&badsound);
    let ctx = SalContext {
        badline: characters::cstr_slice(&su.badline),
        badlen: su.badlen,
        sallang: su.sallang,
        fbadword: characters::cstr_slice(&su.fbadword),
        sal_badword: characters::cstr_slice(&su.sal_badword),
    };
    for stp in &su.ga {
        // Case-fold the suggested word, sound-fold it and compute the sound-alike score.
        let score = sal_score(stp, ctx, slang, badsound_bytes);
        if score < SCORE_MAXMAX {
            // Add the suggestion.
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
/// For the 'spellsuggest' "double" method: combine the results of the two methods into one
/// list, alternating between them.
pub fn score_combine(su: &mut SugInfo) {
    let mut badsound = [0u8; MAXWLEN];

    // Add the alternate score to su_ga.
    let Some(slang_ptr) = first_sal_lang() else {
        // Using "double" without sound folding.
        let maxscore = su.maxscore;
        let maxcount = su.maxcount;
        cleanup(&mut su.ga, maxscore, maxcount);
        return;
    };
    // SAFETY: `first_sal_lang` returned a live `Slang` from the current window's `b_langp`.
    let slang = unsafe { &*slang_ptr };
    // soundfold the bad word
    phonetic::fold(slang, su.fbadword_bytes(), true, &mut badsound);
    let badsound_bytes = characters::cstr_slice(&badsound);
    let ctx = SalContext {
        badline: characters::cstr_slice(&su.badline),
        badlen: su.badlen,
        sallang: su.sallang,
        fbadword: characters::cstr_slice(&su.fbadword),
        sal_badword: characters::cstr_slice(&su.sal_badword),
    };
    for stp in &mut su.ga {
        stp.altscore = sal_score(stp, ctx, slang, badsound_bytes);
        stp.score = if stp.altscore == SCORE_MAXMAX {
            (stp.score * 3 + SCORE_BIG) / 4
        } else {
            (stp.score * 3 + stp.altscore) / 4
        };
        stp.salscore = false;
    }

    // Add the alternate score to su_sga.
    let badword = characters::cstr_slice(&su.badword);
    for stp in &mut su.sga {
        stp.altscore = suggest_score::edit_score(Some(slang), badword, stp.word_bytes());
        stp.score = if stp.score == SCORE_MAXMAX {
            (SCORE_BIG * 7 + stp.altscore) / 8
        } else {
            (stp.score * 7 + stp.altscore) / 8
        };
        stp.salscore = true;
    }

    // Remove bad suggestions, sort the suggestions and truncate at "maxcount" for both
    // lists.
    let maxscore = su.maxscore;
    let maxcount = su.maxcount;
    check(su, SugTarget::Main);
    cleanup(&mut su.ga, maxscore, maxcount);
    check(su, SugTarget::Sound);
    cleanup(&mut su.sga, maxscore, maxcount);

    let mut ga_iter = mem::take(&mut su.ga).into_iter();
    let mut sga_iter = mem::take(&mut su.sga).into_iter();
    let mut ga: Vec<Suggest> = Vec::with_capacity(ga_iter.len() + sga_iter.len());
    loop {
        // round 1: get a suggestion from su_ga
        // round 2: get a suggestion from su_sga
        let a = ga_iter.next();
        let b = sga_iter.next();
        if a.is_none() && b.is_none() {
            break;
        }
        for item in [a, b].into_iter().flatten() {
            // Don't add a word if it's already there.
            if !ga.iter().any(|prev| prev.word_bytes() == item.word_bytes()) {
                ga.push(item);
            }
        }
    }

    // Truncate the list to the number of suggestions that will be displayed.
    ga.truncate(maxcount.max(0) as usize);
    su.ga = ga;
}
/// Push a copy of the search state one level deeper, starting over at the first byte.
pub fn go_deeper(stack: &mut [TryState], depth: usize, score_add: i32) {
    let mut next = stack[depth];
    next.state = STATE_START;
    next.score += score_add;
    next.curi = 1; // start just after length byte
    next.flags = 0;
    stack[depth + 1] = next;
}

#[cfg(test)]
mod spell_suggest_list_safe_tests {
    use super::{
        bytes_prefix_eq, has_ascii_whitespace, skip_non_whitespace_len, strip_ascii_spaces_in_place,
    };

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
            (3, 2)
        );
        assert_eq!(
            super::trim_common_utf8_suffix(b"thex the", b"the the"),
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

        let mut su = super::SugInfo::default();
        assert!(!su.is_banned_bytes(b"bad"));
        su.add_banned_bytes(b"bad");
        assert!(su.is_banned_bytes(b"bad"));
        assert!(!su.is_banned_bytes(b"good"));

        let s1 = super::Suggest {
            word: super::Suggest::owned_word(b"alpha"),
            wordlen: 5,
            orglen: 4,
            score: 100,
            altscore: 50,
            salscore: false,
            had_bonus: false,
            slang: core::ptr::null_mut(),
        };
        let s2 = super::Suggest {
            word: super::Suggest::owned_word(b"beta"),
            wordlen: 4,
            orglen: 4,
            score: 100,
            altscore: 50,
            salscore: false,
            had_bonus: false,
            slang: core::ptr::null_mut(),
        };
        assert_eq!(s1.word_bytes(), b"alpha");
        assert_eq!(s1.word.last(), Some(&0));
        assert!(crate::spell_suggest_score::sug_compare(&s1, &s2) < 0);
        su.ga.push(s1);
        su.sga.push(s2);
        su.clear_lists();
        assert!(su.ga.is_empty());
        assert!(su.sga.is_empty());
        assert!(!su.is_banned_bytes(b"bad"));

        let mut stack = [
            super::TryState {
                state: 9,
                score: 10,
                arridx: 5,
                curi: 7,
                fidx: 2,
                fidxtry: 1,
                twordlen: 3,
                prefixdepth: 0,
                flags: 0xff,
                tcharlen: 1,
                tcharidx: 0,
                isdiff: 0,
                fcharstart: 0,
                prewordlen: 0,
                splitoff: 0,
                splitfidx: 0,
                complen: 0,
                compsplit: 0,
                save_badflags: 0,
                delidx: 0,
            },
            super::TryState {
                state: 0,
                score: 0,
                arridx: 0,
                curi: 0,
                fidx: 0,
                fidxtry: 0,
                twordlen: 0,
                prefixdepth: 0,
                flags: 0,
                tcharlen: 0,
                tcharidx: 0,
                isdiff: 0,
                fcharstart: 0,
                prewordlen: 0,
                splitoff: 0,
                splitfidx: 0,
                complen: 0,
                compsplit: 0,
                save_badflags: 0,
                delidx: 0,
            },
        ];
        super::go_deeper(&mut stack, 0, 42);
        assert_eq!(stack[1].state, super::STATE_START);
        assert_eq!(stack[1].score, 52);
        assert_eq!(stack[1].curi, 1);
        assert_eq!(stack[1].flags, 0);
        assert_eq!(stack[1].arridx, 5);
    }
}
