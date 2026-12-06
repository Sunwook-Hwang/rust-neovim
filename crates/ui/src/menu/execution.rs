//! Menu state selection and execution preserve Native reentry/state restoration.
use super::ownership::Menu;
use super::retired;
use super::tree::reovim_menu_getbyname;
use core::ffi::c_void;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Position {
    pub line: i32,
    pub column: i32,
    pub added: i32,
}
use crate::screen::load;
unsafe fn store<T>(object: *mut c_void, offset: usize, value: T) {
    unsafe { object.cast::<u8>().add(offset).cast::<T>().write(value) }
}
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
/// # Safety
/// State snapshot and live Native menu/event services follow show_popupmenu.
pub unsafe fn reovim_show_popupmenu(state: i32, active: bool, select: bool, finish: bool) {
    unsafe {
        let mode = reovim_get_menu_mode(state, active, select, finish);
        if mode == -1 {
            return;
        }
        let name = *(&raw const retired::menu_mode_chars)
            .cast::<*const u8>()
            .add(mode as usize);
        let mode_length = crate::options::bytes(name).len();
        let _ = retired::apply_autocmds(
            retired::EVENT_MENUPOPUP,
            name.cast_mut(),
            core::ptr::null_mut(),
            false,
            *crate::startup::globals_retired::curbuf
                .get()
                .cast_const()
                .cast::<*mut core::ffi::c_void>(),
        );
        let mut menu = *crate::startup::globals_retired::root_menu
            .get()
            .cast_const()
            .cast::<*mut Menu>();
        while !menu.is_null() {
            if super::reovim_menu_is_popup((*menu).name)
                && super::prefix(
                    (*menu).name.add(5),
                    core::slice::from_raw_parts(name, mode_length),
                )
            {
                break;
            }
            menu = (*menu).next;
        }
        if !menu.is_null() && !(*menu).children.is_null() {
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
            } else if (state & 16 != 0
                || *crate::startup::globals_retired::restart_edit
                    .get()
                    .cast_const()
                    .cast::<i32>()
                    != 0)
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
                let curbuf = *crate::startup::globals_retired::curbuf
                    .get()
                    .cast_const()
                    .cast::<*mut c_void>();
                let curwin = *crate::startup::globals_retired::curwin
                    .get()
                    .cast_const()
                    .cast::<*mut c_void>();
                let visual = curbuf.cast::<u8>().add(retired::EXECUTION_OFFSETS[3]);
                let end;
                if load::<i32>(visual.cast(), 0) == line1 && load::<i32>(visual.cast(), 12) == line2
                {
                    *crate::startup::globals_retired::VIsual_mode
                        .get()
                        .cast::<i32>() = load(visual.cast(), 24);
                    end = load::<Position>(visual.cast(), 12);
                    store(
                        curwin,
                        retired::EXECUTION_OFFSETS[4],
                        load::<Position>(visual.cast(), 0),
                    );
                    store(
                        curwin,
                        retired::EXECUTION_OFFSETS[5],
                        load::<i32>(visual.cast(), 28),
                    );
                } else {
                    *crate::startup::globals_retired::VIsual_mode
                        .get()
                        .cast::<i32>() = i32::from(b'V');
                    store(curwin, retired::EXECUTION_OFFSETS[4], line1);
                    store(curwin, retired::EXECUTION_OFFSETS[4] + 4, 1i32);
                    end = Position {
                        line: line2,
                        column: i32::MAX,
                        added: 0,
                    };
                }
                *crate::startup::globals_retired::VIsual_active
                    .get()
                    .cast::<bool>() = true;
                *crate::startup::globals_retired::VIsual_reselect
                    .get()
                    .cast::<i32>() = 1;
                check_cursor(curwin);
                *crate::startup::globals_retired::VIsual
                    .get()
                    .cast::<Position>() = load(curwin, retired::EXECUTION_OFFSETS[4]);
                store(curwin, retired::EXECUTION_OFFSETS[4], end);
                check_cursor(curwin);
                if **crate::startup::globals_retired::p_sel
                    .get()
                    .cast_const()
                    .cast::<*const u8>()
                    == b'e'
                    && cursor_character() != 0
                {
                    let column = load::<i32>(curwin, retired::EXECUTION_OFFSETS[4] + 4);
                    store(curwin, retired::EXECUTION_OFFSETS[4] + 4, column + 1);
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
                *crate::startup::globals_retired::ex_normal_busy
                    .get()
                    .cast::<i32>() += 1;
                if retired::save_current_state(saved) {
                    retired::exec_normal_cmd(
                        (*menu).strings[bit],
                        (*menu).noremap[bit],
                        (*menu).silent[bit],
                    );
                }
                retired::restore_current_state(saved);
                *crate::startup::globals_retired::ex_normal_busy
                    .get()
                    .cast::<i32>() -= 1;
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
        let menu = reovim_menu_getbyname(arg);
        if !menu.is_null() {
            reovim_execute_menu(eap, menu, index, saved);
        }
    }
}

use crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor as check_cursor;
use crate::upcalls_l5_cursor::reovim_upcall_l5c_gchar_cursor as cursor_character;
