//! Grid storage and buffered row controllers borrow Native-owned allocations.
use crate::compositor::Grid;
pub use crate::value::abi_types::GridView as View;
use core::{cell::RefCell, ffi::c_void, ptr};
use reovim_state::typed_refs::{WindowRef, win as win_fields};
const DEFAULT_GRID_HANDLE: i32 = 1;
const RDB_INVALID: u32 = 4;
const RDB_NODELTA: u32 = 8;
const SLF_RIGHTLEFT: i32 = 1;
const SLF_WRAP: i32 = 2;
const SLF_INC_VCOL: i32 = 4;
const WIN_OFFSETS: [usize; 11] = [10304, 10320, 532, 536, 632, 620, 624, 10488, 701, 492, 496];
const CONFIG_OFFSETS: [usize; 10] = [356, 66, 388, 424, 392, 400, 428, 464, 432, 440];
const LINE_SIZE: usize = 16;
const BORDER_HL: [i32; 2] = [68, 69];

/// Safe Rust read-only view over a grid's three parallel cell planes (`chars`, `attrs`, `vcols`)
/// and row-offset table.
struct GridPlanesRef<'a> {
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

    fn read_cell(&self, row: i32, col: i32) -> Option<(u32, i32)> {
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

/// Safe Rust mutable view over a grid's three parallel cell planes (`chars`, `attrs`, `vcols`).
struct GridPlanesMut<'a> {
    chars: &'a mut [u32],
    attrs: &'a mut [i32],
    vcols: &'a mut [i32],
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

    fn scroll_subwidth_step(&mut self, line_offsets: &[usize], spec: SubwidthScrollSpec) {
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
            let src = line_offsets[j as usize] + spec.col;
            let dst = line_offsets[to as usize] + spec.col;
            self.copy_span_within(src, dst, spec.width);
        }
        j += if spec.insert { spec.count } else { -spec.count };
        let clear_off = line_offsets[j as usize] + spec.col;
        self.clear_span(clear_off, spec.width, false);
    }
}

/// Safe Rust mutable view over the active `linebuf_*` scratch planes.
struct LineBufPlanesMut<'a> {
    chars: &'a mut [u32],
    attrs: &'a mut [i32],
    vcols: &'a mut [i32],
}

impl<'a> LineBufPlanesMut<'a> {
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
}

/// Borrows `Grid`'s cell planes as Safe Rust slices at the FFI boundary.
///
/// # Safety
/// `g` must have valid `chars`, `attrs`, `vcols`, and `line_offset` allocations matching `rows * cols`
/// whenever `chars` is non-null.
unsafe fn borrow_grid_planes_ref<'a>(g: &'a Grid) -> Option<GridPlanesRef<'a>> {
    if g.chars.is_null() || g.rows <= 0 || g.cols <= 0 {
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
/// `g` must have exclusive, valid `chars`, `attrs`, and `vcols` allocations matching `rows * cols`
/// whenever `chars` is non-null.
unsafe fn borrow_grid_planes_mut<'a>(g: &'a mut Grid) -> Option<GridPlanesMut<'a>> {
    if g.chars.is_null() || g.rows <= 0 || g.cols <= 0 {
        return None;
    }
    let cells = g.rows as usize * g.cols as usize;
    // SAFETY: Caller has exclusive access to `g` and its non-null planes cover `rows * cols`.
    unsafe {
        Some(GridPlanesMut {
            chars: core::slice::from_raw_parts_mut(g.chars, cells),
            attrs: core::slice::from_raw_parts_mut(g.attrs, cells),
            vcols: core::slice::from_raw_parts_mut(g.vcols, cells),
        })
    }
}

