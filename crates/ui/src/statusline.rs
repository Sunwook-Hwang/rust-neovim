//! Status-line rendering borrows native strings, click arrays and screen storage.
use crate::screen::Screen;
use crate::value::TypedPayload;
use crate::value::window::host::{
    buffers_live_iter, curbuf_live, curwin_live, firstwin_live, is_window_aucmd,
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_base::arena::{TabpageId, WindowId};
use reovim_base::click_table::{self, ClickAction, ClickArea, ClickTable};
use reovim_base::typed_refs::BufferText;
use reovim_state::typed_refs::{
    BufferRef, FieldOffset, LiveWindow, WindowRef, WindowTag, buf, win,
};
use std::rc::Rc;
/// A click item of a drawn line: `action` holds from the text at `start` on.
#[derive(Clone)]
pub struct ClickRecord {
    pub action: ClickAction,
    pub start: *const u8,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct HighlightRecord {
    pub start: *mut u8,
    pub user_highlight: i32,
    pub item: i32,
}
#[repr(C)]
pub struct StatusColumn {
    pub width: i32,
    pub line: i32,
    pub sign_cursorline: i32,
    pub draw: bool,
    pub highlights: *mut HighlightRecord,
    pub fold: crate::screen::FoldInfo,
    pub fold_columns: [i32; 9],
    pub signs: [crate::decoration::SignTextAttrs; 9],
}

impl Default for StatusColumn {
    #[inline]
    fn default() -> Self {
        Self {
            width: 0,
            line: 0,
            sign_cursorline: 0,
            draw: false,
            highlights: ptr::null_mut(),
            fold: crate::screen::FoldInfo::default(),
            fold_columns: [0; 9],
            signs: [crate::decoration::SignTextAttrs {
                text: [0, 0],
                highlight: 0,
            }; 9],
        }
    }
}
/// `MAXPATHL`
pub(crate) const NAME_CAPACITY: usize = 4096;
/// `offsetof(win_T, w_p_fcs_chars.stl)`
pub(crate) const FILL_ACTIVE: usize = 280;
/// `offsetof(win_T, w_p_fcs_chars.stlnc)`
pub(crate) const FILL_INACTIVE: usize = 284;
/// `offsetof(win_T, w_p_fcs_chars.vert)`
pub(crate) const FILL_VERTICAL: usize = 304;
const WIN_FILL_ACTIVE: FieldOffset<WindowTag, u32> = FieldOffset::new(FILL_ACTIVE);
const WIN_FILL_INACTIVE: FieldOffset<WindowTag, u32> = FieldOffset::new(FILL_INACTIVE);
const WIN_FILL_VERTICAL: FieldOffset<WindowTag, u32> = FieldOffset::new(FILL_VERTICAL);
const WIN_BAR_CHAR: FieldOffset<WindowTag, u32> = FieldOffset::new(288);
/// `HLF_S`
pub(crate) const ACTIVE_HIGHLIGHT: i32 = 19;
/// `HLF_SNC`
pub(crate) const INACTIVE_HIGHLIGHT: i32 = 20;
/// `HLF_C`
pub(crate) const SEPARATOR_HIGHLIGHT: i32 = 21;
/// `kOptStatuscolumn`
pub(crate) const STATUSCOLUMN_OPTION: i32 = crate::options::ids::K_OPT_STATUSCOLUMN;
/// `OPT_LOCAL`
pub(crate) const LOCAL_OPTION: i32 = 2;
/// `offsetof(buf_T, b_ffname)`
pub(crate) const BUFFER_FULLNAME: usize = reovim_base::typed_refs::buf::FULL_NAME.offset();
/// `kOptInvalid`
pub(crate) const INVALID_OPTION: i32 = -1;
/// `MAX_STCWIDTH`
pub(crate) const MAXIMUM_STATUS_WIDTH: i32 = 47;
/// `SID_ERROR`
pub(crate) const ERROR_SCRIPT_ID: i32 = -5;
#[allow(unused)]
pub(crate) mod status_hf {
    use super::*;

    #[inline(always)]
    pub(crate) fn screen() -> *const Screen {
        &Screen
    }
    #[inline(always)]
    pub(crate) fn status_busy() -> bool {
        retired::status_busy()
    }
    #[inline(always)]
    pub(crate) fn set_status_busy(v: bool) {
        retired::set_status_busy(v);
    }
    #[inline(always)]
    pub(crate) fn winbar_busy() -> bool {
        retired::winbar_busy()
    }
    #[inline(always)]
    pub(crate) fn set_winbar_busy(v: bool) {
        retired::set_winbar_busy(v);
    }
    #[inline(always)]
    pub(crate) fn custom_busy() -> bool {
        retired::custom_busy()
    }
    #[inline(always)]
    pub(crate) fn set_custom_busy(v: bool) {
        retired::set_custom_busy(v);
    }
    #[inline(always)]
    pub(crate) fn name_buffer() -> *mut u8 {
        crate::startup::globals_retired::NameBuff.get().cast()
    }
    #[inline(always)]
    pub(crate) fn name_capacity() -> usize {
        NAME_CAPACITY
    }
    #[inline(always)]
    pub(crate) fn virtual_line_variable() -> i32 {
        103
    }
    #[inline(always)]
    pub(crate) fn line_variable() -> i32 {
        9
    }
    #[inline(always)]
    pub(crate) fn relative_line_variable() -> i32 {
        102
    }
    #[inline(always)]
    pub(crate) fn render_busy() -> bool {
        retired::render_busy()
    }
    #[inline(always)]
    pub(crate) fn set_render_busy(v: bool) {
        retired::set_render_busy(v);
    }
    #[inline(always)]
    pub(crate) fn external_ruler() -> bool {
        retired::did_show_ext_ruler()
    }
    #[inline(always)]
    pub(crate) fn set_external_ruler(v: bool) {
        retired::set_did_show_ext_ruler(v);
    }
    #[inline(always)]
    pub(crate) fn winbar_character() -> usize {
        288
    }
    #[inline(always)]
    pub(crate) fn option_indices() -> [i32; 4] {
        [302, 355, 241, 294]
    }
    #[inline(always)]
    pub(crate) fn groups() -> [i32; 4] {
        [54, 65, 66, 63]
    }
    pub(crate) use retired::reovim_status_global_attribute as global_attribute;
    #[inline(always)]
    pub(super) fn builder() -> *mut retired::StatusBuilder {
        retired::builder_ptr()
    }
    #[inline(always)]
    pub(crate) fn allowed_items() -> *const u8 {
        retired::STL_ALL.as_ptr()
    }
    #[inline(always)]
    pub(crate) fn ruler_column_drawn() -> i32 {
        retired::ruler_column()
    }
    #[inline(always)]
    pub(crate) fn set_ruler_column_drawn(v: i32) {
        retired::set_ruler_column(v);
    }
    #[inline(always)]
    pub(crate) fn tab_groups() -> [i32; 3] {
        [52, 53, 23]
    }
    #[inline(always)]
    pub(crate) fn path_flags() -> u32 {
        retired::PATH_FLAGS
    }
    #[inline]
    pub(crate) fn virtual_column(win: reovim_state::typed_refs::LiveWindow<'_>, out: &mut i32) {
        let mut pos = crate::cursor::cursor_pos(win);
        crate::cursor::plines::vvcol(win, &mut pos, None, Some(out), None);
        crate::cursor::with_cursor_mut(win, |cursor| *cursor = pos);
    }
}

fn slice_cluster_len(bytes: &[u8], arabic: bool) -> usize {
    crate::grapheme::cluster_len_slice::<false>(bytes, arabic, |a, b, state| {
        crate::utf8proc::grapheme_break_stateful(a, b, Some(state))
    })
}

fn slice_character_cells_with(bytes: &[u8], table: &crate::unicode::WidthTable<'_>) -> i32 {
    let first = bytes.first().copied().unwrap_or(0);
    if first < 128 {
        table.chartab.cells(first)
    } else {
        crate::grid::controller::slice_ptr2cells(bytes, table)
    }
}

fn slice_character_cells(bytes: &[u8]) -> i32 {
    crate::grid::controller::with_width_table(|table| slice_character_cells_with(bytes, table))
}

fn slice_text_width_with(
    mut bytes: &[u8],
    table: &crate::unicode::WidthTable<'_>,
    arabic: bool,
) -> i32 {
    let mut total = 0i32;
    while let Some(&first) = bytes.first() {
        if first == 0 {
            break;
        }
        let cells = slice_character_cells_with(bytes, table);
        total = total.wrapping_add(cells);
        let step = slice_cluster_len(bytes, arabic).max(1);
        bytes = &bytes[step..];
    }
    total
}

fn slice_text_width(bytes: &[u8], arabic: bool) -> i32 {
    crate::grid::controller::with_width_table(|table| slice_text_width_with(bytes, table, arabic))
}

/// The cells that `text` takes.
pub(crate) fn string_width(text: &[u8]) -> i32 {
    slice_text_width(text, reovim_base::live_state::arabic_shaping())
}

pub(crate) fn slice_cluster_cells(bytes: &[u8]) -> i32 {
    crate::grid::controller::with_width_table(|table| {
        crate::grid::controller::slice_ptr2cells(bytes, table)
    })
}
fn number_value(number: i64) -> crate::value::Value {
    crate::value::Value::new(TypedPayload::Number(number))
}
fn format_decimal_slice(value: i64, trailing_comma: bool, out: &mut [u8]) -> i32 {
    let mut digits = [0u8; 24];
    let mut len = 0usize;
    let negative = value < 0;
    let mut n = value.unsigned_abs();
    loop {
        digits[len] = b'0' + (n % 10) as u8;
        len += 1;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    let total = usize::from(negative) + len + usize::from(trailing_comma);
    if !out.is_empty() {
        let limit = out.len() - 1;
        let mut pos = 0usize;
        if negative && pos < limit {
            out[pos] = b'-';
            pos += 1;
        }
        for &d in digits[..len].iter().rev() {
            if pos >= limit {
                break;
            }
            out[pos] = d;
            pos += 1;
        }
        if trailing_comma && pos < limit {
            out[pos] = b',';
            pos += 1;
        }
        out[pos] = 0;
    }
    total as i32
}

fn format_count(out: &mut [u8], number: i32) -> i32 {
    format_decimal_slice(i64::from(number), false, out)
}
fn format_line(out: &mut [u8], line: i64) -> i32 {
    format_decimal_slice(line, true, out)
}
/// Formats a non-negative integer in base 10 or uppercase base 16 into `buf` (at most 16 bytes),
/// returning the written slice.
fn format_uint_radix(mut value: u32, base: u32, buf: &mut [u8; 16]) -> &[u8] {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut pos = buf.len();
    loop {
        pos -= 1;
        buf[pos] = HEX[(value % base) as usize];
        value /= base;
        if value == 0 {
            break;
        }
    }
    &buf[pos..]
}

/// Pure Safe Rust formatter for numeric statusline items, replacing the C `printf` format-string
/// builder and `vsnprintf_values` call in `reovim_stl_output_item`.
///
/// Writes a NUL-terminated result into `out` (truncating to `out.len() - 1` bytes) and returns
/// the number of bytes written excluding the NUL terminator.
fn format_stl_number(
    out: &mut [u8],
    number: i32,
    base: i32,
    mut minimum: i32,
    maximum: i32,
    zero_pad: bool,
    dash_prefix: bool,
) -> usize {
    if out.is_empty() {
        return 0;
    }
    let limit = out.len() - 1;
    let mut pos = 0usize;
    let push_byte = |out: &mut [u8], pos: &mut usize, b: u8| {
        if *pos < limit {
            out[*pos] = b;
            *pos += 1;
        }
    };
    let push_slice = |out: &mut [u8], pos: &mut usize, bytes: &[u8]| {
        let avail = limit.saturating_sub(*pos);
        let n = bytes.len().min(avail);
        out[*pos..*pos + n].copy_from_slice(&bytes[..n]);
        *pos += n;
    };

    if dash_prefix {
        push_byte(out, &mut pos, b'-');
        minimum -= 1;
    }

    let radix = if base == 16 { 16 } else { 10 };
    let mut digits = 1;
    let mut n = number;
    while n >= radix {
        digits += 1;
        n /= radix;
    }
    if dash_prefix {
        digits += 1;
    }

    let mut num_buf = [0u8; 16];
    if digits > maximum {
        digits += 2;
        let exponent = digits - maximum;
        let mut mantissa = number;
        while digits > maximum {
            mantissa /= radix;
            digits -= 1;
        }
        let m_str = format_uint_radix(mantissa as u32, radix as u32, &mut num_buf);
        push_slice(out, &mut pos, m_str);
        push_byte(out, &mut pos, b'>');
        let mut exp_buf = [0u8; 16];
        let e_str = format_uint_radix(exponent.max(0) as u32, radix as u32, &mut exp_buf);
        push_slice(out, &mut pos, e_str);
    } else {
        let num_str = format_uint_radix(number as u32, radix as u32, &mut num_buf);
        let width = minimum.unsigned_abs() as usize;
        let pad = width.saturating_sub(num_str.len());
        if minimum < 0 {
            push_slice(out, &mut pos, num_str);
            for _ in 0..pad {
                push_byte(out, &mut pos, b' ');
            }
        } else {
            let pad_byte = if zero_pad { b'0' } else { b' ' };
            for _ in 0..pad {
                push_byte(out, &mut pos, pad_byte);
            }
            push_slice(out, &mut pos, num_str);
        }
    }

    out[pos] = 0;
    pos
}

macro_rules! export {
    ($name:ident, ($($arg:ident : $ty:ty),*) -> $ret:ty, $body:block) => {
        /// # Safety
        /// Host and pointers obey the native status-line lifetime and allocation contracts.
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: Caller satisfies the status-line ABI contract for `host` and pointer arguments.
            unsafe { $body }
        }
    };
}
/// Spreads the click `records` of a line over its first `width` columns (`stl_fill_click_defs`).
/// Each record starts at a byte of `text` (whose first byte lives at address `text_base`);
/// the bytes before it are `measure`d to find the record's first column.
fn spread_clicks(
    table: &mut ClickTable,
    records: &[ClickRecord],
    text: &[u8],
    text_base: usize,
    (width, tabline): (i32, bool),
    measure: &dyn Fn(&[u8]) -> i32,
) {
    let mut column = 0;
    let mut length = 0;
    let mut cursor = 0usize;
    let mut current = &ClickAction::None;
    for record in records {
        let start = (record.start as usize)
            .saturating_sub(text_base)
            .min(text.len());
        if start > cursor {
            length += measure(&text[cursor..start]);
        }
        debug_assert!(length <= width);
        table.fill(column..length, current);
        column = column.max(length);
        cursor = start;
        // Only the tab line has tab page labels.
        current = match &record.action {
            ClickAction::SelectTab(_) | ClickAction::CloseTab(_) if !tabline => &ClickAction::None,
            action => action,
        };
    }
    table.fill(column..width, current);
}
/// Fills `table` from the click `records` that point into the drawn line `text`.
fn fill_click_table(
    table: &mut ClickTable,
    records: &[ClickRecord],
    text: &[u8],
    width: i32,
    tabline: bool,
) {
    let arabic = reovim_base::live_state::arabic_shaping();
    let measure = |span: &[u8]| slice_text_width(span, arabic);
    let base = text.as_ptr() as usize;
    spread_clicks(table, records, text, base, (width, tabline), &measure);
}
/// Pure Safe Rust check whether `win` is horizontally connected to a sibling frame
/// (`stl_connected`: true when some ancestor frame has a next non-column sibling).
pub fn is_window_connected(w: LiveWindow<'_>) -> bool {
    let mut frame = w.frame();
    while let Some(fr) = frame {
        let Some(parent) = fr.parent() else {
            break;
        };
        if parent.layout() == reovim_base::typed_refs::FrameLayout::Col {
            if fr.next().is_some() {
                break;
            }
        } else if fr.next().is_some() {
            return true;
        }
        frame = Some(parent);
    }
    false
}

/// Pure Safe Rust predicate for redrawing a window's winbar.
fn should_redraw_winbar(w: LiveWindow<'_>, global_winbar: &[u8]) -> bool {
    w.bar_height() != 0
        && crate::screen::reovim_redrawing()
        && (!global_winbar.is_empty() || !w.read_cstr_bytes(win::WINBAR).is_empty())
}

export!(reovim_get_trans_bufname, (buffer: *mut c_void) -> (), {
    let spname = crate::value::window::buf_spname(reovim_base::typed_refs::LiveBuffer::from_raw(buffer));
    if let Some(spname) = spname {
        crate::text::reovim_text_strlcpy(status_hf::name_buffer(), spname.as_ptr().cast_mut().cast(), NAME_CAPACITY);
    } else {
        let buf_live = BufferRef::from_raw_unchecked(buffer).as_live();
        crate::environment::home::home_replace_c(buffer.cast_const(), buf_live.text_ptr(buf::FNAME).cast_const(), status_hf::name_buffer(), NAME_CAPACITY, true);
    }
    crate::value::expression::text::trans_characters(core::slice::from_raw_parts_mut(status_hf::name_buffer(), NAME_CAPACITY));
});
/// The character that fills the status line of `win_live`, and in `group` its highlight group.
pub fn reovim_fillchar_status(group: &mut i32, win_live: LiveWindow<'_>) -> u32 {
    if curwin_live() == Some(win_live) {
        *group = ACTIVE_HIGHLIGHT;
        win_live.read(WIN_FILL_ACTIVE)
    } else {
        *group = INACTIVE_HIGHLIGHT;
        win_live.read(WIN_FILL_INACTIVE)
    }
}
pub fn reovim_redraw_custom_statusline(win: LiveWindow<'_>) {
    if status_hf::custom_busy() {
        return;
    }
    status_hf::set_custom_busy(true);
    reovim_win_redr_custom(Some(win), false, false, false);
    status_hf::set_custom_busy(false);
}
pub fn reovim_win_redr_winbar(win_live: LiveWindow<'_>) {
    if status_hf::winbar_busy() {
        return;
    }
    status_hf::set_winbar_busy(true);
    if should_redraw_winbar(
        win_live,
        reovim_base::option_values::WINBAR.read().to_bytes(),
    ) {
        reovim_win_redr_custom(Some(win_live), true, false, false);
    }
    status_hf::set_winbar_busy(false);
}
pub fn reovim_win_redr_status(win_live: LiveWindow<'_>) {
    let global = crate::value::window::reovim_global_stl_height() > 0;
    if status_hf::status_busy()
        || (reovim_base::editor_globals::wild_menu_showing() != 0 && !crate::ui::reovim_ui_has(3))
    {
        return;
    }
    status_hf::set_status_busy(true);
    win_live.to_mut().set_redr_status(false);
    let is_curwin = curwin_live() == Some(win_live);
    if win_live.status_height() == 0 && !(global && is_curwin) {
        reovim_base::editor_globals::set_redraw_cmdline(true);
    } else if !crate::screen::reovim_redrawing() {
        win_live.to_mut().set_redr_status(true);
    } else if !win_live.read_cstr_bytes(win::STATUSLINE).is_empty()
        || !win_live.is_floating()
        || (global && is_curwin)
    {
        reovim_redraw_custom_statusline(win_live);
    }
    let mut group = SEPARATOR_HIGHLIGHT;
    if win_live.vsep() != 0 && win_live.status_height() != 0 && crate::screen::reovim_redrawing() {
        let character = if is_window_connected(win_live) {
            reovim_fillchar_status(&mut group, win_live)
        } else {
            win_live.read(WIN_FILL_VERTICAL)
        };
        let attr = win_live.group_attribute(group);
        crate::grid::controller::grid_line_start(
            reovim_base::screen_grid::default_view(),
            win_live.row() + win_live.height(),
        );
        crate::grid::controller::abi::reovim_grid_grid_line_put_schar(
            win_live.col() + win_live.width(),
            character,
            attr,
        );
        crate::grid::controller::abi::reovim_grid_grid_line_flush();
    }
    status_hf::set_status_busy(false);
}

thread_local! {
    static STATUSCOL_FORMAT_SCRATCH: std::cell::Cell<Option<Vec<u8>>> =
        const { std::cell::Cell::new(None) };
}

struct StatuscolFormatGuard(Option<Vec<u8>>);

impl StatuscolFormatGuard {
    fn take() -> Self {
        let buf = STATUSCOL_FORMAT_SCRATCH
            .with(|slot| slot.take())
            .unwrap_or_else(|| Vec::with_capacity(128));
        Self(Some(buf))
    }

    fn get_mut(&mut self) -> &mut Vec<u8> {
        self.0.as_mut().expect("statuscolumn format guard active")
    }
}

const MAX_RETAINED_STATUSCOL_FORMAT_CAP: usize = 8192;

impl Drop for StatuscolFormatGuard {
    fn drop(&mut self) {
        if let Some(buf) = self.0.take()
            && buf.capacity() <= MAX_RETAINED_STATUSCOL_FORMAT_CAP
        {
            STATUSCOL_FORMAT_SCRATCH.with(|slot| {
                let existing = slot.take();
                slot.set(Some(existing.unwrap_or(buf)));
            });
        }
    }
}

export!(reovim_build_statuscol_str, (win: *mut c_void, line: i32, relative: i32, buffer: *mut u8, column: *mut StatusColumn) -> i32, {
    let win_live = WindowRef::from_raw_unchecked(win).as_live();
    let fill_click = relative >= 0 && (*column).width > 0 && line == win_live.topline();
    if relative >= 0 {
        crate::value::expression::evaluator::vars::set_vim_number(status_hf::line_variable(), line as i64);
        crate::value::expression::evaluator::vars::set_vim_number(status_hf::relative_line_variable(), relative as i64);
    }
    let mut records = Vec::new();
    let src = win_live.read_cstr_bytes(win::STATUSCOLUMN);
    let mut format_guard = StatuscolFormatGuard::take();
    let format_buf = format_guard.get_mut();
    format_buf.clear();
    format_buf.extend_from_slice(&src);
    format_buf.push(0);
    let width = reovim_build_stl_str_hl(win, buffer, NAME_CAPACITY, format_buf.as_mut_ptr(), STATUSCOLUMN_OPTION, LOCAL_OPTION,
        0, (*column).width, ptr::addr_of_mut!((*column).highlights), ptr::null_mut(),
        if fill_click { &raw mut records } else { ptr::null_mut() }, column);
    drop(format_guard);
    if fill_click && let Some(window) = WindowId::from_ptr(win) {
        let mut table = window.take_clicks(ClickArea::StatusColumn);
        table.reset(width);
        let text = CStr::from_ptr(buffer.cast()).to_bytes();
        fill_click_table(&mut table, &records, text, width, false);
        window.store_clicks(ClickArea::StatusColumn, table);
    }
    width
});

struct CustomRedrawScratch {
    format_buf: Vec<u8>,
    buffer: Box<[u8; NAME_CAPACITY]>,
    translated: Box<[u8; NAME_CAPACITY]>,
    ui_strings: Vec<u8>,
    ui_spans: Vec<(i32, usize, usize, i32)>,
    ui_chunks: Vec<[crate::decoration::ApiObject; 3]>,
    ui_content: Vec<crate::decoration::ApiObject>,
}

impl CustomRedrawScratch {
    fn new() -> Self {
        Self {
            format_buf: Vec::with_capacity(256),
            buffer: Box::new([0u8; NAME_CAPACITY]),
            translated: Box::new([0u8; NAME_CAPACITY]),
            ui_strings: Vec::new(),
            ui_spans: Vec::new(),
            ui_chunks: Vec::new(),
            ui_content: Vec::new(),
        }
    }
}

thread_local! {
    static CUSTOM_REDRAW_SCRATCH: std::cell::Cell<Option<Box<CustomRedrawScratch>>> =
        const { std::cell::Cell::new(None) };
}

struct CustomRedrawScratchGuard(Option<Box<CustomRedrawScratch>>);

impl CustomRedrawScratchGuard {
    fn take() -> Self {
        let scratch = CUSTOM_REDRAW_SCRATCH
            .try_with(|slot| slot.take())
            .ok()
            .flatten()
            .unwrap_or_else(|| Box::new(CustomRedrawScratch::new()));
        Self(Some(scratch))
    }

    fn get_mut(&mut self) -> &mut CustomRedrawScratch {
        self.0.as_mut().expect("scratch guard occupied")
    }
}

impl Drop for CustomRedrawScratchGuard {
    fn drop(&mut self) {
        if let Some(mut scratch) = self.0.take() {
            // Keep steady-state memory bounded if a huge format or external ruler occurred.
            if scratch.format_buf.capacity() > 8192 {
                scratch.format_buf.clear();
                scratch.format_buf.shrink_to(256);
            }
            if scratch.ui_strings.capacity() > 8192 {
                scratch.ui_strings.clear();
                scratch.ui_strings.shrink_to(0);
            }
            let _ = CUSTOM_REDRAW_SCRATCH.try_with(|slot| {
                // Preserve any scratch already restored by a nested guard instead of dropping it.
                if let Some(existing) = slot.take() {
                    slot.set(Some(existing));
                } else {
                    slot.set(Some(scratch));
                }
            });
        }
    }
}

/// Draws the status line, window bar or ruler that an option of the user describes, or without a window
/// the tab line.
pub fn reovim_win_redr_custom(
    win_opt: Option<LiveWindow<'_>>,
    draw_winbar: bool,
    draw_ruler: bool,
    ui_event: bool,
) {
    // SAFETY: the format is copied before an expression in it runs, and `highlights` are the records the
    // builder just wrote, up to the one without a start.
    unsafe {
        use crate::decoration::{ApiArray, ApiData, ApiObject, ApiString};
        let global = crate::value::window::reovim_global_stl_height() > 0;
        let mut grid = if let Some(wl) = win_opt
            && wl.is_floating()
            && !global
        {
            wl.grid()
        } else {
            reovim_base::screen_grid::default_grid()
        };
        if status_hf::render_busy() {
            return;
        }
        status_hf::set_render_busy(true);
        let mut column = 0;
        let mut scope = 0;
        let mut row;
        let mut width;
        let mut group;
        let mut fill;
        let attribute;
        // Held until the format is copied: the expressions in it can set the option.
        let global_format;
        let mut format;
        let option;
        if let Some(win_live) = win_opt {
            if draw_winbar {
                option = status_hf::option_indices()[1];
                let local = win_live.text_ptr(win::WINBAR);
                let is_local = win_live.first_byte(win::WINBAR) != 0;
                global_format = reovim_base::option_values::WINBAR.read();
                format = if is_local {
                    local
                } else {
                    global_format.as_ptr().cast_mut().cast::<u8>()
                };
                scope = if is_local { LOCAL_OPTION } else { 0 };
                row = -1;
                (grid, row, column) = win_live.read(win::GRIDVIEW).adjust(row, column);
                if row < 0 {
                    status_hf::set_render_busy(false);
                    return;
                }
                fill = win_live.read(WIN_BAR_CHAR);
                group = if Some(win_live) == curwin_live() {
                    status_hf::groups()[1]
                } else {
                    status_hf::groups()[2]
                };
                attribute = win_live.group_attribute(group);
                width = win_live.read(win::VIEW_WIDTH);
                if let Some(window) = win_live.id() {
                    window.reset_clicks(ClickArea::Winbar, width);
                }
            } else {
                let in_status = win_live.read(win::STATUS_HEIGHT) != 0 || global;
                if win_live.is_floating() && !global && !draw_ruler {
                    row = win_live.read(win::ROW_OFFSET) + win_live.read(win::VIEW_HEIGHT);
                    column = win_live.read(win::COL_OFFSET);
                    width = win_live.read(win::VIEW_WIDTH);
                } else {
                    row = if global {
                        reovim_base::live_state::screen_rows()
                            - reovim_base::option_values::CMDHEIGHT.get() as i32
                            - 1
                    } else {
                        win_live.read(win::ROW) + win_live.read(win::HEIGHT)
                    };
                    width = if in_status && !global {
                        win_live.read(win::WIDTH)
                    } else {
                        reovim_base::live_state::screen_columns()
                    };
                }
                group = 0;
                fill = reovim_fillchar_status(&mut group, win_live);
                if let Some(window) = win_live.id() {
                    window.reset_clicks(ClickArea::Status, width);
                }
                if draw_ruler {
                    global_format = reovim_base::option_values::RULERFORMAT.read();
                    format = global_format.as_ptr().cast_mut().cast::<u8>();
                    option = status_hf::option_indices()[2];
                    let format_bytes = core::ffi::CStr::from_ptr(format.cast()).to_bytes();
                    format = format.add(ruler_format_group_body_offset(format_bytes));
                    column = (reovim_base::editor_globals::ru_col()
                        - (reovim_base::live_state::screen_columns() - width))
                        .max((width + 1) / 2);
                    width -= column;
                    if !in_status {
                        row = reovim_base::live_state::screen_rows() - 1;
                        (grid, row, column) =
                            reovim_base::screen_grid::message_view().adjust(row, column);
                        width -= 1;
                        fill = u32::from_ne_bytes([b' ', 0, 0, 0]);
                        group = status_hf::groups()[3];
                    }
                } else {
                    option = status_hf::option_indices()[3];
                    let local = win_live.text_ptr(win::STATUSLINE);
                    let is_local = win_live.first_byte(win::STATUSLINE) != 0;
                    global_format = reovim_base::option_values::STATUSLINE.read();
                    format = if is_local {
                        local
                    } else {
                        global_format.as_ptr().cast_mut().cast::<u8>()
                    };
                    scope = if is_local { LOCAL_OPTION } else { 0 };
                }
                attribute = win_live.group_attribute(group);
                if !win_live.is_floating() && in_status && !global {
                    column += win_live.read(win::COL);
                }
            }
        } else {
            global_format = reovim_base::option_values::TABLINE.read();
            format = global_format.as_ptr().cast_mut().cast::<u8>();
            row = 0;
            fill = u32::from_ne_bytes([b' ', 0, 0, 0]);
            group = status_hf::groups()[0];
            attribute = status_hf::global_attribute(group);
            width = reovim_base::live_state::screen_columns();
            option = status_hf::option_indices()[0];
        }
        if width <= 0 {
            status_hf::set_render_busy(false);
            return;
        }
        let Some(evaluation_window) = win_opt.or_else(curwin_live) else {
            status_hf::set_render_busy(false);
            return;
        };
        let mut eval_win_mut = evaluation_window.to_mut();
        let saved_cursorbind = eval_win_mut.read(win::CURSORBIND);
        eval_win_mut.write(win::CURSORBIND, 0);
        let mut scratch_guard = CustomRedrawScratchGuard::take();
        let scratch = scratch_guard.get_mut();
        scratch.format_buf.clear();
        // SAFETY: `format` is a valid NUL-terminated statusline/winbar/tabline/ruler C string
        // for the duration of `reovim_win_redr_custom`.
        scratch
            .format_buf
            .extend_from_slice(core::ffi::CStr::from_ptr(format.cast()).to_bytes_with_nul());
        let mut highlights = ptr::null_mut();
        let mut clicks = Vec::new();
        reovim_build_stl_str_hl(
            evaluation_window.as_ptr(),
            scratch.buffer.as_mut_ptr(),
            scratch.buffer.len(),
            scratch.format_buf.as_mut_ptr(),
            option,
            scope,
            fill,
            width,
            &mut highlights,
            ptr::null_mut(),
            &raw mut clicks,
            ptr::null_mut(),
        );
        evaluation_window
            .to_mut()
            .write(win::CURSORBIND, saved_cursorbind);
        let buffer = scratch.buffer.as_slice();
        let length = buffer.iter().position(|&b| b == 0).unwrap_or(buffer.len());
        let start_column = column;
        if !ui_event {
            crate::grid::controller::screengrid_line_start(grid, row, 0);
        }
        let mut current_attribute = attribute;
        let mut current_group = group;
        // Builder highlight arrays end with a record whose `start` is null.
        let mut count = 0;
        while !(*highlights.add(count)).start.is_null() {
            count += 1;
        }
        let records = core::slice::from_raw_parts(highlights, count);
        let mut text_pos = 0usize;
        let buf_base = buffer.as_ptr() as usize;
        if ui_event {
            scratch.ui_strings.clear();
            scratch.ui_spans.clear();
        }
        // Each record closes the text segment before it; the segment after the last runs to the end.
        for index in 0..=records.len() {
            let rec = records.get(index);
            let end_pos = rec.map_or(length, |r| {
                (r.start as usize).saturating_sub(buf_base).min(length)
            });
            let source = buffer.get(text_pos..length).unwrap_or_default();
            let size = crate::value::expression::text::transstr_buf_host(
                source,
                Some(end_pos.saturating_sub(text_pos)),
                &mut scratch.translated[..],
                true,
            );
            if !ui_event {
                if size > 0 {
                    column += crate::grid::controller::grid_line_puts_slice(
                        column,
                        &scratch.translated[..size],
                        true,
                        current_attribute,
                    );
                }
            } else {
                let start = scratch.ui_strings.len();
                scratch
                    .ui_strings
                    .extend_from_slice(&scratch.translated[..size]);
                scratch.ui_strings.push(0);
                scratch
                    .ui_spans
                    .push((current_attribute, start, size, current_group));
            }
            let Some(rec) = rec else { break };
            text_pos = end_pos;
            if rec.user_highlight == 0 {
                current_attribute = attribute;
                current_group = group;
            } else if rec.user_highlight < 0 {
                let new =
                    crate::highlight_group::boundary::reovim_group_syn_id2attr(-rec.user_highlight);
                current_attribute = if rec.item == b'$' as i32 {
                    crate::highlight::core::hl_combine_attr_safe(current_attribute, new)
                } else {
                    new
                };
                current_group = -rec.user_highlight;
            } else {
                let attributes = if let Some(wl) = win_opt
                    && Some(wl) != curwin_live()
                    && wl.read(win::STATUS_HEIGHT) != 0
                {
                    &reovim_base::editor_globals::HIGHLIGHT_STLNC
                } else {
                    &reovim_base::editor_globals::HIGHLIGHT_USER
                };
                let mut name = *b"User0";
                name[4] = (rec.user_highlight as u8).wrapping_add(b'0');
                current_attribute = attributes.get((rec.user_highlight - 1) as usize);
                current_group =
                    crate::highlight_group::reovim_syn_name2id_len(name.as_ptr(), name.len());
            }
            if current_attribute != attribute {
                current_attribute =
                    crate::highlight::core::hl_combine_attr_safe(attribute, current_attribute);
            }
        }
        if ui_event {
            scratch.ui_chunks.clear();
            scratch.ui_chunks.reserve(scratch.ui_spans.len());
            let strings_base = scratch.ui_strings.as_mut_ptr();
            for &(attr, start, size, grp) in &scratch.ui_spans {
                scratch.ui_chunks.push([
                    ApiObject {
                        kind: 2,
                        data: ApiData {
                            integer: attr as i64,
                        },
                    },
                    ApiObject {
                        kind: 4,
                        data: ApiData {
                            string: ApiString {
                                data: strings_base.add(start),
                                size,
                            },
                        },
                    },
                    ApiObject {
                        kind: 2,
                        data: ApiData {
                            integer: grp as i64,
                        },
                    },
                ]);
            }
            scratch.ui_content.clear();
            scratch.ui_content.reserve(scratch.ui_chunks.len());
            for chunk in &mut scratch.ui_chunks {
                scratch.ui_content.push(ApiObject {
                    kind: 5,
                    data: ApiData {
                        array: ApiArray {
                            size: 3,
                            capacity: 3,
                            items: chunk.as_mut_ptr(),
                        },
                    },
                });
            }
            crate::ui::retired::ui_call_msg_ruler(ApiArray {
                size: scratch.ui_content.len(),
                capacity: scratch.ui_content.capacity(),
                items: scratch.ui_content.as_mut_ptr(),
            });
            status_hf::set_external_ruler(true);
        } else {
            crate::grid::controller::abi::reovim_grid_grid_line_fill(
                column,
                start_column + width,
                fill,
                current_attribute,
            );
            crate::grid::controller::abi::reovim_grid_grid_line_flush();
            let text = CStr::from_bytes_until_nul(buffer).map_or(&[][..], CStr::to_bytes);
            // The expressions in the format ran since the table was reset, and may have closed the window.
            if win_opt.is_none() {
                let mut table = click_table::take_tabline_clicks();
                fill_click_table(&mut table, &clicks, text, width, true);
                click_table::store_tabline_clicks(table);
            } else if let Some(window) = win_opt.and_then(LiveWindow::id) {
                let area = if draw_winbar {
                    ClickArea::Winbar
                } else {
                    ClickArea::Status
                };
                let mut table = window.take_clicks(area);
                fill_click_table(&mut table, &clicks, text, width, false);
                window.store_clicks(area, table);
            }
        }
        status_hf::set_render_busy(false);
    }
}

export!(reovim_ui_ext_tabline_update, () -> (), {
    use crate::api::helpers::{arena_array_of, arena_dict_of, dictionary, pair, with_scratch_arena};
    use crate::decoration::{ApiData, ApiObject};
    let handle = |kind, handle: i64| ApiObject { kind, data: ApiData { integer: handle } };
    with_scratch_arena(|arena| {
        let cur_tab = reovim_base::live_state::current_tab();
        let cur_win = curwin_live();
        let tabs: Vec<ApiObject> = TabpageId::all()
            .map(|tab| {
                let win = if Some(tab) == cur_tab { cur_win } else { tab.current_win() };
                if let Some(w) = win && let Some(b) = w.buffer() {
                    reovim_get_trans_bufname(b.as_ptr());
                }
                let name = crate::decoration_retired::arena_text(ptr::from_mut(arena).cast(), status_hf::name_buffer());
                let info = [pair(c"tab", handle(10, tab.handle() as i64)), pair(c"name", name)];
                dictionary(arena_dict_of(Some(arena), 2, &info))
            })
            .collect();
        let buffers: Vec<ApiObject> = buffers_live_iter()
            .filter(|b| b.read(buf::LISTED) != 0)
            .map(|buffer| {
                reovim_get_trans_bufname(buffer.as_ptr());
                let name = crate::decoration_retired::arena_text(ptr::from_mut(arena).cast(), status_hf::name_buffer());
                let info = [pair(c"buffer", handle(8, buffer.number() as i64)), pair(c"name", name)];
                dictionary(arena_dict_of(Some(arena), 2, &info))
            })
            .collect();
        retired::reovim_status_tabline_event(
            reovim_base::live_state::current_tab().map_or(0, |t| t.handle()) as i64,
            arena_array_of(Some(arena), &tabs),
            curbuf_live().map_or(0, |b| b.number()) as i64,
            arena_array_of(Some(arena), &buffers),
        );
    });
});

/// Trims leading grapheme clusters from `name_bytes` until its display width fits within
/// `room`, returning `(byte_offset, resulting_width)`.
fn trim_tab_name_to_width_with(
    name_bytes: &[u8],
    room: i32,
    table: &crate::unicode::WidthTable<'_>,
    arabic: bool,
) -> (usize, i32) {
    let mut length = slice_text_width_with(name_bytes, table, arabic);
    let mut offset = 0usize;
    while length > room && offset < name_bytes.len() {
        let rest = &name_bytes[offset..];
        if rest[0] == 0 {
            break;
        }
        length -= slice_character_cells_with(rest, table);
        let step = slice_cluster_len(rest, arabic).max(1);
        offset += step;
    }
    (offset, length)
}

fn trim_tab_name_to_width(name_bytes: &[u8], room: i32, arabic: bool) -> (usize, i32) {
    crate::grid::controller::with_width_table(|table| {
        trim_tab_name_to_width_with(name_bytes, room, table, arabic)
    })
}

/// Truncates a NUL-terminated ruler buffer in place so that `column + cells <= width`.
fn clamp_ruler_buffer_width_with(
    buffer: &mut [u8],
    column: i32,
    width: i32,
    table: &crate::unicode::WidthTable<'_>,
    arabic: bool,
) {
    let mut byte = 0usize;
    let mut cells = 0i32;
    while byte < buffer.len() && buffer[byte] != 0 {
        let rest = &buffer[byte..];
        let end = rest.iter().position(|&b| b == 0).unwrap_or(rest.len());
        cells += crate::grid::controller::slice_ptr2cells(&rest[..end], table);
        if column + cells > width {
            buffer[byte] = 0;
            break;
        }
        let step = slice_cluster_len(&rest[..end], arabic).max(1);
        byte += step;
    }
}

fn clamp_ruler_buffer_width(buffer: &mut [u8], column: i32, width: i32, arabic: bool) {
    crate::grid::controller::with_width_table(|table| {
        clamp_ruler_buffer_width_with(buffer, column, width, table, arabic);
    });
}

pub fn reovim_draw_tabline() {
    // SAFETY: the names are written in the name buffer, which is as long as is said.
    unsafe {
        let inactive = status_hf::global_attribute(status_hf::tab_groups()[0]);
        let fill_attr = status_hf::global_attribute(status_hf::groups()[0]);
        let separators = reovim_base::editor_globals::t_colors() < 8;
        if !reovim_base::screen_grid::default_grid().has_cells() {
            return;
        }
        reovim_base::editor_globals::set_redraw_tabline(false);
        if crate::ui::reovim_ui_has(2) {
            reovim_ui_ext_tabline_update();
            return;
        }
        if crate::value::window::reovim_tabline_height() < 1 {
            return;
        }
        click_table::reset_tabline_clicks(reovim_base::live_state::screen_columns());
        if reovim_base::option_values::TABLINE.first_byte() != 0 {
            reovim_win_redr_custom(None, false, false, false);
        } else {
            let total_tabs = TabpageId::all().count() as i32;
            let mut column = 0;
            let cols = reovim_base::live_state::screen_columns();
            let arabic = reovim_base::live_state::arabic_shaping();
            let mut clicks = click_table::take_tabline_clicks();
            crate::grid::controller::grid_line_start(reovim_base::screen_grid::default_view(), 0);
            let tab_width = (if total_tabs > 0 {
                (cols - 1 + total_tabs / 2) / total_tabs
            } else {
                0
            })
            .max(6);
            let mut attr = inactive;
            let mut count = 0;
            let cur_tab = reovim_base::live_state::current_tab();
            let topframe = reovim_base::frame_store::topframe();
            for tab in TabpageId::all() {
                if column >= cols - 4 {
                    break;
                }
                let start = column;
                let (current_window_live, mut win_opt) = if Some(tab) == cur_tab {
                    (curwin_live(), firstwin_live())
                } else {
                    (tab.current_win(), tab.first_win())
                };
                let attributes = current_window_live.map_or_else(
                    reovim_base::group_attributes::active,
                    LiveWindow::group_attributes,
                );
                let is_topframe = topframe.is_some() && tab.frame() == topframe;
                if is_topframe {
                    attr = attributes.get(status_hf::tab_groups()[1]);
                }
                if separators && column > 0 {
                    crate::grid::controller::abi::reovim_grid_grid_line_put_schar(
                        column,
                        u32::from_ne_bytes([b'|', 0, 0, 0]),
                        attr,
                    );
                    column += 1;
                }
                if !is_topframe {
                    attr = attributes.get(status_hf::tab_groups()[0]);
                }
                crate::grid::controller::abi::reovim_grid_grid_line_put_schar(
                    column,
                    u32::from_ne_bytes([b' ', 0, 0, 0]),
                    attr,
                );
                column += 1;
                let mut modified = false;
                let mut windows = 0;
                while let Some(w) = win_opt {
                    if w.is_focusable() && !w.is_hidden() {
                        windows += 1;
                        if let Some(b) = w.buffer()
                            && crate::value::window::eval_retired::reovim_window_buffer_changed(
                                b.as_ptr(),
                            )
                        {
                            modified = true;
                        }
                    }
                    win_opt = w.next();
                }
                if modified || windows > 1 {
                    if windows > 1 {
                        let length = format_count(
                            core::slice::from_raw_parts_mut(
                                status_hf::name_buffer(),
                                NAME_CAPACITY,
                            ),
                            windows,
                        );
                        if column + length >= cols - 3 {
                            break;
                        }
                        crate::grid::controller::abi::reovim_grid_grid_line_puts(
                            column,
                            status_hf::name_buffer(),
                            length,
                            crate::highlight::core::hl_combine_attr_safe(
                                attr,
                                attributes.get(status_hf::tab_groups()[2]),
                            ),
                        );
                        column += length;
                    }
                    if modified {
                        crate::grid::controller::abi::reovim_grid_grid_line_put_schar(
                            column,
                            u32::from_ne_bytes([b'+', 0, 0, 0]),
                            attr,
                        );
                        column += 1;
                    }
                    crate::grid::controller::abi::reovim_grid_grid_line_put_schar(
                        column,
                        u32::from_ne_bytes([b' ', 0, 0, 0]),
                        attr,
                    );
                    column += 1;
                }
                let room = start - column + tab_width - 1;
                if room > 0 {
                    if let Some(b) = current_window_live.and_then(LiveWindow::buffer) {
                        reovim_get_trans_bufname(b.as_ptr());
                    }
                    crate::paths::shorten_dir_text(
                        core::slice::from_raw_parts_mut(status_hf::name_buffer(), NAME_CAPACITY),
                        1,
                        status_hf::path_flags(),
                        arabic,
                    );
                    let name_bytes = core::ffi::CStr::from_ptr(status_hf::name_buffer().cast())
                        .to_bytes_with_nul();
                    let (name_offset, mut length) =
                        trim_tab_name_to_width(name_bytes, room, arabic);
                    length = length.min(cols - column - 1);
                    crate::grid::controller::abi::reovim_grid_grid_line_puts(
                        column,
                        name_bytes[name_offset..].as_ptr(),
                        -1,
                        attr,
                    );
                    column += length;
                }
                crate::grid::controller::abi::reovim_grid_grid_line_put_schar(
                    column,
                    u32::from_ne_bytes([b' ', 0, 0, 0]),
                    attr,
                );
                column += 1;
                count += 1;
                clicks.fill(start..column, &ClickAction::SelectTab(count));
            }
            clicks.fill(column..cols, &ClickAction::SelectTab(0));
            crate::grid::controller::abi::reovim_grid_grid_line_fill(
                column,
                cols,
                u32::from_ne_bytes([if separators { b'_' } else { b' ' }, 0, 0, 0]),
                fill_attr,
            );
            if reovim_base::option_values::SHOWCMD.get()
                && reovim_base::option_values::SHOWCMDLOC.first_byte() == b't'
            {
                let size = 10.min(cols - column - i32::from(count > 1) * 3);
                if size > 0 {
                    let showcmd = reovim_base::editor_globals::showcmd_buf();
                    crate::grid::controller::abi::reovim_grid_grid_line_puts(
                        cols - size - i32::from(count > 1) * 2,
                        showcmd.as_ptr(),
                        size,
                        inactive,
                    );
                }
            }
            if count > 1 {
                crate::grid::controller::abi::reovim_grid_grid_line_put_schar(
                    cols - 1,
                    u32::from_ne_bytes([b'X', 0, 0, 0]),
                    inactive,
                );
                clicks.fill(cols - 1..cols, &ClickAction::CloseTab(999));
            }
            click_table::store_tabline_clicks(clicks);
            crate::grid::controller::abi::reovim_grid_grid_line_flush();
        }
        reovim_base::editor_globals::set_redraw_tabline(false);
    }
}

pub fn reovim_redraw_ruler() {
    // SAFETY: the ruler is written in buffers of this function, which are as long as is said.
    unsafe {
        use crate::decoration::{ApiArray, ApiData, ApiObject, ApiString};
        let win = if let Some(cw) = curwin_live()
            && !is_window_aucmd(cw)
            && cw.status_height() == 0
        {
            cw.as_ptr()
        } else {
            crate::value::window::lastwin_nofloating(None)
                .map_or(ptr::null_mut(), |win| win.as_ptr())
        };
        let win_live = WindowRef::from_raw_unchecked(win).as_live();
        let global = crate::value::window::reovim_global_stl_height() > 0;
        if !reovim_base::option_values::RULER.get()
            || win_live.status_height() > 0
            || global
            || (reovim_base::option_values::CMDHEIGHT.get() == 0 && !crate::ui::reovim_ui_has(4))
        {
            if status_hf::external_ruler() && crate::ui::reovim_ui_has(4) {
                crate::ui::retired::ui_call_msg_ruler(ApiArray {
                    size: 0,
                    capacity: 0,
                    items: ptr::null_mut(),
                });
                status_hf::set_external_ruler(false);
            } else if status_hf::ruler_column_drawn() > 0 {
                reovim_base::editor_globals::set_msg_col(status_hf::ruler_column_drawn());
                reovim_base::editor_globals::set_msg_row(
                    reovim_base::live_state::screen_rows() - 1,
                );
                crate::message::reovim_msg_clr_eos();
            }
            status_hf::set_ruler_column_drawn(-1);
            return;
        }
        let cursor = win_live.read(win::CURSOR);
        let buf_live = win_live.buffer().expect("window has buffer");
        if cursor.line > buf_live.line_count() {
            return;
        }
        if win_live.status_height() == 0
            && !global
            && reovim_base::editor_globals::has_edit_submode(
                reovim_base::editor_globals::EditSubmode::Mode,
            )
        {
            return;
        }
        let part_of_status = win_live.status_height() != 0 || global;
        if reovim_base::option_values::RULERFORMAT.first_byte() != 0
            && (reovim_base::option_values::CMDHEIGHT.get() > 0
                || (crate::ui::reovim_ui_has(4) && !part_of_status))
        {
            reovim_win_redr_custom(Some(win_live), false, true, crate::ui::reovim_ui_has(4));
            return;
        }
        let arabic = reovim_base::live_state::arabic_shaping();
        let mut group = status_hf::groups()[3];
        let offset = if win_live.status_height() != 0 {
            win_live.col()
        } else {
            0
        };
        let width = if win_live.status_height() != 0 {
            win_live.width()
        } else {
            reovim_base::live_state::screen_columns()
        };
        let fill = if part_of_status {
            reovim_fillchar_status(&mut group, win_live)
        } else {
            u32::from_ne_bytes([b' ', 0, 0, 0])
        };
        let attribute = if part_of_status {
            win_live.group_attribute(group)
        } else {
            status_hf::global_attribute(group)
        };
        let mut virtual_column = win_live.read(win::VIRTUAL_COLUMN);
        if win_live.read(win::LIST) != 0 && win_live.read(win::LIST_CHAR_STATE).tab1 == 0 {
            let mut win_mut = WindowRef::from_raw_unchecked(win).as_live_mut();
            win_mut.write(win::LIST, 0);
            status_hf::virtual_column(
                WindowRef::from_raw_unchecked(win).as_live(),
                &mut virtual_column,
            );
            win_mut.write(win::LIST, 1);
        }
        let empty_line = reovim_base::live_state::mode_state() & 16 == 0
            && *crate::value::window::eval_retired::reovim_buffer_get_line(
                buf_live.as_ptr(),
                cursor.line,
            ) == 0;
        let mut buffer = [0u8; 70];
        let line = if buf_live.has_no_lines() {
            0
        } else {
            cursor.line as i64
        };
        let mut length = format_line(&mut buffer, line);
        length += crate::value::window::frame::col_print_slice(
            &mut buffer[length as usize..],
            if empty_line { 0 } else { cursor.col + 1 },
            virtual_column + 1,
        ) as i32;
        let mut relative = [0u8; 70];
        let relative_length =
            crate::value::window::frame::get_rel_pos(Some(win_live), &mut relative);
        let mut occupied = length + slice_text_width(&relative, arabic);
        if win_live.status_height() == 0 && !global {
            occupied += 1;
        }
        let column = (reovim_base::editor_globals::ru_col()
            - (reovim_base::live_state::screen_columns() - width))
            .max((width + 1) / 2);
        if column + occupied < width {
            while column + occupied < width && 70 > length + relative_length + 1 {
                length +=
                    crate::grid::controller::schar_write_into(fill, &mut buffer[length as usize..])
                        as i32;
                occupied += 1;
            }
            reovim_base::text::strlcpy_bytes(
                &mut buffer[length as usize..],
                &relative[..relative_length as usize],
            );
        }
        if crate::ui::reovim_ui_has(4) && !part_of_status {
            let length = buffer
                .iter()
                .position(|&byte| byte == 0)
                .unwrap_or(buffer.len());
            let mut chunk = [
                ApiObject {
                    kind: 2,
                    data: ApiData {
                        integer: attribute as i64,
                    },
                },
                ApiObject {
                    kind: 4,
                    data: ApiData {
                        string: ApiString {
                            data: buffer.as_mut_ptr(),
                            size: length,
                        },
                    },
                },
                ApiObject {
                    kind: 2,
                    data: ApiData {
                        integer: status_hf::groups()[3] as i64,
                    },
                },
            ];
            debug_assert!(attribute == status_hf::global_attribute(status_hf::groups()[3]));
            let mut content = ApiObject {
                kind: 5,
                data: ApiData {
                    array: ApiArray {
                        size: 3,
                        capacity: 3,
                        items: chunk.as_mut_ptr(),
                    },
                },
            };
            crate::ui::retired::ui_call_msg_ruler(ApiArray {
                size: 1,
                capacity: 1,
                items: &mut content,
            });
            status_hf::set_external_ruler(true);
            status_hf::set_ruler_column_drawn(1);
        } else {
            if status_hf::external_ruler() {
                crate::ui::retired::ui_call_msg_ruler(ApiArray {
                    size: 0,
                    capacity: 0,
                    items: ptr::null_mut(),
                });
                status_hf::set_external_ruler(false);
            }
            clamp_ruler_buffer_width(&mut buffer, column, width, arabic);
            crate::grid::controller::grid_line_start(
                reovim_base::screen_grid::message_view(),
                reovim_base::live_state::screen_rows() - 1,
            );
            status_hf::set_ruler_column_drawn(offset + column);
            let printed = crate::grid::controller::abi::reovim_grid_grid_line_puts(
                status_hf::ruler_column_drawn(),
                buffer.as_ptr(),
                -1,
                attribute,
            );
            crate::grid::controller::abi::reovim_grid_grid_line_fill(
                status_hf::ruler_column_drawn() + printed,
                offset + width,
                fill,
                attribute,
            );
            crate::grid::controller::abi::reovim_grid_grid_line_flush();
        }
    }
}

#[derive(Clone)]
pub struct StatusItem {
    pub start: *mut u8,
    /// The function a click calls, for a click item (`kind` 9).
    pub command: Option<Rc<CStr>>,
    pub minimum: i32,
    pub maximum: i32,
    pub kind: i32,
}
/// Finds the `%<` truncation marker item (or the first item if none exists) in `active_items`.
/// Returns `(absolute_item_index, truncation_start_ptr)`.
fn find_stl_truncation_item(active_items: &[StatusItem], start: i32) -> Option<(i32, *mut u8)> {
    let first = active_items.first()?;
    if let Some((offset, item)) = active_items
        .iter()
        .enumerate()
        .find(|(_, item)| item.kind == 10)
    {
        Some((start + offset as i32, item.start))
    } else {
        Some((start, first.start))
    }
}

/// Returns the relative offset of the first item in `active_items` whose `start` pointer lies
/// strictly past `cutoff`.
fn find_stl_items_past_cutoff(active_items: &[StatusItem], cutoff: *mut u8) -> Option<usize> {
    active_items.iter().position(|item| item.start > cutoff)
}

/// Pure Safe Rust in-place statusline truncation: replaces `buf[..removed]` with a single `'<'`
/// marker and shifts `buf[removed..]` left to index `1`.
fn truncate_stl_slice_with_marker(buf: &mut [u8], removed: usize) {
    debug_assert!(removed >= 1 && removed <= buf.len());
    buf.copy_within(removed.., 1);
    buf[0] = b'<';
}

/// Pure Safe Rust in-place right shift for statusline separator expansion and right-alignment.
fn shift_stl_slice_right(buf: &mut [u8], live_len: usize, shift_bytes: usize) {
    debug_assert!(live_len + shift_bytes <= buf.len());
    buf.copy_within(..live_len, shift_bytes);
}

/// Pure Safe Rust builder for re-evaluated `%{%...%}` statusline formats:
/// concatenates `prefix`, `evaluated`, `"%}"`, and `suffix`.
fn build_stl_reeval_format(prefix: &[u8], evaluated: &[u8], suffix: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(prefix.len() + evaluated.len() + suffix.len() + 2);
    out.extend_from_slice(prefix);
    out.extend_from_slice(evaluated);
    out.extend_from_slice(b"%}");
    out.extend_from_slice(suffix);
    out
}

/// Adjusts item `start` pointers in `items` after removing `removed` bytes at `truncation`
/// and inserting the 1-byte `<` marker.
fn shift_stl_items_after_truncation(
    items: &mut [StatusItem],
    truncation: *mut u8,
    truncation_end: *mut u8,
    removed: usize,
) {
    let delta = 1isize - removed as isize;
    for item in items {
        if item.start >= truncation_end {
            item.start = item.start.wrapping_offset(delta);
        } else {
            item.start = truncation;
        }
    }
}

/// Collects absolute indices of all `%=` separator items (`kind == 3`) into `separators`.
fn collect_stl_separators(
    active_items: &[StatusItem],
    start: i32,
    separators: &mut [i32],
) -> usize {
    let mut count = 0;
    for (offset, item) in active_items.iter().enumerate() {
        if item.kind == 3 && count < separators.len() {
            separators[count] = start + offset as i32;
            count += 1;
        }
    }
    count
}

/// Computes `(per_separator_cells, last_separator_cells)` to distribute `maximum - width` fill
/// cells across `separator_count` `%=` separators.
fn compute_separator_fill_plan(width: i32, maximum: i32, separator_count: usize) -> (i32, i32) {
    let count = separator_count as i32;
    let spaces = (maximum - width) / count;
    let last_spaces = maximum - width - spaces * (count - 1);
    (spaces, last_spaces)
}

/// Populates `out` with highlight records from `active_items` (`kind` in `4..=7`) and writes a
/// trailing sentinel record (`start = null, user_highlight = 0`). Returns the number of records
/// written (excluding the sentinel).
fn collect_stl_highlights(active_items: &[StatusItem], out: &mut [HighlightRecord]) -> usize {
    let mut written = 0;
    for item in active_items {
        if matches!(item.kind, 4..=7) {
            out[written] = HighlightRecord {
                start: item.start,
                user_highlight: item.minimum,
                item: match item.kind {
                    6 => b's' as i32,
                    7 => b'C' as i32,
                    5 => b'$' as i32,
                    _ => 0,
                },
            };
            written += 1;
        }
    }
    out[written].start = ptr::null_mut();
    out[written].user_highlight = 0;
    written
}

/// The click records of `active_items`: tab page labels (`kind` 8) and function items (9).
fn stl_clicks(active_items: &[StatusItem]) -> impl Iterator<Item = ClickRecord> + '_ {
    active_items.iter().filter_map(|item| {
        let action = match (item.kind, item.minimum) {
            (8, 0) => ClickAction::None,
            (8, tab @ 1..) => ClickAction::SelectTab(tab),
            (8, tab) => ClickAction::CloseTab(tab.wrapping_neg()),
            (9, id) => ClickAction::Call {
                function: Rc::clone(item.command.as_ref()?),
                id,
            },
            _ => return None,
        };
        Some(ClickRecord {
            start: item.start,
            action,
        })
    })
}

/// Returns true when a `%(`...`%)` group at `group` contains no visible items (`kind == 0`)
/// and leaves the active highlight unchanged, so the group should collapse to empty.
fn should_collapse_empty_group(items: &[StatusItem], group: usize) -> bool {
    if items.len() <= group + 1 || items[group].minimum != 0 {
        return false;
    }
    let initial_highlight = items[..group]
        .iter()
        .rev()
        .find(|item| matches!(item.kind, 4 | 5))
        .map_or(0, |item| item.minimum);
    let mut final_highlight = initial_highlight;
    for item in &items[group + 1..] {
        if item.kind == 0 {
            return false;
        }
        if matches!(item.kind, 4 | 5) {
            final_highlight = item.minimum;
        }
    }
    initial_highlight == final_highlight
}

/// Neutralizes highlight items (`kind` `4 | 5` -> `1`) and resets tab click starts inside a
/// collapsed empty `%(`...`%)` group.
fn collapse_empty_group_items(group_items: &mut [StatusItem], output: *mut u8) {
    for item in group_items {
        if matches!(item.kind, 4 | 5) {
            item.kind = 1;
        }
        if item.kind == 8 {
            item.start = output;
        }
    }
}

/// Copies a run of non-`%` literal bytes from `input` into `out`, returning the byte count copied.
fn copy_stl_literal_run(input: &[u8], out: &mut [u8]) -> usize {
    let n = input
        .iter()
        .take(out.len())
        .take_while(|&&b| b != b'%')
        .count();
    out[..n].copy_from_slice(&input[..n]);
    n
}

struct PostprocessOutcome {
    width: i32,
    new_count: usize,
    truncated_cut: Option<usize>,
}

struct StlPostprocessRecords<'a> {
    start: i32,
    separators: &'a mut [i32],
    highlights: Option<&'a mut [HighlightRecord]>,
    clicks: Option<&'a mut Vec<ClickRecord>>,
}

