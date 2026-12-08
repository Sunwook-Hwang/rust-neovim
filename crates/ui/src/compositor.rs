//! Layer composition borrows native grids and keeps their event order.
use crate::decoration::ApiString;
use crate::ui::RemoteUi;
use core::cell::{Cell, RefCell};
use core::ops::{Deref, DerefMut};
use core::ptr;
use reovim_state::typed_refs::{WindowRef, win as win_fields};
pub(crate) mod retired;
pub use crate::value::abi_types::ScreenGrid as Grid;

/// Safe Rust runtime state for UI compositor, replacing raw `SyncCell` globals
/// and the C `kvec_t(ScreenGrid *) layers` vector in `compositor/retired.rs`.
struct CompositorState {
    layers: Vec<*mut Grid>,
    composed_uis: i32,
    curgrid: *mut Grid,
    valid_screen: bool,
    msg_current_row: i32,
    msg_was_scrolled: bool,
    msg_sep_row: i32,
    msg_sep_char: u32,
    dbghl_normal: i32,
    dbghl_clear: i32,
    dbghl_composed: i32,
    dbghl_recompose: i32,
}

impl CompositorState {
    const fn new() -> Self {
        Self {
            layers: Vec::new(),
            composed_uis: 0,
            curgrid: ptr::null_mut(),
            valid_screen: true,
            msg_current_row: i32::MAX,
            msg_was_scrolled: false,
            msg_sep_row: -1,
            msg_sep_char: retired::SPACE,
            dbghl_normal: 0,
            dbghl_clear: 0,
            dbghl_composed: 0,
            dbghl_recompose: 0,
        }
    }

    fn should_draw(&self) -> bool {
        self.composed_uis != 0 && self.valid_screen
    }

    fn attach(&mut self) {
        self.composed_uis += 1;
    }

    /// Decrements attached UI count; returns `true` when the last composed UI detaches.
    fn detach(&mut self) -> bool {
        self.composed_uis -= 1;
        self.composed_uis == 0
    }

    fn set_screen_valid(&mut self, valid: bool) -> bool {
        let previous = self.valid_screen;
        self.valid_screen = valid;
        if !valid {
            self.msg_sep_row = -1;
        }
        previous
    }

    fn update_msg_separator(&mut self, row: i64, scrolled: bool, sep_schar: Option<u32>) {
        if scrolled && row > 0 {
            self.msg_sep_row = row as i32 - 1;
            if let Some(sc) = sep_schar {
                self.msg_sep_char = sc;
            }
        } else {
            self.msg_sep_row = -1;
        }
    }
}

/// Pure Safe Rust action plan for `reovim_ui_comp_msg_set_pos`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MsgPosAction {
    None,
    ComposeArea {
        start_row: i64,
        end_row: i64,
        end_col: i64,
    },
    ScrollThenOptionalSep {
        first_row: i64,
        total_rows: i64,
        columns: i64,
        delta: i64,
        sep_row: Option<i64>,
    },
}

#[allow(clippy::too_many_arguments)]
fn plan_msg_set_pos(
    row: i64,
    scrolled: bool,
    prev_row: i32,
    prev_scrolled: bool,
    should_draw: bool,
    msg_blending: bool,
    default_cols: i32,
    total_rows: i32,
    columns: i32,
) -> MsgPosAction {
    if !should_draw {
        return MsgPosAction::None;
    }
    if row > prev_row as i64 {
        MsgPosAction::ComposeArea {
            start_row: (prev_row - 1).max(0) as i64,
            end_row: row,
            end_col: default_cols as i64,
        }
    } else if row < prev_row as i64 && (prev_row < total_rows || (scrolled && !prev_scrolled)) {
        let delta = prev_row - row as i32;
        if msg_blending {
            MsgPosAction::ComposeArea {
                start_row: (row as i32 - i32::from(scrolled)).max(0) as i64,
                end_row: (total_rows - delta) as i64,
                end_col: columns as i64,
            }
        } else {
            let first_row = (row as i32 - i32::from(prev_scrolled)).max(0) as i64;
            let sep_row = (scrolled && !prev_scrolled && row > 0).then_some(row - 1);
            MsgPosAction::ScrollThenOptionalSep {
                first_row,
                total_rows: total_rows as i64,
                columns: columns as i64,
                delta: delta as i64,
                sep_row,
            }
        }
    } else {
        MsgPosAction::None
    }
}

std::thread_local! {
    static COMP_STATE: RefCell<CompositorState> = const { RefCell::new(CompositorState::new()) };
}

#[inline]
fn with_comp_state<R>(f: impl FnOnce(&mut CompositorState) -> R) -> R {
    COMP_STATE.with(|s| f(&mut s.borrow_mut()))
}

pub struct Compositor;

