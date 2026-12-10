//! Insert completion owns redo text and restores cursor state after formatting services.
use super::{Position, buffer, cursor};
use core::ptr;

/// Every former `LifecycleHost` field is a constant or a direct reference now; the type stays
/// as an address token because exports and other hosts still pass `&LifecycleHost` pointers.
pub(crate) const SELECTION_KEYS: [i32; 12] = [
    -12619, -13387, -20587, -13131, -20075, -13643, -13347, -26917, -1277, -1533, -14122, -12835,
];
/// `offsetof(buf_T,b_p_fo)`.
pub(crate) const FORMAT_OPTION_OFFSET: usize = 10424;
pub(crate) const MARKS: [usize; 3] = [7704, 7716, 7728];
pub(crate) use crate::value::normal_mode::reovim_start_selection as selection;
pub(crate) use crate::value::textformat::retired::entry_auto_format as auto_format;
pub(crate) use crate::value::textformat::retired::entry_check_auto_format as check_auto_format;
// Keep the large character-size scratch out of callers on nonvirtual cursor paths.
pub(crate) use crate::cursor::viewport::scroll::advance;
#[inline]
pub(crate) fn cursor_character() -> i32 {
    // SAFETY: Single-threaded editor runtime; `cursor_text()` points into the live current line.
    unsafe { crate::utf8::reovim_utf_ptr2char(cursor_text()) }
}
pub(crate) use crate::storage::memline::reovim_ml_position_char as character_at;
#[inline]
pub(crate) fn increment() -> i32 {
    // SAFETY: Single-threaded editor runtime; `curwin->w_cursor` is live.
    unsafe { crate::storage::memline::reovim_ml_increment(cursor()) }
}
pub(crate) use crate::cursor::reovim_check_cursor_col as check_column;
pub(crate) use crate::cursor::reovim_check_visual_pos as check_visual;
pub(crate) use crate::storage::change::reovim_change_delete_bytes as delete_bytes;
pub(crate) use crate::storage::change::reovim_change_delete_character as delete_character;
#[inline]
pub(crate) fn format_option(character: i32) -> bool {
    // SAFETY: Single-threaded editor runtime; `p_paste` and `curbuf->b_p_fo` are live.
    unsafe {
        *crate::startup::globals_retired::p_paste
            .get()
            .cast_const()
            .cast::<i32>()
            == 0
            && !crate::text_unicode::reovim_text_strchr(
                *buffer().add(FORMAT_OPTION_OFFSET).cast::<*const u8>(),
                character,
            )
            .is_null()
    }
}

pub(super) use crate::input::state::reovim_virtual_active as virtual_active;
pub(super) fn adjust_cursor() {
    // SAFETY: Single-threaded editor runtime; `curbuf` and `curwin->w_cursor` are live.
    unsafe {
        crate::value::marks::reovim_mark_mb_adjustpos(buffer().cast(), cursor());
    }
}
pub(super) fn cursor_text() -> *mut u8 {
    // SAFETY: Single-threaded editor runtime; `curwin->w_cursor.col` is within the current line.
    unsafe { super::arrow::current_line().add((*cursor()).col as usize) }
}
pub(super) fn text_length() -> i32 {
    // SAFETY: Single-threaded editor runtime; `curwin->w_cursor.lnum` is valid for `ml_length`.
    unsafe { crate::storage::memline::reovim_ml_length((*cursor()).line) - (*cursor()).col }
}
fn white(character: i32) -> bool {
    matches!(character, 32 | 9)
}

