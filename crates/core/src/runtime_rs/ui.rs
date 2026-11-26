//! Rust `vim.ui.select` and `vim.ui.open` runtime (E-12).
//!
//! Shared by Rust subsystems (such as `runtime_rs/lsp` for code actions, server
//! message actions, and external `showDocument`) and Steel (`BuiltInModule "rvim/ui"`).
//! Compiles with and without the `steel` feature.

#![allow(dead_code)]

use core::cell::RefCell;
use core::ffi::CStr;
use core::ptr;
use std::path::Path;
use std::process::{Command, Stdio};

use crate::api::helpers::api_clear_error;
use crate::api::vimscript::nvim_call_function;
use crate::decoration::{ApiError, ApiString};
use crate::script::api_object::{ApiArena, from_api};
use crate::script::{Object, ScriptError, ScriptFn};

/// Options passed to [`select`], matching Neovim's `vim.ui.select.Opts`.
#[derive(Clone, Debug, Default)]
pub(crate) struct UiSelectOpts {
    pub(crate) prompt: Option<String>,
    pub(crate) format_item: Option<ScriptFn>,
    pub(crate) preview_item: Option<ScriptFn>,
    pub(crate) kind: Option<String>,
}

impl UiSelectOpts {
    pub(crate) fn to_object(&self) -> Object {
        let mut pairs = Vec::new();
        if let Some(prompt) = &self.prompt {
            pairs.push(("prompt".to_owned(), Object::Str(prompt.clone())));
        }
        if let Some(format_item) = &self.format_item {
            pairs.push(("format_item".to_owned(), Object::Fn(format_item.clone())));
        }
        if let Some(preview_item) = &self.preview_item {
            pairs.push(("preview_item".to_owned(), Object::Fn(preview_item.clone())));
        }
        if let Some(kind) = &self.kind {
            pairs.push(("kind".to_owned(), Object::Str(kind.clone())));
        }
        Object::Dict(pairs)
    }

    pub(crate) fn from_object(obj: &Object) -> Self {
        let Object::Dict(pairs) = obj else {
            return Self::default();
        };
        let mut opts = Self::default();
        for (k, v) in pairs {
            match (k.as_str(), v) {
                ("prompt", Object::Str(s)) => opts.prompt = Some(s.clone()),
                ("format_item", Object::Fn(f)) => opts.format_item = Some(f.clone()),
                ("preview_item", Object::Fn(f)) => opts.preview_item = Some(f.clone()),
                ("kind", Object::Str(s)) => opts.kind = Some(s.clone()),
                _ => {}
            }
        }
        opts
    }
}

/// Options passed to [`open`], matching Neovim's `vim.ui.open.Opts`.
#[derive(Clone, Debug, Default)]
pub(crate) struct UiOpenOpts {
    pub(crate) cmd: Option<Vec<String>>,
}

impl UiOpenOpts {
    pub(crate) fn to_object(&self) -> Object {
        let mut pairs = Vec::new();
        if let Some(cmd) = &self.cmd {
            pairs.push((
                "cmd".to_owned(),
                Object::Array(cmd.iter().cloned().map(Object::Str).collect()),
            ));
        }
        Object::Dict(pairs)
    }

    pub(crate) fn from_object(obj: &Object) -> Self {
        let Object::Dict(pairs) = obj else {
            return Self::default();
        };
        let mut opts = Self::default();
        for (k, v) in pairs {
            if k == "cmd"
                && let Object::Array(items) = v
            {
                let cmd: Vec<String> = items
                    .iter()
                    .filter_map(|item| match item {
                        Object::Str(s) => Some(s.clone()),
                        _ => None,
                    })
                    .collect();
                if !cmd.is_empty() {
                    opts.cmd = Some(cmd);
                }
            }
        }
        opts
    }
}

/// Outcome of [`open`]: either a detached OS/custom command or the value returned
/// by a configured `vim.ui.open` override handler.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum UiOpenResult {
    Spawned { pid: u32, cmd: Vec<String> },
    Override(Object),
}

