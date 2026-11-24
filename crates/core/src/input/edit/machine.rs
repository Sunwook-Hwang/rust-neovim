//! Insert state machine composes completion, literal and movement kernels.
use super::{controller::InsertState, cursor};
use crate::input::{buffer, complete, state::VimState};
/// Every former `EntryHost` field is a constant or a direct reference now; the type stays as an
/// address token because exports and other hosts still pass `&EntryHost` pointers.
pub type EntryHost = u8;
/// `kOptFdoFlagInsert`.
pub(crate) const FOLD_INSERT: u32 = 256;
/// `offsetof(win_T,w_p_crb)`.
pub(crate) const CURSORBIND_OFFSET: usize = 1136;
/// `offsetof(win_T,w_p_scb)`.
pub(crate) const SCROLLBIND_OFFSET: usize = 1096;
/// `offsetof(win_T,w_view_height)`.
pub(crate) const HEIGHT_OFFSET: usize = 500;
/// `offsetof(win_T,w_p_sms)`.
pub(crate) const SMOOTH_OFFSET: usize = 1032;
/// `offsetof(win_T,w_p_wrap)`.
pub(crate) const WRAP_OFFSET: usize = 1108;
/// `offsetof(buf_T,b_mod_set)`.
pub(crate) const MODIFIED_OFFSET: usize = 273;
/// `offsetof(buf_T,terminal)`.
pub(crate) const TERMINAL_OFFSET: usize = 12480;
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
#[inline]
pub(crate) unsafe fn close_folds() {
    unsafe { crate::fold::retired::entry_foldCheckClose() }
}
#[inline]
pub(crate) unsafe fn scrollbind(check: bool) {
    unsafe {
        crate::value::normal_mode::scrollbind::reovim_do_check_scrollbind(
            check,
            crate::host_tables::normal_mode(),
        )
    }
}
/// # Safety
/// VimState is the leading field of a live Native InsertState with valid insert services.
pub unsafe extern "C" fn reovim_insert_execute(
    state: *mut VimState,
    key: i32,
    _host: *const core::ffi::c_void,
) -> i32 {
    unsafe {
        let s = state.cast::<InsertState>();
        let t = &*(&raw const crate::input::edit::retired::reovim_insert_text_host)
            .cast::<crate::input::edit::text::InsertTextHost>();
        let c = &crate::input::edit::retired::reovim_insert_controller_host;
        let l = &crate::input::edit::retired::reovim_insert_lifecycle_host;
        let a = &crate::input::edit::retired::reovim_insert_arrow_host;
        let e = &crate::input::edit::retired::reovim_edit_host;
        let b = &*crate::input::edit::edit_hf::buffers();
        let completion = (&raw const crate::input::complete::retired::reovim_complete_host)
            .cast::<crate::input::complete::CompleteHost>();
        if *(&raw const crate::startup::globals_retired::stop_insert_mode).cast::<bool>() {
            if key != IGNORE && key != NO_OP {
                buffer::reovim_vungetc(key, b);
            }
            (*s).count = 0;
            (*s).no_move = true;
            complete::reovim_ins_compl_prep(27, completion);
            return 0;
        }
        if key == IGNORE || key == NO_OP {
            return -1;
        }
        (*s).character = key;
        if key != crate::input::edit::controller::EVENT_KEY {
            *super::retired::did_cursorhold() = true;
        }
        if complete::tail::reovim_ins_compl_active(completion)
            && (*cursor(e)).col >= complete::tail::reovim_ins_compl_col(completion)
            && complete::tail::reovim_ins_compl_has_shown_match(completion)
            && super::super::complete::reovim_pum_wanted(
                (&raw const crate::input::complete::retired::reovim_complete_host)
                    .cast::<crate::input::complete::CompleteHost>(),
            )
        {
            if ((*s).character == BACKSPACE || (*s).character == 8)
                && (*cursor(e)).col > complete::tail::reovim_ins_compl_col(completion)
            {
                (*s).character = complete::reovim_ins_compl_bs(completion);
                if (*s).character == 0 {
                    return 1;
                }
            }
            if !complete::tail::reovim_ins_compl_used_match(completion) {
                if (*s).character == 12
                    && (!complete::tail::reovim_ctrl_x_mode_line_or_eval(completion)
                        || complete::tail::reovim_ins_compl_long_shown_match(completion))
                {
                    complete::reovim_ins_compl_addfrommatch(completion);
                    return 1;
                }
                if complete::reovim_ins_compl_accept_char((*s).character, completion) {
                    let text = super::text::reovim_do_insert_char_pre((*s).character, t);
                    if !text.is_null() {
                        let mut p = text;
                        while *p != 0 {
                            complete::reovim_ins_compl_addleader(
                                crate::utf8::reovim_utf_ptr2char(p),
                                completion,
                            );
                            p = p.add(crate::grapheme::reovim_utfc_ptr2len(
                                p,
                                (*crate::input::edit::edit_hf::mbyte()).compose,
                            ) as usize);
                        }
                        crate::allocation::reovim_xfree(
                            text.cast(),
                            crate::input::edit::edit_hf::allocation(),
                        );
                    } else {
                        complete::reovim_ins_compl_addleader((*s).character, completion);
                    }
                    return 1;
                }
                if ((*s).character == 25
                    || (complete::tail::reovim_ins_compl_enter_selects(completion)
                        && ((*s).character == 13
                            || (*s).character == KEYPAD_ENTER
                            || (*s).character == 10)))
                    && super::arrow::reovim_stop_arrow(a) == 1
                {
                    complete::reovim_ins_compl_delete(false, completion);
                    if complete::tail::reovim_ins_compl_preinsert_longest(completion)
                        && !complete::tail::reovim_ins_compl_is_match_selected(completion)
                    {
                        complete::reovim_ins_compl_insert(false, true, completion);
                        complete::tail::reovim_ins_compl_init_get_longest(completion);
                        return 1;
                    } else {
                        complete::reovim_ins_compl_insert(false, false, completion);
                    }
                } else if matches!((*s).character, 0 | 9 | 10 | 32)
                    && complete::tail::reovim_ins_compl_preinsert_effect(completion)
                {
                    complete::reovim_ins_compl_delete(false, completion);
                }
            }
        }
        complete::tail::reovim_ins_compl_init_get_longest(completion);
        if complete::reovim_ins_compl_prep((*s).character, completion) {
            return 1;
        }
        if (*s).character == 28 {
            super::redraw::reovim_ins_redraw(
                false,
                (&raw const crate::input::edit::retired::reovim_insert_redraw_host),
            );
            *crate::input::buffer::buffer_hf::no_mapping() += 1;
            *crate::input::buffer::buffer_hf::allow_keys() += 1;
            (*s).character = buffer::reovim_plain_vgetc(b);
            *crate::input::buffer::buffer_hf::no_mapping() -= 1;
            *crate::input::buffer::buffer_hf::allow_keys() -= 1;
            if !matches!((*s).character, 14 | 7 | 15) {
                buffer::reovim_vungetc((*s).character, b);
                (*s).character = 28;
            } else {
                if (*s).character == 15 {
                    super::lifecycle::reovim_ins_ctrl_o(l);
                    *super::retired::ins_at_eol() = false;
                    (*s).no_move = true;
                }
                (*s).count = 0;
                return 0;
            }
        }
        if (*s).character != crate::input::edit::controller::EVENT_KEY {
            (*s).character = crate::input::digraph::reovim_do_digraph((*s).character);
        }
        if matches!((*s).character, 22 | 17)
            && complete::tail::reovim_ctrl_x_mode_cmdline(completion)
        {
            super::controller::reovim_insert_do_complete(s, c);
            super::controller::reovim_insert_handle_key_post(s, c);
            return 1;
        }
        if matches!((*s).character, 22 | 17) {
            super::text::reovim_ins_ctrl_v(t);
            (*s).character = 22;
            return 1;
        }
        if crate::input::edit::controller::indent_on()
            && complete::tail::reovim_ctrl_x_mode_none(completion)
        {
            (*s).line_white = crate::value::indent::reovim_inindent(
                0,
                (&raw const crate::value::indent::retired::reovim_indent_edit_host)
                    .cast::<crate::value::indent::IndentEditHost>(),
            );
            if crate::input::edit::controller::indent_key((*s).character, 33, (*s).line_white)
                && super::arrow::reovim_stop_arrow(a) == 1
            {
                crate::input::edit::controller::expression_indent();
                return 1;
            }
            if *crate::input::edit::edit_hf::cindent()
                && crate::input::edit::controller::indent_key((*s).character, 42, (*s).line_white)
                && super::arrow::reovim_stop_arrow(a) == 1
            {
                crate::input::edit::controller::expression_indent();
            }
        }
        if *(*crate::input::buffer::buffer_hf::current_window())
            .cast::<u8>()
            .add(crate::input::edit::ui::RIGHTLEFT)
            .cast::<i32>()
            != 0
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
                if (*s).character == left {
                    (*s).character = right;
                    break;
                }
                if (*s).character == right {
                    (*s).character = left;
                    break;
                }
            }
        }
        if super::lifecycle::reovim_ins_start_select((*s).character, l) {
            return 1;
        }
        super::dispatch::reovim_insert_handle_key(
            s,
            (&raw const crate::input::edit::retired::reovim_insert_dispatch_host)
                .cast::<crate::input::edit::dispatch::DispatchHost>(),
        )
    }
}

