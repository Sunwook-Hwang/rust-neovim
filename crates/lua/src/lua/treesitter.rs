//! Tree-sitter node userdata borrows its tree through the original Lua fenv.
use super::*;
pub(crate) use crate::ffi::treesitter::{
    Capture, Edit, Input, ParseOptions, ParseState, PredicateStep,
};
pub use crate::ffi::treesitter::{Logger, Node, Point, QueryMatch, Range};
use crate::ffi::{
    libc_ext::abort,
    luajit::lua_setfenv,
    treesitter::{
        ts_node_child, ts_node_child_count, ts_node_child_with_descendant,
        ts_node_descendant_for_point_range, ts_node_end_byte, ts_node_end_point, ts_node_eq,
        ts_node_field_name_for_child, ts_node_has_changes, ts_node_has_error, ts_node_is_extra,
        ts_node_is_missing, ts_node_is_named, ts_node_named_child, ts_node_named_child_count,
        ts_node_named_descendant_for_point_range, ts_node_next_named_sibling, ts_node_next_sibling,
        ts_node_parent, ts_node_prev_named_sibling, ts_node_prev_sibling, ts_node_start_byte,
        ts_node_start_point, ts_node_string, ts_node_symbol, ts_node_type, ts_parser_delete,
        ts_parser_included_ranges, ts_parser_language, ts_parser_logger, ts_parser_parse,
        ts_parser_parse_string, ts_parser_parse_with_options, ts_parser_reset,
        ts_parser_set_included_ranges, ts_parser_set_logger, ts_query_capture_count,
        ts_query_capture_name_for_id, ts_query_cursor_delete, ts_query_cursor_exec,
        ts_query_cursor_new, ts_query_cursor_next_capture, ts_query_cursor_next_match,
        ts_query_cursor_remove_match, ts_query_cursor_set_match_limit,
        ts_query_cursor_set_max_start_depth, ts_query_cursor_set_point_range, ts_query_delete,
        ts_query_disable_capture, ts_query_disable_pattern, ts_query_pattern_count,
        ts_query_predicates_for_pattern, ts_query_string_value_for_id, ts_tree_copy, ts_tree_edit,
        ts_tree_get_changed_ranges, ts_tree_included_ranges, ts_tree_root_node,
    },
};
use crate::lua::stack::LuaStack;
use core::{
    ffi::CStr,
    sync::atomic::{AtomicI32, AtomicPtr, Ordering},
};
const LUA_NOREF: i32 = -2;

#[repr(usize)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TsMeta {
    Parser = 0,
    Tree = 1,
    Node = 2,
    Query = 3,
    QueryCursor = 4,
    QueryMatch = 5,
}

impl TsMeta {
    pub(super) const fn name(self) -> &'static core::ffi::CStr {
        match self {
            Self::Parser => c"treesitter_parser",
            Self::Tree => c"treesitter_tree",
            Self::Node => c"treesitter_node",
            Self::Query => c"treesitter_query",
            Self::QueryCursor => c"treesitter_querycursor",
            Self::QueryMatch => c"treesitter_querymatch",
        }
    }
}

static TS_META_STATE: AtomicPtr<State> = AtomicPtr::new(ptr::null_mut());
static TS_META_REFS: [AtomicI32; 6] = [
    AtomicI32::new(LUA_NOREF),
    AtomicI32::new(LUA_NOREF),
    AtomicI32::new(LUA_NOREF),
    AtomicI32::new(LUA_NOREF),
    AtomicI32::new(LUA_NOREF),
    AtomicI32::new(LUA_NOREF),
];

pub(super) fn set_meta_ref(lua: LuaStack, index: usize, reference: i32) {
    TS_META_STATE.store(lua.as_ptr(), Ordering::Relaxed);
    if let Some(slot) = TS_META_REFS.get(index) {
        slot.store(reference, Ordering::Relaxed);
    }
}

pub(super) fn clear_meta_refs() {
    TS_META_STATE.store(ptr::null_mut(), Ordering::Relaxed);
    for slot in &TS_META_REFS {
        slot.store(LUA_NOREF, Ordering::Relaxed);
    }
}

#[inline(always)]
pub(super) fn push_meta(lua: LuaStack, meta: TsMeta) {
    if TS_META_STATE.load(Ordering::Relaxed) == lua.as_ptr() {
        let reference = TS_META_REFS[meta as usize].load(Ordering::Relaxed);
        if reference > 0 {
            lua.raw_geti(-10000, reference);
            return;
        }
    }
    lua.get_field(-10000, meta.name());
}

#[inline(always)]
pub(super) fn check_udata(lua: LuaStack, index: i32, meta: TsMeta) -> *mut c_void {
    if TS_META_STATE.load(Ordering::Relaxed) == lua.as_ptr() {
        let reference = TS_META_REFS[meta as usize].load(Ordering::Relaxed);
        // Require full userdata (LUA_TUSERDATA == 7) to reject light userdata.
        if reference > 0 && lua.type_at(index) == 7 {
            let p = lua.to_userdata(index);
            if !p.is_null() && lua.get_metatable(index) {
                lua.raw_geti(-10000, reference);
                let eq = lua.raw_equal(-1, -2);
                lua.pop(2);
                if eq {
                    return p;
                }
            }
        }
    }
    lua.check_udata(index, meta.name())
}

/// Reads a `treesitter_node` userdata at `index` if present and non-null.
fn node_check_opt(lua: LuaStack, index: i32) -> Option<Node> {
    if check_udata(lua, index, TsMeta::Node).is_null() {
        return None;
    }
    lua.read_copy_userdata::<Node>(index)
}

