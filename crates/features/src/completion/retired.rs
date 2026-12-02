//! Retired `cmdexpand.c` (REOVIM_RUST_CORE): its C entry points, its file-scope state
//! (the cmdline popup-menu state, `cmd_showtail`, `may_expand_pattern`,
//! `pre_incsearch_pos`, `cmdline_orig` and the two `:filetype` / `:breakadd` selectors),
//! the `static` completion getters the generic-completion table names, and the six
//! `reovim_completion_*` accessors `reovim_option_host` (optionstr.c) still names.
//! Every entry point calls the Rust implementation with the host table the C wrapper
//! passed. `tests/cmdline_retired_cmdexpand_verify.py` checks the table and the state
//! against the original C definitions.
#![allow(non_upper_case_globals, non_snake_case, dead_code)]
use super::boundary::{
    BoundaryHost, reovim_ExpandInit, reovim_clear_cmdline_orig, reovim_cmdline_compl_is_fuzzy,
    reovim_cmdline_compl_pattern, reovim_cmdline_pum_cleanup, reovim_get_mapclear_arg,
    reovim_get_messages_arg, reovim_get_retab_arg,
};
use super::ex_getln_retired::reovim_command_boundary_host;
use super::user_context::usercmd_retired::{
    get_user_cmd_addr_type, get_user_cmd_complete, get_user_cmd_flags, get_user_cmd_nargs,
    get_user_commands,
};
use super::{
    CompletionRuntime, GenericCompletion, PopupItem, reovim_ExpandCleanup, reovim_ExpandGeneric,
    reovim_ExpandOne, reovim_addstar, reovim_cmdline_fuzzy_complete, reovim_cmdline_pum_active,
    reovim_cmdline_pum_display, reovim_cmdline_pum_remove, reovim_expand_cmdline,
    reovim_f_cmdcomplete_info, reovim_f_getcompletion, reovim_f_getcompletiontype,
    reovim_get_breakadd_arg, reovim_get_filetypecmd_arg, reovim_get_healthcheck_names,
    reovim_get_lsp_arg, reovim_get_scriptnames_arg, reovim_globpath, reovim_nextwild,
    reovim_set_cmd_context, reovim_set_expand_context, reovim_showmatches, reovim_wildmenu_cleanup,
    reovim_wildmenu_process_key, reovim_wildmenu_translate_key,
};
use crate::environment::get_env_name;
use crate::environment::locale::{get_lang_arg, get_locales};
use crate::garray::GArray;
unsafe extern "C" fn get_highlight_name(xp: *mut c_void, idx: i32) -> *mut u8 {
    // SAFETY: forwarded to `reovim_display::highlight_group::retired::get_highlight_name`.
    unsafe { crate::upcalls_l4_display::reovim_upcall_l4d_hg_get_name(xp, idx) }
}
unsafe extern "C" fn get_menu_name(xp: *mut c_void, idx: i32) -> *mut u8 {
    // SAFETY: forwarded to `reovim_ui::menu::retired::get_menu_name` via L6 UI upcall.
    unsafe { crate::upcalls_l6_ui::reovim_upcall_l6u_menu_get_name(xp, idx) }
}
pub(crate) unsafe extern "C" fn get_menu_names(xp: *mut c_void, idx: i32) -> *mut u8 {
    // SAFETY: forwarded to `reovim_ui::menu::retired::get_menu_names` via L6 UI upcall.
    unsafe { crate::upcalls_l6_ui::reovim_upcall_l6u_menu_get_names(xp, idx) }
}
use crate::options::{OptionGetter, OptionHost};
use crate::regex::Match;
use crate::startup::globals_retired;
use crate::value::abi_types::EvalFuncData as Data;
use crate::value::{Value, mbyte::Position};
use core::{ffi::c_void, ptr};

