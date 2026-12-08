//! The list of spelling suggestions: adding, banning, rescoring with sound-alike scores,
//! pruning, and combining the word-based and sound-based lists.
use crate::spell_characters::{self as characters, OFF_B_LANGP};
use crate::spell_lookup as lookup;
use crate::spell_models::{Language, Slang};
use crate::spell_phonetic as phonetic;
use crate::spell_suggest_score as suggest_score;
use crate::spell_suggest_walk::TryState;
use reovim_base::{
    garray::{self, GArray},
    hash::reovim_hash_hash,
    hashtab::{self, HashTable},
    utf8,
};

const HLF_COUNT: i32 = 82;
use core::{ffi::CStr, mem, ptr};
use reovim_base::allocation;

const MAXWLEN: usize = 254;
const SCORE_INS: i32 = 96;
const SCORE_BIG: i32 = SCORE_INS * 3;
const SCORE_MAXMAX: i32 = 999999;
const STATE_START: i32 = 0;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Suggest {
    pub word: *mut u8,
    pub wordlen: i32,
    pub orglen: i32,
    pub score: i32,
    pub altscore: i32,
    pub salscore: bool,
    pub had_bonus: bool,
    pub slang: *mut Slang,
}
#[repr(C)]
pub struct SugInfo {
    pub ga: GArray,
    pub maxcount: i32,
    pub maxscore: i32,
    pub sfmaxscore: i32,
    pub sga: GArray,
    pub badptr: *mut u8,
    pub badlen: i32,
    pub badflags: i32,
    pub badword: [u8; MAXWLEN],
    pub fbadword: [u8; MAXWLEN],
    pub sal_badword: [u8; MAXWLEN],
    pub banned: HashTable,
    pub sallang: *mut Slang,
}
const _: () = assert!(
    mem::size_of::<Suggest>() == 40
        && mem::offset_of!(Suggest, slang) == 32
        && mem::offset_of!(SugInfo, sga) == 40
        && mem::offset_of!(SugInfo, badptr) == 64
        && mem::offset_of!(SugInfo, badword) == 80
        && mem::offset_of!(SugInfo, sal_badword) == 588
        && mem::offset_of!(SugInfo, banned) == 848
        && mem::offset_of!(SugInfo, sallang) == 848 + mem::size_of::<HashTable>()
);

