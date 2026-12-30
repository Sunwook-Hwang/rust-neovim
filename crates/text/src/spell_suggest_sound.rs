//! Sound-based spelling suggestions: walking the sound-folded trie, mapping a sound-folded
//! word back to the words that fold to it, and finding the keep-case form of a word.
use crate::spell_characters as characters;
use crate::spell_dictionary as dictionary;
use crate::spell_models::{Language, Slang, SpellTrie, child_at};
use crate::spell_phonetic as phonetic;
use crate::spell_suggest_list::{self as suggest_list, SugInfo, SugTarget};
use crate::spell_suggest_score as suggest_score;
use crate::spell_suggest_walk as suggest_walk;
use crate::spell_window::SpellBlock;
use crate::upcalls::reovim_upcall_l2s_ml_with_line as ml_with_line;
use core::sync::atomic::{AtomicI32, Ordering};
use reovim_base::utf8;

#[allow(non_upper_case_globals)]
pub static sps_flags: AtomicI32 = AtomicI32::new(1); // SPS_BEST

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
/// Whether `slang` has sound folding and a loaded sound-folded word tree.
fn has_sound_tree(slang: &Slang) -> bool {
    slang.sl_sal.has_rules() && !slang.sl_strie.is_empty()
}

fn clear_sounddone() {
    for lp in SpellBlock::current().languages().iter() {
        lp.lp_slang.read(|slang| {
            if has_sound_tree(slang) {
                slang.clear_sounddone();
            }
        });
    }
}

/// Prepare for calling `try_soundalike`.
pub fn prep() {
    // Do this for all languages that support sound folding and for which a .sug file has
    // been loaded: prepare the hashtable used by add_sound_suggest().
    clear_sounddone();
}

/// Find suggestions by comparing the word in a sound-a-like form.
pub fn try_soundalike(su: &mut SugInfo) {
    let mut salword = [0u8; MAXWLEN];
    for lp in SpellBlock::current().languages().iter() {
        let should_walk = lp
            .lp_slang
            .read(|slang| {
                if has_sound_tree(slang) {
                    // soundfold the bad word
                    phonetic::fold(slang, su.fbadword_bytes(), true, &mut salword);
                    true
                } else {
                    false
                }
            })
            .unwrap_or(false);
        if should_walk {
            // try all kinds of inserts/deletes/swaps/etc.
            suggest_walk::walk(su, lp, &mut salword, true, false);
        }
    }
}

/// Finish up after calling `try_soundalike`.
pub fn finish() {
    // Clear the sounddone map; it may also be used by another region.
    clear_sounddone();
}

