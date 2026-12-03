//! General-purpose leader-key guide primitives shared by Lua (`vim.rvim.whichkey`)
//! and Steel (`rvim/whichkey`).
//!
//! Lower layer:
//! - [`collect_mappings`]: collects global + buffer-local Normal-mode mappings under a leader prefix
//! - [`compute_choices`]: groups and sorts next-key choices for a prefix
//! - [`layout_grid`]: formats choices into a 1..3 column grid with display-width truncation
//! - [`render_popup`] / [`close_win`]: opens/updates/closes a floating guide popup

use std::collections::HashMap;

use crate::api::native_call as api;
use crate::script::Object;

#[derive(Clone, Debug)]
pub struct MapEntry {
    pub lhs: String,
    pub desc: Option<String>,
}

pub fn replace_termcodes(raw: &str) -> String {
    match api::call(
        "nvim_replace_termcodes",
        &[
            Object::Str(raw.to_owned()),
            Object::Bool(true),
            Object::Bool(true),
            Object::Bool(true),
        ],
    ) {
        Ok(Object::Str(s)) => s,
        _ => raw.to_owned(),
    }
}

pub fn keytrans(raw: &str) -> String {
    if raw.is_empty() {
        return String::new();
    }
    match api::call(
        "nvim_call_function",
        &[
            Object::Str("keytrans".to_owned()),
            Object::Array(vec![Object::Str(raw.to_owned())]),
        ],
    ) {
        Ok(Object::Str(s)) => s,
        _ => raw.to_owned(),
    }
}

pub fn display_width(text: &str) -> usize {
    if text.is_ascii() {
        return text.len();
    }
    match api::call(
        "nvim_call_function",
        &[
            Object::Str("strdisplaywidth".to_owned()),
            Object::Array(vec![Object::Str(text.to_owned())]),
        ],
    ) {
        Ok(Object::Int(w)) => w.max(0) as usize,
        _ => text.chars().count(),
    }
}

pub fn truncate_cells(text: &str, limit: usize) -> String {
    if display_width(text) <= limit {
        return text.to_owned();
    }
    if limit <= 1 {
        return "…".to_owned();
    }
    let target = limit - 1;
    if text.is_ascii() {
        let mut out = String::with_capacity(target + 3);
        out.push_str(&text[..target.min(text.len())]);
        out.push('…');
        return out;
    }
    let mut chars: Vec<char> = text.chars().collect();
    while !chars.is_empty() {
        let candidate: String = chars.iter().collect();
        if display_width(&candidate) <= target {
            return format!("{candidate}…");
        }
        chars.pop();
    }
    "…".to_owned()
}

pub fn collect_mappings(buf: i64, leader: &str) -> HashMap<String, MapEntry> {
    let mut acc = HashMap::new();
    let global = api::call("nvim_get_keymap", &[Object::Str("n".to_owned())]);
    let local = api::call(
        "nvim_buf_get_keymap",
        &[Object::Int(buf), Object::Str("n".to_owned())],
    );
    for res in [global, local] {
        let Ok(Object::Array(list)) = res else {
            continue;
        };
        for item in list {
            let Object::Dict(entries) = item else {
                continue;
            };
            let mut lhsraw: Option<String> = None;
            let mut lhs: Option<String> = None;
            let mut desc: Option<String> = None;
            for (k, v) in entries {
                match (k.as_str(), v) {
                    ("lhsraw", Object::Str(s)) => lhsraw = Some(s),
                    ("lhs", Object::Str(s)) => lhs = Some(s),
                    ("desc", Object::Str(s)) => desc = Some(s),
                    _ => {}
                }
            }
            if let Some(raw) = lhsraw
                && raw.len() > leader.len()
                && raw.starts_with(leader)
            {
                let lhs_val = lhs.unwrap_or_else(|| raw.clone());
                acc.insert(raw, MapEntry { lhs: lhs_val, desc });
            }
        }
    }
    acc
}

fn first_key_token(rest: &str) -> &str {
    if rest.starts_with('<')
        && let Some(end) = rest.find('>')
        && end > 1
    {
        return &rest[..=end];
    }
    rest.chars()
        .next()
        .map(|c| &rest[..c.len_utf8()])
        .unwrap_or("")
}

pub fn compute_choices(
    items: &HashMap<String, MapEntry>,
    leader: &str,
    prefix: &str,
    groups: &HashMap<String, String>,
) -> Vec<String> {
    let mut next_keys: HashMap<String, String> = HashMap::new();
    let plen = prefix.len();
    let llen = leader.len();
    for (lhsraw, item) in items {
        if lhsraw.len() <= plen || !lhsraw.starts_with(prefix) {
            continue;
        }
        let rest = keytrans(&lhsraw[plen..]);
        let key = first_key_token(&rest).to_owned();
        if key.is_empty() {
            continue;
        }
        if rest == key {
            let label = item.desc.clone().unwrap_or_else(|| item.lhs.clone());
            next_keys.insert(key, label);
        } else {
            let gkey = format!("{}{}", &prefix[llen..plen], key);
            next_keys.entry(key).or_insert_with(|| {
                let label = groups.get(&gkey).cloned().unwrap_or_else(|| gkey.clone());
                format!("+ {label}")
            });
        }
    }
    let mut keys: Vec<String> = next_keys.keys().cloned().collect();
    keys.sort();
    keys.into_iter()
        .filter_map(|k| next_keys.remove(&k).map(|v| format!("{k}  {v}")))
        .collect()
}

