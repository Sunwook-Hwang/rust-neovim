//! The text of a `LargeFileStore` in its swap file, in the format `:recover` of nvim reads.
//!
//! A pointer entry with a negative block number means "these lines are still in the original file".
//! Unmodified spans become such entries; edited lines become data blocks. If the original can no
//! longer be trusted (it changed on disk, or `:w` is about to overwrite it), `embed` puts every
//! line into data blocks, as `ml_preserve()` does.
//!
//! The swap tree mirrors the span tree: root block 1, then a node per node of the span tree.
//! What changed is written to free blocks, never over the blocks the root on disk refers to, and
//! the root is written last. A process killed at any point therefore leaves the previous image or
//! the new one. One edit costs one data run and the nodes above it.

use super::{BLOCK_LINES, LargeFileStore, LineSpan};
use crate::memline::{DATA, DATA_HEADER_BYTES, Entry, POINTER, POINTER_HEADER_BYTES};
use crate::sum_tree::{Kids, Node};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::File;
use std::os::unix::fs::FileExt;
use std::path::Path;
use std::rc::Rc;

/// Block 0 is the header and block 1 the root; the image allocates from here on.
const FIRST_FREE_BLOCK: i64 = 2;
const ROOT_BLOCK: i64 = 1;
/// A data run is closed once it holds this much text, so that one edit rewrites little.
const RUN_BYTES: u64 = 16 * 1024;
/// Embedded original text is cut at multiples of this many lines, whatever spans surround it, so
/// an edit leaves the other runs as they are.
const EMBED_LINES: u32 = BLOCK_LINES * 8;
/// Text written per [`LargeFileStore::sync_swap_step`].
const STEP_BYTES: u64 = 4 * 1024 * 1024;
const ENTRY_BYTES: usize = size_of::<Entry>();

type Retired = Rc<RefCell<Vec<(i64, u32)>>>;

/// Blocks of the swap file. Dropping the run retires it; it is reused only after the next root
/// write, because the root on disk may still refer to it.
struct BlockRun {
    first: i64,
    pages: u32,
    retired: Retired,
}

impl Drop for BlockRun {
    fn drop(&mut self) {
        self.retired.borrow_mut().push((self.first, self.pages));
    }
}

/// Free blocks of the swap file, with adjacent free runs merged.
struct BlockPool {
    end: i64,
    by_start: BTreeMap<i64, u32>,
    by_size: BTreeSet<(u32, i64)>,
    retired: Retired,
}

impl BlockPool {
    fn new() -> Self {
        Self {
            end: FIRST_FREE_BLOCK,
            by_start: BTreeMap::new(),
            by_size: BTreeSet::new(),
            retired: Retired::default(),
        }
    }

    fn allocate(&mut self, pages: u32) -> BlockRun {
        let fit = self.by_size.range((pages, 0)..).next().copied();
        let first = if let Some((size, first)) = fit {
            self.by_size.remove(&(size, first));
            self.by_start.remove(&first);
            if size > pages {
                self.insert_free(first + i64::from(pages), size - pages);
            }
            first
        } else {
            let first = self.end;
            self.end += i64::from(pages);
            first
        };
        BlockRun {
            first,
            pages,
            retired: Rc::clone(&self.retired),
        }
    }

    fn insert_free(&mut self, first: i64, pages: u32) {
        self.by_start.insert(first, pages);
        self.by_size.insert((pages, first));
    }

    fn release(&mut self, mut first: i64, mut pages: u32) {
        if let Some((&start, &size)) = self.by_start.range(..first).next_back()
            && start + i64::from(size) == first
        {
            self.by_start.remove(&start);
            self.by_size.remove(&(size, start));
            first = start;
            pages += size;
        }
        let after = first + i64::from(pages);
        if let Some(size) = self.by_start.remove(&after) {
            self.by_size.remove(&(size, after));
            pages += size;
        }
        self.insert_free(first, pages);
    }

    fn reuse_retired(&mut self) {
        for (first, pages) in self.retired.take() {
            self.release(first, pages);
        }
    }
}

/// Identifies text that never changes: an `OwnedPage` version, or lines of the snapshot.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Piece {
    Page(u64),
    Original { start: u32, count: u32 },
}

struct DataRun {
    blocks: BlockRun,
    lines: i32,
}

