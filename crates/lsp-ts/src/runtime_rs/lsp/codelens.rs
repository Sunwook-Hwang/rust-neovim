//! `vim.lsp.codelens`: request, resolve, draw and run code lenses (upstream
//! `runtime/lua/vim/lsp/codelens.lua` and its `vim.lsp._capability` enable rules), on the
//! [`super::buf_feature`] plumbing.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use crate::script::Object;

use super::buf::{self, Params};
use super::buf_feature as feature;
use super::json::Json;
use super::rpc::ResponseError;
use super::state::{self, Bufnr, CancelTimer, ClientFilter};
use super::{ClientId, api, log};

const METHOD: &str = "textDocument/codeLens";
const RESOLVE: &str = "codeLens/resolve";
const VAR: &str = "_lsp_enabled_codelens";

struct ClientLenses {
    namespace: u32,
    /// Lenses by start line, in the server's order.
    row_lenses: BTreeMap<i64, Vec<Json>>,
}

/// Upstream `Provider`: one per buffer with at least one attached supporting client.
#[derive(Default)]
struct Provider {
    client_state: BTreeMap<ClientId, ClientLenses>,
    /// Upstream `row_version`: the `version` a row was last drawn for.
    row_version: BTreeMap<i64, i64>,
    version: Option<i64>,
    timer: Option<CancelTimer>,
}

