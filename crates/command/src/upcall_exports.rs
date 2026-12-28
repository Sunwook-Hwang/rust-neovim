//! L4 downcalls from reovim-state into `reovim-command` (B8).
#![allow(clippy::too_many_arguments, unused_unsafe)]
use crate::arglist::retired as ar;
use crate::command as cm;
use crate::command::{
    arguments as ca, buffer_commands as cb, commandline as ccl, directories as cd, editing as ce,
    ex_cmds_retired as ecr, ex_docmd_retired as edr, file_edit as cfe, filename as cfn, help,
    lifecycle as clc, lookup as clk, navigation as cnv, parser as cp, printing as cpr,
    services as csv, settings as cst, shell_controller as csc, substitution as csu,
    write_commands as cwr,
};
use crate::value::abi_types::Exarg;
use core::ffi::{CStr, c_void};
use reovim_base::typed_refs::{LiveBuffer, LiveWindow};
use reovim_features::ex_command::ExCommand;
type B = bool;
type N = i32;
type V = *mut c_void;
type CV = *const c_void;
type U = *const u8;

macro_rules! e_safe {
    ($n:ident, ($($a:ident: $t:ty),*) $(-> $r:ty)?, $body:expr) => {
        #[unsafe(export_name = stringify!($n))]
        pub extern "C-unwind" fn $n($($a: $t),*) $(-> $r)? {
            $body
        }
    };
}

macro_rules! e {
    ($n:ident, $($rest:tt)*) => {
        e!("C-unwind" $n, $($rest)*);
    };
    ($abi:literal $n:ident, ($($a:ident: $t:ty),*) $(-> $r:ty)?, $body:expr) => {
        #[unsafe(export_name = stringify!($n))]
        pub unsafe extern $abi fn $n($($a: $t),*) $(-> $r)? {
            // SAFETY: L4 command link-time downcall shim; caller satisfies editor invariants.
            unsafe { $body }
        }
    };
}

/// Boxes a `CompiledBody` for the state-side handle; null when the call is too deep.
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_cmd_body_begin(level: N, aborts: B) -> V {
    match cm::commandline::CompiledBody::begin(level, aborts) {
        Some(body) => Box::into_raw(body).cast(),
        None => core::ptr::null_mut(),
    }
}

/// `CompiledBody::leave_try` with a boxed (or null) pending state, consumed here.
fn body_leave_try(body: V, pending: V, resume: B) -> B {
    // SAFETY: `body` came from `body_begin`; non-null `pending` from `body_enter_finally`.
    unsafe {
        let pending = (!pending.is_null())
            .then(|| *Box::from_raw(pending.cast::<cm::commandline::PendingTry>()));
        (*body.cast::<cm::commandline::CompiledBody>()).leave_try(pending, resume)
    }
}

