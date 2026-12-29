//! Link-time downcalls from L0-L3 into L4 `eval` (C6b).
use crate::value::abi_types::ScriptContext;
type Cb = crate::value::Callback;
type Tv = crate::value::Value;
type Dict = crate::value::Dict;
use crate::value::expr_types::{CallRef, FuncExec, Function};
use core::ffi::{CStr, c_void};
use reovim_base::line_source::LineSource;
use reovim_base::typed_refs::{LiveBuffer, LiveBufferMut, LiveWindow};
type B = bool;
type N = i32;
type V = *mut c_void;
type Clock = extern "C" fn() -> u64;

/// Token for parsed preview command modifiers held in `reovim-command`'s thread-local slot.
#[derive(Default)]
pub struct PreviewModifiers(());

impl PreviewModifiers {
    #[inline]
    pub const fn new() -> Self {
        Self(())
    }
}

unsafe extern "C-unwind" {
    pub safe fn reovim_upcall_l4e_compl_use_pum(a: B) -> B;
    pub safe fn reovim_upcall_l4e_cmdline_last_prompt_id() -> u32;
    pub safe fn reovim_upcall_l4e_ui_ext_cmdline_hide(a: B);
    pub safe fn reovim_upcall_l4e_check_opt_wim() -> N;
    pub safe fn reovim_upcall_l4e_should_abort(a: N) -> B;
    pub safe fn reovim_upcall_l4e_profile_dump();
    pub safe fn reovim_upcall_l4e_time_finish();
    pub safe fn reovim_upcall_l4e_profile_passed_limit(a: u64) -> B;
    pub safe fn reovim_upcall_l4e_profile_setlimit(a: i64, b: Clock) -> u64;
    pub safe fn reovim_upcall_l4e_runtime_init();
    pub safe fn reovim_upcall_l4e_load_plugins();
    pub safe fn reovim_upcall_l4e_list_version();
    pub safe fn reovim_upcall_l4e_min_vim_version() -> N;

    // C6b-1b: command
    pub safe fn reovim_upcall_l4e_get_pressedreturn() -> B;
    pub safe fn reovim_upcall_l4e_set_pressedreturn(a: B);
    pub safe fn reovim_upcall_l4e_set_no_hlsearch(a: B);
    pub safe fn reovim_upcall_l4e_cmd_sleep(a: i64, b: B);
    pub safe fn reovim_upcall_l4e_cmd_expr_locked() -> B;
    pub safe fn reovim_upcall_l4e_excmd_get_argt(a: N) -> u32;
    pub safe fn reovim_upcall_l4e_write_secure() -> B;
    pub safe fn reovim_upcall_l4e_cmd_autowrite_all();
    pub safe fn reovim_upcall_l4e_cmd_is_loclist(a: N) -> B;
    pub safe fn reovim_upcall_l4e_sub_message(a: B) -> B;
    pub safe fn reovim_upcall_l4e_prepare_tagpreview(a: B) -> B;
    pub safe fn reovim_upcall_l4e_filetype_maybe_enable();
    pub safe fn reovim_upcall_l4e_filetype_plugin_enable();
    pub safe fn reovim_upcall_l4e_free_cd_dir();
    pub safe fn reovim_upcall_l4e_expr_map_locked() -> B;
    pub safe fn reovim_upcall_l4e_ex_new_tab();
    pub safe fn reovim_upcall_l4e_get_local_additions();

    // C6b-2a: value::expression::text
    pub safe fn reovim_upcall_l4e_t_vim_isprintc(a: N) -> B;
    pub safe fn reovim_upcall_l4e_t_vim_iswordc(a: N) -> B;
    pub safe fn reovim_upcall_l4e_t_char2cells(a: N) -> N;
    pub safe fn reovim_upcall_l4e_t_transchar(a: N, b: &mut [u8; 11]);
    pub safe fn reovim_upcall_l4e_t_getwhitecols_curline() -> isize;

    // C6b-2b: value::expression::evaluator::{vars, parser}
    pub safe fn reovim_upcall_l4e_v_get_nr(a: N) -> i64;
    pub safe fn reovim_upcall_l4e_v_set_nr(a: N, b: i64);
    pub safe fn reovim_upcall_l4e_v_set_type(a: N, b: N);
    pub safe fn reovim_upcall_l4e_v_set_char(a: N);
    pub safe fn reovim_upcall_l4e_v_reset_options();
    pub safe fn reovim_upcall_l4e_e_eval_init();
    pub safe fn reovim_upcall_l4e_e_get_echo_hl_id() -> N;
    pub safe fn reovim_upcall_l4e_e_last_set_msg(a: ScriptContext);
    pub safe fn reovim_upcall_l4e_e_timer_teardown();
    pub safe fn reovim_upcall_l4e_e_gc_collect(a: B) -> B;
    pub safe fn reovim_upcall_l4e_e_set_reg_var(a: N);
    pub safe fn reovim_upcall_l4e_e_dump_userfunc_stats();
    pub safe fn reovim_upcall_l4e_e_invoke_all_defer();
    pub safe fn reovim_upcall_l4e_e_user_can_add_defer() -> B;
    // B8: calls from reovim-state into `reovim-command` (`command` and `arglist`).
    pub safe fn reovim_upcall_l4e_cmd_handle_did_throw();
    // B9: calls from reovim-state into `reovim-expr` (`value::expression`).
    pub safe fn reovim_upcall_l4e_x_isfilec_or_wc(c: N) -> B;
    pub safe fn reovim_upcall_l4e_x_get_copy_id() -> N;
    pub safe fn reovim_upcall_l4e_x_set_vim_var_char(c: N);
    pub safe fn reovim_upcall_l4e_highest_patch() -> i32;
    pub safe fn reovim_upcall_l4e_has_vim_patch(n: i32, major_minor_version: i32) -> bool;
}

