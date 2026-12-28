//! Centralized `Tree-sitter` external C bindings.

use core::ffi::c_void;
use reovim_base::SyncCell;

#[repr(C)]
#[derive(Clone, Copy)]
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
#[derive(Clone, Copy)]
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

#[allow(clashing_extern_declarations, dead_code)]
unsafe extern "C-unwind" {
    pub fn ts_language_abi_version(language: *const c_void) -> u32;
    pub fn ts_language_field_count(language: *const c_void) -> u32;
    pub fn ts_language_field_name_for_id(language: *const c_void, id: u16) -> *const u8;
    pub fn ts_language_is_wasm(language: *const c_void) -> bool;
    pub fn ts_language_metadata(language: *const c_void) -> *const Metadata;
    pub fn ts_language_state_count(language: *const c_void) -> u32;
    pub fn ts_language_subtypes(
        language: *const c_void,
        symbol: u16,
        length: *mut u32,
    ) -> *const u16;
    pub fn ts_language_supertypes(language: *const c_void, length: *mut u32) -> *const u16;
    pub fn ts_language_symbol_count(language: *const c_void) -> u32;
    pub fn ts_language_symbol_name(language: *const c_void, symbol: u16) -> *const u8;
    pub fn ts_language_symbol_type(language: *const c_void, symbol: u16) -> i32;
    pub fn ts_node_child(node: Node, index: u32) -> Node;
    pub fn ts_node_child_count(node: Node) -> u32;
    pub fn ts_node_child_with_descendant(node: Node, descendant: Node) -> Node;
    pub fn ts_node_descendant_count(node: Node) -> u32;
    pub fn ts_node_descendant_for_point_range(node: Node, start: Point, end: Point) -> Node;
    pub fn ts_node_end_byte(node: Node) -> u32;
    pub fn ts_node_end_point(node: Node) -> Point;
    pub fn ts_node_eq(left: Node, right: Node) -> bool;
    pub fn ts_node_field_name_for_child(node: Node, index: u32) -> *const u8;
    pub fn ts_node_has_changes(node: Node) -> bool;
    pub fn ts_node_has_error(node: Node) -> bool;
    pub fn ts_node_is_extra(node: Node) -> bool;
    pub fn ts_node_is_missing(node: Node) -> bool;
    pub fn ts_node_is_named(node: Node) -> bool;
    pub fn ts_node_is_null(node: Node) -> bool;
    pub fn ts_node_named_child(node: Node, index: u32) -> Node;
    pub fn ts_node_named_child_count(node: Node) -> u32;
    pub fn ts_node_named_descendant_for_point_range(node: Node, start: Point, end: Point) -> Node;
    pub fn ts_node_next_named_sibling(node: Node) -> Node;
    pub fn ts_node_next_sibling(node: Node) -> Node;
    pub fn ts_node_parent(node: Node) -> Node;
    pub fn ts_node_prev_named_sibling(node: Node) -> Node;
    pub fn ts_node_prev_sibling(node: Node) -> Node;
    pub fn ts_node_start_byte(node: Node) -> u32;
    pub fn ts_node_start_point(node: Node) -> Point;
    pub fn ts_node_string(node: Node) -> *mut u8;
    pub fn ts_node_symbol(node: Node) -> u16;
    pub fn ts_node_type(node: Node) -> *const u8;
    pub fn ts_parser_delete(parser: *mut c_void);
    pub fn ts_parser_included_ranges(parser: *const c_void, length: *mut u32) -> *const Range;
    pub fn ts_parser_language(parser: *const c_void) -> *const c_void;
    pub fn ts_parser_logger(parser: *const c_void) -> Logger;
    pub fn ts_parser_new() -> *mut c_void;
    pub fn ts_parser_parse(
        parser: *mut c_void,
        old_tree: *const c_void,
        input: Input,
    ) -> *mut c_void;
    pub fn ts_parser_parse_string(
        parser: *mut c_void,
        old_tree: *const c_void,
        text: *const u8,
        length: u32,
    ) -> *mut c_void;
    pub fn ts_parser_parse_with_options(
        parser: *mut c_void,
        old_tree: *const c_void,
        input: Input,
        options: ParseOptions,
    ) -> *mut c_void;
    pub fn ts_parser_reset(parser: *mut c_void);
    pub fn ts_parser_set_included_ranges(
        parser: *mut c_void,
        ranges: *const Range,
        length: u32,
    ) -> bool;
    pub fn ts_parser_set_language(parser: *mut c_void, language: *const c_void) -> bool;
    pub fn ts_parser_set_logger(parser: *mut c_void, logger: Logger);
    pub fn ts_query_capture_count(query: *const c_void) -> u32;
    pub fn ts_query_capture_name_for_id(
        query: *const c_void,
        id: u32,
        length: *mut u32,
    ) -> *const u8;
    pub fn ts_query_cursor_delete(cursor: *mut c_void);
    pub fn ts_query_cursor_exec(cursor: *mut c_void, query: *const c_void, node: Node);
    pub fn ts_query_cursor_new() -> *mut c_void;
    pub fn ts_query_cursor_next_capture(
        cursor: *mut c_void,
        matched: *mut QueryMatch,
        index: *mut u32,
    ) -> bool;
    pub fn ts_query_cursor_next_match(cursor: *mut c_void, matched: *mut QueryMatch) -> bool;
    pub fn ts_query_cursor_remove_match(cursor: *mut c_void, id: u32);
    pub fn ts_query_cursor_set_match_limit(cursor: *mut c_void, limit: u32);
    pub fn ts_query_cursor_set_max_start_depth(cursor: *mut c_void, depth: u32);
    pub fn ts_query_cursor_set_point_range(cursor: *mut c_void, start: Point, end: Point) -> bool;
    pub fn ts_query_delete(query: *mut c_void);
    pub fn ts_query_disable_capture(query: *mut c_void, name: *const u8, length: u32);
    pub fn ts_query_disable_pattern(query: *mut c_void, index: u32);
    pub fn ts_query_new(
        language: *const c_void,
        source: *const u8,
        length: u32,
        offset: *mut u32,
        kind: *mut i32,
    ) -> *mut c_void;
    pub fn ts_query_pattern_count(query: *const c_void) -> u32;
    pub fn ts_query_predicates_for_pattern(
        query: *const c_void,
        index: u32,
        length: *mut u32,
    ) -> *const PredicateStep;
    pub fn ts_query_string_value_for_id(
        query: *const c_void,
        id: u32,
        length: *mut u32,
    ) -> *const u8;
    pub fn ts_set_allocator(
        malloc: unsafe extern "C" fn(usize) -> *mut c_void,
        calloc: unsafe extern "C" fn(usize, usize) -> *mut c_void,
        realloc: unsafe extern "C" fn(*mut c_void, usize) -> *mut c_void,
        free: unsafe extern "C" fn(*mut c_void),
    );
    pub fn ts_tree_copy(tree: *const c_void) -> *mut c_void;
    pub fn ts_tree_delete(tree: *mut c_void);
    pub fn ts_tree_edit(tree: *mut c_void, edit: *const Edit);
    pub fn ts_tree_get_changed_ranges(
        old_tree: *const c_void,
        new_tree: *const c_void,
        length: *mut u32,
    ) -> *mut Range;
    pub fn ts_tree_included_ranges(tree: *const c_void, length: *mut u32) -> *mut Range;
    pub fn ts_tree_root_node(tree: *const c_void) -> Node;
}

