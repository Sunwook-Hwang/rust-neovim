//! Link-time downcall shims for `reovim-state::options_facade`.
#![allow(
    clippy::missing_safety_doc,
    clippy::too_many_arguments,
    non_snake_case,
    unused_imports
)]
use core::ffi::c_void;
use reovim_base::options_consts::*;
use reovim_state::script::api_object::{ApiArray, ApiData, ApiError, ApiObject, ApiString};
use reovim_state::value::abi_types::{CommandContextRule, CommandExprAst, PopupItem};

macro_rules! upcall_opt {
    ($name:ident, ($($arg:ident : $typ:ty),* $(,)?) $(-> $ret:ty)?, $target:path) => {
        #[unsafe(export_name = stringify!($name))]
        pub unsafe extern "C-unwind" fn $name($($arg: $typ),*) $(-> $ret)? {
            // SAFETY: Link-time downcall ABI caller satisfies target preconditions on the main thread.
            unsafe { $target($($arg),*) }
        }
    };
}

macro_rules! upcall_opt_host {
    (drop_host $name:ident, ($($arg:ident : $typ:ty),* $(,)?) $(-> $ret:ty)?, $target:path) => {
        #[unsafe(export_name = stringify!($name))]
        pub unsafe extern "C-unwind" fn $name($($arg: $typ,)* _host: *const c_void) $(-> $ret)? {
            // SAFETY: Link-time downcall ABI caller satisfies target preconditions against the static `OptionHost`.
            unsafe { $target($($arg,)* &raw const crate::options::retired::REOVIM_OPTION_HOST.0) }
        }
    };
    ($name:ident, ($($arg:ident : $typ:ty),* $(,)?) $(-> $ret:ty)?, $target:path) => {
        #[unsafe(export_name = stringify!($name))]
        pub unsafe extern "C-unwind" fn $name($($arg: $typ),*) $(-> $ret)? {
            // SAFETY: Link-time downcall ABI caller satisfies target preconditions against the static `OptionHost`.
            unsafe { $target($($arg,)* &raw const crate::options::retired::REOVIM_OPTION_HOST.0) }
        }
    };
}

