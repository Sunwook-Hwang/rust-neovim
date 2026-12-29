//! Compute inline highlights by diffing newline-delimited grapheme or word tokens.
use super::{
    Block, BlockSpan, Buffers, SLOTS, active_slots,
    engine::diff_texts,
    hunk::{self, Hunk},
    listed_buffers,
};
use crate::storage::memline::{buffer_file, with_buf_text};
use reovim_base::diff_store::Change;
use reovim_base::diff_text::{Token, WORD, is_only_separators, tokenize};

/// Whether `text` starts with a character that `table` ('iskeyword') or Unicode puts in words.
fn is_word(text: &[u8], table: &[u64; 4]) -> bool {
    reovim_base::unicode::mb_class_slice(text, table, reovim_base::utf8proc::unicode_property_bits)
        == 2
}

type Maps = [Vec<Token>; SLOTS];

fn join(blocks: &mut Vec<Block>, idx: usize, slots: impl Iterator<Item = usize>) {
    let next = blocks.remove(idx + 1);
    let block = &mut blocks[idx];
    for i in slots {
        block.count[i] = next.line[i] + next.count[i] - block.line[i];
    }
}

fn refine_chars(blocks: &mut Vec<Block>, map: &[Token], slot: usize) {
    for _ in 0..4 {
        let mut idx = 0usize;
        let (mut deferred, mut merged) = (false, false);
        while idx + 1 < blocks.len() {
            let end = blocks[idx].line[slot] + blocks[idx].count[slot] - 1;
            let start = blocks[idx + 1].line[slot] - 1;
            // Negative when the blocks overlap: the merger moves a block back only in the buffers
            // that have the line, and the first slot can be without it. nvim joins those too.
            let gap = start - end;
            if let (Some(a), Some(b)) = (
                usize::try_from(end).ok().and_then(|i| map.get(i)),
                usize::try_from(start).ok().and_then(|i| map.get(i)),
            ) && a.line == b.line
                && gap <= 3
            {
                let widest = (0..SLOTS)
                    .map(|i| blocks[idx].count[i] + blocks[idx + 1].count[i])
                    .max()
                    .unwrap_or(0);
                if widest >= gap * 4 {
                    join(blocks, idx, 0..SLOTS);
                    merged = true;
                    continue;
                }
                deferred = true;
            }
            idx += 1;
        }
        if !deferred || !merged {
            break;
        }
    }
}

fn changed_bytes(block: &Block, maps: &Maps, buffers: &Buffers) -> i64 {
    active_slots(buffers)
        .map(|i| {
            (0..block.count[i])
                .filter_map(|n| {
                    usize::try_from(block.line[i] + n - 1)
                        .ok()
                        .and_then(|idx| maps[i].get(idx))
                })
                .map(|e| i64::from(e.len))
                .sum::<i64>()
        })
        .sum()
}

fn refine_words(
    blocks: &mut Vec<Block>,
    maps: &Maps,
    buffers: &Buffers,
    slot: usize,
    start_line: i32,
    table: &[u64; 4],
) {
    for _ in 0..4 {
        let mut idx = 0usize;
        while idx + 1 < blocks.len() {
            let end = blocks[idx].line[slot] + blocks[idx].count[slot] - 1;
            let start = blocks[idx + 1].line[slot] - 1;
            let map = &maps[slot];
            let prev_pos = if end == 0 {
                // nvim reads the entry before its table here. With the allocator of macOS that is
                // zeros, with glibc the header of the block, which never leaves a gap to join.
                (!cfg!(target_os = "linux")).then_some((0, 0))
            } else {
                usize::try_from(end - 1)
                    .ok()
                    .and_then(|i| map.get(i))
                    .map(|a| (a.line, a.byte + a.len))
            };
            if end >= 0
                && end < map.len() as i32
                && let (Some((end_line, pos)), Some(b)) = (
                    prev_pos,
                    usize::try_from(start).ok().and_then(|i| map.get(i)),
                )
                && end_line == b.line
            {
                let gap = b.byte - pos;
                if (1..=5).contains(&gap)
                    && let Some(buffer) = listed_buffers(buffers)[slot]
                {
                    let separators = with_buf_text(buffer, start_line + end_line, |line| {
                        is_only_separators(line, pos as usize, gap as usize, |text| {
                            is_word(text, table)
                        })
                    });
                    if separators
                        && changed_bytes(&blocks[idx], maps, buffers)
                            + changed_bytes(&blocks[idx + 1], maps, buffers)
                            >= i64::from(gap) * 2
                    {
                        join(blocks, idx, active_slots(buffers));
                        continue;
                    }
                }
            }
            idx += 1;
        }
    }
}

