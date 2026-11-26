//! Native semantic token requests and decoration state.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use crate::api::autocmd::{self, AutocmdOptions};
use crate::script::native::{self, NativeEvent, NativeResult};
use crate::script::{Object, ScriptError, ScriptFn};

use super::client::{HandlerContext, HandlerOutcome};
use super::json::Json;
use super::semantic_tokens::{Legend, TokenRange, tokens_to_ranges};
use super::state::{self, Bufnr, CancelTimer};
use super::{ClientId, api, convert, log, rpc};

const METHOD: &str = "textDocument/semanticTokens";
const FULL: &str = "textDocument/semanticTokens/full";
const DELTA: &str = "textDocument/semanticTokens/full/delta";
const RANGE: &str = "textDocument/semanticTokens/range";
const ENABLED: &str = "_lsp_enabled_semantic_tokens";

#[derive(Default)]
struct ResultCache {
    version: Option<i64>,
    result_id: Option<String>,
    data: Vec<i64>,
    tokens: Vec<TokenRange>,
    namespace_cleared: bool,
}

#[derive(Clone, Copy, Default)]
struct Pending {
    id: Option<i64>,
    version: Option<i64>,
}

struct ClientTokens {
    namespace: u32,
    range: bool,
    delta: bool,
    has_full: bool,
    pending: Pending,
    pending_range: Pending,
    cache: ResultCache,
}

impl ClientTokens {
    fn request(&mut self, range: bool) -> &mut Pending {
        if range {
            &mut self.pending_range
        } else {
            &mut self.pending
        }
    }

    fn cancel(&mut self) -> [Option<i64>; 2] {
        [
            std::mem::take(&mut self.pending).id,
            std::mem::take(&mut self.pending_range).id,
        ]
    }
}

#[derive(Default)]
struct BufferTokens {
    clients: BTreeMap<ClientId, ClientTokens>,
    autocmds: Vec<i64>,
    timer: Option<CancelTimer>,
}

#[derive(Default)]
struct Highlighter {
    installed: bool,
    buffers: BTreeMap<Bufnr, BufferTokens>,
}

thread_local! {
    static HIGHLIGHTER: RefCell<Highlighter> = RefCell::default();
}

fn with_client<T>(id: ClientId, buf: Bufnr, f: impl FnOnce(&mut ClientTokens) -> T) -> Option<T> {
    HIGHLIGHTER.with_borrow_mut(|state| state.buffers.get_mut(&buf)?.clients.get_mut(&id).map(f))
}

pub(super) fn is_enabled(buf: Option<Bufnr>) -> bool {
    let global = api::global_var(ENABLED);
    let global = matches!(global, Object::Nil) || global.is_truthy();
    global
        && buf.is_none_or(|buf| match api::buf_var(buf.0.into(), ENABLED) {
            Object::Nil => true,
            value => value.is_truthy(),
        })
}

fn install_provider() -> Result<(), String> {
    if HIGHLIGHTER.with_borrow(|state| state.installed) {
        return Ok(());
    }
    let ns = state::editor().create_namespace("nvim.lsp.semantic_tokens");
    let callback = native::register(|event| {
        let NativeEvent::Call(
            [
                _,
                _,
                Object::Int(buf),
                Object::Int(top),
                Object::Int(bottom),
            ],
        ) = event
        else {
            return NativeResult::Keep;
        };
        match draw(Bufnr(*buf as i32), *top, *bottom) {
            Ok(()) => NativeResult::Keep,
            Err(err) => NativeResult::Error(ScriptError::new(err)),
        }
    });
    crate::decoration_provider::set_on_win(ns, Some(ScriptFn::native(callback)))?;
    HIGHLIGHTER.with_borrow_mut(|state| state.installed = true);
    Ok(())
}