/// Validates and reads a `treesitter_node` userdata at `index` (raising Lua arg error on mismatch).
fn node_check(lua: LuaStack, index: i32) -> Node {
    node_check_opt(lua, index).expect("check_udata raises on invalid treesitter_node")
}
/// Pushes a Tree-sitter node userdata borrowing its parent tree via `index`'s Lua fenv.
fn push_node(lua: LuaStack, node: Node, index: i32) {
    debug_assert!(!(-20..=0).contains(&index));
    if node.id.is_null() {
        lua.push_nil();
        return;
    }
    let _ = lua.push_copy_userdata(node);
    push_meta(lua, TsMeta::Node);
    lua.set_metatable(-2);
    lua.copy_fenv(index, -2);
}
macro_rules! binding {
    ($name:ident,($state:ident),$body:block) => {
        /// # Safety
        /// Lua stack arguments follow the original Tree-sitter node binding contract.
        pub unsafe extern "C-unwind" fn $name($state: *mut State) -> i32 {
            unsafe { $body }
        }
    };
}
binding!(reovim_ts_node_tostring, (s), {
    let lua = LuaStack::from_raw(s);
    let node = node_check(lua, 1);
    let kind = CStr::from_ptr(ts_node_type(node).cast()).to_bytes();
    let mut out = Vec::with_capacity(7 + kind.len());
    out.extend_from_slice(b"<node ");
    out.extend_from_slice(kind);
    out.push(b'>');
    lua.push_bytes(&out);
    1
});
binding!(reovim_ts_node_eq, (s), {
    let lua = LuaStack::from_raw(s);
    let a = node_check(lua, 1);
    let b = node_check(lua, 2);
    lua.push_bool(ts_node_eq(a, b));
    1
});
binding!(reovim_ts_node_equal, (s), {
    let lua = LuaStack::from_raw(s);
    let a = node_check(lua, 1);
    let b = node_check(lua, 2);
    lua.push_bool(ts_node_eq(a, b));
    1
});
pub extern "C-unwind" fn reovim_ts_node_id(lua: LuaStack) -> i32 {
    let n = node_check(lua, 1);
    lua.push_bytes(&(n.id as usize).to_ne_bytes());
    1
}
binding!(reovim_ts_node_range, (s), {
    let lua = LuaStack::from_raw(s);
    let n = node_check(lua, 1);
    let bytes = lua.get_top() >= 2 && lua.to_bool(2);
    let start = ts_node_start_point(n);
    let end = ts_node_end_point(n);
    lua.push_integer(start.row as isize);
    lua.push_integer(start.column as isize);
    if bytes {
        lua.push_integer(ts_node_start_byte(n) as isize);
    }
    lua.push_integer(end.row as isize);
    lua.push_integer(end.column as isize);
    if bytes {
        lua.push_integer(ts_node_end_byte(n) as isize);
        6
    } else {
        4
    }
});
binding!(reovim_ts_node_start, (s), {
    let lua = LuaStack::from_raw(s);
    let n = node_check(lua, 1);
    let p = ts_node_start_point(n);
    let byte = ts_node_start_byte(n);
    lua.push_integer(p.row as isize);
    lua.push_integer(p.column as isize);
    lua.push_integer(byte as isize);
    3
});
binding!(reovim_ts_node_end, (s), {
    let lua = LuaStack::from_raw(s);
    let n = node_check(lua, 1);
    let p = ts_node_end_point(n);
    let byte = ts_node_end_byte(n);
    lua.push_integer(p.row as isize);
    lua.push_integer(p.column as isize);
    lua.push_integer(byte as isize);
    3
});
binding!(reovim_ts_node_field, (s), {
    let lua = LuaStack::from_raw(s);
    let n = node_check(lua, 1);
    let count = ts_node_child_count(n);
    let name_bytes = lua.check_lstring(2);
    let name_cstr = CStr::from_ptr(name_bytes.as_ptr().cast());
    lua.create_table(0, 0);
    let mut output = 0;
    for i in 0..count {
        let field = ts_node_field_name_for_child(n, i);
        if !field.is_null() && name_cstr == CStr::from_ptr(field.cast()) {
            let child = ts_node_child(n, i);
            push_node(lua, child, 1);
            output += 1;
            lua.raw_seti(-2, output);
        }
    }
    1
});
binding!(reovim_ts_node_sexpr, (s), {
    let lua = LuaStack::from_raw(s);
    let n = node_check(lua, 1);
    let text = crate::lua::OwnedCAlloc::from_xmalloc(ts_node_string(n));
    lua.push_cstr(CStr::from_ptr(text.as_ptr().cast()));
    1
});
binding!(reovim_ts_node_child_with_descendant, (s), {
    let lua = LuaStack::from_raw(s);
    let n = node_check(lua, 1);
    let descendant = node_check(lua, 2);
    let child = ts_node_child_with_descendant(n, descendant);
    push_node(lua, child, 1);
    1
});
binding!(reovim_ts_node_named_children, (s), {
    let lua = LuaStack::from_raw(s);
    let n = node_check(lua, 1);
    lua.create_table(0, 0);
    let mut output = 0;
    let count = ts_node_child_count(n);
    for i in 0..count {
        let child = ts_node_child(n, i);
        if ts_node_is_named(child) {
            push_node(lua, child, 1);
            output += 1;
            lua.raw_seti(-2, output);
        }
    }
    1
});
binding!(reovim_ts_node_root, (s), {
    let lua = LuaStack::from_raw(s);
    let n = node_check(lua, 1);
    let root = ts_tree_root_node(n.tree);
    push_node(lua, root, 1);
    1
});
pub extern "C-unwind" fn reovim_ts_node_tree(lua: LuaStack) -> i32 {
    node_check(lua, 1);
    lua.get_fenv(1);
    lua.raw_geti(2, 1);
    1
}
binding!(reovim_ts_node_byte_length, (s), {
    let lua = LuaStack::from_raw(s);
    let n = node_check(lua, 1);
    let start = ts_node_start_byte(n);
    let end = ts_node_end_byte(n);
    lua.push_integer(end.wrapping_sub(start) as isize);
    1
});
binding!(reovim_ts_node_next_child, (s), {
    let lua = LuaStack::from_raw(s);
    let index = lua.to_userdata(-10003).cast::<u32>();
    let n = node_check(lua, -10004);
    if *index >= ts_node_child_count(n) {
        return 0;
    }
    let child = ts_node_child(n, *index);
    push_node(lua, child, -10004);
    let field = ts_node_field_name_for_child(n, *index);
    if field.is_null() {
        lua.push_nil();
    } else {
        lua.push_cstr(CStr::from_ptr(field.cast()));
    }
    *index = (*index).wrapping_add(1);
    2
});
pub extern "C-unwind" fn reovim_ts_node_iter_children(lua: LuaStack) -> i32 {
    node_check(lua, 1);
    lua.push_copy_userdata(0u32);
    lua.push_value(1);
    lua.push_raw_cclosure(reovim_ts_node_next_child, 2);
    1
}
binding!(reovim_ts_has_ancestor, (s), {
    let lua = LuaStack::from_raw(s);
    let descendant = node_check(lua, 1);
    if lua.type_at(2) != TABLE {
        lua.push_bool(false);
        return 1;
    }
    let length = lua.obj_len(2) as i32;
    let mut n = ts_tree_root_node(descendant.tree);
    while n.id != descendant.id && !n.id.is_null() {
        let name = ts_node_type(n);
        let bytes = CStr::from_ptr(name.cast()).to_bytes();
        for i in 3..=length {
            lua.raw_geti(2, i);
            if lua.type_at(-1) == STRING && bytes == lua.bytes_at(-1) {
                lua.push_bool(true);
                return 1;
            }
            lua.pop(1);
        }
        n = ts_node_child_with_descendant(n, descendant);
    }
    lua.push_bool(false);
    1
});

binding!(reovim_ts_node_child_count, (s), {
    let lua = LuaStack::from_raw(s);
    let n = node_check(lua, 1);
    lua.push_integer(ts_node_child_count(n) as isize);
    1
});

binding!(reovim_ts_node_named_child_count, (s), {
    let lua = LuaStack::from_raw(s);
    let n = node_check(lua, 1);
    lua.push_integer(ts_node_named_child_count(n) as isize);
    1
});

binding!(reovim_ts_node_symbol, (s), {
    let lua = LuaStack::from_raw(s);
    let n = node_check(lua, 1);
    lua.push_integer(ts_node_symbol(n) as isize);
    1
});

binding!(reovim_ts_node_type, (s), {
    let lua = LuaStack::from_raw(s);
    let n = node_check(lua, 1);
    lua.push_cstr(CStr::from_ptr(ts_node_type(n).cast()));
    1
});

binding!(reovim_ts_node_named, (s), {
    let lua = LuaStack::from_raw(s);
    let n = node_check(lua, 1);
    lua.push_bool(ts_node_is_named(n));
    1
});

