//! Editor state for LSP line folding.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use crate::api::autocmd::{self, AutocmdOptions};
use crate::script::native::{self, NativeEvent, NativeResult};
use crate::script::{Object, ScriptFn};

use super::client::{HandlerContext, HandlerOutcome};
use super::json::Json;
use super::rpc::ResponseError;
use super::state::{self, Bufnr, ClientFilter};
use super::{ClientId, api, convert, log, util};

const METHOD: &str = "textDocument/foldingRange";

struct FoldingRange {
    start: usize,
    end: usize,
    kind: Option<String>,
    text: Option<String>,
}

impl FoldingRange {
    fn decode(value: &Json, lines: usize) -> Option<Self> {
        let start = usize::try_from(value.get("startLine")?.as_i64()?).ok()?;
        let end = usize::try_from(value.get("endLine")?.as_i64()?).ok()?;
        (start < end && end < lines).then(|| Self {
            start,
            end,
            kind: value.get("kind").and_then(Json::as_str).map(str::to_owned),
            text: value
                .get("collapsedText")
                .and_then(Json::as_str)
                .map(str::to_owned),
        })
    }
}

#[derive(Default)]
struct ClientFolds {
    requested: Option<i64>,
    request_id: Option<i64>,
    received: Option<i64>,
    ranges: Vec<FoldingRange>,
}

#[derive(Default)]
struct BufferFolds {
    autocmds: Vec<i64>,
    clients: BTreeMap<ClientId, ClientFolds>,
    levels: Vec<(i64, Option<char>)>,
    text: BTreeMap<usize, String>,
    pending_closes: BTreeSet<(i64, String)>,
    dirty: bool,
}

impl BufferFolds {
    fn evaluate(&mut self, lines: usize) {
        let ranges = self
            .clients
            .values()
            .flat_map(|client| &client.ranges)
            .filter(|range| range.end < lines);
        self.levels.clear();
        self.text.clear();
        for range in ranges {
            if self.levels.len() <= range.end + 1 {
                self.levels.resize(range.end + 2, (0, None));
            }
            self.levels[range.start].0 += 1;
            self.levels[range.end + 1].0 -= 1;
            self.levels[range.start].1 = Some('>');
            self.levels[range.end].1 = Some('<');
            if let Some(text) = &range.text {
                self.text.insert(range.start, text.clone());
            } else {
                self.text.remove(&range.start);
            }
        }
        let mut level = 0;
        for (delta, _) in &mut self.levels {
            level += *delta;
            *delta = level;
        }
        self.dirty = true;
    }

    fn ready(&self, version: i64) -> bool {
        !self.clients.is_empty()
            && self
                .clients
                .values()
                .all(|client| client.received == Some(version))
    }
}

thread_local! {
    static FOLDS: RefCell<BTreeMap<Bufnr, BufferFolds>> = RefCell::default();
}

fn vvar_line(name: &str) -> Result<i64, String> {
    api::int_of("nvim_get_vvar", &[Object::Str(name.into())])
}

fn row(lnum: i64) -> Option<usize> {
    usize::try_from(lnum.checked_sub(1)?).ok()
}

pub fn foldexpr(lnum: Option<i64>) -> Result<String, String> {
    let buf = Bufnr(api::current_buf() as i32);
    let lnum = lnum.map_or_else(|| vvar_line("lnum"), Ok)?;
    let (initialize, level) = FOLDS.with_borrow_mut(|folds| {
        let initialize = !folds.contains_key(&buf);
        let state = folds.entry(buf).or_default();
        let level = row(lnum).and_then(|row| state.levels.get(row)).copied();
        (initialize, level)
    });
    if initialize {
        // Evaluating 'foldexpr' holds textlock.
        if let Err(err) = crate::runtime_rs::uv::schedule(move || {
            if !state::is_installed() {
                super::editor::install();
            }
            if let Err(err) = install(buf) {
                remove(buf);
                log::error(&[METHOD.into(), err.as_str().into()]);
            }
        }) {
            remove(buf);
            return Err(format!(
                "could not schedule LSP fold setup: libuv {}",
                err.0
            ));
        }
    }
    Ok(match level {
        Some((level, Some(mark))) => format!("{mark}{level}"),
        Some((level, None)) => level.to_string(),
        None => "0".into(),
    })
}

pub fn foldtext() -> Result<String, String> {
    let buf = Bufnr(api::current_buf() as i32);
    let lnum = vvar_line("foldstart")?;
    let text = FOLDS.with_borrow(|folds| folds.get(&buf)?.text.get(&row(lnum)?).cloned());
    match text {
        Some(text) => Ok(text),
        None => api::call_function("getline", vec![Object::Int(lnum)]).map(|value| match value {
            Object::Str(line) => line,
            _ => String::new(),
        }),
    }
}