struct StlPostprocessParams<'a, 't> {
    output_length: usize,
    maximum: i32,
    fill: u32,
    is_statuscolumn: bool,
    table: &'a crate::unicode::WidthTable<'t>,
    arabic: bool,
}

/// Pure Safe Rust statusline postprocessor: applies `%<` truncation or `%=` separator
/// expansion on `out_buf`, updates `active_items` start pointers, and populates `highlight_records`
/// and `click_records` when provided.
fn stl_postprocess_buf_with(
    out_buf: &mut [u8],
    active_items: &mut [StatusItem],
    records: StlPostprocessRecords<'_>,
    params: StlPostprocessParams<'_, '_>,
) -> PostprocessOutcome {
    let StlPostprocessRecords {
        start,
        separators,
        highlights: highlight_records,
        clicks: click_records,
    } = records;
    let StlPostprocessParams {
        output_length,
        maximum,
        fill,
        is_statuscolumn,
        table,
        arabic,
    } = params;
    let out_base = out_buf.as_mut_ptr();
    let out_len = out_buf.len();
    let ptr_to_offset =
        |p: *mut u8| -> usize { (p as usize).saturating_sub(out_base as usize).min(out_len) };
    let mut width = slice_text_width_with(&out_buf[..output_length], table, arabic);
    let mut new_count = active_items.len();
    let mut truncated_cut = None;

    if maximum > 0 && width > maximum && (!is_statuscolumn || width > MAXIMUM_STATUS_WIDTH) {
        let (item_index, trunc_ptr) =
            find_stl_truncation_item(active_items, start).unwrap_or((start, out_base));
        let mut trunc_pos = ptr_to_offset(trunc_ptr);
        if width - slice_text_width_with(&out_buf[trunc_pos..output_length], table, arabic)
            >= maximum
        {
            trunc_pos = 0;
            width = 0;
            while trunc_pos < output_length {
                let rest = &out_buf[trunc_pos..output_length];
                width += slice_character_cells_with(rest, table);
                if width >= maximum {
                    break;
                }
                trunc_pos += slice_cluster_len(rest, arabic).max(1);
            }
            let cutoff_ptr = out_base.wrapping_add(trunc_pos);
            if let Some(cut) = find_stl_items_past_cutoff(active_items, cutoff_ptr) {
                truncated_cut = Some(cut);
                new_count = cut;
            }
            if trunc_pos + 1 < out_buf.len() {
                out_buf[trunc_pos] = b'>';
                out_buf[trunc_pos + 1] = 0;
            }
        } else {
            let mut removed = 0usize;
            while width >= maximum && trunc_pos + removed < output_length {
                let rest = &out_buf[trunc_pos + removed..output_length];
                width -= slice_character_cells_with(rest, table);
                removed += slice_cluster_len(rest, arabic).max(1);
            }
            let trunc_end_pos = trunc_pos + removed;
            let trunc_ptr = out_base.wrapping_add(trunc_pos);
            let trunc_end_ptr = out_base.wrapping_add(trunc_end_pos);
            truncate_stl_slice_with_marker(&mut out_buf[trunc_pos..=output_length], removed);
            let end_pos = output_length - (removed - 1);
            let tail_offset = (item_index - start).max(0) as usize;
            if tail_offset < active_items.len() {
                shift_stl_items_after_truncation(
                    &mut active_items[tail_offset..],
                    trunc_ptr,
                    trunc_end_ptr,
                    removed,
                );
            }
            let mut fill_pos = if width + 1 < maximum {
                end_pos
            } else {
                trunc_pos
            };
            let fill_len = crate::grid::controller::schar_len(fill);
            loop {
                width += 1;
                if width >= maximum || fill_pos + fill_len > out_buf.len() {
                    break;
                }
                fill_pos +=
                    crate::grid::controller::schar_write_into(fill, &mut out_buf[fill_pos..]);
            }
        }
        width = maximum;
    } else if width < maximum
        && output_length + (maximum - width) as usize * crate::grid::controller::schar_len(fill) + 1
            < out_buf.len()
    {
        let separator_count = collect_stl_separators(active_items, start, separators);
        if separator_count != 0 {
            let (spaces, last_spaces) =
                compute_separator_fill_plan(width, maximum, separator_count);
            let fill_len = crate::grid::controller::schar_len(fill);
            for (index, &item_index) in separators[..separator_count].iter().enumerate() {
                let cells = if index == separator_count - 1 {
                    last_spaces
                } else {
                    spaces
                };
                let displacement = cells as usize * fill_len;
                let rel = (item_index - start) as usize;
                let begin_pos = ptr_to_offset(active_items[rel].start);
                let live_with_nul = out_buf[begin_pos..]
                    .iter()
                    .position(|&b| b == 0)
                    .map_or(out_buf.len() - begin_pos, |p| p + 1);
                let sep_slice = &mut out_buf[begin_pos..begin_pos + live_with_nul + displacement];
                shift_stl_slice_right(sep_slice, live_with_nul, displacement);
                let mut offset = 0usize;
                while offset < displacement {
                    offset +=
                        crate::grid::controller::schar_write_into(fill, &mut sep_slice[offset..]);
                }
                for item in &mut active_items[rel + 1..] {
                    item.start = item.start.wrapping_add(displacement);
                }
            }
            width = maximum;
        }
    }

    let final_items = &active_items[..new_count];
    if let Some(hl_out) = highlight_records {
        collect_stl_highlights(final_items, hl_out);
    }
    if let Some(click_out) = click_records {
        click_out.clear();
        click_out.extend(stl_clicks(final_items));
    }

    PostprocessOutcome {
        width,
        new_count,
        truncated_cut,
    }
}

