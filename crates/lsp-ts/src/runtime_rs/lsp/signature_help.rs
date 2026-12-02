//! `vim.lsp.buf.signature_help` (upstream `runtime/lua/vim/lsp/buf.lua`) and the
//! `vim.lsp.util` helpers it uses: `convert_signature_help_to_markdown_lines`,
//! `convert_input_to_markdown_lines` and the charwise case of `vim.hl.range`.

use std::cell::RefCell;
use std::rc::Rc;

use crate::script::Object;

use super::buf::{MultiHandler, Params, ResultEntry, buf_request_all};
use super::buf_feature as feature;
use super::client::HandlerContext;
use super::float::{self, PreviewOpts};
use super::json::Json;
use super::state::{self, Bufnr};
use super::util::{line_byte_from_position, make_position_params};
use super::{ClientId, api};

const METHOD: &str = "textDocument/signatureHelp";
const LOG_ERROR: i64 = 4;
const CYCLE_RHS: &str = "<Cmd>call v:steel._rvim_lsp_signature_cycle()<CR>";

type Sessions = std::collections::BTreeMap<i64, (Rc<RefCell<Session>>, i64)>;

thread_local! {
    /// Cycling state of each open signature float, by float buffer.
    static SESSIONS: RefCell<Sessions> = RefCell::default();
}

/// Upstream `split_lines(s, no_blank)`.
fn split_lines(s: &str, no_blank: bool) -> Vec<String> {
    let s = s.replace("\r\n", "\n").replace('\r', "\n");
    let raw = split_trimempty(&s);
    let codeblock = |l: &str| l.starts_with("    ") || l.starts_with('\t');
    let mut lines: Vec<String> = Vec::new();
    let mut in_desc = true;
    for (i, line) in raw.iter().enumerate() {
        let start_annotation = starts_annotation(line);
        in_desc = !start_annotation && in_desc;
        if start_annotation && no_blank && !lines.last().is_none_or(|l| is_blank(l)) {
            lines.push(String::new());
        }
        let blank = is_blank(line);
        let keep_blank = blank && codeblock(raw.get(i + 1).map_or("", String::as_str));
        if in_desc || !no_blank || !blank || keep_blank {
            lines.push(line.clone());
        }
    }
    lines
}

/// `vim.split(s, '\n', { plain = true, trimempty = true })`.
fn split_trimempty(s: &str) -> Vec<String> {
    let mut parts: Vec<String> = s.split('\n').map(str::to_owned).collect();
    while parts.first().is_some_and(String::is_empty) {
        parts.remove(0);
    }
    while parts.last().is_some_and(String::is_empty) {
        parts.pop();
    }
    parts
}

/// Lua `line:find('^%s*$')`.
fn is_blank(line: &str) -> bool {
    line.bytes()
        .all(|b| matches!(b, b' ' | b'\t' | b'\n' | b'\x0b' | b'\x0c' | b'\r'))
}

/// Lua `line:find('^ ?%@.?[pr]')`.
fn starts_annotation(line: &str) -> bool {
    let b = line.as_bytes();
    let b = b.strip_prefix(b" ").unwrap_or(b);
    let Some(rest) = b.strip_prefix(b"@") else {
        return false;
    };
    let pr = |c: Option<&u8>| matches!(c, Some(b'p' | b'r'));
    pr(rest.first()) || pr(rest.get(1))
}

/// `vim.lsp.util.convert_input_to_markdown_lines(input, contents)`.
pub fn convert_input_to_markdown_lines(input: &Json, contents: &mut Vec<String>) {
    match input {
        Json::Str(s) => contents.extend(split_lines(s, true)),
        Json::Object(_) if input.get("kind").is_some_and(|k| !matches!(k, Json::Null)) => {
            let value = input.get("value").and_then(Json::as_str).unwrap_or("");
            contents.extend(split_lines(value, true));
        }
        Json::Object(_)
            if input
                .get("language")
                .is_some_and(|k| !matches!(k, Json::Null)) =>
        {
            let language = input.get("language").and_then(Json::as_str).unwrap_or("");
            contents.push(format!("```{language}"));
            let value = input.get("value").and_then(Json::as_str).unwrap_or("");
            contents.extend(split_lines(value, false));
            contents.push("```".to_owned());
        }
        Json::Array(items) => {
            for item in items {
                convert_input_to_markdown_lines(item, contents);
            }
        }
        _ => {}
    }
}

