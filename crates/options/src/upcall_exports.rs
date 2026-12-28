//! Link-time downcall shims for `reovim-state::options_facade`.
#![allow(
    clippy::missing_safety_doc,
    clippy::too_many_arguments,
    non_snake_case,
    unused_imports
)]
use core::ffi::c_void;
use reovim_base::option_table::VimOption;
use reovim_base::options_consts::*;
use reovim_state::script::api_object::{ApiArray, ApiData, ApiError, ApiObject, ApiString};
use reovim_state::value::abi_types::{CommandContextRule, CommandExprAst};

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
        pub unsafe extern "C-unwind" fn $name($($arg: $typ),*) $(-> $ret)? {
            // SAFETY: Link-time downcall ABI caller satisfies target preconditions.
            unsafe { $target($($arg,)* ) }
        }
    };
    ($name:ident, ($($arg:ident : $typ:ty),* $(,)?) $(-> $ret:ty)?, $target:path) => {
        #[unsafe(export_name = stringify!($name))]
        pub unsafe extern "C-unwind" fn $name($($arg: $typ),*) $(-> $ret)? {
            // SAFETY: Link-time downcall ABI caller satisfies target preconditions.
            unsafe { $target($($arg,)* ) }
        }
    };
}

#[unsafe(export_name = "reovim_upcall_opt_dump_set_option_copy_stats")]
pub extern "C-unwind" fn reovim_upcall_opt_dump_set_option_copy_stats() {
    crate::options::dump_set_option_copy_stats()
}
upcall_opt_host!(reovim_upcall_opt_free_option, (value: *mut u8), crate::options::free_option);
#[unsafe(no_mangle)]
pub extern "C-unwind" fn reovim_upcall_opt_lc_reovim_check_blending(
    window: &mut reovim_state::typed_refs::LiveWindowMut<'_>,
) {
    crate::options::lifecycle::check_blending(window)
}
upcall_opt!(reovim_upcall_opt_lc_reovim_get_bkc_flags, (buffer: *mut c_void) -> u32, crate::options::lifecycle::reovim_get_bkc_flags);
upcall_opt!(reovim_upcall_opt_lc_reovim_get_ve_flags, (window: *mut c_void) -> u32, crate::options::lifecycle::reovim_get_ve_flags);
#[unsafe(export_name = "reovim_upcall_opt_lc_reovim_option_was_set")]
pub extern "C-unwind" fn reovim_upcall_opt_lc_reovim_option_was_set(index: i32) -> bool {
    crate::options::lifecycle::reovim_option_was_set(index)
}
#[unsafe(export_name = "reovim_upcall_opt_lc_reovim_reset_option_was_set")]
pub extern "C-unwind" fn reovim_upcall_opt_lc_reovim_reset_option_was_set(index: i32) {
    crate::options::lifecycle::reovim_reset_option_was_set(index)
}
upcall_opt!(reovim_upcall_opt_lc_reovim_set_iminsert_global, (buffer: *mut c_void), crate::options::lifecycle::reovim_set_iminsert_global);
#[unsafe(export_name = "reovim_upcall_opt_lc_set_init_tablocal")]
pub extern "C-unwind" fn reovim_upcall_opt_lc_set_init_tablocal() {
    crate::options::lifecycle::reovim_set_init_tablocal()
}
#[unsafe(export_name = "reovim_upcall_opt_or_c_csh_like_shell")]
pub extern "C-unwind" fn reovim_upcall_opt_or_c_csh_like_shell() -> i32 {
    crate::options::option_retired::c_csh_like_shell()
}
#[unsafe(no_mangle)]
pub extern "C-unwind" fn reovim_upcall_opt_didset_window_options(
    window: &mut reovim_state::typed_refs::LiveWindowMut<'_>,
    valid_cursor: bool,
) {
    crate::options::didset_window_options(window, valid_cursor);
}
#[unsafe(export_name = "reovim_upcall_opt_or_c_fish_like_shell")]
pub extern "C-unwind" fn reovim_upcall_opt_or_c_fish_like_shell() -> bool {
    crate::options::option_retired::c_fish_like_shell()
}
#[unsafe(export_name = "reovim_upcall_opt_or_c_get_option")]
pub extern "C-unwind" fn reovim_upcall_opt_or_c_get_option(index: i32) -> &'static VimOption {
    crate::options::option_retired::c_get_option(index)
}
#[unsafe(export_name = "reovim_upcall_opt_or_c_is_option_hidden")]
pub extern "C-unwind" fn reovim_upcall_opt_or_c_is_option_hidden(index: i32) -> bool {
    crate::options::option_retired::c_is_option_hidden(index)
}
upcall_opt!(reovim_upcall_opt_or_c_is_tty_option, (name: *const u8) -> bool, crate::options::option_retired::c_is_tty_option);
#[unsafe(export_name = "reovim_upcall_opt_or_c_option_has_type")]
pub extern "C-unwind" fn reovim_upcall_opt_or_c_option_has_type(index: i32, kind: i32) -> bool {
    crate::options::option_retired::c_option_has_type(index, kind)
}
#[unsafe(export_name = "reovim_upcall_opt_or_c_reset_modifiable")]
pub extern "C-unwind" fn reovim_upcall_opt_or_c_reset_modifiable() {
    crate::options::option_retired::c_reset_modifiable()
}
#[unsafe(no_mangle)]
pub extern "C-unwind" fn reovim_upcall_opt_or_c_set_helplang_default(
    language: Option<reovim_base::cstr_arg::CStrArg<'_>>,
) {
    let language = language.map(reovim_base::cstr_arg::CStrArg::text);
    crate::options::option_retired::c_set_helplang_default(language);
}
#[unsafe(export_name = "reovim_upcall_opt_or_c_set_init_1")]
pub extern "C-unwind" fn reovim_upcall_opt_or_c_set_init_1(clean: bool) {
    crate::options::option_retired::c_set_init_1(clean)
}
#[unsafe(export_name = "reovim_upcall_opt_or_c_set_init_2")]
pub extern "C-unwind" fn reovim_upcall_opt_or_c_set_init_2(headless: bool) {
    crate::options::option_retired::c_set_init_2(headless)
}
#[unsafe(export_name = "reovim_upcall_opt_or_c_set_init_3")]
pub extern "C-unwind" fn reovim_upcall_opt_or_c_set_init_3() {
    crate::options::option_retired::c_set_init_3()
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_opt_set_value(
    index: i32,
    value: GivenValue<'_>,
    flags: i32,
) -> Option<std::ffi::CString> {
    crate::options::set_value(index, value, flags)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_opt_set_value_or_report(index: i32, value: GivenValue<'_>, flags: i32) {
    crate::options::set_value_or_report(index, value, flags);
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_opt_set_direct(index: i32, value: GivenValue<'_>, flags: i32, script_id: i32) {
    crate::options::set_direct(index, value, flags, script_id);
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_opt_set_direct_in_buffer(
    buffer: reovim_base::typed_refs::LiveBuffer<'_>,
    index: i32,
    value: GivenValue<'_>,
    flags: i32,
    script_id: i32,
) {
    crate::options::set_direct_in_buffer(buffer, index, value, flags, script_id);
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_opt_set_direct_in_window(
    window: reovim_base::typed_refs::LiveWindow<'_>,
    index: i32,
    value: GivenValue<'_>,
    flags: i32,
    script_id: i32,
) {
    crate::options::set_direct_in_window(window, index, value, flags, script_id);
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_opt_set_direct_to_default(index: i32, flags: i32, script_id: i32) {
    crate::options::set_direct_to_default(index, flags, script_id);
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_opt_or_c_was_set_insecurely(
    window: Option<reovim_base::typed_refs::LiveWindow<'_>>,
    index: i32,
    flags: i32,
) -> bool {
    crate::options::was_set_insecurely(window, index, flags)
}
/// `buf_copy_options()`: gives `buffer` the values that the global options have for new buffers.
#[unsafe(no_mangle)]
pub fn reovim_upcall_opt_reovim_buf_copy_options(
    buffer: &mut reovim_base::typed_refs::LiveBufferMut<'_>,
    flags: i32,
) {
    crate::options::reovim_buf_copy_options(buffer, flags);
}
#[unsafe(export_name = "reovim_upcall_opt_reovim_can_bs")]
pub extern "C-unwind" fn reovim_upcall_opt_reovim_can_bs(kind: i32) -> bool {
    crate::options::reovim_can_bs(kind)
}
/// Gives the text options of `buffer` that have no value yet the empty one.
#[unsafe(no_mangle)]
pub extern "C-unwind" fn reovim_upcall_opt_reovim_check_buf_options(
    buffer: &mut reovim_base::typed_refs::LiveBufferMut<'_>,
) {
    crate::options::fill_buffer_texts(buffer);
}
#[unsafe(export_name = "reovim_upcall_opt_reovim_check_chars_options")]
pub extern "C-unwind" fn reovim_upcall_opt_reovim_check_chars_options() -> *const u8 {
    crate::options::reovim_check_chars_options()
}
#[unsafe(export_name = "reovim_upcall_opt_check_stl_option")]
pub extern "C-unwind" fn reovim_upcall_opt_check_stl_option(
    format: SharedSlice<'_, u8>,
    error: ErrorRoom<'_>,
) -> *const u8 {
    crate::options::check_stl_option(format.get(), error)
}
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_clear_string_option, (value: *mut *mut u8), crate::options::reovim_clear_string_option);
#[unsafe(export_name = "reovim_upcall_opt_reovim_default_fileformat")]
pub extern "C-unwind" fn reovim_upcall_opt_reovim_default_fileformat() -> i32 {
    crate::options::reovim_default_fileformat()
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_opt_do_set(argument: &core::ffi::CStr, flags: i32) -> bool {
    crate::options::do_set(argument, flags)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_opt_find_option_end(text: &[u8]) -> Option<(usize, i32)> {
    crate::options::find_option_end(text)
}
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_get_all_vimoptions, (arena: Option<&mut crate::allocation::Arena>) -> crate::script::api_object::ApiDict, crate::options::reovim_get_all_vimoptions);
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_get_fileformat, (buffer: *const c_void) -> i32, crate::options::reovim_get_fileformat);
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_get_fileformat_force, (buffer: *const c_void, command: *const c_void) -> i32, crate::options::reovim_get_fileformat_force);
#[unsafe(export_name = "reovim_upcall_opt_reovim_get_option_default")]
pub extern "C-unwind" fn reovim_upcall_opt_reovim_get_option_default(
    index: i32,
    flags: i32,
) -> OptionValue {
    crate::options::reovim_get_option_default(index, flags)
}
#[unsafe(export_name = "reovim_upcall_opt_reovim_get_option_value")]
pub extern "C-unwind" fn reovim_upcall_opt_reovim_get_option_value(
    index: i32,
    flags: i32,
) -> OptionValue {
    crate::options::reovim_get_option_value(index, flags)
}
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_get_option_value_for, (index: i32, flags: i32, scope: i32, from: *mut c_void, error: *mut crate::script::api_object::ApiError) -> OptionValue, crate::options::reovim_get_option_value_for);

upcall_opt_host!(drop_host reovim_upcall_opt_reovim_get_tty_option, (name: *const u8) -> OptionValue, crate::options::reovim_get_tty_option);
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_get_vimoption, (name: OptionString, flags: i32, buffer: *mut c_void, window: *mut c_void, arena: Option<&mut crate::allocation::Arena>, error: *mut crate::script::api_object::ApiError) -> crate::script::api_object::ApiDict, crate::options::reovim_get_vimoption);
#[unsafe(export_name = "reovim_upcall_opt_reovim_get_winbuf_options")]
pub extern "C-unwind" fn reovim_upcall_opt_reovim_get_winbuf_options(
    buffer_options: i32,
) -> *mut crate::value::Dict {
    crate::options::reovim_get_winbuf_options(buffer_options)
}
#[unsafe(export_name = "reovim_upcall_opt_reovim_magic_isset")]
pub extern "C-unwind" fn reovim_upcall_opt_reovim_magic_isset() -> bool {
    crate::options::reovim_magic_isset()
}
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_makefoldset, (stream: *mut c_void) -> i32, crate::options::reovim_makefoldset);
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_makeset, (stream: *mut c_void, flags: i32, local_only: i32) -> i32, crate::options::reovim_makeset);
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_object_as_optval, (value: crate::script::api_object::ApiObject, error: *mut bool) -> OptionValue, crate::options::reovim_object_as_optval);
#[unsafe(export_name = "reovim_upcall_opt_reovim_option_has_scope")]
pub extern "C-unwind" fn reovim_upcall_opt_reovim_option_has_scope(index: i32, scope: i32) -> bool {
    crate::options::reovim_option_has_scope(index, scope)
}
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_optval_as_object, (value: OptionValue) -> crate::script::api_object::ApiObject, crate::options::reovim_optval_as_object);
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_optval_free, (value: OptionValue), crate::options::reovim_optval_free);
#[unsafe(no_mangle)]
pub extern "C-unwind" fn reovim_upcall_opt_read_winhighlight(
    window: &mut reovim_state::typed_refs::LiveWindowMut<'_>,
) {
    crate::options::parse_winhighlight(None, Some(window));
}
#[unsafe(export_name = "reovim_upcall_opt_reovim_set_fileformat")]
pub extern "C-unwind" fn reovim_upcall_opt_reovim_set_fileformat(style: i32, flags: i32) {
    crate::options::reovim_set_fileformat(style, flags)
}
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_set_option_value_for, (name: *const u8, index: i32, value: OptionValue, flags: i32, scope: i32, from: *mut c_void, error: *mut crate::script::api_object::ApiError), crate::options::reovim_set_option_value_for);
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_set_option_value_handle_tty, (name: *const u8, index: i32, value: OptionValue, flags: i32) -> *const u8, crate::options::reovim_set_option_value_handle_tty);
#[unsafe(export_name = "reovim_upcall_opt_reovim_set_options_bin")]
pub extern "C-unwind" fn reovim_upcall_opt_reovim_set_options_bin(old: i32, new: i32, flags: i32) {
    crate::options::reovim_set_options_bin(old, new, flags)
}
upcall_opt_host!(drop_host reovim_upcall_opt_reovim_set_tty_option, (name: *const u8, value: *mut u8) -> bool, crate::options::reovim_set_tty_option);

#[unsafe(export_name = "reovim_upcall_opt_reovim_ui_refresh_options")]
pub extern "C-unwind" fn reovim_upcall_opt_reovim_ui_refresh_options() {
    crate::options::reovim_ui_refresh_options()
}
#[unsafe(export_name = "reovim_upcall_opt_was_set_insecurely")]
pub fn reovim_upcall_opt_was_set_insecurely(
    window: Option<reovim_base::typed_refs::LiveWindow<'_>>,
    index: i32,
    flags: i32,
) -> bool {
    crate::options::was_set_insecurely(window, index, flags)
}
#[unsafe(export_name = "reovim_upcall_opt_ret_get_fileformat_name")]
pub fn reovim_upcall_opt_ret_get_fileformat_name(
    context: &reovim_base::expand::Expand,
    index: i32,
) -> *mut u8 {
    crate::options::retired::get_fileformat_name(context, index)
}
upcall_opt!(reovim_upcall_opt_st_reovim_free_string_option, (value: *mut u8), crate::options::strings::reovim_free_string_option);
