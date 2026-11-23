//! Scoring helpers for spelling suggestions: edit distance, sound-alike distance, character
//! similarity, word-frequency bonus, case type of the bad word and suggestion ordering.
use super::characters::{self, CharacterHost};
use super::dictionary::{self, DictionaryHost};
use super::models::Slang;
use super::suggest_list::Suggest;
use super::suggest_walk::TryState;
use crate::{grapheme, hashtab, text::case_compare, text_unicode, unicode, utf8};
use core::ffi::{CStr, c_void};

const MAXWLEN: usize = 254;
const SCORE_ICASE: i32 = 52;
const SCORE_SWAP: i32 = 75;
const SCORE_SUBST: i32 = 93;
const SCORE_SIMILAR: i32 = 33;
const SCORE_DEL: i32 = 94;
const SCORE_INS: i32 = 96;
const SCORE_COMMON1: i32 = 30;
const SCORE_COMMON2: i32 = 40;
const SCORE_COMMON3: i32 = 50;
const SCORE_THRES2: i32 = 10;
const SCORE_THRES3: i32 = 100;
const SCORE_MAXMAX: i32 = 999999;
const SCORE_EDIT_MIN: i32 = SCORE_SIMILAR;
const WF_ONECAP: i32 = 0x02;
const WF_ALLCAP: i32 = 0x04;
const WF_KEEPCAP: i32 = 0x80;
const WF_MIXCAP: i32 = 0x20;

