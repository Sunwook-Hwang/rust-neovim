//! General-purpose explorer primitives shared by Steel (`rvim/explorer`) and
//! Lua (`vim.rvim.explorer`).
//!
//! Lower layer:
//! - [`scan_dir`]: directory scan, `lstat`/symlink-dir resolution, and sorting
//! - [`render_rows`]: buffer diff/write, zero-alloc `row_ns` extmarks, `tree_ns` marks
//! - [`draw_tree`], [`name_column`], [`clamp_cursor`], [`track_row`], [`path_row`]
//!
//! Upper layer:
//! - [`render_default`]: default tree render composed directly from [`scan_dir`] +
//!   [`render_rows`], with optional per-entry filter/format callbacks.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::fs;

use crate::api::extmark::{SetOptions as ExtmarkSetOptions, entry_nvim_buf_set_extmark};
use crate::api::native_call as api;
use crate::decoration::ApiError;
use crate::script::Object;

#[derive(Clone, Debug)]
pub struct DirEntry {
    pub name: Vec<u8>,
    pub path: Vec<u8>,
    pub stat_key: String,
    pub size: u64,
    pub mtime_sec: i64,
    pub is_dir: bool,
    pub is_symlink: bool,
}

#[derive(Clone, Debug)]
pub struct RowRenderSpec {
    pub line: String,
    pub id: Option<i64>,
    pub label: String,
    pub indent: usize,
    pub depth: usize,
    pub dimmed: bool,
    pub prefix_len: usize,
    pub path: Option<String>,
}

#[derive(Clone, Debug)]
pub struct RowRef {
    pub id: i64,
    pub label: String,
    pub indent: usize,
}

#[derive(Default)]
struct PrimBufState {
    refs: HashMap<i64, RowRef>,
    path_rows: HashMap<String, usize>,
}

thread_local! {
    static PRIM_BUFS: RefCell<HashMap<i64, PrimBufState>> = RefCell::new(HashMap::new());
}

pub fn join_path(dir: &str, name: &str) -> String {
    if dir == "/" {
        format!("/{name}")
    } else if dir.ends_with('/') {
        format!("{dir}{name}")
    } else {
        format!("{dir}/{name}")
    }
}

pub fn encode_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut leading_spaces = true;
    for ch in name.chars() {
        if leading_spaces && ch == ' ' {
            out.push_str("%20");
            continue;
        }
        leading_spaces = false;
        match ch {
            '%' => out.push_str("%25"),
            '\n' => out.push_str("%0A"),
            '\r' => out.push_str("%0D"),
            '\t' => out.push_str("%09"),
            _ => out.push(ch),
        }
    }
    out
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

pub fn decode_name(name: &str) -> String {
    let bytes = name.as_bytes();
    if !bytes.contains(&b'%') {
        return name.to_owned();
    }
    let mut out = String::with_capacity(name.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            out.push(((hi << 4) | lo) as char);
            i += 3;
            continue;
        }
        let ch = name[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

pub fn split_id_prefix(line: &str) -> (Option<(i64, usize)>, &str) {
    let bytes = line.as_bytes();
    if bytes.first() != Some(&b'/') {
        return (None, line);
    }
    let mut i = 1;
    let mut id: i64 = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        id = id
            .saturating_mul(10)
            .saturating_add((bytes[i] - b'0') as i64);
        i += 1;
    }
    if i > 1 && bytes.get(i) == Some(&b' ') {
        (Some((id, i + 1)), &line[i + 1..])
    } else {
        (None, line)
    }
}

fn stat_type_str(ft: fs::FileType) -> &'static str {
    if ft.is_file() {
        return "file";
    }
    if ft.is_dir() {
        return "directory";
    }
    if ft.is_symlink() {
        return "link";
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileTypeExt;
        if ft.is_fifo() {
            return "fifo";
        }
        if ft.is_socket() {
            return "socket";
        }
        if ft.is_char_device() {
            return "char";
        }
        if ft.is_block_device() {
            return "block";
        }
    }
    "unknown"
}

fn build_stat_key(meta: &fs::Metadata) -> (String, i64) {
    let ty = stat_type_str(meta.file_type());
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        (format!("{ty}:{}:{}", meta.dev(), meta.ino()), meta.mtime())
    }
    #[cfg(not(unix))]
    {
        (format!("{ty}:0:0"), 0)
    }
}

