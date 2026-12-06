//! Mark-tree inspection formatting using safe Rust buffers with a single FFI handoff in `mt_inspect`.
use super::*;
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

unsafe fn inspect_node_into(out: &mut Vec<u8>, keys: bool, node: *const Node, offset: Pos) {
    // SAFETY: Caller guarantees `node` is a live marktree node with valid keys, intersection
    // slice, and (when `level != 0`) `count + 1` valid child pointers.
    unsafe {
        let n = &*node;
        let count = n.count as usize;
        out.push(b'[');
        if keys && n.intersect.size != 0 {
            let ids = core::slice::from_raw_parts(n.intersect.items, n.intersect.size);
            format_intersections_bracket(out, ids);
        }
        if n.level != 0 {
            inspect_node_into(out, keys, (*inner(node.cast_mut())).children[0], offset);
        }
        for i in 0..count {
            let key = n.keys[i];
            let mut pos = key.pos;
            unrelative(offset, &mut pos);
            format_key_entry(out, pos, &key, keys);
            if n.level != 0 {
                inspect_node_into(out, keys, (*inner(node.cast_mut())).children[i + 1], pos);
            } else {
                out.push(b',');
            }
        }
        out.push(b']');
    }
}

unsafe fn inspect_dotfile_node_into(
    out: &mut Vec<u8>,
    node: *const Node,
    offset: Pos,
    parent: Option<&str>,
) {
    // SAFETY: Caller guarantees `node` is a live marktree node with valid keys, intersection
    // slice, and (when `level != 0`) `count + 1` valid child pointers.
    unsafe {
        let n = &*node;
        let count = n.count as usize;
        let name = format_dot_node_name(parent, n.level, n.parent_index);
        let ids = if n.intersect.size != 0 {
            core::slice::from_raw_parts(n.intersect.items, n.intersect.size)
        } else {
            &[]
        };
        format_dot_node_header(out, &name, parent, ids, &n.keys[..count]);
        if n.level != 0 {
            let children = &(*inner(node.cast_mut())).children;
            inspect_dotfile_node_into(out, children[0], offset, Some(&name));
            for i in 0..count {
                let mut pos = n.keys[i].pos;
                unrelative(offset, &mut pos);
                inspect_dotfile_node_into(out, children[i + 1], pos, Some(&name));
            }
        }
    }
}

/// # Safety
/// Tree and allocation host are live; caller takes ownership of the returned Native string.
pub unsafe fn mt_inspect(tree: *mut Tree, keys: bool, dot: bool) -> ApiString {
    // SAFETY: Caller guarantees `tree` is live and its root subtree is valid; `ga` is initialized
    // with `reovim_ga_init` before concatenating the formatted bytes.
    unsafe {
        let mut buf = Vec::with_capacity(80);
        if !(*tree).root.is_null() {
            if dot {
                buf.extend_from_slice(b"digraph D {\n\n");
                inspect_dotfile_node_into(&mut buf, (*tree).root, Pos::default(), None);
                buf.extend_from_slice(b"\n}");
            } else {
                inspect_node_into(&mut buf, keys, (*tree).root, Pos::default());
            }
        }
        let mut ga: GArray = mem::zeroed();
        garray::reovim_ga_init(&mut ga, 1, 80);
        if !buf.is_empty() {
            garray::reovim_ga_concat_len(&mut ga, buf.as_ptr(), buf.len());
        }
        ApiString {
            data: ga.data,
            size: ga.len as usize,
        }
    }
}
