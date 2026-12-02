//! Inline suggestions owned by the Steel LSP client.

use std::cell::RefCell;
use std::collections::BTreeMap;

use crate::api::autocmd::{self, AutocmdOptions};
use crate::runtime_rs::plugins::snippet::{SnippetEnv, SnippetSession};
use crate::script::native::{self, NativeEvent, NativeResult};
use crate::script::{Object, ScriptFn};

use super::buf_feature as feature;
use super::client::HandlerContext;
use super::json::Json;
use super::state::{self, Bufnr};
use super::{ClientId, OffsetEncoding, api, completion_editor, convert, log, util};

const METHOD: &str = "textDocument/inlineCompletion";
const DELAY: u64 = 200;

type Point = (i64, i64);
pub type OnAccept = Box<dyn FnOnce(&Json) -> Result<Option<Json>, String>>;

#[derive(Default)]
struct State {
    global: Option<bool>,
    buffers: BTreeMap<Bufnr, bool>,
    clients: BTreeMap<ClientId, bool>,
    generation: u64,
    namespace: Option<u32>,
    active: BTreeMap<Bufnr, BufferCompletion>,
}

struct BufferCompletion {
    snapshot: Snapshot,
    generation: u64,
    timer: Option<state::CancelTimer>,
    pending: BTreeMap<ClientId, i64>,
    preview: Option<Candidate>,
    items: BTreeMap<ClientId, Vec<Candidate>>,
    selected: usize,
}

impl BufferCompletion {
    fn selected(&self) -> Option<&Candidate> {
        self.items
            .values()
            .flat_map(|items| items.iter())
            .nth(self.selected)
    }