fn os_str_to_bytes(s: &std::ffi::OsStr) -> Vec<u8> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        s.as_bytes().to_vec()
    }
    #[cfg(not(unix))]
    {
        s.to_string_lossy().into_owned().into_bytes()
    }
}

fn os_str_from_bytes(bytes: &[u8]) -> std::ffi::OsString {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        std::ffi::OsStr::from_bytes(bytes).to_os_string()
    }
    #[cfg(not(unix))]
    {
        std::ffi::OsString::from(String::from_utf8_lossy(bytes).into_owned())
    }
}

fn join_path_bytes(dir: &[u8], name: &[u8]) -> Vec<u8> {
    if dir == b"/" {
        let mut out = Vec::with_capacity(1 + name.len());
        out.push(b'/');
        out.extend_from_slice(name);
        return out;
    }
    let mut trimmed = dir;
    while trimmed.last() == Some(&b'/') {
        trimmed = &trimmed[..trimmed.len() - 1];
    }
    let mut out = Vec::with_capacity(trimmed.len() + 1 + name.len());
    out.extend_from_slice(trimmed);
    out.push(b'/');
    out.extend_from_slice(name);
    out
}

/// Scans `dir` (byte-exact on Unix, including non-UTF-8 file names) and returns entries
/// sorted directories-first by `sort_key` (`"name"`, `"size"`, `"mtime"`).
pub fn scan_dir(dir: &[u8], hidden: bool, sort_key: &str, reverse: bool) -> Vec<DirEntry> {
    let dir_os = os_str_from_bytes(dir);
    let Ok(rd) = fs::read_dir(&dir_os) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for entry in rd.flatten() {
        let os_name = entry.file_name();
        let name = os_str_to_bytes(&os_name);
        if !hidden && name.first() == Some(&b'.') {
            continue;
        }
        let full_path = join_path_bytes(dir, &name);
        let full_path_os = os_str_from_bytes(&full_path);
        let Ok(lmeta) = fs::symlink_metadata(&full_path_os) else {
            continue;
        };
        let ft = lmeta.file_type();
        let is_symlink = ft.is_symlink();
        let is_dir = ft.is_dir()
            || (is_symlink
                && fs::metadata(&full_path_os)
                    .map(|m| m.is_dir())
                    .unwrap_or(false));
        let (stat_key, mtime_sec) = build_stat_key(&lmeta);
        items.push(DirEntry {
            name,
            path: full_path,
            stat_key,
            size: lmeta.len(),
            mtime_sec,
            is_dir,
            is_symlink,
        });
    }

    items.sort_unstable_by(|a, b| {
        if a.is_dir != b.is_dir {
            return if a.is_dir {
                Ordering::Less
            } else {
                Ordering::Greater
            };
        }
        let primary = match sort_key {
            "size" => a.size.cmp(&b.size),
            "mtime" => a.mtime_sec.cmp(&b.mtime_sec),
            _ => a.name.cmp(&b.name),
        };
        let ord = if primary == Ordering::Equal {
            a.name.cmp(&b.name)
        } else {
            primary
        };
        if reverse { ord.reverse() } else { ord }
    });
    items
}

pub fn apply_tree_mark_specs(
    buf: i64,
    tree_ns: i64,
    clear_start: i64,
    clear_end: i64,
    mark_specs: &[(usize, usize, usize, usize, bool, usize)],
) {
    let _ = api::call(
        "nvim_buf_clear_namespace",
        &[
            Object::Int(buf),
            Object::Int(tree_ns),
            Object::Int(clear_start),
            Object::Int(clear_end),
        ],
    );
    for &(idx, prefix_len, sp_len, depth, dimmed, line_len) in mark_specs {
        if depth > 0 {
            let guide = "│ ".repeat(depth);
            let _ = api::call(
                "nvim_buf_set_extmark",
                &[
                    Object::Int(buf),
                    Object::Int(tree_ns),
                    Object::Int(idx as i64),
                    Object::Int(prefix_len as i64),
                    Object::Dict(vec![
                        (
                            "virt_text".to_owned(),
                            Object::Array(vec![Object::Array(vec![
                                Object::Str(guide),
                                Object::Str("NonText".to_owned()),
                            ])]),
                        ),
                        (
                            "virt_text_pos".to_owned(),
                            Object::Str("overlay".to_owned()),
                        ),
                        ("right_gravity".to_owned(), Object::Bool(false)),
                    ]),
                ],
            );
        }
        if dimmed {
            let _ = api::call(
                "nvim_buf_set_extmark",
                &[
                    Object::Int(buf),
                    Object::Int(tree_ns),
                    Object::Int(idx as i64),
                    Object::Int((prefix_len + sp_len) as i64),
                    Object::Dict(vec![
                        ("end_col".to_owned(), Object::Int(line_len as i64)),
                        ("hl_group".to_owned(), Object::Str("Comment".to_owned())),
                        ("priority".to_owned(), Object::Int(100)),
                    ]),
                ],
            );
        }
    }
}