#[derive(Default)]
struct UiHandlers {
    select: Option<ScriptFn>,
    open: Option<ScriptFn>,
}

thread_local! {
    static HANDLERS: RefCell<UiHandlers> = RefCell::new(UiHandlers::default());
}

/// Install or clear (`None`) the custom `vim.ui.select` handler.
pub(crate) fn set_select_handler(handler: Option<ScriptFn>) {
    HANDLERS.with(|h| {
        h.borrow_mut().select = handler;
    });
}

/// Returns whether a custom `vim.ui.select` override is installed.
pub(crate) fn has_select_handler() -> bool {
    HANDLERS.with(|h| h.borrow().select.is_some())
}

/// Install or clear (`None`) the custom `vim.ui.open` handler.
pub(crate) fn set_open_handler(handler: Option<ScriptFn>) {
    HANDLERS.with(|h| {
        h.borrow_mut().open = handler;
    });
}

/// Returns whether a custom `vim.ui.open` override is installed.
pub(crate) fn has_open_handler() -> bool {
    HANDLERS.with(|h| h.borrow().open.is_some())
}

/// Clear all configured UI handlers.
pub(crate) fn reset_handlers() {
    HANDLERS.with(|h| {
        let mut handlers = h.borrow_mut();
        handlers.select = None;
        handlers.open = None;
    });
}

fn default_format_item(item: &Object) -> String {
    match item {
        Object::Nil => "nil".to_owned(),
        Object::Bool(b) => b.to_string(),
        Object::Int(i) => i.to_string(),
        Object::Float(f) => f.to_string(),
        Object::Str(s) => s.clone(),
        Object::Array(a) => format!("[array len={}]", a.len()),
        Object::Dict(d) => format!("{{dict len={}}}", d.len()),
        Object::Fn(f) => f.engine().label(f.id()),
    }
}

fn format_select_item(item: &Object, format_item: Option<&ScriptFn>) -> String {
    if let Some(fmt) = format_item
        && let Ok(Object::Str(s)) = fmt.call(core::slice::from_ref(item))
    {
        return s;
    }
    default_format_item(item)
}

fn call_inputlist(choices: &[String]) -> Result<i64, ScriptError> {
    let mut arena = ApiArena::new();
    let list_obj = Object::Array(choices.iter().cloned().map(Object::Str).collect());
    let args = arena.array(&[list_obj]);
    let fname = b"inputlist\0";
    let name = ApiString {
        data: fname.as_ptr().cast_mut(),
        size: fname.len() - 1,
    };
    let mut err = ApiError {
        kind: -1,
        message: ptr::null_mut(),
    };
    // SAFETY: `name` points to a valid NUL-terminated string, `args` is arena-allocated,
    // and `arena`/`err` are exclusively owned for the duration of this call.
    let result = unsafe { nvim_call_function(name, args, arena.as_mut_ptr(), &mut err) };
    if err.kind != -1 {
        let msg = if !err.message.is_null() {
            // SAFETY: `err.message` is NUL-terminated when non-null per Neovim `Error` contract.
            unsafe { CStr::from_ptr(err.message.cast()) }
                .to_string_lossy()
                .into_owned()
        } else {
            "inputlist failed".to_owned()
        };
        // SAFETY: `err` is caller-owned.
        unsafe { api_clear_error(&mut err) };
        return Err(ScriptError::new(msg));
    }
    // SAFETY: `result` is a well-formed `ApiObject` returned by `nvim_call_function`.
    match unsafe { from_api(&result) } {
        Object::Int(n) => Ok(n),
        _ => Ok(0),
    }
}

