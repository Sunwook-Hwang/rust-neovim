//! Link-time downcalls from L0-L3 into L4 `eval` (C6b).
use crate::value::abi_types::CommandExprAst;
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
}
