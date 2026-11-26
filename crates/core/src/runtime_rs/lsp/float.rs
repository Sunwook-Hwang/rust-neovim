//! `vim.lsp.util.open_floating_preview` and the helpers it uses: popup
//! size and placement, markdown normalisation, close autocmds.

use super::api::{self, int};
use super::convert::field;
use crate::api::autocmd::{AutocmdOptions, create_autocmd};
use crate::script::native::{self, NativeEvent, NativeResult};
use crate::script::{Object, ScriptFn};

/// `vim.lsp.util.open_floating_preview.Opts`, as the script passed it.
#[derive(Clone, Debug, Default)]
pub(crate) struct PreviewOpts {
    pub(crate) height: Option<i64>,
    pub(crate) width: Option<i64>,
    pub(crate) wrap: Option<bool>,
    pub(crate) wrap_at: Option<i64>,
    pub(crate) max_width: Option<i64>,
    pub(crate) max_height: Option<i64>,
    pub(crate) focus_id: Option<String>,
    pub(crate) close_events: Option<Vec<String>>,
    pub(crate) focusable: Option<bool>,
    pub(crate) focus: Option<bool>,
    pub(crate) offset_x: Option<i64>,
    pub(crate) offset_y: Option<i64>,
    /// String or list form, passed to `nvim_open_win` untouched.
    pub(crate) border: Option<Object>,
    pub(crate) zindex: Option<i64>,
    /// String or `[text, hl]` chunks.
    pub(crate) title: Option<Object>,
    pub(crate) title_pos: Option<String>,
    pub(crate) relative: Option<String>,
    pub(crate) anchor_bias: Option<String>,
    pub(crate) update_win: Option<i64>,
}

impl PreviewOpts {
    pub(crate) fn from_object(opts: &Object) -> Result<PreviewOpts, String> {
        let int_of = |key: &str| -> Result<Option<i64>, String> {
            match field(opts, key) {
                None => Ok(None),
                Some(Object::Int(n)) => Ok(Some(*n)),
                Some(Object::Float(f)) => Ok(Some(*f as i64)),
                Some(_) => Err(format!("opts.{key}: expected number")),
            }
        };
        let str_of = |key: &str| match field(opts, key) {
            Some(Object::Str(s)) => Some(s.clone()),
            _ => None,
        };
        let bool_of = |key: &str| field(opts, key).map(Object::is_truthy);
        Ok(PreviewOpts {
            height: int_of("height")?,
            width: int_of("width")?,
            wrap: bool_of("wrap"),
            wrap_at: int_of("wrap_at")?,
            max_width: int_of("max_width")?,
            max_height: int_of("max_height")?,
            focus_id: str_of("focus_id"),
            close_events: match field(opts, "close_events") {
                Some(Object::Array(items)) => Some(
                    items
                        .iter()
                        .filter_map(|e| match e {
                            Object::Str(s) => Some(s.clone()),
                            _ => None,
                        })
                        .collect(),
                ),
                _ => None,
            },
            focusable: bool_of("focusable"),
            focus: bool_of("focus"),
            offset_x: int_of("offset_x")?,
            offset_y: int_of("offset_y")?,
            border: field(opts, "border").cloned(),
            zindex: int_of("zindex")?,
            title: field(opts, "title").cloned(),
            title_pos: str_of("title_pos"),
            relative: str_of("relative"),
            anchor_bias: str_of("anchor_bias"),
            update_win: int_of("_update_win")?,
        })
    }
}

fn strdisplaywidth(s: &str) -> Result<i64, String> {
    api::call_function("strdisplaywidth", vec![Object::Str(s.to_owned())]).map(|v| int(&v))
}

fn border_error(border: &Object) -> String {
    format!(
        "invalid floating preview border: {}. :help vim.api.nvim_open_win()",
        inspect(border)
    )
}

/// Enough of `vim.inspect` for a border value in an error message.
fn inspect(value: &Object) -> String {
    match value {
        Object::Str(s) => format!("{s:?}"),
        Object::Array(items) => format!(
            "{{ {} }}",
            items.iter().map(inspect).collect::<Vec<_>>().join(", ")
        ),
        Object::Int(n) => n.to_string(),
        Object::Nil => "nil".into(),
        other => format!("{other:?}"),
    }
}

