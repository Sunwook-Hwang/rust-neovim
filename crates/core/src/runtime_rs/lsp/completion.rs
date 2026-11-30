//! Completion results -> `complete-items`: `_convert_results` and
//! `_lsp_to_complete_items` in `completion.lua`.
//!
//! The editor supplies the matcher and highlight groups. Keyword tests use Vim’s default.

use super::OffsetEncoding;
use super::json::{Json, JsonMap};
use super::position::{byte_index_lax, utf_ptr2char};
use super::sync::lua_sub;

/// The 'ignorecase' / 'smartcase' options at request time.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct MatchOptions {
    pub(crate) ignorecase: bool,
    pub(crate) smartcase: bool,
    pub(crate) fuzzy_score: Option<FuzzyScore>,
    pub(crate) nosort: bool,
    pub(crate) custom_comparator: bool,
}

type FuzzyScore = fn(&[u8], &[u8]) -> Option<i64>;

/// One `complete-items` entry. `icase`, `dup` and `empty` are always 1.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CompleteItem {
    pub(crate) word: Vec<u8>,
    pub(crate) abbr: String,
    pub(crate) kind: Option<String>,
    pub(crate) menu: String,
    pub(crate) info: String,
    pub(crate) abbr_hlgroup: &'static str,
    pub(crate) kind_hlgroup: Option<String>,
    /// `user_data.nvim.lsp.completion_item`: the item with list defaults applied.
    pub(crate) completion_item: Json,
    pub(crate) client_id: Option<i64>,
    pub(crate) fuzzy_score: Option<i64>,
}

const KINDS: [&str; 25] = [
    "Text",
    "Method",
    "Function",
    "Constructor",
    "Field",
    "Variable",
    "Class",
    "Interface",
    "Module",
    "Property",
    "Unit",
    "Value",
    "Enum",
    "Keyword",
    "Snippet",
    "Color",
    "File",
    "Reference",
    "Folder",
    "EnumMember",
    "Constant",
    "Struct",
    "Event",
    "Operator",
    "TypeParameter",
];
const KIND_COLOR: i64 = 16;
const INSERT_TEXT_FORMAT_SNIPPET: i64 = 2;
const COMPLETION_TAG_DEPRECATED: i64 = 1;

/// A field as Lua sees it after `vim.json.decode` with `luanil`: null is absent.
fn get<'a>(value: &'a Json, key: &str) -> Option<&'a Json> {
    value.get(key).filter(|v| !v.is_null())
}

fn truthy(value: Option<&Json>) -> bool {
    !matches!(value, None | Some(Json::Bool(false)))
}

fn get_str<'a>(value: &'a Json, key: &str) -> Option<&'a str> {
    get(value, key).and_then(Json::as_str)
}

fn get_int(value: &Json, key: &str) -> Option<i64> {
    match get(value, key)? {
        Json::Int(n) => Some(*n),
        Json::Float(f) if f.fract() == 0.0 => Some(*f as i64),
        _ => None,
    }
}

/// `t[key] = value` on a Lua table; `None` removes the key.
fn set(map: &mut JsonMap, key: &str, value: Option<Json>) {
    let pos = map.iter().position(|(k, _)| k == key);
    match (pos, value) {
        (Some(i), Some(v)) => map[i].1 = v,
        (Some(i), None) => {
            map.remove(i);
        }
        (None, Some(v)) => map.push((key.to_owned(), v)),
        (None, None) => {}
    }
}

fn apply_defaults(item: &mut Json, defaults: Option<&Json>) {
    fn field<'a>(m: &'a JsonMap, k: &str) -> Option<&'a Json> {
        m.iter().find(|(key, _)| key == k).map(|(_, v)| v)
    }
    let Some(defaults) = defaults else { return };
    let Json::Object(map) = item else { return };
    let has = |m: &JsonMap, k: &str| m.iter().any(|(key, v)| key == k && truthy(Some(v)));
    for key in ["insertTextFormat", "insertTextMode", "data"] {
        if !truthy(field(map, key).filter(|v| !v.is_null())) {
            set(map, key, get(defaults, key).cloned());
        }
    }
    let Some(edit_range) = get(defaults, "editRange").filter(|v| truthy(Some(v))) else {
        return;
    };
    let mut text_edit = match map
        .iter_mut()
        .find(|(key, _)| key == "textEdit")
        .map(|(_, v)| std::mem::replace(v, Json::Null))
    {
        Some(Json::Object(m)) => m,
        _ => JsonMap::new(),
    };
    if !has(&text_edit, "newText") {
        let new_text = ["textEditText", "insertText", "label"]
            .iter()
            .find_map(|k| field(map, k).filter(|v| !v.is_null() && truthy(Some(v))));
        set(&mut text_edit, "newText", new_text.cloned());
    }
    if truthy(get(edit_range, "start")) {
        if !has(&text_edit, "range") {
            set(&mut text_edit, "range", Some(edit_range.clone()));
        }
    } else if truthy(get(edit_range, "insert")) {
        set(&mut text_edit, "insert", get(edit_range, "insert").cloned());
        set(
            &mut text_edit,
            "replace",
            get(edit_range, "replace").cloned(),
        );
    }
    set(map, "textEdit", Some(Json::Object(text_edit)));
}

