//! Steel bindings for `rvim/stdlib-native`.
//!
//! Exposes pure-Rust runtime plugins (`snippet`, `ui_open`, `osc52`,
//! `comment`, `version`) as a Steel `BuiltInModule`. Every entry point catches
//! panics so no unwind crosses an `extern "C"` boundary.

use std::cell::RefCell;
use std::panic::{self, AssertUnwindSafe};
use std::process::{Command, Stdio};

use steel::gc::Gc;
use steel::rerrs::ErrorKind;
use steel::rvals::{FromSteelVal, SteelHashMap, SteelVector};
use steel::steel_vm::builtin::{Arity, BuiltInModule};
use steel::{HashMap, SteelErr, SteelVal};

use super::{comment, editorconfig, osc52, snippet, ui_open, version};

#[derive(Clone, Copy, PartialEq, Eq)]
enum TabstopGravity {
    Expand,
    Lock,
    Shift,
}

#[derive(Clone)]
struct SnippetTabstopMark {
    index: u32,
    extmark_id: i64,
}

struct SnippetEditorState {
    buf: i64,
    ns: i64,
    snippet_extmark_id: i64,
    tabstops: Vec<SnippetTabstopMark>,
    current_tabstop_pos: usize,
    syncing: bool,
}

thread_local! {
    static SNIPPET_SESSION: RefCell<snippet::SnippetSession> =
        RefCell::new(snippet::SnippetSession::new());
    static SNIPPET_EDITOR_STATE: RefCell<Option<SnippetEditorState>> =
        const { RefCell::new(None) };
}

fn guard<T, F: FnOnce() -> Result<T, SteelErr>>(f: F) -> Result<T, SteelErr> {
    match panic::catch_unwind(AssertUnwindSafe(f)) {
        Ok(res) => res,
        Err(payload) => {
            let msg = payload
                .downcast_ref::<&str>()
                .copied()
                .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
                .unwrap_or("panic in rvim/stdlib-native builtin");
            Err(SteelErr::new(ErrorKind::Generic, msg.to_string()))
        }
    }
}

fn type_err(msg: impl Into<String>) -> SteelErr {
    SteelErr::new(ErrorKind::TypeMismatch, msg.into())
}

fn generic_err(msg: impl Into<String>) -> SteelErr {
    SteelErr::new(ErrorKind::Generic, msg.into())
}

