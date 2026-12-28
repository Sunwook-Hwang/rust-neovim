//! Retired `highlight.c`: under REOVIM_RUST_CORE the C file no longer compiles. Its 28
//! exported entry points, `reovim_highlight_core_host`, the dictionary host it named, the
//! file-scope attribute tables and the static C callbacks the hosts named live here.
//! Every scalar host field is the value of the original C initializer on the build target
//! (checked by `tests/render_retired_highlight_verify.py`).
#![allow(non_upper_case_globals)]
use super::{
    ApiArray, ApiDict, ApiError, ApiObject, ApiPair, Arena, HlAttrs,
    dictionary::{self, KeyHighlight},
    namespace,
};
use ::core::mem;
use reovim_base::cstr_arg::CStrArg;

/// `HLF_COUNT` and `MAX_TYPENR` (highlight_defs.h, vim_defs.h).
pub(super) const HLF_COUNT: i32 = 76;
pub(super) const MAX_TYPENR: i32 = 65535;
/// `HLF_INACTIVE`, `HLF_NFLOAT`, `HLF_PNI`, `HLF_PST`, `HLF_BORDER` (highlight_defs.h).
pub(super) const HLF_INACTIVE: i32 = 60;
pub(super) const HLF_NFLOAT: i32 = 62;
pub(super) const HLF_PNI: i32 = 41;
pub(super) const HLF_PST: i32 = 50;
pub(super) const HLF_BORDER: i32 = 64;
/// `KEYSET_OPTIDX_highlight__*` (generated keysets_defs.h), in the C `masks[]` order:
/// reverse bold italic underline undercurl underdouble underdotted underdashed standout
/// strikethrough altfont dim blink conceal overline fg_indexed bg_indexed nocombine default
/// fg foreground bg background sp special blend link link_global cterm ctermfg ctermbg
/// fallback.
pub use reovim_state::highlight::core::retired::MASKS;

/// The functions of the crates above that define and announce a highlight.
pub(super) use crate::upcalls_l6_api::reovim_upcall_l6a_dict_to_key as dict_to_key;
pub(super) use crate::upcalls_l6_ui::reovim_upcall_l6u_c_hl_attr_define as reovim_hl_define;
// SAFETY: the tables are immutable; their pointers name process-lifetime data and code.
// C entry points of the retired file.
macro_rules! safe_entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
 /// C entry point of the retired `highlight.c`.
 #[unsafe(export_name = $c)] pub extern "C-unwind" fn $name($($arg:$ty),*)->$ret{$body}
}}
safe_entry!("highlight_init",entry_highlight_init,()->(),super::highlight_init());
safe_entry!("highlight_use_hlstate",entry_highlight_use_hlstate,()->bool,super::highlight_use_hlstate_safe());
safe_entry!("hl_get_syn_attr",entry_hl_get_syn_attr,(ns_id:i32,idx:i32,at_en:HlAttrs)->i32,
    super::hl_get_syn_attr_safe(ns_id,idx,at_en));
safe_entry!("ns_hl_def",entry_ns_hl_def,(ns_id:i32,hl_id:i32,attrs:HlAttrs,link_id:i32,
dict:Option<&KeyHighlight>)->(),match dict {
    Some(dict)=>namespace::ns_hl_def(ns_id,hl_id,attrs,link_id,dict),
    None if ns_id!=0=>namespace::define_in_namespace(ns_id,hl_id,attrs,link_id),
    None=>(),
});
safe_entry!("ns_get_hl",entry_ns_get_hl,(ns_hl:&mut i32,hl_id:i32,link:bool,nodefault:bool)->i32,
    namespace::ns_get_hl(ns_hl,hl_id,link,nodefault));
safe_entry!("hl_check_ns",entry_hl_check_ns,()->bool,namespace::hl_check_ns());
safe_entry!("hl_ns_get_attrs",entry_hl_ns_get_attrs,(ns_id:i32,hl_id:i32,optional:Option<&mut bool>,
attrs:&mut HlAttrs)->bool,
match namespace::ns_group_attrs(ns_id,hl_id,optional.unwrap_or(&mut true)) {
    Some(found)=>{*attrs=found;true}
    None=>false,
});
safe_entry!("hl_get_ui_attr",entry_hl_get_ui_attr,(ns_id:i32,idx:i32,final_id:i32,optional:bool)->i32,
    super::hl_get_ui_attr(ns_id,idx,final_id,optional));
safe_entry!("hl_apply_winblend",entry_hl_apply_winblend,(winbl:i32,attr:i32)->i32,
    super::hl_apply_winblend_safe(winbl,attr));
