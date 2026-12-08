//! Pure Safe Rust owned `Buffer` struct, typed `BufferOptions` / `BufOptField` option
//! descriptors, `BufferStore`, and thread-local `BUFFER_ARENA` backed by
//! `reovim_base::arena::SlotArena`.
//!
//! Stage 3 Task 5a foundation: provides generational [`BufferId`] ownership, monotonic
//! 1-based Neovim buffer numbers (`fnum`), `changedtick` tracking, re-entrancy-safe
//! `BufUnload`/`BufWipeout` invalidation, typed buffer-local option access replacing raw
//! `buf_T` byte offsets, and scoped thread-local accessors (`curbuf_id`, `with_buffer`,
//! `with_buffer_mut`, `buffer_by_fnum`) in 100% Safe Rust.

use reovim_base::arena::{BufferId, BufferTag, SlotArena};
use std::cell::RefCell;

/// Initial `b:changedtick` value matching Neovim's `CHANGEDTICK_START = 2`.
pub const CHANGEDTICK_START: u64 = 2;

/// Typed value payload for [`BufOptField`] get/set operations.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum BufOptValue {
    Bool(bool),
    Number(i64),
    String(Vec<u8>),
}

/// Typed accessor enum replacing raw `buf_T` byte offsets in `OPTIONS` descriptors.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum BufOptField {
    Modifiable,
    Modified,
    ReadOnly,
    SwapFile,
    ExpandTab,
    AutoIndent,
    SmartIndent,
    CIndent,
    Binary,
    EndOfLine,
    FixEndOfLine,
    Bomb,
    BufListed,
    CopyIndent,
    PreserveIndent,
    Modeline,
    UndoFile,
    ShiftWidth,
    TabStop,
    SoftTabStop,
    TextWidth,
    UndoLevels,
    ScrollBack,
    SynMaxCol,
    BufType,
    BufHidden,
    FileType,
    FileFormat,
    FileEncoding,
    Syntax,
    Keymap,
    CommentString,
    FormatOptions,
    IsKeyword,
    OmniFunc,
    CompleteFunc,
    TagFunc,
    IndentExpr,
}

impl BufOptField {
    /// Resolves a canonical buffer-local option name (bytes) to its [`BufOptField`].
    pub fn from_name(name: &[u8]) -> Option<Self> {
        Some(match name {
            b"modifiable" => Self::Modifiable,
            b"modified" => Self::Modified,
            b"readonly" => Self::ReadOnly,
            b"swapfile" => Self::SwapFile,
            b"expandtab" => Self::ExpandTab,
            b"autoindent" => Self::AutoIndent,
            b"smartindent" => Self::SmartIndent,
            b"cindent" => Self::CIndent,
            b"binary" => Self::Binary,
            b"endofline" => Self::EndOfLine,
            b"fixendofline" => Self::FixEndOfLine,
            b"bomb" => Self::Bomb,
            b"buflisted" => Self::BufListed,
            b"copyindent" => Self::CopyIndent,
            b"preserveindent" => Self::PreserveIndent,
            b"modeline" => Self::Modeline,
            b"undofile" => Self::UndoFile,
            b"shiftwidth" => Self::ShiftWidth,
            b"tabstop" => Self::TabStop,
            b"softtabstop" => Self::SoftTabStop,
            b"textwidth" => Self::TextWidth,
            b"undolevels" => Self::UndoLevels,
            b"scrollback" => Self::ScrollBack,
            b"synmaxcol" => Self::SynMaxCol,
            b"buftype" => Self::BufType,
            b"bufhidden" => Self::BufHidden,
            b"filetype" => Self::FileType,
            b"fileformat" => Self::FileFormat,
            b"fileencoding" => Self::FileEncoding,
            b"syntax" => Self::Syntax,
            b"keymap" => Self::Keymap,
            b"commentstring" => Self::CommentString,
            b"formatoptions" => Self::FormatOptions,
            b"iskeyword" => Self::IsKeyword,
            b"omnifunc" => Self::OmniFunc,
            b"completefunc" => Self::CompleteFunc,
            b"tagfunc" => Self::TagFunc,
            b"indentexpr" => Self::IndentExpr,
            _ => return None,
        })
    }
}

