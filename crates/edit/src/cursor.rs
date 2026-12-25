//! Cursor bounds, visual-column movement, and horizontal scrolling.
pub mod mouse;
pub mod plines;
pub mod retired;
pub mod shape;
pub mod shape_retired;
pub mod upcall_exports;
pub mod viewport;
use crate::input::edit::text::CharacterSizeContext;
use crate::value::mbyte::Position;
use crate::value::operators::XmallocLineBuf;
use core::{ffi::c_void, ptr};
use reovim_state::typed_refs::{
    BufferRef, FieldOffset, LiveBuffer, LiveWindow, LiveWindowMut, WindowRef, WindowTag, win,
};

/// Editor mode mask bits from `state_defs.h`.
const MODE_INSERT: i32 = 0x10;
const MODE_TERMINAL: i32 = 0x80;

/// Virtualedit option bitflags (`kOptVeFlagAll`, `kOptVeFlagOneMore`).
const VE_FLAG_ALL: u32 = 4;
const VE_FLAG_ONEMORE: u32 = 8;

/// Window `w_valid` bitflags invalidated when cursor or `w_leftcol` changes.
pub(crate) use reovim_base::typed_refs::w_valid::*;
const VALID_CURSOR_POSITION_MASK: i32 =
    VALID_WROW | VALID_WCOL | VALID_VIRTCOL | VALID_CHEIGHT | VALID_CROW | VALID_TOPLINE;

/// Pure Safe Rust predicate determining whether the cursor may sit one column past EOL.
fn allow_past_eol(
    state: i32,
    restart_edit: i32,
    visual_non_old: bool,
    ve_flags: u32,
    wcol: i32,
) -> bool {
    state & (MODE_INSERT | MODE_TERMINAL) != 0
        || restart_edit != 0
        || visual_non_old
        || (ve_flags & VE_FLAG_ONEMORE != 0 && wcol < MAXCOL)
}

/// Pure Safe Rust calculation of byte column index for `MAXCOL` in `coladvance2`.
fn compute_eol_target_col(linelen: i32, more: bool) -> i32 {
    linelen - 1 + i32::from(more)
}

/// Pure Safe Rust `curswant` calculation from visual line length for `$`/`MAXCOL` advance.
fn compute_eol_curswant(linetabsize: i32, more: bool) -> i32 {
    let want = linetabsize + i32::from(more);
    if want > 0 { want - 1 } else { want }
}

/// Pure Safe Rust fold-aware line-distance counter between `cur` and `line`.
fn count_folded_lines(cur: i32, line: i32, mut fold_end: impl FnMut(i32) -> i32) -> i32 {
    let (mut from, to) = (line.min(cur), line.max(cur));
    let mut result = 0;
    while from < to {
        from = fold_end(from) + 1;
        result += 1;
    }
    if from > to {
        result -= 1;
    }
    if line < cur { -result } else { result }
}

/// Pure Safe Rust line-number clamp for `check_cursor_lnum`, respecting closed folds at EOF.
fn clamp_cursor_lnum(
    line: i32,
    line_count: i32,
    fold_start: impl FnOnce(i32) -> Option<i32>,
) -> i32 {
    let mut clamped = if line > line_count {
        fold_start(line_count).unwrap_or(line_count)
    } else {
        line
    };
    if clamped <= 0 {
        clamped = 1;
    }
    clamped
}

/// Pure Safe Rust bounds clamp for `check_pos` against buffer line count and line length.
fn clamp_pos_to_buffer(
    position: &mut Position,
    line_count: i32,
    line_len: impl FnOnce(i32) -> i32,
) {
    position.line = position.line.min(line_count);
    if position.col > 0 {
        position.col = position.col.min(line_len(position.line));
    }
}

/// Pure Safe Rust predicate determining whether `adjust_cursor_col` should step back from EOL.
fn should_step_back_from_eol(
    col: i32,
    visual_active: bool,
    sel_first_byte: u8,
    char_at_col: impl FnOnce() -> i32,
) -> bool {
    col > 0 && (!visual_active || sel_first_byte == b'o') && char_at_col() == 0
}

/// Pure Safe Rust target column when `virtcol` falls inside the `sidescrolloff` margin.
fn compute_leftcol_sidescroll_target(
    virtcol: i32,
    leftcol: i32,
    last: i64,
    siso: i64,
) -> Option<i32> {
    let max_col = (last - siso) as i32;
    let min_col = i64::from(leftcol) + siso;
    if virtcol > max_col {
        Some(max_col)
    } else if i64::from(virtcol) < min_col {
        Some(min_col as i32)
    } else {
        None
    }
}

/// Planned horizontal cursor snap when `vvcol` extends outside `[leftcol, last]`.
#[derive(Debug, PartialEq, Eq)]
enum LeftcolSnapOutcome {
    None,
    Advance(i32),
    AdvanceOrResetLeftcol {
        advance_to: i32,
        fallback_leftcol: i32,
    },
}

/// Pure Safe Rust planner for horizontal cursor clamping in `set_leftcol`.
fn plan_leftcol_snap(start: i32, end: i32, last: i64, leftcol: i32) -> LeftcolSnapOutcome {
    if end > last as i32 {
        LeftcolSnapOutcome::Advance(start - 1)
    } else if start < leftcol {
        LeftcolSnapOutcome::AdvanceOrResetLeftcol {
            advance_to: end + 1,
            fallback_leftcol: start,
        }
    } else {
        LeftcolSnapOutcome::None
    }
}

/// Pure Safe Rust builder for padding a line with spaces at EOL during virtualedit `coladvance2`.
fn build_virtualedit_eol_pad(line: &[u8], idx: usize, pad_spaces: usize) -> XmallocLineBuf {
    let prefix = &line[..idx.min(line.len())];
    let mut out = XmallocLineBuf::with_capacity(prefix.len() + pad_spaces);
    out.push_slice(prefix);
    out.push_repeat(b' ', pad_spaces);
    out
}

/// Pure Safe Rust builder for expanding a single character (typically TAB) into spaces during
/// virtualedit `coladvance2`.
fn build_virtualedit_tab_expand(line: &[u8], idx: usize, tab_cells: usize) -> XmallocLineBuf {
    let prefix_end = idx.min(line.len());
    let tail = line.get(prefix_end + 1..).unwrap_or(&[]);
    let mut out = XmallocLineBuf::with_capacity(prefix_end + tab_cells + tail.len());
    out.push_slice(&line[..prefix_end]);
    out.push_repeat(b' ', tab_cells);
    out.push_slice(tail);
    out
}

/// Action planned for virtualedit line expansion during `coladvance2`.
enum VirtualEditOutcome {
    None,
    Abort,
    Replace {
        newline: XmallocLineBuf,
        insert_col: i32,
        old_len: i32,
        new_len: i32,
        new_idx: i32,
        new_col: i32,
    },
}

