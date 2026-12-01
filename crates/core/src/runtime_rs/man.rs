//! Native Rust implementation of upstream `runtime/lua/man.lua` for Steel mode.
//!
//! Provides `:Man`, `:Man!`, `BufReadCmd man://*`, `BufWinEnter man://*`, `gO` TOC,
//! overstrike/SGR rendering (`manBold` / `manItalic` / `manUnderline`), `MANWIDTH`,
//! and section/count argument handling with zero Lua entries.

use crate::api::native_call as api;
use crate::{
    api::autocmd::{self, AutocmdOptions},
    script::{
        Object, ScriptFn,
        native::{self, NativeEvent, NativeResult},
    },
};
use std::{
    path::Path,
    process::Command,
    sync::atomic::{AtomicU8, Ordering},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ManAttr {
    None,
    Bold,
    Underline,
    Italic,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ManHl {
    pub(crate) attr: ManAttr,
    pub(crate) row: usize,
    pub(crate) start: usize,
    pub(crate) final_col: isize,
}

impl ManAttr {
    fn hl_group(self) -> Option<&'static str> {
        match self {
            ManAttr::None => None,
            ManAttr::Bold => Some("manBold"),
            ManAttr::Underline => Some("manUnderline"),
            ManAttr::Italic => Some("manItalic"),
        }
    }
}

/// Renders a single manpage line, stripping overstrike backspaces (`x\bx`, `_\bx`, `+\bo`),
/// ANSI SGR escape sequences, and OSC-8 hyperlinks while recording highlight spans —
/// exact port of `render_line` in upstream `runtime/lua/man.lua`.
pub(crate) fn render_line(line: &str, row: usize, hls: &mut Vec<ManHl>) -> String {
    let mut chars: Vec<String> = Vec::with_capacity(line.len());
    let mut prev_char = String::new();
    let mut overstrike = false;
    let mut escape = false;
    let mut osc8 = false;
    let mut attr = ManAttr::None;
    let mut byte: usize = 0;
    let hls_start = hls.len();

    let add_attr_hl = |code: u32, attr: &mut ManAttr, hls: &mut Vec<ManHl>, byte: usize| {
        let mut continue_hl = true;
        match code {
            0 => {
                *attr = ManAttr::None;
                continue_hl = false;
            }
            1 => *attr = ManAttr::Bold,
            22 => {
                *attr = ManAttr::Bold;
                continue_hl = false;
            }
            3 => *attr = ManAttr::Italic,
            23 => {
                *attr = ManAttr::Italic;
                continue_hl = false;
            }
            4 => *attr = ManAttr::Underline,
            24 => {
                *attr = ManAttr::Underline;
                continue_hl = false;
            }
            _ => {
                *attr = ManAttr::None;
                return;
            }
        }
        if continue_hl {
            hls.push(ManHl {
                attr: *attr,
                row,
                start: byte,
                final_col: -1,
            });
        } else {
            let target = *attr;
            for item in &mut hls[hls_start..] {
                if item.final_col == -1 && (target == ManAttr::None || item.attr == target) {
                    item.final_col = byte as isize;
                }
            }
        }
    };

    for ch in line.chars() {
        let mut ch_str = ch.to_string();
        if overstrike {
            if ch_str == prev_char {
                let last_is_adjacent_italic = hls
                    .last()
                    .is_some_and(|h| h.final_col == byte as isize && attr == ManAttr::Italic);
                if ch == '_' && last_is_adjacent_italic {
                    attr = ManAttr::Italic;
                } else {
                    attr = ManAttr::Bold;
                }
            } else if prev_char == "_" {
                attr = ManAttr::Italic;
            } else if (prev_char == "+" || prev_char == "·") && ch == 'o' {
                attr = ManAttr::Bold;
                ch_str = "·".to_string();
            } else {
                attr = ManAttr::None;
            }

            let ch_len = ch_str.len();
            if let Some(last) = hls.last_mut()
                && last.attr == attr
                && last.final_col == byte as isize
            {
                last.final_col = (byte + ch_len) as isize;
            } else {
                hls.push(ManHl {
                    attr,
                    row,
                    start: byte,
                    final_col: (byte + ch_len) as isize,
                });
            }

            overstrike = false;
            prev_char.clear();
            byte += ch_len;
            chars.push(ch_str);
        } else if osc8 {
            if (prev_char == "\x1b" && ch == '\\') || ch == '\x07' {
                osc8 = false;
            }
            prev_char = ch_str;
        } else if escape {
            prev_char.push(ch);
            if let Some(rest) = prev_char.strip_prefix('[')
                && let Some(params) = rest.strip_suffix('m')
                && params.bytes().all(|b| (0x20..=0x3f).contains(&b))
            {
                if !params.contains(':') {
                    for part in params.split(';') {
                        let code: u32 = part.parse().unwrap_or(0);
                        add_attr_hl(code, &mut attr, hls, byte);
                    }
                }
                escape = false;
            } else if prev_char == "]8;" {
                osc8 = true;
                escape = false;
            } else if !prev_char.bytes().enumerate().all(|(i, b)| {
                if i == 0 {
                    b == b'[' || b == b']'
                } else {
                    (0x20..=0x3f).contains(&b)
                }
            }) {
                escape = false;
            }
        } else if ch == '\x1b' {
            escape = true;
            prev_char.clear();
        } else if ch == '\x08' {
            overstrike = true;
            if let Some(last) = chars.pop() {
                byte = byte.saturating_sub(last.len());
                prev_char = last;
            } else {
                prev_char.clear();
            }
        } else {
            byte += ch_str.len();
            chars.push(ch_str);
        }
    }

    chars.concat()
}

/// Parses `"name(sect)"` or `"name"` into `(name, sect)`.
pub(crate) fn parse_ref(r: &str) -> Result<(String, Option<String>), String> {
    if r.is_empty() || r.starts_with('-') {
        return Err(format!("invalid manpage reference \"{r}\""));
    }
    if let Some(open) = r.find('(')
        && let Some(close) = r[open + 1..].find(')')
    {
        let name = &r[..open];
        let sect = &r[open + 1..open + 1 + close];
        if !name.is_empty() && !sect.is_empty() {
            return Ok((name.to_string(), Some(sect.to_ascii_lowercase())));
        }
    }
    let name: String = r.chars().take_while(|&c| c != '(' && c != ')').collect();
    if name.is_empty() {
        return Err(format!("invalid manpage reference \"{r}\""));
    }
    Ok((name, None))
}

/// Combines `:Man` arguments (`["1", "ls"]` -> `"ls(1)"`, `["ls"]` -> `"ls"`).
pub(crate) fn ref_from_args(args: &[String]) -> Option<String> {
    if args.is_empty() {
        return None;
    }
    if args.len() == 1 {
        return Some(args[0].clone());
    }
    let first = &args[0];
    let bytes = first.as_bytes();
    let is_sect = (bytes.len() == 1
        && (bytes[0].is_ascii_digit() || bytes[0].is_ascii_alphabetic()))
        || (bytes.len() >= 2 && bytes[0].is_ascii_digit() && bytes[1].is_ascii_alphabetic());
    if is_sect {
        let name = args[1..].join(" ");
        Some(format!("{name}({first})"))
    } else {
        Some(args.join(" "))
    }
}

/// Extracts `(name, sect)` from a manpage file path like `/usr/share/man/man1/ls.1.gz`.
pub(crate) fn parse_path(path: &str) -> Option<(String, String)> {
    let mut tail = Path::new(path).file_name()?.to_str()?;
    for ext in [".gz", ".lz", ".xz", ".bz2", ".lzma", ".Z"] {
        if let Some(stripped) = tail.strip_suffix(ext) {
            tail = stripped;
            break;
        }
    }
    let dot = tail.rfind('.')?;
    let name = &tail[..dot];
    let sect = &tail[dot + 1..];
    if name.is_empty() || sect.is_empty() {
        return None;
    }
    Some((name.to_string(), sect.to_string()))
}

fn match_manpage_path(paths: &[String], name: &str, sect: &str) -> Option<String> {
    if paths.is_empty() {
        return None;
    }
    if sect.is_empty() && paths.len() == 1 && paths[0] == name {
        return None;
    }
    let namematches: Vec<&String> = paths
        .iter()
        .filter(|p| {
            Path::new(p.as_str())
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|tail| tail.contains(name))
        })
        .collect();

    if !namematches.is_empty() && !sect.is_empty() {
        for candidate in &namematches {
            let mut root = candidate.as_str();
            for _ in 0..3 {
                if let Some(dot) = root.rfind('.') {
                    let ext = &root[dot + 1..];
                    if ext == sect {
                        return Some((*candidate).clone());
                    }
                    root = &root[..dot];
                } else {
                    break;
                }
            }
        }
    }
    namematches
        .first()
        .copied()
        .or_else(|| paths.first())
        .cloned()
}