#[repr(C)]
pub struct ScoreHost {
    pub dictionary: *const DictionaryHost,
}
#[inline]
unsafe fn chars(h: &ScoreHost) -> &CharacterHost {
    unsafe { &*(*h.dictionary).characters }
}
#[inline]
pub(super) unsafe fn tofold(h: &ScoreHost, c: i32) -> i32 {
    unsafe {
        let ch = chars(h);
        if c >= 128 {
            text_unicode::reovim_text_fold(c, ch.folding, ch.decomposition)
        } else {
            i32::from((*ch.table).fold[c as usize])
        }
    }
}
#[inline]
pub(super) unsafe fn isupper(h: &ScoreHost, c: i32) -> bool {
    unsafe { characters::upper(chars(h), c) }
}
#[inline]
pub(super) unsafe fn char_len(h: &ScoreHost, p: *const u8) -> i32 {
    unsafe {
        let ch = chars(h);
        grapheme::reovim_cluster_len(p, 0, false, ch.breaks, *ch.arabic != 0 && *ch.bidi == 0)
    }
}
unsafe fn same(a: *const u8, b: *const u8) -> bool {
    unsafe { CStr::from_ptr(a.cast()) == CStr::from_ptr(b.cast()) }
}
unsafe fn len(s: *const u8) -> i32 {
    unsafe { CStr::from_ptr(s.cast()).count_bytes() as i32 }
}
unsafe fn in_str(s: *const u8, byte: i32) -> bool {
    unsafe {
        let mut p = s;
        while *p != 0 {
            if i32::from(*p) == byte {
                return true;
            }
            p = p.add(1);
        }
        false
    }
}
/// Whether a word with compound flag `flag` can follow the compound words so far.
pub(super) unsafe fn can_be_compound(
    h: &ScoreHost,
    sp: *const c_void,
    slang: *mut Slang,
    compflags: *mut u8,
    flag: i32,
) -> bool {
    unsafe {
        let sp = &*sp.cast::<TryState>();
        let complen = usize::from(sp.complen);
        let compsplit = usize::from(sp.compsplit);
        // If the flag doesn't appear in sl_compstartflags or sl_compallflags then it can't
        // possibly compound.
        let flags = if complen == compsplit {
            (*slang).sl_compstartflags
        } else {
            (*slang).sl_compallflags
        };
        if !in_str(flags, flag) {
            return false;
        }
        // If there are no wildcards, we can check if the flags collected so far possibly can
        // form a match with COMPOUNDRULE patterns. This only makes sense when we have two or
        // more words.
        if !(*slang).sl_comprules.is_null() && complen > compsplit {
            *compflags.add(complen) = flag as u8;
            *compflags.add(complen + 1) = 0;
            let v = dictionary::reovim_spell_dictionary_compound_rule(
                slang,
                compflags.add(compsplit),
                h.dictionary,
            );
            *compflags.add(complen) = 0;
            return v;
        }
        true
    }
}
/// Adjust `score` for how often `word` was seen; a split word gets half the bonus.
pub(super) unsafe fn wordcount_adj(
    h: &ScoreHost,
    slang: *mut Slang,
    score: i32,
    word: *const u8,
    split: bool,
) -> i32 {
    unsafe {
        let hashes = (*h.dictionary).hashes;
        let table = &(*slang).sl_wordcount;
        let wlen = CStr::from_ptr(word.cast()).count_bytes();
        let hash = crate::reovim_hash_hash(word);
        let hi =
            hashtab::reovim_hash_lookup_host(table.array, table.mask, word, wlen, hash, hashes);
        if (*hi).key.is_null() || (*hi).key == (*hashes).removed {
            return score;
        }
        let count = i32::from(*(*hi).key.sub(2).cast::<u16>());
        let bonus = if count < SCORE_THRES2 {
            SCORE_COMMON1
        } else if count < SCORE_THRES3 {
            SCORE_COMMON2
        } else {
            SCORE_COMMON3
        };
        let newscore = if split {
            score - bonus / 2
        } else {
            score - bonus
        };
        newscore.max(0)
    }
}
/// Like captype() but for a KEEPCAP word add ONECAP if the word starts with a capital, and
/// ALLCAP/MIXCAP by counting upper and lower case letters.
pub(super) unsafe fn badword_captype(h: &ScoreHost, word: *const u8, end: *const u8) -> i32 {
    unsafe {
        let mut flags = characters::reovim_spell_caps(word, end, (*h.dictionary).characters);
        // If there is at least one lower case character it is not KEEPCAP.
        if flags & WF_KEEPCAP == 0 {
            return flags;
        }
        // Count the number of UPPER and lower case letters.
        let (mut l, mut u) = (0, 0);
        let mut first = false;
        let mut p = word;
        while p < end {
            if isupper(h, utf8::reovim_utf_ptr2char(p)) {
                u += 1;
                if p == word {
                    first = true;
                }
            } else {
                l += 1;
            }
            p = p.add(char_len(h, p) as usize);
        }
        // If there are more UPPER than lower case letters suggest an ALLCAP word. Otherwise,
        // if the first letter is UPPER then suggest ONECAP. Exception: "ALl" most likely
        // should be "All", require at least three upper case letters.
        if u > l && u > 2 {
            flags |= WF_ALLCAP;
        } else if first {
            flags |= WF_ONECAP;
        }
        if u >= 2 && l >= 2 {
            // maCARONI maCAroni
            flags |= WF_MIXCAP;
        }
        flags
    }
}
/// Opposite of offset2bytes(): read a word number from the suggestion table.
pub(super) unsafe fn bytes2offset(pp: *mut *mut u8) -> i32 {
    unsafe {
        let mut p = *pp;
        let mut next = || {
            let b = i32::from(*p);
            p = p.add(1);
            b
        };
        let c = next();
        let nr = if c & 0x80 == 0x00 {
            // 1 byte
            c - 1
        } else if c & 0xc0 == 0x80 {
            // 2 bytes
            ((c & 0x3f) - 1) * 255 + (next() - 1)
        } else if c & 0xe0 == 0xc0 {
            // 3 bytes
            let n = ((c & 0x1f) - 1) * 255 + (next() - 1);
            n * 255 + (next() - 1)
        } else {
            // 4 bytes
            let n = ((c & 0x0f) - 1) * 255 + (next() - 1);
            let n = n * 255 + (next() - 1);
            n * 255 + (next() - 1)
        };
        *pp = p;
        nr
    }
}
/// Whether `c1` and `c2` are in the same MAP class.
pub(super) unsafe fn similar_chars(h: &ScoreHost, slang: *mut Slang, c1: i32, c2: i32) -> bool {
    unsafe {
        let hashes = (*h.dictionary).hashes;
        let class = |c: i32| {
            if c >= 256 {
                let mut buf = [0u8; 7];
                let n = unicode::reovim_utf_char2bytes(c, buf.as_mut_ptr()) as usize;
                buf[n] = 0;
                let table = &(*slang).sl_map_hash;
                let hash = crate::reovim_hash_hash(buf.as_ptr());
                let hi = hashtab::reovim_hash_lookup_host(
                    table.array,
                    table.mask,
                    buf.as_ptr(),
                    n,
                    hash,
                    hashes,
                );
                if (*hi).key.is_null() || (*hi).key == (*hashes).removed {
                    0
                } else {
                    let klen = CStr::from_ptr((*hi).key.cast()).count_bytes();
                    utf8::reovim_utf_ptr2char((*hi).key.add(klen + 1))
                }
            } else {
                (*slang).sl_map_array[c as usize]
            }
        };
        let m1 = class(c1);
        if m1 == 0 {
            return false;
        }
        m1 == class(c2)
    }
}
/// Order suggestions by score, then alternate score, then word ignoring case.
pub(super) unsafe fn sug_compare(s1: *const Suggest, s2: *const Suggest) -> i32 {
    unsafe {
        let order = |a: i32, b: i32| {
            if a == b {
                0
            } else if a > b {
                1
            } else {
                -1
            }
        };
        let mut n = order((*s1).score, (*s2).score);
        if n == 0 {
            n = order((*s1).altscore, (*s2).altscore);
            if n == 0 {
                n = case_compare::strcasecmp((*s1).word, (*s2).word);
            }
        }
        n
    }
}
/// Score for the difference between two sound-folded words: at most two changes are
/// recognized, anything else is `SCORE_MAXMAX`.
pub(super) unsafe fn soundalike_score(goodstart: *const u8, badstart: *const u8) -> i32 {
    unsafe {
        let mut goodsound = goodstart;
        let mut badsound = badstart;
        let mut score = 0;

        // Adding/inserting "*" at the start (word starts with vowel) shouldn't be counted so
        // much, vowels in the middle of the word aren't counted at all.
        if (*badsound == b'*' || *goodsound == b'*') && *badsound != *goodsound {
            if (*badsound == 0 && *goodsound.add(1) == 0)
                || (*goodsound == 0 && *badsound.add(1) == 0)
            {
                // changing word with vowel to word without a sound
                return SCORE_DEL;
            }
            if *badsound == 0 || *goodsound == 0 {
                // more than two changes
                return SCORE_MAXMAX;
            }
            if *badsound.add(1) == *goodsound.add(1)
                || (*badsound.add(1) != 0
                    && *goodsound.add(1) != 0
                    && *badsound.add(2) == *goodsound.add(2))
            {
                // handle like a substitute
            } else {
                score = 2 * SCORE_DEL / 3;
                if *badsound == b'*' {
                    badsound = badsound.add(1);
                } else {
                    goodsound = goodsound.add(1);
                }
            }
        }

        // Return quickly if the lengths are too different to be fixed by two changes.
        let n = len(goodsound) - len(badsound);
        if !(-2..=2).contains(&n) {
            return SCORE_MAXMAX;
        }
        // "pl" is the longer word, "ps" the shorter one.
        let (mut pl, mut ps) = if n > 0 {
            (goodsound, badsound)
        } else {
            (badsound, goodsound)
        };

        // Skip over the identical part.
        while *pl == *ps && *pl != 0 {
            pl = pl.add(1);
            ps = ps.add(1);
        }
        // Advance both while they hold the same byte; optionally report reaching the end.
        let skip = |mut a: *const u8, mut b: *const u8, stop_at_nul: bool| {
            while *a == *b {
                if stop_at_nul && *a == 0 {
                    return (a, b, true);
                }
                a = a.add(1);
                b = b.add(1);
            }
            (a, b, false)
        };
        let swapped = |a: *const u8, b: *const u8| *a == *b.add(1) && *a.add(1) == *b;

        match n {
            -2 | 2 => {
                // Must delete two characters from "pl".
                pl = pl.add(1); // first delete
                let (pl, ps, _) = skip(pl, ps, false);
                // strings must be equal after second delete
                if same(pl.add(1), ps) {
                    return score + SCORE_DEL * 2;
                }
                // Failed to compare.
            }
            -1 | 1 => {
                // Minimal one delete from "pl" required.
                // 1: delete
                let (pl2, ps2, end) = skip(pl.add(1), ps, true);
                if end {
                    // reached the end
                    return score + SCORE_DEL;
                }
                // 2: delete then swap, then rest must be equal
                if swapped(pl2, ps2) && same(pl2.add(2), ps2.add(2)) {
                    return score + SCORE_DEL + SCORE_SWAP;
                }
                // 3: delete then substitute, then the rest must be equal
                if same(pl2.add(1), ps2.add(1)) {
                    return score + SCORE_DEL + SCORE_SUBST;
                }
                // 4: first swap then delete
                if swapped(pl, ps) {
                    let (pl2, ps2, _) = skip(pl.add(2), ps.add(2), false); // swap, skip two chars
                    // delete a char and then strings must be equal
                    if same(pl2.add(1), ps2) {
                        return score + SCORE_SWAP + SCORE_DEL;
                    }
                }
                // 5: first substitute then delete
                let (pl2, ps2, _) = skip(pl.add(1), ps.add(1), false); // substitute, skip one char
                // delete a char and then strings must be equal
                if same(pl2.add(1), ps2) {
                    return score + SCORE_SUBST + SCORE_DEL;
                }
                // Failed to compare.
            }
            _ => {
                // Lengths are equal, thus changes must result in same length: An insert is
                // only possible in combination with a delete.
                // 1: check if for identical strings
                if *pl == 0 {
                    return score;
                }
                // 2: swap
                if swapped(pl, ps) {
                    let (pl2, ps2, end) = skip(pl.add(2), ps.add(2), true); // swap, skip two chars
                    if end {
                        // reached the end
                        return score + SCORE_SWAP;
                    }
                    // 3: swap and swap again
                    if swapped(pl2, ps2) && same(pl2.add(2), ps2.add(2)) {
                        return score + SCORE_SWAP + SCORE_SWAP;
                    }
                    // 4: swap and substitute
                    if same(pl2.add(1), ps2.add(1)) {
                        return score + SCORE_SWAP + SCORE_SUBST;
                    }
                }
                // 5: substitute
                let (pl2, ps2, end) = skip(pl.add(1), ps.add(1), true);
                if end {
                    // reached the end
                    return score + SCORE_SUBST;
                }
                // 6: substitute and swap
                if swapped(pl2, ps2) && same(pl2.add(2), ps2.add(2)) {
                    return score + SCORE_SUBST + SCORE_SWAP;
                }
                // 7: substitute and substitute
                if same(pl2.add(1), ps2.add(1)) {
                    return score + SCORE_SUBST + SCORE_SUBST;
                }
                // 8: insert then delete
                let (pl2, ps2, _) = skip(pl, ps.add(1), false);
                if same(pl2.add(1), ps2) {
                    return score + SCORE_INS + SCORE_DEL;
                }
                // 9: delete then insert
                let (pl2, ps2, _) = skip(pl.add(1), ps, false);
                if same(pl2, ps2.add(1)) {
                    return score + SCORE_INS + SCORE_DEL;
                }
                // Failed to compare.
            }
        }
        SCORE_MAXMAX
    }
}
/// The characters of `word` followed by a 0; returns the count including that 0.
unsafe fn wide(word: *const u8, out: &mut [i32; MAXWLEN]) -> usize {
    unsafe {
        let mut n = 0;
        let mut p = word;
        while *p != 0 {
            out[n] = text_unicode::reovim_text_char_adv(&mut p);
            n += 1;
        }
        out[n] = 0;
        n + 1
    }
}
/// Score of changing one character into another that differ.
unsafe fn change_score(h: &ScoreHost, slang: *mut Slang, bc: i32, gc: i32) -> i32 {
    unsafe {
        if tofold(h, bc) == tofold(h, gc) {
            SCORE_ICASE
        } else if !slang.is_null() && (*slang).sl_has_map && similar_chars(h, slang, gc, bc) {
            // For a similar character use SCORE_SIMILAR.
            SCORE_SIMILAR
        } else {
            SCORE_SUBST
        }
    }
}
/// Edit score between `badword` and `goodword`, the most accurate (and slowest) method.
pub(super) unsafe fn edit_score(
    h: &ScoreHost,
    slang: *mut Slang,
    badword: *const u8,
    goodword: *const u8,
) -> i32 {
    unsafe {
        let mut wbadword = [0i32; MAXWLEN];
        let mut wgoodword = [0i32; MAXWLEN];
        // Lengths with NUL.
        let badlen = wide(badword, &mut wbadword);
        let goodlen = wide(goodword, &mut wgoodword);

        // We use "cnt" as an array: cnt[i + j * (badlen + 1)].
        let width = badlen + 1;
        let mut cnt = vec![0i32; width * (goodlen + 1)];
        for j in 1..=goodlen {
            cnt[j * width] = cnt[(j - 1) * width] + SCORE_INS;
        }
        for i in 1..=badlen {
            cnt[i] = cnt[i - 1] + SCORE_DEL;
            for j in 1..=goodlen {
                let bc = wbadword[i - 1];
                let gc = wgoodword[j - 1];
                let diagonal = cnt[i - 1 + (j - 1) * width];
                if bc == gc {
                    cnt[i + j * width] = diagonal;
                } else {
                    // Use a better score when there is only a case difference.
                    let mut best = change_score(h, slang, bc, gc) + diagonal;
                    if i > 1 && j > 1 && bc == wgoodword[j - 2] && wbadword[i - 2] == gc {
                        best = best.min(SCORE_SWAP + cnt[i - 2 + (j - 2) * width]);
                    }
                    best = best.min(SCORE_DEL + cnt[i - 1 + j * width]);
                    best = best.min(SCORE_INS + cnt[i + (j - 1) * width]);
                    cnt[i + j * width] = best;
                }
            }
        }
        cnt[badlen - 1 + (goodlen - 1) * width]
    }
}
/// Like `edit_score` but gives up above `limit`, which makes it much faster: follows the
/// cheapest alternatives first and keeps the others on a small stack.
pub(super) unsafe fn edit_score_limit(
    h: &ScoreHost,
    slang: *mut Slang,
    badword: *const u8,
    goodword: *const u8,
    limit: i32,
) -> i32 {
    unsafe {
        let mut stack = [(0usize, 0usize, 0i32); 10]; // allow for over 3 * 2 edits
        let mut wbadword = [0i32; MAXWLEN];
        let mut wgoodword = [0i32; MAXWLEN];
        wide(badword, &mut wbadword);
        wide(goodword, &mut wgoodword);

        // The idea is to go from start to end over the words. So long as characters are equal
        // just continue, this always gives the lowest score. When there is a difference try
        // several alternatives. Each alternative increases "score" for the edit distance.
        // Some of the alternatives are pushed unto a stack and tried later, some are tried
        // right away. At the end of the word the score for one alternative is known. The
        // lowest possible score is stored in "minscore".
        let mut stackidx = 0;
        let (mut bi, mut gi) = (0usize, 0usize);
        let mut score = 0;
        let mut minscore = limit + 1;

        'outer: loop {
            'alternative: {
                // Skip over an equal part, score remains the same.
                let (bc, gc) = loop {
                    let bc = wbadword[bi];
                    let gc = wgoodword[gi];
                    if bc != gc {
                        break (bc, gc);
                    }
                    if bc == 0 {
                        // both words end
                        if score < minscore {
                            minscore = score;
                        }
                        break 'alternative; // do next alternative
                    }
                    bi += 1;
                    gi += 1;
                };

                if gc == 0 {
                    // goodword ends, delete badword chars
                    loop {
                        score += SCORE_DEL;
                        if score >= minscore {
                            break 'alternative; // do next alternative
                        }
                        bi += 1;
                        if wbadword[bi] == 0 {
                            break;
                        }
                    }
                    minscore = score;
                } else if bc == 0 {
                    // badword ends, insert badword chars
                    loop {
                        score += SCORE_INS;
                        if score >= minscore {
                            break 'alternative; // do next alternative
                        }
                        gi += 1;
                        if wgoodword[gi] == 0 {
                            break;
                        }
                    }
                    minscore = score;
                } else {
                    // both words continue
                    // If not close to the limit, perform a change. Only try changes that may
                    // lead to a lower score than "minscore".
                    // round 0: try deleting a char from badword
                    // round 1: try inserting a char in badword
                    for round in 0..=1usize {
                        let score_off = score + if round == 0 { SCORE_DEL } else { SCORE_INS };
                        if score_off < minscore {
                            if score_off + SCORE_EDIT_MIN >= minscore {
                                // Near the limit, rest of the words must match. We can check
                                // that right now, no need to push an item onto the stack.
                                let mut bi2 = bi + 1 - round;
                                let mut gi2 = gi + round;
                                while wgoodword[gi2] == wbadword[bi2] {
                                    if wgoodword[gi2] == 0 {
                                        minscore = score_off;
                                        break;
                                    }
                                    bi2 += 1;
                                    gi2 += 1;
                                }
                            } else {
                                // try deleting/inserting a character later
                                stack[stackidx] = (bi + 1 - round, gi + round, score_off);
                                stackidx += 1;
                            }
                        }
                    }

                    if score + SCORE_SWAP < minscore {
                        // If swapping two characters makes a match then the substitution is
                        // more expensive, thus there is no need to try both.
                        if gc == wbadword[bi + 1] && bc == wgoodword[gi + 1] {
                            // Swap two characters, that is: skip them.
                            gi += 2;
                            bi += 2;
                            score += SCORE_SWAP;
                            continue 'outer;
                        }
                    }

                    // Substitute one character for another which is the same thing as deleting
                    // a character from both goodword and badword. Use a better score when
                    // there is only a case difference.
                    score += change_score(h, slang, bc, gc);
                    if score < minscore {
                        // Do the substitution.
                        gi += 1;
                        bi += 1;
                        continue 'outer;
                    }
                }
            }
            // Get here to try the next alternative, pop it from the stack.
            if stackidx == 0 {
                // stack is empty, quit
                break;
            }
            // pop an item from the stack
            stackidx -= 1;
            (bi, gi, score) = stack[stackidx];
        }

        // When the score goes over "limit" it may actually be much higher. Return a very large
        // number to avoid going below the limit when giving a bonus.
        if minscore > limit {
            SCORE_MAXMAX
        } else {
            minscore
        }
    }
}