unsafe extern "Rust" {
    pub safe fn reovim_upcall_l4e_check_arg_idx(a: LiveWindow<'_>);
    pub safe fn reovim_upcall_l4e_cmd_can_abandon(a: LiveBuffer<'_>, b: B) -> B;
    pub safe fn reovim_upcall_l4e_cmd_dialog_changed(a: LiveBuffer<'_>, b: B);
    pub safe fn reovim_upcall_l4e_cmd_close_terminal(a: LiveBuffer<'_>) -> B;
    pub safe fn reovim_upcall_l4e_autowrite(a: LiveBuffer<'_>, b: B) -> N;
    pub safe fn reovim_upcall_l4e_t_buf_init_chartab(
        buffer: &mut LiveBufferMut<'_>,
        global: B,
    ) -> B;
}

// References of callbacks, functions and command arguments: both sides are Rust, so the reference types say what each one needs.
unsafe extern "Rust" {
    pub safe fn reovim_upcall_l4e_e_prepare_vimvar(a: N) -> Tv;
    pub safe fn reovim_upcall_l4e_e_restore_vimvar(a: N, b: Tv);
    /// Returns a shared handle to the global `g:` dictionary.
    pub safe fn reovim_upcall_l4e_v_get_global_dict() -> crate::value::shared::OwnedDict;
    pub safe fn reovim_upcall_l4e_e_eval_foldtext(
        window: LiveWindow<'_>,
    ) -> Option<crate::script::api_own::OwnedObject>;
    /// Takes one window away from `args`.
    pub safe fn reovim_upcall_l4e_alist_unlink(args: &reovim_base::arglist::Args);
    pub safe fn reovim_upcall_l4e_filter_command(
        command: &core::ffi::CStr,
        input: Option<&core::ffi::CStr>,
        output: Option<&core::ffi::CStr>,
        do_in: B,
    ) -> std::ffi::CString;
    pub safe fn reovim_upcall_l4e_cmd_changedir_func(new_dir: Option<&CStr>, scope: N) -> B;
    pub safe fn reovim_upcall_l4e_cmd_vim_mkdir_emsg(name: &CStr, mode: N) -> N;
    /// Opens the report `path` of `--startuptime` for the process `process`.
    pub safe fn reovim_upcall_l4e_time_init(path: &CStr, process: &CStr);
    /// Appends the redirection `opt` to the file `name` to the text in `line`, as far as it has room.
    pub safe fn reovim_upcall_l4e_append_redir(line: &mut [u8], opt: &[u8], name: &[u8]);
    /// Where the pattern of `:vimgrep` is at the start of `text`; `None` without its delimiter. A
    /// caller that ends the pattern with a NUL says so with `terminate`.
    pub safe fn reovim_upcall_l4e_vimgrep_pattern(
        text: &CStr,
        terminate: B,
    ) -> Option<crate::value::ex_command::VimgrepPattern>;
    /// Runs `command` in the shell, with a message about changed buffers before it.
    pub safe fn reovim_upcall_l4e_do_shell(command: &CStr, flags: N);
    /// `:let name = text`
    pub safe fn reovim_upcall_l4e_v_internal_str(name: &CStr, text: &CStr);
    /// The value that a script sees for `callback`. The caller clears it.
    pub safe fn reovim_upcall_l4e_e_cb_put(callback: &Cb) -> Tv;
    /// Starts the clock of that report.
    pub safe fn reovim_upcall_l4e_time_start(message: &CStr);
    /// The default of 'runtimepath', if it has an entry at all.
    pub safe fn reovim_upcall_l4e_runtimepath_default(clean: B) -> Option<Vec<u8>>;
    /// The position in `list` and the number of its buffer; `None` when `list` is no position.
    pub safe fn reovim_upcall_l4e_e_list2fpos(
        list: &Tv,
    ) -> Option<(crate::value::mbyte::Position, N)>;
    /// Converts an owned option value to a Vimscript value.
    pub safe fn reovim_upcall_l4e_e_optval_as_tv(
        a: reovim_base::options_consts::HeldValue,
        b: B,
    ) -> Tv;
    pub safe fn reovim_upcall_l4e_e_tv_check_str_or_nr(a: &Tv) -> B;
    pub safe fn reovim_upcall_l4e_e_tv_get_buf_from_arg(
        a: &Tv,
    ) -> Option<reovim_base::typed_refs::LiveBuffer<'static>>;
    pub safe fn reovim_upcall_l4e_e_tv_get_buf(
        a: &Tv,
        b: N,
    ) -> Option<reovim_base::typed_refs::LiveBuffer<'static>>;
    pub safe fn reovim_upcall_l4e_e_get_buf_arg(
        a: &Tv,
    ) -> Option<reovim_base::typed_refs::LiveBuffer<'static>>;
    pub safe fn reovim_upcall_l4e_e_tv_get_lnum_buf(
        a: &Tv,
        b: Option<reovim_base::typed_refs::LiveBuffer<'_>>,
    ) -> N;
    pub safe fn reovim_upcall_l4e_e_tv_get_lnum(a: &Tv) -> N;
    /// `getfile()`: goes to the buffer `number`, or to the file `name` when that is 0.
    pub safe fn reovim_upcall_l4e_getfile(
        number: N,
        name: Option<&core::ffi::CStr>,
        set_mark: B,
        line: N,
        force: B,
    ) -> N;
    /// `do_in_runtimepath()`: `visit` gets the files that one pattern of `name` matches in one
    /// place, and whether all of them are wanted. They may be sourced there: it runs user code.
    pub safe fn reovim_upcall_l4e_do_in_runtimepath(
        name: &CStr,
        flags: N,
        visit: &mut dyn FnMut(&[&CStr], bool),
    ) -> N;
    /// `execute()` with these arguments.
    pub safe fn reovim_upcall_l4e_e_execute(args: &mut [Tv], ret: &mut Tv);
    /// `a` with `b` in place of its `%s`, in the buffer for error texts.
    pub safe fn reovim_upcall_l4e_ex_errmsg(
        a: &CStr,
        b: Option<&CStr>,
    ) -> std::borrow::Cow<'static, CStr>;
    /// What the special name at the start of `text` stands for; see `eval_vars()` of nvim.
    pub safe fn reovim_upcall_l4e_eval_filename(
        text: &core::ffi::CStr,
        empty_error: bool,
    ) -> Result<reovim_base::ex_scan::SpecialName, &'static core::ffi::CStr>;
    /// Runs `command`, which was parsed into `modifiers`, whose modifiers end with the call.
    pub safe fn reovim_upcall_l4e_execute_cmd(
        command: &mut crate::value::ex_command::ExCommand<'_>,
        modifiers: PreviewModifiers,
        preview: B,
    ) -> N;
    /// Undoes the modifiers from a parsed preview command that did not run.
    pub safe fn reovim_upcall_l4e_undo_cmdmod(modifiers: PreviewModifiers);
    /// `text` with each `<sfile>` replaced; `None` after an error.
    pub safe fn reovim_upcall_l4e_expand_sfile(text: &CStr) -> Option<std::ffi::CString>;
    /// nvim's `do_ecmd()` without a command: buffer `number`, or the file `name` when it is 0.
    pub safe fn reovim_upcall_l4e_do_ecmd(
        number: N,
        name: Option<&CStr>,
        line: N,
        flags: N,
        old_window: Option<reovim_base::typed_refs::LiveWindow<'_>>,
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
    /// Starts a compiled function body; `None` when the call is too deep.
    pub safe fn reovim_upcall_l4e_cmd_body_begin(
        level: N,
        aborts: B,
    ) -> Option<Box<dyn crate::value::expr_types::BodyShell>>;
    /// Whether `text` is a list of characters in the format of 'isident' and 'iskeyword'.
    pub safe fn reovim_upcall_l4e_t_valid_isopt(text: &[u8]) -> B;
    /// The length of the `%`, `#` or `<cword>` that `text` starts with.
    pub safe fn reovim_upcall_l4e_cmd_find_cmdline_var(text: &[u8]) -> Option<usize>;
    pub safe fn reovim_upcall_l4e_t_trans_characters(text: &mut [u8]);
    pub safe fn reovim_upcall_l4e_t_shellescape(text: &[u8], special: B, newline: B) -> Vec<u8>;
    pub safe fn reovim_upcall_l4e_t_strcase_save(text: &[u8], upper: B) -> Vec<u8>;
    pub safe fn reovim_upcall_l4e_t_transstr(text: &[u8], untab: B) -> Vec<u8>;
    /// The text that `expression` evaluates to, `None` when it fails.
    pub safe fn reovim_upcall_l4e_e_eval_to_string(
        expression: &core::ffi::CStr,
        join: B,
        simple: B,
    ) -> Option<reovim_base::heap_text::HeapText>;
    /// The text that `expression` evaluates to, `None` when it fails. Its text is locked, and it
    /// runs in the sandbox when asked for.
    pub safe fn reovim_upcall_l4e_e_eval_to_string_safe(
        expression: &core::ffi::CStr,
        sandbox: B,
        simple: B,
    ) -> Option<std::ffi::CString>;
    /// Adds `text` to the messages that `:redir =>` puts into a variable.
    pub safe fn reovim_upcall_l4e_p_var_redir_str(text: &[u8]);
    /// Runs `call`, which cleans up after a command, without the error, interrupt or exception that
    /// may be on its way; that goes on afterwards unless `call` raised its own.
    pub safe fn reovim_upcall_l4e_with_cleanup(call: &mut dyn FnMut());
    /// Whether the error `message` becomes an exception, or is dropped when `ignore` is set after it.
    /// `E_INTERR` is known by its address.
    pub safe fn reovim_upcall_l4e_cause_errthrow(
        message: &core::ffi::CStr,
        multiline: B,
        concat: B,
        severe: B,
        ignore: &mut B,
    ) -> B;
    /// Stores a copy of a text, up to its first NUL, in the `v:` variable `index`.
    pub safe fn reovim_upcall_l4e_v_set_text(index: N, text: Option<&[u8]>);
    /// The text of the `v:` variable at `index`, `""` for none.
    pub safe fn reovim_upcall_l4e_v_get_text(index: N) -> std::ffi::CString;
    /// Copies `value` into the `v:` variable at `index`.
    pub safe fn reovim_upcall_l4e_v_set_tv(index: N, value: &Tv);
    /// Reads the here-document whose marker is at byte `at` of the argument of `command`; `None`
    /// when it is wrong.
    pub safe fn reovim_upcall_l4e_v_heredoc(
        command: &mut crate::value::ex_command::ExCommand<'_>,
        at: usize,
        script: B,
    ) -> Option<crate::value::shared::OwnedList>;
    /// The list that `expr` gives with `v:val` set to `word`.
    pub safe fn reovim_upcall_l4e_v_spell_expr(
        word: &core::ffi::CStr,
        expr: &core::ffi::CStr,
    ) -> Option<crate::value::shared::OwnedList>;
    /// Adds the word of one item of 'spellsuggest' to `word` and gives its score.
    pub safe fn reovim_upcall_l4e_v_spellword(
        pair: Option<&crate::value::List>,
        word: &mut Vec<u8>,
    ) -> Option<N>;
    /// Puts `value` into the `v:` variable at `index`.
    pub safe fn reovim_upcall_l4e_e_set_vim_var(index: N, value: Tv);
    pub safe fn reovim_upcall_l4e_e_set_argv_var(args: &[std::ffi::CString]);
    pub safe fn reovim_upcall_l4e_e_eval_has_provider(
        feature: &core::ffi::CStr,
        throw_fast: B,
    ) -> B;
    pub safe fn reovim_upcall_l4e_v_get_list(index: N) -> Option<crate::value::shared::OwnedList>;
    /// Gives back what a function has besides its record: the scope around it and script references.
    pub safe fn reovim_upcall_l4e_x_clear_function(function: &Function);
    /// `call_func()` with the first `count` of `args`, which has one place more.
    pub safe fn reovim_upcall_l4e_x_user_call_func(
        name: &[u8],
        args: &mut [Tv],
        count: usize,
        result: &mut Tv,
        execution: &mut FuncExec<'_>,
    ) -> B;
    /// The text that the function `name` gives for all of `args` but the last, which has no value.
    pub safe fn reovim_upcall_l4e_e_call_func_retstr(
        name: &core::ffi::CStr,
        args: &mut [Tv],
    ) -> Option<std::ffi::CString>;
    /// The list that it gives.
    pub safe fn reovim_upcall_l4e_e_call_func_retlist(
        name: &core::ffi::CStr,
        args: &mut [Tv],
    ) -> Option<crate::value::shared::OwnedList>;
    /// Calls the function `name` with `args`, which it has from now on, when the running one ends.
    pub safe fn reovim_upcall_l4e_e_user_add_defer(name: &core::ffi::CStr, args: &mut [Tv]);
    /// The function `name` with its `s:` or `<SID>` spelled out; `None` when it has none.
    pub safe fn reovim_upcall_l4e_e_scriptlocal_function_name(
        name: &core::ffi::CStr,
    ) -> Option<std::ffi::CString>;
    pub safe fn reovim_upcall_l4e_x_get_current_funccal() -> Option<CallRef>;
    pub safe fn reovim_upcall_l4e_do_cmdline_cmd(command: &core::ffi::CStr) -> N;
    pub safe fn reovim_upcall_l4e_write_rename(name: &core::ffi::CStr) -> N;
    /// Reads the command line of `command`, returning its parsed modifiers for preview execution.
    pub safe fn reovim_upcall_l4e_parse_cmdline(
        command: &mut crate::value::ex_command::ExCommand<'_>,
    ) -> Option<PreviewModifiers>;
    /// What `exists(':name')` gives.
    pub safe fn reovim_upcall_l4e_cmd_exists(name: &[u8]) -> N;
    /// What `fullcommand()` gives for `text`.
    pub safe fn reovim_upcall_l4e_full_command_name(text: &[u8]) -> Option<Vec<u8>>;
    /// The command that the first `length` bytes of `name` abbreviate.
    pub safe fn reovim_upcall_l4e_excmd_get_cmdidx(name: &[u8], length: usize) -> N;
    /// Deletes the user commands of `buffer`, which goes away.
    pub safe fn reovim_upcall_l4e_uc_clear(buffer: reovim_base::buffer_store::BufferNumber);
    pub safe fn reovim_upcall_l4e_run_lines(
        line: Option<&core::ffi::CStr>,
        source: Option<&dyn LineSource>,
        flags: N,
    ) -> N;
    /// The dictionary of `v:event`.
    pub safe fn reovim_upcall_l4e_v_event() -> crate::value::shared::OwnedDict;
    pub safe fn reovim_upcall_l4e_p_do_unlet(name: &core::ffi::CStr, force: B) -> B;
    /// A copy of the text of the variable `name`, `None` when there is no such variable.
    pub safe fn reovim_upcall_l4e_v_variable_text(
        name: &core::ffi::CStr,
    ) -> Option<std::ffi::CString>;
    pub safe fn reovim_upcall_l4e_e_cb_from_tv(value: &Tv) -> Option<Cb>;
    pub safe fn reovim_upcall_l4e_e_cb_copy(from: &Cb) -> Cb;
    pub safe fn reovim_upcall_l4e_x_get_return_cmd(value: Option<&Tv>) -> Vec<u8>;
    /// `value` as `string()` gives it.
    pub safe fn reovim_upcall_l4e_x_string_of(value: &Tv) -> Vec<u8>;
    /// Adds bytes to a List as lines of a file.
    pub safe fn reovim_upcall_l4e_x_append_lines(list: &crate::value::List, bytes: &[u8]);
    pub safe fn reovim_upcall_l4e_e_cb_free(callback: &mut Cb);
    /// Marks what `callback` refers to for the garbage collection with `copy_id`. Gives whether to
    /// stop that.
    pub safe fn reovim_upcall_l4e_e_cb_mark(callback: &Cb, copy_id: i32) -> bool;
    /// The text of `value`; a String is in quotes with `quotes`.
    pub safe fn reovim_upcall_l4e_p_tv_tostring(value: &Tv, quotes: bool) -> std::ffi::CString;
    /// The number that 'foldexpr' of `window` gives, and the character in front of it.
    pub safe fn reovim_upcall_l4e_e_eval_foldexpr(
        window: crate::typed_refs::LiveWindow<'_>,
    ) -> (i32, i32);
    /// Marks what `value` leads to.
    pub safe fn reovim_upcall_l4e_e_gc_item(value: &Tv, copy_id: i32);
    /// Calls `callback` with all of `args` but the last, which has no value.
    pub safe fn reovim_upcall_l4e_e_cb_call(callback: &Cb, args: &mut [Tv], ret: &mut Tv) -> bool;
    pub safe fn reovim_upcall_l4e_e_func_ref(name: &core::ffi::CStr);
    pub safe fn reovim_upcall_l4e_e_func_unref(name: &core::ffi::CStr);
    pub safe fn reovim_upcall_l4e_x_refuses_function(dict: &Dict, name: &core::ffi::CStr) -> B;
    /// The list of the keys (`what` 0) or values (1) of the dictionary in `args`.
    pub safe fn reovim_upcall_l4e_x_tv_dict2list(args: &[Tv], result: &mut Tv, what: N);
    /// Binds `dict` as `self` to the function that `value` refers to, if that takes one.
    pub safe fn reovim_upcall_l4e_p_set_selfdict(
        value: &mut Tv,
        dict: &crate::value::shared::OwnedDict,
    );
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
    /// How many bytes of `text` the expression at its start has. It is not evaluated.
    pub safe fn reovim_upcall_l4e_e_expression_length(text: &core::ffi::CStr) -> usize;
    /// The value of `text`, which must be one expression; `None` after an error.
    pub safe fn reovim_upcall_l4e_e_eval_expr(text: &core::ffi::CStr) -> Option<Tv>;
    /// Tells the watchers of `dict` that `key` got the value `new`, or lost its value, which was `old`.
    pub safe fn reovim_upcall_l4e_e_tv_dict_watcher_notify(
        dict: &crate::value::shared::OwnedDict,
        key: &core::ffi::CStr,
        new: Option<&Tv>,
        old: Option<&Tv>,
    );
    /// Runs 'diffexpr' on `a`, `b`, and `out`.
    pub safe fn reovim_upcall_l4e_v_diff(
        a: Option<&core::ffi::CStr>,
        b: Option<&core::ffi::CStr>,
        c: Option<&core::ffi::CStr>,
    );
    /// Runs 'patchexpr' on `a`, `b`, and `out`.
    pub safe fn reovim_upcall_l4e_v_patch(
        a: Option<&core::ffi::CStr>,
        b: Option<&core::ffi::CStr>,
        c: Option<&core::ffi::CStr>,
    );
    /// Runs 'charconvert' to make `output` in the encoding `to` from the file `input` in `from`.
    pub safe fn reovim_upcall_l4e_v_charconvert(
        from: &core::ffi::CStr,
        to: &core::ffi::CStr,
        input: &core::ffi::CStr,
        output: &core::ffi::CStr,
    ) -> B;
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
    /// Highlight spans `(start_col, end_col, group)` of a single VimL expression line.
    pub safe fn reovim_upcall_l4e_expression_highlights(
        line: &[u8],
        flags: N,
    ) -> Vec<(usize, usize, &'static CStr)>;
    /// Whether this build meets the `nvim-MAJOR.MINOR.PATCH` version requirement.
    pub safe fn reovim_upcall_l4e_has_nvim_version(version: &[u8]) -> bool;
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
        take: &mut reovim_base::expand::TakeName<'_>,
    ) -> bool;
    pub safe fn reovim_upcall_l4e_cmd_get_command_name(
        a: &reovim_base::expand::Expand,
        b: N,
        take: &mut reovim_base::expand::TakeName<'_>,
    ) -> bool;
    pub safe fn reovim_upcall_l4e_x_get_user_func_name(
        ctx: &reovim_base::expand::Expand,
        idx: N,
        take: &mut reovim_base::expand::TakeName<'_>,
    ) -> bool;
    pub safe fn reovim_upcall_l4e_x_get_user_var_name(
        expand: &reovim_base::expand::Expand,
        idx: N,
        take: &mut reovim_base::expand::TakeName<'_>,
    ) -> bool;
    pub safe fn reovim_upcall_l4e_x_get_expr_name(
        xp: &reovim_base::expand::Expand,
        idx: N,
        take: &mut reovim_base::expand::TakeName<'_>,
    ) -> bool;
    pub safe fn reovim_upcall_l4e_x_get_function_name(
        xp: &reovim_base::expand::Expand,
        idx: N,
        take: &mut reovim_base::expand::TakeName<'_>,
    ) -> bool;
}

/// Link stubs for `cargo test -p reovim-state`: the real definitions live in upper crates.
#[cfg(test)]
mod link_test_stubs {

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_alist_unlink(_: &reovim_base::arglist::Args) {}

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_alist_add(_: &core::ffi::CStr, _: B) {}

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_list_in_columns(_: &[&core::ffi::CStr], _: i32) {}

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_expression_highlights(
        _: &[u8],
        _: N,
    ) -> Vec<(usize, usize, &'static CStr)> {
        Vec::new()
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_has_nvim_version(_: &[u8]) -> bool {
        false
    }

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
        _: &mut reovim_base::expand::TakeName<'_>,
    ) -> bool {
        false
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_cmd_get_command_name(
        _: &reovim_base::expand::Expand,
        _: N,
        _: &mut reovim_base::expand::TakeName<'_>,
    ) -> bool {
        false
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_x_get_user_func_name(
        _: &reovim_base::expand::Expand,
        _: N,
        _: &mut reovim_base::expand::TakeName<'_>,
    ) -> bool {
        false
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_x_get_user_var_name(
        _: &reovim_base::expand::Expand,
        _: N,
        _: &mut reovim_base::expand::TakeName<'_>,
    ) -> bool {
        false
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_x_get_expr_name(
        _: &reovim_base::expand::Expand,
        _: N,
        _: &mut reovim_base::expand::TakeName<'_>,
    ) -> bool {
        false
    }

    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_x_get_function_name(
        _: &reovim_base::expand::Expand,
        _: N,
        _: &mut reovim_base::expand::TakeName<'_>,
    ) -> bool {
        false
    }

    #[allow(unused_imports)]
    use super::*;
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_t_valid_isopt(_: &[u8]) -> B {
        false
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_cmd_find_cmdline_var(_: &[u8]) -> Option<usize> {
        None
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_t_trans_characters(_: &mut [u8]) {}
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_t_shellescape(_: &[u8], _: B, _: B) -> Vec<u8> {
        Vec::new()
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_parse_cmdline(
        _: &mut crate::value::ex_command::ExCommand<'_>,
    ) -> Option<PreviewModifiers> {
        None
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_execute_cmd(
        _: &mut crate::value::ex_command::ExCommand<'_>,
        _: PreviewModifiers,
        _: B,
    ) -> N {
        0
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_undo_cmdmod(_: PreviewModifiers) {}
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_expand_sfile(_: &CStr) -> Option<std::ffi::CString> {
        None
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_eval_filename(
        _: &CStr,
        _: bool,
    ) -> Result<reovim_base::ex_scan::SpecialName, &'static CStr> {
        Err(c"")
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_cmd_exists(_: &[u8]) -> N {
        0
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_write_rename(_: &CStr) -> N {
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
    fn reovim_upcall_l4e_e_execute(_: &mut [Tv], _: &mut Tv) {}
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_do_cmdline_cmd(_: &core::ffi::CStr) -> N {
        0
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_do_ecmd(
        _: N,
        _: Option<&core::ffi::CStr>,
        _: N,
        _: N,
        _: Option<reovim_base::typed_refs::LiveWindow<'_>>,
    ) -> N {
        0
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_uc_clear(_: reovim_base::buffer_store::BufferNumber) {}
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_run_lines(
        _: Option<&core::ffi::CStr>,
        _: Option<&dyn LineSource>,
        _: N,
    ) -> N {
        0
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_v_event() -> crate::value::shared::OwnedDict {
        crate::value::shared::OwnedDict::new()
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
    fn reovim_upcall_l4e_append_redir(_: &mut [u8], _: &[u8], _: &[u8]) {}
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_vimgrep_pattern(
        _: &core::ffi::CStr,
        _: B,
    ) -> Option<crate::value::ex_command::VimgrepPattern> {
        None
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_do_shell(_: &core::ffi::CStr, _: N) {}
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_v_internal_str(_: &core::ffi::CStr, _: &core::ffi::CStr) {}
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_e_cb_put(_: &Cb) -> Tv {
        Tv::default()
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
    fn reovim_upcall_l4e_time_init(_: &core::ffi::CStr, _: &core::ffi::CStr) {}
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_time_start(_: &core::ffi::CStr) {}
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_e_set_argv_var(_: &[std::ffi::CString]) {}
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_e_eval_has_provider(_: &core::ffi::CStr, _: B) -> B {
        false
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_v_get_list(_: N) -> Option<crate::value::shared::OwnedList> {
        None
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_e_func_ref(_: &core::ffi::CStr) {}
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_e_func_unref(_: &core::ffi::CStr) {}
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_e_eval_to_string(
        _: &core::ffi::CStr,
        _: B,
        _: B,
    ) -> Option<reovim_base::heap_text::HeapText> {
        None
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_e_eval_to_string_safe(
        _: &core::ffi::CStr,
        _: B,
        _: B,
    ) -> Option<std::ffi::CString> {
        None
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_v_set_text(_: N, _: Option<&[u8]>) {}
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_p_var_redir_str(_: &[u8]) {}
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_e_tv_dict_watcher_notify(
        _: &crate::value::shared::OwnedDict,
        _: &core::ffi::CStr,
        _: Option<&Tv>,
        _: Option<&Tv>,
    ) {
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_v_diff(
        _: Option<&core::ffi::CStr>,
        _: Option<&core::ffi::CStr>,
        _: Option<&core::ffi::CStr>,
    ) {
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_v_patch(
        _: Option<&core::ffi::CStr>,
        _: Option<&core::ffi::CStr>,
        _: Option<&core::ffi::CStr>,
    ) {
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_v_charconvert(
        _: &core::ffi::CStr,
        _: &core::ffi::CStr,
        _: &core::ffi::CStr,
        _: &core::ffi::CStr,
    ) -> B {
        false
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_with_cleanup(call: &mut dyn FnMut()) {
        call();
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_cause_errthrow(_: &core::ffi::CStr, _: B, _: B, _: B, _: &mut B) -> B {
        false
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_v_get_text(_: N) -> std::ffi::CString {
        std::ffi::CString::default()
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_v_set_tv(_: N, _: &Tv) {}
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_x_clear_function(_: &Function) {}
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_e_scriptlocal_function_name(
        _: &core::ffi::CStr,
    ) -> Option<std::ffi::CString> {
        None
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_x_get_current_funccal() -> Option<CallRef> {
        None
    }

    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_x_user_call_func(
        _: &[u8],
        _: &mut [Tv],
        _: usize,
        _: &mut Tv,
        _: &mut FuncExec<'_>,
    ) -> B {
        false
    }

    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_e_call_func_retstr(
        _: &core::ffi::CStr,
        _: &mut [Tv],
    ) -> Option<std::ffi::CString> {
        None
    }

    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_e_call_func_retlist(
        _: &core::ffi::CStr,
        _: &mut [Tv],
    ) -> Option<crate::value::shared::OwnedList> {
        None
    }

    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_e_user_add_defer(_: &core::ffi::CStr, _: &mut [Tv]) {}
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_v_variable_text(_: &core::ffi::CStr) -> Option<std::ffi::CString> {
        None
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_p_do_unlet(_: &core::ffi::CStr, _: B) -> B {
        false
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_x_tv_dict2list(_: &[Tv], _: &mut Tv, _: N) {}
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_p_set_selfdict(_: &mut Tv, _: &crate::value::shared::OwnedDict) {}
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_e_eexe_mod_op(_: &mut Tv, _: &Tv, _: &core::ffi::CStr) -> N {
        0
    }
    #[unsafe(no_mangle)]
    fn reovim_upcall_l4e_x_refuses_function(_: &Dict, _: &core::ffi::CStr) -> B {
        false
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_e_expression_length(_: &core::ffi::CStr) -> usize {
        0
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_filter_command(
        _: &core::ffi::CStr,
        _: Option<&core::ffi::CStr>,
        _: Option<&core::ffi::CStr>,
        _: B,
    ) -> std::ffi::CString {
        std::ffi::CString::default()
    }
    #[unsafe(no_mangle)]
    pub fn reovim_upcall_l4e_e_optval_as_tv(_: reovim_base::options_consts::HeldValue, _: B) -> Tv {
        Tv::default()
    }

    crate::upcall_link_test_stubs! {
        reovim_upcall_l4e_e_dump_userfunc_stats();
        reovim_upcall_l4e_e_gc_collect(B) -> B;
        reovim_upcall_l4e_e_invoke_all_defer();
        reovim_upcall_l4e_e_last_set_msg(ScriptContext);
        reovim_upcall_l4e_e_timer_teardown();
        reovim_upcall_l4e_t_char2cells(N) -> N;
        reovim_upcall_l4e_t_transchar(N, &mut [u8; 11]);
        reovim_upcall_l4e_t_vim_isprintc(N) -> B;
        reovim_upcall_l4e_v_get_nr(N) -> i64;
        reovim_upcall_l4e_v_reset_options();
        reovim_upcall_l4e_v_set_nr(N, i64);
        reovim_upcall_l4e_v_set_type(N, N);
        reovim_upcall_l3_text_fname(N) -> B;
        vim_isprintc(N) -> B;
        reovim_upcall_l4e_x_isfilec_or_wc(N) -> B;
        reovim_upcall_l4e_x_get_copy_id() -> N;
        reovim_upcall_l4e_x_set_vim_var_char(N);
        reovim_upcall_l4e_cmd_changedir_func(*mut u8, N) -> B;
        reovim_upcall_l4e_cmd_vim_mkdir_emsg(*const u8, N) -> N;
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
    }
    crate::upcall_link_test_stubs! {
        safe:
        reovim_upcall_l4e_min_vim_version() -> N;
        reovim_upcall_l4e_profile_dump();
        reovim_upcall_l4e_profile_passed_limit(u64) -> B;
        reovim_upcall_l4e_time_finish();
    }
    crate::upcall_link_test_stubs! {
        rust:
        reovim_upcall_l4e_check_arg_idx(LiveWindow<'_>);
        reovim_upcall_l4e_cmd_can_abandon(LiveBuffer<'_>, B) -> B;
        reovim_upcall_l4e_cmd_close_terminal(LiveBuffer<'_>) -> B;
        reovim_upcall_l4e_cmd_dialog_changed(LiveBuffer<'_>, B);
        reovim_upcall_l4e_t_buf_init_chartab(&mut LiveBufferMut<'_>, B) -> B;
    }
}