/// Pure Safe Rust lookup of the word number of sound-folded `word` in `strie`, or `-1`.
pub fn soundfold_find_trie(strie: &SpellTrie, word: &[u8]) -> i32 {
    if strie.is_empty() {
        return -1;
    }
    let mut arridx = 0usize;
    let mut wlen = 0usize;
    let mut wordnr = 0i32;
    loop {
        // First byte is the number of possible bytes.
        let mut len = i32::from(strie.byte(arridx));
        arridx += 1;
        // If the first possible byte is a zero the word could end here. If the word
        // ends we found the word. If not skip the NUL bytes.
        let mut c = word.get(wlen).copied().map_or(0, i32::from);
        if strie.byte(arridx) == 0 {
            if c == 0 {
                break;
            }
            // Skip over the zeros, there can be several.
            while len > 0 && strie.byte(arridx) == 0 {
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
        while i32::from(strie.byte(arridx)) < c {
            // The word count is in the first idxs[] entry of the child.
            wordnr += strie.index(strie.index(arridx) as usize);
            arridx += 1;
            len -= 1;
            if len == 0 {
                // end of the bytes, didn't find it
                return -1;
            }
        }
        if i32::from(strie.byte(arridx)) != c {
            // didn't find the byte
            return -1;
        }
        // Continue at the child (if there is one).
        arridx = strie.index(arridx) as usize;
        wlen += 1;
        // One space in the good word may stand for several spaces in the checked word.
        if c == i32::from(b' ') {
            while matches!(word.get(wlen), Some(b' ' | b'\t')) {
                wlen += 1;
            }
        }
    }
    wordnr
}

/// Find the word number of sound-folded `word` in the sound-folded trie, or `-1`.
fn soundfold_find(slang: &Slang, word: &[u8]) -> i32 {
    soundfold_find_trie(&slang.sl_strie, word)
}

/// Find the keep-case word that matches case-folded `fword`; `kword` becomes empty when
/// there is none.
pub fn find_keepcap_word(slang: &Slang, fword: &[u8], kword: &mut [u8]) {
    if kword.is_empty() {
        return;
    }
    let trie = &slang.sl_ktrie;
    if trie.is_empty() {
        // array is empty: "cannot happen"
        kword[0] = 0;
        return;
    }
    let mut uword = [0u8; MAXWLEN]; // "fword" in upper-case
    characters::allcap_slice(fword, &mut uword);
    let uword_bytes = characters::cstr_slice(&uword);

    let mut arridx = [0usize; MAXWLEN];
    let mut round = [0i32; MAXWLEN];
    let mut fwordidx = [0usize; MAXWLEN];
    let mut uwordidx = [0usize; MAXWLEN];
    let mut kwordlen = [0usize; MAXWLEN];

    let mut depth = 0isize;
    while depth >= 0 {
        let d = depth as usize;
        if fwordidx[d] >= fword.len() {
            // We are at the end of "fword". If the tree allows a word to end here we have
            // found a match.
            if trie.byte(arridx[d] + 1) == 0 {
                kword[kwordlen[d]] = 0;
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
            let flen = utf8::decode_with_length_slice(&fword[fwordidx[d]..])
                .0
                .max(1);
            let ulen = uword_bytes
                .get(uwordidx[d]..)
                .map_or(1, |s| utf8::decode_with_length_slice(s).0.max(1));
            let (cand, len) = if round[d] == 1 {
                (&fword[fwordidx[d]..], flen)
            } else {
                (uword_bytes.get(uwordidx[d]..).unwrap_or(&[]), ulen)
            };
            let mut l = len;
            let mut ci = 0usize;
            let mut tryidx = arridx[d] as i32;
            while l > 0 {
                // Perform a binary search in the list of accepted bytes.
                let count = i32::from(trie.byte(tryidx as usize));
                let c = cand.get(ci).copied().unwrap_or(0);
                ci += 1;
                // Stop if there is no matching byte.
                let Some(at) = child_at(&trie.byts, tryidx + 1, count, c) else {
                    break;
                };
                // Continue at the child (if there is one).
                tryidx = trie.index(at as usize);
                l -= 1;
            }
            if l == 0 {
                // Found the matching char. Copy it to "kword" and go a level deeper.
                let dst = &mut kword[kwordlen[d]..kwordlen[d] + len];
                let mut ended = false;
                for (slot, idx) in dst.iter_mut().zip(0..len) {
                    let b = if ended {
                        0
                    } else {
                        cand.get(idx).copied().unwrap_or(0)
                    };
                    ended |= b == 0;
                    *slot = b;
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
    kword[0] = 0;
}

/// Pure Safe Rust lookup of the `orgnr`-th word in `ftrie`, writing the NUL-terminated word
/// into `theword` and returning `(terminal_node_idx, first_flag_offset)`.
pub fn lookup_ftrie_word_by_nr(
    ftrie: &SpellTrie,
    orgnr: i32,
    theword: &mut [u8; MAXWLEN],
) -> (usize, usize) {
    let mut n = 0usize;
    let mut wordcount = 0i32;
    let mut wlen = 0usize;
    let mut i = 1usize;
    'walk: while wlen < MAXWLEN - 3 {
        i = 1;
        if wordcount == orgnr && ftrie.byte(n + 1) == 0 {
            break; // found end of word
        }
        if ftrie.byte(n + 1) == 0 {
            wordcount += 1;
        }
        // skip over the NUL bytes
        while ftrie.byte(n + i) == 0 {
            if i > usize::from(ftrie.byte(n)) {
                // safety check
                theword[wlen..wlen + 3].copy_from_slice(b"BAD");
                wlen += 3;
                break 'walk;
            }
            i += 1;
        }
        // One of the siblings must have the word.
        while i < usize::from(ftrie.byte(n)) {
            let wc = ftrie.index(ftrie.index(n + i) as usize);
            if wordcount.wrapping_add(wc) > orgnr {
                break;
            }
            wordcount = wordcount.wrapping_add(wc);
            i += 1;
        }
        theword[wlen] = ftrie.byte(n + i);
        n = ftrie.index(n + i) as usize;
        wlen += 1;
    }
    theword[wlen] = 0;
    (n, i)
}

/// A sound-a-like word was found in the trie: find all the original words that fold to it
/// and add them as suggestions.
pub fn add_sound_suggest(su: &mut SugInfo, good_bytes: &[u8], score: i32, lp: &Language) {
    let slang_file = lp.lp_slang;
    let Some(slang_rc) = slang_file.snapshot() else {
        return;
    };
    let slang = slang_rc.as_ref();
    {
        if !slang.record_sounddone(good_bytes, score as i16) {
            return;
        }

        // Find the word nr in the soundfold tree.
        let sfwordnr = soundfold_find(slang, good_bytes);
        if sfwordnr < 0 {
            const MSG: &[u8] = b"E685: Internal error: add_sound_suggest()";
            reovim_base::upcalls::siemsg(MSG);
            return;
        }

        // Go over the list of good words that produce this soundfold word.
        let Some(sugbuf) = slang.sl_sugbuf.and_then(dictionary::live_buffer) else {
            return;
        };
        let mut nrline_owned = Vec::new();
        ml_with_line(sugbuf, sfwordnr + 1, &mut |line| {
            let end = line.iter().position(|&b| b == 0).unwrap_or(line.len());
            nrline_owned.extend_from_slice(&line[..end]);
        });
        let mut nrline = nrline_owned.as_slice();
        let mut theword = [0u8; MAXWLEN];
        let mut orgnr = 0i32;
        let ftrie = &slang.sl_ftrie;
        let is_double = sps_flags.load(Ordering::Relaxed) & SPS_DOUBLE != 0;

        while !nrline.is_empty() {
            // The wordnr was stored in a NUL terminated byte string of 1, 2, 3 or 4 bytes.
            let Some((delta, consumed)) = suggest_score::decode_sug_offset(nrline) else {
                break; // cut off in a damaged file
            };
            nrline = &nrline[consumed..];
            orgnr = orgnr.wrapping_add(delta);

            let (n, mut i) = lookup_ftrie_word_by_nr(ftrie, orgnr, &mut theword);
            let theword_bytes = characters::cstr_slice(&theword);

            // Go over the possible flags and regions.
            while i <= usize::from(ftrie.byte(n)) && ftrie.byte(n + i) == 0 {
                let mut cword = [0u8; MAXWLEN];
                let mut flags = ftrie.index(n + i);
                i += 1;
                // skip words with the NOSUGGEST flag
                if flags & WF_NOSUGGEST != 0 {
                    continue;
                }
                let p: &[u8] = if flags & WF_KEEPCAP != 0 {
                    // Must find the word in the keep-case tree.
                    find_keepcap_word(slang, theword_bytes, &mut cword);
                    characters::cstr_slice(&cword)
                } else {
                    flags |= su.badflags;
                    if flags & WF_CAPMASK != 0 {
                        // Need to fix case according to "flags".
                        characters::make_case_slice(theword_bytes, &mut cword, flags);
                        characters::cstr_slice(&cword)
                    } else {
                        theword_bytes
                    }
                };

                // Add the suggestion.
                if is_double {
                    // Add the suggestion if the score isn't too bad.
                    if score <= su.maxscore {
                        let badlen = su.badlen;
                        suggest_list::add(
                            su,
                            SugTarget::Sound,
                            p,
                            badlen,
                            score,
                            0,
                            false,
                            Some(slang_file),
                            false,
                        );
                    }
                } else {
                    // Add a penalty for words in another region.
                    let mut goodscore = if flags & WF_REGION != 0
                        && ((flags as u32 >> 16) & lp.lp_region as u32) == 0
                    {
                        SCORE_REGION
                    } else {
                        0
                    };
                    let (_, gc) = utf8::decode_with_length_slice(p);
                    if suggest_score::isupper(gc) {
                        let (_, bc) = utf8::decode_with_length_slice(su.badword_bytes());
                        if !suggest_score::isupper(bc)
                            && suggest_score::tofold(bc) != suggest_score::tofold(gc)
                        {
                            goodscore += SCORE_ICASE / 2;
                        }
                    }
                    let limit = (4 * (su.sfmaxscore - goodscore) - score) / 3;
                    goodscore += if limit > SCORE_LIMITMAX {
                        suggest_score::edit_score(Some(slang), su.badword_bytes(), p)
                    } else {
                        suggest_score::edit_score_limit(Some(slang), su.badword_bytes(), p, limit)
                    };

                    // When going over the limit don't bother to do the rest.
                    if goodscore < SCORE_MAXMAX {
                        // Give a bonus to words seen before.
                        goodscore = suggest_score::wordcount_adj(slang, goodscore, p, false);
                        // Add the suggestion if the score isn't too bad.
                        goodscore = (3 * goodscore + score) / 4;
                        if goodscore <= su.sfmaxscore {
                            let badlen = su.badlen;
                            suggest_list::add(
                                su,
                                SugTarget::Main,
                                p,
                                badlen,
                                goodscore,
                                score,
                                true,
                                Some(slang_file),
                                true,
                            );
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod spell_suggest_sound_safe_tests {
    use super::{MAXWLEN, lookup_ftrie_word_by_nr, soundfold_find_trie};
    use crate::spell_characters::cstr_slice;
    use crate::spell_models::SpellTrie;

    #[test]
    fn soundfold_find_trie_and_lookup_ftrie_word_by_nr_roundtrip() {
        // Compressed trie containing 3 words in lexicographical order:
        //   0: "a"  (flags = 0x10)
        //   1: "ab" (flags = 0x20)
        //   2: "b"  (flags = 0x30)
        // Node layout: [count, child_bytes...] with parallel idxs [word_count, child_node_or_flags...]
        //   root @ 0: count=2, 'a' -> 3, 'b' -> 8 (word_count=3)
        //   node 'a' @ 3: count=2, 0 -> flags 0x10, 'b' -> 6 (word_count=2)
        //   node 'ab' @ 6: count=1, 0 -> flags 0x20 (word_count=1)
        //   node 'b' @ 8: count=1, 0 -> flags 0x30 (word_count=1)
        let trie = SpellTrie {
            byts: vec![2, b'a', b'b', 2, 0, b'b', 1, 0, 1, 0],
            idxs: vec![3, 3, 8, 2, 0x10, 6, 1, 0x20, 1, 0x30],
        };

        assert_eq!(soundfold_find_trie(&trie, b"a"), 0);
        assert_eq!(soundfold_find_trie(&trie, b"ab"), 1);
        assert_eq!(soundfold_find_trie(&trie, b"b"), 2);
        assert_eq!(soundfold_find_trie(&trie, b"c"), -1);
        assert_eq!(soundfold_find_trie(&trie, b"abc"), -1);
        assert_eq!(soundfold_find_trie(&SpellTrie::default(), b"a"), -1);

        let mut buf = [0u8; MAXWLEN];
        let (n0, i0) = lookup_ftrie_word_by_nr(&trie, 0, &mut buf);
        assert_eq!(cstr_slice(&buf), b"a");
        assert_eq!(trie.idxs[n0 + i0], 0x10);

        let (n1, i1) = lookup_ftrie_word_by_nr(&trie, 1, &mut buf);
        assert_eq!(cstr_slice(&buf), b"ab");
        assert_eq!(trie.idxs[n1 + i1], 0x20);

        let (n2, i2) = lookup_ftrie_word_by_nr(&trie, 2, &mut buf);
        assert_eq!(cstr_slice(&buf), b"b");
        assert_eq!(trie.idxs[n2 + i2], 0x30);
    }
}
