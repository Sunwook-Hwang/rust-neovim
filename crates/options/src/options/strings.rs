//! Remaining string option callbacks and completion entry bodies.
use super::*;
use crate::typed_refs::{BufferRef, WindowRef, buf, win};
// Batch 24 z2: former `StringHost` scalar fields, initialized in `options/retired.rs`.
/// `ARRAY_SIZE(opt_ff_values)`
pub(crate) const FILEFORMAT_COUNT: usize = 4;
/// `offsetof(win_T,w_p_cc)`
pub(crate) const COLORCOLUMN_OFFSET: usize = 1056;
/// `offsetof(buf_T,b_p_csl)` (BACKSLASH_IN_FILENAME only; 0 otherwise)
pub(crate) const SLASH_OFFSET: usize = 0;
/// `STL_IN_ICON`
pub(crate) const ICON_FLAG: i32 = 1;
/// `STL_IN_TITLE`
pub(crate) const TITLE_FLAG: i32 = 2;
option_cb!(reovim_check_ff_value,(value:*mut u8)->i32,h,{reovim_opt_strings_flags(value,(&raw const crate::startup::globals_retired::opt_ff_values).cast(),ptr::null_mut(),false,h)});
option_cb!(reovim_check_string_option,(slot:*mut *mut u8)->(),h,{if (*slot).is_null() {*slot=h.empty()}});
option_cb!(reovim_free_string_option,(value:*mut u8)->(),h,{free_option(h,value)});
option_cb!(reovim_valid_filetype,(value:*const u8)->bool,h,{let _=h;super::parse::is_valid_option_name(bytes(value),b".-_")});
option_cb!(reovim_did_set_bufhidden,(args:*mut OptionSet)->*const u8,h,{reovim_did_set_opt_flags(BufferRef::from_raw_unchecked((*args).buffer).read(buf::HIDDEN).cast_const(),(&raw const crate::startup::globals_retired::opt_bh_values).cast(),ptr::null_mut(),false,h)});
option_cb!(reovim_did_set_cinoptions,(args:*mut OptionSet)->*const u8,h,{let _=h;crate::upcalls_l5_edit::reovim_upcall_l5e_ci_parse_cino((*args).buffer);ptr::null()});
option_cb!(reovim_did_set_colorcolumn,(args:*mut OptionSet)->*const u8,h,{let window=(*args).window;let slot=(*args).variable.cast::<*mut u8>();crate::value::window::reovim_check_colorcolumn(*slot,if slot==field(window,COLORCOLUMN_OFFSET) {window} else {ptr::null_mut()},h.windows())});
option_cb!(reovim_did_set_completeslash,(args:*mut OptionSet)->*const u8,h,{let slash_global: *mut *mut u8 = ptr::null_mut(); let slash_values: *const *const u8 = ptr::null(); if reovim_opt_strings_flags(*slash_global,slash_values,ptr::null_mut(),false,h)!=1 || reovim_opt_strings_flags(load((*args).buffer,SLASH_OFFSET),slash_values,ptr::null_mut(),false,h)!=1 {h.invalid_argument()} else {ptr::null()}});
option_cb!(reovim_did_set_diffopt,(args:*mut OptionSet)->*const u8,h,{let _=args;if crate::upcalls_l2::reovim_upcall_l2_diffopt_changed()==0 {h.invalid_argument()} else {ptr::null()}});
option_cb!(reovim_did_set_spellcapcheck,(args:*mut OptionSet)->*const u8,h,{super::retired::reovim_spell_compile_cap_direct(WindowRef::from_raw_unchecked((*args).window).read(win::SYNTAX))});
option_cb!(reovim_did_set_iconstring,(args:*mut OptionSet)->*const u8,h,{reovim_did_set_titleiconstring(args,ICON_FLAG,h)});
option_cb!(reovim_did_set_titlestring,(args:*mut OptionSet)->*const u8,h,{reovim_did_set_titleiconstring(args,TITLE_FLAG,h)});

option_cb!(reovim_did_set_concealcursor,(args:*mut OptionSet)->*const u8,h,{reovim_did_set_option_listflag(option_text(args),c"nvic".as_ptr().cast_mut().cast(),(*args).error,(*args).error_capacity,h)});
option_cb!(reovim_expand_set_concealcursor,(args:*mut c_void,count:*mut i32,matches:*mut *mut *mut u8)->i32,h,{reovim_expand_set_opt_listflag(args.cast(),c"nvic".as_ptr().cast_mut().cast(),count,matches,h)});

option_cb!(reovim_did_set_cpoptions,(args:*mut OptionSet)->*const u8,h,{reovim_did_set_option_listflag(option_text(args),c"aAbBcCdDeEfFiIJKlLmMnoOpPqrRsStuvWxXyZ$!%+>;~_".as_ptr().cast_mut().cast(),(*args).error,(*args).error_capacity,h)});
option_cb!(reovim_expand_set_cpoptions,(args:*mut c_void,count:*mut i32,matches:*mut *mut *mut u8)->i32,h,{reovim_expand_set_opt_listflag(args.cast(),c"aAbBcCdDeEfFiIJKlLmMnoOpPqrRsStuvWxXyZ$!%+>;~_".as_ptr().cast_mut().cast(),count,matches,h)});

