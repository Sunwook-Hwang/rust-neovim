//! Document color requests and per-client buffer decorations.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use crate::api::autocmd::{self, AutocmdOptions};
use crate::script::native::{self, NativeEvent, NativeResult};
use crate::script::{Object, ScriptFn};

use super::buf_feature as feature;
use super::json::Json;
use super::rpc::ResponseError;
use super::state::{self, Bufnr};
use super::{ClientId, OffsetEncoding, api, log};

const METHOD: &str = "textDocument/documentColor";

#[derive(Default)]
pub enum Style {
    #[default]
    Background,
    Foreground,
    Swatch(String),
    Callback(ScriptFn),
}

type Point = (i64, i64);

struct Highlight {
    start: Point,
    end: Point,
    hex: String,
    group: Option<String>,
    color: Json,
    range: Json,
}

struct Colors {
    version: i64,
    applied: bool,
    highlights: Rc<[Highlight]>,
}

struct ClientState {
    namespace: u32,
    last_request: Option<(i64, u64)>,
    colors: Option<Colors>,
}

struct State {
    enabled: bool,
    style: Rc<Style>,
    installed: bool,
    serial: u64,
    buffer_flags: BTreeMap<Bufnr, bool>,
    client_flags: BTreeMap<ClientId, bool>,
    buffers: BTreeMap<Bufnr, BTreeMap<ClientId, ClientState>>,
    groups: BTreeSet<String>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            enabled: true,
            style: Rc::new(Style::Background),
            installed: false,
            serial: 0,
            buffer_flags: BTreeMap::new(),
            client_flags: BTreeMap::new(),
            buffers: BTreeMap::new(),
            groups: BTreeSet::new(),
        }
    }
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

fn resolve_buf(buf: Bufnr) -> Bufnr {
    if buf.0 == 0 {
        state::editor().current_buf()
    } else {
        buf
    }
}

fn enabled(s: &State, buf: Option<Bufnr>, id: Option<ClientId>) -> bool {
    let buf = buf
        .and_then(|b| s.buffer_flags.get(&b))
        .copied()
        .unwrap_or(s.enabled);
    let client = id
        .and_then(|i| s.client_flags.get(&i))
        .copied()
        .unwrap_or(s.enabled);
    buf && client
}

pub fn is_enabled(buf: Option<Bufnr>, client: Option<ClientId>) -> bool {
    let buf = buf.map(resolve_buf);
    STATE.with_borrow(|s| enabled(s, buf, client))
}

fn install() -> Result<(), String> {
    if STATE.with_borrow(|s| s.installed) {
        return Ok(());
    }
    feature::namespace("nvim.lsp.document_color", on_win)?;
    feature::on_notify(on_notify)?;
    let callback = native::register(|event| {
        if let NativeEvent::Autocmd(event) = event {
            if event.event == "ColorScheme" {
                STATE.with_borrow_mut(|s| s.groups.clear());
                refresh_all();
            } else if event.event == "BufWipeout" {
                STATE.with_borrow_mut(|s| {
                    let buf = Bufnr(event.buf);
                    s.buffer_flags.remove(&buf);
                    s.buffers.remove(&buf);
                });
            }
        }
        NativeResult::Keep
    });
    autocmd::create_autocmd(
        &["ColorScheme", "BufWipeout"],
        AutocmdOptions {
            desc: Some("Refresh document_color and clean up deleted buffers"),
            ..Default::default()
        },
        ScriptFn::native(callback),
    )?;
    STATE.with_borrow_mut(|s| s.installed = true);
    Ok(())
}

