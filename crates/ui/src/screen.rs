//! Redraw scheduling traverses native windows without C forwarding between Rust kernels.
use crate::autocmd::retired::reovim_autocmd_dispatch_host;
use crate::fold::retired::reovim_fold_host;
use crate::fold::retired::reovim_fold_query_host;
use crate::regex::reovim_regex_boundary_host;
use crate::value::normal_mode::retired::reovim_normal_mode_host;
use crate::value::window::WindowHost;
use core::ffi::c_void;
use core::ptr;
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
/// `FR_COL`
pub(crate) const FRAME_COL: i32 = 2;
/// `offsetof(win_T, w_nrwidth_line_count)`
pub(crate) const WIN_NRWIDTH_LINE_COUNT: usize = 10912;
/// `offsetof(win_T, w_maxscwidth)`
pub(crate) const WIN_MAX_SIGN_WIDTH: usize = 680;
/// `offsetof(win_T, w_scwidth)`
pub(crate) const WIN_SIGN_WIDTH: usize = 672;
/// `offsetof(win_T, w_p_rl)`
pub(crate) use crate::value::abi_types::WIN_RIGHTLEFT;
#[repr(C)]
pub struct ScreenHost(pub u8);

impl ScreenHost {
    #[inline(always)]
    pub(crate) fn interrupted(&self) -> *mut bool {
        (&raw mut crate::startup::globals_retired::got_int).cast()
    }
    #[inline(always)]
    pub(crate) fn display_flags(&self) -> *const u32 {
        (&raw const crate::startup::globals_retired::dy_flags).cast()
    }
    #[inline(always)]
    pub(crate) fn dollar_column(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::dollar_vcol).cast()
    }
    #[inline(always)]
    pub(crate) fn windows(&self) -> *const WindowHost {
        (&raw const crate::value::window::eval_retired::REOVIM_WINDOW_HOST).cast()
    }
    #[inline(always)]
    pub(crate) fn must_redraw(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::must_redraw).cast()
    }
    #[inline(always)]
    pub(crate) fn ruler(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::p_ru).cast()
    }
    #[inline(always)]
    pub(crate) fn redraw_cmdline(&self) -> *mut bool {
        (&raw mut crate::startup::globals_retired::redraw_cmdline).cast()
    }
    #[inline(always)]
    pub(crate) fn redraw_tabline(&self) -> *const bool {
        (&raw const crate::startup::globals_retired::redraw_tabline).cast()
    }
    #[inline(always)]
    pub(crate) fn decorations(&self) -> *const crate::decoration::DecorationHost {
        &raw const crate::decoration_retired::reovim_decoration_host
    }
    #[inline(always)]
    pub(crate) fn state(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::State).cast()
    }
    #[inline(always)]
    pub(crate) fn ruler_column(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::ru_col).cast()
    }
    #[inline(always)]
    pub(crate) fn showcmd(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::p_sc).cast()
    }
    #[inline(always)]
    pub(crate) fn showcmd_location(&self) -> *const *mut u8 {
        (&raw const crate::startup::globals_retired::p_sloc).cast()
    }
    #[inline(always)]
    pub(crate) fn columns(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::Columns).cast()
    }
    #[inline(always)]
    pub(crate) fn default_view(&self) -> *const c_void {
        (&raw const crate::startup::globals_retired::default_gridview).cast()
    }
    #[inline(always)]
    pub(crate) fn compatibility(&self) -> *const *mut u8 {
        (&raw const crate::startup::globals_retired::p_cpo).cast()
    }
    #[inline(always)]
    pub(crate) fn message_row(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::msg_row).cast()
    }
    #[inline(always)]
    pub(crate) fn message_col(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::msg_col).cast()
    }
    #[inline(always)]
    pub(crate) fn default_grid(&self) -> *mut crate::compositor::Grid {
        (&raw mut crate::startup::globals_retired::default_grid).cast()
    }
    #[inline(always)]
    pub(crate) fn message_grid(&self) -> *mut crate::compositor::Grid {
        (&raw mut crate::startup::globals_retired::msg_grid).cast()
    }
    #[inline(always)]
    pub(crate) fn rows(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::Rows).cast()
    }
    #[inline(always)]
    pub(crate) fn tab_click_definitions(&self) -> *mut *mut c_void {
        (&raw mut crate::startup::globals_retired::tab_page_click_defs).cast()
    }
    #[inline(always)]
    pub(crate) fn tab_click_count(&self) -> *mut usize {
        (&raw mut crate::startup::globals_retired::tab_page_click_defs_size).cast()
    }
    #[inline(always)]
    pub(crate) fn updating_screen(&self) -> *const bool {
        (&raw const crate::startup::globals_retired::updating_screen).cast()
    }
    #[inline(always)]
    pub fn redrawing_disabled(&self) -> *mut i32 {
        (&raw mut crate::startup::globals_retired::RedrawingDisabled).cast()
    }
    #[inline(always)]
    pub(crate) fn highlights(&self) -> *const crate::highlight_group::GroupHost {
        (&raw const crate::highlight_group::retired::reovim_highlight_group_host).cast()
    }
    #[inline(always)]
    pub(crate) fn syntax(&self) -> *const crate::syntax::SyntaxHost {
        &raw const crate::syntax::reovim_syntax_host
    }
    #[inline(always)]
    pub(crate) fn providers(&self) -> *const crate::decoration::ProviderHost {
        (&raw const crate::decoration_provider::REOVIM_DECOR_PROVIDER_HOST).cast()
    }
    #[inline(always)]
    pub(crate) fn visual_mode(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::VIsual_mode).cast()
    }
    #[inline(always)]
    pub(crate) fn show_mode_option(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::p_smd).cast()
    }
    #[inline(always)]
    pub(crate) fn edit_submode(&self) -> *const *mut u8 {
        (&raw const crate::startup::globals_retired::edit_submode).cast()
    }
    #[inline(always)]
    pub(crate) fn messages(&self) -> *const crate::message::Host {
        (&raw const crate::message::retired::reovim_message_core_host).cast()
    }
    #[inline(always)]
    pub(crate) fn status(&self) -> *const crate::statusline::StatusHost {
        &raw const crate::statusline::retired::reovim_status_host
    }
    #[inline(always)]
    pub fn lazyredraw(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::p_lz).cast()
    }
    #[inline(always)]
    pub(crate) fn do_redraw(&self) -> *const bool {
        (&raw const crate::startup::globals_retired::do_redraw).cast()
    }
}
unsafe fn field<T>(p: *mut c_void, offset: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(offset).cast() }
}
unsafe fn load<T: Copy>(p: *mut c_void, offset: usize) -> T {
    unsafe { field::<T>(p, offset).read() }
}
unsafe fn first(h: &ScreenHost) -> *mut c_void {
    unsafe {
        let w = &*h.windows();
        // The active tab keeps its window list in firstwin; tp_firstwin is
        // saved only when leaving that tab and can point to closed windows.
        *w.first_win()
    }
}
unsafe fn schedule(h: &ScreenHost, window: *mut c_void, kind: i32) {
    unsafe {
        debug_assert!(!window.is_null() || *EXITING);
        if !*EXITING
            && !*FORBIDDEN
            && load::<i32>(window, crate::value::window::WIN_REDRAW_TYPE) < kind
        {
            *field::<i32>(window, crate::value::window::WIN_REDRAW_TYPE) = kind;
            if kind >= 40 {
                *field::<i32>(window, crate::value::window::WIN_LINES_VALID) = 0;
            }
            *h.must_redraw() = (*h.must_redraw()).max(kind);
        }
    }
}
unsafe fn must_redraw(h: &ScreenHost, kind: i32) {
    unsafe {
        if !*FORBIDDEN {
            *h.must_redraw() = (*h.must_redraw()).max(kind);
        }
    }
}
/// # Safety
/// Window is live or null only while exiting; host points to native editor state.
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
pub unsafe extern "C" fn reovim_set_must_redraw(kind: i32, host: *const ScreenHost) {
    unsafe {
        must_redraw(&*host, kind);
    }
}
/// # Safety
/// Host points to native editor windows and redraw state.
pub unsafe extern "C" fn reovim_redraw_all_later(kind: i32, host: *const ScreenHost) {
    unsafe {
        let h = &*host;
        let mut window = first(h);
        while !window.is_null() {
            schedule(h, window, kind);
            window = load(window, crate::value::window::WIN_NEXT);
        }
        must_redraw(h, kind);
    }
}
/// # Safety
/// Host points to native window grids and redraw state.
pub unsafe extern "C" fn reovim_screen_invalidate_highlights(host: *const ScreenHost) {
    unsafe {
        let h = &*host;
        let mut window = first(h);
        while !window.is_null() {
            schedule(h, window, 40);
            *field::<bool>(window, WIN_GRID_VALID) = false;
            window = load(window, crate::value::window::WIN_NEXT);
        }
    }
}
/// # Safety
/// Buffer and host belong to the native editor.
pub unsafe extern "C" fn reovim_redraw_buf_later(
    buffer: *mut c_void,
    kind: i32,
    host: *const ScreenHost,
) {
    unsafe {
        let h = &*host;
        let mut window = first(h);
        while !window.is_null() {
            if load::<*mut c_void>(window, crate::value::window::WIN_BUFFER) == buffer {
                schedule(h, window, kind);
            }
            window = load(window, crate::value::window::WIN_NEXT);
        }
    }
}
/// # Safety
/// Host points to a live current buffer and editor windows.
pub unsafe extern "C" fn reovim_redraw_curbuf_later(kind: i32, host: *const ScreenHost) {
    unsafe {
        reovim_redraw_buf_later(*(*(*host).windows()).current_buf(), kind, host);
    }
}
unsafe fn schedule_range(h: &ScreenHost, window: *mut c_void, start: i32, end: i32) {
    unsafe {
        if end >= load::<i32>(window, crate::value::window::WIN_TOPLINE)
            && start < load::<i32>(window, crate::value::window::WIN_BOTLINE)
        {
            let top = field::<i32>(window, WIN_REDRAW_TOP);
            if *top == 0 || *top > start {
                *top = start;
            }
            let bottom = field::<i32>(window, WIN_REDRAW_BOT);
            if *bottom == 0 || *bottom < end {
                *bottom = end;
            }
            schedule(h, window, 10);
        }
    }
}
/// # Safety
/// Window and host point to native editor storage.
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
pub unsafe extern "C" fn reovim_redraw_buf_line_later(
    buffer: *mut c_void,
    line: i32,
    force: bool,
    host: *const ScreenHost,
) {
    unsafe {
        let h = &*host;
        let mut window = first(h);
        while !window.is_null() {
            if load::<*mut c_void>(window, crate::value::window::WIN_BUFFER) == buffer {
                let lines = load::<i32>(buffer, crate::value::window::BUF_LINES);
                schedule_range(h, window, line.min(lines), line.min(lines));
                if force && line > load::<i32>(buffer, crate::value::window::BUF_LINES) {
                    *field::<i32>(window, WIN_REDRAW_BOT) = line;
                }
            }
            window = load(window, crate::value::window::WIN_NEXT);
        }
    }
}
/// # Safety
/// Buffer and host point to native editor storage.
pub unsafe extern "C" fn reovim_redraw_buf_range_later(
    buffer: *mut c_void,
    start: i32,
    end: i32,
    host: *const ScreenHost,
) {
    unsafe {
        let h = &*host;
        let mut window = first(h);
        while !window.is_null() {
            if load::<*mut c_void>(window, crate::value::window::WIN_BUFFER) == buffer {
                schedule_range(h, window, start, end);
            }
            window = load(window, crate::value::window::WIN_NEXT);
        }
    }
}
/// # Safety
/// Buffer and host point to native editor storage.
pub unsafe extern "C" fn reovim_redraw_buf_status_later(
    buffer: *mut c_void,
    host: *const ScreenHost,
) {
    unsafe {
        let h = &*host;
        let w = &*h.windows();
        let mut window = first(h);
        while !window.is_null() {
            if load::<*mut c_void>(window, crate::value::window::WIN_BUFFER) == buffer
                && (load::<i32>(window, crate::value::window::WIN_STATUS_HEIGHT) != 0
                    || (window == *w.current_win()
                        && crate::value::window::reovim_global_stl_height(h.windows()) != 0)
                    || load::<i32>(window, crate::value::window::WIN_BAR_HEIGHT) != 0)
            {
                *field::<bool>(window, crate::value::window::WIN_REDR_STATUS) = true;
                must_redraw(h, 10);
            }
            window = load(window, crate::value::window::WIN_NEXT);
        }
    }
}
/// # Safety
/// Host points to native windows and statusline configuration.
pub unsafe extern "C" fn reovim_status_redraw_all(host: *const ScreenHost) {
    unsafe {
        let h = &*host;
        let w = &*h.windows();
        let global = crate::value::window::reovim_global_stl_height(h.windows()) != 0;
        let mut window = first(h);
        while !window.is_null() {
            if (!global && load::<i32>(window, crate::value::window::WIN_STATUS_HEIGHT) != 0)
                || window == *w.current_win()
                || load::<i32>(window, crate::value::window::WIN_BAR_HEIGHT) != 0
            {
                *field::<bool>(window, crate::value::window::WIN_REDR_STATUS) = true;
                schedule(h, window, 10);
            }
            window = load(window, crate::value::window::WIN_NEXT);
        }
    }
}
/// Redraws statuslines only for windows displaying `buffer`, mirroring
/// `nvim__redraw({ buf = buffer, statusline = true })` without dirtying `curwin`'s
/// `redraw_cmdline` or `must_redraw` when `curwin` is a floating window.
///
/// # Safety
/// `buffer` and `host` must point to live native editor structures on the main thread.
#[cfg_attr(any(not(feature = "steel"), test), allow(dead_code))]
pub unsafe fn redraw_buf_statuslines_now(buffer: *mut c_void, host: *const ScreenHost) -> bool {
    // SAFETY: Caller guarantees `host` and its window list are valid on the main thread.
    unsafe {
        let h = &*host;
        let mut redrawn = false;
        let mut window = first(h);
        while !window.is_null() {
            if load::<*mut c_void>(window, crate::value::window::WIN_BUFFER) == buffer {
                crate::highlight::core::abi::reovim_hlcore_win_check_ns_hl(
                    window,
                    (*h.highlights()).core(),
                );
                crate::statusline::reovim_win_redr_status(window, h.status());
                crate::highlight::core::abi::reovim_hlcore_win_check_ns_hl(
                    ptr::null_mut(),
                    (*h.highlights()).core(),
                );
                redrawn = true;
            }
            window = load(window, crate::value::window::WIN_NEXT);
        }
        redrawn
    }
}