/// Rust `vim.ui.select(items, opts, on_choice)`.
///
/// When a custom handler is configured via [`set_select_handler`], invokes
/// `handler(items, opts, on_choice)` so the picker may call `on_choice`
/// synchronously or asynchronously. Otherwise falls back to Neovim's default
/// `inputlist()` prompt and calls `on_choice(item, idx_1based)` or
/// `on_choice(nil, nil)` on cancel.
pub(crate) fn select(
    items: Vec<Object>,
    opts: UiSelectOpts,
    on_choice: ScriptFn,
) -> Result<(), ScriptError> {
    let custom = HANDLERS.with(|h| h.borrow().select.clone());
    if let Some(handler) = custom {
        handler.call(&[
            Object::Array(items),
            opts.to_object(),
            Object::Fn(on_choice),
        ])?;
        return Ok(());
    }

    let prompt = opts
        .prompt
        .as_deref()
        .unwrap_or("Select one of:")
        .to_owned();
    let mut choices = Vec::with_capacity(items.len() + 1);
    choices.push(prompt);
    for (idx, item) in items.iter().enumerate() {
        let label = format_select_item(item, opts.format_item.as_ref());
        choices.push(format!("{}: {label}", idx + 1));
    }

    let choice = call_inputlist(&choices)?;
    if choice >= 1 && (choice as usize) <= items.len() {
        let chosen = items[(choice as usize) - 1].clone();
        on_choice.call(&[chosen, Object::Int(choice)])?;
    } else {
        on_choice.call(&[Object::Nil, Object::Nil])?;
    }
    Ok(())
}

/// Callback invoked by [`select_cb`] with `Some((item, idx_1based))` or `None` on cancel.
pub(crate) type SelectCallback = Box<dyn FnOnce(Option<(Object, usize)>)>;

/// Closure convenience form of [`select`] (E-12): invokes `on_choice` with
/// `Some((item, idx_1based))` or `None` on cancel, synchronously or asynchronously.
pub(crate) fn select_cb(
    items: Vec<Object>,
    opts: UiSelectOpts,
    on_choice: SelectCallback,
) -> Result<(), String> {
    let slot = std::rc::Rc::new(RefCell::new(Some(on_choice)));
    let cb = ScriptFn::from_closure(move |args| {
        let Some(f) = slot.borrow_mut().take() else {
            return Ok(Object::Nil);
        };
        let picked = match (args.first(), args.get(1)) {
            (Some(item), Some(Object::Int(idx))) if !matches!(item, Object::Nil) && *idx >= 1 => {
                Some((item.clone(), *idx as usize))
            }
            _ => None,
        };
        f(picked);
        Ok(Object::Nil)
    });
    select(items, opts, cb).map_err(|e| e.message)
}

/// Returns true if `path` contains a URI scheme (`%w+:` in Lua).
fn is_uri(path: &str) -> bool {
    let bytes = path.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        if b == b':' && i > 0 && bytes[i - 1].is_ascii_alphanumeric() {
            return true;
        }
    }
    false
}

/// Expands leading `~/` and `$VAR`/`${VAR}` in filesystem paths; leaves URIs untouched.
fn normalize_open_target(path: &str) -> String {
    if is_uri(path) {
        return path.to_owned();
    }
    let mut out = if let Some(rest) = path.strip_prefix("~/") {
        if let Ok(home) = std::env::var("HOME") {
            format!("{home}/{rest}")
        } else {
            path.to_owned()
        }
    } else if path == "~" {
        std::env::var("HOME").unwrap_or_else(|_| path.to_owned())
    } else {
        path.to_owned()
    };

    if out.contains('$') {
        out = expand_env_vars(&out);
    }
    out
}

