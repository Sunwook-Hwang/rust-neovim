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
#[inline]
pub(crate) unsafe fn may_smart_indent() -> bool {
    unsafe { crate::value::indent::retired::entry_may_do_si() }
}
#[inline]
pub(crate) unsafe fn indent_key(keytyped: i32, when: i32, line_is_empty: bool) -> bool {
    unsafe { crate::value::cindent::retired::native_in_cinkeys(keytyped, when, line_is_empty) }
}
#[inline]
pub(crate) unsafe fn expression_indent() {
    unsafe { crate::value::cindent::retired::native_do_c_expr_indent() }
}
#[inline]
pub(crate) unsafe fn join(
    count: usize,
    insert_space: bool,
    save_undo: bool,
    use_formatoptions: bool,
    setmark: bool,
) -> i32 {
    unsafe {
        crate::value::operators::reovim_do_join(
            count,
            insert_space,
            save_undo,
            use_formatoptions,
            setmark,
        )
    }
}
#[inline]
pub(crate) unsafe fn autocommands(
    event: i32,
    fname: *mut u8,
    io: *mut u8,
    force: bool,
    buf: *mut c_void,
) -> bool {
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { crate::autocmd::dispatch::reovim_autocmd_apply(event, fname, io, force, buf) }
}
#[inline]
pub(crate) unsafe fn indent_on() -> bool {
    unsafe { crate::value::cindent::retired::native_cindent_on() }
}
#[inline]
pub(crate) unsafe fn show_mode() -> i32 {
    unsafe { crate::upcalls_l6_screen::reovim_upcall_l6s_showmode() }
}
#[inline]
pub(crate) unsafe fn status_buffer() {
    unsafe { crate::upcalls_l6_screen::reovim_upcall_l6s_status_redraw_curbuf() }
}
#[inline]
pub(crate) unsafe fn backspace_allowed(kind: i32) -> bool {
    unsafe { crate::options::reovim_can_bs(kind) }
}
#[inline]
pub(crate) unsafe fn set_variable(index: i32, value: *const u8, length: isize) {
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { crate::value::expression::evaluator::reovim_set_vim_var_string(index, value, length) }
}
#[inline]
pub(crate) unsafe fn cursor_shape() {
    unsafe { crate::upcalls_l6_ui::reovim_upcall_l6u_cursor_shape() }
}
#[inline]
pub(crate) unsafe fn set_cursor() {
    unsafe { crate::upcalls_l6_screen::reovim_upcall_l6s_setcursor() }
}

/// # Safety
/// InsertState and completion globals must follow the Native nested-completion contract.
pub unsafe extern "C" fn reovim_insert_do_complete(state: *mut InsertState) {
    unsafe {
        *crate::input::edit::retired::compl_busy.get().cast::<bool>() = true;
        *crate::startup::globals_retired::disable_fold_update
            .get()
            .cast::<i32>() += 1;
        if complete::reovim_ins_complete((*state).character, true) == 0 {
            complete::tail::reovim_compl_status_clear();
        }
        *crate::startup::globals_retired::disable_fold_update
            .get()
            .cast::<i32>() -= 1;
        *crate::input::edit::retired::compl_busy.get().cast::<bool>() = false;
        *crate::startup::globals_retired::can_si.get().cast::<bool>() = may_smart_indent();
    }
}
/// # Safety
/// InsertState and Native indent services must remain valid across the undo boundary.
pub unsafe extern "C" fn reovim_insert_do_cindent(state: *mut InsertState) {
    unsafe {
        if indent_key((*state).character, 32, (*state).line_white)
            && super::arrow::reovim_stop_arrow() == 1
        {
            expression_indent();
        }
    }
}
/// # Safety
/// Current window and completion state obey the Native post-key reentry contract.
pub unsafe extern "C" fn reovim_insert_handle_key_post(state: *mut InsertState) {
    unsafe {
        if (*state).character != EVENT_KEY && complete::tail::reovim_ctrl_x_mode_normal() {
            *super::retired::did_cursorhold() = false;
        }
        if complete::tail::reovim_ins_compl_active()
            && !complete::tail::reovim_ins_compl_win_active(
                *crate::input::buffer::buffer_hf::current_window(),
            )
        {
            complete::tail::reovim_ins_compl_cancel();
        }
        if *super::retired::arrow_used() {
            (*state).inserted_space = 0;
        }
        if *crate::input::edit::edit_hf::cindent()
            && indent_on()
            && complete::tail::reovim_ctrl_x_mode_normal()
        {
            reovim_insert_do_cindent(state);
        }
    }
}

