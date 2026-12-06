//! Fold-text evaluation boundary and filler transitions.
use super::{LIST_FOLD, field};
use crate::{
    decoration::{NativeVec, VirtChunk},
    drawline::LineVars,
    screen::FoldInfo,
};
use core::{ffi::c_void, ptr};

#[repr(C)]
pub struct State {
    pub text: *mut u8,
    pub position: *mut u8,
    pub owned_text: *mut u8,
    pub search: i32,
}

/// # Safety
/// Fold scratch has 51 bytes, virtual chunks use Native ownership, and all line
/// pointers are valid on entry. Evaluation may invalidate them; re-query after it.
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn reovim_winline_fold(
    w: *mut c_void,
    line: *mut LineVars,
    draw_folded: bool,
    has_foldtext: bool,
    column_offset: i32,
    width: i32,
    info: FoldInfo,
    scratch: *mut u8,
    virtual_text: *mut NativeVec<VirtChunk>,
    eol_pending: bool,
    eol: u32,
    out: *mut State,
) {
    unsafe {
        if draw_folded
            && has_foldtext
            && (*line).extra_count == 0
            && (*line).column == column_offset
        {
            let offset = (*out).position.offset_from((*out).text) as i32;
            ptr::write_bytes(scratch, b' ', 51);
            (*line).extra_pointer = crate::fold::retired::entry_get_foldtext(
                w,
                (*line).line,
                (*line).line + info.lines - 1,
                crate::fold::FoldInfo {
                    line: info.line,
                    level: info.level,
                    low_level: info.low_level,
                    lines: info.lines,
                },
                scratch,
                virtual_text,
            );
            (*line).extra_count = core::ffi::CStr::from_ptr((*line).extra_pointer.cast())
                .to_bytes()
                .len() as i32;
            if (*line).extra_pointer != scratch {
                debug_assert!((*out).owned_text.is_null());
                (*out).owned_text = (*line).extra_pointer;
            }
            (*line).extra_cell = 0;
            (*line).final_cell = 0;
            *(*line).extra_pointer.add((*line).extra_count as usize) = 0;
            let buffer = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::BUFFER);
            (*out).text = crate::storage::memline::reovim_ml_get_buf(buffer, (*line).line);
            (*out).position = (*out).text.offset(offset as isize);
        }
        if draw_folded
            && (*line).extra_count == 0
            && (*line).column < width
            && (has_foldtext
                || (*(*out).position == 0
                    && (*reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .field(reovim_state::typed_refs::win::LIST)
                        == 0
                        || !eol_pending
                        || eol == 0)))
        {
            (*line).extra_cell = *field::<u32>(w, LIST_FOLD);
            (*line).final_cell = 0;
            (*line).extra_count = width - (*line).column;
            (*out).search = 0;
        }
        if draw_folded && (*line).extra_count != 0 && (*line).column >= width {
            (*line).extra_count = 0;
        }
    }
}
