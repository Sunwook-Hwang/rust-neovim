//! Normal-mode command display, including Visual selection sizes.
use super::*;
use crate::ffi::libc_ext::snprintf;
use crate::garray::string_len;

const COLS: usize = 10;
const CAPACITY: usize = 41;

unsafe fn enabled() -> bool {
    unsafe {
        *crate::startup::globals_retired::p_sc
            .get()
            .cast_const()
            .cast::<i32>()
            != 0
    }
}

unsafe fn external() -> bool {
    unsafe { crate::upcalls_l6_ui::reovim_upcall_l6u_has(4_usize as i32) }
}

unsafe fn limit() -> usize {
    unsafe { if external() { CAPACITY - 1 } else { COLS } }
}

unsafe fn display_showcmd() {
    unsafe {
        let clear = *crate::value::normal_mode::host::showcmd() == 0;
        *crate::value::normal_mode::host::showcmd_clear() = clear;
        match **crate::startup::globals_retired::p_sloc
            .get()
            .cast_const()
            .cast::<*mut u8>()
        {
            b's' => {
                if clear {
                    *field::<bool>(*crate::value::normal_mode::host::current_win(), 700_usize) =
                        true;
                } else {
                    crate::upcalls_l6_grid::reovim_upcall_l6g_stl_win_redr_status(
                        *crate::value::normal_mode::host::current_win(),
                    );
                    crate::upcalls_l6_screen::reovim_upcall_l6s_setcursor();
                }
            }
            b't' => {
                if clear {
                    *crate::startup::globals_retired::redraw_tabline
                        .get()
                        .cast::<bool>() = true;
                } else {
                    crate::upcalls_l6_grid::reovim_upcall_l6g_stl_draw_tabline();
                    crate::upcalls_l6_screen::reovim_upcall_l6s_setcursor();
                }
            }
            _ if external() => crate::value::normal_mode::retired::callbacks::showcmd_message(
                crate::value::normal_mode::host::showcmd(),
            ),
            _ if *crate::message::host::command_height() != 0 => {
                crate::message::reovim_msg_grid_validate();
                crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_start(
                    crate::message::host::view(),
                    *crate::message::host::rows() - 1,
                );
                let width = if clear {
                    0
                } else {
                    crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_puts(
                        *crate::message::host::ruler_column(),
                        crate::value::normal_mode::host::showcmd(),
                        -1,
                        crate::upcalls_l6_screen::reovim_upcall_l6s_screen_message_highlight(),
                    )
                };
                let spaces = c"          ".as_ptr().cast::<u8>();
                crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_puts(
                    *crate::message::host::ruler_column() + width,
                    spaces.add((width as usize).min(COLS)),
                    -1,
                    crate::upcalls_l6_screen::reovim_upcall_l6s_screen_message_highlight(),
                );
                crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_flush();
            }
            _ => {}
        }
    }
}
export!(reovim_display_showcmd,display_showcmd,() -> ());

