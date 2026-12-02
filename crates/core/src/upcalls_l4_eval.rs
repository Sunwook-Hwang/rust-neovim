//! Link-time downcalls from L0-L3 into L4 `eval` (C6b).
use crate::value::abi_types::{
    CommandExprAst, Exarg, OptionValue, Replacement, SavedEvent, ScriptContext,
};
type Cb = crate::value::Callback;
type Tv = crate::value::Value;
use core::ffi::c_void;
type B = bool;
type N = i32;
type V = *mut c_void;
type CV = *const c_void;
type U = *const u8;
type Clock = unsafe extern "C" fn() -> u64;
type RtpCb = unsafe extern "C" fn(N, *mut *mut u8, B, V) -> B;

unsafe extern "C-unwind" {
    pub(crate) fn reovim_upcall_l4e_alist_exp(
        a: *mut u8,
        b: *mut N,
        c: *mut *mut *mut u8,
        d: B,
    ) -> N;
    pub(crate) fn reovim_upcall_l4e_alist_init(a: V);
    pub(crate) fn reovim_upcall_l4e_alist_name(a: CV) -> *mut u8;
    pub(crate) fn reovim_upcall_l4e_alist_add(a: V, b: *mut u8, c: N);
    pub(crate) fn reovim_upcall_l4e_alist_clear(a: V);
    pub(crate) fn reovim_upcall_l4e_alist_unlink(a: V);
    pub(crate) fn reovim_upcall_l4e_check_arg_idx(a: V);
    pub(crate) fn reovim_upcall_l4e_ends_excmd(a: N) -> N;
    pub(crate) fn reovim_upcall_l4e_compl_use_pum(a: B) -> B;
    pub(crate) fn reovim_upcall_l4e_cmdline_last_prompt_id() -> u32;
    pub(crate) fn reovim_upcall_l4e_expand_init(a: V);
    pub(crate) fn reovim_upcall_l4e_init_incsearch(a: V);
    pub(crate) fn reovim_upcall_l4e_ui_ext_cmdline_hide(a: B);
    pub(crate) fn reovim_upcall_l4e_check_opt_wim() -> N;
    pub(crate) fn reovim_upcall_l4e_expand_generic(
        a: U,
        b: V,
        c: V,
        d: *mut *mut *mut u8,
        e: *mut N,
        f: crate::options::OptionGetter,
        g: B,
    );
    pub(crate) fn reovim_upcall_l4e_set_ctx_wildcard(a: V, b: U, c: B, d: V, e: *mut N);
    pub(crate) fn reovim_upcall_l4e_gotocmdline(a: B);
    pub(crate) fn reovim_upcall_l4e_cmdline_edit_key() -> *mut N;
    pub(crate) fn reovim_upcall_l4e_globpath(
        a: *mut u8,
        b: *mut u8,
        c: *mut crate::garray::GArray,
        d: N,
        e: B,
    );
    pub(crate) fn reovim_upcall_l4e_get_list_range(a: *mut *mut u8, b: *mut N, c: *mut N) -> N;
    pub(crate) fn reovim_upcall_l4e_cmdline_init();
    pub(crate) fn reovim_upcall_l4e_ex_comclear(a: V);
    pub(crate) fn reovim_upcall_l4e_text_locked() -> B;
    pub(crate) fn reovim_upcall_l4e_text_locked_msg();
    pub(crate) fn reovim_upcall_l4e_expand_one(a: V, b: *mut u8, c: *mut u8, d: N, e: N)
    -> *mut u8;
    pub(crate) fn reovim_upcall_l4e_expand_cleanup(a: V);
    pub(crate) fn reovim_upcall_l4e_is_in_cmdwin() -> B;
    pub(crate) fn reovim_upcall_l4e_text_or_buf_locked() -> B;
    pub(crate) fn reovim_upcall_l4e_compute_cmdrow();
    pub(crate) fn reovim_upcall_l4e_curbuf_locked() -> B;
    pub(crate) fn reovim_upcall_l4e_cmdline_fuzzy_complete(a: U) -> B;
    pub(crate) fn reovim_upcall_l4e_uc_clear(a: V);
    pub(crate) fn reovim_upcall_l4e_aborting() -> B;
    pub(crate) fn reovim_upcall_l4e_should_abort(a: N) -> B;
    pub(crate) fn reovim_upcall_l4e_cause_errthrow(a: U, b: B, c: B, d: B, e: *mut B) -> B;
    pub(crate) fn reovim_upcall_l4e_enter_cleanup(a: V);
    pub(crate) fn reovim_upcall_l4e_leave_cleanup(a: V);
    pub(crate) fn reovim_upcall_l4e_put_eol(a: V) -> N;
    pub(crate) fn reovim_upcall_l4e_put_line(a: V, b: U) -> N;
    pub(crate) fn reovim_upcall_l4e_menu_is_separator(a: U) -> B;
    pub(crate) fn reovim_upcall_l4e_prof_child_enter(a: *mut u64);
    pub(crate) fn reovim_upcall_l4e_prof_child_exit(a: *mut u64);
    pub(crate) fn reovim_upcall_l4e_time_msg(a: U, b: *const u64);
    pub(crate) fn reovim_upcall_l4e_profile_dump();
    pub(crate) fn reovim_upcall_l4e_time_finish();
    pub(crate) fn reovim_upcall_l4e_profile_passed_limit(a: u64) -> B;
    pub(crate) fn reovim_upcall_l4e_profile_passed_limit_clk(a: u64, b: Clock) -> B;
    pub(crate) fn reovim_upcall_l4e_profile_setlimit(a: i64, b: Clock) -> u64;
    pub(crate) fn reovim_upcall_l4e_profile_msg(a: u64, b: *mut u8, c: usize) -> U;
    pub(crate) fn reovim_upcall_l4e_profile_divide(a: u64, b: N) -> u64;
    pub(crate) fn reovim_upcall_l4e_time_init(a: U, b: U);
    pub(crate) fn reovim_upcall_l4e_time_start(a: U);
    pub(crate) fn reovim_upcall_l4e_estack_pop();
    pub(crate) fn reovim_upcall_l4e_estack_push(a: N, b: *mut u8, c: N) -> V;
    pub(crate) fn reovim_upcall_l4e_dump_source_stats();
    pub(crate) fn reovim_upcall_l4e_source_runtime_vim_lua(a: *mut u8, b: N) -> N;
    pub(crate) fn reovim_upcall_l4e_estack_sfile(a: N) -> *mut u8;
    pub(crate) fn reovim_upcall_l4e_expand_runtime_cmd(
        a: *mut u8,
        b: *mut N,
        c: *mut *mut *mut u8,
    ) -> N;
    pub(crate) fn reovim_upcall_l4e_expand_packadd_dir(
        a: *mut u8,
        b: *mut N,
        c: *mut *mut *mut u8,
    ) -> N;
    pub(crate) fn reovim_upcall_l4e_expand_rt_dir(
        a: *mut u8,
        b: N,
        c: *mut N,
        d: *mut *mut *mut u8,
        e: *mut *mut u8,
    ) -> N;
    pub(crate) fn reovim_upcall_l4e_set_ctx_runtime_cmd(a: V, b: U);
    pub(crate) fn reovim_upcall_l4e_runtimepath_default(a: B) -> *mut u8;
    pub(crate) fn reovim_upcall_l4e_do_in_runtimepath(a: *mut u8, b: N, c: RtpCb, d: V) -> N;
    pub(crate) fn reovim_upcall_l4e_do_source(a: *mut u8, b: B, c: N, d: *mut N) -> N;
    pub(crate) fn reovim_upcall_l4e_runtime_init();
    pub(crate) fn reovim_upcall_l4e_estack_init();
    pub(crate) fn reovim_upcall_l4e_load_plugins();
    pub(crate) fn reovim_upcall_l4e_list_version();
    pub(crate) fn reovim_upcall_l4e_min_vim_version() -> N;
    pub(crate) fn reovim_upcall_l4e_viml_free_ast(a: CommandExprAst);
    pub(crate) fn reovim_upcall_l4e_viml_parse(a: V, b: N) -> CommandExprAst;
    pub(crate) fn reovim_upcall_l4e_viml_destroy(a: V);
    pub(crate) fn reovim_upcall_l4e_viml_init_simple(a: V, b: V, c: V);

    // C6b-1b: command
    pub(crate) fn reovim_upcall_l4e_do_cmdline(
        a: *mut u8,
        b: Option<unsafe extern "C-unwind" fn(N, V, N, B) -> *mut u8>,
        c: V,
        d: N,
    ) -> N;
    pub(crate) fn reovim_upcall_l4e_expand_sfile(a: *mut u8) -> *mut u8;
    pub(crate) fn reovim_upcall_l4e_get_pressedreturn() -> B;
    pub(crate) fn reovim_upcall_l4e_set_pressedreturn(a: B);
    pub(crate) fn reovim_upcall_l4e_get_address(
        a: *mut Exarg,
        b: *mut *mut u8,
        c: N,
        d: B,
        e: B,
        f: N,
        g: N,
        h: *mut U,
    ) -> N;
    pub(crate) fn reovim_upcall_l4e_append_redir(a: *mut u8, b: usize, c: U, d: U);
    pub(crate) fn reovim_upcall_l4e_ex_file(a: *mut Exarg);
    pub(crate) fn reovim_upcall_l4e_do_cmdline_cmd(a: U) -> N;
    pub(crate) fn reovim_upcall_l4e_do_exedit(a: *mut Exarg, b: V);
    pub(crate) fn reovim_upcall_l4e_ex_errmsg(a: U, b: U) -> *mut u8;
    pub(crate) fn reovim_upcall_l4e_cmd_find_nextcmd(a: U) -> *mut u8;
    pub(crate) fn reovim_upcall_l4e_cmd_check_nextcmd(a: *mut u8) -> *mut u8;
    pub(crate) fn reovim_upcall_l4e_set_no_hlsearch(a: B);
    pub(crate) fn reovim_upcall_l4e_cmd_sleep(a: i64, b: B);
    pub(crate) fn reovim_upcall_l4e_ex_range(a: U, b: *mut N, c: N) -> *mut u8;
    pub(crate) fn reovim_upcall_l4e_cmd_expr_locked() -> B;
    pub(crate) fn reovim_upcall_l4e_parse_modifiers(a: V, b: *mut U, c: V, d: B) -> N;
    pub(crate) fn reovim_upcall_l4e_parse_address(a: V, b: *mut U, c: B) -> N;
    pub(crate) fn reovim_upcall_l4e_parse_cmdline(a: *mut *mut u8, b: V, c: V, d: *mut U) -> B;
    pub(crate) fn reovim_upcall_l4e_write_rename(a: *mut u8) -> N;
    pub(crate) fn reovim_upcall_l4e_free_findfunc_opt();
    pub(crate) fn reovim_upcall_l4e_cleanup_help_tags(a: N, b: *mut *mut u8);
    pub(crate) fn reovim_upcall_l4e_excmd_get_argt(a: N) -> u32;
    pub(crate) fn reovim_upcall_l4e_excmd_get_cmdidx(a: U, b: usize) -> N;
    pub(crate) fn reovim_upcall_l4e_execute_cmd(a: V, b: V, c: B) -> N;
    pub(crate) fn reovim_upcall_l4e_expand_argopt(
        a: *mut u8,
        b: V,
        c: V,
        d: *mut *mut *mut u8,
        e: *mut N,
    ) -> N;
    pub(crate) fn reovim_upcall_l4e_expand_findfunc(
        a: *mut u8,
        b: *mut *mut *mut u8,
        c: *mut N,
    ) -> N;
    pub(crate) fn reovim_upcall_l4e_find_help_tags(
        a: U,
        b: *mut N,
        c: *mut *mut *mut u8,
        d: B,
    ) -> N;
    pub(crate) fn reovim_upcall_l4e_skip_cmd_arg(a: *mut u8, b: B) -> *mut u8;
    pub(crate) fn reovim_upcall_l4e_undo_cmdmod(a: V);
    pub(crate) fn reovim_upcall_l4e_write_secure() -> B;
    pub(crate) fn reovim_upcall_l4e_filter_command(
        a: *mut u8,
        b: *mut u8,
        c: *mut u8,
        d: B,
    ) -> *mut u8;
    pub(crate) fn reovim_upcall_l4e_cmd_autowrite_all();
    pub(crate) fn reovim_upcall_l4e_eval_filename(
        a: *mut u8,
        b: U,
        c: *mut usize,
        d: *mut N,
        e: *mut U,
        f: *mut N,
        g: B,
    ) -> *mut u8;
    pub(crate) fn reovim_upcall_l4e_cmd_is_loclist(a: N) -> B;
    pub(crate) fn reovim_upcall_l4e_ex_cd(a: *mut Exarg);
    pub(crate) fn reovim_upcall_l4e_help_language(a: *mut u8) -> *mut u8;
    pub(crate) fn reovim_upcall_l4e_cmd_can_abandon(a: V, b: B) -> B;
    pub(crate) fn reovim_upcall_l4e_do_ecmd(
        a: N,
        b: *mut u8,
        c: *mut u8,
        d: *mut Exarg,
        e: N,
        f: N,
        g: V,
    ) -> N;
    pub(crate) fn reovim_upcall_l4e_filter_append_redir(a: *mut u8, b: usize, c: U, d: U);
    pub(crate) fn reovim_upcall_l4e_do_shell(a: *mut u8, b: N);
    pub(crate) fn reovim_upcall_l4e_vimgrep_pattern(
        a: *mut u8,
        b: *mut *mut u8,
        c: *mut N,
    ) -> *mut u8;
    pub(crate) fn reovim_upcall_l4e_sub_message(a: B) -> B;
    pub(crate) fn reovim_upcall_l4e_prepare_tagpreview(a: B) -> B;
    pub(crate) fn reovim_upcall_l4e_getfile(a: N, b: *mut u8, c: *mut u8, d: B, e: N, f: B) -> N;
    pub(crate) fn reovim_upcall_l4e_sub_get_replacement(a: *mut Replacement);
    pub(crate) fn reovim_upcall_l4e_sub_set_replacement(a: Replacement);
    pub(crate) fn reovim_upcall_l4e_filetype_maybe_enable();
    pub(crate) fn reovim_upcall_l4e_filetype_plugin_enable();
    #[cfg(feature = "exitfree")]
    pub(crate) fn reovim_upcall_l4e_free_prev_shellcmd();
    pub(crate) fn reovim_upcall_l4e_free_cd_dir();
    pub(crate) fn reovim_upcall_l4e_expr_map_locked() -> B;
    pub(crate) fn reovim_upcall_l4e_separate_nextcmd(a: *mut Exarg);
    pub(crate) fn reovim_upcall_l4e_expand_filename(a: *mut Exarg, b: *mut *mut u8, c: *mut U)
    -> N;
    pub(crate) fn reovim_upcall_l4e_help_heuristic(a: U, b: N, c: B) -> N;
    pub(crate) fn reovim_upcall_l4e_ex_close_tab(a: N);
    pub(crate) fn reovim_upcall_l4e_cmd_dialog_changed(a: V, b: B);
    pub(crate) fn reovim_upcall_l4e_ex_new_tab();
    pub(crate) fn reovim_upcall_l4e_cmd_close_terminal(a: V) -> B;
    pub(crate) fn reovim_upcall_l4e_autowrite(a: V, b: B) -> N;
    pub(crate) fn reovim_upcall_l4e_get_local_additions();
    pub(crate) fn reovim_upcall_l4e_setting_eval(a: *mut u8, b: B, c: B) -> *mut u8;

    // C6b-2a: value::expression::text
    pub(crate) fn reovim_upcall_l4e_t_chartab() -> U;
    pub(crate) fn reovim_upcall_l4e_t_getdigits_int(a: *mut *mut u8, b: B, c: N) -> N;
    pub(crate) fn reovim_upcall_l4e_t_getdigits_int32(a: *mut *mut u8, b: B, c: N) -> N;
    pub(crate) fn reovim_upcall_l4e_t_getdigits_long(
        a: *mut *mut u8,
        b: B,
        c: core::ffi::c_long,
    ) -> core::ffi::c_long;
    pub(crate) fn reovim_upcall_l4e_t_try_getdigits(a: *mut *mut u8, b: *mut i64) -> B;
    pub(crate) fn reovim_upcall_l4e_t_vim_isprintc(a: N) -> B;
    pub(crate) fn reovim_upcall_l4e_t_vim_iswordc(a: N) -> B;
    pub(crate) fn reovim_upcall_l4e_t_vim_iswordc_tab(a: N, b: *const u64) -> B;
    pub(crate) fn reovim_upcall_l4e_t_vim_iswordp(a: U) -> B;
    pub(crate) fn reovim_upcall_l4e_t_vim_iswordp_buf(a: U, b: V) -> B;
    pub(crate) fn reovim_upcall_l4e_t_ptr2cells(a: U) -> N;
    pub(crate) fn reovim_upcall_l4e_t_char2cells(a: N) -> N;
    pub(crate) fn reovim_upcall_l4e_t_rem_backslash(a: U) -> B;
    pub(crate) fn reovim_upcall_l4e_t_transchar(a: N) -> *mut u8;
    pub(crate) fn reovim_upcall_l4e_t_transchar_byte_buf(a: CV, b: N) -> *mut u8;
    pub(crate) fn reovim_upcall_l4e_t_trans_characters(a: *mut u8, b: N);
    pub(crate) fn reovim_upcall_l4e_t_backslash_halve_save(a: U) -> *mut u8;
    pub(crate) fn reovim_upcall_l4e_t_vim_strsize(a: U) -> N;
    pub(crate) fn reovim_upcall_l4e_t_vim_strnsize(a: U, b: N) -> N;
    pub(crate) fn reovim_upcall_l4e_t_getwhitecols_curline() -> isize;
    pub(crate) fn reovim_upcall_l4e_t_buf_init_chartab(a: V, b: B) -> N;
    pub(crate) fn reovim_upcall_l4e_t_parse_isopt(a: U, b: V, c: B) -> N;
    pub(crate) fn reovim_upcall_l4e_t_concat_str(a: U, b: U) -> *mut u8;
    pub(crate) fn reovim_upcall_l4e_t_str_foldcase(a: U, b: N, c: *mut u8, d: N) -> *mut u8;
    pub(crate) fn reovim_upcall_l4e_t_shellescape(a: U, b: B, c: B) -> *mut u8;
    pub(crate) fn reovim_upcall_l4e_t_strcase_save(a: U, b: B) -> *mut u8;
    pub(crate) fn reovim_upcall_l4e_t_strrep(a: U, b: U, c: U) -> *mut u8;
    pub(crate) fn reovim_upcall_l4e_t_tv_nr(a: *mut crate::value::Value, b: *mut N) -> i64;
    pub(crate) fn reovim_upcall_l4e_t_tv_str(
        a: *mut crate::value::Value,
        b: *mut N,
        c: *mut *mut u8,
    ) -> U;
    pub(crate) fn reovim_upcall_l4e_t_tv_ptr(a: *mut crate::value::Value, b: *mut N) -> CV;
    pub(crate) fn reovim_upcall_l4e_t_tv_float(a: *mut crate::value::Value, b: *mut N) -> f64;
    pub(crate) fn reovim_upcall_l4e_t_fmt_overflow(a: U);
    pub(crate) fn reovim_upcall_l4e_t_parse_fmt_types(
        a: *mut *mut U,
        b: *mut N,
        c: U,
        d: *mut crate::value::Value,
    ) -> N;
    pub(crate) fn reovim_upcall_l4e_t_f_charclass(
        a: V,
        b: V,
        c: *const u64,
        d: crate::unicode::Property,
    );
    pub(crate) fn reovim_upcall_l4e_t_byteidx_common(a: V, b: V, c: B);
    pub(crate) fn reovim_upcall_l4e_t_strchar_common(a: V, b: V, c: B);
    pub(crate) fn reovim_upcall_l4e_t_f_strwidth(
        a: V,
        b: V,
        c: *const crate::unicode::WidthOptions,
        d: crate::unicode::Property,
        e: unsafe extern "C" fn(i32, i32, *mut i32) -> bool,
        f: B,
    );
    pub(crate) fn reovim_upcall_l4e_t_transstr(a: U, b: B) -> *mut u8;
    pub(crate) fn reovim_upcall_l4e_t_transchar_buf() -> *mut u8;
    pub(crate) fn reovim_upcall_l4e_t_chartab_init() -> B;
    pub(crate) fn reovim_upcall_l4e_t_f_str_builtin(a: u8, b: V, c: V);

    // C6b-2b: value::expression::evaluator::{vars, parser}
    pub(crate) fn reovim_upcall_l4e_v_get_nr(a: N) -> i64;
    pub(crate) fn reovim_upcall_l4e_v_get_str(a: N) -> *mut u8;
    pub(crate) fn reovim_upcall_l4e_v_get_list(a: N) -> *mut crate::value::List;
    pub(crate) fn reovim_upcall_l4e_v_set_nr(a: N, b: i64);
    pub(crate) fn reovim_upcall_l4e_v_set_str(a: N, b: U, c: isize);
    pub(crate) fn reovim_upcall_l4e_v_set_type(a: N, b: N);
    pub(crate) fn reovim_upcall_l4e_v_set_tv(a: N, b: *mut crate::value::Value);
    pub(crate) fn reovim_upcall_l4e_v_set_char(a: N);
    pub(crate) fn reovim_upcall_l4e_v_set_cmdarg(a: V, b: *mut u8) -> *mut u8;
    pub(crate) fn reovim_upcall_l4e_v_clear(a: *mut crate::hashtab::HashTable);
    pub(crate) fn reovim_upcall_l4e_v_unref_dict(a: *mut crate::value::Dict);
    pub(crate) fn reovim_upcall_l4e_v_diff(a: U, b: U, c: U);
    pub(crate) fn reovim_upcall_l4e_v_patch(a: U, b: U, c: U);
    pub(crate) fn reovim_upcall_l4e_v_charconvert(a: U, b: U, c: U, d: U) -> N;
    pub(crate) fn reovim_upcall_l4e_v_get_var_value(a: U) -> *mut u8;
    pub(crate) fn reovim_upcall_l4e_v_reset_options();
    pub(crate) fn reovim_upcall_l4e_v_heredoc(a: V, b: *mut u8, c: B) -> *mut crate::value::List;
    pub(crate) fn reovim_upcall_l4e_v_get_global_dict() -> *mut crate::value::Dict;
    pub(crate) fn reovim_upcall_l4e_v_internal_str(a: U, b: *mut u8);
    pub(crate) fn reovim_upcall_l4e_v_spell_expr(a: U, b: *mut u8) -> *mut crate::value::List;
    pub(crate) fn reovim_upcall_l4e_v_spellword(a: *mut crate::value::List, b: *mut U) -> N;
    pub(crate) fn reovim_upcall_l4e_v_check_ro(a: N, b: U, c: usize) -> B;
    pub(crate) fn reovim_upcall_l4e_p_do_unlet(a: U, b: usize, c: B) -> N;
    pub(crate) fn reovim_upcall_l4e_p_var_redir_str(a: U, b: N);
    pub(crate) fn reovim_upcall_l4e_p_f_string(
        a: *mut crate::value::Value,
        b: *mut crate::value::Value,
    );
    pub(crate) fn reovim_upcall_l4e_p_tv_tostring(a: *mut crate::value::Value, b: B) -> *mut u8;
    pub(crate) fn reovim_upcall_l4e_p_encode_list_write(a: V, b: U, c: usize);
    pub(crate) fn reovim_upcall_l4e_p_do_string_sub(
        a: *mut u8,
        b: usize,
        c: *mut u8,
        d: *mut u8,
        e: *mut crate::value::Value,
        f: U,
        g: *mut usize,
    ) -> *mut u8;
    pub(crate) fn reovim_upcall_l4e_p_get_v_event(a: *mut SavedEvent) -> *mut crate::value::Dict;
    pub(crate) fn reovim_upcall_l4e_p_restore_v_event(
        a: *mut crate::value::Dict,
        b: *mut SavedEvent,
    );
    pub(crate) fn reovim_upcall_l4e_p_var_item_copy(
        a: CV,
        b: *const crate::value::Value,
        c: *mut crate::value::Value,
        d: B,
        e: N,
    ) -> N;
    pub(crate) fn reovim_upcall_l4e_p_set_selfdict(
        a: *mut crate::value::Value,
        b: *mut crate::value::Dict,
    );
    pub(crate) fn reovim_upcall_l4e_p_encode_vim_to_msgpack(
        a: V,
        b: *mut crate::value::Value,
        c: U,
    ) -> N;
    pub(crate) fn reovim_upcall_l4e_e_cb_copy(a: *mut Cb, b: *mut Cb);
    pub(crate) fn reovim_upcall_l4e_e_cb_free(a: *mut Cb);
    pub(crate) fn reovim_upcall_l4e_e_cb_put(a: *mut Cb, b: *mut Tv);
    pub(crate) fn reovim_upcall_l4e_e_cb_to_string(a: *mut Cb, b: V) -> *mut u8;
    pub(crate) fn reovim_upcall_l4e_e_cb_call(a: *mut Cb, b: N, c: *mut Tv, d: *mut Tv) -> B;
    pub(crate) fn reovim_upcall_l4e_e_cb_from_tv(a: *mut Cb, b: *const Tv) -> B;
    pub(crate) fn reovim_upcall_l4e_e_cb_set_ref(a: *mut Cb, b: N, c: *mut V, d: *mut V) -> B;
    pub(crate) fn reovim_upcall_l4e_e_string2float(a: U, b: *mut f64) -> usize;
    pub(crate) fn reovim_upcall_l4e_e_tv_check_dict(a: *const Tv, b: N) -> N;
    pub(crate) fn reovim_upcall_l4e_e_tv_check_nonempty_str(a: *const Tv, b: N) -> N;
    pub(crate) fn reovim_upcall_l4e_e_tv_check_nonnull_dict(a: *const Tv, b: N) -> N;
    pub(crate) fn reovim_upcall_l4e_e_tv_check_str(a: *const Tv, b: N) -> N;
    pub(crate) fn reovim_upcall_l4e_e_tv_check_str_or_nr(a: *const Tv) -> B;
    pub(crate) fn reovim_upcall_l4e_e_tv_dict_watcher_free(a: V);
    pub(crate) fn reovim_upcall_l4e_e_tv_dict_watcher_notify(
        a: *mut crate::value::Dict,
        b: U,
        c: *mut Tv,
        d: *mut Tv,
    );
    pub(crate) fn reovim_upcall_l4e_e_tv_get_lnum(a: *const Tv) -> N;
    pub(crate) fn reovim_upcall_l4e_e_tv_get_lnum_buf(a: *const Tv, b: CV) -> N;
    pub(crate) fn reovim_upcall_l4e_e_eval_expr_tv(
        a: *const Tv,
        b: B,
        c: *mut Tv,
        d: N,
        e: *mut Tv,
    ) -> N;
    pub(crate) fn reovim_upcall_l4e_e_func_equal(a: *mut Tv, b: *mut Tv, c: B) -> B;
    pub(crate) fn reovim_upcall_l4e_e_init_var_dict(
        a: *mut crate::value::Dict,
        b: *mut crate::value::DictItem,
        c: N,
    );
    pub(crate) fn reovim_upcall_l4e_e_list2fpos(
        a: *mut Tv,
        b: *mut crate::value::mbyte::Position,
        c: *mut N,
        d: *mut N,
        e: B,
    ) -> N;
    pub(crate) fn reovim_upcall_l4e_e_optval_as_tv(a: OptionValue, b: B) -> Tv;
    pub(crate) fn reovim_upcall_l4e_e_partial_unref(a: V);
    pub(crate) fn reovim_upcall_l4e_e_partial_name(a: CV) -> U;
    pub(crate) fn reovim_upcall_l4e_e_prepare_vimvar(a: N, b: *mut Tv);
    pub(crate) fn reovim_upcall_l4e_e_restore_vimvar(a: N, b: *const Tv);
    pub(crate) fn reovim_upcall_l4e_e_set_vim_var_list(a: N, b: *mut crate::value::List);
    pub(crate) fn reovim_upcall_l4e_e_skip_expr(a: *mut *mut u8, b: V) -> N;
    pub(crate) fn reovim_upcall_l4e_e_valid_varname(a: U) -> B;
    pub(crate) fn reovim_upcall_l4e_e_call_func_retlist(a: CV, b: N, c: V) -> V;
    pub(crate) fn reovim_upcall_l4e_e_call_func_retstr(a: CV, b: N, c: V) -> V;
    pub(crate) fn reovim_upcall_l4e_e_call_func(
        a: U,
        b: N,
        c: *mut Tv,
        d: N,
        e: *mut Tv,
        f: V,
    ) -> N;
    #[cfg(feature = "exitfree")]
    #[cfg(feature = "exitfree")]
    pub(crate) fn reovim_upcall_l4e_e_eval_clear();
    pub(crate) fn reovim_upcall_l4e_e_eval_expr(a: V, b: V) -> V;
    pub(crate) fn reovim_upcall_l4e_e_eval_foldexpr(a: CV, b: V) -> N;
    pub(crate) fn reovim_upcall_l4e_e_eval_foldtext(a: CV, b: V);
    pub(crate) fn reovim_upcall_l4e_e_eval_has_provider(a: U, b: B) -> B;
    pub(crate) fn reovim_upcall_l4e_e_eval_init();
    pub(crate) fn reovim_upcall_l4e_e_eval_to_string(a: V, b: B, c: B) -> V;
    pub(crate) fn reovim_upcall_l4e_e_eval_to_string_safe(a: V, b: B, c: B) -> V;
    pub(crate) fn reovim_upcall_l4e_e_get_echo_hl_id() -> N;
    pub(crate) fn reovim_upcall_l4e_e_last_set_msg(a: ScriptContext);
    pub(crate) fn reovim_upcall_l4e_e_set_argv_var(a: V, b: N);
    pub(crate) fn reovim_upcall_l4e_e_set_context_for_expr(a: V, b: V, c: N);
    pub(crate) fn reovim_upcall_l4e_e_timer_teardown();
    pub(crate) fn reovim_upcall_l4e_e_get_copy_id() -> N;
    pub(crate) fn reovim_upcall_l4e_e_gc_collect(a: B) -> B;
    pub(crate) fn reovim_upcall_l4e_e_gc_item(a: *mut Tv, b: N, c: V, d: V) -> B;
    pub(crate) fn reovim_upcall_l4e_e_set_ref_in_ht(
        a: *mut crate::hashtab::HashTable,
        b: N,
        c: V,
    ) -> B;
    pub(crate) fn reovim_upcall_l4e_e_set_ref_in_list_items(
        a: *mut crate::value::List,
        b: N,
        c: V,
    ) -> B;
    pub(crate) fn reovim_upcall_l4e_e_var_flavour(a: U) -> N;
    pub(crate) fn reovim_upcall_l4e_e_var_set_global(a: U, b: Tv);
    pub(crate) fn reovim_upcall_l4e_e_set_reg_var(a: N);
    pub(crate) fn reovim_upcall_l4e_e_get_globvar_ht() -> *mut crate::hashtab::HashTable;
    pub(crate) fn reovim_upcall_l4e_e_encode_tv2json(a: *mut Tv, b: *mut usize) -> *mut u8;
    pub(crate) fn reovim_upcall_l4e_e_dump_userfunc_stats();
    pub(crate) fn reovim_upcall_l4e_e_invoke_all_defer();
    pub(crate) fn reovim_upcall_l4e_e_user_add_defer(a: *mut u8, b: N, c: *mut Tv);
    pub(crate) fn reovim_upcall_l4e_e_user_can_add_defer() -> B;
    pub(crate) fn reovim_upcall_l4e_e_user_get_scriptlocal_funcname(a: *mut u8) -> *mut u8;
    pub(crate) fn reovim_upcall_l4e_e_func_ref(a: *mut u8);
    pub(crate) fn reovim_upcall_l4e_e_func_unref(a: *mut u8);
    pub(crate) fn reovim_upcall_l4e_e_save_funccal(a: V);
    pub(crate) fn reovim_upcall_l4e_e_restore_funccal();
    pub(crate) fn reovim_upcall_l4e_e_get_buf_arg(a: *mut Tv) -> V;
    pub(crate) fn reovim_upcall_l4e_e_tv_get_buf(a: *mut Tv, b: N) -> V;
    pub(crate) fn reovim_upcall_l4e_e_tv_get_buf_from_arg(a: *mut Tv) -> V;
    pub(crate) fn reovim_upcall_l4e_e_get_optional_window(a: *mut Tv, b: N) -> *mut u8;
    pub(crate) fn reovim_upcall_l4e_e_execute_common(a: *mut Tv, b: *mut Tv, c: N);
    pub(crate) fn reovim_upcall_l4e_e_eexe_mod_op(a: *mut Tv, b: *mut Tv, c: U) -> N;
    pub(crate) fn reovim_upcall_l4e_e_value_check_lock(a: N, b: U, c: usize) -> B;
    pub(crate) fn reovim_upcall_l4e_e_tv_check_blob(a: *const Tv, b: N) -> N;
    pub(crate) fn reovim_upcall_l4e_e_tv_check_list(a: *const Tv, b: N) -> N;
}
