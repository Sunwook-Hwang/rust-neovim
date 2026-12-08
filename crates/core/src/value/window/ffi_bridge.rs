//! Pure Safe Rust FFI boundary handle registry and typed option-name lookup bridge.
//!
//! Stage 3 Task 7a foundation: provides bidirectional integer handle (`i32`) <-> generational
//! [`BufferId`]/[`WindowId`]/[`TabpageId`] registration, `0 => current` resolution with liveness
//! checks against [`EditorState`], canonical + Vim short-alias option-name lookup for
//! [`BufOptField`] and [`WinOptField`], and typed handle-based option get/set helpers in 100%
//! Safe Rust.

use super::buffer_store::{BufOptField, BufOptValue};
use super::editor_state::EditorState;
use super::win_store::{WinOptField, WinOptValue};
use reovim_base::arena::{BufferId, TabpageId, WindowId};
use std::cell::RefCell;
use std::collections::HashMap;

/// Error returned by [`HandleRegistry`] typed option bridge operations.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FfiBridgeError {
    /// Handle did not resolve to a live buffer, window, or tabpage.
    InvalidHandle,
    /// Option name is not a recognized canonical name or Vim short alias.
    UnknownOption,
    /// Supplied option value variant does not match the option's static type.
    TypeMismatch,
}

/// Bidirectional registry mapping Neovim integer handles (`fnum`, `win_handle`, `tab_handle`)
/// to generational [`BufferId`], [`WindowId`], and [`TabpageId`] handles.
#[derive(Default, Debug)]
pub struct HandleRegistry {
    buf_by_handle: HashMap<i32, BufferId>,
    handle_by_buf: HashMap<BufferId, i32>,
    win_by_handle: HashMap<i32, WindowId>,
    handle_by_win: HashMap<WindowId, i32>,
    tab_by_handle: HashMap<i32, TabpageId>,
    handle_by_tab: HashMap<TabpageId, i32>,
}