fn install(buf: Bufnr) -> Result<(), String> {
    if !FOLDS.with_borrow(|folds| folds.contains_key(&buf)) {
        return Ok(());
    }
    if !state::editor().buf_is_loaded(buf) {
        remove(buf);
        return Ok(());
    }
    let callback = native::register(move |event| {
        if let NativeEvent::Autocmd(event) = event {
            let id = match convert::field(&event.data, "client_id") {
                Some(Object::Int(id)) => u32::try_from(*id).ok().map(ClientId),
                _ => None,
            };
            match event.event.as_str() {
                "LspAttach" => {
                    state::editor().schedule(Box::new(move || refresh(buf, id)));
                }
                "LspNotify" => {
                    if let Some(Object::Str(method)) = convert::field(&event.data, "method") {
                        match (method.as_str(), id) {
                            ("textDocument/didClose", Some(id)) => detach(buf, id),
                            ("textDocument/didOpen" | "textDocument/didChange", _) => {
                                refresh(buf, id)
                            }
                            _ => {}
                        }
                    }
                }
                "LspDetach" => {
                    if let Some(id) = id {
                        detach(buf, id);
                    }
                }
                "InsertLeave" | "BufWinEnter" => {
                    state::editor().schedule(Box::new(move || update(buf)));
                }
                "BufUnload" => remove(buf),
                _ => {}
            }
        }
        NativeResult::Keep
    });
    let autocmd = autocmd::create_autocmd(
        &[
            "LspAttach",
            "LspNotify",
            "LspDetach",
            "InsertLeave",
            "BufWinEnter",
            "BufUnload",
        ],
        AutocmdOptions {
            buffer: Some(buf.0),
            ..Default::default()
        },
        ScriptFn::native(callback),
    )?;
    FOLDS.with_borrow_mut(|folds| {
        if let Some(cached) = folds.get_mut(&buf) {
            cached.autocmds.push(autocmd);
        }
    });
    let option = native::register(move |_| {
        let global = api::str_of("nvim_get_vvar", &[Object::Str("option_type".into())]).as_deref()
            == Ok("global");
        if global || api::current_buf() == i64::from(buf.0) {
            remove(buf);
        }
        NativeResult::Keep
    });
    let autocmd = autocmd::create_autocmd(
        &["OptionSet"],
        AutocmdOptions {
            pattern: &["foldexpr"],
            ..Default::default()
        },
        ScriptFn::native(option),
    )?;
    FOLDS.with_borrow_mut(|folds| {
        if let Some(cached) = folds.get_mut(&buf) {
            cached.autocmds.push(autocmd);
        }
    });
    refresh(buf, None);
    Ok(())
}

fn remove(buf: Bufnr) {
    if let Some(cached) = FOLDS.with_borrow_mut(|folds| folds.remove(&buf)) {
        for id in cached.autocmds {
            let _ = autocmd::del_autocmd(id);
        }
    }
}

fn detach(buf: Bufnr, id: ClientId) {
    let lines = line_count(buf).unwrap_or(0);
    FOLDS.with_borrow_mut(|folds| {
        if let Some(cached) = folds.get_mut(&buf)
            && cached.clients.remove(&id).is_some()
        {
            if cached.clients.is_empty() {
                cached.pending_closes.clear();
            }
            cached.evaluate(lines);
        }
    });
    state::editor().schedule(Box::new(move || update(buf)));
}

fn line_count(buf: Bufnr) -> Result<usize, String> {
    let count = api::int_of("nvim_buf_line_count", &[Object::Int(buf.0.into())])?;
    usize::try_from(count).map_err(|err| err.to_string())
}

fn clients(buf: Bufnr) -> Vec<ClientId> {
    state::get_clients(&ClientFilter {
        bufnr: Some(buf),
        method: Some(METHOD.into()),
        ..Default::default()
    })
}

fn refresh(buf: Bufnr, only: Option<ClientId>) {
    let version = state::buf_version(buf);
    for id in clients(buf)
        .into_iter()
        .filter(|id| only.is_none_or(|only| only == *id))
    {
        let request = FOLDS.with_borrow_mut(|folds| {
            let Some(cached) = folds.get_mut(&buf) else {
                return false;
            };
            let client = cached.clients.entry(id).or_default();
            if client.requested == Some(version) {
                return false;
            }
            client.requested = Some(version);
            true
        });
        if !request {
            continue;
        }
        let params = Json::Object(vec![(
            "textDocument".into(),
            Json::Object(vec![(
                "uri".into(),
                Json::Str(util::uri_from_bufnr(buf.0.into())),
            )]),
        )]);
        let handler = Rc::new(
            move |err: Option<&ResponseError>, result: Option<&Json>, ctx: &HandlerContext| {
                if let Err(err) = receive(buf, id, version, err, result, ctx) {
                    log::error(&[METHOD.into(), err.as_str().into()]);
                }
                HandlerOutcome::Nothing
            },
        );
        let request_id = match state::request(id, METHOD, Some(params), Some(handler), Some(buf)) {
            Ok(id) => id,
            Err(err) => {
                log::error(&[METHOD.into(), err.as_str().into()]);
                None
            }
        };
        FOLDS.with_borrow_mut(|folds| {
            if let Some(client) = folds
                .get_mut(&buf)
                .and_then(|cached| cached.clients.get_mut(&id))
                && client.requested == Some(version)
            {
                client.request_id = request_id;
                client.requested = request_id.map(|_| version);
            }
        });
    }
}

