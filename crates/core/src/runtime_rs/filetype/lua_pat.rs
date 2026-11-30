//! Pure-Rust Lua pattern matcher supporting the Lua 5.1/5.4 pattern language.
//!
//! Supports anchors (`^`, `$`), character classes (`%a %c %d %g %l %p %s %u %w %x %z`
//! and negated uppercase counterparts), escaped literals (`%.`, `%-`, `%%`, etc.),
//! character sets (`[...]`, `[^...]`, ranges `a-z`), quantifiers (`*`, `+`, `-`, `?`),
//! captures (`(...)`), backreferences (`%1`..`%9`), balanced matches (`%bxy`),
//! frontier patterns (`%f[set]`), `find`, `match_first`, `captures`, `gsub`, and `pesc`.

/// Escapes all Lua pattern magic characters (`^$()%.[]*+-?`) with `%`.
pub fn pesc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        if is_magic(ch) {
            out.push('%');
        }
        out.push(ch);
    }
    out
}

fn is_magic(ch: char) -> bool {
    matches!(
        ch,
        '^' | '$' | '(' | ')' | '%' | '.' | '[' | ']' | '*' | '+' | '-' | '?'
    )
}

/// Finds the first match of `pattern` in `haystack`, returning `(start, end)` byte offsets.
pub fn find(haystack: &str, pattern: &str) -> Option<(usize, usize)> {
    find_captures(haystack, pattern).map(|(s, e, _)| (s, e))
}

/// Finds the first match of `pattern` in `haystack`, returning `(start, end, captures)`.
pub fn find_captures(haystack: &str, pattern: &str) -> Option<(usize, usize, Vec<String>)> {
    let s = haystack.as_bytes();
    let p = pattern.as_bytes();
    let (anchored, p_start) = if p.first() == Some(&b'^') {
        (true, 1)
    } else {
        (false, 0)
    };

    let mut pos = 0usize;
    loop {
        let mut ms = MatchState::new(s, p);
        if let Some(end) = ms.match_from(pos, p_start) {
            let caps = ms.extract_captures(haystack);
            return Some((pos, end, caps));
        }
        if anchored || pos >= s.len() {
            return None;
        }
        pos += 1;
    }
}

fn slice_lossy(haystack: &str, start: usize, end: usize) -> String {
    let clamped_end = end.min(haystack.len());
    let clamped_start = start.min(clamped_end);
    haystack.get(clamped_start..clamped_end).map_or_else(
        || String::from_utf8_lossy(&haystack.as_bytes()[clamped_start..clamped_end]).into_owned(),
        str::to_owned,
    )
}

/// Matches `pattern` against `haystack`, returning the first capture if any captures
/// exist, or the entire matched substring otherwise (matching Lua's `string.match`).
pub fn match_first(haystack: &str, pattern: &str) -> Option<String> {
    let (start, end, caps) = find_captures(haystack, pattern)?;
    if let Some(first) = caps.into_iter().next() {
        Some(first)
    } else {
        Some(slice_lossy(haystack, start, end))
    }
}

/// Matches `pattern` against `haystack`, returning all captures (or the whole match
/// if the pattern has no capture groups).
pub fn captures(haystack: &str, pattern: &str) -> Option<Vec<String>> {
    let (start, end, caps) = find_captures(haystack, pattern)?;
    if caps.is_empty() {
        Some(vec![slice_lossy(haystack, start, end)])
    } else {
        Some(caps)
    }
}

/// Decides `find(haystack, pattern).is_some()` without the interpreter when `pattern` is literal
/// runs joined by `.*`, with an optional leading `^` and trailing `$` (`/debian/control$`,
/// `^%.profile`, `/etc/.*%.conf$`). Returns `None` for any other pattern. A literal is a
/// non-magic byte or `%` plus a non-alphanumeric byte. Placing each run at its leftmost spot
/// after the previous one gives the same answer as `find`, because `.*` accepts any gap.
#[inline(never)]
pub fn literal_find(haystack: &str, pattern: &str) -> Option<bool> {
    let s = haystack.as_bytes();
    let mut p = pattern.as_bytes();
    let anchored = p.first() == Some(&b'^');
    if anchored {
        p = &p[1..];
    }
    // Validate, and drop a final `$` anchor.
    let mut i = 0usize;
    let mut end_anchored = false;
    while i < p.len() {
        match p[i] {
            b'%' if p.get(i + 1).is_some_and(|c| !c.is_ascii_alphanumeric()) => i += 2,
            b'.' if p.get(i + 1) == Some(&b'*') => i += 2,
            b'$' if i + 1 == p.len() => {
                end_anchored = true;
                break;
            }
            c if is_magic(c as char) => return None,
            _ => i += 1,
        }
    }

    let mut rest = &p[..i];
    let mut at = 0usize;
    let mut first = true;
    loop {
        let (run, next) = split_run(rest);
        let len = literal_len(run);
        let start = if next.is_none() && end_anchored {
            match s.len().checked_sub(len) {
                Some(start) if start >= at && !(first && anchored && start != 0) => start,
                _ => return Some(false),
            }
        } else if first && anchored {
            0
        } else {
            match (at..=s.len().saturating_sub(len)).find(|&pos| literal_at(s, pos, run)) {
                Some(pos) => pos,
                None => return Some(false),
            }
        };
        if !literal_at(s, start, run) {
            return Some(false);
        }
        let Some(next) = next else {
            return Some(true);
        };
        at = start + len;
        rest = next;
        first = false;
    }
}