pub fn enable(
    enable: bool,
    buf: Option<Bufnr>,
    client: Option<ClientId>,
    style: Option<Style>,
) -> Result<(), String> {
    let buf = buf.map(resolve_buf);
    if let Some(b) = buf
        && !state::editor().buf_is_valid(b)
    {
        return Err(format!("Invalid buffer id: {}", b.0));
    }
    install()?;
    if let Some(style) = style {
        STATE.with_borrow_mut(|s| s.style = Rc::new(style));
        refresh_all();
    }

    let targets = if let Some(buf) = buf {
        vec![buf]
    } else if let Some(id) = client {
        state::with_client_ref(id, |c| c.attached_buffers.keys().copied().collect())
            .unwrap_or_default()
    } else if let Object::Array(bufs) = api::call("nvim_list_bufs", &[])? {
        bufs.into_iter()
            .map(|b| Bufnr(api::int(&b) as i32))
            .collect()
    } else {
        Vec::new()
    };
    for b in targets {
        if enable {
            for id in feature::clients(b, METHOD, client) {
                if !is_enabled(Some(b), Some(id)) {
                    attach(id, b);
                }
            }
        } else {
            let ids = STATE.with_borrow(|s| {
                s.buffers
                    .get(&b)
                    .into_iter()
                    .flat_map(|clients| clients.keys())
                    .copied()
                    .filter(|id| client.is_none_or(|only| *id == only))
                    .collect::<Vec<_>>()
            });
            for id in ids {
                on_detach(id, b);
            }
        }
    }
    STATE.with_borrow_mut(|s| {
        let inherited = s.enabled;
        if let Some(id) = client {
            if enable == inherited {
                s.client_flags.remove(&id);
            } else if state::get_client_by_id(id).is_some() {
                s.client_flags.insert(id, enable);
            }
        } else if let Some(buf) = buf {
            if enable == inherited {
                s.buffer_flags.remove(&buf);
            } else {
                s.buffer_flags.insert(buf, enable);
            }
        } else {
            s.enabled = enable;
            s.buffer_flags.retain(|_, flag| *flag != enable);
            s.client_flags
                .retain(|id, flag| *flag != enable && state::get_client_by_id(*id).is_some());
        }
    });
    Ok(())
}

pub fn on_attach(id: ClientId, buf: Bufnr) {
    if !is_enabled(Some(buf), Some(id)) || !state::supports_method(id, METHOD, Some(buf)) {
        return;
    }
    if let Err(err) = install() {
        log_error(&err);
        return;
    }
    attach(id, buf);
}

fn attach(id: ClientId, buf: Bufnr) {
    if !feature::is_loaded(buf) {
        return;
    }
    let ns = STATE.with_borrow(|s| {
        s.buffers
            .get(&buf)
            .is_none_or(|clients| !clients.contains_key(&id))
    });
    if ns {
        let namespace =
            state::editor().create_namespace(&format!("nvim.lsp.document_color:{}", id.0));
        STATE.with_borrow_mut(|s| {
            s.buffers.entry(buf).or_default().insert(
                id,
                ClientState {
                    namespace,
                    last_request: None,
                    colors: None,
                },
            );
        });
    }
    request(id, buf);
}

pub fn on_detach(id: ClientId, buf: Bufnr) {
    let namespace = STATE.with_borrow_mut(|s| {
        let clients = s.buffers.get_mut(&buf)?;
        let namespace = clients.remove(&id)?.namespace;
        if clients.is_empty() {
            s.buffers.remove(&buf);
        }
        Some(namespace)
    });
    if let Some(ns) = namespace {
        clear_namespace(buf, ns);
    }
}

fn log_error(err: &str) {
    log::error(&["document_color".into(), err.into()]);
}

fn clear_namespace(buf: Bufnr, ns: u32) {
    if state::editor().buf_is_valid(buf) {
        if let Err(err) = feature::clear(buf, ns, 0, -1) {
            log_error(&err);
        }
        feature::redraw(buf);
    }
}

fn reset(id: ClientId, buf: Bufnr) {
    let ns = STATE.with_borrow_mut(|s| {
        let entry = s.buffers.get_mut(&buf)?.get_mut(&id)?;
        entry.last_request = None;
        entry.colors = None;
        Some(entry.namespace)
    });
    if let Some(ns) = ns {
        clear_namespace(buf, ns);
    }
}

fn refresh_all() {
    let targets = STATE.with_borrow(|s| {
        s.buffers
            .iter()
            .flat_map(|(&buf, clients)| clients.keys().map(move |&id| (id, buf)))
            .collect::<Vec<_>>()
    });
    for (id, buf) in targets {
        reset(id, buf);
        request(id, buf);
    }
}

fn on_notify(buf: Bufnr, id: ClientId, method: &str) {
    match method {
        "textDocument/didClose" => reset(id, buf),
        "textDocument/didOpen" | "textDocument/didChange" => request(id, buf),
        _ => {}
    }
}

