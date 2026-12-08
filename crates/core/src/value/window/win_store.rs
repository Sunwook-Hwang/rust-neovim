//! Pure Safe Rust owned `Window` struct, typed `WindowOptions` / `WinOptField` option
//! descriptors, `WindowStore`, and thread-local `WINDOW_ARENA` backed by
//! `reovim_base::arena::SlotArena`.
//!
//! Stage 3 Task 4a foundation: provides generational [`WindowId`] ownership, monotonic
//! Neovim window handles (starting at `1000`), floating window config, typed window-local
//! option access replacing raw `win_T` byte offsets, and scoped thread-local accessors
//! (`curwin_id`, `with_window`, `with_window_mut`, `window_by_handle`) in 100% Safe Rust.

use reovim_base::Position;
use reovim_base::arena::{BufferId, FrameId, SlotArena, TabpageId, WindowId, WindowTag};
use std::cell::RefCell;

/// Lowest Neovim window handle (`LOWEST_WIN_ID = 1000`).
pub const LOWEST_WIN_ID: i32 = 1000;

/// Floating window configuration owned by a floating [`Window`].
#[derive(Clone, Debug, PartialEq)]
pub struct FloatConfig {
    pub row: f64,
    pub col: f64,
    pub width: i32,
    pub height: i32,
    pub zindex: u32,
    pub focusable: bool,
    pub hide: bool,
    pub external: bool,
}

impl Default for FloatConfig {
    fn default() -> Self {
        Self {
            row: 0.0,
            col: 0.0,
            width: 1,
            height: 1,
            zindex: 50,
            focusable: true,
            hide: false,
            external: false,
        }
    }
}

/// Typed value payload for [`WinOptField`] get/set operations.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum WinOptValue {
    Bool(bool),
    Number(i64),
    String(Vec<u8>),
}

/// Typed accessor enum replacing raw `win_T` byte offsets in `OPTIONS` descriptors.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum WinOptField {
    Wrap,
    Number,
    RelativeNumber,
    CursorLine,
    CursorColumn,
    List,
    Spell,
    Diff,
    FoldEnable,
    WinFixWidth,
    WinFixHeight,
    WinFixBuf,
    ScrollBind,
    CursorBind,
    LineBreak,
    BreakIndent,
    SmoothScroll,
    RightLeft,
    NumberWidth,
    FoldLevel,
    FoldMinLines,
    FoldNestMax,
    ConcealLevel,
    ScrollOff,
    SideScrollOff,
    WinBlend,
    FoldMethod,
    FoldColumn,
    SignColumn,
    StatusLine,
    WinBar,
    WinHighlight,
    ColorColumn,
    CursorLineOpt,
    FoldExpr,
    FoldMarker,
    FoldText,
}

impl WinOptField {
    /// Resolves a canonical window-local option name (bytes) to its [`WinOptField`].
    pub fn from_name(name: &[u8]) -> Option<Self> {
        Some(match name {
            b"wrap" => Self::Wrap,
            b"number" => Self::Number,
            b"relativenumber" => Self::RelativeNumber,
            b"cursorline" => Self::CursorLine,
            b"cursorcolumn" => Self::CursorColumn,
            b"list" => Self::List,
            b"spell" => Self::Spell,
            b"diff" => Self::Diff,
            b"foldenable" => Self::FoldEnable,
            b"winfixwidth" => Self::WinFixWidth,
            b"winfixheight" => Self::WinFixHeight,
            b"winfixbuf" => Self::WinFixBuf,
            b"scrollbind" => Self::ScrollBind,
            b"cursorbind" => Self::CursorBind,
            b"linebreak" => Self::LineBreak,
            b"breakindent" => Self::BreakIndent,
            b"smoothscroll" => Self::SmoothScroll,
            b"rightleft" => Self::RightLeft,
            b"numberwidth" => Self::NumberWidth,
            b"foldlevel" => Self::FoldLevel,
            b"foldminlines" => Self::FoldMinLines,
            b"foldnestmax" => Self::FoldNestMax,
            b"conceallevel" => Self::ConcealLevel,
            b"scrolloff" => Self::ScrollOff,
            b"sidescrolloff" => Self::SideScrollOff,
            b"winblend" => Self::WinBlend,
            b"foldmethod" => Self::FoldMethod,
            b"foldcolumn" => Self::FoldColumn,
            b"signcolumn" => Self::SignColumn,
            b"statusline" => Self::StatusLine,
            b"winbar" => Self::WinBar,
            b"winhighlight" => Self::WinHighlight,
            b"colorcolumn" => Self::ColorColumn,
            b"cursorlineopt" => Self::CursorLineOpt,
            b"foldexpr" => Self::FoldExpr,
            b"foldmarker" => Self::FoldMarker,
            b"foldtext" => Self::FoldText,
            _ => return None,
        })
    }
}

