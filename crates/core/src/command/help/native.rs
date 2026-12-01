//! Native ports of upstream `runtime/lua/vim/_core/help.lua`.
//!
//! `escape_subject` is a pure string transform and runs in every mode. `resolve_tag` and
//! `local_additions` run here only in Steel startup mode, so `:help` never enters Lua there;
//! Lua mode keeps calling the upstream Lua module.

use std::collections::BTreeMap;

use crate::api::native_call::{self as api, int};
use crate::script::Object;

/// `tag_exceptions` from upstream `help.lua`.
const TAG_EXCEPTIONS: &[(&str, &str)] = &[
    ("*", "star"),
    ("g*", "gstar"),
    ("[*", "[star"),
    ("]*", "]star"),
    (":*", ":star"),
    ("/*", "/star"),
    ("/\\*", "/\\\\star"),
    ("\\\\star", "/\\\\star"),
    ("\"*", "quotestar"),
    ("**", "starstar"),
    ("cpo-*", "cpo-star"),
    ("?", "?"),
    ("??", "??"),
    (":?", ":?"),
    ("?<CR>", "?<CR>"),
    ("g?", "g?"),
    ("g?g?", "g?g?"),
    ("g??", "g??"),
    ("-?", "-?"),
    ("q?", "q?"),
    ("v_g?", "v_g?"),
    ("/\\?", "/\\\\?"),
    ("/\\%(\\)", "/\\\\%(\\\\)"),
    ("/\\z(\\)", "/\\\\z(\\\\)"),
    ("\\=", "\\\\="),
    ("\\%$", "/\\\\%\\$"),
    ("expr-!=?", "!=?"),
    ("expr-!~?", "!\\~?"),
    ("expr-<=?", "<=?"),
    ("expr-<?", "<?"),
    ("expr-==?", "==?"),
    ("expr-=~?", "=~?"),
    ("expr->=?", ">=?"),
    ("expr->?", ">?"),
    ("expr-is?", "is?"),
    ("expr-isnot?", "isnot?"),
];

/// Copy `word`; `f` may write a replacement for a byte to `out` and return true.
fn map_bytes(word: &[u8], f: impl Fn(u8, &mut Vec<u8>) -> bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(word.len());
    for &b in word {
        if !f(b, &mut out) {
            out.push(b);
        }
    }
    out
}

fn escape_dollar_dot_tilde(word: &[u8]) -> Vec<u8> {
    map_bytes(word, |b, out| {
        if matches!(b, b'$' | b'.' | b'~') {
            out.extend_from_slice(&[b'\\', b]);
            true
        } else {
            false
        }
    })
}

fn replace_byte(word: &[u8], from: u8, to: &[u8]) -> Vec<u8> {
    map_bytes(word, |b, out| {
        if b == from {
            out.extend_from_slice(to);
            true
        } else {
            false
        }
    })
}

/// `word:gsub('^' .. from, to)`.
fn replace_prefix(word: Vec<u8>, from: &[u8], to: &[u8]) -> Vec<u8> {
    match word.strip_prefix(from) {
        Some(rest) => [to, rest].concat(),
        None => word,
    }
}

/// Truncate at the first occurrence of `needle` (`word:gsub(needle .. '.*', '')`).
fn truncate_at(mut word: Vec<u8>, needle: &[u8]) -> Vec<u8> {
    if let Some(at) = word.windows(needle.len()).position(|w| w == needle) {
        word.truncate(at);
    }
    word
}

/// `word:gsub('^' .. open .. '([^' .. close .. ']*)' .. close .. '.*', open .. '%1' .. close)`.
fn keep_delimited_prefix(mut word: Vec<u8>, open: u8, close: u8) -> Vec<u8> {
    if word.first() == Some(&open)
        && let Some(end) = word[1..].iter().position(|&b| b == close)
    {
        word.truncate(end + 2);
    }
    word
}

