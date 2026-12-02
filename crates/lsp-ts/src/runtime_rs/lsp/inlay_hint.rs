//! `vim.lsp.inlay_hint`: request, store and draw inlay hints (upstream
//! `runtime/lua/vim/lsp/inlay_hint.lua`), on the [`super::buf_feature`] plumbing.

use std::cell::RefCell;
use std::collections::BTreeMap;

use crate::script::Object;

use super::buf_feature as feature;
use super::json::Json;
use super::rpc::ResponseError;
use super::state::Bufnr;
use super::{ClientId, api, log};

const METHOD: &str = "textDocument/inlayHint";

/// Hints of one client, by 0-based line, in the server's order.
type LineHints = BTreeMap<i64, Vec<Json>>;

/// Upstream `bufstates[buf]`: `enabled` falls back to the global flag when unset.
#[derive(Default)]
struct BufState {
    enabled: Option<bool>,
    client_hints: Option<BTreeMap<ClientId, LineHints>>,
    version: Option<i64>,
    applied: BTreeMap<i64, i64>,
}

#[derive(Default)]
struct State {
    enabled: bool,
    namespace: Option<u32>,
    buffers: BTreeMap<Bufnr, BufState>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

fn buf_enabled(state: &State, buf: Bufnr) -> bool {
    state
        .buffers
        .get(&buf)
        .and_then(|b| b.enabled)
        .unwrap_or(state.enabled)
}

/// The `nvim.lsp.inlayhint` namespace, its decoration provider and the `LspNotify`
/// listener, created on first use.
fn namespace() -> Result<u32, String> {
    if let Some(ns) = STATE.with_borrow(|s| s.namespace) {
        return Ok(ns);
    }
    let ns = feature::namespace("nvim.lsp.inlayhint", on_win)?;
    feature::on_notify(on_notify)?;
    STATE.with_borrow_mut(|s| s.namespace = Some(ns));
    Ok(ns)
}

/// `vim.lsp.inlay_hint.is_enabled({ bufnr })`.
pub fn is_enabled(buf: Option<Bufnr>) -> bool {
    STATE.with_borrow(|s| match buf {
        None => s.enabled,
        Some(buf) => buf_enabled(s, buf),
    })
}

/// `vim.lsp.inlay_hint.enable(enable, { bufnr })`.
pub fn enable(enable: bool, buf: Option<Bufnr>) -> Result<(), String> {
    namespace()?;
    let set = |buf: Bufnr| {
        if enable {
            enable_buf(buf)
        } else {
            disable_buf(buf)
        }
    };
    match buf {
        Some(buf) => set(buf),
        None => {
            STATE.with_borrow_mut(|s| s.enabled = enable);
            let bufs = match api::call("nvim_list_bufs", &[])? {
                Object::Array(bufs) => bufs,
                _ => Vec::new(),
            };
            for buf in bufs {
                let buf = Bufnr(api::int(&buf) as i32);
                if feature::is_loaded(buf) {
                    set(buf)?;
                } else {
                    STATE.with_borrow_mut(|s| s.buffers.remove(&buf));
                }
            }
            Ok(())
        }
    }
}

/// Upstream `_enable`: reset the buffer state, follow the new flag, request.
fn enable_buf(buf: Bufnr) -> Result<(), String> {
    STATE.with_borrow_mut(|s| {
        let global = s.enabled;
        s.buffers.insert(
            buf,
            BufState {
                enabled: (!global).then_some(true),
                ..Default::default()
            },
        );
    });
    refresh(buf, None);
    Ok(())
}

/// Upstream `_disable`: clear, reset the buffer state, mark it disabled.
fn disable_buf(buf: Bufnr) -> Result<(), String> {
    clear(buf)?;
    STATE.with_borrow_mut(|s| {
        let global = s.enabled;
        s.buffers.insert(
            buf,
            BufState {
                enabled: global.then_some(false),
                ..Default::default()
            },
        );
    });
    Ok(())
}

/// Upstream `clear`: forget each client's hints and drop the extmarks.
fn clear(buf: Bufnr) -> Result<(), String> {
    let ns = namespace()?;
    STATE.with_borrow_mut(|s| {
        if let Some(hints) = s
            .buffers
            .get_mut(&buf)
            .and_then(|b| b.client_hints.as_mut())
        {
            for lines in hints.values_mut() {
                lines.clear();
            }
        }
    });
    feature::clear(buf, ns, 0, -1)?;
    feature::redraw(buf);
    Ok(())
}

/// Upstream `refresh`: one request per supporting client, whole-buffer range.
fn refresh(buf: Bufnr, only: Option<ClientId>) {
    for id in feature::clients(buf, METHOD, only) {
        let range =
            feature::line_range(buf, 0, feature::line_count(buf) - 1, feature::encoding(id));
        let params = Json::Object(vec![
            ("textDocument".into(), feature::text_document(buf)),
            ("range".into(), range),
        ]);
        feature::request(id, buf, METHOD, params, on_inlayhint);
    }
}

/// `LspNotify`: refresh after `didOpen` / `didChange` while enabled.
fn on_notify(buf: Bufnr, id: ClientId, method: &str) {
    if (method == "textDocument/didChange" || method == "textDocument/didOpen")
        && STATE.with_borrow(|s| buf_enabled(s, buf))
    {
        refresh(buf, Some(id));
    }
}

/// `LspDetach`: disable when no other client of the buffer serves inlay hints.
pub fn on_detach(id: ClientId, buf: Bufnr) {
    if STATE.with_borrow(|s| s.namespace.is_none()) {
        return;
    }
    if feature::clients(buf, METHOD, None).iter().all(|c| *c == id)
        && let Err(err) = disable_buf(buf)
    {
        log::error(&["inlay_hint".into(), err.as_str().into()]);
    }
}

/// `workspace/inlayHint/refresh`: re-request every shown, enabled buffer of the client.
pub fn on_refresh(id: ClientId) {
    let buffers = super::state::with_client_ref(id, |c| {
        c.attached_buffers.keys().copied().collect::<Vec<_>>()
    })
    .unwrap_or_default();
    for buf in buffers {
        let shown = matches!(
            api::call_function("win_findbuf", vec![Object::Int(buf.0.into())]),
            Ok(Object::Array(wins)) if !wins.is_empty()
        );
        let enabled = STATE.with_borrow_mut(|s| {
            let enabled = buf_enabled(s, buf);
            if enabled && let Some(b) = s.buffers.get_mut(&buf) {
                b.applied.clear();
            }
            enabled
        });
        if shown && enabled {
            refresh(buf, None);
        }
    }
}

/// Upstream `on_inlayhint`: store a current reply by line, positions in bytes.
fn on_inlayhint(
    id: ClientId,
    buf: Bufnr,
    version: i64,
    err: Option<&ResponseError>,
    result: Option<&Json>,
) {
    if let Some(err) = err {
        log::error(&["inlay_hint".into(), err.message.as_str().into()]);
        return;
    }
    if !feature::is_current(buf, version)
        || !feature::is_loaded(buf)
        || !STATE.with_borrow(|s| buf_enabled(s, buf))
    {
        return;
    }
    let hints = result.and_then(Json::as_array).unwrap_or_default();
    let mut lines = LineHints::new();
    if !hints.is_empty() {
        let text = feature::buf_lines(buf, 0, -1);
        let enc = feature::encoding(id);
        for hint in hints {
            let Some(pos) = hint.get("position") else {
                continue;
            };
            let lnum = pos.get("line").and_then(Json::as_i64).unwrap_or(0);
            let character = pos.get("character").and_then(Json::as_i64).unwrap_or(0);
            let line = usize::try_from(lnum)
                .ok()
                .and_then(|l| text.get(l))
                .map_or("", String::as_str);
            let col = feature::byte_col(line, enc, character);
            lines
                .entry(lnum)
                .or_default()
                .push(with_character(hint, col));
        }
    }
    STATE.with_borrow_mut(|s| {
        let state = s.buffers.entry(buf).or_default();
        state.client_hints.get_or_insert_default().insert(id, lines);
        state.version = Some(version);
    });
    feature::redraw(buf);
}

/// `hint` with `position.character` replaced by `col`.
fn with_character(hint: &Json, col: i64) -> Json {
    let Json::Object(fields) = hint else {
        return hint.clone();
    };
    Json::Object(
        fields
            .iter()
            .map(|(k, v)| match (k.as_str(), v) {
                ("position", Json::Object(pos)) => (
                    k.clone(),
                    Json::Object(
                        pos.iter()
                            .map(|(pk, pv)| {
                                let pv = if pk == "character" {
                                    Json::Int(col)
                                } else {
                                    pv.clone()
                                };
                                (pk.clone(), pv)
                            })
                            .collect(),
                    ),
                ),
                _ => (k.clone(), v.clone()),
            })
            .collect(),
    )
}

/// One `vim.lsp.inlay_hint.get` item.
pub struct Item {
    pub bufnr: Bufnr,
    pub client_id: ClientId,
    pub inlay_hint: Json,
}

/// Inclusive `(start_line, start_char, end_line, end_char)` filter range, bytes.
pub type Range = (i64, i64, i64, i64);

/// `vim.lsp.inlay_hint.get({ bufnr, range })`; `None` buffer means every buffer.
pub fn get(buf: Option<Bufnr>, range: Option<Range>) -> Result<Vec<Item>, String> {
    let Some(buf) = buf else {
        let mut items = Vec::new();
        if let Object::Array(bufs) = api::call("nvim_list_bufs", &[])? {
            for b in bufs {
                items.extend(get(Some(Bufnr(api::int(&b) as i32)), range)?);
            }
        }
        return Ok(items);
    };
    if STATE.with_borrow(|s| s.buffers.get(&buf).is_none_or(|b| b.client_hints.is_none())) {
        return Ok(Vec::new());
    }
    let clients = feature::clients(buf, METHOD, None);
    let (sl, sc, el, ec) = range.unwrap_or((0, 0, feature::line_count(buf), 0));
    Ok(STATE.with_borrow(|s| {
        let mut items = Vec::new();
        let Some(all) = s.buffers.get(&buf).and_then(|b| b.client_hints.as_ref()) else {
            return items;
        };
        for id in clients {
            let Some(lines) = all.get(&id) else { continue };
            if el < sl {
                continue;
            }
            for (_, hints) in lines.range(sl..=el) {
                for hint in hints {
                    let pos = hint.get("position");
                    let field = |k| {
                        pos.and_then(|p| p.get(k))
                            .and_then(Json::as_i64)
                            .unwrap_or(0)
                    };
                    let (line, ch) = (field("line"), field("character"));
                    if (line > sl || ch >= sc) && (line < el || ch <= ec) {
                        items.push(Item {
                            bufnr: buf,
                            client_id: id,
                            inlay_hint: hint.clone(),
                        });
                    }
                }
            }
        }
        items
    }))
}

/// The text of a hint label: a string, or the concatenated `value` of label parts.
fn label(hint: &Json) -> String {
    match hint.get("label") {
        Some(Json::Str(s)) => s.clone(),
        Some(Json::Array(parts)) => parts
            .iter()
            .filter_map(|p| p.get("value").and_then(Json::as_str))
            .collect(),
        _ => String::new(),
    }
}

/// Upstream decoration provider `on_win`: (re)draw lines whose hints are newer than
/// what was last drawn there, one inline extmark per position.
fn on_win(buf: Bufnr, top: i64, bottom: i64) -> Result<(), String> {
    let current = super::state::buf_version(buf);
    let Some(ns) = STATE.with_borrow(|s| s.namespace) else {
        return Ok(());
    };
    for lnum in top..=bottom {
        let chunks = STATE.with_borrow_mut(|s| {
            let state = s.buffers.get_mut(&buf)?;
            let version = state.version?;
            if version != current || state.applied.get(&lnum) == Some(&version) {
                return None;
            }
            let hints = state.client_hints.as_ref()?;
            let mut by_col: BTreeMap<i64, Vec<Object>> = BTreeMap::new();
            for lines in hints.values() {
                for hint in lines.get(&lnum).into_iter().flatten() {
                    let col = hint
                        .get("position")
                        .and_then(|p| p.get("character"))
                        .and_then(Json::as_i64)
                        .unwrap_or(0);
                    let vt = by_col.entry(col).or_default();
                    let pad = |key| matches!(hint.get(key), Some(Json::Bool(true)));
                    if pad("paddingLeft") {
                        vt.push(Object::Array(vec![Object::Str(" ".into())]));
                    }
                    vt.push(Object::Array(vec![
                        Object::Str(label(hint)),
                        Object::Str("LspInlayHint".into()),
                    ]));
                    if pad("paddingRight") {
                        vt.push(Object::Array(vec![Object::Str(" ".into())]));
                    }
                }
            }
            state.applied.insert(lnum, version);
            Some(by_col)
        });
        let Some(by_col) = chunks else { continue };
        feature::clear(buf, ns, lnum, lnum + 1)?;
        for (col, vt) in by_col {
            api::call(
                "nvim_buf_set_extmark",
                &[
                    Object::Int(buf.0.into()),
                    Object::Int(ns.into()),
                    Object::Int(lnum),
                    Object::Int(col),
                    Object::Dict(vec![
                        ("virt_text_pos".into(), Object::Str("inline".into())),
                        ("ephemeral".into(), Object::Bool(false)),
                        ("virt_text".into(), Object::Array(vt)),
                    ]),
                ],
            )?;
        }
    }
    Ok(())
}