fn expand_env_vars(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'$' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'{' {
                if let Some(rel_end) = input[i + 2..].find('}') {
                    let var_name = &input[i + 2..i + 2 + rel_end];
                    if !var_name.is_empty()
                        && let Ok(val) = std::env::var(var_name)
                    {
                        out.push_str(&val);
                        i = i + 2 + rel_end + 1;
                        continue;
                    }
                }
            } else {
                let start = i + 1;
                let mut end = start;
                while end < bytes.len()
                    && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_')
                {
                    end += 1;
                }
                if end > start
                    && let Ok(val) = std::env::var(&input[start..end])
                {
                    out.push_str(&val);
                    i = end;
                    continue;
                }
            }
        }
        let ch = input[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn is_executable_in_path(program: &str) -> bool {
    let candidate = Path::new(program);
    if candidate.is_absolute() || program.contains(std::path::MAIN_SEPARATOR) {
        return candidate.is_file();
    }
    let Some(path_var) = std::env::var_os("PATH") else {
        return false;
    };
    for dir in std::env::split_paths(&path_var) {
        let full = dir.join(program);
        if full.is_file() {
            return true;
        }
    }
    false
}

fn resolve_default_open_cmd() -> Result<Vec<String>, String> {
    if cfg!(target_os = "macos") {
        Ok(vec!["open".to_owned()])
    } else if cfg!(target_os = "windows") {
        Ok(vec![
            "cmd.exe".to_owned(),
            "/c".to_owned(),
            "start".to_owned(),
            String::new(),
        ])
    } else if is_executable_in_path("xdg-open") {
        Ok(vec!["xdg-open".to_owned()])
    } else if is_executable_in_path("wslview") {
        Ok(vec!["wslview".to_owned()])
    } else if is_executable_in_path("explorer.exe") {
        Ok(vec!["explorer.exe".to_owned()])
    } else if is_executable_in_path("lemonade") {
        Ok(vec!["lemonade".to_owned(), "open".to_owned()])
    } else {
        Err(
            "vim.ui.open: no handler found (tried: wslview, explorer.exe, xdg-open, lemonade)"
                .to_owned(),
        )
    }
}

/// Rust `vim.ui.open(path, opt)`.
///
/// When a custom handler is configured via [`set_open_handler`], invokes
/// `handler(path, opt)` and returns [`UiOpenResult::Override`]. Otherwise
/// resolves `opt.cmd` or the platform opener and spawns it detached.
pub(crate) fn open(path: &str, opt: UiOpenOpts) -> Result<UiOpenResult, String> {
    let custom = HANDLERS.with(|h| h.borrow().open.clone());
    if let Some(handler) = custom {
        return handler
            .call(&[Object::Str(path.to_owned()), opt.to_object()])
            .map(UiOpenResult::Override)
            .map_err(|e| e.message);
    }

    let target = normalize_open_target(path);
    let mut cmd = match opt.cmd {
        Some(c) if !c.is_empty() => c,
        _ => resolve_default_open_cmd()?,
    };
    cmd.push(target);

    let child = Command::new(&cmd[0])
        .args(&cmd[1..])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("vim.ui.open: failed to spawn '{}': {e}", cmd[0]))?;

    Ok(UiOpenResult::Spawned {
        pid: child.id(),
        cmd,
    })
}

/// Outcome of [`open_system`]: either a `runtime_rs::process::System` handle for
/// callers that wait/inspect exit status & stderr (such as LSP `showDocument`),
/// or the value returned by a configured `vim.ui.open` override handler.
pub(crate) enum UiOpenOutcome {
    System(crate::runtime_rs::process::System),
    Override(Object),
}

/// Spawns the configured opener via `runtime_rs::process::system` (E-12) or invokes
/// the configured `vim.ui.open` override handler (`set_open_handler`).
pub(crate) fn open_system(uri: &str, opt: UiOpenOpts) -> Result<UiOpenOutcome, String> {
    use crate::runtime_rs::process::{SystemOptions, SystemOutput, system};
    use std::ffi::OsString;

    let custom = HANDLERS.with(|h| h.borrow().open.clone());
    if let Some(handler) = custom {
        return handler
            .call(&[Object::Str(uri.to_owned()), opt.to_object()])
            .map(UiOpenOutcome::Override)
            .map_err(|e| e.message);
    }

    let target = normalize_open_target(uri);
    let mut cmd = match opt.cmd {
        Some(c) if !c.is_empty() => c,
        _ => resolve_default_open_cmd()?,
    };
    let is_xdg = cmd.first().is_some_and(|p| p == "xdg-open");
    cmd.push(target);

    let argv: Vec<OsString> = cmd.into_iter().map(OsString::from).collect();
    let options = SystemOptions {
        text: true,
        detached: true,
        stdout: if is_xdg {
            SystemOutput::Disabled
        } else {
            SystemOutput::Capture
        },
        stderr: if is_xdg {
            SystemOutput::Disabled
        } else {
            SystemOutput::Capture
        },
        ..Default::default()
    };
    system(argv, options, None)
        .map(UiOpenOutcome::System)
        .map_err(|e| format!("vim.ui.open: {e:?}"))
}

