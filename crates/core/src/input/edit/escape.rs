//! Insert exit repeats redo and restores mode/cursor in Native callback order.
use super::cursor;
#[repr(C)]
pub struct EscapeHost {
    pub keep_jumps: i32,
    pub leave_pre_event: i32,
    pub window_valid: usize,
    pub virtual_all: u32,
    pub show_mode: *const i32,
}
impl EscapeHost {
    #[inline]
    pub(crate) unsafe fn mouse(&self) {
        unsafe {
            let m = super::messages(
                &*(*(*(*(&raw const crate::input::edit::retired::reovim_insert_controller_host)
                    .cast::<crate::input::edit::controller::ControllerHost>())
                .lifecycle)
                    .arrow)
                    .edit,
            );
            crate::ui::reovim_ui_cursor_shape((*m).ui);
            crate::ui::reovim_ui_check_mouse((*m).ui)
        }
    }
    #[inline]
    pub(crate) unsafe fn skip_mode(&self) -> bool {
        unsafe {
            let m = super::messages(
                &*(*(*(*(&raw const crate::input::edit::retired::reovim_insert_controller_host)
                    .cast::<crate::input::edit::controller::ControllerHost>())
                .lifecycle)
                    .arrow)
                    .edit,
            );
            crate::screen::reovim_skip_showmode((*m).screen)
        }
    }
    #[inline]
    pub(crate) unsafe fn external_messages(&self) -> bool {
        unsafe {
            let m = super::messages(
                &*(*(*(*(&raw const crate::input::edit::retired::reovim_insert_controller_host)
                    .cast::<crate::input::edit::controller::ControllerHost>())
                .lifecycle)
                    .arrow)
                    .edit,
            );
            crate::ui::reovim_ui_has(4, (*m).ui)
        }
    }
    #[inline]
    pub(crate) unsafe fn unshow(&self, force: bool) {
        unsafe {
            let m = super::messages(
                &*(*(*(*(&raw const crate::input::edit::retired::reovim_insert_controller_host)
                    .cast::<crate::input::edit::controller::ControllerHost>())
                .lifecycle)
                    .arrow)
                    .edit,
            );
            crate::screen::reovim_unshowmode(force, (*m).screen)
        }
    }
}

/// # Safety
/// Native globals and insert services follow the exit/redo and callback reentry contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ins_esc(
    count: *mut i32,
    command: i32,
    no_move: bool,
    host: *const EscapeHost,
) -> bool {
    unsafe {
        let h = &*host;
        let c = &*(&raw const crate::input::edit::retired::reovim_insert_controller_host)
            .cast::<crate::input::edit::controller::ControllerHost>();
        let l = &*c.lifecycle;
        let a = &*l.arrow;
        let e = &*a.edit;
        let b = &*e.buffers;
        let m = &*c.movement;
        let motion = &*m.motion;
        super::arrow::reovim_check_spell_redraw(a);
        let column = (*cursor(e)).col;
        if *(&raw mut crate::input::edit::retired::reovim_insert_escape_disabled).cast::<bool>() {
            *(&raw mut crate::startup::globals_retired::RedrawingDisabled).cast::<i32>() -= 1;
            *(&raw mut crate::input::edit::retired::reovim_insert_escape_disabled).cast::<bool>() =
                false;
        }
        if !*super::retired::arrow_used() {
            if !matches!(command, 114 | 118) {
                super::super::buffer::reovim_AppendToRedobuff(c"\x1b".as_ptr().cast(), b);
            }
            if *count > 0 {
                super::super::os::reovim_line_breakcheck((*b.reader).os);
                if *(*b.state).interrupted {
                    *count = 0;
                }
            }
            *count -= 1;
            if *count > 0 {
                let mut p =
                    *(&raw const crate::startup::globals_retired::p_cpo).cast::<*const u8>();
                while *p != 0 {
                    if *p == b'X' {
                        *(*b.state).mode.cast_mut() &= !0x100;
                        break;
                    }
                    p = p.add(1);
                }
                super::super::buffer::reovim_start_redo_ins(b);
                if matches!(command, 114 | 118) {
                    super::super::buffer::reovim_stuffRedoReadbuff(c"\x1b".as_ptr().cast(), b);
                }
                *(&raw mut crate::startup::globals_retired::RedrawingDisabled).cast::<i32>() += 1;
                *(&raw mut crate::input::edit::retired::reovim_insert_escape_disabled)
                    .cast::<bool>() = true;
                return false;
            }
            super::lifecycle::reovim_stop_insert(cursor(e), 1, i32::from(no_move), l);
            super::ui::reovim_undisplay_dollar(l.ui);
        }
        if !matches!(command, 114 | 118) {
            super::controller::reovim_ins_apply_autocmds(h.leave_pre_event, c);
        }
        if *b.restart_edit == 0 && column == (*cursor(e)).col {
            *(*b.current_window)
                .cast::<u8>()
                .add(m.set_want_offset)
                .cast::<bool>() = true;
        }
        if *(&raw const crate::startup::globals_retired::cmdmod).cast::<i32>() & h.keep_jumps == 0 {
            crate::input::edit::retired::reovim_insert_exit_mark();
        }
        if !no_move
            && ((*cursor(e)).col != 0 || (*cursor(e)).extra > 0)
            && (*b.restart_edit == 0
                || (l.character() == 0
                    && !*(&raw const crate::startup::globals_retired::VIsual_active)
                        .cast::<bool>()))
            && !*l.reverse
        {
            if (*cursor(e)).extra > 0 || motion.virtual_flags(*b.current_window) == h.virtual_all {
                super::motion::reovim_oneleft(m.motion);
                if *b.restart_edit != 0 {
                    (*cursor(e)).extra += 1;
                }
            } else {
                (*cursor(e)).col -= 1;
                *(*b.current_window)
                    .cast::<u8>()
                    .add(h.window_valid)
                    .cast::<i32>() &= !6;
                super::lifecycle::adjust_cursor(l);
            }
        }
        *(*b.state).mode.cast_mut() = 1;
        super::super::state::reovim_may_trigger_modechanged(b.state);
        if l.character() == 9 || crate::input::edit::retired::reovim_insert_inline_text() {
            *(*b.current_window)
                .cast::<u8>()
                .add(h.window_valid)
                .cast::<i32>() &= !7;
        }
        h.mouse();
        c.cursor_shape();
        if *super::retired::reg_recording() != 0 || *b.restart_edit != 0 {
            c.show_mode();
        } else if *h.show_mode != 0
            && (*(*b.state).interrupted || !h.skip_mode())
            && !(*super::retired::p_ch() == 0 && !h.external_messages())
        {
            h.unshow(false);
        }
        true
    }
}
