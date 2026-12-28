//! Native entry adapters call grid controllers directly.
pub use super::grid_line_clear_end as reovim_grid_grid_line_clear_end;
pub use super::grid_line_cursor_goto as reovim_grid_grid_line_cursor_goto;
pub use super::grid_line_fill as reovim_grid_grid_line_fill;
pub use super::grid_line_flush as reovim_grid_grid_line_flush;
pub use super::grid_line_flush_if_valid_row as reovim_grid_grid_line_flush_if_valid_row;
pub use super::grid_line_mirror as reovim_grid_grid_line_mirror;
pub use super::grid_line_put_schar as reovim_grid_grid_line_put_schar;
pub use super::schar_from_char as reovim_grid_schar_from_char;
use super::*;
/// Returns the ASCII byte of `sc`, or `0` if non-ASCII.
pub fn reovim_grid_schar_get_ascii(sc: u32) -> i8 {
    schar_get_ascii(sc)
}
pub use super::schar_get_first_codepoint as reovim_grid_schar_get_first_codepoint;
pub use super::schar_len as reovim_grid_schar_len;
/// Reports whether `sc` refers to a multi-byte cached glyph.
pub fn reovim_grid_schar_high(sc: u32) -> bool {
    schar_high(sc)
}
pub use super::schar_cache_clear as reovim_grid_schar_cache_clear;
pub use super::schar_cache_clear_if_full as reovim_grid_schar_cache_clear_if_full;

pub use super::grid_line_puts as reovim_grid_grid_line_puts;

pub use super::schar_cells as reovim_grid_schar_cells;

pub use super::grid_free_all_mem as reovim_grid_grid_free_all_mem;

pub(crate) mod direct {
    pub(crate) use crate::grid::retired::entry_schar_get_adv as schar_get_adv;
}
