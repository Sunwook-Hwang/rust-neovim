//! Native Rust Explorer engine for Steel (`rvim/explorer`).
//!
//! Moves directory scanning, `lstat`/symlink-dir checks, sorting, persistent ID
//! and entry registries, filename percent-encoding/decoding, tree-row parsing,
//! and extmark calculation into contiguous Rust structures so `explorer.scm`
//! only coordinates Neovim buffer/window/autocmd state.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use steel::HashMap as SteelMap;
use steel::gc::Gc;
use steel::rerrs::ErrorKind;
use steel::rvals::SteelHashMap;
use steel::steel_vm::builtin::{
    Arity, BuiltInFunctionType, BuiltInModule, NativeFunctionDefinition,
};
use steel::{SteelErr, SteelVal};

#[derive(Clone, Debug)]
struct DirEntry {
    name: String,
    path: String,
    stat_key: String,
    size: u64,
    mtime_sec: i64,
    is_dir: bool,
    is_symlink: bool,
}

#[derive(Clone, Debug)]
struct EntryRecord {
    id: i64,
    entry: DirEntry,
}

#[derive(Default)]
struct BufferState {
    children: HashMap<String, Vec<DirEntry>>,
    originals: HashMap<i64, EntryRecord>,
    known: HashSet<i64>,
}

#[derive(Default)]
struct ExplorerStore {
    next_id: i64,
    ids: HashMap<String, i64>,
    entries: HashMap<i64, EntryRecord>,
    copied_ids: HashSet<i64>,
    buffers: HashMap<i64, BufferState>,
}

thread_local! {
    static STORE: RefCell<ExplorerStore> = RefCell::new(ExplorerStore::default());
}

fn join_path(dir: &str, name: &str) -> String {
    if dir == "/" {
        format!("/{name}")
    } else if dir.ends_with('/') {
        format!("{dir}{name}")
    } else {
        format!("{dir}/{name}")
    }
}

