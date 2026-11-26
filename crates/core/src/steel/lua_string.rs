//! Pure-Rust Lua 5.1 / LuaJIT 2.1 `string` library for Steel (`BuiltInModule "rvim/string"`).
//!
//! Implements Lua 5.1's exact recursive backtracking pattern matcher (`lstrlib.c`)
//! and `string.format`, exposing:
//! - `string/find`
//! - `string/match`
//! - `string/gmatch`
//! - `string/gsub`
//! - `string/format`

#![allow(dead_code)]

use std::fmt::Write as _;

use steel::rerrs::ErrorKind;
use steel::rvals::{SteelHashMap, SteelString, SteelVector};
use steel::steel_vm::builtin::{
    Arity, BuiltInFunctionType, BuiltInModule, NativeFunctionDefinition,
};
use steel::{SteelErr, SteelVal};

const LUA_MAXCAPTURES: usize = 32;
const MAX_MATCH_DEPTH: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CaptureLen {
    Unfinished,
    Position,
    Len(usize),
}

#[derive(Clone, Copy, Debug)]
struct Capture {
    init: usize,
    len: CaptureLen,
}

impl Default for Capture {
    fn default() -> Self {
        Self {
            init: 0,
            len: CaptureLen::Unfinished,
        }
    }
}

struct MatchState<'a> {
    src: &'a [u8],
    level: usize,
    captures: [Capture; LUA_MAXCAPTURES],
    matchdepth: usize,
}

impl<'a> MatchState<'a> {
    fn new(src: &'a [u8]) -> Self {
        Self {
            src,
            level: 0,
            captures: [Capture::default(); LUA_MAXCAPTURES],
            matchdepth: MAX_MATCH_DEPTH,
        }
    }
}

#[inline]
fn pattern_err(msg: impl Into<String>) -> SteelErr {
    SteelErr::new(ErrorKind::Generic, msg.into())
}

#[inline]
fn type_err(msg: impl Into<String>) -> SteelErr {
    SteelErr::new(ErrorKind::TypeMismatch, msg.into())
}

#[inline]
fn arity_err(msg: impl Into<String>) -> SteelErr {
    SteelErr::new(ErrorKind::ArityMismatch, msg.into())
}

#[inline]
fn bytes_to_steel_string(bytes: &[u8]) -> SteelVal {
    SteelVal::StringV(SteelString::from(
        String::from_utf8_lossy(bytes).into_owned(),
    ))
}

/// Lua 5.1 `posrelat`: converts 1-based (possibly negative) index to 0-based byte offset,
/// clamped to `0..=len`.
fn posrelat_zero_based(pos: isize, len: usize) -> usize {
    let rel = if pos < 0 {
        pos.saturating_add(len as isize).saturating_add(1)
    } else {
        pos
    };
    let zero_based = rel.saturating_sub(1);
    if zero_based <= 0 {
        0
    } else if (zero_based as usize) > len {
        len
    } else {
        zero_based as usize
    }
}

/// Lua 5.1 `match_class`: C-locale ASCII character classes and uppercase complements.
fn match_class(c: u8, cl: u8) -> bool {
    let res = match cl.to_ascii_lowercase() {
        b'a' => c.is_ascii_alphabetic(),
        b'c' => c.is_ascii_control(),
        b'd' => c.is_ascii_digit(),
        b'l' => c.is_ascii_lowercase(),
        b'p' => c.is_ascii_punctuation(),
        b's' => matches!(c, b' ' | b'\t' | b'\n' | b'\x0B' | b'\x0C' | b'\r'),
        b'u' => c.is_ascii_uppercase(),
        b'w' => c.is_ascii_alphanumeric(),
        b'x' => c.is_ascii_hexdigit(),
        b'z' => c == 0,
        _ => return cl == c,
    };
    if cl.is_ascii_lowercase() { res } else { !res }
}

/// Lua 5.1 `classend`: returns index just past the character class starting at `pat[p]`.
fn classend(pat: &[u8], p: usize) -> Result<usize, SteelErr> {
    match pat[p] {
        b'%' => {
            if p + 1 >= pat.len() {
                return Err(pattern_err("malformed pattern (ends with '%')"));
            }
            Ok(p + 2)
        }
        b'[' => {
            let mut i = p + 1;
            if i < pat.len() && pat[i] == b'^' {
                i += 1;
            }
            loop {
                if i >= pat.len() {
                    return Err(pattern_err("malformed pattern (missing ']')"));
                }
                if pat[i] == b'%' && i + 1 < pat.len() {
                    i += 1; // skip escaped char (e.g. `%]`)
                }
                i += 1;
                if i < pat.len() && pat[i] == b']' {
                    break;
                }
            }
            Ok(i + 1)
        }
        _ => Ok(p + 1),
    }
}

/// Lua 5.1 `matchbracketclass`: matches `c` against `[...]` spanning `pat[p..ec]`.
fn matchbracketclass(c: u8, pat: &[u8], p: usize, ec: usize) -> bool {
    let mut sig = true;
    let mut i = p + 1;
    if pat[i] == b'^' {
        sig = false;
        i += 1;
    }
    let end = ec - 1; // index of closing `]`
    while i < end {
        if pat[i] == b'%' {
            i += 1;
            if match_class(c, pat[i]) {
                return sig;
            }
        } else if i + 2 < end && pat[i + 1] == b'-' {
            let lo = pat[i];
            let hi = pat[i + 2];
            i += 2;
            if lo <= c && c <= hi {
                return sig;
            }
        } else if pat[i] == c {
            return sig;
        }
        i += 1;
    }
    !sig
}

#[inline]
fn singlematch(c: u8, pat: &[u8], p: usize, ep: usize) -> bool {
    match pat[p] {
        b'.' => true,
        b'%' => match_class(c, pat[p + 1]),
        b'[' => matchbracketclass(c, pat, p, ep),
        lit => lit == c,
    }
}

fn check_capture(ms: &MatchState<'_>, l: u8) -> Result<usize, SteelErr> {
    let idx = (l - b'1') as usize;
    if idx >= ms.level || ms.captures[idx].len == CaptureLen::Unfinished {
        return Err(pattern_err("invalid capture index"));
    }
    Ok(idx)
}

fn capture_to_close(ms: &MatchState<'_>) -> Result<usize, SteelErr> {
    let mut level = ms.level;
    while level > 0 {
        level -= 1;
        if ms.captures[level].len == CaptureLen::Unfinished {
            return Ok(level);
        }
    }
    Err(pattern_err("invalid pattern capture"))
}

fn matchbalance(
    ms: &MatchState<'_>,
    mut s: usize,
    pat: &[u8],
    p: usize,
) -> Result<Option<usize>, SteelErr> {
    if p + 1 >= pat.len() {
        return Err(pattern_err("unbalanced pattern"));
    }
    if s >= ms.src.len() || ms.src[s] != pat[p] {
        return Ok(None);
    }
    let open = pat[p];
    let close = pat[p + 1];
    let mut count: usize = 1;
    s += 1;
    while s < ms.src.len() {
        if ms.src[s] == close {
            count -= 1;
            if count == 0 {
                return Ok(Some(s + 1));
            }
        } else if ms.src[s] == open {
            count += 1;
        }
        s += 1;
    }
    Ok(None)
}

fn match_capture(ms: &MatchState<'_>, s: usize, l: u8) -> Result<Option<usize>, SteelErr> {
    let idx = check_capture(ms, l)?;
    match ms.captures[idx].len {
        CaptureLen::Len(len) => {
            if ms.src.len() - s >= len
                && ms.src[ms.captures[idx].init..ms.captures[idx].init + len] == ms.src[s..s + len]
            {
                Ok(Some(s + len))
            } else {
                Ok(None)
            }
        }
        // In Lua 5.1 / LuaJIT 2.1, a backreference to a position capture (`()`) fails to match.
        CaptureLen::Position => Ok(None),
        CaptureLen::Unfinished => Err(pattern_err("invalid capture index")),
    }
}

fn max_expand(
    ms: &mut MatchState<'_>,
    s: usize,
    pat: &[u8],
    p: usize,
    ep: usize,
) -> Result<Option<usize>, SteelErr> {
    let mut i = 0;
    while s + i < ms.src.len() && singlematch(ms.src[s + i], pat, p, ep) {
        i += 1;
    }
    loop {
        if let Some(res) = match_pat(ms, s + i, pat, ep + 1)? {
            return Ok(Some(res));
        }
        if i == 0 {
            return Ok(None);
        }
        i -= 1;
    }
}

fn min_expand(
    ms: &mut MatchState<'_>,
    mut s: usize,
    pat: &[u8],
    p: usize,
    ep: usize,
) -> Result<Option<usize>, SteelErr> {
    loop {
        if let Some(res) = match_pat(ms, s, pat, ep + 1)? {
            return Ok(Some(res));
        }
        if s < ms.src.len() && singlematch(ms.src[s], pat, p, ep) {
            s += 1;
        } else {
            return Ok(None);
        }
    }
}

fn start_capture(
    ms: &mut MatchState<'_>,
    s: usize,
    pat: &[u8],
    p: usize,
    what: CaptureLen,
) -> Result<Option<usize>, SteelErr> {
    if ms.level >= LUA_MAXCAPTURES {
        return Err(pattern_err("too many captures"));
    }
    let level = ms.level;
    ms.captures[level] = Capture { init: s, len: what };
    ms.level = level + 1;
    let res = match_pat(ms, s, pat, p)?;
    if res.is_none() {
        ms.level -= 1;
    }
    Ok(res)
}

fn end_capture(
    ms: &mut MatchState<'_>,
    s: usize,
    pat: &[u8],
    p: usize,
) -> Result<Option<usize>, SteelErr> {
    let l = capture_to_close(ms)?;
    ms.captures[l].len = CaptureLen::Len(s - ms.captures[l].init);
    let res = match_pat(ms, s, pat, p)?;
    if res.is_none() {
        ms.captures[l].len = CaptureLen::Unfinished;
    }
    Ok(res)
}

