//! Ex display and insertion-mode controllers keep Native redraw/state callback order.
use super::ranges::{Exarg, RangeHost};
use crate::value::mbyte::Position;
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct DisplayHost {
    pub range: *const RangeHost,
    pub offsets: *const usize,
    pub ids: *const i32,
    pub state: *const i32,
    pub insert_mode: i32,
    pub command_mode: i32,
    pub restart: *mut i32,
    pub stop_insert: *mut bool,
    pub visual: *const bool,
    pub preview: *const bool,
    pub disabled: *mut i32,
    pub lazy: *mut i32,
    pub must_redraw: *mut i32,
    pub redraw_command: *mut bool,
    pub need_title: *const bool,
    pub message_output: *mut bool,
    pub message_column: *mut i32,
    pub wait_return: *mut bool,
    pub exiting: *mut bool,
    pub append: unsafe extern "C" fn(),
    pub clear_mode: unsafe extern "C" fn(),
    pub validate: unsafe extern "C" fn(*mut c_void),
    pub topline: unsafe extern "C" fn(*mut c_void),
    pub redraw_buffer: unsafe extern "C" fn(i32),
    pub title: unsafe extern "C-unwind" fn(),
    pub status_buffer: unsafe extern "C" fn(),
    pub tabline: unsafe extern "C-unwind" fn(),
    pub check_cursor: unsafe extern "C" fn(*mut c_void),
    pub cursor_want: unsafe extern "C" fn(),
}
unsafe fn field<T>(p: *mut c_void, i: usize, h: &DisplayHost) -> *mut T {
    unsafe { p.cast::<u8>().add(*h.offsets.add(i)).cast() }
}
unsafe fn window(h: &DisplayHost) -> *mut c_void {
    unsafe { *(*h.range).window }
}
unsafe fn id(h: &DisplayHost, i: usize) -> i32 {
    unsafe { *h.ids.add(i) }
}
/// # Safety
/// Current window and insertion globals are reread after Native callbacks.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_startinsert(e: *mut Exarg, host: *const DisplayHost) {
    unsafe {
        let h = &*host;
        if (*e).forceit != 0 {
            let p = field::<Position>(window(h), 0, h);
            if (*p).line == 0 {
                (*p).line = 1;
            }
            (h.append)();
        }
        if *h.state & h.insert_mode != 0 {
            return;
        }
        *h.restart = if (*e).cmdidx == id(h, 0) {
            i32::from(b'a')
        } else if (*e).cmdidx == id(h, 1) {
            i32::from(b'R')
        } else {
            i32::from(b'V')
        };
        if (*e).forceit == 0 {
            if (*e).cmdidx == id(h, 0) {
                *h.restart = i32::from(b'i');
            }
            *field::<i32>(window(h), 1, h) = 0;
        }
        if *h.visual {
            crate::screen::showmode();
        }
    }
}
/// # Safety
/// Native insertion globals and mode-clearing callback remain live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ex_stopinsert(_e: *mut Exarg, host: *const DisplayHost) {
    unsafe {
        let h = &*host;
        *h.restart = 0;
        *h.stop_insert = true;
        (h.clear_mode)();
    }
}
/// # Safety
/// Redraw globals are restored after screen/title services using original snapshot semantics.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_redraw(e: *mut Exarg, host: *const DisplayHost) {
    unsafe {
        let h = &*host;
        if *h.preview {
            return;
        }
        let disabled = *h.disabled;
        let lazy = *h.lazy;
        *h.disabled = 0;
        *h.lazy = 0;
        (h.validate)(window(h));
        (h.topline)(window(h));
        if (*e).forceit != 0 {
            crate::screen::reovim_redraw_all_later(id(h, 3), crate::host_tables::screen());
            *h.redraw_command = true;
        } else if *h.visual {
            (h.redraw_buffer)(id(h, 4));
        }
        crate::screen::update_screen();
        if *h.need_title {
            (h.title)();
        }
        *h.disabled = disabled;
        *h.lazy = lazy;
        *h.message_output = false;
        *h.message_column = 0;
        *h.wait_return = false;
        crate::ui::ui_flush();
    }
}
/// # Safety
/// Native display state is borrowed and restored across redraw callbacks.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_redrawstatus(e: *mut Exarg, host: *const DisplayHost) {
    unsafe {
        let h = &*host;
        if *h.preview {
            return;
        }
        let disabled = *h.disabled;
        let lazy = *h.lazy;
        if (*e).forceit != 0 {
            crate::screen::reovim_status_redraw_all(crate::host_tables::screen());
        } else {
            (h.status_buffer)();
        }
        *h.disabled = 0;
        *h.lazy = 0;
        if *h.state & h.command_mode != 0 {
            crate::screen::redraw_statuslines();
        } else {
            if *h.visual {
                (h.redraw_buffer)(id(h, 4));
            }
            crate::screen::update_screen();
        }
        *h.disabled = disabled;
        *h.lazy = lazy;
        crate::ui::ui_flush();
    }
}
/// # Safety
/// Native disabled/lazy globals are restored after tabline drawing.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_redrawtabline(_e: *mut Exarg, host: *const DisplayHost) {
    unsafe {
        let h = &*host;
        let disabled = *h.disabled;
        let lazy = *h.lazy;
        *h.disabled = 0;
        *h.lazy = 0;
        (h.tabline)();
        *h.disabled = disabled;
        *h.lazy = lazy;
        crate::ui::ui_flush();
    }
}
/// # Safety
/// Exarg and display callbacks follow Native :mode behavior.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ex_mode(e: *mut Exarg, host: *const DisplayHost) {
    unsafe {
        let h = &*host;
        if *(*e).arg == 0 {
            *h.must_redraw = id(h, 2);
            reovim_ex_redraw(e, host);
        } else {
            crate::message::emsg(c"E359: Screen mode setting not supported".as_ptr().cast());
        }
    }
}
/// # Safety
/// Current window is reacquired after cursor/topline callbacks.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_update_topline_cursor(host: *const DisplayHost) {
    unsafe {
        let h = &*host;
        (h.check_cursor)(window(h));
        (h.topline)(window(h));
        if *field::<i32>(window(h), 2, h) == 0 {
            (h.validate)(window(h));
        }
        (h.cursor_want)();
    }
}
/// # Safety
/// Exiting state and Native Vim variable string callback follow original contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_not_exiting(saved: bool, host: *const DisplayHost) {
    unsafe {
        let h = &*host;
        *h.exiting = saved;
        crate::value::expression::evaluator::direct::set_vim_var_string(id(h, 5), ptr::null(), -1);
    }
}

crate::foundations::layout!(
    reovim_ex_display_host_layout,
    DisplayHost {
        range,
        offsets,
        ids,
        state,
        insert_mode,
        command_mode,
        restart,
        stop_insert,
        visual,
        preview,
        disabled,
        lazy,
        must_redraw,
        redraw_command,
        need_title,
        message_output,
        message_column,
        wait_return,
        exiting,
        append,
        clear_mode,
        validate,
        topline,
        redraw_buffer,
        title,
        status_buffer,
        tabline,
        check_cursor,
        cursor_want
    }
);
