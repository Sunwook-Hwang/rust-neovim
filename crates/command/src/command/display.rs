//! Ex display and insertion-mode controllers keep Native redraw/state callback order.
use super::ranges::{Exarg, RangeHost};
use crate::value::mbyte::Position;
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct DisplayHost(pub u8);
impl DisplayHost {
    #[inline(always)]
    pub(crate) fn range(&self) -> *const RangeHost {
        &raw const super::ex_docmd_retired::reovim_ex_range_host
    }
    #[inline(always)]
    pub(crate) fn offsets(&self) -> *const usize {
        super::ex_docmd_retired::reovim_ex_display_offsets.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn ids(&self) -> *const i32 {
        super::ex_docmd_retired::reovim_ex_display_ids.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn state(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::State).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn insert_mode(&self) -> i32 {
        16
    }
    #[inline(always)]
    pub(crate) fn command_mode(&self) -> i32 {
        8
    }
    #[inline(always)]
    pub(crate) fn restart(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::restart_edit).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn stop_insert(&self) -> *mut bool {
        (&raw mut crate::startup::globals_retired::stop_insert_mode).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn visual(&self) -> *const bool {
        (&raw const crate::startup::globals_retired::VIsual_active).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn preview(&self) -> *const bool {
        (&raw const crate::startup::globals_retired::cmdpreview).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn disabled(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::RedrawingDisabled).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn lazy(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::p_lz).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn must_redraw(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::must_redraw).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn redraw_command(&self) -> *mut bool {
        (&raw mut crate::startup::globals_retired::redraw_cmdline).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn need_title(&self) -> *const bool {
        (&raw const crate::startup::globals_retired::need_maketitle).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn message_output(&self) -> *mut bool {
        (&raw mut crate::startup::globals_retired::msg_didout).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn message_column(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::msg_col).cast::<i32>()
    }
    #[inline(always)]
    pub(crate) fn wait_return(&self) -> *mut bool {
        (&raw mut crate::startup::globals_retired::need_wait_return).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) fn exiting(&self) -> *mut bool {
        (&raw mut crate::startup::globals_retired::exiting).cast::<bool>()
    }
    #[inline(always)]
    pub(crate) unsafe fn check_cursor(&self, wp: *mut c_void) {
        unsafe { crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor(wp.cast()) }
    }
}
unsafe fn field<T>(p: *mut c_void, i: usize, h: &DisplayHost) -> *mut T {
    unsafe { p.cast::<u8>().add(*h.offsets().add(i)).cast() }
}
unsafe fn window(h: &DisplayHost) -> *mut c_void {
    unsafe { *(*h.range()).window() }
}
unsafe fn id(h: &DisplayHost, i: usize) -> i32 {
    unsafe { *h.ids().add(i) }
}
/// # Safety
/// Current window and insertion globals are reread after Native callbacks.
pub unsafe extern "C-unwind" fn reovim_ex_startinsert(e: *mut Exarg, host: *const DisplayHost) {
    unsafe {
        let h = &*host;
        if (*e).forceit != 0 {
            let p = field::<Position>(window(h), 0, h);
            if (*p).line == 0 {
                (*p).line = 1;
            }
            super::ex_docmd_retired::set_cursor_for_append_to_line();
        }
        if *h.state() & h.insert_mode() != 0 {
            return;
        }
        *h.restart() = if (*e).cmdidx == id(h, 0) {
            i32::from(b'a')
        } else if (*e).cmdidx == id(h, 1) {
            i32::from(b'R')
        } else {
            i32::from(b'V')
        };
        if (*e).forceit == 0 {
            if (*e).cmdidx == id(h, 0) {
                *h.restart() = i32::from(b'i');
            }
            *field::<i32>(window(h), 1, h) = 0;
        }
        if *h.visual() {
            crate::upcalls_l6_screen::reovim_upcall_l6s_showmode();
        }
    }
}
/// # Safety
/// Native insertion globals and mode-clearing callback remain live.
pub unsafe extern "C" fn reovim_ex_stopinsert(_e: *mut Exarg, host: *const DisplayHost) {
    unsafe {
        let h = &*host;
        *h.restart() = 0;
        *h.stop_insert() = true;
        super::ex_docmd_retired::clearmode();
    }
}
/// # Safety
/// Redraw globals are restored after screen/title services using original snapshot semantics.
pub unsafe extern "C-unwind" fn reovim_ex_redraw(e: *mut Exarg, host: *const DisplayHost) {
    unsafe {
        let h = &*host;
        if *h.preview() {
            return;
        }
        let disabled = *h.disabled();
        let lazy = *h.lazy();
        *h.disabled() = 0;
        *h.lazy() = 0;
        super::ex_docmd_retired::validate_cursor(window(h));
        super::ex_docmd_retired::update_topline(window(h));
        if (*e).forceit != 0 {
            crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later(id(h, 3));
            *h.redraw_command() = true;
        } else if *h.visual() {
            super::ex_docmd_retired::redraw_curbuf_later(id(h, 4));
        }
        crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen();
        if *h.need_title() {
            super::ex_docmd_retired::maketitle();
        }
        *h.disabled() = disabled;
        *h.lazy() = lazy;
        *h.message_output() = false;
        *h.message_column() = 0;
        *h.wait_return() = false;
        crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
    }
}
/// # Safety
/// Native display state is borrowed and restored across redraw callbacks.
pub unsafe extern "C-unwind" fn reovim_ex_redrawstatus(e: *mut Exarg, host: *const DisplayHost) {
    unsafe {
        let h = &*host;
        if *h.preview() {
            return;
        }
        let disabled = *h.disabled();
        let lazy = *h.lazy();
        if (*e).forceit != 0 {
            crate::upcalls_l6_screen::reovim_upcall_l6s_status_redraw_all();
        } else {
            super::ex_docmd_retired::status_redraw_curbuf();
        }
        let executing_macro =
            *(&raw const crate::startup::globals_retired::reg_executing).cast::<i32>() != 0;
        // During synchronous macro replay (`1000@a`), `:redrawstatus` (without `!`) has already
        // marked `w_redr_status = true`; defer statusline evaluation and flush until the next
        // `update_screen()` or wait-point `ui_flush()` (`:sleep`, `getchar()`, `input()`, etc.).
        // `:redrawstatus!` (`forceit != 0`) and Visual mode are never deferred.
        if executing_macro && (*e).forceit == 0 && !*h.visual() {
            reovim_state::DEFERRED_MACRO_REDRAWSTATUS
                .store(true, core::sync::atomic::Ordering::Relaxed);
            return;
        }
        *h.disabled() = 0;
        *h.lazy() = 0;
        if *h.state() & h.command_mode() != 0 {
            crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_statuslines();
        } else {
            if *h.visual() {
                super::ex_docmd_retired::redraw_curbuf_later(id(h, 4));
            }
            crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen();
        }
        *h.disabled() = disabled;
        *h.lazy() = lazy;
        crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
    }
}
/// # Safety
/// Native disabled/lazy globals are restored after tabline drawing.
pub unsafe extern "C-unwind" fn reovim_ex_redrawtabline(_e: *mut Exarg, host: *const DisplayHost) {
    unsafe {
        let h = &*host;
        let disabled = *h.disabled();
        let lazy = *h.lazy();
        *h.disabled() = 0;
        *h.lazy() = 0;
        super::ex_docmd_retired::draw_tabline();
        *h.disabled() = disabled;
        *h.lazy() = lazy;
        crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
    }
}
/// # Safety
/// Exarg and display callbacks follow Native :mode behavior.
pub unsafe extern "C-unwind" fn reovim_ex_mode(e: *mut Exarg, host: *const DisplayHost) {
    unsafe {
        let h = &*host;
        if *(*e).arg == 0 {
            *h.must_redraw() = id(h, 2);
            reovim_ex_redraw(e, host);
        } else {
            crate::message::emsg(c"E359: Screen mode setting not supported".as_ptr().cast());
        }
    }
}
/// # Safety
/// Current window is reacquired after cursor/topline callbacks.
pub unsafe extern "C" fn reovim_update_topline_cursor(host: *const DisplayHost) {
    unsafe {
        let h = &*host;
        h.check_cursor(window(h));
        super::ex_docmd_retired::update_topline(window(h));
        if *field::<i32>(window(h), 2, h) == 0 {
            super::ex_docmd_retired::validate_cursor(window(h));
        }
        super::ex_docmd_retired::update_curswant();
    }
}
/// # Safety
/// Exiting state and Native Vim variable string callback follow original contracts.
pub unsafe extern "C" fn reovim_not_exiting(saved: bool, host: *const DisplayHost) {
    unsafe {
        let h = &*host;
        *h.exiting() = saved;
        crate::value::expression::evaluator::direct::set_vim_var_string(id(h, 5), ptr::null(), -1);
    }
}
