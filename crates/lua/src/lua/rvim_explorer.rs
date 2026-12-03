//! Lua bindings for `vim.rvim.explorer` — exposes the exact same two-layer
//! explorer primitives and default renderer from `reovim_ui::primitives::explorer`
//! as Steel's `rvim/explorer`.

use std::collections::{HashMap, HashSet};
use std::ffi::{CStr, c_int};

use crate::ffi::luajit::{
    State, lua_createtable, lua_getfield, lua_next, lua_pushboolean, lua_pushcclosure,
    lua_pushinteger, lua_pushlstring, lua_pushnil, lua_rawgeti, lua_rawseti, lua_setfield,
    lua_settop, lua_toboolean, lua_tointeger, lua_tolstring, lua_type,
};
use reovim_ui::primitives::explorer::{self as prim, RowRenderSpec};

pub(crate) const LUA_TBOOLEAN: c_int = 1;
pub(crate) const LUA_TNUMBER: c_int = 3;
pub(crate) const LUA_TSTRING: c_int = 4;
pub(crate) const LUA_TTABLE: c_int = 5;

/// Thin wrapper around a valid LuaJIT `State` pointer for the duration of a
/// C-unwind callback, centralizing FFI calls so binding logic stays safe Rust.
#[derive(Clone, Copy)]
pub(crate) struct LuaStack(*mut State);

impl LuaStack {
    /// # Safety
    /// `state` must be a valid, non-null LuaJIT `lua_State` pointer on the main
    /// thread that remains live for the duration of this wrapper.
    #[inline]
    pub(crate) unsafe fn from_raw(state: *mut State) -> Self {
        Self(state)
    }

    #[inline]
    pub(crate) fn pop(self, n: c_int) {
        // SAFETY: `self.0` is a valid LuaJIT state for this callback.
        unsafe { lua_settop(self.0, -n - 1) };
    }

    #[inline]
    pub(crate) fn ty(self, idx: c_int) -> c_int {
        // SAFETY: `self.0` is a valid LuaJIT state; `lua_type` handles any stack index.
        unsafe { lua_type(self.0, idx) }
    }

    #[inline]
    pub(crate) fn int(self, idx: c_int) -> i64 {
        // SAFETY: `self.0` is a valid LuaJIT state; `lua_tointeger` returns 0 if non-numeric.
        unsafe { lua_tointeger(self.0, idx) as i64 }
    }

    #[inline]
    pub(crate) fn bool(self, idx: c_int) -> bool {
        // SAFETY: `self.0` is a valid LuaJIT state; `lua_toboolean` handles any index.
        unsafe { lua_toboolean(self.0, idx) != 0 }
    }

    pub(crate) fn bytes(self, idx: c_int) -> Option<Vec<u8>> {
        if self.ty(idx) != LUA_TSTRING {
            return None;
        }
        let mut len: usize = 0;
        // SAFETY: `self.0` is valid and `idx` holds a Lua string, so `lua_tolstring`
        // returns a pointer to `len` valid bytes while the value remains on the stack.
        unsafe {
            let ptr = lua_tolstring(self.0, idx, &mut len);
            if ptr.is_null() {
                return None;
            }
            Some(core::slice::from_raw_parts(ptr.cast::<u8>(), len).to_vec())
        }
    }

    pub(crate) fn str(self, idx: c_int) -> Option<String> {
        self.bytes(idx)
            .map(|b| String::from_utf8_lossy(&b).into_owned())
    }

    #[inline]
    pub(crate) fn push_bytes(self, bytes: &[u8]) {
        // SAFETY: `self.0` is a valid LuaJIT state and `bytes` is valid for `bytes.len()` bytes.
        unsafe { lua_pushlstring(self.0, bytes.as_ptr().cast(), bytes.len()) };
    }

    #[inline]
    pub(crate) fn push_str(self, s: &str) {
        self.push_bytes(s.as_bytes());
    }

    #[inline]
    pub(crate) fn push_int(self, n: i64) {
        // SAFETY: `self.0` is a valid LuaJIT state.
        unsafe { lua_pushinteger(self.0, n as isize) };
    }

    #[inline]
    pub(crate) fn push_bool(self, b: bool) {
        // SAFETY: `self.0` is a valid LuaJIT state.
        unsafe { lua_pushboolean(self.0, c_int::from(b)) };
    }