fn request(id: ClientId, buf: Bufnr) {
    let version = state::buf_version(buf);
    let token = STATE.with_borrow_mut(|s| {
        let entry = s.buffers.get_mut(&buf)?.get_mut(&id)?;
        if entry.last_request.is_some_and(|(sent, _)| sent == version) {
            return None;
        }
        s.serial += 1;
        entry.last_request = Some((version, s.serial));
        Some(s.serial)
    });
    let Some(token) = token else { return };
    let params = Json::Object(vec![("textDocument".into(), feature::text_document(buf))]);
    let sent = feature::request(
        id,
        buf,
        METHOD,
        params,
        move |id, buf, version, err, result| {
            on_reply(id, buf, version, token, err, result);
        },
    );
    if sent.is_none() {
        STATE.with_borrow_mut(|s| {
            if let Some(entry) = s
                .buffers
                .get_mut(&buf)
                .and_then(|clients| clients.get_mut(&id))
                && entry.last_request == Some((version, token))
            {
                entry.last_request = None;
            }
        });
    }
}

fn is_latest(s: &State, id: ClientId, buf: Bufnr, version: i64, token: u64) -> bool {
    s.buffers
        .get(&buf)
        .and_then(|clients| clients.get(&id))
        .is_some_and(|entry| entry.last_request == Some((version, token)))
}

fn on_reply(
    id: ClientId,
    buf: Bufnr,
    version: i64,
    token: u64,
    err: Option<&ResponseError>,
    result: Option<&Json>,
) {
    if !feature::is_current(buf, version)
        || !feature::is_loaded(buf)
        || !STATE.with_borrow(|s| is_latest(s, id, buf, version, token))
    {
        return;
    }
    if let Some(err) = err {
        log_error(&err.message);
        return;
    }
    let Some(result) = result.and_then(Json::as_array) else {
        return;
    };
    let text = if result.is_empty() {
        Vec::new()
    } else {
        feature::buf_lines(buf, 0, -1)
    };
    let enc = feature::encoding(id);
    let style = STATE.with_borrow(|s| Rc::clone(&s.style));
    let highlights = result
        .iter()
        .filter_map(|item| highlight(item, &text, enc, &style))
        .collect::<Rc<[_]>>();
    let updated = STATE.with_borrow_mut(|s| {
        if !is_latest(s, id, buf, version, token) {
            return false;
        }
        let entry = s
            .buffers
            .get_mut(&buf)
            .and_then(|clients| clients.get_mut(&id))
            .unwrap();
        entry.colors = Some(Colors {
            version,
            applied: false,
            highlights,
        });
        true
    });
    if updated {
        feature::redraw(buf);
    }
}

fn point(position: &Json, text: &[String], enc: OffsetEncoding) -> Option<Point> {
    let row = position.get("line")?.as_i64()?;
    let character = position.get("character")?.as_i64()?;
    let index = usize::try_from(row).ok()?;
    let col = if let Some(line) = text.get(index) {
        feature::byte_col(line, enc, character)
    } else if index == text.len() && character == 0 {
        0 // A range may end just after the last line.
    } else {
        return None;
    };
    Some((row, col))
}

fn rgb(color: &Json, channel: &str) -> Option<u8> {
    let value = match color.get(channel)? {
        Json::Int(n) => *n as f64,
        Json::Float(f) => *f,
        _ => return None,
    };
    (0.0..=1.0)
        .contains(&value)
        .then(|| (value * 255.0).round() as u8)
}

fn highlight(
    item: &Json,
    text: &[String],
    enc: OffsetEncoding,
    style: &Style,
) -> Option<Highlight> {
    let color = item.get("color")?;
    let range = item.get("range")?;
    let start = point(range.get("start")?, text, enc)?;
    let end = point(range.get("end")?, text, enc)?;
    if end < start {
        return None;
    }
    let rgb = [
        rgb(color, "red")?,
        rgb(color, "green")?,
        rgb(color, "blue")?,
    ];
    let [r, g, b] = rgb;
    let hex = format!("#{r:02x}{g:02x}{b:02x}");
    let group = if matches!(style, Style::Callback(_)) {
        None
    } else {
        match hl_group(&hex, rgb, matches!(style, Style::Background)) {
            Ok(group) => Some(group),
            Err(err) => {
                log_error(&err);
                return None;
            }
        }
    };
    Some(Highlight {
        start,
        end,
        hex,
        group,
        color: color.clone(),
        range: range.clone(),
    })
}