/// `get_items`: list items with defaults applied in place, or the bare item array.
fn get_items(result: Json) -> Vec<Json> {
    let mut map = match result {
        Json::Array(items) => return items,
        Json::Object(map) => map,
        _ => return Vec::new(),
    };
    let items = map
        .iter_mut()
        .find(|(key, _)| key == "items")
        .map(|(_, v)| std::mem::replace(v, Json::Null));
    let Some(Json::Array(mut items)) = items else {
        return Vec::new();
    };
    let defaults = map
        .iter()
        .find(|(key, _)| key == "itemDefaults")
        .map(|(_, v)| v)
        .filter(|v| !v.is_null());
    for item in &mut items {
        apply_defaults(item, defaults);
    }
    items
}

fn get_doc(item: &Json) -> String {
    match get(item, "documentation") {
        Some(Json::Str(s)) => s.clone(),
        Some(doc) => get_str(doc, "value").unwrap_or_default().to_owned(),
        None => String::new(),
    }
}

fn match_item_by_value(value: &[u8], prefix: &[u8], opts: MatchOptions) -> (bool, Option<i64>) {
    if prefix.is_empty() {
        return (true, None);
    }
    if let Some(matcher) = opts.fuzzy_score {
        let score = matcher(value, prefix);
        return (score.is_some(), score);
    }
    let matches =
        if opts.ignorecase && (!opts.smartcase || !prefix.iter().any(u8::is_ascii_uppercase)) {
            value
                .get(..prefix.len())
                .is_some_and(|v| v.eq_ignore_ascii_case(prefix))
        } else {
            value.starts_with(prefix)
        };
    (matches, None)
}

/// Default 'iskeyword' (`@,48-57,_,192-255`) for code points below 0x100.
fn latin1_keyword(c: i32) -> bool {
    matches!(c, 0x30..=0x39 | 0x41..=0x5A | 0x5F | 0x61..=0x7A | 0xB5 | 0xC0..=0xFF)
}

/// `vim_iswordp_buf` at `s[i]` with the default 'iskeyword'.
fn is_word_at(s: &[u8], i: usize) -> bool {
    let c = utf_ptr2char(s, i);
    if c < 0x100 {
        return latin1_keyword(c);
    }
    // SAFETY: `c >= 0x100`, so the chartab pointer is never read; the
    // property callback is the crate's pure utf8proc table lookup.
    unsafe {
        crate::unicode::reovim_utf_class(
            c,
            std::ptr::null(),
            crate::value::mbyte::retired::reovim_unicode_property,
        ) >= 2
    }
}

/// Byte length of the grapheme cluster at `s[i]`, as the regex engine steps.
fn cluster_len(s: &[u8], i: usize) -> usize {
    // SAFETY: the pointer and bound describe the live slice `s[i..]`.
    let len = unsafe {
        crate::grapheme::reovim_cluster_len(
            s.as_ptr().add(i),
            i32::try_from(s.len() - i).unwrap_or(i32::MAX),
            true,
            crate::grapheme::utf8proc_grapheme_break_stateful,
            false,
        )
    };
    usize::try_from(len).unwrap_or(1).max(1)
}

/// `vim.fn.matchstr(text, '\k*')`.
fn keyword_prefix(text: &[u8]) -> &[u8] {
    let mut i = 0;
    while i < text.len() && text[i] != 0 && is_word_at(text, i) {
        i += cluster_len(text, i);
    }
    &text[..i.min(text.len())]
}

fn label(item: &Json) -> &str {
    get_str(item, "label").unwrap_or_default()
}

