//! Retired `highlight.c`: under REOVIM_RUST_CORE the C file no longer compiles. Its 28
//! exported entry points, `reovim_highlight_core_host`, the dictionary host it named, the
//! file-scope attribute tables and the static C callbacks the hosts named live here.
//! Every scalar host field is the value of the original C initializer on the build target
//! (checked by `tests/render_retired_highlight_verify.py`).
#![allow(non_upper_case_globals)]
use super::{
    ApiArray, ApiDict, ApiError, ApiObject, ApiString, Arena, HlAttrs, Map, Set,
    dictionary::{self, KeyHighlight, KeyTerm},
    namespace,
};
use ::core::ffi::c_void;
use reovim_base::SyncCell;

// C globals and host tables the original initializers named, and the generated C
// functions the static callbacks called; other modules spell some of them with other
// pointee types.
use crate::upcalls_l6_ui::reovim_upcall_l6u_c_hl_attr_define as ui_call_hl_attr_define;

/// `HLF_COUNT` and `MAX_TYPENR` (highlight_defs.h, vim_defs.h).
pub(super) const HLF_COUNT: i32 = 76;
pub(super) const MAX_TYPENR: i32 = 65535;
/// `HLF_INACTIVE`, `HLF_NFLOAT`, `HLF_PNI`, `HLF_PST`, `HLF_BORDER` (highlight_defs.h).
pub(super) const HLF_INACTIVE: i32 = 60;
pub(super) const HLF_NFLOAT: i32 = 62;
pub(super) const HLF_PNI: i32 = 41;
pub(super) const HLF_PST: i32 = 50;
pub(super) const HLF_BORDER: i32 = 64;
/// `win_T` field offsets of the original initializer, in `window_offsets[]` order:
/// w_ns_hl, w_ns_hl_active, w_ns_hl_attr, w_hl_needs_update, w_floating,
/// w_config.external, w_hl_attr_normal, w_p_winbl, w_config.border,
/// w_config.border_hl_ids, w_config.border_attr, w_config.shadow, w_hl_attr_normalnc.
pub(super) const WINDOW_OFFSETS: [usize; 13] = [
    24, 32, 40, 100, 10417, 10472, 92, 1192, 10488, 10748, 10780, 10489, 96,
];
/// `KEYSET_OPTIDX_highlight__*` (generated keysets_defs.h), in the C `masks[]` order:
/// reverse bold italic underline undercurl underdouble underdotted underdashed standout
/// strikethrough altfont dim blink conceal overline fg_indexed bg_indexed nocombine default
/// fg foreground bg background sp special blend link link_global cterm ctermfg ctermbg
/// fallback.
pub use reovim_state::highlight::core::retired::MASKS;

// File-scope state of the retired C file (`SET_INIT`/`MAP_INIT` are all zero).
pub(super) static hlstate_active: SyncCell<bool> = SyncCell::new(false);
// SAFETY: `Set`/`Map` are C-layout POD structs whose all-zero bit pattern is `SET_INIT`/`MAP_INIT`.
pub(super) static attr_entries: SyncCell<Set> = SyncCell::new(unsafe { ::core::mem::zeroed() });
// SAFETY: `Map` is a C-layout POD struct whose all-zero bit pattern is `MAP_INIT`.
pub(super) static combine_attr_entries: SyncCell<Map> =
    SyncCell::new(unsafe { ::core::mem::zeroed() });
// SAFETY: `Map` is a C-layout POD struct whose all-zero bit pattern is `MAP_INIT`.
pub(super) static blend_attr_entries: SyncCell<Map> =
    SyncCell::new(unsafe { ::core::mem::zeroed() });
// SAFETY: `Map` is a C-layout POD struct whose all-zero bit pattern is `MAP_INIT`.
pub(super) static blendthrough_attr_entries: SyncCell<Map> =
    SyncCell::new(unsafe { ::core::mem::zeroed() });