upcall_opt_host!(reovim_upcall_opt_copy_option_part, (option: *mut *mut u8, buffer: *mut u8, capacity: usize, separators: *mut u8) -> usize, crate::options::reovim_copy_option_part);
#[unsafe(export_name = "reovim_upcall_opt_dump_set_option_copy_stats")]
pub unsafe extern "C-unwind" fn reovim_upcall_opt_dump_set_option_copy_stats() {
    crate::options::dump_set_option_copy_stats()
}
#[unsafe(export_name = "reovim_upcall_opt_free_option")]
pub unsafe extern "C-unwind" fn reovim_upcall_opt_free_option(_h: *const c_void, value: *mut u8) {
    unsafe { crate::options::free_option(&crate::options::retired::REOVIM_OPTION_HOST.0, value) }
}
upcall_opt!(reovim_upcall_opt_lc_reovim_check_blending, (window: *mut c_void), crate::options::lifecycle::reovim_check_blending);
upcall_opt!(reovim_upcall_opt_lc_reovim_get_bkc_flags, (buffer: *mut c_void) -> u32, crate::options::lifecycle::reovim_get_bkc_flags);
upcall_opt!(reovim_upcall_opt_lc_reovim_get_sidescrolloff_value, (window: *mut c_void) -> i64, crate::options::lifecycle::reovim_get_sidescrolloff_value);
upcall_opt!(reovim_upcall_opt_lc_reovim_get_ve_flags, (window: *mut c_void) -> u32, crate::options::lifecycle::reovim_get_ve_flags);
#[unsafe(export_name = "reovim_upcall_opt_lc_reovim_option_was_set")]
pub unsafe extern "C-unwind" fn reovim_upcall_opt_lc_reovim_option_was_set(index: i32) -> bool {
    crate::options::lifecycle::reovim_option_was_set(index)
}
#[unsafe(export_name = "reovim_upcall_opt_lc_reovim_reset_option_was_set")]
pub unsafe extern "C-unwind" fn reovim_upcall_opt_lc_reovim_reset_option_was_set(index: i32) {
    crate::options::lifecycle::reovim_reset_option_was_set(index)
}
upcall_opt!(reovim_upcall_opt_lc_reovim_set_iminsert_global, (buffer: *mut c_void), crate::options::lifecycle::reovim_set_iminsert_global);
upcall_opt!(reovim_upcall_opt_lc_reovim_win_copy_options, (from: *mut c_void, o: *mut c_void), crate::options::lifecycle::reovim_win_copy_options);
#[unsafe(export_name = "reovim_upcall_opt_lc_set_init_tablocal")]
pub unsafe extern "C-unwind" fn reovim_upcall_opt_lc_set_init_tablocal() {
    crate::options::lifecycle::reovim_set_init_tablocal()
}
#[unsafe(export_name = "reovim_upcall_opt_lk_find")]
pub unsafe extern "C-unwind" fn reovim_upcall_opt_lk_find(ptr: *const u8, len: usize) -> i32 {
    unsafe { crate::options::lookup::find(core::slice::from_raw_parts(ptr, len)) }
}
upcall_opt!(reovim_upcall_opt_lk_reovim_find_option, (name: *const u8) -> i32, crate::options::lookup::reovim_find_option);
upcall_opt_host!(reovim_upcall_opt_magic_isset, () -> bool, crate::options::reovim_magic_isset);
upcall_opt_host!(reovim_upcall_opt_or_c_buf_copy_options, (buffer: *mut c_void, flags: i32), crate::options::reovim_buf_copy_options);
#[unsafe(export_name = "reovim_upcall_opt_or_c_csh_like_shell")]
pub unsafe extern "C-unwind" fn reovim_upcall_opt_or_c_csh_like_shell() -> i32 {
    crate::options::option_retired::c_csh_like_shell()
}
upcall_opt_host!(reovim_upcall_opt_or_c_didset_window_options, (window: *mut c_void, valid_cursor: bool), crate::options::reovim_didset_window_options);
#[unsafe(export_name = "reovim_upcall_opt_or_c_fish_like_shell")]
pub unsafe extern "C-unwind" fn reovim_upcall_opt_or_c_fish_like_shell() -> bool {
    crate::options::option_retired::c_fish_like_shell()
}
#[unsafe(export_name = "reovim_upcall_opt_or_c_free_all_options")]
pub unsafe extern "C-unwind" fn reovim_upcall_opt_or_c_free_all_options() {
    {
        #[cfg(feature = "exitfree")]
        crate::options::option_retired::c_free_all_options()
    }
}
#[unsafe(export_name = "reovim_upcall_opt_or_c_get_equalprg")]
pub unsafe extern "C-unwind" fn reovim_upcall_opt_or_c_get_equalprg() -> *mut u8 {
    crate::options::reovim_get_equalprg()
}
upcall_opt_host!(reovim_upcall_opt_or_c_get_fileformat, (buffer: *const c_void) -> i32, crate::options::reovim_get_fileformat);
upcall_opt_host!(reovim_upcall_opt_or_c_get_findfunc, () -> *mut u8, crate::options::reovim_get_findfunc);
upcall_opt_host!(reovim_upcall_opt_or_c_get_flp_value, (buffer: *mut c_void) -> *mut u8, crate::options::reovim_get_flp_value);
#[unsafe(export_name = "reovim_upcall_opt_or_c_get_option")]
pub unsafe extern "C-unwind" fn reovim_upcall_opt_or_c_get_option(index: i32) -> *mut c_void {
    crate::options::option_retired::c_get_option(index)
}
#[unsafe(export_name = "reovim_upcall_opt_or_c_get_option_sctx")]
pub unsafe extern "C-unwind" fn reovim_upcall_opt_or_c_get_option_sctx(
    index: i32,
) -> *mut OptionContext {
    crate::options::option_retired::c_get_option_sctx(index)
}
#[unsafe(export_name = "reovim_upcall_opt_or_c_get_option_value")]
pub unsafe extern "C-unwind" fn reovim_upcall_opt_or_c_get_option_value(
    index: i32,
    flags: i32,
) -> OptionValue {
    crate::options::reovim_get_option_value(index, flags)
}
upcall_opt_host!(reovim_upcall_opt_or_c_get_scrolloff_value, (window: *mut c_void) -> i64, crate::options::reovim_get_scrolloff_value);
upcall_opt_host!(reovim_upcall_opt_or_c_get_showbreak_value, (window: *mut c_void) -> *mut u8, crate::options::reovim_get_showbreak_value);
upcall_opt!(reovim_upcall_opt_or_c_get_sidescrolloff_value, (window: *mut c_void) -> i64, crate::options::option_retired::c_get_sidescrolloff_value);
upcall_opt!(reovim_upcall_opt_or_c_get_ve_flags, (window: *mut c_void) -> u32, crate::options::option_retired::c_get_ve_flags);
#[unsafe(export_name = "reovim_upcall_opt_or_c_is_option_hidden")]
pub unsafe extern "C-unwind" fn reovim_upcall_opt_or_c_is_option_hidden(index: i32) -> bool {
    crate::options::option_retired::c_is_option_hidden(index)
}
upcall_opt!(reovim_upcall_opt_or_c_is_tty_option, (name: *const u8) -> bool, crate::options::option_retired::c_is_tty_option);
#[unsafe(export_name = "reovim_upcall_opt_or_c_option_has_type")]
pub unsafe extern "C-unwind" fn reovim_upcall_opt_or_c_option_has_type(
    index: i32,
    kind: i32,
) -> bool {
    crate::options::option_retired::c_option_has_type(index, kind)
}
upcall_opt_host!(reovim_upcall_opt_or_c_option_set_callback_func, (value: *mut u8, callback: *mut crate::value::Callback) -> i32, crate::options::reovim_option_set_callback_func);
upcall_opt_host!(reovim_upcall_opt_or_c_optval_free, (value: OptionValue), crate::options::reovim_optval_free);
#[unsafe(export_name = "reovim_upcall_opt_or_c_reset_modifiable")]
pub unsafe extern "C-unwind" fn reovim_upcall_opt_or_c_reset_modifiable() {
    crate::options::option_retired::c_reset_modifiable()
}
#[unsafe(export_name = "reovim_upcall_opt_or_c_set_fileformat")]
pub unsafe extern "C-unwind" fn reovim_upcall_opt_or_c_set_fileformat(style: i32, flags: i32) {
    crate::options::reovim_set_fileformat(style, flags)
}
upcall_opt!(reovim_upcall_opt_or_c_set_helplang_default, (language: *const u8), crate::options::option_retired::c_set_helplang_default);
#[unsafe(export_name = "reovim_upcall_opt_or_c_set_init_1")]
pub unsafe extern "C-unwind" fn reovim_upcall_opt_or_c_set_init_1(clean: bool) {
    crate::options::option_retired::c_set_init_1(clean)
}
#[unsafe(export_name = "reovim_upcall_opt_or_c_set_init_2")]
pub unsafe extern "C-unwind" fn reovim_upcall_opt_or_c_set_init_2(headless: bool) {
    crate::options::option_retired::c_set_init_2(headless)
}
#[unsafe(export_name = "reovim_upcall_opt_or_c_set_init_3")]
pub unsafe extern "C-unwind" fn reovim_upcall_opt_or_c_set_init_3() {
    crate::options::option_retired::c_set_init_3()
}
upcall_opt_host!(reovim_upcall_opt_or_c_set_option_direct, (index: i32, value: OptionValue, flags: i32, script_id: i32), crate::options::reovim_set_option_direct);
upcall_opt_host!(reovim_upcall_opt_or_c_set_option_value, (index: i32, value: OptionValue, flags: i32) -> *const u8, crate::options::reovim_set_option_value);
upcall_opt_host!(reovim_upcall_opt_or_c_set_option_value_give_err, (index: i32, value: OptionValue, flags: i32), crate::options::reovim_set_option_value_give_err);
#[unsafe(export_name = "reovim_upcall_opt_or_c_set_options_bin")]
pub unsafe extern "C-unwind" fn reovim_upcall_opt_or_c_set_options_bin(
    old: i32,
    new: i32,
    flags: i32,
) {
    crate::options::reovim_set_options_bin(old, new, flags)
}
upcall_opt_host!(reovim_upcall_opt_or_c_shortmess, (character: i32) -> bool, crate::options::reovim_shortmess);
upcall_opt_host!(reovim_upcall_opt_or_c_skip_to_option_part, (value: *const u8) -> *mut u8, crate::options::reovim_skip_to_option_part);
upcall_opt_host!(reovim_upcall_opt_or_c_was_set_insecurely, (window: *mut c_void, index: i32, flags: i32) -> i32, crate::options::reovim_was_set_insecurely);
#[unsafe(export_name = "reovim_upcall_opt_option_variable")]
pub unsafe extern "C-unwind" fn reovim_upcall_opt_option_variable(
    _h: *const c_void,
    index: i32,
    flags: i32,
) -> *mut c_void {
    unsafe {
        crate::options::option_variable(
            &crate::options::retired::REOVIM_OPTION_HOST.0,
            index,
            flags,
        )
    }
}
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_ExpandOldSetting, (count: *mut i32, atches: *mut *mut *mut u8) -> i32, crate::options::reovim_ExpandOldSetting);
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_ExpandSettingSubtract, (context: *mut c_void, regex: *mut c_void, count: *mut i32, atches: *mut *mut *mut u8) -> i32, crate::options::reovim_ExpandSettingSubtract);
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_ExpandStringSetting, (context: *mut c_void, regex: *mut c_void, count: *mut i32, atches: *mut *mut *mut u8) -> i32, crate::options::reovim_ExpandStringSetting);
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_buf_copy_options, (buffer: *mut c_void, flags: i32), crate::options::reovim_buf_copy_options);
#[unsafe(export_name = "reovim_upcall_opt_reovim_can_bs")]
pub unsafe extern "C-unwind" fn reovim_upcall_opt_reovim_can_bs(
    kind: i32,
    _host: *const c_void,
) -> bool {
    crate::options::reovim_can_bs(kind)
}
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_check_buf_options, (buffer: *mut c_void), crate::options::reovim_check_buf_options);
#[unsafe(export_name = "reovim_upcall_opt_reovim_check_chars_options")]
pub unsafe extern "C-unwind" fn reovim_upcall_opt_reovim_check_chars_options(
    _host: *const c_void,
) -> *const u8 {
    crate::options::reovim_check_chars_options()
}
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_check_stl_option, (value: *const u8) -> *const u8, crate::options::reovim_check_stl_option);
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_clear_string_option, (value: *mut *mut u8), crate::options::reovim_clear_string_option);
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_clear_winopt, (options: *mut c_void), crate::options::reovim_clear_winopt);
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_copy_option_part, (option: *mut *mut u8, buffer: *mut u8, capacity: usize, separators: *mut u8) -> usize, crate::options::reovim_copy_option_part);
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_copy_winopt, (from: *mut c_void, o: *mut c_void), crate::options::reovim_copy_winopt);
#[unsafe(export_name = "reovim_upcall_opt_reovim_default_fileformat")]
pub unsafe extern "C-unwind" fn reovim_upcall_opt_reovim_default_fileformat(
    _host: *const c_void,
) -> i32 {
    crate::options::reovim_default_fileformat()
}
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_did_set_cedit, (_arguments: *mut OptionSet) -> *const u8, crate::options::reovim_did_set_cedit);
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_do_set, (argument: *mut u8, flags: i32) -> i32, crate::options::reovim_do_set);
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_find_option_end, (argument: *const u8, index: *mut i32) -> *const u8, crate::options::reovim_find_option_end);
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_get_all_vimoptions, (arena: *mut c_void) -> crate::script::api_object::ApiDict, crate::options::reovim_get_all_vimoptions);
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_get_fileformat, (buffer: *const c_void) -> i32, crate::options::reovim_get_fileformat);
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_get_fileformat_force, (buffer: *const c_void, command: *const c_void) -> i32, crate::options::reovim_get_fileformat_force);
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_get_findfunc, () -> *mut u8, crate::options::reovim_get_findfunc);
#[unsafe(export_name = "reovim_upcall_opt_reovim_get_option_default")]
pub unsafe extern "C-unwind" fn reovim_upcall_opt_reovim_get_option_default(
    index: i32,
    flags: i32,
    _host: *const c_void,
) -> OptionValue {
    crate::options::reovim_get_option_default(index, flags)
}
#[unsafe(export_name = "reovim_upcall_opt_reovim_get_option_value")]
pub unsafe extern "C-unwind" fn reovim_upcall_opt_reovim_get_option_value(
    index: i32,
    flags: i32,
    _host: *const c_void,
) -> OptionValue {
    crate::options::reovim_get_option_value(index, flags)
}
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_get_option_value_for, (index: i32, flags: i32, scope: i32, from: *mut c_void, error: *mut crate::script::api_object::ApiError) -> OptionValue, crate::options::reovim_get_option_value_for);
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_get_scrolloff_value, (window: *mut c_void) -> i64, crate::options::reovim_get_scrolloff_value);
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_get_showbreak_value, (window: *mut c_void) -> *mut u8, crate::options::reovim_get_showbreak_value);
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_get_tty_option, (name: *const u8) -> OptionValue, crate::options::reovim_get_tty_option);
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_get_vimoption, (name: OptionString, flags: i32, buffer: *mut c_void, window: *mut c_void, arena: *mut c_void, error: *mut crate::script::api_object::ApiError) -> crate::script::api_object::ApiDict, crate::options::reovim_get_vimoption);
#[unsafe(export_name = "reovim_upcall_opt_reovim_get_winbuf_options")]
pub unsafe extern "C-unwind" fn reovim_upcall_opt_reovim_get_winbuf_options(
    buffer_options: i32,
    _host: *const c_void,
) -> *mut crate::value::Dict {
    crate::options::reovim_get_winbuf_options(buffer_options)
}
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_magic_isset, () -> bool, crate::options::reovim_magic_isset);
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_makefoldset, (stream: *mut c_void) -> i32, crate::options::reovim_makefoldset);
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_makeset, (stream: *mut c_void, flags: i32, local_only: i32) -> i32, crate::options::reovim_makeset);
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_object_as_optval, (value: crate::script::api_object::ApiObject, error: *mut bool) -> OptionValue, crate::options::reovim_object_as_optval);
#[unsafe(export_name = "reovim_upcall_opt_reovim_option_has_scope")]
pub unsafe extern "C-unwind" fn reovim_upcall_opt_reovim_option_has_scope(
    index: i32,
    scope: i32,
    _host: *const c_void,
) -> bool {
    crate::options::reovim_option_has_scope(index, scope)
}
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_option_set_callback_func, (value: *mut u8, callback: *mut crate::value::Callback) -> i32, crate::options::reovim_option_set_callback_func);
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_optval_as_object, (value: OptionValue) -> crate::script::api_object::ApiObject, crate::options::reovim_optval_as_object);
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_optval_free, (value: OptionValue), crate::options::reovim_optval_free);
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_parse_winhl_opt, (value: *const u8, window: *mut c_void) -> bool, crate::options::reovim_parse_winhl_opt);
#[unsafe(export_name = "reovim_upcall_opt_reovim_set_fileformat")]
pub unsafe extern "C-unwind" fn reovim_upcall_opt_reovim_set_fileformat(
    style: i32,
    flags: i32,
    _host: *const c_void,
) {
    crate::options::reovim_set_fileformat(style, flags)
}
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_set_option_direct, (index: i32, value: OptionValue, flags: i32, script_id: i32), crate::options::reovim_set_option_direct);
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_set_option_direct_for, (index: i32, value: OptionValue, flags: i32, script_id: i32, scope: i32, from: *mut c_void), crate::options::reovim_set_option_direct_for);
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_set_option_value, (index: i32, value: OptionValue, flags: i32) -> *const u8, crate::options::reovim_set_option_value);
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_set_option_value_for, (name: *const u8, index: i32, value: OptionValue, flags: i32, scope: i32, from: *mut c_void, error: *mut crate::script::api_object::ApiError), crate::options::reovim_set_option_value_for);
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_set_option_value_give_err, (index: i32, value: OptionValue, flags: i32), crate::options::reovim_set_option_value_give_err);
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_set_option_value_handle_tty, (name: *const u8, index: i32, value: OptionValue, flags: i32) -> *const u8, crate::options::reovim_set_option_value_handle_tty);
#[unsafe(export_name = "reovim_upcall_opt_reovim_set_options_bin")]
pub unsafe extern "C-unwind" fn reovim_upcall_opt_reovim_set_options_bin(
    old: i32,
    new: i32,
    flags: i32,
    _host: *const c_void,
) {
    crate::options::reovim_set_options_bin(old, new, flags)
}
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_set_tty_option, (name: *const u8, value: *mut u8) -> bool, crate::options::reovim_set_tty_option);
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_shortmess, (character: i32) -> bool, crate::options::reovim_shortmess);
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_skip_to_option_part, (value: *const u8) -> *mut u8, crate::options::reovim_skip_to_option_part);
#[unsafe(export_name = "reovim_upcall_opt_reovim_ui_refresh_options")]
pub unsafe extern "C-unwind" fn reovim_upcall_opt_reovim_ui_refresh_options(_host: *const c_void) {
    crate::options::reovim_ui_refresh_options()
}
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_valid_name, (value: *const u8, allowed: *const u8) -> bool, crate::options::reovim_valid_name);
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_was_set_insecurely, (window: *mut c_void, index: i32, flags: i32) -> i32, crate::options::reovim_was_set_insecurely);
upcall_opt!(reovim_upcall_opt_ret_aborting, () -> bool, crate::options::retired::aborting);
upcall_opt!(reovim_upcall_opt_ret_backslash_halve_save, (a0: *const u8) -> *mut u8, crate::options::retired::backslash_halve_save);
upcall_opt!(reovim_upcall_opt_ret_call_func_retlist, (a0: *const u8, a1: i32, a2: *mut crate::value::Value) -> *mut c_void, crate::options::retired::call_func_retlist);
upcall_opt!(reovim_upcall_opt_ret_call_func_retstr, (a0: *const u8, a1: i32, a2: *mut crate::value::Value) -> *mut c_void, crate::options::retired::call_func_retstr);
#[unsafe(export_name = "reovim_upcall_opt_ret_cmdline_clipboard_provider")]
pub unsafe extern "C-unwind" fn reovim_upcall_opt_ret_cmdline_clipboard_provider() -> bool {
    crate::options::retired::cmdline_clipboard_provider()
}
upcall_opt!(reovim_upcall_opt_ret_cmdline_color_error, (kind: i32, index: i32, start: i64, end: i64, previous: i64, length: i32, essage: *const u8), crate::options::retired::cmdline_color_error);
#[unsafe(export_name = "reovim_upcall_opt_ret_cmdline_error_beep")]
pub unsafe extern "C-unwind" fn reovim_upcall_opt_ret_cmdline_error_beep() {
    crate::options::retired::cmdline_error_beep()
}
upcall_opt!(reovim_upcall_opt_ret_cmdline_expression_parser_init, (state: *mut c_void, cookie: *mut c_void, colors: *mut c_void), crate::options::retired::cmdline_expression_parser_init);
#[unsafe(export_name = "reovim_upcall_opt_ret_cmdline_external_ui")]
pub unsafe extern "C-unwind" fn reovim_upcall_opt_ret_cmdline_external_ui() -> bool {
    crate::options::retired::cmdline_external_ui()
}
#[unsafe(export_name = "reovim_upcall_opt_ret_cmdline_ui_position")]
pub unsafe extern "C-unwind" fn reovim_upcall_opt_ret_cmdline_ui_position(
    position: i32,
    level: i32,
) {
    crate::options::retired::cmdline_ui_position(position, level)
}
#[unsafe(export_name = "reovim_upcall_opt_ret_completion_beep")]
pub unsafe extern "C-unwind" fn reovim_upcall_opt_ret_completion_beep() {
    crate::options::retired::completion_beep()
}
#[unsafe(export_name = "reovim_upcall_opt_ret_completion_external_wildmenu")]
pub unsafe extern "C-unwind" fn reovim_upcall_opt_ret_completion_external_wildmenu() -> bool {
    crate::options::retired::completion_external_wildmenu()
}
upcall_opt!(reovim_upcall_opt_ret_completion_lua_names, (kind: i32, line: *const u8, error: *mut ApiError) -> ApiObject, crate::options::retired::completion_lua_names);
upcall_opt!(reovim_upcall_opt_ret_completion_no_match, (pattern: *const u8), crate::options::retired::completion_no_match);
upcall_opt!(reovim_upcall_opt_ret_completion_type_error, (kind: *const u8), crate::options::retired::completion_type_error);
upcall_opt!(reovim_upcall_opt_ret_error_message, (essage: *const u8), crate::options::retired::error_message);
upcall_opt!(reovim_upcall_opt_ret_excmd_get_argt, (a0: i32) -> u32, crate::options::retired::excmd_get_argt);
upcall_opt!(reovim_upcall_opt_ret_excmd_get_cmdidx, (a0: *const u8, a1: usize) -> i32, crate::options::retired::excmd_get_cmdidx);
upcall_opt!(reovim_upcall_opt_ret_execute_cmd, (a0: *mut c_void, a1: *mut c_void, a2: bool) -> i32, crate::options::retired::execute_cmd);
upcall_opt!(reovim_upcall_opt_ret_expand_argopt, (a0: *mut u8, a1: *mut c_void, a2: *mut crate::value::abi_types::Match, a3: *mut *mut *mut u8, a4: *mut i32) -> i32, crate::options::retired::expand_argopt);
upcall_opt!(reovim_upcall_opt_ret_expand_env_save_opt, (a0: *mut u8, a1: bool) -> *mut u8, crate::options::retired::expand_env_save_opt);
upcall_opt!(reovim_upcall_opt_ret_expand_environment, (source: *const u8, out: *mut u8, capacity: usize, escape: bool, one: bool, start: *const u8), crate::options::retired::expand_environment);
upcall_opt!(reovim_upcall_opt_ret_expand_findfunc, (a0: *mut u8, a1: *mut *mut *mut u8, a2: *mut i32) -> i32, crate::options::retired::expand_findfunc);
upcall_opt!(reovim_upcall_opt_ret_expand_tags, (a0: bool, a1: *mut u8, a2: *mut i32, a3: *mut *mut *mut u8) -> i32, crate::options::retired::expand_tags);
upcall_opt!(reovim_upcall_opt_ret_expand_wildcards, (a0: i32, a1: *mut *mut u8, a2: *mut i32, a3: *mut *mut *mut u8, a4: i32) -> i32, crate::options::retired::expand_wildcards);
upcall_opt!(reovim_upcall_opt_ret_expand_wildcards_eval, (a0: *mut *mut u8, a1: *mut i32, a2: *mut *mut *mut u8, a3: i32) -> i32, crate::options::retired::expand_wildcards_eval);
upcall_opt!(reovim_upcall_opt_ret_find_help_tags, (a0: *const u8, a1: *mut i32, a2: *mut *mut *mut u8, a3: bool) -> i32, crate::options::retired::find_help_tags);
upcall_opt!(reovim_upcall_opt_ret_get_echo_hl_id, () -> i32, crate::options::retired::get_echo_hl_id);
upcall_opt!(reovim_upcall_opt_ret_get_fileformat_name, (context: *mut c_void, index: i32) -> *mut u8, crate::options::retired::get_fileformat_name);
upcall_opt!(reovim_upcall_opt_ret_init_window_config, (config: *mut c_void), crate::options::retired::init_window_config);
upcall_opt!(reovim_upcall_opt_ret_last_search_pattern, () -> *mut u8, crate::options::retired::last_search_pattern);
upcall_opt!(reovim_upcall_opt_ret_last_search_pattern_len, () -> usize, crate::options::retired::last_search_pattern_len);
upcall_opt!(reovim_upcall_opt_ret_last_set_msg, (a0: OptionContext), crate::options::retired::last_set_msg);
upcall_opt!(reovim_upcall_opt_ret_match_user, (a0: *mut u8) -> i32, crate::options::retired::match_user);
upcall_opt!(reovim_upcall_opt_ret_ptr2cells, (a0: *const u8) -> i32, crate::options::retired::ptr2cells);
upcall_opt!(reovim_upcall_opt_ret_pum_display, (a0: *mut PopupItem, a1: i32, a2: i32, a3: bool, a4: i32), crate::options::retired::pum_display);
upcall_opt!(reovim_upcall_opt_ret_rem_backslash, (a0: *const u8) -> bool, crate::options::retired::rem_backslash);
#[unsafe(export_name = "reovim_upcall_opt_ret_sb_text_start_cmdline")]
pub unsafe extern "C-unwind" fn reovim_upcall_opt_ret_sb_text_start_cmdline() {
    crate::options::retired::sb_text_start_cmdline()
}
upcall_opt!(reovim_upcall_opt_ret_set_context_for_expression, (a0: *mut c_void, a1: *const u8, a2: i32), crate::options::retired::set_context_for_expression);
upcall_opt!(reovim_upcall_opt_ret_set_context_in_autocmd, (a0: *mut c_void, a1: *mut u8, a2: bool) -> *mut u8, crate::options::retired::set_context_in_autocmd);
upcall_opt!(reovim_upcall_opt_ret_skip_cmd_arg, (a0: *mut u8, a1: bool) -> *mut u8, crate::options::retired::skip_cmd_arg);
upcall_opt!(reovim_upcall_opt_ret_transchar, (a0: i32) -> *mut u8, crate::options::retired::transchar);
upcall_opt!(reovim_upcall_opt_ret_translate, (ext: *const u8) -> *const u8, crate::options::retired::translate);
upcall_opt!(reovim_upcall_opt_ret_u_undo_and_forget, (a0: i32, a1: bool) -> bool, crate::options::retired::u_undo_and_forget);
upcall_opt!(reovim_upcall_opt_ret_undo_cmdmod, (a0: *mut c_void), crate::options::retired::undo_cmdmod);
upcall_opt!(reovim_upcall_opt_ret_vim_isprintc, (a0: i32) -> bool, crate::options::retired::vim_isprintc);
upcall_opt!(reovim_upcall_opt_ret_vim_iswordc, (a0: i32) -> bool, crate::options::retired::vim_iswordc);
upcall_opt!(reovim_upcall_opt_ret_vim_strsize, (a0: *const u8) -> i32, crate::options::retired::vim_strsize);
upcall_opt!(reovim_upcall_opt_ret_viml_parser_destroy, (a0: *mut c_void), crate::options::retired::viml_parser_destroy);
upcall_opt!(reovim_upcall_opt_ret_viml_pexpr_free_ast, (a0: crate::value::abi_types::CommandExprAst), crate::options::retired::viml_pexpr_free_ast);
upcall_opt!(reovim_upcall_opt_ret_viml_pexpr_parse, (a0: *mut c_void, a1: i32) -> crate::value::abi_types::CommandExprAst, crate::options::retired::viml_pexpr_parse);
upcall_opt!(reovim_upcall_opt_ret_xmalloc, (a0: usize) -> *mut u8, crate::options::retired::xmalloc);
upcall_opt_host!(reovim_upcall_opt_set_option_value, (index: i32, value: OptionValue, flags: i32) -> *const u8, crate::options::reovim_set_option_value);
upcall_opt!(reovim_upcall_opt_st_free_string_option, (value: *mut u8), crate::options::strings::reovim_free_string_option);
upcall_opt!(reovim_upcall_opt_st_reovim_free_string_option, (value: *mut u8), crate::options::strings::reovim_free_string_option);
upcall_opt_host!(reovim_upcall_opt_vimrc_found, (filename: *mut u8, environment: *mut u8), crate::options::reovim_vimrc_found);
#[unsafe(export_name = "reovim_upcall_opt_p_vfile_ptr")]
pub unsafe extern "C-unwind" fn reovim_upcall_opt_p_vfile_ptr() -> *mut *mut u8 {
    crate::options::option_retired::p_vfile.get()
}