/// # Safety
/// Native current buffer and callback ordering obey insert-mode autocommand contracts.
pub unsafe extern "C" fn reovim_ins_apply_autocmds(event: i32) -> i32 {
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
/// # Safety
/// Language mapping state and local/global option storage follow the Native mode contract.
pub unsafe extern "C" fn reovim_ins_ctrl_hat() {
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
/// # Safety
/// Reverse insertion globals and cursor storage must remain valid for insert mode.
pub unsafe extern "C" fn reovim_ins_ctrl_() {
    unsafe {
        if *(crate::input::edit::retired::revins_on
            .get()
            .cast_const()
            .cast::<bool>())
            && *crate::input::edit::retired::revins_chars
                .get()
                .cast::<i32>()
                != 0
            && *crate::input::edit::retired::revins_scol
                .get()
                .cast_const()
                .cast::<i32>()
                >= 0
        {
            while crate::input::edit::lifecycle::cursor_character() != 0 {
                let old = *crate::input::edit::retired::revins_chars
                    .get()
                    .cast::<i32>();
                *crate::input::edit::retired::revins_chars
                    .get()
                    .cast::<i32>() -= 1;
                if old == 0 {
                    break;
                }
                (*super::cursor()).col += 1;
            }
        }
        *crate::startup::globals_retired::p_ri.get().cast::<i32>() =
            i32::from(*crate::startup::globals_retired::p_ri.get().cast::<i32>() == 0);
        *(crate::input::edit::retired::revins_on
            .get()
            .cast_const()
            .cast::<bool>())
        .cast_mut() = *crate::input::state::state_hf::mode() == 16
            && *crate::startup::globals_retired::p_ri.get().cast::<i32>() != 0;
        if *(crate::input::edit::retired::revins_on
            .get()
            .cast_const()
            .cast::<bool>())
        {
            *crate::input::edit::retired::revins_scol
                .get()
                .cast_const()
                .cast::<i32>()
                .cast_mut() = (*super::cursor()).col;
            *crate::input::edit::retired::revins_legal
                .get()
                .cast::<i32>() += 1;
            *crate::input::edit::retired::revins_chars
                .get()
                .cast::<i32>() = 0;
            super::ui::reovim_undisplay_dollar();
        } else {
            *crate::input::edit::retired::revins_scol
                .get()
                .cast_const()
                .cast::<i32>()
                .cast_mut() = -1;
        }
        show_mode();
    }
}
/// # Safety
/// Current insert/replace mode may change during InsertChange callbacks.
pub unsafe extern "C" fn reovim_ins_insert(replace_state: i32) {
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
/// # Safety
/// Native deletion/join services and insert state follow the original deletion ordering.
pub unsafe extern "C" fn reovim_ins_del() {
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
                    && *crate::startup::globals_retired::orig_line_count
                        .get()
                        .cast::<i32>()
                        > *super::buffer()
                            .add(crate::input::edit::arrow::LINE_COUNT_OFFSET)
                            .cast::<i32>()
                {
                    *crate::startup::globals_retired::orig_line_count
                        .get()
                        .cast::<i32>() = *super::buffer()
                        .add(crate::input::edit::arrow::LINE_COUNT_OFFSET)
                        .cast::<i32>();
                }
            }
        } else if crate::input::edit::lifecycle::delete_character(false) == 0 {
            crate::input::edit::movement::beep(BACKSPACE_BEEP);
        }
        *crate::startup::globals_retired::did_ai.get().cast::<bool>() = false;
        *crate::startup::globals_retired::did_si.get().cast::<bool>() = false;
        *crate::startup::globals_retired::can_si.get().cast::<bool>() = false;
        *crate::startup::globals_retired::can_si_back
            .get()
            .cast::<bool>() = false;
        super::super::buffer::reovim_AppendCharToRedobuff(DELETE_KEY);
    }
}

/// # Safety
/// Native key buffers and undo state obey CTRL-G insert-mode dispatch ordering.
pub unsafe extern "C" fn reovim_ins_ctrl_g() {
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
                    *crate::input::edit::edit_hf::need_undo().cast_mut() = true;
                    *crate::input::edit::retired::update_Insstart_orig
                        .get()
                        .cast::<bool>() = false;
                    *(crate::startup::globals_retired::Insstart
                        .get()
                        .cast::<crate::value::mbyte::Position>()) = *super::cursor();
                }
                85 => {
                    *crate::input::edit::retired::dont_sync_undo
                        .get()
                        .cast::<i32>() = -1
                }
                27 => {}
                _ => crate::input::edit::movement::beep(CONTROL_G_BEEP),
            }
        }
    }
}
