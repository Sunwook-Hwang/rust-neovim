//! Popup state is Native-owned; placement and lifecycle run in Rust.
use crate::{compositor::Grid, input::complete::PopupItem, startup::globals_retired};
use core::{
    cell::Cell,
    ffi::{CStr, c_void},
    ptr,
};
use reovim_state::typed_refs::{
    FieldOffset, LiveBuffer, LiveWindow, LiveWindowMut, WindowRef, WindowTag, buf, win,
};

/// Zero-initialized stack storage with the size and alignment (8) of a C local (`exarg_T`,
/// `save_state_T`, `WinConfig`).
#[repr(C, align(8))]
struct Scratch<const N: usize>([u8; N]);

impl<const N: usize> Scratch<N> {
    const fn new() -> Self {
        Self([0u8; N])
    }

    fn as_ptr(&mut self) -> *mut c_void {
        self.0.as_mut_ptr().cast()
    }
}

/// `sizeof(save_state_T)`: the `save_state_T saved;` scratch.
const SAVE_STATE_SIZE: usize = 224;

/// Typed offset for `win_T.w_grid_view` (`GridView`).
const WIN_GRIDVIEW: FieldOffset<WindowTag, crate::grid::controller::View> =
    FieldOffset::new(win::GRIDVIEW.offset());

/// Typed offset for `win_T.w_config` (`WinConfig`).
const WIN_CONFIG: FieldOffset<WindowTag, crate::value::abi_types::Config> =
    FieldOffset::new(win::CONFIG.offset());

/// Safe Rust thread-local popup menu runtime state, replacing the zeroed
/// `SyncCell<PumState>` global in `popupmenu/retired.rs`.
struct PumRuntimeState {
    array: Cell<*mut PopupItem>,
    size: Cell<i32>,
    selected: Cell<i32>,
    first: Cell<i32>,
    height: Cell<i32>,
    width: Cell<i32>,
    base_width: Cell<i32>,
    kind_width: Cell<i32>,
    extra_width: Cell<i32>,
    scrollbar: Cell<i32>,
    rightleft: Cell<bool>,
    anchor_grid: Cell<i32>,
    row: Cell<i32>,
    col: Cell<i32>,
    window_row_offset: Cell<i32>,
    window_col_offset: Cell<i32>,
    left_col: Cell<i32>,
    right_col: Cell<i32>,
    above: Cell<bool>,
    visible: Cell<bool>,
    drawn: Cell<bool>,
    external: Cell<bool>,
    invalid: Cell<bool>,
}

impl PumRuntimeState {
    const fn new() -> Self {
        Self {
            array: Cell::new(ptr::null_mut()),
            size: Cell::new(0),
            selected: Cell::new(0),
            first: Cell::new(0),
            height: Cell::new(0),
            width: Cell::new(0),
            base_width: Cell::new(0),
            kind_width: Cell::new(0),
            extra_width: Cell::new(0),
            scrollbar: Cell::new(0),
            rightleft: Cell::new(false),
            anchor_grid: Cell::new(0),
            row: Cell::new(0),
            col: Cell::new(0),
            window_row_offset: Cell::new(0),
            window_col_offset: Cell::new(0),
            left_col: Cell::new(0),
            right_col: Cell::new(0),
            above: Cell::new(false),
            visible: Cell::new(false),
            drawn: Cell::new(false),
            external: Cell::new(false),
            invalid: Cell::new(false),
        }
    }

    fn is_drawn_internal(&self) -> bool {
        self.visible.get() && !self.external.get()
    }

    fn clear_first(&self) {
        self.first.set(0);
    }

    fn invalidate(&self) {
        self.invalid.set(true);
    }
}

thread_local! {
    static PUM_STATE: PumRuntimeState = const { PumRuntimeState::new() };
}

#[inline(always)]
fn pum_state<R>(f: impl FnOnce(&PumRuntimeState) -> R) -> R {
    PUM_STATE.with(f)
}
pub use crate::value::abi_types::PumWant as Want;
const TEXT_HIGHLIGHTS: [i32; 4] = [42, 41, 44, 43];
const POPUP_ZINDEX: [i32; 2] = [100, 250];
const KEYS: [i32; 11] = [
    -30059, -19709, -25707, -19453, -13053, -11773, -13309, -25853, -11517, -17917, -13565,
];
const PREVIEW_FLAGS: [u32; 2] = [8, 16];
const SCRATCH_OPTIONS: [i32; 5] = [297, 28, 29, 27, 70];
const RENDER_HIGHLIGHTS: [i32; 9] = [49, 50, 41, 45, 47, 42, 46, 48, 51];
#[inline(always)]
fn pum_want() -> *mut Want {
    globals_retired::pum_want.get().cast()
}
#[inline(always)]
fn pum_grid() -> *mut Grid {
    globals_retired::pum_grid.get().cast()
}
#[inline(always)]
fn grid_host() -> *const crate::grid::controller::GridCtl {
    &crate::grid::controller::GridCtl
}
#[inline(always)]
fn screen_host() -> *const crate::screen::Screen {
    &crate::screen::Screen
}
use crate::cursor::plines::reovim_plines_m_win as line_height;
use crate::cursor::viewport::reovim_validate_cheight as validate_height;
use crate::cursor::viewport::reovim_validate_cursor_col as validate_column;
const EXARG_SIZE: usize = 192;
const FUZZY_FLAG: u32 = 128;
const COMMAND_MODE: i32 = 8;
const REDRAW_NOT_VALID: i32 = 40;
const LOCAL_OPTION: i32 = 2;
const REDRAW_SOME_VALID: i32 = 35;

/// Computes the screen display width of a byte slice using live display width tables.
fn bytes_display_width(bytes: &[u8]) -> i32 {
    crate::grid::controller::with_width_table(|table| {
        let mut offset = 0usize;
        let mut width = 0i32;
        while offset < bytes.len() && bytes[offset] != 0 {
            let slice = &bytes[offset..];
            let cells = if slice[0] < 128 {
                i32::from(table.chartab[slice[0] as usize] & 7)
            } else {
                crate::grid::controller::slice_ptr2cells(slice, table)
            };
            width = width.wrapping_add(cells);
            offset += advance(slice).max(1);
        }
        width
    })
}
static PUM_WIDTH_SCAN_CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Dump popup menu `compute_size` width scan count if `RVI_PUM_WIDTH_STATS_PATH` is set.
pub fn dump_pum_width_stats() {
    if let Ok(path) = std::env::var("RVI_PUM_WIDTH_STATS_PATH")
        && !path.is_empty()
    {
        let count = PUM_WIDTH_SCAN_CALLS.load(std::sync::atomic::Ordering::Relaxed);
        let _ = std::fs::write(&path, format!("{{\"width_scans\":{count}}}\n"));
    }
}

static PUM_ARRAY_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

#[inline]
fn bump_pum_array_gen() -> u64 {
    PUM_ARRAY_GEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1
}

#[inline]
fn current_pum_array_gen() -> u64 {
    PUM_ARRAY_GEN.load(std::sync::atomic::Ordering::Relaxed)
}

const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

#[inline]
fn fnv1a_update(mut hash: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

/// Hashes an optional byte slice with null/length framing into FNV-1a state.
fn fnv1a_opt_bytes(mut hash: u64, bytes: Option<&[u8]>) -> u64 {
    match bytes {
        None => fnv1a_update(hash, &[0]),
        Some(b) => {
            hash = fnv1a_update(hash, &[1]);
            hash = fnv1a_update(hash, &(b.len() as u64).to_le_bytes());
            fnv1a_update(hash, b)
        }
    }
}

type PumItemSlices<'a> = (Option<&'a [u8]>, Option<&'a [u8]>, Option<&'a [u8]>);

#[derive(Clone, Copy)]
struct PumItemView<'a> {
    text: Option<&'a CStr>,
    kind: Option<&'a CStr>,
    extra: Option<&'a CStr>,
    info: Option<&'a CStr>,
    abbreviation_highlight: i32,
    kind_highlight: i32,
}

impl<'a> PumItemView<'a> {
    #[inline]
    fn field(self, field: PumItemField) -> Option<&'a CStr> {
        match field {
            PumItemField::Text => self.text,
            PumItemField::Kind => self.kind,
            PumItemField::Extra => self.extra,
        }
    }
}

fn pum_slices_fingerprint<'a>(items: impl ExactSizeIterator<Item = PumItemSlices<'a>>) -> u64 {
    let mut hash = fnv1a_update(FNV_OFFSET_BASIS, &(items.len() as u64).to_le_bytes());
    for (text, kind, extra) in items {
        hash = fnv1a_opt_bytes(hash, text);
        hash = fnv1a_opt_bytes(hash, kind);
        hash = fnv1a_opt_bytes(hash, extra);
    }
    hash
}

struct PumSizeCache {
    generation: u64,
    last_size: i32,
    fingerprint: u64,
    opts: Option<crate::unicode::DisplayWidthKey>,
    base_width: i32,
    kind_width: i32,
    extra_width: i32,
    non_ascii: std::collections::HashMap<Box<[u8]>, i32>,
}

impl PumSizeCache {
    fn new() -> Self {
        Self {
            generation: 0,
            last_size: 0,
            fingerprint: 0,
            opts: None,
            base_width: 0,
            kind_width: 0,
            extra_width: 0,
            non_ascii: std::collections::HashMap::new(),
        }
    }

    fn clear_session(&mut self) {
        self.generation = 0;
        self.last_size = 0;
        self.fingerprint = 0;
        self.non_ascii.clear();
    }

    fn lookup(
        &mut self,
        changed: bool,
        opts_key: crate::unicode::DisplayWidthKey,
        generation: u64,
        size: i32,
        fingerprint: u64,
    ) -> Option<(i32, i32, i32)> {
        if self.opts != Some(opts_key) {
            self.non_ascii.clear();
            self.generation = 0;
            self.last_size = 0;
            self.fingerprint = 0;
            self.opts = Some(opts_key);
        }
        if !changed
            && generation != 0
            && self.generation == generation
            && self.last_size == size
            && self.fingerprint == fingerprint
        {
            return Some((self.base_width, self.kind_width, self.extra_width));
        }
        None
    }

    fn store(
        &mut self,
        generation: u64,
        size: i32,
        fingerprint: u64,
        base_width: i32,
        kind_width: i32,
        extra_width: i32,
    ) {
        self.generation = generation;
        self.last_size = size;
        self.fingerprint = fingerprint;
        self.base_width = base_width;
        self.kind_width = kind_width;
        self.extra_width = extra_width;
    }
}

thread_local! {
    static PUM_SIZE_CACHE: std::cell::RefCell<PumSizeCache> =
        std::cell::RefCell::new(PumSizeCache::new());
}

const PUM_WIDTH_CACHE_MAX_ENTRIES: usize = 4096;

/// Fast printable-ASCII display width (`0x20..=0x7e` -> width == byte length).
/// Returns `None` if any control char, DEL, or non-ASCII byte is present.
#[inline]
fn ascii_printable_width_bytes(bytes: &[u8]) -> Option<i32> {
    if bytes.iter().all(|&b| (0x20..=0x7e).contains(&b)) {
        i32::try_from(bytes.len()).ok()
    } else {
        None
    }
}

#[inline]
fn cached_item_width(bytes: &[u8], has_cellwidths: bool, cache: &mut PumSizeCache) -> i32 {
    if !has_cellwidths && let Some(w) = ascii_printable_width_bytes(bytes) {
        return w;
    }
    if let Some(&w) = cache.non_ascii.get(bytes) {
        return w;
    }
    PUM_WIDTH_SCAN_CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let w = bytes_display_width(bytes);
    if cache.non_ascii.len() >= PUM_WIDTH_CACHE_MAX_ENTRIES {
        cache.non_ascii.clear();
    }
    cache.non_ascii.insert(bytes.into(), w);
    w
}

fn compute_size_cached(changed: bool) {
    pum_state(|state| {
        state.base_width.set(0);
        state.kind_width.set(0);
        state.extra_width.set(0);
        let size = state.size.get();
        if size <= 0 || state.array.get().is_null() {
            return;
        }
        // SAFETY: Width/property/grapheme callbacks only inspect tables; no editor callbacks
        // run in this scan, so options and item storage remain stable until it ends.
        let widths = unsafe { crate::value::mbyte::retired::reovim_width_options() };
        let arabic = crate::value::mbyte::arabic_shaping();
        // SAFETY: `dy_flags` is a live main-thread `u32` global.
        let uhex = unsafe {
            (*crate::startup::globals_retired::dy_flags
                .get()
                .cast_const()
                .cast::<u32>()
                & crate::unicode::DY_FLAG_UHEX)
                != 0
        };
        let opts_key = crate::unicode::DisplayWidthKey::from_options(&widths, arabic, uhex);
        let has_cellwidths = widths.count != 0;
        let generation = if changed {
            bump_pum_array_gen()
        } else {
            current_pum_array_gen()
        };
        let fingerprint = with_pum_item_views(|iter| {
            pum_slices_fingerprint(iter.map(|item| {
                (
                    item.text.map(CStr::to_bytes),
                    item.kind.map(CStr::to_bytes),
                    item.extra.map(CStr::to_bytes),
                )
            }))
        });

        let (base, kind, extra) = PUM_SIZE_CACHE.with_borrow_mut(|cache| {
            if let Some(cached) = cache.lookup(changed, opts_key, generation, size, fingerprint) {
                return cached;
            }
            let (base, kind, extra) = with_pum_item_views(|iter| {
                let (mut base, mut kind, mut extra) = (0, 0, 0);
                for item in iter {
                    if let Some(text) = item.text {
                        base = base.max(cached_item_width(text.to_bytes(), has_cellwidths, cache));
                    }
                    if let Some(text) = item.kind {
                        kind =
                            kind.max(cached_item_width(text.to_bytes(), has_cellwidths, cache) + 1);
                    }
                    if let Some(text) = item.extra {
                        extra = extra
                            .max(cached_item_width(text.to_bytes(), has_cellwidths, cache) + 1);
                    }
                }
                (base, kind, extra)
            });
            cache.store(generation, size, fingerprint, base, kind, extra);
            (base, kind, extra)
        });
        state.base_width.set(base);
        state.kind_width.set(kind);
        state.extra_width.set(extra);
    });
}

fn should_place_above(
    size: i32,
    cursor: i32,
    above: i32,
    below: i32,
    border: i32,
    p_ph: i64,
) -> bool {
    let mut height = size.min(10);
    if p_ph > 0 && (height as i64) > p_ph {
        height = p_ph as i32;
    }
    cursor + 2 + border >= below - height && cursor - above > (below - above) / 2
}

fn compute_vertical_above(
    size: i32,
    cursor: i32,
    above: i32,
    border: i32,
    p_ph: i64,
    context: i32,
) -> (i32, i32) {
    let (mut row, mut height) = if cursor >= size + context {
        (cursor - size - context, size)
    } else {
        (0, cursor - context)
    };
    if p_ph > 0 && (height as i64) > p_ph {
        row += height - p_ph as i32;
        height = p_ph as i32;
    }
    if border > 0 && border + row + height >= cursor {
        if row < 2 {
            height -= border;
        } else {
            row -= border;
        }
    }
    if above > 0 && row < above && height > above {
        row = above;
        height = cursor - above;
    }
    (row, height)
}

struct VerticalBelowInput {
    size: i32,
    cursor: i32,
    above: i32,
    below: i32,
    border: i32,
    p_ph: i64,
    cmdline_row: i32,
    context: i32,
}

