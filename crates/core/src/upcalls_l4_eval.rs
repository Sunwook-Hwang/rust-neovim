//! Link-time downcalls from L0-L3 into L4 `eval` (C6b).
use crate::value::abi_types::{CommandExprAst, Exarg, OptionValue, Replacement, ScriptContext};
type Cb = crate::value::Callback;
type Tv = crate::value::Value;
type Dict = crate::value::Dict;
type HashTable = crate::hashtab::HashTable;
use crate::value::expr_types::{Call, FuncExec, Function};
use core::ffi::c_void;
use reovim_base::line_source::LineSource;
use reovim_base::typed_refs::LiveBufferMut;
type B = bool;
type N = i32;
type V = *mut c_void;
type CV = *const c_void;
type U = *const u8;
type Clock = extern "C" fn() -> u64;
type RtpCb = unsafe extern "C" fn(N, *mut *mut u8, B, V) -> B;

unsafe extern "C-unwind" {
    pub fn reovim_upcall_l4e_alist_unlink(a: V);
    pub fn reovim_upcall_l4e_check_arg_idx(a: V);
    pub safe fn reovim_upcall_l4e_compl_use_pum(a: B) -> B;
    pub safe fn reovim_upcall_l4e_cmdline_last_prompt_id() -> u32;
    pub fn reovim_upcall_l4e_init_incsearch(a: V);
    pub safe fn reovim_upcall_l4e_ui_ext_cmdline_hide(a: B);
    pub safe fn reovim_upcall_l4e_check_opt_wim() -> N;
    pub safe fn reovim_upcall_l4e_cmdline_edit_key() -> *mut N;
    pub fn reovim_upcall_l4e_uc_clear(a: V);
    pub safe fn reovim_upcall_l4e_should_abort(a: N) -> B;
    pub fn reovim_upcall_l4e_cause_errthrow(a: U, b: B, c: B, d: B, e: *mut B) -> B;
    pub fn reovim_upcall_l4e_enter_cleanup(a: V);
    pub fn reovim_upcall_l4e_leave_cleanup(a: V);
    pub fn reovim_upcall_l4e_put_eol(a: V) -> N;
    pub fn reovim_upcall_l4e_put_line(a: V, b: U) -> N;
    pub safe fn reovim_upcall_l4e_profile_dump();
    pub safe fn reovim_upcall_l4e_time_finish();
    pub safe fn reovim_upcall_l4e_profile_passed_limit(a: u64) -> B;
    pub fn reovim_upcall_l4e_profile_setlimit(a: i64, b: Clock) -> u64;
    pub fn reovim_upcall_l4e_time_init(a: U, b: U);
    pub fn reovim_upcall_l4e_time_start(a: U);
    pub fn reovim_upcall_l4e_estack_push(a: N, b: *mut u8, c: N) -> V;
    pub fn reovim_upcall_l4e_runtimepath_default(a: B) -> *mut u8;
    pub fn reovim_upcall_l4e_do_in_runtimepath(a: *mut u8, b: N, c: RtpCb, d: V) -> N;
    pub safe fn reovim_upcall_l4e_runtime_init();
    pub safe fn reovim_upcall_l4e_estack_init();
    pub safe fn reovim_upcall_l4e_load_plugins();
    pub safe fn reovim_upcall_l4e_list_version();
    pub safe fn reovim_upcall_l4e_min_vim_version() -> N;
    pub fn reovim_upcall_l4e_viml_free_ast(a: CommandExprAst);
    pub fn reovim_upcall_l4e_viml_parse(a: V, b: N) -> CommandExprAst;
    pub fn reovim_upcall_l4e_viml_destroy(a: V);
    pub fn reovim_upcall_l4e_viml_init_simple(a: V, b: V, c: V);

    // C6b-1b: command
    pub fn reovim_upcall_l4e_expand_sfile(a: *mut u8) -> *mut u8;
    pub safe fn reovim_upcall_l4e_get_pressedreturn() -> B;
    pub safe fn reovim_upcall_l4e_set_pressedreturn(a: B);
    pub fn reovim_upcall_l4e_append_redir(a: *mut u8, b: usize, c: U, d: U);
    pub fn reovim_upcall_l4e_ex_errmsg(a: U, b: U) -> *mut u8;
    pub fn reovim_upcall_l4e_cmd_find_nextcmd(a: U) -> *mut u8;
    pub fn reovim_upcall_l4e_cmd_check_nextcmd(a: *mut u8) -> *mut u8;
    pub safe fn reovim_upcall_l4e_set_no_hlsearch(a: B);
    pub safe fn reovim_upcall_l4e_cmd_sleep(a: i64, b: B);
    pub safe fn reovim_upcall_l4e_cmd_expr_locked() -> B;
    pub fn reovim_upcall_l4e_write_rename(a: *mut u8) -> N;
    pub safe fn reovim_upcall_l4e_excmd_get_argt(a: N) -> u32;
    pub fn reovim_upcall_l4e_execute_cmd(a: V, b: V, c: B) -> N;
    pub fn reovim_upcall_l4e_skip_cmd_arg(a: *mut u8, b: B) -> *mut u8;
    pub fn reovim_upcall_l4e_undo_cmdmod(a: V);
    pub safe fn reovim_upcall_l4e_write_secure() -> B;
    pub fn reovim_upcall_l4e_filter_command(a: *mut u8, b: *mut u8, c: *mut u8, d: B) -> *mut u8;
    pub safe fn reovim_upcall_l4e_cmd_autowrite_all();
    pub fn reovim_upcall_l4e_eval_filename(
        a: *mut u8,
        b: U,
        c: *mut usize,
        d: *mut N,
        e: *mut U,
        f: *mut N,
        g: B,
    ) -> *mut u8;
    pub safe fn reovim_upcall_l4e_cmd_is_loclist(a: N) -> B;
    pub fn reovim_upcall_l4e_cmd_can_abandon(a: V, b: B) -> B;
    pub fn reovim_upcall_l4e_filter_append_redir(a: *mut u8, b: usize, c: U, d: U);
    pub fn reovim_upcall_l4e_do_shell(a: *mut u8, b: N);
    pub fn reovim_upcall_l4e_vimgrep_pattern(a: *mut u8, b: *mut *mut u8, c: *mut N) -> *mut u8;
    pub safe fn reovim_upcall_l4e_sub_message(a: B) -> B;
    pub safe fn reovim_upcall_l4e_prepare_tagpreview(a: B) -> B;
    pub fn reovim_upcall_l4e_getfile(a: N, b: *mut u8, c: *mut u8, d: B, e: N, f: B) -> N;
    pub safe fn reovim_upcall_l4e_sub_set_replacement(a: Replacement);
    pub safe fn reovim_upcall_l4e_filetype_maybe_enable();
    pub safe fn reovim_upcall_l4e_filetype_plugin_enable();
    pub safe fn reovim_upcall_l4e_free_cd_dir();
    pub safe fn reovim_upcall_l4e_expr_map_locked() -> B;
    pub fn reovim_upcall_l4e_cmd_dialog_changed(a: V, b: B);
    pub safe fn reovim_upcall_l4e_ex_new_tab();
    pub fn reovim_upcall_l4e_cmd_close_terminal(a: V) -> B;
    pub fn reovim_upcall_l4e_autowrite(a: V, b: B) -> N;
    pub safe fn reovim_upcall_l4e_get_local_additions();
    pub fn reovim_upcall_l4e_setting_eval(a: *mut u8, b: B, c: B) -> *mut u8;

    // C6b-2a: value::expression::text
    pub fn reovim_upcall_l4e_t_chartab() -> U;
    pub safe fn reovim_upcall_l4e_t_vim_isprintc(a: N) -> B;
    pub safe fn reovim_upcall_l4e_t_vim_iswordc(a: N) -> B;
    pub fn reovim_upcall_l4e_t_vim_iswordp(a: U) -> B;
    pub fn reovim_upcall_l4e_t_vim_iswordp_buf(a: U, b: V) -> B;
    pub fn reovim_upcall_l4e_t_ptr2cells(a: U) -> N;
    pub safe fn reovim_upcall_l4e_t_char2cells(a: N) -> N;
    pub fn reovim_upcall_l4e_t_rem_backslash(a: U) -> B;
    pub safe fn reovim_upcall_l4e_t_transchar(a: N, b: &mut [u8; 11]);
    pub fn reovim_upcall_l4e_t_transchar_byte_buf(a: CV, b: N) -> *mut u8;
    pub fn reovim_upcall_l4e_t_trans_characters(a: *mut u8, b: N);
    pub fn reovim_upcall_l4e_t_backslash_halve_save(a: U) -> *mut u8;
    pub fn reovim_upcall_l4e_t_vim_strsize(a: U) -> N;
    pub fn reovim_upcall_l4e_t_vim_strnsize(a: U, b: N) -> N;
    pub safe fn reovim_upcall_l4e_t_getwhitecols_curline() -> isize;
    pub safe fn reovim_upcall_l4e_t_buf_init_chartab(
        buffer: &mut LiveBufferMut<'_>,
        global: B,
    ) -> B;
    pub fn reovim_upcall_l4e_t_shellescape(a: U, b: B, c: B) -> *mut u8;
    pub fn reovim_upcall_l4e_t_strcase_save(a: U, b: B) -> *mut u8;
    pub fn reovim_upcall_l4e_t_f_charclass(a: V, b: V, c: *const u64, d: crate::unicode::Property);
    pub fn reovim_upcall_l4e_t_transstr(a: U, b: B) -> *mut u8;
    pub fn reovim_upcall_l4e_t_transchar_buf() -> *mut u8;
    pub fn reovim_upcall_l4e_t_chartab_init() -> B;

    // C6b-2b: value::expression::evaluator::{vars, parser}
    pub safe fn reovim_upcall_l4e_v_get_nr(a: N) -> i64;
    pub fn reovim_upcall_l4e_v_get_str(a: N) -> *mut u8;
    pub safe fn reovim_upcall_l4e_v_set_nr(a: N, b: i64);
    pub fn reovim_upcall_l4e_v_set_str(a: N, b: U, c: isize);
    pub safe fn reovim_upcall_l4e_v_set_type(a: N, b: N);
    pub fn reovim_upcall_l4e_v_set_tv(a: N, b: *mut crate::value::Value);
    pub safe fn reovim_upcall_l4e_v_set_char(a: N);
    pub fn reovim_upcall_l4e_v_clear(a: *mut crate::hashtab::HashTable);
    pub fn reovim_upcall_l4e_v_diff(a: U, b: U, c: U);
    pub fn reovim_upcall_l4e_v_patch(a: U, b: U, c: U);
    pub fn reovim_upcall_l4e_v_charconvert(a: U, b: U, c: U, d: U) -> N;
    pub fn reovim_upcall_l4e_v_get_var_value(a: U) -> *mut u8;
    pub safe fn reovim_upcall_l4e_v_reset_options();
    pub fn reovim_upcall_l4e_v_get_global_dict() -> *mut crate::value::Dict;
    pub fn reovim_upcall_l4e_v_internal_str(a: U, b: *mut u8);
    pub fn reovim_upcall_l4e_p_var_redir_str(a: U, b: N);
    pub fn reovim_upcall_l4e_p_tv_tostring(a: *mut crate::value::Value, b: B) -> *mut u8;
    pub fn reovim_upcall_l4e_e_cb_put(a: *mut Cb, b: *mut Tv);
    pub fn reovim_upcall_l4e_e_string2float(a: U, b: *mut f64) -> usize;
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
    pub safe fn reovim_upcall_l4e_e_prepare_vimvar(a: N) -> Tv;
    pub safe fn reovim_upcall_l4e_e_restore_vimvar(a: N, b: Tv);
    pub fn reovim_upcall_l4e_e_skip_expr(a: *mut *mut u8, b: V) -> N;
    pub fn reovim_upcall_l4e_e_call_func_retlist(a: CV, b: N, c: V) -> V;
    pub fn reovim_upcall_l4e_e_call_func_retstr(a: CV, b: N, c: V) -> V;
    pub fn reovim_upcall_l4e_e_eval_foldexpr(a: CV, b: V) -> N;
    pub fn reovim_upcall_l4e_e_eval_foldtext(a: CV, b: V);
    pub fn reovim_upcall_l4e_e_eval_has_provider(a: U, b: B) -> B;
    pub safe fn reovim_upcall_l4e_e_eval_init();
    pub fn reovim_upcall_l4e_e_eval_to_string(a: V, b: B, c: B) -> V;
    pub fn reovim_upcall_l4e_e_eval_to_string_safe(a: V, b: B, c: B) -> V;
    pub safe fn reovim_upcall_l4e_e_get_echo_hl_id() -> N;
    pub safe fn reovim_upcall_l4e_e_last_set_msg(a: ScriptContext);
    pub fn reovim_upcall_l4e_e_set_argv_var(a: V, b: N);
    pub safe fn reovim_upcall_l4e_e_timer_teardown();
    pub safe fn reovim_upcall_l4e_e_gc_collect(a: B) -> B;
    pub fn reovim_upcall_l4e_e_gc_item(a: *mut Tv, b: N, c: V, d: V) -> B;
    pub safe fn reovim_upcall_l4e_e_set_reg_var(a: N);
    pub safe fn reovim_upcall_l4e_e_dump_userfunc_stats();
    pub safe fn reovim_upcall_l4e_e_invoke_all_defer();
    pub fn reovim_upcall_l4e_e_user_add_defer(a: *mut u8, b: N, c: *mut Tv);
    pub safe fn reovim_upcall_l4e_e_user_can_add_defer() -> B;
    pub fn reovim_upcall_l4e_e_user_get_scriptlocal_funcname(a: *mut u8) -> *mut u8;
    pub fn reovim_upcall_l4e_e_get_buf_arg(a: *mut Tv) -> V;
    pub fn reovim_upcall_l4e_e_tv_get_buf(a: *mut Tv, b: N) -> V;
    pub fn reovim_upcall_l4e_e_tv_get_buf_from_arg(a: *mut Tv) -> V;
    pub fn reovim_upcall_l4e_e_execute_common(a: *mut Tv, b: *mut Tv, c: N);
    // B8: calls from reovim-state into `reovim-command` (`command` and `arglist`).
    pub fn reovim_upcall_l4e_cmd_skip_vimgrep_pat(
        a: *mut u8,
        b: *mut *mut u8,
        c: *mut N,
    ) -> *mut u8;
    pub safe fn reovim_upcall_l4e_cmd_handle_did_throw();
    pub fn reovim_upcall_l4e_cmd_find_cmdline_var(a: U, b: *mut usize) -> isize;
    pub fn reovim_upcall_l4e_cmd_changedir_func(a: *mut u8, b: N) -> B;
    pub fn reovim_upcall_l4e_cmd_vim_mkdir_emsg(a: U, b: N) -> N;
    pub fn reovim_upcall_l4e_cmd_body_run_pre(a: V);
    pub fn reovim_upcall_l4e_cmd_body_run_post(a: V, b: U) -> B;
    pub fn reovim_upcall_l4e_cmd_body_enter_try(a: V);
    pub fn reovim_upcall_l4e_cmd_body_enter_finally(a: V) -> V;
    pub fn reovim_upcall_l4e_cmd_body_leave_try(a: V, b: V, c: B) -> B;
    pub fn reovim_upcall_l4e_cmd_body_pending_free(a: V);
    pub fn reovim_upcall_l4e_cmd_body_end(a: V);
    // B9: calls from reovim-state into `reovim-expr` (`value::expression`).
    pub safe fn reovim_upcall_l4e_x_isfilec_or_wc(c: N) -> B;
    pub safe fn reovim_upcall_l4e_x_get_copy_id() -> N;
    pub fn reovim_upcall_l4e_x_func_tbl_get() -> *mut HashTable;
    pub fn reovim_upcall_l4e_x_set_vim_var_char(c: N);
    pub safe fn reovim_upcall_l4e_highest_patch() -> i32;
    pub fn reovim_upcall_l4e_has_nvim_version(version_str: *const core::ffi::c_char) -> bool;
    pub safe fn reovim_upcall_l4e_has_vim_patch(n: i32, major_minor_version: i32) -> bool;
    pub fn reovim_upcall_l4e_x_modify_fname(
        src: *mut u8,
        tilde_file: B,
        usedlen: *mut usize,
        fnamep: *mut *mut u8,
        bufp: *mut *mut u8,
        fnamelen: *mut usize,
    ) -> N;
}