fn make_hash(entries: impl IntoIterator<Item = (&'static str, SteelVal)>) -> SteelVal {
    let mut map = HashMap::new();
    for (k, v) in entries {
        map.insert(SteelVal::StringV(k.into()), v);
    }
    SteelVal::HashMapV(SteelHashMap::from(Gc::new(map)))
}

fn make_string_vec(items: impl IntoIterator<Item = String>) -> SteelVal {
    SteelVal::VectorV(SteelVector::from_iter(
        items.into_iter().map(|s| SteelVal::StringV(s.into())),
    ))
}

fn expect_string(val: Option<&SteelVal>, context: &str) -> Result<String, SteelErr> {
    match val {
        Some(SteelVal::StringV(s) | SteelVal::SymbolV(s)) => Ok(s.to_string()),
        _ => Err(type_err(format!("{context} expects a string"))),
    }
}

fn expect_string_seq(val: Option<&SteelVal>, context: &str) -> Result<Vec<String>, SteelErr> {
    let Some(val) = val else {
        return Err(type_err(format!(
            "{context} expects a vector or list of strings"
        )));
    };
    let items = match val {
        SteelVal::VectorV(v) => v.iter().cloned().collect::<Vec<_>>(),
        SteelVal::ListV(l) => l.iter().cloned().collect::<Vec<_>>(),
        SteelVal::MutableVector(mv) => mv.get(),
        other => Vec::<SteelVal>::from_steelval(other)
            .map_err(|_| type_err(format!("{context} expects a vector or list of strings")))?,
    };
    items
        .into_iter()
        .map(|v| match v {
            SteelVal::StringV(s) => Ok(s.to_string()),
            _ => Err(type_err(format!("{context} expects strings"))),
        })
        .collect()
}

fn hash_key_str(k: &SteelVal) -> Option<&str> {
    match k {
        SteelVal::StringV(s) | SteelVal::SymbolV(s) => Some(s.as_str()),
        _ => None,
    }
}

fn span_to_hash(span: &snippet::SnippetSpan, text: Option<String>) -> SteelVal {
    let mut entries = Vec::with_capacity(8);
    if let Some(t) = text {
        entries.push(("text", SteelVal::StringV(t.into())));
    }
    entries.push(("index", SteelVal::IntV(span.index as isize)));
    entries.push(("start", SteelVal::IntV(span.start_byte as isize)));
    entries.push(("end", SteelVal::IntV(span.end_byte as isize)));
    entries.push(("start_row", SteelVal::IntV(span.start_row as isize)));
    entries.push(("start_col", SteelVal::IntV(span.start_col as isize)));
    entries.push(("end_row", SteelVal::IntV(span.end_row as isize)));
    entries.push(("end_col", SteelVal::IntV(span.end_col as isize)));
    make_hash(entries)
}

pub(crate) fn select_snippet_span(span: &snippet::SnippetSpan) -> Result<(), String> {
    use crate::runtime_rs::lsp::api;
    use crate::script::Object;

    let mode = match api::call_function("mode", vec![])? {
        Object::Str(s) => s,
        _ => String::new(),
    };
    api::call(
        "nvim_win_set_cursor",
        &[
            Object::Int(0),
            Object::Array(vec![
                Object::Int(span.start_row as i64 + 1),
                Object::Int(span.start_col as i64),
            ]),
        ],
    )?;
    let is_empty = span.start_row == span.end_row && span.start_col == span.end_col;
    if span.index == 0 || is_empty {
        if mode != "i" {
            let line = match api::call("nvim_get_current_line", &[])? {
                Object::Str(s) => s,
                _ => String::new(),
            };
            let startinsert = if span.end_col >= line.len() {
                "startinsert!"
            } else {
                "startinsert"
            };
            if mode.starts_with('s') || mode.starts_with('S') {
                api::call(
                    "nvim_command",
                    &[Object::Str(
                        "call feedkeys(nvim_replace_termcodes('<Esc>', v:true, v:false, v:true), 'n')"
                            .into(),
                    )],
                )?;
            }
            api::call("nvim_command", &[Object::Str(startinsert.into())])?;
        }
    } else {
        let prefix = if mode != "n" { "<Esc>" } else { "" };
        let cmd = format!(
            "call feedkeys(nvim_replace_termcodes('{prefix}<Cmd>call cursor({},{})<CR>v<Cmd>call cursor({},{})<CR>o<C-g><C-r>_', v:true, v:false, v:true), 'n')",
            span.start_row + 1,
            span.start_col + 1,
            span.end_row + 1,
            span.end_col,
        );
        api::call("nvim_command", &[Object::Str(cmd)])?;
    }
    Ok(())
}

fn get_extmark_range(buf: i64, ns: i64, id: i64) -> Option<(usize, usize, usize, usize)> {
    use crate::runtime_rs::lsp::{api, convert};
    use crate::script::Object;

    let res = api::call(
        "nvim_buf_get_extmark_by_id",
        &[
            Object::Int(buf),
            Object::Int(ns),
            Object::Int(id),
            Object::Dict(vec![("details".into(), Object::Bool(true))]),
        ],
    )
    .ok()?;
    let Object::Array(arr) = res else {
        return None;
    };
    if arr.len() < 2 {
        return None;
    }
    let start_row = api::int(&arr[0]).max(0) as usize;
    let start_col = api::int(&arr[1]).max(0) as usize;
    let (end_row, end_col) = if let Some(details) = arr.get(2) {
        let er = convert::field(details, "end_row")
            .map(|v| api::int(v).max(0) as usize)
            .unwrap_or(start_row);
        let ec = convert::field(details, "end_col")
            .map(|v| api::int(v).max(0) as usize)
            .unwrap_or(start_col);
        (er, ec)
    } else {
        (start_row, start_col)
    };
    Some((start_row, start_col, end_row, end_col))
}

fn set_range_extmark(
    buf: i64,
    ns: i64,
    range: (usize, usize, usize, usize),
    gravity: TabstopGravity,
    hl_group: Option<&str>,
) -> Result<i64, String> {
    use crate::runtime_rs::lsp::api;
    use crate::script::Object;

    let (right_gravity, end_right_gravity) = match gravity {
        TabstopGravity::Expand => (false, true),
        TabstopGravity::Lock => (false, false),
        TabstopGravity::Shift => (true, true),
    };
    let mut opts = vec![
        ("right_gravity".into(), Object::Bool(right_gravity)),
        ("end_right_gravity".into(), Object::Bool(end_right_gravity)),
        ("end_row".into(), Object::Int(range.2 as i64)),
        ("end_col".into(), Object::Int(range.3 as i64)),
    ];
    if let Some(hl) = hl_group {
        opts.push(("hl_group".into(), Object::Str(hl.into())));
    }
    api::int_of(
        "nvim_buf_set_extmark",
        &[
            Object::Int(buf),
            Object::Int(ns),
            Object::Int(range.0 as i64),
            Object::Int(range.1 as i64),
            Object::Dict(opts),
        ],
    )
}

fn update_tabstop_gravities(st: &mut SnippetEditorState) {
    use crate::runtime_rs::lsp::api;
    use crate::script::Object;

    let active_pos = st.current_tabstop_pos;
    for (pos, mark) in st.tabstops.iter_mut().enumerate() {
        let Some(range) = get_extmark_range(st.buf, st.ns, mark.extmark_id) else {
            continue;
        };
        let (gravity, hl) = if pos == active_pos {
            (TabstopGravity::Expand, "SnippetTabstopActive")
        } else if pos < active_pos {
            (TabstopGravity::Lock, "SnippetTabstop")
        } else {
            (TabstopGravity::Shift, "SnippetTabstop")
        };
        let _ = api::call(
            "nvim_buf_del_extmark",
            &[
                Object::Int(st.buf),
                Object::Int(st.ns),
                Object::Int(mark.extmark_id),
            ],
        );
        if let Ok(new_id) = set_range_extmark(st.buf, st.ns, range, gravity, Some(hl)) {
            mark.extmark_id = new_id;
        }
    }
}

fn pos_in_range(row: usize, col: usize, r: (usize, usize, usize, usize)) -> bool {
    (row > r.0 || (row == r.0 && col >= r.1)) && (row < r.2 || (row == r.2 && col <= r.3))
}

fn check_snippet_cursor_bounds() {
    use crate::runtime_rs::lsp::api;
    use crate::script::Object;

    let mode = match api::call_function("mode", vec![]) {
        Ok(Object::Str(s)) => s,
        _ => String::new(),
    };
    if !(mode.starts_with('i') || mode.starts_with('s') || mode.starts_with('S')) {
        return;
    }
    let Ok((r1, c0)) = api::win_cursor(api::current_win()) else {
        clear_snippet_editor_session();
        return;
    };
    let cr = (r1 - 1).max(0) as usize;
    let cc = c0.max(0) as usize;

    let action = SNIPPET_EDITOR_STATE.with(|cell| {
        let mut guard = cell.borrow_mut();
        let st = guard.as_mut()?;
        if st.syncing {
            return Some(None);
        }
        let Some(srange) = get_extmark_range(st.buf, st.ns, st.snippet_extmark_id) else {
            return Some(Some(None));
        };
        if !pos_in_range(cr, cc, srange) {
            return Some(Some(None));
        }
        for (pos, mark) in st.tabstops.iter().enumerate() {
            let Some(tr) = get_extmark_range(st.buf, st.ns, mark.extmark_id) else {
                continue;
            };
            if pos_in_range(cr, cc, tr) && mark.index != 0 {
                let idx = mark.index;
                if st.current_tabstop_pos != pos {
                    st.current_tabstop_pos = pos;
                    update_tabstop_gravities(st);
                }
                return Some(Some(Some(idx)));
            }
        }
        Some(Some(None))
    });

    match action {
        Some(Some(Some(idx))) => {
            SNIPPET_SESSION.with(|cell| cell.borrow_mut().set_current_tabstop_index(idx));
        }
        Some(Some(None)) => {
            clear_snippet_editor_session();
        }
        _ => {}
    }
}

fn sync_snippet_text_change() {
    use crate::runtime_rs::lsp::api;
    use crate::script::Object;

    let (buf, ns, snippet_id, active_index, active_id, mirror_ids) = match SNIPPET_EDITOR_STATE
        .with(|cell| {
            let guard = cell.borrow();
            let st = guard.as_ref()?;
            if st.syncing {
                return None;
            }
            let active = st.tabstops.get(st.current_tabstop_pos)?;
            let mirrors: Vec<(usize, i64)> = st
                .tabstops
                .iter()
                .enumerate()
                .filter(|(pos, m)| *pos != st.current_tabstop_pos && m.index == active.index)
                .map(|(pos, m)| (pos, m.extmark_id))
                .collect();
            Some((
                st.buf,
                st.ns,
                st.snippet_extmark_id,
                active.index,
                active.extmark_id,
                mirrors,
            ))
        }) {
        Some(v) => v,
        None => return,
    };

    let line_count = api::int_of("nvim_buf_line_count", &[Object::Int(buf)])
        .unwrap_or(0)
        .max(0) as usize;
    let Some(srange) = get_extmark_range(buf, ns, snippet_id) else {
        clear_snippet_editor_session();
        return;
    };
    if (srange.0 == srange.2 && srange.1 == srange.3) || srange.2 + 1 > line_count {
        clear_snippet_editor_session();
        return;
    }
    if mirror_ids.is_empty() || active_index == 0 {
        return;
    }
    let Some(arange) = get_extmark_range(buf, ns, active_id) else {
        return;
    };
    let text_lines = match api::call(
        "nvim_buf_get_text",
        &[
            Object::Int(buf),
            Object::Int(arange.0 as i64),
            Object::Int(arange.1 as i64),
            Object::Int(arange.2 as i64),
            Object::Int(arange.3 as i64),
            Object::Dict(Vec::new()),
        ],
    ) {
        Ok(Object::Array(arr)) => arr
            .into_iter()
            .map(|o| match o {
                Object::Str(s) => s,
                _ => String::new(),
            })
            .collect::<Vec<_>>(),
        _ => return,
    };
    let line_objs: Vec<Object> = text_lines.iter().cloned().map(Object::Str).collect();
    let added_rows = text_lines.len().saturating_sub(1);
    let last_len = text_lines.last().map_or(0, String::len);

    SNIPPET_EDITOR_STATE.with(|cell| {
        if let Some(st) = cell.borrow_mut().as_mut() {
            st.syncing = true;
        }
    });
    for (mpos, mid) in mirror_ids {
        let Some(mr) = get_extmark_range(buf, ns, mid) else {
            continue;
        };
        let _ = api::call(
            "nvim_buf_set_text",
            &[
                Object::Int(buf),
                Object::Int(mr.0 as i64),
                Object::Int(mr.1 as i64),
                Object::Int(mr.2 as i64),
                Object::Int(mr.3 as i64),
                Object::Array(line_objs.clone()),
            ],
        );
        let new_er = mr.0 + added_rows;
        let new_ec = if added_rows == 0 {
            mr.1 + last_len
        } else {
            last_len
        };
        let _ = api::call(
            "nvim_buf_del_extmark",
            &[Object::Int(buf), Object::Int(ns), Object::Int(mid)],
        );
        SNIPPET_EDITOR_STATE.with(|cell| {
            if let Some(st) = cell.borrow_mut().as_mut()
                && let Some(mark) = st.tabstops.get_mut(mpos)
            {
                let gravity = if mpos < st.current_tabstop_pos {
                    TabstopGravity::Lock
                } else {
                    TabstopGravity::Shift
                };
                if let Ok(new_id) = set_range_extmark(
                    buf,
                    ns,
                    (mr.0, mr.1, new_er, new_ec),
                    gravity,
                    Some("SnippetTabstop"),
                ) {
                    mark.extmark_id = new_id;
                }
            }
        });
    }
    SNIPPET_EDITOR_STATE.with(|cell| {
        if let Some(st) = cell.borrow_mut().as_mut() {
            st.syncing = false;
        }
    });
}

fn clear_snippet_editor_ui() {
    use crate::runtime_rs::lsp::api;
    use crate::script::Object;

    let prev = SNIPPET_EDITOR_STATE.with(|cell| cell.borrow_mut().take());
    if let Some(st) = prev {
        let _ = api::call(
            "nvim_create_augroup",
            &[
                Object::Str("nvim.snippet".into()),
                Object::Dict(vec![("clear".into(), Object::Bool(true))]),
            ],
        );
        if matches!(
            api::call("nvim_buf_is_valid", &[Object::Int(st.buf)]),
            Ok(Object::Bool(true))
        ) {
            let _ = api::call(
                "nvim_buf_clear_namespace",
                &[
                    Object::Int(st.buf),
                    Object::Int(st.ns),
                    Object::Int(0),
                    Object::Int(-1),
                ],
            );
        }
    }
}

pub(crate) fn clear_snippet_editor_session() {
    clear_snippet_editor_ui();
    SNIPPET_SESSION.with(|cell| cell.borrow_mut().stop());
}

pub(crate) fn activate_snippet_editor_session(
    buf: i64,
    start_row: usize,
    start_col: usize,
    end_row: usize,
    end_col: usize,
) -> Result<(), String> {
    use crate::api::autocmd::{AutocmdOptions, create_autocmd};
    use crate::runtime_rs::lsp::api;
    use crate::script::native::{NativeEvent, NativeResult, register};
    use crate::script::{Object, ScriptFn};

    clear_snippet_editor_ui();
    let (active, spans, active_index) = SNIPPET_SESSION.with(|cell| {
        let s = cell.borrow();
        (
            s.active(None),
            s.spans().map(|sl| sl.to_vec()).unwrap_or_default(),
            s.current_tabstop_index().unwrap_or(0),
        )
    });
    if !active || spans.is_empty() {
        return Ok(());
    }
    let ns = api::int_of(
        "nvim_create_namespace",
        &[Object::Str("nvim.snippet".into())],
    )?;
    let _ = api::call(
        "nvim_buf_clear_namespace",
        &[
            Object::Int(buf),
            Object::Int(ns),
            Object::Int(0),
            Object::Int(-1),
        ],
    );
    let snippet_extmark_id = set_range_extmark(
        buf,
        ns,
        (start_row, start_col, end_row, end_col),
        TabstopGravity::Expand,
        None,
    )?;

    let mut ordered_spans = spans;
    super::snippet::sort_snippet_spans(&mut ordered_spans, &mut |a, b| {
        (a.start_row, a.start_col, a.end_row, a.end_col).cmp(&(
            b.start_row,
            b.start_col,
            b.end_row,
            b.end_col,
        ))
    });
    let current_tabstop_pos = ordered_spans
        .iter()
        .position(|s| s.index == active_index)
        .unwrap_or(0);
    let mut tabstops = Vec::with_capacity(ordered_spans.len());
    for (pos, sp) in ordered_spans.iter().enumerate() {
        let (gravity, hl) = if pos == current_tabstop_pos {
            (TabstopGravity::Expand, "SnippetTabstopActive")
        } else if pos < current_tabstop_pos {
            (TabstopGravity::Lock, "SnippetTabstop")
        } else {
            (TabstopGravity::Shift, "SnippetTabstop")
        };
        let id = set_range_extmark(
            buf,
            ns,
            (sp.start_row, sp.start_col, sp.end_row, sp.end_col),
            gravity,
            Some(hl),
        )?;
        tabstops.push(SnippetTabstopMark {
            index: sp.index,
            extmark_id: id,
        });
    }

    let group = api::call(
        "nvim_create_augroup",
        &[
            Object::Str("nvim.snippet".into()),
            Object::Dict(vec![("clear".into(), Object::Bool(true))]),
        ],
    )?;
    let unload_cb = register(|_| {
        clear_snippet_editor_session();
        NativeResult::Keep
    });
    create_autocmd(
        &["BufLeave", "BufUnload", "BufDelete"],
        AutocmdOptions {
            group: Some(group.clone()),
            buffer: Some(buf as i32),
            ..Default::default()
        },
        ScriptFn::native(unload_cb),
    )?;
    let moved_cb = register(|event| {
        if let NativeEvent::Autocmd(_) = event {
            check_snippet_cursor_bounds();
        }
        NativeResult::Keep
    });
    create_autocmd(
        &["CursorMoved", "CursorMovedI"],
        AutocmdOptions {
            group: Some(group.clone()),
            buffer: Some(buf as i32),
            ..Default::default()
        },
        ScriptFn::native(moved_cb),
    )?;
    let mode_cb = register(|event| {
        if let NativeEvent::Autocmd(aev) = event {
            if aev.r#match == "s:n" || aev.r#match == "i:n" {
                let _ = crate::runtime_rs::uv::schedule(|| {
                    let active = SNIPPET_SESSION.with(|cell| cell.borrow().active(None));
                    if !active {
                        return;
                    }
                    let mode = match crate::runtime_rs::lsp::api::call_function("mode", vec![]) {
                        Ok(crate::script::Object::Str(s)) => s,
                        _ => String::new(),
                    };
                    let keep = mode
                        .as_bytes()
                        .first()
                        .is_some_and(|b| matches!(b, b's' | b'i' | b'R' | b'S' | 0x13));
                    if !keep {
                        clear_snippet_editor_session();
                    }
                });
            } else if aev.r#match.ends_with(":i") {
                check_snippet_cursor_bounds();
            }
        }
        NativeResult::Keep
    });
    create_autocmd(
        &["ModeChanged"],
        AutocmdOptions {
            group: Some(group.clone()),
            buffer: Some(buf as i32),
            ..Default::default()
        },
        ScriptFn::native(mode_cb),
    )?;
    let text_cb = register(|event| {
        if let NativeEvent::Autocmd(_) = event {
            sync_snippet_text_change();
        }
        NativeResult::Keep
    });
    create_autocmd(
        &["TextChanged", "TextChangedI", "TextChangedP"],
        AutocmdOptions {
            group: Some(group),
            buffer: Some(buf as i32),
            ..Default::default()
        },
        ScriptFn::native(text_cb),
    )?;
    SNIPPET_EDITOR_STATE.with(|cell| {
        *cell.borrow_mut() = Some(SnippetEditorState {
            buf,
            ns,
            snippet_extmark_id,
            tabstops,
            current_tabstop_pos,
            syncing: false,
        });
    });
    Ok(())
}

