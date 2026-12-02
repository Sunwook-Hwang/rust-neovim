//! Shared plumbing for buffer-scoped LSP features (`vim.lsp.inlay_hint`,
//! `vim.lsp.codelens`, `vim.lsp.document_color`, ...).
//!
//! A feature module keeps its own per-buffer state and calls these helpers for the parts
//! every upstream feature does the same way:
//!
//! - [`clients`]: the clients attached to a buffer that support the feature's method
//!   (`vim.lsp.get_clients({ bufnr, id, method })`).
//! - [`request`]: send the method for one buffer. The handler gets the buffer version
//!   captured at send time (upstream `ctx.version`); [`is_current`] tells a stale reply
//!   from a current one.
//! - [`text_document`] / [`line_range`]: `util.make_text_document_params` and
//!   `util._make_line_range_params`.
//! - [`on_notify`]: refresh on change. One global `LspNotify` autocmd fans
//!   `textDocument/didOpen` / `didChange` / `didClose` out to every registered listener,
//!   as each upstream feature's own `LspNotify` autocmd does.
//! - [`namespace`]: an extmark namespace with an `on_win` decoration-provider callback,
//!   for features that draw lazily (upstream `nvim_set_decoration_provider`).
//! - [`on_lines`]: `nvim_buf_attach(buf, false, { on_lines, on_reload })` for features that
//!   react to edits directly (upstream codelens), not to `didChange`.
//! - [`clear`], [`redraw`], [`buf_lines`], [`byte_col`]: extmark and position helpers.
//!
//! A feature also hooks [`super::state_attach::on_detach`] for `LspDetach` cleanup and,
//! if the server can ask for a refresh, adds its `workspace/*/refresh` handler to
//! [`super::handlers::default_handler`].

use std::cell::RefCell;
use std::rc::Rc;

use crate::api::autocmd::{self, AutocmdOptions};
use crate::script::native::{self, BufUpdateEvent, NativeAttach, NativeEvent, NativeResult};
use crate::script::{Object, ScriptError, ScriptFn};

use super::client::{HandlerContext, HandlerOutcome};
use super::json::Json;
use super::position::byte_index_lax;
use super::rpc::ResponseError;
use super::state::{self, Bufnr, ClientFilter};
use super::{ClientId, OffsetEncoding, api, convert, log};

/// Listener for [`on_notify`]: `(buffer, client, method)`.
pub type NotifyListener = fn(Bufnr, ClientId, &str);

/// Reply handler for [`request`]: `(client, buffer, version at send, error, result)`.
pub type ReplyHandler = dyn Fn(ClientId, Bufnr, i64, Option<&ResponseError>, Option<&Json>);

#[derive(Default)]
struct Notify {
    autocmd: Option<i64>,
    listeners: Vec<NotifyListener>,
}

thread_local! {
    static NOTIFY: RefCell<Notify> = RefCell::default();
}

/// `vim.lsp.get_clients({ bufnr = buf, id = id, method = method })`, in id order.
pub fn clients(buf: Bufnr, method: &str, id: Option<ClientId>) -> Vec<ClientId> {
    state::get_clients(&ClientFilter {
        id,
        bufnr: Some(buf),
        method: Some(method.to_owned()),
        ..Default::default()
    })
}

/// The client's negotiated position encoding (UTF-16 when unknown).
pub fn encoding(id: ClientId) -> OffsetEncoding {
    state::with_client_ref(id, |c| c.offset_encoding).unwrap_or_default()
}

/// `util.make_text_document_params(buf)`.
pub fn text_document(buf: Bufnr) -> Json {
    Json::Object(vec![(
        "uri".into(),
        Json::Str(super::util::uri_from_bufnr(buf.0.into())),
    )])
}

fn position(line: i64, character: i64) -> Json {
    Json::Object(vec![
        ("line".into(), Json::Int(line)),
        ("character".into(), Json::Int(character)),
    ])
}

/// `util._make_line_range_params(buf, start_line, end_line, enc)`: from the start of
/// `start_line` to the start of the line after `end_line`, or to the end of the last line
/// when the buffer has no final newline ('noendofline').
pub fn line_range(buf: Bufnr, start_line: i64, end_line: i64, enc: OffsetEncoding) -> Json {
    let last_line = line_count(buf) - 1;
    let eol = api::buf_option(buf.0.into(), "endofline").is_ok_and(|v| v.is_truthy());
    let end = if end_line == last_line && !eol {
        let line = buf_lines(buf, end_line, end_line + 1)
            .pop()
            .unwrap_or_default();
        let character = super::position::utf_index_lax(line.as_bytes(), enc, line.len());
        position(end_line, character as i64)
    } else {
        position(end_line + 1, 0)
    };
    Json::Object(vec![
        ("start".into(), position(start_line, 0)),
        ("end".into(), end),
    ])
}

/// `nvim_buf_line_count(buf)`, 0 for an invalid buffer.
pub fn line_count(buf: Bufnr) -> i64 {
    api::int_of("nvim_buf_line_count", &[Object::Int(buf.0.into())]).unwrap_or(0)
}