fn encode_name(name: &str) -> String {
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

fn decode_name(name: &str) -> String {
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

fn scan_and_sort_dir(dir: &str, hidden: bool, sort_key: &str, reverse: bool) -> Vec<DirEntry> {
    let Ok(rd) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for entry in rd.flatten() {
        let os_name = entry.file_name();
        let Some(name) = os_name.to_str() else {
            continue;
        };
        if !hidden && name.starts_with('.') {
            continue;
        }
        let full_path = join_path(dir, name);
        let Ok(lmeta) = fs::symlink_metadata(&full_path) else {
            continue;
        };
        let ft = lmeta.file_type();
        let is_symlink = ft.is_symlink();
        let is_dir = ft.is_dir()
            || (is_symlink
                && fs::metadata(&full_path)
                    .map(|m| m.is_dir())
                    .unwrap_or(false));
        let (stat_key, mtime_sec) = build_stat_key(&lmeta);
        items.push(DirEntry {
            name: name.to_owned(),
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

fn entry_record_to_steel(rec: &EntryRecord) -> SteelVal {
    let mut m = SteelMap::new();
    m.insert(
        SteelVal::StringV("id".into()),
        SteelVal::IntV(rec.id as isize),
    );
    m.insert(
        SteelVal::StringV("name".into()),
        SteelVal::StringV(rec.entry.name.as_str().into()),
    );
    m.insert(
        SteelVal::StringV("path".into()),
        SteelVal::StringV(rec.entry.path.as_str().into()),
    );
    m.insert(
        SteelVal::StringV("key".into()),
        SteelVal::StringV(rec.entry.stat_key.as_str().into()),
    );
    m.insert(
        SteelVal::StringV("size".into()),
        SteelVal::IntV(rec.entry.size as isize),
    );
    m.insert(
        SteelVal::StringV("mtime".into()),
        SteelVal::IntV(rec.entry.mtime_sec as isize),
    );
    m.insert(
        SteelVal::StringV("directory".into()),
        SteelVal::BoolV(rec.entry.is_dir),
    );
    m.insert(
        SteelVal::StringV("symlink".into()),
        SteelVal::BoolV(rec.entry.is_symlink),
    );
    SteelVal::HashMapV(SteelHashMap::from(Gc::new(m)))
}

fn hash_get_str<'a>(map: &'a SteelHashMap, key: &str) -> Option<&'a str> {
    let k = SteelVal::StringV(key.into());
    match map.get(&k) {
        Some(SteelVal::StringV(s)) => Some(s.as_str()),
        _ => None,
    }
}

fn hash_get_bool(map: &SteelHashMap, key: &str, default: bool) -> bool {
    let k = SteelVal::StringV(key.into());
    match map.get(&k) {
        Some(SteelVal::BoolV(b)) => *b,
        _ => default,
    }
}

fn collect_string_set(val: Option<&SteelVal>) -> HashSet<String> {
    let mut set = HashSet::new();
    match val {
        Some(SteelVal::HashMapV(map)) => {
            for (k, v) in map.iter() {
                if !matches!(v, SteelVal::BoolV(false))
                    && let SteelVal::StringV(s) = k
                {
                    set.insert(s.as_str().to_owned());
                }
            }
        }
        Some(SteelVal::ListV(list)) => {
            for item in list.iter() {
                if let SteelVal::StringV(s) = item {
                    set.insert(s.as_str().to_owned());
                }
            }
        }
        Some(SteelVal::VectorV(vec)) => {
            for item in vec.iter() {
                if let SteelVal::StringV(s) = item {
                    set.insert(s.as_str().to_owned());
                }
            }
        }
        _ => {}
    }
    set
}

fn collect_ignored_map(val: Option<&SteelVal>) -> HashMap<String, bool> {
    let mut out = HashMap::new();
    if let Some(SteelVal::HashMapV(map)) = val {
        for (k, v) in map.iter() {
            if let SteelVal::StringV(s) = k {
                let flag = !matches!(v, SteelVal::BoolV(false));
                out.insert(s.as_str().to_owned(), flag);
            }
        }
    }
    out
}

fn collect_lines_arg(val: &SteelVal, fn_name: &str) -> Result<Vec<String>, SteelErr> {
    match val {
        SteelVal::ListV(list) => Ok(list
            .iter()
            .map(|v| match v {
                SteelVal::StringV(s) => s.as_str().to_owned(),
                _ => String::new(),
            })
            .collect()),
        SteelVal::VectorV(vec) => Ok(vec
            .iter()
            .map(|v| match v {
                SteelVal::StringV(s) => s.as_str().to_owned(),
                _ => String::new(),
            })
            .collect()),
        SteelVal::MutableVector(mv) => Ok(mv.borrow(|v| {
            v.iter()
                .map(|item| match item {
                    SteelVal::StringV(s) => s.as_str().to_owned(),
                    _ => String::new(),
                })
                .collect()
        })),
        _ => Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            format!("{fn_name}: expected list or vector of lines"),
        )),
    }
}

/// Splits an optional `"/<digits> "` prefix off `line`.
/// Returns `(Some((id, prefix_len)), rest)` or `(None, line)`.
fn split_id_prefix(line: &str) -> (Option<(i64, usize)>, &str) {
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

#[allow(clippy::too_many_arguments)]
fn visit_tree(
    store: &mut ExplorerStore,
    buf: i64,
    dir: &str,
    depth: usize,
    git_paths: bool,
    hidden: bool,
    show_ignored: bool,
    sort_key: &str,
    reverse: bool,
    expanded: &HashSet<String>,
    ignored: &HashMap<String, bool>,
    lines: &mut Vec<SteelVal>,
    unchecked: &mut Vec<SteelVal>,
    marks: &mut Vec<SteelVal>,
    originals: &mut HashMap<i64, EntryRecord>,
) {
    let listing: Vec<DirEntry> = {
        let buf_state = store.buffers.entry(buf).or_default();
        if let Some(cached) = buf_state.children.get(dir) {
            cached.clone()
        } else {
            let scanned = scan_and_sort_dir(dir, hidden, sort_key, reverse);
            buf_state.children.insert(dir.to_owned(), scanned.clone());
            scanned
        }
    };

    for entry in listing {
        let is_ignored = ignored.get(&entry.path).copied();
        if !show_ignored && is_ignored == Some(true) {
            continue;
        }
        if git_paths && is_ignored.is_none() {
            unchecked.push(SteelVal::StringV(entry.path.as_str().into()));
        }
        let id = if let Some(&existing_id) = store.ids.get(&entry.path) {
            existing_id
        } else {
            store.next_id += 1;
            let nid = store.next_id;
            store.ids.insert(entry.path.clone(), nid);
            nid
        };
        let rec = EntryRecord {
            id,
            entry: entry.clone(),
        };
        store.entries.insert(id, rec.clone());
        originals.insert(id, rec);
        store.buffers.entry(buf).or_default().known.insert(id);

        let id_str = id.to_string();
        let prefix_len = 1 + id_str.len() + 1;
        let sp_len = depth * 2;
        let encoded = encode_name(&entry.name);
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
        let row_idx = lines.len();
        let line_len = line.len();
        let dimmed = entry.name.starts_with('.') || is_ignored == Some(true);
        if depth > 0 || dimmed {
            marks.push(SteelVal::ListV(
                vec![
                    SteelVal::IntV(row_idx as isize),
                    SteelVal::IntV(prefix_len as isize),
                    SteelVal::IntV(sp_len as isize),
                    SteelVal::IntV(depth as isize),
                    SteelVal::BoolV(dimmed),
                    SteelVal::IntV(line_len as isize),
                ]
                .into(),
            ));
        }
        lines.push(SteelVal::StringV(line.as_str().into()));

        if entry.is_dir && expanded.contains(&entry.path) {
            visit_tree(
                store,
                buf,
                &entry.path,
                depth + 1,
                git_paths && !entry.is_symlink,
                hidden,
                show_ignored,
                sort_key,
                reverse,
                expanded,
                ignored,
                lines,
                unchecked,
                marks,
                originals,
            );
        }
    }
}

fn explorer_render(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    crate::steel::api::check_arity("explorer-render", args.len(), 2, 2)?;
    let SteelVal::IntV(buf_raw) = &args[0] else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "explorer-render: buf must be an integer".into(),
        ));
    };
    let SteelVal::HashMapV(opts) = &args[1] else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "explorer-render: opts must be a hash".into(),
        ));
    };
    let Some(root) = hash_get_str(opts, "root") else {
        return Err(SteelErr::new(
            ErrorKind::Generic,
            "explorer-render: opts.root is required".into(),
        ));
    };
    let hidden = hash_get_bool(opts, "hidden", true);
    let show_ignored = hash_get_bool(opts, "show_ignored", true);
    let sort_key = hash_get_str(opts, "sort").unwrap_or("name");
    let reverse = hash_get_bool(opts, "reverse", false);
    let expanded = collect_string_set(opts.get(&SteelVal::StringV("expanded".into())));
    let ignored = collect_ignored_map(opts.get(&SteelVal::StringV("ignored".into())));
    let buf = *buf_raw as i64;

    let (lines, unchecked, marks) = STORE.with(|cell| {
        let mut store = cell.borrow_mut();
        let mut lines = Vec::new();
        let mut unchecked = Vec::new();
        let mut marks = Vec::new();
        let mut originals = HashMap::new();
        visit_tree(
            &mut store,
            buf,
            root,
            0,
            true,
            hidden,
            show_ignored,
            sort_key,
            reverse,
            &expanded,
            &ignored,
            &mut lines,
            &mut unchecked,
            &mut marks,
            &mut originals,
        );
        store.buffers.entry(buf).or_default().originals = originals;
        if lines.is_empty() {
            lines.push(SteelVal::StringV("".into()));
        }
        (lines, unchecked, marks)
    });

    let mut out = SteelMap::new();
    out.insert(
        SteelVal::StringV("lines".into()),
        SteelVal::ListV(lines.into()),
    );
    out.insert(
        SteelVal::StringV("unchecked".into()),
        SteelVal::ListV(unchecked.into()),
    );
    out.insert(
        SteelVal::StringV("marks".into()),
        SteelVal::ListV(marks.into()),
    );
    Ok(SteelVal::HashMapV(SteelHashMap::from(Gc::new(out))))
}

