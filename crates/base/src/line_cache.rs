//! `b_ml` of a buffer: the state of its lines (`memline_T`).
//!
//! The lines are in data blocks of one page (more for a longer line) below a tree of pointer blocks
//! with up to 170 entries each: 2 levels of them hold a million lines of 40 bytes. With `h` levels and
//! `b` entries in a pointer block the worst cases are, all without a cost that grows with the number
//! of lines:
//!
//! - get, in order or at random: at most `h` + 1 block visits. A pointer block costs one look at the
//!   block table, one check of its header and a pass over at most `b` entries, eight at a time; the
//!   data block costs one check. No text is copied, and the last way down is kept, so the next line is
//!   found in the locked block without any visit.
//! - replace: a get, and a move of the bytes in front of the line inside its page. A line that does
//!   not fit any more is an insert and a delete.
//! - insert at the head, in the middle or at the end, delete, and each line of an undo: a get that
//!   starts at the root, a move inside one page and `h` changed counts. A full block is split, which
//!   moves at most one page on each level; an empty one is freed.
//! - write and recover: one get for each line, which visits blocks only when the block changes.
//!
//! The one index with a part for each run of lines, the byte offsets in `chunks`, states its own
//! bounds in `chunk_index.rs`.
//!
//! **Who owns the text.** A line that was read is a [`LineText`]: a count of the page that has it and
//! a place in that page. The cache holds one, and so does everybody who keeps the line. A page
//! that somebody holds is never changed: [`Arc::make_mut`] copies it first. So that this does not
//! happen in ordinary work the cache lets go of a page before the page is changed
//! ([`Lines::change_block`]). A reader who looks at the line for one closure takes it out of the cache and
//! gives it back ([`Lines::lend`]), which counts nothing.
//!
//! **An edited line** is the only copy of what the user typed until it is flushed to its block. The
//! cache gives it up in three ways, each with a name of its own: [`Lines::begin_flush`] hands it out
//! as an [`EditedLine`] that has to be used, [`Lines::own`] and [`Lines::change_edited`] put a new text
//! of the same line in its place, and [`Lines::discard_line`] is for a buffer that is closed. Whatever
//! else shows or forgets a line leaves an edited one where it is. It has a cell of its own besides the
//! one that readers take the text from, so a reader never has the only copy.
//!
//! **What is borrowed.** The numbers are cells. The memfile, the way down the tree and the byte
//! offsets are lent to a closure that must not reach the editor: an error is a value that is reported
//! when the closure has ended.
use crate::chunk_index::ChunkIndex;
use crate::memfile::{Block, BlockId, MemFile, Page, TextTree};
use crate::records::Blank;
use core::cell::{Cell, RefCell};
use core::ops::{BitOr, Deref, Range};
use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// The bits of `ml_flags` that describe the locked block.
#[derive(Clone, Copy)]
pub struct CacheFlags(i32);

impl CacheFlags {
    /// `ML_LOCKED_DIRTY`: the locked block was changed.
    pub const BLOCK_DIRTY: Self = Self(4);
    /// `ML_LOCKED_POS`: the locked block needs a positive number.
    pub const BLOCK_POSITIVE: Self = Self(8);
    /// The locked block was changed and needs a positive number.
    pub const BLOCK_CHANGED: Self = Self(4 | 8);
}

impl BitOr for CacheFlags {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// `ML_EMPTY`: the buffer has no lines, its one empty line only stands in for them.
const NO_LINES: i32 = 1;
/// Byte-offset chunk tracking is disabled after an uncounted bulk edit or large-file flush.
const CHUNKS_DISABLED: i32 = 32;
/// `ML_LINE_DIRTY`: the cached line was edited and is nowhere else yet.
const EDITED: i32 = 2;
/// What [`Lines::shown`] is without a line. Nobody reads a line of this number.
const NO_LINE: i32 = i32::MIN;
/// There is a memfile.
const OPEN: i32 = 64;

/// A pointer block on the way down to the locked data block (`infoptr_T`).
#[derive(Clone, Copy, Default)]
pub struct Stack {
    pub number: i64,
    pub low: i32,
    pub high: i32,
    pub index: i32,
}

/// Where a text is in its page: its start and its length without the NUL behind it. One word, so
/// that a [`LineText`] is returned in two registers.
#[derive(Clone, Copy)]
struct Place(u64);

impl Place {
    /// The place of the bytes `stored` of `page`, the last of which is the NUL. `None` when the page does
    /// not have them, or no NUL there, where a C reader would run on. A line that begins with a NUL is
    /// empty, whatever else is stored behind it.
    #[inline]
    fn of(page: &[u8], stored: Range<usize>) -> Option<Self> {
        let line = page.get(stored.clone())?;
        if *line.last()? != 0 {
            return None;
        }
        let len = if line[0] == 0 { 0 } else { line.len() - 1 };
        Self::new(stored.start, len)
    }

    #[inline]
    fn new(start: usize, len: usize) -> Option<Self> {
        let (start, len) = (u32::try_from(start).ok()?, u32::try_from(len).ok()?);
        Some(Self(u64::from(start) | u64::from(len) << 32))
    }

    #[inline(always)]
    const fn start(self) -> usize {
        self.0 as u32 as usize
    }