fn set_row_tracking_extmark(buf: i64, row_ns: i64, row: i64) -> Option<i64> {
    let mut err = ApiError {
        kind: -1,
        message: std::ptr::null_mut(),
    };
    // SAFETY: `ExtmarkSetOptions` is a POD C-ABI struct where all-zero represents
    // no optional fields set (`is_set__ == 0`), and `entry_nvim_buf_set_extmark`
    // is invoked on the main editor thread with valid mutable pointers for the call.
    let mark_id = unsafe {
        let mut mark_opts: ExtmarkSetOptions = std::mem::zeroed();
        mark_opts.invalidate = true;
        entry_nvim_buf_set_extmark(buf as i32, row_ns, row, 0, &mut mark_opts, &mut err)
    };
    (err.kind == -1 && mark_id > 0).then_some(mark_id)
}

/// Writes `rows` to `buf` (if changed), creates zero-alloc `row_ns` extmarks,
/// records row refs + `path_rows`, and applies `tree_ns` marks.
/// Returns `(changed, line_count)`.
pub fn render_rows(
    buf: i64,
    rows: &[RowRenderSpec],
    row_ns: i64,
    tree_ns: Option<i64>,
) -> (bool, usize) {
    let lines: Vec<String> = if rows.is_empty() {
        vec![String::new()]
    } else {
        rows.iter().map(|r| r.line.clone()).collect()
    };

    let existing = api::call(
        "nvim_buf_get_lines",
        &[
            Object::Int(buf),
            Object::Int(0),
            Object::Int(-1),
            Object::Bool(false),
        ],
    );
    let changed = match existing {
        Ok(Object::Array(cur)) if cur.len() == lines.len() => cur
            .iter()
            .zip(lines.iter())
            .any(|(a, b)| !matches!(a, Object::Str(s) if s == b)),
        _ => true,
    };

    let buf_scope = || Object::Dict(vec![("buf".to_owned(), Object::Int(buf))]);
    if changed {
        let ul = api::call(
            "nvim_get_option_value",
            &[Object::Str("undolevels".to_owned()), buf_scope()],
        )
        .unwrap_or(Object::Int(-1));
        let modifiable = api::call(
            "nvim_get_option_value",
            &[Object::Str("modifiable".to_owned()), buf_scope()],
        )
        .unwrap_or(Object::Bool(true));
        let _ = api::call(
            "nvim_set_option_value",
            &[
                Object::Str("modifiable".to_owned()),
                Object::Bool(true),
                buf_scope(),
            ],
        );
        let _ = api::call(
            "nvim_set_option_value",
            &[
                Object::Str("undolevels".to_owned()),
                Object::Int(-1),
                buf_scope(),
            ],
        );
        let obj_lines: Vec<Object> = lines.iter().cloned().map(Object::Str).collect();
        let _ = api::call(
            "nvim_buf_set_lines",
            &[
                Object::Int(buf),
                Object::Int(0),
                Object::Int(-1),
                Object::Bool(false),
                Object::Array(obj_lines),
            ],
        );
        let _ = api::call(
            "nvim_set_option_value",
            &[Object::Str("undolevels".to_owned()), ul, buf_scope()],
        );
        let _ = api::call(
            "nvim_set_option_value",
            &[
                Object::Str("modifiable".to_owned()),
                modifiable,
                buf_scope(),
            ],
        );
    }

    let _ = api::call(
        "nvim_buf_clear_namespace",
        &[
            Object::Int(buf),
            Object::Int(row_ns),
            Object::Int(0),
            Object::Int(-1),
        ],
    );

    let mut refs = HashMap::with_capacity(rows.len());
    let mut path_rows = HashMap::with_capacity(rows.len());
    let mut mark_specs = Vec::new();

    for (idx, row) in rows.iter().enumerate() {
        if let Some(ref p) = row.path {
            path_rows.insert(p.clone(), idx + 1);
        }
        if let Some(id) = row.id
            && let Some(mark_id) = set_row_tracking_extmark(buf, row_ns, idx as i64)
        {
            refs.insert(
                mark_id,
                RowRef {
                    id,
                    label: row.label.clone(),
                    indent: row.indent,
                },
            );
        }
        if row.depth > 0 || row.dimmed {
            mark_specs.push((
                idx,
                row.prefix_len,
                row.indent,
                row.depth,
                row.dimmed,
                row.line.len(),
            ));
        }
    }

    PRIM_BUFS.with(|cell| {
        let mut map = cell.borrow_mut();
        let st = map.entry(buf).or_default();
        st.refs = refs;
        st.path_rows = path_rows;
    });

    let _ = api::call(
        "nvim_set_option_value",
        &[
            Object::Str("modified".to_owned()),
            Object::Bool(false),
            buf_scope(),
        ],
    );

    if changed && let Some(tns) = tree_ns {
        apply_tree_mark_specs(buf, tns, 0, -1, &mark_specs);
    }

    (changed, lines.len())
}

