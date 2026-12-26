//! Shared `#[repr(C)]` decoration data types; implementation lives in `reovim-display::decoration`.
pub use crate::script::api_object::{
    ApiArray, ApiData, ApiDict, ApiError, ApiObject, ApiPair, ApiString,
};
pub use crate::value::abi_types::{NativeVec, VirtChunk};
pub const NO_REF: i32 = -2;
pub const BUF_MARKTREE: usize = 12504;

pub unsafe fn clear_api_error(error: *mut ApiError) {
    unsafe {
        if (*error).kind == -1 {
            return;
        }
        crate::allocation::reovim_xfree((*error).message.cast());
        (*error).message = core::ptr::null_mut();
        (*error).kind = -1;
    }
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

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SignHighlight {
    pub flags: u16,
    pub priority: u16,
    pub highlight: i32,
    pub text: [u32; 2],
    pub sign_name: *mut u8,
    pub sign_add_id: i32,
    pub number_highlight: i32,
    pub line_highlight: i32,
    pub cursorline_highlight: i32,
    pub next: u32,
    pub url: *const u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct InlineHighlight {
    pub flags: u16,
    pub priority: u16,
    pub highlight: i32,
    pub conceal_char: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ExtDecoration {
    pub sign_index: u32,
    pub virtual_text: *mut VirtText,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union InlineData {
    pub highlight: InlineHighlight,
    pub ext: ExtDecoration,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct InlineDecoration {
    pub ext: bool,
    pub data: InlineData,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct MarkPos {
    pub row: i32,
    pub col: i32,
}

#[repr(C)]
pub struct MarkStack {
    pub oldcol: i32,
    pub index: i32,
}

#[repr(C)]
pub struct MarkIter {
    pub position: MarkPos,
    pub level: i32,
    pub node: *mut core::ffi::c_void,
    pub index: i32,
    pub stack: [MarkStack; 20],
    pub intersection_index: usize,
    pub intersection_position: MarkPos,
    pub intersection_position_x: MarkPos,
}

/// The marks with inline virtual text of a line, from the next one on.
pub struct InlineMarks {
    pub row: i32,
    pub iterator: MarkIter,
}

pub struct CharacterSizeContext<'w> {
    pub window: reovim_base::typed_refs::LiveWindow<'w>,
    pub line: *mut u8,
    pub tabstop: bool,
    /// Wrapped rows of the line start with 'showbreak' or 'breakindent' cells.
    pub wrap_indent: bool,
    pub indent_width: i32,
    pub left_width: i32,
    pub right_width: i32,
    pub maximum_head: i32,
    /// None on a line without inline marks, which is nearly every line.
    pub inline_marks: Option<InlineMarks>,
}
