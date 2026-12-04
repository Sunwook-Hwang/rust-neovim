//! L4 downcalls from reovim-state into `reovim-command` (B8).
#![allow(clippy::too_many_arguments, unused_unsafe)]
use crate::arglist::retired as ar;
use crate::command as cm;
use crate::command::{
    arguments as ca, buffer_commands as cb, commandline as ccl, directories as cd, editing as ce,
    ex_cmds_retired as ecr, ex_docmd_retired as edr, file_edit as cfe, filename as cfn,
    help::{self as ch, retired as chr},
    lifecycle as clc, lookup as clk, navigation as cnv, parser as cp, printing as cpr,
    services as csv, settings as cst, shell_controller as csc, substitution as csu,
    write_commands as cwr,
};
use crate::upcalls_l4_eval::Getter;
use crate::value::abi_types::{Exarg, Replacement};
use core::ffi::c_void;
type B = bool;
type N = i32;
type V = *mut c_void;
type CV = *const c_void;
type U = *const u8;

macro_rules! e {
    ($n:ident, ($($a:ident: $t:ty),*) $(-> $r:ty)?, $body:expr) => {
        #[unsafe(export_name = stringify!($n))]
        pub unsafe extern "C-unwind" fn $n($($a: $t),*) $(-> $r)? {
            // SAFETY: L4 command link-time downcall shim; caller satisfies editor invariants.
            unsafe { $body }
        }
    };
}

/// Boxes a `CompiledBody` for the state-side handle; null when the call is too deep.
unsafe fn body_begin(cookie: V) -> V {
    // SAFETY: forwarded caller contract of `CompiledBody::begin`.
    match unsafe { cm::commandline::CompiledBody::begin(cookie) } {
        Some(body) => Box::into_raw(Box::new(body)).cast(),
        None => core::ptr::null_mut(),
    }
}

/// `CompiledBody::leave_try` with a boxed (or null) pending state, consumed here.
unsafe fn body_leave_try(body: V, pending: V, resume: B) -> B {
    // SAFETY: `body` came from `body_begin`; non-null `pending` from `body_enter_finally`.
    unsafe {
        let pending = (!pending.is_null())
            .then(|| *Box::from_raw(pending.cast::<cm::commandline::PendingTry>()));
        (*body.cast::<cm::commandline::CompiledBody>()).leave_try(pending, resume)
    }
}

