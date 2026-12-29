//! Lua bindings for `vim.rvim.explorer` — exposes the two-layer explorer
//! primitives and default renderer from `reovim_ui::primitives::explorer`.

use std::collections::{HashMap, HashSet};
use std::ffi::{CStr, c_int};

pub(crate) use super::stack::LuaStack;
use reovim_ui::primitives::explorer::{self as prim, RowRenderSpec};

pub(crate) const LUA_TNUMBER: c_int = 3;
pub(crate) const LUA_TTABLE: c_int = 5;

fn collect_string_set(lua: LuaStack, idx: c_int, key: &CStr) -> HashSet<String> {
    let mut out = HashSet::new();
    lua.get_field(idx, key);
    if lua.ty(-1) == LUA_TTABLE {
        lua.push_nil();
        while lua.next(-2) {
            if lua.bool(-1)
                && let Some(k) = lua.str(-2)
            {
                out.insert(k);
            }
            lua.pop(1);
        }
    }
    lua.pop(1);
    out
}

fn collect_ignored_map(lua: LuaStack, idx: c_int, key: &CStr) -> HashMap<String, bool> {
    let mut out = HashMap::new();
    lua.get_field(idx, key);
    if lua.ty(-1) == LUA_TTABLE {
        lua.push_nil();
        while lua.next(-2) {
            if let Some(k) = lua.str(-2) {
                out.insert(k, lua.bool(-1));
            }
            lua.pop(1);
        }
    }
    lua.pop(1);
    out
}

/// Pushes the identity key of a file: what `table.concat({ stat.type, stat.dev, stat.ino }, ":")`
/// gives for its `uv.fs_lstat()` table.  Device and inode go through Lua numbers and Lua's own
/// number-to-text rule, so a script can compare the key with one it makes itself.
fn push_stat_key(lua: LuaStack, kind: &str, device: u64, inode: u64) {
    lua.push_str(kind);
    lua.push_bytes(b":");
    lua.push_int(device as i64);
    lua.push_bytes(b":");
    lua.push_int(inode as i64);
    lua.concat(5);
}

extern "C-unwind" fn scan_dir_impl(lua: LuaStack) -> c_int {
    let Some(dir) = lua.bytes(1) else {
        lua.create_table(0, 0);
        return 1;
    };
    let has_opts = lua.ty(2) == LUA_TTABLE;
    let hidden = if has_opts {
        lua.table_bool(2, c"hidden", true)
    } else {
        true
    };
    let sort_key = if has_opts {
        lua.table_str(2, c"sort")
            .unwrap_or_else(|| "name".to_owned())
    } else {
        "name".to_owned()
    };
    let reverse = if has_opts {
        lua.table_bool(2, c"reverse", false)
    } else {
        false
    };
    let entries = prim::scan_dir(&dir, hidden, &sort_key, reverse);
    lua.create_table(entries.len() as c_int, 0);
    for (i, e) in entries.iter().enumerate() {
        lua.create_table(0, 7);
        lua.set_bytes_field(c"name", &e.name);
        lua.set_bytes_field(c"path", &e.path);
        push_stat_key(lua, e.kind, e.device, e.inode);
        lua.set_field(-2, c"key");
        lua.set_int_field(c"size", e.size as i64);
        lua.set_int_field(c"mtime", e.mtime_sec);
        lua.set_bool_field(c"directory", e.is_dir);
        lua.set_bool_field(c"symlink", e.is_symlink);
        lua.raw_seti(-2, (i + 1) as c_int);
    }
    1
}

extern "C-unwind" fn render_rows_impl(lua: LuaStack) -> c_int {
    let buf = lua.int(1);
    let row_ns = lua.int(3);
    let tree_ns = if lua.ty(4) == LUA_TNUMBER {
        Some(lua.int(4))
    } else {
        None
    };
    let mut rows = Vec::new();
    if lua.ty(2) == LUA_TTABLE {
        let mut i = 1;
        loop {
            lua.raw_geti(2, i);
            if lua.ty(-1) == LUA_TTABLE {
                let line = lua.table_str(-1, c"line").unwrap_or_default();
                let (prefix, parsed_label) = prim::split_id_prefix(&line);
                let id = lua.table_int(-1, c"id").or_else(|| prefix.map(|(n, _)| n));
                let prefix_len = lua
                    .table_int(-1, c"prefix_len")
                    .map(|n| n.max(0) as usize)
                    .unwrap_or_else(|| prefix.map(|(_, l)| l).unwrap_or(0));
                let label = lua
                    .table_str(-1, c"label")
                    .unwrap_or_else(|| parsed_label.to_owned());
                let indent = lua
                    .table_int(-1, c"indent")
                    .map(|n| n.max(0) as usize)
                    .unwrap_or(0);
                let depth = lua
                    .table_int(-1, c"depth")
                    .map(|n| n.max(0) as usize)
                    .unwrap_or(indent / 2);
                let dimmed = lua.table_bool(-1, c"dimmed", false);
                let path = lua.table_str(-1, c"path");
                rows.push(RowRenderSpec {
                    line,
                    id,
                    label,
                    indent,
                    depth,
                    dimmed,
                    prefix_len,
                    path,
                });
                lua.pop(1);
                i += 1;
            } else {
                lua.pop(1);
                break;
            }
        }
    }
    let (changed, line_count) = prim::render_rows(buf, &rows, row_ns, tree_ns);
    lua.create_table(0, 2);
    lua.set_bool_field(c"changed", changed);
    lua.set_int_field(c"line_count", line_count as i64);
    1
}

