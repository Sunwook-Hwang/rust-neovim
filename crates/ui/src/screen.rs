//! Redraw scheduling traverses native windows without C forwarding between Rust kernels.
use core::cell::Cell;
use core::ffi::c_void;
use core::ptr;
/// Safe Rust redraw & re-entrancy flag table for `screen.rs`, replacing 7 raw `SyncCell<bool>`
/// globals in `screen/retired.rs` and 7 raw `*mut bool`/`*const bool` constants in `screen/consts.rs`.
struct ScreenRedrawFlags {
    redraw_popupmenu: Cell<bool>,
    msg_grid_invalid: Cell<bool>,
    resizing_autocmd: Cell<bool>,
    conceal_cursor_used: Cell<bool>,
    allocating_grid: Cell<bool>,
    may_intro: Cell<bool>,
    recursive_update: Cell<bool>,
}

impl ScreenRedrawFlags {
    const fn new() -> Self {
        Self {
            redraw_popupmenu: Cell::new(false),
            msg_grid_invalid: Cell::new(false),
            resizing_autocmd: Cell::new(false),
            conceal_cursor_used: Cell::new(false),
            allocating_grid: Cell::new(false),
            may_intro: Cell::new(true),
            recursive_update: Cell::new(false),
        }
    }
}

/// Unwind-safe RAII guard that clears a screen re-entrancy flag on drop.
struct ScreenFlagGuard {
    clear: fn(&ScreenRedrawFlags),
}

impl Drop for ScreenFlagGuard {
    fn drop(&mut self) {
        SCREEN_FLAGS.with(|f| (self.clear)(f));
    }
}

std::thread_local! {
    static SCREEN_FLAGS: ScreenRedrawFlags = const { ScreenRedrawFlags::new() };
}

fn try_enter_allocating_grid() -> Option<ScreenFlagGuard> {
    SCREEN_FLAGS.with(|f| {
        if f.allocating_grid.replace(true) {
            None
        } else {
            Some(ScreenFlagGuard {
                clear: |flags| flags.allocating_grid.set(false),
            })
        }
    })
}

fn enter_resizing_autocmd() -> ScreenFlagGuard {
    SCREEN_FLAGS.with(|f| f.resizing_autocmd.set(true));
    ScreenFlagGuard {
        clear: |flags| flags.resizing_autocmd.set(false),
    }
}