fn stl_postprocess_buf(
    out_buf: &mut [u8],
    active_items: &mut [StatusItem],
    records: StlPostprocessRecords<'_>,
    output_length: usize,
    maximum: i32,
    fill: u32,
    (is_statuscolumn, arabic): (bool, bool),
) -> PostprocessOutcome {
    crate::grid::controller::with_width_table(|table| {
        stl_postprocess_buf_with(
            out_buf,
            active_items,
            records,
            StlPostprocessParams {
                output_length,
                maximum,
                fill,
                is_statuscolumn,
                table,
                arabic,
            },
        )
    })
}

/// Post-processes the formatted `out_buf` for the `count` builder items starting at `start`:
/// truncation, separator fill, highlight and click records. Click commands of truncated items
/// are freed and `count` shrinks to the native absolute cut index. Returns the display width.
fn stl_postprocess(
    out_buf: &mut [u8],
    state: &mut retired::StatusBuilder,
    start: i32,
    count: &mut i32,
    (output_length, maximum, fill): (usize, i32, u32),
    (want_highlights, clicks): (bool, Option<&mut Vec<ClickRecord>>),
    (is_statuscolumn, arabic): (bool, bool),
) -> i32 {
    let (active_items, separators, highlights) =
        state.postprocess_views(start.max(0) as usize, (*count).max(0) as usize);
    let outcome = stl_postprocess_buf(
        out_buf,
        active_items,
        StlPostprocessRecords {
            start,
            separators,
            highlights: want_highlights.then_some(highlights),
            clicks,
        },
        output_length,
        maximum,
        fill,
        (is_statuscolumn, arabic),
    );
    if let Some(cut) = outcome.truncated_cut {
        for item in &mut active_items[cut..] {
            if item.kind == 9 {
                item.command = None;
            }
        }
        // Preserve the native recursive-index assignment, including its absolute index.
        *count = start + cut as i32;
    }
    outcome.width
}