// The getters the generic-completion table names that live in other files.
use crate::autocmd::retired::{expand_get_augroup_name, expand_get_event_name};
/// `get_history_arg` lives in L5 `cmdhist_retired`; the table slot needs a C-ABI function.
unsafe extern "C" fn get_history_arg(xp: *mut c_void, idx: i32) -> *mut u8 {
    // SAFETY: Same contract as the C `get_history_arg`; the L5 shim forwards both arguments.
    unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_h_get_history_arg(xp, idx) }
}
use crate::profile_retired::get_profile_name;
unsafe extern "C" fn get_sign_name(xp: *mut c_void, idx: i32) -> *mut u8 {
    // SAFETY: forwarded to `reovim_ui::signs::retired::get_sign_name` via L6 UI upcall.
    unsafe { crate::upcalls_l6_ui::reovim_upcall_l6u_sign_get_name(xp, idx) }
}
unsafe extern "C" fn get_syntax_name(xp: *mut c_void, idx: i32) -> *mut u8 {
    // SAFETY: caller upholds `get_syntax_name` expand-context preconditions.
    unsafe { crate::upcalls_l6_ui::reovim_upcall_l6u_syn_get_syntax_name(xp, idx) }
}
unsafe extern "C" fn get_syntime_arg(xp: *mut c_void, idx: i32) -> *mut u8 {
    // SAFETY: caller upholds `get_syntime_arg` expand-context preconditions.
    unsafe { crate::upcalls_l6_ui::reovim_upcall_l6u_syn_get_syntime_arg(xp, idx) }
}
/// The generic-completion table slot needs a C-ABI function; the getter lives in L4 `reovim-expr`.
unsafe extern "C" fn get_user_func_name(xp: *mut c_void, idx: i32) -> *mut u8 {
    // SAFETY: Same contract as the C `get_user_func_name`; the L4 shim forwards both arguments.
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_x_get_user_func_name(xp, idx) }
}
/// The generic-completion table slot needs a C-ABI function; the getter lives in L4 `reovim-expr`.
unsafe extern "C" fn get_expr_name(xp: *mut c_void, idx: i32) -> *mut u8 {
    // SAFETY: Same contract as the C `get_expr_name`; the L4 shim forwards both arguments.
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_x_get_expr_name(xp, idx) }
}
/// The generic-completion table slot needs a C-ABI function; the getter lives in L4 `reovim-expr`.
unsafe extern "C" fn get_function_name(xp: *mut c_void, idx: i32) -> *mut u8 {
    // SAFETY: Same contract as the C `get_function_name`; the L4 shim forwards both arguments.
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_x_get_function_name(xp, idx) }
}
/// `get_user_var_name` takes `*const c_void`; the table slot spells `*mut c_void`. Both are
/// the same C ABI, so the address is unchanged.
const get_user_var_name: OptionGetter = unsafe {
    core::mem::transmute::<unsafe extern "C-unwind" fn(*const c_void, i32) -> *mut u8, OptionGetter>(
        crate::upcalls_l4_eval::reovim_upcall_l4e_x_get_user_var_name,
    )
};

use crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_get_command_name as get_command_name;

/// `get_arglist_name`, the `:arglist` completion source in reovim-command.
unsafe extern "C" fn get_arglist_name(xp: *mut c_void, idx: i32) -> *mut u8 {
    // SAFETY: completion callback contract; forwards unchanged.
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_get_arglist_name(xp, idx) }
}
use crate::environment::users::entry_get_users as get_users;

#[repr(C)]
struct PumWant {
    active: bool,
    item: i32,
    insert: bool,
    finish: bool,
}

fn option_host() -> *const OptionHost {
    (&raw const crate::options::retired::REOVIM_OPTION_HOST).cast()
}
fn boundary_host() -> *const BoundaryHost {
    &raw const reovim_command_boundary_host
}

// File-scope state of the retired file.

/// `static bool cmd_showtail;`, `static bool may_expand_pattern = false;`
static mut cmd_showtail: bool = false;
static mut may_expand_pattern: bool = false;
/// `static pos_T pre_incsearch_pos;`
static mut pre_incsearch_pos: Position = Position {
    line: 0,
    col: 0,
    extra: 0,
};
/// `static pumitem_T *compl_match_array = NULL;`, `static int compl_match_arraysize;`,
/// `static int compl_startcol;`, `static int compl_selected;`
static mut compl_match_array: *mut PopupItem = ptr::null_mut();
static mut compl_match_arraysize: i32 = 0;
static mut compl_startcol: i32 = 0;
static mut compl_selected: i32 = 0;
/// `static char *cmdline_orig = NULL;`
static mut cmdline_orig: *mut u8 = ptr::null_mut();
/// `static enum { EXP_FILETYPECMD_ALL, ... } filetype_expand_what;` and
/// `static enum { EXP_BREAKPT_ADD, ... } breakpt_expand_what;`
static mut filetype_expand_what: i32 = 0;
static mut breakpt_expand_what: i32 = 0;

