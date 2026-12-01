//! Steel-mode native replacement for `upstream/neovim/runtime/filetype.lua`.
//!
//! When `rvi` starts in Steel mode (`init.scm` / `-u *.scm`), runtime sourcing of
//! `filetype.lua` is intercepted before `nlua_exec_file` and handled in pure Rust
//! using the shared `runtime_rs::filetype` registry (which also receives user
//! rules from `(filetype-add! ...)`). Both `nlua_exec_file` for `filetype.lua`
//! and `nlua_call_ref` for `BufRead`/`BufNewFile`/`StdinReadPost` stay at 0.

use core::ptr;
use std::ffi::CString;
use std::fs;
use std::path::Path;

use crate::api::autocmd::{AutocmdOptions, create_augroup, create_autocmd};
use crate::api::buffer::{
    entry_nvim_buf_del_var, entry_nvim_buf_get_lines, entry_nvim_buf_get_var,
    entry_nvim_buf_is_valid, entry_nvim_buf_line_count, entry_nvim_buf_set_var,
};
use crate::api::vim::{nvim_get_current_buf, nvim_get_var, nvim_set_var};
use crate::command::services::do_cmdline_cmd;
use crate::decoration::{ApiError, ApiObject};
use crate::regex::{Match as RegexMatch, entry_vim_regcomp, entry_vim_regexec, entry_vim_regfree};
use crate::runtime_rs::filetype::{
    BufferEffect, BufferLines, FiletypeHost, GlobalVal, steel::match_filetype_shared,
};
use crate::script::{
    NativeEvent, NativeResult, Object as ScriptObject, ScriptFn, api_object::ApiArena, native,
};

const LUA_INTERNAL_CALL: u64 = u64::MAX - 1;
const DEFAULT_FT_IGNORE_PAT: &str = r"\.\(Z\|gz\|bz2\|zip\|tgz\)$";
const REGCOMP_MAGIC: i32 = 1;

fn no_error() -> ApiError {
    ApiError {
        kind: -1,
        message: ptr::null_mut(),
    }
}

unsafe fn clear_error(err: &mut ApiError) {
    if err.kind != -1 && !err.message.is_null() {
        // SAFETY: `err.message` was allocated via `xmalloc` by the API entry point.
        unsafe { crate::allocation::xfree(err.message.cast()) };
        err.message = ptr::null_mut();
    }
}

fn api_object_to_global_val(obj: &ApiObject) -> Option<GlobalVal> {
    match obj.kind {
        // kObjectTypeBoolean
        1 => {
            // SAFETY: `obj.kind == 1` indicates `data.boolean` is active.
            Some(GlobalVal::Bool(unsafe { obj.data.boolean }))
        }
        // kObjectTypeInteger
        2 => {
            // SAFETY: `obj.kind == 2` indicates `data.integer` is active.
            Some(GlobalVal::Int(unsafe { obj.data.integer }))
        }
        // kObjectTypeString
        4 => {
            // SAFETY: `obj.kind == 4` indicates `data.string` is active.
            let s = unsafe { obj.data.string };
            if s.data.is_null() {
                return Some(GlobalVal::Str(String::new()));
            }
            // SAFETY: `s.data` points to `s.size` valid bytes in the active arena.
            let bytes = unsafe { core::slice::from_raw_parts(s.data, s.size) };
            Some(GlobalVal::Str(String::from_utf8_lossy(bytes).into_owned()))
        }
        _ => None,
    }
}

fn global_val_to_script_obj(val: &GlobalVal) -> ScriptObject {
    match val {
        GlobalVal::Str(s) => ScriptObject::Str(s.clone()),
        GlobalVal::Int(n) => ScriptObject::Int(*n),
        GlobalVal::Bool(b) => ScriptObject::Bool(*b),
    }
}

