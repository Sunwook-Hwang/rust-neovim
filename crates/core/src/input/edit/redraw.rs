//! Insert redraw dispatch preserves autocommand state changes and viewport-owner services.
use super::{buffer, cursor};
use crate::value::expression::evaluator::AutoCommandSave;
use core::{ffi::c_void, mem::MaybeUninit, ptr};
/// Every former `RedrawHost` field is a constant or a direct reference now; the type stays as an
/// address token because exports and other hosts still pass `&RedrawHost` pointers.
pub type RedrawHost = u8;
/// `offsetof(buf_T,b_changed_invalid)`.
pub(crate) const INVALID: usize = 212;
pub(crate) const TICKS: [usize; 2] = [256, 264];
pub(crate) const EVENTS: [i32; 4] = [41, 125, 126, 8];
#[inline]
pub(crate) unsafe fn prepare(save: *mut AutoCommandSave, buf: *mut c_void) {
    unsafe {
        crate::autocmd::context::reovim_autocmd_prepare(
            save.cast(),
            buf,
            crate::host_tables::autocmd_context(),
        )
    }
}
#[inline]
pub(crate) unsafe fn restore(save: *mut AutoCommandSave) {
    unsafe {
        crate::autocmd::context::reovim_autocmd_restore(
            save.cast(),
            crate::host_tables::autocmd_context(),
        )
    }
}
#[inline]
pub(crate) unsafe fn scrolled_resized() {
    unsafe {
        let m = super::messages(&crate::input::edit::retired::reovim_edit_host);
        crate::value::window::reovim_may_trigger_win_scrolled_resized(
            (&raw const crate::value::window::eval_retired::REOVIM_WINDOW_HOST)
                .cast::<crate::value::window::WindowHost>(),
        )
    }
}

#[inline]
pub(crate) unsafe fn syntax(window: *mut c_void) -> bool {
    unsafe {
        let m = super::messages(&crate::input::edit::retired::reovim_edit_host);
        crate::syntax::reovim_syntax_present(window, &raw const crate::syntax::reovim_syntax_host)
    }
}
#[inline]
pub(crate) unsafe fn screen() -> i32 {
    unsafe {
        let m = super::messages(&crate::input::edit::retired::reovim_edit_host);
        crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen()
    }
}
#[inline]
pub(crate) unsafe fn clear_popup() {
    unsafe { crate::upcalls_l6_grid::reovim_upcall_l6g_pum_check_clear() }
}
#[inline]
pub(crate) unsafe fn cursor_info(force: bool) {
    unsafe {
        let m = super::messages(&crate::input::edit::retired::reovim_edit_host);
        crate::upcalls_l6_screen::reovim_upcall_l6s_show_cursor_info_later(force)
    }
}
#[inline]
pub(crate) unsafe fn status() {
    unsafe {
        let m = super::messages(&crate::input::edit::retired::reovim_edit_host);
        crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_statuslines()
    }
}