/// Core Lua 5.1 recursive backtracking matcher (`match` in `lstrlib.c`).
fn match_pat(
    ms: &mut MatchState<'_>,
    mut s: usize,
    pat: &[u8],
    mut p: usize,
) -> Result<Option<usize>, SteelErr> {
    if ms.matchdepth == 0 {
        return Err(pattern_err("pattern too complex"));
    }
    ms.matchdepth -= 1;
    let result = loop {
        if p == pat.len() {
            break Ok(Some(s));
        }
        match pat[p] {
            b'(' => {
                if p + 1 < pat.len() && pat[p + 1] == b')' {
                    break start_capture(ms, s, pat, p + 2, CaptureLen::Position);
                } else {
                    break start_capture(ms, s, pat, p + 1, CaptureLen::Unfinished);
                }
            }
            b')' => {
                break end_capture(ms, s, pat, p + 1);
            }
            b'$' if p + 1 == pat.len() => {
                break Ok(if s == ms.src.len() { Some(s) } else { None });
            }
            b'%' => match pat.get(p + 1).copied() {
                Some(b'b') => match matchbalance(ms, s, pat, p + 2)? {
                    Some(ns) => {
                        s = ns;
                        p += 4;
                        continue;
                    }
                    None => break Ok(None),
                },
                Some(b'f') => {
                    p += 2;
                    if pat.get(p) != Some(&b'[') {
                        break Err(pattern_err("missing '[' after '%f' in pattern"));
                    }
                    let ep = classend(pat, p)?;
                    let prev = if s == 0 { 0u8 } else { ms.src[s - 1] };
                    let next = if s == ms.src.len() { 0u8 } else { ms.src[s] };
                    if !matchbracketclass(prev, pat, p, ep) && matchbracketclass(next, pat, p, ep) {
                        p = ep;
                        continue;
                    } else {
                        break Ok(None);
                    }
                }
                Some(d @ b'1'..=b'9') => match match_capture(ms, s, d)? {
                    Some(ns) => {
                        s = ns;
                        p += 2;
                        continue;
                    }
                    None => break Ok(None),
                },
                _ => {
                    // Fall through to default class matching (`%a`, `%%`, trailing `%` error, etc.).
                    let ep = classend(pat, p)?;
                    let m = s < ms.src.len() && singlematch(ms.src[s], pat, p, ep);
                    match pat.get(ep).copied() {
                        Some(b'?') => {
                            if m && let Some(res) = match_pat(ms, s + 1, pat, ep + 1)? {
                                break Ok(Some(res));
                            }
                            p = ep + 1;
                            continue;
                        }
                        Some(b'*') => break max_expand(ms, s, pat, p, ep),
                        Some(b'+') => {
                            break if m {
                                max_expand(ms, s + 1, pat, p, ep)
                            } else {
                                Ok(None)
                            };
                        }
                        Some(b'-') => break min_expand(ms, s, pat, p, ep),
                        _ => {
                            if !m {
                                break Ok(None);
                            }
                            s += 1;
                            p = ep;
                            continue;
                        }
                    }
                }
            },
            _ => {
                let ep = classend(pat, p)?;
                let m = s < ms.src.len() && singlematch(ms.src[s], pat, p, ep);
                match pat.get(ep).copied() {
                    Some(b'?') => {
                        if m && let Some(res) = match_pat(ms, s + 1, pat, ep + 1)? {
                            break Ok(Some(res));
                        }
                        p = ep + 1;
                        continue;
                    }
                    Some(b'*') => break max_expand(ms, s, pat, p, ep),
                    Some(b'+') => {
                        break if m {
                            max_expand(ms, s + 1, pat, p, ep)
                        } else {
                            Ok(None)
                        };
                    }
                    Some(b'-') => break min_expand(ms, s, pat, p, ep),
                    _ => {
                        if !m {
                            break Ok(None);
                        }
                        s += 1;
                        p = ep;
                        continue;
                    }
                }
            }
        }
    };
    ms.matchdepth += 1;
    result
}

/// Checks if a pattern contains any Lua pattern magic characters `^$*+?.([%-`.
fn has_specials(pat: &[u8]) -> bool {
    pat.iter().any(|&b| {
        matches!(
            b,
            b'^' | b'$' | b'*' | b'+' | b'?' | b'.' | b'(' | b'[' | b'%' | b'-'
        )
    })
}

/// Plain byte-slice substring search starting at `init`.
fn lmemfind(src: &[u8], init: usize, needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return Some(init);
    }
    if needle.len() > src.len().saturating_sub(init) {
        return None;
    }
    let hay = &src[init..];
    hay.windows(needle.len())
        .position(|w| w == needle)
        .map(|pos| init + pos)
}

/// Extracts capture `i` (0-based) as a `SteelVal`, mirroring Lua 5.1 `push_onecapture`.
fn capture_to_steel(
    ms: &MatchState<'_>,
    i: usize,
    s: usize,
    e: usize,
) -> Result<SteelVal, SteelErr> {
    if i >= ms.level {
        if i == 0 {
            return Ok(bytes_to_steel_string(&ms.src[s..e]));
        }
        return Err(pattern_err("invalid capture index"));
    }
    match ms.captures[i].len {
        CaptureLen::Unfinished => Err(pattern_err("unfinished capture")),
        CaptureLen::Position => Ok(SteelVal::IntV((ms.captures[i].init + 1) as isize)),
        CaptureLen::Len(len) => {
            let start = ms.captures[i].init;
            Ok(bytes_to_steel_string(&ms.src[start..start + len]))
        }
    }
}

/// Extracts all captures from a completed match (or the whole match if `ms.level == 0`).
fn collect_captures(ms: &MatchState<'_>, s: usize, e: usize) -> Result<Vec<SteelVal>, SteelErr> {
    let nlevels = if ms.level == 0 { 1 } else { ms.level };
    let mut out = Vec::with_capacity(nlevels);
    for i in 0..nlevels {
        out.push(capture_to_steel(ms, i, s, e)?);
    }
    Ok(out)
}

/// Formats captures for `string/match` and `string/gmatch`:
/// single value if 1 capture (or whole match), `VectorV` if multiple captures.
fn captures_to_match_val(ms: &MatchState<'_>, s: usize, e: usize) -> Result<SteelVal, SteelErr> {
    let caps = collect_captures(ms, s, e)?;
    if caps.len() == 1 {
        Ok(caps.into_iter().next().unwrap())
    } else {
        Ok(SteelVal::VectorV(SteelVector::from_iter(caps)))
    }
}

// ---------------------------------------------------------------------------
// Argument extraction helpers
// ---------------------------------------------------------------------------

fn expect_str<'a>(val: &'a SteelVal, fn_name: &str, arg_pos: usize) -> Result<&'a str, SteelErr> {
    match val {
        SteelVal::StringV(s) => Ok(s.as_str()),
        _ => Err(type_err(format!(
            "{fn_name}: argument #{arg_pos} must be a string"
        ))),
    }
}

fn expect_isize(val: &SteelVal, fn_name: &str, arg_pos: usize) -> Result<isize, SteelErr> {
    match val {
        SteelVal::IntV(n) => Ok(*n),
        SteelVal::NumV(f) => Ok(*f as isize),
        _ => Err(type_err(format!(
            "{fn_name}: argument #{arg_pos} must be an integer"
        ))),
    }
}

fn is_truthy(val: &SteelVal) -> bool {
    !matches!(val, SteelVal::BoolV(false) | SteelVal::Void)
}

// ---------------------------------------------------------------------------
// Builtin: string/find
// ---------------------------------------------------------------------------

/// `(string/find s pattern [init [plain]])`
/// Returns `(vector start end cap1 ...)` (1-based inclusive) or `#f` on no match.
fn lua_string_find(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.len() < 2 || args.len() > 4 {
        return Err(arity_err("string/find: expected 2 to 4 arguments"));
    }
    let s = expect_str(&args[0], "string/find", 1)?.as_bytes();
    let pat = expect_str(&args[1], "string/find", 2)?.as_bytes();
    let init_arg = if args.len() >= 3 && !matches!(args[2], SteelVal::Void) {
        expect_isize(&args[2], "string/find", 3)?
    } else {
        1
    };
    let plain = args.len() >= 4 && is_truthy(&args[3]);
    let init = posrelat_zero_based(init_arg, s.len());

    if plain || !has_specials(pat) {
        if let Some(pos) = lmemfind(s, init, pat) {
            let start = (pos + 1) as isize;
            let end = (pos + pat.len()) as isize;
            return Ok(SteelVal::VectorV(SteelVector::from_iter([
                SteelVal::IntV(start),
                SteelVal::IntV(end),
            ])));
        }
        return Ok(SteelVal::BoolV(false));
    }

    let anchor = pat.first() == Some(&b'^');
    let pat_body = if anchor { &pat[1..] } else { pat };
    let mut ms = MatchState::new(s);
    let mut s_pos = init;
    loop {
        ms.level = 0;
        if let Some(end) = match_pat(&mut ms, s_pos, pat_body, 0)? {
            let mut result = Vec::with_capacity(2 + ms.level);
            result.push(SteelVal::IntV((s_pos + 1) as isize));
            result.push(SteelVal::IntV(end as isize));
            for i in 0..ms.level {
                result.push(capture_to_steel(&ms, i, s_pos, end)?);
            }
            return Ok(SteelVal::VectorV(SteelVector::from_iter(result)));
        }
        if anchor || s_pos >= s.len() {
            break;
        }
        s_pos += 1;
    }
    Ok(SteelVal::BoolV(false))
}

// ---------------------------------------------------------------------------
// Builtin: string/match
// ---------------------------------------------------------------------------

