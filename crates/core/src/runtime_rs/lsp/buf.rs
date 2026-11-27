//! `vim.lsp.buf_request`, `buf_request_all` (`lsp.lua`) and the
//! `vim.lsp.buf` functions FLASH uses: `references`, `code_action`.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use super::api::{self, int};
use super::apply::apply_workspace_edit;
use super::client::{Handler, HandlerContext, HandlerOutcome};
use super::convert::{field, json_to_object, object_to_json};
use super::json::Json;
use super::rpc::ResponseError;
use super::state::{self, Bufnr, ClientFilter};
use super::util::{
    locations_to_items, make_given_range_params, make_position_params, make_range_params,
};
use super::{ClientId, OffsetEncoding};
use crate::script::Object;

/// `params`: a table, or `fun(client, bufnr): table?`.
pub(crate) enum Params {
    Value(Option<Json>),
    PerClient(Rc<dyn Fn(ClientId, Bufnr) -> Result<Option<Json>, String>>),
}

/// One entry of the `buf_request_all` results map.
#[derive(Clone)]
pub(crate) struct ResultEntry {
    pub(crate) err: Option<ResponseError>,
    pub(crate) result: Option<Json>,
    pub(crate) context: HandlerContext,
}

pub(crate) type MultiHandler = Rc<dyn Fn(&BTreeMap<ClientId, ResultEntry>, &HandlerContext)>;

/// `lsp._unsupported_method(method)`.
pub(crate) fn unsupported_method(method: &str) -> String {
    let msg = format!(
        "vim.lsp: method {} is not supported by any server activated for this buffer",
        super::client::lua_quote(method)
    );
    super::log::warn(&[super::log::Arg::Str(&msg)]);
    msg
}

fn offset_encoding(id: ClientId) -> OffsetEncoding {
    state::with_client_ref(id, |c| c.offset_encoding).unwrap_or_default()
}

/// `vim.lsp.buf_request(bufnr, method, params, handler, on_unsupported)`:
/// the request ids per client.
pub(crate) fn buf_request(
    buf: Option<i64>,
    method: &str,
    params: &Params,
    handler: Option<Handler>,
    on_unsupported: Option<&dyn Fn()>,
) -> Result<BTreeMap<ClientId, i64>, String> {
    let buf = Bufnr(api::resolve_buf(buf) as i32);
    let clients = state::get_clients(&ClientFilter {
        bufnr: Some(buf),
        ..Default::default()
    });
    let mut supported = false;
    let mut ids = BTreeMap::new();
    for &id in &clients {
        if !state::supports_method(id, method, Some(buf)) {
            continue;
        }
        supported = true;
        let cparams = match params {
            Params::Value(p) => p.clone(),
            Params::PerClient(f) => f(id, buf)?,
        };
        if let Some(request_id) = state::request(id, method, cparams, handler.clone(), Some(buf))? {
            ids.insert(id, request_id);
        }
    }
    if !clients.is_empty() && !supported {
        match on_unsupported {
            None => api::notify(&unsupported_method(method), 4),
            Some(f) => f(),
        }
        api::command("redraw")?;
        return Ok(BTreeMap::new());
    }
    Ok(ids)
}

/// The `_cancel_all_requests` closure `buf_request` returns.
pub(crate) fn cancel_all(ids: &BTreeMap<ClientId, i64>) {
    for (&id, &request_id) in ids {
        let pending = state::with_client_ref(id, |c| c.requests.contains_key(&request_id));
        if pending == Some(true) {
            state::cancel_request(id, request_id);
        }
    }
}

/// `vim.lsp.buf_request_all(bufnr, method, params, handler)`: the ids to
/// pass to [`cancel_all`].
pub(crate) fn buf_request_all(
    buf: Option<i64>,
    method: &str,
    params: &Params,
    handler: MultiHandler,
) -> Result<BTreeMap<ClientId, i64>, String> {
    let results: Rc<RefCell<BTreeMap<ClientId, ResultEntry>>> = Rc::default();
    let remaining: Rc<RefCell<Option<usize>>> = Rc::default();
    let bufnr = buf;
    let method_owned = method.to_owned();
    let each: Handler = Rc::new(move |err, result, ctx| {
        if remaining.borrow().is_none() {
            let b = Bufnr(api::resolve_buf(bufnr) as i32);
            let count = state::get_clients(&ClientFilter {
                bufnr: Some(b),
                method: Some(method_owned.clone()),
                ..Default::default()
            })
            .len();
            *remaining.borrow_mut() = Some(count);
        }
        results.borrow_mut().insert(
            ctx.client_id,
            ResultEntry {
                err: err.cloned(),
                result: result.cloned(),
                context: ctx.clone(),
            },
        );
        let left = {
            let mut remaining = remaining.borrow_mut();
            let left = remaining.as_mut().expect("set above");
            *left = left.wrapping_sub(1);
            *left
        };
        if left == 0 {
            let snapshot = results.borrow().clone();
            handler(&snapshot, ctx);
        }
        HandlerOutcome::Nothing
    });
    buf_request(buf, method, params, Some(each), None)
}

pub(crate) type OnList = Rc<dyn Fn(Object) -> Result<(), String>>;
pub(crate) type ActionFilter = Rc<dyn Fn(&Json, ClientId) -> Result<bool, String>>;
pub(crate) type BufferRange = ((i64, i64), (i64, i64));

/// `vim.lsp.ListOpts`.
#[derive(Default)]
pub(crate) struct ListOpts {
    pub(crate) on_list: Option<OnList>,
    pub(crate) loclist: bool,
}

