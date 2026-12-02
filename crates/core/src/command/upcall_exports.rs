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
use crate::value::abi_types::{CommandExprAst, Exarg, Replacement, SavedEvent};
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

use super::{
    arguments as ca, buffer_commands as cb, commandline as ccl, directories as cd, editing as ce,
    ex_cmds_retired as ecr, ex_docmd_retired as edr, file_edit as cfe, filename as cfn,
    help::{self as ch, retired as chr},
    lifecycle as clc, lookup as clk, navigation as cnv, parser as cp, printing as cpr,
    services as csv, settings as cst, shell_controller as csc, substitution as csu,
    write_commands as cwr,
};
e!(reovim_upcall_l4e_do_cmdline, (a: *mut u8, b: Option<unsafe extern "C-unwind" fn(N, V, N, B) -> *mut u8>, c: V, d: N) -> N, ccl::do_cmdline(a, b, c, d));
e!(reovim_upcall_l4e_expand_sfile, (a: *mut u8) -> *mut u8, edr::expand_sfile(a));
e!(reovim_upcall_l4e_get_pressedreturn, () -> B, edr::get_pressedreturn());
e!(reovim_upcall_l4e_set_pressedreturn, (a: B), edr::set_pressedreturn(a));
e!(reovim_upcall_l4e_get_address, (a: *mut Exarg, b: *mut *mut u8, c: N, d: B, e: B, f: N, g: N, h: *mut U) -> N, cp::reovim_get_address(a, b, c, d, e, f, g, h));
e!(reovim_upcall_l4e_append_redir, (a: *mut u8, b: usize, c: U, d: U), csu::append_redir(a, b, c, d));
e!(reovim_upcall_l4e_ex_file, (a: *mut Exarg), cwr::reovim_ex_file(a, &raw const ecr::reovim_write_host));
e!(reovim_upcall_l4e_do_cmdline_cmd, (a: U) -> N, csv::reovim_do_cmdline_cmd(a, &raw const edr::reovim_ex_service_host));
e!(reovim_upcall_l4e_do_exedit, (a: *mut Exarg, b: V), ce::reovim_do_exedit(a, b));
e!(reovim_upcall_l4e_ex_errmsg, (a: U, b: U) -> *mut u8, csv::reovim_ex_errmsg(a, b, &raw const edr::reovim_ex_service_host));
e!(reovim_upcall_l4e_cmd_find_nextcmd, (a: U) -> *mut u8, ca::reovim_cmd_find_nextcmd(a));
e!(reovim_upcall_l4e_cmd_check_nextcmd, (a: *mut u8) -> *mut u8, ca::reovim_cmd_check_nextcmd(a));
e!(reovim_upcall_l4e_set_no_hlsearch, (a: B), cst::set_no_hlsearch(a));
e!(reovim_upcall_l4e_cmd_sleep, (a: i64, b: B), clc::reovim_cmd_sleep(a, b, &raw const edr::reovim_quit_host));
e!(reovim_upcall_l4e_ex_range, (a: U, b: *mut N, c: N) -> *mut u8, super::reovim_ex_range(a, b, c));
e!(reovim_upcall_l4e_cmd_expr_locked, () -> B, clc::reovim_cmd_expression_locked(&raw const edr::reovim_quit_host));
e!(reovim_upcall_l4e_parse_modifiers, (a: V, b: *mut U, c: V, d: B) -> N, cp::reovim_parse_modifiers(a.cast(), b, c.cast(), d));
e!(reovim_upcall_l4e_parse_address, (a: V, b: *mut U, c: B) -> N, cp::reovim_parse_address(a.cast(), b, c));
e!(reovim_upcall_l4e_parse_cmdline, (a: *mut *mut u8, b: V, c: V, d: *mut U) -> B, cp::reovim_parse_cmdline(a, b.cast(), c.cast(), d));
e!(reovim_upcall_l4e_write_rename, (a: *mut u8) -> N, cwr::reovim_write_rename(a, &raw const ecr::reovim_write_host));
e!(
    reovim_upcall_l4e_free_findfunc_opt,
    (),
    edr::free_findfunc_option()
);
e!(reovim_upcall_l4e_cleanup_help_tags, (a: N, b: *mut *mut u8), chr::cleanup_help_tags(a, b));
e!(reovim_upcall_l4e_excmd_get_argt, (a: N) -> u32, edr::excmd_get_argt(a));
e!(reovim_upcall_l4e_excmd_get_cmdidx, (a: U, b: usize) -> N, edr::excmd_get_cmdidx(a, b));
e!(reovim_upcall_l4e_execute_cmd, (a: V, b: V, c: B) -> N, edr::execute_cmd(a.cast(), b, c));
e!(reovim_upcall_l4e_expand_argopt, (a: *mut u8, b: V, c: V, d: *mut *mut *mut u8, e: *mut N) -> N, edr::expand_argopt(a, b, c, d, e));
e!(reovim_upcall_l4e_expand_findfunc, (a: *mut u8, b: *mut *mut *mut u8, c: *mut N) -> N, edr::expand_findfunc(a, b, c));
e!(reovim_upcall_l4e_find_help_tags, (a: U, b: *mut N, c: *mut *mut *mut u8, d: B) -> N, chr::find_help_tags(a, b, c, d));
e!(reovim_upcall_l4e_skip_cmd_arg, (a: *mut u8, b: B) -> *mut u8, edr::skip_cmd_arg(a, b));
e!(reovim_upcall_l4e_undo_cmdmod, (a: V), edr::undo_cmdmod(a.cast()));
e!(reovim_upcall_l4e_write_secure, () -> B, cwr::reovim_write_secure(&raw const ecr::reovim_write_host));
e!(reovim_upcall_l4e_filter_command, (a: *mut u8, b: *mut u8, c: *mut u8, d: B) -> *mut u8, csu::reovim_filter_command(a, b, c, d));
e!(
    reovim_upcall_l4e_cmd_autowrite_all,
    (),
    cb::reovim_cmd_autowrite_all(&raw const ecr::reovim_buffer_command_host)
);
e!(reovim_upcall_l4e_eval_filename, (a: *mut u8, b: U, c: *mut usize, d: *mut N, e: *mut U, f: *mut N, g: B) -> *mut u8, cfn::reovim_eval_filename(a, b, c, d, e, f, g));
e!(reovim_upcall_l4e_cmd_is_loclist, (a: N) -> B, clk::reovim_cmd_is_loclist(a, &raw const edr::reovim_ex_lookup_host));
e!(reovim_upcall_l4e_ex_cd, (a: *mut Exarg), cd::reovim_ex_cd(a));
e!(reovim_upcall_l4e_help_language, (a: *mut u8) -> *mut u8, ch::reovim_help_language(a));
e!(reovim_upcall_l4e_cmd_can_abandon, (a: V, b: B) -> B, cb::reovim_cmd_can_abandon(a, b, &raw const ecr::reovim_buffer_command_host));
e!(reovim_upcall_l4e_do_ecmd, (a: N, b: *mut u8, c: *mut u8, d: *mut Exarg, e: N, f: N, g: V) -> N, cfe::reovim_do_ecmd(a, b, c, d, e, f, g));
e!(reovim_upcall_l4e_filter_append_redir, (a: *mut u8, b: usize, c: U, d: U), csu::reovim_filter_append_redir(a, b, c, d));
e!(reovim_upcall_l4e_do_shell, (a: *mut u8, b: N), csc::reovim_do_shell(a, b));
e!(reovim_upcall_l4e_vimgrep_pattern, (a: *mut u8, b: *mut *mut u8, c: *mut N) -> *mut u8, csu::reovim_vimgrep_pattern(a, b, c));
e!(reovim_upcall_l4e_sub_message, (a: B) -> B, cpr::reovim_sub_message(a, &raw const ecr::reovim_printing_host));
e!(reovim_upcall_l4e_prepare_tagpreview, (a: B) -> B, ecr::retired_prepare_tagpreview(a));
e!(reovim_upcall_l4e_getfile, (a: N, b: *mut u8, c: *mut u8, d: B, e: N, f: B) -> N, ecr::retired_getfile(a, b, c, d, e, f));
e!(reovim_upcall_l4e_sub_get_replacement, (a: *mut Replacement), ecr::retired_sub_get_replacement(a));
e!(reovim_upcall_l4e_sub_set_replacement, (a: Replacement), ecr::retired_sub_set_replacement(a));
e!(
    reovim_upcall_l4e_filetype_maybe_enable,
    (),
    cst::filetype_maybe_enable()
);
e!(
    reovim_upcall_l4e_filetype_plugin_enable,
    (),
    cst::filetype_plugin_enable()
);
#[cfg(feature = "exitfree")]
e!(
    reovim_upcall_l4e_free_prev_shellcmd,
    (),
    ecr::free_prev_shellcmd()
);
e!(reovim_upcall_l4e_free_cd_dir, (), edr::free_cd_dir());
e!(reovim_upcall_l4e_expr_map_locked, () -> B, edr::expr_map_locked());
e!(reovim_upcall_l4e_separate_nextcmd, (a: *mut Exarg), cfn::reovim_separate_nextcmd(a));
e!(reovim_upcall_l4e_expand_filename, (a: *mut Exarg, b: *mut *mut u8, c: *mut U) -> N, cfn::reovim_expand_filename(a, b, c));
e!(reovim_upcall_l4e_help_heuristic, (a: U, b: N, c: B) -> N, ch::reovim_help_heuristic(a, b, c));
e!(reovim_upcall_l4e_ex_close_tab, (a: N), cnv::reovim_ex_close_tab(a, &raw const edr::reovim_ex_navigation_host));
e!(reovim_upcall_l4e_cmd_dialog_changed, (a: V, b: B), cb::reovim_cmd_dialog_changed(a, b, &raw const ecr::reovim_buffer_command_host));
e!(
    reovim_upcall_l4e_ex_new_tab,
    (),
    cnv::reovim_ex_new_tab(&raw const edr::reovim_ex_navigation_host)
);
e!(reovim_upcall_l4e_cmd_close_terminal, (a: V) -> B, cb::reovim_cmd_close_terminal(a, &raw const ecr::reovim_buffer_command_host));
e!(reovim_upcall_l4e_autowrite, (a: V, b: B) -> N, ecr::retired_autowrite(a, b));
e!(
    reovim_upcall_l4e_get_local_additions,
    (),
    chr::get_local_additions()
);
e!(reovim_upcall_l4e_setting_eval, (a: *mut u8, b: B, c: B) -> *mut u8, edr::setting_native::evaluate(a, b, c));

