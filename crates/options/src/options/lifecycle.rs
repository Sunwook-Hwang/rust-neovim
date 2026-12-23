//! Option table storage and change callbacks borrow Native global/window state.
use super::*;
use crate::typed_refs::{BufferRef, WindowRef, buf, win};
// Batch 24 z2: former `LifecycleHost` scalar fields, initialized in `option_retired.rs`.
/// `sizeof(vimoption_T)`
pub(crate) const STRIDE: usize = size_of::<super::option_retired::VimOption>();
/// `kOptVeFlagNone|kOptVeFlagNoneU`
pub(crate) const VIRTUAL_MASK: u32 = 48;
/// `NO_SCREEN`
pub(crate) const NO_SCREEN: i32 = 2;
/// `kOptTitle`
pub(crate) const TITLE_INDEX: i32 = ids::K_OPT_TITLE;
/// `kOptIcon`
pub(crate) const ICON_INDEX: i32 = ids::K_OPT_ICON;
/// `kOptCmdheight`
pub const COMMAND_HEIGHT_INDEX: i32 = ids::K_OPT_CMDHEIGHT;
option_safe!(reovim_get_option,(index:i32)->*mut c_void,{
    assert!((0..super::OPTION_COUNT as i32).contains(&index));
    super::option_retired::options_table_ptr().add(index as usize * STRIDE).cast()
});
option_cb!(reovim_get_opt_idx,(value:*mut c_void)->i32,{
    (value.cast::<u8>().offset_from(super::option_retired::options_table_ptr()) / STRIDE as isize) as i32
});
option_safe!(reovim_option_get_type,(index:i32)->i32,{load(reovim_get_option(index),super::OPTION_TYPE)});
pub extern "C" fn reovim_option_has_type(index: i32, kind: i32) -> bool {
    index != -1 && reovim_option_get_type(index) == kind
}
option_safe!(reovim_option_scope_idx,(index:i32,scope:i32)->isize,{*field::<isize>(reovim_get_option(index),super::OPTION_SCOPE_INDICES).add(scope as usize)});
option_safe!(reovim_get_option_flags,(index:i32)->u32,{if index == -1 {0} else {load(reovim_get_option(index),super::OPTION_FLAGS)}});
option_safe!(reovim_get_option_sctx,(index:i32)->*mut OptionContext,{field(reovim_get_option(index),super::OPTION_CONTEXT)});
option_safe!(reovim_option_is_global_local,(index:i32)->bool,{index != -1 && !load::<u8>(reovim_get_option(index),super::OPTION_SCOPES).is_power_of_two()});
pub extern "C" fn reovim_option_was_set(index: i32) -> bool {
    debug_assert_ne!(index, -1);
    reovim_get_option_flags(index) & 8 != 0
}
option_safe!(reovim_reset_option_was_set,(index:i32)->(),{*field::<u32>(reovim_get_option(index),super::OPTION_FLAGS)&=!8});
option_safe!(reovim_is_option_hidden,(index:i32)->bool,{
    if index == -1 {return false;}
    let option=reovim_get_option(index);
    load::<bool>(option,super::OPTION_IMMUTABLE) && load::<*mut c_void>(option,super::OPTION_VAR)==ptr::addr_of_mut!((*field::<OptionValue>(option,super::OPTION_DEFAULT)).data).cast()
});
option_cb!(reovim_get_option_varp_scope_from,(index:i32,flags:i32,buffer:*mut c_void,window:*mut c_void)->*mut c_void,{reovim_get_varp_scope_from(reovim_get_option(index),flags,buffer,window)});
option_cb!(reovim_get_varp,(option:*mut c_void)->*mut c_void,{reovim_get_varp_from(option,*crate::value::window::host::current_buf(),*crate::value::window::host::current_win())});
option_cb!(reovim_get_varp_scope,(option:*mut c_void,flags:i32)->*mut c_void,{reovim_get_varp_scope_from(option,flags,*crate::value::window::host::current_buf(),*crate::value::window::host::current_win())});
option_cb!(reovim_get_bkc_flags,(buffer:*mut c_void)->u32,{let value=BufferRef::from_raw_unchecked(buffer).read(buf::BACKUP_FLAGS);if value!=0 {value} else {reovim_base::editor_globals::BKC_FLAGS.get()}});
option_cb!(reovim_get_ve_flags,(window:*mut c_void)->u32,{let value=WindowRef::from_raw_unchecked(window).read(win::VIRTUAL_FLAGS);(if value!=0 {value} else {reovim_base::editor_globals::VE_FLAGS.get()}) & !VIRTUAL_MASK});
option_cb!(reovim_get_sidescrolloff_value,(window:*mut c_void)->i64,{let value=WindowRef::from_raw_unchecked(window).read(win::SIDE_SCROLL);if value<0 {*crate::startup::globals_retired::p_siso.get().cast_const().cast::<i64>()} else {value}});
option_cb!(reovim_check_redraw,(flags:u32)->(),{reovim_check_redraw_for(*crate::value::window::host::current_buf(),*crate::value::window::host::current_win(),flags)});
pub extern "C" fn reovim_redraw_titles() {
    reovim_base::editor_globals::set_need_maketitle(1);
    reovim_base::editor_globals::set_redraw_tabline(true);
}
option_cb!(reovim_check_blending,(window:*mut c_void)->(),{let win=WindowRef::from_raw_unchecked(window);win.write(win::BLENDING,win.read(win::BLEND)>0 || (win.read(win::FLOATING)&&win.read(win::SHADOW)))});
option_cb!(reovim_check_win_options,(window:*mut c_void)->(),{let win=WindowRef::from_raw_unchecked(window);reovim_check_winopt(win.field(win::OPTIONS));reovim_check_winopt(win.field(win::ALL_OPTIONS))});
option_cb!(reovim_win_copy_options,(from:*mut c_void,to:*mut c_void)->(),{let (from,to)=(WindowRef::from_raw_unchecked(from),WindowRef::from_raw_unchecked(to));reovim_copy_winopt(from.field(win::OPTIONS),to.field(win::OPTIONS));reovim_copy_winopt(from.field(win::ALL_OPTIONS),to.field(win::ALL_OPTIONS));reovim_didset_window_options(to.as_ptr(),true)});
option_cb!(reovim_did_set_title,()->(),{if reovim_base::editor_globals::starting()!=NO_SCREEN {crate::upcalls_l2_storage::reovim_upcall_l2s_maketitle()}});
option_cb!(reovim_did_set_title_icon,(args:*mut OptionSet)->*const u8,{let _=args;reovim_did_set_title();ptr::null()});
/// # Safety
/// Option callback arguments follow the Native contract.
pub unsafe extern "C" fn reovim_did_set_modifiable(_args: *mut OptionSet) -> *const u8 {
    reovim_redraw_titles();
    ptr::null()
}
/// # Safety
/// Option callback arguments follow the Native contract.
pub unsafe extern "C" fn reovim_did_set_eof_eol_fixeol_bomb(_args: *mut OptionSet) -> *const u8 {
    reovim_redraw_titles();
    ptr::null()
}
option_cb!(reovim_did_set_autochdir,(args:*mut OptionSet)->*const u8,{let _=args;crate::upcalls_l2_storage::reovim_upcall_l2s_do_autochdir();ptr::null()});
option_cb!(reovim_did_set_hlsearch,(args:*mut OptionSet)->*const u8,{let _=args;crate::upcalls_l4_eval::reovim_upcall_l4e_set_no_hlsearch(false);ptr::null()});
/// `'langremap'` and `'langnoremap'` are each other's negation.
///
/// # Safety
/// None; `unsafe` only matches the callback type of the options table.
pub unsafe extern "C" fn reovim_did_set_langremap(_args: *mut OptionSet) -> *const u8 {
    reovim_base::option_values::LANGNOREMAP.set(!reovim_base::option_values::LANGREMAP.get());
    ptr::null()
}
/// `'langnoremap'` and `'langremap'` are each other's negation.
///
/// # Safety
/// None; `unsafe` only matches the callback type of the options table.
pub unsafe extern "C" fn reovim_did_set_langnoremap(_args: *mut OptionSet) -> *const u8 {
    reovim_base::option_values::LANGREMAP.set(!reovim_base::option_values::LANGNOREMAP.get());
    ptr::null()
}
option_cb!(reovim_did_set_foldlevel,(args:*mut OptionSet)->*const u8,{let _=args;crate::upcalls_l2::reovim_upcall_l2_fold_new_level();ptr::null()});
option_cb!(reovim_did_set_foldminlines,(args:*mut OptionSet)->*const u8,{crate::upcalls_l2::reovim_upcall_l2_fold_update_all((*args).window);ptr::null()});
option_cb!(reovim_did_set_lisp,(args:*mut OptionSet)->*const u8,{crate::upcalls_l4_eval::reovim_upcall_l4e_t_buf_init_chartab((*args).buffer,false);ptr::null()});
option_cb!(reovim_did_set_showtabline,(args:*mut OptionSet)->*const u8,{let _=args;crate::value::window::reovim_win_new_screen_rows();ptr::null()});
option_cb!(reovim_unset_option_local_value,(index:i32)->*const u8,{debug_assert!(global_local_option(index));reovim_set_option_value(index,reovim_get_option_unset_value(index),2)});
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
option_cb!(reovim_own_hidden_defaults,()->(),{for index in 0..super::OPTION_COUNT as i32 {if reovim_is_option_hidden(index) {let value=field::<OptionValue>(reovim_get_option(index),super::OPTION_DEFAULT);if value.read().kind==2 {value.write(reovim_optval_copy(value.read()));set_default_owned(index,true);}}}});
option_cb!(reovim_change_option_default,(index:i32,value:OptionValue)->(),{let slot=field::<OptionValue>(reovim_get_option(index),super::OPTION_DEFAULT);if default_is_owned(index) {reovim_optval_free(slot.read());}set_default_owned(index,value.kind==2);slot.write(value)});
option_cb!(reovim_set_string_default,(index:i32,value:*mut u8,allocated:bool)->(),{debug_assert_ne!(index,-1);let source=bytes(value);let len=source.len();let text=if allocated {value} else {duplicate_option_text(source)};reovim_change_option_default(index,OptionValue{kind:2,data:OptionData{string:OptionString{data:text,size:len}}})});
option_safe!(reovim_set_init_tablocal,()->(),{*crate::startup::globals_retired::p_ch.get().cast::<i64>()=(*field::<OptionValue>(reovim_get_option(COMMAND_HEIGHT_INDEX),super::OPTION_DEFAULT)).data.number});
option_cb!(reovim_set_iminsert_global,(buffer:*mut c_void)->(),{*crate::options::host::insert_mode_global()=BufferRef::from_raw_unchecked(buffer).read(buf::INSERT_MODE)});
option_cb!(reovim_set_imsearch_global,(buffer:*mut c_void)->(),{*crate::options::host::search_mode_global()=BufferRef::from_raw_unchecked(buffer).read(buf::SEARCH_MODE)});
option_safe!(reovim_reset_modifiable,()->(),{BufferRef::from_raw_unchecked(*crate::value::window::host::current_buf()).write(buf::MODIFIABLE,0);reovim_base::option_values::MODIFIABLE.set(false);let index=super::lookup::find(b"modifiable");reovim_change_option_default(index,OptionValue{kind:0,data:OptionData{boolean:0}})});
option_cb!(reovim_set_title_defaults,()->(),{for (index,option) in [(TITLE_INDEX,&reovim_base::option_values::TITLE),(ICON_INDEX,&reovim_base::option_values::ICON)] {if !reovim_option_was_set(index) {reovim_change_option_default(index,OptionValue{kind:0,data:OptionData{boolean:0}});option.set(false);}}});
