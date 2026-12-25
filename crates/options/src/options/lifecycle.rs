//! Option table storage and change callbacks borrow Native global/window state.
use super::*;
use crate::typed_refs::{BufferRef, WindowRef, buf, win};
use core::sync::atomic::Ordering::Relaxed;
// Batch 24 z2: former `LifecycleHost` scalar fields, initialized in `option_retired.rs`.
/// `kOptVeFlagNone|kOptVeFlagNoneU`
/// `NO_SCREEN`
pub(crate) const NO_SCREEN: i32 = 2;
/// `kOptTitle`
pub(crate) const TITLE_INDEX: i32 = ids::K_OPT_TITLE;
/// `kOptIcon`
pub(crate) const ICON_INDEX: i32 = ids::K_OPT_ICON;
/// `kOptCmdheight`
pub const COMMAND_HEIGHT_INDEX: i32 = ids::K_OPT_CMDHEIGHT;
/// The table row of an option.
#[inline]
pub fn reovim_get_option(index: i32) -> &'static VimOption {
    &super::option_retired::table::OPTIONS[index as usize]
}
/// The row of an index that may be `kOptInvalid`.
fn known_option(index: i32) -> Option<&'static VimOption> {
    (index != -1).then(|| reovim_get_option(index))
}
pub extern "C" fn reovim_option_get_type(index: i32) -> i32 {
    reovim_get_option(index).kind().code()
}
pub extern "C" fn reovim_option_has_type(index: i32, kind: i32) -> bool {
    index != -1 && reovim_option_get_type(index) == kind
}
pub extern "C" fn reovim_option_scope_idx(index: i32, scope: i32) -> isize {
    reovim_get_option(index).scope_indices[scope as usize]
}
pub extern "C" fn reovim_get_option_flags(index: i32) -> u32 {
    known_option(index).map_or(0, VimOption::flags)
}
pub extern "C" fn reovim_option_is_global_local(index: i32) -> bool {
    known_option(index).is_some_and(VimOption::is_global_local)
}
pub extern "C" fn reovim_option_was_set(index: i32) -> bool {
    debug_assert_ne!(index, -1);
    reovim_get_option_flags(index) & 8 != 0
}
pub extern "C" fn reovim_reset_option_was_set(index: i32) {
    reovim_get_option(index).clear_flags(8);
}
pub extern "C" fn reovim_is_option_hidden(index: i32) -> bool {
    known_option(index).is_some_and(VimOption::is_hidden)
}
option_cb!(reovim_get_option_varp_scope_from,(index:i32,flags:i32,buffer:*mut c_void,window:*mut c_void)->*mut c_void,{reovim_get_varp_scope_from(reovim_get_option(index),flags,buffer,window)});
option_cb!(reovim_get_varp,(option:&VimOption)->*mut c_void,{reovim_get_varp_from(option,*crate::value::window::host::current_buf(),*crate::value::window::host::current_win())});
option_cb!(reovim_get_varp_scope,(option:&VimOption,flags:i32)->*mut c_void,{reovim_get_varp_scope_from(option,flags,*crate::value::window::host::current_buf(),*crate::value::window::host::current_win())});
option_cb!(reovim_get_bkc_flags,(buffer:*mut c_void)->u32,{let value=BufferRef::from_raw_unchecked(buffer).read(buf::BACKUP_FLAGS);if value!=0 {value} else {reovim_base::editor_globals::BKC_FLAGS.get()}});
option_cb!(reovim_get_ve_flags,(window:*mut c_void)->u32,{WindowRef::from_raw_unchecked(window).as_live().virtual_edit_flags()});
option_cb!(reovim_get_sidescrolloff_value,(window:*mut c_void)->i64,{let value=WindowRef::from_raw_unchecked(window).read(win::SIDE_SCROLL);if value<0 {reovim_base::option_values::SIDESCROLLOFF.get()} else {value}});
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
pub extern "C" fn reovim_did_set_hlsearch(_args: *mut OptionSet) -> *const u8 {
    crate::upcalls_l4_eval::reovim_upcall_l4e_set_no_hlsearch(false);
    ptr::null()
}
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
pub extern "C" fn reovim_did_set_foldlevel(_args: *mut OptionSet) -> *const u8 {
    crate::upcalls_l2::reovim_upcall_l2_fold_new_level();
    ptr::null()
}
option_cb!(reovim_did_set_foldminlines,(args:*mut OptionSet)->*const u8,{crate::upcalls_l2::reovim_upcall_l2_fold_update_all((*args).window);ptr::null()});
option_cb!(reovim_did_set_lisp,(args:*mut OptionSet)->*const u8,{crate::upcalls_l4_eval::reovim_upcall_l4e_t_buf_init_chartab((*args).buffer,false);ptr::null()});
pub extern "C" fn reovim_did_set_showtabline(_args: *mut OptionSet) -> *const u8 {
    crate::value::window::reovim_win_new_screen_rows();
    ptr::null()
}
option_cb!(reovim_unset_option_local_value,(index:i32)->*const u8,{debug_assert!(global_local_option(index));reovim_set_option_value(index,reovim_get_option_unset_value(index),2)});
/// Gives every hidden option a default text of its own.
pub fn own_hidden_defaults() {
    for option in super::option_retired::table::OPTIONS
        .iter()
        .filter(|option| option.is_hidden())
    {
        option.default.make_own();
    }
}
/// Replaces the default of an option by a value of the option's type.
pub fn change_option_default(index: i32, value: DefaultValue) {
    let changed = reovim_get_option(index).default.set(value);
    debug_assert!(changed, "the default has another type than the option");
}
pub extern "C" fn reovim_set_init_tablocal() {
    if let OptionDefault::Number(height) = &reovim_get_option(COMMAND_HEIGHT_INDEX).default {
        reovim_base::option_values::CMDHEIGHT.set(height.load(Relaxed));
    }
}
option_cb!(reovim_set_iminsert_global,(buffer:*mut c_void)->(),{reovim_base::option_values::IMINSERT.set(BufferRef::from_raw_unchecked(buffer).read(buf::INSERT_MODE))});
option_cb!(reovim_set_imsearch_global,(buffer:*mut c_void)->(),{reovim_base::option_values::IMSEARCH.set(BufferRef::from_raw_unchecked(buffer).read(buf::SEARCH_MODE))});
pub extern "C" fn reovim_reset_modifiable() {
    if let Some(mut buffer) = reovim_base::live_state::current_buffer_mut() {
        buffer.write(buf::MODIFIABLE, 0);
    }
    reovim_base::option_values::MODIFIABLE.set(false);
    change_option_default(ids::K_OPT_MODIFIABLE, DefaultValue::Boolean(0));
}
pub extern "C" fn reovim_set_title_defaults() {
    for (index, option) in [
        (TITLE_INDEX, &reovim_base::option_values::TITLE),
        (ICON_INDEX, &reovim_base::option_values::ICON),
    ] {
        if !reovim_option_was_set(index) {
            change_option_default(index, DefaultValue::Boolean(0));
            option.set(false);
        }
    }
}