/// Owned window-local options with Neovim default values.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WindowOptions {
    pub wrap: bool,
    pub number: bool,
    pub relativenumber: bool,
    pub cursorline: bool,
    pub cursorcolumn: bool,
    pub list: bool,
    pub spell: bool,
    pub diff: bool,
    pub foldenable: bool,
    pub winfixwidth: bool,
    pub winfixheight: bool,
    pub winfixbuf: bool,
    pub scrollbind: bool,
    pub cursorbind: bool,
    pub linebreak: bool,
    pub breakindent: bool,
    pub smoothscroll: bool,
    pub rightleft: bool,
    pub numberwidth: i64,
    pub foldlevel: i64,
    pub foldminlines: i64,
    pub foldnestmax: i64,
    pub conceallevel: i64,
    pub scrolloff: i64,
    pub sidescrolloff: i64,
    pub winblend: i64,
    pub foldmethod: Vec<u8>,
    pub foldcolumn: Vec<u8>,
    pub signcolumn: Vec<u8>,
    pub statusline: Vec<u8>,
    pub winbar: Vec<u8>,
    pub winhighlight: Vec<u8>,
    pub colorcolumn: Vec<u8>,
    pub cursorlineopt: Vec<u8>,
    pub foldexpr: Vec<u8>,
    pub foldmarker: Vec<u8>,
    pub foldtext: Vec<u8>,
}

impl Default for WindowOptions {
    fn default() -> Self {
        Self {
            wrap: true,
            number: false,
            relativenumber: false,
            cursorline: false,
            cursorcolumn: false,
            list: false,
            spell: false,
            diff: false,
            foldenable: true,
            winfixwidth: false,
            winfixheight: false,
            winfixbuf: false,
            scrollbind: false,
            cursorbind: false,
            linebreak: false,
            breakindent: false,
            smoothscroll: false,
            rightleft: false,
            numberwidth: 4,
            foldlevel: 0,
            foldminlines: 1,
            foldnestmax: 20,
            conceallevel: 0,
            scrolloff: -1,
            sidescrolloff: -1,
            winblend: 0,
            foldmethod: b"manual".to_vec(),
            foldcolumn: b"0".to_vec(),
            signcolumn: b"auto".to_vec(),
            statusline: Vec::new(),
            winbar: Vec::new(),
            winhighlight: Vec::new(),
            colorcolumn: Vec::new(),
            cursorlineopt: b"both".to_vec(),
            foldexpr: b"0".to_vec(),
            foldmarker: b"{{{,}}}".to_vec(),
            foldtext: b"foldtext()".to_vec(),
        }
    }
}