/// `nvim_buf_get_lines(buf, start, end, false)`; empty on error.
pub fn buf_lines(buf: Bufnr, start: i64, end: i64) -> Vec<String> {
    match api::call(
        "nvim_buf_get_lines",
        &[
            Object::Int(buf.0.into()),
            Object::Int(start),
            Object::Int(end),
            Object::Bool(false),
        ],
    ) {
        Ok(Object::Array(lines)) => lines
            .into_iter()
            .map(|l| match l {
                Object::Str(s) => s,
                _ => String::new(),
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// `vim.str_byteindex(line, enc, character, false)`: a position column in the client's
/// encoding as a byte column of `line`, clamped to the line length.
pub fn byte_col(line: &str, enc: OffsetEncoding, character: i64) -> i64 {
    byte_index_lax(
        line.as_bytes(),
        enc,
        usize::try_from(character).unwrap_or(0),
    ) as i64
}

/// `nvim_buf_is_loaded(buf)`.
pub fn is_loaded(buf: Bufnr) -> bool {
    api::call("nvim_buf_is_loaded", &[Object::Int(buf.0.into())]).is_ok_and(|v| v.is_truthy())
}

/// True when `version` (from a [`ReplyHandler`]) is still the buffer's version.
pub fn is_current(buf: Bufnr, version: i64) -> bool {
    state::buf_version(buf) == version
}

/// `client:request(method, params, handler, buf)`. `handler` gets the buffer version
/// captured now. Returns the request id, `None` if nothing was sent.
pub fn request(
    id: ClientId,
    buf: Bufnr,
    method: &str,
    params: Json,
    handler: impl Fn(ClientId, Bufnr, i64, Option<&ResponseError>, Option<&Json>) + 'static,
) -> Option<i64> {
    let version = state::buf_version(buf);
    let handler = Rc::new(
        move |err: Option<&ResponseError>, result: Option<&Json>, _ctx: &HandlerContext| {
            handler(id, buf, version, err, result);
            HandlerOutcome::Nothing
        },
    );
    match state::request(id, method, Some(params), Some(handler), Some(buf)) {
        Ok(request) => request,
        Err(err) => {
            log::error(&[method.into(), err.as_str().into()]);
            None
        }
    }
}

/// Call `listener(buf, client, method)` on every `LspNotify` (`textDocument/didOpen`,
/// `didChange`, `didClose`, ...). Registering the same listener twice is a no-op.
pub fn on_notify(listener: NotifyListener) -> Result<(), String> {
    let installed = NOTIFY.with_borrow_mut(|n| {
        if !n.listeners.contains(&listener) {
            n.listeners.push(listener);
        }
        n.autocmd.is_some()
    });
    if installed {
        return Ok(());
    }
    let cb = native::register(|payload| {
        if let NativeEvent::Autocmd(event) = payload {
            let method = match convert::field(&event.data, "method") {
                Some(Object::Str(m)) => m.clone(),
                _ => return NativeResult::Keep,
            };
            let client = convert::field(&event.data, "client_id").map_or(0, api::int);
            let listeners = NOTIFY.with_borrow(|n| n.listeners.clone());
            for listener in listeners {
                listener(Bufnr(event.buf), ClientId(client as u32), &method);
            }
        }
        NativeResult::Keep
    });
    let id = autocmd::create_autocmd(
        &["LspNotify"],
        AutocmdOptions::default(),
        ScriptFn::native(cb),
    )?;
    NOTIFY.with_borrow_mut(|n| n.autocmd = Some(id));
    Ok(())
}

/// `nvim_create_namespace(name)` with `on_win(buf, topline, botline)` as its decoration
/// provider (`nvim_set_decoration_provider(ns, { on_win = ... })`). Call once per feature.
pub fn namespace(
    name: &str,
    on_win: fn(Bufnr, i64, i64) -> Result<(), String>,
) -> Result<u32, String> {
    let ns = state::editor().create_namespace(name);
    let callback = native::register(move |event| {
        let NativeEvent::Call(
            [
                _,
                _,
                Object::Int(buf),
                Object::Int(top),
                Object::Int(bottom),
                ..,
            ],
        ) = event
        else {
            return NativeResult::Keep;
        };
        match on_win(Bufnr(*buf as i32), *top, *bottom) {
            Ok(()) => NativeResult::Keep,
            Err(err) => NativeResult::Error(ScriptError::new(err)),
        }
    });
    crate::decoration_provider::set_on_win(ns, Some(ScriptFn::native(callback)))?;
    Ok(ns)
}

/// `nvim_buf_clear_namespace(buf, ns, start, end)`.
pub fn clear(buf: Bufnr, ns: u32, start: i64, end: i64) -> Result<(), String> {
    api::call(
        "nvim_buf_clear_namespace",
        &[
            Object::Int(buf.0.into()),
            Object::Int(ns.into()),
            Object::Int(start),
            Object::Int(end),
        ],
    )
    .map(drop)
}

/// `nvim__redraw({ buf = buf, valid = true, flush = false })`.
pub fn redraw(buf: Bufnr) {
    let _ = api::call(
        "nvim__redraw",
        &[Object::Dict(vec![
            ("buf".into(), Object::Int(buf.0.into())),
            ("valid".into(), Object::Bool(true)),
            ("flush".into(), Object::Bool(false)),
        ])],
    );
}

/// `nvim_buf_attach(buf, false, { on_lines = .., on_reload = .. })`: `f(buf)` runs after
/// every change and reload; it returns false to detach (Lua: `return true`).
pub fn on_lines(buf: Bufnr, f: fn(Bufnr) -> bool) {
    let callback = native::register(move |event| match event {
        NativeEvent::Buf(BufUpdateEvent::Lines { .. } | BufUpdateEvent::Reload { .. }) => {
            if f(buf) {
                NativeResult::Keep
            } else {
                NativeResult::Detach
            }
        }
        _ => NativeResult::Keep,
    });
    native::buf_attach_native(
        buf.0,
        NativeAttach {
            lines: true,
            reload: true,
            ..Default::default()
        },
        callback,
    );
}
