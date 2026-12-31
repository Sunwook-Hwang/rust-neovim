//! Byte offsets of the lines of a memline.
//!
//! The lines of a buffer are cut into chunks of up to [`CHUNK_MAX`] lines. Per chunk the number of
//! lines and bytes is kept, and a Fenwick tree over the chunks answers "how much text is in front
//! of this line/byte" in O(log chunks). A change inside a chunk costs O(log chunks) too. A chunk
//! is split or merged at most once per about [`CHUNK_HALF`] changed lines, which rebuilds the tree
//! behind it.
use core::ops::{Add, AddAssign, Sub, SubAssign};

/// A chunk of this many lines is split.
pub const CHUNK_MAX: i32 = 800;
/// Lines in the first half of a split chunk; two chunks that fit in this are merged.
pub const CHUNK_HALF: i32 = 400;

/// An amount of text. Every line counts its bytes and one for the line break.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Extent {
    pub lines: i32,
    pub bytes: i64,
}

impl Extent {
    pub const fn new(lines: i32, bytes: i64) -> Self {
        Self { lines, bytes }
    }
}

impl Add for Extent {
    type Output = Self;
    #[inline]
    fn add(self, other: Self) -> Self {
        Self::new(self.lines + other.lines, self.bytes + other.bytes)
    }
}

impl Sub for Extent {
    type Output = Self;
    #[inline]
    fn sub(self, other: Self) -> Self {
        Self::new(self.lines - other.lines, self.bytes - other.bytes)
    }
}

impl AddAssign for Extent {
    #[inline]
    fn add_assign(&mut self, other: Self) {
        *self = *self + other;
    }
}

impl SubAssign for Extent {
    #[inline]
    fn sub_assign(&mut self, other: Self) {
        *self = *self - other;
    }
}

/// A chunk of an index and the text in front of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Located {
    pub index: usize,
    pub before: Extent,
    pub chunk: Extent,
}

impl Located {
    /// Number of the first line behind the chunk.
    pub fn next_line(&self) -> i32 {
        self.before.lines + self.chunk.lines + 1
    }
}

/// See the module documentation. There is always at least one chunk.
pub struct ChunkIndex {
    chunks: Vec<Extent>,
    /// Fenwick tree: `sums[i]` is the total of `chunks[i & (i + 1)..=i]`.
    sums: Vec<Extent>,
    /// The chunk [`Self::locate`] found last and the text in front of it. Changes go through
    /// `locate` first, so nothing in front of this chunk changes while it is remembered.
    cursor: (usize, Extent),
    /// Text in front of a line that a lookup went through. It is dropped by a change in front
    /// of that line.
    mark: Option<Extent>,
}

impl ChunkIndex {
    pub fn new(text: Extent) -> Self {
        Self {
            chunks: vec![text],
            sums: vec![text],
            cursor: (0, Extent::default()),
            mark: None,
        }
    }

    /// Finds the chunk that holds `line`; a line behind the text belongs to the last chunk.
    pub fn locate(&mut self, line: i32) -> Located {
        let (mut index, mut before) = self.cursor;
        let mut chunk = self.chunks[index];
        if line > before.lines && line > before.lines + chunk.lines && index + 1 < self.chunks.len()
        {
            // Often the text is walked forward.
            index += 1;
            before += chunk;
            chunk = self.chunks[index];
        }
        if line <= before.lines
            || (line > before.lines + chunk.lines && index + 1 < self.chunks.len())
        {
            (index, before) = self.descend(|text| text.lines < line);
            chunk = self.chunks[index];
        }
        self.cursor = (index, before);
        Located {
            index,
            before,
            chunk,
        }
    }

    /// The largest remembered or summed up piece of text that ends in front of line `line`.
    pub fn text_before_line(&mut self, line: i32) -> Extent {
        let before = self.locate(line).before;
        match self.mark {
            Some(mark) if mark.lines < line && mark.lines > before.lines => mark,
            _ => before,
        }
    }

    /// The largest remembered or summed up piece of text of less than `offset` bytes, when every
    /// line break counts for `eol_extra` more bytes.
    pub fn text_before_byte(&self, offset: i64, eol_extra: i64) -> Extent {
        let in_front =
            |text: Extent| offset > text.bytes + i64::from(text.lines).wrapping_mul(eol_extra);
        let (_, before) = self.descend(in_front);
        match self.mark {
            Some(mark) if in_front(mark) && mark.lines > before.lines => mark,
            _ => before,
        }
    }

    /// Remembers `text`, all the text in front of a line, for the lookups that follow.
    pub fn set_mark(&mut self, text: Extent) {
        self.mark = Some(text);
    }

    /// Counts a new line `line` of `bytes` bytes; returns the chunk that got it.
    pub fn add_line(&mut self, line: i32, bytes: i32) -> Located {
        self.change(line, Extent::new(1, i64::from(bytes)))
    }