/// Pure Safe Rust planner for virtualedit EOL padding or tab expansion in `coladvance2`.
fn plan_virtualedit_adjustment(
    bytes_with_nul: &[u8],
    idx: i32,
    col: i32,
    wcol: i32,
    csize: i32,
) -> VirtualEditOutcome {
    let idx_usize = idx.max(0) as usize;
    let line_slice = &bytes_with_nul[..bytes_with_nul.len().saturating_sub(1)];
    if bytes_with_nul.get(idx_usize).copied().unwrap_or(0) == 0 {
        let correct = wcol - col;
        VirtualEditOutcome::Replace {
            newline: build_virtualedit_eol_pad(line_slice, idx_usize, correct.max(0) as usize),
            insert_col: idx,
            old_len: 0,
            new_len: correct,
            new_idx: idx + correct,
            new_col: wcol,
        }
    } else {
        let correct = wcol - col - csize + 1;
        if -correct > csize {
            return VirtualEditOutcome::Abort;
        }
        VirtualEditOutcome::Replace {
            newline: build_virtualedit_tab_expand(line_slice, idx_usize, csize.max(0) as usize),
            insert_col: idx,
            old_len: 1,
            new_len: csize,
            new_idx: idx + csize - 1 + correct,
            new_col: col + correct,
        }
    }
}

/// Pure Safe Rust wrap-clamped target column calculation for `coladvance2` when `finetune` is set.
fn clamp_wrap_wcol(wcol: i32, width: i32, line_vcol_max: i32, in_insert: bool) -> i32 {
    if width > 0 && wcol / width > line_vcol_max / width && (!in_insert || wcol > line_vcol_max + 1)
    {
        (line_vcol_max / width + 1) * width - 1
    } else {
        wcol
    }
}

/// Pure Safe Rust virtualedit `coladd` (`extra`) calculation for `coladvance2` finetuning.
fn compute_virtualedit_extra(wcol: i32, col: i32, view_width: i32) -> i32 {
    let diff = wcol - col;
    if diff > 0 && diff < MAXCOL - 2 * view_width {
        diff
    } else {
        0
    }
}

/// Pure Safe Rust cursor-column bounds clamp for `check_cursor_col`.
/// Returns `(clamped_col, needs_mb_adjust)`.
fn clamp_cursor_col_bounds(col: i32, len: i32, allow_past_eol: bool) -> (i32, bool) {
    if len == 0 {
        (0, false)
    } else if col >= len {
        if allow_past_eol {
            (len, false)
        } else {
            (len - 1, true)
        }
    } else if col < 0 {
        (0, false)
    } else {
        (col, false)
    }
}

/// Pure Safe Rust `coladd` (`extra`) recalculation after `check_cursor_col` clamps `col`.
fn clamp_cursor_coladd(
    oldcol: i32,
    oldadd: i32,
    new_col: i32,
    cur_extra: i32,
    ve_flags: u32,
    line_len: i32,
    char_cell_span: impl FnOnce() -> i32,
) -> i32 {
    if oldcol == MAXCOL {
        0
    } else if ve_flags == VE_FLAG_ALL {
        if oldadd > new_col {
            let extra = oldadd - new_col;
            if new_col + 1 < line_len {
                extra.min(char_cell_span())
            } else {
                extra
            }
        } else {
            0
        }
    } else {
        cur_extra
    }
}

/// Pure Safe Rust visual-start bounds clamp for `check_visual_pos`.
fn clamp_visual_pos(pos: &mut Position, line_count: i32, line_len: impl FnOnce(i32) -> i32) {
    if pos.line > line_count {
        pos.line = line_count;
        pos.col = 0;
        pos.extra = 0;
    } else {
        let len = line_len(pos.line);
        if pos.col > len {
            pos.col = len;
            pos.extra = 0;
        }
    }
}

/// Pure Safe Rust UTF-8 character decode at byte column `col` of `line` (returns `0` at EOL).
fn gchar_at_col(line: &[u8], col: i32) -> i32 {
    let Ok(col_idx) = usize::try_from(col) else {
        return 0;
    };
    crate::utf8::decode_with_length_slice(line.get(col_idx..).unwrap_or(&[])).1
}

/// Pure Safe Rust decode of the character immediately before byte column `col` in a NUL-terminated line slice.
fn char_before_col_in_cstr(line_cstr: &[u8], col: i32) -> i32 {
    let Ok(col_idx) = usize::try_from(col) else {
        return -1;
    };
    if col_idx == 0 || col_idx >= line_cstr.len() {
        return -1;
    }
    let prev_idx = col_idx - 1;
    let off = crate::value::mbyte::utf_head_off_slice(line_cstr, prev_idx);
    let start = prev_idx - off;
    crate::utf8::decode_with_length_slice(&line_cstr[start..]).1
}

/// Pure Safe Rust initial grapheme-cluster `StrCharInfo` decoder over a NUL-terminated line slice.
fn decode_cstr_char_info(bytes: &[u8], ptr: *mut u8) -> crate::render::StrCharInfo {
    const CORRECTIONS: [u32; 7] = [
        1 << 31,
        1 << 31,
        (0x80u32 + (0xc0 << 6)).wrapping_neg(),
        (0x80u32 + (0x80 << 6) + (0xe0 << 12)).wrapping_neg(),
        (0x80u32 + (0x80 << 6) + (0x80 << 12) + (0xf0 << 18)).wrapping_neg(),
        (0x80u32 + (0x80 << 6) + (0x80 << 12) + (0x80 << 18) + (0xf8 << 24)).wrapping_neg(),
        (0x80u32 + (0x80 << 6) + (0x80 << 12) + (0x80 << 18) + (0x80 << 24)).wrapping_neg(),
    ];
    let first = bytes.first().copied().unwrap_or(0);
    if first < 0x80 {
        return crate::render::StrCharInfo {
            ptr,
            chr: crate::render::CharInfo {
                value: i32::from(first),
                len: 1,
            },
        };
    }
    let len = crate::utf8::lead_length(first);
    let check_count = len.max(2);
    let mut code = u32::from(first);
    let value = if let Some(seq) = bytes.get(1..check_count)
        && seq.iter().all(|&b| b & 0xc0 == 0x80)
    {
        for &b in seq {
            code = (code << 6).wrapping_add(u32::from(b));
        }
        code.wrapping_add(CORRECTIONS[len]) as i32
    } else {
        -1
    };
    crate::render::StrCharInfo {
        ptr,
        chr: crate::render::CharInfo {
            value,
            len: if value < 0 { 1 } else { len as i32 },
        },
    }
}

/// Pure Safe Rust grapheme cluster byte length at `col` within a NUL-terminated line slice.
pub(crate) fn cluster_len_in_cstr(line_cstr: &[u8], col: usize, arabic_shaping: bool) -> usize {
    let tail = line_cstr.get(col..).unwrap_or(&[]);
    let Some(&b0) = tail.first() else {
        return 0;
    };
    if b0 == 0 {
        return 0;
    }
    if b0 < 0x80 && tail.get(1).copied().unwrap_or(0) < 0x80 {
        return 1;
    }
    crate::grapheme::cluster_len_slice::<false>(tail, arabic_shaping, |c1, c2, state| {
        crate::utf8proc::grapheme_break_stateful(c1, c2, Some(state))
    })
}

