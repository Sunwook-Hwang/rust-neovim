//! Option table storage and change callbacks borrow Native global/window state.
use super::*;
// Batch 24 z2: former `LifecycleHost` scalar fields, initialized in `option_retired.rs`.
/// `sizeof(vimoption_T)`
pub(crate) const STRIDE: usize = size_of::<super::option_retired::VimOption>();
/// `kOptVeFlagNone|kOptVeFlagNoneU`
pub(crate) const VIRTUAL_MASK: u32 = 48;
/// `offsetof(win_T,w_p_siso)`
pub(crate) const WINDOW_SIDE_SCROLL: usize = 1152;
/// `offsetof(win_T,w_onebuf_opt)`
pub(crate) const WINDOW_OPTIONS: usize = 808;
/// `offsetof(win_T,w_allbuf_opt)`
pub(crate) const WINDOW_ALL_OPTIONS: usize = 2448;
/// `offsetof(win_T,w_p_winbl)`
pub(crate) const WINDOW_BLEND: usize = 1192;
/// `offsetof(win_T,w_floating)`
pub(crate) const WINDOW_FLOATING: usize = 10417;
/// `offsetof(win_T,w_config.shadow)`
pub(crate) const WINDOW_SHADOW: usize = 10489;
/// `offsetof(win_T,w_grid_alloc.blending)`
pub(crate) const WINDOW_BLENDING: usize = 10378;
/// `NO_SCREEN`
pub(crate) const NO_SCREEN: i32 = 2;
/// `kOptTitle`
pub(crate) const TITLE_INDEX: i32 = 324;
/// `kOptIcon`
pub(crate) const ICON_INDEX: i32 = 137;
#[repr(C)]
pub struct LifecycleHost {
    pub table: *mut c_void,
    pub base: *const OptionHost,
    pub backup_flags: *const u32,
    pub virtual_flags: *const u32,
    pub side_scroll: *const i64,
    pub language_remap: *mut i32,
    pub language_no_remap: *mut i32,

