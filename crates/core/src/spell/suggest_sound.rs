//! Sound-based spelling suggestions: walking the sound-folded trie, mapping a sound-folded
//! word back to the words that fold to it, and finding the keep-case form of a word.
use super::characters;
use super::models::Slang;
use super::phonetic;
use super::suggest_list::{self, ListHost, SugInfo};
use super::suggest_score;
use super::suggest_walk::{self, WalkHost};
use crate::allocation;
use crate::hashtab::{self, HashItem};
use crate::message;
use crate::storage::memline;
use crate::utf8;
use core::{ffi::CStr, ptr};

const MAXWLEN: usize = 254;
const WF_REGION: i32 = 0x01;
const WF_ONECAP: i32 = 0x02;
const WF_ALLCAP: i32 = 0x04;
const WF_KEEPCAP: i32 = 0x80;
const WF_FIXCAP: i32 = 0x40;
const WF_CAPMASK: i32 = WF_ONECAP | WF_ALLCAP | WF_KEEPCAP | WF_FIXCAP;
const WF_NOSUGGEST: i32 = 0x0400;
const SCORE_REGION: i32 = 200;
const SCORE_ICASE: i32 = 52;
const SCORE_LIMITMAX: i32 = 350;
const SCORE_MAXMAX: i32 = 999999;
const SPS_DOUBLE: i32 = 4;
/// Offset of the word in a `sftword_T` (after its 16-bit score).
const SFT_WORD: usize = 2;