fn try_enter_recursive_update() -> Option<ScreenFlagGuard> {
    SCREEN_FLAGS.with(|f| {
        if f.recursive_update.replace(true) {
            None
        } else {
            Some(ScreenFlagGuard {
                clear: |flags| flags.recursive_update.set(false),
            })
        }
    })
}
fn fold_info_direct(win: reovim_state::typed_refs::WindowRef, line: i32) -> FoldInfo {
    // SAFETY: `win` is a live `win_T` on the main editor thread.
    let info = unsafe { crate::fold::reovim_fold_info(win.as_ptr(), line) };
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
/// `offsetof(win_T, w_p_rl)`
pub(crate) use crate::value::abi_types::WIN_RIGHTLEFT;
pub struct Screen;

impl Screen {
    #[inline(always)]
    pub(crate) fn interrupted(&self) -> *mut bool {
        crate::startup::globals_retired::got_int.get().cast()
    }
    #[inline(always)]
    pub(crate) fn display_flags(&self) -> *const u32 {
        crate::startup::globals_retired::dy_flags
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn ruler(&self) -> *const i32 {
        crate::startup::globals_retired::p_ru
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn state(&self) -> *const i32 {
        crate::startup::globals_retired::State
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn showcmd(&self) -> *const i32 {
        crate::startup::globals_retired::p_sc
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn showcmd_location(&self) -> *const *mut u8 {
        crate::startup::globals_retired::p_sloc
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
    pub(crate) fn default_view(&self) -> *const c_void {
        crate::startup::globals_retired::default_gridview
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn compatibility(&self) -> *const *mut u8 {
        crate::startup::globals_retired::p_cpo
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn message_row(&self) -> *mut i32 {
        crate::startup::globals_retired::msg_row.get().cast()
    }
    #[inline(always)]
    pub(crate) fn default_grid(&self) -> *mut crate::compositor::Grid {
        crate::startup::globals_retired::default_grid.get().cast()
    }
    #[inline(always)]
    pub(crate) fn message_grid(&self) -> *mut crate::compositor::Grid {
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
    pub(crate) fn tab_click_definitions(&self) -> *mut *mut c_void {
        crate::startup::globals_retired::tab_page_click_defs
            .get()
            .cast()
    }
    #[inline(always)]
    pub fn redrawing_disabled(&self) -> *mut i32 {
        crate::startup::globals_retired::RedrawingDisabled
            .get()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn show_mode_option(&self) -> *const i32 {
        crate::startup::globals_retired::p_smd
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn edit_submode(&self) -> *const *mut u8 {
        crate::startup::globals_retired::edit_submode
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub fn lazyredraw(&self) -> *const i32 {
        crate::startup::globals_retired::p_lz
            .get()
            .cast_const()
            .cast()
    }
}
pub(crate) unsafe fn field<T>(p: *const c_void, offset: usize) -> *mut T {
    // SAFETY: Caller supplies a valid struct pointer and known field byte offset.
    unsafe { p.cast::<u8>().add(offset).cast_mut().cast() }
}
pub(crate) unsafe fn load<T: Copy>(p: *const c_void, offset: usize) -> T {
    // SAFETY: Caller supplies a valid struct pointer and known aligned field byte offset.
    unsafe { field::<T>(p, offset).read() }
}
fn first(_h: &Screen) -> *mut c_void {
    // SAFETY: `firstwin` global is live on the main editor thread.
    unsafe {
        // The active tab keeps its window list in firstwin; tp_firstwin is
        // saved only when leaving that tab and can point to closed windows.
        *crate::value::window::host::first_win()
    }
}
fn schedule(_h: &Screen, window: Option<reovim_state::typed_refs::WindowRef>, kind: i32) {
    // SAFETY: Redraw globals and `window` (when non-null) are live on the main thread.
    unsafe {
        debug_assert!(window.is_some() || *EXITING);
        let Some(wref) = window else {
            return;
        };
        if !*EXITING && !*FORBIDDEN && wref.read(reovim_state::typed_refs::win::REDRAW_TYPE) < kind
        {
            *wref.field(reovim_state::typed_refs::win::REDRAW_TYPE) = kind;
            if kind >= 40 {
                *wref.field(reovim_state::typed_refs::win::LINES_VALID) = 0;
            }
            reovim_base::editor_globals::set_must_redraw(
                reovim_base::editor_globals::must_redraw().max(kind),
            );
        }
    }
}
fn must_redraw(_h: &Screen, kind: i32) {
    // SAFETY: `FORBIDDEN` redraw flag global is live on the main thread.
    if unsafe { !*FORBIDDEN } {
        reovim_base::editor_globals::set_must_redraw(
            reovim_base::editor_globals::must_redraw().max(kind),
        );
    }
}
/// # Safety
/// Window is live or null only while exiting; host points to native editor state.
pub unsafe extern "C" fn reovim_redraw_later(window: *mut c_void, kind: i32) {
    schedule(
        &Screen,
        reovim_state::typed_refs::WindowRef::from_raw(window),
        kind,
    );
}
pub fn reovim_set_must_redraw(kind: i32) {
    must_redraw(&Screen, kind);
}
pub fn reovim_redraw_all_later(kind: i32) {
    let h = &Screen;
    let mut window = first(h);
    // SAFETY: Window list pointers are live on the main editor thread.
    unsafe {
        while let Some(wref) = reovim_state::typed_refs::WindowRef::from_raw(window) {
            schedule(h, Some(wref), kind);
            window = wref.read(reovim_state::typed_refs::win::NEXT).cast();
        }
    }
    must_redraw(h, kind);
}
pub fn reovim_screen_invalidate_highlights() {
    let h = &Screen;
    let mut window = first(h);
    // SAFETY: Window list pointers are live on the main editor thread.
    unsafe {
        while let Some(wref) = reovim_state::typed_refs::WindowRef::from_raw(window) {
            schedule(h, Some(wref), 40);
            *wref.field(reovim_state::typed_refs::win::GRID_VALID) = false;
            window = wref.read(reovim_state::typed_refs::win::NEXT).cast();
        }
    }
}
/// # Safety
/// Buffer and host belong to the native editor.
pub unsafe extern "C" fn reovim_redraw_buf_later(buffer: *mut c_void, kind: i32) {
    // SAFETY: Window list pointers are live on the main editor thread.
    unsafe {
        let h = &Screen;
        let mut window = first(h);
        while let Some(wref) = reovim_state::typed_refs::WindowRef::from_raw(window) {
            if wref.read(reovim_state::typed_refs::win::BUFFER) == buffer {
                schedule(h, Some(wref), kind);
            }
            window = wref.read(reovim_state::typed_refs::win::NEXT).cast();
        }
    }
}
pub fn reovim_redraw_curbuf_later(kind: i32) {
    // SAFETY: `curbuf` global is live on the main editor thread.
    unsafe {
        reovim_redraw_buf_later(*crate::value::window::host::current_buf(), kind);
    }
}
fn schedule_range(h: &Screen, window: reovim_state::typed_refs::WindowRef, start: i32, end: i32) {
    // SAFETY: `window` is a live `win_T` on the main editor thread.
    unsafe {
        if end >= window.read(reovim_state::typed_refs::win::TOPLINE)
            && start < window.read(reovim_state::typed_refs::win::BOTLINE)
        {
            let top = window.field(reovim_state::typed_refs::win::REDRAW_TOP);
            if *top == 0 || *top > start {
                *top = start;
            }
            let bottom = window.field(reovim_state::typed_refs::win::REDRAW_BOT);
            if *bottom == 0 || *bottom < end {
                *bottom = end;
            }
            schedule(h, Some(window), 10);
        }
    }
}
/// Schedules a range redraw `[start, end]` on `window`.
pub fn reovim_redraw_win_range_later(
    window: reovim_state::typed_refs::WindowRef,
    start: i32,
    end: i32,
) {
    schedule_range(&Screen, window, start, end);
}
/// Schedules a single-line redraw for `line` in `window`.
pub fn reovim_redraw_winline(window: reovim_state::typed_refs::WindowRef, line: i32) {
    schedule_range(&Screen, window, line, line);
}
/// # Safety
/// Buffer and host point to native editor storage.
pub unsafe extern "C" fn reovim_redraw_buf_line_later(buffer: *mut c_void, line: i32, force: bool) {
    unsafe {
        let h = &Screen;
        let mut window = first(h);
        while !window.is_null() {
            if reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .read(reovim_state::typed_refs::win::BUFFER)
                == buffer
            {
                let lines = reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                    .read(reovim_state::typed_refs::buf::LINES);
                schedule_range(
                    h,
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(window),
                    line.min(lines),
                    line.min(lines),
                );
                if force
                    && line
                        > reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                            .read(reovim_state::typed_refs::buf::LINES)
                {
                    *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                        .field(reovim_state::typed_refs::win::REDRAW_BOT) = line;
                }
            }
            window = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .read(reovim_state::typed_refs::win::NEXT)
                .cast();
        }
    }
}
/// Schedules a range redraw `[start, end]` on every window showing `buffer`.
pub fn reovim_redraw_buf_range_later(
    buffer: reovim_state::typed_refs::BufferRef,
    start: i32,
    end: i32,
) {
    let buffer = buffer.as_ptr();
    // SAFETY: Main-thread window list holds live `win_T` pointers.
    unsafe {
        let h = &Screen;
        let mut window = first(h);
        while !window.is_null() {
            if reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .read(reovim_state::typed_refs::win::BUFFER)
                == buffer
            {
                schedule_range(
                    h,
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(window),
                    start,
                    end,
                );
            }
            window = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .read(reovim_state::typed_refs::win::NEXT)
                .cast();
        }
    }
}
/// Marks statuslines/winbars of windows showing `buffer` for redraw.
pub fn reovim_redraw_buf_status_later(buffer: reovim_state::typed_refs::BufferRef) {
    let buffer = buffer.as_ptr();
    // SAFETY: Main-thread window list holds live `win_T` pointers.
    unsafe {
        let h = &Screen;
        let mut window = first(h);
        while !window.is_null() {
            if reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .read(reovim_state::typed_refs::win::BUFFER)
                == buffer
                && (reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                    .read(reovim_state::typed_refs::win::STATUS_HEIGHT)
                    != 0
                    || (window == *crate::value::window::host::current_win()
                        && crate::value::window::reovim_global_stl_height() != 0)
                    || reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                        .read(reovim_state::typed_refs::win::BAR_HEIGHT)
                        != 0)
            {
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                    .field(reovim_state::typed_refs::win::REDR_STATUS) = true;
                must_redraw(h, 10);
            }
            window = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .read(reovim_state::typed_refs::win::NEXT)
                .cast();
        }
    }
}
/// # Safety
/// Host points to native windows and statusline configuration.
pub fn reovim_status_redraw_all() {
    unsafe {
        let h = &Screen;
        let global = crate::value::window::reovim_global_stl_height() != 0;
        let mut window = first(h);
        while !window.is_null() {
            if (!global
                && reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                    .read(reovim_state::typed_refs::win::STATUS_HEIGHT)
                    != 0)
                || window == *crate::value::window::host::current_win()
                || reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                    .read(reovim_state::typed_refs::win::BAR_HEIGHT)
                    != 0
            {
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                    .field(reovim_state::typed_refs::win::REDR_STATUS) = true;
                schedule(h, reovim_state::typed_refs::WindowRef::from_raw(window), 10);
            }
            window = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .read(reovim_state::typed_refs::win::NEXT)
                .cast();
        }
    }
}
/// Schedules statusline redraws for windows showing `buffer`.
pub fn reovim_status_redraw_buf(buffer: reovim_state::typed_refs::BufferRef) {
    let buffer = buffer.as_ptr();
    // SAFETY: Main-thread window list holds live `win_T` pointers.
    unsafe {
        let h = &Screen;
        let global = crate::value::window::reovim_global_stl_height() != 0;
        let mut window = first(h);
        while !window.is_null() {
            if reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .read(reovim_state::typed_refs::win::BUFFER)
                == buffer
                && ((!global
                    && reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                        .read(reovim_state::typed_refs::win::STATUS_HEIGHT)
                        != 0)
                    || (global && window == *crate::value::window::host::current_win())
                    || reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                        .read(reovim_state::typed_refs::win::BAR_HEIGHT)
                        != 0)
            {
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                    .field(reovim_state::typed_refs::win::REDR_STATUS) = true;
                schedule(h, reovim_state::typed_refs::WindowRef::from_raw(window), 10);
            }
            window = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .read(reovim_state::typed_refs::win::NEXT)
                .cast();
        }
        let current = *crate::value::window::host::current_win();
        if *h.ruler() != 0
            && reovim_state::typed_refs::WindowRef::from_raw_unchecked(current)
                .read(reovim_state::typed_refs::win::STATUS_HEIGHT)
                == 0
            && !reovim_state::typed_refs::WindowRef::from_raw_unchecked(current)
                .read(reovim_state::typed_refs::win::REDR_STATUS)
        {
            reovim_base::editor_globals::set_redraw_cmdline(true);
            schedule(
                h,
                reovim_state::typed_refs::WindowRef::from_raw(current),
                10,
            );
        }
    }
}
/// # Safety
/// Host points to native windows and title/tabline redraw flags.
pub fn reovim_redraw_statuslines() {
    unsafe {
        let h = &Screen;
        let mut window = first(h);
        while !window.is_null() {
            if reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .read(reovim_state::typed_refs::win::REDR_STATUS)
            {
                crate::highlight::core::abi::reovim_hlcore_win_check_ns_hl(window);
                crate::statusline::reovim_win_redr_winbar(window);
                crate::statusline::reovim_win_redr_status(window);
            }
            window = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .read(reovim_state::typed_refs::win::NEXT)
                .cast();
        }
        crate::highlight::core::abi::reovim_hlcore_win_check_ns_hl(ptr::null_mut());
        if reovim_base::editor_globals::redraw_tabline() {
            crate::statusline::reovim_draw_tabline();
        }
        if reovim_base::editor_globals::need_maketitle() != 0 {
            crate::value::window::reovim_maketitle();
        }
    }
}
unsafe fn last_status(_h: &Screen, mut frame: *mut c_void) {
    unsafe {
        let kind = load::<u8>(frame, crate::value::window::FRAME_LAYOUT) as i32;
        if kind == FRAME_LEAF {
            let window = load::<*mut c_void>(frame, crate::value::window::FRAME_WIN);
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .field(reovim_state::typed_refs::win::REDR_STATUS) = true;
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
pub unsafe extern "C" fn reovim_win_redraw_last_status(frame: *const c_void) {
    unsafe {
        last_status(&Screen, frame.cast_mut());
    }
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FoldInfo {
    pub line: i32,
    pub level: i32,
    pub low_level: i32,
    pub lines: i32,
}

impl From<crate::fold::FoldInfo> for FoldInfo {
    #[inline]
    fn from(info: crate::fold::FoldInfo) -> Self {
        Self {
            line: info.line,
            level: info.level,
            low_level: info.low_level,
            lines: info.lines,
        }
    }
}
fn conceal_cursor_mode_matches(concealcursor: &[u8], real_state: i32, state: i32) -> bool {
    if concealcursor.is_empty() {
        return false;
    }
    let mode = if real_state & 2 != 0 {
        b'v'
    } else if state & 0x10 != 0 {
        b'i'
    } else if state & 1 != 0 {
        b'n'
    } else if state & 8 != 0 {
        b'c'
    } else {
        return false;
    };
    concealcursor.contains(&mode)
}

fn should_cursorline_standout(
    cursorline: bool,
    is_current_win: bool,
    conceallevel: i64,
    conceal_cursor_active: bool,
) -> bool {
    cursorline || (is_current_win && conceallevel > 0 && !conceal_cursor_active)
}

fn conceal_cursor(h: &Screen, window: reovim_state::typed_refs::WindowRef) -> bool {
    // SAFETY: Caller passes a valid WindowRef and live screen/input state.
    unsafe {
        let chars = window
            .read(reovim_state::typed_refs::win::CONCEALCURSOR)
            .cast_const();
        if *chars == 0 {
            return false;
        }
        let concealcursor = core::ffi::CStr::from_ptr(chars.cast()).to_bytes();
        conceal_cursor_mode_matches(
            concealcursor,
            crate::input::state::reovim_get_real_state(),
            *h.state(),
        )
    }
}
/// Reports whether the cursor line in `window` should be concealed.
pub fn reovim_conceal_cursor_line(window: reovim_state::typed_refs::WindowRef) -> bool {
    conceal_cursor(&Screen, window)
}
fn cursorline_standout(h: &Screen, window: reovim_state::typed_refs::WindowRef) -> bool {
    // SAFETY: Caller passes a valid WindowRef and live editor window/decoration state.
    unsafe {
        let d = &crate::decoration::Decorations;
        let cursorline = window.read(reovim_state::typed_refs::win::CURSORLINE) != 0;
        let is_current_win = window.as_ptr() == *crate::value::window::host::current_win();
        let conceallevel = load::<i64>(window.as_ptr(), d.win_conceallevel());
        should_cursorline_standout(
            cursorline,
            is_current_win,
            conceallevel,
            conceal_cursor(h, window),
        )
    }
}
/// Reports whether the cursorline in `window` should stand out.
pub fn reovim_win_cursorline_standout(window: reovim_state::typed_refs::WindowRef) -> bool {
    cursorline_standout(&Screen, window)
}
/// Updates the cursorline row and fold info for `window`.
pub fn reovim_win_update_cursorline(
    win_ref: reovim_state::typed_refs::WindowRef,
    info: &mut FoldInfo,
) {
    let window = win_ref.as_ptr();
    // SAFETY: `win_ref` is a live `WindowRef` on the main editor thread.
    unsafe {
        let h = &Screen;
        *win_ref.field(reovim_state::typed_refs::win::CURSORLINE_ROW) =
            if cursorline_standout(h, win_ref) {
                load(window, crate::value::window::host::win_cursor())
            } else {
                0
            };
        if win_ref.read(reovim_state::typed_refs::win::CURSORLINE) != 0 {
            *info = fold_info_direct(
                win_ref,
                load(window, crate::value::window::host::win_cursor()),
            );
            if info.level != 0 && info.lines > 0 {
                *win_ref.field(reovim_state::typed_refs::win::CURSORLINE_ROW) = info.line;
            }
        }
    }
}
/// # Safety
/// Host references the active native current window and cursor/conceal state.
pub fn reovim_conceal_check_cursor_line() {
    // SAFETY: Active current window and decoration globals are live during redraw.
    unsafe {
        let h = &Screen;
        let d = &crate::decoration::Decorations;
        let curwin = reovim_state::typed_refs::WindowRef::from_raw_unchecked(
            *crate::value::window::host::current_win(),
        );
        let should = conceal_cursor(h, curwin);
        if load::<i64>(
            *crate::value::window::host::current_win(),
            d.win_conceallevel(),
        ) <= 0
            || SCREEN_FLAGS.with(|f| f.conceal_cursor_used.get()) == should
        {
            return;
        }
        let window = *crate::value::window::host::current_win();
        let line = load::<i32>(window, crate::value::window::host::win_cursor());
        schedule_range(
            h,
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(window),
            line,
            line,
        );
        if crate::decoration::reovim_decor_conceal_line(
            *crate::value::window::host::current_win(),
            load::<i32>(
                *crate::value::window::host::current_win(),
                crate::value::window::host::win_cursor(),
            ) - 1,
            true,
        ) {
            crate::cursor::viewport::reovim_changed_window_setting(
                *crate::value::window::host::current_win(),
            );
        }
        crate::cursor::viewport::scroll::reovim_curs_columns(
            *crate::value::window::host::current_win(),
            1,
        );
    }
}
/// Computes the number-column width for `window`.
pub fn reovim_number_width(window: reovim_state::typed_refs::WindowRef) -> i32 {
    let window = window.as_ptr();
    // SAFETY: `window` is a live `WindowRef` on the main editor thread.
    unsafe {
        let d = &crate::decoration::Decorations;
        let mut line = if reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
            .read(reovim_state::typed_refs::win::RELATIVENUMBER)
            != 0
            && reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .read(reovim_state::typed_refs::win::NUMBER)
                == 0
        {
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
        } else {
            reovim_state::typed_refs::BufferRef::from_raw_unchecked(load::<*mut c_void>(
                window,
                crate::value::window::WIN_BUFFER,
            ))
            .read(reovim_state::typed_refs::buf::LINES)
        };
        if line
            == reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .read(reovim_state::typed_refs::win::NRWIDTH_LINES)
        {
            return reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .read(reovim_state::typed_refs::win::NRWIDTH_WIDTH);
        }
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
            .field(reovim_state::typed_refs::win::NRWIDTH_LINES) = line;
        if *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
            .read(reovim_state::typed_refs::win::STATUSCOLUMN)
            .cast_const()
            != 0
        {
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .field(reovim_state::typed_refs::win::STATUSCOL_LINE_COUNT) = 0;
            let width = i32::from(
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                    .read(reovim_state::typed_refs::win::NUMBER)
                    != 0
                    || reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                        .read(reovim_state::typed_refs::win::RELATIVENUMBER)
                        != 0,
            ) * reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .read(reovim_state::typed_refs::win::NUMBERWIDTH)
                as i32;
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .field(reovim_state::typed_refs::win::NRWIDTH_WIDTH) = width;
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
        width = width.max(
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .read(reovim_state::typed_refs::win::NUMBERWIDTH) as i32
                - 1,
        );
        if width < 2
            && d.meta_total(
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                    .read(reovim_state::typed_refs::win::BUFFER)
                    .cast(),
                3,
            ) != 0
            && load::<i32>(window, d.win_min_sign_width()) == -2
        {
            width = 2;
        }
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
            .field(reovim_state::typed_refs::win::NRWIDTH_WIDTH) = width;
        width
    }
}
/// Checks whether sign columns in `window` changed width and need redraw.
pub fn reovim_win_redraw_signcols(window: reovim_state::typed_refs::WindowRef) -> bool {
    let window = window.as_ptr();
    // SAFETY: `window` is a live `WindowRef` on the main editor thread.
    unsafe {
        let d = &crate::decoration::Decorations;
        let buffer = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
            .read(reovim_state::typed_refs::win::BUFFER);
        if !load::<bool>(buffer, d.buf_sign_auto())
            && (*reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .read(reovim_state::typed_refs::win::STATUSCOLUMN)
                .cast_const()
                != 0
                || (reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                    .read(reovim_state::typed_refs::win::MAX_SIGN_WIDTH)
                    > 1
                    && load::<i32>(window, d.win_min_sign_width())
                        != reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                            .read(reovim_state::typed_refs::win::MAX_SIGN_WIDTH)))
        {
            *field::<bool>(buffer, d.buf_sign_auto()) = true;
            crate::decoration::reovim_buf_signcols_count_range(
                buffer,
                0,
                reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                    .read(reovim_state::typed_refs::buf::LINES)
                    - 1,
                i32::MAX,
                0,
            );
        }
        let maximum = field::<i32>(buffer, d.buf_sign_max());
        let counts = field::<i32>(buffer, d.buf_sign_count());
        while *maximum > 0 && *counts.add((*maximum - 1) as usize) == 0 {
            *maximum -= 1;
        }
        let mut width = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
            .read(reovim_state::typed_refs::win::MAX_SIGN_WIDTH)
            .min(*maximum);
        let rebuild = *maximum
            != reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                .read(reovim_state::typed_refs::buf::SIGNCOLS_LAST_MAX)
            && *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .read(reovim_state::typed_refs::win::STATUSCOLUMN)
                .cast_const()
                != 0;
        if rebuild {
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .field(reovim_state::typed_refs::win::NRWIDTH_LINES) = 0;
        } else if load::<i32>(window, d.win_min_sign_width()) == 0
            && reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .read(reovim_state::typed_refs::win::MAX_SIGN_WIDTH)
                == 1
        {
            width = i32::from(d.meta_total(buffer, 3) > 0);
        }
        let old = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
            .read(reovim_state::typed_refs::win::SIGN_WIDTH);
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
            .field(reovim_state::typed_refs::win::SIGN_WIDTH) = 0
            .max(load::<i32>(window, d.win_min_sign_width()))
            .max(width);
        reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
            .read(reovim_state::typed_refs::win::SIGN_WIDTH)
            != old
            || rebuild
    }
}
/// Computes the fold-column width for `window` given extra column width `col`.
pub fn reovim_compute_foldcolumn(window: reovim_state::typed_refs::WindowRef, col: i32) -> i32 {
    let window = window.as_ptr();
    // SAFETY: `window` is a live `WindowRef` on the main editor thread.
    unsafe {
        let _h = &Screen;
        let fold = crate::value::window::reovim_win_fdccol_count(window);
        let min = if window == *crate::value::window::host::current_win() && *MIN_WIDTH == 0 {
            1
        } else {
            *MIN_WIDTH as i32
        };
        fold.min(
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                - (col + min),
        )
    }
}
/// # Safety
/// Host references native title/icon flags and the pending title-update slot.
pub fn reovim_redraw_custom_title_later() -> bool {
    unsafe {
        if (*ICON != 0 && reovim_base::editor_globals::stl_syntax() & 1 != 0)
            || (*TITLE != 0 && reovim_base::editor_globals::stl_syntax() & 2 != 0)
        {
            reovim_base::editor_globals::set_need_maketitle(1);
            true
        } else {
            false
        }
    }
}
/// # Safety
/// Host references live command/ruler geometry and option state.
pub fn reovim_comp_col() {
    unsafe {
        let h = &Screen;
        let status = crate::value::window::reovim_last_stl_height(false) > 0;
        reovim_base::editor_globals::set_sc_col(0);
        reovim_base::editor_globals::set_ru_col(0);
        if *h.ruler() != 0 {
            reovim_base::editor_globals::set_ru_col(
                (if reovim_base::editor_globals::ru_wid() != 0 {
                    reovim_base::editor_globals::ru_wid()
                } else {
                    17
                }) + 1,
            );
            if !status {
                reovim_base::editor_globals::set_sc_col(reovim_base::editor_globals::ru_col());
            }
        }
        if *h.showcmd() != 0 && **h.showcmd_location() == b'l' {
            reovim_base::editor_globals::set_sc_col(reovim_base::editor_globals::sc_col() + 10);
            if *h.ruler() == 0 || status {
                reovim_base::editor_globals::set_sc_col(reovim_base::editor_globals::sc_col() + 1);
            }
        }
        reovim_base::editor_globals::set_sc_col(
            *h.columns() - reovim_base::editor_globals::sc_col(),
        );
        reovim_base::editor_globals::set_ru_col(
            *h.columns() - reovim_base::editor_globals::ru_col(),
        );
        if reovim_base::editor_globals::sc_col() <= 0 {
            reovim_base::editor_globals::set_sc_col(1);
        }
        if reovim_base::editor_globals::ru_col() <= 0 {
            reovim_base::editor_globals::set_ru_col(1);
        }
        crate::value::expression::evaluator::vars::reovim_vars_set_number(
            ECHO_SPACE_INDEX,
            (reovim_base::editor_globals::sc_col() - 1) as i64,
        );
    }
}

fn end_row(_h: &Screen, win: reovim_state::typed_refs::WindowRef) -> i32 {
    // SAFETY: `win` is a live `win_T` on the main editor thread.
    unsafe {
        win.read(reovim_state::typed_refs::win::ROW)
            + win.read(reovim_state::typed_refs::win::HEIGHT)
    }
}
fn end_col(_h: &Screen, win: reovim_state::typed_refs::WindowRef) -> i32 {
    // SAFETY: `win` is a live `win_T` on the main editor thread.
    unsafe {
        win.read(reovim_state::typed_refs::win::COL)
            + win.read(reovim_state::typed_refs::win::WIDTH)
    }
}
unsafe fn frame_window(_h: &Screen, mut frame: *mut c_void) -> *mut c_void {
    unsafe {
        while load::<u8>(frame, crate::value::window::FRAME_LAYOUT) as i32 != FRAME_LEAF {
            frame = load(frame, crate::value::window::FRAME_CHILD);
        }
        load(frame, crate::value::window::FRAME_WIN)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SepCorner {
    TopLeft = 0,
    TopRight = 1,
    BottomLeft = 2,
    BottomRight = 3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SepAxis {
    Horizontal,
    Vertical,
}

impl SepCorner {
    const ALL: [Self; 4] = [
        Self::TopLeft,
        Self::TopRight,
        Self::BottomLeft,
        Self::BottomRight,
    ];

    fn from_raw(corner: i32) -> Self {
        match corner {
            0 => Self::TopLeft,
            1 => Self::TopRight,
            2 => Self::BottomLeft,
            _ => Self::BottomRight,
        }
    }

    fn is_top(self) -> bool {
        matches!(self, Self::TopLeft | Self::TopRight)
    }

    fn is_left(self) -> bool {
        matches!(self, Self::TopLeft | Self::BottomLeft)
    }

    fn searches_before(self, axis: SepAxis) -> bool {
        match axis {
            SepAxis::Horizontal => self.is_left(),
            SepAxis::Vertical => self.is_top(),
        }
    }

    /// Maps corner position and vertical/horizontal separator connectivity to
    /// the index in `WIN_SEPARATOR_CHARS`.
    fn connector_char_index(self, vsep_connected: bool, hsep_connected: bool) -> usize {
        if vsep_connected {
            if hsep_connected {
                2
            } else if self.is_left() {
                3
            } else {
                4
            }
        } else if self.is_top() {
            5
        } else {
            6
        }
    }

    fn active_corners(
        at_top_edge: bool,
        at_left_edge: bool,
        at_bottom_edge: bool,
        at_right_edge: bool,
    ) -> [bool; 4] {
        [
            !(at_top_edge || at_left_edge),
            !(at_top_edge || at_right_edge),
            !(at_bottom_edge || at_left_edge),
            !(at_bottom_edge || at_right_edge),
        ]
    }
}

impl SepAxis {
    fn from_horizontal(horizontal: bool) -> Self {
        if horizontal {
            Self::Horizontal
        } else {
            Self::Vertical
        }
    }

    fn frame_layout(self) -> i32 {
        match self {
            Self::Horizontal => FRAME_ROW,
            Self::Vertical => FRAME_COL,
        }
    }

    fn sibling_offset(self, before: bool) -> usize {
        if before {
            crate::value::window::FRAME_PREV
        } else {
            crate::value::window::FRAME_NEXT
        }
    }
}

fn separator_connected(
    h: &Screen,
    win_ref: reovim_state::typed_refs::WindowRef,
    corner: i32,
    horizontal: bool,
) -> bool {
    let corner = SepCorner::from_raw(corner);
    let axis = SepAxis::from_horizontal(horizontal);
    let before = corner.searches_before(axis);
    let layout = axis.frame_layout();
    let sibling_offset = axis.sibling_offset(before);
    // SAFETY: `win_ref` is a live window with a valid frame tree.
    unsafe {
        let separator = match axis {
            SepAxis::Horizontal => {
                if corner.is_top() {
                    win_ref.read(reovim_state::typed_refs::win::ROW) - 1
                } else {
                    end_row(h, win_ref)
                }
            }
            SepAxis::Vertical => {
                if corner.is_left() {
                    win_ref.read(reovim_state::typed_refs::win::COL) - 1
                } else {
                    end_col(h, win_ref)
                }
            }
        };
        let mut frame = win_ref.read(reovim_state::typed_refs::win::FRAME);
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
                    let cur_ref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(current);
                    let end = match axis {
                        SepAxis::Horizontal => {
                            cur_ref.read(reovim_state::typed_refs::win::ROW)
                                + load::<i32>(frame, crate::value::window::FRAME_HEIGHT)
                        }
                        SepAxis::Vertical => {
                            cur_ref.read(reovim_state::typed_refs::win::COL)
                                + load::<i32>(frame, crate::value::window::FRAME_WIDTH)
                        }
                    };
                    if end >= separator {
                        break;
                    }
                    frame = load(frame, crate::value::window::FRAME_NEXT);
                }
            }
        }
        let target = load::<*mut c_void>(frame, crate::value::window::FRAME_WIN);
        let target_ref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(target);
        match axis {
            SepAxis::Horizontal => {
                separator == target_ref.read(reovim_state::typed_refs::win::ROW) - 1
                    || separator == end_row(h, target_ref)
            }
            SepAxis::Vertical => {
                separator == target_ref.read(reovim_state::typed_refs::win::COL) - 1
                    || separator == end_col(h, target_ref)
            }
        }
    }
}
fn corner_connector(h: &Screen, win_ref: reovim_state::typed_refs::WindowRef, corner: i32) -> u32 {
    let sep_corner = SepCorner::from_raw(corner);
    let vsep_connected = separator_connected(h, win_ref, corner, false);
    let hsep_connected = if vsep_connected {
        separator_connected(h, win_ref, corner, true)
    } else {
        false
    };
    let index = sep_corner.connector_char_index(vsep_connected, hsep_connected);
    // SAFETY: `win_ref` is a live window with valid separator char slots.
    unsafe { load(win_ref.as_ptr(), WIN_SEPARATOR_CHARS[index]) }
}
macro_rules! screen_export {
    (safe $name:ident, ($($arg:ident : $ty:ty),*) -> $ret:ty, $h:ident, $body:block) => {
        pub fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: Main-thread editor screen/redraw globals are live.
            unsafe { #[allow(unused_variables)] let $h = &Screen; $body }
        }
    };
    ($name:ident, ($($arg:ident : $ty:ty),*) -> $ret:ty, $h:ident, $body:block) => {
        /// # Safety
        /// Host and window/frame/grid pointers obey the native redraw contract.
        pub unsafe fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: Caller supplies valid window/frame/grid pointers on the main thread.
            unsafe { #[allow(unused_variables)] let $h = &Screen; $body }
        }
    };
}
screen_export!(reovim_hsep_connected, (win: *mut c_void, corner: i32) -> bool, h, { separator_connected(h, reovim_state::typed_refs::WindowRef::from_raw_unchecked(win), corner, true) });
screen_export!(reovim_vsep_connected, (win: *mut c_void, corner: i32) -> bool, h, { separator_connected(h, reovim_state::typed_refs::WindowRef::from_raw_unchecked(win), corner, false) });
screen_export!(reovim_get_corner_sep_connector, (win: *mut c_void, corner: i32) -> u32, h, { corner_connector(h, reovim_state::typed_refs::WindowRef::from_raw_unchecked(win), corner) });
screen_export!(reovim_draw_vsep_win, (win: *mut c_void) -> (), h, {
    let wref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win);
    if wref.read(reovim_state::typed_refs::win::VSEP) == 0 { return; }
    let mut row = wref.read(reovim_state::typed_refs::win::ROW);
    while row < end_row(h, wref) {
        crate::grid::controller::abi::reovim_grid_grid_line_start((h.default_view().cast_mut()).cast(), row);
        crate::grid::controller::abi::reovim_grid_grid_line_put_schar(end_col(h, wref), load(win, WIN_SEPARATOR_CHARS[0]), retired::reovim_screen_window_highlight(win, SEPARATOR_HL));
        crate::grid::controller::abi::reovim_grid_grid_line_flush(); row += 1;
    }
});
screen_export!(reovim_draw_hsep_win, (win: *mut c_void) -> (), h, {
    let wref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win);
    if wref.read(reovim_state::typed_refs::win::HSEP) == 0 { return; }
    crate::grid::controller::abi::reovim_grid_grid_line_start((h.default_view().cast_mut()).cast(), end_row(h, wref));
    crate::grid::controller::abi::reovim_grid_grid_line_fill(wref.read(reovim_state::typed_refs::win::COL), end_col(h, wref), load(win, WIN_SEPARATOR_CHARS[1]), retired::reovim_screen_window_highlight(win, SEPARATOR_HL));
    crate::grid::controller::abi::reovim_grid_grid_line_flush();
});
screen_export!(reovim_draw_sep_connectors_win, (win: *mut c_void) -> (), h, {
    let wref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win);
    if crate::value::window::reovim_global_stl_height() == 0 || !(wref.read(reovim_state::typed_refs::win::HSEP) == 1 || wref.read(reovim_state::typed_refs::win::VSEP) == 1) { return; }
    let attr = retired::reovim_screen_window_highlight(win, SEPARATOR_HL);
    let bottom = wref.read(reovim_state::typed_refs::win::HSEP) == 0;
    let right = wref.read(reovim_state::typed_refs::win::VSEP) == 0;
    let mut edges = [false; 2];
    for (i, layout) in [FRAME_COL, FRAME_ROW].into_iter().enumerate() {
        let mut frame = wref.read(reovim_state::typed_refs::win::FRAME);
        loop {
            let parent = load::<*mut c_void>(frame, crate::value::window::FRAME_PARENT);
            if parent.is_null() { break; }
            if load::<u8>(parent, crate::value::window::FRAME_LAYOUT) as i32 == layout && !load::<*mut c_void>(frame, crate::value::window::FRAME_PREV).is_null() { break; }
            frame = parent;
        }
        edges[i] = load::<*mut c_void>(frame, crate::value::window::FRAME_PARENT).is_null();
    }
    let corners = SepCorner::active_corners(edges[0], edges[1], bottom, right);
    for (corner, draw) in SepCorner::ALL.into_iter().zip(corners) {
        if draw {
            let row = if corner.is_top() { wref.read(reovim_state::typed_refs::win::ROW) - 1 } else { end_row(h, wref) };
            let col = if corner.is_left() { wref.read(reovim_state::typed_refs::win::COL) - 1 } else { end_col(h, wref) };
            crate::grid::controller::abi::reovim_grid_grid_line_start((h.default_view().cast_mut()).cast(), row);
            crate::grid::controller::abi::reovim_grid_grid_line_put_schar(col, corner_connector(h, wref, corner as i32), attr);
            crate::grid::controller::abi::reovim_grid_grid_line_flush();
        }
    }
});
screen_export!(reovim_win_scroll_lines, (win: *mut c_void, row: i32, count: i32) -> (), h, {
    if !reovim_redrawing(*h.lazyredraw(), reovim_base::editor_globals::do_redraw()) || count == 0 { return; }
    let mut col = 0; let mut row_offset = 0;
    let grid = crate::grid::controller::abi::reovim_grid_grid_adjust(reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).field(reovim_state::typed_refs::win::GRIDVIEW).cast::<crate::grid::controller::View>(), &mut row_offset, &mut col);
    let width = ((*grid).cols - col).min(reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).read(reovim_state::typed_refs::win::VIEW_WIDTH));
    let height = ((*grid).rows - row_offset).min(reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).read(reovim_state::typed_refs::win::VIEW_HEIGHT));
    if row + count.wrapping_abs() >= height { return; }
    if count < 0 { crate::grid::controller::abi::reovim_grid_grid_del_lines(grid, row + row_offset, -count, height + row_offset, col, width); }
    else { crate::grid::controller::abi::reovim_grid_grid_ins_lines(grid, row + row_offset, count, height + row_offset, col, width); }
});
screen_export!(reovim_win_draw_end, (win: *mut c_void, cell: u32, margin: bool, start: i32, end: i32, highlight: i32) -> (), h, {
    debug_assert!((0..HIGHLIGHT_COUNT).contains(&highlight));
    let width = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).read(reovim_state::typed_refs::win::VIEW_WIDTH);
    let fold = reovim_compute_foldcolumn(reovim_state::typed_refs::WindowRef::from_raw_unchecked(win), 0);
    let signs = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).read(reovim_state::typed_refs::win::SIGN_WIDTH);
    for row in start..end {
        crate::grid::controller::abi::reovim_grid_grid_line_start(reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).field(reovim_state::typed_refs::win::GRIDVIEW).cast::<crate::grid::controller::View>(), row);
        let mut n = 0;
        if margin {
            if fold > 0 { n = crate::grid::controller::abi::reovim_grid_grid_line_fill(n, width.min(n + fold), SPACE, retired::reovim_screen_window_highlight(win, FOLD_HL)); }
            if signs > 0 { n = crate::grid::controller::abi::reovim_grid_grid_line_fill(n, width.min(n + signs * 2), SPACE, retired::reovim_screen_window_highlight(win, SIGN_HL)); }
            if (reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).read(reovim_state::typed_refs::win::NUMBER) != 0 || reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).read(reovim_state::typed_refs::win::RELATIVENUMBER) != 0) && !core::ffi::CStr::from_ptr((*h.compatibility()).cast()).to_bytes().contains(&b'n') {
                let number = reovim_number_width(reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)) + 1;
                n = crate::grid::controller::abi::reovim_grid_grid_line_fill(n, width.min(n + number), SPACE, retired::reovim_screen_window_highlight(win, NUMBER_HL));
            }
        }
        let attr = retired::reovim_screen_window_highlight(win, highlight);
        if n < width { crate::grid::controller::abi::reovim_grid_grid_line_put_schar(n, cell, attr); n += 1; }
        crate::grid::controller::abi::reovim_grid_grid_line_clear_end(n, width, crate::highlight::core::abi::reovim_hlcore_win_bg_attr(win), attr);
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).read(reovim_state::typed_refs::win::RIGHTLEFT) != 0 { crate::grid::controller::abi::reovim_grid_grid_line_mirror(width); }
        crate::grid::controller::abi::reovim_grid_grid_line_flush();
    }
});

fn end_search() {
    // SAFETY: `SEARCH_PROGRAM` global is live on the main editor thread.
    unsafe {
        if (*SEARCH_PROGRAM).is_null() {
            return;
        }
        crate::regex::boundaries::reovim_regex_free_program((*SEARCH_PROGRAM).cast());
        *SEARCH_PROGRAM = ptr::null_mut();
    }
}
fn recording_mode(_h: &Screen, highlight: i32) {
    // SAFETY: Option/message globals are live on the main editor thread.
    unsafe {
        if crate::options::reovim_shortmess(b'q' as i32) {
            return;
        }
        crate::message::reovim_msg_puts_hl(c"recording".as_ptr().cast(), highlight, false);
        // snprintf's %c uses the low unsigned byte, including a NUL register.
        let text = [
            b' ',
            b'@',
            reovim_base::editor_globals::reg_recording() as u8,
            0,
        ];
        crate::message::reovim_msg_puts_hl(text.as_ptr(), highlight, false);
    }
}
fn clear_mode(h: &Screen) {
    // SAFETY: Message/mode globals are live on the main editor thread.
    unsafe {
        let row = *h.message_row();
        let col = reovim_base::editor_globals::msg_col();
        crate::message::reovim_msg_ext_ui_flush();
        reovim_msg_pos_mode();
        if reovim_base::editor_globals::reg_recording() != 0 {
            recording_mode(h, MODE_HIGHLIGHT);
        }
        crate::message::reovim_msg_clr_eos();
        crate::message::reovim_msg_ext_flush_showmode();
        reovim_base::editor_globals::set_msg_col(col);
        *h.message_row() = row;
    }
}
pub fn reovim_end_search_hl() {
    end_search();
}
screen_export!(safe reovim_start_search_hl, () -> (), h, {
    if *HIGHLIGHT_SEARCH == 0 || reovim_base::editor_globals::no_hlsearch() { return; }
    end_search(); crate::search::patterns::reovim_last_pat_prog(SEARCH_MATCH.cast());
    *SEARCH_TIMEOUT = crate::profile::reovim_profile_setlimit(*REDRAW_TIME, crate::os_time::reovim_os_hrtime);
});
pub fn reovim_recording_mode(highlight: i32) {
    recording_mode(&Screen, highlight);
}
pub fn reovim_clearmode() {
    clear_mode(&Screen);
}
screen_export!(safe reovim_skip_showmode, () -> bool, h, {
    if reovim_base::editor_globals::global_busy() != 0 || reovim_base::editor_globals::msg_silent() != 0 || !reovim_redrawing(*h.lazyredraw(), reovim_base::editor_globals::do_redraw()) || (crate::input::buffer::reovim_char_avail() && !*KEY_TYPED) {
        reovim_base::editor_globals::set_redraw_mode(true); return true;
    }
    false
});
screen_export!(safe reovim_unshowmode, (force: bool) -> (), h, {
    if !reovim_redrawing(*h.lazyredraw(), reovim_base::editor_globals::do_redraw()) || (!force && crate::input::buffer::reovim_char_avail() && !*KEY_TYPED) { reovim_base::editor_globals::set_redraw_cmdline(true); }
    else { clear_mode(h); }
});
screen_export!(reovim_setcursor_mayforce, (win: *mut c_void, force: bool) -> (), h, {
    if force || reovim_redrawing(*h.lazyredraw(), reovim_base::editor_globals::do_redraw()) {
        crate::cursor::viewport::reovim_validate_cursor(win);
        let mut row = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).read(reovim_state::typed_refs::win::WROW);
        let mut col = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).read(reovim_state::typed_refs::win::WCOL);
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).read(reovim_state::typed_refs::win::RIGHTLEFT) != 0 {
            let position = field::<i32>(win, crate::value::window::host::win_cursor());
            let cursor = crate::storage::memline::reovim_ml_get_buf(reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).read(reovim_state::typed_refs::win::BUFFER).cast(), *position).add(*position.add(1) as usize);
            let width = if crate::statusline::cluster_cells(cursor) == 2 && crate::unicode::reovim_isprint(crate::utf8::reovim_utf_ptr2char(cursor), crate::value::expression::text::chartab()) { 2 } else { 1 };
            col = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).read(reovim_state::typed_refs::win::VIEW_WIDTH) - reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).read(reovim_state::typed_refs::win::WCOL) - width;
        }
        let grid = crate::grid::controller::abi::reovim_grid_grid_adjust(reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).field(reovim_state::typed_refs::win::GRIDVIEW).cast::<crate::grid::controller::View>(), &mut row, &mut col);
        if !grid.is_null() { crate::ui::reovim_ui_grid_cursor_goto((*grid).handle, row, col); }
    }
});

