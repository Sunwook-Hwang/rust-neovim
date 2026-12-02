//! Terminal cursor motion, cell widths, and region clearing.
pub(super) mod events;
use super::{
    Tui, out,
    output::{self, reovim_tui_terminfo_out as ti, reovim_tui_terminfo_print_num as num},
    read, reovim_tui_set_term_mode, write,
};
use crate::{
    grid::{
        controller::{self, abi::reovim_grid_schar_get},
        tui::{Cell, Grid},
    },
    input::edit::reovim_input_unicode_property,
    unicode::reovim_utf_ambiguous,
    utf8::reovim_utf_ptr2char,
};
use core::ffi::CStr;

#[repr(C)]
pub(super) struct Render {
    pub(super) grid: usize,
    pub(super) width: usize,
    pub(super) height: usize,
    pub(super) immediate_wrap_after_last_column: usize,
    pub(super) url: usize,
    pub(super) default_attr: usize,
    pub(super) rgb: usize,
    pub(super) set_default_colors: usize,
    pub(super) can_clear_attr: usize,
    pub(super) can_erase_chars: usize,
    pub(super) reset_scroll_region: usize,
    pub(super) cursor_home: i32,
    pub(super) carriage_return: i32,
    pub(super) cursor_left: i32,
    pub(super) parm_left_cursor: i32,
    pub(super) cursor_right: i32,
    pub(super) parm_right_cursor: i32,
    pub(super) cursor_down: i32,
    pub(super) parm_down_cursor: i32,
    pub(super) cursor_up: i32,
    pub(super) parm_up_cursor: i32,
    pub(super) cursor_address: i32,
    pub(super) exit_attribute_mode: i32,
    pub(super) clear_screen: i32,
    pub(super) clr_eos: i32,
    pub(super) clr_eol: i32,
    pub(super) erase_chars: i32,
    pub(super) change_scroll_region: i32,
    pub(super) set_lr_margin: i32,
    pub(super) attrs: unsafe extern "C" fn(Tui, i32),
    pub(super) differ: unsafe extern "C" fn(Tui, i32, i32, bool) -> bool,
}
use crate::value::mbyte::retired::utf_char2cells;
pub(super) unsafe fn grid(tui: Tui) -> *mut Grid {
    unsafe { tui.byte_add(super::retired::render_host().grid).cast() }
}
unsafe fn move_to(g: *mut Grid, row: i32, col: i32) {
    unsafe {
        (*g).row = row;
        (*g).col = col;
    }
}

unsafe extern "C" fn reovim_tui_final_column_wrap(tui: Tui) {
    unsafe {
        let h = super::retired::render_host();
        let g = grid(tui);
        if (*g).row != -1 && (*g).col == read::<i32>(tui, h.width) {
            (*g).col = 0;
            if (*g).row < read::<i32>(tui, h.height).min((*g).height - 1) {
                (*g).row += 1;
            }
        }
    }
}
#[inline(always)]
unsafe fn print_cell_bytes(tui: Tui, bytes: &[u8], attr: i32) {
    unsafe {
        let h = super::retired::render_host();
        let immediate = read::<bool>(tui, h.immediate_wrap_after_last_column);
        if !immediate {
            reovim_tui_final_column_wrap(tui);
        }
        (h.attrs)(tui, attr);
        out(tui, bytes);
        (*grid(tui)).col += 1;
        if immediate {
            reovim_tui_final_column_wrap(tui);
        }
    }
}
pub(super) unsafe extern "C" fn reovim_tui_print_cell(tui: Tui, buf: *const u8, attr: i32) {
    unsafe {
        print_cell_bytes(tui, CStr::from_ptr(buf.cast()).to_bytes(), attr);
    }
}
unsafe extern "C" fn reovim_tui_cheap_to_print(tui: Tui, row: i32, col: i32, next: i32) -> bool {
    unsafe {
        let h = super::retired::render_host();
        let line = *(*grid(tui)).cells.add(row as usize);
        for c in col..col + next {
            let cell = *line.add(c as usize);
            if (h.differ)(
                tui,
                cell.attr,
                read(tui, super::retired::modes().attr),
                read(tui, h.rgb),
            ) && read::<bool>(tui, h.default_attr)
                || controller::schar_get_ascii(cell.data) == 0
            {
                return false;
            }
        }
        true
    }
}