/// Splits a validated [`literal_find`] pattern at its first `.*`.
fn split_run(p: &[u8]) -> (&[u8], Option<&[u8]>) {
    let mut i = 0usize;
    while i < p.len() {
        match p[i] {
            b'%' => i += 2,
            b'.' => return (&p[..i], Some(&p[i + 2..])),
            _ => i += 1,
        }
    }
    (p, None)
}

/// Unescaped byte length of a literal run (`%.` counts as one byte).
fn literal_len(run: &[u8]) -> usize {
    let (mut i, mut len) = (0usize, 0usize);
    while i < run.len() {
        i += if run[i] == b'%' { 2 } else { 1 };
        len += 1;
    }
    len
}

/// Whether the unescaped literal `run` occurs in `s` at byte `pos`.
fn literal_at(s: &[u8], mut pos: usize, run: &[u8]) -> bool {
    let mut i = 0usize;
    while i < run.len() {
        if run[i] == b'%' {
            i += 1;
        }
        if s.get(pos) != Some(&run[i]) {
            return false;
        }
        pos += 1;
        i += 1;
    }
    true
}

/// Checks whether `haystack` matches any pattern in `patterns`.
pub fn find_any(haystack: &str, patterns: &[&str]) -> bool {
    patterns.iter().any(|pat| find(haystack, pat).is_some())
}

/// Substitutes matches of `pattern` in `haystack` with replacement template `repl`
/// (supporting `%0`..`%9` and `%%`), up to `max_reps` times.
pub fn gsub(haystack: &str, pattern: &str, repl: &str, max_reps: Option<usize>) -> String {
    gsub_with(haystack, pattern, max_reps, |whole, caps| {
        let mut out = String::with_capacity(repl.len());
        let bytes = repl.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'%' && i + 1 < bytes.len() {
                let next = bytes[i + 1];
                if next == b'%' {
                    out.push('%');
                    i += 2;
                } else if next == b'0' {
                    out.push_str(whole);
                    i += 2;
                } else if next.is_ascii_digit() {
                    let idx = (next - b'1') as usize;
                    if let Some(c) = caps.get(idx) {
                        out.push_str(c);
                    }
                    i += 2;
                } else {
                    let ch = repl[i + 1..].chars().next().unwrap();
                    out.push(ch);
                    i += 1 + ch.len_utf8();
                }
            } else {
                let ch = repl[i..].chars().next().unwrap();
                out.push(ch);
                i += ch.len_utf8();
            }
        }
        out
    })
}

/// Substitutes matches of `pattern` in `haystack` using a callback `f(whole_match, captures)`.
pub fn gsub_with<F>(haystack: &str, pattern: &str, max_reps: Option<usize>, mut f: F) -> String
where
    F: FnMut(&str, &[String]) -> String,
{
    let s = haystack.as_bytes();
    let p = pattern.as_bytes();
    let (anchored, p_start) = if p.first() == Some(&b'^') {
        (true, 1)
    } else {
        (false, 0)
    };
    let limit = max_reps.unwrap_or(usize::MAX);
    let mut out = Vec::with_capacity(haystack.len());
    let mut pos = 0usize;
    let mut last_match_end: Option<usize> = None;
    let mut count = 0usize;

    while count < limit {
        let mut ms = MatchState::new(s, p);
        let matched = ms.match_from(pos, p_start);
        if let Some(end) = matched {
            // Avoid matching empty string twice at the exact same position after a non-empty match.
            if Some(end) != last_match_end || end > pos {
                let whole = slice_lossy(haystack, pos, end);
                let caps = ms.extract_captures(haystack);
                out.extend_from_slice(f(&whole, &caps).as_bytes());
                count += 1;
                last_match_end = Some(end);
                if end > pos {
                    pos = end;
                    if anchored {
                        break;
                    }
                    continue;
                }
            }
        }
        if anchored || pos >= s.len() {
            break;
        }
        out.push(s[pos]);
        pos += 1;
    }

    if pos < s.len() {
        out.extend_from_slice(&s[pos..]);
    }
    String::from_utf8(out).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
}

