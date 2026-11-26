//! Applying edits to buffers and files: `apply_text_edits`,
//! `apply_text_document_edit`, `apply_workspace_edit` and `rename` from
//! `util.lua`, edit by edit through `nvim_buf_set_text` so marks, extmarks
//! and the cursor move the way they do upstream.

use std::path::Path;

use super::OffsetEncoding;
use super::api::{self, int};
use super::client::uri_to_fname;
use super::completion::lua_sort;
use super::json::Json;
use super::state::{self, Bufnr};
use super::util::{line_byte_from_position, notify_once, uri_to_bufnr};
use crate::script::Object;

fn line(buf: i64, row: i64) -> Result<String, String> {
    Ok(api::buf_lines(buf, row, row + 1)?
        .into_iter()
        .next()
        .unwrap_or_default())
}

fn line_count(buf: i64) -> Result<i64, String> {
    api::int_of("nvim_buf_line_count", &[Object::Int(buf)])
}

fn strs(lines: &[&str]) -> Object {
    Object::Array(lines.iter().map(|l| Object::Str((*l).to_owned())).collect())
}

fn pos(range: &Json, key: &str) -> (i64, i64) {
    let p = range.get(key);
    let get = |k| p.and_then(|p| p.get(k)).and_then(Json::as_i64).unwrap_or(0);
    (get("line"), get("character"))
}

fn position(line: i64, character: i64) -> Json {
    Json::Object(vec![
        ("line".into(), Json::Int(line)),
        ("character".into(), Json::Int(character)),
    ])
}

struct Edit {
    index: usize,
    start: (i64, i64),
    end: (i64, i64),
    new_text: String,
    annotation: Option<String>,
}

fn annotation_text(annotations: &Json, id: &str) -> Result<(String, bool), String> {
    let a = annotations
        .get(id)
        .ok_or_else(|| format!("No change annotation found for ID: {id}"))?;
    let label = a.get("label").and_then(Json::as_str).unwrap_or_default();
    let text = match a.get("description").and_then(Json::as_str) {
        Some(d) => format!("{label}: {d}"),
        None => label.to_owned(),
    };
    let confirm = matches!(a.get("needsConfirmation"), Some(Json::Bool(true)));
    Ok((text, confirm))
}

/// Counts per annotation id in first-seen order.
fn count_by_id(ids: impl Iterator<Item = String>) -> Vec<(String, i64)> {
    let mut out: Vec<(String, i64)> = Vec::new();
    for id in ids {
        match out.iter_mut().find(|(k, _)| *k == id) {
            Some((_, n)) => *n += 1,
            None => out.push((id, 1)),
        }
    }
    out
}

fn with_count(text: String, count: i64) -> String {
    if count > 1 {
        format!("{text} ({count})")
    } else {
        text
    }
}

