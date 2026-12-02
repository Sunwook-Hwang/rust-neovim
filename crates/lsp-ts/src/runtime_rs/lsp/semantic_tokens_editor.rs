//! Native semantic token requests and decoration state.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use crate::api::autocmd::{self, AutocmdOptions};
use crate::script::native::{self, NativeEvent, NativeResult};
use crate::script::{Object, ScriptError, ScriptFn};

use super::buf_feature;
use super::client::{HandlerContext, HandlerOutcome};
use super::json::Json;
use super::semantic_tokens::{Legend, TokenRange, tokens_to_ranges};
use super::state::{self, Bufnr, CancelTimer, ClientFilter};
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
    legend: Legend,
    hl: HlIds,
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
    client_enabled: BTreeMap<ClientId, bool>,
    buffers: BTreeMap<Bufnr, BufferTokens>,
}

thread_local! {
    static HIGHLIGHTER: RefCell<Highlighter> = RefCell::default();
}

fn with_client<T>(id: ClientId, buf: Bufnr, f: impl FnOnce(&mut ClientTokens) -> T) -> Option<T> {
    HIGHLIGHTER.with_borrow_mut(|state| state.buffers.get_mut(&buf)?.clients.get_mut(&id).map(f))
}

fn marker(value: Object) -> Option<bool> {
    (!matches!(value, Object::Nil)).then(|| value.is_truthy())
}

fn global_enabled() -> bool {
    marker(api::global_var(ENABLED)).unwrap_or(true)
}

fn resolve_buf(buf: Bufnr) -> Bufnr {
    Bufnr(api::resolve_buf(Some(i64::from(buf.0))) as i32)
}

/// `vim.lsp.semantic_tokens.is_enabled({ bufnr, client_id })`.
pub fn is_enabled(buf: Option<Bufnr>, client: Option<ClientId>) -> bool {
    let global = global_enabled();
    let buffer = buf.and_then(|buf| marker(api::buf_var(resolve_buf(buf).0.into(), ENABLED)));
    let client =
        client.and_then(|id| HIGHLIGHTER.with_borrow(|h| h.client_enabled.get(&id).copied()));
    client.unwrap_or(global) && buffer.unwrap_or(global)
}