/// Lua `s:find(needle, init, true)`: 1-based byte index.
fn find_plain(s: &str, needle: &str, init: usize) -> Option<usize> {
    let (s, needle) = (s.as_bytes(), needle.as_bytes());
    if init == 0 || init > s.len() + 1 {
        return None;
    }
    if needle.is_empty() {
        return Some(init);
    }
    s[init - 1..]
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|p| p + init)
}

/// Upstream `get_pos_from_offset(offset, contents)`.
fn pos_from_offset(offset: i64, contents: &[String]) -> Option<(i64, i64)> {
    let mut i = 0i64;
    for (l, line) in contents.iter().enumerate() {
        let len = line.len() as i64;
        if offset >= i && offset < i + len {
            return Some((l as i64, offset - i + 1));
        }
        i += len + 1;
    }
    None
}

/// `vim.lsp.util.convert_signature_help_to_markdown_lines({ signatures = { signature } },
/// ft, triggers)`: the lines and the active parameter's highlight range.
pub fn convert_signature_to_markdown_lines(
    signature: &Json,
    ft: Option<&str>,
    triggers: &[String],
) -> Result<(Vec<String>, Option<[i64; 4]>), String> {
    let mut contents = Vec::new();
    let label_raw = signature.get("label").and_then(Json::as_str).unwrap_or("");
    let label = match ft {
        Some(ft) => format!("```{ft}\n{label_raw}\n```"),
        None => label_raw.to_owned(),
    };
    contents.extend(split_trimempty(&label));
    if let Some(doc) = signature
        .get("documentation")
        .filter(|d| !matches!(d, Json::Null))
    {
        let doc = match doc {
            Json::Str(s) => Json::Object(vec![
                ("kind".into(), Json::Str("plaintext".into())),
                ("value".into(), Json::Str(s.clone())),
            ]),
            doc => doc.clone(),
        };
        if doc.get("value").and_then(Json::as_str) != Some("") {
            contents.push("---".to_owned());
        }
        convert_input_to_markdown_lines(&doc, &mut contents);
    }
    let mut active_offset: Option<(i64, i64)> = None;
    if let Some(params) = signature
        .get("parameters")
        .and_then(Json::as_array)
        .filter(|p| !p.is_empty())
    {
        let active = signature.get("activeParameter").and_then(Json::as_i64);
        let Some(active) = active.filter(|a| *a >= 0 && (*a as usize) < params.len()) else {
            return Ok((contents, None));
        };
        let parameter = &params[active as usize];
        match parameter.get("label") {
            Some(Json::Array(range)) => {
                let at = |i: usize| range.get(i).and_then(Json::as_i64).unwrap_or(0);
                active_offset = Some((at(0), at(1)));
            }
            label => {
                let parameter_label = label.and_then(Json::as_str).unwrap_or("");
                let mut offset = 1usize;
                for t in triggers {
                    if let Some(trigger) = find_plain(label_raw, t, 1)
                        && (offset == 1 || trigger < offset)
                    {
                        offset = trigger;
                    }
                }
                for (p, param) in params.iter().enumerate() {
                    let Some(plabel) = param.get("label").and_then(Json::as_str) else {
                        return Err("Expected label to be a string".into());
                    };
                    let Some(found) = find_plain(label_raw, plabel, offset) else {
                        break;
                    };
                    offset = found;
                    if p == active as usize {
                        let start = offset as i64 - 1;
                        active_offset = Some((start, start + parameter_label.len() as i64));
                        break;
                    }
                    offset += plabel.len() + 1;
                }
            }
        }
        if let Some(doc) = parameter
            .get("documentation")
            .filter(|d| !matches!(d, Json::Null))
        {
            convert_input_to_markdown_lines(doc, &mut contents);
        }
    }
    let hl = active_offset.and_then(|(mut a, mut b)| {
        if ft.is_some() {
            let first = contents.first().map_or(0, String::len) as i64;
            a += first;
            b += first;
        }
        let (sr, sc) = pos_from_offset(a, &contents)?;
        let (er, ec) = pos_from_offset(b, &contents)?;
        Some([sr, sc, er, ec])
    });
    Ok((contents, hl))
}