pub(super) fn attach(id: ClientId, buf: Bufnr) -> Result<(), String> {
    if !state::buf_is_attached(buf, id)
        || !state::supports_method(id, METHOD, Some(buf))
        || !is_enabled(Some(buf))
    {
        return Ok(());
    }
    if with_client(id, buf, |_| ()).is_some() {
        return Ok(());
    }
    install_provider()?;
    if HIGHLIGHTER.with_borrow(|state| !state.buffers.contains_key(&buf)) {
        let mut ids = Vec::new();
        for event in ["BufWinEnter", "WinScrolled", "LspNotify"] {
            let cb = native::register(move |payload| {
                if event == "LspNotify" {
                    if let NativeEvent::Autocmd(event) = payload
                        && let Some(Object::Str(method)) = convert::field(&event.data, "method")
                    {
                        notified(buf, method);
                    }
                } else if event == "WinScrolled" {
                    if HIGHLIGHTER.with_borrow(|state| {
                        state.buffers.get(&buf).is_some_and(|tokens| {
                            tokens.clients.values().any(|tokens| tokens.range)
                        })
                    }) {
                        debounce(buf);
                    }
                } else {
                    send(buf);
                }
                NativeResult::Keep
            });
            match autocmd::create_autocmd(
                &[event],
                AutocmdOptions {
                    buffer: Some(buf.0),
                    ..Default::default()
                },
                ScriptFn::native(cb),
            ) {
                Ok(id) => ids.push(id),
                Err(err) => {
                    remove_autocmds(ids);
                    return Err(err);
                }
            }
        }
        HIGHLIGHTER.with_borrow_mut(|state| {
            state.buffers.entry(buf).or_default().autocmds = ids;
        });
    }
    let tokens = ClientTokens {
        namespace: state::editor().create_namespace(&format!("nvim.lsp.semantic_tokens:{}", id.0)),
        range: state::supports_method(id, RANGE, Some(buf)),
        delta: state::supports_method(id, DELTA, Some(buf)),
        has_full: false,
        pending: Pending::default(),
        pending_range: Pending::default(),
        cache: ResultCache::default(),
    };
    HIGHLIGHTER.with_borrow_mut(|state| {
        state
            .buffers
            .entry(buf)
            .or_default()
            .clients
            .insert(id, tokens);
    });
    send(buf);
    Ok(())
}

fn remove_autocmds(ids: Vec<i64>) {
    for id in ids {
        let _ = api::call("nvim_del_autocmd", &[Object::Int(id)]);
    }
}

fn cancel(id: ClientId, pending: [Option<i64>; 2]) {
    for request in pending.into_iter().flatten() {
        state::cancel_request(id, request);
    }
}

pub(super) fn detach(id: ClientId, buf: Bufnr) {
    let (client, buffer) = HIGHLIGHTER.with_borrow_mut(|state| {
        let Some(buffer) = state.buffers.get_mut(&buf) else {
            return (None, None);
        };
        let client = buffer.clients.remove(&id);
        let buffer = buffer
            .clients
            .is_empty()
            .then(|| state.buffers.remove(&buf))
            .flatten();
        (client, buffer)
    });
    if let Some(mut client) = client {
        cancel(id, client.cancel());
        let _ = clear(buf, client.namespace);
    }
    if let Some(buffer) = buffer {
        if let Some(stop) = buffer.timer {
            stop();
        }
        remove_autocmds(buffer.autocmds);
    }
}

fn stop_timer(buf: Bufnr) {
    let stop = HIGHLIGHTER.with_borrow_mut(|state| state.buffers.get_mut(&buf)?.timer.take());
    if let Some(stop) = stop {
        stop();
    }
}

fn debounce(buf: Bufnr) {
    stop_timer(buf);
    let stop = state::editor().start_timer(200, Box::new(move || send(buf)));
    HIGHLIGHTER.with_borrow_mut(|state| {
        if let Some(buffer) = state.buffers.get_mut(&buf) {
            buffer.timer = Some(stop);
        }
    });
}

fn clients(buf: Bufnr) -> Vec<ClientId> {
    HIGHLIGHTER
        .with_borrow(|state| {
            state
                .buffers
                .get(&buf)
                .map(|buffer| buffer.clients.keys().copied().collect())
        })
        .unwrap_or_default()
}

fn notified(buf: Bufnr, method: &str) {
    match method {
        "textDocument/didOpen" | "textDocument/didChange" => send(buf),
        "textDocument/didClose" => {
            for id in clients(buf) {
                if let Some((namespace, pending)) = with_client(id, buf, |client| {
                    client.cache = ResultCache::default();
                    client.has_full = false;
                    (client.namespace, client.cancel())
                }) {
                    cancel(id, pending);
                    let _ = clear(buf, namespace);
                }
            }
        }
        _ => {}
    }
}