    /// Counts `text`, a block of new lines, at the end.
    pub fn append(&mut self, text: Extent) {
        let last = self.chunks.len() - 1;
        if self.chunks[last].lines < CHUNK_HALF {
            self.change(i32::MAX, text);
        } else {
            self.chunks.push(text);
            self.rebuild_from(last + 1);
        }
    }

    /// Counts `bytes` more (or less) bytes in line `line`.
    pub fn resize_line(&mut self, line: i32, bytes: i32) {
        self.change(line, Extent::new(0, i64::from(bytes)));
    }

    /// Takes out `text`, which starts at `line` and does not go past the chunk of that line.
    pub fn remove(&mut self, line: i32, text: Extent) {
        let index = self.change(line, Extent::default() - text).index;
        self.merge_small(index);
    }

    /// Cuts chunk `index` in two, `first` being the text that stays.
    pub fn split(&mut self, index: usize, first: Extent) {
        let rest = self.chunks[index] - first;
        self.chunks[index] = first;
        self.chunks.insert(index + 1, rest);
        self.rebuild_from(index);
    }

    /// Total lines and stored bytes across all chunks, in O(log chunks).
    pub fn total(&self) -> Extent {
        let mut sum = Extent::default();
        let mut end = self.chunks.len();
        while end > 0 {
            sum += self.sums[end - 1];
            end &= end - 1;
        }
        sum
    }

    pub fn is_last(&self, index: usize) -> bool {
        index + 1 == self.chunks.len()
    }

    fn change(&mut self, line: i32, delta: Extent) -> Located {
        let mut at = self.locate(line);
        if self.mark.is_some_and(|mark| mark.lines >= line) {
            self.mark = None;
        }
        at.chunk += delta;
        self.chunks[at.index] = at.chunk;
        let mut node = at.index;
        while let Some(sum) = self.sums.get_mut(node) {
            *sum += delta;
            node |= node + 1;
        }
        at
    }

    /// Merges chunk `index`, which lost lines, with a neighbour when it became small.
    fn merge_small(&mut self, index: usize) {
        let lines = self.chunks[index].lines;
        let fits = |other: Option<&Extent>| other.is_some_and(|c| lines + c.lines <= CHUNK_HALF);
        let first = if fits(self.chunks.get(index + 1)) {
            index
        } else if index == 0 {
            if lines > 0 || self.chunks.len() == 1 {
                return;
            }
            0
        } else if lines <= 10 || fits(self.chunks.get(index - 1)) {
            index - 1
        } else {
            return;
        };
        let second = self.chunks.remove(first + 1);
        self.chunks[first] += second;
        self.cursor = (0, Extent::default());
        self.rebuild_from(first);
    }

    /// Recomputes the tree nodes from `from` on, after chunks from there on were replaced.
    fn rebuild_from(&mut self, from: usize) {
        self.sums.resize(self.chunks.len(), Extent::default());
        for node in from..self.chunks.len() {
            let mut sum = self.chunks[node];
            let mut end = node;
            while end > node & (node + 1) {
                sum += self.sums[end - 1];
                end &= end - 1;
            }
            self.sums[node] = sum;
        }
    }