/// What the swap file holds for one node of the span tree.
#[derive(Default)]
pub(super) struct SpanImage {
    /// The data blocks of the spans; empty for a node above other nodes.
    runs: HashMap<Vec<Piece>, DataRun>,
    /// Held so that the blocks are retired when the image is replaced.
    _nodes: Vec<BlockRun>,
    entry: Option<Entry>,
}

pub(super) struct SwapImage {
    /// The swap file, opened by name on the first write and again after a failed one.
    file: Option<File>,
    pool: BlockPool,
    root_nodes: Vec<BlockRun>,
    /// The original file is not usable for recovery: every line must be in the swap file.
    embed: bool,
}

impl SwapImage {
    pub(super) fn new() -> Self {
        Self {
            file: None,
            pool: BlockPool::new(),
            root_nodes: Vec::new(),
            embed: false,
        }
    }
}

/// Progress of bringing the swap file up to date.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SwapStep {
    /// More text has to be written; the previous image is still the valid one.
    More,
    /// The swap file describes the buffer text exactly. Holds the number of blocks in the file.
    Done(i64),
    /// The swap file could not be written, or the text could not be read back.
    Failed,
}

/// Lines collected for one data run.
#[derive(Default)]
struct Lines {
    text: Vec<u8>,
    ends: Vec<usize>,
}

impl Lines {
    fn push(&mut self, line: &[u8]) {
        self.text.extend_from_slice(line);
        self.ends.push(self.text.len());
    }

    /// Encodes a `DataBlock`: the index table grows up, the NUL-terminated text grows down.
    fn encode(&self, page: usize) -> Option<(Vec<u8>, u32)> {
        let count = self.ends.len();
        let index_end = DATA_HEADER_BYTES + count * size_of::<u32>();
        let used = index_end + self.text.len() + count;
        let pages = used.div_ceil(page);
        let size = pages * page;
        // The top bit of an index is the mark of `:global`.
        if size > i32::MAX as usize {
            return None;
        }
        let mut block = vec![0u8; size];
        let mut at = size;
        let mut from = 0;
        for (i, &end) in self.ends.iter().enumerate() {
            let line = &self.text[from..end];
            at -= line.len() + 1;
            block[at..at + line.len()].copy_from_slice(line);
            let slot = DATA_HEADER_BYTES + i * size_of::<u32>();
            block[slot..slot + 4].copy_from_slice(&(at as u32).to_ne_bytes());
            from = end;
        }
        block[0..2].copy_from_slice(&DATA.to_ne_bytes());
        block[4..8].copy_from_slice(&((at - index_end) as u32).to_ne_bytes());
        block[8..12].copy_from_slice(&(at as u32).to_ne_bytes());
        block[12..16].copy_from_slice(&(size as u32).to_ne_bytes());
        block[16..24].copy_from_slice(&(count as i64).to_ne_bytes());
        Some((block, pages as u32))
    }
}

fn encode_node(entries: &[Entry], page: usize) -> Vec<u8> {
    let mut block = vec![0u8; page];
    block[0..2].copy_from_slice(&POINTER.to_ne_bytes());
    block[2..4].copy_from_slice(&(entries.len() as u16).to_ne_bytes());
    block[4..6].copy_from_slice(&(node_capacity(page) as u16).to_ne_bytes());
    let (slots, _) = block[POINTER_HEADER_BYTES..].as_chunks_mut::<ENTRY_BYTES>();
    for (slot, e) in slots.iter_mut().zip(entries) {
        slot[0..8].copy_from_slice(&e.number.to_ne_bytes());
        slot[8..12].copy_from_slice(&e.count.to_ne_bytes());
        slot[12..16].copy_from_slice(&e.old_line.to_ne_bytes());
        slot[16..20].copy_from_slice(&e.pages.to_ne_bytes());
    }
    block
}

fn node_capacity(page: usize) -> usize {
    ((page - POINTER_HEADER_BYTES) / ENTRY_BYTES).min(usize::from(u16::MAX))
}

/// One pass over changed nodes, writing to the swap file.
struct Writer<'a> {
    swap: &'a File,
    page: usize,
    pool: &'a mut BlockPool,
    store: &'a LargeFileStore,
    embed: bool,
    written: u64,
}

/// A run of lines as the swap file will describe it.
enum Planned {
    /// Lines recovery reads from the original file.
    Reference { start: u32, count: u32 },
    /// Lines in a data run, with the span each owned piece comes from.
    Data(Vec<(Piece, usize)>),
}

