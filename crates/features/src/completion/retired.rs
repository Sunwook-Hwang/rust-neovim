//! Retired `cmdexpand.c` (REOVIM_RUST_CORE): its C entry points, its file-scope state
//! (the cmdline popup-menu state, `cmd_showtail`, `may_expand_pattern`,
//! `pre_incsearch_pos`, `cmdline_orig` and the two `:filetype` / `:breakadd` selectors),
//! the `static` completion getters the generic-completion table names, and the six
//! `reovim_completion_*` accessors `reovim_option_host` (optionstr.c) still names.
//! Every entry point calls the Rust implementation with the host table the C wrapper
//! passed. `tests/cmdline_retired_cmdexpand_verify.py` checks the table and the state
//! against the original C definitions.
#![allow(non_upper_case_globals, non_snake_case, dead_code)]
pub use super::boundary::reovim_ExpandInit as ExpandInit;
use super::boundary::{
    reovim_get_mapclear_arg as get_mapclear_arg, reovim_get_messages_arg as get_messages_arg,
    reovim_get_retab_arg as get_retab_arg,
};
use super::user_context::usercmd_retired::{
    get_user_cmd_addr_type, get_user_cmd_complete, get_user_cmd_flags, get_user_cmd_nargs,
    get_user_commands,
};
use super::{
    CompletionRuntime, GenericCompletion, PopupItem, reovim_f_cmdcomplete_info,
    reovim_f_getcompletion, reovim_f_getcompletiontype,
    reovim_get_breakadd_arg as get_breakadd_arg, reovim_get_filetypecmd_arg as get_filetypecmd_arg,
    reovim_get_healthcheck_names as get_healthcheck_names, reovim_get_lsp_arg as get_lsp_arg,
    reovim_get_scriptnames_arg as get_scriptnames_arg,
};
pub use super::{
    reovim_ExpandCleanup as ExpandCleanup, reovim_ExpandGeneric as ExpandGeneric,
    reovim_ExpandOne as ExpandOne, reovim_globpath as globpath,
};
use crate::environment::get_env_name;
use crate::environment::locale::{get_lang_arg, get_locales};
use core::cell::Cell;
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
use crate::options::OptionGetter;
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

// Editor-thread completion state (replaces C file-scope statics from `cmdexpand.c`).
struct CompletionState {
    cmd_showtail: Cell<bool>,
    may_expand_pattern: Cell<bool>,
    pre_incsearch_pos: Cell<Position>,
    compl_match_array: Cell<*mut PopupItem>,
    compl_match_arraysize: Cell<i32>,
    compl_startcol: Cell<i32>,
    compl_selected: Cell<i32>,
    cmdline_orig: Cell<*mut u8>,
    filetype_expand_what: Cell<i32>,
    breakpt_expand_what: Cell<i32>,
}

thread_local! {
    static COMPLETION_STATE: CompletionState = const {
        CompletionState {
            cmd_showtail: Cell::new(false),
            may_expand_pattern: Cell::new(false),
            pre_incsearch_pos: Cell::new(Position {
                line: 0,
                col: 0,
                extra: 0,
            }),
            compl_match_array: Cell::new(ptr::null_mut()),
            compl_match_arraysize: Cell::new(0),
            compl_startcol: Cell::new(0),
            compl_selected: Cell::new(0),
            cmdline_orig: Cell::new(ptr::null_mut()),
            filetype_expand_what: Cell::new(0),
            breakpt_expand_what: Cell::new(0),
        }
    };
}

// `static` getters of the retired file are imported directly above.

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

// Safe Rust accessors for editor-thread completion state.

pub fn completion_selector(selector: i32) -> i32 {
    COMPLETION_STATE.with(|s| {
        if selector == 0 {
            s.filetype_expand_what.get()
        } else {
            s.breakpt_expand_what.get()
        }
    })
}

pub fn set_completion_selector(selector: i32, value: i32) {
    COMPLETION_STATE.with(|s| {
        if selector == 0 {
            s.filetype_expand_what.set(value);
        } else {
            s.breakpt_expand_what.set(value);
        }
    });
}

