//! Which data block of its memline nvim would keep each line of the buffer in.
//!
//! The store has no such blocks, but `on_bytes` listeners can tell where they end: nvim moves an
//! edited line that outgrew its block (`ml_flush_line`), and counts its old size as deleted once
//! more. Only the sizes are kept here, and changed by the rules of `ml_append_int`,
//! `ml_delete_int` and `ml_flush_line`.

use crate::memline::DATA_HEADER_BYTES;
use crate::sum_tree::{Item, Path, SumTree};

/// The block size of a memfile (`MEMFILE_PAGE_SIZE`).
const PAGE_BYTES: u32 = 4096;
/// What the index of a block takes for one line.
const INDEX_BYTES: u32 = 4;
/// Edits that wait until somebody asks for the blocks, at most (12 MB). Then the whole file is read.
const WAITING_MAX: usize = 1 << 20;

/// Sizes of lines include the NUL behind the text.
enum LineSizes {
    /// Nothing changed in the block since it was filled from the file, starting at this line.
    File(u32),
    Known(Vec<u32>),
}

struct DataBlock {
    lines: u32,
    free: u32,
    sizes: LineSizes,
}

impl Item for DataBlock {
    type Total = u32;
    type Note = ();

    fn total(&self) -> u32 {
        self.lines
    }
}

fn space(sizes: &[u32]) -> u32 {
    sizes.iter().map(|size| size + INDEX_BYTES).sum()
}

/// The room in a new block that is made for `needed` bytes.
fn new_block_room(needed: u32) -> u32 {
    let header = DATA_HEADER_BYTES as u32;
    (needed + header).div_ceil(PAGE_BYTES) * PAGE_BYTES - header
}

impl DataBlock {
    fn new(sizes: Vec<u32>, room: u32) -> Self {
        Self {
            lines: sizes.len() as u32,
            free: room - space(&sizes),
            sizes: LineSizes::Known(sizes),
        }
    }

    /// Changes the lines of a block whose sizes are known.
    fn edit(&mut self, change: impl FnOnce(&mut Vec<u32>)) {
        if let LineSizes::Known(sizes) = &mut self.sizes {
            let room = self.free + space(sizes);
            change(sizes);
            self.lines = sizes.len() as u32;
            self.free = room - space(sizes);
        }
    }
}

/// Fills blocks the way `readfile` does: line by line, in front of the empty line of a new buffer.
pub(super) struct Loader {
    full: Vec<DataBlock>,
    /// The first line, the line count and the free bytes of the block that takes the next line.
    first: u32,
    lines: u32,
    free: u32,
    /// The empty line got pushed into a block of its own.
    empty_line_apart: bool,
}

impl Loader {
    const EMPTY_LINE: u32 = 1 + INDEX_BYTES;

    pub(super) fn new() -> Self {
        Self {
            full: Vec::new(),
            first: 0,
            lines: 0,
            free: new_block_room(0) - Self::EMPTY_LINE,
            empty_line_apart: false,
        }
    }

    fn next_block(&mut self, free: u32) {
        if self.lines > 0 {
            self.full.push(DataBlock {
                lines: self.lines,
                free: self.free,
                sizes: LineSizes::File(self.first),
            });
        }
        self.first += self.lines;
        self.lines = 0;
        self.free = free;
    }

    #[inline]
    pub(super) fn add(&mut self, size: u32) {
        let needed = size + INDEX_BYTES;
        if self.free < needed {
            self.add_to_next_block(needed);
        }
        self.free -= needed;
        self.lines += 1;
    }

    fn add_to_next_block(&mut self, needed: u32) {
        let beside_empty_line = new_block_room(0) - Self::EMPTY_LINE;
        if self.empty_line_apart {
            if needed <= beside_empty_line {
                self.next_block(beside_empty_line);
                self.empty_line_apart = false;
            } else {
                self.next_block(new_block_room(needed));
            }
        } else if self.lines == 0 {
            self.next_block(new_block_room(needed));
            self.empty_line_apart = true;
        } else if self.free + Self::EMPTY_LINE >= needed {
            self.free += Self::EMPTY_LINE;
            self.empty_line_apart = true;
        } else {
            // The empty line moves along with the new one.
            self.free += Self::EMPTY_LINE;
            self.next_block(new_block_room(needed + Self::EMPTY_LINE) - Self::EMPTY_LINE);
        }
    }

    fn finish(mut self) -> Blocks {
        if self.empty_line_apart {
            self.next_block(new_block_room(0) - Self::EMPTY_LINE);
        }
        self.lines += 1;
        self.next_block(0);
        Blocks(SumTree::new(self.full))
    }
}