/// Returns the display cell width of the leading grapheme cluster in `bytes`.
#[inline]
pub(crate) fn ptr2cells_slice(bytes: &[u8]) -> i32 {
    if bytes.is_empty() {
        return 0;
    }
    let mut stack = [0u8; 65];
    let arabic = crate::value::mbyte::arabic_shaping();
    let n = crate::grapheme::cluster_len_slice::<true>(bytes, arabic, |c1, c2, st| {
        crate::utf8proc::grapheme_break_stateful(c1, c2, Some(st))
    })
    .min(bytes.len())
    .max(1)
    .min(stack.len() - 1);
    stack[..n].copy_from_slice(&bytes[..n]);
    stack[n] = 0;
    // SAFETY: `stack` holds one NUL-terminated grapheme cluster.
    unsafe { crate::value::expression::text::reovim_ptr2cells(stack.as_ptr()) }
}

/// Pure Safe Rust cursor increment (`inc_cursor` / `ml_increment`) over a NUL-terminated line slice.
fn inc_pos_on_slice(
    pos: &mut Position,
    line_cstr: &[u8],
    line_count: i32,
    arabic_shaping: bool,
) -> i32 {
    if pos.col != MAXCOL
        && let Ok(col) = usize::try_from(pos.col)
        && line_cstr.get(col).copied().unwrap_or(0) != 0
    {
        let len = cluster_len_in_cstr(line_cstr, col, arabic_shaping);
        pos.col += len as i32;
        return if line_cstr.get(col + len).copied().unwrap_or(0) != 0 {
            0
        } else {
            2
        };
    }
    if pos.line != line_count {
        pos.col = 0;
        pos.line += 1;
        pos.extra = 0;
        1
    } else {
        -1
    }
}

/// First phase of `dec_cursor` (`ml_decrement`): updates `pos.extra`/`pos.line`/`pos.col`
/// and returns `None` at BOF (`(1, 0)`), or `Some(step_result)` (`0` same line, `1` prev line).
fn dec_pos_step(pos: &mut Position) -> Option<i32> {
    pos.extra = 0;
    if pos.col == MAXCOL {
        Some(0)
    } else if pos.col > 0 {
        pos.col -= 1;
        Some(0)
    } else if pos.line > 1 {
        pos.line -= 1;
        Some(1)
    } else {
        None
    }
}

/// Second phase of `dec_cursor` (`ml_decrement`): clamps `pos.col` to the target line's
/// NUL-terminated slice and steps back to the grapheme cluster head.
fn dec_pos_finish_on_slice(pos: &mut Position, line_cstr: &[u8], step_result: i32) -> i32 {
    if pos.col == MAXCOL || step_result == 1 {
        pos.col = line_cstr.len().saturating_sub(1) as i32;
    }
    if let Ok(col_idx) = usize::try_from(pos.col) {
        pos.col -= crate::value::mbyte::utf_head_off_slice(line_cstr, col_idx) as i32;
    }
    step_result
}

#[repr(C)]
pub struct CharSize {
    pub width: i32,
    pub head: i32,
}
/// `offsetof(buf_T, b_ml.ml_line_count)`
pub const BUF_LINES: usize = 8;
/// `offsetof(win_T, w_set_curswant)`
pub(crate) const WIN_SET_CURSWANT: usize = 152;

#[inline]
pub(crate) fn curwin() -> WindowRef {
    crate::value::window::host::curwin_live()
        .expect("live curwin")
        .raw()
}
#[inline]
pub(crate) fn curbuf() -> BufferRef {
    crate::value::window::host::curbuf_live()
        .expect("live curbuf")
        .raw()
}
#[inline]
fn live_win<'a>(w: WindowRef) -> LiveWindow<'a> {
    // SAFETY: `WindowRef` carries a live `win_T` pointer on the main editor thread.
    unsafe { w.as_live() }
}
#[inline]
fn live_win_mut<'a>(w: WindowRef) -> LiveWindowMut<'a> {
    // SAFETY: `WindowRef` carries a live writable `win_T` pointer on the main editor thread.
    unsafe { w.as_live_mut() }
}
#[inline]
fn live_buf<'a>(b: BufferRef) -> LiveBuffer<'a> {
    // SAFETY: `BufferRef` carries a live `buf_T` pointer on the main editor thread.
    unsafe { b.as_live() }
}
#[inline]
fn win_buffer(w: WindowRef) -> BufferRef {
    live_win(w).buffer().expect("live w_buffer").raw()
}
#[inline]
pub fn buf_line_len(b: BufferRef, line: i32) -> i32 {
    with_buf_line(b, line, |bytes| bytes.len() as i32)
}
#[inline]
pub(crate) fn buf_line_count(b: BufferRef) -> i32 {
    live_buf(b).line_count()
}

#[inline]
fn with_buf_line_cstr_raw<R>(b: BufferRef, line: i32, f: impl FnOnce(&[u8], *mut u8) -> R) -> R {
    // SAFETY: `BufferRef` carries a live `buf_T` pointer; the line slice does not outlive `f`.
    let (ptr, len) = unsafe { crate::storage::memline::ml_get_with_length(b.as_ptr(), line) };
    if ptr.is_null() {
        let mut empty = [0u8; 1];
        let empty_ptr = empty.as_mut_ptr();
        return f(&empty, empty_ptr);
    }
    // SAFETY: `ml_get_with_length` returns a NUL-terminated line of `len` bytes (`len + 1` readable).
    let bytes_with_nul = unsafe { core::slice::from_raw_parts(ptr, len.max(0) as usize + 1) };
    f(bytes_with_nul, ptr)
}

#[inline]
pub(crate) fn with_buf_line<R>(b: BufferRef, line: i32, f: impl FnOnce(&[u8]) -> R) -> R {
    with_buf_line_cstr_raw(b, line, |cstr, _| f(&cstr[..cstr.len().saturating_sub(1)]))
}

#[inline]
pub(crate) fn with_buf_line_cstr<R>(b: BufferRef, line: i32, f: impl FnOnce(&[u8]) -> R) -> R {
    with_buf_line_cstr_raw(b, line, |cstr, _| f(cstr))
}

#[inline]
fn with_buf_line_cstr_mut(b: BufferRef, line: i32, f: impl FnOnce(&mut [u8])) {
    // SAFETY: `BufferRef` carries a live `buf_T` pointer; `reovim_ml_get_mut` caches `line` as writable.
    let ptr = unsafe { crate::storage::memline::reovim_ml_get_mut(b.as_ptr(), line) };
    if ptr.is_null() {
        return;
    }
    let len = buf_line_len(b, line);
    // SAFETY: `reovim_ml_get_mut` and `buf_line_len` yield `len + 1` writable bytes for `line`.
    let bytes_with_nul = unsafe { core::slice::from_raw_parts_mut(ptr, len.max(0) as usize + 1) };
    f(bytes_with_nul);
}

