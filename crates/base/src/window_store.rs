//! The windows (nvim's `win_T`).
//!
//! The arena owns every [`Window`] from `win_alloc` until it is freed, which is after the
//! running autocommand when one is active; a [`WindowId`] names one. An ID stays stale after its
//! window is freed: using it raises E685 and reads the values of a new window.
//!
//! State moves out of the C layout group by group. What has moved lives in [`Window`], so it is
//! created and dropped exactly with its window; the C layout block is in [`Blocks`], which never
//! gives memory back. No borrow of the store leaves this module,
//! so code that runs a callback between two calls sees what the callback changed.

use core::ffi::c_void;
use std::cell::RefCell;
use std::rc::Rc;

use crate::arena::{SlotArena, WindowId, WindowTag, report_stale};
use crate::blocks::Blocks;
use crate::click_table::{ClickAction, ClickArea, ClickTable, WindowClicks};
use crate::drawn_lines::DrawnLines;
use crate::float_config::{FloatConfig, FloatFacts};
use crate::folds::FoldList;
use crate::handle_index::HandleIndex;
use crate::jump_list::JumpList;
use crate::place_index::PlaceIndex;
use crate::tag_stack::TagStack;
use crate::typed_refs::{self, LiveWindow, LiveWindowMut, WindowRef, win};

/// Bytes of `win_T` in nvim's layout.
pub(crate) const C_SIZE: usize = 10_992;

/// Words of a C layout block: the fields that are still read by offset, and behind them
/// [`typed_refs::win::ID`], [`typed_refs::win::IS_LISTED`] and what `buffer_store` keeps of the
/// shown buffer. A C handle to the window is the address of its block.
pub(crate) const BLOCK_WORDS: usize = C_SIZE / 8 + 3;

/// Words of a syntax block (`synblock_T`), as `buf_T` has one at `b_s`.
pub(crate) const SYNTAX_WORDS: usize = 1168 / 8;

/// What a window has beside its C layout block.
struct Window {
    match_ids: MatchIds,
    clicks: WindowClicks,
    tags: TagStack,
    jumps: JumpList,
    /// Shared with the readers that keep what they read, and between windows that have the default.
    config: Rc<FloatConfig>,
    /// Shared with a redraw while it runs.
    drawn_lines: DrawnLines,
    /// `None` when the window has none and while [`with_folds`] has them.
    folds: Option<Rc<FoldList>>,
}

/// The IDs `matchadd()` hands out in one window (`w_next_match_id`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct MatchIds {
    next: i32,
}

impl MatchIds {
    /// IDs below 1000 are left to callers that choose their own.
    const NEW: Self = Self { next: 1000 };

    fn take(&mut self) -> i32 {
        let id = self.next;
        self.next = id.wrapping_add(1);
        id
    }

    /// Keeps the automatic IDs at least 100 above an ID that a caller chose.
    fn keep_clear_of(&mut self, id: i32) {
        self.next = self.next.max(id.wrapping_add(100));
    }
}

std::thread_local! {
    static DEFAULT_CONFIG: Rc<FloatConfig> = Rc::new(FloatConfig::default());
    static STORE: RefCell<SlotArena<WindowTag, Window>> = const { RefCell::new(SlotArena::new()) };
    /// The C layout blocks, by the slot of the window.
    static BLOCKS: Blocks<typed_refs::WindowTag> = const { Blocks::new() };
    /// The syntax blocks of windows that ran `:ownsyntax`, by the slot of the window.
    static OWN_SYNTAX: Blocks<typed_refs::SynBlockTag> = const { Blocks::new() };
    /// Where the C block of each window is.
    static PLACES: PlaceIndex<WindowTag, WindowRef> = const { PlaceIndex::new() };
    /// Windows closed while an autocommand runs that may still read them.
    static FREE_LATER: RefCell<Vec<WindowId>> = const { RefCell::new(Vec::new()) };
}

/// Frees what [`WindowId::free_later`] kept. To be called when no autocommand runs.
///
/// The one closed last is freed first, as in nvim: it decides whose place the next window takes.
pub fn free_closed() {
    FREE_LATER
        .with_borrow_mut(core::mem::take)
        .into_iter()
        .rev()
        .for_each(WindowId::free);
}