/// `escape_subject(word)`: turn a `:help {subject}` argument into a `find_tags()` pattern.
pub(crate) fn escape_subject(word: &[u8]) -> Vec<u8> {
    if let Some((_, to)) = TAG_EXCEPTIONS
        .iter()
        .find(|(from, _)| from.as_bytes() == word)
    {
        return to.as_bytes().to_vec();
    }
    let backslash_class =
        word.len() >= 2 && word[0] == b'\\' && matches!(word[1], b'%' | b'_' | b'z' | b'@');
    if (word.len() == 2 && word[0] == b'\\') || backslash_class {
        let word = [b"/\\", word].concat();
        return replace_byte(&escape_dollar_dot_tilde(&word), b'|', b"bar");
    }

    // '\+' --> '\\': every run of backslashes becomes exactly two.
    let mut w = Vec::with_capacity(word.len() + 8);
    let mut i = 0;
    while i < word.len() {
        if word[i] == b'\\' {
            while i < word.len() && word[i] == b'\\' {
                i += 1;
            }
            w.extend_from_slice(b"\\\\");
        } else {
            w.push(word[i]);
            i += 1;
        }
    }
    let w = replace_prefix(w, b"[", b"\\[");
    let w = replace_prefix(w, b":[", b":\\[");
    let w = replace_prefix(w, b"\\{", b"\\\\{");
    let w = replace_prefix(w, b"('", b"'");
    let w = replace_byte(&w, b'|', b"bar");
    let w = replace_byte(&w, b'"', b"quote");
    let w = escape_dollar_dot_tilde(&w);
    let w = replace_byte(&w, b'*', b".*");
    let w = replace_byte(&w, b'?', b".");

    // Raw control characters to caret notation, '^\' with an extra backslash.
    let w = map_bytes(&w, |b, out| {
        if (1..=31).contains(&b) {
            out.push(b'^');
            if b + 64 == b'\\' {
                out.extend_from_slice(b"\\\\");
            } else {
                out.push(b + 64);
            }
            true
        } else {
            false
        }
    });

    // '%^([^_])' --> 'CTRL-%1'.
    let mut out = Vec::with_capacity(w.len() + 16);
    let mut i = 0;
    while i < w.len() {
        if w[i] == b'^' && i + 1 < w.len() && w[i + 1] != b'_' {
            out.extend_from_slice(b"CTRL-");
            out.push(w[i + 1]);
            i += 2;
        } else {
            out.push(w[i]);
            i += 1;
        }
    }
    let w = out;

    // '([^_])CTRL%-' --> '%1_CTRL-'.
    let mut out = Vec::with_capacity(w.len() + 8);
    let mut i = 0;
    while i < w.len() {
        if w[i] != b'_' && w[i + 1..].starts_with(b"CTRL-") {
            out.push(w[i]);
            out.extend_from_slice(b"_CTRL-");
            i += 6;
        } else {
            out.push(w[i]);
            i += 1;
        }
    }
    let w = out;

    // '(CTRL%-[^{])([^-_\\])' --> '%1_%2'.
    let mut out = Vec::with_capacity(w.len() + 8);
    let mut i = 0;
    while i < w.len() {
        if w[i..].starts_with(b"CTRL-")
            && i + 6 < w.len()
            && w[i + 5] != b'{'
            && !matches!(w[i + 6], b'-' | b'_' | b'\\')
        {
            out.extend_from_slice(&w[i..i + 6]);
            out.push(b'_');
            out.push(w[i + 6]);
            i += 7;
        } else {
            out.push(w[i]);
            i += 1;
        }
    }
    let w = out;

    // Skip function arguments and punctuation after the closing quote or brace.
    let w = truncate_at(w, b"({");
    let w = truncate_at(w, b"([");
    let w = keep_delimited_prefix(w, b'\'', b'\'');
    let w = keep_delimited_prefix(w, b'{', b'}');

    // '.*`([^`]+)`.*' --> '%1': the last backticked run wins.
    let ticks: Vec<usize> = w
        .iter()
        .enumerate()
        .filter_map(|(i, &b)| (b == b'`').then_some(i))
        .collect();
    if let Some(pair) = ticks.windows(2).rev().find(|p| p[1] > p[0] + 1) {
        return w[pair[0] + 1..pair[1]].to_vec();
    }
    w
}