extern "C-unwind" fn render_impl(lua: LuaStack) -> c_int {
    let buf = lua.int(1);
    if lua.ty(2) != LUA_TTABLE {
        lua.push_nil();
        return 1;
    }
    let Some(root) = lua.table_str(2, c"root") else {
        lua.push_nil();
        return 1;
    };
    let hidden = lua.table_bool(2, c"hidden", true);
    let show_ignored = lua.table_bool(2, c"show_ignored", true);
    let sort_key = lua
        .table_str(2, c"sort")
        .unwrap_or_else(|| "name".to_owned());
    let reverse = lua.table_bool(2, c"reverse", false);
    let expanded = collect_string_set(lua, 2, c"expanded");
    let ignored = collect_ignored_map(lua, 2, c"ignored");
    let row_ns = lua.table_int(2, c"row_ns").unwrap_or(0);
    let tree_ns = lua.table_int(2, c"tree_ns");
    let reveal = lua.table_str(2, c"reveal");

    let mut next_id = 0i64;
    let mut rows = Vec::new();
    prim::build_default_rows(
        &root,
        0,
        hidden,
        show_ignored,
        &sort_key,
        reverse,
        &expanded,
        &ignored,
        &mut next_id,
        &mut rows,
    );
    let reveal_pos = reveal.as_deref().and_then(|target| {
        rows.iter().enumerate().find_map(|(idx, r)| {
            if r.path.as_deref() == Some(target) {
                Some((idx + 1, r.prefix_len + r.indent))
            } else {
                None
            }
        })
    });
    let (changed, line_count) = prim::render_rows(buf, &rows, row_ns, tree_ns);
    lua.create_table(0, 4);
    lua.set_bool_field(c"changed", changed);
    lua.set_int_field(c"line_count", line_count as i64);
    if let Some((r, c)) = reveal_pos {
        lua.set_int_field(c"reveal_row", r as i64);
        lua.set_int_field(c"reveal_col", c as i64);
    }
    1
}

extern "C-unwind" fn draw_tree_impl(lua: LuaStack) -> c_int {
    let buf = lua.int(1);
    let first = lua.int(2);
    let last = lua.int(3);
    let tree_ns = lua.int(4);
    let row_ns = lua.int(5);
    let root = lua.str(6).unwrap_or_default();
    let mut ignored = HashMap::new();
    if lua.ty(7) == LUA_TTABLE {
        lua.push_nil();
        while lua.next(7) {
            if let Some(k) = lua.str(-2) {
                ignored.insert(k, lua.bool(-1));
            }
            lua.pop(1);
        }
    }
    prim::draw_tree(buf, first, last, tree_ns, row_ns, &root, &ignored);
    0
}

extern "C-unwind" fn name_column_impl(lua: LuaStack) -> c_int {
    match prim::name_column(lua.int(1), lua.int(2), lua.int(3)) {
        Some(col) => lua.push_int(col as i64),
        None => lua.push_nil(),
    }
    1
}

extern "C-unwind" fn clamp_cursor_impl(lua: LuaStack) -> c_int {
    lua.push_bool(prim::clamp_cursor(lua.int(1), lua.int(2), lua.int(3)));
    1
}

extern "C-unwind" fn track_row_impl(lua: LuaStack) -> c_int {
    let buf = lua.int(1);
    let idx = lua.int(2);
    let line = lua.str(3).unwrap_or_default();
    let indent = lua.int(4).max(0) as usize;
    let row_ns = lua.int(5);
    match prim::track_row(buf, idx, &line, indent, row_ns) {
        Some(id) => lua.push_int(id),
        None => lua.push_nil(),
    }
    1
}

extern "C-unwind" fn path_row_impl(lua: LuaStack) -> c_int {
    let buf = lua.int(1);
    let path = lua.str(2).unwrap_or_default();
    match prim::path_row(buf, &path) {
        Some(row) => lua.push_int(row as i64),
        None => lua.push_nil(),
    }
    1
}

/// Registers `vim.rvim.explorer` on the `vim` table at the top of the Lua stack.
pub(crate) fn register_on_vim(lua: LuaStack) {
    lua.register_rvim_safe_subtable(
        c"explorer",
        &super::stack::entries![
            (c"scan_dir", scan_dir_impl),
            (c"render_rows", render_rows_impl),
            (c"render", render_impl),
            (c"draw_tree", draw_tree_impl),
            (c"name_column", name_column_impl),
            (c"clamp_cursor", clamp_cursor_impl),
            (c"track_row", track_row_impl),
            (c"path_row", path_row_impl),
        ],
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explorer_lua_type_tags_match_luajit_abi() {
        assert_eq!(LUA_TNUMBER, 3);
        assert_eq!(LUA_TTABLE, 5);
    }
}