/// Borrows the global `linebuf_*` scratch planes as Safe Rust slices for `len` cells.
///
/// # Safety
/// `linebuf_chars`, `linebuf_attrs`, and `linebuf_vcols` must be allocated for at least `len` elements.
unsafe fn borrow_linebuf_planes_mut<'a>(len: usize) -> Option<LineBufPlanesMut<'a>> {
    if len == 0 {
        return None;
    }
    // SAFETY: Caller guarantees linebuf planes are allocated for at least `len` elements.
    unsafe {
        let chars = *GridCtl.chars();
        let attrs = *GridCtl.attrs();
        let vcols = *GridCtl.vcols();
        if chars.is_null() || attrs.is_null() || vcols.is_null() {
            return None;
        }
        Some(LineBufPlanesMut {
            chars: core::slice::from_raw_parts_mut(chars, len),
            attrs: core::slice::from_raw_parts_mut(attrs, len),
            vcols: core::slice::from_raw_parts_mut(vcols, len),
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
    linebuf_size: usize,
    grid: *mut Grid,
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
}

impl GridLineState {
    const fn new() -> Self {
        Self {
            linebuf_size: 0,
            grid: ptr::null_mut(),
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
        }
    }

    fn start(&mut self, grid: *mut Grid, grid_cols: i32, row: i32, col: i32) {
        assert!(self.grid.is_null());
        self.row = row;
        self.grid = grid;
        self.coloff = col;
        self.first = self.linebuf_size as i32;
        self.maxcol = grid_cols.min(grid_cols - col);
        self.last = 0;
        self.clear_to = 0;
        self.bg_attr = 0;
        self.clear_attr = 0;
        self.flags = 0;
        assert!(self.maxcol as usize <= self.linebuf_size);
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
        self.first = first;
        self.last = last;
        self.clear_to = clear_to;
        self.flags |= SLF_RIGHTLEFT;
    }

    fn take_flush(&mut self) -> Option<GridLineFlush> {
        let grid = self.grid;
        self.grid = ptr::null_mut();
        self.clear_to = self.last.max(self.clear_to);
        assert!(self.clear_to <= self.maxcol);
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

pub struct GridCtl;

impl GridCtl {
    #[inline(always)]
    pub(crate) fn chars(&self) -> *mut *mut u32 {
        crate::startup::globals_retired::linebuf_char.get().cast()
    }
    #[inline(always)]
    pub(crate) fn attrs(&self) -> *mut *mut i32 {
        crate::startup::globals_retired::linebuf_attr.get().cast()
    }
    #[inline(always)]
    pub(crate) fn vcols(&self) -> *mut *mut i32 {
        crate::startup::globals_retired::linebuf_vcol.get().cast()
    }
    #[inline(always)]
    pub(crate) fn scratch(&self) -> *mut *mut c_void {
        crate::startup::globals_retired::linebuf_scratch
            .get()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn debug(&self) -> *const u32 {
        crate::startup::globals_retired::rdb_flags
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn default(&self) -> *mut Grid {
        crate::startup::globals_retired::default_grid.get().cast()
    }
    #[inline(always)]
    pub(crate) fn arabic(&self) -> *const i32 {
        crate::startup::globals_retired::p_arshape
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn bidi(&self) -> *const i32 {
        crate::startup::globals_retired::p_tbidi
            .get()
            .cast_const()
            .cast()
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
#[inline]
fn mirrored_bounds(first: i32, last: i32, clear: i32, width: i32) -> (i32, i32, i32) {
    (width - clear, width - last, width - first)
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
fn glyph_with<T>(sc: u32, _h: &GridCtl, f: impl FnOnce(*const u8) -> T) -> T {
    if schar_high(sc) {
        super::retired::glyph_with_cstr(index(sc), |cstr| f(cstr.as_ptr()))
    } else {
        let mut bytes = [0; 8];
        bytes[..4].copy_from_slice(&sc.to_ne_bytes());
        f(bytes.as_ptr())
    }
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
        unsafe {
            crate::decoration::reovim_decor_check_invalid_glyphs();
            super::retired::glyph_clear();
            if !crate::options::reovim_check_chars_options().is_null() {
                abort();
            }
        }
        true
    } else {
        false
    }
}
/// # Safety
/// Arguments retain the corresponding Native grid controller contract.
pub unsafe extern "C" fn grid_adjust(v: *mut View, row: *mut i32, col: *mut i32) -> *mut Grid {
    // SAFETY: Caller passes valid `View`, `row`, and `col` pointers.
    unsafe {
        *row += (*v).row;
        *col += (*v).col;
        (*v).target
    }
}
/// # Safety
/// Arguments retain the corresponding Native grid controller contract.
pub unsafe extern "C" fn grid_clear_line(g: *mut Grid, off: usize, width: i32, valid: bool) {
    // SAFETY: Caller guarantees `g` is a live `Grid` and `off..off + width` is within its planes.
    unsafe {
        if width <= 0 {
            return;
        }
        if let Some(mut planes) = borrow_grid_planes_mut(&mut *g) {
            planes.clear_span(off, width as usize, valid);
        }
    }
}

/// # Safety
/// Arguments retain the corresponding Native grid controller contract.
pub unsafe extern "C" fn grid_invalidate(g: *mut Grid) {
    // SAFETY: Caller guarantees `g` is a live `Grid` with allocated planes when non-null.
    unsafe {
        if let Some(mut planes) = borrow_grid_planes_mut(&mut *g) {
            planes.invalidate_attrs();
        }
    }
}
/// # Safety
/// Arguments retain the corresponding Native grid controller contract.
pub unsafe extern "C" fn grid_getchar(g: *mut Grid, row: i32, col: i32, attr: *mut i32) -> u32 {
    // SAFETY: Caller guarantees `g` is a live `Grid` and `attr` is writable if non-null.
    unsafe {
        let Some(planes) = borrow_grid_planes_ref(&*g) else {
            return 0;
        };
        let Some((ch, a)) = planes.read_cell(row, col) else {
            return 0;
        };
        if !attr.is_null() {
            *attr = a;
        }
        ch
    }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn screengrid_line_start(g: *mut Grid, row: i32, col: i32) {
    // SAFETY: Caller guarantees `g` is a live `Grid` and line buffers are allocated for `linebuf_size`.
    unsafe {
        let cols = (*g).cols;
        let linebuf_size = with_grid_line(|s| {
            s.start(g, cols, row, col);
            s.linebuf_size
        });
        if reovim_base::editor_globals::full_screen() && *GridCtl.debug() & RDB_INVALID != 0 {
            assert!(!(*GridCtl.chars()).is_null());
            if let Some(mut lb) = borrow_linebuf_planes_mut(linebuf_size) {
                lb.poison_invalid();
            }
        }
    }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn grid_line_getchar(mut col: i32, attr: *mut i32) -> u32 {
    // SAFETY: Caller guarantees an active `grid_line_start` grid and valid `attr` if non-null.
    unsafe {
        let (maxcol, coloff, grid, row) = with_grid_line(|s| (s.maxcol, s.coloff, s.grid, s.row));
        if col < maxcol {
            col += coloff;
            if let Some(planes) = borrow_grid_planes_ref(&*grid)
                && let Some((ch, a)) = planes.read_cell(row, col)
            {
                if !attr.is_null() {
                    *attr = a;
                }
                return ch;
            }
        }
        ascii(b' ')
    }
}
/// Writes a single screen character and attribute into the active grid line buffer.
pub fn grid_line_put_schar(col: i32, sc: u32, attr: i32) {
    // SAFETY: Active `grid_line_start` session guarantees line buffers are allocated for `linebuf_size`.
    unsafe {
        let (maxcol, linebuf_size) = with_grid_line(|s| {
            assert!(!s.grid.is_null());
            (s.maxcol, s.linebuf_size)
        });
        if col < 0 || col >= maxcol {
            return;
        }
        if let Some(mut lb) = borrow_linebuf_planes_mut(linebuf_size) {
            lb.put_cell(col as usize, sc, attr);
        }
        with_grid_line(|s| s.record_write(col, col + 1));
    }
}
/// Fills `[start, end)` in the active grid line buffer with `sc` and `attr`.
pub fn grid_line_fill(start: i32, mut end: i32, sc: u32, attr: i32) -> i32 {
    // SAFETY: Active `grid_line_start` session guarantees line buffers are allocated for `linebuf_size`.
    unsafe {
        let (maxcol, linebuf_size) = with_grid_line(|s| (s.maxcol, s.linebuf_size));
        end = end.min(maxcol);
        if start >= end {
            return end;
        }
        if let Some(mut lb) = borrow_linebuf_planes_mut(linebuf_size) {
            lb.fill_range(start as usize, end as usize, sc, attr);
        }
        with_grid_line(|s| s.record_write(start, end));
        end
    }
}
/// Marks `[start, end)` in the active grid line buffer as cleared with `bg` and `clear` attributes.
pub fn grid_line_clear_end(start: i32, end: i32, bg: i32, clear: i32) {
    with_grid_line(|s| s.clear_end(start, end, bg, clear));
}
/// Moves the pending UI cursor to `(row, col)` on the active grid line's grid.
pub fn grid_line_cursor_goto(col: i32) {
    let (grid, row) = with_grid_line(|s| (s.grid, s.row));
    // SAFETY: Active `grid_line_start` session holds a live `Grid` pointer.
    let handle = unsafe { (*grid).handle };
    crate::ui::reovim_ui_grid_cursor_goto(handle, row, col);
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn linebuf_mirror(
    first: *mut i32,
    last: *mut i32,
    clear: *mut i32,
    width: i32,
) {
    // SAFETY: Line buffers (`chars`, `attrs`, `vcols`, `scratch`) are allocated for at least `width` entries,
    // and `0 <= *first <= *last <= width`.
    unsafe {
        let f = *first as usize;
        let l = *last as usize;
        let w = width as usize;
        let scratch_u32 = core::slice::from_raw_parts_mut((*GridCtl.scratch()).cast::<u32>(), w);
        let chars = core::slice::from_raw_parts_mut(*GridCtl.chars(), w);
        mirror_chars_in_place(chars, scratch_u32, f, l, w);
        let scratch_i32 = core::slice::from_raw_parts_mut((*GridCtl.scratch()).cast::<i32>(), w);
        let attrs = core::slice::from_raw_parts_mut(*GridCtl.attrs(), w);
        mirror_i32_in_place(attrs, scratch_i32, f, l, w);
        let vcols = core::slice::from_raw_parts_mut(*GridCtl.vcols(), w);
        mirror_i32_in_place(vcols, scratch_i32, f, l, w);
        let (new_first, new_last, new_clear) = mirrored_bounds(*first, *last, *clear, width);
        *first = new_first;
        *last = new_last;
        *clear = new_clear;
    }
}
/// Mirrors the active grid line buffer for right-to-left display within `width`.
pub fn grid_line_mirror(width: i32) {
    if let Some((mut first, mut last, mut clear)) = with_grid_line(GridLineState::prepare_mirror) {
        // SAFETY: Line buffers are allocated for at least `width` entries.
        unsafe {
            linebuf_mirror(&mut first, &mut last, &mut clear, width);
        }
        with_grid_line(|s| s.finish_mirror(first, last, clear));
    }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn grid_free(g: *mut Grid) {
    // SAFETY: Caller passes a valid mutable `Grid` whose planes were allocated by `grid_alloc`.
    unsafe {
        free(&GridCtl, (*g).chars.cast());
        free(&GridCtl, (*g).attrs.cast());
        free(&GridCtl, (*g).vcols.cast());
        free(&GridCtl, (*g).line_offset.cast());
        (*g).chars = ptr::null_mut();
        (*g).attrs = ptr::null_mut();
        (*g).vcols = ptr::null_mut();
        (*g).line_offset = ptr::null_mut();
    }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn grid_alloc(g: *mut Grid, rows: i32, cols: i32, copy: bool, valid: bool) {
    // SAFETY: Caller passes a valid mutable `Grid` and non-negative dimensions on the main thread.
    unsafe {
        assert!(rows >= 0 && cols >= 0);
        let mut n = ptr::read(g);
        let cells = rows as usize * cols as usize;
        n.chars = malloc(&GridCtl, cells * 4).cast();
        n.attrs = malloc(&GridCtl, cells * 4).cast();
        n.vcols = malloc(&GridCtl, cells * 4).cast();
        n.line_offset = malloc(&GridCtl, rows as usize * size_of::<usize>()).cast();
        n.rows = rows;
        n.cols = cols;
        let old_planes = if copy {
            borrow_grid_planes_ref(&*g)
        } else {
            None
        };
        let new_line_offset_ptr = n.line_offset;
        if let Some(mut new_planes) = borrow_grid_planes_mut(&mut n) {
            let new_offsets = core::slice::from_raw_parts_mut(new_line_offset_ptr, rows as usize);
            for (row, dst_slot) in new_offsets.iter_mut().enumerate() {
                let dst = row * cols as usize;
                *dst_slot = dst;
                new_planes.clear_span(dst, cols as usize, valid);
                if let Some(old) = &old_planes
                    && (row as i32) < old.rows
                {
                    let len = old.cols.min(cols) as usize;
                    let src = old.line_offsets[row];
                    new_planes.copy_span_from(dst, old, src, len);
                }
            }
        }
        grid_free(g);
        ptr::write(g, n);
        if with_grid_line(|s| s.linebuf_size < cols as usize) {
            free(&GridCtl, (*GridCtl.chars()).cast());
            free(&GridCtl, (*GridCtl.attrs()).cast());
            free(&GridCtl, (*GridCtl.vcols()).cast());
            free(&GridCtl, *GridCtl.scratch());
            *GridCtl.chars() = malloc(&GridCtl, cols as usize * 4).cast();
            *GridCtl.attrs() = malloc(&GridCtl, cols as usize * 4).cast();
            *GridCtl.vcols() = malloc(&GridCtl, cols as usize * 4).cast();
            *GridCtl.scratch() = malloc(&GridCtl, cols as usize * 4);
            with_grid_line(|s| s.linebuf_size = cols as usize);
        }
    }
}
#[allow(clippy::too_many_arguments)]
/// # Safety
/// `g` must have valid `chars`, `attrs`, `vcols`, and `line_offset` allocations matching `rows * cols`.
unsafe fn scroll_lines(
    g: &mut Grid,
    row: i32,
    count: i32,
    end: i32,
    col: i32,
    width: i32,
    insert: bool,
    _h: &GridCtl,
) {
    if count <= 0 {
        return;
    }
    // SAFETY: Caller guarantees `g` has valid cell planes and `line_offset` allocations for `g.rows`.
    unsafe {
        for i in 0..count {
            if width != g.cols {
                let line_offsets = core::slice::from_raw_parts(g.line_offset, g.rows as usize);
                if let Some(mut planes) = borrow_grid_planes_mut(g) {
                    planes.scroll_subwidth_step(
                        line_offsets,
                        SubwidthScrollSpec {
                            row,
                            end,
                            count,
                            step: i,
                            col: col as usize,
                            width: width as usize,
                            insert,
                        },
                    );
                }
            } else {
                let cols = g.cols as usize;
                let offsets = core::slice::from_raw_parts_mut(g.line_offset, g.rows as usize);
                let temp = rotate_line_offsets_step(offsets, row, end, count, i, insert);
                if let Some(mut planes) = borrow_grid_planes_mut(g) {
                    planes.clear_span(temp, cols, false);
                }
            }
        }
    }
    if !g.throttled {
        crate::ui::retired::ui_call_grid_scroll(
            g.handle as i64,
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
    unsafe {
        scroll_lines(&mut *g, row, count, end, col, width, true, &GridCtl);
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
    unsafe {
        scroll_lines(&mut *g, row, count, end, col, width, false, &GridCtl);
    }
}
#[inline(always)]
fn combine(a: i32, b: i32) -> i32 {
    if a == 0 {
        b
    } else if b == 0 {
        a
    } else {
        // SAFETY: Main-thread highlight attribute combination table is initialized.
        unsafe { crate::highlight::core::hl_combine_attr(a, b) }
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
    mut clear_attr: i32,
    mut last_vcol: i32,
    flags: i32,
) {
    // SAFETY: Caller guarantees `g` is a live `Grid` with valid cell planes and linebuf storage.
    unsafe {
        debug_assert!(row >= 0 && row < (*g).rows);
        end = end.min((*g).cols);
        if (*g).chars.is_null() || row < 0 || row >= (*g).rows || coloff >= (*g).cols {
            return;
        }
        let invalid = g != GridCtl.default()
            && *(*g).attrs.add(*(*g).line_offset.offset(row as isize)) < 0
            && col == 0;
        let base = *(*g).line_offset.offset(row as isize);
        let off = base + coloff as usize;
        let max = base + (*g).cols as usize;
        if col > 0 && *(*g).chars.add(off + col as usize) == 0 {
            *(*GridCtl.chars()).offset((col - 1) as isize) = ascii(b'>');
            *(*GridCtl.attrs()).offset((col - 1) as isize) =
                *(*g).attrs.add(off + col as usize - 1);
            col -= 1;
        }
        let (new_col, new_end, clear_start, new_clear) =
            resolve_linebuf_ranges(col, end, clear, flags & SLF_RIGHTLEFT != 0);
        col = new_col;
        end = new_end;
        clear = new_clear;
        if *GridCtl.arabic() != 0 && *GridCtl.bidi() == 0 && end > col {
            line_do_arabic_shape((*GridCtl.chars()).offset(col as isize), end - col);
        }
        if bg != 0 {
            let mut last_attr = 0i32;
            let mut last_combined = bg;
            let mut prev_attr = 0i32;
            let mut prev_combined = bg;
            let mut c = col;
            while c < end {
                let attrs = *GridCtl.attrs();
                let attr = *attrs.offset(c as isize);
                let mut next = c + 1;
                while next < end && *attrs.offset(next as isize) == attr {
                    next += 1;
                }
                let combined = if attr == last_attr {
                    last_combined
                } else if attr == prev_attr {
                    prev_combined
                } else {
                    let cached = crate::highlight::core::cached_combination(bg, attr);
                    if cached > 0 {
                        prev_attr = last_attr;
                        prev_combined = last_combined;
                        last_attr = attr;
                        last_combined = cached;
                        cached
                    } else {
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
                        // A miss can allocate or reenter; reload linebuf pointer before filling.
                        let attrs = *GridCtl.attrs();
                        core::slice::from_raw_parts_mut(
                            attrs.offset(c as isize),
                            (next - c) as usize,
                        )
                        .fill(computed);
                        c = next;
                        continue;
                    }
                };
                // Cache lookup, scan and fill cannot call back into Native.
                core::slice::from_raw_parts_mut(attrs.offset(c as isize), (next - c) as usize)
                    .fill(combined);
                c = next;
            }
        }
        let delta = super::reovim_grid_update(
            (*g).chars.add(off),
            (*g).attrs.add(off),
            (*g).vcols.add(off),
            max - off,
            *GridCtl.chars(),
            *GridCtl.attrs(),
            *GridCtl.vcols(),
            col as usize,
            end as usize,
            reovim_base::editor_globals::exmode_active() || *GridCtl.debug() & RDB_NODELTA != 0,
        );
        let mut start_dirty = delta.start;
        let mut end_dirty = delta.end;
        col = end;
        if delta.clear_next {
            *(*g).chars.add(off + col as usize) = ascii(b' ');
            end_dirty += 1;
        }
        if off + (clear as usize) < max && *(*g).chars.add(off + clear as usize) == 0 {
            clear += 1;
        }
        let mut clear_dirty = -1;
        let mut clear_end = -1;
        if flags & SLF_RIGHTLEFT != 0 {
            for c in (clear_start..clear).rev() {
                if flags & SLF_INC_VCOL != 0 {
                    last_vcol += 1;
                }
                *(*g).vcols.add(off + c as usize) = last_vcol;
            }
        }
        clear_attr = combine(bg, clear_attr);
        for c in clear_start..clear {
            let i = off + c as usize;
            if *(*g).chars.add(i) != ascii(b' ')
                || *(*g).attrs.add(i) != clear_attr
                || *GridCtl.debug() & RDB_NODELTA != 0
            {
                *(*g).chars.add(i) = ascii(b' ');
                *(*g).attrs.add(i) = clear_attr;
                if clear_dirty == -1 {
                    clear_dirty = c;
                }
                clear_end = c + 1;
            }
            if flags & SLF_RIGHTLEFT == 0 {
                if flags & SLF_INC_VCOL != 0 {
                    last_vcol += 1;
                }
                *(*g).vcols.add(i) = last_vcol;
            }
        }
        let plan = plan_dirty_flush(
            start_dirty,
            end_dirty,
            clear_dirty,
            clear_end,
            end,
            flags & SLF_RIGHTLEFT != 0,
            (*g).throttled,
        );
        if let Some((pre_start, pre_end)) = plan.pre_clear {
            crate::ui::reovim_ui_line(
                g.cast(),
                row,
                invalid,
                coloff + pre_start,
                coloff + pre_start,
                coloff + pre_end,
                clear_attr,
                flags & SLF_WRAP != 0,
            );
        }
        start_dirty = plan.start_dirty;
        end_dirty = plan.end_dirty;
        clear_end = plan.clear_end;
        if clear_end > start_dirty {
            if !(*g).throttled {
                crate::ui::reovim_ui_line(
                    g.cast(),
                    row,
                    invalid,
                    coloff + start_dirty,
                    coloff + end_dirty,
                    coloff + clear_end,
                    clear_attr,
                    flags & SLF_WRAP != 0,
                );
            } else if !(*g).dirty_col.is_null() {
                let p = (*g).dirty_col.offset(row as isize);
                *p = (*p).max(clear_end);
            }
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
    let (row, grid) = with_grid_line(|s| (s.row, s.grid));
    // SAFETY: Active `grid_line_start` session holds a live `Grid` pointer and `rdb_flags` global is initialized.
    let (rows, debug) = unsafe { ((*grid).rows, *GridCtl.debug()) };
    if row < 0 || row >= rows {
        if debug & RDB_INVALID != 0 {
            std::process::abort();
        } else {
            with_grid_line(|s| s.grid = ptr::null_mut());
            return;
        }
    }
    grid_line_flush();
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn grid_clear(
    v: *mut View,
    start_row: i32,
    end_row: i32,
    start_col: i32,
    mut end_col: i32,
    attr: i32,
) {
    // SAFETY: Caller guarantees `v` is a valid `GridView`.
    unsafe {
        for row in start_row..end_row {
            {
                let mut __row = row;
                let mut __col = 0;
                let __g = grid_adjust(v, &mut __row, &mut __col);
                screengrid_line_start(__g, __row, __col);
            }
            let (maxcol, cur_row, grid) = with_grid_line(|s| (s.maxcol, s.row, s.grid));
            end_col = end_col.min(maxcol);
            if cur_row >= (*grid).rows || start_col >= end_col {
                with_grid_line(|s| s.grid = ptr::null_mut());
                return;
            }
            grid_line_clear_end(start_col, end_col, attr, 0);
            grid_line_flush();
        }
    }
}
#[path = "abi.rs"]
pub mod abi;
/// Returns the display cell width of screen character `sc`.
pub fn schar_cells(sc: u32) -> i32 {
    if schar_get_ascii(sc) != 0 || sc == 0 {
        return 1;
    }
    // SAFETY: Main-thread width options and Unicode property tables are initialized.
    let w = unsafe { crate::value::mbyte::retired::reovim_width_options() };
    glyph_with(sc, &GridCtl, |p| {
        // SAFETY: `glyph_with` supplies a valid NUL-terminated UTF-8 pointer.
        unsafe {
            crate::unicode::reovim_unicode_ptr2cells(
                p,
                &w,
                crate::options::host::unicode_property(),
            )
        }
    })
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn grid_assign_handle(g: *mut Grid) {
    // SAFETY: Caller guarantees `g` is a valid writable `Grid` pointer.
    unsafe {
        if (*g).handle == 0 {
            (*g).handle = with_grid_line(GridLineState::next_handle);
        }
    }
}
unsafe fn cluster(p: *const u8, len: i32, bounded: bool, h: &GridCtl) -> i32 {
    // SAFETY: Caller guarantees `p` is readable for `len` bytes (when bounded) or NUL-terminated.
    unsafe {
        crate::grapheme::reovim_cluster_len(
            p,
            len,
            bounded,
            crate::grapheme::utf8proc_grapheme_break_stateful,
            *h.arabic() != 0 && *h.bidi() == 0,
        )
    }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn grid_line_puts(mut col: i32, text: *const u8, len: i32, attr: i32) -> i32 {
    // SAFETY: Caller guarantees an active `grid_line_start` session and valid `text` pointer.
    unsafe {
        let (max, first, last) = with_grid_line(|s| {
            assert!(!s.grid.is_null());
            (s.maxcol, s.first, s.last)
        });
        let start = col;
        let mut p = text;
        let chars = *GridCtl.chars();
        let attrs = *GridCtl.attrs();
        let vcols = *GridCtl.vcols();
        if col < max
            && len != 0
            && *p != 0
            && col > first
            && col < last
            && *chars.offset(col as isize) == 0
        {
            *chars.offset((col - 1) as isize) = ascii(b'>');
        }
        while col < max && (len < 0 || p.offset_from(text) < len as isize) && *p != 0 {
            let b = *p;
            // Fast path (`RS-005`): printable ASCII byte not followed by a UTF-8 continuation
            // or combining byte (`>= 0x80`) always forms a single-cell ASCII glyph.
            let next_is_ascii =
                (len >= 0 && p.offset_from(text) + 1 >= len as isize) || *p.add(1) < 0x80;
            if (0x20..0x7f).contains(&b) && next_is_ascii {
                *chars.offset(col as isize) = ascii(b);
                *attrs.offset(col as isize) = attr;
                *vcols.offset(col as isize) = -1;
                col += 1;
                p = p.add(1);
                continue;
            }
            let mut blen;
            if len >= 0 {
                let remaining = len - p.offset_from(text) as i32;
                blen = cluster(p, remaining, true, &GridCtl);
                if blen > remaining {
                    blen = 1;
                }
            } else {
                blen = cluster(p, 0, false, &GridCtl);
            }
            let mut first = 0;
            let mut glyph = crate::render::ptrlen2schar(
                p,
                blen,
                &mut first,
                |c| !crate::grapheme::utf8proc_grapheme_break(32, c),
                |a, b, state| {
                    crate::grapheme::composes(
                        a,
                        b,
                        state,
                        crate::grapheme::utf8proc_grapheme_break_stateful,
                        *GridCtl.arabic() != 0 && *GridCtl.bidi() == 0,
                    )
                },
                |p, n| schar_from_buf(p, n),
            );
            let w = crate::value::mbyte::retired::reovim_width_options();
            let mut cells = crate::unicode::reovim_unicode_ptr2cells_len(
                p,
                blen,
                &w,
                crate::options::host::unicode_property(),
            );
            if cells > 2 || glyph == 0 {
                cells = 1;
                glyph = schar_from_char(0xfffd);
            }
            if col + cells > max {
                glyph = ascii(b'>');
                cells = 1;
            }
            *chars.offset(col as isize) = glyph;
            *attrs.offset(col as isize) = attr;
            *vcols.offset(col as isize) = -1;
            if cells == 2 {
                *chars.offset((col + 1) as isize) = 0;
                *attrs.offset((col + 1) as isize) = attr;
                *vcols.offset((col + 1) as isize) = -1;
            }
            col += cells;
            p = p.add(blen as usize);
        }
        if col > start {
            with_grid_line(|s| s.record_write(start, col));
        }
        col - start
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
                    // SAFETY: `old` is NUL-terminated at `old_len` and `off + rest == old_len`.
                    let bounds = unsafe {
                        crate::text_unicode::reovim_text_cp_bounds(
                            old.as_ptr().add(off),
                            old.as_ptr().add(off + rest - 1),
                            1,
                        )
                    };
                    rest -= bounds.begin_off as usize + 1;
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
use crate::screen::field;
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn win_grid_alloc(w: *mut c_void) {
    // SAFETY: `w` is a valid non-null `win_T` pointer with live grid/view fields.
    unsafe {
        let win_ref = WindowRef::from_raw_unchecked(w);
        let live_win = win_ref.as_live();
        let o = &WIN_OFFSETS;
        let v = field::<View>(w, o[0]);
        let g = field::<Grid>(w, o[1]);
        let rows = *field::<i32>(w, o[2]);
        let cols = *field::<i32>(w, o[3]);
        let floating = live_win.is_floating();
        let want = crate::ui::reovim_ui_has(6) || floating;
        let has = !(*g).chars.is_null();
        let height = live_win.view_height();
        if height > *field::<i32>(w, o[4]) {
            *field::<i32>(w, o[5]) = 0;
            let lines = field::<*mut c_void>(w, o[6]);
            free(&GridCtl, *lines);
            *lines = crate::allocation::reovim_xcalloc(height as usize + 1, LINE_SIZE);
            *field::<i32>(w, o[4]) = height;
        }
        let mut resized = false;
        if want && (!has || (*g).rows != rows || (*g).cols != cols) {
            grid_alloc(g, rows, cols, (*g).valid, false);
            (*g).valid = true;
            if floating && *field::<bool>(w, o[7]) {
                *field::<bool>(w, o[8]) = true;
            }
            resized = true;
        } else if !want && has {
            grid_free(g);
            (*g).valid = false;
            resized = true;
        } else if want && has && !(*g).valid {
            grid_invalidate(g);
            (*g).valid = true;
        }
        if want {
            (*v).target = g;
            (*v).row = *field::<i32>(w, o[9]);
            (*v).col = *field::<i32>(w, o[10]);
        } else {
            (*v).target = GridCtl.default();
            (*v).row = live_win.row() + *field::<i32>(w, o[9]);
            (*v).col = live_win.col() + *field::<i32>(w, o[10]);
        }
        if (reovim_base::editor_globals::resizing_screen() || resized) && want {
            crate::ui::retired::ui_call_grid_resize(
                (*g).handle as i64,
                (*g).cols as i64,
                (*g).rows as i64,
            );
            crate::ui::reovim_ui_check_cursor_grid((*g).handle);
        }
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
    // SAFETY: Main-thread shutdown frees process-owned grid and line buffers.
    unsafe {
        grid_free(GridCtl.default());
        grid_free(GridCtl.message_grid());
        free(&GridCtl, (*GridCtl.message_grid()).dirty_col.cast());
        (*GridCtl.message_grid()).dirty_col = ptr::null_mut();
        free(&GridCtl, (*GridCtl.chars()).cast());
        free(&GridCtl, (*GridCtl.attrs()).cast());
        free(&GridCtl, (*GridCtl.vcols()).cast());
        free(&GridCtl, *GridCtl.scratch());
    }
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
unsafe fn string_cells(p: *const u8, h: &GridCtl) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated string `p` on the main editor thread.
    unsafe {
        let w = crate::value::mbyte::retired::reovim_width_options();
        crate::unicode::reovim_string_cells(
            p,
            0,
            false,
            &w,
            crate::options::host::unicode_property(),
            crate::grapheme::utf8proc_grapheme_break_stateful,
            *h.arabic() != 0 && *h.bidi() == 0,
        ) as i32
    }
}
unsafe fn grid_draw_bordertext(
    v: crate::decoration::NativeVec<crate::decoration::VirtChunk>,
    mut col: i32,
    winbl: i32,
    hl: *const i32,
    bt: i32,
    mut overflow: i32,
    h: &GridCtl,
) {
    // SAFETY: `v` contains valid `VirtChunk` items and `hl` points to the active highlight table.
    unsafe {
        let default = *hl.offset(BORDER_HL[if bt == 0 { 0 } else { 1 }] as isize);
        if overflow > 0 {
            let attr = crate::highlight::core::abi::reovim_hlcore_hl_apply_winblend(winbl, default);
            grid_line_puts(1, c"<".as_ptr().cast(), -1, attr);
            col += 1;
            overflow += 1;
        }
        let mut i = 0;
        while i < v.size {
            let mut attr = -1;
            let mut text = crate::decoration::reovim_next_virt_text_chunk(v, &mut i, &mut attr);
            if text.is_null() {
                break;
            }
            if attr == -1 {
                attr = default;
            }
            if overflow > 0 {
                let cells = string_cells(text, h);
                if overflow >= cells {
                    overflow -= cells;
                    continue;
                }
                while *text != 0 && overflow > 0 {
                    let w = crate::value::mbyte::retired::reovim_width_options();
                    overflow -= crate::unicode::reovim_unicode_ptr2cells(
                        text,
                        &w,
                        crate::options::host::unicode_property(),
                    );
                    text = text.add(cluster(text, 0, false, h) as usize);
                }
            }
            attr = crate::highlight::core::abi::reovim_hlcore_hl_apply_winblend(winbl, attr);
            col += grid_line_puts(col, text, -1, attr);
        }
    }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn grid_draw_border(
    g: *mut Grid,
    config: *mut c_void,
    mut adj: *mut i32,
    winbl: i32,
    mut hl: *mut i32,
) {
    // SAFETY: Caller passes valid `Grid`, `WinConfig`, optional `adj` (4 ints), and optional `hl` table.
    unsafe {
        let o = &CONFIG_OFFSETS;
        let attrs = field::<i32>(config, o[0]);
        let mut default = [1; 4];
        if adj.is_null() {
            adj = default.as_mut_ptr();
        }
        if hl.is_null() {
            hl = *GridCtl.default_hl();
        }
        let mut chars = [0; 8];
        for (i, sc) in chars.iter_mut().enumerate() {
            {
                let __p = field::<u8>(config, o[1] + i * 32);
                *sc = if __p.is_null() {
                    0
                } else {
                    schar_from_buf(__p, crate::garray::string_len(__p))
                };
            }
        }
        let a = core::slice::from_raw_parts(adj, 4);
        let (rows, cols) = border_inner_dims((*g).rows, (*g).cols, [a[0], a[1], a[2], a[3]]);
        if a[0] != 0 {
            screengrid_line_start(g, 0, 0);
            if a[3] != 0 {
                grid_line_put_schar(0, chars[0], *attrs);
            }
            for i in 0..cols {
                grid_line_put_schar(i + a[3], chars[1], *attrs.add(1));
            }
            if *field::<bool>(config, o[2]) {
                let width = *field::<i32>(config, o[3]);
                let col = get_bordertext_col(cols, width, *field::<i32>(config, o[4]));
                grid_draw_bordertext(
                    *field(config, o[5]),
                    col,
                    winbl,
                    hl,
                    0,
                    width - cols,
                    &GridCtl,
                );
            }
            if a[1] != 0 {
                grid_line_put_schar(cols + a[3], chars[2], *attrs.add(2));
            }
            grid_line_flush();
        }
        for i in 0..rows {
            if a[3] != 0 {
                screengrid_line_start(g, i + a[0], 0);
                grid_line_put_schar(0, chars[7], *attrs.add(7));
                grid_line_flush();
            }
            if a[1] != 0 {
                let ic = right_border_char_index(i, a[0], chars[2]);
                screengrid_line_start(g, i + a[0], 0);
                grid_line_put_schar(cols + a[3], chars[ic], *attrs.add(ic));
                grid_line_flush();
            }
        }
        if a[2] != 0 {
            screengrid_line_start(g, rows + a[0], 0);
            if a[3] != 0 {
                grid_line_put_schar(0, chars[6], *attrs.add(6));
            }
            for i in 0..cols {
                let ic = bottom_border_char_index(i, a[3], chars[6]);
                grid_line_put_schar(i + a[3], chars[ic], *attrs.add(ic));
            }
            if *field::<bool>(config, o[6]) {
                let width = *field::<i32>(config, o[7]);
                let col = get_bordertext_col(cols, width, *field::<i32>(config, o[8]));
                grid_draw_bordertext(
                    *field(config, o[9]),
                    col,
                    winbl,
                    hl,
                    1,
                    width - cols,
                    &GridCtl,
                );
            }
            if a[1] != 0 {
                grid_line_put_schar(cols + a[3], chars[4], *attrs.add(4));
            }
            grid_line_flush();
        }
    }
}

fn malloc(_h: &GridCtl, n: usize) -> *mut c_void {
    // SAFETY: `reovim_xmalloc` allocates `n` bytes or aborts on OOM.
    unsafe { crate::allocation::reovim_xmalloc(n) }
}
unsafe fn free(_h: &GridCtl, p: *mut c_void) {
    // SAFETY: `p` is null or was allocated by `reovim_xmalloc`/`reovim_xcalloc`.
    unsafe { crate::allocation::reovim_xfree(p) }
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
        let h = &GridCtl;
        let breaks = crate::grapheme::utf8proc_grapheme_break_stateful;
        let arabic = *h.arabic() != 0 && *h.bidi() == 0;
        crate::render::ptr2schar(
            p,
            firstc,
            |c| c >= 128 && !breaks(32, c, core::ptr::null_mut()),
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

        state.linebuf_size = 80;
        let fake_grid = core::ptr::dangling_mut::<Grid>();
        state.start(fake_grid, 40, 3, 5);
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
        state.start(fake_grid, 40, 4, 0);
        assert!(state.take_flush().is_none());
        assert!(state.grid.is_null());
    }

    #[test]
    fn grid_planes_and_linebuf_planes_clear_copy_read_and_scroll() {
        let mut chars = [0u32; 12];
        let mut attrs = [5i32; 12];
        let mut vcols = [7i32; 12];
        let offsets = [0usize, 4, 8];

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
            };
            planes.scroll_subwidth_step(
                &offsets,
                SubwidthScrollSpec {
                    row: 0,
                    end: 3,
                    count: 1,
                    step: 0,
                    col: 1,
                    width: 2,
                    insert: false,
                },
            );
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

        // Read cells via GridPlanesRef and copy into a destination grid.
        let src_ref = GridPlanesRef::from_slices(&chars, &attrs, &vcols, &offsets, 3, 4);
        assert_eq!(src_ref.read_cell(0, 1), Some((b'F' as u32, 11)));
        assert_eq!(src_ref.read_cell(3, 0), None);
        assert_eq!(src_ref.read_cell(-1, 0), None);

        let mut dst_chars = [0u32; 4];
        let mut dst_attrs = [0i32; 4];
        let mut dst_vcols = [0i32; 4];
        {
            let mut dst = GridPlanesMut {
                chars: &mut dst_chars,
                attrs: &mut dst_attrs,
                vcols: &mut dst_vcols,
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
}
