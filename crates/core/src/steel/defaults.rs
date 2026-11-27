//! Steel-mode replacement for `nlua_init_defaults()` (`vim._core.defaults`).
//!
//! Implements [`DefaultsHost`] over the authoritative pure-Rust tables in
//! [`crate::runtime_rs::defaults`], registering every Neovim v0.12.5 default
//! user command, keymap, popup menu, augroup/autocmd, and option (`grepprg` /
//! `grepformat`) directly through native editor APIs without invoking LuaJIT
//! or eagerly booting the Steel VM.

use core::cell::RefCell;
use core::ptr;
use std::collections::HashMap;
use std::ffi::CString;

use super::defaults_autocmds::{self, TtyInfo};
use crate::api::autocmd::{AutocmdOptions, create_augroup, create_autocmd};
use crate::api::command::{UserOptions, entry_nvim_create_user_command};
use crate::api::keydict_masks::keymap::{
    BIT_DESC as KM_BIT_DESC, BIT_EXPR as KM_BIT_EXPR, BIT_NOREMAP as KM_BIT_NOREMAP,
    BIT_SILENT as KM_BIT_SILENT,
};
use crate::api::keydict_masks::user_command::{
    BIT_BANG as CMD_BIT_BANG, BIT_COMPLETE as CMD_BIT_COMPLETE, BIT_COUNT as CMD_BIT_COUNT,
    BIT_DESC as CMD_BIT_DESC, BIT_NARGS as CMD_BIT_NARGS,
};
use crate::command::services::do_cmdline_cmd;
use crate::decoration::{ApiData, ApiError, ApiObject, ApiString};
use crate::input::mapping::KeymapOptions;
use crate::runtime_rs::defaults::{
    DefaultsHost, apply_defaults,
    autocmds::{AutocmdAction, AutocmdSpec},
    commands::{CommandComplete, CommandNargs, UserCommandSpec},
    keymaps::{KeymapAction, KeymapSpec, UnimpairedAction},
};
use crate::script::{
    NativeEvent, NativeResult, Object as ScriptObject, ScriptFn, api_object::ApiArena, native,
};

const LUA_INTERNAL_CALL: u64 = u64::MAX - 1;

fn api_str(bytes: &[u8]) -> ApiString {
    ApiString {
        data: bytes.as_ptr().cast_mut(),
        size: bytes.len(),
    }
}

fn nil_object() -> ApiObject {
    ApiObject {
        kind: 0,
        data: ApiData { integer: 0 },
    }
}

/// Loads `rvim/defaults`. `:steel` and `steeleval()` reject `require` inside an expression, so
/// every call into the module first runs this as its own top-level command.
const REQUIRE_DEFAULTS: &str = r#"steel (require "rvim/defaults")"#;

/// Keys that load `rvim/defaults` and evaluate `call` (a `rvim/defaults` Steel expression).
///
/// One `<Cmd>` running both commands: a second `<Cmd>` would start a new command, which
/// drops the count (`3]]`) and ends a pending operator with an empty motion (`d]]`). The module
/// loads on first use; `require` of a loaded module is a cache hit.
pub(super) fn steel_keys(call: &str) -> String {
    format!("<Cmd>execute '{REQUIRE_DEFAULTS}' <Bar> steel {call}<CR>")
}

/// `keys` as a Vimscript string literal, for `<expr>` mappings.
fn expr_keys(keys: &str) -> String {
    format!("'{}'", keys.replace('\'', "''"))
}
/// Loads `rvim/defaults` and evaluates `call` now.
pub(super) fn run_steel(call: &str) {
    run_ex(REQUIRE_DEFAULTS);
    run_ex(&format!("steel {call}"));
}

fn run_ex(cmd: &str) {
    if let Ok(cstr) = CString::new(cmd) {
        // SAFETY: `cstr` is NUL-terminated and executed on the main editor thread.
        unsafe { do_cmdline_cmd(cstr.as_ptr().cast()) };
    }
}