fn get_completion_word(item: &Json, prefix: &[u8], opts: MatchOptions) -> Vec<u8> {
    let insert_text = get(item, "insertText");
    let text_edit = get(item, "textEdit");
    let filter_text = get_str(item, "filterText");
    let non_empty = |v: Option<&Json>| truthy(v) && v.and_then(Json::as_str) != Some("");
    if get_int(item, "insertTextFormat") == Some(INSERT_TEXT_FORMAT_SNIPPET) {
        if !(truthy(text_edit) || non_empty(insert_text)) {
            return label(item).as_bytes().to_vec();
        }
        let source = if truthy(insert_text) {
            insert_text.and_then(Json::as_str)
        } else {
            text_edit.and_then(|e| get_str(e, "newText"))
        };
        let text = snippet::to_text(source.unwrap_or_default().as_bytes());
        let label = label(item).as_bytes();
        let word = if text.len() < label.len() {
            keyword_prefix(&text).to_vec()
        } else if let Some(filter) = filter_text.filter(|_| keyword_prefix(label).is_empty()) {
            filter.as_bytes().to_vec()
        } else {
            label.to_vec()
        };
        return match filter_text {
            Some(filter) if !match_item_by_value(&word, prefix, opts).0 => {
                filter.as_bytes().to_vec()
            }
            _ => word,
        };
    }
    if let Some(edit) = text_edit.filter(|v| truthy(Some(v))) {
        let word = get_str(edit, "newText").unwrap_or_default();
        let word = word.replace("\r\n", "\n").replace('\r', "\n");
        return word
            .split('\n')
            .next()
            .unwrap_or_default()
            .as_bytes()
            .to_vec();
    }
    if non_empty(insert_text) {
        return insert_text
            .and_then(Json::as_str)
            .unwrap_or_default()
            .as_bytes()
            .to_vec();
    }
    label(item).as_bytes().to_vec()
}

/// The first match of `rgb%((%d+)%s*,?%s*(%d+)%s*,?%s*(%d+)%)`, with Lua's
/// backtracking order, as (r, g, b).
fn match_rgb(doc: &[u8]) -> Option<[&[u8]; 3]> {
    fn run(s: &[u8], i: usize, pred: fn(&u8) -> bool) -> usize {
        s[i..].iter().take_while(|b| pred(b)).count()
    }
    fn is_space(b: &u8) -> bool {
        matches!(b, b' ' | b'\t' | b'\n' | 0x0B | 0x0C | b'\r')
    }
    // Matches `(%d+)%s*,?%s*` then the rest; returns the captures on success.
    fn field<'a>(s: &'a [u8], i: usize, left: usize, caps: &mut Vec<&'a [u8]>) -> bool {
        let digits = run(s, i, u8::is_ascii_digit);
        for n in (1..=digits).rev() {
            caps.push(&s[i..i + n]);
            let after = i + n;
            if left == 1 {
                if s.get(after) == Some(&b')') {
                    return true;
                }
            } else {
                for s1 in (0..=run(s, after, is_space)).rev() {
                    let at = after + s1;
                    let commas: &[usize] = if s.get(at) == Some(&b',') {
                        &[1, 0]
                    } else {
                        &[0]
                    };
                    for &c in commas {
                        for s2 in (0..=run(s, at + c, is_space)).rev() {
                            if field(s, at + c + s2, left - 1, caps) {
                                return true;
                            }
                        }
                    }
                }
            }
            caps.pop();
        }
        false
    }
    (0..doc.len()).find_map(|start| {
        if !doc[start..].starts_with(b"rgb(") {
            return None;
        }
        let mut caps = Vec::new();
        field(doc, start + 4, 3, &mut caps).then(|| [caps[0], caps[1], caps[2]])
    })
}

/// `generate_kind`: the kind text and, for colors, the highlight group.
fn generate_kind(item: &Json) -> (Option<String>, Option<String>) {
    let kind = get_int(item, "kind");
    let Some(name) = kind
        .and_then(|k| usize::try_from(k - 1).ok())
        .and_then(|i| KINDS.get(i))
    else {
        return (Some("Unknown".into()), None);
    };
    if kind != Some(KIND_COLOR) {
        return ((*name).to_owned().into(), None);
    }
    let doc = get_doc(item);
    let doc = doc.as_bytes();
    let hex = if let Some(rgb) = match_rgb(doc) {
        let mut hex = String::new();
        for part in rgb {
            let Ok(n) = std::str::from_utf8(part).unwrap().parse::<u64>() else {
                return (None, None);
            };
            hex.push_str(&format!("{n:02x}"));
        }
        hex
    } else {
        // `doc:match('#?([%da-fA-F]+)')`: the first hex-digit run.
        let Some(start) = doc.iter().position(u8::is_ascii_hexdigit) else {
            return (None, None);
        };
        let len = doc[start..]
            .iter()
            .take_while(|b| b.is_ascii_hexdigit())
            .count();
        String::from_utf8(doc[start..start + len].to_vec()).unwrap()
    };
    let hex = if hex.len() == 3 {
        hex.chars().flat_map(|c| [c, c]).collect()
    } else {
        hex
    };
    if hex.len() != 6 {
        return (None, None);
    }
    let hex = hex.to_ascii_lowercase();
    (Some("■".into()), Some(format!("@lsp.color.{hex}")))
}