/// # Safety
/// `sp` is a live `trystate_T`, `compflags` has room for one more flag and a NUL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_score_can_be_compound(
    sp: *const c_void,
    slang: *mut Slang,
    compflags: *mut u8,
    flag: i32,
    host: *const ScoreHost,
) -> bool {
    unsafe { can_be_compound(&*host, sp, slang, compflags, flag) }
}
/// # Safety
/// `word` is NUL-terminated.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_score_wordcount_adj(
    slang: *mut Slang,
    score: i32,
    word: *const u8,
    split: bool,
    host: *const ScoreHost,
) -> i32 {
    unsafe { wordcount_adj(&*host, slang, score, word, split) }
}
/// # Safety
/// `word..end` is one readable text range.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_score_badword_captype(
    word: *const u8,
    end: *const u8,
    host: *const ScoreHost,
) -> i32 {
    unsafe { badword_captype(&*host, word, end) }
}
/// # Safety
/// `*pp` points at an encoded word number.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_score_bytes2offset(pp: *mut *mut u8) -> i32 {
    unsafe { bytes2offset(pp) }
}
/// # Safety
/// `slang` is a loaded language with MAP items.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_score_similar_chars(
    slang: *mut Slang,
    c1: i32,
    c2: i32,
    host: *const ScoreHost,
) -> bool {
    unsafe { similar_chars(&*host, slang, c1, c2) }
}
/// # Safety
/// Both arguments are `suggest_T` records.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_score_compare(
    s1: *const u8,
    s2: *const u8,
    _host: *const ScoreHost,
) -> i32 {
    unsafe { sug_compare(s1.cast(), s2.cast()) }
}
/// # Safety
/// Both arguments are NUL-terminated sound-folded words with the C slack after the NUL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_score_soundalike(
    goodstart: *const u8,
    badstart: *const u8,
) -> i32 {
    unsafe { soundalike_score(goodstart, badstart) }
}
/// # Safety
/// Both words are NUL-terminated and shorter than MAXWLEN characters.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_score_edit(
    slang: *mut Slang,
    badword: *const u8,
    goodword: *const u8,
    host: *const ScoreHost,
) -> i32 {
    unsafe { edit_score(&*host, slang, badword, goodword) }
}
/// # Safety
/// Both words are NUL-terminated and shorter than MAXWLEN characters.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_score_edit_limit(
    slang: *mut Slang,
    badword: *const u8,
    goodword: *const u8,
    limit: i32,
    host: *const ScoreHost,
) -> i32 {
    unsafe { edit_score_limit(&*host, slang, badword, goodword, limit) }
}
