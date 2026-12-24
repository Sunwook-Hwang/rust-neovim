//! Terminal cursor motion, cell widths, and region clearing.
pub(super) mod events;
use super::Tui;
use crate::event::grid_row::Cell;
use crate::{
    grid::controller,
    terminfo::entries::Cap,
    value::mbyte::retired::{reovim_input_unicode_property, utf_char2cells},
};
use reovim_base::unicode::utf_ambiguous_slice;

impl Tui {
    fn move_to(&mut self, row: i32, col: i32) {
        self.grid.row = row;
        self.grid.col = col;
    }

    pub(super) fn final_column_wrap(&mut self) {
        if self.grid.row != -1 && self.grid.col == self.width {
            self.grid.col = 0;
            if self.grid.row < self.height.min(self.grid.height - 1) {
                self.grid.row += 1;
            }
            self.wrap_deferred = !self.immediate_wrap_after_last_column;
        }
    }

    pub(super) fn print_cell_bytes(&mut self, bytes: &[u8], attr: i32) {
        let immediate = self.immediate_wrap_after_last_column;
        if !immediate {
            self.final_column_wrap();
        }
        self.update_attrs(attr);
        self.out(bytes);
        self.printed(1);
        if immediate {
            self.final_column_wrap();
        }
    }

    pub(super) fn print_cell(&mut self, cell: Cell) {
        let mut buf = [0u8; 32];
        let len = controller::schar_write_into(cell.data, &mut buf);
        self.print_cell_bytes(&buf[..len], cell.attr);
    }

    fn cheap_to_print(&self, row: i32, col: i32, next: i32) -> bool {
        self.grid.row_slice(row as usize)[col as usize..(col + next) as usize]
            .iter()
            .all(|cell| {
                !(self.attrs_differ(cell.attr, self.print_attr_id, self.rgb) && self.default_attr)
                    && controller::schar_get_ascii(cell.data) != 0
            })
    }

    /// Characters of `width` columns went out: a deferred wrap has happened.
    pub(super) fn printed(&mut self, width: i32) {
        self.grid.col += width;
        self.wrap_deferred = false;
    }

    /// Moves to where a character is printed next. That character also wraps the cursor to the
    /// position after a deferred wrap, so none is needed there.
    pub(super) fn goto_to_print(&mut self, row: i32, col: i32) {
        if !(self.wrap_deferred && row == self.grid.row && col == self.grid.col) {
            self.cursor_goto(row, col);
        }
    }

    pub(super) fn cursor_goto(&mut self, row: i32, col: i32) {
        if self.wrap_deferred {
            // The terminal's cursor is still on the row above: only an absolute move is right.
            self.wrap_deferred = false;
            self.grid.row = -1;
        }
        if row == self.grid.row && col == self.grid.col {
            return;
        }
        if self.url >= 0 {
            self.out(b"\x1b]8;;\x1b\\");
            self.url = -1i32;
            self.print_attr_id = -1i32;
        }
        if row >= self.grid.height || col >= self.grid.width {
            // The cursor of a screen that was larger: the terminal stops at its edge, so where the
            // cursor is now is not known and the next move must be absolute.
            self.terminfo_print_num(Cap::CursorAddress, row, col, 0);
            self.grid.row = -1;
            return;
        }
        if row == 0 && col == 0 {
            self.terminfo_out(Cap::CursorHome);
            self.move_to(row, col);
            return;
        }
        if self.grid.row != -1 {
            // The cost of CR plus one or two characters can beat a leftward move.
            if (col == 0 && self.grid.col != 0)
                || (row == self.grid.row
                    && ((col == 1 && self.grid.col > 2) || (col == 2 && self.grid.col > 5))
                    && self.cheap_to_print(row, 0, col))
            {
                self.terminfo_out(Cap::CarriageReturn);
                self.grid.col = 0;
            }
            let motion = if row == self.grid.row
                && col < self.grid.col
                && (self.immediate_wrap_after_last_column || self.grid.col < self.width)
            {
                Some((self.grid.col - col, 4, Cap::CursorLeft, Cap::ParmLeftCursor))
            } else if row == self.grid.row && col > self.grid.col {
                Some((
                    col - self.grid.col,
                    2,
                    Cap::CursorRight,
                    Cap::ParmRightCursor,
                ))
            } else if col == self.grid.col && row > self.grid.row {
                Some((row - self.grid.row, 4, Cap::CursorDown, Cap::ParmDownCursor))
            } else if col == self.grid.col && row < self.grid.row {
                Some((self.grid.row - row, 2, Cap::CursorUp, Cap::ParmUpCursor))
            } else {
                None
            };
            if let Some((distance, limit, one, many)) = motion {
                if distance <= limit {
                    for _ in 0..distance {
                        self.terminfo_out(one);
                    }
                } else {
                    self.terminfo_print_num(many, distance, 0, 0);
                }
                self.move_to(row, col);
                return;
            }
        }
        self.terminfo_print_num(Cap::CursorAddress, row, col, 0);
        self.move_to(row, col);
    }

