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
#[inline]
pub(crate) unsafe fn auto_format(trailblank: bool, prev_line: bool) {
    unsafe { crate::value::textformat::retired::entry_auto_format(trailblank, prev_line) }
}
#[inline]
pub(crate) unsafe fn check_auto_format(end_insert: bool) {
    unsafe { crate::value::textformat::retired::entry_check_auto_format(end_insert) }
}
#[inline]
pub(crate) unsafe fn selection() {
    unsafe { crate::value::normal_mode::reovim_start_selection() }
}
// Keep the large character-size scratch out of callers on nonvirtual cursor paths.
#[inline(never)]
pub(crate) unsafe fn advance(window: *mut core::ffi::c_void, column: i32) -> i32 {
    unsafe {
        let mut context = core::mem::MaybeUninit::<super::text::CharacterSizeContext>::uninit();
        crate::cursor::reovim_coladvance(window, column, context.as_mut_ptr().cast())
    }
}
#[inline]
pub(crate) unsafe fn cursor_character() -> i32 {
    unsafe { crate::utf8::reovim_utf_ptr2char(cursor_text()) }
}
#[inline]
pub(crate) unsafe fn character_at(position: *mut Position) -> i32 {
    unsafe { crate::storage::memline::reovim_ml_position_char(position) }
}
#[inline]
pub(crate) unsafe fn increment() -> i32 {
    unsafe { crate::storage::memline::reovim_ml_increment(cursor()) }
}
#[inline]
pub(crate) unsafe fn check_column(window: *mut core::ffi::c_void) {
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { crate::cursor::reovim_check_cursor_col(window) }
}
#[inline]
pub(crate) unsafe fn delete_character(fix: bool) -> i32 {
    unsafe { crate::storage::change::reovim_change_delete_character(fix) }
}
#[inline]
pub(crate) unsafe fn check_visual() {
    unsafe { crate::cursor::reovim_check_visual_pos() }
}
#[inline]
pub(crate) unsafe fn delete_bytes(count: i32, fix: bool, combine: bool) -> i32 {
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { crate::storage::change::reovim_change_delete_bytes(count, fix, combine) }
}
#[inline]
pub(crate) unsafe fn format_option(character: i32) -> bool {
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

pub(super) unsafe fn virtual_active(win: *mut core::ffi::c_void) -> bool {
    unsafe { crate::input::state::reovim_virtual_active(win) }
}
pub(super) unsafe fn adjust_cursor() {
    unsafe {
        crate::value::marks::reovim_mark_mb_adjustpos(buffer().cast(), cursor());
    }
}
pub(super) unsafe fn cursor_text() -> *mut u8 {
    unsafe { super::arrow::current_line().add((*cursor()).col as usize) }
}
pub(super) unsafe fn text_length() -> i32 {
    unsafe { crate::storage::memline::reovim_ml_length((*cursor()).line) - (*cursor()).col }
}
unsafe fn compatibility_indent(mut text: *const u8) -> bool {
    unsafe {
        while *text != 0 {
            if *text == b'I' {
                return true;
            }
            text = text.add(1);
        }
        false
    }
}
fn white(character: i32) -> bool {
    matches!(character, 32 | 9)
}

/// # Safety
/// Native insert state, marks and services must obey the insert-mode ownership contract.
pub unsafe extern "C" fn reovim_stop_insert(end: *mut Position, escape: i32, no_move: i32) {
    unsafe {
        super::super::buffer::reovim_stop_redo_ins();
        crate::allocation::reovim_xfree((*crate::input::edit::edit_hf::stack()).items.cast());
        *crate::input::edit::edit_hf::stack() = crate::storage::updates::Vector {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        };
        let inserted = super::super::buffer::reovim_get_inserted();
        let added = if inserted.data.is_null() {
            0
        } else {
            (inserted.size as i32).wrapping_sub(
                *crate::input::edit::retired::new_insert_skip
                    .get()
                    .cast::<i32>(),
            )
        };
        if *crate::input::edit::retired::did_restart_edit
            .get()
            .cast_const()
            .cast::<i32>()
            == 0
            || added > 0
        {
            crate::allocation::reovim_xfree((*crate::input::edit::edit_hf::last()).data.cast());
            *crate::input::edit::edit_hf::last() = crate::decoration::ApiString {
                data: inserted.data,
                size: inserted.size,
            };
            *crate::input::edit::edit_hf::skip() = if added < 0 {
                0
            } else {
                *crate::input::edit::retired::new_insert_skip
                    .get()
                    .cast::<i32>()
            };
        } else {
            crate::allocation::reovim_xfree(inserted.data.cast());
        }
        if !*super::retired::arrow_used() && !end.is_null() {
            if !*crate::input::edit::edit_hf::need_undo() && format_option(97) {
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
                && *crate::startup::globals_retired::did_ai.get().cast::<bool>()
                && (escape != 0
                    || (!compatibility_indent(
                        *crate::startup::globals_retired::p_cpo
                            .get()
                            .cast_const()
                            .cast::<*const u8>(),
                    ) && (*cursor()).line != (*end).line))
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
                    if character != 0 && character_at(&mut saved) == 0 {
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
        *crate::startup::globals_retired::did_ai.get().cast::<bool>() = false;
        *crate::startup::globals_retired::did_si.get().cast::<bool>() = false;
        *crate::startup::globals_retired::can_si.get().cast::<bool>() = false;
        *crate::startup::globals_retired::can_si_back
            .get()
            .cast::<bool>() = false;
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

/// # Safety
/// Cursor services and current line storage follow the Native deletion contract.
pub unsafe extern "C" fn reovim_del_char_after_col(limit: i32) -> bool {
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

/// # Safety
/// Selection services and input state follow the Native key dispatch contract.
pub unsafe extern "C" fn reovim_ins_start_select(character: i32) -> bool {
    unsafe {
        if !*super::retired::km_startsel() {
            return false;
        }
        let shifted_navigation = *crate::input::buffer::buffer_hf::modifiers() & 2 != 0
            && SELECTION_KEYS[..6].contains(&character);
        if !shifted_navigation && !SELECTION_KEYS[6..].contains(&character) {
            return false;
        }
        selection();
        super::super::buffer::reovim_stuffcharReadbuff(15);
        if *crate::input::buffer::buffer_hf::modifiers() != 0 {
            let bytes = [
                128,
                252,
                *crate::input::buffer::buffer_hf::modifiers() as u8,
                0,
            ];
            super::super::buffer::reovim_stuffReadbuffLen(bytes.as_ptr(), 3);
        }
        super::super::buffer::reovim_stuffcharReadbuff(character);
        true
    }
}

/// # Safety
/// Native restart flags and current window must be valid for insert mode.
pub unsafe extern "C" fn reovim_ins_ctrl_o() {
    unsafe {
        *(crate::startup::globals_retired::restart_VIsual_select
            .get()
            .cast::<i32>()) = 0;
        let mode = *crate::input::state::state_hf::mode();
        *crate::startup::globals_retired::restart_edit
            .get()
            .cast::<i32>() = if mode & 0x200 != 0 {
            86
        } else if mode & 0x100 != 0 {
            82
        } else {
            73
        };
        *super::retired::ins_at_eol() =
            if virtual_active(*crate::input::buffer::buffer_hf::current_window()) {
                false
            } else {
                cursor_character() == 0
            };
    }
}

/// # Safety
/// Insert/undo state and open-line services follow the Native newline contract.
pub unsafe extern "C" fn reovim_ins_eol(character: i32) -> bool {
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
        if virtual_active(*crate::input::buffer::buffer_hf::current_window())
            && (*cursor()).extra > 0
        {
            advance(
                *crate::input::buffer::buffer_hf::current_window(),
                visual_column(),
            );
        }
        if *(crate::input::edit::retired::revins_on
            .get()
            .cast_const()
            .cast::<bool>())
        {
            (*cursor()).col += text_length();
        }
        super::super::buffer::reovim_AppendToRedobuff(c"\n".as_ptr().cast());
        let result = crate::storage::change::open::reovim_change_open_line(
            1,
            if format_option(114) { 2 } else { 0 },
            *crate::startup::globals_retired::old_indent
                .get()
                .cast::<i32>(),
            ptr::null_mut(),
        );
        *crate::startup::globals_retired::old_indent
            .get()
            .cast::<i32>() = 0;
        *crate::input::edit::edit_hf::cindent() = true;
        crate::input::edit::arrow::open_fold();
        result
    }
}

/// # Safety
/// Replace-stack and current buffer services follow the Native virtual-replace contract.
pub unsafe extern "C" fn reovim_replace_do_bs(limit: i32) {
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
/// # Safety
/// Cursor and replace state must be live for the Native backspace limit contract.
pub unsafe extern "C" fn reovim_backspace_until_column(column: i32) {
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

#[inline]
pub(crate) unsafe fn visual_column() -> i32 {
    unsafe { crate::cursor::reovim_getviscol() }
}
#[inline]
pub(crate) unsafe fn virtual_column(
    a0: *mut core::ffi::c_void,
    a1: *mut Position,
    a2: *mut i32,
    a3: *mut i32,
    a4: *mut i32,
) {
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { crate::cursor::plines::reovim_getvcol(a0, a1, a2, a3, a4) }
}
#[inline]
pub(crate) unsafe fn cell_width(a0: *mut core::ffi::c_void, a1: *mut u8, a2: i32) -> i32 {
    unsafe { crate::cursor::plines::reovim_win_chartabsize(a0, a1, a2) }
}
