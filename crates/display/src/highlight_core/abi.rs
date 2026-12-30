//! Native ABI entries; controllers call each other directly in Rust.
pub use super::{
    highlight_use_hlstate as reovim_hlcore_highlight_use_hlstate,
    hl_combine_attr as reovim_hlcore_hl_combine_attr,
    hl_get_underline as reovim_hlcore_hl_get_underline,
    hl_invalidate_blends as reovim_hlcore_hl_invalidate_blends,
    namespace::{
        hl_check_ns as reovim_hlcore_hl_check_ns,
        update_window_hl as reovim_hlcore_update_window_hl,
        win_bg_attr as reovim_hlcore_win_bg_attr, win_check_ns_hl as reovim_hlcore_win_check_ns_hl,
    },
};

pub mod direct {
    pub(crate) use super::super::highlight_init;
}