pub(crate) fn expand_snippet_session(
    input: &str,
    row: usize,
    col: usize,
) -> Result<(String, snippet::SnippetSpan), String> {
    let env = snippet::SnippetEnv::new();
    SNIPPET_SESSION
        .with(|cell| cell.borrow_mut().expand(input, row, col, &env))
        .map_err(|e| e.to_string())
}

fn snippet_expand(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let input = expect_string(args.first(), "snippet-expand")?;
        let row = match args.get(1) {
            Some(SteelVal::IntV(n)) => (*n).max(0) as usize,
            Some(SteelVal::Void) | None => 0,
            _ => return Err(type_err("snippet-expand row must be an integer")),
        };
        let col = match args.get(2) {
            Some(SteelVal::IntV(n)) => (*n).max(0) as usize,
            Some(SteelVal::Void) | None => 0,
            _ => return Err(type_err("snippet-expand col must be an integer")),
        };
        let env = snippet::SnippetEnv::new();
        let (text, span) = SNIPPET_SESSION
            .with(|cell| cell.borrow_mut().expand(&input, row, col, &env))
            .map_err(|e| generic_err(e.to_string()))?;
        Ok(span_to_hash(&span, Some(text)))
    })
}

pub(crate) fn snippet_is_active(direction: Option<i32>) -> bool {
    SNIPPET_SESSION.with(|cell| cell.borrow().active(direction))
}