    #[inline(always)]
    const fn len(self) -> usize {
        (self.0 >> 32) as usize
    }
}

/// A line that was read. It stays what it is, whatever happens to the buffer, as long as it is held.
/// Let go of it before the line is changed: the page of a line that is held has to be copied.
///
/// It is the text without the NUL that ends it; see [`Self::with_nul`].
#[derive(Clone)]
pub struct LineText {
    page: Page,
    place: Place,
}

impl LineText {
    /// The line of a buffer that is not loaded.
    pub fn empty() -> Self {
        thread_local!(static EMPTY: Page = Arc::new(vec![0]));
        Self {
            page: EMPTY.with(Arc::clone),
            place: Place(0),
        }
    }

    /// What nvim shows for a line that does not exist.
    pub fn missing() -> Self {
        thread_local!(static MISSING: Page = Arc::new(b"???\0".to_vec()));
        Self {
            page: MISSING.with(Arc::clone),
            place: Place(3 << 32),
        }
    }

    /// The text with the NUL that ends it, for the character functions that stop at that NUL.
    #[inline(always)]
    pub fn with_nul(&self) -> &[u8] {
        let start = self.place.start();
        &self.page[start..start + self.place.len() + 1]
    }

    /// The address of the text for a C caller, who may use it until the next line is read.
    #[inline]
    pub fn as_c_text(&self) -> *mut u8 {
        self.with_nul().as_ptr().cast_mut()
    }
}

impl Deref for LineText {
    type Target = [u8];

    #[inline(always)]
    fn deref(&self) -> &[u8] {
        let start = self.place.start();
        &self.page[start..start + self.place.len()]
    }
}

thread_local! {
    /// The page of the last edited line that was stored, for the next one: a line is edited, stored and
    /// edited again without the allocator.
    static SPARE: Cell<Option<Page>> = const { Cell::new(None) };
}

/// Pages with more bytes than this are not kept.
const SPARE_MAX: usize = 1 << 16;

/// The text of a line that is about to be edited: `parts` one behind the other, and the NUL.
pub fn new_line(parts: &[&[u8]]) -> Page {
    let mut page = SPARE.take().unwrap_or_default();
    let text: &mut Vec<u8> = Arc::make_mut(&mut page);
    text.clear();
    text.reserve(parts.iter().map(|part| part.len()).sum::<usize>() + 1);
    for part in parts {
        text.extend_from_slice(part);
    }
    text.push(0);
    page
}

/// A line that was edited, on its way to its block. Whoever has it stores it, or drops it when there
/// is no place for it any more and that was reported.
#[must_use = "it is the only copy of the text of the user"]
pub struct EditedLine {
    pub number: i32,
    text: Page,
}

impl EditedLine {
    /// The text as it is stored, with its NUL.
    pub fn stored(&self) -> &[u8] {
        &self.text
    }

    /// The line is stored, and the cache does not show this text any more.
    pub fn done(self) {
        if Arc::strong_count(&self.text) == 1 && self.text.capacity() <= SPARE_MAX {
            SPARE.set(Some(self.text));
        }
    }
}

/// Drops a line that did not go back to the cache.
#[cold]
#[inline(never)]
fn drop_late(line: LineText) {
    drop(line);
}

static TEXT_GENERATION: AtomicU64 = AtomicU64::new(0);

/// A number that is another one after every change of the text of any buffer: what somebody keeps about a
/// line holds as long as it is the same. The methods of [`Lines`] that change text or the number of
/// lines move it on, so whoever edits need not think of it.
#[inline]
pub fn text_generation() -> u64 {
    TEXT_GENERATION.load(Ordering::Relaxed)
}

/// Only the thread of the editor changes text: a load and a store do, without an atomic addition.
#[inline]
fn text_changed() {
    TEXT_GENERATION.store(text_generation().wrapping_add(1), Ordering::Relaxed);
}

/// Whether the text of the lines stays where it is when their block is changed.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Texts {
    Stay,
    Move,
}

/// The pointer blocks above the locked data block, from the root on.
#[derive(Default)]
struct WayDown {
    steps: Vec<Stack>,
}

/// The state of the lines of one buffer. The line count and the "no lines" flag are private: they
/// change together, in the methods below, and a buffer without lines always has the count 1.
///
/// The cache has a line only while the buffer is open: closing it goes through [`Self::replace_file`].
#[repr(C)]
pub struct Lines {
    count: Cell<i32>,
    flags: Cell<i32>,
    file: RefCell<Option<Box<MemFile>>>,
    /// `top` of its steps are in use.
    way: Cell<Option<Box<WayDown>>>,
    /// With [`EDITED`] the page that has this line alone, `None` without. It leaves the cache in
    /// [`Self::begin_flush`] only.
    edited: Cell<Option<Page>>,
    /// The line in the cache, 0 for none ([`Self::set_number`]).
    number: Cell<i32>,
    pub top: Cell<u32>,
    /// The page of the cached text: one of a block or of the large file store, or the one of `edited`.
    /// `None` while the line is lent, and when the cache has no text.
    page: Cell<Option<Page>>,
    place: Cell<Place>,
    /// The bytes that the cached line takes where it is stored, its NUL included.
    stored: Cell<i32>,
    /// Where the line in the cache starts, 0 when it is not known ([`Self::remember_start`]).
    start: Cell<i32>,
    pub locked: Cell<Option<BlockId>>,
    pub low: Cell<i32>,
    pub high: Cell<i32>,
    pub added: Cell<i32>,
    /// `number` when the cache has the text of that line and the line exists, [`NO_LINE`] otherwise: this
    /// alone says whether a read is a hit.
    shown: Cell<i32>,
    /// Byte offsets of the lines; made by the first change and `None` again once chunks are
    /// disabled.
    chunks: RefCell<Option<Box<ChunkIndex>>>,
}