// SAFETY: `Set` is a C-layout POD struct whose all-zero bit pattern is `SET_INIT`.
pub(super) static urls: SyncCell<Set> = SyncCell::new(unsafe { ::core::mem::zeroed() });
// SAFETY: `Map` is a C-layout POD struct whose all-zero bit pattern is `MAP_INIT`.
pub(super) static ns_hls: SyncCell<Map> = SyncCell::new(unsafe { ::core::mem::zeroed() });
// SAFETY: `Map` is a C-layout POD struct whose all-zero bit pattern is `MAP_INIT`.
pub(super) static ns_hl_attr: SyncCell<Map> = SyncCell::new(unsafe { ::core::mem::zeroed() });
pub(super) static reovim_attribute_recursive: SyncCell<bool> = SyncCell::new(false);
pub(super) static reovim_namespace_recursive: SyncCell<i32> = SyncCell::new(0);

/// The static C callbacks `reovim_hl_cterm_definition`, `reovim_hl_define`,
/// `reovim_hl_remote_group` and `reovim_hl_convert_definition`, ported. The three
/// `reovim_api_indirect_*` fields named Rust `C-unwind` functions; the `C` ABI entries below
/// call them directly.
pub(super) unsafe extern "C" fn reovim_hl_cterm_definition(
    dict: *mut KeyTerm,
    values: ApiDict,
    err: *mut ApiError,
) -> bool {
    unsafe {
        crate::upcalls_l6_api::reovim_upcall_l6a_hl_cterm_dict_to_keydict(dict.cast(), values, err)
    }
}
pub(super) unsafe extern "C" fn reovim_hl_define(
    id: i32,
    rgb: HlAttrs,
    cterm: HlAttrs,
    info: ApiArray,
) {
    unsafe { ui_call_hl_attr_define(i64::from(id), rgb, cterm, info) }
}
pub(super) unsafe extern "C" fn reovim_hl_remote_group(ui: *mut c_void, name: ApiString, id: i64) {
    unsafe { crate::upcalls_l6_api::reovim_upcall_l6a_remote_ui_hl_group_set(ui.cast(), name, id) }
}
pub(super) unsafe extern "C" fn reovim_hl_convert_definition(
    dict: *mut c_void,
    values: ApiDict,
    err: *mut ApiError,
) -> bool {
    unsafe { crate::upcalls_l6_api::reovim_upcall_l6a_hl_dict_to_keydict(dict, values, err) }
}
pub(super) unsafe extern "C" fn hl_invalid_attribute(err: *mut ApiError, id: i64) {
    unsafe {
        crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_hl_invalid_attribute(
            err, id,
        )
    }
}
pub(super) unsafe extern "C" fn hl_remote_define(
    ui: *mut c_void,
    id: i64,
    rgb: HlAttrs,
    cterm: HlAttrs,
    info: ApiArray,
) {
    unsafe {
        crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_hl_remote_define(
            ui, id, rgb, cterm, info,
        )
    }
}
// SAFETY: the tables are immutable; their pointers name process-lifetime data and code.
// C entry points of the retired file.
macro_rules! entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
 /// # Safety
 /// Retains the C entry point of the retired `highlight.c`; same contract as the C function.
 #[unsafe(export_name = $c)] pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
}}
entry!("highlight_init",entry_highlight_init,()->(),super::highlight_init());
entry!("highlight_use_hlstate",entry_highlight_use_hlstate,()->bool,super::highlight_use_hlstate());
entry!("ui_send_all_hls",entry_ui_send_all_hls,(ui:*mut c_void)->(),super::ui_send_all_hls(ui));
entry!("hl_get_syn_attr",entry_hl_get_syn_attr,(ns_id:i32,idx:i32,at_en:HlAttrs)->i32,
    super::hl_get_syn_attr(ns_id,idx,at_en));
entry!("ns_hl_def",entry_ns_hl_def,(ns_id:i32,hl_id:i32,attrs:HlAttrs,link_id:i32,
    dict:*mut KeyHighlight)->(),namespace::ns_hl_def(ns_id,hl_id,attrs,link_id,dict));
