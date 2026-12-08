//! Vim position conversion shares Rust list and Unicode traversal.
use super::retired::hosts;
use super::*;
use reovim_state::typed_refs::{LiveBuffer, LiveWindow, win};
pub type PositionHost = u8;
/// `offsetof(fmark_T, fnum)`
const MARK_NUMBER: usize = 12;

fn characters(buffer: LiveBuffer<'_>, line: i32) -> i32 {
    // SAFETY: `buffer` is a live `buf_T` and `line` is within buffer bounds on the main thread.
    unsafe {
        crate::text_unicode::reovim_text_clusters(
            crate::storage::memline::native::ml_get_buf(buffer.as_ptr(), line),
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
        let tv_ref = &*tv;
        let pos = hosts::position_result_ptr().cast::<Position>();
        let Some(win_ref) = LiveWindow::from_raw(window.cast()) else {
            return ptr::null_mut();
        };
        let Some(buf_ref) = win_ref.buffer() else {
            return ptr::null_mut();
        };
        if tv_ref.kind == LIST {
            let mut iter = safe_tv::ListIter::from_val(tv_ref);
            let Some(item0) = iter.next() else {
                return ptr::null_mut();
            };
            let Some(line) = TypvalRef::from_ref(item0).get_number_checked() else {
                return ptr::null_mut();
            };
            let line = line as i32;
            if line <= 0 || line > buf_ref.line_count() {
                return ptr::null_mut();
            }
            let Some(item1) = iter.next() else {
                return ptr::null_mut();
            };
            let item1_ref = TypvalRef::from_ref(item1);
            let Some(col) = item1_ref.get_number_checked() else {
                return ptr::null_mut();
            };
            let mut col = col as i32;
            let length = if charcol {
                characters(buf_ref, line)
            } else {
                crate::storage::memline::native::ml_get_buf_len(buf_ref.as_ptr(), line)
            };
            if item1_ref.is_dollar_string() {
                col = length + 1;
            }
            if col == 0 || col > length + 1 {
                return ptr::null_mut();
            }
            (*pos).line = line;
            (*pos).column = col - 1;
            (*pos).added = iter
                .next()
                .and_then(|item2| TypvalRef::from_ref(item2).get_number_checked())
                .unwrap_or(0) as i32;
            return pos;
        }
        let mut buf = [0u8; 65];
        let Some(name_cstr) = safe_tv::get_string_buf(tv_ref, &mut buf) else {
            return ptr::null_mut();
        };
        let name = name_cstr.to_bytes();
        (*pos).line = 0;
        let cursor = win_ref.read(win::CURSOR);
        let cursor_pos = Position {
            line: cursor.line,
            column: cursor.col,
            added: cursor.extra,
        };
        if name.starts_with(b".") {
            *pos = cursor_pos;
        } else if name == b"v" {
            *pos = if *crate::startup::globals_retired::VIsual_active
                .get()
                .cast_const()
                .cast::<bool>()
                && window == hosts::curwin().cast::<u8>()
            {
                *hosts::VIsual.get().cast_const().cast::<Position>()
            } else {
                cursor_pos
            };
        } else if let Some(&mark_byte) = name.strip_prefix(b"'").and_then(|rest| rest.first()) {
            let markname = i32::from(mark_byte);
            let mark = hosts::reovim_position_mark(buf_ref.as_ptr(), window.cast(), markname);
            if mark.is_null() || (*mark.cast::<Position>()).line <= 0 {
                return ptr::null_mut();
            }
            *pos = *mark.cast::<Position>();
            if mark_byte.is_ascii_uppercase() || mark_byte.is_ascii_digit() {
                *number = *mark.add(MARK_NUMBER).cast::<i32>();
            }
        } else if name == b"'" {
            let mark = hosts::reovim_position_mark(buf_ref.as_ptr(), window.cast(), 0);
            if mark.is_null() || (*mark.cast::<Position>()).line <= 0 {
                return ptr::null_mut();
            }
            *pos = *mark.cast::<Position>();
        }
        if (*pos).line != 0 {
            if charcol {
                (*pos).column = parser::reovim_buf_byteidx_to_charidx(
                    buf_ref.as_ptr(),
                    (*pos).line,
                    (*pos).column,
                );
            }
            return pos;
        }
        (*pos).added = 0;
        match name {
            [b'w', b'0', ..] if dollar => {
                check_cursor(window.cast());
                (*pos).column = 0;
                update_top(window.cast());
                (*pos).line = win_ref.topline().max(1);
                return pos;
            }
            [b'w', b'$', ..] if dollar => {
                check_cursor(window.cast());
                (*pos).column = 0;
                validate_bottom(window.cast());
                let bottom = win_ref.botline();
                (*pos).line = if bottom > 0 { bottom - 1 } else { 0 };
                return pos;
            }
            [b'$', ..] => {
                if dollar {
                    (*pos).line = buf_ref.line_count();
                    (*pos).column = 0;
                } else {
                    (*pos).line = cursor.line;
                    (*pos).column = if charcol {
                        characters(buf_ref, cursor.line)
                    } else {
                        crate::storage::memline::native::ml_get_buf_len(
                            buf_ref.as_ptr(),
                            cursor.line,
                        )
                    };
                }
                return pos;
            }
            _ => {}
        }
        ptr::null_mut()
    }
}

use crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor_moved as check_cursor;
use crate::upcalls_l5_cursor::reovim_upcall_l5c_update_topline as update_top;
use crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_botline_win as validate_bottom;
