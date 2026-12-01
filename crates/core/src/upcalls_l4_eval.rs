//! Link-time downcalls from L0-L3 into L4 `eval` (C6b).
use crate::value::abi_types::{CommandExprAst, Exarg, Replacement};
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
}
