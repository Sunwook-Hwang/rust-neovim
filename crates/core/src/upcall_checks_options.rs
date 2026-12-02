//! Compile-time signature verification for `reovim-options` link-time downcalls.

use core::ffi::c_void;
use reovim_options::upcall_exports as defs;
use reovim_state::options_facade::*;
use reovim_state::script::api_object::{ApiError, ApiObject};
use reovim_state::upcalls_options as decls;
use reovim_state::value::abi_types::PopupItem;

macro_rules! check_upcall_opt {
    ($name:ident, ($($arg:ty),* $(,)?) $(-> $ret:ty)?) => {
        const _: () = {
            let _: unsafe extern "C-unwind" fn($($arg),*) $(-> $ret)? = decls::$name;
            let _: unsafe extern "C-unwind" fn($($arg),*) $(-> $ret)? = defs::$name;
        };
    };
}

check_upcall_opt!(reovim_upcall_opt_copy_option_part, (*mut *mut u8, *mut u8, usize, *mut u8) -> usize);
check_upcall_opt!(reovim_upcall_opt_dump_set_option_copy_stats, ());
check_upcall_opt!(reovim_upcall_opt_free_option, (*const c_void, *mut u8));
check_upcall_opt!(reovim_upcall_opt_lc_reovim_check_blending, (*mut c_void));
check_upcall_opt!(reovim_upcall_opt_lc_reovim_get_bkc_flags, (*mut c_void) -> u32);
check_upcall_opt!(reovim_upcall_opt_lc_reovim_get_sidescrolloff_value, (*mut c_void) -> i64);
check_upcall_opt!(reovim_upcall_opt_lc_reovim_get_ve_flags, (*mut c_void) -> u32);
check_upcall_opt!(reovim_upcall_opt_lc_reovim_option_was_set, (i32) -> bool);
check_upcall_opt!(reovim_upcall_opt_lc_reovim_reset_option_was_set, (i32));
check_upcall_opt!(
    reovim_upcall_opt_lc_reovim_set_iminsert_global,
    (*mut c_void)
);
check_upcall_opt!(
    reovim_upcall_opt_lc_reovim_win_copy_options,
    (*mut c_void, *mut c_void)
);
check_upcall_opt!(reovim_upcall_opt_lc_set_init_tablocal, ());
check_upcall_opt!(reovim_upcall_opt_lk_find, (*const u8, usize) -> i32);
check_upcall_opt!(reovim_upcall_opt_lk_reovim_find_option, (*const u8) -> i32);
check_upcall_opt!(reovim_upcall_opt_magic_isset, () -> bool);
check_upcall_opt!(reovim_upcall_opt_or_c_buf_copy_options, (*mut c_void, i32));
check_upcall_opt!(reovim_upcall_opt_or_c_csh_like_shell, () -> i32);
check_upcall_opt!(
    reovim_upcall_opt_or_c_didset_window_options,
    (*mut c_void, bool)
);
check_upcall_opt!(reovim_upcall_opt_or_c_fish_like_shell, () -> bool);
check_upcall_opt!(reovim_upcall_opt_or_c_free_all_options, ());
check_upcall_opt!(reovim_upcall_opt_or_c_get_equalprg, () -> *mut u8);
check_upcall_opt!(reovim_upcall_opt_or_c_get_fileformat, (*const c_void) -> i32);
check_upcall_opt!(reovim_upcall_opt_or_c_get_findfunc, () -> *mut u8);
check_upcall_opt!(reovim_upcall_opt_or_c_get_flp_value, (*mut c_void) -> *mut u8);
check_upcall_opt!(reovim_upcall_opt_or_c_get_option, (i32) -> *mut c_void);
check_upcall_opt!(reovim_upcall_opt_or_c_get_option_sctx, (i32) -> *mut OptionContext);
check_upcall_opt!(reovim_upcall_opt_or_c_get_option_value, (i32, i32) -> OptionValue);
check_upcall_opt!(reovim_upcall_opt_or_c_get_scrolloff_value, (*mut c_void) -> i64);
check_upcall_opt!(reovim_upcall_opt_or_c_get_showbreak_value, (*mut c_void) -> *mut u8);
check_upcall_opt!(reovim_upcall_opt_or_c_get_sidescrolloff_value, (*mut c_void) -> i64);
check_upcall_opt!(reovim_upcall_opt_or_c_get_ve_flags, (*mut c_void) -> u32);
check_upcall_opt!(reovim_upcall_opt_or_c_is_option_hidden, (i32) -> bool);
check_upcall_opt!(reovim_upcall_opt_or_c_is_tty_option, (*const u8) -> bool);
check_upcall_opt!(reovim_upcall_opt_or_c_option_has_type, (i32, i32) -> bool);
check_upcall_opt!(reovim_upcall_opt_or_c_option_set_callback_func, (*mut u8, *mut crate::value::Callback) -> i32);
check_upcall_opt!(reovim_upcall_opt_or_c_optval_free, (OptionValue));
check_upcall_opt!(reovim_upcall_opt_or_c_reset_modifiable, ());
check_upcall_opt!(reovim_upcall_opt_or_c_set_fileformat, (i32, i32));
check_upcall_opt!(reovim_upcall_opt_or_c_set_helplang_default, (*const u8));
check_upcall_opt!(reovim_upcall_opt_or_c_set_init_1, (bool));
check_upcall_opt!(reovim_upcall_opt_or_c_set_init_2, (bool));
check_upcall_opt!(reovim_upcall_opt_or_c_set_init_3, ());
check_upcall_opt!(
    reovim_upcall_opt_or_c_set_option_direct,
    (i32, OptionValue, i32, i32)
);
check_upcall_opt!(reovim_upcall_opt_or_c_set_option_value, (i32, OptionValue, i32) -> *const u8);
check_upcall_opt!(
    reovim_upcall_opt_or_c_set_option_value_give_err,
    (i32, OptionValue, i32)
);
check_upcall_opt!(reovim_upcall_opt_or_c_set_options_bin, (i32, i32, i32));
check_upcall_opt!(reovim_upcall_opt_or_c_shortmess, (i32) -> bool);
check_upcall_opt!(reovim_upcall_opt_or_c_skip_to_option_part, (*const u8) -> *mut u8);
check_upcall_opt!(reovim_upcall_opt_or_c_was_set_insecurely, (*mut c_void, i32, i32) -> i32);
check_upcall_opt!(reovim_upcall_opt_option_variable, (*const c_void, i32, i32) -> *mut c_void);
check_upcall_opt!(reovim_upcall_opt_reovim_ExpandOldSetting, (*mut i32, *mut *mut *mut u8, *const c_void) -> i32);
check_upcall_opt!(reovim_upcall_opt_reovim_ExpandSettingSubtract, (*mut c_void, *mut c_void, *mut i32, *mut *mut *mut u8, *const c_void) -> i32);
check_upcall_opt!(reovim_upcall_opt_reovim_ExpandStringSetting, (*mut c_void, *mut c_void, *mut i32, *mut *mut *mut u8, *const c_void) -> i32);
check_upcall_opt!(
    reovim_upcall_opt_reovim_buf_copy_options,
    (*mut c_void, i32, *const c_void)
);
check_upcall_opt!(reovim_upcall_opt_reovim_can_bs, (i32, *const c_void) -> bool);
check_upcall_opt!(
    reovim_upcall_opt_reovim_check_buf_options,
    (*mut c_void, *const c_void)
);
check_upcall_opt!(reovim_upcall_opt_reovim_check_chars_options, (*const c_void) -> *const u8);
check_upcall_opt!(reovim_upcall_opt_reovim_check_stl_option, (*const u8, *const c_void) -> *const u8);
check_upcall_opt!(
    reovim_upcall_opt_reovim_clear_string_option,
    (*mut *mut u8, *const c_void)
);
check_upcall_opt!(
    reovim_upcall_opt_reovim_clear_winopt,
    (*mut c_void, *const c_void)
);
check_upcall_opt!(reovim_upcall_opt_reovim_copy_option_part, (*mut *mut u8, *mut u8, usize, *mut u8, *const c_void) -> usize);
check_upcall_opt!(
    reovim_upcall_opt_reovim_copy_winopt,
    (*mut c_void, *mut c_void, *const c_void)
);
check_upcall_opt!(reovim_upcall_opt_reovim_default_fileformat, (*const c_void) -> i32);
check_upcall_opt!(reovim_upcall_opt_reovim_did_set_cedit, (*mut OptionSet, *const c_void) -> *const u8);
check_upcall_opt!(reovim_upcall_opt_reovim_do_set, (*mut u8, i32, *const c_void) -> i32);
check_upcall_opt!(reovim_upcall_opt_reovim_find_option_end, (*const u8, *mut i32, *const c_void) -> *const u8);
check_upcall_opt!(reovim_upcall_opt_reovim_get_all_vimoptions, (*mut c_void, *const c_void) -> crate::script::api_object::ApiDict);
check_upcall_opt!(reovim_upcall_opt_reovim_get_fileformat, (*const c_void, *const c_void) -> i32);
check_upcall_opt!(reovim_upcall_opt_reovim_get_fileformat_force, (*const c_void, *const c_void, *const c_void) -> i32);
check_upcall_opt!(reovim_upcall_opt_reovim_get_findfunc, (*const c_void) -> *mut u8);
check_upcall_opt!(reovim_upcall_opt_reovim_get_option_default, (i32, i32, *const c_void) -> OptionValue);
check_upcall_opt!(reovim_upcall_opt_reovim_get_option_value, (i32, i32, *const c_void) -> OptionValue);
check_upcall_opt!(reovim_upcall_opt_reovim_get_option_value_for, (i32, i32, i32, *mut c_void, *mut crate::script::api_object::ApiError, *const c_void) -> OptionValue);
check_upcall_opt!(reovim_upcall_opt_reovim_get_scrolloff_value, (*mut c_void, *const c_void) -> i64);
check_upcall_opt!(reovim_upcall_opt_reovim_get_showbreak_value, (*mut c_void, *const c_void) -> *mut u8);
check_upcall_opt!(reovim_upcall_opt_reovim_get_tty_option, (*const u8, *const c_void) -> OptionValue);
check_upcall_opt!(reovim_upcall_opt_reovim_get_vimoption, (OptionString, i32, *mut c_void, *mut c_void, *mut c_void, *mut crate::script::api_object::ApiError, *const c_void) -> crate::script::api_object::ApiDict);
check_upcall_opt!(reovim_upcall_opt_reovim_get_winbuf_options, (i32, *const c_void) -> *mut crate::value::Dict);
check_upcall_opt!(reovim_upcall_opt_reovim_magic_isset, (*const c_void) -> bool);
check_upcall_opt!(reovim_upcall_opt_reovim_makefoldset, (*mut c_void, *const c_void) -> i32);
check_upcall_opt!(reovim_upcall_opt_reovim_makeset, (*mut c_void, i32, i32, *const c_void) -> i32);
check_upcall_opt!(reovim_upcall_opt_reovim_object_as_optval, (crate::script::api_object::ApiObject, *mut bool, *const c_void) -> OptionValue);
check_upcall_opt!(reovim_upcall_opt_reovim_option_has_scope, (i32, i32, *const c_void) -> bool);
check_upcall_opt!(reovim_upcall_opt_reovim_option_set_callback_func, (*mut u8, *mut crate::value::Callback, *const c_void) -> i32);
check_upcall_opt!(reovim_upcall_opt_reovim_optval_as_object, (OptionValue, *const c_void) -> crate::script::api_object::ApiObject);
check_upcall_opt!(
    reovim_upcall_opt_reovim_optval_free,
    (OptionValue, *const c_void)
);
check_upcall_opt!(reovim_upcall_opt_reovim_parse_winhl_opt, (*const u8, *mut c_void, *const c_void) -> bool);
check_upcall_opt!(
    reovim_upcall_opt_reovim_set_fileformat,
    (i32, i32, *const c_void)
);
check_upcall_opt!(
    reovim_upcall_opt_reovim_set_option_direct,
    (i32, OptionValue, i32, i32, *const c_void)
);
check_upcall_opt!(
    reovim_upcall_opt_reovim_set_option_direct_for,
    (i32, OptionValue, i32, i32, i32, *mut c_void, *const c_void)
);
check_upcall_opt!(reovim_upcall_opt_reovim_set_option_value, (i32, OptionValue, i32, *const c_void) -> *const u8);
check_upcall_opt!(
    reovim_upcall_opt_reovim_set_option_value_for,
    (
        *const u8,
        i32,
        OptionValue,
        i32,
        i32,
        *mut c_void,
        *mut crate::script::api_object::ApiError,
        *const c_void
    )
);
check_upcall_opt!(
    reovim_upcall_opt_reovim_set_option_value_give_err,
    (i32, OptionValue, i32, *const c_void)
);
check_upcall_opt!(reovim_upcall_opt_reovim_set_option_value_handle_tty, (*const u8, i32, OptionValue, i32, *const c_void) -> *const u8);
check_upcall_opt!(
    reovim_upcall_opt_reovim_set_options_bin,
    (i32, i32, i32, *const c_void)
);
check_upcall_opt!(reovim_upcall_opt_reovim_set_tty_option, (*const u8, *mut u8, *const c_void) -> bool);
check_upcall_opt!(reovim_upcall_opt_reovim_shortmess, (i32, *const c_void) -> bool);
check_upcall_opt!(reovim_upcall_opt_reovim_skip_to_option_part, (*const u8, *const c_void) -> *mut u8);
check_upcall_opt!(reovim_upcall_opt_reovim_ui_refresh_options, (*const c_void));
check_upcall_opt!(reovim_upcall_opt_reovim_valid_name, (*const u8, *const u8, *const c_void) -> bool);
check_upcall_opt!(reovim_upcall_opt_reovim_was_set_insecurely, (*mut c_void, i32, i32, *const c_void) -> i32);
check_upcall_opt!(reovim_upcall_opt_ret_aborting, () -> bool);
check_upcall_opt!(reovim_upcall_opt_ret_backslash_halve_save, (*const u8) -> *mut u8);
check_upcall_opt!(reovim_upcall_opt_ret_call_func_retlist, (*const u8, i32, *mut crate::value::Value) -> *mut c_void);
check_upcall_opt!(reovim_upcall_opt_ret_call_func_retstr, (*const u8, i32, *mut crate::value::Value) -> *mut c_void);
check_upcall_opt!(reovim_upcall_opt_ret_cmdline_clipboard_provider, () -> bool);
check_upcall_opt!(
    reovim_upcall_opt_ret_cmdline_color_error,
    (i32, i32, i64, i64, i64, i32, *const u8)
);
check_upcall_opt!(reovim_upcall_opt_ret_cmdline_error_beep, ());
check_upcall_opt!(
    reovim_upcall_opt_ret_cmdline_expression_parser_init,
    (*mut c_void, *mut c_void, *mut c_void)
);
check_upcall_opt!(reovim_upcall_opt_ret_cmdline_external_ui, () -> bool);
check_upcall_opt!(reovim_upcall_opt_ret_cmdline_ui_position, (i32, i32));
check_upcall_opt!(reovim_upcall_opt_ret_completion_beep, ());
check_upcall_opt!(reovim_upcall_opt_ret_completion_external_wildmenu, () -> bool);
check_upcall_opt!(reovim_upcall_opt_ret_completion_lua_names, (i32, *const u8, *mut ApiError) -> ApiObject);
check_upcall_opt!(reovim_upcall_opt_ret_completion_no_match, (*const u8));
check_upcall_opt!(reovim_upcall_opt_ret_completion_type_error, (*const u8));
check_upcall_opt!(reovim_upcall_opt_ret_error_message, (*const u8));
check_upcall_opt!(reovim_upcall_opt_ret_excmd_get_argt, (i32) -> u32);
check_upcall_opt!(reovim_upcall_opt_ret_excmd_get_cmdidx, (*const u8, usize) -> i32);
check_upcall_opt!(reovim_upcall_opt_ret_execute_cmd, (*mut c_void, *mut c_void, bool) -> i32);
check_upcall_opt!(reovim_upcall_opt_ret_expand_argopt, (*mut u8, *mut c_void, *mut crate::value::abi_types::Match, *mut *mut *mut u8, *mut i32) -> i32);
check_upcall_opt!(reovim_upcall_opt_ret_expand_env_save_opt, (*mut u8, bool) -> *mut u8);
check_upcall_opt!(
    reovim_upcall_opt_ret_expand_environment,
    (*const u8, *mut u8, usize, bool, bool, *const u8)
);
check_upcall_opt!(reovim_upcall_opt_ret_expand_findfunc, (*mut u8, *mut *mut *mut u8, *mut i32) -> i32);
check_upcall_opt!(reovim_upcall_opt_ret_expand_tags, (bool, *mut u8, *mut i32, *mut *mut *mut u8) -> i32);
check_upcall_opt!(reovim_upcall_opt_ret_expand_wildcards, (i32, *mut *mut u8, *mut i32, *mut *mut *mut u8, i32) -> i32);
check_upcall_opt!(reovim_upcall_opt_ret_expand_wildcards_eval, (*mut *mut u8, *mut i32, *mut *mut *mut u8, i32) -> i32);
check_upcall_opt!(reovim_upcall_opt_ret_find_help_tags, (*const u8, *mut i32, *mut *mut *mut u8, bool) -> i32);
check_upcall_opt!(reovim_upcall_opt_ret_get_echo_hl_id, () -> i32);
check_upcall_opt!(reovim_upcall_opt_ret_get_fileformat_name, (*mut c_void, i32) -> *mut u8);
check_upcall_opt!(reovim_upcall_opt_ret_init_window_config, (*mut c_void));
check_upcall_opt!(reovim_upcall_opt_ret_last_search_pattern, () -> *mut u8);
check_upcall_opt!(reovim_upcall_opt_ret_last_search_pattern_len, () -> usize);
check_upcall_opt!(reovim_upcall_opt_ret_last_set_msg, (OptionContext));
check_upcall_opt!(reovim_upcall_opt_ret_match_user, (*mut u8) -> i32);
check_upcall_opt!(reovim_upcall_opt_ret_ptr2cells, (*const u8) -> i32);
check_upcall_opt!(
    reovim_upcall_opt_ret_pum_display,
    (*mut PopupItem, i32, i32, bool, i32)
);
check_upcall_opt!(reovim_upcall_opt_ret_rem_backslash, (*const u8) -> bool);
check_upcall_opt!(reovim_upcall_opt_ret_sb_text_start_cmdline, ());
check_upcall_opt!(
    reovim_upcall_opt_ret_set_context_for_expression,
    (*mut c_void, *const u8, i32)
);
check_upcall_opt!(reovim_upcall_opt_ret_set_context_in_autocmd, (*mut c_void, *mut u8, bool) -> *mut u8);
check_upcall_opt!(reovim_upcall_opt_ret_skip_cmd_arg, (*mut u8, bool) -> *mut u8);
check_upcall_opt!(reovim_upcall_opt_ret_transchar, (i32) -> *mut u8);
check_upcall_opt!(reovim_upcall_opt_ret_translate, (*const u8) -> *const u8);
check_upcall_opt!(reovim_upcall_opt_ret_u_undo_and_forget, (i32, bool) -> bool);
check_upcall_opt!(reovim_upcall_opt_ret_undo_cmdmod, (*mut c_void));
check_upcall_opt!(reovim_upcall_opt_ret_vim_isprintc, (i32) -> bool);
check_upcall_opt!(reovim_upcall_opt_ret_vim_iswordc, (i32) -> bool);
check_upcall_opt!(reovim_upcall_opt_ret_vim_strsize, (*const u8) -> i32);
check_upcall_opt!(reovim_upcall_opt_ret_viml_parser_destroy, (*mut c_void));
check_upcall_opt!(
    reovim_upcall_opt_ret_viml_pexpr_free_ast,
    (crate::value::abi_types::CommandExprAst)
);
check_upcall_opt!(reovim_upcall_opt_ret_viml_pexpr_parse, (*mut c_void, i32) -> crate::value::abi_types::CommandExprAst);
check_upcall_opt!(reovim_upcall_opt_ret_xmalloc, (usize) -> *mut u8);
check_upcall_opt!(reovim_upcall_opt_set_option_value, (i32, OptionValue, i32) -> *const u8);
check_upcall_opt!(reovim_upcall_opt_st_free_string_option, (*mut u8));
check_upcall_opt!(reovim_upcall_opt_st_reovim_free_string_option, (*mut u8));
check_upcall_opt!(reovim_upcall_opt_vimrc_found, (*mut u8, *mut u8));
#[cfg(feature = "steel")]
check_upcall_opt!(reovim_upcall_opt_get_option_value_borrowed, (i32, i32, *const c_void) -> OptionValue);
check_upcall_opt!(reovim_upcall_opt_p_vfile_ptr, () -> *mut *mut u8);
