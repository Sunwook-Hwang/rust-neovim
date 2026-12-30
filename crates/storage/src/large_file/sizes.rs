//! The sizes of the lines of one data block.

use crate::sum_tree::{Item, Path, SumTree};
use std::ops::{AddAssign, Range, SubAssign};

/// What the index of a block takes for one line.
pub(super) const INDEX_BYTES: u32 = 4;
/// A piece with this many lines takes no further ones.
const PIECE_LINES: usize = 512;

/// Lines and the room they take in a block, with their places in its index.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(super) struct Space {
    pub(super) lines: u32,
    pub(super) bytes: u32,
}

impl AddAssign for Space {
    fn add_assign(&mut self, other: Self) {
        self.lines += other.lines;
        self.bytes += other.bytes;
    }
}

impl SubAssign for Space {
    fn sub_assign(&mut self, other: Self) {
        self.lines -= other.lines;
        self.bytes -= other.bytes;
    }
}

fn space(sizes: &[u32]) -> Space {
    Space {
        lines: sizes.len() as u32,
        bytes: sizes.iter().map(|size| size + INDEX_BYTES).sum(),
    }
}

#[derive(Default)]
struct Piece {
    sizes: Vec<u32>,
    space: Space,
}

impl Piece {
    fn new(sizes: Vec<u32>) -> Self {
        Self {
            space: space(&sizes),
            sizes,
        }
    }

    fn insert(&mut self, at: usize, size: u32) {
        self.sizes.insert(at, size);
        self.space += space(&[size]);
    }

    fn drain(&mut self, lines: Range<usize>) {
        self.space -= space(&self.sizes[lines.clone()]);
        self.sizes.drain(lines);
    }

    fn split_off(&mut self, at: usize) -> Self {
        let second = Self::new(self.sizes.split_off(at));
        self.space -= second.space;
        second
    }
}

impl Item for Piece {
    type Total = Space;
    type Note = ();

    fn total(&self) -> Space {
        self.space
    }
}

/// A block made for one very long line holds millions of short ones when they take the place of the
/// long one, so the sizes are in pieces: one line more or less costs O(log lines).
#[derive(Default)]
pub(super) struct Sizes(SumTree<Piece>);

impl Sizes {
    pub(super) fn new(sizes: &[u32]) -> Self {
        let pieces = sizes.chunks(PIECE_LINES);
        Self(SumTree::new(
            pieces.map(|piece| Piece::new(piece.to_vec())).collect(),
        ))
    }

    pub(super) fn space(&self) -> Space {
        self.0.total()
    }

    fn find(&self, line: usize) -> Option<(Path, usize)> {
        let (path, at) = self.0.find(|space| space.lines.into(), line as i64)?;
        Some((path, at as usize))
    }

    pub(super) fn get(&self, line: usize) -> Option<u32> {
        let (path, at) = self.find(line)?;
        self.0.get(&path)?.sizes.get(at).copied()
    }

    pub(super) fn replace(&mut self, line: usize, size: u32) {
        if let Some((path, at)) = self.find(line) {
            self.0.update(&path, |piece| {
                let old = std::mem::replace(&mut piece.sizes[at], size);
                piece.space.bytes = piece.space.bytes - old + size;
            });
        }
    }

    pub(super) fn insert(&mut self, line: usize, size: u32) {
        // Behind the line in front of it, so that lines that follow each other share a piece.
        let (path, at) = match line.checked_sub(1).and_then(|before| self.find(before)) {
            Some((path, before)) => (path, before + 1),
            None => (self.0.first(), 0),
        };
        let full = |piece: &Piece| piece.sizes.len() >= PIECE_LINES;
        let Some(piece) = self.0.get(&path) else {
            return self.0.push(Piece::new(vec![size]));
        };
        if !full(piece) {
            self.0.update(&path, |piece| piece.insert(at, size));
            return;
        }
        let second = if at == piece.sizes.len() {
            Some(Piece::new(vec![size]))
        } else {
            self.0.update(&path, |piece| {
                let mut second = piece.split_off(PIECE_LINES / 2);
                match at.checked_sub(PIECE_LINES / 2) {
                    Some(at) => second.insert(at, size),
                    None => piece.insert(at, size),
                }
                second
            })
        };
        if let Some(second) = second {
            self.0.splice(&path.behind(), 0, [second]);
        }
    }

