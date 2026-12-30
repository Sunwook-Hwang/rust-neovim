//! Provider dispatch preserves caller scope across reentrant Vimscript calls.
use super::*;
use crate::value::execution_stack::{self, Frame};
use crate::value::expression::safe_tv;
use crate::value::shared::OwnedList;
use crate::value::{ScalarSnapshot, ValueView};
use core::cell::RefCell;
use core::ffi::CStr;
use reovim_base::editor_globals::SharedCStr;
use reovim_base::heap_text::HeapText;
use reovim_features::safe_facade::TypvalRef;

/// Context of the latest provider call, restored while an RPC request the
/// provider makes runs Vimscript (`provider_caller_scope`).
#[derive(Clone)]
pub struct CallerScope {
    pub(super) script: parser::ScriptContext,
    /// The entry of the execution stack that made the call.
    pub(super) entry: Option<Frame>,
    pub(super) filename: Option<SharedCStr>,
    pub(super) pattern: Option<SharedCStr>,
    pub(super) full: bool,
    pub(super) buffer: i32,
    pub(super) call: Option<userfunc::CallRef>,
}

thread_local! {
    pub(super) static CALLER_SCOPE: RefCell<CallerScope> = const {
        RefCell::new(CallerScope {
            script: empty_script_context(),
            entry: None,
            filename: None,
            pattern: None,
            full: false,
            buffer: 0,
            call: None,
        })
    };
}

pub type ProviderHost = u8;

/// Pure Safe Rust check and prefix normalization for known Neovim provider features
/// (e.g. `"python3_compiled"` -> `Some(b"python3")`).
#[inline]
pub(crate) fn normalize_provider_feature(bytes: &[u8]) -> Option<&[u8]> {
    if !matches!(
        bytes,
        b"clipboard"
            | b"python3"
            | b"python3_compiled"
            | b"python3_dynamic"
            | b"perl"
            | b"ruby"
            | b"node"
    ) {
        return None;
    }
    let end = bytes.iter().position(|&b| b == b'_').unwrap_or(bytes.len());
    Some(&bytes[..end])
}