/// # Safety
/// Native insert state, marks and services must obey the insert-mode ownership contract.
pub unsafe extern "C" fn reovim_stop_insert(end: *mut Position, escape: i32, no_move: i32) {
    unsafe {
        super::super::buffer::reovim_stop_redo_ins();
        super::replace_stack_clear();
        let inserted = super::super::buffer::reovim_get_inserted();
        let (new_skip, did_restart) =
            super::with_edit_state(|s| (s.new_insert_skip, s.did_restart_edit));
        let added = if inserted.data.is_null() {
            0
        } else {
            (inserted.size as i32).wrapping_sub(new_skip)
        };
        if did_restart == 0 || added > 0 {
            let skip = if added < 0 {
                0
            } else {
                new_skip.max(0) as usize
            };
            if inserted.data.is_null() {
                super::with_edit_state(|s| s.last_insert.clear());
            } else {
                let bytes = core::slice::from_raw_parts(inserted.data, inserted.size);
                super::with_edit_state(|s| s.last_insert.set_bytes(bytes, skip));
                crate::allocation::reovim_xfree(inserted.data.cast());
            }
        } else {
            crate::allocation::reovim_xfree(inserted.data.cast());
        }
        if !reovim_base::editor_globals::arrow_used() && !end.is_null() {
            if !super::with_edit_state(|s| s.ins_need_undo) && format_option(97) {
                let saved = *cursor();
                let mut character = 120;
                if (*cursor()).col > 0 && cursor_character() == 0 {
                    crate::input::edit::edit_hf::decrement();
                    character = cursor_character();
                    if !white(character) {
                        *cursor() = saved;
                    }
                }
                auto_format(true, false);
                if white(character) {
                    if cursor_character() != 0 {
                        increment();
                    }
                    if cursor_character() == 0
                        && (*cursor()).line == saved.line
                        && (*cursor()).col == saved.col
                    {
                        (*cursor()).extra = saved.extra;
                    }
                }
            }
            check_auto_format(true);
            // Re-read the current window/buffer after each formatting or deletion service.
            if no_move == 0
                && reovim_base::editor_globals::did_ai()
                && (escape != 0
                    || (!core::ffi::CStr::from_ptr(
                        (*crate::startup::globals_retired::p_cpo
                            .get()
                            .cast_const()
                            .cast::<*const u8>())
                        .cast(),
                    )
                    .to_bytes()
                    .contains(&b'I')
                        && (*cursor()).line != (*end).line))
                && (*end).line
                    <= *buffer()
                        .add(crate::input::edit::arrow::LINE_COUNT_OFFSET)
                        .cast::<i32>()
            {
                let mut saved = *cursor();
                let previous_column = (*end).col;
                *cursor() = *end;
                check_column(*crate::input::buffer::buffer_hf::current_window());
                let character = loop {
                    if cursor_character() == 0 && (*cursor()).col > 0 {
                        (*cursor()).col -= 1;
                    }
                    let character = cursor_character();
                    if !white(character) || delete_character(true) == 0 {
                        break character;
                    }
                };
                if (*cursor()).line != saved.line {
                    *cursor() = saved;
                } else if (*cursor()).col < previous_column {
                    saved = *cursor();
                    saved.col += 1;
                    if character != 0 && character_at(&saved) == 0 {
                        (*cursor()).col += 1;
                    }
                }
                if *crate::startup::globals_retired::VIsual_active
                    .get()
                    .cast_const()
                    .cast::<bool>()
                {
                    check_visual();
                }
            }
        }
        reovim_base::editor_globals::set_did_ai(false);
        reovim_base::editor_globals::set_did_si(false);
        reovim_base::editor_globals::set_can_si(false);
        reovim_base::editor_globals::set_can_si_back(false);
        if !end.is_null() {
            *buffer().add(MARKS[0]).cast::<Position>() =
                *(crate::startup::globals_retired::Insstart
                    .get()
                    .cast::<crate::value::mbyte::Position>());
            *buffer().add(MARKS[1]).cast::<Position>() =
                *crate::startup::globals_retired::Insstart_orig
                    .get()
                    .cast_const()
                    .cast::<crate::value::mbyte::Position>();
            *buffer().add(MARKS[2]).cast::<Position>() = *end;
        }
    }
}

/// Delete characters after `limit` (or one character when `limit < 0`).
pub fn reovim_del_char_after_col(limit: i32) -> bool {
    // SAFETY: Single-threaded editor runtime; cursor services and current line storage are live.
    unsafe {
        if limit >= 0 {
            let end_column = (*cursor()).col + 1;
            adjust_cursor();
            while (*cursor()).col < limit {
                let length = crate::utf8::reovim_utf_ptr2len(cursor_text());
                if length == 0 {
                    break;
                }
                (*cursor()).col += length;
            }
            if *cursor_text() == 0 || (*cursor()).col == end_column {
                return false;
            }
            delete_bytes(end_column - (*cursor()).col, false, true);
        } else {
            delete_character(false);
        }
        true
    }
}

/// Start Select mode from Insert mode when `'keymodel'` includes `startsel`.
pub fn reovim_ins_start_select(character: i32) -> bool {
    // SAFETY: Single-threaded editor runtime; selection services and input state are live.
    unsafe {
        if !reovim_base::editor_globals::km_startsel() {
            return false;
        }
        let shifted_navigation = reovim_base::editor_globals::mod_mask() & 2 != 0
            && SELECTION_KEYS[..6].contains(&character);
        if !shifted_navigation && !SELECTION_KEYS[6..].contains(&character) {
            return false;
        }
        selection();
        super::super::buffer::reovim_stuffcharReadbuff(15);
        if reovim_base::editor_globals::mod_mask() != 0 {
            let bytes = [128, 252, reovim_base::editor_globals::mod_mask() as u8, 0];
            super::super::buffer::reovim_stuffReadbuffLen(bytes.as_ptr(), 3);
        }
        super::super::buffer::reovim_stuffcharReadbuff(character);
        true
    }
}