impl WindowOptions {
    /// Reads a typed window-local option value.
    pub fn get(&self, field: WinOptField) -> WinOptValue {
        match field {
            WinOptField::Wrap => WinOptValue::Bool(self.wrap),
            WinOptField::Number => WinOptValue::Bool(self.number),
            WinOptField::RelativeNumber => WinOptValue::Bool(self.relativenumber),
            WinOptField::CursorLine => WinOptValue::Bool(self.cursorline),
            WinOptField::CursorColumn => WinOptValue::Bool(self.cursorcolumn),
            WinOptField::List => WinOptValue::Bool(self.list),
            WinOptField::Spell => WinOptValue::Bool(self.spell),
            WinOptField::Diff => WinOptValue::Bool(self.diff),
            WinOptField::FoldEnable => WinOptValue::Bool(self.foldenable),
            WinOptField::WinFixWidth => WinOptValue::Bool(self.winfixwidth),
            WinOptField::WinFixHeight => WinOptValue::Bool(self.winfixheight),
            WinOptField::WinFixBuf => WinOptValue::Bool(self.winfixbuf),
            WinOptField::ScrollBind => WinOptValue::Bool(self.scrollbind),
            WinOptField::CursorBind => WinOptValue::Bool(self.cursorbind),
            WinOptField::LineBreak => WinOptValue::Bool(self.linebreak),
            WinOptField::BreakIndent => WinOptValue::Bool(self.breakindent),
            WinOptField::SmoothScroll => WinOptValue::Bool(self.smoothscroll),
            WinOptField::RightLeft => WinOptValue::Bool(self.rightleft),
            WinOptField::NumberWidth => WinOptValue::Number(self.numberwidth),
            WinOptField::FoldLevel => WinOptValue::Number(self.foldlevel),
            WinOptField::FoldMinLines => WinOptValue::Number(self.foldminlines),
            WinOptField::FoldNestMax => WinOptValue::Number(self.foldnestmax),
            WinOptField::ConcealLevel => WinOptValue::Number(self.conceallevel),
            WinOptField::ScrollOff => WinOptValue::Number(self.scrolloff),
            WinOptField::SideScrollOff => WinOptValue::Number(self.sidescrolloff),
            WinOptField::WinBlend => WinOptValue::Number(self.winblend),
            WinOptField::FoldMethod => WinOptValue::String(self.foldmethod.clone()),
            WinOptField::FoldColumn => WinOptValue::String(self.foldcolumn.clone()),
            WinOptField::SignColumn => WinOptValue::String(self.signcolumn.clone()),
            WinOptField::StatusLine => WinOptValue::String(self.statusline.clone()),
            WinOptField::WinBar => WinOptValue::String(self.winbar.clone()),
            WinOptField::WinHighlight => WinOptValue::String(self.winhighlight.clone()),
            WinOptField::ColorColumn => WinOptValue::String(self.colorcolumn.clone()),
            WinOptField::CursorLineOpt => WinOptValue::String(self.cursorlineopt.clone()),
            WinOptField::FoldExpr => WinOptValue::String(self.foldexpr.clone()),
            WinOptField::FoldMarker => WinOptValue::String(self.foldmarker.clone()),
            WinOptField::FoldText => WinOptValue::String(self.foldtext.clone()),
        }
    }

