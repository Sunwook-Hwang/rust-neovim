//! The spelling suggestion trie walk: a state machine that tries adding, removing, swapping
//! and replacing letters at each node of the word tree (or the sound-folded word tree).
use crate::spell_characters as characters;
use crate::spell_dictionary as dictionary;
use crate::spell_files;
use crate::spell_models::{Language, byte_at, index_at};
use crate::spell_suggest_list::{self as suggest_list, SugInfo, SugTarget};
use crate::spell_suggest_score as suggest_score;
use crate::spell_suggest_sound as suggest_sound;
use crate::upcalls::reovim_upcall_l5i_os_breakcheck as os_breakcheck;
use core::sync::atomic::{AtomicI32, Ordering};
use core::{mem, ptr};
use reovim_base::grapheme::utf_iscomposing_legacy as utf_iscomposing;
use reovim_base::mbyte::previous_start;
use reovim_base::{grapheme, text_unicode, unicode, utf8};
use std::time::{Duration, Instant};

#[allow(non_upper_case_globals)]
pub static spell_suggest_timeout: AtomicI32 = AtomicI32::new(5000);

/// When a walk started at `start` has to give up; `None` when the `timeout:` item of
/// `'spellsuggest'` is zero or negative, which means no limit.
fn walk_deadline(start: Instant, timeout_ms: i32) -> Option<Instant> {
    let millis = u64::try_from(timeout_ms).ok().filter(|&ms| ms > 0)?;
    Some(start + Duration::from_millis(millis))
}

const MAXWLEN: usize = 254;
const WF_REGION: i32 = 0x01;
const WF_ONECAP: i32 = 0x02;
const WF_ALLCAP: i32 = 0x04;
const WF_RARE: i32 = 0x08;
const WF_BANNED: i32 = 0x10;
const WF_MIXCAP: i32 = 0x20;
const WF_KEEPCAP: i32 = 0x80;
const WF_NEEDCOMP: i32 = 0x0200;
const WF_NOSUGGEST: i32 = 0x0400;
const WF_RAREPFX: i32 = 0x01 << 24;

// score for various changes
const SCORE_SPLIT: i32 = 149; // split bad word
const SCORE_SPLIT_NO: i32 = 249; // split bad word with NOSPLITSUGS
const SCORE_ICASE: i32 = 52; // slightly different case
const SCORE_REGION: i32 = 200; // word is for different region
const SCORE_RARE: i32 = 180; // rare word
const SCORE_SWAP: i32 = 75; // swap two characters
const SCORE_SWAP3: i32 = 110; // swap two characters in three
const SCORE_REP: i32 = 65; // REP replacement
const SCORE_SUBST: i32 = 93; // substitute a character
const SCORE_SIMILAR: i32 = 33; // substitute a similar character
const SCORE_SUBCOMP: i32 = 33; // substitute a composing character
const SCORE_DEL: i32 = 94; // delete a character
const SCORE_DELDUP: i32 = 66; // delete a duplicated character
const SCORE_DELCOMP: i32 = 28; // delete a composing character
const SCORE_INS: i32 = 96; // insert a character
const SCORE_INSDUP: i32 = 67; // insert a duplicate character
const SCORE_INSCOMP: i32 = 30; // insert a composing character
const SCORE_NONWORD: i32 = 103; // change non-word to word char

// For finding suggestions: At each node in the tree these states are tried:
/// At start of node check for NUL bytes (goodword ends); if badword ends there is a match,
/// otherwise try splitting word.
const STATE_START: i32 = 0;
const STATE_NOPREFIX: i32 = 1; // try without prefix
const STATE_SPLITUNDO: i32 = 2; // Undo splitting.
const STATE_ENDNUL: i32 = 3; // Past NUL bytes at start of the node.
const STATE_PLAIN: i32 = 4; // Use each byte of the node.
const STATE_DEL: i32 = 5; // Delete a byte from the bad word.
const STATE_INS_PREP: i32 = 6; // Prepare for inserting bytes.
const STATE_INS: i32 = 7; // Insert a byte in the bad word.
const STATE_SWAP: i32 = 8; // Swap two bytes.
const STATE_UNSWAP: i32 = 9; // Undo swap two characters.
const STATE_SWAP3: i32 = 10; // Swap two characters over three.
const STATE_UNSWAP3: i32 = 11; // Undo Swap two characters over three.
const STATE_UNROT3L: i32 = 12; // Undo rotate three characters left
const STATE_UNROT3R: i32 = 13; // Undo rotate three characters right
const STATE_REP_INI: i32 = 14; // Prepare for using REP items.
const STATE_REP: i32 = 15; // Use matching REP items from the .aff file.
const STATE_REP_UNDO: i32 = 16; // Undo a REP item replacement.
const STATE_FINAL: i32 = 17; // End of this node.

// values for ts_isdiff
const DIFF_NONE: u8 = 0; // no different byte (yet)
const DIFF_YES: u8 = 1; // different byte found
const DIFF_INSERT: u8 = 2; // inserting character

// values for ts_flags
const TSF_PREFIXOK: u8 = 1; // already checked that prefix is OK
const TSF_DIDSPLIT: u8 = 2; // tried split at this point
const TSF_DIDDEL: u8 = 4; // did a delete, "ts_delidx" has index

// special values ts_prefixdepth
const PFD_NOPREFIX: u8 = 0xff; // not using prefixes
const PFD_PREFIXTREE: u8 = 0xfe; // walking through the prefix tree
const PFD_NOTSPECIAL: u8 = 0xfd; // highest value that's not special

/// The state at each level of the walk (`trystate_T`).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct TryState {
    /// state at this level, STATE_
    pub state: i32,
    pub score: i32,
    /// index in tree array, start of node
    pub arridx: i32,
    /// index in list of child nodes
    pub curi: i16,
    /// index in fword[], case-folded bad word
    pub fidx: u8,
    /// ts_fidx at which bytes may be changed
    pub fidxtry: u8,
    /// valid length of tword[]
    pub twordlen: u8,
    /// stack depth for end of prefix or PFD_PREFIXTREE or PFD_NOPREFIX
    pub prefixdepth: u8,
    /// TSF_ flags
    pub flags: u8,
    /// number of bytes in tword character
    pub tcharlen: u8,
    /// current byte index in tword character
    pub tcharidx: u8,
    /// DIFF_ values
    pub isdiff: u8,
    /// index in fword where badword char started
    pub fcharstart: u8,
    /// length of word in "preword[]"
    pub prewordlen: u8,
    /// index in "tword" after last split
    pub splitoff: u8,
    /// "ts_fidx" at word split
    pub splitfidx: u8,
    /// nr of compound words used
    pub complen: u8,
    /// index for "compflags" where word was spit
    pub compsplit: u8,
    /// su_badflags saved here
    pub save_badflags: u8,
    /// index in fword for char that was deleted, valid when "ts_flags" has TSF_DIDDEL
    pub delidx: u8,
}
const _: () = assert!(
    mem::size_of::<TryState>() == 32
        && mem::offset_of!(TryState, score) == 4
        && mem::offset_of!(TryState, arridx) == 8
        && mem::offset_of!(TryState, curi) == 12
        && mem::offset_of!(TryState, fidx) == 14
        && mem::offset_of!(TryState, fidxtry) == 15
        && mem::offset_of!(TryState, twordlen) == 16
        && mem::offset_of!(TryState, prefixdepth) == 17
        && mem::offset_of!(TryState, flags) == 18
        && mem::offset_of!(TryState, tcharlen) == 19
        && mem::offset_of!(TryState, tcharidx) == 20
        && mem::offset_of!(TryState, isdiff) == 21
        && mem::offset_of!(TryState, fcharstart) == 22
        && mem::offset_of!(TryState, prewordlen) == 23
        && mem::offset_of!(TryState, splitoff) == 24
        && mem::offset_of!(TryState, splitfidx) == 25
        && mem::offset_of!(TryState, complen) == 26
        && mem::offset_of!(TryState, compsplit) == 27
        && mem::offset_of!(TryState, save_badflags) == 28
        && mem::offset_of!(TryState, delidx) == 29
);