/// Ex replacement text for a default user command. Loads `rvim/defaults` lazily and invokes
/// the exported `v:steel.*` handler with `<q-args>` or `<q-bang>` so arbitrary strings
/// (quotes, pipes, backslashes, UTF-8) pass directly without string interpolation or nested
/// `:steel` evaluation.
fn steel_command_ex(name: &str) -> Option<String> {
    let call = match name {
        "Inspect" => "v:steel.rvim_defaults_inspect(<q-bang>)",
        "InspectTree" => "v:steel.rvim_defaults_inspect_tree(<q-args>)",
        "EditQuery" => "v:steel.rvim_defaults_edit_query(<q-args>)",
        "Open" => "v:steel.rvim_defaults_open(<q-args>)",
        _ => return None,
    };
    Some(format!("execute '{REQUIRE_DEFAULTS}' | call {call}"))
}

fn unimpaired_rhs(action: UnimpairedAction) -> String {
    match action {
        UnimpairedAction::Count1 { cmd } => format!(
            "<Cmd>try<Bar>execute v:count1 . '{cmd}'<Bar>catch<Bar>echohl ErrorMsg<Bar>echomsg v:exception<Bar>echohl None<Bar>endtry<CR>"
        ),
        UnimpairedAction::OptionalCount { cmd } => format!(
            "<Cmd>try<Bar>execute (v:count ? v:count : '') . '{cmd}'<Bar>catch<Bar>echohl ErrorMsg<Bar>echomsg v:exception<Bar>echohl None<Bar>endtry<CR>"
        ),
        UnimpairedAction::RangeCount1 { cmd } => format!(
            "<Cmd>try<Bar>execute v:count1 . '{cmd}'<Bar>catch<Bar>echohl ErrorMsg<Bar>echomsg v:exception<Bar>echohl None<Bar>endtry<CR>"
        ),
        UnimpairedAction::OptionalRangeCount { cmd } => format!(
            "<Cmd>try<Bar>execute (v:count ? v:count : '') . '{cmd}'<Bar>catch<Bar>echohl ErrorMsg<Bar>echomsg v:exception<Bar>echohl None<Bar>endtry<CR>"
        ),
        UnimpairedAction::CountOrCmd {
            count_cmd,
            zero_cmd,
        } => format!(
            "<Cmd>try<Bar>execute (v:count ? (v:count . '{count_cmd}') : '{zero_cmd}')<Bar>catch<Bar>echohl ErrorMsg<Bar>echomsg v:exception<Bar>echohl None<Bar>endtry<CR>"
        ),
        UnimpairedAction::RangeOrCmd {
            count_cmd,
            zero_cmd,
        } => format!(
            "<Cmd>try<Bar>execute (v:count ? (v:count . '{count_cmd}') : '{zero_cmd}')<Bar>catch<Bar>echohl ErrorMsg<Bar>echomsg v:exception<Bar>echohl None<Bar>endtry<CR>"
        ),
        UnimpairedAction::OperatorFunc { func } => {
            if func.contains("below") {
                r#"'<Cmd>call append(line("."), repeat([""], v:count1))<CR>'"#.to_string()
            } else {
                r#"'<Cmd>call append(line(".") - 1, repeat([""], v:count1))<CR>'"#.to_string()
            }
        }
    }
}