/// The text of the file, as far as the blocks need it.
pub(super) trait FileLines {
    /// Adds every line of the file to `loader`.
    fn load(&mut self, loader: &mut Loader);
    /// The sizes of `count` lines from line `first` (from 0) on. A line behind the end is empty.
    fn sizes(&mut self, first: u32, count: u32) -> Vec<u32>;
}

/// The lines are numbered from 1, as in the buffer.
#[derive(Clone, Copy)]
pub(super) enum Edit {
    Replace { line: u32, size: u32 },
    Insert { after: u32, size: u32 },
    Delete { first: u32, count: u32 },
}

struct Blocks(SumTree<DataBlock>);

impl Blocks {
    /// The block of a line and the place of the line in it. The sizes of the block are known then.
    fn find(&mut self, line: u32, file: &mut impl FileLines) -> Option<(Path, usize)> {
        let (path, index) = self.0.find(|&lines| lines.into(), i64::from(line) - 1)?;
        let block = self.0.get(&path)?;
        if let LineSizes::File(first) = block.sizes {
            let sizes = file.sizes(first, block.lines);
            self.0
                .update(&path, |block| block.sizes = LineSizes::Known(sizes));
        }
        Some((path, index as usize))
    }

    /// `ml_append_int`
    fn insert(&mut self, after: u32, size: u32, file: &mut impl FileLines) -> Option<()> {
        let needed = size + INDEX_BYTES;
        let (mut path, index) = self.find(after.max(1), file)?;
        let mut at = if after == 0 { 0 } else { index + 1 };
        let mut block = self.0.get(&path)?;
        if block.free < needed && at == block.lines as usize && after < self.0.total() {
            (path, _) = self.find(after + 1, file)?;
            at = 0;
            block = self.0.get(&path)?;
        }
        if block.free >= needed {
            return self
                .0
                .update(&path, |block| block.edit(|sizes| sizes.insert(at, size)));
        }
        if at == 0 {
            let new = DataBlock::new(vec![size], new_block_room(needed));
            self.0.splice(&path, 0, [new]);
            return Some(());
        }
        let mut moved = Vec::new();
        self.0.update(&path, |block| {
            block.edit(|sizes| moved = sizes.split_off(at));
        })?;
        let free = self.0.get(&path)?.free;
        if !moved.is_empty() && free >= needed {
            self.0
                .update(&path, |block| block.edit(|sizes| sizes.push(size)))?;
        } else {
            moved.insert(0, size);
        }
        let room = new_block_room(space(&moved));
        self.0
            .splice(&path.behind(), 0, [DataBlock::new(moved, room)]);
        Some(())
    }

    /// `ml_delete_int`
    fn delete(&mut self, first: u32, mut count: u32, file: &mut impl FileLines) -> Option<()> {
        while count > 0 {
            let (path, index) = self.0.find(|&lines| lines.into(), i64::from(first) - 1)?;
            let lines = self.0.get(&path)?.lines;
            let here = count.min(lines - index as u32);
            if here == lines {
                self.0.remove(&path, Some(&path.behind()));
            } else {
                let (path, index) = self.find(first, file)?;
                self.0.update(&path, |block| {
                    block.edit(|sizes| {
                        sizes.drain(index..index + here as usize);
                    });
                })?;
            }
            count -= here;
        }
        Some(())
    }

    /// `ml_flush_line`. True if the line had to leave its place in the block.
    fn replace(&mut self, line: u32, size: u32, file: &mut impl FileLines) -> Option<bool> {
        let (path, index) = self.find(line, file)?;
        let block = self.0.get(&path)?;
        let LineSizes::Known(sizes) = &block.sizes else {
            return None;
        };
        if block.free + sizes.get(index)? >= size {
            self.0
                .update(&path, |block| block.edit(|sizes| sizes[index] = size))?;
            return Some(false);
        }
        self.insert(line, size, file)?;
        self.delete(line, 1, file)?;
        Some(true)
    }

    fn apply(&mut self, edit: Edit, file: &mut impl FileLines) -> bool {
        let moved = match edit {
            Edit::Replace { line, size } => self.replace(line, size, file),
            Edit::Insert { after, size } => self.insert(after, size, file).map(|()| false),
            Edit::Delete { first, count } => self.delete(first, count, file).map(|()| false),
        };
        moved.unwrap_or(false)
    }
}

/// The blocks, which are only made when somebody listens. Until then the edits wait.
#[derive(Default)]
pub(super) struct BlockLayout {
    blocks: Option<Blocks>,
    waiting: Vec<Edit>,
}

impl BlockLayout {
    /// Leaves the edit for later. True if too many wait now, see [`Self::apply_waiting`].
    #[inline]
    pub(super) fn wait(&mut self, edit: Edit) -> bool {
        self.waiting.push(edit);
        self.waiting.len() >= WAITING_MAX
    }