fn snippet_active(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let direction = match args.first() {
            Some(SteelVal::IntV(n)) => Some(*n as i32),
            Some(SteelVal::HashMapV(map)) => {
                let mut dir = None;
                for (k, v) in map.iter() {
                    if hash_key_str(k) == Some("direction")
                        && !matches!(v, SteelVal::Void | SteelVal::BoolV(false))
                    {
                        match v {
                            SteelVal::IntV(n) => dir = Some(*n as i32),
                            _ => {
                                return Err(type_err(
                                    "snippet-active? filter.direction must be an integer",
                                ));
                            }
                        }
                    }
                }
                dir
            }
            Some(SteelVal::Void) | Some(SteelVal::BoolV(false)) | None => None,
            _ => {
                return Err(type_err(
                    "snippet-active? direction must be an integer or filter hash",
                ));
            }
        };
        let active = SNIPPET_SESSION.with(|cell| cell.borrow().active(direction));
        Ok(SteelVal::BoolV(active))
    })
}

/// Jumps to the next/previous snippet tabstop directly from Rust (used by `<Tab>`/`<S-Tab>`).
pub(crate) fn snippet_jump_in_editor(direction: i32) {
    let _ = snippet_jump(&[SteelVal::IntV(direction as isize)]);
}

fn snippet_jump(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let direction = match args.first() {
            Some(SteelVal::IntV(n)) => *n,
            _ => return Err(type_err("snippet-jump direction must be an integer")),
        };
        let res = SNIPPET_SESSION.with(|cell| cell.borrow_mut().jump(direction as i32));
        Ok(match res {
            Some(mut span) => {
                let live_range = SNIPPET_EDITOR_STATE.with(|cell| {
                    let mut guard = cell.borrow_mut();
                    let st = guard.as_mut()?;
                    let pos = st.tabstops.iter().position(|m| m.index == span.index)?;
                    st.current_tabstop_pos = pos;
                    update_tabstop_gravities(st);
                    let id = st.tabstops[pos].extmark_id;
                    get_extmark_range(st.buf, st.ns, id)
                });
                if let Some((sr, sc, er, ec)) = live_range {
                    span.start_row = sr;
                    span.start_col = sc;
                    span.end_row = er;
                    span.end_col = ec;
                    select_snippet_span(&span).map_err(generic_err)?;
                    let still_active = SNIPPET_SESSION.with(|cell| cell.borrow().active(None));
                    if !still_active || span.index == 0 {
                        clear_snippet_editor_session();
                    }
                }
                span_to_hash(&span, None)
            }
            None => SteelVal::BoolV(false),
        })
    })
}