/// Pure Safe Rust in-place prefix replacement in a NUL-terminated buffer `buf`.
/// Shifts the NUL-terminated tail after `old_len` to `replacement.len()`, writes `replacement`,
/// and returns `replacement.len() as i32 - old_len as i32`.
fn replace_cstr_prefix_in_place(buf: &mut [u8], old_len: usize, replacement: &[u8]) -> i32 {
    let new_len = replacement.len();
    if old_len != new_len {
        let tail_nul = old_len
            + buf[old_len..]
                .iter()
                .position(|&b| b == 0)
                .unwrap_or(buf.len() - old_len - 1);
        buf.copy_within(old_len..=tail_nul, new_len);
    }
    buf[..new_len].copy_from_slice(replacement);
    new_len as i32 - old_len as i32
}
fn iswhite(c: u8) -> bool {
    c == b' ' || c == b'\t'
}
/// Pure Safe Rust length of leading ASCII horizontal whitespace (`' '` or `'\t'`).
pub fn skip_whitespace_len(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .position(|&b| !iswhite(b))
        .unwrap_or(bytes.len())
}
/// Pure Safe Rust byte offset of the last whitespace-delimited word in `bytes`.
pub fn last_word_offset(bytes: &[u8]) -> usize {
    let mut pos = 0usize;
    loop {
        let non_ws = crate::spell_suggest_list::skip_non_whitespace_len(&bytes[pos..]);
        let after_word = pos + non_ws;
        if after_word >= bytes.len() {
            return pos;
        }
        pos = after_word + skip_whitespace_len(&bytes[after_word..]);
    }
}
/// The trailing word slice in a whitespace-separated list of words.
fn last_word(bytes: &[u8]) -> &[u8] {
    &bytes[last_word_offset(bytes)..]
}
/// The byte at index `i` of a tree byte slice.
#[inline]
fn at(byts: &[u8], i: i32) -> i32 {
    i32::from(byte_at(byts, i as usize))
}

/// Byte length of the leading UTF-8 character in `bytes`, matching C `utf_ptr2len()` on a
/// NUL-terminated string: returns 0 for empty/NUL and 1 when a multi-byte lead is cut off by
/// the end of the slice (where C reads the NUL byte).
#[inline]
fn utf_ptr2len(bytes: &[u8]) -> usize {
    if bytes.is_empty() || bytes[0] == 0 {
        0
    } else {
        let len = utf8::byte_length_slice(bytes);
        if len > bytes.len() { 1 } else { len }
    }
}

