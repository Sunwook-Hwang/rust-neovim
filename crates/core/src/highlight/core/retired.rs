//! Retired `highlight.c`: under REOVIM_RUST_CORE the C file no longer compiles. Its 28
//! exported entry points, `reovim_highlight_core_host`, the dictionary host it named, the
//! file-scope attribute tables and the static C callbacks the hosts named live here.
//! Every scalar host field is the value of the original C initializer on the build target
//! (checked by `tests/render_retired_highlight_verify.py`).
#![allow(non_upper_case_globals)]
use super::{
    ApiArray, ApiDict, ApiError, ApiObject, ApiString, Arena, HlAttrs, Host, Map, Set,
    dictionary::{self, KeyHighlight, KeyTerm},
    namespace,
};
use ::core::ffi::c_void;

use crate::api::{helpers, incoming, ui};

// C globals and host tables the original initializers named, and the generated C
// functions the static callbacks called; other modules spell some of them with other
// pointee types.
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static reovim_allocation_host: u8;
    static reovim_array_host: u8;
    static reovim_highlight_group_boundary_host: u8;
    static reovim_decor_provider_host: u8;
    static mut highlight_attr: i32;
    static mut highlight_attr_last: i32;
    static mut hl_attr_active: *mut i32;
    static hlf_names: *const u8;
    static ns_hl_fast: i32;
    static mut ns_hl_win: i32;
    static ns_hl_global: i32;
    static mut ns_hl_active: i32;
    static mut need_highlight_changed: bool;
    static mut curwin: *mut c_void;
    static p_pb: i64;
    static mut must_redraw_pum: bool;
    fn ui_call_hl_attr_define(id: i64, rgb: HlAttrs, cterm: HlAttrs, info: ApiArray);
    fn KeyDict_highlight_get_field(text: *const u8, len: usize) -> *mut helpers::Key;
    fn KeyDict_highlight_cterm_get_field(text: *const u8, len: usize) -> *mut helpers::Key;
}

/// `HLF_COUNT` and `MAX_TYPENR` (highlight_defs.h, vim_defs.h).
const HLF_COUNT: i32 = 76;
const MAX_TYPENR: i32 = 65535;
/// `HLF_INACTIVE`, `HLF_NFLOAT`, `HLF_PNI`, `HLF_PST`, `HLF_BORDER` (highlight_defs.h).
const HLF_INACTIVE: i32 = 60;
const HLF_NFLOAT: i32 = 62;
const HLF_PNI: i32 = 41;
const HLF_PST: i32 = 50;
const HLF_BORDER: i32 = 64;
/// `win_T` field offsets of the original initializer, in `window_offsets[]` order:
/// w_ns_hl, w_ns_hl_active, w_ns_hl_attr, w_hl_needs_update, w_floating,
/// w_config.external, w_hl_attr_normal, w_p_winbl, w_config.border,
/// w_config.border_hl_ids, w_config.border_attr, w_config.shadow, w_hl_attr_normalnc.
const WINDOW_OFFSETS: [usize; 13] = [
    24, 32, 40, 100, 10417, 10472, 92, 1192, 10488, 10748, 10780, 10489, 96,
];
/// `KEYSET_OPTIDX_highlight__*` (generated keysets_defs.h), in the C `masks[]` order:
/// reverse bold italic underline undercurl underdouble underdotted underdashed standout
/// strikethrough altfont dim blink conceal overline fg_indexed bg_indexed nocombine default
/// fg foreground bg background sp special blend link link_global cterm ctermfg ctermbg
/// fallback.
const KEYSET_OPTIDX: [u32; 32] = [
    14, 6, 12, 26, 25, 34, 33, 32, 23, 35, 16, 4, 10, 17, 22, 30, 28, 24, 15, 2, 29, 1, 27, 3, 18,
    8, 7, 31, 11, 19, 20, 21,
];
const fn masks() -> [u64; 32] {
    let mut out = [0; 32];
    let mut i = 0;
    while i < 32 {
        out[i] = 1 << KEYSET_OPTIDX[i];
        i += 1;
    }
    out
}

