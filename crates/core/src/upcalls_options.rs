//! Link-time downcalls into the parallel sibling crate `reovim-options`.
//!
//! Compile-time signature verification lives in `crates/core/src/upcall_checks_options.rs`.

#![allow(dead_code, improper_ctypes)]

use crate::options_facade::*;
use crate::script::api_object::{ApiError, ApiObject};
use crate::value::abi_types::PopupItem;
use core::ffi::c_void;

#[allow(clashing_extern_declarations)]
unsafe extern "C-unwind" {
    pub fn reovim_upcall_opt_copy_option_part(
        option: *mut *mut u8,
        buffer: *mut u8,
        capacity: usize,
        separators: *mut u8,
    ) -> usize;
    pub fn reovim_upcall_opt_dump_set_option_copy_stats();
    pub fn reovim_upcall_opt_free_option(h: *const c_void, value: *mut u8);
    pub fn reovim_upcall_opt_lc_reovim_check_blending(window: *mut c_void);
    pub fn reovim_upcall_opt_lc_reovim_get_bkc_flags(buffer: *mut c_void) -> u32;
    pub fn reovim_upcall_opt_lc_reovim_get_sidescrolloff_value(window: *mut c_void) -> i64;
    pub fn reovim_upcall_opt_lc_reovim_get_ve_flags(window: *mut c_void) -> u32;
    pub fn reovim_upcall_opt_lc_reovim_option_was_set(index: i32) -> bool;
    pub fn reovim_upcall_opt_lc_reovim_reset_option_was_set(index: i32);
    pub fn reovim_upcall_opt_lc_reovim_set_iminsert_global(buffer: *mut c_void);
    pub fn reovim_upcall_opt_lc_reovim_win_copy_options(from: *mut c_void, o: *mut c_void);
    pub fn reovim_upcall_opt_lc_set_init_tablocal();
    pub fn reovim_upcall_opt_lk_find(ptr: *const u8, len: usize) -> i32;
    pub fn reovim_upcall_opt_lk_reovim_find_option(name: *const u8) -> i32;
    pub fn reovim_upcall_opt_magic_isset() -> bool;
    pub fn reovim_upcall_opt_or_c_buf_copy_options(buffer: *mut c_void, flags: i32);
    pub fn reovim_upcall_opt_or_c_csh_like_shell() -> i32;
    pub fn reovim_upcall_opt_or_c_didset_window_options(window: *mut c_void, valid_cursor: bool);
    pub fn reovim_upcall_opt_or_c_fish_like_shell() -> bool;
    pub fn reovim_upcall_opt_or_c_free_all_options();
    pub fn reovim_upcall_opt_or_c_get_equalprg() -> *mut u8;
    pub fn reovim_upcall_opt_or_c_get_fileformat(buffer: *const c_void) -> i32;
    pub fn reovim_upcall_opt_or_c_get_findfunc() -> *mut u8;
    pub fn reovim_upcall_opt_or_c_get_flp_value(buffer: *mut c_void) -> *mut u8;
    pub fn reovim_upcall_opt_or_c_get_option(index: i32) -> *mut c_void;
    pub fn reovim_upcall_opt_or_c_get_option_sctx(index: i32) -> *mut OptionContext;
    pub fn reovim_upcall_opt_or_c_get_option_value(index: i32, flags: i32) -> OptionValue;
    pub fn reovim_upcall_opt_or_c_get_scrolloff_value(window: *mut c_void) -> i64;
    pub fn reovim_upcall_opt_or_c_get_showbreak_value(window: *mut c_void) -> *mut u8;
    pub fn reovim_upcall_opt_or_c_get_sidescrolloff_value(window: *mut c_void) -> i64;
    pub fn reovim_upcall_opt_or_c_get_ve_flags(window: *mut c_void) -> u32;
    pub fn reovim_upcall_opt_or_c_is_option_hidden(index: i32) -> bool;
    pub fn reovim_upcall_opt_or_c_is_tty_option(name: *const u8) -> bool;
    pub fn reovim_upcall_opt_or_c_option_has_type(index: i32, kind: i32) -> bool;
    pub fn reovim_upcall_opt_or_c_option_set_callback_func(
        value: *mut u8,
        callback: *mut crate::value::Callback,
    ) -> i32;
    pub fn reovim_upcall_opt_or_c_optval_free(value: OptionValue);
    pub fn reovim_upcall_opt_or_c_reset_modifiable();
    pub fn reovim_upcall_opt_or_c_set_fileformat(style: i32, flags: i32);
    pub fn reovim_upcall_opt_or_c_set_helplang_default(language: *const u8);
    pub fn reovim_upcall_opt_or_c_set_init_1(clean: bool);
    pub fn reovim_upcall_opt_or_c_set_init_2(headless: bool);
    pub fn reovim_upcall_opt_or_c_set_init_3();
    pub fn reovim_upcall_opt_or_c_set_option_direct(
        index: i32,
        value: OptionValue,
        flags: i32,
        script_id: i32,
    );
    pub fn reovim_upcall_opt_or_c_set_option_value(
        index: i32,
        value: OptionValue,
        flags: i32,
    ) -> *const u8;
    pub fn reovim_upcall_opt_or_c_set_option_value_give_err(
        index: i32,
        value: OptionValue,
        flags: i32,
    );
    pub fn reovim_upcall_opt_or_c_set_options_bin(old: i32, new: i32, flags: i32);
    pub fn reovim_upcall_opt_or_c_shortmess(character: i32) -> bool;
    pub fn reovim_upcall_opt_or_c_skip_to_option_part(value: *const u8) -> *mut u8;
    pub fn reovim_upcall_opt_or_c_was_set_insecurely(
        window: *mut c_void,
        index: i32,
        flags: i32,
    ) -> i32;
    pub fn reovim_upcall_opt_option_variable(
        h: *const c_void,
        index: i32,
        flags: i32,
    ) -> *mut c_void;
    pub fn reovim_upcall_opt_reovim_ExpandOldSetting(
        count: *mut i32,
        atches: *mut *mut *mut u8,
        host: *const c_void,
    ) -> i32;
    pub fn reovim_upcall_opt_reovim_ExpandSettingSubtract(
        context: *mut c_void,
        regex: *mut c_void,
        count: *mut i32,
        atches: *mut *mut *mut u8,
        host: *const c_void,
    ) -> i32;
    pub fn reovim_upcall_opt_reovim_ExpandStringSetting(
        context: *mut c_void,
        regex: *mut c_void,
        count: *mut i32,
        atches: *mut *mut *mut u8,
        host: *const c_void,
    ) -> i32;
    pub fn reovim_upcall_opt_reovim_buf_copy_options(
        buffer: *mut c_void,
        flags: i32,
        host: *const c_void,
    );
    pub fn reovim_upcall_opt_reovim_can_bs(kind: i32, host: *const c_void) -> bool;
    pub fn reovim_upcall_opt_reovim_check_buf_options(buffer: *mut c_void, host: *const c_void);
    pub fn reovim_upcall_opt_reovim_check_chars_options(host: *const c_void) -> *const u8;
    pub fn reovim_upcall_opt_reovim_check_stl_option(
        value: *const u8,
        host: *const c_void,
    ) -> *const u8;
    pub fn reovim_upcall_opt_reovim_clear_string_option(value: *mut *mut u8, host: *const c_void);
    pub fn reovim_upcall_opt_reovim_clear_winopt(options: *mut c_void, host: *const c_void);
    pub fn reovim_upcall_opt_reovim_copy_option_part(
        option: *mut *mut u8,
        buffer: *mut u8,
        capacity: usize,
        separators: *mut u8,
        host: *const c_void,
    ) -> usize;
    pub fn reovim_upcall_opt_reovim_copy_winopt(
        from: *mut c_void,
        o: *mut c_void,
        host: *const c_void,
    );
    pub fn reovim_upcall_opt_reovim_default_fileformat(host: *const c_void) -> i32;
    pub fn reovim_upcall_opt_reovim_did_set_cedit(
        _arguments: *mut OptionSet,
        host: *const c_void,
    ) -> *const u8;
    pub fn reovim_upcall_opt_reovim_do_set(
        argument: *mut u8,
        flags: i32,
        host: *const c_void,
    ) -> i32;
    pub fn reovim_upcall_opt_reovim_find_option_end(
        argument: *const u8,
        index: *mut i32,
        host: *const c_void,
    ) -> *const u8;
    pub fn reovim_upcall_opt_reovim_get_all_vimoptions(
        arena: *mut c_void,
        host: *const c_void,
    ) -> crate::script::api_object::ApiDict;
    pub fn reovim_upcall_opt_reovim_get_fileformat(
        buffer: *const c_void,
        host: *const c_void,
    ) -> i32;
    pub fn reovim_upcall_opt_reovim_get_fileformat_force(
        buffer: *const c_void,
        command: *const c_void,
        host: *const c_void,
    ) -> i32;
    pub fn reovim_upcall_opt_reovim_get_findfunc(host: *const c_void) -> *mut u8;
    pub fn reovim_upcall_opt_reovim_get_option_default(
        index: i32,
        flags: i32,
        host: *const c_void,
    ) -> OptionValue;
    pub fn reovim_upcall_opt_reovim_get_option_value(
        index: i32,
        flags: i32,
        host: *const c_void,
    ) -> OptionValue;
    pub fn reovim_upcall_opt_reovim_get_option_value_for(
        index: i32,
        flags: i32,
        scope: i32,
        from: *mut c_void,
        error: *mut crate::script::api_object::ApiError,
        host: *const c_void,
    ) -> OptionValue;
    pub fn reovim_upcall_opt_reovim_get_scrolloff_value(
        window: *mut c_void,
        host: *const c_void,
    ) -> i64;
    pub fn reovim_upcall_opt_reovim_get_showbreak_value(
        window: *mut c_void,
        host: *const c_void,
    ) -> *mut u8;
    pub fn reovim_upcall_opt_reovim_get_tty_option(
        name: *const u8,
        host: *const c_void,
    ) -> OptionValue;
    pub fn reovim_upcall_opt_reovim_get_vimoption(
        name: OptionString,
        flags: i32,
        buffer: *mut c_void,
        window: *mut c_void,
        arena: *mut c_void,
        error: *mut crate::script::api_object::ApiError,
        host: *const c_void,
    ) -> crate::script::api_object::ApiDict;
    pub fn reovim_upcall_opt_reovim_get_winbuf_options(
        buffer_options: i32,
        host: *const c_void,
    ) -> *mut crate::value::Dict;
    pub fn reovim_upcall_opt_reovim_magic_isset(host: *const c_void) -> bool;
    pub fn reovim_upcall_opt_reovim_makefoldset(stream: *mut c_void, host: *const c_void) -> i32;
    pub fn reovim_upcall_opt_reovim_makeset(
        stream: *mut c_void,
        flags: i32,
        local_only: i32,
        host: *const c_void,
    ) -> i32;
    pub fn reovim_upcall_opt_reovim_object_as_optval(
        value: crate::script::api_object::ApiObject,
        error: *mut bool,
        host: *const c_void,
    ) -> OptionValue;
    pub fn reovim_upcall_opt_reovim_option_has_scope(
        index: i32,
        scope: i32,
        host: *const c_void,
    ) -> bool;
    pub fn reovim_upcall_opt_reovim_option_set_callback_func(
        value: *mut u8,
        callback: *mut crate::value::Callback,
        host: *const c_void,
    ) -> i32;
    pub fn reovim_upcall_opt_reovim_optval_as_object(
        value: OptionValue,
        host: *const c_void,
    ) -> crate::script::api_object::ApiObject;
    pub fn reovim_upcall_opt_reovim_optval_free(value: OptionValue, host: *const c_void);
    pub fn reovim_upcall_opt_reovim_parse_winhl_opt(
        value: *const u8,
        window: *mut c_void,
        host: *const c_void,
    ) -> bool;
    pub fn reovim_upcall_opt_reovim_set_fileformat(style: i32, flags: i32, host: *const c_void);
    pub fn reovim_upcall_opt_reovim_set_option_direct(
        index: i32,
        value: OptionValue,
        flags: i32,
        script_id: i32,
        host: *const c_void,
    );
    pub fn reovim_upcall_opt_reovim_set_option_direct_for(
        index: i32,
        value: OptionValue,
        flags: i32,
        script_id: i32,
        scope: i32,
        from: *mut c_void,
        host: *const c_void,
    );
    pub fn reovim_upcall_opt_reovim_set_option_value(
        index: i32,
        value: OptionValue,
        flags: i32,
        host: *const c_void,
    ) -> *const u8;
    pub fn reovim_upcall_opt_reovim_set_option_value_for(
        name: *const u8,
        index: i32,
        value: OptionValue,
        flags: i32,
        scope: i32,
        from: *mut c_void,
        error: *mut crate::script::api_object::ApiError,
        host: *const c_void,
    );
    pub fn reovim_upcall_opt_reovim_set_option_value_give_err(
        index: i32,
        value: OptionValue,
        flags: i32,
        host: *const c_void,
    );
    pub fn reovim_upcall_opt_reovim_set_option_value_handle_tty(
        name: *const u8,
        index: i32,
        value: OptionValue,
        flags: i32,
        host: *const c_void,
    ) -> *const u8;
    pub fn reovim_upcall_opt_reovim_set_options_bin(
        old: i32,
        new: i32,
        flags: i32,
        host: *const c_void,
    );
    pub fn reovim_upcall_opt_reovim_set_tty_option(
        name: *const u8,
        value: *mut u8,
        host: *const c_void,
    ) -> bool;
    pub fn reovim_upcall_opt_reovim_shortmess(character: i32, host: *const c_void) -> bool;
    pub fn reovim_upcall_opt_reovim_skip_to_option_part(
        value: *const u8,
        host: *const c_void,
    ) -> *mut u8;
    pub fn reovim_upcall_opt_reovim_ui_refresh_options(host: *const c_void);
    pub fn reovim_upcall_opt_reovim_valid_name(
        value: *const u8,
        allowed: *const u8,
        host: *const c_void,
    ) -> bool;
    pub fn reovim_upcall_opt_reovim_was_set_insecurely(
        window: *mut c_void,
        index: i32,
        flags: i32,
        host: *const c_void,
    ) -> i32;
    pub fn reovim_upcall_opt_ret_aborting() -> bool;
    pub fn reovim_upcall_opt_ret_backslash_halve_save(a0: *const u8) -> *mut u8;
    pub fn reovim_upcall_opt_ret_call_func_retlist(
        a0: *const u8,
        a1: i32,
        a2: *mut crate::value::Value,
    ) -> *mut c_void;
    pub fn reovim_upcall_opt_ret_call_func_retstr(
        a0: *const u8,
        a1: i32,
        a2: *mut crate::value::Value,
    ) -> *mut c_void;
    pub fn reovim_upcall_opt_ret_cmdline_clipboard_provider() -> bool;
    pub fn reovim_upcall_opt_ret_cmdline_color_error(
        kind: i32,
        index: i32,
        start: i64,
        end: i64,
        previous: i64,
        length: i32,
        essage: *const u8,
    );
    pub fn reovim_upcall_opt_ret_cmdline_error_beep();
    pub fn reovim_upcall_opt_ret_cmdline_expression_parser_init(
        state: *mut c_void,
        cookie: *mut c_void,
        colors: *mut c_void,
    );
    pub fn reovim_upcall_opt_ret_cmdline_external_ui() -> bool;
    pub fn reovim_upcall_opt_ret_cmdline_ui_position(position: i32, level: i32);
    pub fn reovim_upcall_opt_ret_completion_beep();
    pub fn reovim_upcall_opt_ret_completion_external_wildmenu() -> bool;
    pub fn reovim_upcall_opt_ret_completion_lua_names(
        kind: i32,
        line: *const u8,
        error: *mut ApiError,
    ) -> ApiObject;
    pub fn reovim_upcall_opt_ret_completion_no_match(pattern: *const u8);
    pub fn reovim_upcall_opt_ret_completion_type_error(kind: *const u8);
    pub fn reovim_upcall_opt_ret_error_message(essage: *const u8);
    pub fn reovim_upcall_opt_ret_excmd_get_argt(a0: i32) -> u32;
    pub fn reovim_upcall_opt_ret_excmd_get_cmdidx(a0: *const u8, a1: usize) -> i32;
    pub fn reovim_upcall_opt_ret_execute_cmd(a0: *mut c_void, a1: *mut c_void, a2: bool) -> i32;
    pub fn reovim_upcall_opt_ret_expand_argopt(
        a0: *mut u8,
        a1: *mut c_void,
        a2: *mut crate::value::abi_types::Match,
        a3: *mut *mut *mut u8,
        a4: *mut i32,
    ) -> i32;
    pub fn reovim_upcall_opt_ret_expand_env_save_opt(a0: *mut u8, a1: bool) -> *mut u8;
    pub fn reovim_upcall_opt_ret_expand_environment(
        source: *const u8,
        out: *mut u8,
        capacity: usize,
        escape: bool,
        one: bool,
        start: *const u8,
    );
    pub fn reovim_upcall_opt_ret_expand_findfunc(
        a0: *mut u8,
        a1: *mut *mut *mut u8,
        a2: *mut i32,
    ) -> i32;
    pub fn reovim_upcall_opt_ret_expand_tags(
        a0: bool,
        a1: *mut u8,
        a2: *mut i32,
        a3: *mut *mut *mut u8,
    ) -> i32;
    pub fn reovim_upcall_opt_ret_expand_wildcards(
        a0: i32,
        a1: *mut *mut u8,
        a2: *mut i32,
        a3: *mut *mut *mut u8,
        a4: i32,
    ) -> i32;
    pub fn reovim_upcall_opt_ret_expand_wildcards_eval(
        a0: *mut *mut u8,
        a1: *mut i32,
        a2: *mut *mut *mut u8,
        a3: i32,
    ) -> i32;
    pub fn reovim_upcall_opt_ret_find_help_tags(
        a0: *const u8,
        a1: *mut i32,
        a2: *mut *mut *mut u8,
        a3: bool,
    ) -> i32;
    pub fn reovim_upcall_opt_ret_get_echo_hl_id() -> i32;
    pub fn reovim_upcall_opt_ret_get_fileformat_name(context: *mut c_void, index: i32) -> *mut u8;
    pub fn reovim_upcall_opt_ret_init_window_config(config: *mut c_void);
    pub fn reovim_upcall_opt_ret_last_search_pattern() -> *mut u8;
    pub fn reovim_upcall_opt_ret_last_search_pattern_len() -> usize;
    pub fn reovim_upcall_opt_ret_last_set_msg(a0: OptionContext);
    pub fn reovim_upcall_opt_ret_match_user(a0: *mut u8) -> i32;
    pub fn reovim_upcall_opt_ret_ptr2cells(a0: *const u8) -> i32;
    pub fn reovim_upcall_opt_ret_pum_display(
        a0: *mut PopupItem,
        a1: i32,
        a2: i32,
        a3: bool,
        a4: i32,
    );
    pub fn reovim_upcall_opt_ret_rem_backslash(a0: *const u8) -> bool;
    pub fn reovim_upcall_opt_ret_sb_text_start_cmdline();
    pub fn reovim_upcall_opt_ret_set_context_for_expression(
        a0: *mut c_void,
        a1: *const u8,
        a2: i32,
    );
    pub fn reovim_upcall_opt_ret_set_context_in_autocmd(
        a0: *mut c_void,
        a1: *mut u8,
        a2: bool,
    ) -> *mut u8;
    pub fn reovim_upcall_opt_ret_skip_cmd_arg(a0: *mut u8, a1: bool) -> *mut u8;
    pub fn reovim_upcall_opt_ret_transchar(a0: i32) -> *mut u8;
    pub fn reovim_upcall_opt_ret_translate(ext: *const u8) -> *const u8;
    pub fn reovim_upcall_opt_ret_u_undo_and_forget(a0: i32, a1: bool) -> bool;
    pub fn reovim_upcall_opt_ret_undo_cmdmod(a0: *mut c_void);
    pub fn reovim_upcall_opt_ret_vim_isprintc(a0: i32) -> bool;
    pub fn reovim_upcall_opt_ret_vim_iswordc(a0: i32) -> bool;
    pub fn reovim_upcall_opt_ret_vim_strsize(a0: *const u8) -> i32;
    pub fn reovim_upcall_opt_ret_viml_parser_destroy(a0: *mut c_void);
    pub fn reovim_upcall_opt_ret_viml_pexpr_free_ast(a0: crate::value::abi_types::CommandExprAst);
    pub fn reovim_upcall_opt_ret_viml_pexpr_parse(
        a0: *mut c_void,
        a1: i32,
    ) -> crate::value::abi_types::CommandExprAst;
    pub fn reovim_upcall_opt_ret_xmalloc(a0: usize) -> *mut u8;
    pub fn reovim_upcall_opt_set_option_value(
        index: i32,
        value: OptionValue,
        flags: i32,
    ) -> *const u8;
    pub fn reovim_upcall_opt_st_free_string_option(value: *mut u8);
    pub fn reovim_upcall_opt_st_reovim_free_string_option(value: *mut u8);
    pub fn reovim_upcall_opt_vimrc_found(filename: *mut u8, environment: *mut u8);
    #[cfg(feature = "steel")]
    pub fn reovim_upcall_opt_get_option_value_borrowed(
        index: i32,
        flags: i32,
        host: *const c_void,
    ) -> OptionValue;
    /// `&p_vfile` ('verbosefile'), which reovim-options defines.
    pub fn reovim_upcall_opt_p_vfile_ptr() -> *mut *mut u8;
}

