//! Remaining string option callbacks and completion entry bodies.
use super::*;
use crate::typed_refs::{BufferRef, WindowRef, buf, win};
// Batch 24 z2: former `StringHost` scalar fields, initialized in `options/retired.rs`.
/// `offsetof(win_T,w_p_cc)`
pub(crate) const COLORCOLUMN_OFFSET: usize = win::COLORCOLUMN.offset();
/// `offsetof(buf_T,b_p_csl)` (BACKSLASH_IN_FILENAME only; 0 otherwise)
pub(crate) const SLASH_OFFSET: usize = 0;
/// `STL_IN_ICON`
pub(crate) const ICON_FLAG: i32 = 1;
/// `STL_IN_TITLE`
pub(crate) const TITLE_FLAG: i32 = 2;
option_cb!(reovim_check_ff_value,(value:*mut u8)->i32,{i32::from(string_flags(bytes(value),super::option_retired::table::OPT_FF_VALUES,false).is_some())});
option_cb!(reovim_check_string_option,(slot:*mut *mut u8)->(),{if (*slot).is_null() {*slot=crate::options::host::empty()}});
option_cb!(reovim_free_string_option,(value:*mut u8)->(),{free_option(value)});
option_cb!(reovim_valid_filetype,(value:*const u8)->bool,{super::parse::is_valid_option_name(bytes(value),b".-_")});
option_cb!(reovim_did_set_bufhidden,(args:*mut OptionSet)->*const u8,{if string_flags(bytes(BufferRef::from_raw_unchecked((*args).buffer).read(buf::HIDDEN).cast_const()),super::option_retired::table::OPT_BH_VALUES,false).is_some() {ptr::null()} else {crate::options::host::invalid_argument()}});
option_cb!(reovim_did_set_cinoptions,(args:*mut OptionSet)->*const u8,{crate::upcalls_l5_edit::reovim_upcall_l5e_ci_parse_cino((*args).buffer);ptr::null()});
option_cb!(reovim_did_set_colorcolumn,(args:*mut OptionSet)->*const u8,{let window=(*args).window;let slot=(*args).variable.as_ptr().cast::<*mut u8>();crate::value::window::reovim_check_colorcolumn(*slot,if slot==WindowRef::from_raw_unchecked(window).field(win::COLORCOLUMN) {window} else {ptr::null_mut()})});
option_cb!(reovim_did_set_completeslash,(args:*mut OptionSet)->*const u8,{let slash_global: *mut *mut u8 = ptr::null_mut(); let slash_values: *const *const u8 = ptr::null(); if reovim_opt_strings_flags(*slash_global,slash_values,ptr::null_mut(),false)!=1 || reovim_opt_strings_flags(load((*args).buffer,SLASH_OFFSET),slash_values,ptr::null_mut(),false)!=1 {crate::options::host::invalid_argument()} else {ptr::null()}});
option_cb!(reovim_did_set_diffopt,(args:*mut OptionSet)->*const u8,{let _=args;if crate::upcalls_l2::reovim_upcall_l2_diffopt_changed()==0 {crate::options::host::invalid_argument()} else {ptr::null()}});
option_cb!(reovim_did_set_spellcapcheck,(args:*mut OptionSet)->*const u8,{super::retired::reovim_spell_compile_cap_direct(WindowRef::from_raw_unchecked((*args).window).read(win::SYNTAX))});
option_cb!(reovim_did_set_iconstring,(args:*mut OptionSet)->*const u8,{reovim_did_set_titleiconstring(args,ICON_FLAG)});
option_cb!(reovim_did_set_titlestring,(args:*mut OptionSet)->*const u8,{reovim_did_set_titleiconstring(args,TITLE_FLAG)});

option_cb!(reovim_did_set_concealcursor,(args:*mut OptionSet)->*const u8,{reovim_did_set_option_listflag(option_text(&*args).read().as_ptr().cast(),c"nvic".as_ptr().cast_mut().cast(),(*args).error,(*args).error_capacity)});
option_cb!(reovim_expand_set_concealcursor,(args:*mut c_void,count:*mut i32,matches:*mut *mut *mut u8)->i32,{reovim_expand_set_opt_listflag(args.cast(),c"nvic".as_ptr().cast_mut().cast(),count,matches)});

option_cb!(reovim_did_set_cpoptions,(args:*mut OptionSet)->*const u8,{reovim_did_set_option_listflag(option_text(&*args).read().as_ptr().cast(),c"aAbBcCdDeEfFiIJKlLmMnoOpPqrRsStuvWxXyZ$!%+>;~_".as_ptr().cast_mut().cast(),(*args).error,(*args).error_capacity)});
option_cb!(reovim_expand_set_cpoptions,(args:*mut c_void,count:*mut i32,matches:*mut *mut *mut u8)->i32,{reovim_expand_set_opt_listflag(args.cast(),c"aAbBcCdDeEfFiIJKlLmMnoOpPqrRsStuvWxXyZ$!%+>;~_".as_ptr().cast_mut().cast(),count,matches)});

option_cb!(reovim_did_set_formatoptions,(args:*mut OptionSet)->*const u8,{reovim_did_set_option_listflag(option_text(&*args).read().as_ptr().cast(),c"tcro/q2vlb1mMBn,aw]jp".as_ptr().cast_mut().cast(),(*args).error,(*args).error_capacity)});
option_cb!(reovim_expand_set_formatoptions,(args:*mut c_void,count:*mut i32,matches:*mut *mut *mut u8)->i32,{reovim_expand_set_opt_listflag(args.cast(),c"tcro/q2vlb1mMBn,aw]jp".as_ptr().cast_mut().cast(),count,matches)});

