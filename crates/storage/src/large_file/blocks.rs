//! Which data block of its memline nvim would keep each line of the buffer in.
//!
//! The store has no such blocks, but `on_bytes` listeners can tell where they end: nvim moves an
//! edited line that outgrew its block (`ml_flush_line`), and counts its old size as deleted once
//! more. Only the sizes are kept here, and changed by the rules of `ml_append_int`,
//! `ml_delete_int` and `ml_flush_line`.

use super::sizes::{INDEX_BYTES, Sizes};
use crate::memline::DATA_HEADER_BYTES;
use crate::sum_tree::{Item, Path, SumTree};
use reovim_base::deleted_text::DeletedText;
use std::iter::Peekable;

/// The block size of a memfile (`MEMFILE_PAGE_SIZE`).
const PAGE_BYTES: u32 = 4096;
/// Edits that wait until somebody asks for the blocks are kept in chunks of this many ...
const WAITING_CHUNK: usize = 1 << 10;
/// ... and at most this many chunks wait (12 MB). Then the whole file is read.
const WAITING_CHUNKS_MAX: usize = 1 << 10;

/// Sizes of lines include the NUL behind the text.
enum LineSizes {
    /// Nothing changed in the block since it was filled from the file, starting at this line.
    File(u32),
    Known(Sizes),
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

/// The room in a new block that is made for `needed` bytes.
fn new_block_room(needed: u32) -> u32 {
    let header = DATA_HEADER_BYTES as u32;
    (needed + header).div_ceil(PAGE_BYTES) * PAGE_BYTES - header
}

impl DataBlock {
    /// A new block for these lines.
    fn new(sizes: Sizes) -> Self {
        let space = sizes.space();
        Self {
            lines: space.lines,
            free: new_block_room(space.bytes) - space.bytes,
            sizes: LineSizes::Known(sizes),
        }
    }

    /// Changes the lines of a block whose sizes are known.
    fn edit(&mut self, change: impl FnOnce(&mut Sizes)) {
        if let LineSizes::Known(sizes) = &mut self.sizes {
            let room = self.free + sizes.space().bytes;
            change(sizes);
            let space = sizes.space();
            self.lines = space.lines;
            self.free = room - space.bytes;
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
    /// `counted` unless nvim would not count deleted text at that moment.
    Replace {
        line: u32,
        size: u32,
        counted: bool,
    },
    Insert {
        after: u32,
        size: u32,
    },
    Delete {
        first: u32,
        count: u32,
    },
}

struct Blocks(SumTree<DataBlock>);

impl Blocks {
    /// The block of a line and the place of the line in it. The sizes of the block are known then.
    fn find(&mut self, line: u32, file: &mut impl FileLines) -> Option<(Path, usize)> {
        let (path, index) = self.0.find(|&lines| lines.into(), i64::from(line) - 1)?;
        let block = self.0.get(&path)?;
        if let LineSizes::File(first) = block.sizes {
            let sizes = Sizes::new(&file.sizes(first, block.lines));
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
            self.0
                .splice(&path, 0, [DataBlock::new(Sizes::new(&[size]))]);
            return Some(());
        }
        let mut moved = Sizes::default();
        self.0.update(&path, |block| {
            block.edit(|sizes| moved = sizes.split_off(at));
        })?;
        let free = self.0.get(&path)?.free;
        if moved.space().lines > 0 && free >= needed {
            self.0
                .update(&path, |block| block.edit(|sizes| sizes.insert(at, size)))?;
        } else {
            moved.insert(0, size);
        }
        self.0.splice(&path.behind(), 0, [DataBlock::new(moved)]);
        Some(())
    }

    /// Applies the edits that go on with inserting lines behind `last`, the line inserted last, as
    /// long as its block has room: many lines often come at once, and only the first one of a block
    /// has to be looked up.
    fn insert_more(
        &mut self,
        mut last: u32,
        edits: &mut Peekable<impl Iterator<Item = Edit>>,
        file: &mut impl FileLines,
    ) {
        if !matches!(edits.peek(), Some(Edit::Insert { after, .. }) if *after == last) {
            return;
        }
        let Some((path, index)) = self.find(last, file) else {
            return;
        };
        let mut free = self.0.get(&path).map_or(0, |block| block.free);
        let sizes: Vec<u32> = std::iter::from_fn(|| {
            let fits = |edit: &Edit| matches!(edit, Edit::Insert { after, size } if *after == last && size + INDEX_BYTES <= free);
            let Edit::Insert { size, .. } = edits.next_if(fits)? else {
                return None;
            };
            last += 1;
            free -= size + INDEX_BYTES;
            Some(size)
        })
        .collect();
        self.0.update(&path, |block| {
            block.edit(|known| known.insert_behind(index, &sizes));
        });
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
                    block.edit(|sizes| sizes.remove(index..index + here as usize));
                })?;
            }
            count -= here;
        }
        Some(())
    }

    /// `ml_flush_line`. The old size of the line if it had to leave its place in the block.
    fn replace(&mut self, line: u32, size: u32, file: &mut impl FileLines) -> Option<u32> {
        let (path, index) = self.find(line, file)?;
        let block = self.0.get(&path)?;
        let LineSizes::Known(sizes) = &block.sizes else {
            return None;
        };
        let old = sizes.get(index)?;
        if block.free + old >= size {
            self.0.update(&path, |block| {
                block.edit(|sizes| sizes.replace(index, size))
            })?;
            return None;
        }
        self.insert(line, size, file)?;
        self.delete(line, 1, file)?;
        Some(old)
    }

    /// Returns the old size of a replaced line that had to leave its place.
    fn apply(&mut self, edit: Edit, file: &mut impl FileLines) -> Option<u32> {
        match edit {
            Edit::Replace { line, size, .. } => return self.replace(line, size, file),
            Edit::Insert { after, size } => self.insert(after, size, file),
            Edit::Delete { first, count } => self.delete(first, count, file),
        };
        None
    }
}