use crate::value::expression::text::{self as et, retired as etr};
const TXT: *const et::TextHost = &raw const etr::reovim_text_host;
e!(reovim_upcall_l4e_t_chartab, () -> U, etr::reovim_chartab());
e!(reovim_upcall_l4e_t_getdigits_int, (a: *mut *mut u8, b: B, c: N) -> N, et::reovim_getdigits_int(TXT, a, b, c));
e!(reovim_upcall_l4e_t_getdigits_int32, (a: *mut *mut u8, b: B, c: N) -> N, et::reovim_getdigits_int32(TXT, a, b, c));
e!(reovim_upcall_l4e_t_getdigits_long, (a: *mut *mut u8, b: B, c: core::ffi::c_long) -> core::ffi::c_long, et::reovim_getdigits_long(TXT, a, b, c));
e!(reovim_upcall_l4e_t_try_getdigits, (a: *mut *mut u8, b: *mut i64) -> B, etr::entry_try_getdigits(a, b));
e!(reovim_upcall_l4e_t_vim_isprintc, (a: N) -> B, etr::entry_vim_isprintc(a));
e!(reovim_upcall_l4e_t_vim_iswordc, (a: N) -> B, etr::entry_vim_iswordc(a));
e!(reovim_upcall_l4e_t_vim_iswordc_tab, (a: N, b: *const u64) -> B, etr::entry_vim_iswordc_tab(a, b));
e!(reovim_upcall_l4e_t_vim_iswordp, (a: U) -> B, etr::entry_vim_iswordp(a));
e!(reovim_upcall_l4e_t_vim_iswordp_buf, (a: U, b: V) -> B, et::reovim_vim_iswordp_buf(TXT, a, b));
e!(reovim_upcall_l4e_t_ptr2cells, (a: U) -> N, etr::entry_ptr2cells(a));
e!(reovim_upcall_l4e_t_char2cells, (a: N) -> N, et::reovim_char2cells(TXT, a));
e!(reovim_upcall_l4e_t_rem_backslash, (a: U) -> B, etr::entry_rem_backslash(a));
e!(reovim_upcall_l4e_t_transchar, (a: N) -> *mut u8, etr::entry_transchar(a));
e!(reovim_upcall_l4e_t_transchar_byte_buf, (a: CV, b: N) -> *mut u8, et::reovim_transchar_byte_buf(TXT, a, b));
e!(reovim_upcall_l4e_t_trans_characters, (a: *mut u8, b: N), et::reovim_trans_characters(TXT, a, b));
e!(reovim_upcall_l4e_t_backslash_halve_save, (a: U) -> *mut u8, etr::entry_backslash_halve_save(a));
e!(reovim_upcall_l4e_t_vim_strsize, (a: U) -> N, etr::entry_vim_strsize(a));
e!(reovim_upcall_l4e_t_vim_strnsize, (a: U, b: N) -> N, etr::entry_vim_strnsize(a, b));
e!(reovim_upcall_l4e_t_getwhitecols_curline, () -> isize, etr::entry_getwhitecols_curline());
e!(reovim_upcall_l4e_t_buf_init_chartab, (a: V, b: B) -> N, et::reovim_buf_init_chartab(TXT, a, b));
e!(reovim_upcall_l4e_t_parse_isopt, (a: U, b: V, c: B) -> N, et::reovim_parse_isopt(TXT, a, b, c));
e!(reovim_upcall_l4e_t_concat_str, (a: U, b: U) -> *mut u8, et::reovim_concat_str(TXT, a, b));
e!(reovim_upcall_l4e_t_str_foldcase, (a: U, b: N, c: *mut u8, d: N) -> *mut u8, et::reovim_str_foldcase(TXT, a, b, c, d));
e!(reovim_upcall_l4e_t_shellescape, (a: U, b: B, c: B) -> *mut u8, et::reovim_vim_strsave_shellescape(TXT, a, b, c));
e!(reovim_upcall_l4e_t_strcase_save, (a: U, b: B) -> *mut u8, et::reovim_strcase_save(TXT, a, b));
e!(reovim_upcall_l4e_t_strrep, (a: U, b: U, c: U) -> *mut u8, et::reovim_strrep(TXT, a, b, c));
e!(reovim_upcall_l4e_t_tv_nr, (a: *mut crate::value::Value, b: *mut N) -> i64, et::reovim_tv_nr(TXT, a.cast(), b));
e!(reovim_upcall_l4e_t_tv_str, (a: *mut crate::value::Value, b: *mut N, c: *mut *mut u8) -> U, et::reovim_tv_str(TXT, a.cast(), b, c));
e!(reovim_upcall_l4e_t_tv_ptr, (a: *mut crate::value::Value, b: *mut N) -> CV, et::reovim_tv_ptr(TXT, a.cast(), b));
e!(reovim_upcall_l4e_t_tv_float, (a: *mut crate::value::Value, b: *mut N) -> f64, et::reovim_tv_float(TXT, a.cast(), b));
e!(reovim_upcall_l4e_t_fmt_overflow, (a: U), et::reovim_format_overflow_error(TXT, a));
e!(reovim_upcall_l4e_t_parse_fmt_types, (a: *mut *mut U, b: *mut N, c: U, d: *mut crate::value::Value) -> N, et::reovim_parse_fmt_types(TXT, a, b, c, d.cast()));
e!(reovim_upcall_l4e_t_f_charclass, (a: V, b: V, c: *const u64, d: crate::unicode::Property), et::reovim_f_charclass(TXT, a.cast(), b.cast(), c, d));
e!(reovim_upcall_l4e_t_byteidx_common, (a: V, b: V, c: B), et::reovim_byteidx_common(TXT, a.cast(), b.cast(), c));
e!(reovim_upcall_l4e_t_strchar_common, (a: V, b: V, c: B), et::reovim_strchar_common(TXT, a.cast(), b.cast(), c));
e!(reovim_upcall_l4e_t_f_strwidth, (a: V, b: V, c: *const crate::unicode::WidthOptions, d: crate::unicode::Property, e: unsafe extern "C" fn(i32, i32, *mut i32) -> bool, f: B), et::reovim_f_strwidth(TXT, a.cast(), b.cast(), c, d, e, f));
e!(reovim_upcall_l4e_t_transstr, (a: U, b: B) -> *mut u8, et::reovim_transstr(TXT, a, b));
e!(reovim_upcall_l4e_t_transchar_buf, () -> *mut u8, (*TXT).translate_buf());
e!(reovim_upcall_l4e_t_chartab_init, () -> B, *(*TXT).initialized());
e!(reovim_upcall_l4e_t_f_str_builtin, (id: u8, a: V, b: V), match id {
    0 => et::reovim_f_charidx(TXT, a.cast(), b.cast()),
    1 => et::reovim_f_str2list(TXT, a.cast(), b.cast()),
    2 => et::reovim_f_str2nr(TXT, a.cast(), b.cast()),
    3 => et::reovim_f_strcharpart(TXT, a.cast(), b.cast()),
    4 => et::reovim_f_strchars(TXT, a.cast(), b.cast()),
    5 => et::reovim_f_strdisplaywidth(TXT, a.cast(), b.cast()),
    6 => et::reovim_f_strgetchar(TXT, a.cast(), b.cast()),
    7 => et::reovim_f_stridx(TXT, a.cast(), b.cast()),
    8 => et::reovim_f_strlen(TXT, a.cast(), b.cast()),
    9 => et::reovim_f_strpart(TXT, a.cast(), b.cast()),
    10 => et::reovim_f_strridx(TXT, a.cast(), b.cast()),
    11 => et::reovim_f_strtrans(TXT, a.cast(), b.cast()),
    12 => et::reovim_f_strutf16len(TXT, a.cast(), b.cast()),
    13 => et::reovim_f_tolower(TXT, a.cast(), b.cast()),
    14 => et::reovim_f_toupper(TXT, a.cast(), b.cast()),
    15 => et::reovim_f_tr(TXT, a.cast(), b.cast()),
    16 => et::reovim_f_trim(TXT, a.cast(), b.cast()),
    _ => et::reovim_f_utf16idx(TXT, a.cast(), b.cast()),
});