#[derive(Default)]
struct State {
    installed: bool,
    /// `client._enabled_capabilities.codelens`.
    client_enabled: BTreeMap<ClientId, bool>,
    active: BTreeMap<Bufnr, Provider>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

fn install() -> Result<(), String> {
    if STATE.with_borrow(|s| s.installed) {
        return Ok(());
    }
    feature::namespace("nvim.lsp.codelens", on_win)?;
    STATE.with_borrow_mut(|s| s.installed = true);
    Ok(())
}

fn opt_bool(value: Object) -> Option<bool> {
    match value {
        Object::Nil => None,
        value => Some(value.is_truthy()),
    }
}

/// `vim.lsp.codelens.is_enabled({ bufnr, client_id })` (`_capability.is_enabled`): a client
/// counts as enabled and a buffer as disabled unless set, either way via `g:` first.
pub fn is_enabled(buf: Option<Bufnr>, client: Option<ClientId>) -> bool {
    let global = opt_bool(api::global_var(VAR));
    let client = client.and_then(|id| STATE.with_borrow(|s| s.client_enabled.get(&id).copied()));
    let buf = buf.and_then(|b| opt_bool(api::buf_var(b.0.into(), VAR)));
    client.or(global).unwrap_or(true) && buf.or(global).unwrap_or(false)
}

/// `vim.lsp.codelens.enable(enable, { bufnr, client_id })` (`_capability.enable`).
pub fn enable(enable: bool, buf: Option<Bufnr>, client: Option<ClientId>) -> Result<(), String> {
    install()?;
    let clients = match client {
        Some(id) => vec![id],
        None => state::get_clients(&ClientFilter::default()),
    };
    for id in clients {
        let attached = state::with_client_ref(id, |c| c.attached_buffers.keys().copied().collect())
            .unwrap_or_else(Vec::new);
        let bufs: Vec<Bufnr> = match buf {
            Some(b) => attached.into_iter().filter(|a| *a == b).collect(),
            None => attached,
        };
        for b in bufs {
            if enable == is_enabled(Some(b), Some(id)) {
                continue;
            }
            if enable {
                if state::supports_method(id, METHOD, Some(b)) {
                    attach(id, b);
                }
            } else {
                detach(id, b);
            }
        }
    }
    let global = opt_bool(api::global_var(VAR));
    if let Some(id) = client {
        STATE.with_borrow_mut(|s| {
            if global == Some(enable) {
                s.client_enabled.remove(&id);
            } else {
                s.client_enabled.insert(id, enable);
            }
        });
    } else if let Some(b) = buf {
        let b = Object::Int(b.0.into());
        if global == Some(enable) {
            let _ = api::call("nvim_buf_del_var", &[b, Object::Str(VAR.into())]);
        } else {
            api::call(
                "nvim_buf_set_var",
                &[b, Object::Str(VAR.into()), Object::Bool(enable)],
            )?;
        }
    } else {
        api::call(
            "nvim_set_var",
            &[Object::Str(VAR.into()), Object::Bool(enable)],
        )?;
        if let Object::Array(bufs) = api::call("nvim_list_bufs", &[])? {
            for b in bufs {
                let nr = Bufnr(api::int(&b) as i32);
                if feature::is_loaded(nr)
                    && opt_bool(api::buf_var(nr.0.into(), VAR)) == Some(enable)
                {
                    let _ = api::call("nvim_buf_del_var", &[b, Object::Str(VAR.into())]);
                }
            }
        }
        STATE.with_borrow_mut(|s| s.client_enabled.retain(|_, v| *v != enable));
    }
    Ok(())
}

/// `LspAttach` (`Client:_on_attach`, scheduled): attach when enabled for the buffer.
pub fn on_client_attach(id: ClientId, buf: Bufnr) -> Result<(), String> {
    if state::supports_method(id, METHOD, Some(buf)) && is_enabled(Some(buf), Some(id)) {
        install()?;
        attach(id, buf);
    }
    Ok(())
}

/// `LspDetach`: drop the client; the provider goes with its last client.
pub fn on_detach(id: ClientId, buf: Bufnr) {
    detach(id, buf);
}

/// `Capability.active[buf] or Capability:new(buf)`, then `Provider:on_attach(id)`.
fn attach(id: ClientId, buf: Bufnr) {
    let new = STATE.with_borrow_mut(|s| {
        let new = !s.active.contains_key(&buf);
        let provider = s.active.entry(buf).or_default();
        provider
            .client_state
            .entry(id)
            .or_insert_with(|| ClientLenses {
                namespace: state::editor().create_namespace(&format!("nvim.lsp.codelens:{}", id.0)),
                row_lenses: BTreeMap::new(),
            });
        new
    });
    if new {
        feature::on_lines(buf, |buf| {
            let active = STATE.with_borrow(|s| s.active.contains_key(&buf));
            if active {
                automatic_request(buf);
            }
            active
        });
    }
    request(buf, Some(id), None);
}

/// `Provider:on_detach(id)` and, with no client left, `Provider:destroy()`.
fn detach(id: ClientId, buf: Bufnr) {
    let (namespace, timer) = STATE.with_borrow_mut(|s| {
        let Some(provider) = s.active.get_mut(&buf) else {
            return (None, None);
        };
        let ns = provider.client_state.remove(&id).map(|c| c.namespace);
        let timer = if provider.client_state.is_empty() {
            s.active.remove(&buf).and_then(|p| p.timer)
        } else {
            None
        };
        (ns, timer)
    });
    if let Some(stop) = timer {
        stop();
    }
    if let Some(ns) = namespace {
        let _ = feature::clear(buf, ns, 0, -1);
    }
}

/// `Provider:request(client_id, on_response)`.
fn request(buf: Bufnr, only: Option<ClientId>, on_response: Option<Rc<dyn Fn()>>) {
    let ids: Vec<ClientId> = STATE.with_borrow(|s| {
        s.active
            .get(&buf)
            .map(|p| {
                p.client_state
                    .keys()
                    .copied()
                    .filter(|id| only.is_none_or(|o| o == *id))
                    .collect()
            })
            .unwrap_or_default()
    });
    for id in ids {
        let params = Json::Object(vec![("textDocument".into(), feature::text_document(buf))]);
        let on_response = on_response.clone();
        feature::request(
            id,
            buf,
            METHOD,
            params,
            move |id, buf, version, err, result| {
                on_lenses(id, buf, version, err, result);
                if let Some(f) = &on_response {
                    f();
                }
            },
        );
    }
}

/// `Provider:automatic_request()`: request 200 ms after the last change.
fn automatic_request(buf: Bufnr) {
    reset_timer(buf);
    let stop = state::editor().start_timer(
        200,
        Box::new(move || {
            STATE.with_borrow_mut(|s| s.active.get_mut(&buf).map(|p| p.timer.take()));
            request(buf, None, None);
        }),
    );
    STATE.with_borrow_mut(|s| {
        if let Some(p) = s.active.get_mut(&buf) {
            p.timer = Some(stop);
        }
    });
}

fn reset_timer(buf: Bufnr) {
    if let Some(stop) = STATE.with_borrow_mut(|s| s.active.get_mut(&buf)?.timer.take()) {
        stop();
    }
}

fn start_line(lens: &Json) -> i64 {
    lens.get("range")
        .and_then(|r| r.get("start"))
        .and_then(|p| p.get("line"))
        .and_then(Json::as_i64)
        .unwrap_or(0)
}

fn start_character(lens: &Json) -> i64 {
    lens.get("range")
        .and_then(|r| r.get("start"))
        .and_then(|p| p.get("character"))
        .and_then(Json::as_i64)
        .unwrap_or(0)
}

/// `Provider:handler`: keep a current reply by row and redraw.
fn on_lenses(
    id: ClientId,
    buf: Bufnr,
    version: i64,
    err: Option<&ResponseError>,
    result: Option<&Json>,
) {
    if STATE.with_borrow(|s| {
        s.active
            .get(&buf)
            .is_none_or(|p| !p.client_state.contains_key(&id))
    }) {
        return;
    }
    if let Some(err) = err {
        log::error(&["codelens".into(), err.message.as_str().into()]);
        return;
    }
    if !feature::is_current(buf, version) {
        return;
    }
    let mut rows: BTreeMap<i64, Vec<Json>> = BTreeMap::new();
    for lens in result.and_then(Json::as_array).unwrap_or_default() {
        rows.entry(start_line(lens)).or_default().push(lens.clone());
    }
    STATE.with_borrow_mut(|s| {
        if let Some(p) = s.active.get_mut(&buf) {
            if let Some(c) = p.client_state.get_mut(&id) {
                c.row_lenses = rows;
            }
            p.version = Some(version);
        }
    });
    feature::redraw(buf);
}

/// `Provider:resolve`: replace the unresolved lens when it is still there.
fn resolve(id: ClientId, buf: Bufnr, unresolved: Json) {
    let lens = unresolved.clone();
    feature::request(
        id,
        buf,
        RESOLVE,
        unresolved,
        move |id, buf, version, err, result| {
            if let Some(err) = err {
                log::error(&["codelens/resolve".into(), err.message.as_str().into()]);
                return;
            }
            if !feature::is_current(buf, version) {
                return;
            }
            let row = start_line(&lens);
            let replaced = STATE.with_borrow_mut(|s| {
                let p = s.active.get_mut(&buf)?;
                let slot = p
                    .client_state
                    .get_mut(&id)?
                    .row_lenses
                    .get_mut(&row)?
                    .iter_mut()
                    .find(|l| **l == lens)?;
                *slot = result.cloned().unwrap_or(Json::Null);
                p.row_version.remove(&row);
                Some(())
            });
            if replaced.is_some() {
                let _ = api::call(
                    "nvim__redraw",
                    &[Object::Dict(vec![
                        ("buf".into(), Object::Int(buf.0.into())),
                        (
                            "range".into(),
                            Object::Array(vec![Object::Int(row), Object::Int(row + 1)]),
                        ),
                        ("valid".into(), Object::Bool(true)),
                        ("flush".into(), Object::Bool(false)),
                    ])],
                );
            }
        },
    );
}

fn chunk(text: &str, hl: &str) -> Object {
    Object::Array(vec![Object::Str(text.into()), Object::Str(hl.into())])
}

/// `Provider:on_win`: one `virt_lines_above` extmark per row with lenses; unresolved lenses
/// are resolved and drawn when the reply comes.
fn on_win(buf: Bufnr, top: i64, bottom: i64) -> Result<(), String> {
    for row in top..=bottom {
        let todo = STATE.with_borrow_mut(|s| {
            let p = s.active.get_mut(&buf)?;
            let version = p.version?;
            if p.row_version.get(&row) == Some(&version) {
                return None;
            }
            let clients: Vec<(ClientId, u32, Option<Vec<Json>>)> = p
                .client_state
                .iter_mut()
                .map(|(id, c)| {
                    let lenses = c.row_lenses.get_mut(&row).map(|l| {
                        l.sort_by_key(start_character);
                        l.clone()
                    });
                    (*id, c.namespace, lenses)
                })
                .collect();
            p.row_version.insert(row, version);
            Some(clients)
        });
        let Some(clients) = todo else { continue };
        for (id, ns, lenses) in clients {
            feature::clear(buf, ns, row, row + 1)?;
            let Some(lenses) = lenses.filter(|l| !l.is_empty()) else {
                continue;
            };
            let line = feature::buf_lines(buf, row, row + 1)
                .pop()
                .unwrap_or_default();
            let start_col =
                feature::byte_col(&line, feature::encoding(id), start_character(&lenses[0]));
            let mut virt_text = vec![chunk(
                &" ".repeat(start_col as usize),
                "LspCodeLensSeparator",
            )];
            for lens in &lenses {
                match lens
                    .get("command")
                    .and_then(|c| c.get("title"))
                    .and_then(Json::as_str)
                {
                    Some(title) => {
                        virt_text.push(chunk(title, "LspCodeLens"));
                        virt_text.push(chunk(" | ", "LspCodeLensSeparator"));
                    }
                    None => resolve(id, buf, lens.clone()),
                }
            }
            virt_text.pop();
            if virt_text.len() == 1 {
                virt_text.push(chunk("", "LspCodeLens"));
            }
            api::call(
                "nvim_buf_set_extmark",
                &[
                    Object::Int(buf.0.into()),
                    Object::Int(ns.into()),
                    Object::Int(row),
                    Object::Int(0),
                    Object::Dict(vec![
                        (
                            "virt_lines".into(),
                            Object::Array(vec![Object::Array(virt_text)]),
                        ),
                        ("virt_lines_above".into(), Object::Bool(true)),
                        ("virt_lines_overflow".into(), Object::Str("scroll".into())),
                        ("hl_mode".into(), Object::Str("combine".into())),
                    ]),
                ],
            )?;
            if row == 0 {
                api::call_function(
                    "winrestview",
                    vec![Object::Dict(vec![("topfill".into(), Object::Int(1))])],
                )?;
            }
        }
    }
    if bottom == feature::line_count(buf) - 1 {
        let namespaces: Vec<u32> = STATE.with_borrow(|s| {
            s.active
                .get(&buf)
                .map(|p| p.client_state.values().map(|c| c.namespace).collect())
                .unwrap_or_default()
        });
        for ns in namespaces {
            feature::clear(buf, ns, bottom + 1, -1)?;
        }
    }
    Ok(())
}

/// `vim.lsp.codelens.get({ bufnr, client_id })`: `(client_id, lens)` pairs.
pub fn get(buf: Bufnr, client: Option<ClientId>) -> Vec<(ClientId, Json)> {
    STATE.with_borrow(|s| {
        let Some(p) = s.active.get(&buf) else {
            return Vec::new();
        };
        p.client_state
            .iter()
            .filter(|(id, _)| client.is_none_or(|c| c == **id))
            .flat_map(|(id, c)| c.row_lenses.values().flatten().map(|l| (*id, l.clone())))
            .collect()
    })
}

struct Candidate {
    client: ClientId,
    lens: Json,
}

/// `vim.lsp.codelens.run({ client_id })` (`grx`): fetch the lenses of the cursor line,
/// resolve the unresolved ones, then run the only one or let the user pick.
pub fn run(client: Option<ClientId>) -> Result<(), String> {
    let win = api::current_win();
    let buf = Bufnr(api::int_of("nvim_win_get_buf", &[Object::Int(win)])? as i32);
    let row = match api::call("nvim_win_get_cursor", &[Object::Int(win)])? {
        Object::Array(pos) if !pos.is_empty() => api::int(&pos[0]) - 1,
        _ => 0,
    };
    let params = Params::Value(Some(Json::Object(vec![(
        "textDocument".into(),
        feature::text_document(buf),
    )])));
    let handler: buf::MultiHandler = Rc::new(move |results, _ctx| {
        let candidates: Rc<RefCell<Vec<Candidate>>> = Rc::default();
        let pending = Rc::new(RefCell::new(1usize));
        let done = {
            let candidates = candidates.clone();
            let pending = pending.clone();
            Rc::new(move || {
                *pending.borrow_mut() -= 1;
                if *pending.borrow() == 0
                    && let Err(err) =
                        on_lenses_run(buf, std::mem::take(&mut *candidates.borrow_mut()))
                {
                    crate::script::report_error("vim.lsp.codelens.run", &err);
                }
            })
        };
        for (id, entry) in results {
            if client.is_some_and(|c| c != *id) {
                continue;
            }
            for lens in entry
                .result
                .as_ref()
                .and_then(Json::as_array)
                .unwrap_or_default()
            {
                if start_line(lens) != row {
                    continue;
                }
                if lens.get("command").is_some() {
                    candidates.borrow_mut().push(Candidate {
                        client: *id,
                        lens: lens.clone(),
                    });
                } else {
                    *pending.borrow_mut() += 1;
                    let candidates = candidates.clone();
                    let done = done.clone();
                    feature::request(
                        *id,
                        buf,
                        RESOLVE,
                        lens.clone(),
                        move |id, _, _, _, result| {
                            if let Some(resolved) = result.filter(|r| !matches!(r, Json::Null)) {
                                candidates.borrow_mut().push(Candidate {
                                    client: id,
                                    lens: resolved.clone(),
                                });
                            }
                            done();
                        },
                    );
                }
            }
        }
        done();
    });
    buf::buf_request_all(Some(buf.0.into()), METHOD, &params, handler).map(drop)
}

fn exec(buf: Bufnr, candidate: &Candidate) -> Result<(), String> {
    let ctx = super::client::HandlerContext {
        method: METHOD.into(),
        client_id: candidate.client,
        request_id: None,
        bufnr: Some(buf),
        params: None,
        version: None,
    };
    let cmd = candidate.lens.get("command").cloned().unwrap_or(Json::Null);
    state::exec_cmd(candidate.client, &cmd, &ctx, None)
}

/// Upstream `on_lenses_run` once every resolve has answered.
fn on_lenses_run(buf: Bufnr, candidates: Vec<Candidate>) -> Result<(), String> {
    match candidates.len() {
        0 => {
            api::notify("No codelens at current line", api::LOG_INFO);
            Ok(())
        }
        1 => exec(buf, &candidates[0]),
        _ => {
            let title = |c: &Candidate| {
                let title = c
                    .lens
                    .get("command")
                    .and_then(|c| c.get("title"))
                    .and_then(Json::as_str)
                    .unwrap_or_default()
                    .to_owned();
                let name =
                    state::with_client_ref(c.client, |cl| cl.name.clone()).unwrap_or_default();
                format!("{title} [{name}]")
            };
            let items: Vec<Object> = candidates.iter().map(|c| Object::Str(title(c))).collect();
            let format: state::FormatChoice = Rc::new(|item: &Object| match item {
                Object::Str(s) => s.clone(),
                _ => String::new(),
            });
            let candidates = Rc::new(candidates);
            let on_choice: state::Choose = Box::new(move |choice| {
                if let Some(c) = choice
                    .and_then(|(_, index)| index.checked_sub(1))
                    .and_then(|index| candidates.get(index))
                    && let Err(err) = exec(buf, c)
                {
                    crate::script::report_error("vim.lsp.codelens.run", &err);
                }
            });
            state::editor().select(items, "Code lenses: ", "codelens", format, on_choice)
        }
    }
}

/// `workspace/codeLens/refresh`: re-request the client's lenses everywhere, redraw all rows.
pub fn on_refresh(id: ClientId) {
    let bufs: Vec<Bufnr> = STATE.with_borrow(|s| {
        s.active
            .iter()
            .filter(|(_, p)| p.client_state.contains_key(&id))
            .map(|(b, _)| *b)
            .collect()
    });
    for buf in bufs {
        reset_timer(buf);
        request(
            buf,
            Some(id),
            Some(Rc::new(move || {
                if state::editor().buf_is_valid(buf) {
                    STATE
                        .with_borrow_mut(|s| s.active.get_mut(&buf).map(|p| p.row_version.clear()));
                    feature::redraw(buf);
                }
            })),
        );
    }
}
