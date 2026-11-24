//! Remaining string option callbacks and completion entry bodies.
use super::*;
#[repr(C)]
pub struct StringHost {
    pub base: *const OptionHost,
    pub fileformats: *const *const u8,
    pub fileformat_count: usize,
    pub hidden_values: *const *const u8,
    pub hidden_offset: usize,
    pub colorcolumn_offset: usize,

    pub slash_values: *const *const u8,
    pub slash_global: *mut *mut u8,
    pub slash_offset: usize,
    pub short_flags: *mut u8,
    pub icon_flag: i32,
    pub title_flag: i32,
    pub diff_changed: unsafe extern "C" fn() -> i32,
    pub compile_cap: unsafe extern "C" fn(*mut c_void) -> *const u8,
    pub encoding_getter: OptionGetter,
    pub highlight_getter: OptionGetter,
    pub event_getter: OptionGetter,
    pub event_global: *mut c_void,
}
macro_rules! string_callback {
    ($name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $s:ident,$h:ident,$body:block) => {
        /// # Safety
        /// Borrowed arguments, host callbacks and option storage follow Native contracts.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name($($arg:$typ,)*host:*const StringHost)->$ret {
            unsafe {let $s=&*host; #[allow(unused_variables)] let $h=&*$s.base;$body}
        }
    };
}
string_callback!(reovim_check_ff_value,(value:*mut u8)->i32,s,h,{reovim_opt_strings_flags(value,s.fileformats,ptr::null_mut(),false,h)});
string_callback!(reovim_check_string_option,(slot:*mut *mut u8)->(),s,h,{let _=s;if (*slot).is_null() {*slot=h.empty}});
string_callback!(reovim_free_string_option,(value:*mut u8)->(),s,h,{let _=s;free_option(h,value)});
string_callback!(reovim_valid_filetype,(value:*const u8)->bool,s,h,{let _=(s,h);valid_option_name(value,c".-_".as_ptr().cast())});
string_callback!(reovim_did_set_bufhidden,(args:*mut OptionSet)->*const u8,s,h,{reovim_did_set_opt_flags(load((*args).buffer,s.hidden_offset),s.hidden_values,ptr::null_mut(),false,h)});
string_callback!(reovim_did_set_cinoptions,(args:*mut OptionSet)->*const u8,s,h,{let _=s;h.parse_cino((*args).buffer);ptr::null()});
string_callback!(reovim_did_set_colorcolumn,(args:*mut OptionSet)->*const u8,s,h,{let _=h;let window=(*args).window;let slot=(*args).variable.cast::<*mut u8>();s.colorcolumn(*slot,if slot==field(window,s.colorcolumn_offset) {window} else {ptr::null_mut()})});
string_callback!(reovim_did_set_completeslash,(args:*mut OptionSet)->*const u8,s,h,{if reovim_opt_strings_flags(*s.slash_global,s.slash_values,ptr::null_mut(),false,h)!=1 || reovim_opt_strings_flags(load((*args).buffer,s.slash_offset),s.slash_values,ptr::null_mut(),false,h)!=1 {h.invalid_argument} else {ptr::null()}});
string_callback!(reovim_did_set_diffopt,(args:*mut OptionSet)->*const u8,s,h,{let _=args;if (s.diff_changed)()==0 {h.invalid_argument} else {ptr::null()}});
string_callback!(reovim_did_set_spellcapcheck,(args:*mut OptionSet)->*const u8,s,h,{(s.compile_cap)(load((*args).window,crate::value::window::WIN_SYNTAX))});
string_callback!(reovim_did_set_iconstring,(args:*mut OptionSet)->*const u8,s,h,{reovim_did_set_titleiconstring(args,s.icon_flag,h)});
string_callback!(reovim_did_set_titlestring,(args:*mut OptionSet)->*const u8,s,h,{reovim_did_set_titleiconstring(args,s.title_flag,h)});

string_callback!(reovim_did_set_concealcursor,(args:*mut OptionSet)->*const u8,s,h,{let _=s;reovim_did_set_option_listflag(option_text(args),c"nvic".as_ptr().cast_mut().cast(),(*args).error,(*args).error_capacity,h)});
string_callback!(reovim_expand_set_concealcursor,(args:*mut OptionExpand,count:*mut i32,matches:*mut *mut *mut u8)->i32,s,h,{let _=s;reovim_expand_set_opt_listflag(args,c"nvic".as_ptr().cast_mut().cast(),count,matches,h)});

string_callback!(reovim_did_set_cpoptions,(args:*mut OptionSet)->*const u8,s,h,{let _=s;reovim_did_set_option_listflag(option_text(args),c"aAbBcCdDeEfFiIJKlLmMnoOpPqrRsStuvWxXyZ$!%+>;~_".as_ptr().cast_mut().cast(),(*args).error,(*args).error_capacity,h)});
string_callback!(reovim_expand_set_cpoptions,(args:*mut OptionExpand,count:*mut i32,matches:*mut *mut *mut u8)->i32,s,h,{let _=s;reovim_expand_set_opt_listflag(args,c"aAbBcCdDeEfFiIJKlLmMnoOpPqrRsStuvWxXyZ$!%+>;~_".as_ptr().cast_mut().cast(),count,matches,h)});

string_callback!(reovim_did_set_formatoptions,(args:*mut OptionSet)->*const u8,s,h,{let _=s;reovim_did_set_option_listflag(option_text(args),c"tcro/q2vlb1mMBn,aw]jp".as_ptr().cast_mut().cast(),(*args).error,(*args).error_capacity,h)});
string_callback!(reovim_expand_set_formatoptions,(args:*mut OptionExpand,count:*mut i32,matches:*mut *mut *mut u8)->i32,s,h,{let _=s;reovim_expand_set_opt_listflag(args,c"tcro/q2vlb1mMBn,aw]jp".as_ptr().cast_mut().cast(),count,matches,h)});

