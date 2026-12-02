//! Insert exit repeats redo and restores mode/cursor in Native callback order.
use super::cursor;
/// Every former `EscapeHost` field is a constant or a direct reference now; the type stays as an
/// address token because exports and other hosts still pass `&EscapeHost` pointers.
pub type EscapeHost = u8;
/// `kOptVeFlagAll`.
pub(crate) const VIRTUAL_ALL: u32 = 4;
/// `offsetof(win_T,w_valid)`.
pub(crate) const WINDOW_VALID: usize = 540;
/// `EVENT_INSERTLEAVEPRE`.
pub(crate) const LEAVE_PRE_EVENT: i32 = 75;
/// `CMOD_KEEPJUMPS`.
pub(crate) const KEEP_JUMPS: i32 = 1024;
#[inline]
pub(crate) unsafe fn mouse() {
    unsafe {
        let m = super::messages(&crate::input::edit::retired::reovim_edit_host);
        crate::upcalls_l6_ui::reovim_upcall_l6u_cursor_shape();
        crate::upcalls_l6_ui::reovim_upcall_l6u_check_mouse()
    }
}
#[inline]
pub(crate) unsafe fn skip_mode() -> bool {
    unsafe {
        let m = super::messages(&crate::input::edit::retired::reovim_edit_host);
        crate::upcalls_l6_screen::reovim_upcall_l6s_skip_showmode()
    }
}
#[inline]
pub(crate) unsafe fn external_messages() -> bool {
    unsafe {
        let m = super::messages(&crate::input::edit::retired::reovim_edit_host);
        crate::upcalls_l6_ui::reovim_upcall_l6u_has(4)
    }
}
#[inline]
pub(crate) unsafe fn unshow(force: bool) {
    unsafe {
        let m = super::messages(&crate::input::edit::retired::reovim_edit_host);
        crate::upcalls_l6_screen::reovim_upcall_l6s_unshowmode(force)
    }
}

/// # Safety
/// Native globals and insert services follow the exit/redo and callback reentry contracts.
pub unsafe extern "C" fn reovim_ins_esc(
    count: *mut i32,
    command: i32,
    no_move: bool,
    _host: *const EscapeHost,
) -> bool {
    unsafe {
        let c = &*(&raw const crate::input::edit::retired::reovim_insert_controller_host)
            .cast::<crate::input::edit::controller::ControllerHost>();
        let l = &crate::input::edit::retired::reovim_insert_lifecycle_host;
        let a = &crate::input::edit::retired::reovim_insert_arrow_host;
        let e = &crate::input::edit::retired::reovim_edit_host;
        let b = &*crate::input::edit::edit_hf::buffers();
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
                super::super::os::reovim_line_breakcheck(crate::input::reader::rh_hf::os());
                if *crate::input::state::state_hf::interrupted() {
                    *count = 0;
                }
            }
            *count -= 1;
            if *count > 0 {
                let mut p =
                    *(&raw const crate::startup::globals_retired::p_cpo).cast::<*const u8>();
                while *p != 0 {
                    if *p == b'X' {
                        *crate::input::state::state_hf::mode().cast_mut() &= !0x100;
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
            super::ui::reovim_undisplay_dollar(
                (&raw const crate::input::edit::retired::reovim_insert_ui_host),
            );
        }
        if !matches!(command, 114 | 118) {
            super::controller::reovim_ins_apply_autocmds(LEAVE_PRE_EVENT, c);
        }
        if *crate::input::buffer::buffer_hf::restart_edit() == 0 && column == (*cursor(e)).col {
            *(*crate::input::buffer::buffer_hf::current_window())
                .cast::<u8>()
                .add(crate::input::edit::movement::SET_WANT_OFFSET)
                .cast::<bool>() = true;
        }
        if *(&raw const crate::startup::globals_retired::cmdmod).cast::<i32>() & KEEP_JUMPS == 0 {
            crate::input::edit::retired::reovim_insert_exit_mark();
        }
        if !no_move
            && ((*cursor(e)).col != 0 || (*cursor(e)).extra > 0)
            && (*crate::input::buffer::buffer_hf::restart_edit() == 0
                || (crate::input::edit::lifecycle::cursor_character() == 0
                    && !*(&raw const crate::startup::globals_retired::VIsual_active)
                        .cast::<bool>()))
            && !*((&raw const crate::input::edit::retired::revins_on).cast::<bool>())
        {
            if (*cursor(e)).extra > 0
                || super::motion::virtual_flags(*crate::input::buffer::buffer_hf::current_window())
                    == VIRTUAL_ALL
            {
                super::motion::reovim_oneleft(
                    (&raw const crate::input::edit::retired::reovim_insert_motion_host),
                );
                if *crate::input::buffer::buffer_hf::restart_edit() != 0 {
                    (*cursor(e)).extra += 1;
                }
            } else {
                (*cursor(e)).col -= 1;
                *(*crate::input::buffer::buffer_hf::current_window())
                    .cast::<u8>()
                    .add(WINDOW_VALID)
                    .cast::<i32>() &= !6;
                super::lifecycle::adjust_cursor();
            }
        }
        *crate::input::state::state_hf::mode().cast_mut() = 1;
        super::super::state::reovim_may_trigger_modechanged(
            crate::input::buffer::buffer_hf::state(),
        );
        if crate::input::edit::lifecycle::cursor_character() == 9
            || crate::input::edit::retired::reovim_insert_inline_text()
        {
            *(*crate::input::buffer::buffer_hf::current_window())
                .cast::<u8>()
                .add(WINDOW_VALID)
                .cast::<i32>() &= !7;
        }
        mouse();
        crate::input::edit::controller::cursor_shape();
        if *super::retired::reg_recording() != 0
            || *crate::input::buffer::buffer_hf::restart_edit() != 0
        {
            crate::input::edit::controller::show_mode();
        } else if *((&raw const crate::startup::globals_retired::p_smd).cast::<i32>()) != 0
            && (*crate::input::state::state_hf::interrupted() || !skip_mode())
            && !(*super::retired::p_ch() == 0 && !external_messages())
        {
            unshow(false);
        }
        true
    }
}