/// Owned buffer-local options with Neovim default values.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BufferOptions {
    pub modifiable: bool,
    pub modified: bool,
    pub readonly: bool,
    pub swapfile: bool,
    pub expandtab: bool,
    pub autoindent: bool,
    pub smartindent: bool,
    pub cindent: bool,
    pub binary: bool,
    pub endofline: bool,
    pub fixendofline: bool,
    pub bomb: bool,
    pub buflisted: bool,
    pub copyindent: bool,
    pub preserveindent: bool,
    pub modeline: bool,
    pub undofile: bool,
    pub shiftwidth: i64,
    pub tabstop: i64,
    pub softtabstop: i64,
    pub textwidth: i64,
    pub undolevels: i64,
    pub scrollback: i64,
    pub synmaxcol: i64,
    pub buftype: Vec<u8>,
    pub bufhidden: Vec<u8>,
    pub filetype: Vec<u8>,
    pub fileformat: Vec<u8>,
    pub fileencoding: Vec<u8>,
    pub syntax: Vec<u8>,
    pub keymap: Vec<u8>,
    pub commentstring: Vec<u8>,
    pub formatoptions: Vec<u8>,
    pub iskeyword: Vec<u8>,
    pub omnifunc: Vec<u8>,
    pub completefunc: Vec<u8>,
    pub tagfunc: Vec<u8>,
    pub indentexpr: Vec<u8>,
}

impl Default for BufferOptions {
    fn default() -> Self {
        Self {
            modifiable: true,
            modified: false,
            readonly: false,
            swapfile: true,
            expandtab: false,
            autoindent: true,
            smartindent: false,
            cindent: false,
            binary: false,
            endofline: true,
            fixendofline: true,
            bomb: false,
            buflisted: true,
            copyindent: false,
            preserveindent: false,
            modeline: true,
            undofile: false,
            shiftwidth: 8,
            tabstop: 8,
            softtabstop: 0,
            textwidth: 0,
            undolevels: -123_456,
            scrollback: 10_000,
            synmaxcol: 3000,
            buftype: Vec::new(),
            bufhidden: Vec::new(),
            filetype: Vec::new(),
            fileformat: b"unix".to_vec(),
            fileencoding: Vec::new(),
            syntax: Vec::new(),
            keymap: Vec::new(),
            commentstring: b"/*%s*/".to_vec(),
            formatoptions: b"tcqj".to_vec(),
            iskeyword: b"@,48-57,_,192-255".to_vec(),
            omnifunc: Vec::new(),
            completefunc: Vec::new(),
            tagfunc: Vec::new(),
            indentexpr: Vec::new(),
        }
    }
}