/// Where the server's edits start, for prefixing words with skipped text.
#[derive(Clone, Copy, Debug)]
pub(crate) struct WordContext<'a> {
    pub(crate) server_start_boundary: usize,
    pub(crate) line: &'a [u8],
    pub(crate) lnum: i64,
    pub(crate) encoding: OffsetEncoding,
}

/// The start character of `item.textEdit` when it starts on `lnum`.
fn edit_start_char(item: &Json, lnum: i64) -> Option<i64> {
    let edit = get(item, "textEdit").filter(|v| truthy(Some(v)))?;
    let start_on = |key: &str| {
        let start = get(get(edit, key)?, "start")?;
        (get_int(start, "line")? == lnum).then(|| get_int(start, "character"))?
    };
    if truthy(get(edit, "range"))
        && let Some(c) = start_on("range")
    {
        return Some(c);
    }
    if truthy(get(edit, "insert")) {
        return start_on("insert");
    }
    None
}

/// `vim.lsp.completion._lsp_to_complete_items`.
fn lsp_to_complete_items(
    items: Vec<Json>,
    is_incomplete: bool,
    prefix: &[u8],
    client_id: Option<i64>,
    context: Option<WordContext<'_>>,
    opts: MatchOptions,
) -> Vec<CompleteItem> {
    let filter = prefix.iter().any(u8::is_ascii_alphanumeric);
    let matches = |item: &Json| {
        if !filter {
            return (true, None);
        }
        if let Some(filter_text) = get(item, "filterText") {
            return match_item_by_value(
                filter_text.as_str().unwrap_or_default().as_bytes(),
                prefix,
                opts,
            );
        }
        if get(item, "textEdit").is_some_and(|e| truthy(Some(e)) && !truthy(get(e, "newText"))) {
            return (true, None);
        }
        match_item_by_value(label(item).as_bytes(), prefix, opts)
    };

    let mut candidates = Vec::new();
    for item in items {
        let (matched, fuzzy_score) = matches(&item);
        if !matched {
            continue;
        }
        let mut word = get_completion_word(&item, prefix, opts);
        if let Some(ctx) = context
            && let Some(start_char) = edit_start_char(&item, ctx.lnum)
        {
            let start_byte = byte_index_lax(
                ctx.line,
                ctx.encoding,
                usize::try_from(start_char).unwrap_or(0),
            );
            if start_byte > ctx.server_start_boundary {
                let missing = lua_sub(
                    ctx.line,
                    ctx.server_start_boundary as i64 + 1,
                    start_byte as i64,
                );
                word.splice(0..0, missing.iter().copied());
            }
        }
        let deprecated = truthy(get(&item, "deprecated"))
            || get(&item, "tags")
                .and_then(Json::as_array)
                .is_some_and(|tags| {
                    tags.iter()
                        .any(|t| matches!(t, Json::Int(COMPLETION_TAG_DEPRECATED)))
                });
        let (kind, kind_hlgroup) = generate_kind(&item);
        let label_details = get(&item, "labelDetails");
        let detail = label_details
            .and_then(|d| get_str(d, "detail"))
            .unwrap_or_default();
        let menu = label_details
            .and_then(|d| get_str(d, "description"))
            .or_else(|| get_str(&item, "detail"))
            .unwrap_or_default();
        candidates.push(CompleteItem {
            word,
            abbr: format!("{}{detail}", label(&item)),
            kind,
            menu: menu.to_owned(),
            info: get_doc(&item),
            abbr_hlgroup: if deprecated {
                "DiagnosticDeprecated"
            } else {
                ""
            },
            kind_hlgroup,
            completion_item: item,
            client_id,
            fuzzy_score,
        });
    }

    fn sort_key(candidate: &CompleteItem) -> &str {
        get_str(&candidate.completion_item, "sortText")
            .unwrap_or_else(|| label(&candidate.completion_item))
    }
    let fuzzy_sort =
        opts.fuzzy_score.is_some() && !opts.nosort && !is_incomplete && !prefix.is_empty();
    if !opts.custom_comparator {
        lua_sort(&mut candidates, &|a, b| {
            let a_score = a.fuzzy_score.unwrap_or_default();
            let b_score = b.fuzzy_score.unwrap_or_default();
            if fuzzy_sort && a_score != b_score {
                return a_score > b_score;
            }
            sort_key(a) < sort_key(b)
        });
    }
    candidates
}