/// `get_border_size(opts)`: `(height, width)` a border adds.
fn border_size(border: Option<&Object>) -> Result<(i64, i64), String> {
    let mut border = match border {
        Some(b) => b.clone(),
        None => api::global_option("winborder")?,
    };
    if matches!(&border, Object::Str(s) if s.is_empty()) {
        border = Object::Str("none".into());
    }
    if let Object::Str(s) = &border
        && s.contains(',')
    {
        border = Object::Array(s.split(',').map(|p| Object::Str(p.to_owned())).collect());
    }
    let parts = match &border {
        Object::Str(s) => {
            return match s.as_str() {
                "none" => Ok((0, 0)),
                "single" | "double" | "rounded" | "solid" | "bold" => Ok((2, 2)),
                "shadow" => Ok((1, 1)),
                _ => Err(border_error(&border)),
            };
        }
        Object::Array(parts) => parts,
        _ => return Err(border_error(&border)),
    };
    if parts.is_empty() || 8 % parts.len() != 0 {
        return Err(border_error(&border));
    }
    let elem = |id: usize| -> Result<String, String> {
        match &parts[(id - 1) % parts.len()] {
            Object::Array(pair) => match pair.first() {
                Some(Object::Str(s)) => Ok(s.clone()),
                _ => Err(border_error(&border)),
            },
            Object::Str(s) => Ok(s.clone()),
            _ => Err(border_error(&border)),
        }
    };
    let h = |e: String| i64::from(!e.is_empty());
    let height = h(elem(2)?) + h(elem(6)?);
    let width = strdisplaywidth(&elem(4)?)? + strdisplaywidth(&elem(8)?)?;
    Ok((height, width))
}

