//! What a mark carries for the screen.

#[repr(C)]
#[derive(Clone, Copy)]
pub struct NativeVec<T> {
    pub size: usize,
    pub capacity: usize,
    pub items: *mut T,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VirtChunk {
    pub text: *mut u8,
    pub highlight: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VirtLine {
    pub line: NativeVec<VirtChunk>,
    pub flags: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union VirtData {
    pub text: NativeVec<VirtChunk>,
    pub lines: NativeVec<VirtLine>,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VirtText {
    pub flags: u8,
    pub hl_mode: u8,
    pub priority: u16,
    pub width: i32,
    pub col: i32,
    pub position: i32,
    pub data: VirtData,
    pub next: *mut VirtText,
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
    Ext {
        /// The first of its signs in the list of all signs, `u32::MAX` for none.
        sign_index: u32,
        virtual_text: *mut VirtText,
    },
}

impl InlineDecoration {
    #[inline]
    pub const fn is_ext(&self) -> bool {
        matches!(self, Self::Ext { .. })
    }
}

impl Default for InlineDecoration {
    #[inline]
    fn default() -> Self {
        Self::Highlight(InlineHighlight::NONE)
    }
}
