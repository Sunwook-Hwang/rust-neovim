//! Popup state is Native-owned; placement and lifecycle run in Rust.
use crate::{compositor::Grid, input::complete::PopupItem, startup::globals_retired};
use core::{cell::Cell, ffi::c_void, mem, ptr};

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
const WINDOW_CLINE: [usize; 2] = [592, 584];
const POPUP_ZINDEX: [i32; 2] = [100, 250];
const PREVIEW_BUFFER: [usize; 2] = [10584, 0];
const PREVIEW_WIDTH_OFFSETS: [usize; 3] = [10696, 10784, 220];
const KEYS: [i32; 11] = [
    -30059, -19709, -25707, -19453, -13053, -11773, -13309, -25853, -11517, -17917, -13565,
];
const PREVIEW_FLAGS: [u32; 2] = [8, 16];
const SCRATCH_OPTIONS: [i32; 5] = [297, 28, 29, 27, 70];
const RENDER_HIGHLIGHTS: [i32; 9] = [49, 50, 41, 45, 47, 42, 46, 48, 51];
const TRUNCATION: [usize; 2] = [356, 360];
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
#[inline(always)]
fn text_alloc() -> crate::text::Alloc {
    unsafe {
        mem::transmute::<unsafe extern "C" fn(usize) -> *mut c_void, crate::text::Alloc>(
            crate::foundations::memory_retired::xmalloc,
        )
    }
}
use crate::cursor::plines::reovim_plines_m_win as line_height;
use crate::cursor::viewport::reovim_validate_cheight as validate_height;
use crate::cursor::viewport::reovim_validate_cursor_col as validate_column;
const EXARG_SIZE: usize = 192;
const FUZZY_FLAG: u32 = 128;
const CASE_FOLD: i32 = 1 << 10;
const COMMAND_MODE: i32 = 8;
const WINDOW_FIXED_BUFFER: usize = 984;
const REDRAW_NOT_VALID: i32 = 40;
const LOCAL_OPTION: i32 = 2;
const REDRAW_SOME_VALID: i32 = 35;
const BORDER_SHADOW: usize = 65;
const BORDER_ATTRIBUTES: usize = 356;
use crate::screen::load;
unsafe fn string_width_with_options(text: *const u8, widths: &crate::unicode::WidthOptions) -> i32 {
    unsafe {
        let grid = &*grid_host();
        crate::text::reovim_text_screen_size(
            text,
            i32::MAX,
            widths,
            crate::options::host::unicode_property(),
            crate::grapheme::utf8proc_grapheme_break_stateful,
            *grid.arabic() != 0 && *grid.bidi() == 0,
        )
    }
}
unsafe fn string_width(text: *const u8) -> i32 {
    unsafe {
        let widths = crate::value::mbyte::retired::reovim_width_options();
        string_width_with_options(text, &widths)
    }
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

/// Computes a content-based fingerprint over popup menu item strings (`text`, `kind`, `extra`).
///
/// Distinguishes null vs non-null fields and length-prefixes every string so heap ABA reuse
/// or in-place mutation at the same array or string address cannot alias a prior item list.
///
/// # Safety
/// Every non-null `text`, `kind`, and `extra` pointer in `items` must point to a valid
/// NUL-terminated C string.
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

#[cfg(test)]
type PumItemSlices<'a> = (Option<&'a [u8]>, Option<&'a [u8]>, Option<&'a [u8]>);

