//! Normal-mode command display, including Visual selection sizes.
use super::*;
use crate::ffi::libc_ext::snprintf;
use crate::{garray::string_len, grid::controller::abi as grid};

const COLS: usize = 10;
const CAPACITY: usize = 41;

unsafe fn enabled(_h: &NormalHost) -> bool {
    unsafe { *(&raw const crate::startup::globals_retired::p_sc).cast::<i32>() != 0 }
}

unsafe fn external(h: &NormalHost) -> bool {
    unsafe { crate::ui::reovim_ui_has(4_usize as i32, (*h.messages()).ui()) }
}

unsafe fn limit(h: &NormalHost) -> usize {
    unsafe { if external(h) { CAPACITY - 1 } else { COLS } }
}

unsafe fn display_showcmd(h: &NormalHost) {
    unsafe {
        let m = &*h.messages();
        let clear = *h.showcmd() == 0;
        *h.showcmd_clear() = clear;
        match **(&raw const crate::startup::globals_retired::p_sloc).cast::<*mut u8>() {
            b's' => {
                if clear {
                    *field::<bool>(*h.current_win(), 700_usize) = true;
                } else {
                    crate::statusline::reovim_win_redr_status(
                        *h.current_win(),
                        (&raw const crate::statusline::retired::reovim_status_host),
                    );
                    crate::upcalls_l6_screen::reovim_upcall_l6s_setcursor();
                }
            }
            b't' => {
                if clear {
                    *crate::statusline::retired::reovim_status_host.redraw_tabline() = true;
                } else {
                    crate::statusline::reovim_draw_tabline(
                        (&raw const crate::statusline::retired::reovim_status_host),
                    );
                    crate::upcalls_l6_screen::reovim_upcall_l6s_setcursor();
                }
            }
            _ if external(h) => {
                crate::value::normal_mode::retired::callbacks::showcmd_message(h.showcmd())
            }
            _ if *m.command_height() != 0 => {
                crate::message::reovim_msg_grid_validate(m);
                grid::reovim_grid_grid_line_start(m.view(), *m.rows() - 1, m.grids());
                let width = if clear {
                    0
                } else {
                    grid::reovim_grid_grid_line_puts(
                        *m.ruler_column(),
                        h.showcmd(),
                        -1,
                        crate::upcalls_l6_screen::reovim_upcall_l6s_screen_message_highlight(),
                        m.grids(),
                    )
                };
                let spaces = c"          ".as_ptr().cast::<u8>();
                grid::reovim_grid_grid_line_puts(
                    *m.ruler_column() + width,
                    spaces.add((width as usize).min(COLS)),
                    -1,
                    crate::upcalls_l6_screen::reovim_upcall_l6s_screen_message_highlight(),
                    m.grids(),
                );
                grid::reovim_grid_grid_line_flush(m.grids());
            }
            _ => {}
        }
    }
}
export!(reovim_display_showcmd,display_showcmd,() -> ());

unsafe fn selection_size(h: &NormalHost) {
    unsafe {
        let cur = *cursor(h);
        let anchor = *h.visual();
        let cursor_last = (anchor.line, anchor.col, anchor.extra) < (cur.line, cur.col, cur.extra);
        let (mut top, mut bottom) = if cursor_last {
            (anchor.line, cur.line)
        } else {
            (cur.line, anchor.line)
        };
        crate::fold::reovim_fold_has(
            *h.current_win(),
            top,
            &mut top,
            ptr::null_mut(),
            (&raw const crate::fold::retired::reovim_fold_query_host),
        );
        crate::fold::reovim_fold_has(
            *h.current_win(),
            bottom,
            ptr::null_mut(),
            &mut bottom,
            (&raw const crate::fold::retired::reovim_fold_query_host),
        );
        let lines = bottom - top + 1;
        let out = h.showcmd();
        if *h.visual_mode() == CTRL_V {
            let saved = h.showbreak().replace(h.empty_option());
            let local = field::<*mut u8>(*h.current_win(), 1064_usize).replace(h.empty_option());
            let (mut left, mut right) = (0, 0);
            crate::value::normal_mode::retired::callbacks::vcols(
                cursor(h),
                h.visual(),
                &mut left,
                &mut right,
            );
            *h.showbreak() = saved;
            *field::<*mut u8>(*h.current_win(), 1064_usize) = local;
            snprintf(
                out,
                CAPACITY,
                c"%dx%lld".as_ptr().cast(),
                lines,
                i64::from(right) - i64::from(left) + 1,
            );
        } else if *h.visual_mode() == i32::from(b'V') || (*h.visual()).line != (*cursor(h)).line {
            snprintf(out, CAPACITY, c"%d".as_ptr().cast(), lines);
        } else {
            let (first, last) = if cursor_last {
                (h.visual(), cursor(h))
            } else {
                (cursor(h), h.visual())
            };
            let mut p = crate::value::normal_mode::retired::ml_get_pos(first);
            let end = crate::value::normal_mode::retired::ml_get_pos(last);
            let (mut chars, mut bytes) = (0i32, 0i32);
            while p < end || (p == end && **h.selection() != b'e') {
                chars += 1;
                let len = crate::value::normal_mode::retired::callbacks::char_len(p.cast());
                if len == 0 {
                    bytes += 1;
                    break;
                }
                bytes += len;
                p = p.add(len as usize);
            }
            if chars == bytes {
                snprintf(out, CAPACITY, c"%d".as_ptr().cast(), chars);
            } else {
                snprintf(out, CAPACITY, c"%d-%d".as_ptr().cast(), chars, bytes);
            }
        }
        *h.showcmd().add(limit(h)) = 0;
    }
}