/// # Safety
/// Buffer and host point to native editor windows and redraw flags.
pub unsafe extern "C" fn reovim_status_redraw_buf(buffer: *mut c_void, host: *const ScreenHost) {
    unsafe {
        let h = &*host;
        let w = &*h.windows();
        let global = crate::value::window::reovim_global_stl_height(h.windows()) != 0;
        let mut window = first(h);
        while !window.is_null() {
            if load::<*mut c_void>(window, crate::value::window::WIN_BUFFER) == buffer
                && ((!global && load::<i32>(window, crate::value::window::WIN_STATUS_HEIGHT) != 0)
                    || (global && window == *w.current_win())
                    || load::<i32>(window, crate::value::window::WIN_BAR_HEIGHT) != 0)
            {
                *field::<bool>(window, crate::value::window::WIN_REDR_STATUS) = true;
                schedule(h, window, 10);
            }
            window = load(window, crate::value::window::WIN_NEXT);
        }
        let current = *w.current_win();
        if *h.ruler() != 0
            && load::<i32>(current, crate::value::window::WIN_STATUS_HEIGHT) == 0
            && !load::<bool>(current, crate::value::window::WIN_REDR_STATUS)
        {
            *h.redraw_cmdline() = true;
            schedule(h, current, 10);
        }
    }
}
/// # Safety
/// Host points to native windows and title/tabline redraw flags.
pub unsafe extern "C" fn reovim_redraw_statuslines(host: *const ScreenHost) {
    unsafe {
        let h = &*host;
        if reovim_redrawing(h.lazyredraw(), h.do_redraw(), h) {
            reovim_state::DEFERRED_MACRO_REDRAWSTATUS
                .store(false, core::sync::atomic::Ordering::Relaxed);
        }
        let mut window = first(h);
        while !window.is_null() {
            if load::<bool>(window, crate::value::window::WIN_REDR_STATUS) {
                crate::highlight::core::abi::reovim_hlcore_win_check_ns_hl(
                    window,
                    (*h.highlights()).core(),
                );
                crate::statusline::reovim_win_redr_winbar(window, h.status());
                crate::statusline::reovim_win_redr_status(window, h.status());
            }
            window = load(window, crate::value::window::WIN_NEXT);
        }
        crate::highlight::core::abi::reovim_hlcore_win_check_ns_hl(
            ptr::null_mut(),
            (*h.highlights()).core(),
        );
        if *h.redraw_tabline() {
            crate::statusline::reovim_draw_tabline(h.status());
        }
        if *NEED_TITLE {
            crate::value::window::reovim_maketitle(h.windows());
        }
    }
}
unsafe fn last_status(_h: &ScreenHost, mut frame: *mut c_void) {
    unsafe {
        let kind = load::<u8>(frame, crate::value::window::FRAME_LAYOUT) as i32;
        if kind == FRAME_LEAF {
            let window = load::<*mut c_void>(frame, crate::value::window::FRAME_WIN);
            *field::<bool>(window, crate::value::window::WIN_REDR_STATUS) = true;
        } else if kind == FRAME_ROW {
            frame = load(frame, crate::value::window::FRAME_CHILD);
            while !frame.is_null() {
                last_status(_h, frame);
                frame = load(frame, crate::value::window::FRAME_NEXT);
            }
        } else {
            debug_assert_eq!(kind, FRAME_COL);
            frame = load(frame, crate::value::window::FRAME_CHILD);
            loop {
                let next = load::<*mut c_void>(frame, crate::value::window::FRAME_NEXT);
                if next.is_null() {
                    break;
                }
                frame = next;
            }
            last_status(_h, frame);
        }
    }
}
/// # Safety
/// Frame is a non-null native frame tree; host points to live editor state.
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
        let chars = load::<*const u8>(window, crate::screen::WIN_CONCEAL_CURSOR);
        if *chars == 0 {
            return false;
        }
        let mode =
            if crate::input::state::reovim_get_real_state(crate::input::buffer::buffer_hf::state())
                & 2
                != 0
            {
                b'v'
            } else if *h.state() & 0x10 != 0 {
                b'i'
            } else if *h.state() & 1 != 0 {
                b'n'
            } else if *h.state() & 8 != 0 {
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
pub unsafe extern "C" fn reovim_conceal_cursor_line(
    window: *const c_void,
    host: *const ScreenHost,
) -> bool {
    unsafe { conceal_cursor(&*host, window.cast_mut()) }
}
unsafe fn cursorline_standout(h: &ScreenHost, window: *mut c_void) -> bool {
    unsafe {
        let w = &*h.windows();
        let d = &*h.decorations();
        load::<i32>(window, crate::value::window::WIN_CURSORLINE) != 0
            || (window == *w.current_win()
                && load::<i64>(window, d.win_conceallevel()) > 0
                && !conceal_cursor(h, window))
    }
}
/// # Safety
/// Window and host point to native editor options and mode state.
pub unsafe extern "C" fn reovim_win_cursorline_standout(
    window: *const c_void,
    host: *const ScreenHost,
) -> bool {
    unsafe { cursorline_standout(&*host, window.cast_mut()) }
}
/// # Safety
/// Window and fold-info output reference live native editor storage.
pub unsafe extern "C" fn reovim_win_update_cursorline(
    window: *mut c_void,
    info: *mut FoldInfo,
    host: *const ScreenHost,
) {
    unsafe {
        let h = &*host;
        let w = &*h.windows();
        *field::<i32>(window, crate::screen::WIN_CURSORLINE_ROW) = if cursorline_standout(h, window)
        {
            load(window, w.win_cursor())
        } else {
            0
        };
        if load::<i32>(window, crate::value::window::WIN_CURSORLINE) != 0 {
            *info = fold_info_direct(window, load(window, w.win_cursor()));
            if (*info).level != 0 && (*info).lines > 0 {
                *field::<i32>(window, crate::screen::WIN_CURSORLINE_ROW) = (*info).line;
            }
        }
    }
}
/// # Safety
/// Host references the active native current window and cursor/conceal state.
pub unsafe extern "C" fn reovim_conceal_check_cursor_line(host: *const ScreenHost) {
    unsafe {
        let h = &*host;
        let w = &*h.windows();
        let d = &*h.decorations();
        let should = conceal_cursor(h, *w.current_win());
        if load::<i64>(*w.current_win(), d.win_conceallevel()) <= 0 || *CONCEAL_USED == should {
            return;
        }
        let window = *w.current_win();
        let line = load::<i32>(window, w.win_cursor());
        schedule_range(h, window, line, line);
        if crate::decoration::reovim_decor_conceal_line(
            *w.current_win(),
            load::<i32>(*w.current_win(), w.win_cursor()) - 1,
            true,
            h.decorations(),
        ) {
            h.changed_window(*w.current_win());
        }
        h.cursor_columns(*w.current_win(), true);
    }
}
/// # Safety
/// Window and host point to live native number/status column caches.
pub unsafe extern "C" fn reovim_number_width(window: *mut c_void, host: *const ScreenHost) -> i32 {
    unsafe {
        let h = &*host;
        let d = &*h.decorations();
        let mut line = if load::<i32>(window, crate::value::window::WIN_RELATIVENUMBER) != 0
            && load::<i32>(window, crate::value::window::WIN_NUMBER) == 0
        {
            load::<i32>(window, crate::value::window::WIN_VIEW_HEIGHT)
        } else {
            load::<i32>(
                load::<*mut c_void>(window, crate::value::window::WIN_BUFFER),
                crate::value::window::BUF_LINES,
            )
        };
        if line == load::<i32>(window, WIN_NRWIDTH_LINE_COUNT) {
            return load(window, crate::screen::WIN_NRWIDTH_WIDTH);
        }
        *field::<i32>(window, WIN_NRWIDTH_LINE_COUNT) = line;
        if *load::<*const u8>(window, crate::value::window::WIN_STATUSCOLUMN) != 0 {
            *field::<i32>(window, crate::screen::WIN_STATUSCOL_LINE_COUNT) = 0;
            let width = i32::from(
                load::<i32>(window, crate::value::window::WIN_NUMBER) != 0
                    || load::<i32>(window, crate::value::window::WIN_RELATIVENUMBER) != 0,
            ) * load::<i64>(window, WIN_NUMBER_WIDTH) as i32;
            *field::<i32>(window, crate::screen::WIN_NRWIDTH_WIDTH) = width;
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
        width = width.max(load::<i64>(window, WIN_NUMBER_WIDTH) as i32 - 1);
        if width < 2
            && d.meta_total(load(window, crate::value::window::WIN_BUFFER), 3) != 0
            && load::<i32>(window, d.win_min_sign_width()) == -2
        {
            width = 2;
        }
        *field::<i32>(window, crate::screen::WIN_NRWIDTH_WIDTH) = width;
        width
    }
}
/// # Safety
/// Window and host reference native sign-width caches and decoration marktree.
pub unsafe extern "C" fn reovim_win_redraw_signcols(
    window: *mut c_void,
    host: *const ScreenHost,
) -> bool {
    unsafe {
        let h = &*host;
        let d = &*h.decorations();
        let buffer = load::<*mut c_void>(window, crate::value::window::WIN_BUFFER);
        if !load::<bool>(buffer, d.buf_sign_auto())
            && (*load::<*const u8>(window, crate::value::window::WIN_STATUSCOLUMN) != 0
                || (load::<i32>(window, WIN_MAX_SIGN_WIDTH) > 1
                    && load::<i32>(window, d.win_min_sign_width())
                        != load::<i32>(window, WIN_MAX_SIGN_WIDTH)))
        {
            *field::<bool>(buffer, d.buf_sign_auto()) = true;
            crate::decoration::reovim_buf_signcols_count_range(
                buffer,
                0,
                load::<i32>(buffer, crate::value::window::BUF_LINES) - 1,
                i32::MAX,
                0,
                h.decorations(),
            );
        }
        let maximum = field::<i32>(buffer, d.buf_sign_max());
        let counts = field::<i32>(buffer, d.buf_sign_count());
        while *maximum > 0 && *counts.add((*maximum - 1) as usize) == 0 {
            *maximum -= 1;
        }
        let mut width = load::<i32>(window, WIN_MAX_SIGN_WIDTH).min(*maximum);
        let rebuild = *maximum != load::<i32>(buffer, BUF_SIGN_LAST_MAX)
            && *load::<*const u8>(window, crate::value::window::WIN_STATUSCOLUMN) != 0;
        if rebuild {
            *field::<i32>(window, WIN_NRWIDTH_LINE_COUNT) = 0;
        } else if load::<i32>(window, d.win_min_sign_width()) == 0
            && load::<i32>(window, WIN_MAX_SIGN_WIDTH) == 1
        {
            width = i32::from(d.meta_total(buffer, 3) > 0);
        }
        let old = load::<i32>(window, WIN_SIGN_WIDTH);
        *field::<i32>(window, WIN_SIGN_WIDTH) = 0
            .max(load::<i32>(window, d.win_min_sign_width()))
            .max(width);
        load::<i32>(window, WIN_SIGN_WIDTH) != old || rebuild
    }
}
/// # Safety
/// Window and host point to native fold-column and minimum-width options.
pub unsafe extern "C" fn reovim_compute_foldcolumn(
    window: *mut c_void,
    col: i32,
    host: *const ScreenHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let w = &*h.windows();
        let fold = crate::value::window::reovim_win_fdccol_count(window, h.windows());
        let min = if window == *w.current_win() && *MIN_WIDTH == 0 {
            1
        } else {
            *MIN_WIDTH as i32
        };
        fold.min(load::<i32>(window, crate::value::window::WIN_VIEW_WIDTH) - (col + min))
    }
}
/// # Safety
/// Host references native title/icon flags and the pending title-update slot.
pub unsafe extern "C" fn reovim_redraw_custom_title_later(_h: *const ScreenHost) -> bool {
    unsafe {
        if (*ICON != 0 && *STATUS_SYNTAX & 1 != 0) || (*TITLE != 0 && *STATUS_SYNTAX & 2 != 0) {
            *NEED_TITLE = true;
            true
        } else {
            false
        }
    }
}
/// # Safety
/// Host references live command/ruler geometry and option state.
pub unsafe extern "C" fn reovim_comp_col(host: *const ScreenHost) {
    unsafe {
        let h = &*host;
        let status = crate::value::window::reovim_last_stl_height(false, h.windows()) > 0;
        *COMMAND_COLUMN = 0;
        *h.ruler_column() = 0;
        if *h.ruler() != 0 {
            *h.ruler_column() = (if *RULER_WIDTH != 0 { *RULER_WIDTH } else { 17 }) + 1;
            if !status {
                *COMMAND_COLUMN = *h.ruler_column();
            }
        }
        if *h.showcmd() != 0 && **h.showcmd_location() == b'l' {
            *COMMAND_COLUMN += 10;
            if *h.ruler() == 0 || status {
                *COMMAND_COLUMN += 1;
            }
        }
        *COMMAND_COLUMN = *h.columns() - *COMMAND_COLUMN;
        *h.ruler_column() = *h.columns() - *h.ruler_column();
        if *COMMAND_COLUMN <= 0 {
            *COMMAND_COLUMN = 1;
        }
        if *h.ruler_column() <= 0 {
            *h.ruler_column() = 1;
        }
        crate::value::expression::evaluator::vars::reovim_vars_set_number(
            ECHO_SPACE_INDEX,
            (*COMMAND_COLUMN - 1) as i64,
            (&raw const crate::value::expression::evaluator::vars::retired::reovim_var_runtime_host),
        );
    }
}

unsafe fn end_row(_h: &ScreenHost, win: *mut c_void) -> i32 {
    unsafe {
        load::<i32>(win, crate::value::window::WIN_ROW)
            + load::<i32>(win, crate::value::window::WIN_HEIGHT)
    }
}
unsafe fn end_col(_h: &ScreenHost, win: *mut c_void) -> i32 {
    unsafe {
        load::<i32>(win, crate::value::window::WIN_COL)
            + load::<i32>(win, crate::value::window::WIN_WIDTH)
    }
}
unsafe fn frame_window(_h: &ScreenHost, mut frame: *mut c_void) -> *mut c_void {
    unsafe {
        while load::<u8>(frame, crate::value::window::FRAME_LAYOUT) as i32 != FRAME_LEAF {
            frame = load(frame, crate::value::window::FRAME_CHILD);
        }
        load(frame, crate::value::window::FRAME_WIN)
    }
}
unsafe fn separator_connected(
    h: &ScreenHost,
    win: *mut c_void,
    corner: i32,
    horizontal: bool,
) -> bool {
    unsafe {
        let before = if horizontal {
            corner == 0 || corner == 2
        } else {
            corner == 0 || corner == 1
        };
        let separator = if horizontal {
            if corner == 0 || corner == 1 {
                load::<i32>(win, crate::value::window::WIN_ROW) - 1
            } else {
                end_row(h, win)
            }
        } else if corner == 0 || corner == 2 {
            load::<i32>(win, crate::value::window::WIN_COL) - 1
        } else {
            end_col(h, win)
        };
        let layout = if horizontal { FRAME_ROW } else { FRAME_COL };
        let sibling_offset = if before {
            crate::value::window::FRAME_PREV
        } else {
            crate::value::window::FRAME_NEXT
        };
        let mut frame = load::<*mut c_void>(win, crate::value::window::WIN_FRAME);
        loop {
            let parent = load::<*mut c_void>(frame, crate::value::window::FRAME_PARENT);
            if parent.is_null() {
                break;
            }
            let sibling = load::<*mut c_void>(frame, sibling_offset);
            if load::<u8>(parent, crate::value::window::FRAME_LAYOUT) as i32 == layout
                && !sibling.is_null()
            {
                frame = sibling;
                break;
            }
            frame = parent;
        }
        if load::<*mut c_void>(frame, crate::value::window::FRAME_PARENT).is_null() {
            return false;
        }
        while load::<u8>(frame, crate::value::window::FRAME_LAYOUT) as i32 != FRAME_LEAF {
            frame = load(frame, crate::value::window::FRAME_CHILD);
            let parent = load::<*mut c_void>(frame, crate::value::window::FRAME_PARENT);
            if load::<u8>(parent, crate::value::window::FRAME_LAYOUT) as i32 == layout && before {
                while !load::<*mut c_void>(frame, crate::value::window::FRAME_NEXT).is_null() {
                    frame = load(frame, crate::value::window::FRAME_NEXT);
                }
            } else {
                while !load::<*mut c_void>(frame, crate::value::window::FRAME_NEXT).is_null() {
                    let current = frame_window(h, frame);
                    let end = if horizontal {
                        load::<i32>(current, crate::value::window::WIN_ROW)
                            + load::<i32>(frame, crate::value::window::FRAME_HEIGHT)
                    } else {
                        load::<i32>(current, crate::value::window::WIN_COL)
                            + load::<i32>(frame, crate::value::window::FRAME_WIDTH)
                    };
                    if end >= separator {
                        break;
                    }
                    frame = load(frame, crate::value::window::FRAME_NEXT);
                }
            }
        }
        let target = load::<*mut c_void>(frame, crate::value::window::FRAME_WIN);
        if horizontal {
            separator == load::<i32>(target, crate::value::window::WIN_ROW) - 1
                || separator == end_row(h, target)
        } else {
            separator == load::<i32>(target, crate::value::window::WIN_COL) - 1
                || separator == end_col(h, target)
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
        load(win, WIN_SEPARATOR_CHARS[index])
    }
}
macro_rules! screen_export {
    ($name:ident, ($($arg:ident : $ty:ty),*) -> $ret:ty, $h:ident, $body:block) => {
        /// # Safety
        /// Host and window/frame/grid pointers obey the native redraw contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name($($arg: $ty,)* host: *const ScreenHost) -> $ret {
            unsafe { #[allow(unused_variables)] let $h = &*host; $body }
        }
    };
}
screen_export!(reovim_hsep_connected, (win: *mut c_void, corner: i32) -> bool, h, { separator_connected(h, win, corner, true) });
screen_export!(reovim_vsep_connected, (win: *mut c_void, corner: i32) -> bool, h, { separator_connected(h, win, corner, false) });
screen_export!(reovim_get_corner_sep_connector, (win: *mut c_void, corner: i32) -> u32, h, { corner_connector(h, win, corner) });
screen_export!(reovim_draw_vsep_win, (win: *mut c_void) -> (), h, {
    if load::<i32>(win, crate::value::window::WIN_VSEP) == 0 { return; }
    let mut row = load::<i32>(win, crate::value::window::WIN_ROW);
    while row < end_row(h, win) {
        crate::grid::controller::abi::reovim_grid_grid_line_start((h.default_view().cast_mut()).cast(), row, &raw const GH);
        crate::grid::controller::abi::reovim_grid_grid_line_put_schar(end_col(h, win), load(win, WIN_SEPARATOR_CHARS[0]), retired::reovim_screen_window_highlight(win, SEPARATOR_HL), &raw const GH);
        crate::grid::controller::abi::reovim_grid_grid_line_flush(&raw const GH); row += 1;
    }
});
screen_export!(reovim_draw_hsep_win, (win: *mut c_void) -> (), h, {
    if load::<i32>(win, crate::value::window::WIN_HSEP) == 0 { return; }
    crate::grid::controller::abi::reovim_grid_grid_line_start((h.default_view().cast_mut()).cast(), end_row(h, win), &raw const GH);
    crate::grid::controller::abi::reovim_grid_grid_line_fill(load(win, crate::value::window::WIN_COL), end_col(h, win), load(win, WIN_SEPARATOR_CHARS[1]), retired::reovim_screen_window_highlight(win, SEPARATOR_HL), &raw const GH);
    crate::grid::controller::abi::reovim_grid_grid_line_flush(&raw const GH);
});
screen_export!(reovim_draw_sep_connectors_win, (win: *mut c_void) -> (), h, {
    if crate::value::window::reovim_global_stl_height(h.windows()) == 0 || !(load::<i32>(win, crate::value::window::WIN_HSEP) == 1 || load::<i32>(win, crate::value::window::WIN_VSEP) == 1) { return; }
    let attr = retired::reovim_screen_window_highlight(win, SEPARATOR_HL);
    let bottom = load::<i32>(win, crate::value::window::WIN_HSEP) == 0;
    let right = load::<i32>(win, crate::value::window::WIN_VSEP) == 0;
    let mut edges = [false; 2];
    for (i, layout) in [FRAME_COL, FRAME_ROW].into_iter().enumerate() {
        let mut frame = load::<*mut c_void>(win, crate::value::window::WIN_FRAME);
        loop {
            let parent = load::<*mut c_void>(frame, crate::value::window::FRAME_PARENT);
            if parent.is_null() { break; }
            if load::<u8>(parent, crate::value::window::FRAME_LAYOUT) as i32 == layout && !load::<*mut c_void>(frame, crate::value::window::FRAME_PREV).is_null() { break; }
            frame = parent;
        }
        edges[i] = load::<*mut c_void>(frame, crate::value::window::FRAME_PARENT).is_null();
    }
    let corners = [!(edges[0] || edges[1]), !(edges[0] || right), !(bottom || edges[1]), !(bottom || right)];
    for (corner, draw) in corners.into_iter().enumerate() {
        if draw {
            let row = if corner < 2 { load::<i32>(win, crate::value::window::WIN_ROW) - 1 } else { end_row(h, win) };
            let col = if corner % 2 == 0 { load::<i32>(win, crate::value::window::WIN_COL) - 1 } else { end_col(h, win) };
            crate::grid::controller::abi::reovim_grid_grid_line_start((h.default_view().cast_mut()).cast(), row, &raw const GH);
            crate::grid::controller::abi::reovim_grid_grid_line_put_schar(col, corner_connector(h, win, corner as i32), attr, &raw const GH);
            crate::grid::controller::abi::reovim_grid_grid_line_flush(&raw const GH);
        }
    }
});
screen_export!(reovim_win_scroll_lines, (win: *mut c_void, row: i32, count: i32) -> (), h, {
    if !reovim_redrawing(h.lazyredraw(),h.do_redraw(),h) || count == 0 { return; }
    let mut col = 0; let mut row_offset = 0;
    let grid = crate::grid::controller::abi::reovim_grid_grid_adjust(field::<crate::grid::controller::View>(win, crate::value::window::WIN_GRIDVIEW), &mut row_offset, &mut col, &raw const GH);
    let width = ((*grid).cols - col).min(load(win, crate::value::window::WIN_VIEW_WIDTH));
    let height = ((*grid).rows - row_offset).min(load(win, crate::value::window::WIN_VIEW_HEIGHT));
    if row + count.wrapping_abs() >= height { return; }
    if count < 0 { crate::grid::controller::abi::reovim_grid_grid_del_lines(grid, row + row_offset, -count, height + row_offset, col, width, &raw const GH); }
    else { crate::grid::controller::abi::reovim_grid_grid_ins_lines(grid, row + row_offset, count, height + row_offset, col, width, &raw const GH); }
});
screen_export!(reovim_win_draw_end, (win: *mut c_void, cell: u32, margin: bool, start: i32, end: i32, highlight: i32) -> (), h, {
    debug_assert!((0..HIGHLIGHT_COUNT).contains(&highlight));
    let width = load::<i32>(win, crate::value::window::WIN_VIEW_WIDTH);
    let fold = reovim_compute_foldcolumn(win, 0, h);
    let signs = load::<i32>(win, WIN_SIGN_WIDTH);
    for row in start..end {
        crate::grid::controller::abi::reovim_grid_grid_line_start(field::<crate::grid::controller::View>(win, crate::value::window::WIN_GRIDVIEW), row, &raw const GH);
        let mut n = 0;
        if margin {
            if fold > 0 { n = crate::grid::controller::abi::reovim_grid_grid_line_fill(n, width.min(n + fold), SPACE, retired::reovim_screen_window_highlight(win, FOLD_HL), &raw const GH); }
            if signs > 0 { n = crate::grid::controller::abi::reovim_grid_grid_line_fill(n, width.min(n + signs * 2), SPACE, retired::reovim_screen_window_highlight(win, SIGN_HL), &raw const GH); }
            if (load::<i32>(win, crate::value::window::WIN_NUMBER) != 0 || load::<i32>(win, crate::value::window::WIN_RELATIVENUMBER) != 0) && !core::ffi::CStr::from_ptr((*h.compatibility()).cast()).to_bytes().contains(&b'n') {
                let number = reovim_number_width(win, h) + 1;
                n = crate::grid::controller::abi::reovim_grid_grid_line_fill(n, width.min(n + number), SPACE, retired::reovim_screen_window_highlight(win, NUMBER_HL), &raw const GH);
            }
        }
        let attr = retired::reovim_screen_window_highlight(win, highlight);
        if n < width { crate::grid::controller::abi::reovim_grid_grid_line_put_schar(n, cell, attr, &raw const GH); n += 1; }
        crate::grid::controller::abi::reovim_grid_grid_line_clear_end(n, width, crate::highlight::core::abi::reovim_hlcore_win_bg_attr(win, (*h.highlights()).core()), attr, &raw const GH);
        if load::<i32>(win, WIN_RIGHTLEFT) != 0 { crate::grid::controller::abi::reovim_grid_grid_line_mirror(width, &raw const GH); }
        crate::grid::controller::abi::reovim_grid_grid_line_flush(&raw const GH);
    }
});

unsafe fn end_search() {
    unsafe {
        if (*SEARCH_PROGRAM).is_null() {
            return;
        }
        crate::regex::boundaries::reovim_regex_free_program(
            (*SEARCH_PROGRAM).cast(),
            &raw const reovim_regex_boundary_host,
        );
        *SEARCH_PROGRAM = ptr::null_mut();
    }
}
unsafe fn recording_mode(h: &ScreenHost, highlight: i32) {
    unsafe {
        if crate::options::reovim_shortmess(b'q' as i32, (*h.messages()).options()) {
            return;
        }
        crate::message::reovim_msg_puts_hl(
            c"recording".as_ptr().cast(),
            highlight,
            false,
            h.messages(),
        );
        // snprintf's %c uses the low unsigned byte, including a NUL register.
        let text = [b' ', b'@', *RECORDING_REGISTER as u8, 0];
        crate::message::reovim_msg_puts_hl(text.as_ptr(), highlight, false, h.messages());
    }
}
unsafe fn clear_mode(h: &ScreenHost) {
    unsafe {
        let row = *h.message_row();
        let col = *h.message_col();
        crate::message::reovim_msg_ext_ui_flush(h.messages());
        reovim_msg_pos_mode(h);
        if *RECORDING_REGISTER != 0 {
            recording_mode(h, MODE_HIGHLIGHT);
        }
        crate::message::reovim_msg_clr_eos(h.messages());
        crate::message::reovim_msg_ext_flush_showmode(h.messages());
        *h.message_col() = col;
        *h.message_row() = row;
    }
}
screen_export!(reovim_end_search_hl, () -> (), h, { end_search(); });
screen_export!(reovim_start_search_hl, () -> (), h, {
    if *HIGHLIGHT_SEARCH == 0 || *NO_HIGHLIGHT_SEARCH { return; }
    end_search(); crate::search::patterns::reovim_last_pat_prog(SEARCH_MATCH.cast(), &raw const crate::search::patterns::retired::reovim_search_host);
    *SEARCH_TIMEOUT = crate::profile::reovim_profile_setlimit(*REDRAW_TIME, crate::os_time::reovim_os_hrtime);
});
screen_export!(reovim_recording_mode, (highlight: i32) -> (), h, { recording_mode(h, highlight); });
screen_export!(reovim_clearmode, () -> (), h, { clear_mode(h); });
screen_export!(reovim_skip_showmode, () -> bool, h, {
    if *GLOBAL_BUSY != 0 || *MESSAGE_SILENT != 0 || !reovim_redrawing(h.lazyredraw(),h.do_redraw(),h) || (crate::input::buffer::reovim_char_avail(crate::input::prompt::prompt_hf::buffers()) && !*KEY_TYPED) {
        *REDRAW_MODE = true; return true;
    }
    false
});
screen_export!(reovim_unshowmode, (force: bool) -> (), h, {
    if !reovim_redrawing(h.lazyredraw(),h.do_redraw(),h) || (!force && crate::input::buffer::reovim_char_avail(crate::input::prompt::prompt_hf::buffers()) && !*KEY_TYPED) { *h.redraw_cmdline() = true; }
    else { clear_mode(h); }
});
screen_export!(reovim_setcursor_mayforce, (win: *mut c_void, force: bool) -> (), h, {
    if force || reovim_redrawing(h.lazyredraw(),h.do_redraw(),h) {
        h.validate_cursor(win);
        let w = &*h.windows();
        let mut row = load::<i32>(win, crate::value::window::WIN_WROW);
        let mut col = load::<i32>(win, crate::value::window::WIN_WCOL);
        if load::<i32>(win, WIN_RIGHTLEFT) != 0 {
            let position = field::<i32>(win, w.win_cursor());
            let cursor = crate::storage::memline::reovim_ml_get_buf(load(win, crate::value::window::WIN_BUFFER), *position, (*(*h.status()).storage_buffer()).memline()).add(*position.add(1) as usize);
            let width = if crate::statusline::cluster_cells(cursor, &*h.status()) == 2 && crate::unicode::reovim_isprint(crate::utf8::reovim_utf_ptr2char(cursor), crate::value::expression::text::retired::reovim_text_host.chartab()) { 2 } else { 1 };
            col = load::<i32>(win, crate::value::window::WIN_VIEW_WIDTH) - load::<i32>(win, crate::value::window::WIN_WCOL) - width;
        }
        let grid = crate::grid::controller::abi::reovim_grid_grid_adjust(field::<crate::grid::controller::View>(win, crate::value::window::WIN_GRIDVIEW), &mut row, &mut col, &raw const GH);
        if !grid.is_null() { crate::ui::reovim_ui_grid_cursor_goto((*grid).handle, row, col, &raw const crate::ui::retired::reovim_ui_host); }
    }
});

unsafe fn allocate_default_grid(h: &ScreenHost) -> bool {
    unsafe {
        if *ALLOCATING_GRID {
            return false;
        }
        *ALLOCATING_GRID = true;
        let grid = h.default_grid();
        if (!(*grid).chars.is_null() && *h.rows() == (*grid).rows && *h.columns() == (*grid).cols)
            || *h.rows() == 0
            || *h.columns() == 0
        {
            *ALLOCATING_GRID = false;
            return false;
        }
        crate::grid::controller::abi::reovim_grid_grid_alloc(
            grid,
            *h.rows(),
            *h.columns(),
            true,
            true,
            &raw const GH,
        );
        crate::statusline::reovim_stl_clear_click_defs(
            (*h.tab_click_definitions()).cast(),
            *h.tab_click_count(),
            h.status(),
        );
        *h.tab_click_definitions() = crate::statusline::reovim_stl_alloc_click_defs(
            (*h.tab_click_definitions()).cast(),
            *h.columns(),
            h.tab_click_count(),
            h.status(),
        )
        .cast();
        (*grid).comp_height = *h.rows();
        (*grid).comp_width = *h.columns();
        (*grid).handle = 1;
        *ALLOCATING_GRID = false;
        true
    }
}
unsafe fn clear_screen(h: &ScreenHost) {
    unsafe {
        crate::message::reovim_msg_check_for_delay(false, h.messages());
        let grid = h.default_grid();
        if *STARTING == 2 || (*grid).chars.is_null() {
            return;
        }
        let mut row = 0;
        while row < (*grid).rows {
            crate::grid::controller::abi::reovim_grid_grid_clear_line(
                grid,
                *(*grid).line_offset.add(row as usize),
                (*grid).cols,
                true,
                &raw const GH,
            );
            row += 1;
        }
        retired::ui_call_grid_clear(1);
        crate::compositor::reovim_ui_comp_set_screen_valid(true, &raw const CH);
        *FAST_NAMESPACE = -1;
        *CLEAR_COMMANDLINE = false;
        *MODE_DISPLAYED = false;
        reovim_redraw_all_later(40, h);
        *CMDLINE_LAST_DRAWN = false;
        *h.redraw_cmdline() = true;
        *h.redraw_tabline().cast_mut() = true;
        *REDRAW_POPUP = true;
        crate::popupmenu::reovim_pum_invalidate();
        let mut win = first(h);
        while !win.is_null() {
            if load::<bool>(win, crate::value::window::WIN_FLOATING) {
                *field::<i32>(win, crate::value::window::WIN_REDRAW_TYPE) = 50;
            }
            win = load(win, crate::value::window::WIN_NEXT);
        }
        if *h.must_redraw() == 50 {
            *h.must_redraw() = 40;
        }
        crate::completion::reovim_compute_cmdrow((*h.messages()).options());
        *h.message_row() = *COMMAND_ROW;
        *h.message_col() = 0;
        crate::message::reovim_msg_reset_scroll(h.messages());
        *MESSAGE_DIDANY = false;
        *MESSAGE_DIDOUT = false;
        if retired::reovim_screen_message_highlight() > 0
            && crate::message::reovim_msg_use_grid(h.messages())
            && !(*h.message_grid()).chars.is_null()
        {
            crate::grid::controller::abi::reovim_grid_grid_invalidate(
                h.message_grid(),
                &raw const GH,
            );
            crate::message::reovim_msg_grid_validate(h.messages());
            *MESSAGE_GRID_INVALID = false;
            *CLEAR_COMMANDLINE = true;
        }
    }
}
screen_export!(reovim_default_grid_alloc, () -> bool, h, { allocate_default_grid(h) });
screen_export!(reovim_screenclear, () -> (), h, { clear_screen(h); });

pub(crate) unsafe fn clear() {
    unsafe { reovim_screenclear(&raw const crate::screen::retired::reovim_screen_host) }
}

screen_export!(reovim_screen_resize, (width: i32, height: i32) -> (), h, {
    if *h.updating_screen() || *RESIZING_SCREEN || reovim_cmdline_number_prompt((*h.messages()).command_mode(),h) { return; }
    if width < 0 || height < 0 { return; }
    if *h.state() == 0x2001 || *h.state() == 0x4000 { *h.state().cast_mut() = 0x4000; return; }
    *RESIZING_SCREEN = true;
    *h.rows().cast_mut() = height; *h.columns().cast_mut() = width;
    check_size(crate::value::window::reovim_min_rows_for_all_tabpages(h.windows()),MIN_COLUMNS,h);
    let w = &*h.windows();
    if !*crate::ui::retired::reovim_ui_host.extensions().add(4) {
        let max_height = *h.rows() - h.minimum_rows(*w.current_tab()) + 1;
        if *COMMAND_HEIGHT > 0 && *COMMAND_HEIGHT > max_height as i64 {
            *COMMAND_HEIGHT = max_height.max(1) as i64;
            *field::<i64>(*w.current_tab(), TAB_COMMAND_HEIGHT) = *COMMAND_HEIGHT;
        }
        let mut tab = *w.first_tab();
        while !tab.is_null() {
            if tab != *w.current_tab() {
                let max_height = *h.rows() - h.minimum_rows(tab) + 1;
                let used = field::<i64>(tab, TAB_COMMAND_HEIGHT);
                if *used > 0 && *used > max_height as i64 { *used = max_height.max(1) as i64; }
            }
            tab = load(tab, crate::value::window::TAB_NEXT);
        }
    }
    let height = *h.rows(); let width = *h.columns();
    *OPTION_LINES = *h.rows() as i64; *OPTION_COLUMNS = *h.columns() as i64;
    crate::ui::retired::ui_call_grid_resize(1, width as i64, height as i64);
    let mut retries = 0;
    *RESIZING_AUTOCMD = true;
    while allocate_default_grid(h) {
        crate::compositor::reovim_ui_comp_set_screen_valid(false, &raw const CH);
        if !(*h.message_grid()).chars.is_null() { *MESSAGE_GRID_INVALID = true; }
        *h.redrawing_disabled() += 1;
        crate::value::window::reovim_win_new_screensize(h.windows()); reovim_comp_col(h);
        *h.redrawing_disabled() -= 1;
        retries += 1;
        if retries > 3 { break; }
        crate::autocmd::dispatch::reovim_autocmd_apply(135, ptr::null_mut(), ptr::null_mut(), false, *w.current_buf(), &raw const reovim_autocmd_dispatch_host);
    }
    *RESIZING_AUTOCMD = false;
    reovim_redraw_all_later(50, h);
    if *h.state() != 0x3000 && *h.state() != 0x5000 { clear_screen(h); }
    if *STARTING != 2 {
        crate::value::window::reovim_maketitle(h.windows()); h.changed_above_cursor(); h.invalidate_bottom(*w.current_win());
        if *h.state() == 0x3000 || *h.state() == 0x5000 || *EXMODE || ((*h.state() & 8) != 0 && command_one_key(h)) {
            if (*h.state() & 8) != 0 { reovim_update_screen(h); }
            if !(*h.message_grid()).chars.is_null() { crate::message::reovim_msg_grid_validate(h.messages()); }
            crate::compositor::reovim_ui_comp_set_screen_valid(true, &raw const CH); crate::message::reovim_repeat_message(h.messages());
        } else {
            if load::<i32>(*w.current_win(), crate::value::window::WIN_SCROLLBIND) != 0 { crate::value::normal_mode::scrollbind::reovim_do_check_scrollbind(true, &raw const reovim_normal_mode_host); }
            if (*h.state() & 8) != 0 {
                *REDRAW_POPUP = false; reovim_update_screen(h); crate::completion::reovim_redrawcmdline((*h.messages()).options());
                if crate::popupmenu::reovim_pum_drawn() { crate::completion::reovim_cmdline_pum_display(false, (*h.messages()).options()); }
            } else {
                h.update_topline(*w.current_win());
                if crate::popupmenu::reovim_pum_drawn() { *REDRAW_POPUP = false; crate::input::complete::reovim_ins_compl_show_pum(&raw const crate::input::complete::retired::reovim_complete_host); }
                reovim_update_screen(h);
                if reovim_redrawing(h.lazyredraw(),h.do_redraw(),h) { reovim_setcursor(h); }
            }
        }
        crate::ui::reovim_ui_flush(&raw const crate::ui::retired::reovim_ui_host);
    }
    *RESIZING_SCREEN = false;
});

screen_export!(reovim_update_screen, () -> i32, h, {
    let w = &*h.windows();
    if *MAY_INTRO && !retired::may_show_intro() { schedule(h, *w.first_win(), 40); *MAY_INTRO = false; }
    let global_status = crate::value::window::reovim_global_stl_height(h.windows()) > 0;
    if *RESIZING_AUTOCMD || (*h.default_grid()).chars.is_null() { return 0; }
    if *NEED_DIFF_REDRAW { crate::upcalls_l4_display::reovim_upcall_l4d_diff_redraw(true); }
    if !reovim_redrawing(h.lazyredraw(),h.do_redraw(),h) || *h.updating_screen() || reovim_cmdline_number_prompt((*h.messages()).command_mode(),h) { return 0; }
    reovim_state::DEFERRED_MACRO_REDRAWSTATUS
        .store(false, core::sync::atomic::Ordering::Relaxed);
    let mut kind = *h.must_redraw();
    *h.must_redraw() = 0; *h.updating_screen().cast_mut() = true;
    *DISPLAY_TICK = (*DISPLAY_TICK).wrapping_add(1);
    if crate::grid::controller::abi::reovim_grid_schar_cache_clear_if_full(&raw const GH) { kind = kind.max(50); }
    if *MESSAGE_DID_SCROLL { *MESSAGE_DID_SCROLL = false; *MESSAGE_SCROLLED_FLUSH = 0; }
    if kind >= 50 || !(*h.default_grid()).valid { crate::compositor::reovim_ui_comp_set_screen_valid(false, &raw const CH); }
    if *MESSAGE_SCROLLED != 0 || *MESSAGE_GRID_INVALID {
        *CLEAR_COMMANDLINE = true;
        let valid = (*h.rows() - crate::message::reovim_msg_scrollsize(h.messages())).max(0);
        if !(*h.message_grid()).chars.is_null() {
            let mut i = 0;
            while i < crate::message::reovim_msg_scrollsize(h.messages()).min((*h.message_grid()).rows) {
                crate::grid::controller::abi::reovim_grid_grid_clear_line(h.message_grid(), *(*h.message_grid()).line_offset.add(i as usize), (*h.message_grid()).cols, (i as i64) < *COMMAND_HEIGHT, &raw const GH);
                i += 1;
            }
        }
        (*h.message_grid()).throttled = false;
        let mut invalidated = false;
        if kind == 40 && !*crate::ui::retired::reovim_ui_host.extensions().add(6) && *MESSAGE_SCROLLED != 0 {
            invalidated = crate::compositor::reovim_ui_comp_set_screen_valid(false, &raw const CH);
            let mut i = valid;
            while (i as i64) < *h.rows() as i64 - *COMMAND_HEIGHT {
                crate::grid::controller::abi::reovim_grid_grid_clear_line(h.default_grid(), *(*h.default_grid()).line_offset.add(i as usize), *h.columns(), false, &raw const GH); i += 1;
            }
            let mut win = first(h);
            while !win.is_null() {
                if !load::<bool>(win, crate::value::window::WIN_FLOATING) {
                    if end_row(h, win) > valid { let redraw = field::<i32>(win, crate::value::window::WIN_REDRAW_TYPE); *redraw = (*redraw).max(40); }
                    if !global_status && end_row(h, win) + load::<i32>(win, crate::value::window::WIN_STATUS_HEIGHT) > valid { *field::<bool>(win, crate::value::window::WIN_REDR_STATUS) = true; }
                }
                win = load(win, crate::value::window::WIN_NEXT);
            }
            if global_status && *h.rows() as i64 - *COMMAND_HEIGHT - 1 > valid as i64 { *field::<bool>(*w.current_win(), crate::value::window::WIN_REDR_STATUS) = true; }
        }
        crate::message::reovim_msg_grid_set_pos(*h.rows() - *COMMAND_HEIGHT as i32, false, h.messages());
        *MESSAGE_GRID_INVALID = false;
        if invalidated { crate::compositor::reovim_ui_comp_set_screen_valid(true, &raw const CH); }
        *MESSAGE_SCROLLED = 0; *MESSAGE_SCROLLED_FLUSH = 0; *MESSAGE_DISCOUNT = 0; *NEED_WAIT_RETURN = false;
    }
    crate::value::window::reovim_win_ui_flush(true, h.windows()); crate::completion::reovim_compute_cmdrow((*h.messages()).options());
    let mut highlights_changed = false;
    if *(*h.highlights()).need_changed() { crate::highlight_group::reovim_highlight_changed(h.highlights()); highlights_changed = true; }
    if kind == 50 {
        clear_screen(h); crate::completion::reovim_cmdline_screen_cleared((*h.messages()).options());
        if *crate::ui::retired::reovim_ui_host.extensions().add(4) { retired::ui_call_msg_clear(); }
        kind = 40; *h.must_redraw() = 0;
    } else if !(*h.default_grid()).valid { crate::grid::controller::abi::reovim_grid_grid_invalidate(h.default_grid(), &raw const GH); (*h.default_grid()).valid = true; }
    if kind == 40 && *CLEAR_COMMANDLINE && !*crate::ui::retired::reovim_ui_host.extensions().add(4) {
        crate::grid::controller::abi::reovim_grid_grid_clear((h.default_view().cast_mut()).cast(), *h.rows() - *COMMAND_HEIGHT as i32, *h.rows(), 0, *h.columns(), 0, &raw const GH);
    }
    crate::compositor::reovim_ui_comp_set_screen_valid(true, &raw const CH);
    crate::decoration::reovim_decor_providers_start(h.providers());
    if crate::highlight::core::abi::reovim_hlcore_win_check_ns_hl(ptr::null_mut(), (*h.highlights()).core()) { *h.redraw_cmdline() = true; *h.redraw_tabline().cast_mut() = true; }
    if *CLEAR_COMMANDLINE { crate::message::reovim_msg_check_for_delay(false, h.messages()); }
    if load::<i32>(*w.current_win(), crate::value::window::WIN_REDRAW_TYPE) < 40 {
        let win = *w.current_win();
        let width = if load::<i32>(win, crate::value::window::WIN_NUMBER) != 0 || load::<i32>(win, crate::value::window::WIN_RELATIVENUMBER) != 0 || *load::<*mut u8>(win, crate::value::window::WIN_STATUSCOLUMN) != 0 { reovim_number_width(win, h) } else { 0 };
        if load::<i32>(*w.current_win(), WIN_CURRENT_NRWIDTH) != width { *field::<i32>(*w.current_win(), crate::value::window::WIN_REDRAW_TYPE) = 40; }
    }
    if load::<i32>(*w.current_win(), crate::value::window::WIN_REDRAW_TYPE) == 20 { h.update_cursor_want(); }
    if *h.redraw_tabline() || kind >= 40 {
        crate::highlight::core::abi::reovim_hlcore_update_window_hl(*w.current_win(), kind >= 40, (*h.highlights()).core());
        let mut tab = *w.first_tab();
        while !tab.is_null() {
            if tab != *w.current_tab() { crate::highlight::core::abi::reovim_hlcore_update_window_hl(load(tab, crate::value::window::TAB_CURRENT), kind >= 40, (*h.highlights()).core()); }
            tab = load(tab, crate::value::window::TAB_NEXT);
        }
        crate::statusline::reovim_draw_tabline(h.status());
    }
    let mut win = first(h);
    while !win.is_null() {
        crate::highlight::core::abi::reovim_hlcore_update_window_hl(win, kind >= 40 || highlights_changed, (*h.highlights()).core());
        let buffer = load::<*mut c_void>(win, crate::value::window::WIN_BUFFER);
        if load::<bool>(buffer, BUFFER_MODIFIED) {
            if load::<u64>(buffer, BUFFER_SYNTAX_TICK) < *DISPLAY_TICK && crate::syntax::reovim_syntax_present(win, h.syntax()) {
                crate::syntax::reovim_syn_stack_apply_changes(buffer, h.syntax());
                *field::<u64>(buffer, BUFFER_SYNTAX_TICK) = *DISPLAY_TICK;
            }
            if load::<u64>(buffer, BUFFER_DECORATION_TICK) < *DISPLAY_TICK {
                crate::decoration::reovim_decor_providers_invoke_buf(buffer, h.providers());
                *field::<u64>(buffer, BUFFER_DECORATION_TICK) = *DISPLAY_TICK;
            }
        }
        win = load(win, crate::value::window::WIN_NEXT);
    }
    let mut did_one = false; *SEARCH_PROGRAM = ptr::null_mut();
    win = first(h);
    while !win.is_null() {
        let grid = field::<crate::compositor::Grid>(win, crate::value::window::WIN_GRID);
        if load::<i32>(win, crate::value::window::WIN_REDRAW_TYPE) == 50 && load::<bool>(win, crate::value::window::WIN_FLOATING) && !(*grid).chars.is_null() {
            crate::grid::controller::abi::reovim_grid_grid_invalidate(grid, &raw const GH); *field::<i32>(win, crate::value::window::WIN_REDRAW_TYPE) = 40;
        }
        crate::highlight::core::abi::reovim_hlcore_win_check_ns_hl(win, (*h.highlights()).core()); crate::grid::controller::abi::reovim_grid_win_grid_alloc(win, &raw const GH);
        if load::<bool>(win, crate::value::window::WIN_BORDER_REDRAW) || load::<i32>(win, crate::value::window::WIN_REDRAW_TYPE) >= 40 {
            crate::grid::controller::abi::reovim_grid_grid_draw_border(field(win, crate::value::window::WIN_GRID), field(win, crate::value::window::WIN_CONFIG), field(win, crate::value::window::WIN_BORDER_ADJ), load::<i64>(win, WIN_BLEND) as i32, load(win, WIN_NAMESPACE_ATTRS), &raw const GH);
        }
        if load::<i32>(win, crate::value::window::WIN_REDRAW_TYPE) != 0 {
            if !did_one { did_one = true; reovim_start_search_hl(h); }
            reovim_win_update(win, h);
        }
        if load::<bool>(win, crate::value::window::WIN_REDR_STATUS) { crate::statusline::reovim_win_redr_winbar(win, h.status()); crate::statusline::reovim_win_redr_status(win, h.status()); }
        win = load(win, crate::value::window::WIN_NEXT);
    }
    if did_one {
        win = first(h);
        while !win.is_null() { reovim_draw_sep_connectors_win(win, h); win = load(win, crate::value::window::WIN_NEXT); }
    }
    end_search();
    if crate::popupmenu::reovim_pum_drawn() && *MUST_REDRAW_POPUP { crate::highlight::core::abi::reovim_hlcore_win_check_ns_hl(*w.current_win(), (*h.highlights()).core()); crate::popupmenu::redraw_with_scratch(); }
    else if (*h.state() & 8) != 0 { crate::popupmenu::reovim_pum_check_clear(); }
    crate::highlight::core::abi::reovim_hlcore_win_check_ns_hl(ptr::null_mut(), (*h.highlights()).core());
    win = first(h);
    while !win.is_null() { *field::<bool>(load(win, crate::value::window::WIN_BUFFER), BUFFER_MODIFIED) = false; win = load(win, crate::value::window::WIN_NEXT); }
    *h.updating_screen().cast_mut() = false;
    if *NEED_TITLE { crate::value::window::reovim_maketitle(h.windows()); }
    if *CLEAR_COMMANDLINE || *h.redraw_cmdline() || *REDRAW_MODE { reovim_showmode(h); }
    if *MAY_INTRO { retired::intro_message(false); }
    crate::message::reovim_repeat_message(h.messages());
    crate::decoration::reovim_decor_providers_invoke_end(h.providers());
    if !*crate::ui::retired::reovim_ui_host.extensions().add(0) { *CMDLINE_LAST_DRAWN = false; }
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
    let w = &*h.windows();
    let state = crate::input::state::reovim_get_real_state(crate::input::buffer::buffer_hf::state());
    let win = *w.current_win();
    let position = load::<CursorPosition>(win, w.win_cursor());
    let empty = (*h.state() & 0x10) == 0 && *crate::storage::memline::reovim_ml_get_buf(load(win, crate::value::window::WIN_BUFFER), position.line, (*(*h.status()).storage_buffer()).memline()) == 0;
    w.validate_virtual_column(*w.current_win());
    let win = *w.current_win();
    let position = load::<CursorPosition>(win, w.win_cursor());
    let old = load::<CursorPosition>(win, WIN_STATUS_CURSOR);
    if force || position.line != old.line || position.column != old.column
        || load::<i32>(win, crate::value::window::WINDOW_VIRTUAL_COLUMN) != load::<i32>(win, WIN_STATUS_VIRTCOL)
        || position.additional != old.additional
        || load::<i32>(win, crate::value::window::WIN_TOPLINE) != load::<i32>(win, WIN_STATUS_TOPLINE)
        || load::<i32>(load(win, crate::value::window::WIN_BUFFER), crate::value::window::BUF_LINES) != load::<i32>(win, WIN_STATUS_LINE_COUNT)
        || load::<i32>(win, crate::value::window::WIN_TOPFILL) != load::<i32>(win, WIN_STATUS_TOPFILL)
        || i8::from(empty) != load::<i8>(win, WIN_STATUS_EMPTY)
        || *RECORDING_REGISTER != load::<i32>(win, WIN_STATUS_RECORDING)
        || state != load::<i32>(win, WIN_STATUS_STATE)
        || (*w.visual_active() && (*h.visual_mode() != load::<i32>(win, WIN_STATUS_VISUAL_MODE)
            || *VISUAL_POSITION != load::<CursorPosition>(win, WIN_STATUS_VISUAL_POSITION))) {
        if load::<i32>(*w.current_win(), crate::value::window::WIN_STATUS_HEIGHT) != 0 || crate::value::window::reovim_global_stl_height(h.windows()) != 0 {
            *field::<bool>(*w.current_win(), crate::value::window::WIN_REDR_STATUS) = true;
        } else { *h.redraw_cmdline() = true; }
        if **w.winbar() != 0 || *load::<*mut u8>(*w.current_win(), WIN_WINBAR) != 0 { *field::<bool>(*w.current_win(), crate::value::window::WIN_REDR_STATUS) = true; }
        reovim_redraw_custom_title_later(h);
    }
    // Reacquire curwin for each state update after callbacks, matching the native globals.
    *field::<CursorPosition>(*w.current_win(), WIN_STATUS_CURSOR) = load(*w.current_win(), w.win_cursor());
    *field::<i32>(*w.current_win(), WIN_STATUS_VIRTCOL) = load(*w.current_win(), crate::value::window::WINDOW_VIRTUAL_COLUMN);
    *field::<i8>(*w.current_win(), WIN_STATUS_EMPTY) = i8::from(empty);
    *field::<i32>(*w.current_win(), WIN_STATUS_TOPLINE) = load(*w.current_win(), crate::value::window::WIN_TOPLINE);
    *field::<i32>(*w.current_win(), WIN_STATUS_LINE_COUNT) = load(load(*w.current_win(), crate::value::window::WIN_BUFFER), crate::value::window::BUF_LINES);
    *field::<i32>(*w.current_win(), WIN_STATUS_TOPFILL) = load(*w.current_win(), crate::value::window::WIN_TOPFILL);
    *field::<i32>(*w.current_win(), WIN_STATUS_RECORDING) = *RECORDING_REGISTER;
    *field::<i32>(*w.current_win(), WIN_STATUS_STATE) = state;
    if *w.visual_active() {
        *field::<i32>(*w.current_win(), WIN_STATUS_VISUAL_MODE) = *h.visual_mode();
        *field::<CursorPosition>(*w.current_win(), WIN_STATUS_VISUAL_POSITION) = *VISUAL_POSITION;
    }
});

unsafe fn translated_mode_text(h: &ScreenHost, text: &core::ffi::CStr) {
    unsafe {
        crate::message::reovim_msg_puts_hl(
            text.as_ptr().cast(),
            MODE_HIGHLIGHT,
            false,
            h.messages(),
        );
    }
}
screen_export!(reovim_showmode, () -> i32, h, {
    let w = &*h.windows();
    let mut length = 0;
    crate::message::reovim_msg_ext_ui_flush(h.messages()); crate::message::reovim_msg_grid_validate(h.messages());
    let do_mode = *h.show_mode_option() != 0 && *MESSAGE_SILENT == 0
        && ((*h.state() & (0x80 | 0x10)) != 0 || *RESTART_EDIT != 0 || *w.visual_active());
    let can_show = *COMMAND_HEIGHT != 0 || *crate::ui::retired::reovim_ui_host.extensions().add(4);
    if (do_mode || *RECORDING_REGISTER != 0) && can_show {
        if reovim_skip_showmode(h) { return 0; }
        let saved_wait = *NEED_WAIT_RETURN;
        crate::message::reovim_msg_check_for_delay(false, h.messages());
        let mut need_clear = *CLEAR_COMMANDLINE;
        if *CLEAR_COMMANDLINE && *COMMAND_ROW < *h.rows() - 1 { crate::message::reovim_msg_clr_cmdline(h.messages()); }
        reovim_msg_pos_mode(h);
        let highlight = MODE_HIGHLIGHT;
        *MESSAGE_NO_MORE = true;
        let saved_lines = *LINES_LEFT; *LINES_LEFT = 0;
        if do_mode {
            crate::message::reovim_msg_puts_hl(c"--".as_ptr().cast(), highlight, false, h.messages());
            if !(*h.edit_submode()).is_null() && !crate::options::reovim_shortmess(b'c' as i32, (*h.messages()).options()) {
                length = if *crate::ui::retired::reovim_ui_host.extensions().add(4) { i32::MAX } else { (*h.rows() - *h.message_row()) * *h.columns() - 3 };
                if !(*EDIT_SUBMODE_EXTRA).is_null() { length -= crate::statusline::string_width(*EDIT_SUBMODE_EXTRA, &*h.status()); }
                if length > 0 {
                    if !(*EDIT_SUBMODE_PRE).is_null() { length -= crate::statusline::string_width(*EDIT_SUBMODE_PRE, &*h.status()); }
                    if length - crate::statusline::string_width(*h.edit_submode(), &*h.status()) > 0 {
                        if !(*EDIT_SUBMODE_PRE).is_null() { crate::message::reovim_msg_puts_hl(*EDIT_SUBMODE_PRE, highlight, false, h.messages()); }
                        crate::message::reovim_msg_puts_hl(*h.edit_submode(), highlight, false, h.messages());
                    }
                    if !(*EDIT_SUBMODE_EXTRA).is_null() {
                        crate::message::reovim_msg_puts_hl(c" ".as_ptr().cast(), highlight, false, h.messages());
                        let extra_highlight = if *EDIT_SUBMODE_HIGHLIGHT < HIGHLIGHT_COUNT { *EDIT_SUBMODE_HIGHLIGHT } else { highlight };
                        crate::message::reovim_msg_puts_hl(*EDIT_SUBMODE_EXTRA, extra_highlight, false, h.messages());
                    }
                }
            } else {
                if (*h.state() & 0x80) != 0 { translated_mode_text(h, c" TERMINAL"); }
                else if (*h.state() & 0x200) != 0 { translated_mode_text(h, c" VREPLACE"); }
                else if (*h.state() & 0x100) != 0 { translated_mode_text(h, c" REPLACE"); }
                else if (*h.state() & 0x10) != 0 {
                    if *REVERSE_INSERT != 0 { translated_mode_text(h, c" REVERSE"); }
                    translated_mode_text(h, c" INSERT");
                } else if matches!(*RESTART_EDIT, 73 | 105 | 97 | 65) {
                    if !load::<*mut c_void>(*w.current_buf(), crate::value::window::BUF_TERMINAL).is_null() { translated_mode_text(h, c" (terminal)"); }
                    else { translated_mode_text(h, c" (insert)"); }
                } else if *RESTART_EDIT == b'R' as i32 { translated_mode_text(h, c" (replace)"); }
                else if *RESTART_EDIT == b'V' as i32 { translated_mode_text(h, c" (vreplace)"); }
                if (*h.state() & 0x20) != 0 {
                    if load::<i32>(*w.current_win(), WIN_ARABIC) != 0 { translated_mode_text(h, c" Arabic"); }
                    else if crate::input::digraph::reovim_get_keymap_str(*w.current_win(), c" (%s)".as_ptr().cast_mut().cast(), NAME_BUFFER, NAME_BUFFER_SIZE) > 0 {
                        crate::message::reovim_msg_puts_hl(NAME_BUFFER, highlight, false, h.messages());
                    }
                }
                if (*h.state() & 0x10) != 0 && *PASTE != 0 { translated_mode_text(h, c" (paste)"); }
                if *w.visual_active() {
                    let selection = i32::from(*VISUAL_SELECT) * 4 + i32::from(*h.visual_mode() == 22) * 2 + i32::from(*h.visual_mode() == b'V' as i32);
                    let text = match selection { 0 => c" VISUAL", 1 => c" VISUAL LINE", 2 => c" VISUAL BLOCK", 4 => c" SELECT", 5 => c" SELECT LINE", _ => c" SELECT BLOCK" };
                    translated_mode_text(h, text);
                }
                crate::message::reovim_msg_puts_hl(c" --".as_ptr().cast(), highlight, false, h.messages());
            }
            need_clear = true;
        }
        if *RECORDING_REGISTER != 0 && (*h.edit_submode()).is_null() { recording_mode(h, highlight); need_clear = true; }
        *MODE_DISPLAYED = true;
        if need_clear || *CLEAR_COMMANDLINE || *REDRAW_MODE { crate::message::reovim_msg_clr_eos(h.messages()); }
        *MESSAGE_DIDOUT = false;
        length = *h.message_col(); *h.message_col() = 0;
        *MESSAGE_NO_MORE = false; *LINES_LEFT = saved_lines; *NEED_WAIT_RETURN = saved_wait;
    } else if *CLEAR_COMMANDLINE && *MESSAGE_SILENT == 0 { crate::message::reovim_msg_clr_cmdline(h.messages()); }
    else if *REDRAW_MODE { reovim_msg_pos_mode(h); crate::message::reovim_msg_clr_eos(h.messages()); }
    crate::message::reovim_msg_ext_flush_showmode(h.messages());
    if *w.visual_active() { crate::value::normal_mode::showcmd::reovim_clear_showcmd(&raw const reovim_normal_mode_host); }
    crate::statusline::reovim_redraw_ruler(h.status());
    *h.redraw_cmdline() = false; *REDRAW_MODE = false; *CLEAR_COMMANDLINE = false;
    length
});

pub use crate::value::abi_types::WindowLine;
/// # Safety
/// Window/buffer and output state reference live native redraw storage.
/// This is a region of win_update, not a separately counted original function.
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
        let number_width = if load::<i32>(win, crate::value::window::WIN_NUMBER) != 0
            || load::<i32>(win, crate::value::window::WIN_RELATIVENUMBER) != 0
            || *load::<*const u8>(win, crate::value::window::WIN_STATUSCOLUMN) != 0
        {
            reovim_number_width(win, host)
        } else {
            0
        };
        if load::<i32>(win, WIN_NUMBER_COLUMN_WIDTH) != number_width {
            *redraw_type = 40;
            h.changed_above_window(win);
            *field::<i32>(win, WIN_NUMBER_COLUMN_WIDTH) = number_width;
            return;
        }
        *modified_top = load(win, WIN_REDRAW_TOP);
        let bottom = load::<i32>(win, WIN_REDRAW_BOT);
        *modified_bottom = if bottom != 0 { bottom + 1 } else { 0 };
        if load::<bool>(buffer, BUFFER_MODIFIED) {
            let top = load::<i32>(buffer, BUFFER_MODIFIED_TOP);
            if *modified_top == 0 || *modified_top > top {
                *modified_top = top;
                if crate::syntax::reovim_syntax_present(win, h.syntax()) {
                    *modified_top =
                        (*modified_top - load::<i32>(buffer, BUFFER_SYNTAX_SYNC_LINEBREAKS)).max(1);
                }
            }
            let bottom = load::<i32>(buffer, BUFFER_MODIFIED_BOTTOM);
            if *modified_bottom == 0 || *modified_bottom < bottom {
                *modified_bottom = bottom;
            }
            let program = *SEARCH_PROGRAM;
            if !program.is_null()
                && crate::regex::boundaries::reovim_regex_multiline(
                    program.cast(),
                    &raw const reovim_regex_boundary_host,
                ) != 0
            {
                *top_to_modified = true;
            } else {
                let mut item = load::<*mut c_void>(win, WINDOW_MATCH_HEAD);
                while !item.is_null() {
                    let program = load::<*const c_void>(item, MATCH_PROGRAM);
                    if !program.is_null()
                        && crate::regex::boundaries::reovim_regex_multiline(
                            program.cast(),
                            &raw const reovim_regex_boundary_host,
                        ) != 0
                    {
                        *top_to_modified = true;
                        break;
                    }
                    item = load(item, MATCH_NEXT);
                }
            }
        }
        let cursor_line = *CURSOR_SEARCH_LINE;
        if cursor_line > 0 {
            if *modified_top == 0 || *modified_top > cursor_line {
                *modified_top = cursor_line;
            }
            if *modified_bottom == 0 || *modified_bottom < cursor_line + 1 {
                *modified_bottom = cursor_line + 1;
            }
        }
        if *modified_top != 0 && crate::decoration_lifecycle::reovim_win_lines_concealed(win) {
            let mut top = load::<i32>(win, crate::value::window::WIN_TOPLINE);
            let mut bottom = i32::MAX;
            let mut index = 0;
            while index < load::<i32>(win, crate::value::window::WIN_LINES_VALID) {
                let lines = load::<*const WindowLine>(win, crate::value::window::WIN_LINES);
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
        let top = load::<i32>(win, crate::value::window::WIN_TOPLINE);
        if *modified_top != 0 && *modified_top < top {
            if *modified_bottom > top {
                *modified_top = top;
            } else if crate::syntax::reovim_syntax_present(win, h.syntax()) {
                *top_end = 1;
            }
        }
    }
}

/// # Safety
/// Native redraw fields, line cache and buffer/window pointers remain live.
pub unsafe extern "C" fn reovim_win_update_top_rows(
    win: *mut c_void,
    buffer: *mut c_void,
    redraw_type: *mut i32,
    top_end: *mut i32,
    host: *const ScreenHost,
) -> i32 {
    unsafe {
        let h = &*host;
        *field::<i32>(win, WIN_REDRAW_TOP) = 0;
        *field::<i32>(win, WIN_REDRAW_BOT) = 0;
        *CURSOR_SEARCH_LINE = 0;
        if *redraw_type == 30 {
            let mut rows = 0;
            let mut index = 0;
            while index < load::<i32>(win, crate::value::window::WIN_LINES_VALID) {
                let lines = load::<*const WindowLine>(win, crate::value::window::WIN_LINES);
                rows += (*lines.add(index as usize)).rows as i32;
                if rows >= load::<i32>(win, WINDOW_UPDATE_ROWS) {
                    *top_end = rows;
                    break;
                }
                index += 1;
            }
            *redraw_type = if *top_end == 0 { 40 } else { 10 };
        }
        let mut top = load::<i32>(win, crate::value::window::WIN_TOPLINE);
        while top < load::<i32>(buffer, crate::value::window::BUF_LINES)
            && crate::decoration::reovim_decor_conceal_line(win, top - 1, false, h.decorations())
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

unsafe fn window_lines(_h: &ScreenHost, win: *mut c_void) -> *mut WindowLine {
    unsafe { load(win, crate::value::window::WIN_LINES) }
}
/// # Safety
/// Native line-cache allocation includes its sentinel entry and window redraw state stays live.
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
        let w = &*h.windows();
        if matches!(*redraw_type, 10 | 35 | 20 | 25)
            && !load::<bool>(win, crate::screen::WINDOW_BOTTOM_FILL)
            && !load::<bool>(win, WINDOW_OLD_BOTTOM_FILL)
        {
            if modified_top != 0
                && load::<i32>(win, crate::value::window::WIN_TOPLINE) == modified_top
                && (!(*window_lines(h, win)).valid || concealed_top == (*window_lines(h, win)).line)
            {
                // The unchanged topline begins a modification; later changed-line scrolling handles it.
            } else if (*window_lines(h, win)).valid
                && (concealed_top < (*window_lines(h, win)).line
                    || (concealed_top == (*window_lines(h, win)).line
                        && load::<i32>(win, crate::value::window::WIN_TOPFILL)
                            > load::<i32>(win, WINDOW_OLD_TOP_FILL)))
            {
                let distance = if crate::decoration_lifecycle::reovim_win_lines_concealed(win) {
                    let mut count = 0;
                    let mut line = load::<i32>(win, crate::value::window::WIN_TOPLINE);
                    while line < (*window_lines(h, win)).line {
                        count += i32::from(!crate::decoration::reovim_decor_conceal_line(
                            win,
                            line - 1,
                            false,
                            h.decorations(),
                        ));
                        if count >= load::<i32>(win, crate::value::window::WIN_VIEW_HEIGHT) - 2 {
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
                    (*window_lines(h, win)).line
                        - load::<i32>(win, crate::value::window::WIN_TOPLINE)
                };
                if distance < load::<i32>(win, crate::value::window::WIN_VIEW_HEIGHT) - 2 {
                    let mut rows = h.range_height(
                        win,
                        load(win, crate::value::window::WIN_TOPLINE),
                        (*window_lines(h, win)).line - 1,
                        load(win, crate::value::window::WIN_VIEW_HEIGHT),
                    );
                    if (*window_lines(h, win)).line
                        != load::<i32>(win, crate::value::window::WIN_TOPLINE)
                    {
                        rows += w.get_window_fill(win, (*window_lines(h, win)).line)
                            - load::<i32>(win, WINDOW_OLD_TOP_FILL);
                    }
                    if rows != 0
                        && rows < load::<i32>(win, crate::value::window::WIN_VIEW_HEIGHT) - 2
                    {
                        reovim_win_scroll_lines(win, 0, rows, host);
                        *bottom_scroll_start = 0;
                        if load::<i32>(win, crate::value::window::WIN_LINES_VALID) != 0 {
                            *top_end = rows;
                            *scrolled_down = true;
                            let valid = field::<i32>(win, crate::value::window::WIN_LINES_VALID);
                            *valid += distance;
                            if *valid > load::<i32>(win, crate::value::window::WIN_VIEW_HEIGHT) {
                                *valid = load(win, crate::value::window::WIN_VIEW_HEIGHT);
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
                while index < load::<i32>(win, crate::value::window::WIN_LINES_VALID) {
                    let line = *window_lines(h, win).add(index as usize);
                    if line.valid
                        && line.line == load::<i32>(win, crate::value::window::WIN_TOPLINE)
                    {
                        found = index;
                        break;
                    }
                    row += line.rows as i32;
                    index += 1;
                }
                if found == -1 {
                    *middle_start = 0;
                } else {
                    if (*window_lines(h, win)).line
                        == load::<i32>(win, crate::value::window::WIN_TOPLINE)
                    {
                        row += load::<i32>(win, WINDOW_OLD_TOP_FILL);
                    } else {
                        row += w.get_window_fill(win, load(win, crate::value::window::WIN_TOPLINE));
                    }
                    row -= load::<i32>(win, crate::value::window::WIN_TOPFILL);
                    if row > 0 {
                        reovim_win_scroll_lines(win, 0, -row, host);
                        *bottom_start =
                            load::<i32>(win, crate::value::window::WIN_VIEW_HEIGHT) - row;
                        *bottom_scroll_start = *bottom_start;
                    }
                    if (row == 0 || *bottom_start < 999)
                        && load::<i32>(win, crate::value::window::WIN_LINES_VALID) != 0
                    {
                        *bottom_start = 0;
                        let mut destination = 0;
                        loop {
                            let lines = window_lines(h, win);
                            *lines.add(destination as usize) = *lines.add(found as usize);
                            if row > 0
                                && *bottom_start + row + (*lines.add(found as usize)).rows as i32
                                    > load::<i32>(win, crate::value::window::WIN_VIEW_HEIGHT)
                            {
                                *field::<i32>(win, crate::value::window::WIN_LINES_VALID) =
                                    destination + 1;
                                break;
                            }
                            *bottom_start += (*lines.add(destination as usize)).rows as i32;
                            destination += 1;
                            found += 1;
                            if found >= load::<i32>(win, crate::value::window::WIN_LINES_VALID) {
                                *field::<i32>(win, crate::value::window::WIN_LINES_VALID) =
                                    destination;
                                break;
                            }
                        }
                        if h.may_fill(win) && *bottom_start > 0 {
                            let rows = h
                                .topline_height(win, load(win, crate::value::window::WIN_TOPLINE))
                                as u16;
                            (*window_lines(h, win)).rows = rows;
                        }
                    }
                }
            }
            if *middle_start == 0 {
                *middle_end = load(win, crate::value::window::WIN_VIEW_HEIGHT);
            }
        } else {
            *middle_start = 0;
            *middle_end = load(win, crate::value::window::WIN_VIEW_HEIGHT);
        }
        if *redraw_type == 35 {
            *middle_start = 0;
            *middle_end = load(win, crate::value::window::WIN_VIEW_HEIGHT);
            *redraw_type = 40;
        }
    }
}

/// # Safety
/// Window line-cache and Visual globals remain live and callbacks follow native column contracts.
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
        let w = &*h.windows();
        let offsets = OLD_VISUAL_FIELDS;
        let visual = w.visual();
        let old_cursor = load::<i32>(win, offsets[1]);
        if (*w.visual_active()
            && buffer == load::<*mut c_void>(*w.current_win(), crate::value::window::WIN_BUFFER))
            || (old_cursor != 0 && redraw_type != 40)
        {
            let mut from;
            let mut to;
            if *w.visual_active() {
                let current_line = *field::<i32>(*w.current_win(), w.win_cursor());
                let old_visual_line = load::<i32>(win, offsets[2]);
                if *h.visual_mode() != load::<u8>(win, offsets[0]) as i32 || redraw_type == 25 {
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
                if *h.visual_mode() == 22 {
                    let mut first_column = 0;
                    let mut last_column = 0;
                    let saved_flags = load::<u32>(*w.current_win(), WINDOW_VIRTUALEDIT);
                    if load::<i32>(*w.current_win(), WINDOW_LINEBREAK) != 0 {
                        *field::<u32>(*w.current_win(), WINDOW_VIRTUALEDIT) = VIRTUALEDIT_ALL;
                    }
                    h.block_columns(
                        win,
                        visual,
                        field(*w.current_win(), w.win_cursor()),
                        &mut first_column,
                        &mut last_column,
                    );
                    last_column += 1;
                    *field::<u32>(*w.current_win(), WINDOW_VIRTUALEDIT) = saved_flags;
                    if load::<i32>(*w.current_win(), crate::value::window::WIN_CURSWANT) == i32::MAX
                    {
                        if crate::options::lifecycle::reovim_get_ve_flags(*w.current_win())
                            & VIRTUALEDIT_BLOCK
                            != 0
                        {
                            let cursor_above =
                                *field::<i32>(*w.current_win(), w.win_cursor()) < (*visual).line;
                            last_column = 0;
                            let mut position = crate::value::mbyte::Position {
                                line: *field::<i32>(*w.current_win(), w.win_cursor()),
                                col: 0,
                                extra: 0,
                            };
                            while if cursor_above {
                                position.line <= (*visual).line
                            } else {
                                position.line >= (*visual).line
                            } {
                                position.col =
                                    crate::value::window::eval_retired::reovim_buffer_get_line_len(
                                        load(win, crate::value::window::WIN_BUFFER),
                                        position.line,
                                    );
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
            from = from.max(load::<i32>(win, crate::value::window::WIN_TOPLINE));
            if load::<i32>(win, crate::value::window::WIN_VALID) & 32 != 0 {
                from = from.min(load::<i32>(win, crate::value::window::WIN_BOTLINE) - 1);
                to = to.min(load::<i32>(win, crate::value::window::WIN_BOTLINE) - 1);
            }
            if *middle_start > 0 {
                let mut line = load::<i32>(win, crate::value::window::WIN_TOPLINE);
                let mut index = 0;
                let mut row = 0;
                *middle_start = if scrolled_down { top_end } else { 0 };
                while line < from && index < load::<i32>(win, crate::value::window::WIN_LINES_VALID)
                {
                    let cached = *window_lines(h, win).add(index as usize);
                    if cached.valid {
                        *middle_start += cached.rows as i32;
                    } else if !scrolled_down {
                        row += cached.rows as i32;
                    }
                    index += 1;
                    if index < load::<i32>(win, crate::value::window::WIN_LINES_VALID)
                        && (*window_lines(h, win).add(index as usize)).valid
                    {
                        line = (*window_lines(h, win).add(index as usize)).line;
                    } else {
                        line += 1;
                    }
                }
                row += *middle_start;
                *middle_end = load(win, crate::value::window::WIN_VIEW_HEIGHT);
                while index < load::<i32>(win, crate::value::window::WIN_LINES_VALID) {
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
        if *w.visual_active()
            && buffer == load::<*mut c_void>(*w.current_win(), crate::value::window::WIN_BUFFER)
        {
            *field::<u8>(win, offsets[0]) = *h.visual_mode() as u8;
            *field::<i32>(win, offsets[1]) = *field::<i32>(*w.current_win(), w.win_cursor());
            *field::<i32>(win, offsets[2]) = (*visual).line;
            *field::<i32>(win, offsets[3]) = (*visual).col;
            *field::<i32>(win, offsets[4]) =
                load(*w.current_win(), crate::value::window::WIN_CURSWANT);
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
pub unsafe extern "C" fn reovim_win_update_prepare(
    win: *mut c_void,
    redraw_type: i32,
    host: *const ScreenHost,
) -> bool {
    unsafe {
        if redraw_type >= 40 {
            *field::<bool>(win, crate::value::window::WIN_REDR_STATUS) = true;
            *field::<i32>(win, crate::value::window::WIN_LINES_VALID) = 0;
        }
        if load::<i32>(win, crate::value::window::WIN_VIEW_HEIGHT) == 0 {
            reovim_draw_hsep_win(win, host);
            *field::<i32>(win, crate::value::window::WIN_REDRAW_TYPE) = 0;
            return false;
        }
        if load::<i32>(win, crate::value::window::WIN_VIEW_WIDTH) == 0 {
            reovim_draw_vsep_win(win, host);
            *field::<i32>(win, crate::value::window::WIN_REDRAW_TYPE) = 0;
            return false;
        }
        true
    }
}

/// # Safety
/// Pointer arguments must reference live native storage matching this ABI,
/// with writable output capacity and the native callback contracts preserved.
pub unsafe extern "C" fn reovim_win_update_skip_column(win: *mut c_void, host: *const ScreenHost) {
    unsafe {
        let h = &*host;
        let _w = &*h.windows();
        let skip = load::<i32>(win, crate::value::window::WIN_SKIPCOL);
        if skip > 0 {
            let offset = crate::cursor::viewport::reovim_win_col_off(
                win,
                (&raw const crate::cursor::viewport::retired::reovim_viewport_host),
            );
            let width_first = load::<i32>(win, crate::value::window::WIN_VIEW_WIDTH) - offset;
            if width_first > 0 {
                let width_next = width_first
                    + crate::cursor::viewport::reovim_win_col_off2(
                        win,
                        (&raw const crate::cursor::viewport::retired::reovim_viewport_host),
                    );
                *field::<i32>(win, crate::value::window::WIN_SKIPCOL) =
                    align_skip_column(skip, width_first, width_next);
            }
        }
    }
}

/// # Safety
/// Pointer arguments must reference live native storage matching this ABI,
/// with writable output capacity and the native callback contracts preserved.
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
        let w = &*h.windows();
        let cursor_line = load::<i32>(win, w.win_cursor());
        let mut old_cursor_height = 0;
        let mut old_rows = 0;
        let mut source = index;
        while source < load::<i32>(win, crate::value::window::WIN_LINES_VALID) {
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
                while source < load::<i32>(win, crate::value::window::WIN_LINES_VALID)
                    && !(*window_lines(h, win).add(source as usize)).valid
                {
                    old_rows += i32::from((*window_lines(h, win).add(source as usize)).rows);
                    source += 1;
                }
                break;
            }
            source += 1;
        }
        if source >= load::<i32>(win, crate::value::window::WIN_LINES_VALID) {
            *bottom_start = 0;
            *bottom_scroll_start = 0;
            return;
        }
        let mut new_rows = 0;
        let mut destination = index;
        let mut current_line = line;
        while current_line < *modified_bottom {
            if *h.dollar_column() >= 0
                && win == *w.current_win()
                && old_cursor_height > 0
                && current_line == load::<i32>(win, w.win_cursor())
            {
                new_rows += old_cursor_height;
                destination += 1;
            } else {
                let count = h.corrected_line_height(win, current_line, &mut current_line);
                new_rows += count;
                destination += i32::from(count > 0);
            }
            if new_rows > load::<i32>(win, crate::value::window::WIN_VIEW_HEIGHT) - row - 2 {
                new_rows = 9999;
                break;
            }
            current_line += 1;
        }
        let extra_rows = new_rows - old_rows;
        if extra_rows < 0 {
            if row - extra_rows >= load::<i32>(win, crate::value::window::WIN_VIEW_HEIGHT) - 2 {
                *modified_bottom = i32::MAX;
            } else {
                reovim_win_scroll_lines(win, row, extra_rows, host);
                *bottom_start =
                    load::<i32>(win, crate::value::window::WIN_VIEW_HEIGHT) + extra_rows;
                *bottom_scroll_start = *bottom_start;
            }
        } else if extra_rows > 0 {
            if row + extra_rows >= load::<i32>(win, crate::value::window::WIN_VIEW_HEIGHT) - 2 {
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
                    if source >= load::<i32>(win, crate::value::window::WIN_LINES_VALID) {
                        *field::<i32>(win, crate::value::window::WIN_LINES_VALID) = destination;
                        break;
                    }
                    let cached = *window_lines(h, win).add(source as usize);
                    *window_lines(h, win).add(destination as usize) = cached;
                    if end_row + i32::from(cached.rows)
                        > load::<i32>(win, crate::value::window::WIN_VIEW_HEIGHT)
                    {
                        *field::<i32>(win, crate::value::window::WIN_LINES_VALID) = destination + 1;
                        break;
                    }
                    end_row += i32::from(cached.rows);
                    destination += 1;
                    source += 1;
                }
                *bottom_start = (*bottom_start).min(end_row);
            } else {
                let shift = destination - source;
                let valid = (load::<i32>(win, crate::value::window::WIN_LINES_VALID) + shift)
                    .min(load(win, crate::value::window::WIN_VIEW_HEIGHT));
                *field::<i32>(win, crate::value::window::WIN_LINES_VALID) = valid;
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
        *field::<bool>(win, WINDOW_REDRAW_STATUSCOLUMN) = false;
        state.index = 0;
        state.row = 0;
        state.line = load(win, crate::value::window::WIN_TOPLINE);
        *field::<i32>(win, crate::value::window::WIN_LINES_VALID) = 0;
        *field::<i32>(win, crate::value::window::WIN_VALID) &= !2;
        crate::decoration::reovim_decor_redraw_reset(win, DECORATION_STATE, h.decorations());
        crate::decoration::reovim_decor_providers_invoke_win(win, h.providers());
    }
}
/// RS-164: window-constant decoration facts for one `win_update`, so each drawn row skips
/// the virt_lines, sign and conceal_lines queries the buffer has no marks for. A kind that
/// has no marks when the update starts stays absent while rows draw, unless drawing a row can
/// run code that adds marks: an `on_line`/`on_range` provider, 'statuscolumn',
/// 'foldmethod=expr' or a closed fold's 'foldtext'. The plan stays off for those.
#[derive(Clone, Copy)]
pub(crate) struct RenderPlan {
    win: *mut c_void,
    pub(crate) virt_lines: bool,
    pub(crate) signs: bool,
    pub(crate) conceal_lines: bool,
}

static mut RENDER_PLAN: RenderPlan = RenderPlan::ANY;

impl RenderPlan {
    const ANY: Self = Self {
        win: ptr::null_mut(),
        virt_lines: true,
        signs: true,
        conceal_lines: true,
    };

    /// The kinds that may have marks in `win`'s buffer; all of them outside a planned update.
    pub(crate) unsafe fn of(win: *mut c_void) -> Self {
        // SAFETY: main-thread-only static, read by value.
        let plan = unsafe { (&raw const RENDER_PLAN).read() };
        if plan.win == win && !win.is_null() {
            plan
        } else {
            Self::ANY
        }
    }

    unsafe fn begin(win: *mut c_void, buffer: *mut c_void) {
        unsafe {
            let plan = if crate::decoration::has_active_line_or_range_provider()
                || *load::<*const u8>(win, crate::value::window::WIN_STATUSCOLUMN) != 0
                || crate::fold::reovim_fold_method_expr(win, &raw const reovim_fold_host)
            {
                Self::ANY
            } else {
                let meta = |kind| crate::decoration_retired::meta_total(buffer, kind) > 0;
                Self {
                    win,
                    virt_lines: meta(1),
                    signs: meta(2) || meta(3),
                    conceal_lines: meta(4)
                        || crate::decoration_provider::has_native_on_conceal_line(),
                }
            };
            (&raw mut RENDER_PLAN).write(plan);
        }
    }

    pub(crate) unsafe fn end() {
        // SAFETY: main-thread-only static.
        unsafe { (&raw mut RENDER_PLAN).write(Self::ANY) }
    }
}
/// # Safety
/// Pointer arguments must reference live native storage matching this ABI,
/// with writable output capacity and the native callback contracts preserved.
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
        let w = &*h.windows();
        // This state is caller-local; callbacks cannot alias it through native globals.
        let state = &mut *state;
        if restart {
            restart_statuscolumn(h, win, state);
        }
        loop {
            if state.row == load::<i32>(win, crate::value::window::WIN_VIEW_HEIGHT) {
                state.did_line = true;
                break;
            }
            if state.line > load::<i32>(buffer, crate::value::window::BUF_LINES) {
                state.eof = true;
                break;
            }
            state.start_row = state.row;
            let redraw = state.row < state.top_end
                || (state.row >= state.middle_start && state.row < state.middle_end)
                || state.top_to_modification
                || state.index >= load::<i32>(win, crate::value::window::WIN_LINES_VALID)
                || state.row + i32::from((*window_lines(h, win).add(state.index as usize)).rows)
                    > state.bottom_start
                || (state.modified_top != 0
                    && (state.line == state.modified_top
                        || (state.line >= state.modified_top
                            && (state.line < state.modified_bottom
                                || state.did_update == 3
                                || (state.did_update == 2
                                    && crate::syntax::reovim_syntax_present(win, h.syntax())
                                    && ((crate::fold::reovim_fold_method_syntax(
                                        win,
                                        &raw const reovim_fold_host,
                                    ) && crate::fold::reovim_fold_any(
                                        win,
                                        &raw const reovim_fold_host,
                                    ) != 0)
                                        || crate::syntax::reovim_syntax_check_changed(
                                            state.line,
                                            h.syntax(),
                                        )))
                                || (!load::<*mut c_void>(win, WINDOW_MATCH_HEAD).is_null()
                                    && load::<bool>(buffer, BUFFER_MODIFIED)
                                    && load::<i32>(buffer, crate::syntax::BUF_MOD_XLINES) != 0)))))
                || state.line == load::<i32>(win, crate::screen::WIN_CURSORLINE_ROW)
                || state.line == load::<i32>(win, WINDOW_LAST_CURSORLINE);
            if redraw {
                if state.line == state.modified_top {
                    state.top_to_modification = false;
                }
                let fold = if load::<i32>(win, crate::value::window::WIN_CURSORLINE) != 0
                    && state.line == load::<i32>(win, w.win_cursor())
                {
                    *cursor_fold
                } else {
                    fold_info_direct(win, state.line)
                };
                if fold.lines > 0 {
                    // 'foldtext' runs code that may add marks.
                    RenderPlan::end();
                }
                let plan = RenderPlan::of(win);
                let concealed = plan.conceal_lines
                    && crate::decoration::reovim_decor_conceal_line(
                        win,
                        state.line - 1,
                        false,
                        h.decorations(),
                    );
                if concealed && h.fill_lines(win, state.line) == 0 {
                    let count = if fold.lines != 0 { fold.lines } else { 1 };
                    if state.line == state.modified_top && state.line < state.modified_bottom {
                        state.modified_top += count;
                    }
                    state.line += count;
                    *field::<i32>(spell, SPELL_CAPITAL_LINE) = 0;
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
                    && state.index < load::<i32>(win, crate::value::window::WIN_LINES_VALID)
                    && (*window_lines(h, win).add(state.index as usize)).valid
                    && (*window_lines(h, win).add(state.index as usize)).line == state.line
                    && state.line > load::<i32>(win, crate::value::window::WIN_TOPLINE)
                    && (*h.display_flags() & (DISPLAY_LASTLINE | DISPLAY_TRUNCATE)) == 0
                    && state.start_row
                        + i32::from((*window_lines(h, win).add(state.index as usize)).rows)
                        > load::<i32>(win, crate::value::window::WIN_VIEW_HEIGHT)
                    && h.fill_lines(win, state.line) == 0
                {
                    state.row = load::<i32>(win, crate::value::window::WIN_VIEW_HEIGHT) + 1;
                } else {
                    crate::matches::abi::reovim_match_prepare_search_hl(
                        win,
                        SEARCH_HIGHLIGHT,
                        state.line,
                    );
                    if state.syntax_last != 0
                        && state.syntax_last + 1 < state.line
                        && crate::syntax::reovim_syntax_present(win, h.syntax())
                    {
                        crate::syntax::reovim_syntax_end_parsing(
                            win,
                            state.syntax_last + 1,
                            h.syntax(),
                        );
                    }
                    let display_buffer_line = !concealed
                        && (fold.lines == 0
                            || *load::<*const u8>(win, crate::screen::WINDOW_FOLD_TEXT) == 0);
                    state.row = retired::reovim_screen_draw_line(
                        win,
                        state.line,
                        state.start_row,
                        load(win, crate::value::window::WIN_VIEW_HEIGHT),
                        0,
                        concealed,
                        spell,
                        fold,
                        display_buffer_line,
                    );
                    if display_buffer_line {
                        state.syntax_last = state.line;
                    } else {
                        *field::<i32>(spell, SPELL_CAPITAL_LINE) = 0;
                    }
                    let last_line = state.line + fold.lines - i32::from(fold.lines > 0);
                    let cached = window_lines(h, win).add(state.index as usize);
                    (*cached).folded = fold.lines > 0;
                    (*cached).fold_end = last_line;
                    (*cached).last_line = last_line;
                    state.did_update = if fold.lines > 0 { 3 } else { 2 };
                    let plan = RenderPlan::of(win);
                    let virtual_below = plan.virt_lines
                        && crate::decoration::reovim_decor_virt_lines(
                            win,
                            last_line,
                            last_line + 1,
                            ptr::null_mut(),
                            ptr::null_mut(),
                            true,
                            h.decorations(),
                        ) > 0;
                    while !virtual_below
                        && plan.conceal_lines
                        && (*window_lines(h, win).add(state.index as usize)).last_line
                            < load::<i32>(buffer, crate::value::window::BUF_LINES)
                        && crate::decoration::reovim_decor_conceal_line(
                            win,
                            (*window_lines(h, win).add(state.index as usize)).last_line,
                            false,
                            h.decorations(),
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
                    win == *w.current_win() && state.line == load::<i32>(win, w.win_cursor());
                if state.row > load::<i32>(win, crate::value::window::WIN_VIEW_HEIGHT) {
                    if *h.dollar_column() == -1 || !cursor_line {
                        let size = h.physical_lines(win, state.line) as u16;
                        (*window_lines(h, win).add(state.index as usize)).rows = size;
                    }
                    state.index += 1;
                    break;
                }
                if *h.dollar_column() == -1 || !cursor_line {
                    (*window_lines(h, win).add(state.index as usize)).rows =
                        (state.row - state.start_row) as u16;
                }
                state.line = (*window_lines(h, win).add(state.index as usize)).last_line + 1;
                state.index += 1;
            } else {
                if (load::<i32>(win, crate::value::window::WIN_NUMBER) != 0
                    && state.modified_top != 0
                    && state.line >= state.modified_bottom
                    && load::<bool>(buffer, BUFFER_MODIFIED)
                    && load::<i32>(buffer, crate::syntax::BUF_MOD_XLINES) != 0)
                    || (load::<i32>(win, crate::value::window::WIN_RELATIVENUMBER) != 0
                        && load::<i32>(win, WINDOW_LAST_NUMBER_CURSOR)
                            != load::<i32>(win, w.win_cursor()))
                {
                    let fold = if load::<i32>(win, crate::value::window::WIN_CURSORLINE) != 0
                        && state.line == load::<i32>(win, w.win_cursor())
                    {
                        *cursor_fold
                    } else {
                        fold_info_direct(win, state.line)
                    };
                    retired::reovim_screen_draw_line(
                        win,
                        state.line,
                        state.start_row,
                        load(win, crate::value::window::WIN_VIEW_HEIGHT),
                        i32::from((*window_lines(h, win).add(state.index as usize)).rows),
                        false,
                        spell,
                        fold,
                        true,
                    );
                }
                state.row += i32::from((*window_lines(h, win).add(state.index as usize)).rows);
                state.index += 1;
                if state.row > load::<i32>(win, crate::value::window::WIN_VIEW_HEIGHT) {
                    break;
                }
                state.line = (*window_lines(h, win).add((state.index - 1) as usize)).last_line + 1;
                state.did_update = 1;
                *field::<i32>(spell, SPELL_CAPITAL_LINE) = 0;
            }
            if load::<bool>(win, WINDOW_REDRAW_STATUSCOLUMN) {
                restart_statuscolumn(h, win, state);
                continue;
            }
            if state.line > load::<i32>(buffer, crate::value::window::BUF_LINES) {
                state.eof = true;
                break;
            }
        }
    }
}

/// # Safety
/// Pointer arguments must reference live native storage matching this ABI,
/// with writable output capacity and the native callback contracts preserved.
pub unsafe extern "C" fn reovim_win_update_bottom(
    win: *mut c_void,
    buffer: *mut c_void,
    state: *mut UpdateRows,
    old_bottom: *mut i32,
    host: *const ScreenHost,
) -> bool {
    unsafe {
        let h = &*host;
        let w = &*h.windows();
        let state = &mut *state;
        *field::<i32>(win, WINDOW_LAST_CURSORLINE) = load(win, crate::screen::WIN_CURSORLINE_ROW);
        *field::<i32>(win, WINDOW_LAST_NUMBER_CURSOR) =
            if load::<i32>(win, crate::value::window::WIN_RELATIVENUMBER) != 0 {
                load(win, w.win_cursor())
            } else {
                0
            };
        *field::<i32>(win, crate::value::window::WIN_LINES_VALID) =
            load::<i32>(win, crate::value::window::WIN_LINES_VALID).max(state.index);
        *field::<u64>(win, WINDOW_DISPLAY_TICK) = *DISPLAY_TICK;
        if state.syntax_last != 0 && crate::syntax::reovim_syntax_present(win, h.syntax()) {
            crate::syntax::reovim_syntax_end_parsing(win, state.syntax_last + 1, h.syntax());
        }
        *old_bottom = load(win, crate::value::window::WIN_BOTLINE);
        *field::<i32>(win, crate::value::window::WIN_EMPTY_ROWS) = 0;
        *field::<i32>(win, WINDOW_FILLER_ROWS) = 0;
        if !state.eof && !state.did_line {
            let attribute = crate::highlight::core::abi::reovim_hlcore_hl_combine_attr(
                crate::highlight::core::abi::reovim_hlcore_win_bg_attr(
                    win,
                    (*h.highlights()).core(),
                ),
                retired::reovim_screen_window_highlight(win, AT_HIGHLIGHT),
                (*h.highlights()).core(),
            );
            if state.line == load::<i32>(win, crate::value::window::WIN_TOPLINE) {
                *field::<i32>(win, crate::value::window::WIN_BOTLINE) = state.line + 1;
            } else if h.fill_lines(win, state.line)
                >= load::<i32>(win, crate::value::window::WIN_VIEW_HEIGHT) - state.start_row
            {
                *field::<i32>(win, crate::value::window::WIN_BOTLINE) = state.line;
                *field::<i32>(win, WINDOW_FILLER_ROWS) =
                    load::<i32>(win, crate::value::window::WIN_VIEW_HEIGHT) - state.start_row;
            } else if *h.display_flags() & DISPLAY_TRUNCATE != 0 {
                crate::grid::controller::abi::reovim_grid_grid_line_start(
                    field::<crate::grid::controller::View>(win, crate::value::window::WIN_GRIDVIEW),
                    load::<i32>(win, crate::value::window::WIN_VIEW_HEIGHT) - 1,
                    &raw const GH,
                );
                crate::grid::controller::abi::reovim_grid_grid_line_fill(
                    0,
                    load::<i32>(win, crate::value::window::WIN_VIEW_WIDTH).min(3),
                    load(win, WINDOW_LASTLINE_CHARACTER),
                    attribute,
                    &raw const GH,
                );
                crate::grid::controller::abi::reovim_grid_grid_line_fill(
                    3,
                    load(win, crate::value::window::WIN_VIEW_WIDTH),
                    SPACE,
                    attribute,
                    &raw const GH,
                );
                crate::grid::controller::abi::reovim_grid_grid_line_flush(&raw const GH);
                h.set_empty_rows(win, state.start_row);
                *field::<i32>(win, crate::value::window::WIN_BOTLINE) = state.line;
            } else if *h.display_flags() & DISPLAY_LASTLINE != 0 {
                crate::grid::controller::abi::reovim_grid_grid_line_start(
                    field::<crate::grid::controller::View>(win, crate::value::window::WIN_GRIDVIEW),
                    load::<i32>(win, crate::value::window::WIN_VIEW_HEIGHT) - 1,
                    &raw const GH,
                );
                let width = if crate::grid::controller::abi::reovim_grid_grid_line_getchar(
                    (load::<i32>(win, crate::value::window::WIN_VIEW_WIDTH) - 3).max(0),
                    ptr::null_mut(),
                    &raw const GH,
                ) as i32
                    == 0
                {
                    4
                } else {
                    3
                };
                crate::grid::controller::abi::reovim_grid_grid_line_fill(
                    (load::<i32>(win, crate::value::window::WIN_VIEW_WIDTH) - width).max(0),
                    load(win, crate::value::window::WIN_VIEW_WIDTH),
                    load(win, WINDOW_LASTLINE_CHARACTER),
                    attribute,
                    &raw const GH,
                );
                crate::grid::controller::abi::reovim_grid_grid_line_flush(&raw const GH);
                h.set_empty_rows(win, state.start_row);
                *field::<i32>(win, crate::value::window::WIN_BOTLINE) = state.line;
            } else {
                reovim_win_draw_end(
                    win,
                    load(win, WINDOW_LASTLINE_CHARACTER),
                    true,
                    state.start_row,
                    load(win, crate::value::window::WIN_VIEW_HEIGHT),
                    AT_HIGHLIGHT,
                    host,
                );
                h.set_empty_rows(win, state.start_row);
                *field::<i32>(win, crate::value::window::WIN_BOTLINE) = state.line;
            }
        } else {
            if state.eof {
                *field::<i32>(win, crate::value::window::WIN_BOTLINE) =
                    load::<i32>(buffer, crate::value::window::BUF_LINES) + 1;
                let fill = h.fill_lines(win, load(win, crate::value::window::WIN_BOTLINE));
                if fill > 0
                    && !load::<bool>(win, crate::screen::WINDOW_BOTTOM_FILL)
                    && state.row < load::<i32>(win, crate::value::window::WIN_VIEW_HEIGHT)
                {
                    let fold = FoldInfo {
                        line: 0,
                        level: 0,
                        low_level: 0,
                        lines: 0,
                    };
                    state.row = retired::reovim_screen_draw_line(
                        win,
                        load(win, crate::value::window::WIN_BOTLINE),
                        state.row,
                        load(win, crate::value::window::WIN_VIEW_HEIGHT),
                        0,
                        false,
                        ptr::null_mut(),
                        fold,
                        false,
                    );
                    if load::<bool>(win, WINDOW_REDRAW_STATUSCOLUMN) {
                        state.eof = false;
                        return true;
                    }
                }
            } else if *h.dollar_column() == -1 || win != *w.current_win() {
                *field::<i32>(win, crate::value::window::WIN_BOTLINE) = state.line;
            }
            let mut last_line = state.bottom_scroll_start;
            if state.middle_end >= state.row {
                last_line = last_line.min(state.middle_start);
            }
            if state.modified_bottom > load::<i32>(buffer, crate::value::window::BUF_LINES) {
                last_line = 0;
            }
            reovim_win_draw_end(
                win,
                load(win, crate::value::window::WIN_FILL_EOB),
                false,
                last_line.max(state.row),
                load(win, crate::value::window::WIN_VIEW_HEIGHT),
                EOB_HIGHLIGHT,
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
pub unsafe extern "C" fn reovim_win_update(win: *mut c_void, host: *const ScreenHost) {
    unsafe {
        let h = &*host;
        let w = &*h.windows();
        // GridView's first field is its ScreenGrid target.
        if load::<*mut crate::compositor::Grid>(win, crate::value::window::WIN_GRIDVIEW)
            == h.default_grid()
            && load::<i32>(win, crate::value::window::WIN_COL) >= *h.columns()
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
        let mut redraw_type = load::<i32>(win, crate::value::window::WIN_REDRAW_TYPE);
        if !reovim_win_update_prepare(win, redraw_type, host) {
            return;
        }
        let buffer = load::<*mut c_void>(win, crate::value::window::WIN_BUFFER);
        let saved_interrupt = *h.interrupted();
        *h.interrupted() = false;
        let mut timeout =
            crate::profile::reovim_profile_setlimit(*REDRAW_TIME, crate::os_time::reovim_os_hrtime);
        crate::syntax::reovim_syn_set_timeout(&mut timeout, h.syntax());
        (*WINDOW_EXTMARKS).size = 0;
        crate::decoration::reovim_decor_redraw_reset(win, DECORATION_STATE, h.decorations());
        crate::decoration::reovim_decor_providers_invoke_win(win, h.providers());
        RenderPlan::begin(win, buffer);
        let terminal = load::<*mut c_void>(buffer, crate::value::window::BUF_TERMINAL);
        if !terminal.is_null() && retired::terminal_suspended(terminal) {
            let last = load::<i32>(buffer, crate::value::window::BUF_LINES) - 1;
            crate::decoration::reovim_decor_range_add_virt(
                DECORATION_STATE,
                last,
                0,
                last,
                0,
                SUSPENDED_TEXT,
                false,
                h.decorations(),
            );
        }
        let mut window = first(h);
        while !window.is_null() {
            if load::<*mut c_void>(window, crate::value::window::WIN_BUFFER)
                == load::<*mut c_void>(win, crate::value::window::WIN_BUFFER)
                && reovim_win_redraw_signcols(window, host)
            {
                h.changed_above_window(window);
                reovim_redraw_later(window, 40, host);
            }
            window = load(window, crate::value::window::WIN_NEXT);
        }
        *field::<i32>(buffer, BUF_SIGN_LAST_MAX) = load(buffer, (*h.decorations()).buf_sign_max());
        h.validate_virtual_column(win);
        redraw_type = load(win, crate::value::window::WIN_REDRAW_TYPE);
        crate::matches::abi::reovim_match_init_search_hl(win, SEARCH_HIGHLIGHT);
        reovim_win_update_skip_column(win, host);
        let number_width_before = load::<i32>(win, WIN_NUMBER_COLUMN_WIDTH);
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
        if win == *w.current_win() {
            *CONCEAL_USED.cast_mut() = reovim_conceal_cursor_line(*w.current_win(), host);
        }
        crate::highlight::core::abi::reovim_hlcore_win_check_ns_hl(win, (*h.highlights()).core());
        let mut spell = SpellVars::default();
        rows.line = load(win, crate::value::window::WIN_TOPLINE);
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
        if load::<i32>(win, crate::value::window::WIN_REDRAW_TYPE) >= 30 {
            reovim_draw_vsep_win(win, host);
            reovim_draw_hsep_win(win, host);
        }
        crate::syntax::reovim_syn_set_timeout(ptr::null_mut(), h.syntax());
        *field::<i32>(win, crate::value::window::WIN_REDRAW_TYPE) = 0;
        *field::<i32>(win, WINDOW_OLD_TOP_FILL) = load(win, crate::value::window::WIN_TOPFILL);
        *field::<bool>(win, WINDOW_OLD_BOTTOM_FILL) = load(win, crate::screen::WINDOW_BOTTOM_FILL);
        let mut index = 0;
        while index < (*WINDOW_EXTMARKS).size {
            let mark = *(*WINDOW_EXTMARKS).items.add(index);
            retired::reovim_screen_send_window_extmark(
                load(
                    field(win, crate::value::window::WIN_GRID),
                    crate::value::window::GRID_HANDLE,
                ),
                load(win, crate::value::window::WIN_HANDLE),
                mark.namespace,
                mark.mark,
                mark.row,
                mark.column,
            );
            index += 1;
        }
        if *h.dollar_column() == -1 || win != *w.current_win() {
            *field::<i32>(win, crate::value::window::WIN_VALID) |= 32;
            *field::<bool>(win, crate::value::window::WIN_VIEWPORT_INVALID) = true;
            if win == *w.current_win()
                && load::<i32>(win, crate::value::window::WIN_BOTLINE) != old_bottom
                && !*RECURSIVE_UPDATE
            {
                *RECURSIVE_UPDATE = true;
                *field::<i32>(*w.current_win(), crate::value::window::WIN_VALID) &= !128;
                h.update_topline(*w.current_win());
                if *h.must_redraw() != 0 {
                    let modified = load::<bool>(*w.current_buf(), BUFFER_MODIFIED);
                    *field::<bool>(*w.current_buf(), BUFFER_MODIFIED) = false;
                    h.cursor_columns(*w.current_win(), true);
                    reovim_win_update(*w.current_win(), host);
                    *h.must_redraw() = 0;
                    *field::<bool>(*w.current_buf(), BUFFER_MODIFIED) = modified;
                }
                *RECURSIVE_UPDATE = false;
            }
        }
        let terminal = load::<*mut c_void>(buffer, crate::value::window::BUF_TERMINAL);
        if number_width_before != load::<i32>(win, WIN_NUMBER_COLUMN_WIDTH) && !terminal.is_null() {
            crate::value::window::eval_retired::reovim_window_terminal_size(terminal);
        }
        if !*h.interrupted() {
            *h.interrupted() = saved_interrupt;
        }
        RenderPlan::end();
    }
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
pub unsafe extern "C" fn reovim_cmdline_number_prompt(mode: i32, host: *const ScreenHost) -> bool {
    unsafe {
        let h = &*host;
        !*crate::ui::retired::reovim_ui_host.extensions().add(4)
            && *h.state() & mode != 0
            && command_mouse_used(h)
    }
}
screen_export!(reovim_msg_pos_mode, () -> (), h, { *h.message_col()=0;*h.message_row()=*h.rows()-1; });
/// # Safety
/// Options, state and callback follow Native redraw contracts.
pub unsafe extern "C" fn reovim_redrawing(
    lazy: *const i32,
    redraw: *const bool,
    host: *const ScreenHost,
) -> bool {
    unsafe {
        let h = &*host;
        *h.redrawing_disabled() == 0
            && !(*lazy != 0
                && crate::input::buffer::reovim_char_avail(
                    crate::input::prompt::prompt_hf::buffers(),
                )
                && !*KEY_TYPED
                && !*redraw)
    }
}
screen_export!(reovim_setcursor, () -> (), h, { reovim_setcursor_mayforce(*(*h.windows()).current_win(),false,h); });
screen_export!(reovim_status_redraw_curbuf, () -> (), h, { reovim_status_redraw_buf(*(*h.windows()).current_buf(),h); });

unsafe fn check_size(minimum: i32, min_columns: i32, h: &ScreenHost) {
    unsafe {
        *h.rows().cast_mut() = (*h.rows()).max(minimum).min(1000);
        *h.columns().cast_mut() = (*h.columns()).clamp(min_columns, 10000);
    }
}

unsafe fn command_one_key(_h: &ScreenHost) -> bool {
    unsafe {
        let owner = &raw const crate::completion::ex_getln_retired::reovim_command_boundary_host;
        let line = crate::completion::boundary::reovim_get_cmdline_info(owner);
        *field::<bool>(
            line,
            *(*crate::host_tables::option()).cmdline_offsets().add(23),
        )
    }
}
unsafe fn command_mouse_used(_h: &ScreenHost) -> bool {
    unsafe {
        let owner = &raw const crate::completion::ex_getln_retired::reovim_command_boundary_host;
        let line = crate::completion::boundary::reovim_get_cmdline_info(owner);
        !(*field::<*mut bool>(
            line,
            *(*crate::host_tables::option()).cmdline_offsets().add(24),
        ))
        .is_null()
    }
}

impl ScreenHost {
    #[inline]
    pub(crate) unsafe fn changed_above_window(&self, a0: *mut c_void) {
        unsafe {
            let v = (&raw const crate::cursor::viewport::retired::reovim_viewport_host);
            crate::cursor::viewport::reovim_changed_line_abv_curs_win(a0, v)
        }
    }
    #[inline]
    pub(crate) unsafe fn validate_virtual_column(&self, a0: *mut c_void) {
        unsafe {
            let v = (&raw const crate::cursor::viewport::retired::reovim_viewport_host);
            crate::cursor::viewport::reovim_validate_virtcol(a0, v)
        }
    }
    #[inline]
    pub(crate) unsafe fn set_empty_rows(&self, a0: *mut c_void, a1: i32) {
        unsafe {
            let v = (&raw const crate::cursor::viewport::retired::reovim_viewport_host);
            crate::cursor::viewport::reovim_set_empty_rows(a0, a1, v)
        }
    }
    #[inline]
    pub(crate) unsafe fn fill_lines(&self, a0: *mut c_void, a1: i32) -> i32 {
        unsafe {
            let _v = (&raw const crate::cursor::viewport::retired::reovim_viewport_host);
            crate::cursor::plines::reovim_win_get_fill(a0, a1, crate::cursor::hosts::plines())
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
            let _v = (&raw const crate::cursor::viewport::retired::reovim_viewport_host);
            crate::cursor::plines::reovim_getvcols(
                a0,
                a1,
                a2,
                a3,
                a4,
                crate::cursor::hosts::plines(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn range_height(&self, a0: *mut c_void, a1: i32, a2: i32, a3: i32) -> i32 {
        unsafe {
            let _v = (&raw const crate::cursor::viewport::retired::reovim_viewport_host);
            crate::cursor::plines::reovim_plines_m_win(
                a0,
                a1,
                a2,
                a3,
                crate::cursor::hosts::plines(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn may_fill(&self, a0: *mut c_void) -> bool {
        unsafe {
            let _v = (&raw const crate::cursor::viewport::retired::reovim_viewport_host);
            crate::cursor::plines::reovim_win_may_fill(a0, crate::cursor::hosts::plines())
        }
    }
    #[inline]
    pub(crate) unsafe fn changed_window(&self, a0: *mut c_void) {
        unsafe {
            let v = (&raw const crate::cursor::viewport::retired::reovim_viewport_host);
            crate::cursor::viewport::reovim_changed_window_setting(a0, v)
        }
    }
    #[inline]
    pub(crate) unsafe fn validate_cursor(&self, a0: *mut c_void) {
        unsafe {
            let v = (&raw const crate::cursor::viewport::retired::reovim_viewport_host);
            crate::cursor::viewport::reovim_validate_cursor(a0, v)
        }
    }
    #[inline]
    pub(crate) unsafe fn minimum_rows(&self, a0: *mut c_void) -> i32 {
        unsafe { crate::value::window::control::min_rows(&*self.windows(), a0) }
    }
    #[inline]
    pub(crate) unsafe fn changed_above_cursor(&self) {
        unsafe {
            let v = (&raw const crate::cursor::viewport::retired::reovim_viewport_host);
            crate::cursor::viewport::reovim_changed_line_abv_curs(v)
        }
    }
    #[inline]
    pub(crate) unsafe fn invalidate_bottom(&self, a0: *mut c_void) {
        unsafe {
            let v = (&raw const crate::cursor::viewport::retired::reovim_viewport_host);
            crate::cursor::viewport::reovim_invalidate_botline_win(a0, v)
        }
    }
    #[inline]
    pub(crate) unsafe fn update_topline(&self, a0: *mut c_void) {
        unsafe {
            let _v = (&raw const crate::cursor::viewport::retired::reovim_viewport_host);
            crate::cursor::viewport::scroll::reovim_update_topline(
                a0,
                crate::cursor::hosts::scroll(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn update_cursor_want(&self) {
        unsafe {
            let v = (&raw const crate::cursor::viewport::retired::reovim_viewport_host);
            crate::cursor::viewport::reovim_update_curswant(v)
        }
    }
    #[inline]
    pub(crate) unsafe fn physical_lines(&self, a0: *mut c_void, a1: i32) -> i32 {
        unsafe {
            let _v = (&raw const crate::cursor::viewport::retired::reovim_viewport_host);
            crate::cursor::plines::reovim_plines_win(a0, a1, true, crate::cursor::hosts::plines())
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
            let v = (&raw const crate::cursor::viewport::retired::reovim_viewport_host);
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
            let v = (&raw const crate::cursor::viewport::retired::reovim_viewport_host);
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
            let _v = (&raw const crate::cursor::viewport::retired::reovim_viewport_host);
            crate::cursor::plines::reovim_getvvcol(
                a0,
                a1,
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                a2,
                crate::cursor::hosts::plines(),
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
                crate::cursor::hosts::scroll(),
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
mod consts;
pub mod retired;
pub mod upcall_exports;
pub(crate) use consts::*;

use crate::compositor::retired::reovim_compositor_host as CH;
use crate::grid::retired::reovim_grid_host as GH;