/// `trimmable_punct` from upstream `help.lua`.
fn trimmable(b: u8) -> bool {
    matches!(
        b,
        b'(' | b')'
            | b'<'
            | b'>'
            | b'['
            | b']'
            | b'{'
            | b'}'
            | b'`'
            | b'|'
            | b'"'
            | b','
            | b'\''
            | b' '
            | b'\t'
    )
}

/// `trim_tag(tag, offset)`; `None` when nothing changed or everything was trimmed.
fn trim_tag(tag: &[u8], offset: i64) -> Option<Vec<u8>> {
    if tag.is_empty() {
        return None;
    }
    if tag == b"|" {
        return Some(b"bar".to_vec());
    }
    if tag == b"\"" {
        return Some(b"quote".to_vec());
    }
    let len = tag.len() as i64;
    let at = |i: i64| tag[(i - 1) as usize];
    let mut s: i64 = 1;
    let mut e: i64 = len;
    if offset >= 0 && offset < len && trimmable(at(offset + 1)) {
        s = offset + 1;
        while s <= e && trimmable(at(s)) {
            s += 1;
        }
    } else if offset >= 0 && offset < len {
        let mut cursor = offset + 1;
        while cursor > s && !trimmable(at(cursor - 1)) {
            cursor -= 1;
        }
        s = cursor;
    } else {
        while s <= e && trimmable(at(s)) {
            s += 1;
        }
    }
    while e >= s && trimmable(at(e)) {
        e -= 1;
    }
    let mut i = s;
    while i <= e {
        if at(i) == b'(' && !(i < e && at(i + 1) == b')') {
            e = i - 1;
            break;
        }
        i += 1;
    }
    if (s == 1 && e == len) || s > e {
        return None;
    }
    Some(tag[(s - 1) as usize..e as usize].to_vec())
}

/// `trim_tag_dots(tag)`: `tag:match('^[^.]+%.(.+)$')`.
fn trim_tag_dots(tag: &[u8]) -> Option<Vec<u8>> {
    let dot = tag.iter().position(|&b| b == b'.')?;
    (dot > 0 && dot + 1 < tag.len()).then(|| tag[dot + 1..].to_vec())
}

fn lua_space(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
}

fn word_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn has_help_completion(subject: &[u8]) -> bool {
    let subject = String::from_utf8_lossy(subject).into_owned();
    matches!(
        api::call_function("getcompletion", vec![Object::Str(subject), Object::Str("help".into())]),
        Ok(Object::Array(items)) if !items.is_empty()
    )
}

