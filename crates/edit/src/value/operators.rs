//! Operators (ops.c).
#[path = "operators_retired.rs"]
pub mod retired;
use crate::value::mbyte::Position;
use core::cell::Cell;
use core::ffi::c_void;
use core::ptr;
use retired::ops_hf;

const EMPTY_REDO_VISUAL: RedoVisual = RedoVisual {
    rv_mode: 0,
    rv_line_count: 0,
    rv_vcol: 0,
    rv_count: 0,
    rv_arg: 0,
};

std::thread_local! {
    /// Safe Rust thread-local state for redoing Visual-mode operators, replacing the
    /// `reovim_redo_VIsual` `SyncCell<RedoVisual>` global.
    static REDO_VISUAL: Cell<RedoVisual> = const { Cell::new(EMPTY_REDO_VISUAL) };
}

fn redo_visual_get() -> RedoVisual {
    REDO_VISUAL.with(Cell::get)
}

fn redo_visual_set(rv: RedoVisual) {
    REDO_VISUAL.with(|cell| cell.set(rv));
}

/// Unwind-safe RAII guard that snapshots and restores `REDO_VISUAL` around `'operatorfunc'`.
struct RedoVisualGuard {
    saved: RedoVisual,
}

impl RedoVisualGuard {
    fn save() -> Self {
        Self {
            saved: redo_visual_get(),
        }
    }
}

/// Safe Rust line builder that assembles edited buffer lines in a `Vec<u8>` and hands off a
/// NUL-terminated `xmalloc` buffer to `ml_replace` at a single centralized FFI boundary.
pub(crate) struct XmallocLineBuf(Vec<u8>);

impl XmallocLineBuf {
    pub(crate) fn with_capacity(cap: usize) -> Self {
        Self(Vec::with_capacity(cap))
    }

    pub(crate) fn from_slice(bytes: &[u8]) -> Self {
        Self(bytes.to_vec())
    }

    pub(crate) fn from_vec(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    pub(crate) fn push_slice(&mut self, bytes: &[u8]) {
        self.0.extend_from_slice(bytes);
    }

    pub(crate) fn push_repeat(&mut self, byte: u8, count: usize) {
        self.0.resize(self.0.len() + count, byte);
    }

    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }

    #[cfg(test)]
    pub(crate) fn as_slice(&self) -> &[u8] {
        &self.0
    }

    /// Allocates a NUL-terminated `xmalloc` buffer containing the assembled bytes for `ml_replace`.
    pub(crate) fn into_xmalloc_cstr(self) -> *mut u8 {
        let len = self.0.len();
        // SAFETY: `xmalloc` returns a freshly allocated, non-overlapping writable buffer of `len + 1` bytes.
        unsafe {
            let ptr = crate::foundations::memory_retired::xmalloc(len + 1).cast::<u8>();
            ptr::copy_nonoverlapping(self.0.as_ptr(), ptr, len);
            *ptr.add(len) = 0;
            ptr
        }
    }
}

/// Pure Safe Rust builder for right-shifted block lines in `shift_block`.
fn build_shift_right_line(
    old_line: &[u8],
    prefix_len: usize,
    tabs: usize,
    spaces: usize,
    tail_offset: usize,
) -> XmallocLineBuf {
    let tail = old_line.get(tail_offset..).unwrap_or(&[]);
    let mut out = XmallocLineBuf::with_capacity(prefix_len + tabs + spaces + tail.len());
    out.push_slice(&old_line[..prefix_len.min(old_line.len())]);
    out.push_repeat(TAB, tabs);
    out.push_repeat(b' ', spaces);
    out.push_slice(tail);
    out
}

/// Pure Safe Rust builder for joined lines in `do_join`, assembling the merged line in
/// `XmallocLineBuf` while recording `(col_amount, spaces_removed)` mark-shift tuples.
struct JoinLineBuilder {
    buf: XmallocLineBuf,
    shifts: Vec<(i32, i32)>,
}

impl JoinLineBuilder {
    fn with_count(count: usize) -> Self {
        Self {
            buf: XmallocLineBuf::with_capacity(0),
            shifts: Vec::with_capacity(count),
        }
    }

    fn push_segment(&mut self, trimmed_line: &[u8], spaces: i32, trimmed_prefix: i32) {
        let offset_before_spaces = self.buf.len() as i32;
        if spaces > 0 {
            self.buf.push_repeat(b' ', spaces as usize);
        }
        self.buf.push_slice(trimmed_line);
        let spaces_removed = trimmed_prefix - spaces;
        let col_amount = offset_before_spaces - spaces_removed;
        self.shifts.push((col_amount, spaces_removed));
    }

    fn len(&self) -> usize {
        self.buf.len()
    }

    fn finish(self) -> (XmallocLineBuf, Vec<(i32, i32)>) {
        (self.buf, self.shifts)
    }
}

/// Result of assembling a block-mode replacement line in `op_replace`.
struct BlockReplaceLine {
    line: XmallocLineBuf,
    /// Trailing split line (NUL-terminated) when replacing with a literal CR/NL split.
    split_tail: Option<Vec<u8>>,
    newrows: i32,
    newcols: i32,
}

/// Input specification for assembling a block-mode replacement line in `op_replace`.
struct BlockReplaceSpec<'a> {
    old_line: &'a [u8],
    textcol: usize,
    textlen: usize,
    startspaces: usize,
    endspaces: usize,
    is_short: bool,
    replace_chars: bool,
    replacement_char: &'a [u8],
    num_chars: i32,
}

/// Pure Safe Rust builder for block-mode `op_replace` lines.
fn build_block_replace_line(spec: BlockReplaceSpec<'_>) -> BlockReplaceLine {
    let prefix_end = spec.textcol.min(spec.old_line.len());
    let tail_start = (spec.textcol + spec.textlen).min(spec.old_line.len());
    let tail = &spec.old_line[tail_start..];
    let repeat_count = spec.num_chars.max(0) as usize;

    if spec.replace_chars {
        let mut out = XmallocLineBuf::with_capacity(
            prefix_end
                + spec.startspaces
                + repeat_count * spec.replacement_char.len()
                + if spec.is_short {
                    0
                } else {
                    spec.endspaces + tail.len()
                },
        );
        out.push_slice(&spec.old_line[..prefix_end]);
        out.push_repeat(b' ', spec.startspaces);
        for _ in 0..repeat_count {
            out.push_slice(spec.replacement_char);
        }
        let newp_len = out.len() + if spec.is_short { 0 } else { spec.endspaces };
        if !spec.is_short {
            out.push_repeat(b' ', spec.endspaces);
            out.push_slice(tail);
        }
        BlockReplaceLine {
            line: out,
            split_tail: None,
            newrows: 0,
            newcols: (newp_len - spec.textcol) as i32,
        }
    } else {
        let mut out = XmallocLineBuf::with_capacity(prefix_end + spec.startspaces);
        out.push_slice(&spec.old_line[..prefix_end]);
        out.push_repeat(b' ', spec.startspaces);
        let mut split_tail = Vec::with_capacity(tail.len() + 1);
        split_tail.extend_from_slice(tail);
        split_tail.push(0);
        BlockReplaceLine {
            line: out,
            split_tail: Some(split_tail),
            newrows: 1,
            newcols: 0,
        }
    }
}

/// Pure Safe Rust builder for left-shifted block lines in `shift_block`.
fn build_shift_left_line(
    old_line: &[u8],
    fixedlen: usize,
    fill: usize,
    non_white_offset: usize,
) -> XmallocLineBuf {
    let tail = old_line.get(non_white_offset..).unwrap_or(&[]);
    let mut out = XmallocLineBuf::with_capacity(fixedlen + fill + tail.len());
    out.push_slice(&old_line[..fixedlen.min(old_line.len())]);
    out.push_repeat(b' ', fill);
    out.push_slice(tail);
    out
}

/// Pure Safe Rust builder for visual-block insert/append lines in `block_insert`.
/// Returns `(built_line, end_col, skipped_tab_bytes)`.
fn build_block_insert_line(
    old_line: &[u8],
    startcol: usize,
    spaces: usize,
    inserted: &[u8],
    split_tab_width: Option<usize>,
) -> (XmallocLineBuf, usize, i32) {
    let prefix_end = startcol.min(old_line.len());
    let (post_spaces, tail_start, skipped) = match split_tab_width {
        Some(ts_val) if spaces > 0 && old_line.get(prefix_end) == Some(&TAB) => {
            (ts_val.saturating_sub(spaces), prefix_end + 1, 1)
        }
        _ => (0, prefix_end, 0),
    };
    let tail = old_line.get(tail_start..).unwrap_or(&[]);
    let mut out = XmallocLineBuf::with_capacity(
        prefix_end + spaces + inserted.len() + post_spaces + tail.len(),
    );
    out.push_slice(&old_line[..prefix_end]);
    out.push_repeat(b' ', spaces);
    out.push_slice(inserted);
    out.push_repeat(b' ', post_spaces);
    let end_col = out.len();
    out.push_slice(tail);
    (out, end_col, skipped)
}

/// Pure Safe Rust builder for visual-block change continuation lines in `op_change`.
fn build_block_change_line(
    old_line: &[u8],
    textcol: usize,
    extra_spaces: usize,
    inserted: &[u8],
) -> XmallocLineBuf {
    let prefix_end = textcol.min(old_line.len());
    let tail = old_line.get(prefix_end..).unwrap_or(&[]);
    let mut out =
        XmallocLineBuf::with_capacity(prefix_end + extra_spaces + inserted.len() + tail.len());
    out.push_slice(&old_line[..prefix_end]);
    out.push_repeat(b' ', extra_spaces);
    out.push_slice(inserted);
    out.push_slice(tail);
    out
}

/// Pure Safe Rust builder for visual-block deleted lines in `op_delete`.
fn build_block_delete_line(
    old_line: &[u8],
    textcol: usize,
    textlen: usize,
    spaces: usize,
) -> XmallocLineBuf {
    let prefix_end = textcol.min(old_line.len());
    let tail_start = textcol.saturating_add(textlen).min(old_line.len());
    let tail = &old_line[tail_start..];
    let mut out = XmallocLineBuf::with_capacity(prefix_end + spaces + tail.len());
    out.push_slice(&old_line[..prefix_end]);
    out.push_repeat(b' ', spaces);
    out.push_slice(tail);
    out
}

impl Drop for RedoVisualGuard {
    fn drop(&mut self) {
        redo_visual_set(self.saved);
    }
}

macro_rules! export {
    (safe $symbol:ident,$kernel:ident,($($arg:ident:$ty:ty),*) -> $ret:ty) => {
        pub fn $symbol($($arg:$ty),*) -> $ret {
            $kernel($($arg),*)
        }
    };
    (@unsafe $symbol:ident,($($arg:ident:$ty:ty),*) -> $ret:ty, $body:expr) => {
        /// # Safety
        /// Borrowed editor objects, options, and arguments satisfy the pinned C contract.
        pub unsafe fn $symbol($($arg:$ty),*) -> $ret {
            // SAFETY: Caller passes valid editor pointers per the operators contract.
            unsafe { $body }
        }
    };
    ($symbol:ident,$kernel:ident,($($arg:ident:$ty:ty),*) -> $ret:ty) => {
        export!(@unsafe $symbol,($($arg:$ty),*) -> $ret, $kernel($($arg),*));
    };
    ($symbol:ident,($($arg:ident:$ty:ty),*) -> $ret:ty => $body:expr) => {
        export!(@unsafe $symbol,($($arg:$ty),*) -> $ret, $body);
    };
}
use crate::cursor::{field, load};

const OP_YANK: i32 = 2;
const OP_LSHIFT: i32 = 4;
const OP_RSHIFT: i32 = 5;
const OP_TILDE: i32 = 7;
const OP_REPLACE: i32 = 16;
const OP_NR_ADD: i32 = 28;
const OP_NR_SUB: i32 = 29;
const OPF_LINES: i32 = 1; // operator always works on lines
const OPF_CHANGE: i32 = 2; // operator changes text
const MT_BLOCK_WISE: i32 = 2;
const VREPLACE_FLAG: i32 = 0x200;
const CTRL_A: i32 = 1;
const CTRL_X: i32 = 24;