fn allocate_default_grid(h: &Screen) -> bool {
    let Some(_guard) = try_enter_allocating_grid() else {
        return false;
    };
    // SAFETY: Caller guarantees screen/grid globals are live; `_guard` clears `allocating_grid` on exit.
    unsafe {
        let grid = h.default_grid();
        if (!(*grid).chars.is_null() && *h.rows() == (*grid).rows && *h.columns() == (*grid).cols)
            || *h.rows() == 0
            || *h.columns() == 0
        {
            return false;
        }
        crate::grid::controller::abi::reovim_grid_grid_alloc(
            grid,
            *h.rows(),
            *h.columns(),
            true,
            true,
        );
        let mut tab_count = reovim_base::editor_globals::tab_page_click_defs_size();
        crate::statusline::reovim_stl_clear_click_defs(
            (*h.tab_click_definitions()).cast(),
            tab_count,
        );
        *h.tab_click_definitions() = crate::statusline::reovim_stl_alloc_click_defs(
            (*h.tab_click_definitions()).cast(),
            *h.columns(),
            &mut tab_count,
        )
        .cast();
        reovim_base::editor_globals::set_tab_page_click_defs_size(tab_count);
        (*grid).comp_height = *h.rows();
        (*grid).comp_width = *h.columns();
        (*grid).handle = 1;
        true
    }
}
fn clear_screen(h: &Screen) {
    // SAFETY: Default grid and redraw globals are live on the main editor thread.
    unsafe {
        crate::message::reovim_msg_check_for_delay(false);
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
            );
            row += 1;
        }
        retired::ui_call_grid_clear(1);
        crate::compositor::reovim_ui_comp_set_screen_valid(true);
        *FAST_NAMESPACE = -1;
        reovim_base::editor_globals::set_clear_cmdline(false);
        reovim_base::editor_globals::set_mode_displayed(false);
        reovim_redraw_all_later(40);
        reovim_base::editor_globals::set_cmdline_was_last_drawn(false);
        reovim_base::editor_globals::set_redraw_cmdline(true);
        reovim_base::editor_globals::set_redraw_tabline(true);
        SCREEN_FLAGS.with(|f| f.redraw_popupmenu.set(true));
        crate::popupmenu::reovim_pum_invalidate();
        let mut win = first(h);
        while !win.is_null() {
            if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::FLOATING)
            {
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .field(reovim_state::typed_refs::win::REDRAW_TYPE) = 50;
            }
            win = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::NEXT)
                .cast();
        }
        if reovim_base::editor_globals::must_redraw() == 50 {
            reovim_base::editor_globals::set_must_redraw(40);
        }
        crate::completion::reovim_compute_cmdrow();
        *h.message_row() = *COMMAND_ROW;
        reovim_base::editor_globals::set_msg_col(0);
        crate::message::reovim_msg_reset_scroll();
        reovim_base::editor_globals::set_msg_didany(false);
        reovim_base::editor_globals::set_msg_didout(false);
        if retired::reovim_screen_message_highlight() > 0
            && crate::message::reovim_msg_use_grid()
            && !(*h.message_grid()).chars.is_null()
        {
            crate::grid::controller::abi::reovim_grid_grid_invalidate(h.message_grid());
            crate::message::reovim_msg_grid_validate();
            SCREEN_FLAGS.with(|f| f.msg_grid_invalid.set(false));
            reovim_base::editor_globals::set_clear_cmdline(true);
        }
    }
}
pub fn reovim_default_grid_alloc() -> bool {
    allocate_default_grid(&Screen)
}
pub fn reovim_screenclear() {
    clear_screen(&Screen);
}

pub(crate) use reovim_screenclear as clear;

screen_export!(safe reovim_screen_resize, (width: i32, height: i32) -> (), h, {
    if reovim_base::editor_globals::updating_screen() || reovim_base::editor_globals::resizing_screen() || reovim_cmdline_number_prompt(crate::message::host::command_mode()) { return; }
    if width < 0 || height < 0 { return; }
    if *h.state() == 0x2001 || *h.state() == 0x4000 { *h.state().cast_mut() = 0x4000; return; }
    reovim_base::editor_globals::set_resizing_screen(true);
    *h.rows().cast_mut() = height; *h.columns().cast_mut() = width;
    check_size(crate::value::window::reovim_min_rows_for_all_tabpages(),MIN_COLUMNS,h);
    if !*crate::ui::ui_hf::extensions().add(4) {
        let max_height = *h.rows() - crate::value::window::control::min_rows(*crate::value::window::host::current_tab()) + 1;
        if *COMMAND_HEIGHT > 0 && *COMMAND_HEIGHT > max_height as i64 {
            *COMMAND_HEIGHT = max_height.max(1) as i64;
            *reovim_state::typed_refs::TabpageRef::from_raw_unchecked(*crate::value::window::host::current_tab()).field(reovim_state::typed_refs::tab::CH_USED) = *COMMAND_HEIGHT;
        }
        let mut tab = *crate::value::window::host::first_tab();
        while !tab.is_null() {
            if tab != *crate::value::window::host::current_tab() {
                let max_height = *h.rows() - crate::value::window::control::min_rows(tab) + 1;
                let used = reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tab).field(reovim_state::typed_refs::tab::CH_USED);
                if *used > 0 && *used > max_height as i64 { *used = max_height.max(1) as i64; }
            }
            tab = reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tab).read(reovim_state::typed_refs::tab::NEXT).cast();
        }
    }
    let height = *h.rows(); let width = *h.columns();
    *OPTION_LINES = *h.rows() as i64; *OPTION_COLUMNS = *h.columns() as i64;
    crate::ui::retired::ui_call_grid_resize(1, width as i64, height as i64);
    let mut retries = 0;
    {
        let _resizing_guard = enter_resizing_autocmd();
        while allocate_default_grid(h) {
            crate::compositor::reovim_ui_comp_set_screen_valid(false);
            if !(*h.message_grid()).chars.is_null() { SCREEN_FLAGS.with(|f| f.msg_grid_invalid.set(true)); }
            *h.redrawing_disabled() += 1;
            crate::value::window::reovim_win_new_screensize(); reovim_comp_col();
            *h.redrawing_disabled() -= 1;
            retries += 1;
            if retries > 3 { break; }
            crate::autocmd::dispatch::reovim_autocmd_apply(135, ptr::null_mut(), ptr::null_mut(), false, *crate::value::window::host::current_buf());
        }
    }
    reovim_redraw_all_later(50);
    if *h.state() != 0x3000 && *h.state() != 0x5000 { clear_screen(h); }
    if *STARTING != 2 {
        crate::value::window::reovim_maketitle(); crate::cursor::viewport::reovim_changed_line_abv_curs(); crate::cursor::viewport::reovim_invalidate_botline_win(*crate::value::window::host::current_win());
        if *h.state() == 0x3000 || *h.state() == 0x5000 || reovim_base::editor_globals::exmode_active() || ((*h.state() & 8) != 0 && *field::<bool>(crate::completion::boundary::reovim_get_cmdline_info(), *crate::options::host::cmdline_offsets().add(23))) {
            if (*h.state() & 8) != 0 { reovim_update_screen(); }
            if !(*h.message_grid()).chars.is_null() { crate::message::reovim_msg_grid_validate(); }
            crate::compositor::reovim_ui_comp_set_screen_valid(true); crate::message::reovim_repeat_message();
        } else {
            if reovim_state::typed_refs::WindowRef::from_raw_unchecked(*crate::value::window::host::current_win()).read(reovim_state::typed_refs::win::SCROLLBIND) != 0 { crate::value::normal_mode::scrollbind::reovim_do_check_scrollbind(true); }
            if (*h.state() & 8) != 0 {
                SCREEN_FLAGS.with(|f| f.redraw_popupmenu.set(false)); reovim_update_screen(); crate::completion::reovim_redrawcmdline();
                if crate::popupmenu::reovim_pum_drawn() { crate::completion::reovim_cmdline_pum_display(false); }
            } else {
                h.update_topline(reovim_state::typed_refs::WindowRef::from_raw_unchecked(*crate::value::window::host::current_win()));
                if crate::popupmenu::reovim_pum_drawn() { SCREEN_FLAGS.with(|f| f.redraw_popupmenu.set(false)); crate::input::complete::reovim_ins_compl_show_pum(); }
                reovim_update_screen();
                if reovim_redrawing(*h.lazyredraw(), reovim_base::editor_globals::do_redraw()) { reovim_setcursor(); }
            }
        }
        crate::ui::reovim_ui_flush();
    }
    reovim_base::editor_globals::set_resizing_screen(false);
});

