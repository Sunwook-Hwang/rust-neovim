//! L4 `eval` link-time downcall shims (C6b).
#![allow(clippy::too_many_arguments, unused_unsafe)]
use crate::arglist::retired as ar;
use crate::completion::{
    self as co, boundary as cob, ex_getln_retired as cog, retired as cor, user as cou,
    user_context::usercmd_retired as couc,
};
use crate::ex_eval::{cleanup as ec, pending as ep, retired as er};
use crate::profile::{self as pr};
use crate::profile_retired as prr;
use crate::runtime::{self as rt, retired as rtr};
use crate::value::abi_types::CommandExprAst;
use crate::viml::{self as vl, expressions::retired as vler, retired as vlr};
use core::ffi::c_void;
type B = bool;
type N = i32;
type V = *mut c_void;
type CV = *const c_void;
type U = *const u8;
type Clock = unsafe extern "C" fn() -> u64;
type RtpCb = unsafe extern "C" fn(N, *mut *mut u8, B, V) -> B;
const OPT: *const crate::options::OptionHost =
    (&raw const crate::options::retired::REOVIM_OPTION_HOST).cast();
const BND: *const cob::BoundaryHost = &raw const cog::reovim_command_boundary_host;

macro_rules! e {
    ($n:ident, ($($a:ident: $t:ty),*) $(-> $r:ty)?, $body:expr) => {
        #[unsafe(export_name = stringify!($n))]
        pub(crate) unsafe extern "C-unwind" fn $n($($a: $t),*) $(-> $r)? {
            // SAFETY: L4 eval link-time downcall shim; caller satisfies editor invariants.
            unsafe { $body }
        }
    };
}