use crate::value::cindent::cursor;
fn opchar(op: i32, index: usize) -> i32 {
    ops_hf::opchars_table()
        .get(op as usize)
        .map_or(0, |row| i32::from(row[index] as i8))
}
fn trim_to_int(n: i64) -> i32 {
    n.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

/// Resolve a 2-character operator sequence against the 3-byte-per-entry `opchars` table.
fn resolve_op_type(table: &[[u8; 3]], char1: i32, char2: i32) -> Option<i32> {
    if char1 == i32::from(b'r') {
        return Some(OP_REPLACE);
    }
    if char1 == i32::from(b'~') {
        return Some(OP_TILDE);
    }
    if char1 == i32::from(b'g') && char2 == CTRL_A {
        return Some(OP_NR_ADD);
    }
    if char1 == i32::from(b'g') && char2 == CTRL_X {
        return Some(OP_NR_SUB);
    }
    if char1 == i32::from(b'z') && char2 == i32::from(b'y') {
        return Some(OP_YANK);
    }
    for (idx, row) in table.iter().enumerate() {
        if i32::from(row[0] as i8) == char1 && i32::from(row[1] as i8) == char2 {
            return Some(idx as i32);
        }
    }
    None
}

/// Translate a command name into an operator type.
/// Must only be called with a valid operator name!
fn get_op_type(char1: i32, char2: i32) -> i32 {
    let table = ops_hf::opchars_table();
    if let Some(op) = resolve_op_type(table, char1, char2) {
        op
    } else {
        // SAFETY: Static NUL-terminated diagnostic string for `internal_error`.
        unsafe { ops_hf::internal_error(c"get_op_type()".as_ptr().cast()) };
        table.len() as i32 - 1
    }
}
export!(safe reovim_get_op_type,get_op_type,(char1:i32,char2:i32) -> i32);

/// @return  true if operator "op" always works on whole lines.
fn op_on_lines(op: i32) -> i32 {
    opchar(op, 2) & OPF_LINES
}
pub extern "C-unwind" fn reovim_op_on_lines(op: i32) -> i32 {
    op_on_lines(op)
}

/// @return  true if operator "op" changes text.
fn op_is_change(op: i32) -> i32 {
    opchar(op, 2) & OPF_CHANGE
}
pub extern "C-unwind" fn reovim_op_is_change(op: i32) -> i32 {
    op_is_change(op)
}

/// Get first operator command character.
fn get_op_char(optype: i32) -> i32 {
    opchar(optype, 0)
}
pub extern "C-unwind" fn reovim_get_op_char(optype: i32) -> i32 {
    get_op_char(optype)
}

/// Get second operator command character.
fn get_extra_op_char(optype: i32) -> i32 {
    opchar(optype, 1)
}
pub extern "C-unwind" fn reovim_get_extra_op_char(optype: i32) -> i32 {
    get_extra_op_char(optype)
}

/// handle a shift operation
fn op_shift(oap: &mut crate::input::buffer::OperatorArguments, curs_top: bool, amount: i32) {
    let oap = core::ptr::from_mut(oap).cast::<c_void>();
    // SAFETY: `oap` is a valid `OperatorArguments` and `curwin`/`curbuf`/cursor are live.
    unsafe {
        let start: Position = load(oap, ops_hf::op_start());
        let end: Position = load(oap, ops_hf::op_end());
        let motion_type: i32 = load(oap, ops_hf::op_motion_type());
        let line_count: i32 = load(oap, ops_hf::op_line_count());
        let op_type: i32 = load(oap, ops_hf::op_type());
        let mut block_col = 0;

        if ops_hf::u_save(start.line - 1, end.line + 1) == 0 {
            return;
        }

        let cur = cursor();
        if motion_type == MT_BLOCK_WISE {
            block_col = (*cur).col;
        }

        let mut i = line_count - 1;
        while i >= 0 {
            let first_char = *ops_hf::cursor_line();
            if first_char == 0 {
                // empty line
                (*cur).col = 0;
            } else if motion_type == MT_BLOCK_WISE {
                shift_block(&mut *oap.cast(), amount);
            } else if first_char != b'#' || !ops_hf::preprocs_left() {
                // Move the line right if it doesn't start with '#', 'smartindent'
                // isn't set or 'cindent' isn't set or '#' isn't in 'cino'.
                shift_line(op_type == OP_LSHIFT, *ops_hf::shiftround() != 0, amount, 0);
            }
            (*cur).line += 1;
            i -= 1;
        }

        if motion_type == MT_BLOCK_WISE {
            (*cur).line = start.line;
            (*cur).col = block_col;
        } else if curs_top {
            // put cursor on first line, for ">>"
            (*cur).line = start.line;
            crate::input::edit::retired::entry_beginline(0x02 | 0x04); // shift_line() may have set cursor.col
        } else {
            (*cur).line -= 1; // put cursor on last line, for ":>"
        }

        // The cursor line is not in a closed fold
        ops_hf::fold_open_cursor();

        if i64::from(line_count) > *ops_hf::report() {
            ops_hf::shift_message(line_count, op_type == OP_RSHIFT, amount);
        }

        // Set "'[" and "']" marks.
        if !((*(crate::startup::globals_retired::cmdmod
            .get()
            .cast_const()
            .cast::<u8>())
        .add(8)
        .cast::<i32>()
            & 0x0040)
            != 0)
        {
            let b = *ops_hf::current_buf();
            *field::<Position>(b, ops_hf::buf_op_start()) = start;
            let op_end = field::<Position>(b, ops_hf::buf_op_end());
            (*op_end).line = end.line;
            (*op_end).col = ops_hf::line_len(end.line);
            if (*op_end).col > 0 {
                (*op_end).col -= 1;
            }
        }

        crate::storage::change::retired::changed_lines(
            *crate::startup::globals_retired::curbuf
                .get()
                .cast::<*mut c_void>(),
            start.line,
            0,
            end.line + 1,
            0,
            true,
        );
    }
}
export!(reovim_op_shift,(oap:*mut c_void,curs_top:bool,amount:i32) -> () => op_shift(&mut *oap.cast(),curs_top,amount));

/// Pure Safe lookup into a 1-based `'vartabstop'` widths slice; indices past the end repeat the
/// final width, and indices `< 1` return `0`.
fn vts_at(vts: &[i32], index: i32) -> i32 {
    if index < 1 || vts.is_empty() {
        0
    } else if (index as usize) <= vts.len() {
        vts[index as usize - 1]
    } else {
        *vts.last().unwrap_or(&0)
    }
}

/// Pure Safe prefix sum of the first `index` 1-based `'vartabstop'` widths, repeating the final
/// width for indices past `vts.len()`.
fn vts_sum(vts: &[i32], index: i32) -> i32 {
    if index < 1 || vts.is_empty() {
        return 0;
    }
    let idx = index as usize;
    let within = idx.min(vts.len());
    let mut sum = 0i32;
    for &w in &vts[..within] {
        sum = sum.wrapping_add(w);
    }
    if idx > vts.len() {
        let last = *vts.last().unwrap_or(&0);
        sum = sum.wrapping_add(last.wrapping_mul(index - vts.len() as i32));
    }
    sum
}

/// Pure Safe shiftwidth indent calculation for `shift_line`.
fn compute_new_sw_indent(
    current_indent: i64,
    left: bool,
    round: bool,
    mut amount: i64,
    sw_val: i64,
) -> i64 {
    let mut count = current_indent;
    if round {
        let mut i = i64::from(trim_to_int(count / sw_val));
        let j = i64::from(trim_to_int(count % sw_val));
        if j != 0 && left {
            amount -= 1;
        }
        if left {
            i = (i - amount).max(0);
        } else {
            i += amount;
        }
        count = i.wrapping_mul(sw_val);
    } else if left {
        count = (count - sw_val.wrapping_mul(amount)).max(0);
    } else {
        count += sw_val.wrapping_mul(amount);
    }
    count
}

/// Pure Safe variable-tabstop indent calculation for `shift_line`.
fn compute_new_vts_indent(
    current_indent: i64,
    left: bool,
    round: bool,
    amount: i32,
    vts: &[i32],
) -> i64 {
    let mut vtsi = 0;
    let mut vts_indent = 0i32;
    let mut ts = 0;
    while i64::from(vts_indent) <= current_indent {
        vtsi += 1;
        ts = vts_at(vts, vtsi);
        vts_indent = vts_indent.wrapping_add(ts);
    }
    vts_indent = vts_indent.wrapping_sub(ts);
    vtsi -= 1;

    let offset = current_indent - i64::from(vts_indent);
    if round {
        if left {
            if offset == 0 {
                i64::from(vts_sum(vts, vtsi - amount))
            } else {
                i64::from(vts_sum(vts, vtsi - (amount - 1)))
            }
        } else {
            i64::from(vts_sum(vts, vtsi + amount))
        }
    } else if left {
        if amount > vtsi {
            0
        } else {
            i64::from(vts_sum(vts, vtsi - amount)) + offset
        }
    } else {
        i64::from(vts_sum(vts, vtsi + amount)) + offset
    }
}

/// Return the tabstop width at the index of the variable tabstop array.  If an
/// index greater than the length of the array is given, the last tabstop width
/// in the array is returned.
/// # Safety
/// Pointers and host state satisfy the corresponding editor ABI contract.
pub unsafe extern "C-unwind" fn get_vts(vts_array: *const i32, index: i32) -> i32 {
    // SAFETY: `vts_array` is a `'vartabstop'` array with its length in element 0.
    unsafe {
        let len = (*vts_array).max(0) as usize;
        let slice = core::slice::from_raw_parts(vts_array.add(1), len);
        vts_at(slice, index)
    }
}
pub use self::get_vts as reovim_get_vts;

/// Return the sum of all the tabstops through the index-th.
/// # Safety
/// Pointers and host state satisfy the corresponding editor ABI contract.
pub unsafe extern "C-unwind" fn get_vts_sum(vts_array: *const i32, index: i32) -> i32 {
    // SAFETY: `vts_array` is a `'vartabstop'` array with its length in element 0.
    unsafe {
        let len = (*vts_array).max(0) as usize;
        let slice = core::slice::from_raw_parts(vts_array.add(1), len);
        vts_sum(slice, index)
    }
}
pub use self::get_vts_sum as reovim_get_vts_sum;

/// @param left    true if shift is to the left
/// @param round   true if new indent is to be to a tabstop
/// @param amount  number of shifts
/// @param sw_val  shift width value
pub fn reovim_get_new_sw_indent(left: bool, round: bool, amount: i64, sw_val: i64) -> i64 {
    let current = i64::from(ops_hf::indent());
    compute_new_sw_indent(current, left, round, amount, sw_val)
}
use reovim_get_new_sw_indent as get_new_sw_indent;

/// @param left       true if shift is to the left
/// @param round      true if new indent is to be to a tabstop
/// @param amount     number of shifts
/// @param vts_array  variable tabstop array
fn get_new_vts_indent(left: bool, round: bool, amount: i32, vts: &[i32]) -> i64 {
    let current = i64::from(ops_hf::indent());
    compute_new_vts_indent(current, left, round, amount, vts)
}
export!(reovim_get_new_vts_indent,(left:bool,round:bool,amount:i32,vts_array:*mut i32) -> i64 => {
    let len = (*vts_array).max(0) as usize;
    let slice = core::slice::from_raw_parts(vts_array.add(1), len);
    get_new_vts_indent(left, round, amount, slice)
});

/// Shift the current line 'amount' shiftwidth(s) left (if 'left' is true) or
/// right.
///
/// The rules for choosing a shiftwidth are:  If 'shiftwidth' is non-zero, use
/// 'shiftwidth'; else if 'vartabstop' is not empty, use 'vartabstop'; else use
/// 'tabstop'.
fn shift_line(left: bool, round: bool, amount: i32, call_changed_bytes: i32) {
    // SAFETY: Single-threaded editor runtime; `curbuf`/`curwin` and indent state are live.
    unsafe {
        let b = *ops_hf::current_buf();
        let sw_val: i64 = load(b, ops_hf::buf_sw());
        let ts_val: i64 = load(b, ops_hf::buf_ts());
        let vts_array: *mut i32 = load(b, ops_hf::buf_vts_array());

        let count = if sw_val != 0 {
            // 'shiftwidth' is not zero; use it as the shift size.
            get_new_sw_indent(left, round, i64::from(amount), sw_val)
        } else if vts_array.is_null() || *vts_array == 0 {
            // 'shiftwidth' is zero and 'vartabstop' is empty; use 'tabstop' as the
            // shift size.
            get_new_sw_indent(left, round, i64::from(amount), ts_val)
        } else {
            // 'shiftwidth' is zero and 'vartabstop' is defined; use 'vartabstop'
            // to determine the new indent.
            let len = (*vts_array).max(0) as usize;
            let slice = core::slice::from_raw_parts(vts_array.add(1), len);
            get_new_vts_indent(left, round, amount, slice)
        };

        // Set new indent
        if (*ops_hf::state() & VREPLACE_FLAG) != 0 {
            crate::value::indent::retired::entry_change_indent(
                1,
                trim_to_int(count),
                0,
                call_changed_bytes != 0,
            );
        } else {
            let _ = crate::value::indent::retired::entry_set_indent(
                trim_to_int(count),
                if call_changed_bytes != 0 { 1 } else { 0 },
            );
        }
    }
}
export!(safe reovim_shift_line,shift_line,(left:bool,round:bool,amount:i32,call_changed_bytes:i32) -> ());

/// struct block_def
#[repr(C)]
pub struct BlockDef {
    startspaces: i32,
    endspaces: i32,
    textlen: i32,
    textstart: *mut u8,
    textcol: i32,
    start_vcol: i32,
    end_vcol: i32,
    is_short: i32,
    is_max: i32,
    is_one_char: i32,
    pre_whitesp: i32,
    pre_whitesp_c: i32,
    end_char_vcols: i32,
    start_char_vcols: i32,
}

impl Default for BlockDef {
    fn default() -> Self {
        Self {
            startspaces: 0,
            endspaces: 0,
            textlen: 0,
            textstart: ptr::null_mut(),
            textcol: 0,
            start_vcol: 0,
            end_vcol: 0,
            is_short: 0,
            is_max: 0,
            is_one_char: 0,
            pre_whitesp: 0,
            pre_whitesp_c: 0,
            end_char_vcols: 0,
            start_char_vcols: 0,
        }
    }
}
const MODE_INSERT: i32 = 0x10;
const TAB: u8 = b'\t';

/// Shift one line of the current block one shiftwidth right or left.
/// Leaves cursor on first character in block.
fn shift_block(oap: &mut crate::input::buffer::OperatorArguments, amount: i32) {
    let oap = core::ptr::from_mut(oap).cast::<c_void>();
    // SAFETY: `oap` is a valid `OperatorArguments` and `curwin`/`curbuf`/cursor are live.
    unsafe {
        let cur = cursor();
        let b = *ops_hf::current_buf();
        let left = load::<i32>(oap, ops_hf::op_type()) == OP_LSHIFT;
        let oldstate = *ops_hf::state();
        let newp: *mut u8;
        let oldcol = (*cur).col;
        let sw_val = crate::value::indent::retired::entry_get_sw_value_indent(
            *crate::startup::globals_retired::curbuf
                .get()
                .cast::<*mut c_void>(),
            left,
        );
        let ts_val = load::<i64>(b, ops_hf::buf_ts()) as i32;
        let mut bd = BlockDef::default();
        let old_p_ri = *ops_hf::revins();

        *ops_hf::revins() = 0; // don't want revins in indent

        *ops_hf::state() = MODE_INSERT; // don't want MODE_REPLACE for State
        ops_hf::block_prep(oap, &raw mut bd, (*cur).line, true);
        if bd.is_short != 0 {
            return;
        }

        // total is number of screen columns to be inserted/removed
        let mut total = (amount as u32).wrapping_mul(sw_val as u32) as i32;
        // A zero "sw_val" divides to zero here, as the C division does on arm64
        // (no trap), so the shift is skipped instead of panicking.
        if total.checked_div(sw_val).unwrap_or(0) != amount {
            return; // multiplication overflow
        }

        let oldp = ops_hf::cursor_line();
        let old_line_len = ops_hf::cursor_line_len();

        let startcol;
        let oldlen;
        let newlen;

        if !left {
            //  1. Get start vcol
            //  2. Total ws vcols
            //  3. Divvy into TABs & spp
            //  4. Construct new string
            total += bd.pre_whitesp; // all virtual WS up to & incl a split TAB
            let mut ws_vcol = bd.start_vcol - bd.pre_whitesp;
            let old_textstart = bd.textstart;
            if bd.startspaces != 0 {
                if ops_hf::ptr2len(bd.textstart) == 1 {
                    bd.textstart = bd.textstart.add(1);
                } else {
                    ws_vcol = 0;
                    bd.startspaces = 0;
                }
            }

            // TODO(vim): is passing bd.textstart for start of the line OK?
            let mut vcol = bd.start_vcol;
            bd.textstart = ops_hf::white_right(bd.textstart, &raw mut vcol, &raw mut total);
            bd.start_vcol = vcol;

            let mut tabs = 0;
            let mut spaces = 0;
            // OK, now total=all the VWS reqd, and textstart points at the 1st
            // non-ws char in the block.
            if load::<i32>(b, ops_hf::buf_et()) == 0 {
                ops_hf::tabstop_fromto(
                    ws_vcol,
                    ws_vcol + total,
                    ts_val,
                    load(b, ops_hf::buf_vts_array()),
                    &raw mut tabs,
                    &raw mut spaces,
                );
            } else {
                spaces = total;
            }

            // if we're splitting a TAB, let's make sure everything before it is
            // whitespace
            let col_pre = bd.pre_whitesp_c - i32::from(bd.startspaces != 0);
            bd.textcol -= col_pre;

            let old_slice = core::slice::from_raw_parts(oldp, old_line_len as usize);
            let tail_offset = bd.textstart.offset_from(oldp) as usize;
            startcol = bd.textcol;
            oldlen = bd.textstart.offset_from(old_textstart) as i32 + col_pre;
            newlen = tabs + spaces;
            newp = build_shift_right_line(
                old_slice,
                bd.textcol as usize,
                tabs as usize,
                spaces as usize,
                tail_offset,
            )
            .into_xmalloc_cstr();
        } else {
            // left
            // The character column position of the beginning of the block is
            // the first non-white character after the block's start.
            let mut non_white = bd.textstart;

            // Firstly, let's find the first non-whitespace character that is
            // displayed after the block's start column and the character's column
            // number. Also, let's calculate the width of all the whitespace
            // characters that are displayed in the block and precede the searched
            // non-whitespace character.

            // If "bd.startspaces" is set, "bd.textstart" points to the character,
            // the part of which is displayed at the block's beginning. Let's start
            // searching from the next character.
            if bd.startspaces != 0 {
                non_white = non_white.add(ops_hf::ptr2len(non_white) as usize);
            }

            // The first character is the non-white character's virtual column.
            let mut non_white_col = bd.start_vcol;
            non_white = ops_hf::white_left(bd.textstart, non_white, &raw mut non_white_col);

            let block_space_width = non_white_col - load::<i32>(oap, ops_hf::op_start_vcol());
            // We will shift by "total" or "block_space_width", whichever is less.
            let shift_amount = block_space_width.min(total);
            // The column to which we will shift the text.
            let destination_col = non_white_col - shift_amount;

            // Now let's find out how much of the beginning of the line we can
            // reuse without modification.
            let mut verbatim_copy_width = bd.start_vcol;

            // If "bd.startspaces" is set, "bd.textstart" points to the character
            // preceding the block. We have to subtract its width to obtain its
            // column number.
            if bd.startspaces != 0 {
                verbatim_copy_width -= bd.start_char_vcols;
            }
            let verbatim_copy_end =
                ops_hf::verbatim_end(bd.textstart, &raw mut verbatim_copy_width, destination_col);

            // If "destination_col" is different from the width of the initial
            // part of the line that will be copied, it means we encountered a tab
            // character, which we will have to partly replace with spaces.
            let fill = destination_col - verbatim_copy_width;

            let fixedlen = verbatim_copy_end.offset_from(oldp) as i32;
            let old_slice = core::slice::from_raw_parts(oldp, old_line_len as usize);
            let non_white_offset = non_white.offset_from(oldp) as usize;
            startcol = fixedlen;
            oldlen = bd.textcol + non_white.offset_from(bd.textstart) as i32 - fixedlen;
            newlen = fill;
            newp = build_shift_left_line(
                old_slice,
                fixedlen as usize,
                fill as usize,
                non_white_offset,
            )
            .into_xmalloc_cstr();
        }
        // replace the line
        let _ = crate::storage::memline::native::ml_replace((*cur).line, newp, false);
        ops_hf::changed_bytes((*cur).line, bd.textcol);
        ops_hf::splice_cols((*cur).line - 1, startcol, oldlen, newlen);
        *ops_hf::state() = oldstate;
        (*cur).col = oldcol;
        *ops_hf::revins() = old_p_ri;
    }
}
export!(reovim_shift_block,(oap:*mut c_void,amount:i32) -> () => shift_block(&mut *oap.cast(),amount));

/// Insert string "s" (b_insert ? before : after) block :AKelly
/// Caller must prepare for undo.
fn block_insert(
    oap: &mut crate::input::buffer::OperatorArguments,
    s_slice: &[u8],
    b_insert: bool,
    bdp: &mut BlockDef,
) {
    let oap = core::ptr::from_mut(oap).cast::<c_void>();
    let s = s_slice.as_ptr();
    let slen = s_slice.len();
    let bdp = core::ptr::from_mut(bdp);
    // SAFETY: `oap` and `bdp` are valid mutable references, `s_slice` is valid, and editor state is live.
    unsafe {
        let b = *ops_hf::current_buf();
        let start: Position = load(oap, ops_hf::op_start());
        let end: Position = load(oap, ops_hf::op_end());
        let mut ts_val;
        let mut spaces = 0; // non-zero if cutting a TAB
        let mut offset; // pointer along new line
        let oldstate = *ops_hf::state();
        *ops_hf::state() = MODE_INSERT; // don't want MODE_REPLACE for State

        let mut lnum = start.line + 1;
        while lnum <= end.line {
            'body: {
                ops_hf::block_prep(oap, bdp, lnum, true);
                if (*bdp).is_short != 0 && b_insert {
                    break 'body; // OP_INSERT, line ends before block start
                }

                let oldp: *const u8 = ops_hf::line(lnum);

                if b_insert {
                    ts_val = (*bdp).start_char_vcols;
                    spaces = (*bdp).startspaces;
                    offset = (*bdp).textcol;
                } else {
                    // append
                    ts_val = (*bdp).end_char_vcols;
                    if (*bdp).is_short == 0 {
                        // spaces = padding after block
                        spaces = if (*bdp).endspaces != 0 {
                            ts_val - (*bdp).endspaces
                        } else {
                            0
                        };
                        offset = (*bdp).textcol + (*bdp).textlen - i32::from(spaces != 0);
                    } else {
                        // spaces = number of spaces after the end of the line
                        if (*bdp).is_max == 0 {
                            spaces =
                                (load::<i32>(oap, ops_hf::op_end_vcol()) - (*bdp).end_vcol) + 1;
                        }
                        offset = (*bdp).textcol + (*bdp).textlen;
                    }
                }

                if spaces > 0 {
                    // avoid copying part of a multi-byte character
                    offset -= ops_hf::head_off(oldp, oldp.offset(offset as isize));
                }
                spaces = spaces.max(0); // can happen when the cursor was moved

                let old_slice = core::slice::from_raw_parts(oldp, ops_hf::line_len(lnum) as usize);
                let inserted = core::slice::from_raw_parts(s, slen);
                let startcol = offset;
                let split_tab_width = ((*bdp).is_short == 0).then_some(ts_val as usize);
                let (built, end_col, skipped) = build_block_insert_line(
                    old_slice,
                    startcol as usize,
                    spaces as usize,
                    inserted,
                    split_tab_width,
                );
                offset = end_col as i32;
                let newp = built.into_xmalloc_cstr();

                let _ = crate::storage::memline::native::ml_replace(lnum, newp, false);
                ops_hf::splice_cols(lnum - 1, startcol, skipped, offset - startcol);

                if lnum == end.line {
                    // Set "']" mark to the end of the block instead of the end of
                    // the insert in the first line.
                    let op_end = field::<Position>(b, ops_hf::buf_op_end());
                    (*op_end).line = end.line;
                    (*op_end).col = offset;
                    let vi_end = field::<Position>(b, ops_hf::buf_visual_end());
                    if (*vi_end).extra != 0 {
                        (*vi_end).col += (*vi_end).extra;
                        (*vi_end).extra = 0;
                    }
                }
            }
            lnum += 1;
        } // for all lnum

        *ops_hf::state() = oldstate;

        // Only call changed_lines if we actually modified additional lines beyond the first
        // This matches the condition for the for loop above: start + 1 <= end
        if start.line < end.line {
            crate::storage::change::retired::changed_lines(
                *crate::startup::globals_retired::curbuf
                    .get()
                    .cast::<*mut c_void>(),
                start.line + 1,
                0,
                end.line + 1,
                0,
                true,
            );
        }
    }
}
export!(reovim_block_insert,(oap:*mut c_void,s:*const u8,slen:usize,b_insert:bool,bdp:*mut BlockDef) -> () => block_insert(&mut *oap.cast(),if slen == 0 || s.is_null() { &[] } else { core::slice::from_raw_parts(s,slen) },b_insert,&mut *bdp));

const OP_UPPER: i32 = 11;
const OP_LOWER: i32 = 12;
const OP_ROT13: i32 = 15;
const MT_LINE_WISE: i32 = 1;
const MODE_REPLACE: i32 = 0x100 | MODE_INSERT;

/// Adjust end of operating area for ending on a multi-byte character.
/// Used for deletion.
fn mb_adjust_opend(oap: &mut crate::input::buffer::OperatorArguments) {
    let oap = core::ptr::from_mut(oap).cast::<c_void>();
    // SAFETY: `oap` is a valid `OperatorArguments` and `curbuf` is live.
    unsafe {
        if !load::<bool>(oap, ops_hf::op_inclusive()) {
            return;
        }

        let end = field::<Position>(oap, ops_hf::op_end());
        let line: *const u8 = ops_hf::line((*end).line);
        let mut p = line.offset((*end).col as isize);
        if *p != 0 {
            p = p.sub(ops_hf::head_off(line, p) as usize);
            p = p.offset(ops_hf::ptr2len(p) as isize - 1);
            (*end).col = p.offset_from(line) as i32;
        }
    }
}
export!(reovim_mb_adjust_opend,(oap:*mut c_void) -> () => mb_adjust_opend(&mut *oap.cast()));

/// put byte 'c' at position 'lp', but verify that the position is valid
fn pbyte(mut lp: Position, c: i32) {
    // SAFETY: Single-threaded editor runtime; `curbuf` line at `lp` is live.
    unsafe {
        let p = crate::storage::memline::native::ml_get_buf_mut(
            *crate::startup::globals_retired::curbuf
                .get()
                .cast::<*mut c_void>(),
            lp.line,
        );
        let len: i32 = load(*ops_hf::current_buf(), ops_hf::buf_line_textlen());

        // safety check
        if lp.col >= len {
            lp.col = if len > 1 { len - 2 } else { 0 };
        }
        *p.offset(lp.col as isize) = c as u8;
        if reovim_base::editor_globals::curbuf_splice_pending() == 0 {
            ops_hf::splice_cols(lp.line - 1, lp.col, 1, 1);
        }
    }
}
export!(safe reovim_pbyte,pbyte,(lp:Position,c:i32) -> ());

/// Replace the character under the cursor with "c".
/// This takes care of multi-byte characters.
fn replace_character(c: i32) {
    // SAFETY: Single-threaded editor runtime; cursor line and undo state are live.
    unsafe {
        let n = *ops_hf::state();

        *ops_hf::state() = MODE_REPLACE;
        ops_hf::ins_char(c);
        *ops_hf::state() = n;
        // Backup to the replaced character.
        ops_hf::dec_cursor();
    }
}
export!(safe reovim_replace_character,replace_character,(c:i32) -> ());

/// Handle the (non-standard vi) tilde operator.  Also for "gu", "gU" and "g?".
fn op_tilde(oap: &mut crate::input::buffer::OperatorArguments) {
    let oap = core::ptr::from_mut(oap).cast::<c_void>();
    // SAFETY: `oap` is a valid `OperatorArguments` and `curwin`/`curbuf`/cursor are live.
    unsafe {
        let start = field::<Position>(oap, ops_hf::op_start());
        let end = field::<Position>(oap, ops_hf::op_end());
        let motion_type: i32 = load(oap, ops_hf::op_motion_type());
        let op_type: i32 = load(oap, ops_hf::op_type());
        let line_count: i32 = load(oap, ops_hf::op_line_count());
        let mut bd = BlockDef::default();
        let mut did_change = false;

        if ops_hf::u_save((*start).line - 1, (*end).line + 1) == 0 {
            return;
        }

        let mut pos = *start;
        if motion_type == MT_BLOCK_WISE {
            // Visual block mode
            while pos.line <= (*end).line {
                ops_hf::block_prep(oap, &raw mut bd, pos.line, false);
                pos.col = bd.textcol;
                let one_change = swapchars(op_type, &mut pos, bd.textlen) != 0;
                did_change |= one_change;
                pos.line += 1;
            }
            if did_change {
                crate::storage::change::retired::changed_lines(
                    *crate::startup::globals_retired::curbuf
                        .get()
                        .cast::<*mut c_void>(),
                    (*start).line,
                    0,
                    (*end).line + 1,
                    0,
                    true,
                );
            }
        } else {
            // not block mode
            if motion_type == MT_LINE_WISE {
                (*start).col = 0;
                pos.col = 0;
                (*end).col = ops_hf::line_len((*end).line);
                if (*end).col != 0 {
                    (*end).col -= 1;
                }
            } else if !load::<bool>(oap, ops_hf::op_inclusive()) {
                ops_hf::dec(end);
            }

            if pos.line == (*end).line {
                let len = (*end).col - pos.col + 1;
                did_change = swapchars(op_type, &mut pos, len) != 0;
            } else {
                loop {
                    let length = if pos.line == (*end).line {
                        (*end).col + 1
                    } else {
                        ops_hf::pos_len(&raw mut pos)
                    };
                    did_change |= swapchars(op_type, &mut pos, length) != 0;
                    let e = *end;
                    if (e.line, e.col, e.extra) <= (pos.line, pos.col, pos.extra)
                        || ops_hf::inc(&raw mut pos) == -1
                    {
                        break;
                    }
                }
            }
            if did_change {
                ops_hf::changed_lines_col((*start).line, (*start).col, (*end).line + 1);
            }
        }

        if !did_change && load::<bool>(oap, ops_hf::op_is_visual()) {
            // No change: need to remove the Visual selection
            crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_curbuf_later(20);
        }

        if !((*(crate::startup::globals_retired::cmdmod
            .get()
            .cast_const()
            .cast::<u8>())
        .add(8)
        .cast::<i32>()
            & 0x0040)
            != 0)
        {
            // Set '[ and '] marks.
            let b = *ops_hf::current_buf();
            *field::<Position>(b, ops_hf::buf_op_start()) = *start;
            *field::<Position>(b, ops_hf::buf_op_end()) = *end;
        }

        if i64::from(line_count) > *ops_hf::report() {
            {
                let mut buf = [0u8; 64];
                let word = if line_count == 1 { "line" } else { "lines" };
                let n = crate::message::format_into_stack_buf(
                    &mut buf,
                    format_args!("{} {word} changed", i64::from(line_count)),
                );
                crate::message::smsg_bytes(0, &buf[..n]);
            }
        }
    }
}
export!(reovim_op_tilde,(oap:*mut c_void) -> () => op_tilde(&mut *oap.cast()));

/// Invoke swapchar() on "length" bytes at position "pos".
///
/// @param pos     is advanced to just after the changed characters.
/// @param length  is rounded up to include the whole last multi-byte character.
/// Also works correctly when the number of bytes changes.
///
/// @return  true if some character was changed.
fn swapchars(op_type: i32, pos: &mut Position, length: i32) -> i32 {
    // SAFETY: `pos` is a valid mutable `Position` on the editor main thread.
    unsafe {
        let mut did_change = 0;

        let mut todo = length;
        while todo > 0 {
            let len = ops_hf::ptr2len(ops_hf::pos_ptr(pos));

            // we're counting bytes, not characters
            if len > 0 {
                todo -= len - 1;
            }
            did_change |= i32::from(swapchar(op_type, pos));
            if ops_hf::inc(pos) == -1 {
                // at end of file
                break;
            }
            todo -= 1;
        }
        did_change
    }
}

/// @param op_type
///                 == OP_UPPER: make uppercase,
///                 == OP_LOWER: make lowercase,
///                 == OP_ROT13: do rot13 encoding,
///                 else swap case of character at 'pos'
///
/// @return  true when something actually changed.
pub(crate) fn swapchar(op_type: i32, pos: &Position) -> bool {
    let mut pos_copy = *pos;
    // SAFETY: `pos_copy` is a local `Position` on the editor main thread.
    unsafe {
        let c = ops_hf::gchar_pos(&raw mut pos_copy);

        // Only do rot13 encoding for ASCII characters.
        if c >= 0x80 && op_type == OP_ROT13 {
            return false;
        }

        let rot13 = |c: i32, a: u8| ((c - i32::from(a) + 13) % 26) + i32::from(a);
        let mut nc = c;
        if ops_hf::islower(c) {
            if op_type == OP_ROT13 {
                nc = rot13(c, b'a');
            } else if op_type != OP_LOWER {
                nc = ops_hf::toupper(c);
            }
        } else if ops_hf::isupper(c) {
            if op_type == OP_ROT13 {
                nc = rot13(c, b'A');
            } else if op_type != OP_UPPER {
                nc = ops_hf::tolower(c);
            }
        }
        if nc != c {
            if c >= 0x80 || nc >= 0x80 {
                let cur = cursor();
                let sp = *cur;

                *cur = *pos;
                // don't use del_char(), it also removes composing chars
                crate::storage::change::retired::del_bytes(
                    ops_hf::char_len(ops_hf::cursor_pos()),
                    false,
                    false,
                );
                ops_hf::ins_char(nc);
                *cur = sp;
            } else {
                pbyte(*pos, nc);
            }
            return true;
        }
        false
    }
}
export!(reovim_swapchar,(op_type:i32,pos:*mut Position) -> bool => swapchar(op_type, &*pos));

/// When the cursor is on the NUL past the end of the line and it should not be
/// there move it left.
fn adjust_cursor_eol() {
    // SAFETY: Single-threaded editor runtime; `curwin->w_cursor` and `curbuf` are live.
    unsafe {
        let cur = cursor();
        // bit 0: "onemore", bit 1: "all" among others, bit 2: exactly "all"
        let ve = retired::encode_ve_state(crate::value::mbyte::retired::get_ve_flags(
            *crate::startup::globals_retired::curwin
                .get()
                .cast::<*mut c_void>(),
        ));

        let adj_cursor = (*cur).col > 0
            && ops_hf::gchar_cursor() == 0
            && (ve & 1) == 0
            && (ve & 2) == 0
            && !(reovim_base::editor_globals::restart_edit() != 0
                || (*ops_hf::state() & MODE_INSERT) != 0);
        if !adj_cursor {
            return;
        }

        // Put the cursor on the last character in the line.
        ops_hf::dec_cursor();

        if (ve & 4) != 0 {
            // In virtual edit mode keep the cursor past the end of the line.
            (*cur).extra = {
                let mut scol = 0i32;
                let mut ecol = 0i32;
                crate::cursor::plines::retired::entry_getvcol(
                    *crate::startup::globals_retired::curwin
                        .get()
                        .cast::<*mut c_void>(),
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                        *crate::startup::globals_retired::curwin
                            .get()
                            .cast::<*mut c_void>(),
                    )
                    .field(reovim_state::typed_refs::win::CURSOR),
                    &raw mut scol,
                    core::ptr::null_mut(),
                    &raw mut ecol,
                );
                ecol - scol + 1
            };
        }
    }
}
export!(safe reovim_adjust_cursor_eol,adjust_cursor_eol,() -> ());

