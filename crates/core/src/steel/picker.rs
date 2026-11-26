//! Native Rust picker engine for Steel (`rvim/picker`).
//!
//! Keeps candidate indexing, fuzzy filtering, diagnostic severity sorting,
//! record splitting, label sanitization, prefix stripping, and OSC 51 parsing
//! in contiguous Rust memory so interactive Steel pickers only wire UI state.

use std::borrow::Cow;
use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::HashMap;

use steel::HashMap as SteelMap;
use steel::gc::Gc;
use steel::rerrs::ErrorKind;
use steel::rvals::SteelHashMap;
use steel::steel_vm::builtin::{
    Arity, BuiltInFunctionType, BuiltInModule, NativeFunctionDefinition,
};
use steel::{SteelErr, SteelVal};

const DEFAULT_LIMIT: usize = 200;

const DIAG_ERROR: u8 = 1;
const DIAG_WARN: u8 = 2;
const DIAG_INFO: u8 = 3;
const DIAG_HINT: u8 = 4;
const DIAG_NONE: u8 = 5;

#[derive(Clone)]
struct IndexedItem {
    label: String,
    label_lower: Vec<u8>,
    sanitized: String,
    diag_rank: u8,
    order: i64,
    payload: SteelVal,
}

struct PickerSession {
    items: Vec<IndexedItem>,
    last_matches: Vec<usize>,
    sort_diagnostics: Option<bool>,
}

thread_local! {
    static NEXT_SESSION_ID: RefCell<u64> = const { RefCell::new(1) };
    static SESSIONS: RefCell<HashMap<u64, PickerSession>> = RefCell::new(HashMap::new());
}

fn diag_rank_of(ty: &str) -> u8 {
    match ty {
        "E" => DIAG_ERROR,
        "W" => DIAG_WARN,
        "I" => DIAG_INFO,
        "N" => DIAG_HINT,
        _ => DIAG_NONE,
    }
}

fn diag_hl_group(rank: u8) -> Option<&'static str> {
    match rank {
        DIAG_ERROR => Some("NopackPickerError"),
        DIAG_WARN => Some("NopackPickerWarn"),
        DIAG_INFO => Some("NopackPickerInfo"),
        DIAG_HINT => Some("NopackPickerHint"),
        _ => None,
    }
}

fn sanitize_control_chars(s: &str) -> Cow<'_, str> {
    if !s.bytes().any(|b| b < 0x20 || b == 0x7f) {
        return Cow::Borrowed(s);
    }
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        if ch.is_ascii_control() {
            out.push(' ');
        } else {
            out.push(ch);
        }
    }
    Cow::Owned(out)
}

#[inline]
fn is_separator(b: u8) -> bool {
    matches!(
        b,
        b'/' | b'\\' | b'_' | b'-' | b'.' | b' ' | b':' | b'(' | b')' | b'[' | b']'
    )
}

/// Fast Vim-like fuzzy subsequence scorer on UTF-8 bytes.
///
/// Rejects non-matching candidates in a single forward pass with zero heap
/// allocation, then scores boundary, camelCase, consecutive, and exact-case
/// matches while penalizing gaps and leading offset.
pub(crate) fn fuzzy_score(
    haystack_orig: &[u8],
    haystack_lower: &[u8],
    needle_orig: &[u8],
    needle_lower: &[u8],
) -> Option<i32> {
    if needle_lower.is_empty() {
        return Some(0);
    }
    if needle_lower.len() > haystack_lower.len() {
        return None;
    }

    // Fast greedy forward match + score. For short queries (<= 64 bytes),
    // compute exact match positions on the stack.
    let mut score: i32 = 0;
    let mut h_idx: usize = 0;
    let mut prev_match: Option<usize> = None;

    for (n_idx, &nb) in needle_lower.iter().enumerate() {
        let mut found = None;
        let mut best_pos = None;
        let mut best_local = i32::MIN;

        // Scan forward from h_idx; prefer boundary/consecutive hits on the first
        // few occurrences to keep O(N) worst-case cost.
        let mut scan = h_idx;
        let mut seen = 0usize;
        while scan < haystack_lower.len() {
            if haystack_lower[scan] == nb {
                if found.is_none() {
                    found = Some(scan);
                }
                let mut local = 10;
                if let Some(prev) = prev_match {
                    if scan == prev + 1 {
                        local += 15;
                    } else {
                        let gap = (scan - prev - 1).min(12) as i32;
                        local -= gap * 2;
                    }
                } else {
                    local -= (scan.min(20)) as i32;
                }
                if scan == 0 {
                    local += 20;
                } else {
                    let prev_b = haystack_orig[scan - 1];
                    if is_separator(prev_b) {
                        local += 18;
                    } else if prev_b.is_ascii_lowercase()
                        && haystack_orig[scan].is_ascii_uppercase()
                    {
                        local += 14;
                    }
                }
                if haystack_orig[scan] == needle_orig[n_idx] {
                    local += 2;
                }
                if local > best_local {
                    best_local = local;
                    best_pos = Some(scan);
                }
                seen += 1;
                if seen >= 4 || local >= 35 {
                    break;
                }
            }
            scan += 1;
        }

        let pos = best_pos.or(found)?;
        // Verify remaining needle bytes still fit after `pos`; if not, fall back
        // to the earliest occurrence `found`.
        let remaining = needle_lower.len() - n_idx - 1;
        let chosen = if pos + remaining < haystack_lower.len() {
            pos
        } else {
            let first = found?;
            if first + remaining >= haystack_lower.len() {
                return None;
            }
            first
        };

        score += if chosen == pos { best_local } else { 10 };
        prev_match = Some(chosen);
        h_idx = chosen + 1;
    }

    // Mild preference for shorter candidates on tie.
    score -= (haystack_lower.len().min(512) / 16) as i32;
    Some(score)
}