pub(super) unsafe fn clear_showcmd(h: &NormalHost) {
    unsafe {
        if !enabled(h) {
            return;
        }
        if *h.visual_active()
            && !crate::input::buffer::reovim_char_avail(crate::input::state::state_hf::buffers())
        {
            selection_size(h);
            *h.showcmd_visual() = true;
        } else {
            *h.showcmd() = 0;
            *h.showcmd_visual() = false;
            if *h.showcmd_clear() {
                return;
            }
        }
        display_showcmd(h);
    }
}
export!(reovim_clear_showcmd,clear_showcmd,() -> ());

pub(super) unsafe fn add_to_showcmd(h: &NormalHost, c: i32) -> bool {
    unsafe {
        if !enabled(h) || *(*h.messages()).silent() != 0 || *h.ex_normal_busy() != 0 {
            return false;
        }
        if *h.showcmd_visual() {
            *h.showcmd() = 0;
            *h.showcmd_visual() = false;
        }
        if c < 0 {
            let mut p = h.showcmd_ignored();
            while *p != 0 {
                if *p == c {
                    return false;
                }
                p = p.add(1);
            }
        }
        let mut encoded = [0u8; 7];
        let text = if c <= 0x7f
            || !crate::unicode::reovim_isprint(c, (*(*h.messages()).text()).chartab())
        {
            let translated = crate::value::normal_mode::retired::transchar(c);
            if *translated == b' ' {
                ptr::copy_nonoverlapping(c"<20>".as_ptr().cast(), translated, 5);
            }
            translated
        } else {
            crate::unicode::reovim_utf_char2bytes(c, encoded.as_mut_ptr());
            encoded.as_mut_ptr()
        };
        let len = string_len(h.showcmd());
        let extra = string_len(text);
        let limit = limit(h);
        let appended = extra.min(limit);
        let keep = (limit - appended).min(len);
        ptr::copy(h.showcmd().add(len - keep), h.showcmd(), keep);
        ptr::copy_nonoverlapping(
            text.add(extra - appended),
            h.showcmd().add(keep),
            appended + 1,
        );
        if crate::input::buffer::reovim_char_avail(crate::input::state::state_hf::buffers()) {
            return false;
        }
        display_showcmd(h);
        true
    }
}
export!(reovim_add_to_showcmd,add_to_showcmd,(c:i32) -> bool);

unsafe fn add_to_showcmd_c(h: &NormalHost, c: i32) {
    unsafe {
        add_to_showcmd(h, c);
        crate::upcalls_l6_screen::reovim_upcall_l6s_setcursor();
    }
}
export!(reovim_add_to_showcmd_c,add_to_showcmd_c,(c:i32) -> ());

pub(super) unsafe fn del_from_showcmd(h: &NormalHost, count: i32) {
    unsafe {
        if !enabled(h) {
            return;
        }
        let len = string_len(h.showcmd());
        *h.showcmd().add(len.saturating_sub(count as usize)) = 0;
        if !crate::input::buffer::reovim_char_avail(crate::input::state::state_hf::buffers()) {
            display_showcmd(h);
        }
    }
}
export!(reovim_del_from_showcmd,del_from_showcmd,(count:i32) -> ());

unsafe fn push_showcmd(h: &NormalHost) {
    unsafe {
        if enabled(h) {
            ptr::copy_nonoverlapping(h.showcmd(), h.saved_showcmd(), string_len(h.showcmd()) + 1);
        }
    }
}
export!(reovim_push_showcmd,push_showcmd,() -> ());

unsafe fn pop_showcmd(h: &NormalHost) {
    unsafe {
        if enabled(h) {
            ptr::copy_nonoverlapping(
                h.saved_showcmd(),
                h.showcmd(),
                string_len(h.saved_showcmd()) + 1,
            );
            display_showcmd(h);
        }
    }
}
export!(reovim_pop_showcmd,pop_showcmd,() -> ());