/// # Safety
/// Native insert buffers, event state and current-window services obey redraw reentry contracts.
pub unsafe extern "C" fn reovim_ins_redraw(ready: bool, _host: *const RedrawHost) {
    unsafe {
        let c = &crate::input::edit::retired::reovim_insert_controller_host;
        let e = &crate::input::edit::retired::reovim_edit_host;
        let b = &*crate::input::edit::edit_hf::buffers();
        let complete = &*(&raw const crate::input::complete::retired::reovim_complete_host)
            .cast::<crate::input::complete::CompleteHost>();
        if crate::input::buffer::reovim_char_avail(b) {
            return;
        }
        let position = *cursor(e);
        let last = *(&raw mut crate::startup::globals_retired::last_cursormoved)
            .cast::<crate::value::mbyte::Position>();
        if ready
            && crate::input::edit::text::has_event(EVENTS[0])
            && (*(&raw mut crate::startup::globals_retired::last_cursormoved_win)
                .cast::<*mut core::ffi::c_void>()
                != *crate::input::buffer::buffer_hf::current_window()
                || last.line != position.line
                || last.col != position.col
                || last.extra != position.extra)
            && !complete.popup_visible()
        {
            if syntax(*crate::input::buffer::buffer_hf::current_window())
                && *((&raw const crate::startup::globals_retired::must_redraw).cast::<i32>()) != 0
            {
                screen();
            }
            cursor_want();
            super::controller::reovim_ins_apply_autocmds(EVENTS[0], c);
            *(&raw mut crate::startup::globals_retired::last_cursormoved_win)
                .cast::<*mut core::ffi::c_void>() =
                *crate::input::buffer::buffer_hf::current_window();
            *(&raw mut crate::startup::globals_retired::last_cursormoved)
                .cast::<crate::value::mbyte::Position>() = *cursor(e);
        }
        for index in 0..2 {
            if ready
                && crate::input::edit::text::has_event(EVENTS[index + 1])
                && *buffer(e).add(TICKS[index]).cast::<i64>()
                    != *buffer(e)
                        .add(crate::input::edit::controller::CHANGED_TICK_OFFSET)
                        .cast::<i64>()
                && complete.popup_visible() == (index == 1)
            {
                let tick = *buffer(e)
                    .add(crate::input::edit::controller::CHANGED_TICK_OFFSET)
                    .cast::<i64>();
                let mut saved = MaybeUninit::<AutoCommandSave>::uninit();
                prepare(saved.as_mut_ptr(), buffer(e).cast());
                crate::input::edit::controller::autocommands(
                    EVENTS[index + 1],
                    ptr::null_mut(),
                    ptr::null_mut(),
                    false,
                    buffer(e).cast(),
                );
                restore(saved.as_mut_ptr());
                *buffer(e).add(TICKS[index]).cast::<i64>() = *buffer(e)
                    .add(crate::input::edit::controller::CHANGED_TICK_OFFSET)
                    .cast::<i64>();
                if tick
                    != *buffer(e)
                        .add(crate::input::edit::controller::CHANGED_TICK_OFFSET)
                        .cast::<i64>()
                {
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
            scrolled_resized();
        }
        if ready
            && crate::input::edit::text::has_event(EVENTS[3])
            && *buffer(e).add(INVALID).cast::<bool>()
            && !complete.popup_visible()
        {
            crate::input::edit::controller::autocommands(
                EVENTS[3],
                ptr::null_mut(),
                ptr::null_mut(),
                false,
                buffer(e).cast(),
            );
            *buffer(e).add(INVALID).cast::<bool>() = false;
        }
        crate::input::state::reovim_may_trigger_safestate(
            ready
                && !crate::input::complete::tail::reovim_ins_compl_active(
                    (&raw const crate::input::complete::retired::reovim_complete_host)
                        .cast::<crate::input::complete::CompleteHost>(),
                )
                && !complete.popup_visible(),
            crate::input::buffer::buffer_hf::state(),
        );
        clear_popup();
        cursor_info(false);
        if *((&raw const crate::startup::globals_retired::must_redraw).cast::<i32>()) != 0 {
            screen();
        } else {
            status();
            if *([
                (&raw const crate::startup::globals_retired::clear_cmdline).cast::<bool>(),
                (&raw const crate::startup::globals_retired::redraw_cmdline).cast::<bool>(),
                (&raw const crate::startup::globals_retired::redraw_mode).cast::<bool>(),
            ])[0]
                || *([
                    (&raw const crate::startup::globals_retired::clear_cmdline).cast::<bool>(),
                    (&raw const crate::startup::globals_retired::redraw_cmdline).cast::<bool>(),
                    (&raw const crate::startup::globals_retired::redraw_mode).cast::<bool>(),
                ])[1]
                || *([
                    (&raw const crate::startup::globals_retired::clear_cmdline).cast::<bool>(),
                    (&raw const crate::startup::globals_retired::redraw_cmdline).cast::<bool>(),
                    (&raw const crate::startup::globals_retired::redraw_mode).cast::<bool>(),
                ])[2]
            {
                crate::input::edit::controller::show_mode();
            }
        }
        crate::input::edit::controller::set_cursor();
        *(&raw mut crate::startup::globals_retired::emsg_on_display).cast::<bool>() = false;
    }
}

#[inline]
pub(crate) unsafe fn cursor_want() {
    unsafe {
        let e = &crate::input::edit::retired::reovim_edit_host;
        let v = super::viewport(e);
        crate::cursor::viewport::reovim_update_curswant(v)
    }
}
