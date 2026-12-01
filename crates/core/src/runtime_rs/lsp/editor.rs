//! Editor and main-loop operations for the native LSP client.

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;

use crate::api::autocmd::{self, AutocmdOptions};
use crate::runtime_rs::uv;
use crate::script::native::{self, BufUpdateEvent, NativeAttach, NativeEvent, NativeResult};
use crate::script::{Object, ScriptFn};

use super::api;
use super::convert::json_to_object;
use super::json::Json;
use super::state::{self, Bufnr, CancelTimer, Choose, EditorPort, FormatChoice, LogLevel};
use super::transport_uv::UvSpawner;

const ENABLE_GROUP: &str = "nvim.lsp.enable";

#[derive(Default)]
struct RealEditor {
    enable_autocmd: Cell<Option<i64>>,
}

pub(crate) fn install() {
    let editor = Rc::new(RealEditor::default());
    state::install(editor.clone(), Rc::new(UvSpawner));
    if let Err(err) = create_autocmd(
        "VimLeavePre",
        AutocmdOptions {
            desc: Some("vim.lsp: exit handler"),
            ..Default::default()
        },
        |_| state::shutdown(),
    ) {
        editor.echo_err(&err);
    }
}

fn option(buf: Bufnr, name: &str) -> Object {
    api::buf_option(i64::from(buf.0), name).unwrap_or(Object::Nil)
}

fn string(v: Object) -> String {
    match v {
        Object::Str(s) => s,
        _ => String::new(),
    }
}

/// Reads 0-based `[start, end)` lines directly from `memline`, bypassing
/// `reovim_api_dispatch_native` and `ApiArena`/`Object::Array` boxing.
#[cfg(not(test))]
pub(crate) fn read_memline_range(buf: Bufnr, start: usize, end: usize) -> Option<Vec<String>> {
    let mut out = Vec::with_capacity(end.saturating_sub(start).min(1 << 16));
    visit_memline(buf, start, end, &mut |line| out.push(line.to_owned()))?;
    Some(out)
}

/// The whole buffer as one string, lines joined by `sep`, read straight from memline.
#[cfg(not(test))]
pub(super) fn read_memline_text(buf: Bufnr, sep: &str) -> Option<String> {
    let mut text = String::new();
    let mut first = true;
    visit_memline(buf, 0, usize::MAX, &mut |line| {
        if !first {
            text.push_str(sep);
        }
        first = false;
        text.push_str(line);
    })?;
    Some(text)
}

/// Calls `f` with each 0-based line in `[start, end)` as `nvim_buf_get_lines` would
/// return it (NL stored for NUL mapped back), borrowing memline when it is valid UTF-8.
#[cfg(not(test))]
fn visit_memline(buf: Bufnr, start: usize, end: usize, f: &mut dyn FnMut(&str)) -> Option<()> {
    use core::ffi::c_void;
    use core::ptr;

    if start >= end {
        return Some(());
    }
    let mut err = crate::decoration::ApiError {
        kind: -1,
        message: ptr::null_mut(),
    };
    // SAFETY: `reovim_api_helpers_host` and `reovim_memline_host` are process-lifetime
    // editor hosts and we run on the editor main thread.
    unsafe {
        let b = crate::api::helpers::reovim_api_find_buffer_by_handle(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            buf.0,
            (&raw mut err).cast(),
        );
        if b.is_null() {
            return None;
        }
        let memfile = b
            .byte_add(crate::value::window::BUFFER_MEMFILE)
            .cast::<*mut c_void>()
            .read();
        if memfile.is_null() {
            return None;
        }
        let line_count = b
            .byte_add(crate::api::helpers::BUFFER_LINES)
            .cast::<i32>()
            .read()
            .max(0) as usize;
        let lo = start.min(line_count);
        let hi = end.min(line_count);
        let ml_host = crate::api::helpers::helpers_hf::storage();
        for idx in lo..hi {
            let lnum = idx as i32 + 1;
            let ptr = crate::storage::memline::reovim_ml_get_buf(b, lnum, ml_host);
            let len =
                crate::storage::memline::reovim_ml_get_length(b, lnum, ml_host).max(0) as usize;
            if ptr.is_null() || len == 0 {
                f("");
                continue;
            }
            let raw = core::slice::from_raw_parts(ptr, len);
            if raw.contains(&b'\n') {
                let mut owned = Vec::with_capacity(len);
                let mut seen_nul = false;
                for &byte in raw {
                    if byte == 0 {
                        seen_nul = true;
                        owned.push(0);
                    } else if !seen_nul && byte == b'\n' {
                        owned.push(0);
                    } else {
                        owned.push(byte);
                    }
                }
                f(&String::from_utf8_lossy(&owned));
            } else {
                f(&String::from_utf8_lossy(raw));
            }
        }
        Some(())
    }
}

