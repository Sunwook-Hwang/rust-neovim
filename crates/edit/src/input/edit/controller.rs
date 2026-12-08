//! Insert controller state dispatches completion and indent decisions directly in Rust.
use crate::input::{complete, state::VimState};
use core::ffi::c_void;
/// Every former `ControllerHost` field is a constant or a direct reference now; the type stays as an
/// address token because exports and other hosts still pass `&ControllerHost` pointers.
#[repr(C)]
pub struct InsertState {
    pub state: VimState,
    pub command: *mut c_void,
    pub minimum_column: i32,
    pub command_character: i32,
    pub pending_command: i32,
    pub just_started: bool,
    pub start_line: i32,
    pub count: i32,
    pub character: i32,
    pub last_character: i32,
    pub index: i32,
    pub did_backspace: bool,
    pub line_white: bool,
    pub old_top_line: i32,
    pub old_top_fill: i32,
    pub inserted_space: i32,
    pub replace_state: i32,
    pub restarted_edit: i32,
    pub no_move: bool,
}
/// `kOptBoFlagCtrlg`.
pub(crate) const CONTROL_G_BEEP: u32 = 32;
/// `K_DOWN`.
pub(crate) const DOWN_KEY: i32 = -25707;
/// `K_UP`.
pub(crate) const UP_KEY: i32 = -30059;
/// `kOptBoFlagBackspace`.
pub(crate) const BACKSPACE_BEEP: u32 = 2;
/// `K_DEL`.
pub(crate) const DELETE_KEY: i32 = -17515;
/// `K_INS`.
pub(crate) const INSERT_KEY: i32 = -18795;
/// `VV_INSERTMODE`.
pub(crate) const INSERT_MODE_INDEX: i32 = 34;
/// `EVENT_INSERTCHANGE`.
pub(crate) const CHANGE_EVENT: i32 = 71;
/// `EVENT_INSERTLEAVE`.
pub(crate) const LEAVE_EVENT: i32 = 74;
/// `offsetof(buf_T,changedtick_di.di_tv.vval.v_number)`.
pub(crate) const CHANGED_TICK_OFFSET: usize = 224;
/// `offsetof(buf_T,b_p_iminsert)`.
pub(crate) const INPUT_MODE_OFFSET: usize = 7840;
/// `K_EVENT`.
pub(crate) const EVENT_KEY: i32 = -26365;
pub(crate) use crate::autocmd::dispatch::reovim_autocmd_apply as autocommands;
pub(crate) use crate::options::reovim_can_bs as backspace_allowed;
pub(crate) use crate::upcalls_l6_screen::reovim_upcall_l6s_setcursor as set_cursor;
pub(crate) use crate::upcalls_l6_screen::reovim_upcall_l6s_showmode as show_mode;
pub(crate) use crate::upcalls_l6_screen::reovim_upcall_l6s_status_redraw_curbuf as status_buffer;
pub(crate) use crate::upcalls_l6_ui::reovim_upcall_l6u_cursor_shape as cursor_shape;
pub(crate) use crate::value::cindent::retired::native_cindent_on as indent_on;
pub(crate) use crate::value::cindent::retired::native_do_c_expr_indent as expression_indent;
pub(crate) use crate::value::cindent::retired::native_in_cinkeys as indent_key;
pub(crate) use crate::value::expression::evaluator::reovim_set_vim_var_string as set_variable;
pub(crate) use crate::value::indent::retired::entry_may_do_si as may_smart_indent;
pub(crate) use crate::value::operators::reovim_do_join as join;