#[derive(Debug, Clone, Copy)]
struct Capture {
    init: usize,
    len: CaptureLen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CaptureLen {
    Unfinished,
    Position,
    Len(usize),
}

struct MatchState<'a> {
    s: &'a [u8],
    p: &'a [u8],
    captures: Vec<Capture>,
    depth: usize,
}

const MAX_RECURSION: usize = 200;

impl<'a> MatchState<'a> {
    fn new(s: &'a [u8], p: &'a [u8]) -> Self {
        Self {
            s,
            p,
            captures: Vec::new(),
            depth: 0,
        }
    }

    fn extract_captures(&self, haystack: &str) -> Vec<String> {
        self.captures
            .iter()
            .filter_map(|cap| match cap.len {
                CaptureLen::Len(len) => {
                    let end = (cap.init + len).min(haystack.len());
                    haystack.get(cap.init..end).map(str::to_owned)
                }
                CaptureLen::Position => Some((cap.init + 1).to_string()),
                CaptureLen::Unfinished => None,
            })
            .collect()
    }

    fn match_from(&mut self, mut si: usize, mut pi: usize) -> Option<usize> {
        if self.depth >= MAX_RECURSION {
            return None;
        }
        self.depth += 1;
        let res = self.match_loop(&mut si, &mut pi);
        self.depth -= 1;
        res
    }

    fn match_loop(&mut self, si: &mut usize, pi: &mut usize) -> Option<usize> {
        loop {
            if *pi >= self.p.len() {
                return Some(*si);
            }
            match self.p[*pi] {
                b'(' => {
                    if self.p.get(*pi + 1) == Some(&b')') {
                        return self.start_capture(*si, *pi + 2, CaptureLen::Position);
                    }
                    return self.start_capture(*si, *pi + 1, CaptureLen::Unfinished);
                }
                b')' => {
                    return self.end_capture(*si, *pi + 1);
                }
                b'$' if *pi + 1 == self.p.len() => {
                    return (*si == self.s.len()).then_some(*si);
                }
                b'%' => match self.p.get(*pi + 1) {
                    Some(&b'b') => {
                        let next_si = self.match_balance(*si, *pi + 2)?;
                        *si = next_si;
                        *pi += 4;
                    }
                    Some(&b'f') => {
                        if self.p.get(*pi + 2) != Some(&b'[') {
                            return None;
                        }
                        let ep = self.class_end(*pi + 2);
                        let prev = if *si == 0 { 0 } else { self.s[*si - 1] };
                        let curr = if *si < self.s.len() { self.s[*si] } else { 0 };
                        if !self.match_bracket_class(prev, *pi + 2, ep - 1)
                            && self.match_bracket_class(curr, *pi + 2, ep - 1)
                        {
                            *pi = ep;
                        } else {
                            return None;
                        }
                    }
                    Some(&d) if (b'1'..=b'9').contains(&d) => {
                        let next_si = self.match_backref(*si, (d - b'1') as usize)?;
                        *si = next_si;
                        *pi += 2;
                    }
                    _ => {
                        return self.match_class_item(*si, *pi);
                    }
                },
                _ => {
                    return self.match_class_item(*si, *pi);
                }
            }
        }
    }

    fn match_class_item(&mut self, si: usize, pi: usize) -> Option<usize> {
        let ep = self.class_end(pi);
        let matched = si < self.s.len() && self.single_match(self.s[si], pi, ep);
        match self.p.get(ep) {
            Some(&b'?') => {
                if matched {
                    let saved = self.captures.clone();
                    if let Some(res) = self.match_from(si + 1, ep + 1) {
                        return Some(res);
                    }
                    self.captures = saved;
                }
                self.match_from(si, ep + 1)
            }
            Some(&b'+') => {
                if matched {
                    self.max_expand(si + 1, pi, ep)
                } else {
                    None
                }
            }
            Some(&b'*') => self.max_expand(si, pi, ep),
            Some(&b'-') => self.min_expand(si, pi, ep),
            _ => {
                if matched {
                    self.match_from(si + 1, ep)
                } else {
                    None
                }
            }
        }
    }

    fn max_expand(&mut self, si: usize, pi: usize, ep: usize) -> Option<usize> {
        let mut i = 0usize;
        while si + i < self.s.len() && self.single_match(self.s[si + i], pi, ep) {
            i += 1;
        }
        loop {
            let saved = self.captures.clone();
            if let Some(res) = self.match_from(si + i, ep + 1) {
                return Some(res);
            }
            self.captures = saved;
            if i == 0 {
                return None;
            }
            i -= 1;
        }
    }

    fn min_expand(&mut self, mut si: usize, pi: usize, ep: usize) -> Option<usize> {
        loop {
            let saved = self.captures.clone();
            if let Some(res) = self.match_from(si, ep + 1) {
                return Some(res);
            }
            self.captures = saved;
            if si < self.s.len() && self.single_match(self.s[si], pi, ep) {
                si += 1;
            } else {
                return None;
            }
        }
    }

