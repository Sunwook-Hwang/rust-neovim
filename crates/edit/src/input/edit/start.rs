//! Insert lifecycle enters the Rust state engine and retains reentry/redo ordering.
use super::{controller::InsertState, cursor};
use crate::input::{buffer, complete};
use crate::value::expression::evaluator::vars::{
    StringVariable, set_string_variable, string_variable,
};
use core::ffi::c_void;
use reovim_base::window_cursor::{set_cursor, update_cursor};
/// `EVENT_INSERTLEAVE`.
pub(crate) const LEAVE_EVENT: i32 = 74;
/// `EVENT_INSERTENTER`.
pub(crate) const ENTER_EVENT: i32 = 73;
/// `offsetof(buf_T,b_last_changedtick)`.
pub(crate) const LAST_TICK: usize = 248;
pub(crate) use crate::fold::reovim_fold_update_after_insert as update_folds;
use crate::storage::change::notify::reovim_change_warning as warning;

pub(crate) use crate::message::reovim_msg_check_for_delay as delay;
pub(crate) use crate::upcalls_l4_display::reovim_upcall_l4d_hg_changed as highlight;

/// Enter the Insert-mode state loop for `state`.
pub fn reovim_insert_enter(state: &mut InsertState) {
    // SAFETY: Single-threaded editor runtime; `state` and current buffer/window are live.
    unsafe {
        let s: *mut InsertState = core::ptr::from_mut(state);

        (*s).did_backspace = true;
        (*s).old_top_fill = -1;
        (*s).replace_state = 0x110;
        (*s).pending_command = (*s).command_character;
        (*s).just_started = true;
        let restart = reovim_base::editor_globals::restart_edit();
        super::with_edit_state(|st| st.did_restart_edit = restart);
        delay(true);
        super::with_edit_state(|st| st.update_insstart_orig = true);
        complete::reovim_ins_compl_clear();
        if !matches!((*s).command_character, 114 | 118) {
            let saved = cursor();
            let name = match (*s).command_character {
                82 => b"r",
                86 => b"v",
                _ => b"i",
            };
            set_string_variable(StringVariable::InsertMode, Some(name));
            set_string_variable(StringVariable::Char, None);
            super::controller::reovim_ins_apply_autocmds(ENTER_EVENT);
            if reovim_base::editor_globals::need_highlight_changed() {
                highlight();
            }
            let current = cursor();
            if (current.line != saved.line
                || current.col != saved.col
                || current.extra != saved.extra)
                && string_variable(StringVariable::Char).is_empty()
                && saved.line
                    <= *super::buffer()
                        .add(crate::input::edit::arrow::LINE_COUNT_OFFSET)
                        .cast::<i32>()
            {
                let saved_mode = reovim_base::live_state::mode_state();
                set_cursor(saved);
                reovim_base::live_state::replace_mode_state(16);
                crate::input::edit::lifecycle::check_column(crate::cursor::curwin());
                reovim_base::live_state::replace_mode_state(saved_mode);
            }
        }
        if reovim_base::editor_globals::WHERE_PASTE_STARTED.get().line != 0 {
            reovim_base::editor_globals::INSSTART
                .set(reovim_base::editor_globals::WHERE_PASTE_STARTED.get());
        } else {
            reovim_base::editor_globals::INSSTART.set(cursor());
            if (*s).start_line != 0 {
                reovim_base::editor_globals::INSSTART.update(|p| p.col = 0);
            }
        }
        let line_width =
            crate::input::edit::retired::reovim_insert_line_width(super::arrow::current_line());
        super::with_edit_state(|st| {
            st.insstart_textlen = line_width;
            st.insstart_blank_vcol = crate::input::edit::movement::MAX_COLUMN;
        });
        if !reovim_base::editor_globals::did_ai() {
            reovim_base::editor_globals::set_ai_col(0);
        }
        if (*s).command_character != 0 && reovim_base::editor_globals::restart_edit() == 0 {
            buffer::reovim_reset_redobuff();
            buffer::reovim_append_number_to_redobuff((*s).count);
            if matches!((*s).command_character, 86 | 118) {
                buffer::reovim_append_char_to_redobuff(103);
                buffer::reovim_append_char_to_redobuff(if (*s).command_character == 118 {
                    114
                } else {
                    82
                });
            } else {
                buffer::reovim_append_char_to_redobuff((*s).command_character);
                if (*s).command_character == 103 {
                    buffer::reovim_append_char_to_redobuff(73);
                } else if (*s).command_character == 114 {
                    (*s).count = 1;
                }
            }
        }
        if (*s).command_character == 82 {
            reovim_base::live_state::replace_mode_state(0x110);
        } else if matches!((*s).command_character, 86 | 118) {
            reovim_base::live_state::replace_mode_state(0x310);
            (*s).replace_state = 0x310;
            reovim_base::editor_globals::set_orig_line_count(
                *super::buffer()
                    .add(crate::input::edit::arrow::LINE_COUNT_OFFSET)
                    .cast::<i32>(),
            );
            reovim_base::editor_globals::set_vr_lines_changed(1);
        } else {
            reovim_base::live_state::replace_mode_state(16);
        }
        super::super::state::reovim_may_trigger_modechanged();
        reovim_base::editor_globals::set_stop_insert_mode(false);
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
            reovim_base::live_state::replace_mode_state(reovim_base::live_state::mode_state() | 32);
        }
        crate::input::edit::escape::mouse();
        crate::input::edit::text::clear_show();
        let revins_on =
            reovim_base::live_state::mode_state() == 16 && reovim_base::option_values::REVINS.get();
        super::with_edit_state(|st| st.revins.reset_for_insert(revins_on));
        if revins_on {
            super::ui::reovim_undisplay_dollar();
        }
        if reovim_base::editor_globals::restart_edit() != 0 && buffer::reovim_stuff_empty() {
            reovim_base::editor_globals::set_arrow_used(
                reovim_base::editor_globals::WHERE_PASTE_STARTED.get().line == 0,
            );
            reovim_base::editor_globals::set_restart_edit(0);
            crate::cursor::viewport::validate_vcol(crate::cursor::curwin());
            crate::input::edit::redraw::cursor_want();
            if (reovim_base::editor_globals::ins_at_eol()
                && cursor().line == super::with_edit_state(|st| st.o_lnum))
                || *(*crate::input::buffer::buffer_hf::current_window())
                    .cast::<u8>()
                    .add(crate::input::edit::movement::WANT_OFFSET)
                    .cast::<i32>()
                    > crate::cursor::win_read(
                        crate::cursor::curwin(),
                        reovim_state::typed_refs::win::VIRTUAL_COLUMN,
                    )
            {
                let p = super::arrow::current_line().add(cursor().col as usize);
                if *p != 0 {
                    if *p.add(1) == 0 {
                        update_cursor(|pos| pos.col += 1);
                    } else {
                        (*s).index = crate::grapheme::reovim_utfc_ptr2len(p);
                        if *p.add((*s).index as usize) == 0 {
                            update_cursor(|pos| pos.col += (*s).index);
                        }
                    }
                }
            }
            reovim_base::editor_globals::set_ins_at_eol(false);
        } else {
            reovim_base::editor_globals::set_arrow_used(false);
        }
        super::with_edit_state(|st| {
            st.ins_need_undo = true;
            st.can_cindent = true;
        });
        reovim_base::editor_globals::WHERE_PASTE_STARTED.update(|p| p.line = 0);
        if super::with_edit_state(|st| st.did_restart_edit) == 0 {
            crate::input::edit::arrow::open_fold();
        }
        (*s).index = 0;
        if reovim_base::option_values::SHOWMODE.get()
            && reovim_base::editor_globals::msg_silent() == 0
        {
            (*s).index = crate::input::edit::controller::show_mode();
        }
        if super::with_edit_state(|st| st.did_restart_edit) == 0 {
            warning(
                super::buffer().cast(),
                if (*s).index == 0 { 0 } else { (*s).index + 1 },
            );
        }
        crate::input::edit::controller::cursor_shape();
        crate::input::digraph::reovim_do_digraph(-1);
        let skip = buffer::inserted_text().map_or(0, |text| text.len() as i32);
        super::with_edit_state(|st| st.new_insert_skip = skip);
        reovim_base::editor_globals::set_old_indent(0);
        let _keys = reovim_base::own_work::Keys::are_read();
        loop {
            crate::input::state::reovim_state_enter(&mut (*s).state);
            if super::escape::reovim_ins_esc(&mut (*s).count, (*s).command_character, (*s).no_move)
            {
                break;
            }
        }
        if reovim_base::editor_globals::ins_at_eol() {
            let line = cursor().line;
            super::with_edit_state(|st| st.o_lnum = line);
        }
        crate::input::edit::redraw::clear_popup();
        update_folds();
        if !matches!((*s).command_character, 114 | 118) && (*s).character != 3 {
            super::controller::reovim_ins_apply_autocmds(LEAVE_EVENT);
        }
        reovim_base::editor_globals::set_did_cursorhold(false);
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