fn compute_vertical_below(input: VerticalBelowInput) -> (i32, i32) {
    let mut row = input.cursor + input.context;
    let mut height = (input.below - row).min(input.size);
    if input.p_ph > 0 && (height as i64) > input.p_ph {
        height = input.p_ph as i32;
    }
    if row + height + input.border >= input.cmdline_row {
        height -= input.border;
    }
    if input.above > 0 && row < input.above && height > input.above {
        row = input.above;
        height = input.cursor - input.above;
    }
    (row, height)
}

fn compute_aligned_width(mut width: i32, p_pw: i64, p_pmw: i64, available: i32) -> (i32, bool) {
    let mut padding = true;
    if (width as i64) < p_pw {
        width = p_pw as i32;
        padding = false;
    }
    if p_pmw > 0 && (width as i64) > p_pmw {
        width = p_pmw as i32;
        padding = false;
    }
    let final_width = width + i32::from(padding && (width as i64) >= p_pw);
    (final_width, available >= final_width)
}

fn border_width_from_value(value: &[u8], none_val: &[u8], shadow_val: &[u8]) -> i32 {
    if value.is_empty() || value == none_val {
        0
    } else if value == shadow_val {
        1
    } else {
        2
    }
}

fn vertical(
    size: i32,
    target: Option<WindowRef>,
    cursor: i32,
    above: i32,
    below: i32,
    border: i32,
) {
    // SAFETY: Caller invokes on the main editor thread with valid window/global state.
    unsafe {
        pum_state(|s| {
            let p_ph = *globals_retired::p_ph.get().cast_const().cast::<i64>();
            let place_above = should_place_above(size, cursor, above, below, border, p_ph);
            s.above.set(place_above);
            let is_cmd = *globals_retired::State.get().cast_const().cast::<i32>() & COMMAND_MODE
                != 0
                && target.is_none();
            let (row, height) = if place_above {
                let context = if is_cmd {
                    0
                } else if let Some(win_ref) = target {
                    let live_win = win_ref.as_live();
                    2.min(live_win.read(win::WROW) - live_win.read(win::CLINE_ROW))
                } else {
                    0
                };
                compute_vertical_above(size, cursor, above, border, p_ph, context)
            } else {
                let context = if is_cmd {
                    0
                } else if let Some(win_ref) = target {
                    // The callback may change editor state; borrow only after it returns.
                    validate_height(win_ref.as_ptr());
                    let live_win = win_ref.as_live();
                    3.min(
                        live_win.read(win::CLINE_ROW) + live_win.read(win::CLINE_HEIGHT)
                            - live_win.read(win::WROW),
                    )
                } else {
                    0
                };
                let cmdline_row = *globals_retired::cmdline_row
                    .get()
                    .cast_const()
                    .cast::<i32>();
                compute_vertical_below(VerticalBelowInput {
                    size,
                    cursor,
                    above,
                    below,
                    border,
                    p_ph,
                    cmdline_row,
                    context,
                })
            };
            s.row.set(row);
            s.height.set(height);
        })
    }
}
#[derive(Clone, Copy, Debug)]
struct HorizontalLayoutInput {
    max: i32,
    cursor: i32,
    border: i32,
    desired: i32,
    scrollbar: i32,
    rightleft: bool,
    p_pw: i64,
    p_pmw: i64,
}

fn compute_horizontal_layout(input: HorizontalLayoutInput) -> (i32, i32) {
    let mut available = if input.rightleft {
        input.cursor - input.scrollbar + 1 - input.border
    } else {
        input.max - input.cursor - input.scrollbar - input.border
    };
    let (aligned, fits) = compute_aligned_width(input.desired, input.p_pw, input.p_pmw, available);
    if fits {
        return (input.cursor, aligned);
    }
    if available as i64 > input.p_pw {
        return (input.cursor, available);
    }
    if input.rightleft {
        available = input.max - input.scrollbar - input.border;
    } else {
        available += input.cursor;
    }
    if available as i64 > input.p_pw {
        let width = input.p_pw as i32 + 1;
        let col = if input.rightleft {
            width + input.scrollbar + input.border
        } else {
            input.max - width - input.scrollbar - input.border
        };
        return (col, width);
    }
    let col = if input.rightleft { input.max - 1 } else { 0 };
    let width = input.max - input.scrollbar - input.border;
    (col, width)
}

#[inline]
fn decode_align_order(flags: u32) -> [i32; 3] {
    if flags == 0 {
        [0, 1, 2]
    } else {
        [
            (flags / 100) as i32,
            ((flags / 10) % 10) as i32,
            (flags % 10) as i32,
        ]
    }
}

#[inline]
fn is_printable_ascii_bytes(bytes: &[u8]) -> bool {
    bytes.iter().all(|b| (b' '..=b'~').contains(b))
}