string_callback!(reovim_did_set_mouse,(args:*mut OptionSet)->*const u8,s,h,{let _=s;reovim_did_set_option_listflag(option_text(args),c"anvichr".as_ptr().cast_mut().cast(),(*args).error,(*args).error_capacity,h)});
string_callback!(reovim_expand_set_mouse,(args:*mut OptionExpand,count:*mut i32,matches:*mut *mut *mut u8)->i32,s,h,{let _=s;reovim_expand_set_opt_listflag(args,c"anvichr".as_ptr().cast_mut().cast(),count,matches,h)});

string_callback!(reovim_did_set_shortmess,(args:*mut OptionSet)->*const u8,s,h,{let _=s;reovim_did_set_option_listflag(option_text(args),s.short_flags,(*args).error,(*args).error_capacity,h)});
string_callback!(reovim_expand_set_shortmess,(args:*mut OptionExpand,count:*mut i32,matches:*mut *mut *mut u8)->i32,s,h,{let _=s;reovim_expand_set_opt_listflag(args,s.short_flags,count,matches,h)});

string_callback!(reovim_did_set_whichwrap,(args:*mut OptionSet)->*const u8,s,h,{let _=s;reovim_did_set_option_listflag(option_text(args),c"bshl<>[]~,".as_ptr().cast_mut().cast(),(*args).error,(*args).error_capacity,h)});
string_callback!(reovim_expand_set_whichwrap,(args:*mut OptionExpand,count:*mut i32,matches:*mut *mut *mut u8)->i32,s,h,{let _=s;reovim_expand_set_opt_listflag(args,c"bshl<>[]~".as_ptr().cast_mut().cast(),count,matches,h)});
string_callback!(reovim_did_set_rulerformat,(args:*mut OptionSet)->*const u8,s,h,{let _=s;reovim_did_set_statustabline_rulerformat(args,true,false,h)});
string_callback!(reovim_did_set_statuscolumn,(args:*mut OptionSet)->*const u8,s,h,{let _=s;reovim_did_set_statustabline_rulerformat(args,false,true,h)});
string_callback!(reovim_did_set_statusline,(args:*mut OptionSet)->*const u8,s,h,{let _=s;reovim_did_set_statustabline_rulerformat(args,false,false,h)});
string_callback!(reovim_did_set_tabline,(args:*mut OptionSet)->*const u8,s,h,{let _=s;reovim_did_set_statustabline_rulerformat(args,false,false,h)});
string_callback!(reovim_did_set_winbar,(args:*mut OptionSet)->*const u8,s,h,{let _=s;reovim_did_set_statustabline_rulerformat(args,false,false,h)});

string_callback!(reovim_expand_set_encoding,(args:*mut OptionExpand,count:*mut i32,matches:*mut *mut *mut u8)->i32,s,h,{reovim_expand_set_opt_generic(args,s.encoding_getter,count,matches,h)});
string_callback!(reovim_expand_set_winhighlight,(args:*mut OptionExpand,count:*mut i32,matches:*mut *mut *mut u8)->i32,s,h,{reovim_expand_set_opt_generic(args,s.highlight_getter,count,matches,h)});
string_callback!(reovim_expand_set_eventignore,(args:*mut OptionExpand,count:*mut i32,matches:*mut *mut *mut u8)->i32,s,h,{*super::EXPAND_EIW.cast_mut()=(*args).variable.cast::<c_void>()!=s.event_global;reovim_expand_set_opt_generic(args,s.event_getter,count,matches,h)});
string_callback!(reovim_expand_set_str_generic,(args:*mut OptionExpand,count:*mut i32,matches:*mut *mut *mut u8)->i32,s,h,{let _=s;let mut length=0;let values=option_values(h,(*args).index,&mut length);reovim_expand_set_opt_string(args,values,length,count,matches,h)});
string_callback!(reovim_get_fileformat_name,(context:*mut c_void,index:i32)->*mut u8,s,h,{let _=(context,h);if index>=s.fileformat_count as i32 {ptr::null_mut()} else {(*s.fileformats.offset(index as isize)).cast_mut()}});
string_callback!(reovim_get_fillchars_name,(context:*mut c_void,index:i32)->*mut u8,s,h,{let _=(context,s);if index<0 || index>=super::FILL_CHAR_TABLE_COUNT as i32 {ptr::null_mut()} else {(*super::FILL_CHAR_TABLE.add(index as usize)).name.data}});
string_callback!(reovim_get_listchars_name,(context:*mut c_void,index:i32)->*mut u8,s,h,{let _=(context,s);if index<0 || index>=super::LIST_CHAR_TABLE_COUNT as i32 {ptr::null_mut()} else {(*super::LIST_CHAR_TABLE.add(index as usize)).name.data}});
crate::foundations::layout!(
    reovim_option_strings_layout,
    StringHost {
        base,
        fileformats,
        fileformat_count,
        hidden_values,
        hidden_offset,
        colorcolumn_offset,
        slash_values,
        slash_global,
        slash_offset,
        short_flags,
        icon_flag,
        title_flag,
        diff_changed,
        compile_cap,
        encoding_getter,
        highlight_getter,
        event_getter,
        event_global
    }
);

impl StringHost {
    #[inline]
    pub(crate) unsafe fn colorcolumn(&self, a0: *mut u8, a1: *mut c_void) -> *const u8 {
        unsafe { crate::value::window::reovim_check_colorcolumn(a0, a1, (*self.base).windows) }
    }
}

pub(crate) unsafe fn free_string_option(value: *mut u8) {
    unsafe { reovim_free_string_option(value, crate::host_tables::option_string()) }
}