impl BufferOptions {
    /// Reads a typed buffer-local option value.
    pub fn get(&self, field: BufOptField) -> BufOptValue {
        match field {
            BufOptField::Modifiable => BufOptValue::Bool(self.modifiable),
            BufOptField::Modified => BufOptValue::Bool(self.modified),
            BufOptField::ReadOnly => BufOptValue::Bool(self.readonly),
            BufOptField::SwapFile => BufOptValue::Bool(self.swapfile),
            BufOptField::ExpandTab => BufOptValue::Bool(self.expandtab),
            BufOptField::AutoIndent => BufOptValue::Bool(self.autoindent),
            BufOptField::SmartIndent => BufOptValue::Bool(self.smartindent),
            BufOptField::CIndent => BufOptValue::Bool(self.cindent),
            BufOptField::Binary => BufOptValue::Bool(self.binary),
            BufOptField::EndOfLine => BufOptValue::Bool(self.endofline),
            BufOptField::FixEndOfLine => BufOptValue::Bool(self.fixendofline),
            BufOptField::Bomb => BufOptValue::Bool(self.bomb),
            BufOptField::BufListed => BufOptValue::Bool(self.buflisted),
            BufOptField::CopyIndent => BufOptValue::Bool(self.copyindent),
            BufOptField::PreserveIndent => BufOptValue::Bool(self.preserveindent),
            BufOptField::Modeline => BufOptValue::Bool(self.modeline),
            BufOptField::UndoFile => BufOptValue::Bool(self.undofile),
            BufOptField::ShiftWidth => BufOptValue::Number(self.shiftwidth),
            BufOptField::TabStop => BufOptValue::Number(self.tabstop),
            BufOptField::SoftTabStop => BufOptValue::Number(self.softtabstop),
            BufOptField::TextWidth => BufOptValue::Number(self.textwidth),
            BufOptField::UndoLevels => BufOptValue::Number(self.undolevels),
            BufOptField::ScrollBack => BufOptValue::Number(self.scrollback),
            BufOptField::SynMaxCol => BufOptValue::Number(self.synmaxcol),
            BufOptField::BufType => BufOptValue::String(self.buftype.clone()),
            BufOptField::BufHidden => BufOptValue::String(self.bufhidden.clone()),
            BufOptField::FileType => BufOptValue::String(self.filetype.clone()),
            BufOptField::FileFormat => BufOptValue::String(self.fileformat.clone()),
            BufOptField::FileEncoding => BufOptValue::String(self.fileencoding.clone()),
            BufOptField::Syntax => BufOptValue::String(self.syntax.clone()),
            BufOptField::Keymap => BufOptValue::String(self.keymap.clone()),
            BufOptField::CommentString => BufOptValue::String(self.commentstring.clone()),
            BufOptField::FormatOptions => BufOptValue::String(self.formatoptions.clone()),
            BufOptField::IsKeyword => BufOptValue::String(self.iskeyword.clone()),
            BufOptField::OmniFunc => BufOptValue::String(self.omnifunc.clone()),
            BufOptField::CompleteFunc => BufOptValue::String(self.completefunc.clone()),
            BufOptField::TagFunc => BufOptValue::String(self.tagfunc.clone()),
            BufOptField::IndentExpr => BufOptValue::String(self.indentexpr.clone()),
        }
    }

    /// Writes a typed buffer-local option value; returns `false` on variant type mismatch.
    pub fn set(&mut self, field: BufOptField, value: BufOptValue) -> bool {
        match (field, value) {
            (BufOptField::Modifiable, BufOptValue::Bool(v)) => self.modifiable = v,
            (BufOptField::Modified, BufOptValue::Bool(v)) => self.modified = v,
            (BufOptField::ReadOnly, BufOptValue::Bool(v)) => self.readonly = v,
            (BufOptField::SwapFile, BufOptValue::Bool(v)) => self.swapfile = v,
            (BufOptField::ExpandTab, BufOptValue::Bool(v)) => self.expandtab = v,
            (BufOptField::AutoIndent, BufOptValue::Bool(v)) => self.autoindent = v,
            (BufOptField::SmartIndent, BufOptValue::Bool(v)) => self.smartindent = v,
            (BufOptField::CIndent, BufOptValue::Bool(v)) => self.cindent = v,
            (BufOptField::Binary, BufOptValue::Bool(v)) => self.binary = v,
            (BufOptField::EndOfLine, BufOptValue::Bool(v)) => self.endofline = v,
            (BufOptField::FixEndOfLine, BufOptValue::Bool(v)) => self.fixendofline = v,
            (BufOptField::Bomb, BufOptValue::Bool(v)) => self.bomb = v,
            (BufOptField::BufListed, BufOptValue::Bool(v)) => self.buflisted = v,
            (BufOptField::CopyIndent, BufOptValue::Bool(v)) => self.copyindent = v,
            (BufOptField::PreserveIndent, BufOptValue::Bool(v)) => self.preserveindent = v,
            (BufOptField::Modeline, BufOptValue::Bool(v)) => self.modeline = v,
            (BufOptField::UndoFile, BufOptValue::Bool(v)) => self.undofile = v,
            (BufOptField::ShiftWidth, BufOptValue::Number(v)) => self.shiftwidth = v,
            (BufOptField::TabStop, BufOptValue::Number(v)) => self.tabstop = v,
            (BufOptField::SoftTabStop, BufOptValue::Number(v)) => self.softtabstop = v,
            (BufOptField::TextWidth, BufOptValue::Number(v)) => self.textwidth = v,
            (BufOptField::UndoLevels, BufOptValue::Number(v)) => self.undolevels = v,
            (BufOptField::ScrollBack, BufOptValue::Number(v)) => self.scrollback = v,
            (BufOptField::SynMaxCol, BufOptValue::Number(v)) => self.synmaxcol = v,
            (BufOptField::BufType, BufOptValue::String(v)) => self.buftype = v,
            (BufOptField::BufHidden, BufOptValue::String(v)) => self.bufhidden = v,
            (BufOptField::FileType, BufOptValue::String(v)) => self.filetype = v,
            (BufOptField::FileFormat, BufOptValue::String(v)) => self.fileformat = v,
            (BufOptField::FileEncoding, BufOptValue::String(v)) => self.fileencoding = v,
            (BufOptField::Syntax, BufOptValue::String(v)) => self.syntax = v,
            (BufOptField::Keymap, BufOptValue::String(v)) => self.keymap = v,
            (BufOptField::CommentString, BufOptValue::String(v)) => self.commentstring = v,
            (BufOptField::FormatOptions, BufOptValue::String(v)) => self.formatoptions = v,
            (BufOptField::IsKeyword, BufOptValue::String(v)) => self.iskeyword = v,
            (BufOptField::OmniFunc, BufOptValue::String(v)) => self.omnifunc = v,
            (BufOptField::CompleteFunc, BufOptValue::String(v)) => self.completefunc = v,
            (BufOptField::TagFunc, BufOptValue::String(v)) => self.tagfunc = v,
            (BufOptField::IndentExpr, BufOptValue::String(v)) => self.indentexpr = v,
            _ => return false,
        }
        true
    }
}