static BY_HANDLE: HandleIndex<typed_refs::WindowTag> = HandleIndex::new();

/// The window with this window ID, unless it was closed or never existed.
// Kept out of line so handle 0 (the current window) stays inlined in callers.
#[inline(never)]
pub fn by_handle(handle: i32) -> Option<WindowRef> {
    BY_HANDLE.get(handle)
}

pub fn list_handle(handle: i32, window: WindowRef) {
    BY_HANDLE.list(handle, window);
}

/// To be called when the window is closed. A running autocommand can keep its memory for longer.
pub fn unlist_handle(handle: i32) {
    BY_HANDLE.unlist(handle);
}

/// What [`WindowId::config`] says for `window`, found in one step.
pub fn config_of(window: LiveWindow<'_>) -> Rc<FloatConfig> {
    read_from(window, |window| Rc::clone(&window.config))
        .unwrap_or_else(|| DEFAULT_CONFIG.with(Rc::clone))
}

/// `window` takes `config`. Returns the one it had.
pub fn replace_config(window: &mut LiveWindowMut<'_>, config: FloatConfig) -> FloatConfig {
    window.write(win::FLOAT_FACTS, config.facts());
    let id = window.read(win::ID);
    let before = STORE.with_borrow_mut(|windows| {
        let slot = &mut windows.get_mut(id?)?.config;
        Some(match Rc::get_mut(slot) {
            // Nobody else reads the old one: the new one takes its place in memory.
            Some(own) => core::mem::replace(own, config),
            None => Rc::unwrap_or_clone(core::mem::replace(slot, Rc::new(config))),
        })
    });
    before.unwrap_or_default()
}

/// The drawn lines of `window`, for the redraw that fills them. Readers ask
/// [`LiveWindow::drawn_lines`].
pub fn drawn_lines_of(window: LiveWindow<'_>) -> DrawnLines {
    read_from(window, |window| window.drawn_lines.clone()).unwrap_or_default()
}

pub(crate) fn with_drawn_lines<T>(
    window: LiveWindow<'_>,
    read: impl FnOnce(&DrawnLines) -> Option<T>,
) -> Option<T> {
    read_from(window, |window| read(&window.drawn_lines)).flatten()
}

/// Gives `window` a new list when its drawn lines have no place for `rows` rows. That one knows
/// nothing about the screen yet.
pub fn fit_drawn_lines(window: &mut LiveWindowMut<'_>, rows: i32) {
    if rows <= window.read(win::DRAWN_ROWS) {
        return;
    }
    let lines = DrawnLines::with_rows(usize::try_from(rows).unwrap_or(0));
    window.write(win::LINES_VALID, 0);
    window.write(win::DRAWN_ROWS, rows);
    let id = window.read(win::ID);
    STORE.with_borrow_mut(|windows| {
        if let Some(window) = id.and_then(|id| windows.get_mut(id)) {
            window.drawn_lines = lines;
        }
    });
}

/// See [`LiveWindow::with_folds`].
pub(crate) fn with_folds<R>(window: LiveWindow<'_>, body: impl FnOnce(&mut FoldList) -> R) -> R {
    let id = window.read(win::ID);
    let swap = |folds: &mut Option<Rc<FoldList>>| {
        STORE.with_borrow_mut(|windows| {
            if let Some(window) = id.and_then(|id| windows.get_mut(id)) {
                core::mem::swap(&mut window.folds, folds);
            }
        });
    };
    let mut folds = None;
    swap(&mut folds);
    let (result, count);
    if let Some(folds) = &mut folds {
        let folds = Rc::make_mut(folds);
        result = body(folds);
        count = folds.len();
    } else {
        let mut new = FoldList::new();
        result = body(&mut new);
        count = new.len();
        folds = (count > 0).then(|| Rc::new(new));
    }
    swap(&mut folds);
    window
        .to_mut()
        .write(win::FOLD_COUNT, i32::try_from(count).unwrap_or(i32::MAX));
    result
}

/// See [`LiveWindow::read_folds`].
#[inline]
pub(crate) fn read_folds<R>(window: LiveWindow<'_>, body: impl FnOnce(&FoldList) -> R) -> R {
    let folds = read_from(window, |window| window.folds.clone()).flatten();
    body(folds.as_deref().unwrap_or(&FoldList::new()))
}

