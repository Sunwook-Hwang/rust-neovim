//! Word-count indexes and the word-number table used for sound-folded suggestions.
//! All state lives in Native-visible trees and buffers; nothing is cached across calls.
use crate::spell_dictionary as dictionary;
use crate::spell_models::SpellInfo;
use crate::spell_wordtree::{NodeId, WordTreeArena};
use crate::upcalls::{
    reovim_upcall_l3_spell_sugtable_append as reovim_spell_sugtable_append,
    reovim_upcall_l5i_os_fast_breakcheck as fast_breakcheck,
};

const MAXWLEN: usize = 254;
const OK: i32 = 1;
const FAIL: i32 = 0;

/// Where the pass is with the node that starts at an index of the tree.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Visit {
    New,
    Open,
    Counted,
}

/// A node whose children are being counted.
struct Level {
    node: usize,
    /// The next entry of the node, from 1.
    entry: usize,
    words: i32,
}

/// Stores in `idxs[node]` the number of words below each node of the compressed trie `byts`.
/// False when it is no tree a spell file may hold: an entry lies outside of it, a node is below
/// itself, or a word is longer than `MAXWLEN`. `poll_interrupt(check_break)` returns `true` to stop.
///
/// Words share their ends, so a node can have many parents; it is counted once.
pub fn count_words_with_interrupt(
    byts: &[u8],
    idxs: &mut [i32],
    mut poll_interrupt: impl FnMut(bool) -> bool,
) -> bool {
    if byts.is_empty() || idxs.len() < byts.len() {
        return true;
    }
    let mut visits = vec![Visit::New; byts.len()];
    let mut path = Vec::with_capacity(MAXWLEN);
    visits[0] = Visit::Open;
    path.push(Level {
        node: 0,
        entry: 1,
        words: 0,
    });
    while let Some(level) = path.last_mut()
        && !poll_interrupt(false)
    {
        if level.entry > usize::from(byts[level.node]) {
            // Done all bytes at this node, go up one level.
            let Level { node, words, .. } = *level;
            idxs[node] = words;
            visits[node] = Visit::Counted;
            path.pop();
            if let Some(parent) = path.last_mut() {
                parent.words = parent.words.wrapping_add(words);
            }
            let _ = poll_interrupt(true);
            continue;
        }
        let at = level.node + level.entry;
        level.entry += 1;
        match byts.get(at) {
            None => return false,
            Some(0) => {
                // End of word, count it. Skip over any other NUL bytes (same word with
                // different flags).
                level.words = level.words.wrapping_add(1);
                level.entry += byts[at + 1..].iter().take_while(|&&byte| byte == 0).count();
            }
            Some(_) => {
                let Some((child, visit)) = usize::try_from(idxs[at])
                    .ok()
                    .and_then(|child| Some((child, visits.get_mut(child)?)))
                else {
                    return false;
                };
                match visit {
                    Visit::Counted => level.words = level.words.wrapping_add(idxs[child]),
                    Visit::New if path.len() < MAXWLEN => {
                        *visit = Visit::Open;
                        path.push(Level {
                            node: child,
                            entry: 1,
                            words: 0,
                        });
                    }
                    Visit::New | Visit::Open => return false,
                }
            }
        }
    }
    true
}

/// [`count_words_with_interrupt`] that CTRL-C stops.
pub fn count_words(byts: &[u8], idxs: &mut [i32]) -> bool {
    count_words_with_interrupt(byts, idxs, |do_breakcheck| {
        if do_breakcheck {
            fast_breakcheck();
            false
        } else {
            reovim_base::editor_globals::got_int()
        }
    })
}
pub(crate) fn clear_flags(arena: &mut WordTreeArena, node: Option<NodeId>) {
    let mut cur = node;
    while let Some(np) = cur {
        arena.node_mut(np).index = 0;
        let child = arena.node(np).child;
        let sibling = arena.node(np).sibling;
        clear_flags(arena, child);
        cur = sibling;
    }
}

