//! Link-time downcalls from L0-L3 into L4 `eval` (C6b).
use crate::value::abi_types::{
    CommandExprAst, Exarg, OptionValue, Replacement, SavedEvent, ScriptContext,
};
type Cb = crate::value::Callback;
type Tv = crate::value::Value;
type Dict = crate::value::Dict;
type List = crate::value::List;
type HashTable = crate::hashtab::HashTable;
use crate::value::abi_types::ExCommand;
use crate::value::expr_types::{Call, EvalArg, FuncExec, Partial, SavedCall};
use core::ffi::c_void;
type B = bool;
type N = i32;
type V = *mut c_void;
type CV = *const c_void;
type U = *const u8;
type Clock = unsafe extern "C" fn() -> u64;
type RtpCb = unsafe extern "C" fn(N, *mut *mut u8, B, V) -> B;
/// `command::lines::Getter`: the line-source callback `do_cmdline` reads from.
pub type Getter = unsafe extern "C-unwind" fn(i32, *mut c_void, i32, bool) -> *mut u8;

unsafe extern "C-unwind" {
    pub fn reovim_upcall_l4e_alist_exp(a: *mut u8, b: *mut N, c: *mut *mut *mut u8, d: B) -> N;
    pub fn reovim_upcall_l4e_alist_init(a: V);
    pub fn reovim_upcall_l4e_alist_name(a: CV) -> *mut u8;
    pub fn reovim_upcall_l4e_alist_add(a: V, b: *mut u8, c: N);
    pub fn reovim_upcall_l4e_alist_clear(a: V);
    pub fn reovim_upcall_l4e_alist_unlink(a: V);
    pub fn reovim_upcall_l4e_check_arg_idx(a: V);
    pub fn reovim_upcall_l4e_ends_excmd(a: N) -> N;
    pub fn reovim_upcall_l4e_compl_use_pum(a: B) -> B;
    pub fn reovim_upcall_l4e_cmdline_last_prompt_id() -> u32;
    pub fn reovim_upcall_l4e_expand_init(a: V);
    pub fn reovim_upcall_l4e_init_incsearch(a: V);
    pub fn reovim_upcall_l4e_ui_ext_cmdline_hide(a: B);
    pub fn reovim_upcall_l4e_check_opt_wim() -> N;
    pub fn reovim_upcall_l4e_expand_generic(
        a: U,
        b: V,
        c: V,
        d: *mut *mut *mut u8,
        e: *mut N,
        f: crate::options::OptionGetter,
        g: B,
    );
    pub fn reovim_upcall_l4e_set_ctx_wildcard(a: V, b: U, c: B, d: V, e: *mut N);
    pub fn reovim_upcall_l4e_gotocmdline(a: B);
    pub fn reovim_upcall_l4e_cmdline_edit_key() -> *mut N;
    pub fn reovim_upcall_l4e_globpath(
        a: *mut u8,
        b: *mut u8,
        c: *mut crate::garray::GArray,
        d: N,
        e: B,
    );
    pub fn reovim_upcall_l4e_get_list_range(a: *mut *mut u8, b: *mut N, c: *mut N) -> N;
    pub fn reovim_upcall_l4e_cmdline_init();
    pub fn reovim_upcall_l4e_ex_comclear(a: V);
    pub fn reovim_upcall_l4e_text_locked() -> B;
    pub fn reovim_upcall_l4e_text_locked_msg();
    pub fn reovim_upcall_l4e_expand_one(a: V, b: *mut u8, c: *mut u8, d: N, e: N) -> *mut u8;
    pub fn reovim_upcall_l4e_expand_cleanup(a: V);
    pub fn reovim_upcall_l4e_is_in_cmdwin() -> B;
    pub fn reovim_upcall_l4e_text_or_buf_locked() -> B;
    pub fn reovim_upcall_l4e_compute_cmdrow();
    pub fn reovim_upcall_l4e_curbuf_locked() -> B;
    pub fn reovim_upcall_l4e_cmdline_fuzzy_complete(a: U) -> B;
    pub fn reovim_upcall_l4e_uc_clear(a: V);
    pub fn reovim_upcall_l4e_aborting() -> B;
    pub fn reovim_upcall_l4e_should_abort(a: N) -> B;
    pub fn reovim_upcall_l4e_cause_errthrow(a: U, b: B, c: B, d: B, e: *mut B) -> B;
    pub fn reovim_upcall_l4e_enter_cleanup(a: V);
    pub fn reovim_upcall_l4e_leave_cleanup(a: V);
    pub fn reovim_upcall_l4e_put_eol(a: V) -> N;
    pub fn reovim_upcall_l4e_put_line(a: V, b: U) -> N;
    pub fn reovim_upcall_l4e_menu_is_separator(a: U) -> B;
    pub fn reovim_upcall_l4e_prof_child_enter(a: *mut u64);
    pub fn reovim_upcall_l4e_prof_child_exit(a: *mut u64);
    pub fn reovim_upcall_l4e_time_msg(a: U, b: *const u64);
    pub fn reovim_upcall_l4e_profile_dump();
    pub fn reovim_upcall_l4e_time_finish();
    pub fn reovim_upcall_l4e_profile_passed_limit(a: u64) -> B;
    pub fn reovim_upcall_l4e_profile_passed_limit_clk(a: u64, b: Clock) -> B;
    pub fn reovim_upcall_l4e_profile_setlimit(a: i64, b: Clock) -> u64;
    pub fn reovim_upcall_l4e_profile_msg(a: u64, b: *mut u8, c: usize) -> U;
    pub fn reovim_upcall_l4e_profile_divide(a: u64, b: N) -> u64;
    pub fn reovim_upcall_l4e_time_init(a: U, b: U);
    pub fn reovim_upcall_l4e_time_start(a: U);
    pub fn reovim_upcall_l4e_estack_pop();
    pub fn reovim_upcall_l4e_estack_push(a: N, b: *mut u8, c: N) -> V;
    pub fn reovim_upcall_l4e_dump_source_stats();
    pub fn reovim_upcall_l4e_source_runtime_vim_lua(a: *mut u8, b: N) -> N;
    pub fn reovim_upcall_l4e_estack_sfile(a: N) -> *mut u8;
    pub fn reovim_upcall_l4e_expand_runtime_cmd(a: *mut u8, b: *mut N, c: *mut *mut *mut u8) -> N;
    pub fn reovim_upcall_l4e_expand_packadd_dir(a: *mut u8, b: *mut N, c: *mut *mut *mut u8) -> N;
    pub fn reovim_upcall_l4e_expand_rt_dir(
        a: *mut u8,
        b: N,
        c: *mut N,
        d: *mut *mut *mut u8,
        e: *mut *mut u8,
    ) -> N;
    pub fn reovim_upcall_l4e_set_ctx_runtime_cmd(a: V, b: U);
    pub fn reovim_upcall_l4e_runtimepath_default(a: B) -> *mut u8;
    pub fn reovim_upcall_l4e_do_in_runtimepath(a: *mut u8, b: N, c: RtpCb, d: V) -> N;
    pub fn reovim_upcall_l4e_do_source(a: *mut u8, b: B, c: N, d: *mut N) -> N;
    pub fn reovim_upcall_l4e_runtime_init();
    pub fn reovim_upcall_l4e_estack_init();
    pub fn reovim_upcall_l4e_load_plugins();
    pub fn reovim_upcall_l4e_list_version();
    pub fn reovim_upcall_l4e_min_vim_version() -> N;
    pub fn reovim_upcall_l4e_viml_free_ast(a: CommandExprAst);
    pub fn reovim_upcall_l4e_viml_parse(a: V, b: N) -> CommandExprAst;
    pub fn reovim_upcall_l4e_viml_destroy(a: V);
    pub fn reovim_upcall_l4e_viml_init_simple(a: V, b: V, c: V);

    // C6b-1b: command
    pub fn reovim_upcall_l4e_do_cmdline(
        a: *mut u8,
        b: Option<unsafe extern "C-unwind" fn(N, V, N, B) -> *mut u8>,
        c: V,
        d: N,
    ) -> N;
    pub fn reovim_upcall_l4e_expand_sfile(a: *mut u8) -> *mut u8;
    pub fn reovim_upcall_l4e_get_pressedreturn() -> B;
    pub fn reovim_upcall_l4e_set_pressedreturn(a: B);
    pub fn reovim_upcall_l4e_get_address(
        a: *mut Exarg,
        b: *mut *mut u8,
        c: N,
        d: B,
        e: B,
        f: N,
        g: N,
        h: *mut U,
    ) -> N;
    pub fn reovim_upcall_l4e_append_redir(a: *mut u8, b: usize, c: U, d: U);
    pub fn reovim_upcall_l4e_ex_file(a: *mut Exarg);
    pub fn reovim_upcall_l4e_do_cmdline_cmd(a: U) -> N;
    pub fn reovim_upcall_l4e_do_exedit(a: *mut Exarg, b: V);
    pub fn reovim_upcall_l4e_ex_errmsg(a: U, b: U) -> *mut u8;
    pub fn reovim_upcall_l4e_cmd_find_nextcmd(a: U) -> *mut u8;
    pub fn reovim_upcall_l4e_cmd_check_nextcmd(a: *mut u8) -> *mut u8;
    pub fn reovim_upcall_l4e_set_no_hlsearch(a: B);
    pub fn reovim_upcall_l4e_cmd_sleep(a: i64, b: B);
    pub fn reovim_upcall_l4e_ex_range(a: U, b: *mut N, c: N) -> *mut u8;
    pub fn reovim_upcall_l4e_cmd_expr_locked() -> B;
    pub fn reovim_upcall_l4e_parse_modifiers(a: V, b: *mut U, c: V, d: B) -> N;
    pub fn reovim_upcall_l4e_parse_address(a: V, b: *mut U, c: B) -> N;
    pub fn reovim_upcall_l4e_parse_cmdline(a: *mut *mut u8, b: V, c: V, d: *mut U) -> B;
    pub fn reovim_upcall_l4e_write_rename(a: *mut u8) -> N;
    pub fn reovim_upcall_l4e_free_findfunc_opt();
    pub fn reovim_upcall_l4e_cleanup_help_tags(a: N, b: *mut *mut u8);
    pub fn reovim_upcall_l4e_excmd_get_argt(a: N) -> u32;
    pub fn reovim_upcall_l4e_excmd_get_cmdidx(a: U, b: usize) -> N;
    pub fn reovim_upcall_l4e_execute_cmd(a: V, b: V, c: B) -> N;
    pub fn reovim_upcall_l4e_expand_argopt(
        a: *mut u8,
        b: V,
        c: V,
        d: *mut *mut *mut u8,
        e: *mut N,
    ) -> N;
    pub fn reovim_upcall_l4e_expand_findfunc(a: *mut u8, b: *mut *mut *mut u8, c: *mut N) -> N;
    pub fn reovim_upcall_l4e_find_help_tags(a: U, b: *mut N, c: *mut *mut *mut u8, d: B) -> N;
    pub fn reovim_upcall_l4e_skip_cmd_arg(a: *mut u8, b: B) -> *mut u8;
    pub fn reovim_upcall_l4e_undo_cmdmod(a: V);
    pub fn reovim_upcall_l4e_write_secure() -> B;
    pub fn reovim_upcall_l4e_filter_command(a: *mut u8, b: *mut u8, c: *mut u8, d: B) -> *mut u8;
    pub fn reovim_upcall_l4e_cmd_autowrite_all();
    pub fn reovim_upcall_l4e_eval_filename(
        a: *mut u8,
        b: U,
        c: *mut usize,
        d: *mut N,
        e: *mut U,
        f: *mut N,
        g: B,
    ) -> *mut u8;
    pub fn reovim_upcall_l4e_cmd_is_loclist(a: N) -> B;
    pub fn reovim_upcall_l4e_ex_cd(a: *mut Exarg);
    pub fn reovim_upcall_l4e_help_language(a: *mut u8) -> *mut u8;
    pub fn reovim_upcall_l4e_cmd_can_abandon(a: V, b: B) -> B;
    pub fn reovim_upcall_l4e_do_ecmd(
        a: N,
        b: *mut u8,
        c: *mut u8,
        d: *mut Exarg,
        e: N,
        f: N,
        g: V,
    ) -> N;
    pub fn reovim_upcall_l4e_filter_append_redir(a: *mut u8, b: usize, c: U, d: U);
    pub fn reovim_upcall_l4e_do_shell(a: *mut u8, b: N);
    pub fn reovim_upcall_l4e_vimgrep_pattern(a: *mut u8, b: *mut *mut u8, c: *mut N) -> *mut u8;
    pub fn reovim_upcall_l4e_sub_message(a: B) -> B;
    pub fn reovim_upcall_l4e_prepare_tagpreview(a: B) -> B;
    pub fn reovim_upcall_l4e_getfile(a: N, b: *mut u8, c: *mut u8, d: B, e: N, f: B) -> N;
    pub fn reovim_upcall_l4e_sub_get_replacement(a: *mut Replacement);
    pub fn reovim_upcall_l4e_sub_set_replacement(a: Replacement);
    pub fn reovim_upcall_l4e_filetype_maybe_enable();
    pub fn reovim_upcall_l4e_filetype_plugin_enable();
    #[cfg(feature = "exitfree")]
    pub fn reovim_upcall_l4e_free_prev_shellcmd();
    pub fn reovim_upcall_l4e_free_cd_dir();
    pub fn reovim_upcall_l4e_expr_map_locked() -> B;
    pub fn reovim_upcall_l4e_separate_nextcmd(a: *mut Exarg);
    pub fn reovim_upcall_l4e_expand_filename(a: *mut Exarg, b: *mut *mut u8, c: *mut U) -> N;
    pub fn reovim_upcall_l4e_help_heuristic(a: U, b: N, c: B) -> N;
    pub fn reovim_upcall_l4e_ex_close_tab(a: N);
    pub fn reovim_upcall_l4e_cmd_dialog_changed(a: V, b: B);
    pub fn reovim_upcall_l4e_ex_new_tab();
    pub fn reovim_upcall_l4e_cmd_close_terminal(a: V) -> B;
    pub fn reovim_upcall_l4e_autowrite(a: V, b: B) -> N;
    pub fn reovim_upcall_l4e_get_local_additions();
    pub fn reovim_upcall_l4e_setting_eval(a: *mut u8, b: B, c: B) -> *mut u8;

    // C6b-2a: value::expression::text
    pub fn reovim_upcall_l4e_t_chartab() -> U;
    pub fn reovim_upcall_l4e_t_getdigits_int(a: *mut *mut u8, b: B, c: N) -> N;
    pub fn reovim_upcall_l4e_t_getdigits_int32(a: *mut *mut u8, b: B, c: N) -> N;
    pub fn reovim_upcall_l4e_t_getdigits_long(
        a: *mut *mut u8,
        b: B,
        c: core::ffi::c_long,
    ) -> core::ffi::c_long;
    pub fn reovim_upcall_l4e_t_try_getdigits(a: *mut *mut u8, b: *mut i64) -> B;
    pub fn reovim_upcall_l4e_t_vim_isprintc(a: N) -> B;
    pub fn reovim_upcall_l4e_t_vim_iswordc(a: N) -> B;
    pub fn reovim_upcall_l4e_t_vim_iswordc_tab(a: N, b: *const u64) -> B;
    pub fn reovim_upcall_l4e_t_vim_iswordp(a: U) -> B;
    pub fn reovim_upcall_l4e_t_vim_iswordp_buf(a: U, b: V) -> B;
    pub fn reovim_upcall_l4e_t_ptr2cells(a: U) -> N;
    pub fn reovim_upcall_l4e_t_char2cells(a: N) -> N;
    pub fn reovim_upcall_l4e_t_rem_backslash(a: U) -> B;
    pub fn reovim_upcall_l4e_t_transchar(a: N) -> *mut u8;
    pub fn reovim_upcall_l4e_t_transchar_byte_buf(a: CV, b: N) -> *mut u8;
    pub fn reovim_upcall_l4e_t_trans_characters(a: *mut u8, b: N);
    pub fn reovim_upcall_l4e_t_backslash_halve_save(a: U) -> *mut u8;
    pub fn reovim_upcall_l4e_t_vim_strsize(a: U) -> N;
    pub fn reovim_upcall_l4e_t_vim_strnsize(a: U, b: N) -> N;
    pub fn reovim_upcall_l4e_t_getwhitecols_curline() -> isize;
    pub fn reovim_upcall_l4e_t_buf_init_chartab(a: V, b: B) -> N;
    pub fn reovim_upcall_l4e_t_parse_isopt(a: U, b: V, c: B) -> N;
    pub fn reovim_upcall_l4e_t_concat_str(a: U, b: U) -> *mut u8;
    pub fn reovim_upcall_l4e_t_str_foldcase(a: U, b: N, c: *mut u8, d: N) -> *mut u8;
    pub fn reovim_upcall_l4e_t_shellescape(a: U, b: B, c: B) -> *mut u8;
    pub fn reovim_upcall_l4e_t_strcase_save(a: U, b: B) -> *mut u8;
    pub fn reovim_upcall_l4e_t_strrep(a: U, b: U, c: U) -> *mut u8;
    pub fn reovim_upcall_l4e_t_tv_nr(a: *mut crate::value::Value, b: *mut N) -> i64;
    pub fn reovim_upcall_l4e_t_tv_str(a: *mut crate::value::Value, b: *mut N, c: *mut *mut u8)
    -> U;
    pub fn reovim_upcall_l4e_t_tv_ptr(a: *mut crate::value::Value, b: *mut N) -> CV;
    pub fn reovim_upcall_l4e_t_tv_float(a: *mut crate::value::Value, b: *mut N) -> f64;
    pub fn reovim_upcall_l4e_t_fmt_overflow(a: U);
    pub fn reovim_upcall_l4e_t_parse_fmt_types(
        a: *mut *mut U,
        b: *mut N,
        c: U,
        d: *mut crate::value::Value,
    ) -> N;
    pub fn reovim_upcall_l4e_t_f_charclass(a: V, b: V, c: *const u64, d: crate::unicode::Property);
    pub fn reovim_upcall_l4e_t_byteidx_common(a: V, b: V, c: B);
    pub fn reovim_upcall_l4e_t_strchar_common(a: V, b: V, c: B);
    pub fn reovim_upcall_l4e_t_f_strwidth(
        a: V,
        b: V,
        c: *const crate::unicode::WidthOptions,
        d: crate::unicode::Property,
        e: unsafe extern "C" fn(i32, i32, *mut i32) -> bool,
        f: B,
    );
    pub fn reovim_upcall_l4e_t_transstr(a: U, b: B) -> *mut u8;
    pub fn reovim_upcall_l4e_t_transchar_buf() -> *mut u8;
    pub fn reovim_upcall_l4e_t_chartab_init() -> B;
    pub fn reovim_upcall_l4e_t_f_str_builtin(a: u8, b: V, c: V);

    // C6b-2b: value::expression::evaluator::{vars, parser}
    pub fn reovim_upcall_l4e_v_get_nr(a: N) -> i64;
    pub fn reovim_upcall_l4e_v_get_str(a: N) -> *mut u8;
    pub fn reovim_upcall_l4e_v_get_list(a: N) -> *mut crate::value::List;
    pub fn reovim_upcall_l4e_v_set_nr(a: N, b: i64);
    pub fn reovim_upcall_l4e_v_set_str(a: N, b: U, c: isize);
    pub fn reovim_upcall_l4e_v_set_type(a: N, b: N);
    pub fn reovim_upcall_l4e_v_set_tv(a: N, b: *mut crate::value::Value);
    pub fn reovim_upcall_l4e_v_set_char(a: N);
    pub fn reovim_upcall_l4e_v_set_cmdarg(a: V, b: *mut u8) -> *mut u8;
    pub fn reovim_upcall_l4e_v_clear(a: *mut crate::hashtab::HashTable);
    pub fn reovim_upcall_l4e_v_unref_dict(a: *mut crate::value::Dict);
    pub fn reovim_upcall_l4e_v_diff(a: U, b: U, c: U);
    pub fn reovim_upcall_l4e_v_patch(a: U, b: U, c: U);
    pub fn reovim_upcall_l4e_v_charconvert(a: U, b: U, c: U, d: U) -> N;
    pub fn reovim_upcall_l4e_v_get_var_value(a: U) -> *mut u8;
    pub fn reovim_upcall_l4e_v_reset_options();
    pub fn reovim_upcall_l4e_v_heredoc(a: V, b: *mut u8, c: B) -> *mut crate::value::List;
    pub fn reovim_upcall_l4e_v_get_global_dict() -> *mut crate::value::Dict;
    pub fn reovim_upcall_l4e_v_internal_str(a: U, b: *mut u8);
    pub fn reovim_upcall_l4e_v_spell_expr(a: U, b: *mut u8) -> *mut crate::value::List;
    pub fn reovim_upcall_l4e_v_spellword(a: *mut crate::value::List, b: *mut U) -> N;
    pub fn reovim_upcall_l4e_v_check_ro(a: N, b: U, c: usize) -> B;
    pub fn reovim_upcall_l4e_p_do_unlet(a: U, b: usize, c: B) -> N;
    pub fn reovim_upcall_l4e_p_var_redir_str(a: U, b: N);
    pub fn reovim_upcall_l4e_p_f_string(a: *mut crate::value::Value, b: *mut crate::value::Value);
    pub fn reovim_upcall_l4e_p_tv_tostring(a: *mut crate::value::Value, b: B) -> *mut u8;
    pub fn reovim_upcall_l4e_p_encode_list_write(a: V, b: U, c: usize);
    pub fn reovim_upcall_l4e_p_do_string_sub(
        a: *mut u8,
        b: usize,
        c: *mut u8,
        d: *mut u8,
        e: *mut crate::value::Value,
        f: U,
        g: *mut usize,
    ) -> *mut u8;
    pub fn reovim_upcall_l4e_p_get_v_event(a: *mut SavedEvent) -> *mut crate::value::Dict;
    pub fn reovim_upcall_l4e_p_restore_v_event(a: *mut crate::value::Dict, b: *mut SavedEvent);
    pub fn reovim_upcall_l4e_p_var_item_copy(
        a: CV,
        b: *const crate::value::Value,
        c: *mut crate::value::Value,
        d: B,
        e: N,
    ) -> N;
    pub fn reovim_upcall_l4e_p_set_selfdict(
        a: *mut crate::value::Value,
        b: *mut crate::value::Dict,
    );
    pub fn reovim_upcall_l4e_p_encode_vim_to_msgpack(a: V, b: *mut crate::value::Value, c: U) -> N;
    pub fn reovim_upcall_l4e_e_cb_copy(a: *mut Cb, b: *mut Cb);
    pub fn reovim_upcall_l4e_e_cb_free(a: *mut Cb);
    pub fn reovim_upcall_l4e_e_cb_put(a: *mut Cb, b: *mut Tv);
    pub fn reovim_upcall_l4e_e_cb_to_string(a: *mut Cb, b: V) -> *mut u8;
    pub fn reovim_upcall_l4e_e_cb_call(a: *mut Cb, b: N, c: *mut Tv, d: *mut Tv) -> B;
    pub fn reovim_upcall_l4e_e_cb_from_tv(a: *mut Cb, b: *const Tv) -> B;
    pub fn reovim_upcall_l4e_e_cb_set_ref(a: *mut Cb, b: N, c: *mut V, d: *mut V) -> B;
    pub fn reovim_upcall_l4e_e_string2float(a: U, b: *mut f64) -> usize;
    pub fn reovim_upcall_l4e_e_tv_check_dict(a: *const Tv, b: N) -> N;
    pub fn reovim_upcall_l4e_e_tv_check_nonempty_str(a: *const Tv, b: N) -> N;
    pub fn reovim_upcall_l4e_e_tv_check_nonnull_dict(a: *const Tv, b: N) -> N;
    pub fn reovim_upcall_l4e_e_tv_check_str(a: *const Tv, b: N) -> N;
    pub fn reovim_upcall_l4e_e_tv_check_str_or_nr(a: *const Tv) -> B;
    pub fn reovim_upcall_l4e_e_tv_dict_watcher_free(a: V);
    pub fn reovim_upcall_l4e_e_tv_dict_watcher_notify(
        a: *mut crate::value::Dict,
        b: U,
        c: *mut Tv,
        d: *mut Tv,
    );
    pub fn reovim_upcall_l4e_e_tv_get_lnum(a: *const Tv) -> N;
    pub fn reovim_upcall_l4e_e_tv_get_lnum_buf(a: *const Tv, b: CV) -> N;
    pub fn reovim_upcall_l4e_e_eval_expr_tv(a: *const Tv, b: B, c: *mut Tv, d: N, e: *mut Tv) -> N;
    pub fn reovim_upcall_l4e_e_func_equal(a: *mut Tv, b: *mut Tv, c: B) -> B;
    pub fn reovim_upcall_l4e_e_init_var_dict(
        a: *mut crate::value::Dict,
        b: *mut crate::value::DictItem,
        c: N,
    );
    pub fn reovim_upcall_l4e_e_list2fpos(
        a: *mut Tv,
        b: *mut crate::value::mbyte::Position,
        c: *mut N,
        d: *mut N,
        e: B,
    ) -> N;
    pub fn reovim_upcall_l4e_e_optval_as_tv(a: OptionValue, b: B) -> Tv;
    pub fn reovim_upcall_l4e_e_partial_unref(a: V);
    pub fn reovim_upcall_l4e_e_partial_name(a: CV) -> U;
    pub fn reovim_upcall_l4e_e_prepare_vimvar(a: N, b: *mut Tv);
    pub fn reovim_upcall_l4e_e_restore_vimvar(a: N, b: *const Tv);
    pub fn reovim_upcall_l4e_e_set_vim_var_list(a: N, b: *mut crate::value::List);
    pub fn reovim_upcall_l4e_e_skip_expr(a: *mut *mut u8, b: V) -> N;
    pub fn reovim_upcall_l4e_e_valid_varname(a: U) -> B;
    pub fn reovim_upcall_l4e_e_call_func_retlist(a: CV, b: N, c: V) -> V;
    pub fn reovim_upcall_l4e_e_call_func_retstr(a: CV, b: N, c: V) -> V;
    pub fn reovim_upcall_l4e_e_call_func(a: U, b: N, c: *mut Tv, d: N, e: *mut Tv, f: V) -> N;
    #[cfg(feature = "exitfree")]
    #[cfg(feature = "exitfree")]
    pub fn reovim_upcall_l4e_e_eval_clear();
    pub fn reovim_upcall_l4e_e_eval_expr(a: V, b: V) -> V;
    pub fn reovim_upcall_l4e_e_eval_foldexpr(a: CV, b: V) -> N;
    pub fn reovim_upcall_l4e_e_eval_foldtext(a: CV, b: V);
    pub fn reovim_upcall_l4e_e_eval_has_provider(a: U, b: B) -> B;
    pub fn reovim_upcall_l4e_e_eval_init();
    pub fn reovim_upcall_l4e_e_eval_to_string(a: V, b: B, c: B) -> V;
    pub fn reovim_upcall_l4e_e_eval_to_string_safe(a: V, b: B, c: B) -> V;
    pub fn reovim_upcall_l4e_e_get_echo_hl_id() -> N;
    pub fn reovim_upcall_l4e_e_last_set_msg(a: ScriptContext);
    pub fn reovim_upcall_l4e_e_set_argv_var(a: V, b: N);
    pub fn reovim_upcall_l4e_e_set_context_for_expr(a: V, b: V, c: N);
    pub fn reovim_upcall_l4e_e_timer_teardown();
    pub fn reovim_upcall_l4e_e_get_copy_id() -> N;
    pub fn reovim_upcall_l4e_e_gc_collect(a: B) -> B;
    pub fn reovim_upcall_l4e_e_gc_item(a: *mut Tv, b: N, c: V, d: V) -> B;
    pub fn reovim_upcall_l4e_e_set_ref_in_ht(a: *mut crate::hashtab::HashTable, b: N, c: V) -> B;
    pub fn reovim_upcall_l4e_e_set_ref_in_list_items(a: *mut crate::value::List, b: N, c: V) -> B;
    pub fn reovim_upcall_l4e_e_var_flavour(a: U) -> N;
    pub fn reovim_upcall_l4e_e_var_set_global(a: U, b: Tv);
    pub fn reovim_upcall_l4e_e_set_reg_var(a: N);
    pub fn reovim_upcall_l4e_e_get_globvar_ht() -> *mut crate::hashtab::HashTable;
    pub fn reovim_upcall_l4e_e_encode_tv2json(a: *mut Tv, b: *mut usize) -> *mut u8;
    pub fn reovim_upcall_l4e_e_dump_userfunc_stats();
    pub fn reovim_upcall_l4e_e_invoke_all_defer();
    pub fn reovim_upcall_l4e_e_user_add_defer(a: *mut u8, b: N, c: *mut Tv);
    pub fn reovim_upcall_l4e_e_user_can_add_defer() -> B;
    pub fn reovim_upcall_l4e_e_user_get_scriptlocal_funcname(a: *mut u8) -> *mut u8;
    pub fn reovim_upcall_l4e_e_func_ref(a: *mut u8);
    pub fn reovim_upcall_l4e_e_func_unref(a: *mut u8);
    pub fn reovim_upcall_l4e_e_save_funccal(a: V);
    pub fn reovim_upcall_l4e_e_restore_funccal();
    pub fn reovim_upcall_l4e_e_get_buf_arg(a: *mut Tv) -> V;
    pub fn reovim_upcall_l4e_e_tv_get_buf(a: *mut Tv, b: N) -> V;
    pub fn reovim_upcall_l4e_e_tv_get_buf_from_arg(a: *mut Tv) -> V;
    pub fn reovim_upcall_l4e_e_get_optional_window(a: *mut Tv, b: N) -> *mut u8;
    pub fn reovim_upcall_l4e_e_execute_common(a: *mut Tv, b: *mut Tv, c: N);
    pub fn reovim_upcall_l4e_e_eexe_mod_op(a: *mut Tv, b: *mut Tv, c: U) -> N;
    pub fn reovim_upcall_l4e_e_value_check_lock(a: N, b: U, c: usize) -> B;
    pub fn reovim_upcall_l4e_e_tv_check_blob(a: *const Tv, b: N) -> N;
    pub fn reovim_upcall_l4e_e_tv_check_list(a: *const Tv, b: N) -> N;
    // B8: calls from reovim-state into `reovim-command` (`command` and `arglist`).
    pub fn reovim_upcall_l4e_cmd_skip_vimgrep_pat(
        a: *mut u8,
        b: *mut *mut u8,
        c: *mut N,
    ) -> *mut u8;
    pub fn reovim_upcall_l4e_cmd_get_arglist_name(a: V, b: N) -> *mut u8;
    pub fn reovim_upcall_l4e_cmd_get_command_name(a: V, b: N) -> *mut u8;
    pub fn reovim_upcall_l4e_cmd_handle_did_throw();
    pub fn reovim_upcall_l4e_cmd_checkforcmd(a: *mut *mut u8, b: U, c: N) -> B;
    pub fn reovim_upcall_l4e_cmd_exec_normal_cmd(a: *mut u8, b: N, c: B);
    pub fn reovim_upcall_l4e_cmd_save_current_state(a: V) -> B;
    pub fn reovim_upcall_l4e_cmd_restore_current_state(a: V);
    pub fn reovim_upcall_l4e_cmd_source_getter() -> CV;
    pub fn reovim_upcall_l4e_cmd_getline_cookie(a: CV, b: V) -> V;
    pub fn reovim_upcall_l4e_cmd_getline_equal(a: CV, b: V, c: CV) -> B;
    pub fn reovim_upcall_l4e_cmd_set_ref_in_findfunc(a: N) -> B;
    pub fn reovim_upcall_l4e_cmd_exists(a: U) -> N;
    pub fn reovim_upcall_l4e_cmd_find_cmdline_var(a: U, b: *mut usize) -> isize;
    pub fn reovim_upcall_l4e_cmd_changedir_func(a: *mut u8, b: N) -> B;
    pub fn reovim_upcall_l4e_cmd_vim_mkdir_emsg(a: U, b: N) -> N;
    pub fn reovim_upcall_l4e_cmd_body_begin(a: V) -> V;
    pub fn reovim_upcall_l4e_cmd_body_run_pre(a: V);
    pub fn reovim_upcall_l4e_cmd_body_run_post(a: V, b: U) -> B;
    pub fn reovim_upcall_l4e_cmd_body_enter_try(a: V);
    pub fn reovim_upcall_l4e_cmd_body_enter_finally(a: V) -> V;
    pub fn reovim_upcall_l4e_cmd_body_leave_try(a: V, b: V, c: B) -> B;
    pub fn reovim_upcall_l4e_cmd_body_pending_free(a: V);
    pub fn reovim_upcall_l4e_cmd_body_end(a: V);
    // B9: calls from reovim-state into `reovim-expr` (`value::expression`).
    pub fn reovim_upcall_l4e_x_isfilec_or_wc(c: N) -> B;
    pub fn reovim_upcall_l4e_x_strcase_save(s: U, upper: B) -> *mut u8;
    pub fn reovim_upcall_l4e_x_getdigits_int(cursor: *mut *mut u8, strict: B, default: N) -> N;
    pub fn reovim_upcall_l4e_x_tv_check_for_string_arg(args: *const Tv, idx: N) -> N;
    pub fn reovim_upcall_l4e_x_tv_check_for_number_arg(args: *const Tv, idx: N) -> N;
    pub fn reovim_upcall_l4e_x_tv_check_for_string_or_number_arg(args: *const Tv, idx: N) -> N;
    pub fn reovim_upcall_l4e_x_tv_check_for_dict_arg(args: *const Tv, idx: N) -> N;
    pub fn reovim_upcall_l4e_x_tv_check_for_string_or_list_arg(args: *const Tv, idx: N) -> N;
    pub fn reovim_upcall_l4e_x_tv_dict2list(args: *mut Tv, ret: *mut Tv, what: N);
    pub fn reovim_upcall_l4e_x_get_v_event(saved: *mut SavedEvent) -> *mut Dict;
    pub fn reovim_upcall_l4e_x_restore_v_event(event: *mut Dict, saved: *mut SavedEvent);
    pub fn reovim_upcall_l4e_x_encode_tv2string(tv: *mut Tv, len: *mut usize) -> *mut u8;
    pub fn reovim_upcall_l4e_x_callback_call(
        cb: *mut Cb,
        argc: N,
        argv: *mut Tv,
        ret: *mut Tv,
    ) -> B;
    pub fn reovim_upcall_l4e_x_partial_name(partial: *mut Partial) -> *mut u8;
    pub fn reovim_upcall_l4e_x_var_wrong_func_name(name: U, new_var: B) -> B;
    pub fn reovim_upcall_l4e_x_global_dict() -> *mut Dict;
    pub fn reovim_upcall_l4e_x_get_copy_id() -> N;
    pub fn reovim_upcall_l4e_x_eval_to_number(expr: *mut u8, simple: B) -> i64;
    pub fn reovim_upcall_l4e_x_eval_to_bool(
        _h: CV,
        arg: *mut u8,
        error: *mut B,
        cmd: V,
        skip: B,
        simple: B,
    ) -> B;
    pub fn reovim_upcall_l4e_x_fill_evalarg_from_eap(_h: CV, arg: *mut EvalArg, cmd: V, skip: B);
    pub fn reovim_upcall_l4e_x_clear_evalarg(_h: CV, arg: *mut EvalArg, cmd: V);
    pub fn reovim_upcall_l4e_x_eval0(
        _h: CV,
        arg: *mut u8,
        ret: *mut Tv,
        cmd: V,
        ctx: *mut EvalArg,
    ) -> N;
    pub fn reovim_upcall_l4e_x_eval_to_string_skip(
        _h: CV,
        arg: *mut u8,
        cmd: V,
        skip: B,
    ) -> *mut u8;
    pub fn reovim_upcall_l4e_x_iteration_eval(
        _h: CV,
        arg: U,
        error: *mut B,
        cmd: V,
        ctx: *mut EvalArg,
    ) -> V;
    pub fn reovim_upcall_l4e_x_iteration_next(_h: CV, state: V, arg: *mut u8) -> B;
    pub fn reovim_upcall_l4e_x_iteration_free(_h: CV, state: V);
    pub fn reovim_upcall_l4e_x_free_for_info(state: V);
    pub fn reovim_upcall_l4e_x_user_call_func(
        key: U,
        len: N,
        result: *mut Tv,
        argc: N,
        argv: *mut Tv,
        exec: *mut FuncExec,
    ) -> N;
    pub fn reovim_upcall_l4e_x_user_get_funccal_local_ht() -> *mut HashTable;
    pub fn reovim_upcall_l4e_x_func_tbl_get() -> *mut HashTable;
    pub fn reovim_upcall_l4e_x_get_current_funccal() -> *mut Call;
    pub fn reovim_upcall_l4e_x_do_return(cmd: V, reanimate: B, is_cmd: B, value: V) -> B;
    pub fn reovim_upcall_l4e_x_get_return_cmd(value: V) -> *mut u8;
    pub fn reovim_upcall_l4e_x_get_user_func_name(ctx: V, idx: N) -> *mut u8;
    pub fn reovim_upcall_l4e_x_save_funccal(entry: *mut SavedCall);
    pub fn reovim_upcall_l4e_x_restore_funccal();
    pub fn reovim_upcall_l4e_x_set_vim_var_char(c: N);
    pub fn reovim_upcall_l4e_x_set_vim_var_string(idx: N, s: U, len: isize);
    pub fn reovim_upcall_l4e_x_set_vim_var_list(idx: N, list: *mut List);
    pub fn reovim_upcall_l4e_x_set_vim_var_nr(idx: N, v: i64);
    pub fn reovim_upcall_l4e_x_get_user_var_name(expand: CV, idx: N) -> *mut u8;
    pub fn reovim_upcall_l4e_x_del_menutrans_vars();
    pub fn reovim_upcall_l4e_x_ex_breakadd(eap: *mut ExCommand);
    pub fn reovim_upcall_l4e_x_dbg_check_skipped(eap: *mut ExCommand) -> B;
    pub fn reovim_upcall_l4e_x_dbg_find_breakpoint(file: B, fname: *mut u8, after: N) -> N;
    pub fn reovim_upcall_l4e_x_has_profiling(file: B, fname: *mut u8, fp: *mut B) -> B;
    pub fn reovim_upcall_l4e_x_dbg_breakpoint(name: *mut u8, lnum: N);
    pub fn reovim_upcall_l4e_x_get_expr_name(xp: V, idx: N) -> *mut u8;
    pub fn reovim_upcall_l4e_x_get_function_name(xp: V, idx: N) -> *mut u8;
    pub fn reovim_upcall_l4e_x_vars_new_script(index: N);
    pub fn reovim_upcall_l4e_highest_patch() -> i32;
    pub fn reovim_upcall_l4e_has_nvim_version(version_str: *const core::ffi::c_char) -> bool;
    pub fn reovim_upcall_l4e_has_vim_patch(n: i32, major_minor_version: i32) -> bool;
    pub fn reovim_upcall_l4e_list_in_columns(items: *const *const u8, size: i32, current: i32);
    pub fn reovim_upcall_l4e_x_modify_fname(
        src: *mut u8,
        tilde_file: B,
        usedlen: *mut usize,
        fnamep: *mut *mut u8,
        bufp: *mut *mut u8,
        fnamelen: *mut usize,
    ) -> N;
}