fn to_ascii_lower_bytes(s: &str) -> Vec<u8> {
    s.bytes().map(|b| b.to_ascii_lowercase()).collect()
}

fn extract_hash_string<'a>(val: &'a SteelVal, key: &str) -> Option<&'a str> {
    let SteelVal::HashMapV(map) = val else {
        return None;
    };
    let k = SteelVal::StringV(key.into());
    match map.get(&k) {
        Some(SteelVal::StringV(s)) => Some(s.as_str()),
        _ => None,
    }
}

fn extract_hash_int(val: &SteelVal, key: &str) -> Option<i64> {
    let SteelVal::HashMapV(map) = val else {
        return None;
    };
    let k = SteelVal::StringV(key.into());
    match map.get(&k) {
        Some(SteelVal::IntV(n)) => Some(*n as i64),
        Some(SteelVal::NumV(f)) => Some(*f as i64),
        _ => None,
    }
}

fn extract_hash_bool(val: &SteelVal, key: &str) -> Option<bool> {
    let SteelVal::HashMapV(map) = val else {
        return None;
    };
    let k = SteelVal::StringV(key.into());
    match map.get(&k) {
        Some(SteelVal::BoolV(b)) => Some(*b),
        _ => None,
    }
}

fn collect_sequence(val: &SteelVal, fn_name: &str) -> Result<Vec<SteelVal>, SteelErr> {
    match val {
        SteelVal::ListV(list) => Ok(list.iter().cloned().collect()),
        SteelVal::VectorV(vec) => Ok(vec.iter().cloned().collect()),
        SteelVal::MutableVector(mv) => Ok(mv.borrow(|v| v.to_vec())),
        _ => Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            format!("{fn_name}: expected list or vector"),
        )),
    }
}

fn index_items(raw: &[SteelVal], key: &str) -> Vec<IndexedItem> {
    let mut out = Vec::with_capacity(raw.len());
    for (idx, val) in raw.iter().enumerate() {
        let label_str: Cow<'_, str> = match val {
            SteelVal::StringV(s) => Cow::Borrowed(s.as_str()),
            SteelVal::HashMapV(_) => match extract_hash_string(val, key) {
                Some(s) => Cow::Borrowed(s),
                None => Cow::Borrowed(""),
            },
            _ => Cow::Borrowed(""),
        };
        let label = label_str.into_owned();
        let label_lower = to_ascii_lower_bytes(&label);
        let sanitized = sanitize_control_chars(&label).into_owned();
        let diag_rank = extract_hash_string(val, "type")
            .map(diag_rank_of)
            .unwrap_or(DIAG_NONE);
        let order = extract_hash_int(val, "order").unwrap_or(idx as i64);
        out.push(IndexedItem {
            label,
            label_lower,
            sanitized,
            diag_rank,
            order,
            payload: val.clone(),
        });
    }
    out
}