unsafe fn selection_size() {
    unsafe {
        let cur = *cursor();
        let anchor = *crate::value::normal_mode::host::visual();
        let cursor_last = (anchor.line, anchor.col, anchor.extra) < (cur.line, cur.col, cur.extra);
        let (mut top, mut bottom) = if cursor_last {
            (anchor.line, cur.line)
        } else {
            (cur.line, anchor.line)
        };
        crate::fold::reovim_fold_has(
            *crate::value::normal_mode::host::current_win(),
            top,
            &mut top,
            ptr::null_mut(),
        );
        crate::fold::reovim_fold_has(
            *crate::value::normal_mode::host::current_win(),
            bottom,
            ptr::null_mut(),
            &mut bottom,
        );
        let lines = bottom - top + 1;
        let out = crate::value::normal_mode::host::showcmd();
        if *crate::value::normal_mode::host::visual_mode() == CTRL_V {
            let saved = crate::value::normal_mode::host::showbreak()
                .replace(crate::value::normal_mode::host::empty_option());
            let local =
                field::<*mut u8>(*crate::value::normal_mode::host::current_win(), 1064_usize)
                    .replace(crate::value::normal_mode::host::empty_option());
            let (mut left, mut right) = (0, 0);
            crate::value::normal_mode::retired::callbacks::vcols(
                cursor(),
                crate::value::normal_mode::host::visual(),
                &mut left,
                &mut right,
            );
            *crate::value::normal_mode::host::showbreak() = saved;
            *field::<*mut u8>(*crate::value::normal_mode::host::current_win(), 1064_usize) = local;
            snprintf(
                out,
                CAPACITY,
                c"%dx%lld".as_ptr().cast(),
                lines,
                i64::from(right) - i64::from(left) + 1,
            );
        } else if *crate::value::normal_mode::host::visual_mode() == i32::from(b'V')
            || (*crate::value::normal_mode::host::visual()).line != (*cursor()).line
        {
            snprintf(out, CAPACITY, c"%d".as_ptr().cast(), lines);
        } else {
            let (first, last) = if cursor_last {
                (crate::value::normal_mode::host::visual(), cursor())
            } else {
                (cursor(), crate::value::normal_mode::host::visual())
            };
            let mut p = crate::value::normal_mode::retired::ml_get_pos(first);
            let end = crate::value::normal_mode::retired::ml_get_pos(last);
            let (mut chars, mut bytes) = (0i32, 0i32);
            while p < end || (p == end && **crate::value::normal_mode::host::selection() != b'e') {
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
        *crate::value::normal_mode::host::showcmd().add(limit()) = 0;
    }
}

pub(super) unsafe fn clear_showcmd() {
    unsafe {
        if !enabled() {
            return;
        }
        if *crate::value::normal_mode::host::visual_active()
            && !crate::input::buffer::reovim_char_avail()
        {
            selection_size();
            *crate::value::normal_mode::host::showcmd_visual() = true;
        } else {
            *crate::value::normal_mode::host::showcmd() = 0;
            *crate::value::normal_mode::host::showcmd_visual() = false;
            if *crate::value::normal_mode::host::showcmd_clear() {
                return;
            }
        }
        display_showcmd();
    }
}
export!(reovim_clear_showcmd,clear_showcmd,() -> ());

pub(super) unsafe fn add_to_showcmd(c: i32) -> bool {
    unsafe {
        if !enabled()
            || *crate::message::host::silent() != 0
            || *crate::value::normal_mode::host::ex_normal_busy() != 0
        {
            return false;
        }
        if *crate::value::normal_mode::host::showcmd_visual() {
            *crate::value::normal_mode::host::showcmd() = 0;
            *crate::value::normal_mode::host::showcmd_visual() = false;
        }
        if c < 0 {
            let mut p = crate::value::normal_mode::host::showcmd_ignored();
            while *p != 0 {
                if *p == c {
                    return false;
                }
                p = p.add(1);
            }
        }
        let mut encoded = [0u8; 7];
        let text = if c <= 0x7f
            || !crate::unicode::reovim_isprint(c, crate::value::expression::text::chartab())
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
        let len = string_len(crate::value::normal_mode::host::showcmd());
        let extra = string_len(text);
        let limit = limit();
        let appended = extra.min(limit);
        let keep = (limit - appended).min(len);
        ptr::copy(
            crate::value::normal_mode::host::showcmd().add(len - keep),
            crate::value::normal_mode::host::showcmd(),
            keep,
        );
        ptr::copy_nonoverlapping(
            text.add(extra - appended),
            crate::value::normal_mode::host::showcmd().add(keep),
            appended + 1,
        );
        if crate::input::buffer::reovim_char_avail() {
            return false;
        }
        display_showcmd();
        true
    }
}
export!(reovim_add_to_showcmd,add_to_showcmd,(c:i32) -> bool);

unsafe fn add_to_showcmd_c(c: i32) {
    unsafe {
        add_to_showcmd(c);
        crate::upcalls_l6_screen::reovim_upcall_l6s_setcursor();
    }
}
export!(reovim_add_to_showcmd_c,add_to_showcmd_c,(c:i32) -> ());

pub(super) unsafe fn del_from_showcmd(count: i32) {
    unsafe {
        if !enabled() {
            return;
        }
        let len = string_len(crate::value::normal_mode::host::showcmd());
        *crate::value::normal_mode::host::showcmd().add(len.saturating_sub(count as usize)) = 0;
        if !crate::input::buffer::reovim_char_avail() {
            display_showcmd();
        }
    }
}
export!(reovim_del_from_showcmd,del_from_showcmd,(count:i32) -> ());

unsafe fn push_showcmd() {
    unsafe {
        if enabled() {
            ptr::copy_nonoverlapping(
                crate::value::normal_mode::host::showcmd(),
                crate::value::normal_mode::host::saved_showcmd(),
                string_len(crate::value::normal_mode::host::showcmd()) + 1,
            );
        }
    }
}
export!(reovim_push_showcmd,push_showcmd,() -> ());

unsafe fn pop_showcmd() {
    unsafe {
        if enabled() {
            ptr::copy_nonoverlapping(
                crate::value::normal_mode::host::saved_showcmd(),
                crate::value::normal_mode::host::showcmd(),
                string_len(crate::value::normal_mode::host::saved_showcmd()) + 1,
            );
            display_showcmd();
        }
    }
}
export!(reovim_pop_showcmd,pop_showcmd,() -> ());