// Moved with `command`/`arglist` from the L4 shims in reovim-state (upcall_exports_l4.rs).
e!(
    reovim_upcall_l4e_free_findfunc_opt,
    (),
    edr::free_findfunc_option()
);
e!(
    reovim_upcall_l4e_cmd_autowrite_all,
    (),
    cb::reovim_cmd_autowrite_all(&raw const ecr::reovim_buffer_command_host)
);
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
e!(
    reovim_upcall_l4e_ex_new_tab,
    (),
    cnv::reovim_ex_new_tab(&raw const edr::reovim_ex_navigation_host)
);
e!(
    reovim_upcall_l4e_get_local_additions,
    (),
    chr::get_local_additions()
);
e!(reovim_upcall_l4e_alist_exp, (a: *mut u8, b: *mut N, c: *mut *mut *mut u8, d: B) -> N, ar::get_arglist_exp(a, b, c, d));
e!(reovim_upcall_l4e_alist_init, (a: V), ar::alist_init(a.cast()));
e!(reovim_upcall_l4e_alist_name, (a: CV) -> *mut u8, ar::alist_name(a.cast()));
e!(reovim_upcall_l4e_alist_add, (a: V, b: *mut u8, c: N), ar::alist_add(a.cast(), b, c));
e!(reovim_upcall_l4e_alist_clear, (a: V), ar::alist_clear(a.cast()));
e!(reovim_upcall_l4e_alist_unlink, (a: V), ar::alist_unlink(a.cast()));
e!(reovim_upcall_l4e_check_arg_idx, (a: V), ar::check_arg_idx(a));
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
e!(reovim_upcall_l4e_ex_range, (a: U, b: *mut N, c: N) -> *mut u8, crate::command::reovim_ex_range(a, b, c));
e!(reovim_upcall_l4e_cmd_expr_locked, () -> B, clc::reovim_cmd_expression_locked(&raw const edr::reovim_quit_host));
e!(reovim_upcall_l4e_parse_modifiers, (a: V, b: *mut U, c: V, d: B) -> N, cp::reovim_parse_modifiers(a.cast(), b, c.cast(), d));
e!(reovim_upcall_l4e_parse_address, (a: V, b: *mut U, c: B) -> N, cp::reovim_parse_address(a.cast(), b, c));
e!(reovim_upcall_l4e_parse_cmdline, (a: *mut *mut u8, b: V, c: V, d: *mut U) -> B, cp::reovim_parse_cmdline(a, b.cast(), c.cast(), d));
e!(reovim_upcall_l4e_write_rename, (a: *mut u8) -> N, cwr::reovim_write_rename(a, &raw const ecr::reovim_write_host));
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
e!(reovim_upcall_l4e_free_cd_dir, (), edr::free_cd_dir());
e!(reovim_upcall_l4e_expr_map_locked, () -> B, edr::expr_map_locked());
e!(reovim_upcall_l4e_separate_nextcmd, (a: *mut Exarg), cfn::reovim_separate_nextcmd(a));
e!(reovim_upcall_l4e_expand_filename, (a: *mut Exarg, b: *mut *mut u8, c: *mut U) -> N, cfn::reovim_expand_filename(a, b, c));
e!(reovim_upcall_l4e_help_heuristic, (a: U, b: N, c: B) -> N, ch::reovim_help_heuristic(a, b, c));
e!(reovim_upcall_l4e_ex_close_tab, (a: N), cnv::reovim_ex_close_tab(a, &raw const edr::reovim_ex_navigation_host));
e!(reovim_upcall_l4e_cmd_dialog_changed, (a: V, b: B), cb::reovim_cmd_dialog_changed(a, b, &raw const ecr::reovim_buffer_command_host));
e!(reovim_upcall_l4e_cmd_close_terminal, (a: V) -> B, cb::reovim_cmd_close_terminal(a, &raw const ecr::reovim_buffer_command_host));
e!(reovim_upcall_l4e_autowrite, (a: V, b: B) -> N, ecr::retired_autowrite(a, b));
e!(reovim_upcall_l4e_setting_eval, (a: *mut u8, b: B, c: B) -> *mut u8, edr::setting_native::evaluate(a, b, c));

e!(reovim_upcall_l4e_cmd_skip_vimgrep_pat, (a: *mut u8, b: *mut *mut u8, c: *mut N) -> *mut u8, cm::ex_cmds_retired::retired_skip_vimgrep_pat(a, b, c));
e!(reovim_upcall_l4e_cmd_get_arglist_name, (a: V, b: N) -> *mut u8, crate::arglist::retired::get_arglist_name(a, b));
e!(reovim_upcall_l4e_cmd_get_command_name, (a: V, b: N) -> *mut u8, cm::ex_docmd_retired::get_command_name(a, b));
e!(
    reovim_upcall_l4e_cmd_handle_did_throw,
    (),
    cm::ex_docmd_retired::handle_did_throw()
);
e!(reovim_upcall_l4e_cmd_checkforcmd, (a: *mut *mut u8, b: U, c: N) -> B, cm::arguments::reovim_cmd_checkforcmd(a, b, c));
e!(reovim_upcall_l4e_cmd_exec_normal_cmd, (a: *mut u8, b: N, c: B), cm::ex_docmd_retired::exec_normal_cmd(a, b, c));
e!(reovim_upcall_l4e_cmd_save_current_state, (a: V) -> B, cm::ex_docmd_retired::save_current_state(a));
e!(reovim_upcall_l4e_cmd_restore_current_state, (a: V), cm::ex_docmd_retired::restore_current_state(a));
e!(reovim_upcall_l4e_cmd_source_getter, () -> CV, cm::commandline::source_getter());
e!(reovim_upcall_l4e_cmd_getline_cookie, (a: CV, b: V) -> V, cm::lines::reovim_cmd_getline_cookie(a, b));
e!(reovim_upcall_l4e_cmd_getline_equal, (a: CV, b: V, c: CV) -> B, cm::lines::reovim_cmd_getline_equal(a, b, c));
e!(reovim_upcall_l4e_cmd_set_ref_in_findfunc, (a: N) -> B, cm::ex_docmd_retired::set_ref_in_findfunc(a));
e!(reovim_upcall_l4e_cmd_exists, (a: U) -> N, cm::ex_docmd_retired::cmd_exists(a));
e!(reovim_upcall_l4e_cmd_find_cmdline_var, (a: U, b: *mut usize) -> isize, cm::ex_docmd_retired::find_cmdline_var(a, b));
e!(reovim_upcall_l4e_cmd_changedir_func, (a: *mut u8, b: N) -> B, cm::ex_docmd_retired::changedir_func(a, b));
e!(reovim_upcall_l4e_cmd_vim_mkdir_emsg, (a: U, b: N) -> N, cm::ex_docmd_retired::vim_mkdir_emsg(a, b));
e!(reovim_upcall_l4e_cmd_body_begin, (a: V) -> V, body_begin(a));
e!(reovim_upcall_l4e_cmd_body_run_pre, (a: V), (*a.cast::<cm::commandline::CompiledBody>()).run_pre());
e!(reovim_upcall_l4e_cmd_body_run_post, (a: V, b: U) -> B, (*a.cast::<cm::commandline::CompiledBody>()).run_post(b));
e!(reovim_upcall_l4e_cmd_body_enter_try, (a: V), (*a.cast::<cm::commandline::CompiledBody>()).enter_try());
e!(reovim_upcall_l4e_cmd_body_enter_finally, (a: V) -> V, Box::into_raw(Box::new((*a.cast::<cm::commandline::CompiledBody>()).enter_finally())).cast());
e!(reovim_upcall_l4e_cmd_body_leave_try, (a: V, b: V, c: B) -> B, body_leave_try(a, b, c));
e!(reovim_upcall_l4e_cmd_body_pending_free, (a: V), drop(Box::from_raw(a.cast::<cm::commandline::PendingTry>())));
e!(reovim_upcall_l4e_cmd_body_end, (a: V), Box::from_raw(a.cast::<cm::commandline::CompiledBody>()).end());