/// Verified `buf_T` field offsets shared by Lua and native Tree-sitter input callbacks.
pub const BUF_ML_LINE_COUNT: usize = 8;
pub const BUF_P_BIN: usize = 10136;
pub const BUF_P_FIXEOL: usize = 10384;
pub const BUF_P_EOL: usize = 10380;
pub const BUF_NO_EOL_LNUM: usize = 11100;

const INPUT_BUFFER_SIZE: usize = 4096;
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

/// Pack buffer lines into `output` starting at `(row, col)`, translating embedded `\n` to NUL,
/// without letting line slices escape their reader closure.
pub fn pack_lines_into_chunk_with<F, E>(
    mut row: i32,
    mut col: usize,
    count: i32,
    mut with_line: F,
    has_eol: E,
    output: &mut [u8],
) -> usize
where
    F: FnMut(i32, &mut dyn FnMut(&[u8]) -> bool),
    E: Fn(i32) -> bool,
{
    if row >= count {
        return 0;
    }
    let capacity = output.len();
    let mut written = 0usize;
    while row < count && written < capacity {
        let number = row.wrapping_add(1);
        let mut keep_going = false;
        with_line(number, &mut |text| {
            let length = text.len();
            if col > length {
                return false;
            }
            let avail = length - col;
            let copy = avail.min(capacity - written);
            if copy > 0 {
                let dst = &mut output[written..written + copy];
                dst.copy_from_slice(&text[col..col + copy]);
                let mut offset = 0;
                while let Some(pos) = memchr::memchr(b'\n', &dst[offset..]) {
                    dst[offset + pos] = 0;
                    offset += pos + 1;
                }
                written += copy;
            }
            keep_going = copy == avail;
            keep_going
        });
        if !keep_going {
            break;
        }
        if has_eol(number) {
            if written < capacity {
                output[written] = b'\n';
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

/// Packs consecutive buffer lines into `output[..capacity]`, translating embedded `\n` to `\0`.
pub fn pack_lines_into_chunk<'a, F, E>(
    row: i32,
    col: usize,
    count: i32,
    mut get_line: F,
    has_eol: E,
    output: &mut [u8],
) -> usize
where
    F: FnMut(i32) -> &'a [u8],
    E: Fn(i32) -> bool,
{
    pack_lines_into_chunk_with(
        row,
        col,
        count,
        |number, f| {
            let _ = f(get_line(number));
        },
        has_eol,
        output,
    )
}

/// Packs buffer lines for Tree-sitter's `TSInput::read` callback into `output`, returning bytes written.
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
    let binary = live_buf.read(buf::BINARY);
    let fixed = live_buf.read(buf::FIXEOL);
    let eol = live_buf.read(buf::EOL);
    let no_eol = live_buf.read(buf::NOEOL_LINE);

    pack_lines_into_chunk_with(
        position.row as i32,
        position.column as usize,
        count,
        |number, copy| {
            crate::storage::memline::with_buf_line(live_buf, number, |line| {
                copy(line);
            });
        },
        |number| line_has_eol(number, count, binary, fixed, eol, no_eol),
        output,
    )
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

/// # Safety
/// Payload has the two Native parser callback `u64` timing fields (`[start_ns, budget_ns]`).
#[inline(always)]
pub unsafe extern "C" fn reovim_ts_parser_progress(
    payload: *const u64,
    clock: unsafe extern "C" fn() -> u64,
) -> bool {
    // SAFETY: `payload` points to two readable `u64` fields (`start_ns`, `budget_ns`).
    unsafe { ts_parser_progress_exceeded(*payload, *payload.add(1), clock()) }
}

/// Shared Tree-sitter `TSParseOptions::progress_callback`.
///
/// # Safety
/// `state` must be non-null with `state.payload` pointing to `[start_ns, budget_ns]`.
pub unsafe extern "C" fn parser_progress(state: *mut ParseState) -> bool {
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
        let n = pack_lines_into_chunk(
            0,
            0,
            2,
            |num| lines[(num - 1) as usize],
            |num| line_has_eol(num, 2, 0, 0, 0, 0),
            &mut out,
        );
        assert_eq!(&out[..n], b"alpha\nbeta");

        // With `eol == 1`, last line includes trailing `\n`.
        let n_eol = pack_lines_into_chunk(
            0,
            0,
            2,
            |num| lines[(num - 1) as usize],
            |num| line_has_eol(num, 2, 0, 0, 1, 0),
            &mut out,
        );
        assert_eq!(&out[..n_eol], b"alpha\nbeta\n");
    }
}
