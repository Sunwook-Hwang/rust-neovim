//! Native port of `escape_subject` from upstream `runtime/lua/vim/_core/help.lua`.
//!
//! `escape_subject` is a pure string transform. `:help!` tag resolution and local additions run
//! in the upstream Lua module.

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

#[cfg(test)]
#[path = "native_tests.rs"]
mod tests;