/// The cells and the bytes that go when the first character of `text` is cut off. A maximum width of
/// 0 cuts once more at the end of the text: that takes the cells of a NUL away, and no byte.
fn stl_cut_step(text: &[u8], table: &crate::unicode::WidthTable<'_>, arabic: bool) -> (i32, usize) {
    if text.is_empty() {
        return (slice_character_cells_with(&[0], table), 0);
    }
    let step = slice_cluster_len(text, arabic).max(1).min(text.len());
    (slice_character_cells_with(text, table), step)
}

/// Pure Safe Rust `%(`...`%)` group closing: collapses empty groups, truncates over-width
/// groups with `<`, and pads under-width groups with `fill`.
fn stl_close_group_buf_with(
    out_buf: &mut [u8],
    out_pos: &mut usize,
    items_slice: &mut [StatusItem],
    group_idx: usize,
    begin_ptr: *mut u8,
    fill: u32,
    (table, arabic): (&crate::unicode::WidthTable<'_>, bool),
) {
    out_buf[*out_pos] = 0;
    let mut length = slice_text_width_with(&out_buf[..*out_pos], table, arabic) as isize;
    if should_collapse_empty_group(items_slice, group_idx) {
        *out_pos = 0;
        length = 0;
        collapse_empty_group_items(&mut items_slice[group_idx + 1..], begin_ptr);
    }
    let mut minimum = items_slice[group_idx].minimum;
    let maximum = items_slice[group_idx].maximum;
    if length > maximum as isize && items_slice[group_idx].kind != 7 {
        let mut removed = 0usize;
        while length >= maximum as isize {
            let (cells, step) = stl_cut_step(&out_buf[removed..*out_pos], table, arabic);
            length -= cells as isize;
            removed += step;
        }
        truncate_stl_slice_with_marker(&mut out_buf[..*out_pos], removed);
        *out_pos = *out_pos - removed + 1;
        minimum = minimum.min(maximum);
        let cell_bytes = crate::grid::controller::schar_len(fill);
        loop {
            length += 1;
            if length >= minimum as isize || *out_pos + cell_bytes > out_buf.len() {
                break;
            }
            *out_pos += crate::grid::controller::schar_write_into(fill, &mut out_buf[*out_pos..]);
        }
        let delta = 1 - removed as isize;
        for item in &mut items_slice[group_idx + 1..] {
            // Clamp after displacement; wrapping arithmetic avoids forming an out-of-allocation
            // pointer with in-bounds offset before the native clamp takes effect.
            item.start = item.start.wrapping_offset(delta).max(begin_ptr);
        }
    } else if minimum.abs() as isize > length {
        let cell_bytes = crate::grid::controller::schar_len(fill);
        let max_pos = out_buf.len().saturating_sub(1);
        if minimum < 0 {
            minimum = -minimum;
            while length < minimum as isize && *out_pos + cell_bytes <= max_pos {
                length += 1;
                *out_pos +=
                    crate::grid::controller::schar_write_into(fill, &mut out_buf[*out_pos..]);
            }
        } else {
            let mut cells = minimum as isize - length;
            let mut bytes = cells as usize * cell_bytes;
            if *out_pos + bytes > max_pos {
                cells = (max_pos - *out_pos) as isize / cell_bytes as isize;
                bytes = cells as usize * cell_bytes;
            }
            let live_len = *out_pos;
            shift_stl_slice_right(&mut out_buf[..live_len + bytes], live_len, bytes);
            *out_pos += bytes;
            for item in &mut items_slice[group_idx + 1..] {
                item.start = item.start.wrapping_add(bytes);
            }
            let mut fill_pos = 0usize;
            while cells > 0 {
                fill_pos +=
                    crate::grid::controller::schar_write_into(fill, &mut out_buf[fill_pos..]);
                cells -= 1;
            }
        }
    }
}

fn stl_close_group_buf(
    out_buf: &mut [u8],
    out_pos: &mut usize,
    items_slice: &mut [StatusItem],
    group_idx: usize,
    begin_ptr: *mut u8,
    fill: u32,
    arabic: bool,
) {
    crate::grid::controller::with_width_table(|table| {
        stl_close_group_buf_with(
            out_buf,
            out_pos,
            items_slice,
            group_idx,
            begin_ptr,
            fill,
            (table, arabic),
        );
    });
}

#[repr(C)]
pub struct ItemPrefix {
    pub minimum: i32,
    pub maximum: i32,
    pub zero_pad: bool,
}
fn scan_stl_click_label(bytes: &[u8]) -> Option<usize> {
    bytes.iter().position(|&byte| byte == b'@')
}

fn is_allowed_stl_item(allowed: &[u8], item: u8) -> bool {
    item != 0 && allowed.contains(&item)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct StlExpressionScan {
    reevaluate: bool,
    body_start: usize,
    copy_len: usize,
    closed: bool,
}

fn scan_stl_expression_body(bytes: &[u8], max_len: usize) -> StlExpressionScan {
    let reevaluate = bytes.first() == Some(&b'%');
    let body_start = usize::from(reevaluate);
    let mut idx = body_start;
    let mut copy_len = 0;
    while idx < bytes.len() && copy_len < max_len {
        if bytes[idx] == b'}' && (!reevaluate || (idx > 0 && bytes[idx - 1] == b'%')) {
            break;
        }
        idx += 1;
        copy_len += 1;
    }
    let closed = bytes.get(idx) == Some(&b'}');
    StlExpressionScan {
        reevaluate,
        body_start,
        copy_len,
        closed,
    }
}

fn resolve_stl_highlight_slot(minimum: i32) -> i32 {
    if minimum > 9 { 1 } else { minimum }
}

fn clamp_stl_min_width(minimum: i32, left: bool) -> i32 {
    minimum.min(50) * if left { -1 } else { 1 }
}

fn find_matching_tab_close_minimum(items: &[StatusItem]) -> Option<i32> {
    items
        .iter()
        .rev()
        .find(|item| item.kind == 8 && item.minimum >= 0)
        .map(|item| item.minimum)
}

/// Parses a leading run of ASCII decimal digits from `input`, advancing past all digits.
/// Matches `getdigits_int(..., strict=false, default)`: returns `default` on `i32` overflow.
fn parse_stl_digits(input: &[u8], default: i32) -> (i32, usize) {
    let mut i = 0;
    let mut val: i32 = 0;
    let mut overflow = false;
    while i < input.len() && input[i].is_ascii_digit() {
        let d = i32::from(input[i] - b'0');
        match val.checked_mul(10).and_then(|v| v.checked_add(d)) {
            Some(next) => val = next,
            None => overflow = true,
        }
        i += 1;
    }
    (if overflow { default } else { val }, i)
}

#[derive(Debug, PartialEq, Eq)]
enum ParsedStlPrefix {
    Highlight {
        slot: i32,
    },
    TabLabel {
        minimum: i32,
    },
    ClickLabel {
        label_start: usize,
        label_len: usize,
        minimum: i32,
    },
    GroupStart {
        minimum: i32,
        maximum: i32,
    },
    EvalEnd,
    Item,
    SkipInvalid,
    EndOfInput,
}

/// Pure Safe Rust parser for statusline item prefixes (`%[0][-][minwid][*|T|X|@label@|.maxwid|(|}|item]`),
/// replacing raw `*mut *const u8` `.add(1)` pointer arithmetic in `reovim_stl_item_prefix`.
/// Returns `(bytes_consumed, parsed_prefix, parsed_action)`.
fn parse_stl_item_prefix(
    input: &[u8],
    prior: &[StatusItem],
    evaluation_depth: i32,
    allowed: &[u8],
) -> (usize, ItemPrefix, ParsedStlPrefix) {
    let mut prefix = ItemPrefix {
        minimum: 0,
        maximum: 9999,
        zero_pad: false,
    };
    let mut i = 0usize;
    if input.get(i) == Some(&b'0') {
        prefix.zero_pad = true;
        i += 1;
    }
    let left = input.get(i) == Some(&b'-');
    if left {
        i += 1;
    }
    if input.get(i).is_some_and(u8::is_ascii_digit) {
        let (val, used) = parse_stl_digits(&input[i..], 0);
        prefix.minimum = val;
        i += used;
    }
    match input.get(i).copied() {
        Some(b'*') => {
            let slot = resolve_stl_highlight_slot(prefix.minimum);
            return (i + 1, prefix, ParsedStlPrefix::Highlight { slot });
        }
        Some(b @ (b'T' | b'X')) => {
            if b == b'X' {
                if prefix.minimum == 0 {
                    if let Some(found) = find_matching_tab_close_minimum(prior) {
                        prefix.minimum = found;
                    }
                } else {
                    prefix.minimum = -prefix.minimum;
                }
            }
            let minimum = prefix.minimum;
            return (i + 1, prefix, ParsedStlPrefix::TabLabel { minimum });
        }
        Some(b'@') => {
            let label_start = i + 1;
            let tail = &input[label_start..];
            let Some(label_len) = scan_stl_click_label(tail) else {
                return (input.len(), prefix, ParsedStlPrefix::EndOfInput);
            };
            let minimum = prefix.minimum;
            return (
                label_start + label_len + 1,
                prefix,
                ParsedStlPrefix::ClickLabel {
                    label_start,
                    label_len,
                    minimum,
                },
            );
        }
        _ => {}
    }
    if input.get(i) == Some(&b'.') {
        i += 1;
        if input.get(i).is_some_and(u8::is_ascii_digit) {
            let (val, used) = parse_stl_digits(&input[i..], 50);
            prefix.maximum = val;
            i += used;
        }
    }
    prefix.minimum = clamp_stl_min_width(prefix.minimum, left);
    match input.get(i).copied() {
        Some(b'(') => {
            let minimum = prefix.minimum;
            let maximum = prefix.maximum;
            (
                i + 1,
                prefix,
                ParsedStlPrefix::GroupStart { minimum, maximum },
            )
        }
        Some(b'}') if evaluation_depth > 0 => (i + 1, prefix, ParsedStlPrefix::EvalEnd),
        Some(b) if is_allowed_stl_item(allowed, b) => (i, prefix, ParsedStlPrefix::Item),
        Some(_) => (i + 1, prefix, ParsedStlPrefix::SkipInvalid),
        None => (i, prefix, ParsedStlPrefix::EndOfInput),
    }
}

/// Pure Safe Rust flag-prefix trimmer for statusline flag items (`%m`, `%r`, `%h`, `%w`, `%y`).
fn trim_stl_flag_prefix(text: &[u8], previous_item: bool, previous_flag: bool) -> &[u8] {
    if text.len() >= 2
        && ((!previous_item && text[0] == b',') || (previous_flag && text[0] == b' '))
    {
        &text[1..]
    } else {
        text
    }
}

/// Applies one `%` item prefix to the builder: records the highlight / tab / click / group item
/// starting at `output` and updates the group and `%{}` evaluation depths.
/// A click item is recorded with a null command; the caller owns duplicating its label.
/// Returns `(bytes_consumed, prefix, action)`.
fn apply_stl_item_prefix(
    input: &[u8],
    output: *mut u8,
    state: &mut retired::StatusBuilder,
    group_depth: &mut i32,
    evaluation_depth: &mut i32,
) -> (usize, ItemPrefix, ParsedStlPrefix) {
    let count = state.current.max(0) as usize;
    let allowed = &retired::STL_ALL[..retired::STL_ALL.len() - 1];
    let (consumed, prefix, action) = parse_stl_item_prefix(
        input,
        &state.items_mut()[..count],
        *evaluation_depth,
        allowed,
    );
    let (kind, minimum, maximum) = match action {
        ParsedStlPrefix::Highlight { slot } => (4, slot, None),
        ParsedStlPrefix::TabLabel { minimum } => (8, minimum, None),
        ParsedStlPrefix::ClickLabel { minimum, .. } => (9, minimum, None),
        ParsedStlPrefix::GroupStart { minimum, maximum } => (2, minimum, Some(maximum)),
        ParsedStlPrefix::EvalEnd => {
            *evaluation_depth -= 1;
            return (consumed, prefix, action);
        }
        ParsedStlPrefix::Item | ParsedStlPrefix::SkipInvalid | ParsedStlPrefix::EndOfInput => {
            return (consumed, prefix, action);
        }
    };
    let index = state.current;
    let item = item_at_current(state);
    item.kind = kind;
    item.start = output;
    item.minimum = minimum;
    if kind == 9 {
        item.command = None;
    }
    if let Some(maximum) = maximum {
        item.maximum = maximum;
        state.groups_mut()[*group_depth as usize] = index;
        *group_depth += 1;
    }
    state.current += 1;
    (consumed, prefix, action)
}

#[repr(C)]
pub struct ItemValue {
    pub text: *mut u8,
    pub number: i32,
    pub base: i32,
    pub minimum: i32,
    pub maximum: i32,
    pub fold_sign: i32,
    pub option: u8,
    pub flag: bool,
    pub fillable: bool,
    pub left_number: bool,
    pub zero_pad: bool,
}
struct StlOutputTarget<'a> {
    out_buf: &'a mut [u8],
    out_pos: &'a mut usize,
    fill: u32,
    arabic: bool,
}

struct StlOutputFlags<'a> {
    previous_flag: &'a mut bool,
    previous_item: &'a mut bool,
}

