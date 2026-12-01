//! Pure-Rust LSP 3.17 glob matcher (`*`, `**`, `?`, `[...]`, `{a,b,c}`, `\x`).
//!
//! Moved down from `steel/util.rs` (R1a) so `runtime_rs::lsp::client` does not
//! depend on L10 `steel`.

#![allow(dead_code)]

/// Matches `path` against an LSP 3.17 glob pattern:
/// - `*`: zero or more characters except `/`
/// - `**`: zero or more path segments (matches across `/`; `/**/` also matches `/`)
/// - `?`: any single character except `/`
/// - `[abc]`, `[a-z]`, `[!x]`, `[^x]`: character class (never matches `/`)
/// - `{a,b,c}`: nested brace alternation
/// - `\x`: literal character `x`
pub(crate) fn glob_match(pattern: &str, path: &str) -> bool {
    let expanded = expand_braces(pattern);
    expanded
        .iter()
        .any(|pat| glob_match_no_braces(pat.as_bytes(), path.as_bytes()))
}

fn expand_braces(pattern: &str) -> Vec<String> {
    let bytes = pattern.as_bytes();
    let mut open = None;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            i += 2;
            continue;
        }
        if bytes[i] == b'{' {
            open = Some(i);
            break;
        }
        i += 1;
    }
    let Some(start) = open else {
        return vec![pattern.to_owned()];
    };

    let mut depth = 0usize;
    let mut parts = Vec::new();
    let mut part_start = start + 1;
    let mut close = None;
    i = start;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            i += 2;
            continue;
        }
        match bytes[i] {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    parts.push(&pattern[part_start..i]);
                    close = Some(i);
                    break;
                }
            }
            b',' if depth == 1 => {
                parts.push(&pattern[part_start..i]);
                part_start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    let Some(end) = close else {
        return vec![pattern.to_owned()];
    };

    let prefix = &pattern[..start];
    let suffix = &pattern[end + 1..];
    let mut out = Vec::new();
    for part in parts {
        let combined = format!("{prefix}{part}{suffix}");
        out.extend(expand_braces(&combined));
    }
    out
}

fn glob_match_no_braces(pat: &[u8], text: &[u8]) -> bool {
    let mut memo = vec![0u8; (pat.len() + 1) * (text.len() + 1)];
    glob_dp(pat, text, 0, 0, &mut memo)
}

fn glob_dp(pat: &[u8], text: &[u8], pi: usize, ti: usize, memo: &mut [u8]) -> bool {
    let stride = text.len() + 1;
    let idx = pi * stride + ti;
    if memo[idx] != 0 {
        return memo[idx] == 2;
    }
    let matched = if pi == pat.len() {
        ti == text.len()
    } else if pat[pi] == b'*' {
        if pi + 1 < pat.len() && pat[pi + 1] == b'*' {
            let mut next_pi = pi + 2;
            while next_pi < pat.len() && pat[next_pi] == b'*' {
                next_pi += 1;
            }
            (next_pi < pat.len()
                && pat[next_pi] == b'/'
                && glob_dp(pat, text, next_pi + 1, ti, memo))
                || glob_dp(pat, text, next_pi, ti, memo)
                || (ti < text.len() && glob_dp(pat, text, pi, ti + 1, memo))
        } else {
            glob_dp(pat, text, pi + 1, ti, memo)
                || (ti < text.len() && text[ti] != b'/' && glob_dp(pat, text, pi, ti + 1, memo))
        }
    } else if pat[pi] == b'?' {
        ti < text.len() && text[ti] != b'/' && glob_dp(pat, text, pi + 1, ti + 1, memo)
    } else if pat[pi] == b'[' {
        if let Some((end, ok)) = match_char_class(pat, pi, text.get(ti).copied()) {
            ok && glob_dp(pat, text, end + 1, ti + 1, memo)
        } else {
            ti < text.len() && text[ti] == b'[' && glob_dp(pat, text, pi + 1, ti + 1, memo)
        }
    } else if pat[pi] == b'\\' && pi + 1 < pat.len() {
        ti < text.len() && text[ti] == pat[pi + 1] && glob_dp(pat, text, pi + 2, ti + 1, memo)
    } else {
        ti < text.len() && text[ti] == pat[pi] && glob_dp(pat, text, pi + 1, ti + 1, memo)
    };
    memo[idx] = if matched { 2 } else { 1 };
    matched
}

fn match_char_class(pat: &[u8], start: usize, ch: Option<u8>) -> Option<(usize, bool)> {
    let mut i = start + 1;
    if i >= pat.len() {
        return None;
    }
    let negated = pat[i] == b'!' || pat[i] == b'^';
    if negated {
        i += 1;
    }
    let mut found = false;
    let first = i;
    while i < pat.len() {
        if pat[i] == b']' && i > first {
            let Some(c) = ch else {
                return Some((i, false));
            };
            if c == b'/' {
                return Some((i, false));
            }
            return Some((i, if negated { !found } else { found }));
        }
        let lo = pat[i];
        if i + 2 < pat.len() && pat[i + 1] == b'-' && pat[i + 2] != b']' {
            let hi = pat[i + 2];
            if let Some(c) = ch
                && c >= lo
                && c <= hi
            {
                found = true;
            }
            i += 3;
        } else {
            if ch == Some(lo) {
                found = true;
            }
            i += 1;
        }
    }
    None
}
