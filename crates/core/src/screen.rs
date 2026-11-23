//! Redraw scheduling traverses native windows without C forwarding between Rust kernels.
use crate::value::window::WindowHost;
use core::ffi::c_void;
use core::ptr;
unsafe extern "C" {
    static reovim_autocmd_dispatch_host: crate::autocmd::dispatch::DispatchHost;
    static reovim_fold_host: crate::fold::Host;
    static reovim_fold_query_host: crate::fold::QueryHost;
    static reovim_normal_mode_host: crate::value::normal_mode::NormalHost;
    static reovim_regex_boundary_host: crate::regex::boundaries::BoundaryHost;
}
unsafe fn fold_info_direct(win: *mut c_void, line: i32) -> FoldInfo {
    let info =
        unsafe { crate::fold::reovim_fold_info(win, line, &raw const reovim_fold_query_host) };
    FoldInfo {
        line: info.line,
        level: info.level,
        low_level: info.low_level,
        lines: info.lines,
    }
}
pub(crate) unsafe fn clear_showcmd() {
    unsafe {
        crate::value::normal_mode::showcmd::reovim_clear_showcmd(
            &raw const reovim_normal_mode_host,
        );
    }
}
#[repr(C)]
pub struct ScreenHost {
    pub interrupted: *mut bool,
    pub recursive_update: *mut bool,
    pub window_extmarks: *mut crate::decoration::NativeVec<WindowExtmark>,
    pub suspended_text: *mut crate::decoration::VirtText,
    pub terminal_suspended: unsafe extern "C" fn(*mut c_void) -> bool,

    pub send_window_extmark: unsafe extern "C" fn(i32, i32, i32, u64, i32, i32),

    pub window_display_tick: usize,
    pub window_filler_rows: usize,
    pub window_lastline_character: usize,
    pub at_highlight: i32,
    pub eob_highlight: i32,

    pub spell_capital_line: usize,
    pub window_last_cursorline: usize,
    pub window_last_number_cursor: usize,
    pub window_redraw_statuscolumn: usize,
    pub window_fold_text: usize,
    pub display_flags: *const u32,
    pub display_lastline: u32,
    pub display_truncate: u32,
    pub decoration_state: *mut crate::decoration::DecorState,

    pub draw_line: unsafe extern "C" fn(
        *mut c_void,
        i32,
        i32,
        i32,
        i32,
        bool,
        *mut c_void,
        FoldInfo,
        bool,
    ) -> i32,

    pub dollar_column: *const i32,

    pub old_visual_fields: [usize; 7],
    pub window_linebreak: usize,
    pub window_virtualedit: usize,
    pub virtualedit_all: u32,
    pub virtualedit_block: u32,

    pub window_bottom_fill: usize,
    pub window_old_bottom_fill: usize,
    pub window_old_top_fill: usize,

    pub window_update_rows: usize,
    pub win_number_column_width: usize,
    pub buffer_modified_top: usize,
    pub buffer_modified_bottom: usize,
    pub buffer_syntax_sync_linebreaks: usize,
    pub window_match_head: usize,
    pub match_next: usize,
    pub match_program: usize,
    pub cursor_search_line: *mut i32,
    pub windows: *const WindowHost,
    pub exiting: *const bool,
    pub forbidden: *const bool,
    pub must_redraw: *mut i32,
    pub ruler: *const i32,
    pub redraw_cmdline: *mut bool,
    pub redraw_tabline: *const bool,
    pub need_title: *mut bool,
    pub win_redraw_top: usize,
    pub win_redraw_bot: usize,
    pub win_grid_valid: usize,
    pub frame_leaf: i32,
    pub frame_row: i32,
    pub frame_col: i32,
    pub decorations: *const crate::decoration::DecorationHost,
    pub state: *const i32,
    pub min_width: *const i64,
    pub win_conceal_cursor: usize,
    pub win_cursorline_row: usize,
    pub win_number_width: usize,
    pub win_nrwidth_width: usize,
    pub win_nrwidth_line_count: usize,
    pub win_statuscol_line_count: usize,
    pub win_max_sign_width: usize,
    pub win_sign_width: usize,
    pub buf_sign_last_max: usize,
    pub conceal_used: *const bool,

    pub icon: *const i32,
    pub title: *const i32,
    pub status_syntax: *const i32,
    pub echo_space_index: i32,
    pub command_column: *mut i32,
    pub ruler_column: *mut i32,
    pub ruler_width: *const i32,
    pub showcmd: *const i32,
    pub showcmd_location: *const *mut u8,
    pub columns: *const i32,
    pub win_separator_chars: [usize; 7],
    pub win_rightleft: usize,
    pub default_view: *const c_void,
    pub compatibility: *const *mut u8,
    pub separator_hl: i32,
    pub fold_hl: i32,
    pub sign_hl: i32,
    pub number_hl: i32,
    pub highlight_count: i32,
    pub space: u32,
    pub window_highlight: unsafe extern "C" fn(*mut c_void, i32) -> i32,
    pub highlight_search: *const i32,
    pub no_highlight_search: *const bool,
    pub search_program: *mut *mut c_void,
    pub search_match: *mut c_void,
    pub search_timeout: *mut u64,
    pub redraw_time: *const i64,
    pub global_busy: *const i32,
    pub message_silent: *const i32,
    pub key_typed: *const bool,
    pub redraw_mode: *mut bool,
    pub message_row: *mut i32,
    pub message_col: *mut i32,
    pub recording_register: *const i32,
    pub mode_highlight: i32,

    pub default_grid: *mut crate::compositor::Grid,
    pub message_grid: *mut crate::compositor::Grid,
    pub rows: *const i32,
    pub starting: *const i32,
    pub allocating_grid: *mut bool,
    pub tab_click_definitions: *mut *mut c_void,
    pub tab_click_count: *mut usize,
    pub grid_clear_event: unsafe extern "C" fn(i64),
    pub fast_namespace: *mut i32,
    pub clear_commandline: *mut bool,
    pub mode_displayed: *mut bool,
    pub cmdline_last_drawn: *mut bool,
    pub redraw_popup: *mut bool,
    pub command_row: *const i32,
    pub message_didany: *mut bool,
    pub message_didout: *mut bool,
    pub message_grid_invalid: *mut bool,
    pub message_highlight: unsafe extern "C" fn() -> i32,
    pub updating_screen: *const bool,
    pub exmode: *const bool,
    pub resizing_screen: *mut bool,
    pub resizing_autocmd: *mut bool,
    pub command_height: *mut i64,
    pub option_lines: *mut i64,
    pub option_columns: *mut i64,
    pub tab_command_height: usize,

    pub resize_event: unsafe extern "C" fn(i64, i64, i64),
    pub redrawing_disabled: *mut i32,

    pub may_intro: *mut bool,
    pub show_intro: unsafe extern "C" fn() -> bool,
    pub need_diff_redraw: *const bool,
    pub display_tick: *mut u64,
    pub message_did_scroll: *mut bool,
    pub message_scrolled: *mut i32,
    pub message_scrolled_flush: *mut i32,
    pub message_discount: *mut i32,
    pub need_wait_return: *mut bool,
    pub highlights: *const crate::highlight_group::GroupHost,
    pub syntax: *const crate::syntax::SyntaxHost,
    pub providers: *const crate::decoration::ProviderHost,
    pub clear_message_event: unsafe extern "C" fn(),
    pub win_current_nrwidth: usize,
    pub buffer_modified: usize,
    pub buffer_syntax_tick: usize,
    pub buffer_decoration_tick: usize,

    pub win_blend: usize,
    pub win_namespace_attrs: usize,
    pub must_redraw_popup: *const bool,
    pub intro_message: unsafe extern "C" fn(bool),
    pub win_status_cursor: usize,
    pub win_status_virtcol: usize,
    pub win_status_topline: usize,
    pub win_status_line_count: usize,
    pub win_status_topfill: usize,
    pub win_status_empty: usize,
    pub win_status_recording: usize,
    pub win_status_state: usize,
    pub win_status_visual_mode: usize,
    pub win_status_visual_position: usize,
    pub win_winbar: usize,
    pub visual_position: *const CursorPosition,
    pub visual_mode: *const i32,
    pub show_mode_option: *const i32,
    pub restart_edit: *const i32,
    pub reverse_insert: *const i32,
    pub paste: *const i32,
    pub edit_submode: *const *mut u8,
    pub edit_submode_pre: *const *mut u8,
    pub edit_submode_extra: *const *mut u8,
    pub edit_submode_highlight: *const i32,
    pub message_no_more: *mut bool,
    pub lines_left: *mut i32,
    pub visual_select: *const bool,
    pub win_arabic: usize,
    pub name_buffer: *mut u8,
    pub name_buffer_size: i32,
    pub messages: *const crate::message::Host,
    pub status: *const crate::statusline::StatusHost,
    pub popup: *const crate::popupmenu::Host,
    pub lazyredraw: *const i32,
    pub do_redraw: *const bool,
    pub lifecycle: *const crate::decoration_lifecycle::Host,
    pub min_columns: i32,
    pub matches: *const crate::matches::Host,
    pub search_highlight: *mut crate::matches::Search,
}
unsafe fn field<T>(p: *mut c_void, offset: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(offset).cast() }
}
unsafe fn load<T: Copy>(p: *mut c_void, offset: usize) -> T {
    unsafe { field::<T>(p, offset).read() }
}
unsafe fn first(h: &ScreenHost) -> *mut c_void {
    unsafe {
        let w = &*h.windows;
        // The active tab keeps its window list in firstwin; tp_firstwin is
        // saved only when leaving that tab and can point to closed windows.
        *w.first_win
    }
}
unsafe fn schedule(h: &ScreenHost, window: *mut c_void, kind: i32) {
    unsafe {
        debug_assert!(!window.is_null() || *h.exiting);
        let w = &*h.windows;
        if !*h.exiting && !*h.forbidden && load::<i32>(window, w.win_redraw_type) < kind {
            *field::<i32>(window, w.win_redraw_type) = kind;
            if kind >= 40 {
                *field::<i32>(window, w.win_lines_valid) = 0;
            }
            *h.must_redraw = (*h.must_redraw).max(kind);
        }
    }
}
unsafe fn must_redraw(h: &ScreenHost, kind: i32) {
    unsafe {
        if !*h.forbidden {
            *h.must_redraw = (*h.must_redraw).max(kind);
        }
    }
}
/// # Safety
/// Window is live or null only while exiting; host points to native editor state.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_redraw_later(
    window: *mut c_void,
    kind: i32,
    host: *const ScreenHost,
) {
    unsafe {
        schedule(&*host, window, kind);
    }
}
/// # Safety
/// Host points to live native editor redraw state.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_set_must_redraw(kind: i32, host: *const ScreenHost) {
    unsafe {
        must_redraw(&*host, kind);
    }
}
/// # Safety
/// Host points to native editor windows and redraw state.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_redraw_all_later(kind: i32, host: *const ScreenHost) {
    unsafe {
        let h = &*host;
        let mut window = first(h);
        while !window.is_null() {
            schedule(h, window, kind);
            window = load(window, (*h.windows).win_next);
        }
        must_redraw(h, kind);
    }
}
/// # Safety
/// Host points to native window grids and redraw state.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_screen_invalidate_highlights(host: *const ScreenHost) {
    unsafe {
        let h = &*host;
        let mut window = first(h);
        while !window.is_null() {
            schedule(h, window, 40);
            *field::<bool>(window, h.win_grid_valid) = false;
            window = load(window, (*h.windows).win_next);
        }
    }
}
/// # Safety
/// Buffer and host belong to the native editor.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_redraw_buf_later(
    buffer: *mut c_void,
    kind: i32,
    host: *const ScreenHost,
) {
    unsafe {
        let h = &*host;
        let w = &*h.windows;
        let mut window = first(h);
        while !window.is_null() {
            if load::<*mut c_void>(window, w.win_buffer) == buffer {
                schedule(h, window, kind);
            }
            window = load(window, w.win_next);
        }
    }
}
/// # Safety
/// Host points to a live current buffer and editor windows.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_redraw_curbuf_later(kind: i32, host: *const ScreenHost) {
    unsafe {
        reovim_redraw_buf_later(*(*(*host).windows).current_buf, kind, host);
    }
}
unsafe fn schedule_range(h: &ScreenHost, window: *mut c_void, start: i32, end: i32) {
    unsafe {
        let w = &*h.windows;
        if end >= load::<i32>(window, w.win_topline) && start < load::<i32>(window, w.win_botline) {
            let top = field::<i32>(window, h.win_redraw_top);
            if *top == 0 || *top > start {
                *top = start;
            }
            let bottom = field::<i32>(window, h.win_redraw_bot);
            if *bottom == 0 || *bottom < end {
                *bottom = end;
            }
            schedule(h, window, 10);
        }
    }
}
/// # Safety
/// Window and host point to native editor storage.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_redraw_win_range_later(
    window: *mut c_void,
    start: i32,
    end: i32,
    host: *const ScreenHost,
) {
    unsafe {
        schedule_range(&*host, window, start, end);
    }
}
/// # Safety
/// Window and host point to native editor storage.
#[unsafe(export_name = "reovim_redrawWinline")]
pub unsafe extern "C" fn reovim_redraw_winline(
    window: *mut c_void,
    line: i32,
    host: *const ScreenHost,
) {
    unsafe {
        schedule_range(&*host, window, line, line);
    }
}
/// # Safety
/// Buffer and host point to native editor storage.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_redraw_buf_line_later(
    buffer: *mut c_void,
    line: i32,
    force: bool,
    host: *const ScreenHost,
) {
    unsafe {
        let h = &*host;
        let w = &*h.windows;
        let mut window = first(h);
        while !window.is_null() {
            if load::<*mut c_void>(window, w.win_buffer) == buffer {
                let lines = load::<i32>(buffer, w.buf_lines);
                schedule_range(h, window, line.min(lines), line.min(lines));
                if force && line > load::<i32>(buffer, w.buf_lines) {
                    *field::<i32>(window, h.win_redraw_bot) = line;
                }
            }
            window = load(window, w.win_next);
        }
    }
}
/// # Safety
/// Buffer and host point to native editor storage.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_redraw_buf_range_later(
    buffer: *mut c_void,
    start: i32,
    end: i32,
    host: *const ScreenHost,
) {
    unsafe {
        let h = &*host;
        let w = &*h.windows;
        let mut window = first(h);
        while !window.is_null() {
            if load::<*mut c_void>(window, w.win_buffer) == buffer {
                schedule_range(h, window, start, end);
            }
            window = load(window, w.win_next);
        }
    }
}
/// # Safety
/// Buffer and host point to native editor storage.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_redraw_buf_status_later(
    buffer: *mut c_void,
    host: *const ScreenHost,
) {
    unsafe {
        let h = &*host;
        let w = &*h.windows;
        let mut window = first(h);
        while !window.is_null() {
            if load::<*mut c_void>(window, w.win_buffer) == buffer
                && (load::<i32>(window, w.win_status_height) != 0
                    || (window == *w.current_win
                        && crate::value::window::reovim_global_stl_height(h.windows) != 0)
                    || load::<i32>(window, w.win_bar_height) != 0)
            {
                *field::<bool>(window, w.win_redr_status) = true;
                must_redraw(h, 10);
            }
            window = load(window, w.win_next);
        }
    }
}
/// # Safety
/// Host points to native windows and statusline configuration.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_status_redraw_all(host: *const ScreenHost) {
    unsafe {
        let h = &*host;
        let w = &*h.windows;
        let global = crate::value::window::reovim_global_stl_height(h.windows) != 0;
        let mut window = first(h);
        while !window.is_null() {
            if (!global && load::<i32>(window, w.win_status_height) != 0)
                || window == *w.current_win
                || load::<i32>(window, w.win_bar_height) != 0
            {
                *field::<bool>(window, w.win_redr_status) = true;
                schedule(h, window, 10);
            }
            window = load(window, w.win_next);
        }
    }
}
/// # Safety
/// Buffer and host point to native editor windows and redraw flags.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_status_redraw_buf(buffer: *mut c_void, host: *const ScreenHost) {
    unsafe {
        let h = &*host;
        let w = &*h.windows;
        let global = crate::value::window::reovim_global_stl_height(h.windows) != 0;
        let mut window = first(h);
        while !window.is_null() {
            if load::<*mut c_void>(window, w.win_buffer) == buffer
                && ((!global && load::<i32>(window, w.win_status_height) != 0)
                    || (global && window == *w.current_win)
                    || load::<i32>(window, w.win_bar_height) != 0)
            {
                *field::<bool>(window, w.win_redr_status) = true;
                schedule(h, window, 10);
            }
            window = load(window, w.win_next);
        }
        let current = *w.current_win;
        if *h.ruler != 0
            && load::<i32>(current, w.win_status_height) == 0
            && !load::<bool>(current, w.win_redr_status)
        {
            *h.redraw_cmdline = true;
            schedule(h, current, 10);
        }
    }
}
/// # Safety
/// Host points to native windows and title/tabline redraw flags.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_redraw_statuslines(host: *const ScreenHost) {
    unsafe {
        let h = &*host;
        let w = &*h.windows;
        let mut window = first(h);
        while !window.is_null() {
            if load::<bool>(window, w.win_redr_status) {
                crate::highlight::core::abi::reovim_hlcore_win_check_ns_hl(
                    window,
                    (*h.highlights).core,
                );
                crate::statusline::reovim_win_redr_winbar(window, h.status);
                crate::statusline::reovim_win_redr_status(window, h.status);
            }
            window = load(window, w.win_next);
        }
        crate::highlight::core::abi::reovim_hlcore_win_check_ns_hl(
            ptr::null_mut(),
            (*h.highlights).core,
        );
        if *h.redraw_tabline {
            crate::statusline::reovim_draw_tabline(h.status);
        }
        if *h.need_title {
            crate::value::window::reovim_maketitle(h.windows);
        }
    }
}
unsafe fn last_status(h: &ScreenHost, mut frame: *mut c_void) {
    unsafe {
        let w = &*h.windows;
        let kind = load::<u8>(frame, w.frame_layout) as i32;
        if kind == h.frame_leaf {
            let window = load::<*mut c_void>(frame, w.frame_win);
            *field::<bool>(window, w.win_redr_status) = true;
        } else if kind == h.frame_row {
            frame = load(frame, w.frame_child);
            while !frame.is_null() {
                last_status(h, frame);
                frame = load(frame, w.frame_next);
            }
        } else {
            debug_assert_eq!(kind, h.frame_col);
            frame = load(frame, w.frame_child);
            loop {
                let next = load::<*mut c_void>(frame, w.frame_next);
                if next.is_null() {
                    break;
                }
                frame = next;
            }
            last_status(h, frame);
        }
    }
}
/// # Safety
/// Frame is a non-null native frame tree; host points to live editor state.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_win_redraw_last_status(
    frame: *const c_void,
    host: *const ScreenHost,
) {
    unsafe {
        last_status(&*host, frame.cast_mut());
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FoldInfo {
    pub line: i32,
    pub level: i32,
    pub low_level: i32,
    pub lines: i32,
}
unsafe fn conceal_cursor(h: &ScreenHost, window: *mut c_void) -> bool {
    unsafe {
        let chars = load::<*const u8>(window, h.win_conceal_cursor);
        if *chars == 0 {
            return false;
        }
        let mode =
            if crate::input::state::reovim_get_real_state((*(*(*h.status).digraph).buffers).state)
                & 2
                != 0
            {
                b'v'
            } else if *h.state & 0x10 != 0 {
                b'i'
            } else if *h.state & 1 != 0 {
                b'n'
            } else if *h.state & 8 != 0 {
                b'c'
            } else {
                return false;
            };
        core::ffi::CStr::from_ptr(chars.cast())
            .to_bytes()
            .contains(&mode)
    }
}
/// # Safety
/// Window and host point to live native editor mode and conceal options.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_conceal_cursor_line(
    window: *const c_void,
    host: *const ScreenHost,
) -> bool {
    unsafe { conceal_cursor(&*host, window.cast_mut()) }
}
unsafe fn cursorline_standout(h: &ScreenHost, window: *mut c_void) -> bool {
    unsafe {
        let w = &*h.windows;
        let d = &*h.decorations;
        load::<i32>(window, w.win_cursorline) != 0
            || (window == *w.current_win
                && load::<i64>(window, d.win_conceallevel) > 0
                && !conceal_cursor(h, window))
    }
}
/// # Safety
/// Window and host point to native editor options and mode state.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_win_cursorline_standout(
    window: *const c_void,
    host: *const ScreenHost,
) -> bool {
    unsafe { cursorline_standout(&*host, window.cast_mut()) }
}
/// # Safety
/// Window and fold-info output reference live native editor storage.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_win_update_cursorline(
    window: *mut c_void,
    info: *mut FoldInfo,
    host: *const ScreenHost,
) {
    unsafe {
        let h = &*host;
        let w = &*h.windows;
        *field::<i32>(window, h.win_cursorline_row) = if cursorline_standout(h, window) {
            load(window, w.win_cursor)
        } else {
            0
        };
        if load::<i32>(window, w.win_cursorline) != 0 {
            *info = fold_info_direct(window, load(window, w.win_cursor));
            if (*info).level != 0 && (*info).lines > 0 {
                *field::<i32>(window, h.win_cursorline_row) = (*info).line;
            }
        }
    }
}
/// # Safety
/// Host references the active native current window and cursor/conceal state.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_conceal_check_cursor_line(host: *const ScreenHost) {
    unsafe {
        let h = &*host;
        let w = &*h.windows;
        let d = &*h.decorations;
        let should = conceal_cursor(h, *w.current_win);
        if load::<i64>(*w.current_win, d.win_conceallevel) <= 0 || *h.conceal_used == should {
            return;
        }
        let window = *w.current_win;
        let line = load::<i32>(window, w.win_cursor);
        schedule_range(h, window, line, line);
        if crate::decoration::reovim_decor_conceal_line(
            *w.current_win,
            load::<i32>(*w.current_win, w.win_cursor) - 1,
            true,
            h.decorations,
        ) {
            h.changed_window(*w.current_win);
        }
        h.cursor_columns(*w.current_win, true);
    }
}
/// # Safety
/// Window and host point to live native number/status column caches.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_number_width(window: *mut c_void, host: *const ScreenHost) -> i32 {
    unsafe {
        let h = &*host;
        let w = &*h.windows;
        let d = &*h.decorations;
        let mut line = if load::<i32>(window, w.win_relativenumber) != 0
            && load::<i32>(window, w.win_number) == 0
        {
            load::<i32>(window, w.win_view_height)
        } else {
            load::<i32>(load::<*mut c_void>(window, w.win_buffer), w.buf_lines)
        };
        if line == load::<i32>(window, h.win_nrwidth_line_count) {
            return load(window, h.win_nrwidth_width);
        }
        *field::<i32>(window, h.win_nrwidth_line_count) = line;
        if *load::<*const u8>(window, w.win_statuscolumn) != 0 {
            *field::<i32>(window, h.win_statuscol_line_count) = 0;
            let width = i32::from(
                load::<i32>(window, w.win_number) != 0
                    || load::<i32>(window, w.win_relativenumber) != 0,
            ) * load::<i64>(window, h.win_number_width) as i32;
            *field::<i32>(window, h.win_nrwidth_width) = width;
            return width;
        }
        let mut width = 0;
        loop {
            line /= 10;
            width += 1;
            if line <= 0 {
                break;
            }
        }
        width = width.max(load::<i64>(window, h.win_number_width) as i32 - 1);
        if width < 2
            && (d.meta_total)(load(window, w.win_buffer), 3) != 0
            && load::<i32>(window, d.win_min_sign_width) == -2
        {
            width = 2;
        }
        *field::<i32>(window, h.win_nrwidth_width) = width;
        width
    }
}
/// # Safety
/// Window and host reference native sign-width caches and decoration marktree.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_win_redraw_signcols(
    window: *mut c_void,
    host: *const ScreenHost,
) -> bool {
    unsafe {
        let h = &*host;
        let w = &*h.windows;
        let d = &*h.decorations;
        let buffer = load::<*mut c_void>(window, w.win_buffer);
        if !load::<bool>(buffer, d.buf_sign_auto)
            && (*load::<*const u8>(window, w.win_statuscolumn) != 0
                || (load::<i32>(window, h.win_max_sign_width) > 1
                    && load::<i32>(window, d.win_min_sign_width)
                        != load::<i32>(window, h.win_max_sign_width)))
        {
            *field::<bool>(buffer, d.buf_sign_auto) = true;
            crate::decoration::reovim_buf_signcols_count_range(
                buffer,
                0,
                load::<i32>(buffer, w.buf_lines) - 1,
                i32::MAX,
                0,
                h.decorations,
            );
        }
        let maximum = field::<i32>(buffer, d.buf_sign_max);
        let counts = field::<i32>(buffer, d.buf_sign_count);
        while *maximum > 0 && *counts.add((*maximum - 1) as usize) == 0 {
            *maximum -= 1;
        }
        let mut width = load::<i32>(window, h.win_max_sign_width).min(*maximum);
        let rebuild = *maximum != load::<i32>(buffer, h.buf_sign_last_max)
            && *load::<*const u8>(window, w.win_statuscolumn) != 0;
        if rebuild {
            *field::<i32>(window, h.win_nrwidth_line_count) = 0;
        } else if load::<i32>(window, d.win_min_sign_width) == 0
            && load::<i32>(window, h.win_max_sign_width) == 1
        {
            width = i32::from((d.meta_total)(buffer, 3) > 0);
        }
        let old = load::<i32>(window, h.win_sign_width);
        *field::<i32>(window, h.win_sign_width) =
            0.max(load::<i32>(window, d.win_min_sign_width)).max(width);
        load::<i32>(window, h.win_sign_width) != old || rebuild
    }
}
/// # Safety
/// Window and host point to native fold-column and minimum-width options.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_compute_foldcolumn(
    window: *mut c_void,
    col: i32,
    host: *const ScreenHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let w = &*h.windows;
        let fold = crate::value::window::reovim_win_fdccol_count(window, h.windows);
        let min = if window == *w.current_win && *h.min_width == 0 {
            1
        } else {
            *h.min_width as i32
        };
        fold.min(load::<i32>(window, w.win_view_width) - (col + min))
    }
}
/// # Safety
/// Host references native title/icon flags and the pending title-update slot.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_redraw_custom_title_later(host: *const ScreenHost) -> bool {
    unsafe {
        let h = &*host;
        if (*h.icon != 0 && *h.status_syntax & 1 != 0)
            || (*h.title != 0 && *h.status_syntax & 2 != 0)
        {
            *h.need_title = true;
            true
        } else {
            false
        }
    }
}
/// # Safety
/// Host references live command/ruler geometry and option state.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_comp_col(host: *const ScreenHost) {
    unsafe {
        let h = &*host;
        let status = crate::value::window::reovim_last_stl_height(false, h.windows) > 0;
        *h.command_column = 0;
        *h.ruler_column = 0;
        if *h.ruler != 0 {
            *h.ruler_column = (if *h.ruler_width != 0 {
                *h.ruler_width
            } else {
                17
            }) + 1;
            if !status {
                *h.command_column = *h.ruler_column;
            }
        }
        if *h.showcmd != 0 && **h.showcmd_location == b'l' {
            *h.command_column += 10;
            if *h.ruler == 0 || status {
                *h.command_column += 1;
            }
        }
        *h.command_column = *h.columns - *h.command_column;
        *h.ruler_column = *h.columns - *h.ruler_column;
        if *h.command_column <= 0 {
            *h.command_column = 1;
        }
        if *h.ruler_column <= 0 {
            *h.ruler_column = 1;
        }
        crate::value::expression::evaluator::vars::reovim_vars_set_number(
            h.echo_space_index,
            (*h.command_column - 1) as i64,
            (*h.messages).vars,
        );
    }
}