    pub command_height_index: i32,
    pub title: *mut i32,
    pub icon: *mut i32,
    pub command_height: *mut i64,
}
macro_rules! lifecycle {
    ($name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $s:ident, $h:ident, $body:block) => {
        /// # Safety
        /// Host fields and borrowed option/window storage obey the Native contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name($($arg:$typ,)* host:*const LifecycleHost)->$ret {
            unsafe { let $s=&*host; #[allow(unused_variables)] let $h=&*$s.base; $body }
        }
    };
}
lifecycle!(reovim_get_option,(index:i32)->*mut c_void,s,h,{
    let _=h;
    debug_assert_ne!(index,-1);
    s.table.cast::<u8>().add(index as usize*STRIDE).cast()
});
lifecycle!(reovim_get_opt_idx,(value:*mut c_void)->i32,s,h,{
    let _=h;
    (value.cast::<u8>().offset_from(s.table.cast())/STRIDE as isize) as i32
});
lifecycle!(reovim_option_get_type,(index:i32)->i32,s,h,{load(reovim_get_option(index,s),super::OPTION_TYPE)});
lifecycle!(reovim_option_has_type,(index:i32,kind:i32)->bool,s,h,{let _=h;index != -1 && reovim_option_get_type(index,s)==kind});
lifecycle!(reovim_option_scope_idx,(index:i32,scope:i32)->isize,s,h,{*field::<isize>(reovim_get_option(index,s),super::OPTION_SCOPE_INDICES).add(scope as usize)});
lifecycle!(reovim_get_option_flags,(index:i32)->u32,s,h,{if index == -1 {0} else {load(reovim_get_option(index,s),super::OPTION_FLAGS)}});
lifecycle!(reovim_get_option_sctx,(index:i32)->*mut OptionContext,s,h,{field(reovim_get_option(index,s),super::OPTION_CONTEXT)});
lifecycle!(reovim_option_is_global_local,(index:i32)->bool,s,h,{let _=s;global_local_option(h,index)});
lifecycle!(reovim_option_was_set,(index:i32)->bool,s,h,{let _=h;debug_assert_ne!(index,-1);reovim_get_option_flags(index,s)&8!=0});
lifecycle!(reovim_reset_option_was_set,(index:i32)->(),s,h,{*field::<u32>(reovim_get_option(index,s),super::OPTION_FLAGS)&=!8});
lifecycle!(reovim_is_option_hidden,(index:i32)->bool,s,h,{
    if index == -1 {return false;}
    let option=reovim_get_option(index,s);
    load::<bool>(option,super::OPTION_IMMUTABLE) && load::<*mut c_void>(option,h.option_var)==ptr::addr_of_mut!((*field::<OptionValue>(option,super::OPTION_DEFAULT)).data).cast()
});
lifecycle!(reovim_get_option_varp_scope_from,(index:i32,flags:i32,buffer:*mut c_void,window:*mut c_void)->*mut c_void,s,h,{reovim_get_varp_scope_from(reovim_get_option(index,s),flags,buffer,window,h)});
lifecycle!(reovim_get_varp,(option:*mut c_void)->*mut c_void,s,h,{let _=s;let w=&*h.windows;reovim_get_varp_from(option,*w.current_buf,*w.current_win,h)});
lifecycle!(reovim_get_varp_scope,(option:*mut c_void,flags:i32)->*mut c_void,s,h,{let _=s;let w=&*h.windows;reovim_get_varp_scope_from(option,flags,*w.current_buf,*w.current_win,h)});
lifecycle!(reovim_get_bkc_flags,(buffer:*mut c_void)->u32,s,h,{let value=load(buffer,super::BUFFER_BACKUP_FLAGS);if value!=0 {value} else {*s.backup_flags}});
lifecycle!(reovim_get_ve_flags,(window:*mut c_void)->u32,s,h,{let value=load(window,super::WINDOW_VIRTUAL_FLAGS);(if value!=0 {value} else {*s.virtual_flags}) & !VIRTUAL_MASK});
lifecycle!(reovim_get_sidescrolloff_value,(window:*mut c_void)->i64,s,h,{let _=h;let value=load(window,WINDOW_SIDE_SCROLL);if value<0 {*s.side_scroll} else {value}});
lifecycle!(reovim_check_redraw,(flags:u32)->(),s,h,{let _=s;let w=&*h.windows;reovim_check_redraw_for(*w.current_buf,*w.current_win,flags,h)});
lifecycle!(reovim_redraw_titles,()->(),s,h,{let _=s;*super::NEED_TITLE=true;*h.tabline_redraw=true});
lifecycle!(reovim_check_blending,(window:*mut c_void)->(),s,h,{let _=h;*field::<bool>(window,WINDOW_BLENDING)=load::<i64>(window,WINDOW_BLEND)>0 || (load::<bool>(window,WINDOW_FLOATING)&&load::<bool>(window,WINDOW_SHADOW))});
lifecycle!(reovim_check_win_options,(window:*mut c_void)->(),s,h,{let _=s;reovim_check_winopt(field::<c_void>(window,WINDOW_OPTIONS),h);reovim_check_winopt(field::<c_void>(window,WINDOW_ALL_OPTIONS),h)});
lifecycle!(reovim_win_copy_options,(from:*mut c_void,to:*mut c_void)->(),s,h,{let _=s;reovim_copy_winopt(field::<c_void>(from,WINDOW_OPTIONS),field::<c_void>(to,WINDOW_OPTIONS),h);reovim_copy_winopt(field::<c_void>(from,WINDOW_ALL_OPTIONS),field::<c_void>(to,WINDOW_ALL_OPTIONS),h);reovim_didset_window_options(to,true,h)});
lifecycle!(reovim_did_set_title,()->(),s,h,{if *super::STARTUP!=NO_SCREEN {crate::storage::buffer_retired::maketitle()}});
lifecycle!(reovim_did_set_title_icon,(args:*mut OptionSet)->*const u8,s,h,{let _=(args,h);reovim_did_set_title(s);ptr::null()});
lifecycle!(reovim_did_set_modifiable,(args:*mut OptionSet)->*const u8,s,h,{let _=(args,h);reovim_redraw_titles(s);ptr::null()});
lifecycle!(reovim_did_set_eof_eol_fixeol_bomb,(args:*mut OptionSet)->*const u8,s,h,{let _=(args,h);reovim_redraw_titles(s);ptr::null()});
lifecycle!(reovim_did_set_autochdir,(args:*mut OptionSet)->*const u8,s,h,{let _=(args,h);crate::storage::buffer_retired::do_autochdir();ptr::null()});
lifecycle!(reovim_did_set_hlsearch,(args:*mut OptionSet)->*const u8,s,h,{let _=(args,h);crate::command::ex_docmd_retired::set_no_hlsearch(false);ptr::null()});
lifecycle!(reovim_did_set_langremap,(args:*mut OptionSet)->*const u8,s,h,{let _=(args,h);*s.language_no_remap=i32::from(*s.language_remap==0);ptr::null()});
lifecycle!(reovim_did_set_langnoremap,(args:*mut OptionSet)->*const u8,s,h,{let _=(args,h);*s.language_remap=i32::from(*s.language_no_remap==0);ptr::null()});
lifecycle!(reovim_did_set_foldlevel,(args:*mut OptionSet)->*const u8,s,h,{let _=(args,s);h.new_fold_level();ptr::null()});
lifecycle!(reovim_did_set_foldminlines,(args:*mut OptionSet)->*const u8,s,h,{let _=s;h.fold_update((*args).window);ptr::null()});
lifecycle!(reovim_did_set_lisp,(args:*mut OptionSet)->*const u8,s,h,{let _=s;h.buffer_chartab((*args).buffer,false);ptr::null()});
lifecycle!(reovim_did_set_showtabline,(args:*mut OptionSet)->*const u8,s,h,{let _=(args,h);s.screen_rows();ptr::null()});
lifecycle!(reovim_unset_option_local_value,(index:i32)->*const u8,s,h,{let _=s;debug_assert!(global_local_option(h,index));reovim_set_option_value(index,reovim_get_option_unset_value(index,h),2,h)});
lifecycle!(reovim_alloc_options_default,()->(),s,h,{for index in 0..super::OPTION_COUNT {let value=field::<OptionValue>(reovim_get_option(index as i32,s),super::OPTION_DEFAULT);value.write(reovim_optval_copy(value.read(),h));}});
lifecycle!(reovim_change_option_default,(index:i32,value:OptionValue)->(),s,h,{let slot=field::<OptionValue>(reovim_get_option(index,s),super::OPTION_DEFAULT);reovim_optval_free(slot.read(),h);slot.write(value)});
lifecycle!(reovim_set_string_default,(index:i32,value:*mut u8,allocated:bool)->(),s,h,{debug_assert_ne!(index,-1);let source=bytes(value);let len=source.len();let text=if allocated {value} else {duplicate_option_text(h,source)};reovim_change_option_default(index,OptionValue{kind:2,data:OptionData{string:OptionString{data:text,size:len}}},s)});
lifecycle!(reovim_set_init_tablocal,()->(),s,h,{*s.command_height=(*field::<OptionValue>(reovim_get_option(s.command_height_index,s),super::OPTION_DEFAULT)).data.number});
lifecycle!(reovim_set_iminsert_global,(buffer:*mut c_void)->(),s,h,{let _=s;*h.insert_mode_global=load(buffer,super::BUFFER_INSERT_MODE)});
lifecycle!(reovim_set_imsearch_global,(buffer:*mut c_void)->(),s,h,{let _=s;*h.search_mode_global=load(buffer,super::BUFFER_SEARCH_MODE)});
lifecycle!(reovim_reset_modifiable,()->(),s,h,{*field::<i32>(*(*h.windows).current_buf,super::BUFFER_MODIFIABLE)=0;*super::MODIFIABLE_GLOBAL.cast_mut()=0;let index=crate::options::retired::find_option_len;let index=index(c"modifiable".as_ptr().cast(),10);reovim_change_option_default(index,OptionValue{kind:0,data:OptionData{boolean:0}},s)});
lifecycle!(reovim_set_title_defaults,()->(),s,h,{let _=h;for (index,variable) in [(TITLE_INDEX,s.title),(ICON_INDEX,s.icon)] {if !reovim_option_was_set(index,s) {reovim_change_option_default(index,OptionValue{kind:0,data:OptionData{boolean:0}},s);*variable=0;}}});
crate::foundations::layout!(
    reovim_option_lifecycle_layout,
    LifecycleHost {
        table,
        base,
        backup_flags,
        virtual_flags,
        side_scroll,
        language_remap,
        language_no_remap,
        command_height_index,
        title,
        icon,
        command_height
    }
);

impl LifecycleHost {
    #[inline]
    pub(crate) unsafe fn screen_rows(&self) {
        unsafe { crate::value::window::reovim_win_new_screen_rows((*self.base).windows) }
    }
}

pub(crate) unsafe fn set_init_tablocal() {
    unsafe { reovim_set_init_tablocal(crate::host_tables::option_lifecycle()) }
}