screen_export!(safe reovim_update_screen, () -> i32, h, {
    if SCREEN_FLAGS.with(|f| f.may_intro.get()) && !retired::may_show_intro() { schedule(h, reovim_state::typed_refs::WindowRef::from_raw(*crate::value::window::host::first_win()), 40); SCREEN_FLAGS.with(|f| f.may_intro.set(false)); }
    let global_status = crate::value::window::reovim_global_stl_height() > 0;
    if SCREEN_FLAGS.with(|f| f.resizing_autocmd.get()) || (*h.default_grid()).chars.is_null() { return 0; }
    if *NEED_DIFF_REDRAW { reovim_display::diff::reovim_diff_redraw(true); }
    if !reovim_redrawing(*h.lazyredraw(), reovim_base::editor_globals::do_redraw()) || reovim_base::editor_globals::updating_screen() || reovim_cmdline_number_prompt(crate::message::host::command_mode()) { return 0; }
    let mut kind = reovim_base::editor_globals::must_redraw();
    reovim_base::editor_globals::set_must_redraw(0); reovim_base::editor_globals::set_updating_screen(true);
    *DISPLAY_TICK = (*DISPLAY_TICK).wrapping_add(1);
    if crate::grid::controller::abi::reovim_grid_schar_cache_clear_if_full() { kind = kind.max(50); }
    if *MESSAGE_DID_SCROLL { *MESSAGE_DID_SCROLL = false; reovim_base::editor_globals::set_msg_scrolled_at_flush(0); }
    if kind >= 50 || !(*h.default_grid()).valid { crate::compositor::reovim_ui_comp_set_screen_valid(false); }
    if *MESSAGE_SCROLLED != 0 || SCREEN_FLAGS.with(|f| f.msg_grid_invalid.get()) {
        reovim_base::editor_globals::set_clear_cmdline(true);
        let valid = (*h.rows() - crate::message::reovim_msg_scrollsize()).max(0);
        if !(*h.message_grid()).chars.is_null() {
            let mut i = 0;
            while i < crate::message::reovim_msg_scrollsize().min((*h.message_grid()).rows) {
                crate::grid::controller::abi::reovim_grid_grid_clear_line(h.message_grid(), *(*h.message_grid()).line_offset.add(i as usize), (*h.message_grid()).cols, (i as i64) < *COMMAND_HEIGHT);
                i += 1;
            }
        }
        (*h.message_grid()).throttled = false;
        let mut invalidated = false;
        if kind == 40 && !*crate::ui::ui_hf::extensions().add(6) && *MESSAGE_SCROLLED != 0 {
            invalidated = crate::compositor::reovim_ui_comp_set_screen_valid(false);
            let mut i = valid;
            while (i as i64) < *h.rows() as i64 - *COMMAND_HEIGHT {
                crate::grid::controller::abi::reovim_grid_grid_clear_line(h.default_grid(), *(*h.default_grid()).line_offset.add(i as usize), *h.columns(), false); i += 1;
            }
            let mut win = first(h);
            while !win.is_null() {
                if !reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).read(reovim_state::typed_refs::win::FLOATING) {
                    let wref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win);
                    if end_row(h, wref) > valid { let redraw = wref.field(reovim_state::typed_refs::win::REDRAW_TYPE); *redraw = (*redraw).max(40); }
                    if !global_status && end_row(h, wref) + wref.read(reovim_state::typed_refs::win::STATUS_HEIGHT) > valid { *wref.field(reovim_state::typed_refs::win::REDR_STATUS) = true; }
                }
                win = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).read(reovim_state::typed_refs::win::NEXT).cast();
            }
            if global_status && *h.rows() as i64 - *COMMAND_HEIGHT - 1 > valid as i64 { *reovim_state::typed_refs::WindowRef::from_raw_unchecked(*crate::value::window::host::current_win()).field(reovim_state::typed_refs::win::REDR_STATUS) = true; }
        }
        crate::message::reovim_msg_grid_set_pos(*h.rows() - *COMMAND_HEIGHT as i32, false);
        SCREEN_FLAGS.with(|f| f.msg_grid_invalid.set(false));
        if invalidated { crate::compositor::reovim_ui_comp_set_screen_valid(true); }
        *MESSAGE_SCROLLED = 0; reovim_base::editor_globals::set_msg_scrolled_at_flush(0); reovim_base::editor_globals::set_msg_grid_scroll_discount(0); *NEED_WAIT_RETURN = false;
    }
    crate::value::window::reovim_win_ui_flush(true); crate::completion::reovim_compute_cmdrow();
    let mut highlights_changed = false;
    if reovim_base::editor_globals::need_highlight_changed() { crate::highlight_group::reovim_highlight_changed(); highlights_changed = true; }
    if kind == 50 {
        clear_screen(h); crate::completion::reovim_cmdline_screen_cleared();
        if *crate::ui::ui_hf::extensions().add(4) { retired::ui_call_msg_clear(); }
        kind = 40; reovim_base::editor_globals::set_must_redraw(0);
    } else if !(*h.default_grid()).valid { crate::grid::controller::abi::reovim_grid_grid_invalidate(h.default_grid()); (*h.default_grid()).valid = true; }
    if kind == 40 && reovim_base::editor_globals::clear_cmdline() && !*crate::ui::ui_hf::extensions().add(4) {
        crate::grid::controller::abi::reovim_grid_grid_clear((h.default_view().cast_mut()).cast(), *h.rows() - *COMMAND_HEIGHT as i32, *h.rows(), 0, *h.columns(), 0);
    }
    crate::compositor::reovim_ui_comp_set_screen_valid(true);
    crate::decoration::reovim_decor_providers_start();
    if crate::highlight::core::abi::reovim_hlcore_win_check_ns_hl(ptr::null_mut()) { reovim_base::editor_globals::set_redraw_cmdline(true); reovim_base::editor_globals::set_redraw_tabline(true); }
    if reovim_base::editor_globals::clear_cmdline() { crate::message::reovim_msg_check_for_delay(false); }
    if reovim_state::typed_refs::WindowRef::from_raw_unchecked(*crate::value::window::host::current_win()).read(reovim_state::typed_refs::win::REDRAW_TYPE) < 40 {
        let win = *crate::value::window::host::current_win();
        let width = if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).read(reovim_state::typed_refs::win::NUMBER) != 0 || reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).read(reovim_state::typed_refs::win::RELATIVENUMBER) != 0 || *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).read(reovim_state::typed_refs::win::STATUSCOLUMN) != 0 { reovim_number_width(reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)) } else { 0 };
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(*crate::value::window::host::current_win()).read(reovim_state::typed_refs::win::NRWIDTH) != width { *reovim_state::typed_refs::WindowRef::from_raw_unchecked(*crate::value::window::host::current_win()).field(reovim_state::typed_refs::win::REDRAW_TYPE) = 40; }
    }
    if reovim_state::typed_refs::WindowRef::from_raw_unchecked(*crate::value::window::host::current_win()).read(reovim_state::typed_refs::win::REDRAW_TYPE) == 20 { crate::cursor::viewport::reovim_update_curswant(); }
    if reovim_base::editor_globals::redraw_tabline() || kind >= 40 {
        crate::highlight::core::abi::reovim_hlcore_update_window_hl(*crate::value::window::host::current_win(), kind >= 40);
        let mut tab = *crate::value::window::host::first_tab();
        while !tab.is_null() {
            if tab != *crate::value::window::host::current_tab() { crate::highlight::core::abi::reovim_hlcore_update_window_hl(reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tab).read(reovim_state::typed_refs::tab::CURRENT).cast(), kind >= 40); }
            tab = reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tab).read(reovim_state::typed_refs::tab::NEXT).cast();
        }
        crate::statusline::reovim_draw_tabline();
    }
    let mut win = first(h);
    while !win.is_null() {
        crate::highlight::core::abi::reovim_hlcore_update_window_hl(win, kind >= 40 || highlights_changed);
        let buffer = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).read(reovim_state::typed_refs::win::BUFFER);
        if reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer).read(reovim_state::typed_refs::buf::MOD_SET) {
            if reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer).read(reovim_state::typed_refs::buf::MOD_TICK_SYN) < *DISPLAY_TICK && crate::syntax::reovim_syntax_present(win) {
                crate::syntax::reovim_syn_stack_apply_changes(buffer);
                *reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer).field(reovim_state::typed_refs::buf::MOD_TICK_SYN) = *DISPLAY_TICK;
            }
            if reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer).read(reovim_state::typed_refs::buf::MOD_TICK_DECOR) < *DISPLAY_TICK {
                crate::decoration::reovim_decor_providers_invoke_buf(buffer);
                *reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer).field(reovim_state::typed_refs::buf::MOD_TICK_DECOR) = *DISPLAY_TICK;
            }
        }
        win = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).read(reovim_state::typed_refs::win::NEXT).cast();
    }
    let mut did_one = false; *SEARCH_PROGRAM = ptr::null_mut();
    win = first(h);
    while !win.is_null() {
        let grid = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).field(reovim_state::typed_refs::win::GRID).cast::<crate::compositor::Grid>();
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).read(reovim_state::typed_refs::win::REDRAW_TYPE) == 50 && reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).read(reovim_state::typed_refs::win::FLOATING) && !(*grid).chars.is_null() {
            crate::grid::controller::abi::reovim_grid_grid_invalidate(grid); *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).field(reovim_state::typed_refs::win::REDRAW_TYPE) = 40;
        }
        crate::highlight::core::abi::reovim_hlcore_win_check_ns_hl(win); crate::grid::controller::abi::reovim_grid_win_grid_alloc(win);
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).read(reovim_state::typed_refs::win::BORDER_REDRAW) || reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).read(reovim_state::typed_refs::win::REDRAW_TYPE) >= 40 {
            crate::grid::controller::abi::reovim_grid_grid_draw_border(reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).field(reovim_state::typed_refs::win::GRID).cast(), reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).field(reovim_state::typed_refs::win::CONFIG).cast(), field(win, crate::value::window::WIN_BORDER_ADJ), reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).read(reovim_state::typed_refs::win::BLEND) as i32, load(win, WIN_NAMESPACE_ATTRS));
        }
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).read(reovim_state::typed_refs::win::REDRAW_TYPE) != 0 {
            if !did_one { did_one = true; reovim_start_search_hl(); }
            reovim_win_update(reovim_state::typed_refs::WindowRef::from_raw_unchecked(win));
        }
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).read(reovim_state::typed_refs::win::REDR_STATUS) { crate::statusline::reovim_win_redr_winbar(win); crate::statusline::reovim_win_redr_status(win); }
        win = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).read(reovim_state::typed_refs::win::NEXT).cast();
    }
    if did_one {
        win = first(h);
        while !win.is_null() { reovim_draw_sep_connectors_win(win); win = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).read(reovim_state::typed_refs::win::NEXT).cast(); }
    }
    end_search();
    if crate::popupmenu::reovim_pum_drawn() && *MUST_REDRAW_POPUP { crate::highlight::core::abi::reovim_hlcore_win_check_ns_hl(*crate::value::window::host::current_win()); crate::popupmenu::reovim_pum_redraw(); }
    else if (*h.state() & 8) != 0 { crate::popupmenu::reovim_pum_check_clear(); }
    crate::highlight::core::abi::reovim_hlcore_win_check_ns_hl(ptr::null_mut());
    win = first(h);
    while !win.is_null() { *reovim_state::typed_refs::BufferRef::from_raw_unchecked(load(win, crate::value::window::WIN_BUFFER)).field(reovim_state::typed_refs::buf::MOD_SET) = false; win = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).read(reovim_state::typed_refs::win::NEXT).cast(); }
    reovim_base::editor_globals::set_updating_screen(false);
    if reovim_base::editor_globals::need_maketitle() != 0 { crate::value::window::reovim_maketitle(); }
    if reovim_base::editor_globals::clear_cmdline() || reovim_base::editor_globals::redraw_cmdline() || reovim_base::editor_globals::redraw_mode() { reovim_showmode(); }
    if SCREEN_FLAGS.with(|f| f.may_intro.get()) { retired::intro_message(false); }
    crate::message::reovim_repeat_message();
    crate::decoration::reovim_decor_providers_invoke_end();
    if !*crate::ui::ui_hf::extensions().add(0) { reovim_base::editor_globals::set_cmdline_was_last_drawn(false); }
    1
});

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct CursorPosition {
    pub line: i32,
    pub column: i32,
    pub additional: i32,
}
screen_export!(safe reovim_show_cursor_info_later, (force: bool) -> (), h, {
    let state = crate::input::state::reovim_get_real_state();
    let win = *crate::value::window::host::current_win();
    let position = load::<CursorPosition>(win, crate::value::window::host::win_cursor());
    let empty = (*h.state() & 0x10) == 0 && *crate::storage::memline::reovim_ml_get_buf(reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).read(reovim_state::typed_refs::win::BUFFER).cast(), position.line) == 0;
    crate::value::window::host::validate_virtual_column(*crate::value::window::host::current_win());
    let win = *crate::value::window::host::current_win();
    let position = load::<CursorPosition>(win, crate::value::window::host::win_cursor());
    let old = load::<CursorPosition>(win, WIN_STATUS_CURSOR);
    if force || position.line != old.line || position.column != old.column
        || reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).read(reovim_state::typed_refs::win::VIRTUAL_COLUMN) != reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).read(reovim_state::typed_refs::win::STL_VIRTCOL)
        || position.additional != old.additional
        || reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).read(reovim_state::typed_refs::win::TOPLINE) != reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).read(reovim_state::typed_refs::win::STL_TOPLINE)
        || reovim_state::typed_refs::BufferRef::from_raw_unchecked(load(win, crate::value::window::WIN_BUFFER)).read(reovim_state::typed_refs::buf::LINES) != reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).read(reovim_state::typed_refs::win::STL_LINE_COUNT)
        || reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).read(reovim_state::typed_refs::win::TOPFILL) != reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).read(reovim_state::typed_refs::win::STL_TOPFILL)
        || i8::from(empty) != load::<i8>(win, WIN_STATUS_EMPTY)
        || reovim_base::editor_globals::reg_recording() != reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).read(reovim_state::typed_refs::win::STL_RECORDING)
        || state != reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).read(reovim_state::typed_refs::win::STL_STATE)
        || (*crate::value::window::host::visual_active() && (reovim_base::editor_globals::visual_mode() != reovim_state::typed_refs::WindowRef::from_raw_unchecked(win).read(reovim_state::typed_refs::win::STL_VISUAL_MODE)
            || *VISUAL_POSITION != load::<CursorPosition>(win, WIN_STATUS_VISUAL_POSITION))) {
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(*crate::value::window::host::current_win()).read(reovim_state::typed_refs::win::STATUS_HEIGHT) != 0 || crate::value::window::reovim_global_stl_height() != 0 {
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(*crate::value::window::host::current_win()).field(reovim_state::typed_refs::win::REDR_STATUS) = true;
        } else { reovim_base::editor_globals::set_redraw_cmdline(true); }
        if **crate::value::window::host::winbar() != 0 || *reovim_state::typed_refs::WindowRef::from_raw_unchecked(*crate::value::window::host::current_win()).read(reovim_state::typed_refs::win::WINBAR) != 0 { *reovim_state::typed_refs::WindowRef::from_raw_unchecked(*crate::value::window::host::current_win()).field(reovim_state::typed_refs::win::REDR_STATUS) = true; }
        reovim_redraw_custom_title_later();
    }
    // Reacquire curwin for each state update after callbacks, matching the native globals.
    *field::<CursorPosition>(*crate::value::window::host::current_win(), WIN_STATUS_CURSOR) = load(*crate::value::window::host::current_win(), crate::value::window::host::win_cursor());
    *reovim_state::typed_refs::WindowRef::from_raw_unchecked(*crate::value::window::host::current_win()).field(reovim_state::typed_refs::win::STL_VIRTCOL) = reovim_state::typed_refs::WindowRef::from_raw_unchecked(*crate::value::window::host::current_win()).read(reovim_state::typed_refs::win::VIRTUAL_COLUMN);
    *field::<i8>(*crate::value::window::host::current_win(), WIN_STATUS_EMPTY) = i8::from(empty);
    *reovim_state::typed_refs::WindowRef::from_raw_unchecked(*crate::value::window::host::current_win()).field(reovim_state::typed_refs::win::STL_TOPLINE) = reovim_state::typed_refs::WindowRef::from_raw_unchecked(*crate::value::window::host::current_win()).read(reovim_state::typed_refs::win::TOPLINE);
    *reovim_state::typed_refs::WindowRef::from_raw_unchecked(*crate::value::window::host::current_win()).field(reovim_state::typed_refs::win::STL_LINE_COUNT) = reovim_state::typed_refs::BufferRef::from_raw_unchecked(load(*crate::value::window::host::current_win(), crate::value::window::WIN_BUFFER)).read(reovim_state::typed_refs::buf::LINES);
    *reovim_state::typed_refs::WindowRef::from_raw_unchecked(*crate::value::window::host::current_win()).field(reovim_state::typed_refs::win::STL_TOPFILL) = reovim_state::typed_refs::WindowRef::from_raw_unchecked(*crate::value::window::host::current_win()).read(reovim_state::typed_refs::win::TOPFILL);
    *reovim_state::typed_refs::WindowRef::from_raw_unchecked(*crate::value::window::host::current_win()).field(reovim_state::typed_refs::win::STL_RECORDING) = reovim_base::editor_globals::reg_recording();
    *reovim_state::typed_refs::WindowRef::from_raw_unchecked(*crate::value::window::host::current_win()).field(reovim_state::typed_refs::win::STL_STATE) = state;
    if *crate::value::window::host::visual_active() {
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(*crate::value::window::host::current_win()).field(reovim_state::typed_refs::win::STL_VISUAL_MODE) = reovim_base::editor_globals::visual_mode();
        *field::<CursorPosition>(*crate::value::window::host::current_win(), WIN_STATUS_VISUAL_POSITION) = *VISUAL_POSITION;
    }
});

