//! Retired `drawscreen.c` (REOVIM_RUST_CORE): its C entry points, its file-scope state
//! (`redraw_popupmenu`, `msg_grid_invalid`, `resizing_autocmd`, `conceal_cursor_used`, the
//! grid-allocation / intro / recursion flags and the "[Process suspended]" virtual text), its
//! four `static` callbacks and the `reovim_screen_host` table now live here. Every scalar is
//! the value of the original C initializer and every pointer names the same object or
//! function (checked by `tests/ui_retired_drawscreen_verify.py`).
#![allow(non_upper_case_globals, dead_code)]
use super::{
    FoldInfo, Screen, SharedByLines, reovim_comp_col, reovim_compute_foldcolumn,
    reovim_conceal_check_cursor_line, reovim_conceal_cursor_line, reovim_number_width,
    reovim_redraw_all_later, reovim_redraw_buf_later, reovim_redraw_buf_line_later,
    reovim_redraw_buf_range_later, reovim_redraw_buf_status_later, reovim_redraw_curbuf_later,
    reovim_redraw_custom_title_later, reovim_redraw_later, reovim_redraw_statuslines,
    reovim_redraw_win_range_later, reovim_redraw_winline, reovim_redrawing, reovim_set_must_redraw,
    reovim_status_redraw_all, reovim_status_redraw_buf, reovim_win_cursorline_standout,
    reovim_win_redraw_last_status, reovim_win_update_cursorline,
};
use crate::decoration::{NativeVec, VirtChunk, VirtData, VirtText};
use crate::startup::globals_retired as globals;
use core::{ffi::c_void, ptr};

pub(super) use crate::terminal::retired::c_terminal_suspended as terminal_suspended;
use crate::ui::retired::ui_call_win_extmark;
pub(super) use crate::ui::retired::{ui_call_grid_clear, ui_call_msg_clear};
pub(super) use crate::version::retired::{intro_message, may_show_intro};

// File-scope state of the retired file (main-thread-owned thread-local storage).
thread_local! {
    /// `static DecorVirtText reovim_screen_suspended_text = { .priority = DECOR_PRIORITY_BASE,
    ///   .pos = kVPosWinCol, .data.virt_text = { .items = &reovim_screen_suspended_chunk, .size = 1 } };`
    /// with its one chunk `{ .text = "[Process suspended]", .hl_id = -1 }`; never freed.
    static SUSPENDED_TEXT: &'static VirtText = {
        let chunk: &'static mut VirtChunk = Box::leak(Box::new(VirtChunk {
            text: c"[Process suspended]".as_ptr().cast_mut().cast(),
            highlight: -1,
        }));
        Box::leak(Box::new(VirtText {
            flags: 0,
            // kHlModeUnknown
            hl_mode: 0,
            // DECOR_PRIORITY_BASE
            priority: 0x1000,
            width: 0,
            col: 0,
            // kVPosWinCol
            position: 5,
            data: VirtData {
                text: NativeVec {
                    size: 1,
                    capacity: 0,
                    items: ptr::from_mut(chunk),
                },
            },
            next: ptr::null_mut(),
        }))
    };
}

/// The "[Process suspended]" virtual text drawn on a suspended terminal's last line.
pub(crate) fn suspended_text() -> &'static VirtText {
    SUSPENDED_TEXT.with(|text| *text)
}