impl Writer<'_> {
    fn write(&mut self, bytes: &[u8], pages: u32) -> Option<BlockRun> {
        let run = self.pool.allocate(pages);
        let offset = run.first as u64 * self.page as u64;
        self.swap.write_all_at(bytes, offset).ok()?;
        self.written += bytes.len() as u64;
        Some(run)
    }

    /// Adds node levels above `entries` until at most `limit` entries are left.
    fn pack(
        &mut self,
        mut entries: Vec<Entry>,
        limit: usize,
        nodes: &mut Vec<BlockRun>,
    ) -> Option<Vec<Entry>> {
        while entries.len() > limit {
            let mut level = Vec::with_capacity(entries.len().div_ceil(node_capacity(self.page)));
            for part in entries.chunks(node_capacity(self.page)) {
                let run = self.write(&encode_node(part, self.page), 1)?;
                level.push(Entry {
                    number: run.first,
                    count: part.iter().map(|e| e.count).sum(),
                    old_line: 1,
                    pages: 1,
                });
                nodes.push(run);
            }
            entries = level;
        }
        Some(entries)
    }

    fn plan(&self, spans: &[LineSpan]) -> Vec<Planned> {
        let mut plan = Vec::new();
        let mut open: Vec<(Piece, usize)> = Vec::new();
        let mut bytes = 0u64;
        let close = |plan: &mut Vec<Planned>, open: &mut Vec<(Piece, usize)>, bytes: &mut u64| {
            if !open.is_empty() {
                plan.push(Planned::Data(std::mem::take(open)));
            }
            *bytes = 0;
        };
        for (si, span) in spans.iter().enumerate() {
            match span {
                &LineSpan::Owned {
                    page,
                    lines: 1..,
                    bytes: size,
                } => {
                    open.push((Piece::Page(self.store.pages.get(page).version), si));
                    bytes += size;
                }
                LineSpan::Owned { .. } | LineSpan::File { count: 0, .. } => {}
                LineSpan::File {
                    orig_start: start,
                    count,
                    byte_start,
                    byte_end,
                } => {
                    let (start, count) = (*start, *count);
                    let known = *byte_start != u64::MAX && *byte_end != u64::MAX;
                    if known && *byte_end - *byte_start < self.page as u64 {
                        // A short stretch between edits shares their block; a block of its own for
                        // each edit would make the swap file many times larger than the text.
                        open.push((Piece::Original { start, count }, si));
                        bytes += *byte_end - *byte_start;
                    } else if self.embed {
                        close(&mut plan, &mut open, &mut bytes);
                        let mut at = start;
                        while at < start + count {
                            let cut = ((at / EMBED_LINES + 1) * EMBED_LINES).min(start + count);
                            let piece = Piece::Original {
                                start: at,
                                count: cut - at,
                            };
                            plan.push(Planned::Data(vec![(piece, si)]));
                            at = cut;
                        }
                    } else {
                        close(&mut plan, &mut open, &mut bytes);
                        plan.push(Planned::Reference { start, count });
                    }
                }
            }
            if bytes >= RUN_BYTES {
                close(&mut plan, &mut open, &mut bytes);
            }
        }
        close(&mut plan, &mut open, &mut bytes);
        plan
    }

    fn write_data(&mut self, spans: &[LineSpan], pieces: &[(Piece, usize)]) -> Option<DataRun> {
        let mut lines = Lines::default();
        for (piece, si) in pieces {
            match (piece, &spans[*si]) {
                (Piece::Original { start, count }, _) => {
                    self.store
                        .for_each_original_line(*start, *count, |line| lines.push(line))?;
                }
                (Piece::Page(_), &LineSpan::Owned { page, .. }) => {
                    let page = self.store.pages.get(page);
                    for i in 0..page.len() {
                        let line = page.line_slice(i);
                        lines.push(line.strip_suffix(&[0]).unwrap_or(line));
                    }
                }
                (Piece::Page(_), LineSpan::File { .. }) => return None,
            }
        }
        let (block, pages) = lines.encode(self.page)?;
        Some(DataRun {
            blocks: self.write(&block, pages)?,
            lines: lines.ends.len() as i32,
        })
    }

    /// Returns whether the image is complete; if not, the step budget ran out. Runs written so far
    /// stay in the image and the next step continues after them.
    fn sync_spans(&mut self, spans: &[LineSpan], node_image: &mut SpanImage) -> Option<bool> {
        let mut image = std::mem::take(node_image);
        let plan = self.plan(spans);
        let mut runs = HashMap::with_capacity(plan.len());
        let mut entries = Vec::with_capacity(plan.len());
        for planned in &plan {
            let pieces = match planned {
                Planned::Reference { start, count } => {
                    entries.push(Entry {
                        number: -1,
                        count: *count as i32,
                        old_line: *start as i32 + 1,
                        pages: 1,
                    });
                    continue;
                }
                Planned::Data(pieces) => pieces,
            };
            let key: Vec<Piece> = pieces.iter().map(|(piece, _)| piece.clone()).collect();
            let run = match image.runs.remove(&key) {
                Some(run) => run,
                None if self.written >= STEP_BYTES => {
                    image.runs.extend(runs);
                    *node_image = image;
                    return Some(false);
                }
                None => self.write_data(spans, pieces)?,
            };
            entries.push(Entry {
                number: run.blocks.first,
                count: run.lines,
                old_line: 1,
                pages: run.blocks.pages as i32,
            });
            runs.insert(key, run);
        }
        let mut nodes = Vec::new();
        let entry = self.pack(entries, 1, &mut nodes)?.pop();
        *node_image = SpanImage {
            runs,
            _nodes: nodes,
            entry,
        };
        Some(true)
    }

    /// Brings the image of a node up to date. Returns whether it is complete.
    fn sync_node(&mut self, node: &mut Node<LineSpan>) -> Option<bool> {
        if !node.changed {
            return Some(true);
        }
        if self.written >= STEP_BYTES {
            return Some(false);
        }
        match &mut node.kids {
            Kids::Items(spans) => {
                if !self.sync_spans(spans, &mut node.note)? {
                    return Some(false);
                }
            }
            Kids::Nodes(below) => {
                let Some(entries) = self.sync_nodes(below)? else {
                    return Some(false);
                };
                let mut nodes = Vec::new();
                let entry = self.pack(entries, 1, &mut nodes)?.pop();
                node.note = SpanImage {
                    runs: HashMap::new(),
                    _nodes: nodes,
                    entry,
                };
            }
        }
        node.changed = false;
        Some(true)
    }

    /// The entries of `nodes`, or `Some(None)` if the step budget ran out.
    fn sync_nodes(&mut self, nodes: &mut [Node<LineSpan>]) -> Option<Option<Vec<Entry>>> {
        let mut entries = Vec::with_capacity(nodes.len());
        for node in nodes {
            if !self.sync_node(node)? {
                return Some(None);
            }
            entries.extend(node.note.entry);
        }
        Some(Some(entries))
    }

    fn sync_root(
        &mut self,
        root: &mut Node<LineSpan>,
        root_nodes: &mut Vec<BlockRun>,
    ) -> Option<bool> {
        let entries = match &mut root.kids {
            Kids::Nodes(below) => self.sync_nodes(below)?,
            Kids::Items(spans) => self
                .sync_spans(spans, &mut root.note)?
                .then(|| root.note.entry.into_iter().collect()),
        };
        let Some(entries) = entries else {
            return Some(false);
        };
        let mut nodes = Vec::new();
        let entries = self.pack(entries, node_capacity(self.page), &mut nodes)?;
        self.swap
            .write_all_at(
                &encode_node(&entries, self.page),
                ROOT_BLOCK as u64 * self.page as u64,
            )
            .ok()?;
        *root_nodes = nodes;
        root.changed = false;
        Some(true)
    }
}