/// `vim.lsp.util.apply_text_edits(text_edits, bufnr, position_encoding, change_annotations)`.
pub(crate) fn apply_text_edits(
    text_edits: &[Json],
    buf: i64,
    enc: OffsetEncoding,
    change_annotations: Option<&Json>,
) -> Result<(), String> {
    if text_edits.is_empty() {
        return Ok(());
    }
    if buf == 0 {
        return Err("Explicit buffer number is required".into());
    }
    if !api::call("nvim_buf_is_loaded", &[Object::Int(buf)])?.is_truthy() {
        api::call_function("bufload", vec![Object::Int(buf)])?;
    }
    let mut edits: Vec<Edit> = text_edits
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let range = e.get("range").unwrap_or(&Json::Null);
            let (mut start, mut end) = (pos(range, "start"), pos(range, "end"));
            if start > end {
                std::mem::swap(&mut start, &mut end);
            }
            Edit {
                index: i + 1,
                start,
                end,
                new_text: e
                    .get("newText")
                    .and_then(Json::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                annotation: e
                    .get("annotationId")
                    .and_then(Json::as_str)
                    .map(str::to_owned),
            }
        })
        .collect();

    let annotated = edits.iter().filter_map(|e| e.annotation.clone());
    let change_count = count_by_id(annotated);
    let mut confirmations = Vec::new();
    for edit in &edits {
        if let Some(id) = &edit.annotation {
            let annotations = change_annotations
                .ok_or("change_annotations must be provided for annotated text edits")?;
            if annotation_text(annotations, id)?.1 {
                confirmations.push(id.clone());
            }
        }
    }
    let confirmations = count_by_id(confirmations.into_iter());

    let mut marks: Vec<(String, (i64, i64))> = Vec::new();
    let mut has_eol_text_edit = false;
    let mut apply = |edits: &mut Vec<Edit>| -> Result<(), String> {
        lua_sort(edits, &|a: &Edit, b: &Edit| {
            if a.start.0 != b.start.0 {
                return a.start.0 > b.start.0;
            }
            if a.start.1 != b.start.1 {
                return a.start.1 > b.start.1;
            }
            a.index > b.index
        });
        for m in mark_list(buf)? {
            let (name, row, col) = m;
            if name.len() == 2 && name.starts_with('\'') && name.as_bytes()[1].is_ascii_lowercase()
            {
                marks.retain(|(n, _)| n != &name[1..]);
                marks.push((name[1..].to_owned(), (row, col - 1)));
            }
        }
        for edit in edits.iter() {
            let new_text = edit.new_text.replace("\r\n", "\n").replace('\r', "\n");
            let (start_row, end_row0) = (edit.start.0, edit.end.0);
            let start_col =
                line_byte_from_position(buf, &position(edit.start.0, edit.start.1), enc)?;
            let mut end_row = end_row0;
            let mut end_col = line_byte_from_position(buf, &position(edit.end.0, edit.end.1), enc)?;
            let mut text: Vec<&str> = new_text.split('\n').collect();
            let max = line_count(buf)?;
            if max <= start_row {
                api::call(
                    "nvim_buf_set_lines",
                    &[
                        Object::Int(buf),
                        Object::Int(max),
                        Object::Int(max),
                        Object::Bool(false),
                        strs(&text),
                    ],
                )?;
                has_eol_text_edit = true;
                continue;
            }
            let last_line_len = line(buf, end_row.min(max - 1))?.len() as i64;
            if max <= end_row {
                end_row = max - 1;
                end_col = last_line_len;
                has_eol_text_edit = true;
            } else if end_col >= last_line_len && edit.end.1 > end_col && new_text.ends_with('\n') {
                text.pop();
            }
            end_col = end_col.min(last_line_len);
            api::call(
                "nvim_buf_set_text",
                &[
                    Object::Int(buf),
                    Object::Int(start_row),
                    Object::Int(start_col),
                    Object::Int(end_row),
                    Object::Int(end_col),
                    strs(&text),
                ],
            )?;
        }
        Ok(())
    };

    if confirmations.is_empty() {
        apply(&mut edits)?;
    } else {
        let annotations = change_annotations.unwrap_or(&Json::Null);
        let mut message = vec!["Apply all changes?".to_owned()];
        for (id, count) in &confirmations {
            message.push(with_count(annotation_text(annotations, id)?.0, *count));
        }
        let response = api::call_function(
            "confirm",
            vec![
                Object::Str(message.join("\n")),
                Object::Str("&Yes\n&No".into()),
                Object::Int(1),
                Object::Str("Question".into()),
            ],
        )?;
        if int(&response) != 1 {
            return Ok(());
        }
        apply(&mut edits)?;
    }

    if let Some(annotations) = change_annotations
        && !change_count.is_empty()
    {
        let mut message = vec!["Applied changes:".to_owned()];
        for (id, count) in &change_count {
            message.push(with_count(annotation_text(annotations, id)?.0, *count));
        }
        api::notify(&message.join("\n"), api::LOG_INFO);
    }

    let max = line_count(buf)?;
    for (name, _, _) in mark_list(buf)? {
        let short = name.get(1..).unwrap_or_default().to_owned();
        marks.retain(|(n, _)| *n != short);
    }
    for (mark, (row, col)) in marks {
        let row = row.min(max);
        let col = col.min(line(buf, row - 1)?.len() as i64);
        api::call(
            "nvim_buf_set_mark",
            &[
                Object::Int(buf),
                Object::Str(mark),
                Object::Int(row),
                Object::Int(col),
                Object::Dict(Vec::new()),
            ],
        )?;
    }

    let bo = |name: &str| api::buf_option(buf, name).map(|v| v.is_truthy());
    let fix_eol = has_eol_text_edit
        && (bo("eol")? || (bo("fixeol")? && !bo("binary")?))
        && line(buf, max - 1)?.is_empty();
    if fix_eol {
        api::call(
            "nvim_buf_set_lines",
            &[
                Object::Int(buf),
                Object::Int(-2),
                Object::Int(-1),
                Object::Bool(false),
                Object::Array(Vec::new()),
            ],
        )?;
    }
    Ok(())
}