binding!(reovim_ts_node_missing, (s), {
    let lua = LuaStack::from_raw(s);
    let n = node_check(lua, 1);
    lua.push_bool(ts_node_is_missing(n));
    1
});

binding!(reovim_ts_node_extra, (s), {
    let lua = LuaStack::from_raw(s);
    let n = node_check(lua, 1);
    lua.push_bool(ts_node_is_extra(n));
    1
});

binding!(reovim_ts_node_has_changes, (s), {
    let lua = LuaStack::from_raw(s);
    let n = node_check(lua, 1);
    lua.push_bool(ts_node_has_changes(n));
    1
});

binding!(reovim_ts_node_has_error, (s), {
    let lua = LuaStack::from_raw(s);
    let n = node_check(lua, 1);
    lua.push_bool(ts_node_has_error(n));
    1
});

binding!(reovim_ts_node_child, (s), {
    let lua = LuaStack::from_raw(s);
    let n = node_check(lua, 1);
    let i = lua.to_integer(2) as u32;
    let child = ts_node_child(n, i);
    push_node(lua, child, 1);
    1
});

binding!(reovim_ts_node_named_child, (s), {
    let lua = LuaStack::from_raw(s);
    let n = node_check(lua, 1);
    let i = lua.to_integer(2) as u32;
    let child = ts_node_named_child(n, i);
    push_node(lua, child, 1);
    1
});

binding!(reovim_ts_node_parent, (s), {
    let lua = LuaStack::from_raw(s);
    let n = node_check(lua, 1);
    let child = ts_node_parent(n);
    push_node(lua, child, 1);
    1
});

binding!(reovim_ts_node_next_sibling, (s), {
    let lua = LuaStack::from_raw(s);
    let n = node_check(lua, 1);
    let child = ts_node_next_sibling(n);
    push_node(lua, child, 1);
    1
});

binding!(reovim_ts_node_prev_sibling, (s), {
    let lua = LuaStack::from_raw(s);
    let n = node_check(lua, 1);
    let child = ts_node_prev_sibling(n);
    push_node(lua, child, 1);
    1
});

binding!(reovim_ts_node_next_named_sibling, (s), {
    let lua = LuaStack::from_raw(s);
    let n = node_check(lua, 1);
    let child = ts_node_next_named_sibling(n);
    push_node(lua, child, 1);
    1
});

binding!(reovim_ts_node_prev_named_sibling, (s), {
    let lua = LuaStack::from_raw(s);
    let n = node_check(lua, 1);
    let child = ts_node_prev_named_sibling(n);
    push_node(lua, child, 1);
    1
});

binding!(reovim_ts_node_descendant_for_range, (s), {
    let lua = LuaStack::from_raw(s);
    let n = node_check(lua, 1);
    let start = Point {
        row: lua.to_integer(2) as u32,
        column: lua.to_integer(3) as u32,
    };
    let end = Point {
        row: lua.to_integer(4) as u32,
        column: lua.to_integer(5) as u32,
    };
    let child = ts_node_descendant_for_point_range(n, start, end);
    push_node(lua, child, 1);
    1
});

binding!(reovim_ts_node_named_descendant_for_range, (s), {
    let lua = LuaStack::from_raw(s);
    let n = node_check(lua, 1);
    let start = Point {
        row: lua.to_integer(2) as u32,
        column: lua.to_integer(3) as u32,
    };
    let end = Point {
        row: lua.to_integer(4) as u32,
        column: lua.to_integer(5) as u32,
    };
    let child = ts_node_named_descendant_for_point_range(n, start, end);
    push_node(lua, child, 1);
    1
});

/// Allocates a Lua userdata storing a single Tree-sitter handle pointer and attaches `meta`.
pub(super) fn push_ts_ptr(lua: LuaStack, pointer: *const c_void, meta: TsMeta) {
    let _ = lua.push_copy_userdata(pointer);
    push_meta(lua, meta);
    lua.set_metatable(-2);
}

/// Pushes a Tree-sitter tree handle onto `lua` (or `nil` if `tree` is null).
pub(super) fn reovim_ts_push_tree(lua: LuaStack, tree: *const c_void) {
    if tree.is_null() {
        lua.push_nil();
        return;
    }
    push_ts_ptr(lua, tree, TsMeta::Tree);
}
fn check_udata_ptr(lua: LuaStack, index: i32, meta: TsMeta) -> *mut c_void {
    let _ = check_udata(lua, index, meta);
    lua.read_copy_userdata::<*mut c_void>(index)
        .unwrap_or(ptr::null_mut())
}
fn tree(lua: LuaStack) -> *const c_void {
    check_udata_ptr(lua, 1, TsMeta::Tree).cast_const()
}
binding!(reovim_ts_tree_copy, (s), {
    let lua = LuaStack::from_raw(s);
    let t = tree(lua);
    let copy = ts_tree_copy(t);
    reovim_ts_push_tree(lua, copy);
    1
});
/// Validated handle to a static immutable `TSLanguage*` (registered or freshly dlopen'd).
#[derive(Clone, Copy)]
pub(super) struct TsLanguageRef(*const c_void);

// SAFETY: `TSLanguage*` is a static immutable descriptor table safe to share across threads.
unsafe impl Send for TsLanguageRef {}

impl TsLanguageRef {
    /// # Safety
    /// `ptr` must be a valid non-null `TSLanguage*` with static lifetime.
    pub(super) const unsafe fn from_raw(ptr: *const c_void) -> Self {
        Self(ptr)
    }

    pub(super) const fn as_ptr(self) -> *const c_void {
        self.0
    }

    pub(super) fn abi_version(self) -> u32 {
        // SAFETY: `self.0` is a validated non-null `TSLanguage*`.
        unsafe { crate::ffi::treesitter::ts_language_abi_version(self.0) }
    }
}

/// RAII owner of an exclusively owned `TSTree*`, movable across threads (async parse + reaper).
pub(super) struct OwnedTsTree(*mut c_void);

// SAFETY: Exclusively owned `TSTree*` may move across threads.
unsafe impl Send for OwnedTsTree {}

impl OwnedTsTree {
    pub(super) const fn empty() -> Self {
        Self(ptr::null_mut())
    }

    /// # Safety
    /// `ptr` must be null or an exclusively owned `TSTree*` allocated by tree-sitter.
    pub(super) const unsafe fn from_raw(ptr: *mut c_void) -> Self {
        Self(ptr)
    }

    pub(super) fn is_null(&self) -> bool {
        self.0.is_null()
    }

    pub(super) fn as_ptr(&self) -> *const c_void {
        self.0.cast_const()
    }

    pub(super) fn into_raw(mut self) -> *mut c_void {
        core::mem::replace(&mut self.0, ptr::null_mut())
    }

    pub(super) fn descendant_count(&self) -> u32 {
        if self.0.is_null() {
            return 0;
        }
        // SAFETY: `self.0` is a live owned `TSTree*`.
        unsafe { crate::ffi::treesitter::ts_node_descendant_count(ts_tree_root_node(self.0)) }
    }
}

