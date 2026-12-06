//! Thin facade for `crate::options::*` forwarding to sibling crate `reovim-options`.
#![allow(
    clippy::missing_safety_doc,
    clippy::too_many_arguments,
    non_snake_case,
    non_upper_case_globals,
    dead_code,
    unused_imports
)]
use crate::script::api_object::{ApiArray, ApiData, ApiError, ApiObject, ApiString};
use crate::value::abi_types::{CommandContextRule, CommandExprAst, PopupItem, SyncWrap};
use core::ffi::{CStr, c_void};
pub use reovim_base::options_consts::*;

#[allow(dead_code)]
pub mod ids {
    include!(concat!(env!("OUT_DIR"), "/option_ids.rs"));
}

#[repr(C)]
pub struct OptionHost(pub u8);

impl OptionHost {
    #[inline(always)]
    pub fn windows(&self) -> *const crate::value::window::WindowHost {
        (&raw const crate::value::window::eval_retired::REOVIM_WINDOW_HOST).cast()
    }
    #[inline(always)]
    pub fn fileformats(&self) -> *mut *mut u8 {
        (&raw mut crate::startup::globals_retired::p_ffs).cast()
    }
    #[inline(always)]
    pub fn mbyte(&self) -> *const crate::value::mbyte::MbyteHost {
        (&raw const crate::value::mbyte::retired::reovim_mbyte_host).cast()
    }
    #[inline(always)]
    pub fn unicode_property(&self) -> crate::unicode::Property {
        crate::value::mbyte::retired::reovim_unicode_property
    }
    #[inline(always)]
    pub fn file_ignore_case(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::p_fic).cast()
    }
    #[inline(always)]
    pub unsafe fn completion_free_regex(&self, prog: *mut crate::value::abi_types::Prog) {
        unsafe { crate::upcalls_l3::reovim_upcall_l3_regex_free_program(prog) }
    }
    #[inline(always)]
    pub fn empty(&self) -> *mut u8 {
        (&raw mut crate::startup::globals_retired::empty_string_option).cast()
    }
    #[inline(always)]
    pub fn terminal_bidi(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::p_tbidi).cast()
    }
    #[inline(always)]
    pub fn arabic_shape(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::p_arshape).cast()
    }
    #[inline(always)]
    pub fn state(&self) -> *const i32 {
        (&raw mut crate::startup::globals_retired::State)
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub fn cmdline_offsets(&self) -> *const usize {
        static CMDLINE_OFFSETS: [usize; 25] = [
            0, 8, 12, 16, 20, 24, 28, 32, 40, 44, 48, 56, 64, 72, 76, 80, 88, 104, 144, 152, 160,
            161, 164, 168, 176,
        ];
        CMDLINE_OFFSETS.as_ptr()
    }
    #[inline(always)]
    pub unsafe fn cmdline_arena_free(&self, memory: *mut c_void) {
        unsafe {
            crate::allocation::reovim_arena_mem_free(
                memory.cast(),
                &raw const crate::foundations::memory_retired::reovim_allocation_host,
            )
        }
    }
    #[inline(always)]
    pub unsafe fn cmdline_arena_finish(
        &self,
        arena: *mut crate::script::api_object::UiArena,
    ) -> *mut c_void {
        unsafe {
            crate::allocation::reovim_arena_finish(
                arena.cast(),
                &raw const crate::foundations::memory_retired::reovim_allocation_host,
            )
            .cast()
        }
    }
    #[inline(always)]
    pub unsafe fn cmdline_arena_alloc(
        &self,
        arena: *mut crate::script::api_object::UiArena,
        size: usize,
        align: bool,
    ) -> *mut u8 {
        unsafe {
            crate::allocation::reovim_arena_alloc(
                arena.cast(),
                size,
                align,
                &raw const crate::foundations::memory_retired::reovim_allocation_host,
            )
            .cast()
        }
    }
    #[inline(always)]
    pub unsafe fn arena_dict(
        &self,
        arena: *mut c_void,
        size: usize,
    ) -> crate::script::api_object::ApiDict {
        unsafe {
            crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_option_arena_dict(
                arena.cast(),
                size,
            )
        }
    }
    #[inline(always)]
    pub fn keymodel_start(&self) -> *mut bool {
        (&raw mut crate::startup::globals_retired::km_startsel).cast()
    }
    #[inline(always)]
    pub fn global_scrolloff(&self) -> *const i64 {
        (&raw mut crate::startup::globals_retired::p_so)
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub unsafe fn fuzzy_string_match(&self, text: *mut u8, pattern: *const u8) -> i32 {
        unsafe { crate::upcalls_l3::reovim_upcall_l3_fuzzy_match_str(text, pattern) }
    }
    #[inline(always)]
    pub unsafe fn fuzzy_string_convert(
        &self,
        fuzzy: *mut crate::value::abi_types::FuzzyString,
        matches: *mut *mut *mut u8,
        count: i32,
        functions: bool,
    ) {
        unsafe {
            crate::upcalls_l3::reovim_upcall_l3_fuzzymatches_to_strmatches(
                fuzzy.cast(),
                matches,
                count,
                functions,
            )
        }
    }
    #[inline(always)]
    pub fn completion_error_off(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::emsg_off).cast()
    }
    #[inline(always)]
    pub fn cmdline_no_abbreviation(&self) -> *const bool {
        (&raw mut crate::startup::globals_retired::no_abbr)
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub fn cmdline_allow_reverse(&self) -> *const i32 {
        (&raw mut crate::startup::globals_retired::p_ari)
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub unsafe fn buffer_is_changed(&self) -> bool {
        unsafe { crate::upcalls_l2_storage::reovim_upcall_l2s_undo_current_changed() }
    }
    #[inline(always)]
    pub fn window_border(&self) -> *mut *mut u8 {
        (&raw mut crate::startup::globals_retired::p_winborder).cast()
    }
    #[inline(always)]
    pub fn breakat_flags(&self) -> *mut u8 {
        (&raw mut crate::startup::globals_retired::breakat_flags).cast()
    }
    #[inline(always)]
    pub fn popup_border(&self) -> *mut *mut u8 {
        (&raw mut crate::startup::globals_retired::p_pumborder).cast()
    }
    #[inline(always)]
    pub unsafe fn cmdline_arena_array(
        &self,
        arena: *mut crate::script::api_object::UiArena,
        size: usize,
    ) -> ApiArray {
        unsafe {
            crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_direct_arena_array(
                arena.cast(),
                size,
            )
        }
    }
    #[inline(always)]
    pub unsafe fn clear_error(&self, err: *mut ApiError) {
        unsafe { crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_api_clear_error_native(err) }
    }
    #[inline(always)]
    pub unsafe fn option_api_error(&self, err: *mut ApiError, text: *const u8) {
        unsafe {
            crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_option_api_error(
                err, text,
            )
        }
    }
}

pub unsafe fn field<T>(object: *mut c_void, offset: usize) -> *mut T {
    unsafe { object.cast::<u8>().add(offset).cast() }
}
pub unsafe fn load<T: Copy>(object: *mut c_void, offset: usize) -> T {
    unsafe { field::<T>(object, offset).read() }
}
pub unsafe fn bytes<'a>(value: *const u8) -> &'a [u8] {
    unsafe { CStr::from_ptr(value.cast()).to_bytes() }
}

use crate::upcalls_options as up;

pub unsafe extern "C-unwind" fn copy_option_part(
    option: *mut *mut u8,
    buffer: *mut u8,
    capacity: usize,
    separators: *mut u8,
) -> usize {
    unsafe { up::reovim_upcall_opt_copy_option_part(option, buffer, capacity, separators) }
}
pub fn dump_set_option_copy_stats() {
    // SAFETY: no-argument downcall into reovim-options; only reads its own copy counters.
    unsafe { up::reovim_upcall_opt_dump_set_option_copy_stats() }
}
pub unsafe extern "C-unwind" fn free_option(h: &OptionHost, value: *mut u8) {
    unsafe { up::reovim_upcall_opt_free_option((h as *const OptionHost).cast(), value) }
}
pub unsafe extern "C-unwind" fn magic_isset() -> bool {
    unsafe { up::reovim_upcall_opt_magic_isset() }
}
pub unsafe extern "C-unwind" fn option_variable(
    h: &OptionHost,
    index: i32,
    flags: i32,
) -> *mut c_void {
    unsafe { up::reovim_upcall_opt_option_variable((h as *const OptionHost).cast(), index, flags) }
}
pub unsafe extern "C-unwind" fn reovim_ExpandOldSetting(
    count: *mut i32,
    atches: *mut *mut *mut u8,
    host: *const OptionHost,
) -> i32 {
    unsafe { up::reovim_upcall_opt_reovim_ExpandOldSetting(count, atches, host.cast()) }
}
pub unsafe extern "C-unwind" fn reovim_ExpandSettingSubtract(
    context: *mut c_void,
    regex: *mut c_void,
    count: *mut i32,
    atches: *mut *mut *mut u8,
    host: *const OptionHost,
) -> i32 {
    unsafe {
        up::reovim_upcall_opt_reovim_ExpandSettingSubtract(
            context,
            regex,
            count,
            atches,
            host.cast(),
        )
    }
}
pub unsafe extern "C-unwind" fn reovim_ExpandStringSetting(
    context: *mut c_void,
    regex: *mut c_void,
    count: *mut i32,
    atches: *mut *mut *mut u8,
    host: *const OptionHost,
) -> i32 {
    unsafe {
        up::reovim_upcall_opt_reovim_ExpandStringSetting(context, regex, count, atches, host.cast())
    }
}
pub unsafe extern "C-unwind" fn reovim_buf_copy_options(
    buffer: *mut c_void,
    flags: i32,
    host: *const OptionHost,
) {
    unsafe { up::reovim_upcall_opt_reovim_buf_copy_options(buffer, flags, host.cast()) }
}
pub unsafe extern "C-unwind" fn reovim_can_bs(kind: i32, host: *const OptionHost) -> bool {
    unsafe { up::reovim_upcall_opt_reovim_can_bs(kind, host.cast()) }
}
pub unsafe extern "C-unwind" fn reovim_check_buf_options(
    buffer: *mut c_void,
    host: *const OptionHost,
) {
    unsafe { up::reovim_upcall_opt_reovim_check_buf_options(buffer, host.cast()) }
}
pub unsafe extern "C-unwind" fn reovim_check_chars_options(host: *const OptionHost) -> *const u8 {
    unsafe { up::reovim_upcall_opt_reovim_check_chars_options(host.cast()) }
}
pub unsafe extern "C-unwind" fn reovim_check_stl_option(
    value: *const u8,
    host: *const OptionHost,
) -> *const u8 {
    unsafe { up::reovim_upcall_opt_reovim_check_stl_option(value, host.cast()) }
}
pub unsafe extern "C-unwind" fn reovim_clear_string_option(
    value: *mut *mut u8,
    host: *const OptionHost,
) {
    unsafe { up::reovim_upcall_opt_reovim_clear_string_option(value, host.cast()) }
}
pub unsafe extern "C-unwind" fn reovim_clear_winopt(options: *mut c_void, host: *const OptionHost) {
    unsafe { up::reovim_upcall_opt_reovim_clear_winopt(options, host.cast()) }
}
pub unsafe extern "C-unwind" fn reovim_copy_option_part(
    option: *mut *mut u8,
    buffer: *mut u8,
    capacity: usize,
    separators: *mut u8,
    host: *const OptionHost,
) -> usize {
    unsafe {
        up::reovim_upcall_opt_reovim_copy_option_part(
            option,
            buffer,
            capacity,
            separators,
            host.cast(),
        )
    }
}
pub unsafe extern "C-unwind" fn reovim_copy_winopt(
    from: *mut c_void,
    o: *mut c_void,
    host: *const OptionHost,
) {
    unsafe { up::reovim_upcall_opt_reovim_copy_winopt(from, o, host.cast()) }
}
pub unsafe extern "C-unwind" fn reovim_default_fileformat(host: *const OptionHost) -> i32 {
    unsafe { up::reovim_upcall_opt_reovim_default_fileformat(host.cast()) }
}
pub unsafe extern "C-unwind" fn reovim_did_set_cedit(
    _arguments: *mut OptionSet,
    host: *const OptionHost,
) -> *const u8 {
    unsafe { up::reovim_upcall_opt_reovim_did_set_cedit(_arguments, host.cast()) }
}
pub unsafe extern "C-unwind" fn reovim_do_set(
    argument: *mut u8,
    flags: i32,
    host: *const OptionHost,
) -> i32 {
    unsafe { up::reovim_upcall_opt_reovim_do_set(argument, flags, host.cast()) }
}
pub unsafe extern "C-unwind" fn reovim_find_option_end(
    argument: *const u8,
    index: *mut i32,
    host: *const OptionHost,
) -> *const u8 {
    unsafe { up::reovim_upcall_opt_reovim_find_option_end(argument, index, host.cast()) }
}
pub unsafe extern "C-unwind" fn reovim_get_all_vimoptions(
    arena: *mut c_void,
    host: *const OptionHost,
) -> crate::script::api_object::ApiDict {
    unsafe { up::reovim_upcall_opt_reovim_get_all_vimoptions(arena, host.cast()) }
}
pub unsafe extern "C-unwind" fn reovim_get_fileformat(
    buffer: *const c_void,
    host: *const OptionHost,
) -> i32 {
    unsafe { up::reovim_upcall_opt_reovim_get_fileformat(buffer, host.cast()) }
}
pub unsafe extern "C-unwind" fn reovim_get_fileformat_force(
    buffer: *const c_void,
    command: *const c_void,
    host: *const OptionHost,
) -> i32 {
    unsafe { up::reovim_upcall_opt_reovim_get_fileformat_force(buffer, command, host.cast()) }
}
pub unsafe extern "C-unwind" fn reovim_get_findfunc(host: *const OptionHost) -> *mut u8 {
    unsafe { up::reovim_upcall_opt_reovim_get_findfunc(host.cast()) }
}
pub unsafe extern "C-unwind" fn reovim_get_option_default(
    index: i32,
    flags: i32,
    host: *const OptionHost,
) -> OptionValue {
    unsafe { up::reovim_upcall_opt_reovim_get_option_default(index, flags, host.cast()) }
}
pub unsafe extern "C-unwind" fn reovim_get_option_value(
    index: i32,
    flags: i32,
    host: *const OptionHost,
) -> OptionValue {
    unsafe { up::reovim_upcall_opt_reovim_get_option_value(index, flags, host.cast()) }
}
pub unsafe extern "C-unwind" fn reovim_get_option_value_for(
    index: i32,
    flags: i32,
    scope: i32,
    from: *mut c_void,
    error: *mut crate::script::api_object::ApiError,
    host: *const OptionHost,
) -> OptionValue {
    unsafe {
        up::reovim_upcall_opt_reovim_get_option_value_for(
            index,
            flags,
            scope,
            from,
            error,
            host.cast(),
        )
    }
}
pub unsafe extern "C-unwind" fn reovim_get_scrolloff_value(
    window: *mut c_void,
    host: *const OptionHost,
) -> i64 {
    unsafe { up::reovim_upcall_opt_reovim_get_scrolloff_value(window, host.cast()) }
}
pub unsafe extern "C-unwind" fn reovim_get_showbreak_value(
    window: *mut c_void,
    host: *const OptionHost,
) -> *mut u8 {
    unsafe { up::reovim_upcall_opt_reovim_get_showbreak_value(window, host.cast()) }
}
pub unsafe extern "C-unwind" fn reovim_get_tty_option(
    name: *const u8,
    host: *const OptionHost,
) -> OptionValue {
    unsafe { up::reovim_upcall_opt_reovim_get_tty_option(name, host.cast()) }
}
pub unsafe extern "C-unwind" fn reovim_get_vimoption(
    name: OptionString,
    flags: i32,
    buffer: *mut c_void,
    window: *mut c_void,
    arena: *mut c_void,
    error: *mut crate::script::api_object::ApiError,
    host: *const OptionHost,
) -> crate::script::api_object::ApiDict {
    // SAFETY: forwards the caller's live arena/error/host pointers to the reovim-options definition.
    unsafe {
        up::reovim_upcall_opt_reovim_get_vimoption(
            name,
            flags,
            buffer,
            window,
            arena,
            error,
            host.cast(),
        )
    }
}
pub unsafe extern "C-unwind" fn reovim_get_winbuf_options(
    buffer_options: i32,
    host: *const OptionHost,
) -> *mut crate::value::Dict {
    unsafe { up::reovim_upcall_opt_reovim_get_winbuf_options(buffer_options, host.cast()) }
}
pub unsafe extern "C-unwind" fn reovim_magic_isset(host: *const OptionHost) -> bool {
    unsafe { up::reovim_upcall_opt_reovim_magic_isset(host.cast()) }
}
pub unsafe extern "C-unwind" fn reovim_makefoldset(
    stream: *mut c_void,
    host: *const OptionHost,
) -> i32 {
    unsafe { up::reovim_upcall_opt_reovim_makefoldset(stream, host.cast()) }
}
pub unsafe extern "C-unwind" fn reovim_makeset(
    stream: *mut c_void,
    flags: i32,
    local_only: i32,
    host: *const OptionHost,
) -> i32 {
    unsafe { up::reovim_upcall_opt_reovim_makeset(stream, flags, local_only, host.cast()) }
}
pub unsafe extern "C-unwind" fn reovim_object_as_optval(
    value: crate::script::api_object::ApiObject,
    error: *mut bool,
    host: *const OptionHost,
) -> OptionValue {
    unsafe { up::reovim_upcall_opt_reovim_object_as_optval(value, error, host.cast()) }
}
pub unsafe extern "C-unwind" fn reovim_option_has_scope(
    index: i32,
    scope: i32,
    host: *const OptionHost,
) -> bool {
    unsafe { up::reovim_upcall_opt_reovim_option_has_scope(index, scope, host.cast()) }
}
pub unsafe extern "C-unwind" fn reovim_option_set_callback_func(
    value: *mut u8,
    callback: *mut crate::value::Callback,
    host: *const OptionHost,
) -> i32 {
    unsafe { up::reovim_upcall_opt_reovim_option_set_callback_func(value, callback, host.cast()) }
}
pub unsafe extern "C-unwind" fn reovim_optval_as_object(
    value: OptionValue,
    host: *const OptionHost,
) -> crate::script::api_object::ApiObject {
    unsafe { up::reovim_upcall_opt_reovim_optval_as_object(value, host.cast()) }
}
pub unsafe extern "C-unwind" fn reovim_optval_free(value: OptionValue, host: *const OptionHost) {
    unsafe { up::reovim_upcall_opt_reovim_optval_free(value, host.cast()) }
}
pub unsafe extern "C-unwind" fn reovim_parse_winhl_opt(
    value: *const u8,
    window: *mut c_void,
    host: *const OptionHost,
) -> bool {
    unsafe { up::reovim_upcall_opt_reovim_parse_winhl_opt(value, window, host.cast()) }
}
pub unsafe extern "C-unwind" fn reovim_set_fileformat(
    style: i32,
    flags: i32,
    host: *const OptionHost,
) {
    unsafe { up::reovim_upcall_opt_reovim_set_fileformat(style, flags, host.cast()) }
}
pub unsafe extern "C-unwind" fn reovim_set_option_direct(
    index: i32,
    value: OptionValue,
    flags: i32,
    script_id: i32,
    host: *const OptionHost,
) {
    unsafe {
        up::reovim_upcall_opt_reovim_set_option_direct(index, value, flags, script_id, host.cast())
    }
}
pub unsafe extern "C-unwind" fn reovim_set_option_direct_for(
    index: i32,
    value: OptionValue,
    flags: i32,
    script_id: i32,
    scope: i32,
    from: *mut c_void,
    host: *const OptionHost,
) {
    // SAFETY: forwards the caller's option index, scope and host pointers unchanged to reovim-options.
    unsafe {
        up::reovim_upcall_opt_reovim_set_option_direct_for(
            index,
            value,
            flags,
            script_id,
            scope,
            from,
            host.cast(),
        )
    }
}
pub unsafe extern "C-unwind" fn reovim_set_option_value(
    index: i32,
    value: OptionValue,
    flags: i32,
    host: *const OptionHost,
) -> *const u8 {
    unsafe { up::reovim_upcall_opt_reovim_set_option_value(index, value, flags, host.cast()) }
}
pub unsafe extern "C-unwind" fn reovim_set_option_value_for(
    name: *const u8,
    index: i32,
    value: OptionValue,
    flags: i32,
    scope: i32,
    from: *mut c_void,
    error: *mut crate::script::api_object::ApiError,
    host: *const OptionHost,
) {
    // SAFETY: forwards the caller's value, error and host pointers unchanged to reovim-options.
    unsafe {
        up::reovim_upcall_opt_reovim_set_option_value_for(
            name,
            index,
            value,
            flags,
            scope,
            from,
            error,
            host.cast(),
        )
    }
}
pub unsafe extern "C-unwind" fn reovim_set_option_value_give_err(
    index: i32,
    value: OptionValue,
    flags: i32,
    host: *const OptionHost,
) {
    unsafe {
        up::reovim_upcall_opt_reovim_set_option_value_give_err(index, value, flags, host.cast())
    }
}
pub unsafe extern "C-unwind" fn reovim_set_option_value_handle_tty(
    name: *const u8,
    index: i32,
    value: OptionValue,
    flags: i32,
    host: *const OptionHost,
) -> *const u8 {
    unsafe {
        up::reovim_upcall_opt_reovim_set_option_value_handle_tty(
            name,
            index,
            value,
            flags,
            host.cast(),
        )
    }
}
pub unsafe extern "C-unwind" fn reovim_set_options_bin(
    old: i32,
    new: i32,
    flags: i32,
    host: *const OptionHost,
) {
    unsafe { up::reovim_upcall_opt_reovim_set_options_bin(old, new, flags, host.cast()) }
}
pub unsafe extern "C-unwind" fn reovim_set_tty_option(
    name: *const u8,
    value: *mut u8,
    host: *const OptionHost,
) -> bool {
    unsafe { up::reovim_upcall_opt_reovim_set_tty_option(name, value, host.cast()) }
}
pub unsafe extern "C-unwind" fn reovim_shortmess(character: i32, host: *const OptionHost) -> bool {
    unsafe { up::reovim_upcall_opt_reovim_shortmess(character, host.cast()) }
}
pub unsafe extern "C-unwind" fn reovim_skip_to_option_part(
    value: *const u8,
    host: *const OptionHost,
) -> *mut u8 {
    unsafe { up::reovim_upcall_opt_reovim_skip_to_option_part(value, host.cast()) }
}
pub unsafe extern "C-unwind" fn reovim_ui_refresh_options(host: *const OptionHost) {
    unsafe { up::reovim_upcall_opt_reovim_ui_refresh_options(host.cast()) }
}
pub unsafe extern "C-unwind" fn reovim_valid_name(
    value: *const u8,
    allowed: *const u8,
    host: *const OptionHost,
) -> bool {
    unsafe { up::reovim_upcall_opt_reovim_valid_name(value, allowed, host.cast()) }
}
pub unsafe extern "C-unwind" fn reovim_was_set_insecurely(
    window: *mut c_void,
    index: i32,
    flags: i32,
    host: *const OptionHost,
) -> i32 {
    unsafe { up::reovim_upcall_opt_reovim_was_set_insecurely(window, index, flags, host.cast()) }
}
pub unsafe extern "C-unwind" fn set_option_value(
    index: i32,
    value: OptionValue,
    flags: i32,
) -> *const u8 {
    unsafe { up::reovim_upcall_opt_set_option_value(index, value, flags) }
}
pub unsafe extern "C-unwind" fn vimrc_found(filename: *mut u8, environment: *mut u8) {
    unsafe { up::reovim_upcall_opt_vimrc_found(filename, environment) }
}

pub mod lifecycle {
    use super::*;
    pub const COMMAND_HEIGHT_INDEX: i32 = 43;
    pub unsafe extern "C-unwind" fn reovim_check_blending(window: *mut c_void) {
        unsafe { up::reovim_upcall_opt_lc_reovim_check_blending(window) }
    }
    pub unsafe extern "C-unwind" fn reovim_get_bkc_flags(buffer: *mut c_void) -> u32 {
        unsafe { up::reovim_upcall_opt_lc_reovim_get_bkc_flags(buffer) }
    }
    pub unsafe extern "C-unwind" fn reovim_get_sidescrolloff_value(window: *mut c_void) -> i64 {
        unsafe { up::reovim_upcall_opt_lc_reovim_get_sidescrolloff_value(window) }
    }
    pub unsafe extern "C-unwind" fn reovim_get_ve_flags(window: *mut c_void) -> u32 {
        unsafe { up::reovim_upcall_opt_lc_reovim_get_ve_flags(window) }
    }
    pub unsafe extern "C-unwind" fn reovim_option_was_set(index: i32) -> bool {
        unsafe { up::reovim_upcall_opt_lc_reovim_option_was_set(index) }
    }
    pub unsafe extern "C-unwind" fn reovim_reset_option_was_set(index: i32) {
        unsafe { up::reovim_upcall_opt_lc_reovim_reset_option_was_set(index) }
    }
    pub unsafe extern "C-unwind" fn reovim_set_iminsert_global(buffer: *mut c_void) {
        unsafe { up::reovim_upcall_opt_lc_reovim_set_iminsert_global(buffer) }
    }
    pub unsafe extern "C-unwind" fn reovim_win_copy_options(from: *mut c_void, o: *mut c_void) {
        unsafe { up::reovim_upcall_opt_lc_reovim_win_copy_options(from, o) }
    }
    pub unsafe extern "C-unwind" fn set_init_tablocal() {
        unsafe { up::reovim_upcall_opt_lc_set_init_tablocal() }
    }
}

pub mod lookup {
    use super::*;
    pub fn find(name: &[u8]) -> i32 {
        unsafe { up::reovim_upcall_opt_lk_find(name.as_ptr(), name.len()) }
    }
    pub unsafe extern "C-unwind" fn reovim_find_option(name: *const u8) -> i32 {
        unsafe { up::reovim_upcall_opt_lk_reovim_find_option(name) }
    }
}

pub mod strings {
    use super::*;
    /// Bumped by `reovim-options` on every accepted `'cpoptions'` set; lets
    /// `reovim-ui` cache the `cpo-n` scan without reaching up into the options crate (`RS-004`).
    pub static CPOPTIONS_GENERATION: core::sync::atomic::AtomicU64 =
        core::sync::atomic::AtomicU64::new(1);
    pub unsafe extern "C-unwind" fn free_string_option(value: *mut u8) {
        unsafe { up::reovim_upcall_opt_st_free_string_option(value) }
    }
    pub unsafe extern "C-unwind" fn reovim_free_string_option(value: *mut u8) {
        unsafe { up::reovim_upcall_opt_st_reovim_free_string_option(value) }
    }
}

pub mod option_retired {
    use super::*;
    pub unsafe extern "C-unwind" fn c_buf_copy_options(buffer: *mut c_void, flags: i32) {
        unsafe { up::reovim_upcall_opt_or_c_buf_copy_options(buffer, flags) }
    }
    pub unsafe extern "C-unwind" fn c_csh_like_shell() -> i32 {
        unsafe { up::reovim_upcall_opt_or_c_csh_like_shell() }
    }
    pub unsafe extern "C-unwind" fn c_didset_window_options(
        window: *mut c_void,
        valid_cursor: bool,
    ) {
        unsafe { up::reovim_upcall_opt_or_c_didset_window_options(window, valid_cursor) }
    }
    pub unsafe extern "C-unwind" fn c_fish_like_shell() -> bool {
        unsafe { up::reovim_upcall_opt_or_c_fish_like_shell() }
    }
    pub unsafe extern "C-unwind" fn c_free_all_options() {
        unsafe { up::reovim_upcall_opt_or_c_free_all_options() }
    }
    pub unsafe extern "C-unwind" fn c_get_equalprg() -> *mut u8 {
        unsafe { up::reovim_upcall_opt_or_c_get_equalprg() }
    }
    pub unsafe extern "C-unwind" fn c_get_fileformat(buffer: *const c_void) -> i32 {
        unsafe { up::reovim_upcall_opt_or_c_get_fileformat(buffer) }
    }
    pub unsafe extern "C-unwind" fn c_get_findfunc() -> *mut u8 {
        unsafe { up::reovim_upcall_opt_or_c_get_findfunc() }
    }
    pub unsafe extern "C-unwind" fn c_get_flp_value(buffer: *mut c_void) -> *mut u8 {
        unsafe { up::reovim_upcall_opt_or_c_get_flp_value(buffer) }
    }
    pub unsafe extern "C-unwind" fn c_get_option(index: i32) -> *mut c_void {
        unsafe { up::reovim_upcall_opt_or_c_get_option(index) }
    }
    pub unsafe extern "C-unwind" fn c_get_option_sctx(index: i32) -> *mut OptionContext {
        unsafe { up::reovim_upcall_opt_or_c_get_option_sctx(index) }
    }
    pub unsafe extern "C-unwind" fn c_get_option_value(index: i32, flags: i32) -> OptionValue {
        unsafe { up::reovim_upcall_opt_or_c_get_option_value(index, flags) }
    }
    pub unsafe extern "C-unwind" fn c_get_scrolloff_value(window: *mut c_void) -> i64 {
        unsafe { up::reovim_upcall_opt_or_c_get_scrolloff_value(window) }
    }
    pub unsafe extern "C-unwind" fn c_get_showbreak_value(window: *mut c_void) -> *mut u8 {
        unsafe { up::reovim_upcall_opt_or_c_get_showbreak_value(window) }
    }
    pub unsafe extern "C-unwind" fn c_get_sidescrolloff_value(window: *mut c_void) -> i64 {
        unsafe { up::reovim_upcall_opt_or_c_get_sidescrolloff_value(window) }
    }
    pub unsafe extern "C-unwind" fn c_get_ve_flags(window: *mut c_void) -> u32 {
        unsafe { up::reovim_upcall_opt_or_c_get_ve_flags(window) }
    }
    pub unsafe extern "C-unwind" fn c_is_option_hidden(index: i32) -> bool {
        unsafe { up::reovim_upcall_opt_or_c_is_option_hidden(index) }
    }
    pub unsafe extern "C-unwind" fn c_is_tty_option(name: *const u8) -> bool {
        unsafe { up::reovim_upcall_opt_or_c_is_tty_option(name) }
    }
    pub unsafe extern "C-unwind" fn c_option_has_type(index: i32, kind: i32) -> bool {
        unsafe { up::reovim_upcall_opt_or_c_option_has_type(index, kind) }
    }
    pub unsafe extern "C-unwind" fn c_option_set_callback_func(
        value: *mut u8,
        callback: *mut crate::value::Callback,
    ) -> i32 {
        unsafe { up::reovim_upcall_opt_or_c_option_set_callback_func(value, callback) }
    }
    pub unsafe extern "C-unwind" fn c_optval_free(value: OptionValue) {
        unsafe { up::reovim_upcall_opt_or_c_optval_free(value) }
    }
    pub unsafe extern "C-unwind" fn c_reset_modifiable() {
        unsafe { up::reovim_upcall_opt_or_c_reset_modifiable() }
    }
    pub unsafe extern "C-unwind" fn c_set_fileformat(style: i32, flags: i32) {
        unsafe { up::reovim_upcall_opt_or_c_set_fileformat(style, flags) }
    }
    pub unsafe extern "C-unwind" fn c_set_helplang_default(language: *const u8) {
        unsafe { up::reovim_upcall_opt_or_c_set_helplang_default(language) }
    }
    pub unsafe extern "C-unwind" fn c_set_init_1(clean: bool) {
        unsafe { up::reovim_upcall_opt_or_c_set_init_1(clean) }
    }
    pub unsafe extern "C-unwind" fn c_set_init_2(headless: bool) {
        unsafe { up::reovim_upcall_opt_or_c_set_init_2(headless) }
    }
    pub unsafe extern "C-unwind" fn c_set_init_3() {
        unsafe { up::reovim_upcall_opt_or_c_set_init_3() }
    }
    pub unsafe extern "C-unwind" fn c_set_option_direct(
        index: i32,
        value: OptionValue,
        flags: i32,
        script_id: i32,
    ) {
        unsafe { up::reovim_upcall_opt_or_c_set_option_direct(index, value, flags, script_id) }
    }
    pub unsafe extern "C-unwind" fn c_set_option_value(
        index: i32,
        value: OptionValue,
        flags: i32,
    ) -> *const u8 {
        unsafe { up::reovim_upcall_opt_or_c_set_option_value(index, value, flags) }
    }
    pub unsafe extern "C-unwind" fn c_set_option_value_give_err(
        index: i32,
        value: OptionValue,
        flags: i32,
    ) {
        unsafe { up::reovim_upcall_opt_or_c_set_option_value_give_err(index, value, flags) }
    }
    pub unsafe extern "C-unwind" fn c_set_options_bin(old: i32, new: i32, flags: i32) {
        unsafe { up::reovim_upcall_opt_or_c_set_options_bin(old, new, flags) }
    }
    pub unsafe extern "C-unwind" fn c_shortmess(character: i32) -> bool {
        unsafe { up::reovim_upcall_opt_or_c_shortmess(character) }
    }
    pub unsafe extern "C-unwind" fn c_skip_to_option_part(value: *const u8) -> *mut u8 {
        unsafe { up::reovim_upcall_opt_or_c_skip_to_option_part(value) }
    }
    pub unsafe extern "C-unwind" fn c_was_set_insecurely(
        window: *mut c_void,
        index: i32,
        flags: i32,
    ) -> i32 {
        unsafe { up::reovim_upcall_opt_or_c_was_set_insecurely(window, index, flags) }
    }
}

pub mod retired {
    use super::*;
    pub static REOVIM_OPTION_HOST: SyncWrap<OptionHost> = SyncWrap(OptionHost(0));
    pub static COMPLETION_CONTEXT_USER_COMMANDS: [i32; 2] = [-1, -2];
    pub use crate::environment::runtime::reovim_vim_getenv as vim_getenv;
    pub use crate::grapheme::utf8proc_grapheme_break_stateful;
    pub use crate::options::option_retired::{
        c_csh_like_shell as csh_like_shell, c_get_option as get_option,
    };
    pub use crate::upcalls_l4_eval::{
        reovim_upcall_l4e_cleanup_help_tags as cleanup_help_tags,
        reovim_upcall_l4e_expand_packadd_dir as ExpandPackAddDir,
        reovim_upcall_l4e_expand_rt_dir as ExpandRTDir,
        reovim_upcall_l4e_expand_runtime_cmd as expand_runtime_cmd,
        reovim_upcall_l4e_set_ctx_runtime_cmd as set_context_in_runtime_cmd,
    };
    pub use crate::upcalls_l6_ui::{
        reovim_upcall_l6u_c_cmdline_block_append as ui_call_cmdline_block_append,
        reovim_upcall_l6u_c_cmdline_block_show as ui_call_cmdline_block_show,
        reovim_upcall_l6u_c_cmdline_show as ui_call_cmdline_show,
    };
    pub unsafe extern "C-unwind" fn aborting() -> bool {
        unsafe { up::reovim_upcall_opt_ret_aborting() }
    }
    pub unsafe extern "C-unwind" fn backslash_halve_save(a0: *const u8) -> *mut u8 {
        unsafe { up::reovim_upcall_opt_ret_backslash_halve_save(a0) }
    }
    pub unsafe extern "C-unwind" fn call_func_retlist(
        a0: *const u8,
        a1: i32,
        a2: *mut crate::value::Value,
    ) -> *mut c_void {
        unsafe { up::reovim_upcall_opt_ret_call_func_retlist(a0, a1, a2) }
    }
    pub unsafe extern "C-unwind" fn call_func_retstr(
        a0: *const u8,
        a1: i32,
        a2: *mut crate::value::Value,
    ) -> *mut c_void {
        unsafe { up::reovim_upcall_opt_ret_call_func_retstr(a0, a1, a2) }
    }
    pub unsafe extern "C-unwind" fn cmdline_clipboard_provider() -> bool {
        unsafe { up::reovim_upcall_opt_ret_cmdline_clipboard_provider() }
    }
    pub unsafe extern "C-unwind" fn cmdline_color_error(
        kind: i32,
        index: i32,
        start: i64,
        end: i64,
        previous: i64,
        length: i32,
        essage: *const u8,
    ) {
        // SAFETY: forwards the caller's message pointer and offsets unchanged to reovim-options.
        unsafe {
            up::reovim_upcall_opt_ret_cmdline_color_error(
                kind, index, start, end, previous, length, essage,
            )
        }
    }
    pub unsafe extern "C-unwind" fn cmdline_error_beep() {
        unsafe { up::reovim_upcall_opt_ret_cmdline_error_beep() }
    }
    pub unsafe extern "C-unwind" fn cmdline_expression_parser_init(
        state: *mut c_void,
        cookie: *mut c_void,
        colors: *mut c_void,
    ) {
        unsafe { up::reovim_upcall_opt_ret_cmdline_expression_parser_init(state, cookie, colors) }
    }
    pub unsafe extern "C-unwind" fn cmdline_external_ui() -> bool {
        unsafe { up::reovim_upcall_opt_ret_cmdline_external_ui() }
    }
    pub unsafe extern "C-unwind" fn cmdline_ui_position(position: i32, level: i32) {
        unsafe { up::reovim_upcall_opt_ret_cmdline_ui_position(position, level) }
    }
    pub unsafe extern "C-unwind" fn completion_beep() {
        unsafe { up::reovim_upcall_opt_ret_completion_beep() }
    }
    pub unsafe extern "C-unwind" fn completion_external_wildmenu() -> bool {
        unsafe { up::reovim_upcall_opt_ret_completion_external_wildmenu() }
    }
    pub unsafe extern "C-unwind" fn completion_lua_names(
        kind: i32,
        line: *const u8,
        error: *mut ApiError,
    ) -> ApiObject {
        unsafe { up::reovim_upcall_opt_ret_completion_lua_names(kind, line, error) }
    }
    pub unsafe extern "C-unwind" fn completion_no_match(pattern: *const u8) {
        unsafe { up::reovim_upcall_opt_ret_completion_no_match(pattern) }
    }
    pub unsafe extern "C-unwind" fn completion_type_error(kind: *const u8) {
        unsafe { up::reovim_upcall_opt_ret_completion_type_error(kind) }
    }
    pub unsafe extern "C-unwind" fn error_message(essage: *const u8) {
        unsafe { up::reovim_upcall_opt_ret_error_message(essage) }
    }
    pub unsafe extern "C-unwind" fn excmd_get_argt(a0: i32) -> u32 {
        unsafe { up::reovim_upcall_opt_ret_excmd_get_argt(a0) }
    }
    pub unsafe extern "C-unwind" fn excmd_get_cmdidx(a0: *const u8, a1: usize) -> i32 {
        unsafe { up::reovim_upcall_opt_ret_excmd_get_cmdidx(a0, a1) }
    }
    pub unsafe extern "C-unwind" fn execute_cmd(a0: *mut c_void, a1: *mut c_void, a2: bool) -> i32 {
        unsafe { up::reovim_upcall_opt_ret_execute_cmd(a0, a1, a2) }
    }
    pub unsafe extern "C-unwind" fn expand_argopt(
        a0: *mut u8,
        a1: *mut c_void,
        a2: *mut crate::value::abi_types::Match,
        a3: *mut *mut *mut u8,
        a4: *mut i32,
    ) -> i32 {
        unsafe { up::reovim_upcall_opt_ret_expand_argopt(a0, a1, a2, a3, a4) }
    }
    pub unsafe extern "C-unwind" fn expand_env_save_opt(a0: *mut u8, a1: bool) -> *mut u8 {
        unsafe { up::reovim_upcall_opt_ret_expand_env_save_opt(a0, a1) }
    }
    pub unsafe extern "C-unwind" fn expand_environment(
        source: *const u8,
        out: *mut u8,
        capacity: usize,
        escape: bool,
        one: bool,
        start: *const u8,
    ) {
        unsafe {
            up::reovim_upcall_opt_ret_expand_environment(source, out, capacity, escape, one, start)
        }
    }
    pub unsafe extern "C-unwind" fn expand_findfunc(
        a0: *mut u8,
        a1: *mut *mut *mut u8,
        a2: *mut i32,
    ) -> i32 {
        unsafe { up::reovim_upcall_opt_ret_expand_findfunc(a0, a1, a2) }
    }
    pub unsafe extern "C-unwind" fn expand_tags(
        a0: bool,
        a1: *mut u8,
        a2: *mut i32,
        a3: *mut *mut *mut u8,
    ) -> i32 {
        unsafe { up::reovim_upcall_opt_ret_expand_tags(a0, a1, a2, a3) }
    }
    pub unsafe extern "C-unwind" fn expand_wildcards(
        a0: i32,
        a1: *mut *mut u8,
        a2: *mut i32,
        a3: *mut *mut *mut u8,
        a4: i32,
    ) -> i32 {
        unsafe { up::reovim_upcall_opt_ret_expand_wildcards(a0, a1, a2, a3, a4) }
    }
    pub unsafe extern "C-unwind" fn expand_wildcards_eval(
        a0: *mut *mut u8,
        a1: *mut i32,
        a2: *mut *mut *mut u8,
        a3: i32,
    ) -> i32 {
        unsafe { up::reovim_upcall_opt_ret_expand_wildcards_eval(a0, a1, a2, a3) }
    }
    pub unsafe extern "C-unwind" fn find_help_tags(
        a0: *const u8,
        a1: *mut i32,
        a2: *mut *mut *mut u8,
        a3: bool,
    ) -> i32 {
        unsafe { up::reovim_upcall_opt_ret_find_help_tags(a0, a1, a2, a3) }
    }
    pub unsafe extern "C-unwind" fn get_echo_hl_id() -> i32 {
        unsafe { up::reovim_upcall_opt_ret_get_echo_hl_id() }
    }
    pub unsafe extern "C" fn get_fileformat_name(context: *mut c_void, index: i32) -> *mut u8 {
        unsafe { up::reovim_upcall_opt_ret_get_fileformat_name(context, index) }
    }
    pub unsafe extern "C-unwind" fn init_window_config(config: *mut c_void) {
        unsafe { up::reovim_upcall_opt_ret_init_window_config(config) }
    }
    pub unsafe extern "C-unwind" fn last_search_pattern() -> *mut u8 {
        unsafe { up::reovim_upcall_opt_ret_last_search_pattern() }
    }
    pub unsafe extern "C-unwind" fn last_search_pattern_len() -> usize {
        unsafe { up::reovim_upcall_opt_ret_last_search_pattern_len() }
    }
    pub unsafe extern "C-unwind" fn last_set_msg(a0: OptionContext) {
        unsafe { up::reovim_upcall_opt_ret_last_set_msg(a0) }
    }
    pub unsafe extern "C-unwind" fn match_user(a0: *mut u8) -> i32 {
        unsafe { up::reovim_upcall_opt_ret_match_user(a0) }
    }
    pub unsafe extern "C-unwind" fn ptr2cells(a0: *const u8) -> i32 {
        unsafe { up::reovim_upcall_opt_ret_ptr2cells(a0) }
    }
    pub unsafe extern "C-unwind" fn pum_display(
        a0: *mut PopupItem,
        a1: i32,
        a2: i32,
        a3: bool,
        a4: i32,
    ) {
        unsafe { up::reovim_upcall_opt_ret_pum_display(a0, a1, a2, a3, a4) }
    }
    pub unsafe extern "C" fn rem_backslash(a0: *const u8) -> bool {
        unsafe { up::reovim_upcall_opt_ret_rem_backslash(a0) }
    }
    pub unsafe extern "C-unwind" fn sb_text_start_cmdline() {
        unsafe { up::reovim_upcall_opt_ret_sb_text_start_cmdline() }
    }
    pub unsafe extern "C-unwind" fn set_context_for_expression(
        a0: *mut c_void,
        a1: *const u8,
        a2: i32,
    ) {
        unsafe { up::reovim_upcall_opt_ret_set_context_for_expression(a0, a1, a2) }
    }
    pub unsafe extern "C-unwind" fn set_context_in_autocmd(
        a0: *mut c_void,
        a1: *mut u8,
        a2: bool,
    ) -> *mut u8 {
        unsafe { up::reovim_upcall_opt_ret_set_context_in_autocmd(a0, a1, a2) }
    }
    pub unsafe extern "C-unwind" fn skip_cmd_arg(a0: *mut u8, a1: bool) -> *mut u8 {
        unsafe { up::reovim_upcall_opt_ret_skip_cmd_arg(a0, a1) }
    }
    pub unsafe extern "C-unwind" fn transchar(a0: i32) -> *mut u8 {
        unsafe { up::reovim_upcall_opt_ret_transchar(a0) }
    }
    pub unsafe extern "C-unwind" fn translate(ext: *const u8) -> *const u8 {
        unsafe { up::reovim_upcall_opt_ret_translate(ext) }
    }
    pub unsafe extern "C-unwind" fn u_undo_and_forget(a0: i32, a1: bool) -> bool {
        unsafe { up::reovim_upcall_opt_ret_u_undo_and_forget(a0, a1) }
    }
    pub unsafe extern "C-unwind" fn undo_cmdmod(a0: *mut c_void) {
        unsafe { up::reovim_upcall_opt_ret_undo_cmdmod(a0) }
    }
    pub unsafe extern "C-unwind" fn vim_isprintc(a0: i32) -> bool {
        unsafe { up::reovim_upcall_opt_ret_vim_isprintc(a0) }
    }
    pub unsafe extern "C-unwind" fn vim_iswordc(a0: i32) -> bool {
        unsafe { up::reovim_upcall_opt_ret_vim_iswordc(a0) }
    }
    pub unsafe extern "C-unwind" fn vim_strsize(a0: *const u8) -> i32 {
        unsafe { up::reovim_upcall_opt_ret_vim_strsize(a0) }
    }
    pub unsafe extern "C-unwind" fn viml_parser_destroy(a0: *mut c_void) {
        unsafe { up::reovim_upcall_opt_ret_viml_parser_destroy(a0) }
    }
    pub unsafe extern "C-unwind" fn viml_pexpr_free_ast(
        a0: crate::value::abi_types::CommandExprAst,
    ) {
        unsafe { up::reovim_upcall_opt_ret_viml_pexpr_free_ast(a0) }
    }
    pub unsafe extern "C-unwind" fn viml_pexpr_parse(
        a0: *mut c_void,
        a1: i32,
    ) -> crate::value::abi_types::CommandExprAst {
        unsafe { up::reovim_upcall_opt_ret_viml_pexpr_parse(a0, a1) }
    }
    pub unsafe extern "C" fn xmalloc(a0: usize) -> *mut u8 {
        unsafe { up::reovim_upcall_opt_ret_xmalloc(a0) }
    }
}