fn snippet_stop(_args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        clear_snippet_editor_session();
        Ok(SteelVal::BoolV(true))
    })
}

fn parse_open_opts(val: Option<&SteelVal>) -> Result<ui_open::OpenOpts, SteelErr> {
    let Some(val) = val else {
        return Ok(ui_open::OpenOpts::default());
    };
    if matches!(val, SteelVal::Void | SteelVal::BoolV(false)) {
        return Ok(ui_open::OpenOpts::default());
    }
    let SteelVal::HashMapV(map) = val else {
        return Err(type_err("ui-open opts must be a hash map"));
    };
    let mut opts = ui_open::OpenOpts::default();
    for (k, v) in map.iter() {
        if hash_key_str(k) == Some("cmd") && !matches!(v, SteelVal::Void | SteelVal::BoolV(false)) {
            opts.cmd = Some(expect_string_seq(Some(v), "ui-open opts.cmd")?);
        }
    }
    Ok(opts)
}

fn ui_open_cmd(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let path = expect_string(args.first(), "ui-open-cmd")?;
        let opts = parse_open_opts(args.get(1))?;
        let cmd = ui_open::open_command_for_host(&path, &opts).map_err(generic_err)?;
        Ok(make_string_vec(cmd.argv))
    })
}

fn ui_open_exec(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let path = expect_string(args.first(), "ui-open")?;
        let opts = parse_open_opts(args.get(1))?;
        let cmd = ui_open::open_command_for_host(&path, &opts).map_err(generic_err)?;
        let Some((program, rest)) = cmd.argv.split_first() else {
            return Err(generic_err("ui-open: resolved command is empty"));
        };
        let mut proc = Command::new(program);
        proc.args(rest).stdin(Stdio::null());
        if cmd.suppress_stdio || cmd.detach {
            proc.stdout(Stdio::null()).stderr(Stdio::null());
        }
        proc.spawn()
            .map_err(|e| generic_err(format!("ui-open failed to spawn `{program}`: {e}")))?;
        Ok(SteelVal::BoolV(true))
    })
}