use crate::value::expression::evaluator::{parser as ep2, vars as ev, vars::retired as evr};
const EVH: *const crate::value::expression::evaluator::EvaluatorHost =
    &raw const evr::reovim_evaluator_host;
const VRH: *const ev::VarRuntimeHost = &raw const evr::reovim_var_runtime_host;
e!(reovim_upcall_l4e_v_get_nr, (a: N) -> i64, evr::entry_get_vim_var_nr(a));
e!(reovim_upcall_l4e_v_get_str, (a: N) -> *mut u8, evr::entry_get_vim_var_str(a));
e!(reovim_upcall_l4e_v_get_list, (a: N) -> *mut crate::value::List, ev::get_vim_var_list(a));
e!(reovim_upcall_l4e_v_set_nr, (a: N, b: i64), ev::set_vim_var_nr(a, b));
e!(reovim_upcall_l4e_v_set_str, (a: N, b: U, c: isize), evr::entry_set_vim_var_string(a, b, c));
e!(reovim_upcall_l4e_v_set_type, (a: N, b: N), evr::entry_set_vim_var_type(a, b));
e!(reovim_upcall_l4e_v_set_tv, (a: N, b: *mut crate::value::Value), ev::reovim_vars_set_value(a, b, VRH));
e!(reovim_upcall_l4e_v_set_char, (a: N), ev::reovim_vars_set_char(a, VRH));
e!(reovim_upcall_l4e_v_set_cmdarg, (a: V, b: *mut u8) -> *mut u8, evr::entry_set_cmdarg(a.cast(), b));
e!(reovim_upcall_l4e_v_clear, (a: *mut crate::hashtab::HashTable), evr::entry_vars_clear(a));
e!(reovim_upcall_l4e_v_unref_dict, (a: *mut crate::value::Dict), ev::reovim_vars_unref_dict(a, VRH));
e!(reovim_upcall_l4e_v_diff, (a: U, b: U, c: U), ev::reovim_vars_diff(a, b, c, VRH));
e!(reovim_upcall_l4e_v_patch, (a: U, b: U, c: U), ev::reovim_vars_patch(a, b, c, VRH));
e!(reovim_upcall_l4e_v_charconvert, (a: U, b: U, c: U, d: U) -> N, ev::reovim_vars_charconvert(a, b, c, d, VRH));
e!(reovim_upcall_l4e_v_get_var_value, (a: U) -> *mut u8, evr::entry_get_var_value(a));
e!(
    reovim_upcall_l4e_v_reset_options,
    (),
    ev::reovim_vars_reset_options(VRH)
);
e!(reovim_upcall_l4e_v_heredoc, (a: V, b: *mut u8, c: B) -> *mut crate::value::List, ev::reovim_vars_heredoc(a.cast(), b, c, VRH));
e!(reovim_upcall_l4e_v_get_global_dict, () -> *mut crate::value::Dict, ev::reovim_vars_get_global_dict(VRH));
e!(reovim_upcall_l4e_v_internal_str, (a: U, b: *mut u8), ev::reovim_vars_internal_string(a, b, VRH));
e!(reovim_upcall_l4e_v_spell_expr, (a: U, b: *mut u8) -> *mut crate::value::List, evr::entry_eval_spell_expr(a, b));
e!(reovim_upcall_l4e_v_spellword, (a: *mut crate::value::List, b: *mut U) -> N, evr::entry_get_spellword(a, b));
e!(reovim_upcall_l4e_v_check_ro, (a: N, b: U, c: usize) -> B, evr::entry_var_check_ro(a, b, c));
e!(reovim_upcall_l4e_p_do_unlet, (a: U, b: usize, c: B) -> N, ep2::reovim_do_unlet(EVH, a, b, c));
e!(reovim_upcall_l4e_p_var_redir_str, (a: U, b: N), ep2::reovim_var_redir_str(EVH, a, b));
e!(reovim_upcall_l4e_p_f_string, (a: *mut crate::value::Value, b: *mut crate::value::Value), ep2::reovim_f_string(EVH, a, b));
e!(reovim_upcall_l4e_p_tv_tostring, (a: *mut crate::value::Value, b: B) -> *mut u8, ep2::reovim_typval_tostring(EVH, a, b));
e!(reovim_upcall_l4e_p_encode_list_write, (a: V, b: U, c: usize), ep2::reovim_encode_list_write(EVH, a, b, c));
e!(reovim_upcall_l4e_p_do_string_sub, (a: *mut u8, b: usize, c: *mut u8, d: *mut u8, e: *mut crate::value::Value, f: U, g: *mut usize) -> *mut u8, ep2::reovim_do_string_sub(EVH, a, b, c, d, e, f, g));
e!(reovim_upcall_l4e_p_get_v_event, (a: *mut SavedEvent) -> *mut crate::value::Dict, ep2::reovim_get_v_event(EVH, a));
e!(reovim_upcall_l4e_p_restore_v_event, (a: *mut crate::value::Dict, b: *mut SavedEvent), ep2::reovim_restore_v_event(EVH, a, b));
e!(reovim_upcall_l4e_p_var_item_copy, (a: CV, b: *const crate::value::Value, c: *mut crate::value::Value, d: B, e: N) -> N, ep2::reovim_var_item_copy(EVH, a, b, c, d, e));
e!(reovim_upcall_l4e_p_set_selfdict, (a: *mut crate::value::Value, b: *mut crate::value::Dict), ep2::reovim_set_selfdict(EVH, a, b));
e!(reovim_upcall_l4e_p_encode_vim_to_msgpack, (a: V, b: *mut crate::value::Value, c: U) -> N, ep2::encoding::retired::retired_encode_vim_to_msgpack(a.cast(), b, c));