#[repr(transparent)]
struct Runtime(CompletionRuntime);
// SAFETY: the table is never written; it only holds addresses of the state above.
unsafe impl Sync for Runtime {}
static RUNTIME: Runtime = Runtime(CompletionRuntime {
    matches: &raw mut compl_match_array,
    size: &raw mut compl_match_arraysize,
    selected: &raw mut compl_selected,
    column: &raw mut compl_startcol,
    show_tail: &raw mut cmd_showtail,
    may_expand: &raw mut may_expand_pattern,
    want_active: (&raw const globals_retired::pum_want)
        .wrapping_byte_add(core::mem::offset_of!(PumWant, active))
        .cast(),
    want_item: (&raw const globals_retired::pum_want)
        .wrapping_byte_add(core::mem::offset_of!(PumWant, item))
        .cast(),
    search_first: (&raw mut globals_retired::search_first_line).cast(),
});

// `static` getters of the retired file, which forwarded to the Rust ports with the host
// table of the C wrapper.
unsafe extern "C" fn get_filetypecmd_arg(xp: *mut c_void, idx: i32) -> *mut u8 {
    unsafe { reovim_get_filetypecmd_arg(xp, idx, option_host()) }
}
unsafe extern "C" fn get_breakadd_arg(xp: *mut c_void, idx: i32) -> *mut u8 {
    unsafe { reovim_get_breakadd_arg(xp, idx, option_host()) }
}
unsafe extern "C" fn get_scriptnames_arg(xp: *mut c_void, idx: i32) -> *mut u8 {
    unsafe { reovim_get_scriptnames_arg(xp, idx, option_host()) }
}
unsafe extern "C" fn get_retab_arg(xp: *mut c_void, idx: i32) -> *mut u8 {
    unsafe { reovim_get_retab_arg(xp, idx, boundary_host()) }
}
unsafe extern "C" fn get_messages_arg(xp: *mut c_void, idx: i32) -> *mut u8 {
    unsafe { reovim_get_messages_arg(xp, idx, boundary_host()) }
}
unsafe extern "C" fn get_mapclear_arg(xp: *mut c_void, idx: i32) -> *mut u8 {
    unsafe { reovim_get_mapclear_arg(xp, idx, boundary_host()) }
}
unsafe extern "C" fn get_healthcheck_names(xp: *mut c_void, idx: i32) -> *mut u8 {
    unsafe { reovim_get_healthcheck_names(xp, idx, option_host()) }
}
unsafe extern "C" fn get_lsp_arg(xp: *mut c_void, idx: i32) -> *mut u8 {
    unsafe { reovim_get_lsp_arg(xp, idx, option_host()) }
}

/// `EXPAND_*` (cmdexpand_defs.h) of the generic-completion table.
const EXPAND_COMMANDS: i32 = 1;
const EXPAND_EVENTS: i32 = 10;
const EXPAND_MENUS: i32 = 11;
const EXPAND_SYNTAX: i32 = 12;
const EXPAND_HIGHLIGHT: i32 = 13;
const EXPAND_AUGROUP: i32 = 14;
const EXPAND_USER_VARS: i32 = 15;
const EXPAND_FUNCTIONS: i32 = 18;
const EXPAND_USER_FUNC: i32 = 19;
const EXPAND_EXPRESSION: i32 = 20;
const EXPAND_MENUNAMES: i32 = 21;
const EXPAND_USER_COMMANDS: i32 = 22;
const EXPAND_USER_CMD_FLAGS: i32 = 23;
const EXPAND_USER_NARGS: i32 = 24;
const EXPAND_USER_COMPLETE: i32 = 25;
const EXPAND_ENV_VARS: i32 = 26;
const EXPAND_LANGUAGE: i32 = 27;
const EXPAND_SIGN: i32 = 34;
const EXPAND_PROFILE: i32 = 35;
const EXPAND_LOCALES: i32 = 39;
const EXPAND_HISTORY: i32 = 40;
const EXPAND_USER: i32 = 41;
const EXPAND_SYNTIME: i32 = 42;
const EXPAND_USER_ADDR_TYPE: i32 = 43;
const EXPAND_MESSAGES: i32 = 45;
const EXPAND_MAPCLEAR: i32 = 46;
const EXPAND_ARGLIST: i32 = 47;
const EXPAND_BREAKPOINT: i32 = 49;
const EXPAND_SCRIPTNAMES: i32 = 50;
const EXPAND_FILETYPECMD: i32 = 59;
const EXPAND_RETAB: i32 = 61;
const EXPAND_CHECKHEALTH: i32 = 62;
const EXPAND_LSP: i32 = 64;