fn explorer_parse_rows(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    crate::steel::api::check_arity("explorer-parse-rows", args.len(), 2, 2)?;
    let SteelVal::StringV(root) = &args[0] else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "explorer-parse-rows: root must be a string".into(),
        ));
    };
    let lines = collect_lines_arg(&args[1], "explorer-parse-rows")?;

    let mut rows = SteelMap::new();
    let mut path_rows = SteelMap::new();
    let mut parents: HashMap<usize, String> = HashMap::new();
    parents.insert(0, root.as_str().to_owned());
    let mut failure: Option<String> = None;

    for (zero_idx, line) in lines.iter().enumerate() {
        if line.is_empty() {
            continue;
        }
        let idx = (zero_idx + 1) as isize;
        let (prefix, label) = split_id_prefix(line);
        let id = prefix.map(|(n, _)| n);
        let sp_len = label.bytes().take_while(|&b| b == b' ').count();
        let raw_name = &label[sp_len..];
        let depth = sp_len / 2;
        let is_dir = raw_name.ends_with('/');
        let raw_trimmed = if is_dir {
            &raw_name[..raw_name.len() - 1]
        } else {
            raw_name
        };
        let name = decode_name(raw_trimmed);
        let parent_dir = parents.get(&depth).cloned();

        if sp_len % 2 != 0 || parent_dir.is_none() {
            failure = Some(format!(
                "Invalid tree indentation at row {idx}; collapse folders before deleting their row"
            ));
            break;
        }
        let invalid_name = name.is_empty()
            || name.starts_with('/')
            || name.bytes().any(|b| b == b'\\' || b == 0)
            || name.contains("//")
            || name.split('/').any(|p| p == "." || p == "..");
        if invalid_name {
            failure = Some(format!("Use a relative path without '.' or '..': {label}"));
            break;
        }

        let target = join_path(parent_dir.as_deref().unwrap_or(""), &name);
        let mut row = SteelMap::new();
        row.insert(
            SteelVal::StringV("id".into()),
            match id {
                Some(n) => SteelVal::IntV(n as isize),
                None => SteelVal::BoolV(false),
            },
        );
        row.insert(
            SteelVal::StringV("target".into()),
            SteelVal::StringV(target.as_str().into()),
        );
        row.insert(
            SteelVal::StringV("directory".into()),
            SteelVal::BoolV(is_dir),
        );
        row.insert(
            SteelVal::StringV("depth".into()),
            SteelVal::IntV(depth as isize),
        );
        rows.insert(
            SteelVal::IntV(idx),
            SteelVal::HashMapV(SteelHashMap::from(Gc::new(row))),
        );
        path_rows.insert(
            SteelVal::StringV(target.as_str().into()),
            SteelVal::IntV(idx),
        );
        parents.retain(|&lvl, _| lvl <= depth);
        if is_dir {
            parents.insert(depth + 1, target);
        }
    }

    let mut out = SteelMap::new();
    out.insert(
        SteelVal::StringV("rows".into()),
        SteelVal::HashMapV(SteelHashMap::from(Gc::new(rows))),
    );
    out.insert(
        SteelVal::StringV("path_rows".into()),
        SteelVal::HashMapV(SteelHashMap::from(Gc::new(path_rows))),
    );
    out.insert(
        SteelVal::StringV("error".into()),
        match failure {
            Some(msg) => SteelVal::StringV(msg.as_str().into()),
            None => SteelVal::BoolV(false),
        },
    );
    Ok(SteelVal::HashMapV(SteelHashMap::from(Gc::new(out))))
}

