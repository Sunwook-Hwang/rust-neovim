//! Insert exit repeats redo and restores mode/cursor in Native callback order.
use super::cursor;
/// Every former `EscapeHost` field is a constant or a direct reference now; the type stays as an
/// address token because exports and other hosts still pass `&EscapeHost` pointers.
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
        crate::upcalls_l6_ui::reovim_upcall_l6u_cursor_shape();
        crate::upcalls_l6_ui::reovim_upcall_l6u_check_mouse()
    }
}
#[inline]
pub(crate) unsafe fn skip_mode() -> bool {
    unsafe { crate::upcalls_l6_screen::reovim_upcall_l6s_skip_showmode() }
}
#[inline]
pub(crate) unsafe fn external_messages() -> bool {
    unsafe { crate::upcalls_l6_ui::reovim_upcall_l6u_has(4) }
}
#[inline]
pub(crate) unsafe fn unshow(force: bool) {
    unsafe { crate::upcalls_l6_screen::reovim_upcall_l6s_unshowmode(force) }
}

/// # Safety
/// Native globals and insert services follow the exit/redo and callback reentry contracts.
pub unsafe extern "C" fn reovim_ins_esc(count: *mut i32, command: i32, no_move: bool) -> bool {
    unsafe {
        super::arrow::reovim_check_spell_redraw();
        let column = (*cursor()).col;
        if *crate::input::edit::retired::reovim_insert_escape_disabled
            .get()
            .cast::<bool>()
        {
            *crate::startup::globals_retired::RedrawingDisabled
                .get()
                .cast::<i32>() -= 1;
            *crate::input::edit::retired::reovim_insert_escape_disabled
                .get()
                .cast::<bool>() = false;
        }
        if !*super::retired::arrow_used() {
            if !matches!(command, 114 | 118) {
                super::super::buffer::reovim_AppendToRedobuff(c"\x1b".as_ptr().cast());
            }
            if *count > 0 {
                super::super::os::reovim_line_breakcheck();
                if *crate::input::state::state_hf::interrupted() {
                    *count = 0;
                }
            }
            *count -= 1;
            if *count > 0 {
                let mut p = *crate::startup::globals_retired::p_cpo
                    .get()
                    .cast_const()
                    .cast::<*const u8>();
                while *p != 0 {
                    if *p == b'X' {
                        *crate::input::state::state_hf::mode().cast_mut() &= !0x100;
                        break;
                    }
                    p = p.add(1);
                }
                super::super::buffer::reovim_start_redo_ins();
                if matches!(command, 114 | 118) {
                    super::super::buffer::reovim_stuffRedoReadbuff(c"\x1b".as_ptr().cast());
                }
                *crate::startup::globals_retired::RedrawingDisabled
                    .get()
                    .cast::<i32>() += 1;
                *crate::input::edit::retired::reovim_insert_escape_disabled
                    .get()
                    .cast::<bool>() = true;
                return false;
            }
            super::lifecycle::reovim_stop_insert(cursor(), 1, i32::from(no_move));
            super::ui::reovim_undisplay_dollar();
        }
        if !matches!(command, 114 | 118) {
            super::controller::reovim_ins_apply_autocmds(LEAVE_PRE_EVENT);
        }
        if *crate::input::buffer::buffer_hf::restart_edit() == 0 && column == (*cursor()).col {
            *(*crate::input::buffer::buffer_hf::current_window())
                .cast::<u8>()
                .add(crate::input::edit::movement::SET_WANT_OFFSET)
                .cast::<bool>() = true;
        }
        if *crate::startup::globals_retired::cmdmod
            .get()
            .cast_const()
            .cast::<i32>()
            & KEEP_JUMPS
            == 0
        {
            crate::input::edit::retired::reovim_insert_exit_mark();
        }
        if !no_move
            && ((*cursor()).col != 0 || (*cursor()).extra > 0)
            && (*crate::input::buffer::buffer_hf::restart_edit() == 0
                || (crate::input::edit::lifecycle::cursor_character() == 0
                    && !*crate::startup::globals_retired::VIsual_active
                        .get()
                        .cast_const()
                        .cast::<bool>()))
            && !*(crate::input::edit::retired::revins_on
                .get()
                .cast_const()
                .cast::<bool>())
        {
            if (*cursor()).extra > 0
                || super::motion::virtual_flags(*crate::input::buffer::buffer_hf::current_window())
                    == VIRTUAL_ALL
            {
                super::motion::reovim_oneleft();
                if *crate::input::buffer::buffer_hf::restart_edit() != 0 {
                    (*cursor()).extra += 1;
                }
            } else {
                (*cursor()).col -= 1;
                *(*crate::input::buffer::buffer_hf::current_window())
                    .cast::<u8>()
                    .add(WINDOW_VALID)
                    .cast::<i32>() &= !6;
                super::lifecycle::adjust_cursor();
            }
        }
        *crate::input::state::state_hf::mode().cast_mut() = 1;
        super::super::state::reovim_may_trigger_modechanged();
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
        } else if *(crate::startup::globals_retired::p_smd
            .get()
            .cast_const()
            .cast::<i32>())
            != 0
            && (*crate::input::state::state_hf::interrupted() || !skip_mode())
            && !(*super::retired::p_ch() == 0 && !external_messages())
        {
            unshow(false);
        }
        true
    }
}
