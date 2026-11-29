//! LSP diagnostic namespaces, conversion and document pulls.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use crate::runtime_rs::diagnostic::{self, Diagnostic, DiagnosticCode, Severity};
use crate::script::Object;

use super::client::{HandlerContext, HandlerOutcome, RequestKind};
use super::json::Json;
use super::rpc::ResponseError;
use super::state::{self, Bufnr, ClientFilter, EditorPort};
use super::{ClientId, OffsetEncoding, api, convert, log, position, util};

#[derive(Default)]
struct Diagnostics {
    namespaces: BTreeMap<(ClientId, Option<String>), u32>,
    result_ids: BTreeMap<(Bufnr, ClientId, Option<String>), Json>,
    pull_kind: BTreeMap<Bufnr, PullKind>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PullKind {
    Document,
    Workspace,
    Disabled,
}

thread_local! {
    static DIAGNOSTICS: RefCell<Diagnostics> = RefCell::default();
}

fn pulls_document(buf: Bufnr) -> bool {
    DIAGNOSTICS.with_borrow(|state| state.pull_kind.get(&buf) == Some(&PullKind::Document))
}

pub(crate) fn enable(buf: Bufnr) -> Result<(), String> {
    let previous =
        DIAGNOSTICS.with_borrow_mut(|state| state.pull_kind.insert(buf, PullKind::Document));
    if previous == Some(PullKind::Document) {
        return Ok(());
    }
    if let Err(err) = state::editor().attach_pull_diagnostics(buf) {
        DIAGNOSTICS.with_borrow_mut(|state| {
            if let Some(previous) = previous {
                state.pull_kind.insert(buf, previous);
            } else {
                state.pull_kind.remove(&buf);
            }
        });
        return Err(err);
    }
    Ok(())
}

pub(crate) fn disable(buf: Bufnr) {
    let namespaces = DIAGNOSTICS.with_borrow_mut(|state| {
        if let Some(kind) = state.pull_kind.get_mut(&buf) {
            *kind = PullKind::Disabled;
        }
        state
            .namespaces
            .iter()
            .filter_map(|((_, poll), ns)| poll.as_ref().map(|_| *ns))
            .collect::<Vec<_>>()
    });
    for namespace in namespaces {
        diagnostic::reset_in_editor(Some(namespace), Some(buf.0));
    }
}

pub(crate) fn notify(buf: Bufnr, data: &Object) -> Result<(), String> {
    let Some(Object::Str(method)) = convert::field(data, "method") else {
        return Ok(());
    };
    if !pulls_document(buf)
        || !matches!(
            method.as_str(),
            "textDocument/didChange" | "textDocument/didOpen"
        )
    {
        return Ok(());
    }
    let id = convert::field(data, "client_id").map(|id| ClientId(api::int(id) as u32));
    refresh(buf, id, true)
}

pub(crate) fn reload(buf: Bufnr) -> Result<(), String> {
    if pulls_document(buf) {
        refresh(buf, None, false)?;
    }
    Ok(())
}

pub(crate) fn detach(buf: Bufnr, data: &Object) {
    let id = convert::field(data, "client_id").map(|id| ClientId(api::int(id) as u32));
    let remaining = state::get_clients(&ClientFilter {
        bufnr: Some(buf),
        method: Some("textDocument/diagnostic".into()),
        ..Default::default()
    });
    if !remaining.into_iter().any(|client| Some(client) != id) {
        disable(buf);
    }
}

pub(crate) fn diagnostic_namespace(id: ClientId, pull: bool, identifier: Option<&str>) -> i64 {
    let key = (id, pull.then(|| identifier.unwrap_or("nil").to_owned()));
    if let Some(ns) = DIAGNOSTICS.with_borrow(|state| state.namespaces.get(&key).copied()) {
        return i64::from(ns);
    }
    let name = state::with_client_ref(id, |c| c.name.clone()).unwrap_or_else(|| "unknown".into());
    let mut name = format!("nvim.lsp.{name}.{}", id.0);
    if let Some(identifier) = &key.1 {
        name.push('.');
        name.push_str(identifier);
    }
    let ns = state::editor().create_namespace(&name);
    DIAGNOSTICS.with_borrow_mut(|state| state.namespaces.insert(key, ns));
    i64::from(ns)
}

pub(crate) fn diagnostic_show(id: ClientId, buf: Bufnr) {
    let ns = diagnostic_namespace(id, false, None) as u32;
    diagnostic::show_in_editor(ns, buf.0, None);
}

pub(crate) fn diagnostic_reset(id: ClientId, buf: Bufnr) {
    let namespaces = DIAGNOSTICS.with_borrow_mut(|state| {
        state
            .result_ids
            .retain(|(b, client, _), _| *b != buf || *client != id);
        state
            .namespaces
            .iter()
            .filter_map(|((client, _), ns)| (*client == id).then_some(*ns))
            .collect::<Vec<_>>()
    });
    for ns in namespaces {
        diagnostic::reset_in_editor(Some(ns), Some(buf.0));
    }
}

/// Extracts only the requested sorted 0-based lines from raw file bytes without
/// splitting the entire file into `Vec<String>`.
fn visit_sparse_bytes(bytes: &[u8], needed: &[u32], visit: &mut dyn FnMut(u32, &[u8])) {
    let Some(&max_line) = needed.last() else {
        return;
    };
    let mut need_idx = 0usize;
    for (cur_line, line_bytes) in bytes.split(|&b| b == b'\n').enumerate() {
        let cur_line = cur_line as u32;
        if cur_line == needed[need_idx] {
            visit(cur_line, line_bytes);
            need_idx += 1;
            if need_idx >= needed.len() {
                break;
            }
        }
        if cur_line >= max_line {
            break;
        }
    }
}

fn convert_diagnostics(
    ed: &dyn EditorPort,
    buf: i32,
    id: ClientId,
    enc: OffsetEncoding,
    items: &[Json],
) -> Result<Vec<Diagnostic>, String> {
    if items.is_empty() {
        return Ok(Vec::new());
    }
    let num = |v: &Json, key: &str| v.get(key).and_then(Json::as_i64).unwrap_or(0) as u32;
    let mut needed = Vec::with_capacity(items.len() * 2);
    let mut queries: Vec<(u32, u32)> = Vec::with_capacity(items.len() * 2);
    for item in items {
        let range = item.get("range").ok_or("missing diagnostic range")?;
        let start = range.get("start").ok_or("missing diagnostic range start")?;
        let end = range.get("end").ok_or("missing diagnostic range end")?;
        let lnum = num(start, "line");
        let end_lnum = num(end, "line");
        let end_line = lnum.max(end_lnum);
        needed.push(lnum);
        needed.push(end_line);
        queries.push((lnum, num(start, "character")));
        queries.push((end_line, num(end, "character")));
    }
    needed.sort_unstable();
    needed.dedup();

    // Map each `(lnum, char)` query to its byte column in one zero-copy pass over `needed`.
    let mut resolved_cols = vec![0u32; queries.len()];
    // Build a small index from `needed` position to query indices (for O(1) lookup per visited line).
    let mut by_line: Vec<(u32, usize)> = queries
        .iter()
        .enumerate()
        .map(|(qi, &(lnum, _))| (lnum, qi))
        .collect();
    by_line.sort_unstable_by_key(|&(lnum, _)| lnum);

    let mut q_cursor = 0usize;
    let mut resolve_line = |lnum: u32, line_bytes: &[u8]| {
        while q_cursor < by_line.len() && by_line[q_cursor].0 < lnum {
            q_cursor += 1;
        }
        while q_cursor < by_line.len() && by_line[q_cursor].0 == lnum {
            let qi = by_line[q_cursor].1;
            let character = queries[qi].1 as usize;
            resolved_cols[qi] = position::byte_index_lax(line_bytes, enc, character) as u32;
            q_cursor += 1;
        }
    };

    if ed.buf_is_loaded(Bufnr(buf)) {
        ed.visit_buf_lines(Bufnr(buf), &needed, &mut resolve_line);
    } else if let Ok(bytes) = std::fs::read(ed.buf_name(Bufnr(buf))) {
        visit_sparse_bytes(&bytes, &needed, &mut resolve_line);
    }

    let mut out = Vec::with_capacity(items.len());
    for (idx, item) in items.iter().enumerate() {
        let range = item.get("range").ok_or("missing diagnostic range")?;
        let start = range.get("start").ok_or("missing diagnostic range start")?;
        let end = range.get("end").ok_or("missing diagnostic range end")?;
        let lnum = num(start, "line");
        let end_lnum = num(end, "line");
        let severity = match item.get("severity") {
            Some(Json::Str(s)) if s == "Warning" => Severity::Warn,
            Some(Json::Str(s)) if s == "Information" => Severity::Info,
            Some(Json::Str(s)) if s == "Hint" => Severity::Hint,
            Some(v) => v
                .as_i64()
                .and_then(|n| u8::try_from(n).ok())
                .and_then(Severity::from_u8)
                .unwrap_or(Severity::Error),
            None => Severity::Error,
        };
        let message = match item.get("message") {
            Some(Json::Str(text)) => text.as_str(),
            Some(markup) => {
                util::notify_once(
                    &format!("Unsupported Markup message from LSP client {}", id.0),
                    4,
                );
                markup
                    .get("value")
                    .and_then(Json::as_str)
                    .unwrap_or_default()
            }
            None => return Err("missing diagnostic message".into()),
        };
        let mut entry = Diagnostic::new(buf, lnum, resolved_cols[idx * 2], severity, message);
        entry.end_lnum = end_lnum;
        entry.end_col = resolved_cols[idx * 2 + 1];
        entry.source = item.get("source").and_then(Json::as_str).map(str::to_owned);
        entry.code = match item.get("code") {
            Some(Json::Int(i)) => Some(DiagnosticCode::Int(*i)),
            Some(Json::Str(s)) => Some(DiagnosticCode::Str(s.clone())),
            _ => None,
        };
        for tag in item
            .get("tags")
            .and_then(Json::as_array)
            .unwrap_or_default()
        {
            match tag.as_i64() {
                Some(1) => entry.tags.unnecessary = true,
                Some(2) => entry.tags.deprecated = true,
                Some(tag) => {
                    log::info(&[
                        format!("Unknown DiagnosticTag {tag} from LSP client {}", id.0)
                            .as_str()
                            .into(),
                    ])
                }
                None => {}
            }
        }
        entry.user_data = Some(Object::Dict(vec![(
            "lsp".into(),
            convert::json_to_object(item),
        )]));
        out.push(entry);
    }
    Ok(out)
}

fn handle(
    uri: &str,
    id: ClientId,
    items: &[Json],
    pull: bool,
    identifier: Option<&str>,
) -> Result<(), String> {
    let path = super::client::uri_to_fname(uri);
    if items.is_empty()
        && api::call_function("bufexists", vec![Object::Str(path.clone())])
            .is_ok_and(|v| api::int(&v) == 0)
    {
        return Ok(());
    }
    let buf = api::int(&api::call_function("bufadd", vec![Object::Str(path)])?) as i32;
    let ed = state::editor();
    let enc = state::with_client_ref(id, |c| c.offset_encoding).unwrap_or_default();
    let out = convert_diagnostics(ed.as_ref(), buf, id, enc, items)?;
    diagnostic::set_in_editor(
        diagnostic_namespace(id, pull, identifier) as u32,
        buf,
        out,
        None,
    );
    Ok(())
}

pub(crate) fn on_publish(params: Option<&Json>, ctx: &HandlerContext) -> HandlerOutcome {
    let run = || {
        let params = params.ok_or("missing publishDiagnostics parameters")?;
        let uri = params
            .get("uri")
            .and_then(Json::as_str)
            .ok_or("missing diagnostic URI")?;
        let items = params
            .get("diagnostics")
            .and_then(Json::as_array)
            .ok_or("missing diagnostics")?;
        handle(uri, ctx.client_id, items, false, None)
    };
    match run() {
        Ok(()) => HandlerOutcome::Nothing,
        Err(err) => HandlerOutcome::Failed(err),
    }
}

pub(crate) fn on_diagnostic(
    err: Option<&ResponseError>,
    result: Option<&Json>,
    ctx: &HandlerContext,
) -> HandlerOutcome {
    if let Some(err) = err
        && err.code == -32802
    {
        if err
            .data
            .as_ref()
            .and_then(|data| data.get("retriggerRequest"))
            != Some(&Json::Bool(false))
            && let Err(err) = state::request(
                ctx.client_id,
                &ctx.method,
                ctx.params.clone(),
                None,
                ctx.bufnr,
            )
        {
            return HandlerOutcome::Failed(err);
        }
        return HandlerOutcome::Nothing;
    }
    let Some(result) = result else {
        return HandlerOutcome::Nothing;
    };
    let run = || {
        let buf = ctx.bufnr.ok_or("missing diagnostic context buffer")?;
        let params = ctx
            .params
            .as_ref()
            .ok_or("missing diagnostic request parameters")?;
        let identifier = params.get("identifier").and_then(Json::as_str);
        save_result_id(buf, ctx.client_id, identifier, result);
        if result.get("kind").and_then(Json::as_str) == Some("unchanged") {
            return Ok(());
        }
        let uri = params
            .get("textDocument")
            .and_then(|doc| doc.get("uri"))
            .and_then(Json::as_str)
            .ok_or("missing diagnostic URI")?;
        let items = result
            .get("items")
            .and_then(Json::as_array)
            .ok_or("missing diagnostic items")?;
        handle(uri, ctx.client_id, items, true, identifier)?;
        if let Some(Json::Object(related)) = result.get("relatedDocuments") {
            for (uri, report) in related {
                if report.get("kind").and_then(Json::as_str) == Some("full") {
                    let items = report
                        .get("items")
                        .and_then(Json::as_array)
                        .ok_or("missing diagnostic items")?;
                    handle(uri, ctx.client_id, items, true, identifier)?;
                }
                let buf = Bufnr(util::uri_to_bufnr(uri) as i32);
                DIAGNOSTICS.with_borrow_mut(|state| {
                    state.pull_kind.entry(buf).or_insert(PullKind::Document);
                });
                save_result_id(buf, ctx.client_id, identifier, report);
            }
        }
        Ok(())
    };
    match run() {
        Ok(()) => HandlerOutcome::Nothing,
        Err(err) => HandlerOutcome::Failed(err),
    }
}

fn save_result_id(buf: Bufnr, id: ClientId, identifier: Option<&str>, report: &Json) {
    let key = (buf, id, identifier.map(str::to_owned));
    DIAGNOSTICS.with_borrow_mut(|state| {
        if let Some(value) = report.get("resultId") {
            state.result_ids.insert(key, value.clone());
        } else {
            state.result_ids.remove(&key);
        }
    });
}

pub(crate) fn refresh(buf: Bufnr, id: Option<ClientId>, only_visible: bool) -> Result<(), String> {
    if only_visible {
        let wins = api::call("nvim_list_wins", &[])?;
        if !matches!(wins, Object::Array(wins) if wins.iter().any(|win|
            api::int_of("nvim_win_get_buf", std::slice::from_ref(win)) == Ok(buf.0.into())))
        {
            return Ok(());
        }
    }
    let method = "textDocument/diagnostic";
    let clients = state::get_clients(&ClientFilter {
        bufnr: Some(buf),
        method: Some(method.into()),
        id,
        ..Default::default()
    });
    for &id in &clients {
        let pending = state::with_client_ref(id, |client| {
            client
                .requests
                .iter()
                .filter_map(|(&rid, info)| {
                    (info.bufnr == buf
                        && info.method == method
                        && info.kind == RequestKind::Pending)
                        .then_some(rid)
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
        for rid in pending {
            state::cancel_request(id, rid);
        }
    }
    for id in clients {
        for provider in state::provider_foreach(id, method, Some(buf)) {
            let identifier = provider.get("identifier");
            let key = (
                buf,
                id,
                identifier.and_then(Json::as_str).map(str::to_owned),
            );
            let previous = DIAGNOSTICS.with_borrow(|state| state.result_ids.get(&key).cloned());
            let mut params = vec![(
                "textDocument".into(),
                Json::Object(vec![(
                    "uri".into(),
                    Json::Str(util::uri_from_bufnr(buf.0.into())),
                )]),
            )];
            if let Some(identifier) = identifier {
                params.push(("identifier".into(), identifier.clone()));
            }
            if let Some(previous) = previous {
                params.push(("previousResultId".into(), previous));
            }
            state::request(id, method, Some(Json::Object(params)), None, Some(buf))?;
        }
    }
    Ok(())
}

pub(crate) fn on_registration(id: ClientId, params: Option<&Json>) -> Result<(), String> {
    let buffers = state::with_client_ref(id, |client| {
        client.attached_buffers.keys().copied().collect::<Vec<_>>()
    })
    .unwrap_or_default();
    for &buf in &buffers {
        if state::supports_method(id, "textDocument/diagnostic", Some(buf)) {
            enable(buf)?;
        }
    }
    let registrations = params
        .and_then(|params| params.get("registrations"))
        .and_then(Json::as_array)
        .unwrap_or_default();
    for registration in registrations {
        if registration.get("method").and_then(Json::as_str) == Some("textDocument/diagnostic") {
            for &buf in &buffers {
                refresh(buf, Some(id), false)?;
            }
        }
    }
    Ok(())
}

fn previous_result_ids(id: ClientId, identifier: Option<&str>) -> Json {
    let entries = DIAGNOSTICS.with_borrow(|state| {
        state
            .result_ids
            .iter()
            .filter(|((buf, client, provider), _)| {
                *client == id
                    && provider.as_deref() == identifier
                    && matches!(
                        state.pull_kind.get(buf),
                        Some(PullKind::Document | PullKind::Workspace)
                    )
            })
            .map(|((buf, _, _), value)| (*buf, value.clone()))
            .collect::<Vec<_>>()
    });
    Json::Array(
        entries
            .into_iter()
            .map(|(buf, value)| {
                Json::Object(vec![
                    ("uri".into(), Json::Str(util::uri_from_bufnr(buf.0.into()))),
                    ("value".into(), value),
                ])
            })
            .collect(),
    )
}

fn workspace_report(
    err: Option<&ResponseError>,
    result: Option<&Json>,
    ctx: &HandlerContext,
) -> HandlerOutcome {
    if let Some(err) = err {
        if err.code == -32802
            && err
                .data
                .as_ref()
                .and_then(|data| data.get("retriggerRequest"))
                != Some(&Json::Bool(false))
            && let Err(err) = state::request(
                ctx.client_id,
                "workspace/diagnostic",
                ctx.params.clone(),
                Some(Rc::new(workspace_report)),
                None,
            )
        {
            return HandlerOutcome::Failed(err);
        }
        return HandlerOutcome::Nothing;
    }
    let Some(result) = result else {
        return HandlerOutcome::Nothing;
    };
    let identifier = ctx
        .params
        .as_ref()
        .and_then(|params| params.get("identifier"))
        .and_then(Json::as_str);
    let Some(reports) = result.get("items").and_then(Json::as_array) else {
        return HandlerOutcome::Failed("missing workspace diagnostic reports".into());
    };
    for report in reports {
        let Some(uri) = report.get("uri").and_then(Json::as_str) else {
            return HandlerOutcome::Failed("missing workspace diagnostic URI".into());
        };
        let buf = Bufnr(util::uri_to_bufnr(uri) as i32);
        let kind = DIAGNOSTICS
            .with_borrow_mut(|state| *state.pull_kind.entry(buf).or_insert(PullKind::Workspace));
        if kind == PullKind::Workspace && report.get("kind").and_then(Json::as_str) == Some("full")
        {
            let Some(items) = report.get("items").and_then(Json::as_array) else {
                return HandlerOutcome::Failed("missing diagnostic items".into());
            };
            if let Err(err) = handle(uri, ctx.client_id, items, true, identifier) {
                return HandlerOutcome::Failed(err);
            }
            save_result_id(buf, ctx.client_id, identifier, report);
        }
    }
    HandlerOutcome::Nothing
}

fn request_workspace(id: ClientId) -> Result<(), String> {
    let method = "workspace/diagnostic";
    for provider in state::provider_foreach(id, method, None) {
        let identifier = provider.get("identifier");
        let previous = previous_result_ids(id, identifier.and_then(Json::as_str));
        let mut params = vec![("previousResultIds".into(), previous)];
        if let Some(identifier) = identifier {
            params.push(("identifier".into(), identifier.clone()));
        }
        state::request(
            id,
            method,
            Some(Json::Object(params)),
            Some(Rc::new(workspace_report)),
            None,
        )?;
    }
    Ok(())
}

pub(crate) fn on_refresh(err: Option<&ResponseError>, ctx: &HandlerContext) -> HandlerOutcome {
    if err.is_some() || state::get_client_by_id(ctx.client_id).is_none() {
        return HandlerOutcome::Result(Json::Null);
    }
    if state::supports_method(ctx.client_id, "workspace/diagnostic", None) {
        return match request_workspace(ctx.client_id) {
            Ok(()) => HandlerOutcome::Result(Json::Null),
            Err(err) => HandlerOutcome::Failed(err),
        };
    }
    let buffers = state::with_client_ref(ctx.client_id, |c| {
        c.attached_buffers.keys().copied().collect::<Vec<_>>()
    })
    .unwrap_or_default();
    for buf in buffers.into_iter().filter(|buf| pulls_document(*buf)) {
        if let Err(err) = refresh(buf, None, false) {
            return HandlerOutcome::Failed(err);
        }
    }
    HandlerOutcome::Result(Json::Null)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime_rs::lsp::state::test_support::{FakeBuf, FakeEditor};

    #[test]
    fn rs028_publish_diagnostics_fetches_only_referenced_lines() {
        let ed = FakeEditor::default();
        let mut lines: Vec<String> = (0..1000).map(|i| format!("local x_{i} = {i}")).collect();
        lines[42] = "local 😀 = 1".into();
        ed.add_buf(
            1,
            FakeBuf {
                name: "/w/big.lua".into(),
                lines,
                filetype: "lua".into(),
            },
        );
        ed.lines_fetched.set(0);

        let items = Json::parse(
            br#"[
                {"range":{"start":{"line":0,"character":6},"end":{"line":0,"character":9}},"severity":1,"message":"e1"},
                {"range":{"start":{"line":42,"character":8},"end":{"line":42,"character":12}},"severity":2,"message":"e2"},
                {"range":{"start":{"line":42,"character":6},"end":{"line":42,"character":8}},"severity":3,"message":"e3"},
                {"range":{"start":{"line":500,"character":0},"end":{"line":501,"character":5}},"severity":4,"message":"e4"}
            ]"#,
        )
        .unwrap();
        let arr = items.as_array().unwrap();
        let diags = convert_diagnostics(&ed, 1, ClientId(1), OffsetEncoding::Utf16, arr).unwrap();

        assert_eq!(diags.len(), 4);
        // Distinct referenced lines are {0, 42, 500, 501} = 4 lines (out of 1000).
        let fetched = ed.lines_fetched.get();
        assert!(
            fetched <= 4,
            "RS-028: expected <= 4 distinct lines fetched, got {fetched}"
        );
        // UTF-16 surrogate pair 😀 is 2 UTF-16 units and 4 UTF-8 bytes, so char 8 -> byte 10.
        assert_eq!(diags[1].col, 10);
        assert_eq!(diags[3].lnum, 500);
        assert_eq!(diags[3].end_lnum, 501);
    }

    #[test]
    fn rs028_extract_sparse_lines_stops_at_max_needed() {
        let text = b"line0\nline1\nline2\nline3\nline4";
        let mut got = BTreeMap::new();
        visit_sparse_bytes(text, &[0, 2, 4], &mut |lnum, bytes| {
            got.insert(lnum, String::from_utf8_lossy(bytes).into_owned());
        });
        assert_eq!(got.len(), 3);
        assert_eq!(got[&0], "line0");
        assert_eq!(got[&2], "line2");
        assert_eq!(got[&4], "line4");
    }
}
