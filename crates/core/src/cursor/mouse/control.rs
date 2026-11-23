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
#[repr(C)]
pub struct Host {
    pub mouse: *const super::Host,
    pub modifiers: *const i32,
    pub state: *const i32,
    pub vertical: *const i64,
    pub horizontal: *const i64,
    pub scroll_line: unsafe extern "C" fn(*mut Command),
    pub arrow: *const crate::input::edit::arrow::ArrowHost,
    pub invalid_direction: unsafe extern "C" fn(i32),
    pub navigation: *const crate::command::navigation::NavigationHost,
    pub tab_clicks: *const *mut crate::statusline::ClickDefinition,
}
unsafe fn scroll(h: &Host, cap: *mut Command) {
    unsafe {
        let m = &*h.mouse;
        let v = &*m.viewport;
        let wh = &*v.windows;
        let shifted = *h.modifiers & 6 != 0;
        if (*cap).argument == 1 || (*cap).argument == 0 {
            if *h.state & 1 != 0 && shifted {
                let mut op = core::mem::MaybeUninit::<OperatorArguments>::zeroed();
                let mut cmd = core::mem::MaybeUninit::<Command>::zeroed();
                (*cmd.as_mut_ptr()).operator = op.as_mut_ptr();
                super::super::viewport::scroll::reovim_pagescroll(
                    if (*cap).argument != 0 { 1 } else { -1 },
                    1,
                    false,
                    op.as_mut_ptr().cast(),
                    cmd.as_mut_ptr().cast(),
                    v.scroll,
                );
            } else {
                let w = *wh.current_win;
                (*cap).count_one = if shifted {
                    load::<i32>(w, wh.win_botline) - load::<i32>(w, wh.win_topline)
                } else {
                    *h.vertical as i32
                };
                if (*cap).count_one > 0 {
                    (*cap).count = (*cap).count_one;
                    (h.scroll_line)(cap);
                }
            }
        } else {
            let w = *wh.current_win;
            let step = if shifted {
                load::<i32>(w, wh.win_view_width)
            } else {
                *h.horizontal as i32
            };
            let left =
                load::<i32>(w, wh.win_leftcol) + if (*cap).argument == -2 { -step } else { step };
            super::horizontal(m, left.max(0));
        }
    }
}
unsafe fn select_window(m: &super::Host, old: *mut c_void) -> bool {
    unsafe {
        let v = &*m.viewport;
        let wh = &*v.windows;
        if *m.row >= 0 && *m.col >= 0 {
            let (mut g, mut r, mut c) = (*m.grid, *m.row, *m.col);
            *wh.current_win = inner(m, &mut g, &mut r, &mut c);
            if (*wh.current_win).is_null() {
                *wh.current_win = old;
                return false;
            }
            *wh.current_buf = buffer(v, *wh.current_win);
        }
        true
    }
}
unsafe fn restore(m: &super::Host, old: *mut c_void) {
    unsafe {
        let v = &*m.viewport;
        let wh = &*v.windows;
        *field::<bool>(*wh.current_win, wh.win_redr_status) = true;
        *wh.current_win = old;
        *wh.current_buf = buffer(v, old);
    }
}
/// # Safety
/// Command arguments and live mouse/editor globals obey the Native scroll contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_do_mousescroll(cap: *mut Command, host: *const Host) {
    unsafe { scroll(&*host, cap) }
}
/// # Safety
/// Current window/buffer are restored in the same order as the Native controller.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_nv_mousescroll(cap: *mut Command, host: *const Host) {
    unsafe {
        let h = &*host;
        let m = &*h.mouse;
        let wh = &*(*m.viewport).windows;
        let old = *wh.current_win;
        if !select_window(m, old) {
            return;
        }
        scroll(h, cap);
        restore(m, old);
    }
}
/// # Safety
/// Insert arrow state and command/operator scratch retain the Native invocation lifetime.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ins_mousescroll(dir: i32, host: *const Host) {
    unsafe {
        let h = &*host;
        let m = &*h.mouse;
        let v = &*m.viewport;
        let wh = &*v.windows;
        let mut cap = core::mem::MaybeUninit::<Command>::zeroed().assume_init();
        let mut op = core::mem::MaybeUninit::<OperatorArguments>::zeroed();
        cap.operator = op.as_mut_ptr();
        cap.argument = dir;
        cap.character = match dir {
            1 => (*m.keys)[13],
            0 => (*m.keys)[12],
            -1 => (*m.keys)[14],
            -2 => (*m.keys)[15],
            _ => {
                (h.invalid_direction)(dir);
                0
            }
        };
        let old = *wh.current_win;
        if !select_window(m, old) {
            return;
        }
        if *wh.current_win == old {
            if crate::popupmenu::reovim_pum_visible((*v.screen).popup) {
                return;
            }
            crate::input::edit::ui::reovim_undisplay_dollar((*(*h.arrow).lifecycle).ui);
        }
        let original = *position(v, *wh.current_win);
        scroll(h, &mut cap);
        restore(m, old);
        let now = *position(v, *wh.current_win);
        if now.line != original.line || now.col != original.col || now.extra != original.extra {
            let mut original = original;
            crate::input::edit::arrow::reovim_start_arrow(&mut original, h.arrow);
            crate::input::edit::reovim_set_can_cindent(true, (*h.arrow).edit);
        }
    }
}
/// # Safety
/// Tab lifetimes may change during Native autocommands and canonical close controllers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mouse_tab_close(number: i32, host: *const Host) {
    unsafe {
        let h = &*host;
        let wh = &*(*h.mouse).viewport;
        let wh = &*wh.windows;
        let tab = if number == 999 {
            *wh.current_tab
        } else {
            crate::value::window::reovim_find_tabpage(number, wh)
        };
        if tab == *wh.current_tab {
            if !load::<*mut c_void>(*wh.first_tab, wh.tab_next).is_null() {
                crate::command::navigation::reovim_ex_close_tab(0, h.navigation);
            }
        } else if !tab.is_null() {
            crate::command::navigation::reovim_ex_close_other_tab(tab, 0, h.navigation);
        }
    }
}
/// # Safety
/// Mouse column indexes the live tab-page click definition array.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_move_tab_to_mouse(host: *const Host) {
    unsafe {
        let h = &*host;
        let m = &*h.mouse;
        let wh = &*(*m.viewport).windows;
        let n = (*(*h.tab_clicks).add(*m.col as usize)).tab;
        crate::value::window::reovim_tabpage_move(
            if n <= 0 {
                9999
            } else if n < crate::value::window::reovim_tabpage_index(*wh.current_tab, wh) {
                n - 1
            } else {
                n
            },
            wh,
        );
    }
}

