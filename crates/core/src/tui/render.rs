//! Terminal cursor motion, cell widths, and region clearing.
pub(super) mod events;
use super::{
    Tui, out,
    output::{self, reovim_tui_terminfo_out as ti, reovim_tui_terminfo_print_num as num},
    read, reovim_tui_modes, reovim_tui_set_term_mode, write,
};
use crate::grid::tui::{Cell, Grid};
use core::ffi::CStr;

#[repr(C)]
struct Render {
    grid: usize,
    width: usize,
    height: usize,
    immediate_wrap_after_last_column: usize,
    url: usize,
    default_attr: usize,
    rgb: usize,
    set_default_colors: usize,
    can_clear_attr: usize,
    can_erase_chars: usize,
    reset_scroll_region: usize,
    cursor_home: i32,
    carriage_return: i32,
    cursor_left: i32,
    parm_left_cursor: i32,
    cursor_right: i32,
    parm_right_cursor: i32,
    cursor_down: i32,
    parm_down_cursor: i32,
    cursor_up: i32,
    parm_up_cursor: i32,
    cursor_address: i32,
    exit_attribute_mode: i32,
    clear_screen: i32,
    clr_eos: i32,
    clr_eol: i32,
    erase_chars: i32,
    change_scroll_region: i32,
    set_lr_margin: i32,
    attrs: unsafe extern "C" fn(Tui, i32),
    differ: unsafe extern "C" fn(Tui, i32, i32, bool) -> bool,
}
unsafe extern "C" {
    static reovim_tui_render: Render;
    fn schar_get_ascii(c: u32) -> i8;
    fn schar_get(buf: *mut u8, c: u32) -> usize;
    fn utf_ptr2char(buf: *const u8) -> i32;
    fn utf_ambiguous_width(buf: *const u8) -> bool;
    fn utf_char2cells(c: i32) -> i32;
}
pub(super) unsafe fn grid(tui: Tui) -> *mut Grid {
    unsafe { tui.byte_add(reovim_tui_render.grid).cast() }
}
unsafe fn move_to(g: *mut Grid, row: i32, col: i32) {
    unsafe {
        (*g).row = row;
        (*g).col = col;
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_tui_final_column_wrap(tui: Tui) {
    unsafe {
        let h = &reovim_tui_render;
        let g = grid(tui);
        if (*g).row != -1 && (*g).col == read::<i32>(tui, h.width) {
            (*g).col = 0;
            if (*g).row < read::<i32>(tui, h.height).min((*g).height - 1) {
                (*g).row += 1;
            }
        }
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_tui_print_cell(tui: Tui, buf: *const u8, attr: i32) {
    unsafe {
        let h = &reovim_tui_render;
        let immediate = read::<bool>(tui, h.immediate_wrap_after_last_column);
        if !immediate {
            reovim_tui_final_column_wrap(tui);
        }
        (h.attrs)(tui, attr);
        out(tui, CStr::from_ptr(buf.cast()).to_bytes());
        (*grid(tui)).col += 1;
        if immediate {
            reovim_tui_final_column_wrap(tui);
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_tui_cheap_to_print(tui: Tui, row: i32, col: i32, next: i32) -> bool {
    unsafe {
        let h = &reovim_tui_render;
        let line = *(*grid(tui)).cells.add(row as usize);
        for c in col..col + next {
            let cell = *line.add(c as usize);
            if (h.differ)(
                tui,
                cell.attr,
                read(tui, reovim_tui_modes.attr),
                read(tui, h.rgb),
            ) && read::<bool>(tui, h.default_attr)
                || schar_get_ascii(cell.data) == 0
            {
                return false;
            }
        }
        true
    }
}

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_tui_cursor_goto(tui: Tui, row: i32, col: i32) {
    unsafe {
        let h = &reovim_tui_render;
        let g = grid(tui);
        if row == (*g).row && col == (*g).col {
            return;
        }
        if read::<i32>(tui, h.url) >= 0 {
            out(tui, b"\x1b]8;;\x1b\\");
            write(tui, h.url, -1i32);
            write(tui, reovim_tui_modes.attr, -1i32);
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

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_tui_print_spaces(tui: Tui, width: i32) {
    unsafe {
        output::spaces(tui, width as usize);
        (*grid(tui)).col += width;
        if read::<bool>(tui, reovim_tui_render.immediate_wrap_after_last_column) {
            reovim_tui_final_column_wrap(tui);
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_tui_print_cell_at_pos(
    tui: Tui,
    row: i32,
    col: i32,
    cell: *const Cell,
    double: bool,
) {
    unsafe {
        let g = grid(tui);
        if (*g).row == -1 && (*cell).data == 0 {
            return;
        }
        reovim_tui_cursor_goto(tui, row, col);
        let mut buf = [0u8; 32];
        schar_get(buf.as_mut_ptr(), (*cell).data);
        let c = utf_ptr2char(buf.as_ptr());
        let mut ambiguous = utf_ambiguous_width(buf.as_ptr());
        if double && (ambiguous || utf_char2cells(c) == 1) {
            ambiguous = true;
            (reovim_tui_render.attrs)(tui, (*cell).attr);
            reovim_tui_print_spaces(tui, 2);
            reovim_tui_cursor_goto(tui, row, col);
        }
        reovim_tui_print_cell(tui, buf.as_ptr(), (*cell).attr);
        if ambiguous {
            (*g).row = -1;
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_tui_clear_region(
    tui: Tui,
    top: i32,
    bot: i32,
    left: i32,
    right: i32,
    attr: i32,
) {
    unsafe {
        let h = &reovim_tui_render;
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
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_tui_set_scroll_region(
    tui: Tui,
    top: i32,
    bot: i32,
    left: i32,
    right: i32,
) {
    unsafe {
        let h = &reovim_tui_render;
        num(tui, h.change_scroll_region, top, bot, 0);
        if left != 0 || right != read::<i32>(tui, h.width) - 1 {
            reovim_tui_set_term_mode(tui, 69, true);
            num(tui, h.set_lr_margin, left, right, 0);
        }
        (*grid(tui)).row = -1;
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_tui_reset_scroll_region(tui: Tui, fullwidth: bool) {
    unsafe {
        let h = &reovim_tui_render;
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