/// Owned editor buffer state (Stage 3 replacement for C `buf_T`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Buffer {
    pub fnum: i32,
    pub name: Option<Vec<u8>>,
    pub short_name: Option<Vec<u8>>,
    pub loaded: bool,
    pub changed: bool,
    pub changedtick: u64,
    pub nwindows: i32,
    pub options: BufferOptions,
    pub locked: i32,
    pub closing: bool,
}

impl Buffer {
    /// Creates a new [`Buffer`] with its 1-based `fnum`, optional name, and `buflisted` flag.
    pub fn new(fnum: i32, name: Option<Vec<u8>>, listed: bool) -> Self {
        let options = BufferOptions {
            buflisted: listed,
            ..Default::default()
        };
        Self {
            fnum,
            name,
            short_name: None,
            loaded: true,
            changed: false,
            changedtick: CHANGEDTICK_START,
            nwindows: 0,
            options,
            locked: 0,
            closing: false,
        }
    }
}

/// 100% Safe Rust arena and handle table for [`Buffer`] instances.
#[derive(Debug)]
pub struct BufferStore {
    arena: SlotArena<BufferTag, Buffer>,
    curbuf: Option<BufferId>,
    altbuf: Option<BufferId>,
    next_fnum: i32,
}

impl Default for BufferStore {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl BufferStore {
    /// Creates an empty [`BufferStore`] with 1-based `fnum` starting at `1`.
    #[inline]
    pub const fn new() -> Self {
        Self {
            arena: SlotArena::new(),
            curbuf: None,
            altbuf: None,
            next_fnum: 1,
        }
    }

    /// Returns the number of live buffers.
    #[inline]
    pub const fn len(&self) -> usize {
        self.arena.len()
    }

    /// Returns `true` if no live buffers are stored.
    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.arena.is_empty()
    }

    /// Clears all buffers and invalidates all outstanding [`BufferId`]s.
    pub fn clear(&mut self) {
        self.arena.clear();
        self.curbuf = None;
        self.altbuf = None;
    }

