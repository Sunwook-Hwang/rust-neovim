//! The list of spelling suggestions: adding, banning, rescoring with sound-alike scores,
//! pruning, and combining the word-based and sound-based lists.
use super::characters::{self, CharacterHost};
use super::dictionary::DictionaryHost;
use super::lookup;
use super::models::{Language, Slang};
use super::navigation::NavigationHost;
use super::phonetic;
use super::suggest_score::{self, ScoreHost};
use super::suggest_walk::TryState;
use crate::allocation;
use crate::garray::{self, GArray};
use crate::hashtab::{self, HashTable};
use crate::utf8;
use crate::value::mbyte;
use core::{ffi::CStr, mem, ptr};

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

#[repr(C)]
pub struct ListHost {
    pub score: *const ScoreHost,
    pub navigation: *const NavigationHost,
}
#[inline]
pub(super) unsafe fn nav(h: &ListHost) -> &NavigationHost {
    unsafe { &*h.navigation }
}
#[inline]
pub(super) unsafe fn dict(h: &ListHost) -> &DictionaryHost {
    unsafe { &*(*(*h.navigation).lookup).dictionary }
}
#[inline]
pub(super) unsafe fn chars(h: &ListHost) -> &CharacterHost {
    unsafe { &*dict(h).characters }
}
#[inline]
pub(super) unsafe fn win_langs(h: &ListHost) -> *mut GArray {
    unsafe {
        let c = chars(h);
        characters::syntax(c, *c.window)
            .cast::<u8>()
            .add(c.offsets[3])
            .cast::<GArray>()
    }
}
unsafe fn strlen(s: *const u8) -> usize {
    unsafe { CStr::from_ptr(s.cast()).count_bytes() }
}
unsafe fn items<'a>(gap: *const GArray) -> &'a mut [Suggest] {
    unsafe {
        if (*gap).len <= 0 {
            return &mut [];
        }
        core::slice::from_raw_parts_mut((*gap).data.cast(), (*gap).len as usize)
    }
}
pub(super) fn clean_count(su: &SugInfo) -> i32 {
    if su.maxcount < 130 {
        150
    } else {
        su.maxcount + 20
    }
}
unsafe fn skiptowhite(mut p: *mut u8) -> *mut u8 {
    unsafe {
        while *p != b' ' && *p != b'\t' && *p != 0 {
            p = p.add(1);
        }
        p
    }
}
/// The first language of the current window that has sound folding.
unsafe fn first_sal_lang(h: &ListHost) -> *mut Slang {
    unsafe {
        let langs = win_langs(h);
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
    h: &ListHost,
    stp: *const Suggest,
    su: *mut SugInfo,
    slang: *mut Slang,
    badsound: *const u8,
) -> i32 {
    unsafe {
        let d = dict(h);
        let c = chars(h);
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
                *c.window,
                badptr,
                (*stp).orglen,
                fword.as_mut_ptr(),
                MAXWLEN as i32,
                d.characters,
            );
            // When joining two words the sound often changes a lot. E.g., "t he" sounds like
            // "t h" while "the" sounds like "@". Avoid that by removing the space. Don't do
            // it when the good word also contains a space.
            let after = *badptr.add(badlen as usize);
            if (after == b' ' || after == b'\t') && *skiptowhite((*stp).word) == 0 {
                let mut p = skiptowhite(fword.as_mut_ptr());
                while *p != 0 {
                    ptr::copy(p.add(1), p, strlen(p.add(1)) + 1);
                    p = skiptowhite(p);
                }
            }
            phonetic::reovim_spell_phonetic_fold(
                slang,
                fword.as_mut_ptr(),
                true,
                badsound2.as_mut_ptr(),
                d,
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
            d,
        );
        suggest_score::soundalike_score(goodsound.as_ptr(), pbad)
    }
}
/// Recompute the score of one suggestion using its sound-alike score.
unsafe fn rescore_one(h: &ListHost, su: *mut SugInfo, stp: *mut Suggest) {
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
                    dict(h),
                );
                sal_badword.as_ptr()
            };
            (*stp).altscore = sal_score(h, stp, su, slang, p);
            if (*stp).altscore == SCORE_MAXMAX {
                (*stp).altscore = SCORE_BIG;
            }
            (*stp).score = (3 * (*stp).score + (*stp).altscore) / 4;
            (*stp).had_bonus = true;
        }
    }
}
/// Recompute the score for all suggestions if sound-folding is possible.
pub(super) unsafe fn rescore(h: &ListHost, su: *mut SugInfo) {
    unsafe {
        if !(*su).sallang.is_null() {
            for i in 0..(*su).ga.len.max(0) as usize {
                rescore_one(h, su, (*su).ga.data.cast::<Suggest>().add(i));
            }
        }
    }
}
/// Sort the suggestions and keep the best `keep`; returns the new maximum score.
pub(super) unsafe fn cleanup(_h: &ListHost, gap: *mut GArray, maxscore: i32, keep: i32) -> i32 {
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
        super::suggest_drive::qsort(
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
/// Add a suggestion to the list; when it is already there keep the best score.
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn add(
    h: &ListHost,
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
    unsafe {
        let d = dict(h);
        let mb = chars(h).mbyte;
        let badptr = (*su).badptr;
        // Minimize "badlen" for consistency. Avoids that changing "the the" to "thee the" is
        // added next to changing the first "the" the "thee".
        let mut pgood = goodword.add(strlen(goodword));
        let mut pbad = badptr.add(badlenarg as usize).cast_const();
        let (mut goodlen, mut badlen);
        loop {
            goodlen = pgood.offset_from(goodword) as i32;
            badlen = pbad.offset_from(badptr) as i32;
            if goodlen <= 0 || badlen <= 0 {
                break;
            }
            pgood = pgood.sub(mbyte::reovim_utf_head_off(goodword, pgood.sub(1), mb) as usize + 1);
            pbad = pbad.sub(mbyte::reovim_utf_head_off(badptr, pbad.sub(1), mb) as usize + 1);
            if utf8::reovim_utf_ptr2char(pgood) != utf8::reovim_utf_ptr2char(pbad) {
                break;
            }
        }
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
                && libc_strncmp((*stp).word, goodword, goodlen as usize)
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
                    // Only one of the two had the soundalike score computed. Need to do that
                    // for the other one now, otherwise the scores can't be compared. This
                    // happens because suggest_try_change() doesn't compute the soundalike
                    // word to keep it fast, while some special methods set the soundalike
                    // score to zero.
                    if had_bonus {
                        rescore_one(h, su, stp);
                    } else {
                        new_sug.word = (*stp).word;
                        new_sug.wordlen = (*stp).wordlen;
                        new_sug.slang = (*stp).slang;
                        new_sug.orglen = badlen;
                        rescore_one(h, su, &mut new_sug);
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
            garray::reovim_ga_grow((*d.values).array, gap, 1);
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
                    (*su).sfmaxscore = cleanup(h, gap, (*su).sfmaxscore, clean);
                } else {
                    (*su).maxscore = cleanup(h, gap, (*su).maxscore, clean);
                }
            }
        }
    }
}
unsafe fn libc_strncmp(a: *const u8, b: *const u8, n: usize) -> bool {
    unsafe {
        for i in 0..n {
            let (x, y) = (*a.add(i), *b.add(i));
            if x != y {
                return false;
            }
            if x == 0 {
                break;
            }
        }
        true
    }
}
/// Remove suggestions that, with the text after the bad word, are still flagged.
pub(super) unsafe fn check(h: &ListHost, su: *mut SugInfo, gap: *mut GArray) {
    unsafe {
        if (*gap).len == 0 {
            return;
        }
        let n = nav(h);
        let c = chars(h);
        let stp: *mut Suggest = (*gap).data.cast();
        let mut longword = [0u8; MAXWLEN + 1];
        let copy = |dst: *mut u8, src: *const u8, room: usize| {
            // xstrlcpy: copy at most room - 1 bytes and terminate.
            let len = strlen(src).min(room - 1);
            ptr::copy_nonoverlapping(src, dst, len);
            *dst.add(len) = 0;
        };
        let mut i = (*gap).len - 1;
        while i >= 0 {
            let item = stp.add(i as usize);
            // Need to append what follows to check for "the the".
            copy(longword.as_mut_ptr(), (*item).word, MAXWLEN + 1);
            let len = (*item).wordlen as usize;
            copy(
                longword.as_mut_ptr().add(len),
                (*su).badptr.add((*item).orglen as usize),
                MAXWLEN + 1 - len,
            );
            let mut attr = n.attribute_count;
            lookup::reovim_spell_lookup_check(
                *c.window,
                longword.as_mut_ptr(),
                &mut attr,
                ptr::null_mut(),
                false,
                n.lookup,
            );
            if attr != n.attribute_count {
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
pub(super) unsafe fn add_banned(h: &ListHost, su: *mut SugInfo, word: *const u8) {
    unsafe {
        let hashes = dict(h).hashes;
        let hash = crate::reovim_hash_hash(word);
        let word_len = strlen(word);
        let table = ptr::addr_of_mut!((*su).banned);
        let hi = hashtab::reovim_hash_lookup_host(
            (*table).array,
            (*table).mask,
            word,
            word_len,
            hash,
            hashes,
        );
        if !(*hi).key.is_null() && (*hi).key != (*hashes).removed {
            // already present
            return;
        }
        let s = allocation::xmemdupz(word.cast(), word_len);
        hashtab::reovim_hash_add_item_full(table, hi, s, hash, hashes);
    }
}
/// Free the info put in `su` by the search.
pub(super) unsafe fn find_cleanup(h: &ListHost, su: *mut SugInfo) {
    unsafe {
        let d = dict(h);
        let array = (*d.values).array;
        for gap in [ptr::addr_of_mut!((*su).ga), ptr::addr_of_mut!((*su).sga)] {
            if !(*gap).data.is_null() {
                for item in items(gap) {
                    allocation::xfree(item.word.cast());
                }
            }
            garray::reovim_ga_clear(array, gap);
        }
        // Free the banned words.
        hashtab::reovim_hash_clear_all(ptr::addr_of_mut!((*su).banned), 0, d.hashes);
    }
}
/// For the 'spellsuggest' "double" method: add sound-alike scores for the suggestions
/// found by changing the word.
pub(super) unsafe fn score_comp_sal(h: &ListHost, su: *mut SugInfo) {
    unsafe {
        let d = dict(h);
        let mut badsound = [0u8; MAXWLEN];
        let sga = ptr::addr_of_mut!((*su).sga);
        garray::reovim_ga_grow((*d.values).array, sga, (*su).ga.len);
        // Use the sound-folding of the first language that supports it.
        let slang = first_sal_lang(h);
        if slang.is_null() {
            return;
        }
        // soundfold the bad word
        phonetic::reovim_spell_phonetic_fold(
            slang,
            (*su).fbadword.as_mut_ptr(),
            true,
            badsound.as_mut_ptr(),
            d,
        );
        for i in 0..(*su).ga.len.max(0) as usize {
            let stp = (*su).ga.data.cast::<Suggest>().add(i);
            // Case-fold the suggested word, sound-fold it and compute the sound-alike score.
            let score = sal_score(h, stp, su, slang, badsound.as_ptr());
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
pub(super) unsafe fn score_combine(h: &ListHost, su: *mut SugInfo) {
    unsafe {
        let d = dict(h);
        let array = (*d.values).array;
        let mut badsound = [0u8; MAXWLEN];
        let ga_p = ptr::addr_of_mut!((*su).ga);
        let sga_p = ptr::addr_of_mut!((*su).sga);

        // Add the alternate score to su_ga.
        let slang = first_sal_lang(h);
        if slang.is_null() {
            // Using "double" without sound folding.
            cleanup(h, ga_p, (*su).maxscore, (*su).maxcount);
            return;
        }
        // soundfold the bad word
        phonetic::reovim_spell_phonetic_fold(
            slang,
            (*su).fbadword.as_mut_ptr(),
            true,
            badsound.as_mut_ptr(),
            d,
        );
        for i in 0..(*ga_p).len.max(0) as usize {
            let stp = (*ga_p).data.cast::<Suggest>().add(i);
            (*stp).altscore = sal_score(h, stp, su, slang, badsound.as_ptr());
            (*stp).score = if (*stp).altscore == SCORE_MAXMAX {
                ((*stp).score * 3 + SCORE_BIG) / 4
            } else {
                ((*stp).score * 3 + (*stp).altscore) / 4
            };
            (*stp).salscore = false;
        }

        // Add the alternate score to su_sga.
        for stp in items(sga_p) {
            stp.altscore =
                suggest_score::edit_score(&*h.score, slang, (*su).badword.as_ptr(), stp.word);
            stp.score = if stp.score == SCORE_MAXMAX {
                (SCORE_BIG * 7 + stp.altscore) / 8
            } else {
                (stp.score * 7 + stp.altscore) / 8
            };
            stp.salscore = true;
        }

        // Remove bad suggestions, sort the suggestions and truncate at "maxcount" for both
        // lists.
        check(h, su, ga_p);
        cleanup(h, ga_p, (*su).maxscore, (*su).maxcount);
        check(h, su, sga_p);
        cleanup(h, sga_p, (*su).maxscore, (*su).maxcount);

        let mut ga = mem::zeroed::<GArray>();
        garray::reovim_ga_init(array, &mut ga, mem::size_of::<SugInfo>() as i32, 1);
        garray::reovim_ga_grow(array, &mut ga, (*ga_p).len + (*sga_p).len);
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
        garray::reovim_ga_clear(array, ga_p);
        garray::reovim_ga_clear(array, sga_p);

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
pub(super) unsafe fn go_deeper(stack: *mut u8, depth: i32, score_add: i32) {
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

/// # Safety
/// Arguments and Host satisfy the pinned Native suggestion-list contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_spell_suglist_add(
    su: *mut SugInfo,
    gap: *mut GArray,
    goodword: *const u8,
    badlenarg: i32,
    score: i32,
    altscore: i32,
    had_bonus: bool,
    slang: *mut Slang,
    maxsf: bool,
    host: *const ListHost,
) {
    unsafe {
        add(
            &*host, su, gap, goodword, badlenarg, score, altscore, had_bonus, slang, maxsf,
        )
    }
}
/// # Safety
/// `su` and `gap` are live records of the suggestion search.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_spell_suglist_check(
    su: *mut SugInfo,
    gap: *mut GArray,
    host: *const ListHost,
) {
    unsafe { check(&*host, su, gap) }
}
/// # Safety
/// `word` is NUL-terminated.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_suglist_add_banned(
    su: *mut SugInfo,
    word: *const u8,
    host: *const ListHost,
) {
    unsafe { add_banned(&*host, su, word) }
}
/// # Safety
/// `su` is the live suggestion search record.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_suglist_rescore(su: *mut SugInfo, host: *const ListHost) {
    unsafe { rescore(&*host, su) }
}
/// # Safety
/// `stp` is a suggestion of `su`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_suglist_rescore_one(
    su: *mut SugInfo,
    stp: *mut Suggest,
    host: *const ListHost,
) {
    unsafe { rescore_one(&*host, su, stp) }
}
/// # Safety
/// `gap` holds `suggest_T` records.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_suglist_cleanup(
    gap: *mut GArray,
    maxscore: i32,
    keep: i32,
    host: *const ListHost,
) -> i32 {
    unsafe { cleanup(&*host, gap, maxscore, keep) }
}
/// # Safety
/// `su` is the live suggestion search record.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_suglist_find_cleanup(
    su: *mut SugInfo,
    host: *const ListHost,
) {
    unsafe { find_cleanup(&*host, su) }
}
/// # Safety
/// `su` is the live suggestion search record.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_suglist_score_comp_sal(
    su: *mut SugInfo,
    host: *const ListHost,
) {
    unsafe { score_comp_sal(&*host, su) }
}
/// # Safety
/// `su` is the live suggestion search record.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_spell_suglist_score_combine(
    su: *mut SugInfo,
    host: *const ListHost,
) {
    unsafe { score_combine(&*host, su) }
}
/// # Safety
/// `stp` is a suggestion of `su` and `badsound` a NUL-terminated sound-folded word.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_suglist_sal_score(
    stp: *const Suggest,
    su: *mut SugInfo,
    slang: *mut Slang,
    badsound: *const u8,
    host: *const ListHost,
) -> i32 {
    unsafe { sal_score(&*host, stp, su, slang, badsound) }
}
/// # Safety
/// `stack` has room for entry `depth + 1`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_suglist_go_deeper(
    stack: *mut u8,
    depth: i32,
    score_add: i32,
    _host: *const ListHost,
) {
    unsafe { go_deeper(stack, depth, score_add) }
}
