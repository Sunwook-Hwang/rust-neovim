//! Vim position conversion shares Rust list and Unicode traversal.
use super::retired::hosts;
use super::*;
pub type PositionHost = u8;
/// `offsetof(win_T, w_buffer)`, `w_cursor`, `w_topline`, `w_botline`;
/// `offsetof(buf_T, b_ml.ml_line_count)`
pub(super) const OFFSETS: [usize; 5] = [8, 136, 364, 608, 8];
/// `offsetof(fmark_T, fnum)`
const MARK_NUMBER: usize = 12;

unsafe fn characters(buffer: *mut u8, line: i32) -> i32 {
    // SAFETY: `buffer` is a valid `buf_T*` and `line` is within buffer bounds on the main thread.
    unsafe {
        crate::text_unicode::reovim_text_clusters(
            crate::storage::memline::native::ml_get_buf(buffer.cast(), line),
            0,
            false,
            hosts::utf8proc_grapheme_break_stateful,
            *crate::startup::globals_retired::p_arshape
                .get()
                .cast_const()
                .cast::<i32>()
                != 0
                && *crate::startup::globals_retired::p_tbidi
                    .get()
                    .cast_const()
                    .cast::<i32>()
                    == 0,
        )
    }
}
pub(crate) unsafe fn reovim_var2fpos(
    tv: *const Value,
    dollar: bool,
    number: *mut i32,
    charcol: bool,
    window: *mut u8,
) -> *mut Position {
    // SAFETY: Caller supplies valid `tv`, writable `number`, and live `window` on the main thread.
    unsafe {
        let pos = hosts::position_result_ptr().cast::<Position>();
        let buffer = *window.add(OFFSETS[0]).cast::<*mut u8>();
        if (*tv).kind == LIST {
            let list = (*tv).data.list;
            if list.is_null() {
                return ptr::null_mut();
            }
            let mut error = false;
            (*pos).line = crate::value::reovim_tv_list_find_nr(list, 0, &mut error) as i32;
            if error || (*pos).line <= 0 || (*pos).line > *buffer.add(OFFSETS[4]).cast::<i32>() {
                return ptr::null_mut();
            }
            (*pos).column = crate::value::reovim_tv_list_find_nr(list, 1, &mut error) as i32;
            if error {
                return ptr::null_mut();
            }
            let length = if charcol {
                characters(buffer, (*pos).line)
            } else {
                crate::storage::memline::native::ml_get_buf_len(buffer.cast(), (*pos).line)
            };
            let item = crate::value::reovim_tv_list_find(list, 1);
            if !item.is_null()
                && (*item).value.kind == STRING
                && !(*item).value.data.string.is_null()
                && std::ffi::CStr::from_ptr((*item).value.data.string.cast()).to_bytes() == b"$"
            {
                (*pos).column = length + 1;
            }
            if (*pos).column == 0 || (*pos).column > length + 1 {
                return ptr::null_mut();
            }
            (*pos).column -= 1;
            (*pos).added = crate::value::reovim_tv_list_find_nr(list, 2, &mut error) as i32;
            if error {
                (*pos).added = 0;
            }
            return pos;
        }
        let mut buf = [0u8; 65];
        let name = crate::value::reovim_tv_get_string_buf_chk(tv, buf.as_mut_ptr());
        if name.is_null() {
            return ptr::null_mut();
        }
        (*pos).line = 0;
        let cursor = window.add(OFFSETS[1]).cast::<Position>();
        if *name == b'.' {
            ptr::copy(cursor, pos, 1);
        } else if *name == b'v' && *name.add(1) == 0 {
            ptr::copy(
                if *crate::startup::globals_retired::VIsual_active
                    .get()
                    .cast_const()
                    .cast::<bool>()
                    && window == hosts::curwin().cast::<u8>()
                {
                    hosts::VIsual.get().cast_const().cast::<Position>()
                } else {
                    cursor
                },
                pos,
                1,
            );
        } else if *name == b'\'' {
            let markname = i32::from(*name.add(1));
            let mark = hosts::reovim_position_mark(buffer.cast(), window.cast(), markname);
            if mark.is_null() || (*mark.cast::<Position>()).line <= 0 {
                return ptr::null_mut();
            }
            ptr::copy(mark.cast::<Position>(), pos, 1);
            if (markname as u8).is_ascii_uppercase() || (markname as u8).is_ascii_digit() {
                *number = *mark.add(MARK_NUMBER).cast::<i32>();
            }
        }
        if (*pos).line != 0 {
            if charcol {
                (*pos).column = parser::reovim_buf_byteidx_to_charidx(
                    buffer.cast(),
                    (*pos).line,
                    (*pos).column,
                );
            }
            return pos;
        }
        (*pos).added = 0;
        if *name == b'w' && dollar {
            check_cursor(window.cast());
            (*pos).column = 0;
            if *name.add(1) == b'0' {
                update_top(window.cast());
                (*pos).line = (*window.add(OFFSETS[2]).cast::<i32>()).max(1);
                return pos;
            } else if *name.add(1) == b'$' {
                validate_bottom(window.cast());
                let bottom = *window.add(OFFSETS[3]).cast::<i32>();
                (*pos).line = if bottom > 0 { bottom - 1 } else { 0 };
                return pos;
            }
        } else if *name == b'$' {
            if dollar {
                (*pos).line = *buffer.add(OFFSETS[4]).cast::<i32>();
                (*pos).column = 0;
            } else {
                (*pos).line = (*cursor).line;
                (*pos).column = if charcol {
                    characters(buffer, (*cursor).line)
                } else {
                    crate::storage::memline::native::ml_get_buf_len(buffer.cast(), (*cursor).line)
                };
            }
            return pos;
        }
        ptr::null_mut()
    }
}

use crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor_moved as check_cursor;
use crate::upcalls_l5_cursor::reovim_upcall_l5c_update_topline as update_top;
use crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_botline_win as validate_bottom;