/// `vim.fn.getmarklist(buf)` as `(mark, lnum, col)`.
fn mark_list(buf: i64) -> Result<Vec<(String, i64, i64)>, String> {
    let Object::Array(items) = api::call_function("getmarklist", vec![Object::Int(buf)])? else {
        return Ok(Vec::new());
    };
    Ok(items
        .iter()
        .filter_map(|m| {
            let name = match super::convert::field(m, "mark")? {
                Object::Str(s) => s.clone(),
                _ => return None,
            };
            let Object::Array(p) = super::convert::field(m, "pos")? else {
                return None;
            };
            Some((name, p.get(1).map(int)?, p.get(2).map(int)?))
        })
        .collect())
}

/// `vim.lsp.util.apply_text_document_edit(edit, index, position_encoding, change_annotations)`.
pub(crate) fn apply_text_document_edit(
    edit: &Json,
    index: Option<usize>,
    enc: Option<OffsetEncoding>,
    change_annotations: Option<&Json>,
) -> Result<(), String> {
    let document = edit.get("textDocument").unwrap_or(&Json::Null);
    let uri = document
        .get("uri")
        .and_then(Json::as_str)
        .unwrap_or_default();
    let buf = uri_to_bufnr(uri);
    let Some(enc) = enc else {
        notify_once(
            "apply_text_document_edit must be called with valid position encoding",
            api::LOG_WARN,
        );
        return Ok(());
    };
    if index.is_none_or(|i| i <= 1)
        && let Some(version) = document.get("version").and_then(Json::as_i64)
        && version > 0
        && state::buf_version(Bufnr(buf as i32)) > version
    {
        api::call(
            "nvim_echo",
            &[
                Object::Array(vec![Object::Array(vec![Object::Str(format!(
                    "Buffer \t{uri}\t newer than edits."
                ))])]),
                Object::Bool(true),
                Object::Dict(Vec::new()),
            ],
        )?;
        return Ok(());
    }
    let edits = edit.get("edits").and_then(Json::as_array).unwrap_or(&[]);
    apply_text_edits(edits, buf, enc, change_annotations)
}

fn uv_error(err: &std::io::Error, path: &str) -> String {
    #[cfg(not(test))]
    {
        let code = err.raw_os_error().unwrap_or(0);
        let error = crate::runtime_rs::uv::error::UvError::from_sys_error(code);
        let description = super::transport_uv::uv_err_text(error);
        format!("{description}: {path}")
    }
    #[cfg(test)]
    {
        format!("{err}: {path}")
    }
}

/// `vim.fs.rm(path, {force, recursive})`.
fn fs_rm(path: &str, force: bool, recursive: bool) -> Result<(), String> {
    fn rm(path: &Path, is_dir: bool, recursive: bool, force: bool) -> Result<(), String> {
        let shown = path.to_string_lossy();
        let result = if is_dir {
            if recursive {
                let entries = std::fs::read_dir(path).map_err(|e| uv_error(&e, &shown))?;
                for entry in entries.flatten() {
                    let dir = entry.file_type().is_ok_and(|t| t.is_dir());
                    rm(&entry.path(), dir, true, force)?;
                }
            } else if !force {
                return Err(format!("{shown} is a directory"));
            }
            std::fs::remove_dir(path)
        } else {
            std::fs::remove_file(path)
        };
        match result {
            Err(e) if !force || e.kind() != std::io::ErrorKind::NotFound => {
                Err(uv_error(&e, &shown))
            }
            _ => Ok(()),
        }
    }
    match std::fs::symlink_metadata(path) {
        Ok(meta) => rm(Path::new(path), meta.is_dir(), recursive, force),
        Err(e) if force && e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(uv_error(&e, path)),
    }
}

fn opt_true(opts: Option<&Json>, key: &str) -> bool {
    matches!(opts.and_then(|o| o.get(key)), Some(Json::Bool(true)))
}

