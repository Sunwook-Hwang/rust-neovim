//! Tree-sitter node userdata borrows its tree through the original Lua fenv.
use super::*;
use crate::allocation::{xfree, xmalloc};
use core::{ffi::CStr, mem::size_of};
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Node {
    context: [u32; 4],
    id: *const c_void,
    tree: *const c_void,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Point {
    row: u32,
    column: u32,
}
unsafe extern "C-unwind" {
    fn luaL_checkudata(state: *mut State, index: i32, name: *const u8) -> *mut c_void;
    fn lua_newuserdata(state: *mut State, size: usize) -> *mut c_void;
    fn lua_getfield(state: *mut State, index: i32, name: *const u8);
    fn lua_setfield(state: *mut State, index: i32, name: *const u8);
    fn lua_getfenv(state: *mut State, index: i32);
    fn lua_setfenv(state: *mut State, index: i32) -> i32;
    fn lua_concat(state: *mut State, count: i32);
    fn lua_tointeger(state: *mut State, index: i32) -> isize;
    fn lua_objlen(state: *mut State, index: i32) -> usize;
    fn lua_touserdata(state: *mut State, index: i32) -> *mut c_void;
    fn lua_pushcclosure(
        state: *mut State,
        callback: unsafe extern "C-unwind" fn(*mut State) -> i32,
        upvalues: i32,
    );
    fn luaL_checklstring(state: *mut State, index: i32, length: *mut usize) -> *const u8;
    fn luaL_checkinteger(state: *mut State, index: i32) -> isize;
    fn luaL_checknumber(state: *mut State, index: i32) -> f64;
    fn luaL_error(state: *mut State, message: *const u8, ...) -> i32;
    fn luaL_argerror(state: *mut State, index: i32, message: *const u8) -> i32;
    fn lua_error(state: *mut State) -> i32;
    fn luaL_ref(state: *mut State, index: i32) -> i32;
    fn luaL_unref(state: *mut State, index: i32, reference: i32);
    fn lua_pcall(state: *mut State, args: i32, results: i32, error: i32) -> i32;
    fn ts_parser_parse_string(
        parser: *mut c_void,
        old_tree: *const c_void,
        text: *const u8,
        length: u32,
    ) -> *mut c_void;
    fn ts_parser_parse(parser: *mut c_void, old_tree: *const c_void, input: Input) -> *mut c_void;
    fn ts_parser_parse_with_options(
        parser: *mut c_void,
        old_tree: *const c_void,
        input: Input,
        options: ParseOptions,
    ) -> *mut c_void;
}
unsafe extern "C" {
    fn ts_node_is_null(node: Node) -> bool;
    fn ts_node_type(node: Node) -> *const u8;
    fn ts_node_eq(left: Node, right: Node) -> bool;
    fn ts_node_start_point(node: Node) -> Point;
    fn ts_node_end_point(node: Node) -> Point;
    fn ts_node_start_byte(node: Node) -> u32;
    fn ts_node_end_byte(node: Node) -> u32;
    fn ts_node_child_count(node: Node) -> u32;
    fn ts_node_named_child_count(node: Node) -> u32;
    fn ts_node_symbol(node: Node) -> u16;
    fn ts_node_is_named(node: Node) -> bool;
    fn ts_node_is_missing(node: Node) -> bool;
    fn ts_node_is_extra(node: Node) -> bool;
    fn ts_node_has_changes(node: Node) -> bool;
    fn ts_node_has_error(node: Node) -> bool;
    fn ts_node_string(node: Node) -> *mut u8;
    fn ts_node_child(node: Node, index: u32) -> Node;
    fn ts_node_named_child(node: Node, index: u32) -> Node;
    fn ts_node_parent(node: Node) -> Node;
    fn ts_node_next_sibling(node: Node) -> Node;
    fn ts_node_prev_sibling(node: Node) -> Node;
    fn ts_node_next_named_sibling(node: Node) -> Node;
    fn ts_node_prev_named_sibling(node: Node) -> Node;
    fn ts_node_descendant_for_point_range(node: Node, start: Point, end: Point) -> Node;
    fn ts_node_named_descendant_for_point_range(node: Node, start: Point, end: Point) -> Node;
    fn ts_node_child_with_descendant(node: Node, descendant: Node) -> Node;
    fn ts_node_field_name_for_child(node: Node, index: u32) -> *const u8;
    fn ts_tree_root_node(tree: *const c_void) -> Node;
    fn ts_tree_copy(tree: *const c_void) -> *mut c_void;
    fn ts_tree_edit(tree: *mut c_void, edit: *const Edit);
    fn ts_tree_delete(tree: *mut c_void);
    fn ts_tree_included_ranges(tree: *const c_void, length: *mut u32) -> *mut Range;
    fn ts_tree_get_changed_ranges(
        old_tree: *const c_void,
        new_tree: *const c_void,
        length: *mut u32,
    ) -> *mut Range;
    fn ts_parser_reset(parser: *mut c_void);
    fn ts_parser_included_ranges(parser: *const c_void, length: *mut u32) -> *const Range;
    fn ts_parser_set_included_ranges(
        parser: *mut c_void,
        ranges: *const Range,
        length: u32,
    ) -> bool;
    fn ts_parser_logger(parser: *const c_void) -> Logger;
    fn ts_parser_set_logger(parser: *mut c_void, logger: Logger);
    fn ts_parser_delete(parser: *mut c_void);
    fn ts_parser_language(parser: *const c_void) -> *const c_void;
    fn ts_query_delete(query: *mut c_void);
    fn ts_query_disable_capture(query: *mut c_void, name: *const u8, length: u32);
    fn ts_query_disable_pattern(query: *mut c_void, index: u32);
    fn ts_query_pattern_count(query: *const c_void) -> u32;
    fn ts_query_capture_count(query: *const c_void) -> u32;
    fn ts_query_predicates_for_pattern(
        query: *const c_void,
        index: u32,
        length: *mut u32,
    ) -> *const PredicateStep;
    fn ts_query_string_value_for_id(query: *const c_void, id: u32, length: *mut u32) -> *const u8;
    fn ts_query_capture_name_for_id(query: *const c_void, id: u32, length: *mut u32) -> *const u8;
    fn ts_query_cursor_new() -> *mut c_void;
    fn ts_query_cursor_delete(cursor: *mut c_void);
    fn ts_query_cursor_remove_match(cursor: *mut c_void, id: u32);
    fn ts_query_cursor_next_capture(
        cursor: *mut c_void,
        matched: *mut QueryMatch,
        index: *mut u32,
    ) -> bool;
    fn ts_query_cursor_next_match(cursor: *mut c_void, matched: *mut QueryMatch) -> bool;
    fn ts_query_cursor_set_point_range(cursor: *mut c_void, start: Point, end: Point) -> bool;
    fn ts_query_cursor_set_max_start_depth(cursor: *mut c_void, depth: u32);
    fn ts_query_cursor_set_match_limit(cursor: *mut c_void, limit: u32);
    fn ts_query_cursor_exec(cursor: *mut c_void, query: *const c_void, node: Node);
    fn snprintf(buffer: *mut u8, size: usize, format: *const u8, ...) -> i32;
    fn isalnum(character: i32) -> i32;
    fn abort() -> !;
}
/// # Safety
/// Lua stack slot is node userdata with the original treesitter_node metatable.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ts_node_check(state: *mut State, index: i32) -> Node {
    unsafe { *luaL_checkudata(state, index, c"treesitter_node".as_ptr().cast()).cast::<Node>() }
}
/// # Safety
/// Result is writable and state/index identify a Native node userdata slot.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ts_node_check_opt(
    state: *mut State,
    index: i32,
    result: *mut Node,
) -> bool {
    unsafe {
        let node = luaL_checkudata(state, index, c"treesitter_node".as_ptr().cast()).cast::<Node>();
        if node.is_null() {
            false
        } else {
            *result = *node;
            true
        }
    }
}
/// # Safety
/// The source userdata environment holds a tree reference for the borrowed node.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ts_push_node(state: *mut State, node: Node, index: i32) {
    unsafe {
        debug_assert!(!(-20..=0).contains(&index));
        if ts_node_is_null(node) {
            lua_pushnil(state);
            return;
        }
        let output = lua_newuserdata(state, size_of::<Node>()).cast::<Node>();
        *output = node;
        lua_getfield(state, -10000, c"treesitter_node".as_ptr().cast());
        lua_setmetatable(state, -2);
        lua_getfenv(state, index);
        lua_setfenv(state, -2);
    }
}
macro_rules! binding {
    ($name:ident,($state:ident),$body:block) => {
        /// # Safety
        /// Lua stack arguments follow the original Tree-sitter node binding contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $name($state: *mut State) -> i32 {
            unsafe { $body }
        }
    };
}
binding!(reovim_ts_node_tostring, (s), {
    let node = reovim_ts_node_check(s, 1);
    lua_pushstring(s, c"<node ".as_ptr().cast());
    lua_pushstring(s, ts_node_type(node));
    lua_pushstring(s, c">".as_ptr().cast());
    lua_concat(s, 3);
    1
});
binding!(reovim_ts_node_eq, (s), {
    let a = reovim_ts_node_check(s, 1);
    let b = reovim_ts_node_check(s, 2);
    lua_pushboolean(s, i32::from(ts_node_eq(a, b)));
    1
});
binding!(reovim_ts_node_equal, (s), {
    let a = reovim_ts_node_check(s, 1);
    let b = reovim_ts_node_check(s, 2);
    lua_pushboolean(s, i32::from(ts_node_eq(a, b)));
    1
});
binding!(reovim_ts_node_id, (s), {
    let n = reovim_ts_node_check(s, 1);
    lua_pushlstring(s, ptr::addr_of!(n.id).cast(), size_of::<*const c_void>());
    1
});
binding!(reovim_ts_node_range, (s), {
    let n = reovim_ts_node_check(s, 1);
    let bytes = lua_gettop(s) >= 2 && lua_toboolean(s, 2) != 0;
    let start = ts_node_start_point(n);
    let end = ts_node_end_point(n);
    lua_pushinteger(s, start.row as isize);
    lua_pushinteger(s, start.column as isize);
    if bytes {
        lua_pushinteger(s, ts_node_start_byte(n) as isize);
    }
    lua_pushinteger(s, end.row as isize);
    lua_pushinteger(s, end.column as isize);
    if bytes {
        lua_pushinteger(s, ts_node_end_byte(n) as isize);
        6
    } else {
        4
    }
});
binding!(reovim_ts_node_start, (s), {
    let n = reovim_ts_node_check(s, 1);
    let p = ts_node_start_point(n);
    let byte = ts_node_start_byte(n);
    lua_pushinteger(s, p.row as isize);
    lua_pushinteger(s, p.column as isize);
    lua_pushinteger(s, byte as isize);
    3
});
binding!(reovim_ts_node_end, (s), {
    let n = reovim_ts_node_check(s, 1);
    let p = ts_node_end_point(n);
    let byte = ts_node_end_byte(n);
    lua_pushinteger(s, p.row as isize);
    lua_pushinteger(s, p.column as isize);
    lua_pushinteger(s, byte as isize);
    3
});
binding!(reovim_ts_node_field, (s), {
    let n = reovim_ts_node_check(s, 1);
    let count = ts_node_child_count(n);
    let mut length = 0;
    let name = luaL_checklstring(s, 2, &mut length);
    lua_createtable(s, 0, 0);
    let mut output = 0;
    for i in 0..count {
        let field = ts_node_field_name_for_child(n, i);
        if !field.is_null() && CStr::from_ptr(name.cast()) == CStr::from_ptr(field.cast()) {
            let child = ts_node_child(n, i);
            reovim_ts_push_node(s, child, 1);
            output += 1;
            lua_rawseti(s, -2, output);
        }
    }
    1
});
binding!(reovim_ts_node_sexpr, (s), {
    let n = reovim_ts_node_check(s, 1);
    let text = ts_node_string(n);
    lua_pushstring(s, text);
    xfree(text.cast());
    1
});
binding!(reovim_ts_node_child_with_descendant, (s), {
    let n = reovim_ts_node_check(s, 1);
    let descendant = reovim_ts_node_check(s, 2);
    let child = ts_node_child_with_descendant(n, descendant);
    reovim_ts_push_node(s, child, 1);
    1
});
binding!(reovim_ts_node_named_children, (s), {
    let n = reovim_ts_node_check(s, 1);
    lua_createtable(s, 0, 0);
    let mut output = 0;
    let count = ts_node_child_count(n);
    for i in 0..count {
        let child = ts_node_child(n, i);
        if ts_node_is_named(child) {
            reovim_ts_push_node(s, child, 1);
            output += 1;
            lua_rawseti(s, -2, output);
        }
    }
    1
});
binding!(reovim_ts_node_root, (s), {
    let n = reovim_ts_node_check(s, 1);
    let root = ts_tree_root_node(n.tree);
    reovim_ts_push_node(s, root, 1);
    1
});
binding!(reovim_ts_node_tree, (s), {
    reovim_ts_node_check(s, 1);
    lua_getfenv(s, 1);
    lua_rawgeti(s, 2, 1);
    1
});
binding!(reovim_ts_node_byte_length, (s), {
    let n = reovim_ts_node_check(s, 1);
    let start = ts_node_start_byte(n);
    let end = ts_node_end_byte(n);
    lua_pushinteger(s, end.wrapping_sub(start) as isize);
    1
});
binding!(reovim_ts_node_next_child, (s), {
    let index = lua_touserdata(s, -10003).cast::<u32>();
    let n = reovim_ts_node_check(s, -10004);
    if *index >= ts_node_child_count(n) {
        return 0;
    }
    let child = ts_node_child(n, *index);
    reovim_ts_push_node(s, child, -10004);
    let field = ts_node_field_name_for_child(n, *index);
    if field.is_null() {
        lua_pushnil(s);
    } else {
        lua_pushstring(s, field);
    }
    *index = (*index).wrapping_add(1);
    2
});
binding!(reovim_ts_node_iter_children, (s), {
    reovim_ts_node_check(s, 1);
    let index = lua_newuserdata(s, size_of::<u32>()).cast::<u32>();
    *index = 0;
    lua_pushvalue(s, 1);
    lua_pushcclosure(s, reovim_ts_node_next_child, 2);
    1
});
binding!(reovim_ts_has_ancestor, (s), {
    let descendant = reovim_ts_node_check(s, 1);
    if lua_type(s, 2) != TABLE {
        lua_pushboolean(s, 0);
        return 1;
    }
    let length = lua_objlen(s, 2) as i32;
    let mut n = ts_tree_root_node(descendant.tree);
    while n.id != descendant.id && !ts_node_is_null(n) {
        let name = ts_node_type(n);
        let bytes = CStr::from_ptr(name.cast()).to_bytes();
        for i in 3..=length {
            lua_rawgeti(s, 2, i);
            if lua_type(s, -1) == STRING {
                let mut length = 0;
                let check = lua_tolstring(s, -1, &mut length);
                if bytes.len() == length && bytes == core::slice::from_raw_parts(check, length) {
                    lua_pushboolean(s, 1);
                    return 1;
                }
            }
            lua_settop(s, -2);
        }
        n = ts_node_child_with_descendant(n, descendant);
    }
    lua_pushboolean(s, 0);
    1
});