impl Drop for OwnedTsTree {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` is an exclusively owned `TSTree*`.
            unsafe { crate::ffi::treesitter::ts_tree_delete(self.0) };
            self.0 = ptr::null_mut();
        }
    }
}

/// RAII owner of an exclusively owned `TSParser*` with automatic cleanup on early return/error.
pub(super) struct OwnedTsParser(*mut c_void);

impl OwnedTsParser {
    /// Allocates a new `TSParser*` and binds `lang`, freeing the parser if binding fails.
    pub(super) fn new_with_language(lang: TsLanguageRef) -> Option<Self> {
        // SAFETY: `ts_parser_new` allocates a fresh parser and `lang` is a validated `TSLanguage*`.
        unsafe {
            let parser = Self(crate::ffi::treesitter::ts_parser_new());
            if parser.0.is_null()
                || !crate::ffi::treesitter::ts_parser_set_language(parser.0, lang.as_ptr())
            {
                return None;
            }
            Some(parser)
        }
    }

    pub(super) fn as_ptr(&self) -> *mut c_void {
        self.0
    }

    pub(super) fn into_raw(mut self) -> *mut c_void {
        core::mem::replace(&mut self.0, ptr::null_mut())
    }
}

impl Drop for OwnedTsParser {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` was allocated by `ts_parser_new` and is uniquely owned here.
            unsafe { ts_parser_delete(self.0) };
            self.0 = ptr::null_mut();
        }
    }
}

binding!(reovim_ts_tree_gc, (s), {
    let t = tree(LuaStack::from_raw(s));
    retired::reaper_delete_tree(OwnedTsTree::from_raw(t.cast_mut()));
    0
});
pub extern "C-unwind" fn reovim_ts_tree_tostring(lua: LuaStack) -> i32 {
    lua.push_cstr(c"<tree>");
    1
}
binding!(reovim_ts_tree_root, (s), {
    let lua = LuaStack::from_raw(s);
    let t = tree(lua);
    let root = ts_tree_root_node(t);
    lua.push_copy_userdata(root);
    push_meta(lua, TsMeta::Node);
    lua.set_metatable(-2);
    lua.create_table(1, 0);
    lua.push_value(1);
    lua.raw_seti(-2, 1);
    lua_setfenv(s, -2);
    1
});
binding!(reovim_ts_tree_edit, (s), {
    let lua = LuaStack::from_raw(s);
    if lua.get_top() < 10 {
        // nvim gives this one without the place of the caller.
        lua.push_cstr(c"not enough args to tree:edit()");
        return lua.rethrow_error();
    }
    let t = tree(lua);
    let start_byte = lua.check_integer(2) as u32;
    let old_end_byte = lua.check_integer(3) as u32;
    let new_end_byte = lua.check_integer(4) as u32;
    let start = Point {
        row: lua.check_integer(5) as u32,
        column: lua.check_integer(6) as u32,
    };
    let old_end = Point {
        row: lua.check_integer(7) as u32,
        column: lua.check_integer(8) as u32,
    };
    let new_end = Point {
        row: lua.check_integer(9) as u32,
        column: lua.check_integer(10) as u32,
    };
    let edit = Edit {
        start_byte,
        old_end_byte,
        new_end_byte,
        start,
        old_end,
        new_end,
    };
    let new_tree = ts_tree_copy(t);
    ts_tree_edit(new_tree, &edit);
    reovim_ts_push_tree(lua, new_tree);
    1
});
/// Pushes a Lua array of range tables (`{sr, sc, [sb,] er, ec [, eb]}`) onto `lua`.
pub(super) fn push_ranges(lua: LuaStack, ranges: &[Range], bytes: bool) {
    lua.create_table(ranges.len() as i32, 0);
    for (i, range) in ranges.iter().enumerate() {
        lua.create_table(if bytes { 6 } else { 4 }, 0);
        let mut j = 1;
        for value in [range.start.row, range.start.column] {
            lua.push_number(f64::from(value));
            lua.raw_seti(-2, j);
            j += 1;
        }
        if bytes {
            lua.push_number(f64::from(range.start_byte));
            lua.raw_seti(-2, j);
            j += 1;
        }
        for value in [range.end.row, range.end.column] {
            lua.push_number(f64::from(value));
            lua.raw_seti(-2, j);
            j += 1;
        }
        if bytes {
            lua.push_number(f64::from(range.end_byte));
            lua.raw_seti(-2, j);
        }
        lua.raw_seti(-2, (i + 1) as i32);
    }
}

fn check_ts_ptr(lua: LuaStack, index: i32, meta: TsMeta, error: &CStr) -> *mut c_void {
    let pointer = check_udata_ptr(lua, index, meta);
    if pointer.is_null() {
        lua.arg_error(index, error);
    }
    pointer
}

pub(super) fn reovim_ts_parser_check(lua: LuaStack, index: i32) -> *mut c_void {
    check_ts_ptr(lua, index, TsMeta::Parser, c"Parser has been deleted")
}

binding!(reovim_ts_tree_get_ranges, (s), {
    let lua = LuaStack::from_raw(s);
    let t = tree(lua);
    let bytes = lua.get_top() >= 2 && lua.to_bool(2);
    let mut length = 0;
    let ranges = crate::lua::OwnedCAlloc::from_xmalloc(ts_tree_included_ranges(t, &mut length));
    let slice = if ranges.is_null() || length == 0 {
        &[]
    } else {
        core::slice::from_raw_parts(ranges.as_ptr(), length as usize)
    };
    push_ranges(lua, slice, bytes);
    1
});
pub extern "C-unwind" fn reovim_ts_parser_tostring(lua: LuaStack) -> i32 {
    lua.push_cstr(c"<parser>");
    1
}
binding!(reovim_ts_parser_reset, (s), {
    let p = reovim_ts_parser_check(LuaStack::from_raw(s), 1);
    ts_parser_reset(p);
    0
});
binding!(reovim_ts_parser_get_ranges, (s), {
    let lua = LuaStack::from_raw(s);
    let p = reovim_ts_parser_check(lua, 1);
    let bytes = lua.get_top() >= 2 && lua.to_bool(2);
    let mut length = 0;
    let ranges = ts_parser_included_ranges(p, &mut length);
    let slice = if ranges.is_null() || length == 0 {
        &[]
    } else {
        core::slice::from_raw_parts(ranges, length as usize)
    };
    push_ranges(lua, slice, bytes);
    1
});
/// Pure Safe Rust validator converting a Lua `f64` range coordinate to `u32`.
pub fn ts_range_u32(value: f64) -> Option<u32> {
    let converted = value as u32;
    if value < 0.0 || value > u32::MAX as f64 || f64::from(converted) != value {
        None
    } else {
        Some(converted)
    }
}

fn check_uint32(lua: LuaStack, index: i32) -> u32 {
    let value = lua.check_number(index);
    match ts_range_u32(value) {
        Some(converted) => converted,
        None => lua.raise_error("Range value out of bounds"),
    }
}

fn range_error(lua: LuaStack) -> ! {
    lua.raise_error("Ranges can only be made from 6 element long tables or nodes.")
}