/// Convenience wrapper for LSP `showDocument` (E-12): calls [`open_system`] and,
/// when a `System` process was spawned, waits up to `timeout_ms` and returns an
/// error containing `stderr` / exit code if the opener exits non-zero.
pub(crate) fn open_and_wait(uri: &str, opt: UiOpenOpts, timeout_ms: u64) -> Result<(), String> {
    match open_system(uri, opt)? {
        UiOpenOutcome::Override(_) => Ok(()),
        UiOpenOutcome::System(sys) => match sys.wait(Some(timeout_ms)) {
            Ok(Some(done)) if done.code != 0 => {
                let stderr = done
                    .stderr
                    .as_deref()
                    .map(|b| String::from_utf8_lossy(b).trim().to_owned())
                    .filter(|s| !s.is_empty());
                Err(match stderr {
                    Some(msg) => format!("vim.ui.open exited with code {}: {msg}", done.code),
                    None => format!("vim.ui.open exited with code {}", done.code),
                })
            }
            Ok(_) => Ok(()),
            Err(e) => Err(format!("vim.ui.open wait failed: {e:?}")),
        },
    }
}

// ---------------------------------------------------------------------------
// Steel BuiltInModule `"rvim/ui"`
// ---------------------------------------------------------------------------

#[cfg(feature = "steel")]
mod steel_bindings {
    use steel::rerrs::ErrorKind;
    use steel::steel_vm::VmCore;
    use steel::steel_vm::builtin::{
        Arity, BuiltInFunctionType, BuiltInModule, NativeFunctionDefinition,
    };
    use steel::{SteelErr, SteelVal};

    use super::{
        UiOpenOpts, UiOpenResult, UiSelectOpts, open, select, set_open_handler, set_select_handler,
    };
    use crate::script::{Object, ScriptFn};

    fn is_callable(v: &SteelVal) -> bool {
        matches!(
            v,
            SteelVal::Closure(_)
                | SteelVal::FuncV(_)
                | SteelVal::MutFunc(_)
                | SteelVal::BuiltIn(_)
                | SteelVal::BoxedFunction(_)
        )
    }

    fn steel_to_script_fn(v: &SteelVal, label: &str) -> Result<ScriptFn, SteelErr> {
        if !is_callable(v) {
            return Err(SteelErr::new(
                ErrorKind::TypeMismatch,
                format!("{label}: expected callable procedure"),
            ));
        }
        let id = crate::steel::register_ref(v.clone())?;
        Ok(ScriptFn::from_steel_ref(id))
    }

    fn steel_ui_select(
        ctx: &mut VmCore<'_>,
        args: &[SteelVal],
    ) -> Option<Result<SteelVal, SteelErr>> {
        let _vm_guard = crate::steel::push_vm_core(ctx);
        Some(steel_ui_select_inner(args))
    }

    fn steel_ui_select_inner(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
        if args.len() != 3 {
            return Err(SteelErr::new(
                ErrorKind::ArityMismatch,
                "ui-select: expected 3 arguments (items, opts, on-choice)".into(),
            ));
        }
        let items_obj = crate::steel::steel_to_object(&args[0])?;
        let items = match items_obj {
            Object::Array(v) => v,
            _ => {
                return Err(SteelErr::new(
                    ErrorKind::TypeMismatch,
                    "ui-select: first argument (items) must be a list or vector".into(),
                ));
            }
        };
        let opts_obj = crate::steel::steel_to_object(&args[1])?;
        let opts = UiSelectOpts::from_object(&opts_obj);
        let on_choice = steel_to_script_fn(&args[2], "ui-select")?;
        select(items, opts, on_choice).map_err(|e| SteelErr::new(ErrorKind::Generic, e.message))?;
        Ok(SteelVal::Void)
    }