    /// Inserts lines behind line `line`, which exists.
    pub(super) fn insert_behind(&mut self, line: usize, sizes: &[u32]) {
        let Some((path, at)) = self.find(line) else {
            return;
        };
        let tail = self.0.update(&path, |piece| {
            if piece.sizes.len() + sizes.len() > PIECE_LINES {
                return Some(piece.split_off(at + 1));
            }
            piece.space += space(sizes);
            let behind = at + 1..at + 1;
            piece.sizes.splice(behind, sizes.iter().copied());
            None
        });
        let Some(Some(tail)) = tail else {
            return;
        };
        let mut last = line;
        let pieces = sizes.chunks(PIECE_LINES);
        let pieces = pieces.map(|sizes| Piece::new(sizes.to_vec()));
        for piece in pieces.chain((!tail.sizes.is_empty()).then_some(tail)) {
            if let Some((path, _)) = self.find(last) {
                last += piece.sizes.len();
                self.0.splice(&path.behind(), 0, [piece]);
            }
        }
    }

    pub(super) fn remove(&mut self, lines: Range<usize>) {
        let (Some((first, from)), Some((last, to))) =
            (self.find(lines.start), self.find(lines.end - 1))
        else {
            return;
        };
        let to = to + 1;
        if first == last {
            self.0.update(&first, |piece| piece.drain(from..to));
        } else {
            self.0.update(&last, |piece| piece.drain(0..to));
            self.0
                .update(&first, |piece| piece.drain(from..piece.sizes.len()));
        }
        let is_empty = |path| {
            self.0
                .get(path)
                .is_some_and(|piece: &Piece| piece.sizes.is_empty())
        };
        let from = if is_empty(&first) {
            first
        } else {
            first.behind()
        };
        let to = if is_empty(&last) { last.behind() } else { last };
        if first != last || is_empty(&first) {
            self.0.remove(&from, Some(&to));
        }
    }

    /// Takes the lines from `line` on.
    pub(super) fn split_off(&mut self, line: usize) -> Self {
        let mut second = Self::default();
        let Some((first, at)) = self.find(line) else {
            return second;
        };
        let mut next = Some(first);
        while let Some(path) = next {
            let from = if path == first { at } else { 0 };
            let piece = self.0.update(&path, |piece| match from {
                0 => std::mem::take(piece),
                _ => piece.split_off(from),
            });
            second.0.push(piece.unwrap_or_default());
            next = self.0.next(&path);
        }
        let from = if at == 0 { first } else { first.behind() };
        self.0.remove(&from, None);
        second
    }

    #[cfg(test)]
    pub(super) fn to_vec(&self) -> Vec<u32> {
        let pieces = self.0.iter_from(self.0.first());
        pieces.flat_map(|piece| piece.sizes.clone()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_match_those_of_a_list() {
        let mut list: Vec<u32> = (0..5_000).map(|size| size % 97).collect();
        let mut sizes = Sizes::new(&list);
        let mut seed = 1usize;
        for round in 0..6_000 {
            seed = (seed * 48_271) % 0x7fff_ffff;
            let (at, size) = (seed % (list.len() + 1), (seed % 1_013) as u32);
            match round % 8 {
                0 if at < list.len() => {
                    let end =
                        (at + 1 + seed % if round % 64 == 0 { 1_500 } else { 3 }).min(list.len());
                    list.drain(at..end);
                    sizes.remove(at..end);
                }
                1 if at < list.len() => {
                    list[at] = size;
                    sizes.replace(at, size);
                }
                2 if round % 512 == 2 => {
                    let tail = list.split_off(at);
                    let second = sizes.split_off(at);
                    assert_eq!(second.to_vec(), tail);
                    assert_eq!(second.space(), space(&tail));
                    if round % 1024 == 2 {
                        (list, sizes) = (tail, second);
                    }
                }
                3 if at < list.len() => {
                    let count = if round % 128 == 3 { 1_300 } else { 5 };
                    let more: Vec<u32> = (0..count).map(|more| size + more).collect();
                    sizes.insert_behind(at, &more);
                    list.splice(at + 1..at + 1, more);
                }
                4 if round % 128 == 4 => {
                    // Lines that follow each other, enough to fill a piece.
                    for next in 0..700 {
                        list.insert(at + next, size);
                        sizes.insert(at + next, size);
                    }
                }
                _ => {
                    list.insert(at, size);
                    sizes.insert(at, size);
                }
            }
            assert_eq!(sizes.space(), space(&list));
            assert_eq!(sizes.get(at), list.get(at).copied());
            if round % 100 == 0 {
                assert_eq!(sizes.to_vec(), list);
            }
        }
        assert_eq!(sizes.to_vec(), list);
        sizes.remove(0..list.len());
        assert_eq!(sizes.space(), Space::default());
        sizes.insert(0, 7);
        assert_eq!(sizes.to_vec(), [7]);
    }
}