/// `vim.lsp.completion._convert_results`: the complete-items and the server
/// start boundary to remember for the next request.
#[allow(clippy::too_many_arguments)]
pub(crate) fn convert_results(
    line: &[u8],
    lnum: i64,
    cursor_col: usize,
    client_id: Option<i64>,
    client_start_boundary: usize,
    server_start_boundary: Option<usize>,
    result: Json,
    encoding: OffsetEncoding,
    opts: MatchOptions,
) -> (Vec<CompleteItem>, Option<usize>) {
    let is_incomplete = truthy(get(&result, "isIncomplete"));
    let items = get_items(result);
    let min_start_char = items
        .iter()
        .filter_map(|item| edit_start_char(item, lnum))
        .min();
    let curstartbyte =
        min_start_char.map(|c| byte_index_lax(line, encoding, usize::try_from(c).unwrap_or(0)));
    let server_start_boundary = match (server_start_boundary, curstartbyte) {
        (None, cur) => cur,
        (Some(server), Some(cur)) if cur != server => Some(client_start_boundary),
        (server, _) => server,
    };
    let start = server_start_boundary.unwrap_or(client_start_boundary);
    let prefix = lua_sub(line, start as i64 + 1, cursor_col as i64);
    let context = server_start_boundary.map(|boundary| WordContext {
        server_start_boundary: boundary,
        line,
        lnum,
        encoding,
    });
    let matches = lsp_to_complete_items(items, is_incomplete, prefix, client_id, context, opts);
    (matches, server_start_boundary)
}

/// LuaJIT's `table.sort` (Lua 5.1 `auxsort`), so ties land where upstream puts them.
pub(crate) fn lua_sort<T>(a: &mut [T], lt: &impl Fn(&T, &T) -> bool) {
    if a.len() > 1 {
        auxsort(a, lt, 1, a.len());
    }
}

fn auxsort<T>(a: &mut [T], lt: &impl Fn(&T, &T) -> bool, mut l: usize, mut u: usize) {
    // l, u, i, j are 1-based like the C.
    while l < u {
        if lt(&a[u - 1], &a[l - 1]) {
            a.swap(l - 1, u - 1);
        }
        if u - l == 1 {
            break;
        }
        let mut i = (l + u) / 2;
        if lt(&a[i - 1], &a[l - 1]) {
            a.swap(i - 1, l - 1);
        } else if lt(&a[u - 1], &a[i - 1]) {
            a.swap(i - 1, u - 1);
        }
        if u - l == 2 {
            break;
        }
        // The pivot moves to u-1 and stays there until the partition ends.
        a.swap(i - 1, u - 2);
        let pivot = u - 1;
        i = l;
        let mut j = u - 1;
        loop {
            i += 1;
            while lt(&a[i - 1], &a[pivot - 1]) {
                i += 1;
            }
            j -= 1;
            while lt(&a[pivot - 1], &a[j - 1]) {
                j -= 1;
            }
            if j < i {
                break;
            }
            a.swap(i - 1, j - 1);
        }
        a.swap(u - 2, i - 1);
        if i - l < u - i {
            let (lo, hi) = (l, i - 1);
            l = i + 1;
            auxsort(a, lt, lo, hi);
        } else {
            let (lo, hi) = (i + 1, u);
            u = i - 1;
            auxsort(a, lt, lo, hi);
        }
    }
}

mod snippet {
    //! `tostring(vim.lsp._snippet_grammar.parse(input))`, or the input when
    //! parsing fails (`parse_snippet` in `completion.lua`). Only the text a
    //! node prints is kept: tabstops and variables print nothing, a
    //! placeholder prints its value, a choice its first option.

    const ESCAPABLE: &[u8] = b"$}\\";
    const CHOICE_ESCAPABLE: &[u8] = b"$}\\,|";