impl Compositor {
    #[inline(always)]
    pub(crate) fn default_grid(&self) -> *mut Grid {
        crate::startup::globals_retired::default_grid.get().cast()
    }
    #[inline(always)]
    pub(crate) fn message_grid(&self) -> *mut Grid {
        crate::startup::globals_retired::msg_grid.get().cast()
    }
    #[inline(always)]
    pub(crate) fn rows(&self) -> *const i32 {
        crate::startup::globals_retired::Rows
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn columns(&self) -> *const i32 {
        crate::startup::globals_retired::Columns
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn debug_flags(&self) -> *const u32 {
        crate::startup::globals_retired::rdb_flags
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn write_delay(&self) -> *const i64 {
        crate::startup::globals_retired::p_wd
            .get()
            .cast_const()
            .cast()
    }
}
/// Owned scratch line buffers for UI layer composition, replacing the raw
/// `xmalloc`/`xfree` `linebuf`/`attrbuf`/`bufsize` globals.
struct ComposeLineBuffer {
    chars: Vec<u32>,
    attrs: Vec<i32>,
}

impl ComposeLineBuffer {
    const fn new() -> Self {
        Self {
            chars: Vec::new(),
            attrs: Vec::new(),
        }
    }

    fn resize(&mut self, len: usize) {
        self.chars.resize(len, 0);
        self.attrs.resize(len, 0);
    }

    fn ensure_len(&mut self, min_len: usize) {
        if self.chars.len() < min_len {
            self.resize(min_len);
        }
    }

    fn fill_separator(&mut self, output: usize, count: usize, sep_char: u32, attr: i32) {
        self.chars[output..output + count].fill(sep_char);
        self.attrs[output..output + count].fill(attr);
    }

    fn copy_span(
        &mut self,
        output: usize,
        src_chars: &[u32],
        src_attrs: &[i32],
        split_wide_at_end: bool,
        is_start_single: bool,
        skip_start: &mut i64,
    ) {
        let n = src_chars.len();
        self.chars[output..output + n].copy_from_slice(src_chars);
        self.attrs[output..output + n].copy_from_slice(src_attrs);
        if split_wide_at_end && n > 0 {
            self.chars[output + n - 1] = retired::SPACE;
            if is_start_single {
                *skip_start = 0;
            }
        }
    }

    fn blend_span(
        &mut self,
        output: usize,
        span_end: usize,
        line_len: usize,
        bg_chars: &[u32],
        bg_attrs: &[i32],
        mut blend_attr: impl FnMut(i32, i32, &mut bool) -> i32,
    ) {
        let mut i = output;
        while i < span_end {
            let mut width = 1;
            let cell = self.chars[i];
            let mut thru =
                (cell == retired::SPACE || cell == retired::BRAILLE_SPACE) && bg_chars[i] != 0;
            if i + 1 < line_len && bg_chars[i + 1] == 0 {
                width = 2;
                let next = self.chars[i + 1];
                thru &= next == retired::SPACE || next == retired::BRAILLE_SPACE;
            }
            self.attrs[i] = blend_attr(bg_attrs[i], self.attrs[i], &mut thru);
            if width == 2 {
                self.attrs[i + 1] = blend_attr(bg_attrs[i + 1], self.attrs[i + 1], &mut thru);
            }
            if thru {
                self.chars[i..i + width].copy_from_slice(&bg_chars[i..i + width]);
            }
            i += width;
        }
    }

    fn fixup_span_wide_char(
        &mut self,
        output: usize,
        count: usize,
        col: i64,
        range: &mut LineComposeRange,
    ) {
        if self.chars[output] == 0 {
            self.chars[output] = retired::SPACE;
            if col == range.end - 1 {
                range.skip_end = 0;
            }
        } else if col == range.start && count > 1 && self.chars[1] == 0 {
            range.skip_start = 0;
        }
    }

    fn finalize_end_wide_char(&self, line_len: usize, skip_end: &mut i64) {
        if line_len > 0 && self.chars[line_len - 1] == 0 {
            *skip_end = 0;
        }
    }
}

std::thread_local! {
    static COMPOSE_LINE_BUF: RefCell<Option<ComposeLineBuffer>> = const { RefCell::new(None) };
    static COMPOSE_LINE_TARGET_LEN: Cell<usize> = const { Cell::new(0) };
}

/// Re-entrancy-safe RAII guard over the thread-local `ComposeLineBuffer`.
struct ComposeLineGuard(Option<ComposeLineBuffer>);

impl ComposeLineGuard {
    fn acquire(min_len: usize) -> Self {
        let target = COMPOSE_LINE_TARGET_LEN.with(Cell::get).max(min_len);
        let mut buf = COMPOSE_LINE_BUF
            .with(|slot| slot.borrow_mut().take())
            .unwrap_or_else(ComposeLineBuffer::new);
        buf.ensure_len(target);
        Self(Some(buf))
    }
}

impl Deref for ComposeLineGuard {
    type Target = ComposeLineBuffer;

    fn deref(&self) -> &Self::Target {
        self.0.as_ref().expect("active compose line buffer")
    }
}

impl DerefMut for ComposeLineGuard {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.0.as_mut().expect("active compose line buffer")
    }
}

impl Drop for ComposeLineGuard {
    fn drop(&mut self) {
        let Some(buf) = self.0.take() else {
            return;
        };
        let _ = COMPOSE_LINE_BUF.try_with(|slot| {
            let mut guard = slot.borrow_mut();
            if guard.is_none() {
                *guard = Some(buf);
            }
        });
    }
}

fn compose_line_buf_resize(width: usize) {
    COMPOSE_LINE_TARGET_LEN.with(|len| len.set(width));
    COMPOSE_LINE_BUF.with(|slot| {
        if let Some(buf) = slot.borrow_mut().as_mut() {
            buf.resize(width);
        }
    });
}

fn compose_line_buf_release() {
    COMPOSE_LINE_TARGET_LEN.with(|len| len.set(0));
    COMPOSE_LINE_BUF.with(|slot| {
        *slot.borrow_mut() = None;
    });
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct GridRect {
    row: i32,
    col: i32,
    rows: i32,
    cols: i32,
}

impl GridRect {
    #[inline]
    const fn new(row: i32, col: i32, rows: i32, cols: i32) -> Self {
        Self {
            row,
            col,
            rows,
            cols,
        }
    }

    #[inline]
    fn contains(self, row: i32, col: i32) -> bool {
        row >= self.row
            && row < self.row + self.rows
            && col >= self.col
            && col < self.col + self.cols
    }

    #[inline]
    fn intersect(self, other: Self) -> (i64, i64, i64, i64) {
        (
            self.row.max(other.row) as i64,
            (self.row + self.rows).min(other.row + other.rows) as i64,
            self.col.max(other.col) as i64,
            (self.col + self.cols).min(other.col + other.cols) as i64,
        )
    }

    /// Returns up to 4 exposed strips when a grid moves from `old` to `new`:
    /// `[top, left_if_shifted_right, right_if_shifted_left, bottom]`.
    fn exposed_strips_on_move(old: Self, new: Self) -> [Option<(i64, i64, i64, i64)>; 4] {
        let overlap_top = new.row.max(old.row) as i64;
        let overlap_bot = (new.row + new.rows).min(old.row + old.rows) as i64;
        let top = Some((
            old.row as i64,
            new.row as i64,
            old.col as i64,
            (old.col + old.cols) as i64,
        ));
        let left = (old.col < new.col).then_some((
            overlap_top,
            overlap_bot,
            old.col as i64,
            new.col as i64,
        ));
        let right = (new.col + new.cols < old.col + old.cols).then_some((
            overlap_top,
            overlap_bot,
            (new.col + new.cols) as i64,
            (old.col + old.cols) as i64,
        ));
        let bottom = Some((
            (new.row + new.rows) as i64,
            (old.row + old.rows) as i64,
            old.col as i64,
            (old.col + old.cols) as i64,
        ));
        [top, left, right, bottom]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct LineComposeRange {
    start: i64,
    end: i64,
    skip_start: i64,
    skip_end: i64,
}

fn compute_line_compose_range(
    start: i64,
    end: i64,
    default_cols: i64,
    flags: i32,
) -> LineComposeRange {
    let mut start = start.max(0);
    let mut end = end;
    let mut skip_start = 0;
    let mut skip_end = 0;
    if start > 0 && (flags & 2) != 0 {
        start -= 1;
        skip_start = 1;
    }
    if end < default_cols && (flags & 2) != 0 {
        end += 1;
        skip_end = 1;
    }
    LineComposeRange {
        start,
        end,
        skip_start,
        skip_end,
    }
}

fn layer_covers_row(
    comp_row: i32,
    rows: i32,
    comp_height: i32,
    comp_disabled: bool,
    row: i64,
) -> bool {
    let height = rows.min(comp_height);
    !comp_disabled && comp_row as i64 <= row && row < (comp_row + height) as i64
}

fn sanitize_line_attrs(attrs: &mut [i32], fail_on_invalid: bool) -> bool {
    for attr in attrs.iter_mut() {
        if *attr < 0 {
            if fail_on_invalid {
                return true;
            }
            *attr = 0;
        }
    }
    false
}

fn clear_wrap_flag(
    flags: i32,
    is_default_grid: bool,
    comp_col: i32,
    grid_cols: i32,
    screen_cols: i32,
) -> i32 {
    if is_default_grid || (comp_col == 0 && grid_cols == screen_cols) {
        flags
    } else {
        flags & !1
    }
}

fn is_covered_above(
    layer_count: usize,
    cur_comp_index: usize,
    top_is_msg: bool,
    row: i32,
    msg_row: i32,
    msg_scrolled: bool,
) -> bool {
    let above_message = top_is_msg && row < msg_row - i32::from(msg_scrolled);
    layer_count - usize::from(above_message) > cur_comp_index + 1
}

fn debug_delay_ms(lines: i64, write_delay: i64) -> u64 {
    (lines.clamp(1, 5) as u64).wrapping_mul(write_delay.unsigned_abs())
}

fn clamp_raw_line_cols(start: i64, end: i64, max_cols: i64) -> Option<(i64, i64)> {
    if start >= max_cols {
        return None;
    }
    Some((end.min(max_cols), max_cols))
}

fn scroll_recompose_rows(top: i64, bottom: i64, rows: i64) -> core::ops::Range<i32> {
    let start = (top + (-rows).max(0)) as i32;
    let end = (bottom - rows.max(0)) as i32;
    start..end
}

#[inline]
fn layer_count() -> usize {
    with_comp_state(|s| s.layers.len())
}
#[inline]
fn layer_at(i: usize) -> *mut Grid {
    with_comp_state(|s| s.layers[i])
}
fn should_draw() -> bool {
    with_comp_state(|s| s.should_draw())
}
fn set_grid(handle: i32) -> bool {
    // SAFETY: Main-thread `curgrid` and `layers` contain live `Grid` pointers.
    unsafe {
        let cur = with_comp_state(|s| s.curgrid);
        if (*cur).handle == handle {
            return true;
        }
        for i in 0..layer_count() {
            let grid = layer_at(i);
            if (*grid).handle == handle {
                with_comp_state(|s| s.curgrid = grid);
                return true;
            }
        }
        false
    }
}
fn debug_delay(h: &Compositor, lines: i64) {
    retired::ui_call_flush();
    // SAFETY: Main-thread write-delay global is initialized.
    let delay_ms = unsafe { debug_delay_ms(lines, *h.write_delay()) };
    // SAFETY: Main-thread OS sleep accepts any non-negative millisecond duration.
    unsafe {
        crate::os_time::entry_os_sleep(delay_ms);
    }
}
fn compose_debug(
    h: &Compositor,
    start_row: i64,
    end_row: i64,
    start: i64,
    end: i64,
    syntax: i32,
    delay: bool,
) {
    // SAFETY: Main-thread compositor debug flags, default grid, and highlight storage are live.
    unsafe {
        if (*h.debug_flags() & retired::RDB_COMPOSITOR) == 0 || start >= end {
            return;
        }
        let end_row = end_row.min((*h.default_grid()).rows as i64);
        let end = end.min((*h.default_grid()).cols as i64);
        let attr = crate::highlight_group::boundary::reovim_group_syn_id2attr(syntax);
        if delay {
            debug_delay(h, end_row - start_row);
        }
        let buf = ComposeLineGuard::acquire(0);
        let mut row = start_row as i32;
        while (row as i64) < end_row {
            retired::ui_composed_call_raw_line(
                1,
                row as i64,
                start,
                start,
                end,
                attr as i64,
                0,
                buf.chars.as_ptr(),
                buf.attrs.as_ptr(),
            );
            row += 1;
        }
        if delay {
            debug_delay(h, end_row - start_row);
        }
    }
}
fn compose_line(h: &Compositor, row: i64, start: i64, end: i64, mut flags: i32) {
    // SAFETY: Compositor grids, layers, and line/attr scratch buffers are live and sized for `default_grid`.
    unsafe {
        let mut range =
            compute_line_compose_range(start, end, (*h.default_grid()).cols as i64, flags);
        let start = range.start;
        let end = range.end;
        let line_len = (end - start).max(0) as usize;
        let mut buf = ComposeLineGuard::acquire(line_len);
        let mut col = start as i32;
        let mut grid: *mut Grid = ptr::null_mut();
        let off = (*(*h.default_grid()).line_offset.add(row as usize)).wrapping_add(start as usize);
        let (bg_chars, bg_attrs) = if line_len == 0 {
            (&[][..], &[][..])
        } else {
            (
                core::slice::from_raw_parts((*h.default_grid()).chars.add(off), line_len),
                core::slice::from_raw_parts((*h.default_grid()).attrs.add(off), line_len),
            )
        };
        while (col as i64) < end {
            let mut until = 0;
            for i in 0..layer_count() {
                let g = layer_at(i);
                let width = (*g).cols.min((*g).comp_width);
                if !layer_covers_row(
                    (*g).comp_row,
                    (*g).rows,
                    (*g).comp_height,
                    (*g).comp_disabled,
                    row,
                ) {
                    continue;
                }
                if (*g).comp_col <= col && col < (*g).comp_col + width {
                    grid = g;
                    until = (*g).comp_col + width;
                } else if (*g).comp_col > col {
                    until = until.min((*g).comp_col);
                }
            }
            until = until.min(end as i32);
            debug_assert!(!grid.is_null() && until > col && until <= (*h.default_grid()).cols);
            let n = (until - col) as usize;
            let output = (col as i64 - start) as usize;
            let (sep_row, sep_char) = with_comp_state(|s| (s.msg_sep_row, s.msg_sep_char));
            if row == sep_row as i64 && (*grid).comp_index <= (*h.message_grid()).comp_index {
                grid = h.message_grid();
                let attr = retired::reovim_compositor_separator_highlight();
                buf.fill_separator(output, n, sep_char, attr);
            } else {
                let offset = (*(*grid)
                    .line_offset
                    .add((row - (*grid).comp_row as i64) as usize))
                .wrapping_add((col - (*grid).comp_col) as usize);
                let src_chars = core::slice::from_raw_parts((*grid).chars.add(offset), n);
                let src_attrs = core::slice::from_raw_parts((*grid).attrs.add(offset), n);
                let split_wide_at_end =
                    (*grid).comp_col + (*grid).cols > until && *(*grid).chars.add(offset + n) == 0;
                buf.copy_span(
                    output,
                    src_chars,
                    src_attrs,
                    split_wide_at_end,
                    col as i64 == start && n == 1,
                    &mut range.skip_start,
                );
            }
            if (*grid).blending {
                buf.blend_span(
                    output,
                    (until as i64 - start) as usize,
                    line_len,
                    bg_chars,
                    bg_attrs,
                    |bg, fg, thru| crate::highlight::core::hl_blend_attrs(bg, fg, thru),
                );
            }
            buf.fixup_span_wide_char(output, n, col as i64, &mut range);
            col = until;
        }
        buf.finalize_end_wide_char(line_len, &mut range.skip_end);
        let skip_start = range.skip_start;
        let skip_end = range.skip_end;
        retired::reovim_compositor_check_size(row, end);
        flags = if grid.is_null() {
            flags & !1
        } else {
            clear_wrap_flag(
                flags,
                grid == h.default_grid(),
                (*grid).comp_col,
                (*grid).cols,
                *h.columns(),
            )
        };
        let attr_start = skip_start as usize;
        let attr_len = (end - skip_end - start - skip_start).max(0) as usize;
        if sanitize_line_attrs(
            &mut buf.attrs[attr_start..attr_start + attr_len],
            (*h.debug_flags() & retired::RDB_INVALID) != 0,
        ) {
            std::process::abort();
        }
        retired::ui_composed_call_raw_line(
            1,
            row,
            start + skip_start,
            end - skip_end,
            end - skip_end,
            0,
            flags,
            buf.chars[attr_start..].as_ptr(),
            buf.attrs[attr_start..].as_ptr(),
        );
    }
}
fn compose_area(h: &Compositor, start_row: i64, end_row: i64, start: i64, end: i64) {
    let dbghl_recompose = with_comp_state(|s| s.dbghl_recompose);
    compose_debug(h, start_row, end_row, start, end, dbghl_recompose, true);
    // SAFETY: Main-thread `default_grid` is live.
    let (end_row, end) = unsafe {
        (
            end_row.min((*h.default_grid()).rows as i64),
            end.min((*h.default_grid()).cols as i64),
        )
    };
    if end <= start {
        return;
    }
    let mut row = start_row as i32;
    while (row as i64) < end_row {
        compose_line(h, row as i64, start, end, 2);
        row += 1;
    }
}
unsafe fn compose_grid(h: &Compositor, grid: *mut Grid) {
    if should_draw() {
        // SAFETY: Caller guarantees `grid` is live.
        let (sr, er, sc, ec) = unsafe {
            (
                (*grid).comp_row as i64,
                ((*grid).comp_row + (*grid).rows) as i64,
                (*grid).comp_col as i64,
                ((*grid).comp_col + (*grid).cols) as i64,
            )
        };
        compose_area(h, sr, er, sc, ec);
    }
}
fn covered_above(h: &Compositor, row: i32) -> bool {
    // SAFETY: Compositor layers, current grid, and message grid state are initialized.
    unsafe {
        let (count, top_grid, cur, msg_row, msg_scrolled) = with_comp_state(|s| {
            (
                s.layers.len(),
                s.layers[s.layers.len() - 1],
                s.curgrid,
                s.msg_current_row,
                s.msg_was_scrolled,
            )
        });
        is_covered_above(
            count,
            (*cur).comp_index,
            top_grid == h.message_grid(),
            row,
            msg_row,
            msg_scrolled,
        )
    }
}
unsafe fn raise_grid(h: &Compositor, grid: *mut Grid, index: usize) {
    // SAFETY: `grid` is in `layers` at `old <= index < layers.len()`.
    unsafe {
        let old = (*grid).comp_index;
        with_comp_state(|s| s.layers[old..=index].rotate_left(1));
        for i in old..=index {
            let moved = layer_at(i);
            (*moved).comp_index = i;
            (*moved).pending_comp_index_update = true;
        }
        let grid_rect = GridRect::new(
            (*grid).comp_row,
            (*grid).comp_col,
            (*grid).rows,
            (*grid).cols,
        );
        for i in old..index {
            let other = layer_at(i);
            let other_rect = GridRect::new(
                (*other).comp_row,
                (*other).comp_col,
                (*other).rows,
                (*other).cols,
            );
            let (sr, er, sc, ec) = grid_rect.intersect(other_rect);
            compose_area(h, sr, er, sc, ec);
        }
    }
}
macro_rules! export {
    (safe $name:ident, ($($arg:ident : $ty:ty),*) -> $ret:ty, $h:ident, $body:block) => {
        #[allow(clippy::too_many_arguments)]
        pub fn $name($($arg: $ty),*) -> $ret {
            let $h = &Compositor;
            $body
        }
    };
    ($name:ident, ($($arg:ident : $ty:ty),*) -> $ret:ty, $h:ident, $body:block) => {
        /// # Safety
        /// Native compositor state is live; arguments obey the native UI contract.
        #[allow(clippy::too_many_arguments)]
        pub unsafe fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: Caller guarantees native compositor state and pointer arguments are live.
            unsafe { let $h = &Compositor; $body }
        }
    };
}
macro_rules! internal {
    (safe $name:ident, ($($arg:ident : $ty:ty),*) -> $ret:ty, $h:ident, $body:block) => {
        #[allow(clippy::too_many_arguments)]
        pub fn $name($($arg: $ty),*) -> $ret {
            let $h = &Compositor;
            $body
        }
    };
    (safe_unsafe $name:ident, ($($arg:ident : $ty:ty),*) -> $ret:ty, $h:ident, $body:block) => {
        #[allow(clippy::too_many_arguments)]
        pub fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: Main-thread compositor layers, grids, and window list are live.
            unsafe { let $h = &Compositor; $body }
        }
    };
    ($name:ident, ($($arg:ident : $ty:ty),*) -> $ret:ty, $h:ident, $body:block) => {
        /// # Safety
        /// Native compositor state is live; arguments obey the native UI contract.
        #[allow(clippy::too_many_arguments)]
        pub unsafe fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: Caller guarantees native compositor state and pointer arguments are live.
            unsafe { let $h = &Compositor; $body }
        }
    };
}
internal!(reovim_ui_comp_detach, (ui: *mut RemoteUi) -> (), _h, {
    if with_comp_state(CompositorState::detach) {
        compose_line_buf_release();
    }
    (*ui).composed = false;
});
internal!(safe_unsafe reovim_ui_comp_layers_adjust, (index: usize, raise: bool) -> (), _h, {
    let size = layer_count();
    let grid = layer_at(index);
    let mut target = index;
    if raise {
        while target < size - 1 && (*grid).zindex > (*layer_at(target + 1)).zindex {
            target += 1;
        }
        with_comp_state(|s| s.layers[index..=target].rotate_left(1));
        for i in index..=target {
            let moved = layer_at(i);
            (*moved).comp_index = i;
            (*moved).pending_comp_index_update = true;
        }
    } else {
        while target > 0 && (*grid).zindex < (*layer_at(target - 1)).zindex {
            target -= 1;
        }
        with_comp_state(|s| s.layers[target..=index].rotate_right(1));
        for i in target..=index {
            let moved = layer_at(i);
            (*moved).comp_index = i;
            (*moved).pending_comp_index_update = true;
        }
    }
});
internal!(reovim_ui_comp_put_grid, (grid: *mut Grid, row: i32, col: i32, height: i32, width: i32, valid: bool, on_top: bool) -> bool, h, {
    (*grid).pending_comp_index_update = true;
    let moved;
    if (*grid).comp_index != 0 {
        moved = row != (*grid).comp_row || col != (*grid).comp_col;
        if should_draw() {
            (*grid).comp_disabled = true;
            let old = GridRect::new((*grid).comp_row, (*grid).comp_col, (*grid).comp_height, (*grid).comp_width);
            let new = GridRect::new(row, col, height, width);
            for strip in GridRect::exposed_strips_on_move(old, new).into_iter().flatten() {
                compose_area(h, strip.0, strip.1, strip.2, strip.3);
            }
            (*grid).comp_disabled = false;
        }
        (*grid).comp_row = row; (*grid).comp_col = col;
    } else {
        moved = true;
        debug_assert!(with_comp_state(|s| !s.layers.contains(&grid)));
        let mut index = layer_count();
        while index > 0 && (*layer_at(index - 1)).zindex > (*grid).zindex { index -= 1; }
        let win = *crate::value::window::host::current_win();
        if !win.is_null() && layer_at(index - 1) == win.cast::<u8>().add(crate::value::window::WIN_GRID).cast::<Grid>() && (*layer_at(index - 1)).zindex == (*grid).zindex && !on_top { index -= 1; }
        with_comp_state(|s| s.layers.insert(index, grid));
        for i in index + 1..layer_count() {
            let moved = layer_at(i);
            (*moved).comp_index = i; (*moved).pending_comp_index_update = true;
        }
        (*grid).comp_row = row; (*grid).comp_col = col; (*grid).comp_index = index; (*grid).pending_comp_index_update = true;
    }
    (*grid).comp_height = height; (*grid).comp_width = width;
    if moved && valid && should_draw() { compose_area(h, (*grid).comp_row as i64, ((*grid).comp_row + (*grid).rows) as i64, (*grid).comp_col as i64, ((*grid).comp_col + (*grid).cols) as i64); }
    moved
});
internal!(reovim_ui_comp_remove_grid, (grid: *mut Grid) -> (), h, {
    debug_assert!(grid != h.default_grid());
    let removed_idx = (*grid).comp_index;
    if removed_idx == 0 { return; }
    let default_grid = h.default_grid();
    with_comp_state(|s| {
        if s.curgrid == grid {
            s.curgrid = default_grid;
        }
        s.layers.remove(removed_idx);
    });
    for i in removed_idx..layer_count() {
        let moved = layer_at(i);
        (*moved).comp_index = i; (*moved).pending_comp_index_update = true;
    }
    (*grid).comp_index = 0; (*grid).pending_comp_index_update = true;
    compose_grid(h, grid);
});
internal!(safe reovim_ui_comp_set_grid, (handle: i32) -> bool, _h, { set_grid(handle) });
internal!(reovim_ui_comp_raise_grid, (grid: *mut Grid, index: usize) -> (), h, { raise_grid(h, grid, index); });
internal!(safe_unsafe reovim_ui_comp_grid_cursor_goto, (handle: i64, row: i64, col: i64) -> (), h, {
    if !set_grid(handle as i32) { return; }
    let grid = with_comp_state(|s| s.curgrid);
    let row = (*grid).comp_row + row as i32;
    let col = (*grid).comp_col + col as i32;
    if grid != h.default_grid() {
        let mut index = layer_count() - 1;
        while index > 1 && (*layer_at(index)).zindex > (*grid).zindex { index -= 1; }
        if (*grid).comp_index < index { raise_grid(h, grid, index); }
    }
    if col >= (*h.default_grid()).cols || row >= (*h.default_grid()).rows { return; }
    retired::ui_composed_call_grid_cursor_goto(1, row as i64, col as i64);
});
internal!(safe_unsafe reovim_ui_comp_mouse_focus, (row: i32, col: i32) -> *mut Grid, _h, {
    for i in (1..layer_count()).rev() {
        let grid = layer_at(i);
        let rect = GridRect::new((*grid).comp_row, (*grid).comp_col, (*grid).rows, (*grid).cols);
        if (*grid).mouse_enabled && rect.contains(row, col) { return grid; }
    }
    if crate::ui::reovim_ui_has(6) {
        let mut win = *crate::value::window::host::first_win();
        while !win.is_null() {
            let win_ref = WindowRef::from_raw_unchecked(win);
            let grid = win.cast::<u8>().add(crate::value::window::WIN_GRID).cast::<Grid>();
            let rect = GridRect::new(win_ref.read(win_fields::ROW), win_ref.read(win_fields::COL), (*grid).rows, (*grid).cols);
            if (*grid).mouse_enabled && rect.contains(row, col) { return grid; }
            win = win_ref.read(win_fields::NEXT).cast();
        }
    }
    ptr::null_mut()
});
internal!(safe_unsafe reovim_ui_comp_get_grid_at_coord, (row: i32, col: i32) -> *mut Grid, h, {
    for i in (1..layer_count()).rev() {
        let grid = layer_at(i);
        let rect = GridRect::new((*grid).comp_row, (*grid).comp_col, (*grid).rows, (*grid).cols);
        if rect.contains(row, col) { return grid; }
    }
    let mut win = *crate::value::window::host::first_win();
    while !win.is_null() {
        let win_ref = WindowRef::from_raw_unchecked(win);
        let grid = win.cast::<u8>().add(crate::value::window::WIN_GRID).cast::<Grid>();
        let rect = GridRect::new((*grid).comp_row, (*grid).comp_col, (*grid).rows, (*grid).cols);
        if rect.contains(row, col) && !win_ref.read(win_fields::HIDE) { return grid; }
        win = win_ref.read(win_fields::NEXT).cast();
    }
    h.default_grid()
});
export!(safe reovim_compose_line, (row: i64, start: i64, end: i64, flags: i32) -> (), h, { compose_line(h, row, start, end, flags); });
export!(safe reovim_compose_debug, (start_row: i64, end_row: i64, start: i64, end: i64, syntax: i32, delay: bool) -> (), h, { compose_debug(h, start_row, end_row, start, end, syntax, delay); });
internal!(safe reovim_compose_area, (start_row: i64, end_row: i64, start: i64, end: i64) -> (), h, { compose_area(h, start_row, end_row, start, end); });
internal!(reovim_ui_comp_raw_line, (handle: i64, row: i64, start: i64, end: i64, clear: i64, attr: i64, flags: i32, chars: *const u32, attrs: *const i32) -> (), h, {
    if !should_draw() || !set_grid(handle as i32) { return; }
    let cur = with_comp_state(|s| s.curgrid);
    let (mut row, mut start, mut end, mut clear, mut flags) = (row, start, end, clear, flags);
    row += (*cur).comp_row as i64; start += (*cur).comp_col as i64;
    end += (*cur).comp_col as i64; clear += (*cur).comp_col as i64;
    if cur != h.default_grid() { flags &= !1; }
    debug_assert!(end <= clear);
    if row >= (*h.default_grid()).rows as i64 { retired::reovim_compositor_invalid_position(true, row, handle); return; }
    if clear > (*h.default_grid()).cols as i64 {
        retired::reovim_compositor_invalid_position(false, clear, handle);
        let Some((clamped_end, clamped_clear)) =
            clamp_raw_line_cols(start, end, (*h.default_grid()).cols as i64)
        else {
            return;
        };
        end = clamped_end;
        clear = clamped_clear;
    }
    if (flags & 2) != 0 || covered_above(h, row as i32) || (*cur).blending {
        let dbghl_composed = with_comp_state(|s| s.dbghl_composed);
        compose_debug(h, row, row + 1, start, clear, dbghl_composed, true);
        compose_line(h, row, start, clear, flags);
    } else {
        let (dbghl_normal, dbghl_clear) = with_comp_state(|s| (s.dbghl_normal, s.dbghl_clear));
        compose_debug(h, row, row + 1, start, end, dbghl_normal, end >= clear);
        compose_debug(h, row, row + 1, end, clear, dbghl_clear, true);
        debug_assert!((0..(end - start) as usize).all(|i| *attrs.add(i) >= 0));
        retired::ui_composed_call_raw_line(1, row, start, end, clear, attr, flags, chars, attrs);
    }
});
/// Updates whether the composed screen is valid and returns the previous state.
pub fn reovim_ui_comp_set_screen_valid(valid: bool) -> bool {
    with_comp_state(|s| s.set_screen_valid(valid))
}
internal!(safe_unsafe reovim_ui_comp_msg_set_pos, (_grid: i64, row: i64, scrolled: bool, separator: ApiString, _zindex: i64, _compindex: i64) -> (), h, {
    (*h.message_grid()).pending_comp_index_update = true;
    (*h.message_grid()).comp_row = row as i32;
    let sep_schar = (scrolled && row > 0 && !separator.data.is_null())
        .then(|| crate::grid::controller::schar_from_buf(separator.data, separator.size));
    let (prev_row, prev_scrolled, draw) = with_comp_state(|s| {
        s.update_msg_separator(row, scrolled, sep_schar);
        (s.msg_current_row, s.msg_was_scrolled, s.should_draw())
    });
    match plan_msg_set_pos(
        row,
        scrolled,
        prev_row,
        prev_scrolled,
        draw,
        (*h.message_grid()).blending,
        (*h.default_grid()).cols,
        *h.rows(),
        *h.columns(),
    ) {
        MsgPosAction::None => {}
        MsgPosAction::ComposeArea {
            start_row,
            end_row,
            end_col,
        } => {
            compose_area(h, start_row, end_row, 0, end_col);
        }
        MsgPosAction::ScrollThenOptionalSep {
            first_row,
            total_rows,
            columns,
            delta,
            sep_row,
        } => {
            retired::ui_composed_call_grid_scroll(1, first_row, total_rows, 0, columns, delta, 0);
            if let Some(sr) = sep_row {
                compose_area(h, sr, sr + 1, 0, columns);
            }
        }
    }
    with_comp_state(|s| {
        s.msg_current_row = row as i32;
        s.msg_was_scrolled = scrolled;
    });
});
internal!(safe_unsafe reovim_ui_comp_grid_scroll, (handle: i64, top: i64, bottom: i64, left: i64, right: i64, rows: i64, cols: i64) -> (), h, {
    if !should_draw() || !set_grid(handle as i32) { return; }
    let cur = with_comp_state(|s| s.curgrid);
    let (mut top, mut bottom, mut left, mut right) = (top, bottom, left, right);
    top += (*cur).comp_row as i64; bottom += (*cur).comp_row as i64;
    left += (*cur).comp_col as i64; right += (*cur).comp_col as i64;
    if covered_above(h, (bottom - rows.max(0)) as i32) || (*cur).blending {
        let dbghl_recompose = with_comp_state(|s| s.dbghl_recompose);
        compose_debug(h, top, bottom, left, right, dbghl_recompose, true);
        for row in scroll_recompose_rows(top, bottom, rows) {
            let grid = with_comp_state(|s| s.curgrid);
            let offset = (*(*grid).line_offset.add((row - (*grid).comp_row) as usize)).wrapping_add(left as usize).wrapping_sub((*grid).comp_col as usize);
            if *(*grid).attrs.add(offset) >= 0 { compose_line(h, row as i64, left, right, 0); }
        }
    } else {
        retired::ui_composed_call_grid_scroll(1, top, bottom, left, right, rows, cols);
        if (*h.debug_flags() & retired::RDB_COMPOSITOR) != 0 { debug_delay(h, 2); }
    }
});
internal!(safe reovim_ui_comp_grid_resize, (handle: i64, width: i64, height: i64) -> (), _h, {
    if handle == 1 {
        retired::ui_composed_call_grid_resize(1, width, height);
        retired::reovim_compositor_resized(width as i32, height as i32);
        compose_line_buf_resize(width as usize);
    }
});
// Support bodies share the same kernels without adding to the original-function count.
internal!(reovim_ui_comp_compose_grid, (grid: *mut Grid) -> (), h, { compose_grid(h, grid); });
internal!(safe reovim_curgrid_covered_above, (row: i32) -> bool, h, { covered_above(h, row) });
internal!(safe reovim_debug_delay, (lines: i64) -> (), h, { debug_delay(h, lines); });

/// Initializes compositor layer state with `default_grid`.
pub fn reovim_ui_comp_init() {
    let default_grid = Compositor.default_grid();
    with_comp_state(|s| {
        s.layers.push(default_grid);
        s.curgrid = default_grid;
    });
}
/// Frees compositor layer and scratch buffer allocations during shutdown.
pub fn reovim_ui_comp_free_all_mem() {
    with_comp_state(|s| {
        s.layers.clear();
        s.layers.shrink_to_fit();
    });
    compose_line_buf_release();
}
export!(reovim_ui_comp_attach, (ui:*mut RemoteUi) -> (), _h, { with_comp_state(CompositorState::attach); (*ui).composed=true; });
/// Reports whether the compositor should draw grids to attached UIs.
pub fn reovim_ui_comp_should_draw() -> bool {
    should_draw()
}
/// Initializes compositor redraw-debug highlight group IDs.
pub fn reovim_ui_comp_syn_init() {
    // SAFETY: Highlight group storage is initialized on the main thread.
    let ids = unsafe {
        [
            c"RedrawDebugNormal",
            c"RedrawDebugClear",
            c"RedrawDebugComposed",
            c"RedrawDebugRecompose",
        ]
        .map(|name| {
            crate::highlight_group::reovim_syn_check_group(
                name.as_ptr().cast(),
                name.to_bytes().len(),
            )
        })
    };
    with_comp_state(|s| {
        s.dbghl_normal = ids[0];
        s.dbghl_clear = ids[1];
        s.dbghl_composed = ids[2];
        s.dbghl_recompose = ids[3];
    });
}

pub(crate) use reovim_ui_comp_syn_init as ui_comp_syn_init;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_rect_contains_boundaries() {
        let r = GridRect::new(2, 5, 4, 10);
        assert!(r.contains(2, 5));
        assert!(r.contains(5, 14));
        assert!(!r.contains(1, 5));
        assert!(!r.contains(6, 5));
        assert!(!r.contains(2, 4));
        assert!(!r.contains(2, 15));
    }

    #[test]
    fn grid_rect_intersect_and_exposed_strips() {
        let old = GridRect::new(2, 4, 6, 10);
        let new = GridRect::new(4, 6, 4, 6);
        assert_eq!(old.intersect(new), (4, 8, 6, 12));
        let strips = GridRect::exposed_strips_on_move(old, new);
        assert_eq!(strips[0], Some((2, 4, 4, 14)));
        assert_eq!(strips[1], Some((4, 8, 4, 6)));
        assert_eq!(strips[2], Some((4, 8, 12, 14)));
        assert_eq!(strips[3], Some((8, 8, 4, 14)));
    }

    #[test]
    fn compute_line_compose_range_expands_only_with_flag() {
        let expanded = compute_line_compose_range(2, 8, 20, 2);
        assert_eq!(
            expanded,
            LineComposeRange {
                start: 1,
                end: 9,
                skip_start: 1,
                skip_end: 1
            }
        );
        let edge = compute_line_compose_range(-3, 20, 20, 2);
        assert_eq!(
            edge,
            LineComposeRange {
                start: 0,
                end: 20,
                skip_start: 0,
                skip_end: 0
            }
        );
        let no_flag = compute_line_compose_range(2, 8, 20, 0);
        assert_eq!(
            no_flag,
            LineComposeRange {
                start: 2,
                end: 8,
                skip_start: 0,
                skip_end: 0
            }
        );
    }

    #[test]
    fn sanitize_line_attrs_zeroes_or_flags_negative() {
        let mut attrs = [1, -5, 3, -1];
        assert!(!sanitize_line_attrs(&mut attrs, false));
        assert_eq!(attrs, [1, 0, 3, 0]);

        let mut attrs2 = [1, -2, 3];
        assert!(sanitize_line_attrs(&mut attrs2, true));
        assert_eq!(attrs2, [1, -2, 3]);
    }

    #[test]
    fn is_covered_above_respects_message_grid_row() {
        assert!(!is_covered_above(2, 0, true, 5, 10, false));
        assert!(is_covered_above(2, 0, true, 10, 10, false));
        assert!(is_covered_above(2, 0, true, 9, 10, true));
        assert!(is_covered_above(3, 0, true, 2, 10, false));
    }

    #[test]
    fn clamp_raw_line_and_scroll_rows() {
        assert_eq!(clamp_raw_line_cols(5, 30, 20), Some((20, 20)));
        assert_eq!(clamp_raw_line_cols(5, 12, 20), Some((12, 20)));
        assert_eq!(clamp_raw_line_cols(20, 25, 20), None);
        assert_eq!(scroll_recompose_rows(2, 10, 3), 2..7);
        assert_eq!(scroll_recompose_rows(2, 10, -3), 5..10);
        assert_eq!(debug_delay_ms(0, -10), 10);
        assert_eq!(debug_delay_ms(99, 10), 50);
        assert_eq!(clear_wrap_flag(3, false, 1, 10, 80), 2);
        assert_eq!(clear_wrap_flag(3, true, 1, 10, 80), 3);
        assert!(layer_covers_row(2, 5, 3, false, 4));
        assert!(!layer_covers_row(2, 5, 3, false, 5));
        assert!(!layer_covers_row(2, 5, 3, true, 3));
    }

    #[test]
    fn compose_line_buffer_separator_and_copy_span_wide_char() {
        let mut buf = ComposeLineBuffer::new();
        buf.ensure_len(6);
        buf.fill_separator(0, 2, 0x2500, 7);
        assert_eq!(&buf.chars[0..2], &[0x2500, 0x2500]);
        assert_eq!(&buf.attrs[0..2], &[7, 7]);

        let mut skip_start = 1;
        buf.copy_span(0, &[0x41], &[11], true, true, &mut skip_start);
        assert_eq!(buf.chars[0], retired::SPACE);
        assert_eq!(buf.attrs[0], 11);
        assert_eq!(skip_start, 0);

        let mut skip_start2 = 1;
        buf.copy_span(
            2,
            &[0x61, 0x62, 0x63],
            &[1, 2, 3],
            true,
            false,
            &mut skip_start2,
        );
        assert_eq!(&buf.chars[2..5], &[0x61, 0x62, retired::SPACE]);
        assert_eq!(&buf.attrs[2..5], &[1, 2, 3]);
        assert_eq!(skip_start2, 1);
    }

    #[test]
    fn compose_line_buffer_blend_span_narrow_and_wide() {
        let mut buf = ComposeLineBuffer::new();
        buf.ensure_len(4);
        buf.chars[0..4].copy_from_slice(&[
            retired::SPACE,
            retired::BRAILLE_SPACE,
            retired::SPACE,
            0x42,
        ]);
        buf.attrs[0..4].copy_from_slice(&[10, 20, 30, 40]);

        // Cells 0..2 are a 2-cell wide bg char (bg_chars[0] != 0, bg_chars[1] == 0).
        // Cell 2 is a 1-cell bg char, cell 3 has non-space fg so thru = false.
        let bg_chars = [0x3042, 0, 0x78, 0x79];
        let bg_attrs = [1, 2, 3, 4];

        buf.blend_span(0, 4, 4, &bg_chars, &bg_attrs, |bg, fg, thru| {
            if *thru { bg + fg } else { fg }
        });

        assert_eq!(&buf.chars[0..4], &[0x3042, 0, 0x78, 0x42]);
        assert_eq!(&buf.attrs[0..4], &[11, 22, 33, 40]);
    }

    #[test]
    fn compose_line_buffer_fixup_and_guard_reentrancy() {
        let mut buf = ComposeLineBuffer::new();
        buf.ensure_len(4);
        buf.chars[0..4].copy_from_slice(&[0x3042, 0, 0x41, 0]);
        let mut range = LineComposeRange {
            start: 5,
            end: 9,
            skip_start: 1,
            skip_end: 1,
        };
        buf.fixup_span_wide_char(0, 2, 5, &mut range);
        assert_eq!(range.skip_start, 0);
        assert_eq!(range.skip_end, 1);

        buf.fixup_span_wide_char(3, 1, 8, &mut range);
        assert_eq!(buf.chars[3], retired::SPACE);
        assert_eq!(range.skip_end, 0);

        buf.chars[3] = 0;
        let mut end_skip = 1;
        buf.finalize_end_wide_char(4, &mut end_skip);
        assert_eq!(end_skip, 0);

        compose_line_buf_resize(12);
        let g1 = ComposeLineGuard::acquire(4);
        assert!(g1.chars.len() >= 12);
        let g2 = ComposeLineGuard::acquire(16);
        assert!(g2.chars.len() >= 16);
        drop(g2);
        drop(g1);
        compose_line_buf_release();
    }

    #[test]
    fn compositor_state_attach_detach_valid_and_separator() {
        let mut s = CompositorState::new();
        assert!(!s.should_draw());
        s.attach();
        assert!(s.should_draw());
        s.attach();
        assert!(!s.detach());
        assert!(s.should_draw());

        s.update_msg_separator(10, true, Some(0x2d));
        assert_eq!((s.msg_sep_row, s.msg_sep_char), (9, 0x2d));
        assert!(s.set_screen_valid(false));
        assert!(!s.should_draw());
        assert_eq!(s.msg_sep_row, -1);

        assert!(!s.set_screen_valid(true));
        assert!(s.should_draw());
        assert!(s.detach());
        assert!(!s.should_draw());
    }

    #[test]
    fn plan_msg_set_pos_covers_grow_shrink_blend_and_scroll() {
        // Not drawing -> None.
        assert_eq!(
            plan_msg_set_pos(20, true, 15, false, false, false, 80, 24, 80),
            MsgPosAction::None
        );
        // Moving down (row > prev_row) -> ComposeArea exposed rows.
        assert_eq!(
            plan_msg_set_pos(20, false, 15, false, true, false, 80, 24, 80),
            MsgPosAction::ComposeArea {
                start_row: 14,
                end_row: 20,
                end_col: 80,
            }
        );
        // Moving up without blending -> ScrollThenOptionalSep with separator compose.
        assert_eq!(
            plan_msg_set_pos(10, true, 18, false, true, false, 80, 24, 80),
            MsgPosAction::ScrollThenOptionalSep {
                first_row: 10,
                total_rows: 24,
                columns: 80,
                delta: 8,
                sep_row: Some(9),
            }
        );
        // Moving up with blending -> ComposeArea.
        assert_eq!(
            plan_msg_set_pos(10, true, 18, false, true, true, 80, 24, 80),
            MsgPosAction::ComposeArea {
                start_row: 9,
                end_row: 16,
                end_col: 80,
            }
        );
    }

    #[test]
    fn compositor_state_layers_vec_operations_match_rotate_and_insert_order() {
        let mut s = CompositorState::new();
        let g0 = core::ptr::without_provenance_mut::<Grid>(0x100);
        let g1 = core::ptr::without_provenance_mut::<Grid>(0x200);
        let g2 = core::ptr::without_provenance_mut::<Grid>(0x300);
        let g3 = core::ptr::without_provenance_mut::<Grid>(0x400);

        s.layers.push(g0);
        s.layers.push(g1);
        s.layers.push(g2);
        s.layers.insert(1, g3);
        assert_eq!(s.layers, vec![g0, g3, g1, g2]);

        // Raise index 1 -> 3 (rotate_left)
        s.layers[1..=3].rotate_left(1);
        assert_eq!(s.layers, vec![g0, g1, g2, g3]);

        // Lower index 3 -> 1 (rotate_right)
        s.layers[1..=3].rotate_right(1);
        assert_eq!(s.layers, vec![g0, g3, g1, g2]);

        // Remove index 2
        assert_eq!(s.layers.remove(2), g1);
        assert_eq!(s.layers, vec![g0, g3, g2]);

        s.layers.clear();
        assert!(s.layers.is_empty());
    }
}