binding!(reovim_ts_node_child_count, (s), {
    let n = reovim_ts_node_check(s, 1);
    lua_pushinteger(s, ts_node_child_count(n) as isize);
    1
});

binding!(reovim_ts_node_named_child_count, (s), {
    let n = reovim_ts_node_check(s, 1);
    lua_pushinteger(s, ts_node_named_child_count(n) as isize);
    1
});

binding!(reovim_ts_node_symbol, (s), {
    let n = reovim_ts_node_check(s, 1);
    lua_pushinteger(s, ts_node_symbol(n) as isize);
    1
});

binding!(reovim_ts_node_type, (s), {
    let n = reovim_ts_node_check(s, 1);
    lua_pushstring(s, ts_node_type(n));
    1
});

binding!(reovim_ts_node_named, (s), {
    let n = reovim_ts_node_check(s, 1);
    lua_pushboolean(s, i32::from(ts_node_is_named(n)));
    1
});

binding!(reovim_ts_node_missing, (s), {
    let n = reovim_ts_node_check(s, 1);
    lua_pushboolean(s, i32::from(ts_node_is_missing(n)));
    1
});

binding!(reovim_ts_node_extra, (s), {
    let n = reovim_ts_node_check(s, 1);
    lua_pushboolean(s, i32::from(ts_node_is_extra(n)));
    1
});