/// C-name exports for the Ex command table entries defined here: the generated table in
/// reovim-state names them as `extern` functions.
macro_rules! table_callback {
    ($n:ident, ($($a:ident : $t:ty),*) $(-> $r:ty)?, $target:path) => {
        #[unsafe(export_name = stringify!($n))]
        pub unsafe extern "C-unwind" fn $n($($a: $t),*) $(-> $r)? {
            // SAFETY: Same contract as the table slot; the arguments pass through unchanged.
            unsafe { $target($($a),*) }
        }
    };
}

table_callback!(ex_exusage, (eap: *mut Exarg), cm::help::retired::ex_exusage);
table_callback!(ex_help, (eap: *mut Exarg), cm::help::retired::ex_help);
table_callback!(ex_helpclose, (eap: *mut Exarg), cm::help::retired::ex_helpclose);
table_callback!(ex_helptags, (eap: *mut Exarg), cm::help::retired::ex_helptags);
table_callback!(ex_syncbind, (eap: *mut Exarg), cm::ex_docmd_retired::ex_syncbind);
table_callback!(ex_tabs, (eap: *mut Exarg), cm::ex_docmd_retired::ex_tabs);
table_callback!(ex_viusage, (eap: *mut Exarg), cm::help::retired::ex_viusage);

table_callback!(
    ex_submagic_preview,
    (eap: *mut Exarg, ns: N, bufnr: N) -> N,
    cm::ex_docmd_retired::ex_submagic_preview
);

/// # Safety
/// Forwards `command::services::reovim_do_cmdline_cmd` for `reovim-text::spell_language` (defined here since B8 moved `command`).
#[unsafe(export_name = "reovim_upcall_l3_do_cmdline_cmd")]
pub unsafe extern "C-unwind" fn reovim_upcall_l3_do_cmdline_cmd(cmd: *const u8) {
    // SAFETY: caller guarantees NUL-terminated `cmd`.
    unsafe {
        cm::services::reovim_do_cmdline_cmd(
            cmd,
            &raw const cm::ex_docmd_retired::reovim_ex_service_host,
        );
    }
}

#[cfg(test)]
mod getter_identity_tests {
    /// `do_cmdline` tells a user-function body from a sourced script by comparing the
    /// getter's address with `function_getter()`. Two distinct functions only share an
    /// address when the linker happens to fold one into the other, so the getter user
    /// functions run with must be the very function `function_getter()` returns.
    #[test]
    fn do_cmdline_recognises_the_getter_user_functions_run_with() {
        let passed = crate::value::expression::evaluator::userfunc::retired::reovim_userfunc_get_func_line_unwind
            as *const core::ffi::c_void;
        assert_eq!(
            crate::command::ex_docmd_retired::normal_native::function_getter(),
            passed
        );
    }
}