#[inline]
fn buf_line_byte_at(b: BufferRef, line: i32, col: i32) -> Option<u8> {
    let col_idx = usize::try_from(col).ok()?;
    with_buf_line(b, line, |bytes| bytes.get(col_idx).copied())
}

#[inline]
fn buf_line_ptr(b: BufferRef, line: i32) -> *mut u8 {
    // SAFETY: `BufferRef` carries a live `buf_T` pointer.
    unsafe { crate::storage::memline::reovim_ml_get_buf(b.as_ptr(), line) }
}

/// Safe grapheme-cluster cursor over a borrowed NUL-terminated memline buffer.
pub(crate) struct LineWalker<'a> {
    bytes_with_nul: &'a [u8],
    base: *mut u8,
    ci: crate::render::StrCharInfo,
}

impl LineWalker<'_> {
    #[inline]
    fn as_mut_ptr(&self) -> *mut u8 {
        self.base
    }

    #[inline]
    fn bytes_with_nul(&self) -> &[u8] {
        self.bytes_with_nul
    }

    /// The text of the line without the NUL.
    #[inline]
    pub(crate) fn text(&self) -> &[u8] {
        &self.bytes_with_nul[..self.bytes_with_nul.len() - 1]
    }

    /// Prepares `ctx` for the characters of this line. The result goes into `char_size`.
    #[inline]
    pub(crate) fn init_size(
        &self,
        ctx: &mut CharacterSizeContext,
        win: WindowRef,
        line: i32,
    ) -> bool {
        plines::init(ctx, win, line, self.base)
    }

    #[inline]
    fn decode(&self, at: usize) -> crate::render::StrCharInfo {
        decode_cstr_char_info(&self.bytes_with_nul[at..], self.base.wrapping_add(at))
    }

    /// The character at byte `at` and the offset of the character after it.
    #[inline]
    pub(crate) fn char_at(&self, at: usize) -> (i32, usize) {
        let ci = self.decode(at);
        let next = plines::next(ci);
        (ci.chr.value, next.ptr as usize - self.base as usize)
    }

    /// Cells the character at byte `at` takes when it starts at column `col`.
    #[inline]
    pub(crate) fn width_at(
        &self,
        ctx: &mut CharacterSizeContext,
        fast: bool,
        at: usize,
        col: i32,
    ) -> i32 {
        plines::size_decoded(ctx, fast, self.decode(at), col).width
    }

    #[inline]
    pub(crate) fn offset(&self) -> usize {
        (self.ci.ptr as usize)
            .saturating_sub(self.base as usize)
            .min(self.bytes_with_nul.len().saturating_sub(1))
    }

    #[inline]
    pub(crate) fn is_nul(&self) -> bool {
        self.bytes_with_nul[self.offset()] == 0
    }

    /// Moves the walk to the character that starts at byte `at`.
    #[inline]
    pub(crate) fn move_to(&mut self, at: usize) {
        self.ci = self.decode(at);
    }

    /// The character the walk is at; the byte itself where the text is not valid.
    #[inline]
    pub(crate) fn character(&self) -> i32 {
        if self.ci.chr.value < 0 {
            i32::from(self.bytes_with_nul[self.offset()])
        } else {
            self.ci.chr.value
        }
    }

    #[inline]
    pub(crate) fn char_size(
        &self,
        ctx: &mut CharacterSizeContext,
        fast: bool,
        col: i32,
    ) -> CharSize {
        plines::size_decoded(ctx, fast, self.ci, col)
    }

    #[inline]
    pub(crate) fn advance(&mut self) {
        self.ci = plines::next(self.ci);
    }
}