unsafe fn end_row(h: &ScreenHost, win: *mut c_void) -> i32 {
    unsafe {
        let w = &*h.windows;
        load::<i32>(win, w.win_row) + load::<i32>(win, w.win_height)
    }
}
unsafe fn end_col(h: &ScreenHost, win: *mut c_void) -> i32 {
    unsafe {
        let w = &*h.windows;
        load::<i32>(win, w.win_col) + load::<i32>(win, w.win_width)
    }
}
unsafe fn frame_window(h: &ScreenHost, mut frame: *mut c_void) -> *mut c_void {
    unsafe {
        let w = &*h.windows;
        while load::<u8>(frame, w.frame_layout) as i32 != h.frame_leaf {
            frame = load(frame, w.frame_child);
        }
        load(frame, w.frame_win)
    }
}
unsafe fn separator_connected(
    h: &ScreenHost,
    win: *mut c_void,
    corner: i32,
    horizontal: bool,
) -> bool {
    unsafe {
        let w = &*h.windows;
        let before = if horizontal {
            corner == 0 || corner == 2
        } else {
            corner == 0 || corner == 1
        };
        let separator = if horizontal {
            if corner == 0 || corner == 1 {
                load::<i32>(win, w.win_row) - 1
            } else {
                end_row(h, win)
            }
        } else if corner == 0 || corner == 2 {
            load::<i32>(win, w.win_col) - 1
        } else {
            end_col(h, win)
        };
        let layout = if horizontal { h.frame_row } else { h.frame_col };
        let sibling_offset = if before { w.frame_prev } else { w.frame_next };
        let mut frame = load::<*mut c_void>(win, w.win_frame);
        loop {
            let parent = load::<*mut c_void>(frame, w.frame_parent);
            if parent.is_null() {
                break;
            }
            let sibling = load::<*mut c_void>(frame, sibling_offset);
            if load::<u8>(parent, w.frame_layout) as i32 == layout && !sibling.is_null() {
                frame = sibling;
                break;
            }
            frame = parent;
        }
        if load::<*mut c_void>(frame, w.frame_parent).is_null() {
            return false;
        }
        while load::<u8>(frame, w.frame_layout) as i32 != h.frame_leaf {
            frame = load(frame, w.frame_child);
            let parent = load::<*mut c_void>(frame, w.frame_parent);
            if load::<u8>(parent, w.frame_layout) as i32 == layout && before {
                while !load::<*mut c_void>(frame, w.frame_next).is_null() {
                    frame = load(frame, w.frame_next);
                }
            } else {
                while !load::<*mut c_void>(frame, w.frame_next).is_null() {
                    let current = frame_window(h, frame);
                    let end = if horizontal {
                        load::<i32>(current, w.win_row) + load::<i32>(frame, w.frame_height)
                    } else {
                        load::<i32>(current, w.win_col) + load::<i32>(frame, w.frame_width)
                    };
                    if end >= separator {
                        break;
                    }
                    frame = load(frame, w.frame_next);
                }
            }
        }
        let target = load::<*mut c_void>(frame, w.frame_win);
        if horizontal {
            separator == load::<i32>(target, w.win_row) - 1 || separator == end_row(h, target)
        } else {
            separator == load::<i32>(target, w.win_col) - 1 || separator == end_col(h, target)
        }
    }
}
unsafe fn corner_connector(h: &ScreenHost, win: *mut c_void, corner: i32) -> u32 {
    unsafe {
        let index = if separator_connected(h, win, corner, false) {
            if separator_connected(h, win, corner, true) {
                2
            } else if corner == 0 || corner == 2 {
                3
            } else {
                4
            }
        } else if corner == 0 || corner == 1 {
            5
        } else {
            6
        };
        load(win, h.win_separator_chars[index])
    }
}
macro_rules! screen_export {
    ($name:ident, ($($arg:ident : $ty:ty),*) -> $ret:ty, $h:ident, $body:block) => {
        /// # Safety
        /// Host and window/frame/grid pointers obey the native redraw contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name($($arg: $ty,)* host: *const ScreenHost) -> $ret {
            unsafe { let $h = &*host; $body }
        }
    };
}
screen_export!(reovim_hsep_connected, (win: *mut c_void, corner: i32) -> bool, h, { separator_connected(h, win, corner, true) });
screen_export!(reovim_vsep_connected, (win: *mut c_void, corner: i32) -> bool, h, { separator_connected(h, win, corner, false) });
screen_export!(reovim_get_corner_sep_connector, (win: *mut c_void, corner: i32) -> u32, h, { corner_connector(h, win, corner) });
screen_export!(reovim_draw_vsep_win, (win: *mut c_void) -> (), h, {
    let w = &*h.windows;
    if load::<i32>(win, w.win_vsep) == 0 { return; }
    let mut row = load::<i32>(win, w.win_row);
    while row < end_row(h, win) {
        crate::grid::controller::abi::reovim_grid_grid_line_start((h.default_view.cast_mut()).cast(), row, (*h.messages).grids);
        crate::grid::controller::abi::reovim_grid_grid_line_put_schar(end_col(h, win), load(win, h.win_separator_chars[0]), (h.window_highlight)(win, h.separator_hl), (*h.messages).grids);
        crate::grid::controller::abi::reovim_grid_grid_line_flush((*h.messages).grids); row += 1;
    }
});
screen_export!(reovim_draw_hsep_win, (win: *mut c_void) -> (), h, {
    let w = &*h.windows;
    if load::<i32>(win, w.win_hsep) == 0 { return; }
    crate::grid::controller::abi::reovim_grid_grid_line_start((h.default_view.cast_mut()).cast(), end_row(h, win), (*h.messages).grids);
    crate::grid::controller::abi::reovim_grid_grid_line_fill(load(win, w.win_col), end_col(h, win), load(win, h.win_separator_chars[1]), (h.window_highlight)(win, h.separator_hl), (*h.messages).grids);
    crate::grid::controller::abi::reovim_grid_grid_line_flush((*h.messages).grids);
});
screen_export!(reovim_draw_sep_connectors_win, (win: *mut c_void) -> (), h, {
    let w = &*h.windows;
    if crate::value::window::reovim_global_stl_height(h.windows) == 0 || !(load::<i32>(win, w.win_hsep) == 1 || load::<i32>(win, w.win_vsep) == 1) { return; }
    let attr = (h.window_highlight)(win, h.separator_hl);
    let bottom = load::<i32>(win, w.win_hsep) == 0;
    let right = load::<i32>(win, w.win_vsep) == 0;
    let mut edges = [false; 2];
    for (i, layout) in [h.frame_col, h.frame_row].into_iter().enumerate() {
        let mut frame = load::<*mut c_void>(win, w.win_frame);
        loop {
            let parent = load::<*mut c_void>(frame, w.frame_parent);
            if parent.is_null() { break; }
            if load::<u8>(parent, w.frame_layout) as i32 == layout && !load::<*mut c_void>(frame, w.frame_prev).is_null() { break; }
            frame = parent;
        }
        edges[i] = load::<*mut c_void>(frame, w.frame_parent).is_null();
    }
    let corners = [!(edges[0] || edges[1]), !(edges[0] || right), !(bottom || edges[1]), !(bottom || right)];
    for (corner, draw) in corners.into_iter().enumerate() {
        if draw {
            let row = if corner < 2 { load::<i32>(win, w.win_row) - 1 } else { end_row(h, win) };
            let col = if corner % 2 == 0 { load::<i32>(win, w.win_col) - 1 } else { end_col(h, win) };
            crate::grid::controller::abi::reovim_grid_grid_line_start((h.default_view.cast_mut()).cast(), row, (*h.messages).grids);
            crate::grid::controller::abi::reovim_grid_grid_line_put_schar(col, corner_connector(h, win, corner as i32), attr, (*h.messages).grids);
            crate::grid::controller::abi::reovim_grid_grid_line_flush((*h.messages).grids);
        }
    }
});
screen_export!(reovim_win_scroll_lines, (win: *mut c_void, row: i32, count: i32) -> (), h, {
    if !reovim_redrawing(h.lazyredraw,h.do_redraw,h) || count == 0 { return; }
    let w = &*h.windows;
    let mut col = 0; let mut row_offset = 0;
    let grid = crate::grid::controller::abi::reovim_grid_grid_adjust(field::<crate::grid::controller::View>(win, w.win_gridview), &mut row_offset, &mut col, (*h.messages).grids);
    let width = ((*grid).cols - col).min(load(win, w.win_view_width));
    let height = ((*grid).rows - row_offset).min(load(win, w.win_view_height));
    if row + count.wrapping_abs() >= height { return; }
    if count < 0 { crate::grid::controller::abi::reovim_grid_grid_del_lines(grid, row + row_offset, -count, height + row_offset, col, width, (*h.messages).grids); }
    else { crate::grid::controller::abi::reovim_grid_grid_ins_lines(grid, row + row_offset, count, height + row_offset, col, width, (*h.messages).grids); }
});
screen_export!(reovim_win_draw_end, (win: *mut c_void, cell: u32, margin: bool, start: i32, end: i32, highlight: i32) -> (), h, {
    debug_assert!(highlight >= 0 && highlight < h.highlight_count);
    let w = &*h.windows;
    let width = load::<i32>(win, w.win_view_width);
    let fold = reovim_compute_foldcolumn(win, 0, h);
    let signs = load::<i32>(win, h.win_sign_width);
    for row in start..end {
        crate::grid::controller::abi::reovim_grid_grid_line_start(field::<crate::grid::controller::View>(win, w.win_gridview), row, (*h.messages).grids);
        let mut n = 0;
        if margin {
            if fold > 0 { n = crate::grid::controller::abi::reovim_grid_grid_line_fill(n, width.min(n + fold), h.space, (h.window_highlight)(win, h.fold_hl), (*h.messages).grids); }
            if signs > 0 { n = crate::grid::controller::abi::reovim_grid_grid_line_fill(n, width.min(n + signs * 2), h.space, (h.window_highlight)(win, h.sign_hl), (*h.messages).grids); }
            if (load::<i32>(win, w.win_number) != 0 || load::<i32>(win, w.win_relativenumber) != 0) && !core::ffi::CStr::from_ptr((*h.compatibility).cast()).to_bytes().contains(&b'n') {
                let number = reovim_number_width(win, h) + 1;
                n = crate::grid::controller::abi::reovim_grid_grid_line_fill(n, width.min(n + number), h.space, (h.window_highlight)(win, h.number_hl), (*h.messages).grids);
            }
        }
        let attr = (h.window_highlight)(win, highlight);
        if n < width { crate::grid::controller::abi::reovim_grid_grid_line_put_schar(n, cell, attr, (*h.messages).grids); n += 1; }
        crate::grid::controller::abi::reovim_grid_grid_line_clear_end(n, width, crate::highlight::core::abi::reovim_hlcore_win_bg_attr(win, (*h.highlights).core), attr, (*h.messages).grids);
        if load::<i32>(win, h.win_rightleft) != 0 { crate::grid::controller::abi::reovim_grid_grid_line_mirror(width, (*h.messages).grids); }
        crate::grid::controller::abi::reovim_grid_grid_line_flush((*h.messages).grids);
    }
});

