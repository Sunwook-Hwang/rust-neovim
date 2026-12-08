//! Compute inline highlights by diffing newline-delimited grapheme or word tokens.
use super::{
    Block, BlockList, Buffers, SLOTS, active_slots,
    compare::{cluster_slice, fold},
    engine::reovim_diff_file_internal,
    hunk::{self, Hunk},
    retired::diff_tabs,
    retired::diff_update_host,
    status::Change,
};
use crate::{
    linematch::File, options::load, storage::memline::reovim_ml_get_buf,
    text_unicode::reovim_text_charlen, unicode::char2bytes_slice, utf8::decode_with_length_slice,
    value::mbyte::retired::reovim_input_unicode_property,
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_base::unicode::mb_class_slice;

const WORD: i32 = 0x10000;
const IWHITE: i32 = 8;
const ALL_SPACE: i32 = 16;
const END_SPACE: i32 = 32;

#[derive(Clone, Copy)]
struct Token {
    byte: i32,
    len: i32,
    line: i32,
}
type Maps = [Vec<Token>; SLOTS];

fn tokenize(
    line: &[u8],
    offset: i32,
    table: &[u64; 4],
    flags: i32,
    arabic: bool,
    bytes: &mut Vec<u8>,
    map: &mut Vec<Token>,
) {
    let mut pos = 0usize;
    let mut in_word = false;
    let mut trailing = None;
    while pos < line.len() {
        let rest = &line[pos..];
        let word = flags & WORD != 0
            && mb_class_slice(rest, table, |c| reovim_input_unicode_property(c)) == 2;
        if in_word && !word {
            bytes.push(b'\n');
        }
        let white = matches!(rest[0], b' ' | b'\t');
        let white_len = || {
            rest.iter()
                .take_while(|&&b| matches!(b, b' ' | b'\t'))
                .count()
        };
        if white && flags & ALL_SPACE != 0 {
            in_word = false;
            pos += white_len();
            continue;
        }
        if flags & (IWHITE | END_SPACE) != 0 {
            if white {
                trailing.get_or_insert((bytes.len(), map.len()));
            } else {
                trailing = None;
            }
        }
        let n = if rest[0] == b'\n' {
            bytes.push(0);
            1
        } else {
            let n = if white && flags & IWHITE != 0 {
                white_len()
            } else {
                cluster_slice(rest, arabic)
            };
            let group = &rest[..n];
            if flags & 4 != 0 {
                let code = decode_with_length_slice(rest).1;
                let mut encoded = [0; 8];
                let size = char2bytes_slice(fold(code), &mut encoded);
                bytes.extend_from_slice(&encoded[..size]);
                if let Some(tail) = group.get(reovim_text_charlen(code) as usize..) {
                    bytes.extend_from_slice(tail);
                }
            } else {
                bytes.extend_from_slice(group);
            }
            n
        };
        if !word {
            bytes.push(b'\n');
        }
        if !word || !in_word {
            map.push(Token {
                byte: pos as i32,
                len: n as i32,
                line: offset,
            });
        } else {
            map.last_mut().expect("continuation of a mapped word").len += n as i32;
        }
        in_word = word;
        pos += n;
    }
    if in_word {
        bytes.push(b'\n');
    }
    if let Some((byte_len, map_len)) = trailing {
        bytes.truncate(byte_len);
        map.truncate(map_len);
    }
    if flags & ALL_SPACE == 0 {
        bytes.push(b'\n');
        // In the pinned source NL is a C character literal of type int.
        map.push(Token {
            byte: pos as i32,
            len: size_of::<i32>() as i32,
            line: offset,
        });
    }
}

fn is_only_separators(line: &[u8], pos: usize, gap: usize, table: &[u64; 4]) -> bool {
    let Some(text) = line.get(pos..) else {
        return false;
    };
    !text.is_empty()
        && (0..gap.min(text.len()))
            .all(|i| mb_class_slice(&text[i..], table, |c| reovim_input_unicode_property(c)) != 2)
}

fn join(blocks: &mut BlockList, idx: usize, slots: impl Iterator<Item = usize>) {
    let next = blocks.remove(idx + 1);
    let block = &mut blocks[idx];
    for i in slots {
        block.count[i] = next.line[i] + next.count[i] - block.line[i];
    }
}

fn refine_chars(blocks: &mut BlockList, map: &[Token], slot: usize) {
    for _ in 0..4 {
        let mut idx = 0usize;
        let (mut deferred, mut merged) = (false, false);
        while idx + 1 < blocks.len() {
            let end = blocks[idx].line[slot] + blocks[idx].count[slot] - 1;
            let start = blocks[idx + 1].line[slot] - 1;
            let gap = start - end;
            if let (Some(a), Some(b)) = (
                usize::try_from(end).ok().and_then(|i| map.get(i)),
                usize::try_from(start).ok().and_then(|i| map.get(i)),
            ) && a.line == b.line
                && (0..=3).contains(&gap)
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
    blocks: &mut BlockList,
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
                Some((0, 0))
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
                if (1..=5).contains(&gap) {
                    // SAFETY: `buffers[slot]` is a live buffer with valid 1-based line `start_line + end_line`.
                    let line_bytes = unsafe {
                        CStr::from_ptr(
                            reovim_ml_get_buf(buffers[slot], start_line + end_line).cast(),
                        )
                        .to_bytes()
                    };
                    if is_only_separators(line_bytes, pos as usize, gap as usize, table)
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

fn mmfile(bytes: &mut [u8]) -> Option<File> {
    Some(File {
        data: bytes.as_mut_ptr(),
        size: i32::try_from(bytes.len()).ok()?,
    })
}

pub(super) fn diff_find_change_inline_diff(block: &mut Block) {
    let arabic = crate::value::mbyte::arabic_shaping();
    // SAFETY: `block` is a live `Block` in the current tabpage's diff list on the main thread.
    unsafe {
        let tabs = diff_tabs();
        let flags = super::retired::diff_flags();
        let mut buffers = load::<Buffers>(*crate::value::window::host::current_tab(), tabs.buffers);
        let update = diff_update_host();
        let algorithm = super::retired::diff_algorithm() | 1 << 23;
        let mut maps: Maps = core::array::from_fn(|_| Vec::new());
        let mut original = Vec::new();
        let mut peer = Vec::new();
        let mut base = None;
        let mut table = [0u64; 4];
        let mut blocks: BlockList = Vec::new();
        let mut hunks: Vec<Hunk> = Vec::with_capacity(1000);
        let mut ok = true;
        for (i, map) in maps.iter_mut().enumerate() {
            let buf = buffers[i];
            if buf.is_null() || load::<*mut c_void>(buf, update.memfile).is_null() {
                continue;
            }
            if block.count[i] == 0 {
                buffers[i] = ptr::null_mut();
                continue;
            }
            let slot = *base.get_or_insert(i);
            if i == slot {
                table = reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf)
                    .read(reovim_state::typed_refs::buf::CHARTAB);
            }
            let bytes = if i == slot { &mut original } else { &mut peer };
            bytes.clear();
            for off in 0..block.count[i] {
                let line =
                    CStr::from_ptr(reovim_ml_get_buf(buf, block.line[i] + off).cast()).to_bytes();
                tokenize(line, off, &table, flags, arabic, bytes, map);
            }
            if i != slot {
                ok = match (mmfile(&mut original), mmfile(&mut peer)) {
                    (Some(mut a), Some(mut b)) => reovim_diff_file_internal(
                        &mut a,
                        &mut b,
                        (&raw mut hunks).cast(),
                        algorithm,
                        flags,
                    ),
                    _ => false,
                };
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
            block.changes.clear();
            for cur in &blocks {
                block.changes.push(map_change(cur, &maps));
            }
        }
        block.has_changes = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::mbyte::retired::pack_unicode_property;

    fn mock_property(c: i32) -> u32 {
        // Emoji-like boundclass (19 = Extended_Pictographic) for U+1F600, standard width 1 otherwise.
        let raw = if c == 0x1f600 { 2 | (19 << 8) } else { 1 };
        pack_unicode_property(raw)
    }

    fn ascii_chartab() -> [u64; 4] {
        let mut chartab = [0u64; 4];
        for c in b'a'..=b'z' {
            chartab[(c as usize) >> 6] |= 1u64 << (c & 63);
        }
        chartab
    }

    #[test]
    fn pack_unicode_property_matches_c_bitfield_contract() {
        assert_eq!(pack_unicode_property(1), 1);
        assert_eq!(pack_unicode_property(2 | 4), 6);
        assert_eq!(pack_unicode_property(2 | (11 << 8)), 2 | 8);
        assert_eq!(pack_unicode_property(2 | 4 | (19 << 8)), 2 | 4 | 8);
        assert_eq!(pack_unicode_property(1 | (6 << 8)), 1);
    }

    #[test]
    fn diff_tokens_has_no_unicode_property_extern_trampoline() {
        let src = include_str!("tokens.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap();
        assert!(
            !src.contains("fn reovim_unicode_property("),
            "diff/tokens.rs must call crate::value::mbyte::retired::|c| reovim_input_unicode_property(c) directly"
        );
    }

    #[test]
    fn mb_class_respects_direct_unicode_property_encoding() {
        let chartab = ascii_chartab();
        assert_eq!(mb_class_slice(b" ", &chartab, mock_property), 0);
        assert_eq!(mb_class_slice(b"!", &chartab, mock_property), 1);
        assert_eq!(mb_class_slice(b"a", &chartab, mock_property), 2);
        assert_eq!(mb_class_slice("😀".as_bytes(), &chartab, mock_property), 3);
    }

    #[test]
    fn tokenize_groups_words_and_tracks_byte_spans() {
        let chartab = ascii_chartab();
        let mut bytes = Vec::new();
        let mut map = Vec::new();
        tokenize(b"foo bar", 0, &chartab, WORD, false, &mut bytes, &mut map);
        assert_eq!(bytes, b"foo\n \nbar\n\n");
        let spans: Vec<(i32, i32)> = map.iter().map(|t| (t.byte, t.len)).collect();
        assert_eq!(spans, [(0, 3), (3, 1), (4, 3), (7, 4)]);
    }

    #[test]
    fn tokenize_respects_all_space_and_trailing_space_flags() {
        let chartab = ascii_chartab();
        let mut bytes = Vec::new();
        let mut map = Vec::new();
        tokenize(b"a b ", 0, &chartab, ALL_SPACE, false, &mut bytes, &mut map);
        assert_eq!(bytes, b"a\nb\n");
        assert_eq!(map.len(), 2);

        bytes.clear();
        map.clear();
        tokenize(
            b"a  \t", 0, &chartab, END_SPACE, false, &mut bytes, &mut map,
        );
        assert_eq!(bytes, b"a\n\n");
        assert_eq!(map.len(), 2);
    }

    #[test]
    fn is_only_separators_checks_slice_bounds_and_word_class() {
        let chartab = ascii_chartab();
        assert!(is_only_separators(b"foo + bar", 3, 3, &chartab));
        assert!(!is_only_separators(b"foo + bar", 3, 4, &chartab));
        assert!(!is_only_separators(b"foo", 3, 1, &chartab));
    }
}
