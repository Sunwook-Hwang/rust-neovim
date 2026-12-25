//! The tab pages and their order (nvim's `tabpage_T`, `first_tabpage` / `tp_next` chain).
//!
//! The arena owns every [`Tabpage`]; a [`TabpageId`] names one. An ID stays stale after its tab
//! page is freed: using it raises E685 and reads the values of an empty tab page.
//!
//! The list owns the order and nothing else stores it. A tab page enters it through
//! `insert_at` and leaves it through `unlist` or when it is freed, so every listed tab page is
//! alive.
//!
//! A walk asks for the successor when it needs it, so a loop whose body fires autocommands sees
//! the tab pages they opened, closed or moved, as nvim's loops do.

use core::ffi::c_void;
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::ffi::CString;
use std::mem::ManuallyDrop;

use crate::arena::{FrameId, SlotArena, TabpageId, TabpageTag, WindowId, report_stale};
use crate::diff_store::TabDiff;
use crate::live_state::{self, WindowEnds};
use crate::typed_refs::{LiveWindow, LiveWindowMut};

/// Tab pages from left to right. Slot 0 is the leftmost one.
struct TabOrder<T> {
    tabs: Vec<T>,
    /// Slot of the last lookup. A walk looks up neighbours, so it stays linear.
    hint: Cell<usize>,
}

impl<T: Copy + Eq> TabOrder<T> {
    const fn new() -> Self {
        Self {
            tabs: Vec::new(),
            hint: Cell::new(0),
        }
    }

    fn slot_of(&self, tab: T) -> Option<usize> {
        let hint = self.hint.get();
        let slot = if self.tabs.get(hint) == Some(&tab) {
            hint
        } else {
            self.tabs.iter().position(|&listed| listed == tab)?
        };
        self.hint.set(slot);
        Some(slot)
    }

    fn after(&self, tab: T) -> Option<T> {
        let next = self.slot_of(tab)? + 1;
        let found = self.tabs.get(next).copied()?;
        self.hint.set(next);
        Some(found)
    }

    /// Lists `tab` so that it gets `slot`, or the last slot when there are fewer tab pages.
    fn insert_at(&mut self, slot: usize, tab: T) {
        debug_assert!(!self.tabs.contains(&tab));
        self.tabs.insert(slot.min(self.tabs.len()), tab);
    }

    /// Returns `false` when `tab` is not listed.
    fn remove(&mut self, tab: T) -> bool {
        let slot = self.slot_of(tab);
        if let Some(slot) = slot {
            self.tabs.remove(slot);
        }
        slot.is_some()
    }

    /// `:tabmove`: puts `tab` behind the first `count` tab pages, counted before the move.
    /// Returns `false` when that is where it already is.
    fn move_behind(&mut self, tab: T, count: usize) -> bool {
        let count = count.min(self.tabs.len());
        let Some(from) = self.slot_of(tab) else {
            return false;
        };
        if count == from || count == from + 1 {
            return false;
        }
        if count < from {
            self.tabs[count..=from].rotate_right(1);
        } else {
            self.tabs[from..count].rotate_left(1);
        }
        true
    }
}

/// Number of layout snapshots a tab page keeps (`SNAPSHOT_COUNT`).
const SNAPSHOTS: usize = 3;

/// One tab page. A C handle to it is the address of this value, which nothing reads through.
struct Tabpage {
    /// Whether [`TabOrder`] has it, which would be a search there.
    listed: bool,
    fields: Fields,
    directories: Directories,
    diff: TabDiff,
    /// The `t:` variables, of a type that belongs to the evaluator.
    scope: Option<Box<dyn Any>>,
}

/// What `:tcd` left in a tab page.
#[derive(Default)]
struct Directories {
    /// Working directory of the tab page (`tp_localdir`).
    local: Option<CString>,
    /// Where `:tcd -` goes (`tp_prevdir`).
    previous: Option<CString>,
}

/// The windows of a tab page, saved when it is left; the current tab page has them in globals.
#[derive(Clone, Copy, Default)]
pub struct TabLayout {
    /// Root of the layout tree.
    pub frame: Option<FrameId>,
    pub current_win: Option<WindowId>,
    pub windows: WindowEnds,
}