fn translated_mode_text(_h: &Screen, text: &core::ffi::CStr) {
    // SAFETY: `text` is a valid NUL-terminated `&CStr` on the main editor thread.
    unsafe {
        crate::message::reovim_msg_puts_hl(text.as_ptr().cast(), MODE_HIGHLIGHT, false);
    }
}
screen_export!(safe reovim_showmode, () -> i32, h, {
    let mut length = 0;
    crate::message::reovim_msg_ext_ui_flush(); crate::message::reovim_msg_grid_validate();
    let do_mode = *h.show_mode_option() != 0 && reovim_base::editor_globals::msg_silent() == 0
        && ((*h.state() & (0x80 | 0x10)) != 0 || reovim_base::editor_globals::restart_edit() != 0 || *crate::value::window::host::visual_active());
    let can_show = *COMMAND_HEIGHT != 0 || *crate::ui::ui_hf::extensions().add(4);
    if (do_mode || reovim_base::editor_globals::reg_recording() != 0) && can_show {
        if reovim_skip_showmode() { return 0; }
        let saved_wait = *NEED_WAIT_RETURN;
        crate::message::reovim_msg_check_for_delay(false);
        let mut need_clear = reovim_base::editor_globals::clear_cmdline();
        if reovim_base::editor_globals::clear_cmdline() && *COMMAND_ROW < *h.rows() - 1 { crate::message::reovim_msg_clr_cmdline(); }
        reovim_msg_pos_mode();
        let highlight = MODE_HIGHLIGHT;
        *MESSAGE_NO_MORE = true;
        let saved_lines = reovim_base::editor_globals::lines_left(); reovim_base::editor_globals::set_lines_left(0);
        if do_mode {
            crate::message::reovim_msg_puts_hl(c"--".as_ptr().cast(), highlight, false);
            if !(*h.edit_submode()).is_null() && !crate::options::reovim_shortmess(b'c' as i32) {
                length = if *crate::ui::ui_hf::extensions().add(4) { i32::MAX } else { (*h.rows() - *h.message_row()) * *h.columns() - 3 };
                if !(*EDIT_SUBMODE_EXTRA).is_null() { length -= crate::statusline::string_width(*EDIT_SUBMODE_EXTRA); }
                if length > 0 {
                    if !(*EDIT_SUBMODE_PRE).is_null() { length -= crate::statusline::string_width(*EDIT_SUBMODE_PRE); }
                    if length - crate::statusline::string_width(*h.edit_submode()) > 0 {
                        if !(*EDIT_SUBMODE_PRE).is_null() { crate::message::reovim_msg_puts_hl(*EDIT_SUBMODE_PRE, highlight, false); }
                        crate::message::reovim_msg_puts_hl(*h.edit_submode(), highlight, false);
                    }
                    if !(*EDIT_SUBMODE_EXTRA).is_null() {
                        crate::message::reovim_msg_puts_hl(c" ".as_ptr().cast(), highlight, false);
                        let extra_highlight = if reovim_base::editor_globals::edit_submode_highl() < HIGHLIGHT_COUNT { reovim_base::editor_globals::edit_submode_highl() } else { highlight };
                        crate::message::reovim_msg_puts_hl(*EDIT_SUBMODE_EXTRA, extra_highlight, false);
                    }
                }
            } else {
                if (*h.state() & 0x80) != 0 { translated_mode_text(h, c" TERMINAL"); }
                else if (*h.state() & 0x200) != 0 { translated_mode_text(h, c" VREPLACE"); }
                else if (*h.state() & 0x100) != 0 { translated_mode_text(h, c" REPLACE"); }
                else if (*h.state() & 0x10) != 0 {
                    if *REVERSE_INSERT != 0 { translated_mode_text(h, c" REVERSE"); }
                    translated_mode_text(h, c" INSERT");
                } else if matches!(reovim_base::editor_globals::restart_edit(), 73 | 105 | 97 | 65) {
                    if !reovim_state::typed_refs::BufferRef::from_raw_unchecked(*crate::value::window::host::current_buf()).read(reovim_state::typed_refs::buf::TERMINAL).is_null() { translated_mode_text(h, c" (terminal)"); }
                    else { translated_mode_text(h, c" (insert)"); }
                } else if reovim_base::editor_globals::restart_edit() == b'R' as i32 { translated_mode_text(h, c" (replace)"); }
                else if reovim_base::editor_globals::restart_edit() == b'V' as i32 { translated_mode_text(h, c" (vreplace)"); }
                if (*h.state() & 0x20) != 0 {
                    if reovim_state::typed_refs::WindowRef::from_raw_unchecked(*crate::value::window::host::current_win()).read(reovim_state::typed_refs::win::ARABIC) != 0 { translated_mode_text(h, c" Arabic"); }
                    else if crate::input::digraph::reovim_get_keymap_str(*crate::value::window::host::current_win(), c" (%s)".as_ptr().cast_mut().cast(), NAME_BUFFER, NAME_BUFFER_SIZE) > 0 {
                        crate::message::reovim_msg_puts_hl(NAME_BUFFER, highlight, false);
                    }
                }
                if (*h.state() & 0x10) != 0 && *PASTE != 0 { translated_mode_text(h, c" (paste)"); }
                if *crate::value::window::host::visual_active() {
                    let selection = i32::from(*VISUAL_SELECT) * 4 + i32::from(reovim_base::editor_globals::visual_mode() == 22) * 2 + i32::from(reovim_base::editor_globals::visual_mode() == b'V' as i32);
                    let text = match selection { 0 => c" VISUAL", 1 => c" VISUAL LINE", 2 => c" VISUAL BLOCK", 4 => c" SELECT", 5 => c" SELECT LINE", _ => c" SELECT BLOCK" };
                    translated_mode_text(h, text);
                }
                crate::message::reovim_msg_puts_hl(c" --".as_ptr().cast(), highlight, false);
            }
            need_clear = true;
        }
        if reovim_base::editor_globals::reg_recording() != 0 && (*h.edit_submode()).is_null() { recording_mode(h, highlight); need_clear = true; }
        reovim_base::editor_globals::set_mode_displayed(true);
        if need_clear || reovim_base::editor_globals::clear_cmdline() || reovim_base::editor_globals::redraw_mode() { crate::message::reovim_msg_clr_eos(); }
        reovim_base::editor_globals::set_msg_didout(false);
        length = reovim_base::editor_globals::msg_col(); reovim_base::editor_globals::set_msg_col(0);
        *MESSAGE_NO_MORE = false; reovim_base::editor_globals::set_lines_left(saved_lines); *NEED_WAIT_RETURN = saved_wait;
    } else if reovim_base::editor_globals::clear_cmdline() && reovim_base::editor_globals::msg_silent() == 0 { crate::message::reovim_msg_clr_cmdline(); }
    else if reovim_base::editor_globals::redraw_mode() { reovim_msg_pos_mode(); crate::message::reovim_msg_clr_eos(); }
    crate::message::reovim_msg_ext_flush_showmode();
    if *crate::value::window::host::visual_active() { crate::value::normal_mode::showcmd::reovim_clear_showcmd(); }
    crate::statusline::reovim_redraw_ruler();
    reovim_base::editor_globals::set_redraw_cmdline(false); reovim_base::editor_globals::set_redraw_mode(false); reovim_base::editor_globals::set_clear_cmdline(false);
    length
});

pub use crate::value::abi_types::WindowLine;
/// Computes modified line ranges and invalidates cached window lines during `win_update`.
pub fn reovim_win_update_modified_range(
    win: reovim_state::typed_refs::WindowRef,
    buffer: reovim_state::typed_refs::BufferRef,
    redraw_type: &mut i32,
    rows: &mut UpdateRows,
) {
    let win = win.as_ptr();
    let buffer = buffer.as_ptr();
    let top_end = &mut rows.top_end;
    let modified_top = &mut rows.modified_top;
    let modified_bottom = &mut rows.modified_bottom;
    let top_to_modified = &mut rows.top_to_modification;
    // SAFETY: `win` and `buffer` are live typed refs on the main editor thread.
    unsafe {
        let number_width = if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::NUMBER)
            != 0
            || reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::RELATIVENUMBER)
                != 0
            || *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::STATUSCOLUMN)
                .cast_const()
                != 0
        {
            reovim_number_width(reovim_state::typed_refs::WindowRef::from_raw_unchecked(win))
        } else {
            0
        };
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::NRWIDTH)
            != number_width
        {
            *redraw_type = 40;
            crate::cursor::viewport::reovim_changed_line_abv_curs_win(win);
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .field(reovim_state::typed_refs::win::NRWIDTH) = number_width;
            return;
        }
        *modified_top = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::REDRAW_TOP);
        let bottom = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::REDRAW_BOT);
        *modified_bottom = if bottom != 0 { bottom + 1 } else { 0 };
        if reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
            .read(reovim_state::typed_refs::buf::MOD_SET)
        {
            let top = reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                .read(reovim_state::typed_refs::buf::MOD_TOP);
            if *modified_top == 0 || *modified_top > top {
                *modified_top = top;
                if crate::syntax::reovim_syntax_present(win) {
                    *modified_top = (*modified_top
                        - reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                            .read(reovim_state::typed_refs::buf::SYN_SYNC_LINEBREAKS))
                    .max(1);
                }
            }
            let bottom = reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                .read(reovim_state::typed_refs::buf::MOD_BOT);
            if *modified_bottom == 0 || *modified_bottom < bottom {
                *modified_bottom = bottom;
            }
            let program = *SEARCH_PROGRAM;
            if !program.is_null()
                && crate::regex::boundaries::reovim_regex_multiline(program.cast()) != 0
            {
                *top_to_modified = true;
            } else {
                let mut item = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::MATCH_HEAD);
                while !item.is_null() {
                    let program = load::<*const c_void>(item, MATCH_PROGRAM);
                    if !program.is_null()
                        && crate::regex::boundaries::reovim_regex_multiline(program.cast()) != 0
                    {
                        *top_to_modified = true;
                        break;
                    }
                    item = load(item, MATCH_NEXT);
                }
            }
        }
        let cursor_line = reovim_base::editor_globals::search_hl_has_cursor_lnum();
        if cursor_line > 0 {
            if *modified_top == 0 || *modified_top > cursor_line {
                *modified_top = cursor_line;
            }
            if *modified_bottom == 0 || *modified_bottom < cursor_line + 1 {
                *modified_bottom = cursor_line + 1;
            }
        }
        if *modified_top != 0 && crate::decoration_lifecycle::reovim_win_lines_concealed(win) {
            let win_ref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win);
            let init_top = win_ref.read(reovim_state::typed_refs::win::TOPLINE);
            let valid_len =
                usize::try_from(win_ref.read(reovim_state::typed_refs::win::LINES_VALID))
                    .unwrap_or(0);
            let has_foldcolumn = reovim_compute_foldcolumn(
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(win),
                0,
            ) > 0;
            let lines = window_lines_mut(win_ref, valid_len);
            let (top, bottom) = concealed_modified_bounds(
                lines,
                init_top,
                *modified_top,
                *modified_bottom,
                has_foldcolumn,
            );
            crate::fold::reovim_fold_has(win, *modified_top, modified_top, ptr::null_mut());
            *modified_top = (*modified_top).min(top);
            *modified_bottom -= 1;
            crate::fold::reovim_fold_has(win, *modified_bottom, ptr::null_mut(), modified_bottom);
            *modified_bottom += 1;
            *modified_bottom = (*modified_bottom).max(bottom);
        }
        let top = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::TOPLINE);
        if *modified_top != 0 && *modified_top < top {
            if *modified_bottom > top {
                *modified_top = top;
            } else if crate::syntax::reovim_syntax_present(win) {
                *top_end = 1;
            }
        }
    }
}

/// Computes top-row redraw bounds and concealed topline for `win_update`.
pub fn reovim_win_update_top_rows(
    win: reovim_state::typed_refs::WindowRef,
    buffer: reovim_state::typed_refs::BufferRef,
    redraw_type: &mut i32,
    top_end: &mut i32,
) -> i32 {
    let win = win.as_ptr();
    let buffer = buffer.as_ptr();
    // SAFETY: `win` and `buffer` are live typed refs on the main editor thread.
    unsafe {
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .field(reovim_state::typed_refs::win::REDRAW_TOP) = 0;
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .field(reovim_state::typed_refs::win::REDRAW_BOT) = 0;
        reovim_base::editor_globals::set_search_hl_has_cursor_lnum(0);
        if *redraw_type == 30 {
            let win_ref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win);
            let valid_len =
                usize::try_from(win_ref.read(reovim_state::typed_refs::win::LINES_VALID))
                    .unwrap_or(0);
            let upd_rows = win_ref.read(reovim_state::typed_refs::win::UPD_ROWS);
            let lines = window_lines_mut(win_ref, valid_len);
            if let Some(rows) = top_rows_for_upd(lines, upd_rows) {
                *top_end = rows;
            }
            *redraw_type = if *top_end == 0 { 40 } else { 10 };
        }
        let mut top = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::TOPLINE);
        while top
            < reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                .read(reovim_state::typed_refs::buf::LINES)
            && crate::decoration::reovim_decor_conceal_line(win, top - 1, false)
        {
            top += 1;
            crate::fold::reovim_fold_has(win, top, ptr::null_mut(), &mut top);
        }
        top
    }
}

unsafe fn window_lines_mut<'a>(
    win: reovim_state::typed_refs::WindowRef,
    len: usize,
) -> &'a mut [WindowLine] {
    if len == 0 {
        return &mut [];
    }
    // SAFETY: Caller guarantees `win` is live, `w_lines` has at least `len` entries, and no aliasing callbacks run during the borrow.
    unsafe {
        let ptr = win
            .read(reovim_state::typed_refs::win::LINES)
            .cast::<WindowLine>();
        if ptr.is_null() {
            &mut []
        } else {
            core::slice::from_raw_parts_mut(ptr, len)
        }
    }
}

fn concealed_modified_bounds(
    lines: &[WindowLine],
    init_top: i32,
    modified_top: i32,
    modified_bottom: i32,
    has_foldcolumn: bool,
) -> (i32, i32) {
    let mut top = init_top;
    let mut bottom = i32::MAX;
    for line in lines {
        if line.valid {
            if line.last_line < modified_top {
                top = line.last_line + 1;
            }
            if bottom == i32::MAX && line.line >= modified_bottom {
                bottom = line.line + i32::from(has_foldcolumn);
            }
        }
    }
    (top, bottom)
}

fn top_rows_for_upd(lines: &[WindowLine], upd_rows: i32) -> Option<i32> {
    let mut rows = 0i32;
    for line in lines {
        rows += i32::from(line.rows);
        if rows >= upd_rows {
            return Some(rows);
        }
    }
    None
}

fn shift_window_lines_down(
    lines: &mut [WindowLine],
    valid: usize,
    distance: usize,
    start_index: usize,
    clear_rows: bool,
) {
    if valid >= lines.len() || start_index > valid {
        return;
    }
    if valid >= start_index.saturating_add(distance) {
        let src_end = valid - distance;
        lines.copy_within(start_index..=src_end, start_index + distance);
        for entry in &mut lines[start_index..(start_index + distance)] {
            if clear_rows {
                entry.rows = 0;
            }
            entry.valid = false;
        }
    } else {
        for entry in &mut lines[start_index..=valid] {
            if clear_rows {
                entry.rows = 0;
            }
            entry.valid = false;
        }
    }
}

fn find_cached_topline(lines: &[WindowLine], topline: i32) -> Option<(usize, i32)> {
    let mut row = 0i32;
    for (index, line) in lines.iter().enumerate() {
        if line.valid && line.line == topline {
            return Some((index, row));
        }
        row += i32::from(line.rows);
    }
    None
}

fn compact_window_lines_from(
    lines: &mut [WindowLine],
    mut found: usize,
    scrolled_rows: i32,
    view_height: i32,
) -> (i32, i32) {
    let mut bottom_start = 0i32;
    let mut destination = 0usize;
    while found < lines.len() {
        let entry = lines[found];
        lines[destination] = entry;
        if scrolled_rows > 0 && bottom_start + scrolled_rows + i32::from(entry.rows) > view_height {
            return (bottom_start, (destination + 1) as i32);
        }
        bottom_start += i32::from(entry.rows);
        destination += 1;
        found += 1;
    }
    (bottom_start, destination as i32)
}

fn visual_redraw_row_range(
    lines: &[WindowLine],
    topline: i32,
    from: i32,
    to: i32,
    scrolled_down: bool,
    top_end: i32,
    view_height: i32,
) -> (i32, i32) {
    let mut line = topline;
    let mut index = 0usize;
    let mut row = 0i32;
    let mut middle_start = if scrolled_down { top_end } else { 0 };
    while line < from && index < lines.len() {
        let cached = lines[index];
        if cached.valid {
            middle_start += i32::from(cached.rows);
        } else if !scrolled_down {
            row += i32::from(cached.rows);
        }
        index += 1;
        if index < lines.len() && lines[index].valid {
            line = lines[index].line;
        } else {
            line += 1;
        }
    }
    row += middle_start;
    let mut middle_end = view_height;
    for cached in &lines[index..] {
        if cached.valid && cached.line > to {
            middle_end = row;
            break;
        }
        row += i32::from(cached.rows);
    }
    (middle_start, middle_end)
}

fn find_modified_bottom_span(
    lines: &[WindowLine],
    start_index: usize,
    modified_bottom: i32,
    cursor_line: i32,
) -> Option<(usize, i32, i32)> {
    let mut old_cursor_height = 0i32;
    let mut old_rows = 0i32;
    let mut source = start_index;
    while source < lines.len() {
        let cached = lines[source];
        if cached.valid && cached.line == modified_bottom {
            break;
        }
        if cached.line == cursor_line {
            old_cursor_height = i32::from(cached.rows);
        }
        old_rows += i32::from(cached.rows);
        if cached.valid && cached.last_line + 1 == modified_bottom {
            source += 1;
            while source < lines.len() && !lines[source].valid {
                old_rows += i32::from(lines[source].rows);
                source += 1;
            }
            break;
        }
        source += 1;
    }
    if source >= lines.len() {
        None
    } else {
        Some((source, old_rows, old_cursor_height))
    }
}