#[derive(Clone, Copy, Debug)]
struct MousePopupInput {
    row: i32,
    col: i32,
    max_row: i32,
    max_col: i32,
    size: i32,
    height: i32,
    base_width: i32,
    minimum_width: i32,
    border: i32,
    rightleft: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct MousePopupLayout {
    above: bool,
    row: i32,
    col: i32,
    height: i32,
    width: i32,
}

fn compute_mouse_popup_layout(input: MousePopupInput) -> MousePopupLayout {
    let (above, row, mut height) = if input.max_row - input.row > input.size + input.border
        || input.max_row - input.row > input.row
    {
        let r = input.row + 1;
        let h = if input.height + input.border > input.max_row - r {
            input.max_row - r - input.border
        } else {
            input.height
        };
        (false, r, h)
    } else {
        let mut r = input.row - input.size - input.border;
        let mut h = input.height;
        if r < 0 {
            h += r;
            r = 0;
        }
        (true, r, h)
    };
    let wanted = (input.base_width + input.border).min(input.minimum_width + input.border);
    let (col, mut width) = if input.rightleft {
        let c = if input.col + 1 >= input.base_width + input.border
            || input.col + 1 > input.minimum_width + input.border
        {
            input.col
        } else {
            wanted - 1
        };
        (c, c + 1 - input.border)
    } else {
        let c = if input.max_col - input.col >= input.base_width + input.border
            || input.max_col - input.col > input.minimum_width + input.border
        {
            input.col
        } else {
            input.max_col - wanted
        };
        (c, input.max_col - c - input.border)
    };
    width = width.min(input.base_width + 1);
    let _ = &mut height;
    MousePopupLayout {
        above,
        row,
        col,
        height,
        width,
    }
}

#[inline]
fn select_mouse_in_grid(row: i32, border: i32, height: i32) -> i32 {
    let item = row - i32::from(border == 2);
    if item >= 0 && item < height { item } else { -1 }
}

#[derive(Clone, Copy, Debug)]
struct MouseAnchorBounds {
    pum_row: i32,
    height: i32,
    left_col: i32,
    right_col: i32,
    win_row_offset: i32,
    win_col_offset: i32,
}

impl MouseAnchorBounds {
    #[inline]
    fn hit_test(self, row: i32, col: i32) -> Option<i32> {
        if col < self.left_col - self.win_col_offset || col >= self.right_col - self.win_col_offset
        {
            return None;
        }
        let index = row - (self.pum_row - self.win_row_offset);
        if index < 0 || index >= self.height {
            None
        } else {
            Some(index)
        }
    }
}

fn horizontal(target: Option<WindowRef>, cursor: i32, border: i32) {
    // SAFETY: `pum_state()`, global `Columns`/`p_pw`/`p_pmw`, and optional `target` window are live.
    unsafe {
        pum_state(|s| {
            let max =
                (*globals_retired::Columns.get().cast_const().cast::<i32>()).max(match target {
                    None => 0,
                    Some(win_ref) => {
                        let live_win = win_ref.as_live();
                        live_win.read(win::COL) + live_win.read(win::VIEW_WIDTH)
                    }
                });
            let (col, width) = compute_horizontal_layout(HorizontalLayoutInput {
                max,
                cursor,
                border,
                desired: s.base_width.get() + s.kind_width.get() + s.extra_width.get(),
                scrollbar: s.scrollbar.get(),
                rightleft: s.rightleft.get(),
                p_pw: *globals_retired::p_pw.get().cast_const().cast::<i64>(),
                p_pmw: *globals_retired::p_pmw.get().cast_const().cast::<i64>(),
            });
            s.col.set(col);
            s.width.set(width);
        })
    }
}
fn border_width() -> i32 {
    // SAFETY: `popup_border` and `opt_winborder_values` hold valid NUL-terminated C strings.
    unsafe {
        let value = crate::options::bytes(*crate::options::host::popup_border());
        let none_val = crate::options::bytes(globals_retired::opt_winborder_values[7].0);
        let shadow_val = crate::options::bytes(globals_retired::opt_winborder_values[3].0);
        border_width_from_value(value, none_val, shadow_val)
    }
}
fn window_attribute(kind: i32) -> i32 {
    let local = crate::value::window::host::curwin_live()
        .map_or(ptr::null_mut(), |w| w.read(win::NS_HL_ATTR));
    // SAFETY: Main-thread highlight attribute table and optional window-local table are live.
    unsafe {
        let attrs = if !local.is_null() && *crate::highlight::core::ns_fast() < 0 {
            local
        } else {
            *crate::highlight::core::active_attributes()
        };
        *attrs.offset(kind as isize)
    }
}
use crate::highlight::core::hl_combine_attr as combine;
thread_local! {
    /// Per-cell attributes of the row segment being drawn. `text_attrs` refills it for
    /// each segment instead of allocating an array per drawn row.
    static ROW_ATTRS: core::cell::RefCell<Vec<i32>> = const { core::cell::RefCell::new(Vec::new()) };
    /// Copy of a printable-ASCII segment, which `transstr` would return unchanged.
    static ROW_TEXT: core::cell::RefCell<Vec<u8>> = const { core::cell::RefCell::new(Vec::new()) };
    /// Scratch buffer for grapheme-cluster-reversed RTL segments.
    static ROW_REVERSED: core::cell::RefCell<Vec<u8>> = const { core::cell::RefCell::new(Vec::new()) };
}
/// Translates `segment` into `row_text` with trailing NUL, returning the non-NUL byte length:
/// printable ASCII copies directly; non-ASCII/control bytes invoke `translate_fallback`.
fn translate_segment_with(
    segment: &[u8],
    row_text: &mut Vec<u8>,
    translate_fallback: impl FnOnce(&mut Vec<u8>) -> usize,
) -> usize {
    if is_printable_ascii_bytes(segment) {
        row_text.clear();
        row_text.extend_from_slice(segment);
        row_text.push(0);
        return segment.len();
    }
    let len = translate_fallback(row_text).min(row_text.len().saturating_sub(1));
    if !row_text.is_empty() {
        row_text[len] = 0;
    }
    len
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PumItemField {
    Text,
    Kind,
    Extra,
}

impl PumItemField {
    #[inline]
    const fn from_raw(kind: i32) -> Option<Self> {
        match kind {
            0 => Some(Self::Text),
            1 => Some(Self::Kind),
            2 => Some(Self::Extra),
            _ => None,
        }
    }
}

#[derive(Clone, Copy)]
struct PumMatchAttrs {
    kind: i32,
    normal: i32,
    normal_match: i32,
    selected_match: i32,
}

#[inline]
fn compute_match_attr(
    is_matched: bool,
    is_selected: bool,
    palette: PumMatchAttrs,
    user: i32,
    combine_fn: impl Fn(i32, i32) -> i32,
) -> i32 {
    let mut attr = palette.kind;
    if is_matched {
        attr = if is_selected {
            palette.selected_match
        } else {
            palette.normal_match
        };
        attr = combine_fn(palette.normal_match, attr);
        attr = combine_fn(palette.kind, attr);
    }
    attr = combine_fn(palette.normal, attr);
    if user > 0 {
        attr = combine_fn(attr, user);
    }
    attr
}

#[inline]
fn cell_attr_index(col: i32, start: i32, cells: i32, rightleft: bool) -> isize {
    if rightleft {
        (start + cells - col - 1) as isize
    } else {
        (col - start) as isize
    }
}

fn step_menu_selection(current: i32, is_non_empty: &[bool], delta: i32) -> i32 {
    let mut idx = current;
    if delta < 0 {
        while idx > 0 {
            idx -= 1;
            if is_non_empty[idx as usize] {
                break;
            }
        }
    } else if delta > 0 {
        let max = is_non_empty.len() as i32 - 1;
        while idx < max {
            idx += 1;
            if is_non_empty[idx as usize] {
                break;
            }
        }
    }
    idx
}

#[inline]
fn fold_codepoint(ch: i32) -> i32 {
    crate::text_unicode::fold_with(ch, |c| {
        let mut out = 0i32;
        (crate::utf8proc::casefold_into(c, core::slice::from_mut(&mut out)) == 1).then_some(out)
    })
}

#[inline]
fn read_utf_adv_slice(bytes: &mut &[u8]) -> i32 {
    let Some(&first) = bytes.first() else {
        return 0;
    };
    if first == 0 {
        return 0;
    }
    if first < 128 {
        *bytes = &bytes[1..];
        return i32::from(first);
    }
    let Some((k, c)) = crate::utf8::decode_bounded_slice(bytes) else {
        return -1;
    };
    if k == 1 || c < 0 {
        return -1;
    }
    if c != i32::from(first) || (c == 0xc3 && bytes[1] == 0x83) {
        *bytes = &bytes[k..];
        c
    } else {
        -1
    }
}

fn utf_compare_casefold_eq(mut a_slice: &[u8], mut b_slice: &[u8]) -> bool {
    let (ca, cb) = loop {
        let ca = read_utf_adv_slice(&mut a_slice);
        let cb = read_utf_adv_slice(&mut b_slice);
        if ca <= 0 || cb <= 0 {
            break (ca, cb);
        }
        if ca != cb && fold_codepoint(ca) != fold_codepoint(cb) {
            return false;
        }
    };
    if ca == 0 || cb == 0 {
        return ca == cb;
    }
    let mut buf = [0u8; 6];
    if ca != -1 && cb == -1 {
        let len = reovim_base::unicode::char2bytes_slice(fold_codepoint(ca), &mut buf);
        &buf[..len] == b_slice
    } else if cb != -1 && ca == -1 {
        let len = reovim_base::unicode::char2bytes_slice(fold_codepoint(cb), &mut buf);
        a_slice == &buf[..len]
    } else {
        a_slice == b_slice
    }
}

fn fill_text_attrs(
    text: &CStr,
    leader: &CStr,
    in_fuzzy: bool,
    unmatched_attr: i32,
    matched_attr: i32,
) -> bool {
    let text_bytes = text.to_bytes();
    let leader_bytes = leader.to_bytes();
    let width = bytes_display_width(text_bytes) as usize;
    if in_fuzzy && !fuzzy_positions(text, leader) {
        return false;
    }
    let leader_length = leader_bytes.len();
    let mut matched_length = -1;
    crate::grid::controller::with_width_table(|table| {
        ROW_ATTRS.with_borrow_mut(|attrs_row| {
            attrs_row.clear();
            attrs_row.resize(width, 0);
            ROW_POSITIONS.with_borrow(|positions| {
                let mut offset = 0usize;
                let mut cell_index = 0usize;
                let mut character_position = 0u32;
                while offset < text_bytes.len() {
                    let tail = &text_bytes[offset..];
                    let is_matched = if in_fuzzy {
                        positions.contains(&character_position)
                    } else {
                        if matched_length < 0
                            && utf_compare_casefold_eq(
                                &tail[..leader_length.min(tail.len())],
                                leader_bytes,
                            )
                        {
                            matched_length = leader_length as i32;
                        }
                        if matched_length > 0 {
                            matched_length -= 1;
                            true
                        } else {
                            false
                        }
                    };
                    let attr = if is_matched {
                        matched_attr
                    } else {
                        unmatched_attr
                    };
                    let cells =
                        crate::grid::controller::slice_ptr2cells(tail, table).max(0) as usize;
                    let end = (cell_index + cells).min(attrs_row.len());
                    attrs_row[cell_index..end].fill(attr);
                    cell_index += cells;
                    offset += advance(tail).max(1);
                    character_position = character_position.wrapping_add(1);
                }
            });
        });
    });
    true
}

/// Fills `ROW_ATTRS` with the attribute of each cell of `text` and returns `true`;
/// returns `false` when the row has no match highlight.
fn text_attrs(text: &CStr, kind: i32, user: i32) -> bool {
    let [selected, normal, selected_match, normal_match] = TEXT_HIGHLIGHTS;
    if text.to_bytes().is_empty() || (kind != selected && kind != normal) {
        return false;
    }
    // SAFETY: highlight/completion globals and leader C string are live on the main thread.
    let (leader, in_fuzzy, unmatched_attr, matched_attr) = unsafe {
        if window_attribute(selected_match) == window_attribute(selected)
            && window_attribute(normal_match) == window_attribute(normal)
        {
            return false;
        }
        let command = *globals_retired::State.get().cast_const().cast::<i32>() & COMMAND_MODE != 0;
        let leader_ptr = if command {
            crate::completion::boundary::reovim_cmdline_compl_pattern()
        } else {
            crate::input::complete::tail::reovim_ins_compl_leader()
        };
        if leader_ptr.is_null() || *leader_ptr == 0 {
            return false;
        }
        let leader = CStr::from_ptr(leader_ptr.cast());
        let in_fuzzy = if command {
            crate::completion::boundary::reovim_cmdline_compl_is_fuzzy()
        } else {
            crate::input::complete::tail::reovim_get_cot_flags() & FUZZY_FLAG != 0
        };
        let is_selected = kind == selected;
        let palette = PumMatchAttrs {
            kind: window_attribute(kind),
            normal: window_attribute(normal),
            normal_match: window_attribute(normal_match),
            selected_match: window_attribute(selected_match),
        };
        let unmatched = compute_match_attr(false, is_selected, palette, user, |a, b| combine(a, b));
        let matched = compute_match_attr(true, is_selected, palette, user, |a, b| combine(a, b));
        (leader, in_fuzzy, unmatched, matched)
    };
    fill_text_attrs(text, leader, in_fuzzy, unmatched_attr, matched_attr)
}
/// Rows whose fuzzy match positions were computed for `leader`. Moving the selection
/// redraws the same rows with the same leader, so each row is matched once per leader.
struct FuzzyRows {
    leader: Vec<u8>,
    rows: Vec<(Vec<u8>, Option<Vec<u32>>)>,
}
thread_local! {
    static FUZZY_ROWS: core::cell::RefCell<FuzzyRows> =
        const { core::cell::RefCell::new(FuzzyRows { leader: Vec::new(), rows: Vec::new() }) };
    /// Fuzzy match positions of the row `text_attrs` is filling.
    static ROW_POSITIONS: core::cell::RefCell<Vec<u32>> = const { core::cell::RefCell::new(Vec::new()) };
}
/// Puts the fuzzy match positions of `text` against `leader` in `ROW_POSITIONS`;
/// false when `text` does not match.
fn fuzzy_positions(text: &CStr, leader: &CStr) -> bool {
    let text_bytes = text.to_bytes();
    let leader_bytes = leader.to_bytes();
    FUZZY_ROWS.with_borrow_mut(|cache| {
        if cache.leader != leader_bytes || cache.rows.len() >= 256 {
            cache.leader.clear();
            cache.leader.extend_from_slice(leader_bytes);
            cache.rows.clear();
        }
        let index = match cache.rows.iter().position(|(row, _)| row == text_bytes) {
            Some(index) => index,
            None => {
                // SAFETY: `text` and `leader` are valid NUL-terminated `&CStr`s; `reovim_fuzzy_match_str_with_pos` returns null or a heap `GArray` of `u32` positions.
                let positions = unsafe {
                    let matches = reovim_display::fuzzy::reovim_fuzzy_match_str_with_pos(
                        text.as_ptr().cast::<u8>().cast_mut(),
                        leader.as_ptr().cast(),
                    );
                    (!matches.is_null()).then(|| {
                        let found = core::slice::from_raw_parts(
                            (*matches).data.cast::<u32>(),
                            (*matches).len as usize,
                        )
                        .to_vec();
                        crate::garray::reovim_ga_clear(matches);
                        crate::allocation::reovim_xfree(matches.cast());
                        found
                    })
                };
                cache.rows.push((text_bytes.to_vec(), positions));
                cache.rows.len() - 1
            }
        };
        let Some(found) = &cache.rows[index].1 else {
            return false;
        };
        ROW_POSITIONS.with_borrow_mut(|row| {
            row.clear();
            row.extend_from_slice(found);
        });
        true
    })
}
fn grid_puts_with_attrs(mut col: i32, cells: i32, text_bytes: &[u8], limit: i32, attrs: &[i32]) {
    let start = col;
    let max_bytes = if limit < 0 {
        text_bytes.len()
    } else {
        text_bytes.len().min(limit as usize)
    };
    let rightleft = pum_state(|s| s.rightleft.get());
    crate::grid::controller::with_width_table(|table| {
        let mut offset = 0usize;
        while offset < max_bytes {
            let slice = &text_bytes[offset..];
            let length = advance(slice);
            if length == 0 {
                break;
            }
            let index = cell_attr_index(col, start, cells, rightleft);
            let attr = usize::try_from(index)
                .ok()
                .and_then(|i| attrs.get(i))
                .copied()
                .unwrap_or(0);
            crate::grid::controller::grid_line_puts_slice(col, &slice[..length], true, attr);
            col += crate::grid::controller::slice_ptr2cells(slice, table);
            offset += length;
        }
    });
}
fn align_order() -> [i32; 3] {
    // SAFETY: `cia_flags` is a live main-thread `u32` global.
    let flags = unsafe { *globals_retired::cia_flags.get().cast_const().cast::<u32>() };
    decode_align_order(flags)
}
fn with_pum_item_views<R>(
    f: impl FnOnce(&mut dyn ExactSizeIterator<Item = PumItemView<'_>>) -> R,
) -> R {
    let (ptr, len) = pum_state(|s| (s.array.get(), s.size.get().max(0) as usize));
    if ptr.is_null() || len == 0 {
        return f(&mut core::iter::empty());
    }
    // SAFETY: `state.array` is valid for `state.size` items and each non-null string pointer is a valid NUL-terminated C string.
    unsafe {
        let items = core::slice::from_raw_parts(ptr, len);
        let mut iter = items.iter().map(|item| PumItemView {
            text: (!item.text.is_null()).then(|| CStr::from_ptr(item.text.cast())),
            kind: (!item.kind.is_null()).then(|| CStr::from_ptr(item.kind.cast())),
            extra: (!item.extra.is_null()).then(|| CStr::from_ptr(item.extra.cast())),
            info: (!item.info.is_null()).then(|| CStr::from_ptr(item.info.cast())),
            abbreviation_highlight: item.abbreviation_highlight,
            kind_highlight: item.kind_highlight,
        });
        f(&mut iter)
    }
}
fn with_pum_item<R>(index: i32, f: impl FnOnce(Option<PumItemView<'_>>) -> R) -> R {
    let Ok(idx) = usize::try_from(index) else {
        return f(None);
    };
    with_pum_item_views(|iter| f(iter.nth(idx)))
}
fn with_pum_item_field<R>(index: i32, kind: i32, f: impl FnOnce(Option<&CStr>) -> R) -> R {
    let Some(field) = PumItemField::from_raw(kind) else {
        return f(None);
    };
    with_pum_item(index, |item| f(item.and_then(|view| view.field(field))))
}
fn has_pum_item_field(index: i32, kind: i32) -> bool {
    with_pum_item_field(index, kind, |field| field.is_some())
}
fn user_attribute(index: i32, kind: i32, attr: i32) -> i32 {
    if !(0..2).contains(&kind) {
        return attr;
    }
    let user = with_pum_item(index, |item| {
        item.map_or(0, |view| {
            [view.abbreviation_highlight, view.kind_highlight][kind as usize]
        })
    });
    if user > 0 {
        // SAFETY: highlight core is initialized on the main editor thread.
        unsafe { crate::highlight::core::abi::reovim_hlcore_hl_combine_attr(attr, user) }
    } else {
        attr
    }
}
fn check_clear() {
    pum_state(|s| {
        if s.visible.get() || !s.drawn.get() {
            return;
        }
        // SAFETY: Runs on the main editor thread with live `pum_grid()`, UI extensions, and compositor.
        unsafe {
            if s.external.get() {
                crate::ui::retired::ui_call_popupmenu_hide();
            } else {
                crate::compositor::reovim_ui_comp_remove_grid(pum_grid());
                if crate::ui::reovim_ui_has(6) {
                    crate::ui::retired::ui_call_win_close((*pum_grid()).handle as i64);
                    crate::ui::retired::ui_call_grid_destroy((*pum_grid()).handle as i64);
                }
                crate::grid::controller::abi::reovim_grid_grid_free(pum_grid());
            }
            s.drawn.set(false);
            s.external.set(false);
            let preview = crate::value::window::reovim_win_float_find_preview();
            if !preview.is_null() {
                crate::value::window::reovim_win_close(preview, false, false);
            }
        }
    });
}
fn undisplay(immediate: bool) {
    bump_pum_array_gen();
    PUM_SIZE_CACHE.with_borrow_mut(|cache| cache.clear_session());
    pum_state(|s| s.visible.set(false));
    pum_state(|s| s.array.set(ptr::null_mut()));
    // SAFETY: `must_redraw_pum` is a live main-thread `bool` global.
    unsafe { *globals_retired::must_redraw_pum.get().cast::<bool>() = false };
    if immediate {
        check_clear();
    }
}
fn ext_select(item: i32, insert: bool, finish: bool) {
    if !pum_state(|s| s.visible.get()) || item < -1 || item >= pum_state(|s| s.size.get()) {
        return;
    }
    // SAFETY: `pum_want()` points to the live main-thread `PumWant` global.
    unsafe {
        (*pum_want()).active = true;
        (*pum_want()).item = item;
        (*pum_want()).insert = insert;
        (*pum_want()).finish = finish;
    }
}
fn height() -> i32 {
    if pum_state(|s| s.external.get()) {
        let height = crate::ui::reovim_ui_pum_get_height();
        if height != 0 {
            return height;
        }
    }
    pum_state(|s| s.height.get())
}
fn position_at_mouse(minimum_width: i32) {
    // SAFETY: Main-thread `Rows`/`Columns`, mouse globals, `pum_grid()`, and window list are live.
    unsafe {
        pum_state(|s| {
            let (mut max_row, mut max_col) = (
                *globals_retired::Rows.get().cast_const().cast::<i32>(),
                *globals_retired::Columns.get().cast_const().cast::<i32>(),
            );
            let (mut grid, mut row, mut col) = (
                reovim_base::editor_globals::mouse_grid(),
                reovim_base::editor_globals::mouse_row(),
                reovim_base::editor_globals::mouse_col(),
            );
            s.window_row_offset.set(0);
            s.window_col_offset.set(0);
            if crate::ui::reovim_ui_has(6) && grid == 0 {
                crate::cursor::mouse::reovim_mouse_find_win_outer(&mut grid, &mut row, &mut col);
            }
            if grid > 1 {
                let window = crate::grid::controller::get_win_by_grid_handle(grid);
                if let Some(win) = WindowRef::from_raw(window) {
                    let live_win = win.as_live();
                    let wr = live_win.read(win::ROW);
                    let wc = live_win.read(win::COL);
                    row += wr;
                    col += wc;
                    s.window_row_offset.set(wr);
                    s.window_col_offset.set(wc);
                    let height = live_win.read(win::VIEW_HEIGHT);
                    let width = live_win.read(win::VIEW_WIDTH);
                    if height > 0 || width > 0 {
                        max_row = (*globals_retired::Rows.get().cast_const().cast::<i32>() - wr)
                            .max(wr + height);
                        max_col = (*globals_retired::Columns.get().cast_const().cast::<i32>() - wc)
                            .max(wc + width);
                    }
                }
            }
            if (*pum_grid()).handle != 0 && grid == (*pum_grid()).handle {
                row += s.row.get();
                col += s.left_col.get();
            } else {
                s.anchor_grid.set(grid);
            }
            let layout = compute_mouse_popup_layout(MousePopupInput {
                row,
                col,
                max_row,
                max_col,
                size: s.size.get(),
                height: s.height.get(),
                base_width: s.base_width.get(),
                minimum_width,
                border: border_width(),
                rightleft: s.rightleft.get(),
            });
            s.above.set(layout.above);
            s.row.set(layout.row);
            s.col.set(layout.col);
            s.height.set(layout.height);
            s.width.set(layout.width);
        })
    }
}
fn select_mouse() {
    // SAFETY: `pum_state()`, `pum_grid()`, and mouse globals are live; `array` has at least `height` entries.
    unsafe {
        pum_state(|s| {
            let (mut grid, mut row, mut col) = (
                reovim_base::editor_globals::mouse_grid(),
                reovim_base::editor_globals::mouse_row(),
                reovim_base::editor_globals::mouse_col(),
            );
            if grid == 0 {
                crate::cursor::mouse::reovim_mouse_find_win_outer(&mut grid, &mut row, &mut col);
            }
            if grid == (*pum_grid()).handle {
                s.selected
                    .set(select_mouse_in_grid(row, border_width(), s.height.get()));
                return;
            }
            if grid != s.anchor_grid.get() {
                s.selected.set(-1);
                return;
            }
            let bounds = MouseAnchorBounds {
                pum_row: s.row.get(),
                height: s.height.get(),
                left_col: s.left_col.get(),
                right_col: s.right_col.get(),
                win_row_offset: s.window_row_offset.get(),
                win_col_offset: s.window_col_offset.get(),
            };
            match bounds.hit_test(row, col) {
                None => s.selected.set(-1),
                Some(index) => {
                    if with_pum_item_field(index, 0, |f| {
                        f.is_some_and(|c| !c.to_bytes().is_empty())
                    }) {
                        s.selected.set(index);
                    }
                }
            }
        })
    }
}
fn ui_flush() {
    pum_state(|s| {
        if !s.drawn.get() || s.external.get() {
            return;
        }
        // SAFETY: Main-thread `pum_grid()` and UI extensions are live.
        unsafe {
            let grid = pum_grid();
            if crate::ui::reovim_ui_has(6)
                && (*grid).handle != 0
                && (*grid).pending_comp_index_update
            {
                let anchor = if s.above.get() { c"SW" } else { c"NW" };
                let offset = if s.above.get() { -s.height.get() } else { 0 };
                pum_float_position(
                    (*grid).handle as i64,
                    -1,
                    crate::decoration::ApiString {
                        data: anchor.as_ptr().cast_mut().cast(),
                        size: 2,
                    },
                    s.anchor_grid.get() as i64,
                    (s.row.get() - offset - s.window_row_offset.get()) as f64,
                    (s.left_col.get() - s.window_col_offset.get()) as f64,
                    false,
                    (*grid).zindex as i64,
                    (*grid).comp_index as i32 as i64,
                    (*grid).comp_row as i64,
                    (*grid).comp_col as i64,
                );
                (*grid).pending_comp_index_update = false;
            }
        }
    });
}
pub fn reovim_pum_set_event_info(dictionary: Option<&mut crate::value::Dict>) {
    let Some(dictionary) = dictionary else {
        return;
    };
    let dictionary: *mut crate::value::Dict = dictionary;
    pum_state(|s| {
        if !s.visible.get() {
            return;
        }
        // SAFETY: `dictionary` is a valid mutable `Dict`; UI pum query runs on the main thread.
        unsafe {
            let (mut width, mut height, mut row, mut col) = (0.0, 0.0, 0.0, 0.0);
            if !crate::ui::reovim_ui_pum_get_pos(&mut width, &mut height, &mut row, &mut col) {
                width = s.width.get() as f64;
                height = s.height.get() as f64;
                row = s.row.get() as f64;
                col = s.col.get() as f64;
            }
            crate::value::reovim_tv_dict_add_float(
                dictionary,
                c"height".as_ptr().cast(),
                6,
                height,
            );
            crate::value::reovim_tv_dict_add_float(dictionary, c"width".as_ptr().cast(), 5, width);
            crate::value::reovim_tv_dict_add_float(dictionary, c"row".as_ptr().cast(), 3, row);
            crate::value::reovim_tv_dict_add_float(dictionary, c"col".as_ptr().cast(), 3, col);
            crate::value::reovim_tv_dict_add_nr(
                dictionary,
                c"size".as_ptr().cast(),
                4,
                s.size.get() as i64,
            );
            crate::value::reovim_tv_dict_add_bool(
                dictionary,
                c"scrollbar".as_ptr().cast(),
                9,
                i32::from(s.scrollbar.get() != 0),
            );
        }
    });
}
fn execute_menu(menu: &mut crate::menu::ownership::Menu, mode: i32) {
    // SAFETY: `menu` is a live `Menu` tree on the main editor thread.
    unsafe {
        let mut index = 0;
        let mut entry = menu.children;
        while !entry.is_null() {
            if (*entry).modes & (*entry).enabled & mode != 0 {
                let current = index;
                index += 1;
                if current == pum_state(|s| s.selected.get()) {
                    let mut eap = Scratch::<EXARG_SIZE>::new();
                    let mut saved = Scratch::<SAVE_STATE_SIZE>::new();
                    crate::menu::execution::reovim_execute_menu(
                        eap.as_ptr(),
                        entry,
                        -1,
                        saved.as_ptr(),
                    );
                    break;
                }
            }
            entry = (*entry).next;
        }
    }
}
fn show_external<'a>(
    entries: impl ExactSizeIterator<Item = PumItemView<'a>>,
    selected: i32,
    row: i32,
    col: i32,
) {
    use crate::decoration::{ApiData, ApiObject, ApiString};
    // SAFETY: Main-thread arena allocation and `PumItemView` string pointers remain live through `ui_call_popupmenu_show`.
    unsafe {
        let mut arena = crate::ui::Arena {
            current_block: ptr::null_mut(),
            position: 0,
            size: 0,
        };
        let count = entries.len();
        let mut items = crate::options::host::cmdline_arena_array(&mut arena, count);
        if count > 0 {
            let dst_items = core::slice::from_raw_parts_mut(items.items, count);
            for (dst, entry) in dst_items.iter_mut().zip(entries) {
                let mut fields = crate::options::host::cmdline_arena_array(&mut arena, 4);
                let dst_fields = core::slice::from_raw_parts_mut(fields.items, 4);
                for (slot, text) in
                    dst_fields
                        .iter_mut()
                        .zip([entry.text, entry.kind, entry.extra, entry.info])
                {
                    let (data, size) = match text {
                        None => (ptr::null_mut(), 0),
                        Some(cstr) => (cstr.as_ptr().cast_mut().cast(), cstr.to_bytes().len()),
                    };
                    *slot = ApiObject {
                        kind: 4,
                        data: ApiData {
                            string: ApiString { data, size },
                        },
                    };
                }
                fields.size = 4;
                *dst = ApiObject {
                    kind: 5,
                    data: ApiData { array: fields },
                };
            }
            items.size = count;
        }
        crate::ui::retired::ui_call_popupmenu_show(
            items,
            selected as i64,
            row as i64,
            col as i64,
            pum_state(|s| s.anchor_grid.get()) as i64,
        );
        let memory = crate::options::host::cmdline_arena_finish(&mut arena);
        crate::options::host::cmdline_arena_free(memory);
    }
}
/// # Safety
/// `array` must point to `size` initialized `PopupItem`s (when `size > 0`) on the main editor thread.
pub unsafe fn reovim_pum_display(
    array: *mut PopupItem,
    size: i32,
    selected: i32,
    changed: bool,
    start: i32,
) {
    // SAFETY: Caller passes `array` valid for `size` `PopupItem`s on the main editor thread.
    unsafe {
        pum_state(|state| {
            let grids = &*grid_host();
            if !state.visible.get() {
                state.external.set(
                    crate::ui::reovim_ui_has(1)
                        || (*globals_retired::State.get().cast_const().cast::<i32>()
                            & COMMAND_MODE
                            != 0
                            && crate::ui::reovim_ui_has(3)),
                );
            }
            state.rightleft.set(
                *globals_retired::State.get().cast_const().cast::<i32>() & COMMAND_MODE == 0
                    && crate::value::window::host::curwin_live()
                        .expect("live curwin")
                        .read(win::RIGHTLEFT)
                        != 0,
            );
            let border = border_width();
            let mut repeat = 0;
            loop {
                state.visible.set(true);
                state.drawn.set(true);
                validate_column(*crate::value::window::host::current_win());
                let current = crate::value::window::host::curwin_live().expect("live curwin");
                let command =
                    *globals_retired::State.get().cast_const().cast::<i32>() & COMMAND_MODE != 0;
                let mut above = 0;
                let mut below = (*globals_retired::cmdline_row
                    .get()
                    .cast_const()
                    .cast::<i32>())
                .max(current.read(win::ROW) + current.read(win::VIEW_HEIGHT));
                if command {
                    below = *globals_retired::cmdline_row
                        .get()
                        .cast_const()
                        .cast::<i32>();
                }
                let target = if command {
                    *globals_retired::cmdline_win
                        .get()
                        .cast_const()
                        .cast::<*mut c_void>()
                } else {
                    current.as_ptr()
                };
                state.window_row_offset.set(0);
                state.window_col_offset.set(0);
                let mut row;
                let mut col;
                if command {
                    let command_window = LiveWindow::from_raw(
                        *globals_retired::cmdline_win
                            .get()
                            .cast_const()
                            .cast::<*mut c_void>(),
                    );
                    let external_command = crate::ui::reovim_ui_has(0);
                    row = if let Some(cw) = command_window {
                        cw.read(win::WROW)
                    } else if external_command {
                        0
                    } else {
                        *globals_retired::cmdline_row
                            .get()
                            .cast_const()
                            .cast::<i32>()
                    };
                    col = (if let Some(cw) = command_window {
                        cw.read(WIN_CONFIG).cmdline_offset
                    } else {
                        0
                    }) + start;
                    col %= if let Some(cw) = command_window {
                        cw.read(win::VIEW_WIDTH)
                    } else {
                        *globals_retired::Columns.get().cast_const().cast::<i32>()
                    };
                    state.anchor_grid.set(if external_command { -1 } else { 1 });
                } else {
                    row = current.read(win::WROW);
                    col = if state.rightleft.get() {
                        current.read(win::VIEW_WIDTH) - current.read(win::WCOL) - 1
                    } else {
                        current.read(win::WCOL)
                    };
                }
                if let Some(target_live) = LiveWindow::from_raw(target) {
                    let view = target_live.read(WIN_GRIDVIEW);
                    state.anchor_grid.set((*view.target).handle);
                    row += view.row;
                    col += view.col;
                    if view.target != grids.default() {
                        row += target_live.read(win::ROW);
                        col += target_live.read(win::COL);
                        if !crate::ui::reovim_ui_has(6) {
                            state.anchor_grid.set(1);
                        } else {
                            state.window_row_offset.set(target_live.read(win::ROW));
                            state.window_col_offset.set(target_live.read(win::COL));
                        }
                    }
                }
                if state.external.get() {
                    if changed {
                        let entries = if array.is_null() || size <= 0 {
                            &[][..]
                        } else {
                            core::slice::from_raw_parts(array, size as usize)
                        };
                        let views = entries.iter().map(|item| PumItemView {
                            text: (!item.text.is_null()).then(|| CStr::from_ptr(item.text.cast())),
                            kind: (!item.kind.is_null()).then(|| CStr::from_ptr(item.kind.cast())),
                            extra: (!item.extra.is_null())
                                .then(|| CStr::from_ptr(item.extra.cast())),
                            info: (!item.info.is_null()).then(|| CStr::from_ptr(item.info.cast())),
                            abbreviation_highlight: item.abbreviation_highlight,
                            kind_highlight: item.kind_highlight,
                        });
                        show_external(
                            views,
                            selected,
                            row - state.window_row_offset.get(),
                            col - state.window_col_offset.get(),
                        );
                    } else {
                        crate::ui::retired::ui_call_popupmenu_select(selected as i64);
                        return;
                    }
                }
                // Read tab/window links after UI callbacks, which may reenter the editor.
                let mut preview_win = crate::value::window::host::firstwin_live();
                while let Some(w) = preview_win {
                    if w.read(win::PREVIEW) != 0 {
                        break;
                    }
                    preview_win = w.next();
                }
                if let Some(preview_ref) = preview_win {
                    let current = crate::value::window::host::curwin_live().expect("live curwin");
                    let preview_row = preview_ref.read(win::ROW);
                    let current_row = current.read(win::ROW);
                    if preview_row < current_row {
                        above = preview_row + preview_ref.read(win::HEIGHT);
                    } else if preview_row > current_row + current.read(win::HEIGHT) {
                        below = preview_row;
                    }
                }
                let target_ref = WindowRef::from_raw(target);
                vertical(size, target_ref, row, above, below, border);
                if border == 0 && (state.height.get() < 1 || (state.height.get() == 1 && size > 1))
                {
                    return;
                }
                state.array.set(array);
                state.size.set(size);
                if state.external.get() {
                    return;
                }
                if repeat == 0 {
                    compute_size_cached(changed);
                }
                state.scrollbar.set(i32::from(state.height.get() < size));
                horizontal(target_ref, col, border);
                if !set_selected(selected, repeat) {
                    break;
                }
                repeat += 1;
                if repeat > 2 {
                    break;
                }
            }
            (*pum_grid()).zindex = POPUP_ZINDEX[usize::from(
                *globals_retired::State.get().cast_const().cast::<i32>() & COMMAND_MODE != 0,
            )];
            redraw();
        })
    }
}
// preview_text sets wrap=false and uses lnum=0, so init_charsize_arg always
// selects the fast path with no virtual-text iterator or wrapping services.
fn preview_line_width(window: LiveWindow<'_>, text: &CStr) -> i32 {
    let Some(buffer) = window.buffer() else {
        return 0;
    };
    // SAFETY: `window` and `buffer` are live; `text` is a valid `&CStr`, and display tables are live.
    unsafe {
        let widths = crate::value::mbyte::retired::reovim_width_options();
        let line = crate::render::LineOptions {
            use_tabstop: window.read(win::LIST) == 0 || window.read(win::LIST_CHAR_STATE).tab1 != 0,
            wrap: false,
            emoji: widths.emoji,
            width1: 0,
            width2: 0,
            tabstop: buffer.read(buf::TABSTOP_VALUE),
            vartabs: buffer.read(buf::TABSTOPS).cast_const(),
            chartab: crate::value::expression::text::chartab(),
        };
        crate::render::reovim_linesize_unicode(
            text.as_ptr().cast::<u8>().cast_mut(),
            0,
            i32::MAX,
            &line,
            &widths,
            crate::options::host::unicode_property(),
            crate::grapheme::utf8proc_grapheme_break_stateful,
            crate::value::mbyte::arabic_shaping(),
        )
    }
}
/// Owned Safe Rust container for popup preview buffer lines, replacing per-line `malloc` +
/// manual `realloc` doubling + `reovim_api_direct_api_free_array` in `preview_text`.
struct PreviewLinesBuf {
    lines: Vec<Vec<u8>>,
    items: Vec<crate::decoration::ApiObject>,
}

impl PreviewLinesBuf {
    fn from_info(info_bytes: &[u8]) -> Self {
        use crate::decoration::{ApiData, ApiObject, ApiString};
        let mut lines: Vec<Vec<u8>> = split_preview_lines(info_bytes)
            .map(|line_bytes| {
                let mut owned = Vec::with_capacity(line_bytes.len() + 1);
                owned.extend_from_slice(line_bytes);
                owned.push(0);
                owned
            })
            .collect();
        let items = lines
            .iter_mut()
            .map(|owned| ApiObject {
                kind: 4,
                data: ApiData {
                    string: ApiString {
                        data: owned.as_mut_ptr(),
                        size: owned.len() - 1,
                    },
                },
            })
            .collect();
        Self { lines, items }
    }

    fn len(&self) -> usize {
        self.lines.len()
    }

    fn line_cstrs(&self) -> impl Iterator<Item = &CStr> + '_ {
        self.lines
            .iter()
            .map(|owned| CStr::from_bytes_until_nul(owned).unwrap_or(c""))
    }

    fn as_api_array(&mut self) -> crate::decoration::ApiArray {
        crate::decoration::ApiArray {
            size: self.items.len(),
            capacity: self.items.capacity(),
            items: if self.items.is_empty() {
                ptr::null_mut()
            } else {
                self.items.as_mut_ptr()
            },
        }
    }
}

fn preview_text(
    window: &mut LiveWindowMut<'_>,
    info: Option<&CStr>,
    line: &mut i32,
    max_width: &mut i32,
) {
    use crate::decoration::ApiError;
    // SAFETY: `window` is a live preview window and `textlock`/buffer APIs run on the main editor thread.
    unsafe {
        let buf_number = {
            let mut live_buf = window
                .linked_mut::<reovim_state::typed_refs::BufferTag>(win::BUFFER)
                .expect("preview window has a live buffer");
            live_buf.write(buf::MODIFIABLE, 1);
            live_buf.as_ref().number()
        };
        let info_bytes = info.map_or(&[][..], CStr::to_bytes);
        let mut preview_buf = PreviewLinesBuf::from_info(info_bytes);
        let saved_wrap = window.read(win::WRAP);
        window.write(win::WRAP, 0);
        for line_cstr in preview_buf.line_cstrs() {
            let width = preview_line_width(window.as_ref(), line_cstr);
            *max_width = (*max_width).max(width);
        }
        window.write(win::WRAP, saved_wrap);
        *line += preview_buf.len() as i32;
        let replacement = preview_buf.as_api_array();
        let mut arena = crate::ui::Arena {
            current_block: ptr::null_mut(),
            position: 0,
            size: 0,
        };
        let mut error = ApiError {
            kind: -1,
            message: ptr::null_mut(),
        };
        let saved_lock = *globals_retired::textlock.get().cast::<i32>();
        *globals_retired::textlock.get().cast::<i32>() = 0;
        crate::api::incoming::reovim_api_direct_nvim_buf_set_lines(
            0,
            buf_number,
            0,
            -1,
            false,
            replacement,
            (&raw mut arena).cast(),
            &mut error,
        );
        *globals_retired::textlock.get().cast::<i32>() = saved_lock;
        if error.kind != -1 {
            crate::message::reovim_emsg(error.message);
            crate::api::helpers::clear_error_ref(&mut error);
        }
        let memory = crate::options::host::cmdline_arena_finish(&mut arena);
        crate::options::host::cmdline_arena_free(memory);
        window
            .linked_mut::<reovim_state::typed_refs::BufferTag>(win::BUFFER)
            .expect("preview window has a live buffer")
            .write(buf::MODIFIABLE, 0);
    }
}
pub fn reovim_pum_set_info(selected: i32, info: Option<&CStr>) -> *mut c_void {
    // SAFETY: `info` is an optional `&CStr`; preview window operations run on the main editor thread.
    unsafe {
        if !pum_state(|s| s.visible.get())
            || !crate::input::complete::reovim_compl_match_curr_select(selected)
        {
            return ptr::null_mut();
        }
        crate::autocmd::retired::block_autocmds();
        *crate::value::window::host::redrawing_disabled() += 1;
        reovim_base::editor_globals::set_no_u_sync(reovim_base::editor_globals::no_u_sync() + 1);
        let mut window = crate::value::window::reovim_win_float_find_preview();
        let created = window.is_null();
        if created {
            window = crate::value::window::reovim_win_float_create_preview(false, true);
            // Preserve the Native failure path, including its existing suppression counters.
            if window.is_null() {
                return ptr::null_mut();
            }
        }
        let mut live_win = LiveWindowMut::from_raw(window).expect("non-null preview window");
        if created {
            live_win.write(win::TOPLINE, 1);
            live_win.write(win::FIXBUF, 1);
        }
        let win_ref = live_win.raw();
        let mut line = 0;
        let mut width = 0;
        preview_text(&mut live_win, info, &mut line, &mut width);
        reovim_base::editor_globals::set_no_u_sync(reovim_base::editor_globals::no_u_sync() - 1);
        *crate::value::window::host::redrawing_disabled() -= 1;
        crate::screen::redraw_live_later(&mut live_win, REDRAW_NOT_VALID);
        if !adjust_info(win_ref, width) {
            window = ptr::null_mut();
        }
        crate::autocmd::retired::unblock_autocmds();
        window
    }
}
fn mouse_event_option(enabled: bool) {
    use crate::decoration::{ApiData, ApiObject, ApiString};
    crate::ui::retired::ui_call_option_set(
        ApiString {
            data: c"mousemoveevent".as_ptr().cast_mut().cast(),
            size: 14,
        },
        ApiObject {
            kind: 1,
            data: ApiData { boolean: enabled },
        },
    );
}
pub fn reovim_pum_show_popupmenu(menu: &mut crate::menu::ownership::Menu) {
    // SAFETY: `menu` is a live `Menu` tree on the main editor thread.
    unsafe {
        undisplay(true);
        pum_state(|state| {
            state.size.set(0);
            let mode = crate::menu::execution::reovim_get_menu_mode_flag(
                *globals_retired::State.get().cast_const().cast::<i32>(),
                *crate::startup::globals_retired::VIsual_active
                    .get()
                    .cast_const()
                    .cast::<bool>(),
                *globals_retired::VIsual_select
                    .get()
                    .cast_const()
                    .cast::<bool>(),
                *globals_retired::finish_op.get().cast_const().cast::<bool>(),
            );
            let mut texts: Vec<Box<[u8]>> = Vec::new();
            let mut is_non_empty: Vec<bool> = Vec::new();
            let mut items: Vec<PopupItem> = Vec::new();
            let mut entry = menu.children;
            while let Some(entry_ref) = entry.as_ref() {
                let displayed = entry_ref.displayed;
                let is_sep = !displayed.is_null()
                    && crate::text::menu_is_separator_bytes(
                        CStr::from_ptr(displayed.cast()).to_bytes(),
                    );
                let text = if is_sep {
                    c"".as_ptr().cast()
                } else if entry_ref.modes & entry_ref.enabled & mode != 0 {
                    displayed
                } else {
                    ptr::null_mut()
                };
                if !text.is_null() {
                    let bytes = CStr::from_ptr(text.cast()).to_bytes_with_nul();
                    let non_empty = bytes.first().copied().unwrap_or(0) != 0;
                    let mut owned: Box<[u8]> = bytes.into();
                    let text_ptr = owned.as_mut_ptr();
                    texts.push(owned);
                    is_non_empty.push(non_empty);
                    items.push(PopupItem {
                        text: text_ptr,
                        kind: ptr::null_mut(),
                        extra: ptr::null_mut(),
                        info: ptr::null_mut(),
                        source_index: 0,
                        abbreviation_highlight: 0,
                        kind_highlight: 0,
                    });
                }
                entry = entry_ref.next;
            }
            state.size.set(items.len() as i32);
            if items.is_empty() {
                crate::menu::retired::reovim_menu_native_tree_error(1, ptr::null());
                return;
            }
            state.array.set(items.as_mut_ptr());
            compute_size_cached(true);
            state.scrollbar.set(0);
            state.height.set(state.size.get());
            state.rightleft.set(
                crate::value::window::host::curwin_live()
                    .expect("live curwin")
                    .read(win::RIGHTLEFT)
                    != 0,
            );
            position_at_mouse(20);
            state.selected.set(-1);
            state.first.set(0);
            if *globals_retired::p_mousemev.get().cast_const().cast::<i32>() == 0 {
                mouse_event_option(true);
            }
            loop {
                state.visible.set(true);
                state.drawn.set(true);
                (*pum_grid()).zindex = POPUP_ZINDEX[1];
                redraw();
                crate::screen::reovim_setcursor_mayforce(
                    *crate::value::window::host::current_win(),
                    true,
                );
                let key = crate::input::buffer::reovim_vgetc();
                if key == 27 || key == 3 || state.array.get().is_null() {
                    break;
                }
                if key == 13 || key == 10 {
                    execute_menu(menu, mode);
                    break;
                }
                if key == b'k' as i32 || key == KEYS[0] || key == KEYS[1] {
                    state.selected.set(step_menu_selection(
                        state.selected.get(),
                        &is_non_empty,
                        -1,
                    ));
                } else if key == b'j' as i32 || key == KEYS[2] || key == KEYS[3] {
                    state
                        .selected
                        .set(step_menu_selection(state.selected.get(), &is_non_empty, 1));
                } else if key == KEYS[4] {
                    crate::input::buffer::reovim_vungetc(key);
                    break;
                } else if key == KEYS[5] || key == KEYS[6] || key == KEYS[7] {
                    select_mouse();
                } else if key == KEYS[8] || key == KEYS[9] || key == KEYS[10] {
                    select_mouse();
                    if state.selected.get() >= 0 {
                        execute_menu(menu, mode);
                        break;
                    }
                    if key == KEYS[8] || key == KEYS[9] {
                        break;
                    }
                }
            }
            undisplay(true);
            drop(items);
            drop(texts);
            if *globals_retired::p_mousemev.get().cast_const().cast::<i32>() == 0 {
                mouse_event_option(false);
            }
        })
    }
}
pub fn reovim_pum_make_popup(path: &CStr, mouse: i32) {
    // SAFETY: Main-thread popup menu positioning and lookup follow Neovim window invariants.
    unsafe {
        if mouse == 0 {
            let win_ref = crate::value::window::host::curwin_live().expect("live curwin");
            let view = win_ref.read(WIN_GRIDVIEW);
            reovim_base::editor_globals::set_mouse_row(view.row + win_ref.read(win::WROW));
            reovim_base::editor_globals::set_mouse_col(
                view.col
                    + if win_ref.read(win::RIGHTLEFT) != 0 {
                        win_ref.read(win::VIEW_WIDTH) - win_ref.read(win::WCOL) - 1
                    } else {
                        win_ref.read(win::WCOL)
                    },
            );
            if crate::ui::reovim_ui_has(6) {
                reovim_base::editor_globals::set_mouse_grid((*view.target).handle);
            } else if view.target != (*grid_host()).default() {
                reovim_base::editor_globals::set_mouse_grid(0);
                reovim_base::editor_globals::set_mouse_row(
                    reovim_base::editor_globals::mouse_row() + win_ref.read(win::ROW),
                );
                reovim_base::editor_globals::set_mouse_col(
                    reovim_base::editor_globals::mouse_col() + win_ref.read(win::COL),
                );
            }
        }
        let menu = crate::menu::tree::reovim_menu_find(path);
        if let Some(menu_ref) = menu.as_mut() {
            reovim_pum_show_popupmenu(menu_ref);
        }
    }
}
fn enter_window(window: WindowRef, undo: bool) {
    // SAFETY: `window` is a live `WindowRef` on the main editor thread.
    unsafe {
        crate::value::window::reovim_win_enter_ext(
            window.as_ptr(),
            crate::value::window::ENTER_AUTOCMD
                | crate::value::window::LEAVE_AUTOCMD
                | if undo {
                    crate::value::window::ENTER_UNDO
                } else {
                    0
                },
        );
    }
}
fn valid_window(window: WindowRef) -> bool {
    // SAFETY: `current_tab` is live on the main editor thread; `reovim_tabpage_win_valid` checks membership.
    unsafe {
        crate::value::window::reovim_tabpage_win_valid(
            *crate::value::window::host::current_tab(),
            window.as_ptr(),
        )
    }
}
/// Computes the popupmenu first visible item index after selecting `selected`,
/// applying context margins (`min(height / 2, 3)`) and clamping to `size - height`.
fn compute_selected_first(mut first: i32, selected: i32, height: i32, size: i32) -> i32 {
    let context = (height / 2).min(3);
    let scroll = selected - height;
    if first > selected - 4 {
        if first > selected - 2 {
            first -= height - 2;
            if first < 0 {
                first = 0;
            } else if first > selected {
                first = selected;
            }
        } else {
            first = selected;
        }
    } else if first < scroll + 5 {
        first = if first < scroll + 3 {
            (first + height - 2).max(scroll + 1)
        } else {
            scroll + 1
        };
    }
    if height > 2 {
        if first > selected - context {
            first = (selected - context).max(0);
        } else if first < selected + context - height + 1 {
            first = selected + context - height + 1;
        }
    }
    first.min(size - height)
}

/// Computes `(thumb_pos, thumb_height)` for a popupmenu scrollbar with `size > height`.
fn compute_pum_scrollbar_thumb(first: i32, height: i32, size: i32) -> (i32, i32) {
    let range = size - height;
    let thumb_height = (height * height / size).max(1);
    let thumb_pos = (first * (height - thumb_height) + range / 2) / range;
    (thumb_pos, thumb_height)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PumGridMetrics {
    grid_width: i32,
    col_off: i32,
    extra_space: bool,
}

/// Computes initial popupmenu grid width, column offset, and leading-space flag before border/scrollbar.
fn compute_pum_grid_metrics(
    pum_col: i32,
    pum_width: i32,
    rightleft: bool,
    win_end: i32,
) -> PumGridMetrics {
    let mut grid_width = pum_width;
    let mut col_off = 0;
    let mut extra_space = false;
    if rightleft {
        col_off = pum_width - 1;
        if pum_col < win_end - 1 {
            grid_width += 1;
            extra_space = true;
        }
    } else if pum_col > 0 {
        grid_width += 1;
        col_off = 1;
        extra_space = true;
    }
    PumGridMetrics {
        grid_width,
        col_off,
        extra_space,
    }
}

/// Applies shadow border highlight group IDs to the 8-slot border highlight array.
fn apply_shadow_border_hl_ids(ids: &mut [i32; 8], through: i32, blend: i32) {
    ids[2] = through;
    ids[3] = blend;
    ids[4] = blend;
    ids[5] = blend;
    ids[6] = through;
}

/// Computes `(new_width, new_col)` for the floating popupmenu info window, or `None` when
/// fewer than 10 columns are available on either side of the popupmenu.
fn compute_info_popup_placement(
    pum_col: i32,
    pum_width: i32,
    border_or_sb: i32,
    screen_cols: i32,
    desired_width: i32,
) -> Option<(i32, i32)> {
    let col = pum_col + pum_width + 1 + border_or_sb;
    let right = screen_cols - col;
    let left = pum_col - 2;
    let available = right.max(left);
    if available < 10 {
        return None;
    }
    let placement = if right > desired_width {
        (desired_width, col - 1)
    } else if left > desired_width {
        (desired_width, pum_col - desired_width - 1)
    } else {
        (
            available,
            if right > left {
                col - 1
            } else {
                pum_col - available - 1
            },
        )
    };
    Some(placement)
}

fn build_scratch_option_value(text: Option<&CStr>) -> crate::options::OptionValue {
    use crate::options::{OptionData, OptionString, OptionValue};
    match text {
        Some(text) => OptionValue {
            kind: 2,
            data: OptionData {
                string: OptionString {
                    data: text.as_ptr().cast_mut().cast(),
                    size: text.to_bytes().len(),
                },
            },
        },
        None => OptionValue {
            kind: 0,
            data: OptionData { boolean: 0 },
        },
    }
}

fn set_selected(selected: i32, repeat: i32) -> bool {
    // SAFETY: Runs on the main editor thread with valid popupmenu runtime state and window/buffer globals.
    unsafe {
        pum_state(|s| {
            let mut resized = false;
            let previous = s.selected.get();
            s.selected.set(selected);
            let flags = crate::input::complete::tail::reovim_get_cot_flags();
            let floating = flags & PREVIEW_FLAGS[1] != 0;
            let selected_info_null =
                with_pum_item(selected, |item| item.is_none_or(|it| it.info.is_none()));
            if floating && selected_info_null {
                let window = crate::value::window::reovim_win_float_find_preview();
                if let Some(mut live_win) = LiveWindowMut::from_raw(window) {
                    let mut copy = live_win.read(WIN_CONFIG);
                    copy.hide = true;
                    live_win.write(WIN_CONFIG, copy);
                    crate::value::window::reovim_win_config_float(window, (&raw mut copy).cast());
                }
            }
            let selected = s.selected.get();
            if selected >= 0 && selected < s.size.get() {
                s.first.set(compute_selected_first(
                    s.first.get(),
                    selected,
                    s.height.get(),
                    s.size.get(),
                ));
                let has_info =
                    with_pum_item(selected, |item| item.is_some_and(|it| it.info.is_some()));
                if has_info
                    && *globals_retired::Rows.get().cast_const().cast::<i32>() > 10
                    && repeat <= 1
                    && flags & (PREVIEW_FLAGS[0] | PREVIEW_FLAGS[1]) != 0
                    && !(flags & PREVIEW_FLAGS[0] != 0
                        && reovim_base::editor_globals::cmdwin_type() != 0)
                {
                    let saved_window = crate::value::window::host::curwin_live()
                        .expect("live curwin")
                        .raw();
                    let saved_tab = *crate::value::window::host::current_tab();
                    if floating {
                        crate::autocmd::retired::block_autocmds();
                    }
                    reovim_base::editor_globals::set_g_do_tagpreview(3);
                    if *globals_retired::p_pvh.get().cast_const().cast::<i64>() > 0
                        && *globals_retired::p_pvh.get().cast_const().cast::<i64>()
                            < reovim_base::editor_globals::g_do_tagpreview() as i64
                    {
                        reovim_base::editor_globals::set_g_do_tagpreview(
                            *globals_retired::p_pvh.get().cast_const().cast::<i64>() as i32,
                        );
                    }
                    *crate::value::window::host::redrawing_disabled() += 1;
                    reovim_base::editor_globals::set_no_u_sync(
                        reovim_base::editor_globals::no_u_sync() + 1,
                    );
                    if !floating {
                        resized = crate::command::printing::reovim_tag_prepare_preview(false);
                    } else {
                        let window = crate::value::window::reovim_win_float_find_preview();
                        if let Some(win_ref) = WindowRef::from_raw(window) {
                            enter_window(win_ref, false);
                        } else if !crate::value::window::reovim_win_float_create_preview(true, true)
                            .is_null()
                        {
                            resized = true;
                        }
                    }
                    reovim_base::editor_globals::set_no_u_sync(
                        reovim_base::editor_globals::no_u_sync() - 1,
                    );
                    *crate::value::window::host::redrawing_disabled() -= 1;
                    reovim_base::editor_globals::set_g_do_tagpreview(0);
                    let cur_win = crate::value::window::host::curwin_live().expect("live curwin");
                    if cur_win.read(win::PREVIEW) != 0 || cur_win.read(win::FLOAT_INFO) {
                        let mut result = 1;
                        let live_buf =
                            crate::value::window::host::curbuf_live().expect("live curbuf");
                        let buffer = live_buf.as_ptr();
                        if !resized
                            && live_buf.read(buf::WINDOWS) == 1
                            && live_buf.read(buf::FNAME).is_null()
                            && crate::storage::buffer::reovim_buffer_type(buffer, 5)
                            && live_buf.read_cstr_bytes(buf::HIDDEN).first().copied() == Some(b'w')
                        {
                            crate::value::window::reovim_buf_clear();
                        } else {
                            reovim_base::editor_globals::set_no_u_sync(
                                reovim_base::editor_globals::no_u_sync() + 1,
                            );
                            result = crate::command::file_edit::reovim_do_ecmd(
                                0,
                                ptr::null_mut(),
                                ptr::null_mut(),
                                ptr::null_mut(),
                                1,
                                0,
                                ptr::null_mut(),
                            );
                            reovim_base::editor_globals::set_no_u_sync(
                                reovim_base::editor_globals::no_u_sync() - 1,
                            );
                            if result == 1 {
                                for (index, text) in SCRATCH_OPTIONS.into_iter().zip([
                                    None,
                                    None,
                                    Some(c"nofile"),
                                    Some(c"wipe"),
                                    None,
                                ]) {
                                    crate::options::reovim_set_option_value_give_err(
                                        index,
                                        build_scratch_option_value(text),
                                        LOCAL_OPTION,
                                    );
                                }
                            }
                        }
                        if result == 1 {
                            let mut line = 0;
                            let mut width = 0;
                            let mut preview_win =
                                crate::value::window::host::curwin_live_mut().expect("live curwin");
                            with_pum_item(s.selected.get(), |item| {
                                let info_cstr = item.and_then(|it| it.info);
                                preview_text(&mut preview_win, info_cstr, &mut line, &mut width);
                            });
                            if repeat == 0 && !floating {
                                line = line
                                    .min(*globals_retired::p_pvh.get().cast_const().cast::<i64>()
                                        as i32);
                                let cur =
                                    crate::value::window::host::curwin_live().expect("live curwin");
                                if cur.read(win::HEIGHT) < line {
                                    crate::value::window::reovim_win_setheight_win(
                                        line,
                                        cur.as_ptr(),
                                    );
                                    resized = true;
                                }
                            }
                            let mut cur_buf =
                                crate::value::window::host::curbuf_live_mut().expect("live curbuf");
                            cur_buf.write(buf::CHANGED, 0);
                            cur_buf.write(buf::MODIFIABLE, 0);
                            let line_count = cur_buf.as_ref().line_count();
                            let mut cur_win_mut =
                                crate::value::window::host::curwin_live_mut().expect("live curwin");
                            if s.selected.get() != previous {
                                cur_win_mut.write(win::TOPLINE, 1);
                            } else if cur_win_mut.read(win::TOPLINE) > line_count {
                                cur_win_mut.write(win::TOPLINE, line_count);
                            }
                            let mut cursor = cur_win_mut.read(win::CURSOR);
                            cursor.line = 1;
                            cursor.col = 0;
                            cur_win_mut.write(win::CURSOR, cursor);
                            let cur_win_ref = cur_win_mut.raw();
                            if floating
                                && !adjust_info(cur_win_ref, width)
                                && valid_window(saved_window)
                            {
                                enter_window(saved_window, false);
                            }
                            if (*crate::value::window::host::current_win() != saved_window.as_ptr()
                                && valid_window(saved_window))
                                || (*crate::value::window::host::current_tab() != saved_tab
                                    && crate::value::window::reovim_valid_tabpage(saved_tab))
                            {
                                if *crate::value::window::host::current_tab() != saved_tab
                                    && crate::value::window::reovim_valid_tabpage(saved_tab)
                                {
                                    crate::value::window::reovim_goto_tabpage_tp(
                                        saved_tab, false, false,
                                    );
                                }
                                if crate::input::complete::tail::reovim_ins_compl_active()
                                    && !resized
                                {
                                    crate::value::window::host::curwin_live_mut()
                                        .expect("live curwin")
                                        .set_redr_status(false);
                                }
                                crate::cursor::viewport::reovim_validate_cursor(
                                    *crate::value::window::host::current_win(),
                                );
                                if let Some(mut cw) = crate::value::window::host::curwin_live_mut()
                                {
                                    crate::screen::redraw_live_later(&mut cw, REDRAW_SOME_VALID);
                                }
                                if resized && valid_window(saved_window) {
                                    reovim_base::editor_globals::set_no_u_sync(
                                        reovim_base::editor_globals::no_u_sync() + 1,
                                    );
                                    enter_window(saved_window, true);
                                    reovim_base::editor_globals::set_no_u_sync(
                                        reovim_base::editor_globals::no_u_sync() - 1,
                                    );
                                    (*screen_host()).update_topline(
                                        crate::value::window::host::curwin_live()
                                            .expect("live curwin")
                                            .raw(),
                                    );
                                }
                                s.visible.set(false);
                                crate::screen::reovim_update_screen();
                                s.visible.set(true);
                                if !resized && valid_window(saved_window) {
                                    reovim_base::editor_globals::set_no_u_sync(
                                        reovim_base::editor_globals::no_u_sync() + 1,
                                    );
                                    enter_window(saved_window, true);
                                    reovim_base::editor_globals::set_no_u_sync(
                                        reovim_base::editor_globals::no_u_sync() - 1,
                                    );
                                }
                                s.visible.set(false);
                                crate::screen::reovim_update_screen();
                                s.visible.set(true);
                            }
                        }
                    }
                    if floating {
                        crate::autocmd::retired::unblock_autocmds();
                    }
                }
            }
            resized
        })
    }
}
fn advance(bytes: &[u8]) -> usize {
    match bytes {
        [] => 0,
        [a, b, ..] if *a != 0 && *a < 128 && *b < 128 => 1,
        _ => crate::grapheme::cluster_len_slice::<false>(
            bytes,
            crate::value::mbyte::arabic_shaping(),
            |a, b, state| crate::utf8proc::grapheme_break_stateful(a, b, Some(state)),
        ),
    }
}
fn pointer_cells_slice(bytes: &[u8], utf_only: bool) -> i32 {
    let first = bytes.first().copied().unwrap_or(0);
    crate::grid::controller::with_width_table(|table| {
        if first < 128 {
            return if utf_only {
                1
            } else {
                i32::from(table.chartab[first as usize] & 7)
            };
        }
        crate::grid::controller::slice_ptr2cells(bytes, table)
    })
}

fn utf_string_cells_slice(bytes: &[u8]) -> i32 {
    let arabic = crate::value::mbyte::arabic_shaping();
    crate::grid::controller::with_width_table(|table| {
        crate::grid::controller::string_cells_slice(bytes, table, arabic)
    })
}

struct PumSegmentDraw {
    width: i32,
    col_off: i32,
    limit: i32,
    total: i32,
    next_empty: bool,
    attr: i32,
    has_attrs: bool,
}

fn draw_rtl_segment(
    col: &mut i32,
    seg: PumSegmentDraw,
    translated_bytes: &[u8],
    needs_trunc: &mut bool,
) {
    ROW_REVERSED.with_borrow_mut(|reversed| {
        reversed.resize(translated_bytes.len() + 1, 0);
        crate::text_unicode::reverse_clusters_into(
            translated_bytes,
            reversed,
            crate::value::mbyte::arabic_shaping(),
            |a, b, state| crate::utf8proc::grapheme_break_stateful(a, b, Some(state)),
        );
        let mut offset = 0usize;
        let nul_pos = reversed
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(reversed.len());
        let mut cells = utf_string_cells_slice(&reversed[..nul_pos]);
        let padding = if seg.next_empty { 0 } else { 2 };
        if seg.limit - seg.total < cells + padding {
            *needs_trunc = true;
        }
        if *col - cells < seg.col_off - seg.limit {
            loop {
                let rest = &reversed[offset..nul_pos];
                if rest.is_empty() {
                    break;
                }
                cells -= pointer_cells_slice(rest, true);
                offset += advance(rest).max(1);
                if *col - cells >= seg.col_off - seg.limit {
                    break;
                }
            }
            if *col - cells > seg.col_off - seg.limit && offset > 0 {
                offset -= 1;
                reversed[offset] = b'<';
                cells += 1;
            }
        }
        let draw_bytes = &reversed[offset..nul_pos];
        if !seg.has_attrs {
            crate::grid::controller::grid_line_puts_slice(
                *col - cells + 1,
                draw_bytes,
                false,
                seg.attr,
            );
        } else {
            ROW_ATTRS.with_borrow(|attrs| {
                grid_puts_with_attrs(*col - cells + 1, cells, draw_bytes, -1, attrs);
            });
        }
    });
    *col -= seg.width;
}

fn draw_ltr_segment(
    col: &mut i32,
    mut seg: PumSegmentDraw,
    translated_bytes: &[u8],
    needs_trunc: &mut bool,
) {
    let mut cells = utf_string_cells_slice(translated_bytes);
    let padding = if seg.next_empty { 0 } else { 2 };
    if seg.limit - seg.total < cells + padding {
        *needs_trunc = true;
    }
    let mut put_len = -1i32;
    if *needs_trunc {
        let available = seg.limit - seg.total;
        let mut offset = 0usize;
        let mut displayed = 0;
        while offset < translated_bytes.len() {
            let rest = &translated_bytes[offset..];
            let c = pointer_cells_slice(rest, true);
            if displayed + c > available {
                break;
            }
            displayed += c;
            offset += advance(rest).max(1);
        }
        put_len = offset as i32;
        cells = displayed;
        seg.width = displayed;
    }
    if !seg.has_attrs {
        let draw_bytes = if put_len >= 0 {
            &translated_bytes[..translated_bytes.len().min(put_len as usize)]
        } else {
            translated_bytes
        };
        crate::grid::controller::grid_line_puts_slice(*col, draw_bytes, put_len >= 0, seg.attr);
    } else {
        ROW_ATTRS.with_borrow(|attrs| {
            grid_puts_with_attrs(*col, cells, translated_bytes, put_len, attrs);
        });
    }
    *col += seg.width;
}

struct PumTruncStyle {
    rightleft: bool,
    col_off: i32,
    width: i32,
    fill: u32,
    trunc: u32,
    trunc_attr: i32,
    original_attr: i32,
}

fn draw_pum_truncation_marker(style: PumTruncStyle, col: i32, needs_trunc: bool) {
    if style.rightleft {
        let left = style.col_off - style.width + 1;
        crate::grid::controller::grid_line_fill(left, col + 1, style.fill, style.original_attr);
        if needs_trunc {
            let marker = if style.trunc != 0 {
                style.trunc
            } else {
                u32::from_ne_bytes([b'<', 0, 0, 0])
            };
            crate::grid::controller::with_linebuf_mut(|chars, attrs, _vcols| {
                if let Ok(idx) = usize::try_from(left) {
                    if let Some(slot) = chars.get_mut(idx) {
                        *slot = marker;
                    }
                    if let Some(slot) = attrs.get_mut(idx) {
                        *slot = style.trunc_attr;
                    }
                    if style.width > 1 && chars.get(idx + 1).copied() == Some(0) {
                        chars[idx + 1] = style.fill;
                    }
                }
            });
        }
    } else {
        let right = style.col_off + style.width;
        crate::grid::controller::grid_line_fill(col, right, style.fill, style.original_attr);
        if needs_trunc {
            let marker = if style.trunc != 0 {
                style.trunc
            } else {
                u32::from_ne_bytes([b'>', 0, 0, 0])
            };
            crate::grid::controller::with_linebuf_mut(|chars, attrs, _vcols| {
                if let Ok(idx) = usize::try_from(right - 1) {
                    if style.width > 1 && idx > 0 && chars.get(idx).copied() == Some(0) {
                        chars[idx - 1] = style.fill;
                    }
                    if let Some(slot) = chars.get_mut(idx) {
                        *slot = marker;
                    }
                    if let Some(slot) = attrs.get_mut(idx) {
                        *slot = style.trunc_attr;
                    }
                }
            });
        }
    }
}

struct PumScrollbarStyle {
    has_border: bool,
    shadow: bool,
    border_char: u32,
    fill: u32,
    attr_thumb: i32,
    border_attr: i32,
    attr_scroll: i32,
}

fn draw_pum_scrollbar_cell(
    row_idx: i32,
    thumb_pos: i32,
    thumb_height: i32,
    col_off: i32,
    width: i32,
    rightleft: bool,
    style: &PumScrollbarStyle,
) {
    let thumb = row_idx >= thumb_pos && row_idx < thumb_pos + thumb_height;
    let styled = style.has_border && !style.shadow;
    crate::grid::controller::grid_line_put_schar(
        col_off + if rightleft { -width } else { width },
        if styled && !thumb {
            style.border_char
        } else {
            style.fill
        },
        if thumb {
            style.attr_thumb
        } else if styled {
            style.border_attr
        } else {
            style.attr_scroll
        },
    );
}

fn redraw() {
    use crate::grid::controller::abi as grid;
    // SAFETY: Runs on the main editor thread with live `pum_state()`, `pum_grid()`, and highlight/grid globals.
    unsafe {
        let mut config = crate::value::abi_types::Config::default();
        pum_state(|s| {
            let highlights = RENDER_HIGHLIGHTS;
            let attr_scroll = window_attribute(highlights[0]);
            let attr_thumb = window_attribute(highlights[1]);
            let cur_win = crate::value::window::host::curwin_live().expect("live curwin");
            let trunc =
                cur_win.read(win::FILL_CHAR_STATE).characters[19 + usize::from(s.rightleft.get())];
            let mut row = 0;
            let mut thumb_pos = 0;
            let mut thumb_height = 1;
            let win_end = if s.rightleft.get() {
                cur_win.read(win::COL) + cur_win.read(win::WIDTH)
            } else {
                0
            };
            let PumGridMetrics {
                mut grid_width,
                mut col_off,
                extra_space,
            } = compute_pum_grid_metrics(s.col.get(), s.width.get(), s.rightleft.get(), win_end);
            let border = border_width();
            let mut border_attr = 0;
            let mut border_char = 0;
            let fill = u32::from_ne_bytes([b' ', 0, 0, 0]);
            let has_border = border > 0;
            if has_border {
                let mut error = crate::decoration::ApiError {
                    kind: -1,
                    message: ptr::null_mut(),
                };
                if !crate::api::win_config::parse_winborder(
                    Some(&mut config),
                    *crate::options::host::popup_border(),
                    &mut error,
                ) {
                    if error.kind != -1 {
                        crate::message::reovim_emsg(error.message);
                    }
                    crate::api::helpers::clear_error_ref(&mut error);
                    return;
                }
                if crate::options::bytes(*crate::options::host::popup_border())
                    == crate::options::bytes(globals_retired::opt_winborder_values[3].0)
                {
                    config.shadow = true;
                    let blend = crate::highlight_group::reovim_syn_check_group(
                        c"PmenuShadow".as_ptr().cast(),
                        11,
                    );
                    let through = crate::highlight_group::reovim_syn_check_group(
                        c"PmenuShadowThrough".as_ptr().cast(),
                        18,
                    );
                    apply_shadow_border_hl_ids(&mut config.border_hl_ids, through, blend);
                }
                let base_border_attr = (*crate::highlight::core::active_attributes())
                    .add(highlights[8] as usize)
                    .read();
                for (&id, attr_slot) in config
                    .border_hl_ids
                    .iter()
                    .zip(config.border_attr.iter_mut())
                {
                    *attr_slot = if id != 0 {
                        crate::highlight::core::hl_get_ui_attr(-1, highlights[8], id, false)
                    } else {
                        base_border_attr
                    };
                }
                crate::api::helpers::clear_error_ref(&mut error);
                if s.scrollbar.get() != 0 {
                    let raw = &config.border_chars[3];
                    let nul = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
                    border_char = crate::grid::controller::schar_from_slice(&raw[..nul]);
                    border_attr = config.border_attr[3];
                }
            }
            let shadow = config.shadow;
            let bordered = config.border;
            if s.scrollbar.get() > 0 && (!bordered || shadow) {
                grid_width += 1;
                if s.rightleft.get() {
                    col_off += 1;
                }
            }
            (*pum_grid()).blending =
                *globals_retired::p_pb.get().cast_const().cast::<i64>() > 0 || shadow;
            grid::reovim_grid_grid_assign_handle(pum_grid());
            s.left_col.set(s.col.get() - col_off);
            s.right_col.set(s.left_col.get() + grid_width);
            let moved = crate::compositor::reovim_ui_comp_put_grid(
                pum_grid(),
                s.row.get(),
                s.left_col.get(),
                s.height.get() + border,
                grid_width + border,
                false,
                true,
            );
            let invalid = moved || s.invalid.get();
            s.invalid.set(false);
            *globals_retired::must_redraw_pum.get().cast::<bool>() = false;
            if (*pum_grid()).chars.is_null()
                || (*pum_grid()).rows != s.height.get() + border
                || (*pum_grid()).cols != grid_width + border
            {
                grid::reovim_grid_grid_alloc(
                    pum_grid(),
                    s.height.get() + border,
                    grid_width + border,
                    !invalid,
                    false,
                );
                crate::ui::retired::ui_call_grid_resize(
                    (*pum_grid()).handle as i64,
                    (*pum_grid()).cols as i64,
                    (*pum_grid()).rows as i64,
                );
            } else if invalid {
                grid::reovim_grid_grid_invalidate(pum_grid());
            }
            if crate::ui::reovim_ui_has(6) {
                let offset = if s.above.get() { -s.height.get() } else { 0 };
                let anchor = if s.above.get() { c"SW" } else { c"NW" };
                pum_float_position(
                    (*pum_grid()).handle as i64,
                    -1,
                    crate::decoration::ApiString {
                        data: anchor.as_ptr().cast_mut().cast(),
                        size: 2,
                    },
                    s.anchor_grid.get() as i64,
                    (s.row.get() - offset - s.window_row_offset.get()) as f64,
                    (s.left_col.get() - s.window_col_offset.get()) as f64,
                    false,
                    (*pum_grid()).zindex as i64,
                    (*pum_grid()).comp_index as i32 as i64,
                    (*pum_grid()).comp_row as i64,
                    (*pum_grid()).comp_col as i64,
                );
            }
            let range = s.size.get() - s.height.get();
            if bordered {
                grid::reovim_grid_grid_draw_border(
                    pum_grid(),
                    (&raw mut config).cast(),
                    ptr::null_mut(),
                    0,
                    ptr::null_mut(),
                );
                if !shadow {
                    row += 1;
                    col_off += 1;
                }
            }
            s.first.set(s.first.get().min(range));
            if s.scrollbar.get() != 0 {
                (thumb_pos, thumb_height) =
                    compute_pum_scrollbar_thumb(s.first.get(), s.height.get(), s.size.get());
            }
            let scrollbar_style = PumScrollbarStyle {
                has_border,
                shadow,
                border_char,
                fill,
                attr_thumb,
                border_attr,
                attr_scroll,
            };
            for i in 0..s.height.get() {
                let index = i + s.first.get();
                let selected = index == s.selected.get();
                let hlfs = if selected {
                    &highlights[5..8]
                } else {
                    &highlights[2..5]
                };
                let trunc_attr = window_attribute(if selected {
                    highlights[5]
                } else {
                    highlights[2]
                });
                let attr = combine(window_attribute(highlights[2]), window_attribute(hlfs[0]));
                grid::reovim_grid_screengrid_line_start(pum_grid(), row, 0);
                if extra_space {
                    crate::grid::controller::grid_line_put_schar(
                        if s.rightleft.get() {
                            col_off + 1
                        } else {
                            col_off - 1
                        },
                        fill,
                        attr,
                    );
                }
                let mut col = col_off;
                let mut total = 0;
                let mut needs_trunc = false;
                let order = align_order();
                let item_widths = [s.base_width.get(), s.kind_width.get(), s.extra_width.get()];
                let basic = item_widths[order[0] as usize];
                let last_abbr = order[2] == 0;
                let mut original_attr = -1;
                for j in 0..3 {
                    let kind = order[j];
                    let hlf = hlfs[kind as usize];
                    let mut attr = combine(window_attribute(highlights[2]), window_attribute(hlf));
                    original_attr = attr;
                    if kind < 2 {
                        attr = user_attribute(index, kind, attr);
                    }
                    let next_empty = j + 1 >= 3 || !has_pum_item_field(index, order[j + 1]);
                    with_pum_item(index, |item_opt| {
                        let Some(item_view) = item_opt else {
                            return;
                        };
                        let Some(field_enum) = PumItemField::from_raw(kind) else {
                            return;
                        };
                        let Some(field_cstr) = item_view.field(field_enum) else {
                            return;
                        };
                        let field_bytes = field_cstr.to_bytes();
                        let field_with_nul = field_cstr.to_bytes_with_nul();
                        let mut seg_start = 0usize;
                        let mut pos = 0usize;
                        let mut width = 0;
                        loop {
                            // Do not scan/draw another segment from a negative grid column.
                            if s.rightleft.get() && col < 0 {
                                needs_trunc |= pos < field_bytes.len();
                                break;
                            }
                            let tail = &field_bytes[pos..];
                            let cells = pointer_cells_slice(tail, false);
                            if pos < field_bytes.len()
                                && field_bytes[pos] != b'\t'
                                && total + cells <= s.width.get()
                            {
                                width += cells;
                                pos += advance(tail).max(1);
                                continue;
                            }
                            let limit = s.width.get();
                            let segment = &field_bytes[seg_start..pos];
                            let seg_tail_cstr =
                                CStr::from_bytes_until_nul(&field_with_nul[seg_start..])
                                    .unwrap_or(c"");
                            ROW_TEXT.with_borrow_mut(|row_text| {
                                let translated_len =
                                    translate_segment_with(segment, row_text, |buf| {
                                        buf.resize(segment.len() * 9 + 1, 0);
                                        crate::value::expression::text::reovim_transstr_buf(
                                            seg_tail_cstr.as_ptr().cast(),
                                            segment.len() as isize,
                                            buf.as_mut_ptr(),
                                            buf.len(),
                                            true,
                                        )
                                    });
                                let translated_bytes = &row_text[..translated_len];
                                let translated_cstr =
                                    CStr::from_bytes_until_nul(&row_text[..=translated_len])
                                        .unwrap_or(c"");
                                let has_attrs = if kind == 0 {
                                    text_attrs(
                                        translated_cstr,
                                        hlf,
                                        item_view.abbreviation_highlight,
                                    )
                                } else {
                                    false
                                };
                                let seg_draw = PumSegmentDraw {
                                    width,
                                    col_off,
                                    limit,
                                    total,
                                    next_empty,
                                    attr,
                                    has_attrs,
                                };
                                if s.rightleft.get() {
                                    draw_rtl_segment(
                                        &mut col,
                                        seg_draw,
                                        translated_bytes,
                                        &mut needs_trunc,
                                    );
                                } else {
                                    draw_ltr_segment(
                                        &mut col,
                                        seg_draw,
                                        translated_bytes,
                                        &mut needs_trunc,
                                    );
                                }
                            });
                            if pos >= field_bytes.len() || field_bytes[pos] != b'\t' {
                                break;
                            }
                            let tab_col = if s.rightleft.get() { col - 1 } else { col };
                            let first = if s.rightleft.get() && tab_col < 0 {
                                tab_col.max(col_off - s.width.get() + 1)
                            } else {
                                tab_col
                            };
                            let end = tab_col + 2;
                            if first > tab_col {
                                needs_trunc = true;
                            }
                            if first < end {
                                crate::grid::controller::grid_line_fill(first, end, fill, attr);
                            }
                            col += if s.rightleft.get() { -2 } else { 2 };
                            total += 2;
                            pos += advance(&field_bytes[pos..]).max(1);
                            seg_start = pos;
                            width = 0;
                        }
                    });
                    let padding = if j > 0 {
                        item_widths[order[1] as usize] + if last_abbr { 0 } else { 1 }
                    } else {
                        i32::from(kind == 0)
                    };
                    if j == 2
                        || (next_empty
                            && (j == 1 || (j == 0 && !has_pum_item_field(index, order[j + 2]))))
                        || basic + padding >= s.width.get()
                    {
                        break;
                    }
                    if s.rightleft.get() {
                        crate::grid::controller::grid_line_fill(
                            col_off - basic - padding + 1,
                            col + 1,
                            fill,
                            original_attr,
                        );
                        col = col_off - basic - padding;
                    } else {
                        crate::grid::controller::grid_line_fill(
                            col,
                            col_off + basic + padding,
                            fill,
                            original_attr,
                        );
                        col = col_off + basic + padding;
                    }
                    total = basic + padding;
                }
                draw_pum_truncation_marker(
                    PumTruncStyle {
                        rightleft: s.rightleft.get(),
                        col_off,
                        width: s.width.get(),
                        fill,
                        trunc,
                        trunc_attr,
                        original_attr,
                    },
                    col,
                    needs_trunc,
                );
                if s.scrollbar.get() > 0 {
                    draw_pum_scrollbar_cell(
                        i,
                        thumb_pos,
                        thumb_height,
                        col_off,
                        s.width.get(),
                        s.rightleft.get(),
                        &scrollbar_style,
                    );
                }
                crate::grid::controller::grid_line_flush();
                row += 1;
            }
        })
    }
}
fn adjust_info(window: WindowRef, width: i32) -> bool {
    let win_ptr = window.as_ptr();
    // SAFETY: `window` is a live preview `WindowRef` on the main editor thread.
    unsafe {
        let mut live_win = window.as_live_mut();
        let mut config = live_win.read(WIN_CONFIG);
        pum_state(|state| {
            let Some((new_width, new_col)) = compute_info_popup_placement(
                state.col.get(),
                state.width.get(),
                border_width().max(state.scrollbar.get()),
                *globals_retired::Columns.get().cast_const().cast::<i32>(),
                width,
            ) else {
                config.hide = true;
                live_win.write(WIN_CONFIG, config);
                return false;
            };
            config.width = new_width;
            config.col = new_col as f64;
            config.anchor = 0;
            let count = live_win.as_ref().buffer().map_or(0, LiveBuffer::line_count);
            live_win.write(win::VIEW_WIDTH, new_width);
            let height = line_height(
                win_ptr,
                live_win.read(win::TOPLINE),
                count,
                *globals_retired::Rows.get().cast_const().cast::<i32>(),
            );
            config.height = height;
            config.row = state.row.get() as f64;
            config.hide = false;
            live_win.write(WIN_CONFIG, config);
            crate::value::window::reovim_win_config_float(win_ptr, (&raw mut config).cast());
            true
        })
    }
}

pub fn reovim_pum_check_clear() {
    check_clear();
}

pub fn reovim_pum_undisplay(immediate: bool) {
    undisplay(immediate);
}

pub fn reovim_pum_clear() {
    pum_state(PumRuntimeState::clear_first);
}

pub fn reovim_pum_visible() -> bool {
    pum_state(|s| s.visible.get())
}

pub fn reovim_pum_drawn() -> bool {
    pum_state(PumRuntimeState::is_drawn_internal)
}

pub fn reovim_pum_invalidate() {
    pum_state(PumRuntimeState::invalidate);
}

pub fn reovim_pum_recompose() {
    // SAFETY: `pum_grid()` is the live main-thread popupmenu grid.
    unsafe { crate::compositor::reovim_ui_comp_compose_grid(pum_grid()) }
}

pub fn reovim_pum_ext_select_item(item: i32, insert: bool, finish: bool) {
    ext_select(item, insert, finish);
}

pub fn reovim_pum_get_height() -> i32 {
    height()
}

pub fn reovim_pum_ui_flush() {
    ui_flush();
}

pub fn reovim_pum_redraw() {
    redraw();
}

pub(crate) mod retired;

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn pum_float_position(
    grid: i64,
    win: i64,
    anchor: crate::decoration::ApiString,
    anchor_grid: i64,
    anchor_row: f64,
    anchor_col: f64,
    mouse_enabled: bool,
    zindex: i64,
    compindex: i64,
    screen_row: i64,
    screen_col: i64,
) {
    crate::ui::retired::ui_call_win_float_pos(crate::ui::retired::WinFloatPosArgs {
        grid,
        win: win as i32,
        anchor,
        anchor_grid,
        anchor_row,
        anchor_col,
        mouse_enabled,
        zindex,
        compindex,
        screen_row,
        screen_col,
    });
}

/// Splits popup-preview info text into `\n`-delimited lines without mutating the source buffer,
/// matching the C loop that drops the trailing empty segment after a final `\n`.
fn split_preview_lines(bytes: &[u8]) -> impl Iterator<Item = &[u8]> {
    bytes
        .split_inclusive(|&b| b == b'\n')
        .map(|chunk| chunk.strip_suffix(b"\n").unwrap_or(chunk))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dummy_display_width_key() -> crate::unicode::DisplayWidthKey {
        crate::unicode::DisplayWidthKey {
            emoji: false,
            ambiguous: false,
            arabic_shaping: false,
            uhex: false,
            chartab_gen: 0,
            cellwidths_gen: 0,
        }
    }

    #[test]
    fn pum_size_cache_misses_on_same_address_aba_reuse() {
        let mut text0 = *b"foo\0\0\0";
        let saved_addr = text0.as_ptr() as usize;
        let opts = dummy_display_width_key();
        let gen1 = bump_pum_array_gen();

        let fp1 = pum_slices_fingerprint(
            [
                (Some(&text0[..3]), Some(&b"f"[..]), None),
                (Some(&b"bar"[..]), None, None),
            ]
            .into_iter(),
        );
        let mut cache = PumSizeCache::new();
        assert_eq!(cache.lookup(true, opts, gen1, 2, fp1), None);
        cache.store(gen1, 2, fp1, 3, 2, 0);

        // Unchanged items with same generation -> cache hit.
        assert_eq!(cache.lookup(false, opts, gen1, 2, fp1), Some((3, 2, 0)));

        // Mutate item text in place at the exact same buffer address
        // (simulating ABA heap reuse with the same size and `changed == false`).
        text0.copy_from_slice(b"foobar");
        assert_eq!(text0.as_ptr() as usize, saved_addr);

        let fp2 = pum_slices_fingerprint(
            [
                (Some(&text0[..6]), Some(&b"f"[..]), None),
                (Some(&b"bar"[..]), None, None),
            ]
            .into_iter(),
        );
        assert_ne!(fp1, fp2);
        assert_eq!(
            cache.lookup(false, opts, gen1, 2, fp2),
            None,
            "ABA reuse at the same address with different item content must miss PUM_SIZE_CACHE"
        );
    }

    #[test]
    fn pum_size_cache_misses_on_generation_bump_and_session_clear() {
        let opts = dummy_display_width_key();
        let gen1 = bump_pum_array_gen();
        let fp = pum_slices_fingerprint([(Some(&b"alpha"[..]), None, None)].into_iter());
        let mut cache = PumSizeCache::new();
        assert_eq!(cache.lookup(true, opts, gen1, 1, fp), None);
        cache.store(gen1, 1, fp, 5, 0, 0);
        assert_eq!(cache.lookup(false, opts, gen1, 1, fp), Some((5, 0, 0)));

        // Bumping the monotonic array generation invalidates even identical content.
        let gen2 = bump_pum_array_gen();
        assert!(gen2 > gen1);
        assert_eq!(cache.lookup(false, opts, gen2, 1, fp), None);

        // Clearing the session resets the generation so prior generations cannot hit.
        cache.clear_session();
        assert_eq!(cache.lookup(false, opts, gen1, 1, fp), None);
    }

    #[test]
    fn pum_items_fingerprint_distinguishes_null_empty_and_field_boundaries() {
        let fp_null = pum_slices_fingerprint([(Some(&b"ab"[..]), None, None)].into_iter());
        let fp_empty =
            pum_slices_fingerprint([(Some(&b"ab"[..]), Some(&b""[..]), None)].into_iter());
        let fp_ab_c =
            pum_slices_fingerprint([(Some(&b"ab"[..]), Some(&b"c"[..]), None)].into_iter());
        let fp_a_bc =
            pum_slices_fingerprint([(Some(&b"a"[..]), Some(&b"bc"[..]), None)].into_iter());
        assert_ne!(fp_null, fp_empty);
        assert_ne!(fp_ab_c, fp_a_bc);
    }

    #[test]
    fn ascii_printable_width_bytes_accepts_printable_and_rejects_control_or_utf8() {
        assert_eq!(ascii_printable_width_bytes(b""), Some(0));
        assert_eq!(ascii_printable_width_bytes(b"hello world!~"), Some(13));
        assert_eq!(ascii_printable_width_bytes(b"a\tb"), None);
        assert_eq!(ascii_printable_width_bytes(b"a\x1fb"), None);
        assert_eq!(ascii_printable_width_bytes(b"a\x7fb"), None);
        assert_eq!(ascii_printable_width_bytes("café".as_bytes()), None);
    }

    #[test]
    fn compute_aligned_width_clamps_and_pads() {
        assert_eq!(compute_aligned_width(10, 15, 0, 20), (15, true));
        assert_eq!(compute_aligned_width(10, 15, 0, 14), (15, false));
        assert_eq!(compute_aligned_width(20, 15, 0, 25), (21, true));
        assert_eq!(compute_aligned_width(30, 15, 25, 25), (25, true));
        assert_eq!(compute_aligned_width(30, 15, 25, 24), (25, false));
    }

    #[test]
    fn vertical_layout_places_above_or_below_with_pumheight_and_border() {
        assert!(!should_place_above(5, 3, 0, 24, 0, 0));
        assert!(should_place_above(5, 20, 0, 24, 0, 0));
        assert_eq!(compute_vertical_above(5, 20, 0, 0, 0, 1), (14, 5));
        assert_eq!(compute_vertical_above(10, 20, 0, 2, 4, 0), (14, 4));
        assert_eq!(
            compute_vertical_below(VerticalBelowInput {
                size: 10,
                cursor: 5,
                above: 0,
                below: 24,
                border: 0,
                p_ph: 6,
                cmdline_row: 24,
                context: 1,
            }),
            (6, 6)
        );
        assert_eq!(
            compute_vertical_below(VerticalBelowInput {
                size: 10,
                cursor: 15,
                above: 0,
                below: 24,
                border: 2,
                p_ph: 0,
                cmdline_row: 24,
                context: 1,
            }),
            (16, 6)
        );
    }

    #[test]
    fn border_width_from_value_classifies_styles() {
        assert_eq!(border_width_from_value(b"", b"none", b"shadow"), 0);
        assert_eq!(border_width_from_value(b"none", b"none", b"shadow"), 0);
        assert_eq!(border_width_from_value(b"shadow", b"none", b"shadow"), 1);
        assert_eq!(border_width_from_value(b"single", b"none", b"shadow"), 2);
        assert_eq!(border_width_from_value(b"rounded", b"none", b"shadow"), 2);
    }

    #[test]
    fn compute_horizontal_layout_fits_and_shifts_left_when_tight() {
        let fits = compute_horizontal_layout(HorizontalLayoutInput {
            max: 80,
            cursor: 10,
            border: 0,
            desired: 20,
            scrollbar: 1,
            rightleft: false,
            p_pw: 15,
            p_pmw: 0,
        });
        assert_eq!(fits, (10, 21));

        let shifted = compute_horizontal_layout(HorizontalLayoutInput {
            max: 40,
            cursor: 35,
            border: 0,
            desired: 30,
            scrollbar: 0,
            rightleft: false,
            p_pw: 15,
            p_pmw: 0,
        });
        assert_eq!(shifted, (24, 16));
    }

    #[test]
    fn decode_align_order_and_printable_ascii() {
        assert_eq!(decode_align_order(0), [0, 1, 2]);
        assert_eq!(decode_align_order(201), [2, 0, 1]);
        assert!(is_printable_ascii_bytes(b"hello ~"));
        assert!(!is_printable_ascii_bytes(b"a\tb"));
        assert!(!is_printable_ascii_bytes(&[0x7f]));
    }

    #[test]
    fn compute_mouse_popup_layout_and_selection_hit_tests() {
        let below = compute_mouse_popup_layout(MousePopupInput {
            row: 5,
            col: 10,
            max_row: 24,
            max_col: 80,
            size: 6,
            height: 6,
            base_width: 20,
            minimum_width: 15,
            border: 0,
            rightleft: false,
        });
        assert_eq!(
            below,
            MousePopupLayout {
                above: false,
                row: 6,
                col: 10,
                height: 6,
                width: 21,
            }
        );

        assert_eq!(select_mouse_in_grid(0, 2, 5), -1);
        assert_eq!(select_mouse_in_grid(1, 2, 5), 0);
        assert_eq!(select_mouse_in_grid(5, 2, 5), 4);
        assert_eq!(select_mouse_in_grid(6, 2, 5), -1);

        let bounds = MouseAnchorBounds {
            pum_row: 10,
            height: 4,
            left_col: 5,
            right_col: 20,
            win_row_offset: 2,
            win_col_offset: 1,
        };
        assert_eq!(bounds.hit_test(8, 4), Some(0));
        assert_eq!(bounds.hit_test(11, 18), Some(3));
        assert_eq!(bounds.hit_test(12, 10), None);
        assert_eq!(bounds.hit_test(9, 3), None);
    }

    #[test]
    fn split_preview_lines_handles_empty_trailing_newline_and_blank_lines() {
        fn collect(b: &[u8]) -> Vec<&[u8]> {
            split_preview_lines(b).collect()
        }
        assert_eq!(collect(b""), Vec::<&[u8]>::new());
        assert_eq!(collect(b"abc"), vec![&b"abc"[..]]);
        assert_eq!(collect(b"abc\n"), vec![&b"abc"[..]]);
        assert_eq!(collect(b"\n"), vec![&b""[..]]);
        assert_eq!(collect(b"a\n\nb\n"), vec![&b"a"[..], &b""[..], &b"b"[..]]);
    }

    #[test]
    fn pum_selection_scroll_scrollbar_grid_metrics_and_info_placement() {
        // Scroll down with context margin (height=10 -> context=3, size=30).
        assert_eq!(compute_selected_first(0, 0, 10, 30), 0);
        assert_eq!(compute_selected_first(0, 8, 10, 30), 5);
        assert_eq!(compute_selected_first(0, 29, 10, 30), 20);
        // Scroll up toward top clamps to 0.
        assert_eq!(compute_selected_first(15, 2, 10, 30), 0);
        // Small popup (height=2) skips context margin adjustment.
        assert_eq!(compute_selected_first(0, 1, 2, 5), 0);

        // Scrollbar thumb height and position.
        assert_eq!(compute_pum_scrollbar_thumb(0, 10, 20), (0, 5));
        assert_eq!(compute_pum_scrollbar_thumb(10, 10, 20), (5, 5));
        assert_eq!(compute_pum_scrollbar_thumb(0, 2, 100), (0, 1));

        // Grid metrics for LTR and RTL.
        assert_eq!(
            compute_pum_grid_metrics(0, 20, false, 80),
            PumGridMetrics {
                grid_width: 20,
                col_off: 0,
                extra_space: false,
            }
        );
        assert_eq!(
            compute_pum_grid_metrics(5, 20, false, 80),
            PumGridMetrics {
                grid_width: 21,
                col_off: 1,
                extra_space: true,
            }
        );
        assert_eq!(
            compute_pum_grid_metrics(50, 20, true, 80),
            PumGridMetrics {
                grid_width: 21,
                col_off: 19,
                extra_space: true,
            }
        );

        let mut ids = [0i32; 8];
        apply_shadow_border_hl_ids(&mut ids, 11, 22);
        assert_eq!(ids, [0, 0, 11, 22, 22, 22, 11, 0]);

        // Info popup placement: fits right, fits left, clamps to wider side, or hides (< 10).
        assert_eq!(
            compute_info_popup_placement(10, 20, 1, 80, 30),
            Some((30, 31))
        );
        assert_eq!(
            compute_info_popup_placement(50, 20, 1, 80, 30),
            Some((30, 19))
        );
        assert_eq!(
            compute_info_popup_placement(20, 20, 1, 60, 40),
            Some((18, 1))
        );
        assert_eq!(
            compute_info_popup_placement(15, 20, 1, 60, 40),
            Some((23, 36))
        );
        assert_eq!(compute_info_popup_placement(5, 20, 1, 30, 15), None);
    }

    #[test]
    fn preview_lines_buf_builds_nul_terminated_lines_and_api_array() {
        let mut buf = PreviewLinesBuf::from_info(b"alpha\nbeta\ngamma");
        assert_eq!(buf.len(), 3);
        assert_eq!(buf.lines[0], b"alpha\0");
        assert_eq!(buf.lines[1], b"beta\0");
        assert_eq!(buf.lines[2], b"gamma\0");
        let arr = buf.as_api_array();
        assert_eq!(arr.size, 3);
        assert!(!arr.items.is_null());

        let mut empty = PreviewLinesBuf::from_info(b"");
        assert_eq!(empty.len(), 0);
        let empty_arr = empty.as_api_array();
        assert_eq!(empty_arr.size, 0);
        assert!(empty_arr.items.is_null());
    }

    #[test]
    fn pum_runtime_state_defaults_and_visibility_lifecycle() {
        let s = PumRuntimeState::new();
        assert!(!s.visible.get());
        assert!(!s.is_drawn_internal());
        assert!(!s.invalid.get());
        assert!(s.array.get().is_null());

        s.visible.set(true);
        assert!(s.is_drawn_internal());
        s.external.set(true);
        assert!(!s.is_drawn_internal());

        s.first.set(7);
        s.clear_first();
        assert_eq!(s.first.get(), 0);

        s.invalidate();
        assert!(s.invalid.get());
    }

    #[test]
    fn pum_item_field_cell_index_match_attr_and_menu_stepping() {
        assert_eq!(PumItemField::from_raw(0), Some(PumItemField::Text));
        assert_eq!(PumItemField::from_raw(1), Some(PumItemField::Kind));
        assert_eq!(PumItemField::from_raw(2), Some(PumItemField::Extra));
        assert_eq!(PumItemField::from_raw(3), None);

        assert_eq!(cell_attr_index(5, 2, 10, false), 3);
        assert_eq!(cell_attr_index(5, 2, 10, true), 6);

        let palette_a = PumMatchAttrs {
            kind: 10,
            normal: 20,
            normal_match: 30,
            selected_match: 40,
        };
        let unmatched = compute_match_attr(false, false, palette_a, 0, |a, b| a | b);
        assert_eq!(unmatched, 10 | 20);
        let palette_b = PumMatchAttrs {
            kind: 1,
            normal: 2,
            normal_match: 4,
            selected_match: 8,
        };
        let matched_sel = compute_match_attr(true, true, palette_b, 16, |a, b| a | b);
        assert_eq!(matched_sel, 1 | 2 | 4 | 8 | 16);

        // Menu stepping skips separator (false) entries in both directions.
        let non_empty = [true, false, true, false, true];
        assert_eq!(step_menu_selection(-1, &non_empty, 1), 0);
        assert_eq!(step_menu_selection(0, &non_empty, 1), 2);
        assert_eq!(step_menu_selection(2, &non_empty, 1), 4);
        assert_eq!(step_menu_selection(4, &non_empty, 1), 4);
        assert_eq!(step_menu_selection(4, &non_empty, -1), 2);
        assert_eq!(step_menu_selection(2, &non_empty, -1), 0);
        assert_eq!(step_menu_selection(0, &non_empty, -1), 0);
    }

    #[test]
    fn stage2_safe_pum_apis_and_printable_ascii_bounds() {
        assert!(!reovim_pum_visible());
        assert!(!reovim_pum_drawn());
        reovim_pum_clear();
        reovim_pum_invalidate();
        // Bounds/null-safe item accessor when no array is active.
        assert!(!has_pum_item_field(0, 0));
        assert!(!has_pum_item_field(-1, 0));
        assert!(!has_pum_item_field(0, 99));
        // Printable ASCII segment translation uses ROW_TEXT fast path without fallback; control/non-ASCII uses fallback.
        let mut scratch = Vec::new();
        let len_ascii = translate_segment_with(b"hello world", &mut scratch, |_| unreachable!());
        assert_eq!(&scratch[..len_ascii], b"hello world");
        let mut fallback_called = false;
        let len_ctrl = translate_segment_with(b"tab\there", &mut scratch, |buf| {
            fallback_called = true;
            buf.clear();
            buf.extend_from_slice(b"tab^Ihere\0");
            9
        });
        assert_eq!(&scratch[..len_ctrl], b"tab^Ihere");
        assert!(fallback_called);
        assert!(utf_compare_casefold_eq(b"Hello", b"hELLO"));
        assert!(utf_compare_casefold_eq("Été".as_bytes(), "été".as_bytes()));
        assert!(!utf_compare_casefold_eq(b"Hello", b"World"));
        assert!(!utf_compare_casefold_eq(b"ab", b"abc"));
        // PreviewLinesBuf yields safe &CStr iterators.
        let buf = PreviewLinesBuf::from_info(b"one\ntwo\n");
        let cstrs: Vec<&CStr> = buf.line_cstrs().collect();
        assert_eq!(cstrs, vec![c"one", c"two"]);
    }

    #[test]
    fn stage3_config_defaults_and_rtl_cluster_reversal() {
        let cfg = crate::value::abi_types::Config::default();
        assert_eq!(cfg.bufpos.line, -1);
        assert!(cfg.focusable);
        assert!(cfg.mouse);
        assert_eq!(cfg.zindex, 50);
        assert_eq!(cfg.cmdline_offset, i32::MAX);
        assert!(!cfg.border);
        assert!(!cfg.shadow);

        let src = "ae\u{0301}z".as_bytes();
        let mut dst = vec![0u8; src.len() + 1];
        crate::text_unicode::reverse_clusters_into(src, &mut dst, false, |a, b, state| {
            crate::utf8proc::grapheme_break_stateful(a, b, Some(state))
        });
        assert_eq!(
            CStr::from_bytes_until_nul(&dst).unwrap().to_bytes(),
            "ze\u{0301}a".as_bytes()
        );
    }
}