fn match_indexed_items(
    items: &[IndexedItem],
    query: &str,
    limit: usize,
    sort_diagnostics: Option<bool>,
) -> Vec<usize> {
    let cap = if limit == 0 { items.len() } else { limit };
    if query.is_empty() {
        return (0..items.len().min(cap)).collect();
    }

    let needle_orig = query.as_bytes();
    let needle_lower = to_ascii_lower_bytes(query);

    let mut scored: Vec<(i32, usize)> = Vec::with_capacity(items.len().min(cap.saturating_mul(2)));
    for (idx, item) in items.iter().enumerate() {
        if let Some(sc) = fuzzy_score(
            item.label.as_bytes(),
            &item.label_lower,
            needle_orig,
            &needle_lower,
        ) {
            scored.push((sc, idx));
        }
    }

    let cmp_score = |a: &(i32, usize), b: &(i32, usize)| -> Ordering {
        b.0.cmp(&a.0)
            .then_with(|| items[a.1].label.len().cmp(&items[b.1].label.len()))
            .then_with(|| a.1.cmp(&b.1))
    };

    if cap < scored.len() {
        scored.select_nth_unstable_by(cap, cmp_score);
        scored.truncate(cap);
    }
    scored.sort_unstable_by(cmp_score);

    let mut indices: Vec<usize> = scored.into_iter().map(|(_, idx)| idx).collect();
    let should_sort_diag = match sort_diagnostics {
        Some(flag) => flag,
        None => indices
            .first()
            .is_some_and(|&i| items[i].diag_rank != DIAG_NONE),
    };
    if should_sort_diag {
        indices.sort_unstable_by(|&a, &b| {
            items[a]
                .diag_rank
                .cmp(&items[b].diag_rank)
                .then_with(|| items[a].order.cmp(&items[b].order))
                .then_with(|| a.cmp(&b))
        });
    }
    indices
}

fn parse_filter_opts(val: Option<&SteelVal>) -> Result<(String, usize, Option<bool>), SteelErr> {
    let Some(v) = val else {
        return Ok(("label".to_owned(), DEFAULT_LIMIT, None));
    };
    if matches!(v, SteelVal::BoolV(false)) {
        return Ok(("label".to_owned(), DEFAULT_LIMIT, None));
    }
    if !matches!(v, SteelVal::HashMapV(_)) {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "picker: opts must be a hash".into(),
        ));
    }
    let key = extract_hash_string(v, "key").unwrap_or("label").to_owned();
    let limit = extract_hash_int(v, "limit")
        .map(|n| n.max(0) as usize)
        .unwrap_or(DEFAULT_LIMIT);
    let sort_diag = extract_hash_bool(v, "sort_diagnostics");
    Ok((key, limit, sort_diag))
}

fn expect_session_id(val: &SteelVal, fn_name: &str) -> Result<u64, SteelErr> {
    match val {
        SteelVal::IntV(n) if *n > 0 => Ok(*n as u64),
        _ => Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            format!("{fn_name}: expected positive integer picker handle"),
        )),
    }
}

fn picker_new(_args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let id = NEXT_SESSION_ID.with(|cell| {
        let mut next = cell.borrow_mut();
        let id = *next;
        *next = id.saturating_add(1);
        id
    });
    SESSIONS.with(|cell| {
        cell.borrow_mut().insert(
            id,
            PickerSession {
                items: Vec::new(),
                last_matches: Vec::new(),
                sort_diagnostics: None,
            },
        );
    });
    Ok(SteelVal::IntV(id as isize))
}

fn picker_close(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let id = expect_session_id(&args[0], "picker-close")?;
    let removed = SESSIONS.with(|cell| cell.borrow_mut().remove(&id).is_some());
    Ok(SteelVal::BoolV(removed))
}

fn picker_set_items(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let id = expect_session_id(&args[0], "picker-set-items")?;
    let raw = collect_sequence(&args[1], "picker-set-items")?;
    let (key, _limit, sort_diag) = parse_filter_opts(args.get(2))?;
    let indexed = index_items(&raw, &key);
    let count = indexed.len();
    SESSIONS.with(|cell| {
        let mut sessions = cell.borrow_mut();
        let Some(sess) = sessions.get_mut(&id) else {
            return Err(SteelErr::new(
                ErrorKind::Generic,
                format!("picker-set-items: unknown picker handle {id}"),
            ));
        };
        sess.items = indexed;
        sess.last_matches.clear();
        sess.sort_diagnostics = sort_diag;
        Ok(())
    })?;
    Ok(SteelVal::IntV(count as isize))
}

