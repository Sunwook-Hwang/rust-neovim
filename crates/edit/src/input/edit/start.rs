//! Insert lifecycle enters the Rust state engine and retains reentry/redo ordering.
use super::{controller::InsertState, cursor};
use crate::input::{buffer, complete};
use core::ffi::c_void;
/// `EVENT_INSERTLEAVE`.
pub(crate) const LEAVE_EVENT: i32 = 74;
/// `EVENT_INSERTENTER`.
pub(crate) const ENTER_EVENT: i32 = 73;
/// `offsetof(buf_T,b_last_changedtick)`.
pub(crate) const LAST_TICK: usize = 248;
#[inline]
pub(crate) unsafe fn update_folds() {
    unsafe { crate::fold::reovim_fold_update_after_insert() }
}
#[inline]
unsafe fn warning(buffer: *mut c_void, column: i32) {
    // SAFETY: Caller guarantees `buffer` is a valid live `buf_T` pointer.
    unsafe { crate::storage::change::notify::reovim_change_warning(buffer, column) }
}

#[inline]
pub(crate) unsafe fn delay(scroll: bool) {
    unsafe { crate::message::reovim_msg_check_for_delay(scroll) }
}
#[inline]
pub(crate) unsafe fn highlight() {
    unsafe { crate::upcalls_l4_display::reovim_upcall_l4d_hg_changed() }
}