/// Trigger insert-mode completion for `state.character`.
pub fn reovim_insert_do_complete(state: &InsertState) {
    // SAFETY: Single-threaded editor runtime; completion and fold globals are live.
    unsafe {
        let _compl_busy = super::ComplBusyGuard::enter();
        reovim_base::editor_globals::add_disable_fold_update(1);
        if complete::reovim_ins_complete(state.character, true) == 0 {
            complete::tail::reovim_compl_status_clear();
        }
        reovim_base::editor_globals::add_disable_fold_update(-1);
        drop(_compl_busy);
        reovim_base::editor_globals::set_can_si(may_smart_indent());
    }
}
/// Apply cindent/indentexpr after a key in Insert mode.
pub fn reovim_insert_do_cindent(state: &InsertState) {
    // SAFETY: Single-threaded editor runtime; indent services are live.
    unsafe {
        if indent_key(state.character, 32, state.line_white)
            && super::arrow::reovim_stop_arrow() == 1
        {
            expression_indent();
        }
    }
}
/// Post-key housekeeping in Insert mode (CursorHold reset, completion cancel, cindent).
pub fn reovim_insert_handle_key_post(state: &mut InsertState) {
    // SAFETY: Single-threaded editor runtime; current window and completion state are live.
    unsafe {
        if state.character != EVENT_KEY && complete::tail::reovim_ctrl_x_mode_normal() {
            *super::retired::did_cursorhold() = false;
        }
        if complete::tail::reovim_ins_compl_active()
            && !complete::tail::reovim_ins_compl_win_active(
                *crate::input::buffer::buffer_hf::current_window(),
            )
        {
            complete::tail::reovim_ins_compl_cancel();
        }
        if reovim_base::editor_globals::arrow_used() {
            state.inserted_space = 0;
        }
        if super::with_edit_state(|s| s.can_cindent)
            && indent_on()
            && complete::tail::reovim_ctrl_x_mode_normal()
        {
            reovim_insert_do_cindent(state);
        }
    }
}

/// Apply insert-mode autocommands for `event`, saving undo if buffer changedtick moved.
pub fn reovim_ins_apply_autocmds(event: i32) -> i32 {
    // SAFETY: Single-threaded editor runtime; current buffer and autocommand dispatch are live.
    unsafe {
        let tick = *super::buffer().add(CHANGED_TICK_OFFSET).cast::<i64>();
        let result = autocommands(
            event,
            core::ptr::null_mut(),
            core::ptr::null_mut(),
            false,
            super::buffer().cast(),
        );
        if event != LEAVE_EVENT && tick != *super::buffer().add(CHANGED_TICK_OFFSET).cast::<i64>() {
            let line = (*super::cursor()).line;
            crate::storage::undo::reovim_undo_save_current(line, line + 1);
        }
        i32::from(result)
    }
}
/// Toggle language mappings (`<C-^>`) in Insert mode.
pub fn reovim_ins_ctrl_hat() {
    // SAFETY: Single-threaded editor runtime; language mapping and option globals are live.
    unsafe {
        if crate::input::mapping::reovim_map_to_exists_mode(c"".as_ptr().cast(), 32, false) {
            let mode = crate::input::state::state_hf::mode().cast_mut();
            if *mode & 32 != 0 {
                *super::buffer().add(INPUT_MODE_OFFSET).cast::<i64>() = 0;
                *mode &= !32;
            } else {
                *super::buffer().add(INPUT_MODE_OFFSET).cast::<i64>() = 1;
                *mode |= 32;
            }
        }
        crate::options::lifecycle::reovim_set_iminsert_global(super::buffer().cast());
        show_mode();
        status_buffer();
    }
}
/// Toggle reverse-insert mode (`<C-_>`).
pub fn reovim_ins_ctrl_() {
    // SAFETY: Single-threaded editor runtime; reverse-insert globals and cursor are live.
    unsafe {
        if super::with_edit_state(|s| s.revins.on && s.revins.chars != 0 && s.revins.scol >= 0) {
            while crate::input::edit::lifecycle::cursor_character() != 0 {
                let old = super::with_edit_state(|s| {
                    let prev = s.revins.chars;
                    s.revins.chars -= 1;
                    prev
                });
                if old == 0 {
                    break;
                }
                (*super::cursor()).col += 1;
            }
        }
        *crate::startup::globals_retired::p_ri.get().cast::<i32>() =
            i32::from(*crate::startup::globals_retired::p_ri.get().cast::<i32>() == 0);
        let revins_on = *crate::input::state::state_hf::mode() == 16
            && *crate::startup::globals_retired::p_ri.get().cast::<i32>() != 0;
        let col = (*super::cursor()).col;
        super::with_edit_state(|s| {
            s.revins.on = revins_on;
            if revins_on {
                s.revins.scol = col;
                s.revins.legal += 1;
                s.revins.chars = 0;
            } else {
                s.revins.scol = -1;
            }
        });
        if revins_on {
            super::ui::reovim_undisplay_dollar();
        }
        show_mode();
    }
}
/// Toggle Insert/Replace mode (`<Insert>`).
pub fn reovim_ins_insert(replace_state: i32) {
    // SAFETY: Single-threaded editor runtime; insert/replace mode state and redraw services are live.
    unsafe {
        let mode = crate::input::state::state_hf::mode().cast_mut();
        let name = if *mode & 0x100 != 0 {
            c"i"
        } else if replace_state == 0x310 {
            c"v"
        } else {
            c"r"
        };
        set_variable(INSERT_MODE_INDEX, name.as_ptr().cast(), 1);
        reovim_ins_apply_autocmds(CHANGE_EVENT);
        *mode = (if *mode & 0x100 != 0 {
            16
        } else {
            replace_state
        }) | (*mode & 32);
        super::super::state::reovim_may_trigger_modechanged();
        super::super::buffer::reovim_AppendCharToRedobuff(INSERT_KEY);
        show_mode();
        cursor_shape();
    }
}
/// Handle `<Del>` in Insert mode.
pub fn reovim_ins_del() {
    // SAFETY: Single-threaded editor runtime; deletion/join services and insert state are live.
    unsafe {
        if super::arrow::reovim_stop_arrow() == 0 {
            return;
        }
        if crate::input::edit::lifecycle::cursor_character() == 0 {
            let column = (*super::cursor()).col;
            if !backspace_allowed(108) || join(2, false, true, false, false) == 0 {
                crate::input::edit::movement::beep(BACKSPACE_BEEP);
            } else {
                (*super::cursor()).col = column;
                if *crate::input::state::state_hf::mode() & 0x200 != 0
                    && reovim_base::editor_globals::orig_line_count()
                        > *super::buffer()
                            .add(crate::input::edit::arrow::LINE_COUNT_OFFSET)
                            .cast::<i32>()
                {
                    reovim_base::editor_globals::set_orig_line_count(
                        *super::buffer()
                            .add(crate::input::edit::arrow::LINE_COUNT_OFFSET)
                            .cast::<i32>(),
                    );
                }
            }
        } else if crate::input::edit::lifecycle::delete_character(false) == 0 {
            crate::input::edit::movement::beep(BACKSPACE_BEEP);
        }
        reovim_base::editor_globals::set_did_ai(false);
        reovim_base::editor_globals::set_did_si(false);
        reovim_base::editor_globals::set_can_si(false);
        reovim_base::editor_globals::set_can_si_back(false);
        super::super::buffer::reovim_AppendCharToRedobuff(DELETE_KEY);
    }
}