fn range_from_lua(lua: LuaStack) -> Range {
    if lua.type_at(-1) == TABLE {
        if lua.obj_len(-1) != 6 {
            range_error(lua);
        }
        let mut values = [0; 6];
        for (i, value) in values.iter_mut().enumerate() {
            lua.raw_geti(-1, i as i32 + 1);
            *value = check_uint32(lua, -1);
            lua.pop(1);
        }
        Range {
            start: Point {
                row: values[0],
                column: values[1],
            },
            start_byte: values[2],
            end: Point {
                row: values[3],
                column: values[4],
            },
            end_byte: values[5],
        }
    } else if let Some(node) = node_check_opt(lua, -1) {
        // SAFETY: `node` is a valid Tree-sitter `TSNode` extracted from live userdata.
        unsafe {
            Range {
                start: ts_node_start_point(node),
                end: ts_node_end_point(node),
                start_byte: ts_node_start_byte(node),
                end_byte: ts_node_end_byte(node),
            }
        }
    } else {
        range_error(lua);
    }
}

binding!(reovim_ts_parser_set_ranges, (s), {
    let lua = LuaStack::from_raw(s);
    if lua.get_top() < 2 {
        lua.raise_error("not enough args to parser:set_included_ranges()");
    }
    let p = reovim_ts_parser_check(lua, 1);
    if lua.type_at(2) != TABLE {
        lua.arg_error(2, c"table expected.");
    }
    let length = lua.obj_len(2);
    let mut ranges = Vec::with_capacity(length);
    for i in 0..length {
        lua.raw_geti(2, i as i32 + 1);
        ranges.push(range_from_lua(lua));
        lua.pop(1);
    }
    ts_parser_set_included_ranges(p, ranges.as_ptr(), ranges.len() as u32);
    0
});

#[repr(C)]
struct LoggerOptions {
    reference: i32,
    state: *mut State,
    lex: bool,
    parse: bool,
}
/// # Safety
/// Logger payload uses the Native options layout if a callback is installed.
pub unsafe extern "C-unwind" fn reovim_ts_logger_gc(logger: Logger) {
    if logger.callback.is_none() {
        return;
    }
    // SAFETY: `logger.payload` is an owned `Box<LoggerOptions>` created by `reovim_ts_parser_set_logger`,
    // and `options.state` is the live Lua state that owns `options.reference`.
    let (lua, reference) = unsafe {
        let options = Box::from_raw(logger.payload.cast::<LoggerOptions>());
        (LuaStack::from_raw(options.state), options.reference)
    };
    lua.unref_registry(-10000, reference);
}
/// # Safety
/// Parser logger owns a valid Native options payload and active Lua state.
pub unsafe extern "C-unwind" fn reovim_ts_logger_callback(
    payload: *mut c_void,
    kind: i32,
    text: *const u8,
) {
    // SAFETY: `payload` is a live `LoggerOptions` owned by the parser and `text` is a NUL-terminated C string.
    let (lua, reference, msg_bytes) = unsafe {
        let options = &*payload.cast::<LoggerOptions>();
        if (!options.lex && kind == 1) || (!options.parse && kind == 0) {
            return;
        }
        let msg = if text.is_null() {
            &[][..]
        } else {
            CStr::from_ptr(text.cast()).to_bytes()
        };
        (LuaStack::from_raw(options.state), options.reference, msg)
    };
    lua.raw_geti(-10000, reference);
    lua.push_cstr(if kind == 0 { c"parse" } else { c"lex" });
    lua.push_bytes(msg_bytes);
    if lua.pcall(2, 0, 0) != 0 {
        lua.raise_error("treesitter logger callback failed");
    }
}
binding!(reovim_ts_parser_gc, (s), {
    let parser = check_udata(LuaStack::from_raw(s), 1, TsMeta::Parser).cast::<*mut c_void>();
    if !(*parser).is_null() {
        reovim_ts_logger_gc(ts_parser_logger(*parser));
        ts_parser_delete(*parser);
        *parser = ptr::null_mut();
    }
    0
});
binding!(reovim_ts_parser_set_logger, (s), {
    let lua = LuaStack::from_raw(s);
    let p = reovim_ts_parser_check(lua, 1);
    if lua.type_at(2) != BOOLEAN {
        lua.arg_error(2, c"boolean expected");
    }
    if lua.type_at(3) != BOOLEAN {
        lua.arg_error(3, c"boolean expected");
    }
    if lua.type_at(4) != 6 {
        lua.arg_error(4, c"function expected");
    }
    lua.push_value(4);
    let reference = lua.ref_registry(-10000);
    let options = Box::into_raw(Box::new(LoggerOptions {
        reference,
        state: s,
        lex: lua.to_bool(2),
        parse: lua.to_bool(3),
    }));
    ts_parser_set_logger(
        p,
        Logger {
            payload: options.cast(),
            callback: Some(reovim_ts_logger_callback),
        },
    );
    0
});
binding!(reovim_ts_parser_get_logger, (s), {
    let lua = LuaStack::from_raw(s);
    let p = reovim_ts_parser_check(lua, 1);
    let logger = ts_parser_logger(p);
    if logger.callback.is_some() {
        let options = &*logger.payload.cast::<LoggerOptions>();
        lua.raw_geti(-10000, options.reference);
    } else {
        lua.push_nil();
    }
    1
});
pub(super) fn reovim_ts_query_check(lua: LuaStack, index: i32) -> *mut c_void {
    check_ts_ptr(lua, index, TsMeta::Query, c"TSQuery expected")
}

pub(super) fn reovim_ts_querycursor_check(lua: LuaStack, index: i32) -> *mut c_void {
    check_ts_ptr(lua, index, TsMeta::QueryCursor, c"TSQueryCursor expected")
}

