//! Centralized `Tree-sitter` external C bindings.

use crate::lua::converter::treesitter::{
    Edit, Input, Logger, Node, ParseOptions, Point, PredicateStep, QueryMatch, Range,
    language::Metadata,
};
use core::ffi::c_void;

#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C-unwind" {
    pub(crate) fn ts_language_abi_version(language: *const c_void) -> u32;
    pub(crate) fn ts_language_field_count(language: *const c_void) -> u32;
    pub(crate) fn ts_language_field_name_for_id(language: *const c_void, id: u16) -> *const u8;
    pub(crate) fn ts_language_is_wasm(language: *const c_void) -> bool;
    pub(crate) fn ts_language_metadata(language: *const c_void) -> *const Metadata;
    pub(crate) fn ts_language_state_count(language: *const c_void) -> u32;
    pub(crate) fn ts_language_subtypes(
        language: *const c_void,
        symbol: u16,
        length: *mut u32,
    ) -> *const u16;
    pub(crate) fn ts_language_supertypes(language: *const c_void, length: *mut u32) -> *const u16;
    pub(crate) fn ts_language_symbol_count(language: *const c_void) -> u32;
    pub(crate) fn ts_language_symbol_name(language: *const c_void, symbol: u16) -> *const u8;
    pub(crate) fn ts_language_symbol_type(language: *const c_void, symbol: u16) -> i32;
    pub(crate) fn ts_node_child(node: Node, index: u32) -> Node;
    pub(crate) fn ts_node_child_count(node: Node) -> u32;
    pub(crate) fn ts_node_child_with_descendant(node: Node, descendant: Node) -> Node;
    pub(crate) fn ts_node_descendant_count(node: Node) -> u32;
    pub(crate) fn ts_node_descendant_for_point_range(node: Node, start: Point, end: Point) -> Node;
    pub(crate) fn ts_node_end_byte(node: Node) -> u32;
    pub(crate) fn ts_node_end_point(node: Node) -> Point;
    pub(crate) fn ts_node_eq(left: Node, right: Node) -> bool;
    pub(crate) fn ts_node_field_name_for_child(node: Node, index: u32) -> *const u8;
    pub(crate) fn ts_node_has_changes(node: Node) -> bool;
    pub(crate) fn ts_node_has_error(node: Node) -> bool;
    pub(crate) fn ts_node_is_extra(node: Node) -> bool;
    pub(crate) fn ts_node_is_missing(node: Node) -> bool;
    pub(crate) fn ts_node_is_named(node: Node) -> bool;
    pub(crate) fn ts_node_is_null(node: Node) -> bool;
    pub(crate) fn ts_node_named_child(node: Node, index: u32) -> Node;
    pub(crate) fn ts_node_named_child_count(node: Node) -> u32;
    pub(crate) fn ts_node_named_descendant_for_point_range(
        node: Node,
        start: Point,
        end: Point,
    ) -> Node;
    pub(crate) fn ts_node_next_named_sibling(node: Node) -> Node;
    pub(crate) fn ts_node_next_sibling(node: Node) -> Node;
    pub(crate) fn ts_node_parent(node: Node) -> Node;
    pub(crate) fn ts_node_prev_named_sibling(node: Node) -> Node;
    pub(crate) fn ts_node_prev_sibling(node: Node) -> Node;
    pub(crate) fn ts_node_start_byte(node: Node) -> u32;
    pub(crate) fn ts_node_start_point(node: Node) -> Point;
    pub(crate) fn ts_node_string(node: Node) -> *mut u8;
    pub(crate) fn ts_node_symbol(node: Node) -> u16;
    pub(crate) fn ts_node_type(node: Node) -> *const u8;
    pub(crate) fn ts_parser_delete(parser: *mut c_void);
    pub(crate) fn ts_parser_included_ranges(
        parser: *const c_void,
        length: *mut u32,
    ) -> *const Range;
    pub(crate) fn ts_parser_language(parser: *const c_void) -> *const c_void;
    pub(crate) fn ts_parser_logger(parser: *const c_void) -> Logger;
    pub(crate) fn ts_parser_new() -> *mut c_void;
    pub(crate) fn ts_parser_parse(
        parser: *mut c_void,
        old_tree: *const c_void,
        input: Input,
    ) -> *mut c_void;
    pub(crate) fn ts_parser_parse_string(
        parser: *mut c_void,
        old_tree: *const c_void,
        text: *const u8,
        length: u32,
    ) -> *mut c_void;
    pub(crate) fn ts_parser_parse_with_options(
        parser: *mut c_void,
        old_tree: *const c_void,
        input: Input,
        options: ParseOptions,
    ) -> *mut c_void;
    pub(crate) fn ts_parser_reset(parser: *mut c_void);
    pub(crate) fn ts_parser_set_included_ranges(
        parser: *mut c_void,
        ranges: *const Range,
        length: u32,
    ) -> bool;
    pub(crate) fn ts_parser_set_language(parser: *mut c_void, language: *const c_void) -> bool;
    pub(crate) fn ts_parser_set_logger(parser: *mut c_void, logger: Logger);
    pub(crate) fn ts_query_capture_count(query: *const c_void) -> u32;
    pub(crate) fn ts_query_capture_name_for_id(
        query: *const c_void,
        id: u32,
        length: *mut u32,
    ) -> *const u8;
    pub(crate) fn ts_query_cursor_delete(cursor: *mut c_void);
    pub(crate) fn ts_query_cursor_exec(cursor: *mut c_void, query: *const c_void, node: Node);
    pub(crate) fn ts_query_cursor_new() -> *mut c_void;
    pub(crate) fn ts_query_cursor_next_capture(
        cursor: *mut c_void,
        matched: *mut QueryMatch,
        index: *mut u32,
    ) -> bool;
    pub(crate) fn ts_query_cursor_next_match(cursor: *mut c_void, matched: *mut QueryMatch)
    -> bool;
    pub(crate) fn ts_query_cursor_remove_match(cursor: *mut c_void, id: u32);
    pub(crate) fn ts_query_cursor_set_match_limit(cursor: *mut c_void, limit: u32);
    pub(crate) fn ts_query_cursor_set_max_start_depth(cursor: *mut c_void, depth: u32);
    pub(crate) fn ts_query_cursor_set_point_range(
        cursor: *mut c_void,
        start: Point,
        end: Point,
    ) -> bool;
    pub(crate) fn ts_query_delete(query: *mut c_void);
    pub(crate) fn ts_query_disable_capture(query: *mut c_void, name: *const u8, length: u32);
    pub(crate) fn ts_query_disable_pattern(query: *mut c_void, index: u32);
    pub(crate) fn ts_query_new(
        language: *const c_void,
        source: *const u8,
        length: u32,
        offset: *mut u32,
        kind: *mut i32,
    ) -> *mut c_void;
    pub(crate) fn ts_query_pattern_count(query: *const c_void) -> u32;
    pub(crate) fn ts_query_predicates_for_pattern(
        query: *const c_void,
        index: u32,
        length: *mut u32,
    ) -> *const PredicateStep;
    pub(crate) fn ts_query_string_value_for_id(
        query: *const c_void,
        id: u32,
        length: *mut u32,
    ) -> *const u8;
    pub(crate) fn ts_set_allocator(
        malloc: unsafe extern "C" fn(usize) -> *mut c_void,
        calloc: unsafe extern "C" fn(usize, usize) -> *mut c_void,
        realloc: unsafe extern "C" fn(*mut c_void, usize) -> *mut c_void,
        free: unsafe extern "C" fn(*mut c_void),
    );
    pub(crate) fn ts_tree_copy(tree: *const c_void) -> *mut c_void;
    pub(crate) fn ts_tree_delete(tree: *mut c_void);
    pub(crate) fn ts_tree_edit(tree: *mut c_void, edit: *const Edit);
    pub(crate) fn ts_tree_get_changed_ranges(
        old_tree: *const c_void,
        new_tree: *const c_void,
        length: *mut u32,
    ) -> *mut Range;
    pub(crate) fn ts_tree_included_ranges(tree: *const c_void, length: *mut u32) -> *mut Range;
    pub(crate) fn ts_tree_root_node(tree: *const c_void) -> Node;
}