/// `vim.hl.range(buf, ns, higroup, start, finish)` for a charwise, exclusive range.
fn hl_range(
    buf: i64,
    ns: u32,
    higroup: &str,
    start: (i64, i64),
    finish: (i64, i64),
) -> Result<(), String> {
    let count = api::int_of("nvim_buf_line_count", &[Object::Int(buf)])?;
    let pos = |(row, col): (i64, i64)| -> (i64, i64) {
        let lnum = (row + 1).min(count);
        let line = feature::buf_lines(Bufnr(buf as i32), lnum - 1, lnum)
            .pop()
            .unwrap_or_default();
        (lnum, (col + 1).min(line.len() as i64 + 1))
    };
    let (p1, p2) = (pos(start), pos(finish));
    if p1.0 <= 0 || p1.1 <= 0 || p2.0 <= 0 || p2.1 <= 0 {
        return Ok(());
    }
    let list = |(l, c): (i64, i64)| {
        Object::Array(vec![
            Object::Int(buf),
            Object::Int(l),
            Object::Int(c),
            Object::Int(0),
        ])
    };
    let region = api::call_function(
        "getregionpos",
        vec![
            list(p1),
            list(p2),
            Object::Dict(vec![
                ("type".into(), Object::Str("v".into())),
                ("exclusive".into(), Object::Bool(true)),
                ("eol".into(), Object::Bool(true)),
            ]),
        ],
    )?;
    let Object::Array(region) = region else {
        return Ok(());
    };
    let corner = |seg: Option<&Object>, i: usize| -> Option<(i64, i64)> {
        let Some(Object::Array(seg)) = seg else {
            return None;
        };
        let Some(Object::Array(p)) = seg.get(i) else {
            return None;
        };
        Some((api::int(p.get(1)?), api::int(p.get(2)?)))
    };
    let (Some(s), Some(e)) = (corner(region.first(), 0), corner(region.last(), 1)) else {
        return Ok(());
    };
    api::call(
        "nvim_buf_set_extmark",
        &[
            Object::Int(buf),
            Object::Int(ns.into()),
            Object::Int(s.0 - 1),
            Object::Int(s.1 - 1),
            Object::Dict(vec![
                ("hl_group".into(), Object::Str(higroup.into())),
                ("end_row".into(), Object::Int(e.0 - 1)),
                ("end_col".into(), Object::Int(e.1)),
                ("priority".into(), Object::Int(200)),
                ("strict".into(), Object::Bool(false)),
            ]),
        ],
    )
    .map(drop)
}

/// Upstream `ctx_is_valid(ctx)`: false for a stale reply.
fn ctx_is_valid(ctx: &HandlerContext) -> bool {
    let Some(buf) = ctx.bufnr else { return false };
    if !state::editor().buf_is_valid(buf)
        || api::current_buf() != i64::from(buf.0)
        || Some(state::buf_version(buf)) != ctx.version
    {
        return false;
    }
    let Some(p) = ctx.params.as_ref().and_then(|p| p.get("position")) else {
        return true;
    };
    let Ok(Object::Array(cur)) = api::call("nvim_win_get_cursor", &[Object::Int(0)]) else {
        return false;
    };
    let (row, col) = (api::int(&cur[0]), api::int(&cur[1]));
    let enc = state::with_client_ref(ctx.client_id, |c| c.offset_encoding);
    row - 1 == p.get("line").and_then(Json::as_i64).unwrap_or(-1)
        && enc.is_some_and(|enc| line_byte_from_position(buf.0.into(), p, enc).ok() == Some(col))
}

/// Upstream `process_signature_help_results(results)`.
fn process_results(
    results: &std::collections::BTreeMap<ClientId, ResultEntry>,
) -> Result<(Vec<(ClientId, Json)>, usize), String> {
    let mut signatures = Vec::new();
    let mut active_signature = 1;
    for (id, r) in results {
        if let Some(err) = &r.err {
            let name = state::with_client_ref(*id, |c| c.name.clone()).unwrap_or_default();
            api::notify(&format!("{name}: {}: {}", err.code, err.message), LOG_ERROR);
            api::command("redraw")?;
            continue;
        }
        let Some(result) = &r.result else { continue };
        let Some(list) = result.get("signatures").and_then(Json::as_array) else {
            continue;
        };
        for (i, sig) in list.iter().enumerate() {
            let mut sig = sig.clone();
            if sig
                .get("activeParameter")
                .is_none_or(|v| matches!(v, Json::Null))
                && let (Json::Object(map), Some(ap)) = (&mut sig, result.get("activeParameter"))
            {
                map.retain(|(k, _)| k != "activeParameter");
                map.push(("activeParameter".into(), ap.clone()));
            }
            if result
                .get("activeSignature")
                .and_then(Json::as_i64)
                .unwrap_or(0)
                == i as i64
            {
                active_signature = signatures.len() + 1;
            }
            signatures.push((*id, sig));
        }
    }
    Ok((signatures, active_signature))
}