    type Parsed = Option<(usize, Vec<u8>)>;

    pub(super) fn to_text(input: &[u8]) -> Vec<u8> {
        snippet(input).unwrap_or_else(|| input.to_vec())
    }

    /// `special:find(c)` with `c` as a one-character Lua pattern: `None`
    /// where the pattern is malformed and Lua raises.
    fn lua_find_char(special: &[u8], c: u8) -> Option<bool> {
        match c {
            b'.' | b'^' | b'$' => Some(true),
            b'(' | b')' | b'%' | b'[' => None,
            _ => Some(special.contains(&c)),
        }
    }

    /// `escape_text(special)`: `\c` becomes `c` when `c` is special.
    fn unescape(text: &[u8], special: &[u8]) -> Option<Vec<u8>> {
        let mut out = Vec::with_capacity(text.len());
        let mut i = 0;
        while i < text.len() {
            if text[i] == b'\\' && i + 1 < text.len() {
                let c = text[i + 1];
                if !lua_find_char(special, c)? {
                    out.push(b'\\');
                }
                out.push(c);
                i += 2;
            } else {
                out.push(text[i]);
                i += 1;
            }
        }
        Some(out)
    }

    /// `text(escape, stop) ^ min`: the end of the greedy run.
    fn text_run(s: &[u8], mut i: usize, escape: &[u8], stop: &[u8], min: usize) -> Option<usize> {
        let mut count = 0;
        loop {
            if s.get(i) == Some(&b'\\') && s.get(i + 1).is_some_and(|c| escape.contains(c)) {
                i += 2;
            } else if s.get(i).is_some_and(|c| !stop.contains(c)) {
                i += 1;
            } else {
                break;
            }
            count += 1;
        }
        (count >= min).then_some(i)
    }

    fn lit(s: &[u8], i: usize, c: u8) -> Option<usize> {
        (s.get(i) == Some(&c)).then_some(i + 1)
    }

    fn word(s: &[u8], i: usize, w: &[u8]) -> Option<usize> {
        s[i.min(s.len())..].starts_with(w).then_some(i + w.len())
    }

    fn int(s: &[u8], i: usize) -> Option<usize> {
        let n = s[i.min(s.len())..]
            .iter()
            .take_while(|c| c.is_ascii_digit())
            .count();
        (n > 0).then_some(i + n)
    }

    fn var(s: &[u8], i: usize) -> Option<usize> {
        let first = *s.get(i)?;
        if !(first == b'_' || first.is_ascii_alphabetic()) {
            return None;
        }
        let n = s[i + 1..]
            .iter()
            .take_while(|c| **c == b'_' || c.is_ascii_alphanumeric())
            .count();
        Some(i + 1 + n)
    }

    fn snippet(s: &[u8]) -> Option<Vec<u8>> {
        let mut i = 0;
        let mut out = Vec::new();
        let mut children = 0;
        loop {
            if let Some((end, text)) = any(s, i) {
                out.extend(text);
                i = end;
            } else if let Some(end) = text_run(s, i, ESCAPABLE, b"$", 1) {
                out.extend(unescape(&s[i..end], ESCAPABLE)?);
                i = end;
            } else {
                break;
            }
            children += 1;
        }
        (children > 0 && i == s.len()).then_some(out)
    }

    fn any(s: &[u8], i: usize) -> Parsed {
        placeholder(s, i)
            .or_else(|| tabstop(s, i))
            .or_else(|| choice(s, i))
            .or_else(|| variable(s, i))
    }

    fn braced_text(s: &[u8], i: usize) -> (usize, Vec<u8>) {
        let end = text_run(s, i, ESCAPABLE, ESCAPABLE, 0).unwrap_or(i);
        let text = unescape(&s[i..end], ESCAPABLE).unwrap_or_default();
        (end, text)
    }

    fn any_or_text(s: &[u8], i: usize) -> (usize, Vec<u8>) {
        any(s, i).unwrap_or_else(|| braced_text(s, i))
    }

    fn tabstop(s: &[u8], i: usize) -> Parsed {
        let i = lit(s, i, b'$')?;
        let end = int(s, i).or_else(|| lit(s, int(s, lit(s, i, b'{')?)?, b'}'))?;
        Some((end, Vec::new()))
    }

    fn placeholder(s: &[u8], i: usize) -> Parsed {
        let i = lit(s, int(s, lit(s, lit(s, i, b'$')?, b'{')?)?, b':')?;
        let (i, value) = any_or_text(s, i);
        Some((lit(s, i, b'}')?, value))
    }