/// `(string/match s pattern [init])`
/// Returns single capture (or whole match if no captures), `(vector cap1 cap2 ...)` if
/// multiple captures, or `#f` on no match.
fn lua_string_match(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.len() < 2 || args.len() > 3 {
        return Err(arity_err("string/match: expected 2 or 3 arguments"));
    }
    let s = expect_str(&args[0], "string/match", 1)?.as_bytes();
    let pat = expect_str(&args[1], "string/match", 2)?.as_bytes();
    let init_arg = if args.len() == 3 && !matches!(args[2], SteelVal::Void) {
        expect_isize(&args[2], "string/match", 3)?
    } else {
        1
    };
    let init = posrelat_zero_based(init_arg, s.len());

    let anchor = pat.first() == Some(&b'^');
    let pat_body = if anchor { &pat[1..] } else { pat };
    let mut ms = MatchState::new(s);
    let mut s_pos = init;
    loop {
        ms.level = 0;
        if let Some(end) = match_pat(&mut ms, s_pos, pat_body, 0)? {
            return captures_to_match_val(&ms, s_pos, end);
        }
        if anchor || s_pos >= s.len() {
            break;
        }
        s_pos += 1;
    }
    Ok(SteelVal::BoolV(false))
}

// ---------------------------------------------------------------------------
// Builtin: string/gmatch
// ---------------------------------------------------------------------------

/// `(string/gmatch s pattern)`
/// Returns a `VectorV` of all matches (matching Lua 5.1 `gmatch_aux` semantics).
fn lua_string_gmatch(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.len() != 2 {
        return Err(arity_err("string/gmatch: expected 2 arguments"));
    }
    let s = expect_str(&args[0], "string/gmatch", 1)?.as_bytes();
    let pat = expect_str(&args[1], "string/gmatch", 2)?.as_bytes();

    // Note: in Lua 5.1 / LuaJIT 2.1, `gmatch` does NOT strip leading `^` as an anchor.
    let mut ms = MatchState::new(s);
    let mut matches = Vec::new();
    let mut pos: usize = 0;
    while pos <= s.len() {
        let mut matched = false;
        let mut src = pos;
        while src <= s.len() {
            ms.level = 0;
            if let Some(end) = match_pat(&mut ms, src, pat, 0)? {
                matches.push(captures_to_match_val(&ms, src, end)?);
                pos = if end == src { end + 1 } else { end };
                matched = true;
                break;
            }
            src += 1;
        }
        if !matched {
            break;
        }
    }
    Ok(SteelVal::VectorV(SteelVector::from_iter(matches)))
}

// ---------------------------------------------------------------------------
// Builtin: string/gsub
// ---------------------------------------------------------------------------

fn add_s_replacement(
    ms: &MatchState<'_>,
    out: &mut Vec<u8>,
    s: usize,
    e: usize,
    repl: &[u8],
) -> Result<(), SteelErr> {
    let mut i = 0;
    while i < repl.len() {
        if repl[i] != b'%' {
            out.push(repl[i]);
            i += 1;
        } else {
            i += 1;
            if i >= repl.len() {
                // Lua 5.1: trailing `%` in replacement string is ignored / literal in some builds;
                // match Lua 5.1 `add_s` where `*news == '\0'` is not a digit so loop stops.
                break;
            }
            let c = repl[i];
            if !c.is_ascii_digit() {
                out.push(c);
            } else if c == b'0' {
                out.extend_from_slice(&ms.src[s..e]);
            } else {
                let idx = (c - b'1') as usize;
                let cap = capture_to_steel(ms, idx, s, e)?;
                match cap {
                    SteelVal::StringV(cs) => out.extend_from_slice(cs.as_bytes()),
                    SteelVal::IntV(n) => out.extend_from_slice(n.to_string().as_bytes()),
                    _ => unreachable!(),
                }
            }
            i += 1;
        }
    }
    Ok(())
}

fn add_table_replacement(
    ms: &MatchState<'_>,
    out: &mut Vec<u8>,
    s: usize,
    e: usize,
    map: &SteelHashMap,
) -> Result<(), SteelErr> {
    let key = capture_to_steel(ms, 0, s, e)?;
    match map.get(&key) {
        None | Some(SteelVal::BoolV(false)) | Some(SteelVal::Void) => {
            out.extend_from_slice(&ms.src[s..e]);
        }
        Some(SteelVal::StringV(rep)) => out.extend_from_slice(rep.as_bytes()),
        Some(SteelVal::IntV(n)) => out.extend_from_slice(n.to_string().as_bytes()),
        Some(SteelVal::NumV(f)) => out.extend_from_slice(format_lua_number(*f).as_bytes()),
        Some(_) => {
            return Err(type_err(
                "invalid replacement value (a non-string/number value)",
            ));
        }
    }
    Ok(())
}

fn format_lua_number(f: f64) -> String {
    if f.is_finite() && f.fract() == 0.0 && f.abs() < 1e14 {
        format!("{}", f as i64)
    } else {
        format!("{f}")
    }
}

fn is_callable(val: &SteelVal) -> bool {
    matches!(
        val,
        SteelVal::Closure(_)
            | SteelVal::FuncV(_)
            | SteelVal::MutFunc(_)
            | SteelVal::BuiltIn(_)
            | SteelVal::BoxedFunction(_)
    )
}

struct RefGuard(i32);

impl Drop for RefGuard {
    fn drop(&mut self) {
        crate::steel::free_ref(self.0);
    }
}

fn append_replacement_val(
    ms: &MatchState<'_>,
    out: &mut Vec<u8>,
    s: usize,
    e: usize,
    val: SteelVal,
) -> Result<(), SteelErr> {
    match val {
        SteelVal::BoolV(false) | SteelVal::Void => out.extend_from_slice(&ms.src[s..e]),
        SteelVal::StringV(rep) => out.extend_from_slice(rep.as_bytes()),
        SteelVal::IntV(n) => out.extend_from_slice(n.to_string().as_bytes()),
        SteelVal::NumV(f) => out.extend_from_slice(format_lua_number(f).as_bytes()),
        _ => {
            return Err(type_err(
                "invalid replacement value (a non-string/number value)",
            ));
        }
    }
    Ok(())
}

fn add_callable_replacement(
    ms: &MatchState<'_>,
    out: &mut Vec<u8>,
    s: usize,
    e: usize,
    ref_id: i32,
) -> Result<(), SteelErr> {
    let cap_args = collect_captures(ms, s, e)?;
    let ret = crate::steel::call_ref(ref_id, &cap_args)?;
    append_replacement_val(ms, out, s, e, ret)
}

fn lua_string_gsub_impl(
    args: &[SteelVal],
    callable_ref: Option<i32>,
) -> Result<SteelVal, SteelErr> {
    if args.len() < 3 || args.len() > 4 {
        return Err(arity_err("string/gsub: expected 3 or 4 arguments"));
    }
    let s = expect_str(&args[0], "string/gsub", 1)?.as_bytes();
    let pat = expect_str(&args[1], "string/gsub", 2)?.as_bytes();
    let repl = &args[2];
    if callable_ref.is_none() && !matches!(repl, SteelVal::StringV(_) | SteelVal::HashMapV(_)) {
        return Err(type_err(
            "string/gsub: argument #3 must be a string, hash map, or function",
        ));
    }
    let max_s: usize = if args.len() == 4 && !matches!(args[3], SteelVal::Void) {
        let n = expect_isize(&args[3], "string/gsub", 4)?;
        if n <= 0 { 0 } else { n as usize }
    } else {
        s.len() + 1
    };

    let anchor = pat.first() == Some(&b'^');
    let pat_body = if anchor { &pat[1..] } else { pat };

    let mut ms = MatchState::new(s);
    let mut out: Vec<u8> = Vec::with_capacity(s.len());
    let mut src: usize = 0;
    let mut count: usize = 0;

    while count < max_s {
        ms.level = 0;
        let matched = match_pat(&mut ms, src, pat_body, 0)?;
        if let Some(end) = matched {
            count += 1;
            if let Some(ref_id) = callable_ref {
                add_callable_replacement(&ms, &mut out, src, end, ref_id)?;
            } else {
                match repl {
                    SteelVal::StringV(rs) => {
                        add_s_replacement(&ms, &mut out, src, end, rs.as_bytes())?
                    }
                    SteelVal::HashMapV(map) => add_table_replacement(&ms, &mut out, src, end, map)?,
                    _ => unreachable!(),
                }
            }
            if end > src {
                src = end;
            } else if src < s.len() {
                out.push(s[src]);
                src += 1;
            } else {
                break;
            }
        } else if src < s.len() {
            out.push(s[src]);
            src += 1;
        } else {
            break;
        }
        if anchor {
            break;
        }
    }
    out.extend_from_slice(&s[src..]);

    Ok(SteelVal::VectorV(SteelVector::from_iter([
        bytes_to_steel_string(&out),
        SteelVal::IntV(count as isize),
    ])))
}

/// `(string/gsub s pattern repl [max-n])` (non-callable direct entry point for tests).
fn lua_string_gsub(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    lua_string_gsub_impl(args, None)
}

/// `(string/gsub s pattern repl [max-n])` with VM context for callable `repl`.
fn lua_string_gsub_ctx(
    ctx: &mut steel::steel_vm::VmCore<'_>,
    args: &[SteelVal],
) -> Option<Result<SteelVal, SteelErr>> {
    if args.len() < 3 || args.len() > 4 {
        return Some(Err(arity_err("string/gsub: expected 3 or 4 arguments")));
    }
    if is_callable(&args[2]) {
        let _vm_guard = crate::steel::push_vm_core(ctx);
        let ref_id = match crate::steel::register_ref(args[2].clone()) {
            Ok(id) => id,
            Err(e) => return Some(Err(e)),
        };
        let _ref_guard = RefGuard(ref_id);
        Some(lua_string_gsub_impl(args, Some(ref_id)))
    } else {
        Some(lua_string_gsub_impl(args, None))
    }
}

// ---------------------------------------------------------------------------
// Byte-level Lua 5.1 string primitives
// ---------------------------------------------------------------------------