/// `vim.lsp.buf.references(context, opts)`.
pub(crate) fn references(context: Option<Json>, opts: ListOpts) -> Result<(), String> {
    let bufnr = api::current_buf();
    let win = api::current_win();
    let context = context
        .unwrap_or_else(|| Json::Object(vec![("includeDeclaration".into(), Json::Bool(true))]));
    let params = Params::PerClient(Rc::new(move |id, _| {
        let mut params = make_position_params(Some(win), Some(offset_encoding(id)))?;
        if let Json::Object(map) = &mut params {
            map.push(("context".into(), context.clone()));
        }
        Ok(Some(params))
    }));
    let opts = Rc::new(opts);
    let handler: MultiHandler = Rc::new(move |results, _| {
        if let Err(err) = references_done(results, bufnr, &opts) {
            crate::script::report_error("vim.lsp.buf.references", &err);
        }
    });
    buf_request_all(Some(bufnr), "textDocument/references", &params, handler).map(drop)
}

fn references_done(
    results: &BTreeMap<ClientId, ResultEntry>,
    bufnr: i64,
    opts: &ListOpts,
) -> Result<(), String> {
    let mut all_items = Vec::new();
    for (&id, res) in results {
        state::get_client_by_id(id).ok_or("assertion failed!")?;
        let locations = res.result.as_ref().and_then(Json::as_array).unwrap_or(&[]);
        all_items.extend(locations_to_items(locations, Some(offset_encoding(id)))?);
    }
    if all_items.is_empty() {
        api::notify("No references found", 2);
        return Ok(());
    }
    let list = Object::Dict(vec![
        ("title".into(), Object::Str("References".into())),
        ("items".into(), Object::Array(all_items)),
        (
            "context".into(),
            Object::Dict(vec![
                (
                    "method".into(),
                    Object::Str("textDocument/references".into()),
                ),
                ("bufnr".into(), Object::Int(bufnr)),
            ]),
        ),
    ]);
    let empty = || Object::Array(Vec::new());
    let replace = || Object::Str(" ".into());
    if let Some(on_list) = &opts.on_list {
        on_list(list)
    } else if opts.loclist {
        api::call_function("setloclist", vec![Object::Int(0), empty(), replace(), list])?;
        api::command("lopen")
    } else {
        api::call_function("setqflist", vec![empty(), replace(), list])?;
        api::command("botright copen")
    }
}

/// `vim.lsp.buf.LocationOpts` (`definition`/`declaration`/`implementation`/`type_definition`).
#[derive(Default)]
pub(crate) struct LocationOpts {
    pub(crate) on_list: Option<OnList>,
    pub(crate) loclist: bool,
    pub(crate) reuse_win: bool,
}

fn dispatch_list(
    title: &str,
    method: &str,
    bufnr: i64,
    items: Vec<Object>,
    opts: &ListOpts,
) -> Result<(), String> {
    let list = Object::Dict(vec![
        ("title".into(), Object::Str(title.into())),
        ("items".into(), Object::Array(items)),
        (
            "context".into(),
            Object::Dict(vec![
                ("method".into(), Object::Str(method.into())),
                ("bufnr".into(), Object::Int(bufnr)),
            ]),
        ),
    ]);
    let empty = || Object::Array(Vec::new());
    let replace = || Object::Str(" ".into());
    if let Some(on_list) = &opts.on_list {
        on_list(list)
    } else if opts.loclist {
        api::call_function("setloclist", vec![Object::Int(0), empty(), replace(), list])?;
        api::command("lopen")
    } else {
        api::call_function("setqflist", vec![empty(), replace(), list])?;
        api::command("botright copen")
    }
}

fn collect_markdown_lines(contents: &Json, out: &mut Vec<String>) -> &'static str {
    match contents {
        Json::Str(s) => {
            for line in s.split('\n') {
                out.push(line.to_owned());
            }
            "markdown"
        }
        Json::Object(_) => {
            if let Some(val) = contents.get("value").and_then(Json::as_str) {
                if contents.get("kind").and_then(Json::as_str) == Some("plaintext") {
                    for line in val.split('\n') {
                        out.push(line.to_owned());
                    }
                    return "plaintext";
                }
                if let Some(lang) = contents.get("language").and_then(Json::as_str) {
                    out.push(format!("```{lang}"));
                    for line in val.split('\n') {
                        out.push(line.to_owned());
                    }
                    out.push("```".to_owned());
                } else {
                    for line in val.split('\n') {
                        out.push(line.to_owned());
                    }
                }
            }
            "markdown"
        }
        Json::Array(items) => {
            for (idx, item) in items.iter().enumerate() {
                if idx > 0 {
                    out.push("---".to_owned());
                }
                collect_markdown_lines(item, out);
            }
            "markdown"
        }
        _ => "markdown",
    }
}

pub(crate) fn show_hover_result(
    result: Option<&Json>,
    bufnr: Option<Bufnr>,
    mut preview: super::float::PreviewOpts,
    silent: bool,
) -> Result<(), String> {
    if let Some(buf) = bufnr
        && api::current_buf() != i64::from(buf.0)
    {
        return Ok(());
    }
    let Some(contents) = result.and_then(|r| r.get("contents")) else {
        if !silent {
            api::notify("No information available", 2);
        }
        return Ok(());
    };
    let mut lines = Vec::new();
    let syntax = collect_markdown_lines(contents, &mut lines);
    while lines.first().is_some_and(|l| l.is_empty()) {
        lines.remove(0);
    }
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    if lines.is_empty() {
        if !silent {
            api::notify("No information available", 2);
        }
        return Ok(());
    }
    if preview.focus_id.is_none() {
        preview.focus_id = Some("textDocument/hover".to_owned());
    }
    super::float::open_floating_preview(&lines, Some(syntax), preview).map(drop)
}