// References of callbacks, functions and command arguments: both sides are Rust, so the reference types say what each one needs.
unsafe extern "Rust" {
    pub fn reovim_upcall_l4e_do_ecmd(
        a: N,
        b: *mut u8,
        c: *mut u8,
        d: *mut Exarg,
        e: N,
        f: N,
        g: V,
    ) -> N;
    /// Expands special names and wildcards in the argument of `command`, whose line is replaced.
    pub safe fn reovim_upcall_l4e_expand_filename(
        command: &mut crate::value::ex_command::ExCommand<'_>,
    ) -> Result<(), Option<&'static core::ffi::CStr>>;
    /// Runs `:edit` or a command like it; `old_window` was current before it split, or is null.
    pub safe fn reovim_upcall_l4e_do_exedit(
        command: &mut crate::value::ex_command::ExCommand<'_>,
        old_window: V,
    );
    pub safe fn reovim_upcall_l4e_ex_file(command: &mut crate::value::ex_command::ExCommand<'_>);
    pub safe fn reovim_upcall_l4e_ex_cd(command: &mut crate::value::ex_command::ExCommand<'_>);
    /// The line of the address at the start of `text`, `i32::MAX` without one, and its length.
    pub safe fn reovim_upcall_l4e_get_address(
        text: &core::ffi::CStr,
        request: &crate::value::ex_command::AddressRequest,
    ) -> Result<(i32, usize), Option<&'static core::ffi::CStr>>;
    /// Moves the command line past the modifiers in front of the command.
    pub safe fn reovim_upcall_l4e_skip_modifiers(
        command: &mut crate::value::ex_command::ExCommand<'_>,
    );
    /// Moves the command line past the addresses, which become the range of the command.
    pub safe fn reovim_upcall_l4e_parse_address(
        command: &mut crate::value::ex_command::ExCommand<'_>,
        silent: bool,
    ) -> Result<(), Option<&'static core::ffi::CStr>>;
    pub safe fn reovim_upcall_l4e_x_ex_breakadd(
        command: &mut crate::value::ex_command::ExCommand<'_>,
    );
    pub safe fn reovim_upcall_l4e_x_dbg_check_skipped(
        command: &mut crate::value::ex_command::ExCommand<'_>,
    ) -> B;
    pub safe fn reovim_upcall_l4e_cmd_body_begin(level: N, aborts: B) -> V;
    /// Whether `text` is a list of characters in the format of 'isident' and 'iskeyword'.
    pub safe fn reovim_upcall_l4e_t_valid_isopt(text: &[u8]) -> B;
    pub fn reovim_upcall_l4e_v_get_list(a: N) -> *mut crate::value::List;
    /// Reads the here-document whose marker is at byte `at` of the argument of `command`; `None`
    /// when it is wrong.
    pub safe fn reovim_upcall_l4e_v_heredoc(
        command: &mut crate::value::ex_command::ExCommand<'_>,
        at: usize,
        script: B,
    ) -> Option<crate::value::owned::OwnedList>;
    pub fn reovim_upcall_l4e_v_spell_expr(a: U, b: *mut u8) -> *mut crate::value::List;
    pub fn reovim_upcall_l4e_v_spellword(a: *mut crate::value::List, b: *mut U) -> N;
    /// Puts `value` into the `v:` variable at `index`.
    pub safe fn reovim_upcall_l4e_e_set_vim_var(index: N, value: Tv);
    /// Frees a function that nothing refers to any more and that does not run.
    pub fn reovim_upcall_l4e_x_free_function(function: *mut Function);
    pub fn reovim_upcall_l4e_x_user_call_func(
        key: U,
        len: N,
        result: *mut Tv,
        argc: N,
        argv: *mut Tv,
        exec: *mut FuncExec,
    ) -> N;
    pub fn reovim_upcall_l4e_x_get_current_funccal() -> *mut Call;
    pub safe fn reovim_upcall_l4e_do_cmdline_cmd(command: &core::ffi::CStr) -> N;
    /// Reads the command line of `command`; `parsed` is the parse information of the command crate.
    pub fn reovim_upcall_l4e_parse_cmdline(
        command: &mut crate::value::ex_command::ExCommand<'_>,
        parsed: V,
    ) -> B;
    /// What `exists(':name')` gives.
    pub safe fn reovim_upcall_l4e_cmd_exists(name: &[u8]) -> N;
    /// What `fullcommand()` gives for `text`.
    pub safe fn reovim_upcall_l4e_full_command_name(text: &[u8]) -> Option<Vec<u8>>;
    /// The command that the first `length` bytes of `name` abbreviate.
    pub safe fn reovim_upcall_l4e_excmd_get_cmdidx(name: &[u8], length: usize) -> N;
    pub safe fn reovim_upcall_l4e_run_lines(
        line: Option<&core::ffi::CStr>,
        source: Option<&dyn LineSource>,
        flags: N,
    ) -> N;
    /// The dictionary of `v:event`.
    pub safe fn reovim_upcall_l4e_v_event() -> crate::value::owned::OwnedDict;
    pub safe fn reovim_upcall_l4e_p_do_unlet(name: &core::ffi::CStr, force: B) -> B;
    pub safe fn reovim_upcall_l4e_e_cb_from_tv(value: &Tv) -> Option<Cb>;
    pub safe fn reovim_upcall_l4e_e_cb_copy(from: &Cb) -> Cb;
    pub safe fn reovim_upcall_l4e_x_get_return_cmd(value: Option<&Tv>) -> Vec<u8>;
    /// `value` as `string()` gives it.
    pub safe fn reovim_upcall_l4e_x_string_of(value: &Tv) -> Vec<u8>;
    /// Adds bytes to a List as lines of a file.
    pub safe fn reovim_upcall_l4e_x_append_lines(list: &mut crate::value::List, bytes: &[u8]);
    pub safe fn reovim_upcall_l4e_e_cb_free(callback: &mut Cb);
    /// Marks what `callback` refers to for the garbage collection with `copy_id`. Gives whether to
    /// stop that.
    pub safe fn reovim_upcall_l4e_e_cb_mark(callback: &Cb, copy_id: i32) -> bool;
    /// Calls `callback` with all of `args` but the last, which has no value.
    pub safe fn reovim_upcall_l4e_e_cb_call(callback: &Cb, args: &mut [Tv], ret: &mut Tv) -> bool;
    pub safe fn reovim_upcall_l4e_e_func_ref(name: &core::ffi::CStr);
    pub safe fn reovim_upcall_l4e_e_func_unref(name: &core::ffi::CStr);
    pub safe fn reovim_upcall_l4e_x_refuses_function(dict: &Dict, name: &core::ffi::CStr) -> B;
    /// The list of the keys (`what` 0) or values (1) of the dictionary in `args`.
    pub safe fn reovim_upcall_l4e_x_tv_dict2list(args: &[Tv], result: &mut Tv, what: N);
    /// Binds `dict` as `self` to the function that `value` refers to, if that takes one.
    pub safe fn reovim_upcall_l4e_p_set_selfdict(value: &mut Tv, dict: &mut Dict);
    /// `a op b` in the place of `a`, for an operator like `+=`; 0 after an error message.
    pub safe fn reovim_upcall_l4e_e_eexe_mod_op(a: &mut Tv, b: &Tv, op: &core::ffi::CStr) -> N;
    /// Sets what the expression argument of `command` completes to.
    pub safe fn reovim_upcall_l4e_e_set_context_for_expr(
        xp: &reovim_base::expand::Expand,
        argument: &core::ffi::CStr,
        command: N,
    );
    /// Sets what the argument of `:runtime` completes to.
    pub safe fn reovim_upcall_l4e_set_ctx_runtime_cmd(
        xp: &reovim_base::expand::Expand,
        argument: &core::ffi::CStr,
    );
}

// The names that the generic completion asks for one at a time: the completion is lent, so the
// Rust ABI is used.
unsafe extern "Rust" {
    /// The value of `text`, which must be one expression; `None` after an error.
    pub safe fn reovim_upcall_l4e_e_eval_expr(text: &core::ffi::CStr) -> Option<Tv>;
    /// The value of the argument of `command`; `None` after an error.
    pub safe fn reovim_upcall_l4e_e_eval_argument(
        command: &mut crate::value::ex_command::ExCommand<'_>,
    ) -> Option<Tv>;
    /// Calls `expr`, or evaluates its text, with the first `argc` of `args`, which has one more slot.
    pub safe fn reovim_upcall_l4e_e_eval_expr_tv(
        expr: &Tv,
        want_func: B,
        args: &mut [Tv],
        argc: usize,
        ret: &mut Tv,
    ) -> B;
    /// Adds the file `name` of the command line to the global argument list.
    pub safe fn reovim_upcall_l4e_alist_add(name: &core::ffi::CStr, use_curbuf: B);
    /// Lists `items` in columns, with `[]` around the one at `current`.
    pub safe fn reovim_upcall_l4e_list_in_columns(items: &[&core::ffi::CStr], current: i32);
    /// The files that the arguments in `text` name; `'wildignore'` counts when `wildignore`.
    pub safe fn reovim_upcall_l4e_alist_exp(
        text: &core::ffi::CStr,
        wildignore: B,
    ) -> Option<reovim_base::found_names::FoundNames>;
    /// The names that `'findfunc'` gives for `pattern`.
    pub safe fn reovim_upcall_l4e_expand_findfunc(
        pattern: &core::ffi::CStr,
    ) -> Option<reovim_base::found_names::FoundNames>;
    /// Adds the files that `file` matches in each directory of `path`.
    pub safe fn reovim_upcall_l4e_globpath(
        path: &[u8],
        file: &[u8],
        found: &mut reovim_base::found_names::FoundNames,
        options: N,
        directories: B,
    );
    /// The scripts in the runtime directories `names` that start with `pattern`.
    pub safe fn reovim_upcall_l4e_expand_rt_dir(
        pattern: &core::ffi::CStr,
        flags: N,
        names: &[&core::ffi::CStr],
    ) -> Option<reovim_base::found_names::FoundNames>;
    /// The optional packages that start with `pattern`.
    pub safe fn reovim_upcall_l4e_expand_packadd_dir(
        pattern: &core::ffi::CStr,
    ) -> Option<reovim_base::found_names::FoundNames>;
    /// What the argument `pattern` of `:runtime` completes to.
    pub safe fn reovim_upcall_l4e_expand_runtime_cmd(
        pattern: &core::ffi::CStr,
    ) -> Option<reovim_base::found_names::FoundNames>;
    pub safe fn reovim_upcall_l4e_expand_argopt(
        typed: &core::ffi::CStr,
        xp: &reovim_base::expand::Expand,
        matches: &mut reovim_base::found_names::NameMatches<'_>,
    ) -> Option<reovim_base::found_names::FoundNames>;
    pub safe fn reovim_upcall_l4e_cmd_get_arglist_name(
        a: &reovim_base::expand::Expand,
        b: N,
    ) -> *mut u8;
    pub safe fn reovim_upcall_l4e_cmd_get_command_name(
        a: &reovim_base::expand::Expand,
        b: N,
    ) -> *mut u8;
    pub safe fn reovim_upcall_l4e_x_get_user_func_name(
        ctx: &reovim_base::expand::Expand,
        idx: N,
    ) -> *mut u8;
    pub safe fn reovim_upcall_l4e_x_get_user_var_name(
        expand: &reovim_base::expand::Expand,
        idx: N,
    ) -> *mut u8;
    pub safe fn reovim_upcall_l4e_x_get_expr_name(
        xp: &reovim_base::expand::Expand,
        idx: N,
    ) -> *mut u8;
    pub safe fn reovim_upcall_l4e_x_get_function_name(
        xp: &reovim_base::expand::Expand,
        idx: N,
    ) -> *mut u8;
}

/// Link stubs for `cargo test -p reovim-state`: the real definitions live in upper crates.
#[cfg(test)]
mod link_test_stubs {

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_alist_add(_: &core::ffi::CStr, _: B) {}

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_list_in_columns(_: &[&core::ffi::CStr], _: i32) {}

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_alist_exp(
        _: &core::ffi::CStr,
        _: B,
    ) -> Option<reovim_base::found_names::FoundNames> {
        None
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_expand_findfunc(
        _: &core::ffi::CStr,
    ) -> Option<reovim_base::found_names::FoundNames> {
        None
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_globpath(
        _: &[u8],
        _: &[u8],
        _: &mut reovim_base::found_names::FoundNames,
        _: N,
        _: B,
    ) {
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_expand_argopt(
        _: &core::ffi::CStr,
        _: &reovim_base::expand::Expand,
        _: &mut reovim_base::found_names::NameMatches<'_>,
    ) -> Option<reovim_base::found_names::FoundNames> {
        None
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_cmd_get_arglist_name(
        _: &reovim_base::expand::Expand,
        _: N,
    ) -> *mut u8 {
        core::ptr::null_mut()
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_cmd_get_command_name(
        _: &reovim_base::expand::Expand,
        _: N,
    ) -> *mut u8 {
        core::ptr::null_mut()
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_x_get_user_func_name(
        _: &reovim_base::expand::Expand,
        _: N,
    ) -> *mut u8 {
        core::ptr::null_mut()
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_x_get_user_var_name(_: &reovim_base::expand::Expand, _: N) -> *mut u8 {
        core::ptr::null_mut()
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_x_get_expr_name(_: &reovim_base::expand::Expand, _: N) -> *mut u8 {
        core::ptr::null_mut()
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_x_get_function_name(_: &reovim_base::expand::Expand, _: N) -> *mut u8 {
        core::ptr::null_mut()
    }

    #[allow(unused_imports)]
    use super::*;
    /// `chartab` is a 256-byte class table; message tests write into it.
    #[unsafe(export_name = "reovim_upcall_l4e_t_chartab")]
    pub(crate) unsafe extern "C-unwind" fn reovim_upcall_l4e_t_chartab() -> U {
        static CHARTAB: reovim_base::SyncCell<[u8; 256]> = reovim_base::SyncCell::new([0; 256]);
        CHARTAB.get().cast()
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_t_valid_isopt(_: &[u8]) -> B {
        false
    }
    #[unsafe(no_mangle)]
    unsafe fn reovim_upcall_l4e_parse_cmdline(
        _: &mut crate::value::ex_command::ExCommand<'_>,
        _: V,
    ) -> B {
        false
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_cmd_exists(_: &[u8]) -> N {
        0
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_full_command_name(_: &[u8]) -> Option<Vec<u8>> {
        None
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_excmd_get_cmdidx(_: &[u8], _: usize) -> N {
        0
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_do_cmdline_cmd(_: &core::ffi::CStr) -> N {
        0
    }
    #[unsafe(no_mangle)]
    unsafe fn reovim_upcall_l4e_do_ecmd(
        _: N,
        _: *mut u8,
        _: *mut u8,
        _: *mut Exarg,
        _: N,
        _: N,
        _: V,
    ) -> N {
        0
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_run_lines(
        _: Option<&core::ffi::CStr>,
        _: Option<&dyn LineSource>,
        _: N,
    ) -> N {
        0
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_v_event() -> crate::value::owned::OwnedDict {
        crate::value::owned::OwnedDict::new()
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_e_cb_from_tv(_: &Tv) -> Option<Cb> {
        None
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_x_get_return_cmd(_: Option<&Tv>) -> Vec<u8> {
        Vec::new()
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_e_cb_copy(_: &Cb) -> Cb {
        Cb::None
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_e_cb_mark(_: &Cb, _: i32) -> bool {
        false
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_e_cb_free(_: &mut Cb) {}
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_e_cb_call(_: &Cb, _: &mut [Tv], _: &mut Tv) -> bool {
        false
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_e_set_vim_var(_: N, _: Tv) {}
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_e_func_ref(_: &core::ffi::CStr) {}
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_e_func_unref(_: &core::ffi::CStr) {}
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_p_do_unlet(_: &core::ffi::CStr, _: B) -> B {
        false
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_x_tv_dict2list(_: &[Tv], _: &mut Tv, _: N) {}
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_p_set_selfdict(_: &mut Tv, _: &mut Dict) {}
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_e_eexe_mod_op(_: &mut Tv, _: &Tv, _: &core::ffi::CStr) -> N {
        0
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_x_refuses_function(_: &Dict, _: &core::ffi::CStr) -> B {
        false
    }
    crate::upcall_link_test_stubs! {
        reovim_upcall_l4e_e_call_func_retlist(CV, N, V) -> V;
        reovim_upcall_l4e_e_call_func_retstr(CV, N, V) -> V;
        reovim_upcall_l4e_e_dump_userfunc_stats();
        reovim_upcall_l4e_e_eval_foldexpr(CV, V) -> N;
        reovim_upcall_l4e_e_eval_to_string(V, B, B) -> V;
        reovim_upcall_l4e_e_gc_collect(B) -> B;
        reovim_upcall_l4e_e_init_var_dict(*mut crate::value::Dict, *mut crate::value::DictItem, N);
        reovim_upcall_l4e_e_invoke_all_defer();
        reovim_upcall_l4e_e_last_set_msg(ScriptContext);
        reovim_upcall_l4e_e_optval_as_tv(OptionValue, B) -> Tv;
        reovim_upcall_l4e_e_skip_expr(*mut *mut u8, V) -> N;
        reovim_upcall_l4e_e_timer_teardown();
        reovim_upcall_l4e_e_tv_dict_watcher_free(V);
        reovim_upcall_l4e_e_tv_dict_watcher_notify(*mut crate::value::Dict, U, *mut Tv, *mut Tv);
        reovim_upcall_l4e_e_user_get_scriptlocal_funcname(*mut u8) -> *mut u8;
        reovim_upcall_l4e_p_var_redir_str(U, N);
        reovim_upcall_l4e_t_buf_init_chartab(&mut LiveBufferMut<'_>, B) -> B;
        reovim_upcall_l4e_t_char2cells(N) -> N;
        reovim_upcall_l4e_t_chartab_init() -> B;
        reovim_upcall_l4e_t_ptr2cells(U) -> N;
        reovim_upcall_l4e_t_rem_backslash(U) -> B;
        reovim_upcall_l4e_t_shellescape(U, B, B) -> *mut u8;
        reovim_upcall_l4e_t_trans_characters(*mut u8, N);
        reovim_upcall_l4e_t_transchar(N, &mut [u8; 11]);
        reovim_upcall_l4e_t_transchar_buf() -> *mut u8;
        reovim_upcall_l4e_t_transchar_byte_buf(CV, N) -> *mut u8;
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
        reovim_upcall_l4e_v_set_nr(N, i64);
        reovim_upcall_l4e_v_set_str(N, U, isize);
        reovim_upcall_l4e_v_set_tv(N, *mut crate::value::Value);
        reovim_upcall_l4e_v_set_type(N, N);
        reovim_upcall_l3_text_fname(N) -> B;
        vim_isprintc(N) -> B;
        reovim_upcall_l4e_x_modify_fname(*mut u8, B, *mut usize, *mut *mut u8, *mut *mut u8, *mut usize) -> N;
        reovim_upcall_l4e_x_isfilec_or_wc(N) -> B;
        reovim_upcall_l4e_x_free_function(*mut Function);
        reovim_upcall_l4e_x_get_copy_id() -> N;
        reovim_upcall_l4e_x_user_call_func(U, N, *mut Tv, N, *mut Tv, *mut FuncExec) -> N;
        reovim_upcall_l4e_x_func_tbl_get() -> *mut HashTable;
        reovim_upcall_l4e_x_get_current_funccal() -> *mut Call;
        reovim_upcall_l4e_x_set_vim_var_char(N);
        reovim_upcall_l4e_alist_unlink(V);
        reovim_upcall_l4e_append_redir(*mut u8, usize, U, U);
        reovim_upcall_l4e_check_arg_idx(V);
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
        reovim_upcall_l4e_cmd_find_cmdline_var(U, *mut usize) -> isize;
        reovim_upcall_l4e_cmd_find_nextcmd(U) -> *mut u8;
        reovim_upcall_l4e_cmd_skip_vimgrep_pat(*mut u8, *mut *mut u8, *mut N) -> *mut u8;
        reovim_upcall_l4e_cmd_vim_mkdir_emsg(U, N) -> N;
        reovim_upcall_l4e_eval_filename(*mut u8, U, *mut usize, *mut N, *mut U, *mut N, B) -> *mut u8;
        reovim_upcall_l4e_execute_cmd(V, V, B) -> N;
        reovim_upcall_l4e_filter_command(*mut u8, *mut u8, *mut u8, B) -> *mut u8;
        reovim_upcall_l4e_setting_eval(*mut u8, B, B) -> *mut u8;
        reovim_upcall_l4e_skip_cmd_arg(*mut u8, B) -> *mut u8;
        reovim_upcall_l4e_sub_set_replacement(Replacement);
        reovim_upcall_l4e_undo_cmdmod(V);
        reovim_upcall_l4e_write_rename(*mut u8) -> N;
    }
    crate::upcall_link_test_stubs! {
        safe:
        reovim_upcall_l4e_cmd_expr_locked() -> B;
        reovim_upcall_l4e_cmd_handle_did_throw();
        reovim_upcall_l4e_cmd_sleep(i64, B);
        reovim_upcall_l4e_excmd_get_argt(N) -> u32;
        reovim_upcall_l4e_expr_map_locked() -> B;
        reovim_upcall_l4e_get_local_additions();
        reovim_upcall_l4e_get_pressedreturn() -> B;
        reovim_upcall_l4e_set_no_hlsearch(B);
        reovim_upcall_l4e_set_pressedreturn(B);
        reovim_upcall_l4e_write_secure() -> B;
    }
}

/// Link stubs for `cargo test -p reovim-state`: these downcalls are defined in sibling crates.
#[cfg(test)]
mod link_test_stubs_split {
    #[allow(unused_imports)]
    use super::*;
    crate::upcall_link_test_stubs! {
        reovim_upcall_l3_regex_is_ident(N) -> B;
        reovim_upcall_l3_regex_is_file(N) -> B;
        reovim_upcall_l4e_cause_errthrow(U, B, B, B, *mut B) -> B;
        reovim_upcall_l4e_do_in_runtimepath(*mut u8, N, RtpCb, V) -> N;
        reovim_upcall_l4e_estack_push(N, *mut u8, N) -> V;
        reovim_upcall_l4e_uc_clear(V);
    }
    crate::upcall_link_test_stubs! {
        safe:
        reovim_upcall_l4e_min_vim_version() -> N;
        reovim_upcall_l4e_profile_dump();
        reovim_upcall_l4e_profile_passed_limit(u64) -> B;
        reovim_upcall_l4e_time_finish();
    }
}