/// Lua 5.1 `posrelat`: converts 1-based (possibly negative) index to 1-based position
/// (`0` if negative wrap-around lands at or before 0).
#[inline]
fn posrelat(pos: isize, len: usize) -> isize {
    if pos < 0 {
        let r = pos.saturating_add(len as isize).saturating_add(1);
        if r >= 0 { r } else { 0 }
    } else {
        pos
    }
}

/// `(string/byte-len s)` -> exact UTF-8 byte length.
fn lua_string_byte_len(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.len() != 1 {
        return Err(arity_err("string/byte-len: expected 1 argument"));
    }
    let s = expect_str(&args[0], "string/byte-len", 1)?;
    Ok(SteelVal::IntV(s.len() as isize))
}

/// `(string/sub s i [j])` -> 1-based byte slice with negative index wrap-around.
fn lua_string_sub(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.len() < 2 || args.len() > 3 {
        return Err(arity_err("string/sub: expected 2 or 3 arguments"));
    }
    let bytes = expect_str(&args[0], "string/sub", 1)?.as_bytes();
    let len = bytes.len();
    let i_arg = expect_isize(&args[1], "string/sub", 2)?;
    let j_arg = if args.len() == 3 && !matches!(args[2], SteelVal::Void) {
        expect_isize(&args[2], "string/sub", 3)?
    } else {
        -1
    };
    let mut start = posrelat(i_arg, len);
    let mut end = posrelat(j_arg, len);
    if start < 1 {
        start = 1;
    }
    if end > len as isize {
        end = len as isize;
    }
    if start <= end {
        Ok(bytes_to_steel_string(
            &bytes[(start - 1) as usize..end as usize],
        ))
    } else {
        Ok(SteelVal::StringV(SteelString::from("")))
    }
}

/// `(string/byte s [i [j]])` -> byte value(s) at 1-based byte offset(s).
/// Returns `#f` if out of range, `IntV` for 1 byte, or `VectorV` of `IntV` when `j > i`.
fn lua_string_byte(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.is_empty() || args.len() > 3 {
        return Err(arity_err("string/byte: expected 1 to 3 arguments"));
    }
    let bytes = expect_str(&args[0], "string/byte", 1)?.as_bytes();
    let len = bytes.len();
    let i_arg = if args.len() >= 2 && !matches!(args[1], SteelVal::Void) {
        expect_isize(&args[1], "string/byte", 2)?
    } else {
        1
    };
    let mut posi = posrelat(i_arg, len);
    let mut pose = if args.len() == 3 && !matches!(args[2], SteelVal::Void) {
        posrelat(expect_isize(&args[2], "string/byte", 3)?, len)
    } else {
        posi
    };
    if posi <= 0 {
        posi = 1;
    }
    if pose > len as isize {
        pose = len as isize;
    }
    if posi > pose {
        return Ok(SteelVal::BoolV(false));
    }
    let slice = &bytes[(posi - 1) as usize..pose as usize];
    if slice.len() == 1 {
        Ok(SteelVal::IntV(slice[0] as isize))
    } else {
        Ok(SteelVal::VectorV(SteelVector::from_iter(
            slice.iter().map(|&b| SteelVal::IntV(b as isize)),
        )))
    }
}

/// `(string/char b1 b2 ...)` -> build string from `0..=255` byte values.
fn lua_string_char(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let mut out = Vec::with_capacity(args.len());
    for (idx, arg) in args.iter().enumerate() {
        let n = expect_isize(arg, "string/char", idx + 1)?;
        if !(0..=255).contains(&n) {
            return Err(pattern_err(format!(
                "string/char: argument #{} out of byte range 0..=255",
                idx + 1
            )));
        }
        out.push(n as u8);
    }
    Ok(bytes_to_steel_string(&out))
}

/// `(string/rep s n)` -> repeat string `n` times (`n <= 0` -> `""`).
fn lua_string_rep(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.len() != 2 {
        return Err(arity_err("string/rep: expected 2 arguments"));
    }
    let s = expect_str(&args[0], "string/rep", 1)?;
    let n = expect_isize(&args[1], "string/rep", 2)?;
    if n <= 0 {
        return Ok(SteelVal::StringV(SteelString::from("")));
    }
    Ok(SteelVal::StringV(SteelString::from(s.repeat(n as usize))))
}

// ---------------------------------------------------------------------------
// Builtin: string/format
// ---------------------------------------------------------------------------

#[derive(Default)]
struct FormatSpec {
    left_align: bool,
    plus: bool,
    space: bool,
    alt: bool,
    zero_pad: bool,
    width: Option<usize>,
    precision: Option<usize>,
}

fn format_lua_quoted(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(bytes.len() + 2);
    out.push('"');
    for (idx, &b) in bytes.iter().enumerate() {
        match b {
            b'"' | b'\\' | b'\n' => {
                out.push('\\');
                out.push(b as char);
            }
            c if c.is_ascii_control() => {
                let next_is_digit = bytes.get(idx + 1).is_some_and(|nb| nb.is_ascii_digit());
                if next_is_digit {
                    let _ = write!(out, "\\{:03}", c);
                } else {
                    let _ = write!(out, "\\{}", c);
                }
            }
            _ => {
                // Preserve UTF-8 characters intact by slicing on char boundaries below.
                // Since we only need special handling for ASCII bytes, delegate to char loop.
                out.clear();
                return format_lua_quoted_utf8(s);
            }
        }
    }
    out.push('"');
    out
}

fn format_lua_quoted_utf8(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(bytes.len() + 2);
    out.push('"');
    for (idx, ch) in s.char_indices() {
        if ch.is_ascii() {
            let b = ch as u8;
            match b {
                b'"' | b'\\' | b'\n' => {
                    out.push('\\');
                    out.push(ch);
                }
                c if c.is_ascii_control() => {
                    let next_is_digit = bytes.get(idx + 1).is_some_and(|nb| nb.is_ascii_digit());
                    if next_is_digit {
                        let _ = write!(out, "\\{:03}", c);
                    } else {
                        let _ = write!(out, "\\{}", c);
                    }
                }
                _ => out.push(ch),
            }
        } else {
            out.push(ch);
        }
    }
    out.push('"');
    out
}

fn arg_as_i64(val: &SteelVal, spec: char) -> Result<i64, SteelErr> {
    match val {
        SteelVal::IntV(n) => Ok(*n as i64),
        SteelVal::NumV(f) => Ok(*f as i64),
        SteelVal::StringV(s) => s
            .trim()
            .parse::<f64>()
            .map(|f| f as i64)
            .map_err(|_| type_err(format!("string/format: expected number for '%{spec}'"))),
        _ => Err(type_err(format!(
            "string/format: expected number for '%{spec}'"
        ))),
    }
}

fn arg_as_u64(val: &SteelVal, spec: char) -> Result<u64, SteelErr> {
    match val {
        SteelVal::IntV(n) => Ok((*n as i64) as u64),
        SteelVal::NumV(f) => {
            if *f < 0.0 {
                Ok((*f as i64) as u64)
            } else {
                Ok(*f as u64)
            }
        }
        SteelVal::StringV(s) => s
            .trim()
            .parse::<f64>()
            .map(|f| if f < 0.0 { (f as i64) as u64 } else { f as u64 })
            .map_err(|_| type_err(format!("string/format: expected number for '%{spec}'"))),
        _ => Err(type_err(format!(
            "string/format: expected number for '%{spec}'"
        ))),
    }
}

fn arg_as_f64(val: &SteelVal, spec: char) -> Result<f64, SteelErr> {
    match val {
        SteelVal::NumV(f) => Ok(*f),
        SteelVal::IntV(n) => Ok(*n as f64),
        SteelVal::StringV(s) => s
            .trim()
            .parse::<f64>()
            .map_err(|_| type_err(format!("string/format: expected number for '%{spec}'"))),
        _ => Err(type_err(format!(
            "string/format: expected number for '%{spec}'"
        ))),
    }
}

fn arg_as_display_string(val: &SteelVal) -> String {
    match val {
        SteelVal::StringV(s) => s.to_string(),
        SteelVal::IntV(n) => n.to_string(),
        SteelVal::NumV(f) => format_lua_number(*f),
        SteelVal::BoolV(b) => if *b { "true" } else { "false" }.to_owned(),
        SteelVal::CharV(c) => c.to_string(),
        SteelVal::Void => "nil".to_owned(),
        other => format!("{other:?}"),
    }
}

fn pad_formatted(prefix: &str, body: &str, spec: &FormatSpec, allow_zero_pad: bool) -> String {
    let total_len = prefix.len() + body.len();
    let width = spec.width.unwrap_or(0);
    if total_len >= width {
        let mut s = String::with_capacity(total_len);
        s.push_str(prefix);
        s.push_str(body);
        return s;
    }
    let pad = width - total_len;
    let mut s = String::with_capacity(width);
    if spec.left_align {
        s.push_str(prefix);
        s.push_str(body);
        for _ in 0..pad {
            s.push(' ');
        }
    } else if spec.zero_pad && allow_zero_pad {
        s.push_str(prefix);
        for _ in 0..pad {
            s.push('0');
        }
        s.push_str(body);
    } else {
        for _ in 0..pad {
            s.push(' ');
        }
        s.push_str(prefix);
        s.push_str(body);
    }
    s
}

fn format_signed_int(n: i64, spec: &FormatSpec) -> String {
    let prefix = if n < 0 {
        "-"
    } else if spec.plus {
        "+"
    } else if spec.space {
        " "
    } else {
        ""
    };
    let mag = n.unsigned_abs();
    let mut digits = if mag == 0 && spec.precision == Some(0) {
        String::new()
    } else {
        mag.to_string()
    };
    if let Some(prec) = spec.precision
        && digits.len() < prec
    {
        let zeros = prec - digits.len();
        let mut padded = String::with_capacity(prec);
        for _ in 0..zeros {
            padded.push('0');
        }
        padded.push_str(&digits);
        digits = padded;
    }
    pad_formatted(prefix, &digits, spec, spec.precision.is_none())
}

