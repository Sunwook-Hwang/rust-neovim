//! Insert completion owns redo text and restores cursor state after formatting services.
use super::{Position, buffer, cursor};
use core::ptr;

/// Every former `LifecycleHost` field is a constant or a direct reference now; the type stays
/// as an address token because exports and other hosts still pass `&LifecycleHost` pointers.
pub type LifecycleHost = u8;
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
    unsafe { crate::value::normal_mode::reovim_start_selection(crate::input::hosts::normal_mode()) }
}
// Keep the large character-size scratch out of callers on nonvirtual cursor paths.
#[inline(never)]
pub(crate) unsafe fn advance(window: *mut core::ffi::c_void, column: i32) -> i32 {
    unsafe {
        let mut context = core::mem::MaybeUninit::<super::text::CharacterSizeContext>::uninit();
        crate::cursor::reovim_coladvance(
            window,
            column,
            context.as_mut_ptr().cast(),
            (*((&raw const crate::value::marks::retired::reovim_mark_host)
                .cast::<crate::value::marks::MarkHost>()))
            .cursor(),
        )
    }
}
#[inline]
pub(crate) unsafe fn cursor_character() -> i32 {
    unsafe { crate::utf8::reovim_utf_ptr2char(cursor_text()) }
}
#[inline]
pub(crate) unsafe fn character_at(position: *mut Position) -> i32 {
    unsafe {
        crate::storage::memline::reovim_ml_position_char(
            position,
            crate::storage::change::retired::reovim_storage_change_host.memline(),
        )
    }
}
#[inline]
pub(crate) unsafe fn increment() -> i32 {
    unsafe {
        crate::storage::memline::reovim_ml_increment(
            cursor(&crate::input::edit::retired::reovim_edit_host),
            crate::storage::change::retired::reovim_storage_change_host.memline(),
        )
    }
}
#[inline]
pub(crate) unsafe fn check_column(window: *mut core::ffi::c_void) {
    unsafe {
        crate::cursor::reovim_check_cursor_col(
            window,
            (*((&raw const crate::value::marks::retired::reovim_mark_host)
                .cast::<crate::value::marks::MarkHost>()))
            .cursor(),
        )
    }
}
#[inline]
pub(crate) unsafe fn delete_character(fix: bool) -> i32 {
    unsafe {
        crate::storage::change::reovim_change_delete_character(
            fix,
            &raw const crate::storage::change::retired::reovim_storage_change_host,
        )
    }
}
#[inline]
pub(crate) unsafe fn check_visual() {
    unsafe {
        crate::cursor::reovim_check_visual_pos(
            (*((&raw const crate::value::marks::retired::reovim_mark_host)
                .cast::<crate::value::marks::MarkHost>()))
            .cursor(),
        )
    }
}
#[inline]
pub(crate) unsafe fn delete_bytes(count: i32, fix: bool, combine: bool) -> i32 {
    unsafe {
        crate::storage::change::reovim_change_delete_bytes(
            count,
            fix,
            combine,
            &raw const crate::storage::change::retired::reovim_storage_change_host,
        )
    }
}
#[inline]
pub(crate) unsafe fn format_option(character: i32) -> bool {
    unsafe {
        *(&raw const crate::startup::globals_retired::p_paste).cast::<i32>() == 0
            && !crate::text_unicode::reovim_text_strchr(
                *buffer(&crate::input::edit::retired::reovim_edit_host)
                    .add(FORMAT_OPTION_OFFSET)
                    .cast::<*const u8>(),
                character,
            )
            .is_null()
    }
}

