//! `_changetracking.lua`: didChange batching per sync group, debounce,
//! flush, and didSave (with the rename didClose/didOpen pair).
//!
//! Clients sharing a sync kind (and, for incremental sync, a position
//! encoding) share one group, so a buffer edit is diffed once per group.
//! Rule as in `state`: no `CT` borrow is held while calling into `state`
//! (`notify` flushes, which re-enters here).

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

use super::client::uri_from_bufname;
use super::json::Json;
use super::state::{self, Bufnr, CancelTimer, ClientFilter};
use super::sync::{ContentChange, compute_diff};
use super::{ClientId, OffsetEncoding};

/// `protocol.TextDocumentSyncKind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum SyncKind {
    None = 0,
    Full = 1,
    Incremental = 2,
}

/// `vim.lsp.CTGroup`, compared as `group_key` does: the encoding counts only
/// for incremental sync.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Group {
    sync_kind: SyncKind,
    encoding: Option<OffsetEncoding>,
}

impl PartialOrd for OffsetEncoding {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for OffsetEncoding {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (*self as u8).cmp(&(*other as u8))
    }
}

struct BufState {
    name: String,
    lines: Vec<String>,
    pending_changes: Vec<Json>,
    needs_flush: bool,
    refs: u32,
    timer: Option<CancelTimer>,
    last_flush: Option<Instant>,
}

struct GroupState {
    buffers: BTreeMap<Bufnr, BufState>,
    debounce: u64,
    clients: BTreeSet<ClientId>,
}

thread_local! {
    static CT: RefCell<BTreeMap<Group, GroupState>> = const { RefCell::new(BTreeMap::new()) };
}

/// `get_group(client)`, plus the client's `flags.debounce_text_changes or 150`.
fn get_group(id: ClientId) -> Option<(Group, u64)> {
    state::with_client_ref(id, |c| {
        let flags = c.config.flags.clone().unwrap_or_default();
        let change = c
            .server_capabilities
            .get("textDocumentSync")
            .and_then(|s| s.get("change"))
            .and_then(Json::as_i64);
        let mut sync_kind = match change {
            Some(1) => SyncKind::Full,
            Some(2) => SyncKind::Incremental,
            _ => SyncKind::None,
        };
        if flags.allow_incremental_sync == Some(false) && sync_kind == SyncKind::Incremental {
            sync_kind = SyncKind::Full;
        }
        let encoding = (sync_kind == SyncKind::Incremental).then_some(c.offset_encoding);
        (
            Group {
                sync_kind,
                encoding,
            },
            flags.debounce_text_changes.unwrap_or(150),
        )
    })
}

/// `M.init(client, bufnr)`.
pub(crate) fn init(id: ClientId, buf: Bufnr) {
    let Some((group, debounce)) = get_group(id) else {
        return;
    };
    let ed = state::editor();
    let fresh = CT.with_borrow(|ct| ct.get(&group).is_none_or(|g| !g.buffers.contains_key(&buf)));
    // Read the buffer before borrowing: the editor calls must not run under `CT`.
    let (name, lines) = if fresh {
        let lines = if group.sync_kind == SyncKind::Incremental {
            ed.buf_lines(buf)
        } else {
            Vec::new()
        };
        (ed.buf_name(buf), lines)
    } else {
        (String::new(), Vec::new())
    };
    CT.with_borrow_mut(|ct| {
        let state = ct.entry(group).or_insert_with(|| GroupState {
            buffers: BTreeMap::new(),
            debounce,
            clients: BTreeSet::new(),
        });
        state.debounce = state.debounce.min(debounce);
        state.clients.insert(id);
        match state.buffers.get_mut(&buf) {
            Some(b) => b.refs += 1,
            None => {
                state.buffers.insert(
                    buf,
                    BufState {
                        name,
                        lines,
                        pending_changes: Vec::new(),
                        needs_flush: false,
                        refs: 1,
                        timer: None,
                        last_flush: None,
                    },
                );
            }
        }
    });
}

/// The groups of the initialized clients attached to `buf`, deduplicated.
fn buf_groups(buf: Bufnr) -> Vec<Group> {
    let ids = state::get_clients(&ClientFilter {
        bufnr: Some(buf),
        ..Default::default()
    });
    let groups: BTreeSet<Group> = ids
        .into_iter()
        .filter_map(|id| get_group(id).map(|(g, _)| g))
        .collect();
    groups.into_iter().collect()
}

fn text_document(uri: String) -> Json {
    Json::Object(vec![("uri".into(), Json::Str(uri))])
}