fn get_global_var(name: &str) -> Option<GlobalVal> {
    let mut arena = ApiArena::new();
    let name_obj = arena.object(&ScriptObject::Str(name.to_owned()));
    let mut err = no_error();
    // SAFETY: `name_obj` is a string in `arena`; `arena` and `err` live for the call.
    let obj = unsafe { nvim_get_var(name_obj.data.string, arena.as_mut_ptr(), &mut err) };
    if err.kind != -1 {
        // SAFETY: `err` was populated by `nvim_get_var`.
        unsafe { clear_error(&mut err) };
        return None;
    }
    api_object_to_global_val(&obj)
}

fn set_global_var(name: &str, val: &GlobalVal) {
    let mut arena = ApiArena::new();
    let name_obj = arena.object(&ScriptObject::Str(name.to_owned()));
    let val_obj = arena.object(&global_val_to_script_obj(val));
    let mut err = no_error();
    // SAFETY: `name_obj` and `val_obj` live in `arena` for the duration of `nvim_set_var`.
    unsafe { nvim_set_var(name_obj.data.string, val_obj, &mut err) };
    // SAFETY: `err` was populated by `nvim_set_var`.
    unsafe { clear_error(&mut err) };
}

fn get_buf_var(buf: i32, name: &str) -> Option<GlobalVal> {
    let mut arena = ApiArena::new();
    let name_obj = arena.object(&ScriptObject::Str(name.to_owned()));
    let mut err = no_error();
    // SAFETY: `name_obj` is a string in `arena`; `arena` and `err` live for the call.
    let obj =
        unsafe { entry_nvim_buf_get_var(buf, name_obj.data.string, arena.as_mut_ptr(), &mut err) };
    if err.kind != -1 {
        // SAFETY: `err` was populated by `entry_nvim_buf_get_var`.
        unsafe { clear_error(&mut err) };
        return None;
    }
    api_object_to_global_val(&obj)
}

fn set_buf_var(buf: i32, name: &str, val: &GlobalVal) {
    let mut arena = ApiArena::new();
    let name_obj = arena.object(&ScriptObject::Str(name.to_owned()));
    let val_obj = arena.object(&global_val_to_script_obj(val));
    let mut err = no_error();
    // SAFETY: `name_obj` and `val_obj` live in `arena` for the call.
    unsafe { entry_nvim_buf_set_var(buf, name_obj.data.string, val_obj, &mut err) };
    // SAFETY: `err` was populated by `entry_nvim_buf_set_var`.
    unsafe { clear_error(&mut err) };
}

fn del_buf_var(buf: i32, name: &str) {
    let mut arena = ApiArena::new();
    let name_obj = arena.object(&ScriptObject::Str(name.to_owned()));
    let mut err = no_error();
    // SAFETY: `name_obj` is a string in `arena` for the call.
    unsafe { entry_nvim_buf_del_var(buf, name_obj.data.string, &mut err) };
    // SAFETY: `err` was populated by `entry_nvim_buf_del_var`.
    unsafe { clear_error(&mut err) };
}

fn run_ex(cmd: &str) {
    if let Ok(cstr) = CString::new(cmd) {
        // SAFETY: `cstr` is a valid NUL-terminated Ex command executed on the main thread.
        unsafe { do_cmdline_cmd(cstr.as_ptr().cast()) };
    }
}

/// Lazy `BufferLines` view backed by `nvim_buf_line_count` / `nvim_buf_get_lines`.
struct EditorBufLines {
    buf: i32,
}

impl BufferLines for EditorBufLines {
    fn line_count(&self) -> usize {
        let mut err = no_error();
        // SAFETY: Called on the main editor thread with a validated buffer handle.
        let n = unsafe { entry_nvim_buf_line_count(self.buf, &mut err) };
        if err.kind != -1 {
            // SAFETY: `err` was populated by `entry_nvim_buf_line_count`.
            unsafe { clear_error(&mut err) };
            return 0;
        }
        usize::try_from(n).unwrap_or(0)
    }