// `static` C callbacks of the retired file, ported one to one.
/// `win_hl_attr(wp, hl)`: `((wp->w_ns_hl_attr && ns_hl_fast < 0) ? wp->w_ns_hl_attr
///   : hl_attr_active)[hl]`, with `w_ns_hl_attr` read through the host.
pub(crate) unsafe extern "C" fn reovim_screen_window_highlight(wp: *mut c_void, hl: i32) -> i32 {
    unsafe {
        let own = wp
            .cast::<u8>()
            .add(super::WIN_NAMESPACE_ATTRS)
            .cast::<*mut i32>()
            .read();
        let attrs = if !own.is_null() && reovim_base::editor_globals::ns_hl_fast() < 0 {
            own
        } else {
            *globals::hl_attr_active
                .get()
                .cast_const()
                .cast::<*mut i32>()
        };
        *attrs.offset(hl as isize)
    }
}
/// `HL_ATTR(HLF_MSG)`
pub(crate) fn reovim_screen_message_highlight() -> i32 {
    // SAFETY: `hl_attr_active` global table is live on the main editor thread.
    unsafe {
        *(*globals::hl_attr_active
            .get()
            .cast_const()
            .cast::<*mut i32>())
        .add(63)
    }
}
/// `ui_call_win_extmark(grid, win, ns, (Integer)mark, row, column);`
pub(super) fn reovim_screen_send_window_extmark(
    grid: i32,
    win: i32,
    ns: i32,
    mark: u64,
    row: i32,
    column: i32,
) {
    ui_call_win_extmark(
        i64::from(grid),
        win,
        i64::from(ns),
        mark as i64,
        i64::from(row),
        i64::from(column),
    );
}
/// Draws a line of `win` and returns the row behind it. Without `with_spell` the line is not checked,
/// and the check goes on in the next line as if this one were not there.
#[allow(clippy::too_many_arguments)]
pub(super) fn reovim_screen_draw_line(
    win: reovim_state::typed_refs::WindowRef,
    line: i32,
    start: i32,
    end: i32,
    numbers: i32,
    concealed: bool,
    with_spell: bool,
    fold: FoldInfo,
    shared: &mut SharedByLines,
) -> i32 {
    let place = crate::drawline::retired::LinePlace {
        line,
        rows: start..end,
        column_rows: numbers,
        concealed,
        fold,
    };
    let kept = (!with_spell).then(|| core::mem::take(&mut shared.spell));
    let end = crate::drawline::retired::draw_line(win, place, shared);
    if let Some(spell) = kept {
        shared.spell = spell;
    }
    end
}

// SAFETY: the table is immutable; its pointers name process-lifetime Native objects.