    fn count(&self) -> usize {
        self.items.values().map(Vec::len).sum()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Snapshot {
    win: i64,
    cursor: Point,
    tick: i64,
}

impl Snapshot {
    fn current(buf: Bufnr) -> Option<Self> {
        if api::current_buf() != i64::from(buf.0) {
            return None;
        }
        let win = api::current_win();
        let (row, col) = api::win_cursor(win).ok()?;
        Some(Self {
            win,
            cursor: (row - 1, col),
            tick: api::int_of("nvim_buf_get_changedtick", &[Object::Int(buf.0.into())]).ok()?,
        })
    }
}

#[derive(Clone)]
enum InsertText {
    Plain(String),
    Snippet { source: String, preview: String },
}

impl InsertText {
    fn decode(text: &Json) -> Option<Self> {
        if let Some(text) = text.as_str() {
            return Some(Self::Plain(text.to_owned()));
        }
        if text.get("kind")?.as_str()? != "snippet" {
            return None;
        }
        let source = text.get("value")?.as_str()?.to_owned();
        let (preview, _) = SnippetSession::new()
            .expand(&source, 0, 0, &SnippetEnv::new())
            .ok()?;
        Some(Self::Snippet { source, preview })
    }

    fn preview(&self) -> &str {
        match self {
            Self::Plain(text) => text,
            Self::Snippet { preview, .. } => preview,
        }
    }

    fn to_json(&self) -> Json {
        match self {
            Self::Plain(text) => Json::Str(text.clone()),
            Self::Snippet { source, .. } => Json::Object(vec![
                ("kind".into(), Json::Str("snippet".into())),
                ("value".into(), Json::Str(source.clone())),
            ]),
        }
    }
}

#[derive(Clone)]
struct Candidate {
    client: ClientId,
    text: InsertText,
    range: Option<(Point, Point)>,
    filter: Option<String>,
    command: Option<Json>,
}

impl Candidate {
    fn decode(
        client: ClientId,
        item: &Json,
        mut point: impl FnMut(&Json) -> Option<Point>,
        text_key: &str,
        filter_key: &str,
    ) -> Option<Self> {
        let range = match item.get("range") {
            None | Some(Json::Null) => None,
            Some(range) => {
                let start = point(range.get("start")?)?;
                let end = point(range.get("end")?)?;
                if end.0 != start.0 || end < start {
                    return None;
                }
                Some((start, end))
            }
        };
        Some(Self {
            client,
            text: InsertText::decode(item.get(text_key)?)?,
            range,
            filter: item
                .get(filter_key)
                .and_then(Json::as_str)
                .map(str::to_owned),
            command: item.get("command").filter(|c| **c != Json::Null).cloned(),
        })
    }

    fn to_json(&self, index: usize) -> Json {
        let mut fields = vec![
            ("client_id".into(), Json::Int(self.client.0.into())),
            ("insert_text".into(), self.text.to_json()),
            ("_index".into(), Json::Int(index as i64 + 1)),
        ];
        if let Some(filter) = &self.filter {
            fields.push(("_filter_text".into(), Json::Str(filter.clone())));
        }
        if let Some(command) = &self.command {
            fields.push(("command".into(), command.clone()));
        }
        if let Some((start, end)) = self.range {
            let point = |(row, col)| {
                Json::Object(vec![
                    ("line".into(), Json::Int(row)),
                    ("character".into(), Json::Int(col)),
                ])
            };
            fields.push((
                "range".into(),
                Json::Object(vec![
                    ("start".into(), point(start)),
                    ("end".into(), point(end)),
                ]),
            ));
        }
        Json::Object(fields)
    }
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

pub fn is_enabled(buf: Option<Bufnr>, client: Option<ClientId>) -> bool {
    STATE.with_borrow(|s| {
        client
            .and_then(|id| s.clients.get(&id).copied())
            .or(s.global)
            .unwrap_or(true)
            && buf
                .and_then(|b| s.buffers.get(&b).copied())
                .or(s.global)
                .unwrap_or(false)
    })
}

pub fn enable(enabled: bool, buf: Option<Bufnr>, client: Option<ClientId>) -> Result<(), String> {
    if let Some(id) = client
        && state::with_client_ref(id, |_| ()).is_none()
    {
        return Err(format!("Client not found for id {}", id.0));
    }
    if enabled {
        install()?;
    }
    let active = STATE.with_borrow_mut(|s| {
        if let Some(id) = client {
            s.clients.insert(id, enabled);
        } else if let Some(buf) = buf {
            s.buffers.insert(buf, enabled);
        } else {
            s.global = Some(enabled);
            s.clients.retain(|_, local| *local != enabled);
            s.buffers.retain(|_, local| *local != enabled);
        }
        s.active
            .keys()
            .filter(|&&active| buf.is_none_or(|b| b == active))
            .copied()
            .collect::<Vec<_>>()
    });
    for active in active {
        clear(active);
    }
    let current = state::editor().current_buf();
    if buf.is_none_or(|b| b == current) && insert_mode() {
        queue(current, true);
    }
    Ok(())
}

fn install() -> Result<(), String> {
    if STATE.with_borrow(|s| s.namespace.is_some()) {
        return Ok(());
    }
    let callback = native::register(|payload| {
        let NativeEvent::Autocmd(event) = payload else {
            return NativeResult::Keep;
        };
        let buf = Bufnr(event.buf);
        match event.event.as_str() {
            "InsertEnter" => queue(buf, true),
            "CursorMovedI" | "TextChangedI" | "TextChangedP" => queue(buf, false),
            "InsertLeave" | "BufLeave" | "BufUnload" | "BufReadPost" => clear(buf),
            "BufWipeout" => {
                clear(buf);
                STATE.with_borrow_mut(|s| s.buffers.remove(&buf));
            }
            "LspAttach" | "LspDetach" if insert_mode() => {
                state::editor().schedule(Box::new(move || queue(buf, true)));
            }
            _ => {}
        }
        NativeResult::Keep
    });
    autocmd::create_autocmd(
        &[
            "InsertEnter",
            "CursorMovedI",
            "TextChangedI",
            "TextChangedP",
            "InsertLeave",
            "BufLeave",
            "BufUnload",
            "BufReadPost",
            "BufWipeout",
            "LspAttach",
            "LspDetach",
        ],
        AutocmdOptions::default(),
        ScriptFn::native(callback),
    )?;
    let namespace = state::editor().create_namespace("nvim.lsp.inline_completion");
    STATE.with_borrow_mut(|s| s.namespace = Some(namespace));
    Ok(())
}

fn insert_mode() -> bool {
    api::call("nvim_get_mode", &[]).is_ok_and(
        |mode| matches!(convert::field(&mode, "mode"), Some(Object::Str(m)) if m.starts_with('i')),
    )
}

fn hide(buf: Bufnr) {
    if let Some(ns) = STATE.with_borrow(|s| s.namespace) {
        let _ = feature::clear(buf, ns, 0, -1);
    }
}

fn retire(buf: Bufnr) -> Option<BufferCompletion> {
    let mut old = STATE.with_borrow_mut(|s| s.active.remove(&buf))?;
    if let Some(stop) = old.timer.take() {
        stop();
    }
    for (client, pending) in std::mem::take(&mut old.pending) {
        state::cancel_request(client, pending);
    }
    Some(old)
}

fn clear(buf: Bufnr) {
    if retire(buf).is_some() {
        hide(buf);
    }
}

fn request_enabled(buf: Bufnr, client: ClientId) -> bool {
    is_enabled(Some(buf), Some(client))
        || STATE.with_borrow(|s| {
            s.global.is_none()
                && s.clients.get(&client) == Some(&true)
                && !s.buffers.contains_key(&buf)
        })
}

fn queue(buf: Bufnr, force: bool) {
    let Some(snapshot) = Snapshot::current(buf) else {
        return;
    };
    let clients: Vec<_> = feature::clients(buf, METHOD, None)
        .into_iter()
        .filter(|&id| request_enabled(buf, id))
        .collect();
    if clients.is_empty() {
        clear(buf);
        return;
    }
    if !force
        && STATE.with_borrow(|s| {
            s.active
                .get(&buf)
                .is_some_and(|active| active.snapshot == snapshot)
        })
    {
        return;
    }

    let preview = retire(buf).and_then(|old| old.selected().cloned().or(old.preview));
    let generation = STATE.with_borrow_mut(|s| {
        s.generation += 1;
        s.active.insert(
            buf,
            BufferCompletion {
                snapshot,
                generation: s.generation,
                timer: None,
                pending: BTreeMap::new(),
                preview,
                items: BTreeMap::new(),
                selected: 0,
            },
        );
        s.generation
    });
    show(buf, false);
    let stop = state::editor().start_timer(
        DELAY,
        Box::new(move || {
            STATE.with_borrow_mut(|s| {
                if let Some(active) = s.active.get_mut(&buf)
                    && active.generation == generation
                {
                    active.timer.take();
                }
            });
            request(buf, snapshot, generation, clients);
        }),
    );
    STATE.with_borrow_mut(|s| {
        if let Some(active) = s.active.get_mut(&buf) {
            active.timer = Some(stop);
        }
    });
}

/// Whether `generation` is still the live completion for an unchanged buffer.
/// The mode is not checked: like Neovim, a queued request is sent even when
/// InsertEnter fired without a real Insert mode (`:doautocmd InsertEnter`).
fn fresh(buf: Bufnr, snapshot: Snapshot, generation: u64) -> bool {
    STATE.with_borrow(|s| {
        s.active
            .get(&buf)
            .is_some_and(|active| active.generation == generation)
    }) && Snapshot::current(buf) == Some(snapshot)
}

/// `fresh` and in Insert mode: Neovim only shows or accepts items there.
fn current(buf: Bufnr, snapshot: Snapshot, generation: u64) -> bool {
    fresh(buf, snapshot, generation) && insert_mode()
}

fn request(buf: Bufnr, snapshot: Snapshot, generation: u64, clients: Vec<ClientId>) {
    if !fresh(buf, snapshot, generation) {
        return;
    }
    for client in clients {
        if !state::buf_is_attached(buf, client) || !request_enabled(buf, client) {
            continue;
        }
        let encoding = feature::encoding(client);
        let Ok(Json::Object(mut params)) =
            util::make_position_params(Some(snapshot.win), Some(encoding))
        else {
            continue;
        };
        params.push((
            "context".into(),
            Json::Object(vec![("triggerKind".into(), Json::Int(2))]),
        ));
        let pending = feature::request(
            client,
            buf,
            METHOD,
            Json::Object(params),
            move |client, buf, version, error, result| {
                let active = STATE.with_borrow_mut(|s| {
                    let Some(active) = s.active.get_mut(&buf) else {
                        return false;
                    };
                    if active.generation != generation {
                        return false;
                    }
                    active.pending.remove(&client);
                    true
                });
                if !active
                    || !feature::is_current(buf, version)
                    || !current(buf, snapshot, generation)
                    || !state::buf_is_attached(buf, client)
                    || !request_enabled(buf, client)
                {
                    return;
                }
                if let Some(error) = error {
                    log::error(&[METHOD.into(), error.message.as_str().into()]);
                } else {
                    receive(buf, client, encoding, generation, result);
                }
            },
        );
        if let Some(pending) = pending {
            STATE.with_borrow_mut(|s| {
                if let Some(active) = s.active.get_mut(&buf)
                    && active.generation == generation
                {
                    active.pending.insert(client, pending);
                }
            });
        }
    }
}

fn point(buf: Bufnr, json: &Json, encoding: OffsetEncoding) -> Option<Point> {
    let row = json.get("line")?.as_i64()?;
    let column = json.get("character")?.as_i64()?;
    if !(0..feature::line_count(buf)).contains(&row) || column < 0 {
        return None;
    }
    let line = feature::buf_lines(buf, row, row + 1).pop()?;
    let byte = feature::byte_col(&line, encoding, column);
    line.is_char_boundary(byte as usize).then_some((row, byte))
}

fn receive(
    buf: Bufnr,
    client: ClientId,
    encoding: OffsetEncoding,
    generation: u64,
    result: Option<&Json>,
) {
    let items = result
        .and_then(|value| value.get("items").unwrap_or(value).as_array())
        .unwrap_or_default()
        .iter()
        .filter_map(|item| {
            Candidate::decode(
                client,
                item,
                |p| point(buf, p, encoding),
                "insertText",
                "filterText",
            )
        })
        .collect();
    STATE.with_borrow_mut(|s| {
        if let Some(active) = s.active.get_mut(&buf)
            && active.generation == generation
        {
            active.preview = None;
            active.items.insert(client, items);
            active.selected = 0;
        }
    });
    show(buf, false);
}

fn chunk(text: String, hl: &str) -> Object {
    Object::Array(vec![Object::Str(text), Object::Str(hl.into())])
}

fn show(buf: Bufnr, index: bool) {
    hide(buf);
    let Some((namespace, snapshot, item, hint)) = STATE.with_borrow(|s| {
        let active = s.active.get(&buf)?;
        let candidate = active.selected().or(active.preview.as_ref())?.clone();
        let hint = index.then(|| format!(" ({}/{})", active.selected + 1, active.count()));
        Some((s.namespace?, active.snapshot, candidate, hint))
    }) else {
        return;
    };
    let text = item.text.preview();
    let (start, end) = item.range.unwrap_or((snapshot.cursor, snapshot.cursor));
    let (row, col) = start;
    let Some(line) = feature::buf_lines(buf, row, row + 1).pop() else {
        return;
    };
    let Some(suffix) = line.get(col as usize..) else {
        return;
    };
    let mut lines = text.split('\n');
    let first = lines.next().unwrap_or_default();
    let prefix = suffix
        .chars()
        .zip(first.chars())
        .take_while(|(current, inserted)| current == inserted)
        .map(|(_, inserted)| inserted.len_utf8())
        .sum::<usize>();
    let before_cursor = if row == snapshot.cursor.0 {
        snapshot.cursor.1.saturating_sub(col).max(0) as usize
    } else {
        0
    };
    let skip = prefix.max(before_cursor);
    let display = first.get(skip..).unwrap_or_default();
    let col = col + (skip.min(suffix.len()) as i64);
    let mut virt_text = vec![chunk(display.to_owned(), "ComplHint")];
    let mut virt_lines: Vec<_> = lines
        .map(|line| vec![chunk(line.to_owned(), "ComplHint")])
        .collect();
    if let Some(hint) = hint {
        virt_lines
            .last_mut()
            .unwrap_or(&mut virt_text)
            .push(chunk(hint, "ComplHintMore"));
    }
    let _ = api::call(
        "nvim_buf_set_extmark",
        &[
            Object::Int(buf.0.into()),
            Object::Int(namespace.into()),
            Object::Int(row),
            Object::Int(col),
            Object::Dict(vec![
                ("virt_text".into(), Object::Array(virt_text)),
                (
                    "virt_lines".into(),
                    Object::Array(virt_lines.into_iter().map(Object::Array).collect()),
                ),
                (
                    "virt_text_pos".into(),
                    Object::Str(if start == end { "inline" } else { "overlay" }.into()),
                ),
                ("hl_mode".into(), Object::Str("combine".into())),
            ]),
        ],
    );
}

pub fn select(buf: Option<Bufnr>, count: i64, wrap: bool) {
    let buf = buf.unwrap_or_else(|| state::editor().current_buf());
    let changed = STATE.with_borrow_mut(|s| {
        let Some(active) = s.active.get_mut(&buf) else {
            return false;
        };
        let n = active.count() as i64;
        if n == 0 {
            return false;
        }
        let target = (active.selected as i64).saturating_add(count);
        active.selected = if wrap {
            target.rem_euclid(n)
        } else {
            target.clamp(0, n - 1)
        } as usize;
        true
    });
    if changed {
        show(buf, true);
    }
}

pub fn get(buf: Option<Bufnr>, on_accept: Option<OnAccept>) -> bool {
    let buf = buf.unwrap_or_else(|| state::editor().current_buf());
    let Some((snapshot, generation, item, index)) = STATE.with_borrow(|s| {
        let active = s.active.get(&buf)?;
        Some((
            active.snapshot,
            active.generation,
            active.selected()?.clone(),
            active.selected,
        ))
    }) else {
        return false;
    };
    if !current(buf, snapshot, generation) {
        return false;
    }
    state::editor().schedule(Box::new(move || {
        if !current(buf, snapshot, generation)
            || !state::buf_is_attached(buf, item.client)
            || !request_enabled(buf, item.client)
        {
            return;
        }
        clear(buf);
        let result = (|| {
            let item = if let Some(on_accept) = on_accept {
                let Some(json) = on_accept(&item.to_json(index))? else {
                    return Ok(());
                };
                Candidate::decode(
                    item.client,
                    &json,
                    |p| point(buf, p, OffsetEncoding::Utf8),
                    "insert_text",
                    "_filter_text",
                )
                .ok_or("invalid inline completion item returned by on_accept")?
            } else {
                item
            };
            if Snapshot::current(buf) == Some(snapshot) && insert_mode() {
                accept(buf, snapshot, item)?;
            }
            Ok::<(), String>(())
        })();
        if let Err(err) = result {
            log::error(&[METHOD.into(), err.as_str().into()]);
        }
    }));
    true
}

fn accept(buf: Bufnr, snapshot: Snapshot, item: Candidate) -> Result<(), String> {
    match item.text {
        InsertText::Plain(text) => {
            if let Some(((row, col), (end_row, end_col))) = item.range {
                let lines: Vec<_> = text
                    .split('\n')
                    .map(|s| Object::Str(s.to_owned()))
                    .collect();
                let end = text.rsplit('\n').next().unwrap_or_default().len() as i64;
                let new_row = row + lines.len() as i64;
                let new_col = if lines.len() == 1 { col + end } else { end };
                api::call(
                    "nvim_buf_set_text",
                    &[
                        Object::Int(buf.0.into()),
                        Object::Int(row),
                        Object::Int(col),
                        Object::Int(end_row),
                        Object::Int(end_col),
                        Object::Array(lines),
                    ],
                )?;
                api::call(
                    "nvim_win_set_cursor",
                    &[
                        Object::Int(snapshot.win),
                        Object::Array(vec![Object::Int(new_row), Object::Int(new_col)]),
                    ],
                )?;
            } else {
                api::call(
                    "nvim_paste",
                    &[Object::Str(text), Object::Bool(false), Object::Int(0)],
                )?;
            }
        }
        InsertText::Snippet { source, .. } => completion_editor::apply_snippet_at(
            buf,
            snapshot.cursor.0 as usize,
            snapshot.cursor.1 as usize,
            &source,
        )?,
    }
    if let Some(command) = item.command {
        let ctx = HandlerContext {
            method: METHOD.into(),
            client_id: item.client,
            request_id: None,
            bufnr: Some(buf),
            params: None,
            version: None,
        };
        state::exec_cmd(item.client, &command, &ctx, None)?;
    }
    Ok(())
}