unsafe fn end_search(h: &ScreenHost) {
    unsafe {
        if (*h.search_program).is_null() {
            return;
        }
        crate::regex::boundaries::reovim_regex_free_program(
            (*h.search_program).cast(),
            &raw const reovim_regex_boundary_host,
        );
        *h.search_program = ptr::null_mut();
    }
}
unsafe fn recording_mode(h: &ScreenHost, highlight: i32) {
    unsafe {
        if crate::options::reovim_shortmess(b'q' as i32, (*h.messages).options) {
            return;
        }
        crate::message::reovim_msg_puts_hl(
            ((*(*h.messages).prompt_input).translate)(c"recording".as_ptr().cast()),
            highlight,
            false,
            h.messages,
        );
        // snprintf's %c uses the low unsigned byte, including a NUL register.
        let text = [b' ', b'@', *h.recording_register as u8, 0];
        crate::message::reovim_msg_puts_hl(text.as_ptr(), highlight, false, h.messages);
    }
}
unsafe fn clear_mode(h: &ScreenHost) {
    unsafe {
        let row = *h.message_row;
        let col = *h.message_col;
        crate::message::reovim_msg_ext_ui_flush(h.messages);
        reovim_msg_pos_mode(h);
        if *h.recording_register != 0 {
            recording_mode(h, h.mode_highlight);
        }
        crate::message::reovim_msg_clr_eos(h.messages);
        crate::message::reovim_msg_ext_flush_showmode(h.messages);
        *h.message_col = col;
        *h.message_row = row;
    }
}
screen_export!(reovim_end_search_hl, () -> (), h, { end_search(h); });
screen_export!(reovim_start_search_hl, () -> (), h, {
    if *h.highlight_search == 0 || *h.no_highlight_search { return; }
    end_search(h); crate::search::patterns::reovim_last_pat_prog(h.search_match.cast(), (*(*h.messages).options).completion_search);
    *h.search_timeout = crate::profile::reovim_profile_setlimit(*h.redraw_time, (*h.matches).clock);
});
screen_export!(reovim_recording_mode, (highlight: i32) -> (), h, { recording_mode(h, highlight); });
screen_export!(reovim_clearmode, () -> (), h, { clear_mode(h); });
screen_export!(reovim_skip_showmode, () -> bool, h, {
    if *h.global_busy != 0 || *h.message_silent != 0 || !reovim_redrawing(h.lazyredraw,h.do_redraw,h) || (crate::input::buffer::reovim_char_avail((*(*h.messages).prompt_input).buffers) && !*h.key_typed) {
        *h.redraw_mode = true; return true;
    }
    false
});
screen_export!(reovim_unshowmode, (force: bool) -> (), h, {
    if !reovim_redrawing(h.lazyredraw,h.do_redraw,h) || (!force && crate::input::buffer::reovim_char_avail((*(*h.messages).prompt_input).buffers) && !*h.key_typed) { *h.redraw_cmdline = true; }
    else { clear_mode(h); }
});
screen_export!(reovim_setcursor_mayforce, (win: *mut c_void, force: bool) -> (), h, {
    if force || reovim_redrawing(h.lazyredraw,h.do_redraw,h) {
        h.validate_cursor(win);
        let w = &*h.windows;
        let mut row = load::<i32>(win, w.win_wrow);
        let mut col = load::<i32>(win, w.win_wcol);
        if load::<i32>(win, h.win_rightleft) != 0 {
            let position = field::<i32>(win, w.win_cursor);
            let cursor = crate::storage::memline::reovim_ml_get_buf(load(win, w.win_buffer), *position, (*(*h.status).storage_buffer).memline).add(*position.add(1) as usize);
            let width = if crate::statusline::cluster_cells(cursor, &*h.status) == 2 && crate::unicode::reovim_isprint(crate::utf8::reovim_utf_ptr2char(cursor), (*(*h.messages).text).chartab) { 2 } else { 1 };
            col = load::<i32>(win, w.win_view_width) - load::<i32>(win, w.win_wcol) - width;
        }
        let grid = crate::grid::controller::abi::reovim_grid_grid_adjust(field::<crate::grid::controller::View>(win, w.win_gridview), &mut row, &mut col, (*h.messages).grids);
        if !grid.is_null() { crate::ui::reovim_ui_grid_cursor_goto((*grid).handle, row, col, (*h.messages).ui); }
    }
});

unsafe fn allocate_default_grid(h: &ScreenHost) -> bool {
    unsafe {
        if *h.allocating_grid {
            return false;
        }
        *h.allocating_grid = true;
        let grid = h.default_grid;
        if (!(*grid).chars.is_null() && *h.rows == (*grid).rows && *h.columns == (*grid).cols)
            || *h.rows == 0
            || *h.columns == 0
        {
            *h.allocating_grid = false;
            return false;
        }
        crate::grid::controller::abi::reovim_grid_grid_alloc(
            grid,
            *h.rows,
            *h.columns,
            true,
            true,
            (*h.messages).grids,
        );
        crate::statusline::reovim_stl_clear_click_defs(
            (*h.tab_click_definitions).cast(),
            *h.tab_click_count,
            h.status,
        );
        *h.tab_click_definitions = crate::statusline::reovim_stl_alloc_click_defs(
            (*h.tab_click_definitions).cast(),
            *h.columns,
            h.tab_click_count,
            h.status,
        )
        .cast();
        (*grid).comp_height = *h.rows;
        (*grid).comp_width = *h.columns;
        (*grid).handle = 1;
        *h.allocating_grid = false;
        true
    }
}
unsafe fn clear_screen(h: &ScreenHost) {
    unsafe {
        crate::message::reovim_msg_check_for_delay(false, h.messages);
        let grid = h.default_grid;
        if *h.starting == 2 || (*grid).chars.is_null() {
            return;
        }
        let mut row = 0;
        while row < (*grid).rows {
            crate::grid::controller::abi::reovim_grid_grid_clear_line(
                grid,
                *(*grid).line_offset.add(row as usize),
                (*grid).cols,
                true,
                (*h.messages).grids,
            );
            row += 1;
        }
        (h.grid_clear_event)(1);
        crate::compositor::reovim_ui_comp_set_screen_valid(true, (*h.messages).compositor);
        *h.fast_namespace = -1;
        *h.clear_commandline = false;
        *h.mode_displayed = false;
        reovim_redraw_all_later(40, h);
        *h.cmdline_last_drawn = false;
        *h.redraw_cmdline = true;
        *h.redraw_tabline.cast_mut() = true;
        *h.redraw_popup = true;
        crate::popupmenu::reovim_pum_invalidate(h.popup);
        let w = &*h.windows;
        let mut win = first(h);
        while !win.is_null() {
            if load::<bool>(win, w.win_floating) {
                *field::<i32>(win, w.win_redraw_type) = 50;
            }
            win = load(win, w.win_next);
        }
        if *h.must_redraw == 50 {
            *h.must_redraw = 40;
        }
        crate::completion::reovim_compute_cmdrow((*h.messages).options);
        *h.message_row = *h.command_row;
        *h.message_col = 0;
        crate::message::reovim_msg_reset_scroll(h.messages);
        *h.message_didany = false;
        *h.message_didout = false;
        if (h.message_highlight)() > 0
            && crate::message::reovim_msg_use_grid(h.messages)
            && !(*h.message_grid).chars.is_null()
        {
            crate::grid::controller::abi::reovim_grid_grid_invalidate(
                h.message_grid,
                (*h.messages).grids,
            );
            crate::message::reovim_msg_grid_validate(h.messages);
            *h.message_grid_invalid = false;
            *h.clear_commandline = true;
        }
    }
}
screen_export!(reovim_default_grid_alloc, () -> bool, h, { allocate_default_grid(h) });
screen_export!(reovim_screenclear, () -> (), h, { clear_screen(h); });

pub(crate) unsafe fn clear() {
    unsafe { reovim_screenclear((*crate::spell::language::host()).screen) }
}

screen_export!(reovim_screen_resize, (width: i32, height: i32) -> (), h, {
    if *h.updating_screen || *h.resizing_screen || reovim_cmdline_number_prompt((*h.messages).command_mode,h) { return; }
    if width < 0 || height < 0 { return; }
    if *h.state == 0x2001 || *h.state == 0x4000 { *h.state.cast_mut() = 0x4000; return; }
    *h.resizing_screen = true;
    *h.rows.cast_mut() = height; *h.columns.cast_mut() = width;
    check_size(crate::value::window::reovim_min_rows_for_all_tabpages(h.windows),h.min_columns,h);
    let w = &*h.windows;
    if !*(*(*h.messages).ui).extensions.add(4) {
        let max_height = *h.rows - h.minimum_rows(*w.current_tab) + 1;
        if *h.command_height > 0 && *h.command_height > max_height as i64 {
            *h.command_height = max_height.max(1) as i64;
            *field::<i64>(*w.current_tab, h.tab_command_height) = *h.command_height;
        }
        let mut tab = *w.first_tab;
        while !tab.is_null() {
            if tab != *w.current_tab {
                let max_height = *h.rows - h.minimum_rows(tab) + 1;
                let used = field::<i64>(tab, h.tab_command_height);
                if *used > 0 && *used > max_height as i64 { *used = max_height.max(1) as i64; }
            }
            tab = load(tab, w.tab_next);
        }
    }
    let height = *h.rows; let width = *h.columns;
    *h.option_lines = *h.rows as i64; *h.option_columns = *h.columns as i64;
    (h.resize_event)(1, width as i64, height as i64);
    let mut retries = 0;
    *h.resizing_autocmd = true;
    while allocate_default_grid(h) {
        crate::compositor::reovim_ui_comp_set_screen_valid(false, (*h.messages).compositor);
        if !(*h.message_grid).chars.is_null() { *h.message_grid_invalid = true; }
        *h.redrawing_disabled += 1;
        crate::value::window::reovim_win_new_screensize(h.windows); reovim_comp_col(h);
        *h.redrawing_disabled -= 1;
        retries += 1;
        if retries > 3 { break; }
        crate::autocmd::dispatch::reovim_autocmd_apply(135, ptr::null_mut(), ptr::null_mut(), false, *w.current_buf, &raw const reovim_autocmd_dispatch_host);
    }
    *h.resizing_autocmd = false;
    reovim_redraw_all_later(50, h);
    if *h.state != 0x3000 && *h.state != 0x5000 { clear_screen(h); }
    if *h.starting != 2 {
        crate::value::window::reovim_maketitle(h.windows); h.changed_above_cursor(); h.invalidate_bottom(*w.current_win);
        if *h.state == 0x3000 || *h.state == 0x5000 || *h.exmode || ((*h.state & 8) != 0 && command_one_key(h)) {
            if (*h.state & 8) != 0 { reovim_update_screen(h); }
            if !(*h.message_grid).chars.is_null() { crate::message::reovim_msg_grid_validate(h.messages); }
            crate::compositor::reovim_ui_comp_set_screen_valid(true, (*h.messages).compositor); crate::message::reovim_repeat_message(h.messages);
        } else {
            if load::<i32>(*w.current_win, w.win_scrollbind) != 0 { crate::value::normal_mode::scrollbind::reovim_do_check_scrollbind(true, &raw const reovim_normal_mode_host); }
            if (*h.state & 8) != 0 {
                *h.redraw_popup = false; reovim_update_screen(h); crate::completion::reovim_redrawcmdline((*h.messages).options);
                if crate::popupmenu::reovim_pum_drawn(h.popup) { crate::completion::reovim_cmdline_pum_display(false, (*h.messages).options); }
            } else {
                h.update_topline(*w.current_win);
                if crate::popupmenu::reovim_pum_drawn(h.popup) { *h.redraw_popup = false; crate::input::complete::reovim_ins_compl_show_pum((*h.popup).completion); }
                reovim_update_screen(h);
                if reovim_redrawing(h.lazyredraw,h.do_redraw,h) { reovim_setcursor(h); }
            }
        }
        crate::ui::reovim_ui_flush((*h.messages).ui);
    }
    *h.resizing_screen = false;
});