fn picker_query(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let id = expect_session_id(&args[0], "picker-query")?;
    let SteelVal::StringV(query) = &args[1] else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "picker-query: query must be a string".into(),
        ));
    };
    let limit = match args.get(2) {
        None | Some(SteelVal::BoolV(false)) => DEFAULT_LIMIT,
        Some(SteelVal::IntV(n)) => (*n).max(0) as usize,
        _ => {
            return Err(SteelErr::new(
                ErrorKind::TypeMismatch,
                "picker-query: limit must be an integer".into(),
            ));
        }
    };

    SESSIONS.with(|cell| {
        let mut sessions = cell.borrow_mut();
        let Some(sess) = sessions.get_mut(&id) else {
            return Err(SteelErr::new(
                ErrorKind::Generic,
                format!("picker-query: unknown picker handle {id}"),
            ));
        };
        let indices =
            match_indexed_items(&sess.items, query.as_str(), limit, sess.sort_diagnostics);
        let mut lines = Vec::with_capacity(indices.len());
        let mut highlights = Vec::new();
        for (row, &idx) in indices.iter().enumerate() {
            let item = &sess.items[idx];
            lines.push(SteelVal::StringV(item.sanitized.as_str().into()));
            if let Some(hl) = diag_hl_group(item.diag_rank) {
                highlights.push(SteelVal::ListV(
                    vec![SteelVal::IntV(row as isize), SteelVal::StringV(hl.into())].into(),
                ));
            }
        }
        let count = indices.len();
        sess.last_matches = indices;

        let mut out = SteelMap::new();
        out.insert(
            SteelVal::StringV("lines".into()),
            SteelVal::ListV(lines.into()),
        );
        out.insert(
            SteelVal::StringV("count".into()),
            SteelVal::IntV(count as isize),
        );
        out.insert(
            SteelVal::StringV("highlights".into()),
            SteelVal::ListV(highlights.into()),
        );
        Ok(SteelVal::HashMapV(SteelHashMap::from(Gc::new(out))))
    })
}

fn picker_get(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let id = expect_session_id(&args[0], "picker-get")?;
    let SteelVal::IntV(one_based) = &args[1] else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "picker-get: index must be a 1-based integer".into(),
        ));
    };
    if *one_based < 1 {
        return Ok(SteelVal::BoolV(false));
    }
    let pos = (*one_based - 1) as usize;
    SESSIONS.with(|cell| {
        let sessions = cell.borrow();
        let Some(sess) = sessions.get(&id) else {
            return Err(SteelErr::new(
                ErrorKind::Generic,
                format!("picker-get: unknown picker handle {id}"),
            ));
        };
        Ok(sess
            .last_matches
            .get(pos)
            .and_then(|&idx| sess.items.get(idx))
            .map(|item| item.payload.clone())
            .unwrap_or(SteelVal::BoolV(false)))
    })
}

fn picker_matches(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let id = expect_session_id(&args[0], "picker-matches")?;
    SESSIONS.with(|cell| {
        let sessions = cell.borrow();
        let Some(sess) = sessions.get(&id) else {
            return Err(SteelErr::new(
                ErrorKind::Generic,
                format!("picker-matches: unknown picker handle {id}"),
            ));
        };
        let items: Vec<SteelVal> = sess
            .last_matches
            .iter()
            .filter_map(|&idx| sess.items.get(idx).map(|it| it.payload.clone()))
            .collect();
        Ok(SteelVal::ListV(items.into()))
    })
}

fn picker_filter(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let raw = collect_sequence(&args[0], "picker-filter")?;
    let SteelVal::StringV(query) = &args[1] else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "picker-filter: query must be a string".into(),
        ));
    };
    let (key, limit, sort_diag) = parse_filter_opts(args.get(2))?;
    if query.is_empty() {
        let cap = if limit == 0 {
            raw.len()
        } else {
            limit.min(raw.len())
        };
        return Ok(SteelVal::ListV(raw[..cap].iter().cloned().collect()));
    }
    let indexed = index_items(&raw, &key);
    let indices = match_indexed_items(&indexed, query.as_str(), limit, sort_diag);
    let out: Vec<SteelVal> = indices
        .into_iter()
        .map(|idx| indexed[idx].payload.clone())
        .collect();
    Ok(SteelVal::ListV(out.into()))
}

