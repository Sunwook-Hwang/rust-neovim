//! Insert state machine composes completion, literal and movement kernels.
use super::{controller::InsertState, current_buffer_has_type, cursor};
use crate::input::{buffer, complete, state::InputMode};
use reovim_base::{
    own_work::Script,
    typed_refs::{BufferTypeKind, buf, win},
};
/// Every former `EntryHost` field is a constant or a direct reference now; the type stays as an
/// address token because exports and other hosts still pass `&EntryHost` pointers.
/// `kOptFdoFlagInsert`.
pub(crate) const FOLD_INSERT: u32 = 256;
/// `K_C_RIGHT`.
pub(crate) const CONTROL_RIGHT: i32 = -22269;
/// `K_C_LEFT`.
pub(crate) const CONTROL_LEFT: i32 = -22013;
/// `K_KENTER`.
pub(crate) const KEYPAD_ENTER: i32 = -16715;
/// `K_BS`.
pub(crate) const BACKSPACE: i32 = -25195;
/// `K_NOP`.
pub(crate) const NO_OP: i32 = -25085;
/// `K_IGNORE`.
pub(crate) const IGNORE: i32 = -13821;
pub(crate) use crate::fold::retired::entry_foldCheckClose as close_folds;
pub(crate) use crate::value::normal_mode::scrollbind::reovim_do_check_scrollbind as scrollbind;
/// Whether `key` makes no event for the event loop, unless it runs a script. The other keys, and a completion, which can
/// read files, are taken for work of any kind.
fn only_changes_text(key: i32) -> bool {
    (matches!(key, 9 | 13 | 27 | BACKSPACE) || (key >= 32 && key != 127))
        && !complete::tail::reovim_ins_compl_active()
        && !complete::reovim_ins_compl_has_autocomplete()
}

impl InputMode for InsertState {
    fn check(&mut self) -> i32 {
        super::with_edit_state(|st| st.revins.check_legal());
        if reovim_base::editor_globals::arrow_used() {
            self.count = 0;
        }
        if super::with_edit_state(|st| st.update_insstart_orig) {
            reovim_base::editor_globals::INSSTART_ORIG
                .set(reovim_base::editor_globals::INSSTART.get());
        }
        if !(crate::cursor::curbuf().read(buf::TERMINAL)).is_null()
            && !reovim_base::editor_globals::stop_insert_mode()
        {
            reovim_base::editor_globals::set_stop_insert_mode(true);
            reovim_base::editor_globals::set_restart_edit(73);
            buffer::reovim_stuff_char(NO_OP);
        }
        if reovim_base::editor_globals::stop_insert_mode()
            && !complete::tail::reovim_ins_compl_active()
        {
            self.count = 0;
            return 0;
        }
        if !reovim_base::editor_globals::arrow_used() {
            crate::cursor::win_write(crate::cursor::curwin(), win::SET_CURSWANT, 1);
        }
        if buffer::reovim_stuff_empty() {
            reovim_base::editor_globals::set_did_check_timestamps(false);
            if reovim_base::editor_globals::need_check_timestamps() {
                crate::input::edit::retired::reovim_insert_timestamps(0);
            }
        }
        reovim_base::editor_globals::set_msg_scroll(0);
        if reovim_base::editor_globals::FDO_FLAGS.get() & FOLD_INSERT != 0 {
            crate::input::edit::arrow::open_fold();
        }
        if !buffer::reovim_char_avail() {
            close_folds();
        }
        if current_buffer_has_type(BufferTypeKind::Prompt) {
            super::text::reovim_init_prompt(self.pending_command);
            self.pending_command = 0;
        }
        if crate::cursor::curbuf().read(buf::MOD_SET)
            && crate::cursor::curwin().read(win::WRAP) != 0
            && crate::cursor::curwin().read(win::SMOOTHSCROLL) == 0
            && !self.did_backspace
            && crate::cursor::curwin().read(win::TOPLINE) == self.old_top_line
            && crate::cursor::curwin().read(win::TOPFILL) == self.old_top_fill
            && self.count <= 1
        {
            self.minimum_column = crate::cursor::win_read(
                crate::cursor::curwin(),
                reovim_state::typed_refs::win::WCOL,
            );
            validate_column(crate::cursor::curwin());
            let column = super::ui::reovim_get_nolist_virtcol();
            let buffer = crate::cursor::curbuf();
            let tab = crate::regex::tabstop_at(
                column,
                buffer.read(buf::TABSTOP_VALUE),
                &buffer.tabstops(),
                false,
            );
            if crate::cursor::win_read(crate::cursor::curwin(), reovim_state::typed_refs::win::WCOL)
                < self.minimum_column - tab
                && i64::from(crate::cursor::win_read(
                    crate::cursor::curwin(),
                    reovim_state::typed_refs::win::WROW,
                )) == i64::from(crate::cursor::curwin().read(win::VIEW_HEIGHT) - 1)
                    - crate::cursor::curwin().scrolloff()
                && (cursor().line != crate::cursor::curwin().read(win::TOPLINE)
                    || crate::cursor::curwin().read(win::TOPFILL) > 0)
            {
                if crate::cursor::curwin().read(win::TOPFILL) > 0 {
                    crate::cursor::win_write(
                        crate::cursor::curwin(),
                        win::TOPFILL,
                        crate::cursor::curwin().read(win::TOPFILL) - 1,
                    );
                } else if let Some((_, last)) = crate::fold::closed_fold(
                    reovim_base::window_cursor::current(),
                    reovim_base::window_cursor::current()
                        .read(reovim_state::typed_refs::win::TOPLINE),
                ) {
                    self.old_top_line = last;
                    set_top(crate::cursor::curwin(), self.old_top_line + 1);
                } else {
                    let window = crate::cursor::curwin();
                    set_top(
                        window,
                        window.read(reovim_state::typed_refs::win::TOPLINE) + 1,
                    );
                }
            }
        }
        if self.count <= 1 {
            crate::cursor::viewport::scroll::update_topline(crate::cursor::curwin());
        }
        self.did_backspace = false;
        if self.count <= 1 {
            crate::cursor::viewport::validate_cursor_win(crate::cursor::curwin());
        }
        super::redraw::reovim_ins_redraw(true);
        if crate::cursor::curwin().read(win::SCROLLBIND) != 0 {
            scrollbind(true);
        }
        if crate::cursor::curwin().read(win::CURSORBIND) != 0 {
            cursorbind();
        }
        if self.count <= 1 {
            crate::input::edit::redraw::cursor_want();
        }
        self.old_top_line = crate::cursor::curwin().read(win::TOPLINE);
        self.old_top_fill = crate::cursor::curwin().read(win::TOPFILL);
        if self.character != crate::input::edit::controller::EVENT_KEY {
            self.last_character = self.character;
        }
        super::with_edit_state(|st| st.undo_sync.advance());
        if self.just_started {
            self.just_started = false;
            if complete::reovim_ins_compl_has_autocomplete()
                && !buffer::reovim_char_avail()
                && cursor().col > 0
            {
                self.character = crate::cursor::reovim_char_before_cursor();
                if crate::unicode::CHARTAB.is_printable(self.character) {
                    complete::tail::reovim_ins_compl_enable_autocomplete();
                    complete::tail::reovim_ins_compl_init_get_longest();
                    super::controller::reovim_insert_do_complete(self);
                    super::controller::reovim_insert_handle_key_post(self);
                    return 1;
                }
            }
        }
        1
    }