binding!(reovim_ts_query_gc, (s), {
    let q = reovim_ts_query_check(LuaStack::from_raw(s), 1);
    highlight::purge_ts_hl_cache_query(q as usize);
    ts_query_delete(q);
    0
});
pub extern "C-unwind" fn reovim_ts_query_tostring(lua: LuaStack) -> i32 {
    lua.push_cstr(c"<query>");
    1
}
binding!(reovim_ts_query_disable_capture, (s), {
    let lua = LuaStack::from_raw(s);
    let q = reovim_ts_query_check(lua, 1);
    let name = lua.check_lstring(2);
    ts_query_disable_capture(q, name.as_ptr(), name.len() as u32);
    highlight::purge_ts_hl_cache_query(q as usize);
    0
});
binding!(reovim_ts_query_disable_pattern, (s), {
    let lua = LuaStack::from_raw(s);
    let q = reovim_ts_query_check(lua, 1);
    let index = lua.check_integer(2) as u32;
    ts_query_disable_pattern(q, index.wrapping_sub(1));
    highlight::purge_ts_hl_cache_query(q as usize);
    0
});
binding!(reovim_ts_querycursor_gc, (s), {
    let c = reovim_ts_querycursor_check(LuaStack::from_raw(s), 1);
    ts_query_cursor_delete(c);
    0
});
binding!(reovim_ts_querycursor_remove_match, (s), {
    let lua = LuaStack::from_raw(s);
    let c = reovim_ts_querycursor_check(lua, 1);
    let id = lua.check_integer(2) as u32;
    ts_query_cursor_remove_match(c, id);
    0
});
pub extern "C-unwind" fn reovim_ts_querymatch_info(lua: LuaStack) -> i32 {
    let _ = check_udata(lua, 1, TsMeta::QueryMatch);
    let Some(m) = lua.read_copy_userdata::<QueryMatch>(1) else {
        return lua.arg_error(1, c"expected treesitter_querymatch");
    };
    lua.push_integer(m.id as isize);
    lua.push_integer(m.pattern as isize + 1);
    2
}
binding!(reovim_ts_querymatch_captures, (s), {
    let lua = LuaStack::from_raw(s);
    let m = &*check_udata(lua, 1, TsMeta::QueryMatch).cast::<QueryMatch>();
    let captures = if m.count == 0 || m.captures.is_null() {
        &[]
    } else {
        core::slice::from_raw_parts(m.captures, m.count as usize)
    };
    // Use a bounded array hint for the final capture ID, leaving sparse IDs in the hash.
    let array = captures
        .last()
        .map_or(0, |c| if c.index < 3 { (c.index + 1) as i32 } else { 0 });
    lua.create_table(array, 0);
    let mut lengths = [0i32; 16];
    let mut i = 0;
    while i < captures.len() {
        let capture = captures[i];
        let index = (capture.index as i32).wrapping_add(1);
        lua.raw_geti(-1, index);
        let mut next = if lua.type_at(-1) == NIL {
            lua.pop(1);
            lua.create_table(3, 0);
            1
        } else if (capture.index as usize) < lengths.len() {
            lengths[capture.index as usize].wrapping_add(1)
        } else {
            (lua.obj_len(-1) as i32).wrapping_add(1)
        };
        // Keep only this group's table on the stack while consecutive captures append.
        // Each node still owns a userdata and the original tree environment.
        loop {
            let capture = captures[i];
            push_node(lua, capture.node, 1);
            lua.raw_seti(-2, next);
            next = next.wrapping_add(1);
            i += 1;
            if i == captures.len() || captures[i].index != capture.index {
                break;
            }
        }
        if (capture.index as usize) < lengths.len() {
            lengths[capture.index as usize] = next.wrapping_sub(1);
        }
        lua.raw_seti(-2, index);
    }
    1
});
/// Pushes a Tree-sitter `QueryMatch` userdata borrowing its parent tree via `index`'s Lua fenv.
fn push_querymatch(lua: LuaStack, matched: QueryMatch, index: i32) {
    let _ = lua.push_copy_userdata(matched);
    push_meta(lua, TsMeta::QueryMatch);
    lua.set_metatable(-2);
    lua.copy_fenv(index, -2);
}

pub(super) const fn empty_query_match() -> QueryMatch {
    QueryMatch {
        id: 0,
        pattern: 0,
        count: 0,
        captures: ptr::null(),
    }
}

binding!(reovim_ts_querycursor_next_capture, (s), {
    let lua = LuaStack::from_raw(s);
    let c = reovim_ts_querycursor_check(lua, 1);
    let mut matched = empty_query_match();
    let mut index = 0;
    if !ts_query_cursor_next_capture(c, &mut matched, &mut index) {
        return 0;
    }
    let captures = if matched.count == 0 || matched.captures.is_null() {
        &[]
    } else {
        core::slice::from_raw_parts(matched.captures, matched.count as usize)
    };
    let Some(&capture) = captures.get(index as usize) else {
        return 0;
    };
    lua.push_integer(capture.index.wrapping_add(1) as isize);
    push_node(lua, capture.node, 1);
    push_querymatch(lua, matched, 1);
    3
});
binding!(reovim_ts_querycursor_next_match, (s), {
    let lua = LuaStack::from_raw(s);
    let c = reovim_ts_querycursor_check(lua, 1);
    let mut matched = empty_query_match();
    if !ts_query_cursor_next_match(c, &mut matched) {
        return 0;
    }
    push_querymatch(lua, matched, 1);
    1
});
binding!(reovim_ts_query_inspect, (s), {
    let lua = LuaStack::from_raw(s);
    let q = reovim_ts_query_check(lua, 1);
    lua.create_table(0, 2);
    let patterns = ts_query_pattern_count(q);
    lua.create_table(patterns as i32, 1);
    for i in 0..patterns {
        let mut length = 0;
        let raw_steps = ts_query_predicates_for_pattern(q, i, &mut length);
        if raw_steps.is_null() || length == 0 {
            continue;
        }
        let steps = core::slice::from_raw_parts(raw_steps, length as usize);
        lua.create_table(length as i32 / 4, 1);
        lua.create_table(3, 0);
        let mut nextpred = 1;
        let mut nextitem = 1;
        for step in steps {
            match step.kind {
                0 => {
                    lua.raw_seti(-2, nextpred);
                    nextpred += 1;
                    lua.create_table(3, 0);
                    nextitem = 1;
                    continue;
                }
                2 => {
                    let mut length = 0;
                    let text = ts_query_string_value_for_id(q, step.value, &mut length);
                    let bytes = if text.is_null() || length == 0 {
                        &[]
                    } else {
                        core::slice::from_raw_parts(text, length as usize)
                    };
                    lua.push_bytes(bytes);
                }
                1 => {
                    lua.push_integer(step.value.wrapping_add(1) as isize);
                }
                _ => abort(),
            }
            lua.raw_seti(-2, nextitem);
            nextitem += 1;
        }
        lua.pop(1);
        lua.raw_seti(-2, i as i32 + 1);
    }
    lua.set_field(-2, c"patterns");
    let captures = ts_query_capture_count(q);
    lua.create_table(captures as i32, 0);
    for i in 0..captures {
        let mut length = 0;
        let name = ts_query_capture_name_for_id(q, i, &mut length);
        let bytes = if name.is_null() || length == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(name, length as usize)
        };
        lua.push_bytes(bytes);
        lua.raw_seti(-2, i as i32 + 1);
    }
    lua.set_field(-2, c"captures");
    1
});