/// Pure Safe Rust item output formatter for a single evaluated statusline item.
/// Returns `false` if output capacity was exhausted before emitting this item.
fn stl_output_item_buf_with(
    target: StlOutputTarget<'_>,
    state: &mut retired::StatusBuilder,
    flags: StlOutputFlags<'_>,
    table: &crate::unicode::WidthTable<'_>,
    v: &ItemValue,
    text_opt: Option<&[u8]>,
) -> bool {
    let StlOutputTarget {
        out_buf,
        out_pos,
        fill,
        arabic,
    } = target;
    let StlOutputFlags {
        previous_flag,
        previous_item,
    } = flags;
    let out_base = out_buf.as_mut_ptr();
    let max_pos = out_buf.len().saturating_sub(1);
    {
        let item = item_at_current(state);
        item.start = out_base.wrapping_add(*out_pos);
        item.kind = 0;
    }
    let mut minimum = v.minimum;
    if let Some(mut text_bytes) = text_opt.filter(|b| !b.is_empty()) {
        if v.flag {
            text_bytes = trim_stl_flag_prefix(text_bytes, *previous_item, *previous_flag);
            *previous_flag = true;
        }
        let mut width = slice_text_width_with(text_bytes, table, arabic);
        if width > 0 {
            *previous_item = true;
        }
        if width > v.maximum {
            while width >= v.maximum {
                let (cells, step) = stl_cut_step(text_bytes, table, arabic);
                width -= cells;
                text_bytes = &text_bytes[step..];
            }
            if *out_pos >= max_pos {
                return false;
            }
            out_buf[*out_pos] = b'<';
            *out_pos += 1;
        }
        let fill_bytes = crate::grid::controller::schar_len(fill);
        if minimum > 0 {
            let first_is_digit = text_bytes.first().is_some_and(u8::is_ascii_digit);
            while width < minimum && *out_pos < max_pos {
                if width + 1 == minimum && fill == b'-' as u32 && first_is_digit {
                    out_buf[*out_pos] = b' ';
                    *out_pos += 1;
                } else {
                    if *out_pos + fill_bytes > max_pos {
                        break;
                    }
                    *out_pos +=
                        crate::grid::controller::schar_write_into(fill, &mut out_buf[*out_pos..]);
                }
                width += 1;
            }
            minimum = 0;
            if v.fold_sign >= 0 {
                let start_idx = v.fold_sign as usize;
                let fold_start = state.items_mut()[start_idx].start;
                let new_start = out_base.wrapping_add(*out_pos);
                let displacement = (new_start as usize).wrapping_sub(fold_start as usize) as isize;
                let cur_idx = state.current as usize;
                for item in &mut state.items_mut()[start_idx..cur_idx] {
                    item.start = item.start.wrapping_offset(displacement);
                }
            }
        } else {
            minimum = -minimum;
        }
        for (i, &byte) in text_bytes.iter().enumerate() {
            if *out_pos >= max_pos {
                break;
            }
            let next_is_digit = text_bytes.get(i + 1).is_some_and(u8::is_ascii_digit);
            if v.fillable && byte == b' ' && (!next_is_digit || fill != b'-' as u32) {
                if *out_pos + fill_bytes > max_pos {
                    break;
                }
                *out_pos +=
                    crate::grid::controller::schar_write_into(fill, &mut out_buf[*out_pos..]);
            } else {
                out_buf[*out_pos] = byte;
                *out_pos += 1;
            }
        }
        if v.fold_sign >= 0 {
            let cur_idx = state.current as usize;
            let item = &mut state.items_mut()[cur_idx];
            item.kind = 4;
            item.start = out_base.wrapping_add(*out_pos);
            item.minimum = 0;
        }
        while width < minimum && *out_pos + fill_bytes <= max_pos {
            *out_pos += crate::grid::controller::schar_write_into(fill, &mut out_buf[*out_pos..]);
            width += 1;
        }
    } else if v.number >= 0 {
        if *out_pos + 20 > max_pos {
            return false;
        }
        *previous_item = true;
        let written = format_stl_number(
            &mut out_buf[*out_pos..=max_pos],
            v.number,
            v.base,
            minimum,
            v.maximum,
            v.zero_pad,
            v.option == b'V',
        );
        *out_pos += written;
    } else {
        item_at_current(state).kind = 1;
    }
    if v.number >= 0 || (!v.flag && text_opt.is_some_and(|b| !b.is_empty())) {
        *previous_flag = false;
    }
    state.current += 1;
    if v.left_number {
        let item = item_at_current(state);
        item.kind = 3;
        item.start = out_base.wrapping_add(*out_pos);
        state.current += 1;
    }
    true
}

fn stl_output_item_buf(
    target: StlOutputTarget<'_>,
    state: &mut retired::StatusBuilder,
    flags: StlOutputFlags<'_>,
    v: &ItemValue,
    text_opt: Option<&[u8]>,
) -> bool {
    crate::grid::controller::with_width_table(|table| {
        stl_output_item_buf_with(target, state, flags, table, v, text_opt)
    })
}

/// Outcome of one `%{expr}` / `%{%expr%}` item.
enum StlExpressionStep {
    /// Output `value` as an item; the format advanced `consumed` bytes past the `{`.
    Item { consumed: usize },
    /// The block has no end: `shown` bytes of it were output as they are, and the item behind them
    /// is empty.
    Unclosed { consumed: usize, shown: usize },
    /// `%{%expr%}` produced text containing `%`: re-parse it in place of the block.
    /// `value.text` holds the evaluated text; the block spans `consumed` bytes past the `{`.
    Reevaluate { consumed: usize },
}

/// Evaluates the expression item whose body starts at `tail` (the format just past `{`) in
/// `win`'s context. As in Neovim, the body is copied to `out_buf[out_pos..]`, NUL-terminated
/// there (dropping the closing `%` of `%{%...%}`) and evaluated in place; output may use
/// bytes up to `max_pos`. When `defer_unlet` is left true the caller unlets
/// `g:actual_curbuf` / `g:actual_curwin` after the builder loop.
fn stl_expression(
    win: LiveWindow<'_>,
    (out_buf, out_pos, max_pos): (&mut [u8], usize, usize),
    tail: &[u8],
    value: &mut ItemValue,
    depth: i32,
    sandbox: bool,
    defer_unlet: &mut bool,
) -> StlExpressionStep {
    value.flag = true;
    let scan = scan_stl_expression_body(tail, max_pos.saturating_sub(out_pos));
    let body_end = scan.body_start + scan.copy_len;
    let copy_end = out_pos + scan.copy_len;
    out_buf[out_pos..copy_end].copy_from_slice(&tail[scan.body_start..body_end]);
    if !scan.closed {
        // A missing '}', or no room for the expression: its text stays in the output.
        return StlExpressionStep::Unclosed {
            consumed: body_end,
            shown: scan.copy_len,
        };
    }
    let consumed = body_end + 1;
    if scan.reevaluate && copy_end > 0 {
        out_buf[copy_end - 1] = 0;
    } else {
        out_buf[copy_end] = 0;
    }
    let mut temporary = [0u8; 70];
    format_count(&mut temporary, curbuf_live().map_or(0, |b| b.number()));
    let count_text = |text: &[u8; 70]| {
        CStr::from_bytes_until_nul(text)
            .unwrap_or_default()
            .to_owned()
    };
    crate::value::expression::evaluator::vars::set_variable_text(
        c"g:actual_curbuf",
        &count_text(&temporary),
    );
    format_count(&mut temporary, curwin_live().map_or(0, |w| w.handle()));
    crate::value::expression::evaluator::vars::set_variable_text(
        c"g:actual_curwin",
        &count_text(&temporary),
    );
    // SAFETY: `win` is live; the expression is NUL-terminated inside `out_buf`, and the current window/buffer/Visual globals are restored
    // before returning. `value.text` receives an owned `xmalloc` string or null.
    unsafe {
        let saved = reovim_base::live_state::SavedView::current();
        let saved_visual = reovim_base::editor_globals::visual_active();
        reovim_base::live_state::show_window(win);
        if win.id() != saved.window() {
            reovim_base::editor_globals::set_visual_active(false);
        }
        let _drawn = reovim_base::live_state::DrawnExpression::enter(Some(win));
        value.text = crate::value::expression::evaluator::parser::reovim_eval_to_string_safe(
            out_buf[out_pos..].as_mut_ptr(),
            sandbox,
            false,
        );
        saved.restore();
        reovim_base::editor_globals::set_visual_active(saved_visual);
        *defer_unlet =
            !crate::value::expression::evaluator::vars::global_actual_cur_needs_immediate_unlet();
        if !*defer_unlet {
            crate::value::expression::evaluator::parser::unlet_variable(c"g:actual_curbuf", true);
            crate::value::expression::evaluator::parser::unlet_variable(c"g:actual_curwin", true);
        }
        if !value.text.is_null()
            && let Some(number) =
                parse_all_ascii_digits_i32(core::ffi::CStr::from_ptr(value.text.cast()).to_bytes())
        {
            value.number = number;
            crate::allocation::reovim_xfree(value.text.cast());
            value.text = ptr::null_mut();
            value.flag = false;
        }
        if scan.reevaluate
            && depth < 100
            && !value.text.is_null()
            && core::ffi::CStr::from_ptr(value.text.cast())
                .to_bytes()
                .contains(&b'%')
        {
            return StlExpressionStep::Reevaluate { consumed };
        }
    }
    StlExpressionStep::Item { consumed }
}

/// Scans `bytes` for the closing highlight delimiter (`#` or `$`), returning the name length.
fn scan_stl_highlight_name(bytes: &[u8], delim: u8) -> Option<usize> {
    bytes.iter().position(|&b| b == delim)
}

/// `%#group#` / `%$group$`: records a highlight item starting at `output` for the group named
/// at the start of `tail` (the format just past `#`/`$`). Returns the format bytes consumed:
/// through the closing delimiter, or all of `tail` when it is missing.
fn stl_highlight_item(
    tail: &[u8],
    delimiter: u8,
    output: *mut u8,
    state: &mut retired::StatusBuilder,
) -> usize {
    let Some(len) = scan_stl_highlight_name(tail, delimiter) else {
        return tail.len();
    };
    let item = item_at_current(state);
    item.kind = if delimiter == b'$' { 5 } else { 4 };
    item.start = output;
    item.minimum = -crate::highlight_group::lookup_slice(&tail[..len]);
    state.current += 1;
    len + 1
}