fn ui_get_urls(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let line = expect_string(args.first(), "ui-get-urls")?;
        let urls = ui_open::extract_urls_from_line(&line)
            .into_iter()
            .map(|m| m.url);
        Ok(make_string_vec(urls))
    })
}

fn osc52_copy_sequence(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let reg = expect_string(args.first(), "osc52-copy-sequence")?;
        let lines = expect_string_seq(args.get(1), "osc52-copy-sequence")?;
        let target = osc52::ClipboardTarget::from_register(&reg);
        let text = lines.join("\n");
        Ok(SteelVal::StringV(
            osc52::build_copy_sequence(target, &text).into(),
        ))
    })
}

fn osc52_parse_paste(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let response = expect_string(args.first(), "osc52-parse-paste")?;
        match osc52::parse_paste_response(&response) {
            Some(text) => Ok(make_string_vec(text.split('\n').map(str::to_string))),
            None => Ok(SteelVal::BoolV(false)),
        }
    })
}

fn osc52_send(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let sequence = expect_string(args.first(), "osc52-send")?;
        let nul = format!("{sequence}\0");
        let content = crate::decoration::ApiString {
            data: nul.as_ptr().cast_mut(),
            size: sequence.len(),
        };
        let mut err = crate::decoration::ApiError {
            kind: -1,
            message: core::ptr::null_mut(),
        };
        // SAFETY: `content` points to a NUL-terminated buffer live across `nvim_ui_send`;
        // `err` is locally owned.
        unsafe {
            crate::api::ui::nvim_ui_send(u64::MAX - 1, content, &raw mut err);
        }
        if err.kind != -1 {
            let msg = if err.message.is_null() {
                "osc52-send: nvim_ui_send failed".to_owned()
            } else {
                // SAFETY: `err.message` is a NUL-terminated C string from `nvim_ui_send`.
                unsafe { core::ffi::CStr::from_ptr(err.message.cast()) }
                    .to_string_lossy()
                    .into_owned()
            };
            return Err(generic_err(msg));
        }
        Ok(SteelVal::Void)
    })
}

fn osc52_da1_supports(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let seq = expect_string(args.first(), "osc52-da1-supports?")?;
        match osc52::da1_supports_osc52(&seq) {
            Some(v) => Ok(SteelVal::BoolV(v)),
            None => Ok(SteelVal::Void),
        }
    })
}

fn osc52_xtgettcap_ms_supports(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let seq = expect_string(args.first(), "osc52-xtgettcap-ms-supports?")?;
        match osc52::xtgettcap_ms_supports_osc52(&seq) {
            Some(v) => Ok(SteelVal::BoolV(v)),
            None => Ok(SteelVal::Void),
        }
    })
}

fn editorconfig_resolve(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let path = expect_string(args.first(), "editorconfig-resolve")?;
        let (props, root) = editorconfig::resolve_for_path_with_root(std::path::Path::new(&path));
        let mut map = HashMap::new();
        for (k, v) in props {
            map.insert(SteelVal::StringV(k.into()), SteelVal::StringV(v.into()));
        }
        if let Some(root) = root {
            map.insert(SteelVal::StringV("root".into()), SteelVal::BoolV(root));
        }
        Ok(SteelVal::HashMapV(SteelHashMap::from(Gc::new(map))))
    })
}

fn comment_toggle_lines(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let cs = expect_string(args.first(), "comment-toggle-lines")?;
        let lines = expect_string_seq(args.get(1), "comment-toggle-lines")?;
        let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
        let toggled = comment::toggle_lines_with_commentstring(&refs, &cs)
            .map_err(|e| generic_err(e.to_string()))?;
        Ok(make_string_vec(toggled))
    })
}

fn version_parse(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let s = expect_string(args.first(), "version-parse")?;
        Ok(version_hash(version::parse(&s)))
    })
}

fn version_parse_strict(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let s = expect_string(args.first(), "version-parse-strict")?;
        Ok(version_hash(version::parse_with_opts(
            &s,
            version::ParseOpts { strict: true },
        )))
    })
}

