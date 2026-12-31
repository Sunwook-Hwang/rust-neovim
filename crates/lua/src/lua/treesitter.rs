//! Tree-sitter node userdata borrows its tree through the original Lua fenv.
use super::*;
pub(crate) use crate::ffi::treesitter::{
    BoundQueryMatch, BoundTsCursor, Edit, Input, LiveCapture, LiveNode, OwnedTsCursor,
    OwnedTsParser, OwnedTsQuery, OwnedTsTree, ParseOptions, ParseState, ParsedText, PredicateStep,
    TsLanguageRef, TsParser, TsQuery, TsQueryCursor, TsTree,
};
pub use crate::ffi::treesitter::{Capture, Logger, Node, Point, QueryMatch, Range};
use crate::ffi::treesitter::{ts_parser_parse, ts_parser_parse_with_options, ts_parser_set_logger};
use crate::lua::stack::LuaStack;
use core::{
    cell::Cell,
    ffi::CStr,
    sync::atomic::{AtomicI32, AtomicPtr, Ordering},
};
use reovim_base::text_scan::until_nul;
use std::rc::Rc;
use std::sync::Arc;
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

/// Allocates a Lua userdata storing `Box<T>` and attaches cached `meta`.
pub(super) fn push_ts_boxed<T>(lua: LuaStack, value: T, meta: TsMeta) {
    let _ = lua.push_copy_userdata(Box::into_raw(Box::new(value)));
    push_meta(lua, meta);
    lua.set_metatable(-2);
}

/// Lua-owned Tree-sitter parser pairing `OwnedTsParser` with its optional logger payload.
pub(super) struct LuaTsParser {
    parser: OwnedTsParser,
    logger: Option<Box<LoggerOptions>>,
    /// The text of a parse that stopped in the middle because its time was used up.
    halted: Cell<Option<ParsedText>>,
}

impl LuaTsParser {
    pub(super) fn new(parser: OwnedTsParser) -> Self {
        Self {
            parser,
            logger: None,
            halted: Cell::new(None),
        }
    }

    /// The next parse goes on where this one stopped, which is right for the same text only.
    fn give_up_parse_of_other_text(&self, text: Option<ParsedText>) {
        if self
            .halted
            .take()
            .is_some_and(|halted| text != Some(halted))
        {
            self.parser.reset();
        }
    }

    fn clear_logger(&mut self, lua: LuaStack) {
        if let Some(old) = self.logger.take() {
            self.parser.clear_logger();
            lua.unref_registry(-10000, old.reference);
        }
    }
}

/// Gives the logger of the parser at `index` the state to run in, and says which one it had.
fn set_logger_state(lua: LuaStack, index: i32, state: *mut State) -> *mut State {
    lua.with_boxed_ref::<LuaTsParser, _>(index, TsMeta::Parser.name(), |p| {
        p.logger.as_ref().map(|logger| logger.state.replace(state))
    })
    .flatten()
    .unwrap_or(ptr::null_mut())
}

/// Borrows the `TsParser` at `index` (raising Lua arg error if deleted or wrong type).
pub(super) fn with_parser<R>(lua: LuaStack, index: i32, f: impl FnOnce(&TsParser) -> R) -> R {
    with_parser_box(lua, index, |p| f(&p.parser))
}

fn with_parser_box<R>(lua: LuaStack, index: i32, f: impl FnOnce(&LuaTsParser) -> R) -> R {
    match lua.with_boxed_ref::<LuaTsParser, _>(index, TsMeta::Parser.name(), f) {
        Some(res) => res,
        None => {
            lua.arg_error(index, c"Parser has been deleted");
            unreachable!("arg_error never returns")
        }
    }
}

fn with_parser_box_mut<R>(lua: LuaStack, index: i32, f: impl FnOnce(&mut LuaTsParser) -> R) -> R {
    match lua.with_boxed_mut::<LuaTsParser, _>(index, TsMeta::Parser.name(), f) {
        Some(res) => res,
        None => {
            lua.arg_error(index, c"Parser has been deleted");
            unreachable!("arg_error never returns")
        }
    }
}

/// Borrows the `Arc<OwnedTsQuery>` at `index` (raising Lua arg error if deleted or wrong type).
pub(super) fn with_query_rc<R>(
    lua: LuaStack,
    index: i32,
    f: impl FnOnce(&Arc<OwnedTsQuery>) -> R,
) -> R {
    match lua.with_boxed_ref::<Arc<OwnedTsQuery>, _>(index, TsMeta::Query.name(), f) {
        Some(res) => res,
        None => {
            lua.arg_error(index, c"TSQuery expected");
            unreachable!("arg_error never returns")
        }
    }
}

/// Borrows the `TsQuery` at `index` (raising Lua arg error if deleted or wrong type).
pub(super) fn with_query<R>(lua: LuaStack, index: i32, f: impl FnOnce(&TsQuery) -> R) -> R {
    with_query_rc(lua, index, |q| f(q))
}