/// `vim.lsp.buf.hover(config)`.
pub(crate) fn hover(preview: super::float::PreviewOpts, silent: bool) -> Result<(), String> {
    let bufnr = api::current_buf();
    let win = api::current_win();
    let params = Params::PerClient(Rc::new(move |id, _| {
        Ok(Some(make_position_params(
            Some(win),
            Some(offset_encoding(id)),
        )?))
    }));
    let handler: MultiHandler = Rc::new(move |results, _| {
        let mut shown = false;
        for res in results.values() {
            if let Some(result) = res.result.as_ref()
                && result.get("contents").is_some()
            {
                if let Err(err) = show_hover_result(
                    Some(result),
                    Some(Bufnr(bufnr as i32)),
                    preview.clone(),
                    silent,
                ) {
                    crate::script::report_error("vim.lsp.buf.hover", &err);
                }
                shown = true;
                break;
            }
        }
        if !shown && !silent {
            api::notify("No information available", 2);
        }
    });
    buf_request_all(Some(bufnr), "textDocument/hover", &params, handler).map(drop)
}

fn location_request(
    method: &'static str,
    title: &'static str,
    opts: LocationOpts,
) -> Result<(), String> {
    let bufnr = api::current_buf();
    let clients = state::get_clients(&ClientFilter {
        bufnr: Some(Bufnr(bufnr as i32)),
        method: Some(method.to_string()),
        ..Default::default()
    });
    if clients.is_empty() {
        api::notify(&unsupported_method(method), api::LOG_WARN);
        return Ok(());
    }
    let win = api::current_win();
    let params = Params::PerClient(Rc::new(move |id, _| {
        Ok(Some(make_position_params(
            Some(win),
            Some(offset_encoding(id)),
        )?))
    }));
    let opts = Rc::new(opts);
    let handler: MultiHandler = Rc::new(move |results, _| {
        let run = || -> Result<(), String> {
            let mut raw_locs: Vec<(ClientId, Json)> = Vec::new();
            let mut all_items = Vec::new();
            for (&id, res) in results {
                let Some(result) = res.result.as_ref() else {
                    continue;
                };
                let locs: Vec<Json> = match result {
                    Json::Array(arr) => arr.clone(),
                    Json::Object(_) => vec![result.clone()],
                    _ => Vec::new(),
                };
                if !locs.is_empty() {
                    all_items.extend(locations_to_items(&locs, Some(offset_encoding(id)))?);
                    for loc in locs {
                        raw_locs.push((id, loc));
                    }
                }
            }
            if all_items.is_empty() {
                api::notify("No locations found", 2);
                return Ok(());
            }
            if opts.on_list.is_some() || all_items.len() > 1 {
                let list_opts = ListOpts {
                    on_list: opts.on_list.clone(),
                    loclist: opts.loclist,
                };
                return dispatch_list(title, method, bufnr, all_items, &list_opts);
            }
            let (id, loc) = &raw_locs[0];
            super::util::show_document(loc, Some(offset_encoding(*id)), opts.reuse_win, None)
                .map(drop)
        };
        if let Err(err) = run() {
            crate::script::report_error(method, &err);
        }
    });
    buf_request_all(Some(bufnr), method, &params, handler).map(drop)
}

pub(crate) fn declaration(opts: LocationOpts) -> Result<(), String> {
    location_request("textDocument/declaration", "Declarations", opts)
}

pub(crate) fn definition(opts: LocationOpts) -> Result<(), String> {
    location_request("textDocument/definition", "Definitions", opts)
}

pub(crate) fn implementation(opts: LocationOpts) -> Result<(), String> {
    location_request("textDocument/implementation", "Implementations", opts)
}

pub(crate) fn type_definition(opts: LocationOpts) -> Result<(), String> {
    location_request("textDocument/typeDefinition", "Type Definitions", opts)
}

/// `vim.lsp.buf.rename(new_name)`.
pub(crate) fn rename(new_name: Option<String>) -> Result<(), String> {
    let bufnr = api::current_buf();
    let win = api::current_win();
    // Like `vim.lsp.buf.rename`: without a client there is nothing to ask the name for.
    let clients = state::get_clients(&ClientFilter {
        bufnr: Some(Bufnr(bufnr as i32)),
        method: Some("textDocument/rename".into()),
        ..Default::default()
    });
    if clients.is_empty() {
        api::notify(
            "[LSP] Rename, no matching language servers with rename capability.",
            api::LOG_INFO,
        );
        return Ok(());
    }
    let target_name = match new_name {
        Some(name) if !name.is_empty() => name,
        Some(_) => return Ok(()),
        None => {
            let cword = match api::call_function("expand", vec![Object::Str("<cword>".into())])? {
                Object::Str(s) => s,
                _ => String::new(),
            };
            let entered = match api::call_function(
                "input",
                vec![Object::Str("New Name: ".into()), Object::Str(cword.clone())],
            )? {
                Object::Str(s) => s,
                _ => String::new(),
            };
            if entered.is_empty() || entered == cword {
                return Ok(());
            }
            entered
        }
    };
    let params = Params::PerClient(Rc::new(move |id, _| {
        let mut p = make_position_params(Some(win), Some(offset_encoding(id)))?;
        if let Json::Object(map) = &mut p {
            map.push(("newName".into(), Json::Str(target_name.clone())));
        }
        Ok(Some(p))
    }));
    let handler: MultiHandler = Rc::new(move |results, _| {
        for (&id, res) in results {
            if let Some(edit) = res.result.as_ref()
                && !matches!(edit, Json::Null)
                && let Err(err) =
                    super::apply::apply_workspace_edit(edit, Some(offset_encoding(id)))
            {
                crate::script::report_error("vim.lsp.buf.rename", &err);
            }
        }
    });
    buf_request_all(Some(bufnr), "textDocument/rename", &params, handler).map(drop)
}