#[repr(C)]
pub struct LangP {
    pub slang: *mut Slang,
    pub sallang: *mut Slang,
    pub replang: *mut Slang,
    pub region: i32,
}
#[repr(C)]
pub struct SoundHost {
    pub list: *const ListHost,
    pub walk: *const WalkHost,
    pub sps_flags: *const i32,
    pub profiled: bool,
}
/// Whether `slang` has sound folding and a loaded sound-folded word tree.
unsafe fn has_sound_tree(slang: *const Slang) -> bool {
    unsafe { (*slang).sl_sal.len > 0 && !(*slang).sl_sbyts.is_null() }
}
/// Prepare for calling `try_soundalike`.
pub(super) unsafe fn prep(h: &SoundHost) {
    unsafe {
        // Do this for all languages that support sound folding and for which a .sug file has
        // been loaded: prepare the hashtable used by add_sound_suggest().
        let langs = suggest_list::win_langs(&*h.list);
        for lpi in 0..(*langs).len {
            let slang = (*(*langs).data.cast::<LangP>().add(lpi as usize)).slang;
            if has_sound_tree(slang) {
                hashtab::reovim_hash_init(ptr::addr_of_mut!((*slang).sl_sounddone));
            }
        }
    }
}
/// Find suggestions by comparing the word in a sound-a-like form.
pub(super) unsafe fn try_soundalike(h: &SoundHost, su: *mut SugInfo) {
    unsafe {
        let list = &*h.list;
        let dict = suggest_list::dict(list);
        let langs = suggest_list::win_langs(list);
        let mut salword = [0u8; MAXWLEN];
        for lpi in 0..(*langs).len {
            let lp = (*langs).data.cast::<LangP>().add(lpi as usize);
            let slang = (*lp).slang;
            if has_sound_tree(slang) {
                // soundfold the bad word
                phonetic::reovim_spell_phonetic_fold(
                    slang,
                    (*su).fbadword.as_mut_ptr(),
                    true,
                    salword.as_mut_ptr(),
                    dict,
                );
                // try all kinds of inserts/deletes/swaps/etc.
                suggest_walk::walk(h.walk, su, lp, salword.as_mut_ptr(), true, h.profiled);
            }
        }
    }
}
/// Finish up after calling `try_soundalike`.
pub(super) unsafe fn finish(h: &SoundHost) {
    unsafe {
        let list = &*h.list;
        let hashes = suggest_list::dict(list).hashes;
        let langs = suggest_list::win_langs(list);
        for lpi in 0..(*langs).len {
            let slang = (*(*langs).data.cast::<LangP>().add(lpi as usize)).slang;
            if has_sound_tree(slang) {
                // Free the info about handled words.
                let table = ptr::addr_of_mut!((*slang).sl_sounddone);
                let mut todo = (*table).used as i32;
                let mut hi = (*table).array;
                while todo > 0 {
                    if !(*hi).key.is_null() && (*hi).key != (*hashes).removed {
                        allocation::xfree((*hi).key.cast_mut().sub(SFT_WORD).cast());
                        todo -= 1;
                    }
                    hi = hi.add(1);
                }
                // Clear the hashtable, it may also be used by another region.
                hashtab::reovim_hash_clear(table, hashes);
                hashtab::reovim_hash_init(table);
            }
        }
    }
}
/// Find the word number of sound-folded `word` in the sound-folded trie, or -1.
unsafe fn soundfold_find(slang: *const Slang, word: *const u8) -> i32 {
    unsafe {
        let mut arridx = 0usize;
        let mut wlen = 0usize;
        let mut wordnr = 0;
        let byts = (*slang).sl_sbyts;
        let idxs = (*slang).sl_sidxs;
        loop {
            // First byte is the number of possible bytes.
            let mut len = i32::from(*byts.add(arridx));
            arridx += 1;
            // If the first possible byte is a zero the word could end here. If the word
            // ends we found the word. If not skip the NUL bytes.
            let mut c = i32::from(*word.add(wlen));
            if *byts.add(arridx) == 0 {
                if c == 0 {
                    break;
                }
                // Skip over the zeros, there can be several.
                while len > 0 && *byts.add(arridx) == 0 {
                    arridx += 1;
                    len -= 1;
                }
                if len == 0 {
                    return -1; // no children, word should have ended here
                }
                wordnr += 1;
            }
            // If the word ends we didn't find it.
            if c == 0 {
                return -1;
            }
            // Perform a linear search in the bytes of this node.
            if c == i32::from(b'\t') {
                // <Tab> is handled like <Space>
                c = i32::from(b' ');
            }
            while i32::from(*byts.add(arridx)) < c {
                // The word count is in the first idxs[] entry of the child.
                wordnr += *idxs.add(*idxs.add(arridx) as usize);
                arridx += 1;
                len -= 1;
                if len == 0 {
                    // end of the bytes, didn't find it
                    return -1;
                }
            }
            if i32::from(*byts.add(arridx)) != c {
                // didn't find the byte
                return -1;
            }
            // Continue at the child (if there is one).
            arridx = *idxs.add(arridx) as usize;
            wlen += 1;
            // One space in the good word may stand for several spaces in the checked word.
            if c == i32::from(b' ') {
                while *word.add(wlen) == b' ' || *word.add(wlen) == b'\t' {
                    wlen += 1;
                }
            }
        }
        wordnr
    }
}
/// Find the keep-case word that matches case-folded `fword`; `kword` becomes empty when
/// there is none.
pub(super) unsafe fn find_keepcap_word(
    h: &SoundHost,
    slang: *const Slang,
    fword: *const u8,
    kword: *mut u8,
) {
    unsafe {
        let mut uword = [0u8; MAXWLEN]; // "fword" in upper-case
        let mut arridx = [0usize; MAXWLEN];
        let mut round = [0i32; MAXWLEN];
        let mut fwordidx = [0usize; MAXWLEN];
        let mut uwordidx = [0usize; MAXWLEN];
        let mut kwordlen = [0usize; MAXWLEN];
        let byts = (*slang).sl_kbyts;
        let idxs = (*slang).sl_kidxs;
        if byts.is_null() {
            // array is empty: "cannot happen"
            *kword = 0;
            return;
        }
        // Make an all-cap version of "fword".
        let chars = suggest_list::dict(&*h.list).characters;
        characters::reovim_spell_allcap(fword, uword.as_mut_ptr(), chars);

        // Each character needs to be tried both case-folded and upper-case. All this gets
        // very complicated if we keep in mind that changing case may change the byte length
        // of a multi-byte character...
        let mut depth = 0isize;
        while depth >= 0 {
            let d = depth as usize;
            if *fword.add(fwordidx[d]) == 0 {
                // We are at the end of "fword". If the tree allows a word to end here we have
                // found a match.
                if *byts.add(arridx[d] + 1) == 0 {
                    *kword.add(kwordlen[d]) = 0;
                    return;
                }
                // kword is getting too long, continue one level up
                depth -= 1;
            } else {
                round[d] += 1;
                if round[d] > 2 {
                    // tried both fold-case and upper-case character, continue one level up
                    depth -= 1;
                    continue;
                }
                // round[depth] == 1: Try using the folded-case character.
                // round[depth] == 2: Try using the upper-case character.
                let flen = utf8::reovim_utf_ptr2len(fword.add(fwordidx[d])) as usize;
                let ulen = utf8::reovim_utf_ptr2len(uword.as_ptr().add(uwordidx[d])) as usize;
                let (mut p, len) = if round[d] == 1 {
                    (fword.add(fwordidx[d]), flen)
                } else {
                    (uword.as_ptr().add(uwordidx[d]), ulen)
                };
                let start = p;
                let mut l = len;
                let mut tryidx = arridx[d] as i32;
                while l > 0 {
                    // Perform a binary search in the list of accepted bytes.
                    let count = i32::from(*byts.add(tryidx as usize));
                    tryidx += 1;
                    let c = *p;
                    p = p.add(1);
                    let mut lo = tryidx;
                    let mut hi = tryidx + count - 1;
                    while lo < hi {
                        let m = (lo + hi) / 2;
                        let b = *byts.add(m as usize);
                        if b > c {
                            hi = m - 1;
                        } else if b < c {
                            lo = m + 1;
                        } else {
                            lo = m;
                            hi = m;
                            break;
                        }
                    }
                    // Stop if there is no matching byte.
                    if hi < lo || *byts.add(lo as usize) != c {
                        break;
                    }
                    // Continue at the child (if there is one).
                    tryidx = *idxs.add(lo as usize);
                    l -= 1;
                }
                if l == 0 {
                    // Found the matching char. Copy it to "kword" and go a level deeper.
                    // strncpy: stop at a NUL and pad with NULs.
                    let dst = kword.add(kwordlen[d]);
                    let mut ended = false;
                    for i in 0..len {
                        let b = if ended { 0 } else { *start.add(i) };
                        ended |= b == 0;
                        *dst.add(i) = b;
                    }
                    kwordlen[d + 1] = kwordlen[d] + len;
                    fwordidx[d + 1] = fwordidx[d] + flen;
                    uwordidx[d + 1] = uwordidx[d] + ulen;
                    depth += 1;
                    arridx[d + 1] = tryidx as usize;
                    round[d + 1] = 0;
                }
            }
        }
        // Didn't find it: "cannot happen".
        *kword = 0;
    }
}
/// A sound-a-like word was found in the trie: find all the original words that fold to it
/// and add them as suggestions.
pub(super) unsafe fn add_sound_suggest(
    h: &SoundHost,
    su: *mut SugInfo,
    goodword: *mut u8,
    score: i32,
    lp: *mut LangP,
) {
    unsafe {
        let list = &*h.list;
        let sc = &*list.score;
        let nav = suggest_list::nav(list);
        let dict = suggest_list::dict(list);
        let hashes = dict.hashes;
        let slang = (*lp).slang;
        let mut theword = [0u8; MAXWLEN];

        // It's very well possible that the same soundfold word is found several times with
        // different scores. Since the following is quite slow only do the words that have a
        // better score than we had before. Use a hashtable to remember the words that have
        // been done.
        let table = ptr::addr_of_mut!((*slang).sl_sounddone);
        let hash = crate::reovim_hash_hash(goodword);
        let goodword_len = CStr::from_ptr(goodword.cast()).count_bytes();
        let hi: *mut HashItem = hashtab::reovim_hash_lookup_host(
            (*table).array,
            (*table).mask,
            goodword,
            goodword_len,
            hash,
            hashes,
        );
        if (*hi).key.is_null() || (*hi).key == (*hashes).removed {
            let sft = allocation::xmalloc(SFT_WORD + goodword_len + 1).cast::<u8>();
            sft.cast::<i16>().write(score as i16);
            ptr::copy_nonoverlapping(goodword, sft.add(SFT_WORD), goodword_len + 1);
            hashtab::reovim_hash_add_item_full(table, hi, sft.add(SFT_WORD), hash, hashes);
        } else {
            let stored: *mut i16 = (*hi).key.cast_mut().sub(SFT_WORD).cast();
            if score >= i32::from(*stored) {
                return;
            }
            *stored = score as i16;
        }

        // Find the word nr in the soundfold tree.
        let sfwordnr = soundfold_find(slang, goodword);
        if sfwordnr < 0 {
            let messages = (*(*(*nav.input).buffers).input).messages;
            message::reovim_internal_error(c"add_sound_suggest()".as_ptr().cast(), messages);
            return;
        }

        // Go over the list of good words that produce this soundfold word.
        let mut nrline = memline::reovim_ml_get_buf((*slang).sl_sugbuf, sfwordnr + 1, nav.lines);
        let mut orgnr = 0;
        while *nrline != 0 {
            // The wordnr was stored in a NUL terminated byte string of 1, 2, 3 or 4 bytes.
            orgnr += suggest_score::bytes2offset(&mut nrline);

            let byts = (*slang).sl_fbyts;
            let idxs = (*slang).sl_fidxs;
            let at = |n: i32| i32::from(*byts.add(n as usize));

            // Lookup the word "orgnr" one of the two tries.
            let mut n = 0i32;
            let mut wordcount = 0;
            let mut wlen = 0usize;
            let mut i = 1i32;
            'walk: while wlen < MAXWLEN - 3 {
                i = 1;
                if wordcount == orgnr && at(n + 1) == 0 {
                    break; // found end of word
                }
                if at(n + 1) == 0 {
                    wordcount += 1;
                }
                // skip over the NUL bytes
                while at(n + i) == 0 {
                    if i > at(n) {
                        // safety check
                        theword[wlen..wlen + 3].copy_from_slice(b"BAD");
                        wlen += 3;
                        break 'walk;
                    }
                    i += 1;
                }
                // One of the siblings must have the word.
                while i < at(n) {
                    let wc = *idxs.add(*idxs.add((n + i) as usize) as usize);
                    if wordcount + wc > orgnr {
                        break;
                    }
                    wordcount += wc;
                    i += 1;
                }
                theword[wlen] = at(n + i) as u8;
                n = *idxs.add((n + i) as usize);
                wlen += 1;
            }
            theword[wlen] = 0;

            // Go over the possible flags and regions.
            while i <= at(n) && at(n + i) == 0 {
                let mut cword = [0u8; MAXWLEN];
                let mut flags = *idxs.add((n + i) as usize);
                i += 1;
                // skip words with the NOSUGGEST flag
                if flags & WF_NOSUGGEST != 0 {
                    continue;
                }
                let p: *const u8 = if flags & WF_KEEPCAP != 0 {
                    // Must find the word in the keep-case tree.
                    find_keepcap_word(h, slang, theword.as_ptr(), cword.as_mut_ptr());
                    cword.as_ptr()
                } else {
                    flags |= (*su).badflags;
                    if flags & WF_CAPMASK != 0 {
                        // Need to fix case according to "flags".
                        characters::reovim_spell_make_case(
                            theword.as_mut_ptr(),
                            cword.as_mut_ptr(),
                            flags,
                            dict.characters,
                        );
                        cword.as_ptr()
                    } else {
                        theword.as_ptr()
                    }
                };

                // Add the suggestion.
                if *h.sps_flags & SPS_DOUBLE != 0 {
                    // Add the suggestion if the score isn't too bad.
                    if score <= (*su).maxscore {
                        suggest_list::add(
                            list,
                            su,
                            ptr::addr_of_mut!((*su).sga),
                            p,
                            (*su).badlen,
                            score,
                            0,
                            false,
                            slang,
                            false,
                        );
                    }
                } else {
                    // Add a penalty for words in another region.
                    let mut goodscore = if flags & WF_REGION != 0
                        && ((flags as u32 >> 16) & (*lp).region as u32) == 0
                    {
                        SCORE_REGION
                    } else {
                        0
                    };
                    // Add a small penalty for changing the first letter from lower to upper
                    // case. Helps for "tath" -> "Kath", which is less common than "tath" ->
                    // "path". Don't do it when the letter is the same, that has already been
                    // counted.
                    let gc = utf8::reovim_utf_ptr2char(p);
                    if suggest_score::isupper(sc, gc) {
                        let bc = utf8::reovim_utf_ptr2char((*su).badword.as_ptr());
                        if !suggest_score::isupper(sc, bc)
                            && suggest_score::tofold(sc, bc) != suggest_score::tofold(sc, gc)
                        {
                            goodscore += SCORE_ICASE / 2;
                        }
                    }
                    // Compute the score for the good word. This only does letter insert/
                    // delete/swap/replace. REP items are not considered, which may make the
                    // score a bit higher. Use a limit for the score to make it work faster.
                    // Use MAXSCORE(), because RESCORE() will change the score. If the limit
                    // is very high then the iterative method is inefficient, using an array
                    // is quicker.
                    let limit = (4 * ((*su).sfmaxscore - goodscore) - score) / 3;
                    goodscore += if limit > SCORE_LIMITMAX {
                        suggest_score::edit_score(sc, slang, (*su).badword.as_ptr(), p)
                    } else {
                        suggest_score::edit_score_limit(sc, slang, (*su).badword.as_ptr(), p, limit)
                    };

                    // When going over the limit don't bother to do the rest.
                    if goodscore < SCORE_MAXMAX {
                        // Give a bonus to words seen before.
                        goodscore = suggest_score::wordcount_adj(sc, slang, goodscore, p, false);
                        // Add the suggestion if the score isn't too bad.
                        goodscore = (3 * goodscore + score) / 4;
                        if goodscore <= (*su).sfmaxscore {
                            suggest_list::add(
                                list,
                                su,
                                ptr::addr_of_mut!((*su).ga),
                                p,
                                (*su).badlen,
                                goodscore,
                                score,
                                true,
                                slang,
                                true,
                            );
                        }
                    }
                }
            }
        }
    }
}

