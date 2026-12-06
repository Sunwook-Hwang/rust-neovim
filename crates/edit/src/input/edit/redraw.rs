//! Insert redraw dispatch preserves autocommand state changes and viewport-owner services.
use super::{buffer, cursor};
use crate::value::expression::evaluator::AutoCommandSave;
use core::{ffi::c_void, mem::MaybeUninit, ptr};
/// Every former `RedrawHost` field is a constant or a direct reference now; the type stays as an
/// address token because exports and other hosts still pass `&RedrawHost` pointers.
/// `offsetof(buf_T,b_changed_invalid)`.
pub(crate) const INVALID: usize = 212;
pub(crate) const TICKS: [usize; 2] = [256, 264];
pub(crate) const EVENTS: [i32; 4] = [41, 125, 126, 8];
#[inline]
pub(crate) unsafe fn prepare(save: *mut AutoCommandSave, buf: *mut c_void) {
    unsafe { crate::autocmd::context::reovim_autocmd_prepare(save.cast(), buf) }
}
#[inline]
pub(crate) unsafe fn restore(save: *mut AutoCommandSave) {
    unsafe { crate::autocmd::context::reovim_autocmd_restore(save.cast()) }
}
pub(crate) use crate::value::window::reovim_may_trigger_win_scrolled_resized as scrolled_resized;

pub(crate) use crate::upcalls_l6_grid::reovim_upcall_l6g_pum_check_clear as clear_popup;
pub(crate) use crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_statuslines as status;
pub(crate) use crate::upcalls_l6_screen::reovim_upcall_l6s_show_cursor_info_later as cursor_info;
pub(crate) use crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen as screen;
pub(crate) use crate::upcalls_l6_ui::reovim_upcall_l6u_syn_present as syntax;

/// # Safety
/// Native insert buffers, event state and current-window services obey redraw reentry contracts.
pub unsafe extern "C" fn reovim_ins_redraw(ready: bool) {
    unsafe {
        if crate::input::buffer::reovim_char_avail() {
            return;
        }
        let position = *cursor();
        let last = *crate::startup::globals_retired::last_cursormoved
            .get()
            .cast::<crate::value::mbyte::Position>();
        if ready
            && crate::input::edit::text::has_event(EVENTS[0])
            && (*crate::startup::globals_retired::last_cursormoved_win
                .get()
                .cast::<*mut core::ffi::c_void>()
                != *crate::input::buffer::buffer_hf::current_window()
                || last.line != position.line
                || last.col != position.col
                || last.extra != position.extra)
            && !crate::input::complete::host::popup_visible()
        {
            if syntax(*crate::input::buffer::buffer_hf::current_window())
                && *(crate::startup::globals_retired::must_redraw
                    .get()
                    .cast_const()
                    .cast::<i32>())
                    != 0
            {
                screen();
            }
            cursor_want();
            super::controller::reovim_ins_apply_autocmds(EVENTS[0]);
            *crate::startup::globals_retired::last_cursormoved_win
                .get()
                .cast::<*mut core::ffi::c_void>() =
                *crate::input::buffer::buffer_hf::current_window();
            *crate::startup::globals_retired::last_cursormoved
                .get()
                .cast::<crate::value::mbyte::Position>() = *cursor();
        }
        for index in 0..2 {
            if ready
                && crate::input::edit::text::has_event(EVENTS[index + 1])
                && *buffer().add(TICKS[index]).cast::<i64>()
                    != *buffer()
                        .add(crate::input::edit::controller::CHANGED_TICK_OFFSET)
                        .cast::<i64>()
                && crate::input::complete::host::popup_visible() == (index == 1)
            {
                let tick = *buffer()
                    .add(crate::input::edit::controller::CHANGED_TICK_OFFSET)
                    .cast::<i64>();
                let mut saved = MaybeUninit::<AutoCommandSave>::uninit();
                prepare(saved.as_mut_ptr(), buffer().cast());
                crate::input::edit::controller::autocommands(
                    EVENTS[index + 1],
                    ptr::null_mut(),
                    ptr::null_mut(),
                    false,
                    buffer().cast(),
                );
                restore(saved.as_mut_ptr());
                *buffer().add(TICKS[index]).cast::<i64>() = *buffer()
                    .add(crate::input::edit::controller::CHANGED_TICK_OFFSET)
                    .cast::<i64>();
                if tick
                    != *buffer()
                        .add(crate::input::edit::controller::CHANGED_TICK_OFFSET)
                        .cast::<i64>()
                {
                    let line = (*cursor()).line;
                    crate::storage::undo::reovim_undo_save_current(line, line + 1);
                }
            }
        }
        if ready {
            scrolled_resized();
        }
        if ready
            && crate::input::edit::text::has_event(EVENTS[3])
            && *buffer().add(INVALID).cast::<bool>()
            && !crate::input::complete::host::popup_visible()
        {
            crate::input::edit::controller::autocommands(
                EVENTS[3],
                ptr::null_mut(),
                ptr::null_mut(),
                false,
                buffer().cast(),
            );
            *buffer().add(INVALID).cast::<bool>() = false;
        }
        crate::input::state::reovim_may_trigger_safestate(
            ready
                && !crate::input::complete::tail::reovim_ins_compl_active()
                && !crate::input::complete::host::popup_visible(),
        );
        clear_popup();
        cursor_info(false);
        if *(crate::startup::globals_retired::must_redraw
            .get()
            .cast_const()
            .cast::<i32>())
            != 0
        {
            screen();
        } else {
            status();
            if *([
                crate::startup::globals_retired::clear_cmdline
                    .get()
                    .cast_const()
                    .cast::<bool>(),
                crate::startup::globals_retired::redraw_cmdline
                    .get()
                    .cast_const()
                    .cast::<bool>(),
                crate::startup::globals_retired::redraw_mode
                    .get()
                    .cast_const()
                    .cast::<bool>(),
            ])[0]
                || *([
                    crate::startup::globals_retired::clear_cmdline
                        .get()
                        .cast_const()
                        .cast::<bool>(),
                    crate::startup::globals_retired::redraw_cmdline
                        .get()
                        .cast_const()
                        .cast::<bool>(),
                    crate::startup::globals_retired::redraw_mode
                        .get()
                        .cast_const()
                        .cast::<bool>(),
                ])[1]
                || *([
                    crate::startup::globals_retired::clear_cmdline
                        .get()
                        .cast_const()
                        .cast::<bool>(),
                    crate::startup::globals_retired::redraw_cmdline
                        .get()
                        .cast_const()
                        .cast::<bool>(),
                    crate::startup::globals_retired::redraw_mode
                        .get()
                        .cast_const()
                        .cast::<bool>(),
                ])[2]
            {
                crate::input::edit::controller::show_mode();
            }
        }
        crate::input::edit::controller::set_cursor();
        *crate::startup::globals_retired::emsg_on_display
            .get()
            .cast::<bool>() = false;
    }
}

pub(crate) use crate::cursor::viewport::reovim_update_curswant as cursor_want;