    /// Returns the current active [`BufferId`], if any.
    #[inline]
    pub const fn curbuf_id(&self) -> Option<BufferId> {
        self.curbuf
    }

    /// Returns the alternate (`#`) [`BufferId`], if any.
    #[inline]
    pub const fn altbuf_id(&self) -> Option<BufferId> {
        self.altbuf
    }

    /// Switches `curbuf` to `id`, recording the prior `curbuf` as `altbuf`.
    /// Returns `false` if `id` is stale or missing.
    pub fn set_curbuf(&mut self, id: BufferId) -> bool {
        if !self.arena.contains(id) {
            return false;
        }
        if self.curbuf != Some(id) {
            self.altbuf = self.curbuf;
            self.curbuf = Some(id);
        }
        true
    }

    /// Creates a new buffer with the next monotonic 1-based `fnum`.
    pub fn create_buffer(&mut self, name: Option<Vec<u8>>, listed: bool) -> BufferId {
        let fnum = self.next_fnum;
        self.next_fnum = self.next_fnum.wrapping_add(1).max(1);
        let id = self.arena.insert(Buffer::new(fnum, name, listed));
        if self.curbuf.is_none() {
            self.curbuf = Some(id);
        }
        id
    }

    /// Marks `id` unloaded (`loaded = false`, `changed = false`) without wiping its `fnum`.
    /// Returns `false` if `id` is stale.
    pub fn unload_buffer(&mut self, id: BufferId) -> bool {
        let Some(buf) = self.arena.get_mut(id) else {
            return false;
        };
        buf.loaded = false;
        buf.changed = false;
        buf.options.modified = false;
        true
    }

    /// Wipes and removes `id` from the arena, invalidating its generation and updating
    /// `curbuf`/`altbuf` if they pointed to `id`.
    pub fn wipe_buffer(&mut self, id: BufferId) -> Option<Buffer> {
        let removed = self.arena.remove(id)?;
        if self.altbuf == Some(id) {
            self.altbuf = None;
        }
        if self.curbuf == Some(id) {
            self.curbuf = self
                .altbuf
                .filter(|&a| self.arena.contains(a))
                .or_else(|| self.arena.ids().next());
        }
        Some(removed)
    }

    /// Returns a shared reference to a live [`Buffer`].
    #[inline]
    pub fn get(&self, id: BufferId) -> Option<&Buffer> {
        self.arena.get(id)
    }

    /// Returns a mutable reference to a live [`Buffer`].
    #[inline]
    pub fn get_mut(&mut self, id: BufferId) -> Option<&mut Buffer> {
        self.arena.get_mut(id)
    }

    /// Returns `true` if `id` refers to a currently live buffer.
    #[inline]
    pub fn contains(&self, id: BufferId) -> bool {
        self.arena.contains(id)
    }

    /// Iterates over all live `(BufferId, &Buffer)` pairs.
    #[inline]
    pub fn iter(&self) -> impl Iterator<Item = (BufferId, &Buffer)> {
        self.arena.iter()
    }

    /// Looks up a live buffer by its 1-based Neovim `fnum`.
    pub fn by_fnum(&self, fnum: i32) -> Option<BufferId> {
        self.arena
            .iter()
            .find_map(|(id, b)| (b.fnum == fnum).then_some(id))
    }

    /// Looks up a live buffer by exact byte name.
    pub fn by_name(&self, name: &[u8]) -> Option<BufferId> {
        self.arena
            .iter()
            .find_map(|(id, b)| (b.name.as_deref() == Some(name)).then_some(id))
    }

    /// Returns all currently listed (`buflisted == true`) buffers.
    pub fn listed_buffers(&self) -> Vec<BufferId> {
        self.arena
            .iter()
            .filter_map(|(id, b)| b.options.buflisted.then_some(id))
            .collect()
    }

    /// Increments `changedtick` on a live buffer and returns the new tick value.
    pub fn bump_changedtick(&mut self, id: BufferId) -> Option<u64> {
        let buf = self.arena.get_mut(id)?;
        buf.changedtick = buf.changedtick.wrapping_add(1);
        Some(buf.changedtick)
    }

