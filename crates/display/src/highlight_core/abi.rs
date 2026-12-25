//! Native ABI entries; controllers call each other directly in Rust.
pub use super::{
    dictionary::dict2hlattrs as reovim_hlcore_dict2hlattrs,
    highlight_use_hlstate as reovim_hlcore_highlight_use_hlstate,
    hl_blend_attrs as reovim_hlcore_hl_blend_attrs,
    hl_combine_attr as reovim_hlcore_hl_combine_attr,
    hl_get_underline as reovim_hlcore_hl_get_underline,
    hl_invalidate_blends as reovim_hlcore_hl_invalidate_blends,
    namespace::{
        hl_check_ns as reovim_hlcore_hl_check_ns, ns_hl_def as reovim_hlcore_ns_hl_def,
        update_window_hl as reovim_hlcore_update_window_hl,
        win_bg_attr as reovim_hlcore_win_bg_attr, win_check_ns_hl as reovim_hlcore_win_check_ns_hl,
    },
    ui_send_all_hls as reovim_hlcore_ui_send_all_hls,
};

pub mod direct {
    pub(crate) use super::super::highlight_init;
    pub use super::super::{hl_add_url, hl_get_term_attr};
}