/// Counted replacements that were made while nobody listened: `count` of them from number `first`
/// on. Whether nvim would have moved one of the lines, and counted its old size once more, is only
/// found out when somebody asks ([`BlockLayout::old_sizes`]).
#[repr(C, packed(4))] // An `UndoObject` stays as small as nvim's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Replacements {
    first: u64,
    count: u32,
}

impl Replacements {
    pub fn is_empty(self) -> bool {
        self.count == 0
    }
}

/// The blocks, which are only made when somebody listens. Until then the edits wait.
#[derive(Default)]
pub(super) struct BlockLayout {
    blocks: Option<Blocks>,
    /// Chunks of [`WAITING_CHUNK`] edits, and the edits behind them.
    waiting_chunks: Vec<Vec<Edit>>,
    waiting: Vec<Edit>,
    /// How many counted replacements had to wait so far, and how many of them were applied.
    replaced: u64,
    applied: u64,
    /// The numbers of the replacements that moved a line, ascending, and the old sizes.
    moved: Vec<(u64, u32)>,
    /// The first replacement that each [`DeletedText`] count has left open.
    counted_from: [u64; 2],
}

impl BlockLayout {
    /// Leaves the edit for later. True if too many wait now, see [`Self::apply_waiting`].
    #[inline]
    pub(super) fn wait(&mut self, edit: Edit) -> bool {
        match edit {
            Edit::Replace { counted, .. } => self.replaced += u64::from(counted),
            // Many lines are often deleted one by one.
            Edit::Delete { first, count } => {
                if let Some(Edit::Delete {
                    first: last_first,
                    count: last_count,
                }) = self.waiting.last_mut()
                    && *last_first == first
                {
                    *last_count += count;
                    return false;
                }
            }
            Edit::Insert { .. } => {}
        }
        if self.waiting.len() == self.waiting.capacity() {
            return self.wait_in_new_chunk(edit);
        }
        self.waiting.push(edit);
        false
    }

    #[cold]
    fn wait_in_new_chunk(&mut self, edit: Edit) -> bool {
        let mut chunk = Vec::with_capacity(WAITING_CHUNK);
        chunk.push(edit);
        let full = std::mem::replace(&mut self.waiting, chunk);
        if !full.is_empty() {
            self.waiting_chunks.push(full);
        }
        self.waiting_chunks.len() >= WAITING_CHUNKS_MAX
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
        let chunks = std::mem::take(&mut self.waiting_chunks);
        let last = std::mem::take(&mut self.waiting);
        let mut edits = chunks.into_iter().flatten().chain(last).peekable();
        while let Some(edit) = edits.next() {
            let old = blocks.apply(edit, file);
            if let Edit::Insert { after, .. } = edit {
                blocks.insert_more(after + 1, &mut edits, file);
            }
            if let Edit::Replace { counted: true, .. } = edit {
                self.moved.extend(old.map(|old| (self.applied, old)));
                self.applied += 1;
            }
        }
        blocks
    }

    /// Applies the edit now. True if it replaces a line by one that does not fit the block.
    pub(super) fn apply(&mut self, edit: Edit, file: &mut impl FileLines) -> bool {
        self.catch_up(file).apply(edit, file).is_some()
    }