/// # Safety
/// `out` points to `capacity` writable size values.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_mouse_control_layout(out: *mut usize, capacity: usize) -> usize {
    let values = [
        core::mem::size_of::<Host>(),
        core::mem::align_of::<Host>(),
        core::mem::offset_of!(Host, mouse),
        core::mem::offset_of!(Host, modifiers),
        core::mem::offset_of!(Host, state),
        core::mem::offset_of!(Host, vertical),
        core::mem::offset_of!(Host, horizontal),
        core::mem::offset_of!(Host, scroll_line),
        core::mem::offset_of!(Host, arrow),
        core::mem::offset_of!(Host, invalid_direction),
        core::mem::offset_of!(Host, navigation),
        core::mem::offset_of!(Host, tab_clicks),
        core::mem::size_of::<Command>(),
        core::mem::align_of::<Command>(),
        core::mem::offset_of!(Command, operator),
        core::mem::offset_of!(Command, prefix),
        core::mem::offset_of!(Command, character),
        core::mem::offset_of!(Command, next),
        core::mem::offset_of!(Command, composing),
        core::mem::offset_of!(Command, composing_length),
        core::mem::offset_of!(Command, extra),
        core::mem::offset_of!(Command, operator_count),
        core::mem::offset_of!(Command, count),
        core::mem::offset_of!(Command, count_one),
        core::mem::offset_of!(Command, argument),
        core::mem::offset_of!(Command, result),
        core::mem::offset_of!(Command, search),
    ];
    if capacity >= values.len() {
        unsafe {
            ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
}

pub(crate) unsafe fn do_mousescroll(cap: *mut Command) {
    unsafe { reovim_do_mousescroll(cap, crate::host_tables::mouse_control()) }
}