impl HandleRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.buf_by_handle.clear();
        self.handle_by_buf.clear();
        self.win_by_handle.clear();
        self.handle_by_win.clear();
        self.tab_by_handle.clear();
        self.handle_by_tab.clear();
    }

    pub fn register_buffer(&mut self, handle: i32, id: BufferId) {
        if let Some(old_id) = self.buf_by_handle.insert(handle, id) {
            self.handle_by_buf.remove(&old_id);
        }
        if let Some(old_handle) = self.handle_by_buf.insert(id, handle)
            && old_handle != handle
        {
            self.buf_by_handle.remove(&old_handle);
        }
    }

    pub fn unregister_buffer(&mut self, id: BufferId) -> Option<i32> {
        let handle = self.handle_by_buf.remove(&id)?;
        self.buf_by_handle.remove(&handle);
        Some(handle)
    }

    pub fn unregister_buffer_handle(&mut self, handle: i32) -> Option<BufferId> {
        let id = self.buf_by_handle.remove(&handle)?;
        self.handle_by_buf.remove(&id);
        Some(id)
    }

    pub fn buffer_id(&self, handle: i32) -> Option<BufferId> {
        self.buf_by_handle.get(&handle).copied()
    }

    pub fn buffer_handle(&self, id: BufferId) -> Option<i32> {
        self.handle_by_buf.get(&id).copied()
    }

    pub fn register_window(&mut self, handle: i32, id: WindowId) {
        if let Some(old_id) = self.win_by_handle.insert(handle, id) {
            self.handle_by_win.remove(&old_id);
        }
        if let Some(old_handle) = self.handle_by_win.insert(id, handle)
            && old_handle != handle
        {
            self.win_by_handle.remove(&old_handle);
        }
    }

    pub fn unregister_window(&mut self, id: WindowId) -> Option<i32> {
        let handle = self.handle_by_win.remove(&id)?;
        self.win_by_handle.remove(&handle);
        Some(handle)
    }

    pub fn unregister_window_handle(&mut self, handle: i32) -> Option<WindowId> {
        let id = self.win_by_handle.remove(&handle)?;
        self.handle_by_win.remove(&id);
        Some(id)
    }

    pub fn window_id(&self, handle: i32) -> Option<WindowId> {
        self.win_by_handle.get(&handle).copied()
    }

    pub fn window_handle(&self, id: WindowId) -> Option<i32> {
        self.handle_by_win.get(&id).copied()
    }

    pub fn register_tabpage(&mut self, handle: i32, id: TabpageId) {
        if let Some(old_id) = self.tab_by_handle.insert(handle, id) {
            self.handle_by_tab.remove(&old_id);
        }
        if let Some(old_handle) = self.handle_by_tab.insert(id, handle)
            && old_handle != handle
        {
            self.tab_by_handle.remove(&old_handle);
        }
    }

    pub fn unregister_tabpage(&mut self, id: TabpageId) -> Option<i32> {
        let handle = self.handle_by_tab.remove(&id)?;
        self.tab_by_handle.remove(&handle);
        Some(handle)
    }

    pub fn unregister_tabpage_handle(&mut self, handle: i32) -> Option<TabpageId> {
        let id = self.tab_by_handle.remove(&handle)?;
        self.handle_by_tab.remove(&id);
        Some(id)
    }

    pub fn tabpage_id(&self, handle: i32) -> Option<TabpageId> {
        self.tab_by_handle.get(&handle).copied()
    }

    pub fn tabpage_handle(&self, id: TabpageId) -> Option<i32> {
        self.handle_by_tab.get(&id).copied()
    }

    /// Rebuilds the registry from all live entries in [`EditorState`].
    pub fn sync_from_editor(&mut self, state: &EditorState) {
        self.clear();
        for (id, buf) in state.buffers.iter() {
            self.register_buffer(buf.fnum, id);
        }
        for (id, win) in state.windows.iter() {
            self.register_window(win.handle, id);
        }
        for (id, tp) in state.tabpages.iter() {
            self.register_tabpage(tp.handle, id);
        }
    }

    /// Resolves a Neovim buffer handle (`0` means current buffer) and verifies liveness.
    pub fn resolve_buffer(&self, state: &EditorState, handle: i32) -> Option<BufferId> {
        let id = if handle == 0 {
            state.curbuf_id()?
        } else {
            self.buffer_id(handle)?
        };
        state.buffers.get(id).map(|_| id)
    }

    /// Resolves a Neovim window handle (`0` means current window) and verifies liveness.
    pub fn resolve_window(&self, state: &EditorState, handle: i32) -> Option<WindowId> {
        let id = if handle == 0 {
            state.curwin_id()?
        } else {
            self.window_id(handle)?
        };
        state.windows.get(id).map(|_| id)
    }

    /// Resolves a Neovim tabpage handle (`0` means current tabpage) and verifies liveness.
    pub fn resolve_tabpage(&self, state: &EditorState, handle: i32) -> Option<TabpageId> {
        let id = if handle == 0 {
            state.curtab_id()?
        } else {
            self.tabpage_id(handle)?
        };
        state.tabpages.get(id).map(|_| id)
    }

    /// Reads a typed buffer-local option by Neovim buffer handle (`0` = current) and option name.
    pub fn get_buf_opt(
        &self,
        state: &EditorState,
        handle: i32,
        name: &[u8],
    ) -> Result<BufOptValue, FfiBridgeError> {
        let field = resolve_buf_opt_field(name).ok_or(FfiBridgeError::UnknownOption)?;
        let id = self
            .resolve_buffer(state, handle)
            .ok_or(FfiBridgeError::InvalidHandle)?;
        state
            .buffers
            .get_option(id, field)
            .ok_or(FfiBridgeError::InvalidHandle)
    }

    /// Writes a typed buffer-local option by Neovim buffer handle (`0` = current) and option name.
    pub fn set_buf_opt(
        &self,
        state: &mut EditorState,
        handle: i32,
        name: &[u8],
        value: BufOptValue,
    ) -> Result<(), FfiBridgeError> {
        let field = resolve_buf_opt_field(name).ok_or(FfiBridgeError::UnknownOption)?;
        let id = self
            .resolve_buffer(state, handle)
            .ok_or(FfiBridgeError::InvalidHandle)?;
        if state.buffers.set_option(id, field, value) {
            Ok(())
        } else {
            Err(FfiBridgeError::TypeMismatch)
        }
    }

    /// Reads a typed window-local option by Neovim window handle (`0` = current) and option name.
    pub fn get_win_opt(
        &self,
        state: &EditorState,
        handle: i32,
        name: &[u8],
    ) -> Result<WinOptValue, FfiBridgeError> {
        let field = resolve_win_opt_field(name).ok_or(FfiBridgeError::UnknownOption)?;
        let id = self
            .resolve_window(state, handle)
            .ok_or(FfiBridgeError::InvalidHandle)?;
        state
            .windows
            .get_option(id, field)
            .ok_or(FfiBridgeError::InvalidHandle)
    }

    /// Writes a typed window-local option by Neovim window handle (`0` = current) and option name.
    pub fn set_win_opt(
        &self,
        state: &mut EditorState,
        handle: i32,
        name: &[u8],
        value: WinOptValue,
    ) -> Result<(), FfiBridgeError> {
        let field = resolve_win_opt_field(name).ok_or(FfiBridgeError::UnknownOption)?;
        let id = self
            .resolve_window(state, handle)
            .ok_or(FfiBridgeError::InvalidHandle)?;
        if state.windows.set_option(id, field, value) {
            Ok(())
        } else {
            Err(FfiBridgeError::TypeMismatch)
        }
    }
}