fn hl_group(hex: &str, rgb: [u8; 3], background: bool) -> Result<String, String> {
    let style = if background {
        "background"
    } else {
        "foreground"
    };
    let name = format!("LspDocumentColor_{}_{style}", &hex[1..]);
    if !STATE.with_borrow(|s| s.groups.contains(&name)) {
        let mut attrs = Vec::new();
        if background {
            let [r, g, b] = rgb.map(|v| (f64::from(v) / 255.0).powf(2.2));
            let bright = 0.2126 * r + 0.7152 * g + 0.0722 * b > 0.5;
            attrs.push(("bg".into(), Object::Str(hex.into())));
            attrs.push((
                "fg".into(),
                Object::Str(if bright { "#000000" } else { "#ffffff" }.into()),
            ));
        } else {
            attrs.push(("fg".into(), Object::Str(hex.into())));
        }
        api::call(
            "nvim_set_hl",
            &[
                Object::Int(0),
                Object::Str(name.clone()),
                Object::Dict(attrs),
            ],
        )?;
        STATE.with_borrow_mut(|s| s.groups.insert(name.clone()));
    }
    Ok(name)
}

fn on_win(buf: Bufnr, _: i64, _: i64) -> Result<(), String> {
    let version = state::buf_version(buf);
    let Some((style, pending)) = STATE.with_borrow_mut(|s| {
        let clients = s.buffers.get_mut(&buf)?;
        let pending = clients
            .values_mut()
            .filter_map(|entry| {
                let colors = entry.colors.as_mut()?;
                if colors.version != version || colors.applied {
                    return None;
                }
                colors.applied = true;
                Some((entry.namespace, Rc::clone(&colors.highlights)))
            })
            .collect::<Vec<_>>();
        Some((Rc::clone(&s.style), pending))
    }) else {
        return Ok(());
    };
    for (ns, highlights) in pending {
        feature::clear(buf, ns, 0, -1)?;
        for hl in highlights.iter() {
            render(buf, ns, &style, hl)?;
        }
    }
    Ok(())
}

fn render(buf: Bufnr, ns: u32, style: &Style, hl: &Highlight) -> Result<(), String> {
    let (start_row, start_col) = hl.start;
    let (end_row, end_col) = hl.end;
    if let Style::Callback(callback) = style {
        let range = Object::Dict(vec![
            ("start_row".into(), Object::Int(start_row)),
            ("start_col".into(), Object::Int(start_col)),
            ("end_row".into(), Object::Int(end_row)),
            ("end_col".into(), Object::Int(end_col)),
            ("buf".into(), Object::Int(buf.0.into())),
        ]);
        return callback
            .call_scalar(&[
                Object::Int(buf.0.into()),
                range,
                Object::Str(hl.hex.clone()),
            ])
            .map(drop)
            .map_err(|err| err.message);
    }
    let Some(group) = &hl.group else {
        return Ok(());
    };
    let attrs = if let Style::Swatch(text) = style {
        vec![
            ("virt_text_pos".into(), Object::Str("inline".into())),
            (
                "virt_text".into(),
                Object::Array(vec![Object::Array(vec![
                    Object::Str(text.clone()),
                    Object::Str(group.clone()),
                ])]),
            ),
        ]
    } else {
        vec![
            ("end_row".into(), Object::Int(end_row)),
            ("end_col".into(), Object::Int(end_col)),
            ("hl_group".into(), Object::Str(group.clone())),
            ("strict".into(), Object::Bool(false)),
        ]
    };
    api::call(
        "nvim_buf_set_extmark",
        &[
            Object::Int(buf.0.into()),
            Object::Int(ns.into()),
            Object::Int(start_row),
            Object::Int(start_col),
            Object::Dict(attrs),
        ],
    )
    .map(drop)
}

pub fn color_presentation() -> Result<(), String> {
    let buf = state::editor().current_buf();
    if !STATE.with_borrow(|s| s.buffers.contains_key(&buf)) {
        api::notify(
            "documentColor is not enabled for this buffer.",
            api::LOG_WARN,
        );
        return Ok(());
    }
    let (row, col) = api::win_cursor(api::current_win())?;
    let cursor = (row - 1, col);
    let version = state::buf_version(buf);
    let found = STATE.with_borrow(|s| {
        s.buffers.get(&buf)?.iter().find_map(|(&id, client)| {
            let colors = client
                .colors
                .as_ref()
                .filter(|colors| colors.version == version)?;
            let hl = colors
                .highlights
                .iter()
                .find(|hl| hl.start <= cursor && cursor <= hl.end)?;
            Some((id, hl.color.clone(), hl.range.clone()))
        })
    });
    if let Some((id, color, range)) = found {
        super::color_presentation::present(buf, id, color, range)
    } else {
        api::notify("No color information under cursor.", api::LOG_WARN);
        Ok(())
    }
}
