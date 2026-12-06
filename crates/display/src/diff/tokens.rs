//! Compute inline highlights by diffing newline-delimited grapheme or word tokens.
use super::{
    Block, Buffers, SLOTS, active_slots,
    compare::{cluster, fold},
    engine::reovim_diff_file_internal,
    hunk::{self, Hunk},
    reovim_clear_diffblock, reovim_diff_clear,
    retired::diff_tabs,
    retired::diff_update_host,
    status::Change,
};
use crate::{
    garray::{GArray, ga_clear, ga_grow, ga_init},
    linematch::File,
    options::load,
    storage::memline::reovim_ml_get_buf,
    text::reovim_text_skipwhite,
    text_unicode::reovim_text_charlen,
    unicode::{reovim_mb_class, reovim_utf_char2bytes},
    utf8::reovim_utf_ptr2char,
    value::mbyte::retired::reovim_input_unicode_property,
};
use core::{ffi::c_void, ptr, slice};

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

unsafe fn tokenize(
    line: *const u8,
    offset: i32,
    table: *const u64,
    flags: i32,
    bytes: &mut Vec<u8>,
    map: &mut Vec<Token>,
) {
    unsafe {
        let mut p = line;
        let mut in_word = false;
        let mut trailing = None;
        while *p != 0 {
            let word =
                flags & WORD != 0 && reovim_mb_class(p, table, reovim_input_unicode_property) == 2;
            if in_word && !word {
                bytes.push(b'\n');
            }
            let white = matches!(*p, b' ' | b'\t');
            if white && flags & ALL_SPACE != 0 {
                in_word = false;
                p = reovim_text_skipwhite(p);
                continue;
            }
            if flags & (IWHITE | END_SPACE) != 0 {
                if white {
                    trailing.get_or_insert((bytes.len(), map.len()));
                } else {
                    trailing = None;
                }
            }
            let n = if *p == b'\n' {
                bytes.push(0);
                1
            } else {
                let n = if white && flags & IWHITE != 0 {
                    reovim_text_skipwhite(p).offset_from(p) as usize
                } else {
                    cluster(p) as usize
                };
                let group = slice::from_raw_parts(p, n);
                if flags & 4 != 0 {
                    let code = reovim_utf_ptr2char(p);
                    let mut encoded = [0; 8];
                    let size = reovim_utf_char2bytes(fold(code), encoded.as_mut_ptr()) as usize;
                    bytes.extend_from_slice(&encoded[..size]);
                    if let Some(rest) = group.get(reovim_text_charlen(code) as usize..) {
                        bytes.extend_from_slice(rest);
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
                    byte: p.offset_from(line) as i32,
                    len: n as i32,
                    line: offset,
                });
            } else {
                map.last_mut().expect("continuation of a mapped word").len += n as i32;
            }
            in_word = word;
            p = p.add(n);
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
                byte: p.offset_from(line) as i32,
                len: size_of::<i32>() as i32,
                line: offset,
            });
        }
    }
}

unsafe fn join(block: *mut Block, next: *mut Block, slots: impl Iterator<Item = usize>) {
    unsafe {
        for i in slots {
            (*block).count[i] = (*next).line[i] + (*next).count[i] - (*block).line[i];
        }
        (*block).next = (*next).next;
        reovim_clear_diffblock(next);
    }
}

