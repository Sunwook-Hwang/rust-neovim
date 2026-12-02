//! Editor-integrated snippet session state and tabstop extmark tracking.
//!
//! Pure Rust (no Steel VM dependency) so both `runtime_rs::lsp::completion_editor`
//! and `runtime_rs::plugins::steel` share one thread-local snippet session.

use std::cell::RefCell;

use super::snippet;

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

fn select_snippet_span(span: &snippet::SnippetSpan) -> Result<(), String> {
    use crate::api::native_call as api;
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
    let (r, c, er, ec) = crate::api::extmark::range_by_id(buf as i32, ns, id)?;
    let u = |v: i32| v.max(0) as usize;
    Some((u(r), u(c), u(er), u(ec)))
}

fn set_range_extmark(
    buf: i64,
    ns: i64,
    range: (usize, usize, usize, usize),
    gravity: TabstopGravity,
    hl_group: Option<&str>,
) -> Result<i64, String> {
    use crate::api::native_call as api;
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
    use crate::api::native_call as api;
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
    use crate::api::native_call as api;

    let mode = api::current_mode();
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
    use crate::api::native_call as api;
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

    let line_count = api::buf::line_count(buf).unwrap_or(0).max(0) as usize;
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
    let line_refs: Vec<&str> = text_lines.iter().map(String::as_str).collect();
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
        let _ = api::buf::set_text(
            buf,
            (mr.0 as i64, mr.1 as i64),
            (mr.2 as i64, mr.3 as i64),
            &line_refs,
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
    use crate::api::native_call as api;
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

pub fn clear_snippet_editor_session() {
    clear_snippet_editor_ui();
    SNIPPET_SESSION.with(|cell| cell.borrow_mut().stop());
}

fn activate_snippet_editor_session(
    buf: i64,
    start_row: usize,
    start_col: usize,
    end_row: usize,
    end_col: usize,
) -> Result<(), String> {
    use crate::api::autocmd::{AutocmdOptions, create_autocmd};
    use crate::api::native_call as api;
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
                    let mode = match crate::api::native_call::call_function("mode", vec![]) {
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

/// Inserts a snippet at a zero-based buffer row and byte column and selects its first tabstop.
pub fn insert_snippet_session(
    buf: i64,
    row: usize,
    col: usize,
    input: &str,
) -> Result<(String, snippet::SnippetSpan), String> {
    use crate::api::native_call as api;
    use crate::script::Object;

    let mut session = snippet::SnippetSession::new();
    let (text, span) = session
        .expand(input, row, col, &snippet::SnippetEnv::new())
        .map_err(|e| e.to_string())?;
    let lines: Vec<_> = text
        .split('\n')
        .map(|line| Object::Str(line.into()))
        .collect();
    let end_row = row + lines.len() - 1;
    let last_line_len = text.rsplit('\n').next().map_or(0, str::len);
    let end_col = if end_row == row {
        col + last_line_len
    } else {
        last_line_len
    };
    api::call(
        "nvim_buf_set_text",
        &[
            Object::Int(buf),
            Object::Int(row as i64),
            Object::Int(col as i64),
            Object::Int(row as i64),
            Object::Int(col as i64),
            Object::Array(lines),
        ],
    )?;

    SNIPPET_SESSION.with(|cell| cell.replace(session));
    if let Err(err) = activate_snippet_editor_session(buf, row, col, end_row, end_col)
        .and_then(|()| select_snippet_span(&span))
    {
        clear_snippet_editor_session();
        return Err(err);
    }
    Ok((text, span))
}

pub fn snippet_is_active(direction: Option<i32>) -> bool {
    SNIPPET_SESSION.with(|cell| cell.borrow().active(direction))
}

/// Jumps to the next/previous snippet tabstop and synchronizes editor extmarks.
pub fn jump_snippet_session(direction: i32) -> Result<Option<snippet::SnippetSpan>, String> {
    let res = SNIPPET_SESSION.with(|cell| cell.borrow_mut().jump(direction));
    match res {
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
                select_snippet_span(&span)?;
                let still_active = SNIPPET_SESSION.with(|cell| cell.borrow().active(None));
                if !still_active || span.index == 0 {
                    clear_snippet_editor_session();
                }
            }
            Ok(Some(span))
        }
        None => Ok(None),
    }
}

/// Jumps to the next/previous snippet tabstop directly from Rust (used by `<Tab>`/`<S-Tab>`).
pub fn snippet_jump_in_editor(direction: i32) {
    let _ = jump_snippet_session(direction);
}