const fn generic(
    context: i32,
    callback: OptionGetter,
    ignore_case: bool,
    escaped: bool,
) -> GenericCompletion {
    GenericCompletion {
        context,
        callback,
        ignore_case: ignore_case as i32,
        escaped: escaped as i32,
    }
}

/// The `entries` table of `reovim_completion_generics`, in its order.
static GENERICS: [GenericCompletion; 33] = [
    generic(
        EXPAND_COMMANDS,
        // SAFETY: same address and arguments; only the unwind ABI differs.
        unsafe {
            core::mem::transmute::<
                unsafe extern "C-unwind" fn(*mut c_void, i32) -> *mut u8,
                OptionGetter,
            >(get_command_name)
        },
        false,
        true,
    ),
    generic(EXPAND_FILETYPECMD, get_filetypecmd_arg, true, true),
    generic(EXPAND_MAPCLEAR, get_mapclear_arg, true, true),
    generic(EXPAND_MESSAGES, get_messages_arg, true, true),
    generic(EXPAND_HISTORY, get_history_arg, true, true),
    generic(EXPAND_USER_COMMANDS, get_user_commands, false, true),
    generic(EXPAND_USER_ADDR_TYPE, get_user_cmd_addr_type, false, true),
    generic(EXPAND_USER_CMD_FLAGS, get_user_cmd_flags, false, true),
    generic(EXPAND_USER_NARGS, get_user_cmd_nargs, false, true),
    generic(EXPAND_USER_COMPLETE, get_user_cmd_complete, false, true),
    generic(EXPAND_USER_VARS, get_user_var_name, false, true),
    generic(EXPAND_FUNCTIONS, get_function_name, false, true),
    generic(EXPAND_USER_FUNC, get_user_func_name, false, true),
    generic(EXPAND_EXPRESSION, get_expr_name, false, true),
    generic(EXPAND_MENUS, get_menu_name, false, true),
    generic(EXPAND_MENUNAMES, get_menu_names, false, true),
    generic(EXPAND_SYNTAX, get_syntax_name, true, true),
    generic(EXPAND_SYNTIME, get_syntime_arg, true, true),
    generic(EXPAND_HIGHLIGHT, get_highlight_name, true, false),
    generic(EXPAND_EVENTS, expand_get_event_name, true, false),
    generic(EXPAND_AUGROUP, expand_get_augroup_name, true, false),
    generic(EXPAND_SIGN, get_sign_name, true, true),
    generic(EXPAND_PROFILE, get_profile_name, true, true),
    generic(EXPAND_LANGUAGE, get_lang_arg, true, false),
    generic(EXPAND_LOCALES, get_locales, true, false),
    generic(EXPAND_ENV_VARS, get_env_name, true, true),
    generic(EXPAND_USER, get_users, true, false),
    generic(EXPAND_ARGLIST, get_arglist_name, true, false),
    generic(EXPAND_BREAKPOINT, get_breakadd_arg, true, true),
    generic(EXPAND_SCRIPTNAMES, get_scriptnames_arg, true, false),
    generic(EXPAND_RETAB, get_retab_arg, true, true),
    generic(EXPAND_CHECKHEALTH, get_healthcheck_names, true, false),
    generic(EXPAND_LSP, get_lsp_arg, true, false),
];

// Accessors `reovim_option_host` names.

pub unsafe extern "C" fn reovim_completion_selector(selector: i32) -> *mut i32 {
    if selector == 0 {
        &raw mut filetype_expand_what
    } else {
        &raw mut breakpt_expand_what
    }
}
pub unsafe extern "C" fn reovim_completion_runtime() -> *const CompletionRuntime {
    &raw const RUNTIME.0
}
/// # Safety
/// `count` must be writable.
pub unsafe extern "C" fn reovim_completion_generics(count: *mut usize) -> *const GenericCompletion {
    unsafe { *count = GENERICS.len() };
    GENERICS.as_ptr()
}
pub unsafe extern "C" fn reovim_completion_search_origin() -> *const Position {
    &raw const pre_incsearch_pos
}
pub unsafe extern "C" fn reovim_completion_original_line() -> *mut u8 {
    unsafe { cmdline_orig }
}
pub unsafe extern "C" fn reovim_completion_original_slot() -> *mut *mut u8 {
    &raw mut cmdline_orig
}