unsafe fn refine_chars(first: *mut Block, map: &[Token], slot: usize) {
    unsafe {
        for _ in 0..4 {
            let mut block = first;
            let (mut deferred, mut merged) = (false, false);
            while !block.is_null() && !(*block).next.is_null() {
                let next = (*block).next;
                let end = (*block).line[slot] + (*block).count[slot] - 1;
                let start = (*next).line[slot] - 1;
                let gap = start - end;
                if let (Some(a), Some(b)) = (
                    usize::try_from(end).ok().and_then(|i| map.get(i)),
                    usize::try_from(start).ok().and_then(|i| map.get(i)),
                ) && a.line == b.line
                    && (0..=3).contains(&gap)
                {
                    let widest = (0..SLOTS)
                        .map(|i| (*block).count[i] + (*next).count[i])
                        .max()
                        .unwrap_or(0);
                    if widest >= gap * 4 {
                        join(block, next, 0..SLOTS);
                        merged = true;
                        continue;
                    }
                    deferred = true;
                }
                block = next;
            }
            if !deferred || !merged {
                break;
            }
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

unsafe fn refine_words(
    first: *mut Block,
    maps: &Maps,
    buffers: &Buffers,
    slot: usize,
    start_line: i32,
    table: *const u64,
) {
    unsafe {
        for _ in 0..4 {
            let mut block = first;
            while !block.is_null() && !(*block).next.is_null() {
                let next = (*block).next;
                let end = (*block).line[slot] + (*block).count[slot] - 1;
                let start = (*next).line[slot] - 1;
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
                        let line = reovim_ml_get_buf(buffers[slot], start_line + end_line);
                        let text = line.add(pos as usize);
                        let only_separators = *text != 0
                            && (0..gap as usize)
                                .take_while(|&i| *text.add(i) != 0)
                                .all(|i| {
                                    reovim_mb_class(
                                        text.add(i),
                                        table,
                                        reovim_input_unicode_property,
                                    ) != 2
                                });
                        if only_separators
                            && changed_bytes(&*block, maps, buffers)
                                + changed_bytes(&*next, maps, buffers)
                                >= i64::from(gap) * 2
                        {
                            join(block, next, active_slots(buffers));
                            continue;
                        }
                    }
                }
                block = next;
            }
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

pub(super) unsafe fn diff_find_change_inline_diff(block: *mut Block) {
    unsafe {
        let tabs = diff_tabs();
        let flags = *tabs.flags;
        let mut buffers = load::<Buffers>(*crate::value::window::host::current_tab(), tabs.buffers);
        let update = diff_update_host();
        let algorithm = *(*update.files).algorithm | 1 << 23;
        let mut maps: Maps = core::array::from_fn(|_| Vec::new());
        let mut original = Vec::new();
        let mut peer = Vec::new();
        let mut base = None;
        let mut table = ptr::null();
        let mut first = ptr::null_mut();
        let mut hunks: GArray = core::mem::zeroed();
        ga_init(&mut hunks, size_of::<Hunk>() as i32, 1000);
        let mut ok = true;
        for (i, map) in maps.iter_mut().enumerate() {
            let buf = buffers[i];
            if buf.is_null() || load::<*mut c_void>(buf, update.memfile).is_null() {
                continue;
            }
            if (*block).count[i] == 0 {
                buffers[i] = ptr::null_mut();
                continue;
            }
            let slot = *base.get_or_insert(i);
            if i == slot {
                table = reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf)
                    .field(reovim_state::typed_refs::buf::CHARTAB)
                    .cast::<u64>();
            }
            let bytes = if i == slot { &mut original } else { &mut peer };
            bytes.clear();
            for off in 0..(*block).count[i] {
                let line = reovim_ml_get_buf(buf, (*block).line[i] + off);
                tokenize(line, off, table, flags, bytes, map);
            }
            if i != slot {
                ok = match (mmfile(&mut original), mmfile(&mut peer)) {
                    (Some(mut a), Some(mut b)) => {
                        reovim_diff_file_internal(&mut a, &mut b, &mut hunks, algorithm, flags)
                    }
                    _ => false,
                };
                if !ok {
                    break;
                }
                // The line merger uses slot zero for the reference token stream.
                hunk::merge_internal(&mut first, &buffers, 0, i, &hunks);
                ga_clear(&mut hunks);
            }
        }
        if ok {
            if let Some(slot) = base {
                if flags & WORD != 0 {
                    refine_words(first, &maps, &buffers, slot, (*block).line[slot], table);
                } else {
                    refine_chars(first, &maps[slot], slot);
                }
            }
            let array = &mut (*block).changes;
            array.len = 0;
            let mut cur = first;
            while !cur.is_null() {
                ga_grow(array, 1);
                array
                    .data
                    .cast::<Change>()
                    .add(array.len as usize)
                    .write(map_change(&*cur, &maps));
                array.len += 1;
                cur = (*cur).next;
            }
        }
        (*block).has_changes = true;
        reovim_diff_clear(&mut first);
        ga_clear(&mut hunks);
    }
}

#[cfg(test)]
mod tests {
    use crate::{unicode::reovim_mb_class, value::mbyte::retired::pack_unicode_property};

    unsafe extern "C" fn mock_property(c: i32) -> u32 {
        // Emoji-like boundclass (19 = Extended_Pictographic) for U+1F600, standard width 1 otherwise.
        let raw = if c == 0x1f600 { 2 | (19 << 8) } else { 1 };
        pack_unicode_property(raw)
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
            "diff/tokens.rs must call crate::value::mbyte::retired::reovim_input_unicode_property directly"
        );
    }

    #[test]
    fn mb_class_respects_direct_unicode_property_encoding() {
        // Keyword table marking ASCII 'a'..'z' as word characters (class 2).
        let mut chartab = [0u64; 4];
        for c in b'a'..=b'z' {
            chartab[(c as usize) >> 6] |= 1u64 << (c & 63);
        }
        unsafe {
            assert_eq!(
                reovim_mb_class(c" ".as_ptr().cast(), chartab.as_ptr(), mock_property),
                0
            );
            assert_eq!(
                reovim_mb_class(c"!".as_ptr().cast(), chartab.as_ptr(), mock_property),
                1
            );
            assert_eq!(
                reovim_mb_class(c"a".as_ptr().cast(), chartab.as_ptr(), mock_property),
                2
            );
            assert_eq!(
                reovim_mb_class(c"😀".as_ptr().cast(), chartab.as_ptr(), mock_property),
                3
            );
        }
    }
}
