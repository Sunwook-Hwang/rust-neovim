//! Normal/Insert scroll and tab/position controllers share canonical Rust window owners.
use super::*;
use crate::input::buffer::OperatorArguments;
#[repr(C)]
pub struct Command {
    pub operator: *mut OperatorArguments,
    pub prefix: i32,
    pub character: i32,
    pub next: i32,
    pub composing: [u8; 32],
    pub composing_length: i32,
    pub extra: i32,
    pub operator_count: i32,
    pub count: i32,
    pub count_one: i32,
    pub argument: i32,
    pub result: i32,
    pub search: *mut u8,
}
#[repr(transparent)]
pub struct Host(pub u8);
unsafe fn scroll(cap: *mut Command) {
    unsafe {
        let _v = viewport();
        let wh = &*crate::host_tables::window();
        let modifiers = (&raw const crate::startup::globals_retired::mod_mask).cast::<i32>();
        let state = (&raw const crate::startup::globals_retired::State).cast::<i32>();
        let vertical =
            (&raw const crate::startup::globals_retired::p_mousescroll_vert).cast::<i64>();
        let horizontal =
            (&raw const crate::startup::globals_retired::p_mousescroll_hor).cast::<i64>();
        let shifted = *modifiers & 6 != 0;
        if (*cap).argument == 1 || (*cap).argument == 0 {
            if *state & 1 != 0 && shifted {
                let mut op = core::mem::MaybeUninit::<OperatorArguments>::zeroed();
                let mut cmd = core::mem::MaybeUninit::<Command>::zeroed();
                (*cmd.as_mut_ptr()).operator = op.as_mut_ptr();
                super::super::viewport::scroll::reovim_pagescroll(
                    if (*cap).argument != 0 { 1 } else { -1 },
                    1,
                    false,
                    op.as_mut_ptr().cast(),
                    cmd.as_mut_ptr().cast(),
                    crate::cursor::hosts::scroll(),
                );
            } else {
                let w = *wh.current_win();
                (*cap).count_one = if shifted {
                    load::<i32>(w, crate::value::window::WIN_BOTLINE)
                        - load::<i32>(w, crate::value::window::WIN_TOPLINE)
                } else {
                    *vertical as i32
                };
                if (*cap).count_one > 0 {
                    (*cap).count = (*cap).count_one;
                    super::retired::nv_scroll_line(cap.cast());
                }
            }
        } else {
            let w = *wh.current_win();
            let step = if shifted {
                load::<i32>(w, crate::value::window::WIN_VIEW_WIDTH)
            } else {
                *horizontal as i32
            };
            let left = load::<i32>(w, crate::value::window::WIN_LEFTCOL)
                + if (*cap).argument == -2 { -step } else { step };
            super::horizontal(left.max(0));
        }
    }
}
unsafe fn select_window(old: *mut c_void) -> bool {
    unsafe {
        let v = viewport();
        let wh = &*crate::host_tables::window();
        if *mouse_row() >= 0 && *mouse_col() >= 0 {
            let (mut g, mut r, mut c) = (*mouse_grid(), *mouse_row(), *mouse_col());
            *wh.current_win() = inner(&mut g, &mut r, &mut c);
            if (*wh.current_win()).is_null() {
                *wh.current_win() = old;
                return false;
            }
            *wh.current_buf() = buffer(v, *wh.current_win());
        }
        true
    }
}
unsafe fn restore(old: *mut c_void) {
    unsafe {
        let v = viewport();
        let wh = &*crate::host_tables::window();
        *field::<bool>(*wh.current_win(), crate::value::window::WIN_REDR_STATUS) = true;
        *wh.current_win() = old;
        *wh.current_buf() = buffer(v, old);
    }
}
/// # Safety
/// Command arguments and live mouse/editor globals obey the Native scroll contract.
pub unsafe extern "C" fn reovim_do_mousescroll(cap: *mut Command, _host: *const Host) {
    unsafe { scroll(cap) }
}
/// # Safety
/// Current window/buffer are restored in the same order as the Native controller.
pub unsafe extern "C" fn reovim_nv_mousescroll(cap: *mut Command, _host: *const Host) {
    unsafe {
        let wh = &*crate::host_tables::window();
        let old = *wh.current_win();
        if !select_window(old) {
            return;
        }
        scroll(cap);
        restore(old);
    }
}
/// # Safety
/// Insert arrow state and command/operator scratch retain the Native invocation lifetime.
pub unsafe extern "C" fn reovim_ins_mousescroll(dir: i32, _host: *const Host) {
    unsafe {
        let v = viewport();
        let wh = &*crate::host_tables::window();
        let mut cap = core::mem::MaybeUninit::<Command>::zeroed().assume_init();
        let mut op = core::mem::MaybeUninit::<OperatorArguments>::zeroed();
        cap.operator = op.as_mut_ptr();
        cap.argument = dir;
        cap.character = match dir {
            1 => super::retired::reovim_mouse_keys[13],
            0 => super::retired::reovim_mouse_keys[12],
            -1 => super::retired::reovim_mouse_keys[14],
            -2 => super::retired::reovim_mouse_keys[15],
            _ => {
                super::retired::reovim_mouse_invalid_direction(dir);
                0
            }
        };
        let old = *wh.current_win();
        if !select_window(old) {
            return;
        }
        if *wh.current_win() == old {
            if crate::upcalls_l6_grid::reovim_upcall_l6g_pum_visible() {
                return;
            }
            crate::input::edit::ui::reovim_undisplay_dollar(
                &raw const crate::input::edit::retired::reovim_insert_ui_host,
            );
        }
        let original = *position(v, *wh.current_win());
        scroll(&mut cap);
        restore(old);
        let now = *position(v, *wh.current_win());
        if now.line != original.line || now.col != original.col || now.extra != original.extra {
            let mut original = original;
            crate::input::edit::arrow::reovim_start_arrow(
                &mut original,
                &raw const crate::input::edit::retired::reovim_insert_arrow_host,
            );
            crate::input::edit::reovim_set_can_cindent(
                true,
                &raw const crate::input::edit::retired::reovim_edit_host,
            );
        }
    }
}
/// # Safety
/// Tab lifetimes may change during Native autocommands and canonical close controllers.
pub unsafe extern "C" fn reovim_mouse_tab_close(number: i32, _host: *const Host) {
    unsafe {
        let wh = &*crate::host_tables::window();
        let navigation = &raw const crate::command::ex_docmd_retired::reovim_ex_navigation_host;
        let tab = if number == 999 {
            *wh.current_tab()
        } else {
            crate::value::window::reovim_find_tabpage(number, wh)
        };
        if tab == *wh.current_tab() {
            if !load::<*mut c_void>(*wh.first_tab(), crate::value::window::TAB_NEXT).is_null() {
                crate::command::navigation::reovim_ex_close_tab(0, navigation);
            }
        } else if !tab.is_null() {
            crate::command::navigation::reovim_ex_close_other_tab(tab, 0, navigation);
        }
    }
}
/// # Safety
/// Mouse column indexes the live tab-page click definition array.
pub unsafe extern "C" fn reovim_move_tab_to_mouse(_host: *const Host) {
    unsafe {
        let wh = &*crate::host_tables::window();
        let tab_clicks = (&raw const crate::startup::globals_retired::tab_page_click_defs)
            .cast::<*mut crate::value::abi_types::ClickDefinition>();
        let n = (*(*tab_clicks).add(*mouse_col() as usize)).tab;
        crate::value::window::reovim_tabpage_move(
            if n <= 0 {
                9999
            } else if n < crate::value::window::reovim_tabpage_index(*wh.current_tab(), wh) {
                n - 1
            } else {
                n
            },
            wh,
        );
    }
}

pub(crate) unsafe fn do_mousescroll(cap: *mut Command) {
    unsafe { reovim_do_mousescroll(cap, crate::cursor::hosts::mouse_control()) }
}
