//! Mark-tree inspection formatting using safe Rust buffers with a single FFI handoff in `mt_inspect`.
use super::{iterator::NodeRef, *};
use crate::{
    decoration::ApiString,
    garray::{self, GArray},
};
use std::io::Write as _;

pub fn mt_dbg_id(id: u64) -> u64 {
    (id >> 1) & 0xffff_ffff
}

/// Formats sorted intersection IDs as `{id1;id2},` for text inspection.
pub(crate) fn format_intersections_bracket(out: &mut Vec<u8>, ids: &[u64]) {
    if ids.is_empty() {
        return;
    }
    for (i, &id) in ids.iter().enumerate() {
        out.push(if i == 0 { b'{' } else { b';' });
        let _ = write!(out, "{}", mt_dbg_id(id));
    }
    out.extend_from_slice(b"},");
}

/// Formats a single key entry `row/col` (and optional `:<id>` / `:id>`).
pub(crate) fn format_key_entry(out: &mut Vec<u8>, pos: Pos, key: &Key, include_key: bool) {
    let _ = write!(out, "{}/{}", pos.row, pos.col);
    if include_key {
        out.push(b':');
        if key.flags & (PAIRED | END) == PAIRED {
            out.push(b'<');
        }
        let _ = write!(out, "{}", key.id);
        if key.flags & END != 0 {
            out.push(b'>');
        }
    }
}

/// Computes the DOT node identifier truncated to 63 bytes (matching the original fixed buffer).
pub(crate) fn format_dot_node_name(parent: Option<&str>, level: i16, parent_index: i16) -> String {
    let mut name = String::with_capacity(64);
    match parent {
        Some(p) => {
            let prefix_len = p.len().min(63);
            name.push_str(&p[..prefix_len]);
            let suffix = format!("_{}{}", char::from((97 + level as i32) as u8), parent_index);
            let avail = 63usize.saturating_sub(name.len());
            name.push_str(&suffix[..suffix.len().min(avail)]);
        }
        None => name.push_str("MTNode"),
    }
    name
}

/// Formats a DOT HTML table node definition and optional edge from `parent`.
pub(crate) fn format_dot_node_header(
    out: &mut Vec<u8>,
    name: &str,
    parent: Option<&str>,
    ids: &[u64],
    keys: &[Key],
) {
    let _ = write!(
        out,
        "  {}[shape=plaintext, label=<\n    <table border='0' cellborder='1' cellspacing='0'>\n",
        name
    );
    if !ids.is_empty() {
        out.extend_from_slice(b"    <tr><td>");
        for (i, &id) in ids.iter().enumerate() {
            if i > 0 {
                out.extend_from_slice(b", ");
            }
            let _ = write!(out, "{}", mt_dbg_id(id));
        }
        out.extend_from_slice(b"</td></tr>\n");
    }
    out.extend_from_slice(b"    <tr><td>");
    for (i, key) in keys.iter().enumerate() {
        if i > 0 {
            out.extend_from_slice(b", ");
        }
        let _ = write!(out, "{}", key.id as i32);
        if key.flags & PAIRED != 0 {
            out.push(if key.flags & END != 0 { b'e' } else { b's' });
        }
    }
    out.extend_from_slice(b"</td></tr>\n    </table>\n>];\n");
    if let Some(p) = parent {
        let _ = writeln!(out, "  {} -> {}", p, name);
    }
}

fn inspect_node_into(out: &mut Vec<u8>, keys: bool, node: NodeRef<'_>, offset: Pos) {
    out.push(b'[');
    if keys && !node.intersect().is_empty() {
        format_intersections_bracket(out, node.intersect());
    }
    if node.level() != 0 {
        inspect_node_into(out, keys, node.child(0), offset);
    }
    for (i, &key) in node.keys().iter().enumerate() {
        let mut pos = key.pos;
        unrelative(offset, &mut pos);
        format_key_entry(out, pos, &key, keys);
        if node.level() != 0 {
            inspect_node_into(out, keys, node.child(i + 1), pos);
        } else {
            out.push(b',');
        }
    }
    out.push(b']');
}

fn inspect_dotfile_node_into(
    out: &mut Vec<u8>,
    node: NodeRef<'_>,
    offset: Pos,
    parent: Option<&str>,
) {
    let name = format_dot_node_name(parent, node.level(), node.parent_index());
    format_dot_node_header(out, &name, parent, node.intersect(), node.keys());
    if node.level() != 0 {
        inspect_dotfile_node_into(out, node.child(0), offset, Some(&name));
        for (i, key) in node.keys().iter().enumerate() {
            let mut pos = key.pos;
            unrelative(offset, &mut pos);
            inspect_dotfile_node_into(out, node.child(i + 1), pos, Some(&name));
        }
    }
}

/// Formats the marktree into a byte buffer as DOT graph source or compact bracket notation.
pub(crate) fn inspect_tree(tree: &Tree, keys: bool, dot: bool) -> Vec<u8> {
    let mut buf = Vec::with_capacity(80);
    if let Some(root) = NodeRef::root(tree) {
        if dot {
            buf.extend_from_slice(b"digraph D {\n\n");
            inspect_dotfile_node_into(&mut buf, root, Pos::default(), None);
            buf.extend_from_slice(b"\n}");
        } else {
            inspect_node_into(&mut buf, keys, root, Pos::default());
        }
    }
    buf
}

/// # Safety
/// Tree and allocation host are live; caller takes ownership of the returned Native string.
pub unsafe fn mt_inspect(tree: *mut Tree, keys: bool, dot: bool) -> ApiString {
    // SAFETY: Caller guarantees `tree` is live and its root subtree is valid; `ga` is initialized
    // with `reovim_ga_concat_len` before concatenating the formatted bytes.
    unsafe {
        let buf = inspect_tree(&*tree, keys, dot);
        let mut ga = GArray {
            len: 0,
            maxlen: 0,
            itemsize: 1,
            growsize: 80,
            data: ptr::null_mut(),
        };
        if !buf.is_empty() {
            garray::reovim_ga_concat_len(&mut ga, buf.as_ptr(), buf.len());
        }
        ApiString {
            data: ga.data,
            size: ga.len as usize,
        }
    }
}