// Moved with `command`/`arglist` from the L4 shims in reovim-state (upcall_exports_l4.rs).
e_safe!(
    reovim_upcall_l4e_cmd_autowrite_all,
    (),
    cb::reovim_cmd_autowrite_all()
);
e_safe!(
    reovim_upcall_l4e_filetype_maybe_enable,
    (),
    cst::filetype_maybe_enable()
);
e_safe!(
    reovim_upcall_l4e_filetype_plugin_enable,
    (),
    cst::filetype_plugin_enable()
);
e_safe!(reovim_upcall_l4e_ex_new_tab, (), cnv::reovim_ex_new_tab());
e_safe!(
    reovim_upcall_l4e_get_local_additions,
    (),
    help::add_local_additions()
);
/// The files that the arguments in `text` name; `'wildignore'` counts when `wildignore`.
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_alist_exp(
    text: &core::ffi::CStr,
    wildignore: B,
) -> Option<reovim_base::found_names::FoundNames> {
    ar::get_arglist_exp(text, wildignore)
}
/// Adds the file `name` of the command line to the global argument list.
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_alist_add(name: &core::ffi::CStr, use_curbuf: B) {
    ar::add_startup_file(name, use_curbuf);
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_alist_unlink(args: &reovim_base::arglist::Args) {
    ar::unlink(args);
}
e_safe!(reovim_upcall_l4e_check_arg_idx, (a: LiveWindow<'_>), ar::check_arg_idx(a));
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_expand_sfile(text: &CStr) -> Option<std::ffi::CString> {
    cfn::reovim_expand_sfile(text)
}
e_safe!(reovim_upcall_l4e_get_pressedreturn, () -> B, edr::get_pressedreturn());
e_safe!(reovim_upcall_l4e_set_pressedreturn, (a: B), edr::set_pressedreturn(a));
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_get_address(
    text: &core::ffi::CStr,
    request: &crate::value::ex_command::AddressRequest,
) -> Result<(i32, usize), Option<&'static core::ffi::CStr>> {
    cp::reovim_get_address(text.into(), request)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_append_redir(line: &mut [u8], opt: &[u8], name: &[u8]) {
    csu::append_redir(line, opt, name);
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_ex_file(command: &mut ExCommand<'_>) {
    cwr::reovim_ex_file(command);
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_do_cmdline_cmd(command: &core::ffi::CStr) -> N {
    csv::run_command(command)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_run_lines(
    line: Option<&core::ffi::CStr>,
    source: Option<&dyn reovim_base::line_source::LineSource>,
    flags: N,
) -> N {
    ccl::run_lines(line, source, flags)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_do_exedit(command: &mut ExCommand<'_>, old_window: *mut c_void) {
    ce::edit_command(command, old_window);
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_expand_filename(
    command: &mut ExCommand<'_>,
) -> Result<(), Option<&'static core::ffi::CStr>> {
    cfn::reovim_expand_filename(command)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_ex_errmsg(
    message: &CStr,
    arg: Option<&CStr>,
) -> std::borrow::Cow<'static, CStr> {
    csv::reovim_ex_errmsg(message, arg)
}
e!(reovim_upcall_l4e_cmd_find_nextcmd, (a: U) -> *mut u8, ca::reovim_cmd_find_nextcmd(a));
e!(reovim_upcall_l4e_cmd_check_nextcmd, (a: *mut u8) -> *mut u8, ca::reovim_cmd_check_nextcmd(a));
e_safe!(reovim_upcall_l4e_set_no_hlsearch, (a: B), cst::set_no_hlsearch(a));
e_safe!(reovim_upcall_l4e_cmd_sleep, (a: i64, b: B), clc::reovim_cmd_sleep(a, b));
e_safe!(reovim_upcall_l4e_cmd_expr_locked, () -> B, clc::reovim_cmd_expression_locked());
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_skip_modifiers(command: &mut ExCommand<'_>) {
    cp::skip_modifiers(command);
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_parse_address(
    command: &mut ExCommand<'_>,
    silent: bool,
) -> Result<(), Option<&'static core::ffi::CStr>> {
    cp::reovim_parse_address(command, silent)
}
/// # Safety
/// `parsed` is an empty `ParseInfo` that nobody else uses.
#[unsafe(no_mangle)]
pub unsafe fn reovim_upcall_l4e_parse_cmdline(
    command: &mut reovim_features::ex_command::ExCommand<'_>,
    parsed: V,
) -> B {
    // SAFETY: the caller keeps the contract above.
    let info = unsafe { &mut *parsed.cast::<cp::ParseInfo>() };
    cp::reovim_parse_cmdline(command, info).is_ok()
}
e!(reovim_upcall_l4e_write_rename, (a: *mut u8) -> N, cwr::reovim_write_rename(core::ffi::CStr::from_ptr(a.cast())));
e_safe!(reovim_upcall_l4e_excmd_get_argt, (a: N) -> u32, edr::excmd_get_argt(a));
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_excmd_get_cmdidx(name: &[u8], length: usize) -> N {
    clk::reovim_cmd_get_cmdidx(name, length)
}
/// # Safety
/// `parsed` starts with the modifiers that `reovim_upcall_l4e_parse_cmdline` stored; they end here.
#[unsafe(no_mangle)]
pub unsafe fn reovim_upcall_l4e_execute_cmd(
    command: &mut ExCommand<'_>,
    parsed: V,
    preview: B,
) -> N {
    // SAFETY: the caller keeps the contract above.
    let modifiers = unsafe { parsed.cast::<cm::dispatch::NativeModifiers>().read() };
    edr::execute_cmd(command, modifiers, preview)
}
/// What completes the `++opt` argument in front of the cursor; `None` when nothing does.
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_expand_argopt(
    typed: &core::ffi::CStr,
    xp: &reovim_base::expand::Expand,
    matches: &mut reovim_base::found_names::NameMatches<'_>,
) -> Option<reovim_base::found_names::FoundNames> {
    cfn::reovim_expand_argopt(typed, xp, matches)
}
/// The names that `'findfunc'` gives for `pattern`.
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_expand_findfunc(
    pattern: &core::ffi::CStr,
) -> Option<reovim_base::found_names::FoundNames> {
    edr::expand_findfunc(pattern)
}
e!(reovim_upcall_l4e_skip_cmd_arg, (a: *mut u8, b: B) -> *mut u8, edr::skip_cmd_arg(a, b));
e!(reovim_upcall_l4e_undo_cmdmod, (a: V), edr::undo_cmdmod(&mut *a.cast()));
e_safe!(reovim_upcall_l4e_write_secure, () -> B, cwr::reovim_write_secure());
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_filter_command(
    command: &core::ffi::CStr,
    input: Option<&core::ffi::CStr>,
    output: Option<&core::ffi::CStr>,
    do_in: B,
) -> std::ffi::CString {
    csu::reovim_filter_command(command, input, output, do_in)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_eval_filename(
    text: &CStr,
    empty_error: B,
) -> Result<reovim_base::ex_scan::SpecialName, &'static CStr> {
    cfn::reovim_eval_filename(text, empty_error)
}
e_safe!(reovim_upcall_l4e_cmd_is_loclist, (a: N) -> B, clk::reovim_cmd_is_loclist(a));
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_ex_cd(command: &mut ExCommand<'_>) {
    crate::command::directories::reovim_ex_cd(command);
}
e_safe!(reovim_upcall_l4e_cmd_can_abandon, (a: LiveBuffer<'_>, b: B) -> B, cb::reovim_cmd_can_abandon(a, b));
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_do_ecmd(
    number: N,
    name: Option<&CStr>,
    line: N,
    flags: N,
    old_window: Option<LiveWindow<'_>>,
) -> N {
    cfe::do_ecmd(number, name, None, None, line, flags, old_window)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_do_shell(command: &core::ffi::CStr, flags: N) {
    csc::reovim_do_shell(command, flags);
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_vimgrep_pattern(
    text: &core::ffi::CStr,
    terminate: B,
) -> Option<crate::value::ex_command::VimgrepPattern> {
    csu::find_vimgrep_pattern(text, terminate)
}
e_safe!(reovim_upcall_l4e_sub_message, (a: B) -> B, cpr::reovim_sub_message(a));
e_safe!(reovim_upcall_l4e_prepare_tagpreview, (a: B) -> B, ecr::retired_prepare_tagpreview(a));
/// `getfile()`: goes to the buffer `number`, or to the file `name` when that is 0.
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_getfile(
    number: N,
    name: Option<&core::ffi::CStr>,
    set_mark: B,
    line: N,
    force: B,
) -> N {
    crate::command::write_commands::getfile(number, name, set_mark, line, force)
}
e_safe!(reovim_upcall_l4e_free_cd_dir, (), edr::free_cd_dir());
e_safe!(reovim_upcall_l4e_expr_map_locked, () -> B, edr::expr_map_locked());
e_safe!(reovim_upcall_l4e_cmd_dialog_changed, (a: LiveBuffer<'_>, b: B), cb::reovim_cmd_dialog_changed(a, b));
e_safe!(reovim_upcall_l4e_cmd_close_terminal, (a: LiveBuffer<'_>) -> B, cb::reovim_cmd_close_terminal(a));
e_safe!(reovim_upcall_l4e_autowrite, (a: LiveBuffer<'_>, b: B) -> N, ecr::retired_autowrite(a, b));
e!(reovim_upcall_l4e_setting_eval, (a: *mut u8, b: B, c: B) -> *mut u8, crate::value::expression::evaluator::lifecycle::eval_to_string(core::ffi::CStr::from_ptr(a.cast()), b, c));

#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_cmd_get_arglist_name(a: &reovim_base::expand::Expand, b: N) -> *mut u8 {
    crate::arglist::retired::get_arglist_name(a, b)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_cmd_get_command_name(a: &reovim_base::expand::Expand, b: N) -> *mut u8 {
    cm::ex_docmd_retired::get_command_name(a, b)
}
e_safe!(
    reovim_upcall_l4e_cmd_handle_did_throw,
    (),
    cm::ex_docmd_retired::handle_did_throw()
);
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_cmd_exists(name: &[u8]) -> N {
    clk::reovim_cmd_exists(name)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_full_command_name(text: &[u8]) -> Option<Vec<u8>> {
    clk::full_command_name(text)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_cmd_find_cmdline_var(text: &[u8]) -> Option<usize> {
    cm::filename::match_cmdline_variable(text).map(|(_, length)| length)
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_cmd_changedir_func(new_dir: Option<&CStr>, scope: N) -> B {
    new_dir.is_some_and(|dir| cm::directories::change_directory_to(dir.to_bytes(), scope))
}
#[unsafe(no_mangle)]
pub fn reovim_upcall_l4e_cmd_vim_mkdir_emsg(name: &CStr, mode: N) -> N {
    cm::ex_docmd_retired::vim_mkdir_emsg(name, mode)
}
e!(reovim_upcall_l4e_cmd_body_run_pre, (a: V), (*a.cast::<cm::commandline::CompiledBody>()).run_pre());
e!(reovim_upcall_l4e_cmd_body_run_post, (a: V, b: U) -> B, (*a.cast::<cm::commandline::CompiledBody>()).run_post(core::ffi::CStr::from_ptr(b.cast())));
e!(reovim_upcall_l4e_cmd_body_enter_try, (a: V), (*a.cast::<cm::commandline::CompiledBody>()).enter_try());
e!(reovim_upcall_l4e_cmd_body_enter_finally, (a: V) -> V, Box::into_raw(Box::new((*a.cast::<cm::commandline::CompiledBody>()).enter_finally())).cast());
e_safe!(reovim_upcall_l4e_cmd_body_leave_try, (a: V, b: V, c: B) -> B, body_leave_try(a, b, c));
e!(reovim_upcall_l4e_cmd_body_pending_free, (a: V), drop(Box::from_raw(a.cast::<cm::commandline::PendingTry>())));
e!(reovim_upcall_l4e_cmd_body_end, (a: V), Box::from_raw(a.cast::<cm::commandline::CompiledBody>()).end());