/// `M._send_did_save(bufnr)`.
pub(crate) fn send_did_save(buf: Bufnr) {
    let ed = state::editor();
    let uri = uri_from_bufname(&ed.buf_name(buf));
    let mut text: Option<String> = None;
    for group in buf_groups(buf) {
        let name = ed.buf_name(buf);
        let Some((old_name, clients)) = CT.with_borrow_mut(|ct| {
            let state = ct.get_mut(&group)?;
            let old_name = state
                .buffers
                .get_mut(&buf)
                .map(|b| std::mem::replace(&mut b.name, name.clone()));
            Some((old_name, state.clients.iter().copied().collect::<Vec<_>>()))
        }) else {
            continue;
        };
        for id in clients {
            if let Some(old_name) = &old_name
                && *old_name != name
            {
                let params = Json::Object(vec![(
                    "textDocument".into(),
                    text_document(super::client::uri_from_fname(old_name)),
                )]);
                state::notify(id, "textDocument/didClose", Some(params), Some(buf));
                let params = Json::Object(vec![(
                    "textDocument".into(),
                    Json::Object(vec![
                        ("version".into(), Json::Int(0)),
                        ("uri".into(), Json::Str(uri.clone())),
                        ("languageId".into(), Json::Str(state::language_id(id, buf))),
                        ("text".into(), Json::Str(state::buf_full_text(buf))),
                    ]),
                )]);
                state::notify(id, "textDocument/didOpen", Some(params), Some(buf));
                state::set_buf_version(buf, 0);
            }
            let save = state::with_client_ref(id, |c| {
                c.server_capabilities
                    .get("textDocumentSync")
                    .and_then(|s| s.get("save"))
                    .cloned()
            })
            .flatten();
            let Some(save) = save.filter(|s| !matches!(s, Json::Null | Json::Bool(false))) else {
                continue;
            };
            let include_text = save
                .get("includeText")
                .is_some_and(|v| !matches!(v, Json::Null | Json::Bool(false)));
            let mut params = vec![("textDocument".into(), text_document(uri.clone()))];
            if include_text {
                let t = text
                    .get_or_insert_with(|| state::buf_full_text(buf))
                    .clone();
                params.push(("text".into(), Json::Str(t)));
            }
            state::notify(
                id,
                "textDocument/didSave",
                Some(Json::Object(params)),
                Some(buf),
            );
        }
    }
}

fn reset_timer(b: &mut BufState) {
    if let Some(cancel) = b.timer.take() {
        cancel();
    }
}

/// `M.reset_buf(client, bufnr)`.
pub(crate) fn reset_buf(id: ClientId, buf: Bufnr) {
    flush(id, Some(buf));
    let Some((group, _)) = get_group(id) else {
        return;
    };
    CT.with_borrow_mut(|ct| {
        let Some(state) = ct.get_mut(&group) else {
            return;
        };
        let Some(b) = state.buffers.get_mut(&buf) else {
            return;
        };
        b.refs -= 1;
        if b.refs == 0
            && let Some(mut b) = state.buffers.remove(&buf)
        {
            reset_timer(&mut b);
        }
    });
}

/// `M.reset(client)`.
pub(crate) fn reset(id: ClientId) {
    let Some((group, _)) = get_group(id) else {
        return;
    };
    CT.with_borrow_mut(|ct| {
        let Some(state) = ct.get_mut(&group) else {
            return;
        };
        state.clients.remove(&id);
        if state.clients.is_empty() {
            for b in state.buffers.values_mut() {
                reset_timer(b);
            }
            state.buffers.clear();
        }
    });
}

/// `next_debounce(debounce, buf_state)`.
fn next_debounce(debounce: u64, b: &BufState) -> u64 {
    if debounce == 0 {
        return 0;
    }
    let Some(last) = b.last_flush else {
        return debounce;
    };
    let since = last.elapsed().as_secs_f64() * 1000.0;
    (debounce as f64 - since).max(0.0) as u64
}

/// `send_changes(bufnr, sync_kind, state, buf_state)`.
fn send_changes(buf: Bufnr, group: Group) {
    let ed = state::editor();
    let valid = ed.buf_is_valid(buf);
    let taken = CT.with_borrow_mut(|ct| {
        let state = ct.get_mut(&group)?;
        let b = state.buffers.get_mut(&buf)?;
        if !b.needs_flush {
            return None;
        }
        b.last_flush = Some(Instant::now());
        b.needs_flush = false;
        if !valid {
            b.pending_changes.clear();
            return None;
        }
        let pending = std::mem::take(&mut b.pending_changes);
        Some((pending, state.clients.iter().copied().collect::<Vec<_>>()))
    });
    let Some((pending, clients)) = taken else {
        return;
    };
    let changes = match group.sync_kind {
        SyncKind::None => return,
        SyncKind::Incremental => pending,
        SyncKind::Full => vec![Json::Object(vec![(
            "text".into(),
            Json::Str(state::buf_full_text(buf)),
        )])],
    };
    let uri = uri_from_bufname(&ed.buf_name(buf));
    for id in clients {
        if !state::is_stopped(id) && state::buf_is_attached(buf, id) {
            let document = vec![
                ("uri".into(), Json::Str(uri.clone())),
                ("version".into(), Json::Int(state::buf_version(buf))),
            ];
            let params = Json::Object(vec![
                ("textDocument".into(), Json::Object(document)),
                ("contentChanges".into(), Json::Array(changes.clone())),
            ]);
            state::notify(id, "textDocument/didChange", Some(params), Some(buf));
        }
    }
}

