//! Mirror edits across the active ranges returned by an LSP server.

use std::cell::RefCell;
use std::collections::BTreeMap;

use crate::api::autocmd::{self, AutocmdOptions};
use crate::api::extmark;
use crate::script::native::{self, NativeEvent, NativeResult};
use crate::script::{Object, ScriptFn};

use super::buf_feature as feature;
use super::json::Json;
use super::state::{self, Bufnr};
use super::{ClientId, OffsetEncoding, api, convert, log, util};

const METHOD: &str = "textDocument/linkedEditingRange";
type Scope = (Option<Bufnr>, Option<ClientId>);
type EditorKey = (Bufnr, ClientId);
type Point = (i64, i64);

#[derive(Default)]
struct State {
    enabled: bool,
    overrides: BTreeMap<Scope, bool>,
    autocmd_installed: bool,
    generation: u64,
    editors: BTreeMap<EditorKey, Editor>,
}

struct Editor {
    namespace: u32,
    generation: u64,
    pending: Option<i64>,
    ranges: Option<LinkedRanges>,
}

#[derive(Clone)]
struct LinkedRanges {
    marks: Vec<i64>,
    active: Option<i64>,
    text: String,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

pub fn enable(enabled: bool, buf: Option<Bufnr>, client: Option<ClientId>) -> Result<(), String> {
    if let Some(id) = client
        && (!state::is_installed() || state::with_client_ref(id, |_| ()).is_none())
    {
        return Err(format!("Client not found for id {}", id.0));
    }
    if enabled {
        install_autocmd()?;
    }
    STATE.with_borrow_mut(|s| {
        if buf.is_none() && client.is_none() {
            s.enabled = enabled;
            s.overrides.clear();
        } else {
            s.overrides.insert((buf, client), enabled);
        }
    });
    remove_editors(|(buf, id)| !is_enabled(Some(buf), Some(id)));
    if enabled {
        let current = Bufnr(api::current_buf() as i32);
        state::editor().schedule(Box::new(move || refresh(current)));
    }
    Ok(())
}

pub fn is_enabled(buf: Option<Bufnr>, client: Option<ClientId>) -> bool {
    STATE.with_borrow(|s| {
        s.overrides
            .get(&(buf, client))
            .or_else(|| s.overrides.get(&(buf, None)))
            .or_else(|| s.overrides.get(&(None, client)))
            .copied()
            .unwrap_or(s.enabled)
    })
}

fn install_autocmd() -> Result<(), String> {
    if STATE.with_borrow(|s| s.autocmd_installed) {
        return Ok(());
    }
    let callback = native::register(|payload| {
        let NativeEvent::Autocmd(event) = payload else {
            return NativeResult::Keep;
        };
        let buf = Bufnr(event.buf);
        match event.event.as_str() {
            "LspAttach" => {
                // The native client records the attachment after this event.
                state::editor().schedule(Box::new(move || refresh(buf)));
            }
            "LspDetach" => {
                if let Some(value) = convert::field(&event.data, "client_id")
                    && let Ok(id) = u32::try_from(api::int(value))
                {
                    remove_editors(|key| key == (buf, ClientId(id)));
                }
            }
            "BufUnload" | "BufReadPost" => remove_editors(|(b, _)| b == buf),
            "TextChanged" | "TextChangedI" => {
                let keys = STATE.with_borrow(|s| {
                    s.editors
                        .keys()
                        .filter(|(b, _)| *b == buf)
                        .copied()
                        .collect::<Vec<_>>()
                });
                for key in keys {
                    if let Err(err) = mirror(key) {
                        clear_ranges(key);
                        log::error(&[METHOD.into(), err.as_str().into()]);
                    }
                }
                refresh(buf);
            }
            "CursorMoved" | "BufEnter" => refresh(buf),
            _ => {}
        }
        NativeResult::Keep
    });
    autocmd::create_autocmd(
        &[
            "LspAttach",
            "LspDetach",
            "BufUnload",
            "BufReadPost",
            "TextChanged",
            "TextChangedI",
            "CursorMoved",
            "BufEnter",
        ],
        AutocmdOptions::default(),
        ScriptFn::native(callback),
    )?;
    STATE.with_borrow_mut(|s| s.autocmd_installed = true);
    Ok(())
}

fn remove_editors(remove: impl Fn(EditorKey) -> bool) {
    let keys = STATE.with_borrow(|s| s.editors.keys().copied().collect::<Vec<_>>());
    for key @ (buf, id) in keys {
        if remove(key)
            && let Some(editor) = STATE.with_borrow_mut(|s| s.editors.remove(&key))
        {
            if let Some(pending) = editor.pending {
                state::cancel_request(id, pending);
            }
            let _ = feature::clear(buf, editor.namespace, 0, -1);
        }
    }
}

fn clear_ranges(key: EditorKey) {
    let namespace = STATE.with_borrow_mut(|s| {
        let editor = s.editors.get_mut(&key)?;
        editor.ranges.take().map(|_| editor.namespace)
    });
    if let Some(namespace) = namespace {
        let _ = feature::clear(key.0, namespace, 0, -1);
    }
}

fn cursor(win: i64) -> Result<Point, String> {
    api::win_cursor(win).map(|(row, col)| (row - 1, col))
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
        Some(Self {
            win,
            cursor: cursor(win).ok()?,
            tick: api::int_of("nvim_buf_get_changedtick", &[Object::Int(buf.0.into())]).ok()?,
        })
    }
}