    #[inline]
    pub(crate) fn push_nil(self) {
        // SAFETY: `self.0` is a valid LuaJIT state.
        unsafe { lua_pushnil(self.0) };
    }

    #[inline]
    pub(crate) fn create_table(self, narr: c_int, nrec: c_int) {
        // SAFETY: `self.0` is a valid LuaJIT state.
        unsafe { lua_createtable(self.0, narr, nrec) };
    }

    #[inline]
    pub(crate) fn get_field(self, idx: c_int, key: &CStr) {
        // SAFETY: `self.0` is a valid LuaJIT state and `key` is NUL-terminated.
        unsafe { lua_getfield(self.0, idx, key.as_ptr().cast()) };
    }

    #[inline]
    pub(crate) fn set_field(self, idx: c_int, key: &CStr) {
        // SAFETY: `self.0` is a valid LuaJIT state and `key` is NUL-terminated.
        unsafe { lua_setfield(self.0, idx, key.as_ptr().cast()) };
    }

    #[inline]
    pub(crate) fn raw_geti(self, idx: c_int, n: c_int) {
        // SAFETY: `self.0` is a valid LuaJIT state.
        unsafe { lua_rawgeti(self.0, idx, n) };
    }

    #[inline]
    pub(crate) fn raw_seti(self, idx: c_int, n: c_int) {
        // SAFETY: `self.0` is a valid LuaJIT state.
        unsafe { lua_rawseti(self.0, idx, n) };
    }

    #[inline]
    pub(crate) fn raw_set(self, idx: c_int) {
        // SAFETY: `self.0` is a valid LuaJIT state with table at `idx`, key at -2, val at -1.
        unsafe { crate::ffi::luajit::lua_rawset(self.0, idx) };
    }

    #[inline]
    pub(crate) fn next(self, idx: c_int) -> bool {
        // SAFETY: `self.0` is a valid LuaJIT state with a table at `idx` and key at top.
        unsafe { lua_next(self.0, idx) != 0 }
    }

    pub(crate) fn table_str(self, idx: c_int, key: &CStr) -> Option<String> {
        self.get_field(idx, key);
        let val = self.str(-1);
        self.pop(1);
        val
    }

    pub(crate) fn table_bool(self, idx: c_int, key: &CStr, default: bool) -> bool {
        self.get_field(idx, key);
        let val = if self.ty(-1) == LUA_TBOOLEAN {
            self.bool(-1)
        } else {
            default
        };
        self.pop(1);
        val
    }

    pub(crate) fn table_int(self, idx: c_int, key: &CStr) -> Option<i64> {
        self.get_field(idx, key);
        let val = if self.ty(-1) == LUA_TNUMBER {
            Some(self.int(-1))
        } else {
            None
        };
        self.pop(1);
        val
    }

    pub(crate) fn set_bytes_field(self, key: &CStr, val: &[u8]) {
        self.push_bytes(val);
        self.set_field(-2, key);
    }

    pub(crate) fn set_str_field(self, key: &CStr, val: &str) {
        self.push_str(val);
        self.set_field(-2, key);
    }

    pub(crate) fn set_int_field(self, key: &CStr, val: i64) {
        self.push_int(val);
        self.set_field(-2, key);
    }

    pub(crate) fn set_bool_field(self, key: &CStr, val: bool) {
        self.push_bool(val);
        self.set_field(-2, key);
    }

    fn collect_string_set(self, idx: c_int, key: &CStr) -> HashSet<String> {
        let mut out = HashSet::new();
        self.get_field(idx, key);
        if self.ty(-1) == LUA_TTABLE {
            self.push_nil();
            while self.next(-2) {
                if self.bool(-1)
                    && let Some(k) = self.str(-2)
                {
                    out.insert(k);
                }
                self.pop(1);
            }
        }
        self.pop(1);
        out
    }

    fn collect_ignored_map(self, idx: c_int, key: &CStr) -> HashMap<String, bool> {
        let mut out = HashMap::new();
        self.get_field(idx, key);
        if self.ty(-1) == LUA_TTABLE {
            self.push_nil();
            while self.next(-2) {
                if let Some(k) = self.str(-2) {
                    out.insert(k, self.bool(-1));
                }
                self.pop(1);
            }
        }
        self.pop(1);
        out
    }