fn flatten_symbols(symbols: &[Json], default_filename: &str, out: &mut Vec<Object>) {
    for sym in symbols {
        let name = sym.get("name").and_then(Json::as_str).unwrap_or_default();
        let kind_num = sym.get("kind").and_then(Json::as_i64).unwrap_or(0);
        let kind_name = super::protocol::symbol_kind_name(kind_num).unwrap_or("Unknown");
        let (filename, range) = if let Some(loc) = sym.get("location") {
            let fname = loc
                .get("uri")
                .and_then(Json::as_str)
                .map(super::client::uri_to_fname)
                .unwrap_or_else(|| default_filename.to_owned());
            (fname, loc.get("range"))
        } else {
            (
                default_filename.to_owned(),
                sym.get("selectionRange").or_else(|| sym.get("range")),
            )
        };
        if let Some(range) = range {
            let lnum = range
                .get("start")
                .and_then(|s| s.get("line"))
                .and_then(Json::as_i64)
                .unwrap_or(0)
                + 1;
            let col = range
                .get("start")
                .and_then(|s| s.get("character"))
                .and_then(Json::as_i64)
                .unwrap_or(0)
                + 1;
            let end_lnum = range
                .get("end")
                .and_then(|e| e.get("line"))
                .and_then(Json::as_i64)
                .unwrap_or(lnum - 1)
                + 1;
            let end_col = range
                .get("end")
                .and_then(|e| e.get("character"))
                .and_then(Json::as_i64)
                .unwrap_or(col - 1)
                + 1;
            out.push(Object::Dict(vec![
                ("filename".into(), Object::Str(filename)),
                ("lnum".into(), Object::Int(lnum)),
                ("col".into(), Object::Int(col)),
                ("end_lnum".into(), Object::Int(end_lnum)),
                ("end_col".into(), Object::Int(end_col)),
                ("kind".into(), Object::Str(kind_name.into())),
                ("text".into(), Object::Str(format!("[{kind_name}] {name}"))),
            ]));
        }
        if let Some(children) = sym.get("children").and_then(Json::as_array) {
            flatten_symbols(children, default_filename, out);
        }
    }
}

/// `vim.lsp.buf.document_symbol(opts)`.
pub(crate) fn document_symbol(opts: ListOpts) -> Result<(), String> {
    let bufnr = api::current_buf();
    let uri = super::util::uri_from_bufnr(bufnr);
    let filename = super::client::uri_to_fname(&uri);
    let params = Params::Value(Some(Json::Object(vec![(
        "textDocument".into(),
        Json::Object(vec![("uri".into(), Json::Str(uri))]),
    )])));
    let opts = Rc::new(opts);
    let handler: MultiHandler = Rc::new(move |results, _| {
        let mut items = Vec::new();
        for res in results.values() {
            if let Some(arr) = res.result.as_ref().and_then(Json::as_array) {
                flatten_symbols(arr, &filename, &mut items);
            }
        }
        if items.is_empty() {
            api::notify("No symbols found", 2);
            return;
        }
        if let Err(err) = dispatch_list(
            "Document Symbols",
            "textDocument/documentSymbol",
            bufnr,
            items,
            &opts,
        ) {
            crate::script::report_error("vim.lsp.buf.document_symbol", &err);
        }
    });
    buf_request_all(Some(bufnr), "textDocument/documentSymbol", &params, handler).map(drop)
}

/// An action offered by `code_action`: `{action, ctx}`.
#[derive(Clone)]
pub(crate) struct ActionItem {
    pub(crate) action: Json,
    pub(crate) ctx: HandlerContext,
}

/// `vim.lsp.buf.code_action.Opts`.
#[derive(Default)]
pub(crate) struct CodeActionOpts {
    pub(crate) context: Option<Json>,
    pub(crate) filter: Option<ActionFilter>,
    pub(crate) apply: bool,
    /// `{start = {row, col}, end = {row, col}}`, mark-indexed.
    pub(crate) range: Option<BufferRange>,
}

const TRIGGER_INVOKED: i64 = 1;

/// `range_from_selection(bufnr, mode)`.
fn range_from_selection(buf: i64, mode: &str) -> Result<BufferRange, String> {
    let getpos = |m: &str| -> Result<(i64, i64), String> {
        match api::call_function("getpos", vec![Object::Str(m.into())])? {
            Object::Array(p) if p.len() >= 3 => Ok((int(&p[1]), int(&p[2]))),
            _ => Ok((0, 0)),
        }
    };
    let (mut start_row, mut start_col) = getpos("v")?;
    let (mut end_row, mut end_col) = getpos(".")?;
    if start_row == end_row && end_col < start_col {
        std::mem::swap(&mut start_col, &mut end_col);
    } else if end_row < start_row {
        std::mem::swap(&mut start_row, &mut end_row);
        std::mem::swap(&mut start_col, &mut end_col);
    }
    if mode == "V" {
        start_col = 1;
        let lines = api::call(
            "nvim_buf_get_lines",
            &[
                Object::Int(buf),
                Object::Int(end_row - 1),
                Object::Int(end_row),
                Object::Bool(true),
            ],
        )?;
        end_col = match lines {
            Object::Array(l) => match l.first() {
                Some(Object::Str(s)) => s.len() as i64,
                _ => 0,
            },
            _ => 0,
        };
    }
    Ok(((start_row, start_col - 1), (end_row, end_col - 1)))
}