binding!(reovim_ts_node_has_changes, (s), {
    let n = reovim_ts_node_check(s, 1);
    lua_pushboolean(s, i32::from(ts_node_has_changes(n)));
    1
});

binding!(reovim_ts_node_has_error, (s), {
    let n = reovim_ts_node_check(s, 1);
    lua_pushboolean(s, i32::from(ts_node_has_error(n)));
    1
});

binding!(reovim_ts_node_child, (s), {
    let n = reovim_ts_node_check(s, 1);
    let i = lua_tointeger(s, 2) as u32;
    let child = ts_node_child(n, i);
    reovim_ts_push_node(s, child, 1);
    1
});

binding!(reovim_ts_node_named_child, (s), {
    let n = reovim_ts_node_check(s, 1);
    let i = lua_tointeger(s, 2) as u32;
    let child = ts_node_named_child(n, i);
    reovim_ts_push_node(s, child, 1);
    1
});

binding!(reovim_ts_node_parent, (s), {
    let n = reovim_ts_node_check(s, 1);
    let child = ts_node_parent(n);
    reovim_ts_push_node(s, child, 1);
    1
});

binding!(reovim_ts_node_next_sibling, (s), {
    let n = reovim_ts_node_check(s, 1);
    let child = ts_node_next_sibling(n);
    reovim_ts_push_node(s, child, 1);
    1
});

binding!(reovim_ts_node_prev_sibling, (s), {
    let n = reovim_ts_node_check(s, 1);
    let child = ts_node_prev_sibling(n);
    reovim_ts_push_node(s, child, 1);
    1
});

binding!(reovim_ts_node_next_named_sibling, (s), {
    let n = reovim_ts_node_check(s, 1);
    let child = ts_node_next_named_sibling(n);
    reovim_ts_push_node(s, child, 1);
    1
});

binding!(reovim_ts_node_prev_named_sibling, (s), {
    let n = reovim_ts_node_check(s, 1);
    let child = ts_node_prev_named_sibling(n);
    reovim_ts_push_node(s, child, 1);
    1
});

binding!(reovim_ts_node_descendant_for_range, (s), {
    let n = reovim_ts_node_check(s, 1);
    let start = Point {
        row: lua_tointeger(s, 2) as u32,
        column: lua_tointeger(s, 3) as u32,
    };
    let end = Point {
        row: lua_tointeger(s, 4) as u32,
        column: lua_tointeger(s, 5) as u32,
    };
    let child = ts_node_descendant_for_point_range(n, start, end);
    reovim_ts_push_node(s, child, 1);
    1
});