    /// Writes a typed window-local option value; returns `false` on variant type mismatch.
    pub fn set(&mut self, field: WinOptField, value: WinOptValue) -> bool {
        match (field, value) {
            (WinOptField::Wrap, WinOptValue::Bool(v)) => self.wrap = v,
            (WinOptField::Number, WinOptValue::Bool(v)) => self.number = v,
            (WinOptField::RelativeNumber, WinOptValue::Bool(v)) => self.relativenumber = v,
            (WinOptField::CursorLine, WinOptValue::Bool(v)) => self.cursorline = v,
            (WinOptField::CursorColumn, WinOptValue::Bool(v)) => self.cursorcolumn = v,
            (WinOptField::List, WinOptValue::Bool(v)) => self.list = v,
            (WinOptField::Spell, WinOptValue::Bool(v)) => self.spell = v,
            (WinOptField::Diff, WinOptValue::Bool(v)) => self.diff = v,
            (WinOptField::FoldEnable, WinOptValue::Bool(v)) => self.foldenable = v,
            (WinOptField::WinFixWidth, WinOptValue::Bool(v)) => self.winfixwidth = v,
            (WinOptField::WinFixHeight, WinOptValue::Bool(v)) => self.winfixheight = v,
            (WinOptField::WinFixBuf, WinOptValue::Bool(v)) => self.winfixbuf = v,
            (WinOptField::ScrollBind, WinOptValue::Bool(v)) => self.scrollbind = v,
            (WinOptField::CursorBind, WinOptValue::Bool(v)) => self.cursorbind = v,
            (WinOptField::LineBreak, WinOptValue::Bool(v)) => self.linebreak = v,
            (WinOptField::BreakIndent, WinOptValue::Bool(v)) => self.breakindent = v,
            (WinOptField::SmoothScroll, WinOptValue::Bool(v)) => self.smoothscroll = v,
            (WinOptField::RightLeft, WinOptValue::Bool(v)) => self.rightleft = v,
            (WinOptField::NumberWidth, WinOptValue::Number(v)) => self.numberwidth = v,
            (WinOptField::FoldLevel, WinOptValue::Number(v)) => self.foldlevel = v,
            (WinOptField::FoldMinLines, WinOptValue::Number(v)) => self.foldminlines = v,
            (WinOptField::FoldNestMax, WinOptValue::Number(v)) => self.foldnestmax = v,
            (WinOptField::ConcealLevel, WinOptValue::Number(v)) => self.conceallevel = v,
            (WinOptField::ScrollOff, WinOptValue::Number(v)) => self.scrolloff = v,
            (WinOptField::SideScrollOff, WinOptValue::Number(v)) => self.sidescrolloff = v,
            (WinOptField::WinBlend, WinOptValue::Number(v)) => self.winblend = v,
            (WinOptField::FoldMethod, WinOptValue::String(v)) => self.foldmethod = v,
            (WinOptField::FoldColumn, WinOptValue::String(v)) => self.foldcolumn = v,
            (WinOptField::SignColumn, WinOptValue::String(v)) => self.signcolumn = v,
            (WinOptField::StatusLine, WinOptValue::String(v)) => self.statusline = v,
            (WinOptField::WinBar, WinOptValue::String(v)) => self.winbar = v,
            (WinOptField::WinHighlight, WinOptValue::String(v)) => self.winhighlight = v,
            (WinOptField::ColorColumn, WinOptValue::String(v)) => self.colorcolumn = v,
            (WinOptField::CursorLineOpt, WinOptValue::String(v)) => self.cursorlineopt = v,
            (WinOptField::FoldExpr, WinOptValue::String(v)) => self.foldexpr = v,
            (WinOptField::FoldMarker, WinOptValue::String(v)) => self.foldmarker = v,
            (WinOptField::FoldText, WinOptValue::String(v)) => self.foldtext = v,
            _ => return false,
        }
        true
    }
}

/// Owned editor window state (Stage 3 replacement for C `win_T`).
#[derive(Clone)]
pub struct Window {
    pub handle: i32,
    pub buffer: BufferId,
    pub frame: Option<FrameId>,
    pub tabpage: Option<TabpageId>,
    pub cursor: Position,
    pub topline: i32,
    pub botline: i32,
    pub leftcol: i32,
    pub skipcol: i32,
    pub winrow: i32,
    pub wincol: i32,
    pub width: i32,
    pub height: i32,
    pub options: WindowOptions,
    pub float_config: Option<FloatConfig>,
    pub closing: bool,
}

impl Window {
    /// Creates a tiled window bound to `buffer`, optional `frame`, and optional `tabpage`.
    pub fn new(
        handle: i32,
        buffer: BufferId,
        frame: Option<FrameId>,
        tabpage: Option<TabpageId>,
        width: i32,
        height: i32,
    ) -> Self {
        Self {
            handle,
            buffer,
            frame,
            tabpage,
            cursor: Position {
                line: 1,
                col: 0,
                extra: 0,
            },
            topline: 1,
            botline: 2,
            leftcol: 0,
            skipcol: 0,
            winrow: 0,
            wincol: 0,
            width,
            height,
            options: WindowOptions::default(),
            float_config: None,
            closing: false,
        }
    }

    /// Returns `true` if this window is a floating window.
    #[inline]
    pub const fn is_floating(&self) -> bool {
        self.float_config.is_some()
    }
}

/// 100% Safe Rust arena and handle table for [`Window`] instances.
pub struct WindowStore {
    arena: SlotArena<WindowTag, Window>,
    curwin: Option<WindowId>,
    prevwin: Option<WindowId>,
    next_handle: i32,
}

impl Default for WindowStore {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl WindowStore {
    /// Creates an empty [`WindowStore`] with Neovim window handles starting at `1000`.
    #[inline]
    pub const fn new() -> Self {
        Self {
            arena: SlotArena::new(),
            curwin: None,
            prevwin: None,
            next_handle: LOWEST_WIN_ID,
        }
    }