fn map_change(block: &Block, maps: &Maps) -> Change {
    let mut change = Change {
        start: [0; SLOTS],
        end: [0; SLOTS],
        start_line: [0; SLOTS],
        end_line: [0; SLOTS],
    };
    for (i, map) in maps.iter().enumerate() {
        if block.line[i] <= 0 {
            continue;
        }
        let start = block.line[i] - 1;
        let end = start + block.count[i];
        (change.start[i], change.start_line[i]) = map
            .get(start as usize)
            .map_or((i32::MAX, i32::MAX), |t| (t.byte, t.line));
        (change.end[i], change.end_line[i]) = if start == end {
            (change.start[i], change.start_line[i])
        } else {
            map.get((end - 1) as usize)
                .map_or((i32::MAX, i32::MAX), |t| (t.byte + t.len, t.line))
        };
    }
    change
}

/// Computes the changes inside the lines of `block`; none when the texts cannot be compared.
pub(super) fn diff_find_change_inline_diff(block: &BlockSpan, mut buffers: Buffers) -> Vec<Change> {
    let arabic = crate::value::mbyte::arabic_shaping();
    let flags = reovim_base::diff_state::diff_flags();
    let algorithm = reovim_base::diff_state::diff_algorithm() | 1 << 23;
    let mut maps: Maps = core::array::from_fn(|_| Vec::new());
    let mut original = Vec::new();
    let mut peer = Vec::new();
    let mut base = None;
    let mut table = [0u64; 4];
    let mut blocks: Vec<Block> = Vec::new();
    let mut hunks: Vec<Hunk> = Vec::with_capacity(1000);
    let mut ok = true;
    for (i, map) in maps.iter_mut().enumerate() {
        let Some(buf) = listed_buffers(&buffers)[i] else {
            continue;
        };
        if buffer_file(&buf).is_none() {
            continue;
        }
        if block.count[i] == 0 {
            buffers[i] = None;
            continue;
        }
        let slot = *base.get_or_insert(i);
        if i == slot {
            table = buf.read(reovim_state::typed_refs::buf::CHARTAB);
        }
        let bytes = if i == slot { &mut original } else { &mut peer };
        bytes.clear();
        for off in 0..block.count[i] {
            with_buf_text(buf, block.line[i] + off, |line| {
                tokenize(
                    line,
                    off,
                    flags,
                    arabic,
                    |text| is_word(text, &table),
                    bytes,
                    map,
                );
            });
        }
        if i != slot {
            ok = diff_texts(&original, &peer, algorithm, flags, |hunk| hunks.push(hunk));
            if !ok {
                break;
            }
            // The line merger uses slot zero for the reference token stream.
            hunk::merge_internal(&mut blocks, &buffers, 0, i, &hunks);
            hunks.clear();
        }
    }
    if ok {
        if let Some(slot) = base {
            if flags & WORD != 0 {
                refine_words(&mut blocks, &maps, &buffers, slot, block.line[slot], &table);
            } else {
                refine_chars(&mut blocks, &maps[slot], slot);
            }
        }
        return blocks.iter().map(|cur| map_change(cur, &maps)).collect();
    }
    Vec::new()
}