/// Try finding suggestions by adding/removing/swapping letters.
///
/// This uses a state machine. At each node in the tree we try various operations. When
/// trying if an operation works "depth" is increased and the stack[] is used to store info.
/// This allows combinations, thus insert one character, replace one and delete another. The
/// number of changes is limited by su->su_maxscore.
///
/// This is also used for the sound-folded word, "soundfold" is true then. The mechanism is
/// the same, but we find a match with a sound-folded word that comes from one or more
/// original words. Each of these words may be added, this is done by add_sound_suggest().
/// Don't use:
///      the prefix tree or the keep-case tree
///      "su->su_badlen"
///      anything to do with upper and lower case
///      anything to do with word or non-word characters ("spell_iswordp()")
///      banned words
///      word flags (rare, region, compounding)
///      word splitting for now
///      "similar_chars()"
///      use "slang->sl_repsal" instead of "lp->lp_replang->sl_rep"
fn trie_walk(
    su: &mut SugInfo,
    lp: &Language,
    fword: &mut [u8; MAXWLEN],
    soundfold: bool,
    mut record_state: impl FnMut(i32),
) {
    // Snapshot `Rc<Slang>` handles and drop the `STORE` borrow before walking, so
    // `os_breakcheck()` / `add_sound_suggest()` never run while `STORE` is borrowed.
    let (slang, replang) = spell_files::with_store(|store| {
        (
            store.get_rc(lp.lp_slang),
            lp.lp_replang.and_then(|file| store.get_rc(file)),
        )
    });
    let Some(slang) = slang else {
        return;
    };
    let slang = slang.as_ref();
    let replang = replang.as_deref();
    {
        let arabic = characters::arabic_shaping();
        let window = reovim_base::live_state::current_window().expect("curwin is set");
        fn text_at(buf: &[u8], off: usize) -> &[u8] {
            characters::cstr_slice(buf.get(off..).unwrap_or(&[]))
        }
        let ptr2char = |bytes: &[u8]| -> i32 {
            if bytes.is_empty() || bytes[0] == 0 {
                0
            } else {
                utf8::decode_with_length_slice(bytes).1
            }
        };
        let utfc_ptr2len = |bytes: &[u8]| reovim_base::grapheme::cluster_len(bytes, arabic);
        let byte2len = |c: i32| grapheme::reovim_utf_byte2len(c) as u8;
        let iswordp = |bytes: &[u8]| characters::starts_word(window, bytes);
        let iswordp_nmw = |bytes: &[u8]| characters::starts_plain_word(window, bytes);
        let mb_charlen = |bytes: &[u8]| -> i32 {
            let mut at = 0usize;
            let mut count = 0i32;
            while at < bytes.len() && bytes[at] != 0 {
                at += reovim_base::grapheme::cluster_len(&bytes[at..], arabic).max(1);
                count = count.wrapping_add(1);
            }
            count
        };
        let iscomposing = utf_iscomposing;

        let mut tword = [0u8; MAXWLEN]; // good word collected so far
        let mut stack = [TryState {
            state: STATE_START,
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
        }; MAXWLEN];
        // word found with proper case; concatenation of prefix compound words and split
        // word. NUL terminated when going deeper but not when coming back.
        let mut preword = [0u8; MAXWLEN * 3];
        let mut compflags = [0u8; MAXWLEN]; // compound flags, one for each word
        let mut repextra = 0i32; // extra bytes in fword[] from REP item
        let mut breakcheckcount = 1000;

        // Go through the whole case-fold tree, try changes at each node. "tword[]" contains
        // the word collected from nodes in the tree. "fword[]" the word we are trying to
        // match with (initially the bad word).
        let mut depth = 0i32;
        stack[0].curi = 1;

        let (mut byts, mut idxs): (&[u8], &[i32]);
        let (fbyts, fidxs): (&[u8], &[i32]);
        let ptrie: Option<(&[u8], &[i32])>;
        if soundfold {
            // Going through the soundfold tree.
            fbyts = slang.sl_strie.byts.as_slice();
            fidxs = slang.sl_strie.idxs.as_slice();
            byts = fbyts;
            idxs = fidxs;
            ptrie = None;
            stack[0].prefixdepth = PFD_NOPREFIX;
            stack[0].state = STATE_START;
        } else {
            // When there are postponed prefixes we need to use these first. At the end of
            // the prefix we continue in the case-fold tree.
            fbyts = slang.sl_ftrie.byts.as_slice();
            fidxs = slang.sl_ftrie.idxs.as_slice();
            ptrie = if !slang.sl_ptrie.is_empty() {
                Some((
                    slang.sl_ptrie.byts.as_slice(),
                    slang.sl_ptrie.idxs.as_slice(),
                ))
            } else {
                None
            };
            if let Some((pb, pi)) = ptrie {
                byts = pb;
                idxs = pi;
                stack[0].prefixdepth = PFD_PREFIXTREE;
                stack[0].state = STATE_NOPREFIX; // try without prefix first
            } else {
                byts = fbyts;
                idxs = fidxs;
                stack[0].prefixdepth = PFD_NOPREFIX;
                stack[0].state = STATE_START;
            }
        }

        // The loop may take an indefinite amount of time. Break out after some time.
        let deadline = walk_deadline(
            Instant::now(),
            spell_suggest_timeout.load(Ordering::Relaxed),
        );

        // TRY_DEEPER(): whether going one level deeper with "add" more score is possible.
        macro_rules! try_deeper {
            ($add:expr) => {
                depth < MAXWLEN as i32 - 1 && stack[depth as usize].score + $add < su.maxscore
            };
        }
        macro_rules! go_deeper {
            ($add:expr) => {
                suggest_list::go_deeper(&mut stack, depth as usize, $add)
            };
        }

        // Loop to find all suggestions. At each round we either:
        // - For the current state try one operation, advance "ts_curi", increase "depth".
        // - When a state is done go to the next, set "ts_state".
        // - When all states are tried decrease "depth".
        while depth >= 0 && !reovim_base::editor_globals::got_int() {
            let mut d = depth as usize;
            let mut state = stack[d].state;
            'again: loop {
                match state {
                    STATE_START | STATE_NOPREFIX => {
                        // Start of node: Deal with NUL bytes, which means tword[] may end
                        // here.
                        let mut arridx = stack[d].arridx; // current node in the tree
                        let mut len = at(byts, arridx); // bytes in this node
                        arridx += i32::from(stack[d].curi); // index of current byte

                        if stack[d].prefixdepth == PFD_PREFIXTREE {
                            // Skip over the NUL bytes, we use them later.
                            let mut n = 0;
                            while n < len && at(byts, arridx + n) == 0 {
                                n += 1;
                            }
                            stack[d].curi = (i32::from(stack[d].curi) + n) as i16;

                            // Always past NUL bytes now.
                            let was = stack[d].state;
                            record_state(stack[d].state);
                            stack[d].state = STATE_ENDNUL;
                            stack[d].save_badflags = su.badflags as u8;

                            // At end of a prefix or at start of prefixtree: check for
                            // following word.
                            if depth < MAXWLEN as i32 - 1
                                && (at(byts, arridx) == 0 || was == STATE_NOPREFIX)
                            {
                                // Set su->su_badflags to the caps type at this position.
                                // Use the caps type until here for the prefix itself.
                                let badline = su.badline_bytes();
                                let n_u = characters::nofold_length_bytes(
                                    &fword[..usize::from(stack[d].fidx)],
                                    badline,
                                    arabic,
                                )
                                .min(badline.len());
                                let flags = suggest_score::badword_captype(badline, n_u);
                                su.badflags = suggest_score::badword_captype(
                                    &badline[n_u..],
                                    (su.badlen.max(0) as usize).saturating_sub(n_u),
                                );
                                go_deeper!(0);
                                depth += 1;
                                d = depth as usize;
                                stack[d].prefixdepth = (depth - 1) as u8;
                                byts = fbyts;
                                idxs = fidxs;
                                stack[d].arridx = 0;

                                // Move the prefix to preword[] with the right case and make
                                // find_keepcap_word() works.
                                tword[usize::from(stack[d].twordlen)] = 0;
                                let pre_off = usize::from(stack[d].prewordlen);
                                characters::make_case_slice(
                                    text_at(&tword, usize::from(stack[d].splitoff)),
                                    &mut preword[pre_off..pre_off + MAXWLEN],
                                    flags,
                                );
                                stack[d].prewordlen = text_at(&preword, 0).len() as u8;
                                stack[d].splitoff = stack[d].twordlen;
                            }
                            break 'again;
                        }

                        if i32::from(stack[d].curi) > len || at(byts, arridx) != 0 {
                            // Past bytes in node and/or past NUL bytes.
                            record_state(stack[d].state);
                            stack[d].state = STATE_ENDNUL;
                            stack[d].save_badflags = su.badflags as u8;
                            break 'again;
                        }

                        // End of word in tree.
                        stack[d].curi = stack[d].curi.wrapping_add(1); // eat one NUL byte

                        let mut flags = index_at(idxs, arridx as usize);

                        // Skip words with the NOSUGGEST flag.
                        if flags & WF_NOSUGGEST != 0 {
                            break 'again;
                        }

                        let fend_idx = usize::from(stack[d].fidx);
                        let fend_byte = fword[fend_idx];
                        let fword_ends = fend_byte == 0
                            || if soundfold {
                                iswhite(fend_byte)
                            } else {
                                !iswordp(text_at(fword, fend_idx))
                            };
                        tword[usize::from(stack[d].twordlen)] = 0;

                        if stack[d].prefixdepth <= PFD_NOTSPECIAL
                            && stack[d].flags & TSF_PREFIXOK == 0
                            && let Some((pbyts, _)) = ptrie
                        {
                            // There was a prefix before the word. Check that the prefix can
                            // be used with this word.
                            // Count the length of the NULs in the prefix. If there are none
                            // this must be the first try without a prefix.
                            let mut n = stack[usize::from(stack[d].prefixdepth)].arridx;
                            len = at(pbyts, n);
                            n += 1;
                            let mut c = 0;
                            while c < len && at(pbyts, n + c) == 0 {
                                c += 1;
                            }
                            if c > 0 {
                                c = dictionary::prefix(
                                    c,
                                    n,
                                    flags,
                                    text_at(&tword, usize::from(stack[d].splitoff)),
                                    slang,
                                    false,
                                );
                                if c == 0 {
                                    break 'again;
                                }

                                // Use the WF_RARE flag for a rare prefix.
                                if c & WF_RAREPFX != 0 {
                                    flags |= WF_RARE;
                                }

                                // Tricky: when checking for both prefix and compounding we
                                // run into the prefix flag first. Remember that it's OK, so
                                // that we accept the prefix when arriving at a compound flag.
                                stack[d].flags |= TSF_PREFIXOK;
                            }
                        }

                        // Check NEEDCOMPOUND: can't use word without compounding. Do try
                        // appending another compound word below.
                        let mut goodword_ends = !(stack[d].complen == stack[d].compsplit
                            && fword_ends
                            && flags & WF_NEEDCOMP != 0);

                        let mut prev_char: Option<usize> = None;
                        let mut compound_ok = true;
                        if stack[d].complen > stack[d].compsplit {
                            if slang.sl_nobreak {
                                // There was a word before this word. When there was no
                                // change in this word (it was correct) add the first word as
                                // a suggestion. If this word was corrected too, we need to
                                // check if a correct word follows.
                                let flen = i32::from(stack[d].fidx) - i32::from(stack[d].splitfidx);
                                if flen
                                    == i32::from(stack[d].twordlen) - i32::from(stack[d].splitoff)
                                    && crate::spell_suggest_list::bytes_prefix_eq(
                                        text_at(fword, usize::from(stack[d].splitfidx)),
                                        text_at(&tword, usize::from(stack[d].splitoff)),
                                        flen as usize,
                                    )
                                {
                                    let pre_off = usize::from(stack[d].prewordlen);
                                    preword[pre_off] = 0;
                                    let newscore = suggest_score::wordcount_adj(
                                        slang,
                                        stack[d].score,
                                        text_at(&preword, pre_off),
                                        stack[d].prewordlen > 0,
                                    );
                                    // Add the suggestion if the score isn't too bad.
                                    if newscore <= su.maxscore {
                                        suggest_list::add(
                                            su,
                                            SugTarget::Main,
                                            text_at(&preword, 0),
                                            i32::from(stack[d].splitfidx) - repextra,
                                            newscore,
                                            0,
                                            false,
                                            lp.lp_sallang,
                                            false,
                                        );
                                    }
                                    break 'again;
                                }
                            } else {
                                // There was a compound word before this word. If this word
                                // does not support compounding then give up (splitting is
                                // tried for the word without compound flag).
                                let split_off = usize::from(stack[d].splitoff);
                                let wlen =
                                    i32::from(stack[d].twordlen) - i32::from(stack[d].splitoff);
                                if (flags as u32 >> 24) == 0 || wlen < slang.sl_compminlen {
                                    break 'again;
                                }
                                // For multi-byte chars check character length against
                                // COMPOUNDMIN.
                                if slang.sl_compminlen > 0
                                    && mb_charlen(text_at(&tword, split_off)) < slang.sl_compminlen
                                {
                                    break 'again;
                                }

                                let clen = usize::from(stack[d].complen);
                                compflags[clen] = (flags as u32 >> 24) as u8;
                                compflags[clen + 1] = 0;
                                let pre_off = usize::from(stack[d].prewordlen);
                                let wlen_u = wlen as usize;
                                preword[pre_off..pre_off + wlen_u]
                                    .copy_from_slice(&tword[split_off..split_off + wlen_u]);
                                preword[pre_off + wlen_u] = 0;

                                // Verify CHECKCOMPOUNDPATTERN rules.
                                let preword_bytes = text_at(&preword, 0);
                                if dictionary::matches_compound_pattern(
                                    preword_bytes,
                                    pre_off,
                                    &slang.sl_comppat,
                                ) {
                                    compound_ok = false;
                                }

                                if compound_ok {
                                    let lw = last_word(preword_bytes);
                                    if fword_ends
                                        && !dictionary::can_compound(
                                            slang,
                                            lw,
                                            text_at(&compflags, usize::from(stack[d].compsplit)),
                                        )
                                    {
                                        // Compound is not allowed. But it may still be
                                        // possible if we add another (short) word.
                                        compound_ok = false;
                                    }
                                }

                                // Get offset of last char of previous word.
                                prev_char = Some(previous_start(&preword, pre_off));
                            }
                        }

                        // Form the word with proper case in preword.
                        // If there is a word from a previous split, append.
                        // For the soundfold tree don't change the case, simply append.
                        let split_off = usize::from(stack[d].splitoff);
                        let pre_off = usize::from(stack[d].prewordlen);
                        if soundfold {
                            let src = text_at(&tword, split_off);
                            preword[pre_off..pre_off + src.len()].copy_from_slice(src);
                            preword[pre_off + src.len()] = 0;
                        } else if flags & WF_KEEPCAP != 0 {
                            // Must find the word in the keep-case tree.
                            suggest_sound::find_keepcap_word(
                                slang,
                                text_at(&tword, split_off),
                                &mut preword[pre_off..],
                            );
                        } else {
                            // Include badflags: If the badword is onecap or allcap use that
                            // for the goodword too. But if the badword is allcap and it's
                            // only one char long use onecap.
                            let mut c = su.badflags;
                            if c & WF_ALLCAP != 0
                                && !su.badline.is_empty()
                                && su.badlen == utfc_ptr2len(su.badline_bytes()) as i32
                            {
                                c = WF_ONECAP;
                            }
                            c |= flags;

                            // When appending a compound word after a word character don't
                            // use Onecap.
                            if let Some(prev) = prev_char
                                && iswordp_nmw(text_at(&preword, prev))
                            {
                                c &= !WF_ONECAP;
                            }
                            characters::make_case_slice(
                                text_at(&tword, split_off),
                                &mut preword[pre_off..pre_off + MAXWLEN],
                                c,
                            );
                        }

                        if !soundfold {
                            // Don't use a banned word. It may appear again as a good word,
                            // thus remember it.
                            if flags & WF_BANNED != 0 {
                                su.add_banned_bytes(text_at(&preword, pre_off));
                                break 'again;
                            }
                            if (stack[d].complen == stack[d].compsplit
                                && su.is_banned_bytes(text_at(&preword, pre_off)))
                                || su.is_banned_bytes(text_at(&preword, 0))
                            {
                                if slang.sl_compprog.is_none() {
                                    break 'again;
                                }
                                // the word so far was banned but we may try compounding
                                goodword_ends = false;
                            }
                        }

                        let mut newscore = 0;
                        if !soundfold {
                            // soundfold words don't have flags
                            if flags & WF_REGION != 0
                                && ((flags as u32 >> 16) & lp.lp_region as u32) == 0
                            {
                                newscore += SCORE_REGION;
                            }
                            if flags & WF_RARE != 0 {
                                newscore += SCORE_RARE;
                            }

                            if !characters::valid_case(
                                su.badflags,
                                characters::caps_slice(text_at(&preword, pre_off)),
                            ) {
                                newscore += SCORE_ICASE;
                            }
                        }

                        // TODO(vim): how about splitting in the soundfold tree?
                        if fword_ends
                            && goodword_ends
                            && stack[d].fidx >= stack[d].fidxtry
                            && compound_ok
                        {
                            // The badword also ends: add suggestions.
                            if soundfold {
                                // For soundfolded words we need to find the original words,
                                // the edit distance and then add them.
                                suggest_sound::add_sound_suggest(
                                    su,
                                    text_at(&preword, 0),
                                    stack[d].score,
                                    lp,
                                );
                            } else if stack[d].fidx > 0 {
                                // Give a penalty when changing non-word char to word char,
                                // e.g., "thes," -> "these".
                                let prev_f = previous_start(fword, usize::from(stack[d].fidx));
                                if !iswordp(text_at(fword, prev_f)) && preword[0] != 0 {
                                    let pre_len = text_at(&preword, 0).len();
                                    let prev_p = previous_start(&preword, pre_len);
                                    if iswordp(text_at(&preword, prev_p)) {
                                        newscore += SCORE_NONWORD;
                                    }
                                }

                                // Give a bonus to words seen before.
                                let score = suggest_score::wordcount_adj(
                                    slang,
                                    stack[d].score + newscore,
                                    text_at(&preword, pre_off),
                                    stack[d].prewordlen > 0,
                                );

                                // Add the suggestion if the score isn't too bad.
                                if score <= su.maxscore {
                                    suggest_list::add(
                                        su,
                                        SugTarget::Main,
                                        text_at(&preword, 0),
                                        i32::from(stack[d].fidx) - repextra,
                                        score,
                                        0,
                                        false,
                                        lp.lp_sallang,
                                        false,
                                    );

                                    if su.badflags & WF_MIXCAP != 0 {
                                        // We really don't know if the word should be upper
                                        // or lower case, add both.
                                        let c = characters::caps_slice(text_at(&preword, 0));
                                        if c == 0 || c == WF_ALLCAP {
                                            characters::make_case_slice(
                                                text_at(&tword, split_off),
                                                &mut preword[pre_off..pre_off + MAXWLEN],
                                                if c == 0 { WF_ALLCAP } else { 0 },
                                            );

                                            suggest_list::add(
                                                su,
                                                SugTarget::Main,
                                                text_at(&preword, 0),
                                                i32::from(stack[d].fidx) - repextra,
                                                score + SCORE_ICASE,
                                                0,
                                                false,
                                                lp.lp_sallang,
                                                false,
                                            );
                                        }
                                    }
                                }
                            }
                        }

                        // Try word split and/or compounding.
                        if (stack[d].fidx >= stack[d].fidxtry || fword_ends)
                            // Don't split in the middle of a character
                            && stack[d].tcharlen == 0
                        {
                            // If past the end of the bad word don't try a split. Otherwise
                            // try changing the next word. E.g., find suggestions for "the
                            // the" where the second "the" is different. It's done like a
                            // split.
                            // TODO(vim): word split for soundfold words
                            let try_split =
                                i32::from(stack[d].fidx) - repextra < su.badlen && !soundfold;

                            // Get here in several situations:
                            // 1. The word in the tree ends:
                            //    If the word allows compounding try that. Otherwise try a
                            //    split by inserting a space. For both check that a valid
                            //    words starts at fword[sp->ts_fidx].
                            //    For NOBREAK do like compounding to be able to check if the
                            //    next word is valid.
                            // 2. The badword does end, but it was due to a change (e.g., a
                            //    swap). No need to split, but do check that the following
                            //    word is valid.
                            // 3. The badword and the word in the tree end. It may still be
                            //    possible to compound another (short) word.
                            let mut try_compound = false;
                            let wlen = i32::from(stack[d].twordlen) - i32::from(stack[d].splitoff);
                            if !soundfold
                                && !slang.sl_nocompoundsugs
                                && slang.sl_compprog.is_some()
                                && (flags as u32 >> 24) != 0
                                && wlen >= slang.sl_compminlen
                                && (slang.sl_compminlen == 0
                                    || mb_charlen(text_at(&tword, split_off))
                                        >= slang.sl_compminlen)
                                && (slang.sl_compsylmax < MAXWLEN as i32
                                    || i32::from(stack[d].complen) + 1
                                        - i32::from(stack[d].compsplit)
                                        < slang.sl_compmax)
                                && suggest_score::can_be_compound(
                                    &stack[d],
                                    slang,
                                    &mut compflags,
                                    (flags as u32 >> 24) as i32,
                                )
                            {
                                try_compound = true;
                                let clen = usize::from(stack[d].complen);
                                compflags[clen] = (flags as u32 >> 24) as u8;
                                compflags[clen + 1] = 0;
                            }

                            // For NOBREAK we never try splitting, it won't make any word
                            // valid.
                            if slang.sl_nobreak && !slang.sl_nocompoundsugs {
                                try_compound = true;
                            } else if !fword_ends
                                && try_compound
                                && stack[d].flags & TSF_DIDSPLIT == 0
                            {
                                // If we could add a compound word, and it's also possible to
                                // split at this point, do the split first and set
                                // TSF_DIDSPLIT to avoid doing it again.
                                try_compound = false;
                                stack[d].flags |= TSF_DIDSPLIT;
                                stack[d].curi = stack[d].curi.wrapping_sub(1); // do the same NUL again
                                compflags[usize::from(stack[d].complen)] = 0;
                            } else {
                                stack[d].flags &= !TSF_DIDSPLIT;
                            }

                            if try_split || try_compound {
                                if !try_compound && (!fword_ends || !goodword_ends) {
                                    // If we're going to split need to check that the words
                                    // so far are valid for compounding. If there is only one
                                    // word it must not have the NEEDCOMPOUND flag.
                                    if stack[d].complen == stack[d].compsplit
                                        && flags & WF_NEEDCOMP != 0
                                    {
                                        break 'again;
                                    }
                                    let lw = last_word(text_at(&preword, 0));
                                    if stack[d].complen > stack[d].compsplit
                                        && !dictionary::can_compound(
                                            slang,
                                            lw,
                                            text_at(&compflags, usize::from(stack[d].compsplit)),
                                        )
                                    {
                                        break 'again;
                                    }

                                    if slang.sl_nosplitsugs {
                                        newscore += SCORE_SPLIT_NO;
                                    } else {
                                        newscore += SCORE_SPLIT;
                                    }

                                    // Give a bonus to words seen before.
                                    newscore = suggest_score::wordcount_adj(
                                        slang,
                                        newscore,
                                        text_at(&preword, pre_off),
                                        true,
                                    );
                                }

                                if try_deeper!(newscore) {
                                    go_deeper!(newscore);
                                    // Save things to be restored at STATE_SPLITUNDO.
                                    stack[d].save_badflags = su.badflags as u8;
                                    record_state(stack[d].state);
                                    stack[d].state = STATE_SPLITUNDO;

                                    depth += 1;
                                    d = depth as usize;

                                    // Append a space to preword when splitting.
                                    if !try_compound && !fword_ends {
                                        let end = text_at(&preword, 0).len();
                                        preword[end] = b' ';
                                        preword[end + 1] = 0;
                                    }
                                    stack[d].prewordlen = text_at(&preword, 0).len() as u8;
                                    stack[d].splitoff = stack[d].twordlen;
                                    stack[d].splitfidx = stack[d].fidx;

                                    // If the badword has a non-word character at this
                                    // position skip it. That means replacing the non-word
                                    // character with a space. Always skip a character when
                                    // the word ends. But only when the good word can end.
                                    let fcur_idx = usize::from(stack[d].fidx);
                                    if ((!try_compound && !iswordp_nmw(text_at(fword, fcur_idx)))
                                        || fword_ends)
                                        && fword[fcur_idx] != 0
                                        && goodword_ends
                                    {
                                        let l = utfc_ptr2len(text_at(fword, fcur_idx));
                                        if fword_ends {
                                            // Copy the skipped character to preword.
                                            let dst = usize::from(stack[d].prewordlen);
                                            preword[dst..dst + l]
                                                .copy_from_slice(&fword[fcur_idx..fcur_idx + l]);
                                            stack[d].prewordlen = (dst + l) as u8;
                                            preword[dst + l] = 0;
                                        } else {
                                            stack[d].score -= SCORE_SPLIT - SCORE_SUBST;
                                        }
                                        stack[d].fidx = (fcur_idx + l) as u8;
                                    }

                                    // When compounding include compound flag in compflags[]
                                    // (already set above). When splitting we may start
                                    // compounding over again.
                                    if try_compound {
                                        stack[d].complen = stack[d].complen.wrapping_add(1);
                                    } else {
                                        stack[d].compsplit = stack[d].complen;
                                    }
                                    stack[d].prefixdepth = PFD_NOPREFIX;

                                    // set su->su_badflags to the caps type at this position
                                    let badline = su.badline_bytes();
                                    let n_u = characters::nofold_length_bytes(
                                        &fword[..usize::from(stack[d].fidx)],
                                        badline,
                                        arabic,
                                    )
                                    .min(badline.len());
                                    su.badflags = suggest_score::badword_captype(
                                        &badline[n_u..],
                                        (su.badlen.max(0) as usize).saturating_sub(n_u),
                                    );

                                    // Restart at top of the tree.
                                    stack[d].arridx = 0;

                                    // If there are postponed prefixes, try these too.
                                    if let Some((pb, pi)) = ptrie {
                                        byts = pb;
                                        idxs = pi;
                                        stack[d].prefixdepth = PFD_PREFIXTREE;
                                        record_state(stack[d].state);
                                        stack[d].state = STATE_NOPREFIX;
                                    }
                                }
                            }
                        }
                    }

                    STATE_SPLITUNDO => {
                        // Undo the changes done for word split or compound word.
                        su.badflags = i32::from(stack[d].save_badflags);

                        // Continue looking for NUL bytes.
                        record_state(stack[d].state);
                        stack[d].state = STATE_START;

                        // In case we went into the prefix tree.
                        byts = fbyts;
                        idxs = fidxs;
                    }

                    STATE_ENDNUL => {
                        // Past the NUL bytes in the node.
                        su.badflags = i32::from(stack[d].save_badflags);
                        if fword[usize::from(stack[d].fidx)] == 0 && stack[d].tcharlen == 0 {
                            // The badword ends, can't use STATE_PLAIN.
                            record_state(stack[d].state);
                            stack[d].state = STATE_DEL;
                            break 'again;
                        }
                        record_state(stack[d].state);
                        stack[d].state = STATE_PLAIN;
                        state = STATE_PLAIN;
                        continue 'again;
                    }

                    STATE_PLAIN => {
                        // Go over all possible bytes at this node, add each to tword[] and
                        // use child node. "ts_curi" is the index.
                        let mut arridx = stack[d].arridx;
                        if i32::from(stack[d].curi) > at(byts, arridx) {
                            // Done all bytes at this node, do next state. When still at
                            // already changed bytes skip the other tricks.
                            record_state(stack[d].state);
                            stack[d].state = if stack[d].fidx >= stack[d].fidxtry {
                                STATE_DEL
                            } else {
                                STATE_FINAL
                            };
                        } else {
                            arridx += i32::from(stack[d].curi);
                            stack[d].curi = stack[d].curi.wrapping_add(1);
                            let c = at(byts, arridx);

                            // Normal byte, go one level deeper. If it's not equal to the
                            // byte in the bad word adjust the score. But don't even try
                            // when the byte was already changed. And don't try when we just
                            // deleted this byte, accepting it is always cheaper than delete
                            // + substitute.
                            let newscore = if c == i32::from(fword[usize::from(stack[d].fidx)])
                                || (stack[d].tcharlen > 0 && stack[d].isdiff != DIFF_NONE)
                            {
                                0
                            } else {
                                SCORE_SUBST
                            };
                            if (newscore == 0
                                || (stack[d].fidx >= stack[d].fidxtry
                                    && (stack[d].flags & TSF_DIDDEL == 0
                                        || c != i32::from(fword[usize::from(stack[d].delidx)]))))
                                && try_deeper!(newscore)
                            {
                                go_deeper!(newscore);
                                depth += 1;
                                d = depth as usize;
                                if fword[usize::from(stack[d].fidx)] != 0 {
                                    stack[d].fidx = stack[d].fidx.wrapping_add(1);
                                }
                                tword[usize::from(stack[d].twordlen)] = c as u8;
                                stack[d].twordlen = stack[d].twordlen.wrapping_add(1);
                                stack[d].arridx = index_at(idxs, arridx as usize);
                                if newscore == SCORE_SUBST {
                                    stack[d].isdiff = DIFF_YES;
                                }
                                // Multi-byte characters are a bit complicated to handle:
                                // They differ when any of the bytes differ and then their
                                // length may also differ.
                                if stack[d].tcharlen == 0 {
                                    // First byte.
                                    stack[d].tcharidx = 0;
                                    stack[d].tcharlen = byte2len(c);
                                    stack[d].fcharstart = stack[d].fidx.wrapping_sub(1);
                                    stack[d].isdiff =
                                        if newscore != 0 { DIFF_YES } else { DIFF_NONE };
                                } else if stack[d].isdiff == DIFF_INSERT && stack[d].fidx > 0 {
                                    // When inserting trail bytes don't advance in the bad
                                    // word.
                                    stack[d].fidx -= 1;
                                }
                                stack[d].tcharidx = stack[d].tcharidx.wrapping_add(1);
                                if stack[d].tcharidx == stack[d].tcharlen {
                                    // Start of the character that was just completed.
                                    let tchar_idx = usize::from(stack[d].twordlen)
                                        - usize::from(stack[d].tcharlen);
                                    let tchar_slice =
                                        &tword[tchar_idx..usize::from(stack[d].twordlen)];
                                    // Last byte of character.
                                    if stack[d].isdiff == DIFF_YES {
                                        // Correct ts_fidx for the byte length of the
                                        // character (we didn't check that before).
                                        let fchar_idx = usize::from(stack[d].fcharstart);
                                        let fchar_slice = text_at(fword, fchar_idx);
                                        stack[d].fidx =
                                            (fchar_idx + utfc_ptr2len(fchar_slice)) as u8;

                                        // For changing a composing character adjust the
                                        // score from SCORE_SUBST to SCORE_SUBCOMP.
                                        if iscomposing(ptr2char(tchar_slice))
                                            && iscomposing(ptr2char(fchar_slice))
                                        {
                                            stack[d].score -= SCORE_SUBST - SCORE_SUBCOMP;
                                        } else if !soundfold
                                            && slang.sl_has_map
                                            && suggest_score::similar_chars(
                                                slang,
                                                ptr2char(tchar_slice),
                                                ptr2char(fchar_slice),
                                            )
                                        {
                                            // For a similar character adjust score from
                                            // SCORE_SUBST to SCORE_SIMILAR.
                                            stack[d].score -= SCORE_SUBST - SCORE_SIMILAR;
                                        }
                                    } else if stack[d].isdiff == DIFF_INSERT
                                        && stack[d].twordlen > stack[d].tcharlen
                                    {
                                        let c = ptr2char(tchar_slice);
                                        if iscomposing(c) {
                                            // Inserting a composing char doesn't count that
                                            // much.
                                            stack[d].score -= SCORE_INS - SCORE_INSCOMP;
                                        } else {
                                            let prev = previous_start(&tword, tchar_idx);
                                            if c == ptr2char(&tword[prev..tchar_idx]) {
                                                // If the previous character was the same, thus
                                                // doubling a character, give a bonus to the
                                                // score. Also for the soundfold tree (might seem
                                                // illogical but does give better scores).
                                                stack[d].score -= SCORE_INS - SCORE_INSDUP;
                                            }
                                        }
                                    }

                                    // Starting a new char, reset the length.
                                    stack[d].tcharlen = 0;
                                }
                            }
                        }
                    }

                    STATE_DEL => {
                        // When past the first byte of a multi-byte char don't try
                        // delete/insert/swap a character.
                        if stack[d].tcharlen > 0 {
                            record_state(stack[d].state);
                            stack[d].state = STATE_FINAL;
                            break 'again;
                        }
                        // Try skipping one character in the bad word (delete it).
                        record_state(stack[d].state);
                        stack[d].state = STATE_INS_PREP;
                        stack[d].curi = 1;
                        let fcur_idx = usize::from(stack[d].fidx);
                        let fcur_byte = fword[fcur_idx];
                        let newscore = if soundfold && stack[d].fidx == 0 && fcur_byte == b'*' {
                            // Deleting a vowel at the start of a word counts less, see
                            // soundalike_score().
                            2 * SCORE_DEL / 3
                        } else {
                            SCORE_DEL
                        };
                        if fcur_byte != 0 && try_deeper!(newscore) {
                            go_deeper!(newscore);
                            depth += 1;
                            let next = depth as usize;

                            // Remember what character we deleted, so that we can avoid
                            // inserting it again.
                            stack[next].flags |= TSF_DIDDEL;
                            stack[next].delidx = stack[d].fidx;

                            // Advance over the character in fword[]. Give a bonus to the
                            // score if the same character is following "nn" -> "n". It's a
                            // bit illogical for soundfold tree but it does give better
                            // results.
                            let fcur_slice = text_at(fword, fcur_idx);
                            let c = ptr2char(fcur_slice);
                            stack[next].fidx =
                                (usize::from(stack[next].fidx) + utfc_ptr2len(fcur_slice)) as u8;
                            if iscomposing(c) {
                                stack[next].score -= SCORE_DEL - SCORE_DELCOMP;
                            } else if c == ptr2char(text_at(fword, usize::from(stack[next].fidx))) {
                                stack[next].score -= SCORE_DEL - SCORE_DELDUP;
                            }

                            break 'again;
                        }
                        state = STATE_INS_PREP;
                        continue 'again;
                    }

                    STATE_INS_PREP => {
                        if stack[d].flags & TSF_DIDDEL != 0 {
                            // If we just deleted a byte then inserting won't make sense, a
                            // substitute is always cheaper.
                            record_state(stack[d].state);
                            stack[d].state = STATE_SWAP;
                            break 'again;
                        }

                        // skip over NUL bytes
                        let n = stack[d].arridx;
                        loop {
                            if i32::from(stack[d].curi) > at(byts, n) {
                                // Only NUL bytes at this node, go to next state.
                                record_state(stack[d].state);
                                stack[d].state = STATE_SWAP;
                                break;
                            }
                            if at(byts, n + i32::from(stack[d].curi)) != 0 {
                                // Found a byte to insert.
                                record_state(stack[d].state);
                                stack[d].state = STATE_INS;
                                break;
                            }
                            stack[d].curi = stack[d].curi.wrapping_add(1);
                        }
                    }

                    STATE_INS => {
                        // Insert one byte. Repeat this for each possible byte at this node.
                        let mut n = stack[d].arridx;
                        if i32::from(stack[d].curi) > at(byts, n) {
                            // Done all bytes at this node, go to next state.
                            record_state(stack[d].state);
                            stack[d].state = STATE_SWAP;
                            break 'again;
                        }

                        // Do one more byte at this node, but:
                        // - Skip NUL bytes.
                        // - Skip the byte if it's equal to the byte in the word, accepting
                        //   that byte is always better.
                        n += i32::from(stack[d].curi);
                        stack[d].curi = stack[d].curi.wrapping_add(1);

                        // break out, if we would be accessing byts buffer out of bounds
                        if ptr::eq(byts.as_ptr(), slang.sl_ftrie.byts_ptr())
                            && n >= slang.sl_ftrie.len()
                        {
                            reovim_base::editor_globals::set_got_int(true);
                            break 'again;
                        }
                        let c = at(byts, n);
                        let newscore =
                            if soundfold && stack[d].twordlen == 0 && c == i32::from(b'*') {
                                // Inserting a vowel at the start of a word counts less, see
                                // soundalike_score().
                                2 * SCORE_INS / 3
                            } else {
                                SCORE_INS
                            };
                        if c != i32::from(fword[usize::from(stack[d].fidx)])
                            && try_deeper!(newscore)
                        {
                            go_deeper!(newscore);
                            depth += 1;
                            d = depth as usize;
                            tword[usize::from(stack[d].twordlen)] = c as u8;
                            stack[d].twordlen = stack[d].twordlen.wrapping_add(1);
                            stack[d].arridx = index_at(idxs, n as usize);
                            let fl = byte2len(c);
                            if fl > 1 {
                                // There are following bytes for the same character. We must
                                // find all bytes before trying delete/insert/swap/etc.
                                stack[d].tcharlen = fl;
                                stack[d].tcharidx = 1;
                                stack[d].isdiff = DIFF_INSERT;
                            }
                            // If the previous character was the same, thus doubling a
                            // character, give a bonus to the score. Also for soundfold
                            // words (illogical but does give a better score).
                            if fl == 1
                                && stack[d].twordlen >= 2
                                && i32::from(tword[usize::from(stack[d].twordlen) - 2]) == c
                            {
                                stack[d].score -= SCORE_INS - SCORE_INSDUP;
                            }
                        }
                    }

                    STATE_SWAP => {
                        // Swap two bytes in the bad word: "12" -> "21".
                        // We change "fword" here, it's changed back afterwards at
                        // STATE_UNSWAP.
                        let p = usize::from(stack[d].fidx);
                        if fword[p] == 0 {
                            // End of word, can't swap or replace.
                            record_state(stack[d].state);
                            stack[d].state = STATE_FINAL;
                            break 'again;
                        }

                        // Don't swap if the first character is not a word character.
                        // SWAP3 etc. also don't make sense then.
                        if !soundfold && !iswordp(text_at(fword, p)) {
                            record_state(stack[d].state);
                            stack[d].state = STATE_REP_INI;
                            break 'again;
                        }

                        let n = utf_ptr2len(text_at(fword, p));
                        let c = ptr2char(text_at(fword, p));
                        let pn = p + n;
                        let c2 = if fword[pn] == 0 {
                            0
                        } else if !soundfold && !iswordp(text_at(fword, pn)) {
                            c // don't swap non-word char
                        } else {
                            ptr2char(text_at(fword, pn))
                        };

                        // When the second character is NUL we can't swap.
                        if c2 == 0 {
                            record_state(stack[d].state);
                            stack[d].state = STATE_REP_INI;
                            break 'again;
                        }

                        // When characters are identical, swap won't do anything.
                        // Also get here if the second char is not a word character.
                        if c == c2 {
                            record_state(stack[d].state);
                            stack[d].state = STATE_SWAP3;
                            break 'again;
                        }
                        if try_deeper!(SCORE_SWAP) {
                            go_deeper!(SCORE_SWAP);
                            record_state(stack[d].state);
                            stack[d].state = STATE_UNSWAP;
                            depth += 1;
                            let fl = text_unicode::reovim_text_charlen(c2) as usize;
                            fword.copy_within(pn..pn + fl, p);
                            unicode::char2bytes_slice(c, &mut fword[p + fl..]);
                            stack[depth as usize].fidxtry = (p + n + fl) as u8;
                        } else {
                            // If this swap doesn't work then SWAP3 won't either.
                            record_state(stack[d].state);
                            stack[d].state = STATE_REP_INI;
                        }
                    }

                    STATE_UNSWAP => {
                        // Undo the STATE_SWAP swap: "21" -> "12".
                        let p = usize::from(stack[d].fidx);
                        let n = utfc_ptr2len(text_at(fword, p));
                        let pn = p + n;
                        let c = ptr2char(text_at(fword, pn));
                        let pn_len = utfc_ptr2len(text_at(fword, pn));
                        fword.copy_within(p..p + n, p + pn_len);
                        unicode::char2bytes_slice(c, &mut fword[p..]);

                        state = STATE_SWAP3;
                        continue 'again;
                    }

                    STATE_SWAP3 => {
                        // Swap two bytes, skipping one: "123" -> "321". We change "fword"
                        // here, it's changed back afterwards at STATE_UNSWAP3.
                        let p = usize::from(stack[d].fidx);
                        let n = utf_ptr2len(text_at(fword, p));
                        let c = ptr2char(text_at(fword, p));
                        let fl = utf_ptr2len(text_at(fword, p + n));
                        let c2 = ptr2char(text_at(fword, p + n));
                        let p3 = p + n + fl;
                        let c3 = if !soundfold && !iswordp(text_at(fword, p3)) {
                            c // don't swap non-word char
                        } else {
                            ptr2char(text_at(fword, p3))
                        };

                        // When characters are identical: "121" then SWAP3 result is
                        // identical, ROT3L result is same as SWAP: "211", ROT3L result is
                        // same as SWAP on next char: "112". Thus skip all swapping.
                        // Also skip when c3 is NUL.
                        // Also get here when the third character is not a word character.
                        // Second character may any char: "a.b" -> "b.a"
                        if c == c3 || c3 == 0 {
                            record_state(stack[d].state);
                            stack[d].state = STATE_REP_INI;
                            break 'again;
                        }
                        if try_deeper!(SCORE_SWAP3) {
                            go_deeper!(SCORE_SWAP3);
                            record_state(stack[d].state);
                            stack[d].state = STATE_UNSWAP3;
                            depth += 1;
                            let tl = text_unicode::reovim_text_charlen(c3) as usize;
                            fword.copy_within(p3..p3 + tl, p);
                            unicode::char2bytes_slice(c2, &mut fword[p + tl..]);
                            unicode::char2bytes_slice(c, &mut fword[p + fl + tl..]);
                            stack[depth as usize].fidxtry = (p + n + fl + tl) as u8;
                        } else {
                            record_state(stack[d].state);
                            stack[d].state = STATE_REP_INI;
                        }
                    }

                    STATE_UNSWAP3 => {
                        // Undo STATE_SWAP3: "321" -> "123"
                        let p = usize::from(stack[d].fidx);
                        let mut n = utfc_ptr2len(text_at(fword, p));
                        let c2 = ptr2char(text_at(fword, p + n));
                        let mut fl = utfc_ptr2len(text_at(fword, p + n));
                        let mut c = ptr2char(text_at(fword, p + n + fl));
                        let tl = utfc_ptr2len(text_at(fword, p + n + fl));
                        fword.copy_within(p..p + n, p + fl + tl);
                        unicode::char2bytes_slice(c, &mut fword[p..]);
                        unicode::char2bytes_slice(c2, &mut fword[p + tl..]);

                        if !soundfold && !iswordp(text_at(fword, p + tl)) {
                            // Middle char is not a word char, skip the rotate. First and
                            // third char were already checked at swap and swap3.
                            record_state(stack[d].state);
                            stack[d].state = STATE_REP_INI;
                            break 'again;
                        }

                        // Rotate three characters left: "123" -> "231". We change "fword"
                        // here, it's changed back afterwards at STATE_UNROT3L.
                        if try_deeper!(SCORE_SWAP3) {
                            go_deeper!(SCORE_SWAP3);
                            record_state(stack[d].state);
                            stack[d].state = STATE_UNROT3L;
                            depth += 1;
                            n = utf_ptr2len(text_at(fword, p));
                            c = ptr2char(text_at(fword, p));
                            fl = utf_ptr2len(text_at(fword, p + n));
                            fl += utf_ptr2len(text_at(fword, p + n + fl));
                            fword.copy_within(p + n..p + n + fl, p);
                            unicode::char2bytes_slice(c, &mut fword[p + fl..]);
                            stack[depth as usize].fidxtry = (p + n + fl) as u8;
                        } else {
                            record_state(stack[d].state);
                            stack[d].state = STATE_REP_INI;
                        }
                    }

                    STATE_UNROT3L => {
                        // Undo ROT3L: "231" -> "123"
                        let p = usize::from(stack[d].fidx);
                        let mut n = utfc_ptr2len(text_at(fword, p));
                        n += utfc_ptr2len(text_at(fword, p + n));
                        let mut c = ptr2char(text_at(fword, p + n));
                        let mut tl = utfc_ptr2len(text_at(fword, p + n));
                        fword.copy_within(p..p + n, p + tl);
                        unicode::char2bytes_slice(c, &mut fword[p..]);

                        // Rotate three bytes right: "123" -> "312". We change "fword" here,
                        // it's changed back afterwards at STATE_UNROT3R.
                        if try_deeper!(SCORE_SWAP3) {
                            go_deeper!(SCORE_SWAP3);
                            record_state(stack[d].state);
                            stack[d].state = STATE_UNROT3R;
                            depth += 1;
                            n = utf_ptr2len(text_at(fword, p));
                            n += utf_ptr2len(text_at(fword, p + n));
                            c = ptr2char(text_at(fword, p + n));
                            tl = utf_ptr2len(text_at(fword, p + n));
                            fword.copy_within(p..p + n, p + tl);
                            unicode::char2bytes_slice(c, &mut fword[p..]);
                            stack[depth as usize].fidxtry = (p + n + tl) as u8;
                        } else {
                            record_state(stack[d].state);
                            stack[d].state = STATE_REP_INI;
                        }
                    }

                    STATE_UNROT3R => {
                        // Undo ROT3R: "312" -> "123"
                        let p = usize::from(stack[d].fidx);
                        let c = ptr2char(text_at(fword, p));
                        let tl = utfc_ptr2len(text_at(fword, p));
                        let mut n = utfc_ptr2len(text_at(fword, p + tl));
                        n += utfc_ptr2len(text_at(fword, p + tl + n));
                        fword.copy_within(p + tl..p + tl + n, p);
                        unicode::char2bytes_slice(c, &mut fword[p + n..]);

                        state = STATE_REP_INI;
                        continue 'again;
                    }

                    STATE_REP_INI => {
                        // Check if matching with REP items from the .aff file would work.
                        // Quickly skip if:
                        // - there are no REP items and we are not in the soundfold trie
                        // - the score is going to be too high anyway
                        // - already applied a REP item or swapped here
                        if (replang.is_none() && !soundfold)
                            || stack[d].score + SCORE_REP >= su.maxscore
                            || stack[d].fidx < stack[d].fidxtry
                        {
                            record_state(stack[d].state);
                            stack[d].state = STATE_FINAL;
                            break 'again;
                        }

                        // Use the first byte to quickly find the first entry that may
                        // match. If the index is -1 there is none.
                        let first = usize::from(fword[usize::from(stack[d].fidx)]);
                        stack[d].curi = if soundfold {
                            slang.sl_repsal_first[first]
                        } else {
                            replang.expect("checked above").sl_rep_first[first]
                        };

                        if stack[d].curi < 0 {
                            record_state(stack[d].state);
                            stack[d].state = STATE_FINAL;
                            break 'again;
                        }

                        record_state(stack[d].state);
                        stack[d].state = STATE_REP;
                        state = STATE_REP;
                        continue 'again;
                    }

                    STATE_REP => {
                        // Try matching with REP items from the .aff file. For each match
                        // replace the characters and check if the resulting word is valid.
                        let p = usize::from(stack[d].fidx);

                        let reps = if soundfold {
                            slang.sl_repsal.as_slice()
                        } else {
                            replang.map_or(&[][..], |r| r.sl_rep.as_slice())
                        };
                        let rep_len = reps.len() as i32;
                        while i32::from(stack[d].curi) < rep_len {
                            let ftp = &reps[stack[d].curi as usize];
                            stack[d].curi = stack[d].curi.wrapping_add(1);
                            let from_bytes = ftp.from.as_slice();
                            let to_bytes = ftp.to.as_slice();
                            if from_bytes.first().copied().unwrap_or(0) != fword[p] {
                                // past possible matching entries
                                stack[d].curi = rep_len as i16;
                                break;
                            }
                            let p_len = text_at(fword, p).len();
                            let fl = from_bytes.len();
                            let tl = to_bytes.len();
                            if text_at(fword, p).starts_with(from_bytes)
                                && p + p_len - fl + tl < fword.len()
                                && try_deeper!(SCORE_REP)
                            {
                                go_deeper!(SCORE_REP);
                                // Need to undo this afterwards.
                                record_state(stack[d].state);
                                stack[d].state = STATE_REP_UNDO;

                                // Change the "from" to the "to" string.
                                depth += 1;
                                repextra +=
                                    replace_cstr_prefix_in_place(&mut fword[p..], fl, to_bytes);
                                let next = depth as usize;
                                stack[next].fidxtry = (p + tl) as u8;
                                stack[next].tcharlen = 0;
                                break;
                            }
                        }

                        if i32::from(stack[d].curi) >= rep_len && stack[d].state == STATE_REP {
                            // No (more) matches.
                            record_state(stack[d].state);
                            stack[d].state = STATE_FINAL;
                        }
                    }

                    STATE_REP_UNDO => {
                        // Undo a REP replacement and continue with the next one.
                        let reps = if soundfold {
                            slang.sl_repsal.as_slice()
                        } else {
                            replang.map_or(&[][..], |r| r.sl_rep.as_slice())
                        };
                        let ftp = &reps[(stack[d].curi as isize - 1) as usize];
                        let from_bytes = ftp.from.as_slice();
                        let tl = ftp.to.len();
                        let p = usize::from(stack[d].fidx);
                        repextra += replace_cstr_prefix_in_place(&mut fword[p..], tl, from_bytes);
                        record_state(stack[d].state);
                        stack[d].state = STATE_REP;
                    }

                    _ => {
                        // Did all possible states at this level, go up one level.
                        depth -= 1;

                        if depth >= 0 && stack[depth as usize].prefixdepth == PFD_PREFIXTREE {
                            // Continue in or go back to the prefix tree.
                            if let Some((pb, pi)) = ptrie {
                                byts = pb;
                                idxs = pi;
                            }
                        }

                        // Don't check for CTRL-C too often, it takes time.
                        breakcheckcount -= 1;
                        if breakcheckcount == 0 {
                            os_breakcheck();
                            breakcheckcount = 1000;
                            if deadline.is_some_and(|deadline| Instant::now() > deadline) {
                                reovim_base::editor_globals::set_got_int(true);
                            }
                        }
                    }
                }
                break;
            }
        }
    }
}