struct Session {
    signatures: Vec<(ClientId, Json)>,
    /// 0-based position before the next `show`, as upstream's `idx` before `% total + 1`.
    idx: usize,
    can_cycle: bool,
    ft: String,
    config: PreviewOpts,
    user_title: Option<Object>,
    namespace: u32,
}

/// Upstream `show_signature(update_win)`.
fn show(
    session: &Rc<RefCell<Session>>,
    update_win: Option<i64>,
) -> Result<Option<(i64, i64)>, String> {
    let mut s = session.borrow_mut();
    let total = s.signatures.len();
    s.idx = s.idx % total + 1;
    let (id, sig) = s.signatures[s.idx - 1].clone();
    let triggers: Vec<String> = state::with_client_ref(id, |c| {
        c.server_capabilities
            .get("signatureHelpProvider")
            .and_then(|p| p.get("triggerCharacters"))
            .and_then(Json::as_array)
            .map(|t| {
                t.iter()
                    .filter_map(Json::as_str)
                    .map(str::to_owned)
                    .collect()
            })
    })
    .flatten()
    .unwrap_or_default();
    let (mut lines, mut hl) = convert_signature_to_markdown_lines(&sig, Some(&s.ft), &triggers)?;
    if total > 1 {
        let name = state::with_client_ref(id, |c| c.name.clone()).unwrap_or_default();
        let cycle = if s.can_cycle { " (<C-s> to cycle)" } else { "" };
        let title = s.user_title.clone().unwrap_or_else(|| {
            Object::Str(format!("Signature Help: {name} ({}/{total}){cycle}", s.idx))
        });
        s.config.title = Some(title.clone());
        let winborder = api::global_option("winborder")?;
        let has_border = s.config.border.as_ref().is_some_and(Object::is_truthy)
            || !matches!(&winborder, Object::Str(w) if w.is_empty());
        if !has_border {
            let text = match &title {
                Object::Str(t) => t.clone(),
                other => format!("{other:?}"),
            };
            lines.insert(0, format!("# {text}"));
            if let Some(hl) = hl.as_mut() {
                hl[0] += 1;
                hl[2] += 1;
            }
        }
    }
    s.config.update_win = update_win;
    let config = s.config.clone();
    let ns = s.namespace;
    drop(s);
    let (buf, win) = float::open_floating_preview(&lines, Some("markdown"), config)?;
    if let Some(hl) = hl {
        feature::clear(Bufnr(buf as i32), ns, 0, -1)?;
        hl_range(
            buf,
            ns,
            "LspSignatureActiveParameter",
            (hl[0], hl[1]),
            (hl[2], hl[3]),
        )?;
    }
    Ok(Some((buf, win)))
}

fn set_keymap(buf: i64, lhs: &str, rhs: &str) -> Result<(), String> {
    api::call(
        "nvim_buf_set_keymap",
        &[
            Object::Int(buf),
            Object::Str("n".into()),
            Object::Str(lhs.into()),
            Object::Str(rhs.into()),
            Object::Dict(vec![
                ("desc".into(), Object::Str("Cycle next signature".into())),
                ("noremap".into(), Object::Bool(true)),
            ]),
        ],
    )
    .map(drop)
}

/// The `<Plug>(nvim.lsp.ctrl-s)` action in the float buffer: show the next signature.
pub fn cycle_current() -> Result<(), String> {
    let buf = api::current_buf();
    let Some((session, fwin)) = SESSIONS.with_borrow(|m| m.get(&buf).cloned()) else {
        return Ok(());
    };
    show(&session, Some(fwin)).map(drop)
}