pub(super) unsafe fn virtual_active(win: *mut core::ffi::c_void) -> bool {
    unsafe {
        crate::input::state::reovim_virtual_active(win, crate::input::buffer::buffer_hf::state())
    }
}
pub(super) unsafe fn adjust_cursor() {
    unsafe {
        let e = &crate::input::edit::retired::reovim_edit_host;
        crate::value::marks::reovim_mark_mb_adjustpos(
            buffer(e).cast(),
            cursor(e),
            (&raw const crate::value::marks::retired::reovim_mark_host)
                .cast::<crate::value::marks::MarkHost>(),
        );
    }
}
pub(super) unsafe fn cursor_text() -> *mut u8 {
    unsafe {
        super::arrow::current_line(&crate::input::edit::retired::reovim_insert_arrow_host)
            .add((*cursor(&crate::input::edit::retired::reovim_edit_host)).col as usize)
    }
}
pub(super) unsafe fn text_length() -> i32 {
    unsafe {
        let e = &crate::input::edit::retired::reovim_edit_host;
        crate::storage::memline::reovim_ml_length(
            (*cursor(e)).line,
            crate::storage::change::retired::reovim_storage_change_host.memline(),
        ) - (*cursor(e)).col
    }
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
pub unsafe extern "C" fn reovim_stop_insert(
    end: *mut Position,
    escape: i32,
    no_move: i32,
    _host: *const LifecycleHost,
) {
    unsafe {
        let e = &crate::input::edit::retired::reovim_edit_host;
        super::super::buffer::reovim_stop_redo_ins(crate::input::edit::edit_hf::buffers());
        crate::allocation::reovim_xfree(
            (*crate::input::edit::edit_hf::stack()).items.cast(),
            crate::input::edit::edit_hf::allocation(),
        );
        *crate::input::edit::edit_hf::stack() = crate::storage::updates::Vector {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        };
        let inserted =
            super::super::buffer::reovim_get_inserted(crate::input::edit::edit_hf::buffers());
        let added = if inserted.data.is_null() {
            0
        } else {
            (inserted.size as i32).wrapping_sub(
                *(&raw mut crate::input::edit::retired::new_insert_skip).cast::<i32>(),
            )
        };
        if *(&raw const crate::input::edit::retired::did_restart_edit).cast::<i32>() == 0
            || added > 0
        {
            crate::allocation::reovim_xfree(
                (*crate::input::edit::edit_hf::last()).data.cast(),
                crate::input::edit::edit_hf::allocation(),
            );
            *crate::input::edit::edit_hf::last() = crate::decoration::ApiString {
                data: inserted.data,
                size: inserted.size,
            };
            *crate::input::edit::edit_hf::skip() = if added < 0 {
                0
            } else {
                *(&raw mut crate::input::edit::retired::new_insert_skip).cast::<i32>()
            };
        } else {
            crate::allocation::reovim_xfree(
                inserted.data.cast(),
                crate::input::edit::edit_hf::allocation(),
            );
        }
        if !*super::retired::arrow_used() && !end.is_null() {
            if !*crate::input::edit::edit_hf::need_undo() && format_option(97) {
                let saved = *cursor(e);
                let mut character = 120;
                if (*cursor(e)).col > 0 && cursor_character() == 0 {
                    crate::input::edit::edit_hf::decrement();
                    character = cursor_character();
                    if !white(character) {
                        *cursor(e) = saved;
                    }
                }
                auto_format(true, false);
                if white(character) {
                    if cursor_character() != 0 {
                        increment();
                    }
                    if cursor_character() == 0
                        && (*cursor(e)).line == saved.line
                        && (*cursor(e)).col == saved.col
                    {
                        (*cursor(e)).extra = saved.extra;
                    }
                }
            }
            check_auto_format(true);
            // Re-read the current window/buffer after each formatting or deletion service.
            if no_move == 0
                && *(&raw mut crate::startup::globals_retired::did_ai).cast::<bool>()
                && (escape != 0
                    || (!compatibility_indent(
                        *(&raw const crate::startup::globals_retired::p_cpo).cast::<*const u8>(),
                    ) && (*cursor(e)).line != (*end).line))
                && (*end).line
                    <= *buffer(e)
                        .add(crate::input::edit::arrow::LINE_COUNT_OFFSET)
                        .cast::<i32>()
            {
                let mut saved = *cursor(e);
                let previous_column = (*end).col;
                *cursor(e) = *end;
                check_column(*crate::input::buffer::buffer_hf::current_window());
                let character = loop {
                    if cursor_character() == 0 && (*cursor(e)).col > 0 {
                        (*cursor(e)).col -= 1;
                    }
                    let character = cursor_character();
                    if !white(character) || delete_character(true) == 0 {
                        break character;
                    }
                };
                if (*cursor(e)).line != saved.line {
                    *cursor(e) = saved;
                } else if (*cursor(e)).col < previous_column {
                    saved = *cursor(e);
                    saved.col += 1;
                    if character != 0 && character_at(&mut saved) == 0 {
                        (*cursor(e)).col += 1;
                    }
                }
                if *(&raw const crate::startup::globals_retired::VIsual_active).cast::<bool>() {
                    check_visual();
                }
            }
        }
        *(&raw mut crate::startup::globals_retired::did_ai).cast::<bool>() = false;
        *(&raw mut crate::startup::globals_retired::did_si).cast::<bool>() = false;
        *(&raw mut crate::startup::globals_retired::can_si).cast::<bool>() = false;
        *(&raw mut crate::startup::globals_retired::can_si_back).cast::<bool>() = false;
        if !end.is_null() {
            *buffer(e).add(MARKS[0]).cast::<Position>() =
                *((&raw mut crate::startup::globals_retired::Insstart)
                    .cast::<crate::value::mbyte::Position>());
            *buffer(e).add(MARKS[1]).cast::<Position>() =
                *(&raw const crate::startup::globals_retired::Insstart_orig)
                    .cast::<crate::value::mbyte::Position>();
            *buffer(e).add(MARKS[2]).cast::<Position>() = *end;
        }
    }
}

/// # Safety
/// Cursor services and current line storage follow the Native deletion contract.
pub unsafe extern "C" fn reovim_del_char_after_col(
    limit: i32,
    _host: *const LifecycleHost,
) -> bool {
    unsafe {
        let e = &crate::input::edit::retired::reovim_edit_host;
        if limit >= 0 {
            let end_column = (*cursor(e)).col + 1;
            adjust_cursor();
            while (*cursor(e)).col < limit {
                let length = crate::utf8::reovim_utf_ptr2len(cursor_text());
                if length == 0 {
                    break;
                }
                (*cursor(e)).col += length;
            }
            if *cursor_text() == 0 || (*cursor(e)).col == end_column {
                return false;
            }
            delete_bytes(end_column - (*cursor(e)).col, false, true);
        } else {
            delete_character(false);
        }
        true
    }
}

/// # Safety
/// Selection services and input state follow the Native key dispatch contract.
pub unsafe extern "C" fn reovim_ins_start_select(
    character: i32,
    _host: *const LifecycleHost,
) -> bool {
    unsafe {
        if !*super::retired::km_startsel() {
            return false;
        }
        let b = &*crate::input::edit::edit_hf::buffers();
        let shifted_navigation = *crate::input::buffer::buffer_hf::modifiers() & 2 != 0
            && SELECTION_KEYS[..6].contains(&character);
        if !shifted_navigation && !SELECTION_KEYS[6..].contains(&character) {
            return false;
        }
        selection();
        super::super::buffer::reovim_stuffcharReadbuff(15, b);
        if *crate::input::buffer::buffer_hf::modifiers() != 0 {
            let bytes = [
                128,
                252,
                *crate::input::buffer::buffer_hf::modifiers() as u8,
                0,
            ];
            super::super::buffer::reovim_stuffReadbuffLen(bytes.as_ptr(), 3, b);
        }
        super::super::buffer::reovim_stuffcharReadbuff(character, b);
        true
    }
}

/// # Safety
/// Native restart flags and current window must be valid for insert mode.
pub unsafe extern "C" fn reovim_ins_ctrl_o(_host: *const LifecycleHost) {
    unsafe {
        let _b = &*crate::input::edit::edit_hf::buffers();
        *((&raw mut crate::startup::globals_retired::restart_VIsual_select).cast::<i32>()) = 0;
        let mode = *crate::input::state::state_hf::mode();
        *(&raw mut crate::startup::globals_retired::restart_edit).cast::<i32>() =
            if mode & 0x200 != 0 {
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
pub unsafe extern "C" fn reovim_ins_eol(character: i32, _host: *const LifecycleHost) -> bool {
    unsafe {
        let a = &crate::input::edit::retired::reovim_insert_arrow_host;
        let e = &crate::input::edit::retired::reovim_edit_host;
        let b = &*crate::input::edit::edit_hf::buffers();
        if super::arrow::reovim_echeck_abbr(character + 256, a) {
            return true;
        }
        if super::arrow::reovim_stop_arrow(a) == 0 {
            return false;
        }
        super::ui::reovim_undisplay_dollar(
            (&raw const crate::input::edit::retired::reovim_insert_ui_host),
        );
        let mode = *crate::input::state::state_hf::mode();
        if mode & 0x100 != 0 && mode & 0x200 == 0 {
            super::reovim_replace_push_nul(e);
        }
        if virtual_active(*crate::input::buffer::buffer_hf::current_window())
            && (*cursor(e)).extra > 0
        {
            advance(
                *crate::input::buffer::buffer_hf::current_window(),
                visual_column(),
            );
        }
        if *((&raw const crate::input::edit::retired::revins_on).cast::<bool>()) {
            (*cursor(e)).col += text_length();
        }
        super::super::buffer::reovim_AppendToRedobuff(c"\n".as_ptr().cast(), b);
        let result = crate::storage::change::open::reovim_change_open_line(
            1,
            if format_option(114) { 2 } else { 0 },
            *(&raw mut crate::startup::globals_retired::old_indent).cast::<i32>(),
            ptr::null_mut(),
        );
        *(&raw mut crate::startup::globals_retired::old_indent).cast::<i32>() = 0;
        *crate::input::edit::edit_hf::cindent() = true;
        crate::input::edit::arrow::open_fold();
        result
    }
}

/// # Safety
/// Replace-stack and current buffer services follow the Native virtual-replace contract.
pub unsafe extern "C" fn reovim_replace_do_bs(limit: i32, host: *const LifecycleHost) {
    unsafe {
        let h = &*host;
        let e = &crate::input::edit::retired::reovim_edit_host;
        let _b = &*crate::input::edit::edit_hf::buffers();
        let mode = *crate::input::state::state_hf::mode();
        let character = super::reovim_replace_pop_if_nul(e);
        if character > 0 {
            let mut original_length = 0;
            let mut original_cells = 0;
            let mut start_column = 0;
            if mode & 0x200 != 0 {
                virtual_column(
                    *crate::input::buffer::buffer_hf::current_window(),
                    cursor(e),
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
            reovim_del_char_after_col(limit, h);
            if mode & 0x200 != 0 {
                original_length = text_length();
            }
            super::reovim_replace_pop_ins(e);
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
                (*cursor(e)).col += inserted_length;
                while column > original_cells && cursor_character() == 32 {
                    delete_character(false);
                    original_cells += 1;
                }
                (*cursor(e)).col -= inserted_length;
            }
            crate::storage::change::views::reovim_change_bytes(
                (*cursor(e)).line,
                (*cursor(e)).col,
                (&raw const crate::storage::change::retired::reovim_storage_view_host)
                    .cast::<crate::storage::change::views::ViewHost>(),
            );
        } else if character == 0 {
            reovim_del_char_after_col(limit, h);
        }
    }
}
/// # Safety
/// Cursor and replace state must be live for the Native backspace limit contract.
pub unsafe extern "C" fn reovim_backspace_until_column(column: i32, host: *const LifecycleHost) {
    unsafe {
        let h = &*host;
        let e = &crate::input::edit::retired::reovim_edit_host;
        while (*cursor(e)).col > column {
            (*cursor(e)).col -= 1;
            if *crate::input::state::state_hf::mode() & 0x100 != 0 {
                reovim_replace_do_bs(column, h);
            } else if !reovim_del_char_after_col(column, h) {
                break;
            }
        }
    }
}

#[inline]
pub(crate) unsafe fn visual_column() -> i32 {
    unsafe {
        let e = &crate::input::edit::retired::reovim_edit_host;
        let _v = super::viewport(e);
        crate::cursor::reovim_getviscol(crate::cursor::hosts::cursor())
    }
}
#[inline]
pub(crate) unsafe fn virtual_column(
    a0: *mut core::ffi::c_void,
    a1: *mut Position,
    a2: *mut i32,
    a3: *mut i32,
    a4: *mut i32,
) {
    unsafe {
        let e = &crate::input::edit::retired::reovim_edit_host;
        let _v = super::viewport(e);
        crate::cursor::plines::reovim_getvcol(a0, a1, a2, a3, a4, crate::cursor::hosts::plines())
    }
}
#[inline]
pub(crate) unsafe fn cell_width(a0: *mut core::ffi::c_void, a1: *mut u8, a2: i32) -> i32 {
    unsafe {
        let e = &crate::input::edit::retired::reovim_edit_host;
        let _v = super::viewport(e);
        crate::cursor::plines::reovim_win_chartabsize(a0, a1, a2, crate::cursor::hosts::plines())
    }
}