/// Link stubs for `cargo test -p reovim-state`: the real definitions live in upper crates.
#[cfg(test)]
mod link_test_stubs {
    #[allow(unused_imports)]
    use super::*;
    /// `chartab` is a 256-byte class table; message tests write into it.
    #[unsafe(export_name = "reovim_upcall_l4e_t_chartab")]
    pub(crate) unsafe extern "C-unwind" fn reovim_upcall_l4e_t_chartab() -> U {
        static mut CHARTAB: [u8; 256] = [0; 256];
        (&raw mut CHARTAB).cast()
    }
    crate::upcall_link_test_stubs! {
        reovim_upcall_l4e_e_call_func_retlist(CV, N, V) -> V;
        reovim_upcall_l4e_e_call_func_retstr(CV, N, V) -> V;
        reovim_upcall_l4e_e_cb_call(*mut Cb, N, *mut Tv, *mut Tv) -> B;
        reovim_upcall_l4e_e_cb_copy(*mut Cb, *mut Cb);
        reovim_upcall_l4e_e_cb_free(*mut Cb);
        reovim_upcall_l4e_e_cb_from_tv(*mut Cb, *const Tv) -> B;
        reovim_upcall_l4e_e_cb_to_string(*mut Cb, V) -> *mut u8;
        reovim_upcall_l4e_e_dump_userfunc_stats();
        reovim_upcall_l4e_e_eval_expr(V, V) -> V;
        reovim_upcall_l4e_e_eval_foldexpr(CV, V) -> N;
        reovim_upcall_l4e_e_eval_to_string(V, B, B) -> V;
        reovim_upcall_l4e_e_func_ref(*mut u8);
        reovim_upcall_l4e_e_func_unref(*mut u8);
        reovim_upcall_l4e_e_gc_collect(B) -> B;
        reovim_upcall_l4e_e_get_copy_id() -> N;
        reovim_upcall_l4e_e_get_globvar_ht() -> *mut crate::hashtab::HashTable;
        reovim_upcall_l4e_e_init_var_dict(*mut crate::value::Dict, *mut crate::value::DictItem, N);
        reovim_upcall_l4e_e_invoke_all_defer();
        reovim_upcall_l4e_e_last_set_msg(ScriptContext);
        reovim_upcall_l4e_e_optval_as_tv(OptionValue, B) -> Tv;
        reovim_upcall_l4e_e_partial_unref(V);
        reovim_upcall_l4e_e_restore_funccal();
        reovim_upcall_l4e_e_save_funccal(V);
        reovim_upcall_l4e_e_set_ref_in_ht(*mut crate::hashtab::HashTable, N, V) -> B;
        reovim_upcall_l4e_e_set_ref_in_list_items(*mut crate::value::List, N, V) -> B;
        reovim_upcall_l4e_e_set_vim_var_list(N, *mut crate::value::List);
        reovim_upcall_l4e_e_skip_expr(*mut *mut u8, V) -> N;
        reovim_upcall_l4e_e_timer_teardown();
        reovim_upcall_l4e_e_tv_dict_watcher_free(V);
        reovim_upcall_l4e_e_tv_dict_watcher_notify(*mut crate::value::Dict, U, *mut Tv, *mut Tv);
        reovim_upcall_l4e_e_user_get_scriptlocal_funcname(*mut u8) -> *mut u8;
        reovim_upcall_l4e_e_var_flavour(U) -> N;
        reovim_upcall_l4e_e_var_set_global(U, Tv);
        reovim_upcall_l4e_p_do_string_sub(*mut u8, usize, *mut u8, *mut u8, *mut crate::value::Value, U, *mut usize) -> *mut u8;
        reovim_upcall_l4e_p_do_unlet(U, usize, B) -> N;
        reovim_upcall_l4e_p_encode_list_write(V, U, usize);
        reovim_upcall_l4e_p_encode_vim_to_msgpack(V, *mut crate::value::Value, U) -> N;
        reovim_upcall_l4e_p_get_v_event(*mut SavedEvent) -> *mut crate::value::Dict;
        reovim_upcall_l4e_p_restore_v_event(*mut crate::value::Dict, *mut SavedEvent);
        reovim_upcall_l4e_p_var_redir_str(U, N);
        reovim_upcall_l4e_t_buf_init_chartab(V, B) -> N;
        reovim_upcall_l4e_t_char2cells(N) -> N;
        reovim_upcall_l4e_t_chartab_init() -> B;
        reovim_upcall_l4e_t_concat_str(U, U) -> *mut u8;
        reovim_upcall_l4e_t_fmt_overflow(U);
        reovim_upcall_l4e_t_getdigits_int(*mut *mut u8, B, N) -> N;
        reovim_upcall_l4e_t_parse_fmt_types(*mut *mut U, *mut N, U, *mut crate::value::Value) -> N;
        reovim_upcall_l4e_t_parse_isopt(U, V, B) -> N;
        reovim_upcall_l4e_t_ptr2cells(U) -> N;
        reovim_upcall_l4e_t_rem_backslash(U) -> B;
        reovim_upcall_l4e_t_shellescape(U, B, B) -> *mut u8;
        reovim_upcall_l4e_t_str_foldcase(U, N, *mut u8, N) -> *mut u8;
        reovim_upcall_l4e_t_trans_characters(*mut u8, N);
        reovim_upcall_l4e_t_transchar(N) -> *mut u8;
        reovim_upcall_l4e_t_transchar_buf() -> *mut u8;
        reovim_upcall_l4e_t_transchar_byte_buf(CV, N) -> *mut u8;
        reovim_upcall_l4e_t_try_getdigits(*mut *mut u8, *mut i64) -> B;
        reovim_upcall_l4e_t_tv_float(*mut crate::value::Value, *mut N) -> f64;
        reovim_upcall_l4e_t_tv_nr(*mut crate::value::Value, *mut N) -> i64;
        reovim_upcall_l4e_t_tv_ptr(*mut crate::value::Value, *mut N) -> CV;
        reovim_upcall_l4e_t_tv_str(*mut crate::value::Value, *mut N, *mut *mut u8) -> U;
        reovim_upcall_l4e_t_vim_isprintc(N) -> B;
        reovim_upcall_l4e_t_vim_iswordp_buf(U, V) -> B;
        reovim_upcall_l4e_v_charconvert(U, U, U, U) -> N;
        reovim_upcall_l4e_v_clear(*mut crate::hashtab::HashTable);
        reovim_upcall_l4e_v_diff(U, U, U);
        reovim_upcall_l4e_v_get_list(N) -> *mut crate::value::List;
        reovim_upcall_l4e_v_get_nr(N) -> i64;
        reovim_upcall_l4e_v_get_str(N) -> *mut u8;
        reovim_upcall_l4e_v_get_var_value(U) -> *mut u8;
        reovim_upcall_l4e_v_internal_str(U, *mut u8);
        reovim_upcall_l4e_v_reset_options();
        reovim_upcall_l4e_v_set_cmdarg(V, *mut u8) -> *mut u8;
        reovim_upcall_l4e_v_set_nr(N, i64);
        reovim_upcall_l4e_v_set_str(N, U, isize);
        reovim_upcall_l4e_v_set_tv(N, *mut crate::value::Value);
        reovim_upcall_l4e_v_set_type(N, N);
        reovim_upcall_l4e_v_unref_dict(*mut crate::value::Dict);
        reovim_upcall_l0_escape_text(U, U, core::ffi::c_char, B) -> *mut u8;
        reovim_upcall_l0_transchar(N) -> U;
        reovim_upcall_l3_getdigits_int(*mut *mut u8, B, N) -> N;
        reovim_upcall_l3_text_fname(N) -> B;
        vim_isprintc(N) -> B;
        reovim_upcall_l4e_x_vars_new_script(N);
        reovim_upcall_l4e_x_modify_fname(*mut u8, B, *mut usize, *mut *mut u8, *mut *mut u8, *mut usize) -> N;
        reovim_upcall_l4e_x_isfilec_or_wc(N) -> B;
        reovim_upcall_l4e_x_strcase_save(U, B) -> *mut u8;
        reovim_upcall_l4e_x_getdigits_int(*mut *mut u8, B, N) -> N;
        reovim_upcall_l4e_x_tv_check_for_string_arg(*const Tv, N) -> N;
        reovim_upcall_l4e_x_tv_check_for_number_arg(*const Tv, N) -> N;
        reovim_upcall_l4e_x_tv_check_for_string_or_number_arg(*const Tv, N) -> N;
        reovim_upcall_l4e_x_tv_check_for_dict_arg(*const Tv, N) -> N;
        reovim_upcall_l4e_x_tv_check_for_string_or_list_arg(*const Tv, N) -> N;
        reovim_upcall_l4e_x_tv_dict2list(*mut Tv, *mut Tv, N);
        reovim_upcall_l4e_x_get_v_event(*mut SavedEvent) -> *mut Dict;
        reovim_upcall_l4e_x_restore_v_event(*mut Dict, *mut SavedEvent);
        reovim_upcall_l4e_x_encode_tv2string(*mut Tv, *mut usize) -> *mut u8;
        reovim_upcall_l4e_x_callback_call(*mut Cb, N, *mut Tv, *mut Tv) -> B;
        reovim_upcall_l4e_x_partial_name(*mut Partial) -> *mut u8;
        reovim_upcall_l4e_x_var_wrong_func_name(U, B) -> B;
        reovim_upcall_l4e_x_global_dict() -> *mut Dict;
        reovim_upcall_l4e_x_get_copy_id() -> N;
        reovim_upcall_l4e_x_eval_to_number(*mut u8, B) -> i64;
        reovim_upcall_l4e_x_eval_to_bool(CV, *mut u8, *mut B, V, B, B) -> B;
        reovim_upcall_l4e_x_fill_evalarg_from_eap(CV, *mut EvalArg, V, B);
        reovim_upcall_l4e_x_clear_evalarg(CV, *mut EvalArg, V);
        reovim_upcall_l4e_x_eval0(CV, *mut u8, *mut Tv, V, *mut EvalArg) -> N;
        reovim_upcall_l4e_x_eval_to_string_skip(CV, *mut u8, V, B) -> *mut u8;
        reovim_upcall_l4e_x_iteration_eval(CV, U, *mut B, V, *mut EvalArg) -> V;
        reovim_upcall_l4e_x_iteration_next(CV, V, *mut u8) -> B;
        reovim_upcall_l4e_x_iteration_free(CV, V);
        reovim_upcall_l4e_x_free_for_info(V);
        reovim_upcall_l4e_x_user_call_func(U, N, *mut Tv, N, *mut Tv, *mut FuncExec) -> N;
        reovim_upcall_l4e_x_user_get_funccal_local_ht() -> *mut HashTable;
        reovim_upcall_l4e_x_func_tbl_get() -> *mut HashTable;
        reovim_upcall_l4e_x_get_current_funccal() -> *mut Call;
        reovim_upcall_l4e_x_do_return(V, B, B, V) -> B;
        reovim_upcall_l4e_x_get_return_cmd(V) -> *mut u8;
        reovim_upcall_l4e_x_get_user_func_name(V, N) -> *mut u8;
        reovim_upcall_l4e_x_save_funccal(*mut SavedCall);
        reovim_upcall_l4e_x_restore_funccal();
        reovim_upcall_l4e_x_set_vim_var_char(N);
        reovim_upcall_l4e_x_set_vim_var_string(N, U, isize);
        reovim_upcall_l4e_x_set_vim_var_list(N, *mut List);
        reovim_upcall_l4e_x_set_vim_var_nr(N, i64);
        reovim_upcall_l4e_x_get_user_var_name(CV, N) -> *mut u8;
        reovim_upcall_l4e_x_del_menutrans_vars();
        reovim_upcall_l4e_x_ex_breakadd(*mut ExCommand);
        reovim_upcall_l4e_x_dbg_check_skipped(*mut ExCommand) -> B;
        reovim_upcall_l4e_x_dbg_find_breakpoint(B, *mut u8, N) -> N;
        reovim_upcall_l4e_x_has_profiling(B, *mut u8, *mut B) -> B;
        reovim_upcall_l4e_x_dbg_breakpoint(*mut u8, N);
        reovim_upcall_l4e_x_get_expr_name(V, N) -> *mut u8;
        reovim_upcall_l4e_x_get_function_name(V, N) -> *mut u8;
        reovim_upcall_l3_do_cmdline_cmd(U);
        reovim_upcall_l4e_alist_unlink(V);
        reovim_upcall_l4e_append_redir(*mut u8, usize, U, U);
        reovim_upcall_l4e_check_arg_idx(V);
        reovim_upcall_l4e_cleanup_help_tags(N, *mut *mut u8);
        reovim_upcall_l4e_cmd_body_begin(V) -> V;
        reovim_upcall_l4e_cmd_body_end(V);
        reovim_upcall_l4e_cmd_body_enter_finally(V) -> V;
        reovim_upcall_l4e_cmd_body_enter_try(V);
        reovim_upcall_l4e_cmd_body_leave_try(V, V, B) -> B;
        reovim_upcall_l4e_cmd_body_pending_free(V);
        reovim_upcall_l4e_cmd_body_run_post(V, U) -> B;
        reovim_upcall_l4e_cmd_body_run_pre(V);
        reovim_upcall_l4e_cmd_can_abandon(V, B) -> B;
        reovim_upcall_l4e_cmd_changedir_func(*mut u8, N) -> B;
        reovim_upcall_l4e_cmd_check_nextcmd(*mut u8) -> *mut u8;
        reovim_upcall_l4e_cmd_close_terminal(V) -> B;
        reovim_upcall_l4e_cmd_dialog_changed(V, B);
        reovim_upcall_l4e_cmd_exists(U) -> N;
        reovim_upcall_l4e_cmd_expr_locked() -> B;
        reovim_upcall_l4e_cmd_find_cmdline_var(U, *mut usize) -> isize;
        reovim_upcall_l4e_cmd_find_nextcmd(U) -> *mut u8;
        reovim_upcall_l4e_cmd_get_arglist_name(V, N) -> *mut u8;
        reovim_upcall_l4e_cmd_get_command_name(V, N) -> *mut u8;
        reovim_upcall_l4e_cmd_getline_equal(CV, V, CV) -> B;
        reovim_upcall_l4e_cmd_handle_did_throw();
        reovim_upcall_l4e_cmd_set_ref_in_findfunc(N) -> B;
        reovim_upcall_l4e_cmd_skip_vimgrep_pat(*mut u8, *mut *mut u8, *mut N) -> *mut u8;
        reovim_upcall_l4e_cmd_sleep(i64, B);
        reovim_upcall_l4e_cmd_source_getter() -> CV;
        reovim_upcall_l4e_cmd_vim_mkdir_emsg(U, N) -> N;
        reovim_upcall_l4e_do_cmdline(*mut u8, Option<unsafe extern "C-unwind" fn(N, V, N, B) -> *mut u8>, V, N) -> N;
        reovim_upcall_l4e_do_cmdline_cmd(U) -> N;
        reovim_upcall_l4e_do_ecmd(N, *mut u8, *mut u8, *mut Exarg, N, N, V) -> N;
        reovim_upcall_l4e_eval_filename(*mut u8, U, *mut usize, *mut N, *mut U, *mut N, B) -> *mut u8;
        reovim_upcall_l4e_ex_range(U, *mut N, N) -> *mut u8;
        reovim_upcall_l4e_excmd_get_argt(N) -> u32;
        reovim_upcall_l4e_excmd_get_cmdidx(U, usize) -> N;
        reovim_upcall_l4e_execute_cmd(V, V, B) -> N;
        reovim_upcall_l4e_expand_argopt(*mut u8, V, V, *mut *mut *mut u8, *mut N) -> N;
        reovim_upcall_l4e_expand_filename(*mut Exarg, *mut *mut u8, *mut U) -> N;
        reovim_upcall_l4e_expand_findfunc(*mut u8, *mut *mut *mut u8, *mut N) -> N;
        reovim_upcall_l4e_expr_map_locked() -> B;
        reovim_upcall_l4e_filter_command(*mut u8, *mut u8, *mut u8, B) -> *mut u8;
        reovim_upcall_l4e_find_help_tags(U, *mut N, *mut *mut *mut u8, B) -> N;
        reovim_upcall_l4e_get_address(*mut Exarg, *mut *mut u8, N, B, B, N, N, *mut U) -> N;
        reovim_upcall_l4e_get_local_additions();
        reovim_upcall_l4e_get_pressedreturn() -> B;
        reovim_upcall_l4e_help_heuristic(U, N, B) -> N;
        reovim_upcall_l4e_parse_address(V, *mut U, B) -> N;
        reovim_upcall_l4e_parse_cmdline(*mut *mut u8, V, V, *mut U) -> B;
        reovim_upcall_l4e_parse_modifiers(V, *mut U, V, B) -> N;
        reovim_upcall_l4e_set_no_hlsearch(B);
        reovim_upcall_l4e_set_pressedreturn(B);
        reovim_upcall_l4e_setting_eval(*mut u8, B, B) -> *mut u8;
        reovim_upcall_l4e_skip_cmd_arg(*mut u8, B) -> *mut u8;
        reovim_upcall_l4e_sub_get_replacement(*mut Replacement);
        reovim_upcall_l4e_sub_set_replacement(Replacement);
        reovim_upcall_l4e_undo_cmdmod(V);
        reovim_upcall_l4e_write_rename(*mut u8) -> N;
        reovim_upcall_l4e_write_secure() -> B;
    }
}