fn create_file(change: &Json) -> Result<(), String> {
    let opts = change.get("options");
    let fname = uri_to_fname(change.get("uri").and_then(Json::as_str).unwrap_or_default());
    if !opt_true(opts, "ignoreIfExists") || opt_true(opts, "overwrite") {
        if let Some(dir) = Path::new(&fname).parent() {
            api::call_function(
                "mkdir",
                vec![
                    Object::Str(dir.to_string_lossy().into_owned()),
                    Object::Str("p".into()),
                ],
            )?;
        }
        let _ = std::fs::File::create(&fname);
    }
    api::call_function("bufadd", vec![Object::Str(fname)])?;
    Ok(())
}

fn delete_file(change: &Json) -> Result<(), String> {
    let opts = change.get("options");
    let fname = uri_to_fname(change.get("uri").and_then(Json::as_str).unwrap_or_default());
    let buf = api::call_function("bufadd", vec![Object::Str(fname.clone())])?;
    fs_rm(
        &fname,
        opt_true(opts, "ignoreIfNotExists"),
        opt_true(opts, "recursive"),
    )?;
    api::call(
        "nvim_buf_delete",
        &[
            buf,
            Object::Dict(vec![("force".into(), Object::Bool(true))]),
        ],
    )?;
    Ok(())
}

/// `vim.lsp.util.rename(old_fname, new_fname, opts)`.
fn rename(old_fname: &str, new_fname: &str, opts: Option<&Json>) -> Result<(), String> {
    let skip = !opt_true(opts, "overwrite") || opt_true(opts, "ignoreIfExists");
    let Ok(old_full) = std::fs::canonicalize(old_fname) else {
        api::notify(&format!("Invalid path: {old_fname}"), 4);
        return Ok(());
    };
    let old_full = old_full.to_string_lossy().into_owned();
    if Path::new(new_fname).exists() && skip {
        api::notify(&format!("{new_fname} already exists. Skipping rename."), 4);
        return Ok(());
    }
    let mut buffers = Vec::new();
    for buf in writable_bufs(&old_full)? {
        let old_name = api::str_of("nvim_buf_get_name", &[Object::Int(buf)])?;
        let new_name = old_name
            .strip_prefix(&old_full)
            .map_or_else(|| old_name.clone(), |suffix| format!("{new_fname}{suffix}"));
        let name = Object::Str(new_name.clone());
        if int(&api::call_function("bufexists", vec![name.clone()])?) == 1 {
            let existing = api::call_function("bufnr", vec![name])?;
            if skip && api::call("nvim_buf_is_loaded", std::slice::from_ref(&existing))?.is_truthy()
            {
                api::notify(
                    &format!("{new_name} already exists in the buffer list. Skipping rename."),
                    4,
                );
                return Ok(());
            }
            api::call("nvim_buf_delete", &[existing, Object::Dict(vec![])])?;
        }
        buffers.push((buf, old_name, new_name));
    }
    if let Some(dir) = Path::new(new_fname).parent() {
        api::call_function(
            "mkdir",
            vec![
                Object::Str(dir.to_string_lossy().into_owned()),
                Object::Str("p".into()),
            ],
        )?;
    }
    std::fs::rename(&old_full, new_fname).map_err(|e| e.to_string())?;
    let undofile = |f: &str| -> Result<String, String> {
        api::str_of(
            "nvim_call_function",
            &[
                Object::Str("undofile".into()),
                Object::Array(vec![Object::Str(f.to_owned())]),
            ],
        )
    };
    let old_undo = undofile(&old_full)?;
    if Path::new(&old_undo).exists() {
        let new_undo = undofile(new_fname)?;
        if let Some(dir) = Path::new(&new_undo).parent() {
            api::call_function(
                "mkdir",
                vec![
                    Object::Str(dir.to_string_lossy().into_owned()),
                    Object::Str("p".into()),
                ],
            )?;
        }
        let _ = std::fs::rename(old_undo, new_undo);
    }
    for (buf, old_name, new_name) in buffers {
        let escaped = api::call_function("fnameescape", vec![Object::Str(new_name)])?;
        api::buf_call(buf as i32, || {
            let Object::Str(escaped) = escaped else {
                return Err("fnameescape did not return a string".into());
            };
            api::command(&format!("keepalt saveas! {escaped}"))
        })?;
        let old_buf = api::call_function("bufnr", vec![Object::Str(old_name)])?;
        api::command(&format!("bdelete! {}", int(&old_buf)))?;
    }
    Ok(())
}