/// `resolve_tag()` for `:help!` without an argument: the help subject at the cursor.
pub(crate) fn resolve_tag() -> Result<Option<Vec<u8>>, String> {
    let tag = match api::call_function("expand", vec![Object::Str("<cWORD>".into())])? {
        Object::Str(s) if !s.is_empty() => s.into_bytes(),
        _ => return Ok(None),
    };
    let line = match api::call("nvim_get_current_line", &[])? {
        Object::Str(s) => s.into_bytes(),
        _ => Vec::new(),
    };
    let col = int(&api::call_function("col", vec![Object::Str(".".into())])?);
    // 1-indexed access with Lua's empty result past either end.
    let byte = |i: i64| {
        usize::try_from(i - 1)
            .ok()
            .and_then(|j| line.get(j).copied())
    };
    let mut s = col;
    while s > 1 && !byte(s - 1).is_some_and(lua_space) {
        s -= 1;
    }
    let mut offset = col - s;

    if has_help_completion(&tag) {
        return Ok(Some(tag));
    }
    // '|(.+)|': greedy, so from the first '|' to the last one.
    if let (Some(first), Some(last)) = (
        tag.iter().position(|&b| b == b'|'),
        tag.iter().rposition(|&b| b == b'|'),
    ) && last > first + 1
    {
        let pipe_tag = &tag[first + 1..last];
        if has_help_completion(pipe_tag) {
            return Ok(Some(pipe_tag.to_vec()));
        }
    }
    let mut candidate = tag.clone();
    for _ in 0..10 {
        let Some(trimmed) = trim_tag(&candidate, offset) else {
            break;
        };
        candidate = trimmed;
        offset = -1;
        if has_help_completion(&candidate) {
            return Ok(Some(candidate));
        }
    }

    let (mut word_s, mut word_e) = (col, col);
    if !byte(col).is_some_and(word_char) {
        while word_s <= line.len() as i64 && !byte(word_s).is_some_and(word_char) {
            word_s += 1;
        }
        word_e = word_s;
    }
    while word_s > 1 && byte(word_s - 1).is_some_and(word_char) {
        word_s -= 1;
    }
    while word_e <= line.len() as i64 && byte(word_e).is_some_and(word_char) {
        word_e += 1;
    }
    word_e -= 1;
    // `line:sub(word_s, word_e)`, clamped like Lua.
    let from = word_s.max(1) as usize - 1;
    let to = (word_e.max(0) as usize).min(line.len());
    let cword = if from < to { &line[from..to] } else { &[][..] };
    if cword.len() > 1 && cword != tag.as_slice() && has_help_completion(cword) {
        return Ok(Some(cword.to_vec()));
    }

    for _ in 0..10 {
        let Some(trimmed) = trim_tag_dots(&candidate) else {
            break;
        };
        candidate = trimmed;
        if has_help_completion(&candidate) {
            return Ok(Some(candidate));
        }
    }
    Ok(Some(tag))
}

/// `vim.fs.basename(file)` on a POSIX path.
fn basename(file: &str) -> &str {
    if file.ends_with('/') {
        return "";
    }
    file.rsplit('/').next().unwrap_or(file)
}

/// `vim.fs.normalize(vim.fs.abspath(path))` on a POSIX path.
fn normalize_abs(path: &str) -> String {
    // `expand_home`: a leading `~` becomes the home directory, whatever follows it.
    let mut path = match path.strip_prefix('~') {
        Some(rest) => {
            let home = std::env::var("HOME").unwrap_or_else(|_| "~".into());
            format!("{}{rest}", home.strip_suffix('/').unwrap_or(&home))
        }
        None => path.to_owned(),
    };
    if !path.starts_with('/') {
        let cwd = std::env::current_dir()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        path = if path == "." {
            cwd
        } else {
            format!("{}/{path}", cwd.trim_end_matches('/'))
        };
    }
    // Expand `$VAR` when set, as `normalize` does with `expand_env`.
    let mut expanded = String::with_capacity(path.len());
    let mut rest = path.as_str();
    while let Some(at) = rest.find('$') {
        expanded.push_str(&rest[..at]);
        let name_len = rest[at + 1..].bytes().take_while(|&b| word_char(b)).count();
        let name = &rest[at + 1..at + 1 + name_len];
        let value = if name_len > 0 {
            std::env::var(name).ok()
        } else {
            None
        };
        expanded.push_str(value.as_deref().unwrap_or(&rest[at..at + 1 + name_len]));
        rest = &rest[at + 1 + name_len..];
    }
    expanded.push_str(rest);
    let double_slash = expanded.starts_with("//") && !expanded.starts_with("///");
    let mut parts: Vec<&str> = Vec::new();
    for part in expanded.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    format!(
        "{}/{}",
        if double_slash { "/" } else { "" },
        parts.join("/")
    )
}

/// `vim.fs.relpath(base, target) ~= nil`.
fn is_under(base: &str, target: &str) -> bool {
    let base = normalize_abs(base);
    let target = normalize_abs(target);
    if base == target {
        return true;
    }
    let base = if base == "/" { base } else { base + "/" };
    target.starts_with(&base)
}

fn display_width(text: &str) -> i64 {
    api::call_function("strdisplaywidth", vec![Object::Str(text.to_owned())])
        .map(|v| int(&v))
        .unwrap_or(0)
}