    /// Returns the number of live windows.
    #[inline]
    pub const fn len(&self) -> usize {
        self.arena.len()
    }

    /// Returns `true` if no live windows are stored.
    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.arena.is_empty()
    }

    /// Clears all windows and invalidates all outstanding [`WindowId`]s.
    pub fn clear(&mut self) {
        self.arena.clear();
        self.curwin = None;
        self.prevwin = None;
    }

    /// Returns the current active [`WindowId`], if any.
    #[inline]
    pub const fn curwin_id(&self) -> Option<WindowId> {
        self.curwin
    }

    /// Returns the previous [`WindowId`], if any.
    #[inline]
    pub const fn prevwin_id(&self) -> Option<WindowId> {
        self.prevwin
    }

    /// Sets `curwin` to `id` (recording the prior `curwin` as `prevwin`).
    /// Returns `false` if `id` is stale or missing.
    pub fn set_curwin(&mut self, id: WindowId) -> bool {
        if !self.arena.contains(id) {
            return false;
        }
        if self.curwin != Some(id) {
            self.prevwin = self.curwin;
            self.curwin = Some(id);
        }
        true
    }

    fn alloc_handle(&mut self) -> i32 {
        let h = self.next_handle;
        self.next_handle = self.next_handle.wrapping_add(1).max(LOWEST_WIN_ID);
        h
    }

    /// Opens a tiled window and assigns the next monotonic Neovim window handle.
    pub fn open_window(
        &mut self,
        buffer: BufferId,
        frame: Option<FrameId>,
        tabpage: Option<TabpageId>,
        width: i32,
        height: i32,
    ) -> WindowId {
        let handle = self.alloc_handle();
        let id = self
            .arena
            .insert(Window::new(handle, buffer, frame, tabpage, width, height));
        if self.curwin.is_none() {
            self.curwin = Some(id);
        }
        id
    }

    /// Opens a floating window with `config` and assigns the next monotonic Neovim handle.
    pub fn open_float(
        &mut self,
        buffer: BufferId,
        tabpage: Option<TabpageId>,
        config: FloatConfig,
    ) -> WindowId {
        let handle = self.alloc_handle();
        let mut win = Window::new(handle, buffer, None, tabpage, config.width, config.height);
        win.float_config = Some(config);
        let id = self.arena.insert(win);
        if self.curwin.is_none() {
            self.curwin = Some(id);
        }
        id
    }

    /// Closes and removes `id`, clearing `curwin`/`prevwin` if they referenced `id`.
    /// Returns `None` if `id` is already stale.
    pub fn close_window(&mut self, id: WindowId) -> Option<Window> {
        let removed = self.arena.remove(id)?;
        if self.prevwin == Some(id) {
            self.prevwin = None;
        }
        if self.curwin == Some(id) {
            self.curwin = self
                .prevwin
                .filter(|&p| self.arena.contains(p))
                .or_else(|| self.arena.ids().next());
        }
        Some(removed)
    }

    /// Returns a shared reference to a live [`Window`].
    #[inline]
    pub fn get(&self, id: WindowId) -> Option<&Window> {
        self.arena.get(id)
    }

    /// Returns a mutable reference to a live [`Window`].
    #[inline]
    pub fn get_mut(&mut self, id: WindowId) -> Option<&mut Window> {
        self.arena.get_mut(id)
    }

    /// Returns `true` if `id` refers to a currently live window.
    #[inline]
    pub fn contains(&self, id: WindowId) -> bool {
        self.arena.contains(id)
    }

    /// Iterates over all live `(WindowId, &Window)` pairs.
    #[inline]
    pub fn iter(&self) -> impl Iterator<Item = (WindowId, &Window)> {
        self.arena.iter()
    }

    /// Looks up a live window by its Neovim handle (`>= 1000`).
    pub fn by_handle(&self, handle: i32) -> Option<WindowId> {
        self.arena
            .iter()
            .find_map(|(id, w)| (w.handle == handle).then_some(id))
    }

    /// Returns all live windows belonging to `tabpage`.
    pub fn windows_in_tab(&self, tabpage: TabpageId) -> Vec<WindowId> {
        self.arena
            .iter()
            .filter_map(|(id, w)| (w.tabpage == Some(tabpage)).then_some(id))
            .collect()
    }