fn picker_sort_diagnostics(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let mut raw = collect_sequence(&args[0], "picker-sort-diagnostics")?;
    let is_diag = raw
        .first()
        .and_then(|v| extract_hash_string(v, "type"))
        .is_some_and(|t| diag_rank_of(t) != DIAG_NONE);
    if !is_diag {
        return Ok(SteelVal::ListV(raw.into()));
    }
    let mut keyed: Vec<(u8, i64, usize, SteelVal)> = raw
        .drain(..)
        .enumerate()
        .map(|(i, v)| {
            let rank = extract_hash_string(&v, "type")
                .map(diag_rank_of)
                .unwrap_or(DIAG_NONE);
            let order = extract_hash_int(&v, "order").unwrap_or(i as i64);
            (rank, order, i, v)
        })
        .collect();
    keyed.sort_unstable_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.cmp(&b.1))
            .then_with(|| a.2.cmp(&b.2))
    });
    let out: Vec<SteelVal> = keyed.into_iter().map(|(_, _, _, v)| v).collect();
    Ok(SteelVal::ListV(out.into()))
}

fn picker_records(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let SteelVal::StringV(output) = &args[0] else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "picker-records: output must be a string".into(),
        ));
    };
    let SteelVal::StringV(sep) = &args[1] else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "picker-records: separator must be a string".into(),
        ));
    };
    let limited = matches!(args.get(2), Some(SteelVal::BoolV(true)));
    let maximum = match args.get(3) {
        None | Some(SteelVal::BoolV(false)) => None,
        Some(SteelVal::IntV(n)) => Some((*n).max(0) as usize),
        _ => {
            return Err(SteelErr::new(
                ErrorKind::TypeMismatch,
                "picker-records: maximum must be an integer or #f".into(),
            ));
        }
    };

    let s = output.as_str();
    let sep_s = sep.as_str();
    if sep_s.is_empty() {
        return Err(SteelErr::new(
            ErrorKind::Generic,
            "picker-records: separator must not be empty".into(),
        ));
    }

    let mut out = Vec::new();
    let mut offset = 0usize;
    while maximum.is_none_or(|m| out.len() < m) {
        match s[offset..].find(sep_s) {
            Some(rel) => {
                out.push(SteelVal::StringV(s[offset..offset + rel].into()));
                offset += rel + sep_s.len();
            }
            None => {
                if !limited && offset < s.len() {
                    out.push(SteelVal::StringV(s[offset..].into()));
                }
                break;
            }
        }
    }
    Ok(SteelVal::ListV(out.into()))
}

fn picker_sanitize_labels(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let raw = collect_sequence(&args[0], "picker-sanitize-labels")?;
    let key = match args.get(1) {
        Some(SteelVal::StringV(s)) => s.as_str(),
        _ => "label",
    };
    let mut out = Vec::with_capacity(raw.len());
    for v in &raw {
        let s = match v {
            SteelVal::StringV(s) => s.as_str(),
            SteelVal::HashMapV(_) => extract_hash_string(v, key).unwrap_or(""),
            _ => "",
        };
        let clean = sanitize_control_chars(s);
        out.push(SteelVal::StringV(clean.as_ref().into()));
    }
    Ok(SteelVal::ListV(out.into()))
}

fn picker_strip_prefix(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let raw = collect_sequence(&args[0], "picker-strip-prefix")?;
    let SteelVal::StringV(root) = &args[1] else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "picker-strip-prefix: root must be a string".into(),
        ));
    };
    let trimmed = root.as_str().trim_end_matches('/');
    let mut prefix = String::with_capacity(trimmed.len() + 1);
    prefix.push_str(trimmed);
    prefix.push('/');

    let mut out = Vec::with_capacity(raw.len());
    for v in &raw {
        let SteelVal::StringV(path) = v else {
            continue;
        };
        let stripped = path.as_str().strip_prefix(&prefix).unwrap_or(path.as_str());
        out.push(SteelVal::StringV(stripped.into()));
    }
    Ok(SteelVal::ListV(out.into()))
}

fn picker_parse_osc51(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    let SteelVal::StringV(seq) = &args[0] else {
        return Ok(SteelVal::BoolV(false));
    };
    let Some(rest) = seq.as_str().strip_prefix("\x1b]51;flash-fzf:") else {
        return Ok(SteelVal::BoolV(false));
    };
    match rest.parse::<isize>() {
        Ok(idx) => Ok(SteelVal::IntV(idx)),
        Err(_) => Ok(SteelVal::BoolV(false)),
    }
}