/// Link stubs for `cargo test -p reovim-state`: these downcalls are defined in sibling crates.
#[cfg(test)]
mod link_test_stubs_split {
    #[allow(unused_imports)]
    use super::*;
    crate::upcall_link_test_stubs! {
        reovim_upcall_l3_regex_getdigits(*mut *mut u8, B, N) -> N;
        reovim_upcall_l3_regex_is_ident(N) -> B;
        reovim_upcall_l3_regex_is_file(N) -> B;
        reovim_upcall_l3_regex_word_text(*const u8, *const c_void) -> B;
        reovim_upcall_l4e_aborting() -> B;
        reovim_upcall_l4e_cause_errthrow(U, B, B, B, *mut B) -> B;
        reovim_upcall_l4e_compute_cmdrow();
        reovim_upcall_l4e_do_in_runtimepath(*mut u8, N, RtpCb, V) -> N;
        reovim_upcall_l4e_dump_source_stats();
        reovim_upcall_l4e_estack_pop();
        reovim_upcall_l4e_estack_push(N, *mut u8, N) -> V;
        reovim_upcall_l4e_estack_sfile(N) -> *mut u8;
        reovim_upcall_l4e_globpath(*mut u8, *mut u8, *mut crate::garray::GArray, N, B);
        reovim_upcall_l4e_min_vim_version() -> N;
        reovim_upcall_l4e_profile_dump();
        reovim_upcall_l4e_profile_passed_limit(u64) -> B;
        reovim_upcall_l4e_time_finish();
        reovim_upcall_l4e_uc_clear(V);
    }
}