e!(reovim_upcall_l4e_alist_exp, (a: *mut u8, b: *mut N, c: *mut *mut *mut u8, d: B) -> N, ar::get_arglist_exp(a, b, c, d));
e!(reovim_upcall_l4e_alist_init, (a: V), ar::alist_init(a.cast()));
e!(reovim_upcall_l4e_alist_name, (a: CV) -> *mut u8, ar::alist_name(a.cast()));
e!(reovim_upcall_l4e_alist_add, (a: V, b: *mut u8, c: N), ar::alist_add(a.cast(), b, c));
e!(reovim_upcall_l4e_alist_clear, (a: V), ar::alist_clear(a.cast()));
e!(reovim_upcall_l4e_alist_unlink, (a: V), ar::alist_unlink(a.cast()));
e!(reovim_upcall_l4e_check_arg_idx, (a: V), ar::check_arg_idx(a));
e!(reovim_upcall_l4e_ends_excmd, (a: N) -> N, cou::reovim_ends_excmd(a));
e!(reovim_upcall_l4e_compl_use_pum, (a: B) -> B, cob::reovim_cmdline_compl_use_pum(a, BND));
e!(reovim_upcall_l4e_cmdline_last_prompt_id, () -> u32, cob::reovim_get_cmdline_last_prompt_id(BND));
e!(reovim_upcall_l4e_expand_init, (a: V), cob::reovim_ExpandInit(a, BND));
e!(reovim_upcall_l4e_init_incsearch, (a: V), cob::reovim_init_incsearch_state(a, BND));
e!(reovim_upcall_l4e_ui_ext_cmdline_hide, (a: B), cob::reovim_ui_ext_cmdline_hide(a, BND));
e!(reovim_upcall_l4e_check_opt_wim, () -> N, co::reovim_check_opt_wim(OPT));
e!(reovim_upcall_l4e_expand_generic, (a: U, b: V, c: V, d: *mut *mut *mut u8, e: *mut N, f: crate::options::OptionGetter, g: B), co::reovim_ExpandGeneric(a, b, c.cast(), d, e, f, g, OPT));
e!(reovim_upcall_l4e_set_ctx_wildcard, (a: V, b: U, c: B, d: V, e: *mut N), co::reovim_set_context_for_wildcard_arg(a, b, c, d, e, OPT));
e!(reovim_upcall_l4e_gotocmdline, (a: B), co::reovim_gotocmdline(a, OPT));
e!(reovim_upcall_l4e_cmdline_edit_key, () -> *mut N, cog::c_reovim_cmdline_edit_key());
e!(reovim_upcall_l4e_globpath, (a: *mut u8, b: *mut u8, c: *mut crate::garray::GArray, d: N, e: B), cor::globpath(a, b, c, d, e));
e!(reovim_upcall_l4e_get_list_range, (a: *mut *mut u8, b: *mut N, c: *mut N) -> N, co::reovim_get_list_range(a, b, c, OPT));
e!(reovim_upcall_l4e_cmdline_init, (), cob::cmdline_init());
e!(reovim_upcall_l4e_ex_comclear, (a: V), couc::ex_comclear(a));
e!(reovim_upcall_l4e_text_locked, () -> B, cog::c_text_locked());
e!(
    reovim_upcall_l4e_text_locked_msg,
    (),
    cog::c_text_locked_msg()
);
e!(reovim_upcall_l4e_expand_one, (a: V, b: *mut u8, c: *mut u8, d: N, e: N) -> *mut u8, co::reovim_ExpandOne(a, b, c, d, e, OPT));
e!(reovim_upcall_l4e_expand_cleanup, (a: V), co::reovim_ExpandCleanup(a, OPT));
e!(reovim_upcall_l4e_is_in_cmdwin, () -> B, cob::reovim_is_in_cmdwin(BND));
e!(reovim_upcall_l4e_text_or_buf_locked, () -> B, co::reovim_text_or_buf_locked(OPT));
e!(
    reovim_upcall_l4e_compute_cmdrow,
    (),
    co::reovim_compute_cmdrow(OPT)
);
e!(reovim_upcall_l4e_curbuf_locked, () -> B, co::reovim_curbuf_locked(OPT));
e!(reovim_upcall_l4e_cmdline_fuzzy_complete, (a: U) -> B, co::reovim_cmdline_fuzzy_complete(a, OPT));
e!(reovim_upcall_l4e_uc_clear, (a: V), couc::uc_clear(a.cast()));
e!(reovim_upcall_l4e_aborting, () -> B, er::c_aborting());
e!(reovim_upcall_l4e_should_abort, (a: N) -> B, er::c_should_abort(a));
e!(reovim_upcall_l4e_cause_errthrow, (a: U, b: B, c: B, d: B, e: *mut B) -> B, ep::reovim_cause_errthrow(a, b, c, d, e, &raw const er::reovim_ex_pending_host));
e!(reovim_upcall_l4e_enter_cleanup, (a: V), ec::reovim_enter_cleanup(a.cast(), &raw const er::reovim_ex_cleanup_host));
e!(reovim_upcall_l4e_leave_cleanup, (a: V), ec::reovim_leave_cleanup(a.cast(), &raw const er::reovim_ex_cleanup_host));
e!(reovim_upcall_l4e_put_eol, (a: V) -> N, crate::ex_session::reovim_put_eol(a));
e!(reovim_upcall_l4e_put_line, (a: V, b: U) -> N, crate::ex_session::reovim_put_line(a, b));
e!(reovim_upcall_l4e_menu_is_separator, (a: U) -> B, crate::menu::reovim_menu_is_separator(a));
e!(reovim_upcall_l4e_prof_child_enter, (a: *mut u64), prr::prof_child_enter(a));
e!(reovim_upcall_l4e_prof_child_exit, (a: *mut u64), prr::prof_child_exit(a));
e!(reovim_upcall_l4e_time_msg, (a: U, b: *const u64), prr::time_msg(a, b));
e!(reovim_upcall_l4e_profile_dump, (), prr::profile_dump());
e!(reovim_upcall_l4e_time_finish, (), pr::time_finish());
e!(reovim_upcall_l4e_profile_passed_limit, (a: u64) -> B, prr::profile_passed_limit(a));
e!(reovim_upcall_l4e_profile_passed_limit_clk, (a: u64, b: Clock) -> B, pr::reovim_profile_passed_limit(a, b));
e!(reovim_upcall_l4e_profile_setlimit, (a: i64, b: Clock) -> u64, pr::reovim_profile_setlimit(a, b));
e!(reovim_upcall_l4e_profile_msg, (a: u64, b: *mut u8, c: usize) -> U, pr::reovim_profile_msg(a, b, c));
e!(reovim_upcall_l4e_profile_divide, (a: u64, b: N) -> u64, pr::reovim_profile_divide(a, b));
e!(reovim_upcall_l4e_time_init, (a: U, b: U), prr::time_init(a, b));
e!(reovim_upcall_l4e_time_start, (a: U), prr::time_start(a));
e!(reovim_upcall_l4e_estack_pop, (), rt::estack_pop());
e!(reovim_upcall_l4e_estack_push, (a: N, b: *mut u8, c: N) -> V, rt::estack_push(a, b, c).cast());
e!(
    reovim_upcall_l4e_dump_source_stats,
    (),
    rt::script_bytes::dump_source_stats()
);
e!(reovim_upcall_l4e_source_runtime_vim_lua, (a: *mut u8, b: N) -> N, rtr::c_source_runtime_vim_lua(a, b));
e!(reovim_upcall_l4e_estack_sfile, (a: N) -> *mut u8, rtr::c_estack_sfile(a));
e!(reovim_upcall_l4e_expand_runtime_cmd, (a: *mut u8, b: *mut N, c: *mut *mut *mut u8) -> N, rtr::c_expand_runtime_cmd(a, b, c));
e!(reovim_upcall_l4e_expand_packadd_dir, (a: *mut u8, b: *mut N, c: *mut *mut *mut u8) -> N, rtr::c_expand_packadd_dir(a, b, c));
e!(reovim_upcall_l4e_expand_rt_dir, (a: *mut u8, b: N, c: *mut N, d: *mut *mut *mut u8, e: *mut *mut u8) -> N, rtr::c_expand_rt_dir(a, b, c, d, e));
e!(reovim_upcall_l4e_set_ctx_runtime_cmd, (a: V, b: U), rtr::c_set_context_in_runtime_cmd(a, b));
e!(reovim_upcall_l4e_runtimepath_default, (a: B) -> *mut u8, rtr::c_runtimepath_default(a));
e!(reovim_upcall_l4e_do_in_runtimepath, (a: *mut u8, b: N, c: RtpCb, d: V) -> N, rt::reovim_do_in_runtimepath(a, b, c, d));
e!(reovim_upcall_l4e_do_source, (a: *mut u8, b: B, c: N, d: *mut N) -> N, rt::commands::do_source(a, b, c, d));
e!(
    reovim_upcall_l4e_runtime_init,
    (),
    rt::cache::runtime_init()
);
e!(reovim_upcall_l4e_estack_init, (), rt::estack_init());
e!(reovim_upcall_l4e_load_plugins, (), rt::pack::load_plugins());
e!(
    reovim_upcall_l4e_list_version,
    (),
    crate::version::retired::list_version()
);
e!(reovim_upcall_l4e_min_vim_version, () -> N, crate::version::reovim_min_vim_version());
e!(reovim_upcall_l4e_viml_free_ast, (a: CommandExprAst), vler::viml_pexpr_free_ast(core::mem::transmute::<CommandExprAst, vl::expressions::Ast>(a)));
e!(reovim_upcall_l4e_viml_parse, (a: V, b: N) -> CommandExprAst, core::mem::transmute::<vl::expressions::Ast, CommandExprAst>(vler::viml_pexpr_parse(a.cast(), b)));
e!(reovim_upcall_l4e_viml_destroy, (a: V), vlr::viml_parser_destroy(a.cast()));
e!(reovim_upcall_l4e_viml_init_simple, (a: V, b: V, c: V), vl::reovim_viml_init(a.cast(), vlr::parser_simple_get_line, b, c.cast()));