    fn get_line(&self, lnum: isize) -> Option<String> {
        let count = self.line_count();
        if count == 0 || lnum == 0 {
            return None;
        }
        let idx = if lnum > 0 {
            let i = (lnum - 1) as usize;
            if i >= count {
                return None;
            }
            i as i64
        } else {
            let offset = lnum.unsigned_abs();
            if offset > count {
                return None;
            }
            (count - offset) as i64
        };
        let mut arena = ApiArena::new();
        let mut err = no_error();
        // SAFETY: Main thread, valid `arena` and `err`; `state` may be null for internal calls.
        let arr = unsafe {
            entry_nvim_buf_get_lines(
                LUA_INTERNAL_CALL,
                self.buf,
                idx,
                idx + 1,
                false,
                arena.as_mut_ptr(),
                ptr::null_mut(),
                &mut err,
            )
        };
        if err.kind != -1 || arr.size == 0 || arr.items.is_null() {
            // SAFETY: `err` was populated by `entry_nvim_buf_get_lines`.
            unsafe { clear_error(&mut err) };
            return None;
        }
        // SAFETY: `arr.size >= 1` and `arr.items` points into `arena`.
        let item = unsafe { &*arr.items };
        if item.kind != 4 {
            return None;
        }
        // SAFETY: `item.kind == 4` indicates `data.string` is active.
        let s = unsafe { item.data.string };
        if s.data.is_null() {
            return Some(String::new());
        }
        // SAFETY: `s.data` points to `s.size` valid bytes in `arena`.
        let bytes = unsafe { core::slice::from_raw_parts(s.data, s.size) };
        Some(String::from_utf8_lossy(bytes).into_owned())
    }
}

/// Live editor `FiletypeHost` bridging `g:*`, `b:*`, filesystem, and native Vim regex.
struct EditorFiletypeHost {
    buf: i32,
}

impl FiletypeHost for EditorFiletypeHost {
    fn get_global(&self, name: &str) -> Option<GlobalVal> {
        get_global_var(name)
    }

    fn get_buf_var(&self, name: &str) -> Option<GlobalVal> {
        get_buf_var(self.buf, name)
    }

    fn get_env(&self, name: &str) -> Option<String> {
        std::env::var(name).ok()
    }

    fn shell_option(&self) -> String {
        std::env::var("SHELL").unwrap_or_default()
    }

    fn abspath(&self, path: &str) -> String {
        let p = Path::new(path);
        if p.is_absolute() {
            path.to_owned()
        } else if let Ok(cwd) = std::env::current_dir() {
            cwd.join(p).to_string_lossy().into_owned()
        } else {
            path.to_owned()
        }
    }

    fn fs_stat_exists(&self, path: &str) -> bool {
        Path::new(path).exists()
    }

    fn is_executable(&self, path: &str) -> bool {
        Path::new(path).is_file()
    }

    fn is_readable(&self, path: &str) -> bool {
        fs::File::open(path).is_ok()
    }

    fn read_file(&self, path: &str) -> Option<Vec<String>> {
        fs::read_to_string(path)
            .ok()
            .map(|content| content.lines().map(str::to_owned).collect())
    }

    fn vim_regex_match(&self, pattern: &str, text: &str) -> bool {
        let (Ok(c_pat), Ok(c_text)) = (CString::new(pattern), CString::new(text)) else {
            return false;
        };
        // SAFETY: `c_pat` and `c_text` are NUL-terminated; `entry_vim_regcomp` returns
        // either null or a regex program freed by `entry_vim_regfree` before returning.
        unsafe {
            let prog = entry_vim_regcomp(c_pat.as_ptr().cast(), REGCOMP_MAGIC);
            if prog.is_null() {
                return false;
            }
            let mut rm = RegexMatch {
                prog,
                start: [ptr::null_mut(); 10],
                end: [ptr::null_mut(); 10],
                col: 0,
                ic: false,
            };
            let matched = entry_vim_regexec(&mut rm, c_text.as_ptr().cast(), 0);
            entry_vim_regfree(prog);
            matched
        }
    }
}