    /// The replacements that `text` has left open, if it has left any.
    pub(super) fn uncounted(&self, text: DeletedText) -> Replacements {
        let first = self.counted_from[text as usize];
        Replacements {
            first,
            count: (self.replaced - first).try_into().unwrap_or(u32::MAX),
        }
    }

    /// The next replacement is the first that these counts leave open, see [`DeletedText`].
    #[inline]
    pub(super) fn leave_open(&mut self, texts: [bool; 2]) {
        for (from, opens) in self.counted_from.iter_mut().zip(texts) {
            if opens {
                *from = self.replaced;
            }
        }
    }

    /// The old sizes of the replaced lines that had to leave their block, summed up.
    pub(super) fn old_sizes(&mut self, of: Replacements, file: &mut impl FileLines) -> usize {
        let end = of.first + u64::from(of.count);
        if self.applied < end {
            self.catch_up(file);
        }
        let from = self.moved.partition_point(|&(number, _)| number < of.first);
        self.moved[from..]
            .iter()
            .take_while(|&&(number, _)| number < end)
            .map(|&(_, old)| old as usize)
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Text(Vec<u32>);

    impl FileLines for Text {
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

    fn all(blocks: &mut Blocks, file: &mut Text) -> Vec<(u32, Vec<u32>)> {
        let mut out = Vec::new();
        let mut line = 1;
        while line <= blocks.0.total() {
            let (path, index) = blocks.find(line, file).expect("a block");
            assert_eq!(index, 0);
            let block = blocks.0.get(&path).expect("a block");
            let LineSizes::Known(sizes) = &block.sizes else {
                panic!("the sizes are known after find()");
            };
            assert_eq!(block.lines, sizes.space().lines);
            line += block.lines;
            out.push((block.free, sizes.to_vec()));
        }
        out
    }

    #[test]
    fn loading_is_appending_in_front_of_the_empty_line() {
        let mut seed = 9;
        for count in (0..60).chain([5_000]) {
            let mut file = Text(random_sizes(&mut seed, count));
            let mut appended = Blocks(SumTree::new(vec![DataBlock::new(Sizes::new(&[1]))]));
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
        let mut file = Text(random_sizes(&mut seed, 3_000));
        let (mut late, mut early) = (BlockLayout::default(), BlockLayout::default());
        let mut lines = 3_001;
        let mut replacements = Vec::new();
        let mut last_line = 1;
        for (round, size) in random_sizes(&mut seed, 4_000).into_iter().enumerate() {
            // Now and then the line behind a deleted one follows.
            let line = match round % 16 {
                4 => last_line.min(lines),
                _ => 1 + (round as u32 * 7_919) % lines,
            };
            last_line = line;
            let edit = match if round % 16 == 4 { 3 } else { round % 4 } {
                0 | 1 => Edit::Replace {
                    line,
                    size,
                    counted: true,
                },
                2 => {
                    // Some go on behind the line inserted before.
                    let runs = if round % 64 == 2 { 900 } else { 3 };
                    for after in line - 1..line + runs {
                        let edit = Edit::Insert {
                            after,
                            size: 1 + size % 300,
                        };
                        assert!(!late.wait(edit));
                        early.catch_up(&mut file).apply(edit, &mut file);
                        lines += 1;
                    }
                    Edit::Insert {
                        after: line - 1,
                        size,
                    }
                }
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
            late.leave_open([true; 2]);
            assert!(!late.wait(edit));
            let old = early.catch_up(&mut file).apply(edit, &mut file);
            match edit {
                Edit::Replace { .. } => {
                    replacements.push((late.uncounted(DeletedText::Extmarks), old));
                }
                _ => assert!(late.uncounted(DeletedText::Extmarks).is_empty()),
            }
        }
        // Every replacement that had to wait knows the old size it should have counted.
        assert!(replacements.iter().any(|(_, old)| old.is_some()));
        for (replacement, old) in replacements {
            let found = late.old_sizes(replacement, &mut file);
            assert_eq!(found, old.unwrap_or(0) as usize);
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
        let mut file = Text(vec![1000; 3]);
        let mut layout = BlockLayout::default();
        let mut replace = |line, size| {
            let counted = true;
            let edit = Edit::Replace {
                line,
                size,
                counted,
            };
            layout.apply(edit, &mut file)
        };
        assert!(!replace(2, 1500));
        assert!(!replace(2, 900));
        assert!(replace(2, 2500));
        // It has a block of its own now, with the lines behind it.
        assert!(!replace(2, 3000));
        assert!(!replace(1, 3000));
    }
}