fn windows(buf: Bufnr) -> Vec<Object> {
    match api::call_function("win_findbuf", vec![Object::Int(buf.0.into())]) {
        Ok(Object::Array(windows)) => windows,
        _ => Vec::new(),
    }
}

pub(super) fn refresh(err: Option<&rpc::ResponseError>, ctx: &HandlerContext) -> HandlerOutcome {
    if err.is_none() {
        let id = ctx.client_id;
        let buffers = state::with_client_ref(id, |c| {
            c.attached_buffers.keys().copied().collect::<Vec<_>>()
        })
        .unwrap_or_default();
        for buf in buffers {
            if let Some(pending) = with_client(id, buf, |client| {
                client.cache.version = None;
                client.has_full = false;
                client.cancel()
            }) {
                cancel(id, pending);
                if !windows(buf).is_empty() {
                    debounce(buf);
                }
            }
        }
    }
    HandlerOutcome::Result(Json::Null)
}

fn send(buf: Bufnr) {
    stop_timer(buf);
    let version = state::buf_version(buf);
    for id in clients(buf) {
        let Some((send_range, full)) = with_client(id, buf, |client| {
            let send_full = (!client.has_full || client.cache.version != Some(version))
                && client.pending.version != Some(version);
            let previous = client.cache.result_id.clone().filter(|_| client.delta);
            (
                client.range && !client.has_full,
                send_full.then_some(previous),
            )
        }) else {
            continue;
        };
        if send_range {
            send_request(id, buf, version, RANGE, None);
        }
        if let Some(previous) = full {
            let method = if previous.is_some() { DELTA } else { FULL };
            send_request(id, buf, version, method, previous);
        }
    }
}

fn overscan_range(buf: Bufnr) -> Json {
    let line_count = api::int_of("nvim_buf_line_count", &[Object::Int(buf.0.into())]).unwrap_or(0);
    let mut start: Option<i64> = None;
    let mut end: Option<i64> = None;
    for win in windows(buf) {
        let Ok(Object::Array(info)) = api::call_function("getwininfo", vec![win]) else {
            continue;
        };
        let Some(info) = info.first() else { continue };
        let field = |key| convert::field(info, key).map_or(0, api::int);
        let low = (field("topline") - 1 - field("height")).max(0);
        let high = (field("botline") + field("height")).min(line_count);
        start = Some(start.map_or(low, |s| s.min(low)));
        end = Some(end.map_or(high, |e| e.max(high)));
    }
    let pos = |line: Option<i64>| {
        Json::Object(vec![
            ("line".into(), Json::Int(line.unwrap_or(0))),
            ("character".into(), Json::Int(0)),
        ])
    };
    Json::Object(vec![("start".into(), pos(start)), ("end".into(), pos(end))])
}

fn send_request(id: ClientId, buf: Bufnr, version: i64, method: &str, previous: Option<String>) {
    let range = method == RANGE;
    let Some(stale) = with_client(id, buf, |client| std::mem::take(client.request(range)).id)
    else {
        return;
    };
    if let Some(stale) = stale {
        state::cancel_request(id, stale);
    }
    let uri = super::util::uri_from_bufnr(buf.0.into());
    let mut params = vec![(
        "textDocument".into(),
        Json::Object(vec![("uri".into(), Json::Str(uri))]),
    )];
    if range {
        params.push(("range".into(), overscan_range(buf)));
    }
    if let Some(previous) = previous {
        params.push(("previousResultId".into(), Json::Str(previous)));
    }
    let handler = Rc::new(
        move |err: Option<&rpc::ResponseError>, result: Option<&Json>, ctx: &HandlerContext| {
            if let Err(message) = receive(id, buf, version, range, err, result, ctx.request_id) {
                log::error(&["semantic_tokens".into(), message.as_str().into()]);
            }
            HandlerOutcome::Nothing
        },
    );
    match state::request(
        id,
        method,
        Some(Json::Object(params)),
        Some(handler),
        Some(buf),
    ) {
        Ok(Some(request)) => {
            with_client(id, buf, |client| {
                *client.request(range) = Pending {
                    id: Some(request),
                    version: Some(version),
                };
            });
        }
        Ok(None) => {}
        Err(err) => log::error(&["semantic_tokens".into(), err.as_str().into()]),
    }
}