/// Reset 'linebreak' and take care of side effects.
/// @return  the previous value, to be passed to restore_lbr().
fn reset_lbr() -> bool {
    let w = crate::cursor::curwin();
    let lbr_field =
        reovim_state::typed_refs::FieldOffset::<reovim_state::typed_refs::WindowTag, i32>::new(
            ops_hf::win_lbr(),
        );
    if crate::cursor::win_read(w, lbr_field) == 0 {
        return false;
    }
    // changing 'linebreak' may require w_virtcol to be updated
    crate::cursor::win_write(w, lbr_field, 0);
    crate::cursor::win_flags_and_not(w, 0x01 | 0x02 | 0x08);
    true
}
export!(safe reovim_reset_lbr,reset_lbr,() -> bool);

/// Restore 'linebreak' and take care of side effects.
fn restore_lbr(lbr_saved: bool) {
    let w = crate::cursor::curwin();
    let lbr_field =
        reovim_state::typed_refs::FieldOffset::<reovim_state::typed_refs::WindowTag, i32>::new(
            ops_hf::win_lbr(),
        );
    if crate::cursor::win_read(w, lbr_field) != 0 || !lbr_saved {
        return;
    }

    // changing 'linebreak' may require w_virtcol to be updated
    crate::cursor::win_write(w, lbr_field, 1);
    crate::cursor::win_flags_and_not(w, 0x01 | 0x02 | 0x08);
}
export!(safe reovim_restore_lbr,restore_lbr,(lbr_saved:bool) -> ());

fn clear_oparg(oap: &mut crate::input::buffer::OperatorArguments) {
    let zero_pos = Position {
        line: 0,
        col: 0,
        extra: 0,
    };
    *oap = crate::input::buffer::OperatorArguments {
        operation: 0,
        register: 0,
        motion: 0,
        force: 0,
        use_register_one: false,
        inclusive: false,
        end_adjusted: false,
        start: zero_pos,
        end: zero_pos,
        cursor_start: zero_pos,
        line_count: 0,
        empty: false,
        visual: false,
        start_column: 0,
        end_column: 0,
        previous_operator_count: 0,
        previous_count: 0,
        exclude_whitespace: false,
    };
}
export!(reovim_clear_oparg,(oap:*mut c_void) -> () => clear_oparg(&mut *oap.cast()));

/// @return  true if "cap" is the ":" or the "<Cmd>" command character.
fn is_ex_cmdchar(cap: &crate::cursor::mouse::control::Command) -> bool {
    cap.character == i32::from(b':') || ops_hf::is_command_key(cap.character)
}
export!(reovim_is_ex_cmdchar,(cap:*mut c_void) -> bool => is_ex_cmdchar(&*cap.cast()));

/// Process the 'operatorfunc' option value.
fn did_set_operatorfunc(_args: *mut c_void) -> *const u8 {
    // SAFETY: Main-thread editor runtime; `p_opfunc` and `opfunc_cb_ptr` are live globals.
    unsafe {
        if crate::options::option_retired::c_option_set_callback_func(
            *crate::startup::globals_retired::p_opfunc
                .get()
                .cast_const()
                .cast::<*mut u8>(),
            retired::opfunc_cb_ptr(),
        ) == 0
        {
            return ops_hf::e_invarg();
        }
        ptr::null()
    }
}
export!(safe reovim_did_set_operatorfunc,did_set_operatorfunc,(args:*mut c_void) -> *const u8);

use ops_hf::{opfunc_free as free_operatorfunc_option, opfunc_set_ref as set_ref_in_opfunc};
export!(safe reovim_free_operatorfunc_option,free_operatorfunc_option,() -> ());

// Mark the global 'operatorfunc' callback with "copyID" so that it is not
// garbage collected.
export!(safe reovim_set_ref_in_opfunc,set_ref_in_opfunc,(copy_id:i32) -> bool);

/// Compute the byte count of the region from (start_lnum, start_col) to
/// (end_lnum, end_col).
fn get_region_bytecount(
    buf: reovim_state::typed_refs::BufferRef,
    start_lnum: i32,
    end_lnum: i32,
    start_col: i32,
    end_col: i32,
) -> i64 {
    let max_lnum = crate::cursor::buf_line_count(buf);
    if start_lnum > max_lnum {
        return 0;
    }
    if start_lnum == end_lnum {
        return i64::from(end_col - start_col);
    }
    let mut deleted_bytes = i64::from(crate::cursor::buf_line_len(buf, start_lnum) - start_col + 1);

    let mut i = 1;
    while i < end_lnum - start_lnum {
        if start_lnum + i > max_lnum {
            return deleted_bytes;
        }
        deleted_bytes += i64::from(crate::cursor::buf_line_len(buf, start_lnum + i) + 1);
        i += 1;
    }
    if end_lnum > max_lnum {
        return deleted_bytes;
    }
    deleted_bytes + i64::from(end_col)
}
export!(reovim_get_region_bytecount,(buf:*mut c_void,start_lnum:i32,end_lnum:i32,start_col:i32,end_col:i32) -> i64 => get_region_bytecount(reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf),start_lnum,end_lnum,start_col,end_col));

fn line_count_info_bytes(
    bytes: &[u8],
    wc: &mut i64,
    cc: &mut i64,
    limit: i64,
    eol_size: i32,
    arabic: bool,
) -> i64 {
    let space = |c: u8| (9..=13).contains(&c) || c == b' ';
    let mut i = 0i64;
    let mut words = 0i64;
    let mut chars = 0i64;
    let mut is_word = false;

    while i < limit && (i as usize) < bytes.len() {
        let idx = i as usize;
        let c = bytes[idx];
        if is_word {
            if space(c) {
                words += 1;
                is_word = false;
            }
        } else if !space(c) {
            is_word = true;
        }
        chars += 1;
        let step = crate::value::normal_mode::retired::callbacks::grapheme_cluster_len(
            &bytes[idx..],
            arabic,
        );
        i += i64::from(step);
    }

    if is_word {
        words += 1;
    }
    *wc += words;

    // Add eol_size if the end of line was reached before hitting limit.
    if i < limit && (i as usize) >= bytes.len() {
        i += i64::from(eol_size);
        chars += i64::from(eol_size);
    }
    *cc += chars;
    i
}

/// Count the number of bytes, characters and "words" in a line.
///
/// "Words" are counted by looking for boundaries between non-space and
/// space characters.  (it seems to produce results that match 'wc'.)
///
/// @return  the byte count; word count and char count are added to "wc" and "cc".
fn line_count_info(
    line: &core::ffi::CStr,
    wc: &mut i64,
    cc: &mut i64,
    limit: i64,
    eol_size: i32,
) -> i64 {
    line_count_info_bytes(
        line.to_bytes(),
        wc,
        cc,
        limit,
        eol_size,
        crate::value::mbyte::arabic_shaping(),
    )
}

/// Get block text from "start" to "end"
fn charwise_block_prep(
    mut start: Position,
    mut end: Position,
    bdp: &mut BlockDef,
    lnum: i32,
    inclusive: bool,
) {
    // SAFETY: Main-thread editor runtime; current window/buffer and line `lnum` are live.
    unsafe {
        let incl = i32::from(inclusive);
        let mut startcol = 0;
        let mut endcol = i32::MAX;
        let mut cs = 0;
        let mut ce = 0;
        let p = ops_hf::line(lnum);
        let plen = ops_hf::line_len(lnum);

        bdp.startspaces = 0;
        bdp.endspaces = 0;
        bdp.is_one_char = 0;
        bdp.start_char_vcols = 0;

        if lnum == start.line {
            startcol = start.col;
            if *ops_hf::virtual_op() != 0 {
                crate::cursor::plines::retired::entry_getvcol(
                    *crate::startup::globals_retired::curwin
                        .get()
                        .cast::<*mut c_void>(),
                    &raw mut start,
                    &raw mut cs,
                    core::ptr::null_mut(),
                    &raw mut ce,
                );
                if ce != cs && start.extra > 0 {
                    // Part of a tab selected -- but don't double-count it.
                    bdp.start_char_vcols = ce - cs + 1;
                    bdp.startspaces = (bdp.start_char_vcols - start.extra).max(0);
                    startcol += 1;
                }
            }
        }

        if lnum == end.line {
            endcol = end.col;
            if *ops_hf::virtual_op() != 0 {
                crate::cursor::plines::retired::entry_getvcol(
                    *crate::startup::globals_retired::curwin
                        .get()
                        .cast::<*mut c_void>(),
                    &raw mut end,
                    &raw mut cs,
                    core::ptr::null_mut(),
                    &raw mut ce,
                );
                if *p.offset(endcol as isize) == 0
                    || (cs + end.extra < ce
                        // Don't add space for double-wide
                        // char; endcol will be on last byte
                        // of multi-byte char.
                        && ops_hf::head_off(p, p.offset(endcol as isize)) == 0)
                {
                    if start.line == end.line && start.col == end.col {
                        // Special case: inside a single char
                        bdp.is_one_char = 1;
                        bdp.startspaces = end.extra - start.extra + incl;
                        endcol = startcol;
                    } else {
                        bdp.endspaces = end.extra + incl;
                        endcol -= incl;
                    }
                }
            }
        }
        if endcol == i32::MAX {
            endcol = ops_hf::line_len(lnum);
        }
        if startcol > endcol || bdp.is_one_char != 0 {
            bdp.textlen = 0;
        } else {
            bdp.textlen = endcol - startcol + incl;
        }
        bdp.textcol = startcol;
        bdp.textstart = if startcol <= plen {
            p.offset(startcol as isize)
        } else {
            p
        };
    }
}
export!(reovim_charwise_block_prep,(start:Position,end:Position,bdp:*mut BlockDef,lnum:i32,inclusive:bool) -> () => charwise_block_prep(start,end,&mut *bdp,lnum,inclusive));

/// Return true if a `'comments'` flag prefix contains `COM_END` (`'e'`) before `':'`.
fn comment_flags_has_com_end(flags: &[u8]) -> bool {
    for &b in flags {
        if b == b'e' {
            return true;
        }
        if b == b':' {
            return false;
        }
    }
    false
}

/// @param process        if false, will only check whether the line starts
///                       with an unclosed comment.
/// @param include_space  whether to skip space following the comment leader
/// @param[out] is_comment  whether the current line ends with an unclosed
///                         comment.
///
/// @return  the character position after the comment leader, or "line".
fn skip_comment(
    line: &core::ffi::CStr,
    process: bool,
    include_space: bool,
    is_comment: &mut bool,
) -> usize {
    // SAFETY: `line` is a valid NUL-terminated buffer line and `curbuf` comment options are live.
    unsafe {
        let raw = line.as_ptr().cast_mut().cast::<u8>();
        let mut comment_flags: *mut u8 = ptr::null_mut();
        let leader_offset = ops_hf::last_leader_offset(raw, &raw mut comment_flags);

        *is_comment = false;
        if leader_offset != -1 {
            let flags = core::ffi::CStr::from_ptr(comment_flags.cast()).to_bytes();
            if !comment_flags_has_com_end(flags) {
                *is_comment = true;
            }
        }

        if !process {
            return 0;
        }

        let lead_len = crate::storage::change::retired::get_leader_len(
            raw,
            &raw mut comment_flags,
            false,
            include_space,
        );

        if lead_len == 0 {
            return 0;
        }

        let flags = core::ffi::CStr::from_ptr(comment_flags.cast()).to_bytes();
        if !comment_flags_has_com_end(flags) {
            return lead_len as usize;
        }

        0
    }
}
export!(reovim_skip_comment,(line:*mut u8,process:bool,include_space:bool,is_comment:*mut bool) -> *mut u8 => {
    line.add(skip_comment(core::ffi::CStr::from_ptr(line.cast()), process, include_space, &mut *is_comment))
});

const OP_INDENT: i32 = 8;
const OP_FORMAT: i32 = 9;
const OP_COLON: i32 = 10;

/// Handle the ":" and filter operators: stuff the command line start.
fn op_colon(oap: &mut crate::input::buffer::OperatorArguments) {
    let oap = core::ptr::from_mut(oap).cast::<c_void>();
    // SAFETY: `oap` is a valid `OperatorArguments` and `curwin`/`curbuf`/cursor are live.
    unsafe {
        let b = *ops_hf::current_buf();
        let cur = cursor();
        let start: Position = load(oap, ops_hf::op_start());
        let end: Position = load(oap, ops_hf::op_end());
        let op_type: i32 = load(oap, ops_hf::op_type());
        let stuff = |s: &core::ffi::CStr| ops_hf::stuff(s.as_ptr().cast());

        ops_hf::stuffchar(i32::from(b':'));
        if load::<bool>(oap, ops_hf::op_is_visual()) {
            stuff(c"'<,'>");
        } else {
            // Make the range look nice, so it can be repeated.
            if start.line == (*cur).line {
                ops_hf::stuffchar(i32::from(b'.'));
            } else {
                ops_hf::stuffnum(start.line);
            }

            // When using !! on a closed fold the range ".!" works best to operate
            // on, it will be made the whole closed fold later.
            let mut end_of_start_fold = start.line;
            crate::fold::retired::entry_hasFolding(
                *crate::startup::globals_retired::curwin
                    .get()
                    .cast::<*mut c_void>(),
                start.line,
                core::ptr::null_mut(),
                &raw mut end_of_start_fold,
            );
            if end.line != start.line && end.line != end_of_start_fold {
                // Make it a range with the end line.
                ops_hf::stuffchar(i32::from(b','));
                if end.line == (*cur).line {
                    ops_hf::stuffchar(i32::from(b'.'));
                } else if end.line == load::<i32>(b, ops_hf::buf_lines()) {
                    ops_hf::stuffchar(i32::from(b'$'));
                } else if start.line == (*cur).line
                    // do not use ".+number" for a closed fold, it would count
                    // folded lines twice
                    && !crate::fold::retired::entry_hasFolding(*crate::startup::globals_retired::curwin.get().cast::<*mut c_void>(), end.line, core::ptr::null_mut(), ptr::null_mut())
                {
                    stuff(c".+");
                    ops_hf::stuffnum(load::<i32>(oap, ops_hf::op_line_count()) - 1);
                } else {
                    ops_hf::stuffnum(end.line);
                }
            }
        }
        if op_type != OP_COLON {
            stuff(c"!");
        }
        if op_type == OP_INDENT {
            ops_hf::stuff(ops_hf::equalprg());
            stuff(c"\n");
        } else if op_type == OP_FORMAT {
            let local: *const u8 = load(b, ops_hf::buf_fp());
            if *local != 0 {
                ops_hf::stuff(local);
            } else if **ops_hf::formatprg() != 0 {
                ops_hf::stuff(*ops_hf::formatprg());
            } else {
                stuff(c"fmt");
            }
            stuff(c"\n']");
        }

        // do_cmdline() does the rest
    }
}
export!(reovim_op_colon,(oap:*mut c_void) -> () => op_colon(&mut *oap.cast()));

/// Set the start and end virtual columns of a blockwise operation.
fn get_op_vcol(
    oap: &mut crate::input::buffer::OperatorArguments,
    redo_visual_vcol: i32,
    initial: bool,
) {
    let oap = core::ptr::from_mut(oap).cast::<c_void>();
    // SAFETY: `oap` is a valid `OperatorArguments` and `curwin`/`curbuf`/cursor are live.
    unsafe {
        let w = *ops_hf::current_win();
        let cur = cursor();
        let ostart = field::<Position>(oap, ops_hf::op_start());
        let oend = field::<Position>(oap, ops_hf::op_end());
        let start_vcol = field::<i32>(oap, ops_hf::op_start_vcol());
        let end_vcol = field::<i32>(oap, ops_hf::op_end_vcol());
        let mut start = 0;
        let mut end = 0;

        if reovim_base::editor_globals::visual_mode() != 22
            || (!initial && (*oend).col < load::<i32>(w, ops_hf::win_view_width()))
        {
            return;
        }

        *field::<i32>(oap, ops_hf::op_motion_type()) = MT_BLOCK_WISE;

        // prevent from moving onto a trail byte
        crate::value::mbyte::retired::mark_mb_adjustpos(
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                *crate::startup::globals_retired::curwin
                    .get()
                    .cast::<*mut c_void>(),
            )
            .field(reovim_state::typed_refs::win::BUFFER),
            oend,
        );

        ops_hf::vvcol(ostart, start_vcol, end_vcol);
        if reovim_base::editor_globals::redo_visual_busy() == 0 {
            ops_hf::vvcol(oend, &raw mut start, &raw mut end);

            *start_vcol = (*start_vcol).min(start);
            if end > *end_vcol {
                if initial && **ops_hf::selection() == b'e' && start >= 1 && start > *end_vcol {
                    *end_vcol = start - 1;
                } else {
                    *end_vcol = end;
                }
            }
        }

        // if '$' was used, get oap->end_vcol from longest line
        if load::<i32>(w, ops_hf::win_curswant()) == i32::MAX {
            (*cur).col = i32::MAX;
            *end_vcol = 0;
            (*cur).line = (*ostart).line;
            while (*cur).line <= (*oend).line {
                ops_hf::vvcol(cur, ptr::null_mut(), &raw mut end);
                *end_vcol = (*end_vcol).max(end);
                (*cur).line += 1;
            }
        } else if reovim_base::editor_globals::redo_visual_busy() != 0 {
            *end_vcol = *start_vcol + redo_visual_vcol - 1;
        }

        // Correct oap->end.col and oap->start.col to be the
        // upper-left and lower-right corner of the block area.
        //
        // (Actually, this does convert column positions into character
        // positions)
        (*cur).line = (*oend).line;
        let _ = crate::cursor::retired::entry_coladvance(
            *crate::startup::globals_retired::curwin
                .get()
                .cast::<*mut c_void>(),
            *end_vcol,
        );
        *oend = *cur;

        *cur = *ostart;
        let _ = crate::cursor::retired::entry_coladvance(
            *crate::startup::globals_retired::curwin
                .get()
                .cast::<*mut c_void>(),
            *start_vcol,
        );
        *ostart = *cur;
    }
}
export!(reovim_get_op_vcol,(oap:*mut c_void,redo_visual_vcol:i32,initial:bool) -> () => get_op_vcol(&mut *oap.cast(),redo_visual_vcol,initial));

/// Handle the "g@" operator: call 'operatorfunc'.
fn op_function(oap: &crate::input::buffer::OperatorArguments) {
    let oap = core::ptr::from_ref(oap).cast::<c_void>();
    // SAFETY: `oap` is a valid `OperatorArguments` and `curwin`/`curbuf` are live.
    unsafe {
        let b = *ops_hf::current_buf();
        let op_start = field::<Position>(b, ops_hf::buf_op_start());
        let op_end = field::<Position>(b, ops_hf::buf_op_end());
        let orig_start = *op_start;
        let orig_end = *op_end;
        let oap = oap.cast_mut();

        if **ops_hf::operatorfunc() == 0 {
            crate::message::retired::msg::emsg(
                c"E774: 'operatorfunc' is empty".as_ptr().cast::<u8>(),
            );
        } else {
            // Set '[ and '] marks to text to be operated on.
            *op_start = load(oap, ops_hf::op_start());
            *op_end = load(oap, ops_hf::op_end());
            let motion_type: i32 = load(oap, ops_hf::op_motion_type());
            if motion_type != MT_LINE_WISE && !load::<bool>(oap, ops_hf::op_inclusive()) {
                // Exclude the end position.
                ops_hf::decl(op_end);
            }

            // Reset virtual_op and finish_op so that 'virtualedit' can be changed
            // in the function; the callback shim saves and restores them.
            ops_hf::opfunc_call(motion_type);

            if (*(crate::startup::globals_retired::cmdmod
                .get()
                .cast_const()
                .cast::<u8>())
            .add(8)
            .cast::<i32>()
                & 0x0040)
                != 0
            {
                // the function may have switched buffers
                let b = *ops_hf::current_buf();
                *field::<Position>(b, ops_hf::buf_op_start()) = orig_start;
                *field::<Position>(b, ops_hf::buf_op_end()) = orig_end;
            }
        }
    }
}
export!(reovim_op_function,(oap:*const c_void) -> () => op_function(&*oap.cast()));

const OP_INSERT: i32 = 17;
const OP_APPEND: i32 = 18;

/// prepare a few things for block mode yank/delete/tilde
///
/// for delete:
/// - textlen includes the first/last char to be (partly) deleted
/// - start/endspaces is the number of columns that are taken by the
///   first/last deleted char minus the number of columns that have to be
///   deleted.
///
/// for yank and tilde:
/// - textlen includes the first/last char to be wholly yanked
/// - start/endspaces is the number of columns of the first/last yanked char
///   that are to be yanked.
fn block_prep(
    oap: &mut crate::input::buffer::OperatorArguments,
    bdp: &mut BlockDef,
    lnum: i32,
    is_del: bool,
) {
    let oap = core::ptr::from_mut(oap).cast::<c_void>();
    let bdp = core::ptr::from_mut(bdp);
    // SAFETY: `oap` and `bdp` are valid mutable references and `curwin`/`curbuf` are live.
    unsafe {
        let bd = &mut *bdp;
        let op_type: i32 = load(oap, ops_hf::op_type());
        let o_start_vcol: i32 = load(oap, ops_hf::op_start_vcol());
        let o_end_vcol: i32 = load(oap, ops_hf::op_end_vcol());
        let mut incr = 0;
        // Avoid a problem with unwanted linebreaks.
        let lbr_saved = reset_lbr();

        bd.startspaces = 0;
        bd.endspaces = 0;
        bd.textlen = 0;
        bd.start_vcol = 0;
        bd.end_vcol = 0;
        bd.is_short = 0;
        bd.is_one_char = 0;
        bd.pre_whitesp = 0;
        bd.pre_whitesp_c = 0;
        bd.end_char_vcols = 0;
        bd.start_char_vcols = 0;

        let line = ops_hf::line(lnum);
        let mut prev_pstart = line;

        // Scan up to the block start; the charsize loop stays in C and fills
        // start_vcol, pre_whitesp and pre_whitesp_c.
        let mut pstart = ops_hf::block_scan_start(
            lnum,
            line,
            o_start_vcol,
            bdp,
            &raw mut incr,
            &raw mut prev_pstart,
        );
        bd.start_char_vcols = incr;
        if bd.start_vcol < o_start_vcol {
            // line too short
            bd.end_vcol = bd.start_vcol;
            bd.is_short = 1;
            if !is_del || op_type == OP_APPEND {
                bd.endspaces = o_end_vcol - o_start_vcol + 1;
            }
        } else {
            // notice: this converts partly selected Multibyte characters to
            // spaces, too.
            bd.startspaces = bd.start_vcol - o_start_vcol;
            if is_del && bd.startspaces != 0 {
                bd.startspaces = bd.start_char_vcols - bd.startspaces;
            }
            let mut pend = pstart;
            bd.end_vcol = bd.start_vcol;
            if bd.end_vcol > o_end_vcol {
                // it's all in one character
                bd.is_one_char = 1;
                if op_type == OP_INSERT {
                    bd.endspaces = bd.start_char_vcols - bd.startspaces;
                } else if op_type == OP_APPEND {
                    bd.startspaces += o_end_vcol - o_start_vcol + 1;
                    bd.endspaces = bd.start_char_vcols - bd.startspaces;
                } else {
                    bd.startspaces = o_end_vcol - o_start_vcol + 1;
                    if is_del && op_type != OP_LSHIFT {
                        // just putting the sum of those two into
                        // bdp->startspaces doesn't work for Visual replace,
                        // so we have to split the tab in two
                        bd.startspaces = bd.start_char_vcols - (bd.start_vcol - o_start_vcol);
                        bd.endspaces = bd.end_vcol - o_end_vcol - 1;
                    }
                }
            } else {
                let mut vcol = bd.end_vcol;
                let mut prev_pend = pend;
                pend = ops_hf::block_scan_end(
                    lnum,
                    line,
                    pend,
                    o_end_vcol,
                    &raw mut vcol,
                    &raw mut incr,
                    &raw mut prev_pend,
                );
                bd.end_vcol = vcol;
                if bd.end_vcol <= o_end_vcol
                    && (!is_del || op_type == OP_APPEND || op_type == OP_REPLACE)
                {
                    bd.is_short = 1;
                    // Alternative: include spaces to fill up the block.
                    // Disadvantage: can lead to trailing spaces when the line is
                    // short where the text is put
                    // if (!is_del || oap->op_type == OP_APPEND)
                    if op_type == OP_APPEND || *ops_hf::virtual_op() != 0 {
                        bd.endspaces = o_end_vcol - bd.end_vcol
                            + i32::from(load::<bool>(oap, ops_hf::op_inclusive()));
                    }
                } else if bd.end_vcol > o_end_vcol {
                    bd.endspaces = bd.end_vcol - o_end_vcol - 1;
                    if !is_del && bd.endspaces != 0 {
                        bd.endspaces = incr - bd.endspaces;
                        if pend != pstart {
                            pend = prev_pend;
                        }
                    }
                }
            }
            bd.end_char_vcols = incr;
            if is_del && bd.startspaces != 0 {
                pstart = prev_pstart;
            }
            bd.textlen = pend.offset_from(pstart) as i32;
        }
        bd.textcol = pstart.offset_from(line) as i32;
        bd.textstart = pstart;
        restore_lbr(lbr_saved);
    }
}
export!(reovim_block_prep,(oap:*mut c_void,bdp:*mut BlockDef,lnum:i32,is_del:bool) -> () => block_prep(&mut *oap.cast(),&mut *bdp,lnum,is_del));