fn with_cursor<R>(lua: LuaStack, index: i32, f: impl FnOnce(&TsQueryCursor) -> R) -> R {
    match lua.with_boxed_ref::<BoundTsCursor, _>(index, TsMeta::QueryCursor.name(), |c| f(c)) {
        Some(res) => res,
        None => {
            lua.arg_error(index, c"TSQueryCursor expected");
            unreachable!("arg_error never returns")
        }
    }
}

fn with_cursor_mut<R>(lua: LuaStack, index: i32, f: impl FnOnce(&mut BoundTsCursor) -> R) -> R {
    match lua.with_boxed_mut::<BoundTsCursor, _>(index, TsMeta::QueryCursor.name(), f) {
        Some(res) => res,
        None => {
            lua.arg_error(index, c"TSQueryCursor expected");
            unreachable!("arg_error never returns")
        }
    }
}

/// Reads a `treesitter_node` userdata at `index` if present and non-null.
fn node_check_opt(lua: LuaStack<'_>, index: i32) -> Option<LiveNode<'_>> {
    if check_udata(lua, index, TsMeta::Node).is_null() {
        return None;
    }
    let raw = lua.read_copy_userdata::<Node>(index)?;
    // SAFETY: `check_udata` verified a `treesitter_node` userdata rooted on the Lua stack whose
    // `fenv` keeps its parent `treesitter_tree` alive for this C call.
    unsafe { LiveNode::from_raw(raw) }
}

/// Validates and reads a `treesitter_node` userdata at `index` (raising Lua arg error on mismatch).
fn node_check(lua: LuaStack<'_>, index: i32) -> LiveNode<'_> {
    node_check_opt(lua, index).expect("check_udata raises on invalid treesitter_node")
}

/// Pushes a raw Tree-sitter node userdata borrowing its parent tree via `index`'s Lua fenv.
fn push_raw_node(lua: LuaStack, node: Node, index: i32) {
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

/// Pushes a Tree-sitter node userdata borrowing its parent tree via `index`'s Lua fenv.
fn push_node(lua: LuaStack, node: Option<LiveNode<'_>>, index: i32) {
    debug_assert!(!(-20..=0).contains(&index));
    let Some(node) = node else {
        lua.push_nil();
        return;
    };
    push_raw_node(lua, node.into_raw(), index);
}

pub extern "C-unwind" fn reovim_ts_node_tostring(lua: LuaStack) -> i32 {
    let node = node_check(lua, 1);
    let kind = node.kind().to_bytes();
    let mut out = Vec::with_capacity(7 + kind.len());
    out.extend_from_slice(b"<node ");
    out.extend_from_slice(kind);
    out.push(b'>');
    lua.push_bytes(&out);
    1
}

pub extern "C-unwind" fn reovim_ts_node_eq(lua: LuaStack) -> i32 {
    let a = node_check(lua, 1);
    let b = node_check(lua, 2);
    lua.push_bool(a.eq_node(b));
    1
}

pub extern "C-unwind" fn reovim_ts_node_equal(lua: LuaStack) -> i32 {
    let a = node_check(lua, 1);
    let b = node_check(lua, 2);
    lua.push_bool(a.eq_node(b));
    1
}

pub extern "C-unwind" fn reovim_ts_node_id(lua: LuaStack) -> i32 {
    let n = node_check(lua, 1);
    lua.push_bytes(&n.id_addr().to_ne_bytes());
    1
}

pub extern "C-unwind" fn reovim_ts_node_range(lua: LuaStack) -> i32 {
    let n = node_check(lua, 1);
    let bytes = lua.get_top() >= 2 && lua.to_bool(2);
    let start = n.start_point();
    let end = n.end_point();
    lua.push_integer(start.row as isize);
    lua.push_integer(start.column as isize);
    if bytes {
        lua.push_integer(n.start_byte() as isize);
    }
    lua.push_integer(end.row as isize);
    lua.push_integer(end.column as isize);
    if bytes {
        lua.push_integer(n.end_byte() as isize);
        6
    } else {
        4
    }
}

pub extern "C-unwind" fn reovim_ts_node_start(lua: LuaStack) -> i32 {
    let n = node_check(lua, 1);
    let p = n.start_point();
    let byte = n.start_byte();
    lua.push_integer(p.row as isize);
    lua.push_integer(p.column as isize);
    lua.push_integer(byte as isize);
    3
}

pub extern "C-unwind" fn reovim_ts_node_end(lua: LuaStack) -> i32 {
    let n = node_check(lua, 1);
    let p = n.end_point();
    let byte = n.end_byte();
    lua.push_integer(p.row as isize);
    lua.push_integer(p.column as isize);
    lua.push_integer(byte as isize);
    3
}

pub extern "C-unwind" fn reovim_ts_node_field(lua: LuaStack) -> i32 {
    let n = node_check(lua, 1);
    let count = n.child_count();
    let name_cstr = lua.check_cstr(2);
    lua.create_table(0, 0);
    let mut output = 0;
    for i in 0..count {
        if let Some(field) = n.field_name_for_child(i)
            && name_cstr == field
        {
            push_node(lua, n.child(i), 1);
            output += 1;
            lua.raw_seti(-2, output);
        }
    }
    1
}

pub extern "C-unwind" fn reovim_ts_node_sexpr(lua: LuaStack) -> i32 {
    let n = node_check(lua, 1);
    if let Some(text) = n.sexpr() {
        lua.push_cstr(&text);
    } else {
        lua.push_cstr(c"");
    }
    1
}

pub extern "C-unwind" fn reovim_ts_node_child_with_descendant(lua: LuaStack) -> i32 {
    let n = node_check(lua, 1);
    let descendant = node_check(lua, 2);
    push_node(lua, n.child_with_descendant(descendant), 1);
    1
}

pub extern "C-unwind" fn reovim_ts_node_named_children(lua: LuaStack) -> i32 {
    let n = node_check(lua, 1);
    lua.create_table(0, 0);
    let mut output = 0;
    let count = n.child_count();
    for i in 0..count {
        if let Some(child) = n.child(i)
            && child.is_named()
        {
            push_node(lua, Some(child), 1);
            output += 1;
            lua.raw_seti(-2, output);
        }
    }
    1
}

pub extern "C-unwind" fn reovim_ts_node_root(lua: LuaStack) -> i32 {
    let n = node_check(lua, 1);
    push_node(lua, n.tree().root_node(), 1);
    1
}

pub extern "C-unwind" fn reovim_ts_node_tree(lua: LuaStack) -> i32 {
    node_check(lua, 1);
    lua.get_fenv(1);
    // Not index 2: that is an argument of the caller when there is one.
    lua.raw_geti(-1, 1);
    1
}

pub extern "C-unwind" fn reovim_ts_node_byte_length(lua: LuaStack) -> i32 {
    let n = node_check(lua, 1);
    let start = n.start_byte();
    let end = n.end_byte();
    lua.push_integer(end.wrapping_sub(start) as isize);
    1
}

pub extern "C-unwind" fn reovim_ts_node_next_child(lua: LuaStack) -> i32 {
    let Some(index) = lua.read_copy_userdata::<u32>(-10003) else {
        return 0;
    };
    let n = node_check(lua, -10004);
    if index >= n.child_count() {
        return 0;
    }
    push_node(lua, n.child(index), -10004);
    match n.field_name_for_child(index) {
        None => lua.push_nil(),
        Some(field) => lua.push_cstr(field),
    }
    lua.write_copy_userdata(-10003, index.wrapping_add(1));
    2
}

pub extern "C-unwind" fn reovim_ts_node_iter_children(lua: LuaStack) -> i32 {
    node_check(lua, 1);
    lua.push_copy_userdata(0u32);
    lua.push_value(1);
    lua.push_cclosure(reovim_ts_node_next_child, 2);
    1
}

pub extern "C-unwind" fn reovim_ts_has_ancestor(lua: LuaStack) -> i32 {
    let descendant = node_check(lua, 1);
    if lua.type_at(2) != TABLE {
        lua.push_bool(false);
        return 1;
    }
    let length = lua.obj_len(2) as i32;
    let mut current = descendant.tree().root_node();
    while let Some(n) = current {
        if n.id_addr() == descendant.id_addr() {
            break;
        }
        let bytes = n.kind().to_bytes();
        for i in 3..=length {
            lua.raw_geti(2, i);
            if lua.type_at(-1) == STRING && bytes == lua.bytes_at(-1) {
                lua.push_bool(true);
                return 1;
            }
            lua.pop(1);
        }
        current = n.child_with_descendant(descendant);
    }
    lua.push_bool(false);
    1
}

pub extern "C-unwind" fn reovim_ts_node_child_count(lua: LuaStack) -> i32 {
    let n = node_check(lua, 1);
    lua.push_integer(n.child_count() as isize);
    1
}

pub extern "C-unwind" fn reovim_ts_node_named_child_count(lua: LuaStack) -> i32 {
    let n = node_check(lua, 1);
    lua.push_integer(n.named_child_count() as isize);
    1
}

pub extern "C-unwind" fn reovim_ts_node_symbol(lua: LuaStack) -> i32 {
    let n = node_check(lua, 1);
    lua.push_integer(n.symbol() as isize);
    1
}

pub extern "C-unwind" fn reovim_ts_node_type(lua: LuaStack) -> i32 {
    let n = node_check(lua, 1);
    lua.push_cstr(n.kind());
    1
}

pub extern "C-unwind" fn reovim_ts_node_named(lua: LuaStack) -> i32 {
    let n = node_check(lua, 1);
    lua.push_bool(n.is_named());
    1
}

pub extern "C-unwind" fn reovim_ts_node_missing(lua: LuaStack) -> i32 {
    let n = node_check(lua, 1);
    lua.push_bool(n.is_missing());
    1
}

pub extern "C-unwind" fn reovim_ts_node_extra(lua: LuaStack) -> i32 {
    let n = node_check(lua, 1);
    lua.push_bool(n.is_extra());
    1
}

pub extern "C-unwind" fn reovim_ts_node_has_changes(lua: LuaStack) -> i32 {
    let n = node_check(lua, 1);
    lua.push_bool(n.has_changes());
    1
}

pub extern "C-unwind" fn reovim_ts_node_has_error(lua: LuaStack) -> i32 {
    let n = node_check(lua, 1);
    lua.push_bool(n.has_error());
    1
}

pub extern "C-unwind" fn reovim_ts_node_child(lua: LuaStack) -> i32 {
    let n = node_check(lua, 1);
    let i = lua.to_integer(2) as u32;
    push_node(lua, n.child(i), 1);
    1
}

pub extern "C-unwind" fn reovim_ts_node_named_child(lua: LuaStack) -> i32 {
    let n = node_check(lua, 1);
    let i = lua.to_integer(2) as u32;
    push_node(lua, n.named_child(i), 1);
    1
}

pub extern "C-unwind" fn reovim_ts_node_parent(lua: LuaStack) -> i32 {
    let n = node_check(lua, 1);
    push_node(lua, n.parent(), 1);
    1
}

pub extern "C-unwind" fn reovim_ts_node_next_sibling(lua: LuaStack) -> i32 {
    let n = node_check(lua, 1);
    push_node(lua, n.next_sibling(), 1);
    1
}

pub extern "C-unwind" fn reovim_ts_node_prev_sibling(lua: LuaStack) -> i32 {
    let n = node_check(lua, 1);
    push_node(lua, n.prev_sibling(), 1);
    1
}

pub extern "C-unwind" fn reovim_ts_node_next_named_sibling(lua: LuaStack) -> i32 {
    let n = node_check(lua, 1);
    push_node(lua, n.next_named_sibling(), 1);
    1
}

pub extern "C-unwind" fn reovim_ts_node_prev_named_sibling(lua: LuaStack) -> i32 {
    let n = node_check(lua, 1);
    push_node(lua, n.prev_named_sibling(), 1);
    1
}

pub extern "C-unwind" fn reovim_ts_node_descendant_for_range(lua: LuaStack) -> i32 {
    let n = node_check(lua, 1);
    let start = Point {
        row: lua.to_integer(2) as u32,
        column: lua.to_integer(3) as u32,
    };
    let end = Point {
        row: lua.to_integer(4) as u32,
        column: lua.to_integer(5) as u32,
    };
    push_node(lua, n.descendant_for_point_range(start, end), 1);
    1
}

pub extern "C-unwind" fn reovim_ts_node_named_descendant_for_range(lua: LuaStack) -> i32 {
    let n = node_check(lua, 1);
    let start = Point {
        row: lua.to_integer(2) as u32,
        column: lua.to_integer(3) as u32,
    };
    let end = Point {
        row: lua.to_integer(4) as u32,
        column: lua.to_integer(5) as u32,
    };
    push_node(lua, n.named_descendant_for_point_range(start, end), 1);
    1
}

/// Pushes a boxed `Rc<OwnedTsTree>` userdata onto `lua` (or `nil` if `tree` is empty).
pub(super) fn reovim_ts_push_tree(lua: LuaStack, tree: OwnedTsTree) {
    if tree.is_null() {
        lua.push_nil();
        return;
    }
    push_ts_boxed(lua, Rc::new(tree), TsMeta::Tree);
}

/// Borrows the live `Rc<OwnedTsTree>` and `&TsTree` stored in userdata `index`.
pub(super) fn with_tree_rc_opt<R>(
    lua: LuaStack,
    index: i32,
    f: impl FnOnce(&Rc<OwnedTsTree>, &TsTree) -> R,
) -> Option<R> {
    lua.with_boxed_ref::<Rc<OwnedTsTree>, _>(index, TsMeta::Tree.name(), |t| {
        t.as_tree().map(|tree| f(t, tree))
    })
    .flatten()
}

/// Borrows the live `TsTree` stored in userdata `index`, returning `None` if already finalized.
pub(super) fn with_tree_opt<R>(
    lua: LuaStack,
    index: i32,
    f: impl FnOnce(&TsTree) -> R,
) -> Option<R> {
    with_tree_rc_opt(lua, index, |_, tree| f(tree))
}

pub extern "C-unwind" fn reovim_ts_tree_copy(lua: LuaStack) -> i32 {
    let copy = with_tree_opt(lua, 1, TsTree::copy).unwrap_or_else(OwnedTsTree::empty);
    reovim_ts_push_tree(lua, copy);
    1
}

pub extern "C-unwind" fn reovim_ts_tree_gc(lua: LuaStack) -> i32 {
    if let Some(tree) = lua.take_boxed::<Rc<OwnedTsTree>>(1, TsMeta::Tree.name())
        && let Ok(owned) = Rc::try_unwrap(*tree)
    {
        retired::reaper_delete_tree(owned);
    }
    0
}

pub extern "C-unwind" fn reovim_ts_tree_tostring(lua: LuaStack) -> i32 {
    lua.push_cstr(c"<tree>");
    1
}

pub extern "C-unwind" fn reovim_ts_tree_root(lua: LuaStack) -> i32 {
    let root = with_tree_opt(lua, 1, |t| t.root_node().map(LiveNode::into_raw))
        .flatten()
        .unwrap_or(Node {
            context: [0; 4],
            id: ptr::null(),
            tree: ptr::null(),
        });
    lua.push_copy_userdata(root);
    push_meta(lua, TsMeta::Node);
    lua.set_metatable(-2);
    lua.create_table(1, 0);
    lua.push_value(1);
    lua.raw_seti(-2, 1);
    lua.pop_fenv(-2);
    1
}

pub extern "C-unwind" fn reovim_ts_tree_edit(lua: LuaStack) -> i32 {
    if lua.get_top() < 10 {
        // nvim gives this one without the place of the caller.
        lua.push_cstr(c"not enough args to tree:edit()");
        return lua.rethrow_error();
    }
    let _ = check_udata(lua, 1, TsMeta::Tree);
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
    let new_tree = with_tree_opt(lua, 1, |t| {
        let copy = t.copy();
        if let Some(c) = copy.as_tree() {
            c.edit(&edit);
        }
        copy
    })
    .unwrap_or_else(OwnedTsTree::empty);
    reovim_ts_push_tree(lua, new_tree);
    1
}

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

pub extern "C-unwind" fn reovim_ts_tree_get_ranges(lua: LuaStack) -> i32 {
    let bytes = lua.get_top() >= 2 && lua.to_bool(2);
    let ranges = with_tree_opt(lua, 1, TsTree::included_ranges);
    push_ranges(lua, ranges.as_deref().unwrap_or(&[]), bytes);
    1
}

pub extern "C-unwind" fn reovim_ts_parser_tostring(lua: LuaStack) -> i32 {
    lua.push_cstr(c"<parser>");
    1
}

pub extern "C-unwind" fn reovim_ts_parser_reset(lua: LuaStack) -> i32 {
    with_parser(lua, 1, TsParser::reset);
    0
}

pub extern "C-unwind" fn reovim_ts_parser_get_ranges(lua: LuaStack) -> i32 {
    let bytes = lua.get_top() >= 2 && lua.to_bool(2);
    with_parser(lua, 1, |p| {
        push_ranges(lua, p.included_ranges(), bytes);
    });
    1
}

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

pub(super) fn range_from_lua(lua: LuaStack) -> Range {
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
        Range {
            start: node.start_point(),
            end: node.end_point(),
            start_byte: node.start_byte(),
            end_byte: node.end_byte(),
        }
    } else {
        range_error(lua);
    }
}

pub extern "C-unwind" fn reovim_ts_parser_set_ranges(lua: LuaStack) -> i32 {
    if lua.get_top() < 2 {
        lua.raise_error("not enough args to parser:set_included_ranges()");
    }
    let _ = lua.check_udata(1, TsMeta::Parser.name());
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
    with_parser(lua, 1, |p| {
        let _ = p.set_included_ranges(&ranges);
    });
    0
}

#[repr(C)]
struct LoggerOptions {
    reference: i32,
    /// The state that parses now, null between two parses. Not the one that set the logger: that can
    /// be a coroutine, which the garbage collector frees while the parser lives on.
    state: Cell<*mut State>,
    lex: bool,
    parse: bool,
}

/// # Safety
/// Parser logger owns a valid Native options payload and active Lua state.
pub unsafe extern "C-unwind" fn reovim_ts_logger_callback(
    payload: *mut c_void,
    kind: i32,
    text: *const u8,
) {
    // SAFETY: `payload` is a live `LoggerOptions` owned by `LuaTsParser` and `text` is a NUL-terminated C string.
    let (lua, reference, msg_bytes) = unsafe {
        let options = &*payload.cast::<LoggerOptions>();
        let state = options.state.get();
        if state.is_null() || (!options.lex && kind == 1) || (!options.parse && kind == 0) {
            return;
        }
        let msg = if text.is_null() {
            &[][..]
        } else {
            CStr::from_ptr(text.cast()).to_bytes()
        };
        (LuaStack::from_raw(state), options.reference, msg)
    };
    lua.raw_geti(-10000, reference);
    lua.push_cstr(if kind == 0 { c"parse" } else { c"lex" });
    lua.push_bytes(msg_bytes);
    if lua.pcall(2, 0, 0) != 0 {
        lua.raise_error("treesitter logger callback failed");
    }
}

pub extern "C-unwind" fn reovim_ts_parser_gc(lua: LuaStack) -> i32 {
    if let Some(mut parser) = lua.take_boxed::<LuaTsParser>(1, TsMeta::Parser.name()) {
        parser.clear_logger(lua);
    }
    0
}

pub extern "C-unwind" fn reovim_ts_parser_set_logger(lua: LuaStack) -> i32 {
    with_parser(lua, 1, |_| ());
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
    let lex = lua.to_bool(2);
    let parse = lua.to_bool(3);
    with_parser_box_mut(lua, 1, |p| {
        p.clear_logger(lua);
        let options = Box::new(LoggerOptions {
            reference,
            state: Cell::new(ptr::null_mut()),
            lex,
            parse,
        });
        let payload = ptr::from_ref(options.as_ref()).cast_mut().cast();
        p.logger = Some(options);
        // SAFETY: `p.logger` owns the boxed `LoggerOptions` at `payload` until cleared or dropped.
        unsafe {
            ts_parser_set_logger(
                &p.parser,
                Logger {
                    payload,
                    callback: Some(reovim_ts_logger_callback),
                },
            );
        }
    });
    0
}

pub extern "C-unwind" fn reovim_ts_parser_get_logger(lua: LuaStack) -> i32 {
    let reference = match lua.with_boxed_ref::<LuaTsParser, _>(1, TsMeta::Parser.name(), |p| {
        p.logger.as_ref().map(|opts| opts.reference)
    }) {
        Some(reference) => reference,
        None => {
            lua.arg_error(1, c"Parser has been deleted");
            unreachable!("arg_error never returns")
        }
    };
    match reference {
        Some(reference) => lua.raw_geti(-10000, reference),
        None => lua.push_nil(),
    }
    1
}

pub extern "C-unwind" fn reovim_ts_query_gc(lua: LuaStack) -> i32 {
    if let Some(q) = lua.take_boxed::<Arc<OwnedTsQuery>>(1, TsMeta::Query.name()) {
        highlight::purge_ts_hl_cache_query(q.as_addr());
    }
    0
}

pub extern "C-unwind" fn reovim_ts_query_tostring(lua: LuaStack) -> i32 {
    lua.push_cstr(c"<query>");
    1
}

pub extern "C-unwind" fn reovim_ts_query_disable_capture(lua: LuaStack) -> i32 {
    with_query(lua, 1, |_| ());
    let name = lua.check_lstring(2);
    with_query(lua, 1, |q| {
        // First: the change waits for the workers that use the query.
        highlight::purge_ts_hl_cache_query(q.as_addr());
        q.disable_capture(name);
    });
    0
}

pub extern "C-unwind" fn reovim_ts_query_disable_pattern(lua: LuaStack) -> i32 {
    with_query(lua, 1, |_| ());
    let index = lua.check_integer(2) as u32;
    with_query(lua, 1, |q| {
        // First: the change waits for the workers that use the query.
        highlight::purge_ts_hl_cache_query(q.as_addr());
        q.disable_pattern(index.wrapping_sub(1));
    });
    0
}

pub extern "C-unwind" fn reovim_ts_querycursor_gc(lua: LuaStack) -> i32 {
    drop(lua.take_boxed::<BoundTsCursor>(1, TsMeta::QueryCursor.name()));
    0
}

pub extern "C-unwind" fn reovim_ts_querycursor_remove_match(lua: LuaStack) -> i32 {
    with_cursor(lua, 1, |_| ());
    let id = lua.check_integer(2) as u32;
    with_cursor_mut(lua, 1, |c| c.remove_match(id));
    0
}

pub extern "C-unwind" fn reovim_ts_querymatch_gc(lua: LuaStack) -> i32 {
    drop(lua.take_boxed::<BoundQueryMatch>(1, TsMeta::QueryMatch.name()));
    0
}

pub extern "C-unwind" fn reovim_ts_querymatch_info(lua: LuaStack) -> i32 {
    let Some((id, pattern)) =
        lua.with_boxed_ref::<BoundQueryMatch, _>(1, TsMeta::QueryMatch.name(), |m| {
            (m.id, m.pattern)
        })
    else {
        return lua.arg_error(1, c"expected treesitter_querymatch");
    };
    lua.push_integer(id as isize);
    lua.push_integer(pattern as isize + 1);
    2
}

pub extern "C-unwind" fn reovim_ts_querymatch_captures(lua: LuaStack) -> i32 {
    let Some(()) = lua.with_boxed_ref::<BoundQueryMatch, _>(1, TsMeta::QueryMatch.name(), |m| {
        let captures = m.captures();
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
                push_raw_node(lua, capture.node, 1);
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
    }) else {
        return lua.arg_error(1, c"expected treesitter_querymatch");
    };
    1
}

/// Pushes a Tree-sitter `BoundQueryMatch` userdata borrowing its parent tree via `index`'s Lua fenv.
fn push_querymatch(lua: LuaStack, matched: BoundQueryMatch, index: i32) {
    push_ts_boxed(lua, matched, TsMeta::QueryMatch);
    lua.copy_fenv(index, -2);
}

pub extern "C-unwind" fn reovim_ts_querycursor_next_capture(lua: LuaStack) -> i32 {
    let Some((cap_index, node, matched)) =
        with_cursor_mut(lua, 1, BoundTsCursor::next_capture_owned)
    else {
        return 0;
    };
    lua.push_integer(cap_index.wrapping_add(1) as isize);
    push_raw_node(lua, node, 1);
    push_querymatch(lua, matched, 1);
    3
}

pub extern "C-unwind" fn reovim_ts_querycursor_next_match(lua: LuaStack) -> i32 {
    let Some(matched) = with_cursor_mut(lua, 1, BoundTsCursor::next_match_owned) else {
        return 0;
    };
    push_querymatch(lua, matched, 1);
    1
}

pub extern "C-unwind" fn reovim_ts_query_inspect(lua: LuaStack) -> i32 {
    with_query(lua, 1, |q| {
        lua.create_table(0, 2);
        let patterns = q.pattern_count();
        lua.create_table(patterns as i32, 1);
        for i in 0..patterns {
            let steps = q.predicates_for_pattern(i);
            if steps.is_empty() {
                continue;
            }
            lua.create_table(steps.len() as i32 / 4, 1);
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
                        lua.push_bytes(q.string_value(step.value));
                    }
                    1 => {
                        lua.push_integer(step.value.wrapping_add(1) as isize);
                    }
                    _ => std::process::abort(),
                }
                lua.raw_seti(-2, nextitem);
                nextitem += 1;
            }
            lua.pop(1);
            lua.raw_seti(-2, i as i32 + 1);
        }
        lua.set_field(-2, c"patterns");
        let captures = q.capture_count();
        lua.create_table(captures as i32, 0);
        for i in 0..captures {
            lua.push_bytes(q.capture_name(i));
            lua.raw_seti(-2, i as i32 + 1);
        }
        lua.set_field(-2, c"captures");
    });
    1
}