// C entry points of the retired file.

/// # Safety
/// The arguments of every entry point below obey the C contract of the function of the
/// same name in cmdexpand.c.
pub unsafe extern "C" fn cmdline_fuzzy_complete(fuzzystr: *const u8) -> bool {
    unsafe { reovim_cmdline_fuzzy_complete(fuzzystr, option_host()) }
}
/// # Safety
/// See `cmdline_fuzzy_complete`.
pub unsafe extern "C" fn nextwild(xp: *mut c_void, kind: i32, options: i32, escape: bool) -> i32 {
    unsafe { reovim_nextwild(xp, kind, options, escape, option_host()) }
}
/// # Safety
/// See `cmdline_fuzzy_complete`.
pub unsafe extern "C" fn cmdline_pum_display(changed_array: bool) {
    unsafe { reovim_cmdline_pum_display(changed_array, option_host()) }
}
/// # Safety
/// See `cmdline_fuzzy_complete`.
pub unsafe extern "C" fn cmdline_pum_active() -> bool {
    unsafe { reovim_cmdline_pum_active(option_host()) }
}
/// # Safety
/// See `cmdline_fuzzy_complete`.
pub unsafe extern "C" fn cmdline_pum_remove(defer_redraw: bool) {
    unsafe { reovim_cmdline_pum_remove(defer_redraw, option_host()) }
}
/// # Safety
/// See `cmdline_fuzzy_complete`.
pub unsafe extern "C" fn cmdline_pum_cleanup(cclp: *mut c_void) {
    unsafe { reovim_cmdline_pum_cleanup(cclp, boundary_host()) }
}
/// # Safety
/// See `cmdline_fuzzy_complete`.
pub unsafe extern "C" fn cmdline_compl_pattern() -> *mut u8 {
    unsafe { reovim_cmdline_compl_pattern(boundary_host()) }
}
/// # Safety
/// See `cmdline_fuzzy_complete`.
pub unsafe extern "C" fn cmdline_compl_is_fuzzy() -> bool {
    unsafe { reovim_cmdline_compl_is_fuzzy(boundary_host()) }
}
/// # Safety
/// See `cmdline_fuzzy_complete`.
#[unsafe(export_name = "ExpandOne")]
pub unsafe extern "C" fn ExpandOne(
    xp: *mut c_void,
    str: *mut u8,
    orig: *mut u8,
    options: i32,
    mode: i32,
) -> *mut u8 {
    unsafe { reovim_ExpandOne(xp, str, orig, options, mode, option_host()) }
}
/// # Safety
/// See `cmdline_fuzzy_complete`.
pub unsafe extern "C" fn ExpandInit(xp: *mut c_void) {
    unsafe { reovim_ExpandInit(xp, boundary_host()) }
}
/// # Safety
/// See `cmdline_fuzzy_complete`.
pub unsafe extern "C" fn ExpandCleanup(xp: *mut c_void) {
    unsafe { reovim_ExpandCleanup(xp, option_host()) }
}
/// # Safety
/// See `cmdline_fuzzy_complete`.
pub unsafe extern "C" fn clear_cmdline_orig() {
    unsafe { reovim_clear_cmdline_orig(boundary_host()) }
}
/// # Safety
/// See `cmdline_fuzzy_complete`.
pub unsafe extern "C" fn showmatches(
    xp: *mut c_void,
    display_wildmenu: bool,
    display_list: bool,
    noselect: bool,
) -> i32 {
    unsafe { reovim_showmatches(xp, display_wildmenu, display_list, noselect, option_host()) }
}
/// # Safety
/// See `cmdline_fuzzy_complete`.
pub unsafe extern "C" fn addstar(fname: *mut u8, len: usize, context: i32) -> *mut u8 {
    unsafe { reovim_addstar(fname, len, context, option_host()) }
}
/// # Safety
/// See `cmdline_fuzzy_complete`.
pub unsafe extern "C" fn set_expand_context(xp: *mut c_void) {
    unsafe { reovim_set_expand_context(xp, option_host()) }
}
/// # Safety
/// See `cmdline_fuzzy_complete`.
pub unsafe extern "C" fn set_cmd_context(
    xp: *mut c_void,
    str: *mut u8,
    len: i32,
    col: i32,
    use_ccline: i32,
) {
    unsafe { reovim_set_cmd_context(xp, str, len, col, use_ccline, option_host()) }
}
/// # Safety
/// See `cmdline_fuzzy_complete`.
pub unsafe extern "C" fn expand_cmdline(
    xp: *mut c_void,
    str: *const u8,
    col: i32,
    matchcount: *mut i32,
    matches: *mut *mut *mut u8,
) -> i32 {
    unsafe { reovim_expand_cmdline(xp, str, col, matchcount, matches, option_host()) }
}
/// # Safety
/// See `cmdline_fuzzy_complete`.
pub unsafe extern "C" fn ExpandGeneric(
    pat: *const u8,
    xp: *mut c_void,
    regmatch: *mut Match,
    matches: *mut *mut *mut u8,
    num_matches: *mut i32,
    func: OptionGetter,
    escaped: bool,
) {
    unsafe {
        reovim_ExpandGeneric(
            pat,
            xp,
            regmatch,
            matches,
            num_matches,
            func,
            escaped,
            option_host(),
        )
    }
}
/// # Safety
/// See `cmdline_fuzzy_complete`.
#[unsafe(export_name = "globpath")]
pub unsafe extern "C" fn globpath(
    path: *mut u8,
    file: *mut u8,
    ga: *mut GArray,
    expand_options: i32,
    dirs: bool,
) {
    unsafe { reovim_globpath(path, file, ga, expand_options, dirs, option_host()) }
}
/// # Safety
/// See `cmdline_fuzzy_complete`.
pub unsafe extern "C" fn wildmenu_translate_key(
    cclp: *mut c_void,
    key: i32,
    xp: *mut c_void,
    did_wild_list: bool,
) -> i32 {
    unsafe { reovim_wildmenu_translate_key(cclp, key, xp, did_wild_list, option_host()) }
}
/// # Safety
/// See `cmdline_fuzzy_complete`.
pub unsafe extern "C" fn wildmenu_process_key(cclp: *mut c_void, key: i32, xp: *mut c_void) -> i32 {
    unsafe { reovim_wildmenu_process_key(cclp, key, xp, option_host()) }
}
/// # Safety
/// See `cmdline_fuzzy_complete`.
pub unsafe extern "C" fn wildmenu_cleanup(cclp: *mut c_void) {
    unsafe { reovim_wildmenu_cleanup(cclp, option_host()) }
}
/// # Safety
/// See `cmdline_fuzzy_complete`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_getcompletion(argvars: *mut Value, rettv: *mut Value, fptr: Data) {
    unsafe { reovim_f_getcompletion(argvars, rettv, fptr.null.cast_mut(), option_host()) }
}
/// # Safety
/// See `cmdline_fuzzy_complete`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_getcompletiontype(argvars: *mut Value, rettv: *mut Value, fptr: Data) {
    unsafe { reovim_f_getcompletiontype(argvars, rettv, fptr.null.cast_mut(), option_host()) }
}
/// # Safety
/// See `cmdline_fuzzy_complete`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_cmdcomplete_info(argvars: *mut Value, rettv: *mut Value, fptr: Data) {
    unsafe { reovim_f_cmdcomplete_info(argvars, rettv, fptr.null.cast_mut(), option_host()) }
}