fn version_hash(parsed: Option<version::Version>) -> SteelVal {
    match parsed {
        Some(v) => {
            let mut entries = vec![
                ("major", SteelVal::IntV(v.major as isize)),
                ("minor", SteelVal::IntV(v.minor as isize)),
                ("patch", SteelVal::IntV(v.patch as isize)),
            ];
            if let Some(pre) = v.prerelease {
                entries.push(("prerelease", SteelVal::StringV(pre.into())));
            }
            if let Some(build) = v.build {
                entries.push(("build", SteelVal::StringV(build.into())));
            }
            make_hash(entries)
        }
        None => SteelVal::BoolV(false),
    }
}

fn parse_version_pair(a: &str, b: &str) -> Result<(version::Version, version::Version), SteelErr> {
    let va = version::parse(a).ok_or_else(|| generic_err(format!("invalid version: {a:?}")))?;
    let vb = version::parse(b).ok_or_else(|| generic_err(format!("invalid version: {b:?}")))?;
    Ok((va, vb))
}

fn version_lt(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let a = expect_string(args.first(), "version-lt")?;
        let b = expect_string(args.get(1), "version-lt")?;
        let (va, vb) = parse_version_pair(&a, &b)?;
        Ok(SteelVal::BoolV(version::lt(&va, &vb)))
    })
}

fn version_eq(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let a = expect_string(args.first(), "version-eq")?;
        let b = expect_string(args.get(1), "version-eq")?;
        let (va, vb) = parse_version_pair(&a, &b)?;
        Ok(SteelVal::BoolV(version::eq(&va, &vb)))
    })
}

fn version_gt(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let a = expect_string(args.first(), "version-gt")?;
        let b = expect_string(args.get(1), "version-gt")?;
        let (va, vb) = parse_version_pair(&a, &b)?;
        Ok(SteelVal::BoolV(version::gt(&va, &vb)))
    })
}

fn man_open_page(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let count = match args.first() {
            Some(SteelVal::IntV(n)) => *n as i64,
            _ => -1,
        };
        let mods = match args.get(1) {
            Some(SteelVal::StringV(s)) => s.as_str().to_string(),
            _ => String::new(),
        };
        let fargs = match args.get(2) {
            Some(SteelVal::ListV(list)) => list
                .iter()
                .filter_map(|v| match v {
                    SteelVal::StringV(s) => Some(s.as_str().to_string()),
                    _ => None,
                })
                .collect::<Vec<_>>(),
            Some(SteelVal::VectorV(vec)) => vec
                .iter()
                .filter_map(|v| match v {
                    SteelVal::StringV(s) => Some(s.as_str().to_string()),
                    _ => None,
                })
                .collect::<Vec<_>>(),
            _ => Vec::new(),
        };
        match crate::runtime_rs::man::open_page(count, &mods, &fargs) {
            Ok(()) => Ok(SteelVal::StringV("".into())),
            Err(e) => Ok(SteelVal::StringV(e.into())),
        }
    })
}

fn man_read_page(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let ref_str = expect_string(args.first(), "man-read-page")?;
        match crate::runtime_rs::man::read_page(&ref_str) {
            Ok(()) => Ok(SteelVal::StringV("".into())),
            Err(e) => Ok(SteelVal::StringV(e.into())),
        }
    })
}

fn man_refresh_page(_args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| match crate::runtime_rs::man::refresh_page() {
        Ok(()) => Ok(SteelVal::StringV("".into())),
        Err(e) => Ok(SteelVal::StringV(e.into())),
    })
}

fn man_init_pager(_args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| match crate::runtime_rs::man::init_pager() {
        Ok(()) => Ok(SteelVal::StringV("".into())),
        Err(e) => Ok(SteelVal::StringV(e.into())),
    })
}

fn man_show_toc(_args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let _ = crate::runtime_rs::man::show_toc();
        Ok(SteelVal::Void)
    })
}

fn man_register_autocmds(_args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    guard(|| {
        let _ = crate::runtime_rs::man::register_autocmds();
        Ok(SteelVal::Void)
    })
}