fn format_unsigned_int(n: u64, base: char, spec: &FormatSpec) -> String {
    let mut digits = if n == 0 && spec.precision == Some(0) {
        String::new()
    } else {
        match base {
            'u' => format!("{n}"),
            'o' => format!("{n:o}"),
            'x' => format!("{n:x}"),
            'X' => format!("{n:X}"),
            _ => unreachable!(),
        }
    };
    if let Some(prec) = spec.precision
        && digits.len() < prec
    {
        let zeros = prec - digits.len();
        let mut padded = String::with_capacity(prec);
        for _ in 0..zeros {
            padded.push('0');
        }
        padded.push_str(&digits);
        digits = padded;
    }
    let prefix = if spec.alt {
        match base {
            'o' => {
                if !digits.starts_with('0') {
                    "0"
                } else {
                    ""
                }
            }
            'x' if n != 0 => "0x",
            'X' if n != 0 => "0X",
            _ => "",
        }
    } else {
        ""
    };
    pad_formatted(prefix, &digits, spec, spec.precision.is_none())
}

/// Formats Rust scientific output (`1.23e3` / `1.23e-3`) to C printf exponent style (`1.23e+03` / `1.23e-03`).
fn normalize_exp_notation(raw: &str, exp_char: char, alt: bool, prec: usize) -> String {
    let (mantissa, exp_part) = raw
        .split_once('e')
        .or_else(|| raw.split_once('E'))
        .unwrap_or((raw, "0"));
    let exp_val: i32 = exp_part.parse().unwrap_or(0);
    let mut out = String::with_capacity(raw.len() + 4);
    out.push_str(mantissa);
    if alt && prec == 0 && !mantissa.contains('.') {
        out.push('.');
    }
    out.push(exp_char);
    if exp_val < 0 {
        let _ = write!(out, "-{:02}", exp_val.unsigned_abs());
    } else {
        let _ = write!(out, "+{:02}", exp_val);
    }
    out
}

fn format_float(v: f64, kind: char, spec: &FormatSpec) -> String {
    let is_neg = v.is_sign_negative() && !v.is_nan();
    let prefix = if is_neg {
        "-"
    } else if spec.plus {
        "+"
    } else if spec.space {
        " "
    } else {
        ""
    };

    if v.is_nan() {
        let body = if kind.is_ascii_uppercase() {
            "NAN"
        } else {
            "nan"
        };
        return pad_formatted(prefix, body, spec, false);
    }
    if v.is_infinite() {
        let body = if kind.is_ascii_uppercase() {
            "INF"
        } else {
            "inf"
        };
        return pad_formatted(prefix, body, spec, false);
    }

    let abs_v = v.abs();
    let prec = spec.precision.unwrap_or(6);
    let body = match kind {
        'f' | 'F' => {
            let mut s = format!("{abs_v:.prec$}");
            if spec.alt && prec == 0 && !s.contains('.') {
                s.push('.');
            }
            s
        }
        'e' | 'E' => {
            let raw = format!("{abs_v:.prec$e}");
            normalize_exp_notation(&raw, kind, spec.alt, prec)
        }
        'g' | 'G' => {
            let sig = if prec == 0 { 1 } else { prec };
            let exp_char = if kind == 'G' { 'E' } else { 'e' };
            let sci_prec = sig - 1;
            let raw_sci = format!("{abs_v:.sci_prec$e}");
            let (_, exp_str) = raw_sci.split_once('e').unwrap_or((&raw_sci, "0"));
            let exp: i32 = exp_str.parse().unwrap_or(0);
            if exp < -4 || exp >= sig as i32 {
                let mut s = normalize_exp_notation(&raw_sci, exp_char, spec.alt, sci_prec);
                if !spec.alt
                    && let Some(e_idx) = s.find(exp_char)
                {
                    let mant = &s[..e_idx];
                    let exp_tail = &s[e_idx..];
                    if mant.contains('.') {
                        let trimmed = mant.trim_end_matches('0').trim_end_matches('.');
                        s = format!("{trimmed}{exp_tail}");
                    }
                }
                s
            } else {
                let frac_digits = ((sig as i32) - 1 - exp).max(0) as usize;
                let mut s = format!("{abs_v:.frac_digits$}");
                if spec.alt {
                    if frac_digits == 0 && !s.contains('.') {
                        s.push('.');
                    }
                } else if s.contains('.') {
                    let trimmed = s.trim_end_matches('0').trim_end_matches('.');
                    s = trimmed.to_owned();
                }
                s
            }
        }
        _ => unreachable!(),
    };

    pad_formatted(prefix, &body, spec, true)
}

/// `(string/format fmt arg1 ...)`
fn lua_string_format(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    if args.is_empty() {
        return Err(arity_err("string/format: expected at least 1 argument"));
    }
    let fmt = expect_str(&args[0], "string/format", 1)?;
    let bytes = fmt.as_bytes();
    let mut out = String::with_capacity(fmt.len());
    let mut i = 0;
    let mut arg_idx = 1;

    while i < bytes.len() {
        if bytes[i] != b'%' {
            // Copy UTF-8 character safely.
            let ch = fmt[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }
        i += 1;
        if i >= bytes.len() {
            return Err(pattern_err("invalid option '%' to 'format'"));
        }
        if bytes[i] == b'%' {
            out.push('%');
            i += 1;
            continue;
        }

        // Parse flags.
        let mut spec = FormatSpec::default();
        while i < bytes.len() {
            match bytes[i] {
                b'-' => spec.left_align = true,
                b'+' => spec.plus = true,
                b' ' => spec.space = true,
                b'#' => spec.alt = true,
                b'0' => spec.zero_pad = true,
                _ => break,
            }
            i += 1;
        }

        // Parse width.
        if i < bytes.len() && bytes[i].is_ascii_digit() {
            let mut w: usize = 0;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                w = w
                    .saturating_mul(10)
                    .saturating_add((bytes[i] - b'0') as usize);
                i += 1;
            }
            spec.width = Some(w);
        }

        // Parse precision.
        if i < bytes.len() && bytes[i] == b'.' {
            i += 1;
            let mut p: usize = 0;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                p = p
                    .saturating_mul(10)
                    .saturating_add((bytes[i] - b'0') as usize);
                i += 1;
            }
            spec.precision = Some(p);
        }

        if i >= bytes.len() {
            return Err(pattern_err("invalid format (missing specifier)"));
        }
        let conv = bytes[i] as char;
        i += 1;

        if arg_idx >= args.len() {
            return Err(arity_err(format!(
                "string/format: no value for format specifier '%{conv}'"
            )));
        }
        let val = &args[arg_idx];
        arg_idx += 1;

        match conv {
            'd' | 'i' => {
                let n = arg_as_i64(val, conv)?;
                out.push_str(&format_signed_int(n, &spec));
            }
            'u' | 'o' | 'x' | 'X' => {
                let n = arg_as_u64(val, conv)?;
                out.push_str(&format_unsigned_int(n, conv, &spec));
            }
            'f' | 'F' | 'e' | 'E' | 'g' | 'G' => {
                let f = arg_as_f64(val, conv)?;
                out.push_str(&format_float(f, conv, &spec));
            }
            'c' => {
                let n = arg_as_i64(val, 'c')?;
                let ch = (n as u8) as char;
                let mut body = String::new();
                body.push(ch);
                out.push_str(&pad_formatted("", &body, &spec, false));
            }
            's' => {
                let mut s = arg_as_display_string(val);
                if let Some(prec) = spec.precision
                    && prec < s.len()
                {
                    // Truncate at byte boundary (falling back to char boundary if multibyte).
                    let mut cut = prec;
                    while cut > 0 && !s.is_char_boundary(cut) {
                        cut -= 1;
                    }
                    s.truncate(cut);
                }
                out.push_str(&pad_formatted("", &s, &spec, false));
            }
            'q' => {
                let s = match val {
                    SteelVal::StringV(sv) => sv.as_str(),
                    _ => {
                        return Err(type_err("string/format: expected string for '%q'"));
                    }
                };
                out.push_str(&format_lua_quoted(s));
            }
            other => {
                return Err(pattern_err(format!(
                    "invalid option '%{other}' to 'format'"
                )));
            }
        }
    }

    Ok(SteelVal::StringV(SteelString::from(out)))
}

// ---------------------------------------------------------------------------
// Module registration
// ---------------------------------------------------------------------------

