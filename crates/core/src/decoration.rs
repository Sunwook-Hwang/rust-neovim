//! Shared `#[repr(C)]` decoration data types; implementation lives in `reovim-display::decoration`.
pub use crate::script::api_object::{
    ApiArray, ApiData, ApiDict, ApiError, ApiObject, ApiPair, ApiString,
};
pub use crate::value::abi_types::{NativeVec, VirtChunk};
pub use reovim_base::marktree::Pos as MarkPos;
pub use reovim_base::marktree::decor::{
    InlineDecoration, InlineHighlight, VirtData, VirtLine, VirtText,
};
pub const NO_REF: i32 = -2;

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

/// The marks with inline virtual text of a line, from the next one on.
pub struct InlineMarks {
    pub row: i32,
    pub iterator: reovim_base::marktree::Iter,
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
