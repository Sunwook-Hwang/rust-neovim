//! Native entry adapters call grid controllers directly.
pub use super::grid_alloc as reovim_grid_grid_alloc;
pub use super::grid_clear as reovim_grid_grid_clear;
pub use super::grid_del_lines as reovim_grid_grid_del_lines;
pub use super::grid_free as reovim_grid_grid_free;
pub use super::grid_ins_lines as reovim_grid_grid_ins_lines;
pub use super::grid_line_clear_end as reovim_grid_grid_line_clear_end;
pub use super::grid_line_cursor_goto as reovim_grid_grid_line_cursor_goto;
pub use super::grid_line_fill as reovim_grid_grid_line_fill;
pub use super::grid_line_flush as reovim_grid_grid_line_flush;
pub use super::grid_line_flush_if_valid_row as reovim_grid_grid_line_flush_if_valid_row;
pub use super::grid_line_getchar as reovim_grid_grid_line_getchar;
pub use super::grid_line_mirror as reovim_grid_grid_line_mirror;
pub use super::grid_line_put_schar as reovim_grid_grid_line_put_schar;
pub use super::grid_put_linebuf as reovim_grid_grid_put_linebuf;
pub use super::linebuf_mirror as reovim_grid_linebuf_mirror;
pub use super::schar_from_char as reovim_grid_schar_from_char;
pub use super::screengrid_line_start as reovim_grid_screengrid_line_start;
use super::*;
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_grid_line_start(view: *mut View, row: i32) {
    unsafe {
        let mut row = row;
        let mut col = 0;
        let g = grid_adjust(view, &mut row, &mut col);
        screengrid_line_start(g, row, col)
    }
}
pub use super::grid_clear_line as reovim_grid_grid_clear_line;
pub use super::grid_getchar as reovim_grid_grid_getchar;
pub use super::grid_invalidate as reovim_grid_grid_invalidate;
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_schar_get_ascii(sc: u32) -> i8 {
    schar_get_ascii(sc)
}
pub use super::schar_get_adv as reovim_grid_schar_get_adv;
pub use super::schar_get_first_codepoint as reovim_grid_schar_get_first_codepoint;
pub use super::schar_len as reovim_grid_schar_len;
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_schar_get(buf_out: *mut u8, sc: u32) -> usize {
    unsafe {
        let mut p = buf_out;
        let len = schar_get_adv(&mut p, sc);
        *p = 0;
        len
    }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_schar_high(sc: u32) -> bool {
    schar_high(sc)
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_schar_cache_clear() {
    unsafe {
        crate::decoration::reovim_decor_check_invalid_glyphs();
        crate::grid::retired::reovim_grid_glyph_clear();
        if !crate::options::reovim_check_chars_options().is_null() {
            abort();
        }
    }
}
pub use super::schar_cache_clear_if_full as reovim_grid_schar_cache_clear_if_full;
pub use super::schar_from_buf as reovim_grid_schar_from_buf;
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_schar_from_str(str: *const u8) -> u32 {
    unsafe {
        if str.is_null() {
            0
        } else {
            schar_from_buf(str, crate::garray::string_len(str))
        }
    }
}
pub use super::grid_adjust as reovim_grid_grid_adjust;

pub use super::grid_assign_handle as reovim_grid_grid_assign_handle;

pub use super::grid_line_puts as reovim_grid_grid_line_puts;

pub use super::line_do_arabic_shape as reovim_grid_line_do_arabic_shape;

pub use super::schar_cells as reovim_grid_schar_cells;

pub use super::get_win_by_grid_handle as reovim_grid_get_win_by_grid_handle;

pub use super::grid_draw_border as reovim_grid_grid_draw_border;

pub use super::win_grid_alloc as reovim_grid_win_grid_alloc;

pub use super::grid_free_all_mem as reovim_grid_grid_free_all_mem;

pub(crate) mod direct {
    pub(crate) use super::reovim_grid_schar_get_adv as schar_get_adv;
}