fn string_array(value: Option<&Json>) -> Option<Vec<String>> {
    value?
        .as_array()?
        .iter()
        .map(|item| item.as_str().map(str::to_owned))
        .collect()
}

fn receive(
    id: ClientId,
    buf: Bufnr,
    version: i64,
    range: bool,
    err: Option<&rpc::ResponseError>,
    result: Option<&Json>,
    request: Option<i64>,
) -> Result<(), String> {
    let Some(accept) = with_client(id, buf, |client| {
        let pending = client.request(range);
        if pending.id != request || pending.version != Some(version) {
            return false;
        }
        *pending = Pending::default();
        !range || !client.has_full
    }) else {
        return Ok(());
    };
    if !accept || !state::editor().buf_is_valid(buf) {
        return Ok(());
    }
    if let Some(err) = err {
        return Err(err.message.clone());
    }
    let Some(result) = result.filter(|result| !result.is_null()) else {
        return Ok(());
    };
    let Some(provider) = state::provider_foreach(id, METHOD, Some(buf))
        .into_iter()
        .next()
    else {
        return Ok(());
    };
    let legend = provider
        .get("legend")
        .ok_or("missing semantic token legend")?;
    let legend = Legend {
        token_types: string_array(legend.get("tokenTypes")).ok_or("invalid token types")?,
        token_modifiers: string_array(legend.get("tokenModifiers"))
            .ok_or("invalid token modifiers")?,
    };
    let Some(enc) = state::with_client_ref(id, |client| client.offset_encoding) else {
        return Ok(());
    };
    let lines = state::editor().buf_lines(buf);
    if let Some(result) = with_client(id, buf, |client| {
        let cache = &mut client.cache;
        let data = token_data(result, &cache.data).ok_or("invalid semantic token response")?;
        let version_changed = cache.version != Some(version);
        let mut tokens = if version_changed {
            Vec::new()
        } else {
            cache.tokens.clone()
        };
        tokens_to_ranges(&data, &lines, &legend, enc, &mut tokens)
            .map_err(|_| "invalid semantic token data")?;
        cache.tokens = tokens;
        cache.version = Some(version);
        if version_changed {
            cache.namespace_cleared = false;
        }
        if !range {
            cache.data = data;
            cache.result_id = result
                .get("resultId")
                .and_then(Json::as_str)
                .map(str::to_owned);
            client.has_full = true;
        }
        Ok::<_, &'static str>(())
    }) {
        result?;
    }
    api::call(
        "nvim__redraw",
        &[Object::Dict(vec![
            ("buf".into(), Object::Int(buf.0.into())),
            ("valid".into(), Object::Bool(true)),
        ])],
    )?;
    Ok(())
}

fn token_data(result: &Json, prior: &[i64]) -> Option<Vec<i64>> {
    let ints = |value: &Json| {
        value
            .as_array()?
            .iter()
            .map(Json::as_i64)
            .collect::<Option<Vec<_>>>()
    };
    let Some(edits) = result.get("edits") else {
        return ints(result.get("data")?);
    };
    let mut edits = edits
        .as_array()?
        .iter()
        .map(|edit| {
            let start = usize::try_from(edit.get("start")?.as_i64()?).ok()?;
            let delete = usize::try_from(edit.get("deleteCount")?.as_i64()?).ok()?;
            Some((
                start,
                delete,
                edit.get("data")
                    .map(ints)
                    .unwrap_or_else(|| Some(Vec::new()))?,
            ))
        })
        .collect::<Option<Vec<_>>>()?;
    edits.sort_by_key(|edit| edit.0);
    let mut data = Vec::new();
    let mut cursor = 0;
    for (start, delete, insert) in edits {
        data.extend_from_slice(prior.get(cursor..start)?);
        data.extend(insert);
        cursor = start.checked_add(delete)?;
    }
    data.extend_from_slice(prior.get(cursor..)?);
    Some(data)
}

fn clear(buf: Bufnr, namespace: u32) -> Result<(), String> {
    api::call(
        "nvim_buf_clear_namespace",
        &[
            Object::Int(buf.0.into()),
            Object::Int(namespace.into()),
            Object::Int(0),
            Object::Int(-1),
        ],
    )
    .map(drop)
}

