//! Native ABI entries; controllers call each other directly in Rust.
use super::*;
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
pub unsafe extern "C" fn reovim_hlcore_hl_inspect_impl(
    arr: *mut ApiArray,
    attr: i32,
    arena: *mut Arena,
) {
    unsafe { hl_inspect_impl(arr, attr, arena) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
pub unsafe extern "C" fn reovim_hlcore_hl_inspect_size(attr: i32) -> usize {
    unsafe { hl_inspect_size(attr) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
pub unsafe extern "C" fn reovim_hlcore_hl_inspect(attr: i32, arena: *mut Arena) -> ApiArray {
    unsafe { hl_inspect(attr, arena) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
pub unsafe extern "C" fn reovim_hlcore_object_to_color(
    val: ApiObject,
    key: *mut u8,
    rgb: bool,
    err: *mut ApiError,
) -> i32 {
    unsafe { dictionary::object_to_color(val, key, rgb, err) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
pub unsafe extern "C" fn reovim_hlcore_dict2hlattrs(
    dict: *mut dictionary::KeyHighlight,
    use_rgb: bool,
    link_id: *mut i32,
    base: *mut HlAttrs,
    err: *mut ApiError,
) -> HlAttrs {
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { dictionary::dict2hlattrs(dict, use_rgb, link_id, base, err) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
pub unsafe extern "C" fn reovim_hlcore_hlattrs2dict(
    hl: *mut ApiDict,
    hl_attrs: *mut ApiDict,
    ae: HlAttrs,
    use_rgb: bool,
    short_keys: bool,
) {
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { dictionary::hlattrs2dict(hl, hl_attrs, ae, use_rgb, short_keys) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
pub unsafe extern "C" fn reovim_hlcore_hl_get_attr_by_id(
    attr_id: i64,
    rgb: bool,
    arena: *mut Arena,
    err: *mut ApiError,
) -> ApiDict {
    unsafe { hl_get_attr_by_id(attr_id, rgb, arena, err) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
pub unsafe extern "C" fn reovim_hlcore_syn_attr2entry(attr: i32) -> HlAttrs {
    unsafe { syn_attr2entry(attr) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
pub unsafe extern "C" fn reovim_hlcore_hl_blend_attrs(
    back_attr: i32,
    front_attr: i32,
    through: *mut bool,
) -> i32 {
    unsafe { hl_blend_attrs(back_attr, front_attr, through) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
pub unsafe extern "C" fn reovim_hlcore_get_colors_force(attrs: HlAttrs) -> HlAttrs {
    unsafe { get_colors_force(attrs) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
pub unsafe extern "C" fn reovim_hlcore_hl_combine_attr(char_attr: i32, prim_attr: i32) -> i32 {
    unsafe { hl_combine_attr(char_attr, prim_attr) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
pub unsafe extern "C" fn reovim_hlcore_hl_invalidate_blends() {
    unsafe { hl_invalidate_blends() }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
pub unsafe extern "C" fn reovim_hlcore_clear_hl_tables(reinit: bool) {
    unsafe { clear_hl_tables(reinit) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
pub unsafe extern "C" fn reovim_hlcore_hl_get_term_attr(aep: *mut HlAttrs) -> i32 {
    unsafe { hl_get_term_attr(aep) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
pub unsafe extern "C" fn reovim_hlcore_hl_get_url(index: u32) -> *const u8 {
    unsafe { hl_get_url(index) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
pub unsafe extern "C" fn reovim_hlcore_hl_add_url(attr: i32, url: *const u8) -> i32 {
    unsafe { hl_add_url(attr, url) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
pub unsafe extern "C" fn reovim_hlcore_hl_get_underline() -> i32 {
    unsafe { hl_get_underline() }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
pub unsafe extern "C" fn reovim_hlcore_win_bg_attr(wp: *mut c_void) -> i32 {
    unsafe { namespace::win_bg_attr(wp) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
pub unsafe extern "C" fn reovim_hlcore_update_ns_hl(ns_id: i32) {
    unsafe { namespace::update_ns_hl(ns_id) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
pub unsafe extern "C" fn reovim_hlcore_update_window_hl(wp: *mut c_void, invalid: bool) {
    unsafe { namespace::update_window_hl(wp, invalid) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
pub unsafe extern "C" fn reovim_hlcore_hl_apply_winblend(winbl: i32, attr: i32) -> i32 {
    unsafe { hl_apply_winblend(winbl, attr) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
pub unsafe extern "C" fn reovim_hlcore_hl_get_ui_attr(
    ns_id: i32,
    idx: i32,
    final_id: i32,
    optional: bool,
) -> i32 {
    unsafe { hl_get_ui_attr(ns_id, idx, final_id, optional) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
pub unsafe extern "C" fn reovim_hlcore_hl_ns_get_attrs(
    ns_id: i32,
    hl_id: i32,
    optional: *mut bool,
    attrs: *mut HlAttrs,
) -> bool {
    unsafe { namespace::hl_ns_get_attrs(ns_id, hl_id, optional, attrs) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
pub unsafe extern "C" fn reovim_hlcore_win_check_ns_hl(wp: *mut c_void) -> bool {
    unsafe { namespace::win_check_ns_hl(wp) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
pub unsafe extern "C" fn reovim_hlcore_hl_check_ns() -> bool {
    unsafe { namespace::hl_check_ns() }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
pub unsafe extern "C" fn reovim_hlcore_ns_get_hl(
    ns_hl: *mut i32,
    hl_id: i32,
    link: bool,
    nodefault: bool,
) -> i32 {
    unsafe { namespace::ns_get_hl(ns_hl, hl_id, link, nodefault) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
pub unsafe extern "C" fn reovim_hlcore_ns_hl_def(
    ns_id: i32,
    hl_id: i32,
    attrs: HlAttrs,
    link_id: i32,
    dict: *mut dictionary::KeyHighlight,
) {
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { namespace::ns_hl_def(ns_id, hl_id, attrs, link_id, dict) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
pub unsafe extern "C" fn reovim_hlcore_hl_get_syn_attr(
    ns_id: i32,
    idx: i32,
    at_en: HlAttrs,
) -> i32 {
    unsafe { hl_get_syn_attr(ns_id, idx, at_en) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
pub unsafe extern "C" fn reovim_hlcore_ui_send_all_hls(ui: *mut c_void) {
    unsafe { ui_send_all_hls(ui) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
pub unsafe extern "C" fn reovim_hlcore_get_attr_entry(entry: Entry) -> i32 {
    unsafe { get_attr_entry(entry) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
pub unsafe extern "C" fn reovim_hlcore_highlight_use_hlstate() -> bool {
    unsafe { highlight_use_hlstate() }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
pub unsafe extern "C" fn reovim_hlcore_highlight_init() {
    unsafe { highlight_init() }
}

pub mod direct {
    use super::{
        HlAttrs, reovim_hlcore_highlight_init, reovim_hlcore_hl_add_url,
        reovim_hlcore_hl_combine_attr, reovim_hlcore_hl_get_term_attr,
    };

    pub(crate) unsafe fn highlight_init() {
        unsafe { reovim_hlcore_highlight_init() }
    }

    pub unsafe fn hl_add_url(attr: i32, url: *const u8) -> i32 {
        unsafe { reovim_hlcore_hl_add_url(attr, url) }
    }

    pub unsafe fn hl_combine_attr(char_attr: i32, prim_attr: i32) -> i32 {
        unsafe { reovim_hlcore_hl_combine_attr(char_attr, prim_attr) }
    }

    pub unsafe fn hl_get_term_attr(aep: *mut HlAttrs) -> i32 {
        unsafe { reovim_hlcore_hl_get_term_attr(aep) }
    }
}