const _: () = assert!(
    core::mem::size_of::<Lines>() == 112
        && core::mem::offset_of!(Lines, count) == 0
        && core::mem::offset_of!(Lines, number) == 40
);

impl Blank for Lines {
    /// The lines of a buffer that is not loaded.
    fn new_blank() -> Self {
        Self {
            count: Cell::new(0),
            flags: Cell::new(0),
            file: RefCell::new(None),
            way: Cell::new(None),
            number: Cell::new(0),
            top: Cell::new(0),
            page: Cell::new(None),
            place: Cell::new(Place(0)),
            edited: Cell::new(None),
            stored: Cell::new(0),
            start: Cell::new(0),
            locked: Cell::new(None),
            low: Cell::new(0),
            high: Cell::new(0),
            added: Cell::new(0),
            shown: Cell::new(NO_LINE),
            chunks: RefCell::new(None),
        }
    }

    /// Drops everything, an edited line too: the buffer is freed.
    fn blank(&self) {
        drop(self.replace_file(None));
        self.drop_indexes();
        // No line is shown since the file went, so a line that is still lent does not come back to the
        // next buffer of this record.
        for number in [
            &self.count,
            &self.flags,
            &self.stored,
            &self.low,
            &self.high,
            &self.added,
        ] {
            number.set(0);
        }
    }
}

impl Default for Lines {
    fn default() -> Self {
        Self::new_blank()
    }
}

impl Lines {
    /// The number of the line in the cache, 0 for none.
    #[inline]
    pub fn number(&self) -> i32 {
        self.number.get()
    }

    /// The cache has line `number` now. What was known about the place of another line goes with it. A
    /// change of the lines in front of the cached one empties the cache first.
    #[inline]
    fn set_number(&self, number: i32) {
        if self.number.get() != number {
            self.number.set(number);
            self.start.set(0);
        }
    }

    /// The bytes in front of line `number`, if it is in the cache and somebody asked for them before.
    #[inline]
    pub fn start_of(&self, number: i32) -> Option<i32> {
        (self.number.get() == number && self.start.get() > 0).then_some(self.start.get())
    }

    /// Keeps `start` for [`Self::start_of`] as long as line `number` is in the cache; nothing happens when
    /// it is not there.
    #[inline]
    pub fn remember_start(&self, number: i32, start: i32) {
        if self.number.get() == number && number > 0 {
            self.start.set(start.max(0));
        }
    }

    /// The lines are `count` now. A text for a line that does not exist is no hit: `ml_replace()` keeps one,
    /// which is refused when it is flushed.
    #[inline]
    fn set_count(&self, count: i32) {
        self.count.set(count);
        text_changed();
        if self.shown.get() > count {
            self.shown.set(NO_LINE);
        }
    }

    /// Line `n` if it is in the cache, counted.
    #[inline(always)]
    pub fn cached(&self, n: i32) -> Option<LineText> {
        if self.shown.get() != n {
            return None;
        }
        let page = self.page.take()?;
        let line = LineText {
            page: Arc::clone(&page),
            place: self.place.get(),
        };
        // The cell was emptied above, so there is nothing to drop in it: this saves the look.
        core::mem::forget(self.page.replace(Some(page)));
        Some(line)
    }

    /// Line `n` if it is in the cache, for a reader who gives it back at once ([`Self::give_back`]) and so
    /// does not count the page. Who asks for the line meanwhile reads it anew.
    #[inline(always)]
    pub fn lend(&self, n: i32) -> Option<LineText> {
        if self.shown.get() != n {
            return None;
        }
        let page = self.page.take()?;
        Some(LineText {
            page,
            place: self.place.get(),
        })
    }

    /// Line `n`, which was lent, is in the cache again, unless another line came there, or another text of
    /// this one, or its text was hidden. A line that was not lent may be given back too.
    #[inline(always)]
    pub fn give_back(&self, n: i32, line: LineText) {
        if self.shown.get() != n {
            return drop_late(line);
        }
        if let Some(newer) = self.page.replace(Some(line.page)) {
            self.keep_newer(newer);
        }
    }

    #[cold]
    #[inline(never)]
    fn keep_newer(&self, newer: Page) {
        self.page.set(Some(newer));
    }

    /// The cache has no text any more. The one that is lent does not come back.
    #[inline]
    fn hide_text(&self) {
        self.shown.set(NO_LINE);
        self.page.set(None);
    }

    /// The text of the edited line is in the cache, also when it is lent: for whoever finds this line
    /// there and must leave it.
    pub fn show_edited(&self) {
        if let Some(text) = self.edited.take() {
            self.show_page(Arc::clone(&text));
            self.edited.set(Some(text));
        }
    }

    /// The text of the cached line is all of `text`.
    fn show_page(&self, text: Page) {
        self.place
            .set(Place::of(&text, 0..text.len()).expect("a line has its NUL"));
        self.page.set(Some(text));
        let number = self.number();
        self.shown.set(if (1..=self.count()).contains(&number) {
            number
        } else {
            NO_LINE
        });
    }