// File-scope state of the retired C file (`SET_INIT`/`MAP_INIT` are all zero).
static mut hlstate_active: bool = false;
static mut attr_entries: Set = unsafe { ::core::mem::zeroed() };
static mut combine_attr_entries: Map = unsafe { ::core::mem::zeroed() };
static mut blend_attr_entries: Map = unsafe { ::core::mem::zeroed() };
static mut blendthrough_attr_entries: Map = unsafe { ::core::mem::zeroed() };
static mut urls: Set = unsafe { ::core::mem::zeroed() };
static mut ns_hls: Map = unsafe { ::core::mem::zeroed() };
static mut ns_hl_attr: Map = unsafe { ::core::mem::zeroed() };
static mut reovim_attribute_recursive: bool = false;
static mut reovim_namespace_recursive: i32 = 0;

/// The static C callbacks `reovim_hl_cterm_definition`, `reovim_hl_define`,
/// `reovim_hl_remote_group` and `reovim_hl_convert_definition`, ported. The three
/// `reovim_api_indirect_*` fields named Rust `C-unwind` functions; the `C` ABI entries below
/// call them directly.
unsafe extern "C" fn reovim_hl_cterm_definition(
    dict: *mut KeyTerm,
    values: ApiDict,
    err: *mut ApiError,
) -> bool {
    unsafe {
        helpers::entry_api_dict_to_keydict(
            dict.cast(),
            KeyDict_highlight_cterm_get_field,
            values,
            err,
        )
    }
}
unsafe extern "C" fn reovim_hl_define(id: i32, rgb: HlAttrs, cterm: HlAttrs, info: ApiArray) {
    unsafe { ui_call_hl_attr_define(i64::from(id), rgb, cterm, info) }
}
unsafe extern "C" fn reovim_hl_remote_group(ui: *mut c_void, name: ApiString, id: i64) {
    unsafe { ui::remote_ui_hl_group_set(ui.cast(), name, id) }
}
unsafe extern "C" fn reovim_hl_convert_definition(
    dict: *mut c_void,
    values: ApiDict,
    err: *mut ApiError,
) -> bool {
    unsafe { helpers::entry_api_dict_to_keydict(dict, KeyDict_highlight_get_field, values, err) }
}
unsafe extern "C" fn hl_dictionary_error(
    err: *mut ApiError,
    code: i32,
    key: *const u8,
    text: *const u8,
) {
    unsafe { incoming::reovim_api_indirect_reovim_hl_dictionary_error(err, code, key, text) }
}
unsafe extern "C" fn hl_invalid_attribute(err: *mut ApiError, id: i64) {
    unsafe { incoming::reovim_api_indirect_reovim_hl_invalid_attribute(err, id) }
}
unsafe extern "C" fn hl_remote_define(
    ui: *mut c_void,
    id: i64,
    rgb: HlAttrs,
    cterm: HlAttrs,
    info: ApiArray,
) {
    unsafe { incoming::reovim_api_indirect_reovim_hl_remote_define(ui, id, rgb, cterm, info) }
}
/// The ported callbacks, in `CALLBACKS` order of `tests/render_retired_highlight_verify.py`.
#[repr(transparent)]
pub struct Callback(*const ());
// SAFETY: immutable code address.
unsafe impl Sync for Callback {}
#[unsafe(no_mangle)]
pub static reovim_highlight_native_callbacks: [Callback; 7] = [
    Callback(reovim_hl_cterm_definition as *const ()),
    Callback(reovim_hl_define as *const ()),
    Callback(reovim_hl_remote_group as *const ()),
    Callback(reovim_hl_convert_definition as *const ()),
    Callback(hl_dictionary_error as *const ()),
    Callback(hl_invalid_attribute as *const ()),
    Callback(hl_remote_define as *const ()),
];