    /// Reads a buffer-local option via [`BufOptField`]; returns `None` if `id` is stale.
    #[inline]
    pub fn get_option(&self, id: BufferId, field: BufOptField) -> Option<BufOptValue> {
        self.arena.get(id).map(|b| b.options.get(field))
    }

    /// Writes a buffer-local option via [`BufOptField`]; returns `false` if `id` is stale
    /// or `value` does not match `field`'s type.
    #[inline]
    pub fn set_option(&mut self, id: BufferId, field: BufOptField, value: BufOptValue) -> bool {
        let Some(buf) = self.arena.get_mut(id) else {
            return false;
        };
        let ok = buf.options.set(field, value);
        if ok && field == BufOptField::Modified {
            buf.changed = buf.options.modified;
        }
        ok
    }
}

thread_local! {
    static BUFFER_ARENA: RefCell<BufferStore> = const { RefCell::new(BufferStore::new()) };
}

/// Returns the active [`BufferId`] from the thread-local store.
#[inline]
pub fn curbuf_id() -> Option<BufferId> {
    BUFFER_ARENA.with(|store| store.borrow().curbuf_id())
}

/// Runs `f` with a short-lived shared borrow of `id`, returning `None` if `id` is stale.
#[inline]
pub fn with_buffer<R>(id: BufferId, f: impl FnOnce(&Buffer) -> R) -> Option<R> {
    BUFFER_ARENA.with(|store| store.borrow().get(id).map(f))
}

/// Runs `f` with a short-lived mutable borrow of `id`, returning `None` if `id` is stale.
#[inline]
pub fn with_buffer_mut<R>(id: BufferId, f: impl FnOnce(&mut Buffer) -> R) -> Option<R> {
    BUFFER_ARENA.with(|store| store.borrow_mut().get_mut(id).map(f))
}

/// Looks up a live buffer in the thread-local store by its 1-based `fnum`.
#[inline]
pub fn buffer_by_fnum(fnum: i32) -> Option<BufferId> {
    BUFFER_ARENA.with(|store| store.borrow().by_fnum(fnum))
}

/// Runs `f` with a short-lived shared borrow of the thread-local [`BufferStore`].
#[inline]
pub fn with_buffer_store<R>(f: impl FnOnce(&BufferStore) -> R) -> R {
    BUFFER_ARENA.with(|store| f(&store.borrow()))
}

