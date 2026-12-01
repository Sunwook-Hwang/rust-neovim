//! Centralized `Tree-sitter` external C bindings.

use core::ffi::c_void;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Node {
    pub(crate) context: [u32; 4],
    pub(crate) id: *const c_void,
    pub(crate) tree: *const c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Point {
    pub(crate) row: u32,
    pub(crate) column: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Range {
    pub(crate) start: Point,
    pub(crate) end: Point,
    pub(crate) start_byte: u32,
    pub(crate) end_byte: u32,
}

#[repr(C)]
pub(crate) struct Edit {
    pub(crate) start_byte: u32,
    pub(crate) old_end_byte: u32,
    pub(crate) new_end_byte: u32,
    pub(crate) start: Point,
    pub(crate) old_end: Point,
    pub(crate) new_end: Point,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Logger {
    pub(crate) payload: *mut c_void,
    pub(crate) callback: Option<unsafe extern "C-unwind" fn(*mut c_void, i32, *const u8)>,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Capture {
    pub(crate) node: Node,
    pub(crate) index: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct QueryMatch {
    pub(crate) id: u32,
    pub(crate) pattern: u16,
    pub(crate) count: u16,
    pub(crate) captures: *const Capture,
}

#[repr(C)]
pub(crate) struct PredicateStep {
    pub(crate) kind: i32,
    pub(crate) value: u32,
}

#[repr(C)]
pub(crate) struct Input {
    pub(crate) payload: *mut c_void,
    pub(crate) read: unsafe extern "C" fn(*mut c_void, u32, Point, *mut u32) -> *const u8,
    pub(crate) encoding: i32,
    pub(crate) decode: Option<unsafe extern "C" fn(*const u8, u32, *mut i32) -> u32>,
}

#[repr(C)]
pub(crate) struct ParseState {
    pub(crate) payload: *mut c_void,
    pub(crate) offset: u32,
    pub(crate) error: bool,
}

#[repr(C)]
pub(crate) struct ParseOptions {
    pub(crate) payload: *mut c_void,
    pub(crate) progress: unsafe extern "C" fn(*mut ParseState) -> bool,
}

#[repr(C)]
pub(crate) struct Metadata {
    pub(crate) major: u8,
    pub(crate) minor: u8,
    pub(crate) patch: u8,
}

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

/// Verified `buf_T` field offsets shared by Lua and native Tree-sitter input callbacks.
pub(crate) const BUF_ML_LINE_COUNT: usize = 8;
pub(crate) const BUF_P_BIN: usize = 10136;
pub(crate) const BUF_P_FIXEOL: usize = 10384;
pub(crate) const BUF_P_EOL: usize = 10380;
pub(crate) const BUF_NO_EOL_LNUM: usize = 11100;

const INPUT_BUFFER_SIZE: usize = 4096;
static mut INPUT_BUFFER: [u8; INPUT_BUFFER_SIZE] = [0; INPUT_BUFFER_SIZE];

/// Returns whether line `number` (1-based) in a `count`-line buffer has a trailing `\n`.
#[inline]
pub(crate) fn line_has_eol(
    number: i32,
    count: i32,
    binary: i32,
    fixed: i32,
    eol: i32,
    no_eol: i32,
) -> bool {
    number != count || (binary == 0 && fixed != 0) || (number != no_eol && eol != 0)
}

/// Packs consecutive buffer lines into `output[..capacity]`, translating embedded `\n` to `\0`.
///
/// # Safety
/// `output` must be valid for writes of `capacity` bytes; each `get_line` result must be valid
/// for reads of its returned length.
pub(crate) unsafe fn pack_lines_into_chunk<F, E>(
    mut row: i32,
    mut col: usize,
    count: i32,
    mut get_line: F,
    has_eol: E,
    output: *mut u8,
    capacity: usize,
) -> usize
where
    F: FnMut(i32) -> (*const u8, usize),
    E: Fn(i32) -> bool,
{
    // SAFETY: caller upholds `output` capacity and `get_line` slice validity.
    unsafe {
        if row >= count {
            return 0;
        }
        let mut written = 0usize;
        while row < count && written < capacity {
            let number = row.wrapping_add(1);
            let (text, length) = get_line(number);
            if col > length {
                break;
            }
            let avail = length - col;
            let copy = avail.min(capacity - written);
            if copy > 0 {
                let dst = output.add(written);
                core::ptr::copy_nonoverlapping(text.add(col), dst, copy);
                let mut p = dst;
                let mut rem = copy;
                while rem > 0 {
                    let found =
                        crate::ffi::libc_ext::memchr(p.cast(), i32::from(b'\n'), rem).cast::<u8>();
                    if found.is_null() {
                        break;
                    }
                    *found = 0;
                    let advance = found.offset_from(p) as usize + 1;
                    p = found.add(1);
                    rem -= advance;
                }
                written += copy;
            }
            if copy < avail {
                break;
            }
            if has_eol(number) {
                if written < capacity {
                    *output.add(written) = b'\n';
                    written += 1;
                } else {
                    break;
                }
            }
            row += 1;
            col = 0;
        }
        written
    }
}

/// # Safety
/// Buffer and `capacity`-byte output belong to Native; offsets are verified against `buf_T`.
pub(crate) unsafe fn reovim_ts_input_chunk(
    buffer: *mut c_void,
    position: Point,
    bytes_read: *mut u32,
    output: *mut u8,
    capacity: usize,
) -> *const u8 {
    // SAFETY: `buffer` is a live `buf_T *` on the main thread; `bytes_read` and `output` are writable.
    unsafe {
        let count = *buffer.byte_add(BUF_ML_LINE_COUNT).cast::<i32>();
        if position.row as i32 >= count {
            *bytes_read = 0;
            return c"".as_ptr().cast();
        }
        let binary = *buffer.byte_add(BUF_P_BIN).cast::<i32>();
        let fixed = *buffer.byte_add(BUF_P_FIXEOL).cast::<i32>();
        let eol = *buffer.byte_add(BUF_P_EOL).cast::<i32>();
        let no_eol = *buffer.byte_add(BUF_NO_EOL_LNUM).cast::<i32>();

        let written = pack_lines_into_chunk(
            position.row as i32,
            position.column as usize,
            count,
            |number| {
                let (text, length) = crate::storage::memline::ml_get_with_length(
                    buffer,
                    number,
                    crate::host_tables::memline(),
                );
                (text.cast_const(), length.max(0) as usize)
            },
            |number| line_has_eol(number, count, binary, fixed, eol, no_eol),
            output,
            capacity,
        );
        *bytes_read = written as u32;
        if written == 0 {
            c"".as_ptr().cast()
        } else {
            output
        }
    }
}

/// Shared Tree-sitter `TSInput::read` callback reading directly from a `buf_T *`.
///
/// # Safety
/// `payload` must be a live `buf_T *` on the editor main thread and `bytes_read` writable.
pub(crate) unsafe extern "C" fn input_cb(
    payload: *mut c_void,
    _byte_index: u32,
    position: Point,
    bytes_read: *mut u32,
) -> *const u8 {
    // SAFETY: synchronous main-thread parse; `INPUT_BUFFER` is exclusive to this callback.
    unsafe {
        reovim_ts_input_chunk(
            payload,
            position,
            bytes_read,
            (&raw mut INPUT_BUFFER).cast(),
            INPUT_BUFFER_SIZE,
        )
    }
}

/// # Safety
/// Payload has the two Native parser callback `u64` timing fields (`[start_ns, budget_ns]`).
#[inline(always)]
pub unsafe extern "C" fn reovim_ts_parser_progress(
    payload: *const u64,
    clock: unsafe extern "C" fn() -> u64,
) -> bool {
    // SAFETY: `payload` points to two readable `u64` fields (`start_ns`, `budget_ns`).
    unsafe { clock().wrapping_sub(*payload) >= *payload.add(1) }
}

/// Shared Tree-sitter `TSParseOptions::progress_callback`.
///
/// # Safety
/// `state` must be non-null with `state.payload` pointing to `[start_ns, budget_ns]`.
pub(crate) unsafe extern "C" fn parser_progress(state: *mut ParseState) -> bool {
    // SAFETY: `state` and `state.payload` follow Tree-sitter progress callback ABI.
    unsafe { reovim_ts_parser_progress((*state).payload.cast(), crate::os_time::reovim_os_hrtime) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noeol_last_line_omits_trailing_newline() {
        let lines: [&[u8]; 2] = [b"alpha", b"beta"];
        let mut out = [0u8; 64];
        // Buffer has `noeol` (`eol == 0`, `fixed == 0`): line 1 gets `\n`, last line does not.
        // SAFETY: `out` has 64 writable bytes and `lines` entries are valid byte slices.
        let n = unsafe {
            pack_lines_into_chunk(
                0,
                0,
                2,
                |num| {
                    let s = lines[(num - 1) as usize];
                    (s.as_ptr(), s.len())
                },
                |num| line_has_eol(num, 2, 0, 0, 0, 0),
                out.as_mut_ptr(),
                out.len(),
            )
        };
        assert_eq!(&out[..n], b"alpha\nbeta");

        // With `eol == 1`, last line includes trailing `\n`.
        // SAFETY: `out` has 64 writable bytes and `lines` entries are valid byte slices.
        let n_eol = unsafe {
            pack_lines_into_chunk(
                0,
                0,
                2,
                |num| {
                    let s = lines[(num - 1) as usize];
                    (s.as_ptr(), s.len())
                },
                |num| line_has_eol(num, 2, 0, 0, 1, 0),
                out.as_mut_ptr(),
                out.len(),
            )
        };
        assert_eq!(&out[..n_eol], b"alpha\nbeta\n");
    }
}