/// # Safety
/// VimState starts a live InsertState; Native state is re-read after viewport and autocmd services.
pub unsafe extern "C" fn reovim_insert_check(
    state: *mut VimState,
    _host: *const core::ffi::c_void,
) -> i32 {
    unsafe {
        let s = state.cast::<InsertState>();
        let t = &*(&raw const crate::input::edit::retired::reovim_insert_text_host)
            .cast::<crate::input::edit::text::InsertTextHost>();
        let c = &crate::input::edit::retired::reovim_insert_controller_host;
        let e = &crate::input::edit::retired::reovim_edit_host;
        let b = &*crate::input::edit::edit_hf::buffers();
        if *(&raw mut crate::input::edit::retired::revins_legal).cast::<i32>() == 0 {
            *(&raw const crate::input::edit::retired::revins_scol)
                .cast::<i32>()
                .cast_mut() = -1;
        } else {
            *(&raw mut crate::input::edit::retired::revins_legal).cast::<i32>() = 0;
        }
        if *super::retired::arrow_used() {
            (*s).count = 0;
        }
        if *(&raw mut crate::input::edit::retired::update_Insstart_orig).cast::<bool>() {
            *(&raw const crate::startup::globals_retired::Insstart_orig)
                .cast::<crate::value::mbyte::Position>()
                .cast_mut() = *((&raw mut crate::startup::globals_retired::Insstart)
                .cast::<crate::value::mbyte::Position>());
        }
        if !(*super::buffer(e)
            .add(TERMINAL_OFFSET)
            .cast::<*mut core::ffi::c_void>())
        .is_null()
            && !*(&raw const crate::startup::globals_retired::stop_insert_mode).cast::<bool>()
        {
            *(&raw const crate::startup::globals_retired::stop_insert_mode)
                .cast::<bool>()
                .cast_mut() = true;
            *(&raw mut crate::startup::globals_retired::restart_edit).cast::<i32>() = 73;
            buffer::reovim_stuffcharReadbuff(NO_OP, b);
        }
        if *(&raw const crate::startup::globals_retired::stop_insert_mode).cast::<bool>()
            && !complete::tail::reovim_ins_compl_active(
                (&raw const crate::input::complete::retired::reovim_complete_host)
                    .cast::<crate::input::complete::CompleteHost>(),
            )
        {
            (*s).count = 0;
            return 0;
        }
        if !*super::retired::arrow_used() {
            *(*crate::input::buffer::buffer_hf::current_window())
                .cast::<u8>()
                .add(crate::input::edit::movement::SET_WANT_OFFSET)
                .cast::<bool>() = true;
        }
        if buffer::reovim_stuff_empty(b) {
            *(&raw mut crate::startup::globals_retired::did_check_timestamps).cast::<bool>() =
                false;
            if *(&raw const crate::startup::globals_retired::need_check_timestamps).cast::<bool>() {
                crate::input::edit::retired::reovim_insert_timestamps(0);
            }
        }
        *(&raw mut crate::startup::globals_retired::msg_scroll).cast::<i32>() = 0;
        if *(&raw const crate::startup::globals_retired::fdo_flags).cast::<u32>() & FOLD_INSERT != 0
        {
            crate::input::edit::arrow::open_fold();
        }
        if !buffer::reovim_char_avail(b) {
            close_folds();
        }
        if crate::storage::buffer::reovim_buffer_type(
            super::buffer(e).cast(),
            4,
            (*((&raw const crate::storage::change::retired::reovim_storage_change_host)
                .cast::<crate::storage::change::ChangeHost>()))
            .buffer(),
        ) {
            super::text::reovim_init_prompt((*s).pending_command, t);
            (*s).pending_command = 0;
        }
        if *super::buffer(e).add(MODIFIED_OFFSET).cast::<bool>()
            && *(*crate::input::buffer::buffer_hf::current_window())
                .cast::<u8>()
                .add(WRAP_OFFSET)
                .cast::<i32>()
                != 0
            && *(*crate::input::buffer::buffer_hf::current_window())
                .cast::<u8>()
                .add(SMOOTH_OFFSET)
                .cast::<i32>()
                == 0
            && !(*s).did_backspace
            && *(*crate::input::buffer::buffer_hf::current_window())
                .cast::<u8>()
                .add(crate::input::edit::movement::TOP_LINE_OFFSET)
                .cast::<i32>()
                == (*s).old_top_line
            && *(*crate::input::buffer::buffer_hf::current_window())
                .cast::<u8>()
                .add(crate::input::edit::movement::TOP_FILL_OFFSET)
                .cast::<i32>()
                == (*s).old_top_fill
            && (*s).count <= 1
        {
            (*s).minimum_column = *(*crate::input::buffer::buffer_hf::current_window())
                .cast::<u8>()
                .add(crate::input::edit::ui::COLUMN)
                .cast::<i32>();
            validate_column(*crate::input::buffer::buffer_hf::current_window());
            let indent = &*((&raw const crate::value::indent::retired::reovim_indent_edit_host)
                .cast::<crate::value::indent::IndentEditHost>());
            let column = super::ui::reovim_get_nolist_virtcol(
                (&raw const crate::input::edit::retired::reovim_insert_ui_host)
                    .cast::<crate::input::edit::ui::InsertUiHost>(),
            );
            let tab = crate::regex::reovim_tabstop_at(
                column,
                *super::buffer(e)
                    .add(crate::value::indent::retired::B_P_TS)
                    .cast::<i64>(),
                *super::buffer(e)
                    .add(crate::value::indent::retired::B_P_VTS_ARRAY)
                    .cast::<*mut i32>(),
                false,
                indent.tabstops,
            );
            if *(*crate::input::buffer::buffer_hf::current_window())
                .cast::<u8>()
                .add(crate::input::edit::ui::COLUMN)
                .cast::<i32>()
                < (*s).minimum_column - tab
                && i64::from(
                    *(*crate::input::buffer::buffer_hf::current_window())
                        .cast::<u8>()
                        .add(crate::input::edit::ui::ROW)
                        .cast::<i32>(),
                ) == i64::from(
                    *(*crate::input::buffer::buffer_hf::current_window())
                        .cast::<u8>()
                        .add(HEIGHT_OFFSET)
                        .cast::<i32>()
                        - 1,
                ) - crate::options::reovim_get_scrolloff_value(
                    *crate::input::buffer::buffer_hf::current_window(),
                    (*((&raw const crate::storage::change::retired::reovim_storage_change_host)
                        .cast::<crate::storage::change::ChangeHost>()))
                    .options(),
                )
                && ((*super::cursor(e)).line
                    != *(*crate::input::buffer::buffer_hf::current_window())
                        .cast::<u8>()
                        .add(crate::input::edit::movement::TOP_LINE_OFFSET)
                        .cast::<i32>()
                    || *(*crate::input::buffer::buffer_hf::current_window())
                        .cast::<u8>()
                        .add(crate::input::edit::movement::TOP_FILL_OFFSET)
                        .cast::<i32>()
                        > 0)
            {
                if *(*crate::input::buffer::buffer_hf::current_window())
                    .cast::<u8>()
                    .add(crate::input::edit::movement::TOP_FILL_OFFSET)
                    .cast::<i32>()
                    > 0
                {
                    *(*crate::input::buffer::buffer_hf::current_window())
                        .cast::<u8>()
                        .add(crate::input::edit::movement::TOP_FILL_OFFSET)
                        .cast::<i32>() -= 1;
                } else if super::motion::fold(
                    *crate::input::buffer::buffer_hf::current_window(),
                    *(*crate::input::buffer::buffer_hf::current_window())
                        .cast::<u8>()
                        .add(crate::input::edit::movement::TOP_LINE_OFFSET)
                        .cast::<i32>(),
                    core::ptr::null_mut(),
                    core::ptr::addr_of_mut!((*s).old_top_line),
                ) {
                    set_top(
                        *crate::input::buffer::buffer_hf::current_window(),
                        (*s).old_top_line + 1,
                    );
                } else {
                    set_top(
                        *crate::input::buffer::buffer_hf::current_window(),
                        *(*crate::input::buffer::buffer_hf::current_window())
                            .cast::<u8>()
                            .add(crate::input::edit::movement::TOP_LINE_OFFSET)
                            .cast::<i32>()
                            + 1,
                    );
                }
            }
        }
        if (*s).count <= 1 {
            crate::input::edit::ui::update_top(*crate::input::buffer::buffer_hf::current_window());
        }
        (*s).did_backspace = false;
        if (*s).count <= 1 {
            crate::input::edit::ui::validate_cursor(
                *crate::input::buffer::buffer_hf::current_window(),
            );
        }
        super::redraw::reovim_ins_redraw(
            true,
            (&raw const crate::input::edit::retired::reovim_insert_redraw_host),
        );
        if *(*crate::input::buffer::buffer_hf::current_window())
            .cast::<u8>()
            .add(SCROLLBIND_OFFSET)
            .cast::<i32>()
            != 0
        {
            scrollbind(true);
        }
        if *(*crate::input::buffer::buffer_hf::current_window())
            .cast::<u8>()
            .add(CURSORBIND_OFFSET)
            .cast::<i32>()
            != 0
        {
            cursorbind();
        }
        if (*s).count <= 1 {
            crate::input::edit::redraw::cursor_want();
        }
        (*s).old_top_line = *(*crate::input::buffer::buffer_hf::current_window())
            .cast::<u8>()
            .add(crate::input::edit::movement::TOP_LINE_OFFSET)
            .cast::<i32>();
        (*s).old_top_fill = *(*crate::input::buffer::buffer_hf::current_window())
            .cast::<u8>()
            .add(crate::input::edit::movement::TOP_FILL_OFFSET)
            .cast::<i32>();
        if (*s).character != crate::input::edit::controller::EVENT_KEY {
            (*s).last_character = (*s).character;
        }
        *(&raw mut crate::input::edit::retired::dont_sync_undo).cast::<i32>() =
            if *(&raw mut crate::input::edit::retired::dont_sync_undo).cast::<i32>() == -1 {
                1
            } else {
                0
            };
        if (*s).just_started {
            (*s).just_started = false;
            if complete::reovim_ins_compl_has_autocomplete(
                (&raw const crate::input::complete::retired::reovim_complete_host)
                    .cast::<crate::input::complete::CompleteHost>(),
            ) && !buffer::reovim_char_avail(b)
                && (*super::cursor(e)).col > 0
            {
                (*s).character = crate::cursor::reovim_char_before_cursor(
                    (*((&raw const crate::value::indent::retired::reovim_indent_edit_host)
                        .cast::<crate::value::indent::IndentEditHost>()))
                    .cursor,
                );
                if crate::unicode::reovim_isprint(
                    (*s).character,
                    (*((&raw const crate::value::expression::text::retired::reovim_text_host)
                        .cast::<crate::value::expression::text::TextHost>()))
                    .chartab,
                ) {
                    complete::tail::reovim_ins_compl_enable_autocomplete(
                        (&raw const crate::input::complete::retired::reovim_complete_host)
                            .cast::<crate::input::complete::CompleteHost>(),
                    );
                    complete::tail::reovim_ins_compl_init_get_longest(
                        (&raw const crate::input::complete::retired::reovim_complete_host)
                            .cast::<crate::input::complete::CompleteHost>(),
                    );
                    super::controller::reovim_insert_do_complete(s, c);
                    super::controller::reovim_insert_handle_key_post(s, c);
                    return 1;
                }
            }
        }
        1
    }
}
#[inline]
pub(crate) unsafe fn terminal_enter() -> bool {
    unsafe { crate::terminal::reovim_terminal_enter() }
}
#[inline]
unsafe fn expression_locked() -> bool {
    unsafe { crate::command::lifecycle::reovim_cmd_expression_locked(super::retired::quit_host()) }
}
#[inline]
unsafe fn error(which: i32) {
    unsafe {
        (*crate::input::edit::edit_hf::buffers()).error(
            ([
                (&raw const crate::startup::globals_retired::e_sandbox).cast::<u8>(),
                (&raw const crate::startup::globals_retired::e_textlock).cast::<u8>(),
            ])[usize::from(which != 0)],
        );
    }
}