fn augroup(name: &str, clear: bool) -> Result<Object, String> {
    api::call(
        "nvim_create_augroup",
        &[
            Object::Str(name.into()),
            Object::Dict(vec![("clear".into(), Object::Bool(clear))]),
        ],
    )
}

fn create_autocmd(event: &str, opts: AutocmdOptions<'_>, f: fn(Bufnr)) -> Result<i64, String> {
    let callback = native::register(move |event| {
        if let NativeEvent::Autocmd(event) = event {
            f(Bufnr(event.buf));
        }
        NativeResult::Keep
    });
    autocmd::create_autocmd(&[event], opts, ScriptFn::native(callback))
}

impl EditorPort for RealEditor {
    fn current_buf(&self) -> Bufnr {
        Bufnr(api::current_buf() as i32)
    }

    fn buf_is_valid(&self, buf: Bufnr) -> bool {
        api::buf::is_valid(buf.0.into())
    }

    fn buf_is_loaded(&self, buf: Bufnr) -> bool {
        api::buf::is_loaded(buf.0.into())
    }

    fn buf_name(&self, buf: Bufnr) -> String {
        api::buf::name(buf.0.into())
    }

    fn buf_lines(&self, buf: Bufnr) -> Vec<String> {
        #[cfg(not(test))]
        {
            read_memline_range(buf, 0, usize::MAX).unwrap_or_default()
        }
        #[cfg(test)]
        {
            api::buf_lines(buf.0.into(), 0, -1).unwrap_or_default()
        }
    }

    fn buf_lines_range(&self, buf: Bufnr, start: usize, end: usize) -> Vec<String> {
        if start >= end {
            return Vec::new();
        }
        #[cfg(not(test))]
        {
            read_memline_range(buf, start, end).unwrap_or_default()
        }
        #[cfg(test)]
        {
            api::buf_lines(buf.0.into(), start as i64, end as i64).unwrap_or_default()
        }
    }

    fn buf_line(&self, buf: Bufnr, line_0based: usize) -> Option<String> {
        #[cfg(not(test))]
        {
            read_memline_range(buf, line_0based, line_0based.saturating_add(1))?.pop()
        }
        #[cfg(test)]
        {
            api::buf_lines(buf.0.into(), line_0based as i64, line_0based as i64 + 1)
                .ok()
                .and_then(|mut v| v.pop())
        }
    }

