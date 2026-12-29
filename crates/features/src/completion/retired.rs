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
    reovim_get_mapclear_arg as get_mapclear_arg, reovim_get_messages_arg as get_messages_arg,
    reovim_get_retab_arg as get_retab_arg,
};
use super::user_context::usercmd_retired::{
    get_user_cmd_addr_type, get_user_cmd_complete, get_user_cmd_flags, get_user_cmd_nargs,
    get_user_commands,
};
use super::{
    GenericCompletion, reovim_get_breakadd_arg as get_breakadd_arg,
    reovim_get_filetypecmd_arg as get_filetypecmd_arg,
    reovim_get_healthcheck_names as get_healthcheck_names, reovim_get_lsp_arg as get_lsp_arg,
    reovim_get_scriptnames_arg as get_scriptnames_arg,
};
pub(crate) use super::{expand_generic, globpath};
use crate::environment::get_env_name;
use crate::environment::locale::{get_lang_arg, get_locales};
use crate::startup::globals_retired;
use crate::value::abi_types::EvalFuncData as Data;
use crate::value::{Value, mbyte::Position};
use core::cell::{Cell, RefCell};
use core::{ffi::c_void, ptr};
use std::ffi::CString;

use crate::profile_retired::profile_name;

use crate::environment::users::entry_get_users as get_users;

// Editor-thread completion state (replaces C file-scope statics from `cmdexpand.c`).
struct CompletionState {
    outer_completions: Cell<&'static [GenericCompletion]>,
    cmd_showtail: Cell<bool>,
    may_expand_pattern: Cell<bool>,
    pre_incsearch_pos: Cell<Position>,
    compl_startcol: Cell<i32>,
    compl_selected: Cell<i32>,
    cmdline_orig: RefCell<Option<CString>>,
    filetype_expand_what: Cell<i32>,
    breakpt_expand_what: Cell<i32>,
}

thread_local! {
    static COMPLETION_STATE: CompletionState = const {
        CompletionState {
            outer_completions: Cell::new(&[]),
            cmd_showtail: Cell::new(false),
            may_expand_pattern: Cell::new(false),
            pre_incsearch_pos: Cell::new(Position {
                line: 0,
                col: 0,
                extra: 0,
            }),
            compl_startcol: Cell::new(0),
            compl_selected: Cell::new(0),
            cmdline_orig: RefCell::new(None),
            filetype_expand_what: Cell::new(0),
            breakpt_expand_what: Cell::new(0),
        }
    };
}

// `static` getters of the retired file are imported directly above.

/// `EXPAND_*` (cmdexpand_defs.h) of the generic-completion table.
const EXPAND_USER_FUNC: i32 = 19;
const EXPAND_EXPRESSION: i32 = 20;
const EXPAND_USER_COMMANDS: i32 = 22;
const EXPAND_USER_CMD_FLAGS: i32 = 23;
const EXPAND_USER_NARGS: i32 = 24;
const EXPAND_USER_COMPLETE: i32 = 25;
const EXPAND_ENV_VARS: i32 = 26;
const EXPAND_LANGUAGE: i32 = 27;
const EXPAND_PROFILE: i32 = 35;
const EXPAND_LOCALES: i32 = 39;
const EXPAND_USER: i32 = 41;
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