fn change_to_json(change: ContentChange) -> Json {
    let pos = |p: super::Position| {
        Json::Object(vec![
            ("line".into(), Json::Int(i64::from(p.line))),
            ("character".into(), Json::Int(i64::from(p.character))),
        ])
    };
    Json::Object(vec![
        (
            "range".into(),
            Json::Object(vec![
                ("start".into(), pos(change.start)),
                ("end".into(), pos(change.end)),
            ]),
        ),
        ("rangeLength".into(), Json::Int(change.range_length)),
        (
            "text".into(),
            Json::Str(String::from_utf8_lossy(&change.text).into_owned()),
        ),
    ])
}

/// `incremental_changes(state, encoding, bufnr, firstline, lastline, new_lastline)`
/// on lines read outside the `CT` borrow.
fn incremental_change(
    prev: &[String],
    changed: Vec<String>,
    encoding: OffsetEncoding,
    line_ending: &str,
    (first, last, new_last): (usize, usize, usize),
) -> (Vec<String>, Option<Json>) {
    let mut curr: Vec<String> = prev[..first.min(prev.len())].to_vec();
    curr.extend(changed);
    if last < prev.len() {
        curr.extend_from_slice(&prev[last..]);
    }
    if curr.is_empty() {
        curr.push(String::new());
    }
    let change = compute_diff(
        prev,
        &curr,
        first,
        last,
        new_last,
        encoding,
        line_ending.as_bytes(),
    );
    (curr, change.map(change_to_json))
}

/// `send_changes_for_group(bufnr, firstline, lastline, new_lastline, group)`.
fn send_changes_for_group(buf: Bufnr, range: (usize, usize, usize), group: Group) {
    let ed = state::editor();
    let Some((debounce, prev)) = CT.with_borrow_mut(|ct| {
        let state = ct.get_mut(&group)?;
        let debounce = state.debounce;
        let b = state.buffers.get_mut(&buf)?;
        b.needs_flush = true;
        reset_timer(b);
        let debounce = next_debounce(debounce, b);
        let prev = (group.sync_kind == SyncKind::Incremental).then(|| std::mem::take(&mut b.lines));
        Some((debounce, prev))
    }) else {
        return;
    };
    if let (Some(prev), Some(encoding)) = (prev, group.encoding) {
        // This must be done immediately: later edits would shift the range.
        let all = ed.buf_lines(buf);
        let changed = all[range.0.min(all.len())..range.2.min(all.len())].to_vec();
        let ending = state::buf_line_ending(buf);
        let (curr, change) = incremental_change(&prev, changed, encoding, ending, range);
        CT.with_borrow_mut(|ct| {
            if let Some(b) = ct.get_mut(&group).and_then(|s| s.buffers.get_mut(&buf)) {
                b.lines = curr;
                // Upstream inserts the diff (nil when `compute_diff` asserts).
                if let Some(change) = change {
                    b.pending_changes.push(change);
                }
            }
        });
    }
    if debounce == 0 {
        send_changes(buf, group);
        return;
    }
    let cancel = ed.start_timer(
        debounce,
        Box::new(move || {
            CT.with_borrow_mut(|ct| {
                if let Some(b) = ct.get_mut(&group).and_then(|s| s.buffers.get_mut(&buf)) {
                    b.timer = None;
                }
            });
            send_changes(buf, group);
        }),
    );
    CT.with_borrow_mut(|ct| {
        if let Some(b) = ct.get_mut(&group).and_then(|s| s.buffers.get_mut(&buf)) {
            b.timer = Some(cancel);
        }
    });
}

/// `M.send_changes(bufnr, firstline, lastline, new_lastline)`.
pub(crate) fn send_buf_changes(buf: Bufnr, first: usize, last: usize, new_last: usize) {
    for group in buf_groups(buf) {
        if !CT.with_borrow(|ct| ct.contains_key(&group)) {
            // Upstream raises here; init runs for every attached client first.
            continue;
        }
        send_changes_for_group(buf, (first, last, new_last), group);
    }
}

/// `M.flush(client, bufnr)`.
pub(crate) fn flush(id: ClientId, buf: Option<Bufnr>) {
    let Some((group, _)) = get_group(id) else {
        return;
    };
    let bufs: Vec<Bufnr> = CT.with_borrow_mut(|ct| {
        let Some(state) = ct.get_mut(&group) else {
            return Vec::new();
        };
        match buf {
            Some(buf) => {
                if let Some(b) = state.buffers.get_mut(&buf) {
                    reset_timer(b);
                }
                vec![buf]
            }
            None => state
                .buffers
                .iter_mut()
                .map(|(nr, b)| {
                    reset_timer(b);
                    *nr
                })
                .collect(),
        }
    });
    for buf in bufs {
        send_changes(buf, group);
    }
}

/// Drops every group (tests install a fresh state each time).
pub(crate) fn clear() {
    CT.with_borrow_mut(|ct| {
        for state in ct.values_mut() {
            for b in state.buffers.values_mut() {
                reset_timer(b);
            }
        }
        ct.clear();
    });
}