/// Pack consecutive lines starting at `(row, col)` into `output[..capacity]`,
/// translating embedded `\n` (Vim's internal NUL representation) to `\0` via `memchr`.
///
/// # Safety
/// `output` is writable for `capacity` bytes; `get_line(lnum)` returns a pointer readable
/// for the returned length.
#[allow(unused_imports)]
pub(crate) use crate::ffi::treesitter::{
    pack_lines_into_chunk, parser_progress, reovim_ts_input_chunk, reovim_ts_parser_progress,
};
/// # Safety
/// Lua parser/tree userdata and buffer callback use the audited Native layouts.
pub unsafe extern "C-unwind" fn reovim_ts_parser_parse(state: *mut State) -> i32 {
    // SAFETY: Caller supplies a live `lua_State*` with Tree-sitter parser/tree/buffer arguments.
    unsafe {
        let lua = LuaStack::from_raw(state);
        let p = reovim_ts_parser_check(lua, 1);
        let old_tree = if lua.type_at(2) == NIL {
            ptr::null()
        } else {
            let data = check_udata(lua, 2, TsMeta::Tree).cast::<*const c_void>();
            if data.is_null() { ptr::null() } else { *data }
        };
        let new_tree = match lua.type_at(3) {
            STRING => {
                let text = lua.bytes_at(3);
                ts_parser_parse_string(p, old_tree, text.as_ptr(), text.len() as u32)
            }
            NUMBER => {
                let number = lua.to_integer(3) as i32;
                let buffer = crate::api::helpers::find_buffer(number);
                if buffer.is_null() {
                    let message =
                        std::ffi::CString::new(format!("invalid buffer handle: {number}"))
                            .expect("decimal number cannot contain NUL");
                    return lua.arg_error(3, &message);
                }
                let input = Input {
                    payload: buffer,
                    read: retired::input_cb,
                    encoding: 0,
                    decode: None,
                };
                let t0 = crate::key_trace::enter_stage();
                let tree = if lua.type_at(5) != NIL {
                    let timeout = lua.to_integer(5) as u64;
                    let mut payload = [crate::os_time::reovim_os_hrtime(), timeout];
                    let options = ParseOptions {
                        payload: payload.as_mut_ptr().cast(),
                        progress: parser_progress,
                    };
                    ts_parser_parse_with_options(p, old_tree, input, options)
                } else {
                    ts_parser_parse(p, old_tree, input)
                };
                crate::key_trace::record_ts_parse(t0);
                tree
            }
            _ => return lua.arg_error(3, c"expected either string or buffer handle"),
        };
        let bytes = lua.get_top() >= 4 && lua.to_bool(4);
        if new_tree.is_null() {
            if ts_parser_language(p).is_null() {
                lua.raise_error("Language was unset, or has an incompatible ABI.");
            }
            return 0;
        }
        let owned_tree = OwnedTsTree::from_raw(new_tree);
        let fresh_gc_kib = if old_tree.is_null() {
            large_tree_gc_step_kib(owned_tree.descendant_count())
        } else {
            None
        };
        let mut length = 0;
        let changed = crate::lua::OwnedCAlloc::from_xmalloc(if old_tree.is_null() {
            ts_tree_included_ranges(owned_tree.as_ptr(), &mut length)
        } else {
            ts_tree_get_changed_ranges(old_tree, owned_tree.as_ptr(), &mut length)
        });
        // No range is reported where two nodes of one kind became one, or one became two.
        let is_same = !old_tree.is_null()
            && length == 0
            && owned_tree.descendant_count()
                == crate::ffi::treesitter::ts_node_descendant_count(ts_tree_root_node(old_tree));
        if !is_same && lua.type_at(3) == NUMBER {
            let mut count = 0;
            let covered = ts_parser_included_ranges(p, &mut count);
            let covered = core::slice::from_raw_parts(covered, count as usize);
            highlight::drop_ts_hl_cache_tree(lua.to_integer(3) as i32, covered);
        }
        reovim_ts_push_tree(lua, owned_tree.into_raw());
        let slice = if changed.is_null() || length == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(changed.as_ptr(), length as usize)
        };
        push_ranges(lua, slice, bytes);
        drop(changed);
        if let Some(kib) = fresh_gc_kib {
            lua.gc_step(kib);
        }
        2
    }
}

/// Bytes of `heap` per visible node of a parsed tree (about 116 measured on the 60k-line Lua
/// file, rounded down).
const TREE_BYTES_PER_NODE: u32 = 112;
/// Upper bound of the GC step debt in KiB. `LUA_GCSTEP` stops early when a cycle ends.
const GC_STEP_MAX_KIB: u32 = 64 * 1024;

/// LuaJIT sees a tree as an 8-byte userdata, so a dead 60k-line tree (~67 MiB) waits for a GC
/// cycle that the small Lua heap reaches only every few opens. After a fresh parse of a large
/// tree, pay a GC debt sized like the tree so the dead ones finalize before the next open.
/// Incremental parses (`old_tree` set) share nodes and are skipped. The new tree and the
/// arguments are on the stack, so finalizers that run here cannot free them.
/// Pure Safe Rust GC debt calculation in KiB for a newly parsed tree.
pub(super) const fn large_tree_gc_step_kib(nodes: u32) -> Option<i32> {
    if nodes < retired::SYNC_DELETE_MIN_NODES {
        return None;
    }
    let kib = (nodes as u64 * TREE_BYTES_PER_NODE as u64) / 1024;
    let capped = if kib > GC_STEP_MAX_KIB as u64 {
        GC_STEP_MAX_KIB as u64
    } else {
        kib
    };
    Some(capped as i32)
}

pub extern "C-unwind" fn reovim_ts_push_querycursor(lua: LuaStack) -> i32 {
    let node = node_check(lua, 1);
    let query = reovim_ts_query_check(lua, 2);
    if lua.get_top() >= 3 && lua.type_at(3) != NIL && lua.type_at(3) != TABLE {
        lua.arg_error(3, c"table expected");
    }
    let mut coordinates = [0u32; 4];
    for (i, name) in [c"start_row", c"start_col", c"end_row", c"end_col"]
        .iter()
        .enumerate()
    {
        lua.get_field(3, name);
        coordinates[i] = lua.check_integer(-1) as u32;
        lua.pop(1);
    }
    lua.get_field(3, c"max_start_depth");
    let max_start_depth = if lua.type_at(-1) != NIL {
        Some(lua.check_integer(-1) as u32)
    } else {
        None
    };
    lua.pop(1);
    lua.get_field(3, c"match_limit");
    let match_limit = if lua.type_at(-1) != NIL {
        Some(lua.check_integer(-1) as u32)
    } else {
        None
    };
    lua.pop(1);
    // SAFETY: `lua` is a live `LuaStack`; `node` and `query` are validated above.
    unsafe {
        let cursor = ts_query_cursor_new();
        ts_query_cursor_set_point_range(
            cursor,
            Point {
                row: coordinates[0],
                column: coordinates[1],
            },
            Point {
                row: coordinates[2],
                column: coordinates[3],
            },
        );
        if let Some(depth) = max_start_depth {
            ts_query_cursor_set_max_start_depth(cursor, depth);
        }
        if let Some(limit) = match_limit {
            ts_query_cursor_set_match_limit(cursor, limit);
        }
        ts_query_cursor_exec(cursor, query, node);
        push_ts_ptr(lua, cursor, TsMeta::QueryCursor);
        lua.copy_fenv(1, -2);
    }
    1
}
/// Pure Safe Rust check for Tree-sitter query node identifier bytes (`[A-Za-z0-9_.-]`).
pub const fn is_ts_node_name_byte(c: u8) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b'.')
}

/// Pure Safe Rust Tree-sitter query error kind description.
pub const fn ts_query_error_kind_str(kind: i32) -> &'static str {
    match kind {
        1 => "Invalid syntax:\n",
        2 => "Invalid node type ",
        3 => "Invalid field name ",
        4 => "Invalid capture name ",
        5 => "Impossible pattern:\n",
        _ => "error",
    }
}