/// `^%*([^*]+)%*%s*(.*)$` on the first line of a help file.
fn parse_tagline(line: &str) -> Option<(&str, &str)> {
    let rest = line.strip_prefix('*')?;
    let end = rest.find('*')?;
    if end == 0 {
        return None;
    }
    let desc = rest[end + 1..].trim_start_matches(|c: char| c.is_ascii() && lua_space(c as u8));
    Some((&rest[..end], desc))
}

/// `local_additions()`: list plugin help files under `*local-additions*` in `help.txt`.
pub(crate) fn local_additions() -> Result<(), String> {
    let buf = api::current_buf();
    let name = match api::call("nvim_buf_get_name", &[Object::Int(buf)])? {
        Object::Str(s) => s,
        _ => String::new(),
    };
    let bufname = basename(&name);
    let lang = bufname
        .strip_prefix("help.")
        .and_then(|r| r.strip_suffix('x'))
        .filter(|l| l.len() == 2 && l.bytes().all(|b| b.is_ascii_alphabetic()));
    if bufname != "help.txt" && lang.is_none() {
        return Ok(());
    }

    let pattern = match lang {
        Some(lang) => format!("doc/*.{{txt,{lang}x}}"),
        None => "doc/*.txt".to_owned(),
    };
    let runtime = match api::call_function("getenv", vec![Object::Str("VIMRUNTIME".into())])? {
        Object::Str(s) => s,
        _ => return Err("relpath: base: expected string, got nil".into()),
    };
    let mut plugins: BTreeMap<String, String> = BTreeMap::new();
    if let Object::Array(paths) = api::call(
        "nvim_get_runtime_file",
        &[Object::Str(pattern), Object::Bool(true)],
    )? {
        for path in paths {
            let Object::Str(docpath) = path else { continue };
            if is_under(&runtime, &docpath) {
                continue;
            }
            let file = basename(&docpath);
            let plugname = file[..file.len().saturating_sub(4)].to_owned();
            if plugins.get(&plugname).is_none_or(|p| p.ends_with(".txt")) {
                plugins.insert(plugname, docpath);
            }
        }
    }

    let textwidth = int(&api::buf_option(buf, "textwidth")?).max(78);
    let mut lines = Vec::new();
    for path in plugins.values() {
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        let first = bytes.split(|&b| b == b'\n').next().unwrap_or(&[]);
        let tagline = String::from_utf8_lossy(first);
        let Some((plugname, desc)) = parse_tagline(&tagline) else {
            continue;
        };
        let plug_width = display_width(plugname);
        let concealed = desc.bytes().filter(|&b| b == b'|').count() as i64;
        let desc_width = display_width(desc) - concealed;
        let spaces = (textwidth - desc_width - plug_width - 2).max(1) as usize;
        lines.push(Object::Str(format!(
            "|{plugname}|{}{desc}",
            " ".repeat(spaces)
        )));
    }

    let buf_lines = api::buf_lines(buf, 0, -1)?;
    let Some(linenr) = buf_lines
        .iter()
        .position(|l| l.contains("*local-additions*"))
        .map(|i| i as i64 + 1)
    else {
        return Ok(());
    };
    let modifiable = api::buf_option(buf, "modifiable")?;
    let readonly = api::buf_option(buf, "readonly")?;
    api::set_buf_option(buf, "modifiable", Object::Bool(true))?;
    api::set_buf_option(buf, "readonly", Object::Bool(false))?;
    let result = api::call(
        "nvim_buf_set_lines",
        &[
            Object::Int(buf),
            Object::Int(linenr),
            Object::Int(linenr),
            Object::Bool(true),
            Object::Array(lines),
        ],
    );
    api::set_buf_option(buf, "modifiable", modifiable)?;
    api::set_buf_option(buf, "readonly", readonly)?;
    result.map(drop)
}

#[cfg(test)]
#[path = "native_tests.rs"]
mod tests;