pub(super) unsafe extern "C" fn reovim_tui_cursor_goto(tui: Tui, row: i32, col: i32) {
    unsafe {
        let h = super::retired::render_host();
        let g = grid(tui);
        if row == (*g).row && col == (*g).col {
            return;
        }
        if read::<i32>(tui, h.url) >= 0 {
            out(tui, b"\x1b]8;;\x1b\\");
            write(tui, h.url, -1i32);
            write(tui, super::retired::modes().attr, -1i32);
        }
        if row == 0 && col == 0 {
            ti(tui, h.cursor_home);
            move_to(g, row, col);
            return;
        }
        if (*g).row != -1 {
            // The cost of CR plus one or two characters can beat a leftward move.
            if (col == 0 && (*g).col != 0)
                || (row == (*g).row
                    && ((col == 1 && (*g).col > 2) || (col == 2 && (*g).col > 5))
                    && reovim_tui_cheap_to_print(tui, row, 0, col))
            {
                ti(tui, h.carriage_return);
                (*g).col = 0;
            }
            let motion = if row == (*g).row
                && col < (*g).col
                && (read::<bool>(tui, h.immediate_wrap_after_last_column)
                    || (*g).col < read::<i32>(tui, h.width))
            {
                Some(((*g).col - col, 4, h.cursor_left, h.parm_left_cursor))
            } else if row == (*g).row && col > (*g).col {
                Some((col - (*g).col, 2, h.cursor_right, h.parm_right_cursor))
            } else if col == (*g).col && row > (*g).row {
                Some((row - (*g).row, 4, h.cursor_down, h.parm_down_cursor))
            } else if col == (*g).col && row < (*g).row {
                Some(((*g).row - row, 2, h.cursor_up, h.parm_up_cursor))
            } else {
                None
            };
            if let Some((distance, limit, one, many)) = motion {
                if distance <= limit {
                    for _ in 0..distance {
                        ti(tui, one);
                    }
                } else {
                    num(tui, many, distance, 0, 0);
                }
                move_to(g, row, col);
                return;
            }
        }
        num(tui, h.cursor_address, row, col, 0);
        move_to(g, row, col);
    }
}