    /// Registers a subtable `vim.rvim.<subtable>` with the given C-unwind functions
    /// on the `vim` table at the top of the Lua stack.
    pub(crate) fn register_rvim_subtable(
        self,
        subtable: &CStr,
        fns: &[(&CStr, unsafe extern "C-unwind" fn(*mut State) -> c_int)],
    ) {
        self.get_field(-1, c"rvim");
        if self.ty(-1) != LUA_TTABLE {
            self.pop(1);
            self.create_table(0, 4);
            self.set_field(-2, c"rvim");
            self.get_field(-1, c"rvim");
        }
        self.create_table(0, fns.len() as c_int);
        for &(name, func) in fns {
            // SAFETY: `self.0` is a valid LuaJIT state and `func` is a valid C-unwind callback.
            unsafe { lua_pushcclosure(self.0, func, 0) };
            self.set_field(-2, name);
        }
        self.set_field(-2, subtable);
        self.pop(1);
    }
}

fn scan_dir_impl(lua: LuaStack) -> c_int {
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
        lua.set_str_field(c"key", &e.stat_key);
        lua.set_int_field(c"size", e.size as i64);
        lua.set_int_field(c"mtime", e.mtime_sec);
        lua.set_bool_field(c"directory", e.is_dir);
        lua.set_bool_field(c"symlink", e.is_symlink);
        lua.raw_seti(-2, (i + 1) as c_int);
    }
    1
}

fn render_rows_impl(lua: LuaStack) -> c_int {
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

fn render_impl(lua: LuaStack) -> c_int {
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
    let expanded = lua.collect_string_set(2, c"expanded");
    let ignored = lua.collect_ignored_map(2, c"ignored");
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

fn draw_tree_impl(lua: LuaStack) -> c_int {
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

fn name_column_impl(lua: LuaStack) -> c_int {
    match prim::name_column(lua.int(1), lua.int(2), lua.int(3)) {
        Some(col) => lua.push_int(col as i64),
        None => lua.push_nil(),
    }
    1
}

fn clamp_cursor_impl(lua: LuaStack) -> c_int {
    lua.push_bool(prim::clamp_cursor(lua.int(1), lua.int(2), lua.int(3)));
    1
}

fn track_row_impl(lua: LuaStack) -> c_int {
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

fn path_row_impl(lua: LuaStack) -> c_int {
    let buf = lua.int(1);
    let path = lua.str(2).unwrap_or_default();
    match prim::path_row(buf, &path) {
        Some(row) => lua.push_int(row as i64),
        None => lua.push_nil(),
    }
    1
}

macro_rules! lua_entry {
    ($name:ident, $body:ident) => {
        unsafe extern "C-unwind" fn $name(state: *mut State) -> c_int {
            // SAFETY: LuaJIT invokes C-unwind callbacks with a valid non-null `lua_State`.
            let lua = unsafe { LuaStack::from_raw(state) };
            $body(lua)
        }
    };
}

lua_entry!(l_scan_dir, scan_dir_impl);
lua_entry!(l_render_rows, render_rows_impl);
lua_entry!(l_render, render_impl);
lua_entry!(l_draw_tree, draw_tree_impl);
lua_entry!(l_name_column, name_column_impl);
lua_entry!(l_clamp_cursor, clamp_cursor_impl);
lua_entry!(l_track_row, track_row_impl);
lua_entry!(l_path_row, path_row_impl);

/// Registers `vim.rvim.explorer` on the `vim` table at the top of the Lua stack.
///
/// # Safety
/// `state` must be a valid non-null LuaJIT `lua_State` with the `vim` table at stack top.
pub(crate) unsafe fn register_on_vim(state: *mut State) {
    // SAFETY: Caller guarantees `state` is a valid LuaJIT state with `vim` at top.
    let lua = unsafe { LuaStack::from_raw(state) };
    lua.register_rvim_subtable(
        c"explorer",
        &[
            (c"scan_dir", l_scan_dir),
            (c"render_rows", l_render_rows),
            (c"render", l_render),
            (c"draw_tree", l_draw_tree),
            (c"name_column", l_name_column),
            (c"clamp_cursor", l_clamp_cursor),
            (c"track_row", l_track_row),
            (c"path_row", l_path_row),
        ],
    );
}