/// Runs `f` with a short-lived mutable borrow of the thread-local [`BufferStore`].
#[inline]
pub fn with_buffer_store_mut<R>(f: impl FnOnce(&mut BufferStore) -> R) -> R {
    BUFFER_ARENA.with(|store| f(&mut store.borrow_mut()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buf_options_typed_get_set_and_type_mismatch() {
        let mut store = BufferStore::new();
        let b = store.create_buffer(Some(b"main.rs".to_vec()), true);

        assert_eq!(
            store.get_option(b, BufOptField::Modifiable),
            Some(BufOptValue::Bool(true))
        );
        assert_eq!(
            store.get_option(b, BufOptField::ShiftWidth),
            Some(BufOptValue::Number(8))
        );
        assert_eq!(
            store.get_option(b, BufOptField::BufType),
            Some(BufOptValue::String(Vec::new()))
        );

        assert!(store.set_option(b, BufOptField::ShiftWidth, BufOptValue::Number(4)));
        assert!(store.set_option(
            b,
            BufOptField::BufType,
            BufOptValue::String(b"nofile".to_vec())
        ));
        assert!(store.set_option(b, BufOptField::Modified, BufOptValue::Bool(true)));
        assert!(store.get(b).expect("live buf").changed);

        // Type mismatch must be rejected without mutating state.
        assert!(!store.set_option(b, BufOptField::ShiftWidth, BufOptValue::Bool(false)));
        assert_eq!(
            store.get_option(b, BufOptField::ShiftWidth),
            Some(BufOptValue::Number(4))
        );
        assert_eq!(
            BufOptField::from_name(b"buftype"),
            Some(BufOptField::BufType)
        );
        assert_eq!(
            BufOptField::from_name(b"shiftwidth"),
            Some(BufOptField::ShiftWidth)
        );
        assert_eq!(BufOptField::from_name(b"unknown_opt"), None);
    }

    #[test]
    fn reentrant_bufwipeout_during_edit_is_safe() {
        // Review Focus #1: `BufUnload`/`BufWipeout` fires mid-operation and wipes the target
        // buffer while an outer frame holds a Copy `BufferId`.
        with_buffer_store_mut(|s| s.clear());
        let b1 = with_buffer_store_mut(|s| s.create_buffer(Some(b"a.rs".to_vec()), true));
        let b2 = with_buffer_store_mut(|s| s.create_buffer(Some(b"b.rs".to_vec()), true));
        assert!(with_buffer_store_mut(|s| s.set_curbuf(b2)));

        let before_tick = with_buffer(b2, |b| b.changedtick);
        assert_eq!(before_tick, Some(CHANGEDTICK_START));

        // Re-entrant autocmd wipes b2 and allocates b3 in the same arena slot.
        let b3 = with_buffer_store_mut(|s| {
            assert!(s.wipe_buffer(b2).is_some());
            s.create_buffer(Some(b"c.rs".to_vec()), true)
        });
        assert_eq!(b3.index(), b2.index());
        assert_ne!(b3.generation(), b2.generation());

        // Outer frame resumes with old `b2`: deterministically `None`, `curbuf` moved to `b1`.
        assert_eq!(with_buffer(b2, |b| b.fnum), None);
        assert_eq!(with_buffer_mut(b2, |b| b.changed = true), None);
        assert_eq!(curbuf_id(), Some(b1));

        with_buffer_store_mut(|s| s.clear());
    }

    #[test]
    fn cross_subsystem_stale_buffer_id_returns_none() {
        // Review Focus #5: quickfix/extmark/undo storing `BufferId` across turns observes
        // `None` after `:bwipeout` even if the slot is reused.
        let mut store = BufferStore::new();
        let qf_entry_buf = store.create_buffer(Some(b"target.rs".to_vec()), true);
        assert_eq!(store.bump_changedtick(qf_entry_buf), Some(3));

        assert!(store.wipe_buffer(qf_entry_buf).is_some());
        let reused = store.create_buffer(Some(b"new.rs".to_vec()), true);
        assert_eq!(reused.index(), qf_entry_buf.index());

        assert_eq!(store.get(qf_entry_buf), None);
        assert_eq!(store.bump_changedtick(qf_entry_buf), None);
        assert!(!store.unload_buffer(qf_entry_buf));
        assert_eq!(
            store.get(reused).and_then(|b| b.name.as_deref()),
            Some(&b"new.rs"[..])
        );
    }

    #[test]
    fn create_unload_wipe_and_fnum_lookup_are_monotonic() {
        let mut store = BufferStore::new();
        let b1 = store.create_buffer(Some(b"one".to_vec()), true);
        let b2 = store.create_buffer(Some(b"two".to_vec()), false);
        assert_eq!(store.listed_buffers(), vec![b1]);
        assert_eq!(store.by_fnum(1), Some(b1));
        assert_eq!(store.by_name(b"two"), Some(b2));

        assert!(store.unload_buffer(b1));
        assert!(!store.get(b1).expect("b1 still exists").loaded);
        assert!(store.wipe_buffer(b2).is_some());

        let b3 = store.create_buffer(Some(b"three".to_vec()), true);
        assert_eq!(store.get(b3).map(|b| b.fnum), Some(3));
        assert_eq!(store.by_fnum(2), None);
        assert_eq!(store.by_fnum(3), Some(b3));
    }

    #[test]
    fn zero_unsafe_in_buffer_store() {
        let src = include_str!("buffer_store.rs");
        let code_before_tests = src.split("#[cfg(test)]").next().unwrap_or(src);
        assert!(
            !code_before_tests.contains("unsafe"),
            "buffer_store.rs must contain zero `unsafe` keywords"
        );
    }
}