/// The `entries` of generic completion whose names this crate and the ones below it own.
static GENERICS: [GenericCompletion; 18] = [
    GenericCompletion::new(EXPAND_FILETYPECMD, get_filetypecmd_arg, true, true),
    GenericCompletion::new(EXPAND_MAPCLEAR, get_mapclear_arg, true, true),
    GenericCompletion::new(EXPAND_MESSAGES, get_messages_arg, true, true),
    GenericCompletion::new(EXPAND_USER_COMMANDS, get_user_commands, false, true),
    GenericCompletion::new(EXPAND_USER_ADDR_TYPE, get_user_cmd_addr_type, false, true),
    GenericCompletion::new(EXPAND_USER_CMD_FLAGS, get_user_cmd_flags, false, true),
    GenericCompletion::new(EXPAND_USER_NARGS, get_user_cmd_nargs, false, true),
    GenericCompletion::new(EXPAND_USER_COMPLETE, get_user_cmd_complete, false, true),
    GenericCompletion::new(EXPAND_PROFILE, profile_name, true, true),
    GenericCompletion::new(EXPAND_LANGUAGE, get_lang_arg, true, false),
    GenericCompletion::new(EXPAND_LOCALES, get_locales, true, false),
    GenericCompletion::new(EXPAND_ENV_VARS, get_env_name, true, true),
    GenericCompletion::new(EXPAND_USER, get_users, true, false),
    GenericCompletion::new(EXPAND_BREAKPOINT, get_breakadd_arg, true, true),
    GenericCompletion::new(EXPAND_SCRIPTNAMES, get_scriptnames_arg, true, false),
    GenericCompletion::new(EXPAND_RETAB, get_retab_arg, true, true),
    GenericCompletion::new(EXPAND_CHECKHEALTH, get_healthcheck_names, true, false),
    GenericCompletion::new(EXPAND_LSP, get_lsp_arg, true, false),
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

/// Whether the pattern of a command such as `:s` or `:global` completes to text in the buffer.
pub fn may_expand_pattern() -> bool {
    COMPLETION_STATE.with(|s| s.may_expand_pattern.get())
}

pub(super) fn set_may_expand_pattern(value: bool) {
    COMPLETION_STATE.with(|s| s.may_expand_pattern.set(value));
}

pub(super) fn compl_selected() -> i32 {
    COMPLETION_STATE.with(|s| s.compl_selected.get())
}

pub(super) fn set_compl_selected(value: i32) {
    COMPLETION_STATE.with(|s| s.compl_selected.set(value));
}

pub(super) fn compl_column() -> i32 {
    COMPLETION_STATE.with(|s| s.compl_startcol.get())
}

pub(super) fn set_compl_column(value: i32) {
    COMPLETION_STATE.with(|s| s.compl_startcol.set(value));
}

pub(super) fn show_tail() -> bool {
    COMPLETION_STATE.with(|s| s.cmd_showtail.get())
}

pub(super) fn set_show_tail(value: bool) {
    COMPLETION_STATE.with(|s| s.cmd_showtail.set(value));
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

/// How the names of `context` are listed, if generic completion knows it.
pub(crate) fn generic_completion(context: i32) -> Option<&'static GenericCompletion> {
    let outer = COMPLETION_STATE.with(|s| s.outer_completions.get());
    GENERICS
        .iter()
        .chain(outer)
        .find(|entry| entry.context == context)
}

/// Adds the completions whose names live in crates that are built on this one.
pub fn set_outer_completions(entries: &'static [GenericCompletion]) {
    COMPLETION_STATE.with(|s| s.outer_completions.set(entries));
}

pub fn completion_search_origin() -> Position {
    COMPLETION_STATE.with(|s| s.pre_incsearch_pos.get())
}

pub fn set_completion_search_origin(pos: Position) {
    COMPLETION_STATE.with(|s| s.pre_incsearch_pos.set(pos));
}

/// Lends the command line as it was before a completion changed it.
pub(super) fn with_original_line<R>(change: impl FnOnce(&mut Option<CString>) -> R) -> R {
    COMPLETION_STATE.with(|s| change(&mut s.cmdline_orig.borrow_mut()))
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
    use core::ffi::CStr;
    use reovim_base::expand::Expand;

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
                    let state = Expand::empty();
                    let argument = CStr::from_bytes_with_nul(&input).unwrap();
                    if mode == 0 {
                        reovim_set_context_in_filetype_cmd(&state, argument);
                    } else {
                        reovim_set_context_in_breakadd_cmd(&state, argument, CMD_BREAKADD);
                    }
                    assert_eq!(
                        state.context.get(),
                        context,
                        "mode {mode} seed {seed_index} tail {tail}"
                    );
                    assert_eq!(state.start(), Some(offset));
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

        assert!(crate::completion::user::completion_name(-1).is_none());
        assert!(crate::completion::user::completion_name(999).is_none());
        let mut none = |name: &core::ffi::CStr| panic!("{name:?}");
        assert!(!crate::completion::user::reovim_get_user_cmd_complete(
            999, &mut none
        ));
        assert!(!crate::completion::registry::reovim_get_user_cmd_addr_type(
            -1, &mut none
        ));
        assert!(!crate::completion::registry::reovim_get_user_cmd_addr_type(
            999, &mut none
        ));
    }
}