fn compact_modified_window_lines(
    lines: &mut [WindowLine],
    mut source: usize,
    mut destination: usize,
    mut end_row: i32,
    view_height: i32,
) -> (i32, i32) {
    while source < lines.len() {
        let cached = lines[source];
        lines[destination] = cached;
        if end_row + i32::from(cached.rows) > view_height {
            return (end_row, (destination + 1) as i32);
        }
        end_row += i32::from(cached.rows);
        destination += 1;
        source += 1;
    }
    (end_row, destination as i32)
}
/// Updates cached scroll regions (`top_end`, `middle_*`, `bottom_*`, `scrolled_down`) in `rows`.
pub fn reovim_win_update_scroll_cache(
    win: reovim_state::typed_refs::WindowRef,
    redraw_type: &mut i32,
    concealed_top: i32,
    rows: &mut UpdateRows,
) {
    let win = win.as_ptr();
    let modified_top = rows.modified_top;
    let top_end = &mut rows.top_end;
    let middle_start = &mut rows.middle_start;
    let middle_end = &mut rows.middle_end;
    let bottom_start = &mut rows.bottom_start;
    let bottom_scroll_start = &mut rows.bottom_scroll_start;
    let scrolled_down = &mut rows.scrolled_down;
    // SAFETY: `win` is a live `WindowRef` and `w_lines` includes its sentinel entry on the main thread.
    unsafe {
        let win_ref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win);
        if matches!(*redraw_type, 10 | 35 | 20 | 25)
            && !win_ref.read(reovim_state::typed_refs::win::BOTFILL)
            && !win_ref.read(reovim_state::typed_refs::win::OLD_BOTFILL)
        {
            let first_line = window_lines_mut(win_ref, 1)[0];
            if modified_top != 0
                && win_ref.read(reovim_state::typed_refs::win::TOPLINE) == modified_top
                && (!first_line.valid || concealed_top == first_line.line)
            {
                // The unchanged topline begins a modification; later changed-line scrolling handles it.
            } else if first_line.valid
                && (concealed_top < first_line.line
                    || (concealed_top == first_line.line
                        && win_ref.read(reovim_state::typed_refs::win::TOPFILL)
                            > win_ref.read(reovim_state::typed_refs::win::OLD_TOPFILL)))
            {
                let distance = if crate::decoration_lifecycle::reovim_win_lines_concealed(win) {
                    let mut count = 0;
                    let mut line = win_ref.read(reovim_state::typed_refs::win::TOPLINE);
                    while line < first_line.line {
                        count += i32::from(!crate::decoration::reovim_decor_conceal_line(
                            win,
                            line - 1,
                            false,
                        ));
                        if count >= win_ref.read(reovim_state::typed_refs::win::VIEW_HEIGHT) - 2 {
                            break;
                        }
                        crate::fold::reovim_fold_has(win, line, ptr::null_mut(), &mut line);
                        line += 1;
                    }
                    count
                } else {
                    first_line.line - win_ref.read(reovim_state::typed_refs::win::TOPLINE)
                };
                if distance < win_ref.read(reovim_state::typed_refs::win::VIEW_HEIGHT) - 2 {
                    let mut rows = crate::cursor::plines::reovim_plines_m_win(
                        win,
                        win_ref.read(reovim_state::typed_refs::win::TOPLINE),
                        first_line.line - 1,
                        win_ref.read(reovim_state::typed_refs::win::VIEW_HEIGHT),
                    );
                    if first_line.line != win_ref.read(reovim_state::typed_refs::win::TOPLINE) {
                        rows += crate::value::window::host::get_window_fill(win, first_line.line)
                            - win_ref.read(reovim_state::typed_refs::win::OLD_TOPFILL);
                    }
                    if rows != 0
                        && rows < win_ref.read(reovim_state::typed_refs::win::VIEW_HEIGHT) - 2
                    {
                        reovim_win_scroll_lines(win, 0, rows);
                        *bottom_scroll_start = 0;
                        if win_ref.read(reovim_state::typed_refs::win::LINES_VALID) != 0 {
                            *top_end = rows;
                            *scrolled_down = true;
                            let valid = win_ref.field(reovim_state::typed_refs::win::LINES_VALID);
                            *valid = (*valid + distance)
                                .min(win_ref.read(reovim_state::typed_refs::win::VIEW_HEIGHT));
                            let valid_usize = usize::try_from(*valid).unwrap_or(0);
                            let dist_usize = usize::try_from(distance).unwrap_or(0);
                            let lines = window_lines_mut(win_ref, valid_usize + 1);
                            shift_window_lines_down(lines, valid_usize, dist_usize, 0, false);
                        }
                    } else {
                        *middle_start = 0;
                    }
                } else {
                    *middle_start = 0;
                }
            } else {
                let valid_len =
                    usize::try_from(win_ref.read(reovim_state::typed_refs::win::LINES_VALID))
                        .unwrap_or(0);
                let topline = win_ref.read(reovim_state::typed_refs::win::TOPLINE);
                let found_row = find_cached_topline(window_lines_mut(win_ref, valid_len), topline);
                if let Some((found, mut row)) = found_row {
                    if first_line.line == topline {
                        row += win_ref.read(reovim_state::typed_refs::win::OLD_TOPFILL);
                    } else {
                        row += crate::value::window::host::get_window_fill(win, topline);
                    }
                    row -= win_ref.read(reovim_state::typed_refs::win::TOPFILL);
                    if row > 0 {
                        reovim_win_scroll_lines(win, 0, -row);
                        *bottom_start =
                            win_ref.read(reovim_state::typed_refs::win::VIEW_HEIGHT) - row;
                        *bottom_scroll_start = *bottom_start;
                    }
                    if (row == 0 || *bottom_start < 999) && valid_len != 0 {
                        let view_height = win_ref.read(reovim_state::typed_refs::win::VIEW_HEIGHT);
                        let (new_bottom_start, new_valid) = compact_window_lines_from(
                            window_lines_mut(win_ref, valid_len),
                            found,
                            row,
                            view_height,
                        );
                        *bottom_start = new_bottom_start;
                        *win_ref.field(reovim_state::typed_refs::win::LINES_VALID) = new_valid;
                        if crate::cursor::plines::reovim_win_may_fill(win) && *bottom_start > 0 {
                            let rows = crate::cursor::viewport::reovim_plines_correct_topline(
                                win,
                                topline,
                                core::ptr::null_mut(),
                                true,
                                core::ptr::null_mut(),
                            ) as u16;
                            window_lines_mut(win_ref, 1)[0].rows = rows;
                        }
                    }
                } else {
                    *middle_start = 0;
                }
            }
            if *middle_start == 0 {
                *middle_end = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::VIEW_HEIGHT);
            }
        } else {
            *middle_start = 0;
            *middle_end = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::VIEW_HEIGHT);
        }
        if *redraw_type == 35 {
            *middle_start = 0;
            *middle_end = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::VIEW_HEIGHT);
            *redraw_type = 40;
        }
    }
}

/// Marks visual-selection changed line ranges in `rows` for `win_update`.
pub fn reovim_win_update_visual(
    win: reovim_state::typed_refs::WindowRef,
    buffer: reovim_state::typed_refs::BufferRef,
    redraw_type: i32,
    rows: &mut UpdateRows,
) {
    let win = win.as_ptr();
    let buffer = buffer.as_ptr();
    let top_end = rows.top_end;
    let scrolled_down = rows.scrolled_down;
    let middle_start = &mut rows.middle_start;
    let middle_end = &mut rows.middle_end;
    // SAFETY: `win` and `buffer` are live typed refs on the main editor thread.
    unsafe {
        let offsets = OLD_VISUAL_FIELDS;
        let visual = crate::value::window::host::visual();
        let old_cursor = load::<i32>(win, offsets[1]);
        if (*crate::value::window::host::visual_active()
            && buffer
                == reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::value::window::host::current_win(),
                )
                .read(reovim_state::typed_refs::win::BUFFER))
            || (old_cursor != 0 && redraw_type != 40)
        {
            let mut from;
            let mut to;
            if *crate::value::window::host::visual_active() {
                let current_line = *field::<i32>(
                    *crate::value::window::host::current_win(),
                    crate::value::window::host::win_cursor(),
                );
                let old_visual_line = load::<i32>(win, offsets[2]);
                if reovim_base::editor_globals::visual_mode() != load::<u8>(win, offsets[0]) as i32
                    || redraw_type == 25
                {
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
                if reovim_base::editor_globals::visual_mode() == 22 {
                    let mut first_column = 0;
                    let mut last_column = 0;
                    let saved_flags = load::<u32>(
                        *crate::value::window::host::current_win(),
                        WINDOW_VIRTUALEDIT,
                    );
                    if reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                        *crate::value::window::host::current_win(),
                    )
                    .read(reovim_state::typed_refs::win::LINEBREAK)
                        != 0
                    {
                        *field::<u32>(
                            *crate::value::window::host::current_win(),
                            WINDOW_VIRTUALEDIT,
                        ) = VIRTUALEDIT_ALL;
                    }
                    crate::cursor::plines::reovim_getvcols(
                        win,
                        visual,
                        field(
                            *crate::value::window::host::current_win(),
                            crate::value::window::host::win_cursor(),
                        ),
                        &mut first_column,
                        &mut last_column,
                    );
                    last_column += 1;
                    *field::<u32>(
                        *crate::value::window::host::current_win(),
                        WINDOW_VIRTUALEDIT,
                    ) = saved_flags;
                    if reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                        *crate::value::window::host::current_win(),
                    )
                    .read(reovim_state::typed_refs::win::CURSWANT)
                        == i32::MAX
                    {
                        if crate::options::lifecycle::reovim_get_ve_flags(
                            *crate::value::window::host::current_win(),
                        ) & VIRTUALEDIT_BLOCK
                            != 0
                        {
                            let cursor_above = *field::<i32>(
                                *crate::value::window::host::current_win(),
                                crate::value::window::host::win_cursor(),
                            ) < (*visual).line;
                            last_column = 0;
                            let mut position = crate::value::mbyte::Position {
                                line: *field::<i32>(
                                    *crate::value::window::host::current_win(),
                                    crate::value::window::host::win_cursor(),
                                ),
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
                                        reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                                            win,
                                        )
                                        .read(reovim_state::typed_refs::win::BUFFER)
                                        .cast(),
                                        position.line,
                                    );
                                let mut column = 0;
                                crate::cursor::plines::reovim_getvvcol(
                                    win,
                                    &mut position,
                                    core::ptr::null_mut(),
                                    core::ptr::null_mut(),
                                    &mut column,
                                );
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
            from = from.max(
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::TOPLINE),
            );
            if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::VALID)
                & 32
                != 0
            {
                from = from.min(
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::BOTLINE)
                        - 1,
                );
                to = to.min(
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::BOTLINE)
                        - 1,
                );
            }
            if *middle_start > 0 {
                let win_ref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win);
                let valid_len =
                    usize::try_from(win_ref.read(reovim_state::typed_refs::win::LINES_VALID))
                        .unwrap_or(0);
                let (m_start, m_end) = visual_redraw_row_range(
                    window_lines_mut(win_ref, valid_len),
                    win_ref.read(reovim_state::typed_refs::win::TOPLINE),
                    from,
                    to,
                    scrolled_down,
                    top_end,
                    win_ref.read(reovim_state::typed_refs::win::VIEW_HEIGHT),
                );
                *middle_start = m_start;
                *middle_end = m_end;
            }
        }
        if *crate::value::window::host::visual_active()
            && buffer
                == reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::value::window::host::current_win(),
                )
                .read(reovim_state::typed_refs::win::BUFFER)
        {
            *field::<u8>(win, offsets[0]) = reovim_base::editor_globals::visual_mode() as u8;
            *field::<i32>(win, offsets[1]) = *field::<i32>(
                *crate::value::window::host::current_win(),
                crate::value::window::host::win_cursor(),
            );
            *field::<i32>(win, offsets[2]) = (*visual).line;
            *field::<i32>(win, offsets[3]) = (*visual).col;
            *field::<i32>(win, offsets[4]) =
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::value::window::host::current_win(),
                )
                .read(reovim_state::typed_refs::win::CURSWANT);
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
/// Prepares `win` for `win_update`, drawing separators and returning `false` if zero-sized.
pub fn reovim_win_update_prepare(
    win: reovim_state::typed_refs::WindowRef,
    redraw_type: i32,
) -> bool {
    let win = win.as_ptr();
    // SAFETY: `win` is a live `WindowRef` on the main editor thread.
    unsafe {
        if redraw_type >= 40 {
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .field(reovim_state::typed_refs::win::REDR_STATUS) = true;
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .field(reovim_state::typed_refs::win::LINES_VALID) = 0;
        }
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
            == 0
        {
            reovim_draw_hsep_win(win);
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .field(reovim_state::typed_refs::win::REDRAW_TYPE) = 0;
            return false;
        }
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::VIEW_WIDTH)
            == 0
        {
            reovim_draw_vsep_win(win);
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .field(reovim_state::typed_refs::win::REDRAW_TYPE) = 0;
            return false;
        }
        true
    }
}

/// Aligns `w_skipcol` for wrapped lines in `win`.
pub fn reovim_win_update_skip_column(win: reovim_state::typed_refs::WindowRef) {
    let win = win.as_ptr();
    // SAFETY: `win` is a live `WindowRef` on the main editor thread.
    unsafe {
        let _h = &Screen;
        let skip = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::SKIPCOL);
        if skip > 0 {
            let offset = crate::cursor::viewport::reovim_win_col_off(win);
            let width_first = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                - offset;
            if width_first > 0 {
                let width_next = width_first + crate::cursor::viewport::reovim_win_col_off2(win);
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .field(reovim_state::typed_refs::win::SKIPCOL) =
                    align_skip_column(skip, width_first, width_next);
            }
        }
    }
}