screen_export!(reovim_update_screen, () -> i32, h, {
    let w = &*h.windows;
    if *h.may_intro && !(h.show_intro)() { schedule(h, *w.first_win, 40); *h.may_intro = false; }
    let global_status = crate::value::window::reovim_global_stl_height(h.windows) > 0;
    if *h.resizing_autocmd || (*h.default_grid).chars.is_null() { return 0; }
    if *h.need_diff_redraw { crate::diff::reovim_diff_redraw(true); }
    if !reovim_redrawing(h.lazyredraw,h.do_redraw,h) || *h.updating_screen || reovim_cmdline_number_prompt((*h.messages).command_mode,h) { return 0; }
    let mut kind = *h.must_redraw;
    *h.must_redraw = 0; *h.updating_screen.cast_mut() = true;
    *h.display_tick = (*h.display_tick).wrapping_add(1);
    if crate::grid::controller::abi::reovim_grid_schar_cache_clear_if_full((*h.messages).grids) { kind = kind.max(50); }
    if *h.message_did_scroll { *h.message_did_scroll = false; *h.message_scrolled_flush = 0; }
    if kind >= 50 || !(*h.default_grid).valid { crate::compositor::reovim_ui_comp_set_screen_valid(false, (*h.messages).compositor); }
    if *h.message_scrolled != 0 || *h.message_grid_invalid {
        *h.clear_commandline = true;
        let valid = (*h.rows - crate::message::reovim_msg_scrollsize(h.messages)).max(0);
        if !(*h.message_grid).chars.is_null() {
            let mut i = 0;
            while i < crate::message::reovim_msg_scrollsize(h.messages).min((*h.message_grid).rows) {
                crate::grid::controller::abi::reovim_grid_grid_clear_line(h.message_grid, *(*h.message_grid).line_offset.add(i as usize), (*h.message_grid).cols, (i as i64) < *h.command_height, (*h.messages).grids);
                i += 1;
            }
        }
        (*h.message_grid).throttled = false;
        let mut invalidated = false;
        if kind == 40 && !*(*(*h.messages).ui).extensions.add(6) && *h.message_scrolled != 0 {
            invalidated = crate::compositor::reovim_ui_comp_set_screen_valid(false, (*h.messages).compositor);
            let mut i = valid;
            while (i as i64) < *h.rows as i64 - *h.command_height {
                crate::grid::controller::abi::reovim_grid_grid_clear_line(h.default_grid, *(*h.default_grid).line_offset.add(i as usize), *h.columns, false, (*h.messages).grids); i += 1;
            }
            let mut win = first(h);
            while !win.is_null() {
                if !load::<bool>(win, w.win_floating) {
                    if end_row(h, win) > valid { let redraw = field::<i32>(win, w.win_redraw_type); *redraw = (*redraw).max(40); }
                    if !global_status && end_row(h, win) + load::<i32>(win, w.win_status_height) > valid { *field::<bool>(win, w.win_redr_status) = true; }
                }
                win = load(win, w.win_next);
            }
            if global_status && *h.rows as i64 - *h.command_height - 1 > valid as i64 { *field::<bool>(*w.current_win, w.win_redr_status) = true; }
        }
        crate::message::reovim_msg_grid_set_pos(*h.rows - *h.command_height as i32, false, h.messages);
        *h.message_grid_invalid = false;
        if invalidated { crate::compositor::reovim_ui_comp_set_screen_valid(true, (*h.messages).compositor); }
        *h.message_scrolled = 0; *h.message_scrolled_flush = 0; *h.message_discount = 0; *h.need_wait_return = false;
    }
    crate::value::window::reovim_win_ui_flush(true, h.windows); crate::completion::reovim_compute_cmdrow((*h.messages).options);
    let mut highlights_changed = false;
    if *(*h.highlights).need_changed { crate::highlight_group::reovim_highlight_changed(h.highlights); highlights_changed = true; }
    if kind == 50 {
        clear_screen(h); crate::completion::reovim_cmdline_screen_cleared((*h.messages).options);
        if *(*(*h.messages).ui).extensions.add(4) { (h.clear_message_event)(); }
        kind = 40; *h.must_redraw = 0;
    } else if !(*h.default_grid).valid { crate::grid::controller::abi::reovim_grid_grid_invalidate(h.default_grid, (*h.messages).grids); (*h.default_grid).valid = true; }
    if kind == 40 && *h.clear_commandline && !*(*(*h.messages).ui).extensions.add(4) {
        crate::grid::controller::abi::reovim_grid_grid_clear((h.default_view.cast_mut()).cast(), *h.rows - *h.command_height as i32, *h.rows, 0, *h.columns, 0, (*h.messages).grids);
    }
    crate::compositor::reovim_ui_comp_set_screen_valid(true, (*h.messages).compositor);
    crate::decoration::reovim_decor_providers_start(h.providers);
    if crate::highlight::core::abi::reovim_hlcore_win_check_ns_hl(ptr::null_mut(), (*h.highlights).core) { *h.redraw_cmdline = true; *h.redraw_tabline.cast_mut() = true; }
    if *h.clear_commandline { crate::message::reovim_msg_check_for_delay(false, h.messages); }
    if load::<i32>(*w.current_win, w.win_redraw_type) < 40 {
        let win = *w.current_win;
        let width = if load::<i32>(win, w.win_number) != 0 || load::<i32>(win, w.win_relativenumber) != 0 || *load::<*mut u8>(win, w.win_statuscolumn) != 0 { reovim_number_width(win, h) } else { 0 };
        if load::<i32>(*w.current_win, h.win_current_nrwidth) != width { *field::<i32>(*w.current_win, w.win_redraw_type) = 40; }
    }
    if load::<i32>(*w.current_win, w.win_redraw_type) == 20 { h.update_cursor_want(); }
    if *h.redraw_tabline || kind >= 40 {
        crate::highlight::core::abi::reovim_hlcore_update_window_hl(*w.current_win, kind >= 40, (*h.highlights).core);
        let mut tab = *w.first_tab;
        while !tab.is_null() {
            if tab != *w.current_tab { crate::highlight::core::abi::reovim_hlcore_update_window_hl(load(tab, w.tab_current), kind >= 40, (*h.highlights).core); }
            tab = load(tab, w.tab_next);
        }
        crate::statusline::reovim_draw_tabline(h.status);
    }
    let mut win = first(h);
    while !win.is_null() {
        crate::highlight::core::abi::reovim_hlcore_update_window_hl(win, kind >= 40 || highlights_changed, (*h.highlights).core);
        let buffer = load::<*mut c_void>(win, w.win_buffer);
        if load::<bool>(buffer, h.buffer_modified) {
            if load::<u64>(buffer, h.buffer_syntax_tick) < *h.display_tick && crate::syntax::reovim_syntax_present(win, h.syntax) {
                crate::syntax::reovim_syn_stack_apply_changes(buffer, h.syntax);
                *field::<u64>(buffer, h.buffer_syntax_tick) = *h.display_tick;
            }
            if load::<u64>(buffer, h.buffer_decoration_tick) < *h.display_tick {
                crate::decoration::reovim_decor_providers_invoke_buf(buffer, h.providers);
                *field::<u64>(buffer, h.buffer_decoration_tick) = *h.display_tick;
            }
        }
        win = load(win, w.win_next);
    }
    let mut did_one = false; *h.search_program = ptr::null_mut();
    win = first(h);
    while !win.is_null() {
        let grid = field::<crate::compositor::Grid>(win, w.win_grid);
        if load::<i32>(win, w.win_redraw_type) == 50 && load::<bool>(win, w.win_floating) && !(*grid).chars.is_null() {
            crate::grid::controller::abi::reovim_grid_grid_invalidate(grid, (*h.messages).grids); *field::<i32>(win, w.win_redraw_type) = 40;
        }
        crate::highlight::core::abi::reovim_hlcore_win_check_ns_hl(win, (*h.highlights).core); crate::grid::controller::abi::reovim_grid_win_grid_alloc(win, (*h.messages).grids);
        if load::<bool>(win, w.win_border_redraw) || load::<i32>(win, w.win_redraw_type) >= 40 {
            crate::grid::controller::abi::reovim_grid_grid_draw_border(field(win, w.win_grid), field(win, w.win_config), field(win, w.win_border_adj), load::<i64>(win, h.win_blend) as i32, load(win, h.win_namespace_attrs), (*h.messages).grids);
        }
        if load::<i32>(win, w.win_redraw_type) != 0 {
            if !did_one { did_one = true; reovim_start_search_hl(h); }
            reovim_win_update(win, h);
        }
        if load::<bool>(win, w.win_redr_status) { crate::statusline::reovim_win_redr_winbar(win, h.status); crate::statusline::reovim_win_redr_status(win, h.status); }
        win = load(win, w.win_next);
    }
    if did_one {
        win = first(h);
        while !win.is_null() { reovim_draw_sep_connectors_win(win, h); win = load(win, w.win_next); }
    }
    end_search(h);
    if crate::popupmenu::reovim_pum_drawn(h.popup) && *h.must_redraw_popup { crate::highlight::core::abi::reovim_hlcore_win_check_ns_hl(*w.current_win, (*h.highlights).core); crate::popupmenu::reovim_pum_redraw(ptr::null_mut(), h.popup); }
    else if (*h.state & 8) != 0 { crate::popupmenu::reovim_pum_check_clear(h.popup); }
    crate::highlight::core::abi::reovim_hlcore_win_check_ns_hl(ptr::null_mut(), (*h.highlights).core);
    win = first(h);
    while !win.is_null() { *field::<bool>(load(win, w.win_buffer), h.buffer_modified) = false; win = load(win, w.win_next); }
    *h.updating_screen.cast_mut() = false;
    if *h.need_title { crate::value::window::reovim_maketitle(h.windows); }
    if *h.clear_commandline || *h.redraw_cmdline || *h.redraw_mode { reovim_showmode(h); }
    if *h.may_intro { (h.intro_message)(false); }
    crate::message::reovim_repeat_message(h.messages);
    crate::decoration::reovim_decor_providers_invoke_end(h.providers);
    if !*(*(*h.messages).ui).extensions.add(0) { *h.cmdline_last_drawn = false; }
    1
});

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct CursorPosition {
    pub line: i32,
    pub column: i32,
    pub additional: i32,
}
screen_export!(reovim_show_cursor_info_later, (force: bool) -> (), h, {
    let w = &*h.windows;
    let state = crate::input::state::reovim_get_real_state((*(*(*h.status).digraph).buffers).state);
    let win = *w.current_win;
    let position = load::<CursorPosition>(win, w.win_cursor);
    let empty = (*h.state & 0x10) == 0 && *crate::storage::memline::reovim_ml_get_buf(load(win, w.win_buffer), position.line, (*(*h.status).storage_buffer).memline) == 0;
    w.validate_virtual_column(*w.current_win);
    let win = *w.current_win;
    let position = load::<CursorPosition>(win, w.win_cursor);
    let old = load::<CursorPosition>(win, h.win_status_cursor);
    if force || position.line != old.line || position.column != old.column
        || load::<i32>(win, w.window_virtual_column) != load::<i32>(win, h.win_status_virtcol)
        || position.additional != old.additional
        || load::<i32>(win, w.win_topline) != load::<i32>(win, h.win_status_topline)
        || load::<i32>(load(win, w.win_buffer), w.buf_lines) != load::<i32>(win, h.win_status_line_count)
        || load::<i32>(win, w.win_topfill) != load::<i32>(win, h.win_status_topfill)
        || i8::from(empty) != load::<i8>(win, h.win_status_empty)
        || *h.recording_register != load::<i32>(win, h.win_status_recording)
        || state != load::<i32>(win, h.win_status_state)
        || (*w.visual_active && (*h.visual_mode != load::<i32>(win, h.win_status_visual_mode)
            || *h.visual_position != load::<CursorPosition>(win, h.win_status_visual_position))) {
        if load::<i32>(*w.current_win, w.win_status_height) != 0 || crate::value::window::reovim_global_stl_height(h.windows) != 0 {
            *field::<bool>(*w.current_win, w.win_redr_status) = true;
        } else { *h.redraw_cmdline = true; }
        if **w.winbar != 0 || *load::<*mut u8>(*w.current_win, h.win_winbar) != 0 { *field::<bool>(*w.current_win, w.win_redr_status) = true; }
        reovim_redraw_custom_title_later(h);
    }
    // Reacquire curwin for each state update after callbacks, matching the native globals.
    *field::<CursorPosition>(*w.current_win, h.win_status_cursor) = load(*w.current_win, w.win_cursor);
    *field::<i32>(*w.current_win, h.win_status_virtcol) = load(*w.current_win, w.window_virtual_column);
    *field::<i8>(*w.current_win, h.win_status_empty) = i8::from(empty);
    *field::<i32>(*w.current_win, h.win_status_topline) = load(*w.current_win, w.win_topline);
    *field::<i32>(*w.current_win, h.win_status_line_count) = load(load(*w.current_win, w.win_buffer), w.buf_lines);
    *field::<i32>(*w.current_win, h.win_status_topfill) = load(*w.current_win, w.win_topfill);
    *field::<i32>(*w.current_win, h.win_status_recording) = *h.recording_register;
    *field::<i32>(*w.current_win, h.win_status_state) = state;
    if *w.visual_active {
        *field::<i32>(*w.current_win, h.win_status_visual_mode) = *h.visual_mode;
        *field::<CursorPosition>(*w.current_win, h.win_status_visual_position) = *h.visual_position;
    }
});

unsafe fn translated_mode_text(h: &ScreenHost, text: &core::ffi::CStr) {
    unsafe {
        crate::message::reovim_msg_puts_hl(
            ((*(*h.messages).prompt_input).translate)(text.as_ptr().cast()),
            h.mode_highlight,
            false,
            h.messages,
        );
    }
}
screen_export!(reovim_showmode, () -> i32, h, {
    let w = &*h.windows;
    let mut length = 0;
    crate::message::reovim_msg_ext_ui_flush(h.messages); crate::message::reovim_msg_grid_validate(h.messages);
    let do_mode = *h.show_mode_option != 0 && *h.message_silent == 0
        && ((*h.state & (0x80 | 0x10)) != 0 || *h.restart_edit != 0 || *w.visual_active);
    let can_show = *h.command_height != 0 || *(*(*h.messages).ui).extensions.add(4);
    if (do_mode || *h.recording_register != 0) && can_show {
        if reovim_skip_showmode(h) { return 0; }
        let saved_wait = *h.need_wait_return;
        crate::message::reovim_msg_check_for_delay(false, h.messages);
        let mut need_clear = *h.clear_commandline;
        if *h.clear_commandline && *h.command_row < *h.rows - 1 { crate::message::reovim_msg_clr_cmdline(h.messages); }
        reovim_msg_pos_mode(h);
        let highlight = h.mode_highlight;
        *h.message_no_more = true;
        let saved_lines = *h.lines_left; *h.lines_left = 0;
        if do_mode {
            crate::message::reovim_msg_puts_hl(c"--".as_ptr().cast(), highlight, false, h.messages);
            if !(*h.edit_submode).is_null() && !crate::options::reovim_shortmess(b'c' as i32, (*h.messages).options) {
                length = if *(*(*h.messages).ui).extensions.add(4) { i32::MAX } else { (*h.rows - *h.message_row) * *h.columns - 3 };
                if !(*h.edit_submode_extra).is_null() { length -= crate::statusline::string_width(*h.edit_submode_extra, &*h.status); }
                if length > 0 {
                    if !(*h.edit_submode_pre).is_null() { length -= crate::statusline::string_width(*h.edit_submode_pre, &*h.status); }
                    if length - crate::statusline::string_width(*h.edit_submode, &*h.status) > 0 {
                        if !(*h.edit_submode_pre).is_null() { crate::message::reovim_msg_puts_hl(*h.edit_submode_pre, highlight, false, h.messages); }
                        crate::message::reovim_msg_puts_hl(*h.edit_submode, highlight, false, h.messages);
                    }
                    if !(*h.edit_submode_extra).is_null() {
                        crate::message::reovim_msg_puts_hl(c" ".as_ptr().cast(), highlight, false, h.messages);
                        let extra_highlight = if *h.edit_submode_highlight < h.highlight_count { *h.edit_submode_highlight } else { highlight };
                        crate::message::reovim_msg_puts_hl(*h.edit_submode_extra, extra_highlight, false, h.messages);
                    }
                }
            } else {
                if (*h.state & 0x80) != 0 { translated_mode_text(h, c" TERMINAL"); }
                else if (*h.state & 0x200) != 0 { translated_mode_text(h, c" VREPLACE"); }
                else if (*h.state & 0x100) != 0 { translated_mode_text(h, c" REPLACE"); }
                else if (*h.state & 0x10) != 0 {
                    if *h.reverse_insert != 0 { translated_mode_text(h, c" REVERSE"); }
                    translated_mode_text(h, c" INSERT");
                } else if matches!(*h.restart_edit, 73 | 105 | 97 | 65) {
                    if !load::<*mut c_void>(*w.current_buf, w.buf_terminal).is_null() { translated_mode_text(h, c" (terminal)"); }
                    else { translated_mode_text(h, c" (insert)"); }
                } else if *h.restart_edit == b'R' as i32 { translated_mode_text(h, c" (replace)"); }
                else if *h.restart_edit == b'V' as i32 { translated_mode_text(h, c" (vreplace)"); }
                if (*h.state & 0x20) != 0 {
                    if load::<i32>(*w.current_win, h.win_arabic) != 0 { translated_mode_text(h, c" Arabic"); }
                    else if crate::input::digraph::reovim_get_keymap_str(*w.current_win, c" (%s)".as_ptr().cast_mut().cast(), h.name_buffer, h.name_buffer_size, (*h.status).digraph) > 0 {
                        crate::message::reovim_msg_puts_hl(h.name_buffer, highlight, false, h.messages);
                    }
                }
                if (*h.state & 0x10) != 0 && *h.paste != 0 { translated_mode_text(h, c" (paste)"); }
                if *w.visual_active {
                    let selection = i32::from(*h.visual_select) * 4 + i32::from(*h.visual_mode == 22) * 2 + i32::from(*h.visual_mode == b'V' as i32);
                    let text = match selection { 0 => c" VISUAL", 1 => c" VISUAL LINE", 2 => c" VISUAL BLOCK", 4 => c" SELECT", 5 => c" SELECT LINE", _ => c" SELECT BLOCK" };
                    translated_mode_text(h, text);
                }
                crate::message::reovim_msg_puts_hl(c" --".as_ptr().cast(), highlight, false, h.messages);
            }
            need_clear = true;
        }
        if *h.recording_register != 0 && (*h.edit_submode).is_null() { recording_mode(h, highlight); need_clear = true; }
        *h.mode_displayed = true;
        if need_clear || *h.clear_commandline || *h.redraw_mode { crate::message::reovim_msg_clr_eos(h.messages); }
        *h.message_didout = false;
        length = *h.message_col; *h.message_col = 0;
        *h.message_no_more = false; *h.lines_left = saved_lines; *h.need_wait_return = saved_wait;
    } else if *h.clear_commandline && *h.message_silent == 0 { crate::message::reovim_msg_clr_cmdline(h.messages); }
    else if *h.redraw_mode { reovim_msg_pos_mode(h); crate::message::reovim_msg_clr_eos(h.messages); }
    crate::message::reovim_msg_ext_flush_showmode(h.messages);
    if *w.visual_active { crate::value::normal_mode::showcmd::reovim_clear_showcmd(&raw const reovim_normal_mode_host); }
    crate::statusline::reovim_redraw_ruler(h.status);
    *h.redraw_cmdline = false; *h.redraw_mode = false; *h.clear_commandline = false;
    length
});

#[repr(C)]
#[derive(Clone, Copy)]
pub struct WindowLine {
    pub line: i32,
    pub rows: u16,
    pub valid: bool,
    pub folded: bool,
    pub fold_end: i32,
    pub last_line: i32,
}
/// # Safety
/// Window/buffer and output state reference live native redraw storage.
/// This is a region of win_update, not a separately counted original function.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_win_update_modified_range(
    win: *mut c_void,
    buffer: *mut c_void,
    redraw_type: *mut i32,
    top_end: *mut i32,
    modified_top: *mut i32,
    modified_bottom: *mut i32,
    top_to_modified: *mut bool,
    host: *const ScreenHost,
) {
    unsafe {
        let h = &*host;
        let w = &*h.windows;
        let number_width = if load::<i32>(win, w.win_number) != 0
            || load::<i32>(win, w.win_relativenumber) != 0
            || *load::<*const u8>(win, w.win_statuscolumn) != 0
        {
            reovim_number_width(win, host)
        } else {
            0
        };
        if load::<i32>(win, h.win_number_column_width) != number_width {
            *redraw_type = 40;
            h.changed_above_window(win);
            *field::<i32>(win, h.win_number_column_width) = number_width;
            return;
        }
        *modified_top = load(win, h.win_redraw_top);
        let bottom = load::<i32>(win, h.win_redraw_bot);
        *modified_bottom = if bottom != 0 { bottom + 1 } else { 0 };
        if load::<bool>(buffer, h.buffer_modified) {
            let top = load::<i32>(buffer, h.buffer_modified_top);
            if *modified_top == 0 || *modified_top > top {
                *modified_top = top;
                if crate::syntax::reovim_syntax_present(win, h.syntax) {
                    *modified_top = (*modified_top
                        - load::<i32>(buffer, h.buffer_syntax_sync_linebreaks))
                    .max(1);
                }
            }
            let bottom = load::<i32>(buffer, h.buffer_modified_bottom);
            if *modified_bottom == 0 || *modified_bottom < bottom {
                *modified_bottom = bottom;
            }
            let program = *h.search_program;
            if !program.is_null()
                && crate::regex::boundaries::reovim_regex_multiline(
                    program.cast(),
                    &raw const reovim_regex_boundary_host,
                ) != 0
            {
                *top_to_modified = true;
            } else {
                let mut item = load::<*mut c_void>(win, h.window_match_head);
                while !item.is_null() {
                    let program = load::<*const c_void>(item, h.match_program);
                    if !program.is_null()
                        && crate::regex::boundaries::reovim_regex_multiline(
                            program.cast(),
                            &raw const reovim_regex_boundary_host,
                        ) != 0
                    {
                        *top_to_modified = true;
                        break;
                    }
                    item = load(item, h.match_next);
                }
            }
        }
        let cursor_line = *h.cursor_search_line;
        if cursor_line > 0 {
            if *modified_top == 0 || *modified_top > cursor_line {
                *modified_top = cursor_line;
            }
            if *modified_bottom == 0 || *modified_bottom < cursor_line + 1 {
                *modified_bottom = cursor_line + 1;
            }
        }
        if *modified_top != 0
            && crate::decoration_lifecycle::reovim_win_lines_concealed(win, h.lifecycle)
        {
            let mut top = load::<i32>(win, w.win_topline);
            let mut bottom = i32::MAX;
            let mut index = 0;
            while index < load::<i32>(win, w.win_lines_valid) {
                let lines = load::<*const WindowLine>(win, w.win_lines);
                let line = &*lines.add(index as usize);
                if line.valid {
                    if line.last_line < *modified_top {
                        top = line.last_line + 1;
                    }
                    if bottom == i32::MAX && line.line >= *modified_bottom {
                        bottom = line.line;
                        if reovim_compute_foldcolumn(win, 0, host) > 0 {
                            bottom += 1;
                        }
                    }
                }
                index += 1;
            }
            crate::fold::reovim_fold_has(
                win,
                *modified_top,
                modified_top,
                ptr::null_mut(),
                &raw const reovim_fold_query_host,
            );
            *modified_top = (*modified_top).min(top);
            *modified_bottom -= 1;
            crate::fold::reovim_fold_has(
                win,
                *modified_bottom,
                ptr::null_mut(),
                modified_bottom,
                &raw const reovim_fold_query_host,
            );
            *modified_bottom += 1;
            *modified_bottom = (*modified_bottom).max(bottom);
        }
        let top = load::<i32>(win, w.win_topline);
        if *modified_top != 0 && *modified_top < top {
            if *modified_bottom > top {
                *modified_top = top;
            } else if crate::syntax::reovim_syntax_present(win, h.syntax) {
                *top_end = 1;
            }
        }
    }
}

