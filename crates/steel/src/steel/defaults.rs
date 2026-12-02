//! Steel-mode replacement for `nlua_init_defaults()` (`vim._core.defaults`).
//!
//! Implements [`DefaultsHost`] over the authoritative pure-Rust tables in
//! [`crate::runtime_rs::defaults`], registering every Neovim v0.12.5 default
//! user command, keymap, popup menu, augroup/autocmd, and option (`grepprg` /
//! `grepformat`) directly through native editor APIs without invoking LuaJIT
//! or eagerly booting the Steel VM.

use core::cell::{Cell, RefCell};
use core::ptr;
use std::collections::HashMap;
use std::ffi::CString;

use steel::{SteelErr, SteelVal};

use super::defaults_autocmds::{self, TtyInfo};
use crate::api::autocmd::{AutocmdOptions, create_augroup, create_autocmd};
use crate::api::command::{UserOptions, entry_nvim_create_user_command};
use crate::api::keydict_masks::keymap::{
    BIT_CALLBACK as KM_BIT_CALLBACK, BIT_DESC as KM_BIT_DESC, BIT_EXPR as KM_BIT_EXPR,
    BIT_NOREMAP as KM_BIT_NOREMAP, BIT_REPLACE_KEYCODES as KM_BIT_REPLACE_KEYCODES,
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

const LUA_INTERNAL_CALL: u64 = (1 << 63) + 1;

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

/// Loads `rvim/treesitter-query`, which holds `:InspectTree` and `:EditQuery`.
const REQUIRE_TREESITTER_QUERY: &str = r#"steel (require "rvim/treesitter-query")"#;

/// Loads `rvim/defaults` and evaluates `call` now.
pub(super) fn run_steel(call: &str) {
    run_ex(REQUIRE_DEFAULTS);
    run_ex(&format!("steel {call}"));
}

/// Options set through formatted Ex text at startup; RS-026 keeps this at 0.
static OPTIONS_VIA_EX: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

pub fn dump_defaults_stats() {
    if let Ok(path) = std::env::var("RVI_DEFAULTS_STATS_PATH")
        && !path.is_empty()
    {
        let n = OPTIONS_VIA_EX.load(core::sync::atomic::Ordering::Relaxed);
        let _ = std::fs::write(&path, format!("{{\"options_via_ex\":{n}}}\n"));
    }
}

fn run_ex(cmd: &str) {
    if cmd.starts_with("let &") {
        OPTIONS_VIA_EX.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    }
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
    let (require, call) = match name {
        "Inspect" => (REQUIRE_DEFAULTS, "v:steel.rvim_defaults_inspect(<q-bang>)"),
        "InspectTree" => (
            REQUIRE_TREESITTER_QUERY,
            "v:steel.rvim_ts_inspect_tree(<q-args>, <q-mods>, <count>)",
        ),
        "EditQuery" => (
            REQUIRE_TREESITTER_QUERY,
            "v:steel.rvim_ts_edit_query(<q-args>)",
        ),
        "Open" => (REQUIRE_DEFAULTS, "v:steel.rvim_defaults_open(<q-args>)"),
        _ => return None,
    };
    Some(format!("execute '{require}' | call {call}"))
}

fn unimpaired_rhs(action: UnimpairedAction) -> String {
    let body = match action {
        UnimpairedAction::Count1 { cmd } | UnimpairedAction::RangeCount1 { cmd } => {
            format!("v:count1 . '{cmd}'")
        }
        UnimpairedAction::OptionalCount { cmd } | UnimpairedAction::OptionalRangeCount { cmd } => {
            format!("(v:count ? v:count : '') . '{cmd}'")
        }
        UnimpairedAction::CountOrCmd {
            count_cmd,
            zero_cmd,
        }
        | UnimpairedAction::RangeOrCmd {
            count_cmd,
            zero_cmd,
        } => {
            format!("(v:count ? (v:count . '{count_cmd}') : '{zero_cmd}')")
        }
        UnimpairedAction::OperatorFunc { func } => {
            return if func.contains("below") {
                r#"'<Cmd>call append(line("."), repeat([""], v:count1))<CR>'"#.to_string()
            } else {
                r#"'<Cmd>call append(line(".") - 1, repeat([""], v:count1))<CR>'"#.to_string()
            };
        }
    };
    // Same output as nvim's `cmd()` helper in `vim._core.defaults`: the error without its
    // `Vim(cmd):` prefix, echoed with `nvim_echo(..., { err = true })`. The echo runs after
    // `:endtry`; inside `:catch` an error message would be thrown again as an exception.
    format!(
        "<Cmd>try<Bar>execute {body}<Bar>catch<Bar>let g:_rvim_unimpaired_err = substitute(v:exception, '^Vim\\%((\\a\\+)\\)\\=:', '', '')<Bar>endtry<Bar>if exists('g:_rvim_unimpaired_err')<Bar>call nvim_echo([[remove(g:, '_rvim_unimpaired_err')]], v:true, #{{err: v:true}})<Bar>endif<CR>"
    )
}

#[derive(Clone, Copy)]
enum DelegateArg {
    None,
    Int(isize),
    Str(&'static str),
    StrInt(&'static str, isize),
    SnippetTab(i32),
}

#[derive(Clone, Copy)]
struct DelegateSpec {
    lua_target: &'static str,
    steel_name: &'static str,
    arg: DelegateArg,
    replace_keycodes: bool,
}

const DELEGATE_SPECS: [DelegateSpec; 29] = [
    DelegateSpec {
        lua_target: "vim.ui.open",
        steel_name: "defaults/gx",
        arg: DelegateArg::None,
        replace_keycodes: false,
    },
    DelegateSpec {
        lua_target: "vim._comment.operator",
        steel_name: "defaults/comment-operator",
        arg: DelegateArg::None,
        replace_keycodes: false,
    },
    DelegateSpec {
        lua_target: "vim._comment.operator_line",
        steel_name: "defaults/comment-operator-line",
        arg: DelegateArg::None,
        replace_keycodes: false,
    },
    DelegateSpec {
        lua_target: "vim._comment.textobject",
        steel_name: "defaults/comment-textobject",
        arg: DelegateArg::None,
        replace_keycodes: false,
    },
    DelegateSpec {
        lua_target: "vim.lsp.buf.rename",
        steel_name: "defaults/lsp-rename",
        arg: DelegateArg::None,
        replace_keycodes: false,
    },
    DelegateSpec {
        lua_target: "vim.lsp.buf.code_action",
        steel_name: "defaults/lsp-code-action",
        arg: DelegateArg::None,
        replace_keycodes: false,
    },
    DelegateSpec {
        lua_target: "vim.lsp.codelens.run",
        steel_name: "defaults/lsp-codelens-run",
        arg: DelegateArg::None,
        replace_keycodes: false,
    },
    DelegateSpec {
        lua_target: "vim.lsp.buf.references",
        steel_name: "defaults/lsp-references",
        arg: DelegateArg::None,
        replace_keycodes: false,
    },
    DelegateSpec {
        lua_target: "vim.lsp.buf.implementation",
        steel_name: "defaults/lsp-implementation",
        arg: DelegateArg::None,
        replace_keycodes: false,
    },
    DelegateSpec {
        lua_target: "vim.lsp.buf.type_definition",
        steel_name: "defaults/lsp-type-definition",
        arg: DelegateArg::None,
        replace_keycodes: false,
    },
    DelegateSpec {
        lua_target: "vim.lsp.buf.document_symbol",
        steel_name: "defaults/lsp-document-symbol",
        arg: DelegateArg::None,
        replace_keycodes: false,
    },
    DelegateSpec {
        lua_target: "vim.lsp.buf.signature_help",
        steel_name: "defaults/lsp-signature-help",
        arg: DelegateArg::None,
        replace_keycodes: false,
    },
    DelegateSpec {
        lua_target: "vim.snippet.jump(1)",
        steel_name: "defaults/snippet-jump",
        arg: DelegateArg::SnippetTab(1),
        replace_keycodes: true,
    },
    DelegateSpec {
        lua_target: "vim.snippet.jump(-1)",
        steel_name: "defaults/snippet-jump",
        arg: DelegateArg::SnippetTab(-1),
        replace_keycodes: true,
    },
    DelegateSpec {
        lua_target: "vim.diagnostic.jump(+count1)",
        steel_name: "defaults/diag-jump",
        arg: DelegateArg::Int(1),
        replace_keycodes: false,
    },
    DelegateSpec {
        lua_target: "vim.diagnostic.jump(-count1)",
        steel_name: "defaults/diag-jump",
        arg: DelegateArg::Int(-1),
        replace_keycodes: false,
    },
    DelegateSpec {
        lua_target: "vim.diagnostic.jump(+maxint, wrap=false)",
        steel_name: "defaults/diag-jump-last",
        arg: DelegateArg::None,
        replace_keycodes: false,
    },
    DelegateSpec {
        lua_target: "vim.diagnostic.jump(-maxint, wrap=false)",
        steel_name: "defaults/diag-jump-first",
        arg: DelegateArg::None,
        replace_keycodes: false,
    },
    DelegateSpec {
        lua_target: "vim.diagnostic.open_float",
        steel_name: "defaults/diag-open-float",
        arg: DelegateArg::None,
        replace_keycodes: false,
    },
    DelegateSpec {
        lua_target: "vim.treesitter._select.select_prev",
        steel_name: "defaults/ts-select",
        arg: DelegateArg::Str("prev"),
        replace_keycodes: false,
    },
    DelegateSpec {
        lua_target: "vim.treesitter._select.select_next",
        steel_name: "defaults/ts-select",
        arg: DelegateArg::Str("next"),
        replace_keycodes: false,
    },
    DelegateSpec {
        lua_target: "vim.treesitter._select.select_grow_prev",
        steel_name: "defaults/ts-select",
        arg: DelegateArg::Str("grow_prev"),
        replace_keycodes: false,
    },
    DelegateSpec {
        lua_target: "vim.treesitter._select.select_grow_next",
        steel_name: "defaults/ts-select",
        arg: DelegateArg::Str("grow_next"),
        replace_keycodes: false,
    },
    DelegateSpec {
        lua_target: "vim.treesitter._select.select_parent / vim.lsp.buf.selection_range",
        steel_name: "defaults/ts-select-or-lsp",
        arg: DelegateArg::StrInt("parent", 1),
        replace_keycodes: false,
    },
    DelegateSpec {
        lua_target: "vim.treesitter._select.select_child / vim.lsp.buf.selection_range",
        steel_name: "defaults/ts-select-or-lsp",
        arg: DelegateArg::StrInt("child", -1),
        replace_keycodes: false,
    },
    DelegateSpec {
        lua_target: "__visual_search_fwd",
        steel_name: "defaults/visual-search",
        arg: DelegateArg::Int(1),
        replace_keycodes: false,
    },
    DelegateSpec {
        lua_target: "__visual_search_bwd",
        steel_name: "defaults/visual-search",
        arg: DelegateArg::Int(0),
        replace_keycodes: false,
    },
    DelegateSpec {
        lua_target: "__term_prompt_prev",
        steel_name: "defaults/terminal-jump-prompt",
        arg: DelegateArg::Int(-1),
        replace_keycodes: false,
    },
    DelegateSpec {
        lua_target: "__term_prompt_next",
        steel_name: "defaults/terminal-jump-prompt",
        arg: DelegateArg::Int(1),
        replace_keycodes: false,
    },
];

thread_local! {
    static DEFAULTS_LOADED: Cell<bool> = const { Cell::new(false) };
    static DEFAULTS_FNS: RefCell<[Option<SteelVal>; 29]> = const { RefCell::new([const { None }; 29]) };
}

fn ensure_defaults_loaded() -> Result<(), SteelErr> {
    if !DEFAULTS_LOADED.get() {
        super::eval(r#"(require "rvim/defaults")"#, None)?;
        DEFAULTS_LOADED.set(true);
    }
    Ok(())
}

fn call_defaults_named(name: &'static str) -> Result<SteelVal, SteelErr> {
    ensure_defaults_loaded()?;
    let func = super::runtime::global(name)?;
    super::runtime::call_value(func, Vec::new())
}

fn dispatch_delegate(idx: usize) -> Result<SteelVal, SteelErr> {
    let spec = DELEGATE_SPECS[idx];
    if let DelegateArg::SnippetTab(dir) = spec.arg {
        return snippet_tab_cb(dir);
    }
    ensure_defaults_loaded()?;
    let cached = DEFAULTS_FNS.with(|cell| cell.borrow()[idx].clone());
    let func = match cached {
        Some(f) => f,
        None => {
            let f = super::runtime::global(spec.steel_name)?;
            DEFAULTS_FNS.with(|cell| cell.borrow_mut()[idx] = Some(f.clone()));
            f
        }
    };
    let args = match spec.arg {
        DelegateArg::None => Vec::new(),
        DelegateArg::Int(n) => vec![SteelVal::IntV(n)],
        DelegateArg::Str(s) => vec![SteelVal::StringV(s.into())],
        DelegateArg::StrInt(s, n) => vec![SteelVal::StringV(s.into()), SteelVal::IntV(n)],
        DelegateArg::SnippetTab(_) => unreachable!(),
    };
    super::runtime::call_value(func, args)
}

type DelegateFn = fn(&[SteelVal]) -> Result<SteelVal, SteelErr>;

const DELEGATE_FNS: [DelegateFn; 29] = [
    |_| dispatch_delegate(0),
    |_| dispatch_delegate(1),
    |_| dispatch_delegate(2),
    |_| dispatch_delegate(3),
    |_| dispatch_delegate(4),
    |_| dispatch_delegate(5),
    |_| dispatch_delegate(6),
    |_| dispatch_delegate(7),
    |_| dispatch_delegate(8),
    |_| dispatch_delegate(9),
    |_| dispatch_delegate(10),
    |_| dispatch_delegate(11),
    |_| dispatch_delegate(12),
    |_| dispatch_delegate(13),
    |_| dispatch_delegate(14),
    |_| dispatch_delegate(15),
    |_| dispatch_delegate(16),
    |_| dispatch_delegate(17),
    |_| dispatch_delegate(18),
    |_| dispatch_delegate(19),
    |_| dispatch_delegate(20),
    |_| dispatch_delegate(21),
    |_| dispatch_delegate(22),
    |_| dispatch_delegate(23),
    |_| dispatch_delegate(24),
    |_| dispatch_delegate(25),
    |_| dispatch_delegate(26),
    |_| dispatch_delegate(27),
    |_| dispatch_delegate(28),
];

/// Buffer-local `[[`/`]]` (`dir` -1/1) in `mode` for a terminal buffer, bound to
/// `defaults/terminal-jump-prompt` like the global delegate keymaps.
pub(super) fn set_terminal_prompt_keymap(buf: i32, mode: &str, lhs: &str, desc: &str, dir: i32) {
    let (Ok(mode_c), Ok(lhs_c), Ok(desc_c)) =
        (CString::new(mode), CString::new(lhs), CString::new(desc))
    else {
        return;
    };
    let idx = if dir < 0 { 27 } else { 28 };
    let Ok(id) = super::register_ref(SteelVal::FuncV(DELEGATE_FNS[idx])) else {
        return;
    };
    let Some(slot) = crate::script::steel_keymap_slot(id) else {
        super::free_ref(id);
        return;
    };
    let mut dict = KeymapOptions {
        present: KM_BIT_NOREMAP | KM_BIT_DESC | KM_BIT_CALLBACK,
        noremap: true,
        nowait: false,
        silent: false,
        script: false,
        expression: false,
        unique: false,
        callback: slot,
        description: api_str(desc_c.as_bytes()),
        replace_keycodes: false,
    };
    let mut err = ApiError {
        kind: -1,
        message: ptr::null_mut(),
    };
    // SAFETY: Stack strings, `dict`, and `err` remain live across `nvim_buf_set_keymap`.
    unsafe {
        crate::api::buffer::entry_nvim_buf_set_keymap(
            LUA_INTERNAL_CALL,
            buf,
            api_str(mode_c.as_bytes()),
            api_str(lhs_c.as_bytes()),
            api_str(b""),
            &mut dict,
            &mut err,
        );
    }
    if err.kind != -1 && !err.message.is_null() {
        // SAFETY: `err.message` was allocated via `xmalloc` on error.
        unsafe { crate::allocation::xfree(err.message.cast()) };
    }
}

struct DelegateBinding {
    func: DelegateFn,
    steel_name: &'static str,
    replace_keycodes: bool,
}

/// `<Tab>`/`<S-Tab>` in insert/select mode: like `defaults.lua`, keys that jump now when
/// a snippet tabstop exists in `dir`, else the plain key.
fn snippet_tab_cb(dir: i32) -> Result<SteelVal, SteelErr> {
    let keys = match (
        crate::runtime_rs::plugins::steel::snippet_is_active(Some(dir)),
        dir > 0,
    ) {
        (true, true) => "<Cmd>call v:steel._rvim_snippet_next()<CR>",
        (true, false) => "<Cmd>call v:steel._rvim_snippet_prev()<CR>",
        (false, true) => "<Tab>",
        (false, false) => "<S-Tab>",
    };
    Ok(SteelVal::StringV(keys.into()))
}

fn delegate_binding(lua_target: &str) -> Option<DelegateBinding> {
    let idx = DELEGATE_SPECS
        .iter()
        .position(|s| s.lua_target == lua_target)?;
    let spec = DELEGATE_SPECS[idx];
    Some(DelegateBinding {
        func: DELEGATE_FNS[idx],
        steel_name: spec.steel_name,
        replace_keycodes: spec.replace_keycodes,
    })
}

fn menu_ex_for_steel(ex_cmd: &str) -> String {
    if ex_cmd.contains("vim.lsp.buf.definition()") {
        r"anoremenu PopUp.Go\ to\ definition      <Cmd>call v:steel._rvim_popup_def()<CR>"
            .to_owned()
    } else if ex_cmd.contains("vim.diagnostic.open_float()") {
        r"anoremenu PopUp.Show\ Diagnostics       <Cmd>call v:steel._rvim_popup_diag()<CR>"
            .to_owned()
    } else if ex_cmd.contains("vim.diagnostic.setqflist()") {
        r"anoremenu PopUp.Show\ All\ Diagnostics  <Cmd>call v:steel._rvim_popup_qflist()<CR>"
            .to_owned()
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
        let mut delegate_cb: Option<DelegateBinding> = None;
        let rhs_owned: String = match spec.action {
            KeymapAction::Rhs(rhs) => rhs.to_owned(),
            KeymapAction::VisualSearch { forward } => {
                let target = if forward {
                    "__visual_search_fwd"
                } else {
                    "__visual_search_bwd"
                };
                delegate_cb = delegate_binding(target);
                String::new()
            }
            KeymapAction::Unimpaired(action) => unimpaired_rhs(action),
            KeymapAction::Delegate { lua_target } => {
                let Some(binding) = delegate_binding(lua_target) else {
                    return;
                };
                delegate_cb = Some(binding);
                String::new()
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
            if let Some(ref binding) = delegate_cb {
                let Ok(id) = super::register_ref(SteelVal::FuncV(binding.func)) else {
                    continue;
                };
                let Some(slot) = crate::script::steel_keymap_slot(id) else {
                    super::free_ref(id);
                    continue;
                };
                dict.callback = slot;
                dict.present |= KM_BIT_CALLBACK;
                if binding.replace_keycodes {
                    dict.replace_keycodes = true;
                    dict.present |= KM_BIT_REPLACE_KEYCODES;
                }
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
        // Same as `:let &{name} = value` (global and local, current script context), without
        // formatting and re-parsing the value as Vimscript text (RS-026).
        let index = crate::options::lookup::find(name.as_bytes());
        if index < 0 {
            return;
        }
        let value = crate::options::OptionValue {
            kind: 2,
            data: crate::options::OptionData {
                string: crate::options::OptionString {
                    data: value.as_ptr().cast_mut(),
                    size: value.len(),
                },
            },
        };
        // SAFETY: main editor thread during startup; `set_option_value` copies the borrowed
        // string before it returns.
        unsafe { crate::options::set_option_value(index, value, 0) };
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
        b"_rvim_eval_count" => Some(super::runtime::eval_count().to_string()),
        b"_rvim_popup_def" => {
            let _ = call_defaults_named("defaults/lsp-definition");
            Some(String::new())
        }
        b"_rvim_popup_diag" => {
            let _ = call_defaults_named("defaults/diag-open-float");
            Some(String::new())
        }
        b"_rvim_popup_qflist" => {
            let _ = call_defaults_named("defaults/diag-setqflist");
            Some(String::new())
        }
        b"_rvim_lsp_signature_cycle" => {
            if let Err(err) = crate::runtime_rs::lsp::signature_help::cycle_current() {
                crate::script::report_error("vim.lsp.buf.signature_help", &err);
            }
            Some(String::new())
        }
        b"_rvim_snippet_next" => {
            crate::runtime_rs::plugins::steel::snippet_jump_in_editor(1);
            Some(String::new())
        }
        b"_rvim_snippet_prev" => {
            crate::runtime_rs::plugins::steel::snippet_jump_in_editor(-1);
            Some(String::new())
        }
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
    use crate::api::{helpers, vim::vim_hf};
    // SAFETY: Both accesses use the editor script context on the startup thread.
    let previous =
        unsafe { helpers::reovim_api_api_set_sctx(vim_hf::helpers(), LUA_INTERNAL_CALL) };
    apply_defaults(&mut host);
    // SAFETY: Restore the saved editor context before setting the built-in statusline.
    unsafe { *helpers::helpers_hf::script() = previous };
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
    fn every_delegate_keymap_calls_a_provided_steel_function() {
        let scm = include_str!("../../../../runtime/scm/rvim/defaults.scm");
        let provided = &scm[scm.find("(provide").unwrap()..];
        let provided = &provided[..provided.find(')').unwrap()];
        let provided: Vec<&str> = provided.split_whitespace().skip(1).collect();
        for spec in crate::runtime_rs::defaults::keymaps::DELEGATE_KEYMAPS {
            let KeymapAction::Delegate { lua_target } = spec.action else {
                continue;
            };
            let binding = delegate_binding(lua_target)
                .unwrap_or_else(|| panic!("{} ({lua_target}) has no native binding", spec.lhs));
            assert!(
                provided.contains(&binding.steel_name),
                "{} calls {}, which rvim/defaults does not provide",
                spec.lhs,
                binding.steel_name
            );
        }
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