/// Resolves a canonical buffer-local option name or standard Vim short alias to [`BufOptField`].
pub fn resolve_buf_opt_field(name: &[u8]) -> Option<BufOptField> {
    if let Some(field) = BufOptField::from_name(name) {
        return Some(field);
    }
    Some(match name {
        b"ma" => BufOptField::Modifiable,
        b"mod" => BufOptField::Modified,
        b"ro" => BufOptField::ReadOnly,
        b"swf" => BufOptField::SwapFile,
        b"et" => BufOptField::ExpandTab,
        b"ai" => BufOptField::AutoIndent,
        b"si" => BufOptField::SmartIndent,
        b"cin" => BufOptField::CIndent,
        b"bin" => BufOptField::Binary,
        b"eol" => BufOptField::EndOfLine,
        b"fixeol" => BufOptField::FixEndOfLine,
        b"bl" => BufOptField::BufListed,
        b"ci" => BufOptField::CopyIndent,
        b"pi" => BufOptField::PreserveIndent,
        b"ml" => BufOptField::Modeline,
        b"udf" => BufOptField::UndoFile,
        b"sw" => BufOptField::ShiftWidth,
        b"ts" => BufOptField::TabStop,
        b"sts" => BufOptField::SoftTabStop,
        b"tw" => BufOptField::TextWidth,
        b"ul" => BufOptField::UndoLevels,
        b"sb" => BufOptField::ScrollBack,
        b"smc" => BufOptField::SynMaxCol,
        b"bt" => BufOptField::BufType,
        b"bh" => BufOptField::BufHidden,
        b"ft" => BufOptField::FileType,
        b"ff" => BufOptField::FileFormat,
        b"fenc" => BufOptField::FileEncoding,
        b"syn" => BufOptField::Syntax,
        b"kmp" => BufOptField::Keymap,
        b"cms" => BufOptField::CommentString,
        b"fo" => BufOptField::FormatOptions,
        b"isk" => BufOptField::IsKeyword,
        b"ofu" => BufOptField::OmniFunc,
        b"cfu" => BufOptField::CompleteFunc,
        b"tfu" => BufOptField::TagFunc,
        b"inde" => BufOptField::IndentExpr,
        _ => return None,
    })
}

/// Returns the canonical option name for a [`BufOptField`].
pub fn buf_opt_canonical_name(field: BufOptField) -> &'static [u8] {
    match field {
        BufOptField::Modifiable => b"modifiable",
        BufOptField::Modified => b"modified",
        BufOptField::ReadOnly => b"readonly",
        BufOptField::SwapFile => b"swapfile",
        BufOptField::ExpandTab => b"expandtab",
        BufOptField::AutoIndent => b"autoindent",
        BufOptField::SmartIndent => b"smartindent",
        BufOptField::CIndent => b"cindent",
        BufOptField::Binary => b"binary",
        BufOptField::EndOfLine => b"endofline",
        BufOptField::FixEndOfLine => b"fixendofline",
        BufOptField::Bomb => b"bomb",
        BufOptField::BufListed => b"buflisted",
        BufOptField::CopyIndent => b"copyindent",
        BufOptField::PreserveIndent => b"preserveindent",
        BufOptField::Modeline => b"modeline",
        BufOptField::UndoFile => b"undofile",
        BufOptField::ShiftWidth => b"shiftwidth",
        BufOptField::TabStop => b"tabstop",
        BufOptField::SoftTabStop => b"softtabstop",
        BufOptField::TextWidth => b"textwidth",
        BufOptField::UndoLevels => b"undolevels",
        BufOptField::ScrollBack => b"scrollback",
        BufOptField::SynMaxCol => b"synmaxcol",
        BufOptField::BufType => b"buftype",
        BufOptField::BufHidden => b"bufhidden",
        BufOptField::FileType => b"filetype",
        BufOptField::FileFormat => b"fileformat",
        BufOptField::FileEncoding => b"fileencoding",
        BufOptField::Syntax => b"syntax",
        BufOptField::Keymap => b"keymap",
        BufOptField::CommentString => b"commentstring",
        BufOptField::FormatOptions => b"formatoptions",
        BufOptField::IsKeyword => b"iskeyword",
        BufOptField::OmniFunc => b"omnifunc",
        BufOptField::CompleteFunc => b"completefunc",
        BufOptField::TagFunc => b"tagfunc",
        BufOptField::IndentExpr => b"indentexpr",
    }
}