/// How a delegate keymap reaches `rvim/defaults`.
enum SteelRhs {
    /// `<Cmd>` keys running the expression.
    Keys(&'static str),
    /// An `<expr>` mapping whose keys are the expression's string result (plain text only).
    Expr(&'static str),
}

/// The `rvim/defaults` call replacing each `defaults.lua` delegate target. `None` for an
/// unknown target; a unit test keeps this total over `DELEGATE_KEYMAPS`.
fn delegate_target(lua_target: &str) -> Option<SteelRhs> {
    use SteelRhs::{Expr, Keys};
    Some(match lua_target {
        "vim.ui.open" => Keys("(defaults/gx)"),
        "vim._comment.operator" => Expr("(defaults/comment-operator)"),
        "vim._comment.operator_line" => Expr("(defaults/comment-operator-line)"),
        "vim._comment.textobject" => Keys("(defaults/comment-textobject)"),
        "vim.lsp.buf.rename" => Keys("(defaults/lsp-rename)"),
        "vim.lsp.buf.code_action" => Keys("(defaults/lsp-code-action)"),
        "vim.lsp.codelens.run" => Keys("(defaults/lsp-codelens-run)"),
        "vim.lsp.buf.references" => Keys("(defaults/lsp-references)"),
        "vim.lsp.buf.implementation" => Keys("(defaults/lsp-implementation)"),
        "vim.lsp.buf.type_definition" => Keys("(defaults/lsp-type-definition)"),
        "vim.lsp.buf.document_symbol" => Keys("(defaults/lsp-document-symbol)"),
        "vim.lsp.buf.signature_help" => Keys("(defaults/lsp-signature-help)"),
        "vim.snippet.jump(1)" => Keys("(defaults/snippet-tab 1)"),
        "vim.snippet.jump(-1)" => Keys("(defaults/snippet-tab -1)"),
        "vim.diagnostic.jump(+count1)" => Keys("(defaults/diag-jump 1)"),
        "vim.diagnostic.jump(-count1)" => Keys("(defaults/diag-jump -1)"),
        "vim.diagnostic.jump(+maxint, wrap=false)" => Keys("(defaults/diag-jump-last)"),
        "vim.diagnostic.jump(-maxint, wrap=false)" => Keys("(defaults/diag-jump-first)"),
        "vim.diagnostic.open_float" => Keys("(defaults/diag-open-float)"),
        "vim.treesitter._select.select_prev" => Keys(r#"(defaults/ts-select "prev")"#),
        "vim.treesitter._select.select_next" => Keys(r#"(defaults/ts-select "next")"#),
        "vim.treesitter._select.select_grow_prev" => Keys(r#"(defaults/ts-select "grow_prev")"#),
        "vim.treesitter._select.select_grow_next" => Keys(r#"(defaults/ts-select "grow_next")"#),
        "vim.treesitter._select.select_parent / vim.lsp.buf.selection_range" => {
            Keys(r#"(defaults/ts-select-or-lsp "parent" 1)"#)
        }
        "vim.treesitter._select.select_child / vim.lsp.buf.selection_range" => {
            Keys(r#"(defaults/ts-select-or-lsp "child" -1)"#)
        }
        _ => return None,
    })
}

/// The rhs for a delegate keymap, matching the `expr` flag of its spec.
fn delegate_rhs(expr: bool, lua_target: &str) -> Option<String> {
    Some(match (delegate_target(lua_target)?, expr) {
        (SteelRhs::Keys(call), false) => steel_keys(call),
        // An `<expr>` spec returning constant keys: their key codes are translated when the
        // mapping is defined. A Steel string result cannot carry them (it must be UTF-8).
        (SteelRhs::Keys(call), true) => expr_keys(&steel_keys(call)),
        (SteelRhs::Expr(call), true) => format!(
            "execute('{REQUIRE_DEFAULTS}') . steeleval('{}')",
            call.replace('\'', "''")
        ),
        _ => return None,
    })
}

fn menu_ex_for_steel(ex_cmd: &str) -> String {
    if ex_cmd.contains("vim.lsp.buf.definition()") {
        format!(
            r"anoremenu PopUp.Go\ to\ definition      {}",
            steel_keys("(defaults/lsp-definition)")
        )
    } else if ex_cmd.contains("vim.diagnostic.open_float()") {
        format!(
            r"anoremenu PopUp.Show\ Diagnostics       {}",
            steel_keys("(defaults/diag-open-float)")
        )
    } else if ex_cmd.contains("vim.diagnostic.setqflist()") {
        format!(
            r"anoremenu PopUp.Show\ All\ Diagnostics  {}",
            steel_keys("(defaults/diag-setqflist)")
        )
    } else {
        ex_cmd.to_string()
    }
}

fn find_in_path(name: &str) -> bool {
    let Some(paths) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&paths).any(|dir| {
        let candidate = dir.join(name);
        candidate.is_file()
    })
}

struct SteelDefaultsHost {
    /// The first UI with `stdout_tty` (`defaults.lua` L790-797); `None` without a TTY.
    tty: Option<TtyInfo>,
}

/// `nvim_list_uis()` lookup for the first UI attached to a terminal.
fn stdout_tty() -> Option<TtyInfo> {
    let ScriptObject::Array(uis) = crate::runtime_rs::lsp::api::call("nvim_list_uis", &[]).ok()?
    else {
        return None;
    };
    let flag = |ui: &ScriptObject, key: &str| match ui {
        ScriptObject::Dict(pairs) => pairs.iter().any(|(k, v)| k == key && v.is_truthy()),
        _ => false,
    };
    uis.iter()
        .find(|ui| flag(ui, "stdout_tty"))
        .map(|ui| TtyInfo {
            rgb: flag(ui, "rgb"),
        })
}

impl DefaultsHost for SteelDefaultsHost {
    fn create_user_command(&mut self, spec: &UserCommandSpec) {
        let mut arena = ApiArena::new();
        let name_obj = arena.object(&ScriptObject::Str(spec.name.to_owned()));
        let desc_obj = arena.object(&ScriptObject::Str(spec.desc.to_owned()));
        let nargs_obj = match spec.nargs {
            CommandNargs::Zero => arena.object(&ScriptObject::Int(0)),
            CommandNargs::Optional => arena.object(&ScriptObject::Str("?".to_owned())),
            CommandNargs::One => arena.object(&ScriptObject::Int(1)),
        };

        let Some(command) = steel_command_ex(spec.name) else {
            return;
        };
        let cmd_obj = arena.object(&ScriptObject::Str(command));

        let mut present = CMD_BIT_DESC | CMD_BIT_NARGS;
        if spec.bang {
            present |= CMD_BIT_BANG;
        }
        let count_obj = if spec.count {
            present |= CMD_BIT_COUNT;
            ApiObject {
                kind: 1, // kObjectTypeBoolean
                data: ApiData { boolean: true },
            }
        } else {
            nil_object()
        };
        let complete_obj = match spec.complete {
            CommandComplete::None => nil_object(),
            CommandComplete::File => {
                present |= CMD_BIT_COMPLETE;
                arena.object(&ScriptObject::Str("file".to_owned()))
            }
            CommandComplete::Custom(_target) => {
                present |= CMD_BIT_COMPLETE;
                arena.object(&ScriptObject::Str(
                    "customlist,rvim_defaults_edit_query_complete".to_owned(),
                ))
            }
        };

        let mut opts = UserOptions {
            present,
            addr: nil_object(),
            bang: spec.bang,
            bar: false,
            complete: complete_obj,
            count: count_obj,
            desc: desc_obj,
            force: false,
            keepscript: false,
            nargs: nargs_obj,
            preview: nil_object(),
            range: nil_object(),
            register_: false,
        };
        let mut err = ApiError {
            kind: -1,
            message: ptr::null_mut(),
        };
        // SAFETY: `name_obj`, `opts`, and `err` are live in `arena`/stack for the call
        // on the main editor thread; `name_obj` is a string object.
        unsafe {
            entry_nvim_create_user_command(
                LUA_INTERNAL_CALL,
                name_obj.data.string,
                cmd_obj,
                &mut opts,
                &mut err,
            );
        }
        if err.kind != -1 && !err.message.is_null() {
            // SAFETY: `err.message` was allocated via `xmalloc` on error.
            unsafe { crate::allocation::xfree(err.message.cast()) };
        }
    }

    fn set_keymap(&mut self, spec: &KeymapSpec) {
        let rhs_owned: String = match spec.action {
            KeymapAction::Rhs(rhs) => rhs.to_owned(),
            KeymapAction::VisualSearch { forward } => {
                let dir = if forward { 1 } else { 0 };
                expr_keys(&steel_keys(&format!("(defaults/visual-search {dir})")))
            }
            KeymapAction::Unimpaired(action) => unimpaired_rhs(action),
            KeymapAction::Delegate { lua_target } => {
                let Some(rhs) = delegate_rhs(spec.expr, lua_target) else {
                    return;
                };
                rhs
            }
        };
        let Ok(lhs_c) = CString::new(spec.lhs) else {
            return;
        };
        let Ok(rhs_c) = CString::new(rhs_owned) else {
            return;
        };
        let Ok(desc_c) = CString::new(spec.desc) else {
            return;
        };

        for &mode in spec.modes {
            let Ok(mode_c) = CString::new(mode) else {
                continue;
            };
            let mut dict = KeymapOptions {
                present: KM_BIT_NOREMAP | KM_BIT_DESC,
                noremap: spec.noremap,
                nowait: false,
                silent: spec.silent,
                script: false,
                expression: spec.expr,
                unique: false,
                callback: 0,
                description: api_str(desc_c.as_bytes()),
                replace_keycodes: false,
            };
            if spec.expr {
                dict.present |= KM_BIT_EXPR;
            }
            if spec.silent {
                dict.present |= KM_BIT_SILENT;
            }
            let mut err = ApiError {
                kind: -1,
                message: ptr::null_mut(),
            };
            // SAFETY: Stack strings, `dict`, and `err` remain live across `nvim_set_keymap`.
            unsafe {
                crate::api::vim::nvim_set_keymap(
                    LUA_INTERNAL_CALL,
                    api_str(mode_c.as_bytes()),
                    api_str(lhs_c.as_bytes()),
                    api_str(rhs_c.as_bytes()),
                    &mut dict,
                    &mut err,
                );
            }
            if err.kind != -1 && !err.message.is_null() {
                // SAFETY: `err.message` was allocated via `xmalloc` on error.
                unsafe { crate::allocation::xfree(err.message.cast()) };
            }
        }
    }

    fn execute_menu_ex(&mut self, ex_cmd: &str) {
        let cmd = menu_ex_for_steel(ex_cmd);
        run_ex(&cmd);
    }

    fn create_augroup(&mut self, name: &str) {
        let _ = create_augroup(name, true);
    }

    fn create_autocmd(&mut self, spec: &AutocmdSpec) {
        match spec.action {
            AutocmdAction::Command(cmd) => {
                defaults_autocmds::from_spec(spec, move |_| {
                    run_ex(cmd);
                    NativeResult::Keep
                });
            }
            AutocmdAction::Callback(tag) => {
                if let Some(install) = defaults_autocmds::installer(tag) {
                    install(spec, self.tty.unwrap_or_default());
                }
            }
        }
    }

    fn is_executable(&self, name: &str) -> bool {
        find_in_path(name)
    }

    fn set_string_option(&mut self, name: &str, value: &str) {
        let escaped = value.replace('\'', "''");
        run_ex(&format!("let &{name} = '{escaped}'"));
    }

    fn has_stdout_tty(&self) -> bool {
        self.tty.is_some()
    }

    fn tty_fast(&self) -> bool {
        crate::runtime_rs::lsp::api::global_option("ttyfast").is_ok_and(|v| v.is_truthy())
    }

    fn check_log_file(&mut self) {
        defaults_autocmds::check_log_file();
    }

    fn vim_did_enter(&self) -> bool {
        // Matches upstream `defaults.lua` L557 (`if vim.v.vim_did_enter` where `0` is truthy in Lua),
        // so no extra `VimEnter` autocmd is left registered after startup.
        true
    }
}

thread_local! {
    /// Active `Progress` autocmd items (`id -> percent`), mirroring `vim.ui.progress_status()`.
    static PROGRESS_ITEMS: RefCell<HashMap<String, i64>> = RefCell::new(HashMap::new());
}

fn record_progress_event(data: &ScriptObject) {
    let ScriptObject::Dict(entries) = data else {
        return;
    };
    let mut id: Option<String> = None;
    let mut percent: i64 = 0;
    let mut status: Option<&str> = None;
    for (k, v) in entries {
        match k.as_str() {
            "id" => match v {
                ScriptObject::Str(s) if !s.is_empty() => id = Some(s.clone()),
                ScriptObject::Int(n) => id = Some(n.to_string()),
                _ => {}
            },
            "percent" => {
                if let ScriptObject::Int(n) = v {
                    percent = *n;
                }
            }
            "status" => {
                if let ScriptObject::Str(s) = v {
                    status = Some(s.as_str());
                }
            }
            _ => {}
        }
    }
    let Some(id) = id else {
        return;
    };
    let done = percent == 100 || matches!(status, Some("success" | "failed" | "cancel"));
    PROGRESS_ITEMS.with(|cell| {
        let mut map = cell.borrow_mut();
        if done {
            map.remove(&id);
        } else {
            map.insert(id, percent);
        }
    });
}

fn format_progress_status(items: &HashMap<String, i64>) -> String {
    let count = items.len();
    if count == 0 {
        return String::new();
    }
    let sum: i64 = items.values().copied().sum();
    let avg = sum.div_euclid(count as i64);
    format!("{avg}%%({count}) ")
}

fn format_diagnostic_status(counts: &[usize; 5]) -> String {
    use crate::runtime_rs::diagnostic::Severity;
    let mut parts = Vec::new();
    for sev in Severity::ALL {
        let n = counts[sev as usize];
        if n > 0 {
            parts.push(format!("%#{}#{}:{n}", sev.hl_group(), sev.sign_text()));
        }
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!("{}%## ", parts.join(" "))
    }
}

/// Evaluates native statusline helpers (`v:steel._rvim_stl_progress` /
/// `v:steel._rvim_stl_diagnostic`) directly in Rust without invoking Lua or the Steel VM.
pub(crate) fn eval_native_statusline_fn(name: &[u8]) -> Option<String> {
    match name {
        b"_rvim_stl_progress" => Some(PROGRESS_ITEMS.with(|c| format_progress_status(&c.borrow()))),
        b"_rvim_stl_diagnostic" => {
            #[cfg(test)]
            {
                Some(String::new())
            }
            #[cfg(not(test))]
            {
                // SAFETY: Called on the editor main thread during statusline evaluation.
                let cur_buf = unsafe { crate::api::vim::nvim_get_current_buf() };
                let counts = crate::runtime_rs::diagnostic::count(
                    Some(cur_buf),
                    &crate::runtime_rs::diagnostic::GetOpts::default(),
                );
                Some(format_diagnostic_status(&counts))
            }
        }
        _ => None,
    }
}

/// Native Vimscript equivalent of Neovim's default `'statusline'` (`options.lua:8723-8734`)
/// without `v:lua` or `luaeval` calls on every redraw.
pub(crate) const STEEL_DEFAULT_STATUSLINE: &str = concat!(
    "%<",
    "%f %h%w%m%r ",
    "%{% &buftype ==# 'terminal' && &channel > 0 && get(nvim_get_chan_info(&channel), 'exitcode', -1) >= 0 ? printf('[Exit: %d]', nvim_get_chan_info(&channel).exitcode) : '' %}",
    "%=",
    "%{% nvim_get_current_win() == str2nr(get(g:, 'actual_curwin', -1)) ? v:steel._rvim_stl_progress() : '' %}",
    "%{% &showcmdloc == 'statusline' ? '%-10.S ' : '' %}",
    "%{% exists('b:keymap_name') ? '<'..b:keymap_name..'> ' : '' %}",
    "%{% &busy > 0 ? '◐ ' : '' %}",
    "%{% v:steel._rvim_stl_diagnostic() %}",
    "%{% &ruler ? ( &rulerformat == '' ? '%-14.(%l,%c%V%) %P' : &rulerformat ) : '' %}",
);

/// Initialize Neovim v0.12.5 default commands, keymaps, menus, augroups/autocmds,
/// and options for Steel mode without invoking LuaJIT (`nlua_init_defaults`).
///
/// # Safety
/// Must be called on the main editor thread during startup `configure()`.
pub(crate) unsafe fn init_defaults() {
    let mut host = SteelDefaultsHost { tty: stdout_tty() };
    apply_defaults(&mut host);
    host.set_string_option("statusline", STEEL_DEFAULT_STATUSLINE);
    let group_id = create_augroup("nvim.ui.progress_status", true).unwrap_or(-1);
    let opts = AutocmdOptions {
        group: (group_id >= 0).then_some(ScriptObject::Int(group_id)),
        desc: Some("Tracks progress messages for Steel default statusline"),
        ..AutocmdOptions::default()
    };
    let cb = native::register(|ev| {
        if let NativeEvent::Autocmd(aev) = ev {
            record_progress_event(&aev.data);
        }
        NativeResult::Value(ScriptObject::Nil)
    });
    let _ = create_autocmd(&["Progress"], opts, ScriptFn::native(cb));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime_rs::defaults::menus::POPUP_MENU_EX;

    /// `(defaults/NAME` calls in `rhs`.
    fn called_names(rhs: &str) -> Vec<&str> {
        rhs.match_indices("(defaults/")
            .map(|(i, m)| {
                let rest = &rhs[i + m.len()..];
                let len = rest.find([' ', ')']).unwrap_or(rest.len());
                &rest[..len]
            })
            .collect()
    }

    #[test]
    fn every_delegate_keymap_calls_a_provided_steel_function() {
        let scm = include_str!("../../../../runtime/scm/rvim/defaults.scm");
        let provided = &scm[scm.find("(provide").unwrap()..];
        let provided = &provided[..provided.find(')').unwrap()];
        let provided: Vec<&str> = provided.split_whitespace().skip(1).collect();
        for spec in crate::runtime_rs::defaults::keymaps::DELEGATE_KEYMAPS {
            let KeymapAction::Delegate { lua_target } = spec.action else {
                continue;
            };
            let rhs = delegate_rhs(spec.expr, lua_target)
                .unwrap_or_else(|| panic!("{} ({lua_target}) has no Steel rhs", spec.lhs));
            assert!(!rhs.contains("(void)"), "{}: {rhs}", spec.lhs);
            let names = called_names(&rhs);
            assert_eq!(names.len(), 1, "{}: {rhs}", spec.lhs);
            for name in names {
                let full = format!("defaults/{name}");
                assert!(
                    provided.contains(&full.as_str()),
                    "{} calls {full}, which rvim/defaults does not provide",
                    spec.lhs
                );
            }
        }
    }

    #[test]
    fn steel_keys_are_one_cmd_with_a_top_level_require() {
        let keys = steel_keys("(defaults/gx)");
        assert_eq!(
            keys,
            r#"<Cmd>execute 'steel (require "rvim/defaults")' <Bar> steel (defaults/gx)<CR>"#
        );
        // One command keeps the count and a pending operator.
        assert_eq!(keys.matches("<Cmd>").count(), 1);
        assert_eq!(
            expr_keys(&keys),
            r#"'<Cmd>execute ''steel (require "rvim/defaults")'' <Bar> steel (defaults/gx)<CR>'"#
        );
    }

    #[test]
    fn every_autocmd_callback_tag_has_a_native_installer() {
        let tags = defaults_autocmds::all_callback_tags();
        assert!(
            tags.len() >= 12,
            "expected all default callback tags, got {tags:?}"
        );
        for tag in tags {
            assert!(
                defaults_autocmds::installer(tag).is_some(),
                "default autocmd callback {tag:?} has no native installer and would be dropped"
            );
        }
    }

    #[test]
    fn menu_translation_has_no_lua_commands() {
        for &line in POPUP_MENU_EX {
            let translated = menu_ex_for_steel(line);
            assert!(
                !translated.contains("<Cmd>lua "),
                "Steel popup menu must not invoke Lua: {translated}"
            );
            assert!(
                !translated.contains("(begin (require"),
                "`:steel` rejects a nested require: {translated}"
            );
        }
    }

    #[test]
    fn default_statusline_has_no_lua_calls() {
        assert!(!STEEL_DEFAULT_STATUSLINE.contains("v:lua"));
        assert!(!STEEL_DEFAULT_STATUSLINE.contains("luaeval"));
        assert!(STEEL_DEFAULT_STATUSLINE.contains("nvim_get_chan_info"));
        assert!(STEEL_DEFAULT_STATUSLINE.contains("v:steel._rvim_stl_progress()"));
        assert!(STEEL_DEFAULT_STATUSLINE.contains("v:steel._rvim_stl_diagnostic()"));
        assert!(STEEL_DEFAULT_STATUSLINE.contains("&ruler"));
    }

    #[test]
    fn native_statusline_progress_and_diagnostic_format_match_upstream() {
        assert_eq!(format_diagnostic_status(&[0, 0, 0, 0, 0]), "");
        assert_eq!(
            format_diagnostic_status(&[0, 1, 2, 0, 0]),
            "%#DiagnosticError#E:1 %#DiagnosticWarn#W:2%## "
        );

        let mut items = HashMap::new();
        assert_eq!(format_progress_status(&items), "");
        items.insert("p1".to_string(), 50);
        assert_eq!(format_progress_status(&items), "50%%(1) ");
        items.insert("p2".to_string(), 100);
        assert_eq!(format_progress_status(&items), "75%%(2) ");

        // Exercise Progress autocmd state transitions
        PROGRESS_ITEMS.with(|c| c.borrow_mut().clear());
        record_progress_event(&ScriptObject::Dict(vec![
            ("id".to_string(), ScriptObject::Str("job1".to_string())),
            ("percent".to_string(), ScriptObject::Int(40)),
            (
                "status".to_string(),
                ScriptObject::Str("running".to_string()),
            ),
        ]));
        assert_eq!(
            eval_native_statusline_fn(b"_rvim_stl_progress").as_deref(),
            Some("40%%(1) ")
        );
        record_progress_event(&ScriptObject::Dict(vec![
            ("id".to_string(), ScriptObject::Str("job1".to_string())),
            ("percent".to_string(), ScriptObject::Int(100)),
            (
                "status".to_string(),
                ScriptObject::Str("success".to_string()),
            ),
        ]));
        assert_eq!(
            eval_native_statusline_fn(b"_rvim_stl_progress").as_deref(),
            Some("")
        );
    }
}