const BUF_ML_FLAGS_OFF: usize = 40;
const ML_EMPTY: i32 = 1;

/// Handle a change operation
///
/// @return  true if edit() returns because of a CTRL-O command
fn op_change(oap: &mut crate::input::buffer::OperatorArguments) -> i32 {
    let oap = core::ptr::from_mut(oap).cast::<c_void>();
    // SAFETY: `oap` is a valid `OperatorArguments` and `curwin`/`curbuf`/cursor are live.
    unsafe {
        let cur = cursor();
        let ostart: Position = load(oap, ops_hf::op_start());
        let motion_type: i32 = load(oap, ops_hf::op_motion_type());
        let mut pre_textlen = 0;
        let mut pre_indent = 0;
        let mut bd = BlockDef::default();

        let mut l = ostart.col;
        if motion_type == MT_LINE_WISE {
            l = 0;
            reovim_base::editor_globals::set_can_si(
                crate::value::indent::retired::entry_may_do_si(),
            );
        }

        // First delete the text in the region.  In an empty buffer only need to
        // save for undo
        if (*(*crate::startup::globals_retired::curbuf
            .get()
            .cast::<*const u8>())
        .add(BUF_ML_FLAGS_OFF)
        .cast::<i32>()
            & ML_EMPTY)
            != 0
        {
            if ops_hf::u_save_cursor() == 0 {
                return 0;
            }
        } else if ops_hf::op_delete(oap) == 0 {
            return 0;
        }

        if l > (*cur).col && *ops_hf::line((*cur).line) != 0 && *ops_hf::virtual_op() == 0 {
            ops_hf::inc_cursor();
        }

        // check for still on same line (<CR> in inserted text meaningless)
        // skip blank lines too
        if motion_type == MT_BLOCK_WISE {
            // Add spaces before getting the current length.
            if *ops_hf::virtual_op() != 0 && ((*cur).extra > 0 || ops_hf::gchar_cursor() == 0) {
                let _ = crate::cursor::retired::entry_coladvance_force(
                    crate::cursor::retired::entry_getviscol(),
                );
            }
            let firstline = ops_hf::line(ostart.line);
            pre_textlen = ops_hf::line_len(ostart.line);
            pre_indent =
                crate::value::expression::text::retired::entry_getwhitecols(firstline) as i32;
            bd.textcol = (*cur).col;
        }

        if motion_type == MT_LINE_WISE {
            ops_hf::fix_indent();
        }

        // Reset finish_op now, don't want it set inside edit().
        let retval = {
            let save_finish_op = *retired::finish_op();
            *retired::finish_op() = false;
            let r = crate::input::edit::retired::entry_edit(0, false, 1);
            *retired::finish_op() = save_finish_op;
            i32::from(r)
        };

        // In Visual block mode, handle copying the new text to all lines of the
        // block.
        // Don't repeat the insert when Insert mode ended with CTRL-C.
        let oend: Position = load(oap, ops_hf::op_end());
        if motion_type == MT_BLOCK_WISE && ostart.line != oend.line && !(*retired::got_int()) {
            // Auto-indenting may have changed the indent.  If the cursor was past
            // the indent, exclude that indent change from the inserted text.
            let firstline = ops_hf::line(ostart.line);
            if bd.textcol > pre_indent {
                let new_indent =
                    crate::value::expression::text::retired::entry_getwhitecols(firstline) as i32;

                pre_textlen += new_indent - pre_indent;
                bd.textcol += new_indent - pre_indent;
            }

            let ins_len = ops_hf::line_len(ostart.line) - pre_textlen;
            if ins_len > 0 {
                // Subsequent calls to ml_get() flush the firstline data - take an owned
                // Safe Rust copy of the inserted text.
                let ins_text = core::slice::from_raw_parts(
                    firstline.offset(bd.textcol as isize),
                    ins_len as usize,
                )
                .to_vec();
                let mut linenr = ostart.line + 1;
                while linenr <= oend.line {
                    ops_hf::block_prep(oap, &raw mut bd, linenr, true);
                    if bd.is_short == 0 || *ops_hf::virtual_op() != 0 {
                        let mut vpos = Position {
                            line: 0,
                            col: 0,
                            extra: 0,
                        };

                        // If the block starts in virtual space, count the
                        // initial coladd offset as part of "startspaces"
                        if bd.is_short != 0 {
                            vpos.line = linenr;
                            crate::cursor::retired::entry_getvpos(
                                *crate::startup::globals_retired::curwin
                                    .get()
                                    .cast::<*mut c_void>(),
                                &raw mut vpos,
                                load::<i32>(oap, ops_hf::op_start_vcol()),
                            );
                        } else {
                            vpos.extra = 0;
                        }
                        let old_slice = core::slice::from_raw_parts(
                            ops_hf::line(linenr),
                            ops_hf::line_len(linenr) as usize,
                        );
                        let newp = build_block_change_line(
                            old_slice,
                            bd.textcol as usize,
                            vpos.extra as usize,
                            &ins_text,
                        )
                        .into_xmalloc_cstr();
                        let _ = crate::storage::memline::native::ml_replace(linenr, newp, false);
                        ops_hf::splice_cols(linenr - 1, bd.textcol, 0, vpos.extra + ins_len);
                    }
                    linenr += 1;
                }
                crate::cursor::retired::entry_check_cursor(
                    *crate::startup::globals_retired::curwin
                        .get()
                        .cast::<*mut c_void>(),
                );
                crate::storage::change::retired::changed_lines(
                    *crate::startup::globals_retired::curbuf
                        .get()
                        .cast::<*mut c_void>(),
                    ostart.line + 1,
                    0,
                    oend.line + 1,
                    0,
                    true,
                );
            }
        }
        ops_hf::auto_format();

        retval
    }
}
export!(reovim_op_change,(oap:*mut c_void) -> i32 => op_change(&mut *oap.cast()));

/// Handle CTRL-A and CTRL-X in Normal and Visual mode.
///
/// @param[in]  oap      Arguments of operator.
/// @param[in]  Prenum1  Amount of addition or subtraction.
/// @param[in]  g_cmd    Prefixed with `g`.
fn op_addsub(oap: &mut crate::input::buffer::OperatorArguments, prenum1: i32, g_cmd: bool) {
    let oap = core::ptr::from_mut(oap).cast::<c_void>();
    // SAFETY: `oap` is a valid `OperatorArguments` and `curwin`/`curbuf`/cursor are live.
    unsafe {
        let cur = cursor();
        let b = *ops_hf::current_buf();
        let op_type: i32 = load(oap, ops_hf::op_type());
        let ostart = field::<Position>(oap, ops_hf::op_start());
        let oend = field::<Position>(oap, ops_hf::op_end());
        let motion_type: i32 = load(oap, ops_hf::op_motion_type());
        let mut bd = BlockDef::default();
        let mut change_cnt = 0i64;
        let mut amount = prenum1;

        // do_addsub() might trigger re-evaluation of 'foldexpr' halfway, when the
        // buffer is not completely updated yet. Postpone updating folds until before
        // the call to changed_lines().
        reovim_base::editor_globals::add_disable_fold_update(1);

        if !*ops_hf::visual_active() {
            let mut pos = *cur;
            if ops_hf::u_save_cursor() == 0 {
                reovim_base::editor_globals::add_disable_fold_update(-1);
                return;
            }
            change_cnt = i64::from(ops_hf::do_addsub(op_type, &raw mut pos, 0, amount));
            reovim_base::editor_globals::add_disable_fold_update(-1);
            if change_cnt != 0 {
                crate::storage::change::retired::changed_lines(
                    *crate::startup::globals_retired::curbuf
                        .get()
                        .cast::<*mut c_void>(),
                    pos.line,
                    0,
                    pos.line + 1,
                    0,
                    true,
                );
            }
        } else {
            let mut length;
            let mut startpos = Position {
                line: 0,
                col: 0,
                extra: 0,
            };

            if ops_hf::u_save((*ostart).line - 1, (*oend).line + 1) == 0 {
                reovim_base::editor_globals::add_disable_fold_update(-1);
                return;
            }

            let mut pos = *ostart;
            while pos.line <= (*oend).line {
                if motion_type == MT_BLOCK_WISE {
                    // Visual block mode
                    ops_hf::block_prep(oap, &raw mut bd, pos.line, false);
                    pos.col = bd.textcol;
                    length = bd.textlen;
                } else if motion_type == MT_LINE_WISE {
                    (*cur).col = 0;
                    pos.col = 0;
                    length = ops_hf::line_len(pos.line);
                } else {
                    // oap->motion_type == kMTCharWise
                    if pos.line == (*ostart).line && !load::<bool>(oap, ops_hf::op_inclusive()) {
                        ops_hf::dec(oend);
                    }
                    length = ops_hf::line_len(pos.line);
                    pos.col = 0;
                    if pos.line == (*ostart).line {
                        pos.col += (*ostart).col;
                        length -= (*ostart).col;
                    }
                    if pos.line == (*oend).line {
                        length = ops_hf::line_len((*oend).line);
                        (*oend).col = (*oend).col.min(length - 1);
                        length = (*oend).col - pos.col + 1;
                    }
                }
                let one_change = ops_hf::do_addsub(op_type, &raw mut pos, length, amount);
                if one_change {
                    // Remember the start position of the first change.
                    if change_cnt == 0 {
                        startpos = load(b, ops_hf::buf_op_start());
                    }
                    change_cnt += 1;
                }

                if g_cmd && one_change {
                    amount += prenum1;
                }
                pos.line += 1;
            }

            reovim_base::editor_globals::add_disable_fold_update(-1);
            if change_cnt != 0 {
                crate::storage::change::retired::changed_lines(
                    *crate::startup::globals_retired::curbuf
                        .get()
                        .cast::<*mut c_void>(),
                    (*ostart).line,
                    0,
                    (*oend).line + 1,
                    0,
                    true,
                );
            }

            if change_cnt == 0 && load::<bool>(oap, ops_hf::op_is_visual()) {
                // No change: need to remove the Visual selection
                crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_curbuf_later(20);
            }

            // Set '[ mark if something changed. Keep the last end
            // position from do_addsub().
            if change_cnt > 0
                && !((*(crate::startup::globals_retired::cmdmod
                    .get()
                    .cast_const()
                    .cast::<u8>())
                .add(8)
                .cast::<i32>()
                    & 0x0040)
                    != 0)
            {
                *field::<Position>(b, ops_hf::buf_op_start()) = startpos;
            }

            if change_cnt > *ops_hf::report() {
                {
                    let mut buf = [0u8; 64];
                    let n = crate::message::format_into_stack_buf(
                        &mut buf,
                        format_args!("{change_cnt} lines changed"),
                    );
                    crate::message::smsg_bytes(0, &buf[..n]);
                }
            }
        }
    }
}
export!(reovim_op_addsub,(oap:*mut c_void,prenum1:i32,g_cmd:bool) -> () => op_addsub(&mut *oap.cast(),prenum1,g_cmd));

const NUMBUFLEN: usize = 65;
/// C keeps this as a function-local static: the case of the last hex digit seen.
static HEXUPPER: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

fn has_flag_bytes(flags: &[u8], c: u8) -> bool {
    flags.contains(&c)
}

#[allow(clippy::cognitive_complexity)]
fn do_addsub(op_type: i32, pos: &mut Position, mut length: i32, prenum1: i32) -> bool {
    let pos = core::ptr::from_mut(pos);
    // SAFETY: `pos` is a valid `Position` and `curwin`/`curbuf`/cursor are live.
    unsafe {
        let cur = cursor();
        let b = *ops_hf::current_buf();
        let mut pre = 0i32;
        let mut n = 0u64;
        let mut blank_unsigned = false; // blank: treat as unsigned?
        let mut negative = false;
        let mut was_positive = true;
        let visual = *ops_hf::visual_active();
        let mut did_change = false;
        let save_cursor = *cur;
        let mut maxlen = 0;
        let startpos;
        let endpos;
        let mut save_coladd = 0;

        let nf: *const u8 = load(b, ops_hf::buf_nf());
        let nf_bytes = core::ffi::CStr::from_ptr(nf.cast()).to_bytes();
        let do_hex = has_flag_bytes(nf_bytes, b'x'); // "heX"
        let do_oct = has_flag_bytes(nf_bytes, b'o'); // "Octal"
        let do_bin = has_flag_bytes(nf_bytes, b'b'); // "Bin"
        let do_alpha = has_flag_bytes(nf_bytes, b'p'); // "alPha"
        let do_unsigned = has_flag_bytes(nf_bytes, b'u'); // "Unsigned"
        let do_blank = has_flag_bytes(nf_bytes, b'k'); // "blanK"

        if crate::value::mbyte::retired::virtual_active(
            *crate::startup::globals_retired::curwin
                .get()
                .cast::<*mut c_void>(),
        ) {
            save_coladd = (*pos).extra;
            (*pos).extra = 0;
        }

        *cur = *pos;
        let ptr0: *const u8 = ops_hf::line((*pos).line);
        let linelen = ops_hf::line_len((*pos).line);
        let mut col = (*pos).col;
        let at = |i: i32| *ptr0.offset(i as isize);
        let head = |i: i32| ops_hf::head_off(ptr0, ptr0.offset(i as isize));
        let bdigit = |c: u8| c == b'0' || c == b'1';
        let alpha = |c: u8| c.is_ascii_alphabetic();
        let white = |c: u8| c == b' ' || c == b'\t';

        'theend: {
            if col + i32::from(save_coladd != 0) >= linelen {
                break 'theend;
            }

            // First check if we are on a hexadecimal number, after the "0x".
            if !*ops_hf::visual_active() {
                if do_bin {
                    while col > 0 && bdigit(at(col)) {
                        col -= 1;
                        col -= head(col);
                    }
                }

                if do_hex {
                    while col > 0 && at(col).is_ascii_hexdigit() {
                        col -= 1;
                        col -= head(col);
                    }
                }
                if do_bin
                    && do_hex
                    && !(col > 0
                        && (at(col) == b'X' || at(col) == b'x')
                        && at(col - 1) == b'0'
                        && head(col - 1) == 0
                        && at(col + 1).is_ascii_hexdigit())
                {
                    // In case of binary/hexadecimal pattern overlap match, rescan

                    col = (*cur).col;

                    while col > 0 && at(col).is_ascii_digit() {
                        col -= 1;
                        col -= head(col);
                    }
                }

                if (do_hex
                    && col > 0
                    && (at(col) == b'X' || at(col) == b'x')
                    && at(col - 1) == b'0'
                    && head(col - 1) == 0
                    && at(col + 1).is_ascii_hexdigit())
                    || (do_bin
                        && col > 0
                        && (at(col) == b'B' || at(col) == b'b')
                        && at(col - 1) == b'0'
                        && head(col - 1) == 0
                        && bdigit(at(col + 1)))
                {
                    // Found hexadecimal or binary number, move to its start.
                    col -= 1;
                    col -= head(col);
                } else {
                    // Search forward and then backward to find the start of number.
                    col = (*pos).col;

                    while at(col) != 0 && !at(col).is_ascii_digit() && !(do_alpha && alpha(at(col)))
                    {
                        col += 1;
                    }

                    while col > 0 && at(col - 1).is_ascii_digit() && !(do_alpha && alpha(at(col))) {
                        col -= 1;
                    }
                }
            }

            if visual {
                while at(col) != 0
                    && length > 0
                    && !at(col).is_ascii_digit()
                    && !(do_alpha && alpha(at(col)))
                {
                    let mb_len = ops_hf::ptr2len(ptr0.offset(col as isize));

                    col += mb_len;
                    length -= mb_len;
                }

                if length == 0 {
                    break 'theend;
                }

                if col > (*pos).col && at(col - 1) == b'-' && head(col - 1) == 0 && !do_unsigned {
                    if do_blank && col >= 2 && !white(at(col - 2)) {
                        blank_unsigned = true;
                    } else {
                        negative = true;
                        was_positive = false;
                    }
                }
            }

            // If a number was found, and saving for undo works, replace the number.
            let mut firstdigit = i32::from(at(col));
            let fd_alpha = |fd: i32| alpha(fd as u8);
            if !(firstdigit as u8).is_ascii_digit() && !(do_alpha && fd_alpha(firstdigit)) {
                ops_hf::beep_flush();
                break 'theend;
            }

            if do_alpha && fd_alpha(firstdigit) {
                let upper = (firstdigit as u8).is_ascii_uppercase();
                let ord = if firstdigit < i32::from(b'a') {
                    firstdigit - i32::from(b'A')
                } else {
                    firstdigit - i32::from(b'a')
                };
                // decrement or increment alphabetic character
                if op_type == OP_NR_SUB {
                    if ord < prenum1 {
                        firstdigit = i32::from(if upper { b'A' } else { b'a' });
                    } else {
                        firstdigit -= prenum1;
                    }
                } else if 26 - ord - 1 < prenum1 {
                    firstdigit = i32::from(if upper { b'Z' } else { b'z' });
                } else {
                    firstdigit += prenum1;
                }
                (*cur).col = col;
                startpos = *cur;
                did_change = true;
                let _ = crate::storage::change::retired::del_char(false);
                ops_hf::ins_char(firstdigit);
                endpos = *cur;
                (*cur).col = col;
            } else {
                if col > 0 && at(col - 1) == b'-' && head(col - 1) == 0 && !visual && !do_unsigned {
                    if do_blank && col >= 2 && !white(at(col - 2)) {
                        blank_unsigned = true;
                    } else {
                        // negative number
                        col -= 1;
                        negative = true;
                    }
                }

                // get the number value (unsigned)
                if visual && reovim_base::editor_globals::visual_mode() != i32::from(b'V') {
                    maxlen = if *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                        *crate::startup::globals_retired::curbuf
                            .get()
                            .cast::<*mut c_void>(),
                    )
                    .field(reovim_state::typed_refs::buf::VISUAL_CURSWANT)
                        == i32::MAX
                    {
                        linelen - col
                    } else {
                        length
                    };
                }

                let mut overflow = false;
                ops_hf::str2nr(
                    ptr0.offset(col as isize),
                    &raw mut pre,
                    &raw mut length,
                    do_bin,
                    do_oct,
                    do_hex,
                    &raw mut n,
                    maxlen,
                    &raw mut overflow,
                );

                // ignore leading '-' for hex, octal and bin numbers
                if pre != 0 && negative {
                    col += 1;
                    length -= 1;
                    negative = false;
                }

                // add or subtract
                let mut subtract = false;
                if op_type == OP_NR_SUB {
                    subtract ^= true;
                }
                if negative {
                    subtract ^= true;
                }

                let oldn = n;

                if !overflow {
                    // if number is too big don't add/subtract
                    let amount = i64::from(prenum1) as u64;
                    n = if subtract {
                        n.wrapping_sub(amount)
                    } else {
                        n.wrapping_add(amount)
                    };
                }

                // handle wraparound for decimal numbers
                if pre == 0 {
                    if subtract {
                        if n > oldn {
                            n = 1u64.wrapping_add(n ^ u64::MAX);
                            negative ^= true;
                        }
                    } else {
                        // add
                        if n < oldn {
                            n ^= u64::MAX;
                            negative ^= true;
                        }
                    }
                    if n == 0 {
                        negative = false;
                    }
                }

                if (do_unsigned || blank_unsigned) && negative {
                    if subtract {
                        // sticking at zero.
                        n = 0;
                    } else {
                        // sticking at 2^64 - 1.
                        n = u64::MAX;
                    }
                    negative = false;
                }

                if visual && !was_positive && !negative && col > 0 {
                    // need to remove the '-'
                    col -= 1;
                    length += 1;
                }

                // Delete the old number.
                (*cur).col = col;
                startpos = *cur;
                did_change = true;
                let mut todel = length;
                let mut c = ops_hf::gchar_cursor();

                // Don't include the '-' in the length, only the length of the part
                // after it is kept the same.
                if c == i32::from(b'-') {
                    length -= 1;
                }
                while todel > 0 {
                    todel -= 1;
                    // The C isalpha()/isupper() are locale dependent, so ask C:
                    // negative when "c" is not alphabetic, else whether it is upper case.
                    let u = ops_hf::alpha_upper(c);
                    if u >= 0 {
                        HEXUPPER.store(u != 0, core::sync::atomic::Ordering::Relaxed);
                    }
                    // del_char() will mark line needing displaying
                    let _ = crate::storage::change::retired::del_char(false);
                    c = ops_hf::gchar_cursor();
                }

                let mut buf1 = format_addsub_number(AddsubFormatSpec {
                    n,
                    negative,
                    visual,
                    was_positive,
                    pre,
                    firstdigit,
                    do_oct,
                    hex_upper: HEXUPPER.load(core::sync::atomic::Ordering::Relaxed),
                    length,
                });
                let buf1len = buf1.len();
                buf1.push(0);
                ops_hf::ins_str(buf1.as_mut_ptr(), buf1len); // insert the new number

                endpos = *cur;
                if (*cur).col != 0 {
                    (*cur).col -= 1;
                }
            }

            if !((*(crate::startup::globals_retired::cmdmod
                .get()
                .cast_const()
                .cast::<u8>())
            .add(8)
            .cast::<i32>()
                & 0x0040)
                != 0)
            {
                // set the '[ and '] marks
                *field::<Position>(b, ops_hf::buf_op_start()) = startpos;
                let e = field::<Position>(b, ops_hf::buf_op_end());
                *e = endpos;
                if (*e).col > 0 {
                    (*e).col -= 1;
                }
            }
        }

        if visual {
            *cur = save_cursor;
        } else if did_change {
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                *crate::startup::globals_retired::curwin
                    .get()
                    .cast::<*mut c_void>(),
            )
            .field(reovim_state::typed_refs::win::SET_CURSWANT) = 1;
        } else if crate::value::mbyte::retired::virtual_active(
            *crate::startup::globals_retired::curwin
                .get()
                .cast::<*mut c_void>(),
        ) {
            (*cur).extra = save_coladd;
        }

        did_change
    }
}
export!(reovim_do_addsub,(op_type:i32,pos:*mut Position,length:i32,prenum1:i32) -> bool => do_addsub(op_type,&mut *pos,length,prenum1));

fn leading_ascii_blanks(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .position(|&b| b != b' ' && b != TAB)
        .unwrap_or(bytes.len())
}

