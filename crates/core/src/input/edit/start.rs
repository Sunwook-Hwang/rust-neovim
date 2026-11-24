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
    unsafe {
        crate::fold::reovim_fold_update_after_insert(&raw const super::reovim_fold_mutation_host)
    }
}
#[inline]
unsafe fn warning(buffer: *mut c_void, column: i32) {
    unsafe {
        crate::storage::change::notify::reovim_change_warning(
            buffer,
            column,
            (&raw const crate::storage::change::retired::reovim_storage_notify_host)
                .cast::<crate::storage::change::notify::NotifyHost>(),
        )
    }
}

#[inline]
pub(crate) unsafe fn delay(scroll: bool) {
    unsafe {
        let e = &crate::input::edit::retired::reovim_edit_host;
        let m = super::messages(e);
        crate::message::reovim_msg_check_for_delay(scroll, m)
    }
}
#[inline]
pub(crate) unsafe fn highlight() {
    unsafe {
        let e = &crate::input::edit::retired::reovim_edit_host;
        let m = super::messages(e);
        crate::highlight_group::reovim_highlight_changed((*(*m).screen).highlights)
    }
}

/// # Safety
/// InsertState and current buffer/window remain valid through the ordered Native callbacks.
pub unsafe extern "C" fn reovim_insert_enter(
    state: *mut InsertState,
    _host: *const core::ffi::c_void,
) {
    unsafe {
        let s = state;

        let esc = &*(&raw const crate::input::edit::retired::reovim_insert_escape_host)
            .cast::<crate::input::edit::escape::EscapeHost>();
        let c = &crate::input::edit::retired::reovim_insert_controller_host;
        let a = &crate::input::edit::retired::reovim_insert_arrow_host;
        let e = &crate::input::edit::retired::reovim_edit_host;
        let b = &*crate::input::edit::edit_hf::buffers();
        let mode = (*crate::input::buffer::buffer_hf::state()).mode.cast_mut();
        (*s).did_backspace = true;
        (*s).old_top_fill = -1;
        (*s).replace_state = 0x110;
        (*s).pending_command = (*s).command_character;
        (*s).just_started = true;
        *(&raw const crate::input::edit::retired::did_restart_edit)
            .cast::<i32>()
            .cast_mut() = *(&raw mut crate::startup::globals_retired::restart_edit).cast::<i32>();
        delay(true);
        *(&raw mut crate::input::edit::retired::update_Insstart_orig).cast::<bool>() = true;
        complete::reovim_ins_compl_clear(
            (&raw const crate::input::complete::retired::reovim_complete_host)
                .cast::<crate::input::complete::CompleteHost>(),
        );
        if !matches!((*s).command_character, 114 | 118) {
            let saved = *cursor(e);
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
            super::controller::reovim_ins_apply_autocmds(ENTER_EVENT, c);
            if *(&raw const crate::startup::globals_retired::need_highlight_changed).cast::<bool>()
            {
                highlight();
            }
            let current = *cursor(e);
            if (current.line != saved.line
                || current.col != saved.col
                || current.extra != saved.extra)
                && *crate::input::edit::text::variable_string(
                    crate::input::edit::text::CHARACTER_VARIABLE,
                ) == 0
                && saved.line
                    <= *super::buffer(e)
                        .add(crate::input::edit::arrow::LINE_COUNT_OFFSET)
                        .cast::<i32>()
            {
                let saved_mode = *mode;
                *cursor(e) = saved;
                *mode = 16;
                crate::input::edit::lifecycle::check_column(
                    *crate::input::buffer::buffer_hf::current_window(),
                );
                *mode = saved_mode;
            }
        }
        if (*(&raw mut crate::startup::globals_retired::where_paste_started)
            .cast::<crate::value::mbyte::Position>())
        .line
            != 0
        {
            *((&raw mut crate::startup::globals_retired::Insstart)
                .cast::<crate::value::mbyte::Position>()) =
                *(&raw mut crate::startup::globals_retired::where_paste_started)
                    .cast::<crate::value::mbyte::Position>();
        } else {
            *((&raw mut crate::startup::globals_retired::Insstart)
                .cast::<crate::value::mbyte::Position>()) = *cursor(e);
            if (*s).start_line != 0 {
                (*((&raw mut crate::startup::globals_retired::Insstart)
                    .cast::<crate::value::mbyte::Position>()))
                .col = 0;
            }
        }
        *(&raw mut crate::input::edit::retired::Insstart_textlen).cast::<i32>() =
            crate::input::edit::retired::reovim_insert_line_width(super::arrow::current_line(a));
        *(&raw const crate::input::edit::retired::Insstart_blank_vcol)
            .cast::<i32>()
            .cast_mut() = crate::input::edit::movement::MAX_COLUMN;
        if !*(&raw mut crate::startup::globals_retired::did_ai).cast::<bool>() {
            *(&raw mut crate::startup::globals_retired::ai_col).cast::<i32>() = 0;
        }
        if (*s).command_character != 0
            && *(&raw mut crate::startup::globals_retired::restart_edit).cast::<i32>() == 0
        {
            buffer::reovim_ResetRedobuff(b);
            buffer::reovim_AppendNumberToRedobuff((*s).count, b);
            if matches!((*s).command_character, 86 | 118) {
                buffer::reovim_AppendCharToRedobuff(103, b);
                buffer::reovim_AppendCharToRedobuff(
                    if (*s).command_character == 118 {
                        114
                    } else {
                        82
                    },
                    b,
                );
            } else {
                buffer::reovim_AppendCharToRedobuff((*s).command_character, b);
                if (*s).command_character == 103 {
                    buffer::reovim_AppendCharToRedobuff(73, b);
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
            *(&raw mut crate::startup::globals_retired::orig_line_count).cast::<i32>() =
                *super::buffer(e)
                    .add(crate::input::edit::arrow::LINE_COUNT_OFFSET)
                    .cast::<i32>();
            *(&raw mut crate::startup::globals_retired::vr_lines_changed).cast::<i32>() = 1;
        } else {
            *mode = 16;
        }
        super::super::state::reovim_may_trigger_modechanged(
            crate::input::buffer::buffer_hf::state(),
        );
        *(&raw const crate::startup::globals_retired::stop_insert_mode)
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
        if *super::buffer(e)
            .add(crate::input::edit::controller::INPUT_MODE_OFFSET)
            .cast::<i64>()
            == 1
        {
            *mode |= 32;
        }
        crate::input::edit::escape::mouse();
        crate::input::edit::text::clear_show();
        *((&raw const crate::input::edit::retired::revins_on).cast::<bool>()).cast_mut() =
            *mode == 16 && *(&raw mut crate::startup::globals_retired::p_ri).cast::<i32>() != 0;
        if *((&raw const crate::input::edit::retired::revins_on).cast::<bool>()) {
            super::ui::reovim_undisplay_dollar(
                (&raw const crate::input::edit::retired::reovim_insert_ui_host),
            );
        }
        *(&raw mut crate::input::edit::retired::revins_chars).cast::<i32>() = 0;
        *(&raw mut crate::input::edit::retired::revins_legal).cast::<i32>() = 0;
        *(&raw const crate::input::edit::retired::revins_scol)
            .cast::<i32>()
            .cast_mut() = -1;
        if *(&raw mut crate::startup::globals_retired::restart_edit).cast::<i32>() != 0
            && buffer::reovim_stuff_empty(b)
        {
            *super::retired::arrow_used() =
                (*(&raw mut crate::startup::globals_retired::where_paste_started)
                    .cast::<crate::value::mbyte::Position>())
                .line
                    == 0;
            *(&raw mut crate::startup::globals_retired::restart_edit).cast::<i32>() = 0;
            crate::input::edit::ui::validate_virtual(
                *crate::input::buffer::buffer_hf::current_window(),
            );
            crate::input::edit::redraw::cursor_want();
            if (*super::retired::ins_at_eol()
                && (*cursor(e)).line
                    == *(&raw mut crate::input::edit::retired::o_lnum).cast::<i32>())
                || *(*crate::input::buffer::buffer_hf::current_window())
                    .cast::<u8>()
                    .add(crate::input::edit::movement::WANT_OFFSET)
                    .cast::<i32>()
                    > *(*crate::input::buffer::buffer_hf::current_window())
                        .cast::<u8>()
                        .add(crate::input::edit::ui::VIRTUAL_COLUMN)
                        .cast::<i32>()
            {
                let p = super::arrow::current_line(a).add((*cursor(e)).col as usize);
                if *p != 0 {
                    if *p.add(1) == 0 {
                        (*cursor(e)).col += 1;
                    } else {
                        (*s).index = crate::grapheme::reovim_utfc_ptr2len(
                            p,
                            (*crate::input::edit::edit_hf::mbyte()).compose,
                        );
                        if *p.add((*s).index as usize) == 0 {
                            (*cursor(e)).col += (*s).index;
                        }
                    }
                }
            }
            *super::retired::ins_at_eol() = false;
        } else {
            *super::retired::arrow_used() = false;
        }
        *(&raw mut crate::startup::globals_retired::need_start_insertmode).cast::<bool>() = false;
        *crate::input::edit::edit_hf::need_undo().cast_mut() = true;
        (*(&raw mut crate::startup::globals_retired::where_paste_started)
            .cast::<crate::value::mbyte::Position>())
        .line = 0;
        *crate::input::edit::edit_hf::cindent() = true;
        if *(&raw const crate::input::edit::retired::did_restart_edit).cast::<i32>() == 0 {
            crate::input::edit::arrow::open_fold();
        }
        (*s).index = 0;
        if *((&raw const crate::startup::globals_retired::p_smd).cast::<i32>()) != 0
            && *(&raw const crate::startup::globals_retired::msg_silent).cast::<i32>() == 0
        {
            (*s).index = crate::input::edit::controller::show_mode();
        }
        if *(&raw const crate::input::edit::retired::did_restart_edit).cast::<i32>() == 0 {
            warning(
                super::buffer(e).cast(),
                if (*s).index == 0 { 0 } else { (*s).index + 1 },
            );
        }
        crate::input::edit::controller::cursor_shape();
        crate::input::digraph::reovim_do_digraph(-1);
        let inserted = buffer::reovim_get_inserted(b);
        *(&raw mut crate::input::edit::retired::new_insert_skip).cast::<i32>() =
            inserted.size as i32;
        if !inserted.data.is_null() {
            crate::allocation::reovim_xfree(
                inserted.data.cast(),
                crate::input::edit::edit_hf::allocation(),
            );
        }
        *(&raw mut crate::startup::globals_retired::old_indent).cast::<i32>() = 0;
        loop {
            crate::input::state::reovim_state_enter(
                core::ptr::addr_of_mut!((*s).state),
                crate::input::buffer::buffer_hf::state(),
            );
            if super::escape::reovim_ins_esc(
                core::ptr::addr_of_mut!((*s).count),
                (*s).command_character,
                (*s).no_move,
                esc,
            ) {
                break;
            }
        }
        if *super::retired::ins_at_eol() {
            *(&raw mut crate::input::edit::retired::o_lnum).cast::<i32>() = (*cursor(e)).line;
        }
        crate::input::edit::redraw::clear_popup();
        update_folds();
        if !matches!((*s).command_character, 114 | 118) && (*s).character != 3 {
            super::controller::reovim_ins_apply_autocmds(LEAVE_EVENT, c);
        }
        *super::retired::did_cursorhold() = false;
        if !buffer::reovim_char_avail(b)
            && *super::buffer(e)
                .add(crate::input::edit::redraw::TICKS[0])
                .cast::<i64>()
                == *super::buffer(e)
                    .add(crate::input::edit::controller::CHANGED_TICK_OFFSET)
                    .cast::<i64>()
        {
            *super::buffer(e).add(LAST_TICK).cast::<i64>() = *super::buffer(e)
                .add(crate::input::edit::controller::CHANGED_TICK_OFFSET)
                .cast::<i64>();
        }
    }
}