    /// Returns all live windows currently displaying `buffer`.
    pub fn windows_for_buffer(&self, buffer: BufferId) -> Vec<WindowId> {
        self.arena
            .iter()
            .filter_map(|(id, w)| (w.buffer == buffer).then_some(id))
            .collect()
    }

    /// Reads a window-local option via [`WinOptField`]; returns `None` if `id` is stale.
    #[inline]
    pub fn get_option(&self, id: WindowId, field: WinOptField) -> Option<WinOptValue> {
        self.arena.get(id).map(|w| w.options.get(field))
    }

    /// Writes a window-local option via [`WinOptField`]; returns `false` if `id` is stale
    /// or `value` does not match `field`'s type.
    #[inline]
    pub fn set_option(&mut self, id: WindowId, field: WinOptField, value: WinOptValue) -> bool {
        self.arena
            .get_mut(id)
            .is_some_and(|w| w.options.set(field, value))
    }
}

thread_local! {
    static WINDOW_ARENA: RefCell<WindowStore> = const { RefCell::new(WindowStore::new()) };
}

/// Returns the active [`WindowId`] from the thread-local store.
#[inline]
pub fn curwin_id() -> Option<WindowId> {
    WINDOW_ARENA.with(|store| store.borrow().curwin_id())
}

/// Runs `f` with a short-lived shared borrow of `id`, returning `None` if `id` is stale.
#[inline]
pub fn with_window<R>(id: WindowId, f: impl FnOnce(&Window) -> R) -> Option<R> {
    WINDOW_ARENA.with(|store| store.borrow().get(id).map(f))
}

/// Runs `f` with a short-lived mutable borrow of `id`, returning `None` if `id` is stale.
#[inline]
pub fn with_window_mut<R>(id: WindowId, f: impl FnOnce(&mut Window) -> R) -> Option<R> {
    WINDOW_ARENA.with(|store| store.borrow_mut().get_mut(id).map(f))
}

/// Looks up a live window in the thread-local store by its Neovim handle (`>= 1000`).
#[inline]
pub fn window_by_handle(handle: i32) -> Option<WindowId> {
    WINDOW_ARENA.with(|store| store.borrow().by_handle(handle))
}

/// Runs `f` with a short-lived shared borrow of the thread-local [`WindowStore`].
#[inline]
pub fn with_window_store<R>(f: impl FnOnce(&WindowStore) -> R) -> R {
    WINDOW_ARENA.with(|store| f(&store.borrow()))
}