    /// The address of the text of line `n` for a C caller, if the line is in the cache.
    #[inline(always)]
    pub fn cached_address(&self, n: i32) -> Option<*mut u8> {
        if self.shown.get() != n {
            return None;
        }
        let page = self.page.take()?;
        let text = page.get(self.place.get().start()..);
        let address = text.map(|text| text.as_ptr().cast_mut());
        core::mem::forget(self.page.replace(Some(page)));
        address
    }

    /// The length of line `n` without its NUL, if the line is in the cache.
    #[inline(always)]
    pub fn cached_len(&self, n: i32) -> Option<i32> {
        (self.shown.get() == n).then(|| self.place.get().len() as i32)
    }

    /// The text of the edited line, if there is one, counted.
    pub fn edited_line(&self) -> Option<LineText> {
        let text = self.edited.take()?;
        let place = Place::of(&text, 0..text.len());
        let page = Arc::clone(&text);
        self.edited.set(Some(text));
        Some(LineText {
            page,
            place: place?,
        })
    }

    /// The bytes that the line in the cache takes where it is stored, its NUL included.
    #[inline]
    pub fn stored_len(&self) -> i32 {
        self.stored.get()
    }

    /// The cache is at line `number`, the bytes `stored` of `page`, in the place of what it had, and the
    /// line is lent to the caller. `None`, and the cache as it was, when the page does not have the bytes.
    ///
    /// The edited line that is in the cache stays: a reader flushes it first, but an error message after
    /// that can run code that edits a line. The line that was read is then only not cached.
    #[inline(always)]
    pub fn show(&self, number: i32, page: &Page, stored: Range<usize>) -> Option<LineText> {
        let len = i32::try_from(stored.len()).ok()?;
        let place = Place::of(page, stored)?;
        if self.is_edited() {
            self.show_edited();
            return Some(LineText {
                page: Arc::clone(page),
                place,
            });
        }
        let page = match self.page.take() {
            // The next line is mostly in the same page: this saves two counts.
            Some(same) if Arc::ptr_eq(&same, page) => same,
            _ => Arc::clone(page),
        };
        self.place.set(place);
        self.stored.set(len);
        self.set_number(number);
        self.shown.set(number);
        Some(LineText { page, place })
    }

    /// [`Self::show`] with `???` for line `number`, which is there but cannot be read.
    pub fn show_missing(&self, number: i32) -> LineText {
        let missing = LineText::missing();
        self.show(number, &missing.page, 0..4).unwrap_or(missing)
    }

    /// The last line that was asked for is `number`, which does not exist: no text is cached.
    pub fn asked_for_missing(&self, number: i32) {
        if self.is_edited() {
            self.show_edited();
        } else {
            self.forget_line();
            self.stored.set(4);
            self.set_number(number);
        }
    }

    /// Whether the cached line was edited and is nowhere else yet.
    #[inline]
    pub fn is_edited(&self) -> bool {
        self.flags.get() & EDITED != 0
    }

    /// Line `number` is `text`, which ends in its NUL, from now on. The cache is the only place that
    /// has it, until it is flushed. Another edited line was flushed before.
    ///
    /// A line that is longer than C can count ends the editor as a failed allocation does.
    ///
    /// # Panics
    /// If another edited line would be lost.
    pub fn own(&self, number: i32, text: Page) {
        assert!(
            !self.is_edited() || self.number() == number,
            "an edited line is flushed before another one is edited"
        );
        self.stored.set(crate::allocation::int_length(text.len()));
        self.set_number(number);
        self.show_page(Arc::clone(&text));
        self.edited.set(Some(text));
        text_changed();
        self.flags.set(self.flags.get() & !NO_LINES | EDITED);
    }

    /// Lends the text of the edited line `number` with its NUL to `change`, which must leave a NUL at the
    /// end and not reach the editor. The text is changed in place unless somebody still holds it.
    /// `None` when that line is not the one that was edited.
    pub fn change_edited<R>(
        &self,
        number: i32,
        change: impl FnOnce(&mut Vec<u8>) -> R,
    ) -> Option<R> {
        if !self.is_edited() || self.number() != number {
            return None;
        }
        self.hide_text();
        let mut text = self.edited.take()?;
        let result = change(Arc::make_mut(&mut text));
        self.own(number, text);
        Some(result)
    }

    /// The edited line, to be stored. The cache goes on showing its text, now as one that can be
    /// forgotten, so that whoever reads the line while it is stored finds it.
    pub fn begin_flush(&self) -> Option<EditedLine> {
        self.show_edited();
        let text = self.edited.take()?;
        self.flags.set(self.flags.get() & !EDITED);
        Some(EditedLine {
            number: self.number(),
            text,
        })
    }

    /// No line is in the cache any more. False, and nothing happens, when it has an edited one: that is
    /// flushed ([`Self::begin_flush`]) or discarded.
    #[inline]
    pub fn forget_line(&self) -> bool {
        if self.is_edited() {
            debug_assert!(false, "line {} is not flushed", self.number());
            return false;
        }
        self.hide_text();
        self.set_number(0);
        true
    }

    /// No line is in the cache any more, and an edited one is lost: the buffer is closed.
    pub fn discard_line(&self) {
        drop(self.begin_flush());
        self.forget_line();
    }

