//! Grid storage and buffered row controllers borrow Native-owned allocations.
use crate::compositor::Grid;
pub use crate::value::abi_types::GridView as View;
use core::{cell::RefCell, ffi::c_void, ptr};
use reovim_state::typed_refs::{FieldOffset, WindowRef, WindowTag, win as win_fields};
const DEFAULT_GRID_HANDLE: i32 = 1;
const RDB_INVALID: u32 = 4;
const RDB_NODELTA: u32 = 8;
const SLF_RIGHTLEFT: i32 = 1;
const SLF_WRAP: i32 = 2;
const SLF_INC_VCOL: i32 = 4;
const WIN_GRIDVIEW: FieldOffset<WindowTag, View> = FieldOffset::new(win_fields::GRIDVIEW.offset());
const WIN_GRID: FieldOffset<WindowTag, Grid> = FieldOffset::new(win_fields::GRID.offset());
const WIN_LINES_SIZE: FieldOffset<WindowTag, i32> = FieldOffset::new(632);
const WIN_CONFIG_BORDER: FieldOffset<WindowTag, bool> = FieldOffset::new(10488);
const LINE_SIZE: usize = 16;
const BORDER_HL: [usize; 2] = [68, 69];

/// Safe Rust read-only view over a grid's three parallel cell planes (`chars`, `attrs`, `vcols`)
/// and row-offset table.
pub(crate) struct GridPlanesRef<'a> {
    chars: &'a [u32],
    attrs: &'a [i32],
    vcols: &'a [i32],
    line_offsets: &'a [usize],
    rows: i32,
    cols: i32,
}

impl<'a> GridPlanesRef<'a> {
    fn from_slices(
        chars: &'a [u32],
        attrs: &'a [i32],
        vcols: &'a [i32],
        line_offsets: &'a [usize],
        rows: i32,
        cols: i32,
    ) -> Self {
        Self {
            chars,
            attrs,
            vcols,
            line_offsets,
            rows,
            cols,
        }
    }

    pub(crate) fn read_cell(&self, row: i32, col: i32) -> Option<(u32, i32)> {
        if row < 0 || col < 0 || row >= self.rows || col >= self.cols {
            return None;
        }
        let off = *self.line_offsets.get(row as usize)? + col as usize;
        Some((*self.chars.get(off)?, *self.attrs.get(off)?))
    }
}

/// Specification for one column-subset scroll step in `GridPlanesMut::scroll_subwidth_step`.
struct SubwidthScrollSpec {
    row: i32,
    end: i32,
    count: i32,
    step: i32,
    col: usize,
    width: usize,
    insert: bool,
}

/// Parameters for finalizing and clearing the trailing span of a flushed grid row.
struct LineBufRowParams {
    off: usize,
    max: usize,
    end: i32,
    clear_start: i32,
    clear: i32,
    delta: super::GridDelta,
    clear_attr: i32,
    last_vcol: i32,
    flags: i32,
    throttled: bool,
    nodelta: bool,
}

/// Safe Rust mutable view over a grid's three parallel cell planes (`chars`, `attrs`, `vcols`)
/// and row-offset table.
struct GridPlanesMut<'a> {
    chars: &'a mut [u32],
    attrs: &'a mut [i32],
    vcols: &'a mut [i32],
    line_offsets: &'a mut [usize],
}

impl<'a> GridPlanesMut<'a> {
    fn clear_span(&mut self, off: usize, width: usize, valid: bool) {
        let end = off + width;
        self.chars[off..end].fill(ascii(b' '));
        self.attrs[off..end].fill(if valid { 0 } else { -1 });
        self.vcols[off..end].fill(-1);
    }

    fn invalidate_attrs(&mut self) {
        self.attrs.fill(-1);
    }

    fn copy_span_from(
        &mut self,
        dst: usize,
        src: &GridPlanesRef<'_>,
        src_off: usize,
        width: usize,
    ) {
        self.chars[dst..dst + width].copy_from_slice(&src.chars[src_off..src_off + width]);
        self.attrs[dst..dst + width].copy_from_slice(&src.attrs[src_off..src_off + width]);
        self.vcols[dst..dst + width].copy_from_slice(&src.vcols[src_off..src_off + width]);
    }

    fn copy_span_within(&mut self, src: usize, dst: usize, width: usize) {
        self.chars.copy_within(src..src + width, dst);
        self.attrs.copy_within(src..src + width, dst);
        self.vcols.copy_within(src..src + width, dst);
    }

    fn finish_linebuf_row(&mut self, p: LineBufRowParams) -> DirtyFlushPlan {
        let start_dirty = p.delta.start;
        let mut end_dirty = p.delta.end;
        let mut clear = p.clear;
        let mut last_vcol = p.last_vcol;
        let rightleft = p.flags & SLF_RIGHTLEFT != 0;
        let inc_vcol = p.flags & SLF_INC_VCOL != 0;
        if p.delta.clear_next {
            self.chars[p.off + p.end as usize] = ascii(b' ');
            end_dirty += 1;
        }
        if p.off + (clear as usize) < p.max && self.chars[p.off + clear as usize] == 0 {
            clear += 1;
        }
        let mut clear_dirty = -1;
        let mut clear_end = -1;
        if rightleft {
            for c in (p.clear_start..clear).rev() {
                if inc_vcol {
                    last_vcol += 1;
                }
                self.vcols[p.off + c as usize] = last_vcol;
            }
        }
        for c in p.clear_start..clear {
            let i = p.off + c as usize;
            if self.chars[i] != ascii(b' ') || self.attrs[i] != p.clear_attr || p.nodelta {
                self.chars[i] = ascii(b' ');
                self.attrs[i] = p.clear_attr;
                if clear_dirty == -1 {
                    clear_dirty = c;
                }
                clear_end = c + 1;
            }
            if !rightleft {
                if inc_vcol {
                    last_vcol += 1;
                }
                self.vcols[i] = last_vcol;
            }
        }
        plan_dirty_flush(
            start_dirty,
            end_dirty,
            clear_dirty,
            clear_end,
            p.end,
            rightleft,
            p.throttled,
        )
    }

    fn scroll_subwidth_step(&mut self, spec: SubwidthScrollSpec) {
        let mut j = if spec.insert {
            spec.end - 1 - spec.step
        } else {
            spec.row + spec.step
        };
        loop {
            j += if spec.insert { -spec.count } else { spec.count };
            if if spec.insert {
                j < spec.row
            } else {
                j > spec.end - 1
            } {
                break;
            }
            let to = j + if spec.insert { spec.count } else { -spec.count };
            let src = self.line_offsets[j as usize] + spec.col;
            let dst = self.line_offsets[to as usize] + spec.col;
            self.copy_span_within(src, dst, spec.width);
        }
        j += if spec.insert { spec.count } else { -spec.count };
        let clear_off = self.line_offsets[j as usize] + spec.col;
        self.clear_span(clear_off, spec.width, false);
    }
}

/// Text of a line that may be drawn as it is.
pub(crate) struct AsciiRun<'a> {
    /// The line with its NUL, which is not drawn.
    pub(crate) line: &'a [u8],
    pub(crate) from: usize,
    /// The bytes where a space is drawn as a space.
    pub(crate) blanks: core::ops::Range<usize>,
}

/// Safe Rust mutable view over the active `linebuf_*` scratch planes.
pub(crate) struct LineBufPlanesMut<'a> {
    chars: &'a mut [u32],
    attrs: &'a mut [i32],
    vcols: &'a mut [i32],
}

impl<'a> LineBufPlanesMut<'a> {
    /// Draws one cell. The place in the row may be past its end: a double-width character that is
    /// shown for other text (a conceal character) can start in the last column. What has no
    /// column is not drawn, the caller goes on counting columns as if it was.
    #[inline(always)]
    pub(crate) fn draw(&mut self, offset: i32, cell: u32, attr: i32, vcol: i32) {
        if let Some(shown) = self.chars.get_mut(offset as usize) {
            *shown = cell;
            self.recolor(offset, attr, vcol);
        }
    }

    /// Draws a character with `draw`; one that is `wide` also takes the next column.
    #[inline(always)]
    pub(crate) fn draw_character(
        &mut self,
        offset: i32,
        cell: u32,
        attr: i32,
        vcol: i32,
        wide: bool,
    ) {
        self.draw(offset, cell, attr, vcol);
        if wide {
            self.draw(offset + 1, 0, attr, vcol + 1);
        }
    }

    /// Draws the characters of `run`, one column each, in the `room` columns at `offset`. Ends at
    /// the first byte that is not printable ASCII, or is the base of a composing character, or is
    /// a space outside `run.blanks`: those need a look of their own. Returns the number of columns.
    pub(crate) fn draw_ascii(
        &mut self,
        offset: usize,
        room: usize,
        run: &AsciiRun<'_>,
        attr: i32,
        vcol: i32,
    ) -> usize {
        let mut count = 0;
        let cells = self.chars[offset..offset + room].iter_mut();
        for (shown, bytes) in cells.zip(run.line[run.from..].windows(2)) {
            let byte = bytes[0];
            let plain = match byte {
                0x21..=0x7e => true,
                b' ' => run.blanks.contains(&(run.from + count)),
                _ => false,
            };
            if !plain || bytes[1] >= 0x80 {
                break;
            }
            *shown = ascii(byte);
            count += 1;
        }
        self.attrs[offset..offset + count].fill(attr);
        for (column, shown) in (vcol..).zip(&mut self.vcols[offset..offset + count]) {
            *shown = column;
        }
        count
    }

    /// Like `draw`, for a cell that keeps its character.
    #[inline(always)]
    pub(crate) fn recolor(&mut self, offset: i32, attr: i32, vcol: i32) {
        let offset = offset as usize;
        if let (Some(shown), Some(column)) =
            (self.attrs.get_mut(offset), self.vcols.get_mut(offset))
        {
            *shown = attr;
            *column = vcol;
        }
    }

    fn poison_invalid(&mut self) {
        self.chars.fill(u32::MAX);
        self.attrs.fill(-1);
    }

    fn put_cell(&mut self, col: usize, sc: u32, attr: i32) {
        self.chars[col] = sc;
        self.attrs[col] = attr;
        self.vcols[col] = -1;
    }

    fn fill_range(&mut self, start: usize, end: usize, sc: u32, attr: i32) {
        self.chars[start..end].fill(sc);
        self.attrs[start..end].fill(attr);
        self.vcols[start..end].fill(-1);
    }

    fn mirror_span(
        &mut self,
        scratch_u32: &mut [u32],
        scratch_i32: &mut [i32],
        first: usize,
        last: usize,
        width: usize,
    ) {
        if width == 0 || first >= last {
            return;
        }
        mirror_chars_in_place(
            &mut self.chars[..width],
            &mut scratch_u32[..width],
            first,
            last,
            width,
        );
        mirror_i32_in_place(
            &mut self.attrs[..width],
            &mut scratch_i32[..width],
            first,
            last,
            width,
        );
        mirror_i32_in_place(
            &mut self.vcols[..width],
            &mut scratch_i32[..width],
            first,
            last,
            width,
        );
    }
}

/// Borrows `Grid`'s cell planes as Safe Rust slices at the FFI boundary.
///
/// # Safety
/// `g` must have valid `chars`, `attrs`, `vcols`, and `line_offset` allocations matching `rows * cols`
/// whenever `chars` is non-null.
pub(crate) unsafe fn borrow_grid_planes_ref<'a>(g: &'a Grid) -> Option<GridPlanesRef<'a>> {
    if g.chars.is_null()
        || g.attrs.is_null()
        || g.vcols.is_null()
        || g.line_offset.is_null()
        || g.rows <= 0
        || g.cols <= 0
    {
        return None;
    }
    let cells = g.rows as usize * g.cols as usize;
    // SAFETY: Non-null grid planes cover `rows * cols` elements and `line_offset` covers `rows`.
    unsafe {
        Some(GridPlanesRef::from_slices(
            core::slice::from_raw_parts(g.chars, cells),
            core::slice::from_raw_parts(g.attrs, cells),
            core::slice::from_raw_parts(g.vcols, cells),
            core::slice::from_raw_parts(g.line_offset, g.rows as usize),
            g.rows,
            g.cols,
        ))
    }
}