fn apply_effects(buf: i32, effects: &[BufferEffect]) {
    for effect in effects {
        match effect {
            BufferEffect::SetBufVar { name, value } => set_buf_var(buf, name, value),
            BufferEffect::UnsetBufVar { name } => del_buf_var(buf, name),
            BufferEffect::CallModula2SetDialect { dialect, extension } => {
                let d = dialect.replace('\'', "''");
                let e = extension.replace('\'', "''");
                run_ex(&format!(
                    "silent! call dist#ft#Modula2SetDialect('{d}', '{e}')"
                ));
            }
        }
    }
}

fn format_setf_cmd(ft: &str, is_fallback: bool) -> String {
    if is_fallback {
        format!("setf FALLBACK {ft}")
    } else {
        format!("setf {ft}")
    }
}

fn handle_filetype_event(ev: &NativeEvent<'_>) -> NativeResult {
    let NativeEvent::Autocmd(ac) = ev else {
        return NativeResult::Value(ScriptObject::Nil);
    };
    let buf = ac.buf;
    // SAFETY: Called on the main editor thread during autocmd dispatch.
    if !unsafe { entry_nvim_buf_is_valid(buf) } {
        return NativeResult::Value(ScriptObject::Nil);
    }
    let lines = EditorBufLines { buf };
    let host = EditorFiletypeHost { buf };
    let filename = (!ac.file.is_empty()).then_some(ac.file.as_str());
    if let Some(matched) = match_filetype_shared(filename, Some(&lines), &host) {
        apply_effects(buf, &matched.effects);
        // SAFETY: Called on the main editor thread.
        let cur = unsafe { nvim_get_current_buf() };
        if cur == buf {
            run_ex(&format_setf_cmd(&matched.filetype, matched.is_fallback));
        } else {
            let ft_esc = matched.filetype.replace('\'', "''");
            if matched.is_fallback {
                run_ex(&format!(
                    "if empty(getbufvar({buf}, '&filetype')) | call nvim_set_option_value('filetype', '{ft_esc}', {{'buf': {buf}}}) | endif"
                ));
            } else {
                run_ex(&format!(
                    "call nvim_set_option_value('filetype', '{ft_esc}', {{'buf': {buf}}})"
                ));
            }
        }
    }
    NativeResult::Value(ScriptObject::Nil)
}

fn is_filetype_lua_path(path: &[u8]) -> bool {
    if path == b"filetype.lua" {
        return true;
    }
    if !(path.ends_with(b"/filetype.lua") || path.ends_with(b"\\filetype.lua")) {
        return false;
    }
    // Never intercept `lua/vim/filetype.lua` or user Lua modules under `lua/`.
    !path
        .split(|&b| b == b'/' || b == b'\\')
        .any(|seg| seg.eq_ignore_ascii_case(b"lua"))
}

/// Install the native Rust `filetypedetect` augroup and autocmds (exact Steel-mode
/// replacement for `upstream/neovim/runtime/filetype.lua`, with zero Lua calls).
pub(crate) fn bootstrap_filetype_detect() {
    if get_global_var("did_load_filetypes").is_some_and(|v| v.is_truthy()) {
        return;
    }
    set_global_var("did_load_filetypes", &GlobalVal::Int(1));
    let _ = create_augroup("filetypedetect", false);

    let detect_cb = native::register(handle_filetype_event);
    let _ = create_autocmd(
        &["BufRead", "BufNewFile", "StdinReadPost"],
        AutocmdOptions {
            group: Some(ScriptObject::Str("filetypedetect".to_owned())),
            pattern: &[],
            buffer: None,
            desc: None,
            once: false,
            nested: false,
        },
        ScriptFn::native(detect_cb),
    );

    let scripts_buf_cb = native::register(|_ev: &NativeEvent<'_>| {
        run_ex(
            "if !did_filetype() && expand('<amatch>') !~ g:ft_ignore_pat | runtime! scripts.vim | endif",
        );
        NativeResult::Value(ScriptObject::Nil)
    });
    let _ = create_autocmd(
        &["BufRead", "BufNewFile"],
        AutocmdOptions {
            group: Some(ScriptObject::Str("filetypedetect".to_owned())),
            pattern: &[],
            buffer: None,
            desc: None,
            once: false,
            nested: false,
        },
        ScriptFn::native(scripts_buf_cb),
    );

    let scripts_stdin_cb = native::register(|_ev: &NativeEvent<'_>| {
        run_ex("if !did_filetype() | runtime! scripts.vim | endif");
        NativeResult::Value(ScriptObject::Nil)
    });
    let _ = create_autocmd(
        &["StdinReadPost"],
        AutocmdOptions {
            group: Some(ScriptObject::Str("filetypedetect".to_owned())),
            pattern: &[],
            buffer: None,
            desc: None,
            once: false,
            nested: false,
        },
        ScriptFn::native(scripts_stdin_cb),
    );

    if get_global_var("ft_ignore_pat").is_none() {
        set_global_var(
            "ft_ignore_pat",
            &GlobalVal::Str(DEFAULT_FT_IGNORE_PAT.to_owned()),
        );
    }

    run_ex("augroup filetypedetect");
    run_ex("runtime! ftdetect/*.vim");
    run_ex("augroup END");
}