/// What is wrong with the provider with this name.
enum Trouble<'a> {
    NoVariable(&'a [u8]),
    /// The variable says that this function is there, which it is not.
    NoFunction(&'a [u8], &'a [u8]),
    NotFound(&'a CStr),
}

fn report(trouble: &Trouble<'_>) {
    use crate::message::{FormatArg, semsg_fmt};
    let text = |bytes: &[u8]| CString::new(bytes).unwrap_or_default();
    match trouble {
        Trouble::NoVariable(name) => {
            let name = text(name);
            semsg_fmt(
                c"provider: %s: missing required variable g:loaded_%s_provider",
                &[FormatArg::Str(&name), FormatArg::Str(&name)],
            );
        }
        Trouble::NoFunction(name, function) => {
            let (name, function) = (text(name), text(function));
            semsg_fmt(
                c"provider: %s: g:loaded_%s_provider=2 but %s is not defined",
                &[
                    FormatArg::Str(&name),
                    FormatArg::Str(&name),
                    FormatArg::Str(&function),
                ],
            );
        }
        Trouble::NotFound(name) => {
            semsg_fmt(
                c"E319: No \"%s\" provider found. Run \":checkhealth vim.provider\"",
                &[FormatArg::Str(name)],
            );
        }
    }
}

/// Whether the clipboard is the one of the screen where a key was pressed last
/// ([`reovim_base::clipboard_screens`]), and `provider#clipboard#Call()` has nothing to do.
///
/// Whoever chose a provider keeps it, and gets nothing sent twice: with `g:clipboard` (but `v:false`, which asks for
/// the default), or with `g:loaded_clipboard_provider` set by something else than the script of nvim.
pub fn screen_clipboard() -> bool {
    if reovim_base::clipboard_screens::current().is_none() {
        return false;
    }
    let mut own = Value::unknown();
    if parser::read_variable(b"g:clipboard", &mut own, false)
        && !matches!(own.view(), ValueView::Bool(0))
    {
        return false;
    }
    !parser::read_variable(b"g:loaded_clipboard_provider", &mut Value::unknown(), false)
        || crate::value::function::exists(b"provider#clipboard#Executable")
}

/// `eval_has_provider()`: whether there is a provider for `feature`. With `throw_fast` it is an error
/// to ask where no script may run.
pub fn provider_has(feature: &[u8], throw_fast: bool) -> bool {
    let Some(name) = normalize_provider_feature(feature) else {
        return false;
    };
    if throw_fast && !super::retired::hosts::nlua_is_deferred_safe() {
        crate::message::semsg_fmt(
            reovim_base::errors::E_FAST_API_DISABLED,
            &[crate::message::FormatArg::Str(c"Vimscript function")],
        );
        return false;
    }
    if name == b"clipboard" && screen_clipboard() {
        return true;
    }
    let variable = [b"g:loaded_", name, b"_provider"].concat();
    let function = || [b"provider#", name, b"#Call"].concat();
    let is_function = || crate::value::function::exists(&function());
    let mut state = Value::unknown();
    if !parser::read_variable(&variable, &mut state, false) {
        let script = [b"provider#", name, b"#bogus"].concat();
        crate::runtime::retired::c_script_autoload(&script, false);
        if !parser::read_variable(&variable, &mut state, false) {
            if is_function() && reovim_base::option_values::LOADPLUGINS.get() {
                report(&Trouble::NoVariable(name));
            }
            return false;
        }
    }
    if TypvalRef::from_ref(&state).as_number() != Some(2) {
        return false;
    }
    if !is_function() {
        report(&Trouble::NoFunction(name, &function()));
        return false;
    }
    true
}

/// `eval_call_provider()`: calls `method` of the provider `key` with `arguments`. The value is 0 when
/// there is no such provider, and unknown with `discard`.
pub fn provider_call(
    key: &CStr,
    method: Option<&CStr>,
    arguments: Option<&OwnedList>,
    discard: bool,
) -> Value {
    if !provider_has(key.to_bytes(), false) {
        report(&Trouble::NotFound(key));
        return Value::from_scalar(ScalarSnapshot::Number(0), 0);
    }
    let function = [b"provider#", key.to_bytes(), b"#Call"].concat();
    let mut args = [
        method.map(HeapText::from).into(),
        arguments.map_or(Value::empty(LIST), |list| list.clone().into()),
        Value::unknown(),
    ];
    let line = crate::value::expression::evaluator::eval_host::cursor_line();
    let mut execution = FuncExec::at_line(line);
    let saved = CALLER_SCOPE.replace(CallerScope {
        script: reovim_base::editor_globals::CURRENT_SCRIPT.get(),
        entry: execution_stack::top(),
        filename: reovim_base::editor_globals::AUTOCMD_FNAME.get(),
        pattern: reovim_base::editor_globals::AUTOCMD_MATCH.get(),
        full: reovim_base::editor_globals::autocmd_fname_full() != 0,
        buffer: reovim_base::editor_globals::autocmd_bufnr(),
        call: userfunc::current_call(),
    });
    let mut ret = Value::unknown();
    userfunc::reovim_user_save_funccal();
    reovim_base::editor_globals::set_provider_call_nesting(
        reovim_base::editor_globals::provider_call_nesting() + 1,
    );
    userfunc::call_func(&function, &mut args, 2, &mut ret, &mut execution);
    userfunc::reovim_user_restore_funccal();
    CALLER_SCOPE.set(saved);
    reovim_base::editor_globals::set_provider_call_nesting(
        reovim_base::editor_globals::provider_call_nesting() - 1,
    );
    assert!(reovim_base::editor_globals::provider_call_nesting() >= 0);
    if discard {
        safe_tv::clear_val(&mut ret);
    }
    ret
}

pub(crate) fn script_host_eval(key: &CStr, arg0: &Value, ret: &mut Value) {
    if safe_tv::is_secure() {
        return;
    }
    let Some(bytes) = TypvalRef::from_ref(arg0).as_str_bytes() else {
        safe_tv::emit_error(c"E474: Invalid argument");
        return;
    };
    let list = OwnedList::new();
    list.append_bytes(bytes);
    *ret = provider_call(key, Some(c"eval"), Some(&list), false);
}

pub fn reovim_f_py3eval(args: &mut [Value], ret: &mut Value) {
    script_host_eval(c"python3", &args[0], ret);
}

pub fn reovim_f_perleval(args: &mut [Value], ret: &mut Value) {
    script_host_eval(c"perl", &args[0], ret);
}

pub fn reovim_f_rubyeval(args: &mut [Value], ret: &mut Value) {
    script_host_eval(c"ruby", &args[0], ret);
}

#[cfg(test)]
mod provider_name_tests {
    use super::normalize_provider_feature;

    #[test]
    fn normalize_provider_feature_filters_and_strips_suffix() {
        assert_eq!(
            normalize_provider_feature(b"python3_compiled"),
            Some(&b"python3"[..])
        );
        assert_eq!(
            normalize_provider_feature(b"python3_dynamic"),
            Some(&b"python3"[..])
        );
        assert_eq!(normalize_provider_feature(b"node"), Some(&b"node"[..]));
        assert_eq!(normalize_provider_feature(b"unknown"), None);
    }
}