binding!(reovim_ts_node_named_descendant_for_range, (s), {
    let n = reovim_ts_node_check(s, 1);
    let start = Point {
        row: lua_tointeger(s, 2) as u32,
        column: lua_tointeger(s, 3) as u32,
    };
    let end = Point {
        row: lua_tointeger(s, 4) as u32,
        column: lua_tointeger(s, 5) as u32,
    };
    let child = ts_node_named_descendant_for_point_range(n, start, end);
    reovim_ts_push_node(s, child, 1);
    1
});

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Range {
    start: Point,
    end: Point,
    start_byte: u32,
    end_byte: u32,
}
#[repr(C)]
struct Edit {
    start_byte: u32,
    old_end_byte: u32,
    new_end_byte: u32,
    start: Point,
    old_end: Point,
    new_end: Point,
}
/// # Safety
/// Tree ownership transfers to a Native Lua userdata with the original metatable.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ts_push_tree(state: *mut State, tree: *const c_void) {
    unsafe {
        if tree.is_null() {
            lua_pushnil(state);
            return;
        }
        let output = lua_newuserdata(state, size_of::<*const c_void>()).cast::<*const c_void>();
        *output = tree;
        lua_getfield(state, -10000, c"treesitter_tree".as_ptr().cast());
        lua_setmetatable(state, -2);
    }
}
unsafe fn tree(state: *mut State) -> *const c_void {
    unsafe {
        *luaL_checkudata(state, 1, c"treesitter_tree".as_ptr().cast()).cast::<*const c_void>()
    }
}
binding!(reovim_ts_tree_copy, (s), {
    let t = tree(s);
    let copy = ts_tree_copy(t);
    reovim_ts_push_tree(s, copy);
    1
});
binding!(reovim_ts_tree_gc, (s), {
    let t = tree(s);
    ts_tree_delete(t.cast_mut());
    0
});
binding!(reovim_ts_tree_tostring, (s), {
    lua_pushstring(s, c"<tree>".as_ptr().cast());
    1
});
binding!(reovim_ts_tree_root, (s), {
    let t = tree(s);
    let root = ts_tree_root_node(t);
    let node = lua_newuserdata(s, size_of::<Node>()).cast::<Node>();
    *node = root;
    lua_getfield(s, -10000, c"treesitter_node".as_ptr().cast());
    lua_setmetatable(s, -2);
    lua_createtable(s, 1, 0);
    lua_pushvalue(s, 1);
    lua_rawseti(s, -2, 1);
    lua_setfenv(s, -2);
    1
});
binding!(reovim_ts_tree_edit, (s), {
    if lua_gettop(s) < 10 {
        lua_pushstring(s, c"not enough args to tree:edit()".as_ptr().cast());
        return lua_error(s);
    }
    let t = tree(s);
    let start_byte = luaL_checkinteger(s, 2) as u32;
    let old_end_byte = luaL_checkinteger(s, 3) as u32;
    let new_end_byte = luaL_checkinteger(s, 4) as u32;
    let start = Point {
        row: luaL_checkinteger(s, 5) as u32,
        column: luaL_checkinteger(s, 6) as u32,
    };
    let old_end = Point {
        row: luaL_checkinteger(s, 7) as u32,
        column: luaL_checkinteger(s, 8) as u32,
    };
    let new_end = Point {
        row: luaL_checkinteger(s, 9) as u32,
        column: luaL_checkinteger(s, 10) as u32,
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
    reovim_ts_push_tree(s, new_tree);
    1
});
/// # Safety
/// Ranges is readable for length records; output tables use the Native Lua layout.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ts_push_ranges(
    state: *mut State,
    ranges: *const Range,
    length: usize,
    bytes: bool,
) {
    unsafe {
        lua_createtable(state, length as i32, 0);
        for i in 0..length {
            let range = &*ranges.add(i);
            lua_createtable(state, if bytes { 6 } else { 4 }, 0);
            let mut j = 1;
            for value in [range.start.row, range.start.column] {
                lua_pushnumber(state, value as f64);
                lua_rawseti(state, -2, j);
                j += 1;
            }
            if bytes {
                lua_pushnumber(state, range.start_byte as f64);
                lua_rawseti(state, -2, j);
                j += 1;
            }
            for value in [range.end.row, range.end.column] {
                lua_pushnumber(state, value as f64);
                lua_rawseti(state, -2, j);
                j += 1;
            }
            if bytes {
                lua_pushnumber(state, range.end_byte as f64);
                lua_rawseti(state, -2, j);
            }
            lua_rawseti(state, -2, (i + 1) as i32);
        }
    }
}
binding!(reovim_ts_tree_get_ranges, (s), {
    let t = tree(s);
    let bytes = lua_gettop(s) >= 2 && lua_toboolean(s, 2) != 0;
    let mut length = 0;
    let ranges = ts_tree_included_ranges(t, &mut length);
    reovim_ts_push_ranges(s, ranges, length as usize, bytes);
    xfree(ranges.cast());
    1
});
/// # Safety
/// Stack slot must be an initialized Native parser userdata.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ts_parser_check(
    state: *mut State,
    index: i32,
) -> *mut c_void {
    unsafe {
        let parser = *luaL_checkudata(state, index, c"treesitter_parser".as_ptr().cast())
            .cast::<*mut c_void>();
        if parser.is_null() {
            luaL_argerror(state, index, c"Parser has been deleted".as_ptr().cast());
        }
        parser
    }
}
binding!(reovim_ts_parser_tostring, (s), {
    lua_pushstring(s, c"<parser>".as_ptr().cast());
    1
});
binding!(reovim_ts_parser_reset, (s), {
    let p = reovim_ts_parser_check(s, 1);
    ts_parser_reset(p);
    0
});
binding!(reovim_ts_parser_get_ranges, (s), {
    let p = reovim_ts_parser_check(s, 1);
    let bytes = lua_gettop(s) >= 2 && lua_toboolean(s, 2) != 0;
    let mut length = 0;
    let ranges = ts_parser_included_ranges(p, &mut length);
    reovim_ts_push_ranges(s, ranges, length as usize, bytes);
    1
});
/// # Safety
/// Lua numeric argument is checked before conversion is used as a range coordinate.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ts_check_uint32(state: *mut State, index: i32) -> u32 {
    unsafe {
        let value = luaL_checknumber(state, index);
        let converted = value as u32;
        if value < 0.0 || value > u32::MAX as f64 || converted as f64 != value {
            luaL_error(state, c"Range value out of bounds".as_ptr().cast());
        }
        converted
    }
}
/// # Safety
/// State has an active protected Lua frame to receive the range error.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ts_range_error(state: *mut State) {
    unsafe {
        luaL_error(
            state,
            c"Ranges can only be made from 6 element long tables or nodes."
                .as_ptr()
                .cast(),
        );
    }
}
/// # Safety
/// Range is writable; current Lua slot contains a range table or node userdata.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ts_range_from_lua(state: *mut State, range: *mut Range) {
    unsafe {
        if lua_type(state, -1) == TABLE {
            if lua_objlen(state, -1) != 6 {
                reovim_ts_range_error(state);
            }
            let mut values = [0; 6];
            for (i, value) in values.iter_mut().enumerate() {
                lua_rawgeti(state, -1, i as i32 + 1);
                *value = reovim_ts_check_uint32(state, -1);
                lua_settop(state, -2);
            }
            *range = Range {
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
            };
        } else {
            let mut node = core::mem::MaybeUninit::<Node>::uninit();
            if reovim_ts_node_check_opt(state, -1, node.as_mut_ptr()) {
                let node = node.assume_init();
                *range = Range {
                    start: ts_node_start_point(node),
                    end: ts_node_end_point(node),
                    start_byte: ts_node_start_byte(node),
                    end_byte: ts_node_end_byte(node),
                };
            } else {
                reovim_ts_range_error(state);
            }
        }
    }
}
binding!(reovim_ts_parser_set_ranges, (s), {
    if lua_gettop(s) < 2 {
        return luaL_error(
            s,
            c"not enough args to parser:set_included_ranges()"
                .as_ptr()
                .cast(),
        );
    }
    let p = reovim_ts_parser_check(s, 1);
    if lua_type(s, 2) != TABLE {
        luaL_argerror(s, 2, c"table expected.".as_ptr().cast());
    }
    let length = lua_objlen(s, 2);
    let ranges = xmalloc(size_of::<Range>() * length).cast::<Range>();
    for i in 0..length {
        lua_rawgeti(s, 2, i as i32 + 1);
        reovim_ts_range_from_lua(s, ranges.add(i));
        lua_settop(s, -2);
    }
    ts_parser_set_included_ranges(p, ranges, length as u32);
    xfree(ranges.cast());
    0
});

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Logger {
    payload: *mut c_void,
    callback: Option<unsafe extern "C-unwind" fn(*mut c_void, i32, *const u8)>,
}
#[repr(C)]
struct LoggerOptions {
    reference: i32,
    state: *mut State,
    lex: bool,
    parse: bool,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct QueryMatch {
    id: u32,
    pattern: u16,
    count: u16,
    captures: *const Capture,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Capture {
    node: Node,
    index: u32,
}
/// # Safety
/// Logger payload uses the Native options layout if a callback is installed.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ts_logger_gc(logger: Logger) {
    unsafe {
        if logger.callback.is_none() {
            return;
        }
        let options = logger.payload.cast::<LoggerOptions>();
        luaL_unref((*options).state, -10000, (*options).reference);
        xfree(options.cast());
    }
}
/// # Safety
/// Parser logger owns a valid Native options payload and active Lua state.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ts_logger_callback(
    payload: *mut c_void,
    kind: i32,
    text: *const u8,
) {
    unsafe {
        let options = &*payload.cast::<LoggerOptions>();
        if (!options.lex && kind == 1) || (!options.parse && kind == 0) {
            return;
        }
        let s = options.state;
        lua_rawgeti(s, -10000, options.reference);
        lua_pushstring(s, if kind == 0 { c"parse" } else { c"lex" }.as_ptr().cast());
        lua_pushstring(s, text);
        if lua_pcall(s, 2, 0, 0) != 0 {
            luaL_error(s, c"treesitter logger callback failed".as_ptr().cast());
        }
    }
}
binding!(reovim_ts_parser_gc, (s), {
    let parser = luaL_checkudata(s, 1, c"treesitter_parser".as_ptr().cast()).cast::<*mut c_void>();
    if !(*parser).is_null() {
        reovim_ts_logger_gc(ts_parser_logger(*parser));
        ts_parser_delete(*parser);
        *parser = ptr::null_mut();
    }
    0
});
binding!(reovim_ts_parser_set_logger, (s), {
    let p = reovim_ts_parser_check(s, 1);
    if lua_type(s, 2) != BOOLEAN {
        luaL_argerror(s, 2, c"boolean expected".as_ptr().cast());
    }
    if lua_type(s, 3) != BOOLEAN {
        luaL_argerror(s, 3, c"boolean expected".as_ptr().cast());
    }
    if lua_type(s, 4) != 6 {
        luaL_argerror(s, 4, c"function expected".as_ptr().cast());
    }
    let options = xmalloc(size_of::<LoggerOptions>()).cast::<LoggerOptions>();
    lua_pushvalue(s, 4);
    let reference = luaL_ref(s, -10000);
    *options = LoggerOptions {
        reference,
        state: s,
        lex: lua_toboolean(s, 2) != 0,
        parse: lua_toboolean(s, 3) != 0,
    };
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
    let p = reovim_ts_parser_check(s, 1);
    let logger = ts_parser_logger(p);
    if logger.callback.is_some() {
        let options = &*logger.payload.cast::<LoggerOptions>();
        lua_rawgeti(s, -10000, options.reference);
    } else {
        lua_pushnil(s);
    }
    1
});
unsafe fn checked_pointer(
    state: *mut State,
    index: i32,
    meta: *const u8,
    error: *const u8,
) -> *mut c_void {
    unsafe {
        let pointer = *luaL_checkudata(state, index, meta).cast::<*mut c_void>();
        if pointer.is_null() {
            luaL_argerror(state, index, error);
        }
        pointer
    }
}
/// # Safety
/// Lua slot holds query userdata with a live query pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ts_query_check(
    state: *mut State,
    index: i32,
) -> *mut c_void {
    unsafe {
        checked_pointer(
            state,
            index,
            c"treesitter_query".as_ptr().cast(),
            c"TSQuery expected".as_ptr().cast(),
        )
    }
}
/// # Safety
/// Lua slot holds cursor userdata with a live query cursor pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ts_querycursor_check(
    state: *mut State,
    index: i32,
) -> *mut c_void {
    unsafe {
        checked_pointer(
            state,
            index,
            c"treesitter_querycursor".as_ptr().cast(),
            c"TSQueryCursor expected".as_ptr().cast(),
        )
    }
}
binding!(reovim_ts_query_gc, (s), {
    let q = reovim_ts_query_check(s, 1);
    ts_query_delete(q);
    0
});
binding!(reovim_ts_query_tostring, (s), {
    lua_pushstring(s, c"<query>".as_ptr().cast());
    1
});
binding!(reovim_ts_query_disable_capture, (s), {
    let q = reovim_ts_query_check(s, 1);
    let mut length = 0;
    let name = luaL_checklstring(s, 2, &mut length);
    ts_query_disable_capture(q, name, length as u32);
    0
});
binding!(reovim_ts_query_disable_pattern, (s), {
    let q = reovim_ts_query_check(s, 1);
    let index = luaL_checkinteger(s, 2) as u32;
    ts_query_disable_pattern(q, index.wrapping_sub(1));
    0
});
binding!(reovim_ts_querycursor_gc, (s), {
    let c = reovim_ts_querycursor_check(s, 1);
    ts_query_cursor_delete(c);
    0
});
binding!(reovim_ts_querycursor_remove_match, (s), {
    let c = reovim_ts_querycursor_check(s, 1);
    let id = luaL_checkinteger(s, 2) as u32;
    ts_query_cursor_remove_match(c, id);
    0
});
binding!(reovim_ts_querymatch_info, (s), {
    let m = &*luaL_checkudata(s, 1, c"treesitter_querymatch".as_ptr().cast()).cast::<QueryMatch>();
    lua_pushinteger(s, m.id as isize);
    lua_pushinteger(s, m.pattern as isize + 1);
    2
});
binding!(reovim_ts_querymatch_captures, (s), {
    let m = &*luaL_checkudata(s, 1, c"treesitter_querymatch".as_ptr().cast()).cast::<QueryMatch>();
    // Use a bounded array hint for the final capture ID, leaving sparse IDs in the hash.
    let array = if m.count == 0 {
        0
    } else {
        let index = (*m.captures.add(m.count as usize - 1)).index;
        if index < 3 { (index + 1) as i32 } else { 0 }
    };
    lua_createtable(s, array, 0);
    let mut lengths = [0i32; 16];
    let mut i = 0;
    while i < m.count as usize {
        let capture = *m.captures.add(i);
        let index = (capture.index as i32).wrapping_add(1);
        lua_rawgeti(s, -1, index);
        let mut next = if lua_type(s, -1) == NIL {
            lua_settop(s, -2);
            lua_createtable(s, 3, 0);
            1
        } else if (capture.index as usize) < lengths.len() {
            lengths[capture.index as usize].wrapping_add(1)
        } else {
            (lua_objlen(s, -1) as i32).wrapping_add(1)
        };
        // Keep only this group's table on the stack while consecutive captures append.
        // Each node still owns a userdata and the original tree environment.
        loop {
            let capture = *m.captures.add(i);
            reovim_ts_push_node(s, capture.node, 1);
            lua_rawseti(s, -2, next);
            next = next.wrapping_add(1);
            i += 1;
            if i == m.count as usize || (*m.captures.add(i)).index != capture.index {
                break;
            }
        }
        if (capture.index as usize) < lengths.len() {
            lengths[capture.index as usize] = next.wrapping_sub(1);
        }
        lua_rawseti(s, -2, index);
    }
    1
});
/// # Safety
/// Match captures borrow Native query-cursor storage and the source fenv holds its tree.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ts_push_querymatch(
    state: *mut State,
    matched: *const QueryMatch,
    index: i32,
) {
    unsafe {
        let output = lua_newuserdata(state, size_of::<QueryMatch>()).cast::<QueryMatch>();
        *output = *matched;
        lua_getfield(state, -10000, c"treesitter_querymatch".as_ptr().cast());
        lua_setmetatable(state, -2);
        lua_getfenv(state, index);
        lua_setfenv(state, -2);
    }
}

