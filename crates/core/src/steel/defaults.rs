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
    NativeEvent, NativeResult, Object as ScriptObject, ScriptEngine, ScriptFn,
    api_object::{ApiArena, script_ref_object},
    native,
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

fn cmd_inspect(_args: &[steel::SteelVal]) -> Result<steel::SteelVal, steel::SteelErr> {
    run_steel(r#"(defaults/inspect "")"#);
    Ok(steel::SteelVal::Void)
}

fn cmd_inspect_tree(_args: &[steel::SteelVal]) -> Result<steel::SteelVal, steel::SteelErr> {
    run_steel(r#"(defaults/inspect-tree "")"#);
    Ok(steel::SteelVal::Void)
}

fn cmd_edit_query(_args: &[steel::SteelVal]) -> Result<steel::SteelVal, steel::SteelErr> {
    run_steel(r#"(defaults/edit-query "")"#);
    Ok(steel::SteelVal::Void)
}

fn cmd_open(_args: &[steel::SteelVal]) -> Result<steel::SteelVal, steel::SteelErr> {
    run_steel(r#"(defaults/open "")"#);
    Ok(steel::SteelVal::Void)
}

fn cmd_noop(_args: &[steel::SteelVal]) -> Result<steel::SteelVal, steel::SteelErr> {
    Ok(steel::SteelVal::Void)
}

fn steel_command_fn(
    name: &'static str,
) -> fn(&[steel::SteelVal]) -> Result<steel::SteelVal, steel::SteelErr> {
    match name {
        "Inspect" => cmd_inspect,
        "InspectTree" => cmd_inspect_tree,
        "EditQuery" => cmd_edit_query,
        "Open" => cmd_open,
        _ => cmd_noop,
    }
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

fn delegate_rhs(lhs: &str, expr: bool, lua_target: &str) -> String {
    let steel_call = match lua_target {
        "vim.ui.open" => r#"(defaults/gx)"#,
        "vim._comment.operator" => r#"(defaults/comment-toggle)"#,
        "vim._comment.line" => r#"(defaults/comment-line)"#,
        "vim._comment.textobject" => r#"(defaults/comment-toggle)"#,
        "vim.lsp.buf.rename" => r#"(defaults/lsp-rename)"#,
        "vim.lsp.buf.code_action" => r#"(defaults/lsp-code-action)"#,
        "vim.lsp.codelens.run" => r#"(defaults/lsp-codelens-run)"#,
        "vim.lsp.buf.references" => r#"(defaults/lsp-references)"#,
        "vim.lsp.buf.implementation" => r#"(defaults/lsp-implementation)"#,
        "vim.lsp.buf.type_definition" => r#"(defaults/lsp-type-definition)"#,
        "vim.lsp.buf.document_symbol" => r#"(defaults/lsp-document-symbol)"#,
        "vim.lsp.buf.signature_help" => r#"(defaults/lsp-signature-help)"#,
        "vim.diagnostic.jump" if lhs == "]d" => r#"(defaults/diag-jump 1)"#,
        "vim.diagnostic.jump" if lhs == "[d" => r#"(defaults/diag-jump -1)"#,
        "vim.diagnostic.jump" if lhs == "]D" => r#"(defaults/diag-jump-last)"#,
        "vim.diagnostic.jump" if lhs == "[D" => r#"(defaults/diag-jump-first)"#,
        "vim.diagnostic.open_float" => r#"(defaults/diag-open-float)"#,
        _ => "(void)",
    };
    if expr {
        if lua_target.contains("snippet") {
            format!("'{lhs}'")
        } else {
            format!(r#"'<Cmd>steel (begin (require "rvim/defaults") {steel_call})<CR>'"#)
        }
    } else {
        format!(r#"<Cmd>steel (begin (require "rvim/defaults") {steel_call})<CR>"#)
    }
}

fn menu_ex_for_steel(ex_cmd: &str) -> String {
    if ex_cmd.contains("vim.lsp.buf.definition()") {
        r#"anoremenu PopUp.Go\ to\ definition      <Cmd>steel (begin (require "rvim/defaults") (defaults/lsp-definition))<CR>"#
            .to_string()
    } else if ex_cmd.contains("vim.diagnostic.open_float()") {
        r#"anoremenu PopUp.Show\ Diagnostics       <Cmd>steel (begin (require "rvim/defaults") (defaults/diag-open-float))<CR>"#
            .to_string()
    } else if ex_cmd.contains("vim.diagnostic.setqflist()") {
        r#"anoremenu PopUp.Show\ All\ Diagnostics  <Cmd>steel (begin (require "rvim/defaults") (defaults/diag-setqflist))<CR>"#
            .to_string()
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

struct SteelDefaultsHost;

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

        let Ok(cmd_ref) =
            crate::steel::register_ref(steel::SteelVal::FuncV(steel_command_fn(spec.name)))
        else {
            return;
        };
        let cmd_obj = script_ref_object(ScriptEngine::Steel, cmd_ref);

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
                format!(
                    r#"'<Cmd>steel (begin (require "rvim/defaults") (defaults/visual-search {dir}))<CR>'"#
                )
            }
            KeymapAction::Unimpaired(action) => unimpaired_rhs(action),
            KeymapAction::Delegate { lua_target } => delegate_rhs(spec.lhs, spec.expr, lua_target),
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
        let patterns: Vec<&str> = spec.pattern.into_iter().collect();
        let opts = AutocmdOptions {
            group: spec.group.map(|g| ScriptObject::Str(g.to_owned())),
            pattern: &patterns,
            buffer: None,
            desc: spec.desc,
            once: spec.once,
            nested: spec.nested,
        };
        let cb = match spec.action {
            AutocmdAction::Command(cmd) => native::register(move |_ev: &NativeEvent<'_>| {
                run_ex(cmd);
                NativeResult::Value(ScriptObject::Nil)
            }),
            AutocmdAction::Callback(tag) => native::register(move |_ev: &NativeEvent<'_>| {
                match tag {
                    "defaults.enable_ctx_menu" => {
                        run_ex(
                            r#"steel (begin (require "rvim/defaults") (defaults/popupmenu-enable))"#,
                        );
                    }
                    "defaults.cmdwin_syntax" => {
                        run_ex("syntax sync maxlines=1");
                    }
                    "defaults.terminal_open" => {
                        run_ex(
                            "setlocal nomodifiable undolevels=-1 textwidth=0 nowrap nolist nonumber norelativenumber signcolumn=no foldcolumn=0",
                        );
                        run_ex(
                            "let &l:scrollback = &scrollback < 0 ? 10000 : (&scrollback < 1 ? 1 : &scrollback)",
                        );
                        run_ex(
                            "let &l:winhighlight = (empty(&winhighlight) ? '' : &winhighlight . ',') . 'StatusLine:StatusLineTerm,StatusLineNC:StatusLineTermNC'",
                        );
                    }
                    _ => {}
                }
                NativeResult::Value(ScriptObject::Nil)
            }),
        };
        let _ = create_autocmd(&[spec.event], opts, ScriptFn::native(cb));
    }

    fn is_executable(&self, name: &str) -> bool {
        find_in_path(name)
    }

    fn set_string_option(&mut self, name: &str, value: &str) {
        let escaped = value.replace('\'', "''");
        run_ex(&format!("let &{name} = '{escaped}'"));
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
    let mut host = SteelDefaultsHost;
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

    #[test]
    fn menu_translation_has_no_lua_commands() {
        for &line in POPUP_MENU_EX {
            let translated = menu_ex_for_steel(line);
            assert!(
                !translated.contains("<Cmd>lua "),
                "Steel popup menu must not invoke Lua: {translated}"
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