impl LargeFileStore {
    /// Whether recovery would still read lines from the original file.
    pub(super) fn swap_needs_original(&self) -> bool {
        !self.swap.embed
    }

    /// Forgets the image: the buffer has a new, empty swap file.
    pub(super) fn reset_swap(&mut self) {
        self.swap = SwapImage::new();
        self.spans.for_each_node(|node| {
            node.note = SpanImage::default();
            node.changed = true;
        });
    }

    /// Writes up to about `STEP_BYTES` of what changed since the last complete image.
    ///
    /// Costs O(log spans + changed text). Once `embed` was given it stays in force: the original
    /// stays unusable.
    pub(super) fn sync_swap_step(&mut self, swap: &Path, page: usize, embed: bool) -> SwapStep {
        if embed && !self.swap.embed {
            self.swap.embed = true;
            self.spans.for_each_node(|node| node.changed = true);
        }
        if !self.spans.root().changed {
            return SwapStep::Done(self.swap.pool.end);
        }
        let file = match self.swap.file.take() {
            Some(file) => file,
            None => match File::options().write(true).open(swap) {
                Ok(file) => file,
                Err(_) => return SwapStep::Failed,
            },
        };
        let mut spans = std::mem::take(&mut self.spans);
        let mut image = std::mem::replace(&mut self.swap, SwapImage::new());
        let done = Writer {
            swap: &file,
            page,
            embed: image.embed,
            pool: &mut image.pool,
            store: self,
            written: 0,
        }
        .sync_root(spans.root_mut(), &mut image.root_nodes);
        if done == Some(true) {
            image.pool.reuse_retired();
        }
        image.file = done.is_some().then_some(file);
        let end = image.pool.end;
        self.spans = spans;
        self.swap = image;
        match done {
            Some(true) => SwapStep::Done(end),
            Some(false) => SwapStep::More,
            None => SwapStep::Failed,
        }
    }