#[allow(unused_imports)]
pub(crate) use crate::ffi::treesitter::{parser_progress, reovim_ts_input_chunk};

pub extern "C-unwind" fn reovim_ts_parser_parse(lua: LuaStack) -> i32 {
    with_parser(lua, 1, |_| ());
    let has_old_tree = lua.type_at(2) != NIL;
    if has_old_tree {
        let _ = check_udata(lua, 2, TsMeta::Tree);
    }
    let source_type = lua.type_at(3);
    let buffer = match source_type {
        STRING => None,
        NUMBER => {
            let number = lua.to_integer(3) as i32;
            let buf = crate::api::helpers::find_buffer(number);
            if buf.is_null() {
                let message = std::ffi::CString::new(format!("invalid buffer handle: {number}"))
                    .expect("decimal number cannot contain NUL");
                return lua.arg_error(3, &message);
            }
            Some((number, buf))
        }
        _ => return lua.arg_error(3, c"expected either string or buffer handle"),
    };
    let text = buffer
        .and_then(|(_, buf)| reovim_base::typed_refs::LiveBuffer::from_raw(buf))
        .map(ParsedText::now);
    let bytes = lua.get_top() >= 4 && lua.to_bool(4);
    let timeout = (lua.type_at(5) != NIL).then(|| lua.to_integer(5) as u64);

    let run_parse = |p: &TsParser, old_tree: Option<&TsTree>| -> OwnedTsTree {
        match buffer {
            None => p.parse_string(old_tree, lua.bytes_at(3)),
            Some((_, buf_ptr)) => {
                let input = Input {
                    payload: buf_ptr,
                    read: retired::input_cb,
                    encoding: 0,
                    decode: None,
                };
                let t0 = crate::key_trace::enter_stage();
                // SAFETY: `buf_ptr` is a validated live buffer on the main thread; `payload`
                // stays alive on the stack for the duration of `ts_parser_parse_with_options`.
                let tree = OwnedTsTree::from_option(unsafe {
                    if let Some(timeout) = timeout {
                        let mut payload = [crate::os_time::reovim_os_hrtime(), timeout];
                        let options = ParseOptions {
                            payload: payload.as_mut_ptr().cast(),
                            progress: parser_progress,
                        };
                        ts_parser_parse_with_options(p, old_tree, input, options)
                    } else {
                        ts_parser_parse(p, old_tree, input)
                    }
                });
                crate::key_trace::record_ts_parse(t0);
                tree
            }
        }
    };

    let outer_state = set_logger_state(lua, 1, lua.as_ptr());
    let (owned_tree, changed, old_is_none, unset_lang) = with_parser_box(lua, 1, |parser| {
        let p: &TsParser = &parser.parser;
        parser.give_up_parse_of_other_text(text);
        let finish = |old_tree: Option<&TsTree>| {
            let new_text = text.map(|text| text.in_place_of(old_tree));
            let old_tree = old_tree.filter(|old| text.is_none_or(|text| old.describes(text)));
            // A parser with a logger tells what it does.
            let region = buffer
                .filter(|_| old_tree.is_none() && parser.logger.is_none())
                .zip(new_text)
                .zip(p.language())
                .map(|(((number, _), text), language)| (number, text, language))
                .filter(|&(_, text, _)| regions::is_kept(text, p.included_ranges()));
            let known = region.and_then(|(number, text, language)| {
                regions::known_tree(number, text, language, p.included_ranges())
            });
            if let Some(known) = known {
                let ranges = known.as_tree().map(TsTree::included_ranges);
                return (known, ranges, true, false);
            }
            let owned_tree = run_parse(p, old_tree).describing(new_text);
            let Some(new_ref) = owned_tree.as_tree() else {
                let unset = p.language().is_none();
                parser.halted.set(text);
                return (owned_tree, None, old_tree.is_none(), unset);
            };
            let changed = match old_tree {
                None => new_ref.included_ranges(),
                Some(old) => old.changed_ranges(new_ref),
            };
            // No range is reported where two nodes of one kind became one, or one became two.
            let is_same = old_tree.is_some_and(|old| {
                changed.is_empty() && owned_tree.descendant_count() == old.descendant_count()
            });
            if let Some((number, text, language)) = region {
                regions::keep_tree(number, text, language, p.included_ranges(), new_ref.copy());
            } else if !is_same && let Some((bufnr, _)) = buffer {
                highlight::drop_ts_hl_cache_tree(bufnr, p.included_ranges());
            }
            (owned_tree, Some(changed), old_tree.is_none(), false)
        };
        if has_old_tree {
            with_tree_opt(lua, 2, |old| finish(Some(old))).unwrap_or_else(|| finish(None))
        } else {
            finish(None)
        }
    });
    set_logger_state(lua, 1, outer_state);

    if owned_tree.is_null() {
        if unset_lang {
            lua.raise_error("Language was unset, or has an incompatible ABI.");
        }
        return 0;
    }
    let fresh_gc_kib = if old_is_none {
        large_tree_gc_step_kib(owned_tree.descendant_count())
    } else {
        None
    };
    reovim_ts_push_tree(lua, owned_tree);
    push_ranges(lua, changed.as_deref().unwrap_or(&[]), bytes);
    drop(changed);
    if let Some(kib) = fresh_gc_kib {
        lua.gc_step(kib);
    }
    2
}