/// Every remaining value item: file names, positions, flags and the like are written into `v`
/// (texts may borrow `temporary` or shared name/showcmd buffers). Unknown items leave `v` as is.
fn stl_basic_value(
    win: LiveWindow<'_>,
    temporary: &mut [u8; 70],
    (option_index, byte_value, empty_line): (i32, i32, bool),
    v: &mut ItemValue,
) {
    // SAFETY: `win` and its buffer are live; the native name/showcmd/temporary buffers passed
    // to the C-ported helpers are NUL-terminated and sized as each helper requires.
    unsafe {
        let buf_live = win.buffer().expect("window has buffer");
        let buffer = buf_live.as_ptr();
        let cursor = win.read(win::CURSOR);
        match v.option {
            b'f' | b'F' | b't' => {
                v.fillable = false;
                let special = crate::value::window::buf_spname(Some(buf_live));
                if let Some(special) = special {
                    crate::text::reovim_text_strlcpy(
                        status_hf::name_buffer(),
                        special.as_ptr().cast_mut().cast(),
                        NAME_CAPACITY,
                    );
                } else {
                    let name = buf_live.text_ptr(if v.option == b'F' {
                        BufferText::Own(buf::FULL_NAME)
                    } else {
                        BufferText::Shown
                    });
                    crate::environment::home::home_replace_c(
                        buffer.cast_const(),
                        name,
                        status_hf::name_buffer(),
                        NAME_CAPACITY,
                        true,
                    );
                }
                crate::value::expression::text::trans_characters(core::slice::from_raw_parts_mut(
                    status_hf::name_buffer(),
                    NAME_CAPACITY,
                ));
                v.text = if v.option == b't' {
                    reovim_state::paths::path_tail(status_hf::name_buffer())
                } else {
                    status_hf::name_buffer()
                };
            }
            b'L' => v.number = buf_live.line_count(),
            b'c' => {
                v.number = if reovim_base::live_state::mode_state() & 16 == 0 && empty_line {
                    0
                } else {
                    cursor.col + 1
                }
            }
            b'v' | b'V' => {
                let column = win.read(win::VIRTUAL_COLUMN).wrapping_add(1);
                if v.option != b'V'
                    || column
                        != if reovim_base::live_state::mode_state() & 16 == 0 && empty_line {
                            0
                        } else {
                            cursor.col + 1
                        }
                {
                    v.number = column;
                }
            }
            b'p' => {
                v.number = crate::value::window::reovim_calc_percentage(
                    cursor.line as i64,
                    buf_live.line_count() as i64,
                )
            }
            b'P' => {
                crate::value::window::get_rel_pos(Some(win), temporary);
                v.text = temporary.as_mut_ptr();
            }
            b'S' => {
                if reovim_base::option_values::SHOWCMD.get()
                    && (option_index == INVALID_OPTION
                        || crate::options::lookup::find(
                            reovim_base::option_values::SHOWCMDLOC.read().to_bytes(),
                        ) == option_index)
                {
                    let showcmd = reovim_base::editor_globals::showcmd_buf();
                    temporary[..showcmd.len()].copy_from_slice(&showcmd);
                    v.text = temporary.as_mut_ptr();
                }
            }
            b'a' => {
                v.fillable = false;
                temporary[0] = 0;
                if crate::value::window::append_arg_number(Some(win), temporary) > 0 {
                    v.text = temporary.as_mut_ptr();
                }
            }
            b'k' => {
                v.fillable = false;
                if crate::input::digraph::reovim_get_keymap_str(
                    win.as_ptr(),
                    c"<%s>".as_ptr().cast_mut().cast(),
                    temporary.as_mut_ptr(),
                    temporary.len() as i32,
                ) > 0
                {
                    v.text = temporary.as_mut_ptr();
                }
            }
            b'N' => v.number = 0,
            b'n' => v.number = buf_live.number(),
            b'o' | b'O' => {
                if v.option == b'O' {
                    v.base = 16;
                }
                let offset = crate::storage::memline::find_line_or_offset(
                    buf_live,
                    cursor.line,
                    None,
                    false,
                );
                v.number = if buf_live.has_no_lines() || offset < 0 {
                    0
                } else {
                    offset
                        + 1
                        + if reovim_base::live_state::mode_state() & 16 == 0 && empty_line {
                            0
                        } else {
                            cursor.col
                        }
                };
            }
            b'b' | b'B' => {
                if v.option == b'B' {
                    v.base = 16;
                }
                v.number = byte_value;
                if v.number == 10 {
                    v.number = 0;
                } else if v.number == 13 && crate::options::reovim_get_fileformat(buffer) == 2 {
                    v.number = 10;
                }
            }
            b'r' | b'R' => {
                v.flag = true;
                if buf_live.read(buf::READONLY) != 0 {
                    v.text = if v.option == b'R' {
                        c",RO".as_ptr().cast_mut().cast()
                    } else {
                        c"[RO]".as_ptr().cast_mut().cast()
                    };
                }
            }
            b'h' | b'H' => {
                v.flag = true;
                if buf_live.is_help() {
                    v.text = if v.option == b'H' {
                        c",HLP".as_ptr().cast_mut().cast()
                    } else {
                        c"[Help]".as_ptr().cast_mut().cast()
                    };
                }
            }
            b'y' | b'Y' => {
                if v.option == b'Y' {
                    v.flag = true;
                }
                let ft_bytes = buf_live.read_cstr_bytes(buf::FILETYPE);
                if !ft_bytes.is_empty()
                    && format_stl_filetype_into(&ft_bytes, v.option == b'Y', temporary).is_some()
                {
                    v.text = temporary.as_mut_ptr();
                }
            }
            b'w' | b'W' => {
                v.flag = true;
                if win.read(win::PREVIEW) != 0 {
                    v.text = if v.option == b'W' {
                        c",PRV".as_ptr().cast_mut().cast()
                    } else {
                        c"[Preview]".as_ptr().cast_mut().cast()
                    };
                }
            }
            b'q' => {
                if buf_live.has_type(reovim_base::typed_refs::BufferTypeKind::Quickfix) {
                    v.text = retired::reovim_status_quickfix_name(win.read(win::LLIST_REF) != 0);
                }
            }
            b'm' | b'M' => {
                v.flag = true;
                let flags = i32::from(v.option == b'M')
                    + i32::from(
                        crate::value::window::eval_retired::reovim_window_buffer_changed(buffer),
                    ) * 2
                    + i32::from(buf_live.modifiable() == 0) * 4;
                v.text = match flags {
                    2 => c"[+]".as_ptr().cast_mut().cast(),
                    3 => c",+".as_ptr().cast_mut().cast(),
                    4 => c"[-]".as_ptr().cast_mut().cast(),
                    5 => c",-".as_ptr().cast_mut().cast(),
                    6 => c"[+-]".as_ptr().cast_mut().cast(),
                    7 => c",+-".as_ptr().cast_mut().cast(),
                    _ => v.text,
                };
            }
            _ => {}
        }
    }
}

/// `%l`, `%C` and `%s`: the line number and the status-column fold/sign items. Fold and sign
/// cells are rendered into `temporary`, one builder item per cell starting at `output`.
fn stl_special_value(
    win: LiveWindow<'_>,
    output: *mut u8,
    temporary: &mut [u8; 70],
    column: Option<&mut StatusColumn>,
    state: &mut retired::StatusBuilder,
    line_number: &mut i32,
    v: &mut ItemValue,
) {
    use crate::value::expression::evaluator::vars::vim_var_number;
    let mut draw_sign = false;
    if v.option == b'l' {
        if let Some(col) = column.as_deref()
            && (win.read(win::NUMBER) != 0 || win.read(win::RELATIVENUMBER) != 0)
            && vim_var_number(status_hf::virtual_line_variable()) == 0
        {
            if win.read(win::MAX_SIGN_WIDTH) == -2 && col.signs[0].text[0] != 0 {
                draw_sign = true;
            } else {
                let relative = vim_var_number(status_hf::relative_line_variable()) as i32;
                let number = win.read(win::NUMBER) != 0;
                let relative_number = win.read(win::RELATIVENUMBER) != 0;
                v.number = if !relative_number || (number && relative == 0) {
                    vim_var_number(status_hf::line_variable()) as i32
                } else {
                    relative
                };
                v.left_number = relative_number && number && relative == 0;
                if !v.left_number {
                    let item = item_at_current(state);
                    item.kind = 3;
                    item.start = output;
                    state.current += 1;
                }
            }
        } else if column.is_none() {
            let buf_live = win.buffer().expect("window has buffer");
            v.number = if buf_live.has_no_lines() {
                0
            } else {
                win.read(win::CURSOR).line
            };
        }
        if !draw_sign {
            return;
        }
    }
    let Some(col) = column else {
        return;
    };
    let fold_width = if v.option == b'C' {
        crate::screen::reovim_compute_foldcolumn(win, 0)
    } else {
        0
    };
    let width = if v.option == b'C' {
        i32::from(fold_width > 0)
    } else if v.option == b's' {
        win.read(win::SIGN_WIDTH)
    } else {
        1
    };
    if width <= 0 {
        return;
    }
    v.fold_sign = state.current;
    *line_number = vim_var_number(status_hf::line_variable()) as i32;
    if fold_width > 0 {
        let mut folds = [0u32; 9];
        let cells = fold_width as usize;
        crate::drawline::fill_foldcolumn_core(
            win,
            crate::drawline::FoldFillSpec {
                fold: col.fold,
                line: col.line,
                attr: 0,
                width: fold_width,
                virtual_line: vim_var_number(status_hf::virtual_line_variable()) < 0,
            },
            crate::drawline::FoldTarget::Output {
                columns: &mut col.fold_columns[..cells],
                chars: &mut folds[..cells],
            },
        );
        item_at_current(state).minimum =
            -if crate::drawline::cursorline_highlight(win, *line_number) {
                crate::drawline::CURSOR_FOLD_HIGHLIGHT
            } else {
                crate::drawline::FOLD_HIGHLIGHT
            };
        let mut length = 0;
        for &cell in &folds[..cells] {
            length += crate::grid::controller::schar_write_into(cell, &mut temporary[length..]);
        }
        temporary[length] = 0;
    }
    let virtual_line_zero = vim_var_number(status_hf::virtual_line_variable()) == 0;
    let mut length = 0;
    for index in 0..width as usize {
        let item = item_at_current(state);
        item.start = output.wrapping_add(length);
        if fold_width == 0 {
            let sign = &col.signs[index];
            if sign.text[0] != 0 && virtual_line_zero {
                length +=
                    crate::signs::describe_sign_text_into(&mut temporary[length..], &sign.text);
                item.minimum = -if col.sign_cursorline != 0 {
                    col.sign_cursorline
                } else {
                    sign.highlight
                };
            } else {
                temporary[length] = b' ';
                temporary[length + 1] = b' ';
                length += 2;
                temporary[length] = 0;
                item.minimum = 0;
            }
        }
        item.kind = if fold_width > 0 { 7 } else { 6 };
        state.current += 1;
    }
    v.text = temporary.as_mut_ptr();
}

#[repr(C)]
pub struct BuilderState {
    pub capacity: usize,
    pub items: *mut StatusItem,
    pub groups: *mut i32,
    pub highlights: *mut HighlightRecord,
    pub clicks: *mut ClickRecord,
    pub separators: *mut i32,
    pub current: i32,
}
/// The builder item at `state.current`, growing the builder arrays first when `state.current` has
/// reached their capacity. `%s`, `%C` and a left-aligned `%l` add items mid-format, after
/// the per-format-byte growth check in `reovim_build_stl_str_hl` (Neovim 04197decd6).
/// Growth moves the arrays, so callers must not keep an older `items` pointer.
fn item_at_current(state: &mut retired::StatusBuilder) -> &mut StatusItem {
    if state.current >= state.capacity as i32 {
        state.grow();
    }
    let idx = state.current as usize;
    &mut state.items_mut()[idx]
}

export!(reovim_build_stl_str_hl, (win: *mut c_void, out: *mut u8, capacity: usize, format: *mut u8,
    option: i32, scope: i32, fill: u32, maximum: i32, highlights: *mut *mut HighlightRecord,
    highlight_length: *mut usize, clicks: *mut Vec<ClickRecord>, statuscolumn: *mut StatusColumn) -> i32, {
    let mut builder_guard = retired::StatusBuilderGuard::take();
    let state = builder_guard.get_mut();
    let mut temporary = [0u8; 70];
    let mut used_format = format;
    let saved_forbidden = reovim_base::editor_globals::redraw_not_allowed();
    let saved_typed_key = reovim_base::editor_globals::key_typed();
    let saved_errors = reovim_base::editor_globals::did_emsg();
    if reovim_base::editor_globals::updating_screen() { reovim_base::editor_globals::set_redraw_not_allowed(true); }
    let sandbox = option != INVALID_OPTION && (crate::options::reovim_was_set_insecurely(win, option, scope) != 0);
    if *format == b'%' && *format.add(1) == b'!' {
        let win_id = WindowRef::from_raw_unchecked(win).as_live().handle() as i64;
        let name = c"g:statusline_winid";
        crate::value::expression::evaluator::vars::set_variable(name, &mut number_value(win_id), false, false);
        let drawn = reovim_base::live_state::DrawnExpression::enter(LiveWindow::from_raw(win));
        used_format = crate::value::expression::evaluator::parser::reovim_eval_to_string_safe(format.add(2), sandbox, false);
        drop(drawn);
        if used_format.is_null() { used_format = format; }
        crate::value::expression::evaluator::parser::unlet_variable(c"g:statusline_winid", true);
    }
    let fill = if fill == 0 { u32::from_ne_bytes([b' ', 0, 0, 0]) } else { fill };
    let arabic = reovim_base::live_state::arabic_shaping();
    let mut win_mut = WindowRef::from_raw_unchecked(win).as_live_mut();
    let mut cursor = win_mut.read(win::CURSOR);
    let mut cursor_dirty = false;
    let buf_live = win_mut.as_ref().buffer().expect("window has buffer");
    let line_count = buf_live.line_count();
    if cursor.line > line_count {
        cursor.line = line_count;
        cursor_dirty = true;
    }
    let mut line_number = cursor.line;
    let line = crate::value::window::eval_retired::reovim_buffer_get_line(buf_live.as_ptr(), line_number);
    let empty_line = *line == 0;
    let length = crate::value::window::eval_retired::reovim_buffer_get_line_len(buf_live.as_ptr(), line_number);
    let byte_value = if cursor.col > length {
        cursor.col = length;
        cursor.extra = 0;
        cursor_dirty = true;
        0
    } else {
        crate::utf8::reovim_utf_ptr2char(line.add(cursor.col as usize))
    };
    if cursor_dirty {
        win_mut.write(win::CURSOR, cursor);
    }
    let mut group_depth = 0;
    let mut evaluation_depth = 0;
    let evaluation_start = state.current;
    let mut previous_flag = true;
    let mut previous_item = false;
    let out_buf = core::slice::from_raw_parts_mut(out, capacity);
    let mut out_pos = 0usize;
    let max_pos = capacity.saturating_sub(1);
    let mut input = used_format;
    let mut actual_cur_dirty = false;
    while *input != 0 {
        if state.current == state.capacity as i32 { state.grow(); }
        if *input != b'%' { previous_flag = false; previous_item = false; }
        let rem_out = max_pos.saturating_sub(out_pos);
        if rem_out > 0 {
            let in_bytes = core::ffi::CStr::from_ptr(input.cast()).to_bytes();
            let copied = copy_stl_literal_run(in_bytes, &mut out_buf[out_pos..max_pos]);
            out_pos += copied;
            input = input.add(copied);
        }
        if *input == 0 || out_pos >= max_pos { break; }
        input = input.add(1);
        if *input == 0 { break; }
        if *input == b'%' {
            out_buf[out_pos] = *input;
            out_pos += 1;
            input = input.add(1);
            previous_flag = false;
            previous_item = false;
            continue;
        }
        if *input == b'=' {
            input = input.add(1);
            if group_depth > 0 { continue; }
            let start_ptr = out_buf.as_mut_ptr().add(out_pos);
            let idx = state.current as usize;
            let item = &mut state.items_mut()[idx];
            item.kind = 3;
            item.start = start_ptr;
            state.current += 1;
            continue;
        }
        if *input == b'<' {
            input = input.add(1);
            let start_ptr = out_buf.as_mut_ptr().add(out_pos);
            let idx = state.current as usize;
            let item = &mut state.items_mut()[idx];
            item.kind = 10;
            item.start = start_ptr;
            state.current += 1;
            continue;
        }
        if *input == b')' {
            input = input.add(1);
            if group_depth < 1 { continue; }
            group_depth -= 1;
            let group_idx = state.groups_mut()[group_depth as usize] as usize;
            let current_idx = state.current.max(group_idx as i32 + 1) as usize;
            let items_slice = &mut state.items_mut()[..current_idx];
            let begin_ptr = items_slice[group_idx].start;
            let begin_pos = (begin_ptr as usize) - (out_buf.as_ptr() as usize);
            let mut group_pos = out_pos - begin_pos;
            stl_close_group_buf(
                &mut out_buf[begin_pos..capacity],
                &mut group_pos,
                items_slice,
                group_idx,
                begin_ptr,
                fill,
                arabic,
            );
            out_pos = begin_pos + group_pos;
            continue;
        }
        let cur_out_ptr = out_buf.as_mut_ptr().add(out_pos);
        let in_bytes = core::ffi::CStr::from_ptr(input.cast()).to_bytes();
        let (consumed, prefix, action) = apply_stl_item_prefix(in_bytes, cur_out_ptr, state,
            &mut group_depth, &mut evaluation_depth);
        if let ParsedStlPrefix::ClickLabel { label_start, label_len, .. } = action
            && !clicks.is_null()
        {
            let label = &in_bytes[label_start..label_start + label_len];
            let idx = state.current as usize - 1;
            // The label is a part of a C string, so it has no NUL.
            state.items_mut()[idx].command = std::ffi::CString::new(label).ok().map(Rc::from);
        }
        input = input.add(consumed);
        match action {
            ParsedStlPrefix::EndOfInput => break,
            ParsedStlPrefix::Item => {}
            _ => continue,
        }
        let token = *input; input = input.add(1);
        let mut value = ItemValue { text: ptr::null_mut(), number: -1, base: 10,
            minimum: prefix.minimum, maximum: prefix.maximum, fold_sign: -1,
            option: token, flag: false, fillable: true, left_number: false, zero_pad: prefix.zero_pad };
        let win_live = WindowRef::from_raw_unchecked(win).as_live();
        if token == b'{' {
            let tail = core::ffi::CStr::from_ptr(input.cast()).to_bytes();
            let step = stl_expression(win_live, (&mut *out_buf, out_pos, max_pos), tail,
                &mut value, evaluation_depth, sandbox, &mut actual_cur_dirty);
            match step {
                StlExpressionStep::Item { consumed } => input = input.add(consumed),
                StlExpressionStep::Unclosed { consumed, shown } => {
                    input = input.add(consumed);
                    out_pos += shown;
                }
                StlExpressionStep::Reevaluate { consumed } => {
                    let parsed = input.offset_from(used_format) as usize - 1;
                    let built = build_stl_reeval_format(
                        core::slice::from_raw_parts(used_format, parsed),
                        core::ffi::CStr::from_ptr(value.text.cast()).to_bytes(),
                        core::ffi::CStr::from_ptr(input.add(consumed).cast()).to_bytes(),
                    );
                    let new_format = crate::allocation::reovim_xmemdupz(built.as_ptr().cast(), built.len()).cast::<u8>();
                    if used_format != format { crate::allocation::reovim_xfree(used_format.cast()); }
                    crate::allocation::reovim_xfree(value.text.cast());
                    used_format = new_format;
                    input = new_format.add(parsed);
                    evaluation_depth += 1;
                    continue;
                }
            }
        } else if matches!(token, b'l' | b'C' | b's') {
            stl_special_value(win_live, cur_out_ptr, &mut temporary, statuscolumn.as_mut(),
                state, &mut line_number, &mut value);
        } else if matches!(token, b'#' | b'$') {
            let tail = core::ffi::CStr::from_ptr(input.cast()).to_bytes();
            input = input.add(stl_highlight_item(tail, token, cur_out_ptr, state));
            continue;
        } else {
            stl_basic_value(win_live, &mut temporary, (option, byte_value, empty_line), &mut value);
        }
        let text_opt = if value.text.is_null() {
            None
        } else {
            Some(core::ffi::CStr::from_ptr(value.text.cast()).to_bytes())
        };
        let ok = stl_output_item_buf(
            StlOutputTarget {
                out_buf: &mut *out_buf,
                out_pos: &mut out_pos,
                fill,
                arabic,
            },
            state,
            StlOutputFlags {
                previous_flag: &mut previous_flag,
                previous_item: &mut previous_item,
            },
            &value,
            text_opt,
        );
        if value.option == b'{' {
            crate::allocation::reovim_xfree(value.text.cast());
        }
        if !ok { break; }
    }
    if actual_cur_dirty {
        crate::value::expression::evaluator::parser::unlet_variable(c"g:actual_curbuf", true);
        crate::value::expression::evaluator::parser::unlet_variable(c"g:actual_curwin", true);
    }
    if !out_buf.is_empty() {
        out_buf[out_pos] = 0;
    }
    let output_length = out_pos;
    let mut count = state.current - evaluation_start;
    state.current = evaluation_start;
    if used_format != format { crate::allocation::reovim_xfree(used_format.cast()); }
    if !highlights.is_null() { *highlights = state.highlights_ptr(); }
    let arabic = reovim_base::live_state::arabic_shaping();
    let width = stl_postprocess(out_buf, state, evaluation_start, &mut count,
        (output_length, maximum, fill), (!highlights.is_null(), clicks.as_mut()),
        (!statuscolumn.is_null(), arabic));
    if !highlight_length.is_null() { *highlight_length = count as usize; }
    reovim_base::editor_globals::set_redraw_not_allowed(saved_forbidden);
    if option != INVALID_OPTION && reovim_base::editor_globals::did_emsg() > saved_errors {
        let default = crate::options::reovim_get_option_default(option, scope);
        crate::options::reovim_set_option_direct(option, default, scope, ERROR_SCRIPT_ID);
    }
    reovim_base::editor_globals::set_key_typed(saved_typed_key);
    width
});