    /// Passes snapshot lines `start..start + count` to `line`, without their line ends.
    fn for_each_original_line(
        &self,
        start: u32,
        count: u32,
        mut line: impl FnMut(&[u8]),
    ) -> Option<()> {
        let from = self.orig_line_byte_offset(start)?;
        let to = self.orig_line_byte_offset(start + count)?;
        let mut text = vec![0u8; to.checked_sub(from)? as usize];
        if super::read_at_exact_or_eof(&self.file, &mut text, from)? != text.len() {
            return None;
        }
        let mut at = 0;
        let mut seen = 0;
        for nl in memchr::memchr_iter(b'\n', &text) {
            let raw = &text[at..nl];
            line(if self.is_dos {
                raw.strip_suffix(b"\r").unwrap_or(raw)
            } else {
                raw
            });
            at = nl + 1;
            seen += 1;
        }
        (seen == count).then_some(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::index_fd_streaming;
    use super::*;
    use std::os::fd::AsRawFd;

    const PAGE: usize = 4096;

    struct Swap {
        file: File,
        path: std::path::PathBuf,
    }

    struct Scratch(std::path::PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("rvim-swap-image-{}-{name}", std::process::id()));
            std::fs::create_dir_all(&dir).expect("scratch directory");
            Self(dir)
        }

        fn swap(&self) -> Swap {
            let path = self.0.join("swap");
            std::fs::write(&path, []).expect("swap file");
            Swap {
                file: File::open(&path).expect("swap file"),
                path,
            }
        }

        fn store(&self, original: &[String]) -> LargeFileStore {
            let path = self.0.join("original");
            let text: String = original.iter().map(|l| format!("{l}\n")).collect();
            std::fs::write(&path, &text).expect("original file");
            let file = File::open(&path).expect("original file");
            let indexed = index_fd_streaming(file.as_raw_fd(), 0, text.len() as u64, false, false)
                .expect("indexed file");
            let mut store = LargeFileStore::from_indexed(1, indexed);
            store.delete_range(store.total_lines(), store.total_lines());
            store
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn u32_at(block: &[u8], at: usize) -> u32 {
        u32::from_ne_bytes(block[at..at + 4].try_into().expect("four bytes"))
    }

    fn i64_at(block: &[u8], at: usize) -> i64 {
        i64::from_ne_bytes(block[at..at + 8].try_into().expect("eight bytes"))
    }

    /// Reads the tree as `:recover` does. `original` is `None` if the original file is gone.
    fn recover(swap: &Swap, original: Option<&[String]>) -> Vec<String> {
        fn visit(
            swap: &File,
            number: i64,
            pages: usize,
            original: Option<&[String]>,
            out: &mut Vec<String>,
        ) {
            let mut block = vec![0u8; pages * PAGE];
            swap.read_exact_at(&mut block, number as u64 * PAGE as u64)
                .expect("block in file");
            let id = u16::from_ne_bytes([block[0], block[1]]);
            if id == DATA {
                let mut end = block.len();
                assert_eq!(u32_at(&block, 12) as usize, end);
                for i in 0..i64_at(&block, 16) as usize {
                    let start = u32_at(&block, DATA_HEADER_BYTES + i * 4) as usize;
                    assert_eq!(block[end - 1], 0);
                    out.push(String::from_utf8(block[start..end - 1].to_vec()).expect("text"));
                    end = start;
                }
                assert_eq!(u32_at(&block, 8) as usize, end);
                return;
            }
            assert_eq!(id, POINTER, "block {number}");
            for i in 0..usize::from(u16::from_ne_bytes([block[2], block[3]])) {
                let at = POINTER_HEADER_BYTES + i * ENTRY_BYTES;
                let count = u32_at(&block, at + 8) as usize;
                let before = out.len();
                if i64_at(&block, at) < 0 {
                    let first = u32_at(&block, at + 12) as usize - 1;
                    out.extend_from_slice(
                        &original.expect("entry of the original file")[first..first + count],
                    );
                } else {
                    let pages = u32_at(&block, at + 16) as usize;
                    visit(swap, i64_at(&block, at), pages, original, out);
                }
                assert_eq!(out.len() - before, count);
            }
        }
        let mut out = Vec::new();
        visit(&swap.file, ROOT_BLOCK, 1, original, &mut out);
        out
    }

    fn sync(store: &mut LargeFileStore, swap: &Swap, embed: bool) -> i64 {
        loop {
            match store.sync_swap_step(&swap.path, PAGE, embed) {
                SwapStep::Done(blocks) => return blocks,
                SwapStep::More => {}
                SwapStep::Failed => panic!("swap write failed"),
            }
        }
    }

    fn numbered(count: usize) -> Vec<String> {
        (0..count)
            .map(|i| format!("line {i} {}", "x".repeat(i * 7 % 90)))
            .collect()
    }

    #[test]
    fn image_equals_text_after_random_edits() {
        let scratch = Scratch::new("random");
        let original = numbered(30_000);
        let mut store = scratch.store(&original);
        let mut text = original.clone();
        let swap = scratch.swap();
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        let mut random = |below: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % below as u64) as usize
        };
        for round in 0..400 {
            for _ in 0..random(40) {
                let at = random(text.len());
                match random(100) {
                    0..=2 => {
                        let end = (at + random(100)).min(text.len() - 1);
                        store.delete_range(at as i32 + 1, end as i32 + 1);
                        text.drain(at..=end);
                    }
                    3..=45 => {
                        let new = "n".repeat(random(300));
                        store.insert_line(at as i32, format!("{new}\0").as_bytes());
                        text.insert(at, new);
                    }
                    _ => {
                        let new = "r".repeat(random(120));
                        store.replace_line(at as i32 + 1, format!("{new}\0").as_bytes());
                        text[at] = new;
                    }
                }
            }
            let embed = round >= 300;
            sync(&mut store, &swap, embed);
            assert!(recover(&swap, (!embed).then_some(&original[..])) == text);
        }
        let bytes = text.iter().map(|l| l.len() + 1).sum::<usize>();
        assert!(store.swap.pool.end as usize * PAGE < bytes * 4);
    }