/// The typed fields of a tab page.
#[derive(Clone, Copy)]
struct Fields {
    handle: i32,
    /// Root of the layout tree, saved when the tab page is left.
    frame: Option<FrameId>,
    /// `tp_curwin`, `tp_prevwin`, `tp_firstwin` and `tp_lastwin`, saved when the tab page is left.
    /// For the current tab page they are stale. The first and the last one leave the list before
    /// they are freed; the other two can be freed by an autocommand, and then name what is in
    /// their place, as the addresses in nvim do.
    current_win: Option<WindowId>,
    prev_win: Option<WindowId>,
    first_win: Option<WindowId>,
    last_win: Option<WindowId>,
    old_rows: i32,
    old_columns: i32,
    /// Value of 'cmdheight' in this tab page.
    ch_used: i64,
    /// `TabClosedPre` was triggered for this tab page.
    closed_pre: bool,
    snapshots: [Option<FrameId>; SNAPSHOTS],
}

impl Fields {
    const EMPTY: Self = Self {
        handle: 0,
        frame: None,
        current_win: None,
        prev_win: None,
        first_win: None,
        last_win: None,
        old_rows: 0,
        old_columns: 0,
        ch_used: 0,
        closed_pre: false,
        snapshots: [None; SNAPSHOTS],
    };
}

struct TabStore {
    arena: SlotArena<TabpageTag, Tabpage>,
    order: TabOrder<TabpageId>,
    /// The tab page `g<Tab>` goes to (nvim's `lastused_tabpage`).
    last_used: Option<TabpageId>,
    last_handle: i32,
    /// Every live tab page, listed or not, by its API handle.
    handles: BTreeMap<i32, TabpageId>,
}

impl TabStore {
    fn is_listed(&self, tab: TabpageId) -> bool {
        self.arena.get(tab).is_some_and(|tab| tab.listed)
    }
}

std::thread_local! {
    /// The tab page that is shown (nvim's `curtab`), `None` before the first one is entered. It is
    /// never a freed one, so that a question about the current tab page needs no look into the arena.
    static CURRENT: Cell<Option<TabpageId>> = const { Cell::new(None) };

    /// Never dropped: the process ends with its tab pages in place, as nvim's does. A `t:` variable
    /// can hold a lambda or a Lua function, and freeing one needs an interpreter that has already
    /// ended when the thread's values are dropped.
    static STORE: RefCell<ManuallyDrop<TabStore>> = const {
        RefCell::new(ManuallyDrop::new(TabStore {
            arena: SlotArena::new(),
            order: TabOrder::new(),
            last_used: None,
            last_handle: 0,
            handles: BTreeMap::new(),
        }))
    };
}

/// Number of tab pages.
pub fn count() -> usize {
    STORE.with_borrow(|store| store.order.tabs.len())
}

/// Tab page in `slot`, counted from 0.
pub fn nth(slot: usize) -> Option<TabpageId> {
    STORE.with_borrow(|store| store.order.tabs.get(slot).copied())
}

/// The first window of each tab page, from left to right. The next tab page is looked up after the
/// loop body ran, together with its window, because walks over all windows are frequent.
pub(crate) fn first_windows() -> impl Iterator<Item = Option<WindowId>> {
    let mut last: Option<TabpageId> = None;
    core::iter::from_fn(move || {
        let (tab, saved) = STORE.with_borrow(|store| {
            let tab = match last {
                None => *store.order.tabs.first()?,
                Some(last) => store.order.after(last)?,
            };
            Some((tab, store.arena.get(tab)?.fields.first_win))
        })?;
        last = Some(tab);
        // The list of the current tab page is not in its own record.
        let is_current = current() == Some(tab);
        Some(if is_current {
            live_state::first_window_id()
        } else {
            saved
        })
    })
    .fuse()
}