    fn steel_ui_select_set(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
        if args.len() != 1 {
            return Err(SteelErr::new(
                ErrorKind::ArityMismatch,
                "ui-select-set!: expected 1 argument (handler or #f)".into(),
            ));
        }
        match &args[0] {
            SteelVal::BoolV(false) | SteelVal::Void => {
                set_select_handler(None);
                Ok(SteelVal::Void)
            }
            v => {
                let handler = steel_to_script_fn(v, "ui-select-set!")?;
                set_select_handler(Some(handler));
                Ok(SteelVal::Void)
            }
        }
    }

    fn steel_ui_open(
        ctx: &mut VmCore<'_>,
        args: &[SteelVal],
    ) -> Option<Result<SteelVal, SteelErr>> {
        let _vm_guard = crate::steel::push_vm_core(ctx);
        Some(steel_ui_open_inner(args))
    }

    fn steel_ui_open_inner(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
        if args.is_empty() || args.len() > 2 {
            return Err(SteelErr::new(
                ErrorKind::ArityMismatch,
                "ui-open: expected 1 or 2 arguments (path [opts])".into(),
            ));
        }
        let SteelVal::StringV(path) = &args[0] else {
            return Err(SteelErr::new(
                ErrorKind::TypeMismatch,
                "ui-open: first argument (path) must be a string".into(),
            ));
        };
        let opts = if args.len() == 2 {
            UiOpenOpts::from_object(&crate::steel::steel_to_object(&args[1])?)
        } else {
            UiOpenOpts::default()
        };
        match open(path.as_str(), opts) {
            Ok(UiOpenResult::Spawned { pid, .. }) => Ok(SteelVal::IntV(pid as isize)),
            Ok(UiOpenResult::Override(obj)) => crate::steel::object_to_steel(&obj),
            Err(msg) => Err(SteelErr::new(ErrorKind::Generic, msg)),
        }
    }

    fn steel_ui_open_set(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
        if args.len() != 1 {
            return Err(SteelErr::new(
                ErrorKind::ArityMismatch,
                "ui-open-set!: expected 1 argument (handler or #f)".into(),
            ));
        }
        match &args[0] {
            SteelVal::BoolV(false) | SteelVal::Void => {
                set_open_handler(None);
                Ok(SteelVal::Void)
            }
            v => {
                let handler = steel_to_script_fn(v, "ui-open-set!")?;
                set_open_handler(Some(handler));
                Ok(SteelVal::Void)
            }
        }
    }

    pub(crate) fn build_ui_module() -> BuiltInModule {
        let mut module = BuiltInModule::new("rvim/ui");
        module.register_native_fn_definition(NativeFunctionDefinition {
            name: "ui-select",
            aliases: &["ui/select"],
            func: BuiltInFunctionType::Context(steel_ui_select),
            arity: Arity::Exact(3),
            doc: None,
            is_const: false,
            signature: None,
        });
        module.register_native_fn_definition(NativeFunctionDefinition {
            name: "ui-select-set!",
            aliases: &["ui/set-select-handler!"],
            func: BuiltInFunctionType::Reference(steel_ui_select_set),
            arity: Arity::Exact(1),
            doc: None,
            is_const: false,
            signature: None,
        });
        module.register_native_fn_definition(NativeFunctionDefinition {
            name: "ui-open",
            aliases: &["ui/open"],
            func: BuiltInFunctionType::Context(steel_ui_open),
            arity: Arity::Range(1, 2),
            doc: None,
            is_const: false,
            signature: None,
        });
        module.register_native_fn_definition(NativeFunctionDefinition {
            name: "ui-open-set!",
            aliases: &["ui/set-open-handler!"],
            func: BuiltInFunctionType::Reference(steel_ui_open_set),
            arity: Arity::Exact(1),
            doc: None,
            is_const: false,
            signature: None,
        });
        module
    }
}