fn explorer_draw_marks(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    crate::steel::api::check_arity("explorer-draw-marks", args.len(), 1, 4)?;
    let lines = collect_lines_arg(&args[0], "explorer-draw-marks")?;
    let ignored = collect_ignored_map(args.get(1));
    let rows_map = match args.get(2) {
        Some(SteelVal::HashMapV(m)) => Some(m),
        _ => None,
    };
    let first = match args.get(3) {
        Some(SteelVal::IntV(n)) => (*n).max(0) as usize,
        _ => 0,
    };

    let mut marks = Vec::new();
    for (off, line) in lines.iter().enumerate() {
        let (prefix, label) = split_id_prefix(line);
        let prefix_len = prefix.map(|(_, len)| len).unwrap_or(0);
        let sp_len = label.bytes().take_while(|&b| b == b' ').count();
        let depth = sp_len / 2;
        let idx = first + off;
        let dot = label.as_bytes().get(sp_len) == Some(&b'.');
        let is_ignored = if let Some(rm) = rows_map {
            let row_key = SteelVal::IntV((idx + 1) as isize);
            if let Some(SteelVal::HashMapV(row)) = rm.get(&row_key) {
                hash_get_str(row, "target")
                    .and_then(|t| ignored.get(t).copied())
                    .unwrap_or(false)
            } else {
                false
            }
        } else {
            false
        };
        let dimmed = dot || is_ignored;
        if depth > 0 || dimmed {
            marks.push(SteelVal::ListV(
                vec![
                    SteelVal::IntV(idx as isize),
                    SteelVal::IntV(prefix_len as isize),
                    SteelVal::IntV(sp_len as isize),
                    SteelVal::IntV(depth as isize),
                    SteelVal::BoolV(dimmed),
                    SteelVal::IntV(line.len() as isize),
                ]
                .into(),
            ));
        }
    }
    Ok(SteelVal::ListV(marks.into()))
}