/// Calls `visit` for the window `first` and the ones behind it.
pub(crate) fn visit_list(first: Option<WindowId>, mut visit: impl FnMut(&mut LiveWindowMut<'_>)) {
    PLACES.with(|places| {
        let mut next = first;
        while let Some(raw) = next.and_then(|id| places.get(id)) {
            let mut window = raw.as_live_mut();
            visit(&mut window);
            next = window.read(typed_refs::win::NEXT);
        }
    });
}

#[inline]
fn read_from<T>(window: LiveWindow<'_>, read: impl FnOnce(&Window) -> T) -> Option<T> {
    let id = window.read(win::ID)?;
    STORE.with_borrow(|windows| windows.get(id).map(read))
}

/// The handle of the block at `address`, also when its window was freed.
#[inline]
pub(crate) fn place_at(address: *const c_void) -> Option<WindowRef> {
    BLOCKS.with(|blocks| blocks.at(address))
}

/// The window whose C layout block begins at `address`, `None` when no window has that block now.
#[inline]
pub(crate) fn window_at(address: *const c_void) -> Option<WindowRef> {
    place_at(address).filter(|window| window.read(win::IS_LIVE))
}

impl LiveWindowMut<'_> {
    /// Gives the window a blank syntax block of its own (`:ownsyntax`) in place of the one it shares
    /// with its buffer. It has a place like the window itself, so a link to it never dangles.
    pub fn begin_own_syntax(&mut self) {
        let Some(id) = self.as_ref().id() else {
            return;
        };
        let block = OWN_SYNTAX.with(|blocks| blocks.blank(id.index()));
        self.write(win::SYNTAX, block.as_live().into());
    }

    /// The window uses the syntax block of its buffer (again).
    pub fn share_syntax(&mut self) {
        let block = self
            .as_ref()
            .buffer()
            .map(|buffer| buffer.sub_ref(typed_refs::buf::SYNBLOCK));
        self.write(win::SYNTAX, block.into());
    }
}

impl WindowId {
    /// Makes a window whose C layout fields are all zero.
    pub fn alloc() -> Self {
        let config = DEFAULT_CONFIG.with(Rc::clone);
        let facts = config.facts();
        let id = STORE.with_borrow_mut(|windows| {
            windows.insert_with_id(|_| Window {
                match_ids: MatchIds::NEW,
                clicks: WindowClicks::default(),
                tags: TagStack::default(),
                jumps: JumpList::new(),
                config,
                drawn_lines: DrawnLines::default(),
                folds: None,
            })
        });
        let block = BLOCKS.with(|blocks| blocks.blank(id.index()));
        PLACES.with(|places| places.list(id, block));
        if let Some(mut window) = id.live_mut() {
            window.write(win::ID, Some(id));
            window.write(win::IS_LIVE, true);
        }
        id.publish(facts);
        id
    }

    /// Puts the facts of the configuration where [`LiveWindow::float_facts`] reads them.
    fn publish(self, facts: FloatFacts) {
        if let Some(mut window) = self.live_mut() {
            window.write(win::FLOAT_FACTS, facts);
        }
    }

    /// Drops the window and everything it still owns. Its block is blank from now on, but for the
    /// ID: a caller that still holds the window reads zeroes, and hears E685 where it asks by ID.
    #[track_caller]
    pub fn free(self) {
        self.set_listed(false);
        PLACES.with(|places| places.unlist(self));
        // What a window owns is plain data: dropping it does not come back to the store.
        if !STORE.with_borrow_mut(|windows| windows.discard(self)) {
            report_stale("window freed", self);
            return;
        }
        let block = BLOCKS.with(|blocks| blocks.blank(self.index()));
        block.write(win::ID, Some(self));
    }

    /// Frees the window when the running autocommands are done: see [`free_closed`].
    pub fn free_later(self) {
        self.set_listed(false);
        FREE_LATER.with_borrow_mut(|windows| windows.push(self));
    }

    /// To be called when the window enters or leaves the window list of a tab page: a buffer knows
    /// the listed windows that show it, see [`LiveBuffer::for_each_window`].
    ///
    /// [`LiveBuffer::for_each_window`]: typed_refs::LiveBuffer::for_each_window
    pub fn set_listed(self, listed: bool) {
        if let Some(mut window) = self.live_mut() {
            window.write(win::IS_LISTED, listed);
            window.update_shown_buffer();
        }
    }