fn mark(
    buf: Bufnr,
    namespace: u32,
    token: &TokenRange,
    group: String,
    priority: i64,
) -> Result<(), String> {
    api::call(
        "nvim_buf_set_extmark",
        &[
            Object::Int(buf.0.into()),
            Object::Int(namespace.into()),
            Object::Int(token.line),
            Object::Int(token.start_col as i64),
            Object::Dict(vec![
                ("end_line".into(), Object::Int(token.end_line)),
                ("end_col".into(), Object::Int(token.end_col as i64)),
                ("hl_group".into(), Object::Str(group)),
                ("priority".into(), Object::Int(priority)),
                ("strict".into(), Object::Bool(false)),
            ]),
        ],
    )
    .map(drop)
}

fn draw(buf: Bufnr, top: i64, bottom: i64) -> Result<(), String> {
    let version = state::buf_version(buf);
    for id in clients(buf) {
        let Some((namespace, clear_first, candidates)) = with_client(id, buf, |client| {
            let cache = &mut client.cache;
            if cache.version != Some(version) {
                return None;
            }
            let clear_first = !std::mem::replace(&mut cache.namespace_cleared, true);
            let end = cache.tokens.partition_point(|token| token.line <= bottom);
            let candidates = cache.tokens[..end]
                .iter()
                .enumerate()
                .filter(|(_, token)| token.end_line >= top && !token.marked)
                .map(|(index, token)| (index, token.clone()))
                .collect::<Vec<_>>();
            Some((client.namespace, clear_first, candidates))
        })
        .flatten() else {
            continue;
        };
        if clear_first {
            clear(buf, namespace)?;
        }
        if candidates.is_empty() {
            continue;
        }
        let ft = state::editor().filetype(buf);
        for (index, token) in candidates {
            if !with_client(id, buf, |client| client.cache.version == Some(version))
                .unwrap_or(false)
            {
                break;
            }
            let line = token.line + 1;
            let folded = api::call_function("foldclosed", vec![Object::Int(line)])
                .map(|value| api::int(&value))
                .unwrap_or(-1);
            if folded != -1 && folded != line {
                continue;
            }
            let kind = &token.token_type;
            mark(
                buf,
                namespace,
                &token,
                format!("@lsp.type.{kind}.{ft}"),
                125,
            )?;
            for modifier in &token.modifiers {
                mark(
                    buf,
                    namespace,
                    &token,
                    format!("@lsp.mod.{modifier}.{ft}"),
                    126,
                )?;
                mark(
                    buf,
                    namespace,
                    &token,
                    format!("@lsp.typemod.{kind}.{modifier}.{ft}"),
                    127,
                )?;
            }
            with_client(id, buf, |client| {
                if let Some(token) = client.cache.tokens.get_mut(index) {
                    token.marked = true;
                }
            });
            state::editor().exec_autocmds(
                "LspTokenUpdate",
                Some(buf),
                Json::Object(vec![
                    ("client_id".into(), Json::Int(id.0.into())),
                    (
                        "token".into(),
                        Json::Object(vec![
                            ("line".into(), Json::Int(token.line)),
                            ("start_col".into(), Json::Int(token.start_col as i64)),
                            ("end_line".into(), Json::Int(token.end_line)),
                            ("end_col".into(), Json::Int(token.end_col as i64)),
                            ("type".into(), Json::Str(token.token_type)),
                            ("marked".into(), Json::Bool(true)),
                            (
                                "modifiers".into(),
                                Json::Object(
                                    token
                                        .modifiers
                                        .into_iter()
                                        .map(|name| (name, Json::Bool(true)))
                                        .collect(),
                                ),
                            ),
                        ]),
                    ),
                ]),
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delta_edits_address_the_previous_array() {
        let edits = Json::parse(br#"{"edits":[{"start":4,"deleteCount":1},{"start":1,"deleteCount":2,"data":[9,8,7]}]}"#).unwrap();
        assert_eq!(
            token_data(&edits, &[0, 1, 2, 3, 4, 5]),
            Some(vec![0, 9, 8, 7, 3, 5])
        );
        assert_eq!(token_data(&edits, &[0, 1]), None);
    }
}
