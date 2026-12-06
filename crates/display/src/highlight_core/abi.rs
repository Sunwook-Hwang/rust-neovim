//! Native ABI entries; controllers call each other directly in Rust.
pub use super::{
    clear_hl_tables as reovim_hlcore_clear_hl_tables,
    dictionary::{
        dict2hlattrs as reovim_hlcore_dict2hlattrs, hlattrs2dict as reovim_hlcore_hlattrs2dict,
        object_to_color as reovim_hlcore_object_to_color,
    },
    get_attr_entry as reovim_hlcore_get_attr_entry,
    get_colors_force as reovim_hlcore_get_colors_force,
    highlight_init as reovim_hlcore_highlight_init,
    highlight_use_hlstate as reovim_hlcore_highlight_use_hlstate,
    hl_add_url as reovim_hlcore_hl_add_url, hl_apply_winblend as reovim_hlcore_hl_apply_winblend,
    hl_blend_attrs as reovim_hlcore_hl_blend_attrs,
    hl_combine_attr as reovim_hlcore_hl_combine_attr,
    hl_get_attr_by_id as reovim_hlcore_hl_get_attr_by_id,
    hl_get_syn_attr as reovim_hlcore_hl_get_syn_attr,
    hl_get_term_attr as reovim_hlcore_hl_get_term_attr,
    hl_get_ui_attr as reovim_hlcore_hl_get_ui_attr,
    hl_get_underline as reovim_hlcore_hl_get_underline, hl_get_url as reovim_hlcore_hl_get_url,
    hl_inspect as reovim_hlcore_hl_inspect, hl_inspect_impl as reovim_hlcore_hl_inspect_impl,
    hl_inspect_size as reovim_hlcore_hl_inspect_size,
    hl_invalidate_blends as reovim_hlcore_hl_invalidate_blends,
    namespace::{
        hl_check_ns as reovim_hlcore_hl_check_ns, hl_ns_get_attrs as reovim_hlcore_hl_ns_get_attrs,
        ns_get_hl as reovim_hlcore_ns_get_hl, ns_hl_def as reovim_hlcore_ns_hl_def,
        update_ns_hl as reovim_hlcore_update_ns_hl,
        update_window_hl as reovim_hlcore_update_window_hl,
        win_bg_attr as reovim_hlcore_win_bg_attr, win_check_ns_hl as reovim_hlcore_win_check_ns_hl,
    },
    syn_attr2entry as reovim_hlcore_syn_attr2entry,
    ui_send_all_hls as reovim_hlcore_ui_send_all_hls,
};

pub mod direct {
    pub(crate) use super::reovim_hlcore_highlight_init as highlight_init;
    pub use super::{
        reovim_hlcore_hl_add_url as hl_add_url, reovim_hlcore_hl_combine_attr as hl_combine_attr,
        reovim_hlcore_hl_get_term_attr as hl_get_term_attr,
    };
}