#[inline]
pub unsafe fn win_langs() -> *mut GArray {
    unsafe {
        characters::syntax(
            *crate::upcalls::reovim_upcall_l2_undo_global_ptr(19).cast::<*mut core::ffi::c_void>(),
        )
        .cast::<u8>()
        .add(OFF_B_LANGP)
        .cast::<GArray>()
    }
}
use crate::spell_affix::strlen;
unsafe fn items<'a>(gap: *const GArray) -> &'a mut [Suggest] {
    unsafe {
        if (*gap).len <= 0 {
            return &mut [];
        }
        core::slice::from_raw_parts_mut((*gap).data.cast(), (*gap).len as usize)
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
    stp: *const Suggest,
    su: *mut SugInfo,
    slang: *mut Slang,
    badsound: *const u8,
) -> i32 {
    unsafe {
        let mut badsound2 = [0u8; MAXWLEN];
        let mut fword = [0u8; MAXWLEN];
        let mut goodsound = [0u8; MAXWLEN];
        let mut goodword = [0u8; MAXWLEN];
        let badptr = (*su).badptr;
        let badlen = (*su).badlen;

        let lendiff = badlen - (*stp).orglen;
        let pbad = if lendiff >= 0 {
            badsound
        } else {
            // soundfold the bad word with more characters following
            characters::reovim_spell_casefold(
                *crate::upcalls::reovim_upcall_l2_undo_global_ptr(19)
                    .cast::<*mut core::ffi::c_void>(),
                badptr,
                (*stp).orglen,
                fword.as_mut_ptr(),
                MAXWLEN as i32,
            );
            // When joining two words the sound often changes a lot. E.g., "t he" sounds like
            // "t h" while "the" sounds like "@". Avoid that by removing the space. Don't do
            // it when the good word also contains a space.
            let after = *badptr.add(badlen as usize);
            let good_word = CStr::from_ptr((*stp).word.cast()).to_bytes();
            if (after == b' ' || after == b'\t') && !has_ascii_whitespace(good_word) {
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

        let pgood = if lendiff > 0 && (*stp).wordlen + lendiff < MAXWLEN as i32 {
            // Add part of the bad word to the good word, so that we soundfold what replaces
            // the bad word.
            let wordlen = strlen((*stp).word);
            ptr::copy_nonoverlapping((*stp).word, goodword.as_mut_ptr(), wordlen + 1);
            let at = (*stp).wordlen as usize;
            ptr::copy_nonoverlapping(
                badptr.add((badlen - lendiff) as usize),
                goodword.as_mut_ptr().add(at),
                lendiff as usize,
            );
            goodword[at + lendiff as usize] = 0;
            goodword.as_ptr()
        } else {
            (*stp).word.cast_const()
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
unsafe fn rescore_one(su: *mut SugInfo, stp: *mut Suggest) {
    unsafe {
        let slang = (*stp).slang;
        let mut sal_badword = [0u8; MAXWLEN];
        // Only rescore suggestions that have no sal score yet and do have a language.
        if !slang.is_null() && (*slang).sl_sal.len > 0 && !(*stp).had_bonus {
            let p = if slang == (*su).sallang {
                (*su).sal_badword.as_ptr()
            } else {
                phonetic::reovim_spell_phonetic_fold(
                    slang,
                    (*su).fbadword.as_mut_ptr(),
                    true,
                    sal_badword.as_mut_ptr(),
                );
                sal_badword.as_ptr()
            };
            (*stp).altscore = sal_score(stp, su, slang, p);
            if (*stp).altscore == SCORE_MAXMAX {
                (*stp).altscore = SCORE_BIG;
            }
            (*stp).score = (3 * (*stp).score + (*stp).altscore) / 4;
            (*stp).had_bonus = true;
        }
    }
}
/// Recompute the score for all suggestions if sound-folding is possible.
pub unsafe fn rescore(su: *mut SugInfo) {
    unsafe {
        if !(*su).sallang.is_null() {
            for i in 0..(*su).ga.len.max(0) as usize {
                rescore_one(su, (*su).ga.data.cast::<Suggest>().add(i));
            }
        }
    }
}
/// Sort the suggestions and keep the best `keep`; returns the new maximum score.
pub unsafe fn cleanup(gap: *mut GArray, maxscore: i32, keep: i32) -> i32 {
    unsafe {
        if (*gap).len <= 0 {
            return maxscore;
        }
        // Sort the list using libc qsort to preserve exact C tie-breaking before truncation.
        unsafe extern "C" fn sug_qsort_cmp(
            a: *const core::ffi::c_void,
            b: *const core::ffi::c_void,
        ) -> i32 {
            unsafe { suggest_score::sug_compare(a.cast(), b.cast()) }
        }
        reovim_base::libc_ext::qsort(
            (*gap).data.cast(),
            (*gap).len as usize,
            size_of::<Suggest>(),
            sug_qsort_cmp,
        );
        // Truncate the list to the number of suggestions that will be displayed.
        if (*gap).len > keep {
            let stp: *mut Suggest = (*gap).data.cast();
            for i in keep..(*gap).len {
                allocation::xfree((*stp.add(i as usize)).word.cast());
            }
            (*gap).len = keep;
            if keep >= 1 {
                return (*stp.add(keep as usize - 1)).score;
            }
        }
        maxscore
    }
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
    gap: *mut GArray,
    goodword: *const u8,
    badlenarg: i32,
    score: i32,
    altscore: i32,
    had_bonus: bool,
    slang: *mut Slang,
    maxsf: bool,
) {
    // SAFETY: Caller passes live `SugInfo`, `GArray`, NUL-terminated `goodword`, and `badlenarg` bytes in `su.badptr`.
    unsafe {
        let badptr = (*su).badptr;
        // Minimize "badlen" for consistency. Avoids that changing "the the" to "thee the" is
        // added next to changing the first "the" the "thee".
        let good_bytes = CStr::from_ptr(goodword.cast()).to_bytes();
        let bad_bytes = core::slice::from_raw_parts(badptr, badlenarg.max(0) as usize);
        let (good_u, bad_u) = trim_common_utf8_suffix(good_bytes, bad_bytes);
        let (goodlen, badlen) = (good_u as i32, bad_u as i32);
        if badlen == 0 && goodlen == 0 {
            // goodword doesn't change anything; may happen for "the the" changing the first
            // "the" to itself.
            return;
        }

        // Check if the word is already there. Also check the length that is being replaced.
        // "thes," -> "these" is a different suggestion from "thes" -> "these".
        let mut found = false;
        for i in 0..(*gap).len.max(0) as usize {
            let stp = (*gap).data.cast::<Suggest>().add(i);
            if (*stp).wordlen == goodlen
                && (*stp).orglen == badlen
                && bytes_prefix_eq(
                    CStr::from_ptr((*stp).word.cast()).to_bytes(),
                    CStr::from_ptr(goodword.cast()).to_bytes(),
                    goodlen as usize,
                )
            {
                // Found it. Remember the word with the lowest score.
                if (*stp).slang.is_null() {
                    (*stp).slang = slang;
                }
                let mut new_sug = Suggest {
                    word: ptr::null_mut(),
                    wordlen: 0,
                    orglen: 0,
                    score,
                    altscore,
                    salscore: false,
                    had_bonus,
                    slang: ptr::null_mut(),
                };
                if (*stp).had_bonus != had_bonus {
                    if had_bonus {
                        rescore_one(su, stp);
                    } else {
                        new_sug.word = (*stp).word;
                        new_sug.wordlen = (*stp).wordlen;
                        new_sug.slang = (*stp).slang;
                        new_sug.orglen = badlen;
                        rescore_one(su, &mut new_sug);
                    }
                }
                if (*stp).score > new_sug.score {
                    (*stp).score = new_sug.score;
                    (*stp).altscore = new_sug.altscore;
                    (*stp).had_bonus = new_sug.had_bonus;
                }
                found = true;
                break;
            }
        }

        if !found {
            // Add a suggestion.
            garray::ga_grow(gap, 1);
            let stp = (*gap).data.cast::<Suggest>().add((*gap).len as usize);
            (*gap).len += 1;
            (*stp).word = allocation::xmemdupz(goodword.cast(), goodlen as usize);
            (*stp).wordlen = goodlen;
            (*stp).score = score;
            (*stp).altscore = altscore;
            (*stp).had_bonus = had_bonus;
            (*stp).orglen = badlen;
            (*stp).slang = slang;

            // If we have too many suggestions now, sort the list and keep the best
            // suggestions.
            let clean = clean_count(&*su);
            if (*gap).len > clean + 50 {
                if maxsf {
                    (*su).sfmaxscore = cleanup(gap, (*su).sfmaxscore, clean);
                } else {
                    (*su).maxscore = cleanup(gap, (*su).maxscore, clean);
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
pub unsafe fn check(su: *mut SugInfo, gap: *mut GArray) {
    // SAFETY: Caller passes live `SugInfo` and `GArray` of owned `Suggest` entries.
    unsafe {
        if (*gap).len == 0 {
            return;
        }
        let stp: *mut Suggest = (*gap).data.cast();
        let mut longword = [0u8; MAXWLEN + 1];
        let mut i = (*gap).len - 1;
        while i >= 0 {
            let item = stp.add(i as usize);
            // Need to append what follows to check for "the the".
            let word_bytes = CStr::from_ptr((*item).word.cast()).to_bytes();
            let prefix = &word_bytes[..((*item).wordlen.max(0) as usize).min(word_bytes.len())];
            let tail = CStr::from_ptr((*su).badptr.add((*item).orglen as usize).cast()).to_bytes();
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
            if attr != HLF_COUNT {
                // Remove this entry.
                allocation::xfree((*item).word.cast());
                (*gap).len -= 1;
                if i < (*gap).len {
                    ptr::copy(item.add(1), item, ((*gap).len - i) as usize);
                }
            }
            i -= 1;
        }
    }
}
/// Add a word to the table of banned words.
pub unsafe fn add_banned(su: *mut SugInfo, word: *const u8) {
    unsafe {
        let hash = reovim_hash_hash(word);
        let word_len = strlen(word);
        let table = ptr::addr_of_mut!((*su).banned);
        let hi =
            hashtab::reovim_hash_lookup_host((*table).array, (*table).mask, word, word_len, hash);
        if !(*hi).key.is_null() && (*hi).key != hashtab::removed() {
            // already present
            return;
        }
        let s = allocation::xmemdupz(word.cast(), word_len);
        hashtab::reovim_hash_add_item_full(table, hi, s, hash);
    }
}
/// Free the info put in `su` by the search.
pub unsafe fn find_cleanup(su: *mut SugInfo) {
    unsafe {
        for gap in [ptr::addr_of_mut!((*su).ga), ptr::addr_of_mut!((*su).sga)] {
            if !(*gap).data.is_null() {
                for item in items(gap) {
                    allocation::xfree(item.word.cast());
                }
            }
            garray::ga_clear(gap);
        }
        // Free the banned words.
        hashtab::reovim_hash_clear_all(ptr::addr_of_mut!((*su).banned), 0);
    }
}
/// For the 'spellsuggest' "double" method: add sound-alike scores for the suggestions
/// found by changing the word.
pub unsafe fn score_comp_sal(su: *mut SugInfo) {
    unsafe {
        let mut badsound = [0u8; MAXWLEN];
        let sga = ptr::addr_of_mut!((*su).sga);
        garray::ga_grow(sga, (*su).ga.len);
        // Use the sound-folding of the first language that supports it.
        let slang = first_sal_lang();
        if slang.is_null() {
            return;
        }
        // soundfold the bad word
        phonetic::reovim_spell_phonetic_fold(
            slang,
            (*su).fbadword.as_mut_ptr(),
            true,
            badsound.as_mut_ptr(),
        );
        for i in 0..(*su).ga.len.max(0) as usize {
            let stp = (*su).ga.data.cast::<Suggest>().add(i);
            // Case-fold the suggested word, sound-fold it and compute the sound-alike score.
            let score = sal_score(stp, su, slang, badsound.as_ptr());
            if score < SCORE_MAXMAX {
                // Add the suggestion.
                let sstp = (*sga).data.cast::<Suggest>().add((*sga).len as usize);
                (*sstp).word = allocation::xmemdupz((*stp).word.cast(), strlen((*stp).word));
                (*sstp).wordlen = (*stp).wordlen;
                (*sstp).score = score;
                (*sstp).altscore = 0;
                (*sstp).orglen = (*stp).orglen;
                (*sga).len += 1;
            }
        }
    }
}
/// For the 'spellsuggest' "double" method: combine the results of the two methods into one
/// list, alternating between them.
pub unsafe fn score_combine(su: *mut SugInfo) {
    unsafe {
        let mut badsound = [0u8; MAXWLEN];
        let ga_p = ptr::addr_of_mut!((*su).ga);
        let sga_p = ptr::addr_of_mut!((*su).sga);

        // Add the alternate score to su_ga.
        let slang = first_sal_lang();
        if slang.is_null() {
            // Using "double" without sound folding.
            cleanup(ga_p, (*su).maxscore, (*su).maxcount);
            return;
        }
        // soundfold the bad word
        phonetic::reovim_spell_phonetic_fold(
            slang,
            (*su).fbadword.as_mut_ptr(),
            true,
            badsound.as_mut_ptr(),
        );
        for i in 0..(*ga_p).len.max(0) as usize {
            let stp = (*ga_p).data.cast::<Suggest>().add(i);
            (*stp).altscore = sal_score(stp, su, slang, badsound.as_ptr());
            (*stp).score = if (*stp).altscore == SCORE_MAXMAX {
                ((*stp).score * 3 + SCORE_BIG) / 4
            } else {
                ((*stp).score * 3 + (*stp).altscore) / 4
            };
            (*stp).salscore = false;
        }

        // Add the alternate score to su_sga.
        for stp in items(sga_p) {
            stp.altscore = suggest_score::edit_score(slang, (*su).badword.as_ptr(), stp.word);
            stp.score = if stp.score == SCORE_MAXMAX {
                (SCORE_BIG * 7 + stp.altscore) / 8
            } else {
                (stp.score * 7 + stp.altscore) / 8
            };
            stp.salscore = true;
        }

        // Remove bad suggestions, sort the suggestions and truncate at "maxcount" for both
        // lists.
        check(su, ga_p);
        cleanup(ga_p, (*su).maxscore, (*su).maxcount);
        check(su, sga_p);
        cleanup(sga_p, (*su).maxscore, (*su).maxcount);

        let mut ga = mem::zeroed::<GArray>();
        garray::ga_init(&mut ga, mem::size_of::<SugInfo>() as i32, 1);
        garray::ga_grow(&mut ga, (*ga_p).len + (*sga_p).len);
        let stp: *mut Suggest = ga.data.cast();
        let mut i = 0;
        while i < (*ga_p).len || i < (*sga_p).len {
            // round 1: get a suggestion from su_ga
            // round 2: get a suggestion from su_sga
            for gap in [ga_p, sga_p] {
                if i < (*gap).len {
                    // Don't add a word if it's already there.
                    let item = *(*gap).data.cast::<Suggest>().add(i as usize);
                    let known = (0..ga.len as usize).any(|j| {
                        CStr::from_ptr((*stp.add(j)).word.cast())
                            == CStr::from_ptr(item.word.cast())
                    });
                    if known {
                        allocation::xfree(item.word.cast());
                    } else {
                        *stp.add(ga.len as usize) = item;
                        ga.len += 1;
                    }
                }
            }
            i += 1;
        }
        garray::ga_clear(ga_p);
        garray::ga_clear(sga_p);

        // Truncate the list to the number of suggestions that will be displayed.
        if ga.len > (*su).maxcount {
            for i in (*su).maxcount..ga.len {
                allocation::xfree((*stp.add(i as usize)).word.cast());
            }
            ga.len = (*su).maxcount;
        }
        (*su).ga = ga;
    }
}
/// Push a copy of the search state one level deeper, starting over at the first byte.
pub unsafe fn go_deeper(stack: *mut u8, depth: i32, score_add: i32) {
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
}