    fn execute(&mut self, key: i32) -> i32 {
        let _script = (!only_changes_text(key)).then(Script::runs);
        if reovim_base::editor_globals::stop_insert_mode() {
            if key != IGNORE && key != NO_OP {
                buffer::reovim_vungetc(key);
            }
            self.count = 0;
            self.no_move = true;
            complete::reovim_ins_compl_prep(27);
            return 0;
        }
        if key == IGNORE || key == NO_OP {
            return -1;
        }
        self.character = key;
        if key != crate::input::edit::controller::EVENT_KEY {
            reovim_base::editor_globals::set_did_cursorhold(true);
        }
        if complete::tail::reovim_ins_compl_active()
            && cursor().col >= complete::tail::reovim_ins_compl_col()
            && complete::tail::reovim_ins_compl_has_shown_match()
            && super::super::complete::reovim_pum_wanted()
        {
            if (self.character == BACKSPACE || self.character == 8)
                && cursor().col > complete::tail::reovim_ins_compl_col()
            {
                self.character = complete::reovim_ins_compl_bs();
                if self.character == 0 {
                    return 1;
                }
            }
            if !complete::tail::reovim_ins_compl_used_match() {
                if self.character == 12
                    && (!complete::tail::reovim_ctrl_x_mode_line_or_eval()
                        || complete::tail::reovim_ins_compl_long_shown_match())
                {
                    complete::reovim_ins_compl_addfrommatch();
                    return 1;
                }
                if complete::reovim_ins_compl_accept_char(self.character) {
                    let text = super::text::reovim_do_insert_char_pre(self.character);
                    if let Some(text) = text {
                        for character in reovim_base::typed_text::base_characters(
                            &text,
                            crate::value::mbyte::arabic_shaping(),
                        ) {
                            complete::reovim_ins_compl_addleader(character);
                        }
                    } else {
                        complete::reovim_ins_compl_addleader(self.character);
                    }
                    return 1;
                }
                if (self.character == 25
                    || (complete::tail::reovim_ins_compl_enter_selects()
                        && (self.character == 13
                            || self.character == KEYPAD_ENTER
                            || self.character == 10)))
                    && super::arrow::reovim_stop_arrow()
                {
                    complete::reovim_ins_compl_delete(false);
                    if complete::tail::reovim_ins_compl_preinsert_longest()
                        && !complete::tail::reovim_ins_compl_is_match_selected()
                    {
                        complete::reovim_ins_compl_insert(false, true);
                        complete::tail::reovim_ins_compl_init_get_longest();
                        return 1;
                    } else {
                        complete::reovim_ins_compl_insert(false, false);
                    }
                } else if matches!(self.character, 0 | 9 | 10 | 32)
                    && complete::tail::reovim_ins_compl_preinsert_effect()
                {
                    complete::reovim_ins_compl_delete(false);
                }
            }
        }
        complete::tail::reovim_ins_compl_init_get_longest();
        if complete::reovim_ins_compl_prep(self.character) {
            return 1;
        }
        if self.character == 28 {
            super::redraw::reovim_ins_redraw(false);
            let keys_as_typed = reovim_base::live_state::UnmappedKeys::enter();
            self.character = buffer::reovim_plain_vgetc();
            drop(keys_as_typed);
            if !matches!(self.character, 14 | 7 | 15) {
                buffer::reovim_vungetc(self.character);
                self.character = 28;
            } else {
                if self.character == 15 {
                    super::lifecycle::reovim_ins_ctrl_o();
                    reovim_base::editor_globals::set_ins_at_eol(false);
                    self.no_move = true;
                }
                self.count = 0;
                return 0;
            }
        }
        if self.character != crate::input::edit::controller::EVENT_KEY {
            self.character = crate::input::digraph::reovim_do_digraph(self.character);
        }
        if matches!(self.character, 22 | 17) && complete::tail::reovim_ctrl_x_mode_cmdline() {
            super::controller::reovim_insert_do_complete(self);
            super::controller::reovim_insert_handle_key_post(self);
            return 1;
        }
        if matches!(self.character, 22 | 17) {
            super::text::reovim_ins_ctrl_v();
            self.character = 22;
            return 1;
        }
        if crate::input::edit::controller::indent_on() && complete::tail::reovim_ctrl_x_mode_none()
        {
            self.line_white = crate::value::indent::reovim_inindent(0);
            if crate::input::edit::controller::indent_key(self.character, 33, self.line_white)
                && super::arrow::reovim_stop_arrow()
            {
                crate::input::edit::controller::expression_indent();
                return 1;
            }
            if super::with_edit_state(|st| st.can_cindent)
                && crate::input::edit::controller::indent_key(self.character, 42, self.line_white)
                && super::arrow::reovim_stop_arrow()
            {
                crate::input::edit::controller::expression_indent();
            }
        }
        if crate::cursor::win_read(
            crate::cursor::curwin(),
            reovim_state::typed_refs::win::RIGHTLEFT,
        ) != 0
        {
            let pairs = [
                (
                    crate::input::edit::movement::LEFT_KEY,
                    crate::input::edit::movement::RIGHT_KEY,
                ),
                (
                    crate::input::edit::lifecycle::SELECTION_KEYS[6],
                    crate::input::edit::lifecycle::SELECTION_KEYS[7],
                ),
                (CONTROL_LEFT, CONTROL_RIGHT),
            ];
            for (left, right) in pairs {
                if self.character == left {
                    self.character = right;
                    break;
                }
                if self.character == right {
                    self.character = left;
                    break;
                }
            }
        }
        if super::lifecycle::reovim_ins_start_select(self.character) {
            return 1;
        }
        super::dispatch::reovim_insert_handle_key(self)
    }
}
use crate::command::lifecycle::reovim_cmd_expression_locked as expression_locked;
pub(crate) use crate::upcalls_l6_grid::reovim_upcall_l6g_terminal_enter as terminal_enter;
#[inline]
fn error(which: i32) {
    let messages = [
        reovim_base::errors::E_SANDBOX,
        reovim_base::errors::E_TEXTLOCK,
    ];
    crate::input::buffer::host::error(messages[usize::from(which != 0)]);
}

