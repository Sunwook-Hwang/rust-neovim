//! Native ABI entries; controllers call each other directly in Rust.
use super::*;
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hlcore_hl_inspect_impl(
    arr: *mut ApiArray,
    attr: i32,
    arena: *mut Arena,
    host: *const Host,
) {
    unsafe { hl_inspect_impl(arr, attr, arena, &*host) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hlcore_hl_inspect_size(attr: i32, host: *const Host) -> usize {
    unsafe { hl_inspect_size(attr, &*host) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hlcore_hl_inspect(
    attr: i32,
    arena: *mut Arena,
    host: *const Host,
) -> ApiArray {
    unsafe { hl_inspect(attr, arena, &*host) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hlcore_object_to_color(
    val: ApiObject,
    key: *mut u8,
    rgb: bool,
    err: *mut ApiError,
    host: *const Host,
) -> i32 {
    unsafe { dictionary::object_to_color(val, key, rgb, err, &*host) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hlcore_dict2hlattrs(
    dict: *mut dictionary::KeyHighlight,
    use_rgb: bool,
    link_id: *mut i32,
    base: *mut HlAttrs,
    err: *mut ApiError,
    host: *const Host,
) -> HlAttrs {
    unsafe { dictionary::dict2hlattrs(dict, use_rgb, link_id, base, err, &*host) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hlcore_hlattrs2dict(
    hl: *mut ApiDict,
    hl_attrs: *mut ApiDict,
    ae: HlAttrs,
    use_rgb: bool,
    short_keys: bool,
    host: *const Host,
) {
    unsafe { dictionary::hlattrs2dict(hl, hl_attrs, ae, use_rgb, short_keys, &*host) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hlcore_hl_get_attr_by_id(
    attr_id: i64,
    rgb: bool,
    arena: *mut Arena,
    err: *mut ApiError,
    host: *const Host,
) -> ApiDict {
    unsafe { hl_get_attr_by_id(attr_id, rgb, arena, err, &*host) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hlcore_syn_attr2entry(attr: i32, host: *const Host) -> HlAttrs {
    unsafe { syn_attr2entry(attr, &*host) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hlcore_hl_blend_attrs(
    back_attr: i32,
    front_attr: i32,
    through: *mut bool,
    host: *const Host,
) -> i32 {
    unsafe { hl_blend_attrs(back_attr, front_attr, through, &*host) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hlcore_get_colors_force(
    attrs: HlAttrs,
    host: *const Host,
) -> HlAttrs {
    unsafe { get_colors_force(attrs, &*host) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hlcore_hl_combine_attr(
    char_attr: i32,
    prim_attr: i32,
    host: *const Host,
) -> i32 {
    unsafe { hl_combine_attr(char_attr, prim_attr, &*host) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hlcore_hl_invalidate_blends(host: *const Host) {
    unsafe { hl_invalidate_blends(&*host) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hlcore_clear_hl_tables(reinit: bool, host: *const Host) {
    unsafe { clear_hl_tables(reinit, &*host) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hlcore_hl_get_term_attr(
    aep: *mut HlAttrs,
    host: *const Host,
) -> i32 {
    unsafe { hl_get_term_attr(aep, &*host) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hlcore_hl_get_url(index: u32, host: *const Host) -> *const u8 {
    unsafe { hl_get_url(index, &*host) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hlcore_hl_add_url(
    attr: i32,
    url: *const u8,
    host: *const Host,
) -> i32 {
    unsafe { hl_add_url(attr, url, &*host) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hlcore_hl_get_underline(host: *const Host) -> i32 {
    unsafe { hl_get_underline(&*host) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hlcore_win_bg_attr(wp: *mut c_void, host: *const Host) -> i32 {
    unsafe { namespace::win_bg_attr(wp, &*host) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hlcore_update_ns_hl(ns_id: i32, host: *const Host) {
    unsafe { namespace::update_ns_hl(ns_id, &*host) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hlcore_update_window_hl(
    wp: *mut c_void,
    invalid: bool,
    host: *const Host,
) {
    unsafe { namespace::update_window_hl(wp, invalid, &*host) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hlcore_hl_apply_winblend(
    winbl: i32,
    attr: i32,
    host: *const Host,
) -> i32 {
    unsafe { hl_apply_winblend(winbl, attr, &*host) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hlcore_hl_get_ui_attr(
    ns_id: i32,
    idx: i32,
    final_id: i32,
    optional: bool,
    host: *const Host,
) -> i32 {
    unsafe { hl_get_ui_attr(ns_id, idx, final_id, optional, &*host) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hlcore_hl_ns_get_attrs(
    ns_id: i32,
    hl_id: i32,
    optional: *mut bool,
    attrs: *mut HlAttrs,
    host: *const Host,
) -> bool {
    unsafe { namespace::hl_ns_get_attrs(ns_id, hl_id, optional, attrs, &*host) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hlcore_win_check_ns_hl(wp: *mut c_void, host: *const Host) -> bool {
    unsafe { namespace::win_check_ns_hl(wp, &*host) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hlcore_hl_check_ns(host: *const Host) -> bool {
    unsafe { namespace::hl_check_ns(&*host) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hlcore_ns_get_hl(
    ns_hl: *mut i32,
    hl_id: i32,
    link: bool,
    nodefault: bool,
    host: *const Host,
) -> i32 {
    unsafe { namespace::ns_get_hl(ns_hl, hl_id, link, nodefault, &*host) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hlcore_ns_hl_def(
    ns_id: i32,
    hl_id: i32,
    attrs: HlAttrs,
    link_id: i32,
    dict: *mut dictionary::KeyHighlight,
    host: *const Host,
) {
    unsafe { namespace::ns_hl_def(ns_id, hl_id, attrs, link_id, dict, &*host) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hlcore_hl_get_syn_attr(
    ns_id: i32,
    idx: i32,
    at_en: HlAttrs,
    host: *const Host,
) -> i32 {
    unsafe { hl_get_syn_attr(ns_id, idx, at_en, &*host) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hlcore_ui_send_all_hls(ui: *mut c_void, host: *const Host) {
    unsafe { ui_send_all_hls(ui, &*host) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hlcore_get_attr_entry(entry: Entry, host: *const Host) -> i32 {
    unsafe { get_attr_entry(entry, &*host) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hlcore_highlight_use_hlstate(host: *const Host) -> bool {
    unsafe { highlight_use_hlstate(&*host) }
}
/// # Safety
/// Native parameters and host satisfy the corresponding controller contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_hlcore_highlight_init(host: *const Host) {
    unsafe { highlight_init(&*host) }
}

pub(crate) mod direct {
    use super::{
        HlAttrs, reovim_hlcore_highlight_init, reovim_hlcore_hl_add_url,
        reovim_hlcore_hl_combine_attr, reovim_hlcore_hl_get_term_attr,
    };

    pub(crate) unsafe fn highlight_init() {
        unsafe { reovim_hlcore_highlight_init(crate::host_tables::highlight_core()) }
    }

    pub(crate) unsafe fn hl_add_url(attr: i32, url: *const u8) -> i32 {
        unsafe { reovim_hlcore_hl_add_url(attr, url, crate::host_tables::highlight_core()) }
    }

    pub(crate) unsafe fn hl_combine_attr(char_attr: i32, prim_attr: i32) -> i32 {
        unsafe {
            reovim_hlcore_hl_combine_attr(
                char_attr,
                prim_attr,
                crate::host_tables::highlight_core(),
            )
        }
    }

    pub(crate) unsafe fn hl_get_term_attr(aep: *mut HlAttrs) -> i32 {
        unsafe { reovim_hlcore_hl_get_term_attr(aep, crate::host_tables::highlight_core()) }
    }
}