    /// Lends block `id`, which must be locked, to `change`, which must not reach the editor. The cache
    /// lets go of the page before, so that it is changed in place. When the texts moved, the cached line
    /// is read anew the next time.
    ///
    /// # Panics
    /// If the block is gone.
    #[inline]
    pub fn change_block<R>(
        &self,
        id: BlockId,
        texts: Texts,
        change: impl FnOnce(&mut Block) -> R,
    ) -> Option<R> {
        self.with_text_tree(|file| {
            let block = file.block_mut(id);
            let held = self.let_go_of(block.page());
            let result = change(block);
            text_changed();
            if held {
                if texts == Texts::Stay {
                    self.page.set(Some(Arc::clone(block.page())));
                } else {
                    self.shown.set(NO_LINE);
                }
            }
            result
        })
    }

    /// Lends two blocks, which must be locked, to `change`, which moves lines from one to the other and must
    /// not reach the editor.
    ///
    /// # Panics
    /// If a block is gone.
    pub fn change_blocks<R>(
        &self,
        ids: [BlockId; 2],
        change: impl FnOnce([&mut Block; 2]) -> R,
    ) -> Option<R> {
        self.with_text_tree(|file| {
            let result = change(file.blocks_mut(ids));
            text_changed();
            result
        })
    }

    /// Lends block `id`, which must be locked, to `change`, which makes line `number` anew in it and
    /// returns the bytes where it is now, or `None` when it changed nothing. The cache shows the line then,
    /// and an edited text of it is given up. Nothing happens when a reader still holds the page: it would
    /// have to be copied, and what the line is made of can be in it.
    ///
    /// # Panics
    /// If the block is gone.
    pub fn rewrite_line<R>(
        &self,
        id: BlockId,
        number: i32,
        change: impl FnOnce(&mut Block) -> Option<(Range<usize>, R)>,
    ) -> Option<R> {
        self.with_text_tree(|file| {
            let block = file.block_mut(id);
            let held = self.let_go_of(block.page());
            let done = if Arc::strong_count(block.page()) == 1 {
                change(block)
            } else {
                None
            };
            let Some((stored, result)) = done else {
                if held {
                    self.page.set(Some(Arc::clone(block.page())));
                }
                return None;
            };
            text_changed();
            let old = (self.number() == number)
                .then(|| self.begin_flush())
                .flatten();
            if let Some(line) = self.show(number, block.page(), stored) {
                self.give_back(number, line);
            }
            if let Some(old) = old {
                old.done();
            }
            Some(result)
        })?
    }

    /// The cache lets go of `page` if it holds it, and returns whether it did. A line that is lent can be
    /// one of this page and does not come back.
    #[inline]
    fn let_go_of(&self, page: &Page) -> bool {
        match self.page.take() {
            Some(held) if Arc::ptr_eq(&held, page) => true,
            None => {
                self.shown.set(NO_LINE);
                false
            }
            other => {
                self.page.set(other);
                false
            }
        }
    }

    /// Lends the memfile to `f`; `None` when the buffer is not loaded. `f` must not call anything that
    /// reaches the editor.
    ///
    /// # Panics
    /// If the file is lent already.
    #[inline]
    pub fn with_file<R>(&self, f: impl FnOnce(&mut MemFile) -> R) -> Option<R> {
        self.file.borrow_mut().as_deref_mut().map(f)
    }

