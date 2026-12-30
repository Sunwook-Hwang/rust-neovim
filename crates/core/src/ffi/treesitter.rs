//! Centralized `Tree-sitter` external C bindings and typed RAII handles.

use crate::storage::text_view::BufferSnapshot;
use core::{
    cell::{Cell, UnsafeCell},
    ffi::{CStr, c_void},
    marker::{PhantomData, PhantomPinned},
    ops::Deref,
    ptr::{self, NonNull},
};
use reovim_base::{
    SyncCell,
    c_memory::{CArray, CText},
    cstr_arg::CStrArg,
};
use std::{
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    thread::{self, ThreadId},
};

#[repr(C)]
#[derive(Clone, Copy, PartialEq)]
pub struct Node {
    pub context: [u32; 4],
    pub id: *const c_void,
    pub tree: *const c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Point {
    pub row: u32,
    pub column: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Range {
    pub start: Point,
    pub end: Point,
    pub start_byte: u32,
    pub end_byte: u32,
}

#[repr(C)]
pub struct Edit {
    pub start_byte: u32,
    pub old_end_byte: u32,
    pub new_end_byte: u32,
    pub start: Point,
    pub old_end: Point,
    pub new_end: Point,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Logger {
    pub payload: *mut c_void,
    pub callback: Option<unsafe extern "C-unwind" fn(*mut c_void, i32, *const u8)>,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq)]
pub struct Capture {
    pub node: Node,
    pub index: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct QueryMatch {
    pub id: u32,
    pub pattern: u16,
    pub count: u16,
    pub captures: *const Capture,
}

impl QueryMatch {
    pub const fn empty() -> Self {
        Self {
            id: 0,
            pattern: 0,
            count: 0,
            captures: ptr::null(),
        }
    }
}

#[repr(C)]
pub struct PredicateStep {
    pub kind: i32,
    pub value: u32,
}

#[repr(C)]
pub struct Input {
    pub payload: *mut c_void,
    pub read: unsafe extern "C" fn(*mut c_void, u32, Point, *mut u32) -> *const u8,
    pub encoding: i32,
    pub decode: Option<unsafe extern "C" fn(*const u8, u32, *mut i32) -> u32>,
}

#[repr(C)]
pub struct ParseState {
    pub payload: *mut c_void,
    pub offset: u32,
    pub error: bool,
}

#[repr(C)]
pub struct ParseOptions {
    pub payload: *mut c_void,
    pub progress: unsafe extern "C" fn(*mut ParseState) -> bool,
}

#[repr(C)]
pub struct Metadata {
    pub major: u8,
    pub minor: u8,
    pub patch: u8,
}

/// Opaque Tree-sitter `TSLanguage` table (static lifetime, immutable, so for all threads).
#[repr(C)]
pub struct TsLanguage {
    _data: [u8; 0],
    _marker: PhantomData<PhantomPinned>,
}

/// `TSParser` of C.
#[repr(C)]
pub struct CParser {
    _data: UnsafeCell<[u8; 0]>,
    _marker: PhantomData<(*mut u8, PhantomPinned)>,
}

/// `TSTree` of C.
#[repr(C)]
pub struct CTree {
    _data: UnsafeCell<[u8; 0]>,
    _marker: PhantomData<(*mut u8, PhantomPinned)>,
}

/// `TSQuery` of C.
#[repr(C)]
pub struct CQuery {
    _data: UnsafeCell<[u8; 0]>,
    _marker: PhantomData<(*mut u8, PhantomPinned)>,
}

/// `TSQueryCursor` of C.
#[repr(C)]
pub struct CCursor {
    _data: UnsafeCell<[u8; 0]>,
    _marker: PhantomData<(*mut u8, PhantomPinned)>,
}

/// Private linear (non-`Copy`) raw handle returned by Tree-sitter constructors and consumed by
/// value on drop so `ts_*_delete` can be declared `safe fn` honestly.
#[repr(transparent)]
pub struct RawHandle<T>(NonNull<T>);

/// Safe linear destructor for opaque Tree-sitter objects.
pub trait TsDelete: Sized {
    fn delete(raw: RawHandle<Self>);
}

impl TsDelete for CParser {
    #[inline]
    fn delete(raw: RawHandle<Self>) {
        ts_parser_delete(raw);
    }
}

impl TsDelete for CTree {
    #[inline]
    fn delete(raw: RawHandle<Self>) {
        ts_tree_delete(raw);
    }
}

impl TsDelete for CQuery {
    #[inline]
    fn delete(raw: RawHandle<Self>) {
        ts_query_delete(raw);
    }
}

impl TsDelete for CCursor {
    #[inline]
    fn delete(raw: RawHandle<Self>) {
        ts_query_cursor_delete(raw);
    }
}

/// The one owner of an object that Tree-sitter made; dropping it deletes the object.
pub struct OwnedHandle<T: TsDelete>(NonNull<T>);

// SAFETY: for each of the four objects the owner has the only address of it that is used, so it is in one
// thread at a time, and C keeps nothing about threads: `lib/src` has no variable outside of its objects.
// - `CTree`: its parts are shared with its copies. Nobody writes to a part that has two owners, and their
//   count is atomic.
// - `CParser`: its lexer, stack, pool and the state of the scanner are its own. It reads its input and calls
//   the progress callback during a parse only. For its logger see `ts_parser_set_logger`.
// - `CQuery`: tables that `ts_query_new` made.
// - `CCursor`: while it runs it is in an `Execution`, which stays in its thread. Outside of one it has old
//   addresses of a query and a tree, which the next `ts_query_cursor_exec` replaces unread.
unsafe impl<T: TsDelete> Send for OwnedHandle<T> {}

impl<T: TsDelete> OwnedHandle<T> {
    #[inline]
    const fn owning(raw: RawHandle<T>) -> Self {
        Self(raw.0)
    }

    #[inline]
    const fn live(&self) -> Live<'_, T> {
        Live(self.0, PhantomData)
    }
}

impl<T: TsDelete> Drop for OwnedHandle<T> {
    fn drop(&mut self) {
        T::delete(RawHandle(self.0));
    }
}

/// The address of an object of Tree-sitter whose owner is borrowed for `'t`.
#[repr(transparent)]
pub struct Live<'t, T>(NonNull<T>, PhantomData<&'t T>);

impl<T> Clone for Live<'_, T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Live<'_, T> {}

/// A parser with its owner.
pub struct TsParser(OwnedHandle<CParser>);

/// A query with its owner.
pub struct TsQuery(OwnedHandle<CQuery>, QueryUse);

// SAFETY: C writes to a query in `ts_query_disable_pattern` and `ts_query_disable_capture` only, both called by
// `TsQuery::change`. What they write is read by a running cursor only, and `change` runs in the thread that made
// the query and while no cursor of another thread runs on it (`QueryUse`). All else is as `ts_query_new` left it.
unsafe impl Sync for TsQuery {}

/// Where cursors run on a query.
struct QueryUse {
    owner: ThreadId,
    /// How many run in other threads than that of the owner.
    elsewhere: Mutex<u32>,
    is_free: Condvar,
}

impl QueryUse {
    fn new() -> Self {
        Self {
            owner: thread::current().id(),
            elsewhere: Mutex::new(0),
            is_free: Condvar::new(),
        }
    }

    fn elsewhere(&self) -> MutexGuard<'_, u32> {
        self.elsewhere
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

/// A query that a cursor of this thread runs on.
struct QueryInUse {
    query: Arc<TsQuery>,
    is_elsewhere: bool,
}

impl QueryInUse {
    fn new(query: Arc<TsQuery>) -> Self {
        let is_elsewhere = thread::current().id() != query.1.owner;
        if is_elsewhere {
            *query.1.elsewhere() += 1;
        }
        Self {
            query,
            is_elsewhere,
        }
    }
}

impl Drop for QueryInUse {
    fn drop(&mut self) {
        if self.is_elsewhere {
            *self.query.1.elsewhere() -= 1;
            self.query.1.is_free.notify_all();
        }
    }
}

/// A query cursor with its owner.
pub struct TsQueryCursor(OwnedHandle<CCursor>);

pub type OwnedTsParser = TsParser;
pub type OwnedTsQuery = TsQuery;
pub type OwnedTsCursor = TsQueryCursor;

/// Non-null Tree-sitter `TSNode` borrowing a live [`TsTree`] for `'t`.
///
/// Safe code cannot construct a `LiveNode<'t>` directly; every instance comes from a live
/// `&'t TsTree` or an audited FFI/Lua userdata boundary, so all `ts_node_*` queries are sound.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct LiveNode<'t>(Node, PhantomData<&'t TsTree>);

/// `TSTree *` that is alive for `'t`: the tree that a node belongs to.
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct NodeTree<'t>(NonNull<CTree>, PhantomData<&'t TsTree>);

/// `TSTree *` that is alive for `'t` and gave no node away: only [`TsTree::without_nodes`] makes one.
#[repr(transparent)]
struct NodelessTree<'t>(NonNull<CTree>, PhantomData<&'t TsTree>);