/// Join 'count' lines (minimal 2) at cursor position.
/// When "save_undo" is true save lines for undo first.
/// Set "use_formatoptions" to false when e.g. processing backspace and comment
/// leaders should not be removed.
/// When setmark is true, sets the '[ and '] mark, else, the caller is expected
/// to set those marks.
///
/// @return  FAIL for failure, OK otherwise
fn do_join(
    count: usize,
    insert_space: bool,
    save_undo: bool,
    use_formatoptions: bool,
    setmark: bool,
) -> i32 {
    // SAFETY: Single-threaded editor runtime; `curbuf`/`curwin`, undo, and marks are live.
    unsafe {
        let mut endcurr1 = 0i32;
        let mut endcurr2 = 0i32;
        let mut currsize = 0i32; // size of the current line
        let mut sumsize = 0i32; // size of the long new line
        let remove_comments = use_formatoptions && ops_hf::has_format_option(i32::from(b'j'));
        let mut prev_was_comment = false;

        if save_undo {
            let line = (*cursor()).line;
            if ops_hf::u_save(line - 1, line + count as i32) == 0 {
                return 0;
            }
        }
        let cur = cursor();
        // Allocate an array to store the number of spaces inserted before each
        // line.  We will use it to pre-compute the length of the new line and the
        // proper placement of each original line in the new one.
        let mut spaces = vec![0i32; count];
        let mut join_builder = JoinLineBuilder::with_count(count);
        let mut first_line_len = 0i32;
        let back =
            |start: *mut u8, p: *mut u8| p.sub(ops_hf::head_off(start, p.sub(1)) as usize + 1);

        // Compute the final joined line, spaces inserted before each line,
        // and mark-shift offsets in a single forward pass.
        let mut t = 0i32;
        while t < count as i32 {
            let ti = t as usize;
            let curr_start = ops_hf::line((*cur).line + t);
            let mut curr = curr_start;
            if t == 0
                && setmark
                && !((*(crate::startup::globals_retired::cmdmod
                    .get()
                    .cast_const()
                    .cast::<u8>())
                .add(8)
                .cast::<i32>()
                    & 0x0040)
                    != 0)
            {
                // Set the '[ mark.
                let wb: *mut c_void = load(*ops_hf::current_win(), ops_hf::win_buffer());
                let s = field::<Position>(wb, ops_hf::buf_op_start());
                (*s).line = (*cur).line;
                (*s).col = core::ffi::CStr::from_ptr(curr.cast()).to_bytes().len() as i32;
            }
            if remove_comments {
                // We don't want to remove the comment leader if the
                // previous line is not a comment.
                if t > 0 && prev_was_comment {
                    curr = curr.add(skip_comment(
                        core::ffi::CStr::from_ptr(curr.cast()),
                        true,
                        insert_space,
                        &mut prev_was_comment,
                    ));
                } else {
                    curr = curr.add(skip_comment(
                        core::ffi::CStr::from_ptr(curr.cast()),
                        false,
                        insert_space,
                        &mut prev_was_comment,
                    ));
                }
            }

            // An on_bytes callback on the preceding splice may have changed the options.
            if insert_space && t > 0 {
                curr = curr.add(leading_ascii_blanks(
                    core::ffi::CStr::from_ptr(curr.cast()).to_bytes(),
                ));
                if *curr != 0
                    && *curr != b')'
                    && sumsize != 0
                    && endcurr1 != i32::from(TAB)
                    && (!ops_hf::has_format_option(i32::from(b'M'))
                        || (ops_hf::ptr2char(curr) < 0x100 && endcurr1 < 0x100))
                    && (!ops_hf::has_format_option(i32::from(b'B'))
                        || (ops_hf::ptr2char(curr) < 0x100 && !ops_hf::eat_space(endcurr1))
                        || (endcurr1 < 0x100 && !ops_hf::eat_space(ops_hf::ptr2char(curr))))
                {
                    // don't add a space if the line is ending in a space
                    if endcurr1 == i32::from(b' ') {
                        endcurr1 = endcurr2;
                    } else {
                        spaces[ti] += 1;
                    }
                    // Extra space when 'joinspaces' set and line ends in '.', '?' or '!'.
                    if *ops_hf::joinspaces() != 0
                        && (endcurr1 == i32::from(b'.')
                            || endcurr1 == i32::from(b'?')
                            || endcurr1 == i32::from(b'!'))
                    {
                        spaces[ti] += 1;
                    }
                }
            }

            let trimmed_prefix = curr.offset_from(curr_start) as i32;
            if t > 0 && reovim_base::editor_globals::curbuf_splice_pending() == 0 {
                let __rem = trimmed_prefix;
                let __sp = spaces[ti];
                crate::upcalls_l4_display::reovim_upcall_l4d_em_splice(
                    *crate::startup::globals_retired::curbuf
                        .get()
                        .cast::<*mut c_void>(),
                    (*cur).line - 1,
                    sumsize,
                    1,
                    __rem,
                    __rem as isize + 1,
                    0,
                    __sp,
                    __sp as isize,
                    1,
                );
            }
            currsize = core::ffi::CStr::from_ptr(curr.cast()).to_bytes().len() as i32;
            if t == 0 {
                first_line_len = currsize;
            }
            let curr_slice = core::slice::from_raw_parts(curr, currsize as usize);
            join_builder.push_segment(curr_slice, spaces[ti], trimmed_prefix);
            sumsize += currsize + spaces[ti];
            endcurr1 = 0;
            endcurr2 = 0;
            if insert_space && currsize > 0 {
                let mut cend = curr.offset(currsize as isize);
                let b1 = *cend.sub(1);
                if b1 < 0x80 {
                    cend = cend.sub(1);
                    endcurr1 = i32::from(b1);
                } else {
                    cend = back(curr, cend);
                    endcurr1 = ops_hf::ptr2char(cend);
                }
                if cend > curr {
                    let b2 = *cend.sub(1);
                    if b2 < 0x80 {
                        endcurr2 = i32::from(b2);
                    } else {
                        cend = back(curr, cend);
                        endcurr2 = ops_hf::ptr2char(cend);
                    }
                }
            }
            ops_hf::line_breakcheck();
            if *retired::got_int() {
                return 0;
            }
            t += 1;
        }

        // store the column position before last line
        let col = sumsize - currsize - spaces[count - 1];

        reovim_base::editor_globals::set_curbuf_splice_pending(
            reovim_base::editor_globals::curbuf_splice_pending() + 1,
        );

        let newp_len = join_builder.len();
        let (joined_buf, shifts) = join_builder.finish();
        let newp = joined_buf.into_xmalloc_cstr();
        // One walk of the mark tables for the whole join (RS-041).
        crate::value::marks::retired::mark_join_adjust((*cur).line, &shifts);

        let _ = crate::storage::memline::native::ml_replace_len((*cur).line, newp, newp_len, false);

        if setmark
            && !((*(crate::startup::globals_retired::cmdmod
                .get()
                .cast_const()
                .cast::<u8>())
            .add(8)
            .cast::<i32>()
                & 0x0040)
                != 0)
        {
            // Set the '] mark.
            let wb: *mut c_void = load(*ops_hf::current_win(), ops_hf::win_buffer());
            let e = field::<Position>(wb, ops_hf::buf_op_end());
            (*e).line = (*cur).line;
            (*e).col = sumsize;
        }

        // Only report the change in the first line here, del_lines() will report
        // the deleted line.
        ops_hf::changed_lines_col((*cur).line, first_line_len, (*cur).line + 1);

        // Delete following lines. To do this we move the cursor there
        // briefly, and then move it back. After del_lines() the cursor may
        // have moved up (last line deleted), so the current lnum is kept in t.
        let t = (*cur).line;
        (*cur).line += 1;
        crate::storage::change::retired::del_lines(count as i32 - 1, false);
        (*cur).line = t;
        reovim_base::editor_globals::set_curbuf_splice_pending(
            reovim_base::editor_globals::curbuf_splice_pending() - 1,
        );
        *(*crate::startup::globals_retired::curbuf
            .get()
            .cast::<*mut u8>())
        .add(12720)
        .cast::<i64>() = 0;

        // Set the cursor column:
        // Vi compatible: use the column of the first join
        // vim:             use the column of the last join
        (*cur).col = if !crate::text_unicode::entry_vim_strchr(
            *crate::startup::globals_retired::p_cpo
                .get()
                .cast_const()
                .cast::<*mut u8>(),
            i32::from(b'j'),
        )
        .is_null()
        {
            currsize
        } else {
            col
        };
        crate::cursor::retired::entry_check_cursor_col(
            *crate::startup::globals_retired::curwin
                .get()
                .cast::<*mut c_void>(),
        );

        (*cur).extra = 0;
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
            *crate::startup::globals_retired::curwin
                .get()
                .cast::<*mut c_void>(),
        )
        .field(reovim_state::typed_refs::win::SET_CURSWANT) = 1;

        1
    }
}
export!(safe reovim_do_join,do_join,(count:usize,insert_space:bool,save_undo:bool,use_formatoptions:bool,setmark:bool) -> i32);

/// Give some info about the position of the cursor (for "g CTRL-G").
/// In Visual mode, give some info about the selected region.  (In this case,
/// the *_count_cursor variables store running totals for the selection.)
///
/// @param dict  when not NULL, store the info there instead of showing it.
fn cursor_pos_info(dict: Option<&mut crate::value::Dict>) {
    let dict = dict.map_or(ptr::null_mut(), |d| {
        (d as *mut crate::value::Dict).cast::<c_void>()
    });
    // SAFETY: `dict` is an optional live `Dict` ref; `curbuf`/`curwin`/cursor are live.
    unsafe {
        let b = *ops_hf::current_buf();
        let w = *ops_hf::current_win();
        let cur = cursor();
        let mut byte_count = 0i64;
        let mut bom_count = 0i64;
        let mut byte_count_cursor = 0i64;
        let mut char_count = 0i64;
        let mut char_count_cursor = 0i64;
        let mut word_count = 0i64;
        let mut word_count_cursor = 0i64;
        let zero = Position {
            line: 0,
            col: 0,
            extra: 0,
        };
        let mut min_pos = zero;
        let mut max_pos = zero;
        // C leaves this oparg_T uninitialised apart from the fields set below.
        let mut oparg_storage = vec![0u64; ops_hf::op_size().div_ceil(8)];
        let oparg: *mut c_void = oparg_storage.as_mut_ptr().cast();
        let mut bd = BlockDef::default();
        let l_visual_active = *ops_hf::visual_active();
        let l_visual_mode = reovim_base::editor_globals::visual_mode();

        // Compute the length of the file in characters.
        if (*(*crate::startup::globals_retired::curbuf
            .get()
            .cast::<*const u8>())
        .add(BUF_ML_FLAGS_OFF)
        .cast::<i32>()
            & ML_EMPTY)
            != 0
        {
            if dict.is_null() {
                crate::message::retired::msg::msg(
                    (&raw const crate::startup::globals_retired::no_lines_msg).cast::<u8>(),
                    0,
                );
                return;
            }
        } else {
            let mut last_check = 100000i64;
            let mut line_count_selected = 0;
            let eol_size = if crate::options::option_retired::c_get_fileformat(
                *crate::startup::globals_retired::curbuf
                    .get()
                    .cast::<*mut c_void>(),
            ) == 1
            {
                2
            } else {
                1
            };

            if l_visual_active {
                let v = *ops_hf::visual();
                if (v.line, v.col, v.extra) < ((*cur).line, (*cur).col, (*cur).extra) {
                    min_pos = v;
                    max_pos = *cur;
                } else {
                    min_pos = *cur;
                    max_pos = v;
                }
                if **ops_hf::selection() == b'e' && max_pos.col > 0 {
                    max_pos.col -= 1;
                }

                if l_visual_mode == 22 {
                    let start_vcol = field::<i32>(oparg, ops_hf::op_start_vcol());
                    let end_vcol = field::<i32>(oparg, ops_hf::op_end_vcol());
                    *field::<bool>(oparg, ops_hf::op_is_visual()) = true;
                    *field::<i32>(oparg, ops_hf::op_motion_type()) = MT_BLOCK_WISE;
                    *field::<i32>(oparg, ops_hf::op_type()) = 0; // OP_NOP
                    // 'showbreak' is cleared around this getvcols() call in the callback.
                    ops_hf::getvcols_no_showbreak(
                        &raw mut min_pos,
                        &raw mut max_pos,
                        start_vcol,
                        end_vcol,
                    );
                    if load::<i32>(w, ops_hf::win_curswant()) == i32::MAX {
                        *end_vcol = i32::MAX;
                    }
                    // Swap the start, end vcol if needed
                    if *end_vcol < *start_vcol {
                        *end_vcol = (*end_vcol).wrapping_add(*start_vcol);
                        *start_vcol = *end_vcol - *start_vcol;
                        *end_vcol -= *start_vcol;
                    }
                }
                line_count_selected = max_pos.line - min_pos.line + 1;
            }

            let mut lnum = 1;
            while lnum <= load::<i32>(b, ops_hf::buf_lines()) {
                // Check for a CTRL-C every 100000 characters.
                if byte_count > last_check {
                    ops_hf::os_breakcheck();
                    if *retired::got_int() {
                        return;
                    }
                    last_check = byte_count + 100000;
                }

                // Do extra processing for VIsual mode.
                if l_visual_active && lnum >= min_pos.line && lnum <= max_pos.line {
                    let mut s: *mut u8 = ptr::null_mut();
                    let mut len = 0i32;

                    if l_visual_mode == 22 {
                        // virtual_op is set from virtual_active() around block_prep() in the callback.
                        {
                            *retired::virtual_op() =
                                i32::from(crate::value::mbyte::retired::virtual_active(
                                    *crate::startup::globals_retired::curwin
                                        .get()
                                        .cast::<*mut c_void>(),
                                ));
                            block_prep(&mut *oparg.cast(), &mut bd, lnum, false);
                            *retired::virtual_op() = 2;
                        }
                        s = bd.textstart;
                        len = bd.textlen;
                    } else if l_visual_mode == i32::from(b'V') {
                        s = ops_hf::line(lnum);
                        len = i32::MAX;
                    } else if l_visual_mode == i32::from(b'v') {
                        let start_col = if lnum == min_pos.line { min_pos.col } else { 0 };
                        let end_col = if lnum == max_pos.line {
                            max_pos.col - start_col + 1
                        } else {
                            i32::MAX
                        };

                        s = ops_hf::line(lnum).offset(start_col as isize);
                        len = end_col;
                    }
                    if !s.is_null() {
                        byte_count_cursor += line_count_info(
                            core::ffi::CStr::from_ptr(s.cast()),
                            &mut word_count_cursor,
                            &mut char_count_cursor,
                            i64::from(len),
                            eol_size,
                        );
                        if lnum == load::<i32>(b, ops_hf::buf_lines())
                            && (*reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                                *crate::startup::globals_retired::curbuf
                                    .get()
                                    .cast::<*mut c_void>(),
                            )
                            .field(reovim_state::typed_refs::buf::EOL)
                                == 0
                                && (*reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                                    *crate::startup::globals_retired::curbuf
                                        .get()
                                        .cast::<*mut c_void>(),
                                )
                                .field(reovim_state::typed_refs::buf::BINARY)
                                    != 0
                                    || *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                                        *crate::startup::globals_retired::curbuf
                                            .get()
                                            .cast::<*mut c_void>(),
                                    )
                                    .field(reovim_state::typed_refs::buf::FIXEOL)
                                        == 0))
                            && (core::ffi::CStr::from_ptr(s.cast()).to_bytes().len() as i32) < len
                        {
                            byte_count_cursor -= i64::from(eol_size);
                        }
                    }
                } else if lnum == (*cur).line {
                    // In non-visual mode, check for the line the cursor is on
                    word_count_cursor += word_count;
                    char_count_cursor += char_count;
                    byte_count_cursor = byte_count
                        + line_count_info(
                            core::ffi::CStr::from_ptr(ops_hf::line(lnum).cast()),
                            &mut word_count_cursor,
                            &mut char_count_cursor,
                            i64::from((*cur).col) + 1,
                            eol_size,
                        );
                }
                // Add to the running totals
                byte_count += line_count_info(
                    core::ffi::CStr::from_ptr(ops_hf::line(lnum).cast()),
                    &mut word_count,
                    &mut char_count,
                    i64::from(i32::MAX),
                    eol_size,
                );
                lnum += 1;
            }

            // Correction for when last line doesn't have an EOL.
            if *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                *crate::startup::globals_retired::curbuf
                    .get()
                    .cast::<*mut c_void>(),
            )
            .field(reovim_state::typed_refs::buf::EOL)
                == 0
                && (*reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                    *crate::startup::globals_retired::curbuf
                        .get()
                        .cast::<*mut c_void>(),
                )
                .field(reovim_state::typed_refs::buf::BINARY)
                    != 0
                    || *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                        *crate::startup::globals_retired::curbuf
                            .get()
                            .cast::<*mut c_void>(),
                    )
                    .field(reovim_state::typed_refs::buf::FIXEOL)
                        == 0)
            {
                byte_count -= i64::from(eol_size);
            }

            bom_count = i64::from(ops_hf::bomb_size());
            if dict.is_null() {
                // The translated message text is formatted and shown by the callback.
                let counts = [
                    word_count_cursor,
                    word_count,
                    char_count_cursor,
                    char_count,
                    byte_count_cursor,
                    byte_count,
                    bom_count,
                ];
                ops_hf::pos_info_message(
                    l_visual_active,
                    l_visual_mode,
                    &raw mut min_pos,
                    &raw mut max_pos,
                    oparg,
                    line_count_selected,
                    counts.as_ptr(),
                );
            }
        }

        if !dict.is_null() {
            let counts = [
                word_count,
                char_count,
                byte_count + bom_count,
                byte_count_cursor,
                char_count_cursor,
                word_count_cursor,
            ];
            ops_hf::pos_info_dict(dict, l_visual_active, counts.as_ptr());
        }
    }
}
export!(reovim_cursor_pos_info,(dict:*mut c_void) -> () => cursor_pos_info(dict.cast::<crate::value::Dict>().as_mut()));

fn pos_le(a: Position, b: Position) -> bool {
    (a.line, a.col, a.extra) <= (b.line, b.col, b.extra)
}

/// Replace the whole area with one character.
fn op_replace(oap: &mut crate::input::buffer::OperatorArguments, mut c: i32) -> i32 {
    let oap = core::ptr::from_mut(oap).cast::<c_void>();
    // SAFETY: `oap` is a valid `OperatorArguments` and `curwin`/`curbuf`/cursor are live.
    unsafe {
        let cur = cursor();
        let b = *ops_hf::current_buf();
        let ostart = field::<Position>(oap, ops_hf::op_start());
        let oend = field::<Position>(oap, ops_hf::op_end());
        let motion_type: i32 = load(oap, ops_hf::op_motion_type());
        let mut n;
        let mut bd = BlockDef::default();
        let mut had_ctrl_v_cr = false;

        if (*(*crate::startup::globals_retired::curbuf
            .get()
            .cast::<*const u8>())
        .add(BUF_ML_FLAGS_OFF)
        .cast::<i32>()
            & ML_EMPTY)
            != 0
            || load::<bool>(oap, ops_hf::op_empty())
        {
            return 1; // nothing to do
        }
        if c == -1 {
            // REPLACE_CR_NCHAR
            had_ctrl_v_cr = true;
            c = 13;
        } else if c == -2 {
            // REPLACE_NL_NCHAR
            had_ctrl_v_cr = true;
            c = 10;
        }

        mb_adjust_opend(&mut *oap.cast());

        if ops_hf::u_save((*ostart).line - 1, (*oend).line + 1) == 0 {
            return 0;
        }

        // block mode replace
        if motion_type == MT_BLOCK_WISE {
            let o_start_vcol: i32 = load(oap, ops_hf::op_start_vcol());
            let o_end_vcol: i32 = load(oap, ops_hf::op_end_vcol());
            bd.is_max =
                i32::from(load::<i32>(*ops_hf::current_win(), ops_hf::win_curswant()) == i32::MAX);
            while (*cur).line <= (*oend).line {
                'body: {
                    (*cur).col = 0; // make sure cursor position is valid
                    ops_hf::block_prep(oap, &raw mut bd, (*cur).line, true);
                    if bd.textlen == 0 && (*ops_hf::virtual_op() == 0 || bd.is_max != 0) {
                        break 'body; // nothing to replace
                    }

                    // n == number of extra chars required
                    // If we split a TAB, it may be replaced by several characters.
                    // Thus the number of characters may increase!
                    // If the range starts in virtual space, count the initial
                    // coladd offset as part of "startspaces"
                    if *ops_hf::virtual_op() != 0 && bd.is_short != 0 && *bd.textstart == 0 {
                        let mut vpos = Position {
                            line: (*cur).line,
                            col: 0,
                            extra: 0,
                        };
                        crate::cursor::retired::entry_getvpos(
                            *crate::startup::globals_retired::curwin
                                .get()
                                .cast::<*mut c_void>(),
                            &raw mut vpos,
                            o_start_vcol,
                        );
                        bd.startspaces += vpos.extra;
                        n = bd.startspaces;
                    } else {
                        // allow for pre spaces
                        n = if bd.startspaces != 0 {
                            bd.start_char_vcols - 1
                        } else {
                            0
                        };
                    }

                    // allow for post spp
                    n += if bd.endspaces != 0 && bd.is_one_char == 0 && bd.end_char_vcols > 0 {
                        bd.end_char_vcols - 1
                    } else {
                        0
                    };
                    // Figure out how many characters to replace.
                    let mut numc = o_end_vcol - o_start_vcol + 1;
                    if bd.is_short != 0 && (*ops_hf::virtual_op() == 0 || bd.is_max != 0) {
                        numc -= (o_end_vcol - bd.end_vcol) + 1;
                    }

                    // A double-wide character can be replaced only up to half the
                    // times.
                    if ops_hf::char2cells(c) > 1 {
                        if (numc & 1) != 0 && bd.is_short == 0 {
                            bd.endspaces += 1;
                            n += 1;
                        }
                        numc /= 2;
                    }
                    let _ = n;

                    let num_chars = numc;
                    let oldp = ops_hf::cursor_line();
                    let oldlen = ops_hf::cursor_line_len();
                    let old_line = core::slice::from_raw_parts(oldp, oldlen as usize);

                    let replace_chars =
                        had_ctrl_v_cr || (c != i32::from(b'\r') && c != i32::from(b'\n'));
                    let mut char_buf = [0u8; 6];
                    let char_len = if replace_chars {
                        ops_hf::char2bytes(c, char_buf.as_mut_ptr()) as usize
                    } else {
                        0
                    };
                    let built = build_block_replace_line(BlockReplaceSpec {
                        old_line,
                        textcol: bd.textcol as usize,
                        textlen: bd.textlen as usize,
                        startspaces: bd.startspaces as usize,
                        endspaces: bd.endspaces as usize,
                        is_short: bd.is_short != 0,
                        replace_chars,
                        replacement_char: &char_buf[..char_len],
                        num_chars,
                    });
                    let newp = built.line.into_xmalloc_cstr();
                    let newrows = built.newrows;
                    let newcols = built.newcols;
                    // replace the line
                    let _ = crate::storage::memline::native::ml_replace((*cur).line, newp, false);
                    reovim_base::editor_globals::set_curbuf_splice_pending(
                        reovim_base::editor_globals::curbuf_splice_pending() + 1,
                    );
                    let baselnum = (*cur).line;
                    if let Some(mut after_buf) = built.split_tail {
                        let _ = crate::storage::memline::native::ml_append(
                            (*cur).line,
                            after_buf.as_mut_ptr(),
                            after_buf.len() as i32,
                            false,
                        );
                        (*cur).line += 1;
                        ops_hf::appended_lines_mark((*cur).line, 1);
                        (*oend).line += 1;
                    }
                    reovim_base::editor_globals::set_curbuf_splice_pending(
                        reovim_base::editor_globals::curbuf_splice_pending() - 1,
                    );
                    ops_hf::extmark_splice(
                        baselnum - 1,
                        bd.textcol,
                        0,
                        bd.textlen,
                        i64::from(bd.textlen),
                        newrows,
                        newcols,
                        i64::from(newrows + newcols),
                    );
                }
                (*cur).line += 1;
            }
        } else {
            // Characterwise or linewise motion replace.
            if motion_type == MT_LINE_WISE {
                (*ostart).col = 0;
                (*cur).col = 0;
                (*oend).col = ops_hf::line_len((*oend).line);
                if (*oend).col != 0 {
                    (*oend).col -= 1;
                }
            } else if !load::<bool>(oap, ops_hf::op_inclusive()) {
                ops_hf::dec(oend);
            }

            while pos_le(*cur, *oend) {
                let mut done = false;

                n = ops_hf::gchar_cursor();
                if n != 0 {
                    let new_byte_len = ops_hf::char2len(c);
                    let old_byte_len = ops_hf::ptr2len(ops_hf::cursor_pos());

                    if new_byte_len > 1 || old_byte_len > 1 {
                        // This is slow, but it handles replacing characters
                        // with composing characters properly.
                        if (*cur).line == (*oend).line {
                            (*oend).col += new_byte_len - old_byte_len;
                        }
                        replace_character(c);
                        done = true;
                    } else {
                        if n == i32::from(TAB) {
                            let mut end_vcol = 0;

                            if (*cur).line == (*oend).line {
                                // oap->end has to be recalculated when
                                // the tab breaks
                                end_vcol = ops_hf::getviscol2((*oend).col, (*oend).extra);
                            }
                            ops_hf::coladvance_force(ops_hf::getviscol());
                            if (*cur).line == (*oend).line {
                                crate::cursor::retired::entry_getvpos(
                                    *crate::startup::globals_retired::curwin
                                        .get()
                                        .cast::<*mut c_void>(),
                                    oend,
                                    end_vcol,
                                );
                            }
                        }
                        // with "coladd" set may move to just after a TAB
                        if ops_hf::gchar_cursor() != 0 {
                            pbyte(*cur, c);
                            done = true;
                        }
                    }
                }
                if !done && *ops_hf::virtual_op() != 0 && (*cur).line == (*oend).line {
                    let mut virtcols = (*oend).extra;

                    if (*cur).line == (*ostart).line
                        && (*ostart).col == (*oend).col
                        && (*ostart).extra != 0
                    {
                        virtcols -= (*ostart).extra;
                    }

                    // oap->end has been trimmed so it's effectively inclusive;
                    // as a result an extra +1 must be counted so we don't
                    // trample the NUL byte.
                    ops_hf::coladvance_force(ops_hf::getviscol2((*oend).col, (*oend).extra) + 1);
                    (*cur).col -= virtcols + 1;
                    while virtcols >= 0 {
                        if ops_hf::char2len(c) > 1 {
                            replace_character(c);
                        } else {
                            pbyte(*cur, c);
                        }
                        if ops_hf::inc(cur) == -1 {
                            break;
                        }
                        virtcols -= 1;
                    }
                }

                // Advance to next character, stop at the end of the file.
                if ops_hf::inc_cursor() == -1 {
                    break;
                }
            }
        }

        *cur = *ostart;
        crate::cursor::retired::entry_check_cursor(
            *crate::startup::globals_retired::curwin
                .get()
                .cast::<*mut c_void>(),
        );
        ops_hf::changed_lines_col((*ostart).line, (*ostart).col, (*oend).line + 1);

        if !((*(crate::startup::globals_retired::cmdmod
            .get()
            .cast_const()
            .cast::<u8>())
        .add(8)
        .cast::<i32>()
            & 0x0040)
            != 0)
        {
            // Set "'[" and "']" marks.
            *field::<Position>(b, ops_hf::buf_op_start()) = *ostart;
            *field::<Position>(b, ops_hf::buf_op_end()) = *oend;
        }

        1
    }
}
export!(reovim_op_replace,(oap:*mut c_void,c:i32) -> i32 => op_replace(&mut *oap.cast(),c));