/// `vim.lsp.semantic_tokens.enable(enable, { bufnr, client_id })`.
pub fn enable(enable: bool, buf: Option<Bufnr>, client: Option<ClientId>) -> Result<(), String> {
    let buf = buf.map(resolve_buf);
    if let Some(buf) = buf
        && !state::editor().buf_is_valid(buf)
    {
        return Err(format!("Invalid buffer id: {}", buf.0));
    }

    // Reconcile the scoped providers against the old markers before writing the new marker.
    for id in state::get_clients(&ClientFilter {
        id: client,
        bufnr: buf,
        ..Default::default()
    }) {
        let buffers: Vec<_> = match buf {
            Some(buf) => vec![buf],
            None => state::with_client_ref(id, |c| c.attached_buffers.keys().copied().collect())
                .unwrap_or_default(),
        };
        for buf in buffers {
            if enable != is_enabled(Some(buf), Some(id)) {
                if enable {
                    attach_tokens(id, buf)?;
                } else {
                    detach(id, buf);
                }
            }
        }
    }

    let global = global_enabled();
    if let Some(id) = client {
        HIGHLIGHTER.with_borrow_mut(|h| {
            if global == enable {
                h.client_enabled.remove(&id);
            } else if state::get_client_by_id(id).is_some() {
                h.client_enabled.insert(id, enable);
            }
        });
    } else if let Some(buf) = buf {
        let key = [Object::Int(buf.0.into()), Object::Str(ENABLED.into())];
        if global == enable {
            let _ = api::call("nvim_buf_del_var", &key);
        } else {
            let [buf, name] = key;
            api::call("nvim_buf_set_var", &[buf, name, Object::Bool(enable)])?;
        }
    } else {
        api::call(
            "nvim_set_var",
            &[Object::Str(ENABLED.into()), Object::Bool(enable)],
        )?;
        if let Object::Array(bufs) = api::call("nvim_list_bufs", &[])? {
            for b in bufs {
                let buf = Bufnr(api::int(&b) as i32);
                if buf_feature::is_loaded(buf)
                    && marker(api::buf_var(buf.0.into(), ENABLED)) == Some(enable)
                {
                    let _ = api::call("nvim_buf_del_var", &[b, Object::Str(ENABLED.into())]);
                }
            }
        }
        HIGHLIGHTER.with_borrow_mut(|h| {
            h.client_enabled
                .retain(|id, flag| *flag != enable && state::get_client_by_id(*id).is_some());
        });
    }
    Ok(())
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

pub fn attach(id: ClientId, buf: Bufnr) -> Result<(), String> {
    if !is_enabled(Some(buf), Some(id)) {
        return Ok(());
    }
    attach_tokens(id, buf)
}

fn attach_tokens(id: ClientId, buf: Bufnr) -> Result<(), String> {
    if !state::buf_is_attached(buf, id) || !state::supports_method(id, METHOD, Some(buf)) {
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
        legend: Legend::default(),
        hl: HlIds::default(),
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

pub fn detach(id: ClientId, buf: Bufnr) {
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

pub fn refresh(err: Option<&rpc::ResponseError>, ctx: &HandlerContext) -> HandlerOutcome {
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
        if client.legend != legend {
            client.hl = HlIds::default();
            client.legend = legend;
        }
        let cache = &mut client.cache;
        let data = token_data(result, &cache.data).ok_or("invalid semantic token response")?;
        let version_changed = cache.version != Some(version);
        let mut tokens = if version_changed {
            Vec::new()
        } else {
            cache.tokens.clone()
        };
        tokens_to_ranges(&data, &lines, &client.legend, enc, &mut tokens)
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

/// Highlight ids for one legend and filetype, resolved on first use as
/// `nvim_buf_set_extmark` resolves `hl_group` names (0 = not resolved yet).
#[derive(Default)]
struct HlIds {
    filetype: String,
    ids: Vec<i32>,
}

impl HlIds {
    /// Slot layout: types, then modifiers, then type x modifier.
    fn id(&mut self, legend: &Legend, slot: usize) -> i32 {
        let types = legend.token_types.len();
        let mods = legend.token_modifiers.len();
        if self.ids.len() != types * (mods + 1) + mods {
            self.ids = vec![0; types * (mods + 1) + mods];
        }
        if self.ids[slot] == 0 {
            let ft = &self.filetype;
            let name = if slot < types {
                format!("@lsp.type.{}.{ft}", legend.token_types[slot])
            } else if slot < types + mods {
                format!("@lsp.mod.{}.{ft}", legend.token_modifiers[slot - types])
            } else {
                let (kind, modifier) = ((slot - types - mods) / mods, (slot - types - mods) % mods);
                let (kind, modifier) =
                    (&legend.token_types[kind], &legend.token_modifiers[modifier]);
                format!("@lsp.typemod.{kind}.{modifier}.{ft}")
            };
            self.ids[slot] = host::hl_id(&name);
        }
        self.ids[slot]
    }
}

/// `vim.list.bisect` over `tokens` (1-based `lo`/`hi`, as upstream); `right`
/// says whether the probed token lies before the searched position.
fn bisect(tokens: &[TokenRange], mut lo: usize, right: impl Fn(&TokenRange) -> bool) -> usize {
    let mut hi = tokens.len() + 1;
    while lo < hi {
        let mid = (lo + hi) >> 1;
        if right(&tokens[mid - 1]) {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo
}

fn token_update(id: ClientId, token: &TokenRange, legend: &Legend) -> Json {
    let names = |bits: u64| {
        (0..64)
            .filter(|bit| bits >> bit & 1 == 1)
            .filter_map(|bit| legend.token_modifiers.get(bit))
            .map(|name| (name.clone(), Json::Bool(true)))
            .collect()
    };
    let kind = legend.token_types.get(token.token_type as usize);
    Json::Object(vec![
        ("client_id".into(), Json::Int(id.0.into())),
        (
            "token".into(),
            Json::Object(vec![
                ("line".into(), Json::Int(token.line)),
                ("start_col".into(), Json::Int(token.start_col as i64)),
                ("end_line".into(), Json::Int(token.end_line)),
                ("end_col".into(), Json::Int(token.end_col as i64)),
                ("type".into(), Json::Str(kind.cloned().unwrap_or_default())),
                ("marked".into(), Json::Bool(true)),
                ("modifiers".into(), Json::Object(names(token.modifiers))),
            ]),
        ),
    ])
}

/// `STHighlighter:on_win`: marks every visible, unfolded, unmarked token of
/// the current result with persistent extmarks, in upstream's order.
fn draw(buf: Bufnr, top: i64, bottom: i64) -> Result<(), String> {
    let version = state::buf_version(buf);
    let buffer = host::buffer(buf);
    if buffer.is_null() {
        return Ok(());
    }
    let fire = host::has_token_update();
    for id in clients(buf) {
        let Some((namespace, clear_first, first, last)) = with_client(id, buf, |client| {
            let cache = &mut client.cache;
            if cache.version != Some(version) {
                return None;
            }
            let clear_first = !std::mem::replace(&mut cache.namespace_cleared, true);
            let first = bisect(&cache.tokens, 1, |t| t.end_line < top);
            let last = bisect(&cache.tokens, first, |t| t.line <= bottom) - 1;
            Some((client.namespace, clear_first, first, last))
        })
        .flatten() else {
            continue;
        };
        if clear_first {
            clear(buf, namespace)?;
        }
        let mut next = first;
        let mut foldend = None;
        let mut ft = None;
        while next <= last {
            // One borrow until a token needs `LspTokenUpdate`; the autocmd
            // runs outside it, between this token and the next, as upstream.
            let step = with_client(id, buf, |client| {
                if client.cache.version != Some(version) {
                    return Ok(None);
                }
                while next <= last.min(client.cache.tokens.len()) {
                    let token = &mut client.cache.tokens[next - 1];
                    next += 1;
                    let lnum = token.line as i32 + 1;
                    // `check_fold`: a fold's first line counts once, later tokens
                    // up to `foldclosedend` count as folded.
                    let folded = match foldend {
                        Some(end) if lnum <= end => true,
                        _ => match host::closed_fold(lnum) {
                            None => {
                                foldend = None;
                                false
                            }
                            Some((start, end)) => {
                                foldend = Some(end);
                                start != lnum
                            }
                        },
                    };
                    if folded || token.marked {
                        continue;
                    }
                    if token.line < 0 || token.end_line < 0 {
                        return Err("Invalid 'line': out of range".to_owned());
                    }
                    let ft: &String = ft.get_or_insert_with(|| state::editor().filetype(buf));
                    if client.hl.filetype != *ft {
                        client.hl = HlIds {
                            filetype: ft.clone(),
                            ids: Vec::new(),
                        };
                    }
                    let legend = &client.legend;
                    let types = legend.token_types.len();
                    let mods = legend.token_modifiers.len();
                    let kind = token.token_type as usize;
                    let hl = client.hl.id(legend, kind);
                    host::set_mark(buffer, namespace, token, hl, 125);
                    for bit in (0..mods.min(64)).filter(|bit| token.modifiers >> bit & 1 == 1) {
                        let hl = client.hl.id(legend, types + bit);
                        host::set_mark(buffer, namespace, token, hl, 126);
                        let hl = client.hl.id(legend, types + mods + kind * mods + bit);
                        host::set_mark(buffer, namespace, token, hl, 127);
                    }
                    token.marked = true;
                    if fire {
                        return Ok(Some(token_update(id, token, legend)));
                    }
                }
                Ok(None)
            });
            match step.transpose()?.flatten() {
                Some(data) => state::editor().exec_autocmds("LspTokenUpdate", Some(buf), data),
                None => break,
            }
        }
    }
    Ok(())
}

#[cfg(not(test))]
mod host {
    use core::ffi::c_void;
    use core::ptr;

    use super::super::state::Bufnr;
    use super::TokenRange;
    use crate::decoration::{ApiError, InlineData, InlineDecoration, InlineHighlight};

    /// Upstream `EVENT_LSPTOKENUPDATE`.
    const LSP_TOKEN_UPDATE: i32 = 81;

    pub fn buffer(buf: Bufnr) -> *mut c_void {
        let mut err = ApiError {
            kind: -1,
            message: ptr::null_mut(),
        };
        // SAFETY: the API host lives for the process; `err` is local.
        unsafe {
            crate::api::helpers::reovim_api_find_buffer_by_handle(
                &raw const crate::api::helpers::reovim_api_helpers_host,
                buf.0,
                (&raw mut err).cast(),
            )
        }
    }

    pub fn has_token_update() -> bool {
        // SAFETY: the autocmd tables live for the process (editor main thread).
        unsafe { crate::autocmd::dispatch::direct::has_event(LSP_TOKEN_UPDATE) }
    }

    /// `foldclosed(lnum)`, `foldclosedend(lnum)`: upstream asks `vim.fn`,
    /// which reads the current window.
    pub fn closed_fold(lnum: i32) -> Option<(i32, i32)> {
        // SAFETY: fold hosts and the current window are live on the main thread.
        unsafe { crate::fold::finish::closed_fold(lnum) }
    }

    /// The id `nvim_buf_set_extmark` gives `hl_group = name` (creates the group).
    pub fn hl_id(name: &str) -> i32 {
        // SAFETY: `name` is `len` readable bytes.
        unsafe {
            crate::upcalls_l4_display::reovim_upcall_l4d_hg_syn_check_group(
                name.as_ptr(),
                name.len(),
            )
        }
    }

    /// `nvim_buf_set_extmark(buf, ns, line, start_col, { end_line, end_col,
    /// hl_group, priority, strict = false })` with the clamping it applies.
    pub fn set_mark(b: *mut c_void, ns: u32, token: &TokenRange, hl: i32, priority: u16) {
        let storage = crate::api::helpers::helpers_hf::storage();
        // SAFETY: `b` is a live buffer (looked up this redraw); rows passed to
        // the memline are within its line count.
        unsafe {
            let count = *b.byte_add(crate::api::helpers::BUFFER_LINES).cast::<i32>() as i64;
            let len = |row: i64| {
                if row < count {
                    crate::storage::memline::reovim_ml_get_length(b, row as i32 + 1, storage) as i64
                } else {
                    0
                }
            };
            let line = token.line.min(count);
            let col = (token.start_col as i64).min(len(line));
            let mut end_line = token.end_line;
            if end_line > count {
                end_line = line;
            }
            let end_col = (token.end_col as i64).min(len(end_line));
            let decor = InlineDecoration {
                ext: false,
                data: InlineData {
                    highlight: InlineHighlight {
                        flags: 0,
                        priority,
                        highlight: hl,
                        conceal_char: 0,
                    },
                },
            };
            crate::upcalls_l4_display::reovim_upcall_l4d_em_set(
                b,
                ns,
                ptr::null_mut(),
                line as i32,
                col as i32,
                end_line as i32,
                end_col as i32,
                decor,
                if hl > 0 { 1 << 8 } else { 0 },
                true,
                false,
                false,
                false,
                ptr::null_mut(),
            );
        }
    }
}

// The Rust unit-test binary has no editor runtime.
#[cfg(test)]
mod host {
    use super::super::state::Bufnr;
    use super::TokenRange;

    pub fn buffer(_: Bufnr) -> *mut core::ffi::c_void {
        core::ptr::null_mut()
    }
    pub fn has_token_update() -> bool {
        false
    }
    pub fn closed_fold(_: i32) -> Option<(i32, i32)> {
        None
    }
    pub fn hl_id(_: &str) -> i32 {
        0
    }
    pub fn set_mark(_: *mut core::ffi::c_void, _: u32, _: &TokenRange, _: i32, _: u16) {}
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