/// `get_writable_bufs(prefix)`.
fn writable_bufs(prefix: &str) -> Result<Vec<i64>, String> {
    let prefix: Vec<&str> = prefix.split('/').collect();
    let Object::Array(bufs) = api::call("nvim_list_bufs", &[])? else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for buf in bufs.iter().map(int) {
        if !api::call("nvim_buf_is_loaded", &[Object::Int(buf)])?.is_truthy() {
            continue;
        }
        let buftype = api::buf_option(buf, "buftype")?;
        if matches!(&buftype, Object::Str(s) if s == "nofile" || s == "nowrite") {
            continue;
        }
        let name = api::str_of("nvim_buf_get_name", &[Object::Int(buf)])?;
        let path = normalize(&name);
        let parts: Vec<&str> = path.split('/').collect();
        if prefix
            .iter()
            .enumerate()
            .all(|(i, c)| parts.get(i) == Some(c))
        {
            out.push(buf);
        }
    }
    Ok(out)
}

/// `vim.fs.normalize(path, {expand_env = false})` on a Unix path.
fn normalize(path: &str) -> String {
    let path = match path.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => {
            format!("{}{rest}", std::env::var("HOME").unwrap_or_default())
        }
        _ => path.to_owned(),
    };
    let absolute = path.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|p| *p != "..") => {
                parts.pop();
            }
            ".." if absolute => {}
            p => parts.push(p),
        }
    }
    let joined = parts.join("/");
    match (absolute, joined.is_empty()) {
        (true, _) => format!("/{joined}"),
        (false, true) => ".".into(),
        (false, false) => joined,
    }
}

fn set_listed(buf: i64) -> Result<(), String> {
    if !api::buf_option(buf, "buflisted")?.is_truthy() {
        api::set_buf_option(buf, "buflisted", Object::Bool(true))?;
    }
    Ok(())
}

/// `vim.lsp.util.apply_workspace_edit(workspace_edit, position_encoding)`.
pub(crate) fn apply_workspace_edit(edit: &Json, enc: Option<OffsetEncoding>) -> Result<(), String> {
    let Some(enc) = enc else {
        notify_once(
            "apply_workspace_edit must be called with valid position encoding",
            api::LOG_WARN,
        );
        return Ok(());
    };
    let annotations = edit.get("changeAnnotations").filter(|a| !a.is_null());
    if let Some(changes) = edit.get("documentChanges").and_then(Json::as_array) {
        for (i, change) in changes.iter().enumerate() {
            match change.get("kind").and_then(Json::as_str) {
                Some("rename") => {
                    let uri = |k: &str| {
                        uri_to_fname(change.get(k).and_then(Json::as_str).unwrap_or_default())
                    };
                    rename(&uri("oldUri"), &uri("newUri"), change.get("options"))?;
                }
                Some("create") => create_file(change)?,
                Some("delete") => delete_file(change)?,
                Some(_) => {
                    return Err(format!(
                        "Unsupported change: {:?}",
                        super::inspect::inspect(change, "\n", "  ")
                    ));
                }
                None => {
                    let uri = change
                        .get("textDocument")
                        .and_then(|d| d.get("uri"))
                        .and_then(Json::as_str)
                        .unwrap_or_default();
                    let buf = uri_to_bufnr(uri);
                    apply_text_document_edit(change, Some(i + 1), Some(enc), annotations)?;
                    set_listed(buf)?;
                }
            }
        }
        return Ok(());
    }
    let Some(Json::Object(all)) = edit.get("changes") else {
        return Ok(());
    };
    for (uri, changes) in all {
        let buf = uri_to_bufnr(uri);
        apply_text_edits(changes.as_array().unwrap_or(&[]), buf, enc, annotations)?;
        set_listed(buf)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::normalize;

    #[test]
    fn normalize_matches_vim_fs() {
        assert_eq!(normalize("/a//b/./c/../d/"), "/a/b/d");
        assert_eq!(normalize("/.."), "/");
    }
}