/// # Safety
/// Native redraw fields, line cache and buffer/window pointers remain live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_win_update_top_rows(
    win: *mut c_void,
    buffer: *mut c_void,
    redraw_type: *mut i32,
    top_end: *mut i32,
    host: *const ScreenHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let w = &*h.windows;
        *field::<i32>(win, h.win_redraw_top) = 0;
        *field::<i32>(win, h.win_redraw_bot) = 0;
        *h.cursor_search_line = 0;
        if *redraw_type == 30 {
            let mut rows = 0;
            let mut index = 0;
            while index < load::<i32>(win, w.win_lines_valid) {
                let lines = load::<*const WindowLine>(win, w.win_lines);
                rows += (*lines.add(index as usize)).rows as i32;
                if rows >= load::<i32>(win, h.window_update_rows) {
                    *top_end = rows;
                    break;
                }
                index += 1;
            }
            *redraw_type = if *top_end == 0 { 40 } else { 10 };
        }
        let mut top = load::<i32>(win, w.win_topline);
        while top < load::<i32>(buffer, w.buf_lines)
            && crate::decoration::reovim_decor_conceal_line(win, top - 1, false, h.decorations)
        {
            top += 1;
            crate::fold::reovim_fold_has(
                win,
                top,
                ptr::null_mut(),
                &mut top,
                &raw const reovim_fold_query_host,
            );
        }
        top
    }
}

unsafe fn window_lines(h: &ScreenHost, win: *mut c_void) -> *mut WindowLine {
    unsafe { load(win, (*h.windows).win_lines) }
}
/// # Safety
/// Native line-cache allocation includes its sentinel entry and window redraw state stays live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_win_update_scroll_cache(
    win: *mut c_void,
    redraw_type: *mut i32,
    modified_top: i32,
    concealed_top: i32,
    top_end: *mut i32,
    middle_start: *mut i32,
    middle_end: *mut i32,
    bottom_start: *mut i32,
    bottom_scroll_start: *mut i32,
    scrolled_down: *mut bool,
    host: *const ScreenHost,
) {
    unsafe {
        let h = &*host;
        let w = &*h.windows;
        if matches!(*redraw_type, 10 | 35 | 20 | 25)
            && !load::<bool>(win, h.window_bottom_fill)
            && !load::<bool>(win, h.window_old_bottom_fill)
        {
            if modified_top != 0
                && load::<i32>(win, w.win_topline) == modified_top
                && (!(*window_lines(h, win)).valid || concealed_top == (*window_lines(h, win)).line)
            {
                // The unchanged topline begins a modification; later changed-line scrolling handles it.
            } else if (*window_lines(h, win)).valid
                && (concealed_top < (*window_lines(h, win)).line
                    || (concealed_top == (*window_lines(h, win)).line
                        && load::<i32>(win, w.win_topfill)
                            > load::<i32>(win, h.window_old_top_fill)))
            {
                let distance =
                    if crate::decoration_lifecycle::reovim_win_lines_concealed(win, h.lifecycle) {
                        let mut count = 0;
                        let mut line = load::<i32>(win, w.win_topline);
                        while line < (*window_lines(h, win)).line {
                            count += i32::from(!crate::decoration::reovim_decor_conceal_line(
                                win,
                                line - 1,
                                false,
                                h.decorations,
                            ));
                            if count >= load::<i32>(win, w.win_view_height) - 2 {
                                break;
                            }
                            crate::fold::reovim_fold_has(
                                win,
                                line,
                                ptr::null_mut(),
                                &mut line,
                                &raw const reovim_fold_query_host,
                            );
                            line += 1;
                        }
                        count
                    } else {
                        (*window_lines(h, win)).line - load::<i32>(win, w.win_topline)
                    };
                if distance < load::<i32>(win, w.win_view_height) - 2 {
                    let mut rows = h.range_height(
                        win,
                        load(win, w.win_topline),
                        (*window_lines(h, win)).line - 1,
                        load(win, w.win_view_height),
                    );
                    if (*window_lines(h, win)).line != load::<i32>(win, w.win_topline) {
                        rows += w.get_window_fill(win, (*window_lines(h, win)).line)
                            - load::<i32>(win, h.window_old_top_fill);
                    }
                    if rows != 0 && rows < load::<i32>(win, w.win_view_height) - 2 {
                        reovim_win_scroll_lines(win, 0, rows, host);
                        *bottom_scroll_start = 0;
                        if load::<i32>(win, w.win_lines_valid) != 0 {
                            *top_end = rows;
                            *scrolled_down = true;
                            let valid = field::<i32>(win, w.win_lines_valid);
                            *valid += distance;
                            if *valid > load::<i32>(win, w.win_view_height) {
                                *valid = load(win, w.win_view_height);
                            }
                            let mut index = *valid;
                            while index - distance >= 0 {
                                let lines = window_lines(h, win);
                                *lines.add(index as usize) =
                                    *lines.add((index - distance) as usize);
                                index -= 1;
                            }
                            while index >= 0 {
                                (*window_lines(h, win).add(index as usize)).valid = false;
                                index -= 1;
                            }
                        }
                    } else {
                        *middle_start = 0;
                    }
                } else {
                    *middle_start = 0;
                }
            } else {
                let mut found = -1;
                let mut row = 0;
                let mut index = 0;
                while index < load::<i32>(win, w.win_lines_valid) {
                    let line = *window_lines(h, win).add(index as usize);
                    if line.valid && line.line == load::<i32>(win, w.win_topline) {
                        found = index;
                        break;
                    }
                    row += line.rows as i32;
                    index += 1;
                }
                if found == -1 {
                    *middle_start = 0;
                } else {
                    if (*window_lines(h, win)).line == load::<i32>(win, w.win_topline) {
                        row += load::<i32>(win, h.window_old_top_fill);
                    } else {
                        row += w.get_window_fill(win, load(win, w.win_topline));
                    }
                    row -= load::<i32>(win, w.win_topfill);
                    if row > 0 {
                        reovim_win_scroll_lines(win, 0, -row, host);
                        *bottom_start = load::<i32>(win, w.win_view_height) - row;
                        *bottom_scroll_start = *bottom_start;
                    }
                    if (row == 0 || *bottom_start < 999) && load::<i32>(win, w.win_lines_valid) != 0
                    {
                        *bottom_start = 0;
                        let mut destination = 0;
                        loop {
                            let lines = window_lines(h, win);
                            *lines.add(destination as usize) = *lines.add(found as usize);
                            if row > 0
                                && *bottom_start + row + (*lines.add(found as usize)).rows as i32
                                    > load::<i32>(win, w.win_view_height)
                            {
                                *field::<i32>(win, w.win_lines_valid) = destination + 1;
                                break;
                            }
                            *bottom_start += (*lines.add(destination as usize)).rows as i32;
                            destination += 1;
                            found += 1;
                            if found >= load::<i32>(win, w.win_lines_valid) {
                                *field::<i32>(win, w.win_lines_valid) = destination;
                                break;
                            }
                        }
                        if h.may_fill(win) && *bottom_start > 0 {
                            let rows = h.topline_height(win, load(win, w.win_topline)) as u16;
                            (*window_lines(h, win)).rows = rows;
                        }
                    }
                }
            }
            if *middle_start == 0 {
                *middle_end = load(win, w.win_view_height);
            }
        } else {
            *middle_start = 0;
            *middle_end = load(win, w.win_view_height);
        }
        if *redraw_type == 35 {
            *middle_start = 0;
            *middle_end = load(win, w.win_view_height);
            *redraw_type = 40;
        }
    }
}

/// # Safety
/// Window line-cache and Visual globals remain live and callbacks follow native column contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_win_update_visual(
    win: *mut c_void,
    buffer: *mut c_void,
    redraw_type: i32,
    top_end: i32,
    scrolled_down: bool,
    middle_start: *mut i32,
    middle_end: *mut i32,
    host: *const ScreenHost,
) {
    unsafe {
        let h = &*host;
        let w = &*h.windows;
        let offsets = h.old_visual_fields;
        let visual = w.visual;
        let old_cursor = load::<i32>(win, offsets[1]);
        if (*w.visual_active && buffer == load::<*mut c_void>(*w.current_win, w.win_buffer))
            || (old_cursor != 0 && redraw_type != 40)
        {
            let mut from;
            let mut to;
            if *w.visual_active {
                let current_line = *field::<i32>(*w.current_win, w.win_cursor);
                let old_visual_line = load::<i32>(win, offsets[2]);
                if *h.visual_mode != load::<u8>(win, offsets[0]) as i32 || redraw_type == 25 {
                    from = current_line
                        .min((*visual).line)
                        .min(old_cursor)
                        .min(old_visual_line);
                    to = current_line
                        .max((*visual).line)
                        .max(old_cursor)
                        .max(old_visual_line);
                } else {
                    if current_line < old_cursor {
                        from = current_line;
                        to = old_cursor;
                    } else {
                        from = old_cursor;
                        to = current_line;
                        if from == 0 {
                            from = to;
                        }
                    }
                    if (*visual).line != old_visual_line
                        || (*visual).col != load::<i32>(win, offsets[3])
                    {
                        if old_visual_line < from && old_visual_line != 0 {
                            from = old_visual_line;
                        }
                        to = to.max(old_visual_line).max((*visual).line);
                        from = from.min((*visual).line);
                    }
                }
                if *h.visual_mode == 22 {
                    let mut first_column = 0;
                    let mut last_column = 0;
                    let saved_flags = load::<u32>(*w.current_win, h.window_virtualedit);
                    if load::<i32>(*w.current_win, h.window_linebreak) != 0 {
                        *field::<u32>(*w.current_win, h.window_virtualedit) = h.virtualedit_all;
                    }
                    h.block_columns(
                        win,
                        visual,
                        field(*w.current_win, w.win_cursor),
                        &mut first_column,
                        &mut last_column,
                    );
                    last_column += 1;
                    *field::<u32>(*w.current_win, h.window_virtualedit) = saved_flags;
                    if load::<i32>(*w.current_win, w.win_curswant) == i32::MAX {
                        if crate::options::lifecycle::reovim_get_ve_flags(
                            *w.current_win,
                            (*(*h.messages).options).table,
                        ) & h.virtualedit_block
                            != 0
                        {
                            let cursor_above =
                                *field::<i32>(*w.current_win, w.win_cursor) < (*visual).line;
                            last_column = 0;
                            let mut position = crate::value::mbyte::Position {
                                line: *field::<i32>(*w.current_win, w.win_cursor),
                                col: 0,
                                extra: 0,
                            };
                            while if cursor_above {
                                position.line <= (*visual).line
                            } else {
                                position.line >= (*visual).line
                            } {
                                position.col =
                                    (w.get_buffer_line_len)(load(win, w.win_buffer), position.line);
                                let mut column = 0;
                                h.last_virtual_column(win, &mut position, &mut column);
                                last_column = last_column.max(column);
                                position.line += if cursor_above { 1 } else { -1 };
                            }
                            last_column += 1;
                        } else {
                            last_column = i32::MAX;
                        }
                    }
                    if first_column != load::<i32>(win, offsets[5])
                        || last_column != load::<i32>(win, offsets[6])
                    {
                        from = from.min((*visual).line);
                        to = to.max((*visual).line);
                    }
                    *field::<i32>(win, offsets[5]) = first_column;
                    *field::<i32>(win, offsets[6]) = last_column;
                }
            } else {
                let old_visual_line = load::<i32>(win, offsets[2]);
                from = old_cursor.min(old_visual_line);
                to = old_cursor.max(old_visual_line);
            }
            from = from.max(load::<i32>(win, w.win_topline));
            if load::<i32>(win, w.win_valid) & 32 != 0 {
                from = from.min(load::<i32>(win, w.win_botline) - 1);
                to = to.min(load::<i32>(win, w.win_botline) - 1);
            }
            if *middle_start > 0 {
                let mut line = load::<i32>(win, w.win_topline);
                let mut index = 0;
                let mut row = 0;
                *middle_start = if scrolled_down { top_end } else { 0 };
                while line < from && index < load::<i32>(win, w.win_lines_valid) {
                    let cached = *window_lines(h, win).add(index as usize);
                    if cached.valid {
                        *middle_start += cached.rows as i32;
                    } else if !scrolled_down {
                        row += cached.rows as i32;
                    }
                    index += 1;
                    if index < load::<i32>(win, w.win_lines_valid)
                        && (*window_lines(h, win).add(index as usize)).valid
                    {
                        line = (*window_lines(h, win).add(index as usize)).line;
                    } else {
                        line += 1;
                    }
                }
                row += *middle_start;
                *middle_end = load(win, w.win_view_height);
                while index < load::<i32>(win, w.win_lines_valid) {
                    let cached = *window_lines(h, win).add(index as usize);
                    if cached.valid && cached.line > to {
                        *middle_end = row;
                        break;
                    }
                    row += cached.rows as i32;
                    index += 1;
                }
            }
        }
        if *w.visual_active && buffer == load::<*mut c_void>(*w.current_win, w.win_buffer) {
            *field::<u8>(win, offsets[0]) = *h.visual_mode as u8;
            *field::<i32>(win, offsets[1]) = *field::<i32>(*w.current_win, w.win_cursor);
            *field::<i32>(win, offsets[2]) = (*visual).line;
            *field::<i32>(win, offsets[3]) = (*visual).col;
            *field::<i32>(win, offsets[4]) = load(*w.current_win, w.win_curswant);
        } else {
            *field::<u8>(win, offsets[0]) = 0;
            for &offset in &offsets[1..4] {
                *field::<i32>(win, offset) = 0;
            }
        }
    }
}

// Partial window-update kernels use borrowed native state until the full coordinator is moved.
/// # Safety
/// Pointer arguments must reference live native storage matching this ABI,
/// with writable output capacity and the native callback contracts preserved.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_win_update_prepare(
    win: *mut c_void,
    redraw_type: i32,
    host: *const ScreenHost,
) -> bool {
    unsafe {
        let h = &*host;
        let w = &*h.windows;
        if redraw_type >= 40 {
            *field::<bool>(win, w.win_redr_status) = true;
            *field::<i32>(win, w.win_lines_valid) = 0;
        }
        if load::<i32>(win, w.win_view_height) == 0 {
            reovim_draw_hsep_win(win, host);
            *field::<i32>(win, w.win_redraw_type) = 0;
            return false;
        }
        if load::<i32>(win, w.win_view_width) == 0 {
            reovim_draw_vsep_win(win, host);
            *field::<i32>(win, w.win_redraw_type) = 0;
            return false;
        }
        true
    }
}

/// # Safety
/// Pointer arguments must reference live native storage matching this ABI,
/// with writable output capacity and the native callback contracts preserved.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_win_update_skip_column(win: *mut c_void, host: *const ScreenHost) {
    unsafe {
        let h = &*host;
        let w = &*h.windows;
        let skip = load::<i32>(win, w.win_skipcol);
        if skip > 0 {
            let offset = crate::cursor::viewport::reovim_win_col_off(win, (*w.mouse).viewport);
            let width_first = load::<i32>(win, w.win_view_width) - offset;
            if width_first > 0 {
                let width_next = width_first
                    + crate::cursor::viewport::reovim_win_col_off2(win, (*w.mouse).viewport);
                *field::<i32>(win, w.win_skipcol) =
                    align_skip_column(skip, width_first, width_next);
            }
        }
    }
}