/// Borrows `Grid`'s cell planes mutably as Safe Rust slices at the FFI boundary.
///
/// # Safety
/// `g` must have exclusive, valid `chars`, `attrs`, `vcols`, and `line_offset` allocations
/// matching `rows * cols` (and `rows` for `line_offset`) whenever `chars` is non-null.
unsafe fn borrow_grid_planes_mut<'a>(g: &'a mut Grid) -> Option<GridPlanesMut<'a>> {
    if g.chars.is_null()
        || g.attrs.is_null()
        || g.vcols.is_null()
        || g.line_offset.is_null()
        || g.rows <= 0
        || g.cols <= 0
    {
        return None;
    }
    let cells = g.rows as usize * g.cols as usize;
    // SAFETY: Caller has exclusive access to `g` and its non-null planes cover `rows * cols`
    // with `line_offset` covering `rows`.
    unsafe {
        Some(GridPlanesMut {
            chars: core::slice::from_raw_parts_mut(g.chars, cells),
            attrs: core::slice::from_raw_parts_mut(g.attrs, cells),
            vcols: core::slice::from_raw_parts_mut(g.vcols, cells),
            line_offsets: core::slice::from_raw_parts_mut(g.line_offset, g.rows as usize),
        })
    }
}

/// Safe Rust snapshot produced when flushing a buffered grid line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct GridLineFlush {
    grid: *mut Grid,
    row: i32,
    coloff: i32,
    first: i32,
    last: i32,
    clear_to: i32,
    bg_attr: i32,
    clear_attr: i32,
    flags: i32,
}

/// Safe Rust state machine for buffered `grid_line_*` editing, linebuf capacity, and grid handle
/// allocation — replacing 12 raw `SyncCell` globals in `grid/retired.rs`.
struct GridLineState {
    linebuf_chars: Vec<u32>,
    linebuf_attrs: Vec<i32>,
    linebuf_vcols: Vec<i32>,
    grid: *mut Grid,
    grid_handle: i32,
    grid_rows: i32,
    row: i32,
    coloff: i32,
    maxcol: i32,
    first: i32,
    last: i32,
    clear_to: i32,
    bg_attr: i32,
    clear_attr: i32,
    flags: i32,
    last_handle: i32,
    scratch_u32: Vec<u32>,
    scratch_i32: Vec<i32>,
}

impl GridLineState {
    const fn new() -> Self {
        Self {
            linebuf_chars: Vec::new(),
            linebuf_attrs: Vec::new(),
            linebuf_vcols: Vec::new(),
            grid: ptr::null_mut(),
            grid_handle: 0,
            grid_rows: 0,
            row: -1,
            coloff: 0,
            maxcol: 0,
            first: i32::MAX,
            last: 0,
            clear_to: 0,
            bg_attr: 0,
            clear_attr: 0,
            flags: 0,
            last_handle: DEFAULT_GRID_HANDLE,
            scratch_u32: Vec::new(),
            scratch_i32: Vec::new(),
        }
    }

    fn start(
        &mut self,
        grid: *mut Grid,
        grid_handle: i32,
        grid_rows: i32,
        grid_cols: i32,
        row: i32,
        col: i32,
    ) {
        assert!(self.grid.is_null());
        let linebuf_len = self.linebuf_chars.len();
        self.row = row;
        self.grid = grid;
        self.grid_handle = grid_handle;
        self.grid_rows = grid_rows;
        self.coloff = col;
        self.first = linebuf_len as i32;
        self.maxcol = grid_cols.min(grid_cols - col);
        self.last = 0;
        self.clear_to = 0;
        self.bg_attr = 0;
        self.clear_attr = 0;
        self.flags = 0;
        assert!(self.maxcol as usize <= linebuf_len);
    }

    fn ensure_scratch(&mut self, len: usize) {
        if self.scratch_u32.len() < len {
            self.scratch_u32.resize(len, 0);
        }
        if self.scratch_i32.len() < len {
            self.scratch_i32.resize(len, 0);
        }
    }

    fn ensure_linebuf(&mut self, cols: usize) {
        if self.linebuf_chars.len() < cols {
            self.linebuf_chars.resize(cols, 0);
            self.linebuf_attrs.resize(cols, 0);
            self.linebuf_vcols.resize(cols, 0);
            self.ensure_scratch(cols);
        }
    }

    fn planes_mut(&mut self) -> Option<LineBufPlanesMut<'_>> {
        if self.linebuf_chars.is_empty() {
            return None;
        }
        Some(LineBufPlanesMut {
            chars: &mut self.linebuf_chars,
            attrs: &mut self.linebuf_attrs,
            vcols: &mut self.linebuf_vcols,
        })
    }

    fn reset_linebuf(&mut self) {
        self.linebuf_chars = Vec::new();
        self.linebuf_attrs = Vec::new();
        self.linebuf_vcols = Vec::new();
        self.scratch_u32 = Vec::new();
        self.scratch_i32 = Vec::new();
    }

    fn record_write(&mut self, start_col: i32, end_col: i32) {
        self.first = self.first.min(start_col);
        self.last = self.last.max(end_col);
    }

    fn clear_end(&mut self, start: i32, end: i32, bg: i32, clear_attr: i32) {
        if self.first > start {
            self.first = start;
            self.last = start;
        }
        self.clear_to = end;
        self.bg_attr = bg;
        self.clear_attr = clear_attr;
    }

    fn prepare_mirror(&mut self) -> Option<(i32, i32, i32)> {
        self.clear_to = self.last.max(self.clear_to);
        if self.first >= self.clear_to {
            return None;
        }
        Some((self.first, self.last, self.clear_to))
    }

    fn finish_mirror(&mut self, first: i32, last: i32, clear_to: i32) {
        self.first = first.min(self.maxcol);
        self.last = last.min(self.maxcol);
        self.clear_to = clear_to.min(self.maxcol);
        self.flags |= SLF_RIGHTLEFT;
    }

    fn mirror_planes(&mut self, first: i32, last: i32, width: i32) {
        let last = last.min(width);
        if first < 0 || last <= first || width as usize > self.linebuf_chars.len() {
            return;
        }
        let f = first as usize;
        let l = last as usize;
        let w = width as usize;
        self.ensure_scratch(w);
        let mut lb = LineBufPlanesMut {
            chars: &mut self.linebuf_chars,
            attrs: &mut self.linebuf_attrs,
            vcols: &mut self.linebuf_vcols,
        };
        lb.mirror_span(&mut self.scratch_u32, &mut self.scratch_i32, f, l, w);
    }

    fn take_flush(&mut self) -> Option<GridLineFlush> {
        let grid = self.grid;
        self.grid = ptr::null_mut();
        // Cut here, not in `clear_end`: a mirrored line hangs over the edge with its other end.
        self.clear_to = self.last.max(self.clear_to).min(self.maxcol);
        if self.first >= self.clear_to {
            return None;
        }
        Some(GridLineFlush {
            grid,
            row: self.row,
            coloff: self.coloff,
            first: self.first,
            last: self.last,
            clear_to: self.clear_to,
            bg_attr: self.bg_attr,
            clear_attr: self.clear_attr,
            flags: self.flags,
        })
    }

    fn next_handle(&mut self) -> i32 {
        self.last_handle += 1;
        self.last_handle
    }
}

std::thread_local! {
    static GRID_LINE: RefCell<GridLineState> = const { RefCell::new(GridLineState::new()) };
}

#[inline]
fn with_grid_line<R>(f: impl FnOnce(&mut GridLineState) -> R) -> R {
    GRID_LINE.with(|state| f(&mut state.borrow_mut()))
}

pub(crate) fn with_linebuf_mut<R>(
    f: impl FnOnce(&mut [u32], &mut [i32], &mut [i32]) -> R,
) -> Option<R> {
    with_grid_line(|state| {
        state
            .planes_mut()
            .map(|planes| f(planes.chars, planes.attrs, planes.vcols))
    })
}