fn common_suffix_len(label: &str, r: &RowRef) -> usize {
    let lb = label.as_bytes();
    let ob = r.label.as_bytes();
    let size = ob.len().saturating_sub(r.indent);
    let max_k = size.min(lb.len());
    let mut k = 0;
    while k < max_k && lb[lb.len() - 1 - k] == ob[ob.len() - 1 - k] {
        k += 1;
    }
    k
}

pub fn label_indent(label: &str, r: Option<&RowRef>) -> usize {
    let lb = label.as_bytes();
    let lead = lb.iter().take_while(|&&b| b == b' ').count();
    let Some(r) = r else {
        return lead;
    };
    if lead == 0 {
        return 0;
    }
    let suffix = common_suffix_len(label, r);
    if suffix >= lb.len() - lead {
        return lead.min(lb.len() - suffix);
    }
    let Some(fb) = lb.get(lead).copied() else {
        return lead;
    };
    let name_bytes = r.label.as_bytes().get(r.indent..).unwrap_or(&[]);
    if name_bytes.len() < 2 {
        return lead;
    }
    let hay = &name_bytes[1..];
    for own in (1..=lead).rev() {
        if !(lead - own).is_multiple_of(2) {
            continue;
        }
        let mut needle = Vec::with_capacity(own + 1);
        needle.resize(own, b' ');
        needle.push(fb);
        if hay.windows(needle.len()).any(|w| w == needle.as_slice()) {
            return lead - own;
        }
    }
    lead
}

fn resolve_row_refs(buf: i64, row_ns: i64, first: i64, lines: &[String]) -> HashMap<usize, RowRef> {
    let n = lines.len();
    if n == 0 {
        return HashMap::new();
    }
    let Ok(Object::Array(marks)) = api::call(
        "nvim_buf_get_extmarks",
        &[
            Object::Int(buf),
            Object::Int(row_ns),
            Object::Array(vec![Object::Int(first), Object::Int(0)]),
            Object::Array(vec![Object::Int(first + n as i64 - 1), Object::Int(-1)]),
            Object::Dict(vec![("details".to_owned(), Object::Bool(true))]),
        ],
    ) else {
        return HashMap::new();
    };
    PRIM_BUFS.with(|cell| {
        let map = cell.borrow();
        let Some(all) = map.get(&buf).map(|b| &b.refs) else {
            return HashMap::new();
        };
        let mut best: HashMap<usize, (i64, RowRef)> = HashMap::new();
        for mark in marks {
            let Object::Array(fields) = mark else {
                continue;
            };
            let (Some(Object::Int(mark_id)), Some(Object::Int(row))) =
                (fields.first(), fields.get(1))
            else {
                continue;
            };
            let invalid = matches!(
                fields.get(3),
                Some(Object::Dict(d)) if d.iter().any(|(k, v)| k == "invalid" && matches!(v, Object::Bool(true)))
            );
            if invalid {
                continue;
            }
            let rel = *row - first;
            if rel < 0 || (rel as usize) >= n {
                continue;
            }
            let idx = rel as usize;
            let Some(r) = all.get(mark_id) else {
                continue;
            };
            let (prefix, _) = split_id_prefix(&lines[idx]);
            if prefix.map(|(id, _)| id) != Some(r.id) {
                continue;
            }
            if best.get(&idx).is_none_or(|(prev_id, _)| *prev_id < *mark_id) {
                best.insert(idx, (*mark_id, r.clone()));
            }
        }
        best.into_iter().map(|(k, (_, r))| (k, r)).collect()
    })
}