/// Insert and append operators for Visual mode.
#[allow(clippy::cognitive_complexity)]
fn op_insert(oap: &mut crate::input::buffer::OperatorArguments, count1: i32) {
    let oap = core::ptr::from_mut(oap).cast::<c_void>();
    // SAFETY: `oap` is a valid `OperatorArguments` and `curwin`/`curbuf`/cursor are live.
    unsafe {
        let cur = cursor();
        let ostart = field::<Position>(oap, ops_hf::op_start());
        let oend = field::<Position>(oap, ops_hf::op_end());
        let o_start_vcol = field::<i32>(oap, ops_hf::op_start_vcol());
        let o_end_vcol = field::<i32>(oap, ops_hf::op_end_vcol());
        let o_type = field::<i32>(oap, ops_hf::op_type());
        let motion_type: i32 = load(oap, ops_hf::op_motion_type());
        let mut pre_textlen = 0;
        let mut ind_pre_col = 0;
        let mut ind_pre_vcol = 0;
        // edit() changes this - record it for OP_APPEND
        let mut bd = BlockDef {
            is_max: i32::from(
                load::<i32>(*ops_hf::current_win(), ops_hf::win_curswant()) == i32::MAX,
            ),
            ..BlockDef::default()
        };

        // vis block is still marked. Get rid of it now.
        (*cur).line = (*ostart).line;
        crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_curbuf_later(20);
        ops_hf::update_screen();

        if motion_type == MT_BLOCK_WISE {
            // When 'virtualedit' is used, need to insert the extra spaces before
            // doing block_prep().  When only "block" is used, virtual edit is
            // already disabled, but still need it when calling
            // coladvance_force().
            // coladvance_force() uses get_ve_flags() to get the 'virtualedit'
            // state for the current window.  To override that state, we need to
            // set the window-local value of ve_flags rather than the global value.
            if (*cur).extra > 0 {
                if ops_hf::u_save_cursor() == 0 {
                    return;
                }
                let vcol = if *o_type == OP_APPEND {
                    *o_end_vcol + 1
                } else {
                    ops_hf::getviscol()
                };
                {
                    let ve = reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                        *crate::startup::globals_retired::curwin
                            .get()
                            .cast::<*mut c_void>(),
                    )
                    .field(reovim_state::typed_refs::win::VIRTUAL_FLAGS);
                    let old_ve_flags = *ve;
                    *ve = 0x04;
                    let _ = crate::cursor::retired::entry_coladvance_force(vcol);
                    *ve = old_ve_flags;
                }
                if *o_type == OP_APPEND {
                    (*cur).col -= 1;
                }
            }
            // Get the info about the block before entering the text
            ops_hf::block_prep(oap, &raw mut bd, (*ostart).line, true);
            // Get indent information
            ind_pre_col =
                crate::value::expression::text::retired::entry_getwhitecols_curline() as i32;
            ind_pre_vcol = ops_hf::indent();
            pre_textlen = ops_hf::line_len((*ostart).line) - bd.textcol;
            if *o_type == OP_APPEND {
                pre_textlen -= bd.textlen;
            }
        }

        if *o_type == OP_APPEND {
            if motion_type == MT_BLOCK_WISE && (*cur).extra == 0 {
                // Move the cursor to the character right of the block.
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::startup::globals_retired::curwin
                        .get()
                        .cast::<*mut c_void>(),
                )
                .field(reovim_state::typed_refs::win::SET_CURSWANT) = 1;
                while *ops_hf::cursor_pos() != 0 && (*cur).col < bd.textcol + bd.textlen {
                    (*cur).col += 1;
                }
                if bd.is_short != 0 && bd.is_max == 0 {
                    // First line was too short, make it longer and adjust the
                    // values in "bd".
                    if ops_hf::u_save_cursor() == 0 {
                        return;
                    }
                    let mut i = 0;
                    while i < bd.endspaces {
                        ops_hf::ins_char(i32::from(b' '));
                        i += 1;
                    }
                    bd.textlen += bd.endspaces;
                }
            } else {
                *cur = *oend;
                crate::cursor::retired::entry_check_cursor_col(
                    *crate::startup::globals_retired::curwin
                        .get()
                        .cast::<*mut c_void>(),
                );

                // Works just like an 'i'nsert on the next character.
                if *ops_hf::line((*cur).line) != 0 && *o_start_vcol != *o_end_vcol {
                    ops_hf::inc_cursor();
                }
            }
        }

        let t1 = *ostart;
        let start_insert = *cur;
        let _ = crate::input::edit::retired::entry_edit(0, false, count1);
        // edit() may have moved to another window or buffer
        let cur = cursor();
        let b = *ops_hf::current_buf();

        // When a tab was inserted, and the characters in front of the tab
        // have been converted to a tab as well, the column of the cursor
        // might have actually been reduced, so need to adjust here.
        let orig: Position = load(b, ops_hf::buf_op_start_orig());
        if t1.line == orig.line && !pos_le(t1, orig) {
            *ostart = orig;
        }

        // If user has moved off this line, we don't know what to do, so do
        // nothing.
        // Also don't repeat the insert when Insert mode ended with CTRL-C.
        if (*cur).line != (*ostart).line || (*retired::got_int()) {
            return;
        }

        if motion_type == MT_BLOCK_WISE {
            let mut ind_post_vcol = 0;
            let mut bd2 = BlockDef::default();
            let mut did_indent = false;

            // if indent kicked in, the firstline might have changed
            // but only do that, if the indent actually increased
            let ind_post_col =
                crate::value::expression::text::retired::entry_getwhitecols_curline() as i32;
            if load::<Position>(b, ops_hf::buf_op_start()).col > ind_pre_col
                && ind_post_col > ind_pre_col
            {
                bd.textcol += ind_post_col - ind_pre_col;
                ind_post_vcol = ops_hf::indent();
                bd.start_vcol += ind_post_vcol - ind_pre_vcol;
                did_indent = true;
            }

            // The user may have used ":normal" or CTRL-O to change the position
            // of the first line.  Adjust for it: only if the line itself didn't
            // change and it isn't a "$" block.
            let orig: Position = load(b, ops_hf::buf_op_start_orig());
            if (*ostart).line == orig.line && bd.is_max == 0 && !did_indent {
                let t = ops_hf::getviscol2(orig.col, orig.extra);

                if *o_type == OP_INSERT && (*ostart).col + (*ostart).extra != orig.col + orig.extra
                {
                    (*ostart).col = orig.col;
                    pre_textlen -= t - *o_start_vcol;
                    *o_start_vcol = t;
                } else if *o_type == OP_APPEND
                    && (*ostart).col + (*ostart).extra >= orig.col + orig.extra
                {
                    (*ostart).col = orig.col;
                    // reset pre_textlen to the value of OP_INSERT
                    pre_textlen += bd.textlen;
                    pre_textlen -= t - *o_start_vcol;
                    *o_start_vcol = t;
                    *o_type = OP_INSERT;
                }
            }

            // Spaces and tabs in the indent may have changed to other spaces and
            // tabs.  Get the starting column again and correct the length.
            // Don't do this when "$" used, end-of-line will have changed.
            //
            // if indent was added and the inserted text was after the indent,
            // correct the selection for the new indent.
            let shift = did_indent && bd.textcol - ind_post_col > 0;
            if shift {
                (*ostart).col += ind_post_col - ind_pre_col;
                *o_start_vcol += ind_post_vcol - ind_pre_vcol;
                (*oend).col += ind_post_col - ind_pre_col;
                *o_end_vcol += ind_post_vcol - ind_pre_vcol;
            }
            ops_hf::block_prep(oap, &raw mut bd2, (*ostart).line, true);
            if shift {
                // undo for where "oap" is used below
                (*ostart).col -= ind_post_col - ind_pre_col;
                *o_start_vcol -= ind_post_vcol - ind_pre_vcol;
                (*oend).col -= ind_post_col - ind_pre_col;
                *o_end_vcol -= ind_post_vcol - ind_pre_vcol;
            }
            if bd.is_max == 0 || bd2.textlen < bd.textlen {
                if *o_type == OP_APPEND {
                    pre_textlen += bd2.textlen - bd.textlen;
                    if bd2.endspaces != 0 {
                        bd2.textlen -= 1;
                    }
                }
                bd.textcol = bd2.textcol;
                bd.textlen = bd2.textlen;
            }

            // Subsequent calls to ml_get() flush the firstline data - take a
            // copy of the required string.
            let mut firstline = ops_hf::line((*ostart).line);
            let mut len = ops_hf::line_len((*ostart).line);
            let mut add = bd.textcol;
            let mut offset = 0;
            if *o_type == OP_APPEND {
                add += bd.textlen;
                // account for pressing cursor in insert mode when '$' was used
                let ins: Position = *ops_hf::insstart();
                if bd.is_max != 0 && start_insert.line == ins.line && start_insert.col > ins.col {
                    offset = start_insert.col - ins.col;
                    add -= offset;
                    if *o_end_vcol > offset {
                        *o_end_vcol -= offset + 1;
                    } else {
                        // moved outside of the visual block, what to do?
                        return;
                    }
                }
            }
            add = add.min(len); // short line, point to the NUL
            firstline = firstline.offset(add as isize);
            len -= add;
            let ins_len = len - pre_textlen - offset;
            if pre_textlen >= 0 && ins_len > 0 {
                let mut ins_text = Vec::with_capacity(ins_len as usize + 1);
                ins_text
                    .extend_from_slice(core::slice::from_raw_parts(firstline, ins_len as usize));
                ins_text.push(0);
                // block handled here
                if ops_hf::u_save((*ostart).line, (*oend).line + 1) == 1 {
                    block_insert(
                        &mut *oap.cast(),
                        &ins_text[..ins_len as usize],
                        *o_type == OP_INSERT,
                        &mut bd,
                    );
                }

                (*cur).col = (*ostart).col;
                crate::cursor::retired::entry_check_cursor(
                    *crate::startup::globals_retired::curwin
                        .get()
                        .cast::<*mut c_void>(),
                );
            }
        }
    }
}
export!(reovim_op_insert,(oap:*mut c_void,count1:i32) -> () => op_insert(&mut *oap.cast(),count1));

const OP_DELETE: i32 = 1;
const OP_CHANGE: i32 = 3;
const MT_CHAR_WISE: i32 = 0;

/// Handle a delete operation.
///
/// @return  FAIL if undo failed, OK otherwise.
#[allow(clippy::cognitive_complexity)]
fn op_delete(oap: &mut crate::input::buffer::OperatorArguments) -> i32 {
    let oap = core::ptr::from_mut(oap).cast::<c_void>();
    // SAFETY: `oap` is a valid `OperatorArguments` and `curwin`/`curbuf`/cursor are live.
    unsafe {
        let cur = cursor();
        let b = *ops_hf::current_buf();
        let ostart = field::<Position>(oap, ops_hf::op_start());
        let oend = field::<Position>(oap, ops_hf::op_end());
        let motion = field::<i32>(oap, ops_hf::op_motion_type());
        let op_type: i32 = load(oap, ops_hf::op_type());
        let is_visual: bool = load(oap, ops_hf::op_is_visual());
        let line_count = field::<i32>(oap, ops_hf::op_line_count());
        let mut bd = BlockDef::default();
        let old_lcount: i32 = load(b, ops_hf::buf_lines());

        if (*(*crate::startup::globals_retired::curbuf
            .get()
            .cast::<*const u8>())
        .add(BUF_ML_FLAGS_OFF)
        .cast::<i32>()
            & ML_EMPTY)
            != 0
        {
            // nothing to do
            return 1;
        }

        // Nothing to delete, return here. Do prepare undo, for op_change().
        if load::<bool>(oap, ops_hf::op_empty()) {
            return ops_hf::u_save_cursor();
        }

        if !(*reovim_state::typed_refs::BufferRef::from_raw_unchecked(
            *crate::startup::globals_retired::curbuf
                .get()
                .cast::<*mut c_void>(),
        )
        .field(reovim_state::typed_refs::buf::MODIFIABLE)
            != 0)
        {
            crate::message::retired::msg::emsg(
                (&raw const crate::startup::globals_retired::e_modifiable).cast::<u8>(),
            );
            return 0;
        }

        // use the register given with CTRL_R, defaults to zero
        {
            if *crate::startup::globals_retired::VIsual_select
                .get()
                .cast::<bool>()
                && *(oap).cast::<u8>().add(61).cast::<bool>()
            {
                *(oap).cast::<u8>().add(4).cast::<i32>() =
                    reovim_base::editor_globals::visual_select_reg();
            }
        }

        mb_adjust_opend(&mut *oap.cast());

        'setmarks: {
            // Imitate the strange Vi behaviour: If the delete spans more than one
            // line and motion_type == kMTCharWise and the result is a blank line, make the
            // delete linewise.  Don't do this for the change command or Visual mode.
            if *motion == MT_CHAR_WISE
                && !is_visual
                && *line_count > 1
                && load::<i32>(oap, ops_hf::op_motion_force()) == 0
                && op_type == OP_DELETE
            {
                let mut p = ops_hf::line((*oend).line).offset((*oend).col as isize);
                if *p != 0 {
                    p = p.add(usize::from(load::<bool>(oap, ops_hf::op_inclusive())));
                }
                p = p.add(leading_ascii_blanks(
                    core::ffi::CStr::from_ptr(p.cast()).to_bytes(),
                ));
                if *p == 0 && ops_hf::inindent(0) {
                    *motion = MT_LINE_WISE;
                }
            }

            // Check for trying to delete (e.g. "D") in an empty line.
            // Note: For the change operator it is ok.
            if *motion != MT_LINE_WISE
                && *line_count == 1
                && op_type == OP_DELETE
                && *ops_hf::line((*ostart).line) == 0
            {
                // It's an error to operate on an empty region, when 'E' included in
                // 'cpoptions' (Vi compatible).
                if *ops_hf::virtual_op() != 0 {
                    // Virtual editing: Nothing gets deleted, but we set the '[ and ']
                    // marks as if it happened.
                    break 'setmarks;
                }
                if !crate::text_unicode::entry_vim_strchr(
                    *crate::startup::globals_retired::p_cpo
                        .get()
                        .cast_const()
                        .cast::<*mut u8>(),
                    i32::from(b'E'),
                )
                .is_null()
                {
                    ops_hf::beep_flush();
                }
                return 1;
            }

            // If a yank register was specified, put the deleted text into that
            // register.  For the black hole register '_' don't yank anything.
            // The register handling stays in C; it reports an invalid register.
            if !ops_hf::delete_yank(oap) {
                return 1;
            }

            // block mode delete
            if *motion == MT_BLOCK_WISE {
                if ops_hf::u_save((*ostart).line - 1, (*oend).line + 1) == 0 {
                    return 0;
                }

                let mut lnum = (*cur).line;
                while lnum <= (*oend).line {
                    'body: {
                        ops_hf::block_prep(oap, &raw mut bd, lnum, true);
                        if bd.textlen == 0 {
                            // nothing to delete
                            break 'body;
                        }

                        // Adjust cursor position for tab replaced by spaces and 'lbr'.
                        if lnum == (*cur).line {
                            (*cur).col = bd.textcol + bd.startspaces;
                            (*cur).extra = 0;
                        }

                        let old_slice = core::slice::from_raw_parts(
                            ops_hf::line(lnum),
                            ops_hf::line_len(lnum) as usize,
                        );
                        let newp = build_block_delete_line(
                            old_slice,
                            bd.textcol as usize,
                            bd.textlen as usize,
                            (bd.startspaces + bd.endspaces) as usize,
                        )
                        .into_xmalloc_cstr();
                        // replace the line
                        let _ = crate::storage::memline::native::ml_replace(lnum, newp, false);

                        ops_hf::splice_cols(
                            lnum - 1,
                            bd.textcol,
                            bd.textlen,
                            bd.startspaces + bd.endspaces,
                        );
                    }
                    lnum += 1;
                }

                crate::cursor::retired::entry_check_cursor_col(
                    *crate::startup::globals_retired::curwin
                        .get()
                        .cast::<*mut c_void>(),
                );
                ops_hf::changed_lines_col((*cur).line, (*cur).col, (*oend).line + 1);
                *line_count = 0; // no lines deleted
            } else if *motion == MT_LINE_WISE {
                if op_type == OP_CHANGE {
                    // Delete the lines except the first one.  Temporarily move the
                    // cursor to the next line.  Save the current line number, if the
                    // last line is deleted it may be changed.

                    if *line_count > 1 {
                        let lnum = (*cur).line;
                        (*cur).line += 1;
                        crate::storage::change::retired::del_lines(*line_count - 1, true);
                        (*cur).line = lnum;
                    }
                    if ops_hf::u_save_cursor() == 0 {
                        return 0;
                    }
                    // cursor on first non-white when 'autoindent' is set (remembered
                    // in did_ai/ai_col by the callback), else at column 0
                    {
                        if *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                            *crate::startup::globals_retired::curbuf
                                .get()
                                .cast::<*mut c_void>(),
                        )
                        .field(reovim_state::typed_refs::buf::AUTOINDENT)
                            != 0
                        {
                            crate::input::edit::retired::entry_beginline(0x01);
                            reovim_base::editor_globals::set_did_ai(true);
                            reovim_base::editor_globals::set_ai_col(
                                (*reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                                    *crate::startup::globals_retired::curwin
                                        .get()
                                        .cast::<*mut c_void>(),
                                )
                                .field(reovim_state::typed_refs::win::CURSOR))
                                .col,
                            );
                        } else {
                            crate::input::edit::retired::entry_beginline(0);
                        }
                    }
                    crate::storage::change::retired::truncate_line(0); // delete the rest of the line,
                    // leaving cursor past last char in line
                    if *line_count > 1 {
                        crate::storage::undo::retired::entry_u_clearline(
                            *crate::startup::globals_retired::curbuf
                                .get()
                                .cast::<*mut c_void>(),
                        ); // cancel 'U' command
                    }
                } else {
                    crate::storage::change::retired::del_lines(*line_count, true);
                    ops_hf::beginline(1 | 4); // BL_WHITE | BL_FIX
                    crate::storage::undo::retired::entry_u_clearline(
                        *crate::startup::globals_retired::curbuf
                            .get()
                            .cast::<*mut c_void>(),
                    ); // cancel 'U' command
                }
            } else {
                if *ops_hf::virtual_op() != 0 {
                    // For virtualedit: break the tabs that are partly included.
                    if ops_hf::gchar_pos(ostart) == i32::from(TAB) {
                        let mut endcol = 0;

                        if ops_hf::u_save_cursor() == 0 {
                            // save first line for undo
                            return 0;
                        }
                        if *line_count == 1 {
                            endcol = ops_hf::getviscol2((*oend).col, (*oend).extra);
                        }
                        ops_hf::coladvance_force(ops_hf::getviscol2(
                            (*ostart).col,
                            (*ostart).extra,
                        ));
                        *ostart = *cur;
                        if *line_count == 1 {
                            let _ = crate::cursor::retired::entry_coladvance(
                                *crate::startup::globals_retired::curwin
                                    .get()
                                    .cast::<*mut c_void>(),
                                endcol,
                            );
                            (*oend).col = (*cur).col;
                            (*oend).extra = (*cur).extra;
                            *cur = *ostart;
                        }
                    }

                    // Break a tab only when it's included in the area.
                    if ops_hf::gchar_pos(oend) == i32::from(TAB)
                        && (*oend).extra == 0
                        && load::<bool>(oap, ops_hf::op_inclusive())
                    {
                        // save last line for undo
                        if ops_hf::u_save((*oend).line - 1, (*oend).line + 1) == 0 {
                            return 0;
                        }
                        *cur = *oend;
                        ops_hf::coladvance_force(ops_hf::getviscol2((*oend).col, (*oend).extra));
                        *oend = *cur;
                        *cur = *ostart;
                    }
                    mb_adjust_opend(&mut *oap.cast());
                }

                let inclusive = load::<bool>(oap, ops_hf::op_inclusive());
                if *line_count == 1 {
                    // delete characters within one line
                    if ops_hf::u_save_cursor() == 0 {
                        // save line for undo
                        return 0;
                    }

                    // if 'cpoptions' contains '$', display '$' at end of change
                    if !crate::text_unicode::entry_vim_strchr(
                        *crate::startup::globals_retired::p_cpo
                            .get()
                            .cast_const()
                            .cast::<*mut u8>(),
                        i32::from(b'$'),
                    )
                    .is_null()
                        && op_type == OP_CHANGE
                        && (*oend).line == (*cur).line
                        && !is_visual
                    {
                        ops_hf::display_dollar((*oend).col - i32::from(!inclusive));
                    }

                    let mut n = (*oend).col - (*ostart).col + 1 - i32::from(!inclusive);

                    if *ops_hf::virtual_op() != 0 {
                        // fix up things for virtualedit-delete:
                        // break the tabs which are going to get in our way
                        let len = ops_hf::cursor_line_len();

                        if (*oend).extra != 0
                            && (*oend).col >= len - 1
                            && !((*ostart).extra != 0 && (*oend).col >= len - 1)
                        {
                            n += 1;
                        }
                        // Delete at least one char (e.g, when on a control char).
                        if n == 0 && (*ostart).extra != (*oend).extra {
                            n = 1;
                        }

                        // When deleted a char in the line, reset coladd.
                        if ops_hf::gchar_cursor() != 0 {
                            (*cur).extra = 0;
                        }
                    }

                    let _ = crate::storage::change::retired::del_bytes(
                        n,
                        *ops_hf::virtual_op() == 0,
                        op_type == OP_DELETE && !is_visual,
                    );
                } else {
                    // delete characters between lines

                    // save deleted and changed lines for undo
                    if ops_hf::u_save((*cur).line - 1, (*cur).line + *line_count) == 0 {
                        return 0;
                    }

                    reovim_base::editor_globals::set_curbuf_splice_pending(
                        reovim_base::editor_globals::curbuf_splice_pending() + 1,
                    );
                    let startpos = *cur; // start position for delete
                    let deleted_bytes = get_region_bytecount(
                        reovim_state::typed_refs::BufferRef::from_raw_unchecked(b),
                        startpos.line,
                        (*oend).line,
                        startpos.col,
                        (*oend).col,
                    ) + i64::from(inclusive);
                    crate::storage::change::retired::truncate_line(1); // delete from cursor to end of line

                    let curpos = *cur; // remember curwin->w_cursor
                    (*cur).line += 1;

                    crate::storage::change::retired::del_lines(*line_count - 2, false);

                    // delete from start of line until op_end
                    let n = (*oend).col + 1 - i32::from(!inclusive);
                    (*cur).col = 0;
                    let _ = crate::storage::change::retired::del_bytes(
                        n,
                        *ops_hf::virtual_op() == 0,
                        op_type == OP_DELETE && !is_visual,
                    );
                    *cur = curpos; // restore curwin->w_cursor
                    do_join(2, false, false, false, false);
                    reovim_base::editor_globals::set_curbuf_splice_pending(
                        reovim_base::editor_globals::curbuf_splice_pending() - 1,
                    );
                    ops_hf::extmark_splice(
                        startpos.line - 1,
                        startpos.col,
                        *line_count - 1,
                        n,
                        deleted_bytes,
                        0,
                        0,
                        0,
                    );
                }
                if op_type == OP_DELETE {
                    ops_hf::auto_format();
                }
            }

            ops_hf::msgmore(load::<i32>(b, ops_hf::buf_lines()) - old_lcount);
        }

        if !((*(crate::startup::globals_retired::cmdmod
            .get()
            .cast_const()
            .cast::<u8>())
        .add(8)
        .cast::<i32>()
            & 0x0040)
            != 0)
        {
            let e = field::<Position>(b, ops_hf::buf_op_end());
            if *motion == MT_BLOCK_WISE {
                (*e).line = (*oend).line;
                (*e).col = (*ostart).col;
            } else {
                *e = *ostart;
            }
            *field::<Position>(b, ops_hf::buf_op_start()) = *ostart;
        }

        1
    }
}
export!(reovim_op_delete,(oap:*mut c_void) -> i32 => op_delete(&mut *oap.cast()));