#[inline]
pub(crate) fn with_line_walker<R>(
    b: BufferRef,
    line: i32,
    f: impl FnOnce(LineWalker<'_>) -> R,
) -> R {
    with_buf_line_cstr_raw(b, line, |bytes_with_nul, base| {
        let ci = decode_cstr_char_info(bytes_with_nul, base);
        f(LineWalker {
            bytes_with_nul,
            base,
            ci,
        })
    })
}

#[inline]
pub(crate) fn replace_curbuf_line(line: i32, newline: XmallocLineBuf) {
    // SAFETY: Transfers ownership of `xmalloc`-allocated NUL-terminated `newline` to `ml_replace`.
    unsafe {
        crate::storage::memline::native::ml_replace(line, newline.into_xmalloc_cstr(), false);
    }
}

/// Inserts `text` before the cursor and moves the cursor behind it.
pub(crate) fn insert_text(text: &[u8]) {
    // SAFETY: `text` is readable for its length and the insertion only reads it.
    unsafe {
        crate::storage::change::retired::ins_str(text.as_ptr().cast_mut(), text.len());
    }
}

pub(crate) use crate::storage::change::reovim_change_insert_character as insert_char;

/// Inserts `text` the way typed characters go in: Replace mode overwrites with them.
pub(crate) fn insert_bytes(text: &[u8]) {
    // SAFETY: `text` is readable for its length and the insertion only reads it.
    unsafe {
        crate::storage::change::retired::ins_bytes_len(text.as_ptr().cast_mut(), text.len());
    }
}

#[inline]
fn notify_inserted_bytes(line: i32, col: i32, old_len: i32, new_len: i32) {
    crate::storage::change::retired::inserted_bytes(line, col, old_len, new_len);
}

#[inline]
fn mark_mb_adjustpos(b: BufferRef, pos: &mut Position) {
    crate::value::marks::adjust_mb_pos(b, pos);
}

#[inline]
fn win_ve_flags(w: WindowRef) -> u32 {
    live_win(w).virtual_edit_flags()
}

#[inline]
fn win_linetabsize(w: WindowRef, line: i32) -> i32 {
    plines::linetabsize(w, line)
}

#[inline]
fn win_linetabsize_eol(w: WindowRef, line: i32) -> i32 {
    plines::linetabsize_eol(w, line)
}

#[inline]
fn set_valid_virtcol(w: WindowRef, wcol: i32) {
    viewport::set_valid_virtcol(w, wcol);
}

#[inline]
fn win_sidescrolloff_value(w: WindowRef) -> i64 {
    // SAFETY: `WindowRef` carries a live `win_T` pointer.
    unsafe { self::retired::get_sidescrolloff_value(w.as_ptr()) }
}

#[inline]
fn has_folding(w: WindowRef, line: i32, first: Option<&mut i32>, last: Option<&mut i32>) -> bool {
    let first_ptr = first.map_or(ptr::null_mut(), |r| r);
    let last_ptr = last.map_or(ptr::null_mut(), |r| r);
    crate::fold::retired::entry_hasFolding(w.as_ptr(), line, first_ptr, last_ptr)
}

#[inline]
fn editor_state() -> i32 {
    crate::input::state::reovim_get_real_state()
}
#[inline]
fn selection_first_byte() -> u8 {
    reovim_base::option_values::SELECTION.first_byte()
}
const MAXCOL: i32 = 0x7fffffff;
pub(crate) fn field<T>(p: *const c_void, offset: usize) -> *mut T {
    p.cast::<u8>().wrapping_add(offset).cast_mut().cast()
}
pub(crate) unsafe fn load<T: Copy>(p: *const c_void, offset: usize) -> T {
    // SAFETY: Caller supplies a valid struct pointer and known aligned field byte offset.
    unsafe { ptr::read(field(p, offset)) }
}
#[inline]
pub(crate) fn win_read<T: Copy>(w: WindowRef, field: FieldOffset<WindowTag, T>) -> T {
    live_win(w).read(field)
}
#[inline]
pub(crate) fn win_write<T>(w: WindowRef, field: FieldOffset<WindowTag, T>, value: T) {
    live_win_mut(w).write(field, value);
}
#[inline]
pub(crate) fn win_flags_get(w: WindowRef) -> i32 {
    live_win(w).valid()
}
#[inline]
pub(crate) fn win_flags_or(w: WindowRef, mask: i32) {
    win_write(w, win::VALID, win_flags_get(w) | mask);
}
/// Everything that depends on how wide the cursor line's text displays ('linebreak',
/// 'showbreak', ...): the cursor's screen row/column and its virtual column.
pub(crate) const VALID_DISPLAY_COLUMNS: i32 = VALID_WROW | VALID_WCOL | VALID_VIRTCOL;

#[inline]
pub(crate) fn win_flags_and_not(w: WindowRef, mask: i32) {
    win_write(w, win::VALID, win_flags_get(w) & !mask);
}
#[inline]
pub(crate) fn win_redraw(w: WindowRef, level: i32) {
    // SAFETY: `WindowRef` carries a live `win_T` pointer; redraw upcall is live on editor thread.
    unsafe {
        crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(w.as_ptr(), level);
    }
}
#[inline]
pub(crate) fn cursor_pos(w: WindowRef) -> Position {
    live_win(w).read(win::CURSOR)
}
#[inline]
pub(crate) fn with_cursor_mut<R>(w: WindowRef, f: impl FnOnce(&mut Position) -> R) -> R {
    let mut live = live_win_mut(w);
    let mut pos = live.read(win::CURSOR);
    let out = f(&mut pos);
    live.write(win::CURSOR, pos);
    out
}
#[inline]
fn set_window_leftcol(w: WindowRef, leftcol: i32) {
    win_write(w, win::LEFTCOL, leftcol);
    win_flags_and_not(w, VALID_CURSOR_POSITION_MASK);
}
fn one_more(wcol: i32, flags: u32) -> bool {
    allow_past_eol(
        editor_state(),
        reovim_base::editor_globals::restart_edit(),
        reovim_base::editor_globals::visual_active() && selection_first_byte() != b'o',
        flags,
        wcol,
    )
}
fn coladvance2(
    w: WindowRef,
    pos: &mut Position,
    addspaces: bool,
    finetune: bool,
    wcol_arg: i32,
    context: &mut CharacterSizeContext,
) -> i32 {
    let mut wcol = wcol_arg;
    let mut col = 0i32;
    let mut head = 0;
    let more = one_more(wcol, win_ve_flags(w));
    let b = win_buffer(w);
    let mut idx = 0;
    let view_width = live_win(w).view_width();
    if wcol == MAXCOL {
        let linelen = buf_line_len(b, pos.line);
        idx = compute_eol_target_col(linelen, more);
        col = wcol;
        if (addspaces || finetune) && !reovim_base::editor_globals::visual_active() {
            win_write(
                w,
                win::CURSWANT,
                compute_eol_curswant(win_linetabsize(w, pos.line), more),
            );
        }
    } else {
        let width = view_width - viewport::col_off(w);
        let mut csize = 0;
        if finetune && win_read(w, win::WRAP) != 0 && view_width != 0 && wcol >= width && width > 0
        {
            csize = win_linetabsize_eol(w, pos.line);
            if csize > 0 {
                csize -= 1;
            }
            wcol = clamp_wrap_wcol(wcol, width, csize, editor_state() & MODE_INSERT != 0);
        }
        let virt = crate::input::state::reovim_virtual_active(w);
        let ve_outcome = with_line_walker(b, pos.line, |mut walker| {
            let typ = plines::init(context, w, pos.line, walker.as_mut_ptr());
            while col <= wcol && !walker.is_nul() {
                let size = walker.char_size(context, typ, col);
                csize = size.width;
                head = size.head;
                col += size.width;
                walker.advance();
            }
            idx = walker.offset() as i32;
            if col > wcol || (!virt && !more) {
                idx -= 1;
                csize -= head;
                col -= csize;
            }
            if virt && addspaces && wcol >= 0 && ((col != wcol && col != wcol + 1) || csize > 1) {
                plan_virtualedit_adjustment(walker.bytes_with_nul(), idx, col, wcol, csize)
            } else {
                VirtualEditOutcome::None
            }
        });
        match ve_outcome {
            VirtualEditOutcome::None => {}
            VirtualEditOutcome::Abort => return 0,
            VirtualEditOutcome::Replace {
                newline,
                insert_col,
                old_len,
                new_len,
                new_idx,
                new_col,
            } => {
                replace_curbuf_line(pos.line, newline);
                notify_inserted_bytes(pos.line, insert_col, old_len, new_len);
                idx = new_idx;
                col = new_col;
            }
        }
    }
    pos.col = idx.max(0);
    pos.extra = 0;
    if finetune {
        if wcol == MAXCOL {
            if !more {
                let (mut s, mut e) = (0, 0);
                plines::vcol(w, pos, Some(&mut s), None, Some(&mut e));
                pos.extra = e - s;
            }
        } else {
            pos.extra = compute_virtualedit_extra(wcol, col, view_width);
            col += wcol - col;
        }
    }
    mark_mb_adjustpos(b, pos);
    i32::from(wcol >= 0 && col >= wcol)
}
pub fn reovim_coladvance_force(wcol: i32) -> i32 {
    let mut context = crate::input::empty_character_size_context();
    let w = curwin();
    let rc = with_cursor_mut(w, |pos| {
        coladvance2(w, pos, true, false, wcol, &mut context)
    });
    if wcol == MAXCOL {
        win_flags_and_not(w, VALID_VIRTCOL);
    } else {
        set_valid_virtcol(w, wcol);
    }
    rc
}
pub fn reovim_coladvance(w: WindowRef, wcol: i32) -> i32 {
    let mut context = crate::input::empty_character_size_context();
    let virtual_active = crate::input::state::reovim_virtual_active(w);
    let (rc, pos_line, pos_col) = with_cursor_mut(w, |p| {
        let rc = coladvance2(w, p, false, virtual_active, wcol, &mut context);
        (rc, p.line, p.col)
    });
    if wcol == MAXCOL || rc == 0 {
        win_flags_and_not(w, VALID_VIRTCOL);
    } else if buf_line_byte_at(win_buffer(w), pos_line, pos_col) != Some(b'\t') {
        set_valid_virtcol(curwin(), wcol);
    }
    rc
}
pub(crate) fn get_cursor_rel_lnum(w: WindowRef, line: i32) -> i32 {
    let cur = cursor_pos(w).line;
    if line == cur || !crate::cursor::retired::any_fold(w) {
        return line - cur;
    }
    count_folded_lines(cur, line, |from| {
        let mut end = from;
        has_folding(w, from, None, Some(&mut end));
        end
    })
}
/// # Safety
/// `w` must be a valid live `win_T` pointer.
pub unsafe fn reovim_get_cursor_rel_lnum(w: *mut c_void, line: i32) -> i32 {
    get_cursor_rel_lnum(WindowRef::from_raw(w).expect("live window pointer"), line)
}
pub(crate) fn check_cursor_lnum(w: WindowRef) {
    let count = buf_line_count(win_buffer(w));
    with_cursor_mut(w, |p| {
        p.line = clamp_cursor_lnum(p.line, count, |eof| {
            let mut fold_first = p.line;
            has_folding(w, eof, Some(&mut fold_first), None).then_some(fold_first)
        });
    });
}
/// # Safety
/// `w` must be a valid live `win_T` pointer.
pub unsafe fn reovim_check_cursor_lnum(w: *mut c_void) {
    check_cursor_lnum(WindowRef::from_raw(w).expect("live window pointer"));
}
pub(crate) fn check_cursor_col(w: WindowRef) {
    let flags = win_ve_flags(w);
    let b = win_buffer(w);
    let allow_past_eol = one_more(0, flags) || crate::input::state::reovim_virtual_active(w);
    with_cursor_mut(w, |p| {
        let oldcol = p.col;
        let oldadd = p.col.wrapping_add(p.extra);
        let len = buf_line_len(b, p.line);
        let (clamped_col, needs_mb_adjust) = clamp_cursor_col_bounds(p.col, len, allow_past_eol);
        p.col = clamped_col;
        if needs_mb_adjust {
            mark_mb_adjustpos(b, p);
        }
        p.extra = clamp_cursor_coladd(oldcol, oldadd, p.col, p.extra, flags, len, || {
            let (mut s, mut e) = (0, 0);
            plines::vcol(w, p, Some(&mut s), None, Some(&mut e));
            e - s
        });
    });
}
/// # Safety
/// `w` must be a valid live `win_T` pointer.
pub unsafe fn reovim_check_cursor_col(w: *mut c_void) {
    check_cursor_col(WindowRef::from_raw(w).expect("live window pointer"));
}
pub fn reovim_check_visual_pos() {
    let cur = crate::value::window::host::curbuf_live().expect("live curbuf");
    let count = cur.line_count();
    let buf = cur.raw();
    reovim_base::editor_globals::VISUAL.update(|p| {
        clamp_visual_pos(p, count, |line| buf_line_len(buf, line));
    });
}
pub fn reovim_set_leftcol(left: i32) -> bool {
    let live = crate::value::window::host::curwin_live().expect("live curwin");
    if live.leftcol() == left {
        return false;
    }
    let w = live.raw();
    set_window_leftcol(w, left);
    let last = i64::from(left + live.view_width() - viewport::col_off(w) - 1);
    viewport::validate_vcol(w);
    let mut moved = false;
    let siso = win_sidescrolloff_value(w);
    let virtcol = win_read(w, win::VIRTUAL_COLUMN);
    let leftcol = live_win(w).leftcol();
    if let Some(target) = compute_leftcol_sidescroll_target(virtcol, leftcol, last, siso) {
        moved = true;
        reovim_coladvance(w, target);
    }
    let (mut start, mut end) = (0, 0);
    with_cursor_mut(w, |pos| {
        plines::vvcol(w, pos, Some(&mut start), None, Some(&mut end));
    });
    match plan_leftcol_snap(start, end, last, live_win(w).leftcol()) {
        LeftcolSnapOutcome::None => {}
        LeftcolSnapOutcome::Advance(target) => {
            moved = true;
            reovim_coladvance(w, target);
        }
        LeftcolSnapOutcome::AdvanceOrResetLeftcol {
            advance_to,
            fallback_leftcol,
        } => {
            moved = true;
            if reovim_coladvance(w, advance_to) == 0 {
                set_window_leftcol(w, fallback_leftcol);
            }
        }
    }
    if moved {
        win_write(w, win::SET_CURSWANT, 1);
    }
    crate::cursor::retired::redraw(w);
    moved
}
pub fn reovim_char_before_cursor() -> i32 {
    let pos = cursor_pos(curwin());
    if pos.col <= 0 {
        return -1;
    }
    with_buf_line_cstr(curbuf(), pos.line, |line_cstr| {
        char_before_col_in_cstr(line_cstr, pos.col)
    })
}
pub fn reovim_get_cursor_line_ptr() -> *mut u8 {
    let line = cursor_pos(curwin()).line;
    buf_line_ptr(curbuf(), line)
}
pub fn reovim_get_cursor_pos_ptr() -> *mut u8 {
    let pos = cursor_pos(curwin());
    let line = buf_line_ptr(curbuf(), pos.line);
    if line.is_null() {
        ptr::null_mut()
    } else {
        line.wrapping_add(pos.col.max(0) as usize)
    }
}
pub fn reovim_get_cursor_line_len() -> i32 {
    buf_line_len(curbuf(), cursor_pos(curwin()).line)
}
pub fn reovim_get_cursor_pos_len() -> i32 {
    let pos = cursor_pos(curwin());
    buf_line_len(curbuf(), pos.line) - pos.col
}
pub fn reovim_gchar_cursor() -> i32 {
    let pos = cursor_pos(curwin());
    with_buf_line(curbuf(), pos.line, |line| gchar_at_col(line, pos.col))
}
pub fn reovim_pchar_cursor(character: u8) {
    let pos = cursor_pos(curwin());
    let Ok(col) = usize::try_from(pos.col) else {
        return;
    };
    with_buf_line_cstr_mut(curbuf(), pos.line, |line_cstr| {
        if let Some(slot) = line_cstr.get_mut(col) {
            *slot = character;
        }
    });
}
pub fn reovim_inc_cursor() -> i32 {
    let w = curwin();
    let cur = crate::value::window::host::curbuf_live().expect("live curbuf");
    let line_count = cur.line_count();
    let b = cur.raw();
    let arabic = crate::value::mbyte::arabic_shaping();
    with_cursor_mut(w, |pos| {
        with_buf_line_cstr(b, pos.line, |line_cstr| {
            inc_pos_on_slice(pos, line_cstr, line_count, arabic)
        })
    })
}
pub fn reovim_dec_cursor() -> i32 {
    let w = curwin();
    let b = curbuf();
    with_cursor_mut(w, |pos| {
        let Some(step_result) = dec_pos_step(pos) else {
            return -1;
        };
        with_buf_line_cstr(b, pos.line, |line_cstr| {
            dec_pos_finish_on_slice(pos, line_cstr, step_result)
        })
    })
}
pub(crate) fn check_cursor(w: WindowRef) {
    check_cursor_lnum(w);
    check_cursor_col(w);
}
/// # Safety
/// `window` must be a valid live `win_T` pointer.
pub unsafe fn reovim_check_cursor(window: *mut c_void) {
    check_cursor(WindowRef::from_raw(window).expect("live window pointer"));
}
pub fn reovim_check_pos(buffer: BufferRef, position: &mut Position) {
    clamp_pos_to_buffer(position, buf_line_count(buffer), |line| {
        buf_line_len(buffer, line)
    });
}
pub fn reovim_adjust_cursor_col() {
    let w = curwin();
    let b = curbuf();
    with_cursor_mut(w, |pos| {
        if should_step_back_from_eol(
            pos.col,
            reovim_base::editor_globals::visual_active(),
            selection_first_byte(),
            || with_buf_line(b, pos.line, |line| gchar_at_col(line, pos.col)),
        ) {
            pos.col -= 1;
        }
    });
}
pub fn reovim_getviscol() -> i32 {
    let w = curwin();
    let mut column = 0;
    with_cursor_mut(w, |pos| {
        plines::vvcol(w, pos, Some(&mut column), None, None);
    });
    column
}
pub fn reovim_getviscol2(column: i32, extra: i32) -> i32 {
    let w = curwin();
    let mut position = Position {
        line: cursor_pos(w).line,
        col: column,
        extra,
    };
    let mut result = 0;
    plines::vvcol(w, &mut position, Some(&mut result), None, None);
    result
}
pub fn reovim_getvpos(window: WindowRef, position: &mut Position, column: i32) -> i32 {
    let mut context = crate::input::empty_character_size_context();
    let virtual_active = crate::input::state::reovim_virtual_active(window);
    coladvance2(
        window,
        position,
        false,
        virtual_active,
        column,
        &mut context,
    )
}

pub unsafe fn init_size(
    context: *mut c_void,
    window: *mut c_void,
    line: i32,
    text: *mut u8,
) -> bool {
    let win = WindowRef::from_raw(window).expect("live window pointer");
    // SAFETY: Caller supplies valid `CharacterSizeContext`, `win_T`, and optional `text` pointer.
    unsafe { plines::init(&mut *context.cast(), win, line, text) }
}
pub unsafe fn char_size(
    fast: bool,
    column: i32,
    text: *mut u8,
    character: i32,
    context: *mut c_void,
) -> CharSize {
    // SAFETY: Caller supplies valid `CharacterSizeContext` and NUL-terminated line pointers.
    unsafe { plines::size(&mut *context.cast(), fast, text, column, character) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn virtualedit_line_builders_pad_eol_and_expand_tabs() {
        let padded = build_virtualedit_eol_pad(b"hello", 5, 3);
        assert_eq!(padded.as_slice(), b"hello   ");

        let expanded = build_virtualedit_tab_expand(b"a\tbc", 1, 4);
        assert_eq!(expanded.as_slice(), b"a    bc");

        let expanded_end = build_virtualedit_tab_expand(b"a\t", 1, 3);
        assert_eq!(expanded_end.as_slice(), b"a   ");
    }

    #[test]
    fn virtualedit_adjustment_planner_handles_eol_tab_and_abort() {
        match plan_virtualedit_adjustment(b"hi\0", 2, 2, 5, 1) {
            VirtualEditOutcome::Replace {
                newline,
                insert_col,
                old_len,
                new_len,
                new_idx,
                new_col,
            } => {
                assert_eq!(newline.as_slice(), b"hi   ");
                assert_eq!(
                    (insert_col, old_len, new_len, new_idx, new_col),
                    (2, 0, 3, 5, 5)
                );
            }
            _ => panic!("expected EOL pad replacement"),
        }

        match plan_virtualedit_adjustment(b"a\tb\0", 1, 1, 3, 4) {
            VirtualEditOutcome::Replace {
                newline,
                insert_col,
                old_len,
                new_len,
                new_idx,
                new_col,
            } => {
                assert_eq!(newline.as_slice(), b"a    b");
                assert_eq!(
                    (insert_col, old_len, new_len, new_idx, new_col),
                    (1, 1, 4, 3, 0)
                );
            }
            _ => panic!("expected tab expansion replacement"),
        }

        assert!(matches!(
            plan_virtualedit_adjustment(b"a\tb\0", 1, 5, 0, 2),
            VirtualEditOutcome::Abort
        ));
    }

    #[test]
    fn cursor_bounds_wrap_and_visual_clamps_are_pure_safe_rust() {
        assert_eq!(clamp_wrap_wcol(25, 10, 14, false), 19);
        assert_eq!(clamp_wrap_wcol(15, 10, 14, true), 15);
        assert_eq!(clamp_wrap_wcol(25, 10, 14, true), 19);
        assert_eq!(clamp_wrap_wcol(8, 10, 14, false), 8);

        assert_eq!(compute_virtualedit_extra(15, 10, 80), 5);
        assert_eq!(compute_virtualedit_extra(10, 10, 80), 0);
        assert_eq!(compute_virtualedit_extra(MAXCOL, 0, 80), 0);

        assert_eq!(clamp_cursor_col_bounds(5, 0, false), (0, false));
        assert_eq!(clamp_cursor_col_bounds(5, 5, false), (4, true));
        assert_eq!(clamp_cursor_col_bounds(5, 5, true), (5, false));
        assert_eq!(clamp_cursor_col_bounds(-2, 5, false), (0, false));
        assert_eq!(clamp_cursor_col_bounds(2, 5, false), (2, false));

        assert_eq!(clamp_cursor_coladd(MAXCOL, 10, 4, 3, 4, 10, || 1), 0);
        assert_eq!(clamp_cursor_coladd(5, 8, 4, 0, 4, 10, || 2), 2);
        assert_eq!(clamp_cursor_coladd(5, 8, 7, 0, 4, 8, || 0), 1);
        assert_eq!(clamp_cursor_coladd(5, 3, 4, 0, 4, 10, || 1), 0);
        assert_eq!(clamp_cursor_coladd(5, 8, 4, 2, 0, 10, || 1), 2);

        let mut pos = Position {
            line: 10,
            col: 5,
            extra: 2,
        };
        clamp_visual_pos(&mut pos, 8, |_| 99);
        assert_eq!((pos.line, pos.col, pos.extra), (8, 0, 0));

        let mut pos2 = Position {
            line: 4,
            col: 12,
            extra: 3,
        };
        clamp_visual_pos(&mut pos2, 8, |_| 6);
        assert_eq!((pos2.line, pos2.col, pos2.extra), (4, 6, 0));
    }

    #[test]
    fn gchar_and_char_before_slice_helpers_decode_boundaries() {
        assert_eq!(gchar_at_col(b"a\xe2\x94\x80b", 0), i32::from(b'a'));
        assert_eq!(gchar_at_col(b"a\xe2\x94\x80b", 1), 0x2500);
        assert_eq!(gchar_at_col(b"a\xe2\x94\x80b", 5), 0);
        assert_eq!(gchar_at_col(b"a", -1), 0);

        assert_eq!(char_before_col_in_cstr(b"abc\0", 0), -1);
        assert_eq!(char_before_col_in_cstr(b"abc\0", 1), i32::from(b'a'));
        assert_eq!(char_before_col_in_cstr(b"abc\0", 3), i32::from(b'c'));
        assert_eq!(char_before_col_in_cstr(b"abc\0", 4), -1);
    }

    #[test]
    fn decode_cstr_char_info_matches_utf8_and_invalid_boundaries() {
        let ascii = decode_cstr_char_info(b"abc\0", ptr::null_mut());
        assert_eq!((ascii.chr.value, ascii.chr.len), (i32::from(b'a'), 1));

        let nul = decode_cstr_char_info(b"\0", ptr::null_mut());
        assert_eq!((nul.chr.value, nul.chr.len), (0, 1));

        let box_char = decode_cstr_char_info(b"\xe2\x94\x80x\0", ptr::null_mut());
        assert_eq!((box_char.chr.value, box_char.chr.len), (0x2500, 3));

        let invalid = decode_cstr_char_info(b"\x80\0", ptr::null_mut());
        assert_eq!((invalid.chr.value, invalid.chr.len), (-1, 1));
    }

    #[test]
    fn inc_and_dec_pos_helpers_walk_clusters_and_lines() {
        let mut pos = Position {
            line: 1,
            col: 0,
            extra: 2,
        };
        assert_eq!(inc_pos_on_slice(&mut pos, b"a\xe2\x94\x80\0", 2, false), 0);
        assert_eq!((pos.line, pos.col), (1, 1));

        assert_eq!(inc_pos_on_slice(&mut pos, b"a\xe2\x94\x80\0", 2, false), 2);
        assert_eq!((pos.line, pos.col), (1, 4));

        assert_eq!(inc_pos_on_slice(&mut pos, b"a\xe2\x94\x80\0", 2, false), 1);
        assert_eq!((pos.line, pos.col, pos.extra), (2, 0, 0));

        assert_eq!(inc_pos_on_slice(&mut pos, b"\0", 2, false), -1);

        let mut dec = Position {
            line: 2,
            col: 0,
            extra: 3,
        };
        let step = dec_pos_step(&mut dec).expect("prev line");
        assert_eq!(
            dec_pos_finish_on_slice(&mut dec, b"a\xe2\x94\x80\0", step),
            1
        );
        assert_eq!((dec.line, dec.col, dec.extra), (1, 4, 0));

        let step2 = dec_pos_step(&mut dec).expect("prev char");
        assert_eq!(
            dec_pos_finish_on_slice(&mut dec, b"a\xe2\x94\x80\0", step2),
            0
        );
        assert_eq!((dec.line, dec.col), (1, 1));

        let mut bof = Position {
            line: 1,
            col: 0,
            extra: 1,
        };
        assert_eq!(dec_pos_step(&mut bof), None);
        assert_eq!((bof.line, bof.col, bof.extra), (1, 0, 0));
    }

    #[test]
    fn cluster_len_in_cstr_measures_ascii_multibyte_and_boundaries() {
        assert_eq!(cluster_len_in_cstr(b"ab\0", 0, false), 1);
        assert_eq!(cluster_len_in_cstr(b"a\xe2\x94\x80b\0", 1, false), 3);
        // Combining acute accent after 'e' forms a single 3-byte grapheme cluster.
        assert_eq!(cluster_len_in_cstr(b"e\xcc\x81x\0", 0, false), 3);
        assert_eq!(cluster_len_in_cstr(b"ab\0", 2, false), 0);
        assert_eq!(cluster_len_in_cstr(b"ab\0", 5, false), 0);
    }

    #[test]
    fn cursor_helpers_cover_past_eol_eol_targets_folds_clamps_and_leftcol() {
        assert!(allow_past_eol(MODE_INSERT, 0, false, 0, 0));
        assert!(allow_past_eol(MODE_TERMINAL, 0, false, 0, 0));
        assert!(allow_past_eol(0, 1, false, 0, 0));
        assert!(allow_past_eol(0, 0, true, 0, 0));
        assert!(allow_past_eol(0, 0, false, VE_FLAG_ONEMORE, 5));
        assert!(!allow_past_eol(0, 0, false, VE_FLAG_ONEMORE, MAXCOL));
        assert!(!allow_past_eol(0, 0, false, 0, 5));

        assert_eq!(compute_eol_target_col(10, false), 9);
        assert_eq!(compute_eol_target_col(10, true), 10);
        assert_eq!(compute_eol_curswant(0, false), 0);
        assert_eq!(compute_eol_curswant(8, false), 7);
        assert_eq!(compute_eol_curswant(8, true), 8);

        assert_eq!(count_folded_lines(5, 10, |l| if l == 6 { 8 } else { l }), 3);
        assert_eq!(
            count_folded_lines(10, 5, |l| if l == 6 { 8 } else { l }),
            -3
        );
        assert_eq!(count_folded_lines(5, 7, |l| if l == 5 { 9 } else { l }), 0);

        assert_eq!(clamp_cursor_lnum(0, 10, |_| None), 1);
        assert_eq!(clamp_cursor_lnum(15, 10, |_| None), 10);
        assert_eq!(clamp_cursor_lnum(15, 10, |_| Some(7)), 7);
        assert_eq!(clamp_cursor_lnum(4, 10, |_| Some(7)), 4);

        let mut pos = Position {
            line: 20,
            col: 15,
            extra: 0,
        };
        clamp_pos_to_buffer(&mut pos, 8, |_| 6);
        assert_eq!((pos.line, pos.col), (8, 6));

        assert!(should_step_back_from_eol(3, false, 0, || 0));
        assert!(should_step_back_from_eol(3, true, b'o', || 0));
        assert!(!should_step_back_from_eol(3, true, b'i', || 0));
        assert!(!should_step_back_from_eol(0, false, 0, || 0));
        assert!(!should_step_back_from_eol(3, false, 0, || b'a'.into()));

        assert_eq!(compute_leftcol_sidescroll_target(20, 5, 22, 4), Some(18));
        assert_eq!(compute_leftcol_sidescroll_target(6, 5, 22, 4), Some(9));
        assert_eq!(compute_leftcol_sidescroll_target(12, 5, 22, 4), None);

        assert_eq!(
            plan_leftcol_snap(15, 25, 20, 5),
            LeftcolSnapOutcome::Advance(14)
        );
        assert_eq!(
            plan_leftcol_snap(3, 4, 20, 5),
            LeftcolSnapOutcome::AdvanceOrResetLeftcol {
                advance_to: 5,
                fallback_leftcol: 3,
            }
        );
        assert_eq!(plan_leftcol_snap(6, 10, 20, 5), LeftcolSnapOutcome::None);
    }
}
