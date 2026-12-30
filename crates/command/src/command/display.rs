//! Ex display and insertion-mode controllers keep Native redraw/state callback order.
use super::ranges::Exarg;
use crate::value::mbyte::Position;
use crate::{upcalls_ui as ui, value::window::host::curwin_live_mut};
use core::ffi::c_void;
use reovim_features::ex_command::ExCommand;
use reovim_state::typed_refs::win;

#[inline(always)]
pub(crate) fn ids() -> *const i32 {
    super::ex_docmd_retired::reovim_ex_display_ids.as_ptr()
}
#[inline(always)]
pub(crate) fn state() -> i32 {
    reovim_base::live_state::mode_state()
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
    reovim_base::live_state::command_preview()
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
        super::ex_docmd_retired::set_cursor_for_append_to_line();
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
    let lazy = reovim_base::option_values::LAZYREDRAW.get();
    reovim_base::editor_globals::set_redrawing_disabled(0);
    reovim_base::option_values::LAZYREDRAW.set(false);
    redraw();
    reovim_base::editor_globals::set_redrawing_disabled(disabled);
    reovim_base::option_values::LAZYREDRAW.set(lazy);
}
pub(crate) fn reovim_ex_redraw(e: &mut ExCommand<'_>) {
    if self::preview() {
        return;
    }
    with_redrawing(|| {
        super::ex_docmd_retired::validate_cursor(super::ranges::live_window());
        super::ex_docmd_retired::update_topline(super::ranges::live_window());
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
        super::ex_docmd_retired::draw_tabline();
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
/// The current window is looked up again after each step: a fold or a decoration may run Lua.
pub extern "C" fn reovim_update_topline_cursor() {
    // Each of these can fold lines with an expression, and that can go to another window.
    let mut window = super::ranges::live_window();
    crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor(window);
    window = window.or_current();
    super::ex_docmd_retired::update_topline(window);
    window = window.or_current();
    if window.read(reovim_state::typed_refs::win::WRAP) == 0 {
        super::ex_docmd_retired::validate_cursor(window);
        window = window.or_current();
    }
    if window.read(reovim_state::typed_refs::win::SET_CURSWANT) != 0 {
        super::ex_docmd_retired::update_curswant();
    }
}
/// Restores the exiting flag and clears `v:exitreason`.
pub fn reovim_not_exiting(saved: bool) {
    reovim_base::editor_globals::set_exiting(saved);
    crate::value::expression::evaluator::vars::set_vim_string(id(5), None);
}