unsafe extern "C" fn reovim_tui_print_spaces(tui: Tui, width: i32) {
    unsafe {
        output::spaces(tui, width as usize);
        (*grid(tui)).col += width;
        if read::<bool>(
            tui,
            super::retired::render_host().immediate_wrap_after_last_column,
        ) {
            reovim_tui_final_column_wrap(tui);
        }
    }
}
unsafe extern "C" fn reovim_tui_print_cell_at_pos(
    tui: Tui,
    row: i32,
    col: i32,
    cell: *const Cell,
    double: bool,
) {
    unsafe {
        let g = grid(tui);
        let data = (*cell).data;
        if (*g).row == -1 && data == 0 {
            return;
        }
        reovim_tui_cursor_goto(tui, row, col);
        let ascii = controller::schar_get_ascii(data);
        if !double && ascii != 0 {
            let byte = [ascii as u8];
            print_cell_bytes(tui, &byte, (*cell).attr);
            return;
        }
        let mut buf = [0u8; 32];
        reovim_grid_schar_get(
            buf.as_mut_ptr(),
            data,
            &raw const crate::grid::retired::reovim_grid_host,
        );
        let c = reovim_utf_ptr2char(buf.as_ptr());
        let mut ambiguous = reovim_utf_ambiguous(buf.as_ptr(), reovim_input_unicode_property);
        if double && (ambiguous || utf_char2cells(c) == 1) {
            ambiguous = true;
            (super::retired::render_host().attrs)(tui, (*cell).attr);
            reovim_tui_print_spaces(tui, 2);
            reovim_tui_cursor_goto(tui, row, col);
        }
        reovim_tui_print_cell(tui, buf.as_ptr(), (*cell).attr);
        if ambiguous {
            (*g).row = -1;
        }
    }
}
unsafe extern "C" fn reovim_tui_clear_region(
    tui: Tui,
    top: i32,
    bot: i32,
    left: i32,
    right: i32,
    attr: i32,
) {
    unsafe {
        let h = super::retired::render_host();
        if read::<bool>(tui, h.set_default_colors) {
            (h.attrs)(tui, attr);
        } else {
            ti(tui, h.exit_attribute_mode);
        }
        let clear = read::<bool>(tui, h.can_clear_attr);
        let at_end = right == read::<i32>(tui, h.width);
        if clear && left == 0 && at_end && bot == read::<i32>(tui, h.height) {
            if top == 0 {
                ti(tui, h.clear_screen);
                move_to(grid(tui), 0, 0);
            } else {
                reovim_tui_cursor_goto(tui, top, 0);
                ti(tui, h.clr_eos);
            }
            return;
        }
        let width = right - left;
        for row in top..bot {
            reovim_tui_cursor_goto(tui, row, left);
            if clear && at_end {
                ti(tui, h.clr_eol);
            } else if clear && width >= 5 && read::<bool>(tui, h.can_erase_chars) {
                num(tui, h.erase_chars, width, 0, 0);
            } else {
                reovim_tui_print_spaces(tui, width);
            }
        }
    }
}
unsafe extern "C" fn reovim_tui_set_scroll_region(
    tui: Tui,
    top: i32,
    bot: i32,
    left: i32,
    right: i32,
) {
    unsafe {
        let h = super::retired::render_host();
        num(tui, h.change_scroll_region, top, bot, 0);
        if left != 0 || right != read::<i32>(tui, h.width) - 1 {
            reovim_tui_set_term_mode(tui, 69, true);
            num(tui, h.set_lr_margin, left, right, 0);
        }
        (*grid(tui)).row = -1;
    }
}
unsafe extern "C" fn reovim_tui_reset_scroll_region(tui: Tui, fullwidth: bool) {
    unsafe {
        let h = super::retired::render_host();
        let reset = read::<*const u8>(tui, h.reset_scroll_region);
        if reset.is_null() {
            num(
                tui,
                h.change_scroll_region,
                0,
                read::<i32>(tui, h.height) - 1,
                0,
            );
        } else {
            output::reovim_tui_out_len(tui, reset);
        }
        if !fullwidth {
            num(tui, h.set_lr_margin, 0, read::<i32>(tui, h.width) - 1, 0);
            reovim_tui_set_term_mode(tui, 69, false);
        }
        (*grid(tui)).row = -1;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn tui_has_no_retired_extern_trampolines() {
        let cases: &[(&str, &str, &[&str])] = &[
            (
                "tui/device.rs",
                include_str!("device.rs"),
                &["fn os_getenv_noalloc("],
            ),
            (
                "tui/startup.rs",
                include_str!("startup.rs"),
                &[
                    "fn os_isatty(",
                    "fn os_getenv(",
                    "fn os_tty_guess_term(",
                    "fn os_setenv(",
                ],
            ),
            (
                "tui/render.rs",
                include_str!("render.rs"),
                &[
                    "fn schar_get_ascii(",
                    "fn schar_get(",
                    "fn utf_ptr2char(",
                    "fn utf_ambiguous_width(",
                ],
            ),
            ("tui/style.rs", include_str!("style.rs"), &["fn schar_get("]),
            (
                "tui/render/events.rs",
                include_str!("render/events.rs"),
                &["fn schar_cache_clear_if_full(", "fn ui_client_set_size("],
            ),
            (
                "tui/life.rs",
                include_str!("life.rs"),
                &[
                    "fn tinput_start(",
                    "fn tinput_stop(",
                    "fn tinput_destroy(",
                    "fn ui_client_detach(",
                    "fn ui_client_attach(",
                ],
            ),
        ];
        for &(file, src, symbols) in cases {
            let body = src.split("#[cfg(test)]").next().unwrap();
            for &sym in symbols {
                assert!(
                    !body.contains(sym),
                    "{file} must not declare extern trampoline {sym}"
                );
            }
        }
    }

    #[test]
    fn direct_tui_render_schar_and_utf_helpers_match_expected_behavior() {
        unsafe extern "C" fn mock_property(c: i32) -> u32 {
            match c {
                0x2500 => 1 | 4,  // ambiguous width
                0x1f600 => 2 | 8, // emoji-like
                _ => 1,
            }
        }

        assert_eq!(
            super::controller::schar_get_ascii(u32::from_ne_bytes([b'A', 0, 0, 0])),
            b'A' as i8
        );
        assert_eq!(super::controller::schar_get_ascii(0), 0);
        assert_eq!(
            super::controller::schar_get_ascii(u32::from_ne_bytes([0xc3, 0xa9, 0, 0])),
            0
        );
        assert_eq!(
            super::controller::schar_get_ascii(u32::from_ne_bytes([255, 1, 0, 0])),
            0
        );

        unsafe {
            assert_eq!(
                super::reovim_utf_ptr2char(c"A".as_ptr().cast()),
                i32::from(b'A')
            );
            assert_eq!(super::reovim_utf_ptr2char(c"─".as_ptr().cast()), 0x2500);
            assert_eq!(super::reovim_utf_ptr2char(c"\xff".as_ptr().cast()), 0xff);

            assert!(!super::reovim_utf_ambiguous(
                c"A".as_ptr().cast(),
                mock_property
            ));
            assert!(super::reovim_utf_ambiguous(
                c"─".as_ptr().cast(),
                mock_property
            ));
            assert!(super::reovim_utf_ambiguous(
                c"😀".as_ptr().cast(),
                mock_property
            ));
            // ASCII followed by VS-16 (U+FE0F = EF B8 8F) is ambiguous.
            assert!(super::reovim_utf_ambiguous(
                c"#\xef\xb8\x8f".as_ptr().cast(),
                mock_property
            ));

            // Every single-byte ASCII schar (1..=127) is non-ambiguous and width 1,
            // matching the ASCII fast path in `reovim_tui_print_cell_at_pos`.
            for b in 1u8..=127 {
                let data = u32::from_ne_bytes([b, 0, 0, 0]);
                assert_eq!(super::controller::schar_get_ascii(data), b as i8);
                let nul_terminated = [b, 0];
                assert_eq!(
                    super::reovim_utf_ptr2char(nul_terminated.as_ptr()),
                    i32::from(b)
                );
                assert!(!super::reovim_utf_ambiguous(
                    nul_terminated.as_ptr(),
                    mock_property
                ));
            }
        }
    }
}
