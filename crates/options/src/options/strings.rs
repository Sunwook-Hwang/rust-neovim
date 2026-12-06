//! Remaining string option callbacks and completion entry bodies.
use super::*;
// Batch 24 z2: former `StringHost` scalar fields, initialized in `options/retired.rs`.
/// `ARRAY_SIZE(opt_ff_values)`
pub(crate) const FILEFORMAT_COUNT: usize = 4;
/// `offsetof(buf_T,b_p_bh)`
pub(crate) const HIDDEN_OFFSET: usize = 10144;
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
string_callback!(reovim_valid_filetype,(value:*const u8)->bool,h,{let _=h;valid_option_name(value,c".-_".as_ptr().cast())});
string_callback!(reovim_did_set_bufhidden,(args:*mut OptionSet)->*const u8,h,{reovim_did_set_opt_flags(load((*args).buffer,HIDDEN_OFFSET),(&raw mut crate::startup::globals_retired::opt_bh_values).cast_const().cast(),ptr::null_mut(),false,h)});
string_callback!(reovim_did_set_cinoptions,(args:*mut OptionSet)->*const u8,h,{h.parse_cino((*args).buffer);ptr::null()});
string_callback!(reovim_did_set_colorcolumn,(args:*mut OptionSet)->*const u8,h,{let window=(*args).window;let slot=(*args).variable.cast::<*mut u8>();crate::value::window::reovim_check_colorcolumn(*slot,if slot==field(window,COLORCOLUMN_OFFSET) {window} else {ptr::null_mut()},h.windows())});
string_callback!(reovim_did_set_completeslash,(args:*mut OptionSet)->*const u8,h,{let slash_global: *mut *mut u8 = ptr::null_mut(); let slash_values: *const *const u8 = ptr::null(); if reovim_opt_strings_flags(*slash_global,slash_values,ptr::null_mut(),false,h)!=1 || reovim_opt_strings_flags(load((*args).buffer,SLASH_OFFSET),slash_values,ptr::null_mut(),false,h)!=1 {h.invalid_argument()} else {ptr::null()}});
string_callback!(reovim_did_set_diffopt,(args:*mut OptionSet)->*const u8,h,{let _=args;if crate::upcalls_l2::reovim_upcall_l2_diffopt_changed()==0 {h.invalid_argument()} else {ptr::null()}});
string_callback!(reovim_did_set_spellcapcheck,(args:*mut OptionSet)->*const u8,h,{super::retired::reovim_spell_compile_cap_direct(load((*args).window,crate::value::window::WIN_SYNTAX))});
string_callback!(reovim_did_set_iconstring,(args:*mut OptionSet)->*const u8,h,{reovim_did_set_titleiconstring(args,ICON_FLAG,h)});
string_callback!(reovim_did_set_titlestring,(args:*mut OptionSet)->*const u8,h,{reovim_did_set_titleiconstring(args,TITLE_FLAG,h)});

string_callback!(reovim_did_set_concealcursor,(args:*mut OptionSet)->*const u8,h,{reovim_did_set_option_listflag(option_text(args),c"nvic".as_ptr().cast_mut().cast(),(*args).error,(*args).error_capacity,h)});
string_callback!(reovim_expand_set_concealcursor,(args:*mut OptionExpand,count:*mut i32,matches:*mut *mut *mut u8)->i32,h,{reovim_expand_set_opt_listflag(args,c"nvic".as_ptr().cast_mut().cast(),count,matches,h)});

string_callback!(reovim_did_set_cpoptions,(args:*mut OptionSet)->*const u8,h,{
    let err = reovim_did_set_option_listflag(option_text(args),c"aAbBcCdDeEfFiIJKlLmMnoOpPqrRsStuvWxXyZ$!%+>;~_".as_ptr().cast_mut().cast(),(*args).error,(*args).error_capacity,h);
    if err.is_null() {
        reovim_state::options_facade::strings::CPOPTIONS_GENERATION.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    }
    err
});
string_callback!(reovim_expand_set_cpoptions,(args:*mut OptionExpand,count:*mut i32,matches:*mut *mut *mut u8)->i32,h,{reovim_expand_set_opt_listflag(args,c"aAbBcCdDeEfFiIJKlLmMnoOpPqrRsStuvWxXyZ$!%+>;~_".as_ptr().cast_mut().cast(),count,matches,h)});

string_callback!(reovim_did_set_formatoptions,(args:*mut OptionSet)->*const u8,h,{reovim_did_set_option_listflag(option_text(args),c"tcro/q2vlb1mMBn,aw]jp".as_ptr().cast_mut().cast(),(*args).error,(*args).error_capacity,h)});
string_callback!(reovim_expand_set_formatoptions,(args:*mut OptionExpand,count:*mut i32,matches:*mut *mut *mut u8)->i32,h,{reovim_expand_set_opt_listflag(args,c"tcro/q2vlb1mMBn,aw]jp".as_ptr().cast_mut().cast(),count,matches,h)});