/// Scrolls unchanged bottom lines when modified lines changed height during `win_update`.
pub fn reovim_win_update_modified_scroll(
    win: reovim_state::typed_refs::WindowRef,
    state: &mut UpdateRows,
) {
    let win = win.as_ptr();
    let line = state.line;
    let index = state.index;
    let row = state.row;
    let modified_bottom = &mut state.modified_bottom;
    let top_end = &mut state.top_end;
    let bottom_start = &mut state.bottom_start;
    let bottom_scroll_start = &mut state.bottom_scroll_start;
    // SAFETY: `win` is a live `WindowRef` on the main editor thread.
    unsafe {
        let win_ref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win);
        let cursor_line = load::<i32>(win, crate::value::window::host::win_cursor());
        let valid_len =
            usize::try_from(win_ref.read(reovim_state::typed_refs::win::LINES_VALID)).unwrap_or(0);
        let Some((source_usize, old_rows, old_cursor_height)) = find_modified_bottom_span(
            window_lines_mut(win_ref, valid_len),
            usize::try_from(index).unwrap_or(0),
            *modified_bottom,
            cursor_line,
        ) else {
            *bottom_start = 0;
            *bottom_scroll_start = 0;
            return;
        };
        let source = source_usize as i32;
        let mut new_rows = 0;
        let mut destination = index;
        let mut current_line = line;
        while current_line < *modified_bottom {
            if reovim_base::editor_globals::dollar_vcol() >= 0
                && win == *crate::value::window::host::current_win()
                && old_cursor_height > 0
                && current_line == load::<i32>(win, crate::value::window::host::win_cursor())
            {
                new_rows += old_cursor_height;
                destination += 1;
            } else {
                let count = crate::cursor::viewport::reovim_plines_correct_topline(
                    win,
                    current_line,
                    &mut current_line,
                    true,
                    core::ptr::null_mut(),
                );
                new_rows += count;
                destination += i32::from(count > 0);
            }
            if new_rows
                > reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                    - row
                    - 2
            {
                new_rows = 9999;
                break;
            }
            current_line += 1;
        }
        let extra_rows = new_rows - old_rows;
        if extra_rows < 0 {
            if row - extra_rows
                >= reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                    - 2
            {
                *modified_bottom = i32::MAX;
            } else {
                reovim_win_scroll_lines(win, row, extra_rows);
                *bottom_start = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                    + extra_rows;
                *bottom_scroll_start = *bottom_start;
            }
        } else if extra_rows > 0 {
            if row + extra_rows
                >= reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                    - 2
            {
                *modified_bottom = i32::MAX;
            } else {
                reovim_win_scroll_lines(win, row + old_rows, extra_rows);
                *bottom_scroll_start = 0;
                if *top_end > row + old_rows {
                    *top_end += extra_rows;
                }
            }
        }
        if *modified_bottom != i32::MAX && source != destination {
            let view_height = win_ref.read(reovim_state::typed_refs::win::VIEW_HEIGHT);
            if destination < source {
                let cur_valid =
                    usize::try_from(win_ref.read(reovim_state::typed_refs::win::LINES_VALID))
                        .unwrap_or(0);
                let (end_row, new_valid) = compact_modified_window_lines(
                    window_lines_mut(win_ref, cur_valid),
                    usize::try_from(source).unwrap_or(0),
                    usize::try_from(destination).unwrap_or(0),
                    row + new_rows,
                    view_height,
                );
                *win_ref.field(reovim_state::typed_refs::win::LINES_VALID) = new_valid;
                *bottom_start = (*bottom_start).min(end_row);
            } else {
                let shift = destination - source;
                let valid = (win_ref.read(reovim_state::typed_refs::win::LINES_VALID) + shift)
                    .min(view_height);
                *win_ref.field(reovim_state::typed_refs::win::LINES_VALID) = valid;
                let valid_usize = usize::try_from(valid).unwrap_or(0);
                let shift_usize = usize::try_from(shift).unwrap_or(0);
                let index_usize = usize::try_from(index).unwrap_or(0);
                // Native cache has an extra sentinel entry at lines_valid.
                let lines = window_lines_mut(win_ref, valid_usize + 1);
                shift_window_lines_down(lines, valid_usize, shift_usize, index_usize, true);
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
impl UpdateRows {
    const fn initial() -> Self {
        Self {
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
        }
    }

    fn reset_for_statuscolumn(&mut self, topline: i32) {
        self.index = 0;
        self.row = 0;
        self.line = topline;
    }
}

fn restart_statuscolumn(
    _h: &Screen,
    win_ref: reovim_state::typed_refs::WindowRef,
    state: &mut UpdateRows,
) {
    let win = win_ref.as_ptr();
    // SAFETY: `win_ref` is a live `win_T` and `state` is caller-local.
    unsafe {
        *win_ref.field(reovim_state::typed_refs::win::REDR_STATUSCOL) = false;
        state.reset_for_statuscolumn(win_ref.read(reovim_state::typed_refs::win::TOPLINE));
        *win_ref.field(reovim_state::typed_refs::win::LINES_VALID) = 0;
        *win_ref.field(reovim_state::typed_refs::win::VALID) &= !2;
        crate::decoration::reovim_decor_redraw_reset(win, DECORATION_STATE);
        crate::decoration::reovim_decor_providers_invoke_win(win);
    }
}
/// RS-164: window-constant decoration facts for one `win_update`, so each drawn row skips
/// the virt_lines, sign and conceal_lines queries the buffer has no marks for. A kind that
/// has no marks when the update starts stays absent while rows draw, unless drawing a row can
/// run code that adds marks: an `on_line`/`on_range` provider, 'statuscolumn',
/// 'foldmethod=expr' or a closed fold's 'foldtext'. The plan stays off for those.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RenderPlan {
    win: *mut c_void,
    pub(crate) virt_lines: bool,
    pub(crate) signs: bool,
    pub(crate) conceal_lines: bool,
}

thread_local! {
    static RENDER_PLAN: core::cell::Cell<RenderPlan> = const { core::cell::Cell::new(RenderPlan::ANY) };
}

/// Unwind-safe RAII guard that resets `RENDER_PLAN` to `RenderPlan::ANY` on drop.
struct RenderPlanGuard;

impl Drop for RenderPlanGuard {
    fn drop(&mut self) {
        RenderPlan::end();
    }
}

impl RenderPlan {
    const ANY: Self = Self {
        win: ptr::null_mut(),
        virt_lines: true,
        signs: true,
        conceal_lines: true,
    };

    fn from_facts(
        win: *mut c_void,
        has_dynamic_provider: bool,
        has_statuscolumn: bool,
        has_fold_expr: bool,
        has_virt_lines: bool,
        has_signs: bool,
        has_conceal_lines: bool,
    ) -> Self {
        if has_dynamic_provider || has_statuscolumn || has_fold_expr {
            Self::ANY
        } else {
            Self {
                win,
                virt_lines: has_virt_lines,
                signs: has_signs,
                conceal_lines: has_conceal_lines,
            }
        }
    }

    /// The kinds that may have marks in `win`'s buffer; all of them outside a planned update.
    pub(crate) fn of(win: *mut c_void) -> Self {
        let plan = RENDER_PLAN.with(core::cell::Cell::get);
        if plan.win == win && !win.is_null() {
            plan
        } else {
            Self::ANY
        }
    }

    fn begin(
        win_ref: reovim_state::typed_refs::WindowRef,
        buf_ref: reovim_state::typed_refs::BufferRef,
    ) -> RenderPlanGuard {
        let win = win_ref.as_ptr();
        let buffer = buf_ref.as_ptr();
        // SAFETY: `win_ref` and `buf_ref` are live for the duration of `win_update`.
        let plan = unsafe {
            let has_dynamic_provider = crate::decoration::has_active_line_or_range_provider();
            let has_statuscolumn = *win_ref
                .read(reovim_state::typed_refs::win::STATUSCOLUMN)
                .cast_const()
                != 0;
            let has_fold_expr = crate::fold::reovim_fold_method_expr(win);
            if has_dynamic_provider || has_statuscolumn || has_fold_expr {
                Self::ANY
            } else {
                let meta = |kind| crate::decoration_retired::meta_total(buffer, kind) > 0;
                Self::from_facts(
                    win,
                    false,
                    false,
                    false,
                    meta(1),
                    meta(2) || meta(3),
                    meta(4) || crate::decoration::has_active_conceal_line_provider(),
                )
            }
        };
        RENDER_PLAN.with(|cell| cell.set(plan));
        RenderPlanGuard
    }

    pub(crate) fn end() {
        RENDER_PLAN.with(|cell| cell.set(Self::ANY));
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
) {
    unsafe {
        let h = &Screen;
        // This state is caller-local; callbacks cannot alias it through native globals.
        let state = &mut *state;
        if restart {
            restart_statuscolumn(
                h,
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(win),
                state,
            );
        }
        loop {
            if state.row
                == reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
            {
                state.did_line = true;
                break;
            }
            if state.line
                > reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                    .read(reovim_state::typed_refs::buf::LINES)
            {
                state.eof = true;
                break;
            }
            let win_ref = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win);
            let idx = state.index as usize;
            state.start_row = state.row;
            let redraw = state.row < state.top_end
                || (state.row >= state.middle_start && state.row < state.middle_end)
                || state.top_to_modification
                || state.index >= win_ref.read(reovim_state::typed_refs::win::LINES_VALID)
                || state.row + i32::from(window_lines_mut(win_ref, idx + 1)[idx].rows)
                    > state.bottom_start
                || (state.modified_top != 0
                    && (state.line == state.modified_top
                        || (state.line >= state.modified_top
                            && (state.line < state.modified_bottom
                                || state.did_update == 3
                                || (state.did_update == 2
                                    && crate::syntax::reovim_syntax_present(win)
                                    && ((crate::fold::reovim_fold_method_syntax(win)
                                        && crate::fold::reovim_fold_any(win) != 0)
                                        || crate::syntax::reovim_syntax_check_changed(
                                            state.line,
                                        )))
                                || (!reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                                    .read(reovim_state::typed_refs::win::MATCH_HEAD)
                                    .is_null()
                                    && reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                                        buffer,
                                    )
                                    .read(reovim_state::typed_refs::buf::MOD_SET)
                                    && reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                                        buffer,
                                    )
                                    .read(reovim_state::typed_refs::buf::MOD_XLINES)
                                        != 0)))))
                || state.line
                    == reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::CURSORLINE_ROW)
                || state.line
                    == reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::LAST_CURSORLINE);
            if redraw {
                if state.line == state.modified_top {
                    state.top_to_modification = false;
                }
                let fold = if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::CURSORLINE)
                    != 0
                    && state.line == load::<i32>(win, crate::value::window::host::win_cursor())
                {
                    *cursor_fold
                } else {
                    fold_info_direct(
                        reovim_state::typed_refs::WindowRef::from_raw_unchecked(win),
                        state.line,
                    )
                };
                if fold.lines > 0 {
                    // 'foldtext' runs code that may add marks.
                    RenderPlan::end();
                }
                let plan = RenderPlan::of(win);
                let concealed = plan.conceal_lines
                    && crate::decoration::reovim_decor_conceal_line(win, state.line - 1, false);
                if concealed && crate::cursor::plines::reovim_win_get_fill(win, state.line) == 0 {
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
                    reovim_win_update_modified_scroll(win_ref, state);
                }
                if fold.lines == 0
                    && state.index < win_ref.read(reovim_state::typed_refs::win::LINES_VALID)
                    && {
                        let cached = window_lines_mut(win_ref, idx + 1)[idx];
                        cached.valid
                            && cached.line == state.line
                            && state.line > win_ref.read(reovim_state::typed_refs::win::TOPLINE)
                            && (*h.display_flags() & (DISPLAY_LASTLINE | DISPLAY_TRUNCATE)) == 0
                            && state.start_row + i32::from(cached.rows)
                                > win_ref.read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                    }
                    && crate::cursor::plines::reovim_win_get_fill(win, state.line) == 0
                {
                    state.row = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                        + 1;
                } else {
                    crate::matches::abi::reovim_match_prepare_search_hl(
                        reovim_state::typed_refs::WindowRef::from_raw_unchecked(win),
                        &mut *SEARCH_HIGHLIGHT,
                        state.line,
                    );
                    if state.syntax_last != 0
                        && state.syntax_last + 1 < state.line
                        && crate::syntax::reovim_syntax_present(win)
                    {
                        crate::syntax::reovim_syntax_end_parsing(win, state.syntax_last + 1);
                    }
                    let display_buffer_line = !concealed
                        && (fold.lines == 0
                            || *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                                .read(reovim_state::typed_refs::win::FOLDTEXT)
                                .cast_const()
                                == 0);
                    state.row = retired::reovim_screen_draw_line(
                        win,
                        state.line,
                        state.start_row,
                        reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                            .read(reovim_state::typed_refs::win::VIEW_HEIGHT),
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
                    {
                        let cached = &mut window_lines_mut(win_ref, idx + 1)[idx];
                        cached.folded = fold.lines > 0;
                        cached.fold_end = last_line;
                        cached.last_line = last_line;
                    }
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
                        ) > 0;
                    while !virtual_below
                        && plan.conceal_lines
                        && window_lines_mut(win_ref, idx + 1)[idx].last_line
                            < reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                                .read(reovim_state::typed_refs::buf::LINES)
                        && crate::decoration::reovim_decor_conceal_line(
                            win,
                            window_lines_mut(win_ref, idx + 1)[idx].last_line,
                            false,
                        )
                    {
                        let mut last = window_lines_mut(win_ref, idx + 1)[idx].last_line + 1;
                        crate::fold::reovim_fold_has(win, last, ptr::null_mut(), &mut last);
                        window_lines_mut(win_ref, idx + 1)[idx].last_line = last;
                    }
                }
                {
                    let cached = &mut window_lines_mut(win_ref, idx + 1)[idx];
                    cached.line = state.line;
                    cached.valid = true;
                }
                let cursor_line = win == *crate::value::window::host::current_win()
                    && state.line == load::<i32>(win, crate::value::window::host::win_cursor());
                if state.row > win_ref.read(reovim_state::typed_refs::win::VIEW_HEIGHT) {
                    if reovim_base::editor_globals::dollar_vcol() == -1 || !cursor_line {
                        let size =
                            crate::cursor::plines::reovim_plines_win(win, state.line, true) as u16;
                        window_lines_mut(win_ref, idx + 1)[idx].rows = size;
                    }
                    state.index += 1;
                    break;
                }
                if reovim_base::editor_globals::dollar_vcol() == -1 || !cursor_line {
                    window_lines_mut(win_ref, idx + 1)[idx].rows =
                        (state.row - state.start_row) as u16;
                }
                state.line = window_lines_mut(win_ref, idx + 1)[idx].last_line + 1;
                state.index += 1;
            } else {
                if (reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::NUMBER)
                    != 0
                    && state.modified_top != 0
                    && state.line >= state.modified_bottom
                    && reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                        .read(reovim_state::typed_refs::buf::MOD_SET)
                    && reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                        .read(reovim_state::typed_refs::buf::MOD_XLINES)
                        != 0)
                    || (reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::RELATIVENUMBER)
                        != 0
                        && reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                            .read(reovim_state::typed_refs::win::LAST_CURSOR_LNUM_RNU)
                            != load::<i32>(win, crate::value::window::host::win_cursor()))
                {
                    let fold = if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::CURSORLINE)
                        != 0
                        && state.line == load::<i32>(win, crate::value::window::host::win_cursor())
                    {
                        *cursor_fold
                    } else {
                        fold_info_direct(
                            reovim_state::typed_refs::WindowRef::from_raw_unchecked(win),
                            state.line,
                        )
                    };
                    retired::reovim_screen_draw_line(
                        win,
                        state.line,
                        state.start_row,
                        win_ref.read(reovim_state::typed_refs::win::VIEW_HEIGHT),
                        i32::from(window_lines_mut(win_ref, idx + 1)[idx].rows),
                        false,
                        spell,
                        fold,
                        true,
                    );
                }
                state.row += i32::from(window_lines_mut(win_ref, idx + 1)[idx].rows);
                state.index += 1;
                if state.row > win_ref.read(reovim_state::typed_refs::win::VIEW_HEIGHT) {
                    break;
                }
                state.line = window_lines_mut(win_ref, idx + 1)[idx].last_line + 1;
                state.did_update = 1;
                *field::<i32>(spell, SPELL_CAPITAL_LINE) = 0;
            }
            if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::REDR_STATUSCOL)
            {
                restart_statuscolumn(
                    h,
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(win),
                    state,
                );
                continue;
            }
            if state.line
                > reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                    .read(reovim_state::typed_refs::buf::LINES)
            {
                state.eof = true;
                break;
            }
        }
    }
}

/// Finalizes bottom rows and empty-line fills for `win_update`; returns `true` to restart.
pub fn reovim_win_update_bottom(
    win: reovim_state::typed_refs::WindowRef,
    buffer: reovim_state::typed_refs::BufferRef,
    state: &mut UpdateRows,
    old_bottom: &mut i32,
) -> bool {
    let win_ref = win;
    let win = win.as_ptr();
    let buffer = buffer.as_ptr();
    // SAFETY: `win` and `buffer` are live typed refs on the main editor thread.
    unsafe {
        let h = &Screen;
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .field(reovim_state::typed_refs::win::LAST_CURSORLINE) =
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::CURSORLINE_ROW);
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .field(reovim_state::typed_refs::win::LAST_CURSOR_LNUM_RNU) =
            if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::RELATIVENUMBER)
                != 0
            {
                load(win, crate::value::window::host::win_cursor())
            } else {
                0
            };
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .field(reovim_state::typed_refs::win::LINES_VALID) =
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::LINES_VALID)
                .max(state.index);
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .field(reovim_state::typed_refs::win::DISPLAY_TICK) = *DISPLAY_TICK;
        if state.syntax_last != 0 && crate::syntax::reovim_syntax_present(win) {
            crate::syntax::reovim_syntax_end_parsing(win, state.syntax_last + 1);
        }
        *old_bottom = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::BOTLINE);
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .field(reovim_state::typed_refs::win::EMPTY_ROWS) = 0;
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .field(reovim_state::typed_refs::win::FILLER_ROWS) = 0;
        if !state.eof && !state.did_line {
            let attribute = crate::highlight::core::abi::reovim_hlcore_hl_combine_attr(
                crate::highlight::core::abi::reovim_hlcore_win_bg_attr(win),
                retired::reovim_screen_window_highlight(win, AT_HIGHLIGHT),
            );
            if state.line
                == reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::TOPLINE)
            {
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .field(reovim_state::typed_refs::win::BOTLINE) = state.line + 1;
            } else if crate::cursor::plines::reovim_win_get_fill(win, state.line)
                >= reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                    - state.start_row
            {
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .field(reovim_state::typed_refs::win::BOTLINE) = state.line;
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .field(reovim_state::typed_refs::win::FILLER_ROWS) =
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                        - state.start_row;
            } else if *h.display_flags() & DISPLAY_TRUNCATE != 0 {
                crate::grid::controller::abi::reovim_grid_grid_line_start(
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .field(reovim_state::typed_refs::win::GRIDVIEW)
                        .cast::<crate::grid::controller::View>(),
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                        - 1,
                );
                crate::grid::controller::abi::reovim_grid_grid_line_fill(
                    0,
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                        .min(3),
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::FILL_LASTLINE),
                    attribute,
                );
                crate::grid::controller::abi::reovim_grid_grid_line_fill(
                    3,
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::VIEW_WIDTH),
                    SPACE,
                    attribute,
                );
                crate::grid::controller::abi::reovim_grid_grid_line_flush();
                h.set_empty_rows(win_ref, state.start_row);
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .field(reovim_state::typed_refs::win::BOTLINE) = state.line;
            } else if *h.display_flags() & DISPLAY_LASTLINE != 0 {
                crate::grid::controller::abi::reovim_grid_grid_line_start(
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .field(reovim_state::typed_refs::win::GRIDVIEW)
                        .cast::<crate::grid::controller::View>(),
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                        - 1,
                );
                let width = if crate::grid::controller::abi::reovim_grid_grid_line_getchar(
                    (reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                        - 3)
                    .max(0),
                    ptr::null_mut(),
                ) as i32
                    == 0
                {
                    4
                } else {
                    3
                };
                crate::grid::controller::abi::reovim_grid_grid_line_fill(
                    (reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::VIEW_WIDTH)
                        - width)
                        .max(0),
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::VIEW_WIDTH),
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::FILL_LASTLINE),
                    attribute,
                );
                crate::grid::controller::abi::reovim_grid_grid_line_flush();
                h.set_empty_rows(win_ref, state.start_row);
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .field(reovim_state::typed_refs::win::BOTLINE) = state.line;
            } else {
                reovim_win_draw_end(
                    win,
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::FILL_LASTLINE),
                    true,
                    state.start_row,
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::VIEW_HEIGHT),
                    AT_HIGHLIGHT,
                );
                h.set_empty_rows(win_ref, state.start_row);
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .field(reovim_state::typed_refs::win::BOTLINE) = state.line;
            }
        } else {
            if state.eof {
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .field(reovim_state::typed_refs::win::BOTLINE) =
                    reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                        .read(reovim_state::typed_refs::buf::LINES)
                        + 1;
                let fill = crate::cursor::plines::reovim_win_get_fill(
                    win,
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::BOTLINE),
                );
                if fill > 0
                    && !reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::BOTFILL)
                    && state.row
                        < reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                            .read(reovim_state::typed_refs::win::VIEW_HEIGHT)
                {
                    let fold = FoldInfo {
                        line: 0,
                        level: 0,
                        low_level: 0,
                        lines: 0,
                    };
                    state.row = retired::reovim_screen_draw_line(
                        win,
                        reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                            .read(reovim_state::typed_refs::win::BOTLINE),
                        state.row,
                        reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                            .read(reovim_state::typed_refs::win::VIEW_HEIGHT),
                        0,
                        false,
                        ptr::null_mut(),
                        fold,
                        false,
                    );
                    if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::REDR_STATUSCOL)
                    {
                        state.eof = false;
                        return true;
                    }
                }
            } else if reovim_base::editor_globals::dollar_vcol() == -1
                || win != *crate::value::window::host::current_win()
            {
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .field(reovim_state::typed_refs::win::BOTLINE) = state.line;
            }
            let mut last_line = state.bottom_scroll_start;
            if state.middle_end >= state.row {
                last_line = last_line.min(state.middle_start);
            }
            if state.modified_bottom
                > reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                    .read(reovim_state::typed_refs::buf::LINES)
            {
                last_line = 0;
            }
            reovim_win_draw_end(
                win,
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::FILL_EOB),
                false,
                last_line.max(state.row),
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::VIEW_HEIGHT),
                EOB_HIGHLIGHT,
            );
            h.set_empty_rows(win_ref, state.row);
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
/// Redraws a single window `win`.
pub fn reovim_win_update(win_ref: reovim_state::typed_refs::WindowRef) {
    let win = win_ref.as_ptr();
    // SAFETY: `win_ref` is a live `WindowRef` on the main editor thread.
    unsafe {
        let h = &Screen;
        // GridView's first field is its ScreenGrid target.
        if win_ref
            .field(reovim_state::typed_refs::win::GRIDVIEW)
            .cast::<*mut crate::compositor::Grid>()
            .read()
            == h.default_grid()
            && win_ref.read(reovim_state::typed_refs::win::COL) >= *h.columns()
        {
            return;
        }
        let mut rows = UpdateRows::initial();
        let mut redraw_type = win_ref.read(reovim_state::typed_refs::win::REDRAW_TYPE);
        if !reovim_win_update_prepare(win_ref, redraw_type) {
            return;
        }
        let buffer = win_ref.read(reovim_state::typed_refs::win::BUFFER);
        let buf_ref = reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer);
        let saved_interrupt = *h.interrupted();
        *h.interrupted() = false;
        let mut timeout =
            crate::profile::reovim_profile_setlimit(*REDRAW_TIME, crate::os_time::reovim_os_hrtime);
        crate::syntax::reovim_syn_set_timeout(&mut timeout);
        (*WINDOW_EXTMARKS).size = 0;
        crate::decoration::reovim_decor_redraw_reset(win, DECORATION_STATE);
        crate::decoration::reovim_decor_providers_invoke_win(win);
        let _render_plan_guard = RenderPlan::begin(
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(win),
            reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer),
        );
        let terminal = reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
            .read(reovim_state::typed_refs::buf::TERMINAL);
        if !terminal.is_null() && retired::terminal_suspended(terminal) {
            let last = reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
                .read(reovim_state::typed_refs::buf::LINES)
                - 1;
            crate::decoration::reovim_decor_range_add_virt(
                DECORATION_STATE,
                last,
                0,
                last,
                0,
                suspended_text(),
                false,
            );
        }
        let mut window = first(h);
        while !window.is_null() {
            if reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .read(reovim_state::typed_refs::win::BUFFER)
                == reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::BUFFER)
                && reovim_win_redraw_signcols(
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(window),
                )
            {
                crate::cursor::viewport::reovim_changed_line_abv_curs_win(window);
                reovim_redraw_later(window, 40);
            }
            window = reovim_state::typed_refs::WindowRef::from_raw_unchecked(window)
                .read(reovim_state::typed_refs::win::NEXT)
                .cast();
        }
        *reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
            .field(reovim_state::typed_refs::buf::SIGNCOLS_LAST_MAX) =
            load(buffer, crate::decoration::Decorations.buf_sign_max());
        h.validate_virtual_column(win_ref);
        redraw_type = win_ref.read(reovim_state::typed_refs::win::REDRAW_TYPE);
        crate::matches::abi::reovim_match_init_search_hl(win_ref, &mut *SEARCH_HIGHLIGHT);
        reovim_win_update_skip_column(win_ref);
        let number_width_before = win_ref.read(reovim_state::typed_refs::win::NRWIDTH);
        reovim_win_update_modified_range(win_ref, buf_ref, &mut redraw_type, &mut rows);
        let concealed_topline =
            reovim_win_update_top_rows(win_ref, buf_ref, &mut redraw_type, &mut rows.top_end);
        reovim_win_update_scroll_cache(win_ref, &mut redraw_type, concealed_topline, &mut rows);
        reovim_win_update_visual(win_ref, buf_ref, redraw_type, &mut rows);
        let mut cursor_fold = FoldInfo {
            line: 0,
            level: 0,
            low_level: 0,
            lines: 0,
        };
        reovim_win_update_cursorline(win_ref, &mut cursor_fold);
        if win == *crate::value::window::host::current_win() {
            let used = reovim_conceal_cursor_line(win_ref);
            SCREEN_FLAGS.with(|f| f.conceal_cursor_used.set(used));
        }
        crate::highlight::core::abi::reovim_hlcore_win_check_ns_hl(win);
        let mut spell = SpellVars::default();
        rows.line = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::TOPLINE);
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
            );
            if !reovim_win_update_bottom(win_ref, buf_ref, &mut rows, &mut old_bottom) {
                break;
            }
            restart = true;
        }
        if reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::REDRAW_TYPE)
            >= 30
        {
            reovim_draw_vsep_win(win);
            reovim_draw_hsep_win(win);
        }
        crate::syntax::reovim_syn_set_timeout(ptr::null_mut());
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .field(reovim_state::typed_refs::win::REDRAW_TYPE) = 0;
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .field(reovim_state::typed_refs::win::OLD_TOPFILL) =
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::TOPFILL);
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .field(reovim_state::typed_refs::win::OLD_BOTFILL) =
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::BOTFILL);
        let mut index = 0;
        while index < (*WINDOW_EXTMARKS).size {
            let mark = *(*WINDOW_EXTMARKS).items.add(index);
            retired::reovim_screen_send_window_extmark(
                load(
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .field(reovim_state::typed_refs::win::GRID)
                        .cast(),
                    crate::value::window::GRID_HANDLE,
                ),
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::HANDLE),
                mark.namespace,
                mark.mark,
                mark.row,
                mark.column,
            );
            index += 1;
        }
        if reovim_base::editor_globals::dollar_vcol() == -1
            || win != *crate::value::window::host::current_win()
        {
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .field(reovim_state::typed_refs::win::VALID) |= 32;
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .field(reovim_state::typed_refs::win::VIEWPORT_INVALID) = true;
            if win == *crate::value::window::host::current_win()
                && reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::BOTLINE)
                    != old_bottom
                && let Some(_recursive_guard) = try_enter_recursive_update()
            {
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::value::window::host::current_win(),
                )
                .field(reovim_state::typed_refs::win::VALID) &= !128;
                let curwin = reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::value::window::host::current_win(),
                );
                h.update_topline(curwin);
                if reovim_base::editor_globals::must_redraw() != 0 {
                    let modified = reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                        *crate::value::window::host::current_buf(),
                    )
                    .read(reovim_state::typed_refs::buf::MOD_SET);
                    *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                        *crate::value::window::host::current_buf(),
                    )
                    .field(reovim_state::typed_refs::buf::MOD_SET) = false;
                    crate::cursor::viewport::scroll::reovim_curs_columns(
                        *crate::value::window::host::current_win(),
                        1,
                    );
                    reovim_win_update(reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                        *crate::value::window::host::current_win(),
                    ));
                    reovim_base::editor_globals::set_must_redraw(0);
                    *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                        *crate::value::window::host::current_buf(),
                    )
                    .field(reovim_state::typed_refs::buf::MOD_SET) = modified;
                }
            }
        }
        let terminal = reovim_state::typed_refs::BufferRef::from_raw_unchecked(buffer)
            .read(reovim_state::typed_refs::buf::TERMINAL);
        if number_width_before
            != reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                .read(reovim_state::typed_refs::win::NRWIDTH)
            && !terminal.is_null()
        {
            crate::value::window::eval_retired::reovim_window_terminal_size(terminal);
        }
        if !*h.interrupted() {
            *h.interrupted() = saved_interrupt;
        }
    }
}

