//! Normal-mode command display, including Visual selection sizes.
use super::*;
use crate::garray::string_len;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VisualShowcmd {
    Block { lines: i32, cols: i64 },
    Lines(i32),
    Chars { chars: i32, bytes: i32 },
}

fn format_visual_showcmd_into(out: &mut [u8], spec: VisualShowcmd) -> usize {
    if out.is_empty() {
        return 0;
    }
    let mut tmp = [0u8; CAPACITY];
    let n = match spec {
        VisualShowcmd::Block { lines, cols } => {
            crate::message::format_into_stack_buf(&mut tmp, format_args!("{lines}x{cols}"))
        }
        VisualShowcmd::Lines(lines) => {
            crate::message::format_into_stack_buf(&mut tmp, format_args!("{lines}"))
        }
        VisualShowcmd::Chars { chars, bytes } if chars == bytes => {
            crate::message::format_into_stack_buf(&mut tmp, format_args!("{chars}"))
        }
        VisualShowcmd::Chars { chars, bytes } => {
            crate::message::format_into_stack_buf(&mut tmp, format_args!("{chars}-{bytes}"))
        }
    };
    let take = n.min(out.len() - 1);
    out[..take].copy_from_slice(&tmp[..take]);
    out[take] = 0;
    take
}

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

use crate::input::prompt::external_messages as external;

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
        let out =
            core::slice::from_raw_parts_mut(crate::value::normal_mode::host::showcmd(), CAPACITY);
        let spec = if *crate::value::normal_mode::host::visual_mode() == CTRL_V {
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
            VisualShowcmd::Block {
                lines,
                cols: i64::from(right) - i64::from(left) + 1,
            }
        } else if *crate::value::normal_mode::host::visual_mode() == i32::from(b'V')
            || (*crate::value::normal_mode::host::visual()).line != (*cursor()).line
        {
            VisualShowcmd::Lines(lines)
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
            VisualShowcmd::Chars { chars, bytes }
        };
        let _ = format_visual_showcmd_into(out, spec);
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

/// Pure Safe Rust sliding-window append for `'showcmd'`.
/// Keeps the trailing bytes of `buf[..current_len]` + `extra` that fit within `limit`
/// (and `buf.len() - 1`), NUL-terminates `buf`, and returns the new byte length.
pub(crate) fn append_showcmd_tail(
    buf: &mut [u8],
    current_len: usize,
    extra: &[u8],
    limit: usize,
) -> usize {
    if buf.is_empty() {
        return 0;
    }
    let cap = limit.min(buf.len() - 1);
    let cur = current_len.min(buf.len() - 1);
    let appended = extra.len().min(cap);
    let keep = (cap - appended).min(cur);
    buf.copy_within((cur - keep)..cur, 0);
    buf[keep..keep + appended].copy_from_slice(&extra[extra.len() - appended..]);
    buf[keep + appended] = 0;
    keep + appended
}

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
        let showcmd_ptr = crate::value::normal_mode::host::showcmd();
        let len = string_len(showcmd_ptr);
        let extra = core::ffi::CStr::from_ptr(text.cast()).to_bytes();
        let limit = limit();
        let buf_cap = len.max(limit) + 1;
        let showcmd_buf = core::slice::from_raw_parts_mut(showcmd_ptr, buf_cap);
        let _ = append_showcmd_tail(showcmd_buf, len, extra, limit);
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

#[cfg(test)]
mod showcmd_safe_tests {
    use super::{VisualShowcmd, format_visual_showcmd_into};

    #[test]
    fn formats_block_line_and_char_visual_showcmd() {
        let mut buf = [0xAAu8; 41];
        let n = format_visual_showcmd_into(&mut buf, VisualShowcmd::Block { lines: 3, cols: 12 });
        assert_eq!(&buf[..n], b"3x12");
        assert_eq!(buf[n], 0);

        let n = format_visual_showcmd_into(&mut buf, VisualShowcmd::Lines(42));
        assert_eq!(&buf[..n], b"42");
        assert_eq!(buf[n], 0);

        let n = format_visual_showcmd_into(&mut buf, VisualShowcmd::Chars { chars: 5, bytes: 5 });
        assert_eq!(&buf[..n], b"5");
        assert_eq!(buf[n], 0);

        let n = format_visual_showcmd_into(&mut buf, VisualShowcmd::Chars { chars: 3, bytes: 9 });
        assert_eq!(&buf[..n], b"3-9");
        assert_eq!(buf[n], 0);

        let mut tiny = [0xAAu8; 4];
        let n = format_visual_showcmd_into(
            &mut tiny,
            VisualShowcmd::Block {
                lines: 12,
                cols: 34,
            },
        );
        assert_eq!(n, 3);
        assert_eq!(&tiny[..4], b"12x\0");
    }

    #[test]
    fn append_showcmd_tail_slides_window_and_nul_terminates() {
        let mut buf = [0u8; 16];
        buf[..3].copy_from_slice(b"abc");
        let n = super::append_showcmd_tail(&mut buf, 3, b"de", 10);
        assert_eq!(n, 5);
        assert_eq!(&buf[..6], b"abcde\0");

        let n = super::append_showcmd_tail(&mut buf, n, b"1234567", 10);
        assert_eq!(n, 10);
        assert_eq!(&buf[..11], b"cde1234567\0");

        let n = super::append_showcmd_tail(&mut buf, n, b"ABCDEFGHIJKLM", 10);
        assert_eq!(n, 10);
        assert_eq!(&buf[..11], b"DEFGHIJKLM\0");
    }
}