fn truncate_utf8_prefix(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

/// Reads preview lines `[first, first + count)` (1-based) from `path` in 64 KiB
/// chunks, rejecting NUL-containing binary files, stripping trailing `\r`,
/// clamping each line to `max_col` UTF-8-safe bytes (default 500), and stopping
/// early once `max_bytes` is reached.
fn picker_read_preview(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    use std::io::Read;

    let SteelVal::StringV(path) = &args[0] else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "picker-read-preview: path must be a string".into(),
        ));
    };
    let SteelVal::IntV(first_raw) = &args[1] else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "picker-read-preview: first must be a 1-based integer".into(),
        ));
    };
    let SteelVal::IntV(count_raw) = &args[2] else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "picker-read-preview: count must be an integer".into(),
        ));
    };
    let max_bytes: Option<usize> = match args.get(3) {
        None | Some(SteelVal::BoolV(false)) => None,
        Some(SteelVal::IntV(n)) if *n > 0 => Some(*n as usize),
        _ => {
            return Err(SteelErr::new(
                ErrorKind::TypeMismatch,
                "picker-read-preview: max_bytes must be a positive integer or #f".into(),
            ));
        }
    };
    let max_col: usize = match args.get(4) {
        None | Some(SteelVal::BoolV(false)) => 500,
        Some(SteelVal::IntV(n)) if *n > 0 => *n as usize,
        _ => {
            return Err(SteelErr::new(
                ErrorKind::TypeMismatch,
                "picker-read-preview: max_col must be a positive integer or #f".into(),
            ));
        }
    };

    let first = (*first_raw).max(1) as usize;
    let count = (*count_raw).max(0) as usize;
    if count == 0 {
        return Ok(SteelVal::ListV(Vec::new().into()));
    }
    let last = first.saturating_add(count).saturating_sub(1);

    let Ok(mut file) = std::fs::File::open(path.as_str()) else {
        return Ok(SteelVal::BoolV(false));
    };

    let mut buf = vec![0u8; 65_536];
    let mut total_read = 0usize;
    let mut row = 1usize;
    let mut line_buf: Vec<u8> = Vec::new();
    let mut lines: Vec<SteelVal> = Vec::with_capacity(count.min(256));

    loop {
        let to_read = match max_bytes {
            Some(limit) => (limit.saturating_sub(total_read)).min(buf.len()),
            None => buf.len(),
        };
        if to_read == 0 {
            break;
        }
        let Ok(n) = file.read(&mut buf[..to_read]) else {
            return Ok(SteelVal::BoolV(false));
        };
        if n == 0 {
            break;
        }
        let chunk = &buf[..n];
        if chunk.contains(&0) {
            return Ok(SteelVal::BoolV(false));
        }
        total_read += n;

        let mut start = 0usize;
        while start < chunk.len() {
            let nl = chunk[start..].iter().position(|&b| b == b'\n');
            let seg_end = match nl {
                Some(rel) => start + rel,
                None => chunk.len(),
            };
            if row >= first && line_buf.len() < max_col.saturating_add(4) {
                let take = (seg_end - start).min(max_col.saturating_add(4) - line_buf.len());
                line_buf.extend_from_slice(&chunk[start..start + take]);
            }
            let Some(rel) = nl else {
                break;
            };
            if row >= first {
                if line_buf.last() == Some(&b'\r') {
                    line_buf.pop();
                }
                let text = String::from_utf8_lossy(&line_buf);
                let clamped = truncate_utf8_prefix(&text, max_col);
                lines.push(SteelVal::StringV(clamped.into()));
                line_buf.clear();
            }
            row += 1;
            if row > last {
                return Ok(SteelVal::ListV(lines.into()));
            }
            start += rel + 1;
        }

        if max_bytes.is_some_and(|limit| total_read >= limit) {
            break;
        }
    }

    if row >= first && !line_buf.is_empty() {
        if line_buf.last() == Some(&b'\r') {
            line_buf.pop();
        }
        let text = String::from_utf8_lossy(&line_buf);
        let clamped = truncate_utf8_prefix(&text, max_col);
        lines.push(SteelVal::StringV(clamped.into()));
    }

    Ok(SteelVal::ListV(lines.into()))
}