/// # Safety
/// Host is the Native sound-suggestion Host.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_sugsound_prep(host: *const SoundHost) {
    unsafe { prep(&*host) }
}
/// # Safety
/// `su` is the live suggestion search record.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_spell_sugsound_try(
    su: *mut SugInfo,
    host: *const SoundHost,
) {
    unsafe { try_soundalike(&*host, su) }
}
/// # Safety
/// Host is the Native sound-suggestion Host.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_sugsound_finish(host: *const SoundHost) {
    unsafe { finish(&*host) }
}
/// # Safety
/// `goodword` is a NUL-terminated sound-folded word found in the trie of `lp`.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_spell_sugsound_add(
    su: *mut SugInfo,
    goodword: *mut u8,
    score: i32,
    lp: *mut LangP,
    host: *const SoundHost,
) {
    unsafe { add_sound_suggest(&*host, su, goodword, score, lp) }
}
/// # Safety
/// `slang` has a sound-folded trie and `word` is NUL-terminated.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_sugsound_find(slang: *const Slang, word: *const u8) -> i32 {
    unsafe { soundfold_find(slang, word) }
}
/// # Safety
/// `fword` is NUL-terminated and `kword` has room for MAXWLEN bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_spell_sugsound_keepcap(
    slang: *const Slang,
    fword: *const u8,
    kword: *mut u8,
    host: *const SoundHost,
) {
    unsafe { find_keepcap_word(&*host, slang, fword, kword) }
}