// SAFETY: the tables are immutable; their pointers name process-lifetime data and code.
unsafe impl Sync for dictionary::Host {}
unsafe impl Sync for Host {}
/// The file-static `reovim_highlight_dictionary_host`; exported (under its C name) only so
/// the verify test can read it.
#[unsafe(no_mangle)]
pub static reovim_highlight_dictionary_host: dictionary::Host = dictionary::Host {
    masks: masks(),
    convert_cterm: reovim_hl_cterm_definition,
    error: hl_dictionary_error,
};
#[unsafe(no_mangle)]
pub static reovim_highlight_core_host: Host = Host {
    allocation: (&raw const reovim_allocation_host).cast(),
    arrays: (&raw const reovim_array_host).cast(),
    groups: (&raw const reovim_highlight_group_boundary_host).cast(),
    providers: (&raw const reovim_decor_provider_host).cast(),
    dictionary: &raw const reovim_highlight_dictionary_host,
    entries: &raw mut attr_entries,
    combine: &raw mut combine_attr_entries,
    blend: &raw mut blend_attr_entries,
    through: &raw mut blendthrough_attr_entries,
    urls: &raw mut urls,
    namespace_colors: &raw mut ns_hls,
    namespace_attrs: &raw mut ns_hl_attr,
    active: &raw mut hlstate_active,
    recursive: &raw mut reovim_attribute_recursive,
    namespace_recursive: &raw mut reovim_namespace_recursive,
    attributes: &raw mut highlight_attr,
    last_attributes: &raw mut highlight_attr_last,
    active_attributes: &raw mut hl_attr_active,
    names: &raw const hlf_names,
    count: HLF_COUNT,
    max_entries: MAX_TYPENR,
    constants: [HLF_INACTIVE, HLF_NFLOAT, HLF_PNI, HLF_PST, HLF_BORDER, 0],
    ns_fast: &raw const ns_hl_fast,
    ns_win: &raw mut ns_hl_win,
    ns_global: &raw const ns_hl_global,
    ns_active: &raw mut ns_hl_active,
    need_changed: &raw mut need_highlight_changed,
    current_window: &raw mut curwin,
    popup_blend: &raw const p_pb,
    redraw_popup: &raw mut must_redraw_pum,
    window_offsets: WINDOW_OFFSETS,
    define: reovim_hl_define,
    remote_define: hl_remote_define,
    remote_group: reovim_hl_remote_group,
    invalid_attribute: hl_invalid_attribute,
    convert_definition: reovim_hl_convert_definition,
    too_many_text: c"E424: Too many different highlighting attributes in use"
        .as_ptr()
        .cast(),
};

// C entry points of the retired file.
const H: &Host = &reovim_highlight_core_host;
macro_rules! entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
 /// # Safety
 /// Retains the C entry point of the retired `highlight.c`; same contract as the C function.
 #[unsafe(export_name = $c)] pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
}}
entry!("highlight_init",entry_highlight_init,()->(),super::highlight_init(H));
entry!("highlight_use_hlstate",entry_highlight_use_hlstate,()->bool,super::highlight_use_hlstate(H));
entry!("ui_send_all_hls",entry_ui_send_all_hls,(ui:*mut c_void)->(),super::ui_send_all_hls(ui,H));
entry!("hl_get_syn_attr",entry_hl_get_syn_attr,(ns_id:i32,idx:i32,at_en:HlAttrs)->i32,
    super::hl_get_syn_attr(ns_id,idx,at_en,H));
entry!("ns_hl_def",entry_ns_hl_def,(ns_id:i32,hl_id:i32,attrs:HlAttrs,link_id:i32,
    dict:*mut KeyHighlight)->(),namespace::ns_hl_def(ns_id,hl_id,attrs,link_id,dict,H));
entry!("ns_get_hl",entry_ns_get_hl,(ns_hl:*mut i32,hl_id:i32,link:bool,nodefault:bool)->i32,
    namespace::ns_get_hl(ns_hl,hl_id,link,nodefault,H));