/// Builds the `"rvim/picker"` Steel module.
pub(crate) fn build_picker_module() -> BuiltInModule {
    let mut module = BuiltInModule::new("rvim/picker");

    macro_rules! reg {
        ($name:literal, $func:ident, $arity:expr) => {
            module.register_native_fn_definition(NativeFunctionDefinition {
                name: $name,
                aliases: &[],
                func: BuiltInFunctionType::Reference($func),
                arity: $arity,
                doc: None,
                is_const: false,
                signature: None,
            });
        };
    }

    reg!("picker-new", picker_new, Arity::Exact(0));
    reg!("picker-close", picker_close, Arity::Exact(1));
    reg!("picker-set-items", picker_set_items, Arity::Range(2, 3));
    reg!("picker-query", picker_query, Arity::Range(2, 3));
    reg!("picker-get", picker_get, Arity::Exact(2));
    reg!("picker-matches", picker_matches, Arity::Exact(1));
    reg!("picker-filter", picker_filter, Arity::Range(2, 3));
    reg!(
        "picker-sort-diagnostics",
        picker_sort_diagnostics,
        Arity::Exact(1)
    );
    reg!("picker-records", picker_records, Arity::Range(2, 4));
    reg!(
        "picker-sanitize-labels",
        picker_sanitize_labels,
        Arity::Range(1, 2)
    );
    reg!("picker-strip-prefix", picker_strip_prefix, Arity::Exact(2));
    reg!("picker-parse-osc51", picker_parse_osc51, Arity::Exact(1));
    reg!(
        "picker-read-preview",
        picker_read_preview,
        Arity::Range(3, 5)
    );

    module
}

#[cfg(test)]
mod tests {
    use super::*;
    use steel::steel_vm::engine::Engine;

    fn eval_with_picker(code: &str) -> SteelVal {
        let mut engine = Engine::new();
        engine.register_module(build_picker_module());
        engine
            .compile_and_run_raw_program(code.to_owned())
            .expect("steel eval failed")
            .into_iter()
            .last()
            .expect("empty result")
    }

    #[test]
    fn fuzzy_score_ranks_boundary_and_consecutive_above_scattered() {
        let s_exact =
            fuzzy_score(b"src/picker.rs", b"src/picker.rs", b"picker", b"picker").unwrap();
        let s_camel = fuzzy_score(b"myPickerItem", b"mypickeritem", b"picker", b"picker").unwrap();
        let s_scattered = fuzzy_score(
            b"p_x_i_x_c_x_k_x_e_x_r",
            b"p_x_i_x_c_x_k_x_e_x_r",
            b"picker",
            b"picker",
        )
        .unwrap();
        assert!(s_exact > s_scattered);
        assert!(s_camel > s_scattered);
        assert!(fuzzy_score(b"abc", b"abc", b"abcd", b"abcd").is_none());
        assert!(fuzzy_score(b"abc", b"abc", b"az", b"az").is_none());
    }

    #[test]
    fn stateful_session_filters_sanitizes_highlights_and_gets_in_o1() {
        let res = eval_with_picker(
            r#"
            (require-builtin rvim/picker)
            (define p (picker-new))
            (define n
              (picker-set-items
                p
                (list (hash "label" "W\tmain.rs:10 warn" "type" "W" "order" 2)
                      (hash "label" "E\tpicker.rs:4 err" "type" "E" "order" 5)
                      (hash "label" "N\tother.rs:1 hint" "type" "N" "order" 1))))
            (define q (picker-query p "rs" 10))
            (define first-item (picker-get p 1))
            (define closed (picker-close p))
            (list n
                  (hash-ref q "count")
                  (hash-ref q "lines")
                  (hash-ref q "highlights")
                  (hash-ref first-item "type")
                  closed)
            "#,
        );
        let SteelVal::ListV(parts) = res else {
            panic!("expected list, got {res:?}");
        };
        let parts: Vec<SteelVal> = parts.iter().cloned().collect();
        assert_eq!(parts[0], SteelVal::IntV(3));
        assert_eq!(parts[1], SteelVal::IntV(3));
        // Diagnostic severity order: E (rank 1) -> W (rank 2) -> N (rank 4), tabs replaced by space
        let SteelVal::ListV(lines) = &parts[2] else {
            panic!("expected lines list");
        };
        let line_strs: Vec<&str> = lines
            .iter()
            .map(|v| match v {
                SteelVal::StringV(s) => s.as_str(),
                _ => panic!("expected string"),
            })
            .collect();
        assert_eq!(
            line_strs,
            vec![
                "E picker.rs:4 err",
                "W main.rs:10 warn",
                "N other.rs:1 hint"
            ]
        );
        assert_eq!(parts[4], SteelVal::StringV("E".into()));
        assert_eq!(parts[5], SteelVal::BoolV(true));
    }