pub fn name_column(buf: i64, row_1based: i64, row_ns: i64) -> Option<usize> {
    if row_1based < 1 {
        return None;
    }
    let idx0 = row_1based - 1;
    let Ok(Object::Array(lines_obj)) = api::call(
        "nvim_buf_get_lines",
        &[
            Object::Int(buf),
            Object::Int(idx0),
            Object::Int(idx0 + 1),
            Object::Bool(false),
        ],
    ) else {
        return None;
    };
    let Some(Object::Str(line)) = lines_obj.first() else {
        return None;
    };
    let (Some((_, prefix_len)), label) = split_id_prefix(line) else {
        return None;
    };
    let refs = resolve_row_refs(buf, row_ns, idx0, std::slice::from_ref(line));
    Some(prefix_len + label_indent(label, refs.get(&0)))
}

pub fn clamp_cursor(buf: i64, win: i64, row_ns: i64) -> bool {
    let Ok(Object::Array(cur)) = api::call("nvim_win_get_cursor", &[Object::Int(win)]) else {
        return false;
    };
    let (Some(Object::Int(row)), Some(Object::Int(col))) = (cur.first(), cur.get(1)) else {
        return false;
    };
    if let Some(min_col) = name_column(buf, *row, row_ns)
        && (*col as usize) < min_col
    {
        let _ = api::call(
            "nvim_win_set_cursor",
            &[
                Object::Int(win),
                Object::Array(vec![Object::Int(*row), Object::Int(min_col as i64)]),
            ],
        );
        return true;
    }
    false
}

pub fn track_row(buf: i64, idx: i64, line: &str, indent: usize, row_ns: i64) -> Option<i64> {
    let (Some((id, _)), label) = split_id_prefix(line) else {
        return None;
    };
    let mark_id = set_row_tracking_extmark(buf, row_ns, idx)?;
    PRIM_BUFS.with(|cell| {
        cell.borrow_mut().entry(buf).or_default().refs.insert(
            mark_id,
            RowRef {
                id,
                label: label.to_owned(),
                indent,
            },
        );
    });
    Some(mark_id)
}

pub fn path_row(buf: i64, path: &str) -> Option<usize> {
    PRIM_BUFS.with(|cell| {
        cell.borrow()
            .get(&buf)
            .and_then(|b| b.path_rows.get(path).copied())
    })
}

pub fn set_path_rows(buf: i64, path_rows: HashMap<String, usize>) {
    PRIM_BUFS.with(|cell| {
        cell.borrow_mut().entry(buf).or_default().path_rows = path_rows;
    });
}

pub fn clear_buf(buf: i64) {
    PRIM_BUFS.with(|cell| {
        cell.borrow_mut().remove(&buf);
    });
}

