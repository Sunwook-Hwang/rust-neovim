//! Ex display and insertion-mode controllers keep Native redraw/state callback order.
use super::ranges::Exarg;
use crate::value::mbyte::Position;
use core::{ffi::c_void, ptr};

#[inline(always)]
pub(crate) fn ids() -> *const i32 {
    super::ex_docmd_retired::reovim_ex_display_ids.as_ptr()
}
#[inline(always)]
pub(crate) fn state() -> *const i32 {
    crate::startup::globals_retired::State
        .get()
        .cast_const()
        .cast::<i32>()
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
pub(crate) fn visual() -> *const bool {
    crate::startup::globals_retired::VIsual_active
        .get()
        .cast_const()
        .cast::<bool>()
}
#[inline(always)]
pub(crate) fn preview() -> *const bool {
    crate::startup::globals_retired::cmdpreview
        .get()
        .cast_const()
        .cast::<bool>()
}
#[inline(always)]
pub(crate) fn lazy() -> *mut i32 {
    crate::startup::globals_retired::p_lz.get().cast::<i32>()
}
#[inline(always)]
pub(crate) fn wait_return() -> *mut bool {
    crate::startup::globals_retired::need_wait_return
        .get()
        .cast::<bool>()
}
#[inline(always)]
pub(crate) fn exiting() -> *mut bool {
    crate::startup::globals_retired::exiting
        .get()
        .cast::<bool>()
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
pub(crate) extern "C-unwind" fn reovim_ex_startinsert(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        if (*e).forceit != 0 {
            let p = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window())
                .field(reovim_state::typed_refs::win::CURSOR)
                .cast::<Position>();
            if (*p).line == 0 {
                (*p).line = 1;
            }
            super::ex_docmd_retired::set_cursor_for_append_to_line();
        }
        if *self::state() & self::insert_mode() != 0 {
            return;
        }
        reovim_base::editor_globals::set_restart_edit(if (*e).cmdidx == id(0) {
            i32::from(b'a')
        } else if (*e).cmdidx == id(1) {
            i32::from(b'R')
        } else {
            i32::from(b'V')
        });
        if (*e).forceit == 0 {
            if (*e).cmdidx == id(0) {
                reovim_base::editor_globals::set_restart_edit(i32::from(b'i'));
            }
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(window())
                .write(reovim_state::typed_refs::win::CURSWANT, 0);
        }
        if *self::visual() {
            crate::upcalls_l6_screen::reovim_upcall_l6s_showmode();
        }
    }
}
pub(crate) extern "C" fn reovim_ex_stopinsert(_e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        reovim_base::editor_globals::set_restart_edit(0);
        reovim_base::editor_globals::set_stop_insert_mode(true);
        super::ex_docmd_retired::clearmode();
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_redraw(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        if *self::preview() {
            return;
        }
        let disabled = reovim_base::editor_globals::redrawing_disabled();
        let lazy = *self::lazy();
        reovim_base::editor_globals::set_redrawing_disabled(0);
        *self::lazy() = 0;
        super::ex_docmd_retired::validate_cursor(window());
        super::ex_docmd_retired::update_topline(window());
        if (*e).forceit != 0 {
            crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later(id(3));
            reovim_base::editor_globals::set_redraw_cmdline(true);
        } else if *self::visual() {
            super::ex_docmd_retired::redraw_curbuf_later(id(4));
        }
        crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen();
        if reovim_base::editor_globals::need_maketitle() != 0 {
            super::ex_docmd_retired::maketitle();
        }
        reovim_base::editor_globals::set_redrawing_disabled(disabled);
        *self::lazy() = lazy;
        reovim_base::editor_globals::set_msg_didout(false);
        reovim_base::editor_globals::set_msg_col(0);
        *self::wait_return() = false;
        crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_redrawstatus(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        if *self::preview() {
            return;
        }
        let disabled = reovim_base::editor_globals::redrawing_disabled();
        let lazy = *self::lazy();
        if (*e).forceit != 0 {
            crate::upcalls_l6_screen::reovim_upcall_l6s_status_redraw_all();
        } else {
            super::ex_docmd_retired::status_redraw_curbuf();
        }
        reovim_base::editor_globals::set_redrawing_disabled(0);
        *self::lazy() = 0;
        if *self::state() & self::command_mode() != 0 {
            crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_statuslines();
        } else {
            if *self::visual() {
                super::ex_docmd_retired::redraw_curbuf_later(id(4));
            }
            crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen();
        }
        reovim_base::editor_globals::set_redrawing_disabled(disabled);
        *self::lazy() = lazy;
        crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_redrawtabline(_e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        let disabled = reovim_base::editor_globals::redrawing_disabled();
        let lazy = *self::lazy();
        reovim_base::editor_globals::set_redrawing_disabled(0);
        *self::lazy() = 0;
        super::ex_docmd_retired::draw_tabline();
        reovim_base::editor_globals::set_redrawing_disabled(disabled);
        *self::lazy() = lazy;
        crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
    }
}
pub(crate) extern "C-unwind" fn reovim_ex_mode(e: *mut Exarg) {
    // SAFETY: Ex command dispatch passes a live `Exarg*` on the editor main thread.
    unsafe {
        if *(*e).arg == 0 {
            reovim_base::editor_globals::set_must_redraw(id(2));
            reovim_ex_redraw(e);
        } else {
            crate::message::emsg(c"E359: Screen mode setting not supported".as_ptr().cast());
        }
    }
}
/// # Safety
/// Current window is reacquired after cursor/topline callbacks.
pub unsafe extern "C" fn reovim_update_topline_cursor() {
    // SAFETY: Main-thread `curwin` is live across cursor and topline callbacks.
    unsafe {
        self::check_cursor(window());
        super::ex_docmd_retired::update_topline(window());
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(window())
            .read(reovim_state::typed_refs::win::WRAP)
            == 0
        {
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
        *self::exiting() = saved;
        crate::value::expression::evaluator::direct::set_vim_var_string(id(5), ptr::null(), -1);
    }
}
