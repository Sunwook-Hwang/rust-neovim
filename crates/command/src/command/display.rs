//! Ex display and insertion-mode controllers keep Native redraw/state callback order.
use super::ranges::Exarg;
use crate::value::mbyte::Position;
use crate::{upcalls_ui as ui, value::window::host::curwin_live_mut};
use core::{ffi::c_void, ptr};
use reovim_features::ex_command::ExCommand;
use reovim_state::typed_refs::win;

#[inline(always)]
pub(crate) fn ids() -> *const i32 {
    super::ex_docmd_retired::reovim_ex_display_ids.as_ptr()
}
#[inline(always)]
pub(crate) fn state() -> i32 {
    crate::startup::globals_retired::State.int(0)
}
#[inline(always)]
pub(crate) fn insert_mode() -> i32 {
    16
}
#[inline(always)]
pub(crate) fn command_mode() -> i32 {
    8
}
#[inline(always)]
pub(crate) fn preview() -> bool {
    crate::startup::globals_retired::cmdpreview.flag(0)
}
#[inline(always)]
pub(crate) fn lazy() -> i32 {
    crate::startup::globals_retired::p_lz.int(0)
}
#[inline(always)]
pub(crate) fn set_lazy(value: i32) {
    crate::startup::globals_retired::p_lz.set_int(0, value);
}
#[inline(always)]
pub(crate) fn check_cursor(wp: *mut c_void) {
    // SAFETY: `wp` is a live `win_T*` on the editor main thread.
    unsafe { crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor(wp.cast()) }
}
use super::ranges::cur_window as window;
fn id(i: usize) -> i32 {
    super::ex_docmd_retired::reovim_ex_display_ids[i]
}
pub(crate) fn reovim_ex_startinsert(e: &mut ExCommand<'_>) {
    if e.forceit != 0 {
        let mut win = curwin_live_mut().expect("curwin is non-null");
        let mut cursor = win.read(win::CURSOR);
        if cursor.line == 0 {
            cursor.line = 1;
            win.write(win::CURSOR, cursor);
        }
        // SAFETY: The cursor of the current window is on a line.
        unsafe { super::ex_docmd_retired::set_cursor_for_append_to_line() };
    }
    if self::state() & self::insert_mode() != 0 {
        return;
    }
    let key = if e.cmdidx == id(0) {
        if e.forceit != 0 { b'a' } else { b'i' }
    } else if e.cmdidx == id(1) {
        b'R'
    } else {
        b'V'
    };
    reovim_base::editor_globals::set_restart_edit(i32::from(key));
    if e.forceit == 0 {
        curwin_live_mut()
            .expect("curwin is non-null")
            .write(win::CURSWANT, 0);
    }
    if reovim_base::editor_globals::visual_active() {
        ui::reovim_upcall_l6s_showmode();
    }
}
pub(crate) fn reovim_ex_stopinsert(_e: &mut ExCommand<'_>) {
    reovim_base::editor_globals::set_restart_edit(0);
    reovim_base::editor_globals::set_stop_insert_mode(true);
    ui::reovim_upcall_l6s_clearmode();
}
/// Runs `redraw` with redrawing allowed: 'lazyredraw' and the redraw lock are off until it ends.
fn with_redrawing(redraw: impl FnOnce()) {
    let disabled = reovim_base::editor_globals::redrawing_disabled();
    let lazy = self::lazy();
    reovim_base::editor_globals::set_redrawing_disabled(0);
    self::set_lazy(0);
    redraw();
    reovim_base::editor_globals::set_redrawing_disabled(disabled);
    self::set_lazy(lazy);
}
pub(crate) fn reovim_ex_redraw(e: &mut ExCommand<'_>) {
    if self::preview() {
        return;
    }
    with_redrawing(|| {
        // SAFETY: The current window is live.
        unsafe {
            super::ex_docmd_retired::validate_cursor(window());
            super::ex_docmd_retired::update_topline(window());
        }
        if e.forceit != 0 {
            ui::reovim_upcall_l6s_redraw_all_later(id(3));
            reovim_base::editor_globals::set_redraw_cmdline(true);
        } else if reovim_base::editor_globals::visual_active() {
            ui::reovim_upcall_l6s_redraw_curbuf_later(id(4));
        }
        ui::reovim_upcall_l6s_update_screen();
        if reovim_base::editor_globals::need_maketitle() != 0 {
            crate::value::window::frame::maketitle();
        }
    });
    reovim_base::editor_globals::set_msg_didout(false);
    reovim_base::editor_globals::set_msg_col(0);
    reovim_base::editor_globals::set_need_wait_return(false);
    ui::reovim_upcall_l6u_flush();
}
pub(crate) fn reovim_ex_redrawstatus(e: &mut ExCommand<'_>) {
    if self::preview() {
        return;
    }
    if e.forceit != 0 {
        ui::reovim_upcall_l6s_status_redraw_all();
    } else {
        ui::reovim_upcall_l6s_status_redraw_curbuf();
    }
    with_redrawing(|| {
        if self::state() & self::command_mode() != 0 {
            ui::reovim_upcall_l6s_redraw_statuslines();
        } else {
            if reovim_base::editor_globals::visual_active() {
                ui::reovim_upcall_l6s_redraw_curbuf_later(id(4));
            }
            ui::reovim_upcall_l6s_update_screen();
        }
    });
    ui::reovim_upcall_l6u_flush();
}
pub(crate) fn reovim_ex_redrawtabline(_e: &mut ExCommand<'_>) {
    with_redrawing(|| {
        // SAFETY: Drawing the tab line needs only the editor main thread.
        unsafe { super::ex_docmd_retired::draw_tabline() };
    });
    ui::reovim_upcall_l6u_flush();
}
pub(crate) fn reovim_ex_mode(e: &mut ExCommand<'_>) {
    if e.arg().is_empty() {
        reovim_base::editor_globals::set_must_redraw(id(2));
        reovim_ex_redraw(e);
    } else {
        crate::message::emsg_cstr(c"E359: Screen mode setting not supported");
    }
}
/// # Safety
/// Current window is reacquired after cursor/topline callbacks.
pub unsafe extern "C" fn reovim_update_topline_cursor() {
    // SAFETY: Main-thread `curwin` is live across cursor and topline callbacks.
    unsafe {
        self::check_cursor(window());
        super::ex_docmd_retired::update_topline(window());
        if crate::command::ranges::live_window().read(reovim_state::typed_refs::win::WRAP) == 0 {
            super::ex_docmd_retired::validate_cursor(window());
        }
        super::ex_docmd_retired::update_curswant();
    }
}
/// # Safety
/// Exiting state and Native Vim variable string callback follow original contracts.
pub fn reovim_not_exiting(saved: bool) {
    // SAFETY: Main-thread exiting flag and v:dying variable are initialized.
    unsafe {
        reovim_base::editor_globals::set_exiting(saved);
        crate::value::expression::evaluator::direct::set_vim_var_string(id(5), ptr::null(), -1);
    }
}