    #[test]
    fn unfinished_sync_keeps_the_previous_image() {
        let scratch = Scratch::new("unfinished");
        let original = numbered(300_000);
        let mut store = scratch.store(&original);
        let swap = scratch.swap();
        sync(&mut store, &swap, false);
        let mut previous = original.clone();
        for round in 0..3 {
            let mut text = previous.clone();
            for (i, line) in text.iter_mut().enumerate() {
                *line = format!("{round} {line}");
                store.replace_line(i as i32 + 1, format!("{line}\0").as_bytes());
            }
            let mut steps = 0;
            while store.sync_swap_step(&swap.path, PAGE, false) == SwapStep::More {
                assert!(recover(&swap, Some(&original)) == previous);
                steps += 1;
            }
            assert!(steps > 1);
            assert!(recover(&swap, None) == text);
            previous = text;
        }
    }

    #[test]
    fn one_edit_writes_a_few_blocks() {
        let scratch = Scratch::new("cost");
        let mut store = scratch.store(&numbered(300_000));
        let swap = scratch.swap();
        let unmodified = sync(&mut store, &swap, false);
        assert_eq!(unmodified, FIRST_FREE_BLOCK);
        store.replace_line(150_000, b"edited\0");
        assert!(sync(&mut store, &swap, false) - unmodified <= 8);
        let embedded = sync(&mut store, &swap, true);
        store.replace_line(10, b"edited\0");
        assert!(sync(&mut store, &swap, true) - embedded <= 40);
    }

    #[test]
    fn scattered_edits_do_not_take_a_block_each() {
        let scratch = Scratch::new("scattered");
        let original = numbered(20_000);
        let bytes = original.iter().map(|l| l.len() + 1).sum::<usize>();
        let mut store = scratch.store(&original);
        for lnum in (1..=20_000).step_by(2) {
            store.replace_line(lnum, b"edited\0");
        }
        let blocks = sync(&mut store, &scratch.swap(), false) as usize;
        assert!(
            blocks * PAGE < bytes * 3,
            "{blocks} blocks for {bytes} bytes"
        );
    }
}