#[cfg(feature = "steel")]
pub(crate) use steel_bindings::build_ui_module;

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    struct ResetGuard;
    impl Drop for ResetGuard {
        fn drop(&mut self) {
            reset_handlers();
        }
    }

    #[test]
    fn select_invokes_configured_async_handler_and_callback() {
        type PendingSelect = Option<(Vec<Object>, ScriptFn)>;
        let _guard = ResetGuard;
        let deferred_cb: Rc<RefCell<PendingSelect>> = Rc::new(RefCell::new(None));
        let deferred_capture = Rc::clone(&deferred_cb);

        set_select_handler(Some(ScriptFn::from_closure(move |args| {
            let Object::Array(items) = &args[0] else {
                return Err(ScriptError::new("expected items array"));
            };
            let Object::Fn(cb) = &args[2] else {
                return Err(ScriptError::new("expected on_choice fn"));
            };
            *deferred_capture.borrow_mut() = Some((items.clone(), cb.clone()));
            Ok(Object::Nil)
        })));
        assert!(has_select_handler());

        let picked: Rc<RefCell<Option<(Object, Object)>>> = Rc::new(RefCell::new(None));
        let picked_capture = Rc::clone(&picked);
        let on_choice = ScriptFn::from_closure(move |args| {
            *picked_capture.borrow_mut() = Some((args[0].clone(), args[1].clone()));
            Ok(Object::Nil)
        });

        let items = vec![
            Object::Str("tabs".to_owned()),
            Object::Str("spaces".to_owned()),
        ];
        select(
            items,
            UiSelectOpts {
                prompt: Some("Indent style:".to_owned()),
                kind: Some("codeaction".to_owned()),
                ..Default::default()
            },
            on_choice,
        )
        .expect("select with override should succeed");

        // Callback has not been invoked yet (async picker).
        assert!(picked.borrow().is_none());

        // Simulate async user pick of item #2 ("spaces").
        let (captured_items, cb) = deferred_cb
            .borrow_mut()
            .take()
            .expect("handler should have captured items and on_choice");
        cb.call(&[captured_items[1].clone(), Object::Int(2)])
            .expect("async on_choice should succeed");

        assert_eq!(
            *picked.borrow(),
            Some((Object::Str("spaces".to_owned()), Object::Int(2)))
        );
    }

    #[test]
    fn select_cb_forwards_1based_choice_and_cancel() {
        type PendingSelect = Option<(Vec<Object>, ScriptFn)>;
        let _guard = ResetGuard;
        let deferred: Rc<RefCell<PendingSelect>> = Rc::new(RefCell::new(None));
        let deferred_capture = Rc::clone(&deferred);

        set_select_handler(Some(ScriptFn::from_closure(move |args| {
            let Object::Array(items) = &args[0] else {
                return Err(ScriptError::new("expected items"));
            };
            let Object::Fn(cb) = &args[2] else {
                return Err(ScriptError::new("expected on_choice"));
            };
            *deferred_capture.borrow_mut() = Some((items.clone(), cb.clone()));
            Ok(Object::Nil)
        })));

        type SelectOutcome = Option<Option<(Object, usize)>>;
        let result: Rc<RefCell<SelectOutcome>> = Rc::new(RefCell::new(None));
        let result_capture = Rc::clone(&result);
        select_cb(
            vec![Object::Str("a".to_owned()), Object::Str("b".to_owned())],
            UiSelectOpts::default(),
            Box::new(move |choice| {
                *result_capture.borrow_mut() = Some(choice);
            }),
        )
        .expect("select_cb should succeed");

        let (items, cb) = deferred.borrow_mut().take().expect("captured");
        cb.call(&[items[0].clone(), Object::Int(1)])
            .expect("callback should succeed");
        assert_eq!(
            *result.borrow(),
            Some(Some((Object::Str("a".to_owned()), 1)))
        );
    }

    #[test]
    fn select_passes_prompt_kind_and_format_item_to_override() {
        let _guard = ResetGuard;
        let seen_label: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
        let seen_capture = Rc::clone(&seen_label);

        set_select_handler(Some(ScriptFn::from_closure(move |args| {
            let opts = UiSelectOpts::from_object(&args[1]);
            assert_eq!(opts.prompt.as_deref(), Some("Pick action:"));
            assert_eq!(opts.kind.as_deref(), Some("codeaction"));
            let fmt = opts.format_item.expect("format_item should be forwarded");
            let formatted = fmt.call(&[Object::Str("rename".to_owned())])?;
            if let Object::Str(s) = formatted {
                *seen_capture.borrow_mut() = Some(s);
            }
            Ok(Object::Nil)
        })));

        let fmt_fn = ScriptFn::from_closure(|args| match &args[0] {
            Object::Str(s) => Ok(Object::Str(format!("Action: {s}"))),
            _ => Ok(Object::Str("?".to_owned())),
        });
        let noop = ScriptFn::from_closure(|_| Ok(Object::Nil));

        select(
            vec![Object::Str("rename".to_owned())],
            UiSelectOpts {
                prompt: Some("Pick action:".to_owned()),
                format_item: Some(fmt_fn),
                preview_item: None,
                kind: Some("codeaction".to_owned()),
            },
            noop,
        )
        .expect("select should succeed");

        assert_eq!(seen_label.borrow().as_deref(), Some("Action: rename"));
    }

    #[test]
    fn open_invokes_configured_override_with_path_and_cmd_opts() {
        type SeenOpen = Option<(String, Option<Vec<String>>)>;
        let _guard = ResetGuard;
        let seen: Rc<RefCell<SeenOpen>> = Rc::new(RefCell::new(None));
        let seen_capture = Rc::clone(&seen);

        set_open_handler(Some(ScriptFn::from_closure(move |args| {
            let Object::Str(path) = &args[0] else {
                return Err(ScriptError::new("expected string path"));
            };
            let opts = UiOpenOpts::from_object(&args[1]);
            *seen_capture.borrow_mut() = Some((path.clone(), opts.cmd));
            Ok(Object::Bool(true))
        })));
        assert!(has_open_handler());

        let res = open(
            "https://neovim.io/",
            UiOpenOpts {
                cmd: Some(vec!["custom-open".to_owned()]),
            },
        )
        .expect("open with override should succeed");

        assert_eq!(res, UiOpenResult::Override(Object::Bool(true)));
        assert_eq!(
            *seen.borrow(),
            Some((
                "https://neovim.io/".to_owned(),
                Some(vec!["custom-open".to_owned()])
            ))
        );
    }

    #[test]
    fn open_normalize_preserves_uri_and_expands_tilde_and_env() {
        assert_eq!(
            normalize_open_target("https://example.com/~user/$HOME"),
            "https://example.com/~user/$HOME"
        );
        assert_eq!(
            normalize_open_target("file:///tmp/test.rs"),
            "file:///tmp/test.rs"
        );
        if let Ok(home) = std::env::var("HOME") {
            assert_eq!(
                normalize_open_target("~/docs/readme.md"),
                format!("{home}/docs/readme.md")
            );
            assert_eq!(
                normalize_open_target("$HOME/docs/readme.md"),
                format!("{home}/docs/readme.md")
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn open_default_cmd_override_spawns_process() {
        let _guard = ResetGuard;
        let bin = if Path::new("/usr/bin/true").is_file() {
            "/usr/bin/true"
        } else {
            "/bin/true"
        };
        let res = open(
            "https://example.com/",
            UiOpenOpts {
                cmd: Some(vec![bin.to_owned()]),
            },
        )
        .expect("spawning true should succeed");
        match res {
            UiOpenResult::Spawned { pid, cmd } => {
                assert!(pid > 0);
                assert_eq!(cmd, vec![bin.to_owned(), "https://example.com/".to_owned()]);
            }
            UiOpenResult::Override(_) => panic!("expected Spawned"),
        }
    }
}