/// Enter Insert/Replace mode for `command` with repeat `count`.
pub fn reovim_edit(command: i32, start_line: bool, count: i32) -> bool {
    if !crate::cursor::curbuf().read(buf::TERMINAL).is_null() {
        if reovim_base::editor_globals::ex_normal_busy() != 0 {
            reovim_base::editor_globals::set_restart_edit(105);
            reovim_base::editor_globals::set_force_restart_edit(1);
            return false;
        }
        return terminal_enter();
    }
    if reovim_base::editor_globals::sandbox() != 0 {
        error(0);
        return false;
    }
    if reovim_base::live_state::textlock() != 0
        || complete::tail::reovim_ins_compl_active()
        || super::with_edit_state(|st| st.compl_busy)
        || crate::input::complete::host::popup_visible()
        || expression_locked()
    {
        error(1);
        return false;
    }
    let mut state = InsertState {
        minimum_column: 0,
        command_character: command,
        pending_command: 0,
        just_started: false,
        start_line: i32::from(start_line),
        count,
        character: 0,
        last_character: 0,
        index: 0,
        did_backspace: false,
        line_white: false,
        old_top_line: 0,
        old_top_fill: 0,
        inserted_space: 0,
        replace_state: 0,
        restarted_edit: 0,
        no_move: false,
    };
    super::start::reovim_insert_enter(&mut state);
    state.character == 15
}

pub(crate) use crate::cursor::viewport::scroll::reovim_do_check_cursorbind as cursorbind;
pub(crate) use crate::cursor::viewport::set_topline as set_top;
pub(crate) use crate::cursor::viewport::validate_cursor_col as validate_column;