/// Capture entry whose node is a valid [`LiveNode<'t>`]; layout-identical to [`Capture`].
#[repr(C)]
#[derive(Clone, Copy)]
pub struct LiveCapture<'t> {
    pub node: LiveNode<'t>,
    pub index: u32,
}

const _: () = assert!(core::mem::size_of::<LiveNode<'_>>() == core::mem::size_of::<Node>());
const _: () = assert!(core::mem::size_of::<LiveCapture<'_>>() == core::mem::size_of::<Capture>());
const _: () = assert!(core::mem::align_of::<LiveCapture<'_>>() == core::mem::align_of::<Capture>());

#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C-unwind" {
    safe fn ts_language_abi_version(language: &TsLanguage) -> u32;
    safe fn ts_language_field_count(language: &TsLanguage) -> u32;
    safe fn ts_language_field_name_for_id(
        language: &TsLanguage,
        id: u16,
    ) -> Option<CStrArg<'static>>;
    safe fn ts_language_is_wasm(language: &TsLanguage) -> bool;
    safe fn ts_language_metadata(language: &TsLanguage) -> Option<&'static Metadata>;
    safe fn ts_language_state_count(language: &TsLanguage) -> u32;
    safe fn ts_language_subtypes<'p, 's>(
        language: Paired<'s, &'static TsLanguage>,
        symbol: Paired<'s, u16>,
        count: Paired<'p, &'p mut u32>,
    ) -> Paired<'p, Option<Lent<'static, u16>>>;
    safe fn ts_language_supertypes<'p>(
        language: &'static TsLanguage,
        count: Paired<'p, &'p mut u32>,
    ) -> Paired<'p, Option<Lent<'static, u16>>>;
    safe fn ts_language_symbol_count(language: &TsLanguage) -> u32;
    safe fn ts_language_symbol_name(language: &TsLanguage, symbol: u16)
    -> Option<CStrArg<'static>>;
    safe fn ts_language_symbol_type<'s>(
        language: Paired<'s, &'static TsLanguage>,
        symbol: Paired<'s, u16>,
    ) -> i32;

    safe fn ts_node_child(node: LiveNode<'_>, index: u32) -> Node;
    safe fn ts_node_child_count(node: LiveNode<'_>) -> u32;
    safe fn ts_node_child_with_descendant(node: LiveNode<'_>, descendant: LiveNode<'_>) -> Node;
    safe fn ts_node_descendant_count(node: LiveNode<'_>) -> u32;
    safe fn ts_node_descendant_for_point_range(
        node: LiveNode<'_>,
        start: Point,
        end: Point,
    ) -> Node;
    safe fn ts_node_end_byte(node: LiveNode<'_>) -> u32;
    safe fn ts_node_end_point(node: LiveNode<'_>) -> Point;
    safe fn ts_node_eq(left: LiveNode<'_>, right: LiveNode<'_>) -> bool;
    safe fn ts_node_field_name_for_child(
        node: LiveNode<'_>,
        index: u32,
    ) -> Option<CStrArg<'static>>;
    safe fn ts_node_has_changes(node: LiveNode<'_>) -> bool;
    safe fn ts_node_has_error(node: LiveNode<'_>) -> bool;
    safe fn ts_node_is_extra(node: LiveNode<'_>) -> bool;
    safe fn ts_node_is_missing(node: LiveNode<'_>) -> bool;
    safe fn ts_node_is_named(node: LiveNode<'_>) -> bool;
    safe fn ts_node_named_child(node: LiveNode<'_>, index: u32) -> Node;
    safe fn ts_node_named_child_count(node: LiveNode<'_>) -> u32;
    safe fn ts_node_named_descendant_for_point_range(
        node: LiveNode<'_>,
        start: Point,
        end: Point,
    ) -> Node;
    safe fn ts_node_next_named_sibling(node: LiveNode<'_>) -> Node;
    safe fn ts_node_next_sibling(node: LiveNode<'_>) -> Node;
    safe fn ts_node_parent(node: LiveNode<'_>) -> Node;
    safe fn ts_node_prev_named_sibling(node: LiveNode<'_>) -> Node;
    safe fn ts_node_prev_sibling(node: LiveNode<'_>) -> Node;
    safe fn ts_node_start_byte(node: LiveNode<'_>) -> u32;
    safe fn ts_node_start_point(node: LiveNode<'_>) -> Point;
    safe fn ts_node_string(node: LiveNode<'_>) -> Option<CText>;
    safe fn ts_node_symbol(node: LiveNode<'_>) -> u16;
    safe fn ts_node_type(node: LiveNode<'_>) -> Option<CStrArg<'static>>;

    safe fn ts_parser_delete(parser: RawHandle<CParser>);
    safe fn ts_parser_included_ranges<'p, 'a>(
        parser: Live<'a, CParser>,
        count: Paired<'p, &'p mut u32>,
    ) -> Paired<'p, Option<Lent<'a, Range>>>;
    safe fn ts_parser_language(parser: Live<'_, CParser>) -> Option<&'static TsLanguage>;
    safe fn ts_parser_logger(parser: Live<'_, CParser>) -> Logger;
    safe fn ts_parser_new() -> Option<RawHandle<CParser>>;
    safe fn ts_parser_parse_string<'l, 't>(
        parser: Paired<'l, Live<'_, CParser>>,
        old_tree: Paired<'l, Option<NodeTree<'_>>>,
        text: Paired<'t, NonNull<u8>>,
        length: Paired<'t, u32>,
    ) -> Option<RawHandle<CTree>>;
    #[link_name = "ts_parser_parse_with_options"]
    safe fn parse_source<'l>(
        parser: Paired<'l, Live<'_, CParser>>,
        old_tree: Paired<'l, Option<NodeTree<'_>>>,
        input: SourceInput,
        options: SourceOptions,
    ) -> Option<RawHandle<CTree>>;
    safe fn ts_parser_reset(parser: Live<'_, CParser>);
    safe fn ts_parser_set_included_ranges<'p>(
        parser: Live<'_, CParser>,
        ranges: Paired<'p, NonNull<Range>>,
        length: Paired<'p, u32>,
    ) -> bool;
    safe fn ts_parser_set_language(
        parser: Live<'_, CParser>,
        language: &'static TsLanguage,
    ) -> bool;
    #[link_name = "ts_parser_set_logger"]
    safe fn set_logger(parser: Live<'_, CParser>, logger: UsableLogger);

    safe fn ts_query_capture_count(query: Live<'_, CQuery>) -> u32;
    safe fn ts_query_capture_name_for_id<'p, 'i, 'a>(
        query: Paired<'i, Live<'a, CQuery>>,
        id: Paired<'i, Id<Captures>>,
        count: Paired<'p, &'p mut u32>,
    ) -> Paired<'p, Option<Lent<'a, u8>>>;
    safe fn ts_query_cursor_delete(cursor: RawHandle<CCursor>);
    fn ts_query_cursor_exec(cursor: Live<'_, CCursor>, query: Live<'_, CQuery>, node: LiveNode<'_>);
    safe fn ts_query_cursor_new() -> Option<RawHandle<CCursor>>;
    safe fn ts_query_cursor_next_capture<'c>(
        cursor: Running<'c>,
        matched: &mut Match<'c>,
        index: &mut u32,
    ) -> bool;
    safe fn ts_query_cursor_next_match<'c>(cursor: Running<'c>, matched: &mut Match<'c>) -> bool;
    safe fn ts_query_cursor_remove_match(cursor: Running<'_>, id: u32);
    safe fn ts_query_cursor_set_match_limit(cursor: Live<'_, CCursor>, limit: u32);
    safe fn ts_query_cursor_set_max_start_depth(cursor: Live<'_, CCursor>, depth: u32);
    safe fn ts_query_cursor_set_point_range(
        cursor: Live<'_, CCursor>,
        start: Point,
        end: Point,
    ) -> bool;
    safe fn ts_query_delete(query: RawHandle<CQuery>);
    safe fn ts_query_disable_capture<'p>(
        query: Live<'_, CQuery>,
        name: Paired<'p, NonNull<u8>>,
        length: Paired<'p, u32>,
    );
    safe fn ts_query_disable_pattern(query: Live<'_, CQuery>, index: u32);
    safe fn ts_query_new<'p>(
        language: &'static TsLanguage,
        source: Paired<'p, NonNull<u8>>,
        length: Paired<'p, u32>,
        offset: &mut u32,
        kind: &mut i32,
    ) -> Option<RawHandle<CQuery>>;
    safe fn ts_query_pattern_count(query: Live<'_, CQuery>) -> u32;
    safe fn ts_query_predicates_for_pattern<'p, 'i, 'a>(
        query: Paired<'i, Live<'a, CQuery>>,
        index: Paired<'i, Id<Patterns>>,
        count: Paired<'p, &'p mut u32>,
    ) -> Paired<'p, Option<Lent<'a, PredicateStep>>>;
    safe fn ts_query_string_count(query: Live<'_, CQuery>) -> u32;
    safe fn ts_query_string_value_for_id<'p, 'i, 'a>(
        query: Paired<'i, Live<'a, CQuery>>,
        id: Paired<'i, Id<Strings>>,
        count: Paired<'p, &'p mut u32>,
    ) -> Paired<'p, Option<Lent<'a, u8>>>;

    pub fn ts_set_allocator(
        malloc: unsafe extern "C" fn(usize) -> *mut c_void,
        calloc: unsafe extern "C" fn(usize, usize) -> *mut c_void,
        realloc: unsafe extern "C" fn(*mut c_void, usize) -> *mut c_void,
        free: unsafe extern "C" fn(*mut c_void),
    );

    safe fn ts_tree_copy(tree: NodeTree<'_>) -> Option<RawHandle<CTree>>;
    safe fn ts_tree_delete(tree: RawHandle<CTree>);
    safe fn ts_tree_edit(tree: NodelessTree<'_>, edit: &Edit);
    safe fn ts_tree_get_changed_ranges<'p, 'l>(
        old_tree: Paired<'l, NodeTree<'_>>,
        new_tree: Paired<'l, NodeTree<'_>>,
        count: Paired<'p, &'p mut u32>,
    ) -> Paired<'p, Option<Given<Range>>>;
    safe fn ts_tree_included_ranges<'p>(
        tree: NodeTree<'_>,
        count: Paired<'p, &'p mut u32>,
    ) -> Paired<'p, Option<Given<Range>>>;
    safe fn ts_tree_language(tree: NodeTree<'_>) -> Option<&'static TsLanguage>;
    safe fn ts_tree_root_node(tree: NodeTree<'_>) -> Node;
}

/// [`Input`] that C can read from as long as the call takes. Only an unsafe function makes one, whose
/// caller answers for the callback and its payload.
#[repr(transparent)]
struct SourceInput(Input);

/// `TSParseOptions` whose callback, if there is one, can be called as long as the call takes. Made as
/// [`SourceInput`].
#[repr(C)]
struct SourceOptions {
    payload: *mut c_void,
    progress: Option<unsafe extern "C" fn(*mut ParseState) -> bool>,
}

/// [`Logger`] that C can call until it has another one. [`UsableLogger::NONE`] calls nothing; any other
/// is made by [`ts_parser_set_logger`], whose caller answers for it.
#[repr(transparent)]
struct UsableLogger(Logger);

impl UsableLogger {
    const NONE: Self = Self(Logger {
        payload: ptr::null_mut(),
        callback: None,
    });
}

/// C `ts_parser_parse()`. An `old_tree` of another language than the parser's is left out.
///
/// # Safety
/// `input.read` can be called with `input.payload`, and returns text that stays until its next call.
pub unsafe fn ts_parser_parse(
    parser: &TsParser,
    old_tree: Option<&TsTree>,
    input: Input,
) -> Option<RawHandle<CTree>> {
    // C does the same without options as with empty ones.
    let options = SourceOptions {
        payload: ptr::null_mut(),
        progress: None,
    };
    parser.parse_source(old_tree, SourceInput(input), options)
}

/// C `ts_parser_parse_with_options()`, otherwise as [`ts_parser_parse`].
///
/// # Safety
/// As for [`ts_parser_parse`]; `options.progress` can be called with a state that has `options.payload`.
pub unsafe fn ts_parser_parse_with_options(
    parser: &TsParser,
    old_tree: Option<&TsTree>,
    input: Input,
    options: ParseOptions,
) -> Option<RawHandle<CTree>> {
    let options = SourceOptions {
        payload: options.payload,
        progress: Some(options.progress),
    };
    parser.parse_source(old_tree, SourceInput(input), options)
}

/// C `ts_parser_set_logger()`.
///
/// # Safety
/// `logger.callback` can be called with `logger.payload` until the parser has another logger or is gone, in
/// each thread that the parser is moved to.
pub unsafe fn ts_parser_set_logger(parser: &TsParser, logger: Logger) {
    set_logger(parser.0.live(), UsableLogger(logger));
}

/// Arguments of one C call that say something about each other, and what C returns in two parts.
mod paired {
    use super::{
        CArray, CParser, CQuery, Live, NodeTree, TsLanguage, ts_language_symbol_count,
        ts_parser_language, ts_query_capture_count, ts_query_pattern_count, ts_query_string_count,
        ts_tree_language,
    };
    use core::{cell::Cell, marker::PhantomData, ptr, ptr::NonNull, slice};
    use reovim_base::c_memory::CMemory;

    /// One of two values that belong together. The functions here give both to a closure that has to take
    /// any `'p`, so nothing with another `'p` fits beside them and none of them gets out.
    #[repr(transparent)]
    pub struct Paired<'p, T>(T, PhantomData<Cell<&'p ()>>);

    const fn paired<'p, T>(value: T) -> Paired<'p, T> {
        Paired(value, PhantomData)
    }

    /// The address of `values` and how many there are.
    #[inline]
    pub fn slice<T, R>(
        values: &[T],
        call: impl for<'p> FnOnce(Paired<'p, NonNull<T>>, Paired<'p, u32>) -> R,
    ) -> R {
        call(
            paired(NonNull::from(values).cast()),
            paired(values.len() as u32),
        )
    }

    /// A language and a number that its tables have; `None` for another number.
    #[inline]
    pub fn symbol<R>(
        language: &'static TsLanguage,
        symbol: u16,
        call: impl for<'p> FnOnce(Paired<'p, &'static TsLanguage>, Paired<'p, u16>) -> R,
    ) -> Option<R> {
        (u32::from(symbol) < ts_language_symbol_count(language))
            .then(|| call(paired(language), paired(symbol)))
    }

    /// Whether numbers of one mean the same in the other. C looks them up in the tables of one language
    /// without a bound.
    fn is_same_language(left: Option<&TsLanguage>, right: Option<&TsLanguage>) -> bool {
        left.zip(right)
            .is_some_and(|(left, right)| ptr::eq(left, right))
    }

    /// Two trees of one language; `None` for two languages.
    #[inline]
    pub fn trees<'t, R>(
        old: NodeTree<'t>,
        new: NodeTree<'t>,
        call: impl for<'p> FnOnce(Paired<'p, NodeTree<'t>>, Paired<'p, NodeTree<'t>>) -> R,
    ) -> Option<R> {
        is_same_language(ts_tree_language(old), ts_tree_language(new))
            .then(|| call(paired(old), paired(new)))
    }

    /// A parser and an old tree of its language: a tree of another language is left out.
    #[inline]
    pub fn parser<'t, R>(
        parser: Live<'t, CParser>,
        old_tree: Option<NodeTree<'t>>,
        call: impl for<'p> FnOnce(Paired<'p, Live<'t, CParser>>, Paired<'p, Option<NodeTree<'t>>>) -> R,
    ) -> R {
        let old_tree = old_tree
            .filter(|tree| is_same_language(ts_tree_language(*tree), ts_parser_language(parser)));
        call(paired(parser), paired(old_tree))
    }

    /// A table of a query.
    pub trait Table {
        fn length(query: Live<'_, CQuery>) -> u32;
    }

    pub struct Captures;
    pub struct Strings;
    pub struct Patterns;

    impl Table for Captures {
        fn length(query: Live<'_, CQuery>) -> u32 {
            ts_query_capture_count(query)
        }
    }

    impl Table for Strings {
        fn length(query: Live<'_, CQuery>) -> u32 {
            ts_query_string_count(query)
        }
    }

    impl Table for Patterns {
        fn length(query: Live<'_, CQuery>) -> u32 {
            ts_query_pattern_count(query)
        }
    }

    /// An index into the table `K`.
    #[repr(transparent)]
    pub struct Id<K>(u32, PhantomData<K>);

    /// A query and an index that its table `K` has; `None` for one behind its end.
    #[inline]
    pub fn entry<'q, K: Table, R>(
        query: Live<'q, CQuery>,
        id: u32,
        call: impl for<'p> FnOnce(Paired<'p, Live<'q, CQuery>>, Paired<'p, Id<K>>) -> R,
    ) -> Option<R> {
        (id < K::length(query)).then(|| call(paired(query), paired(Id(id, PhantomData))))
    }

    /// The address of values that C keeps for `'a`. Only C makes one.
    #[repr(transparent)]
    pub struct Lent<'a, T>(NonNull<T>, PhantomData<&'a [T]>);

    /// Values that C allocated for the caller. Only C makes one.
    #[repr(transparent)]
    pub struct Given<T>(CMemory, PhantomData<T>);

    /// What `call` got from C: the address that C returned and the count that it wrote for it.
    #[inline]
    fn counted<S>(
        call: impl for<'p> FnOnce(Paired<'p, &'p mut u32>) -> Paired<'p, S>,
    ) -> (S, usize) {
        let mut count = 0;
        let start = call(paired(&mut count)).0;
        (start, count as usize)
    }

    /// The values that C lends; none for NULL.
    #[inline]
    pub fn lent<'a, T>(
        call: impl for<'p> FnOnce(Paired<'p, &'p mut u32>) -> Paired<'p, Option<Lent<'a, T>>>,
    ) -> &'a [T] {
        let (Some(start), count) = counted(call) else {
            return &[];
        };
        // SAFETY: C returned this address with this count, and keeps the values for `'a`.
        unsafe { slice::from_raw_parts(start.0.as_ptr(), count) }
    }

    /// The values that C allocated; none for NULL.
    #[inline]
    pub fn given<T>(
        call: impl for<'p> FnOnce(Paired<'p, &'p mut u32>) -> Paired<'p, Option<Given<T>>>,
    ) -> CArray<T> {
        let (start, count) = counted(call);
        // SAFETY: C returned this memory with this count, and allocates with `xmalloc`.
        unsafe { CArray::from_parts(start.map(|start| start.0), count) }
    }
}
use paired::{Captures, Given, Id, Lent, Paired, Patterns, Strings};

impl<'t> NodeTree<'t> {
    #[inline]
    pub fn root_node(self) -> Option<LiveNode<'t>> {
        LiveNode::from_same_tree(ts_tree_root_node(self))
    }
}

impl<'t> From<&'t TsTree> for NodeTree<'t> {
    #[inline]
    fn from(tree: &'t TsTree) -> Self {
        tree.has_nodes.set(true);
        tree.address()
    }
}

impl<'t> LiveNode<'t> {
    /// Wraps a raw `Node` whose `tree` stays alive for `'t`; returns `None` if `node.id` is null.
    ///
    /// # Safety
    /// If `node.id` is non-null, `node` must be a valid Tree-sitter node whose `node.tree` is a
    /// live `TSTree` for `'t`.
    #[inline]
    pub unsafe fn from_raw(node: Node) -> Option<Self> {
        (!node.id.is_null()).then_some(Self(node, PhantomData))
    }

    #[inline]
    fn from_same_tree(node: Node) -> Option<Self> {
        (!node.id.is_null()).then_some(Self(node, PhantomData))
    }

    #[inline]
    pub const fn into_raw(self) -> Node {
        self.0
    }

    #[inline]
    pub fn id_addr(self) -> usize {
        self.0.id as usize
    }

    #[inline]
    pub fn tree(self) -> NodeTree<'t> {
        let tree = NonNull::new(self.0.tree.cast_mut().cast()).expect("a node is part of a tree");
        NodeTree(tree, PhantomData)
    }

    #[inline]
    pub fn start_byte(self) -> u32 {
        ts_node_start_byte(self)
    }
    #[inline]
    pub fn end_byte(self) -> u32 {
        ts_node_end_byte(self)
    }
    #[inline]
    pub fn start_point(self) -> Point {
        ts_node_start_point(self)
    }
    #[inline]
    pub fn end_point(self) -> Point {
        ts_node_end_point(self)
    }
    #[inline]
    pub fn symbol(self) -> u16 {
        ts_node_symbol(self)
    }
    #[inline]
    pub fn kind(self) -> &'static CStr {
        CStrArg::text_or_empty(ts_node_type(self))
    }
    #[inline]
    pub fn sexpr(self) -> Option<CText> {
        ts_node_string(self)
    }
    #[inline]
    pub fn eq_node(self, other: LiveNode<'_>) -> bool {
        ts_node_eq(self, other)
    }
    #[inline]
    pub fn is_extra(self) -> bool {
        ts_node_is_extra(self)
    }
    #[inline]
    pub fn is_named(self) -> bool {
        ts_node_is_named(self)
    }
    #[inline]
    pub fn is_missing(self) -> bool {
        ts_node_is_missing(self)
    }
    #[inline]
    pub fn has_changes(self) -> bool {
        ts_node_has_changes(self)
    }
    #[inline]
    pub fn has_error(self) -> bool {
        ts_node_has_error(self)
    }
    #[inline]
    pub fn descendant_count(self) -> u32 {
        ts_node_descendant_count(self)
    }
    #[inline]
    pub fn child_count(self) -> u32 {
        ts_node_child_count(self)
    }
    #[inline]
    pub fn named_child_count(self) -> u32 {
        ts_node_named_child_count(self)
    }
    #[inline]
    pub fn field_name_for_child(self, index: u32) -> Option<&'static CStr> {
        ts_node_field_name_for_child(self, index).map(CStrArg::text)
    }
    #[inline]
    pub fn child(self, index: u32) -> Option<Self> {
        Self::from_same_tree(ts_node_child(self, index))
    }
    #[inline]
    pub fn named_child(self, index: u32) -> Option<Self> {
        Self::from_same_tree(ts_node_named_child(self, index))
    }
    #[inline]
    pub fn parent(self) -> Option<Self> {
        Self::from_same_tree(ts_node_parent(self))
    }
    #[inline]
    pub fn next_sibling(self) -> Option<Self> {
        Self::from_same_tree(ts_node_next_sibling(self))
    }
    #[inline]
    pub fn prev_sibling(self) -> Option<Self> {
        Self::from_same_tree(ts_node_prev_sibling(self))
    }
    #[inline]
    pub fn next_named_sibling(self) -> Option<Self> {
        Self::from_same_tree(ts_node_next_named_sibling(self))
    }
    #[inline]
    pub fn prev_named_sibling(self) -> Option<Self> {
        Self::from_same_tree(ts_node_prev_named_sibling(self))
    }
    #[inline]
    pub fn child_with_descendant(self, descendant: LiveNode<'_>) -> Option<Self> {
        Self::from_same_tree(ts_node_child_with_descendant(self, descendant))
    }
    #[inline]
    pub fn descendant_for_point_range(self, start: Point, end: Point) -> Option<Self> {
        Self::from_same_tree(ts_node_descendant_for_point_range(self, start, end))
    }
    #[inline]
    pub fn named_descendant_for_point_range(self, start: Point, end: Point) -> Option<Self> {
        Self::from_same_tree(ts_node_named_descendant_for_point_range(self, start, end))
    }
}

/// The ranges that `ts_tree_included_ranges` or `ts_tree_get_changed_ranges` made, freed on drop.
pub struct TsRanges(CArray<Range>);

impl TsRanges {
    /// From where the first of the two begins to where the last one ends: what
    /// `ts_tree_get_changed_ranges` returns when the roots are of different kinds.
    fn all_of(old: LiveNode<'_>, new: LiveNode<'_>) -> Self {
        let first = if old.start_byte() < new.start_byte() {
            old
        } else {
            new
        };
        let last = if old.end_byte() > new.end_byte() {
            old
        } else {
            new
        };
        let mut ranges = CArray::NONE;
        if first.start_byte() < last.end_byte() {
            ranges.append(1, |spare| {
                spare.push(Range {
                    start: first.start_point(),
                    end: last.end_point(),
                    start_byte: first.start_byte(),
                    end_byte: last.end_byte(),
                });
            });
        }
        Self(ranges)
    }
}

impl Deref for TsRanges {
    type Target = [Range];

    #[inline]
    fn deref(&self) -> &[Range] {
        self.0.as_slice()
    }
}

/// Validated handle to a static immutable `TSLanguage`.
#[derive(Clone, Copy)]
pub struct TsLanguageRef(&'static TsLanguage);

impl TsLanguageRef {
    #[inline]
    pub const fn new(lang: &'static TsLanguage) -> Self {
        Self(lang)
    }

    #[inline]
    pub fn as_addr(self) -> usize {
        ptr::from_ref(self.0) as usize
    }

    #[inline]
    pub fn abi_version(self) -> u32 {
        ts_language_abi_version(self.0)
    }

    #[inline]
    pub fn field_count(self) -> u32 {
        ts_language_field_count(self.0)
    }

    #[inline]
    pub fn field_name_for_id(self, id: u16) -> Option<&'static CStr> {
        ts_language_field_name_for_id(self.0, id).map(CStrArg::text)
    }

    #[inline]
    pub fn is_wasm(self) -> bool {
        ts_language_is_wasm(self.0)
    }

    #[inline]
    pub fn metadata(self) -> Option<&'static Metadata> {
        ts_language_metadata(self.0)
    }

    #[inline]
    pub fn state_count(self) -> u32 {
        ts_language_state_count(self.0)
    }

    #[inline]
    pub fn symbol_count(self) -> u32 {
        ts_language_symbol_count(self.0)
    }

    #[inline]
    pub fn symbol_name(self, symbol: u16) -> Option<&'static CStr> {
        ts_language_symbol_name(self.0, symbol).map(CStrArg::text)
    }

    /// Returns `TSSymbolType` (`3` Auxiliary when `symbol >= symbol_count()`).
    #[inline]
    pub fn symbol_type(self, symbol: u16) -> i32 {
        paired::symbol(self.0, symbol, |language, symbol| {
            ts_language_symbol_type(language, symbol)
        })
        .unwrap_or(3)
    }

    #[inline]
    pub fn supertypes(self) -> &'static [u16] {
        paired::lent(|count| ts_language_supertypes(self.0, count))
    }

    #[inline]
    pub fn subtypes(self, symbol: u16) -> &'static [u16] {
        paired::symbol(self.0, symbol, |language, symbol| {
            paired::lent(|count| ts_language_subtypes(language, symbol, count))
        })
        .unwrap_or_default()
    }

    /// Compiles a Tree-sitter query from `source`, returning `(error_offset, error_kind)` on failure.
    pub fn compile_query(self, source: &[u8]) -> Result<OwnedTsQuery, (u32, i32)> {
        let mut offset = 0u32;
        let mut kind = 0i32;
        paired::slice(source, |source, length| {
            ts_query_new(self.0, source, length, &mut offset, &mut kind)
        })
        .map(|query| TsQuery(OwnedHandle::owning(query), QueryUse::new()))
        .ok_or((offset, kind))
    }
}

/// Which text of a buffer a tree describes: the text at one moment, or what the edits of the tree made
/// of it since.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParsedText {
    buffer: i32,
    /// `changedtick`, `None` after an edit.
    tick: Option<i64>,
    lines: i64,
    /// `None` when the buffer does not count its bytes.
    bytes: Option<i64>,
    /// The text and what was told of it do not fit together yet: a part of the change that led to this
    /// text was not told, or one that was told may not be in it, and its size does not show that.
    is_inside_change: bool,
}

impl ParsedText {
    pub fn now(buffer: reovim_base::typed_refs::LiveBuffer<'_>) -> Self {
        use crate::storage::memline;
        memline::ml_flush_live(&mut buffer.to_mut(), false);
        let last = buffer.line_count();
        let start = memline::find_line_or_offset(buffer, last, None, true);
        let length = memline::with_stored_line(buffer, last, <[u8]>::len);
        Self {
            buffer: buffer.number(),
            tick: Some(buffer.changedtick()),
            lines: i64::from(last),
            bytes: (start >= 0).then(|| {
                let end = usize::from(buffer_line_has_eol(buffer, last));
                i64::from(start) + (length + end) as i64
            }),
            is_inside_change: crate::storage::updates::change_told_now(buffer)
                .is_some_and(|told| told.keeps_size),
        }
    }

    /// Whether the text can be another one soon without a word: it was parsed in the middle of a change.
    pub const fn is_inside_change(self) -> bool {
        self.is_inside_change
    }

    /// The same text, when it is parsed in place of what `old` describes.
    pub fn in_place_of(self, old: Option<&TsTree>) -> Self {
        let told = old.and_then(|old| old.text.get());
        Self {
            is_inside_change: self.is_inside_change || told.is_some_and(|told| !told.is_now(self)),
            ..self
        }
    }

    /// The text after `edit`. `None` when nobody knows it: the edit is no change of a text of this size,
    /// or the text can have it already.
    fn after(self, edit: &Edit) -> Option<Self> {
        let place = |point: Point| (point.row, point.column);
        let (start, old_end, new_end) = (edit.start, edit.old_end, edit.new_end);
        let is_forward = edit.start_byte <= edit.old_end_byte.min(edit.new_end_byte)
            && place(start) <= place(old_end).min(place(new_end));
        let bytes = self.bytes?;
        let is_in_text =
            i64::from(edit.old_end_byte) <= bytes && i64::from(old_end.row) <= self.lines;
        (is_forward && is_in_text && !self.is_inside_change).then(|| Self {
            tick: None,
            lines: self.lines + i64::from(new_end.row) - i64::from(old_end.row),
            bytes: Some(bytes + i64::from(edit.new_end_byte) - i64::from(edit.old_end_byte)),
            ..self
        })
    }

    /// How many bytes the `lines` lines had that made room for `new_lines` and left the text `now`.
    /// `told` is what `on_bytes` says, `told_new` its number of new bytes. It can say more, see
    /// [`OldBytes::Counted`](crate::storage::updates::OldBytes).
    pub fn deleted_bytes(
        self,
        now: Self,
        [lines, new_lines]: [i64; 2],
        [told, told_new]: [i64; 2],
    ) -> i64 {
        let (Some(before), Some(after)) = (self.bytes, now.bytes) else {
            return told;
        };
        let bytes = before + told_new - after;
        let is_in_text = self.buffer == now.buffer && self.lines - lines + new_lines == now.lines;
        if is_in_text && (lines..told).contains(&bytes) {
            bytes
        } else {
            told
        }
    }

    /// Whether this can be the text `now`.
    fn is_now(self, now: Self) -> bool {
        let told = Self {
            tick: self.tick.or(now.tick),
            is_inside_change: now.is_inside_change,
            ..self
        };
        self.bytes.is_some() && told == now
    }
}

/// A tree with its owner.
pub struct TsTree {
    handle: OwnedHandle<CTree>,
    /// `None` for a tree of a string, and when its edits do not say what the text is.
    text: Cell<Option<ParsedText>>,
    /// Somebody got a node of this tree and may have it still.
    has_nodes: Cell<bool>,
}

impl TsTree {
    const fn new(raw: RawHandle<CTree>) -> Self {
        Self {
            handle: OwnedHandle::owning(raw),
            text: Cell::new(None),
            has_nodes: Cell::new(false),
        }
    }

    /// The tree for a call that gives no node of it to a caller of this module.
    #[inline]
    const fn address(&self) -> NodeTree<'_> {
        NodeTree(self.handle.0, PhantomData)
    }

    fn without_nodes(&self) -> Option<NodelessTree<'_>> {
        (!self.has_nodes.get()).then_some(NodelessTree(self.handle.0, PhantomData))
    }

    #[inline]
    pub fn copy(&self) -> OwnedTsTree {
        OwnedTsTree::from_option(ts_tree_copy(self.address())).describing(self.text.get())
    }

    #[inline]
    pub fn text(&self) -> Option<ParsedText> {
        self.text.get()
    }

    /// Whether a parse of the text `now` may go on from the tree.
    ///
    /// The parser takes over all parts of the old tree that no edit touched, with the state that the
    /// scanner of the grammar had there. So it has to be told each change of the text. That is not so
    /// while a command is at work: a callback can ask for a parse when a part of the change is made and
    /// `on_bytes` did not tell it yet, or the other way round. And for some commands `on_bytes` tells
    /// another change than the one that was made, in nvim too (`cw` on a closed fold, `:s` that joins
    /// lines). The scanner of markdown ends the editor then (#833). Such a text is parsed from its start.
    #[inline]
    pub fn describes(&self, now: ParsedText) -> bool {
        self.text.get().is_some_and(|text| text.is_now(now))
    }

    #[inline]
    pub fn root_node(&self) -> Option<LiveNode<'_>> {
        NodeTree::from(self).root_node()
    }

    #[inline]
    pub fn descendant_count(&self) -> u32 {
        self.address()
            .root_node()
            .map_or(0, LiveNode::descendant_count)
    }

    /// Moves the places in the tree as the text was edited. That puts new parts in the place of old ones,
    /// which a node may point to, so the tree is a fresh copy, as `tree:edit()` of nvim makes one.
    ///
    /// # Panics
    /// If a node of the tree was handed out before.
    #[inline]
    pub fn edit(&self, edit: &Edit) {
        let tree = self
            .without_nodes()
            .expect("a tree is copied before an edit when its nodes are in use");
        ts_tree_edit(tree, edit);
        self.text
            .set(self.text.get().and_then(|text| text.after(edit)));
    }

    #[inline]
    pub fn included_ranges(&self) -> TsRanges {
        TsRanges(paired::given(|count| {
            ts_tree_included_ranges(self.address(), count)
        }))
    }

    /// The ranges whose syntax is another one in `new_tree`: all of both for trees of two languages.
    #[inline]
    pub fn changed_ranges(&self, new_tree: &Self) -> TsRanges {
        let (old, new) = (self.address(), new_tree.address());
        let changed = paired::trees(old, new, |old, new| {
            paired::given(|count| ts_tree_get_changed_ranges(old, new, count))
        });
        match changed {
            Some(changed) => TsRanges(changed),
            None => old
                .root_node()
                .zip(new.root_node())
                .map_or(TsRanges(CArray::NONE), |(old, new)| {
                    TsRanges::all_of(old, new)
                }),
        }
    }
}

/// A tree or none, movable across threads.
pub struct OwnedTsTree(Option<TsTree>);

const _: () = {
    const fn is_for_another_thread<T: Send>() {}
    is_for_another_thread::<OwnedTsTree>();
    is_for_another_thread::<OwnedTsParser>();
    is_for_another_thread::<Arc<OwnedTsQuery>>();
};

impl OwnedTsTree {
    pub fn from_option(raw: Option<RawHandle<CTree>>) -> Self {
        Self(raw.map(TsTree::new))
    }

    pub const fn empty() -> Self {
        Self(None)
    }

    /// The same tree, with a note of the text that it was made from.
    #[inline]
    pub fn describing(self, text: Option<ParsedText>) -> Self {
        if let Some(tree) = &self.0 {
            tree.text.set(text);
        }
        self
    }

    #[inline]
    pub const fn is_null(&self) -> bool {
        self.0.is_none()
    }

    #[inline]
    pub const fn as_tree(&self) -> Option<&TsTree> {
        self.0.as_ref()
    }

    #[inline]
    pub fn descendant_count(&self) -> u32 {
        self.as_tree().map_or(0, TsTree::descendant_count)
    }
}

impl TsParser {
    /// A new parser for `lang`; `None` when it cannot have that language.
    pub fn new_with_language(lang: TsLanguageRef) -> Option<Self> {
        let parser = Self(OwnedHandle::owning(ts_parser_new()?));
        ts_parser_set_language(parser.0.live(), lang.0).then_some(parser)
    }

    #[inline]
    pub fn reset(&self) {
        ts_parser_reset(self.0.live());
    }

    #[inline]
    pub fn language(&self) -> Option<TsLanguageRef> {
        ts_parser_language(self.0.live()).map(TsLanguageRef)
    }

    #[inline]
    pub fn logger(&self) -> Logger {
        ts_parser_logger(self.0.live())
    }

    /// Clears any installed parser logger (`callback = None`).
    #[inline]
    pub fn clear_logger(&self) {
        set_logger(self.0.live(), UsableLogger::NONE);
    }

    /// The parser's own memory: [`Self::set_included_ranges`] moves it, so the ranges are copied or
    /// used up before that. The Lua bridge takes them in this form.
    #[inline]
    pub fn included_ranges(&self) -> &[Range] {
        paired::lent(|count| ts_parser_included_ranges(self.0.live(), count))
    }

    #[inline]
    pub fn set_included_ranges(&self, ranges: &[Range]) -> bool {
        paired::slice(ranges, |ranges, length| {
            ts_parser_set_included_ranges(self.0.live(), ranges, length)
        })
    }

    #[inline]
    pub fn parse_string(&self, old_tree: Option<&TsTree>, text: &[u8]) -> OwnedTsTree {
        let old_tree = old_tree.map(TsTree::address);
        OwnedTsTree::from_option(paired::parser(self.0.live(), old_tree, |parser, tree| {
            paired::slice(text, |text, length| {
                ts_parser_parse_string(parser, tree, text, length)
            })
        }))
    }

    fn parse_source(
        &self,
        old_tree: Option<&TsTree>,
        input: SourceInput,
        options: SourceOptions,
    ) -> Option<RawHandle<CTree>> {
        let old_tree = old_tree.map(TsTree::address);
        paired::parser(self.0.live(), old_tree, |parser, tree| {
            parse_source(parser, tree, input, options)
        })
    }
}

impl TsQuery {
    #[inline]
    pub fn as_addr(&self) -> usize {
        self.0.0.as_ptr() as usize
    }

    #[inline]
    pub fn pattern_count(&self) -> u32 {
        ts_query_pattern_count(self.0.live())
    }

    #[inline]
    pub fn capture_count(&self) -> u32 {
        ts_query_capture_count(self.0.live())
    }

    #[inline]
    pub fn string_count(&self) -> u32 {
        ts_query_string_count(self.0.live())
    }

    /// Changes the query when no worker runs a cursor on it.
    ///
    /// # Panics
    /// In another thread than the one that made the query.
    fn change(&self, change: impl FnOnce(Live<'_, CQuery>)) {
        assert_eq!(
            thread::current().id(),
            self.1.owner,
            "a query is changed in its own thread"
        );
        let _nobody_runs = self
            .1
            .is_free
            .wait_while(self.1.elsewhere(), |running| *running > 0);
        change(self.0.live());
    }

    #[inline]
    pub fn disable_pattern(&self, index: u32) {
        self.change(|query| ts_query_disable_pattern(query, index));
    }

    #[inline]
    pub fn disable_capture(&self, name: &[u8]) {
        self.change(|query| {
            paired::slice(name, |name, length| {
                ts_query_disable_capture(query, name, length);
            });
        });
    }

    #[inline]
    pub fn capture_name(&self, id: u32) -> &[u8] {
        paired::entry(self.0.live(), id, |query, id| {
            paired::lent(|count| ts_query_capture_name_for_id(query, id, count))
        })
        .unwrap_or_default()
    }

    #[inline]
    pub fn string_value(&self, id: u32) -> &[u8] {
        paired::entry(self.0.live(), id, |query, id| {
            paired::lent(|count| ts_query_string_value_for_id(query, id, count))
        })
        .unwrap_or_default()
    }

    #[inline]
    pub fn predicates_for_pattern(&self, pattern: u32) -> &[PredicateStep] {
        paired::entry(self.0.live(), pattern, |query, pattern| {
            paired::lent(|count| ts_query_predicates_for_pattern(query, pattern, count))
        })
        .unwrap_or_default()
    }
}

impl TsQueryCursor {
    pub fn new() -> Option<Self> {
        Some(Self(OwnedHandle::owning(ts_query_cursor_new()?)))
    }

    #[inline]
    pub fn set_point_range(&self, start: Point, end: Point) -> bool {
        ts_query_cursor_set_point_range(self.0.live(), start, end)
    }

    #[inline]
    pub fn set_match_limit(&self, limit: u32) {
        ts_query_cursor_set_match_limit(self.0.live(), limit);
    }

    #[inline]
    pub fn set_max_start_depth(&self, depth: u32) {
        ts_query_cursor_set_max_start_depth(self.0.live(), depth);
    }
}

/// Storage for a [`BoundQueryMatch`]'s captures: inline for 0–1 captures, or a shared
/// `Rc<[Capture]>` allocated once per match id and reused across all `next_capture_owned()` steps.
enum MatchCaptures {
    Empty,
    Single(Capture),
    Shared(std::rc::Rc<[Capture]>),
}

impl MatchCaptures {
    fn from_live_once(live: &[LiveCapture<'_>]) -> Self {
        match live {
            [] => Self::Empty,
            [only] => Self::Single(Capture {
                node: only.node.into_raw(),
                index: only.index,
            }),
            many => Self::Shared(
                many.iter()
                    .map(|c| Capture {
                        node: c.node.into_raw(),
                        index: c.index,
                    })
                    .collect(),
            ),
        }
    }

    #[inline]
    fn as_slice(&self) -> &[Capture] {
        match self {
            Self::Empty => &[],
            Self::Single(capture) => core::slice::from_ref(capture),
            Self::Shared(shared) => shared,
        }
    }
}

/// Owned snapshot of a Tree-sitter query match paired with its `OwnedTsTree` so the match
/// stays valid after the cursor advances or the Lua tree userdata is finalized.
pub struct BoundQueryMatch {
    pub id: u32,
    pub pattern: u16,
    captures: MatchCaptures,
    _tree: std::rc::Rc<OwnedTsTree>,
}

impl BoundQueryMatch {
    fn from_captures(
        id: u32,
        pattern: u16,
        captures: MatchCaptures,
        tree: std::rc::Rc<OwnedTsTree>,
    ) -> Self {
        Self {
            id,
            pattern,
            captures,
            _tree: tree,
        }
    }

    #[inline]
    pub fn captures(&self) -> &[Capture] {
        self.captures.as_slice()
    }
}

/// Per-cursor cache sharing a match's `Rc<[Capture]>` across all `next_capture_owned()` yields
/// for the same `match.id` so quantified captures stay O(N) instead of O(N²).
#[derive(Default)]
struct MatchCaptureCache {
    last: Option<(u32, std::rc::Rc<[Capture]>)>,
    overflow: std::collections::HashMap<u32, std::rc::Rc<[Capture]>>,
}

impl MatchCaptureCache {
    fn clear(&mut self) {
        self.last = None;
        self.overflow.clear();
    }

    fn remove(&mut self, id: u32) {
        if self.last.as_ref().is_some_and(|(k, _)| *k == id) {
            self.last = None;
        }
        self.overflow.remove(&id);
    }

    fn get_or_insert_with(
        &mut self,
        id: u32,
        holds: impl Fn(&[Capture]) -> bool,
        is_last_capture: bool,
        build: impl FnOnce() -> std::rc::Rc<[Capture]>,
    ) -> std::rc::Rc<[Capture]> {
        if let Some((last_id, shared)) = self.last.as_ref()
            && *last_id == id
            && holds(shared)
        {
            let cloned = std::rc::Rc::clone(shared);
            if is_last_capture {
                self.last = None;
            }
            return cloned;
        }
        if let Some(shared) = self.overflow.get(&id)
            && holds(shared)
        {
            let cloned = std::rc::Rc::clone(shared);
            if is_last_capture {
                self.overflow.remove(&id);
            }
            return cloned;
        }
        let shared = build();
        if !is_last_capture {
            self.overflow.remove(&id);
            if let Some(prev) = self.last.replace((id, std::rc::Rc::clone(&shared)))
                && prev.0 != id
            {
                self.overflow.insert(prev.0, prev.1);
            }
        }
        shared
    }

    /// Tree-sitter copies the state of a match with its id, so an id alone can name two matches
    /// with other captures: what is kept counts only when it holds the captures of `live`.
    fn get_or_insert(
        &mut self,
        id: u32,
        live: &[LiveCapture<'_>],
        is_last_capture: bool,
    ) -> std::rc::Rc<[Capture]> {
        let captures = || {
            live.iter().map(|c| Capture {
                node: c.node.into_raw(),
                index: c.index,
            })
        };
        self.get_or_insert_with(
            id,
            |kept| kept.iter().copied().eq(captures()),
            is_last_capture,
            || captures().collect(),
        )
    }
}

/// A cursor with the query and the tree that it runs on.
mod execution {
    use super::{
        CCursor, Live, LiveCapture, LiveNode, NodeTree, OwnedTsCursor, OwnedTsQuery, OwnedTsTree,
        QueryInUse, QueryMatch, TsQueryCursor, ts_query_cursor_exec,
    };
    use core::{marker::PhantomData, slice};
    use std::{rc::Rc, sync::Arc};

    /// The cursor in C keeps the addresses of the query and the tree, so both are held until the
    /// next [`Self::exec`]. What reads them asks for a [`Running`].
    pub struct Execution {
        cursor: OwnedTsCursor,
        bound: Option<(QueryInUse, Rc<OwnedTsTree>)>,
    }

    /// `TSQueryCursor *` of an [`Execution`] whose query and tree live for `'c`. One call uses it up,
    /// and nothing else moves the cursor while a result of that call is in use.
    #[repr(transparent)]
    pub struct Running<'c>(Live<'c, CCursor>, PhantomData<&'c mut Execution>);

    /// `TSQueryMatch` that is empty or was written by a cursor that ran for `'c`.
    #[repr(transparent)]
    pub struct Match<'c>(QueryMatch, PhantomData<&'c LiveCapture<'c>>);

    impl Execution {
        pub const fn new(cursor: OwnedTsCursor) -> Self {
            Self {
                cursor,
                bound: None,
            }
        }

        pub fn cursor(&self) -> &TsQueryCursor {
            &self.cursor
        }

        pub fn into_cursor(self) -> OwnedTsCursor {
            self.cursor
        }

        /// The tree of the last [`Self::exec`].
        pub fn tree(&self) -> Option<&Rc<OwnedTsTree>> {
            self.bound.as_ref().map(|(_, tree)| tree)
        }

        /// Starts `query` on `node`, which is a node of `tree`.
        pub fn exec(
            &mut self,
            query: Arc<OwnedTsQuery>,
            tree: Rc<OwnedTsTree>,
            node: LiveNode<'_>,
        ) {
            let live_tree = tree
                .as_tree()
                .expect("BoundTsCursor::exec requires a live tree");
            assert!(
                node.tree() == NodeTree::from(live_tree),
                "BoundTsCursor::exec node does not belong to bound tree"
            );
            let query = QueryInUse::new(query);
            // SAFETY: `self.bound` retains `query` and `tree` until the next `exec` or drop.
            unsafe { ts_query_cursor_exec(self.cursor.0.live(), query.query.0.live(), node) };
            self.bound = Some((query, tree));
        }

        /// The running cursor; `None` before the first [`Self::exec`].
        #[inline]
        pub fn running(&mut self) -> Option<Running<'_>> {
            self.bound.as_ref()?;
            Some(Running(self.cursor.0.live(), PhantomData))
        }
    }

    impl<'c> Match<'c> {
        #[inline]
        pub const fn empty() -> Self {
            Self(QueryMatch::empty(), PhantomData)
        }

        #[inline]
        pub const fn id(&self) -> u32 {
            self.0.id
        }

        #[inline]
        pub const fn pattern(&self) -> u16 {
            self.0.pattern
        }

        #[inline]
        pub fn captures(&self) -> &'c [LiveCapture<'c>] {
            if self.0.captures.is_null() || self.0.count == 0 {
                return &[];
            }
            // SAFETY: the cursor wrote `count` captures of nodes of its tree, and they stay until
            // its next step, which is after `'c`.
            unsafe { slice::from_raw_parts(self.0.captures.cast(), usize::from(self.0.count)) }
        }
    }
}
use execution::{Execution, Match, Running};

/// Query cursor paired with strong references to the `OwnedTsQuery` and `OwnedTsTree`
/// it is executing against, guaranteeing neither is freed while iteration continues.
pub struct BoundTsCursor {
    execution: Execution,
    match_cache: MatchCaptureCache,
}

impl BoundTsCursor {
    pub fn new() -> Option<Self> {
        Some(Self::from_cursor(OwnedTsCursor::new()?))
    }

    pub fn from_cursor(cursor: OwnedTsCursor) -> Self {
        Self {
            execution: Execution::new(cursor),
            match_cache: MatchCaptureCache::default(),
        }
    }

    /// Drops the active query/tree bindings and returns the underlying cursor for pooling.
    pub fn into_cursor(self) -> OwnedTsCursor {
        self.execution.into_cursor()
    }

    /// Removes match `id` from the cursor and evicts any cached capture slice for it.
    pub fn remove_match(&mut self, id: u32) {
        self.match_cache.remove(id);
        if let Some(cursor) = self.execution.running() {
            ts_query_cursor_remove_match(cursor, id);
        }
    }

    /// Binds `query` and `tree` and starts executing on `node` (which must belong to `tree`).
    pub fn exec(
        &mut self,
        query: Arc<OwnedTsQuery>,
        tree: std::rc::Rc<OwnedTsTree>,
        node: LiveNode<'_>,
    ) {
        self.match_cache.clear();
        self.execution.exec(query, tree, node);
    }

    #[inline]
    fn step_capture(execution: &mut Execution) -> Option<(u32, u16, u32, &[LiveCapture<'_>])> {
        let mut matched = Match::empty();
        let mut cap_idx = 0u32;
        if !ts_query_cursor_next_capture(execution.running()?, &mut matched, &mut cap_idx) {
            return None;
        }
        Some((matched.id(), matched.pattern(), cap_idx, matched.captures()))
    }

    /// Advances to the next capture, returning `(match_id, pattern, capture_index, captures)`.
    pub fn next_capture(&mut self) -> Option<(u32, u16, u32, &[LiveCapture<'_>])> {
        Self::step_capture(&mut self.execution)
    }

    /// Advances to the next capture, returning `(capture_id, node, owned_match)`.
    pub fn next_capture_owned(&mut self) -> Option<(u32, Node, BoundQueryMatch)> {
        let tree = std::rc::Rc::clone(self.execution.tree()?);
        let (id, pattern, cap_idx, live) = Self::step_capture(&mut self.execution)?;
        let capture = *live.get(cap_idx as usize)?;
        let captures = match live {
            [] => MatchCaptures::Empty,
            [only] => MatchCaptures::Single(Capture {
                node: only.node.into_raw(),
                index: only.index,
            }),
            many => {
                let is_last = (cap_idx as usize).saturating_add(1) >= many.len();
                MatchCaptures::Shared(self.match_cache.get_or_insert(id, many, is_last))
            }
        };
        let owned = BoundQueryMatch::from_captures(id, pattern, captures, tree);
        Some((capture.index, capture.node.into_raw(), owned))
    }

    /// Advances to the next match, returning `(match_id, pattern, captures)`.
    pub fn next_match_slice(&mut self) -> Option<(u32, u16, &[LiveCapture<'_>])> {
        let mut matched = Match::empty();
        if !ts_query_cursor_next_match(self.execution.running()?, &mut matched) {
            return None;
        }
        Some((matched.id(), matched.pattern(), matched.captures()))
    }

    /// Advances to the next match, returning an owned [`BoundQueryMatch`].
    pub fn next_match_owned(&mut self) -> Option<BoundQueryMatch> {
        let tree = std::rc::Rc::clone(self.execution.tree()?);
        let (id, pattern, live) = self.next_match_slice()?;
        let captures = MatchCaptures::from_live_once(live);
        Some(BoundQueryMatch::from_captures(id, pattern, captures, tree))
    }
}

impl Deref for BoundTsCursor {
    type Target = TsQueryCursor;

    #[inline]
    fn deref(&self) -> &TsQueryCursor {
        self.execution.cursor()
    }
}

/// Verified `buf_T` field offsets shared by Lua and native Tree-sitter input callbacks.
pub const BUF_ML_LINE_COUNT: usize = 8;
pub const BUF_P_BIN: usize = 10136;
pub const BUF_P_FIXEOL: usize = 10384;
pub const BUF_P_EOL: usize = 10380;
pub const BUF_NO_EOL_LNUM: usize = 11100;

/// As in nvim: how far a wrong edit reaches depends on it.
const INPUT_BUFFER_SIZE: usize = 256;
static INPUT_BUFFER: SyncCell<[u8; INPUT_BUFFER_SIZE]> = SyncCell::new([0; INPUT_BUFFER_SIZE]);

/// Returns whether line `number` (1-based) in a `count`-line buffer has a trailing `\n`.
#[inline]
pub fn line_has_eol(
    number: i32,
    count: i32,
    binary: i32,
    fixed: i32,
    eol: i32,
    no_eol: i32,
) -> bool {
    number != count || (binary == 0 && fixed != 0) || (number != no_eol && eol != 0)
}

/// Whether a parse of `buffer` reads a line end behind line `number`.
#[inline]
fn buffer_line_has_eol(buffer: reovim_base::typed_refs::LiveBuffer<'_>, number: i32) -> bool {
    use reovim_base::typed_refs::buf;
    line_has_eol(
        number,
        buffer.read(buf::LINES),
        buffer.read(buf::BINARY),
        buffer.read(buf::FIXEOL),
        buffer.read(buf::EOL),
        buffer.read(buf::NOEOL_LINE),
    )
}

/// Copies `line` from `column` on into `output`, a `\n` in it as NUL, with the line end when it fits.
/// Else the next read, further on in the same line, gets the rest.
fn line_chunk(line: &[u8], column: usize, has_eol: bool, output: &mut [u8]) -> usize {
    let Some(rest) = line.get(column..) else {
        return 0;
    };
    let length = rest.len().min(output.len());
    let (text, behind) = output.split_at_mut(length);
    text.copy_from_slice(&rest[..length]);
    let mut from = 0;
    while let Some(at) = memchr::memchr(b'\n', &text[from..]) {
        text[from + at] = 0;
        from += at + 1;
    }
    match behind.first_mut() {
        Some(end) if has_eol => {
            *end = b'\n';
            length + 1
        }
        _ => length,
    }
}

/// Fills `output` for Tree-sitter's `TSInput::read` callback, returning the bytes written.
///
/// One read gives no more than one line, as in nvim. The parser asks for the next line by its row:
/// when an edit was reported with a wrong number of bytes, it is right again from there on. A read
/// of several lines would stay shifted to its end.
pub fn reovim_ts_input_chunk(
    buffer: Option<reovim_base::typed_refs::LiveBuffer<'_>>,
    position: Point,
    output: &mut [u8],
) -> usize {
    use reovim_base::typed_refs::buf;
    let Some(live_buf) = buffer else {
        return 0;
    };
    let count = live_buf.read(buf::LINES);
    if position.row as i32 >= count {
        return 0;
    }
    let number = position.row as i32 + 1;
    let has_eol = buffer_line_has_eol(live_buf, number);
    crate::storage::memline::with_stored_line(live_buf, number, |line| {
        line_chunk(line, position.column as usize, has_eol, output)
    })
}

/// The text of a snapshot for a parse in any thread, in the same parts as [`reovim_ts_input_chunk`] gives.
pub struct SnapshotInput {
    snapshot: Arc<BufferSnapshot>,
    chunk: [u8; INPUT_BUFFER_SIZE],
}

impl SnapshotInput {
    pub const fn new(snapshot: Arc<BufferSnapshot>) -> Self {
        Self {
            snapshot,
            chunk: [0; INPUT_BUFFER_SIZE],
        }
    }

    /// The text at `position`, empty behind the end.
    pub fn read(&mut self, position: Point) -> &[u8] {
        let Self { snapshot, chunk } = self;
        let number = (position.row as i32).saturating_add(1);
        let Some(line) = snapshot.stored_line(number) else {
            return &[];
        };
        let has_eol = number != snapshot.line_count() || snapshot.ends_with_newline();
        let length = line_chunk(line, position.column as usize, has_eol, chunk);
        &chunk[..length]
    }
}

/// Shared Tree-sitter `TSInput::read` callback reading directly from a `buf_T *`.
///
/// # Safety
/// `payload` must be a live `buf_T *` on the editor main thread and `bytes_read` writable.
pub unsafe extern "C" fn input_cb(
    payload: *mut c_void,
    _byte_index: u32,
    position: Point,
    bytes_read: *mut u32,
) -> *const u8 {
    // SAFETY: synchronous main-thread parse; `INPUT_BUFFER` is exclusive to this callback
    // and `bytes_read` is writable.
    unsafe {
        let output = &mut *INPUT_BUFFER.get();
        let written = reovim_ts_input_chunk(
            reovim_base::typed_refs::LiveBuffer::from_raw(payload),
            position,
            output,
        );
        *bytes_read = written as u32;
        if written == 0 {
            c"".as_ptr().cast()
        } else {
            output.as_ptr()
        }
    }
}

/// Returns `true` when `now_ns` has reached or exceeded `start_ns + budget_ns` (wrapping).
#[inline(always)]
pub fn ts_parser_progress_exceeded(start_ns: u64, budget_ns: u64, now_ns: u64) -> bool {
    now_ns.wrapping_sub(start_ns) >= budget_ns
}

/// Shared Tree-sitter `TSParseOptions::progress_callback`.
///
/// # Safety
/// `state` must be non-null with `state.payload` pointing to `[start_ns, budget_ns]`.
pub unsafe extern "C" fn parser_progress(state: *mut ParseState) -> bool {
    // SAFETY: `state` and `state.payload` follow Tree-sitter progress callback ABI.
    let [start_ns, budget_ns] = unsafe { *(*state).payload.cast::<[u64; 2]>() };
    ts_parser_progress_exceeded(start_ns, budget_ns, crate::os_time::reovim_os_hrtime())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_read_gives_one_line_and_its_end() {
        let mut out = [0u8; 8];
        let mut read = |line: &[u8], column, has_eol| {
            let length = line_chunk(line, column, has_eol, &mut out);
            out[..length].to_vec()
        };
        assert_eq!(read(b"ab\ncd", 0, true), b"ab\0cd\n");
        assert_eq!(read(b"ab\ncd", 3, false), b"cd");
        assert_eq!(read(b"12345678", 0, true), b"12345678");
        assert_eq!(read(b"12345678", 8, true), b"\n");
        assert_eq!(read(b"123456789", 0, true), b"12345678");
        assert_eq!(read(b"", 0, true), b"\n");
        assert_eq!(read(b"ab", 3, true), b"");
    }

    #[test]
    fn the_last_line_has_an_end_only_with_eol() {
        assert!(line_has_eol(1, 2, 0, 0, 0, 0));
        assert!(!line_has_eol(2, 2, 0, 0, 0, 0));
        assert!(line_has_eol(2, 2, 0, 0, 1, 0));
    }

    #[test]
    fn matches_with_one_id_and_other_captures_stay_apart() {
        let capture = |index: u32| Capture {
            node: Node {
                context: [index, 0, 0, 0],
                id: ptr::null(),
                tree: ptr::null(),
            },
            index,
        };
        let mut cache = MatchCaptureCache::default();
        for items in [[capture(1), capture(2)], [capture(1), capture(3)]] {
            let kept = cache.get_or_insert_with(7, |kept| kept == items, false, || items.into());
            assert!(*kept == items);
        }
    }

    #[test]
    fn match_capture_cache_shares_rc_across_captures_and_evicts_on_last() {
        let dummy = |index: u32| Capture {
            node: Node {
                context: [index, 0, 0, 0],
                id: ptr::null(),
                tree: ptr::null(),
            },
            index,
        };
        let mut cache = MatchCaptureCache::default();
        let a_items: Vec<Capture> = (0..8).map(dummy).collect();
        let b_items: Vec<Capture> = (10..15).map(dummy).collect();

        let mut builds_a = 0usize;
        let a0 = cache.get_or_insert_with(
            1,
            |kept| kept == a_items,
            false,
            || {
                builds_a += 1;
                std::rc::Rc::from(a_items.as_slice())
            },
        );
        let a1 = cache.get_or_insert_with(
            1,
            |kept| kept == a_items,
            false,
            || {
                builds_a += 1;
                std::rc::Rc::from(a_items.as_slice())
            },
        );
        assert!(std::rc::Rc::ptr_eq(&a0, &a1));
        assert_eq!(builds_a, 1);

        // Interleaved match B spills A to overflow without forcing reallocation on either match.
        let mut builds_b = 0usize;
        let b0 = cache.get_or_insert_with(
            2,
            |kept| kept == b_items,
            false,
            || {
                builds_b += 1;
                std::rc::Rc::from(b_items.as_slice())
            },
        );
        let a_last = cache.get_or_insert_with(
            1,
            |kept| kept == a_items,
            true,
            || {
                builds_a += 1;
                std::rc::Rc::from(a_items.as_slice())
            },
        );
        let b_last = cache.get_or_insert_with(
            2,
            |kept| kept == b_items,
            true,
            || {
                builds_b += 1;
                std::rc::Rc::from(b_items.as_slice())
            },
        );
        assert!(std::rc::Rc::ptr_eq(&a0, &a_last));
        assert!(std::rc::Rc::ptr_eq(&b0, &b_last));
        assert_eq!(builds_a, 1);
        assert_eq!(builds_b, 1);
        assert!(cache.last.is_none());
        assert!(cache.overflow.is_empty());
    }
}
