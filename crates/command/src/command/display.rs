//! Ex display and insertion-mode controllers keep Native redraw/state callback order.
use super::ranges::Exarg;
use crate::value::mbyte::Position;
use core::{ffi::c_void, ptr};

#[inline(always)]
pub(crate) fn offsets() -> *const usize {
    super::ex_docmd_retired::reovim_ex_display_offsets.as_ptr()
}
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
pub(crate) fn restart() -> *mut i32 {
    crate::startup::globals_retired::restart_edit
        .get()
        .cast::<i32>()
}
#[inline(always)]
pub(crate) fn stop_insert() -> *mut bool {
    crate::startup::globals_retired::stop_insert_mode
        .get()
        .cast::<bool>()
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
pub(crate) fn disabled() -> *mut i32 {
    crate::startup::globals_retired::RedrawingDisabled
        .get()
        .cast::<i32>()
}
#[inline(always)]
pub(crate) fn lazy() -> *mut i32 {
    crate::startup::globals_retired::p_lz.get().cast::<i32>()
}
#[inline(always)]
pub(crate) fn must_redraw() -> *mut i32 {
    crate::startup::globals_retired::must_redraw
        .get()
        .cast::<i32>()
}
#[inline(always)]
pub(crate) fn redraw_command() -> *mut bool {
    crate::startup::globals_retired::redraw_cmdline
        .get()
        .cast::<bool>()
}
#[inline(always)]
pub(crate) fn need_title() -> *const bool {
    crate::startup::globals_retired::need_maketitle
        .get()
        .cast_const()
        .cast::<bool>()
}
#[inline(always)]
pub(crate) fn message_output() -> *mut bool {
    crate::startup::globals_retired::msg_didout
        .get()
        .cast::<bool>()
}
#[inline(always)]
pub(crate) fn message_column() -> *mut i32 {
    crate::startup::globals_retired::msg_col.get().cast::<i32>()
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
pub(crate) unsafe fn check_cursor(wp: *mut c_void) {
    unsafe { crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor(wp.cast()) }
}
unsafe fn field<T>(p: *mut c_void, i: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(*self::offsets().add(i)).cast() }
}
unsafe fn window() -> *mut c_void {
    unsafe { *super::ranges::window() }
}
unsafe fn id(i: usize) -> i32 {
    unsafe { *self::ids().add(i) }
}
/// # Safety
/// Current window and insertion globals are reread after Native callbacks.
pub unsafe extern "C-unwind" fn reovim_ex_startinsert(e: *mut Exarg) {
    unsafe {
        if (*e).forceit != 0 {
            let p = field::<Position>(window(), 0);
            if (*p).line == 0 {
                (*p).line = 1;
            }
            super::ex_docmd_retired::set_cursor_for_append_to_line();
        }
        if *self::state() & self::insert_mode() != 0 {
            return;
        }
        *self::restart() = if (*e).cmdidx == id(0) {
            i32::from(b'a')
        } else if (*e).cmdidx == id(1) {
            i32::from(b'R')
        } else {
            i32::from(b'V')
        };
        if (*e).forceit == 0 {
            if (*e).cmdidx == id(0) {
                *self::restart() = i32::from(b'i');
            }
            *field::<i32>(window(), 1) = 0;
        }
        if *self::visual() {
            crate::upcalls_l6_screen::reovim_upcall_l6s_showmode();
        }
    }
}
/// # Safety
/// Native insertion globals and mode-clearing callback remain live.
pub unsafe extern "C" fn reovim_ex_stopinsert(_e: *mut Exarg) {
    unsafe {
        *self::restart() = 0;
        *self::stop_insert() = true;
        super::ex_docmd_retired::clearmode();
    }
}
/// # Safety
/// Redraw globals are restored after screen/title services using original snapshot semantics.
pub unsafe extern "C-unwind" fn reovim_ex_redraw(e: *mut Exarg) {
    unsafe {
        if *self::preview() {
            return;
        }
        let disabled = *self::disabled();
        let lazy = *self::lazy();
        *self::disabled() = 0;
        *self::lazy() = 0;
        super::ex_docmd_retired::validate_cursor(window());
        super::ex_docmd_retired::update_topline(window());
        if (*e).forceit != 0 {
            crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later(id(3));
            *self::redraw_command() = true;
        } else if *self::visual() {
            super::ex_docmd_retired::redraw_curbuf_later(id(4));
        }
        crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen();
        if *self::need_title() {
            super::ex_docmd_retired::maketitle();
        }
        *self::disabled() = disabled;
        *self::lazy() = lazy;
        *self::message_output() = false;
        *self::message_column() = 0;
        *self::wait_return() = false;
        crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
    }
}
/// # Safety
/// Native display state is borrowed and restored across redraw callbacks.
pub unsafe extern "C-unwind" fn reovim_ex_redrawstatus(e: *mut Exarg) {
    unsafe {
        if *self::preview() {
            return;
        }
        let disabled = *self::disabled();
        let lazy = *self::lazy();
        if (*e).forceit != 0 {
            crate::upcalls_l6_screen::reovim_upcall_l6s_status_redraw_all();
        } else {
            super::ex_docmd_retired::status_redraw_curbuf();
        }
        *self::disabled() = 0;
        *self::lazy() = 0;
        if *self::state() & self::command_mode() != 0 {
            crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_statuslines();
        } else {
            if *self::visual() {
                super::ex_docmd_retired::redraw_curbuf_later(id(4));
            }
            crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen();
        }
        *self::disabled() = disabled;
        *self::lazy() = lazy;
        crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
    }
}
/// # Safety
/// Native disabled/lazy globals are restored after tabline drawing.
pub unsafe extern "C-unwind" fn reovim_ex_redrawtabline(_e: *mut Exarg) {
    unsafe {
        let disabled = *self::disabled();
        let lazy = *self::lazy();
        *self::disabled() = 0;
        *self::lazy() = 0;
        super::ex_docmd_retired::draw_tabline();
        *self::disabled() = disabled;
        *self::lazy() = lazy;
        crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
    }
}
/// # Safety
/// Exarg and display callbacks follow Native :mode behavior.
pub unsafe extern "C-unwind" fn reovim_ex_mode(e: *mut Exarg) {
    unsafe {
        if *(*e).arg == 0 {
            *self::must_redraw() = id(2);
            reovim_ex_redraw(e);
        } else {
            crate::message::emsg(c"E359: Screen mode setting not supported".as_ptr().cast());
        }
    }
}
/// # Safety
/// Current window is reacquired after cursor/topline callbacks.
pub unsafe extern "C" fn reovim_update_topline_cursor() {
    unsafe {
        self::check_cursor(window());
        super::ex_docmd_retired::update_topline(window());
        if *field::<i32>(window(), 2) == 0 {
            super::ex_docmd_retired::validate_cursor(window());
        }
        super::ex_docmd_retired::update_curswant();
    }
}
/// # Safety
/// Exiting state and Native Vim variable string callback follow original contracts.
pub unsafe extern "C" fn reovim_not_exiting(saved: bool) {
    unsafe {
        *self::exiting() = saved;
        crate::value::expression::evaluator::direct::set_vim_var_string(id(5), ptr::null(), -1);
    }
}
