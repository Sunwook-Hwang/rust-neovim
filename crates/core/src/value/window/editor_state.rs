//! Pure Safe Rust unified `EditorState` and `EditorGlobals` facade wiring together
//! `TabpageStore`, `WindowStore`, and `BufferStore`.
//!
//! Stage 3 Task 6a foundation: single owner of all four generational entity arenas plus
//! typed scalar editor globals and an `FfiMirrorSnapshot` for synchronizing the 12
//! `KEPT_STATICS` at the outermost LuaJIT FFI boundary — in 100% Safe Rust.

use super::buffer_store::BufferStore;
use super::tabpage_store::TabpageStore;
use super::win_store::WindowStore;
use reovim_base::arena::{BufferId, FrameId, TabpageId, WindowId};
use reovim_base::frame_store::Frame;
use std::cell::RefCell;

/// Snapshot of the core scalar globals mirrored to the 12 `KEPT_STATICS` for LuaJIT `ffi.C`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FfiMirrorSnapshot {
    pub columns: i32,
    pub rows: i32,
    pub state: i32,
}

/// Typed scalar editor globals (Stage 3 replacement for non-FFI `globals_retired` byte-bags).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EditorGlobals {
    pub columns: i32,
    pub rows: i32,
    pub state: i32,
    pub vgetc_busy: i32,
    pub redrawing_disabled: i32,
    pub msg_silent: i32,
    pub cmdheight: i32,
    pub exiting: bool,
    pub full_screen: bool,
}

impl Default for EditorGlobals {
    fn default() -> Self {
        Self {
            columns: 80,
            rows: 24,
            state: 0x01, // MODE_NORMAL
            vgetc_busy: 0,
            redrawing_disabled: 0,
            msg_silent: 0,
            cmdheight: 1,
            exiting: false,
            full_screen: false,
        }
    }
}

impl EditorGlobals {
    /// Produces the FFI-mirror scalar snapshot for synchronizing `KEPT_STATICS`.
    #[inline]
    pub const fn ffi_mirror_snapshot(&self) -> FfiMirrorSnapshot {
        FfiMirrorSnapshot {
            columns: self.columns,
            rows: self.rows,
            state: self.state,
        }
    }
}

/// Single-owner Stage 3 editor state coordinating all four generational arenas and globals.
#[derive(Default)]
pub struct EditorState {
    pub buffers: BufferStore,
    pub windows: WindowStore,
    pub tabpages: TabpageStore,
    pub globals: EditorGlobals,
}

impl EditorState {
    /// Creates an empty [`EditorState`].
    #[inline]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates an [`EditorState`] initialized with one tabpage, one leaf frame, one tiled
    /// window, and one listed empty buffer at `(columns, rows)`.
    pub fn new_with_initial_tab(
        columns: i32,
        rows: i32,
    ) -> (Self, TabpageId, FrameId, WindowId, BufferId) {
        let mut state = Self::new();
        state.globals.columns = columns;
        state.globals.rows = rows;
        let (tab, frame, win, buf) = state
            .open_tab(None)
            .expect("initial tab creation always succeeds");
        (state, tab, frame, win, buf)
    }

    /// Returns the currently active [`BufferId`], if any.
    #[inline]
    pub const fn curbuf_id(&self) -> Option<BufferId> {
        self.buffers.curbuf_id()
    }

    /// Returns the currently active [`WindowId`], if any.
    #[inline]
    pub const fn curwin_id(&self) -> Option<WindowId> {
        self.windows.curwin_id()
    }

    /// Returns the currently active [`TabpageId`], if any.
    #[inline]
    pub const fn curtab_id(&self) -> Option<TabpageId> {
        self.tabpages.curtab()
    }

    /// Returns the current [`FfiMirrorSnapshot`] of `columns`, `rows`, and `state`.
    #[inline]
    pub const fn ffi_mirror_snapshot(&self) -> FfiMirrorSnapshot {
        self.globals.ffi_mirror_snapshot()
    }

    /// Opens a new tabpage displaying `buf_id` (or a freshly allocated listed buffer if `None`),
    /// creating its root leaf frame and initial tiled window.
    pub fn open_tab(
        &mut self,
        buf_id: Option<BufferId>,
    ) -> Option<(TabpageId, FrameId, WindowId, BufferId)> {
        let buf = match buf_id {
            Some(id) if self.buffers.contains(id) => id,
            Some(_) => return None,
            None => self.buffers.create_buffer(None, true),
        };
        let w = self.globals.columns;
        let h = (self.globals.rows - self.globals.cmdheight).max(1);

        let win = self.windows.open_window(buf, None, None, w, h);
        let frame = FrameId::alloc(Frame {
            width: w,
            height: h,
            ..Frame::EMPTY
        });
        let tab = self.tabpages.create(frame, win, win, win);

        if let Some(win_obj) = self.windows.get_mut(win) {
            win_obj.frame = Some(frame);
            win_obj.tabpage = Some(tab);
        }
        if let Some(buf_obj) = self.buffers.get_mut(buf) {
            buf_obj.nwindows += 1;
        }
        self.tabpages.set_curtab(tab);
        self.windows.set_curwin(win);
        self.buffers.set_curbuf(buf);
        Some((tab, frame, win, buf))
    }