/// Retired `tests/completion_prefix_bench.c`: the production `:filetype` and `:breakadd`
/// contexts against the bounded prefix model, and the `:argdelete` LAST_ARGUMENT rule.
/// (Calling `reovim_set_context_by_cmdname` itself would link every completion arm, which a
/// unit-test binary without the vendored C libraries cannot.)
#[cfg(test)]
mod context_tests {
    use crate::completion::{
        reovim_set_context_in_breakadd_cmd, reovim_set_context_in_filetype_cmd,
    };

    /// `expand_T` prefix: `xp_pattern` at 0, `xp_context` at 8.
    #[repr(C)]
    struct Expand {
        pattern: *const u8,
        context: i32,
    }
    // EXPAND_FILETYPECMD, EXPAND_BREAKPOINT, EXPAND_NOTHING, EXPAND_FILES, EXPAND_USER_FUNC,
    // EXPAND_EXPRESSION, and EXPAND_ARGLIST.
    const FILETYPE: i32 = 59;
    const BREAKPOINT: i32 = 49;
    const NOTHING: i32 = 0;
    const FILES: i32 = 2;
    const USER_FUNC: i32 = 19;
    const EXPRESSION: i32 = 20;
    const ARGLIST: i32 = 47;
    const CMD_ARGDELETE: usize = 9;
    const CMD_BREAKADD: i32 = 35;