safe_entry!("update_ns_hl",entry_update_ns_hl,(ns_id:i32)->(),namespace::update_ns_hl(ns_id));
safe_entry!("hl_get_underline",entry_hl_get_underline,()->i32,super::hl_get_underline_safe());
safe_entry!("hl_add_url",entry_hl_add_url,(attr:i32,url:CStrArg<'_>)->i32,
    super::hl_add_url_bytes(attr,url.text().to_bytes()));
safe_entry!("hl_get_url",entry_hl_get_url,(index: u32)->*const u8,super::hl_get_url(index));
safe_entry!("hl_get_term_attr",entry_hl_get_term_attr,(aep:&HlAttrs)->i32,
    super::term_attr(*aep));
safe_entry!("clear_hl_tables",entry_clear_hl_tables,(reinit:bool)->(),super::clear_hl_tables_safe(reinit));
safe_entry!("hl_invalidate_blends",entry_hl_invalidate_blends,()->(),super::hl_invalidate_blends());
safe_entry!("hl_combine_attr",entry_hl_combine_attr,(char_attr:i32,prim_attr:i32)->i32,
    super::hl_combine_attr_safe(char_attr,prim_attr));
safe_entry!("hl_blend_attrs",entry_hl_blend_attrs,(back_attr:i32,front_attr:i32,through:&mut bool)->i32,
    super::hl_blend_attrs_safe(back_attr,front_attr,through));
safe_entry!("syn_attr2entry",entry_syn_attr2entry,(attr:i32)->HlAttrs,super::syn_attr2entry_safe(attr));
safe_entry!("hl_get_attr_by_id",entry_hl_get_attr_by_id,(attr_id:i64,rgb:bool,arena:Option<&mut Arena>,
    err:&mut ApiError)->ApiDict,super::hl_get_attr_by_id_safe(attr_id,rgb,arena,err));
safe_entry!("dict2hlattrs",entry_dict2hlattrs,(dict:&KeyHighlight,use_rgb:bool,link_id:Option<&mut i32>,
    base:Option<&HlAttrs>,err:&mut ApiError)->HlAttrs,
    dictionary::dict2hlattrs(dict,use_rgb,link_id,base,err));
safe_entry!("object_to_color",entry_object_to_color,(val:ApiObject,key:CStrArg<'_>,rgb:bool,
    err:&mut ApiError)->i32,
    dictionary::object_to_color(&val,key.text(),rgb,err));
safe_entry!("hl_inspect",entry_hl_inspect,(attr:i32,arena:Option<&mut Arena>)->ApiArray,
    super::hl_inspect_safe(attr,arena));

/// C entry point for `hlattrs2dict`; Rust callers use [`dictionary::collect_hlattrs_entries`].
///
/// # Safety
/// `hl` (and `hl_attrs` when non-null and distinct from `hl`) point to live `ApiDict` buffers with
/// capacity >= 24.
#[unsafe(export_name = "hlattrs2dict")]
pub unsafe extern "C-unwind" fn entry_hlattrs2dict(
    hl: *mut ApiDict,
    hl_attrs: *mut ApiDict,
    ae: HlAttrs,
    use_rgb: bool,
    short_keys: bool,
) {
    // SAFETY: Caller passes live `ApiDict` pointers with capacity >= 24.
    unsafe {
        let dict_ref = &mut *hl;
        let dict_slots = if dict_ref.capacity == 0 || dict_ref.items.is_null() {
            &mut []
        } else {
            core::slice::from_raw_parts_mut(
                dict_ref.items.cast::<mem::MaybeUninit<ApiPair>>(),
                dict_ref.capacity,
            )
        };
        let attrs_target = if hl_attrs.is_null() || hl_attrs == hl {
            None
        } else {
            let attrs_ref = &mut *hl_attrs;
            let attrs_slots = if attrs_ref.capacity == 0 || attrs_ref.items.is_null() {
                &mut []
            } else {
                core::slice::from_raw_parts_mut(
                    attrs_ref.items.cast::<mem::MaybeUninit<ApiPair>>(),
                    attrs_ref.capacity,
                )
            };
            Some((attrs_slots, &mut attrs_ref.size))
        };
        debug_assert!(
            dict_slots.len() >= 24 && attrs_target.as_ref().is_none_or(|(s, _)| s.len() >= 24)
        );
        dictionary::write_hlattrs_to_slices(
            ae,
            use_rgb,
            short_keys,
            (dict_slots, &mut dict_ref.size),
            attrs_target,
        );
    }
}