/// Builds the `"rvim/string"` Steel built-in module.
pub(crate) fn build_string_module() -> BuiltInModule {
    let mut module = BuiltInModule::new("rvim/string");
    module.register_native_fn_definition(NativeFunctionDefinition {
        name: "string/find",
        aliases: &["lua-find"],
        func: BuiltInFunctionType::Reference(lua_string_find),
        arity: Arity::Range(2, 4),
        doc: None,
        is_const: false,
        signature: None,
    });
    module.register_native_fn_definition(NativeFunctionDefinition {
        name: "string/match",
        aliases: &["lua-match"],
        func: BuiltInFunctionType::Reference(lua_string_match),
        arity: Arity::Range(2, 3),
        doc: None,
        is_const: false,
        signature: None,
    });
    module.register_native_fn_definition(NativeFunctionDefinition {
        name: "string/gmatch",
        aliases: &["lua-gmatch"],
        func: BuiltInFunctionType::Reference(lua_string_gmatch),
        arity: Arity::Exact(2),
        doc: None,
        is_const: false,
        signature: None,
    });
    module.register_native_fn_definition(NativeFunctionDefinition {
        name: "string/gsub",
        aliases: &["lua-gsub"],
        func: BuiltInFunctionType::Context(lua_string_gsub_ctx),
        arity: Arity::Range(3, 4),
        doc: None,
        is_const: false,
        signature: None,
    });
    module.register_native_fn_definition(NativeFunctionDefinition {
        name: "string/format",
        aliases: &["lua-format"],
        func: BuiltInFunctionType::Reference(lua_string_format),
        arity: Arity::AtLeast(1),
        doc: None,
        is_const: false,
        signature: None,
    });
    module.register_native_fn_definition(NativeFunctionDefinition {
        name: "string/byte-len",
        aliases: &["lua-byte-len"],
        func: BuiltInFunctionType::Reference(lua_string_byte_len),
        arity: Arity::Exact(1),
        doc: None,
        is_const: false,
        signature: None,
    });
    module.register_native_fn_definition(NativeFunctionDefinition {
        name: "string/sub",
        aliases: &["lua-sub"],
        func: BuiltInFunctionType::Reference(lua_string_sub),
        arity: Arity::Range(2, 3),
        doc: None,
        is_const: false,
        signature: None,
    });
    module.register_native_fn_definition(NativeFunctionDefinition {
        name: "string/byte",
        aliases: &["lua-byte"],
        func: BuiltInFunctionType::Reference(lua_string_byte),
        arity: Arity::Range(1, 3),
        doc: None,
        is_const: false,
        signature: None,
    });
    module.register_native_fn_definition(NativeFunctionDefinition {
        name: "string/char",
        aliases: &["lua-char"],
        func: BuiltInFunctionType::Reference(lua_string_char),
        arity: Arity::AtLeast(0),
        doc: None,
        is_const: false,
        signature: None,
    });
    module.register_native_fn_definition(NativeFunctionDefinition {
        name: "string/rep",
        aliases: &["lua-rep"],
        func: BuiltInFunctionType::Reference(lua_string_rep),
        arity: Arity::Exact(2),
        doc: None,
        is_const: false,
        signature: None,
    });
    module
}