pub fn reovim_completion_runtime() -> CompletionRuntime {
    COMPLETION_STATE.with(|s| CompletionRuntime {
        matches: s.compl_match_array.as_ptr(),
        size: s.compl_match_arraysize.as_ptr(),
        selected: s.compl_selected.as_ptr(),
        column: s.compl_startcol.as_ptr(),
        show_tail: s.cmd_showtail.as_ptr(),
        may_expand: s.may_expand_pattern.as_ptr(),
        want_active: globals_retired::pum_want
            .get()
            .cast_const()
            .wrapping_byte_add(core::mem::offset_of!(PumWant, active))
            .cast(),
        want_item: globals_retired::pum_want
            .get()
            .cast_const()
            .wrapping_byte_add(core::mem::offset_of!(PumWant, item))
            .cast(),
    })
}

pub fn completion_generics() -> &'static [GenericCompletion] {
    &GENERICS
}

pub fn completion_search_origin() -> Position {
    COMPLETION_STATE.with(|s| s.pre_incsearch_pos.get())
}

pub fn set_completion_search_origin(pos: Position) {
    COMPLETION_STATE.with(|s| s.pre_incsearch_pos.set(pos));
}

pub fn reovim_completion_search_origin_mut() -> *mut Position {
    COMPLETION_STATE.with(|s| s.pre_incsearch_pos.as_ptr())
}

pub fn reovim_completion_original_line() -> *mut u8 {
    COMPLETION_STATE.with(|s| s.cmdline_orig.get())
}

pub fn reovim_completion_original_slot() -> *mut *mut u8 {
    COMPLETION_STATE.with(|s| s.cmdline_orig.as_ptr())
}

// Exported C entry points of the retired file.

/// # Safety
/// The arguments obey the C contract of `f_getcompletion` in `cmdexpand.c`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_getcompletion(argvars: *mut Value, rettv: *mut Value, fptr: Data) {
    // SAFETY: Caller passes valid evaluator argument and return value pointers.
    unsafe { reovim_f_getcompletion(argvars, rettv, fptr.null.cast_mut()) }
}
/// # Safety
/// The arguments obey the C contract of `f_getcompletiontype` in `cmdexpand.c`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_getcompletiontype(argvars: *mut Value, rettv: *mut Value, fptr: Data) {
    // SAFETY: Caller passes valid evaluator argument and return value pointers.
    unsafe { reovim_f_getcompletiontype(argvars, rettv, fptr.null.cast_mut()) }
}
/// # Safety
/// The arguments obey the C contract of `f_cmdcomplete_info` in `cmdexpand.c`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn f_cmdcomplete_info(argvars: *mut Value, rettv: *mut Value, fptr: Data) {
    // SAFETY: Caller passes valid evaluator argument and return value pointers.
    unsafe { reovim_f_cmdcomplete_info(argvars, rettv, fptr.null.cast_mut()) }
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
                            reovim_set_context_in_filetype_cmd(xp, argument)
                        } else {
                            reovim_set_context_in_breakadd_cmd(xp, argument, CMD_BREAKADD)
                        }
                    };
                    assert!(ret.is_null());
                    assert_eq!(
                        state.context, context,
                        "mode {mode} seed {seed_index} tail {tail}"
                    );
                    assert_eq!(state.pattern, argument.wrapping_add(offset));
                    let actual = super::completion_selector(mode as i32);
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

    #[test]
    fn thread_local_completion_state_and_safe_tables_work() {
        let saved_ft = super::completion_selector(0);
        let saved_bp = super::completion_selector(1);
        super::set_completion_selector(0, 7);
        super::set_completion_selector(1, 3);
        assert_eq!(super::completion_selector(0), 7);
        assert_eq!(super::completion_selector(1), 3);
        super::set_completion_selector(0, saved_ft);
        super::set_completion_selector(1, saved_bp);

        let saved_pos = super::completion_search_origin();
        let probe = super::Position {
            line: 42,
            col: 5,
            extra: 1,
        };
        super::set_completion_search_origin(probe);
        let got = super::completion_search_origin();
        assert_eq!((got.line, got.col, got.extra), (42, 5, 1));
        super::set_completion_search_origin(saved_pos);

        assert!(crate::completion::user::reovim_get_command_complete(-1).is_null());
        assert!(crate::completion::user::reovim_get_command_complete(999).is_null());
        assert!(crate::completion::user::reovim_get_user_cmd_complete(999).is_null());
        assert!(crate::completion::registry::reovim_get_user_cmd_addr_type(-1).is_null());
        assert!(crate::completion::registry::reovim_get_user_cmd_addr_type(999).is_null());
    }
}