string_callback!(reovim_did_set_mouse,(args:*mut OptionSet)->*const u8,h,{reovim_did_set_option_listflag(option_text(args),c"anvichr".as_ptr().cast_mut().cast(),(*args).error,(*args).error_capacity,h)});
string_callback!(reovim_expand_set_mouse,(args:*mut OptionExpand,count:*mut i32,matches:*mut *mut *mut u8)->i32,h,{reovim_expand_set_opt_listflag(args,c"anvichr".as_ptr().cast_mut().cast(),count,matches,h)});

string_callback!(reovim_did_set_shortmess,(args:*mut OptionSet)->*const u8,h,{reovim_did_set_option_listflag(option_text(args),(&raw mut super::retired::SHM_ALL).cast(),(*args).error,(*args).error_capacity,h)});
string_callback!(reovim_expand_set_shortmess,(args:*mut OptionExpand,count:*mut i32,matches:*mut *mut *mut u8)->i32,h,{reovim_expand_set_opt_listflag(args,(&raw mut super::retired::SHM_ALL).cast(),count,matches,h)});

string_callback!(reovim_did_set_whichwrap,(args:*mut OptionSet)->*const u8,h,{reovim_did_set_option_listflag(option_text(args),c"bshl<>[]~,".as_ptr().cast_mut().cast(),(*args).error,(*args).error_capacity,h)});
string_callback!(reovim_expand_set_whichwrap,(args:*mut OptionExpand,count:*mut i32,matches:*mut *mut *mut u8)->i32,h,{reovim_expand_set_opt_listflag(args,c"bshl<>[]~,".as_ptr().cast_mut().cast(),count,matches,h)});
string_callback!(reovim_did_set_rulerformat,(args:*mut OptionSet)->*const u8,h,{reovim_did_set_statustabline_rulerformat(args,true,false,h)});
string_callback!(reovim_did_set_statuscolumn,(args:*mut OptionSet)->*const u8,h,{reovim_did_set_statustabline_rulerformat(args,false,true,h)});
string_callback!(reovim_did_set_statusline,(args:*mut OptionSet)->*const u8,h,{reovim_did_set_statustabline_rulerformat(args,false,false,h)});
string_callback!(reovim_did_set_tabline,(args:*mut OptionSet)->*const u8,h,{reovim_did_set_statustabline_rulerformat(args,false,false,h)});
string_callback!(reovim_did_set_winbar,(args:*mut OptionSet)->*const u8,h,{reovim_did_set_statustabline_rulerformat(args,false,false,h)});

string_callback!(reovim_expand_set_encoding,(args:*mut OptionExpand,count:*mut i32,matches:*mut *mut *mut u8)->i32,h,{reovim_expand_set_opt_generic(args,crate::value::mbyte::retired::get_encoding_name,count,matches,h)});
unsafe extern "C" fn get_highlight_name_cb(xp: *mut core::ffi::c_void, idx: i32) -> *mut u8 {
    // SAFETY: Caller obeys `get_highlight_name` ABI contract.
    unsafe { crate::upcalls_l2::reovim_upcall_l2_get_highlight_name(xp, idx) }
}
string_callback!(reovim_expand_set_winhighlight,(args:*mut OptionExpand,count:*mut i32,matches:*mut *mut *mut u8)->i32,h,{reovim_expand_set_opt_generic(args,get_highlight_name_cb,count,matches,h)});
string_callback!(reovim_expand_set_eventignore,(args:*mut OptionExpand,count:*mut i32,matches:*mut *mut *mut u8)->i32,h,{*super::EXPAND_EIW.cast_mut()=(*args).variable.cast::<c_void>()!=(&raw mut crate::startup::globals_retired::p_ei).cast();reovim_expand_set_opt_generic(args,super::retired::get_eventignore_name,count,matches,h)});
string_callback!(reovim_expand_set_str_generic,(args:*mut OptionExpand,count:*mut i32,matches:*mut *mut *mut u8)->i32,h,{let mut length=0;let values=option_values(h,(*args).index,&mut length);reovim_expand_set_opt_string(args,values,length,count,matches,h)});
string_callback!(reovim_get_fileformat_name,(context:*mut c_void,index:i32)->*mut u8,h,{let _=(context,h);if index>=FILEFORMAT_COUNT as i32 {ptr::null_mut()} else {(*(&raw mut crate::startup::globals_retired::opt_ff_values).cast_const().cast::<*const u8>().offset(index as isize)).cast_mut()}});
string_callback!(reovim_get_fillchars_name,(context:*mut c_void,index:i32)->*mut u8,h,{let _=context;if index<0 || index>=super::FILL_CHAR_TABLE_COUNT as i32 {ptr::null_mut()} else {(*super::FILL_CHAR_TABLE.add(index as usize)).name.data}});
string_callback!(reovim_get_listchars_name,(context:*mut c_void,index:i32)->*mut u8,h,{let _=context;if index<0 || index>=super::LIST_CHAR_TABLE_COUNT as i32 {ptr::null_mut()} else {(*super::LIST_CHAR_TABLE.add(index as usize)).name.data}});

pub unsafe fn free_string_option(value: *mut u8) {
    unsafe { reovim_free_string_option(value) }
}