fn receive(
    buf: Bufnr,
    id: ClientId,
    version: i64,
    err: Option<&ResponseError>,
    result: Option<&Json>,
    ctx: &HandlerContext,
) -> Result<(), String> {
    if ctx.version != Some(version)
        || state::buf_version(buf) != version
        || !state::buf_is_attached(buf, id)
        || !state::editor().buf_is_loaded(buf)
    {
        return Ok(());
    }
    let lines = line_count(buf)?;
    let accepted = FOLDS.with_borrow_mut(|folds| {
        let Some(cached) = folds.get_mut(&buf) else {
            return false;
        };
        let Some(client) = cached.clients.get_mut(&id) else {
            return false;
        };
        if client.requested != Some(version) || client.request_id != ctx.request_id {
            return false;
        }
        client.received = Some(version);
        if err.is_none() {
            client.ranges = result
                .and_then(Json::as_array)
                .unwrap_or_default()
                .iter()
                .filter_map(|range| FoldingRange::decode(range, lines))
                .collect();
            cached.evaluate(lines);
        }
        true
    });
    if accepted {
        update(buf);
        if let Some(err) = err {
            return Err(err.message.clone());
        }
    }
    Ok(())
}

fn update(buf: Bufnr) {
    if api::current_mode().starts_with('i') {
        return;
    }
    let version = state::buf_version(buf);
    let Some((dirty, pending)) = FOLDS.with_borrow_mut(|folds| {
        let cached = folds.get_mut(&buf)?;
        let dirty = std::mem::take(&mut cached.dirty);
        let pending = if cached.ready(version) {
            std::mem::take(&mut cached.pending_closes)
        } else {
            BTreeSet::new()
        };
        Some((dirty, pending))
    }) else {
        return;
    };
    if dirty {
        update_windows(buf);
    }
    for (win, kind) in pending {
        if win_buf(win) == Ok(buf)
            && let Err(err) = close_folds(buf, &kind, win)
        {
            log::error(&[METHOD.into(), err.as_str().into()]);
        }
    }
}

fn update_windows(buf: Bufnr) {
    let Ok(lines) =
        line_count(buf).and_then(|lines| i32::try_from(lines).map_err(|err| err.to_string()))
    else {
        return;
    };
    let Ok(Object::Array(wins)) =
        api::call_function("win_findbuf", vec![Object::Int(buf.0.into())])
    else {
        return;
    };
    let tab = api::int_of("nvim_get_current_tabpage", &[]);
    for win in wins {
        let Object::Int(win) = win else { continue };
        if tab != api::int_of("nvim_win_get_tabpage", &[Object::Int(win)]) {
            continue;
        }
        let method = api::str_of(
            "nvim_get_option_value",
            &[
                Object::Str("foldmethod".into()),
                Object::Dict(vec![("win".into(), Object::Int(win))]),
            ],
        );
        if method.as_deref() == Ok("expr") {
            crate::api::window::update_folds(win as i32, lines);
        }
    }
}

fn win_buf(win: i64) -> Result<Bufnr, String> {
    api::int_of("nvim_win_get_buf", &[Object::Int(win)]).map(|buf| Bufnr(buf as i32))
}

pub fn foldclose(kind: &str, win: Option<i64>) -> Result<bool, String> {
    let win = win.filter(|&win| win != 0).unwrap_or_else(api::current_win);
    let buf = win_buf(win)?;
    if !state::is_installed() {
        return Ok(false);
    }
    let version = state::buf_version(buf);
    let Some(ready) =
        FOLDS.with_borrow(|folds| folds.get(&buf).map(|cached| cached.ready(version)))
    else {
        return Ok(false);
    };
    if ready {
        return close_folds(buf, kind, win);
    }
    if clients(buf).is_empty() {
        return Ok(false);
    }
    FOLDS.with_borrow_mut(|folds| {
        if let Some(cached) = folds.get_mut(&buf) {
            cached.pending_closes.insert((win, kind.into()));
        }
    });
    refresh(buf, None);
    Ok(true)
}

fn close_folds(buf: Bufnr, kind: &str, win: i64) -> Result<bool, String> {
    let rows: BTreeSet<_> = FOLDS.with_borrow(|folds| {
        folds
            .get(&buf)
            .into_iter()
            .flat_map(|cached| cached.clients.values())
            .flat_map(|client| &client.ranges)
            .filter(|range| range.kind.as_deref() == Some(kind))
            .map(|range| range.start + 1)
            .collect()
    });
    if rows.is_empty() {
        return Ok(false);
    }
    api::win_call(win as i32, || {
        for lnum in rows.into_iter().rev() {
            api::command(&format!("{lnum}foldclose"))?;
        }
        Ok(true)
    })
}