/// Pure Safe Rust formatter for Tree-sitter query error messages (matching `ts_query_error_string`).
pub fn format_ts_query_error_bytes(source: &[u8], error_offset: i32, kind: i32) -> Vec<u8> {
    use std::fmt::Write as _;

    let mut line_start = 0usize;
    let mut row = 0i32;
    let mut error_line: Option<&[u8]> = None;
    let target_offset = error_offset.max(0) as usize;
    while line_start <= source.len() {
        let rest = &source[line_start..];
        let newline = rest.iter().position(|&b| b == b'\n');
        let length = newline.unwrap_or(rest.len());
        let end = line_start + length;
        if end > target_offset {
            error_line = Some(&rest[..length]);
            break;
        }
        line_start = end + 1;
        row = row.wrapping_add(1);
        if newline.is_none() {
            break;
        }
    }
    let column = error_offset.wrapping_sub(line_start as i32);
    let mut out = Vec::new();
    let mut header = String::new();
    let _ = write!(
        header,
        "Query error at {}:{}. {}",
        row.wrapping_add(1),
        column.wrapping_add(1),
        ts_query_error_kind_str(kind),
    );
    out.extend_from_slice(header.as_bytes());
    if matches!(kind, 2..=4) && target_offset <= source.len() {
        let suffix = &source[target_offset..];
        let anonymous =
            kind == 2 && target_offset > 0 && source.get(target_offset - 1) == Some(&b'"');
        let mut length = 0usize;
        if anonymous {
            let mut backslashes = 0i32;
            while let Some(&c) = suffix.get(length) {
                if c == b'"' && backslashes % 2 == 0 {
                    break;
                }
                if c == b'\\' {
                    backslashes = backslashes.wrapping_add(1);
                } else {
                    backslashes = 0;
                }
                length += 1;
            }
        } else {
            while let Some(&c) = suffix.get(length) {
                if !is_ts_node_name_byte(c) {
                    break;
                }
                length += 1;
            }
        }
        out.push(b'"');
        out.extend_from_slice(&suffix[..length]);
        out.extend_from_slice(b"\":\n");
    }
    match error_line {
        None => out.extend_from_slice(b"Unexpected EOF\n"),
        Some(line) => {
            out.extend_from_slice(line);
            out.push(b'\n');
            if column > 0 {
                out.extend(core::iter::repeat_n(b' ', column as usize));
            }
            out.extend_from_slice(b"^\n");
        }
    }
    out
}

#[path = "treesitter_language.rs"]
pub(crate) mod language;

#[path = "treesitter_async.rs"]
pub(crate) mod async_parse;
#[path = "treesitter_highlight.rs"]
pub(crate) mod highlight;

#[path = "treesitter_runtime.rs"]
mod runtime;

#[path = "treesitter_retired.rs"]
pub mod retired;

crate::foundations::layout!(reovim_final_layout_28, Node { context, id, tree });

crate::foundations::layout!(reovim_final_layout_29, Point { row, column });

crate::foundations::layout!(
    reovim_final_layout_30,
    Range {
        start,
        end,
        start_byte,
        end_byte
    }
);

crate::foundations::layout!(
    reovim_final_layout_31,
    Edit {
        start_byte,
        old_end_byte,
        new_end_byte,
        start,
        old_end,
        new_end
    }
);

crate::foundations::layout!(reovim_final_layout_32, Logger { payload, callback });

crate::foundations::layout!(
    reovim_final_layout_33,
    QueryMatch {
        id,
        pattern,
        count,
        captures
    }
);

crate::foundations::layout!(reovim_final_layout_34, Capture { node, index });

crate::foundations::layout!(reovim_final_layout_35, PredicateStep { kind, value });

crate::foundations::layout!(
    reovim_final_layout_36,
    Input {
        payload,
        read,
        encoding,
        decode
    }
);

crate::foundations::layout!(
    reovim_final_layout_37,
    ParseState {
        payload,
        offset,
        error
    }
);

crate::foundations::layout!(reovim_final_layout_38, ParseOptions { payload, progress });

crate::foundations::layout!(
    reovim_final_layout_40,
    LoggerOptions {
        reference,
        state,
        lex,
        parse
    }
);

#[cfg(test)]
mod parser_host_tests {
    use super::*;
    use crate::ffi::treesitter::ts_parser_progress_exceeded;

    #[test]
    fn parser_progress_respects_timeout_threshold_and_wrapping() {
        assert!(!ts_parser_progress_exceeded(1_000, 500, 1_499));
        assert!(ts_parser_progress_exceeded(1_000, 500, 1_500));
        assert!(ts_parser_progress_exceeded(1_000, 500, 2_000));

        // Wrapping subtraction across u64::MAX.
        assert!(!ts_parser_progress_exceeded(u64::MAX - 9, 20, 9));
        assert!(ts_parser_progress_exceeded(u64::MAX - 9, 20, 10));
    }

    #[test]
    fn pack_lines_into_chunk_batches_lines_translates_embedded_nl_and_handles_boundaries() {
        let lines: [&[u8]; 3] = [b"abc\ndef", b"1234", b"end"];
        let mut out = [0u8; 64];
        let n = pack_lines_into_chunk(
            0,
            0,
            lines.len() as i32,
            |lnum| lines[(lnum - 1) as usize],
            |lnum| lnum < lines.len() as i32,
            &mut out,
        );
        assert_eq!(&out[..n], b"abc\0def\n1234\nend");

        // Exact-capacity boundary: line fills buffer completely, EOL is emitted on next call.
        let mut small = [0u8; 4];
        let n1 = pack_lines_into_chunk(
            1,
            0,
            lines.len() as i32,
            |lnum| lines[(lnum - 1) as usize],
            |_| true,
            &mut small,
        );
        assert_eq!(&small[..n1], b"1234");
        let n2 = pack_lines_into_chunk(
            1,
            4,
            lines.len() as i32,
            |lnum| lines[(lnum - 1) as usize],
            |lnum| lnum < lines.len() as i32,
            &mut small,
        );
        assert_eq!(&small[..n2], b"\nend");

        // Out-of-range row / column returns 0.
        let n_oob = pack_lines_into_chunk(
            3,
            0,
            lines.len() as i32,
            |_| b"".as_slice(),
            |_| true,
            &mut small,
        );
        assert_eq!(n_oob, 0);
    }

    #[test]
    fn ts_meta_names_match_lua_registry_keys() {
        assert_eq!(TsMeta::Parser.name(), c"treesitter_parser");
        assert_eq!(TsMeta::Tree.name(), c"treesitter_tree");
        assert_eq!(TsMeta::Node.name(), c"treesitter_node");
        assert_eq!(TsMeta::Query.name(), c"treesitter_query");
        assert_eq!(TsMeta::QueryCursor.name(), c"treesitter_querycursor");
        assert_eq!(TsMeta::QueryMatch.name(), c"treesitter_querymatch");
    }

    #[test]
    fn ts_range_u32_validates_non_negative_integers() {
        assert_eq!(ts_range_u32(0.0), Some(0));
        assert_eq!(ts_range_u32(42.0), Some(42));
        assert_eq!(ts_range_u32(f64::from(u32::MAX)), Some(u32::MAX));
        assert_eq!(ts_range_u32(-1.0), None);
        assert_eq!(ts_range_u32(1.5), None);
        assert_eq!(ts_range_u32(f64::NAN), None);
        assert_eq!(ts_range_u32(f64::INFINITY), None);
    }

    #[test]
    fn large_tree_gc_step_kib_respects_threshold_and_cap() {
        assert_eq!(large_tree_gc_step_kib(0), None);
        assert_eq!(
            large_tree_gc_step_kib(retired::SYNC_DELETE_MIN_NODES - 1),
            None
        );
        let at_threshold = large_tree_gc_step_kib(retired::SYNC_DELETE_MIN_NODES);
        assert!(at_threshold.is_some_and(|kib| kib > 0));
        assert_eq!(
            large_tree_gc_step_kib(u32::MAX),
            Some(GC_STEP_MAX_KIB as i32)
        );
    }
}