/// Calls `visit` for the windows of every tab page, in tab page order. The list of tab pages is held
/// meanwhile, for walks that run at each autocommand: `visit` reads and writes window fields only.
/// See [`live_state::for_each_window_mut`] for a body that does more.
pub fn visit_windows(visit: impl FnMut(&mut LiveWindowMut<'_>)) {
    STORE.with_borrow(|store| {
        let (current, first) = (current(), live_state::first_window_id());
        // The list of the current tab page is not in its own record.
        let lists = store.order.tabs.iter().map(|&tab| {
            if Some(tab) == current {
                first
            } else {
                store.arena.get(tab)?.fields.first_win
            }
        });
        crate::window_store::visit_lists(lists, visit);
    });
}

/// [`visit_windows`] for one tab page.
pub fn visit_windows_of(tab: TabpageId, visit: impl FnMut(&mut LiveWindowMut<'_>)) {
    let first = if current() == Some(tab) {
        live_state::first_window_id()
    } else {
        tab.first_win_id()
    };
    crate::window_store::visit_lists(core::iter::once(first), visit);
}

/// Leftmost tab page.
pub fn first() -> Option<TabpageId> {
    STORE.with_borrow(|store| store.order.tabs.first().copied())
}

/// The current tab page, `None` before the first one is entered and when it is freed.
pub fn current() -> Option<TabpageId> {
    CURRENT.get()
}

pub fn set_current(tab: Option<TabpageId>) {
    CURRENT.set(tab.filter(|tab| tab.is_live()));
}

/// The last used tab page, `None` when it is closed.
pub fn last_used() -> Option<TabpageId> {
    STORE.with_borrow(|store| store.last_used.filter(|&tab| store.arena.contains(tab)))
}

pub fn set_last_used(tab: Option<TabpageId>) {
    STORE.with_borrow_mut(|store| store.last_used = tab);
}

/// The tab page with this handle, listed or not.
pub fn by_handle(handle: i32) -> Option<TabpageId> {
    STORE.with_borrow(|store| store.handles.get(&handle).copied())
}

/// Reads the diff state of the current tab page, `None` when there is no current tab page.
/// This is asked for every line that is drawn, so it looks the tab page up once. `body` must
/// not use the tab pages.
pub fn read_current_diff<R>(body: impl FnOnce(TabpageId, &TabDiff) -> R) -> Option<R> {
    let id = current()?;
    STORE.with_borrow(|store| Some(body(id, &store.arena.get(id)?.diff)))
}

/// The handle of the tab page that the editor starts with.
const STARTUP_HANDLE: i32 = 1;

impl TabpageId {
    /// Makes a tab page that is not listed yet, with the next free handle.
    pub fn alloc(ch_used: i64) -> Self {
        STORE.with_borrow_mut(|store| {
            store.last_handle = store.last_handle.wrapping_add(1);
            let fields = Fields {
                handle: store.last_handle,
                ch_used,
                ..Fields::EMPTY
            };
            let mut diff = TabDiff::default();
            diff.invalid.set(true);
            let id = store.arena.insert(Tabpage {
                listed: false,
                fields,
                directories: Directories::default(),
                diff,
                scope: None,
            });
            store.handles.insert(fields.handle, id);
            id
        })
    }

    /// Unlists and frees the tab page; every remaining copy of this ID is stale from here on.
    #[track_caller]
    pub fn free(self) {
        if current() == Some(self) {
            CURRENT.set(None);
        }
        let removed = STORE.with_borrow_mut(|store| {
            store.order.remove(self);
            let tab = if store.arena.get(self)?.fields.handle == STARTUP_HANDLE {
                store.arena.retire(self)?
            } else {
                store.arena.remove(self)?
            };
            store.handles.remove(&tab.fields.handle);
            Some(tab)
        });
        // The tab page is dropped out here: its variables can hold Lua functions, and freeing
        // those runs code that asks for tab pages.
        if removed.is_none() {
            report_stale("tab page freed", self);
        }
    }

    /// The tab page in the place of this one: itself until it is freed, then the one that was opened
    /// in its place.
    ///
    /// nvim keeps the address of a tab page while autocommands run. When they close it and open
    /// another one, that one gets the same address and nvim goes on with it. Code that keeps an ID
    /// while autocommands run asks this before it uses or compares the ID. No tab page gets the
    /// place of the one the editor starts with: the memory of that one is not handed out again.
    pub fn in_place(self) -> Option<Self> {
        STORE.with_borrow(|store| store.arena.id_in_place_of(self))
    }

    /// [`Self::in_place`] when that tab page is in the list (nvim's `valid_tabpage()`).
    pub fn listed_in_place(self) -> Option<Self> {
        STORE.with_borrow(|store| {
            let tab = store.arena.id_in_place_of(self)?;
            store.is_listed(tab).then_some(tab)
        })
    }

    /// Returns `true` until the tab page is freed.
    pub fn is_live(self) -> bool {
        STORE.with_borrow(|store| store.arena.contains(self))
    }

    /// The C handle of the tab page, null when the ID is stale.
    #[track_caller]
    pub fn as_ptr(self) -> *mut c_void {
        let found = STORE.with_borrow(|store| store.arena.get(self).map(core::ptr::from_ref));
        found.map_or_else(
            || {
                report_stale("tab page read", self);
                core::ptr::null_mut()
            },
            |tab| tab.cast_mut().cast(),
        )
    }

    /// The tab page to the right of the one that is [`Self::in_place`] now, `None` when that one is
    /// not listed: a walk goes on from the tab page that an autocommand opened in the place of this one.
    pub fn next(self) -> Option<Self> {
        STORE.with_borrow(|store| store.order.after(store.arena.id_in_place_of(self)?))
    }

    /// Every tab page from left to right. The successor is looked up after the loop body ran.
    pub fn all() -> impl Iterator<Item = Self> {
        let mut last: Option<Self> = None;
        core::iter::from_fn(move || {
            last = last.map_or_else(first, Self::next);
            last
        })
        .fuse()
    }

    /// Windows of this tab page. The current one keeps its list in `firstwin`; its own
    /// `tp_firstwin` is stale until it is left.
    pub fn windows<'a>(self) -> impl Iterator<Item = LiveWindow<'a>> {
        let first = if current() == Some(self) {
            live_state::windows().next()
        } else {
            self.first_win()
        };
        live_state::windows_from(first)
    }

    /// The tab page, or `None` when it is the current one. The window functions take `None` for the
    /// current tab page, whose window list is in `firstwin` and `lastwin`.
    pub fn unless_current(self) -> Option<Self> {
        (current() != Some(self)).then_some(self)
    }

    /// Whether the tab page is in the list (nvim's `valid_tabpage()`). `false` for a freed one.
    pub fn is_listed(self) -> bool {
        STORE.with_borrow(|store| store.is_listed(self))
    }

    /// Slot in the list, counted from 0, or `None` when it is not listed.
    pub fn slot(self) -> Option<usize> {
        STORE.with_borrow(|store| store.order.slot_of(self))
    }

    /// Lists the tab page so that it gets `slot`, or the last slot when there are fewer.
    #[track_caller]
    pub fn insert_at(self, slot: usize) {
        let live = STORE.with_borrow_mut(|store| {
            let tab = store.arena.get_mut(self)?;
            tab.listed = true;
            store.order.insert_at(slot, self);
            Some(())
        });
        if live.is_none() {
            report_stale("tab page listed", self);
        }
    }

    /// Takes the tab page off the list; `false` when it was not listed.
    pub fn unlist(self) -> bool {
        STORE.with_borrow_mut(|store| {
            if let Some(tab) = store.arena.get_mut(self) {
                tab.listed = false;
            }
            store.order.remove(self)
        })
    }

    /// `:tabmove`: puts the tab page behind the first `count` tab pages, counted before the
    /// move. Returns `false` when that is where it already is.
    pub fn move_behind(self, count: usize) -> bool {
        STORE.with_borrow_mut(|store| store.order.move_behind(self, count))
    }

    #[track_caller]
    fn read<R: Default>(self, get: impl FnOnce(&Fields) -> R) -> R {
        let found = STORE.with_borrow(|store| store.arena.get(self).map(|tab| get(&tab.fields)));
        found.unwrap_or_else(|| {
            report_stale("tab page read", self);
            R::default()
        })
    }

    #[track_caller]
    fn update(self, change: impl FnOnce(&mut Fields)) {
        let live = STORE.with_borrow_mut(|store| {
            let tab = store.arena.get_mut(self);
            tab.map(|tab| change(&mut tab.fields)).is_some()
        });
        if !live {
            report_stale("tab page changed", self);
        }
    }

    #[track_caller]
    fn with_directories<R: Default>(self, body: impl FnOnce(&mut Directories) -> R) -> R {
        let found = STORE.with_borrow_mut(|store| {
            let tab = store.arena.get_mut(self)?;
            Some(body(&mut tab.directories))
        });
        found.unwrap_or_else(|| {
            report_stale("tab page directory", self);
            R::default()
        })
    }

    /// Gives the tab page its `t:` scope.
    #[track_caller]
    pub fn set_scope(self, scope: Option<Box<dyn Any>>) {
        let previous = STORE.with_borrow_mut(|store| {
            let tab = store.arena.get_mut(self)?;
            Some(core::mem::replace(&mut tab.scope, scope))
        });
        if previous.is_none() {
            report_stale("tab page variables written", self);
        }
    }

    /// Reads the `t:` scope, `None` when the ID is stale. `body` must not use the tab pages.
    #[track_caller]
    pub fn with_scope<S: Any, R>(self, body: impl FnOnce(&S) -> R) -> Option<R> {
        let found = STORE.with_borrow(|store| {
            let tab = store.arena.get(self)?;
            Some(
                tab.scope
                    .as_ref()
                    .and_then(|scope| scope.downcast_ref())
                    .map(body),
            )
        });
        found.unwrap_or_else(|| {
            report_stale("tab page variables read", self);
            None
        })
    }

    /// Reads the diff state. `body` must not use the tab pages.
    #[track_caller]
    pub fn with_diff<R: Default>(self, body: impl FnOnce(&TabDiff) -> R) -> R {
        let found = STORE.with_borrow(|store| store.arena.get(self).map(|tab| body(&tab.diff)));
        found.unwrap_or_else(|| {
            report_stale("tab page diff read", self);
            R::default()
        })
    }

    /// Changes the diff state. `body` must not use the tab pages.
    #[track_caller]
    pub fn update_diff<R: Default>(self, body: impl FnOnce(&mut TabDiff) -> R) -> R {
        let found = STORE.with_borrow_mut(|store| {
            let tab = store.arena.get_mut(self)?;
            Some(body(&mut tab.diff))
        });
        found.unwrap_or_else(|| {
            report_stale("tab page diff changed", self);
            R::default()
        })
    }

    /// Working directory set with `:tcd`.
    #[track_caller]
    pub fn local_dir(self) -> Option<CString> {
        self.with_directories(|dirs| dirs.local.clone())
    }

    #[track_caller]
    pub fn has_local_dir(self) -> bool {
        self.with_directories(|dirs| dirs.local.is_some())
    }

    /// Returns the directory that was set before.
    #[track_caller]
    pub fn replace_local_dir(self, dir: Option<CString>) -> Option<CString> {
        self.with_directories(|dirs| core::mem::replace(&mut dirs.local, dir))
    }

    /// The directory `:tcd -` goes to.
    #[track_caller]
    pub fn previous_dir(self) -> Option<CString> {
        self.with_directories(|dirs| dirs.previous.clone())
    }

    #[track_caller]
    pub fn set_previous_dir(self, dir: Option<CString>) {
        self.with_directories(|dirs| dirs.previous = dir);
    }

    #[track_caller]
    pub fn handle(self) -> i32 {
        self.read(|fields| fields.handle)
    }

    /// The saved windows, read as one.
    #[track_caller]
    pub fn layout(self) -> TabLayout {
        self.read(|fields| TabLayout {
            frame: fields.frame,
            current_win: fields.current_win,
            windows: WindowEnds {
                first: fields.first_win,
                last: fields.last_win,
            },
        })
    }

    #[track_caller]
    pub fn set_layout(self, layout: TabLayout) {
        self.update(|fields| {
            fields.frame = layout.frame;
            fields.current_win = layout.current_win;
            fields.first_win = layout.windows.first;
            fields.last_win = layout.windows.last;
        });
    }

    /// Stores the windows of the current tab page when it is left. Its frame is up to date.
    #[track_caller]
    pub fn set_windows(
        self,
        current: Option<WindowId>,
        previous: Option<WindowId>,
        ends: WindowEnds,
    ) {
        self.update(|fields| {
            fields.current_win = current;
            fields.prev_win = previous;
            fields.first_win = ends.first;
            fields.last_win = ends.last;
        });
    }

    /// Stores the layout of a tab page that was only visited: it keeps its current window.
    #[track_caller]
    pub fn set_layout_after_visit(self, frame: Option<FrameId>, windows: WindowEnds) {
        self.update(|fields| {
            fields.frame = frame;
            fields.first_win = windows.first;
            fields.last_win = windows.last;
        });
    }

    #[track_caller]
    pub fn frame(self) -> Option<FrameId> {
        self.read(|fields| fields.frame.filter(|frame| frame.is_live()))
    }

    #[track_caller]
    pub fn set_frame(self, frame: Option<FrameId>) {
        self.update(|fields| fields.frame = frame);
    }

    #[track_caller]
    pub fn current_win<'a>(self) -> Option<LiveWindow<'a>> {
        self.read(|fields| fields.current_win)?.live_in_place()
    }

    #[track_caller]
    pub fn set_current_win(self, current_win: Option<WindowId>) {
        self.update(|fields| fields.current_win = current_win);
    }

    /// The window that [`Self::prev_win`] gives.
    #[track_caller]
    pub fn prev_win_id(self) -> Option<WindowId> {
        self.read(|fields| fields.prev_win)?.in_place()
    }

    #[track_caller]
    pub fn prev_win<'a>(self) -> Option<LiveWindow<'a>> {
        self.read(|fields| fields.prev_win)?.live_in_place()
    }

    #[track_caller]
    pub fn set_prev_win(self, prev_win: Option<WindowId>) {
        self.update(|fields| fields.prev_win = prev_win);
    }

    #[track_caller]
    pub fn first_win_id(self) -> Option<WindowId> {
        self.read(|fields| fields.first_win)
    }

    #[track_caller]
    pub fn first_win<'a>(self) -> Option<LiveWindow<'a>> {
        self.read(|fields| fields.first_win)?.live()
    }

    /// [`Self::first_win`] with field write access.
    #[track_caller]
    pub fn first_win_mut<'a>(self) -> Option<LiveWindowMut<'a>> {
        self.read(|fields| fields.first_win)?.live_mut()
    }

    #[track_caller]
    pub fn set_first_win(self, first_win: Option<WindowId>) {
        self.update(|fields| fields.first_win = first_win);
    }

    #[track_caller]
    pub fn last_win_id(self) -> Option<WindowId> {
        self.read(|fields| fields.last_win)
    }

    #[track_caller]
    pub fn last_win<'a>(self) -> Option<LiveWindow<'a>> {
        self.read(|fields| fields.last_win)?.live()
    }

    /// [`Self::last_win`] with field write access.
    #[track_caller]
    pub fn last_win_mut<'a>(self) -> Option<LiveWindowMut<'a>> {
        self.read(|fields| fields.last_win)?.live_mut()
    }

    #[track_caller]
    pub fn set_last_win(self, last_win: Option<WindowId>) {
        self.update(|fields| fields.last_win = last_win);
    }

    #[track_caller]
    pub fn old_rows(self) -> i32 {
        self.read(|fields| fields.old_rows)
    }

    #[track_caller]
    pub fn set_old_rows(self, old_rows: i32) {
        self.update(|fields| fields.old_rows = old_rows);
    }

    #[track_caller]
    pub fn old_columns(self) -> i32 {
        self.read(|fields| fields.old_columns)
    }

    #[track_caller]
    pub fn set_old_columns(self, old_columns: i32) {
        self.update(|fields| fields.old_columns = old_columns);
    }

    #[track_caller]
    pub fn ch_used(self) -> i64 {
        self.read(|fields| fields.ch_used)
    }

    #[track_caller]
    pub fn set_ch_used(self, ch_used: i64) {
        self.update(|fields| fields.ch_used = ch_used);
    }

    #[track_caller]
    pub fn closed_pre(self) -> bool {
        self.read(|fields| fields.closed_pre)
    }

    #[track_caller]
    pub fn set_closed_pre(self, closed_pre: bool) {
        self.update(|fields| fields.closed_pre = closed_pre);
    }

    /// Layout snapshot `index`; `None` when there is none or its frame is freed.
    #[track_caller]
    pub fn snapshot(self, index: i32) -> Option<FrameId> {
        let slot = usize::try_from(index).ok()?;
        let frame = self.read(|fields| fields.snapshots.get(slot).copied().flatten());
        frame.filter(|frame| frame.is_live())
    }

    /// Replaces layout snapshot `index`; an index that does not exist is ignored.
    #[track_caller]
    pub fn set_snapshot(self, index: i32, frame: Option<FrameId>) {
        self.update(|fields| {
            if let Ok(slot) = usize::try_from(index)
                && let Some(saved) = fields.snapshots.get_mut(slot)
            {
                *saved = frame;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::TabOrder;
    use crate::arena::TabpageId;
    use crate::arena::WindowId;
    use crate::diff_store::Block;
    use crate::typed_refs::LiveWindow;

    fn order(tabs: &str) -> TabOrder<char> {
        let mut order = TabOrder::new();
        for (slot, tab) in tabs.chars().enumerate() {
            order.insert_at(slot, tab);
        }
        order
    }

    fn text(order: &TabOrder<char>) -> String {
        order.tabs.iter().collect()
    }

    #[test]
    fn insert_uses_the_slot_and_stops_at_the_end() {
        let mut tabs = order("abc");
        tabs.insert_at(0, 'x');
        tabs.insert_at(2, 'y');
        tabs.insert_at(99, 'z');
        assert_eq!(text(&tabs), "xaybcz");
    }

    #[test]
    fn after_follows_the_order_and_ends_at_the_last_tab() {
        let tabs = order("abc");
        assert_eq!(tabs.after('a'), Some('b'));
        assert_eq!(tabs.after('b'), Some('c'));
        assert_eq!(tabs.after('c'), None);
        assert_eq!(tabs.after('?'), None);
        assert_eq!(tabs.after('a'), Some('b'));
    }

    #[test]
    fn remove_closes_the_gap_and_reports_unlisted_tabs() {
        let mut tabs = order("abcd");
        assert_eq!(tabs.after('c'), Some('d'));
        assert!(tabs.remove('b'));
        assert!(!tabs.remove('b'));
        assert_eq!(tabs.after('b'), None);
        assert_eq!(tabs.after('a'), Some('c'));
        assert!(tabs.remove('d'));
        assert_eq!(tabs.after('c'), None);
        assert_eq!(text(&tabs), "ac");
    }

    #[test]
    fn a_walk_sees_tabs_opened_closed_and_moved_by_its_body() {
        let mut tabs = order("abcd");
        let mut seen = String::new();
        let mut cur = tabs.tabs.first().copied();
        while let Some(tab) = cur {
            seen.push(tab);
            match tab {
                'a' => assert!(tabs.remove('b')),
                'c' => tabs.insert_at(2, 'n'),
                'n' => assert!(tabs.move_behind('d', 0)),
                _ => {}
            }
            cur = tabs.after(tab);
        }
        assert_eq!(seen, "acn");
        assert_eq!(text(&tabs), "dacn");
    }

    #[test]
    fn move_behind_follows_the_tabmove_slots() {
        // Every move of every tab page in "abcd": the tab page leaves its slot, then goes in
        // behind the `count` tab pages that were in front of the gap.
        for from in 0..4 {
            for count in 0..7 {
                let tab = "abcd".as_bytes()[from] as char;
                let mut tabs = order("abcd");
                let moved = tabs.move_behind(tab, count);
                let gap = count.min(4);
                let mut want: Vec<char> = "abcd".chars().filter(|&t| t != tab).collect();
                want.insert(if gap > from { gap - 1 } else { gap }, tab);
                assert_eq!(text(&tabs), want.iter().collect::<String>());
                assert_eq!(moved, text(&tabs) != "abcd");
                assert_eq!(
                    tabs.after(tab),
                    want.iter().skip_while(|&&t| t != tab).nth(1).copied()
                );
            }
        }
        assert!(!order("abcd").move_behind('?', 1));
    }

    #[test]
    fn a_freed_tab_page_leaves_the_list_and_is_not_found_again() {
        let startup = TabpageId::alloc(1);
        let left = TabpageId::alloc(1);
        let right = TabpageId::alloc(2);
        startup.free();
        left.insert_at(0);
        right.insert_at(1);
        super::set_last_used(Some(left));
        let handle = left.handle();
        assert_eq!(super::by_handle(handle), Some(left));

        left.free();
        assert_eq!(super::first(), Some(right));
        assert_eq!(super::last_used(), None);
        assert_eq!(super::by_handle(handle), None);
        assert_eq!(left.in_place(), None);

        assert_eq!(left.next(), None);

        let reused = TabpageId::alloc(3);
        assert_eq!(reused.index(), left.index());
        assert!(reused.handle() > right.handle());
        assert!(!left.is_live());
        assert_eq!(left.in_place(), Some(reused));
        assert_eq!(startup.in_place(), None);
        assert_eq!(right.in_place(), Some(right));
        assert_eq!(left.listed_in_place(), None);
        reused.insert_at(0);
        assert_eq!(left.listed_in_place(), Some(reused));
        assert_eq!(left.next(), Some(right));
        assert_eq!(right.next(), None);
        assert_eq!(right.ch_used(), 2);
    }

    #[test]
    fn the_current_tab_page_lends_its_diff_until_it_is_freed() {
        let slot_and_tab = || super::read_current_diff(|tab, diff| (tab, diff.blocks.len()));
        assert_eq!(super::current(), None);
        assert_eq!(slot_and_tab(), None);

        let [left, right] = [TabpageId::alloc(1), TabpageId::alloc(1)];
        right.update_diff(|diff| diff.blocks.push(Block::default()));
        super::set_current(Some(left));
        assert_eq!(slot_and_tab(), Some((left, 0)));
        super::set_current(Some(right));
        assert_eq!(super::current(), Some(right));
        assert_eq!(slot_and_tab(), Some((right, 1)));
        assert_eq!(right.unless_current(), None);
        assert_eq!(left.unless_current(), Some(left));

        right.free();
        // The new tab page has the address of the freed one, but it is not the current one.
        let reused = TabpageId::alloc(1);
        assert_eq!(super::current(), None);
        assert_eq!(slot_and_tab(), None);
        assert!(reused.is_live());
        super::set_current(Some(right));
        assert_eq!(super::current(), None);
    }

    #[test]
    fn a_tab_page_keeps_its_own_windows_and_sizes() {
        let [first, last] = [(); 2].map(|()| Some(WindowId::alloc()));
        let tab = TabpageId::alloc(1);
        let other = TabpageId::alloc(1);
        tab.set_first_win(first);
        tab.set_last_win(last);
        tab.set_ch_used(4);
        tab.set_closed_pre(true);
        let id = |win: Option<LiveWindow<'_>>| win.and_then(LiveWindow::id);
        assert_eq!((id(tab.first_win()), id(tab.last_win())), (first, last));
        assert_eq!((tab.ch_used(), tab.closed_pre()), (4, true));
        assert_eq!((other.first_win(), other.last_win()), (None, None));
        assert_eq!((other.ch_used(), other.closed_pre()), (1, false));
    }

    #[test]
    fn a_tab_page_is_listed_from_its_insertion_until_it_is_taken_off() {
        let tab = TabpageId::alloc(1);
        assert!(!tab.is_listed() && tab.listed_in_place().is_none());
        tab.insert_at(0);
        assert!(tab.is_listed() && tab.slot().is_some());
        assert!(tab.unlist() && !tab.unlist());
        assert!(!tab.is_listed() && tab.slot().is_none() && tab.is_live());
        tab.insert_at(0);
        assert_eq!(tab.listed_in_place(), Some(tab));
        tab.free();
        assert!(!tab.is_listed());
    }

    #[test]
    fn snapshots_have_three_slots() {
        let tab = TabpageId::alloc(1);
        for index in [-1, 3] {
            tab.set_snapshot(index, None);
            assert_eq!(tab.snapshot(index), None);
        }
    }
}