/// Dispatch the trie walk either plain or with `SUGGEST_PROFILE` instrumentation.
pub(crate) fn walk(
    su: &mut SugInfo,
    lp: &Language,
    fword: &mut [u8; MAXWLEN],
    soundfold: bool,
    profiled: bool,
) {
    if profiled {
        let mut profile = SuggestProfile::new();
        trie_walk(su, lp, fword, soundfold, |state| profile.store(state));
        // Losing optional diagnostic output must not interrupt spelling suggestions.
        let _ = profile.report(if soundfold {
            "soundalike"
        } else {
            "try_change"
        });
    } else {
        trie_walk(su, lp, fword, soundfold, |_| {});
    }
}

struct SuggestProfile {
    current: Instant,
    total: Instant,
    states: [(Duration, u64); STATE_FINAL as usize + 1],
}

impl SuggestProfile {
    fn new() -> Self {
        Self {
            states: [(Duration::ZERO, 0); STATE_FINAL as usize + 1],
            current: Instant::now(),
            total: Instant::now(),
        }
    }

    fn store(&mut self, state: i32) {
        let (time, count) = &mut self.states[state as usize];
        *time += self.current.elapsed();
        *count += 1;
        self.current = Instant::now();
    }

    fn report(&self, name: &str) -> std::io::Result<()> {
        use std::io::{BufWriter, Write};
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open("suggestprof")?;
        let elapsed = self.total.elapsed().as_secs_f64();
        let mut out = BufWriter::new(file);
        writeln!(out, "-----------------------")?;
        writeln!(out, "{name}: {elapsed:10.6}")?;
        for (i, (time, count)) in self.states.iter().enumerate() {
            writeln!(out, "{i}: {:10.6} ({count})", time.as_secs_f64())?;
        }
        out.flush()
    }
}