    /// Lends the tree with the text to `f`, as [`Self::with_file`] does. `None` also when the text is in a
    /// `LargeFileStore`: the blocks that are in its swap file are an image of an earlier text.
    #[inline]
    pub fn with_text_tree<R>(&self, f: impl FnOnce(&mut TextTree<'_>) -> R) -> Option<R> {
        self.with_file(|file| file.text_tree().map(|mut tree| f(&mut tree)))
            .flatten()
    }

    /// Whether the buffer has a memfile, which says that it is loaded.
    #[inline]
    pub fn is_open(&self) -> bool {
        self.flags.get() & OPEN != 0
    }

    /// Gives the lines another memfile, or none. The cached line goes with the old one, also when it was
    /// edited.
    pub fn replace_file(&self, file: Option<Box<MemFile>>) -> Option<Box<MemFile>> {
        self.discard_line();
        self.locked.set(None);
        self.flags.set(if file.is_some() {
            self.flags.get() | OPEN
        } else {
            self.flags.get() & !OPEN
        });
        text_changed();
        self.file.replace(file)
    }

    /// Lends the way down the tree to `f`, which must not reach the editor.
    #[inline]
    pub fn with_stack<R>(&self, f: impl FnOnce(&mut Vec<Stack>) -> R) -> R {
        let mut way = self.way.take().unwrap_or_default();
        let result = f(&mut way.steps);
        self.way.set(Some(way));
        result
    }

    /// Lends the tree with the text and the way down it to `f`, as [`Self::with_text_tree`] does.
    #[inline]
    pub fn with_tree<R>(
        &self,
        f: impl FnOnce(&mut TextTree<'_>, &mut Vec<Stack>) -> R,
    ) -> Option<R> {
        self.with_text_tree(|tree| self.with_stack(|stack| f(tree, stack)))
    }

    /// Frees the way down the tree and the byte offsets.
    pub fn drop_indexes(&self) {
        self.way.set(None);
        self.chunks.replace(None);
        self.top.set(0);
    }

    /// Lends the byte offsets to `f`, which must not reach the editor. `None` when there are none.
    #[inline]
    pub fn with_chunks<R>(&self, f: impl FnOnce(&mut ChunkIndex) -> R) -> Option<R> {
        self.chunks.borrow_mut().as_deref_mut().map(f)
    }

    #[inline]
    pub fn has_chunks(&self) -> bool {
        self.chunks.borrow().is_some()
    }

    pub fn set_chunks(&self, chunks: ChunkIndex) {
        self.chunks.replace(Some(Box::new(chunks)));
    }

    /// Stops keeping the byte offsets of the lines.
    pub fn drop_chunks(&self) {
        self.chunks.replace(None);
        self.set_flags(CHUNKS_DISABLED);
    }

    /// Whether byte-offset chunk tracking has been permanently disabled for this buffer.
    #[inline]
    pub fn chunks_disabled(&self) -> bool {
        self.flags.get() & CHUNKS_DISABLED != 0
    }

    /// Re-enables byte-offset chunk tracking for a freshly opened or bulk-loaded buffer.
    #[inline]
    pub fn enable_chunks(&self) {
        self.flags.set(self.flags.get() & !CHUNKS_DISABLED);
    }

    #[inline]
    fn set_flags(&self, flags: i32) {
        self.flags.set(self.flags.get() | flags);
    }

    /// `ml_line_count`: 1 also for a buffer without lines, 0 for one that is not loaded.
    #[inline]
    pub fn count(&self) -> i32 {
        self.count.get()
    }

    /// Whether the buffer has no lines (`ML_EMPTY`).
    #[inline]
    pub fn has_no_lines(&self) -> bool {
        self.flags.get() & NO_LINES != 0
    }

    /// Sets or clears `ML_EMPTY` (`NO_LINES`), returning its previous state.
    #[inline]
    pub fn set_no_lines(&self, empty: bool) -> bool {
        let was = self.has_no_lines();
        if empty {
            self.set_flags(NO_LINES);
        } else {
            self.holds_line();
        }
        was
    }

    #[inline]
    pub fn cache_is(&self, any: CacheFlags) -> bool {
        self.flags.get() & any.0 != 0
    }

    #[inline]
    pub fn set_cache(&self, flags: CacheFlags) {
        self.set_flags(flags.0);
    }

    #[inline]
    pub fn clear_cache(&self, flags: CacheFlags) {
        self.flags.set(self.flags.get() & !flags.0);
    }

    /// The buffer is opened, or loses its memfile without being unloaded: it has no lines, and
    /// nothing is cached.
    pub fn open_without_lines(&self) {
        self.discard_line();
        self.set_count(1);
        self.flags.set(self.flags.get() & OPEN | NO_LINES);
    }

    /// The buffer is unloaded.
    pub fn unload(&self) {
        self.discard_line();
        self.set_count(0);
    }

    /// The buffer that is not loaded is about to be: it has one line meanwhile.
    pub fn load_again(&self) {
        self.set_count(1);
    }

    /// The last line was deleted: the empty line that took its place stands in for no lines. A buffer
    /// that was not loaded got its lines first, and only lost the text of line 1.
    #[inline]
    pub fn lost_last_line(&self) {
        if self.count.get() <= 1 {
            self.set_flags(NO_LINES);
        }
    }

    /// The line that is there is a line of the buffer: one was put in its place, or is about to
    /// be added next to it.
    #[inline]
    pub fn holds_line(&self) {
        self.flags.set(self.flags.get() & !NO_LINES);
    }

    #[inline]
    pub fn lines_added(&self, added: i32) {
        self.set_count(self.count.get() + added);
        self.holds_line();
    }

    /// `deleted` lines went away, at least one line is left.
    #[inline]
    pub fn lines_deleted(&self, deleted: i32) {
        self.set_count(self.count.get() - deleted);
        debug_assert!(self.count.get() >= 1);
    }

    /// The buffer is filled with `count` lines at once.
    #[inline]
    pub fn filled(&self, count: i32) {
        self.set_count(count);
        self.holds_line();
    }
}

#[cfg(test)]
mod tests {
    use super::{Blank, LineText, Lines, Texts};
    use crate::memfile::{BlockId, MemFile, OpenMode, Page};
    use core::ops::Range;
    use std::sync::Arc;

    fn page(text: &[u8]) -> Page {
        Arc::new(text.to_vec())
    }

    #[test]
    fn the_flag_and_the_count_change_together() {
        let lines = Lines::default();
        lines.open_without_lines();
        assert_eq!((lines.count(), lines.has_no_lines()), (1, true));
        lines.lines_added(1);
        assert_eq!((lines.count(), lines.has_no_lines()), (2, false));
        lines.lines_deleted(1);
        assert_eq!((lines.count(), lines.has_no_lines()), (1, false));
        lines.lost_last_line();
        assert_eq!((lines.count(), lines.has_no_lines()), (1, true));
        lines.holds_line();
        assert_eq!((lines.count(), lines.has_no_lines()), (1, false));
        lines.lost_last_line();
        lines.filled(7);
        assert_eq!((lines.count(), lines.has_no_lines()), (7, false));
    }

    #[test]
    fn a_line_that_is_held_survives_the_cache_and_a_change_of_its_page() {
        let lines = Lines::default();
        lines.filled(2);
        let mut block = page(b"two\0one\0");
        lines.give_back(1, lines.show(1, &block, 4..8).expect("a line"));
        let line = lines.cached(1).expect("the line");
        assert_eq!((&line[..], line.with_nul()), (&b"one"[..], &b"one\0"[..]));
        assert!(lines.cached(2).is_none());
        assert_eq!((lines.cached_len(1), lines.cached_len(2)), (Some(3), None));
        lines.forget_line();
        assert!(lines.cached(1).is_none());
        Arc::make_mut(&mut block).fill(b'x');
        assert_eq!(&line[..], b"one");
    }

    /// Lines of a buffer in a file in memory, and a locked block with the text "two\0one\0".
    fn lines_with_block() -> (Lines, BlockId) {
        let mut file = MemFile::open(None, OpenMode::Create).expect("a file in memory");
        let id = file.new_block(false, 1);
        file.block_mut(id).data_mut()[..8].copy_from_slice(b"two\0one\0");
        let lines = Lines::default();
        assert!(lines.replace_file(Some(Box::new(file))).is_none());
        lines.filled(2);
        (lines, id)
    }

    #[test]
    fn a_block_that_only_the_cache_holds_is_changed_in_place() {
        let (lines, id) = lines_with_block();
        let address = || lines.with_file(|file| file.block(id).data().as_ptr());
        let at = address();
        show_in_block(&lines, id, 1, 4..8);
        assert!(lines.cached(1).is_some());
        lines.change_block(id, Texts::Stay, |block| block.data_mut()[4] = b'O');
        assert_eq!(&lines.cached(1).expect("it stayed")[..], b"One");
        lines.change_block(id, Texts::Move, |block| block.data_mut()[4] = b'o');
        assert!(lines.cached(1).is_none(), "it is read anew");
        assert_eq!(address(), at);
        // A reader keeps what it read, and the block goes on with a copy.
        show_in_block(&lines, id, 1, 4..8);
        let line = lines.cached(1).expect("the line");
        assert!(
            lines.rewrite_line(id, 1, |_| Some((0..4, ()))).is_none(),
            "a held page is not touched"
        );
        lines.change_block(id, Texts::Stay, |block| block.data_mut()[4] = b'X');
        assert_eq!((&line[..], address() == at), (&b"one"[..], false));
        assert_eq!(&lines.cached(1).expect("it stayed")[..], b"Xne");
    }

    #[test]
    fn a_line_is_made_anew_in_its_block() {
        let (lines, id) = lines_with_block();
        lines.own(1, page(b"edited\0"));
        assert!(lines.rewrite_line(id, 1, |_| None::<(_, ())>).is_none());
        assert!(lines.is_edited(), "nothing was changed");
        let done = lines.rewrite_line(id, 1, |block| {
            block.data_mut()[4..8].copy_from_slice(b"new\0");
            Some((4..8, 3))
        });
        assert_eq!((done, lines.is_edited()), (Some(3), false));
        assert_eq!(&lines.cached(1).expect("the new text")[..], b"new");
        // Another edited line stays in the cache.
        lines.own(2, page(b"other\0"));
        let done = lines.rewrite_line(id, 1, |_| Some((4..8, ())));
        assert!(done.is_some() && lines.is_edited());
        assert_eq!(&lines.cached(2).expect("the edited line")[..], b"other");
    }

    /// Shows the bytes `stored` of block `id` as line `number`.
    fn show_in_block(lines: &Lines, id: BlockId, number: i32, stored: Range<usize>) {
        let page = lines.with_file(|file| Arc::clone(file.block(id).page()));
        let line = lines.show(number, &page.expect("the block"), stored);
        lines.give_back(number, line.expect("the line"));
    }

    #[test]
    fn a_lent_line_goes_back_only_when_the_cache_waits_for_it() {
        let (lines, id) = lines_with_block();
        let count = || lines.with_file(|file| Arc::strong_count(file.block(id).page()));
        show_in_block(&lines, id, 1, 4..8);
        let lent = lines.lend(1).expect("the line");
        assert_eq!(&lent[..], b"one");
        assert!(lines.cached(1).is_none() && lines.lend(1).is_none());
        assert_eq!(lines.cached_len(1), Some(3), "the length needs no text");
        lines.give_back(1, lent);
        assert_eq!(&lines.cached(1).expect("it is back")[..], b"one");
        assert_eq!(count(), Some(2), "nothing was counted twice");

        // It was read again meanwhile.
        let lent = lines.lend(1).expect("the line");
        show_in_block(&lines, id, 1, 4..8);
        lines.give_back(1, lent);
        assert_eq!((lines.cached_len(1), count()), (Some(3), Some(2)));

        // The line was changed in its block meanwhile: the text that was lent is the old one.
        let lent = lines.lend(1).expect("the line");
        lines.change_block(id, Texts::Stay, |block| block.data_mut()[4] = b'O');
        lines.give_back(1, lent);
        assert!(lines.cached(1).is_none() && lines.cached_len(1).is_none());

        // Another line with a text at the same place of another page came there.
        show_in_block(&lines, id, 1, 0..4);
        let lent = lines.lend(1).expect("the line");
        lines.own(2, page(b"new\0"));
        lines.give_back(1, lent);
        assert_eq!(&lines.cached(2).expect("the edit")[..], b"new");
        lines.discard_line();

        // The buffer was wiped out meanwhile, and its record has the next one.
        show_in_block(&lines, id, 1, 4..8);
        let lent = lines.lend(1).expect("the line");
        lines.blank();
        lines.filled(1);
        lines.give_back(1, lent);
        assert!(lines.cached(1).is_none());
        assert_eq!(lines.number(), 0);
    }

    #[test]
    fn an_edited_line_that_is_lent_is_not_lost() {
        let lines = Lines::default();
        lines.filled(2);
        lines.own(1, page(b"text\0"));
        let lent = lines.lend(1).expect("the line");
        // It is stored while somebody looks at it, and who reads it meanwhile finds it.
        let edited = lines.begin_flush().expect("the edited line");
        assert_eq!(edited.stored(), b"text\0");
        assert_eq!(&lines.cached(1).expect("the line")[..], b"text");
        lines.forget_line();
        lines.give_back(1, lent);
        assert!(lines.cached(1).is_none());

        // It is changed while somebody looks at it.
        lines.own(1, page(b"text\0"));
        let lent = lines.lend(1).expect("the line");
        assert!(lines.change_edited(1, |text| text[0] = b'n').is_some());
        assert_eq!(&lent[..], b"text");
        lines.give_back(1, lent);
        assert_eq!(&lines.cached(1).expect("the line")[..], b"next");

        // Another line, or one that does not exist, is asked for and does not take its place.
        let other = lines.show(2, &page(b"two\0"), 0..4).expect("line 2");
        assert_eq!(&other[..], b"two");
        lines.give_back(2, other);
        lines.asked_for_missing(3);
        lines.give_back(3, LineText::missing());
        assert_eq!(&lines.cached(1).expect("the line")[..], b"next");
        assert_eq!(lines.begin_flush().expect("it").stored(), b"next\0");
    }

    #[test]
    fn the_page_of_a_stored_line_is_used_again() {
        let lines = Lines::default();
        lines.filled(1);
        lines.own(1, super::new_line(&[b"a long ", b"line"]));
        let address = lines.cached(1).expect("the line").as_c_text();
        let edited = lines.begin_flush().expect("the edited line");
        lines.forget_line();
        edited.done();
        let next = super::new_line(&[b"next"]);
        assert_eq!(
            (next.as_slice(), next.as_ptr()),
            (&b"next\0"[..], address.cast_const())
        );
    }

    #[test]
    fn a_line_that_begins_with_a_nul_is_empty_but_stored() {
        let lines = Lines::default();
        lines.filled(1);
        let line = lines.show(1, &page(b"\0rest\0"), 0..6).expect("a line");
        assert_eq!((line.len(), line.with_nul()), (0, &b"\0"[..]));
        assert_eq!((lines.cached_len(1), lines.stored_len()), (Some(0), 6));
    }

    #[test]
    fn a_place_outside_of_the_page_is_no_line() {
        let lines = Lines::default();
        lines.filled(1);
        let block = page(b"one\0");
        // The last one has no NUL at its end.
        for (start, end) in [(0, 5), (4, 4), (5, 6), (3, 1), (0, 3)] {
            assert!(lines.show(1, &block, start..end).is_none());
        }
        assert_eq!((lines.number(), Arc::strong_count(&block)), (0, 1));
    }

    #[test]
    fn an_edited_line_is_given_up_by_a_flush_only() {
        let lines = Lines::default();
        lines.open_without_lines();
        lines.own(1, page(b"text\0"));
        assert!(lines.is_edited() && !lines.has_no_lines());
        lines.remember_start(1, 9);
        let address = |line: &LineText| line.as_c_text();
        let at = lines.cached(1).as_ref().map(address);
        let changed = lines.change_edited(1, |text| text[0] = b'T');
        assert!(changed.is_some() && lines.change_edited(2, |_| ()).is_none());
        let line = lines.cached(1).expect("the line");
        assert_eq!((&line[..], Some(address(&line))), (&b"Text"[..], at));
        assert_eq!(lines.start_of(1), Some(9), "it is the same line");

        // Somebody who reads the line meanwhile finds it.
        let edited = lines.begin_flush().expect("the edited line");
        assert_eq!((edited.number, edited.stored()), (1, &b"Text\0"[..]));
        assert!(!lines.is_edited() && lines.cached(1).is_some());
        assert!(lines.begin_flush().is_none());
        assert!(lines.forget_line());
        assert_eq!((lines.number(), lines.start_of(1)), (0, None));
    }

    #[test]
    #[should_panic(expected = "an edited line is flushed before another one is edited")]
    fn an_edited_line_is_not_replaced_by_another() {
        let lines = Lines::default();
        lines.filled(2);
        lines.own(1, page(b"one\0"));
        lines.own(2, page(b"two\0"));
    }

    #[test]
    fn a_text_for_a_line_that_is_not_there_is_no_hit() {
        let lines = Lines::default();
        lines.filled(2);
        lines.own(3, page(b"three\0"));
        assert!(lines.cached(3).is_none() && lines.cached_len(3).is_none());
        assert_eq!(lines.begin_flush().map(|line| line.number), Some(3));
    }

    #[test]
    fn a_closed_buffer_has_no_line_in_its_cache() {
        let lines = Lines::default();
        let file = MemFile::open(None, OpenMode::Create).expect("a file in memory");
        assert!(lines.replace_file(Some(Box::new(file))).is_none());
        lines.open_without_lines();
        lines.own(1, page(b"x\0"));
        assert!(lines.is_open() && lines.cached(1).is_some());
        assert!(lines.replace_file(None).is_some());
        assert!(!lines.is_open() && lines.cached(1).is_none());
        assert_eq!(&LineText::missing()[..], b"???");
        assert_eq!(LineText::empty().with_nul(), b"\0");
    }
}