    fn visit_buf_lines(&self, buf: Bufnr, lines_0based: &[u32], visit: &mut dyn FnMut(u32, &[u8])) {
        if lines_0based.is_empty() {
            return;
        }
        #[cfg(not(test))]
        {
            use core::ffi::c_void;
            use core::ptr;

            let mut err = crate::decoration::ApiError {
                kind: -1,
                message: ptr::null_mut(),
            };
            // SAFETY: process-lifetime API/memline hosts on the editor main thread;
            // `b` and `memfile` are verified non-null and `idx < line_count`.
            unsafe {
                let b = crate::api::helpers::reovim_api_find_buffer_by_handle(
                    &raw const crate::api::helpers::reovim_api_helpers_host,
                    buf.0,
                    (&raw mut err).cast(),
                );
                if b.is_null() {
                    return;
                }
                let memfile = b
                    .byte_add(crate::value::window::BUFFER_MEMFILE)
                    .cast::<*mut c_void>()
                    .read();
                if memfile.is_null() {
                    return;
                }
                let line_count = b
                    .byte_add(crate::api::helpers::BUFFER_LINES)
                    .cast::<i32>()
                    .read()
                    .max(0) as usize;
                let ml_host = crate::api::helpers::helpers_hf::storage();
                for &lnum0 in lines_0based {
                    let idx = lnum0 as usize;
                    if idx >= line_count {
                        break;
                    }
                    let lnum = idx as i32 + 1;
                    let ptr = crate::storage::memline::reovim_ml_get_buf(b, lnum, ml_host);
                    let len = crate::storage::memline::reovim_ml_get_length(b, lnum, ml_host).max(0)
                        as usize;
                    let slice = if ptr.is_null() || len == 0 {
                        &[][..]
                    } else {
                        core::slice::from_raw_parts(ptr, len)
                    };
                    visit(lnum0, slice);
                }
            }
        }
        #[cfg(test)]
        {
            for &lnum in lines_0based {
                if let Some(line) = self.buf_line(buf, lnum as usize) {
                    visit(lnum, line.as_bytes());
                }
            }
        }
    }

    fn filetype(&self, buf: Bufnr) -> String {
        string(option(buf, "filetype"))
    }

    fn buftype(&self, buf: Bufnr) -> String {
        string(option(buf, "buftype"))
    }