/// Native C layout comparison for borrowed render storage.
/// # Safety
/// Pointer arguments must reference live native storage matching this ABI,
/// with writable output capacity and the native callback contracts preserved.
#[cfg(test)]
fn copy_layout(out: &mut [usize], values: &[usize]) -> usize {
    if out.len() >= values.len() {
        out[..values.len()].copy_from_slice(values);
    }
    values.len()
}

#[cfg(test)]
fn layout_builderstate(out: &mut [usize]) -> usize {
    copy_layout(
        out,
        &[
            core::mem::size_of::<BuilderState>(),
            core::mem::align_of::<BuilderState>(),
            core::mem::offset_of!(BuilderState, capacity),
            core::mem::offset_of!(BuilderState, items),
            core::mem::offset_of!(BuilderState, groups),
            core::mem::offset_of!(BuilderState, highlights),
            core::mem::offset_of!(BuilderState, clicks),
            core::mem::offset_of!(BuilderState, separators),
            core::mem::offset_of!(BuilderState, current),
        ],
    )
}

#[cfg(test)]
fn layout_itemprefix(out: &mut [usize]) -> usize {
    copy_layout(
        out,
        &[
            core::mem::size_of::<ItemPrefix>(),
            core::mem::align_of::<ItemPrefix>(),
            core::mem::offset_of!(ItemPrefix, minimum),
            core::mem::offset_of!(ItemPrefix, maximum),
            core::mem::offset_of!(ItemPrefix, zero_pad),
        ],
    )
}

#[cfg(test)]
fn layout_itemvalue(out: &mut [usize]) -> usize {
    copy_layout(
        out,
        &[
            core::mem::size_of::<ItemValue>(),
            core::mem::align_of::<ItemValue>(),
            core::mem::offset_of!(ItemValue, text),
            core::mem::offset_of!(ItemValue, number),
            core::mem::offset_of!(ItemValue, base),
            core::mem::offset_of!(ItemValue, minimum),
            core::mem::offset_of!(ItemValue, maximum),
            core::mem::offset_of!(ItemValue, fold_sign),
            core::mem::offset_of!(ItemValue, option),
            core::mem::offset_of!(ItemValue, flag),
            core::mem::offset_of!(ItemValue, fillable),
            core::mem::offset_of!(ItemValue, left_number),
            core::mem::offset_of!(ItemValue, zero_pad),
        ],
    )
}

#[cfg(test)]
fn layout_statusitem(out: &mut [usize]) -> usize {
    copy_layout(
        out,
        &[
            core::mem::size_of::<StatusItem>(),
            core::mem::align_of::<StatusItem>(),
            core::mem::offset_of!(StatusItem, start),
            core::mem::offset_of!(StatusItem, command),
            core::mem::offset_of!(StatusItem, minimum),
            core::mem::offset_of!(StatusItem, maximum),
            core::mem::offset_of!(StatusItem, kind),
        ],
    )
}

#[cfg(test)]
fn layout_highlightrecord(out: &mut [usize]) -> usize {
    copy_layout(
        out,
        &[
            core::mem::size_of::<HighlightRecord>(),
            core::mem::align_of::<HighlightRecord>(),
            core::mem::offset_of!(HighlightRecord, start),
            core::mem::offset_of!(HighlightRecord, user_highlight),
            core::mem::offset_of!(HighlightRecord, item),
        ],
    )
}

#[cfg(test)]
fn layout_statuscolumn(out: &mut [usize]) -> usize {
    copy_layout(
        out,
        &[
            core::mem::size_of::<StatusColumn>(),
            core::mem::align_of::<StatusColumn>(),
            core::mem::offset_of!(StatusColumn, width),
            core::mem::offset_of!(StatusColumn, line),
            core::mem::offset_of!(StatusColumn, sign_cursorline),
            core::mem::offset_of!(StatusColumn, draw),
            core::mem::offset_of!(StatusColumn, highlights),
            core::mem::offset_of!(StatusColumn, fold),
            core::mem::offset_of!(StatusColumn, fold_columns),
            core::mem::offset_of!(StatusColumn, signs),
        ],
    )
}

pub mod retired;

/// Returns the byte offset immediately after a leading `%[-][nonzero_digits](` group prefix
/// in `rulerformat`, or `0` if no valid group prefix is present.
fn ruler_format_group_body_offset(bytes: &[u8]) -> usize {
    if bytes.first() != Some(&b'%') {
        return 0;
    }
    let mut idx = 1;
    if bytes.get(idx) == Some(&b'-') {
        idx += 1;
    }
    let digit_start = idx;
    let mut acc: i32 = 0;
    while let Some(&b) = bytes.get(idx) {
        if !b.is_ascii_digit() {
            break;
        }
        acc = acc.wrapping_mul(10).wrapping_add(i32::from(b - b'0'));
        idx += 1;
    }
    if acc == 0 {
        idx = digit_start;
    }
    if bytes.get(idx) == Some(&b'(') {
        idx + 1
    } else {
        0
    }
}

/// Parses a non-empty slice of ASCII decimal digits into `i32` (matching C `atoi` on digits).
fn parse_all_ascii_digits_i32(bytes: &[u8]) -> Option<i32> {
    if bytes.is_empty() || !bytes.iter().all(u8::is_ascii_digit) {
        return None;
    }
    Some(reovim_base::text::atoi(bytes))
}

/// Formats `%y` (`[filetype]\0`) or `%Y` (`,FILETYPE\0`) into `out` (max 70 bytes),
/// returning the byte length excluding NUL, or `None` if `filetype` exceeds the limit.
fn format_stl_filetype_into(filetype: &[u8], uppercase: bool, out: &mut [u8]) -> Option<usize> {
    let max_len = if uppercase { 68 } else { 67 };
    let needed = filetype.len() + if uppercase { 2 } else { 3 };
    if filetype.len() >= max_len || needed > out.len() {
        return None;
    }
    out[0] = if uppercase { b',' } else { b'[' };
    for (dst, &src) in out[1..1 + filetype.len()].iter_mut().zip(filetype) {
        *dst = if uppercase {
            src.to_ascii_uppercase()
        } else {
            src
        };
    }
    let mut end = 1 + filetype.len();
    if !uppercase {
        out[end] = b']';
        end += 1;
    }
    out[end] = 0;
    Some(end)
}

#[cfg(test)]
mod layout_tests {
    use super::*;
    #[test]
    fn statusline_struct_invariants() {
        let mut buf = [0usize; 32];
        assert!(layout_builderstate(&mut buf) >= 2);
        assert!(layout_itemprefix(&mut buf) >= 2);
        assert!(layout_itemvalue(&mut buf) >= 2);
        assert!(layout_statusitem(&mut buf) >= 2);
        assert!(layout_highlightrecord(&mut buf) >= 2);
        assert!(layout_statuscolumn(&mut buf) >= 2);
    }

    #[test]
    fn nested_custom_redraw_scratch_preserves_slot() {
        let mut outer = CustomRedrawScratchGuard::take();
        let inner_ptr = {
            let mut inner = CustomRedrawScratchGuard::take();
            inner.get_mut().format_buf.push(b'x');
            inner.get_mut() as *const CustomRedrawScratch
        };
        // Inner dropped and restored its scratch to TLS; dropping outer must preserve it.
        outer.get_mut().format_buf.push(b'y');
        drop(outer);

        let mut reused = CustomRedrawScratchGuard::take();
        assert_eq!(reused.get_mut() as *const CustomRedrawScratch, inner_ptr);
    }

    #[test]
    fn click_records_spread_over_columns() {
        let text = b"ab[x]cd";
        let base = text.as_ptr() as usize;
        let record = |offset: usize, action| ClickRecord {
            action,
            start: text[offset..].as_ptr(),
        };
        let call = ClickAction::Call {
            function: c"Click".into(),
            id: 9,
        };
        // %3T at "[", tab close at "x", %T end at "]", function item at "]" too.
        let records = [
            record(2, ClickAction::SelectTab(3)),
            record(3, ClickAction::CloseTab(4)),
            record(4, ClickAction::None),
            record(4, call.clone()),
        ];
        let measure = |span: &[u8]| span.len() as i32;
        let spread = |width, tabline| {
            let mut table = ClickTable::new();
            table.reset(width);
            spread_clicks(&mut table, &records, text, base, (width, tabline), &measure);
            (0..width)
                .filter_map(|column| table.get(column).cloned())
                .collect::<Vec<_>>()
        };
        let none = ClickAction::None;
        let (select, close) = (ClickAction::SelectTab(3), ClickAction::CloseTab(4));
        assert_eq!(
            spread(7, true),
            [&none, &none, &select, &close, &call, &call, &call].map(Clone::clone)
        );
        // Statusline and winbar: only function items survive.
        assert_eq!(
            spread(7, false),
            [&none, &none, &none, &none, &call, &call, &call].map(Clone::clone)
        );
    }

    #[test]
    fn format_decimal_slice_handles_counts_lines_and_truncation() {
        let mut buf = [0u8; 32];
        assert_eq!(format_decimal_slice(0, false, &mut buf), 1);
        assert_eq!(&buf[..2], b"0\0");
        assert_eq!(format_decimal_slice(12345, true, &mut buf), 6);
        assert_eq!(&buf[..7], b"12345,\0");
        assert_eq!(format_decimal_slice(-99, false, &mut buf), 3);
        assert_eq!(&buf[..4], b"-99\0");
        let mut tiny = [0u8; 4];
        assert_eq!(format_decimal_slice(12345, true, &mut tiny), 6);
        assert_eq!(&tiny, b"123\0");
    }

    #[test]
    fn status_builder_grows_vec_storage_without_xmalloc() {
        let mut outer = retired::StatusBuilderGuard::take();
        let outer_ptr = outer.as_ptr();
        {
            let mut inner = retired::StatusBuilderGuard::take();
            let inner_ptr = inner.as_ptr();
            assert_ne!(outer_ptr, inner_ptr);
            assert_eq!(retired::builder_ptr(), inner_ptr);
        }
        assert_eq!(retired::builder_ptr(), outer_ptr);
        let builder = outer.get_mut();
        let initial_cap = builder.capacity;
        assert!(initial_cap >= 20);
        builder.grow();
        assert!(builder.capacity > initial_cap);
        assert_eq!(builder.items_mut().len(), builder.capacity);
        assert_eq!(builder.groups_mut().len(), builder.capacity);
        let (items, separators, highlights) = builder.postprocess_views(2, 3);
        assert_eq!((items.len(), separators.len()), (3, 3));
        assert_eq!(highlights.len(), 4);
    }

    #[test]
    fn highlight_item_without_closing_delimiter_consumes_tail() {
        let mut guard = retired::StatusBuilderGuard::take();
        let state = guard.get_mut();
        state.current = 0;
        assert_eq!(
            stl_highlight_item(b"Group", b'#', ptr::null_mut(), state),
            5
        );
        assert_eq!(stl_highlight_item(b"", b'$', ptr::null_mut(), state), 0);
        assert_eq!(state.current, 0);
    }

    #[test]
    fn item_prefix_records_groups_clicks_and_eval_end() {
        let mut guard = retired::StatusBuilderGuard::take();
        let state = guard.get_mut();
        state.current = 0;
        let (mut depth, mut eval_depth) = (0, 1);
        let output = ptr::null_mut();
        let (used, prefix, action) =
            apply_stl_item_prefix(b"-5.9(x", output, state, &mut depth, &mut eval_depth);
        assert_eq!(used, 5);
        assert_eq!((prefix.minimum, prefix.maximum), (-5, 9));
        assert_eq!(
            action,
            ParsedStlPrefix::GroupStart {
                minimum: -5,
                maximum: 9
            }
        );
        assert_eq!((state.current, depth, state.groups_mut()[0]), (1, 1, 0));
        assert_eq!(
            (state.items_mut()[0].kind, state.items_mut()[0].maximum),
            (2, 9)
        );
        let (used, _, action) =
            apply_stl_item_prefix(b"@Fn@", output, state, &mut depth, &mut eval_depth);
        assert_eq!(used, 4);
        assert!(matches!(
            action,
            ParsedStlPrefix::ClickLabel {
                label_start: 1,
                label_len: 2,
                ..
            }
        ));
        assert_eq!(state.items_mut()[1].kind, 9);
        assert_eq!(state.items_mut()[1].command, None);
        let (used, _, action) =
            apply_stl_item_prefix(b"}", output, state, &mut depth, &mut eval_depth);
        assert_eq!(
            (used, action, eval_depth, state.current),
            (1, ParsedStlPrefix::EvalEnd, 0, 2)
        );
        let (used, _, action) =
            apply_stl_item_prefix(b"f", output, state, &mut depth, &mut eval_depth);
        assert_eq!((used, action, state.current), (0, ParsedStlPrefix::Item, 2));
        state.current = 0;
    }

    #[test]
    fn statuscol_format_guard_drops_oversized_buffer() {
        let mut guard = StatuscolFormatGuard::take();
        guard
            .get_mut()
            .reserve(MAX_RETAINED_STATUSCOL_FORMAT_CAP + 1024);
        let big_cap = guard.get_mut().capacity();
        assert!(big_cap > MAX_RETAINED_STATUSCOL_FORMAT_CAP);
        drop(guard);

        let mut next = StatuscolFormatGuard::take();
        assert!(next.get_mut().capacity() <= MAX_RETAINED_STATUSCOL_FORMAT_CAP);
    }

    #[test]
    fn stl_click_label_and_allowed_item_scanning() {
        assert_eq!(scan_stl_click_label(b"MyFunc@rest"), Some(6));
        assert_eq!(scan_stl_click_label(b"@empty"), Some(0));
        assert_eq!(scan_stl_click_label(b"unterminated"), None);
        assert_eq!(scan_stl_click_label(b""), None);

        assert!(is_allowed_stl_item(b"fFmMrRhHwW", b'f'));
        assert!(is_allowed_stl_item(b"fFmMrRhHwW", b'W'));
        assert!(!is_allowed_stl_item(b"fFmMrRhHwW", b'z'));
        assert!(!is_allowed_stl_item(b"fFmMrRhHwW", 0));
        assert!(!is_allowed_stl_item(b"", b'f'));
    }

    #[test]
    fn stl_expression_body_scanning() {
        assert_eq!(
            scan_stl_expression_body(b"v:lnum}tail", 64),
            StlExpressionScan {
                reevaluate: false,
                body_start: 0,
                copy_len: 6,
                closed: true,
            }
        );
        assert_eq!(
            scan_stl_expression_body(b"%v:lnum%}tail", 64),
            StlExpressionScan {
                reevaluate: true,
                body_start: 1,
                copy_len: 7,
                closed: true,
            }
        );
        assert_eq!(
            scan_stl_expression_body(b"%a}b%}rest", 64),
            StlExpressionScan {
                reevaluate: true,
                body_start: 1,
                copy_len: 4,
                closed: true,
            }
        );
        assert_eq!(
            scan_stl_expression_body(b"%unclosed}", 64),
            StlExpressionScan {
                reevaluate: true,
                body_start: 1,
                copy_len: 9,
                closed: false,
            }
        );
        assert_eq!(
            scan_stl_expression_body(b"abcdef}", 3),
            StlExpressionScan {
                reevaluate: false,
                body_start: 0,
                copy_len: 3,
                closed: false,
            }
        );
        assert_eq!(
            scan_stl_expression_body(b"%}", 16),
            StlExpressionScan {
                reevaluate: true,
                body_start: 1,
                copy_len: 0,
                closed: true,
            }
        );
    }

    #[test]
    fn stl_prefix_width_and_highlight_slot_rules() {
        assert_eq!(resolve_stl_highlight_slot(0), 0);
        assert_eq!(resolve_stl_highlight_slot(9), 9);
        assert_eq!(resolve_stl_highlight_slot(10), 1);

        assert_eq!(clamp_stl_min_width(12, false), 12);
        assert_eq!(clamp_stl_min_width(12, true), -12);
        assert_eq!(clamp_stl_min_width(100, false), 50);
        assert_eq!(clamp_stl_min_width(100, true), -50);
    }