/// Builds the `rvim/stdlib-native` Steel `BuiltInModule`.
pub(crate) fn module() -> BuiltInModule {
    type NativeFn = fn(&[SteelVal]) -> Result<SteelVal, SteelErr>;
    const FUNCS: &[(&str, NativeFn, Arity)] = &[
        ("snippet-expand", snippet_expand, Arity::Range(1, 3)),
        ("snippet-active?", snippet_active, Arity::Range(0, 1)),
        ("snippet-jump", snippet_jump, Arity::Exact(1)),
        ("snippet-stop", snippet_stop, Arity::Exact(0)),
        ("ui-open-cmd", ui_open_cmd, Arity::Range(1, 2)),
        ("ui-open", ui_open_exec, Arity::Range(1, 2)),
        ("ui-get-urls", ui_get_urls, Arity::Exact(1)),
        ("osc52-copy-sequence", osc52_copy_sequence, Arity::Exact(2)),
        ("osc52-parse-paste", osc52_parse_paste, Arity::Exact(1)),
        ("osc52-send", osc52_send, Arity::Exact(1)),
        ("osc52-da1-supports?", osc52_da1_supports, Arity::Exact(1)),
        (
            "osc52-xtgettcap-ms-supports?",
            osc52_xtgettcap_ms_supports,
            Arity::Exact(1),
        ),
        (
            "editorconfig-resolve",
            editorconfig_resolve,
            Arity::Exact(1),
        ),
        ("man-open-page", man_open_page, Arity::Range(0, 3)),
        ("man-read-page", man_read_page, Arity::Exact(1)),
        ("man-refresh-page", man_refresh_page, Arity::Exact(0)),
        ("man-init-pager", man_init_pager, Arity::Exact(0)),
        ("man-show-toc", man_show_toc, Arity::Exact(0)),
        (
            "man-register-autocmds",
            man_register_autocmds,
            Arity::Exact(0),
        ),
        (
            "comment-toggle-lines",
            comment_toggle_lines,
            Arity::Exact(2),
        ),
        ("version-parse", version_parse, Arity::Exact(1)),
        (
            "version-parse-strict",
            version_parse_strict,
            Arity::Exact(1),
        ),
        ("version-lt", version_lt, Arity::Exact(2)),
        ("version-eq", version_eq, Arity::Exact(2)),
        ("version-gt", version_gt, Arity::Exact(2)),
    ];
    let mut m = BuiltInModule::new("rvim/stdlib-native");
    for &(name, func, arity) in FUNCS {
        m.register_native_fn(name, func, arity);
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use steel::steel_vm::engine::Engine;

    fn vm() -> Engine {
        let mut engine = Engine::new();
        engine.register_module(module());
        engine
    }

    #[test]
    fn snippet_lifecycle_in_steel() {
        let mut engine = vm();
        let res = engine
            .run(
                r#"
                (require-builtin rvim/stdlib-native)
                (snippet-stop)
                (define before (snippet-active?))
                (define expanded (snippet-expand "fn ${1:name}(${2:arg}) { $0 }" 1 0))
                (define active-after (snippet-active?))
                (define can-fwd (snippet-active? 1))
                (define jump1 (snippet-jump 1))
                (define jump0 (snippet-jump 1))
                (define active-end (snippet-active?))
                (list
                  before
                  (hash-get expanded "text")
                  (hash-get expanded "start")
                  (hash-get expanded "end")
                  active-after
                  can-fwd
                  (hash-get jump1 "index")
                  (hash-get jump0 "index")
                  active-end)
                "#,
            )
            .expect("snippet lifecycle failed");
        assert_eq!(
            format!("{:?}", res.last().unwrap()),
            r#"'(#false "fn name(arg) {  }" 3 7 #true #true 2 0 #false)"#
        );
    }

    #[test]
    fn ui_open_cmd_and_get_urls_in_steel() {
        let mut engine = vm();
        let res = engine
            .run(
                r#"
                (require-builtin rvim/stdlib-native)
                (define cmd (ui-open-cmd "https://neovim.io/" (hash "cmd" (vector "echo" "--open"))))
                (define urls (ui-get-urls "See (https://neovim.io/doc/) and mailto:dev@neovim.io."))
                (list cmd urls)
                "#,
            )
            .expect("ui-open/get-urls failed");
        assert_eq!(
            format!("{:?}", res.last().unwrap()),
            r#"'(#("echo" "--open" "https://neovim.io/") #("https://neovim.io/doc/" "mailto:dev@neovim.io"))"#
        );
    }

    #[test]
    fn osc52_copy_and_paste_in_steel() {
        let mut engine = vm();
        let res = engine
            .run(
                r#"
                (require-builtin rvim/stdlib-native)
                (define seq (osc52-copy-sequence "+" (vector "hello" "world")))
                (define parsed (osc52-parse-paste seq))
                (define bad (osc52-parse-paste "not-osc52"))
                (list seq parsed bad)
                "#,
            )
            .expect("osc52 roundtrip failed");
        assert_eq!(
            format!("{:?}", res.last().unwrap()),
            r#"'("\u{1b}]52;c;aGVsbG8Kd29ybGQ=\u{1b}\\" #("hello" "world") #false)"#
        );
    }

    #[test]
    fn comment_toggle_lines_in_steel() {
        let mut engine = vm();
        let res = engine
            .run(
                r#"
                (require-builtin rvim/stdlib-native)
                (define commented (comment-toggle-lines "// %s" (list "  let a = 1;" "  let b = 2;")))
                (define uncommented (comment-toggle-lines "// %s" commented))
                (list commented uncommented)
                "#,
            )
            .expect("comment-toggle-lines failed");
        assert_eq!(
            format!("{:?}", res.last().unwrap()),
            r#"'(#("  // let a = 1;" "  // let b = 2;") #("  let a = 1;" "  let b = 2;"))"#
        );
    }

    #[test]
    fn version_parse_and_comparisons_in_steel() {
        let mut engine = vm();
        let res = engine
            .run(
                r#"
                (require-builtin rvim/stdlib-native)
                (define v (version-parse "v1.2.3-rc1+build.9"))
                (list
                  (hash-get v "major")
                  (hash-get v "minor")
                  (hash-get v "patch")
                  (version-parse "no-digits")
                  (version-parse-strict "1.0")
                  (hash-get (version-parse-strict "1.2.3") "patch")
                  (version-lt "1.0.0-alpha" "1.0.0")
                  (version-eq "1.0.0+a" "1.0.0+b")
                  (version-gt "2.0.0" "1.9.9"))
                "#,
            )
            .expect("version functions failed");
        assert_eq!(
            format!("{:?}", res.last().unwrap()),
            r#"'(1 2 3 #false #false 3 #true #true #true)"#
        );
    }

    #[test]
    fn native_string_fns_accept_symbol_args() {
        let mut engine = vm();
        let res = engine
            .run(
                r#"
                (require-builtin rvim/stdlib-native)
                (list
                  (hash-get (version-parse 'v1.2.3) "minor")
                  (version-lt 'v1.0.0 'v2.0.0)
                  (ui-get-urls 'https://example.com))
                "#,
            )
            .expect("symbol args failed");
        assert_eq!(
            format!("{:?}", res.last().unwrap()),
            r#"'(2 #true #("https://example.com"))"#
        );
    }
}
