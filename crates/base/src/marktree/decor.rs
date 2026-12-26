//! What a mark carries for the screen.
use core::ffi::CStr;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct NativeVec<T> {
    pub size: usize,
    pub capacity: usize,
    pub items: *mut T,
}

/// One piece of virtual text. A chunk without text only adds its highlight to the next one.
#[derive(Clone, Debug)]
pub struct VirtChunk {
    pub text: Option<Box<CStr>>,
    /// Below 0 for no highlight.
    pub highlight: i32,
}

#[derive(Clone, Debug)]
pub struct VirtLine {
    pub line: Vec<VirtChunk>,
    pub flags: i32,
}

/// What a mark shows that is not in the buffer: `chunks` in a line, or whole `lines`.
#[derive(Clone, Debug, Default)]
pub struct VirtText {
    pub flags: u8,
    pub hl_mode: u8,
    pub priority: u16,
    pub width: i32,
    pub col: i32,
    pub position: i32,
    pub chunks: Vec<VirtChunk>,
    pub lines: Vec<VirtLine>,
}

/// Names a decoration in the table of `reovim-display`. A name outlives what it names: the table
/// gives nothing for the name of a decoration that was freed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DecorId {
    pub index: u32,
    /// How often the place at `index` was given out before.
    pub stamp: u32,
}

#[derive(Clone, Copy)]
pub struct InlineHighlight {
    pub flags: u16,
    pub priority: u16,
    pub highlight: i32,
    pub conceal_char: u32,
}

impl InlineHighlight {
    pub const DEFAULT_PRIORITY: u16 = 0x1000;

    /// No highlight and no flag, at the priority that marks have by default.
    pub const NONE: Self = Self {
        flags: 0,
        priority: Self::DEFAULT_PRIORITY,
        highlight: 0,
        conceal_char: 0,
    };
}

/// The decoration of a mark: a plain highlight in the mark itself, or data kept outside of the tree.
#[derive(Clone, Copy)]
pub enum InlineDecoration {
    Highlight(InlineHighlight),
    Ext(DecorId),
}

impl InlineDecoration {
    #[inline]
    pub const fn is_ext(&self) -> bool {
        matches!(self, Self::Ext(_))
    }
}

impl Default for InlineDecoration {
    #[inline]
    fn default() -> Self {
        Self::Highlight(InlineHighlight::NONE)
    }
}