#[repr(C)]
struct Session {
    state: InsertState,
}
unsafe extern "C" fn check(state: *mut VimState) -> i32 {
    unsafe { reovim_insert_check(state, core::ptr::null()) }
}
unsafe extern "C" fn execute(state: *mut VimState, key: i32) -> i32 {
    unsafe { reovim_insert_execute(state, key, core::ptr::null()) }
}
/// # Safety
/// Native insert/terminal callbacks obey ownership and do not retain the stack session.
pub unsafe extern "C" fn reovim_edit(
    command: i32,
    start_line: bool,
    count: i32,
    _host: *const EntryHost,
) -> bool {
    unsafe {
        let e = &crate::input::edit::retired::reovim_edit_host;
        if !(*super::buffer(e)
            .add(TERMINAL_OFFSET)
            .cast::<*mut core::ffi::c_void>())
        .is_null()
        {
            if *(&raw const crate::startup::globals_retired::ex_normal_busy).cast::<i32>() != 0 {
                *(&raw mut crate::startup::globals_retired::restart_edit).cast::<i32>() = 105;
                *super::retired::force_restart_edit() = true;
                return false;
            }
            return terminal_enter();
        }
        if *((&raw const crate::startup::globals_retired::sandbox).cast::<i32>()) != 0 {
            error(0);
            return false;
        }
        if *(&raw mut crate::startup::globals_retired::textlock).cast::<i32>() != 0
            || complete::tail::reovim_ins_compl_active(
                (&raw const crate::input::complete::retired::reovim_complete_host)
                    .cast::<crate::input::complete::CompleteHost>(),
            )
            || *(&raw mut crate::input::edit::retired::compl_busy).cast::<bool>()
            || (*(&raw const crate::input::complete::retired::reovim_complete_host)
                .cast::<crate::input::complete::CompleteHost>())
            .popup_visible()
            || expression_locked()
        {
            error(1);
            return false;
        }
        let mut session = Session {
            state: InsertState {
                state: VimState {
                    check: Some(check),
                    execute,
                },
                command: core::ptr::null_mut(),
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
            },
        };
        super::start::reovim_insert_enter(
            core::ptr::addr_of_mut!(session.state),
            core::ptr::null(),
        );
        session.state.character == 15
    }
}

#[inline]
pub(crate) unsafe fn validate_column(a0: *mut core::ffi::c_void) {
    unsafe {
        let e = &crate::input::edit::retired::reovim_edit_host;
        let v = super::viewport(e);
        crate::cursor::viewport::reovim_validate_cursor_col(a0, v)
    }
}
#[inline]
pub(crate) unsafe fn set_top(a0: *mut core::ffi::c_void, a1: i32) {
    unsafe {
        let e = &crate::input::edit::retired::reovim_edit_host;
        let v = super::viewport(e);
        crate::cursor::viewport::reovim_set_topline(a0, a1, v)
    }
}
#[inline]
pub(crate) unsafe fn cursorbind() {
    unsafe {
        let e = &crate::input::edit::retired::reovim_edit_host;
        let v = super::viewport(e);
        crate::cursor::viewport::scroll::reovim_do_check_cursorbind((*v).scroll)
    }
}