#[repr(C)]
struct PredicateStep {
    kind: i32,
    value: u32,
}
binding!(reovim_ts_querycursor_next_capture, (s), {
    let c = reovim_ts_querycursor_check(s, 1);
    let mut matched = core::mem::MaybeUninit::<QueryMatch>::uninit();
    let mut index = 0;
    if !ts_query_cursor_next_capture(c, matched.as_mut_ptr(), &mut index) {
        return 0;
    }
    let matched = matched.assume_init();
    let capture = *matched.captures.add(index as usize);
    lua_pushinteger(s, capture.index.wrapping_add(1) as isize);
    reovim_ts_push_node(s, capture.node, 1);
    reovim_ts_push_querymatch(s, &matched, 1);
    3
});
binding!(reovim_ts_querycursor_next_match, (s), {
    let c = reovim_ts_querycursor_check(s, 1);
    let mut matched = core::mem::MaybeUninit::<QueryMatch>::uninit();
    if !ts_query_cursor_next_match(c, matched.as_mut_ptr()) {
        return 0;
    }
    reovim_ts_push_querymatch(s, matched.as_ptr(), 1);
    1
});
binding!(reovim_ts_query_inspect, (s), {
    let q = reovim_ts_query_check(s, 1);
    lua_createtable(s, 0, 2);
    let patterns = ts_query_pattern_count(q);
    lua_createtable(s, patterns as i32, 1);
    for i in 0..patterns {
        let mut length = 0;
        let steps = ts_query_predicates_for_pattern(q, i, &mut length);
        if length == 0 {
            continue;
        }
        lua_createtable(s, length as i32 / 4, 1);
        lua_createtable(s, 3, 0);
        let mut nextpred = 1;
        let mut nextitem = 1;
        for k in 0..length as usize {
            let step = &*steps.add(k);
            match step.kind {
                0 => {
                    lua_rawseti(s, -2, nextpred);
                    nextpred += 1;
                    lua_createtable(s, 3, 0);
                    nextitem = 1;
                    continue;
                }
                2 => {
                    let mut length = 0;
                    let text = ts_query_string_value_for_id(q, step.value, &mut length);
                    lua_pushlstring(s, text, length as usize);
                }
                1 => {
                    lua_pushinteger(s, step.value.wrapping_add(1) as isize);
                }
                _ => abort(),
            }
            lua_rawseti(s, -2, nextitem);
            nextitem += 1;
        }
        lua_settop(s, -2);
        lua_rawseti(s, -2, i as i32 + 1);
    }
    lua_setfield(s, -2, c"patterns".as_ptr().cast());
    let captures = ts_query_capture_count(q);
    lua_createtable(s, captures as i32, 0);
    for i in 0..captures {
        let mut length = 0;
        let name = ts_query_capture_name_for_id(q, i, &mut length);
        lua_pushlstring(s, name, length as usize);
        lua_rawseti(s, -2, i as i32 + 1);
    }
    lua_setfield(s, -2, c"captures".as_ptr().cast());
    1
});