/// # Safety
/// Pointer arguments must reference live native storage matching this ABI,
/// with writable output capacity and the native callback contracts preserved.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_win_update_modified_scroll(
    win: *mut c_void,
    line: i32,
    index: i32,
    row: i32,
    modified_bottom: *mut i32,
    top_end: *mut i32,
    bottom_start: *mut i32,
    bottom_scroll_start: *mut i32,
    host: *const ScreenHost,
) {
    unsafe {
        let h = &*host;
        let w = &*h.windows;
        let cursor_line = load::<i32>(win, w.win_cursor);
        let mut old_cursor_height = 0;
        let mut old_rows = 0;
        let mut source = index;
        while source < load::<i32>(win, w.win_lines_valid) {
            let cached = *window_lines(h, win).add(source as usize);
            if cached.valid && cached.line == *modified_bottom {
                break;
            }
            if cached.line == cursor_line {
                old_cursor_height = i32::from(cached.rows);
            }
            old_rows += i32::from(cached.rows);
            if cached.valid && cached.last_line + 1 == *modified_bottom {
                source += 1;
                while source < load::<i32>(win, w.win_lines_valid)
                    && !(*window_lines(h, win).add(source as usize)).valid
                {
                    old_rows += i32::from((*window_lines(h, win).add(source as usize)).rows);
                    source += 1;
                }
                break;
            }
            source += 1;
        }
        if source >= load::<i32>(win, w.win_lines_valid) {
            *bottom_start = 0;
            *bottom_scroll_start = 0;
            return;
        }
        let mut new_rows = 0;
        let mut destination = index;
        let mut current_line = line;
        while current_line < *modified_bottom {
            if *h.dollar_column >= 0
                && win == *w.current_win
                && old_cursor_height > 0
                && current_line == load::<i32>(win, w.win_cursor)
            {
                new_rows += old_cursor_height;
                destination += 1;
            } else {
                let count = h.corrected_line_height(win, current_line, &mut current_line);
                new_rows += count;
                destination += i32::from(count > 0);
            }
            if new_rows > load::<i32>(win, w.win_view_height) - row - 2 {
                new_rows = 9999;
                break;
            }
            current_line += 1;
        }
        let extra_rows = new_rows - old_rows;
        if extra_rows < 0 {
            if row - extra_rows >= load::<i32>(win, w.win_view_height) - 2 {
                *modified_bottom = i32::MAX;
            } else {
                reovim_win_scroll_lines(win, row, extra_rows, host);
                *bottom_start = load::<i32>(win, w.win_view_height) + extra_rows;
                *bottom_scroll_start = *bottom_start;
            }
        } else if extra_rows > 0 {
            if row + extra_rows >= load::<i32>(win, w.win_view_height) - 2 {
                *modified_bottom = i32::MAX;
            } else {
                reovim_win_scroll_lines(win, row + old_rows, extra_rows, host);
                *bottom_scroll_start = 0;
                if *top_end > row + old_rows {
                    *top_end += extra_rows;
                }
            }
        }
        if *modified_bottom != i32::MAX && source != destination {
            if destination < source {
                let mut end_row = row + new_rows;
                loop {
                    if source >= load::<i32>(win, w.win_lines_valid) {
                        *field::<i32>(win, w.win_lines_valid) = destination;
                        break;
                    }
                    let cached = *window_lines(h, win).add(source as usize);
                    *window_lines(h, win).add(destination as usize) = cached;
                    if end_row + i32::from(cached.rows) > load::<i32>(win, w.win_view_height) {
                        *field::<i32>(win, w.win_lines_valid) = destination + 1;
                        break;
                    }
                    end_row += i32::from(cached.rows);
                    destination += 1;
                    source += 1;
                }
                *bottom_start = (*bottom_start).min(end_row);
            } else {
                let shift = destination - source;
                let valid =
                    (load::<i32>(win, w.win_lines_valid) + shift).min(load(win, w.win_view_height));
                *field::<i32>(win, w.win_lines_valid) = valid;
                source = valid;
                // Native cache has an extra sentinel entry at lines_valid.
                while source - shift >= index {
                    let cached = *window_lines(h, win).add((source - shift) as usize);
                    *window_lines(h, win).add(source as usize) = cached;
                    source -= 1;
                }
                while source >= index {
                    let cached = &mut *window_lines(h, win).add(source as usize);
                    cached.rows = 0;
                    cached.valid = false;
                    source -= 1;
                }
            }
        }
    }
}

#[repr(C)]
pub struct UpdateRows {
    pub index: i32,
    pub row: i32,
    pub start_row: i32,
    pub line: i32,
    pub modified_top: i32,
    pub modified_bottom: i32,
    pub top_end: i32,
    pub middle_start: i32,
    pub middle_end: i32,
    pub bottom_start: i32,
    pub bottom_scroll_start: i32,
    pub syntax_last: i32,
    pub did_update: i32,
    pub scrolled_down: bool,
    pub scrolled_for_modification: bool,
    pub top_to_modification: bool,
    pub eof: bool,
    pub did_line: bool,
}
unsafe fn restart_statuscolumn(h: &ScreenHost, win: *mut c_void, state: &mut UpdateRows) {
    unsafe {
        let w = &*h.windows;
        *field::<bool>(win, h.window_redraw_statuscolumn) = false;
        state.index = 0;
        state.row = 0;
        state.line = load(win, w.win_topline);
        *field::<i32>(win, w.win_lines_valid) = 0;
        *field::<i32>(win, w.win_valid) &= !2;
        crate::decoration::reovim_decor_redraw_reset(win, h.decoration_state, h.decorations);
        crate::decoration::reovim_decor_providers_invoke_win(win, h.providers);
    }
}
/// # Safety
/// Pointer arguments must reference live native storage matching this ABI,
/// with writable output capacity and the native callback contracts preserved.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_win_update_rows(
    win: *mut c_void,
    buffer: *mut c_void,
    state: *mut UpdateRows,
    spell: *mut c_void,
    cursor_fold: *const FoldInfo,
    restart: bool,
    host: *const ScreenHost,
) {
    unsafe {
        let h = &*host;
        let w = &*h.windows;
        // This state is caller-local; callbacks cannot alias it through native globals.
        let state = &mut *state;
        if restart {
            restart_statuscolumn(h, win, state);
        }
        loop {
            if state.row == load::<i32>(win, w.win_view_height) {
                state.did_line = true;
                break;
            }
            if state.line > load::<i32>(buffer, w.buf_lines) {
                state.eof = true;
                break;
            }
            state.start_row = state.row;
            let redraw = state.row < state.top_end
                || (state.row >= state.middle_start && state.row < state.middle_end)
                || state.top_to_modification
                || state.index >= load::<i32>(win, w.win_lines_valid)
                || state.row + i32::from((*window_lines(h, win).add(state.index as usize)).rows)
                    > state.bottom_start
                || (state.modified_top != 0
                    && (state.line == state.modified_top
                        || (state.line >= state.modified_top
                            && (state.line < state.modified_bottom
                                || state.did_update == 3
                                || (state.did_update == 2
                                    && crate::syntax::reovim_syntax_present(win, h.syntax)
                                    && ((crate::fold::reovim_fold_method_syntax(
                                        win,
                                        &raw const reovim_fold_host,
                                    ) && crate::fold::reovim_fold_any(
                                        win,
                                        &raw const reovim_fold_host,
                                    ) != 0)
                                        || crate::syntax::reovim_syntax_check_changed(
                                            state.line, h.syntax,
                                        )))
                                || (!load::<*mut c_void>(win, h.window_match_head).is_null()
                                    && load::<bool>(buffer, h.buffer_modified)
                                    && load::<i32>(buffer, (*h.syntax).buf_mod_xlines) != 0)))))
                || state.line == load::<i32>(win, h.win_cursorline_row)
                || state.line == load::<i32>(win, h.window_last_cursorline);
            if redraw {
                if state.line == state.modified_top {
                    state.top_to_modification = false;
                }
                let fold = if load::<i32>(win, w.win_cursorline) != 0
                    && state.line == load::<i32>(win, w.win_cursor)
                {
                    *cursor_fold
                } else {
                    fold_info_direct(win, state.line)
                };
                let concealed = crate::decoration::reovim_decor_conceal_line(
                    win,
                    state.line - 1,
                    false,
                    h.decorations,
                );
                if concealed && h.fill_lines(win, state.line) == 0 {
                    let count = if fold.lines != 0 { fold.lines } else { 1 };
                    if state.line == state.modified_top && state.line < state.modified_bottom {
                        state.modified_top += count;
                    }
                    state.line += count;
                    *field::<i32>(spell, h.spell_capital_line) = 0;
                    continue;
                }
                if !state.scrolled_for_modification
                    && state.modified_bottom != i32::MAX
                    && state.line >= state.modified_top
                    && state.line < state.modified_bottom.max(state.modified_top + 1)
                    && (!state.scrolled_down || state.row >= state.top_end)
                {
                    state.scrolled_for_modification = true;
                    reovim_win_update_modified_scroll(
                        win,
                        state.line,
                        state.index,
                        state.row,
                        &mut state.modified_bottom,
                        &mut state.top_end,
                        &mut state.bottom_start,
                        &mut state.bottom_scroll_start,
                        host,
                    );
                }
                if fold.lines == 0
                    && state.index < load::<i32>(win, w.win_lines_valid)
                    && (*window_lines(h, win).add(state.index as usize)).valid
                    && (*window_lines(h, win).add(state.index as usize)).line == state.line
                    && state.line > load::<i32>(win, w.win_topline)
                    && (*h.display_flags & (h.display_lastline | h.display_truncate)) == 0
                    && state.start_row
                        + i32::from((*window_lines(h, win).add(state.index as usize)).rows)
                        > load::<i32>(win, w.win_view_height)
                    && h.fill_lines(win, state.line) == 0
                {
                    state.row = load::<i32>(win, w.win_view_height) + 1;
                } else {
                    crate::matches::abi::reovim_match_prepare_search_hl(
                        win,
                        h.search_highlight,
                        state.line,
                        h.matches,
                    );
                    if state.syntax_last != 0
                        && state.syntax_last + 1 < state.line
                        && crate::syntax::reovim_syntax_present(win, h.syntax)
                    {
                        crate::syntax::reovim_syntax_end_parsing(
                            win,
                            state.syntax_last + 1,
                            h.syntax,
                        );
                    }
                    let display_buffer_line = !concealed
                        && (fold.lines == 0 || *load::<*const u8>(win, h.window_fold_text) == 0);
                    state.row = (h.draw_line)(
                        win,
                        state.line,
                        state.start_row,
                        load(win, w.win_view_height),
                        0,
                        concealed,
                        spell,
                        fold,
                        display_buffer_line,
                    );
                    if display_buffer_line {
                        state.syntax_last = state.line;
                    } else {
                        *field::<i32>(spell, h.spell_capital_line) = 0;
                    }
                    let last_line = state.line + fold.lines - i32::from(fold.lines > 0);
                    let cached = window_lines(h, win).add(state.index as usize);
                    (*cached).folded = fold.lines > 0;
                    (*cached).fold_end = last_line;
                    (*cached).last_line = last_line;
                    state.did_update = if fold.lines > 0 { 3 } else { 2 };
                    let virtual_below = crate::decoration::reovim_decor_virt_lines(
                        win,
                        last_line,
                        last_line + 1,
                        ptr::null_mut(),
                        ptr::null_mut(),
                        true,
                        h.decorations,
                    ) > 0;
                    while !virtual_below
                        && (*window_lines(h, win).add(state.index as usize)).last_line
                            < load::<i32>(buffer, w.buf_lines)
                        && crate::decoration::reovim_decor_conceal_line(
                            win,
                            (*window_lines(h, win).add(state.index as usize)).last_line,
                            false,
                            h.decorations,
                        )
                    {
                        let last = &mut (*window_lines(h, win).add(state.index as usize)).last_line;
                        *last += 1;
                        crate::fold::reovim_fold_has(
                            win,
                            *last,
                            ptr::null_mut(),
                            last,
                            &raw const reovim_fold_query_host,
                        );
                    }
                }
                let cached = window_lines(h, win).add(state.index as usize);
                (*cached).line = state.line;
                (*cached).valid = true;
                let cursor_line =
                    win == *w.current_win && state.line == load::<i32>(win, w.win_cursor);
                if state.row > load::<i32>(win, w.win_view_height) {
                    if *h.dollar_column == -1 || !cursor_line {
                        let size = h.physical_lines(win, state.line) as u16;
                        (*window_lines(h, win).add(state.index as usize)).rows = size;
                    }
                    state.index += 1;
                    break;
                }
                if *h.dollar_column == -1 || !cursor_line {
                    (*window_lines(h, win).add(state.index as usize)).rows =
                        (state.row - state.start_row) as u16;
                }
                state.line = (*window_lines(h, win).add(state.index as usize)).last_line + 1;
                state.index += 1;
            } else {
                if (load::<i32>(win, w.win_number) != 0
                    && state.modified_top != 0
                    && state.line >= state.modified_bottom
                    && load::<bool>(buffer, h.buffer_modified)
                    && load::<i32>(buffer, (*h.syntax).buf_mod_xlines) != 0)
                    || (load::<i32>(win, w.win_relativenumber) != 0
                        && load::<i32>(win, h.window_last_number_cursor)
                            != load::<i32>(win, w.win_cursor))
                {
                    let fold = if load::<i32>(win, w.win_cursorline) != 0
                        && state.line == load::<i32>(win, w.win_cursor)
                    {
                        *cursor_fold
                    } else {
                        fold_info_direct(win, state.line)
                    };
                    (h.draw_line)(
                        win,
                        state.line,
                        state.start_row,
                        load(win, w.win_view_height),
                        i32::from((*window_lines(h, win).add(state.index as usize)).rows),
                        false,
                        spell,
                        fold,
                        true,
                    );
                }
                state.row += i32::from((*window_lines(h, win).add(state.index as usize)).rows);
                state.index += 1;
                if state.row > load::<i32>(win, w.win_view_height) {
                    break;
                }
                state.line = (*window_lines(h, win).add((state.index - 1) as usize)).last_line + 1;
                state.did_update = 1;
                *field::<i32>(spell, h.spell_capital_line) = 0;
            }
            if load::<bool>(win, h.window_redraw_statuscolumn) {
                restart_statuscolumn(h, win, state);
                continue;
            }
            if state.line > load::<i32>(buffer, w.buf_lines) {
                state.eof = true;
                break;
            }
        }
    }
}