pub fn clear(arena: &mut WordTreeArena, node: Option<NodeId>) {
    let mut cur = node;
    while let Some(np) = cur {
        let (byte, child, sibling) = {
            let n = arena.node_mut(np);
            n.index = 0;
            n.next = None;
            (n.byte, n.child, n.sibling)
        };
        if byte != 0 {
            clear(arena, child);
        }
        cur = sibling;
    }
}
/// Pure Safe Rust encoder for suggestion-table word offsets: writes `nr` as 1..=4 non-NUL bytes
/// into `out` and returns the encoded byte length.
pub fn encode_sug_offset(nr: i32, out: &mut [u8; 4]) -> usize {
    let b1 = nr % 255 + 1;
    let mut rem = nr / 255;
    let b2 = rem % 255 + 1;
    rem /= 255;
    let b3 = rem % 255 + 1;
    let b4 = rem / 255 + 1;
    if b4 > 1 || b3 > 0x1f {
        out[0] = (0xe0 + b4) as u8;
        out[1] = b3 as u8;
        out[2] = b2 as u8;
        out[3] = b1 as u8;
        return 4;
    }
    if b3 > 1 || b2 > 0x3f {
        out[0] = (0xc0 + b3) as u8;
        out[1] = b2 as u8;
        out[2] = b1 as u8;
        return 3;
    }
    if b2 > 1 || b1 > 0x7f {
        out[0] = (0x80 + b2) as u8;
        out[1] = b1 as u8;
        return 2;
    }
    out[0] = b1 as u8;
    1
}
/// Fill the table for one node and its children; returns the next word number or -1.
fn fill(
    arena: &mut WordTreeArena,
    spellbuf: *mut core::ffi::c_void,
    node: Option<NodeId>,
    startwordnr: i32,
    line: &mut Vec<u8>,
) -> i32 {
    let mut wordnr = startwordnr;
    let mut cur = node;
    while let Some(p) = cur {
        if arena.node(p).byte == 0 {
            line.clear();
            let mut prev_nr = 0i32;
            let mut np = Some(p);
            while let Some(nid) = np {
                let n = arena.node(nid);
                if n.byte != 0 {
                    break;
                }
                let mut nr = (i32::from(n.flags) << 16).wrapping_add(i32::from(n.region) & 0xffff);
                // Compute the offset from the previous nr and store the offset in bytes.
                nr = nr.wrapping_sub(prev_nr);
                prev_nr = prev_nr.wrapping_add(nr);
                let mut encoded = [0u8; 4];
                let enc_len = encode_sug_offset(nr, &mut encoded);
                line.extend_from_slice(&encoded[..enc_len]);
                np = n.sibling;
            }
            // add the NUL byte
            line.push(0);
            // SAFETY: `spellbuf` is an open spell suggestion buffer owned by `make_table` on the main thread.
            let append_failed = unsafe {
                reovim_spell_sugtable_append(spellbuf, wordnr, line.as_mut_ptr(), line.len() as i32)
            };
            if append_failed {
                return -1;
            }
            wordnr += 1;
            // Remove extra NUL entries, we no longer need them.
            while let Some(sib) = arena.node(p).sibling {
                if arena.node(sib).byte != 0 {
                    break;
                }
                let next_sib = arena.node(sib).sibling;
                arena.node_mut(p).sibling = next_sib;
            }
            // Clear the flags on the remaining NUL node, so that compression works.
            let n = arena.node_mut(p);
            n.flags = 0;
            n.region = 0;
        } else {
            let child = arena.node(p).child;
            wordnr = fill(arena, spellbuf, child, wordnr, line);
            if wordnr == -1 {
                return -1;
            }
        }
        cur = arena.node(p).sibling;
    }
    wordnr
}
pub fn make_table(spin: &mut SpellInfo) -> i32 {
    // Allocate a buffer, use a growable byte Vec to collect the offsets of one word.
    spin.spellbuf = dictionary::open_buffer();
    let mut line = Vec::with_capacity(100);
    // Go through the whole case-folded tree, soundfold each word and put it in the trie.
    let root_sib = spin.foldroot.and_then(|r| spin.arena.node(r).sibling);
    if fill(&mut spin.arena, spin.spellbuf, root_sib, 0, &mut line) == -1 {
        FAIL
    } else {
        OK
    }
}