/// The line painter's access to the row that is being built, cell by cell.
#[inline(always)]
pub(crate) fn with_line_cells(f: impl FnOnce(&mut LineBufPlanesMut<'_>)) {
    with_grid_line(|state| {
        if let Some(mut planes) = state.planes_mut() {
            f(&mut planes);
        }
    });
}

pub struct GridCtl;

impl GridCtl {
    #[inline(always)]
    pub(crate) fn default(&self) -> *mut Grid {
        crate::startup::globals_retired::default_grid.get().cast()
    }
    #[inline(always)]
    pub(crate) fn message_grid(&self) -> *mut Grid {
        crate::startup::globals_retired::msg_grid.get().cast()
    }
    #[inline(always)]
    pub(crate) fn default_hl(&self) -> *mut *mut i32 {
        crate::startup::globals_retired::hl_attr_active.get().cast()
    }
}
use crate::ffi::libc_ext::abort;
#[inline]
fn schar_high(sc: u32) -> bool {
    sc.to_ne_bytes()[0] == 255
}
#[inline]
fn ascii(sc: u8) -> u32 {
    u32::from_ne_bytes([sc, 0, 0, 0])
}
#[inline]
fn index(sc: u32) -> u32 {
    if cfg!(target_endian = "big") {
        sc & 0xffffff
    } else {
        sc >> 8
    }
}
#[inline]
fn schar_inline_len(sc: u32) -> usize {
    sc.to_ne_bytes().iter().position(|b| *b == 0).unwrap_or(4)
}
#[inline]
fn schar_pack_inline(bytes: &[u8]) -> u32 {
    let mut packed = [0u8; 4];
    let n = bytes.len().min(4);
    packed[..n].copy_from_slice(&bytes[..n]);
    u32::from_ne_bytes(packed)
}
#[inline]
fn schar_encode_high(idx: u32) -> u32 {
    if cfg!(target_endian = "big") {
        idx + (255 << 24)
    } else {
        255 + (idx << 8)
    }
}
#[inline]
fn is_arabic_first_byte(byte: u8) -> bool {
    (byte & 254) == 216
}
#[inline]
fn sanitize_codepoint(c: i32) -> i32 {
    if c >= 0x200000 { 0xfffd } else { c }
}
#[inline]
fn is_all_ascii_cells(cells: &[u32]) -> bool {
    cells.iter().fold(0, |acc, &c| acc | c) < 0x80
}
fn mirror_chars_in_place(
    chars: &mut [u32],
    scratch: &mut [u32],
    first: usize,
    last: usize,
    width: usize,
) {
    let mirror = width - 1;
    scratch[first..last].copy_from_slice(&chars[first..last]);
    let mut c = first;
    while c < last {
        let rev = mirror - c;
        if c + 1 < last && scratch[c + 1] == 0 {
            chars[rev - 1] = scratch[c];
            chars[rev] = 0;
            c += 1;
        } else {
            chars[rev] = scratch[c];
        }
        c += 1;
    }
}
fn mirror_i32_in_place(
    vals: &mut [i32],
    scratch: &mut [i32],
    first: usize,
    last: usize,
    width: usize,
) {
    let mirror = width - 1;
    scratch[first..last].copy_from_slice(&vals[first..last]);
    for c in first..last {
        vals[mirror - c] = scratch[c];
    }
}
/// The mirrored `(first, last, clear)` of a row `width` cells wide: cells past its edge have no
/// mirrored place, so they are left out.
#[inline]
fn mirrored_bounds(first: i32, last: i32, clear: i32, width: i32) -> (i32, i32, i32) {
    let mirrored = |column: i32| width - column.min(width);
    (mirrored(clear), mirrored(last), mirrored(first))
}
fn rotate_line_offsets_step(
    line_offsets: &mut [usize],
    row: i32,
    end: i32,
    count: i32,
    step: i32,
    insert: bool,
) -> usize {
    let mut j = if insert { end - 1 - step } else { row + step };
    let temp = line_offsets[j as usize] as u32;
    loop {
        j += if insert { -count } else { count };
        if if insert { j < row } else { j > end - 1 } {
            break;
        }
        let dst = (j + if insert { count } else { -count }) as usize;
        line_offsets[dst] = line_offsets[j as usize];
    }
    let dst = (j + if insert { count } else { -count }) as usize;
    line_offsets[dst] = temp as usize;
    temp as usize
}
#[inline]
fn resolve_linebuf_ranges(col: i32, end: i32, clear: i32, rightleft: bool) -> (i32, i32, i32, i32) {
    if rightleft {
        (end, clear, col, end)
    } else {
        (col, end, end, clear)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DirtyFlushPlan {
    pre_clear: Option<(i32, i32)>,
    start_dirty: i32,
    end_dirty: i32,
    clear_end: i32,
}

impl DirtyFlushPlan {
    fn ui_spans(self, throttled: bool) -> [Option<(i32, i32, i32)>; 2] {
        let pre = self
            .pre_clear
            .map(|(pre_start, pre_end)| (pre_start, pre_start, pre_end));
        let main = if !throttled && self.clear_end > self.start_dirty {
            Some((self.start_dirty, self.end_dirty, self.clear_end))
        } else {
            None
        };
        [pre, main]
    }
}
fn plan_dirty_flush(
    mut start_dirty: i32,
    mut end_dirty: i32,
    clear_dirty: i32,
    mut clear_end: i32,
    end: i32,
    rightleft: bool,
    throttled: bool,
) -> DirtyFlushPlan {
    let mut pre_clear = None;
    if rightleft && start_dirty != -1 && clear_dirty != -1 {
        if throttled || clear_dirty >= start_dirty - 5 {
            start_dirty = clear_dirty;
        } else {
            pre_clear = Some((clear_dirty, clear_end));
        }
        clear_end = end_dirty;
    } else if start_dirty == -1 {
        start_dirty = clear_dirty;
        end_dirty = clear_dirty;
    } else if clear_end < end_dirty {
        clear_end = end_dirty;
    } else {
        end_dirty = end;
    }
    DirtyFlushPlan {
        pre_clear,
        start_dirty,
        end_dirty,
        clear_end,
    }
}
#[inline]
fn border_inner_dims(rows: i32, cols: i32, adj: [i32; 4]) -> (i32, i32) {
    (rows - adj[0] - adj[2], cols - adj[1] - adj[3])
}
#[inline]
fn right_border_char_index(row_idx: i32, top_adj: i32, top_right_char: u32) -> usize {
    if row_idx == 0 && top_adj == 0 && top_right_char != 0 {
        2
    } else {
        3
    }
}
#[inline]
fn bottom_border_char_index(col_idx: i32, left_adj: i32, bottom_left_char: u32) -> usize {
    if col_idx == 0 && left_adj == 0 && bottom_left_char != 0 {
        6
    } else {
        5
    }
}
/// Pure Safe Rust screen character encoding from a bounded UTF-8 cluster slice (`len < 32`).
pub(crate) fn schar_from_slice(bytes: &[u8]) -> u32 {
    assert!(bytes.len() < 32);
    if bytes.len() <= 4 {
        schar_pack_inline(bytes)
    } else {
        let idx = super::retired::glyph_insert(bytes);
        assert!(idx < 0xffffff);
        schar_encode_high(idx)
    }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn schar_from_buf(buf: *const u8, len: usize) -> u32 {
    assert!(len < 32);
    let bytes = if len == 0 {
        &[]
    } else {
        // SAFETY: Caller passes a valid slice of `len < 32` bytes starting at `buf`.
        unsafe { core::slice::from_raw_parts(buf, len) }
    };
    schar_from_slice(bytes)
}
/// Writes the UTF-8 bytes of screen character `sc` into `out` and returns the byte count.
pub(crate) fn schar_write_into(sc: u32, out: &mut [u8]) -> usize {
    if schar_high(sc) {
        super::retired::glyph_with_bytes(index(sc), |src| {
            out[..src.len()].copy_from_slice(src);
            src.len()
        })
    } else {
        let bytes = sc.to_ne_bytes();
        let len = schar_inline_len(sc);
        out[..len].copy_from_slice(&bytes[..len]);
        len
    }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn schar_get_adv(out: *mut *mut u8, sc: u32) -> usize {
    let len = schar_len(sc);
    if len == 0 {
        return 0;
    }
    // SAFETY: Caller provides a writable `*out` buffer of at least `len` bytes.
    unsafe {
        let dst = core::slice::from_raw_parts_mut(*out, len);
        let written = schar_write_into(sc, dst);
        *out = (*out).add(written);
        written
    }
}
/// Returns the UTF-8 byte length of screen character `sc`.
pub fn schar_len(sc: u32) -> usize {
    if schar_high(sc) {
        super::retired::glyph_len(index(sc))
    } else {
        schar_inline_len(sc)
    }
}
pub fn schar_get_ascii(sc: u32) -> i8 {
    let b = sc.to_ne_bytes();
    if b[0] < 128 && b[1..] == [0, 0, 0] {
        b[0] as i8
    } else {
        0
    }
}
fn glyph_with_slice<T>(sc: u32, f: impl FnOnce(&[u8]) -> T) -> T {
    if schar_high(sc) {
        super::retired::glyph_with_bytes(index(sc), f)
    } else {
        let bytes = sc.to_ne_bytes();
        let len = schar_inline_len(sc);
        f(&bytes[..len])
    }
}
pub(crate) use crate::value::mbyte::with_width_table;

#[inline]
fn cluster_len_slice<const BOUNDED: bool>(bytes: &[u8], arabic: bool) -> usize {
    crate::grapheme::cluster_len_slice::<BOUNDED>(bytes, arabic, |a, b, state| {
        crate::utf8proc::grapheme_break_stateful(a, b, Some(state))
    })
}

pub(crate) fn slice_ptr2cells(bytes: &[u8], table: &crate::unicode::WidthTable<'_>) -> i32 {
    let Some(&first) = bytes.first() else {
        return 1;
    };
    if first < 128 {
        return 1;
    }
    let Some((len, c)) = crate::utf8::decode_bounded_slice(bytes) else {
        return 4;
    };
    if len == 1 || c <= 0 {
        return 4;
    }
    if c < 128 {
        return i32::from(table.chartab[c as usize] & 7);
    }
    let (cells, prop) =
        crate::unicode::cells_info_with::<true>(c, table, crate::utf8proc::unicode_property_bits);
    if cells == 1
        && table.emoji
        && prop & 8 != 0
        && crate::utf8::decode_with_length_slice(&bytes[len..]).1 == 0xfe0f
    {
        2
    } else {
        cells
    }
}

fn slice_ptr2cells_len(bytes: &[u8], table: &crate::unicode::WidthTable<'_>) -> i32 {
    let Some(&first) = bytes.first() else {
        return 1;
    };
    if first < 128 {
        return 1;
    }
    let Some((len, c)) = crate::utf8::decode_bounded_slice(bytes) else {
        return 1;
    };
    if len == 1 || c == 0 {
        return 4;
    }
    if c < 128 {
        return i32::from(table.chartab[c as usize] & 7);
    }
    let (cells, prop) =
        crate::unicode::cells_info_with::<true>(c, table, crate::utf8proc::unicode_property_bits);
    if cells == 1
        && table.emoji
        && prop & 8 != 0
        && crate::utf8::decode_bounded_slice(&bytes[len..]).is_some_and(|(_, next)| next == 0xfe0f)
    {
        2
    } else {
        cells
    }
}

pub(crate) fn string_cells_slice(
    mut bytes: &[u8],
    table: &crate::unicode::WidthTable<'_>,
    arabic: bool,
) -> i32 {
    let mut total = 0usize;
    while !bytes.is_empty() && bytes[0] != 0 {
        while bytes.len() >= 2 && bytes[0] > 0 && bytes[0] < 128 && bytes[1] < 128 {
            total = total.wrapping_add(1);
            bytes = &bytes[1..];
        }
        if bytes.is_empty() || bytes[0] == 0 {
            break;
        }
        let cells = if bytes[0] < 128 {
            1
        } else {
            slice_ptr2cells(bytes, table)
        };
        total = total.wrapping_add(cells as usize);
        let len = cluster_len_slice::<false>(bytes, arabic).max(1);
        bytes = &bytes[len..];
    }
    total as i32
}

fn slice_ptrlen2schar(bytes: &[u8], arabic: bool) -> u32 {
    if bytes.is_empty() || (bytes.len() == 1 && bytes[0] >= 0x80) {
        return 0;
    }
    let decoded = crate::utf8::decode_bounded_slice(bytes).unwrap_or((1, i32::from(bytes[0])));
    let code = decoded.1;
    let first = code >= 0x80 && !crate::utf8proc::grapheme_break(32, code);
    let max = 31 - usize::from(first);
    let cluster_bytes = if bytes.len() > max {
        &bytes[..cluster_len_slice::<true>(&bytes[..max], arabic)]
    } else {
        bytes
    };
    crate::render::store_first_slice(cluster_bytes, first, schar_from_slice)
}

fn trailing_cp_len(bytes: &[u8]) -> usize {
    let Some(&last) = bytes.last() else {
        return 0;
    };
    if last < 128 {
        return 1;
    }
    let offset = bytes.len() - 1;
    let max_back = offset.min(5);
    let mut back = 0usize;
    while bytes[offset - back] & 0xc0 == 0x80 {
        if back == max_back {
            return 1;
        }
        back += 1;
    }
    let end = crate::utf8::lead_length(bytes[offset - back]) as isize - back as isize;
    if end == 1 { back + 1 } else { 1 }
}

/// Returns the first Unicode codepoint encoded in `sc`.
pub fn schar_get_first_codepoint(sc: u32) -> i32 {
    glyph_with_slice(sc, |bytes| crate::utf8::decode_with_length_slice(bytes).1)
}
fn schar_get_first_two_codepoints(sc: u32) -> (i32, i32) {
    glyph_with_slice(sc, |bytes| {
        let (n, c0) = crate::utf8::decode_with_length_slice(bytes);
        let c1 = if c0 == 0 {
            0
        } else {
            crate::utf8::decode_with_length_slice(&bytes[n..]).1
        };
        (c0, c1)
    })
}
/// Encodes a single Unicode codepoint `c` as a screen character.
pub fn schar_from_char(c: i32) -> u32 {
    let c = sanitize_codepoint(c);
    let mut b = [0u8; 32];
    let len = crate::unicode::char2bytes_slice(c, &mut b);
    schar_from_slice(&b[..len])
}
/// Clears the glyph cache if it has exceeded the 2 MiB threshold.
pub fn schar_cache_clear_if_full() -> bool {
    if super::retired::glyph_bytes_count() > 1 << 21 {
        // SAFETY: Main-thread decoration and option globals are initialized.
        let invalid_chars = unsafe {
            crate::decoration::reovim_decor_check_invalid_glyphs();
            !crate::options::reovim_check_chars_options().is_null()
        };
        super::retired::glyph_clear();
        if invalid_chars {
            std::process::abort();
        }
        true
    } else {
        false
    }
}
/// Adjusts `(row, col)` by `view`'s offset and returns the target grid pointer.
pub(crate) fn grid_adjust_view(view: &View, row: &mut i32, col: &mut i32) -> *mut Grid {
    *row += view.row;
    *col += view.col;
    view.target
}

/// # Safety
/// Arguments retain the corresponding Native grid controller contract.
pub unsafe extern "C" fn grid_adjust(v: *mut View, row: *mut i32, col: *mut i32) -> *mut Grid {
    // SAFETY: Caller passes valid `View`, `row`, and `col` pointers.
    unsafe { grid_adjust_view(&*v, &mut *row, &mut *col) }
}
/// # Safety
/// Arguments retain the corresponding Native grid controller contract.
pub unsafe extern "C" fn grid_clear_line(g: *mut Grid, off: usize, width: i32, valid: bool) {
    if width <= 0 {
        return;
    }
    // SAFETY: Caller guarantees `g` is a live `Grid` and `off..off + width` is within its planes.
    if let Some(mut planes) = unsafe { borrow_grid_planes_mut(&mut *g) } {
        planes.clear_span(off, width as usize, valid);
    }
}

/// # Safety
/// Arguments retain the corresponding Native grid controller contract.
pub unsafe extern "C" fn grid_invalidate(g: *mut Grid) {
    // SAFETY: Caller guarantees `g` is a live `Grid` with allocated planes when non-null.
    if let Some(mut planes) = unsafe { borrow_grid_planes_mut(&mut *g) } {
        planes.invalidate_attrs();
    }
}
/// # Safety
/// Arguments retain the corresponding Native grid controller contract.
pub unsafe extern "C" fn grid_getchar(g: *mut Grid, row: i32, col: i32, attr: *mut i32) -> u32 {
    // SAFETY: Caller guarantees `g` is a live `Grid` and `attr` is writable if non-null.
    let (planes, attr_out) = unsafe { (borrow_grid_planes_ref(&*g), attr.as_mut()) };
    let Some((ch, a)) = planes.and_then(|p| p.read_cell(row, col)) else {
        return 0;
    };
    if let Some(slot) = attr_out {
        *slot = a;
    }
    ch
}

fn screengrid_line_start_grid(g: &mut Grid, row: i32, col: i32, debug_invalid: bool) {
    let (handle, rows, cols) = (g.handle, g.rows, g.cols);
    let g_ptr: *mut Grid = g;
    with_grid_line(|s| {
        s.start(g_ptr, handle, rows, cols, row, col);
        if debug_invalid {
            assert!(!s.linebuf_chars.is_empty());
            if let Some(mut lb) = s.planes_mut() {
                lb.poison_invalid();
            }
        }
    });
}

/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn screengrid_line_start(g: *mut Grid, row: i32, col: i32) {
    // SAFETY: Caller guarantees `g` is a live `Grid`.
    let (grid, debug) = unsafe { (&mut *g, reovim_base::editor_globals::RDB_FLAGS.get()) };
    let debug_invalid = reovim_base::editor_globals::full_screen() && (debug & RDB_INVALID) != 0;
    screengrid_line_start_grid(grid, row, col, debug_invalid);
}
/// The character and the attribute that column `col` of the grid line in work shows now.
pub fn grid_line_cell(col: i32) -> (u32, i32) {
    let (maxcol, coloff, grid, row) = with_grid_line(|s| (s.maxcol, s.coloff, s.grid, s.row));
    // SAFETY: The grid of the line in work was set by `screengrid_line_start` and outlives the line.
    let planes = unsafe { grid.as_ref().and_then(|grid| borrow_grid_planes_ref(grid)) };
    planes
        .filter(|_| col < maxcol)
        .and_then(|planes| planes.read_cell(row, col + coloff))
        .unwrap_or((ascii(b' '), 0))
}
/// Writes a single screen character and attribute into the active grid line buffer.
pub fn grid_line_put_schar(col: i32, sc: u32, attr: i32) {
    with_grid_line(|s| {
        assert!(!s.grid.is_null());
        if col < 0 || col >= s.maxcol {
            return;
        }
        if let Some(mut lb) = s.planes_mut() {
            lb.put_cell(col as usize, sc, attr);
        }
        s.record_write(col, col + 1);
    });
}
/// Fills `[start, end)` in the active grid line buffer with `sc` and `attr`.
pub fn grid_line_fill(start: i32, mut end: i32, sc: u32, attr: i32) -> i32 {
    with_grid_line(|s| {
        end = end.min(s.maxcol);
        if start >= end {
            return end;
        }
        if let Some(mut lb) = s.planes_mut() {
            lb.fill_range(start as usize, end as usize, sc, attr);
        }
        s.record_write(start, end);
        end
    })
}
/// Marks `[start, end)` in the active grid line buffer as cleared with `bg` and `clear` attributes.
pub fn grid_line_clear_end(start: i32, end: i32, bg: i32, clear: i32) {
    with_grid_line(|s| s.clear_end(start, end, bg, clear));
}
/// Moves the pending UI cursor to `(row, col)` on the active grid line's grid.
pub fn grid_line_cursor_goto(col: i32) {
    let (handle, row) = with_grid_line(|s| (s.grid_handle, s.row));
    crate::ui::reovim_ui_grid_cursor_goto(handle, row, col);
}
/// Mirrors the `[first, last)` active span of `linebuf_*` planes for right-to-left display.
pub(crate) fn linebuf_mirror_slices(first: &mut i32, last: &mut i32, clear: &mut i32, width: i32) {
    with_grid_line(|s| s.mirror_planes(*first, *last, width));
    let (new_first, new_last, new_clear) = mirrored_bounds(*first, *last, *clear, width);
    *first = new_first;
    *last = new_last;
    *clear = new_clear;
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn linebuf_mirror(
    first: *mut i32,
    last: *mut i32,
    clear: *mut i32,
    width: i32,
) {
    // SAFETY: Caller passes valid mutable `first`, `last`, and `clear` pointers within `width`.
    unsafe {
        linebuf_mirror_slices(&mut *first, &mut *last, &mut *clear, width);
    }
}
/// Mirrors the active grid line buffer for right-to-left display within `width`.
pub fn grid_line_mirror(width: i32) {
    with_grid_line(|s| {
        let Some((first, last, clear)) = s.prepare_mirror() else {
            return;
        };
        s.mirror_planes(first, last, width);
        let (new_first, new_last, new_clear) = mirrored_bounds(first, last, clear, width);
        s.finish_mirror(new_first, new_last, new_clear);
    });
}
fn init_allocated_planes(
    new_planes: &mut GridPlanesMut<'_>,
    old_planes: Option<&GridPlanesRef<'_>>,
    rows: i32,
    cols: i32,
    valid: bool,
) {
    let cols_usize = cols as usize;
    for row in 0..rows as usize {
        let dst = row * cols_usize;
        new_planes.line_offsets[row] = dst;
        new_planes.clear_span(dst, cols_usize, valid);
        if let Some(old) = old_planes
            && (row as i32) < old.rows
        {
            let len = old.cols.min(cols) as usize;
            let src = old.line_offsets[row];
            new_planes.copy_span_from(dst, old, src, len);
        }
    }
}

/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn grid_free(g: *mut Grid) {
    // SAFETY: Caller passes a valid mutable `Grid` whose planes were allocated by `grid_alloc`.
    unsafe {
        let grid = &mut *g;
        crate::allocation::reovim_xfree(grid.chars.cast());
        crate::allocation::reovim_xfree(grid.attrs.cast());
        crate::allocation::reovim_xfree(grid.vcols.cast());
        crate::allocation::reovim_xfree(grid.line_offset.cast());
        grid.chars = ptr::null_mut();
        grid.attrs = ptr::null_mut();
        grid.vcols = ptr::null_mut();
        grid.line_offset = ptr::null_mut();
    }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn grid_alloc(g: *mut Grid, rows: i32, cols: i32, copy: bool, valid: bool) {
    assert!(rows >= 0 && cols >= 0);
    let cells = rows as usize * cols as usize;
    // SAFETY: Caller passes a valid mutable `Grid`; new plane allocations match `rows * cols`.
    unsafe {
        let mut next = *g;
        next.chars = crate::allocation::reovim_xmalloc(cells * 4).cast();
        next.attrs = crate::allocation::reovim_xmalloc(cells * 4).cast();
        next.vcols = crate::allocation::reovim_xmalloc(cells * 4).cast();
        next.line_offset =
            crate::allocation::reovim_xmalloc(rows as usize * size_of::<usize>()).cast();
        next.rows = rows;
        next.cols = cols;
        let old_planes = if copy {
            borrow_grid_planes_ref(&*g)
        } else {
            None
        };
        if let Some(mut new_planes) = borrow_grid_planes_mut(&mut next) {
            init_allocated_planes(&mut new_planes, old_planes.as_ref(), rows, cols, valid);
        }
        grid_free(g);
        *g = next;
    }
    with_grid_line(|s| s.ensure_linebuf(cols as usize));
}
#[allow(clippy::too_many_arguments)]
fn scroll_lines(
    planes: &mut GridPlanesMut<'_>,
    handle: i32,
    cols: i32,
    throttled: bool,
    row: i32,
    count: i32,
    end: i32,
    col: i32,
    width: i32,
    insert: bool,
) {
    if count <= 0 {
        return;
    }
    for i in 0..count {
        if width != cols {
            planes.scroll_subwidth_step(SubwidthScrollSpec {
                row,
                end,
                count,
                step: i,
                col: col as usize,
                width: width as usize,
                insert,
            });
        } else {
            let temp = rotate_line_offsets_step(planes.line_offsets, row, end, count, i, insert);
            planes.clear_span(temp, cols as usize, false);
        }
    }
    if !throttled {
        crate::ui::retired::ui_call_grid_scroll(
            handle as i64,
            row as i64,
            end as i64,
            col as i64,
            (col + width) as i64,
            if insert { -count as i64 } else { count as i64 },
            0,
        );
    }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn grid_ins_lines(
    g: *mut Grid,
    row: i32,
    count: i32,
    end: i32,
    col: i32,
    width: i32,
) {
    // SAFETY: Caller passes a valid mutable `Grid` with allocated planes.
    let (handle, cols, throttled, planes) = unsafe {
        let grid = &mut *g;
        (
            grid.handle,
            grid.cols,
            grid.throttled,
            borrow_grid_planes_mut(grid),
        )
    };
    if let Some(mut planes) = planes {
        scroll_lines(
            &mut planes,
            handle,
            cols,
            throttled,
            row,
            count,
            end,
            col,
            width,
            true,
        );
    }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn grid_del_lines(
    g: *mut Grid,
    row: i32,
    count: i32,
    end: i32,
    col: i32,
    width: i32,
) {
    // SAFETY: Caller passes a valid mutable `Grid` with allocated planes.
    let (handle, cols, throttled, planes) = unsafe {
        let grid = &mut *g;
        (
            grid.handle,
            grid.cols,
            grid.throttled,
            borrow_grid_planes_mut(grid),
        )
    };
    if let Some(mut planes) = planes {
        scroll_lines(
            &mut planes,
            handle,
            cols,
            throttled,
            row,
            count,
            end,
            col,
            width,
            false,
        );
    }
}
use crate::highlight::core::hl_combine_attr_safe as combine;
fn combine_linebuf_bg(col: usize, end: usize, bg: i32) {
    let mut last_attr = 0i32;
    let mut last_combined = bg;
    let mut prev_attr = 0i32;
    let mut prev_combined = bg;
    let mut c = col;
    while c < end {
        let step = with_grid_line(|s| {
            let attrs = &mut s.linebuf_attrs;
            let attr = attrs[c];
            let mut next = c + 1;
            while next < end && attrs[next] == attr {
                next += 1;
            }
            if attr == last_attr {
                attrs[c..next].fill(last_combined);
                Ok(next)
            } else if attr == prev_attr {
                attrs[c..next].fill(prev_combined);
                Ok(next)
            } else {
                let cached = crate::highlight::core::cached_combination(bg, attr);
                if cached > 0 {
                    prev_attr = last_attr;
                    prev_combined = last_combined;
                    last_attr = attr;
                    last_combined = cached;
                    attrs[c..next].fill(cached);
                    Ok(next)
                } else {
                    Err((next, attr))
                }
            }
        });
        c = match step {
            Ok(next) => next,
            Err((next, attr)) => {
                let computed = combine(bg, attr);
                // A miss can allocate or reenter; reset older row cache entry defensively.
                prev_attr = 0;
                prev_combined = bg;
                if computed > 0 {
                    last_attr = attr;
                    last_combined = computed;
                } else {
                    last_attr = 0;
                    last_combined = bg;
                }
                with_grid_line(|s| s.linebuf_attrs[c..next].fill(computed));
                next
            }
        };
    }
}

#[allow(clippy::too_many_arguments)]
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn grid_put_linebuf(
    g: *mut Grid,
    row: i32,
    coloff: i32,
    mut col: i32,
    mut end: i32,
    mut clear: i32,
    bg: i32,
    clear_attr: i32,
    last_vcol: i32,
    flags: i32,
) {
    // SAFETY: Caller guarantees `g` is a live `Grid` with valid cell planes, `dirty_col` covers
    // `rows` if non-null, and `default_grid`/`rdb_flags` globals are initialized.
    let (rows, cols, throttled, planes_opt, dirty_cols, debug_flags, is_default_grid) = unsafe {
        let grid = &mut *g;
        let (rows, cols, throttled) = (grid.rows, grid.cols, grid.throttled);
        let dirty_cols = if grid.dirty_col.is_null() || rows <= 0 {
            None
        } else {
            Some(core::slice::from_raw_parts_mut(
                grid.dirty_col,
                rows as usize,
            ))
        };
        let is_default = ptr::eq(g, GridCtl.default());
        let debug_flags = reovim_base::editor_globals::RDB_FLAGS.get();
        (
            rows,
            cols,
            throttled,
            borrow_grid_planes_mut(grid),
            dirty_cols,
            debug_flags,
            is_default,
        )
    };
    // A row below the grid is not shown. Without a screen (`-l`, `-es`) 'lines' sets the layout
    // height but the grid keeps its size, so windows may legally reach past its last row.
    if row < 0 || row >= rows || coloff < 0 || coloff >= cols {
        return;
    }
    // A window can be wider than its grid: the frames of a tab page entered while starting up keep
    // the width of an earlier 'columns'. What does not fit in the grid row is not drawn.
    let room = cols - coloff;
    let (whole_end, whole_clear) = (end.min(cols), clear);
    col = col.min(room);
    end = end.min(room);
    clear = clear.min(room);
    let Some(mut planes) = planes_opt else {
        return;
    };
    let base = planes.line_offsets[row as usize];
    let invalid = !is_default_grid && planes.attrs[base] < 0 && col == 0;
    let off = base + coloff as usize;
    let max = base + cols as usize;
    if col > 0 && planes.chars.get(off + col as usize) == Some(&0) {
        let prev_attr = planes.attrs[off + col as usize - 1];
        with_grid_line(|s| {
            let idx = (col - 1) as usize;
            s.linebuf_chars[idx] = ascii(b'>');
            s.linebuf_attrs[idx] = prev_attr;
        });
        col -= 1;
    }
    let rightleft = flags & SLF_RIGHTLEFT != 0;
    if crate::value::mbyte::arabic_shaping() {
        // The form of the last letter that is shown depends on its neighbour that is not.
        let (first, last, _, _) = resolve_linebuf_ranges(col, whole_end, whole_clear, rightleft);
        with_grid_line(|s| {
            let last = (last as usize).min(s.linebuf_chars.len());
            if let Some(row) = s.linebuf_chars.get_mut(first as usize..last) {
                line_do_arabic_shape_slice(row);
            }
        });
    }
    let (new_col, new_end, clear_start, clear) = resolve_linebuf_ranges(col, end, clear, rightleft);
    col = new_col;
    end = new_end;
    if bg != 0 {
        combine_linebuf_bg(col as usize, end as usize, bg);
    }
    let force = reovim_base::editor_globals::exmode_active() || (debug_flags & RDB_NODELTA) != 0;
    let delta = with_grid_line(|s| {
        // SAFETY: `planes` slices cover `off..max` disjoint from `s.linebuf_*`, and `s.linebuf_*`
        // cover at least `end` elements (`0 <= col <= end <= max - off`).
        unsafe {
            super::reovim_grid_update(
                planes.chars[off..max].as_mut_ptr(),
                planes.attrs[off..max].as_mut_ptr(),
                planes.vcols[off..max].as_mut_ptr(),
                max - off,
                s.linebuf_chars.as_ptr(),
                s.linebuf_attrs.as_ptr(),
                s.linebuf_vcols.as_ptr(),
                col as usize,
                end as usize,
                force,
            )
        }
    });
    let combined_clear_attr = combine(bg, clear_attr);
    let plan = planes.finish_linebuf_row(LineBufRowParams {
        off,
        max,
        end,
        clear_start,
        clear,
        delta,
        clear_attr: combined_clear_attr,
        last_vcol,
        flags,
        throttled,
        nodelta: (debug_flags & RDB_NODELTA) != 0,
    });
    if plan.clear_end > plan.start_dirty
        && throttled
        && let Some(dc) = dirty_cols
    {
        dc[row as usize] = dc[row as usize].max(plan.clear_end);
    }
    let _ = planes;
    let wrap = (flags & SLF_WRAP) != 0;
    for (s, e, cl) in plan.ui_spans(throttled).into_iter().flatten() {
        // SAFETY: `g` is a live `Grid` whose planes have just been updated for `row`.
        unsafe {
            crate::ui::reovim_ui_line(
                g.cast(),
                row,
                invalid,
                coloff + s,
                coloff + e,
                coloff + cl,
                combined_clear_attr,
                wrap,
            );
        }
    }
}
/// Flushes the active grid line buffer into its target `ScreenGrid`.
pub fn grid_line_flush() {
    if let Some(flush) = with_grid_line(GridLineState::take_flush) {
        // SAFETY: `flush` came from an active `screengrid_line_start` session with valid bounds.
        unsafe {
            grid_put_linebuf(
                flush.grid,
                flush.row,
                flush.coloff,
                flush.first,
                flush.last,
                flush.clear_to,
                flush.bg_attr,
                flush.clear_attr,
                -1,
                flush.flags,
            );
        }
    }
}
/// Flushes the active grid line buffer if its row is within bounds, otherwise discards it.
pub fn grid_line_flush_if_valid_row() {
    let (row, rows) = with_grid_line(|s| (s.row, s.grid_rows));
    if row < 0 || row >= rows {
        let debug = reovim_base::editor_globals::RDB_FLAGS.get();
        if debug & RDB_INVALID != 0 {
            std::process::abort();
        } else {
            with_grid_line(|s| s.grid = ptr::null_mut());
            return;
        }
    }
    grid_line_flush();
}
struct GridClearRange {
    start_row: i32,
    end_row: i32,
    start_col: i32,
    end_col: i32,
}

fn grid_clear_grid(
    view: &View,
    target: &mut Grid,
    debug_invalid: bool,
    mut range: GridClearRange,
    attr: i32,
) {
    for row in range.start_row..range.end_row {
        let mut adj_row = row;
        let mut adj_col = 0;
        let _ = grid_adjust_view(view, &mut adj_row, &mut adj_col);
        screengrid_line_start_grid(target, adj_row, adj_col, debug_invalid);
        let (maxcol, cur_row, rows) = with_grid_line(|s| (s.maxcol, s.row, s.grid_rows));
        range.end_col = range.end_col.min(maxcol);
        if cur_row >= rows || range.start_col >= range.end_col {
            with_grid_line(|s| s.grid = ptr::null_mut());
            return;
        }
        grid_line_clear_end(range.start_col, range.end_col, attr, 0);
        grid_line_flush();
    }
}

/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn grid_clear(
    v: *mut View,
    start_row: i32,
    end_row: i32,
    start_col: i32,
    end_col: i32,
    attr: i32,
) {
    if start_row >= end_row {
        return;
    }
    // SAFETY: Caller guarantees `v` is a valid `GridView` with a live `target` `Grid`,
    // and `rdb_flags` is initialized on the main editor thread.
    let (view, target, debug) = unsafe {
        (
            &*v,
            &mut *(*v).target,
            reovim_base::editor_globals::RDB_FLAGS.get(),
        )
    };
    let debug_invalid = reovim_base::editor_globals::full_screen() && (debug & RDB_INVALID) != 0;
    grid_clear_grid(
        view,
        target,
        debug_invalid,
        GridClearRange {
            start_row,
            end_row,
            start_col,
            end_col,
        },
        attr,
    );
}
#[path = "abi.rs"]
pub mod abi;
/// Returns the display cell width of screen character `sc`.
pub fn schar_cells(sc: u32) -> i32 {
    if schar_get_ascii(sc) != 0 || sc == 0 {
        return 1;
    }
    glyph_with_slice(sc, |bytes| with_width_table(|w| slice_ptr2cells(bytes, w)))
}
/// Assigns a unique non-zero handle to `g` if it does not already have one.
pub(crate) fn grid_assign_handle_ref(g: &mut Grid) {
    if g.handle == 0 {
        g.handle = with_grid_line(GridLineState::next_handle);
    }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn grid_assign_handle(g: *mut Grid) {
    // SAFETY: Caller guarantees `g` is a valid writable `Grid` pointer.
    let grid = unsafe { &mut *g };
    grid_assign_handle_ref(grid);
}
pub(crate) fn grid_line_puts_slice(mut col: i32, bytes: &[u8], bounded: bool, attr: i32) -> i32 {
    let arabic = crate::value::mbyte::arabic_shaping();
    let start = col;
    with_grid_line(|s| {
        assert!(!s.grid.is_null());
        let (max, first, last) = (s.maxcol, s.first, s.last);
        let Some(mut lb) = s.planes_mut() else {
            return 0;
        };
        if col < max
            && !bytes.is_empty()
            && col > first
            && col < last
            && lb.chars[col as usize] == 0
        {
            lb.chars[(col - 1) as usize] = ascii(b'>');
        }
        let mut pos = 0usize;
        while col < max && pos < bytes.len() && bytes[pos] != 0 {
            let b = bytes[pos];
            // Fast path (`RS-005`): printable ASCII byte not followed by a UTF-8 continuation
            // or combining byte (`>= 0x80`) always forms a single-cell ASCII glyph.
            let next_is_ascii = pos + 1 >= bytes.len() || bytes[pos + 1] < 0x80;
            if (0x20..0x7f).contains(&b) && next_is_ascii {
                lb.put_cell(col as usize, ascii(b), attr);
                col += 1;
                pos += 1;
                continue;
            }
            let blen = if bounded {
                cluster_len_slice::<true>(&bytes[pos..], arabic)
            } else {
                cluster_len_slice::<false>(&bytes[pos..], arabic)
            };
            let cluster = &bytes[pos..pos + blen];
            let mut glyph = slice_ptrlen2schar(cluster, arabic);
            let mut cells = with_width_table(|w| slice_ptr2cells_len(cluster, w));
            if cells > 2 || glyph == 0 {
                cells = 1;
                glyph = schar_from_char(0xfffd);
            }
            if col + cells > max {
                glyph = ascii(b'>');
                cells = 1;
            }
            lb.put_cell(col as usize, glyph, attr);
            if cells == 2 {
                lb.put_cell((col + 1) as usize, 0, attr);
            }
            col += cells;
            pos += blen;
        }
        if col > start {
            s.record_write(start, col);
        }
        col - start
    })
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn grid_line_puts(col: i32, text: *const u8, len: i32, attr: i32) -> i32 {
    if len == 0 {
        return 0;
    }
    // SAFETY: Caller passes valid `text` bytes (for `len` bytes if `len > 0`, or NUL-terminated if `len < 0`).
    let bytes = unsafe {
        if len > 0 {
            let raw = core::slice::from_raw_parts(text, len as usize);
            let nul = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
            &raw[..nul]
        } else {
            core::ffi::CStr::from_ptr(text.cast()).to_bytes()
        }
    };
    grid_line_puts_slice(col, bytes, len >= 0, attr)
}
/// Performs in-place Arabic glyph shaping over a slice of line-buffer screen characters.
pub(crate) fn line_do_arabic_shape_slice(cells: &mut [u32]) {
    // Branch-free (vectorizable) prescan: an all-ASCII row has nothing to shape.
    if is_all_ascii_cells(cells) {
        return;
    }
    let Some(mut i) = cells.iter().position(|&c| {
        c >= 0x80
            && is_arabic_first_byte(if schar_high(c) {
                super::retired::glyph_first_byte(index(c))
            } else {
                c.to_ne_bytes()[0]
            })
    }) else {
        return;
    };
    let mut previous = 0;
    let (mut c0, mut c1) = schar_get_first_two_codepoints(cells[i]);
    while i < cells.len() {
        let (next, next1) = schar_get_first_two_codepoints(cells.get(i + 1).copied().unwrap_or(0));
        if c0 & 0xff00 == 0x0600 {
            let mut new1 = c1;
            // SAFETY: Arabic shaping tables are initialized on the main editor thread.
            let new0 =
                unsafe { crate::regex::reovim_arabic_shape(c0, &mut new1, next, next1, previous) };
            if new0 != c0 || new1 != c1 {
                let mut old = [0u8; 32];
                let old_len = schar_write_into(cells[i], &mut old);
                let mut out = [0u8; 32];
                let mut n = crate::unicode::char2bytes_slice(new0, &mut out);
                if new1 != 0 {
                    n += crate::unicode::char2bytes_slice(new1, &mut out[n..]);
                }
                let off = (crate::text_unicode::reovim_text_charlen(c0)
                    + if c1 != 0 {
                        crate::text_unicode::reovim_text_charlen(c1)
                    } else {
                        0
                    }) as usize;
                let mut rest = old_len.saturating_sub(off);
                if rest + n + 1 > 32 {
                    rest -= trailing_cp_len(&old[off..off + rest]);
                }
                out[n..n + rest].copy_from_slice(&old[off..off + rest]);
                cells[i] = schar_from_slice(&out[..n + rest]);
            }
        }
        previous = c0;
        c0 = next;
        c1 = next1;
        i += 1;
    }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn line_do_arabic_shape(buf: *mut u32, cols: i32) {
    if cols <= 0 {
        return;
    }
    // SAFETY: Caller passes `cols` mutable linebuf cells starting at `buf`.
    let cells = unsafe { core::slice::from_raw_parts_mut(buf, cols as usize) };
    line_do_arabic_shape_slice(cells);
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn win_grid_alloc(w: *mut c_void) {
    // SAFETY: `w` is a valid non-null `win_T` pointer with live grid/view fields.
    let mut live_win = unsafe { WindowRef::from_raw_unchecked(w).as_live_mut() };
    let rows = live_win.read(win_fields::OUTER_HEIGHT);
    let cols = live_win.read(win_fields::OUTER_WIDTH);
    let floating = live_win.as_ref().is_floating();
    let want = crate::ui::reovim_ui_has(6) || floating;
    let height = live_win.as_ref().view_height();
    if height > live_win.read(WIN_LINES_SIZE) {
        live_win.write(win_fields::LINES_VALID, 0);
        // SAFETY: `live_win` owns the `w_lines` allocation; reallocating for `height + 1` lines.
        unsafe {
            crate::allocation::reovim_xfree(live_win.read(win_fields::LINES));
            live_win.write(
                win_fields::LINES,
                crate::allocation::reovim_xcalloc(height as usize + 1, LINE_SIZE),
            );
        }
        live_win.write(WIN_LINES_SIZE, height);
    }
    let v_ptr = live_win.field_ptr(WIN_GRIDVIEW);
    let g_ptr = live_win.field_ptr(WIN_GRID);
    let has_border = live_win.read(WIN_CONFIG_BORDER);
    let row_off = live_win.read(win_fields::ROW_OFFSET);
    let col_off = live_win.read(win_fields::COL_OFFSET);
    let win_row = live_win.as_ref().row();
    let win_col = live_win.as_ref().col();

    // SAFETY: `v_ptr` and `g_ptr` point to `w`'s distinct inline `w_grid_view` and `w_grid` fields.
    let (resized, set_border_redraw, grid_handle, grid_cols, grid_rows) = unsafe {
        let v = &mut *v_ptr;
        let g = &mut *g_ptr;
        let has = !g.chars.is_null();
        let mut resized = false;
        let mut set_border_redraw = false;
        if want && (!has || g.rows != rows || g.cols != cols) {
            grid_alloc(g, rows, cols, g.valid, false);
            g.valid = true;
            if floating && has_border {
                set_border_redraw = true;
            }
            resized = true;
        } else if !want && has {
            grid_free(g);
            g.valid = false;
            resized = true;
        } else if want && has && !g.valid {
            grid_invalidate(g);
            g.valid = true;
        }
        if want {
            v.target = g;
            v.row = row_off;
            v.col = col_off;
        } else {
            v.target = GridCtl.default();
            v.row = win_row + row_off;
            v.col = win_col + col_off;
        }
        (resized, set_border_redraw, g.handle, g.cols, g.rows)
    };
    if set_border_redraw {
        live_win.write(win_fields::BORDER_REDRAW, true);
    }
    if (reovim_base::editor_globals::resizing_screen() || resized) && want {
        crate::ui::retired::ui_call_grid_resize(
            grid_handle as i64,
            grid_cols as i64,
            grid_rows as i64,
        );
        crate::ui::reovim_ui_check_cursor_grid(grid_handle);
    }
}
/// Looks up the window pointer owning grid handle `handle`, or null if none.
pub fn get_win_by_grid_handle(handle: i32) -> *mut c_void {
    crate::value::window::host::windows_live_iter()
        .find(|w| w.read(win_fields::GRID_HANDLE) == handle)
        .map_or(ptr::null_mut(), reovim_base::typed_refs::LiveWindow::as_ptr)
}
/// Frees all grid buffers and glyph caches during shutdown.
pub fn grid_free_all_mem() {
    // SAFETY: Main-thread shutdown frees process-owned grid buffers.
    unsafe {
        grid_free(GridCtl.default());
        let msg_grid = GridCtl.message_grid();
        grid_free(msg_grid);
        crate::allocation::reovim_xfree((*msg_grid).dirty_col.cast());
        (*msg_grid).dirty_col = ptr::null_mut();
    }
    with_grid_line(GridLineState::reset_linebuf);
    super::retired::glyph_destroy();
}
fn get_bordertext_col(total: i32, width: i32, align: i32) -> i32 {
    match align {
        0 => 1,
        1 => ((total - width) / 2 + 1).max(1),
        2 => (total - width + 1).max(1),
        _ => unreachable!(),
    }
}
fn decode_border_chars(raw_chars: &[[u8; 32]; 8]) -> [u32; 8] {
    let mut chars = [0; 8];
    for (sc, raw) in chars.iter_mut().zip(raw_chars) {
        let nul = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
        *sc = schar_from_slice(&raw[..nul]);
    }
    chars
}
/// Text and attribute of every chunk of a float title/footer.
fn collect_virt_chunks(
    text: &crate::decoration::NativeVec<crate::decoration::VirtChunk>,
) -> Vec<(&[u8], i32)> {
    let mut i = 0;
    let mut chunks = Vec::with_capacity(text.size);
    while i < text.size {
        let mut attr = -1;
        let Some(chunk) = crate::decoration::next_virt_chunk(text, &mut i, &mut attr) else {
            break;
        };
        chunks.push((chunk.to_bytes(), attr));
    }
    chunks
}
struct BorderTextParams<'a> {
    col: i32,
    default_hl: i32,
    overflow: i32,
    arabic: bool,
    table: &'a crate::unicode::WidthTable<'a>,
}
fn grid_draw_bordertext(
    chunks: &[(&[u8], i32)],
    params: BorderTextParams<'_>,
    mut apply_winblend: impl FnMut(i32) -> i32,
    mut put_str: impl FnMut(i32, &[u8], i32) -> i32,
) {
    let mut col = params.col;
    let mut overflow = params.overflow;
    if overflow > 0 {
        let attr = apply_winblend(params.default_hl);
        put_str(1, b"<", attr);
        col += 1;
        overflow += 1;
    }
    for &(mut bytes, mut attr) in chunks {
        if attr == -1 {
            attr = params.default_hl;
        }
        if overflow > 0 {
            let cells = string_cells_slice(bytes, params.table, params.arabic);
            if overflow >= cells {
                overflow -= cells;
                continue;
            }
            while !bytes.is_empty() && overflow > 0 {
                overflow -= slice_ptr2cells(bytes, params.table);
                let step = cluster_len_slice::<false>(bytes, params.arabic).max(1);
                bytes = &bytes[step..];
            }
        }
        attr = apply_winblend(attr);
        col += put_str(col, bytes, attr);
    }
}
struct BorderDrawContext<'a> {
    cfg: &'a crate::value::abi_types::Config,
    adj: [i32; 4],
    debug_invalid: bool,
    title_chunks: &'a [(&'a [u8], i32)],
    footer_chunks: &'a [(&'a [u8], i32)],
    default_hls: [i32; 2],
}
fn grid_draw_border_safe(
    grid: &mut Grid,
    ctx: BorderDrawContext<'_>,
    mut apply_winblend: impl FnMut(i32) -> i32,
) {
    let cfg = ctx.cfg;
    let a = ctx.adj;
    let attrs = &cfg.border_attr;
    let chars = decode_border_chars(&cfg.border_chars);
    let (rows, cols) = border_inner_dims(grid.rows, grid.cols, a);
    let mut draw_text = |chunks: &[(&[u8], i32)], width: i32, pos: i32, default_hl: i32| {
        let col = get_bordertext_col(cols, width, pos);
        let arabic = crate::value::mbyte::arabic_shaping();
        with_width_table(|table| {
            grid_draw_bordertext(
                chunks,
                BorderTextParams {
                    col,
                    default_hl,
                    overflow: width - cols,
                    arabic,
                    table,
                },
                &mut apply_winblend,
                |c, bytes, attr| grid_line_puts_slice(c, bytes, false, attr),
            );
        });
    };
    if a[0] != 0 {
        screengrid_line_start_grid(grid, 0, 0, ctx.debug_invalid);
        if a[3] != 0 {
            grid_line_put_schar(0, chars[0], attrs[0]);
        }
        for i in 0..cols {
            grid_line_put_schar(i + a[3], chars[1], attrs[1]);
        }
        if cfg.title {
            draw_text(
                ctx.title_chunks,
                cfg.title_width,
                cfg.title_pos,
                ctx.default_hls[0],
            );
        }
        if a[1] != 0 {
            grid_line_put_schar(cols + a[3], chars[2], attrs[2]);
        }
        grid_line_flush();
    }
    for i in 0..rows {
        if a[3] != 0 {
            screengrid_line_start_grid(grid, i + a[0], 0, ctx.debug_invalid);
            grid_line_put_schar(0, chars[7], attrs[7]);
            grid_line_flush();
        }
        if a[1] != 0 {
            let ic = right_border_char_index(i, a[0], chars[2]);
            screengrid_line_start_grid(grid, i + a[0], 0, ctx.debug_invalid);
            grid_line_put_schar(cols + a[3], chars[ic], attrs[ic]);
            grid_line_flush();
        }
    }
    if a[2] != 0 {
        screengrid_line_start_grid(grid, rows + a[0], 0, ctx.debug_invalid);
        if a[3] != 0 {
            grid_line_put_schar(0, chars[6], attrs[6]);
        }
        for i in 0..cols {
            let ic = bottom_border_char_index(i, a[3], chars[6]);
            grid_line_put_schar(i + a[3], chars[ic], attrs[ic]);
        }
        if cfg.footer {
            draw_text(
                ctx.footer_chunks,
                cfg.footer_width,
                cfg.footer_pos,
                ctx.default_hls[1],
            );
        }
        if a[1] != 0 {
            grid_line_put_schar(cols + a[3], chars[4], attrs[4]);
        }
        grid_line_flush();
    }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn grid_draw_border(
    g: *mut Grid,
    config: *mut c_void,
    adj: *mut i32,
    winbl: i32,
    hl: *mut i32,
) {
    // SAFETY: Caller passes valid `Grid`, `Config`, optional `adj` (4 ints), optional `hl` table,
    // and initialized `hl_attr_active`/`rdb_flags` globals on the main editor thread.
    let (grid, cfg, adj_arr, default_hls, debug_invalid, title_chunks, footer_chunks) = unsafe {
        let grid = &mut *g;
        let cfg = &*config.cast::<crate::value::abi_types::Config>();
        let adj_arr = if adj.is_null() {
            [1; 4]
        } else {
            let s = core::slice::from_raw_parts(adj, 4);
            [s[0], s[1], s[2], s[3]]
        };
        let hl_tbl = if hl.is_null() {
            *GridCtl.default_hl()
        } else {
            hl
        };
        let default_hls = [
            if cfg.title {
                *hl_tbl.add(BORDER_HL[0])
            } else {
                0
            },
            if cfg.footer {
                *hl_tbl.add(BORDER_HL[1])
            } else {
                0
            },
        ];
        let debug_invalid = reovim_base::editor_globals::full_screen()
            && reovim_base::editor_globals::RDB_FLAGS.intersects(RDB_INVALID);
        let title_chunks = if cfg.title {
            collect_virt_chunks(&cfg.title_chunks)
        } else {
            Vec::new()
        };
        let footer_chunks = if cfg.footer {
            collect_virt_chunks(&cfg.footer_chunks)
        } else {
            Vec::new()
        };
        (
            grid,
            cfg,
            adj_arr,
            default_hls,
            debug_invalid,
            title_chunks,
            footer_chunks,
        )
    };
    grid_draw_border_safe(
        grid,
        BorderDrawContext {
            cfg,
            adj: adj_arr,
            debug_invalid,
            title_chunks: &title_chunks,
            footer_chunks: &footer_chunks,
            default_hls,
        },
        |attr| crate::highlight::core::hl_apply_winblend_safe(winbl, attr),
    );
}

/// Borrowed API text uses the same glyph owner and composing policy as Native screen characters.
///
/// # Safety
/// Text is NUL terminated, `firstc` is writable and the Native glyph/Unicode owners remain live.
pub unsafe fn api_schar<T>(p: *const u8, firstc: *mut i32, _host: *const T) -> u32 {
    // SAFETY: caller guarantees `p` is NUL-terminated, `firstc` is writable, and `host` is live.
    unsafe {
        if *p < 0x80 && (*p == 0 || *p.add(1) < 0x80) {
            *firstc = i32::from(*p);
            return u32::from(*p);
        }
        let breaks = crate::grapheme::utf8proc_grapheme_break_stateful;
        let arabic = crate::value::mbyte::arabic_shaping();
        crate::render::ptr2schar(
            p,
            firstc,
            |c| c >= 128 && !crate::utf8proc::grapheme_break(32, c),
            |a, b, state| crate::grapheme::composes(a, b, state, breaks, arabic),
            |p, n| schar_from_buf(p, n),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rs_005_grid_line_puts_has_ascii_fast_path() {
        let src = include_str!("controller.rs")
            .split("mod tests {")
            .next()
            .unwrap();
        assert!(
            src.contains("next_is_ascii"),
            "RS-005: grid_line_puts must fast-path printable ASCII runs before grapheme clustering"
        );
    }

    #[test]
    fn schar_inline_pack_len_and_high_encoding() {
        let sc = schar_pack_inline(b"ab");
        assert_eq!(schar_inline_len(sc), 2);
        assert_eq!(schar_inline_len(schar_pack_inline(b"abcd")), 4);
        assert_eq!(schar_inline_len(0), 0);
        let hi = schar_encode_high(42);
        assert!(schar_high(hi));
        assert_eq!(index(hi), 42);
        assert!(is_arabic_first_byte(0xd8));
        assert!(is_arabic_first_byte(0xd9));
        assert!(!is_arabic_first_byte(b'A'));
        assert_eq!(sanitize_codepoint(0x1fffff), 0x1fffff);
        assert_eq!(sanitize_codepoint(0x200000), 0xfffd);
        assert!(is_all_ascii_cells(&[0x20, 0x41, 0x7f]));
        assert!(!is_all_ascii_cells(&[0x20, 0x80]));
    }

    #[test]
    fn mirror_chars_preserves_wide_character_pairs() {
        // Cell 0..2 is a wide char (codepoint 100, trailing 0), cell 2 is 'a', cell 3 is 'b'.
        let mut chars = [100, 0, b'a' as u32, b'b' as u32];
        let mut scratch = [0u32; 4];
        mirror_chars_in_place(&mut chars, &mut scratch, 0, 4, 4);
        assert_eq!(chars, [b'b' as u32, b'a' as u32, 100, 0]);

        let mut attrs = [1, 2, 3, 4];
        let mut scratch_i = [0i32; 4];
        mirror_i32_in_place(&mut attrs, &mut scratch_i, 0, 4, 4);
        assert_eq!(attrs, [4, 3, 2, 1]);
        assert_eq!(mirrored_bounds(1, 4, 6, 10), (4, 6, 9));
    }

    #[test]
    fn rotate_line_offsets_step_insert_and_delete() {
        let mut offsets = [0, 10, 20, 30, 40];
        let freed = rotate_line_offsets_step(&mut offsets, 1, 4, 1, 0, false);
        assert_eq!(freed, 10);
        assert_eq!(offsets, [0, 20, 30, 10, 40]);

        let mut offsets2 = [0, 10, 20, 30, 40];
        let freed2 = rotate_line_offsets_step(&mut offsets2, 1, 4, 1, 0, true);
        assert_eq!(freed2, 30);
        assert_eq!(offsets2, [0, 30, 10, 20, 40]);
    }

    #[test]
    fn plan_dirty_flush_handles_ltr_and_rtl() {
        assert_eq!(resolve_linebuf_ranges(2, 6, 10, false), (2, 6, 6, 10));
        assert_eq!(resolve_linebuf_ranges(2, 6, 10, true), (6, 10, 2, 6));
        let plan = plan_dirty_flush(10, 15, 2, 5, 15, true, false);
        assert_eq!(plan.pre_clear, Some((2, 5)));
        assert_eq!(plan.start_dirty, 10);
        assert_eq!(plan.clear_end, 15);

        let merged = plan_dirty_flush(10, 15, 6, 9, 15, true, false);
        assert_eq!(merged.pre_clear, None);
        assert_eq!(merged.start_dirty, 6);
        assert_eq!(merged.clear_end, 15);
    }

    #[test]
    fn border_geometry_and_alignment() {
        assert_eq!(get_bordertext_col(20, 6, 0), 1);
        assert_eq!(get_bordertext_col(20, 6, 1), 8);
        assert_eq!(get_bordertext_col(20, 6, 2), 15);
        assert_eq!(get_bordertext_col(4, 10, 1), 1);
        assert_eq!(border_inner_dims(10, 20, [1, 1, 1, 1]), (8, 18));
        assert_eq!(right_border_char_index(0, 0, 1), 2);
        assert_eq!(right_border_char_index(0, 1, 1), 3);
        assert_eq!(bottom_border_char_index(0, 0, 1), 6);
        assert_eq!(bottom_border_char_index(1, 0, 1), 5);
    }

    #[test]
    fn grid_line_state_lifecycle_mirror_and_handle_allocation() {
        let mut state = GridLineState::new();
        assert_eq!(state.next_handle(), 2);
        assert_eq!(state.next_handle(), 3);

        state.ensure_linebuf(80);
        let fake_grid = core::ptr::dangling_mut::<Grid>();
        state.start(fake_grid, 2, 24, 40, 3, 5);
        assert_eq!(state.maxcol, 35);
        assert_eq!(state.first, 80);

        state.record_write(4, 10);
        state.record_write(2, 6);
        assert_eq!((state.first, state.last), (2, 10));

        state.clear_end(1, 20, 7, 9);
        assert_eq!((state.first, state.last, state.clear_to), (1, 1, 20));

        assert_eq!(state.prepare_mirror(), Some((1, 1, 20)));
        state.finish_mirror(0, 19, 19);
        assert_eq!(state.flags & SLF_RIGHTLEFT, SLF_RIGHTLEFT);

        let flushed = state.take_flush().expect("dirty line flushes");
        assert!(state.grid.is_null());
        assert_eq!(flushed.row, 3);
        assert_eq!(flushed.coloff, 5);
        assert_eq!((flushed.first, flushed.last, flushed.clear_to), (0, 19, 19));
        assert_eq!((flushed.bg_attr, flushed.clear_attr), (7, 9));

        // Clean line with no writes produces no flush.
        state.start(fake_grid, 2, 24, 40, 4, 0);
        assert!(state.take_flush().is_none());
        assert!(state.grid.is_null());

        // What a window wider than the grid clears or mirrors past the last column is cut off.
        state.start(fake_grid, 2, 24, 40, 4, 5);
        state.clear_end(1, 75, 0, 0);
        // Mirroring needs the whole width: the columns past the edge are at the other end then.
        assert_eq!(state.prepare_mirror(), Some((1, 1, 75)));
        state.finish_mirror(10, 40, 80);
        let flushed = state.take_flush().expect("dirty line flushes");
        assert_eq!(
            (flushed.first, flushed.last, flushed.clear_to),
            (10, 35, 35)
        );
    }

    #[test]
    fn grid_planes_and_linebuf_planes_clear_copy_read_and_scroll() {
        let mut chars = [0u32; 12];
        let mut attrs = [5i32; 12];
        let mut vcols = [7i32; 12];
        let mut offsets = [0usize, 4, 8];

        // Fill each row with distinct values.
        for r in 0..3 {
            for c in 0..4 {
                chars[r * 4 + c] = (b'A' + (r * 4 + c) as u8) as u32;
                attrs[r * 4 + c] = (r * 10 + c) as i32;
                vcols[r * 4 + c] = c as i32;
            }
        }

        // Scroll middle 2 columns up by 1 row (delete mode).
        {
            let mut planes = GridPlanesMut {
                chars: &mut chars,
                attrs: &mut attrs,
                vcols: &mut vcols,
                line_offsets: &mut offsets,
            };
            planes.scroll_subwidth_step(SubwidthScrollSpec {
                row: 0,
                end: 3,
                count: 1,
                step: 0,
                col: 1,
                width: 2,
                insert: false,
            });
        }
        // Row 0 cols 1..3 got Row 1's 'F','G'; Row 1 got Row 2's 'J','K'; Row 2 cleared to spaces.
        assert_eq!(chars[1], b'F' as u32);
        assert_eq!(chars[2], b'G' as u32);
        assert_eq!(chars[5], b'J' as u32);
        assert_eq!(chars[6], b'K' as u32);
        assert_eq!(chars[9], ascii(b' '));
        assert_eq!(attrs[9], -1);
        assert_eq!(vcols[9], -1);
        // Untouched border columns remain intact.
        assert_eq!(chars[0], b'A' as u32);
        assert_eq!(chars[3], b'D' as u32);

        // Full-width scroll via safe `scroll_lines` (throttled=true skips UI calls).
        // Read cells via GridPlanesRef and copy into a destination grid.
        let src_ref = GridPlanesRef::from_slices(&chars, &attrs, &vcols, &offsets, 3, 4);
        assert_eq!(src_ref.read_cell(1, 0), Some((b'E' as u32, 10)));
        assert_eq!(src_ref.read_cell(3, 0), None);
        assert_eq!(src_ref.read_cell(-1, 0), None);

        let mut dst_chars = [0u32; 4];
        let mut dst_attrs = [0i32; 4];
        let mut dst_vcols = [0i32; 4];
        let mut dst_offsets = [0usize];
        {
            let mut dst = GridPlanesMut {
                chars: &mut dst_chars,
                attrs: &mut dst_attrs,
                vcols: &mut dst_vcols,
                line_offsets: &mut dst_offsets,
            };
            dst.clear_span(0, 4, true);
            assert_eq!(dst.attrs, [0; 4]);
            assert_eq!(dst.vcols, [-1; 4]);
            dst.copy_span_from(1, &src_ref, 5, 2);
            assert_eq!(dst.chars[1], b'J' as u32);
            assert_eq!(dst.chars[2], b'K' as u32);
            dst.invalidate_attrs();
            assert_eq!(dst.attrs, [-1; 4]);
        }

        // LineBufPlanesMut operations.
        let mut lb_c = [0u32; 4];
        let mut lb_a = [0i32; 4];
        let mut lb_v = [0i32; 4];
        let mut lb = LineBufPlanesMut {
            chars: &mut lb_c,
            attrs: &mut lb_a,
            vcols: &mut lb_v,
        };
        lb.poison_invalid();
        assert_eq!(lb.chars, [u32::MAX; 4]);
        assert_eq!(lb.attrs, [-1; 4]);
        lb.fill_range(1, 3, ascii(b'x'), 42);
        assert_eq!(lb.chars[1..3], [ascii(b'x'), ascii(b'x')]);
        assert_eq!(lb.attrs[1..3], [42, 42]);
        assert_eq!(lb.vcols[1..3], [-1, -1]);
        lb.put_cell(0, ascii(b'z'), 7);
        assert_eq!(
            (lb.chars[0], lb.attrs[0], lb.vcols[0]),
            (ascii(b'z'), 7, -1)
        );

        let mut scratch_u = [0u32; 4];
        let mut scratch_i = [0i32; 4];
        lb.chars
            .copy_from_slice(&[ascii(b'a'), ascii(b'b'), ascii(b'c'), ascii(b' ')]);
        lb.attrs.copy_from_slice(&[1, 2, 3, 0]);
        lb.vcols.copy_from_slice(&[10, 11, 12, -1]);
        lb.mirror_span(&mut scratch_u, &mut scratch_i, 0, 3, 4);
        assert_eq!(lb.chars[1..4], [ascii(b'c'), ascii(b'b'), ascii(b'a')]);
        assert_eq!(lb.attrs[1..4], [3, 2, 1]);
        assert_eq!(lb.vcols[1..4], [12, 11, 10]);
        assert_eq!(mirrored_bounds(0, 3, 4, 4), (0, 1, 4));
        assert_eq!(mirrored_bounds(0, 2, 1, 1), (0, 0, 1));
    }

    #[test]
    fn an_ascii_run_ends_before_what_needs_a_look() {
        let run = |text: &[u8], from, room, blanks: &core::ops::Range<usize>| {
            let (mut chars, mut attrs, mut vcols) = ([0; 9], [0; 9], [0; 9]);
            let mut row = LineBufPlanesMut {
                chars: &mut chars,
                attrs: &mut attrs,
                vcols: &mut vcols,
            };
            let run = AsciiRun {
                line: text,
                from,
                blanks: blanks.clone(),
            };
            let count = row.draw_ascii(1, room, &run, 5, 40);
            let drawn: Vec<u8> = chars[1..=count]
                .iter()
                .map(|c| c.to_ne_bytes()[0])
                .collect();
            assert_eq!(drawn, text[from..from + count]);
            assert!(chars[count + 1..].iter().all(|&c| c == 0));
            assert!(attrs[1..=count].iter().all(|&a| a == 5));
            assert!(attrs[count + 1..].iter().all(|&a| a == 0));
            assert!((40..).zip(&vcols[1..=count]).all(|(v, &shown)| v == shown));
            count
        };
        let all = 0..usize::MAX;
        assert_eq!(run(b"ab c\0", 0, 8, &all), 4);
        assert_eq!(run(b"ab c\0", 1, 2, &all), 2);
        assert_eq!(run(b"ab\tc\0", 0, 8, &all), 2);
        assert_eq!(run(b"\0", 0, 8, &all), 0);
        // The base of a composing character is not drawn without it.
        assert_eq!(run("abe\u{301}\0".as_bytes(), 0, 8, &all), 2);
        // Leading and trailing spaces that 'listchars' shows otherwise.
        assert_eq!(run(b" a b  \0", 0, 8, &(1..4)), 0);
        assert_eq!(run(b" a b  \0", 1, 8, &(1..4)), 3);
        assert_eq!(run(b"a b\0", 0, 8, &(0..0)), 1);
    }

    #[test]
    fn a_cell_past_the_end_of_the_row_is_not_drawn() {
        let (mut chars, mut attrs, mut vcols) = (vec![9; 3], vec![9; 3], vec![9; 3]);
        let mut row = LineBufPlanesMut {
            chars: &mut chars,
            attrs: &mut attrs,
            vcols: &mut vcols,
        };
        // Both halves of a double-width character that starts in the last column.
        row.draw(2, 65, 1, 7);
        row.draw(3, 0, 1, 8);
        row.recolor(3, 2, 8);
        row.recolor(0, 4, 5);
        assert_eq!(chars, [9, 9, 65]);
        assert_eq!(attrs, [4, 9, 1]);
        assert_eq!(vcols, [5, 9, 7]);
    }

    #[test]
    fn schar_safe_slice_roundtrip_and_codepoint_decoding() {
        let ascii_sc = schar_from_char(b'A' as i32);
        assert_eq!(schar_len(ascii_sc), 1);
        assert_eq!(schar_get_first_codepoint(ascii_sc), b'A' as i32);
        assert_eq!(schar_get_first_two_codepoints(ascii_sc), (b'A' as i32, 0));

        let mut out = [0u8; 32];
        let written = schar_write_into(ascii_sc, &mut out);
        assert_eq!(&out[..written], b"A");

        // Multi-codepoint cluster (>4 bytes) uses glyph cache cleanly in Safe Rust.
        let cluster = "e\u{0301}\u{0302}".as_bytes();
        let hi_sc = schar_from_slice(cluster);
        assert!(schar_high(hi_sc));
        assert_eq!(schar_len(hi_sc), cluster.len());
        assert_eq!(schar_get_first_codepoint(hi_sc), b'e' as i32);
        assert_eq!(schar_get_first_two_codepoints(hi_sc), (b'e' as i32, 0x0301));
        let written_hi = schar_write_into(hi_sc, &mut out);
        assert_eq!(&out[..written_hi], cluster);
    }

    #[test]
    fn safe_slice_width_cluster_and_trailing_cp_helpers() {
        assert_eq!(trailing_cp_len(b""), 0);
        assert_eq!(trailing_cp_len(b"abc"), 1);
        assert_eq!(trailing_cp_len("a\u{00e9}".as_bytes()), 2);
        assert_eq!(trailing_cp_len("a\u{1f600}".as_bytes()), 4);
        assert_eq!(trailing_cp_len(&[0x80]), 1);

        let mut chartab = [0u8; 256];
        chartab[0x20..0x7f].fill(0x10);
        chartab[0xa0..=0xff].fill(0x10);
        let table = crate::unicode::WidthTable {
            chartab: &chartab,
            intervals: &[],
            ambiguous: false,
            emoji: true,
        };
        assert_eq!(slice_ptr2cells(b"A", &table), 1);
        assert_eq!(slice_ptr2cells("界".as_bytes(), &table), 2);
        assert_eq!(slice_ptr2cells(&[0xfe], &table), 4);
        assert_eq!(string_cells_slice("a界b".as_bytes(), &table, false), 4);
        assert_eq!(slice_ptr2cells_len("界".as_bytes(), &table), 2);
        assert_eq!(slice_ptr2cells_len(&[0xe4], &table), 1);

        let lam_alef = "\u{0644}\u{0627}".as_bytes();
        assert_eq!(cluster_len_slice::<true>(lam_alef, false), 2);
        assert_eq!(cluster_len_slice::<true>(lam_alef, true), 4);
    }

    #[test]
    fn safe_init_allocated_planes_and_finish_linebuf_row() {
        let mut old_chars = [b'A' as u32, b'B' as u32, b'C' as u32, b'D' as u32];
        let mut old_attrs = [1, 2, 3, 4];
        let old_vcols = [10, 11, 12, 13];
        let old_offsets = [0, 2];
        let old_ref =
            GridPlanesRef::from_slices(&old_chars, &old_attrs, &old_vcols, &old_offsets, 2, 2);

        let mut new_chars = [0u32; 9];
        let mut new_attrs = [0i32; 9];
        let mut new_vcols = [0i32; 9];
        let mut new_offsets = [0usize; 3];
        let mut new_planes = GridPlanesMut {
            chars: &mut new_chars,
            attrs: &mut new_attrs,
            vcols: &mut new_vcols,
            line_offsets: &mut new_offsets,
        };
        init_allocated_planes(&mut new_planes, Some(&old_ref), 3, 3, true);
        assert_eq!(new_planes.line_offsets, &[0, 3, 6]);
        assert_eq!(
            &new_planes.chars[0..3],
            &[b'A' as u32, b'B' as u32, ascii(b' ')]
        );
        assert_eq!(
            &new_planes.chars[3..6],
            &[b'C' as u32, b'D' as u32, ascii(b' ')]
        );
        assert_eq!(&new_planes.chars[6..9], &[ascii(b' '); 3]);
        assert_eq!(&new_planes.attrs[6..9], &[0; 3]);

        // Test `finish_linebuf_row` clearing trailing cells and `ui_spans`.
        old_chars = [b'x' as u32, b'y' as u32, 0, b'z' as u32];
        old_attrs = [5, 5, 5, 5];
        let mut vcols = [-1; 4];
        let mut offsets = [0usize];
        let mut planes = GridPlanesMut {
            chars: &mut old_chars,
            attrs: &mut old_attrs,
            vcols: &mut vcols,
            line_offsets: &mut offsets,
        };
        let plan = planes.finish_linebuf_row(LineBufRowParams {
            off: 0,
            max: 4,
            end: 1,
            clear_start: 1,
            clear: 2,
            delta: super::super::GridDelta {
                start: 0,
                end: 1,
                clear_next: true,
            },
            clear_attr: 9,
            last_vcol: 3,
            flags: SLF_INC_VCOL,
            throttled: false,
            nodelta: false,
        });
        // `clear_next` cleared index 1, and wide continuation at index 2 extended `clear` to 3.
        assert_eq!(planes.chars[1], ascii(b' '));
        assert_eq!(planes.chars[2], ascii(b' '));
        assert_eq!(planes.attrs[2], 9);
        assert_eq!(planes.vcols[1..3], [4, 5]);
        assert_eq!(plan.ui_spans(false), [None, Some((0, 1, 3))]);
        assert_eq!(plan.ui_spans(true), [None, None]);
    }

    #[test]
    fn safe_bordertext_and_arabic_ascii_prescan() {
        let mut raw_borders = [[0u8; 32]; 8];
        raw_borders[0][..3].copy_from_slice("┌".as_bytes());
        raw_borders[1][..3].copy_from_slice("─".as_bytes());
        let decoded = decode_border_chars(&raw_borders);
        assert_eq!(decoded[0], schar_from_slice("┌".as_bytes()));
        assert_eq!(decoded[1], schar_from_slice("─".as_bytes()));
        assert_eq!(decoded[2], 0);

        let mut chartab = [0u8; 256];
        chartab[0x20..0x7f].fill(0x10);
        chartab[0xa0..=0xff].fill(0x10);
        let table = crate::unicode::WidthTable {
            chartab: &chartab,
            intervals: &[],
            ambiguous: false,
            emoji: true,
        };
        let mut emitted: Vec<(i32, Vec<u8>, i32)> = Vec::new();
        let chunks: [(&[u8], i32); 2] = [(b"abc", -1), (b"def", 12)];
        grid_draw_bordertext(
            &chunks,
            BorderTextParams {
                col: 2,
                default_hl: 7,
                overflow: 1,
                arabic: false,
                table: &table,
            },
            |attr| attr + 100,
            |col, bytes, attr| {
                emitted.push((col, bytes.to_vec(), attr));
                bytes.len() as i32
            },
        );
        // Overflow 1: emits "<" with default_hl+100, then skips 2 cells of "abc" leaving "c".
        assert_eq!(
            emitted,
            vec![
                (1, b"<".to_vec(), 107),
                (3, b"c".to_vec(), 107),
                (4, b"def".to_vec(), 112),
            ]
        );

        let mut ascii_row = [b'H' as u32, b'i' as u32, b'!' as u32];
        line_do_arabic_shape_slice(&mut ascii_row);
        assert_eq!(ascii_row, [b'H' as u32, b'i' as u32, b'!' as u32]);
    }
}