pub fn layout_grid(entries: &[String], width: usize, max_height: usize) -> Vec<String> {
    let width = width.max(1);
    let columns = (width / 32).clamp(1, 3);
    let cell = (width / columns).max(1);
    let rows = entries.len().div_ceil(columns).max(1);
    let height = rows.min(max_height.max(1));

    let mut lines = Vec::with_capacity(height);
    for r in 0..height {
        let mut row_buf = String::with_capacity(width);
        for c in 0..columns {
            let idx = c * rows + r;
            let raw = entries.get(idx).map(String::as_str).unwrap_or("");
            let txt = truncate_cells(raw, cell.saturating_sub(2).max(1));
            let w = display_width(&txt);
            row_buf.push_str(&txt);
            for _ in 0..cell.saturating_sub(w) {
                row_buf.push(' ');
            }
        }
        lines.push(row_buf);
    }
    lines
}

pub fn close_win(win: Option<i64>) {
    if let Some(w) = win
        && matches!(
            api::call("nvim_win_is_valid", &[Object::Int(w)]),
            Ok(Object::Bool(true))
        )
    {
        let _ = api::call("nvim_win_close", &[Object::Int(w), Object::Bool(true)]);
    }
}

fn opt_int(name: &str, default: i64) -> i64 {
    match api::call(
        "nvim_get_option_value",
        &[Object::Str(name.to_owned()), Object::Dict(Vec::new())],
    ) {
        Ok(Object::Int(n)) => n,
        _ => default,
    }
}

pub fn render_popup(
    popup: &mut Option<i64>,
    entries: &[String],
    leader: &str,
    prefix: &str,
    border: &str,
    zindex: i64,
) {
    let cols_opt = opt_int("columns", 80).max(1) as usize;
    let lines_opt = opt_int("lines", 24).max(1) as usize;
    let cmdheight = opt_int("cmdheight", 1).max(0) as usize;
    let width = cols_opt.saturating_sub(4).clamp(1, 120);
    let grid = layout_grid(entries, width, lines_opt.saturating_sub(6).max(1));
    let height = grid.len().max(1);
    let lines: Vec<Object> = grid.into_iter().map(Object::Str).collect();

    let suffix = if prefix.len() > leader.len() {
        keytrans(&prefix[leader.len()..])
    } else {
        String::new()
    };
    let title = format!(" <leader>{suffix} · Esc: cancel ");
    let cfg = Object::Dict(vec![
        ("relative".to_owned(), Object::Str("editor".to_owned())),
        (
            "row".to_owned(),
            Object::Int(lines_opt.saturating_sub(height + cmdheight + 3) as i64),
        ),
        (
            "col".to_owned(),
            Object::Int((cols_opt.saturating_sub(width) / 2) as i64),
        ),
        ("width".to_owned(), Object::Int(width as i64)),
        ("height".to_owned(), Object::Int(height as i64)),
        ("style".to_owned(), Object::Str("minimal".to_owned())),
        ("border".to_owned(), Object::Str(border.to_owned())),
        ("focusable".to_owned(), Object::Bool(false)),
        ("zindex".to_owned(), Object::Int(zindex)),
        ("title".to_owned(), Object::Str(title)),
    ]);

    let valid = popup.is_some_and(|w| {
        matches!(
            api::call("nvim_win_is_valid", &[Object::Int(w)]),
            Ok(Object::Bool(true))
        )
    });
    if !valid {
        if let Ok(Object::Int(b)) = api::call(
            "nvim_create_buf",
            &[Object::Bool(false), Object::Bool(true)],
        ) {
            let scope = Object::Dict(vec![("buf".to_owned(), Object::Int(b))]);
            let _ = api::call(
                "nvim_set_option_value",
                &[
                    Object::Str("bufhidden".to_owned()),
                    Object::Str("wipe".to_owned()),
                    scope,
                ],
            );
            if let Ok(Object::Int(w)) =
                api::call("nvim_open_win", &[Object::Int(b), Object::Bool(false), cfg])
            {
                *popup = Some(w);
            }
        }
    } else if let Some(w) = *popup {
        let _ = api::call("nvim_win_set_config", &[Object::Int(w), cfg]);
    }

    if let Some(w) = *popup
        && let Ok(Object::Int(b)) = api::call("nvim_win_get_buf", &[Object::Int(w)])
    {
        let scope = || Object::Dict(vec![("buf".to_owned(), Object::Int(b))]);
        let _ = api::call(
            "nvim_set_option_value",
            &[
                Object::Str("modifiable".to_owned()),
                Object::Bool(true),
                scope(),
            ],
        );
        let _ = api::call(
            "nvim_buf_set_lines",
            &[
                Object::Int(b),
                Object::Int(0),
                Object::Int(-1),
                Object::Bool(false),
                Object::Array(lines),
            ],
        );
        let _ = api::call(
            "nvim_set_option_value",
            &[
                Object::Str("modifiable".to_owned()),
                Object::Bool(false),
                scope(),
            ],
        );
        let _ = api::call("nvim_command", &[Object::Str("redraw".to_owned())]);
    }
}