    fn choice_text(s: &[u8], i: usize) -> Option<(usize, Vec<u8>)> {
        let end = text_run(s, i, CHOICE_ESCAPABLE, CHOICE_ESCAPABLE, 1)?;
        Some((
            end,
            unescape(&s[i..end], CHOICE_ESCAPABLE).unwrap_or_default(),
        ))
    }

    fn choice(s: &[u8], i: usize) -> Parsed {
        let i = lit(s, int(s, lit(s, lit(s, i, b'$')?, b'{')?)?, b'|')?;
        let (mut i, first) = choice_text(s, i)?;
        while let Some((end, _)) = lit(s, i, b',').and_then(|j| choice_text(s, j)) {
            i = end;
        }
        Some((lit(s, lit(s, i, b'|')?, b'}')?, first))
    }

    fn variable(s: &[u8], i: usize) -> Parsed {
        let i = lit(s, i, b'$')?;
        if let Some(end) = var(s, i) {
            return Some((end, Vec::new()));
        }
        let i = var(s, lit(s, i, b'{')?)?;
        let end = lit(s, i, b'}')
            .or_else(|| {
                let (j, _) = any_or_text(s, lit(s, i, b':')?);
                lit(s, j, b'}')
            })
            .or_else(|| {
                let j = text_run(s, lit(s, i, b'/')?, b"/", b"/", 1)?;
                let mut j = lit(s, j, b'/')?;
                let mut parts = 0;
                while let Some(end) =
                    format(s, j).or_else(|| text_run(s, j, ESCAPABLE, b"$}\\/", 1))
                {
                    j = end;
                    parts += 1;
                }
                if parts == 0 {
                    return None;
                }
                let j = lit(s, j, b'/')?;
                let options = s[j..]
                    .iter()
                    .take_while(|c| b"dgimsuvy".contains(c))
                    .count();
                lit(s, j + options, b'}')
            })?;
        Some((end, Vec::new()))
    }