fn on_results(
    results: &std::collections::BTreeMap<ClientId, ResultEntry>,
    ctx: &HandlerContext,
    config: &PreviewOpts,
    silent: bool,
) -> Result<(), String> {
    if !ctx_is_valid(ctx) {
        return Ok(());
    }
    let (signatures, active_signature) = process_results(results)?;
    if signatures.is_empty() {
        if !silent {
            api::notify("No signature help available", api::LOG_INFO);
        }
        return Ok(());
    }
    let buf = ctx.bufnr.map_or(0, |b| i64::from(b.0));
    let ft = match api::buf_option(buf, "filetype")? {
        Object::Str(ft) => ft,
        _ => String::new(),
    };
    let total = signatures.len();
    let session = Rc::new(RefCell::new(Session {
        signatures,
        idx: active_signature - 1,
        can_cycle: total > 1 && config.focusable != Some(false),
        ft,
        user_title: config.title.clone(),
        config: config.clone(),
        namespace: state::editor().create_namespace("nvim.lsp.signature_help"),
    }));
    let Some((fbuf, fwin)) = show(&session, None)? else {
        return Ok(());
    };
    if session.borrow().can_cycle {
        // Keymap callbacks take script refs only; a `v:steel` native function runs the
        // cycle for the float buffer it is pressed in.
        SESSIONS.with_borrow_mut(|m| {
            m.retain(|b, _| state::editor().buf_is_valid(Bufnr(*b as i32)));
            m.insert(fbuf, (session.clone(), fwin));
        });
        set_keymap(fbuf, "<Plug>(nvim.lsp.ctrl-s)", CYCLE_RHS)?;
        let mapped = api::call_function(
            "hasmapto",
            vec![
                Object::Str("<Plug>(nvim.lsp.ctrl-s)".into()),
                Object::Str("n".into()),
            ],
        )?;
        if api::int(&mapped) == 0 {
            // Upstream `vim.keymap.set` makes both noremap; a noremap rhs starting with `<Plug>`
            // is still expanded.
            set_keymap(fbuf, "<C-s>", "<Plug>(nvim.lsp.ctrl-s)")?;
        }
    }
    Ok(())
}

/// `vim.lsp.buf.signature_help(config)`.
pub fn signature_help(mut config: PreviewOpts, silent: bool) -> Result<(), String> {
    config.focus_id = Some(METHOD.to_owned());
    let win = api::current_win();
    let params = Params::PerClient(Rc::new(move |id, _| {
        let enc = state::with_client_ref(id, |c| c.offset_encoding).unwrap_or_default();
        Ok(Some(make_position_params(Some(win), Some(enc))?))
    }));
    let handler: MultiHandler = Rc::new(move |results, ctx| {
        if let Err(err) = on_results(results, ctx, &config, silent) {
            crate::script::report_error("vim.lsp.buf.signature_help", &err);
        }
    });
    buf_request_all(Some(0), METHOD, &params, handler).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sig(label: &str, params: Json, active: i64) -> Json {
        Json::Object(vec![
            ("label".into(), Json::Str(label.into())),
            ("parameters".into(), params),
            ("activeParameter".into(), Json::Int(active)),
        ])
    }

    fn labels(labels: &[&str]) -> Json {
        Json::Array(
            labels
                .iter()
                .map(|l| Json::Object(vec![("label".into(), Json::Str((*l).into()))]))
                .collect(),
        )
    }

    #[test]
    fn active_parameter_found_after_trigger() {
        let s = sig("f(a, b: str)", labels(&["a", "b: str"]), 1);
        let (lines, hl) =
            convert_signature_to_markdown_lines(&s, Some("x"), &["(".into()]).unwrap();
        assert_eq!(lines, ["```x", "f(a, b: str)", "```"]);
        assert_eq!(hl, Some([1, 5, 1, 11]));
    }

    #[test]
    fn out_of_range_parameter_has_no_highlight() {
        let s = sig("f(a)", labels(&["a"]), 3);
        let (_, hl) = convert_signature_to_markdown_lines(&s, None, &[]).unwrap();
        assert_eq!(hl, None);
    }

    #[test]
    fn split_lines_separates_annotations() {
        assert_eq!(
            split_lines("desc\n@param a\n\n@return b", true),
            ["desc", "", "@param a", "@return b"]
        );
        assert_eq!(split_lines("\n\nx\n\n", true), ["x"]);
    }
}