    pub(super) fn print_spaces(&mut self, width: i32) {
        self.spaces(width as usize);
        self.printed(width);
        if self.immediate_wrap_after_last_column {
            self.final_column_wrap();
        }
    }

    fn print_cell_at_pos(&mut self, row: i32, col: i32, cell: Cell, double: bool) {
        let data = cell.data;
        if self.grid.row == -1 && data == 0 {
            return;
        }
        self.goto_to_print(row, col);
        let ascii = controller::schar_get_ascii(data);
        if !double && ascii != 0 {
            self.print_cell_bytes(&[ascii as u8], cell.attr);
            return;
        }
        let mut buf = [0u8; 32];
        let len = controller::schar_write_into(data, &mut buf);
        let mut ambiguous = utf_ambiguous_slice(&buf[..len], |c| reovim_input_unicode_property(c));
        if double && (ambiguous || utf_char2cells(controller::schar_get_first_codepoint(data)) == 1)
        {
            ambiguous = true;
            self.update_attrs(cell.attr);
            self.print_spaces(2);
            self.cursor_goto(row, col);
        }
        self.print_cell_bytes(&buf[..len], cell.attr);
        if ambiguous {
            self.grid.row = -1;
        }
    }

    pub(super) fn clear_region(&mut self, top: i32, bot: i32, left: i32, right: i32, attr: i32) {
        if self.set_default_colors {
            self.update_attrs(attr);
        } else {
            self.terminfo_out(Cap::ExitAttributeMode);
        }
        let clear = self.can_clear_attr;
        let at_end = right == self.width;
        if clear && left == 0 && at_end && bot == self.height {
            if top == 0 {
                self.terminfo_out(Cap::ClearScreen);
                self.move_to(0, 0);
            } else {
                self.cursor_goto(top, 0);
                self.terminfo_out(Cap::ClrEos);
            }
            return;
        }
        let width = right - left;
        for row in top..bot {
            self.cursor_goto(row, left);
            if clear && at_end {
                self.terminfo_out(Cap::ClrEol);
            } else if clear && width >= 5 && self.can_erase_chars {
                self.terminfo_print_num(Cap::EraseChars, width, 0, 0);
            } else {
                self.print_spaces(width);
            }
        }
    }

    pub(super) fn set_scroll_region(&mut self, top: i32, bot: i32, left: i32, right: i32) {
        self.terminfo_print_num(Cap::ChangeScrollRegion, top, bot, 0);
        if left != 0 || right != self.width - 1 {
            self.set_term_mode(69, true);
            self.terminfo_print_num(Cap::SetLrMargin, left, right, 0);
        }
        self.grid.row = -1;
    }

    pub(super) fn reset_scroll_region(&mut self, fullwidth: bool) {
        let reset = self.reset_scroll_region;
        if reset.is_empty() {
            self.terminfo_print_num(Cap::ChangeScrollRegion, 0, self.height - 1, 0);
        } else {
            self.out(reset);
        }
        if !fullwidth {
            self.terminfo_print_num(Cap::SetLrMargin, 0, self.width - 1, 0);
            self.set_term_mode(69, false);
        }
        self.grid.row = -1;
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
        use reovim_base::unicode::utf_ambiguous_slice;
        use reovim_base::utf8::decode_with_length_slice;

        fn mock_property(c: i32) -> u32 {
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

        assert_eq!(decode_with_length_slice(b"A").1, i32::from(b'A'));
        assert_eq!(decode_with_length_slice("─".as_bytes()).1, 0x2500);
        assert_eq!(decode_with_length_slice(b"\xff").1, 0xff);

        assert!(!utf_ambiguous_slice(b"A", mock_property));
        assert!(utf_ambiguous_slice("─".as_bytes(), mock_property));
        assert!(utf_ambiguous_slice("😀".as_bytes(), mock_property));
        // ASCII followed by VS-16 (U+FE0F = EF B8 8F) is ambiguous.
        assert!(utf_ambiguous_slice(b"#\xef\xb8\x8f", mock_property));

        // Every single-byte ASCII schar (1..=127) is non-ambiguous and width 1,
        // matching the ASCII fast path in `reovim_tui_print_cell_at_pos`.
        for b in 1u8..=127 {
            let data = u32::from_ne_bytes([b, 0, 0, 0]);
            assert_eq!(super::controller::schar_get_ascii(data), b as i8);
            assert_eq!(decode_with_length_slice(&[b]).1, i32::from(b));
            assert!(!utf_ambiguous_slice(&[b], mock_property));
        }
    }
}