/// The `user_data.lsp` diagnostics on `lnum` for one client.
fn line_diagnostics(
    id: ClientId,
    buf: i64,
    lnum: i64,
) -> Vec<crate::runtime_rs::diagnostic::Diagnostic> {
    use crate::runtime_rs::diagnostic::{self, GetOpts};
    let get = |ns: i64| {
        diagnostic::get(
            Some(buf as i32),
            &GetOpts {
                namespace: Some(ns as u32),
                lnum: Some(lnum as u32),
                ..Default::default()
            },
        )
    };
    let mut out = Vec::new();
    for cap in state::provider_foreach(id, "textDocument/diagnostic", Some(Bufnr(buf as i32))) {
        let identifier = cap.get("identifier").and_then(Json::as_str);
        out.extend(get(super::handlers::diagnostic_namespace(
            id, true, identifier,
        )));
    }
    out.extend(get(super::handlers::diagnostic_namespace(id, false, None)));
    out
}

/// `diagnostic_contains_cursor`.
fn contains_cursor(d: &crate::runtime_rs::diagnostic::Diagnostic, lnum: i64, col: i64) -> bool {
    let start = (i64::from(d.lnum), i64::from(d.col));
    let finish = (i64::from(d.end_lnum), i64::from(d.end_col));
    let cursor = (lnum, col);
    if start == finish {
        return cursor == start;
    }
    start <= cursor && cursor < finish
}

/// `vim.lsp.buf.code_action(opts)`.
pub(crate) fn code_action(opts: CodeActionOpts) -> Result<(), String> {
    let mut context = match &opts.context {
        Some(Json::Object(map)) => map.clone(),
        _ => Vec::new(),
    };
    if !context
        .iter()
        .any(|(k, v)| k == "triggerKind" && !v.is_null())
    {
        context.push(("triggerKind".into(), Json::Int(TRIGGER_INVOKED)));
    }
    let mode = api::call("nvim_get_mode", &[])?;
    let mode = match field(&mode, "mode") {
        Some(Object::Str(m)) => m.clone(),
        _ => String::new(),
    };
    let bufnr = api::current_buf();
    let win = api::current_win();
    let range = match opts.range {
        Some(r) => Some(r),
        None if mode == "v" || mode == "V" => Some(range_from_selection(bufnr, &mode)?),
        None => None,
    };
    let (row, col) = api::win_cursor(win)?;
    let lnum = row - 1;
    let clients = state::get_clients(&ClientFilter {
        bufnr: Some(Bufnr(bufnr as i32)),
        method: Some("textDocument/codeAction".into()),
        ..Default::default()
    });
    if clients.is_empty() {
        api::notify(
            &unsupported_method("textDocument/codeAction"),
            api::LOG_WARN,
        );
        return Ok(());
    }
    let has_diagnostics = context
        .iter()
        .any(|(k, v)| k == "diagnostics" && !v.is_null());
    let context = Json::Object(context);
    let params = Params::PerClient(Rc::new(move |id, _| {
        let enc = Some(offset_encoding(id));
        let mut params = match range {
            Some((start, end)) => {
                make_given_range_params(Some(start), Some(end), Some(bufnr), enc)?
            }
            None => make_range_params(Some(win), enc)?,
        };
        let ctx = if has_diagnostics {
            context.clone()
        } else {
            let mut diagnostics = line_diagnostics(id, bufnr, lnum);
            if range.is_none() {
                diagnostics.retain(|d| contains_cursor(d, lnum, col));
            }
            let lsp: Vec<Json> = diagnostics
                .iter()
                .map(|d| {
                    d.user_data
                        .as_ref()
                        .and_then(|u| field(u, "lsp"))
                        .map(object_to_json)
                        .transpose()
                        .map(|v| v.unwrap_or(Json::Null))
                })
                .collect::<Result<_, _>>()?;
            let mut map = match &context {
                Json::Object(m) => m.clone(),
                _ => Vec::new(),
            };
            map.retain(|(k, _)| k != "diagnostics");
            map.push(("diagnostics".into(), Json::Array(lsp)));
            Json::Object(map)
        };
        if let Json::Object(map) = &mut params {
            map.push(("context".into(), ctx));
        }
        Ok(Some(params))
    }));
    let opts = Rc::new(opts);
    let handler: MultiHandler = Rc::new(move |results, _| {
        if let Err(err) = on_code_action_results(results, &opts) {
            crate::script::report_error("vim.lsp.buf.code_action", &err);
        }
    });
    buf_request_all(Some(bufnr), "textDocument/codeAction", &params, handler).map(drop)
}