/// Resolves a canonical window-local option name or standard Vim short alias to [`WinOptField`].
pub fn resolve_win_opt_field(name: &[u8]) -> Option<WinOptField> {
    if let Some(field) = WinOptField::from_name(name) {
        return Some(field);
    }
    Some(match name {
        b"nu" => WinOptField::Number,
        b"rnu" => WinOptField::RelativeNumber,
        b"cul" => WinOptField::CursorLine,
        b"cuc" => WinOptField::CursorColumn,
        b"fen" => WinOptField::FoldEnable,
        b"wfw" => WinOptField::WinFixWidth,
        b"wfh" => WinOptField::WinFixHeight,
        b"wfb" => WinOptField::WinFixBuf,
        b"scb" => WinOptField::ScrollBind,
        b"crb" => WinOptField::CursorBind,
        b"lbr" => WinOptField::LineBreak,
        b"bri" => WinOptField::BreakIndent,
        b"sms" => WinOptField::SmoothScroll,
        b"rl" => WinOptField::RightLeft,
        b"nuw" => WinOptField::NumberWidth,
        b"fdl" => WinOptField::FoldLevel,
        b"fml" => WinOptField::FoldMinLines,
        b"fdn" => WinOptField::FoldNestMax,
        b"cole" => WinOptField::ConcealLevel,
        b"so" => WinOptField::ScrollOff,
        b"siso" => WinOptField::SideScrollOff,
        b"winbl" => WinOptField::WinBlend,
        b"fdm" => WinOptField::FoldMethod,
        b"fdc" => WinOptField::FoldColumn,
        b"scl" => WinOptField::SignColumn,
        b"stl" => WinOptField::StatusLine,
        b"wbr" => WinOptField::WinBar,
        b"winhl" => WinOptField::WinHighlight,
        b"cc" => WinOptField::ColorColumn,
        b"culopt" => WinOptField::CursorLineOpt,
        b"fde" => WinOptField::FoldExpr,
        b"fmr" => WinOptField::FoldMarker,
        b"fdt" => WinOptField::FoldText,
        _ => return None,
    })
}

/// Returns the canonical option name for a [`WinOptField`].
pub fn win_opt_canonical_name(field: WinOptField) -> &'static [u8] {
    match field {
        WinOptField::Wrap => b"wrap",
        WinOptField::Number => b"number",
        WinOptField::RelativeNumber => b"relativenumber",
        WinOptField::CursorLine => b"cursorline",
        WinOptField::CursorColumn => b"cursorcolumn",
        WinOptField::List => b"list",
        WinOptField::Spell => b"spell",
        WinOptField::Diff => b"diff",
        WinOptField::FoldEnable => b"foldenable",
        WinOptField::WinFixWidth => b"winfixwidth",
        WinOptField::WinFixHeight => b"winfixheight",
        WinOptField::WinFixBuf => b"winfixbuf",
        WinOptField::ScrollBind => b"scrollbind",
        WinOptField::CursorBind => b"cursorbind",
        WinOptField::LineBreak => b"linebreak",
        WinOptField::BreakIndent => b"breakindent",
        WinOptField::SmoothScroll => b"smoothscroll",
        WinOptField::RightLeft => b"rightleft",
        WinOptField::NumberWidth => b"numberwidth",
        WinOptField::FoldLevel => b"foldlevel",
        WinOptField::FoldMinLines => b"foldminlines",
        WinOptField::FoldNestMax => b"foldnestmax",
        WinOptField::ConcealLevel => b"conceallevel",
        WinOptField::ScrollOff => b"scrolloff",
        WinOptField::SideScrollOff => b"sidescrolloff",
        WinOptField::WinBlend => b"winblend",
        WinOptField::FoldMethod => b"foldmethod",
        WinOptField::FoldColumn => b"foldcolumn",
        WinOptField::SignColumn => b"signcolumn",
        WinOptField::StatusLine => b"statusline",
        WinOptField::WinBar => b"winbar",
        WinOptField::WinHighlight => b"winhighlight",
        WinOptField::ColorColumn => b"colorcolumn",
        WinOptField::CursorLineOpt => b"cursorlineopt",
        WinOptField::FoldExpr => b"foldexpr",
        WinOptField::FoldMarker => b"foldmarker",
        WinOptField::FoldText => b"foldtext",
    }
}