fn refresh(buf: Bufnr) {
    let enabled = STATE.with_borrow(|s| {
        s.enabled
            || s.overrides
                .iter()
                .any(|(&(b, _), &flag)| flag && b.is_none_or(|b| b == buf))
    });
    if !enabled || !state::is_installed() {
        return;
    }
    let Some(snapshot) = Snapshot::current(buf) else {
        return;
    };
    for id in feature::clients(buf, METHOD, None)
        .into_iter()
        .filter(|&id| is_enabled(Some(buf), Some(id)))
    {
        let key = (buf, id);
        let encoding = feature::encoding(id);
        let Ok(params) = util::make_position_params(Some(snapshot.win), Some(encoding)) else {
            continue;
        };
        if !STATE.with_borrow(|s| s.editors.contains_key(&key)) {
            let namespace = state::editor()
                .create_namespace(&format!("nvim.lsp.linked_editing_range:{}", id.0));
            STATE.with_borrow_mut(|s| {
                s.editors.entry(key).or_insert(Editor {
                    namespace,
                    generation: 0,
                    pending: None,
                    ranges: None,
                });
            });
        }
        let (generation, pending) = STATE.with_borrow_mut(|s| {
            s.generation += 1;
            let editor = s.editors.get_mut(&key).expect("editor inserted above");
            editor.generation = s.generation;
            (s.generation, editor.pending.take())
        });
        if let Some(pending) = pending {
            state::cancel_request(id, pending);
        }
        let pending = feature::request(
            id,
            buf,
            METHOD,
            params,
            move |_, buf, version, err, result| {
                let current = STATE.with_borrow_mut(|s| {
                    let Some(editor) = s.editors.get_mut(&key) else {
                        return false;
                    };
                    if editor.generation != generation {
                        return false;
                    }
                    editor.pending = None;
                    true
                });
                if !current
                    || !state::buf_is_attached(buf, id)
                    || !is_enabled(Some(buf), Some(id))
                    || !feature::is_current(buf, version)
                    || !feature::is_loaded(buf)
                    || Snapshot::current(buf) != Some(snapshot)
                {
                    return;
                }
                if let Some(err) = err {
                    log::error(&[METHOD.into(), err.message.as_str().into()]);
                } else if let Err(err) = set_ranges(key, snapshot.cursor, encoding, result) {
                    log::error(&[METHOD.into(), err.as_str().into()]);
                }
            },
        );
        STATE.with_borrow_mut(|s| {
            if let Some(editor) = s.editors.get_mut(&key)
                && editor.generation == generation
            {
                editor.pending = pending;
            }
        });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Range {
    start: Point,
    end: Point,
}

impl Range {
    fn decode(buf: Bufnr, encoding: OffsetEncoding, range: &Json) -> Option<Self> {
        let position = |name: &str| {
            let pos = range.get(name)?;
            let row = pos.get("line")?.as_i64()?;
            let col = pos.get("character")?.as_i64()?;
            if !(0..feature::line_count(buf)).contains(&row) || col < 0 {
                return None;
            }
            let line = feature::buf_lines(buf, row, row + 1).pop()?;
            Some((row, feature::byte_col(&line, encoding, col)))
        };
        Some(Self {
            start: position("start")?,
            end: position("end")?,
        })
    }

    fn contains(self, cursor: Point) -> bool {
        self.start <= cursor && cursor <= self.end
    }

    fn args(self, buf: Bufnr) -> [Object; 5] {
        [
            Object::Int(buf.0.into()),
            Object::Int(self.start.0),
            Object::Int(self.start.1),
            Object::Int(self.end.0),
            Object::Int(self.end.1),
        ]
    }

    fn text(self, buf: Bufnr) -> Result<String, String> {
        let mut args = self.args(buf).to_vec();
        args.push(Object::Dict(Vec::new()));
        let Object::Array(lines) = api::call("nvim_buf_get_text", &args)? else {
            return Err("linked editing range has no buffer text".into());
        };
        lines
            .iter()
            .map(|line| match line {
                Object::Str(line) => Ok(line.as_str()),
                _ => Err("linked editing range has invalid buffer text".into()),
            })
            .collect::<Result<Vec<_>, String>>()
            .map(|lines| lines.join("\n"))
    }

    fn mark(self, buf: Bufnr, namespace: u32) -> Result<i64, String> {
        api::int_of(
            "nvim_buf_set_extmark",
            &[
                Object::Int(buf.0.into()),
                Object::Int(namespace.into()),
                Object::Int(self.start.0),
                Object::Int(self.start.1),
                Object::Dict(vec![
                    ("end_row".into(), Object::Int(self.end.0)),
                    ("end_col".into(), Object::Int(self.end.1)),
                    ("hl_group".into(), Object::Str("LspReferenceTarget".into())),
                    ("right_gravity".into(), Object::Bool(false)),
                    ("end_right_gravity".into(), Object::Bool(true)),
                ]),
            ],
        )
    }

    fn replace(self, buf: Bufnr, text: &str) -> Result<(), String> {
        let mut args = self.args(buf).to_vec();
        args.push(Object::Array(vec![Object::Str(text.into())]));
        api::call("nvim_buf_set_text", &args).map(drop)
    }
}

fn set_ranges(
    key: EditorKey,
    cursor: Point,
    encoding: OffsetEncoding,
    result: Option<&Json>,
) -> Result<(), String> {
    clear_ranges(key);
    let (buf, _) = key;
    let Some(ranges) = result
        .and_then(|value| value.get("ranges"))
        .and_then(Json::as_array)
    else {
        return Ok(());
    };
    let Some(mut ranges) = ranges
        .iter()
        .map(|range| Range::decode(buf, encoding, range))
        .collect::<Option<Vec<_>>>()
    else {
        return Ok(());
    };
    ranges.sort_unstable();
    if ranges.len() < 2
        || ranges.iter().any(|range| range.start > range.end)
        || ranges
            .windows(2)
            .any(|pair| pair[0] == pair[1] || pair[0].end > pair[1].start)
    {
        return Ok(());
    }
    let text = ranges[0].text(buf)?;
    for range in &ranges[1..] {
        if range.text(buf)? != text {
            return Ok(());
        }
    }
    let Some(namespace) = STATE.with_borrow(|s| s.editors.get(&key).map(|editor| editor.namespace))
    else {
        return Ok(());
    };
    let mut marks = Vec::with_capacity(ranges.len());
    let mut active = None;
    for range in ranges {
        match range.mark(buf, namespace) {
            Ok(mark) => {
                marks.push(mark);
                if range.contains(cursor) {
                    active = Some(mark);
                }
            }
            Err(err) => {
                let _ = feature::clear(buf, namespace, 0, -1);
                return Err(err);
            }
        }
    }
    STATE.with_borrow_mut(|s| {
        if let Some(editor) = s.editors.get_mut(&key) {
            editor.ranges = Some(LinkedRanges {
                marks,
                active,
                text,
            });
        }
    });
    Ok(())
}

fn mirror(key: EditorKey) -> Result<(), String> {
    let (buf, id) = key;
    if i64::from(buf.0) != api::current_buf()
        || !state::buf_is_attached(buf, id)
        || !is_enabled(Some(buf), Some(id))
    {
        return Ok(());
    }
    let Some((namespace, ranges)) = STATE.with_borrow(|s| {
        let editor = s.editors.get(&key)?;
        Some((editor.namespace, editor.ranges.as_ref()?.clone()))
    }) else {
        return Ok(());
    };
    let Some(active) = ranges.active else {
        return Ok(());
    };
    let Some(mut live) = ranges
        .marks
        .iter()
        .map(|&mark| {
            let (row, col, end_row, end_col) = extmark::range_by_id(buf.0, namespace.into(), mark)?;
            let point = |r: i32, c: i32| (i64::from(r), i64::from(c));
            Some((
                Range {
                    start: point(row, col),
                    end: point(end_row, end_col),
                },
                mark,
            ))
        })
        .collect::<Option<Vec<_>>>()
    else {
        clear_ranges(key);
        return Ok(());
    };
    live.sort_unstable();
    if live.iter().any(|(range, _)| range.start > range.end)
        || live.windows(2).any(|pair| pair[0].0.end > pair[1].0.start)
    {
        clear_ranges(key);
        return Ok(());
    }
    let Some(&(source, _)) = live.iter().find(|&&(_, mark)| mark == active) else {
        return Ok(());
    };
    if !source.contains(cursor(api::current_win())?) {
        return Ok(());
    }
    let replacement = source.text(buf)?;
    if !replacement
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        clear_ranges(key);
        return Ok(());
    }
    let mut targets = Vec::new();
    for &(range, mark) in &live {
        if mark == active {
            continue;
        }
        let text = range.text(buf)?;
        if text != replacement {
            if text != ranges.text {
                clear_ranges(key);
                return Ok(());
            }
            targets.push(range);
        }
    }
    if replacement == ranges.text || targets.is_empty() {
        return Ok(());
    }
    if api::command("undojoin").is_err() {
        return Ok(());
    }
    for range in targets.into_iter().rev() {
        range.replace(buf, &replacement)?;
    }
    STATE.with_borrow_mut(|s| {
        if let Some(editor) = s.editors.get_mut(&key)
            && let Some(ranges) = editor.ranges.as_mut()
        {
            ranges.text = replacement;
        }
    });
    Ok(())
}