/// Runs `f` with a short-lived mutable borrow of the thread-local [`WindowStore`].
#[inline]
pub fn with_window_store_mut<R>(f: impl FnOnce(&mut WindowStore) -> R) -> R {
    WINDOW_ARENA.with(|store| f(&mut store.borrow_mut()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use reovim_base::arena::{BufferTag, FrameTag, SlotArena, TabpageTag};

    fn make_context() -> (BufferId, BufferId, FrameId, TabpageId, TabpageId) {
        let mut bufs: SlotArena<BufferTag, usize> = SlotArena::new();
        let mut frames: SlotArena<FrameTag, usize> = SlotArena::new();
        let mut tabs: SlotArena<TabpageTag, usize> = SlotArena::new();
        (
            bufs.insert(1),
            bufs.insert(2),
            frames.insert(1),
            tabs.insert(1),
            tabs.insert(2),
        )
    }

    #[test]
    fn window_options_typed_get_set_and_type_mismatch() {
        let (b1, _, f1, t1, _) = make_context();
        let mut store = WindowStore::new();
        let w = store.open_window(b1, Some(f1), Some(t1), 80, 24);

        assert_eq!(
            store.get_option(w, WinOptField::Wrap),
            Some(WinOptValue::Bool(true))
        );
        assert_eq!(
            store.get_option(w, WinOptField::NumberWidth),
            Some(WinOptValue::Number(4))
        );
        assert_eq!(
            store.get_option(w, WinOptField::FoldMethod),
            Some(WinOptValue::String(b"manual".to_vec()))
        );

        assert!(store.set_option(w, WinOptField::Wrap, WinOptValue::Bool(false)));
        assert!(store.set_option(w, WinOptField::Number, WinOptValue::Bool(true)));
        assert!(store.set_option(w, WinOptField::FoldLevel, WinOptValue::Number(3)));
        assert!(store.set_option(
            w,
            WinOptField::FoldMethod,
            WinOptValue::String(b"indent".to_vec())
        ));
        // Type mismatch must be rejected without mutating state.
        assert!(!store.set_option(w, WinOptField::Wrap, WinOptValue::Number(1)));
        assert_eq!(
            store.get_option(w, WinOptField::Wrap),
            Some(WinOptValue::Bool(false))
        );
        assert_eq!(
            WinOptField::from_name(b"winfixbuf"),
            Some(WinOptField::WinFixBuf)
        );
        assert_eq!(WinOptField::from_name(b"nonexistent"), None);
    }

    #[test]
    fn open_float_and_handle_lookup_start_at_1000() {
        let (b1, _, f1, t1, _) = make_context();
        let mut store = WindowStore::new();
        let tiled = store.open_window(b1, Some(f1), Some(t1), 80, 24);
        let float_w = store.open_float(
            b1,
            Some(t1),
            FloatConfig {
                width: 30,
                height: 10,
                ..FloatConfig::default()
            },
        );

        assert_eq!(store.get(tiled).map(|w| w.handle), Some(1000));
        assert_eq!(store.get(float_w).map(|w| w.handle), Some(1001));
        assert_eq!(store.by_handle(1000), Some(tiled));
        assert_eq!(store.by_handle(1001), Some(float_w));
        assert!(!store.get(tiled).expect("tiled").is_floating());
        assert!(store.get(float_w).expect("float").is_floating());
    }

    #[test]
    fn winclosed_reentrancy_invalidates_closed_window_id() {
        with_window_store_mut(|s| s.clear());
        let (b1, _, f1, t1, _) = make_context();
        let w1 = with_window_store_mut(|s| s.open_window(b1, Some(f1), Some(t1), 80, 24));
        let w2 = with_window_store_mut(|s| s.open_window(b1, Some(f1), Some(t1), 40, 24));
        assert!(with_window_store_mut(|s| s.set_curwin(w2)));
        assert_eq!(curwin_id(), Some(w2));

        // Simulate `WinClosed` firing while iterating windows in tab t1.
        let snapshot = with_window_store(|s| s.windows_in_tab(t1));
        let mut live_handles = Vec::new();
        for id in snapshot {
            if id == w1 {
                assert!(with_window_store_mut(|s| s.close_window(w2)).is_some());
            }
            if let Some(h) = with_window(id, |w| w.handle) {
                live_handles.push((id, h));
            }
        }

        assert_eq!(live_handles.len(), 1);
        assert_eq!(live_handles[0].0, w1);
        assert_eq!(curwin_id(), Some(w1));
        assert_eq!(with_window(w2, |w| w.handle), None);
        assert_eq!(window_by_handle(live_handles[0].1), Some(w1));

        with_window_store_mut(|s| s.clear());
    }

    #[test]
    fn windows_for_buffer_and_tab_filter_accurately() {
        let (b1, b2, f1, t1, t2) = make_context();
        let mut store = WindowStore::new();
        let w1 = store.open_window(b1, Some(f1), Some(t1), 80, 24);
        let w2 = store.open_window(b2, Some(f1), Some(t1), 80, 24);
        let w3 = store.open_window(b1, Some(f1), Some(t2), 80, 24);

        assert_eq!(store.windows_in_tab(t1), vec![w1, w2]);
        assert_eq!(store.windows_in_tab(t2), vec![w3]);
        assert_eq!(store.windows_for_buffer(b1), vec![w1, w3]);
        assert_eq!(store.windows_for_buffer(b2), vec![w2]);
    }

    #[test]
    fn zero_unsafe_in_win_store() {
        let src = include_str!("win_store.rs");
        let code_before_tests = src.split("#[cfg(test)]").next().unwrap_or(src);
        assert!(
            !code_before_tests.contains("unsafe"),
            "win_store.rs must contain zero `unsafe` keywords"
        );
    }
}
