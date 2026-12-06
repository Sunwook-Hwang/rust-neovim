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
macro_rules! string_callback {
    ($name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $h:ident,$body:block) => {
        /// # Safety
        /// Borrowed arguments, host callbacks and option storage follow Native contracts.
        pub unsafe extern "C" fn $name($($arg:$typ,)*)->$ret {
            unsafe {#[allow(unused_variables)] let $h=&super::retired::REOVIM_OPTION_HOST.0;$body}
        }
    };
}
string_callback!(reovim_check_ff_value,(value:*mut u8)->i32,h,{reovim_opt_strings_flags(value,(&raw mut crate::startup::globals_retired::opt_ff_values).cast_const().cast(),ptr::null_mut(),false,h)});
string_callback!(reovim_check_string_option,(slot:*mut *mut u8)->(),h,{if (*slot).is_null() {*slot=h.empty()}});
string_callback!(reovim_free_string_option,(value:*mut u8)->(),h,{free_option(h,value)});
string_callback!(reovim_valid_filetype,(value:*const u8)->bool,h,{let _=h;super::parse::is_valid_option_name(bytes(value),b".-_")});
string_callback!(reovim_did_set_bufhidden,(args:*mut OptionSet)->*const u8,h,{reovim_did_set_opt_flags(BufferRef::from_raw_unchecked((*args).buffer).read(buf::HIDDEN).cast_const(),(&raw mut crate::startup::globals_retired::opt_bh_values).cast_const().cast(),ptr::null_mut(),false,h)});
string_callback!(reovim_did_set_cinoptions,(args:*mut OptionSet)->*const u8,h,{let _=h;crate::upcalls_l5_edit::reovim_upcall_l5e_ci_parse_cino((*args).buffer);ptr::null()});
string_callback!(reovim_did_set_colorcolumn,(args:*mut OptionSet)->*const u8,h,{let window=(*args).window;let slot=(*args).variable.cast::<*mut u8>();crate::value::window::reovim_check_colorcolumn(*slot,if slot==field(window,COLORCOLUMN_OFFSET) {window} else {ptr::null_mut()},h.windows())});
string_callback!(reovim_did_set_completeslash,(args:*mut OptionSet)->*const u8,h,{let slash_global: *mut *mut u8 = ptr::null_mut(); let slash_values: *const *const u8 = ptr::null(); if reovim_opt_strings_flags(*slash_global,slash_values,ptr::null_mut(),false,h)!=1 || reovim_opt_strings_flags(load((*args).buffer,SLASH_OFFSET),slash_values,ptr::null_mut(),false,h)!=1 {h.invalid_argument()} else {ptr::null()}});
string_callback!(reovim_did_set_diffopt,(args:*mut OptionSet)->*const u8,h,{let _=args;if crate::upcalls_l2::reovim_upcall_l2_diffopt_changed()==0 {h.invalid_argument()} else {ptr::null()}});
string_callback!(reovim_did_set_spellcapcheck,(args:*mut OptionSet)->*const u8,h,{super::retired::reovim_spell_compile_cap_direct(WindowRef::from_raw_unchecked((*args).window).read(win::SYNTAX))});
string_callback!(reovim_did_set_iconstring,(args:*mut OptionSet)->*const u8,h,{reovim_did_set_titleiconstring(args,ICON_FLAG,h)});
string_callback!(reovim_did_set_titlestring,(args:*mut OptionSet)->*const u8,h,{reovim_did_set_titleiconstring(args,TITLE_FLAG,h)});

string_callback!(reovim_did_set_concealcursor,(args:*mut OptionSet)->*const u8,h,{reovim_did_set_option_listflag(option_text(args),c"nvic".as_ptr().cast_mut().cast(),(*args).error,(*args).error_capacity,h)});
string_callback!(reovim_expand_set_concealcursor,(args:*mut c_void,count:*mut i32,matches:*mut *mut *mut u8)->i32,h,{reovim_expand_set_opt_listflag(args.cast(),c"nvic".as_ptr().cast_mut().cast(),count,matches,h)});

string_callback!(reovim_did_set_cpoptions,(args:*mut OptionSet)->*const u8,h,{reovim_did_set_option_listflag(option_text(args),c"aAbBcCdDeEfFiIJKlLmMnoOpPqrRsStuvWxXyZ$!%+>;~_".as_ptr().cast_mut().cast(),(*args).error,(*args).error_capacity,h)});
string_callback!(reovim_expand_set_cpoptions,(args:*mut c_void,count:*mut i32,matches:*mut *mut *mut u8)->i32,h,{reovim_expand_set_opt_listflag(args.cast(),c"aAbBcCdDeEfFiIJKlLmMnoOpPqrRsStuvWxXyZ$!%+>;~_".as_ptr().cast_mut().cast(),count,matches,h)});

string_callback!(reovim_did_set_formatoptions,(args:*mut OptionSet)->*const u8,h,{reovim_did_set_option_listflag(option_text(args),c"tcro/q2vlb1mMBn,aw]jp".as_ptr().cast_mut().cast(),(*args).error,(*args).error_capacity,h)});
string_callback!(reovim_expand_set_formatoptions,(args:*mut c_void,count:*mut i32,matches:*mut *mut *mut u8)->i32,h,{reovim_expand_set_opt_listflag(args.cast(),c"tcro/q2vlb1mMBn,aw]jp".as_ptr().cast_mut().cast(),count,matches,h)});

string_callback!(reovim_did_set_mouse,(args:*mut OptionSet)->*const u8,h,{reovim_did_set_option_listflag(option_text(args),c"anvichr".as_ptr().cast_mut().cast(),(*args).error,(*args).error_capacity,h)});
string_callback!(reovim_expand_set_mouse,(args:*mut c_void,count:*mut i32,matches:*mut *mut *mut u8)->i32,h,{reovim_expand_set_opt_listflag(args.cast(),c"anvichr".as_ptr().cast_mut().cast(),count,matches,h)});

string_callback!(reovim_did_set_shortmess,(args:*mut OptionSet)->*const u8,h,{reovim_did_set_option_listflag(option_text(args),super::retired::SHM_ALL.as_ptr().cast_mut(),(*args).error,(*args).error_capacity,h)});
string_callback!(reovim_expand_set_shortmess,(args:*mut c_void,count:*mut i32,matches:*mut *mut *mut u8)->i32,h,{reovim_expand_set_opt_listflag(args.cast(),super::retired::SHM_ALL.as_ptr().cast_mut(),count,matches,h)});

string_callback!(reovim_did_set_whichwrap,(args:*mut OptionSet)->*const u8,h,{reovim_did_set_option_listflag(option_text(args),c"bshl<>[]~,".as_ptr().cast_mut().cast(),(*args).error,(*args).error_capacity,h)});
string_callback!(reovim_expand_set_whichwrap,(args:*mut c_void,count:*mut i32,matches:*mut *mut *mut u8)->i32,h,{reovim_expand_set_opt_listflag(args.cast(),c"bshl<>[]~,".as_ptr().cast_mut().cast(),count,matches,h)});
string_callback!(reovim_did_set_rulerformat,(args:*mut OptionSet)->*const u8,h,{reovim_did_set_statustabline_rulerformat(args,true,false,h)});
string_callback!(reovim_did_set_statuscolumn,(args:*mut OptionSet)->*const u8,h,{reovim_did_set_statustabline_rulerformat(args,false,true,h)});
string_callback!(reovim_did_set_statusline,(args:*mut OptionSet)->*const u8,h,{reovim_did_set_statustabline_rulerformat(args,false,false,h)});
string_callback!(reovim_did_set_tabline,(args:*mut OptionSet)->*const u8,h,{reovim_did_set_statustabline_rulerformat(args,false,false,h)});
string_callback!(reovim_did_set_winbar,(args:*mut OptionSet)->*const u8,h,{reovim_did_set_statustabline_rulerformat(args,false,false,h)});

string_callback!(reovim_expand_set_encoding,(args:*mut c_void,count:*mut i32,matches:*mut *mut *mut u8)->i32,h,{reovim_expand_set_opt_generic(args.cast(),crate::value::mbyte::retired::get_encoding_name,count,matches,h)});
unsafe extern "C" fn get_highlight_name_cb(xp: *mut core::ffi::c_void, idx: i32) -> *mut u8 {
    // SAFETY: Caller obeys `get_highlight_name` ABI contract.
    unsafe { crate::upcalls_l2::reovim_upcall_l2_get_highlight_name(xp, idx) }
}
string_callback!(reovim_expand_set_winhighlight,(args:*mut c_void,count:*mut i32,matches:*mut *mut *mut u8)->i32,h,{reovim_expand_set_opt_generic(args.cast(),get_highlight_name_cb,count,matches,h)});
string_callback!(reovim_expand_set_eventignore,(args:*mut c_void,count:*mut i32,matches:*mut *mut *mut u8)->i32,h,{let args=args.cast::<OptionExpand>();*super::EXPAND_EIW=(*args).variable.cast::<c_void>()!=(&raw mut crate::startup::globals_retired::p_ei).cast();reovim_expand_set_opt_generic(args,super::retired::get_eventignore_name,count,matches,h)});
string_callback!(reovim_expand_set_str_generic,(args:*mut c_void,count:*mut i32,matches:*mut *mut *mut u8)->i32,h,{let args=args.cast::<OptionExpand>();let mut length=0;let values=option_values(h,(*args).index,&mut length);reovim_expand_set_opt_string(args,values,length,count,matches,h)});
string_callback!(reovim_get_fileformat_name,(context:*mut c_void,index:i32)->*mut u8,h,{let _=(context,h);if index>=FILEFORMAT_COUNT as i32 {ptr::null_mut()} else {(*(&raw mut crate::startup::globals_retired::opt_ff_values).cast_const().cast::<*const u8>().offset(index as isize)).cast_mut()}});
string_callback!(reovim_get_fillchars_name,(context:*mut c_void,index:i32)->*mut u8,h,{let _=context;if index<0 || index>=super::FILL_CHAR_TABLE_COUNT as i32 {ptr::null_mut()} else {(*super::FILL_CHAR_TABLE.add(index as usize)).name.data}});
string_callback!(reovim_get_listchars_name,(context:*mut c_void,index:i32)->*mut u8,h,{let _=context;if index<0 || index>=super::LIST_CHAR_TABLE_COUNT as i32 {ptr::null_mut()} else {(*super::LIST_CHAR_TABLE.add(index as usize)).name.data}});

pub unsafe fn free_string_option(value: *mut u8) {
    unsafe { reovim_free_string_option(value) }
}