#[repr(C)]
pub struct InputHost {
    line_count: usize,
    binary: usize,
    fixed_eol: usize,
    eol: usize,
    no_eol_line: usize,
    line: unsafe extern "C" fn(*mut c_void, i32) -> *mut u8,
    line_length: unsafe extern "C" fn(*mut c_void, i32) -> i32,
}
/// # Safety
/// Buffer and 256-byte output belong to Native; offsets are verified against buf_T.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ts_input(
    buffer: *mut c_void,
    position: Point,
    bytes_read: *mut u32,
    output: *mut u8,
    host: *const InputHost,
) -> *const u8 {
    unsafe {
        let h = &*host;
        let count = *buffer.byte_add(h.line_count).cast::<i32>();
        if position.row as i32 >= count {
            *bytes_read = 0;
            return c"".as_ptr().cast();
        }
        let number = (position.row as i32).wrapping_add(1);
        let text = (h.line)(buffer, number);
        let length = (h.line_length)(buffer, number) as usize;
        if position.column as usize > length {
            *bytes_read = 0;
            return c"".as_ptr().cast();
        }
        let copy = (length - position.column as usize).min(256);
        ptr::copy_nonoverlapping(text.add(position.column as usize), output, copy);
        for i in 0..copy {
            if *output.add(i) == b'\n' {
                *output.add(i) = 0;
            }
        }
        *bytes_read = copy as u32;
        if copy < 256 {
            let binary = *buffer.byte_add(h.binary).cast::<i32>();
            let fixed = *buffer.byte_add(h.fixed_eol).cast::<i32>();
            let eol = *buffer.byte_add(h.eol).cast::<i32>();
            let no_eol = *buffer.byte_add(h.no_eol_line).cast::<i32>();
            if number != count || (binary == 0 && fixed != 0) || (number != no_eol && eol != 0) {
                *output.add(copy) = b'\n';
                *bytes_read += 1;
            }
        }
        output
    }
}
/// # Safety
/// Payload has the two Native parser callback u64 timing fields.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ts_parser_progress(
    payload: *const u64,
    clock: unsafe extern "C" fn() -> u64,
) -> bool {
    unsafe { clock().wrapping_sub(*payload) >= *payload.add(1) }
}

