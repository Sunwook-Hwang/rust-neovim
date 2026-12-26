//! Shared `#[repr(C)]` decoration data types; implementation lives in `reovim-display::decoration`.
pub use crate::script::api_object::{
    ApiArray, ApiData, ApiDict, ApiError, ApiObject, ApiPair, ApiString,
};
pub use crate::value::abi_types::{NativeVec, VirtChunk};
use core::ffi::CStr;
pub use reovim_base::marktree::Pos as MarkPos;
pub use reovim_base::marktree::decor::{
    DecorId, InlineDecoration, InlineHighlight, VirtLine, VirtText,
};
use std::rc::Rc;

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
/// A sign (flag 1) or a highlight of a mark.
#[derive(Clone, Debug)]
pub struct SignHighlight {
    pub flags: u16,
    pub priority: u16,
    pub highlight: i32,
    /// The cells of the sign, or the character that a concealed text shows as.
    pub text: [u32; 2],
    pub sign_name: Option<Rc<CStr>>,
    pub sign_add_id: i32,
    pub number_highlight: i32,
    pub line_highlight: i32,
    pub cursorline_highlight: i32,
    pub url: Option<Rc<CStr>>,
}

impl SignHighlight {
    /// Shows nothing, at the priority that marks have by default.
    pub const NONE: Self = Self {
        flags: 0,
        priority: InlineHighlight::DEFAULT_PRIORITY,
        highlight: 0,
        text: [0; 2],
        sign_name: None,
        sign_add_id: 0,
        number_highlight: 0,
        line_highlight: 0,
        cursorline_highlight: 0,
        url: None,
    };
}

impl From<InlineHighlight> for SignHighlight {
    #[inline]
    fn from(item: InlineHighlight) -> Self {
        debug_assert_eq!(item.flags & 1, 0);
        Self {
            flags: item.flags,
            priority: item.priority,
            highlight: item.highlight,
            text: [item.conceal_char, 0],
            ..Self::NONE
        }
    }
}

/// The marks with inline virtual text of a line, from the next one on.
pub struct InlineMarks {
    pub row: i32,
    pub iterator: reovim_base::marktree::Iter,
    /// The column of the mark at which `iterator` stands, `i32::MAX` after the last one.
    pub col: i32,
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