    #[test]
    fn records_strip_prefix_and_osc51_match_flash_contract() {
        let res = eval_with_picker(
            r#"
            (require-builtin rvim/picker)
            (list
              (picker-records "a\nb\nc" "\n" #f #f)
              (picker-records "a\nb\nc" "\n" #t #f)
              (picker-records "a\nb\nc\n" "\n" #f 2)
              (picker-strip-prefix '("/repo/src/a.rs" "/repo/README.md" "/other/x.rs") "/repo/")
              (picker-parse-osc51 "\x1b;]51;flash-fzf:42")
              (picker-parse-osc51 "\x1b;]51;flash-fzf:-1")
              (picker-parse-osc51 "not-osc"))
            "#,
        );
        let SteelVal::ListV(parts) = res else {
            panic!("expected list");
        };
        let parts: Vec<SteelVal> = parts.iter().cloned().collect();
        assert_eq!(
            parts[0],
            SteelVal::ListV(
                vec![
                    SteelVal::StringV("a".into()),
                    SteelVal::StringV("b".into()),
                    SteelVal::StringV("c".into()),
                ]
                .into()
            )
        );
        assert_eq!(
            parts[1],
            SteelVal::ListV(
                vec![SteelVal::StringV("a".into()), SteelVal::StringV("b".into())].into()
            )
        );
        assert_eq!(
            parts[2],
            SteelVal::ListV(
                vec![SteelVal::StringV("a".into()), SteelVal::StringV("b".into())].into()
            )
        );
        assert_eq!(
            parts[3],
            SteelVal::ListV(
                vec![
                    SteelVal::StringV("src/a.rs".into()),
                    SteelVal::StringV("README.md".into()),
                    SteelVal::StringV("/other/x.rs".into()),
                ]
                .into()
            )
        );
        assert_eq!(parts[4], SteelVal::IntV(42));
        assert_eq!(parts[5], SteelVal::IntV(-1));
        assert_eq!(parts[6], SteelVal::BoolV(false));
    }

    #[test]
    fn read_preview_handles_crlf_multibyte_binary_and_max_bytes() {
        let dir = std::env::temp_dir();
        let text_path = dir.join(format!("reovim_picker_preview_{}.txt", std::process::id()));
        let bin_path = dir.join(format!("reovim_picker_preview_{}.bin", std::process::id()));
        std::fs::write(&text_path, "line1\r\n한글테스트라인\r\nline3\nline4\n")
            .expect("write text");
        std::fs::write(&bin_path, b"hello\x00world\n").expect("write bin");

        let code = format!(
            r#"
            (require-builtin rvim/picker)
            (list
              (picker-read-preview {:?} 2 2 #f 9)
              (picker-read-preview {:?} 1 10 #f 500)
              (picker-read-preview {:?} 1 10 5 500))
            "#,
            text_path.to_string_lossy(),
            bin_path.to_string_lossy(),
            text_path.to_string_lossy(),
        );
        let res = eval_with_picker(&code);
        let _ = std::fs::remove_file(&text_path);
        let _ = std::fs::remove_file(&bin_path);

        let SteelVal::ListV(parts) = res else {
            panic!("expected list");
        };
        let parts: Vec<SteelVal> = parts.iter().cloned().collect();
        // Line 2 ("한글테스트라인", 3 bytes per Hangul char) clamped to 9 bytes = "한글테", line 3 = "line3"
        assert_eq!(
            parts[0],
            SteelVal::ListV(
                vec![
                    SteelVal::StringV("한글테".into()),
                    SteelVal::StringV("line3".into()),
                ]
                .into()
            )
        );
        // Binary file with NUL byte returns #f
        assert_eq!(parts[1], SteelVal::BoolV(false));
        // max_bytes=5 reads only "line1"
        assert_eq!(
            parts[2],
            SteelVal::ListV(vec![SteelVal::StringV("line1".into())].into())
        );
    }
}