thread_local! {
    static FFI_BRIDGE: RefCell<HandleRegistry> = RefCell::new(HandleRegistry::new());
}

/// Runs a read-only closure with the thread-local [`HandleRegistry`].
pub fn with_bridge<R>(f: impl FnOnce(&HandleRegistry) -> R) -> R {
    FFI_BRIDGE.with(|cell| f(&cell.borrow()))
}

/// Runs a mutable closure with the thread-local [`HandleRegistry`].
pub fn with_bridge_mut<R>(f: impl FnOnce(&mut HandleRegistry) -> R) -> R {
    FFI_BRIDGE.with(|cell| f(&mut cell.borrow_mut()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use reovim_base::typed_refs::FrameLayout;

    #[test]
    fn sync_and_bidirectional_lookup_with_handle_zero_resolution() {
        let (mut editor, tab1, _f1, win1, buf1) = EditorState::new_with_initial_tab(80, 24);
        let buf2 = editor
            .buffers
            .create_buffer(Some(b"second.rs".to_vec()), true);
        let (_f_split, win2) = editor
            .split_window(win1, FrameLayout::Row, Some(buf2), 40, 24)
            .expect("split");
        let (tab2, _f2, win3, buf3) = editor.open_tab(None).expect("open_tab");

        let mut reg = HandleRegistry::new();
        reg.sync_from_editor(&editor);

        let b1_handle = reg.buffer_handle(buf1).expect("b1 handle");
        let b2_handle = reg.buffer_handle(buf2).expect("b2 handle");
        let b3_handle = reg.buffer_handle(buf3).expect("b3 handle");
        assert_eq!(reg.buffer_id(b1_handle), Some(buf1));
        assert_eq!(reg.buffer_id(b2_handle), Some(buf2));
        assert_eq!(reg.buffer_id(b3_handle), Some(buf3));

        let w1_handle = reg.window_handle(win1).expect("w1 handle");
        let w2_handle = reg.window_handle(win2).expect("w2 handle");
        let w3_handle = reg.window_handle(win3).expect("w3 handle");
        assert_eq!(reg.window_id(w1_handle), Some(win1));
        assert_eq!(reg.window_id(w2_handle), Some(win2));
        assert_eq!(reg.window_id(w3_handle), Some(win3));

        let t1_handle = reg.tabpage_handle(tab1).expect("t1 handle");
        let t2_handle = reg.tabpage_handle(tab2).expect("t2 handle");
        assert_eq!(reg.tabpage_id(t1_handle), Some(tab1));
        assert_eq!(reg.tabpage_id(t2_handle), Some(tab2));

        // Handle 0 resolves to current buffer/window/tabpage.
        assert_eq!(reg.resolve_buffer(&editor, 0), editor.curbuf_id());
        assert_eq!(reg.resolve_window(&editor, 0), editor.curwin_id());
        assert_eq!(reg.resolve_tabpage(&editor, 0), editor.curtab_id());
    }

    #[test]
    fn stale_handles_rejected_even_before_resync() {
        let (mut editor, _tab1, _f1, win1, _buf1) = EditorState::new_with_initial_tab(80, 24);
        let buf2 = editor.buffers.create_buffer(Some(b"b.rs".to_vec()), true);
        let (_f_split, win2) = editor
            .split_window(win1, FrameLayout::Col, Some(buf2), 80, 12)
            .expect("split");

        let mut reg = HandleRegistry::new();
        reg.sync_from_editor(&editor);
        let w2_handle = reg.window_handle(win2).expect("w2 handle");
        let b2_handle = reg.buffer_handle(buf2).expect("b2 handle");

        // Close win2 and wipe buf2 without resyncing the registry yet.
        assert!(editor.close_window(win2));
        assert!(editor.wipe_buffer(buf2));

        // Generational liveness check rejects stale entries immediately.
        assert_eq!(reg.resolve_window(&editor, w2_handle), None);
        assert_eq!(reg.resolve_buffer(&editor, b2_handle), None);
        assert_eq!(
            reg.get_win_opt(&editor, w2_handle, b"nu"),
            Err(FfiBridgeError::InvalidHandle)
        );
        assert_eq!(
            reg.get_buf_opt(&editor, b2_handle, b"ft"),
            Err(FfiBridgeError::InvalidHandle)
        );

        // After resync, stale handles are pruned from the registry maps too.
        reg.sync_from_editor(&editor);
        assert_eq!(reg.window_id(w2_handle), None);
        assert_eq!(reg.buffer_id(b2_handle), None);
    }

    #[test]
    fn option_aliases_and_canonical_names_round_trip() {
        let buf_pairs: &[(&[u8], BufOptField)] = &[
            (b"ma", BufOptField::Modifiable),
            (b"mod", BufOptField::Modified),
            (b"ro", BufOptField::ReadOnly),
            (b"et", BufOptField::ExpandTab),
            (b"sw", BufOptField::ShiftWidth),
            (b"ts", BufOptField::TabStop),
            (b"ft", BufOptField::FileType),
            (b"bt", BufOptField::BufType),
            (b"fenc", BufOptField::FileEncoding),
            (b"inde", BufOptField::IndentExpr),
        ];
        for &(alias, expected) in buf_pairs {
            assert_eq!(resolve_buf_opt_field(alias), Some(expected));
            let canonical = buf_opt_canonical_name(expected);
            assert_eq!(resolve_buf_opt_field(canonical), Some(expected));
        }

        let win_pairs: &[(&[u8], WinOptField)] = &[
            (b"nu", WinOptField::Number),
            (b"rnu", WinOptField::RelativeNumber),
            (b"cul", WinOptField::CursorLine),
            (b"fen", WinOptField::FoldEnable),
            (b"fdm", WinOptField::FoldMethod),
            (b"scl", WinOptField::SignColumn),
            (b"so", WinOptField::ScrollOff),
            (b"winbl", WinOptField::WinBlend),
            (b"winhl", WinOptField::WinHighlight),
            (b"stl", WinOptField::StatusLine),
        ];
        for &(alias, expected) in win_pairs {
            assert_eq!(resolve_win_opt_field(alias), Some(expected));
            let canonical = win_opt_canonical_name(expected);
            assert_eq!(resolve_win_opt_field(canonical), Some(expected));
        }
    }

    #[test]
    fn typed_option_get_set_by_handle_enforces_types_and_errors() {
        let (mut editor, _tab1, _f1, win1, buf1) = EditorState::new_with_initial_tab(80, 24);
        let mut reg = HandleRegistry::new();
        reg.sync_from_editor(&editor);

        let b1 = reg.buffer_handle(buf1).expect("b1");
        let w1 = reg.window_handle(win1).expect("w1");

        // Set via short alias, read via canonical name and handle 0.
        reg.set_buf_opt(
            &mut editor,
            b1,
            b"ft",
            BufOptValue::String(b"rust".to_vec()),
        )
        .expect("set ft");
        assert_eq!(
            reg.get_buf_opt(&editor, 0, b"filetype"),
            Ok(BufOptValue::String(b"rust".to_vec()))
        );

        reg.set_win_opt(&mut editor, w1, b"nu", WinOptValue::Bool(true))
            .expect("set nu");
        assert_eq!(
            reg.get_win_opt(&editor, 0, b"number"),
            Ok(WinOptValue::Bool(true))
        );

        // Type mismatch and unknown option errors.
        assert_eq!(
            reg.set_buf_opt(&mut editor, b1, b"ts", BufOptValue::Bool(true)),
            Err(FfiBridgeError::TypeMismatch)
        );
        assert_eq!(
            reg.set_win_opt(&mut editor, w1, b"so", WinOptValue::Bool(false)),
            Err(FfiBridgeError::TypeMismatch)
        );
        assert_eq!(
            reg.get_buf_opt(&editor, b1, b"nonexistent_opt"),
            Err(FfiBridgeError::UnknownOption)
        );
        assert_eq!(
            reg.get_win_opt(&editor, w1, b"nonexistent_opt"),
            Err(FfiBridgeError::UnknownOption)
        );
    }

    #[test]
    fn zero_unsafe_in_ffi_bridge() {
        let src = include_str!("ffi_bridge.rs");
        let code_before_tests = src.split("#[cfg(test)]").next().unwrap_or(src);
        assert!(
            !code_before_tests.contains("unsafe"),
            "ffi_bridge.rs must contain zero unsafe code"
        );
    }
}
