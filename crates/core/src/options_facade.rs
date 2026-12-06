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

pub mod host {
    use super::*;
    #[inline(always)]
    pub fn fileformats() -> *mut *mut u8 {
        crate::startup::globals_retired::p_ffs.get().cast()
    }
    #[inline(always)]
    pub fn unicode_property() -> crate::unicode::Property {
        crate::value::mbyte::retired::reovim_unicode_property
    }
    #[inline(always)]
    pub fn file_ignore_case() -> *const i32 {
        crate::startup::globals_retired::p_fic
            .get()
            .cast_const()
            .cast()
    }
    pub use crate::upcalls_l3::reovim_upcall_l3_regex_free_program as completion_free_regex;
    #[inline(always)]
    pub fn empty() -> *mut u8 {
        crate::startup::globals_retired::empty_string_option
            .get()
            .cast()
    }
    #[inline(always)]
    pub fn terminal_bidi() -> *const i32 {
        crate::startup::globals_retired::p_tbidi
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub fn arabic_shape() -> *const i32 {
        crate::startup::globals_retired::p_arshape
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub fn state() -> *const i32 {
        crate::startup::globals_retired::State
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub fn cmdline_offsets() -> *const usize {
        static CMDLINE_OFFSETS: [usize; 25] = [
            0, 8, 12, 16, 20, 24, 28, 32, 40, 44, 48, 56, 64, 72, 76, 80, 88, 104, 144, 152, 160,
            161, 164, 168, 176,
        ];
        CMDLINE_OFFSETS.as_ptr()
    }
    #[inline(always)]
    pub unsafe fn cmdline_arena_free(memory: *mut c_void) {
        // SAFETY: Caller passes an arena allocation returned by `cmdline_arena_finish`.
        unsafe { crate::allocation::reovim_arena_mem_free(memory.cast()) }
    }
    #[inline(always)]
    pub unsafe fn cmdline_arena_finish(
        arena: *mut crate::script::api_object::UiArena,
    ) -> *mut c_void {
        // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
        unsafe { crate::allocation::reovim_arena_finish(arena.cast()).cast() }
    }
    #[inline(always)]
    pub unsafe fn cmdline_arena_alloc(
        arena: *mut crate::script::api_object::UiArena,
        size: usize,
        align: bool,
    ) -> *mut u8 {
        // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
        unsafe { crate::allocation::reovim_arena_alloc(arena.cast(), size, align).cast() }
    }
    #[inline(always)]
    pub unsafe fn arena_dict(
        arena: *mut c_void,
        size: usize,
    ) -> crate::script::api_object::ApiDict {
        // SAFETY: Caller passes a valid `Arena` pointer and requested entry count.
        unsafe {
            crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_option_arena_dict(
                arena.cast(),
                size,
            )
        }
    }
    #[inline(always)]
    pub fn keymodel_start() -> *mut bool {
        crate::startup::globals_retired::km_startsel.get().cast()
    }
    #[inline(always)]
    pub fn global_scrolloff() -> *const i64 {
        crate::startup::globals_retired::p_so
            .get()
            .cast_const()
            .cast()
    }
    pub use crate::upcalls_l3::reovim_upcall_l3_fuzzy_match_str as fuzzy_string_match;
    #[inline(always)]
    pub unsafe fn fuzzy_string_convert(
        fuzzy: *mut crate::value::abi_types::FuzzyString,
        matches: *mut *mut *mut u8,
        count: i32,
        functions: bool,
    ) {
        // SAFETY: Caller passes `count` valid `FuzzyString` entries and writable `matches`.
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
    pub fn completion_error_off() -> *mut i32 {
        crate::startup::globals_retired::emsg_off.get().cast()
    }
    #[inline(always)]
    pub fn cmdline_no_abbreviation() -> *const bool {
        crate::startup::globals_retired::no_abbr
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub fn cmdline_allow_reverse() -> *const i32 {
        crate::startup::globals_retired::p_ari
            .get()
            .cast_const()
            .cast()
    }
    pub use crate::upcalls_l2_storage::reovim_upcall_l2s_undo_current_changed as buffer_is_changed;
    #[inline(always)]
    pub fn window_border() -> *mut *mut u8 {
        crate::startup::globals_retired::p_winborder.get().cast()
    }
    #[inline(always)]
    pub fn breakat_flags() -> *mut u8 {
        crate::startup::globals_retired::breakat_flags.get().cast()
    }
    #[inline(always)]
    pub fn popup_border() -> *mut *mut u8 {
        crate::startup::globals_retired::p_pumborder.get().cast()
    }
    #[inline(always)]
    pub unsafe fn cmdline_arena_array(
        arena: *mut crate::script::api_object::UiArena,
        size: usize,
    ) -> ApiArray {
        // SAFETY: Caller passes a valid `UiArena` pointer and requested element count.
        unsafe {
            crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_direct_arena_array(
                arena.cast(),
                size,
            )
        }
    }
    pub use crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_api_clear_error_native as clear_error;
}

pub unsafe fn field<T>(object: *mut c_void, offset: usize) -> *mut T {
    // SAFETY: Caller guarantees `object` is valid and `offset` is an in-bounds `T` field.
    unsafe { object.cast::<u8>().add(offset).cast() }
}
pub unsafe fn load<T: Copy>(object: *mut c_void, offset: usize) -> T {
    // SAFETY: Caller guarantees `object` is valid and `offset` holds an initialized `T`.
    unsafe { field::<T>(object, offset).read() }
}
pub unsafe fn bytes<'a>(value: *const u8) -> &'a [u8] {
    // SAFETY: Caller guarantees `value` is a valid NUL-terminated string outliving `'a`.
    unsafe { CStr::from_ptr(value.cast()).to_bytes() }
}

use crate::upcalls_options as up;

pub use up::reovim_upcall_opt_copy_option_part as copy_option_part;
pub fn dump_set_option_copy_stats() {
    // SAFETY: no-argument downcall into reovim-options; only reads its own copy counters.
    unsafe { up::reovim_upcall_opt_dump_set_option_copy_stats() }
}
pub use up::reovim_upcall_opt_free_option as free_option;
pub use up::reovim_upcall_opt_magic_isset as magic_isset;
pub use up::reovim_upcall_opt_option_variable as option_variable;
pub use up::reovim_upcall_opt_reovim_ExpandOldSetting as reovim_ExpandOldSetting;
pub use up::reovim_upcall_opt_reovim_ExpandSettingSubtract as reovim_ExpandSettingSubtract;
pub use up::reovim_upcall_opt_reovim_ExpandStringSetting as reovim_ExpandStringSetting;
pub use up::reovim_upcall_opt_reovim_buf_copy_options as reovim_buf_copy_options;
pub use up::reovim_upcall_opt_reovim_can_bs as reovim_can_bs;
pub use up::reovim_upcall_opt_reovim_check_buf_options as reovim_check_buf_options;
pub use up::reovim_upcall_opt_reovim_check_chars_options as reovim_check_chars_options;
pub use up::reovim_upcall_opt_reovim_check_stl_option as reovim_check_stl_option;
pub use up::reovim_upcall_opt_reovim_clear_string_option as reovim_clear_string_option;
pub use up::reovim_upcall_opt_reovim_clear_winopt as reovim_clear_winopt;
pub use up::reovim_upcall_opt_reovim_copy_option_part as reovim_copy_option_part;
pub use up::reovim_upcall_opt_reovim_copy_winopt as reovim_copy_winopt;
pub use up::reovim_upcall_opt_reovim_default_fileformat as reovim_default_fileformat;
pub use up::reovim_upcall_opt_reovim_did_set_cedit as reovim_did_set_cedit;
pub use up::reovim_upcall_opt_reovim_do_set as reovim_do_set;
pub use up::reovim_upcall_opt_reovim_find_option_end as reovim_find_option_end;
pub use up::reovim_upcall_opt_reovim_get_all_vimoptions as reovim_get_all_vimoptions;
pub use up::reovim_upcall_opt_reovim_get_fileformat as reovim_get_fileformat;
pub use up::reovim_upcall_opt_reovim_get_fileformat_force as reovim_get_fileformat_force;
pub use up::reovim_upcall_opt_reovim_get_findfunc as reovim_get_findfunc;
pub use up::reovim_upcall_opt_reovim_get_option_default as reovim_get_option_default;
pub use up::reovim_upcall_opt_reovim_get_option_value as reovim_get_option_value;
pub use up::reovim_upcall_opt_reovim_get_option_value_for as reovim_get_option_value_for;
pub use up::reovim_upcall_opt_reovim_get_scrolloff_value as reovim_get_scrolloff_value;
pub use up::reovim_upcall_opt_reovim_get_showbreak_value as reovim_get_showbreak_value;
pub use up::reovim_upcall_opt_reovim_get_tty_option as reovim_get_tty_option;
pub unsafe extern "C-unwind" fn reovim_get_vimoption(
    name: OptionString,
    flags: i32,
    buffer: *mut c_void,
    window: *mut c_void,
    arena: *mut c_void,
    error: *mut crate::script::api_object::ApiError,
) -> crate::script::api_object::ApiDict {
    // SAFETY: forwards the caller's live arena/error/host pointers to the reovim-options definition.
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { up::reovim_upcall_opt_reovim_get_vimoption(name, flags, buffer, window, arena, error) }
}
pub use up::reovim_upcall_opt_reovim_get_winbuf_options as reovim_get_winbuf_options;
pub use up::reovim_upcall_opt_reovim_magic_isset as reovim_magic_isset;
pub use up::reovim_upcall_opt_reovim_makefoldset as reovim_makefoldset;
pub use up::reovim_upcall_opt_reovim_makeset as reovim_makeset;
pub use up::reovim_upcall_opt_reovim_object_as_optval as reovim_object_as_optval;
pub use up::reovim_upcall_opt_reovim_option_has_scope as reovim_option_has_scope;
pub use up::reovim_upcall_opt_reovim_option_set_callback_func as reovim_option_set_callback_func;
pub use up::reovim_upcall_opt_reovim_optval_as_object as reovim_optval_as_object;
pub use up::reovim_upcall_opt_reovim_optval_free as reovim_optval_free;
pub use up::reovim_upcall_opt_reovim_parse_winhl_opt as reovim_parse_winhl_opt;
pub use up::reovim_upcall_opt_reovim_set_fileformat as reovim_set_fileformat;
pub use up::reovim_upcall_opt_reovim_set_option_direct as reovim_set_option_direct;
pub use up::reovim_upcall_opt_reovim_set_option_direct_for as reovim_set_option_direct_for;
pub use up::reovim_upcall_opt_reovim_set_option_value as reovim_set_option_value;
pub use up::reovim_upcall_opt_reovim_set_option_value_for as reovim_set_option_value_for;
pub use up::reovim_upcall_opt_reovim_set_option_value_give_err as reovim_set_option_value_give_err;
pub use up::reovim_upcall_opt_reovim_set_option_value_handle_tty as reovim_set_option_value_handle_tty;
pub use up::reovim_upcall_opt_reovim_set_options_bin as reovim_set_options_bin;
pub use up::reovim_upcall_opt_reovim_set_tty_option as reovim_set_tty_option;
pub use up::reovim_upcall_opt_reovim_shortmess as reovim_shortmess;
pub use up::reovim_upcall_opt_reovim_skip_to_option_part as reovim_skip_to_option_part;
pub use up::reovim_upcall_opt_reovim_ui_refresh_options as reovim_ui_refresh_options;
pub use up::reovim_upcall_opt_reovim_valid_name as reovim_valid_name;
pub use up::reovim_upcall_opt_reovim_was_set_insecurely as reovim_was_set_insecurely;
pub use up::reovim_upcall_opt_set_option_value as set_option_value;
pub use up::reovim_upcall_opt_vimrc_found as vimrc_found;

pub mod lifecycle {
    use super::*;
    pub const COMMAND_HEIGHT_INDEX: i32 = 43;
    pub use up::reovim_upcall_opt_lc_reovim_check_blending as reovim_check_blending;
    pub use up::reovim_upcall_opt_lc_reovim_get_bkc_flags as reovim_get_bkc_flags;
    pub use up::reovim_upcall_opt_lc_reovim_get_sidescrolloff_value as reovim_get_sidescrolloff_value;
    pub use up::reovim_upcall_opt_lc_reovim_get_ve_flags as reovim_get_ve_flags;
    pub use up::reovim_upcall_opt_lc_reovim_option_was_set as reovim_option_was_set;
    pub use up::reovim_upcall_opt_lc_reovim_reset_option_was_set as reovim_reset_option_was_set;
    pub use up::reovim_upcall_opt_lc_reovim_set_iminsert_global as reovim_set_iminsert_global;
    pub use up::reovim_upcall_opt_lc_reovim_win_copy_options as reovim_win_copy_options;
    pub use up::reovim_upcall_opt_lc_set_init_tablocal as set_init_tablocal;
}

pub mod lookup {
    use super::*;
    pub fn find(name: &[u8]) -> i32 {
        // SAFETY: `name.as_ptr()` is readable for `name.len()` bytes.
        unsafe { up::reovim_upcall_opt_lk_find(name.as_ptr(), name.len()) }
    }
    pub use up::reovim_upcall_opt_lk_reovim_find_option as reovim_find_option;
}

pub mod strings {
    use super::*;
    pub use up::reovim_upcall_opt_st_free_string_option as free_string_option;
    pub use up::reovim_upcall_opt_st_reovim_free_string_option as reovim_free_string_option;
}

pub mod option_retired {
    use super::*;
    pub use up::reovim_upcall_opt_or_c_buf_copy_options as c_buf_copy_options;
    pub use up::reovim_upcall_opt_or_c_csh_like_shell as c_csh_like_shell;
    pub use up::reovim_upcall_opt_or_c_didset_window_options as c_didset_window_options;
    pub use up::reovim_upcall_opt_or_c_fish_like_shell as c_fish_like_shell;
    pub use up::reovim_upcall_opt_or_c_free_all_options as c_free_all_options;
    pub use up::reovim_upcall_opt_or_c_get_equalprg as c_get_equalprg;
    pub use up::reovim_upcall_opt_or_c_get_fileformat as c_get_fileformat;
    pub use up::reovim_upcall_opt_or_c_get_findfunc as c_get_findfunc;
    pub use up::reovim_upcall_opt_or_c_get_flp_value as c_get_flp_value;
    pub use up::reovim_upcall_opt_or_c_get_option as c_get_option;
    pub use up::reovim_upcall_opt_or_c_get_option_sctx as c_get_option_sctx;
    pub use up::reovim_upcall_opt_or_c_get_option_value as c_get_option_value;
    pub use up::reovim_upcall_opt_or_c_get_scrolloff_value as c_get_scrolloff_value;
    pub use up::reovim_upcall_opt_or_c_get_showbreak_value as c_get_showbreak_value;
    pub use up::reovim_upcall_opt_or_c_get_sidescrolloff_value as c_get_sidescrolloff_value;
    pub use up::reovim_upcall_opt_or_c_get_ve_flags as c_get_ve_flags;
    pub use up::reovim_upcall_opt_or_c_is_option_hidden as c_is_option_hidden;
    pub use up::reovim_upcall_opt_or_c_is_tty_option as c_is_tty_option;
    pub use up::reovim_upcall_opt_or_c_option_has_type as c_option_has_type;
    pub use up::reovim_upcall_opt_or_c_option_set_callback_func as c_option_set_callback_func;
    pub use up::reovim_upcall_opt_or_c_optval_free as c_optval_free;
    pub use up::reovim_upcall_opt_or_c_reset_modifiable as c_reset_modifiable;
    pub use up::reovim_upcall_opt_or_c_set_fileformat as c_set_fileformat;
    pub use up::reovim_upcall_opt_or_c_set_helplang_default as c_set_helplang_default;
    pub use up::reovim_upcall_opt_or_c_set_init_1 as c_set_init_1;
    pub use up::reovim_upcall_opt_or_c_set_init_2 as c_set_init_2;
    pub use up::reovim_upcall_opt_or_c_set_init_3 as c_set_init_3;
    pub use up::reovim_upcall_opt_or_c_set_option_direct as c_set_option_direct;
    pub use up::reovim_upcall_opt_or_c_set_option_value as c_set_option_value;
    pub use up::reovim_upcall_opt_or_c_set_option_value_give_err as c_set_option_value_give_err;
    pub use up::reovim_upcall_opt_or_c_set_options_bin as c_set_options_bin;
    pub use up::reovim_upcall_opt_or_c_shortmess as c_shortmess;
    pub use up::reovim_upcall_opt_or_c_skip_to_option_part as c_skip_to_option_part;
    pub use up::reovim_upcall_opt_or_c_was_set_insecurely as c_was_set_insecurely;
}

pub mod retired {
    use super::*;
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
    pub use up::reovim_upcall_opt_ret_aborting as aborting;
    pub use up::reovim_upcall_opt_ret_backslash_halve_save as backslash_halve_save;
    pub use up::reovim_upcall_opt_ret_call_func_retlist as call_func_retlist;
    pub use up::reovim_upcall_opt_ret_call_func_retstr as call_func_retstr;
    pub use up::reovim_upcall_opt_ret_cmdline_clipboard_provider as cmdline_clipboard_provider;
    pub use up::reovim_upcall_opt_ret_cmdline_color_error as cmdline_color_error;
    pub use up::reovim_upcall_opt_ret_cmdline_error_beep as cmdline_error_beep;
    pub use up::reovim_upcall_opt_ret_cmdline_expression_parser_init as cmdline_expression_parser_init;
    pub use up::reovim_upcall_opt_ret_cmdline_external_ui as cmdline_external_ui;
    pub use up::reovim_upcall_opt_ret_cmdline_ui_position as cmdline_ui_position;
    pub use up::reovim_upcall_opt_ret_completion_beep as completion_beep;
    pub use up::reovim_upcall_opt_ret_completion_external_wildmenu as completion_external_wildmenu;
    pub use up::reovim_upcall_opt_ret_completion_lua_names as completion_lua_names;
    pub use up::reovim_upcall_opt_ret_completion_no_match as completion_no_match;
    pub use up::reovim_upcall_opt_ret_completion_type_error as completion_type_error;
    pub use up::reovim_upcall_opt_ret_error_message as error_message;
    pub use up::reovim_upcall_opt_ret_excmd_get_argt as excmd_get_argt;
    pub use up::reovim_upcall_opt_ret_excmd_get_cmdidx as excmd_get_cmdidx;
    pub use up::reovim_upcall_opt_ret_execute_cmd as execute_cmd;
    pub use up::reovim_upcall_opt_ret_expand_argopt as expand_argopt;
    pub use up::reovim_upcall_opt_ret_expand_env_save_opt as expand_env_save_opt;
    pub use up::reovim_upcall_opt_ret_expand_environment as expand_environment;
    pub use up::reovim_upcall_opt_ret_expand_findfunc as expand_findfunc;
    pub use up::reovim_upcall_opt_ret_expand_tags as expand_tags;
    pub use up::reovim_upcall_opt_ret_expand_wildcards as expand_wildcards;
    pub use up::reovim_upcall_opt_ret_expand_wildcards_eval as expand_wildcards_eval;
    pub use up::reovim_upcall_opt_ret_find_help_tags as find_help_tags;
    pub use up::reovim_upcall_opt_ret_get_echo_hl_id as get_echo_hl_id;
    pub unsafe extern "C" fn get_fileformat_name(context: *mut c_void, index: i32) -> *mut u8 {
        // SAFETY: Caller passes a valid `expand_T` pointer on the main thread.
        unsafe { up::reovim_upcall_opt_ret_get_fileformat_name(context, index) }
    }
    pub use up::reovim_upcall_opt_ret_init_window_config as init_window_config;
    pub use up::reovim_upcall_opt_ret_last_search_pattern as last_search_pattern;
    pub use up::reovim_upcall_opt_ret_last_search_pattern_len as last_search_pattern_len;
    pub use up::reovim_upcall_opt_ret_last_set_msg as last_set_msg;
    pub use up::reovim_upcall_opt_ret_match_user as match_user;
    pub use up::reovim_upcall_opt_ret_ptr2cells as ptr2cells;
    pub use up::reovim_upcall_opt_ret_pum_display as pum_display;
    pub unsafe extern "C" fn rem_backslash(a0: *const u8) -> bool {
        // SAFETY: Caller passes a valid NUL-terminated string pointer.
        unsafe { up::reovim_upcall_opt_ret_rem_backslash(a0) }
    }
    pub use up::reovim_upcall_opt_ret_sb_text_start_cmdline as sb_text_start_cmdline;
    pub use up::reovim_upcall_opt_ret_set_context_for_expression as set_context_for_expression;
    pub use up::reovim_upcall_opt_ret_set_context_in_autocmd as set_context_in_autocmd;
    pub use up::reovim_upcall_opt_ret_skip_cmd_arg as skip_cmd_arg;
    pub use up::reovim_upcall_opt_ret_transchar as transchar;
    pub use up::reovim_upcall_opt_ret_translate as translate;
    pub use up::reovim_upcall_opt_ret_u_undo_and_forget as u_undo_and_forget;
    pub use up::reovim_upcall_opt_ret_undo_cmdmod as undo_cmdmod;
    pub use up::reovim_upcall_opt_ret_vim_isprintc as vim_isprintc;
    pub use up::reovim_upcall_opt_ret_vim_iswordc as vim_iswordc;
    pub use up::reovim_upcall_opt_ret_vim_strsize as vim_strsize;
    pub use up::reovim_upcall_opt_ret_viml_parser_destroy as viml_parser_destroy;
    pub use up::reovim_upcall_opt_ret_viml_pexpr_free_ast as viml_pexpr_free_ast;
    pub use up::reovim_upcall_opt_ret_viml_pexpr_parse as viml_pexpr_parse;
    pub unsafe extern "C" fn xmalloc(a0: usize) -> *mut u8 {
        // SAFETY: Allocates `a0` bytes via the editor allocator.
        unsafe { up::reovim_upcall_opt_ret_xmalloc(a0) }
    }
}