/// In Steel startup mode, intercept `runtime/filetype.lua` before `nlua_exec_file`
/// and install the native Rust `filetypedetect` autocmds instead.
pub(crate) fn intercept_runtime_filetype_lua(path: &[u8]) -> bool {
    if !crate::runtime::steel_loader::is_steel_startup_mode() {
        return false;
    }
    if !is_filetype_lua_path(path) {
        return false;
    }
    bootstrap_filetype_detect();
    true
}

/// Properties `$VIMRUNTIME/lua/editorconfig.lua` defines; its syntax file lists them as keywords.
const EDITORCONFIG_PROPERTIES: &str = "charset end_of_line indent_size indent_style insert_final_newline \
max_line_length root spelling_language tab_width trim_trailing_whitespace";

fn is_runtime_editorconfig_syntax(path: &[u8]) -> bool {
    // Sourced paths may be resolved through symlinks, so also accept the upstream
    // `runtime/` layout, as `steel_loader::is_steel_replaced_runtime_plugin_bytes` does.
    path.ends_with(b"/runtime/syntax/editorconfig.vim")
        || std::env::var_os("VIMRUNTIME").is_some_and(|root| {
            std::path::Path::new(&root)
                .join("syntax/editorconfig.vim")
                .as_os_str()
                .as_encoded_bytes()
                == path
        })
}

/// In Steel startup mode, run upstream `syntax/editorconfig.vim` natively: its
/// `lua<<` block only turns `require('editorconfig').properties` into keywords.
pub(crate) fn intercept_runtime_vim_script(path: &[u8]) -> bool {
    if !crate::runtime::steel_loader::is_steel_startup_mode()
        || !is_runtime_editorconfig_syntax(path)
    {
        return false;
    }
    for cmd in [
        "runtime! syntax/dosini.vim",
        "unlet! b:current_syntax",
        r#"syntax match editorconfigUnknownProperty "^\s*\zs[a-zA-Z0-9_-]\+\ze\s*=""#,
        "syntax keyword editorconfigProperty root",
        &format!("syntax keyword editorconfigProperty {EDITORCONFIG_PROPERTIES}"),
        "hi def link editorconfigProperty dosiniLabel",
        "let b:current_syntax = 'editorconfig'",
    ] {
        run_ex(cmd);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filetype_lua_path_matcher() {
        assert!(is_filetype_lua_path(b"/opt/nvim/runtime/filetype.lua"));
        assert!(is_filetype_lua_path(b"filetype.lua"));
        assert!(!is_filetype_lua_path(b"/opt/nvim/runtime/filetype.vim"));
        assert!(!is_filetype_lua_path(
            b"/opt/nvim/runtime/lua/vim/filetype.lua"
        ));
    }

    #[test]
    fn setf_command_formatting() {
        assert_eq!(format_setf_cmd("rust", false), "setf rust");
        assert_eq!(format_setf_cmd("conf", true), "setf FALLBACK conf");
    }
}