/// Information for redoing the previous Visual selection (C `redo_VIsual_T`).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct RedoVisual {
    rv_mode: i32,       // 'v', 'V', or Ctrl-V
    rv_line_count: i32, // number of lines
    rv_vcol: i32,       // number of cols or end column
    rv_count: i32,      // count for Visual operator
    rv_arg: i32,        // extra argument
}

const OP_NOP: i32 = 0;
const OP_FILTER: i32 = 6;
const OP_JOIN: i32 = 13;
const OP_JOIN_NS: i32 = 14;
const OP_FOLD: i32 = 19;
const OP_FOLDOPEN: i32 = 20;
const OP_FOLDOPENREC: i32 = 21;
const OP_FOLDCLOSE: i32 = 22;
const OP_FOLDCLOSEREC: i32 = 23;
const OP_FOLDDEL: i32 = 24;
const OP_FOLDDELREC: i32 = 25;
const OP_FORMAT2: i32 = 26;
const OP_FUNCTION: i32 = 27;
const CTRL_V: i32 = 22;
const CA_COMMAND_BUSY: i32 = 1;
const CA_NO_ADJ_OP_END: i32 = 2;

/// Handle an operator after Visual mode or when the movement is finished.
/// "gui_yank" is true when yanking text for the clipboard.
#[allow(clippy::cognitive_complexity)]
fn do_pending_operator(
    cap: &mut crate::cursor::mouse::control::Command,
    old_col: i32,
    gui_yank: bool,
) {
    let cap = core::ptr::from_mut(cap).cast::<c_void>();
    // SAFETY: `cap` is a valid `Command` and `curwin`/`curbuf`/cursor are live.
    unsafe {
        // curwin and curbuf can change while an operator runs, so they are read
        // again at every use, as the C code does.
        let cur = || cursor();
        let lines = || load::<i32>(*ops_hf::current_buf(), ops_hf::buf_lines());
        let ch = |c: u8| i32::from(c);

        let oap: *mut c_void = load(cap, ops_hf::cap_oap());
        let o_type = field::<i32>(oap, ops_hf::op_type());
        let o_regname = field::<i32>(oap, ops_hf::op_regname());
        let o_motion = field::<i32>(oap, ops_hf::op_motion_type());
        let o_force = field::<i32>(oap, ops_hf::op_motion_force());
        let o_incl = field::<bool>(oap, ops_hf::op_inclusive());
        let o_end_adjusted = field::<bool>(oap, ops_hf::op_end_adjusted());
        let o_start = field::<Position>(oap, ops_hf::op_start());
        let o_end = field::<Position>(oap, ops_hf::op_end());
        let o_lc = field::<i32>(oap, ops_hf::op_line_count());
        let o_empty = field::<bool>(oap, ops_hf::op_empty());
        let o_isvis = field::<bool>(oap, ops_hf::op_is_visual());
        let o_start_vcol = field::<i32>(oap, ops_hf::op_start_vcol());
        let o_end_vcol = field::<i32>(oap, ops_hf::op_end_vcol());
        let cmdchar: i32 = load(cap, ops_hf::cap_cmdchar());
        let nchar: i32 = load(cap, ops_hf::cap_nchar());
        let c_count0 = field::<i32>(cap, ops_hf::cap_count0());
        let c_count1 = field::<i32>(cap, ops_hf::cap_count1());
        let c_retval = field::<i32>(cap, ops_hf::cap_retval());

        let lbr_saved = load::<i32>(*ops_hf::current_win(), ops_hf::win_lbr()) != 0;

        // The visual area is remembered for redo
        let old_cursor = *cur();
        let is_fold = |t: i32| (OP_FOLD..=OP_FOLDDELREC).contains(&t);
        let lt = |a: Position, b: Position| (a.line, a.col, a.extra) < (b.line, b.col, b.extra);

        // If an operation is pending, handle it...
        if (*ops_hf::finish_op() || *ops_hf::visual_active()) && *o_type != OP_NOP {
            let mut include_line_break = false;
            // Yank can be redone when 'y' is in 'cpoptions', but not when yanking
            // for the clipboard.
            let redo_yank = !crate::text_unicode::entry_vim_strchr(
                *crate::startup::globals_retired::p_cpo
                    .get()
                    .cast_const()
                    .cast::<*mut u8>(),
                ch(b'y'),
            )
            .is_null()
                && !gui_yank;

            // Avoid a problem with unwanted linebreaks.
            reset_lbr();

            *o_isvis = *ops_hf::visual_active();
            if *o_force == ch(b'V') {
                *o_motion = MT_LINE_WISE;
            } else if *o_force == ch(b'v') {
                // If the motion was linewise, "inclusive" is not set.
                // Use "exclusive" to be consistent.  Makes "dvj" work nice.
                if *o_motion == MT_LINE_WISE {
                    *o_incl = false;
                } else if *o_motion == MT_CHAR_WISE {
                    // If the motion already was charwise, toggle "inclusive"
                    *o_incl = !*o_incl;
                }
                *o_motion = MT_CHAR_WISE;
            } else if *o_force == CTRL_V {
                // Change line- or charwise motion into Visual block mode.
                if !*ops_hf::visual_active() {
                    *ops_hf::visual_active() = true;
                    *ops_hf::visual() = *o_start;
                }
                reovim_base::editor_globals::set_visual_mode(CTRL_V);
                *ops_hf::visual_select() = false;
                reovim_base::editor_globals::set_visual_reselect(0);
            }

            // Only redo yank when 'y' flag is in 'cpoptions'.
            // Never redo "zf" (define fold).
            let ex_or_lua = is_ex_cmdchar(&*cap.cast()) || ops_hf::is_lua_key(cmdchar);
            if (redo_yank || *o_type != OP_YANK)
                && ((!*ops_hf::visual_active() || *o_force != 0)
                    // Also redo Operator-pending Visual mode mappings.
                    || (ex_or_lua && *o_type != OP_COLON))
                && cmdchar != ch(b'D')
                && !is_fold(*o_type)
            {
                ops_hf::prep_redo(
                    *o_regname,
                    *c_count0,
                    get_op_char(*o_type),
                    get_extra_op_char(*o_type),
                    *o_force,
                    cmdchar,
                    nchar,
                );
                // the search pattern, command line or Lua reference that goes with it
                ops_hf::redo_append_cmd(cap);
            }

            if reovim_base::editor_globals::redo_visual_busy() != 0 {
                // Redo of an operation on a Visual area. Use the same size from
                // redo_VIsual.rv_line_count and redo_VIsual.rv_vcol.
                let rv = redo_visual_get();
                *o_start = *cur();
                (*cur()).line += rv.rv_line_count - 1;
                (*cur()).line = (*cur()).line.min(lines());
                reovim_base::editor_globals::set_visual_mode(rv.rv_mode);
                if rv.rv_vcol == i32::MAX || reovim_base::editor_globals::visual_mode() == ch(b'v')
                {
                    let curswant = field::<i32>(*ops_hf::current_win(), ops_hf::win_curswant());
                    if reovim_base::editor_globals::visual_mode() == ch(b'v') {
                        if rv.rv_line_count <= 1 {
                            {
                                crate::cursor::viewport::retired::entry_validate_virtcol(
                                    *crate::startup::globals_retired::curwin
                                        .get()
                                        .cast::<*mut c_void>(),
                                );
                                *curswant =
                                    *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                                        *crate::startup::globals_retired::curwin
                                            .get()
                                            .cast::<*mut c_void>(),
                                    )
                                    .field(reovim_state::typed_refs::win::VIRTUAL_COLUMN)
                                        + rv.rv_vcol
                                        - 1;
                            }
                        } else {
                            *curswant = rv.rv_vcol;
                        }
                    } else {
                        *curswant = i32::MAX;
                    }
                    let _ = crate::cursor::retired::entry_coladvance(
                        *crate::startup::globals_retired::curwin
                            .get()
                            .cast::<*mut c_void>(),
                        *curswant,
                    );
                }
                *c_count0 = rv.rv_count;
                *c_count1 = if *c_count0 == 0 { 1 } else { *c_count0 };
            } else if *ops_hf::visual_active() {
                if !gui_yank {
                    // Save the current VIsual area for '< and '> marks, and "gv"
                    ops_hf::save_visual_for_gv();
                }

                // In Select mode, a linewise selection is operated upon like a
                // charwise selection.
                // Special case: gH<Del> deletes the last line.
                if *ops_hf::visual_select()
                    && reovim_base::editor_globals::visual_mode() == ch(b'V')
                    && load::<i32>(
                        load::<*mut c_void>(cap, ops_hf::cap_oap()),
                        ops_hf::op_type(),
                    ) != OP_DELETE
                {
                    if lt(*ops_hf::visual(), *cur()) {
                        (*ops_hf::visual()).col = 0;
                        (*cur()).col = ops_hf::line_len((*cur()).line);
                    } else {
                        (*cur()).col = 0;
                        (*ops_hf::visual()).col = ops_hf::line_len((*ops_hf::visual()).line);
                    }
                    reovim_base::editor_globals::set_visual_mode(ch(b'v'));
                } else if reovim_base::editor_globals::visual_mode() == ch(b'v') {
                    // If 'selection' is "exclusive", backup one character for
                    // charwise selections.
                    include_line_break = ops_hf::unadjust_for_sel();
                }

                *o_start = *ops_hf::visual();
                if reovim_base::editor_globals::visual_mode() == ch(b'V') {
                    (*o_start).col = 0;
                    (*o_start).extra = 0;
                }
            }

            // Set oap->start to the first position of the operated text, oap->end
            // to the end of the operated text.  w_cursor is equal to oap->start.
            if lt(*o_start, *cur()) {
                // Include folded lines completely.
                if !*ops_hf::visual_active() {
                    if crate::fold::retired::entry_hasFolding(
                        *crate::startup::globals_retired::curwin
                            .get()
                            .cast::<*mut c_void>(),
                        (*o_start).line,
                        &raw mut (*o_start).line,
                        ptr::null_mut(),
                    ) {
                        (*o_start).col = 0;
                    }
                    if ((*cur()).col > 0 || *o_incl || *o_motion == MT_LINE_WISE)
                        && crate::fold::retired::entry_hasFolding(
                            *crate::startup::globals_retired::curwin
                                .get()
                                .cast::<*mut c_void>(),
                            (*cur()).line,
                            ptr::null_mut(),
                            &raw mut (*cur()).line,
                        )
                    {
                        (*cur()).col = ops_hf::cursor_line_len();
                    }
                }
                *o_end = *cur();
                *cur() = *o_start;

                // w_virtcol may have been updated; if the cursor goes back to its
                // previous position w_virtcol becomes invalid and isn't updated
                // automatically.
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::startup::globals_retired::curwin
                        .get()
                        .cast::<*mut c_void>(),
                )
                .field(reovim_state::typed_refs::win::VALID) &= !0x08;
            } else {
                // Include folded lines completely.
                if !*ops_hf::visual_active() && *o_motion == MT_LINE_WISE {
                    if crate::fold::retired::entry_hasFolding(
                        *crate::startup::globals_retired::curwin
                            .get()
                            .cast::<*mut c_void>(),
                        (*cur()).line,
                        &raw mut (*cur()).line,
                        ptr::null_mut(),
                    ) {
                        (*cur()).col = 0;
                    }
                    if crate::fold::retired::entry_hasFolding(
                        *crate::startup::globals_retired::curwin
                            .get()
                            .cast::<*mut c_void>(),
                        (*o_start).line,
                        ptr::null_mut(),
                        &raw mut (*o_start).line,
                    ) {
                        (*o_start).col = ops_hf::line_len((*o_start).line);
                    }
                }
                *o_end = *o_start;
                *o_start = *cur();
            }

            // Just in case lines were deleted that make the position invalid.
            crate::cursor::retired::entry_check_pos(
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::startup::globals_retired::curwin
                        .get()
                        .cast::<*mut c_void>(),
                )
                .field(reovim_state::typed_refs::win::BUFFER),
                o_end,
            );
            *o_lc = (*o_end).line - (*o_start).line + 1;

            // Set "virtual_op" before resetting VIsual_active.
            *ops_hf::virtual_op() = i32::from(crate::value::mbyte::retired::virtual_active(
                *crate::startup::globals_retired::curwin
                    .get()
                    .cast::<*mut c_void>(),
            ));

            if *ops_hf::visual_active() || reovim_base::editor_globals::redo_visual_busy() != 0 {
                get_op_vcol(&mut *oap.cast(), redo_visual_get().rv_vcol, true);

                if reovim_base::editor_globals::redo_visual_busy() == 0 && !gui_yank {
                    // Prepare to reselect and redo Visual: this is based on the
                    // size of the Visual text
                    reovim_base::editor_globals::set_resel_visual_mode(
                        reovim_base::editor_globals::visual_mode(),
                    );
                    if load::<i32>(*ops_hf::current_win(), ops_hf::win_curswant()) == i32::MAX {
                        reovim_base::editor_globals::set_resel_visual_vcol(i32::MAX);
                    } else {
                        if reovim_base::editor_globals::visual_mode() != CTRL_V {
                            ops_hf::vvcol(o_end, ptr::null_mut(), o_end_vcol);
                        }
                        if reovim_base::editor_globals::visual_mode() == CTRL_V || *o_lc <= 1 {
                            if reovim_base::editor_globals::visual_mode() != CTRL_V {
                                ops_hf::vvcol(o_start, o_start_vcol, ptr::null_mut());
                            }
                            reovim_base::editor_globals::set_resel_visual_vcol(
                                *o_end_vcol - *o_start_vcol + 1,
                            );
                        } else {
                            reovim_base::editor_globals::set_resel_visual_vcol(*o_end_vcol);
                        }
                    }
                    reovim_base::editor_globals::set_resel_visual_line_count(*o_lc);
                }

                // can't redo yank (unless 'y' is in 'cpoptions') and ":"
                if (redo_yank || *o_type != OP_YANK)
                    && *o_type != OP_COLON
                    && !is_fold(*o_type)
                    && *o_force == 0
                {
                    // Prepare for redoing.  Only use the nchar field for "r",
                    // otherwise it might be the second char of the operator.
                    if cmdchar == ch(b'g') && (nchar == ch(b'n') || nchar == ch(b'N')) {
                        // "gn" and "gN" are a bit different
                        ops_hf::prep_redo(
                            *o_regname,
                            *c_count0,
                            get_op_char(*o_type),
                            get_extra_op_char(*o_type),
                            *o_force,
                            cmdchar,
                            nchar,
                        );
                    } else if !is_ex_cmdchar(&*cap.cast()) && !ops_hf::is_lua_key(cmdchar) {
                        let opchar = get_op_char(*o_type);
                        let extra_opchar = get_extra_op_char(*o_type);
                        let mut nc = if *o_type == OP_REPLACE { nchar } else { 0 };

                        // reverse what nv_replace() did
                        if nc == -1 {
                            nc = 13;
                        } else if nc == -2 {
                            nc = 10;
                        }

                        if opchar == ch(b'g') && extra_opchar == ch(b'@') {
                            // also repeat the count for 'operatorfunc'
                            ops_hf::prep_redo_num2(
                                *o_regname,
                                0,
                                0,
                                ch(b'v'),
                                *c_count0,
                                opchar,
                                extra_opchar,
                                nc,
                            );
                        } else {
                            ops_hf::prep_redo(*o_regname, 0, 0, ch(b'v'), opchar, extra_opchar, nc);
                        }
                    }
                    if reovim_base::editor_globals::redo_visual_busy() == 0 {
                        redo_visual_set(RedoVisual {
                            rv_mode: reovim_base::editor_globals::resel_visual_mode(),
                            rv_vcol: reovim_base::editor_globals::resel_visual_vcol(),
                            rv_line_count: reovim_base::editor_globals::resel_visual_line_count(),
                            rv_count: *c_count0,
                            rv_arg: load(cap, ops_hf::cap_arg()),
                        });
                    }
                }

                // oap->inclusive defaults to true.
                // If oap->end is on a NUL (empty line) oap->inclusive becomes
                // false.  This makes "d}P" and "v}dP" work the same.
                if *o_force == 0 || *o_motion == MT_LINE_WISE {
                    *o_incl = true;
                }
                if reovim_base::editor_globals::visual_mode() == ch(b'V') {
                    *o_motion = MT_LINE_WISE;
                } else if reovim_base::editor_globals::visual_mode() == ch(b'v') {
                    *o_motion = MT_CHAR_WISE;
                    if *ops_hf::pos_ptr(o_end) == 0
                        && (include_line_break || *ops_hf::virtual_op() == 0)
                    {
                        *o_incl = false;
                        // Try to include the newline, unless it's an operator
                        // that works on lines only.
                        if **ops_hf::selection() != b'o'
                            && op_on_lines(*o_type) == 0
                            && (*o_end).line < lines()
                        {
                            (*o_end).line += 1;
                            (*o_end).col = 0;
                            (*o_end).extra = 0;
                            *o_lc += 1;
                        }
                    }
                }

                reovim_base::editor_globals::set_redo_visual_busy(0);

                // Switch Visual off now, so screen updating does
                // not show inverted text when the screen is redrawn.
                // With OP_YANK and sometimes with OP_COLON and OP_FILTER there is
                // no screen redraw, so it is done here to remove the inverted
                // part.
                if !gui_yank {
                    *ops_hf::visual_active() = false;
                    {
                        crate::cursor::mouse::retired::entry_setmouse();
                        *crate::startup::globals_retired::mouse_dragging
                            .get()
                            .cast::<i32>() = 0;
                        crate::value::normal_mode::retired::entry_may_clear_cmdline();
                    }
                    if (*o_type == OP_YANK
                        || *o_type == OP_COLON
                        || *o_type == OP_FUNCTION
                        || *o_type == OP_FILTER)
                        && *o_force == 0
                    {
                        // Make sure redrawing is correct.
                        restore_lbr(lbr_saved);
                        crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_curbuf_later(20);
                    }
                }
            }

            // Include the trailing byte of a multi-byte char.
            if *o_incl {
                let l = ops_hf::ptr2len(ops_hf::pos_ptr(o_end));
                if l > 1 {
                    (*o_end).col += l - 1;
                }
            }
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                *crate::startup::globals_retired::curwin
                    .get()
                    .cast::<*mut c_void>(),
            )
            .field(reovim_state::typed_refs::win::SET_CURSWANT) = 1;

            // oap->empty is set when start and end are the same.  The inclusive
            // flag affects this too, unless yanking and the end is on a NUL.
            *o_empty = *o_motion != MT_LINE_WISE
                && (!*o_incl || (*o_type == OP_YANK && ops_hf::gchar_pos(o_end) == 0))
                && ((*o_start).line, (*o_start).col, (*o_start).extra)
                    == ((*o_end).line, (*o_end).col, (*o_end).extra)
                && !(*ops_hf::virtual_op() != 0 && (*o_start).extra != (*o_end).extra);
            // For SELECT mode, 'cpo' flag 'E' is ignored: an empty region is
            // an error then.
            let empty_region_error = *o_empty
                && !crate::text_unicode::entry_vim_strchr(
                    *crate::startup::globals_retired::p_cpo
                        .get()
                        .cast_const()
                        .cast::<*mut u8>(),
                    ch(b'E'),
                )
                .is_null();

            // Force a redraw when operating on an empty Visual region, when
            // 'modifiable is off or creating a fold.
            if *o_isvis
                && (*o_empty
                    || !(*reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                        *crate::startup::globals_retired::curbuf
                            .get()
                            .cast::<*mut c_void>(),
                    )
                    .field(reovim_state::typed_refs::buf::MODIFIABLE)
                        != 0)
                    || *o_type == OP_FOLD)
            {
                restore_lbr(lbr_saved);
                crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_curbuf_later(20);
            }

            // If the end of an operator is in column one while oap->motion_type
            // is kMTCharWise and oap->inclusive is false, we put op_end after the last
            // character in the previous line. If op_start is on or before the
            // first non-blank in the line, the operator becomes linewise
            // (strange, but that's the way vi does it).
            if *o_motion == MT_CHAR_WISE
                && !*o_incl
                && (*c_retval & CA_NO_ADJ_OP_END) == 0
                && (*o_end).col == 0
                && (!*o_isvis || **ops_hf::selection() == b'o')
                && *o_lc > 1
            {
                *o_end_adjusted = true; // remember that we did this
                *o_lc -= 1;
                (*o_end).line -= 1;
                if ops_hf::inindent(0) {
                    *o_motion = MT_LINE_WISE;
                } else {
                    (*o_end).col = ops_hf::line_len((*o_end).line);
                    if (*o_end).col != 0 {
                        (*o_end).col -= 1;
                        *o_incl = true;
                    }
                }
            } else {
                *o_end_adjusted = false;
            }

            let beep_cancel = || {
                crate::upcalls_l6_ui::reovim_upcall_l6u_vim_beep(4096);
                crate::input::buffer::retired::CancelRedo();
            };
            match *o_type {
                OP_LSHIFT | OP_RSHIFT => {
                    op_shift(&mut *oap.cast(), true, if *o_isvis { *c_count1 } else { 1 });
                    ops_hf::auto_format();
                }

                OP_JOIN_NS | OP_JOIN => {
                    *o_lc = (*o_lc).max(2);
                    if (*cur()).line + *o_lc - 1 > lines() {
                        ops_hf::beep_flush();
                    } else {
                        do_join(*o_lc as usize, *o_type == OP_JOIN, true, true, true);
                        ops_hf::auto_format();
                    }
                }

                OP_DELETE => {
                    reovim_base::editor_globals::set_visual_reselect(0); // don't reselect now
                    if empty_region_error {
                        beep_cancel();
                    } else {
                        op_delete(&mut *oap.cast());
                        // save cursor line for undo if it wasn't saved yet
                        if *o_motion == MT_LINE_WISE
                            && ops_hf::has_format_option(ch(b'a'))
                            && ops_hf::u_save_cursor() == 1
                        {
                            ops_hf::auto_format();
                        }
                    }
                }

                OP_YANK => {
                    if empty_region_error {
                        if !gui_yank {
                            beep_cancel();
                        }
                    } else {
                        restore_lbr(lbr_saved);
                        *field::<bool>(oap, ops_hf::op_excl_tr_ws()) = cmdchar == ch(b'z');
                        let _ = crate::input::register::retired::entry_op_yank(oap, !gui_yank);
                    }
                    crate::cursor::retired::entry_check_cursor_col(
                        *crate::startup::globals_retired::curwin
                            .get()
                            .cast::<*mut c_void>(),
                    );
                }

                OP_CHANGE => {
                    reovim_base::editor_globals::set_visual_reselect(0); // don't reselect now
                    if empty_region_error {
                        beep_cancel();
                    } else {
                        // This is a new edit command, not a restart.  Need to
                        // remember it to make i_CTRL-O work with mappings for
                        // Visual mode.  But do this only once and not when typed.
                        let restart_edit_save = if *ops_hf::key_typed() {
                            0
                        } else {
                            reovim_base::editor_globals::restart_edit()
                        };
                        reovim_base::editor_globals::set_restart_edit(0);

                        // Restore linebreak, so that when the user edits it looks as before.
                        restore_lbr(lbr_saved);

                        // trigger TextChangedI
                        *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                            *crate::startup::globals_retired::curbuf
                                .get()
                                .cast::<*mut c_void>(),
                        )
                        .field(reovim_state::typed_refs::buf::LAST_INSERT_TICK) =
                            *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                                *crate::startup::globals_retired::curbuf
                                    .get()
                                    .cast::<*mut c_void>(),
                            )
                            .field(reovim_state::typed_refs::buf::CHANGEDTICK);

                        if op_change(&mut *oap.cast()) != 0 {
                            // will call edit()
                            *c_retval |= CA_COMMAND_BUSY;
                        }
                        if reovim_base::editor_globals::restart_edit() == 0 {
                            reovim_base::editor_globals::set_restart_edit(restart_edit_save);
                        }
                    }
                }

                OP_FILTER | OP_INDENT | OP_COLON => {
                    if *o_type == OP_FILTER {
                        // "!\r" goes to the redo buffer, or bangredo is set
                        {
                            if !crate::text_unicode::entry_vim_strchr(
                                *crate::startup::globals_retired::p_cpo
                                    .get()
                                    .cast_const()
                                    .cast::<*mut u8>(),
                                i32::from(b'!'),
                            )
                            .is_null()
                            {
                                crate::input::buffer::retired::AppendToRedobuff(
                                    c"!\r".as_ptr().cast::<u8>(),
                                );
                            } else {
                                *crate::startup::globals_retired::bangredo
                                    .get()
                                    .cast::<bool>() = true;
                            }
                        }
                    }
                    // If 'equalprg' is empty, do the indenting internally.
                    if *o_type == OP_INDENT && *ops_hf::equalprg() == 0 {
                        // the callback picks lisp, 'indentexpr' or C indenting
                        ops_hf::op_reindent_internal(oap);
                    } else {
                        op_colon(&mut *oap.cast());
                    }
                }

                OP_TILDE | OP_UPPER | OP_LOWER | OP_ROT13 => {
                    if empty_region_error {
                        beep_cancel();
                    } else {
                        op_tilde(&mut *oap.cast());
                    }
                    crate::cursor::retired::entry_check_cursor_col(
                        *crate::startup::globals_retired::curwin
                            .get()
                            .cast::<*mut c_void>(),
                    );
                }

                OP_FORMAT => {
                    if **reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                        *crate::startup::globals_retired::curbuf
                            .get()
                            .cast::<*mut c_void>(),
                    )
                    .field(reovim_state::typed_refs::buf::FORMATEXPR)
                    .cast::<*const u8>()
                        != 0
                    {
                        ops_hf::op_formatexpr(oap); // use expression
                    } else if **ops_hf::formatprg() != 0
                        || *load::<*const u8>(*ops_hf::current_buf(), ops_hf::buf_fp()) != 0
                    {
                        op_colon(&mut *oap.cast()); // use external command
                    } else {
                        ops_hf::op_format(oap, false); // use internal function
                    }
                }

                OP_FORMAT2 => ops_hf::op_format(oap, true), // use internal function

                OP_FUNCTION => {
                    let _save_redo_visual = RedoVisualGuard::save();

                    // Restore linebreak, so that when the user edits it looks as before.
                    restore_lbr(lbr_saved);
                    // call 'operatorfunc'
                    op_function(&*oap.cast());
                }

                OP_INSERT | OP_APPEND => {
                    reovim_base::editor_globals::set_visual_reselect(0); // don't reselect now
                    if empty_region_error {
                        beep_cancel();
                    } else {
                        // This is a new edit command, not a restart.  Need to
                        // remember it to make i_CTRL-O work with mappings for
                        // Visual mode.  But do this only once.
                        let restart_edit_save = reovim_base::editor_globals::restart_edit();
                        reovim_base::editor_globals::set_restart_edit(0);

                        // Restore linebreak, so that when the user edits it looks as before.
                        restore_lbr(lbr_saved);

                        // trigger TextChangedI
                        *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                            *crate::startup::globals_retired::curbuf
                                .get()
                                .cast::<*mut c_void>(),
                        )
                        .field(reovim_state::typed_refs::buf::LAST_INSERT_TICK) =
                            *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                                *crate::startup::globals_retired::curbuf
                                    .get()
                                    .cast::<*mut c_void>(),
                            )
                            .field(reovim_state::typed_refs::buf::CHANGEDTICK);

                        op_insert(&mut *oap.cast(), *c_count1);

                        // Reset linebreak, so that formatting works correctly.
                        reset_lbr();

                        // TODO(vim): when inserting in several lines, should format all
                        // the lines.
                        ops_hf::auto_format();

                        if reovim_base::editor_globals::restart_edit() == 0 {
                            reovim_base::editor_globals::set_restart_edit(restart_edit_save);
                        } else {
                            *c_retval |= CA_COMMAND_BUSY;
                        }
                    }
                }

                OP_REPLACE => {
                    reovim_base::editor_globals::set_visual_reselect(0); // don't reselect now
                    if empty_region_error {
                        beep_cancel();
                    } else {
                        // Restore linebreak, so that when the user edits it looks as before.
                        restore_lbr(lbr_saved);

                        op_replace(&mut *oap.cast(), nchar);
                    }
                }

                OP_FOLD => {
                    reovim_base::editor_globals::set_visual_reselect(0); // don't reselect now
                    crate::fold::retired::entry_foldCreate(
                        *crate::startup::globals_retired::curwin
                            .get()
                            .cast::<*mut c_void>(),
                        *o_start,
                        *o_end,
                    );
                }

                OP_FOLDOPEN | OP_FOLDOPENREC | OP_FOLDCLOSE | OP_FOLDCLOSEREC => {
                    reovim_base::editor_globals::set_visual_reselect(0); // don't reselect now
                    crate::fold::retired::entry_opFoldRange(
                        *o_start,
                        *o_end,
                        i32::from(*o_type == OP_FOLDOPEN || *o_type == OP_FOLDOPENREC),
                        i32::from(*o_type == OP_FOLDOPENREC || *o_type == OP_FOLDCLOSEREC),
                        *o_isvis,
                    );
                }

                OP_FOLDDEL | OP_FOLDDELREC => {
                    reovim_base::editor_globals::set_visual_reselect(0); // don't reselect now
                    crate::fold::retired::entry_deleteFold(
                        *crate::startup::globals_retired::curwin
                            .get()
                            .cast::<*mut c_void>(),
                        (*o_start).line,
                        (*o_end).line,
                        i32::from(*o_type == OP_FOLDDELREC),
                        *o_isvis,
                    );
                }

                OP_NR_ADD | OP_NR_SUB => {
                    if empty_region_error {
                        beep_cancel();
                    } else {
                        *ops_hf::visual_active() = true;
                        restore_lbr(lbr_saved);
                        op_addsub(&mut *oap.cast(), *c_count1, redo_visual_get().rv_arg != 0);
                        *ops_hf::visual_active() = false;
                    }
                    crate::cursor::retired::entry_check_cursor_col(
                        *crate::startup::globals_retired::curwin
                            .get()
                            .cast::<*mut c_void>(),
                    );
                }
                _ => ops_hf::clearopbeep(oap),
            }
            *ops_hf::virtual_op() = -1; // kNone
            if !gui_yank {
                // if 'sol' not set, go back to old column for some commands
                if *ops_hf::startofline() == 0
                    && *o_motion == MT_LINE_WISE
                    && !*o_end_adjusted
                    && (*o_type == OP_LSHIFT || *o_type == OP_RSHIFT || *o_type == OP_DELETE)
                {
                    reset_lbr();
                    *field::<i32>(*ops_hf::current_win(), ops_hf::win_curswant()) = old_col;
                    let _ = crate::cursor::retired::entry_coladvance(
                        *crate::startup::globals_retired::curwin
                            .get()
                            .cast::<*mut c_void>(),
                        old_col,
                    );
                }
            } else {
                *cur() = old_cursor;
            }
            ops_hf::clearop(oap);
            reovim_base::editor_globals::set_motion_force(0);
        }
        restore_lbr(lbr_saved);
    }
}
export!(reovim_do_pending_operator,(cap:*mut c_void,old_col:i32,gui_yank:bool) -> () => do_pending_operator(&mut *cap.cast(),old_col,gui_yank));