entry!("hl_check_ns",entry_hl_check_ns,()->bool,namespace::hl_check_ns(H));
entry!("win_check_ns_hl",entry_win_check_ns_hl,(wp:*mut c_void)->bool,
    namespace::win_check_ns_hl(wp,H));
entry!("hl_ns_get_attrs",entry_hl_ns_get_attrs,(ns_id:i32,hl_id:i32,optional:*mut bool,
    attrs:*mut HlAttrs)->bool,namespace::hl_ns_get_attrs(ns_id,hl_id,optional,attrs,H));
entry!("hl_get_ui_attr",entry_hl_get_ui_attr,(ns_id:i32,idx:i32,final_id:i32,optional:bool)->i32,
    super::hl_get_ui_attr(ns_id,idx,final_id,optional,H));
entry!("hl_apply_winblend",entry_hl_apply_winblend,(winbl:i32,attr:i32)->i32,
    super::hl_apply_winblend(winbl,attr,H));
entry!("update_window_hl",entry_update_window_hl,(wp:*mut c_void,invalid:bool)->(),
    namespace::update_window_hl(wp,invalid,H));
entry!("update_ns_hl",entry_update_ns_hl,(ns_id:i32)->(),namespace::update_ns_hl(ns_id,H));
entry!("win_bg_attr",entry_win_bg_attr,(wp:*mut c_void)->i32,namespace::win_bg_attr(wp,H));
entry!("hl_get_underline",entry_hl_get_underline,()->i32,super::hl_get_underline(H));
entry!("hl_add_url",entry_hl_add_url,(attr:i32,url:*const u8)->i32,super::hl_add_url(attr,url,H));
entry!("hl_get_url",entry_hl_get_url,(index:u32)->*const u8,super::hl_get_url(index,H));
entry!("hl_get_term_attr",entry_hl_get_term_attr,(aep:*mut HlAttrs)->i32,
    super::hl_get_term_attr(aep,H));
entry!("clear_hl_tables",entry_clear_hl_tables,(reinit:bool)->(),super::clear_hl_tables(reinit,H));
entry!("hl_invalidate_blends",entry_hl_invalidate_blends,()->(),super::hl_invalidate_blends(H));
entry!("hl_combine_attr",entry_hl_combine_attr,(char_attr:i32,prim_attr:i32)->i32,
    super::hl_combine_attr(char_attr,prim_attr,H));
entry!("hl_blend_attrs",entry_hl_blend_attrs,(back_attr:i32,front_attr:i32,through:*mut bool)->i32,
    super::hl_blend_attrs(back_attr,front_attr,through,H));
entry!("syn_attr2entry",entry_syn_attr2entry,(attr:i32)->HlAttrs,super::syn_attr2entry(attr,H));
entry!("hl_get_attr_by_id",entry_hl_get_attr_by_id,(attr_id:i64,rgb:bool,arena:*mut Arena,
    err:*mut ApiError)->ApiDict,super::hl_get_attr_by_id(attr_id,rgb,arena,err,H));
entry!("hlattrs2dict",entry_hlattrs2dict,(hl:*mut ApiDict,hl_attrs:*mut ApiDict,ae:HlAttrs,
    use_rgb:bool,short_keys:bool)->(),dictionary::hlattrs2dict(hl,hl_attrs,ae,use_rgb,short_keys,H));
entry!("dict2hlattrs",entry_dict2hlattrs,(dict:*mut KeyHighlight,use_rgb:bool,link_id:*mut i32,
    base:*mut HlAttrs,err:*mut ApiError)->HlAttrs,
    dictionary::dict2hlattrs(dict,use_rgb,link_id,base,err,H));
entry!("object_to_color",entry_object_to_color,(val:ApiObject,key:*mut u8,rgb:bool,
    err:*mut ApiError)->i32,dictionary::object_to_color(val,key,rgb,err,H));
entry!("hl_inspect",entry_hl_inspect,(attr:i32,arena:*mut Arena)->ApiArray,
    super::hl_inspect(attr,arena,H));