fn title_chunks(title: Option<&Object>) -> Vec<String> {
    match title {
        Some(Object::Str(s)) => vec![s.clone()],
        Some(Object::Array(chunks)) => chunks
            .iter()
            .map(|c| match c {
                Object::Array(pair) => match pair.first() {
                    Some(Object::Str(s)) => s.clone(),
                    _ => String::new(),
                },
                _ => String::new(),
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// `util._make_floating_popup_size(contents, opts)`. `opts.wrap_at` is read
/// as the caller left it.
pub(crate) fn make_floating_popup_size(
    contents: &[String],
    opts: &PreviewOpts,
) -> Result<(i64, i64), String> {
    let mut line_widths = Vec::new();
    let mut width = match opts.width {
        Some(w) => w,
        None => {
            let mut width = 0;
            for line in contents {
                let w = strdisplaywidth(&line.replace('\0', "\n"))?;
                line_widths.push(w);
                width = width.max(w);
            }
            width
        }
    };
    let (_, border_width) = border_size(opts.border.as_ref())?;
    let screen_width = if opts.relative.as_deref() == Some("editor") {
        int(&api::global_option("columns")?)
    } else {
        api::int_of("nvim_win_get_width", &[Object::Int(0)])?
    };
    width = width.min(screen_width).min(screen_width - border_width);
    let mut title_length = 0;
    for chunk in title_chunks(opts.title.as_ref()) {
        title_length += strdisplaywidth(&chunk)?;
    }
    width = width.max(title_length);
    let mut wrap_at = opts.wrap_at.map(|w| w.min(width));
    if let Some(max_width) = opts.max_width {
        width = width.min(max_width);
        wrap_at = Some(wrap_at.unwrap_or(max_width).min(max_width));
    }
    let mut height = match opts.height {
        Some(h) => h,
        None => {
            let mut height = contents.len() as i64;
            if let Some(wrap_at) = wrap_at
                && width >= wrap_at
            {
                height = 0;
                for (i, line) in contents.iter().enumerate() {
                    let w = match line_widths.get(i) {
                        Some(w) => *w,
                        None => strdisplaywidth(&line.replace('\0', "\n"))?,
                    };
                    height += 1.max((w as f64 / wrap_at as f64).ceil() as i64);
                }
            }
            height
        }
    };
    if let Some(max_height) = opts.max_height {
        height = height.min(max_height);
    }
    Ok((width, height))
}

/// `util.make_floating_popup_options(width, height, opts)`.
pub(crate) fn make_floating_popup_options(
    width: i64,
    height: i64,
    opts: &PreviewOpts,
) -> Result<Object, String> {
    let mouse = opts.relative.as_deref() == Some("mouse");
    let fn_int = |name: &str| api::call_function(name, Vec::new()).map(|v| int(&v));
    let mousepos = |key: &str| -> Result<i64, String> {
        let pos = api::call_function("getmousepos", Vec::new())?;
        Ok(field(&pos, key).map(int).unwrap_or(0))
    };
    let lines_above = if mouse {
        mousepos("line")? - 1
    } else {
        fn_int("winline")? - 1
    };
    let lines_below = int(&api::call_function("winheight", vec![Object::Int(0)])?) - lines_above;
    let anchor_below = match opts.anchor_bias.as_deref().unwrap_or("auto") {
        "below" => lines_below > lines_above || height <= lines_below,
        "above" => !(lines_above > lines_below || height <= lines_above),
        _ => lines_below > lines_above,
    };
    let (border_height, _) = border_size(opts.border.as_ref())?;
    let mut anchor = String::new();
    let (height, row) = if anchor_below {
        anchor.push('N');
        ((lines_below - border_height).min(height).max(0), 1)
    } else {
        anchor.push('S');
        ((lines_above - border_height).min(height).max(0), 0)
    };
    let wincol = if mouse {
        mousepos("column")?
    } else {
        fn_int("wincol")?
    };
    let columns = int(&api::global_option("columns")?);
    let col = if wincol + width + opts.offset_x.unwrap_or(0) <= columns {
        anchor.push('W');
        0
    } else {
        anchor.push('E');
        1
    };
    let has_border = opts.border.as_ref().is_some_and(Object::is_truthy)
        || !matches!(api::global_option("winborder")?, Object::Str(s) if s.is_empty());
    let title = opts.title.clone().filter(|t| has_border && t.is_truthy());
    let zindex = match opts.zindex {
        Some(z) => z,
        None => {
            let config = api::call("nvim_win_get_config", &[Object::Int(0)])?;
            field(&config, "zindex").map(int).unwrap_or(49) + 1
        }
    };
    let relative = opts
        .relative
        .as_deref()
        .filter(|relative| matches!(*relative, "mouse" | "editor"))
        .unwrap_or("cursor");
    let mut config = vec![
        ("anchor".to_owned(), Object::Str(anchor)),
        ("row".into(), Object::Int(row + opts.offset_y.unwrap_or(0))),
        ("col".into(), Object::Int(col + opts.offset_x.unwrap_or(0))),
        ("height".into(), Object::Int(height)),
        ("relative".into(), Object::Str(relative.to_owned())),
        ("style".into(), Object::Str("minimal".into())),
        ("width".into(), Object::Int(width)),
        ("zindex".into(), Object::Int(zindex)),
    ];
    if let Some(focusable) = opts.focusable {
        config.push(("focusable".into(), Object::Bool(focusable)));
    }
    if let Some(border) = &opts.border {
        config.push(("border".into(), border.clone()));
    }
    if let Some(title) = title {
        config.push(("title".into(), title));
        let pos = opts.title_pos.clone().unwrap_or_else(|| "center".into());
        config.push(("title_pos".into(), Object::Str(pos)));
    }
    Ok(Object::Dict(config))
}

/// `line:match('^%s*$')`.
fn is_blank_line(line: Option<&String>) -> bool {
    line.is_some_and(|l| l.bytes().all(|b| b" \t\n\r\x0b\x0c".contains(&b)))
}

/// `is_separator_line`: a GFM thematic break.
fn is_separator_line(line: &str) -> bool {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() && i < 3 && bytes[i] == b' ' {
        i += 1;
    }
    let Some(&delimiter) = bytes.get(i) else {
        return false;
    };
    if !matches!(delimiter, b'-' | b'_' | b'*') {
        return false;
    }
    let mut count = 1;
    for &c in &bytes[i + 1..] {
        if c == delimiter {
            count += 1;
        } else if c != b' ' && c != b'\t' {
            return false;
        }
    }
    count >= 3
}

/// `util._normalize_markdown(contents, {width})`.
pub(crate) fn normalize_markdown(contents: &[String], width: Option<i64>) -> Vec<String> {
    let joined = contents.join("\n").replace('\r', "");
    let split = trimempty_split(&joined);
    let mut collapsed = Vec::new();
    let mut l = 0;
    while l < split.len() {
        if is_blank_line(split.get(l)) {
            while is_blank_line(split.get(l + 1)) {
                l += 1;
            }
        }
        collapsed.push(split[l].clone());
        l += 1;
    }
    let divider = "─".repeat(usize::try_from(width.unwrap_or(80)).unwrap_or(0));
    let mut trimmed: Vec<String> = Vec::new();
    let mut l = 0;
    while l < collapsed.len() {
        let line = &collapsed[l];
        if is_separator_line(line) {
            if l > 0 && is_blank_line(collapsed.get(l - 1)) {
                trimmed.pop();
            }
            trimmed.push(divider.clone());
            if is_blank_line(collapsed.get(l + 1)) {
                l += 1;
            }
        } else {
            trimmed.push(line.clone());
        }
        l += 1;
    }
    trimmed
}

/// `vim.split(s, '\n', {trimempty = true})`.
fn trimempty_split(s: &str) -> Vec<String> {
    let mut parts: Vec<String> = s.split('\n').map(str::to_owned).collect();
    let start = parts
        .iter()
        .position(|p| !p.is_empty())
        .unwrap_or(parts.len());
    let end = parts
        .iter()
        .rposition(|p| !p.is_empty())
        .map_or(start, |e| e + 1);
    parts.truncate(end);
    parts.drain(..start);
    parts
}

fn schedule(f: impl FnOnce() + 'static) {
    let _ = crate::runtime_rs::uv::schedule(f);
}

fn autocmd(
    events: &[&str],
    group: Option<Object>,
    buffer: Option<i32>,
    f: impl Fn(&crate::script::native::AutocmdEvent) -> NativeResult + 'static,
) -> Result<i64, String> {
    let r = native::register(move |event| match event {
        NativeEvent::Autocmd(ev) => f(ev),
        _ => NativeResult::Keep,
    });
    create_autocmd(
        events,
        AutocmdOptions {
            group,
            buffer,
            ..Default::default()
        },
        ScriptFn::native(r),
    )
}

fn create_augroup(name: &str) -> Result<i64, String> {
    api::int_of(
        "nvim_create_augroup",
        &[
            Object::Str(name.to_owned()),
            Object::Dict(vec![("clear".into(), Object::Bool(true))]),
        ],
    )
}

/// `close_preview_window(winnr, bufnrs)`.
fn close_preview_window(winnr: i64, bufnrs: Option<Vec<i64>>) {
    schedule(move || {
        if bufnrs.is_some_and(|b| b.contains(&api::current_buf())) {
            return;
        }
        let augroup = format!("nvim.preview_window_{winnr}");
        let _ = api::call("nvim_del_augroup_by_name", &[Object::Str(augroup)]);
        let _ = api::call("nvim_win_close", &[Object::Int(winnr), Object::Bool(true)]);
    });
}

/// `close_preview_autocmd(events, winnr, floating_bufnr, bufnr)`.
fn close_preview_autocmd(
    events: &[String],
    winnr: i64,
    floating_bufnr: i64,
    bufnr: i64,
) -> Result<(), String> {
    let augroup = create_augroup(&format!("nvim.preview_window_{winnr}"))?;
    autocmd(
        &["BufLeave"],
        Some(Object::Int(augroup)),
        Some(bufnr as i32),
        move |_| {
            schedule(move || {
                let ft = api::buf_option(0, "filetype").unwrap_or(Object::Nil);
                if !matches!(&ft, Object::Str(s) if s == "qf") {
                    close_preview_window(winnr, Some(vec![floating_bufnr, bufnr]));
                }
            });
            NativeResult::Keep
        },
    )?;
    if !events.is_empty() {
        let events: Vec<&str> = events.iter().map(String::as_str).collect();
        autocmd(
            &events,
            Some(Object::Int(augroup)),
            Some(bufnr as i32),
            move |_| {
                close_preview_window(winnr, None);
                NativeResult::Keep
            },
        )?;
    }
    Ok(())
}

/// `find_window_by_var(name, value)`.
fn find_window_by_var(name: &str, value: i64) -> Option<i64> {
    let Ok(Object::Array(wins)) = api::call("nvim_list_wins", &[]) else {
        return None;
    };
    wins.iter()
        .map(int)
        .find(|&win| api::win_var(win, name) == Object::Int(value))
}

/// `vim.lsp.util.open_floating_preview(contents, syntax, opts)`:
/// `(floating_bufnr, floating_winnr)`.
pub(crate) fn open_floating_preview(
    contents: &[String],
    syntax: Option<&str>,
    mut opts: PreviewOpts,
) -> Result<(i64, i64), String> {
    let wrap = opts.wrap != Some(false);
    let focus = opts.focus != Some(false);
    let close_events = opts.close_events.clone().unwrap_or_else(|| {
        ["CursorMoved", "CursorMovedI", "InsertCharPre"]
            .map(String::from)
            .to_vec()
    });
    let bufnr = api::current_buf();
    let mut floating_winnr = opts.update_win;
    let floating_bufnr = match floating_winnr {
        Some(win) => api::int_of("nvim_win_get_buf", &[Object::Int(win)])?,
        None => {
            if let Some(focus_id) = &opts.focus_id
                && opts.focusable != Some(false)
                && focus
            {
                let current = api::current_win();
                if api::win_var(current, focus_id).is_truthy() {
                    api::command("wincmd p")?;
                    return Ok((bufnr, current));
                }
                if let Some(win) = find_window_by_var(focus_id, bufnr) {
                    let valid = api::call("nvim_win_is_valid", &[Object::Int(win)])?;
                    let pum = int(&api::call_function("pumvisible", Vec::new())?);
                    if valid.is_truthy() && pum == 0 {
                        api::call("nvim_set_current_win", &[Object::Int(win)])?;
                        api::command("stopinsert")?;
                        let buf = api::int_of("nvim_win_get_buf", &[Object::Int(win)])?;
                        return Ok((buf, win));
                    }
                }
            }
            if let Object::Int(existing) = api::buf_var(bufnr, "lsp_floating_preview")
                && api::call("nvim_win_is_valid", &[Object::Int(existing)])?.is_truthy()
            {
                api::call(
                    "nvim_win_close",
                    &[Object::Int(existing), Object::Bool(true)],
                )?;
            }
            api::int_of(
                "nvim_create_buf",
                &[Object::Bool(false), Object::Bool(true)],
            )?
        }
    };

    let do_stylize =
        syntax == Some("markdown") && !matches!(api::global_var("syntax_on"), Object::Nil);
    opts.wrap = Some(wrap);
    let contents = if do_stylize {
        let (width, _) = make_floating_popup_size(contents, &opts)?;
        normalize_markdown(contents, Some(width))
    } else {
        if let Some(syntax) = syntax {
            api::set_buf_option(floating_bufnr, "syntax", Object::Str(syntax.to_owned()))?;
        }
        trimempty_split(&contents.join("\n"))
    };

    api::set_buf_option(floating_bufnr, "modifiable", Object::Bool(true))?;
    api::call(
        "nvim_buf_set_lines",
        &[
            Object::Int(floating_bufnr),
            Object::Int(0),
            Object::Int(-1),
            Object::Bool(false),
            Object::Array(contents.iter().cloned().map(Object::Str).collect()),
        ],
    )?;

    let floating_winnr = match floating_winnr.take() {
        Some(win) => {
            let mut config = Vec::new();
            if let Some(border) = &opts.border {
                config.push(("border".to_owned(), border.clone()));
            }
            if let Some(title) = &opts.title {
                config.push(("title".to_owned(), title.clone()));
            }
            api::call(
                "nvim_win_set_config",
                &[Object::Int(win), Object::Dict(config)],
            )?;
            win
        }
        None => {
            opts.wrap_at = if wrap {
                Some(match opts.wrap_at {
                    Some(w) => w,
                    None => api::int_of("nvim_win_get_width", &[Object::Int(0)])?,
                })
            } else {
                None
            };
            let (width, height) = make_floating_popup_size(&contents, &opts)?;
            let float_option = make_floating_popup_options(width, height, &opts)?;
            let win = api::int_of(
                "nvim_open_win",
                &[
                    Object::Int(floating_bufnr),
                    Object::Bool(false),
                    float_option,
                ],
            )?;
            api::call(
                "nvim_buf_set_keymap",
                &[
                    Object::Int(floating_bufnr),
                    Object::Str("n".into()),
                    Object::Str("q".into()),
                    Object::Str("<cmd>bdelete<cr>".into()),
                    Object::Dict(vec![
                        ("silent".into(), Object::Bool(true)),
                        ("noremap".into(), Object::Bool(true)),
                        ("nowait".into(), Object::Bool(true)),
                    ]),
                ],
            )?;
            close_preview_autocmd(&close_events, win, floating_bufnr, bufnr)?;
            if let Some(focus_id) = &opts.focus_id {
                api::call(
                    "nvim_win_set_var",
                    &[
                        Object::Int(win),
                        Object::Str(focus_id.clone()),
                        Object::Int(bufnr),
                    ],
                )?;
            }
            api::call(
                "nvim_buf_set_var",
                &[
                    Object::Int(bufnr),
                    Object::Str("lsp_floating_preview".into()),
                    Object::Int(win),
                ],
            )?;
            api::call(
                "nvim_win_set_var",
                &[
                    Object::Int(win),
                    Object::Str("lsp_floating_bufnr".into()),
                    Object::Int(bufnr),
                ],
            )?;
            win
        }
    };

    let group = create_augroup("nvim.closing_floating_preview")?;
    autocmd(&["WinClosed"], Some(Object::Int(group)), None, move |ev| {
        let Ok(winid) = ev.r#match.parse::<i64>() else {
            return NativeResult::Keep;
        };
        let Object::Int(preview_bufnr) = api::win_var(winid, "lsp_floating_bufnr") else {
            return NativeResult::Keep;
        };
        let valid = api::call("nvim_buf_is_valid", &[Object::Int(preview_bufnr)])
            .is_ok_and(|v| v.is_truthy());
        if valid && api::buf_var(preview_bufnr, "lsp_floating_preview") == Object::Int(winid) {
            let _ = api::call(
                "nvim_buf_del_var",
                &[
                    Object::Int(bufnr),
                    Object::Str("lsp_floating_preview".into()),
                ],
            );
            return NativeResult::Detach;
        }
        NativeResult::Keep
    })?;

    let wo = |name: &str, value: Object| api::set_win_option(floating_winnr, name, value);
    wo("foldenable", Object::Bool(false))?;
    wo("wrap", Object::Bool(wrap))?;
    wo("linebreak", Object::Bool(true))?;
    wo("breakindent", Object::Bool(true))?;
    wo("smoothscroll", Object::Bool(true))?;
    api::set_buf_option(floating_bufnr, "modifiable", Object::Bool(false))?;
    api::set_buf_option(floating_bufnr, "bufhidden", Object::Str("wipe".into()))?;

    if do_stylize {
        wo("conceallevel", Object::Int(2))?;
        wo("concealcursor", Object::Str(String::new()))?;
        api::set_buf_option(floating_bufnr, "filetype", Object::Str("markdown".into()))?;
        // `vim.treesitter.start(floating_bufnr)`: the language follows 'filetype'.
        crate::runtime_rs::treesitter::start_in_editor(floating_bufnr as i32, Some("markdown"))?;
        if opts.height.is_none() {
            let win_height = api::int_of("nvim_win_get_height", &[Object::Int(floating_winnr)])?;
            let text_height = api::call(
                "nvim_win_text_height",
                &[
                    Object::Int(floating_winnr),
                    Object::Dict(vec![("max_height".into(), Object::Int(win_height))]),
                ],
            )?;
            let all = field(&text_height, "all").map(int).unwrap_or(win_height);
            if all < win_height {
                api::call(
                    "nvim_win_set_height",
                    &[Object::Int(floating_winnr), Object::Int(all)],
                )?;
            }
        }
    }
    Ok((floating_bufnr, floating_winnr))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn normalize_markdown_matches_upstream_rules() {
        let input = lines(&["", "a\r", "", "", "b", "", "---", "", "c", ""]);
        let out = normalize_markdown(&input, Some(3));
        assert_eq!(out, lines(&["a", "", "b", "───", "c"]));
        assert!(is_separator_line("   * * *"));
        assert!(!is_separator_line("    ---"));
        assert!(!is_separator_line("--"));
    }
}