pub mod direct {
    pub use super::reovim_clear_oparg as clear_oparg;
}

struct AddsubFormatSpec {
    n: u64,
    negative: bool,
    visual: bool,
    was_positive: bool,
    pre: i32,
    firstdigit: i32,
    do_oct: bool,
    hex_upper: bool,
    length: i32,
}

/// Pure Safe Rust formatter for `<C-A>`/`<C-X>` numeric replacement strings (decimal, octal,
/// hex, binary) including sign, prefix, and zero-padding preservation.
fn format_addsub_number(spec: AddsubFormatSpec) -> Vec<u8> {
    let mut length = spec.length;
    let mut out = Vec::with_capacity(
        usize::try_from(length)
            .unwrap_or(0)
            .saturating_add(NUMBUFLEN),
    );
    if spec.negative && (!spec.visual || spec.was_positive) {
        out.push(b'-');
    }
    if spec.pre != 0 {
        out.push(b'0');
        length -= 1;
    }
    let pre_is = |a: u8, b: u8| spec.pre == i32::from(a) || spec.pre == i32::from(b);
    if pre_is(b'b', b'B') || pre_is(b'x', b'X') {
        out.push(spec.pre as u8);
        length -= 1;
    }

    let digits: Vec<u8> = if pre_is(b'b', b'B') {
        let mut bin = Vec::new();
        let mut bits = 64usize;
        while bits > 0 && (spec.n >> (bits - 1)) & 0x1 == 0 {
            bits -= 1;
        }
        while bits > 0 && bin.len() < NUMBUFLEN - 1 {
            bits -= 1;
            bin.push(if (spec.n >> bits) & 0x1 != 0 {
                b'1'
            } else {
                b'0'
            });
        }
        bin
    } else if spec.pre == 0 {
        format!("{}", spec.n).into_bytes()
    } else if spec.pre == i32::from(b'0') {
        format!("{:o}", spec.n).into_bytes()
    } else if spec.hex_upper {
        format!("{:X}", spec.n).into_bytes()
    } else {
        format!("{:x}", spec.n).into_bytes()
    };
    length -= digits.len() as i32;

    if spec.firstdigit == i32::from(b'0') && !(spec.do_oct && spec.pre == 0) {
        while length > 0 {
            length -= 1;
            out.push(b'0');
        }
    }
    out.extend_from_slice(&digits);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_op_type_specials_and_table_lookup() {
        let table: [[u8; 3]; 4] = [
            [0, 0, 0],       // 0: OP_NOP
            [b'd', 0, 3],    // 1: OP_DELETE
            [b'y', 0, 0],    // 2: OP_YANK
            [b'g', b'u', 2], // 3: OP_LOWER
        ];
        assert_eq!(
            resolve_op_type(&table, i32::from(b'r'), 99),
            Some(OP_REPLACE)
        );
        assert_eq!(resolve_op_type(&table, i32::from(b'~'), 0), Some(OP_TILDE));
        assert_eq!(
            resolve_op_type(&table, i32::from(b'g'), CTRL_A),
            Some(OP_NR_ADD)
        );
        assert_eq!(
            resolve_op_type(&table, i32::from(b'g'), CTRL_X),
            Some(OP_NR_SUB)
        );
        assert_eq!(
            resolve_op_type(&table, i32::from(b'z'), i32::from(b'y')),
            Some(OP_YANK)
        );
        assert_eq!(resolve_op_type(&table, i32::from(b'd'), 0), Some(1));
        assert_eq!(
            resolve_op_type(&table, i32::from(b'g'), i32::from(b'u')),
            Some(3)
        );
        assert_eq!(resolve_op_type(&table, i32::from(b'?'), 0), None);
    }

    #[test]
    fn vts_at_and_vts_sum_repeat_last_width() {
        let vts = [4, 2, 8];
        assert_eq!(vts_at(&vts, 0), 0);
        assert_eq!(vts_at(&vts, 1), 4);
        assert_eq!(vts_at(&vts, 2), 2);
        assert_eq!(vts_at(&vts, 3), 8);
        assert_eq!(vts_at(&vts, 5), 8);

        assert_eq!(vts_sum(&vts, 0), 0);
        assert_eq!(vts_sum(&vts, 1), 4);
        assert_eq!(vts_sum(&vts, 2), 6);
        assert_eq!(vts_sum(&vts, 3), 14);
        assert_eq!(vts_sum(&vts, 5), 30);
    }

    #[test]
    fn compute_new_sw_and_vts_indent_shift_and_round() {
        // shiftwidth=4, unrounded
        assert_eq!(compute_new_sw_indent(6, false, false, 1, 4), 10);
        assert_eq!(compute_new_sw_indent(6, true, false, 1, 4), 2);
        assert_eq!(compute_new_sw_indent(2, true, false, 1, 4), 0);
        // shiftwidth=4, rounded
        assert_eq!(compute_new_sw_indent(6, false, true, 1, 4), 8);
        assert_eq!(compute_new_sw_indent(6, true, true, 1, 4), 4);
        assert_eq!(compute_new_sw_indent(8, true, true, 1, 4), 4);

        // vartabstop=[4, 2, 8] -> stops at 0, 4, 6, 14, 22
        let vts = [4, 2, 8];
        assert_eq!(compute_new_vts_indent(5, false, true, 1, &vts), 6);
        assert_eq!(compute_new_vts_indent(5, true, true, 1, &vts), 4);
        assert_eq!(compute_new_vts_indent(5, false, false, 1, &vts), 7);
        assert_eq!(compute_new_vts_indent(5, true, false, 2, &vts), 0);
    }

    #[test]
    fn comment_flags_has_flag_and_leading_blanks() {
        assert!(comment_flags_has_com_end(b"ex:*/"));
        assert!(!comment_flags_has_com_end(b"s1:/*"));
        assert!(!comment_flags_has_com_end(b"mb:*"));
        assert!(!comment_flags_has_com_end(b""));

        assert!(has_flag_bytes(b"hex,octal", b'x'));
        assert!(!has_flag_bytes(b"hex,octal", b'z'));

        assert_eq!(leading_ascii_blanks(b" \t foo"), 3);
        assert_eq!(leading_ascii_blanks(b"foo"), 0);
        assert_eq!(leading_ascii_blanks(b"  \t"), 3);
    }

    #[test]
    fn format_addsub_number_handles_decimal_hex_octal_binary_and_zero_padding() {
        assert_eq!(
            format_addsub_number(AddsubFormatSpec {
                n: 42,
                negative: true,
                visual: false,
                was_positive: false,
                pre: 0,
                firstdigit: b'0'.into(),
                do_oct: false,
                hex_upper: false,
                length: 4,
            }),
            b"-0042"
        );
        assert_eq!(
            format_addsub_number(AddsubFormatSpec {
                n: 0x0a,
                negative: false,
                visual: false,
                was_positive: false,
                pre: b'x'.into(),
                firstdigit: b'0'.into(),
                do_oct: false,
                hex_upper: true,
                length: 4,
            }),
            b"0x0A"
        );
        assert_eq!(
            format_addsub_number(AddsubFormatSpec {
                n: 0b101,
                negative: false,
                visual: false,
                was_positive: false,
                pre: b'b'.into(),
                firstdigit: b'0'.into(),
                do_oct: false,
                hex_upper: false,
                length: 6,
            }),
            b"0b0101"
        );
        assert_eq!(
            format_addsub_number(AddsubFormatSpec {
                n: 8,
                negative: false,
                visual: false,
                was_positive: false,
                pre: b'0'.into(),
                firstdigit: b'0'.into(),
                do_oct: true,
                hex_upper: false,
                length: 3,
            }),
            b"010"
        );
    }

    #[test]
    fn redo_visual_guard_saves_and_restores_state() {
        let initial = RedoVisual {
            rv_mode: i32::from(b'V'),
            rv_line_count: 3,
            rv_vcol: 12,
            rv_count: 2,
            rv_arg: 1,
        };
        redo_visual_set(initial);
        {
            let _guard = RedoVisualGuard::save();
            redo_visual_set(RedoVisual {
                rv_mode: i32::from(b'v'),
                rv_line_count: 9,
                rv_vcol: 4,
                rv_count: 5,
                rv_arg: 0,
            });
            assert_eq!(redo_visual_get().rv_mode, i32::from(b'v'));
            assert_eq!(redo_visual_get().rv_line_count, 9);
        }
        let restored = redo_visual_get();
        assert_eq!(restored.rv_mode, initial.rv_mode);
        assert_eq!(restored.rv_line_count, initial.rv_line_count);
        assert_eq!(restored.rv_vcol, initial.rv_vcol);
        assert_eq!(restored.rv_count, initial.rv_count);
        assert_eq!(restored.rv_arg, initial.rv_arg);
        redo_visual_set(EMPTY_REDO_VISUAL);
    }

    #[test]
    fn xmalloc_line_builders_handle_shift_insert_change_and_delete() {
        let right = build_shift_right_line(b"  hello", 2, 1, 2, 2);
        assert_eq!(right.as_slice(), b"  \t  hello");

        let left = build_shift_left_line(b"  \thello", 2, 3, 3);
        assert_eq!(left.as_slice(), b"     hello");

        // Block insert without tab split.
        let (ins, end_col, skipped) = build_block_insert_line(b"abcdef", 2, 1, b"XY", Some(4));
        assert_eq!(ins.as_slice(), b"ab XYcdef");
        assert_eq!(end_col, 5);
        assert_eq!(skipped, 0);

        // Block insert splitting a TAB (width 4, 1 space before -> 3 spaces after, TAB skipped).
        let (ins_tab, end_col_tab, skipped_tab) =
            build_block_insert_line(b"a\tz", 1, 1, b"XY", Some(4));
        assert_eq!(ins_tab.as_slice(), b"a XY   z");
        assert_eq!(end_col_tab, 7);
        assert_eq!(skipped_tab, 1);

        let changed = build_block_change_line(b"hello", 2, 3, b"ZZ");
        assert_eq!(changed.as_slice(), b"he   ZZllo");

        let deleted = build_block_delete_line(b"abcdef", 1, 3, 2);
        assert_eq!(deleted.as_slice(), b"a  ef");
    }

    #[test]
    fn join_line_builder_and_block_replace_line_match_c_layout() {
        let mut jb = JoinLineBuilder::with_count(3);
        jb.push_segment(b"hello", 0, 0);
        jb.push_segment(b"world", 1, 4);
        jb.push_segment(b"!", 2, 1);
        assert_eq!(jb.len(), 14);
        let (joined, shifts) = jb.finish();
        assert_eq!(joined.as_slice(), b"hello world  !");
        assert_eq!(shifts, vec![(0, 0), (2, 3), (12, -1)]);

        // Block replace with multibyte char, start/end spaces, non-short line.
        let rep = build_block_replace_line(BlockReplaceSpec {
            old_line: b"abcdef",
            textcol: 1,
            textlen: 3,
            startspaces: 1,
            endspaces: 2,
            is_short: false,
            replace_chars: true,
            replacement_char: "é".as_bytes(),
            num_chars: 2,
        });
        assert_eq!(rep.line.as_slice(), "a éé  ef".as_bytes());
        assert!(rep.split_tail.is_none());
        assert_eq!(rep.newrows, 0);
        assert_eq!(rep.newcols, 1 + 4 + 2);

        // Block replace on a short line omits endspaces and tail.
        let short_rep = build_block_replace_line(BlockReplaceSpec {
            old_line: b"ab",
            textcol: 2,
            textlen: 0,
            startspaces: 2,
            endspaces: 3,
            is_short: true,
            replace_chars: true,
            replacement_char: b"X",
            num_chars: 2,
        });
        assert_eq!(short_rep.line.as_slice(), b"ab  XX");
        assert_eq!(short_rep.newcols, 4);

        // Block replace with CR/NL splits into prefix+startspaces and NUL-terminated tail.
        let split = build_block_replace_line(BlockReplaceSpec {
            old_line: b"abcdef",
            textcol: 2,
            textlen: 2,
            startspaces: 1,
            endspaces: 0,
            is_short: false,
            replace_chars: false,
            replacement_char: b"",
            num_chars: 0,
        });
        assert_eq!(split.line.as_slice(), b"ab ");
        assert_eq!(split.split_tail.as_deref(), Some(b"ef\0".as_slice()));
        assert_eq!(split.newrows, 1);
        assert_eq!(split.newcols, 0);
    }

    #[test]
    fn block_def_default_is_zeroed() {
        let bd = BlockDef::default();
        assert!(bd.textstart.is_null());
        assert_eq!(
            [
                bd.startspaces,
                bd.endspaces,
                bd.textlen,
                bd.textcol,
                bd.start_vcol,
                bd.end_vcol,
                bd.is_short,
                bd.is_max,
                bd.is_one_char,
                bd.pre_whitesp,
                bd.pre_whitesp_c,
                bd.end_char_vcols,
                bd.start_char_vcols,
            ],
            [0; 13]
        );
    }

    #[test]
    fn line_count_info_bytes_counts_words_utf8_and_eol() {
        let mut wc = 0;
        let mut cc = 0;
        let bytes = line_count_info_bytes("hello 세계".as_bytes(), &mut wc, &mut cc, 100, 1, false);
        assert_eq!(bytes, 13); // 5 + 1 + 6 + 1 (eol)
        assert_eq!(wc, 2);
        assert_eq!(cc, 9); // 5 + 1 + 2 + 1 (eol)

        let mut wc2 = 0;
        let mut cc2 = 0;
        let trunc = line_count_info_bytes(b"foo bar baz", &mut wc2, &mut cc2, 7, 1, false);
        assert_eq!(trunc, 7);
        assert_eq!(wc2, 2);
        assert_eq!(cc2, 7);
    }
}