    /// Closes `tab_id`, reclaiming all of its windows and its root frame and updating `curtab`/`curwin`/`curbuf`.
    pub fn close_tab(&mut self, tab_id: TabpageId) -> bool {
        let Some(removed_tab) = self.tabpages.close(tab_id) else {
            return false;
        };
        for win_id in self.windows.windows_in_tab(tab_id) {
            if let Some(w) = self.windows.close_window(win_id)
                && let Some(b) = self.buffers.get_mut(w.buffer)
            {
                b.nwindows = (b.nwindows - 1).max(0);
            }
        }
        removed_tab.topframe.free();
        if let Some(active_tab) = self.tabpages.curtab()
            && let Some(active_win) = self.tabpages.get(active_tab).map(|tp| tp.curwin)
        {
            self.windows.set_curwin(active_win);
            if let Some(active_buf) = self.windows.get(active_win).map(|w| w.buffer) {
                self.buffers.set_curbuf(active_buf);
            }
        }
        true
    }

    /// Wipes `buf_id` from the buffer store; returns `false` if already stale.
    pub fn wipe_buffer(&mut self, buf_id: BufferId) -> bool {
        self.buffers.wipe_buffer(buf_id).is_some()
    }
}

thread_local! {
    static EDITOR_STATE: RefCell<EditorState> = RefCell::new(EditorState::new());
}

/// Runs `f` with a short-lived shared borrow of the thread-local [`EditorState`].
#[inline]
pub fn with_editor<R>(f: impl FnOnce(&EditorState) -> R) -> R {
    EDITOR_STATE.with(|s| f(&s.borrow()))
}

/// Runs `f` with a short-lived mutable borrow of the thread-local [`EditorState`].
#[inline]
pub fn with_editor_mut<R>(f: impl FnOnce(&mut EditorState) -> R) -> R {
    EDITOR_STATE.with(|s| f(&mut s.borrow_mut()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::window::buffer_store::{BufOptField, BufOptValue};
    use crate::value::window::win_store::{WinOptField, WinOptValue};

    #[test]
    fn open_and_close_tab_reclaims_windows_frames_and_decrements_nwindows() {
        let (mut ed, tab1, _, win1, buf1) = EditorState::new_with_initial_tab(80, 24);
        let (tab2, frame2, win2, buf2) = ed.open_tab(None).expect("open tab2");
        assert_eq!(ed.tabpages.len(), 2);
        assert_eq!(ed.curtab_id(), Some(tab2));
        assert_eq!(ed.curwin_id(), Some(win2));
        assert_eq!(ed.curbuf_id(), Some(buf2));

        assert!(ed.close_tab(tab2));
        assert_eq!(ed.tabpages.len(), 1);
        assert_eq!(ed.curtab_id(), Some(tab1));
        assert_eq!(ed.curwin_id(), Some(win1));
        assert_eq!(ed.curbuf_id(), Some(buf1));
        assert!(!ed.windows.contains(win2));
        assert!(!frame2.is_live());
        assert_eq!(ed.buffers.get(buf1).map(|b| b.nwindows), Some(1));
        assert_eq!(ed.buffers.get(buf2).map(|b| b.nwindows), Some(0));
    }

    #[test]
    fn ffi_mirror_snapshot_tracks_globals_mutations() {
        let (mut ed, _, _, _, _) = EditorState::new_with_initial_tab(120, 40);
        assert_eq!(
            ed.ffi_mirror_snapshot(),
            FfiMirrorSnapshot {
                columns: 120,
                rows: 40,
                state: 0x01,
            }
        );
        ed.globals.columns = 160;
        ed.globals.rows = 50;
        ed.globals.state = 0x10; // MODE_INSERT
        assert_eq!(
            ed.ffi_mirror_snapshot(),
            FfiMirrorSnapshot {
                columns: 160,
                rows: 50,
                state: 0x10,
            }
        );
    }

    #[test]
    fn option_access_through_editor_state_is_typed_and_isolated() {
        let (mut ed, _, _, win1, buf1) = EditorState::new_with_initial_tab(80, 24);
        assert!(
            ed.windows
                .set_option(win1, WinOptField::Number, WinOptValue::Bool(true))
        );
        assert!(
            ed.buffers
                .set_option(buf1, BufOptField::ShiftWidth, BufOptValue::Number(2))
        );
        assert_eq!(
            ed.windows.get_option(win1, WinOptField::Number),
            Some(WinOptValue::Bool(true))
        );
        assert_eq!(
            ed.buffers.get_option(buf1, BufOptField::ShiftWidth),
            Some(BufOptValue::Number(2))
        );
    }

    #[test]
    fn zero_unsafe_in_editor_state() {
        let src = include_str!("editor_state.rs");
        let code_before_tests = src.split("#[cfg(test)]").next().unwrap_or(src);
        assert!(
            !code_before_tests.contains("unsafe"),
            "editor_state.rs must contain zero `unsafe` keywords"
        );
    }
}