    fn line_ending(&self, buf: Bufnr) -> &'static str {
        api::buf::line_ending(buf.0.into())
    }

    fn eol(&self, buf: Bufnr) -> bool {
        api::buf::eol(buf.0.into())
    }

    fn buf_option_is_empty_or_default(&self, buf: Bufnr, name: &str) -> bool {
        if string(option(buf, name)).is_empty() {
            return true;
        }
        let info = api::call(
            "nvim_get_option_info2",
            &[
                Object::Str(name.into()),
                Object::Dict(vec![("buf".into(), Object::Int(buf.0.into()))]),
            ],
        );
        let sid = match info {
            Ok(Object::Dict(entries)) => {
                entries
                    .into_iter()
                    .find_map(|(k, v)| match (k.as_str(), v) {
                        ("last_set_sid", Object::Int(n)) => Some(n),
                        _ => None,
                    })
            }
            _ => None,
        };
        let Some(sid) = sid else {
            return false;
        };
        let scripts = api::call_function(
            "getscriptinfo",
            vec![Object::Dict(vec![("sid".into(), Object::Int(sid))])],
        );
        let script_name = match scripts {
            Ok(Object::Array(mut items)) if items.len() == 1 => match items.pop() {
                Some(Object::Dict(entries)) => {
                    entries
                        .into_iter()
                        .find_map(|(k, v)| match (k.as_str(), v) {
                            ("name", Object::Str(s)) => Some(s),
                            _ => None,
                        })
                }
                _ => None,
            },
            _ => None,
        };
        let Some(script_name) = script_name else {
            return false;
        };
        let vimruntime = resolve_vimruntime(std::env::var("VIMRUNTIME").ok(), || {
            string(
                api::call_function("expand", vec![Object::Str("$VIMRUNTIME".into())])
                    .unwrap_or(Object::Nil),
            )
        });
        !vimruntime.is_empty() && script_name.starts_with(&vimruntime)
    }

    fn set_buf_option_str(&self, buf: Bufnr, name: &str, value: &str) {
        let _ = api::call(
            "nvim_set_option_value",
            &[
                Object::Str(name.into()),
                Object::Str(value.into()),
                Object::Dict(vec![("buf".into(), Object::Int(buf.0.into()))]),
            ],
        );
    }

    fn set_buf_keymap_if_unmapped(&self, buf: Bufnr, mode: &str, lhs: &str, rhs: &str, desc: &str) {
        self.set_buf_keymaps_if_unmapped(buf, &[(mode, lhs, rhs, desc)]);
    }

    fn set_buf_keymaps_if_unmapped(&self, buf: Bufnr, entries: &[(&str, &str, &str, &str)]) {
        let mut existing_by_mode: Vec<(&str, Vec<String>)> = Vec::new();
        for &(mode, lhs, rhs, desc) in entries {
            let mapped = if let Some((_, list)) = existing_by_mode.iter().find(|(m, _)| *m == mode)
            {
                list.iter().any(|s| s == lhs)
            } else {
                let mut list = Vec::new();
                if let Ok(Object::Array(maps)) = api::call(
                    "nvim_buf_get_keymap",
                    &[Object::Int(buf.0.into()), Object::Str(mode.into())],
                ) {
                    for m in maps {
                        if let Object::Dict(entries) = m {
                            for (k, v) in entries {
                                if k == "lhs"
                                    && let Object::Str(s) = v
                                {
                                    list.push(s);
                                    break;
                                }
                            }
                        }
                    }
                }
                let found = list.iter().any(|s| s == lhs);
                existing_by_mode.push((mode, list));
                found
            };
            if mapped {
                continue;
            }
            let _ = api::call(
                "nvim_buf_set_keymap",
                &[
                    Object::Int(buf.0.into()),
                    Object::Str(mode.into()),
                    Object::Str(lhs.into()),
                    Object::Str(rhs.into()),
                    Object::Dict(vec![
                        ("desc".into(), Object::Str(desc.into())),
                        ("noremap".into(), Object::Bool(true)),
                        ("silent".into(), Object::Bool(true)),
                    ]),
                ],
            );
        }
    }

    fn cwd(&self) -> PathBuf {
        string(api::call_function("getcwd", vec![]).unwrap_or(Object::Nil)).into()
    }

    fn executable(&self, command: &str) -> bool {
        api::executable(command)
    }

    fn stdpath_log(&self) -> String {
        string(
            api::call_function("stdpath", vec![Object::Str("log".into())]).unwrap_or(Object::Nil),
        )
    }

    fn has_autocmds(&self, event: &str) -> bool {
        crate::autocmd::retired::EVENT_NAMES
            .iter()
            .find(|e| {
                // SAFETY: `EVENT_NAMES` entries point at static C strings of `length` bytes.
                let name = unsafe { core::slice::from_raw_parts(e.name, e.length) };
                name == event.as_bytes()
            })
            // SAFETY: main thread; `has_event` reads the autocmd table for a valid event id.
            .is_none_or(|e| unsafe { crate::autocmd::dispatch::direct::has_event(e.event.abs()) })
    }

    fn buf_text(&self, buf: Bufnr, line_ending: &str) -> String {
        #[cfg(not(test))]
        {
            read_memline_text(buf, line_ending).unwrap_or_default()
        }
        #[cfg(test)]
        {
            self.buf_lines(buf).join(line_ending)
        }
    }

    fn exec_autocmds(&self, event: &str, buf: Option<Bufnr>, data: Json) {
        let _ = autocmd::exec_autocmds(event, buf.map(|b| b.0), None, json_to_object(&data));
    }

    fn exec_autocmds_pattern(&self, event: &str, pattern: Option<&str>, data: Json) {
        let _ = autocmd::exec_autocmds(event, None, pattern, json_to_object(&data));
    }

    fn create_namespace(&self, name: &str) -> u32 {
        api::int_of("nvim_create_namespace", &[Object::Str(name.into())]).unwrap_or_default() as u32
    }

    fn notify(&self, msg: &str, level: Option<LogLevel>) {
        api::notify(msg, level.unwrap_or(LogLevel::Info) as i64);
    }

    fn in_fast_event(&self) -> bool {
        !crate::script::is_deferred_safe()
    }

    fn echo_err(&self, msg: &str) {
        let _ = api::call(
            "nvim_echo",
            &[
                Object::Array(vec![Object::Array(vec![Object::Str(msg.into())])]),
                Object::Bool(true),
                Object::Dict(vec![("err".into(), Object::Bool(true))]),
            ],
        );
        self.redraw();
    }

    fn select(
        &self,
        items: Vec<Object>,
        prompt: &str,
        kind: &str,
        format: FormatChoice,
        on_choice: Choose,
    ) -> Result<(), String> {
        #[cfg(not(test))]
        {
            let opts = crate::runtime_rs::ui::UiSelectOpts {
                prompt: Some(prompt.to_owned()),
                kind: Some(kind.to_owned()),
                format_item: Some(ScriptFn::from_closure(move |args| {
                    let label = args.first().map_or_else(String::new, |item| format(item));
                    Ok(Object::Str(label))
                })),
                ..Default::default()
            };
            crate::runtime_rs::ui::select_cb(items, opts, on_choice)
        }
        #[cfg(test)]
        {
            let _ = (items, prompt, kind, format, on_choice);
            Err("vim.ui.select requires a running editor".into())
        }
    }

    fn open_external(&self, uri: &str) -> Result<(), Option<String>> {
        #[cfg(not(test))]
        {
            use crate::runtime_rs::ui::{UiOpenOutcome, open_system};
            let system = match open_system(uri, Default::default()).map_err(Some)? {
                UiOpenOutcome::System(system) => system,
                UiOpenOutcome::Override(value) if value.is_truthy() => return Ok(()),
                UiOpenOutcome::Override(_) => return Err(None),
            };
            let complete = system
                .wait(Some(2000))
                .map_err(|err| Some(super::transport_uv::uv_err_text(err)))?
                .ok_or(None)?;
            if complete.code == 0 {
                Ok(())
            } else {
                Err(complete
                    .stderr
                    .map(|stderr| String::from_utf8_lossy(&stderr).into_owned()))
            }
        }
        #[cfg(test)]
        {
            let _ = uri;
            Err(None)
        }
    }

    fn redraw(&self) {
        let _ = api::command("redraw");
    }

    fn schedule(&self, f: Box<dyn FnOnce()>) {
        let _ = uv::schedule(f);
    }

    fn defer(&self, ms: u64, f: Box<dyn FnOnce()>) {
        let _ = self.start_timer(ms, f);
    }

    fn set_enable_autocmd(&self, on: bool) {
        let result = match (on, self.enable_autocmd.get()) {
            (true, None) => augroup(ENABLE_GROUP, true).and_then(|group| {
                let id = create_autocmd(
                    "FileType",
                    AutocmdOptions {
                        group: Some(group),
                        ..Default::default()
                    },
                    state::on_filetype,
                )?;
                self.enable_autocmd.set(Some(id));
                Ok(())
            }),
            (false, Some(id)) => {
                self.enable_autocmd.set(None);
                api::call("nvim_del_autocmd", &[Object::Int(id)]).map(drop)
            }
            _ => Ok(()),
        };
        if let Err(err) = result {
            self.echo_err(&err);
        }
    }

    fn redo_filetype_autocmds(&self) {
        let entered = api::int_of("nvim_get_vvar", &[Object::Str("vim_did_enter".into())]) == Ok(1);
        let filetype = api::call_function("did_filetype", vec![]).is_ok_and(|v| api::int(&v) == 1);
        if entered || filetype {
            let _ = api::command("doautoall nvim.lsp.enable FileType");
        }
    }

    fn attach_buffer(&self, buf: Bufnr) {
        let result = augroup(&format!("nvim.lsp.b_{}_save", buf.0), true).and_then(|group| {
            for (event, f) in [
                ("BufWritePre", state::on_buf_write_pre as fn(Bufnr)),
                ("BufWritePost", state::on_buf_write_post),
            ] {
                create_autocmd(
                    event,
                    AutocmdOptions {
                        group: Some(group.clone()),
                        buffer: Some(buf.0),
                        ..Default::default()
                    },
                    f,
                )?;
            }
            Ok(())
        });
        if let Err(err) = result {
            self.echo_err(&err);
        }

        let callback = native::register(move |event| {
            match event {
                NativeEvent::Buf(BufUpdateEvent::Lines {
                    changedtick: Some(tick),
                    first,
                    last_old,
                    last_new,
                    ..
                }) => {
                    if state::on_lines(buf, *tick, *first, *last_old, *last_new) {
                        return NativeResult::Detach;
                    }
                }
                NativeEvent::Buf(BufUpdateEvent::Reload { .. }) => state::on_reload(buf),
                NativeEvent::Buf(BufUpdateEvent::Detach { .. }) => state::on_buf_detach(buf),
                _ => {}
            }
            NativeResult::Keep
        });
        native::buf_attach_native(
            buf.0,
            NativeAttach {
                lines: true,
                reload: true,
                detach: true,
                utf_sizes: true,
                ..Default::default()
            },
            callback,
        );
    }

    fn attach_pull_diagnostics(&self, buf: Bufnr) -> Result<(), String> {
        use super::diagnostics;
        let group = augroup("nvim.lsp.diagnostic", false)?;
        let autocmd = native::register(move |event| {
            if let NativeEvent::Autocmd(event) = event {
                if event.event == "LspNotify" {
                    if let Err(err) = diagnostics::notify(buf, &event.data) {
                        state::editor().echo_err(&err);
                    }
                } else {
                    diagnostics::detach(buf, &event.data);
                }
            }
            NativeResult::Keep
        });
        autocmd::create_autocmd(
            &["LspNotify", "LspDetach"],
            AutocmdOptions {
                group: Some(group),
                buffer: Some(buf.0),
                ..Default::default()
            },
            ScriptFn::native(autocmd),
        )?;
        let listener = native::register(move |event| {
            match event {
                NativeEvent::Buf(BufUpdateEvent::Reload { .. }) => {
                    if let Err(err) = diagnostics::reload(buf) {
                        state::editor().echo_err(&err);
                    }
                }
                NativeEvent::Buf(BufUpdateEvent::Detach { .. }) => diagnostics::disable(buf),
                _ => {}
            }
            NativeResult::Keep
        });
        native::buf_attach_native(
            buf.0,
            NativeAttach {
                reload: true,
                detach: true,
                ..Default::default()
            },
            listener,
        );
        Ok(())
    }

    fn start_timer(&self, ms: u64, f: Box<dyn FnOnce()>) -> CancelTimer {
        match uv::timer_once(ms, move || {
            let _ = uv::schedule(f);
        }) {
            Ok(timer) => Box::new(move || uv::timer::timer_close(timer)),
            Err(err) => {
                self.echo_err(&super::transport_uv::uv_err_text(err));
                Box::new(|| {})
            }
        }
    }

    fn wait(&self, ms: u64, interval: u64, cond: &mut dyn FnMut() -> bool) -> Result<bool, i32> {
        #[cfg(not(test))]
        {
            crate::runtime_rs::wait::wait(ms, interval, cond)
        }
        #[cfg(test)]
        {
            let _ = (ms, interval, cond);
            Err(-3)
        }
    }
}

fn resolve_vimruntime(env_val: Option<String>, fallback: impl FnOnce() -> String) -> String {
    env_val.filter(|v| !v.is_empty()).unwrap_or_else(fallback)
}

#[cfg(test)]
mod tests {
    use super::resolve_vimruntime;

    #[test]
    fn empty_vimruntime_env_falls_back_like_unset() {
        assert_eq!(
            resolve_vimruntime(Some(String::new()), || "/fallback/runtime".into()),
            "/fallback/runtime"
        );
        assert_eq!(
            resolve_vimruntime(None, || "/fallback/runtime".into()),
            "/fallback/runtime"
        );
        assert_eq!(
            resolve_vimruntime(Some("/env/runtime".into()), || {
                panic!("non-empty VIMRUNTIME should not call fallback")
            }),
            "/env/runtime"
        );
    }
}
