//! Insert controller state dispatches completion and indent decisions directly in Rust.
use super::lifecycle::LifecycleHost;
use crate::input::{complete, state::VimState};
use core::ffi::c_void;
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
#[repr(C)]
pub struct ControllerHost {
    pub lifecycle: *const LifecycleHost,
    pub event_key: i32,
    pub movement: *const super::movement::MovementHost,
    pub input_mode_offset: usize,
    pub changed_tick_offset: usize,
    pub leave_event: i32,
    pub change_event: i32,
    pub insert_mode_index: i32,
    pub insert_key: i32,
    pub delete_key: i32,
    pub backspace_beep: u32,
    pub up_key: i32,
    pub down_key: i32,
    pub control_g_beep: u32,
}
impl ControllerHost {
    #[inline]
    pub(crate) unsafe fn may_smart_indent(&self) -> bool {
        unsafe { crate::value::indent::retired::entry_may_do_si() }
    }
    #[inline]
    pub(crate) unsafe fn indent_key(&self, keytyped: i32, when: i32, line_is_empty: bool) -> bool {
        unsafe { crate::value::cindent::retired::native_in_cinkeys(keytyped, when, line_is_empty) }
    }
    #[inline]
    pub(crate) unsafe fn expression_indent(&self) {
        unsafe { crate::value::cindent::retired::native_do_c_expr_indent() }
    }
    #[inline]
    pub(crate) unsafe fn join(
        &self,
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
                crate::host_tables::ops(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn autocommands(
        &self,
        event: i32,
        fname: *mut u8,
        io: *mut u8,
        force: bool,
        buf: *mut c_void,
    ) -> bool {
        unsafe {
            crate::autocmd::dispatch::reovim_autocmd_apply(
                event,
                fname,
                io,
                force,
                buf,
                crate::host_tables::autocmd_dispatch(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn indent_on(&self) -> bool {
        unsafe { crate::value::cindent::retired::native_cindent_on() }
    }
    #[inline]
    pub(crate) unsafe fn show_mode(&self) -> i32 {
        unsafe {
            let m = super::messages(&*(*(*self.lifecycle).arrow).edit);
            crate::screen::reovim_showmode((*m).screen)
        }
    }
    #[inline]
    pub(crate) unsafe fn status_buffer(&self) {
        unsafe {
            let m = super::messages(&*(*(*self.lifecycle).arrow).edit);
            crate::screen::reovim_status_redraw_curbuf((*m).screen)
        }
    }
    #[inline]
    pub(crate) unsafe fn backspace_allowed(&self, kind: i32) -> bool {
        unsafe {
            let m = super::messages(&*(*(*self.lifecycle).arrow).edit);
            crate::options::reovim_can_bs(kind, (*m).options)
        }
    }
    #[inline]
    pub(crate) unsafe fn set_variable(&self, index: i32, value: *const u8, length: isize) {
        unsafe {
            let m = super::messages(&*(*(*self.lifecycle).arrow).edit);
            crate::value::expression::evaluator::reovim_set_vim_var_string(
                (*m).evaluator,
                index,
                value,
                length,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn cursor_shape(&self) {
        unsafe {
            let m = super::messages(&*(*(*self.lifecycle).arrow).edit);
            crate::ui::reovim_ui_cursor_shape((*m).ui)
        }
    }
    #[inline]
    pub(crate) unsafe fn set_cursor(&self) {
        unsafe {
            let m = super::messages(&*(*(*self.lifecycle).arrow).edit);
            crate::screen::reovim_setcursor((*m).screen)
        }
    }
}

/// # Safety
/// InsertState and completion globals must follow the Native nested-completion contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_insert_do_complete(
    state: *mut InsertState,
    host: *const ControllerHost,
) {
    unsafe {
        let h = &*host;
        *(&raw mut crate::input::edit::retired::compl_busy).cast::<bool>() = true;
        *(&raw mut crate::startup::globals_retired::disable_fold_update).cast::<i32>() += 1;
        if complete::reovim_ins_complete(
            (*state).character,
            true,
            (&raw const crate::input::complete::retired::reovim_complete_host)
                .cast::<crate::input::complete::CompleteHost>(),
        ) == 0
        {
            complete::tail::reovim_compl_status_clear(
                (&raw const crate::input::complete::retired::reovim_complete_host)
                    .cast::<crate::input::complete::CompleteHost>(),
            );
        }
        *(&raw mut crate::startup::globals_retired::disable_fold_update).cast::<i32>() -= 1;
        *(&raw mut crate::input::edit::retired::compl_busy).cast::<bool>() = false;
        *(&raw mut crate::startup::globals_retired::can_si).cast::<bool>() = h.may_smart_indent();
    }
}
/// # Safety
/// InsertState and Native indent services must remain valid across the undo boundary.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_insert_do_cindent(
    state: *mut InsertState,
    host: *const ControllerHost,
) {
    unsafe {
        let h = &*host;
        if h.indent_key((*state).character, 32, (*state).line_white)
            && super::arrow::reovim_stop_arrow((*h.lifecycle).arrow) == 1
        {
            h.expression_indent();
        }
    }
}
/// # Safety
/// Current window and completion state obey the Native post-key reentry contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_insert_handle_key_post(
    state: *mut InsertState,
    host: *const ControllerHost,
) {
    unsafe {
        let h = &*host;
        let a = &*(*h.lifecycle).arrow;
        let e = &*a.edit;
        if (*state).character != h.event_key
            && complete::tail::reovim_ctrl_x_mode_normal(
                (&raw const crate::input::complete::retired::reovim_complete_host)
                    .cast::<crate::input::complete::CompleteHost>(),
            )
        {
            *super::retired::did_cursorhold() = false;
        }
        if complete::tail::reovim_ins_compl_active(
            (&raw const crate::input::complete::retired::reovim_complete_host)
                .cast::<crate::input::complete::CompleteHost>(),
        ) && !complete::tail::reovim_ins_compl_win_active(
            *(*e.buffers).current_window,
            (&raw const crate::input::complete::retired::reovim_complete_host)
                .cast::<crate::input::complete::CompleteHost>(),
        ) {
            complete::tail::reovim_ins_compl_cancel(
                (&raw const crate::input::complete::retired::reovim_complete_host)
                    .cast::<crate::input::complete::CompleteHost>(),
            );
        }
        if *super::retired::arrow_used() {
            (*state).inserted_space = 0;
        }
        if *e.cindent
            && h.indent_on()
            && complete::tail::reovim_ctrl_x_mode_normal(
                (&raw const crate::input::complete::retired::reovim_complete_host)
                    .cast::<crate::input::complete::CompleteHost>(),
            )
        {
            reovim_insert_do_cindent(state, h);
        }
    }
}

/// # Safety
/// Native current buffer and callback ordering obey insert-mode autocommand contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ins_apply_autocmds(event: i32, host: *const ControllerHost) -> i32 {
    unsafe {
        let h = &*host;
        let a = &*(*h.lifecycle).arrow;
        let e = &*a.edit;
        let tick = *super::buffer(e).add(h.changed_tick_offset).cast::<i64>();
        let result = h.autocommands(
            event,
            core::ptr::null_mut(),
            core::ptr::null_mut(),
            false,
            super::buffer(e).cast(),
        );
        if event != h.leave_event
            && tick != *super::buffer(e).add(h.changed_tick_offset).cast::<i64>()
        {
            let line = (*super::cursor(e)).line;
            crate::storage::undo::reovim_undo_save_current(
                line,
                line + 1,
                (&raw const crate::storage::undo::retired::reovim_storage_undo_host)
                    .cast::<crate::storage::undo::UndoHost>(),
            );
        }
        i32::from(result)
    }
}
/// # Safety
/// Language mapping state and local/global option storage follow the Native mode contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ins_ctrl_hat(host: *const ControllerHost) {
    unsafe {
        let h = &*host;
        let a = &*(*h.lifecycle).arrow;
        let e = &*a.edit;
        if crate::input::mapping::reovim_map_to_exists_mode(
            c"".as_ptr().cast(),
            32,
            false,
            a.mappings,
        ) {
            let mode = (*(*e.buffers).state).mode.cast_mut();
            if *mode & 32 != 0 {
                *super::buffer(e).add(h.input_mode_offset).cast::<i64>() = 0;
                *mode &= !32;
            } else {
                *super::buffer(e).add(h.input_mode_offset).cast::<i64>() = 1;
                *mode |= 32;
            }
        }
        crate::options::lifecycle::reovim_set_iminsert_global(
            super::buffer(e).cast(),
            (&raw const crate::input::edit::retired::reovim_option_lifecycle_host)
                .cast::<crate::options::lifecycle::LifecycleHost>(),
        );
        h.show_mode();
        h.status_buffer();
    }
}
/// # Safety
/// Reverse insertion globals and cursor storage must remain valid for insert mode.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ins_ctrl_(host: *const ControllerHost) {
    unsafe {
        let h = &*host;
        let l = &*h.lifecycle;
        let e = &*(*l.arrow).edit;

        if *l.reverse
            && *(&raw mut crate::input::edit::retired::revins_chars).cast::<i32>() != 0
            && *(&raw const crate::input::edit::retired::revins_scol).cast::<i32>() >= 0
        {
            while l.character() != 0 {
                let old = *(&raw mut crate::input::edit::retired::revins_chars).cast::<i32>();
                *(&raw mut crate::input::edit::retired::revins_chars).cast::<i32>() -= 1;
                if old == 0 {
                    break;
                }
                (*super::cursor(e)).col += 1;
            }
        }
        *(&raw mut crate::startup::globals_retired::p_ri).cast::<i32>() =
            i32::from(*(&raw mut crate::startup::globals_retired::p_ri).cast::<i32>() == 0);
        *l.reverse.cast_mut() = *(*(*e.buffers).state).mode == 16
            && *(&raw mut crate::startup::globals_retired::p_ri).cast::<i32>() != 0;
        if *l.reverse {
            *(&raw const crate::input::edit::retired::revins_scol)
                .cast::<i32>()
                .cast_mut() = (*super::cursor(e)).col;
            *(&raw mut crate::input::edit::retired::revins_legal).cast::<i32>() += 1;
            *(&raw mut crate::input::edit::retired::revins_chars).cast::<i32>() = 0;
            super::ui::reovim_undisplay_dollar(l.ui);
        } else {
            *(&raw const crate::input::edit::retired::revins_scol)
                .cast::<i32>()
                .cast_mut() = -1;
        }
        h.show_mode();
    }
}
/// # Safety
/// Current insert/replace mode may change during InsertChange callbacks.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ins_insert(replace_state: i32, host: *const ControllerHost) {
    unsafe {
        let h = &*host;
        let e = &*(*(*h.lifecycle).arrow).edit;
        let mode = (*(*e.buffers).state).mode.cast_mut();
        let name = if *mode & 0x100 != 0 {
            c"i"
        } else if replace_state == 0x310 {
            c"v"
        } else {
            c"r"
        };
        h.set_variable(h.insert_mode_index, name.as_ptr().cast(), 1);
        reovim_ins_apply_autocmds(h.change_event, h);
        *mode = (if *mode & 0x100 != 0 {
            16
        } else {
            replace_state
        }) | (*mode & 32);
        super::super::state::reovim_may_trigger_modechanged(
            (*(*(*(*h.lifecycle).arrow).edit).buffers).state,
        );
        super::super::buffer::reovim_AppendCharToRedobuff(h.insert_key, e.buffers);
        h.show_mode();
        h.cursor_shape();
    }
}
/// # Safety
/// Native deletion/join services and insert state follow the original deletion ordering.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ins_del(host: *const ControllerHost) {
    unsafe {
        let h = &*host;
        let l = &*h.lifecycle;
        let a = &*l.arrow;
        let e = &*a.edit;
        if super::arrow::reovim_stop_arrow(a) == 0 {
            return;
        }
        if l.character() == 0 {
            let column = (*super::cursor(e)).col;
            if !h.backspace_allowed(108) || h.join(2, false, true, false, false) == 0 {
                (*h.movement).beep(h.backspace_beep);
            } else {
                (*super::cursor(e)).col = column;
                if *(*(*e.buffers).state).mode & 0x200 != 0
                    && *(&raw mut crate::startup::globals_retired::orig_line_count).cast::<i32>()
                        > *super::buffer(e).add(a.line_count_offset).cast::<i32>()
                {
                    *(&raw mut crate::startup::globals_retired::orig_line_count).cast::<i32>() =
                        *super::buffer(e).add(a.line_count_offset).cast::<i32>();
                }
            }
        } else if l.delete_character(false) == 0 {
            (*h.movement).beep(h.backspace_beep);
        }
        *(&raw mut crate::startup::globals_retired::did_ai).cast::<bool>() = false;
        *(&raw mut crate::startup::globals_retired::did_si).cast::<bool>() = false;
        *(&raw mut crate::startup::globals_retired::can_si).cast::<bool>() = false;
        *(&raw mut crate::startup::globals_retired::can_si_back).cast::<bool>() = false;
        super::super::buffer::reovim_AppendCharToRedobuff(h.delete_key, e.buffers);
    }
}

/// # Safety
/// Native key buffers and undo state obey CTRL-G insert-mode dispatch ordering.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ins_ctrl_g(host: *const ControllerHost) {
    unsafe {
        let h = &*host;
        let a = &*(*h.lifecycle).arrow;
        let e = &*a.edit;
        let b = &*e.buffers;
        h.set_cursor();
        *b.no_mapping += 1;
        *b.allow_keys += 1;
        let character = super::super::buffer::reovim_plain_vgetc(b);
        *b.no_mapping -= 1;
        *b.allow_keys -= 1;
        if character == h.up_key || matches!(character, 11 | 107) {
            super::movement::reovim_ins_up(true, h.movement);
        } else if character == h.down_key || matches!(character, 10 | 106) {
            super::movement::reovim_ins_down(true, h.movement);
        } else {
            match character {
                117 => {
                    crate::storage::undo::reovim_undo_sync(
                        true,
                        (&raw const crate::storage::undo::retired::reovim_storage_undo_host)
                            .cast::<crate::storage::undo::UndoHost>(),
                    );
                    *e.need_undo.cast_mut() = true;
                    *(&raw mut crate::input::edit::retired::update_Insstart_orig).cast::<bool>() =
                        false;
                    *a.start = *super::cursor(e);
                }
                85 => *(&raw mut crate::input::edit::retired::dont_sync_undo).cast::<i32>() = -1,
                27 => {}
                _ => (*h.movement).beep(h.control_g_beep),
            }
        }
    }
}