    fn format(s: &[u8], i: usize) -> Option<usize> {
        let i = lit(s, i, b'$')?;
        if let Some(end) = int(s, i) {
            return Some(end);
        }
        let i = int(s, lit(s, i, b'{')?)?;
        if let Some(end) = lit(s, i, b'}') {
            return Some(end);
        }
        let i = lit(s, i, b':')?;
        let braced = |j: usize| lit(s, braced_text(s, j).0, b'}');
        (|| {
            let j = lit(s, i, b'/')?;
            let j = word(s, j, b"upcase")
                .or_else(|| word(s, j, b"downcase"))
                .or_else(|| word(s, j, b"capitalize"))?;
            lit(s, j, b'}')
        })()
        .or_else(|| braced(lit(s, i, b'+')?))
        .or_else(|| {
            let j = text_run(s, lit(s, i, b'?')?, ESCAPABLE, b"$}\\:", 1)?;
            braced(lit(s, j, b':')?)
        })
        .or_else(|| braced(lit(s, i, b'-')?))
        .or_else(|| braced(i))
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn prints_like_upstream_tostring() {
            for (input, want) in [
                ("foo(${1:x}, $2)$0", "foo(x, )"),
                ("${1|a,b|}", "a"),
                ("$TM_FILENAME ${2:${3:deep}}", " deep"),
                ("a\\$b", "a$b"),
                ("cost $ 5", "cost $ 5"),
                ("${1:a$2}", "${1:a$2}"),
            ] {
                assert_eq!(super::to_text(input.as_bytes()), want.as_bytes(), "{input}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::position::golden::{bytes, encoding, field, int, load, same};
    use super::*;

    fn item_json(item: &CompleteItem) -> Json {
        let obj = |pairs: Vec<(&str, Json)>| {
            Json::Object(pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
        };
        let opt = |v: &Option<String>| v.clone().map_or(Json::Null, Json::Str);
        obj(vec![
            ("abbr", Json::Str(item.abbr.clone())),
            ("kind", opt(&item.kind)),
            ("menu", Json::Str(item.menu.clone())),
            ("info", Json::Str(item.info.clone())),
            ("icase", Json::Int(1)),
            ("dup", Json::Int(1)),
            ("empty", Json::Int(1)),
            ("abbr_hlgroup", Json::Str(item.abbr_hlgroup.to_owned())),
            ("kind_hlgroup", opt(&item.kind_hlgroup)),
            (
                "user_data",
                obj(vec![(
                    "nvim",
                    obj(vec![(
                        "lsp",
                        obj(vec![
                            ("completion_item", item.completion_item.clone()),
                            ("client_id", item.client_id.map_or(Json::Null, Json::Int)),
                        ]),
                    )]),
                )]),
            ),
        ])
    }

    fn utf8(cp: u32) -> Vec<u8> {
        // Surrogates included: Vim decodes ED A0 80 as U+D800.
        let mut out = Vec::new();
        match cp {
            0..=0x7F => out.push(cp as u8),
            0x80..=0x7FF => out.extend([0xC0 | (cp >> 6) as u8, 0x80 | (cp & 0x3F) as u8]),
            0x800..=0xFFFF => out.extend([
                0xE0 | (cp >> 12) as u8,
                0x80 | ((cp >> 6) & 0x3F) as u8,
                0x80 | (cp & 0x3F) as u8,
            ]),
            _ => out.extend([
                0xF0 | (cp >> 18) as u8,
                0x80 | ((cp >> 12) & 0x3F) as u8,
                0x80 | ((cp >> 6) & 0x3F) as u8,
                0x80 | (cp & 0x3F) as u8,
            ]),
        }
        out
    }

    #[test]
    fn keyword_class_matches_upstream_iskeyword() {
        let golden = load(include_str!(
            "../../../../../tests/lsp_rs/goldens/keyword.json"
        ));
        let golden = &golden.as_array().unwrap()[0];
        let ranges: Vec<(u32, u32)> = field(golden, "ranges")
            .as_array()
            .unwrap()
            .iter()
            .map(|r| {
                let r = r.as_array().unwrap();
                (int(&r[0]) as u32, int(&r[1]) as u32)
            })
            .collect();
        let wrong: Vec<String> = (1..0x11_0000u32)
            .filter(|&cp| {
                let want = ranges.iter().any(|&(lo, hi)| (lo..=hi).contains(&cp));
                is_word_at(&utf8(cp), 0) != want
            })
            .map(|cp| format!("U+{cp:04X}"))
            .collect();
        assert!(
            wrong.is_empty(),
            "keyword class differs from the oracle: {wrong:?}"
        );
        for case in field(golden, "prefixes").as_array().unwrap() {
            let text = bytes(field(case, "text"));
            assert_eq!(
                keyword_prefix(&text),
                bytes(field(case, "matchstr")),
                "{}",
                case.encode()
            );
        }
    }

    #[test]
    fn matches_upstream_convert_results() {
        let golden = load(include_str!(
            "../../../../../tests/lsp_rs/goldens/completion.json"
        ));
        let cases = golden.as_array().unwrap();
        let mut items = 0;
        for case in cases {
            let flag = |k| matches!(field(case, k), Json::Bool(true));
            let opt_int = |k| match field(case, k) {
                Json::Null => None,
                v => Some(int(v)),
            };
            let (got, boundary) = convert_results(
                &bytes(field(case, "line")),
                int(field(case, "lnum")),
                int(field(case, "cursor_col")) as usize,
                opt_int("client_id"),
                int(field(case, "client_start_boundary")) as usize,
                opt_int("server_start_boundary").map(|n| n as usize),
                field(case, "result").clone(),
                encoding(field(case, "encoding")),
                MatchOptions {
                    ignorecase: flag("ignorecase"),
                    smartcase: flag("smartcase"),
                    ..Default::default()
                },
            );
            let want = field(case, "out");
            let want_boundary = match field(want, "server_start_boundary") {
                Json::Null => None,
                v => Some(int(v) as usize),
            };
            assert_eq!(boundary, want_boundary, "boundary in {}", case.encode());
            let want_items = field(want, "matches").as_array().unwrap_or(&[]);
            assert_eq!(got.len(), want_items.len(), "count in {}", case.encode());
            for (g, w) in got.iter().zip(want_items) {
                assert_eq!(g.word, bytes(field(w, "word")), "word in {}", case.encode());
                let mut w = w.clone();
                if let Json::Object(map) = &mut w {
                    map.retain(|(k, _)| k != "word");
                }
                assert!(
                    same(&item_json(g), &w),
                    "item\n got {}\nwant {}\nin {}",
                    item_json(g).encode(),
                    w.encode(),
                    case.encode()
                );
                items += 1;
            }
        }
        assert!(cases.len() >= 200, "only {} cases", cases.len());
        assert!(items >= 500, "only {items} items");
    }
}
