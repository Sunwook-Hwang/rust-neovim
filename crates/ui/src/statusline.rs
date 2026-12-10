//! Status-line rendering borrows native strings, click arrays and screen storage.
pub use crate::value::abi_types::ClickDefinition;
#[inline(always)]
fn grid_host() -> *const crate::grid::controller::GridCtl {
    &crate::grid::controller::GridCtl
}
use crate::screen::Screen;
use crate::value::window::host::{
    buffers_live_iter, curbuf_live, curtab_live, curwin_live, firstwin_live, is_window_aucmd,
    tabpages_live_iter, topframe_live,
};
use core::{ffi::c_void, ptr};
use reovim_state::typed_refs::{
    BufferRef, FieldOffset, LiveWindow, WindowRef, WindowTag, buf, win,
};
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ClickRecord {
    pub definition: ClickDefinition,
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
    pub signs: *mut crate::decoration::SignTextAttrs,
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
            signs: ptr::null_mut(),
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
/// `offsetof(win_T, w_p_lcs_chars.tab1)`
pub(crate) const LIST_TAB_CHARACTER: usize = 220;
const WIN_LIST_TAB_CHAR: FieldOffset<WindowTag, u32> = FieldOffset::new(LIST_TAB_CHARACTER);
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
    pub(crate) fn wildmenu_showing() -> *const i32 {
        crate::startup::globals_retired::wild_menu_showing
            .get()
            .cast_const()
            .cast()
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
    pub(crate) fn tabline() -> *const *mut u8 {
        crate::startup::globals_retired::p_tal
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn statusline() -> *const *mut u8 {
        crate::startup::globals_retired::p_stl
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn ruler_format() -> *const *mut u8 {
        crate::startup::globals_retired::p_ruf
            .get()
            .cast_const()
            .cast()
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
    #[inline(always)]
    pub(crate) fn message_view() -> *mut c_void {
        crate::startup::globals_retired::msg_grid_adj.get().cast()
    }
    pub(crate) use retired::reovim_status_global_attribute as global_attribute;
    #[inline(always)]
    pub(super) fn builder() -> *mut retired::StatusBuilder {
        retired::builder_ptr()
    }
    #[inline(always)]
    pub(crate) fn redraw_forbidden() -> *mut bool {
        crate::startup::globals_retired::redraw_not_allowed
            .get()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn typed_key() -> *mut bool {
        crate::startup::globals_retired::KeyTyped.get().cast()
    }
    #[inline(always)]
    pub(crate) fn message_error_count() -> *const i32 {
        crate::startup::globals_retired::did_emsg
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn lines() -> *const crate::drawline::LineDeps {
        (&raw const crate::drawline::retired::reovim_line_host).cast()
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
    pub(crate) fn terminal_colors() -> *const i32 {
        crate::startup::globals_retired::t_colors
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn tab_groups() -> [i32; 3] {
        [52, 53, 23]
    }
    #[inline(always)]
    pub(crate) fn showcmd_buffer() -> *const u8 {
        crate::startup::globals_retired::showcmd_buf
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn path_flags() -> u32 {
        retired::PATH_FLAGS
    }
    #[inline(always)]
    pub(crate) fn path_alpha() -> crate::paths::Alpha {
        crate::ffi::libc_ext::isalpha
    }
    #[inline]
    pub(crate) fn virtual_column(win: reovim_state::typed_refs::WindowRef, out: &mut i32) {
        // SAFETY: `win` is a live `WindowRef` and `out` is a writable virtual-column output slot.
        unsafe {
            let raw = win.as_ptr();
            let pos = raw
                .cast::<u8>()
                .add(crate::value::window::host::win_cursor())
                .cast();
            crate::cursor::plines::reovim_getvvcol(
                raw,
                pos,
                core::ptr::null_mut(),
                out,
                core::ptr::null_mut(),
            )
        }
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
        i32::from(table.chartab[first as usize] & 7)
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

/// # Safety
/// Caller passes a valid NUL-terminated UTF-8 string and live options host.
pub(crate) unsafe fn string_width(text: *const u8) -> i32 {
    if text.is_null() {
        return 0;
    }
    // SAFETY: Caller passes a valid NUL-terminated UTF-8 string and live arabic/bidi options.
    let (bytes, arabic) = unsafe {
        (
            core::ffi::CStr::from_ptr(text.cast()).to_bytes(),
            *crate::options::host::arabic_shape() != 0
                && *crate::options::host::terminal_bidi() == 0,
        )
    };
    slice_text_width(bytes, arabic)
}

pub(crate) fn slice_cluster_cells(bytes: &[u8]) -> i32 {
    crate::grid::controller::with_width_table(|table| {
        crate::grid::controller::slice_ptr2cells(bytes, table)
    })
}
const _: () = {
    use crate::{allocation::Arena as AllocationArena, ui::Arena as UiArena};
    use core::mem::{align_of, offset_of, size_of};
    assert!(size_of::<AllocationArena>() == size_of::<UiArena>());
    assert!(align_of::<AllocationArena>() == align_of::<UiArena>());
    assert!(offset_of!(AllocationArena, block) == offset_of!(UiArena, current_block));
    assert!(offset_of!(AllocationArena, position) == offset_of!(UiArena, position));
    assert!(offset_of!(AllocationArena, size) == offset_of!(UiArena, size));
};
fn finish_arena(arena: &mut crate::ui::Arena) {
    // SAFETY: `arena` is a live `UiArena` with layout verified identical to `AllocationArena`.
    unsafe {
        // Both borrowed repr(C) views describe the Native Arena storage.
        let memory =
            crate::allocation::reovim_arena_finish((arena as *mut crate::ui::Arena).cast());
        crate::allocation::reovim_arena_mem_free(memory);
    }
}
fn number_value(number: i64) -> crate::value::Value {
    crate::value::Value {
        kind: 1,
        lock: 0,
        data: crate::value::Payload { number },
    }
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
/// builder and `reovim_vsnprintf_typval` FFI call in `reovim_stl_output_item`.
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
export!(reovim_stl_clear_click_defs, (definitions: *mut ClickDefinition, size: usize) -> (), {
    if !definitions.is_null() && size > 0 {
        let defs = core::slice::from_raw_parts_mut(definitions, size);
        for i in 0..defs.len() {
            if i == 0 || defs[i].function != defs[i - 1].function {
                crate::allocation::reovim_xfree(defs[i].function.cast());
            }
        }
        defs.fill(ClickDefinition { kind: 0, tab: 0, function: ptr::null_mut() });
    }
});
export!(reovim_stl_alloc_click_defs, (definitions: *mut ClickDefinition, width: i32, size: *mut usize) -> *mut ClickDefinition, {
    if *size < width as usize {
        crate::allocation::reovim_xfree(definitions.cast());
        *size = width as usize;
        crate::allocation::reovim_xcalloc(*size, core::mem::size_of::<ClickDefinition>()).cast()
    } else { definitions }
});
export!(reovim_stl_fill_click_defs, (definitions: *mut ClickDefinition, records: *mut ClickRecord, buffer: *const u8, width: i32, tabline: bool) -> (), {
    if definitions.is_null() { return; }
    let defs = if width > 0 {
        core::slice::from_raw_parts_mut(definitions, width as usize)
    } else {
        &mut []
    };
    let arabic = *crate::options::host::arabic_shape() != 0
        && *crate::options::host::terminal_bidi() == 0;
    let mut column = 0;
    let mut length = 0;
    let mut cur_ptr = buffer;
    let mut current = ClickDefinition { kind: 0, tab: 0, function: ptr::null_mut() };
    let mut record = records;
    while !(*record).start.is_null() {
        let span_len = (*record).start.offset_from(cur_ptr).max(0) as usize;
        let span = core::slice::from_raw_parts(cur_ptr, span_len);
        length += slice_text_width(span, arabic);
        debug_assert!(length <= width);
        if column < length {
            let end = (length as usize).min(defs.len());
            if (column as usize) < end {
                defs[column as usize..end].fill(current);
            }
            column = length;
        } else { crate::allocation::reovim_xfree(current.function.cast()); }
        cur_ptr = (*record).start;
        current = (*record).definition;
        if !tabline && !matches!(current.kind, 0 | 3) { current.kind = 0; }
        record = record.add(1);
    }
    if column < width {
        let end = (width as usize).min(defs.len());
        if (column as usize) < end {
            defs[column as usize..end].fill(current);
        }
    } else { crate::allocation::reovim_xfree(current.function.cast()); }
});
/// Pure Safe Rust check whether `win` is horizontally connected to a sibling frame
/// (`stl_connected`: true when some ancestor frame has a next non-column sibling).
fn is_window_connected(w: LiveWindow<'_>) -> bool {
    let mut frame = w.frame();
    while let Some(fr) = frame {
        let Some(parent) = fr.parent() else {
            break;
        };
        if parent.layout_raw() == crate::screen::FRAME_COL as u8 {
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
fn should_redraw_winbar(w: LiveWindow<'_>, lazyredraw: i32, global_winbar: &[u8]) -> bool {
    w.bar_height() != 0
        && crate::screen::reovim_redrawing(lazyredraw, reovim_base::editor_globals::do_redraw())
        && (!global_winbar.is_empty() || !w.read_cstr_bytes(win::WINBAR).is_empty())
}

export!(reovim_stl_connected, (win: *mut c_void) -> bool, {
    is_window_connected(WindowRef::from_raw_unchecked(win).as_live())
});
export!(reovim_get_trans_bufname, (buffer: *mut c_void) -> (), {
    let spname = crate::value::window::reovim_buf_spname(buffer);
    if !spname.is_null() {
        crate::text::reovim_text_strlcpy(status_hf::name_buffer(), spname, NAME_CAPACITY);
    } else {
        let buf_live = BufferRef::from_raw_unchecked(buffer).as_live();
        retired::reovim_status_home_replace(buffer, buf_live.read(buf::FNAME).cast_const(), status_hf::name_buffer(), NAME_CAPACITY, true);
    }
    crate::value::expression::text::reovim_trans_characters(status_hf::name_buffer(), NAME_CAPACITY as i32);
});
export!(reovim_fillchar_status, (group: *mut i32, win: *mut c_void) -> u32, {
    let win_live = WindowRef::from_raw_unchecked(win).as_live();
    if curwin_live().is_some_and(|cw| cw.as_ptr() == win) {
        *group = ACTIVE_HIGHLIGHT; win_live.read(WIN_FILL_ACTIVE)
    } else { *group = INACTIVE_HIGHLIGHT; win_live.read(WIN_FILL_INACTIVE) }
});
export!(reovim_redraw_custom_statusline, (win: *mut c_void) -> (), {
    if status_hf::custom_busy() { return; }
    status_hf::set_custom_busy(true);
    reovim_win_redr_custom(win, false, false, false);
    status_hf::set_custom_busy(false);
});
export!(reovim_win_redr_winbar, (win: *mut c_void) -> (), {
    if status_hf::winbar_busy() { return; }
    status_hf::set_winbar_busy(true);
    let win_live = WindowRef::from_raw_unchecked(win).as_live();
    let global_winbar = core::ffi::CStr::from_ptr((*crate::value::window::host::winbar()).cast()).to_bytes();
    if should_redraw_winbar(win_live, *(*status_hf::screen()).lazyredraw(), global_winbar) {
        reovim_win_redr_custom(win, true, false, false);
    }
    status_hf::set_winbar_busy(false);
});
export!(reovim_win_redr_status, (win: *mut c_void) -> (), {
    let s = &*status_hf::screen();
    let global = crate::value::window::reovim_global_stl_height() > 0;
    if status_hf::status_busy() || (*status_hf::wildmenu_showing() != 0 && !crate::ui::reovim_ui_has(3)) { return; }
    status_hf::set_status_busy(true);
    let mut win_mut = WindowRef::from_raw_unchecked(win).as_live_mut();
    win_mut.set_redr_status(false);
    let win_live = win_mut.as_ref();
    let is_curwin = curwin_live().is_some_and(|cw| cw.as_ptr() == win);
    if win_live.status_height() == 0 && !(global && is_curwin) {
        reovim_base::editor_globals::set_redraw_cmdline(true);
    } else if !crate::screen::reovim_redrawing(*s.lazyredraw(), reovim_base::editor_globals::do_redraw()) {
        win_mut.set_redr_status(true);
    } else if !win_live.read_cstr_bytes(win::STATUSLINE).is_empty() || !win_live.is_floating()
        || (global && is_curwin) {
        reovim_redraw_custom_statusline(win);
    }
    let mut group = SEPARATOR_HIGHLIGHT;
    let win_live = WindowRef::from_raw_unchecked(win).as_live();
    if win_live.vsep() != 0 && win_live.status_height() != 0 && crate::screen::reovim_redrawing(*s.lazyredraw(), reovim_base::editor_globals::do_redraw()) {
        let character = if is_window_connected(win_live) { reovim_fillchar_status(&mut group, win) }
            else { win_live.read(WIN_FILL_VERTICAL) };
        let attr = crate::screen::retired::reovim_screen_window_highlight(win, group);
        crate::grid::controller::abi::reovim_grid_grid_line_start((s.default_view().cast_mut()).cast(), win_live.row() + win_live.height());
        crate::grid::controller::abi::reovim_grid_grid_line_put_schar(win_live.col() + win_live.width(), character, attr);
        crate::grid::controller::abi::reovim_grid_grid_line_flush();
    }
    status_hf::set_status_busy(false);
});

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
        crate::value::expression::evaluator::vars::reovim_vars_set_number(status_hf::line_variable(), line as i64);
        crate::value::expression::evaluator::vars::reovim_vars_set_number(status_hf::relative_line_variable(), relative as i64);
    }
    let mut records = ptr::null_mut();
    let src = win_live.read_cstr_bytes(win::STATUSCOLUMN);
    let mut format_guard = StatuscolFormatGuard::take();
    let format_buf = format_guard.get_mut();
    format_buf.clear();
    format_buf.extend_from_slice(src);
    format_buf.push(0);
    let width = reovim_build_stl_str_hl(win, buffer, NAME_CAPACITY, format_buf.as_mut_ptr(), STATUSCOLUMN_OPTION, LOCAL_OPTION,
        0, (*column).width, ptr::addr_of_mut!((*column).highlights), ptr::null_mut(),
        if fill_click { &mut records } else { ptr::null_mut() }, column);
    drop(format_guard);
    if fill_click {
        let mut win_mut = WindowRef::from_raw_unchecked(win).as_live_mut();
        let definitions = win_mut.read(win::STATUSCOL_CLICK).cast::<ClickDefinition>();
        reovim_stl_clear_click_defs(definitions, win_mut.read(win::STATUSCOL_CLICK_SIZE));
        let definitions = reovim_stl_alloc_click_defs(definitions, width, win_mut.field_ptr(win::STATUSCOL_CLICK_SIZE));
        win_mut.write(win::STATUSCOL_CLICK, definitions.cast());
        reovim_stl_fill_click_defs(definitions, records, buffer, width, false);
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

export!(reovim_win_redr_custom, (win: *mut c_void, draw_winbar: bool, draw_ruler: bool, ui_event: bool) -> (), {
    use crate::decoration::{ApiArray, ApiData, ApiObject, ApiString};
    let screen = &*status_hf::screen();
    let global = crate::value::window::reovim_global_stl_height() > 0;
    let win_opt = WindowRef::from_raw(win).map(|w| w.as_live());
    let mut grid = if let Some(wl) = win_opt && wl.is_floating() && !global {
        wl.field_ptr(win::GRID)
    } else { screen.default_grid().cast() };
    if status_hf::render_busy() { return; }
    status_hf::set_render_busy(true);
    let mut column = 0;
    let mut scope = 0;
    let mut row;
    let mut width;
    let mut group;
    let mut fill;
    let attribute;
    let mut format;
    let option;
    if let Some(win_live) = win_opt {
        if draw_winbar {
            option = status_hf::option_indices()[1];
            let local = win_live.read(win::WINBAR);
            format = if *local != 0 { local } else { *crate::value::window::host::winbar() };
            scope = if *local != 0 { LOCAL_OPTION } else { 0 };
            row = -1;
            grid = crate::grid::controller::grid_adjust(win_live.field_ptr(win::GRIDVIEW).cast(), &mut row, &mut column).cast();
            if row < 0 { status_hf::set_render_busy(false); return; }
            fill = win_live.read(WIN_BAR_CHAR);
            group = if win == *crate::value::window::host::current_win() { status_hf::groups()[1] } else { status_hf::groups()[2] };
            attribute = crate::screen::retired::reovim_screen_window_highlight(win, group);
            width = win_live.read(win::VIEW_WIDTH);
            reovim_stl_clear_click_defs(win_live.read(win::BAR_CLICK).cast(), win_live.read(win::BAR_CLICK_SIZE));
            let mut win_mut = WindowRef::from_raw_unchecked(win).as_live_mut();
            let new_defs = reovim_stl_alloc_click_defs(
                win_mut.as_ref().read(win::BAR_CLICK).cast(),
                width,
                win_mut.field_ptr(win::BAR_CLICK_SIZE),
            );
            win_mut.write(win::BAR_CLICK, new_defs.cast());
        } else {
            let in_status = win_live.read(win::STATUS_HEIGHT) != 0 || global;
            if win_live.is_floating() && !global && !draw_ruler {
                row = win_live.read(win::ROW_OFFSET) + win_live.read(win::VIEW_HEIGHT);
                column = win_live.read(win::COL_OFFSET);
                width = win_live.read(win::VIEW_WIDTH);
            } else {
                row = if global { *screen.rows() - *crate::value::window::host::command_height() as i32 - 1 }
                    else { win_live.read(win::ROW) + win_live.read(win::HEIGHT) };
                width = if in_status && !global { win_live.read(win::WIDTH) } else { *screen.columns() };
            }
            group = 0;
            fill = reovim_fillchar_status(&mut group, win);
            reovim_stl_clear_click_defs(win_live.read(win::STATUS_CLICK).cast(), win_live.read(win::STATUS_CLICK_SIZE));
            let mut win_mut = WindowRef::from_raw_unchecked(win).as_live_mut();
            let new_defs = reovim_stl_alloc_click_defs(
                win_mut.as_ref().read(win::STATUS_CLICK).cast(),
                width,
                win_mut.field_ptr(win::STATUS_CLICK_SIZE),
            );
            win_mut.write(win::STATUS_CLICK, new_defs.cast());
            if draw_ruler {
                format = *status_hf::ruler_format();
                option = status_hf::option_indices()[2];
                let format_bytes = core::ffi::CStr::from_ptr(format.cast()).to_bytes();
                format = format.add(ruler_format_group_body_offset(format_bytes));
                column = (reovim_base::editor_globals::ru_col() - (*screen.columns() - width)).max((width + 1) / 2);
                width -= column;
                if !in_status {
                    row = *screen.rows() - 1;
                    grid = crate::grid::controller::grid_adjust(status_hf::message_view().cast(), &mut row, &mut column).cast();
                    width -= 1;
                    fill = u32::from_ne_bytes([b' ', 0, 0, 0]);
                    group = status_hf::groups()[3];
                }
            } else {
                option = status_hf::option_indices()[3];
                let local = win_live.read(win::STATUSLINE);
                format = if *local != 0 { local } else { *status_hf::statusline() };
                scope = if *local != 0 { LOCAL_OPTION } else { 0 };
            }
            attribute = crate::screen::retired::reovim_screen_window_highlight(win, group);
            if !win_live.is_floating() && in_status && !global { column += win_live.read(win::COL); }
        }
    } else {
        format = *status_hf::tabline();
        row = 0;
        fill = u32::from_ne_bytes([b' ', 0, 0, 0]);
        group = status_hf::groups()[0];
        attribute = status_hf::global_attribute(group);
        width = *screen.columns();
        option = status_hf::option_indices()[0];
    }
    if width <= 0 { status_hf::set_render_busy(false); return; }
    let evaluation_window = if win.is_null() {
        curwin_live().map_or(ptr::null_mut(), |w| w.as_ptr())
    } else {
        win
    };
    let mut eval_win_mut = WindowRef::from_raw_unchecked(evaluation_window).as_live_mut();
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
    let mut clicks = ptr::null_mut();
    reovim_build_stl_str_hl(evaluation_window, scratch.buffer.as_mut_ptr(), scratch.buffer.len(), scratch.format_buf.as_mut_ptr(), option, scope,
        fill, width, &mut highlights, ptr::null_mut(), &mut clicks, ptr::null_mut());
    WindowRef::from_raw_unchecked(evaluation_window)
        .as_live_mut()
        .write(win::CURSORBIND, saved_cursorbind);
    let buffer = scratch.buffer.as_slice();
    let length = buffer.iter().position(|&b| b == 0).unwrap_or(buffer.len());
    let start_column = column;
    if !ui_event { crate::grid::controller::abi::reovim_grid_screengrid_line_start(grid.cast(), row, 0); }
    let mut current_attribute = attribute;
    let mut current_group = group;
    let mut records = highlights;
    let mut text_pos = 0usize;
    let buf_base = buffer.as_ptr() as usize;
    if ui_event {
        scratch.ui_strings.clear();
        scratch.ui_spans.clear();
    }
    loop {
        let rec = *records;
        let end_pos = if rec.start.is_null() {
            length
        } else {
            (rec.start as usize).saturating_sub(buf_base).min(length)
        };
        let text_length = end_pos.saturating_sub(text_pos) as i32;
        let source = if text_pos >= length { c"".as_ptr().cast() } else { buffer[text_pos..].as_ptr() };
        let size = crate::value::expression::text::reovim_transstr_buf(source, text_length as isize, scratch.translated.as_mut_ptr(), scratch.translated.len(), true);
        if !ui_event { column += crate::grid::controller::abi::reovim_grid_grid_line_puts(column, scratch.translated.as_ptr(), size as i32, current_attribute); }
        else {
            let start = scratch.ui_strings.len();
            scratch.ui_strings.extend_from_slice(&scratch.translated[..size]);
            scratch.ui_strings.push(0);
            scratch.ui_spans.push((current_attribute, start, size, current_group));
        }
        if rec.start.is_null() { break; }
        text_pos = end_pos;
        if rec.user_highlight == 0 {
            current_attribute = attribute; current_group = group;
        } else if rec.user_highlight < 0 {
            let new = crate::highlight_group::boundary::reovim_group_syn_id2attr(-rec.user_highlight);
            current_attribute = if rec.item == b'$' as i32 { crate::highlight::core::hl_combine_attr(current_attribute, new) } else { new };
            current_group = -rec.user_highlight;
        } else {
            let attributes = if let Some(wl) = win_opt && win != *crate::value::window::host::current_win() && wl.read(win::STATUS_HEIGHT) != 0 {
                crate::highlight_group::inactive_attributes()
            } else { crate::highlight_group::user_attributes() };
            let mut name = *b"User0";
            name[4] = (rec.user_highlight as u8).wrapping_add(b'0');
            current_attribute = *attributes.add((rec.user_highlight - 1) as usize);
            current_group = crate::highlight_group::reovim_syn_name2id_len(name.as_ptr(), name.len());
        }
        if current_attribute != attribute { current_attribute = crate::highlight::core::hl_combine_attr(attribute, current_attribute); }
        records = records.add(1);
    }
    if ui_event {
        scratch.ui_chunks.clear();
        scratch.ui_chunks.reserve(scratch.ui_spans.len());
        let strings_base = scratch.ui_strings.as_mut_ptr();
        for &(attr, start, size, grp) in &scratch.ui_spans {
            scratch.ui_chunks.push([
                ApiObject { kind: 2, data: ApiData { integer: attr as i64 } },
                ApiObject { kind: 4, data: ApiData { string: ApiString { data: strings_base.add(start), size } } },
                ApiObject { kind: 2, data: ApiData { integer: grp as i64 } },
            ]);
        }
        scratch.ui_content.clear();
        scratch.ui_content.reserve(scratch.ui_chunks.len());
        for chunk in &mut scratch.ui_chunks {
            scratch.ui_content.push(ApiObject {
                kind: 5,
                data: ApiData { array: ApiArray { size: 3, capacity: 3, items: chunk.as_mut_ptr() } },
            });
        }
        crate::ui::retired::ui_call_msg_ruler(ApiArray {
            size: scratch.ui_content.len(),
            capacity: scratch.ui_content.capacity(),
            items: scratch.ui_content.as_mut_ptr(),
        });
        status_hf::set_external_ruler(true);
    } else {
        crate::grid::controller::abi::reovim_grid_grid_line_fill(column, start_column + width, fill, current_attribute);
        crate::grid::controller::abi::reovim_grid_grid_line_flush();
        let definitions = if let Some(wl) = win_opt {
            if draw_winbar { wl.read(win::BAR_CLICK).cast() } else { wl.read(win::STATUS_CLICK).cast() }
        } else {
            (*screen.tab_click_definitions()).cast()
        };
        reovim_stl_fill_click_defs(definitions, clicks, buffer.as_ptr(), width, win.is_null());
    }
    status_hf::set_render_busy(false);
});

export!(reovim_ui_ext_tabline_update, () -> (), {
    use crate::decoration::{ApiData, ApiObject, ApiPair, ApiString};
    let mut arena = crate::ui::Arena { current_block: ptr::null_mut(), position: 0, size: 0 };
    let arena_pointer = ptr::addr_of_mut!(arena);
    let count = tabpages_live_iter().count();
    let mut tabs = crate::api::incoming::reovim_api_direct_arena_array(arena_pointer.cast(), count);
    let cur_tab_ptr = curtab_live().map_or(ptr::null_mut(), |t| t.as_ptr());
    let cur_win = curwin_live();
    for tab in tabpages_live_iter() {
        let mut info = crate::api::incoming::reovim_api_direct_arena_dict(arena_pointer.cast(), 2);
        info.items.write(ApiPair {
            key: ApiString { data: c"tab".as_ptr().cast_mut().cast(), size: 3 },
            value: ApiObject { kind: 10, data: ApiData { integer: tab.handle() as i64 } },
        });
        let win = if tab.as_ptr() == cur_tab_ptr { cur_win } else { tab.current_win() };
        if let Some(w) = win && let Some(b) = w.buffer() {
            reovim_get_trans_bufname(b.as_ptr());
        }
        let name = crate::decoration_retired::arena_text(arena_pointer.cast(), status_hf::name_buffer());
        info.items.add(1).write(ApiPair {
            key: ApiString { data: c"name".as_ptr().cast_mut().cast(), size: 4 }, value: name,
        });
        info.size = 2;
        tabs.items.add(tabs.size).write(ApiObject { kind: 6, data: ApiData { dict: info } });
        tabs.size += 1;
    }
    let count = buffers_live_iter().filter(|b| b.read(buf::LISTED) != 0).count();
    let mut buffers = crate::api::incoming::reovim_api_direct_arena_array(arena_pointer.cast(), count);
    for buffer in buffers_live_iter().filter(|b| b.read(buf::LISTED) != 0) {
        let mut info = crate::api::incoming::reovim_api_direct_arena_dict(arena_pointer.cast(), 2);
        info.items.write(ApiPair {
            key: ApiString { data: c"buffer".as_ptr().cast_mut().cast(), size: 6 },
            value: ApiObject { kind: 8, data: ApiData { integer: buffer.number() as i64 } },
        });
        reovim_get_trans_bufname(buffer.as_ptr());
        let name = crate::decoration_retired::arena_text(arena_pointer.cast(), status_hf::name_buffer());
        info.items.add(1).write(ApiPair {
            key: ApiString { data: c"name".as_ptr().cast_mut().cast(), size: 4 }, value: name,
        });
        info.size = 2;
        buffers.items.add(buffers.size).write(ApiObject { kind: 6, data: ApiData { dict: info } });
        buffers.size += 1;
    }
    retired::reovim_status_tabline_event(
        curtab_live().map_or(0, |t| t.handle()) as i64,
        tabs,
        curbuf_live().map_or(0, |b| b.number()) as i64,
        buffers,
    );
    finish_arena(&mut *arena_pointer);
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

export!(reovim_draw_tabline, () -> (), {
    let s = &*status_hf::screen();
    let inactive = status_hf::global_attribute(status_hf::tab_groups()[0]);
    let fill_attr = status_hf::global_attribute(status_hf::groups()[0]);
    let separators = *status_hf::terminal_colors() < 8;
    if (*s.default_grid()).chars.is_null() { return; }
    reovim_base::editor_globals::set_redraw_tabline(false);
    if crate::ui::reovim_ui_has(2) { reovim_ui_ext_tabline_update(); return; }
    if crate::value::window::reovim_tabline_height() < 1 { return; }
    debug_assert!(reovim_base::editor_globals::tab_page_click_defs_size() >= *s.columns() as usize);
    reovim_stl_clear_click_defs((*s.tab_click_definitions()).cast(), reovim_base::editor_globals::tab_page_click_defs_size());
    if **status_hf::tabline() != 0 {
        reovim_win_redr_custom(ptr::null_mut(), false, false, false);
    } else {
        let total_tabs = tabpages_live_iter().count() as i32;
        let mut column = 0;
        let cols = *s.columns();
        let arabic = *crate::options::host::arabic_shape() != 0
            && *crate::options::host::terminal_bidi() == 0;
        let click_defs = core::slice::from_raw_parts_mut(
            (*s.tab_click_definitions()).cast::<ClickDefinition>(),
            reovim_base::editor_globals::tab_page_click_defs_size(),
        );
        crate::grid::controller::abi::reovim_grid_grid_line_start((s.default_view().cast_mut()).cast(), 0);
        let tab_width = (if total_tabs > 0 { (cols - 1 + total_tabs / 2) / total_tabs } else { 0 }).max(6);
        let mut attr = inactive;
        let mut count = 0;
        let cur_tab_ptr = curtab_live().map_or(ptr::null_mut(), |t| t.as_ptr());
        let topframe_ptr = topframe_live().map_or(ptr::null_mut(), |f| f.as_ptr());
        for tab in tabpages_live_iter() {
            if column >= cols - 4 { break; }
            let start = column;
            let (current_window_live, mut win_opt) = if tab.as_ptr() == cur_tab_ptr {
                (curwin_live(), firstwin_live())
            } else {
                (tab.current_win(), tab.first_win())
            };
            let current_window = current_window_live.map_or(ptr::null_mut(), |w| w.as_ptr());
            let is_topframe = tab.frame().is_some_and(|f| f.as_ptr() == topframe_ptr);
            if is_topframe { attr = crate::screen::retired::reovim_screen_window_highlight(current_window, status_hf::tab_groups()[1]); }
            if separators && column > 0 { crate::grid::controller::abi::reovim_grid_grid_line_put_schar(column, u32::from_ne_bytes([b'|', 0, 0, 0]), attr); column += 1; }
            if !is_topframe { attr = crate::screen::retired::reovim_screen_window_highlight(current_window, status_hf::tab_groups()[0]); }
            crate::grid::controller::abi::reovim_grid_grid_line_put_schar(column, u32::from_ne_bytes([b' ', 0, 0, 0]), attr); column += 1;
            let mut modified = false;
            let mut windows = 0;
            while let Some(w) = win_opt {
                if w.is_focusable() && !w.is_hidden() {
                    windows += 1;
                    if let Some(b) = w.buffer()
                        && crate::value::window::eval_retired::reovim_window_buffer_changed(b.as_ptr())
                    {
                        modified = true;
                    }
                }
                win_opt = w.next();
            }
            if modified || windows > 1 {
                if windows > 1 {
                    let length = format_count(core::slice::from_raw_parts_mut(status_hf::name_buffer(), NAME_CAPACITY), windows);
                    if column + length >= cols - 3 { break; }
                    crate::grid::controller::abi::reovim_grid_grid_line_puts(column, status_hf::name_buffer(), length,
                        crate::highlight::core::hl_combine_attr(attr, crate::screen::retired::reovim_screen_window_highlight(current_window, status_hf::tab_groups()[2])));
                    column += length;
                }
                if modified { crate::grid::controller::abi::reovim_grid_grid_line_put_schar(column, u32::from_ne_bytes([b'+', 0, 0, 0]), attr); column += 1; }
                crate::grid::controller::abi::reovim_grid_grid_line_put_schar(column, u32::from_ne_bytes([b' ', 0, 0, 0]), attr); column += 1;
            }
            let room = start - column + tab_width - 1;
            if room > 0 {
                if let Some(b) = current_window_live.and_then(LiveWindow::buffer) {
                    reovim_get_trans_bufname(b.as_ptr());
                }
                crate::paths::reovim_path_shorten_dir(
                    status_hf::name_buffer(),
                    1,
                    status_hf::path_flags(),
                    status_hf::path_alpha(),
                    crate::options::retired::utf8proc_grapheme_break_stateful,
                    arabic,
                );
                let name_bytes = core::ffi::CStr::from_ptr(status_hf::name_buffer().cast()).to_bytes_with_nul();
                let (name_offset, mut length) = trim_tab_name_to_width(name_bytes, room, arabic);
                length = length.min(cols - column - 1);
                crate::grid::controller::abi::reovim_grid_grid_line_puts(column, name_bytes[name_offset..].as_ptr(), -1, attr);
                column += length;
            }
            crate::grid::controller::abi::reovim_grid_grid_line_put_schar(column, u32::from_ne_bytes([b' ', 0, 0, 0]), attr); column += 1;
            count += 1;
            let click_end = (column as usize).min(click_defs.len());
            if (start as usize) < click_end {
                click_defs[start as usize..click_end].fill(ClickDefinition { kind: 1, tab: count, function: ptr::null_mut() });
            }
        }
        let cols_end = (cols as usize).min(click_defs.len());
        if (column as usize) < cols_end {
            click_defs[column as usize..cols_end].fill(ClickDefinition { kind: 1, tab: 0, function: ptr::null_mut() });
        }
        crate::grid::controller::abi::reovim_grid_grid_line_fill(column, cols, u32::from_ne_bytes([if separators { b'_' } else { b' ' }, 0, 0, 0]), fill_attr);
        if *s.showcmd() != 0 && **s.showcmd_location() == b't' {
            let size = 10.min(cols - column - i32::from(count > 1) * 3);
            if size > 0 { crate::grid::controller::abi::reovim_grid_grid_line_puts(cols - size - i32::from(count > 1) * 2, status_hf::showcmd_buffer(), size, inactive); }
        }
        if count > 1 {
            crate::grid::controller::abi::reovim_grid_grid_line_put_schar(cols - 1, u32::from_ne_bytes([b'X', 0, 0, 0]), inactive);
            click_defs[(cols - 1) as usize] = ClickDefinition { kind: 2, tab: 999, function: ptr::null_mut() };
        }
        crate::grid::controller::abi::reovim_grid_grid_line_flush();
    }
    reovim_base::editor_globals::set_redraw_tabline(false);
});

export!(reovim_redraw_ruler, () -> (), {
    use crate::decoration::{ApiArray, ApiData, ApiObject, ApiString};
    let s = &*status_hf::screen();
    let win = if let Some(cw) = curwin_live()
        && !is_window_aucmd(cw)
        && cw.status_height() == 0
    {
        cw.as_ptr()
    } else {
        crate::value::window::reovim_lastwin_nofloating(ptr::null_mut())
    };
    let win_live = WindowRef::from_raw_unchecked(win).as_live();
    let global = crate::value::window::reovim_global_stl_height() > 0;
    if *s.ruler() == 0 || win_live.status_height() > 0 || global
        || (*crate::value::window::host::command_height() == 0 && !crate::ui::reovim_ui_has(4)) {
        if status_hf::external_ruler() && crate::ui::reovim_ui_has(4) {
            crate::ui::retired::ui_call_msg_ruler(ApiArray { size: 0, capacity: 0, items: ptr::null_mut() });
            status_hf::set_external_ruler(false);
        } else if status_hf::ruler_column_drawn() > 0 {
            reovim_base::editor_globals::set_msg_col(status_hf::ruler_column_drawn());
            reovim_base::editor_globals::set_msg_row(*s.rows() - 1);
            crate::message::reovim_msg_clr_eos();
        }
        status_hf::set_ruler_column_drawn(-1);
        return;
    }
    let cursor = win_live.read(win::CURSOR);
    let buf_live = win_live.buffer().expect("window has buffer");
    if cursor.line > buf_live.line_count() { return; }
    if win_live.status_height() == 0 && !global && !(*s.edit_submode()).is_null() { return; }
    let part_of_status = win_live.status_height() != 0 || global;
    if **status_hf::ruler_format() != 0 && (*crate::value::window::host::command_height() > 0 || (crate::ui::reovim_ui_has(4) && !part_of_status)) {
        reovim_win_redr_custom(win, false, true, crate::ui::reovim_ui_has(4));
        return;
    }
    let arabic = *crate::options::host::arabic_shape() != 0
        && *crate::options::host::terminal_bidi() == 0;
    let mut group = status_hf::groups()[3];
    let offset = if win_live.status_height() != 0 { win_live.col() } else { 0 };
    let width = if win_live.status_height() != 0 { win_live.width() } else { *s.columns() };
    let fill = if part_of_status { reovim_fillchar_status(&mut group, win) } else { u32::from_ne_bytes([b' ', 0, 0, 0]) };
    let attribute = if part_of_status { crate::screen::retired::reovim_screen_window_highlight(win, group) } else { status_hf::global_attribute(group) };
    let mut virtual_column = win_live.read(win::VIRTUAL_COLUMN);
    if win_live.read(win::LIST) != 0 && win_live.read(WIN_LIST_TAB_CHAR) == 0 {
        let mut win_mut = WindowRef::from_raw_unchecked(win).as_live_mut();
        win_mut.write(win::LIST, 0);
        status_hf::virtual_column(WindowRef::from_raw_unchecked(win), &mut virtual_column);
        win_mut.write(win::LIST, 1);
    }
    let empty_line = *s.state() & 16 == 0 && *crate::value::window::eval_retired::reovim_buffer_get_line(buf_live.as_ptr(), cursor.line) == 0;
    let mut buffer = [0u8; 70];
    let line = if buf_live.read(buf::MLFLAGS) & 1 != 0 { 0 } else { cursor.line as i64 };
    let mut length = format_line(&mut buffer, line);
    length += crate::value::window::reovim_col_print(buffer.as_mut_ptr().add(length as usize), buffer.len() - length as usize,
        if empty_line { 0 } else { cursor.col + 1 }, virtual_column + 1);
    let mut relative = [0u8; 70];
    let relative_length = crate::value::window::reovim_get_rel_pos(win, relative.as_mut_ptr(), relative.len() as i32);
    let mut occupied = length + slice_text_width(&relative, arabic);
    if win_live.status_height() == 0 && !global { occupied += 1; }
    let column = (reovim_base::editor_globals::ru_col() - (*s.columns() - width)).max((width + 1) / 2);
    if column + occupied < width {
        while column + occupied < width && 70 > length + relative_length + 1 {
            length += crate::grid::controller::schar_write_into(fill, &mut buffer[length as usize..]) as i32;
            occupied += 1;
        }
        crate::text::reovim_text_strlcpy(buffer.as_mut_ptr().add(length as usize), relative.as_ptr(), buffer.len() - length as usize);
    }
    if crate::ui::reovim_ui_has(4) && !part_of_status {
        let length = buffer.iter().position(|&byte| byte == 0).unwrap_or(buffer.len());
        let mut chunk = [
            ApiObject { kind: 2, data: ApiData { integer: attribute as i64 } },
            ApiObject { kind: 4, data: ApiData { string: ApiString { data: buffer.as_mut_ptr(), size: length } } },
            ApiObject { kind: 2, data: ApiData { integer: status_hf::groups()[3] as i64 } },
        ];
        debug_assert!(attribute == status_hf::global_attribute(status_hf::groups()[3]));
        let mut content = ApiObject { kind: 5, data: ApiData { array: ApiArray { size: 3, capacity: 3, items: chunk.as_mut_ptr() } } };
        crate::ui::retired::ui_call_msg_ruler(ApiArray { size: 1, capacity: 1, items: &mut content });
        status_hf::set_external_ruler(true);
        status_hf::set_ruler_column_drawn(1);
    } else {
        if status_hf::external_ruler() {
            crate::ui::retired::ui_call_msg_ruler(ApiArray { size: 0, capacity: 0, items: ptr::null_mut() });
            status_hf::set_external_ruler(false);
        }
        clamp_ruler_buffer_width(&mut buffer, column, width, arabic);
        crate::grid::controller::abi::reovim_grid_grid_line_start((status_hf::message_view()).cast(), *s.rows() - 1);
        status_hf::set_ruler_column_drawn(offset + column);
        let printed = crate::grid::controller::abi::reovim_grid_grid_line_puts(status_hf::ruler_column_drawn(), buffer.as_ptr(), -1, attribute);
        crate::grid::controller::abi::reovim_grid_grid_line_fill(status_hf::ruler_column_drawn() + printed, offset + width, fill, attribute);
        crate::grid::controller::abi::reovim_grid_grid_line_flush();
    }
});

#[repr(C)]
#[derive(Clone, Copy)]
pub struct StatusItem {
    pub start: *mut u8,
    pub command: *mut u8,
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

/// Populates `out` with click records from `active_items` (`kind` `8` or `9`) and writes a
/// trailing sentinel record. Returns the number of records written (excluding the sentinel).
fn collect_stl_clicks(active_items: &[StatusItem], out: &mut [ClickRecord]) -> usize {
    let mut written = 0;
    for item in active_items {
        if item.kind == 8 {
            let tab = item.minimum;
            out[written] = ClickRecord {
                start: item.start,
                definition: ClickDefinition {
                    kind: if tab == 0 {
                        0
                    } else if tab > 0 {
                        1
                    } else {
                        2
                    },
                    tab: tab.abs(),
                    function: ptr::null_mut(),
                },
            };
            written += 1;
        } else if item.kind == 9 {
            out[written] = ClickRecord {
                start: item.start,
                definition: ClickDefinition {
                    kind: 3,
                    tab: item.minimum,
                    function: item.command,
                },
            };
            written += 1;
        }
    }
    out[written] = ClickRecord {
        start: ptr::null(),
        definition: ClickDefinition {
            kind: 0,
            tab: 0,
            function: ptr::null_mut(),
        },
    };
    written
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
    clicks: Option<&'a mut [ClickRecord]>,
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
        collect_stl_clicks(final_items, click_out);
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

/// # Safety
/// All item/output arrays and their native allocations remain live through post-processing.
/// Output includes the native builder's reserved terminator and fill capacity.
pub unsafe extern "C" fn reovim_stl_postprocess(
    out: *mut u8,
    capacity: usize,
    output_length: usize,
    maximum: i32,
    fill: u32,
    statuscolumn: *mut StatusColumn,
    items: *mut StatusItem,
    start: i32,
    count: *mut i32,
    highlight_records: *mut HighlightRecord,
    highlights: *mut *mut HighlightRecord,
    highlight_length: *mut usize,
    click_records: *mut ClickRecord,
    clicks: *mut *mut ClickRecord,
    separators: *mut i32,
) -> i32 {
    let start_usize = start.max(0) as usize;
    // SAFETY: Caller satisfies the statusline postprocess buffer and pointer ABI contracts.
    let (out_buf, active_items, sep_slice, hl_out, click_out, count_slot, hl_len_slot, arabic) = unsafe {
        let active_len = (*count).max(0) as usize;
        let out_buf = core::slice::from_raw_parts_mut(out, capacity);
        let active_items = if active_len == 0 {
            &mut []
        } else {
            core::slice::from_raw_parts_mut(items.add(start_usize), active_len)
        };
        let sep_slice = if active_len == 0 {
            &mut []
        } else {
            core::slice::from_raw_parts_mut(separators, active_len)
        };
        let hl_out = if highlights.is_null() {
            None
        } else {
            *highlights = highlight_records;
            Some(core::slice::from_raw_parts_mut(
                highlight_records,
                active_len + 1,
            ))
        };
        let click_out = if clicks.is_null() {
            None
        } else {
            *clicks = click_records;
            Some(core::slice::from_raw_parts_mut(
                click_records,
                active_len + 1,
            ))
        };
        let hl_len_slot = if highlight_length.is_null() {
            None
        } else {
            Some(&mut *highlight_length)
        };
        let arabic = *crate::options::host::arabic_shape() != 0
            && *crate::options::host::terminal_bidi() == 0;
        (
            out_buf,
            active_items,
            sep_slice,
            hl_out,
            click_out,
            &mut *count,
            hl_len_slot,
            arabic,
        )
    };
    let outcome = stl_postprocess_buf(
        out_buf,
        active_items,
        StlPostprocessRecords {
            start,
            separators: sep_slice,
            highlights: hl_out,
            clicks: click_out,
        },
        output_length,
        maximum,
        fill,
        (!statuscolumn.is_null(), arabic),
    );
    if let Some(cut) = outcome.truncated_cut {
        // SAFETY: `item.command` on `kind == 9` items was allocated by `reovim_xmemdupz`.
        unsafe {
            for item in &mut active_items[cut..] {
                if item.kind == 9 {
                    crate::allocation::reovim_xfree(item.command.cast());
                    item.command = ptr::null_mut();
                }
            }
        }
        // Preserve the native recursive-index assignment, including its absolute index.
        *count_slot = start + cut as i32;
    }
    if let Some(hl_len) = hl_len_slot {
        *hl_len = *count_slot as usize;
    }
    outcome.width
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
        while length >= maximum as isize && removed < *out_pos {
            let rest = &out_buf[removed..*out_pos];
            length -= slice_character_cells_with(rest, table) as isize;
            removed += slice_cluster_len(rest, arabic).max(1);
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

/// # Safety
/// Native builder item storage and output pointers remain live, with space for the terminator.
pub unsafe extern "C" fn reovim_stl_close_group(
    output: *mut *mut u8,
    output_end: *mut u8,
    items: *mut StatusItem,
    group: i32,
    current: i32,
    fill: u32,
) {
    let group_idx = group as usize;
    let current_idx = current.max(group + 1) as usize;
    // SAFETY: Caller satisfies the statusline group-closing buffer and item array contracts.
    let (out_slot, items_slice, begin, out_buf, mut out_pos, arabic) = unsafe {
        let items_slice = core::slice::from_raw_parts_mut(items, current_idx);
        let begin = items_slice[group_idx].start;
        let out_slot = &mut *output;
        let out_pos = (*out_slot).offset_from(begin) as usize;
        let buf_len = output_end.offset_from(begin) as usize + 1;
        let out_buf = core::slice::from_raw_parts_mut(begin, buf_len);
        let arabic = *crate::options::host::arabic_shape() != 0
            && *crate::options::host::terminal_bidi() == 0;
        (out_slot, items_slice, begin, out_buf, out_pos, arabic)
    };
    stl_close_group_buf(
        out_buf,
        &mut out_pos,
        items_slice,
        group_idx,
        begin,
        fill,
        arabic,
    );
    *out_slot = begin.wrapping_add(out_pos);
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

/// # Safety
/// Native format, output, item arrays and group/evaluation state remain valid through parsing.
/// Returns -1 to stop parsing, 0 to continue with the next format token, or 1 to expand an item.
pub unsafe extern "C" fn reovim_stl_item_prefix(
    format: *mut *mut u8,
    output: *mut u8,
    items: *mut StatusItem,
    current: *mut i32,
    groups: *mut i32,
    depth: *mut i32,
    evaluation_depth: *mut i32,
    capture_clicks: bool,
    prefix: *mut ItemPrefix,
) -> i32 {
    // SAFETY: Caller satisfies the statusline prefix-parsing pointer contracts.
    unsafe {
        let start_ptr = *format;
        let input = core::ffi::CStr::from_ptr(start_ptr.cast()).to_bytes();
        let count = (*current).max(0) as usize;
        let prior = core::slice::from_raw_parts(items, count);
        let allowed = &retired::STL_ALL[..retired::STL_ALL.len() - 1];
        let (consumed, parsed_prefix, action) =
            parse_stl_item_prefix(input, prior, *evaluation_depth, allowed);
        *prefix = parsed_prefix;
        *format = start_ptr.add(consumed);
        match action {
            ParsedStlPrefix::Highlight { slot } => {
                let item = items.add(*current as usize);
                (*item).kind = 4;
                (*item).start = output;
                (*item).minimum = slot;
                *current += 1;
                0
            }
            ParsedStlPrefix::TabLabel { minimum } => {
                let item = items.add(*current as usize);
                (*item).kind = 8;
                (*item).start = output;
                (*item).minimum = minimum;
                *current += 1;
                0
            }
            ParsedStlPrefix::ClickLabel {
                label_start,
                label_len,
                minimum,
            } => {
                let item = items.add(*current as usize);
                (*item).kind = 9;
                (*item).start = output;
                (*item).command = if capture_clicks {
                    crate::allocation::reovim_xmemdupz(start_ptr.add(label_start).cast(), label_len)
                        .cast()
                } else {
                    ptr::null_mut()
                };
                (*item).minimum = minimum;
                *current += 1;
                0
            }
            ParsedStlPrefix::GroupStart { minimum, maximum } => {
                *groups.add(*depth as usize) = *current;
                *depth += 1;
                let item = items.add(*current as usize);
                (*item).kind = 2;
                (*item).start = output;
                (*item).minimum = minimum;
                (*item).maximum = maximum;
                *current += 1;
                0
            }
            ParsedStlPrefix::EvalEnd => {
                *evaluation_depth -= 1;
                0
            }
            ParsedStlPrefix::Item => 1,
            ParsedStlPrefix::SkipInvalid => 0,
            ParsedStlPrefix::EndOfInput => -1,
        }
    }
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
            while width >= v.maximum && !text_bytes.is_empty() {
                width -= slice_character_cells_with(text_bytes, table);
                let step = slice_cluster_len(text_bytes, arabic).max(1);
                text_bytes = &text_bytes[step.min(text_bytes.len())..];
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

/// Evaluates a single `%{...}` or `%{%...%}` statusline expression.
///
/// # Safety
/// `win` and the builder/format/output buffers must remain live and writable for the duration of
/// the call, and the caller must unlet `g:actual_curbuf` / `g:actual_curwin` if `*defer_unlet`
/// remains true after the builder loop.
#[allow(clippy::too_many_arguments)]
unsafe fn stl_expression(
    win: LiveWindow<'_>,
    out: *mut u8,
    output: *mut *mut u8,
    output_end: *mut u8,
    format: *mut *mut u8,
    used_format: *mut *mut u8,
    original_format: *mut u8,
    temporary: &mut [u8; 70],
    number: &mut i32,
    text: &mut *mut u8,
    flag: &mut bool,
    depth: &mut i32,
    sandbox: bool,
    defer_unlet: &mut bool,
) -> bool {
    // SAFETY: Caller guarantees valid native window, format, and output pointers.
    unsafe {
        let block_start = (*format).sub(1);
        *flag = true;
        let max_len = output_end.offset_from(*output).max(0) as usize;
        let fmt_bytes = core::ffi::CStr::from_ptr((*format).cast()).to_bytes();
        let scan = scan_stl_expression_body(fmt_bytes, max_len);
        let reevaluate = scan.reevaluate;
        let begin = *output;
        core::slice::from_raw_parts_mut(begin, scan.copy_len)
            .copy_from_slice(&fmt_bytes[scan.body_start..scan.body_start + scan.copy_len]);
        *output = begin.add(scan.copy_len);
        *format = (*format).add(scan.body_start + scan.copy_len);
        if !scan.closed {
            return false;
        }
        *format = (*format).add(1);
        if reevaluate && *output > out {
            *(*output).sub(1) = 0;
        } else {
            **output = 0;
        }
        *output = begin;
        format_count(temporary, curbuf_live().map_or(0, |b| b.number()));
        crate::value::expression::evaluator::vars::reovim_vars_internal_string(
            c"g:actual_curbuf".as_ptr().cast(),
            temporary.as_mut_ptr(),
        );
        format_count(temporary, curwin_live().map_or(0, |w| w.handle()));
        crate::value::expression::evaluator::vars::reovim_vars_internal_string(
            c"g:actual_curwin".as_ptr().cast(),
            temporary.as_mut_ptr(),
        );
        let saved_buffer = *crate::value::window::host::current_buf();
        let saved_window = *crate::value::window::host::current_win();
        let visual_active = crate::startup::globals_retired::VIsual_active
            .get()
            .cast::<bool>();
        let saved_visual = *visual_active;
        *crate::value::window::host::current_win() = win.as_ptr();
        *crate::value::window::host::current_buf() = win.read(win::BUFFER);
        if win.as_ptr() != saved_window {
            *visual_active = false;
        }
        *text = crate::value::expression::evaluator::parser::reovim_eval_to_string_safe(
            *output, sandbox, false,
        );
        *crate::value::window::host::current_win() = saved_window;
        *crate::value::window::host::current_buf() = saved_buffer;
        *visual_active = saved_visual;
        let defer_ok =
            if crate::value::expression::evaluator::vars::global_actual_cur_needs_immediate_unlet()
            {
                *defer_unlet = false;
                false
            } else {
                *defer_unlet = true;
                true
            };
        if !defer_ok {
            crate::value::expression::evaluator::parser::reovim_do_unlet(
                c"g:actual_curbuf".as_ptr().cast(),
                15,
                true,
            );
            crate::value::expression::evaluator::parser::reovim_do_unlet(
                c"g:actual_curwin".as_ptr().cast(),
                15,
                true,
            );
        }
        if !(*text).is_null() && **text != 0 {
            let text_bytes = core::ffi::CStr::from_ptr((*text).cast()).to_bytes();
            if let Some(parsed) = parse_all_ascii_digits_i32(text_bytes) {
                *number = parsed;
                crate::allocation::reovim_xfree((*text).cast());
                *text = ptr::null_mut();
                *flag = false;
            }
        }
        let contains_percent = if reevaluate && !(*text).is_null() && **text != 0 && *depth < 100 {
            core::ffi::CStr::from_ptr((*text).cast())
                .to_bytes()
                .contains(&b'%')
        } else {
            false
        };
        if contains_percent {
            let parsed = block_start.offset_from(*used_format) as usize;
            let prefix = core::slice::from_raw_parts(*used_format, parsed);
            let evaluated = core::ffi::CStr::from_ptr((*text).cast()).to_bytes();
            let suffix = core::ffi::CStr::from_ptr((*format).cast()).to_bytes();
            let built = build_stl_reeval_format(prefix, evaluated, suffix);
            let new_format =
                crate::allocation::reovim_xmemdupz(built.as_ptr().cast(), built.len()).cast::<u8>();
            if *used_format != original_format {
                crate::allocation::reovim_xfree((*used_format).cast());
            }
            crate::allocation::reovim_xfree((*text).cast());
            *text = ptr::null_mut();
            *used_format = new_format;
            *format = new_format.add(parsed);
            *depth += 1;
            return true;
        }
        false
    }
}

struct StlBasicOpts<'a> {
    items: &'a mut [StatusItem],
    option_index: i32,
    byte_value: i32,
    empty_line: bool,
}

/// Scans `bytes` for the closing highlight delimiter (`#` or `$`), returning the name length.
fn scan_stl_highlight_name(bytes: &[u8], delim: u8) -> Option<usize> {
    bytes.iter().position(|&b| b == delim)
}

/// # Safety
/// Native window/buffer, temporary storage and shared item arrays obey builder lifetimes.
/// 0 delegates remaining specialized items, 1 expands a value, 2 continues after a highlight item.
unsafe fn reovim_stl_basic_value(
    win: LiveWindow<'_>,
    format: *mut *mut u8,
    output: *mut u8,
    temporary: &mut [u8; 70],
    current: &mut i32,
    opts: StlBasicOpts<'_>,
    v: &mut ItemValue,
) -> i32 {
    let StlBasicOpts {
        items,
        option_index,
        byte_value,
        empty_line,
    } = opts;
    // SAFETY: Caller satisfies the statusline basic-value pointer contracts.
    unsafe {
        let screen = &*status_hf::screen();
        let buf_live = win.buffer().expect("window has buffer");
        let buffer = buf_live.as_ptr();
        let cursor = win.read(win::CURSOR);
        match v.option {
            b'f' | b'F' | b't' => {
                v.fillable = false;
                let special = crate::value::window::reovim_buf_spname(buffer);
                if !special.is_null() {
                    crate::text::reovim_text_strlcpy(
                        status_hf::name_buffer(),
                        special,
                        NAME_CAPACITY,
                    );
                } else {
                    let name = buf_live.read(if v.option == b'F' {
                        buf::FULL_NAME
                    } else {
                        buf::FNAME
                    });
                    retired::reovim_status_home_replace(
                        buffer,
                        name,
                        status_hf::name_buffer(),
                        NAME_CAPACITY,
                        true,
                    );
                }
                crate::value::expression::text::reovim_trans_characters(
                    status_hf::name_buffer(),
                    NAME_CAPACITY as i32,
                );
                v.text = if v.option == b't' {
                    crate::paths::reovim_path_tail(
                        status_hf::name_buffer(),
                        status_hf::path_flags(),
                        status_hf::path_alpha(),
                    )
                } else {
                    status_hf::name_buffer()
                };
            }
            b'L' => v.number = buf_live.line_count(),
            b'c' => {
                v.number = if *screen.state() & 16 == 0 && empty_line {
                    0
                } else {
                    cursor.col + 1
                }
            }
            b'v' | b'V' => {
                let column = win.read(win::VIRTUAL_COLUMN) + 1;
                if v.option != b'V'
                    || column
                        != if *screen.state() & 16 == 0 && empty_line {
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
                crate::value::window::reovim_get_rel_pos(
                    win.as_ptr(),
                    temporary.as_mut_ptr(),
                    temporary.len() as i32,
                );
                v.text = temporary.as_mut_ptr();
            }
            b'S' => {
                if *screen.showcmd() != 0
                    && (option_index == INVALID_OPTION
                        || crate::options::lookup::reovim_find_option(*screen.showcmd_location())
                            == option_index)
                {
                    v.text = status_hf::showcmd_buffer().cast_mut();
                }
            }
            b'a' => {
                v.fillable = false;
                temporary[0] = 0;
                if crate::value::window::reovim_append_arg_number(
                    win.as_ptr(),
                    temporary.as_mut_ptr(),
                    temporary.len(),
                ) > 0
                {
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
                let offset = crate::storage::memline::reovim_ml_find_offset(
                    buffer,
                    cursor.line,
                    ptr::null_mut(),
                    false,
                );
                v.number = if buf_live.read(buf::MLFLAGS) & 1 != 0 || offset < 0 {
                    0
                } else {
                    offset
                        + 1
                        + if *screen.state() & 16 == 0 && empty_line {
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
                        retired::reovim_status_translate_message(c"[RO]".as_ptr().cast())
                    };
                }
            }
            b'h' | b'H' => {
                v.flag = true;
                if buf_live.is_help() {
                    v.text = if v.option == b'H' {
                        c",HLP".as_ptr().cast_mut().cast()
                    } else {
                        retired::reovim_status_translate_message(c"[Help]".as_ptr().cast())
                    };
                }
            }
            b'y' | b'Y' => {
                if v.option == b'Y' {
                    v.flag = true;
                }
                let ft_bytes = buf_live.read_cstr_bytes(buf::FILETYPE);
                if !ft_bytes.is_empty()
                    && format_stl_filetype_into(ft_bytes, v.option == b'Y', temporary).is_some()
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
                        retired::reovim_status_translate_message(c"[Preview]".as_ptr().cast())
                    };
                }
            }
            b'q' => {
                if crate::storage::buffer::buffer_type_live(
                    buf_live,
                    crate::storage::buffer::BufferTypeKind::Quickfix,
                ) {
                    v.text =
                        retired::reovim_status_quickfix_name(!win.read(win::LLIST_REF).is_null());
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
            b'#' | b'$' => {
                let begin = *format;
                let fmt_bytes = core::ffi::CStr::from_ptr(begin.cast()).to_bytes();
                if let Some(len) = scan_stl_highlight_name(fmt_bytes, v.option) {
                    let item = &mut items[*current as usize];
                    item.kind = if v.option == b'$' { 5 } else { 4 };
                    item.start = output;
                    item.minimum = -crate::highlight_group::reovim_syn_name2id_len(begin, len);
                    *current += 1;
                    *format = begin.add(len + 1);
                } else {
                    *format = begin.add(fmt_bytes.len());
                }
                return 2;
            }
            _ => return 0,
        }
        1
    }
}

/// # Safety
/// Native status-column sign/fold arrays and builder scratch/item storage remain live.
unsafe fn reovim_stl_special_value(
    win: LiveWindow<'_>,
    output: *mut u8,
    temporary: &mut [u8; 70],
    column: Option<&mut StatusColumn>,
    state: &mut retired::StatusBuilder,
    line_number: &mut i32,
    v: &mut ItemValue,
) {
    // SAFETY: Caller satisfies the statusline special-value pointer contracts.
    unsafe {
        let mut draw_sign = false;
        if v.option == b'l' {
            if let Some(col) = column.as_deref()
                && (win.read(win::NUMBER) != 0 || win.read(win::RELATIVENUMBER) != 0)
                && crate::value::expression::evaluator::vars::reovim_vars_get_number(
                    status_hf::virtual_line_variable(),
                ) == 0
            {
                if win.read(win::MAX_SIGN_WIDTH) == -2 && (*col.signs).text[0] != 0 {
                    draw_sign = true;
                } else {
                    let relative = crate::value::expression::evaluator::vars::reovim_vars_get_number(
                        status_hf::relative_line_variable(),
                    ) as i32;
                    let number = win.read(win::NUMBER) != 0;
                    let relative_number = win.read(win::RELATIVENUMBER) != 0;
                    v.number = if !relative_number || (number && relative == 0) {
                        crate::value::expression::evaluator::vars::reovim_vars_get_number(
                            status_hf::line_variable(),
                        ) as i32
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
                v.number = if buf_live.read(buf::MLFLAGS) & 1 != 0 {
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
            crate::screen::reovim_compute_foldcolumn(win.raw(), 0)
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
        *line_number = crate::value::expression::evaluator::vars::reovim_vars_get_number(
            status_hf::line_variable(),
        ) as i32;
        if fold_width > 0 {
            let mut folds = [0u32; 9];
            crate::drawline::reovim_fill_foldcolumn(
                win.as_ptr(),
                col.fold,
                col.line,
                0,
                fold_width,
                crate::value::expression::evaluator::vars::reovim_vars_get_number(
                    status_hf::virtual_line_variable(),
                ) < 0,
                ptr::null_mut(),
                col.fold_columns.as_mut_ptr(),
                folds.as_mut_ptr(),
            );
            item_at_current(state).minimum = -if crate::drawline::reovim_use_cursor_line_highlight(
                win.as_ptr(),
                *line_number,
                status_hf::lines(),
            ) {
                crate::drawline::CURSOR_FOLD_HIGHLIGHT
            } else {
                crate::drawline::FOLD_HIGHLIGHT
            };
            let mut length = 0;
            for &cell in &folds[..fold_width as usize] {
                length += crate::grid::controller::schar_write_into(cell, &mut temporary[length..]);
            }
            temporary[length] = 0;
        }
        let signs = if fold_width == 0 {
            core::slice::from_raw_parts(col.signs, width as usize)
        } else {
            &[]
        };
        let sign_cursorline = col.sign_cursorline;
        let virtual_line_zero = crate::value::expression::evaluator::vars::reovim_vars_get_number(
            status_hf::virtual_line_variable(),
        ) == 0;
        let mut length = 0;
        for index in 0..width {
            let item = item_at_current(state);
            item.start = output.add(length);
            if fold_width == 0 {
                let sign = &signs[index as usize];
                let mut text = sign.text;
                let highlight = sign.highlight;
                if text[0] != 0 && virtual_line_zero {
                    length += crate::signs::abi::reovim_sign_describe_sign_text(
                        temporary[length..].as_mut_ptr(),
                        text.as_mut_ptr(),
                    );
                    item.minimum = -if sign_cursorline != 0 {
                        sign_cursorline
                    } else {
                        highlight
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
    highlight_length: *mut usize, clicks: *mut *mut ClickRecord, statuscolumn: *mut StatusColumn) -> i32, {
    let mut builder_guard = retired::StatusBuilderGuard::take();
    let state = builder_guard.get_mut();
    let mut temporary = [0u8; 70];
    let mut used_format = format;
    let saved_forbidden = *status_hf::redraw_forbidden();
    let saved_typed_key = *status_hf::typed_key();
    let saved_errors = *status_hf::message_error_count();
    if reovim_base::editor_globals::updating_screen() { *status_hf::redraw_forbidden() = true; }
    let sandbox = option != INVALID_OPTION && (crate::options::reovim_was_set_insecurely(win, option, scope) != 0);
    if *format == b'%' && *format.add(1) == b'!' {
        let win_id = WindowRef::from_raw_unchecked(win).as_live().handle() as i64;
        let name = c"g:statusline_winid";
        crate::value::expression::evaluator::vars::reovim_vars_set(
            name.as_ptr().cast(),
            name.to_bytes().len(),
            &mut number_value(win_id),
            false,
        );
        used_format = crate::value::expression::evaluator::parser::reovim_eval_to_string_safe(format.add(2), sandbox, false);
        if used_format.is_null() { used_format = format; }
        crate::value::expression::evaluator::parser::reovim_do_unlet(c"g:statusline_winid".as_ptr().cast(), c"g:statusline_winid".to_bytes().len(), true);
    }
    let fill = if fill == 0 { u32::from_ne_bytes([b' ', 0, 0, 0]) } else { fill };
    let arabic = *crate::options::host::arabic_shape() != 0
        && *crate::options::host::terminal_bidi() == 0;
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
    let output_end = out.add(max_pos);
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
            let group_idx = *state.groups_ptr().add(group_depth as usize) as usize;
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
        let mut prefix = ItemPrefix { minimum: 0, maximum: 0, zero_pad: false };
        let cur_out_ptr = out_buf.as_mut_ptr().add(out_pos);
        let items_ptr = state.items_ptr();
        let groups_ptr = state.groups_ptr();
        let action = reovim_stl_item_prefix(&mut input, cur_out_ptr, items_ptr,
            &mut state.current, groups_ptr, &mut group_depth,
            &mut evaluation_depth, !clicks.is_null(), &mut prefix);
        if action < 0 { break; }
        if action == 0 { continue; }
        let token = *input; input = input.add(1);
        let mut value = ItemValue { text: ptr::null_mut(), number: -1, base: 10,
            minimum: prefix.minimum, maximum: prefix.maximum, fold_sign: -1,
            option: token, flag: false, fillable: true, left_number: false, zero_pad: prefix.zero_pad };
        let win_live = WindowRef::from_raw_unchecked(win).as_live();
        if token == b'{' {
            let mut expr_output = cur_out_ptr;
            if stl_expression(win_live, out, &mut expr_output, output_end, &mut input,
                &mut used_format, format, &mut temporary, &mut value.number,
                &mut value.text, &mut value.flag, &mut evaluation_depth, sandbox,
                &mut actual_cur_dirty) {
                continue;
            }
        } else if matches!(token, b'l' | b'C' | b's') {
            reovim_stl_special_value(win_live, cur_out_ptr, &mut temporary, statuscolumn.as_mut(),
                state, &mut line_number, &mut value);
        } else {
            let mut current = state.current;
            let items = state.items_mut();
            let action = reovim_stl_basic_value(
                win_live,
                &mut input,
                cur_out_ptr,
                &mut temporary,
                &mut current,
                StlBasicOpts {
                    items,
                    option_index: option,
                    byte_value,
                    empty_line,
                },
                &mut value,
            );
            state.current = current;
            if action == 2 { continue; }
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
        crate::value::expression::evaluator::parser::reovim_do_unlet(
            c"g:actual_curbuf".as_ptr().cast(),
            15,
            true);
        crate::value::expression::evaluator::parser::reovim_do_unlet(
            c"g:actual_curwin".as_ptr().cast(),
            15,
            true);
    }
    if !out_buf.is_empty() {
        out_buf[out_pos] = 0;
    }
    let output_length = out_pos;
    let mut count = state.current - evaluation_start;
    state.current = evaluation_start;
    if used_format != format { crate::allocation::reovim_xfree(used_format.cast()); }
    let width = reovim_stl_postprocess(out, capacity, output_length, maximum, fill,
        statuscolumn, state.items_ptr(), evaluation_start, &mut count, state.highlights_ptr(),
        highlights, highlight_length, state.clicks_ptr(), clicks, state.separators_ptr());
    *status_hf::redraw_forbidden() = saved_forbidden;
    if option != INVALID_OPTION && *status_hf::message_error_count() > saved_errors {
        let default = crate::options::reovim_get_option_default(option, scope);
        crate::options::reovim_set_option_direct(option, default, scope, ERROR_SCRIPT_ID);
    }
    *status_hf::typed_key() = saved_typed_key;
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
fn layout_clickdefinition(out: &mut [usize]) -> usize {
    copy_layout(
        out,
        &[
            core::mem::size_of::<ClickDefinition>(),
            core::mem::align_of::<ClickDefinition>(),
            core::mem::offset_of!(ClickDefinition, kind),
            core::mem::offset_of!(ClickDefinition, tab),
            core::mem::offset_of!(ClickDefinition, function),
        ],
    )
}

#[cfg(test)]
fn layout_clickrecord(out: &mut [usize]) -> usize {
    copy_layout(
        out,
        &[
            core::mem::size_of::<ClickRecord>(),
            core::mem::align_of::<ClickRecord>(),
            core::mem::offset_of!(ClickRecord, definition),
            core::mem::offset_of!(ClickRecord, start),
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
    let mut acc: i32 = 0;
    for &b in bytes {
        acc = acc.wrapping_mul(10).wrapping_add(i32::from(b - b'0'));
    }
    Some(acc)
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
        assert!(layout_clickdefinition(&mut buf) >= 2);
        assert!(layout_clickrecord(&mut buf) >= 2);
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
        assert!(!builder.items_ptr().is_null());
        assert!(!builder.highlights_ptr().is_null());
        assert!(!builder.clicks_ptr().is_null());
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
            command: core::ptr::null_mut(),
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
            command: ptr_at(0x200),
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

        let mut clicks = [ClickRecord {
            definition: ClickDefinition {
                kind: 0,
                tab: 0,
                function: core::ptr::null_mut(),
            },
            start: core::ptr::null(),
        }; 7];
        assert_eq!(collect_stl_clicks(&items, &mut clicks), 2);
        assert_eq!(clicks[0].definition.kind, 2);
        assert_eq!(clicks[0].definition.tab, 2);
        assert_eq!(clicks[1].definition.kind, 3);
        assert_eq!(clicks[1].definition.tab, 7);
        assert!(clicks[2].start.is_null());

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
            command: core::ptr::null_mut(),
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

    fn test_width_table() -> [u8; 256] {
        let mut chartab = [2u8; 256];
        chartab[0x20..0x7f].fill(0x11);
        chartab[0xa0..=0xff].fill(0x11);
        chartab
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
        assert_eq!(&out[..pos], b"  <def");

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
        assert_eq!(&out[..pos], b"  <def0042");
        assert_eq!(state.current, 3);
        assert_eq!(state.items_mut()[2].kind, 3);

        // 2. `stl_close_group_buf_with`: right-padding a group shifts inner item starts.
        let mut grp_buf = *b"hi\0\0\0\0\0\0\0\0";
        let grp_ptr = grp_buf.as_mut_ptr();
        let mut grp_pos = 2usize;
        let mut grp_items = [
            StatusItem {
                start: grp_ptr,
                command: core::ptr::null_mut(),
                minimum: 5,
                maximum: 99,
                kind: 2,
            },
            StatusItem {
                start: grp_ptr,
                command: core::ptr::null_mut(),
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
                command: core::ptr::null_mut(),
                minimum: 0,
                maximum: 0,
                kind: 0,
            },
            StatusItem {
                start: pp_ptr.wrapping_add(2),
                command: core::ptr::null_mut(),
                minimum: 0,
                maximum: 0,
                kind: 3,
            },
            StatusItem {
                start: pp_ptr.wrapping_add(2),
                command: core::ptr::null_mut(),
                minimum: 2,
                maximum: 0,
                kind: 4,
            },
            StatusItem {
                start: pp_ptr.wrapping_add(2),
                command: core::ptr::null_mut(),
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