pub fn draw_tree(
    buf: i64,
    first: i64,
    last: i64,
    tree_ns: i64,
    row_ns: i64,
    root: &str,
    ignored: &HashMap<String, bool>,
) {
    let first0 = first.max(0);
    let line_count = match api::call("nvim_buf_line_count", &[Object::Int(buf)]) {
        Ok(Object::Int(n)) => n,
        _ => 0,
    };
    let finish = if last < 0 || last >= line_count {
        -1
    } else {
        last
    };
    let Ok(Object::Array(raw_objs)) = api::call(
        "nvim_buf_get_lines",
        &[
            Object::Int(buf),
            Object::Int(first0),
            Object::Int(finish),
            Object::Bool(false),
        ],
    ) else {
        return;
    };
    let lines: Vec<String> = raw_objs
        .into_iter()
        .map(|o| match o {
            Object::Str(s) => s,
            _ => String::new(),
        })
        .collect();
    let refs = resolve_row_refs(buf, row_ns, first0, &lines);
    let mut parents: HashMap<usize, String> = HashMap::new();
    parents.insert(0, root.to_owned());
    let mut mark_specs = Vec::new();
    for (off, line) in lines.iter().enumerate() {
        if line.is_empty() {
            continue;
        }
        let (prefix, label) = split_id_prefix(line);
        let prefix_len = prefix.map(|(_, len)| len).unwrap_or(0);
        let indent = if prefix.is_some() {
            label_indent(label, refs.get(&off))
        } else {
            label.bytes().take_while(|&b| b == b' ').count()
        };
        let depth = indent / 2;
        let raw_name = &label[indent..];
        let is_dir = raw_name.ends_with('/');
        let trimmed = if is_dir {
            &raw_name[..raw_name.len() - 1]
        } else {
            raw_name
        };
        let target = if indent.is_multiple_of(2)
            && let Some(parent) = parents.get(&depth)
        {
            let t = join_path(parent, &decode_name(trimmed));
            parents.retain(|&lvl, _| lvl <= depth);
            if is_dir {
                parents.insert(depth + 1, t.clone());
            }
            Some(t)
        } else {
            None
        };
        let dot = label.as_bytes().get(indent) == Some(&b'.');
        let is_ignored = target
            .as_deref()
            .and_then(|t| ignored.get(t).copied())
            .unwrap_or(false);
        let dimmed = dot || is_ignored;
        if depth > 0 || dimmed {
            mark_specs.push((
                first0 as usize + off,
                prefix_len,
                indent,
                depth,
                dimmed,
                line.len(),
            ));
        }
    }
    apply_tree_mark_specs(buf, tree_ns, first0, finish, &mark_specs);
}

/// Convenience helper: builds default `RowRenderSpec`s from a directory scan (recursive over `expanded`).
#[allow(clippy::too_many_arguments)]
pub fn build_default_rows(
    dir: &str,
    depth: usize,
    hidden: bool,
    show_ignored: bool,
    sort_key: &str,
    reverse: bool,
    expanded: &HashSet<String>,
    ignored: &HashMap<String, bool>,
    next_id: &mut i64,
    out: &mut Vec<RowRenderSpec>,
) {
    let listing = scan_dir(dir.as_bytes(), hidden, sort_key, reverse);
    for entry in listing {
        let entry_name = String::from_utf8_lossy(&entry.name);
        let entry_path = String::from_utf8_lossy(&entry.path).into_owned();
        let is_ignored = ignored.get(&entry_path).copied();
        if !show_ignored && is_ignored == Some(true) {
            continue;
        }
        *next_id += 1;
        let id = *next_id;
        let id_str = id.to_string();
        let prefix_len = 1 + id_str.len() + 1;
        let sp_len = depth * 2;
        let encoded = encode_name(&entry_name);
        let mut line = String::with_capacity(prefix_len + sp_len + encoded.len() + 1);
        line.push('/');
        line.push_str(&id_str);
        line.push(' ');
        for _ in 0..sp_len {
            line.push(' ');
        }
        line.push_str(&encoded);
        if entry.is_dir {
            line.push('/');
        }
        let label = line[prefix_len..].to_owned();
        let dimmed = entry.name.first() == Some(&b'.') || is_ignored == Some(true);
        let is_dir = entry.is_dir;
        out.push(RowRenderSpec {
            line,
            id: Some(id),
            label,
            indent: sp_len,
            depth,
            dimmed,
            prefix_len,
            path: Some(entry_path.clone()),
        });
        if is_dir && expanded.contains(&entry_path) {
            build_default_rows(
                &entry_path,
                depth + 1,
                hidden,
                show_ignored,
                sort_key,
                reverse,
                expanded,
                ignored,
                next_id,
                out,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_bytes_path_join_preserves_non_utf8() {
        let dir = b"/tmp/dir";
        let name = b"bad_\xff_name.txt";
        let joined = join_path_bytes(dir, name);
        assert_eq!(joined, b"/tmp/dir/bad_\xff_name.txt");
        #[cfg(unix)]
        {
            let os = os_str_from_bytes(&joined);
            assert_eq!(os_str_to_bytes(&os), joined);
        }
    }
}