/// Handle `<C-G>` prefix commands in Insert mode.
pub fn reovim_ins_ctrl_g() {
    // SAFETY: Single-threaded editor runtime; key buffers and undo state are live.
    unsafe {
        set_cursor();
        *crate::input::buffer::buffer_hf::no_mapping() += 1;
        *crate::input::buffer::buffer_hf::allow_keys() += 1;
        let character = super::super::buffer::reovim_plain_vgetc();
        *crate::input::buffer::buffer_hf::no_mapping() -= 1;
        *crate::input::buffer::buffer_hf::allow_keys() -= 1;
        if character == UP_KEY || matches!(character, 11 | 107) {
            super::movement::reovim_ins_up(true);
        } else if character == DOWN_KEY || matches!(character, 10 | 106) {
            super::movement::reovim_ins_down(true);
        } else {
            match character {
                117 => {
                    crate::storage::undo::reovim_undo_sync(true);
                    super::with_edit_state(|s| {
                        s.ins_need_undo = true;
                        s.update_insstart_orig = false;
                    });
                    *(crate::startup::globals_retired::Insstart
                        .get()
                        .cast::<crate::value::mbyte::Position>()) = *super::cursor();
                }
                85 => super::with_edit_state(|s| s.undo_sync.arm_skip()),
                27 => {}
                _ => crate::input::edit::movement::beep(CONTROL_G_BEEP),
            }
        }
    }
}
