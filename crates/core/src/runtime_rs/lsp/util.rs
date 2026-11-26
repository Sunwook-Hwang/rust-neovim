//! `vim.lsp.util`: params builders, location lists and `show_document`.
//! The floating preview lives in `float.rs`.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashSet};

use super::api::{self, int};
use super::client::{uri_from_bufname, uri_to_fname};
use super::completion::lua_sort;
use super::convert::json_to_object;
use super::json::Json;
use super::position::{byte_index_lax, utf_index_lax};
use super::state::{self, Bufnr, ClientFilter};
use super::{ClientId, OffsetEncoding};
use crate::script::Object;

thread_local! {
    static NOTIFIED: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

/// `vim.notify_once`.
pub(crate) fn notify_once(msg: &str, level: i64) {
    let fresh = NOTIFIED.with(|n| n.borrow_mut().insert(msg.to_owned()));
    if fresh {
        api::notify(msg, level);
    }
}

/// `vim.uri_from_bufnr`.
pub(crate) fn uri_from_bufnr(buf: i64) -> String {
    let name = api::str_of("nvim_buf_get_name", &[Object::Int(buf)]).unwrap_or_default();
    uri_from_bufname(&name)
}

/// `vim.uri_to_bufnr`: `bufadd(uri_to_fname(uri))`.
pub(crate) fn uri_to_bufnr(uri: &str) -> i64 {
    api::call_function("bufadd", vec![Object::Str(uri_to_fname(uri))])
        .map(|v| int(&v))
        .unwrap_or(0)
}

fn client_encoding(id: ClientId) -> Option<OffsetEncoding> {
    state::with_client_ref(id, |c| c.offset_encoding)
}

fn buf_clients(buf: i64) -> Vec<ClientId> {
    state::get_clients(&ClientFilter {
        bufnr: Some(Bufnr(api::resolve_buf(Some(buf)) as i32)),
        ..Default::default()
    })
}

/// `util._get_offset_encoding(bufnr)`.
pub(crate) fn get_offset_encoding(buf: i64) -> Option<OffsetEncoding> {
    let mut found: Option<OffsetEncoding> = None;
    for id in buf_clients(buf) {
        let this = client_encoding(id);
        match found {
            None => found = this,
            Some(enc) if Some(enc) != this => notify_once(
                "warning: multiple different client offset_encodings detected for buffer, vim.lsp.util._get_offset_encoding() uses the offset_encoding from the first client",
                api::LOG_WARN,
            ),
            Some(_) => {}
        }
    }
    found
}

fn position(line: i64, character: i64) -> Json {
    Json::Object(vec![
        ("line".into(), Json::Int(line)),
        ("character".into(), Json::Int(character)),
    ])
}

/// `make_position_param(win, position_encoding)`.
fn make_position_param(win: i64, enc: OffsetEncoding) -> Result<Json, String> {
    let buf = api::int_of("nvim_win_get_buf", &[Object::Int(win)])?;
    let (row, col) = api::win_cursor(win)?;
    let row = row - 1;
    let lines = api::call(
        "nvim_buf_get_lines",
        &[
            Object::Int(buf),
            Object::Int(row),
            Object::Int(row + 1),
            Object::Bool(true),
        ],
    )?;
    let Some(Object::Str(line)) = (match lines {
        Object::Array(mut items) if !items.is_empty() => Some(items.swap_remove(0)),
        _ => None,
    }) else {
        return Ok(position(0, 0));
    };
    let col = utf_index_lax(line.as_bytes(), enc, usize::try_from(col).unwrap_or(0));
    Ok(position(row, col as i64))
}

fn text_document(buf: i64) -> Json {
    Json::Object(vec![("uri".into(), Json::Str(uri_from_bufnr(buf)))])
}

/// `vim.lsp.util.make_position_params(win, position_encoding)`.
pub(crate) fn make_position_params(
    win: Option<i64>,
    enc: Option<OffsetEncoding>,
) -> Result<Json, String> {
    let win = win.unwrap_or(0);
    let buf = api::int_of("nvim_win_get_buf", &[Object::Int(win)])?;
    let enc = match enc {
        Some(enc) => enc,
        None => {
            notify_once(
                "position_encoding param is required in vim.lsp.util.make_position_params. Defaulting to position encoding of the first client.",
                api::LOG_WARN,
            );
            // Upstream indexes a nil encoding into `vim.str_utfindex`, which raises.
            get_offset_encoding(buf).ok_or("Invalid encoding: nil")?
        }
    };
    Ok(Json::Object(vec![
        ("textDocument".into(), text_document(buf)),
        ("position".into(), make_position_param(win, enc)?),
    ]))
}

/// `vim.lsp.util.get_effective_tabstop()` for the current buffer.
fn effective_tabstop() -> Result<i64, String> {
    let sw = int(&api::buf_option(0, "shiftwidth")?);
    Ok(if sw == 0 {
        int(&api::buf_option(0, "tabstop")?)
    } else {
        sw
    })
}

/// `vim.lsp.util.make_formatting_params(options)`: `tbl_extend('keep')`, so
/// caller keys win.
pub(crate) fn make_formatting_params(options: Option<Json>) -> Result<Json, String> {
    let mut options = match options {
        Some(Json::Object(map)) => map,
        Some(Json::Array(items)) if items.is_empty() => Vec::new(),
        Some(_) => return Err("options: expected table".into()),
        None => Vec::new(),
    };
    let defaults = [
        ("tabSize", Json::Int(effective_tabstop()?)),
        (
            "insertSpaces",
            Json::Bool(api::buf_option(0, "expandtab")?.is_truthy()),
        ),
    ];
    for (key, value) in defaults {
        if !options.iter().any(|(k, v)| k == key && !v.is_null()) {
            options.retain(|(k, _)| k != key);
            options.push((key.to_owned(), value));
        }
    }
    Ok(Json::Object(vec![
        ("textDocument".into(), text_document(0)),
        ("options".into(), Json::Object(options)),
    ]))
}

/// `get_lines(bufnr, rows)`: loaded buffers through the API, other `file:`
/// buffers straight from disk, other schemes after `bufload`.
fn get_lines(buf: i64, rows: &[i64]) -> Result<BTreeMap<i64, String>, String> {
    let buf = api::resolve_buf(Some(buf));
    let from_buffer = |buf| -> Result<BTreeMap<i64, String>, String> {
        let mut out = BTreeMap::new();
        for &row in rows {
            let line = api::buf_lines(buf, row, row + 1)?
                .into_iter()
                .next()
                .unwrap_or_default();
            out.insert(row, line);
        }
        Ok(out)
    };
    if int(&api::call_function("bufloaded", vec![Object::Int(buf)])?) == 1 {
        return from_buffer(buf);
    }
    if !uri_from_bufnr(buf).starts_with("file") {
        api::call_function("bufload", vec![Object::Int(buf)])?;
        return from_buffer(buf);
    }
    let filename = api::str_of("nvim_buf_get_name", &[Object::Int(buf)])?;
    if std::path::Path::new(&filename).is_dir() {
        return Ok(BTreeMap::new());
    }
    let Ok(data) = std::fs::read(&filename) else {
        return Ok(BTreeMap::new());
    };
    let file_lines: Vec<&[u8]> = data.split(|&b| b == b'\n').collect();
    Ok(rows
        .iter()
        .map(|&row| {
            let line = usize::try_from(row)
                .ok()
                .and_then(|r| file_lines.get(r))
                .map(|l| String::from_utf8_lossy(l).into_owned())
                .unwrap_or_default();
            (row, line)
        })
        .collect())
}

/// `util._get_line_byte_from_position`.
pub(crate) fn line_byte_from_position(
    buf: i64,
    pos: &Json,
    enc: OffsetEncoding,
) -> Result<i64, String> {
    let col = pos.get("character").and_then(Json::as_i64).unwrap_or(0);
    if col > 0 {
        let row = pos.get("line").and_then(Json::as_i64).unwrap_or(0);
        let line = get_lines(buf, &[row])?.remove(&row).unwrap_or_default();
        return Ok(byte_index_lax(line.as_bytes(), enc, col as usize) as i64);
    }
    Ok(col)
}

fn pos_of(range: &Json, key: &str) -> (i64, i64) {
    let p = range.get(key);
    let get = |k| p.and_then(|p| p.get(k)).and_then(Json::as_i64).unwrap_or(0);
    (get("line"), get("character"))
}

/// `vim.lsp.util.locations_to_items(locations, position_encoding)`.
pub(crate) fn locations_to_items(
    locations: &[Json],
    enc: Option<OffsetEncoding>,
) -> Result<Vec<Object>, String> {
    let enc = match enc {
        Some(enc) => enc,
        None => {
            notify_once(
                "locations_to_items must be called with valid position encoding",
                api::LOG_WARN,
            );
            let first = buf_clients(0)
                .first()
                .copied()
                .ok_or("attempt to index a nil value")?;
            client_encoding(first).unwrap_or_default()
        }
    };
    // `vim.spairs` walks the uris in sorted order.
    let mut grouped: BTreeMap<String, Vec<(&Json, &Json)>> = BTreeMap::new();
    for d in locations {
        let uri = d
            .get("uri")
            .or_else(|| d.get("targetUri"))
            .and_then(Json::as_str)
            .unwrap_or_default();
        let range = d
            .get("range")
            .or_else(|| d.get("targetSelectionRange"))
            .unwrap_or(&Json::Null);
        grouped.entry(uri.to_owned()).or_default().push((range, d));
    }
    let mut items = Vec::new();
    for (uri, mut rows) in grouped {
        lua_sort(&mut rows, &|a: &(&Json, &Json), b: &(&Json, &Json)| {
            pos_of(a.0, "start") < pos_of(b.0, "start")
        });
        let filename = uri_to_fname(&uri);
        let mut line_numbers = Vec::new();
        for (range, _) in &rows {
            let (start, end) = (pos_of(range, "start").0, pos_of(range, "end").0);
            line_numbers.push(start);
            if start != end {
                line_numbers.push(end);
            }
        }
        let lines = get_lines(uri_to_bufnr(&uri), &line_numbers)?;
        for (range, location) in rows {
            let (row, character) = pos_of(range, "start");
            let (end_row, end_character) = pos_of(range, "end");
            let line = lines.get(&row).cloned().unwrap_or_default();
            let end_line = lines.get(&end_row).map(String::as_str).unwrap_or_default();
            let col = byte_index_lax(line.as_bytes(), enc, character as usize) as i64;
            let end_col = byte_index_lax(end_line.as_bytes(), enc, end_character as usize) as i64;
            items.push(Object::Dict(vec![
                ("filename".into(), Object::Str(filename.clone())),
                ("lnum".into(), Object::Int(row + 1)),
                ("end_lnum".into(), Object::Int(end_row + 1)),
                ("col".into(), Object::Int(col + 1)),
                ("end_col".into(), Object::Int(end_col + 1)),
                ("text".into(), Object::Str(line)),
                ("user_data".into(), json_to_object(location)),
            ]));
        }
    }
    Ok(items)
}

/// `create_window_without_focus`.
fn create_window_without_focus() -> Result<i64, String> {
    let prev = api::current_win();
    api::command("new")?;
    let new = api::current_win();
    api::call("nvim_set_current_win", &[Object::Int(prev)])?;
    Ok(new)
}

/// `vim.lsp.util.show_document(location, position_encoding, opts)`.
pub(crate) fn show_document(
    location: &Json,
    enc: Option<OffsetEncoding>,
    reuse_win: bool,
    focus: Option<bool>,
) -> Result<bool, String> {
    let Some(uri) = location
        .get("uri")
        .or_else(|| location.get("targetUri"))
        .and_then(Json::as_str)
    else {
        return Ok(false);
    };
    let Some(enc) = enc else {
        notify_once(
            "show_document must be called with valid position encoding",
            api::LOG_WARN,
        );
        return Ok(false);
    };
    let buf = uri_to_bufnr(uri);
    let focus = focus.unwrap_or(true);
    if focus {
        api::command("normal! m'")?;
        let fn_int = |name: &str, arg: &str| {
            api::call_function(name, vec![Object::Str(arg.to_owned())]).map(|v| int(&v))
        };
        let from = Object::Array(vec![
            Object::Int(fn_int("bufnr", "%")?),
            Object::Int(fn_int("line", ".")?),
            Object::Int(fn_int("col", ".")?),
            Object::Int(0),
        ]);
        let tagname = api::call_function("expand", vec![Object::Str("<cword>".into())])?;
        let items = Object::Array(vec![Object::Dict(vec![
            ("tagname".into(), tagname),
            ("from".into(), from),
        ])]);
        let win = api::call_function("win_getid", Vec::new())?;
        api::call_function(
            "settagstack",
            vec![
                win,
                Object::Dict(vec![("items".into(), items)]),
                Object::Str("t".into()),
            ],
        )?;
    }
    let reused = if reuse_win {
        match api::call_function("win_findbuf", vec![Object::Int(buf)])? {
            Object::Array(wins) => wins.first().map(int),
            _ => None,
        }
    } else {
        None
    };
    let win = match reused {
        Some(win) => win,
        None if focus => api::current_win(),
        None => create_window_without_focus()?,
    };
    api::set_buf_option(buf, "buflisted", Object::Bool(true))?;
    api::call("nvim_win_set_buf", &[Object::Int(win), Object::Int(buf)])?;
    if focus {
        api::call("nvim_set_current_win", &[Object::Int(win)])?;
    }
    let range = location
        .get("range")
        .or_else(|| location.get("targetSelectionRange"))
        .filter(|r| !r.is_null());
    if let Some(range) = range {
        let start = range.get("start").unwrap_or(&Json::Null);
        let row = start.get("line").and_then(Json::as_i64).unwrap_or(0);
        let col = line_byte_from_position(buf, start, enc)?;
        api::call(
            "nvim_win_set_cursor",
            &[
                Object::Int(win),
                Object::Array(vec![Object::Int(row + 1), Object::Int(col)]),
            ],
        )?;
        api::win_call(win as i32, || api::command("normal! zv"))?;
        let mode = api::call("nvim_get_mode", &[])?;
        if matches!(super::convert::field(&mode, "mode"), Some(Object::Str(m)) if m == "i") {
            let line = api::buf_lines(buf, row, row + 1)?
                .into_iter()
                .next()
                .unwrap_or_default();
            if col >= line.len() as i64 {
                let keys = api::call(
                    "nvim_replace_termcodes",
                    &[
                        Object::Str("<End>".into()),
                        Object::Bool(true),
                        Object::Bool(true),
                        Object::Bool(true),
                    ],
                )?;
                api::call(
                    "nvim_feedkeys",
                    &[keys, Object::Str("n".into()), Object::Bool(false)],
                )?;
            }
        }
    }
    Ok(true)
}

fn resolve_encoding(
    buf: i64,
    enc: Option<OffsetEncoding>,
    func: &str,
) -> Result<OffsetEncoding, String> {
    if let Some(enc) = enc {
        return Ok(enc);
    }
    notify_once(
        &format!(
            "position_encoding param is required in vim.lsp.util.{func}. Defaulting to position encoding of the first client."
        ),
        api::LOG_WARN,
    );
    get_offset_encoding(buf).ok_or_else(|| "Invalid encoding: nil".to_owned())
}

/// `vim.lsp.util.make_range_params(win, position_encoding)`.
pub(crate) fn make_range_params(
    win: Option<i64>,
    enc: Option<OffsetEncoding>,
) -> Result<Json, String> {
    let win = win.unwrap_or(0);
    let buf = api::int_of("nvim_win_get_buf", &[Object::Int(win)])?;
    let enc = resolve_encoding(buf, enc, "make_range_params")?;
    let position = make_position_param(win, enc)?;
    Ok(Json::Object(vec![
        ("textDocument".into(), text_document(buf)),
        (
            "range".into(),
            Json::Object(vec![
                ("start".into(), position.clone()),
                ("end".into(), position),
            ]),
        ),
    ]))
}

/// `vim.lsp.util.character_offset(buf, row, col, offset_encoding)`.
pub(crate) fn character_offset(
    buf: i64,
    row: i64,
    col: i64,
    enc: OffsetEncoding,
) -> Result<i64, String> {
    let line = get_lines(buf, &[row])?.remove(&row).unwrap_or_default();
    Ok(utf_index_lax(line.as_bytes(), enc, usize::try_from(col).unwrap_or(0)) as i64)
}

/// `vim.lsp.util.make_given_range_params(start_pos, end_pos, bufnr, position_encoding)`.
/// Positions are `(row, col)` mark-indexed.
pub(crate) fn make_given_range_params(
    start_pos: Option<(i64, i64)>,
    end_pos: Option<(i64, i64)>,
    buf: Option<i64>,
    enc: Option<OffsetEncoding>,
) -> Result<Json, String> {
    let buf = api::resolve_buf(buf);
    let enc = resolve_encoding(buf, enc, "make_given_range_params")?;
    let mark = |name: &str| -> Result<(i64, i64), String> {
        match api::call(
            "nvim_buf_get_mark",
            &[Object::Int(buf), Object::Str(name.into())],
        )? {
            Object::Array(p) if p.len() == 2 => Ok((int(&p[0]), int(&p[1]))),
            _ => Ok((0, 0)),
        }
    };
    let (mut a, mut b) = (
        match start_pos {
            Some(p) => p,
            None => mark("<")?,
        },
        match end_pos {
            Some(p) => p,
            None => mark(">")?,
        },
    );
    a.0 -= 1;
    b.0 -= 1;
    if a.1 > 0 {
        a.1 = character_offset(buf, a.0, a.1, enc)?;
    }
    if b.1 > 0 {
        b.1 = character_offset(buf, b.0, b.1, enc)?;
    }
    if !matches!(api::global_option("selection")?, Object::Str(s) if s == "exclusive") {
        b.1 += 1;
    }
    Ok(Json::Object(vec![
        ("textDocument".into(), text_document(buf)),
        (
            "range".into(),
            Json::Object(vec![
                ("start".into(), position(a.0, a.1)),
                ("end".into(), position(b.0, b.1)),
            ]),
        ),
    ]))
}