/// # Safety
/// Pointer arguments must reference live native storage matching this ABI,
/// with writable output capacity and the native callback contracts preserved.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_win_update_bottom(
    win: *mut c_void,
    buffer: *mut c_void,
    state: *mut UpdateRows,
    old_bottom: *mut i32,
    host: *const ScreenHost,
) -> bool {
    unsafe {
        let h = &*host;
        let w = &*h.windows;
        let state = &mut *state;
        *field::<i32>(win, h.window_last_cursorline) = load(win, h.win_cursorline_row);
        *field::<i32>(win, h.window_last_number_cursor) =
            if load::<i32>(win, w.win_relativenumber) != 0 {
                load(win, w.win_cursor)
            } else {
                0
            };
        *field::<i32>(win, w.win_lines_valid) =
            load::<i32>(win, w.win_lines_valid).max(state.index);
        *field::<u64>(win, h.window_display_tick) = *h.display_tick;
        if state.syntax_last != 0 && crate::syntax::reovim_syntax_present(win, h.syntax) {
            crate::syntax::reovim_syntax_end_parsing(win, state.syntax_last + 1, h.syntax);
        }
        *old_bottom = load(win, w.win_botline);
        *field::<i32>(win, w.win_empty_rows) = 0;
        *field::<i32>(win, h.window_filler_rows) = 0;
        if !state.eof && !state.did_line {
            let attribute = crate::highlight::core::abi::reovim_hlcore_hl_combine_attr(
                crate::highlight::core::abi::reovim_hlcore_win_bg_attr(win, (*h.highlights).core),
                (h.window_highlight)(win, h.at_highlight),
                (*h.highlights).core,
            );
            if state.line == load::<i32>(win, w.win_topline) {
                *field::<i32>(win, w.win_botline) = state.line + 1;
            } else if h.fill_lines(win, state.line)
                >= load::<i32>(win, w.win_view_height) - state.start_row
            {
                *field::<i32>(win, w.win_botline) = state.line;
                *field::<i32>(win, h.window_filler_rows) =
                    load::<i32>(win, w.win_view_height) - state.start_row;
            } else if *h.display_flags & h.display_truncate != 0 {
                crate::grid::controller::abi::reovim_grid_grid_line_start(
                    field::<crate::grid::controller::View>(win, w.win_gridview),
                    load::<i32>(win, w.win_view_height) - 1,
                    (*h.messages).grids,
                );
                crate::grid::controller::abi::reovim_grid_grid_line_fill(
                    0,
                    load::<i32>(win, w.win_view_width).min(3),
                    load(win, h.window_lastline_character),
                    attribute,
                    (*h.messages).grids,
                );
                crate::grid::controller::abi::reovim_grid_grid_line_fill(
                    3,
                    load(win, w.win_view_width),
                    h.space,
                    attribute,
                    (*h.messages).grids,
                );
                crate::grid::controller::abi::reovim_grid_grid_line_flush((*h.messages).grids);
                h.set_empty_rows(win, state.start_row);
                *field::<i32>(win, w.win_botline) = state.line;
            } else if *h.display_flags & h.display_lastline != 0 {
                crate::grid::controller::abi::reovim_grid_grid_line_start(
                    field::<crate::grid::controller::View>(win, w.win_gridview),
                    load::<i32>(win, w.win_view_height) - 1,
                    (*h.messages).grids,
                );
                let width = if crate::grid::controller::abi::reovim_grid_grid_line_getchar(
                    (load::<i32>(win, w.win_view_width) - 3).max(0),
                    ptr::null_mut(),
                    (*h.messages).grids,
                ) as i32
                    == 0
                {
                    4
                } else {
                    3
                };
                crate::grid::controller::abi::reovim_grid_grid_line_fill(
                    (load::<i32>(win, w.win_view_width) - width).max(0),
                    load(win, w.win_view_width),
                    load(win, h.window_lastline_character),
                    attribute,
                    (*h.messages).grids,
                );
                crate::grid::controller::abi::reovim_grid_grid_line_flush((*h.messages).grids);
                h.set_empty_rows(win, state.start_row);
                *field::<i32>(win, w.win_botline) = state.line;
            } else {
                reovim_win_draw_end(
                    win,
                    load(win, h.window_lastline_character),
                    true,
                    state.start_row,
                    load(win, w.win_view_height),
                    h.at_highlight,
                    host,
                );
                h.set_empty_rows(win, state.start_row);
                *field::<i32>(win, w.win_botline) = state.line;
            }
        } else {
            if state.eof {
                *field::<i32>(win, w.win_botline) = load::<i32>(buffer, w.buf_lines) + 1;
                let fill = h.fill_lines(win, load(win, w.win_botline));
                if fill > 0
                    && !load::<bool>(win, h.window_bottom_fill)
                    && state.row < load::<i32>(win, w.win_view_height)
                {
                    let fold = FoldInfo {
                        line: 0,
                        level: 0,
                        low_level: 0,
                        lines: 0,
                    };
                    state.row = (h.draw_line)(
                        win,
                        load(win, w.win_botline),
                        state.row,
                        load(win, w.win_view_height),
                        0,
                        false,
                        ptr::null_mut(),
                        fold,
                        false,
                    );
                    if load::<bool>(win, h.window_redraw_statuscolumn) {
                        state.eof = false;
                        return true;
                    }
                }
            } else if *h.dollar_column == -1 || win != *w.current_win {
                *field::<i32>(win, w.win_botline) = state.line;
            }
            let mut last_line = state.bottom_scroll_start;
            if state.middle_end >= state.row {
                last_line = last_line.min(state.middle_start);
            }
            if state.modified_bottom > load::<i32>(buffer, w.buf_lines) {
                last_line = 0;
            }
            reovim_win_draw_end(
                win,
                load(win, w.win_fill_eob),
                false,
                last_line.max(state.row),
                load(win, w.win_view_height),
                h.eob_highlight,
                host,
            );
            h.set_empty_rows(win, state.row);
        }
        false
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct WindowExtmark {
    pub namespace: i32,
    pub mark: u64,
    pub row: i32,
    pub column: i32,
}
#[repr(C)]
#[derive(Default)]
pub struct SpellVars {
    pub has_spell: bool,
    pub unchanged: bool,
    pub checked_column: i32,
    pub checked_line: i32,
    pub capital_column: i32,
    pub capital_line: i32,
}
/// # Safety
/// Pointer arguments must reference live native storage matching this ABI,
/// with writable output capacity and the native callback contracts preserved.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_win_update(win: *mut c_void, host: *const ScreenHost) {
    unsafe {
        let h = &*host;
        let w = &*h.windows;
        // GridView's first field is its ScreenGrid target.
        if load::<*mut crate::compositor::Grid>(win, w.win_gridview) == h.default_grid
            && load::<i32>(win, w.win_col) >= *h.columns
        {
            return;
        }
        let mut rows = UpdateRows {
            index: 0,
            row: 0,
            start_row: 0,
            line: 0,
            modified_top: 0,
            modified_bottom: 0,
            top_end: 0,
            middle_start: 999,
            middle_end: 0,
            bottom_start: 999,
            bottom_scroll_start: 999,
            syntax_last: 0,
            did_update: 1,
            scrolled_down: false,
            scrolled_for_modification: false,
            top_to_modification: false,
            eof: false,
            did_line: false,
        };
        let mut redraw_type = load::<i32>(win, w.win_redraw_type);
        if !reovim_win_update_prepare(win, redraw_type, host) {
            return;
        }
        let buffer = load::<*mut c_void>(win, w.win_buffer);
        let saved_interrupt = *h.interrupted;
        *h.interrupted = false;
        let mut timeout =
            crate::profile::reovim_profile_setlimit(*h.redraw_time, (*h.matches).clock);
        crate::syntax::reovim_syn_set_timeout(&mut timeout, h.syntax);
        (*h.window_extmarks).size = 0;
        crate::decoration::reovim_decor_redraw_reset(win, h.decoration_state, h.decorations);
        crate::decoration::reovim_decor_providers_invoke_win(win, h.providers);
        let terminal = load::<*mut c_void>(buffer, w.buf_terminal);
        if !terminal.is_null() && (h.terminal_suspended)(terminal) {
            let last = load::<i32>(buffer, w.buf_lines) - 1;
            crate::decoration::reovim_decor_range_add_virt(
                h.decoration_state,
                last,
                0,
                last,
                0,
                h.suspended_text,
                false,
                h.decorations,
            );
        }
        let mut window = first(h);
        while !window.is_null() {
            if load::<*mut c_void>(window, w.win_buffer) == load::<*mut c_void>(win, w.win_buffer)
                && reovim_win_redraw_signcols(window, host)
            {
                h.changed_above_window(window);
                reovim_redraw_later(window, 40, host);
            }
            window = load(window, w.win_next);
        }
        *field::<i32>(buffer, h.buf_sign_last_max) = load(buffer, (*h.decorations).buf_sign_max);
        h.validate_virtual_column(win);
        redraw_type = load(win, w.win_redraw_type);
        crate::matches::abi::reovim_match_init_search_hl(win, h.search_highlight, h.matches);
        reovim_win_update_skip_column(win, host);
        let number_width_before = load::<i32>(win, h.win_number_column_width);
        reovim_win_update_modified_range(
            win,
            buffer,
            &mut redraw_type,
            &mut rows.top_end,
            &mut rows.modified_top,
            &mut rows.modified_bottom,
            &mut rows.top_to_modification,
            host,
        );
        let concealed_topline =
            reovim_win_update_top_rows(win, buffer, &mut redraw_type, &mut rows.top_end, host);
        reovim_win_update_scroll_cache(
            win,
            &mut redraw_type,
            rows.modified_top,
            concealed_topline,
            &mut rows.top_end,
            &mut rows.middle_start,
            &mut rows.middle_end,
            &mut rows.bottom_start,
            &mut rows.bottom_scroll_start,
            &mut rows.scrolled_down,
            host,
        );
        reovim_win_update_visual(
            win,
            buffer,
            redraw_type,
            rows.top_end,
            rows.scrolled_down,
            &mut rows.middle_start,
            &mut rows.middle_end,
            host,
        );
        let mut cursor_fold = FoldInfo {
            line: 0,
            level: 0,
            low_level: 0,
            lines: 0,
        };
        reovim_win_update_cursorline(win, &mut cursor_fold, host);
        if win == *w.current_win {
            *h.conceal_used.cast_mut() = reovim_conceal_cursor_line(*w.current_win, host);
        }
        crate::highlight::core::abi::reovim_hlcore_win_check_ns_hl(win, (*h.highlights).core);
        let mut spell = SpellVars::default();
        rows.line = load(win, w.win_topline);
        if crate::spell::incoming::reovim_spell_window_direct(win) {
            spell.has_spell = true;
            spell.unchanged = rows.modified_top == 0;
        }
        let mut restart = false;
        let mut old_bottom = 0;
        loop {
            reovim_win_update_rows(
                win,
                buffer,
                &mut rows,
                ptr::addr_of_mut!(spell).cast(),
                &cursor_fold,
                restart,
                host,
            );
            if !reovim_win_update_bottom(win, buffer, &mut rows, &mut old_bottom, host) {
                break;
            }
            restart = true;
        }
        if load::<i32>(win, w.win_redraw_type) >= 30 {
            reovim_draw_vsep_win(win, host);
            reovim_draw_hsep_win(win, host);
        }
        crate::syntax::reovim_syn_set_timeout(ptr::null_mut(), h.syntax);
        *field::<i32>(win, w.win_redraw_type) = 0;
        *field::<i32>(win, h.window_old_top_fill) = load(win, w.win_topfill);
        *field::<bool>(win, h.window_old_bottom_fill) = load(win, h.window_bottom_fill);
        let mut index = 0;
        while index < (*h.window_extmarks).size {
            let mark = *(*h.window_extmarks).items.add(index);
            (h.send_window_extmark)(
                load(field(win, w.win_grid), w.grid_handle),
                load(win, w.win_handle),
                mark.namespace,
                mark.mark,
                mark.row,
                mark.column,
            );
            index += 1;
        }
        if *h.dollar_column == -1 || win != *w.current_win {
            *field::<i32>(win, w.win_valid) |= 32;
            *field::<bool>(win, w.win_viewport_invalid) = true;
            if win == *w.current_win
                && load::<i32>(win, w.win_botline) != old_bottom
                && !*h.recursive_update
            {
                *h.recursive_update = true;
                *field::<i32>(*w.current_win, w.win_valid) &= !128;
                h.update_topline(*w.current_win);
                if *h.must_redraw != 0 {
                    let modified = load::<bool>(*w.current_buf, h.buffer_modified);
                    *field::<bool>(*w.current_buf, h.buffer_modified) = false;
                    h.cursor_columns(*w.current_win, true);
                    reovim_win_update(*w.current_win, host);
                    *h.must_redraw = 0;
                    *field::<bool>(*w.current_buf, h.buffer_modified) = modified;
                }
                *h.recursive_update = false;
            }
        }
        let terminal = load::<*mut c_void>(buffer, w.buf_terminal);
        if number_width_before != load::<i32>(win, h.win_number_column_width) && !terminal.is_null()
        {
            (w.terminal_size)(terminal);
        }
        if !*h.interrupted {
            *h.interrupted = saved_interrupt;
        }
    }
}

/// Native C layout comparison for borrowed render storage.
/// # Safety
/// Pointer arguments must reference live native storage matching this ABI,
/// with writable output capacity and the native callback contracts preserved.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_render_layout_screenhost(
    out: *mut usize,
    capacity: usize,
) -> usize {
    let values = [
        core::mem::size_of::<ScreenHost>(),
        core::mem::align_of::<ScreenHost>(),
        core::mem::offset_of!(ScreenHost, interrupted),
        core::mem::offset_of!(ScreenHost, recursive_update),
        core::mem::offset_of!(ScreenHost, window_extmarks),
        core::mem::offset_of!(ScreenHost, suspended_text),
        core::mem::offset_of!(ScreenHost, terminal_suspended),
        core::mem::offset_of!(ScreenHost, send_window_extmark),
        core::mem::offset_of!(ScreenHost, window_display_tick),
        core::mem::offset_of!(ScreenHost, window_filler_rows),
        core::mem::offset_of!(ScreenHost, window_lastline_character),
        core::mem::offset_of!(ScreenHost, at_highlight),
        core::mem::offset_of!(ScreenHost, eob_highlight),
        core::mem::offset_of!(ScreenHost, spell_capital_line),
        core::mem::offset_of!(ScreenHost, window_last_cursorline),
        core::mem::offset_of!(ScreenHost, window_last_number_cursor),
        core::mem::offset_of!(ScreenHost, window_redraw_statuscolumn),
        core::mem::offset_of!(ScreenHost, window_fold_text),
        core::mem::offset_of!(ScreenHost, display_flags),
        core::mem::offset_of!(ScreenHost, display_lastline),
        core::mem::offset_of!(ScreenHost, display_truncate),
        core::mem::offset_of!(ScreenHost, decoration_state),
        core::mem::offset_of!(ScreenHost, draw_line),
        core::mem::offset_of!(ScreenHost, dollar_column),
        core::mem::offset_of!(ScreenHost, old_visual_fields),
        core::mem::offset_of!(ScreenHost, window_linebreak),
        core::mem::offset_of!(ScreenHost, window_virtualedit),
        core::mem::offset_of!(ScreenHost, virtualedit_all),
        core::mem::offset_of!(ScreenHost, virtualedit_block),
        core::mem::offset_of!(ScreenHost, window_bottom_fill),
        core::mem::offset_of!(ScreenHost, window_old_bottom_fill),
        core::mem::offset_of!(ScreenHost, window_old_top_fill),
        core::mem::offset_of!(ScreenHost, window_update_rows),
        core::mem::offset_of!(ScreenHost, win_number_column_width),
        core::mem::offset_of!(ScreenHost, buffer_modified_top),
        core::mem::offset_of!(ScreenHost, buffer_modified_bottom),
        core::mem::offset_of!(ScreenHost, buffer_syntax_sync_linebreaks),
        core::mem::offset_of!(ScreenHost, window_match_head),
        core::mem::offset_of!(ScreenHost, match_next),
        core::mem::offset_of!(ScreenHost, match_program),
        core::mem::offset_of!(ScreenHost, cursor_search_line),
        core::mem::offset_of!(ScreenHost, windows),
        core::mem::offset_of!(ScreenHost, exiting),
        core::mem::offset_of!(ScreenHost, forbidden),
        core::mem::offset_of!(ScreenHost, must_redraw),
        core::mem::offset_of!(ScreenHost, ruler),
        core::mem::offset_of!(ScreenHost, redraw_cmdline),
        core::mem::offset_of!(ScreenHost, redraw_tabline),
        core::mem::offset_of!(ScreenHost, need_title),
        core::mem::offset_of!(ScreenHost, win_redraw_top),
        core::mem::offset_of!(ScreenHost, win_redraw_bot),
        core::mem::offset_of!(ScreenHost, win_grid_valid),
        core::mem::offset_of!(ScreenHost, frame_leaf),
        core::mem::offset_of!(ScreenHost, frame_row),
        core::mem::offset_of!(ScreenHost, frame_col),
        core::mem::offset_of!(ScreenHost, decorations),
        core::mem::offset_of!(ScreenHost, state),
        core::mem::offset_of!(ScreenHost, min_width),
        core::mem::offset_of!(ScreenHost, win_conceal_cursor),
        core::mem::offset_of!(ScreenHost, win_cursorline_row),
        core::mem::offset_of!(ScreenHost, win_number_width),
        core::mem::offset_of!(ScreenHost, win_nrwidth_width),
        core::mem::offset_of!(ScreenHost, win_nrwidth_line_count),
        core::mem::offset_of!(ScreenHost, win_statuscol_line_count),
        core::mem::offset_of!(ScreenHost, win_max_sign_width),
        core::mem::offset_of!(ScreenHost, win_sign_width),
        core::mem::offset_of!(ScreenHost, buf_sign_last_max),
        core::mem::offset_of!(ScreenHost, conceal_used),
        core::mem::offset_of!(ScreenHost, icon),
        core::mem::offset_of!(ScreenHost, title),
        core::mem::offset_of!(ScreenHost, status_syntax),
        core::mem::offset_of!(ScreenHost, echo_space_index),
        core::mem::offset_of!(ScreenHost, command_column),
        core::mem::offset_of!(ScreenHost, ruler_column),
        core::mem::offset_of!(ScreenHost, ruler_width),
        core::mem::offset_of!(ScreenHost, showcmd),
        core::mem::offset_of!(ScreenHost, showcmd_location),
        core::mem::offset_of!(ScreenHost, columns),
        core::mem::offset_of!(ScreenHost, win_separator_chars),
        core::mem::offset_of!(ScreenHost, win_rightleft),
        core::mem::offset_of!(ScreenHost, default_view),
        core::mem::offset_of!(ScreenHost, compatibility),
        core::mem::offset_of!(ScreenHost, separator_hl),
        core::mem::offset_of!(ScreenHost, fold_hl),
        core::mem::offset_of!(ScreenHost, sign_hl),
        core::mem::offset_of!(ScreenHost, number_hl),
        core::mem::offset_of!(ScreenHost, highlight_count),
        core::mem::offset_of!(ScreenHost, space),
        core::mem::offset_of!(ScreenHost, window_highlight),
        core::mem::offset_of!(ScreenHost, highlight_search),
        core::mem::offset_of!(ScreenHost, no_highlight_search),
        core::mem::offset_of!(ScreenHost, search_program),
        core::mem::offset_of!(ScreenHost, search_match),
        core::mem::offset_of!(ScreenHost, search_timeout),
        core::mem::offset_of!(ScreenHost, redraw_time),
        core::mem::offset_of!(ScreenHost, global_busy),
        core::mem::offset_of!(ScreenHost, message_silent),
        core::mem::offset_of!(ScreenHost, key_typed),
        core::mem::offset_of!(ScreenHost, redraw_mode),
        core::mem::offset_of!(ScreenHost, message_row),
        core::mem::offset_of!(ScreenHost, message_col),
        core::mem::offset_of!(ScreenHost, recording_register),
        core::mem::offset_of!(ScreenHost, mode_highlight),
        core::mem::offset_of!(ScreenHost, default_grid),
        core::mem::offset_of!(ScreenHost, message_grid),
        core::mem::offset_of!(ScreenHost, rows),
        core::mem::offset_of!(ScreenHost, starting),
        core::mem::offset_of!(ScreenHost, allocating_grid),
        core::mem::offset_of!(ScreenHost, tab_click_definitions),
        core::mem::offset_of!(ScreenHost, tab_click_count),
        core::mem::offset_of!(ScreenHost, grid_clear_event),
        core::mem::offset_of!(ScreenHost, fast_namespace),
        core::mem::offset_of!(ScreenHost, clear_commandline),
        core::mem::offset_of!(ScreenHost, mode_displayed),
        core::mem::offset_of!(ScreenHost, cmdline_last_drawn),
        core::mem::offset_of!(ScreenHost, redraw_popup),
        core::mem::offset_of!(ScreenHost, command_row),
        core::mem::offset_of!(ScreenHost, message_didany),
        core::mem::offset_of!(ScreenHost, message_didout),
        core::mem::offset_of!(ScreenHost, message_grid_invalid),
        core::mem::offset_of!(ScreenHost, message_highlight),
        core::mem::offset_of!(ScreenHost, updating_screen),
        core::mem::offset_of!(ScreenHost, exmode),
        core::mem::offset_of!(ScreenHost, resizing_screen),
        core::mem::offset_of!(ScreenHost, resizing_autocmd),
        core::mem::offset_of!(ScreenHost, command_height),
        core::mem::offset_of!(ScreenHost, option_lines),
        core::mem::offset_of!(ScreenHost, option_columns),
        core::mem::offset_of!(ScreenHost, tab_command_height),
        core::mem::offset_of!(ScreenHost, resize_event),
        core::mem::offset_of!(ScreenHost, redrawing_disabled),
        core::mem::offset_of!(ScreenHost, may_intro),
        core::mem::offset_of!(ScreenHost, show_intro),
        core::mem::offset_of!(ScreenHost, need_diff_redraw),
        core::mem::offset_of!(ScreenHost, display_tick),
        core::mem::offset_of!(ScreenHost, message_did_scroll),
        core::mem::offset_of!(ScreenHost, message_scrolled),
        core::mem::offset_of!(ScreenHost, message_scrolled_flush),
        core::mem::offset_of!(ScreenHost, message_discount),
        core::mem::offset_of!(ScreenHost, need_wait_return),
        core::mem::offset_of!(ScreenHost, highlights),
        core::mem::offset_of!(ScreenHost, syntax),
        core::mem::offset_of!(ScreenHost, providers),
        core::mem::offset_of!(ScreenHost, clear_message_event),
        core::mem::offset_of!(ScreenHost, win_current_nrwidth),
        core::mem::offset_of!(ScreenHost, buffer_modified),
        core::mem::offset_of!(ScreenHost, buffer_syntax_tick),
        core::mem::offset_of!(ScreenHost, buffer_decoration_tick),
        core::mem::offset_of!(ScreenHost, win_blend),
        core::mem::offset_of!(ScreenHost, win_namespace_attrs),
        core::mem::offset_of!(ScreenHost, must_redraw_popup),
        core::mem::offset_of!(ScreenHost, intro_message),
        core::mem::offset_of!(ScreenHost, win_status_cursor),
        core::mem::offset_of!(ScreenHost, win_status_virtcol),
        core::mem::offset_of!(ScreenHost, win_status_topline),
        core::mem::offset_of!(ScreenHost, win_status_line_count),
        core::mem::offset_of!(ScreenHost, win_status_topfill),
        core::mem::offset_of!(ScreenHost, win_status_empty),
        core::mem::offset_of!(ScreenHost, win_status_recording),
        core::mem::offset_of!(ScreenHost, win_status_state),
        core::mem::offset_of!(ScreenHost, win_status_visual_mode),
        core::mem::offset_of!(ScreenHost, win_status_visual_position),
        core::mem::offset_of!(ScreenHost, win_winbar),
        core::mem::offset_of!(ScreenHost, visual_position),
        core::mem::offset_of!(ScreenHost, visual_mode),
        core::mem::offset_of!(ScreenHost, show_mode_option),
        core::mem::offset_of!(ScreenHost, restart_edit),
        core::mem::offset_of!(ScreenHost, reverse_insert),
        core::mem::offset_of!(ScreenHost, paste),
        core::mem::offset_of!(ScreenHost, edit_submode),
        core::mem::offset_of!(ScreenHost, edit_submode_pre),
        core::mem::offset_of!(ScreenHost, edit_submode_extra),
        core::mem::offset_of!(ScreenHost, edit_submode_highlight),
        core::mem::offset_of!(ScreenHost, message_no_more),
        core::mem::offset_of!(ScreenHost, lines_left),
        core::mem::offset_of!(ScreenHost, visual_select),
        core::mem::offset_of!(ScreenHost, win_arabic),
        core::mem::offset_of!(ScreenHost, name_buffer),
        core::mem::offset_of!(ScreenHost, name_buffer_size),
        core::mem::offset_of!(ScreenHost, messages),
        core::mem::offset_of!(ScreenHost, status),
        core::mem::offset_of!(ScreenHost, popup),
        core::mem::offset_of!(ScreenHost, lazyredraw),
        core::mem::offset_of!(ScreenHost, do_redraw),
        core::mem::offset_of!(ScreenHost, lifecycle),
        core::mem::offset_of!(ScreenHost, min_columns),
        core::mem::offset_of!(ScreenHost, matches),
        core::mem::offset_of!(ScreenHost, search_highlight),
    ];
    if capacity >= values.len() {
        unsafe {
            core::ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
}

/// Native C layout comparison for borrowed render storage.
/// # Safety
/// Pointer arguments must reference live native storage matching this ABI,
/// with writable output capacity and the native callback contracts preserved.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_render_layout_updaterows(
    out: *mut usize,
    capacity: usize,
) -> usize {
    let values = [
        core::mem::size_of::<UpdateRows>(),
        core::mem::align_of::<UpdateRows>(),
        core::mem::offset_of!(UpdateRows, index),
        core::mem::offset_of!(UpdateRows, row),
        core::mem::offset_of!(UpdateRows, start_row),
        core::mem::offset_of!(UpdateRows, line),
        core::mem::offset_of!(UpdateRows, modified_top),
        core::mem::offset_of!(UpdateRows, modified_bottom),
        core::mem::offset_of!(UpdateRows, top_end),
        core::mem::offset_of!(UpdateRows, middle_start),
        core::mem::offset_of!(UpdateRows, middle_end),
        core::mem::offset_of!(UpdateRows, bottom_start),
        core::mem::offset_of!(UpdateRows, bottom_scroll_start),
        core::mem::offset_of!(UpdateRows, syntax_last),
        core::mem::offset_of!(UpdateRows, did_update),
        core::mem::offset_of!(UpdateRows, scrolled_down),
        core::mem::offset_of!(UpdateRows, scrolled_for_modification),
        core::mem::offset_of!(UpdateRows, top_to_modification),
        core::mem::offset_of!(UpdateRows, eof),
        core::mem::offset_of!(UpdateRows, did_line),
    ];
    if capacity >= values.len() {
        unsafe {
            core::ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
}

/// Native C layout comparison for borrowed render storage.
/// # Safety
/// Pointer arguments must reference live native storage matching this ABI,
/// with writable output capacity and the native callback contracts preserved.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_render_layout_foldinfo(out: *mut usize, capacity: usize) -> usize {
    let values = [
        core::mem::size_of::<FoldInfo>(),
        core::mem::align_of::<FoldInfo>(),
        core::mem::offset_of!(FoldInfo, line),
        core::mem::offset_of!(FoldInfo, level),
        core::mem::offset_of!(FoldInfo, low_level),
        core::mem::offset_of!(FoldInfo, lines),
    ];
    if capacity >= values.len() {
        unsafe {
            core::ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
}

/// Native C layout comparison for borrowed render storage.
/// # Safety
/// Pointer arguments must reference live native storage matching this ABI,
/// with writable output capacity and the native callback contracts preserved.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_render_layout_windowline(
    out: *mut usize,
    capacity: usize,
) -> usize {
    let values = [
        core::mem::size_of::<WindowLine>(),
        core::mem::align_of::<WindowLine>(),
        core::mem::offset_of!(WindowLine, line),
        core::mem::offset_of!(WindowLine, rows),
        core::mem::offset_of!(WindowLine, valid),
        core::mem::offset_of!(WindowLine, folded),
        core::mem::offset_of!(WindowLine, fold_end),
        core::mem::offset_of!(WindowLine, last_line),
    ];
    if capacity >= values.len() {
        unsafe {
            core::ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
}

/// Native C layout comparison for borrowed render storage.
/// # Safety
/// Pointer arguments must reference live native storage matching this ABI,
/// with writable output capacity and the native callback contracts preserved.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_render_layout_spellvars(out: *mut usize, capacity: usize) -> usize {
    let values = [
        core::mem::size_of::<SpellVars>(),
        core::mem::align_of::<SpellVars>(),
        core::mem::offset_of!(SpellVars, has_spell),
        core::mem::offset_of!(SpellVars, unchanged),
        core::mem::offset_of!(SpellVars, checked_column),
        core::mem::offset_of!(SpellVars, checked_line),
        core::mem::offset_of!(SpellVars, capital_column),
        core::mem::offset_of!(SpellVars, capital_line),
    ];
    if capacity >= values.len() {
        unsafe {
            core::ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
}

/// Native C layout comparison for borrowed render storage.
/// # Safety
/// Pointer arguments must reference live native storage matching this ABI,
/// with writable output capacity and the native callback contracts preserved.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_render_layout_windowextmark(
    out: *mut usize,
    capacity: usize,
) -> usize {
    let values = [
        core::mem::size_of::<WindowExtmark>(),
        core::mem::align_of::<WindowExtmark>(),
        core::mem::offset_of!(WindowExtmark, namespace),
        core::mem::offset_of!(WindowExtmark, mark),
        core::mem::offset_of!(WindowExtmark, row),
        core::mem::offset_of!(WindowExtmark, column),
    ];
    if capacity >= values.len() {
        unsafe {
            core::ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
}

// Both widths are positive: win_col_off2 adds a nonnegative number-column width.
fn align_skip_column(skip: i32, first: i32, continuation: i32) -> i32 {
    if skip < first {
        0
    } else {
        first + (skip - first) / continuation * continuation
    }
}
#[cfg(test)]
mod skip_column_tests {
    use super::align_skip_column;
    #[test]
    fn arithmetic_matches_original_wrapped_row_boundaries() {
        for first in 1..=80 {
            for additional in [0, 1, 3, 8] {
                let continuation = first + additional;
                for skip in 1..=1200 {
                    let mut column = first;
                    let mut increment = first;
                    while column < skip {
                        increment = continuation;
                        column += increment;
                    }
                    let original = if column == skip {
                        column
                    } else {
                        column - increment
                    };
                    assert_eq!(align_skip_column(skip, first, continuation), original);
                }
            }
        }
        assert_eq!(align_skip_column(i32::MAX, 80, 88), 2147483616);
    }
}
/// # Safety
/// Screen dimensions and callback obey Native screen-size contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_check_screensize(
    minimum: unsafe extern "C" fn() -> i32,
    min_columns: i32,
    host: *const ScreenHost,
) {
    unsafe {
        let h = &*host;
        check_size(minimum(), min_columns, h);
    }
}
/// # Safety
/// State and callback obey Native commandline prompt contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_cmdline_number_prompt(mode: i32, host: *const ScreenHost) -> bool {
    unsafe {
        let h = &*host;
        !*(*(*h.messages).ui).extensions.add(4) && *h.state & mode != 0 && command_mouse_used(h)
    }
}
screen_export!(reovim_msg_pos_mode, () -> (), h, { *h.message_col=0;*h.message_row=*h.rows-1; });
/// # Safety
/// Options, state and callback follow Native redraw contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_redrawing(
    lazy: *const i32,
    redraw: *const bool,
    host: *const ScreenHost,
) -> bool {
    unsafe {
        let h = &*host;
        *h.redrawing_disabled == 0
            && !(*lazy != 0
                && crate::input::buffer::reovim_char_avail((*(*h.messages).prompt_input).buffers)
                && !*h.key_typed
                && !*redraw)
    }
}
screen_export!(reovim_setcursor, () -> (), h, { reovim_setcursor_mayforce(*(*h.windows).current_win,false,h); });
screen_export!(reovim_status_redraw_curbuf, () -> (), h, { reovim_status_redraw_buf(*(*h.windows).current_buf,h); });

unsafe fn check_size(minimum: i32, min_columns: i32, h: &ScreenHost) {
    unsafe {
        *h.rows.cast_mut() = (*h.rows).max(minimum).min(1000);
        *h.columns.cast_mut() = (*h.columns).clamp(min_columns, 10000);
    }
}

unsafe fn command_one_key(h: &ScreenHost) -> bool {
    unsafe {
        let owner = &*(*h.popup).command;
        let line = crate::completion::boundary::reovim_get_cmdline_info(owner);
        *field::<bool>(line, *(*owner.base).cmdline_offsets.add(23))
    }
}
unsafe fn command_mouse_used(h: &ScreenHost) -> bool {
    unsafe {
        let owner = &*(*h.popup).command;
        let line = crate::completion::boundary::reovim_get_cmdline_info(owner);
        !(*field::<*mut bool>(line, *(*owner.base).cmdline_offsets.add(24))).is_null()
    }
}

impl ScreenHost {
    #[inline]
    pub(crate) unsafe fn changed_above_window(&self, a0: *mut c_void) {
        unsafe {
            let v = (*(*self.windows).mouse).viewport;
            crate::cursor::viewport::reovim_changed_line_abv_curs_win(a0, v)
        }
    }
    #[inline]
    pub(crate) unsafe fn validate_virtual_column(&self, a0: *mut c_void) {
        unsafe {
            let v = (*(*self.windows).mouse).viewport;
            crate::cursor::viewport::reovim_validate_virtcol(a0, v)
        }
    }
    #[inline]
    pub(crate) unsafe fn set_empty_rows(&self, a0: *mut c_void, a1: i32) {
        unsafe {
            let v = (*(*self.windows).mouse).viewport;
            crate::cursor::viewport::reovim_set_empty_rows(a0, a1, v)
        }
    }
    #[inline]
    pub(crate) unsafe fn fill_lines(&self, a0: *mut c_void, a1: i32) -> i32 {
        unsafe {
            let v = (*(*self.windows).mouse).viewport;
            crate::cursor::plines::reovim_win_get_fill(a0, a1, (*v).text)
        }
    }
    #[inline]
    pub(crate) unsafe fn block_columns(
        &self,
        a0: *mut c_void,
        a1: *mut crate::value::mbyte::Position,
        a2: *mut crate::value::mbyte::Position,
        a3: *mut i32,
        a4: *mut i32,
    ) {
        unsafe {
            let v = (*(*self.windows).mouse).viewport;
            crate::cursor::plines::reovim_getvcols(a0, a1, a2, a3, a4, (*v).text)
        }
    }
    #[inline]
    pub(crate) unsafe fn range_height(&self, a0: *mut c_void, a1: i32, a2: i32, a3: i32) -> i32 {
        unsafe {
            let v = (*(*self.windows).mouse).viewport;
            crate::cursor::plines::reovim_plines_m_win(a0, a1, a2, a3, (*v).text)
        }
    }
    #[inline]
    pub(crate) unsafe fn may_fill(&self, a0: *mut c_void) -> bool {
        unsafe {
            let v = (*(*self.windows).mouse).viewport;
            crate::cursor::plines::reovim_win_may_fill(a0, (*v).text)
        }
    }
    #[inline]
    pub(crate) unsafe fn changed_window(&self, a0: *mut c_void) {
        unsafe {
            let v = (*(*self.windows).mouse).viewport;
            crate::cursor::viewport::reovim_changed_window_setting(a0, v)
        }
    }
    #[inline]
    pub(crate) unsafe fn validate_cursor(&self, a0: *mut c_void) {
        unsafe {
            let v = (*(*self.windows).mouse).viewport;
            crate::cursor::viewport::reovim_validate_cursor(a0, v)
        }
    }
    #[inline]
    pub(crate) unsafe fn minimum_rows(&self, a0: *mut c_void) -> i32 {
        unsafe { crate::value::window::control::min_rows(&*self.windows, a0) }
    }
    #[inline]
    pub(crate) unsafe fn changed_above_cursor(&self) {
        unsafe {
            let v = (*(*self.windows).mouse).viewport;
            crate::cursor::viewport::reovim_changed_line_abv_curs(v)
        }
    }
    #[inline]
    pub(crate) unsafe fn invalidate_bottom(&self, a0: *mut c_void) {
        unsafe {
            let v = (*(*self.windows).mouse).viewport;
            crate::cursor::viewport::reovim_invalidate_botline_win(a0, v)
        }
    }
    #[inline]
    pub(crate) unsafe fn update_topline(&self, a0: *mut c_void) {
        unsafe {
            let v = (*(*self.windows).mouse).viewport;
            crate::cursor::viewport::scroll::reovim_update_topline(a0, (*v).scroll)
        }
    }
    #[inline]
    pub(crate) unsafe fn update_cursor_want(&self) {
        unsafe {
            let v = (*(*self.windows).mouse).viewport;
            crate::cursor::viewport::reovim_update_curswant(v)
        }
    }
    #[inline]
    pub(crate) unsafe fn physical_lines(&self, a0: *mut c_void, a1: i32) -> i32 {
        unsafe {
            let v = (*(*self.windows).mouse).viewport;
            crate::cursor::plines::reovim_plines_win(a0, a1, true, (*v).text)
        }
    }
    #[inline]
    pub(crate) unsafe fn corrected_line_height(
        &self,
        a0: *mut c_void,
        a1: i32,
        a2: *mut i32,
    ) -> i32 {
        unsafe {
            let v = (*(*self.windows).mouse).viewport;
            crate::cursor::viewport::reovim_plines_correct_topline(
                a0,
                a1,
                a2,
                true,
                core::ptr::null_mut(),
                v,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn topline_height(&self, a0: *mut c_void, a1: i32) -> i32 {
        unsafe {
            let v = (*(*self.windows).mouse).viewport;
            crate::cursor::viewport::reovim_plines_correct_topline(
                a0,
                a1,
                core::ptr::null_mut(),
                true,
                core::ptr::null_mut(),
                v,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn last_virtual_column(
        &self,
        a0: *mut c_void,
        a1: *mut crate::value::mbyte::Position,
        a2: *mut i32,
    ) {
        unsafe {
            let v = (*(*self.windows).mouse).viewport;
            crate::cursor::plines::reovim_getvvcol(
                a0,
                a1,
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                a2,
                (*v).text,
            )
        }
    }
}

impl ScreenHost {
    #[inline]
    pub(crate) unsafe fn cursor_columns(&self, a0: *mut c_void, a1: bool) {
        unsafe {
            crate::cursor::viewport::scroll::reovim_curs_columns(
                a0,
                i32::from(a1),
                (*(*(*self.windows).mouse).viewport).scroll,
            )
        }
    }
}

pub(crate) unsafe fn default_grid_alloc() -> bool {
    unsafe { reovim_default_grid_alloc(crate::host_tables::screen()) }
}

pub(crate) unsafe fn redraw_buf_line_later(buffer: *mut c_void, line: i32, force: bool) {
    unsafe { reovim_redraw_buf_line_later(buffer, line, force, crate::host_tables::screen()) }
}

pub(crate) unsafe fn redraw_later(window: *mut c_void, kind: i32) {
    unsafe { reovim_redraw_later(window, kind, crate::host_tables::screen()) }
}

pub(crate) unsafe fn redraw_statuslines() {
    unsafe { reovim_redraw_statuslines(crate::host_tables::screen()) }
}

pub(crate) unsafe fn screenclear() {
    unsafe { reovim_screenclear(crate::host_tables::screen()) }
}

pub(crate) unsafe fn setcursor() {
    unsafe { reovim_setcursor(crate::host_tables::screen()) }
}

pub(crate) unsafe fn show_cursor_info_later(force: bool) {
    unsafe { reovim_show_cursor_info_later(force, crate::host_tables::screen()) }
}

pub(crate) unsafe fn showmode() -> i32 {
    unsafe { reovim_showmode(crate::host_tables::screen()) }
}

pub(crate) unsafe fn status_redraw_buf(buffer: *mut c_void) {
    unsafe { reovim_status_redraw_buf(buffer, crate::host_tables::screen()) }
}

pub(crate) unsafe fn unshowmode(force: bool) {
    unsafe { reovim_unshowmode(force, crate::host_tables::screen()) }
}

pub(crate) unsafe fn update_screen() -> i32 {
    unsafe { reovim_update_screen(crate::host_tables::screen()) }
}