fn explorer_entry(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    crate::steel::api::check_arity("explorer-entry", args.len(), 1, 1)?;
    let SteelVal::IntV(id) = &args[0] else {
        return Ok(SteelVal::BoolV(false));
    };
    let key = *id as i64;
    STORE.with(|cell| {
        let store = cell.borrow();
        Ok(store
            .entries
            .get(&key)
            .map(entry_record_to_steel)
            .unwrap_or(SteelVal::BoolV(false)))
    })
}

fn explorer_originals(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    crate::steel::api::check_arity("explorer-originals", args.len(), 1, 1)?;
    let SteelVal::IntV(buf) = &args[0] else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "explorer-originals: buf must be an integer".into(),
        ));
    };
    let buf_id = *buf as i64;
    STORE.with(|cell| {
        let store = cell.borrow();
        let mut out = SteelMap::new();
        if let Some(st) = store.buffers.get(&buf_id) {
            for (&id, rec) in &st.originals {
                out.insert(SteelVal::IntV(id as isize), entry_record_to_steel(rec));
            }
        }
        Ok(SteelVal::HashMapV(SteelHashMap::from(Gc::new(out))))
    })
}

fn explorer_invalidate(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    crate::steel::api::check_arity("explorer-invalidate", args.len(), 1, 2)?;
    let SteelVal::IntV(buf) = &args[0] else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "explorer-invalidate: buf must be an integer".into(),
        ));
    };
    let buf_id = *buf as i64;
    let dirs = args.get(1);
    let changed = STORE.with(|cell| {
        let mut store = cell.borrow_mut();
        let Some(st) = store.buffers.get_mut(&buf_id) else {
            return false;
        };
        match dirs {
            None | Some(SteelVal::BoolV(false)) => {
                let had = !st.children.is_empty();
                st.children.clear();
                had
            }
            Some(val) => {
                let set = collect_string_set(Some(val));
                let mut hit = false;
                for dir in set {
                    if st.children.remove(&dir).is_some() {
                        hit = true;
                    }
                }
                hit
            }
        }
    });
    Ok(SteelVal::BoolV(changed))
}

