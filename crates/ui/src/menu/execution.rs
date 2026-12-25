//! Menu state selection and execution preserve Native reentry/state restoration.
use super::ownership::Menu;
use super::retired;
use super::tree::reovim_menu_getbyname;
use crate::screen::load;
use core::ffi::c_void;
use reovim_base::Position;
pub extern "C" fn reovim_get_menu_mode(
    state: i32,
    active: bool,
    select: bool,
    finish: bool,
) -> i32 {
    if state & 128 != 0 {
        6
    } else if active {
        if select { 2 } else { 1 }
    } else if state & 16 != 0 {
        4
    } else if state & 8 != 0 || matches!(state, 0x3000 | 0x2001) {
        5
    } else if finish {
        3
    } else if state & 1 != 0 {
        0
    } else if state & 32 != 0 {
        4
    } else {
        -1
    }
}
pub extern "C" fn reovim_get_menu_mode_flag(
    state: i32,
    active: bool,
    select: bool,
    finish: bool,
) -> i32 {
    let mode = reovim_get_menu_mode(state, active, select, finish);
    if mode == -1 { 0 } else { 1 << mode }
}
/// Shows the popup menu for the given editor mode snapshot.
pub fn reovim_show_popupmenu(state: i32, active: bool, select: bool, finish: bool) {
    let mode = reovim_get_menu_mode(state, active, select, finish);
    if mode == -1 {
        return;
    }
    let mode_idx = mode as usize;
    let mode_name = retired::MENU_MODE_NAMES[mode_idx];
    // SAFETY: Main-thread menu tree, `curbuf`, and `menu_mode_chars` are initialized.
    unsafe {
        let name = *(&raw const retired::menu_mode_chars)
            .cast::<*const u8>()
            .add(mode_idx);
        let _ = retired::apply_autocmds(
            retired::EVENT_MENUPOPUP,
            name.cast_mut(),
            core::ptr::null_mut(),
            false,
            crate::value::window::host::curbuf_live().map_or(core::ptr::null_mut(), |b| b.as_ptr()),
        );
        let popup = super::ownership::with_root_menus(|mut menus| {
            menus
                .find(|menu| {
                    menu.name_bytes()
                        .strip_prefix(b"PopUp")
                        .is_some_and(|rest| rest.starts_with(mode_name))
                })
                .filter(|menu| !menu.children.is_null())
                .map(|menu| core::ptr::from_ref(menu).cast_mut())
        });
        if let Some(menu) = popup {
            retired::pum_show_popupmenu(menu);
        }
    }
}
/// # Safety
/// Eap is optional Native exarg storage, menu is live, offsets and mutable globals
/// match the Native ABI. Saved storage is a caller-owned save_state_T, and host
/// services follow the original save/restore and callback lifetime contracts.
pub unsafe fn reovim_execute_menu(
    eap: *const c_void,
    menu: *mut Menu,
    mut index: i32,
    saved: *mut c_void,
) {
    unsafe {
        if index < 0 {
            let state = *crate::startup::globals_retired::State
                .get()
                .cast_const()
                .cast::<i32>();
            if state & 128 != 0 {
                index = 6;
            } else if state & 8 != 0 {
                index = 5;
            } else if retired::get_real_state() & 2 != 0 {
                index = 1;
            } else if (state & 16 != 0 || reovim_base::editor_globals::restart_edit() != 0)
                && *crate::startup::globals_retired::current_sctx
                    .get()
                    .cast_const()
                    .cast::<i32>()
                    == 0
            {
                index = 4;
            } else if !eap.is_null() && load::<i32>(eap, retired::EXECUTION_OFFSETS[0]) != 0 {
                index = 1;
                let line1 = load::<i32>(eap, retired::EXECUTION_OFFSETS[1]);
                let line2 = load::<i32>(eap, retired::EXECUTION_OFFSETS[2]);
                let curbuf = crate::value::window::host::curbuf_live()
                    .map_or(core::ptr::null_mut(), |b| b.as_ptr());
                let mut curwin = crate::value::window::host::curwin_live_mut()
                    .expect("current window must be live during menu execution");
                let visual = curbuf.cast::<u8>().add(retired::EXECUTION_OFFSETS[3]);
                let end;
                if load::<i32>(visual.cast(), 0) == line1 && load::<i32>(visual.cast(), 12) == line2
                {
                    reovim_base::editor_globals::set_visual_mode(load(visual.cast(), 24));
                    end = load::<Position>(visual.cast(), 12);
                    curwin.set_cursor(load::<Position>(visual.cast(), 0));
                    curwin.set_curswant(load::<i32>(visual.cast(), 28));
                } else {
                    reovim_base::editor_globals::set_visual_mode(i32::from(b'V'));
                    curwin.set_cursor(Position {
                        line: line1,
                        col: 1,
                        ..curwin.as_ref().cursor()
                    });
                    end = Position {
                        line: line2,
                        col: i32::MAX,
                        extra: 0,
                    };
                }
                reovim_base::editor_globals::set_visual_active(true);
                reovim_base::editor_globals::set_visual_reselect(1);
                check_cursor(curwin.as_ptr());
                reovim_base::editor_globals::VISUAL.set(curwin.as_ref().cursor());
                curwin.set_cursor(end);
                check_cursor(curwin.as_ptr());
                if reovim_base::option_values::SELECTION.first_byte() == b'e'
                    && cursor_character() != 0
                {
                    let mut cursor = curwin.as_ref().cursor();
                    cursor.col += 1;
                    curwin.set_cursor(cursor);
                }
            }
        }
        if index == -1 || eap.is_null() {
            index = 0;
        }
        let bit = index as usize;
        if !(*menu).strings[bit].is_null() && (*menu).modes & (1 << bit) != 0 {
            if eap.is_null()
                || *crate::startup::globals_retired::current_sctx
                    .get()
                    .cast_const()
                    .cast::<i32>()
                    != 0
            {
                reovim_base::editor_globals::add_ex_normal_busy(1);
                if retired::save_current_state(saved) {
                    retired::exec_normal_cmd(
                        (*menu).strings[bit],
                        (*menu).noremap[bit],
                        (*menu).silent[bit],
                    );
                }
                retired::restore_current_state(saved);
                reovim_base::editor_globals::add_ex_normal_busy(-1);
            } else {
                retired::ins_typebuf(
                    (*menu).strings[bit],
                    (*menu).noremap[bit],
                    0,
                    true,
                    (*menu).silent[bit],
                );
            }
        } else if !eap.is_null() {
            let mode = match index {
                1 => c"Visual",
                2 => c"Select",
                3 => c"Op-pending",
                4 => c"Insert",
                5 => c"Cmdline",
                6 => c"Terminal",
                _ => c"Normal",
            };
            retired::reovim_menu_native_execution_error(0, mode.as_ptr().cast());
        }
    }
}
/// # Safety
/// Eap/argument/tree/save storage obey ex_emenu and execute_menu contracts.
pub(crate) unsafe fn reovim_ex_emenu(eap: *const c_void, saved: *mut c_void) {
    unsafe {
        let mut arg = load::<*mut u8>(eap, retired::EXECUTION_OFFSETS[6]);
        let mut index = -1;
        if *arg != 0 && matches!(*arg.add(1), b' ' | b'\t') {
            index = match *arg {
                b'n' => 0,
                b'v' => 1,
                b's' => 2,
                b'o' => 3,
                b'i' => 4,
                b'c' => 5,
                b't' => 6,
                _ => {
                    retired::reovim_menu_native_execution_error(1, arg);
                    return;
                }
            };
            arg = arg.add(2);
            while matches!(*arg, b' ' | b'\t') {
                arg = arg.add(1);
            }
        }
        let menu = reovim_menu_getbyname(core::ffi::CStr::from_ptr(arg.cast()));
        if !menu.is_null() {
            reovim_execute_menu(eap, menu, index, saved);
        }
    }
}

use crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor as check_cursor;
use crate::upcalls_l5_cursor::reovim_upcall_l5c_gchar_cursor as cursor_character;