#[cfg(test)]
fn pum_slices_fingerprint(items: &[PumItemSlices<'_>]) -> u64 {
    let mut hash = fnv1a_update(FNV_OFFSET_BASIS, &(items.len() as u64).to_le_bytes());
    for &(text, kind, extra) in items {
        hash = fnv1a_opt_bytes(hash, text);
        hash = fnv1a_opt_bytes(hash, kind);
        hash = fnv1a_opt_bytes(hash, extra);
    }
    hash
}

unsafe fn pum_items_fingerprint(items: &[PopupItem]) -> u64 {
    let mut hash = fnv1a_update(FNV_OFFSET_BASIS, &(items.len() as u64).to_le_bytes());
    // SAFETY: caller guarantees every non-null item string pointer is a valid NUL-terminated C string.
    unsafe {
        for item in items {
            for ptr in [item.text, item.kind, item.extra] {
                let bytes = if ptr.is_null() {
                    None
                } else {
                    Some(core::ffi::CStr::from_ptr(ptr.cast()).to_bytes())
                };
                hash = fnv1a_opt_bytes(hash, bytes);
            }
        }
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
unsafe fn cached_item_width(
    text: *const u8,
    widths: &crate::unicode::WidthOptions,
    cache: &mut PumSizeCache,
) -> i32 {
    // SAFETY: caller guarantees `text` is a valid NUL-terminated C string.
    unsafe {
        let len = crate::garray::string_len(text);
        let bytes = core::slice::from_raw_parts(text, len);
        if widths.count == 0
            && let Some(w) = ascii_printable_width_bytes(bytes)
        {
            return w;
        }
        if let Some(&w) = cache.non_ascii.get(bytes) {
            return w;
        }
        PUM_WIDTH_SCAN_CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let w = string_width_with_options(text, widths);
        if cache.non_ascii.len() >= PUM_WIDTH_CACHE_MAX_ENTRIES {
            cache.non_ascii.clear();
        }
        cache.non_ascii.insert(bytes.into(), w);
        w
    }
}

unsafe fn compute_size_cached(changed: bool) {
    // SAFETY: runs on the editor main thread with valid `pum_state()` and `grid_host()`.
    unsafe {
        pum_state(|state| {
            state.base_width.set(0);
            state.kind_width.set(0);
            state.extra_width.set(0);
            if state.size.get() <= 0 || state.array.get().is_null() {
                return;
            }
            // Width/property/grapheme callbacks only inspect tables; no editor callbacks
            // run in this scan, so options and item storage remain stable until it ends.
            let widths = crate::value::mbyte::retired::reovim_width_options();
            let grid = &*grid_host();
            let arabic = *grid.arabic() != 0 && *grid.bidi() == 0;
            let uhex = (*crate::startup::globals_retired::dy_flags
                .get()
                .cast_const()
                .cast::<u32>()
                & crate::unicode::DY_FLAG_UHEX)
                != 0;
            let opts_key = crate::unicode::DisplayWidthKey::from_options(&widths, arabic, uhex);
            let size = state.size.get();
            let generation = if changed {
                bump_pum_array_gen()
            } else {
                current_pum_array_gen()
            };
            let items = core::slice::from_raw_parts(state.array.get(), size as usize);
            let fingerprint = pum_items_fingerprint(items);

            let (base, kind, extra) = PUM_SIZE_CACHE.with_borrow_mut(|cache| {
                if let Some(cached) = cache.lookup(changed, opts_key, generation, size, fingerprint)
                {
                    return cached;
                }
                let (mut base, mut kind, mut extra) = (0, 0, 0);
                for item in items {
                    if !item.text.is_null() {
                        base = base.max(cached_item_width(item.text, &widths, cache));
                    }
                    if !item.kind.is_null() {
                        kind = kind.max(cached_item_width(item.kind, &widths, cache) + 1);
                    }
                    if !item.extra.is_null() {
                        extra = extra.max(cached_item_width(item.extra, &widths, cache) + 1);
                    }
                }
                cache.store(generation, size, fingerprint, base, kind, extra);
                (base, kind, extra)
            });
            state.base_width.set(base);
            state.kind_width.set(kind);
            state.extra_width.set(extra);
        })
    }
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

unsafe fn vertical(
    size: i32,
    target: *mut c_void,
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
                && target.is_null();
            let (row, height) = if place_above {
                let context = if is_cmd {
                    0
                } else {
                    2.min(
                        reovim_state::typed_refs::WindowRef::from_raw_unchecked(target)
                            .read(reovim_state::typed_refs::win::WROW)
                            - load::<i32>(target, WINDOW_CLINE[0]),
                    )
                };
                compute_vertical_above(size, cursor, above, border, p_ph, context)
            } else {
                let context = if is_cmd {
                    0
                } else {
                    // The callback may change editor state; borrow only after it returns.
                    validate_height(target);
                    3.min(
                        load::<i32>(target, WINDOW_CLINE[0]) + load::<i32>(target, WINDOW_CLINE[1])
                            - reovim_state::typed_refs::WindowRef::from_raw_unchecked(target)
                                .read(reovim_state::typed_refs::win::WROW),
                    )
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
unsafe fn aligned_width(width: i32, available: i32) -> bool {
    // SAFETY: Caller invokes on the main editor thread with valid popupmenu globals.
    unsafe {
        let p_pw = *globals_retired::p_pw.get().cast_const().cast::<i64>();
        let p_pmw = *globals_retired::p_pmw.get().cast_const().cast::<i64>();
        let (final_width, fits) = compute_aligned_width(width, p_pw, p_pmw, available);
        pum_state(|s| s.width.set(final_width));
        fits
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

unsafe fn horizontal(target: *mut c_void, cursor: i32, border: i32) {
    // SAFETY: `pum_state()`, global `Columns`/`p_pw`/`p_pmw`, and optional `target` window are live.
    unsafe {
        pum_state(|s| {
            let max = (*globals_retired::Columns.get().cast_const().cast::<i32>()).max(
                if target.is_null() {
                    0
                } else {
                    let win = reovim_state::typed_refs::WindowRef::from_raw_unchecked(target);
                    win.read(reovim_state::typed_refs::win::COL)
                        + win.read(reovim_state::typed_refs::win::VIEW_WIDTH)
                },
            );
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
unsafe fn border_width() -> i32 {
    // SAFETY: `popup_border` and `opt_winborder_values` hold valid NUL-terminated C strings.
    unsafe {
        let value = crate::options::bytes(*crate::options::host::popup_border());
        let none_val = crate::options::bytes(
            *(&raw const globals_retired::opt_winborder_values)
                .cast::<*const u8>()
                .add(7),
        );
        let shadow_val = crate::options::bytes(
            *(&raw const globals_retired::opt_winborder_values)
                .cast::<*const u8>()
                .add(3),
        );
        border_width_from_value(value, none_val, shadow_val)
    }
}
unsafe fn window_attribute(kind: i32) -> i32 {
    unsafe {
        let window = *crate::value::window::host::current_win();
        let local = load::<*mut i32>(window, crate::highlight::core::window_offsets()[2]);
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
}
/// Returns a NUL-terminated copy of `text` in `ROW_TEXT` when every byte is printable
/// ASCII (space to '~'), which displays as itself whatever 'isprint' says. Otherwise
/// returns null and the caller translates with `transstr`.
unsafe fn printable_ascii(text: *const u8) -> *mut u8 {
    // SAFETY: the caller passes a NUL-terminated segment that stays live for the call.
    unsafe {
        let bytes = core::ffi::CStr::from_ptr(text.cast()).to_bytes();
        if !is_printable_ascii_bytes(bytes) {
            return ptr::null_mut();
        }
        ROW_TEXT.with_borrow_mut(|row| {
            row.clear();
            row.extend_from_slice(bytes);
            row.push(0);
            row.as_mut_ptr()
        })
    }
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

/// Fills `ROW_ATTRS` with the attribute of each cell of `text` and returns a pointer
/// to it, valid until the next call; null when the row has no match highlight.
unsafe fn text_attrs(text: *mut u8, kind: i32, user: i32) -> *mut i32 {
    // SAFETY: `text` is a NUL-terminated string live for the call; highlight/completion globals are live.
    unsafe {
        let [selected, normal, selected_match, normal_match] = TEXT_HIGHLIGHTS;
        if *text == 0
            || (kind != selected && kind != normal)
            || (window_attribute(selected_match) == window_attribute(selected)
                && window_attribute(normal_match) == window_attribute(normal))
        {
            return ptr::null_mut();
        }
        let command = *globals_retired::State.get().cast_const().cast::<i32>() & COMMAND_MODE != 0;
        let leader = if command {
            crate::completion::boundary::reovim_cmdline_compl_pattern()
        } else {
            crate::input::complete::tail::reovim_ins_compl_leader()
        };
        if leader.is_null() || *leader == 0 {
            return ptr::null_mut();
        }
        let width = string_width(text) as usize;
        let in_fuzzy =
            if *globals_retired::State.get().cast_const().cast::<i32>() & COMMAND_MODE != 0 {
                crate::completion::boundary::reovim_cmdline_compl_is_fuzzy()
            } else {
                crate::input::complete::tail::reovim_get_cot_flags() & FUZZY_FLAG != 0
            };
        let leader_length = crate::garray::string_len(leader);
        let mut matched_length = -1;
        if in_fuzzy && !fuzzy_positions(text, leader) {
            return ptr::null_mut();
        }
        let is_selected = kind == selected;
        let palette = PumMatchAttrs {
            kind: window_attribute(kind),
            normal: window_attribute(normal),
            normal_match: window_attribute(normal_match),
            selected_match: window_attribute(selected_match),
        };
        ROW_ATTRS.with_borrow_mut(|attrs_row| {
            attrs_row.clear();
            attrs_row.resize(width, 0);
            ROW_POSITIONS.with_borrow(|positions| {
                let mut position = text.cast_const();
                let mut cell_index = 0usize;
                let mut character_position = 0u32;
                while *position != 0 {
                    let is_matched = if in_fuzzy {
                        positions.contains(&character_position)
                    } else {
                        if matched_length < 0
                            && crate::text_unicode::reovim_text_utf_compare(
                                position,
                                leader,
                                leader_length,
                                leader_length,
                                CASE_FOLD,
                                crate::text_unicode::reovim_utf8proc_decompose_casefold,
                            ) == 0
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
                    let attr =
                        compute_match_attr(is_matched, is_selected, palette, user, |a, b| {
                            combine(a, b)
                        });
                    let grid = &*grid_host();
                    let widths = crate::value::mbyte::retired::reovim_width_options();
                    let cells = crate::unicode::reovim_unicode_ptr2cells(
                        position,
                        &widths,
                        crate::options::host::unicode_property(),
                    )
                    .max(0) as usize;
                    let end = (cell_index + cells).min(attrs_row.len());
                    attrs_row[cell_index..end].fill(attr);
                    cell_index += cells;
                    position = position.add(crate::grapheme::reovim_cluster_len(
                        position,
                        0,
                        false,
                        crate::grapheme::utf8proc_grapheme_break_stateful,
                        *grid.arabic() != 0 && *grid.bidi() == 0,
                    ) as usize);
                    character_position = character_position.wrapping_add(1);
                }
            });
            attrs_row.as_mut_ptr()
        })
    }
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
unsafe fn fuzzy_positions(text: *const u8, leader: *const u8) -> bool {
    // SAFETY: `text` and `leader` are NUL-terminated strings live for the call.
    unsafe {
        let text_bytes = core::ffi::CStr::from_ptr(text.cast()).to_bytes();
        let leader_bytes = core::ffi::CStr::from_ptr(leader.cast()).to_bytes();
        FUZZY_ROWS.with_borrow_mut(|cache| {
            if cache.leader != leader_bytes || cache.rows.len() >= 256 {
                cache.leader.clear();
                cache.leader.extend_from_slice(leader_bytes);
                cache.rows.clear();
            }
            let index = match cache.rows.iter().position(|(row, _)| row == text_bytes) {
                Some(index) => index,
                None => {
                    let matches = reovim_display::fuzzy::reovim_fuzzy_match_str_with_pos(
                        text.cast_mut(),
                        leader,
                    );
                    let positions = (!matches.is_null()).then(|| {
                        let found = core::slice::from_raw_parts(
                            (*matches).data.cast::<u32>(),
                            (*matches).len as usize,
                        )
                        .to_vec();
                        crate::garray::reovim_ga_clear(matches);
                        crate::allocation::reovim_xfree(matches.cast());
                        found
                    });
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
}
unsafe fn grid_puts_with_attrs(
    mut col: i32,
    cells: i32,
    text: *const u8,
    limit: i32,
    attrs: *const i32,
) {
    unsafe {
        let start = col;
        let mut position = text;
        while *position != 0 && (limit < 0 || position < text.add(limit as usize)) {
            let grid = &*grid_host();
            let length = crate::grapheme::reovim_cluster_len(
                position,
                0,
                false,
                crate::grapheme::utf8proc_grapheme_break_stateful,
                *grid.arabic() != 0 && *grid.bidi() == 0,
            );
            let index = cell_attr_index(col, start, cells, pum_state(|s| s.rightleft.get()));
            crate::grid::controller::abi::reovim_grid_grid_line_puts(
                col,
                position,
                length,
                *attrs.offset(index),
            );
            let widths = crate::value::mbyte::retired::reovim_width_options();
            col += crate::unicode::reovim_unicode_ptr2cells(
                position,
                &widths,
                crate::options::host::unicode_property(),
            );
            position = position.add(length as usize);
        }
    }
}
unsafe fn align_order(order: *mut i32) {
    // SAFETY: Caller passes a writable `[i32; 3]` array and `cia_flags` is live.
    unsafe {
        let flags = *globals_retired::cia_flags.get().cast_const().cast::<u32>();
        let decoded = decode_align_order(flags);
        core::slice::from_raw_parts_mut(order, 3).copy_from_slice(&decoded);
    }
}
unsafe fn get_item(index: i32, kind: i32) -> *mut u8 {
    // SAFETY: `index` is within `0..state.size` and `state.array` is live for the call.
    unsafe {
        let Some(field) = PumItemField::from_raw(kind) else {
            return ptr::null_mut();
        };
        let (ptr, len) = pum_state(|s| (s.array.get(), s.size.get().max(0) as usize));
        let items = core::slice::from_raw_parts(ptr, len);
        let item = &items[index as usize];
        match field {
            PumItemField::Text => item.text,
            PumItemField::Kind => item.kind,
            PumItemField::Extra => item.extra,
        }
    }
}
unsafe fn user_attribute(index: i32, kind: i32, attr: i32) -> i32 {
    // SAFETY: `index` is within `0..state.size` and `state.array` is live for the call.
    unsafe {
        let (ptr, len) = pum_state(|s| (s.array.get(), s.size.get().max(0) as usize));
        let items = core::slice::from_raw_parts(ptr, len);
        let item = &items[index as usize];
        let attrs = [item.abbreviation_highlight, item.kind_highlight];
        let user = attrs[kind as usize];
        if user > 0 {
            crate::highlight::core::abi::reovim_hlcore_hl_combine_attr(attr, user)
        } else {
            attr
        }
    }
}
unsafe fn check_clear() {
    unsafe {
        pum_state(|s| {
            if !s.visible.get() && s.drawn.get() {
                if s.external.get() {
                    crate::ui::retired::ui_call_popupmenu_hide();
                } else {
                    crate::compositor::reovim_ui_comp_remove_grid(pum_grid());
                    if *crate::ui::ui_hf::extensions().add(6) {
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
        })
    }
}
unsafe fn undisplay(immediate: bool) {
    // SAFETY: runs on the editor main thread with valid `pum_state()` and globals.
    unsafe {
        bump_pum_array_gen();
        PUM_SIZE_CACHE.with_borrow_mut(|cache| cache.clear_session());
        pum_state(|s| s.visible.set(false));
        pum_state(|s| s.array.set(ptr::null_mut()));
        *globals_retired::must_redraw_pum.get().cast::<bool>() = false;
        if immediate {
            check_clear();
        }
    }
}
unsafe fn ext_select(item: i32, insert: bool, finish: bool) {
    unsafe {
        if !pum_state(|s| s.visible.get()) || item < -1 || item >= pum_state(|s| s.size.get()) {
            return;
        }
        (*pum_want()).active = true;
        (*pum_want()).item = item;
        (*pum_want()).insert = insert;
        (*pum_want()).finish = finish;
    }
}
unsafe fn height() -> i32 {
    unsafe {
        if pum_state(|s| s.external.get()) {
            let height = crate::ui::reovim_ui_pum_get_height();
            if height != 0 {
                return height;
            }
        }
        pum_state(|s| s.height.get())
    }
}
unsafe fn position_at_mouse(minimum_width: i32) {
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
            if *crate::ui::ui_hf::extensions().add(6) && grid == 0 {
                crate::cursor::mouse::reovim_mouse_find_win_outer(&mut grid, &mut row, &mut col);
            }
            if grid > 1 {
                let window = crate::grid::controller::get_win_by_grid_handle(grid);
                if !window.is_null() {
                    let win = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window);
                    let wr = win.read(reovim_state::typed_refs::win::ROW);
                    let wc = win.read(reovim_state::typed_refs::win::COL);
                    row += wr;
                    col += wc;
                    s.window_row_offset.set(wr);
                    s.window_col_offset.set(wc);
                    let height = win.read(reovim_state::typed_refs::win::VIEW_HEIGHT);
                    let width = win.read(reovim_state::typed_refs::win::VIEW_WIDTH);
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
unsafe fn select_mouse() {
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
                    if *(*s.array.get().add(index as usize)).text != 0 {
                        s.selected.set(index);
                    }
                }
            }
        })
    }
}
unsafe fn ui_flush() {
    unsafe {
        pum_state(|s| {
            let grid = pum_grid();
            if *crate::ui::ui_hf::extensions().add(6)
                && s.drawn.get()
                && !s.external.get()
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
        })
    }
}
unsafe fn event_info(dictionary: *mut crate::value::Dict) {
    unsafe {
        pum_state(|s| {
            if !s.visible.get() {
                return;
            }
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
        })
    }
}
unsafe fn execute_menu(
    menu: *mut crate::menu::ownership::Menu,
    mode: i32,
    eap: *mut c_void,
    saved: *mut c_void,
) {
    unsafe {
        let mut index = 0;
        let mut entry = (*menu).children;
        while !entry.is_null() {
            if (*entry).modes & (*entry).enabled & mode != 0 {
                let current = index;
                index += 1;
                if current == pum_state(|s| s.selected.get()) {
                    ptr::write_bytes(eap.cast::<u8>(), 0, EXARG_SIZE);
                    crate::menu::execution::reovim_execute_menu(eap, entry, -1, saved);
                    break;
                }
            }
            entry = (*entry).next;
        }
    }
}
unsafe fn show_external(array: *mut PopupItem, size: i32, selected: i32, row: i32, col: i32) {
    use crate::decoration::{ApiData, ApiObject, ApiString};
    // SAFETY: `array` has `size` initialized `PopupItem`s and `cmdline_arena_array` zero-initializes slots.
    unsafe {
        let mut arena = crate::ui::Arena {
            current_block: ptr::null_mut(),
            position: 0,
            size: 0,
        };
        let count = size.max(0) as usize;
        let mut items = crate::options::host::cmdline_arena_array(&mut arena, count);
        if count > 0 {
            let entries = core::slice::from_raw_parts(array, count);
            let dst_items = core::slice::from_raw_parts_mut(items.items, count);
            for (dst, entry) in dst_items.iter_mut().zip(entries.iter()) {
                let mut fields = crate::options::host::cmdline_arena_array(&mut arena, 4);
                let dst_fields = core::slice::from_raw_parts_mut(fields.items, 4);
                for (slot, text) in
                    dst_fields
                        .iter_mut()
                        .zip([entry.text, entry.kind, entry.extra, entry.info])
                {
                    let length = if text.is_null() {
                        0
                    } else {
                        core::ffi::CStr::from_ptr(text.cast()).to_bytes().len()
                    };
                    *slot = ApiObject {
                        kind: 4,
                        data: ApiData {
                            string: ApiString {
                                data: text.cast(),
                                size: length,
                            },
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
unsafe fn display(
    array: *mut PopupItem,
    size: i32,
    selected: i32,
    changed: bool,
    start: i32,
    scratch: *mut c_void,
) {
    unsafe {
        pum_state(|state| {
            let grids = &*grid_host();
            if !state.visible.get() {
                state.external.set(
                    *crate::ui::ui_hf::extensions().add(1)
                        || (*globals_retired::State.get().cast_const().cast::<i32>()
                            & COMMAND_MODE
                            != 0
                            && *crate::ui::ui_hf::extensions().add(3)),
                );
            }
            state.rightleft.set(
                *globals_retired::State.get().cast_const().cast::<i32>() & COMMAND_MODE == 0
                    && reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                        *crate::value::window::host::current_win(),
                    )
                    .read(reovim_state::typed_refs::win::RIGHTLEFT)
                        != 0,
            );
            let border = border_width();
            let mut repeat = 0;
            loop {
                state.visible.set(true);
                state.drawn.set(true);
                validate_column(*crate::value::window::host::current_win());
                let current = *crate::value::window::host::current_win();
                let command =
                    *globals_retired::State.get().cast_const().cast::<i32>() & COMMAND_MODE != 0;
                let mut above = 0;
                let mut below = (*globals_retired::cmdline_row
                    .get()
                    .cast_const()
                    .cast::<i32>())
                .max(
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(current)
                        .read(reovim_state::typed_refs::win::ROW)
                        + reovim_state::typed_refs::WindowRef::from_raw_unchecked(current)
                            .read(reovim_state::typed_refs::win::VIEW_HEIGHT),
                );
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
                    current
                };
                state.window_row_offset.set(0);
                state.window_col_offset.set(0);
                let mut row;
                let mut col;
                if command {
                    let command_window = *globals_retired::cmdline_win
                        .get()
                        .cast_const()
                        .cast::<*mut c_void>();
                    let external_command = *crate::ui::ui_hf::extensions();
                    row = if !command_window.is_null() {
                        reovim_state::typed_refs::WindowRef::from_raw_unchecked(command_window)
                            .read(reovim_state::typed_refs::win::WROW)
                    } else if external_command {
                        0
                    } else {
                        *globals_retired::cmdline_row
                            .get()
                            .cast_const()
                            .cast::<i32>()
                    };
                    col = (if command_window.is_null() {
                        0
                    } else {
                        load::<i32>(
                            command_window,
                            crate::value::window::WIN_CONFIG
                                + crate::value::window::CONFIG_CMDLINE_OFFSET,
                        )
                    }) + start;
                    col %= if command_window.is_null() {
                        *globals_retired::Columns.get().cast_const().cast::<i32>()
                    } else {
                        reovim_state::typed_refs::WindowRef::from_raw_unchecked(command_window)
                            .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                    };
                    state.anchor_grid.set(if external_command { -1 } else { 1 });
                } else {
                    row = reovim_state::typed_refs::WindowRef::from_raw_unchecked(current)
                        .read(reovim_state::typed_refs::win::WROW);
                    col = if state.rightleft.get() {
                        reovim_state::typed_refs::WindowRef::from_raw_unchecked(current)
                            .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                            - reovim_state::typed_refs::WindowRef::from_raw_unchecked(current)
                                .read(reovim_state::typed_refs::win::WCOL)
                            - 1
                    } else {
                        reovim_state::typed_refs::WindowRef::from_raw_unchecked(current)
                            .read(reovim_state::typed_refs::win::WCOL)
                    };
                }
                if !target.is_null() {
                    let view = target
                        .cast::<u8>()
                        .add(crate::value::window::WIN_GRIDVIEW)
                        .cast::<crate::grid::controller::View>();
                    state.anchor_grid.set((*(*view).target).handle);
                    row += (*view).row;
                    col += (*view).col;
                    if (*view).target != grids.default() {
                        row += reovim_state::typed_refs::WindowRef::from_raw_unchecked(target)
                            .read(reovim_state::typed_refs::win::ROW);
                        col += reovim_state::typed_refs::WindowRef::from_raw_unchecked(target)
                            .read(reovim_state::typed_refs::win::COL);
                        if !*crate::ui::ui_hf::extensions().add(6) {
                            state.anchor_grid.set(1);
                        } else {
                            state.window_row_offset.set(
                                reovim_state::typed_refs::WindowRef::from_raw_unchecked(target)
                                    .read(reovim_state::typed_refs::win::ROW),
                            );
                            state.window_col_offset.set(
                                reovim_state::typed_refs::WindowRef::from_raw_unchecked(target)
                                    .read(reovim_state::typed_refs::win::COL),
                            );
                        }
                    }
                }
                if state.external.get() {
                    if changed {
                        show_external(
                            array,
                            size,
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
                let mut preview = *crate::value::window::host::first_win();
                while !preview.is_null()
                    && reovim_state::typed_refs::WindowRef::from_raw_unchecked(preview)
                        .read(reovim_state::typed_refs::win::PREVIEW)
                        == 0
                {
                    preview = reovim_state::typed_refs::WindowRef::from_raw_unchecked(preview)
                        .read(reovim_state::typed_refs::win::NEXT)
                        .cast();
                }
                if !preview.is_null() {
                    let current = *crate::value::window::host::current_win();
                    let preview_row =
                        reovim_state::typed_refs::WindowRef::from_raw_unchecked(preview)
                            .read(reovim_state::typed_refs::win::ROW);
                    let current_row =
                        reovim_state::typed_refs::WindowRef::from_raw_unchecked(current)
                            .read(reovim_state::typed_refs::win::ROW);
                    if preview_row < current_row {
                        above = preview_row
                            + reovim_state::typed_refs::WindowRef::from_raw_unchecked(preview)
                                .read(reovim_state::typed_refs::win::HEIGHT);
                    } else if preview_row
                        > current_row
                            + reovim_state::typed_refs::WindowRef::from_raw_unchecked(current)
                                .read(reovim_state::typed_refs::win::HEIGHT)
                    {
                        below = preview_row;
                    }
                }
                vertical(size, target, row, above, below, border);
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
                horizontal(target, col, border);
                if !set_selected(selected, repeat, scratch) {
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
            redraw(scratch);
        })
    }
}
// preview_text sets wrap=false and uses lnum=0, so init_charsize_arg always
// selects the fast path with no virtual-text iterator or wrapping services.
unsafe fn preview_line_width(window: *mut c_void, text: *mut u8) -> i32 {
    unsafe {
        let g = &*grid_host();
        let buffer = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
            .read(reovim_state::typed_refs::win::BUFFER);
        let widths = crate::value::mbyte::retired::reovim_width_options();
        let line = crate::render::LineOptions {
            use_tabstop: reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .read(reovim_state::typed_refs::win::LIST)
                == 0
                || load::<u32>(window, PREVIEW_WIDTH_OFFSETS[2]) != 0,
            wrap: false,
            emoji: widths.emoji,
            width1: 0,
            width2: 0,
            tabstop: load(buffer, PREVIEW_WIDTH_OFFSETS[0]),
            vartabs: load(buffer, PREVIEW_WIDTH_OFFSETS[1]),
            chartab: crate::value::expression::text::chartab(),
        };
        crate::render::reovim_linesize_unicode(
            text,
            0,
            i32::MAX,
            &line,
            &widths,
            crate::options::host::unicode_property(),
            crate::grapheme::utf8proc_grapheme_break_stateful,
            *g.arabic() != 0 && *g.bidi() == 0,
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

    fn line_cstrs(&self) -> impl Iterator<Item = *const u8> + '_ {
        self.lines.iter().map(|owned| owned.as_ptr())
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

unsafe fn preview_text(window: *mut c_void, info: *mut u8, line: *mut i32, max_width: *mut i32) {
    use crate::decoration::ApiError;
    // SAFETY: Caller guarantees valid preview `window`, optional NUL-terminated `info`, and out pointers.
    unsafe {
        let buffer = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
            .read(reovim_state::typed_refs::win::BUFFER);
        let modifiable = buffer.cast::<u8>().add(PREVIEW_BUFFER[0]).cast::<i32>();
        modifiable.write(1);
        let info_bytes = if info.is_null() {
            &[][..]
        } else {
            core::ffi::CStr::from_ptr(info.cast()).to_bytes()
        };
        let mut preview_buf = PreviewLinesBuf::from_info(info_bytes);
        let wrap = window
            .cast::<u8>()
            .add(crate::value::window::WIN_WRAP)
            .cast::<i32>();
        let saved_wrap = wrap.read();
        wrap.write(0);
        for line_ptr in preview_buf.line_cstrs() {
            let width = preview_line_width(window, line_ptr.cast_mut());
            *max_width = (*max_width).max(width);
        }
        wrap.write(saved_wrap);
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
        pum_buffer_set_lines(
            0,
            load(buffer, PREVIEW_BUFFER[1]),
            0,
            -1,
            false,
            replacement,
            &mut arena,
            &mut error,
        );
        *globals_retired::textlock.get().cast::<i32>() = saved_lock;
        if error.kind != -1 {
            crate::message::reovim_emsg(error.message);
            crate::options::host::clear_error(&mut error);
        }
        let memory = crate::options::host::cmdline_arena_finish(&mut arena);
        crate::options::host::cmdline_arena_free(memory);
        modifiable.write(0);
    }
}
unsafe fn set_info(selected: i32, info: *mut u8, scratch: *mut c_void) -> *mut c_void {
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
        if window.is_null() {
            window = crate::value::window::reovim_win_float_create_preview(false, true);
            // Preserve the Native failure path, including its existing suppression counters.
            if window.is_null() {
                return ptr::null_mut();
            }
            window
                .cast::<u8>()
                .add(crate::value::window::WIN_TOPLINE)
                .cast::<i32>()
                .write(1);
            window
                .cast::<u8>()
                .add(WINDOW_FIXED_BUFFER)
                .cast::<i32>()
                .write(1);
        }
        let mut line = 0;
        let mut width = 0;
        preview_text(window, info, &mut line, &mut width);
        reovim_base::editor_globals::set_no_u_sync(reovim_base::editor_globals::no_u_sync() - 1);
        *crate::value::window::host::redrawing_disabled() -= 1;
        crate::screen::reovim_redraw_later(window, REDRAW_NOT_VALID);
        if !adjust_info(window, width, scratch) {
            window = ptr::null_mut();
        }
        crate::autocmd::retired::unblock_autocmds();
        window
    }
}
unsafe fn mouse_event_option(enabled: bool) {
    use crate::decoration::{ApiData, ApiObject, ApiString};
    unsafe {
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
}
unsafe fn show_menu(
    menu: *mut crate::menu::ownership::Menu,
    eap: *mut c_void,
    saved: *mut c_void,
    config: *mut c_void,
) {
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
            let mut entry = (*menu).children;
            while !entry.is_null() {
                if crate::menu::reovim_menu_is_separator((*entry).displayed)
                    || (*entry).modes & (*entry).enabled & mode != 0
                {
                    state.size.set(state.size.get() + 1);
                }
                entry = (*entry).next;
            }
            if state.size.get() <= 0 {
                crate::menu::retired::reovim_menu_native_tree_error(1, ptr::null());
                return;
            }
            let count = state.size.get() as usize;
            let mut texts: Vec<Box<[u8]>> = Vec::with_capacity(count);
            let mut is_non_empty: Vec<bool> = Vec::with_capacity(count);
            let mut items: Vec<PopupItem> = Vec::with_capacity(count);
            entry = (*menu).children;
            while !entry.is_null() {
                let text = if crate::menu::reovim_menu_is_separator((*entry).displayed) {
                    c"".as_ptr().cast()
                } else if (*entry).modes & (*entry).enabled & mode != 0 {
                    (*entry).displayed
                } else {
                    ptr::null_mut()
                };
                if !text.is_null() {
                    let bytes = core::ffi::CStr::from_ptr(text.cast()).to_bytes_with_nul();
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
                entry = (*entry).next;
            }
            state.array.set(items.as_mut_ptr());
            compute_size_cached(true);
            state.scrollbar.set(0);
            state.height.set(state.size.get());
            state.rightleft.set(
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::value::window::host::current_win(),
                )
                .read(reovim_state::typed_refs::win::RIGHTLEFT)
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
                redraw(config);
                crate::screen::reovim_setcursor_mayforce(
                    *crate::value::window::host::current_win(),
                    true,
                );
                let key = crate::input::buffer::reovim_vgetc();
                if key == 27 || key == 3 || state.array.get().is_null() {
                    break;
                }
                if key == 13 || key == 10 {
                    execute_menu(menu, mode, eap, saved);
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
                        execute_menu(menu, mode, eap, saved);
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
unsafe fn make_popup(
    path: *const u8,
    mouse: i32,
    eap: *mut c_void,
    saved: *mut c_void,
    config: *mut c_void,
) {
    unsafe {
        if mouse == 0 {
            let window = *crate::value::window::host::current_win();
            let view = window
                .cast::<u8>()
                .add(crate::value::window::WIN_GRIDVIEW)
                .cast::<crate::grid::controller::View>();
            reovim_base::editor_globals::set_mouse_row(
                (*view).row
                    + reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                        .read(reovim_state::typed_refs::win::WROW),
            );
            reovim_base::editor_globals::set_mouse_col(
                (*view).col
                    + if reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                        .read(reovim_state::typed_refs::win::RIGHTLEFT)
                        != 0
                    {
                        reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                            .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                            - reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                                .read(reovim_state::typed_refs::win::WCOL)
                            - 1
                    } else {
                        reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                            .read(reovim_state::typed_refs::win::WCOL)
                    },
            );
            if *crate::ui::ui_hf::extensions().add(6) {
                reovim_base::editor_globals::set_mouse_grid((*(*view).target).handle);
            } else if (*view).target != (*grid_host()).default() {
                reovim_base::editor_globals::set_mouse_grid(0);
                reovim_base::editor_globals::set_mouse_row(
                    reovim_base::editor_globals::mouse_row()
                        + reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                            .read(reovim_state::typed_refs::win::ROW),
                );
                reovim_base::editor_globals::set_mouse_col(
                    reovim_base::editor_globals::mouse_col()
                        + reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                            .read(reovim_state::typed_refs::win::COL),
                );
            }
        }
        let menu = crate::menu::tree::reovim_menu_find(path);
        if !menu.is_null() {
            show_menu(menu, eap, saved, config);
        }
    }
}
unsafe fn enter_window(window: *mut c_void, undo: bool) {
    unsafe {
        crate::value::window::reovim_win_enter_ext(
            window,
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
unsafe fn valid_window(window: *mut c_void) -> bool {
    unsafe {
        crate::value::window::reovim_tabpage_win_valid(
            *crate::value::window::host::current_tab(),
            window,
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

unsafe fn set_selected(selected: i32, repeat: i32, scratch: *mut c_void) -> bool {
    // SAFETY: Caller passes valid popupmenu runtime state and `WinConfig` scratch buffer.
    unsafe {
        pum_state(|s| {
            let mut resized = false;
            let previous = s.selected.get();
            s.selected.set(selected);
            let flags = crate::input::complete::tail::reovim_get_cot_flags();
            let floating = flags & PREVIEW_FLAGS[1] != 0;
            if floating && (selected < 0 || (*s.array.get().add(selected as usize)).info.is_null())
            {
                let window = crate::value::window::reovim_win_float_find_preview();
                if !window.is_null() {
                    let config = window.cast::<u8>().add(crate::value::window::WIN_CONFIG);
                    config
                        .add(crate::value::window::CONFIG_HIDE)
                        .cast::<bool>()
                        .write(true);
                    core::slice::from_raw_parts_mut(
                        scratch.cast::<u8>(),
                        crate::value::window::CONFIG_SIZE,
                    )
                    .copy_from_slice(core::slice::from_raw_parts(
                        config,
                        crate::value::window::CONFIG_SIZE,
                    ));
                    crate::value::window::reovim_win_config_float(window, scratch);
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
                if !(*s.array.get().add(s.selected.get() as usize))
                    .info
                    .is_null()
                    && *globals_retired::Rows.get().cast_const().cast::<i32>() > 10
                    && repeat <= 1
                    && flags & (PREVIEW_FLAGS[0] | PREVIEW_FLAGS[1]) != 0
                    && !(flags & PREVIEW_FLAGS[0] != 0
                        && reovim_base::editor_globals::cmdwin_type() != 0)
                {
                    let saved_window = *crate::value::window::host::current_win();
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
                        if !window.is_null() {
                            enter_window(window, false);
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
                    if reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                        *crate::value::window::host::current_win(),
                    )
                    .read(reovim_state::typed_refs::win::PREVIEW)
                        != 0
                        || reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                            *crate::value::window::host::current_win(),
                        )
                        .read(reovim_state::typed_refs::win::FLOAT_INFO)
                    {
                        let mut result = 1;
                        let buffer = *crate::value::window::host::current_buf();
                        if !resized
                            && reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                                .read(reovim_state::typed_refs::buf::WINDOWS)
                                == 1
                            && reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                                .read(reovim_state::typed_refs::buf::FNAME)
                                .is_null()
                            && crate::storage::buffer::reovim_buffer_type(buffer, 5)
                            && *reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                                .read(reovim_state::typed_refs::buf::HIDDEN)
                                == b'w'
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
                                use crate::options::{OptionData, OptionString, OptionValue};
                                for (index, text) in SCRATCH_OPTIONS.into_iter().zip([
                                    None,
                                    None,
                                    Some(c"nofile"),
                                    Some(c"wipe"),
                                    None,
                                ]) {
                                    let value = if let Some(text) = text {
                                        OptionValue {
                                            kind: 2,
                                            data: OptionData {
                                                string: OptionString {
                                                    data: text.as_ptr().cast_mut().cast(),
                                                    size: text.to_bytes().len(),
                                                },
                                            },
                                        }
                                    } else {
                                        OptionValue {
                                            kind: 0,
                                            data: OptionData { boolean: 0 },
                                        }
                                    };
                                    crate::options::reovim_set_option_value_give_err(
                                        index,
                                        value,
                                        LOCAL_OPTION,
                                    );
                                }
                            }
                        }
                        if result == 1 {
                            let mut line = 0;
                            let mut width = 0;
                            preview_text(
                                *crate::value::window::host::current_win(),
                                (*s.array.get().add(s.selected.get() as usize)).info,
                                &mut line,
                                &mut width,
                            );
                            if repeat == 0 && !floating {
                                line = line
                                    .min(*globals_retired::p_pvh.get().cast_const().cast::<i64>()
                                        as i32);
                                if reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                                    *crate::value::window::host::current_win(),
                                )
                                .read(reovim_state::typed_refs::win::HEIGHT)
                                    < line
                                {
                                    crate::value::window::reovim_win_setheight_win(
                                        line,
                                        *crate::value::window::host::current_win(),
                                    );
                                    resized = true;
                                }
                            }
                            let buffer = *crate::value::window::host::current_buf();
                            buffer
                                .cast::<u8>()
                                .add(crate::value::window::BUFFER_CHANGED_FLAG)
                                .cast::<i32>()
                                .write(0);
                            buffer
                                .cast::<u8>()
                                .add(PREVIEW_BUFFER[0])
                                .cast::<i32>()
                                .write(0);
                            let window = *crate::value::window::host::current_win();
                            let top = window
                                .cast::<u8>()
                                .add(crate::value::window::WIN_TOPLINE)
                                .cast::<i32>();
                            if s.selected.get() != previous {
                                top.write(1);
                            } else if top.read()
                                > reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                                    .read(reovim_state::typed_refs::buf::LINES)
                            {
                                top.write(
                                    reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                                        .read(reovim_state::typed_refs::buf::LINES),
                                );
                            }
                            let cursor = window
                                .cast::<u8>()
                                .add(crate::value::window::host::win_cursor())
                                .cast::<crate::value::mbyte::Position>();
                            (*cursor).line = 1;
                            (*cursor).col = 0;
                            if floating
                                && !adjust_info(
                                    *crate::value::window::host::current_win(),
                                    width,
                                    scratch,
                                )
                                && valid_window(saved_window)
                            {
                                enter_window(saved_window, false);
                            }
                            if (*crate::value::window::host::current_win() != saved_window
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
                                    (*crate::value::window::host::current_win())
                                        .cast::<u8>()
                                        .add(crate::value::window::WIN_REDR_STATUS)
                                        .cast::<bool>()
                                        .write(false);
                                }
                                crate::cursor::viewport::reovim_validate_cursor(
                                    *crate::value::window::host::current_win(),
                                );
                                crate::screen::reovim_redraw_later(
                                    *crate::value::window::host::current_win(),
                                    REDRAW_SOME_VALID,
                                );
                                if resized && valid_window(saved_window) {
                                    reovim_base::editor_globals::set_no_u_sync(
                                        reovim_base::editor_globals::no_u_sync() + 1,
                                    );
                                    enter_window(saved_window, true);
                                    reovim_base::editor_globals::set_no_u_sync(
                                        reovim_base::editor_globals::no_u_sync() - 1,
                                    );
                                    (*screen_host())
                                        .update_topline(*crate::value::window::host::current_win());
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
unsafe fn advance(text: *const u8) -> usize {
    unsafe {
        if *text != 0 && *text < 128 && *text.add(1) < 128 {
            return 1;
        }
        let g = &*grid_host();
        crate::grapheme::reovim_cluster_len(
            text,
            0,
            false,
            crate::grapheme::utf8proc_grapheme_break_stateful,
            *g.arabic() != 0 && *g.bidi() == 0,
        ) as usize
    }
}
unsafe fn pointer_cells(text: *const u8, utf_only: bool) -> i32 {
    unsafe {
        if *text < 128 {
            return if utf_only {
                1
            } else {
                crate::value::expression::text::chartab()
                    .add(*text as usize)
                    .read() as i32
                    & 7
            };
        }
        let widths = crate::value::mbyte::retired::reovim_width_options();
        crate::unicode::reovim_unicode_ptr2cells(
            text,
            &widths,
            crate::options::host::unicode_property(),
        )
    }
}

unsafe fn utf_string_cells(text: *const u8) -> i32 {
    unsafe {
        let g = &*grid_host();
        let widths = crate::value::mbyte::retired::reovim_width_options();
        crate::unicode::reovim_string_cells(
            text,
            0,
            false,
            &widths,
            crate::options::host::unicode_property(),
            crate::grapheme::utf8proc_grapheme_break_stateful,
            *g.arabic() != 0 && *g.bidi() == 0,
        ) as i32
    }
}
unsafe fn redraw(config: *mut c_void) {
    use crate::grid::controller::abi as grid;
    unsafe {
        pum_state(|s| {
            let g = &*grid_host();
            let highlights = RENDER_HIGHLIGHTS;
            let attr_scroll = window_attribute(highlights[0]);
            let attr_thumb = window_attribute(highlights[1]);
            let trunc = load::<u32>(
                *crate::value::window::host::current_win(),
                TRUNCATION[usize::from(s.rightleft.get())],
            );
            let mut row = 0;
            let mut thumb_pos = 0;
            let mut thumb_height = 1;
            let win_end = if s.rightleft.get() {
                let win_ref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::value::window::host::current_win(),
                );
                win_ref.read(reovim_state::typed_refs::win::COL)
                    + win_ref.read(reovim_state::typed_refs::win::WIDTH)
            } else {
                0
            };
            let PumGridMetrics {
                mut grid_width,
                mut col_off,
                extra_space,
            } = compute_pum_grid_metrics(s.col.get(), s.width.get(), s.rightleft.get(), win_end);
            let base = config.cast::<u8>();
            core::ptr::write_bytes(base, 0, 480);
            base.add(4).cast::<i32>().write(-1);
            base.add(49).cast::<bool>().write(true);
            base.add(50).cast::<bool>().write(true);
            base.add(56).cast::<i32>().write(50);
            base.add(472).cast::<i32>().write(i32::MAX);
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
                if !crate::api::win_config::reovim_api_win_config_winborder(
                    config.cast(),
                    *crate::options::host::popup_border(),
                    &mut error,
                ) {
                    if error.kind != -1 {
                        crate::message::reovim_emsg(error.message);
                    }
                    crate::options::host::clear_error(&mut error);
                    return;
                }
                if crate::options::bytes(*crate::options::host::popup_border())
                    == crate::options::bytes(
                        *(&raw const globals_retired::opt_winborder_values)
                            .cast::<*const u8>()
                            .add(3),
                    )
                {
                    config
                        .cast::<u8>()
                        .add(BORDER_SHADOW)
                        .cast::<bool>()
                        .write(true);
                    let blend = crate::highlight_group::reovim_syn_check_group(
                        c"PmenuShadow".as_ptr().cast(),
                        11,
                    );
                    let through = crate::highlight_group::reovim_syn_check_group(
                        c"PmenuShadowThrough".as_ptr().cast(),
                        18,
                    );
                    let ids = &mut *config
                        .cast::<u8>()
                        .add(crate::value::window::CONFIG_BORDER_HL)
                        .cast::<[i32; 8]>();
                    apply_shadow_border_hl_ids(ids, through, blend);
                }
                let ids = &*config
                    .cast::<u8>()
                    .add(crate::value::window::CONFIG_BORDER_HL)
                    .cast::<[i32; 8]>();
                let attrs = &mut *config
                    .cast::<u8>()
                    .add(BORDER_ATTRIBUTES)
                    .cast::<[i32; 8]>();
                let base_border_attr = (*crate::highlight::core::active_attributes())
                    .add(highlights[8] as usize)
                    .read();
                for (&id, attr_slot) in ids.iter().zip(attrs.iter_mut()) {
                    *attr_slot = if id != 0 {
                        crate::highlight::core::hl_get_ui_attr(-1, highlights[8], id, false)
                    } else {
                        base_border_attr
                    };
                }
                crate::options::host::clear_error(&mut error);
                if s.scrollbar.get() != 0 {
                    border_char = grid::reovim_grid_schar_from_str(config.cast::<u8>().add(
                        crate::value::window::CONFIG_BORDER_CHARS
                            + 3 * crate::value::window::CONFIG_BORDER_CHAR_SIZE,
                    ));
                    border_attr = attrs[3];
                }
            }
            let shadow = load::<bool>(config, BORDER_SHADOW);
            let bordered = load::<bool>(config, crate::value::window::CONFIG_BORDER);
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
            if *crate::ui::ui_hf::extensions().add(6) {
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
                    config,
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
                    crate::grid::controller::abi::reovim_grid_grid_line_puts(
                        if s.rightleft.get() {
                            col_off + 1
                        } else {
                            col_off - 1
                        },
                        c" ".as_ptr().cast(),
                        1,
                        attr,
                    );
                }
                let mut col = col_off;
                let mut total = 0;
                let mut needs_trunc = false;
                let mut order = [0; 3];
                align_order(order.as_mut_ptr());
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
                    let mut width = 0;
                    let mut segment: *mut u8 = ptr::null_mut();
                    let mut text = get_item(index, kind);
                    let next_empty = j + 1 >= 3 || get_item(index, order[j + 1]).is_null();
                    if !text.is_null() {
                        loop {
                            // Do not scan/draw another segment from a negative grid column.
                            if s.rightleft.get() && col < 0 {
                                needs_trunc |= *text != 0;
                                break;
                            }
                            if segment.is_null() {
                                segment = text;
                            }
                            let cells = pointer_cells(text, false);
                            if *text != 0 && *text != b'\t' && total + cells <= s.width.get() {
                                width += cells;
                                text = text.add(advance(text));
                                continue;
                            }
                            let limit = s.width.get();
                            let saved = *text;
                            if saved != 0 {
                                *text = 0;
                            }
                            let ascii = printable_ascii(segment);
                            let translated = if ascii.is_null() {
                                crate::value::expression::text::reovim_transstr(segment, true)
                            } else {
                                ascii
                            };
                            if saved != 0 {
                                *text = saved;
                            }
                            let attrs = if kind == 0 {
                                text_attrs(
                                    translated,
                                    hlf,
                                    (*s.array.get().add(index as usize)).abbreviation_highlight,
                                )
                            } else {
                                ptr::null_mut()
                            };
                            if s.rightleft.get() {
                                let reversed = crate::text_unicode::reovim_text_reverse_clusters(
                                    translated,
                                    crate::grapheme::utf8proc_grapheme_break_stateful,
                                    *g.arabic() != 0 && *g.bidi() == 0,
                                    text_alloc(),
                                );
                                let mut start = reversed;
                                let mut cells = utf_string_cells(start);
                                let padding = if next_empty { 0 } else { 2 };
                                if limit - total < cells + padding {
                                    needs_trunc = true;
                                }
                                if col - cells < col_off - limit {
                                    loop {
                                        cells -= pointer_cells(start, true);
                                        start = start.add(advance(start));
                                        if col - cells >= col_off - limit {
                                            break;
                                        }
                                    }
                                    if col - cells > col_off - limit {
                                        start = start.sub(1);
                                        *start = b'<';
                                        cells += 1;
                                    }
                                }
                                if attrs.is_null() {
                                    crate::grid::controller::abi::reovim_grid_grid_line_puts(
                                        col - cells + 1,
                                        start,
                                        -1,
                                        attr,
                                    );
                                } else {
                                    grid_puts_with_attrs(col - cells + 1, cells, start, -1, attrs);
                                }
                                reovim_base::allocation::ops::free(reversed.cast());
                                if ascii.is_null() {
                                    reovim_base::allocation::ops::free(translated.cast());
                                }
                                col -= width;
                            } else {
                                let mut cells = utf_string_cells(translated);
                                let padding = if next_empty { 0 } else { 2 };
                                if limit - total < cells + padding {
                                    needs_trunc = true;
                                }
                                if needs_trunc {
                                    let available = limit - total;
                                    let mut end = translated;
                                    let mut displayed = 0;
                                    while *end != 0 {
                                        let cells = pointer_cells(end, true);
                                        if displayed + cells > available {
                                            break;
                                        }
                                        displayed += cells;
                                        end = end.add(advance(end));
                                    }
                                    *end = 0;
                                    cells = displayed;
                                    width = displayed;
                                }
                                if attrs.is_null() {
                                    crate::grid::controller::abi::reovim_grid_grid_line_puts(
                                        col, translated, -1, attr,
                                    );
                                } else {
                                    grid_puts_with_attrs(col, cells, translated, -1, attrs);
                                }
                                if ascii.is_null() {
                                    reovim_base::allocation::ops::free(translated.cast());
                                }
                                col += width;
                            }
                            if *text != b'\t' {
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
                                crate::grid::controller::abi::reovim_grid_grid_line_puts(
                                    first,
                                    c"  ".as_ptr().cast(),
                                    end - first,
                                    attr,
                                );
                            }
                            col += if s.rightleft.get() { -2 } else { 2 };
                            total += 2;
                            segment = ptr::null_mut();
                            width = 0;
                            text = text.add(advance(text));
                        }
                    }
                    let padding = if j > 0 {
                        item_widths[order[1] as usize] + if last_abbr { 0 } else { 1 }
                    } else {
                        i32::from(kind == 0)
                    };
                    if j == 2
                        || (next_empty
                            && (j == 1 || (j == 0 && get_item(index, order[j + 2]).is_null())))
                        || basic + padding >= s.width.get()
                    {
                        break;
                    }
                    if s.rightleft.get() {
                        grid::reovim_grid_grid_line_fill(
                            col_off - basic - padding + 1,
                            col + 1,
                            fill,
                            original_attr,
                        );
                        col = col_off - basic - padding;
                    } else {
                        grid::reovim_grid_grid_line_fill(
                            col,
                            col_off + basic + padding,
                            fill,
                            original_attr,
                        );
                        col = col_off + basic + padding;
                    }
                    total = basic + padding;
                }
                if s.rightleft.get() {
                    let left = col_off - s.width.get() + 1;
                    grid::reovim_grid_grid_line_fill(left, col + 1, fill, original_attr);
                    if needs_trunc {
                        (*g.chars()).add(left as usize).write(if trunc != 0 {
                            trunc
                        } else {
                            u32::from_ne_bytes([b'<', 0, 0, 0])
                        });
                        (*g.attrs()).add(left as usize).write(trunc_attr);
                        if s.width.get() > 1 && (*g.chars()).add((left + 1) as usize).read() == 0 {
                            (*g.chars()).add((left + 1) as usize).write(fill);
                        }
                    }
                } else {
                    let right = col_off + s.width.get();
                    grid::reovim_grid_grid_line_fill(col, right, fill, original_attr);
                    if needs_trunc {
                        if s.width.get() > 1 && (*g.chars()).add((right - 1) as usize).read() == 0 {
                            (*g.chars()).add((right - 2) as usize).write(fill);
                        }
                        (*g.chars()).add((right - 1) as usize).write(if trunc != 0 {
                            trunc
                        } else {
                            u32::from_ne_bytes([b'>', 0, 0, 0])
                        });
                        (*g.attrs()).add((right - 1) as usize).write(trunc_attr);
                    }
                }
                if s.scrollbar.get() > 0 {
                    let thumb = i >= thumb_pos && i < thumb_pos + thumb_height;
                    let styled = has_border && !shadow;
                    grid::reovim_grid_grid_line_put_schar(
                        col_off
                            + if s.rightleft.get() {
                                -s.width.get()
                            } else {
                                s.width.get()
                            },
                        if styled && !thumb { border_char } else { fill },
                        if thumb {
                            attr_thumb
                        } else if styled {
                            border_attr
                        } else {
                            attr_scroll
                        },
                    );
                }
                grid::reovim_grid_grid_line_flush();
                row += 1;
            }
        })
    }
}
// The caller supplies a Native WinConfig scratch value to preserve the C by-value call.
unsafe fn adjust_info(window: *mut c_void, width: i32, scratch: *mut c_void) -> bool {
    unsafe {
        let config = window.cast::<u8>().add(crate::value::window::WIN_CONFIG);
        pum_state(|state| {
            let Some((new_width, new_col)) = compute_info_popup_placement(
                state.col.get(),
                state.width.get(),
                border_width().max(state.scrollbar.get()),
                *globals_retired::Columns.get().cast_const().cast::<i32>(),
                width,
            ) else {
                config
                    .add(crate::value::window::CONFIG_HIDE)
                    .cast::<bool>()
                    .write(true);
                return false;
            };
            config
                .add(crate::value::window::CONFIG_WIDTH)
                .cast::<i32>()
                .write(new_width);
            config
                .add(crate::value::window::CONFIG_COL)
                .cast::<f64>()
                .write(new_col as f64);
            config
                .add(crate::value::window::CONFIG_ANCHOR)
                .cast::<i32>()
                .write(0);
            let buffer = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .read(reovim_state::typed_refs::win::BUFFER);
            let count = reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                .read(reovim_state::typed_refs::buf::LINES);
            window
                .cast::<u8>()
                .add(crate::value::window::WIN_VIEW_WIDTH)
                .cast::<i32>()
                .write(new_width);
            let height = line_height(
                window,
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                    .read(reovim_state::typed_refs::win::TOPLINE),
                count,
                *globals_retired::Rows.get().cast_const().cast::<i32>(),
            );
            config
                .add(crate::value::window::CONFIG_HEIGHT)
                .cast::<i32>()
                .write(height);
            config
                .add(crate::value::window::CONFIG_ROW)
                .cast::<f64>()
                .write(state.row.get() as f64);
            config
                .add(crate::value::window::CONFIG_HIDE)
                .cast::<bool>()
                .write(false);
            core::slice::from_raw_parts_mut(
                scratch.cast::<u8>(),
                crate::value::window::CONFIG_SIZE,
            )
            .copy_from_slice(core::slice::from_raw_parts(
                config,
                crate::value::window::CONFIG_SIZE,
            ));
            crate::value::window::reovim_win_config_float(window, scratch);
            true
        })
    }
}
macro_rules! export {
    ($name:ident, ($($arg:ident:$ty:ty),*) -> $ret:ty, $body:block) => {
        /// # Safety
        /// Popup state, Native objects and output storage obey the original popupmenu contract.
        pub unsafe fn $name($($arg:$ty),*) -> $ret {
            unsafe { $body }
        }
    };
}
export!(reovim_pum_compute_size, () -> (), {compute_size_cached(true)});
export!(reovim_pum_compute_vertical_placement, (size:i32,target:*mut c_void,cursor:i32,above:i32,below:i32,border:i32) -> (), {vertical(size,target,cursor,above,below,border)});
export!(reovim_pum_set_width_aligned, (width:i32,available:i32) -> bool, {aligned_width(width,available)});
export!(reovim_pum_compute_horizontal_placement, (target:*mut c_void,cursor:i32,border:i32) -> (), {horizontal(target,cursor,border)});
export!(reovim_pum_border_width, () -> i32, {border_width()});
export!(reovim_pum_align_order, (order:*mut i32) -> (), {align_order(order)});
export!(reovim_pum_get_item, (index:i32,kind:i32) -> *mut u8, {get_item(index,kind)});
export!(reovim_pum_user_attr_combine, (index:i32,kind:i32,attr:i32) -> i32, {user_attribute(index,kind,attr)});
export!(reovim_pum_check_clear, () -> (), {check_clear()});
export!(reovim_pum_undisplay, (immediate:bool) -> (), {undisplay(immediate)});
/// # Safety
/// Popup state, Native objects and output storage obey the original popupmenu contract.
pub unsafe fn reovim_pum_clear() {
    pum_state(PumRuntimeState::clear_first);
}
/// # Safety
/// Popup state, Native objects and output storage obey the original popupmenu contract.
pub unsafe fn reovim_pum_visible() -> bool {
    pum_state(|s| s.visible.get())
}
/// # Safety
/// Popup state, Native objects and output storage obey the original popupmenu contract.
pub unsafe fn reovim_pum_drawn() -> bool {
    pum_state(PumRuntimeState::is_drawn_internal)
}
/// # Safety
/// Popup state, Native objects and output storage obey the original popupmenu contract.
pub unsafe fn reovim_pum_invalidate() {
    pum_state(PumRuntimeState::invalidate);
}
export!(reovim_pum_recompose, () -> (), {crate::compositor::reovim_ui_comp_compose_grid(pum_grid())});
export!(reovim_pum_ext_select_item, (item:i32,insert:bool,finish:bool) -> (), {ext_select(item,insert,finish)});
export!(reovim_pum_get_height, () -> i32, {height()});

export!(reovim_pum_position_at_mouse, (width:i32) -> (), {position_at_mouse(width)});
export!(reovim_pum_select_mouse_pos, () -> (), {select_mouse()});
export!(reovim_pum_ui_flush, () -> (), {ui_flush()});

export!(reovim_pum_grid_puts_with_attrs, (col:i32,cells:i32,text:*const u8,length:i32,attrs:*const i32) -> (), {grid_puts_with_attrs(col,cells,text,length,attrs)});

export!(reovim_pum_set_event_info, (dictionary:*mut crate::value::Dict) -> (), {event_info(dictionary)});

export!(reovim_pum_compute_text_attrs, (text:*mut u8,kind:i32,user:i32) -> *mut i32, {
    // The export hands out an owned array; `text_attrs` returns a borrowed scratch row.
    // SAFETY: `attrs` holds `string_width(text)` cells, the size of the new allocation.
    let attrs=text_attrs(text,kind,user);if attrs.is_null() {return ptr::null_mut();}
    let length=string_width(text) as usize;
    let owned=crate::allocation::reovim_xmalloc(core::mem::size_of::<i32>()*length).cast::<i32>();
    if length > 0 {
        core::slice::from_raw_parts_mut(owned, length)
            .copy_from_slice(core::slice::from_raw_parts(attrs, length));
    }
    owned
});

export!(reovim_pum_execute_menu, (menu:*mut crate::menu::ownership::Menu,mode:i32,eap:*mut c_void,saved:*mut c_void) -> (), {execute_menu(menu,mode,eap,saved)});

export!(reovim_pum_adjust_info_position, (window:*mut c_void,width:i32,scratch:*mut c_void) -> bool, {adjust_info(window,width,scratch)});

export!(reovim_pum_display, (array:*mut PopupItem,size:i32,selected:i32,changed:bool,start:i32,scratch:*mut c_void) -> (), {display(array,size,selected,changed,start,scratch)});

export!(reovim_pum_preview_set_text, (window:*mut c_void,info:*mut u8,line:*mut i32,max_width:*mut i32) -> (), {preview_text(window,info,line,max_width)});

export!(reovim_pum_set_info, (selected:i32,info:*mut u8,scratch:*mut c_void) -> *mut c_void, {set_info(selected,info,scratch)});

export!(reovim_pum_show_popupmenu, (menu:*mut crate::menu::ownership::Menu,eap:*mut c_void,saved:*mut c_void,config:*mut c_void) -> (), {show_menu(menu,eap,saved,config)});
export!(reovim_pum_make_popup, (path:*const u8,mouse:i32,eap:*mut c_void,saved:*mut c_void,config:*mut c_void) -> (), {make_popup(path,mouse,eap,saved,config)});

export!(reovim_pum_set_selected, (selected:i32,repeat:i32,scratch:*mut c_void) -> bool, {set_selected(selected,repeat,scratch)});

export!(reovim_pum_redraw, (config:*mut c_void) -> (), {redraw(config)});

pub(crate) use retired::redraw_with_host as redraw_with_scratch;

pub(crate) mod retired;

#[inline(always)]
#[allow(clippy::too_many_arguments)]
unsafe fn pum_float_position(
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
    unsafe {
        crate::ui::retired::ui_call_win_float_pos(
            grid,
            win as i32,
            anchor,
            anchor_grid,
            anchor_row,
            anchor_col,
            mouse_enabled,
            zindex,
            compindex,
            screen_row,
            screen_col,
        );
    }
}
#[inline(always)]
#[allow(clippy::too_many_arguments)]
unsafe fn pum_buffer_set_lines(
    channel: u64,
    buffer: i32,
    start: i64,
    end: i64,
    strict: bool,
    replacement: crate::decoration::ApiArray,
    arena: *mut crate::ui::Arena,
    err: *mut crate::decoration::ApiError,
) {
    unsafe {
        crate::api::incoming::reovim_api_direct_nvim_buf_set_lines(
            channel,
            buffer,
            start,
            end,
            strict,
            replacement,
            arena.cast(),
            err,
        );
    }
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

        let fp1 = pum_slices_fingerprint(&[
            (Some(&text0[..3]), Some(b"f"), None),
            (Some(b"bar"), None, None),
        ]);
        let mut cache = PumSizeCache::new();
        assert_eq!(cache.lookup(true, opts, gen1, 2, fp1), None);
        cache.store(gen1, 2, fp1, 3, 2, 0);

        // Unchanged items with same generation -> cache hit.
        assert_eq!(cache.lookup(false, opts, gen1, 2, fp1), Some((3, 2, 0)));

        // Mutate item text in place at the exact same buffer address
        // (simulating ABA heap reuse with the same size and `changed == false`).
        text0.copy_from_slice(b"foobar");
        assert_eq!(text0.as_ptr() as usize, saved_addr);

        let fp2 = pum_slices_fingerprint(&[
            (Some(&text0[..6]), Some(b"f"), None),
            (Some(b"bar"), None, None),
        ]);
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
        let fp = pum_slices_fingerprint(&[(Some(b"alpha"), None, None)]);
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
        let fp_null = pum_slices_fingerprint(&[(Some(b"ab"), None, None)]);
        let fp_empty = pum_slices_fingerprint(&[(Some(b"ab"), Some(b""), None)]);
        let fp_ab_c = pum_slices_fingerprint(&[(Some(b"ab"), Some(b"c"), None)]);
        let fp_a_bc = pum_slices_fingerprint(&[(Some(b"a"), Some(b"bc"), None)]);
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
}