option_cb!(reovim_did_set_mouse,(args:*mut OptionSet)->*const u8,{reovim_did_set_option_listflag(option_text(&*args).read().as_ptr().cast(),c"anvichr".as_ptr().cast_mut().cast(),(*args).error,(*args).error_capacity)});
option_cb!(reovim_expand_set_mouse,(args:*mut c_void,count:*mut i32,matches:*mut *mut *mut u8)->i32,{reovim_expand_set_opt_listflag(args.cast(),c"anvichr".as_ptr().cast_mut().cast(),count,matches)});

option_cb!(reovim_did_set_shortmess,(args:*mut OptionSet)->*const u8,{reovim_did_set_option_listflag(option_text(&*args).read().as_ptr().cast(),super::retired::SHM_ALL.as_ptr().cast_mut(),(*args).error,(*args).error_capacity)});
option_cb!(reovim_expand_set_shortmess,(args:*mut c_void,count:*mut i32,matches:*mut *mut *mut u8)->i32,{reovim_expand_set_opt_listflag(args.cast(),super::retired::SHM_ALL.as_ptr().cast_mut(),count,matches)});

option_cb!(reovim_did_set_whichwrap,(args:*mut OptionSet)->*const u8,{reovim_did_set_option_listflag(option_text(&*args).read().as_ptr().cast(),c"bshl<>[]~,".as_ptr().cast_mut().cast(),(*args).error,(*args).error_capacity)});
// `whichwrap` has `P_COMMA`, so `,` is valid in values (`WW_ALL`) but omitted from flag completion.
option_cb!(reovim_expand_set_whichwrap,(args:*mut c_void,count:*mut i32,matches:*mut *mut *mut u8)->i32,{reovim_expand_set_opt_listflag(args.cast(),c"bshl<>[]~".as_ptr().cast_mut().cast(),count,matches)});
option_cb!(reovim_did_set_rulerformat,(args:*mut OptionSet)->*const u8,{reovim_did_set_statustabline_rulerformat(args,true,false)});
option_cb!(reovim_did_set_statuscolumn,(args:*mut OptionSet)->*const u8,{reovim_did_set_statustabline_rulerformat(args,false,true)});
option_cb!(reovim_did_set_statusline,(args:*mut OptionSet)->*const u8,{reovim_did_set_statustabline_rulerformat(args,false,false)});
option_cb!(reovim_did_set_tabline,(args:*mut OptionSet)->*const u8,{reovim_did_set_statustabline_rulerformat(args,false,false)});
option_cb!(reovim_did_set_winbar,(args:*mut OptionSet)->*const u8,{reovim_did_set_statustabline_rulerformat(args,false,false)});

option_cb!(reovim_expand_set_encoding,(args:*mut c_void,count:*mut i32,matches:*mut *mut *mut u8)->i32,{reovim_expand_set_opt_generic(args.cast(),crate::value::mbyte::retired::get_encoding_name,count,matches)});
option_cb!(reovim_expand_set_winhighlight,(args:*mut c_void,count:*mut i32,matches:*mut *mut *mut u8)->i32,{reovim_expand_set_opt_generic(args.cast(),crate::upcalls_l4_display::reovim_upcall_l4d_hg_get_name,count,matches)});
option_cb!(reovim_expand_set_eventignore,(args:*mut c_void,count:*mut i32,matches:*mut *mut *mut u8)->i32,{let args=args.cast::<OptionExpand>();*super::EXPAND_EIW=(*args).variable.cast::<c_void>()!=reovim_base::option_values::EVENTIGNORE.as_ptr().cast();reovim_expand_set_opt_generic(args,super::retired::get_eventignore_name,count,matches)});
option_cb!(reovim_expand_set_str_generic,(args:*mut c_void,count:*mut i32,matches:*mut *mut *mut u8)->i32,{let args=args.cast::<OptionExpand>();let values=super::lifecycle::reovim_get_option(super::values_option_index((*args).index)).values;reovim_expand_set_opt_string(args,values.as_ptr(),values.len(),count,matches)});
/// `get_fileformat_name`: the `index`th 'fileformat' value for command-line completion,
/// NULL past the end.
pub extern "C" fn reovim_get_fileformat_name(
    context: &reovim_base::expand::Expand,
    index: i32,
) -> *mut u8 {
    let _ = context;
    usize::try_from(index)
        .ok()
        .and_then(|index| super::option_retired::table::OPT_FF_VALUES.get(index))
        .map_or(ptr::null_mut(), |name| name.as_ptr().cast_mut().cast())
}
/// Name of the `index`th field of 'fillchars' for command-line completion.
pub(crate) extern "C-unwind" fn reovim_get_fillchars_name(
    _context: &reovim_base::expand::Expand,
    index: i32,
) -> *mut u8 {
    usize::try_from(index)
        .ok()
        .and_then(|index| reovim_base::char_options::FILL_FIELDS.get(index))
        .map_or(ptr::null_mut(), |field| {
            field.name.as_ptr().cast_mut().cast()
        })
}
/// Name of the `index`th field of 'listchars' for command-line completion.
pub(crate) extern "C-unwind" fn reovim_get_listchars_name(
    _context: &reovim_base::expand::Expand,
    index: i32,
) -> *mut u8 {
    usize::try_from(index)
        .ok()
        .and_then(|index| reovim_base::char_options::LIST_NAMES.get(index))
        .map_or(ptr::null_mut(), |name| name.as_ptr().cast_mut().cast())
}