entry!("ns_get_hl",entry_ns_get_hl,(ns_hl:*mut i32,hl_id:i32,link:bool,nodefault:bool)->i32,
    namespace::ns_get_hl(ns_hl,hl_id,link,nodefault));
entry!("hl_check_ns",entry_hl_check_ns,()->bool,namespace::hl_check_ns());
entry!("win_check_ns_hl",entry_win_check_ns_hl,(wp:*mut c_void)->bool,
    namespace::win_check_ns_hl(wp));
entry!("hl_ns_get_attrs",entry_hl_ns_get_attrs,(ns_id:i32,hl_id:i32,optional:*mut bool,
    attrs:*mut HlAttrs)->bool,namespace::hl_ns_get_attrs(ns_id,hl_id,optional,attrs));
entry!("hl_get_ui_attr",entry_hl_get_ui_attr,(ns_id:i32,idx:i32,final_id:i32,optional:bool)->i32,
    super::hl_get_ui_attr(ns_id,idx,final_id,optional));
entry!("hl_apply_winblend",entry_hl_apply_winblend,(winbl:i32,attr:i32)->i32,
    super::hl_apply_winblend(winbl,attr));
entry!("update_window_hl",entry_update_window_hl,(wp:*mut c_void,invalid:bool)->(),
    namespace::update_window_hl(wp,invalid));
entry!("update_ns_hl",entry_update_ns_hl,(ns_id:i32)->(),namespace::update_ns_hl(ns_id));
entry!("win_bg_attr",entry_win_bg_attr,(wp:*mut c_void)->i32,namespace::win_bg_attr(wp));
entry!("hl_get_underline",entry_hl_get_underline,()->i32,super::hl_get_underline());
entry!("hl_add_url",entry_hl_add_url,(attr:i32,url:*const u8)->i32,super::hl_add_url(attr,url));
entry!("hl_get_url",entry_hl_get_url,(index:u32)->*const u8,super::hl_get_url(index));
entry!("hl_get_term_attr",entry_hl_get_term_attr,(aep:*mut HlAttrs)->i32,
    super::hl_get_term_attr(aep));
entry!("clear_hl_tables",entry_clear_hl_tables,(reinit:bool)->(),super::clear_hl_tables(reinit));
entry!("hl_invalidate_blends",entry_hl_invalidate_blends,()->(),super::hl_invalidate_blends());
entry!("hl_combine_attr",entry_hl_combine_attr,(char_attr:i32,prim_attr:i32)->i32,
    super::hl_combine_attr(char_attr,prim_attr));
entry!("hl_blend_attrs",entry_hl_blend_attrs,(back_attr:i32,front_attr:i32,through:*mut bool)->i32,
    super::hl_blend_attrs(back_attr,front_attr,through));
entry!("syn_attr2entry",entry_syn_attr2entry,(attr:i32)->HlAttrs,super::syn_attr2entry(attr));
entry!("hl_get_attr_by_id",entry_hl_get_attr_by_id,(attr_id:i64,rgb:bool,arena:*mut Arena,
    err:*mut ApiError)->ApiDict,super::hl_get_attr_by_id(attr_id,rgb,arena,err));
entry!("hlattrs2dict",entry_hlattrs2dict,(hl:*mut ApiDict,hl_attrs:*mut ApiDict,ae:HlAttrs,
    use_rgb:bool,short_keys:bool)->(),dictionary::hlattrs2dict(hl,hl_attrs,ae,use_rgb,short_keys));
entry!("dict2hlattrs",entry_dict2hlattrs,(dict:*mut KeyHighlight,use_rgb:bool,link_id:*mut i32,
    base:*mut HlAttrs,err:*mut ApiError)->HlAttrs,
    dictionary::dict2hlattrs(dict,use_rgb,link_id,base,err));
entry!("object_to_color",entry_object_to_color,(val:ApiObject,key:*mut u8,rgb:bool,
    err:*mut ApiError)->i32,dictionary::object_to_color(val,key,rgb,err));
entry!("hl_inspect",entry_hl_inspect,(attr:i32,arena:*mut Arena)->ApiArray,
    super::hl_inspect(attr,arena));
