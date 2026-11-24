//! Insert redraw dispatch preserves autocommand state changes and viewport-owner services.
use super::{buffer, cursor};
use crate::value::expression::evaluator::AutoCommandSave;
use core::{ffi::c_void, mem::MaybeUninit, ptr};
#[repr(C)]
pub struct RedrawHost {
    pub events: [i32; 4],
    pub ticks: [usize; 2],
    pub invalid: usize,
    pub needed: *const i32,
    pub command_flags: [*const bool; 3],
}
impl RedrawHost {
    #[inline]
    pub(crate) unsafe fn prepare(&self, save: *mut AutoCommandSave, buf: *mut c_void) {
        unsafe {
            crate::autocmd::context::reovim_autocmd_prepare(
                save.cast(),
                buf,
                crate::host_tables::autocmd_context(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn restore(&self, save: *mut AutoCommandSave) {
        unsafe {
            crate::autocmd::context::reovim_autocmd_restore(
                save.cast(),
                crate::host_tables::autocmd_context(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn scrolled_resized(&self) {
        unsafe {
            let m = super::messages(
                &*(*(*(*(*(&raw const crate::input::edit::retired::reovim_insert_text_host)
                    .cast::<crate::input::edit::text::InsertTextHost>())
                .controller)
                    .lifecycle)
                    .arrow)
                    .edit,
            );
            crate::value::window::reovim_may_trigger_win_scrolled_resized((*(*m).screen).windows)
        }
    }
}

impl RedrawHost {
    #[inline]
    pub(crate) unsafe fn syntax(&self, window: *mut c_void) -> bool {
        unsafe {
            let m = super::messages(
                &*(*(*(*(*(&raw const crate::input::edit::retired::reovim_insert_text_host)
                    .cast::<crate::input::edit::text::InsertTextHost>())
                .controller)
                    .lifecycle)
                    .arrow)
                    .edit,
            );
            crate::syntax::reovim_syntax_present(window, (*(*m).screen).syntax)
        }
    }
    #[inline]
    pub(crate) unsafe fn screen(&self) -> i32 {
        unsafe {
            let m = super::messages(
                &*(*(*(*(*(&raw const crate::input::edit::retired::reovim_insert_text_host)
                    .cast::<crate::input::edit::text::InsertTextHost>())
                .controller)
                    .lifecycle)
                    .arrow)
                    .edit,
            );
            crate::screen::reovim_update_screen((*m).screen)
        }
    }
    #[inline]
    pub(crate) unsafe fn clear_popup(&self) {
        unsafe {
            let m = super::messages(
                &*(*(*(*(*(&raw const crate::input::edit::retired::reovim_insert_text_host)
                    .cast::<crate::input::edit::text::InsertTextHost>())
                .controller)
                    .lifecycle)
                    .arrow)
                    .edit,
            );
            crate::popupmenu::reovim_pum_check_clear((*(*m).screen).popup)
        }
    }
    #[inline]
    pub(crate) unsafe fn cursor_info(&self, force: bool) {
        unsafe {
            let m = super::messages(
                &*(*(*(*(*(&raw const crate::input::edit::retired::reovim_insert_text_host)
                    .cast::<crate::input::edit::text::InsertTextHost>())
                .controller)
                    .lifecycle)
                    .arrow)
                    .edit,
            );
            crate::screen::reovim_show_cursor_info_later(force, (*m).screen)
        }
    }
    #[inline]
    pub(crate) unsafe fn status(&self) {
        unsafe {
            let m = super::messages(
                &*(*(*(*(*(&raw const crate::input::edit::retired::reovim_insert_text_host)
                    .cast::<crate::input::edit::text::InsertTextHost>())
                .controller)
                    .lifecycle)
                    .arrow)
                    .edit,
            );
            crate::screen::reovim_redraw_statuslines((*m).screen)
        }
    }
}

/// # Safety
/// Native insert buffers, event state and current-window services obey redraw reentry contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ins_redraw(ready: bool, host: *const RedrawHost) {
    unsafe {
        let h = &*host;
        let t = &*(&raw const crate::input::edit::retired::reovim_insert_text_host)
            .cast::<crate::input::edit::text::InsertTextHost>();
        let c = &*t.controller;
        let a = &*(*c.lifecycle).arrow;
        let e = &*a.edit;
        let b = &*e.buffers;
        let complete = &*(&raw const crate::input::complete::retired::reovim_complete_host)
            .cast::<crate::input::complete::CompleteHost>();
        if crate::input::buffer::reovim_char_avail(b) {
            return;
        }
        let position = *cursor(e);
        let last = *(&raw mut crate::startup::globals_retired::last_cursormoved)
            .cast::<crate::value::mbyte::Position>();
        if ready
            && t.has_event(h.events[0])
            && (*(&raw mut crate::startup::globals_retired::last_cursormoved_win)
                .cast::<*mut core::ffi::c_void>()
                != *b.current_window
                || last.line != position.line
                || last.col != position.col
                || last.extra != position.extra)
            && !complete.popup_visible()
        {
            if h.syntax(*b.current_window) && *h.needed != 0 {
                h.screen();
            }
            h.cursor_want();
            super::controller::reovim_ins_apply_autocmds(h.events[0], c);
            *(&raw mut crate::startup::globals_retired::last_cursormoved_win)
                .cast::<*mut core::ffi::c_void>() = *b.current_window;
            *(&raw mut crate::startup::globals_retired::last_cursormoved)
                .cast::<crate::value::mbyte::Position>() = *cursor(e);
        }
        for index in 0..2 {
            if ready
                && t.has_event(h.events[index + 1])
                && *buffer(e).add(h.ticks[index]).cast::<i64>()
                    != *buffer(e).add(c.changed_tick_offset).cast::<i64>()
                && complete.popup_visible() == (index == 1)
            {
                let tick = *buffer(e).add(c.changed_tick_offset).cast::<i64>();
                let mut saved = MaybeUninit::<AutoCommandSave>::uninit();
                h.prepare(saved.as_mut_ptr(), buffer(e).cast());
                c.autocommands(
                    h.events[index + 1],
                    ptr::null_mut(),
                    ptr::null_mut(),
                    false,
                    buffer(e).cast(),
                );
                h.restore(saved.as_mut_ptr());
                *buffer(e).add(h.ticks[index]).cast::<i64>() =
                    *buffer(e).add(c.changed_tick_offset).cast::<i64>();
                if tick != *buffer(e).add(c.changed_tick_offset).cast::<i64>() {
                    let line = (*cursor(e)).line;
                    crate::storage::undo::reovim_undo_save_current(
                        line,
                        line + 1,
                        (&raw const crate::storage::undo::retired::reovim_storage_undo_host)
                            .cast::<crate::storage::undo::UndoHost>(),
                    );
                }
            }
        }
        if ready {
            h.scrolled_resized();
        }
        if ready
            && t.has_event(h.events[3])
            && *buffer(e).add(h.invalid).cast::<bool>()
            && !complete.popup_visible()
        {
            c.autocommands(
                h.events[3],
                ptr::null_mut(),
                ptr::null_mut(),
                false,
                buffer(e).cast(),
            );
            *buffer(e).add(h.invalid).cast::<bool>() = false;
        }
        crate::input::state::reovim_may_trigger_safestate(
            ready
                && !crate::input::complete::tail::reovim_ins_compl_active(
                    (&raw const crate::input::complete::retired::reovim_complete_host)
                        .cast::<crate::input::complete::CompleteHost>(),
                )
                && !complete.popup_visible(),
            b.state,
        );
        h.clear_popup();
        h.cursor_info(false);
        if *h.needed != 0 {
            h.screen();
        } else {
            h.status();
            if *h.command_flags[0] || *h.command_flags[1] || *h.command_flags[2] {
                c.show_mode();
            }
        }
        c.set_cursor();
        *(&raw mut crate::startup::globals_retired::emsg_on_display).cast::<bool>() = false;
    }
}

impl RedrawHost {
    #[inline]
    pub(crate) unsafe fn cursor_want(&self) {
        unsafe {
            let e = &*(*(*(*(*(&raw const crate::input::edit::retired::reovim_insert_text_host)
                .cast::<crate::input::edit::text::InsertTextHost>())
            .controller)
                .lifecycle)
                .arrow)
                .edit;
            let v = super::viewport(e);
            crate::cursor::viewport::reovim_update_curswant(v)
        }
    }
}