/// One retained C entry point of the retired `drawscreen.c`: `$c` forwards to the Rust
/// implementation `$rust` with the screen host appended.
macro_rules! entry {
    (@emit $(#[$meta:meta])* $c:ident, ($($arg:ident : $ty:ty),*) $(-> $ret:ty)?, $body:expr) => {
        #[doc = concat!("`", stringify!($c), "` of the retired `drawscreen.c`.")]
        ///
        /// # Safety
        /// Retains the C entry point; Native editor state is live.
        #[unsafe(export_name = stringify!($c))]
        $(#[$meta])*
        pub unsafe extern "C" fn $c($($arg: $ty),*) $(-> $ret)? {
            $body
        }
    };
    (safe $(#[$meta:meta])* $c:ident => $rust:path, ($($arg:ident : $ty:ty),*) $(-> $ret:ty)?) => {
        #[doc = concat!("`", stringify!($c), "` of the retired `drawscreen.c`.")]
        #[unsafe(export_name = stringify!($c))]
        $(#[$meta])*
        pub extern "C" fn $c($($arg: $ty),*) $(-> $ret)? {
            $rust($($arg),*)
        }
    };
    ($(#[$meta:meta])* $c:ident => $rust:path, ($($arg:ident : $ty:ty),*) $(-> $ret:ty)?) => {
        entry!(@emit $(#[$meta])* $c, ($($arg: $ty),*) $(-> $ret)?, {
            // SAFETY: C entry caller upholds the `drawscreen.c` pointer contract.
            unsafe { $rust($($arg),*) }
        });
    };
}

entry!(safe conceal_check_cursor_line => reovim_conceal_check_cursor_line, ());
entry!(safe default_grid_alloc => super::reovim_default_grid_alloc, () -> bool);
entry!(safe screenclear => super::reovim_screenclear, ());
entry!(safe screen_resize => super::reovim_screen_resize, (width: i32, height: i32));
entry!(safe update_screen => super::reovim_update_screen, () -> i32);
entry!(safe start_search_hl => super::reovim_start_search_hl, ());
entry!(safe end_search_hl => super::reovim_end_search_hl, ());
entry!(safe setcursor => super::reovim_setcursor, ());
entry!(setcursor_mayforce => super::reovim_setcursor_mayforce, (wp: *mut c_void, force: bool));
entry!(safe redraw_custom_title_later => reovim_redraw_custom_title_later, () -> bool);
entry!(safe show_cursor_info_later => super::reovim_show_cursor_info_later, (force: bool));
entry!(safe skip_showmode => super::reovim_skip_showmode, () -> bool);
entry!(safe showmode => super::reovim_showmode, () -> i32);
entry!(safe unshowmode => super::reovim_unshowmode, (force: bool));
entry!(safe clearmode => super::reovim_clearmode, ());
entry!(safe comp_col => reovim_comp_col, ());
entry!(win_scroll_lines => super::reovim_win_scroll_lines,
    (wp: *mut c_void, row: i32, line_count: i32));
entry!(win_draw_end => super::reovim_win_draw_end,
    (wp: *mut c_void, c1: u32, draw_margin: bool, startrow: i32, endrow: i32, hl: i32));
entry!(@emit compute_foldcolumn, (wp: *mut c_void, col: i32) -> i32,
    reovim_state::typed_refs::WindowRef::from_raw(wp)
        .map_or(0, |win| reovim_compute_foldcolumn(win, col)));
entry!(@emit number_width, (wp: *mut c_void) -> i32,
    reovim_state::typed_refs::WindowRef::from_raw(wp).map_or(0, reovim_number_width));
entry!(redraw_later => reovim_redraw_later, (wp: *mut c_void, kind: i32));
entry!(safe redraw_all_later => reovim_redraw_all_later, (kind: i32));
entry!(safe set_must_redraw => reovim_set_must_redraw, (kind: i32));
entry!(safe screen_invalidate_highlights => super::reovim_screen_invalidate_highlights, ());
entry!(@emit redraw_curbuf_later, (kind: i32), reovim_redraw_curbuf_later(kind));
entry!(@emit redraw_buf_later, (buf: *mut c_void, kind: i32), {
    if let Some(b) = reovim_state::typed_refs::BufferRef::from_raw(buf) {
        reovim_redraw_buf_later(b, kind);
    }
});
entry!(redraw_buf_line_later => reovim_redraw_buf_line_later,
    (buf: *mut c_void, line: i32, force: bool));
entry!(@emit redraw_win_range_later, (wp: *mut c_void, first: i32, last: i32), {
    if let Some(win) = reovim_state::typed_refs::WindowRef::from_raw(wp) {
        reovim_redraw_win_range_later(win, first, last);
    }
});
entry!(@emit #[allow(non_snake_case)] redrawWinline, (wp: *mut c_void, lnum: i32), {
    if let Some(win) = reovim_state::typed_refs::WindowRef::from_raw(wp) {
        reovim_redraw_winline(win, lnum);
    }
});
entry!(@emit redraw_buf_range_later, (buf: *mut c_void, first: i32, last: i32), {
    if let Some(b) = reovim_state::typed_refs::BufferRef::from_raw(buf) {
        reovim_redraw_buf_range_later(b, first, last);
    }
});
entry!(@emit redraw_buf_status_later, (buf: *mut c_void), {
    if let Some(b) = reovim_state::typed_refs::BufferRef::from_raw(buf) {
        reovim_redraw_buf_status_later(b);
    }
});
entry!(safe status_redraw_all => reovim_status_redraw_all, ());
entry!(safe status_redraw_curbuf => super::reovim_status_redraw_curbuf, ());
entry!(@emit status_redraw_buf, (buf: *mut c_void), {
    if let Some(b) = reovim_state::typed_refs::BufferRef::from_raw(buf) {
        reovim_status_redraw_buf(b);
    }
});
entry!(safe redraw_statuslines => reovim_redraw_statuslines, ());
entry!(safe win_redraw_last_status => reovim_win_redraw_last_status, ());
entry!(@emit conceal_cursor_line, (wp: *const c_void) -> bool,
    reovim_state::typed_refs::WindowRef::from_raw(wp.cast_mut())
        .is_some_and(reovim_conceal_cursor_line));
entry!(@emit win_cursorline_standout, (wp: *const c_void) -> bool,
    reovim_state::typed_refs::WindowRef::from_raw(wp.cast_mut())
        .is_some_and(reovim_win_cursorline_standout));
entry!(@emit win_update_cursorline, (wp: *mut c_void, foldinfo: *mut FoldInfo), {
    if let Some(win) = reovim_state::typed_refs::WindowRef::from_raw(wp) {
        // SAFETY: Caller passes a writable `FoldInfo` pointer.
        let info = unsafe { &mut *foldinfo };
        reovim_win_update_cursorline(win, info);
    }
});

/// `void check_screensize(void)`:
/// `reovim_check_screensize(min_rows_for_all_tabpages, MIN_COLUMNS, &reovim_screen_host)`.
/// The callback is `min_rows_for_all_tabpages()` of `window.c` evaluated in Rust:
/// `reovim_min_rows_for_all_tabpages()`, reached through the host.
///
/// `check_screensize()`
pub fn check_screensize() {
    super::reovim_check_screensize(min_rows(), super::MIN_COLUMNS);
}

use crate::value::window::reovim_min_rows_for_all_tabpages as min_rows;

/// `bool redrawing(void)`
pub fn redrawing() -> bool {
    // SAFETY: Main-thread `'lazyredraw'` global is initialized.
    let lazy = reovim_base::option_values::LAZYREDRAW.get();
    reovim_redrawing(lazy, reovim_base::editor_globals::do_redraw())
}