option_cb!(reovim_did_set_formatoptions,(args:*mut OptionSet)->*const u8,h,{reovim_did_set_option_listflag(option_text(args),c"tcro/q2vlb1mMBn,aw]jp".as_ptr().cast_mut().cast(),(*args).error,(*args).error_capacity,h)});
option_cb!(reovim_expand_set_formatoptions,(args:*mut c_void,count:*mut i32,matches:*mut *mut *mut u8)->i32,h,{reovim_expand_set_opt_listflag(args.cast(),c"tcro/q2vlb1mMBn,aw]jp".as_ptr().cast_mut().cast(),count,matches,h)});

option_cb!(reovim_did_set_mouse,(args:*mut OptionSet)->*const u8,h,{reovim_did_set_option_listflag(option_text(args),c"anvichr".as_ptr().cast_mut().cast(),(*args).error,(*args).error_capacity,h)});
option_cb!(reovim_expand_set_mouse,(args:*mut c_void,count:*mut i32,matches:*mut *mut *mut u8)->i32,h,{reovim_expand_set_opt_listflag(args.cast(),c"anvichr".as_ptr().cast_mut().cast(),count,matches,h)});

option_cb!(reovim_did_set_shortmess,(args:*mut OptionSet)->*const u8,h,{reovim_did_set_option_listflag(option_text(args),super::retired::SHM_ALL.as_ptr().cast_mut(),(*args).error,(*args).error_capacity,h)});
option_cb!(reovim_expand_set_shortmess,(args:*mut c_void,count:*mut i32,matches:*mut *mut *mut u8)->i32,h,{reovim_expand_set_opt_listflag(args.cast(),super::retired::SHM_ALL.as_ptr().cast_mut(),count,matches,h)});

option_cb!(reovim_did_set_whichwrap,(args:*mut OptionSet)->*const u8,h,{reovim_did_set_option_listflag(option_text(args),c"bshl<>[]~,".as_ptr().cast_mut().cast(),(*args).error,(*args).error_capacity,h)});
// `whichwrap` has `P_COMMA`, so `,` is valid in values (`WW_ALL`) but omitted from flag completion.
option_cb!(reovim_expand_set_whichwrap,(args:*mut c_void,count:*mut i32,matches:*mut *mut *mut u8)->i32,h,{reovim_expand_set_opt_listflag(args.cast(),c"bshl<>[]~".as_ptr().cast_mut().cast(),count,matches,h)});
option_cb!(reovim_did_set_rulerformat,(args:*mut OptionSet)->*const u8,h,{reovim_did_set_statustabline_rulerformat(args,true,false,h)});
option_cb!(reovim_did_set_statuscolumn,(args:*mut OptionSet)->*const u8,h,{reovim_did_set_statustabline_rulerformat(args,false,true,h)});
option_cb!(reovim_did_set_statusline,(args:*mut OptionSet)->*const u8,h,{reovim_did_set_statustabline_rulerformat(args,false,false,h)});
option_cb!(reovim_did_set_tabline,(args:*mut OptionSet)->*const u8,h,{reovim_did_set_statustabline_rulerformat(args,false,false,h)});
option_cb!(reovim_did_set_winbar,(args:*mut OptionSet)->*const u8,h,{reovim_did_set_statustabline_rulerformat(args,false,false,h)});

option_cb!(reovim_expand_set_encoding,(args:*mut c_void,count:*mut i32,matches:*mut *mut *mut u8)->i32,h,{reovim_expand_set_opt_generic(args.cast(),crate::value::mbyte::retired::get_encoding_name,count,matches,h)});
option_cb!(get_highlight_name_cb,(xp:*mut core::ffi::c_void,idx:i32)->*mut u8,_h,{crate::upcalls_l2::reovim_upcall_l2_get_highlight_name(xp,idx)});
option_cb!(reovim_expand_set_winhighlight,(args:*mut c_void,count:*mut i32,matches:*mut *mut *mut u8)->i32,h,{reovim_expand_set_opt_generic(args.cast(),get_highlight_name_cb,count,matches,h)});
option_cb!(reovim_expand_set_eventignore,(args:*mut c_void,count:*mut i32,matches:*mut *mut *mut u8)->i32,h,{let args=args.cast::<OptionExpand>();*super::EXPAND_EIW=(*args).variable.cast::<c_void>()!=(&raw mut crate::startup::globals_retired::p_ei).cast();reovim_expand_set_opt_generic(args,super::retired::get_eventignore_name,count,matches,h)});
option_cb!(reovim_expand_set_str_generic,(args:*mut c_void,count:*mut i32,matches:*mut *mut *mut u8)->i32,h,{let args=args.cast::<OptionExpand>();let mut length=0;let values=option_values(h,(*args).index,&mut length);reovim_expand_set_opt_string(args,values,length,count,matches,h)});
option_cb!(reovim_get_fileformat_name,(context:*mut c_void,index:i32)->*mut u8,h,{let _=(context,h);if index>=FILEFORMAT_COUNT as i32 {ptr::null_mut()} else {(*(&raw const crate::startup::globals_retired::opt_ff_values).cast::<*const u8>().offset(index as isize)).cast_mut()}});
option_cb!(reovim_get_fillchars_name,(context:*mut c_void,index:i32)->*mut u8,h,{let _=context;if index<0 || index>=super::FILL_CHAR_TABLE_COUNT as i32 {ptr::null_mut()} else {(*super::FILL_CHAR_TABLE.add(index as usize)).name.data}});
option_cb!(reovim_get_listchars_name,(context:*mut c_void,index:i32)->*mut u8,h,{let _=context;if index<0 || index>=super::LIST_CHAR_TABLE_COUNT as i32 {ptr::null_mut()} else {(*super::LIST_CHAR_TABLE.add(index as usize)).name.data}});