/// Handle `<C-O>` in Insert mode.
pub fn reovim_ins_ctrl_o() {
    // SAFETY: Single-threaded editor runtime; restart flags and current window are live.
    unsafe {
        reovim_base::editor_globals::set_restart_visual_select(0);
        let mode = *crate::input::state::state_hf::mode();
        reovim_base::editor_globals::set_restart_edit(if mode & 0x200 != 0 {
            86
        } else if mode & 0x100 != 0 {
            82
        } else {
            73
        });
        reovim_base::editor_globals::set_ins_at_eol(
            if virtual_active(reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                *crate::input::buffer::buffer_hf::current_window(),
            )) {
                false
            } else {
                cursor_character() == 0
            },
        );
    }
}

/// Handle `<CR>` / `<NL>` in Insert mode.
pub fn reovim_ins_eol(character: i32) -> bool {
    // SAFETY: Single-threaded editor runtime; insert/undo state and open-line services are live.
    unsafe {
        if super::arrow::reovim_echeck_abbr(character + 256) {
            return true;
        }
        if super::arrow::reovim_stop_arrow() == 0 {
            return false;
        }
        super::ui::reovim_undisplay_dollar();
        let mode = *crate::input::state::state_hf::mode();
        if mode & 0x100 != 0 && mode & 0x200 == 0 {
            super::reovim_replace_push_nul();
        }
        if virtual_active(reovim_state::typed_refs::WindowRef::from_raw_unchecked(
            *crate::input::buffer::buffer_hf::current_window(),
        )) && (*cursor()).extra > 0
        {
            advance(
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::input::buffer::buffer_hf::current_window(),
                ),
                visual_column(),
            );
        }
        if super::with_edit_state(|s| s.revins.on) {
            (*cursor()).col += text_length();
        }
        super::super::buffer::reovim_AppendToRedobuff(c"\n".as_ptr().cast());
        let result = crate::storage::change::open::reovim_change_open_line(
            1,
            if format_option(114) { 2 } else { 0 },
            reovim_base::editor_globals::old_indent(),
            ptr::null_mut(),
        );
        reovim_base::editor_globals::set_old_indent(0);
        super::with_edit_state(|s| s.can_cindent = true);
        crate::input::edit::arrow::open_fold();
        result
    }
}

/// Backspace one step in Replace/VReplace mode up to `limit`.
pub fn reovim_replace_do_bs(limit: i32) {
    // SAFETY: Single-threaded editor runtime; replace-stack and current buffer services are live.
    unsafe {
        let mode = *crate::input::state::state_hf::mode();
        let character = super::reovim_replace_pop_if_nul();
        if character > 0 {
            let mut original_length = 0;
            let mut original_cells = 0;
            let mut start_column = 0;
            if mode & 0x200 != 0 {
                virtual_column(
                    *crate::input::buffer::buffer_hf::current_window(),
                    cursor(),
                    ptr::null_mut(),
                    &mut start_column,
                    ptr::null_mut(),
                );
                original_cells = cell_width(
                    *crate::input::buffer::buffer_hf::current_window(),
                    cursor_text(),
                    start_column,
                );
            }
            reovim_del_char_after_col(limit);
            if mode & 0x200 != 0 {
                original_length = text_length();
            }
            super::reovim_replace_pop_ins();
            if mode & 0x200 != 0 {
                let p = cursor_text();
                let inserted_length = text_length() - original_length;
                let mut column = start_column;
                let mut index = 0;
                while index < inserted_length {
                    column += cell_width(
                        *crate::input::buffer::buffer_hf::current_window(),
                        p.add(index as usize),
                        column,
                    );
                    // Native counts cluster bytes from the original p on each iteration.
                    index += crate::grapheme::reovim_utfc_ptr2len(
                        p,
                        crate::value::mbyte::retired::utf_composinglike,
                    );
                }
                column -= start_column;
                (*cursor()).col += inserted_length;
                while column > original_cells && cursor_character() == 32 {
                    delete_character(false);
                    original_cells += 1;
                }
                (*cursor()).col -= inserted_length;
            }
            crate::storage::change::views::reovim_change_bytes((*cursor()).line, (*cursor()).col);
        } else if character == 0 {
            reovim_del_char_after_col(limit);
        }
    }
}
/// Backspace until cursor column reaches `column`.
pub fn reovim_backspace_until_column(column: i32) {
    // SAFETY: Single-threaded editor runtime; cursor and replace state are live.
    unsafe {
        while (*cursor()).col > column {
            (*cursor()).col -= 1;
            if *crate::input::state::state_hf::mode() & 0x100 != 0 {
                reovim_replace_do_bs(column);
            } else if !reovim_del_char_after_col(column) {
                break;
            }
        }
    }
}

pub(crate) use crate::cursor::plines::reovim_getvcol as virtual_column;
pub(crate) use crate::cursor::plines::reovim_win_chartabsize as cell_width;
pub(crate) use crate::cursor::reovim_getviscol as visual_column;