// ---------------------------------------------------------------------------
// Unit tests (100+ LuaJIT 2.1-verified cases)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use steel::HashMap as SteelMap;
    use steel::gc::Gc;

    fn sv(s: &str) -> SteelVal {
        SteelVal::StringV(SteelString::from(s))
    }

    fn iv(n: isize) -> SteelVal {
        SteelVal::IntV(n)
    }

    fn fv(f: f64) -> SteelVal {
        SteelVal::NumV(f)
    }

    fn bv(b: bool) -> SteelVal {
        SteelVal::BoolV(b)
    }

    fn vecv(items: impl IntoIterator<Item = SteelVal>) -> SteelVal {
        SteelVal::VectorV(SteelVector::from_iter(items))
    }

    fn mapv(pairs: impl IntoIterator<Item = (SteelVal, SteelVal)>) -> SteelVal {
        let mut m = SteelMap::new();
        for (k, v) in pairs {
            m.insert(k, v);
        }
        SteelVal::HashMapV(SteelHashMap::from(Gc::new(m)))
    }

    #[test]
    fn test_string_find_basic_and_plain() {
        assert_eq!(
            lua_string_find(&[sv("hello world"), sv("world")]).unwrap(),
            vecv([iv(7), iv(11)])
        );
        assert_eq!(
            lua_string_find(&[sv("hello world"), sv("xyz")]).unwrap(),
            bv(false)
        );
        assert_eq!(
            lua_string_find(&[sv("hello world"), sv("l")]).unwrap(),
            vecv([iv(3), iv(3)])
        );
        assert_eq!(
            lua_string_find(&[sv("hello world"), sv("l"), iv(4)]).unwrap(),
            vecv([iv(4), iv(4)])
        );
        assert_eq!(
            lua_string_find(&[sv("hello world"), sv("l"), iv(5)]).unwrap(),
            vecv([iv(10), iv(10)])
        );
        assert_eq!(
            lua_string_find(&[sv("hello world"), sv("l"), iv(-3)]).unwrap(),
            vecv([iv(10), iv(10)])
        );
        assert_eq!(
            lua_string_find(&[sv("abc"), sv(""), iv(1)]).unwrap(),
            vecv([iv(1), iv(0)])
        );
        assert_eq!(
            lua_string_find(&[sv("abc"), sv(""), iv(100)]).unwrap(),
            vecv([iv(4), iv(3)])
        );
        assert_eq!(
            lua_string_find(&[sv("abc"), sv("a"), iv(-100)]).unwrap(),
            vecv([iv(1), iv(1)])
        );
        assert_eq!(
            lua_string_find(&[sv("abc"), sv("a"), iv(100)]).unwrap(),
            bv(false)
        );
        // plain = true treats magic chars literally
        assert_eq!(
            lua_string_find(&[sv("a.b+c*"), sv(".b+"), iv(1), bv(true)]).unwrap(),
            vecv([iv(2), iv(4)])
        );
        assert_eq!(
            lua_string_find(&[sv("a%d"), sv("%d"), iv(1), bv(true)]).unwrap(),
            vecv([iv(2), iv(3)])
        );
        assert_eq!(
            lua_string_find(&[sv("a1"), sv("%d"), iv(1), bv(true)]).unwrap(),
            bv(false)
        );
        assert_eq!(
            lua_string_find(&[sv("a[b]"), sv("[b]"), iv(1), bv(true)]).unwrap(),
            vecv([iv(2), iv(4)])
        );
        // find with captures
        assert_eq!(
            lua_string_find(&[sv("key = 42"), sv("(%a+)%s*=%s*(%d+)")]).unwrap(),
            vecv([iv(1), iv(8), sv("key"), sv("42")])
        );
        // anchored find
        assert_eq!(
            lua_string_find(&[sv("hello"), sv("^hel")]).unwrap(),
            vecv([iv(1), iv(3)])
        );
        assert_eq!(
            lua_string_find(&[sv("hello"), sv("^ell")]).unwrap(),
            bv(false)
        );
        assert_eq!(
            lua_string_find(&[sv("hello"), sv("^ell"), iv(2)]).unwrap(),
            vecv([iv(2), iv(4)])
        );
        assert_eq!(
            lua_string_find(&[sv("hello"), sv("lo$")]).unwrap(),
            vecv([iv(4), iv(5)])
        );
        assert_eq!(
            lua_string_find(&[sv("hello"), sv("el$")]).unwrap(),
            bv(false)
        );
    }

    #[test]
    fn test_character_classes_and_complements() {
        assert_eq!(
            lua_string_match(&[sv("123abc456"), sv("%a+")]).unwrap(),
            sv("abc")
        );
        assert_eq!(
            lua_string_match(&[sv("abc123def"), sv("%A+")]).unwrap(),
            sv("123")
        );
        assert_eq!(
            lua_string_match(&[sv("a\x01\x02b"), sv("%c+")]).unwrap(),
            sv("\x01\x02")
        );
        assert_eq!(
            lua_string_match(&[sv("\x01ab\x02"), sv("%C+")]).unwrap(),
            sv("ab")
        );
        assert_eq!(
            lua_string_match(&[sv("abc42xyz"), sv("%d+")]).unwrap(),
            sv("42")
        );
        assert_eq!(
            lua_string_match(&[sv("123ab45"), sv("%D+")]).unwrap(),
            sv("ab")
        );
        assert_eq!(
            lua_string_match(&[sv("ABCdefGHI"), sv("%l+")]).unwrap(),
            sv("def")
        );
        assert_eq!(
            lua_string_match(&[sv("abcDEFghi"), sv("%L+")]).unwrap(),
            sv("DEF")
        );
        assert_eq!(
            lua_string_match(&[sv("abc!@#def"), sv("%p+")]).unwrap(),
            sv("!@#")
        );
        assert_eq!(
            lua_string_match(&[sv("!!abc!!"), sv("%P+")]).unwrap(),
            sv("abc")
        );
        assert_eq!(
            lua_string_match(&[sv("a \t\n\x0B\x0C\rb"), sv("%s+")]).unwrap(),
            sv(" \t\n\x0B\x0C\r")
        );
        assert_eq!(
            lua_string_match(&[sv("  abc  "), sv("%S+")]).unwrap(),
            sv("abc")
        );
        assert_eq!(
            lua_string_match(&[sv("abcDEFghi"), sv("%u+")]).unwrap(),
            sv("DEF")
        );
        assert_eq!(
            lua_string_match(&[sv("ABCdefGHI"), sv("%U+")]).unwrap(),
            sv("def")
        );
        assert_eq!(
            lua_string_match(&[sv("--a1B2--"), sv("%w+")]).unwrap(),
            sv("a1B2")
        );
        assert_eq!(
            lua_string_match(&[sv("a1--b2"), sv("%W+")]).unwrap(),
            sv("--")
        );
        assert_eq!(
            lua_string_match(&[sv("zz09aFfEzz"), sv("%x+")]).unwrap(),
            sv("09aFfE")
        );
        assert_eq!(
            lua_string_match(&[sv("ffGG00"), sv("%X+")]).unwrap(),
            sv("GG")
        );
        assert_eq!(
            lua_string_match(&[sv("a\0\0b"), sv("%z+")]).unwrap(),
            sv("\0\0")
        );
        assert_eq!(
            lua_string_match(&[sv("\0ab\0"), sv("%Z+")]).unwrap(),
            sv("ab")
        );
        // dot matches newline
        assert_eq!(
            lua_string_match(&[sv("a\nb"), sv("a.b")]).unwrap(),
            sv("a\nb")
        );
        // escaped literals
        assert_eq!(
            lua_string_match(&[sv("100%"), sv("%d+%%")]).unwrap(),
            sv("100%")
        );
        assert_eq!(
            lua_string_match(&[sv("a.b"), sv("a%.b")]).unwrap(),
            sv("a.b")
        );
        assert_eq!(
            lua_string_match(&[sv("axb"), sv("a%.b")]).unwrap(),
            bv(false)
        );
    }

    #[test]
    fn test_character_sets() {
        assert_eq!(
            lua_string_match(&[sv("123abc"), sv("[a-z]+")]).unwrap(),
            sv("abc")
        );
        assert_eq!(
            lua_string_match(&[sv("abc123"), sv("[^a-z]+")]).unwrap(),
            sv("123")
        );
        assert_eq!(
            lua_string_match(&[sv("foo_bar123!"), sv("[%a%d_]+")]).unwrap(),
            sv("foo_bar123")
        );
        // literal `]` at start of set
        assert_eq!(
            lua_string_match(&[sv("a]b"), sv("[]a]+")]).unwrap(),
            sv("a]")
        );
        assert_eq!(
            lua_string_match(&[sv("]a]x"), sv("[^]a]+")]).unwrap(),
            sv("x")
        );
        // literal `-` at start or end of set
        assert_eq!(
            lua_string_match(&[sv("a-b"), sv("[-a]+")]).unwrap(),
            sv("a-")
        );
        assert_eq!(
            lua_string_match(&[sv("a-b"), sv("[a-]+")]).unwrap(),
            sv("a-")
        );
        // escaped `]` inside set
        assert_eq!(
            lua_string_match(&[sv("a]b"), sv("[a%]]+")]).unwrap(),
            sv("a]")
        );
    }

    #[test]
    fn test_quantifiers_greedy_lazy_optional() {
        // greedy * and +
        assert_eq!(
            lua_string_match(&[sv("abbbbc"), sv("ab*")]).unwrap(),
            sv("abbbb")
        );
        assert_eq!(lua_string_match(&[sv("ac"), sv("ab*")]).unwrap(), sv("a"));
        assert_eq!(lua_string_match(&[sv("ac"), sv("ab+")]).unwrap(), bv(false));
        assert_eq!(
            lua_string_match(&[sv("<a><b>"), sv("<.*>")]).unwrap(),
            sv("<a><b>")
        );
        // lazy -
        assert_eq!(
            lua_string_match(&[sv("<a><b>"), sv("<.->")]).unwrap(),
            sv("<a>")
        );
        assert_eq!(
            lua_string_match(&[sv("/* a */ /* b */"), sv("/%*.-%*/")]).unwrap(),
            sv("/* a */")
        );
        assert_eq!(lua_string_match(&[sv("aaaa"), sv("a-")]).unwrap(), sv(""));
        // optional ?
        assert_eq!(
            lua_string_match(&[sv("color"), sv("colou?r")]).unwrap(),
            sv("color")
        );
        assert_eq!(
            lua_string_match(&[sv("colour"), sv("colou?r")]).unwrap(),
            sv("colour")
        );
        assert_eq!(
            lua_string_match(&[sv("-42"), sv("[+-]?%d+")]).unwrap(),
            sv("-42")
        );
        assert_eq!(
            lua_string_match(&[sv("42"), sv("[+-]?%d+")]).unwrap(),
            sv("42")
        );
    }

    #[test]
    fn test_balanced_and_frontier() {
        // %bxy
        assert_eq!(
            lua_string_match(&[sv("a (b (c) d) e"), sv("%b()")]).unwrap(),
            sv("(b (c) d)")
        );
        assert_eq!(
            lua_string_match(&[sv("a (b (c) d e"), sv("%b()")]).unwrap(),
            sv("(c)")
        );
        assert_eq!(
            lua_string_match(&[sv("a (b (c d e"), sv("%b()")]).unwrap(),
            bv(false)
        );
        assert_eq!(
            lua_string_match(&[sv("x \"hello\" y"), sv("%b\"\"")]).unwrap(),
            sv("\"hello\"")
        );
        assert_eq!(
            lua_string_match(&[sv("a <b> c"), sv("%b<>")]).unwrap(),
            sv("<b>")
        );
        // %f[set]
        assert_eq!(
            lua_string_match(&[sv("the quick brown"), sv("%f[%a]quick%f[%A]")]).unwrap(),
            sv("quick")
        );
        assert_eq!(
            lua_string_match(&[sv("quickly"), sv("%f[%a]quick%f[%A]")]).unwrap(),
            bv(false)
        );
        assert_eq!(
            lua_string_match(&[sv("foo"), sv("%f[%a]%a+%f[%A]")]).unwrap(),
            sv("foo")
        );
        // frontier with position captures
        assert_eq!(
            lua_string_gmatch(&[sv("THE quick BROWN"), sv("()%f[%u]%u+%f[%U]")]).unwrap(),
            vecv([iv(1), iv(11)])
        );
    }

    #[test]
    fn test_captures_nested_position_and_backref() {
        // nested captures numbered by opening paren
        assert_eq!(
            lua_string_match(&[sv("2026-11-26"), sv("((%d+)-(%d+)-(%d+))")]).unwrap(),
            vecv([sv("2026-11-26"), sv("2026"), sv("11"), sv("26")])
        );
        // empty position captures ()
        assert_eq!(
            lua_string_match(&[sv("hello world"), sv("()world()")]).unwrap(),
            vecv([iv(7), iv(12)])
        );
        assert_eq!(lua_string_match(&[sv("hello"), sv("()")]).unwrap(), iv(1));
        // backreferences %1..%9
        assert_eq!(
            lua_string_match(&[sv("hello hello"), sv("(%a+) %1")]).unwrap(),
            sv("hello")
        );
        assert_eq!(
            lua_string_match(&[sv("hello world"), sv("(%a+) %1")]).unwrap(),
            bv(false)
        );
        assert_eq!(
            lua_string_match(&[sv("'quoted'"), sv("(['\"])(.-)%1")]).unwrap(),
            vecv([sv("'"), sv("quoted")])
        );
        assert_eq!(
            lua_string_match(&[sv("abc"), sv("()%1")]).unwrap(),
            bv(false)
        );
    }

    #[test]
    fn test_gmatch() {
        assert_eq!(
            lua_string_gmatch(&[sv("one two three"), sv("%a+")]).unwrap(),
            vecv([sv("one"), sv("two"), sv("three")])
        );
        assert_eq!(
            lua_string_gmatch(&[sv("a=1, b=2, c=3"), sv("(%a+)=(%d+)")]).unwrap(),
            vecv([
                vecv([sv("a"), sv("1")]),
                vecv([sv("b"), sv("2")]),
                vecv([sv("c"), sv("3")]),
            ])
        );
        // empty matches advance by 1 without infinite loop
        assert_eq!(
            lua_string_gmatch(&[sv("abc"), sv("a*")]).unwrap(),
            vecv([sv("a"), sv(""), sv(""), sv("")])
        );
        assert_eq!(
            lua_string_gmatch(&[sv("ab"), sv("")]).unwrap(),
            vecv([sv(""), sv(""), sv("")])
        );
        // Lua 5.1 gmatch does not anchor on `^`
        assert_eq!(lua_string_gmatch(&[sv("abc"), sv("^a")]).unwrap(), vecv([]));
        assert_eq!(
            lua_string_gmatch(&[sv("^abc"), sv("^a")]).unwrap(),
            vecv([sv("^a")])
        );
    }

    #[test]
    fn test_gsub_string_and_table() {
        assert_eq!(
            lua_string_gsub(&[sv("hello world"), sv("(%w+)"), sv("%1 %1")]).unwrap(),
            vecv([sv("hello hello world world"), iv(2)])
        );
        assert_eq!(
            lua_string_gsub(&[sv("hello world"), sv("(%w+)"), sv("%1 %1"), iv(1)]).unwrap(),
            vecv([sv("hello hello world"), iv(1)])
        );
        assert_eq!(
            lua_string_gsub(&[sv("hello world from Lua"), sv("(%w+)%s*(%w+)"), sv("%2 %1")])
                .unwrap(),
            vecv([sv("world hello Lua from"), iv(2)])
        );
        // %0 whole match and %% literal
        assert_eq!(
            lua_string_gsub(&[sv("abc"), sv("%a"), sv("[%0%%]")]).unwrap(),
            vecv([sv("[a%][b%][c%]"), iv(3)])
        );
        // %1 without captures refers to whole match
        assert_eq!(
            lua_string_gsub(&[sv("abc"), sv("a"), sv("[%1]")]).unwrap(),
            vecv([sv("[a]bc"), iv(1)])
        );
        // empty matches in Lua 5.1 gsub
        assert_eq!(
            lua_string_gsub(&[sv("abc"), sv("a*"), sv("X")]).unwrap(),
            vecv([sv("XXbXcX"), iv(4)])
        );
        assert_eq!(
            lua_string_gsub(&[sv("abc"), sv(""), sv("X")]).unwrap(),
            vecv([sv("XaXbXcX"), iv(4)])
        );
        // anchored gsub
        assert_eq!(
            lua_string_gsub(&[sv("aaa"), sv("^a"), sv("X")]).unwrap(),
            vecv([sv("Xaa"), iv(1)])
        );
        // max_n = 0
        assert_eq!(
            lua_string_gsub(&[sv("aaa"), sv("a"), sv("X"), iv(0)]).unwrap(),
            vecv([sv("aaa"), iv(0)])
        );
        // HashMapV replacement
        let tbl = mapv([
            (sv("name"), sv("lua")),
            (sv("version"), fv(5.1)),
            (sv("count"), iv(3)),
            (sv("keep_false"), bv(false)),
            (sv("keep_nil"), SteelVal::Void),
        ]);
        assert_eq!(
            lua_string_gsub(&[
                sv("$name-$version-$count-$keep_false-$keep_nil-$missing"),
                sv("%$(%w+)"),
                tbl,
            ])
            .unwrap(),
            vecv([sv("lua-5.1-3-$keep_false-$keep_nil-$missing"), iv(6)])
        );
    }

    #[test]
    fn test_string_format() {
        // integers
        assert_eq!(
            lua_string_format(&[sv("%d %i"), iv(42), iv(-7)]).unwrap(),
            sv("42 -7")
        );
        assert_eq!(
            lua_string_format(&[sv("%+d % d"), iv(5), iv(5)]).unwrap(),
            sv("+5  5")
        );
        assert_eq!(
            lua_string_format(&[sv("%05d"), iv(42)]).unwrap(),
            sv("00042")
        );
        assert_eq!(
            lua_string_format(&[sv("%05d"), iv(-42)]).unwrap(),
            sv("-0042")
        );
        assert_eq!(
            lua_string_format(&[sv("%-5d|"), iv(42)]).unwrap(),
            sv("42   |")
        );
        assert_eq!(
            lua_string_format(&[sv("%.0d|%5.0d"), iv(0), iv(0)]).unwrap(),
            sv("|     ")
        );
        assert_eq!(
            lua_string_format(&[sv("%.4d"), iv(42)]).unwrap(),
            sv("0042")
        );
        // unsigned / hex / octal
        assert_eq!(lua_string_format(&[sv("%u"), iv(42)]).unwrap(), sv("42"));
        assert_eq!(
            lua_string_format(&[sv("%u"), iv(-1)]).unwrap(),
            sv("18446744073709551615")
        );
        assert_eq!(
            lua_string_format(&[sv("%o %#o %#o"), iv(8), iv(8), iv(0)]).unwrap(),
            sv("10 010 0")
        );
        assert_eq!(
            lua_string_format(&[
                sv("%x %X %#x %#X %#x"),
                iv(255),
                iv(255),
                iv(255),
                iv(255),
                iv(0)
            ])
            .unwrap(),
            sv("ff FF 0xff 0XFF 0")
        );
        // floats
        assert_eq!(
            lua_string_format(&[sv("%.2f"), fv(core::f64::consts::PI)]).unwrap(),
            sv("3.14")
        );
        assert_eq!(
            lua_string_format(&[sv("%#.0f"), fv(3.0)]).unwrap(),
            sv("3.")
        );
        assert_eq!(
            lua_string_format(&[sv("%e"), fv(1234.5)]).unwrap(),
            sv("1.234500e+03")
        );
        assert_eq!(
            lua_string_format(&[sv("%E"), fv(0.0012)]).unwrap(),
            sv("1.200000E-03")
        );
        assert_eq!(
            lua_string_format(&[
                sv("%g %#g %g %g"),
                fv(100.0),
                fv(100.0),
                fv(0.00001),
                fv(1234567.0)
            ])
            .unwrap(),
            sv("100 100.000 1e-05 1.23457e+06")
        );
        // %c, %s, %%, %q
        assert_eq!(
            lua_string_format(&[sv("%c%c%c"), iv(65), iv(66), iv(67)]).unwrap(),
            sv("ABC")
        );
        assert_eq!(
            lua_string_format(&[sv("%5s|%-5s|%.3s"), sv("hi"), sv("hi"), sv("hello")]).unwrap(),
            sv("   hi|hi   |hel")
        );
        assert_eq!(
            lua_string_format(&[sv("%s %s %s"), iv(10), bv(true), SteelVal::Void]).unwrap(),
            sv("10 true nil")
        );
        assert_eq!(lua_string_format(&[sv("100%%")]).unwrap(), sv("100%"));
        assert_eq!(
            lua_string_format(&[sv("%q"), sv("a\"b\\c\nd\re\0f\x001\x01")]).unwrap(),
            sv("\"a\\\"b\\\\c\\\nd\\13e\\0f\\0001\\1\"")
        );
    }

    #[test]
    fn test_error_cases() {
        assert!(lua_string_match(&[sv("abc"), sv("%")]).is_err());
        assert!(lua_string_match(&[sv("abc"), sv("[abc")]).is_err());
        assert!(lua_string_match(&[sv("abc"), sv("(abc")]).is_err());
        assert!(lua_string_match(&[sv("abc"), sv("abc)")]).is_err());
        assert!(lua_string_match(&[sv("abc"), sv("%1")]).is_err());
        assert!(lua_string_match(&[sv("abc"), sv("%b")]).is_err());
        assert!(lua_string_match(&[sv("abc"), sv("%ba")]).is_err());
        assert!(lua_string_match(&[sv("abc"), sv("%fa")]).is_err());
        assert!(lua_string_gsub(&[sv("abc"), sv("(a)"), sv("%2")]).is_err());
        assert!(lua_string_format(&[sv("%z"), iv(1)]).is_err());
        assert!(lua_string_format(&[sv("%d")]).is_err());
        // > 32 captures
        let too_many = "()".repeat(33);
        assert!(lua_string_match(&[sv("abc"), sv(&too_many)]).is_err());
    }

    #[test]
    fn test_byte_level_primitives() {
        // string/byte-len
        assert_eq!(lua_string_byte_len(&[sv("")]).unwrap(), iv(0));
        assert_eq!(lua_string_byte_len(&[sv("hello")]).unwrap(), iv(5));
        assert_eq!(lua_string_byte_len(&[sv("é")]).unwrap(), iv(2));
        assert_eq!(lua_string_byte_len(&[sv("한글")]).unwrap(), iv(6));

        // string/sub
        assert_eq!(lua_string_sub(&[sv("abc"), iv(2)]).unwrap(), sv("bc"));
        assert_eq!(lua_string_sub(&[sv("abc"), iv(-2)]).unwrap(), sv("bc"));
        assert_eq!(lua_string_sub(&[sv("abc"), iv(2), iv(1)]).unwrap(), sv(""));
        assert_eq!(
            lua_string_sub(&[sv("abc"), iv(-100), iv(100)]).unwrap(),
            sv("abc")
        );
        assert_eq!(
            lua_string_sub(&[sv("abc"), iv(0), iv(2)]).unwrap(),
            sv("ab")
        );
        assert_eq!(lua_string_sub(&[sv("abc"), iv(1), iv(0)]).unwrap(), sv(""));
        assert_eq!(
            lua_string_sub(&[sv("hello"), iv(2), iv(4)]).unwrap(),
            sv("ell")
        );

        // string/byte
        assert_eq!(lua_string_byte(&[sv("abc")]).unwrap(), iv(97));
        assert_eq!(lua_string_byte(&[sv("abc"), iv(2)]).unwrap(), iv(98));
        assert_eq!(lua_string_byte(&[sv("abc"), iv(-1)]).unwrap(), iv(99));
        assert_eq!(
            lua_string_byte(&[sv("abc"), iv(1), iv(3)]).unwrap(),
            vecv([iv(97), iv(98), iv(99)])
        );
        assert_eq!(
            lua_string_byte(&[sv("abc"), iv(2), iv(1)]).unwrap(),
            bv(false)
        );
        assert_eq!(lua_string_byte(&[sv("abc"), iv(0)]).unwrap(), bv(false));
        assert_eq!(lua_string_byte(&[sv("abc"), iv(4)]).unwrap(), bv(false));
        assert_eq!(
            lua_string_byte(&[sv("abc"), iv(-100), iv(2)]).unwrap(),
            vecv([iv(97), iv(98)])
        );
        assert_eq!(lua_string_byte(&[sv("")]).unwrap(), bv(false));

        // string/char
        assert_eq!(lua_string_char(&[]).unwrap(), sv(""));
        assert_eq!(
            lua_string_char(&[iv(65), iv(66), iv(67)]).unwrap(),
            sv("ABC")
        );
        assert_eq!(lua_string_char(&[iv(0xC3), iv(0xA9)]).unwrap(), sv("é"));
        assert!(lua_string_char(&[iv(-1)]).is_err());
        assert!(lua_string_char(&[iv(256)]).is_err());

        // string/rep
        assert_eq!(lua_string_rep(&[sv("ab"), iv(3)]).unwrap(), sv("ababab"));
        assert_eq!(lua_string_rep(&[sv("ab"), iv(0)]).unwrap(), sv(""));
        assert_eq!(lua_string_rep(&[sv("ab"), iv(-2)]).unwrap(), sv(""));
        assert_eq!(lua_string_rep(&[sv(""), iv(5)]).unwrap(), sv(""));
    }

    #[test]
    fn test_callable_gsub_and_aliases_via_engine() {
        use steel::steel_vm::engine::Engine;

        let mut engine = Engine::new_base();
        engine.register_module(build_string_module());
        let before_refs = crate::steel::live_ref_count();

        let res = engine
            .compile_and_run_raw_program(
                r#"
                (require-builtin rvim/string)
                (define r1 (lua-gsub "hello world" "(%a+)" (lambda (w) (string-append "[" w "]"))))
                (define r2 (lua-gsub "a=1 b=2" "(%a+)=(%d+)" (lambda (k v) (string-append v ":" k))))
                (define r3 (lua-gsub "abc" "%a" (lambda (c) (if (equal? c "b") #f (string-append c c)))))
                (define r4 (lua-gsub "abc" "%a" (lambda (c) (lua-byte c))))
                (define r5 (lua-sub "hello" 2 4))
                (define r6 (lua-byte-len "é"))
                (define r7 (lua-char 65 66))
                (define r8 (lua-rep "xy" 3))
                (define r9 (lua-find "hello" "ell"))
                (define r10 (lua-match "abc123" "%d+"))
                (define r11 (lua-gmatch "a b" "%a+"))
                (define r12 (lua-format "%04d" 7))
                (vector r1 r2 r3 r4 r5 r6 r7 r8 r9 r10 r11 r12)
                "#,
            )
            .expect("Steel program with rvim/string aliases and callable lua-gsub failed");

        let last = res.last().expect("expected final vector result");
        assert_eq!(
            *last,
            vecv([
                vecv([sv("[hello] [world]"), iv(2)]),
                vecv([sv("1:a 2:b"), iv(2)]),
                vecv([sv("aabcc"), iv(3)]),
                vecv([sv("979899"), iv(3)]),
                sv("ell"),
                iv(2),
                sv("AB"),
                sv("xyxyxy"),
                vecv([iv(2), iv(4)]),
                sv("123"),
                vecv([sv("a"), sv("b")]),
                sv("0007"),
            ])
        );
        assert_eq!(
            crate::steel::live_ref_count(),
            before_refs,
            "callable lua-gsub must not leak Steel refs"
        );
    }

    #[test]
    fn test_build_string_module() {
        let m = build_string_module();
        assert_eq!(m.name().as_ref(), "rvim/string");
    }
}