fn run_man_cmd(args: &[&str], env: &[(&str, String)]) -> Result<String, String> {
    let mut cmd = Command::new("man");
    cmd.args(args);
    for (k, v) in env {
        cmd.env(k, v);
    }
    let out = cmd
        .output()
        .map_err(|e| format!("executable not found or failed: \"man\": {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!(
            "command error 'man {}': {}",
            args.join(" "),
            stderr.trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn get_path(name: &str, sect: &str) -> Option<String> {
    let args: Vec<&str> = if sect.is_empty() {
        vec!["-w", name]
    } else {
        vec!["-w", sect, name]
    };
    let stdout = run_man_cmd(&args, &[]).ok()?;
    let results: Vec<String> = stdout
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(ToString::to_string)
        .collect();
    match_manpage_path(&results, name, sect)
}

fn find_path(name: &str, sect: Option<&str>) -> Option<String> {
    if let Some(s) = sect
        && !s.is_empty()
        && let Some(p) = get_path(name, s)
    {
        return Some(p);
    }
    if let Ok(Object::Str(default_sects)) = api::call(
        "nvim_buf_get_var",
        &[Object::Int(0), Object::Str("man_default_sects".to_string())],
    ) {
        for s in default_sects.split(',').filter(|s| !s.is_empty()) {
            if let Some(p) = get_path(name, s) {
                return Some(p);
            }
        }
    }
    get_path(name, "")
}

// 0 = unknown, 1 = supports `-l`, 2 = no `-l`
static LOCALFILE_ARG: AtomicU8 = AtomicU8::new(0);

fn supports_localfile_arg() -> bool {
    let cached = LOCALFILE_ARG.load(Ordering::Relaxed);
    if cached != 0 {
        return cached == 1;
    }
    let supported = get_path("man", "").is_some_and(|mpath| {
        run_man_cmd(&["-l", &mpath], &[("MANPAGER", "cat".to_string())])
            .is_ok_and(|out| !out.is_empty())
    });
    LOCALFILE_ARG.store(if supported { 1 } else { 2 }, Ordering::Relaxed);
    supported
}

fn get_manwidth() -> i64 {
    if let Ok(Object::Int(hw)) =
        api::call("nvim_get_var", &[Object::Str("man_hardwrap".to_string())])
        && hw != 1
    {
        return 999;
    }
    let win_w = match api::call("nvim_win_get_width", &[Object::Int(0)]) {
        Ok(Object::Int(w)) => w,
        _ => 80,
    };
    let wm = match api::call(
        "nvim_get_option_value",
        &[Object::Str("wrapmargin".to_string()), Object::Dict(vec![])],
    ) {
        Ok(Object::Int(m)) => m,
        _ => 0,
    };
    let width = (win_w - wm).max(20);
    if let Ok(env_w) = std::env::var("MANWIDTH")
        && let Ok(parsed) = env_w.parse::<i64>()
    {
        return parsed.min(width);
    }
    width
}

fn get_page(path: &str, manwidth: i64) -> Result<String, String> {
    let args: Vec<&str> = if supports_localfile_arg() {
        vec!["-l", path]
    } else {
        vec![path]
    };
    run_man_cmd(
        &args,
        &[
            ("MANPAGER", "cat".to_string()),
            ("MANWIDTH", manwidth.to_string()),
            ("MAN_KEEP_FORMATTING", "1".to_string()),
        ],
    )
}

fn set_man_options() {
    let buf_opts = Object::Dict(vec![("buf".to_string(), Object::Int(0))]);
    for (opt, val) in [
        ("swapfile", Object::Bool(false)),
        ("buftype", Object::Str("nofile".to_string())),
        ("bufhidden", Object::Str("hide".to_string())),
        ("modified", Object::Bool(false)),
        ("readonly", Object::Bool(true)),
        ("modifiable", Object::Bool(false)),
        ("filetype", Object::Str("man".to_string())),
    ] {
        let _ = api::call(
            "nvim_set_option_value",
            &[Object::Str(opt.to_string()), val, buf_opts.clone()],
        );
    }
}

fn highlight_man_page() {
    let buf_opts = Object::Dict(vec![("buf".to_string(), Object::Int(0))]);
    let orig_mod = matches!(
        api::call(
            "nvim_get_option_value",
            &[Object::Str("modifiable".to_string()), buf_opts.clone()],
        ),
        Ok(Object::Bool(true))
    );
    let _ = api::call(
        "nvim_set_option_value",
        &[
            Object::Str("modifiable".to_string()),
            Object::Bool(true),
            buf_opts.clone(),
        ],
    );

    let lines: Vec<String> = match api::call(
        "nvim_buf_get_lines",
        &[
            Object::Int(0),
            Object::Int(0),
            Object::Int(-1),
            Object::Bool(false),
        ],
    ) {
        Ok(Object::Array(arr)) => arr
            .into_iter()
            .map(|o| match o {
                Object::Str(s) => s,
                _ => String::new(),
            })
            .collect(),
        _ => Vec::new(),
    };

    let mut hls = Vec::new();
    let rendered: Vec<Object> = lines
        .iter()
        .enumerate()
        .map(|(i, line)| Object::Str(render_line(line, i, &mut hls)))
        .collect();

    let _ = api::call(
        "nvim_buf_set_lines",
        &[
            Object::Int(0),
            Object::Int(0),
            Object::Int(-1),
            Object::Bool(false),
            Object::Array(rendered),
        ],
    );

    for hl in hls {
        if let Some(group) = hl.attr.hl_group() {
            let _ = api::call(
                "nvim_buf_add_highlight",
                &[
                    Object::Int(0),
                    Object::Int(-1),
                    Object::Str(group.to_string()),
                    Object::Int(hl.row as i64),
                    Object::Int(hl.start as i64),
                    Object::Int(hl.final_col as i64),
                ],
            );
        }
    }

    let _ = api::call(
        "nvim_set_option_value",
        &[
            Object::Str("modifiable".to_string()),
            Object::Bool(orig_mod),
            buf_opts,
        ],
    );
}

fn find_man_window() -> bool {
    if matches!(
        api::call(
            "nvim_get_option_value",
            &[
                Object::Str("filetype".to_string()),
                Object::Dict(vec![("buf".to_string(), Object::Int(0))]),
            ],
        ),
        Ok(Object::Str(ref ft)) if ft == "man"
    ) {
        return true;
    }
    let wins = match api::call("nvim_tabpage_list_wins", &[Object::Int(0)]) {
        Ok(Object::Array(w)) => w,
        _ => return false,
    };
    for win in wins {
        let Object::Int(wid) = win else { continue };
        let Ok(Object::Int(buf)) = api::call("nvim_win_get_buf", &[Object::Int(wid)]) else {
            continue;
        };
        if matches!(
            api::call(
                "nvim_get_option_value",
                &[
                    Object::Str("filetype".to_string()),
                    Object::Dict(vec![("buf".to_string(), Object::Int(buf))]),
                ],
            ),
            Ok(Object::Str(ref ft)) if ft == "man"
        ) {
            let _ = api::call("nvim_set_current_win", &[Object::Int(wid)]);
            return true;
        }
    }
    false
}

/// Implements `BufReadCmd man://*`: loads and renders `ref_str` into the current buffer.
pub(crate) fn read_page(ref_str: &str) -> Result<(), String> {
    let (name, sect) = parse_ref(ref_str)?;
    let path =
        find_path(&name, sect.as_deref()).ok_or_else(|| format!("no manual entry for {name}"))?;
    let (_, page_sect) = parse_path(&path).ok_or_else(|| format!("no manual entry for {name}"))?;
    let manwidth = get_manwidth();
    let page = get_page(&path, manwidth)?;

    let buf_opts = Object::Dict(vec![("buf".to_string(), Object::Int(0))]);
    let _ = api::call(
        "nvim_buf_set_var",
        &[
            Object::Int(0),
            Object::Str("manwidth".to_string()),
            Object::Int(manwidth),
        ],
    );
    let _ = api::call(
        "nvim_buf_set_var",
        &[
            Object::Int(0),
            Object::Str("man_sect".to_string()),
            Object::Str(page_sect),
        ],
    );
    for (opt, val) in [
        ("modifiable", Object::Bool(true)),
        ("readonly", Object::Bool(false)),
        ("swapfile", Object::Bool(false)),
    ] {
        let _ = api::call(
            "nvim_set_option_value",
            &[Object::Str(opt.to_string()), val, buf_opts.clone()],
        );
    }

    let mut lines: Vec<String> = page.split('\n').map(ToString::to_string).collect();
    while lines.first().is_some_and(|l| l.trim().is_empty()) && lines.len() > 1 {
        lines.remove(0);
    }
    let line_objs: Vec<Object> = lines.into_iter().map(Object::Str).collect();
    let _ = api::call(
        "nvim_buf_set_lines",
        &[
            Object::Int(0),
            Object::Int(0),
            Object::Int(-1),
            Object::Bool(false),
            Object::Array(line_objs),
        ],
    );
    let _ = api::command(
        r#"try | keeppatterns keepjumps %s/\s\{199,}/\=repeat(' ', 10)/g | catch | endtry"#,
    );
    let _ = api::command("1");
    highlight_man_page();
    set_man_options();
    Ok(())
}

/// Implements `BufWinEnter man://*`: refreshes if window width changed.
pub(crate) fn refresh_page() -> Result<(), String> {
    let is_man = matches!(
        api::call(
            "nvim_get_option_value",
            &[
                Object::Str("filetype".to_string()),
                Object::Dict(vec![("buf".to_string(), Object::Int(0))]),
            ],
        ),
        Ok(Object::Str(ref ft)) if ft == "man"
    );
    if !is_man {
        return Ok(());
    }
    let Ok(Object::Str(name)) = api::call("nvim_buf_get_name", &[Object::Int(0)]) else {
        return Ok(());
    };
    let Some(ref_str) = name.strip_prefix("man://") else {
        return Ok(());
    };
    let cur_width = get_manwidth();
    if let Ok(Object::Int(prev)) = api::call(
        "nvim_buf_get_var",
        &[Object::Int(0), Object::Str("manwidth".to_string())],
    ) && prev == cur_width
    {
        return Ok(());
    }
    read_page(ref_str)
}

/// Implements `:Man!`: formats the current buffer as a manpage pager.
pub(crate) fn init_pager() -> Result<(), String> {
    let first_line = match api::call(
        "nvim_buf_get_lines",
        &[
            Object::Int(0),
            Object::Int(0),
            Object::Int(1),
            Object::Bool(false),
        ],
    ) {
        Ok(Object::Array(arr)) => arr
            .into_iter()
            .next()
            .and_then(|o| match o {
                Object::Str(s) => Some(s),
                _ => None,
            })
            .unwrap_or_default(),
        _ => String::new(),
    };
    if first_line.trim().is_empty() {
        let _ = api::call(
            "nvim_buf_set_lines",
            &[
                Object::Int(0),
                Object::Int(0),
                Object::Int(1),
                Object::Bool(false),
                Object::Array(vec![]),
            ],
        );
    } else {
        let _ = api::command("keepjumps 1");
    }
    highlight_man_page();

    let heading = match api::call(
        "nvim_buf_get_lines",
        &[
            Object::Int(0),
            Object::Int(0),
            Object::Int(1),
            Object::Bool(false),
        ],
    ) {
        Ok(Object::Array(arr)) => arr
            .into_iter()
            .next()
            .and_then(|o| match o {
                Object::Str(s) => Some(s),
                _ => None,
            })
            .unwrap_or_default(),
        _ => String::new(),
    };
    let ref_token = heading
        .find(')')
        .map(|idx| heading[..=idx].replace(' ', "_"))
        .unwrap_or_default();
    let sect = parse_ref(&ref_token)
        .ok()
        .and_then(|(_, s)| s)
        .unwrap_or_default();
    let _ = api::call(
        "nvim_buf_set_var",
        &[
            Object::Int(0),
            Object::Str("man_sect".to_string()),
            Object::Str(sect),
        ],
    );
    let cur_name = match api::call("nvim_buf_get_name", &[Object::Int(0)]) {
        Ok(Object::Str(s)) => s,
        _ => String::new(),
    };
    if !cur_name.starts_with("man://") {
        let man_bufname = format!("man://{}", ref_token.to_ascii_lowercase());
        let escaped = match api::call_function("fnameescape", vec![Object::Str(man_bufname)]) {
            Ok(Object::Str(s)) => s,
            _ => format!("man://{}", ref_token.to_ascii_lowercase()),
        };
        let _ = api::command(&format!("silent! file {escaped}"));
    }
    set_man_options();
    let _ = api::call(
        "nvim_set_option_value",
        &[
            Object::Str("bufhidden".to_string()),
            Object::Str("unload".to_string()),
            Object::Dict(vec![("buf".to_string(), Object::Int(0))]),
        ],
    );
    Ok(())
}

/// Implements `:Man [sect] [page]` with split / `smods` / `man://<name>(<sect>)` parity.
pub(crate) fn open_page(count: i64, mods: &str, args: &[String]) -> Result<(), String> {
    let ref_str = match ref_from_args(args) {
        Some(r) => r,
        None => {
            let is_man = matches!(
                api::call(
                    "nvim_get_option_value",
                    &[
                        Object::Str("filetype".to_string()),
                        Object::Dict(vec![("buf".to_string(), Object::Int(0))]),
                    ],
                ),
                Ok(Object::Str(ref ft)) if ft == "man"
            );
            let expr = if is_man { "<cWORD>" } else { "<cword>" };
            let word = match api::call_function("expand", vec![Object::Str(expr.to_string())]) {
                Ok(Object::Str(s)) => s,
                _ => String::new(),
            };
            if word.is_empty() {
                return Err("no identifier under cursor".to_string());
            }
            word
        }
    };

    let (raw_name, mut sect) = parse_ref(&ref_str)?;
    if count >= 0 {
        sect = Some(count.to_string());
    }

    let path = find_path(&raw_name, sect.as_deref())
        .or_else(|| find_path(&raw_name.replace(' ', "_"), sect.as_deref()))
        .ok_or_else(|| format!("no manual entry for {raw_name}"))?;

    let (name, page_sect) =
        parse_path(&path).ok_or_else(|| format!("no manual entry for {raw_name}"))?;
    let target = format!("man://{name}({page_sect})");
    let escaped = match api::call_function("fnameescape", vec![Object::Str(target.clone())]) {
        Ok(Object::Str(s)) => s,
        _ => target,
    };

    let mods_trimmed = mods.trim();
    let has_tab = mods_trimmed.split_whitespace().any(|w| w == "tab");
    let has_hide = mods_trimmed.split_whitespace().any(|w| w == "hide");
    let cmd = if has_hide || (!has_tab && find_man_window()) {
        if mods_trimmed.is_empty() {
            format!("silent keepalt edit {escaped}")
        } else {
            format!("silent keepalt {mods_trimmed} edit {escaped}")
        }
    } else if mods_trimmed.is_empty() {
        format!("silent keepalt split {escaped}")
    } else {
        format!("silent keepalt {mods_trimmed} split {escaped}")
    };
    api::command(&cmd).map_err(|e| e.to_string())?;
    set_man_options();
    let _ = api::call(
        "nvim_buf_set_var",
        &[
            Object::Int(0),
            Object::Str("man_sect".to_string()),
            Object::Str(page_sect),
        ],
    );
    Ok(())
}

/// Implements `gO` in man buffers (exact upstream `show_toc` heuristic).
pub(crate) fn show_toc() -> Result<(), String> {
    let bufnr = match api::call("nvim_get_current_buf", &[]) {
        Ok(Object::Int(b)) => b,
        _ => 0,
    };
    let bufname = match api::call("nvim_buf_get_name", &[Object::Int(bufnr)]) {
        Ok(Object::Str(s)) => s,
        _ => String::new(),
    };
    let lines: Vec<String> = match api::call(
        "nvim_buf_get_lines",
        &[
            Object::Int(bufnr),
            Object::Int(0),
            Object::Int(-1),
            Object::Bool(false),
        ],
    ) {
        Ok(Object::Array(arr)) => arr
            .into_iter()
            .map(|o| match o {
                Object::Str(s) => s,
                _ => String::new(),
            })
            .collect(),
        _ => Vec::new(),
    };

    let mut toc = Vec::new();
    let last_idx = lines.len().saturating_sub(1);
    for (idx, line) in lines.iter().enumerate().skip(1) {
        if idx >= last_idx {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let starts_non_ws = !line.starts_with(char::is_whitespace);
        let starts_three_spaces =
            line.starts_with("   ") && !line[3..].starts_with(char::is_whitespace);
        let starts_flag = line.starts_with(char::is_whitespace)
            && (trimmed.starts_with('-') || trimmed.starts_with('+'))
            && trimmed.len() >= 2;
        if starts_non_ws || starts_three_spaces || starts_flag {
            toc.push(Object::Dict(vec![
                ("bufnr".to_string(), Object::Int(bufnr)),
                ("lnum".to_string(), Object::Int((idx + 1) as i64)),
                ("text".to_string(), Object::Str(trimmed.to_string())),
            ]));
        }
    }

    let _ = api::call_function(
        "setloclist",
        vec![
            Object::Int(0),
            Object::Array(toc),
            Object::Str(" ".to_string()),
        ],
    );
    let _ = api::call_function(
        "setloclist",
        vec![
            Object::Int(0),
            Object::Array(vec![]),
            Object::Str("a".to_string()),
            Object::Dict(vec![(
                "title".to_string(),
                Object::Str("Table of contents".to_string()),
            )]),
        ],
    );
    let _ = api::command("lopen");
    let _ = api::call(
        "nvim_win_set_var",
        &[
            Object::Int(0),
            Object::Str("qf_toc".to_string()),
            Object::Str(bufname),
        ],
    );
    let _ = api::call(
        "nvim_set_option_value",
        &[
            Object::Str("filetype".to_string()),
            Object::Str("qf".to_string()),
            Object::Dict(vec![("buf".to_string(), Object::Int(0))]),
        ],
    );
    Ok(())
}

fn report_man_err(err: &str) {
    let _ = api::call(
        "nvim_notify",
        &[
            Object::Str(format!("man: {err}")),
            Object::Int(4),
            Object::Dict(vec![]),
        ],
    );
}

/// Registers `BufReadCmd man://*`, `BufWinEnter man://*`, and `FileType man` as native
/// Rust `ScriptFn::native` autocmds so `:Man` never re-enters the Steel VM during `split man://...`.
pub(crate) fn register_autocmds() -> Result<(), String> {
    let group = api::call(
        "nvim_create_augroup",
        &[
            Object::Str("nvim.man".to_string()),
            Object::Dict(vec![("clear".to_string(), Object::Bool(true))]),
        ],
    )?;
    let read_cb = native::register(|event| {
        if let NativeEvent::Autocmd(ev) = event {
            let m = if !ev.r#match.is_empty() {
                ev.r#match.as_str()
            } else {
                ev.file.as_str()
            };
            let page = m.strip_prefix("man://").unwrap_or(m);
            if let Err(err) = read_page(page) {
                report_man_err(&err);
            }
        }
        NativeResult::Keep
    });
    autocmd::create_autocmd(
        &["BufReadCmd"],
        AutocmdOptions {
            group: Some(group.clone()),
            pattern: &["man://*"],
            nested: true,
            ..Default::default()
        },
        ScriptFn::native(read_cb),
    )?;
    let win_enter_cb = native::register(|event| {
        if let NativeEvent::Autocmd(_) = event
            && let Err(err) = refresh_page()
        {
            report_man_err(&err);
        }
        NativeResult::Keep
    });
    autocmd::create_autocmd(
        &["BufWinEnter"],
        AutocmdOptions {
            group: Some(group.clone()),
            pattern: &["man://*"],
            ..Default::default()
        },
        ScriptFn::native(win_enter_cb),
    )?;
    let ft_cb = native::register(|event| {
        if let NativeEvent::Autocmd(ev) = event {
            let buf = i64::from(ev.buf);
            let _ = api::call(
                "nvim_set_option_value",
                &[
                    Object::Str("tagfunc".to_string()),
                    Object::Str(String::new()),
                    Object::Dict(vec![("buf".to_string(), Object::Int(buf))]),
                ],
            );
            let _ = api::call(
                "nvim_buf_set_keymap",
                &[
                    Object::Int(buf),
                    Object::Str("n".to_string()),
                    Object::Str("gO".to_string()),
                    Object::Str("<Cmd>call v:steel._rvim_man_show_toc()<CR>".to_string()),
                    Object::Dict(vec![
                        ("silent".to_string(), Object::Bool(true)),
                        ("noremap".to_string(), Object::Bool(true)),
                    ]),
                ],
            );
            let _ = api::call(
                "nvim_buf_set_keymap",
                &[
                    Object::Int(buf),
                    Object::Str("n".to_string()),
                    Object::Str("<C-]>".to_string()),
                    Object::Str("<Cmd>Man<CR>".to_string()),
                    Object::Dict(vec![
                        ("silent".to_string(), Object::Bool(true)),
                        ("noremap".to_string(), Object::Bool(true)),
                    ]),
                ],
            );
        }
        NativeResult::Keep
    });
    let ft_group = api::call(
        "nvim_create_augroup",
        &[
            Object::Str("rvim.man_ftplugin".to_string()),
            Object::Dict(vec![("clear".to_string(), Object::Bool(true))]),
        ],
    )?;
    autocmd::create_autocmd(
        &["FileType"],
        AutocmdOptions {
            group: Some(ft_group),
            pattern: &["man"],
            ..Default::default()
        },
        ScriptFn::native(ft_cb),
    )?;
    Ok(())
}

/// Evaluates native `:Man` / `gO` helpers (`v:steel._rvim_man_cmd` /
/// `v:steel._rvim_man_show_toc`) directly in Rust without locking the Steel VM,
/// so `split` / `lopen` inside `:Man` can fire user Steel autocmds (e.g., `WinLeave`)
/// without hitting nested Steel VM evaluation errors.
///
/// # Safety
/// `args` must point to at least `count.max(0)` valid `Value` slots (or null when `count == 0`),
/// and `result` must be a valid writable `Value` slot on the main editor thread.
pub(crate) unsafe fn try_call_native_man_fn(
    name: &[u8],
    args: *mut crate::value::Value,
    count: i32,
    result: *mut crate::value::Value,
) -> bool {
    match name {
        b"_rvim_man_cmd" => {
            let mut bang = false;
            let mut cmd_count: i64 = -1;
            let mut mods = String::new();
            let mut fargs: Vec<String> = Vec::new();
            if !args.is_null() {
                // SAFETY: Caller guarantees `args` has `count` initialized `Value` entries on the main thread.
                unsafe {
                    if count >= 1
                        && let Object::Int(n) = crate::api::converter::script_arg(args)
                    {
                        bang = n != 0;
                    }
                    if count >= 2
                        && let Object::Int(n) = crate::api::converter::script_arg(args.add(1))
                    {
                        cmd_count = n;
                    }
                    if count >= 3
                        && let Object::Str(s) = crate::api::converter::script_arg(args.add(2))
                    {
                        mods = s;
                    }
                    if count >= 4
                        && let Object::Array(items) = crate::api::converter::script_arg(args.add(3))
                    {
                        for item in items {
                            if let Object::Str(s) = item {
                                fargs.push(s);
                            }
                        }
                    }
                }
            }
            let res = if bang {
                init_pager()
            } else {
                open_page(cmd_count, &mods, &fargs)
            };
            if let Err(err) = res
                && !err.is_empty()
            {
                let _ = api::call(
                    "nvim_notify",
                    &[
                        Object::Str(format!("man: {err}")),
                        Object::Int(4),
                        Object::Dict(vec![]),
                    ],
                );
            }
            // SAFETY: Caller passes a writable `result` slot on the main thread.
            unsafe {
                (*result).kind = 1; // VAR_NUMBER
                (*result).data.number = 0;
            }
            true
        }
        b"_rvim_man_show_toc" => {
            let _ = show_toc();
            // SAFETY: Caller passes a writable `result` slot on the main thread.
            unsafe {
                (*result).kind = 1; // VAR_NUMBER
                (*result).data.number = 0;
            }
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_line_handles_overstrike_bold_italic_bullet_and_sgr() {
        let mut hls = Vec::new();
        // Bold "NA" via N\bNA\bA
        let out = render_line("N\x08NA\x08A", 0, &mut hls);
        assert_eq!(out, "NA");
        assert_eq!(
            hls,
            vec![ManHl {
                attr: ManAttr::Bold,
                row: 0,
                start: 0,
                final_col: 2,
            }]
        );

        // Italic "ab" via _\ba_\bb
        hls.clear();
        let out = render_line("_\x08a_\x08b", 1, &mut hls);
        assert_eq!(out, "ab");
        assert_eq!(
            hls,
            vec![ManHl {
                attr: ManAttr::Italic,
                row: 1,
                start: 0,
                final_col: 2,
            }]
        );

        // Bullet +\bo -> ·
        hls.clear();
        let out = render_line("+\x08o item", 2, &mut hls);
        assert_eq!(out, "· item");
        assert_eq!(hls[0].attr, ManAttr::Bold);

        // SGR bold + reset
        hls.clear();
        let out = render_line("\x1b[1mhi\x1b[0m", 3, &mut hls);
        assert_eq!(out, "hi");
        assert_eq!(
            hls,
            vec![ManHl {
                attr: ManAttr::Bold,
                row: 3,
                start: 0,
                final_col: 2,
            }]
        );
    }

    #[test]
    fn parse_ref_and_ref_from_args_match_upstream() {
        assert_eq!(
            parse_ref("ls(1)").unwrap(),
            ("ls".to_string(), Some("1".to_string()))
        );
        assert_eq!(parse_ref("ls").unwrap(), ("ls".to_string(), None));
        assert!(parse_ref("-bad").is_err());

        assert_eq!(
            ref_from_args(&["1".to_string(), "ls".to_string()]),
            Some("ls(1)".to_string())
        );
        assert_eq!(ref_from_args(&["ls".to_string()]), Some("ls".to_string()));
        assert_eq!(
            parse_path("/usr/share/man/man1/ls.1.gz"),
            Some(("ls".to_string(), "1".to_string()))
        );
    }
}