/// Link stubs for `cargo test -p reovim-state`: these downcalls are defined in sibling crates.
#[cfg(test)]
mod link_test_stubs_split {
    #[allow(unused_imports)]
    use super::*;
    crate::upcall_link_test_stubs! {
        reovim_upcall_opt_copy_option_part(*mut *mut u8, *mut u8, usize, *mut u8) -> usize;
        reovim_upcall_opt_dump_set_option_copy_stats();
        reovim_upcall_opt_lk_reovim_find_option(*const u8) -> i32;
        reovim_upcall_opt_option_variable(*const c_void, i32, i32) -> *mut c_void;
        reovim_upcall_opt_or_c_didset_window_options(*mut c_void, bool);
        reovim_upcall_opt_or_c_get_fileformat(*const c_void) -> i32;
        reovim_upcall_opt_or_c_get_option(i32) -> *mut c_void;
        reovim_upcall_opt_p_vfile_ptr() -> *mut *mut u8;
        reovim_upcall_opt_reovim_buf_copy_options(*mut c_void, i32, *const c_void);
        reovim_upcall_opt_reovim_clear_winopt(*mut c_void, *const c_void);
        reovim_upcall_opt_reovim_copy_option_part(*mut *mut u8, *mut u8, usize, *mut u8, *const c_void) -> usize;
        reovim_upcall_opt_reovim_copy_winopt(*mut c_void, *mut c_void, *const c_void);
        reovim_upcall_opt_reovim_default_fileformat(*const c_void) -> i32;
        reovim_upcall_opt_reovim_do_set(*mut u8, i32, *const c_void) -> i32;
        reovim_upcall_opt_reovim_get_fileformat_force(*const c_void, *const c_void, *const c_void) -> i32;
        reovim_upcall_opt_reovim_get_scrolloff_value(*mut c_void, *const c_void) -> i64;
        reovim_upcall_opt_reovim_parse_winhl_opt(*const u8, *mut c_void, *const c_void) -> bool;
        reovim_upcall_opt_reovim_set_fileformat(i32, i32, *const c_void);
        reovim_upcall_opt_reovim_set_option_direct(i32, OptionValue, i32, i32, *const c_void);
        reovim_upcall_opt_reovim_set_option_value(i32, OptionValue, i32, *const c_void) -> *const u8;
        reovim_upcall_opt_reovim_set_options_bin(i32, i32, i32, *const c_void);
        reovim_upcall_opt_reovim_shortmess(i32, *const c_void) -> bool;
        reovim_upcall_opt_reovim_valid_name(*const u8, *const u8, *const c_void) -> bool;
        reovim_upcall_opt_st_reovim_free_string_option(*mut u8);
    }
}