// Both widths are positive: win_col_off2 adds a nonnegative number-column width.
fn align_skip_column(skip: i32, first: i32, continuation: i32) -> i32 {
    if skip < first {
        0
    } else {
        first + (skip - first) / continuation * continuation
    }
}
/// Clamps global `Rows` and `Columns` against `(min_rows, min_columns)`.
pub fn reovim_check_screensize(min_rows: i32, min_columns: i32) {
    check_size(min_rows, min_columns, &Screen);
}
/// Reports whether the command-line number prompt is currently active.
pub fn reovim_cmdline_number_prompt(mode: i32) -> bool {
    // SAFETY: Cmdline info and UI extension globals are live on the main editor thread.
    unsafe {
        let h = &Screen;
        !*crate::ui::ui_hf::extensions().add(4)
            && *h.state() & mode != 0
            && !(*field::<*mut bool>(
                crate::completion::boundary::reovim_get_cmdline_info(),
                *crate::options::host::cmdline_offsets().add(24),
            ))
            .is_null()
    }
}
screen_export!(safe reovim_msg_pos_mode, () -> (), h, { reovim_base::editor_globals::set_msg_col(0);*h.message_row()=*h.rows()-1; });
/// Reports whether screen redrawing is currently permitted.
pub fn reovim_redrawing(lazy: i32, redraw: bool) -> bool {
    // SAFETY: Main-thread redrawing globals and input buffer state are initialized.
    unsafe {
        let h = &Screen;
        *h.redrawing_disabled() == 0
            && !(lazy != 0 && crate::input::buffer::reovim_char_avail() && !*KEY_TYPED && !redraw)
    }
}
screen_export!(safe reovim_setcursor, () -> (), h, { reovim_setcursor_mayforce(*crate::value::window::host::current_win(),false); });
screen_export!(safe reovim_status_redraw_curbuf, () -> (), h, { reovim_status_redraw_buf(reovim_state::typed_refs::BufferRef::from_raw_unchecked(*crate::value::window::host::current_buf())); });

fn check_size(minimum: i32, min_columns: i32, h: &Screen) {
    // SAFETY: Global `Rows` and `Columns` pointers are live on the main editor thread.
    unsafe {
        *h.rows().cast_mut() = (*h.rows()).max(minimum).min(1000);
        *h.columns().cast_mut() = (*h.columns()).clamp(min_columns, 10000);
    }
}

impl Screen {
    #[inline]
    pub(crate) fn validate_virtual_column(&self, win: reovim_state::typed_refs::WindowRef) {
        // SAFETY: `win` is a live `WindowRef` on the main editor thread.
        unsafe { crate::cursor::viewport::reovim_validate_virtcol(win.as_ptr()) }
    }
    #[inline]
    pub(crate) fn set_empty_rows(&self, win: reovim_state::typed_refs::WindowRef, row: i32) {
        // SAFETY: `win` is a live `WindowRef` on the main editor thread.
        unsafe { crate::cursor::viewport::reovim_set_empty_rows(win.as_ptr(), row) }
    }
    #[inline]
    pub(crate) fn update_topline(&self, win: reovim_state::typed_refs::WindowRef) {
        // SAFETY: `win` is a live `WindowRef` on the main editor thread.
        unsafe { crate::cursor::viewport::scroll::reovim_update_topline(win.as_ptr()) }
    }
}

pub(crate) use reovim_default_grid_alloc as default_grid_alloc;
pub(crate) use reovim_redraw_buf_line_later as redraw_buf_line_later;
pub(crate) use reovim_redraw_later as redraw_later;
pub(crate) use reovim_redraw_statuslines as redraw_statuslines;
pub(crate) use reovim_screenclear as screenclear;
pub(crate) use reovim_setcursor as setcursor;
pub(crate) use reovim_show_cursor_info_later as show_cursor_info_later;
pub(crate) use reovim_showmode as showmode;
pub(crate) use reovim_status_redraw_buf as status_redraw_buf;
pub(crate) use reovim_unshowmode as unshowmode;
pub(crate) use reovim_update_screen as update_screen;
mod consts;
pub mod retired;
pub mod upcall_exports;
pub(crate) use consts::*;

#[cfg(test)]
mod tests {
    use super::{align_skip_column, conceal_cursor_mode_matches, should_cursorline_standout};

    #[test]
    fn conceal_cursor_matches_active_mode_flags() {
        assert!(!conceal_cursor_mode_matches(b"", 0, 1));
        assert!(conceal_cursor_mode_matches(b"nv", 2, 1));
        assert!(!conceal_cursor_mode_matches(b"ni", 2, 1));
        assert!(conceal_cursor_mode_matches(b"i", 0, 0x10));
        assert!(conceal_cursor_mode_matches(b"n", 0, 1));
        assert!(conceal_cursor_mode_matches(b"c", 0, 8));
        assert!(!conceal_cursor_mode_matches(b"nvic", 0, 0));
    }

    #[test]
    fn cursorline_standout_respects_cursorline_and_conceal() {
        assert!(should_cursorline_standout(true, false, 0, true));
        assert!(should_cursorline_standout(false, true, 2, false));
        assert!(!should_cursorline_standout(false, true, 2, true));
        assert!(!should_cursorline_standout(false, true, 0, false));
        assert!(!should_cursorline_standout(false, false, 2, false));
    }

    #[test]
    fn align_skip_column_adjusts_wrapped_offsets() {
        assert_eq!(align_skip_column(0, 10, 8), 0);
        assert_eq!(align_skip_column(10, 10, 8), 10);
        assert_eq!(align_skip_column(18, 10, 8), 18);
    }

    #[test]
    fn align_skip_column_matches_wrapped_row_boundaries() {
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

    #[test]
    fn screen_flag_guards_prevent_reentrancy_and_clear_on_drop() {
        let g1 = super::try_enter_allocating_grid().expect("first enter succeeds");
        assert!(super::try_enter_allocating_grid().is_none());
        drop(g1);
        assert!(super::try_enter_allocating_grid().is_some());

        let r1 = super::try_enter_recursive_update().expect("first recursive enter succeeds");
        assert!(super::try_enter_recursive_update().is_none());
        drop(r1);
        assert!(super::try_enter_recursive_update().is_some());

        assert!(!super::SCREEN_FLAGS.with(|f| f.resizing_autocmd.get()));
        let rg = super::enter_resizing_autocmd();
        assert!(super::SCREEN_FLAGS.with(|f| f.resizing_autocmd.get()));
        drop(rg);
        assert!(!super::SCREEN_FLAGS.with(|f| f.resizing_autocmd.get()));
    }

    fn make_wl(line: i32, last_line: i32, rows: u16, valid: bool) -> super::WindowLine {
        super::WindowLine {
            line,
            rows,
            valid,
            folded: false,
            fold_end: 0,
            last_line,
        }
    }

    #[test]
    fn sep_corner_connector_indices_and_active_corners() {
        use super::{SepAxis, SepCorner};
        assert_eq!(SepCorner::from_raw(0), SepCorner::TopLeft);
        assert_eq!(SepCorner::from_raw(1), SepCorner::TopRight);
        assert_eq!(SepCorner::from_raw(2), SepCorner::BottomLeft);
        assert_eq!(SepCorner::from_raw(3), SepCorner::BottomRight);

        assert!(SepCorner::TopLeft.searches_before(SepAxis::Horizontal));
        assert!(SepCorner::BottomLeft.searches_before(SepAxis::Horizontal));
        assert!(!SepCorner::TopRight.searches_before(SepAxis::Horizontal));
        assert!(SepCorner::TopLeft.searches_before(SepAxis::Vertical));
        assert!(SepCorner::TopRight.searches_before(SepAxis::Vertical));
        assert!(!SepCorner::BottomLeft.searches_before(SepAxis::Vertical));

        for corner in SepCorner::ALL {
            assert_eq!(corner.connector_char_index(true, true), 2);
        }
        assert_eq!(SepCorner::TopLeft.connector_char_index(true, false), 3);
        assert_eq!(SepCorner::BottomLeft.connector_char_index(true, false), 3);
        assert_eq!(SepCorner::TopRight.connector_char_index(true, false), 4);
        assert_eq!(SepCorner::BottomRight.connector_char_index(true, false), 4);
        assert_eq!(SepCorner::TopLeft.connector_char_index(false, false), 5);
        assert_eq!(SepCorner::TopRight.connector_char_index(false, true), 5);
        assert_eq!(SepCorner::BottomLeft.connector_char_index(false, false), 6);
        assert_eq!(SepCorner::BottomRight.connector_char_index(false, true), 6);

        assert_eq!(
            SepCorner::active_corners(true, false, false, true),
            [false, false, true, false]
        );
        assert_eq!(
            SepCorner::active_corners(false, false, false, false),
            [true, true, true, true]
        );
    }

    #[test]
    fn window_line_cache_helpers_scroll_compact_and_visual_ranges() {
        let lines = [
            make_wl(1, 1, 1, true),
            make_wl(2, 4, 2, true),
            make_wl(5, 5, 1, true),
            make_wl(6, 6, 3, true),
        ];
        assert_eq!(
            super::concealed_modified_bounds(&lines, 1, 5, 6, true),
            (5, 7)
        );
        assert_eq!(
            super::concealed_modified_bounds(&lines, 1, 5, 6, false),
            (5, 6)
        );
        assert_eq!(super::top_rows_for_upd(&lines, 3), Some(3));
        assert_eq!(super::top_rows_for_upd(&lines, 99), None);
        assert_eq!(super::find_cached_topline(&lines, 5), Some((2, 3)));
        assert_eq!(super::find_cached_topline(&lines, 99), None);

        let mut shift_buf = [
            make_wl(10, 10, 1, true),
            make_wl(11, 11, 2, true),
            make_wl(12, 12, 1, true),
            make_wl(0, 0, 0, false),
            make_wl(0, 0, 0, false),
        ];
        super::shift_window_lines_down(&mut shift_buf, 4, 2, 0, true);
        assert!(!shift_buf[0].valid && shift_buf[0].rows == 0);
        assert!(!shift_buf[1].valid && shift_buf[1].rows == 0);
        assert_eq!(shift_buf[2].line, 10);
        assert_eq!(shift_buf[3].line, 11);
        assert_eq!(shift_buf[4].line, 12);

        let mut compact_buf = [
            make_wl(1, 1, 1, true),
            make_wl(2, 2, 2, true),
            make_wl(3, 3, 2, true),
            make_wl(4, 4, 3, true),
        ];
        let (bottom_start, new_valid) = super::compact_window_lines_from(&mut compact_buf, 1, 1, 5);
        assert_eq!((bottom_start, new_valid), (4, 3));
        assert_eq!(compact_buf[0].line, 2);
        assert_eq!(compact_buf[1].line, 3);
        assert_eq!(compact_buf[2].line, 4);

        let vis_lines = [
            make_wl(1, 1, 1, true),
            make_wl(2, 2, 2, false),
            make_wl(3, 3, 1, true),
            make_wl(4, 4, 2, true),
            make_wl(5, 5, 1, true),
        ];
        assert_eq!(
            super::visual_redraw_row_range(&vis_lines, 1, 3, 4, false, 0, 10),
            (1, 6)
        );
        assert_eq!(
            super::visual_redraw_row_range(&vis_lines, 1, 3, 4, true, 2, 10),
            (3, 6)
        );

        let mod_lines = [
            make_wl(1, 1, 1, true),
            make_wl(2, 3, 2, true),
            make_wl(0, 0, 1, false),
            make_wl(5, 5, 1, true),
        ];
        assert_eq!(
            super::find_modified_bottom_span(&mod_lines, 0, 4, 2),
            Some((3, 4, 2))
        );
        assert_eq!(super::find_modified_bottom_span(&mod_lines, 0, 99, 2), None);

        let mut mod_compact = [
            make_wl(1, 1, 1, true),
            make_wl(2, 2, 1, true),
            make_wl(3, 3, 2, true),
            make_wl(4, 4, 3, true),
        ];
        let (end_row, mod_valid) =
            super::compact_modified_window_lines(&mut mod_compact, 2, 1, 2, 5);
        assert_eq!((end_row, mod_valid), (4, 3));
        assert_eq!(mod_compact[1].line, 3);
        assert_eq!(mod_compact[2].line, 4);
    }

    #[test]
    fn render_plan_facts_guard_and_update_rows_initial() {
        let mut rows = super::UpdateRows::initial();
        assert_eq!(rows.middle_start, 999);
        assert_eq!(rows.bottom_start, 999);
        assert_eq!(rows.did_update, 1);
        rows.index = 5;
        rows.row = 12;
        rows.reset_for_statuscolumn(42);
        assert_eq!((rows.index, rows.row, rows.line), (0, 0, 42));

        let fake_win = core::ptr::without_provenance_mut::<core::ffi::c_void>(0x1000);
        let restricted =
            super::RenderPlan::from_facts(fake_win, false, false, false, true, false, false);
        assert!(restricted.virt_lines);
        assert!(!restricted.signs);
        assert!(!restricted.conceal_lines);

        let fallback =
            super::RenderPlan::from_facts(fake_win, true, false, false, false, false, false);
        assert_eq!(fallback, super::RenderPlan::ANY);

        super::RENDER_PLAN.with(|c| c.set(restricted));
        assert_eq!(super::RenderPlan::of(fake_win), restricted);
        {
            let _guard = super::RenderPlanGuard;
            assert_eq!(super::RenderPlan::of(fake_win), restricted);
        }
        assert_eq!(super::RenderPlan::of(fake_win), super::RenderPlan::ANY);
    }
}