    /// The window behind the C handle `window`, `None` when it was freed.
    pub fn from_ptr(window: *const c_void) -> Option<Self> {
        window_at(window)?.as_live().id()
    }

    /// The C handle of the window: the address of its C layout block.
    #[track_caller]
    pub fn as_ptr(self) -> *mut c_void {
        let block = PLACES.with(|places| places.get(self));
        if block.is_none() {
            report_stale("window read", self);
        }
        block.map_or(core::ptr::null_mut(), WindowRef::as_ptr)
    }

    /// The window in the place of this one: itself until it is freed, then the one that was opened
    /// in its place. nvim compares addresses where it keeps a window that may be gone, so the new
    /// window counts as the old one there.
    #[inline]
    pub fn in_place(self) -> Option<Self> {
        PLACES.with(|places| places.in_place(self))
    }

    /// The window behind this one now, `None` when this one was freed.
    #[inline]
    pub(crate) fn live_successor(self) -> Option<LiveWindow<'static>> {
        PLACES.with(|places| {
            let block = |id| places.get(id).map(WindowRef::as_live);
            block(block(self)?.read(typed_refs::win::NEXT)?)
        })
    }

    #[inline]
    fn live_ref(self) -> Option<WindowRef> {
        PLACES.with(|places| places.get(self))
    }

    /// The window, `None` once it is freed.
    #[inline]
    pub fn live(self) -> Option<LiveWindow<'static>> {
        self.live_ref().map(WindowRef::as_live)
    }

    /// The window that is now in the place of this one: see [`Self::in_place`].
    #[inline]
    pub fn live_in_place(self) -> Option<LiveWindow<'static>> {
        let block = PLACES.with(|places| places.block_in_place(self));
        block.map(WindowRef::as_live)
    }

    /// [`Self::live`] with field write access.
    #[inline]
    pub fn live_mut(self) -> Option<LiveWindowMut<'static>> {
        self.live_ref().map(WindowRef::as_live_mut)
    }

    #[track_caller]
    fn with_match_ids<R>(self, body: impl FnOnce(&mut MatchIds) -> R) -> R {
        STORE.with_borrow_mut(|windows| match windows.get_mut(self) {
            Some(window) => body(&mut window.match_ids),
            None => {
                report_stale("window match added", self);
                body(&mut MatchIds::NEW.clone())
            }
        })
    }

    /// The ID for a match that was added without one.
    #[track_caller]
    pub fn take_match_id(self) -> i32 {
        self.with_match_ids(MatchIds::take)
    }

    /// Records that a caller chose `id` for a match.
    #[track_caller]
    pub fn keep_match_ids_clear_of(self, id: i32) {
        self.with_match_ids(|ids| ids.keep_clear_of(id));
    }

    #[track_caller]
    fn with_clicks<R>(self, area: ClickArea, body: impl FnOnce(&mut ClickTable) -> R) -> R {
        STORE.with_borrow_mut(|windows| match windows.get_mut(self) {
            Some(window) => body(window.clicks.area(area)),
            None => {
                report_stale("window click table", self);
                body(&mut ClickTable::new())
            }
        })
    }

    /// Forgets the click actions of `area`, which is about to be drawn `width` columns wide.
    #[track_caller]
    pub fn reset_clicks(self, area: ClickArea, width: i32) {
        self.with_clicks(area, |table| table.reset(width));
    }

    /// Moves the click table of `area` out, to be filled and stored again.
    /// An area that is not drawn any more just drops it.
    #[track_caller]
    pub fn take_clicks(self, area: ClickArea) -> ClickTable {
        self.with_clicks(area, core::mem::take)
    }

    #[track_caller]
    pub fn store_clicks(self, area: ClickArea, table: ClickTable) {
        self.with_clicks(area, |slot| *slot = table);
    }

    /// What a click on `column` of `area` does, `None` outside the drawn line.
    #[track_caller]
    pub fn click_at(self, area: ClickArea, column: i32) -> Option<ClickAction> {
        self.with_clicks(area, |table| table.get(column).cloned())
    }

    /// Reads or changes the tag stack. The store is borrowed until `body` returns, so `body` must
    /// not call anything that asks for a window.
    #[track_caller]
    pub fn with_tags<R>(self, body: impl FnOnce(&mut TagStack) -> R) -> R {
        STORE.with_borrow_mut(|windows| match windows.get_mut(self) {
            Some(window) => body(&mut window.tags),
            None => {
                report_stale("window tag stack", self);
                body(&mut TagStack::default())
            }
        })
    }

    /// Reads or changes the jump list. The store is borrowed until `body` returns, so `body` must
    /// not call anything that asks for a window.
    #[track_caller]
    pub fn with_jumps<R>(self, body: impl FnOnce(&mut JumpList) -> R) -> R {
        STORE.with_borrow_mut(|windows| match windows.get_mut(self) {
            Some(window) => body(&mut window.jumps),
            None => {
                report_stale("window jump list", self);
                body(&mut JumpList::new())
            }
        })
    }

    /// Whether the window was not freed yet.
    pub fn is_live(self) -> bool {
        STORE.with_borrow(|windows| windows.get(self).is_some())
    }

    /// The configuration of the window as it is now. It does not follow later changes.
    #[track_caller]
    pub fn config(self) -> Rc<FloatConfig> {
        STORE.with_borrow(|windows| match windows.get(self) {
            Some(window) => Rc::clone(&window.config),
            None => {
                report_stale("window configuration read", self);
                DEFAULT_CONFIG.with(Rc::clone)
            }
        })
    }

    /// The window takes `config`. Returns the one it had.
    #[track_caller]
    pub fn set_config(self, config: FloatConfig) -> FloatConfig {
        if let Some(mut window) = self.live_mut() {
            replace_config(&mut window, config)
        } else {
            report_stale("window configuration change", self);
            config
        }
    }

    /// Changes the configuration in place. The store is borrowed until `change` returns, so
    /// `change` must not call anything that asks for a window.
    #[track_caller]
    pub fn change_config(self, change: impl FnOnce(&mut FloatConfig)) {
        let facts = STORE.with_borrow_mut(|windows| {
            let config = Rc::make_mut(&mut windows.get_mut(self)?.config);
            change(config);
            Some(config.facts())
        });
        match facts {
            Some(facts) => self.publish(facts),
            None => report_stale("window configuration change", self),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_changed_configuration_leaves_other_windows_and_earlier_readers_alone() {
        let [first, second] = [WindowId::alloc(), WindowId::alloc()];
        first.change_config(|config| config.zindex = 60);
        let before = first.config();
        first.change_config(|config| config.zindex = 70);
        let seen = [before.zindex, first.config().zindex, second.config().zindex];
        assert_eq!(seen, [60, 70, 50]);
        first.free();
        second.free();
        assert_eq!(before.zindex, 60);
    }

    #[test]
    fn the_facts_of_a_window_follow_its_configuration() {
        let id = WindowId::alloc();
        let window = id.live().expect("a new window");
        let same = |window: LiveWindow<'_>| window.float_facts() == window.config().facts();
        assert!(same(window) && window.is_focusable() && !window.is_hidden());
        id.change_config(|config| config.hide = true);
        assert!(same(window) && window.is_hidden());
        let old = id.set_config(FloatConfig {
            zindex: 7,
            relative: crate::float_config::RelativeTo::Win,
            ..FloatConfig::default()
        });
        assert!(same(window) && old.hide && !window.is_hidden());
        assert_eq!(window.float_facts().zindex, 7);
        id.free();
    }

    #[test]
    fn a_link_ends_at_a_freed_window() {
        let (first, second) = (WindowId::alloc(), WindowId::alloc());
        first.live_mut().unwrap().set_next(Some(second));
        second.live_mut().unwrap().set_prev(Some(first));
        let next = first.live().unwrap().next().unwrap();
        assert_eq!(next.as_ptr(), second.as_ptr());
        assert_eq!(next.prev().unwrap().as_ptr(), first.as_ptr());
        assert!(next.next().is_none());
        second.free();
        let reused = WindowId::alloc();
        assert_eq!(reused.index(), second.index());
        assert!(first.live().unwrap().next().is_none());
    }

    #[test]
    fn the_next_window_takes_the_place_of_the_one_closed_first() {
        let (first, second) = (WindowId::alloc(), WindowId::alloc());
        let place = first.as_ptr();
        first.free_later();
        second.free_later();
        free_closed();
        let next = WindowId::alloc();
        assert_eq!(next.as_ptr(), place);
        next.free();
    }

    #[test]
    fn automatic_match_ids_stay_above_chosen_ones() {
        let mut ids = MatchIds::NEW;
        assert_eq!((ids.take(), ids.take()), (1000, 1001));
        ids.keep_clear_of(3);
        assert_eq!(ids.take(), 1002);
        ids.keep_clear_of(1003);
        assert_eq!(ids.take(), 1103);
    }

    #[test]
    fn match_ids_wrap_at_the_largest_id() {
        let mut ids = MatchIds::NEW;
        ids.keep_clear_of(i32::MAX);
        assert_eq!(ids.take(), 1000);
    }

    #[test]
    fn windows_count_their_match_ids_alone() {
        let (left, right) = (WindowId::alloc(), WindowId::alloc());
        left.keep_match_ids_clear_of(2000);
        assert_eq!((left.take_match_id(), right.take_match_id()), (2100, 1000));
        left.free();
        right.free();
    }

    #[test]
    fn each_area_of_a_window_has_its_own_clicks() {
        let window = WindowId::alloc();
        window.reset_clicks(ClickArea::Winbar, 5);
        let mut table = window.take_clicks(ClickArea::Winbar);
        table.fill(2..4, &ClickAction::SelectTab(3));
        window.store_clicks(ClickArea::Winbar, table);
        let at = |area| window.click_at(area, 3);
        assert_eq!(at(ClickArea::Winbar), Some(ClickAction::SelectTab(3)));
        assert_eq!(at(ClickArea::Status), None);
        drop(window.take_clicks(ClickArea::Winbar));
        assert_eq!(at(ClickArea::Winbar), None);
        window.free();
    }

    #[test]
    fn a_handle_finds_its_window_until_it_is_freed() {
        let windows: Vec<WindowId> = (0..20).map(|_| WindowId::alloc()).collect();
        let handles: Vec<_> = windows.iter().map(|id| id.as_ptr()).collect();
        for (&id, &handle) in windows.iter().zip(&handles) {
            assert_eq!(WindowId::from_ptr(handle), Some(id));
        }
        windows[7].free();
        assert_eq!(WindowId::from_ptr(handles[7]), None);
        assert_eq!(WindowId::from_ptr(handles[8]), Some(windows[8]));

        let reused = WindowId::alloc();
        assert_ne!(reused, windows[7]);
        assert_eq!(reused.take_match_id(), 1000);
    }

    #[test]
    fn a_window_closed_in_an_autocommand_stays_until_the_autocommand_is_done() {
        let window = WindowId::alloc();
        let handle = window.as_ptr();
        window.free_later();
        assert_eq!(WindowId::from_ptr(handle), Some(window));
        free_closed();
        assert_eq!(WindowId::from_ptr(handle), None);
        free_closed();
    }

    #[test]
    fn a_window_takes_the_place_of_a_freed_one() {
        let window = WindowId::alloc();
        assert_eq!(window.in_place(), Some(window));
        assert_eq!(
            window.live().map(|live| live.as_ptr()),
            Some(window.as_ptr())
        );
        window.free();
        assert!(window.in_place().is_none() && window.live().is_none());
        let next = WindowId::alloc();
        assert_eq!(window.in_place(), Some(next));
        assert!(window.live().is_none() && window.live_mut().is_none());
        next.free();
    }

    #[test]
    fn a_window_that_is_held_after_it_was_freed_reads_blank() {
        let window = WindowId::alloc();
        let mut held = window.live_mut().expect("a new window");
        held.set_height(12);
        window.free();
        assert_eq!(held.as_ref().height(), 0);
        assert!(held.as_ref().buffer().is_none());
        assert!(LiveWindow::find(held.as_ptr()).is_none());
        let next = WindowId::alloc();
        let found = LiveWindow::find(held.as_ptr()).expect("the next window has the block");
        assert_eq!((found.id(), found.height()), (Some(next), 0));
        next.free();
    }

    #[test]
    fn no_handle_names_no_window() {
        assert_eq!(WindowId::from_ptr(core::ptr::null()), None);
    }
}