    pub(super) fn apply_waiting(&mut self, file: &mut impl FileLines) {
        self.catch_up(file);
    }

    fn catch_up(&mut self, file: &mut impl FileLines) -> &mut Blocks {
        let blocks = self.blocks.get_or_insert_with(|| {
            let mut loader = Loader::new();
            file.load(&mut loader);
            loader.finish()
        });
        for edit in self.waiting.drain(..) {
            blocks.apply(edit, file);
        }
        blocks
    }

    /// Applies the edit now. True if it replaces a line by one that does not fit the block.
    pub(super) fn apply(&mut self, edit: Edit, file: &mut impl FileLines) -> bool {
        self.catch_up(file).apply(edit, file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Sizes(Vec<u32>);

    impl FileLines for Sizes {
        fn load(&mut self, loader: &mut Loader) {
            self.0.iter().for_each(|&size| loader.add(size));
        }

        fn sizes(&mut self, first: u32, count: u32) -> Vec<u32> {
            let size = |line| self.0.get(line as usize).copied().unwrap_or(1);
            (first..first + count).map(size).collect()
        }
    }

    fn random_sizes(seed: &mut u32, count: usize) -> Vec<u32> {
        let mut random = |below: u32| {
            *seed ^= *seed << 13;
            *seed ^= *seed >> 17;
            *seed ^= *seed << 5;
            *seed % below
        };
        (0..count)
            .map(|_| match random(20) {
                0 => 1 + random(12_000),
                1 => 4_040 + random(50),
                2 => 1,
                _ => 1 + random(200),
            })
            .collect()
    }

    fn all(blocks: &mut Blocks, file: &mut Sizes) -> Vec<(u32, Vec<u32>)> {
        let mut out = Vec::new();
        let mut line = 1;
        while line <= blocks.0.total() {
            let (path, index) = blocks.find(line, file).expect("a block");
            assert_eq!(index, 0);
            let block = blocks.0.get(&path).expect("a block");
            let LineSizes::Known(sizes) = &block.sizes else {
                panic!("the sizes are known after find()");
            };
            assert_eq!(block.lines as usize, sizes.len());
            line += block.lines;
            out.push((block.free, sizes.clone()));
        }
        out
    }

    #[test]
    fn loading_is_appending_in_front_of_the_empty_line() {
        let mut seed = 9;
        for count in (0..60).chain([5_000]) {
            let mut file = Sizes(random_sizes(&mut seed, count));
            let mut appended = Blocks(SumTree::new(vec![DataBlock::new(
                vec![1],
                new_block_room(0),
            )]));
            for (line, &size) in file.0.clone().iter().enumerate() {
                appended.insert(line as u32, size, &mut file);
            }
            let mut loader = Loader::new();
            file.load(&mut loader);
            let mut loaded = loader.finish();
            assert_eq!(all(&mut loaded, &mut file), all(&mut appended, &mut file));
        }
    }

    #[test]
    fn edits_that_waited_give_the_same_blocks() {
        let mut seed = 3;
        let mut file = Sizes(random_sizes(&mut seed, 3_000));
        let (mut late, mut early) = (BlockLayout::default(), BlockLayout::default());
        let mut lines = 3_001;
        for (round, size) in random_sizes(&mut seed, 4_000).into_iter().enumerate() {
            let line = 1 + (round as u32 * 7_919) % lines;
            let edit = match round % 4 {
                0 | 1 => Edit::Replace { line, size },
                2 => Edit::Insert {
                    after: line - 1,
                    size,
                },
                _ => Edit::Delete {
                    first: line,
                    count: (1 + round as u32 % 3).min(lines - line + 1),
                },
            };
            match edit {
                Edit::Replace { .. } => {}
                Edit::Insert { .. } => lines += 1,
                Edit::Delete { count, .. } => lines -= count,
            }
            assert!(!late.wait(edit));
            early.apply(edit, &mut file);
        }
        let late = all(late.catch_up(&mut file), &mut file);
        assert_eq!(late, all(early.catch_up(&mut file), &mut file));
        assert_eq!(
            late.iter().map(|(_, sizes)| sizes.len()).sum::<usize>(),
            lines as usize
        );
    }

    #[test]
    fn a_line_moves_when_it_outgrows_its_block() {
        // Room for 4096 - header bytes; three lines of 1000 leave less than 1100.
        let mut file = Sizes(vec![1000; 3]);
        let mut layout = BlockLayout::default();
        let mut replace = |line, size| layout.apply(Edit::Replace { line, size }, &mut file);
        assert!(!replace(2, 1500));
        assert!(!replace(2, 900));
        assert!(replace(2, 2500));
        // It has a block of its own now, with the lines behind it.
        assert!(!replace(2, 3000));
        assert!(!replace(1, 3000));
    }
}