fn explorer_mark_copied(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    crate::steel::api::check_arity("explorer-mark-copied", args.len(), 1, 1)?;
    let SteelVal::IntV(id) = &args[0] else {
        return Ok(SteelVal::BoolV(false));
    };
    let key = *id as i64;
    let marked = STORE.with(|cell| {
        let mut store = cell.borrow_mut();
        if store.entries.contains_key(&key) {
            store.copied_ids.insert(key);
            true
        } else {
            false
        }
    });
    Ok(SteelVal::BoolV(marked))
}

fn within_path(path: &str, dir: &str) -> bool {
    path == dir
        || (path.len() > dir.len() && path.starts_with(dir) && path.as_bytes()[dir.len()] == b'/')
}

fn explorer_rename_ids(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    crate::steel::api::check_arity("explorer-rename-ids", args.len(), 2, 3)?;
    let SteelVal::StringV(src) = &args[0] else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "explorer-rename-ids: src must be a string".into(),
        ));
    };
    let SteelVal::StringV(dst) = &args[1] else {
        return Err(SteelErr::new(
            ErrorKind::TypeMismatch,
            "explorer-rename-ids: dst must be a string".into(),
        ));
    };
    let is_dir = matches!(args.get(2), Some(SteelVal::BoolV(true)));
    let sp = src.as_str();
    let tgt = dst.as_str();

    STORE.with(|cell| {
        let mut store = cell.borrow_mut();
        let matched: Vec<(String, i64)> = store
            .ids
            .iter()
            .filter(|(p, _)| p.as_str() == sp || (is_dir && within_path(p.as_str(), sp)))
            .map(|(p, &id)| (p.clone(), id))
            .collect();
        for (old_p, id) in matched {
            store.ids.remove(&old_p);
            let new_p = format!("{tgt}{}", &old_p[sp.len()..]);
            store.ids.insert(new_p.clone(), id);
            if let Some(rec) = store.entries.get_mut(&id) {
                rec.entry.path = new_p.clone();
                if let Some(base) = Path::new(&new_p).file_name().and_then(|n| n.to_str()) {
                    rec.entry.name = base.to_owned();
                }
            }
        }
    });
    Ok(SteelVal::Void)
}

fn explorer_wipeout(args: &[SteelVal]) -> Result<SteelVal, SteelErr> {
    crate::steel::api::check_arity("explorer-wipeout", args.len(), 1, 1)?;
    let SteelVal::IntV(buf) = &args[0] else {
        return Ok(SteelVal::Void);
    };
    let buf_id = *buf as i64;
    STORE.with(|cell| {
        let mut store = cell.borrow_mut();
        let Some(removed) = store.buffers.remove(&buf_id) else {
            return;
        };
        for id in removed.known {
            let retained = store.copied_ids.contains(&id)
                || store.buffers.values().any(|st| st.known.contains(&id));
            if !retained
                && let Some(rec) = store.entries.remove(&id)
                && store.ids.get(&rec.entry.path) == Some(&id)
            {
                store.ids.remove(&rec.entry.path);
            }
        }
    });
    Ok(SteelVal::Void)
}