    fn white(s: &[u8], mut i: usize) -> usize {
        while matches!(s[i], b' ' | b'\t') {
            i += 1;
        }
        i
    }

    /// Returns (context, pattern offset, selector) the native body produces.
    fn expected(s: &[u8], mode: usize) -> (i32, usize, i32) {
        let mut x = (if mode == 0 { FILETYPE } else { BREAKPOINT }, 0, 0);
        let mut p = white(s, 0);
        if s[p] == 0 {
            return x;
        }
        let at = |p: usize, word: &[u8]| s[p..].starts_with(word);
        if mode == 0 {
            let mut value = 0;
            loop {
                if at(p, b"plugin") {
                    value |= 1;
                    p = white(s, p + 6);
                } else if at(p, b"indent") {
                    value |= 2;
                    p = white(s, p + 6);
                } else {
                    break;
                }
            }
            x.2 = match value {
                3 => 3,
                1 => 2,
                2 => 1,
                _ => 0,
            };
            x.1 = p;
        } else if at(p, b"file ") || at(p, b"func ") {
            let sub = p;
            p = white(s, p + 4);
            if s[p].is_ascii_digit() {
                while s[p].is_ascii_digit() {
                    p += 1;
                }
                if s[p] != b' ' {
                    x.0 = NOTHING;
                    return x;
                }
                p = white(s, p);
            }
            x.0 = if at(sub, b"file") { FILES } else { USER_FUNC };
            x.1 = p;
        } else if at(p, b"expr ") {
            x.0 = EXPRESSION;
            x.1 = white(s, p + 5);
        }
        x
    }

    #[test]
    fn production_contexts_match_model() {
        let seeds: [&[u8]; 15] = [
            b"",
            b"p",
            b"pl",
            b"plug",
            b"plugi",
            b"plugin",
            b"plugin indent ",
            b"indent plugin ",
            b"file ",
            b"file 12 ",
            b"file 12x",
            b"func ",
            b"expr ",
            "한글🙂é".as_bytes(),
            b"unknown",
        ];
        let host = crate::options::inert_option_host();
        let host = &raw const host;
        let mut checks = 0;
        for mode in 0..2 {
            for (seed_index, seed) in seeds.iter().enumerate() {
                for tail in [0usize, 16, 256, 4096, 65536] {
                    let mut input = seed.to_vec();
                    input.resize(seed.len() + tail, b'x');
                    input.push(0);
                    let (context, offset, selector) = expected(&input, mode);
                    let mut state = Expand {
                        pattern: core::ptr::null(),
                        context: -1,
                    };
                    let xp = (&raw mut state).cast();
                    let argument = input.as_ptr();
                    let ret = unsafe {
                        if mode == 0 {
                            reovim_set_context_in_filetype_cmd(xp, argument, host)
                        } else {
                            reovim_set_context_in_breakadd_cmd(xp, argument, CMD_BREAKADD, host)
                        }
                    };
                    assert!(ret.is_null());
                    assert_eq!(
                        state.context, context,
                        "mode {mode} seed {seed_index} tail {tail}"
                    );
                    assert_eq!(state.pattern, argument.wrapping_add(offset));
                    let actual = unsafe { *super::reovim_completion_selector(mode as i32) };
                    assert_eq!(actual, selector);
                    checks += 1;
                }
            }
        }
        assert_eq!(checks, 150);
    }

    #[test]
    fn argdelete_completes_last_argument() {
        // CMD_argdelete dispatches LAST_ARGUMENT (21) into EXPAND_ARGLIST; user commands stay
        // CMD_USER / CMD_USER_BUF.
        let rule = crate::options::retired::COMPLETION_CONTEXT_RULES[CMD_ARGDELETE];
        assert_eq!((rule.action, rule.context), (21, ARGLIST));
        assert_eq!(
            crate::options::retired::COMPLETION_CONTEXT_USER_COMMANDS,
            [-1, -2]
        );
    }
}