#[repr(C)]
struct Input {
    payload: *mut c_void,
    read: unsafe extern "C" fn(*mut c_void, u32, Point, *mut u32) -> *const u8,
    encoding: i32,
    decode: Option<unsafe extern "C" fn(*const u8, u32, *mut i32) -> u32>,
}
#[repr(C)]
struct ParseState {
    payload: *mut c_void,
    offset: u32,
    error: bool,
}
#[repr(C)]
struct ParseOptions {
    payload: *mut c_void,
    progress: unsafe extern "C" fn(*mut ParseState) -> bool,
}
#[repr(C)]
pub struct ParserHost {
    #[allow(dead_code)]
    buffer: unsafe extern "C" fn(i32) -> *mut c_void,
    read: unsafe extern "C" fn(*mut c_void, u32, Point, *mut u32) -> *const u8,
    #[allow(dead_code)]
    progress: unsafe extern "C" fn(*mut ParseState) -> bool,
    #[allow(dead_code)]
    clock: unsafe extern "C" fn() -> u64,
}
unsafe extern "C" fn parser_progress(state: *mut ParseState) -> bool {
    unsafe { reovim_ts_parser_progress((*state).payload.cast(), crate::os_time::reovim_os_hrtime) }
}
/// # Safety
/// Lua parser/tree userdata and buffer callback use the audited Native layouts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_ts_parser_parse(
    state: *mut State,
    host: *const ParserHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let p = reovim_ts_parser_check(state, 1);
        let old_tree = if lua_type(state, 2) == NIL {
            ptr::null()
        } else {
            let data = luaL_checkudata(state, 2, c"treesitter_tree".as_ptr().cast())
                .cast::<*const c_void>();
            if data.is_null() { ptr::null() } else { *data }
        };
        let new_tree = match lua_type(state, 3) {
            STRING => {
                let mut length = 0;
                let text = lua_tolstring(state, 3, &mut length);
                ts_parser_parse_string(p, old_tree, text, length as u32)
            }
            NUMBER => {
                let number = lua_tointeger(state, 3) as i32;
                let buffer = crate::api::helpers::reovim_api_helpers_host.find_buffer(number);
                if buffer.is_null() {
                    let mut message = [0u8; 256];
                    snprintf(
                        message.as_mut_ptr(),
                        message.len(),
                        c"invalid buffer handle: %d".as_ptr().cast(),
                        number,
                    );
                    return luaL_argerror(state, 3, message.as_ptr());
                }
                let input = Input {
                    payload: buffer,
                    read: h.read,
                    encoding: 0,
                    decode: None,
                };
                if lua_type(state, 5) != NIL {
                    let timeout = lua_tointeger(state, 5) as u64;
                    let mut payload = [crate::os_time::reovim_os_hrtime(), timeout];
                    let options = ParseOptions {
                        payload: payload.as_mut_ptr().cast(),
                        progress: parser_progress,
                    };
                    ts_parser_parse_with_options(p, old_tree, input, options)
                } else {
                    ts_parser_parse(p, old_tree, input)
                }
            }
            _ => {
                return luaL_argerror(
                    state,
                    3,
                    c"expected either string or buffer handle".as_ptr().cast(),
                );
            }
        };
        let bytes = lua_gettop(state) >= 4 && lua_toboolean(state, 4) != 0;
        if new_tree.is_null() {
            if ts_parser_language(p).is_null() {
                return luaL_error(
                    state,
                    c"Language was unset, or has an incompatible ABI."
                        .as_ptr()
                        .cast(),
                );
            }
            return 0;
        }
        let mut length = 0;
        let changed = if old_tree.is_null() {
            ts_tree_included_ranges(new_tree, &mut length)
        } else {
            ts_tree_get_changed_ranges(old_tree, new_tree, &mut length)
        };
        reovim_ts_push_tree(state, new_tree);
        reovim_ts_push_ranges(state, changed, length as usize, bytes);
        xfree(changed.cast());
        2
    }
}
binding!(reovim_ts_push_querycursor, (s), {
    let node = reovim_ts_node_check(s, 1);
    let query = reovim_ts_query_check(s, 2);
    let cursor = ts_query_cursor_new();
    if lua_gettop(s) >= 3 && lua_type(s, 3) != NIL && lua_type(s, 3) != TABLE {
        luaL_argerror(s, 3, c"table expected".as_ptr().cast());
    }
    let mut coordinates = [0; 4];
    for (i, name) in [c"start_row", c"start_col", c"end_row", c"end_col"]
        .iter()
        .enumerate()
    {
        lua_getfield(s, 3, name.as_ptr().cast());
        coordinates[i] = luaL_checkinteger(s, -1) as u32;
        lua_settop(s, -2);
    }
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
    lua_getfield(s, 3, c"max_start_depth".as_ptr().cast());
    if lua_type(s, -1) != NIL {
        let depth = luaL_checkinteger(s, -1) as u32;
        ts_query_cursor_set_max_start_depth(cursor, depth);
    }
    lua_settop(s, -2);
    lua_getfield(s, 3, c"match_limit".as_ptr().cast());
    if lua_type(s, -1) != NIL {
        let limit = luaL_checkinteger(s, -1) as u32;
        ts_query_cursor_set_match_limit(cursor, limit);
    }
    lua_settop(s, -2);
    ts_query_cursor_exec(cursor, query, node);
    let output = lua_newuserdata(s, size_of::<*mut c_void>()).cast::<*mut c_void>();
    *output = cursor;
    lua_getfield(s, -10000, c"treesitter_querycursor".as_ptr().cast());
    lua_setmetatable(s, -2);
    lua_getfenv(s, 1);
    lua_setfenv(s, -2);
    1
});
/// # Safety
/// Query error discriminant comes from the Tree-sitter API.
#[unsafe(no_mangle)]
pub extern "C" fn reovim_ts_query_error_kind(kind: i32) -> *const u8 {
    match kind {
        1 => c"Invalid syntax:\n",
        2 => c"Invalid node type ",
        3 => c"Invalid field name ",
        4 => c"Invalid capture name ",
        5 => c"Impossible pattern:\n",
        _ => c"error",
    }
    .as_ptr()
    .cast()
}
/// # Safety
/// Source is a NUL-terminated query with a valid API error offset; output is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ts_query_error_string(
    source: *const u8,
    error_offset: i32,
    kind: i32,
    mut output: *mut u8,
    mut capacity: usize,
) {
    unsafe {
        let mut line_start = 0i32;
        let mut row = 0i32;
        let mut error_line = ptr::null();
        let mut line_length = 0i32;
        loop {
            let text = source.add(line_start as usize);
            let bytes = CStr::from_ptr(text.cast()).to_bytes();
            let newline = bytes.iter().position(|&b| b == b'\n');
            let length = newline.unwrap_or(bytes.len()) as i32;
            let end = line_start.wrapping_add(length);
            if end > error_offset {
                error_line = text;
                line_length = length;
                break;
            }
            line_start = end.wrapping_add(1);
            row = row.wrapping_add(1);
            if newline.is_none() {
                break;
            }
        }
        let column = error_offset.wrapping_sub(line_start);
        snprintf(
            output,
            capacity,
            c"Query error at %d:%d. %s".as_ptr().cast(),
            row.wrapping_add(1),
            column.wrapping_add(1),
            reovim_ts_query_error_kind(kind),
        );
        let offset = CStr::from_ptr(output.cast()).to_bytes().len();
        capacity -= offset;
        output = output.add(offset);
        if matches!(kind, 2..=4) {
            let suffix = source.add(error_offset as usize);
            let anonymous = kind == 2 && error_offset > 0 && *suffix.sub(1) == b'"';
            let mut length = 0i32;
            let mut c = *suffix;
            if anonymous {
                let mut backslashes = 0i32;
                while c != b'"' || backslashes % 2 != 0 {
                    if c == b'\\' {
                        backslashes = backslashes.wrapping_add(1);
                    } else {
                        backslashes = 0;
                    }
                    length += 1;
                    c = *suffix.add(length as usize);
                }
            } else {
                while isalnum(c as i8 as i32) != 0 || matches!(c, b'_' | b'-' | b'.') {
                    length += 1;
                    c = *suffix.add(length as usize);
                }
            }
            snprintf(
                output,
                capacity,
                c"\"%.*s\":\n".as_ptr().cast(),
                length,
                suffix,
            );
            let offset = CStr::from_ptr(output.cast()).to_bytes().len();
            capacity -= offset;
            output = output.add(offset);
        }
        if error_line.is_null() {
            snprintf(output, capacity, c"Unexpected EOF\n".as_ptr().cast());
            return;
        }
        snprintf(
            output,
            capacity,
            c"%.*s\n%*s^\n".as_ptr().cast(),
            line_length,
            error_line,
            column,
            c"".as_ptr(),
        );
    }
}