/// Builds the `"rvim/explorer"` Steel built-in module.
pub(crate) fn build_explorer_module() -> BuiltInModule {
    type BuiltinEntry = (
        &'static str,
        fn(&[SteelVal]) -> Result<SteelVal, SteelErr>,
        Arity,
    );
    let mut module = BuiltInModule::new("rvim/explorer");
    let defs: &[BuiltinEntry] = &[
        ("explorer-render", explorer_render, Arity::Exact(2)),
        ("explorer-parse-rows", explorer_parse_rows, Arity::Exact(2)),
        (
            "explorer-draw-marks",
            explorer_draw_marks,
            Arity::Range(1, 4),
        ),
        ("explorer-entry", explorer_entry, Arity::Exact(1)),
        ("explorer-originals", explorer_originals, Arity::Exact(1)),
        (
            "explorer-invalidate",
            explorer_invalidate,
            Arity::Range(1, 2),
        ),
        (
            "explorer-mark-copied",
            explorer_mark_copied,
            Arity::Exact(1),
        ),
        (
            "explorer-rename-ids",
            explorer_rename_ids,
            Arity::Range(2, 3),
        ),
        ("explorer-wipeout", explorer_wipeout, Arity::Exact(1)),
    ];
    crate::steel::api::register_reference_fns(&mut module, defs);
    module
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_decode_roundtrip() {
        for raw in [
            "plain.txt",
            "  leading space.txt",
            "100% done\t\n\r",
            "middle  spaces",
        ] {
            let enc = encode_name(raw);
            assert_eq!(decode_name(&enc), raw);
        }
        assert_eq!(encode_name("  a b"), "%20%20a b");
        assert_eq!(encode_name("a%b"), "a%25b");
    }

    #[test]
    fn parse_rows_validates_tree_and_errors() {
        let lines = SteelVal::ListV(
            vec![
                SteelVal::StringV("/1 dir/".into()),
                SteelVal::StringV("/2   file.txt".into()),
                SteelVal::StringV("".into()),
                SteelVal::StringV("new.rs".into()),
            ]
            .into(),
        );
        let res = explorer_parse_rows(&[SteelVal::StringV("/root".into()), lines]).unwrap();
        let SteelVal::HashMapV(map) = res else {
            panic!("expected hash");
        };
        assert_eq!(
            map.get(&SteelVal::StringV("error".into())),
            Some(&SteelVal::BoolV(false))
        );
        let Some(SteelVal::HashMapV(path_rows)) = map.get(&SteelVal::StringV("path_rows".into()))
        else {
            panic!("expected path_rows");
        };
        assert_eq!(
            path_rows.get(&SteelVal::StringV("/root/dir/file.txt".into())),
            Some(&SteelVal::IntV(2))
        );
        assert_eq!(
            path_rows.get(&SteelVal::StringV("/root/new.rs".into())),
            Some(&SteelVal::IntV(4))
        );

        let bad = SteelVal::ListV(vec![SteelVal::StringV("   odd.txt".into())].into());
        let bad_res = explorer_parse_rows(&[SteelVal::StringV("/root".into()), bad]).unwrap();
        let SteelVal::HashMapV(bmap) = bad_res else {
            panic!("expected hash");
        };
        assert!(matches!(
            bmap.get(&SteelVal::StringV("error".into())),
            Some(SteelVal::StringV(s)) if s.as_str().contains("Invalid tree indentation")
        ));
    }

    #[test]
    fn scan_and_render_sorts_dirs_first_and_persists_ids() {
        let tmp = std::env::temp_dir().join(format!("rvi-explorer-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("b_dir")).unwrap();
        fs::write(tmp.join("a_file.txt"), "hello").unwrap();
        fs::write(tmp.join(".hidden"), "h").unwrap();

        let entries = scan_and_sort_dir(tmp.to_str().unwrap(), false, "name", false);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].name, "b_dir");
        assert!(entries[0].is_dir);
        assert_eq!(entries[1].name, "a_file.txt");

        let mut opts = SteelMap::new();
        opts.insert(
            SteelVal::StringV("root".into()),
            SteelVal::StringV(tmp.to_str().unwrap().into()),
        );
        opts.insert(SteelVal::StringV("hidden".into()), SteelVal::BoolV(true));
        let opts_val = SteelVal::HashMapV(SteelHashMap::from(Gc::new(opts)));
        let r1 = explorer_render(&[SteelVal::IntV(999), opts_val.clone()]).unwrap();
        let r2 = explorer_render(&[SteelVal::IntV(999), opts_val]).unwrap();
        let (SteelVal::HashMapV(m1), SteelVal::HashMapV(m2)) = (r1, r2) else {
            panic!("expected maps");
        };
        assert_eq!(
            m1.get(&SteelVal::StringV("lines".into())),
            m2.get(&SteelVal::StringV("lines".into()))
        );
        let _ = explorer_wipeout(&[SteelVal::IntV(999)]);
        let _ = fs::remove_dir_all(&tmp);
    }
}
