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
/// `kOptCmdheight`
pub const COMMAND_HEIGHT_INDEX: i32 = 44;
macro_rules! lifecycle {
    ($name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $h:ident, $body:block) => {
        /// # Safety
        /// Host fields and borrowed option/window storage obey the Native contract.
        pub unsafe extern "C" fn $name($($arg:$typ,)*)->$ret {
            unsafe { #[allow(unused_variables)] let $h=&super::retired::REOVIM_OPTION_HOST.0; $body }
        }
    };
}
lifecycle!(reovim_get_option,(index:i32)->*mut c_void,h,{
    let _=h;
    debug_assert_ne!(index,-1);
    super::option_retired::options_table_ptr().add(index as usize * STRIDE).cast()
});
lifecycle!(reovim_get_opt_idx,(value:*mut c_void)->i32,h,{
    let _=h;
    (value.cast::<u8>().offset_from(super::option_retired::options_table_ptr()) / STRIDE as isize) as i32
});
lifecycle!(reovim_option_get_type,(index:i32)->i32,h,{load(reovim_get_option(index),super::OPTION_TYPE)});
lifecycle!(reovim_option_has_type,(index:i32,kind:i32)->bool,h,{let _=h;index != -1 && reovim_option_get_type(index)==kind});
lifecycle!(reovim_option_scope_idx,(index:i32,scope:i32)->isize,h,{*field::<isize>(reovim_get_option(index),super::OPTION_SCOPE_INDICES).add(scope as usize)});
lifecycle!(reovim_get_option_flags,(index:i32)->u32,h,{if index == -1 {0} else {load(reovim_get_option(index),super::OPTION_FLAGS)}});
lifecycle!(reovim_get_option_sctx,(index:i32)->*mut OptionContext,h,{field(reovim_get_option(index),super::OPTION_CONTEXT)});
lifecycle!(reovim_option_is_global_local,(index:i32)->bool,h,{global_local_option(h,index)});
lifecycle!(reovim_option_was_set,(index:i32)->bool,h,{let _=h;debug_assert_ne!(index,-1);reovim_get_option_flags(index)&8!=0});
lifecycle!(reovim_reset_option_was_set,(index:i32)->(),h,{*field::<u32>(reovim_get_option(index),super::OPTION_FLAGS)&=!8});
lifecycle!(reovim_is_option_hidden,(index:i32)->bool,h,{
    if index == -1 {return false;}
    let option=reovim_get_option(index);
    load::<bool>(option,super::OPTION_IMMUTABLE) && load::<*mut c_void>(option,super::OPTION_VAR)==ptr::addr_of_mut!((*field::<OptionValue>(option,super::OPTION_DEFAULT)).data).cast()
});
lifecycle!(reovim_get_option_varp_scope_from,(index:i32,flags:i32,buffer:*mut c_void,window:*mut c_void)->*mut c_void,h,{reovim_get_varp_scope_from(reovim_get_option(index),flags,buffer,window,h)});
lifecycle!(reovim_get_varp,(option:*mut c_void)->*mut c_void,h,{let w=&*h.windows();reovim_get_varp_from(option,*w.current_buf(),*w.current_win(),h)});
lifecycle!(reovim_get_varp_scope,(option:*mut c_void,flags:i32)->*mut c_void,h,{let w=&*h.windows();reovim_get_varp_scope_from(option,flags,*w.current_buf(),*w.current_win(),h)});
lifecycle!(reovim_get_bkc_flags,(buffer:*mut c_void)->u32,h,{let value=load(buffer,super::BUFFER_BACKUP_FLAGS);if value!=0 {value} else {*(&raw const crate::startup::globals_retired::bkc_flags).cast::<u32>()}});
lifecycle!(reovim_get_ve_flags,(window:*mut c_void)->u32,h,{let value=load(window,super::WINDOW_VIRTUAL_FLAGS);(if value!=0 {value} else {*(&raw const crate::startup::globals_retired::ve_flags).cast::<u32>()}) & !VIRTUAL_MASK});
lifecycle!(reovim_get_sidescrolloff_value,(window:*mut c_void)->i64,h,{let _=h;let value=load(window,WINDOW_SIDE_SCROLL);if value<0 {*(&raw const crate::startup::globals_retired::p_siso).cast::<i64>()} else {value}});
lifecycle!(reovim_check_redraw,(flags:u32)->(),h,{let w=&*h.windows();reovim_check_redraw_for(*w.current_buf(),*w.current_win(),flags,h)});
lifecycle!(reovim_redraw_titles,()->(),h,{*super::NEED_TITLE=true;*h.tabline_redraw()=true});
lifecycle!(reovim_check_blending,(window:*mut c_void)->(),h,{let _=h;*field::<bool>(window,WINDOW_BLENDING)=load::<i64>(window,WINDOW_BLEND)>0 || (load::<bool>(window,WINDOW_FLOATING)&&load::<bool>(window,WINDOW_SHADOW))});
lifecycle!(reovim_check_win_options,(window:*mut c_void)->(),h,{reovim_check_winopt(field::<c_void>(window,WINDOW_OPTIONS),h);reovim_check_winopt(field::<c_void>(window,WINDOW_ALL_OPTIONS),h)});
lifecycle!(reovim_win_copy_options,(from:*mut c_void,to:*mut c_void)->(),h,{reovim_copy_winopt(field::<c_void>(from,WINDOW_OPTIONS),field::<c_void>(to,WINDOW_OPTIONS),h);reovim_copy_winopt(field::<c_void>(from,WINDOW_ALL_OPTIONS),field::<c_void>(to,WINDOW_ALL_OPTIONS),h);reovim_didset_window_options(to,true,h)});
lifecycle!(reovim_did_set_title,()->(),h,{if *super::STARTUP!=NO_SCREEN {crate::upcalls_l2_storage::reovim_upcall_l2s_maketitle()}});
lifecycle!(reovim_did_set_title_icon,(args:*mut OptionSet)->*const u8,h,{let _=(args,h);reovim_did_set_title();ptr::null()});
lifecycle!(reovim_did_set_modifiable,(args:*mut OptionSet)->*const u8,h,{let _=(args,h);reovim_redraw_titles();ptr::null()});
lifecycle!(reovim_did_set_eof_eol_fixeol_bomb,(args:*mut OptionSet)->*const u8,h,{let _=(args,h);reovim_redraw_titles();ptr::null()});
lifecycle!(reovim_did_set_autochdir,(args:*mut OptionSet)->*const u8,h,{let _=(args,h);crate::upcalls_l2_storage::reovim_upcall_l2s_do_autochdir();ptr::null()});
lifecycle!(reovim_did_set_hlsearch,(args:*mut OptionSet)->*const u8,h,{let _=(args,h);crate::upcalls_l4_eval::reovim_upcall_l4e_set_no_hlsearch(false);ptr::null()});
lifecycle!(reovim_did_set_langremap,(args:*mut OptionSet)->*const u8,h,{let _=(args,h);*(&raw mut crate::startup::globals_retired::p_lnr).cast::<i32>()=i32::from(*(&raw mut crate::startup::globals_retired::p_lrm).cast::<i32>()==0);ptr::null()});
lifecycle!(reovim_did_set_langnoremap,(args:*mut OptionSet)->*const u8,h,{let _=(args,h);*(&raw mut crate::startup::globals_retired::p_lrm).cast::<i32>()=i32::from(*(&raw mut crate::startup::globals_retired::p_lnr).cast::<i32>()==0);ptr::null()});
lifecycle!(reovim_did_set_foldlevel,(args:*mut OptionSet)->*const u8,h,{let _=args;h.new_fold_level();ptr::null()});
lifecycle!(reovim_did_set_foldminlines,(args:*mut OptionSet)->*const u8,h,{h.fold_update((*args).window);ptr::null()});
lifecycle!(reovim_did_set_lisp,(args:*mut OptionSet)->*const u8,h,{h.buffer_chartab((*args).buffer,false);ptr::null()});
lifecycle!(reovim_did_set_showtabline,(args:*mut OptionSet)->*const u8,h,{let _=args;crate::value::window::reovim_win_new_screen_rows(h.windows());ptr::null()});
lifecycle!(reovim_unset_option_local_value,(index:i32)->*const u8,h,{debug_assert!(global_local_option(h,index));reovim_set_option_value(index,reovim_get_option_unset_value(index,h),2,h)});
/// One bit per option: its default owns an allocated string, set through
/// `reovim_change_option_default` or copied by `reovim_own_hidden_defaults`. Other table
/// defaults stay in static storage and are never freed.
static OWNED_DEFAULTS: [core::sync::atomic::AtomicU64; super::OPTION_COUNT.div_ceil(64)] =
    [const { core::sync::atomic::AtomicU64::new(0) }; super::OPTION_COUNT.div_ceil(64)];
fn set_default_owned(index: i32, owned: bool) {
    let index = index as usize;
    let bit = 1u64 << (index % 64);
    let slot = &OWNED_DEFAULTS[index / 64];
    if owned {
        slot.fetch_or(bit, core::sync::atomic::Ordering::Relaxed);
    } else {
        slot.fetch_and(!bit, core::sync::atomic::Ordering::Relaxed);
    }
}
pub(super) fn default_is_owned(index: i32) -> bool {
    let index = index as usize;
    (OWNED_DEFAULTS[index / 64].load(core::sync::atomic::Ordering::Relaxed)
        & (1u64 << (index % 64)))
        != 0
}
// A hidden option's variable is its default slot, so `:set` frees and replaces that value
// like any live one: only those defaults are copied into allocated strings at startup.
lifecycle!(reovim_own_hidden_defaults,()->(),h,{for index in 0..super::OPTION_COUNT as i32 {if reovim_is_option_hidden(index) {let value=field::<OptionValue>(reovim_get_option(index),super::OPTION_DEFAULT);if value.read().kind==2 {value.write(reovim_optval_copy(value.read(),h));set_default_owned(index,true);}}}});
lifecycle!(reovim_change_option_default,(index:i32,value:OptionValue)->(),h,{let slot=field::<OptionValue>(reovim_get_option(index),super::OPTION_DEFAULT);if default_is_owned(index) {reovim_optval_free(slot.read(),h);}set_default_owned(index,value.kind==2);slot.write(value)});
lifecycle!(reovim_set_string_default,(index:i32,value:*mut u8,allocated:bool)->(),h,{debug_assert_ne!(index,-1);let source=bytes(value);let len=source.len();let text=if allocated {value} else {duplicate_option_text(h,source)};reovim_change_option_default(index,OptionValue{kind:2,data:OptionData{string:OptionString{data:text,size:len}}})});
lifecycle!(reovim_set_init_tablocal,()->(),h,{*(&raw mut crate::startup::globals_retired::p_ch).cast::<i64>()=(*field::<OptionValue>(reovim_get_option(COMMAND_HEIGHT_INDEX),super::OPTION_DEFAULT)).data.number});
lifecycle!(reovim_set_iminsert_global,(buffer:*mut c_void)->(),h,{*h.insert_mode_global()=load(buffer,super::BUFFER_INSERT_MODE)});
lifecycle!(reovim_set_imsearch_global,(buffer:*mut c_void)->(),h,{*h.search_mode_global()=load(buffer,super::BUFFER_SEARCH_MODE)});
lifecycle!(reovim_reset_modifiable,()->(),h,{*field::<i32>(*(*h.windows()).current_buf(),super::BUFFER_MODIFIABLE)=0;*super::MODIFIABLE_GLOBAL.cast_mut()=0;let index=crate::options::retired::find_option_len;let index=index(c"modifiable".as_ptr().cast(),10);reovim_change_option_default(index,OptionValue{kind:0,data:OptionData{boolean:0}})});
lifecycle!(reovim_set_title_defaults,()->(),h,{let _=h;for (index,variable) in [(TITLE_INDEX,(&raw mut crate::startup::globals_retired::p_title).cast::<i32>()),(ICON_INDEX,(&raw mut crate::startup::globals_retired::p_icon).cast::<i32>())] {if !reovim_option_was_set(index) {reovim_change_option_default(index,OptionValue{kind:0,data:OptionData{boolean:0}});*variable=0;}}});

pub(crate) unsafe fn set_init_tablocal() {
    unsafe { reovim_set_init_tablocal() }
}