fn action_filter(a: &Json, id: ClientId, opts: &CodeActionOpts) -> Result<bool, String> {
    if let Some(context) = &opts.context {
        if let Some(only) = context.get("only").and_then(Json::as_array) {
            let Some(kind) = a.get("kind").and_then(Json::as_str) else {
                return Ok(false);
            };
            let found = only
                .iter()
                .filter_map(Json::as_str)
                .any(|o| kind == o || kind.starts_with(&format!("{o}.")));
            if !found {
                return Ok(false);
            }
        }
        let disabled = a
            .get("disabled")
            .is_some_and(|d| !matches!(d, Json::Null | Json::Bool(false)));
        if disabled && context.get("triggerKind").and_then(Json::as_i64) != Some(TRIGGER_INVOKED) {
            return Ok(false);
        }
    }
    if let Some(filter) = &opts.filter
        && !filter(a, id)?
    {
        return Ok(false);
    }
    Ok(true)
}

fn apply_action(action: &Json, id: ClientId, ctx: &HandlerContext) -> Result<(), String> {
    if let Some(edit) = action.get("edit").filter(|e| !e.is_null()) {
        apply_workspace_edit(edit, Some(offset_encoding(id)))?;
    }
    if let Some(a_cmd) = action.get("command").filter(|c| !c.is_null()) {
        let command = if matches!(a_cmd, Json::Object(_)) {
            a_cmd
        } else {
            action
        };
        state::exec_cmd(id, command, ctx, None)?;
    }
    Ok(())
}

fn on_user_choice(choice: &ActionItem) -> Result<(), String> {
    let id = choice.ctx.client_id;
    state::get_client_by_id(id).ok_or("assertion failed!")?;
    let action = &choice.action;
    let bufnr = choice.ctx.bufnr.ok_or("Must have buffer number")?;
    if action.get("title").and_then(Json::as_str).is_some()
        && action.get("command").and_then(Json::as_str).is_some()
    {
        return apply_action(action, id, &choice.ctx);
    }
    if let Some(disabled) = action
        .get("disabled")
        .filter(|d| !matches!(d, Json::Null | Json::Bool(false)))
    {
        let reason = disabled
            .get("reason")
            .and_then(Json::as_str)
            .unwrap_or_default();
        api::notify(reason, 4);
        return Ok(());
    }
    let has = |k: &str| action.get(k).is_some_and(|v| !v.is_null());
    if !(has("edit") && has("command")) && state::supports_method(id, "codeAction/resolve", None) {
        let original = action.clone();
        let ctx = choice.ctx.clone();
        let handler: Handler = Rc::new(move |err, resolved, _| {
            let outcome = match err {
                Some(err) => {
                    let has = |k: &str| original.get(k).is_some_and(|v| !v.is_null());
                    if has("edit") || has("command") {
                        apply_action(&original, id, &ctx)
                    } else {
                        let message = err.message.clone();
                        api::notify(&format!("{}: {message}", err.code), 4);
                        Ok(())
                    }
                }
                None => apply_action(resolved.unwrap_or(&Json::Null), id, &ctx),
            };
            match outcome {
                Ok(()) => HandlerOutcome::Nothing,
                Err(e) => HandlerOutcome::Failed(e),
            }
        });
        state::request(
            id,
            "codeAction/resolve",
            Some(action.clone()),
            Some(handler),
            Some(bufnr),
        )?;
        return Ok(());
    }
    apply_action(action, id, &choice.ctx)
}

/// `format_item` of the code action prompt.
fn format_item(item: &ActionItem) -> String {
    let clients = state::get_clients(&ClientFilter {
        bufnr: item.ctx.bufnr,
        ..Default::default()
    });
    let title = item
        .action
        .get("title")
        .and_then(Json::as_str)
        .unwrap_or_default()
        .replace("\r\n", "\\r\\n")
        .replace('\n', "\\n");
    let disabled = item
        .action
        .get("disabled")
        .is_some_and(|d| !matches!(d, Json::Null | Json::Bool(false)));
    let title = if disabled {
        format!("{title} (disabled)")
    } else {
        title
    };
    if clients.len() == 1 {
        return title;
    }
    let source = state::with_client_ref(item.ctx.client_id, |c| c.name.clone()).unwrap_or_default();
    format!("{title} [{source}]")
}

fn on_code_action_results(
    results: &BTreeMap<ClientId, ResultEntry>,
    opts: &CodeActionOpts,
) -> Result<(), String> {
    let mut actions = Vec::new();
    for entry in results.values() {
        let Some(Json::Array(list)) = &entry.result else {
            continue;
        };
        for action in list {
            if action_filter(action, entry.context.client_id, opts)? {
                actions.push(ActionItem {
                    action: action.clone(),
                    ctx: entry.context.clone(),
                });
            }
        }
    }
    if actions.is_empty() {
        api::notify("No code actions available", api::LOG_INFO);
        return Ok(());
    }
    if opts.apply && actions.len() == 1 {
        return on_user_choice(&actions[0]);
    }
    let actions = Rc::new(actions);
    let items = actions
        .iter()
        .map(|item| {
            Object::Dict(vec![
                ("action".into(), json_to_object(&item.action)),
                ("ctx".into(), ctx_to_object(&item.ctx)),
            ])
        })
        .collect::<Vec<_>>();
    let listed = items.clone();
    let formatted = actions.clone();
    let format = Rc::new(move |choice: &Object| {
        listed
            .iter()
            .position(|item| item == choice)
            .map_or_else(String::new, |index| format_item(&formatted[index]))
    });
    let on_choice: state::Choose = Box::new(move |choice| {
        if let Some(item) = choice
            .and_then(|(_, index)| index.checked_sub(1))
            .and_then(|index| actions.get(index))
            && let Err(err) = on_user_choice(item)
        {
            crate::script::report_error("vim.lsp.buf.code_action", &err);
        }
    });
    state::editor().select(items, "Code actions:", "codeaction", format, on_choice)
}