#[cfg(test)]
mod spell_suggest_walk_safe_tests {
    use super::{last_word_offset, replace_cstr_prefix_in_place, skip_whitespace_len, utf_ptr2len};

    #[test]
    fn utf_ptr2len_clamps_truncated_sequences_at_slice_end() {
        assert_eq!(utf_ptr2len(b""), 0);
        assert_eq!(utf_ptr2len(b"\0abc"), 0);
        assert_eq!(utf_ptr2len(b"a"), 1);
        assert_eq!(utf_ptr2len("ä".as_bytes()), 2);
        // Truncated 2-byte / 3-byte lead sequences cut at NUL must return 1, matching C.
        assert_eq!(utf_ptr2len(&[0xc3]), 1);
        assert_eq!(utf_ptr2len(&[0xe2, 0x82]), 1);
        assert_eq!(utf_ptr2len(&[0xf0, 0x9f, 0x98]), 1);
    }

    #[test]
    fn skip_whitespace_and_last_word_offset_handle_spaces_and_tabs() {
        assert_eq!(skip_whitespace_len(b" \t abc"), 3);
        assert_eq!(skip_whitespace_len(b"abc"), 0);
        assert_eq!(skip_whitespace_len(b""), 0);

        assert_eq!(last_word_offset(b"one two\tthree"), 8);
        assert_eq!(last_word_offset(b"single"), 0);
        assert_eq!(last_word_offset(b"trailing "), 9);
        assert_eq!(last_word_offset(b""), 0);

        // Grow, shrink, and roundtrip undo in a NUL-terminated buffer.
        let mut buf = [0u8; 16];
        buf[..6].copy_from_slice(b"phone\0");
        assert_eq!(replace_cstr_prefix_in_place(&mut buf, 2, b"f"), -1);
        assert_eq!(&buf[..5], b"fone\0");
        assert_eq!(replace_cstr_prefix_in_place(&mut buf, 1, b"ph"), 1);
        assert_eq!(&buf[..6], b"phone\0");
        assert_eq!(replace_cstr_prefix_in_place(&mut buf, 2, b"gh"), 0);
        assert_eq!(&buf[..6], b"ghone\0");
    }
}

#[cfg(test)]
mod deadline_tests {
    use super::*;

    #[test]
    fn only_a_positive_timeout_limits_the_walk() {
        let start = Instant::now();
        assert_eq!(walk_deadline(start, 0), None);
        assert_eq!(walk_deadline(start, -1), None);
        assert_eq!(
            walk_deadline(start, 5000),
            Some(start + Duration::from_secs(5))
        );
    }
}