    #[test]
    fn stl_tab_close_lookup_and_number_formatting() {
        let mk = |kind: i32, minimum: i32| StatusItem {
            start: core::ptr::null_mut(),
            command: None,
            minimum,
            maximum: 0,
            kind,
        };
        let items = [mk(4, 1), mk(8, 3), mk(8, -2), mk(2, 5)];
        assert_eq!(find_matching_tab_close_minimum(&items), Some(3));
        assert_eq!(find_matching_tab_close_minimum(&[mk(8, -1)]), None);
        assert_eq!(find_matching_tab_close_minimum(&[]), None);

        let mut buf = [0u8; 32];
        let n = format_stl_number(&mut buf, 42, 10, 5, 10, false, false);
        assert_eq!(&buf[..n], b"   42");
        assert_eq!(buf[n], 0);

        let n = format_stl_number(&mut buf, 42, 10, 5, 10, true, false);
        assert_eq!(&buf[..n], b"00042");

        let n = format_stl_number(&mut buf, 42, 10, -5, 10, true, false);
        assert_eq!(&buf[..n], b"42   ");

        let n = format_stl_number(&mut buf, 255, 16, 4, 10, true, false);
        assert_eq!(&buf[..n], b"00FF");

        let n = format_stl_number(&mut buf, 7, 10, 4, 10, false, true);
        assert_eq!(&buf[..n], b"-  7");

        // Overflow abbreviation: 123456 with max 4 => digits=6 > 4 => digits=8, exp=4, mantissa=12 => "12>4"
        let n = format_stl_number(&mut buf, 123456, 10, 0, 4, false, false);
        assert_eq!(&buf[..n], b"12>4");

        // Small buffer truncation preserves NUL termination.
        let mut tiny = [0xAAu8; 3];
        let n = format_stl_number(&mut tiny, 12345, 10, 0, 10, false, false);
        assert_eq!(n, 2);
        assert_eq!(&tiny[..3], b"12\0");
    }

    #[test]
    fn stl_item_prefix_parser_and_flag_trimming() {
        assert_eq!(parse_stl_digits(b"123abc", 0), (123, 3));
        assert_eq!(parse_stl_digits(b"99999999999999x", 50), (50, 14));

        let allowed = b"fFlcV";
        let (used, pref, act) = parse_stl_item_prefix(b"0-10.20f", &[], 0, allowed);
        assert_eq!(used, 7);
        assert!(pref.zero_pad);
        assert_eq!(pref.minimum, -10);
        assert_eq!(pref.maximum, 20);
        assert_eq!(act, ParsedStlPrefix::Item);

        let (used, _, act) = parse_stl_item_prefix(b"3*", &[], 0, allowed);
        assert_eq!(used, 2);
        assert_eq!(act, ParsedStlPrefix::Highlight { slot: 3 });

        let (used, _, act) = parse_stl_item_prefix(b"2@click_fn@", &[], 0, allowed);
        assert_eq!(used, 11);
        assert_eq!(
            act,
            ParsedStlPrefix::ClickLabel {
                label_start: 2,
                label_len: 8,
                minimum: 2,
            }
        );

        let (used, _, act) = parse_stl_item_prefix(b"@unterminated", &[], 0, allowed);
        assert_eq!(used, 13);
        assert_eq!(act, ParsedStlPrefix::EndOfInput);

        let (used, _, act) = parse_stl_item_prefix(b"12.5(", &[], 0, allowed);
        assert_eq!(used, 5);
        assert_eq!(
            act,
            ParsedStlPrefix::GroupStart {
                minimum: 12,
                maximum: 5,
            }
        );

        let (used, _, act) = parse_stl_item_prefix(b"}", &[], 1, allowed);
        assert_eq!(used, 1);
        assert_eq!(act, ParsedStlPrefix::EvalEnd);

        let (used, _, act) = parse_stl_item_prefix(b"Z", &[], 0, allowed);
        assert_eq!(used, 1);
        assert_eq!(act, ParsedStlPrefix::SkipInvalid);

        assert_eq!(trim_stl_flag_prefix(b",RO", false, false), b"RO");
        assert_eq!(trim_stl_flag_prefix(b",RO", true, false), b",RO");
        assert_eq!(trim_stl_flag_prefix(b" [+]", true, true), b"[+]");
        assert_eq!(trim_stl_flag_prefix(b",", false, false), b",");
    }

    #[test]
    fn ruler_format_group_body_offset_and_digit_parsing() {
        assert_eq!(ruler_format_group_body_offset(b""), 0);
        assert_eq!(ruler_format_group_body_offset(b"abc"), 0);
        assert_eq!(ruler_format_group_body_offset(b"%("), 2);
        assert_eq!(ruler_format_group_body_offset(b"%-("), 3);
        assert_eq!(ruler_format_group_body_offset(b"%15(%l,%c%)"), 4);
        assert_eq!(ruler_format_group_body_offset(b"%-15(%l,%c%)"), 5);
        assert_eq!(ruler_format_group_body_offset(b"%015(x)"), 5);
        // Zero width fails `atoi != 0`, so `%0(` does not strip the prefix.
        assert_eq!(ruler_format_group_body_offset(b"%0(x)"), 0);
        assert_eq!(ruler_format_group_body_offset(b"%15x"), 0);

        assert_eq!(parse_all_ascii_digits_i32(b""), None);
        assert_eq!(parse_all_ascii_digits_i32(b"0"), Some(0));
        assert_eq!(parse_all_ascii_digits_i32(b"42"), Some(42));
        assert_eq!(parse_all_ascii_digits_i32(b"007"), Some(7));
        assert_eq!(parse_all_ascii_digits_i32(b"-5"), None);
        assert_eq!(parse_all_ascii_digits_i32(b"12a"), None);
        assert_eq!(parse_all_ascii_digits_i32(b" 12"), None);
    }

    #[test]
    fn stl_filetype_formatting_handles_lower_upper_and_bounds() {
        let mut buf = [0u8; 70];
        assert_eq!(format_stl_filetype_into(b"rust", false, &mut buf), Some(6));
        assert_eq!(&buf[..7], b"[rust]\0");

        assert_eq!(format_stl_filetype_into(b"rust", true, &mut buf), Some(5));
        assert_eq!(&buf[..6], b",RUST\0");

        assert_eq!(
            format_stl_filetype_into(&[b'a'; 66], false, &mut buf),
            Some(68)
        );
        assert_eq!(format_stl_filetype_into(&[b'a'; 67], false, &mut buf), None);
        assert_eq!(
            format_stl_filetype_into(&[b'a'; 67], true, &mut buf),
            Some(68)
        );
        assert_eq!(format_stl_filetype_into(&[b'a'; 68], true, &mut buf), None);
    }

    #[test]
    fn stl_postprocess_truncation_separator_highlight_and_click_helpers() {
        let ptr_at = core::ptr::without_provenance_mut::<u8>;
        let mk = |start: usize, minimum: i32, kind: i32| StatusItem {
            start: ptr_at(start),
            command: Some(c"Click".into()),
            minimum,
            maximum: 0,
            kind,
        };

        let mut items = [
            mk(10, 0, 0),
            mk(20, 3, 4),
            mk(30, 0, 10),
            mk(40, 0, 3),
            mk(50, -2, 8),
            mk(60, 7, 9),
        ];

        assert_eq!(find_stl_truncation_item(&items, 5), Some((7, ptr_at(30))));
        assert_eq!(
            find_stl_truncation_item(&items[..2], 5),
            Some((5, ptr_at(10)))
        );
        assert_eq!(find_stl_truncation_item(&[], 5), None);

        assert_eq!(find_stl_items_past_cutoff(&items, ptr_at(30)), Some(3));
        assert_eq!(find_stl_items_past_cutoff(&items, ptr_at(99)), None);

        let mut seps = [0i32; 6];
        assert_eq!(collect_stl_separators(&items, 5, &mut seps), 1);
        assert_eq!(seps[0], 8);
        assert_eq!(compute_separator_fill_plan(10, 21, 3), (3, 5));

        let mut hls = [HighlightRecord {
            start: core::ptr::null_mut(),
            user_highlight: 0,
            item: 0,
        }; 7];
        assert_eq!(collect_stl_highlights(&items, &mut hls), 1);
        assert_eq!(hls[0].start, ptr_at(20));
        assert_eq!(hls[0].user_highlight, 3);
        assert_eq!(hls[0].item, 0);
        assert!(hls[1].start.is_null());

        let clicks: Vec<ClickRecord> = stl_clicks(&items).collect();
        assert_eq!(clicks.len(), 2);
        assert_eq!(clicks[0].action, ClickAction::CloseTab(2));
        assert_eq!(
            clicks[1].action,
            ClickAction::Call {
                function: c"Click".into(),
                id: 7
            }
        );

        shift_stl_items_after_truncation(&mut items[2..], ptr_at(30), ptr_at(45), 15);
        assert_eq!(items[2].start, ptr_at(30));
        assert_eq!(items[3].start, ptr_at(30));
        assert_eq!(items[4].start, ptr_at(36));
        assert_eq!(items[5].start, ptr_at(46));
    }

    #[test]
    fn stl_close_group_collapse_and_literal_run_copy() {
        let ptr_at = core::ptr::without_provenance_mut::<u8>;
        let mk = |start: usize, minimum: i32, kind: i32| StatusItem {
            start: ptr_at(start),
            command: None,
            minimum,
            maximum: 0,
            kind,
        };

        let mut items = [
            mk(10, 5, 4), // initial highlight = 5
            mk(10, 0, 2), // group start (minimum == 0)
            mk(12, 9, 4), // inner highlight = 9
            mk(14, 5, 4), // restores highlight to 5
            mk(16, 1, 8), // tab click
        ];
        assert!(should_collapse_empty_group(&items, 1));
        collapse_empty_group_items(&mut items[2..], ptr_at(10));
        assert_eq!(items[2].kind, 1);
        assert_eq!(items[3].kind, 1);
        assert_eq!(items[4].start, ptr_at(10));

        // Non-empty visible item (`kind == 0`) inside group prevents collapse.
        items[2].kind = 0;
        assert!(!should_collapse_empty_group(&items, 1));

        let mut out = [0u8; 8];
        assert_eq!(copy_stl_literal_run(b"hello%world", &mut out), 5);
        assert_eq!(&out[..5], b"hello");
        assert_eq!(copy_stl_literal_run(b"0123456789", &mut out), 8);
        assert_eq!(&out, b"01234567");
        assert_eq!(copy_stl_literal_run(b"%f", &mut out), 0);
    }

    #[test]
    fn stl_truncate_shift_and_reeval_format_builders_are_pure_safe_rust() {
        let mut trunc = *b"abcdef\0";
        truncate_stl_slice_with_marker(&mut trunc, 3);
        assert_eq!(&trunc[..5], b"<def\0");

        let mut shift = *b"hi\0....";
        shift_stl_slice_right(&mut shift, 3, 2);
        assert_eq!(&shift[2..5], b"hi\0");

        let reeval = build_stl_reeval_format(b"pre:", b"%f", b":post");
        assert_eq!(reeval, b"pre:%f%}:post");
    }

    fn test_width_table() -> crate::unicode::CharTable {
        let mut chartab = [2u8; 256];
        chartab[0x20..0x7f].fill(0x11);
        chartab[0xa0..=0xff].fill(0x11);
        crate::unicode::CharTable::from_bytes(chartab)
    }

    #[test]
    fn stl_slice_width_tab_trim_ruler_clamp_and_hl_scan_are_pure_safe_rust() {
        let chartab = test_width_table();
        let table = crate::unicode::WidthTable {
            chartab: &chartab,
            intervals: &[],
            ambiguous: false,
            emoji: true,
        };

        assert_eq!(slice_character_cells_with(b"a", &table), 1);
        assert_eq!(slice_character_cells_with("界".as_bytes(), &table), 2);
        assert_eq!(slice_text_width_with(b"hello\0tail", &table, false), 5);
        assert_eq!(slice_text_width_with("a界b\0".as_bytes(), &table, false), 4);

        let (offset, w) = trim_tab_name_to_width_with(b"src/main.rs\0", 7, &table, false);
        assert_eq!(w, 7);
        assert_eq!(&b"src/main.rs\0"[offset..11], b"main.rs");

        let mut ruler = *b"10,5    All\0";
        clamp_ruler_buffer_width_with(&mut ruler, 2, 7, &table, false);
        assert_eq!(&ruler[..6], b"10,5 \0");

        assert_eq!(scan_stl_highlight_name(b"StatusLine#rest", b'#'), Some(10));
        assert_eq!(scan_stl_highlight_name(b"NoDelim", b'#'), None);
    }

    #[test]
    fn stl_output_item_close_group_and_postprocess_buf_are_pure_safe_rust() {
        let chartab = test_width_table();
        let table = crate::unicode::WidthTable {
            chartab: &chartab,
            intervals: &[],
            ambiguous: false,
            emoji: true,
        };
        let fill = u32::from_ne_bytes([b' ', 0, 0, 0]);

        // 1. `stl_output_item_buf_with`: truncation, padding, fillable spaces, and numbers.
        let mut guard = retired::StatusBuilderGuard::take();
        let state = guard.get_mut();
        state.current = 0;
        let mut out = [0u8; 64];
        let mut pos = 0usize;
        let mut prev_flag = false;
        let mut prev_item = false;
        let v_text = ItemValue {
            text: core::ptr::null_mut(),
            number: -1,
            base: 10,
            minimum: 6,
            maximum: 4,
            fold_sign: -1,
            option: b'f',
            flag: false,
            fillable: true,
            left_number: false,
            zero_pad: false,
        };
        assert!(stl_output_item_buf_with(
            StlOutputTarget {
                out_buf: &mut out,
                out_pos: &mut pos,
                fill,
                arabic: false,
            },
            state,
            StlOutputFlags {
                previous_flag: &mut prev_flag,
                previous_item: &mut prev_item,
            },
            &table,
            &v_text,
            Some(b"abcdef"),
        ));
        assert_eq!(&out[..pos], b"<   def");

        let v_num = ItemValue {
            text: core::ptr::null_mut(),
            number: 42,
            base: 10,
            minimum: 4,
            maximum: 10,
            fold_sign: -1,
            option: b'l',
            flag: false,
            fillable: false,
            left_number: true,
            zero_pad: true,
        };
        assert!(stl_output_item_buf_with(
            StlOutputTarget {
                out_buf: &mut out,
                out_pos: &mut pos,
                fill,
                arabic: false,
            },
            state,
            StlOutputFlags {
                previous_flag: &mut prev_flag,
                previous_item: &mut prev_item,
            },
            &table,
            &v_num,
            None,
        ));
        assert_eq!(&out[..pos], b"<   def0042");
        assert_eq!(state.current, 3);
        assert_eq!(state.items_mut()[2].kind, 3);

        // 2. `stl_close_group_buf_with`: right-padding a group shifts inner item starts.
        let mut grp_buf = *b"hi\0\0\0\0\0\0\0\0";
        let grp_ptr = grp_buf.as_mut_ptr();
        let mut grp_pos = 2usize;
        let mut grp_items = [
            StatusItem {
                start: grp_ptr,
                command: None,
                minimum: 5,
                maximum: 99,
                kind: 2,
            },
            StatusItem {
                start: grp_ptr,
                command: None,
                minimum: 0,
                maximum: 0,
                kind: 0,
            },
        ];
        stl_close_group_buf_with(
            &mut grp_buf,
            &mut grp_pos,
            &mut grp_items,
            0,
            grp_ptr,
            fill,
            (&table, false),
        );
        assert_eq!(grp_pos, 5);
        assert_eq!(&grp_buf[..5], b"   hi");
        assert_eq!(grp_items[1].start, grp_ptr.wrapping_add(3));

        // 3. `stl_postprocess_buf_with`: expands `%=` separator and collects highlights.
        let mut pp_buf = [0u8; 32];
        pp_buf[..5].copy_from_slice(b"abxy\0");
        let pp_ptr = pp_buf.as_mut_ptr();
        let mut pp_items = [
            StatusItem {
                start: pp_ptr,
                command: None,
                minimum: 0,
                maximum: 0,
                kind: 0,
            },
            StatusItem {
                start: pp_ptr.wrapping_add(2),
                command: None,
                minimum: 0,
                maximum: 0,
                kind: 3,
            },
            StatusItem {
                start: pp_ptr.wrapping_add(2),
                command: None,
                minimum: 2,
                maximum: 0,
                kind: 4,
            },
            StatusItem {
                start: pp_ptr.wrapping_add(2),
                command: None,
                minimum: 0,
                maximum: 0,
                kind: 0,
            },
        ];
        let mut seps = [0i32; 4];
        let mut hls = [HighlightRecord {
            start: core::ptr::null_mut(),
            user_highlight: 0,
            item: 0,
        }; 5];
        let outcome = stl_postprocess_buf_with(
            &mut pp_buf,
            &mut pp_items,
            StlPostprocessRecords {
                start: 0,
                separators: &mut seps,
                highlights: Some(&mut hls),
                clicks: None,
            },
            StlPostprocessParams {
                output_length: 4,
                maximum: 8,
                fill,
                is_statuscolumn: false,
                table: &table,
                arabic: false,
            },
        );
        assert_eq!(outcome.width, 8);
        assert_eq!(outcome.truncated_cut, None);
        assert_eq!(&pp_buf[..9], b"ab    xy\0");
        assert_eq!(hls[0].start, pp_ptr.wrapping_add(6));
        assert_eq!(hls[0].user_highlight, 2);
        assert!(hls[1].start.is_null());

        // 4. Statuscolumn does not truncate when `width > maximum` unless `width > MAXIMUM_STATUS_WIDTH`.
        let mut stc_buf = [0u8; 32];
        stc_buf[..13].copy_from_slice(b"JAVASCRIPT|\0\0");
        let mut stc_items = [];
        let mut stc_seps = [];
        let stc_outcome = stl_postprocess_buf_with(
            &mut stc_buf,
            &mut stc_items,
            StlPostprocessRecords {
                start: 0,
                separators: &mut stc_seps,
                highlights: None,
                clicks: None,
            },
            StlPostprocessParams {
                output_length: 11,
                maximum: 9,
                fill,
                is_statuscolumn: true,
                table: &table,
                arabic: false,
            },
        );
        assert_eq!(stc_outcome.width, 11);
        assert_eq!(stc_outcome.truncated_cut, None);
        assert_eq!(&stc_buf[..12], b"JAVASCRIPT|\0");
    }
}