/// `HandlerContext` as the table a script handler receives.
pub(crate) fn ctx_to_object(ctx: &HandlerContext) -> Object {
    let mut out = vec![
        ("method".to_owned(), Object::Str(ctx.method.clone())),
        (
            "client_id".to_owned(),
            Object::Int(i64::from(ctx.client_id.0)),
        ),
    ];
    if let Some(id) = ctx.request_id {
        out.push(("request_id".into(), Object::Int(id)));
    }
    if let Some(buf) = ctx.bufnr {
        out.push(("bufnr".into(), Object::Int(i64::from(buf.0))));
    }
    if let Some(params) = &ctx.params {
        out.push(("params".into(), json_to_object(params)));
    }
    if let Some(version) = ctx.version {
        out.push(("version".into(), Object::Int(version)));
    }
    Object::Dict(out)
}

/// Implements `'omnifunc'` (`vim.lsp.omnifunc` / `vim.lsp.completion._omnifunc`).
pub(crate) fn omnifunc(args: &[Object]) -> Result<Object, String> {
    let findstart = args.first().map(int).unwrap_or(0);
    let buf = Bufnr(api::resolve_buf(None) as i32);
    let clients = state::get_clients(&ClientFilter {
        bufnr: Some(buf),
        method: Some("textDocument/completion".into()),
        ..Default::default()
    });
    if clients.is_empty() {
        return Ok(if findstart == 1 {
            Object::Int(-1)
        } else {
            Object::Array(Vec::new())
        });
    }
    super::completion_editor::get(None)?;
    Ok(Object::Int(-2))
}

/// Implements `'formatexpr'` (`vim.lsp.formatexpr`).
pub(crate) fn formatexpr(args: &[Object]) -> Result<Object, String> {
    let timeout_ms = args
        .first()
        .and_then(|obj| match obj {
            Object::Dict(entries) => entries
                .iter()
                .find_map(|(k, v)| (k == "timeout_ms").then(|| int(v).max(1) as u64)),
            _ => None,
        })
        .unwrap_or(500);

    let mode = match api::call_function("mode", Vec::new())? {
        Object::Str(s) => s,
        _ => String::new(),
    };
    if matches!(mode.as_str(), "i" | "R" | "ic" | "ix") {
        return Ok(Object::Int(1));
    }

    let start_lnum = api::int_of("nvim_get_vvar", &[Object::Str("lnum".into())])?;
    let count = api::int_of("nvim_get_vvar", &[Object::Str("count".into())])?;
    let end_lnum = start_lnum + count - 1;
    if start_lnum <= 0 || end_lnum <= 0 {
        return Ok(Object::Int(0));
    }

    let buf = Bufnr(api::resolve_buf(None) as i32);
    let clients = state::get_clients(&ClientFilter {
        bufnr: Some(buf),
        ..Default::default()
    });
    for id in clients {
        if !state::supports_method(id, "textDocument/rangeFormatting", Some(buf)) {
            continue;
        }
        let mut params = super::util::make_formatting_params(None)?;
        let end_line = match api::call_function("getline", vec![Object::Int(end_lnum)])? {
            Object::Str(s) => s,
            _ => String::new(),
        };
        let enc = offset_encoding(id);
        let end_col = super::position::utf_len(end_line.as_bytes(), enc) as i64;
        if let Json::Object(ref mut map) = params {
            map.push((
                "range".into(),
                Json::Object(vec![
                    (
                        "start".into(),
                        Json::Object(vec![
                            ("line".into(), Json::Int(start_lnum - 1)),
                            ("character".into(), Json::Int(0)),
                        ]),
                    ),
                    (
                        "end".into(),
                        Json::Object(vec![
                            ("line".into(), Json::Int(end_lnum - 1)),
                            ("character".into(), Json::Int(end_col)),
                        ]),
                    ),
                ]),
            ));
        }
        if let Ok(Some(resp)) = state::request_sync(
            id,
            "textDocument/rangeFormatting",
            Some(params),
            timeout_ms,
            Some(buf),
        ) && resp.result.is_some()
        {
            super::handlers::apply_text_edits(id, resp.result.as_ref(), buf);
            return Ok(Object::Int(0));
        }
    }
    Ok(Object::Int(0))
}

fn mk_tag_item(
    name: &str,
    range: &Json,
    uri: &str,
    enc: OffsetEncoding,
    kind: Option<&str>,
) -> Option<Object> {
    let start = range.get("start")?;
    let line = start.get("line").and_then(Json::as_i64)?;
    let bufnr = super::util::uri_to_bufnr(uri);
    let byte = super::util::line_byte_from_position(bufnr, start, enc).unwrap_or(0) + 1;
    let mut dict = vec![
        ("name".into(), Object::Str(name.to_owned())),
        (
            "filename".into(),
            Object::Str(super::client::uri_to_fname(uri)),
        ),
        (
            "cmd".into(),
            Object::Str(format!("/\\%{}l\\%{}c/", line + 1, byte)),
        ),
    ];
    if let Some(kind) = kind {
        dict.push(("kind".into(), Object::Str(kind.to_owned())));
    }
    Some(Object::Dict(dict))
}