    fn start_capture(&mut self, si: usize, pi: usize, kind: CaptureLen) -> Option<usize> {
        let idx = self.captures.len();
        self.captures.push(Capture {
            init: si,
            len: kind,
        });
        let res = self.match_from(si, pi);
        if res.is_none() {
            self.captures.truncate(idx);
        }
        res
    }

    fn end_capture(&mut self, si: usize, pi: usize) -> Option<usize> {
        let idx = self
            .captures
            .iter()
            .rposition(|c| c.len == CaptureLen::Unfinished)?;
        let prev_len = self.captures[idx].len;
        self.captures[idx].len = CaptureLen::Len(si.saturating_sub(self.captures[idx].init));
        let res = self.match_from(si, pi);
        if res.is_none() {
            self.captures[idx].len = prev_len;
        }
        res
    }

    fn match_backref(&self, si: usize, idx: usize) -> Option<usize> {
        let cap = self.captures.get(idx)?;
        let CaptureLen::Len(len) = cap.len else {
            return None;
        };
        if si + len <= self.s.len() && self.s[si..si + len] == self.s[cap.init..cap.init + len] {
            Some(si + len)
        } else {
            None
        }
    }

    fn match_balance(&self, si: usize, pi: usize) -> Option<usize> {
        if pi + 1 >= self.p.len() || si >= self.s.len() {
            return None;
        }
        let open = self.p[pi];
        let close = self.p[pi + 1];
        if self.s[si] != open {
            return None;
        }
        let mut count = 1usize;
        let mut i = si + 1;
        while i < self.s.len() {
            if self.s[i] == close {
                count -= 1;
                if count == 0 {
                    return Some(i + 1);
                }
            } else if self.s[i] == open {
                count += 1;
            }
            i += 1;
        }
        None
    }

    fn class_end(&self, pi: usize) -> usize {
        match self.p[pi] {
            b'%' => (pi + 2).min(self.p.len()),
            b'[' => {
                let mut i = pi + 1;
                if self.p.get(i) == Some(&b'^') {
                    i += 1;
                }
                if self.p.get(i) == Some(&b']') {
                    i += 1;
                }
                while i < self.p.len() && self.p[i] != b']' {
                    if self.p[i] == b'%' && i + 1 < self.p.len() {
                        i += 2;
                    } else {
                        i += 1;
                    }
                }
                (i + 1).min(self.p.len())
            }
            _ => pi + 1,
        }
    }

    fn single_match(&self, c: u8, pi: usize, ep: usize) -> bool {
        match self.p[pi] {
            b'.' => true,
            b'%' => {
                if pi + 1 < self.p.len() {
                    match_class(c, self.p[pi + 1])
                } else {
                    false
                }
            }
            b'[' => self.match_bracket_class(c, pi, ep.saturating_sub(1)),
            lit => c == lit,
        }
    }

    fn match_bracket_class(&self, c: u8, mut pi: usize, ec: usize) -> bool {
        let mut sig = true;
        if self.p.get(pi + 1) == Some(&b'^') {
            sig = false;
            pi += 1;
        }
        let mut i = pi + 1;
        while i < ec {
            if self.p[i] == b'%' && i + 1 < ec {
                i += 1;
                if match_class(c, self.p[i]) {
                    return sig;
                }
            } else if i + 2 < ec && self.p[i + 1] == b'-' {
                let start = self.p[i];
                let end = self.p[i + 2];
                if start <= c && c <= end {
                    return sig;
                }
                i += 2;
            } else if self.p[i] == c {
                return sig;
            }
            i += 1;
        }
        !sig
    }
}

fn match_class(c: u8, cl: u8) -> bool {
    let res = match cl.to_ascii_lowercase() {
        b'a' => c.is_ascii_alphabetic(),
        b'c' => c.is_ascii_control(),
        b'd' => c.is_ascii_digit(),
        b'g' => c.is_ascii_graphic(),
        b'l' => c.is_ascii_lowercase(),
        b'p' => c.is_ascii_punctuation(),
        b's' => matches!(c, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c),
        b'u' => c.is_ascii_uppercase(),
        b'w' => c.is_ascii_alphanumeric(),
        b'x' => c.is_ascii_hexdigit(),
        b'z' => c == 0,
        _ => return c == cl,
    };
    if cl.is_ascii_lowercase() { res } else { !res }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf8_byte_matches_and_replacements_do_not_panic() {
        assert!(match_first("한글", ".").is_some());
        assert!(match_first("한글", "[^a]").is_some());
        assert!(captures("한글", ".").is_some());
        assert_eq!(gsub("한글", ".", "x", None), "xxxxxx");
        assert_eq!(gsub("abc", "a", "%한", None), "한bc");
    }
}