    /// Finds the first chunk, or else the last one, for which `in_front` does not hold for the
    /// text up to its end. `in_front` must not become true again for more text.
    fn descend(&self, in_front: impl Fn(Extent) -> bool) -> (usize, Extent) {
        let count = self.chunks.len();
        let mut index = 0;
        let mut before = Extent::default();
        let mut step = 1 << count.ilog2();
        while step > 0 {
            // The last chunk is never passed.
            if index + step < count {
                let text = before + self.sums[index + step - 1];
                if in_front(text) {
                    index += step;
                    before = text;
                }
            }
            step >>= 1;
        }
        (index, before)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Deterministic pseudo random numbers.
    struct Random(u64);
    impl Random {
        fn below(&mut self, limit: usize) -> usize {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (self.0 >> 33) as usize % limit.max(1)
        }
    }

    fn total(lines: &[i32]) -> Extent {
        Extent::new(
            lines.len() as i32,
            lines.iter().map(|&b| i64::from(b)).sum(),
        )
    }

    /// What `update_chunk` does for an added line, with the sizes at hand.
    fn add(index: &mut ChunkIndex, lines: &mut Vec<i32>, line: usize, bytes: i32) {
        lines.insert(line - 1, bytes);
        let at = index.add_line(line as i32, bytes);
        if at.chunk.lines >= CHUNK_MAX {
            let start = at.before.lines as usize;
            index.split(at.index, total(&lines[start..start + CHUNK_HALF as usize]));
        } else if at.chunk.lines >= CHUNK_HALF && index.is_last(at.index) && line == lines.len() {
            index.split(at.index, at.chunk);
        }
    }

    /// Compares every kind of lookup with a walk over `lines`.
    fn check(index: &mut ChunkIndex, lines: &[i32], line: usize) {
        assert_eq!(
            index
                .chunks
                .iter()
                .fold(Extent::default(), |sum, &c| sum + c),
            total(lines)
        );
        assert_eq!(index.total(), total(lines));
        let at = index.locate(line as i32);
        assert_eq!(at.before, total(&lines[..at.before.lines as usize]));
        assert!(at.before.lines < line as i32);
        assert!(line as i32 <= at.before.lines + at.chunk.lines || index.is_last(at.index));
        let near = index.text_before_line(line as i32);
        assert!(near.lines >= at.before.lines && near.lines < line as i32);
        assert_eq!(near, total(&lines[..near.lines as usize]));
        for eol_extra in [0, 1] {
            let text = total(&lines[..line]);
            let offset = text.bytes + i64::from(text.lines) * eol_extra;
            let near = index.text_before_byte(offset, eol_extra);
            assert!(near.bytes + i64::from(near.lines) * eol_extra < offset);
            assert_eq!(near, total(&lines[..near.lines as usize]));
        }
        index.set_mark(total(&lines[..line - 1]));
    }

    #[test]
    fn random_changes_match_a_walk_over_the_lines() {
        let mut random = Random(7);
        let mut lines = vec![1];
        let mut index = ChunkIndex::new(Extent::new(1, 1));
        for round in 0..12 {
            // Grow and shrink at the head, in the middle, at the end and all over.
            let grow = round % 3 != 2;
            let place = round % 4;
            for _ in 0..1500 {
                let count = lines.len();
                let line = match place {
                    0 => 1,
                    1 => count / 2 + 1,
                    2 => count,
                    _ => 1 + random.below(count),
                };
                if grow {
                    let line = if place == 2 { count + 1 } else { line };
                    add(&mut index, &mut lines, line, 1 + random.below(90) as i32);
                } else if count > 1 {
                    let left = index.locate(line as i32).next_line() - line as i32;
                    let few = 1 + random.below(left.clamp(1, 5) as usize);
                    let few = few.min(count - line + 1).min(count - 1);
                    let removed: Vec<i32> = lines.drain(line - 1..line - 1 + few).collect();
                    index.remove(line as i32, total(&removed));
                }
                let line = 1 + random.below(lines.len());
                let bytes = 1 + random.below(90) as i32;
                index.resize_line(line as i32, bytes - lines[line - 1]);
                lines[line - 1] = bytes;
                let near = (line + random.below(3)).min(lines.len());
                check(&mut index, &lines, near);
            }
        }
        let last = lines.len();
        check(&mut index, &lines, last);
    }

    #[test]
    fn number_of_chunks_follows_the_number_of_lines() {
        let mut lines = vec![1];
        let mut index = ChunkIndex::new(Extent::new(1, 1));
        for _ in 0..40_000 {
            let line = lines.len() / 2 + 1;
            add(&mut index, &mut lines, line, 5);
        }
        assert!((50..=110).contains(&index.chunks.len()));
        for count in 1..200 {
            let block = vec![count; count as usize];
            index.append(total(&block));
            lines.extend(block);
            let last = lines.len();
            check(&mut index, &lines, last);
        }
        assert!((90..=200).contains(&index.chunks.len()));
        while lines.len() > 1 {
            index.remove(1, total(&[lines.remove(0)]));
        }
        assert!(index.chunks.len() <= 2);
    }

    #[test]
    fn a_mark_survives_only_changes_behind_it() {
        let mut index = ChunkIndex::new(Extent::new(300, 3000));
        index.set_mark(Extent::new(100, 900));
        assert_eq!(index.text_before_line(101), Extent::new(100, 900));
        assert_eq!(index.text_before_line(100), Extent::default());
        index.resize_line(101, 7);
        assert_eq!(index.text_before_line(200), Extent::new(100, 900));
        index.resize_line(100, 7);
        assert_eq!(index.text_before_line(200), Extent::default());
    }

    #[test]
    fn the_only_chunk_stays_when_its_lines_go() {
        let mut index = ChunkIndex::new(Extent::new(1, 4));
        index.remove(1, Extent::new(1, 4));
        assert_eq!(index.add_line(1, 9).chunk, Extent::new(1, 9));
        assert_eq!(index.total(), Extent::new(1, 9));
    }

    #[test]
    fn total_matches_exact_sum_across_chunk_counts() {
        let mut index = ChunkIndex::new(Extent::new(400, 12_345));
        let mut expected = Extent::new(400, 12_345);
        assert_eq!(index.total(), expected);
        for k in 2..=25 {
            let ext = Extent::new(400, i64::from(k) * 1_000 + 7);
            index.append(ext);
            expected += ext;
            assert_eq!(index.total(), expected);
        }
    }
}