/// Bytes of `heap` per visible node of a parsed tree (about 116 measured on the 60k-line Lua
/// file, rounded down).
const TREE_BYTES_PER_NODE: u32 = 112;
/// About 10,000 lines of code.
const LARGE_TREE_MIN_NODES: u32 = 100_000;

/// Upper bound of the GC step debt in KiB. `LUA_GCSTEP` stops early when a cycle ends.
const GC_STEP_MAX_KIB: u32 = 64 * 1024;

/// LuaJIT sees a tree as an 8-byte userdata, so a dead 60k-line tree (~67 MiB) waits for a GC
/// cycle that the small Lua heap reaches only every few opens. After a fresh parse of a large
/// tree, pay a GC debt sized like the tree so the dead ones finalize before the next open.
/// Incremental parses (`old_tree` set) share nodes and are skipped. The new tree and the
/// arguments are on the stack, so finalizers that run here cannot free them.
/// Pure Safe Rust GC debt calculation in KiB for a newly parsed tree.
pub(super) const fn large_tree_gc_step_kib(nodes: u32) -> Option<i32> {
    if nodes < LARGE_TREE_MIN_NODES {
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
    with_query(lua, 2, |_| ());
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
    let Some(mut cursor) = BoundTsCursor::new() else {
        lua.raise_error("failed to allocate query cursor");
    };
    let _ = cursor.set_point_range(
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
        cursor.set_max_start_depth(depth);
    }
    if let Some(limit) = match_limit {
        cursor.set_match_limit(limit);
    }
    let query_rc = with_query_rc(lua, 2, Arc::clone);
    lua.get_fenv(1);
    lua.raw_geti(-1, 1);
    let tree_rc = lua
        .with_boxed_ref::<Rc<OwnedTsTree>, _>(-1, TsMeta::Tree.name(), Rc::clone)
        .expect("live treesitter_node has live tree in fenv[1]");
    lua.pop(2);
    cursor.exec(query_rc, tree_rc, node);
    push_ts_boxed(lua, cursor, TsMeta::QueryCursor);
    lua.copy_fenv(1, -2);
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

    // The lines are looked for in a C string, so an error behind a NUL is behind all of them.
    let lines = until_nul(source);
    let mut line_start = 0usize;
    let mut row = 0i32;
    let mut error_line: Option<&[u8]> = None;
    let target_offset = error_offset.max(0) as usize;
    while line_start <= lines.len() {
        let rest = &lines[line_start..];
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
    out.truncate(super::executor::retired::IOSIZE - 1);
    out
}

#[path = "treesitter_language.rs"]
pub(crate) mod language;

#[path = "treesitter_async.rs"]
pub(crate) mod async_parse;
#[path = "treesitter_highlight.rs"]
pub(crate) mod highlight;
#[path = "treesitter_regions.rs"]
mod regions;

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
        assert_eq!(large_tree_gc_step_kib(LARGE_TREE_MIN_NODES - 1), None);
        let at_threshold = large_tree_gc_step_kib(LARGE_TREE_MIN_NODES);
        assert!(at_threshold.is_some_and(|kib| kib > 0));
        assert_eq!(
            large_tree_gc_step_kib(u32::MAX),
            Some(GC_STEP_MAX_KIB as i32)
        );
    }
}