fn push_definition_tags(pattern: &str, result: &Json, enc: OffsetEncoding, out: &mut Vec<Object>) {
    if let Some(range) = result.get("range")
        && let Some(uri) = result.get("uri").and_then(Json::as_str)
    {
        if let Some(item) = mk_tag_item(pattern, range, uri, enc, None) {
            out.push(item);
        }
        return;
    }
    if let Some(items) = result.as_array() {
        for loc in items {
            if let (Some(range), Some(uri)) =
                (loc.get("range"), loc.get("uri").and_then(Json::as_str))
            {
                if let Some(item) = mk_tag_item(pattern, range, uri, enc, None) {
                    out.push(item);
                }
            } else if let (Some(range), Some(uri)) = (
                loc.get("targetSelectionRange")
                    .or_else(|| loc.get("targetRange")),
                loc.get("targetUri").and_then(Json::as_str),
            ) && let Some(item) = mk_tag_item(pattern, range, uri, enc, None)
            {
                out.push(item);
            }
        }
    }
}

/// Implements `'tagfunc'` (`vim.lsp.tagfunc` / `vim.lsp._tagfunc`).
pub(crate) fn tagfunc(args: &[Object]) -> Result<Object, String> {
    let pattern = match args.first() {
        Some(Object::Str(s)) => s.as_str(),
        _ => "",
    };
    let flags = match args.get(1) {
        Some(Object::Str(s)) => s.as_str(),
        _ => "",
    };
    // Avoid definition/symbol queries for insert completion (`'i'` flag).
    if flags.contains('i') {
        return Ok(Object::Nil);
    }

    let buf = Bufnr(api::resolve_buf(None) as i32);
    let mut results = Vec::new();
    if flags.contains('c') {
        let win = api::int_of("nvim_get_current_win", &[])?;
        let clients = state::get_clients(&ClientFilter {
            bufnr: Some(buf),
            method: Some("textDocument/definition".into()),
            ..Default::default()
        });
        for id in clients {
            let enc = offset_encoding(id);
            let params = make_position_params(Some(win), Some(enc))?;
            if let Ok(Some(resp)) =
                state::request_sync(id, "textDocument/definition", Some(params), 1000, Some(buf))
                && let Some(res) = resp.result.as_ref()
            {
                push_definition_tags(pattern, res, enc, &mut results);
            }
        }
    } else {
        let params = Json::Object(vec![("query".into(), Json::Str(pattern.to_owned()))]);
        let clients = state::get_clients(&ClientFilter {
            bufnr: Some(buf),
            method: Some("workspace/symbol".into()),
            ..Default::default()
        });
        for id in clients {
            let enc = offset_encoding(id);
            if let Ok(Some(resp)) = state::request_sync(
                id,
                "workspace/symbol",
                Some(params.clone()),
                1000,
                Some(buf),
            ) && let Some(symbols) = resp.result.as_ref().and_then(Json::as_array)
            {
                for sym in symbols {
                    let Some(name) = sym.get("name").and_then(Json::as_str) else {
                        continue;
                    };
                    let Some(loc) = sym.get("location") else {
                        continue;
                    };
                    let (Some(range), Some(uri)) =
                        (loc.get("range"), loc.get("uri").and_then(Json::as_str))
                    else {
                        continue;
                    };
                    let kind = sym
                        .get("kind")
                        .and_then(Json::as_i64)
                        .and_then(super::protocol::symbol_kind_name)
                        .unwrap_or("Unknown");
                    if let Some(item) = mk_tag_item(name, range, uri, enc, Some(kind)) {
                        results.push(item);
                    }
                }
            }
        }
    }

    if results.is_empty() {
        Ok(Object::Nil)
    } else {
        Ok(Object::Array(results))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tagfunc_ignores_insert_completion_flag() {
        let res = tagfunc(&[Object::Str("foo".into()), Object::Str("i".into())]).unwrap();
        assert_eq!(res, Object::Nil);
    }

    #[test]
    fn push_definition_tags_handles_location_and_location_link() {
        let loc = Json::Object(vec![
            ("uri".into(), Json::Str("file:///tmp/demo.lua".into())),
            (
                "range".into(),
                Json::Object(vec![(
                    "start".into(),
                    Json::Object(vec![
                        ("line".into(), Json::Int(4)),
                        ("character".into(), Json::Int(2)),
                    ]),
                )]),
            ),
        ]);
        let mut out = Vec::new();
        push_definition_tags("target", &loc, OffsetEncoding::Utf16, &mut out);
        assert_eq!(out.len(), 1);
        let Object::Dict(ref d) = out[0] else {
            panic!("expected tag dict");
        };
        assert!(d.contains(&("name".into(), Object::Str("target".into()))));
        assert!(d.contains(&("filename".into(), Object::Str("/tmp/demo.lua".into()))));
        assert!(d.contains(&("cmd".into(), Object::Str("/\\%5l\\%1c/".into()))));

        let links = Json::Array(vec![Json::Object(vec![
            ("targetUri".into(), Json::Str("file:///tmp/link.lua".into())),
            (
                "targetSelectionRange".into(),
                Json::Object(vec![(
                    "start".into(),
                    Json::Object(vec![
                        ("line".into(), Json::Int(9)),
                        ("character".into(), Json::Int(0)),
                    ]),
                )]),
            ),
        ])]);
        let mut out2 = Vec::new();
        push_definition_tags("sym", &links, OffsetEncoding::Utf16, &mut out2);
        assert_eq!(out2.len(), 1);
        let Object::Dict(ref d2) = out2[0] else {
            panic!("expected tag dict");
        };
        assert!(d2.contains(&("filename".into(), Object::Str("/tmp/link.lua".into()))));
        assert!(d2.contains(&("cmd".into(), Object::Str("/\\%10l\\%1c/".into()))));
    }
}