/// # Safety
/// InsertState and current buffer/window remain valid through the ordered Native callbacks.
pub unsafe extern "C" fn reovim_insert_enter(
    state: *mut InsertState,
    _host: *const core::ffi::c_void,
) {
    unsafe {
        let s = state;

        let mode = crate::input::state::state_hf::mode().cast_mut();
        (*s).did_backspace = true;
        (*s).old_top_fill = -1;
        (*s).replace_state = 0x110;
        (*s).pending_command = (*s).command_character;
        (*s).just_started = true;
        *crate::input::edit::retired::did_restart_edit
            .get()
            .cast_const()
            .cast::<i32>()
            .cast_mut() = *crate::startup::globals_retired::restart_edit
            .get()
            .cast::<i32>();
        delay(true);
        *crate::input::edit::retired::update_Insstart_orig
            .get()
            .cast::<bool>() = true;
        complete::reovim_ins_compl_clear();
        if !matches!((*s).command_character, 114 | 118) {
            let saved = *cursor();
            let name = if (*s).command_character == 82 {
                c"r"
            } else if (*s).command_character == 86 {
                c"v"
            } else {
                c"i"
            };
            crate::input::edit::controller::set_variable(
                crate::input::edit::controller::INSERT_MODE_INDEX,
                name.as_ptr().cast(),
                1,
            );
            crate::input::edit::controller::set_variable(
                crate::input::edit::text::CHARACTER_VARIABLE,
                core::ptr::null(),
                -1,
            );
            super::controller::reovim_ins_apply_autocmds(ENTER_EVENT);
            if *crate::startup::globals_retired::need_highlight_changed
                .get()
                .cast_const()
                .cast::<bool>()
            {
                highlight();
            }
            let current = *cursor();
            if (current.line != saved.line
                || current.col != saved.col
                || current.extra != saved.extra)
                && *crate::input::edit::text::variable_string(
                    crate::input::edit::text::CHARACTER_VARIABLE,
                ) == 0
                && saved.line
                    <= *super::buffer()
                        .add(crate::input::edit::arrow::LINE_COUNT_OFFSET)
                        .cast::<i32>()
            {
                let saved_mode = *mode;
                *cursor() = saved;
                *mode = 16;
                crate::input::edit::lifecycle::check_column(
                    *crate::input::buffer::buffer_hf::current_window(),
                );
                *mode = saved_mode;
            }
        }
        if (*crate::startup::globals_retired::where_paste_started
            .get()
            .cast::<crate::value::mbyte::Position>())
        .line
            != 0
        {
            *(crate::startup::globals_retired::Insstart
                .get()
                .cast::<crate::value::mbyte::Position>()) =
                *crate::startup::globals_retired::where_paste_started
                    .get()
                    .cast::<crate::value::mbyte::Position>();
        } else {
            *(crate::startup::globals_retired::Insstart
                .get()
                .cast::<crate::value::mbyte::Position>()) = *cursor();
            if (*s).start_line != 0 {
                (*(crate::startup::globals_retired::Insstart
                    .get()
                    .cast::<crate::value::mbyte::Position>()))
                .col = 0;
            }
        }
        *crate::input::edit::retired::Insstart_textlen
            .get()
            .cast::<i32>() =
            crate::input::edit::retired::reovim_insert_line_width(super::arrow::current_line());
        *crate::input::edit::retired::Insstart_blank_vcol
            .get()
            .cast_const()
            .cast::<i32>()
            .cast_mut() = crate::input::edit::movement::MAX_COLUMN;
        if !*crate::startup::globals_retired::did_ai.get().cast::<bool>() {
            *crate::startup::globals_retired::ai_col.get().cast::<i32>() = 0;
        }
        if (*s).command_character != 0
            && *crate::startup::globals_retired::restart_edit
                .get()
                .cast::<i32>()
                == 0
        {
            buffer::reovim_ResetRedobuff();
            buffer::reovim_AppendNumberToRedobuff((*s).count);
            if matches!((*s).command_character, 86 | 118) {
                buffer::reovim_AppendCharToRedobuff(103);
                buffer::reovim_AppendCharToRedobuff(if (*s).command_character == 118 {
                    114
                } else {
                    82
                });
            } else {
                buffer::reovim_AppendCharToRedobuff((*s).command_character);
                if (*s).command_character == 103 {
                    buffer::reovim_AppendCharToRedobuff(73);
                } else if (*s).command_character == 114 {
                    (*s).count = 1;
                }
            }
        }
        if (*s).command_character == 82 {
            *mode = 0x110;
        } else if matches!((*s).command_character, 86 | 118) {
            *mode = 0x310;
            (*s).replace_state = 0x310;
            *crate::startup::globals_retired::orig_line_count
                .get()
                .cast::<i32>() = *super::buffer()
                .add(crate::input::edit::arrow::LINE_COUNT_OFFSET)
                .cast::<i32>();
            *crate::startup::globals_retired::vr_lines_changed
                .get()
                .cast::<i32>() = 1;
        } else {
            *mode = 16;
        }
        super::super::state::reovim_may_trigger_modechanged();
        *crate::startup::globals_retired::stop_insert_mode
            .get()
            .cast_const()
            .cast::<bool>()
            .cast_mut() = false;
        if crate::input::edit::lifecycle::cursor_character() == 9
            || crate::input::edit::retired::reovim_insert_inline_text()
        {
            *(*crate::input::buffer::buffer_hf::current_window())
                .cast::<u8>()
                .add(crate::input::edit::escape::WINDOW_VALID)
                .cast::<i32>() &= !7;
        }
        if *super::buffer()
            .add(crate::input::edit::controller::INPUT_MODE_OFFSET)
            .cast::<i64>()
            == 1
        {
            *mode |= 32;
        }
        crate::input::edit::escape::mouse();
        crate::input::edit::text::clear_show();
        *(crate::input::edit::retired::revins_on
            .get()
            .cast_const()
            .cast::<bool>())
        .cast_mut() =
            *mode == 16 && *crate::startup::globals_retired::p_ri.get().cast::<i32>() != 0;
        if *(crate::input::edit::retired::revins_on
            .get()
            .cast_const()
            .cast::<bool>())
        {
            super::ui::reovim_undisplay_dollar();
        }
        *crate::input::edit::retired::revins_chars
            .get()
            .cast::<i32>() = 0;
        *crate::input::edit::retired::revins_legal
            .get()
            .cast::<i32>() = 0;
        *crate::input::edit::retired::revins_scol
            .get()
            .cast_const()
            .cast::<i32>()
            .cast_mut() = -1;
        if *crate::startup::globals_retired::restart_edit
            .get()
            .cast::<i32>()
            != 0
            && buffer::reovim_stuff_empty()
        {
            *super::retired::arrow_used() = (*crate::startup::globals_retired::where_paste_started
                .get()
                .cast::<crate::value::mbyte::Position>())
            .line
                == 0;
            *crate::startup::globals_retired::restart_edit
                .get()
                .cast::<i32>() = 0;
            crate::input::edit::ui::validate_virtual(
                *crate::input::buffer::buffer_hf::current_window(),
            );
            crate::input::edit::redraw::cursor_want();
            if (*super::retired::ins_at_eol()
                && (*cursor()).line == *crate::input::edit::retired::o_lnum.get().cast::<i32>())
                || *(*crate::input::buffer::buffer_hf::current_window())
                    .cast::<u8>()
                    .add(crate::input::edit::movement::WANT_OFFSET)
                    .cast::<i32>()
                    > *(*crate::input::buffer::buffer_hf::current_window())
                        .cast::<u8>()
                        .add(crate::input::edit::ui::VIRTUAL_COLUMN)
                        .cast::<i32>()
            {
                let p = super::arrow::current_line().add((*cursor()).col as usize);
                if *p != 0 {
                    if *p.add(1) == 0 {
                        (*cursor()).col += 1;
                    } else {
                        (*s).index = crate::grapheme::reovim_utfc_ptr2len(
                            p,
                            crate::value::mbyte::retired::utf_composinglike,
                        );
                        if *p.add((*s).index as usize) == 0 {
                            (*cursor()).col += (*s).index;
                        }
                    }
                }
            }
            *super::retired::ins_at_eol() = false;
        } else {
            *super::retired::arrow_used() = false;
        }
        *crate::startup::globals_retired::need_start_insertmode
            .get()
            .cast::<bool>() = false;
        *crate::input::edit::edit_hf::need_undo().cast_mut() = true;
        (*crate::startup::globals_retired::where_paste_started
            .get()
            .cast::<crate::value::mbyte::Position>())
        .line = 0;
        *crate::input::edit::edit_hf::cindent() = true;
        if *crate::input::edit::retired::did_restart_edit
            .get()
            .cast_const()
            .cast::<i32>()
            == 0
        {
            crate::input::edit::arrow::open_fold();
        }
        (*s).index = 0;
        if *(crate::startup::globals_retired::p_smd
            .get()
            .cast_const()
            .cast::<i32>())
            != 0
            && *crate::startup::globals_retired::msg_silent
                .get()
                .cast_const()
                .cast::<i32>()
                == 0
        {
            (*s).index = crate::input::edit::controller::show_mode();
        }
        if *crate::input::edit::retired::did_restart_edit
            .get()
            .cast_const()
            .cast::<i32>()
            == 0
        {
            warning(
                super::buffer().cast(),
                if (*s).index == 0 { 0 } else { (*s).index + 1 },
            );
        }
        crate::input::edit::controller::cursor_shape();
        crate::input::digraph::reovim_do_digraph(-1);
        let inserted = buffer::reovim_get_inserted();
        *crate::input::edit::retired::new_insert_skip
            .get()
            .cast::<i32>() = inserted.size as i32;
        if !inserted.data.is_null() {
            crate::allocation::reovim_xfree(inserted.data.cast());
        }
        *crate::startup::globals_retired::old_indent
            .get()
            .cast::<i32>() = 0;
        loop {
            crate::input::state::reovim_state_enter(core::ptr::addr_of_mut!((*s).state));
            if super::escape::reovim_ins_esc(
                core::ptr::addr_of_mut!((*s).count),
                (*s).command_character,
                (*s).no_move,
            ) {
                break;
            }
        }
        if *super::retired::ins_at_eol() {
            *crate::input::edit::retired::o_lnum.get().cast::<i32>() = (*cursor()).line;
        }
        crate::input::edit::redraw::clear_popup();
        update_folds();
        if !matches!((*s).command_character, 114 | 118) && (*s).character != 3 {
            super::controller::reovim_ins_apply_autocmds(LEAVE_EVENT);
        }
        *super::retired::did_cursorhold() = false;
        if !buffer::reovim_char_avail()
            && *super::buffer()
                .add(crate::input::edit::redraw::TICKS[0])
                .cast::<i64>()
                == *super::buffer()
                    .add(crate::input::edit::controller::CHANGED_TICK_OFFSET)
                    .cast::<i64>()
        {
            *super::buffer().add(LAST_TICK).cast::<i64>() = *super::buffer()
                .add(crate::input::edit::controller::CHANGED_TICK_OFFSET)
                .cast::<i64>();
        }
    }
}