#[path = "treesitter_language.rs"]
mod language;

#[path = "treesitter_runtime.rs"]
mod runtime;

crate::foundations::layout!(
    reovim_final_layout_2,
    InputHost {
        line_count,
        binary,
        fixed_eol,
        eol,
        no_eol_line,
        line,
        line_length
    }
);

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
    reovim_final_layout_39,
    ParserHost {
        buffer,
        read,
        progress,
        clock
    }
);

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
    use core::sync::atomic::{AtomicU64, Ordering};

    static CLOCK: AtomicU64 = AtomicU64::new(0);

    unsafe extern "C" fn fake_clock() -> u64 {
        CLOCK.load(Ordering::Relaxed)
    }

    #[test]
    fn parser_progress_respects_timeout_threshold_and_wrapping() {
        let payload = [1_000u64, 500];
        CLOCK.store(1_499, Ordering::Relaxed);
        assert!(!unsafe { reovim_ts_parser_progress(payload.as_ptr(), fake_clock) });
        CLOCK.store(1_500, Ordering::Relaxed);
        assert!(unsafe { reovim_ts_parser_progress(payload.as_ptr(), fake_clock) });
        CLOCK.store(2_000, Ordering::Relaxed);
        assert!(unsafe { reovim_ts_parser_progress(payload.as_ptr(), fake_clock) });

        // Wrapping subtraction across u64::MAX.
        let wrap_payload = [u64::MAX - 9, 20];
        CLOCK.store(9, Ordering::Relaxed);
        assert!(!unsafe { reovim_ts_parser_progress(wrap_payload.as_ptr(), fake_clock) });
        CLOCK.store(10, Ordering::Relaxed);
        assert!(unsafe { reovim_ts_parser_progress(wrap_payload.as_ptr(), fake_clock) });
    }
}
