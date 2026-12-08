//! Redraw scheduling traverses native windows without C forwarding between Rust kernels.
use crate::value::window::host;
use core::cell::{Cell, RefCell};
use core::ffi::c_void;
use core::ptr;
use reovim_state::typed_refs::{
    BufferRef, BufferTag, FieldOffset, FrameLayout, LiveBuffer, LiveBufferMut, LiveFrame,
    LiveFrameMut, LiveTabpage, LiveTabpageMut, LiveWindow, LiveWindowMut, TabpageRef, WindowRef,
    WindowTag, buf, tab, win,
};

/// `offsetof(win_T, w_grid_view)` (`GridView`).
const WIN_GRIDVIEW: FieldOffset<WindowTag, crate::grid::controller::View> =
    FieldOffset::new(win::GRIDVIEW.offset());
/// `offsetof(win_T, w_grid)` (`ScreenGrid`).
const WIN_GRID: FieldOffset<WindowTag, crate::compositor::Grid> =
    FieldOffset::new(win::GRID.offset());
/// `offsetof(win_T, w_match_head)` (`*mut matchitem_T`).
const WIN_MATCH_HEAD: FieldOffset<WindowTag, *mut crate::matches::Item> =
    FieldOffset::new(win::MATCH_HEAD.offset());

const CMDLINE_OFFSET_COUNT: usize = 25;
const CMDLINE_ONE_KEY_INDEX: usize = 23;
const CMDLINE_MOUSE_USED_INDEX: usize = 24;

/// `offsetof(win_T, w_lines_size)` (`int`).
const WIN_LINES_SIZE: FieldOffset<WindowTag, i32> = FieldOffset::new(632);
/// `offsetof(win_T, w_old_visual_mode)` (`char` / `u8`).
const WIN_OLD_VISUAL_MODE: FieldOffset<WindowTag, u8> = FieldOffset::new(OLD_VISUAL_FIELDS[0]);
/// `offsetof(win_T, w_old_visual_col)` (`colnr_T` / `i32`).
const WIN_OLD_VISUAL_COL: FieldOffset<WindowTag, i32> = FieldOffset::new(OLD_VISUAL_FIELDS[3]);
/// `offsetof(win_T, w_old_curswant)` (`colnr_T` / `i32`).
const WIN_OLD_CURSWANT: FieldOffset<WindowTag, i32> = FieldOffset::new(OLD_VISUAL_FIELDS[4]);
/// `offsetof(win_T, w_old_cursor_fcol)` (`colnr_T` / `i32`).
const WIN_OLD_CURSOR_FCOL: FieldOffset<WindowTag, i32> = FieldOffset::new(OLD_VISUAL_FIELDS[5]);
/// `offsetof(win_T, w_old_cursor_lcol)` (`colnr_T` / `i32`).
const WIN_OLD_CURSOR_LCOL: FieldOffset<WindowTag, i32> = FieldOffset::new(OLD_VISUAL_FIELDS[6]);
/// `offsetof(buf_T, b_signcols.max)` (`int`).
const BUF_SIGN_MAX: FieldOffset<BufferTag, i32> = FieldOffset::new(12432);
/// `offsetof(buf_T, b_signcols.count)` (`int[9]`).
const BUF_SIGN_COUNT: FieldOffset<BufferTag, [i32; 9]> = FieldOffset::new(12440);
/// `offsetof(buf_T, b_signcols.autom)` (`bool`).
const BUF_SIGN_AUTO: FieldOffset<BufferTag, bool> = FieldOffset::new(12476);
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
    info.into()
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
fn is_current_win(win: WindowRef) -> bool {
    host::curwin_live().is_some_and(|cur| cur.raw() == win)
}
fn is_redrawing_now() -> bool {
    // SAFETY: `'lazyredraw'` global is initialized on the main editor thread.
    let lazy = unsafe { *Screen.lazyredraw() };
    reovim_redrawing(lazy, reovim_base::editor_globals::do_redraw())
}
fn has_pending_untyped_input() -> bool {
    let avail = crate::input::buffer::reovim_char_avail();
    // SAFETY: `KeyTyped` global is live on the main editor thread.
    avail && unsafe { !*KEY_TYPED }
}
fn schedule(window: Option<&mut LiveWindowMut<'_>>, kind: i32) {
    // SAFETY: `EXITING` and `FORBIDDEN` globals are live on the main editor thread.
    let (exiting, forbidden) = unsafe { (*EXITING, *FORBIDDEN) };
    debug_assert!(window.is_some() || exiting);
    let Some(w) = window else {
        return;
    };
    if !exiting && !forbidden && w.read(win::REDRAW_TYPE) < kind {
        w.write(win::REDRAW_TYPE, kind);
        if kind >= 40 {
            w.write(win::LINES_VALID, 0);
        }
        reovim_base::editor_globals::set_must_redraw(
            reovim_base::editor_globals::must_redraw().max(kind),
        );
    }
}
fn must_redraw(kind: i32) {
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
    // SAFETY: Caller supplies a live `win_T` pointer or null while exiting.
    let mut live = unsafe { LiveWindowMut::from_raw(window) };
    schedule(live.as_mut(), kind);
}
pub(crate) fn redraw_live_later(win: &mut LiveWindowMut<'_>, kind: i32) {
    schedule(Some(win), kind);
}
pub fn reovim_set_must_redraw(kind: i32) {
    must_redraw(kind);
}
pub fn reovim_redraw_all_later(kind: i32) {
    let mut win_cur = host::firstwin_live_mut();
    while let Some(mut w) = win_cur {
        schedule(Some(&mut w), kind);
        win_cur = w.into_next();
    }
    must_redraw(kind);
}
pub fn reovim_screen_invalidate_highlights() {
    let mut win_cur = host::firstwin_live_mut();
    while let Some(mut w) = win_cur {
        schedule(Some(&mut w), 40);
        w.write(win::GRID_VALID, false);
        win_cur = w.into_next();
    }
}
/// Schedules a redraw of `kind` on every window displaying `buf_ref`.
pub fn reovim_redraw_buf_later(buf_ref: BufferRef, kind: i32) {
    let mut win_cur = host::firstwin_live_mut();
    while let Some(mut w) = win_cur {
        if w.as_ref().buffer().map(|b| b.raw()) == Some(buf_ref) {
            schedule(Some(&mut w), kind);
        }
        win_cur = w.into_next();
    }
}
pub fn reovim_redraw_curbuf_later(kind: i32) {
    if let Some(buf_ref) = host::curbuf_live().map(LiveBuffer::raw) {
        reovim_redraw_buf_later(buf_ref, kind);
    }
}
fn schedule_range_live(w: &mut LiveWindowMut<'_>, start: i32, end: i32) {
    let wref = w.as_ref();
    if end >= wref.topline() && start < wref.botline() {
        let top = w.read(win::REDRAW_TOP);
        if top == 0 || top > start {
            w.write(win::REDRAW_TOP, start);
        }
        let bottom = w.read(win::REDRAW_BOT);
        if bottom == 0 || bottom < end {
            w.write(win::REDRAW_BOT, end);
        }
        schedule(Some(w), 10);
    }
}
fn schedule_range(window: WindowRef, start: i32, end: i32) {
    // SAFETY: `window` is a live `win_T` on the main editor thread.
    let mut w = unsafe { window.as_live_mut() };
    schedule_range_live(&mut w, start, end);
}
/// Schedules a range redraw `[start, end]` on `window`.
pub fn reovim_redraw_win_range_later(window: WindowRef, start: i32, end: i32) {
    schedule_range(window, start, end);
}
/// Schedules a single-line redraw for `line` in `window`.
pub fn reovim_redraw_winline(window: WindowRef, line: i32) {
    schedule_range(window, line, line);
}
/// # Safety
/// Buffer and host point to native editor storage.
pub unsafe extern "C" fn reovim_redraw_buf_line_later(buffer: *mut c_void, line: i32, force: bool) {
    // SAFETY: Caller supplies a live `buf_T` pointer on the main editor thread.
    let Some(live_buf) = (unsafe { LiveBuffer::from_raw(buffer) }) else {
        return;
    };
    let lines = live_buf.line_count();
    let mut win_cur = host::firstwin_live_mut();
    while let Some(mut w) = win_cur {
        if w.as_ref().buffer().map(|b| b.raw()) == Some(live_buf.raw()) {
            let clamped = line.min(lines);
            schedule_range_live(&mut w, clamped, clamped);
            if force && line > lines {
                w.write(win::REDRAW_BOT, line);
            }
        }
        win_cur = w.into_next();
    }
}
/// Schedules a range redraw `[start, end]` on every window showing `buffer`.
pub fn reovim_redraw_buf_range_later(buffer: BufferRef, start: i32, end: i32) {
    let mut win_cur = host::firstwin_live_mut();
    while let Some(mut w) = win_cur {
        if w.as_ref().buffer().map(|b| b.raw()) == Some(buffer) {
            schedule_range_live(&mut w, start, end);
        }
        win_cur = w.into_next();
    }
}
/// Marks statuslines/winbars of windows showing `buffer` for redraw.
pub fn reovim_redraw_buf_status_later(buffer: BufferRef) {
    let global_stl = crate::value::window::reovim_global_stl_height() != 0;
    let curwin_ref = host::curwin_live().map(LiveWindow::raw);
    let mut win_cur = host::firstwin_live_mut();
    while let Some(mut w) = win_cur {
        let wref = w.as_ref();
        if wref.buffer().map(|b| b.raw()) == Some(buffer)
            && (wref.status_height() != 0
                || (Some(wref.raw()) == curwin_ref && global_stl)
                || wref.bar_height() != 0)
        {
            w.set_redr_status(true);
            must_redraw(10);
        }
        win_cur = w.into_next();
    }
}
/// Schedules statusline redraws across all windows as needed.
pub fn reovim_status_redraw_all() {
    let global = crate::value::window::reovim_global_stl_height() != 0;
    let curwin_ref = host::curwin_live().map(LiveWindow::raw);
    let mut win_cur = host::firstwin_live_mut();
    while let Some(mut w) = win_cur {
        let wref = w.as_ref();
        if (!global && wref.status_height() != 0)
            || Some(wref.raw()) == curwin_ref
            || wref.bar_height() != 0
        {
            w.set_redr_status(true);
            schedule(Some(&mut w), 10);
        }
        win_cur = w.into_next();
    }
}
/// Schedules statusline redraws for windows showing `buffer`.
pub fn reovim_status_redraw_buf(buffer: BufferRef) {
    let global = crate::value::window::reovim_global_stl_height() != 0;
    let curwin_ref = host::curwin_live().map(LiveWindow::raw);
    let ruler = Screen.ruler_enabled();
    let mut win_cur = host::firstwin_live_mut();
    while let Some(mut w) = win_cur {
        let wref = w.as_ref();
        if wref.buffer().map(|b| b.raw()) == Some(buffer)
            && ((!global && wref.status_height() != 0)
                || (global && Some(wref.raw()) == curwin_ref)
                || wref.bar_height() != 0)
        {
            w.set_redr_status(true);
            schedule(Some(&mut w), 10);
        }
        win_cur = w.into_next();
    }
    if let Some(mut cur) = host::curwin_live_mut()
        && ruler
        && cur.as_ref().status_height() == 0
        && !cur.read(win::REDR_STATUS)
    {
        reovim_base::editor_globals::set_redraw_cmdline(true);
        schedule(Some(&mut cur), 10);
    }
}
/// Redraws pending statuslines and winbars across all windows.
pub fn reovim_redraw_statuslines() {
    for w in host::windows_live_iter() {
        if w.read(win::REDR_STATUS) {
            let win_ptr = w.as_ptr();
            // SAFETY: `win_ptr` is a live `win_T` and statusline/highlight hosts are initialized.
            unsafe {
                crate::highlight::core::abi::reovim_hlcore_win_check_ns_hl(win_ptr);
                crate::statusline::reovim_win_redr_winbar(win_ptr);
                crate::statusline::reovim_win_redr_status(win_ptr);
            }
        }
    }
    // SAFETY: Highlight, tabline, and title hosts are live on the main editor thread.
    unsafe {
        crate::highlight::core::abi::reovim_hlcore_win_check_ns_hl(ptr::null_mut());
        if reovim_base::editor_globals::redraw_tabline() {
            crate::statusline::reovim_draw_tabline();
        }
        if reovim_base::editor_globals::need_maketitle() != 0 {
            crate::value::window::reovim_maketitle();
        }
    }
}
fn last_status(frame: &mut LiveFrameMut<'_>) {
    match frame.as_ref().layout() {
        Some(FrameLayout::Leaf) => {
            if let Some(mut win) = frame.win_mut() {
                win.set_redr_status(true);
            }
        }
        Some(FrameLayout::Row) => {
            let mut child = frame.child_mut();
            while let Some(mut cur) = child {
                last_status(&mut cur);
                child = cur.into_next();
            }
        }
        Some(FrameLayout::Col) => {
            let mut child = frame.child_mut();
            while let Some(mut cur) = child {
                if cur.as_ref().next().is_none() {
                    last_status(&mut cur);
                    break;
                }
                child = cur.into_next();
            }
        }
        None => debug_assert!(false, "invalid frame layout"),
    }
}
/// # Safety
/// Frame is a non-null native frame tree; host points to live editor state.
pub unsafe extern "C" fn reovim_win_redraw_last_status(frame: *const c_void) {
    // SAFETY: Caller guarantees `frame` points to a live `frame_T` tree.
    if let Some(mut live_frame) = unsafe { LiveFrameMut::from_raw(frame.cast_mut()) } {
        last_status(&mut live_frame);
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

fn conceal_cursor_live(live_win: LiveWindow<'_>) -> bool {
    let real_state = crate::input::state::reovim_get_real_state();
    let concealcursor = live_win.read_cstr_bytes(win::CONCEALCURSOR);
    // SAFETY: Screen state global is initialized on the main editor thread.
    let state = unsafe { *Screen.state() };
    conceal_cursor_mode_matches(concealcursor, real_state, state)
}
/// Reports whether the cursor line in `window` should be concealed.
pub fn reovim_conceal_cursor_line(window: WindowRef) -> bool {
    // SAFETY: `window` is a live `WindowRef` on the main editor thread.
    let live_win = unsafe { window.as_live() };
    conceal_cursor_live(live_win)
}
fn cursorline_standout_live(live_win: LiveWindow<'_>) -> bool {
    let is_current_win = is_current_win(live_win.raw());
    let cursorline = live_win.read(win::CURSORLINE) != 0;
    let conceallevel = live_win.read(win::CONCEAL);
    should_cursorline_standout(
        cursorline,
        is_current_win,
        conceallevel,
        conceal_cursor_live(live_win),
    )
}
/// Reports whether the cursorline in `window` should stand out.
pub fn reovim_win_cursorline_standout(window: WindowRef) -> bool {
    // SAFETY: `window` is a live `WindowRef` on the main editor thread.
    let live_win = unsafe { window.as_live() };
    cursorline_standout_live(live_win)
}
fn win_update_cursorline_live(live_win: &mut LiveWindowMut<'_>, info: &mut FoldInfo) {
    let win_ref = live_win.as_ref().raw();
    let standout = cursorline_standout_live(live_win.as_ref());
    let cursor_line = live_win.read(win::CURSOR).line;
    live_win.write(win::CURSORLINE_ROW, if standout { cursor_line } else { 0 });
    if live_win.read(win::CURSORLINE) != 0 {
        *info = fold_info_direct(win_ref, cursor_line);
        if info.level != 0 && info.lines > 0 {
            live_win.write(win::CURSORLINE_ROW, info.line);
        }
    }
}
/// Updates the cursorline row and fold info for `window`.
pub fn reovim_win_update_cursorline(win_ref: WindowRef, info: &mut FoldInfo) {
    // SAFETY: `win_ref` is a live `WindowRef` on the main editor thread.
    let mut live_win = unsafe { win_ref.as_live_mut() };
    win_update_cursorline_live(&mut live_win, info);
}
/// Checks and schedules cursor-line conceal updates in the current window.
pub fn reovim_conceal_check_cursor_line() {
    let Some(mut curwin) = host::curwin_live_mut() else {
        return;
    };
    let should = conceal_cursor_live(curwin.as_ref());
    if curwin.read(win::CONCEAL) <= 0
        || SCREEN_FLAGS.with(|f| f.conceal_cursor_used.get()) == should
    {
        return;
    }
    let line = curwin.read(win::CURSOR).line;
    schedule_range_live(&mut curwin, line, line);
    // SAFETY: `curwin` and decoration/cursor globals are live on the main editor thread.
    unsafe {
        if crate::decoration::reovim_decor_conceal_line(curwin.as_ptr(), line - 1, true) {
            crate::cursor::viewport::reovim_changed_window_setting(curwin.as_ptr());
        }
        crate::cursor::viewport::scroll::reovim_curs_columns(curwin.as_ptr(), 1);
    }
}

fn decimal_digit_count(mut line: i32) -> i32 {
    let mut width = 0;
    loop {
        line /= 10;
        width += 1;
        if line <= 0 {
            break;
        }
    }
    width
}

fn buf_meta_total(buf: LiveBuffer<'_>, kind: i32) -> u32 {
    // SAFETY: `buf` is a live `buf_T` and decoration globals are initialized on the main thread.
    unsafe { crate::decoration::Decorations.meta_total(buf.as_ptr(), kind) }
}

fn number_width_live(live_win: &mut LiveWindowMut<'_>) -> i32 {
    let wref = live_win.as_ref();
    let line = if wref.read(win::RELATIVENUMBER) != 0 && wref.read(win::NUMBER) == 0 {
        wref.view_height()
    } else {
        wref.buffer().map_or(0, LiveBuffer::line_count)
    };
    if line == wref.read(win::NRWIDTH_LINES) {
        return wref.read(win::NRWIDTH_WIDTH);
    }
    live_win.write(win::NRWIDTH_LINES, line);
    if !live_win.read_cstr_bytes(win::STATUSCOLUMN).is_empty() {
        live_win.write(win::STATUSCOL_LINE_COUNT, 0);
        let width =
            i32::from(live_win.read(win::NUMBER) != 0 || live_win.read(win::RELATIVENUMBER) != 0)
                * live_win.read(win::NUMBERWIDTH) as i32;
        live_win.write(win::NRWIDTH_WIDTH, width);
        return width;
    }
    let mut width = decimal_digit_count(line).max(live_win.read(win::NUMBERWIDTH) as i32 - 1);
    let has_sign_meta = live_win
        .as_ref()
        .buffer()
        .is_some_and(|b| buf_meta_total(b, 3) != 0);
    if width < 2 && has_sign_meta && live_win.read(win::MIN_SIGN_WIDTH) == -2 {
        width = 2;
    }
    live_win.write(win::NRWIDTH_WIDTH, width);
    width
}

/// Computes the number-column width for `window`.
pub fn reovim_number_width(window: WindowRef) -> i32 {
    // SAFETY: `window` is a live `WindowRef` on the main editor thread.
    let mut live_win = unsafe { window.as_live_mut() };
    number_width_live(&mut live_win)
}

fn trim_trailing_zero_sign_width(mut maximum: i32, counts: &[i32; 9]) -> i32 {
    while maximum > 0 {
        let Some(&count) = counts.get((maximum - 1) as usize) else {
            break;
        };
        if count != 0 {
            break;
        }
        maximum -= 1;
    }
    maximum
}

/// Checks whether sign columns in `live_win` changed width and need redraw.
pub fn reovim_win_redraw_signcols(live_win: &mut LiveWindowMut<'_>) -> bool {
    let statuscol_non_empty = !live_win.read_cstr_bytes(win::STATUSCOLUMN).is_empty();
    let min_sign = live_win.read(win::MIN_SIGN_WIDTH);
    let max_sign = live_win.read(win::MAX_SIGN_WIDTH);
    let (maximum, mut width, rebuild, has_sign_meta) = {
        let mut live_buf = live_win
            .linked_mut::<BufferTag>(win::BUFFER)
            .expect("window has a live buffer");
        if !live_buf.read(BUF_SIGN_AUTO)
            && (statuscol_non_empty || (max_sign > 1 && min_sign != max_sign))
        {
            live_buf.write(BUF_SIGN_AUTO, true);
            let line_count = live_buf.as_ref().line_count();
            let buf_ptr = live_buf.as_ptr();
            // SAFETY: `buf_ptr` is a live `buf_T` and decoration globals are live on the main thread.
            unsafe {
                crate::decoration::reovim_buf_signcols_count_range(
                    buf_ptr,
                    0,
                    line_count - 1,
                    i32::MAX,
                    0,
                );
            }
        }
        let counts = live_buf.read(BUF_SIGN_COUNT);
        let maximum = trim_trailing_zero_sign_width(live_buf.read(BUF_SIGN_MAX), &counts);
        live_buf.write(BUF_SIGN_MAX, maximum);
        let width = max_sign.min(maximum);
        let rebuild = maximum != live_buf.read(buf::SIGNCOLS_LAST_MAX) && statuscol_non_empty;
        let has_sign_meta = buf_meta_total(live_buf.as_ref(), 3) > 0;
        (maximum, width, rebuild, has_sign_meta)
    };
    let _ = maximum;
    if rebuild {
        live_win.write(win::NRWIDTH_LINES, 0);
    } else if min_sign == 0 && max_sign == 1 {
        width = i32::from(has_sign_meta);
    }
    let old = live_win.read(win::SIGN_WIDTH);
    live_win.write(win::SIGN_WIDTH, 0.max(min_sign).max(width));
    live_win.read(win::SIGN_WIDTH) != old || rebuild
}
/// Computes the fold-column width for `window` given extra column width `col`.
pub fn reovim_compute_foldcolumn(window: WindowRef, col: i32) -> i32 {
    let win_ptr = window.as_ptr();
    let is_cur = is_current_win(window);
    let min_width = host::min_width_val();
    let min = if is_cur && min_width == 0 {
        1
    } else {
        min_width as i32
    };
    // SAFETY: `window` is a live `WindowRef` on the main editor thread.
    let (live_win, fold) = unsafe {
        let live_win = window.as_live();
        let fold = crate::value::window::reovim_win_fdccol_count(win_ptr);
        (live_win, fold)
    };
    fold.min(live_win.view_width() - (col + min))
}
/// Schedules custom title/icon redraw when `'title'` or `'icon'` syntax is enabled.
pub fn reovim_redraw_custom_title_later() -> bool {
    // SAFETY: `ICON` and `TITLE` globals are initialized on the main editor thread.
    let (icon, title) = unsafe { (*ICON, *TITLE) };
    if (icon != 0 && reovim_base::editor_globals::stl_syntax() & 1 != 0)
        || (title != 0 && reovim_base::editor_globals::stl_syntax() & 2 != 0)
    {
        reovim_base::editor_globals::set_need_maketitle(1);
        true
    } else {
        false
    }
}

fn compute_ruler_and_showcmd_cols(
    columns: i32,
    ruler: bool,
    ru_wid: i32,
    showcmd_last: bool,
    has_status: bool,
) -> (i32, i32) {
    let mut sc_offset = 0;
    let mut ru_offset = 0;
    if ruler {
        ru_offset = (if ru_wid != 0 { ru_wid } else { 17 }) + 1;
        if !has_status {
            sc_offset = ru_offset;
        }
    }
    if showcmd_last {
        sc_offset += 10;
        if !ruler || has_status {
            sc_offset += 1;
        }
    }
    let sc_col = (columns - sc_offset).max(1);
    let ru_col = (columns - ru_offset).max(1);
    (sc_col, ru_col)
}

/// Recomputes ruler (`ru_col`) and `'showcmd'` (`sc_col`) column positions.
pub fn reovim_comp_col() {
    let ruler = Screen.ruler_enabled();
    let status = crate::value::window::reovim_last_stl_height(false) > 0;
    let ru_wid = reovim_base::editor_globals::ru_wid();
    let columns = host::columns_val();
    // SAFETY: Screen showcmd and echo space globals are live on the main editor thread.
    let (sc_col, ru_col) = unsafe {
        let showcmd_last = *Screen.showcmd() != 0 && **Screen.showcmd_location() == b'l';
        let cols = compute_ruler_and_showcmd_cols(columns, ruler, ru_wid, showcmd_last, status);
        crate::value::expression::evaluator::vars::reovim_vars_set_number(
            ECHO_SPACE_INDEX,
            (cols.0 - 1) as i64,
        );
        cols
    };
    reovim_base::editor_globals::set_sc_col(sc_col);
    reovim_base::editor_globals::set_ru_col(ru_col);
}

fn end_row(win: LiveWindow<'_>) -> i32 {
    win.row() + win.height()
}
fn end_col(win: LiveWindow<'_>) -> i32 {
    win.col() + win.width()
}
fn frame_window(mut frame: LiveFrame<'_>) -> Option<LiveWindow<'_>> {
    while !frame.is_leaf() {
        frame = frame.child()?;
    }
    frame.win()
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

    fn frame_layout(self) -> FrameLayout {
        match self {
            Self::Horizontal => FrameLayout::Row,
            Self::Vertical => FrameLayout::Col,
        }
    }

    fn next_sibling<'a>(self, frame: LiveFrame<'a>, before: bool) -> Option<LiveFrame<'a>> {
        if before { frame.prev() } else { frame.next() }
    }
}

/// Maps `SepCorner::connector_char_index` (`0..=6`) to `FillChars.characters` indices.
const SEP_FILLCHAR_INDICES: [usize; 7] = [6, 3, 9, 8, 7, 5, 4];

fn separator_connected(win: LiveWindow<'_>, corner: i32, horizontal: bool) -> bool {
    let corner = SepCorner::from_raw(corner);
    let axis = SepAxis::from_horizontal(horizontal);
    let before = corner.searches_before(axis);
    let layout = axis.frame_layout();
    let separator = match axis {
        SepAxis::Horizontal => {
            if corner.is_top() {
                win.row() - 1
            } else {
                end_row(win)
            }
        }
        SepAxis::Vertical => {
            if corner.is_left() {
                win.col() - 1
            } else {
                end_col(win)
            }
        }
    };
    let Some(mut frame) = win.frame() else {
        return false;
    };
    while let Some(parent) = frame.parent() {
        if parent.layout() == Some(layout)
            && let Some(sibling) = axis.next_sibling(frame, before)
        {
            frame = sibling;
            break;
        }
        frame = parent;
    }
    if frame.parent().is_none() {
        return false;
    }
    while !frame.is_leaf() {
        let Some(mut child) = frame.child() else {
            return false;
        };
        let parent_matches = child.parent().is_some_and(|p| p.layout() == Some(layout));
        if parent_matches && before {
            while let Some(next) = child.next() {
                child = next;
            }
        } else {
            while child.next().is_some() {
                let Some(cur_win) = frame_window(child) else {
                    break;
                };
                let end = match axis {
                    SepAxis::Horizontal => cur_win.row() + child.height(),
                    SepAxis::Vertical => cur_win.col() + child.width(),
                };
                if end >= separator {
                    break;
                }
                let Some(next) = child.next() else {
                    break;
                };
                child = next;
            }
        }
        frame = child;
    }
    let Some(target) = frame.win() else {
        return false;
    };
    match axis {
        SepAxis::Horizontal => separator == target.row() - 1 || separator == end_row(target),
        SepAxis::Vertical => separator == target.col() - 1 || separator == end_col(target),
    }
}
fn corner_connector(win: LiveWindow<'_>, corner: i32) -> u32 {
    let sep_corner = SepCorner::from_raw(corner);
    let vsep_connected = separator_connected(win, corner, false);
    let hsep_connected = if vsep_connected {
        separator_connected(win, corner, true)
    } else {
        false
    };
    let index = sep_corner.connector_char_index(vsep_connected, hsep_connected);
    win.read(win::FILL_CHAR_STATE).characters[SEP_FILLCHAR_INDICES[index]]
}
fn window_highlight(win: LiveWindow<'_>, hl: i32) -> i32 {
    // SAFETY: `win` is a live `win_T` and highlight globals are initialized on the main editor thread.
    unsafe { retired::reovim_screen_window_highlight(win.as_ptr(), hl) }
}
fn window_bg_attr(win: LiveWindow<'_>) -> i32 {
    // SAFETY: `win` is a live `win_T` and highlight globals are initialized on the main editor thread.
    unsafe { crate::highlight::core::abi::reovim_hlcore_win_bg_attr(win.as_ptr()) }
}
fn start_window_grid_line(win: LiveWindow<'_>, row: i32) {
    // SAFETY: `win.field_ptr(WIN_GRIDVIEW)` points to the window's live `GridView`.
    unsafe {
        crate::grid::controller::abi::reovim_grid_grid_line_start(
            win.field_ptr(WIN_GRIDVIEW),
            row,
        );
    }
}
fn draw_vsep_win(w: LiveWindow<'_>) {
    if w.vsep() == 0 {
        return;
    }
    let sep_ch = w.read(win::FILL_CHAR_STATE).characters[SEP_FILLCHAR_INDICES[0]];
    let col = end_col(w);
    let attr = window_highlight(w, SEPARATOR_HL);
    let mut row = w.row();
    while row < end_row(w) {
        Screen.start_default_grid_line(row);
        crate::grid::controller::grid_line_put_schar(col, sep_ch, attr);
        crate::grid::controller::grid_line_flush();
        row += 1;
    }
}
fn draw_hsep_win(w: LiveWindow<'_>) {
    if w.hsep() == 0 {
        return;
    }
    let sep_ch = w.read(win::FILL_CHAR_STATE).characters[SEP_FILLCHAR_INDICES[1]];
    let attr = window_highlight(w, SEPARATOR_HL);
    Screen.start_default_grid_line(end_row(w));
    crate::grid::controller::grid_line_fill(w.col(), end_col(w), sep_ch, attr);
    crate::grid::controller::grid_line_flush();
}
fn draw_sep_connectors_win(w: LiveWindow<'_>) {
    let global_stl = crate::value::window::reovim_global_stl_height() != 0;
    let attr = window_highlight(w, SEPARATOR_HL);
    if !global_stl || !(w.hsep() == 1 || w.vsep() == 1) {
        return;
    }
    let bottom = w.hsep() == 0;
    let right = w.vsep() == 0;
    let mut edges = [false; 2];
    for (i, layout) in [FrameLayout::Col, FrameLayout::Row].into_iter().enumerate() {
        let Some(mut frame) = w.frame() else {
            edges[i] = true;
            continue;
        };
        while let Some(parent) = frame.parent() {
            if parent.layout() == Some(layout) && frame.prev().is_some() {
                break;
            }
            frame = parent;
        }
        edges[i] = frame.parent().is_none();
    }
    let corners = SepCorner::active_corners(edges[0], edges[1], bottom, right);
    for (corner, draw) in SepCorner::ALL.into_iter().zip(corners) {
        if draw {
            let row = if corner.is_top() {
                w.row() - 1
            } else {
                end_row(w)
            };
            let col = if corner.is_left() {
                w.col() - 1
            } else {
                end_col(w)
            };
            Screen.start_default_grid_line(row);
            crate::grid::controller::grid_line_put_schar(
                col,
                corner_connector(w, corner as i32),
                attr,
            );
            crate::grid::controller::grid_line_flush();
        }
    }
}
/// # Safety
/// `win` must point to a live `win_T` on the main editor thread.
pub unsafe fn reovim_win_scroll_lines(win: *mut c_void, row: i32, count: i32) {
    if !is_redrawing_now() || count == 0 {
        return;
    }
    // SAFETY: Caller supplies a live `win_T` pointer; grid controller is initialized on the main thread.
    unsafe {
        let w = LiveWindowMut::from_raw(win).expect("non-null window");
        let mut col = 0;
        let mut row_offset = 0;
        let grid = crate::grid::controller::abi::reovim_grid_grid_adjust(
            w.field_ptr(WIN_GRIDVIEW),
            &mut row_offset,
            &mut col,
        );
        let width = ((*grid).cols - col).min(w.as_ref().view_width());
        let height = ((*grid).rows - row_offset).min(w.as_ref().view_height());
        if row + count.wrapping_abs() >= height {
            return;
        }
        if count < 0 {
            crate::grid::controller::abi::reovim_grid_grid_del_lines(
                grid,
                row + row_offset,
                -count,
                height + row_offset,
                col,
                width,
            );
        } else {
            crate::grid::controller::abi::reovim_grid_grid_ins_lines(
                grid,
                row + row_offset,
                count,
                height + row_offset,
                col,
                width,
            );
        }
    }
}
fn win_draw_end_live(
    w: LiveWindow<'_>,
    cell: u32,
    margin: bool,
    start: i32,
    end: i32,
    highlight: i32,
) {
    debug_assert!((0..HIGHLIGHT_COUNT).contains(&highlight));
    let width = w.view_width();
    let fold = reovim_compute_foldcolumn(w.raw(), 0);
    let signs = w.read(win::SIGN_WIDTH);
    let rtl = w.read(win::RIGHTLEFT) != 0;
    let has_num = w.read(win::NUMBER) != 0 || w.read(win::RELATIVENUMBER) != 0;
    let fold_hl = window_highlight(w, FOLD_HL);
    let sign_hl = window_highlight(w, SIGN_HL);
    let num_hl = window_highlight(w, NUMBER_HL);
    let end_hl = window_highlight(w, highlight);
    let bg_attr = window_bg_attr(w);
    let cpo_no_n = !Screen.cpo_contains(b'n');
    for row in start..end {
        start_window_grid_line(w, row);
        let mut n = 0;
        if margin {
            if fold > 0 {
                n = crate::grid::controller::grid_line_fill(n, width.min(n + fold), SPACE, fold_hl);
            }
            if signs > 0 {
                n = crate::grid::controller::grid_line_fill(
                    n,
                    width.min(n + signs * 2),
                    SPACE,
                    sign_hl,
                );
            }
            if has_num && cpo_no_n {
                let number = reovim_number_width(w.raw()) + 1;
                n = crate::grid::controller::grid_line_fill(
                    n,
                    width.min(n + number),
                    SPACE,
                    num_hl,
                );
            }
        }
        if n < width {
            crate::grid::controller::grid_line_put_schar(n, cell, end_hl);
            n += 1;
        }
        crate::grid::controller::grid_line_clear_end(n, width, bg_attr, end_hl);
        if rtl {
            crate::grid::controller::grid_line_mirror(width);
        }
        crate::grid::controller::grid_line_flush();
    }
}
/// # Safety
/// `win` must point to a live `win_T` on the main editor thread.
pub unsafe fn reovim_win_draw_end(
    win: *mut c_void,
    cell: u32,
    margin: bool,
    start: i32,
    end: i32,
    highlight: i32,
) {
    // SAFETY: Caller supplies a live `win_T` pointer.
    if let Some(w) = unsafe { LiveWindow::from_raw(win) } {
        win_draw_end_live(w, cell, margin, start, end, highlight);
    }
}

pub fn reovim_end_search_hl() {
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
pub fn reovim_start_search_hl() {
    // SAFETY: `HIGHLIGHT_SEARCH`, `SEARCH_MATCH`, `SEARCH_TIMEOUT`, and `REDRAW_TIME` globals are live.
    unsafe {
        if *HIGHLIGHT_SEARCH == 0 || reovim_base::editor_globals::no_hlsearch() {
            return;
        }
        reovim_end_search_hl();
        crate::search::patterns::reovim_last_pat_prog(SEARCH_MATCH.cast());
        *SEARCH_TIMEOUT =
            crate::profile::reovim_profile_setlimit(*REDRAW_TIME, crate::os_time::reovim_os_hrtime);
    }
}
pub fn reovim_recording_mode(highlight: i32) {
    recording_mode(&Screen, highlight);
}
pub fn reovim_clearmode() {
    clear_mode(&Screen);
}
pub fn reovim_skip_showmode() -> bool {
    if reovim_base::editor_globals::global_busy() != 0
        || reovim_base::editor_globals::msg_silent() != 0
        || !is_redrawing_now()
        || has_pending_untyped_input()
    {
        reovim_base::editor_globals::set_redraw_mode(true);
        true
    } else {
        false
    }
}
pub fn reovim_unshowmode(force: bool) {
    if !is_redrawing_now() || (!force && has_pending_untyped_input()) {
        reovim_base::editor_globals::set_redraw_cmdline(true);
    } else {
        clear_mode(&Screen);
    }
}
fn compute_rtl_cursor_col(view_width: i32, wcol: i32, char_width: i32) -> i32 {
    view_width - wcol - char_width
}

fn setcursor_mayforce_live(w: LiveWindow<'_>, force: bool) {
    if !(force || is_redrawing_now()) {
        return;
    }
    // SAFETY: `w` is a live `win_T` and cursor/memline/grid hosts are initialized on the main thread.
    let (grid_handle, row, col) = unsafe {
        crate::cursor::viewport::reovim_validate_cursor(w.as_ptr());
        let mut row = w.read(win::WROW);
        let mut col = w.read(win::WCOL);
        if w.read(win::RIGHTLEFT) != 0 {
            let pos = w.read(win::CURSOR);
            let buf_ptr = w.buffer().map_or(ptr::null_mut(), |b| b.as_ptr());
            let line_ptr = crate::storage::memline::reovim_ml_get_buf(buf_ptr, pos.line);
            let cursor_bytes = if line_ptr.is_null() {
                &[]
            } else {
                let col_idx = usize::try_from(pos.col).unwrap_or(0);
                core::ffi::CStr::from_ptr(line_ptr.cast())
                    .to_bytes()
                    .get(col_idx..)
                    .unwrap_or(&[])
            };
            let width = if !cursor_bytes.is_empty()
                && crate::statusline::slice_cluster_cells(cursor_bytes) == 2
                && crate::unicode::reovim_isprint(
                    crate::utf8::reovim_utf_ptr2char(cursor_bytes.as_ptr()),
                    crate::value::expression::text::chartab(),
                ) {
                2
            } else {
                1
            };
            col = compute_rtl_cursor_col(w.view_width(), w.read(win::WCOL), width);
        }
        let grid = crate::grid::controller::abi::reovim_grid_grid_adjust(
            w.field_ptr(WIN_GRIDVIEW),
            &mut row,
            &mut col,
        );
        ((!grid.is_null()).then(|| (*grid).handle), row, col)
    };
    if let Some(handle) = grid_handle {
        crate::ui::reovim_ui_grid_cursor_goto(handle, row, col);
    }
}
/// # Safety
/// `win` must point to a live `win_T` on the main editor thread.
pub unsafe fn reovim_setcursor_mayforce(win: *mut c_void, force: bool) {
    // SAFETY: Caller supplies a live `win_T` pointer.
    if let Some(w) = unsafe { LiveWindow::from_raw(win) } {
        setcursor_mayforce_live(w, force);
    }
}

fn allocate_default_grid(h: &Screen) -> bool {
    let Some(_guard) = try_enter_allocating_grid() else {
        return false;
    };
    let rows = host::rows_val();
    let columns = host::columns_val();
    // SAFETY: Caller guarantees screen/grid globals are live; `_guard` clears `allocating_grid` on exit.
    unsafe {
        let grid = h.default_grid();
        if (!(*grid).chars.is_null() && rows == (*grid).rows && columns == (*grid).cols)
            || rows == 0
            || columns == 0
        {
            return false;
        }
        crate::grid::controller::abi::reovim_grid_grid_alloc(grid, rows, columns, true, true);
        let mut tab_count = reovim_base::editor_globals::tab_page_click_defs_size();
        crate::statusline::reovim_stl_clear_click_defs(
            (*h.tab_click_definitions()).cast(),
            tab_count,
        );
        *h.tab_click_definitions() = crate::statusline::reovim_stl_alloc_click_defs(
            (*h.tab_click_definitions()).cast(),
            columns,
            &mut tab_count,
        )
        .cast();
        reovim_base::editor_globals::set_tab_page_click_defs_size(tab_count);
        (*grid).comp_height = rows;
        (*grid).comp_width = columns;
        (*grid).handle = 1;
        true
    }
}
fn clear_screen(h: &Screen) {
    // SAFETY: Default grid and redraw globals are live on the main editor thread.
    unsafe {
        crate::message::reovim_msg_check_for_delay(false);
        let grid = h.default_grid();
        if host::starting_val() == 2 || (*grid).chars.is_null() {
            return;
        }
        let grid_rows = usize::try_from((*grid).rows).unwrap_or(0);
        if !(*grid).line_offset.is_null() && grid_rows > 0 {
            let offsets = core::slice::from_raw_parts((*grid).line_offset, grid_rows);
            for &offset in offsets {
                crate::grid::controller::abi::reovim_grid_grid_clear_line(
                    grid,
                    offset,
                    (*grid).cols,
                    true,
                );
            }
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
        let mut win_cur = host::firstwin_live_mut();
        while let Some(mut w) = win_cur {
            if w.as_ref().is_floating() {
                w.write(win::REDRAW_TYPE, 50);
            }
            win_cur = w.into_next();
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

fn clamp_tab_cmdheight(used: i64, rows: i32, min_rows: i32) -> Option<i64> {
    let max_height = i64::from((rows - min_rows + 1).max(1));
    (used > 0 && used > max_height).then_some(max_height)
}

/// Handles screen size changes, clamps tabpage `ch_used`, reallocates the default grid, and redraws.
pub fn reovim_screen_resize(width: i32, height: i32) {
    let h = &Screen;
    if reovim_base::editor_globals::updating_screen()
        || reovim_base::editor_globals::resizing_screen()
        || reovim_cmdline_number_prompt(crate::message::host::command_mode())
    {
        return;
    }
    if width < 0 || height < 0 {
        return;
    }
    // SAFETY: Screen dimension, tabpage, window, UI extension, and redraw globals are live on the main thread.
    unsafe {
        if *h.state() == 0x2001 || *h.state() == 0x4000 {
            *h.state().cast_mut() = 0x4000;
            return;
        }
        reovim_base::editor_globals::set_resizing_screen(true);
        *h.rows().cast_mut() = height;
        *h.columns().cast_mut() = width;
        check_size(
            crate::value::window::reovim_min_rows_for_all_tabpages(),
            MIN_COLUMNS,
            h,
        );
        if !crate::ui::reovim_ui_has(4) {
            let cur_rows = host::rows_val();
            let cur_tab_ptr = host::curtab_live().map_or(ptr::null_mut(), LiveTabpage::as_ptr);
            if let Some(clamped) = clamp_tab_cmdheight(
                *COMMAND_HEIGHT,
                cur_rows,
                crate::value::window::control::min_rows(cur_tab_ptr),
            ) {
                *COMMAND_HEIGHT = clamped;
                if let Some(mut cur_tab) = host::curtab_live_mut() {
                    cur_tab.write(tab::CH_USED, clamped);
                }
            }
            let mut tab = host::firsttab_live_mut();
            while let Some(mut t) = tab {
                if t.as_ptr() != cur_tab_ptr
                    && let Some(clamped) = clamp_tab_cmdheight(
                        t.read(tab::CH_USED),
                        cur_rows,
                        crate::value::window::control::min_rows(t.as_ptr()),
                    )
                {
                    t.write(tab::CH_USED, clamped);
                }
                tab = t.into_next();
            }
        }
        let height = host::rows_val();
        let width = host::columns_val();
        *OPTION_LINES = i64::from(height);
        *OPTION_COLUMNS = i64::from(width);
        crate::ui::retired::ui_call_grid_resize(1, width as i64, height as i64);
        let mut retries = 0;
        {
            let _resizing_guard = enter_resizing_autocmd();
            while allocate_default_grid(h) {
                crate::compositor::reovim_ui_comp_set_screen_valid(false);
                if !(*h.message_grid()).chars.is_null() {
                    SCREEN_FLAGS.with(|f| f.msg_grid_invalid.set(true));
                }
                *h.redrawing_disabled() += 1;
                crate::value::window::reovim_win_new_screensize();
                reovim_comp_col();
                *h.redrawing_disabled() -= 1;
                retries += 1;
                if retries > 3 {
                    break;
                }
                crate::autocmd::dispatch::reovim_autocmd_apply(
                    135,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    false,
                    host::curbuf_live().map_or(ptr::null_mut(), LiveBuffer::as_ptr),
                );
            }
        }
        reovim_redraw_all_later(50);
        if *h.state() != 0x3000 && *h.state() != 0x5000 {
            clear_screen(h);
        }
        if host::starting_val() != 2 {
            crate::value::window::reovim_maketitle();
            crate::cursor::viewport::reovim_changed_line_abv_curs();
            crate::cursor::viewport::reovim_invalidate_botline_win(
                host::curwin_live().map_or(ptr::null_mut(), LiveWindow::as_ptr),
            );
            let cmdline_offsets = core::slice::from_raw_parts(
                crate::options::host::cmdline_offsets(),
                CMDLINE_OFFSET_COUNT,
            );
            let cmdline_info = crate::completion::boundary::reovim_get_cmdline_info();
            let one_key = !cmdline_info.is_null()
                && *field::<bool>(cmdline_info, cmdline_offsets[CMDLINE_ONE_KEY_INDEX]);
            if *h.state() == 0x3000
                || *h.state() == 0x5000
                || reovim_base::editor_globals::exmode_active()
                || ((*h.state() & 8) != 0 && one_key)
            {
                if (*h.state() & 8) != 0 {
                    reovim_update_screen();
                }
                if !(*h.message_grid()).chars.is_null() {
                    crate::message::reovim_msg_grid_validate();
                }
                crate::compositor::reovim_ui_comp_set_screen_valid(true);
                crate::message::reovim_repeat_message();
            } else {
                if let Some(curwin) = host::curwin_live()
                    && curwin.read(win::SCROLLBIND) != 0
                {
                    crate::value::normal_mode::scrollbind::reovim_do_check_scrollbind(true);
                }
                if (*h.state() & 8) != 0 {
                    SCREEN_FLAGS.with(|f| f.redraw_popupmenu.set(false));
                    reovim_update_screen();
                    crate::completion::reovim_redrawcmdline();
                    if crate::popupmenu::reovim_pum_drawn() {
                        crate::completion::reovim_cmdline_pum_display(false);
                    }
                } else {
                    if let Some(curwin) = host::curwin_live() {
                        h.update_topline(curwin.raw());
                    }
                    if crate::popupmenu::reovim_pum_drawn() {
                        SCREEN_FLAGS.with(|f| f.redraw_popupmenu.set(false));
                        crate::input::complete::reovim_ins_compl_show_pum();
                    }
                    reovim_update_screen();
                    if is_redrawing_now() {
                        reovim_setcursor();
                    }
                }
            }
            crate::ui::reovim_ui_flush();
        }
        reovim_base::editor_globals::set_resizing_screen(false);
    }
}

/// Redraws all invalidated regions, windows, statuslines, and mode displays.
pub fn reovim_update_screen() -> i32 {
    let h = &Screen;
    if !is_redrawing_now()
        || reovim_base::editor_globals::updating_screen()
        || reovim_cmdline_number_prompt(crate::message::host::command_mode())
    {
        return 0;
    }
    // SAFETY: Grids, windows, buffers, highlights, and compositor globals are live on the main thread.
    unsafe {
        if SCREEN_FLAGS.with(|f| f.may_intro.get()) && !retired::may_show_intro() {
            let mut first_win = host::firstwin_live_mut();
            schedule(first_win.as_mut(), 40);
            SCREEN_FLAGS.with(|f| f.may_intro.set(false));
        }
        let global_status = crate::value::window::reovim_global_stl_height() > 0;
        if SCREEN_FLAGS.with(|f| f.resizing_autocmd.get()) || (*h.default_grid()).chars.is_null() {
            return 0;
        }
        if *NEED_DIFF_REDRAW {
            reovim_display::diff::reovim_diff_redraw(true);
        }
        let mut kind = reovim_base::editor_globals::must_redraw();
        reovim_base::editor_globals::set_must_redraw(0);
        reovim_base::editor_globals::set_updating_screen(true);
        *DISPLAY_TICK = (*DISPLAY_TICK).wrapping_add(1);
        if crate::grid::controller::schar_cache_clear_if_full() {
            kind = kind.max(50);
        }
        if *MESSAGE_DID_SCROLL {
            *MESSAGE_DID_SCROLL = false;
            reovim_base::editor_globals::set_msg_scrolled_at_flush(0);
        }
        if kind >= 50 || !(*h.default_grid()).valid {
            crate::compositor::reovim_ui_comp_set_screen_valid(false);
        }
        if *MESSAGE_SCROLLED != 0 || SCREEN_FLAGS.with(|f| f.msg_grid_invalid.get()) {
            reovim_base::editor_globals::set_clear_cmdline(true);
            let rows = host::rows_val();
            let columns = host::columns_val();
            let command_height = host::command_height_val();
            let valid = (rows - crate::message::reovim_msg_scrollsize()).max(0);
            let msg_grid = h.message_grid();
            if !(*msg_grid).chars.is_null() && !(*msg_grid).line_offset.is_null() && (*msg_grid).rows > 0 {
                let msg_rows = (*msg_grid).rows as usize;
                let offsets = core::slice::from_raw_parts((*msg_grid).line_offset, msg_rows);
                let clear_end =
                    usize::try_from(crate::message::reovim_msg_scrollsize().min((*msg_grid).rows))
                        .unwrap_or(0);
                for (i, &offset) in offsets[..clear_end].iter().enumerate() {
                    crate::grid::controller::abi::reovim_grid_grid_clear_line(
                        msg_grid,
                        offset,
                        (*msg_grid).cols,
                        (i as i64) < command_height,
                    );
                }
            }
            (*msg_grid).throttled = false;
            let mut invalidated = false;
            if kind == 40 && !crate::ui::reovim_ui_has(6) && *MESSAGE_SCROLLED != 0 {
                invalidated = crate::compositor::reovim_ui_comp_set_screen_valid(false);
                let def_grid = h.default_grid();
                if !(*def_grid).line_offset.is_null() && (*def_grid).rows > 0 {
                    let def_rows = (*def_grid).rows as usize;
                    let offsets = core::slice::from_raw_parts((*def_grid).line_offset, def_rows);
                    let start = usize::try_from(valid).unwrap_or(0);
                    let end = usize::try_from(
                        (i64::from(rows) - command_height).clamp(0, i64::from((*def_grid).rows)),
                    )
                    .unwrap_or(0);
                    if start < end {
                        for &offset in &offsets[start..end] {
                            crate::grid::controller::abi::reovim_grid_grid_clear_line(
                                def_grid,
                                offset,
                                columns,
                                false,
                            );
                        }
                    }
                }
                let mut win_cur = host::firstwin_live_mut();
                while let Some(mut w) = win_cur {
                    if !w.read(win::FLOATING) {
                        let bot = end_row(w.as_ref());
                        if bot > valid {
                            let next_redraw = w.read(win::REDRAW_TYPE).max(40);
                            w.write(win::REDRAW_TYPE, next_redraw);
                        }
                        if !global_status && bot + w.read(win::STATUS_HEIGHT) > valid {
                            w.write(win::REDR_STATUS, true);
                        }
                    }
                    win_cur = w.into_next();
                }
                if global_status
                    && i64::from(rows) - command_height - 1 > i64::from(valid)
                    && let Some(mut curwin) = host::curwin_live_mut()
                {
                    curwin.write(win::REDR_STATUS, true);
                }
            }
            crate::message::reovim_msg_grid_set_pos(rows - command_height as i32, false);
            SCREEN_FLAGS.with(|f| f.msg_grid_invalid.set(false));
            if invalidated {
                crate::compositor::reovim_ui_comp_set_screen_valid(true);
            }
            *MESSAGE_SCROLLED = 0;
            reovim_base::editor_globals::set_msg_scrolled_at_flush(0);
            reovim_base::editor_globals::set_msg_grid_scroll_discount(0);
            *NEED_WAIT_RETURN = false;
        }
        crate::value::window::reovim_win_ui_flush(true);
        crate::completion::reovim_compute_cmdrow();
        let mut highlights_changed = false;
        if reovim_base::editor_globals::need_highlight_changed() {
            crate::highlight_group::reovim_highlight_changed();
            highlights_changed = true;
        }
        if kind == 50 {
            clear_screen(h);
            crate::completion::reovim_cmdline_screen_cleared();
            if crate::ui::reovim_ui_has(4) {
                retired::ui_call_msg_clear();
            }
            kind = 40;
            reovim_base::editor_globals::set_must_redraw(0);
        } else if !(*h.default_grid()).valid {
            crate::grid::controller::abi::reovim_grid_grid_invalidate(h.default_grid());
            (*h.default_grid()).valid = true;
        }
        if kind == 40
            && reovim_base::editor_globals::clear_cmdline()
            && !crate::ui::reovim_ui_has(4)
        {
            let rows = host::rows_val();
            crate::grid::controller::abi::reovim_grid_grid_clear(
                h.default_view().cast_mut().cast(),
                rows - host::command_height_val() as i32,
                rows,
                0,
                host::columns_val(),
                0,
            );
        }
        crate::compositor::reovim_ui_comp_set_screen_valid(true);
        crate::decoration::reovim_decor_providers_start();
        if crate::highlight::core::abi::reovim_hlcore_win_check_ns_hl(ptr::null_mut()) {
            reovim_base::editor_globals::set_redraw_cmdline(true);
            reovim_base::editor_globals::set_redraw_tabline(true);
        }
        if reovim_base::editor_globals::clear_cmdline() {
            crate::message::reovim_msg_check_for_delay(false);
        }
        if let Some(mut curwin) = host::curwin_live_mut() {
            if curwin.read(win::REDRAW_TYPE) < 40 {
                let width = if curwin.read(win::NUMBER) != 0
                    || curwin.read(win::RELATIVENUMBER) != 0
                    || *curwin.read(win::STATUSCOLUMN) != 0
                {
                    number_width_live(&mut curwin)
                } else {
                    0
                };
                if curwin.read(win::NRWIDTH) != width {
                    curwin.write(win::REDRAW_TYPE, 40);
                }
            }
            if curwin.read(win::REDRAW_TYPE) == 20 {
                crate::cursor::viewport::reovim_update_curswant();
            }
        }
        if reovim_base::editor_globals::redraw_tabline() || kind >= 40 {
            crate::highlight::core::abi::reovim_hlcore_update_window_hl(
                host::curwin_live().map_or(ptr::null_mut(), LiveWindow::as_ptr),
                kind >= 40,
            );
            let cur_tab_ptr = host::curtab_live().map_or(ptr::null_mut(), LiveTabpage::as_ptr);
            for t in host::tabpages_live_iter() {
                if t.as_ptr() != cur_tab_ptr
                    && let Some(tw) = t.current_win()
                {
                    crate::highlight::core::abi::reovim_hlcore_update_window_hl(
                        tw.as_ptr(),
                        kind >= 40,
                    );
                }
            }
            crate::statusline::reovim_draw_tabline();
        }
        let mut win_cur = host::firstwin_live_mut();
        while let Some(mut w) = win_cur {
            crate::highlight::core::abi::reovim_hlcore_update_window_hl(
                w.as_ptr(),
                kind >= 40 || highlights_changed,
            );
            let win_ptr = w.as_ptr();
            if let Some(mut live_buf) = w.linked_mut::<BufferTag>(win::BUFFER)
                && live_buf.read(buf::MOD_SET)
            {
                let buf_ptr = live_buf.as_ptr();
                if live_buf.read(buf::MOD_TICK_SYN) < *DISPLAY_TICK
                    && crate::syntax::reovim_syntax_present(win_ptr)
                {
                    crate::syntax::reovim_syn_stack_apply_changes(buf_ptr);
                    live_buf.write(buf::MOD_TICK_SYN, *DISPLAY_TICK);
                }
                if live_buf.read(buf::MOD_TICK_DECOR) < *DISPLAY_TICK {
                    crate::decoration::reovim_decor_providers_invoke_buf(buf_ptr);
                    live_buf.write(buf::MOD_TICK_DECOR, *DISPLAY_TICK);
                }
            }
            win_cur = w.into_next();
        }
        let mut did_one = false;
        *SEARCH_PROGRAM = ptr::null_mut();
        win_cur = host::firstwin_live_mut();
        while let Some(mut w) = win_cur {
            let win_ptr = w.as_ptr();
            let grid = w.field_ptr(WIN_GRID);
            if w.read(win::REDRAW_TYPE) == 50 && w.read(win::FLOATING) && !(*grid).chars.is_null() {
                crate::grid::controller::abi::reovim_grid_grid_invalidate(grid);
                w.write(win::REDRAW_TYPE, 40);
            }
            crate::highlight::core::abi::reovim_hlcore_win_check_ns_hl(win_ptr);
            crate::grid::controller::abi::reovim_grid_win_grid_alloc(win_ptr);
            if w.read(win::BORDER_REDRAW) || w.read(win::REDRAW_TYPE) >= 40 {
                crate::grid::controller::abi::reovim_grid_grid_draw_border(
                    w.field_ptr(WIN_GRID).cast(),
                    w.field_ptr(win::CONFIG).cast(),
                    w.field_ptr(win::BORDER_ADJ).cast::<i32>(),
                    w.read(win::BLEND) as i32,
                    w.read(win::NS_HL_ATTR),
                );
            }
            if w.read(win::REDRAW_TYPE) != 0 {
                if !did_one {
                    did_one = true;
                    reovim_start_search_hl();
                }
                reovim_win_update(w.raw());
            }
            if w.read(win::REDR_STATUS) {
                crate::statusline::reovim_win_redr_winbar(win_ptr);
                crate::statusline::reovim_win_redr_status(win_ptr);
            }
            win_cur = w.into_next();
        }
        if did_one {
            for w in host::windows_live_iter() {
                draw_sep_connectors_win(w);
            }
        }
        reovim_end_search_hl();
        if crate::popupmenu::reovim_pum_drawn() && *MUST_REDRAW_POPUP {
            crate::highlight::core::abi::reovim_hlcore_win_check_ns_hl(
                host::curwin_live().map_or(ptr::null_mut(), LiveWindow::as_ptr),
            );
            crate::popupmenu::reovim_pum_redraw();
        } else if (*h.state() & 8) != 0 {
            crate::popupmenu::reovim_pum_check_clear();
        }
        crate::highlight::core::abi::reovim_hlcore_win_check_ns_hl(ptr::null_mut());
        win_cur = host::firstwin_live_mut();
        while let Some(mut w) = win_cur {
            if let Some(mut live_buf) = w.linked_mut::<BufferTag>(win::BUFFER) {
                live_buf.write(buf::MOD_SET, false);
            }
            win_cur = w.into_next();
        }
        reovim_base::editor_globals::set_updating_screen(false);
        if reovim_base::editor_globals::need_maketitle() != 0 {
            crate::value::window::reovim_maketitle();
        }
        if reovim_base::editor_globals::clear_cmdline()
            || reovim_base::editor_globals::redraw_cmdline()
            || reovim_base::editor_globals::redraw_mode()
        {
            reovim_showmode();
        }
        if SCREEN_FLAGS.with(|f| f.may_intro.get()) {
            retired::intro_message(false);
        }
        crate::message::reovim_repeat_message();
        crate::decoration::reovim_decor_providers_invoke_end();
        if !crate::ui::reovim_ui_has(0) {
            reovim_base::editor_globals::set_cmdline_was_last_drawn(false);
        }
        1
    }
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct CursorPosition {
    pub line: i32,
    pub column: i32,
    pub additional: i32,
}

#[derive(Clone, Copy)]
struct CursorInfoSnapshot {
    position: reovim_base::Position,
    virtcol: i32,
    topline: i32,
    line_count: i32,
    topfill: i32,
    empty: bool,
    recording: i32,
    state: i32,
    visual_mode: i32,
    visual_pos: CursorPosition,
}

impl CursorInfoSnapshot {
    fn from_window(
        win: LiveWindow<'_>,
        empty: bool,
        recording: i32,
        state: i32,
        visual_mode: i32,
        visual_pos: CursorPosition,
    ) -> Self {
        Self {
            position: win.read(win::CURSOR),
            virtcol: win.read(win::VIRTUAL_COLUMN),
            topline: win.read(win::TOPLINE),
            line_count: win.buffer().map_or(0, LiveBuffer::line_count),
            topfill: win.read(win::TOPFILL),
            empty,
            recording,
            state,
            visual_mode,
            visual_pos,
        }
    }

    fn differs_from(&self, prev: &Self, force: bool, visual_active: bool) -> bool {
        force
            || self.position.line != prev.position.line
            || self.position.col != prev.position.col
            || self.virtcol != prev.virtcol
            || self.position.extra != prev.position.extra
            || self.topline != prev.topline
            || self.line_count != prev.line_count
            || self.topfill != prev.topfill
            || self.empty != prev.empty
            || self.recording != prev.recording
            || self.state != prev.state
            || (visual_active
                && (self.visual_mode != prev.visual_mode
                    || self.visual_pos.line != prev.visual_pos.line
                    || self.visual_pos.column != prev.visual_pos.column
                    || self.visual_pos.additional != prev.visual_pos.additional))
    }

    fn has_changed(&self, win: LiveWindow<'_>, force: bool, visual_active: bool) -> bool {
        let old_vis_pos = win.read(win::STL_VISUAL_POS);
        let prev = Self {
            position: win.read(win::STL_CURSOR),
            virtcol: win.read(win::STL_VIRTCOL),
            topline: win.read(win::STL_TOPLINE),
            line_count: win.read(win::STL_LINE_COUNT),
            topfill: win.read(win::STL_TOPFILL),
            empty: win.read(win::STL_EMPTY) != 0,
            recording: win.read(win::STL_RECORDING),
            state: win.read(win::STL_STATE),
            visual_mode: win.read(win::STL_VISUAL_MODE),
            visual_pos: CursorPosition {
                line: old_vis_pos.line,
                column: old_vis_pos.col,
                additional: old_vis_pos.extra,
            },
        };
        self.differs_from(&prev, force, visual_active)
    }

    fn write_to_window(&self, win: &mut LiveWindowMut<'_>, visual_active: bool) {
        win.write(win::STL_CURSOR, self.position);
        win.write(win::STL_VIRTCOL, self.virtcol);
        win.write(win::STL_EMPTY, u8::from(self.empty));
        win.write(win::STL_TOPLINE, self.topline);
        win.write(win::STL_LINE_COUNT, self.line_count);
        win.write(win::STL_TOPFILL, self.topfill);
        win.write(win::STL_RECORDING, self.recording);
        win.write(win::STL_STATE, self.state);
        if visual_active {
            win.write(win::STL_VISUAL_MODE, self.visual_mode);
            win.write(
                win::STL_VISUAL_POS,
                reovim_base::Position {
                    line: self.visual_pos.line,
                    col: self.visual_pos.column,
                    extra: self.visual_pos.additional,
                },
            );
        }
    }
}

/// Checks whether statusline/ruler cursor metadata changed and schedules status redraws.
pub fn reovim_show_cursor_info_later(force: bool) {
    let h = &Screen;
    let state = crate::input::state::reovim_get_real_state();
    let Some(curwin) = host::curwin_live() else {
        return;
    };
    let position = curwin.read(win::CURSOR);
    let buf_ptr = curwin.buffer().map_or(ptr::null_mut(), |b| b.as_ptr());
    // SAFETY: `Screen.state()` and memline buffer for `curwin` are live on the main thread.
    let empty = unsafe {
        (*h.state() & 0x10) == 0
            && *crate::storage::memline::reovim_ml_get_buf(buf_ptr, position.line) == 0
    };
    h.validate_virtual_column(curwin.raw());
    let Some(mut curwin) = host::curwin_live_mut() else {
        return;
    };
    let global_winbar_nonempty = host::winbar_nonempty();
    // SAFETY: `visual_active` and `VISUAL_POSITION` globals are live on the main thread.
    let (visual_active, vis_pos) = unsafe { (*host::visual_active(), *VISUAL_POSITION) };
    let recording = reovim_base::editor_globals::reg_recording();
    let visual_mode = reovim_base::editor_globals::visual_mode();
    let snapshot = CursorInfoSnapshot::from_window(
        curwin.as_ref(),
        empty,
        recording,
        state,
        visual_mode,
        vis_pos,
    );
    if snapshot.has_changed(curwin.as_ref(), force, visual_active) {
        if curwin.read(win::STATUS_HEIGHT) != 0
            || crate::value::window::reovim_global_stl_height() != 0
        {
            curwin.write(win::REDR_STATUS, true);
        } else {
            reovim_base::editor_globals::set_redraw_cmdline(true);
        }
        if global_winbar_nonempty || !curwin.read_cstr_bytes(win::WINBAR).is_empty() {
            curwin.write(win::REDR_STATUS, true);
        }
        reovim_redraw_custom_title_later();
    }
    snapshot.write_to_window(&mut curwin, visual_active);
}

fn mode_label(
    state: i32,
    reverse_insert: bool,
    restart_edit: i32,
    has_terminal: bool,
) -> (bool, Option<&'static core::ffi::CStr>) {
    if (state & 0x80) != 0 {
        (false, Some(c" TERMINAL"))
    } else if (state & 0x200) != 0 {
        (false, Some(c" VREPLACE"))
    } else if (state & 0x100) != 0 {
        (false, Some(c" REPLACE"))
    } else if (state & 0x10) != 0 {
        (reverse_insert, Some(c" INSERT"))
    } else if matches!(restart_edit, 73 | 105 | 97 | 65) {
        let text = if has_terminal {
            c" (terminal)"
        } else {
            c" (insert)"
        };
        (false, Some(text))
    } else if restart_edit == i32::from(b'R') {
        (false, Some(c" (replace)"))
    } else if restart_edit == i32::from(b'V') {
        (false, Some(c" (vreplace)"))
    } else {
        (false, None)
    }
}

fn visual_mode_label(visual_select: bool, visual_mode: i32) -> &'static core::ffi::CStr {
    let selection = i32::from(visual_select) * 4
        + i32::from(visual_mode == 22) * 2
        + i32::from(visual_mode == i32::from(b'V'));
    match selection {
        0 => c" VISUAL",
        1 => c" VISUAL LINE",
        2 => c" VISUAL BLOCK",
        4 => c" SELECT",
        5 => c" SELECT LINE",
        _ => c" SELECT BLOCK",
    }
}

fn should_display_mode(
    show_mode_opt: bool,
    msg_silent: i32,
    state: i32,
    restart_edit: i32,
    visual_active: bool,
) -> bool {
    show_mode_opt
        && msg_silent == 0
        && ((state & (0x80 | 0x10)) != 0 || restart_edit != 0 || visual_active)
}

fn submode_extra_highlight(edit_submode_highl: i32, default_highlight: i32) -> i32 {
    if edit_submode_highl < HIGHLIGHT_COUNT {
        edit_submode_highl
    } else {
        default_highlight
    }
}

fn submode_fits(
    available_width: i32,
    submode_width: i32,
    pre_width: i32,
    extra_width: i32,
) -> (i32, bool) {
    let remaining = available_width - extra_width;
    let fits_main = remaining > 0 && remaining - pre_width - submode_width > 0;
    (remaining, fits_main)
}

/// Displays the current insert/replace/visual/recording mode indicator on the command line.
pub fn reovim_showmode() -> i32 {
    let h = &Screen;
    // SAFETY: Mode, message, option, and screen globals are live on the main editor thread.
    unsafe {
        crate::message::reovim_msg_ext_ui_flush();
        crate::message::reovim_msg_grid_validate();
        let mut length = 0;
        let do_mode = should_display_mode(
            *h.show_mode_option() != 0,
            reovim_base::editor_globals::msg_silent(),
            *h.state(),
            reovim_base::editor_globals::restart_edit(),
            *crate::value::window::host::visual_active(),
        );
        let can_show = host::command_height_val() != 0 || crate::ui::reovim_ui_has(4);
        if (do_mode || reovim_base::editor_globals::reg_recording() != 0) && can_show {
            if reovim_skip_showmode() {
                return 0;
            }
            let saved_wait = *NEED_WAIT_RETURN;
            crate::message::reovim_msg_check_for_delay(false);
            let mut need_clear = reovim_base::editor_globals::clear_cmdline();
            if reovim_base::editor_globals::clear_cmdline() && *COMMAND_ROW < host::rows_val() - 1
            {
                crate::message::reovim_msg_clr_cmdline();
            }
            reovim_msg_pos_mode();
            let highlight = MODE_HIGHLIGHT;
            *MESSAGE_NO_MORE = true;
            let saved_lines = reovim_base::editor_globals::lines_left();
            reovim_base::editor_globals::set_lines_left(0);
            if do_mode {
                crate::message::reovim_msg_puts_hl(c"--".as_ptr().cast(), highlight, false);
                if !(*h.edit_submode()).is_null() && !crate::options::reovim_shortmess(b'c' as i32)
                {
                    let available = if crate::ui::reovim_ui_has(4) {
                        i32::MAX
                    } else {
                        (host::rows_val() - *h.message_row()) * host::columns_val() - 3
                    };
                    let extra_width = if !(*EDIT_SUBMODE_EXTRA).is_null() {
                        crate::statusline::string_width(*EDIT_SUBMODE_EXTRA)
                    } else {
                        0
                    };
                    let pre_width = if !(*EDIT_SUBMODE_PRE).is_null() {
                        crate::statusline::string_width(*EDIT_SUBMODE_PRE)
                    } else {
                        0
                    };
                    let sub_width = crate::statusline::string_width(*h.edit_submode());
                    let (remaining, fits_main) =
                        submode_fits(available, sub_width, pre_width, extra_width);
                    if remaining > 0 {
                        if fits_main {
                            if !(*EDIT_SUBMODE_PRE).is_null() {
                                crate::message::reovim_msg_puts_hl(
                                    *EDIT_SUBMODE_PRE,
                                    highlight,
                                    false,
                                );
                            }
                            crate::message::reovim_msg_puts_hl(*h.edit_submode(), highlight, false);
                        }
                        if !(*EDIT_SUBMODE_EXTRA).is_null() {
                            crate::message::reovim_msg_puts_hl(
                                c" ".as_ptr().cast(),
                                highlight,
                                false,
                            );
                            let extra_highlight = submode_extra_highlight(
                                reovim_base::editor_globals::edit_submode_highl(),
                                highlight,
                            );
                            crate::message::reovim_msg_puts_hl(
                                *EDIT_SUBMODE_EXTRA,
                                extra_highlight,
                                false,
                            );
                        }
                    }
                } else {
                    let put_mode = |text: &core::ffi::CStr| {
                        crate::message::reovim_msg_puts_hl(text.as_ptr().cast(), highlight, false);
                    };
                    let has_terminal =
                        host::curbuf_live().is_some_and(|b| !b.read(buf::TERMINAL).is_null());
                    let (reverse, primary) = mode_label(
                        *h.state(),
                        *REVERSE_INSERT != 0,
                        reovim_base::editor_globals::restart_edit(),
                        has_terminal,
                    );
                    if reverse {
                        put_mode(c" REVERSE");
                    }
                    if let Some(label) = primary {
                        put_mode(label);
                    }
                    if (*h.state() & 0x20) != 0 {
                        if host::curwin_live().is_some_and(|w| w.read(win::ARABIC) != 0) {
                            put_mode(c" Arabic");
                        } else if crate::input::digraph::reovim_get_keymap_str(
                            host::curwin_live().map_or(ptr::null_mut(), LiveWindow::as_ptr),
                            c" (%s)".as_ptr().cast_mut().cast(),
                            NAME_BUFFER,
                            NAME_BUFFER_SIZE,
                        ) > 0
                        {
                            crate::message::reovim_msg_puts_hl(NAME_BUFFER, highlight, false);
                        }
                    }
                    if (*h.state() & 0x10) != 0 && *PASTE != 0 {
                        put_mode(c" (paste)");
                    }
                    if *crate::value::window::host::visual_active() {
                        put_mode(visual_mode_label(
                            *VISUAL_SELECT,
                            reovim_base::editor_globals::visual_mode(),
                        ));
                    }
                    put_mode(c" --");
                }
                need_clear = true;
            }
            if reovim_base::editor_globals::reg_recording() != 0 && (*h.edit_submode()).is_null() {
                recording_mode(h, highlight);
                need_clear = true;
            }
            reovim_base::editor_globals::set_mode_displayed(true);
            if need_clear
                || reovim_base::editor_globals::clear_cmdline()
                || reovim_base::editor_globals::redraw_mode()
            {
                crate::message::reovim_msg_clr_eos();
            }
            reovim_base::editor_globals::set_msg_didout(false);
            length = reovim_base::editor_globals::msg_col();
            reovim_base::editor_globals::set_msg_col(0);
            *MESSAGE_NO_MORE = false;
            reovim_base::editor_globals::set_lines_left(saved_lines);
            *NEED_WAIT_RETURN = saved_wait;
        } else if reovim_base::editor_globals::clear_cmdline()
            && reovim_base::editor_globals::msg_silent() == 0
        {
            crate::message::reovim_msg_clr_cmdline();
        } else if reovim_base::editor_globals::redraw_mode() {
            reovim_msg_pos_mode();
            crate::message::reovim_msg_clr_eos();
        }
        crate::message::reovim_msg_ext_flush_showmode();
        if *crate::value::window::host::visual_active() {
            crate::value::normal_mode::showcmd::reovim_clear_showcmd();
        }
        crate::statusline::reovim_redraw_ruler();
        reovim_base::editor_globals::set_redraw_cmdline(false);
        reovim_base::editor_globals::set_redraw_mode(false);
        reovim_base::editor_globals::set_clear_cmdline(false);
        length
    }
}

pub use crate::value::abi_types::WindowLine;

/// Computes modified line ranges and invalidates cached window lines during `win_update`.
pub(crate) fn reovim_win_update_modified_range(
    win: &mut LiveWindowMut<'_>,
    buffer: LiveBuffer<'_>,
    redraw_type: &mut i32,
    rows: &mut UpdateRows,
) {
    let win_ptr = win.as_ptr();
    let top_end = &mut rows.top_end;
    let modified_top = &mut rows.modified_top;
    let modified_bottom = &mut rows.modified_bottom;
    let top_to_modified = &mut rows.top_to_modification;
    let number_width = if win.read(win::NUMBER) != 0
        || win.read(win::RELATIVENUMBER) != 0
        || !win.as_ref().read_cstr_bytes(win::STATUSCOLUMN).is_empty()
    {
        number_width_live(win)
    } else {
        0
    };
    if win.read(win::NRWIDTH) != number_width {
        *redraw_type = 40;
        // SAFETY: `win_ptr` is a live `win_T` on the main editor thread.
        unsafe { crate::cursor::viewport::reovim_changed_line_abv_curs_win(win_ptr) };
        win.write(win::NRWIDTH, number_width);
        return;
    }
    *modified_top = win.read(win::REDRAW_TOP);
    let bottom = win.read(win::REDRAW_BOT);
    *modified_bottom = if bottom != 0 { bottom + 1 } else { 0 };
    // SAFETY: `win_ptr`, `SEARCH_PROGRAM`, decoration, and syntax globals are live on the main thread.
    unsafe {
        if buffer.read(buf::MOD_SET) {
            let top = buffer.read(buf::MOD_TOP);
            if *modified_top == 0 || *modified_top > top {
                *modified_top = top;
                if crate::syntax::reovim_syntax_present(win_ptr) {
                    *modified_top = (*modified_top - buffer.read(buf::SYN_SYNC_LINEBREAKS)).max(1);
                }
            }
            let bottom = buffer.read(buf::MOD_BOT);
            if *modified_bottom == 0 || *modified_bottom < bottom {
                *modified_bottom = bottom;
            }
            let program = *SEARCH_PROGRAM;
            if !program.is_null()
                && crate::regex::boundaries::reovim_regex_multiline(program.cast()) != 0
            {
                *top_to_modified = true;
            } else {
                let mut cur = win.read(WIN_MATCH_HEAD).cast_const();
                while let Some(item) = cur.as_ref() {
                    if !item.regexp.prog.is_null()
                        && crate::regex::boundaries::reovim_regex_multiline(item.regexp.prog) != 0
                    {
                        *top_to_modified = true;
                        break;
                    }
                    cur = item.next.cast_const();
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
        if *modified_top != 0 && crate::decoration_lifecycle::reovim_win_lines_concealed(win_ptr) {
            let init_top = win.read(win::TOPLINE);
            let valid_len = usize::try_from(win.read(win::LINES_VALID)).unwrap_or(0);
            let has_foldcolumn = reovim_compute_foldcolumn(win.raw(), 0) > 0;
            let lines = window_lines_mut(win, valid_len);
            let (top, bottom) = concealed_modified_bounds(
                lines,
                init_top,
                *modified_top,
                *modified_bottom,
                has_foldcolumn,
            );
            crate::fold::reovim_fold_has(win_ptr, *modified_top, modified_top, ptr::null_mut());
            *modified_top = (*modified_top).min(top);
            *modified_bottom -= 1;
            crate::fold::reovim_fold_has(
                win_ptr,
                *modified_bottom,
                ptr::null_mut(),
                modified_bottom,
            );
            *modified_bottom += 1;
            *modified_bottom = (*modified_bottom).max(bottom);
        }
        let top = win.read(win::TOPLINE);
        if *modified_top != 0 && *modified_top < top {
            if *modified_bottom > top {
                *modified_top = top;
            } else if crate::syntax::reovim_syntax_present(win_ptr) {
                *top_end = 1;
            }
        }
    }
}

/// Computes top-row redraw bounds and concealed topline for `win_update`.
pub(crate) fn reovim_win_update_top_rows(
    win: &mut LiveWindowMut<'_>,
    buffer: LiveBuffer<'_>,
    redraw_type: &mut i32,
    top_end: &mut i32,
) -> i32 {
    let win_ptr = win.as_ptr();
    win.write(win::REDRAW_TOP, 0);
    win.write(win::REDRAW_BOT, 0);
    reovim_base::editor_globals::set_search_hl_has_cursor_lnum(0);
    if *redraw_type == 30 {
        let valid_len = usize::try_from(win.read(win::LINES_VALID)).unwrap_or(0);
        let upd_rows = win.read(win::UPD_ROWS);
        let lines = window_lines_mut(win, valid_len);
        if let Some(rows) = top_rows_for_upd(lines, upd_rows) {
            *top_end = rows;
        }
        *redraw_type = if *top_end == 0 { 40 } else { 10 };
    }
    let mut top = win.read(win::TOPLINE);
    let line_count = buffer.line_count();
    // SAFETY: `win_ptr` is a live `win_T` and decoration/fold queries run on the main thread.
    unsafe {
        while top < line_count
            && crate::decoration::reovim_decor_conceal_line(win_ptr, top - 1, false)
        {
            top += 1;
            crate::fold::reovim_fold_has(win_ptr, top, ptr::null_mut(), &mut top);
        }
    }
    top
}

fn window_lines_mut<'a>(win: &'a mut LiveWindowMut<'_>, len: usize) -> &'a mut [WindowLine] {
    if len == 0 {
        return &mut [];
    }
    let cap = usize::try_from(win.read(WIN_LINES_SIZE))
        .unwrap_or(0)
        .saturating_add(1);
    let ptr = win.read(win::LINES).cast::<WindowLine>();
    if ptr.is_null() {
        &mut []
    } else {
        // SAFETY: `LiveWindowMut` guarantees `w_lines` allocates `w_lines_size + 1` `WindowLine` entries.
        unsafe { core::slice::from_raw_parts_mut(ptr, len.min(cap)) }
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
pub(crate) fn reovim_win_update_scroll_cache(
    win: &mut LiveWindowMut<'_>,
    redraw_type: &mut i32,
    concealed_top: i32,
    rows: &mut UpdateRows,
) {
    let win_ptr = win.as_ptr();
    let modified_top = rows.modified_top;
    let top_end = &mut rows.top_end;
    let middle_start = &mut rows.middle_start;
    let middle_end = &mut rows.middle_end;
    let bottom_start = &mut rows.bottom_start;
    let bottom_scroll_start = &mut rows.bottom_scroll_start;
    let scrolled_down = &mut rows.scrolled_down;
    // SAFETY: `win` is live and `w_lines` includes its sentinel entry on the main editor thread.
    unsafe {
        if matches!(*redraw_type, 10 | 35 | 20 | 25)
            && !win.read(win::BOTFILL)
            && !win.read(win::OLD_BOTFILL)
        {
            let first_line = window_lines_mut(win, 1)[0];
            if modified_top != 0
                && win.read(win::TOPLINE) == modified_top
                && (!first_line.valid || concealed_top == first_line.line)
            {
                // The unchanged topline begins a modification; later changed-line scrolling handles it.
            } else if first_line.valid
                && (concealed_top < first_line.line
                    || (concealed_top == first_line.line
                        && win.read(win::TOPFILL) > win.read(win::OLD_TOPFILL)))
            {
                let distance = if crate::decoration_lifecycle::reovim_win_lines_concealed(win_ptr) {
                    let mut count = 0;
                    let mut line = win.read(win::TOPLINE);
                    while line < first_line.line {
                        count += i32::from(!crate::decoration::reovim_decor_conceal_line(
                            win_ptr,
                            line - 1,
                            false,
                        ));
                        if count >= win.as_ref().view_height() - 2 {
                            break;
                        }
                        crate::fold::reovim_fold_has(win_ptr, line, ptr::null_mut(), &mut line);
                        line += 1;
                    }
                    count
                } else {
                    first_line.line - win.read(win::TOPLINE)
                };
                if distance < win.as_ref().view_height() - 2 {
                    let mut rows = crate::cursor::plines::reovim_plines_m_win(
                        win_ptr,
                        win.read(win::TOPLINE),
                        first_line.line - 1,
                        win.as_ref().view_height(),
                    );
                    if first_line.line != win.read(win::TOPLINE) {
                        rows +=
                            crate::value::window::host::get_window_fill(win_ptr, first_line.line)
                                - win.read(win::OLD_TOPFILL);
                    }
                    if rows != 0 && rows < win.as_ref().view_height() - 2 {
                        reovim_win_scroll_lines(win_ptr, 0, rows);
                        *bottom_scroll_start = 0;
                        if win.read(win::LINES_VALID) != 0 {
                            *top_end = rows;
                            *scrolled_down = true;
                            let valid = (win.read(win::LINES_VALID) + distance)
                                .min(win.as_ref().view_height());
                            win.write(win::LINES_VALID, valid);
                            let valid_usize = usize::try_from(valid).unwrap_or(0);
                            let dist_usize = usize::try_from(distance).unwrap_or(0);
                            let lines = window_lines_mut(win, valid_usize + 1);
                            shift_window_lines_down(lines, valid_usize, dist_usize, 0, false);
                        }
                    } else {
                        *middle_start = 0;
                    }
                } else {
                    *middle_start = 0;
                }
            } else {
                let valid_len = usize::try_from(win.read(win::LINES_VALID)).unwrap_or(0);
                let topline = win.read(win::TOPLINE);
                let found_row = find_cached_topline(window_lines_mut(win, valid_len), topline);
                if let Some((found, mut row)) = found_row {
                    if first_line.line == topline {
                        row += win.read(win::OLD_TOPFILL);
                    } else {
                        row += crate::value::window::host::get_window_fill(win_ptr, topline);
                    }
                    row -= win.read(win::TOPFILL);
                    if row > 0 {
                        reovim_win_scroll_lines(win_ptr, 0, -row);
                        *bottom_start = win.as_ref().view_height() - row;
                        *bottom_scroll_start = *bottom_start;
                    }
                    if (row == 0 || *bottom_start < 999) && valid_len != 0 {
                        let view_height = win.as_ref().view_height();
                        let (new_bottom_start, new_valid) = compact_window_lines_from(
                            window_lines_mut(win, valid_len),
                            found,
                            row,
                            view_height,
                        );
                        *bottom_start = new_bottom_start;
                        win.write(win::LINES_VALID, new_valid);
                        if crate::cursor::plines::reovim_win_may_fill(win_ptr) && *bottom_start > 0
                        {
                            let rows = crate::cursor::viewport::reovim_plines_correct_topline(
                                win_ptr,
                                topline,
                                core::ptr::null_mut(),
                                true,
                                core::ptr::null_mut(),
                            ) as u16;
                            window_lines_mut(win, 1)[0].rows = rows;
                        }
                    }
                } else {
                    *middle_start = 0;
                }
            }
            if *middle_start == 0 {
                *middle_end = win.as_ref().view_height();
            }
        } else {
            *middle_start = 0;
            *middle_end = win.as_ref().view_height();
        }
        if *redraw_type == 35 {
            *middle_start = 0;
            *middle_end = win.as_ref().view_height();
            *redraw_type = 40;
        }
    }
}

#[derive(Clone, Copy)]
struct VisualSpanInput {
    visual_mode: i32,
    old_visual_mode: u8,
    redraw_type: i32,
    current_line: i32,
    visual_line: i32,
    visual_col: i32,
    old_cursor: i32,
    old_visual_line: i32,
    old_visual_col: i32,
}

fn compute_visual_line_span(input: VisualSpanInput) -> (i32, i32) {
    if input.visual_mode != i32::from(input.old_visual_mode) || input.redraw_type == 25 {
        let from = input
            .current_line
            .min(input.visual_line)
            .min(input.old_cursor)
            .min(input.old_visual_line);
        let to = input
            .current_line
            .max(input.visual_line)
            .max(input.old_cursor)
            .max(input.old_visual_line);
        (from, to)
    } else {
        let (mut from, mut to) = if input.current_line < input.old_cursor {
            (input.current_line, input.old_cursor)
        } else {
            let f = if input.old_cursor == 0 {
                input.current_line
            } else {
                input.old_cursor
            };
            (f, input.current_line)
        };
        if input.visual_line != input.old_visual_line || input.visual_col != input.old_visual_col {
            if input.old_visual_line < from && input.old_visual_line != 0 {
                from = input.old_visual_line;
            }
            to = to.max(input.old_visual_line).max(input.visual_line);
            from = from.min(input.visual_line);
        }
        (from, to)
    }
}

fn clamp_visual_line_span(
    mut from: i32,
    mut to: i32,
    topline: i32,
    valid_botline: bool,
    botline: i32,
) -> (i32, i32) {
    from = from.max(topline);
    if valid_botline {
        let bot_limit = botline - 1;
        from = from.min(bot_limit);
        to = to.min(bot_limit);
    }
    (from, to)
}

/// Marks visual-selection changed line ranges in `rows` for `win_update`.
pub(crate) fn reovim_win_update_visual(
    win: &mut LiveWindowMut<'_>,
    buffer: LiveBuffer<'_>,
    redraw_type: i32,
    rows: &mut UpdateRows,
) {
    let win_ptr = win.as_ptr();
    let buf_ptr = buffer.as_ptr();
    let top_end = rows.top_end;
    let scrolled_down = rows.scrolled_down;
    let middle_start = &mut rows.middle_start;
    let middle_end = &mut rows.middle_end;
    let old_cursor = win.read(win::OLD_CURSOR_LNUM);
    let curwin = host::curwin_live();
    let same_buf_as_curwin = curwin
        .and_then(LiveWindow::buffer)
        .is_some_and(|b| b.as_ptr() == buf_ptr);
    // SAFETY: `visual()` and `visual_active()` globals are live on the main editor thread.
    let (visual_active, visual_ptr, visual_pos) = unsafe {
        let visual = crate::value::window::host::visual();
        (
            *crate::value::window::host::visual_active(),
            visual,
            *visual,
        )
    };
    if (visual_active && same_buf_as_curwin) || (old_cursor != 0 && redraw_type != 40) {
        let (mut from, mut to) = if visual_active {
            let curwin = curwin.expect("visual_active implies live current_win");
            let current_line = curwin.read(win::CURSOR).line;
            let old_visual_line = win.read(win::OLD_VISUAL_LNUM);
            let visual_mode = reovim_base::editor_globals::visual_mode();
            let (mut from, mut to) = compute_visual_line_span(VisualSpanInput {
                visual_mode,
                old_visual_mode: win.read(WIN_OLD_VISUAL_MODE),
                redraw_type,
                current_line,
                visual_line: visual_pos.line,
                visual_col: visual_pos.col,
                old_cursor,
                old_visual_line,
                old_visual_col: win.read(WIN_OLD_VISUAL_COL),
            });
            if visual_mode == 22 {
                let mut first_column = 0;
                let mut last_column = 0;
                let curwin_ptr = curwin.as_ptr();
                let curwin_cursor_ptr = curwin.field_ptr(win::CURSOR).cast();
                let is_curwin = is_current_win(win.as_ref().raw());
                let saved_flags = curwin.read(win::VIRTUAL_FLAGS);
                let linebreak = curwin.read(win::LINEBREAK) != 0;
                let curswant_max = curwin.read(win::CURSWANT) == i32::MAX;
                if linebreak {
                    if is_curwin {
                        win.write(win::VIRTUAL_FLAGS, VIRTUALEDIT_ALL);
                    } else if let Some(mut cw) = host::curwin_live_mut() {
                        cw.write(win::VIRTUAL_FLAGS, VIRTUALEDIT_ALL);
                    }
                }
                // SAFETY: `win_ptr`, `curwin_ptr`, `visual_ptr`, and `buf_ptr` are live on the main thread.
                unsafe {
                    crate::cursor::plines::reovim_getvcols(
                        win_ptr,
                        visual_ptr,
                        curwin_cursor_ptr,
                        &mut first_column,
                        &mut last_column,
                    );
                    last_column += 1;
                    if curswant_max {
                        if crate::options::lifecycle::reovim_get_ve_flags(curwin_ptr)
                            & VIRTUALEDIT_BLOCK
                            != 0
                        {
                            last_column = 0;
                            let start_line = current_line.min(visual_pos.line);
                            let end_line = current_line.max(visual_pos.line);
                            for lnum in start_line..=end_line {
                                let mut position = crate::value::mbyte::Position {
                                    line: lnum,
                                    col: crate::value::window::eval_retired::reovim_buffer_get_line_len(
                                        buf_ptr, lnum,
                                    ),
                                    extra: 0,
                                };
                                let mut column = 0;
                                crate::cursor::plines::reovim_getvvcol(
                                    win_ptr,
                                    &mut position,
                                    core::ptr::null_mut(),
                                    core::ptr::null_mut(),
                                    &mut column,
                                );
                                last_column = last_column.max(column);
                            }
                            last_column += 1;
                        } else {
                            last_column = i32::MAX;
                        }
                    }
                }
                if linebreak {
                    if is_curwin {
                        win.write(win::VIRTUAL_FLAGS, saved_flags);
                    } else if let Some(mut cw) = host::curwin_live_mut() {
                        cw.write(win::VIRTUAL_FLAGS, saved_flags);
                    }
                }
                if first_column != win.read(WIN_OLD_CURSOR_FCOL)
                    || last_column != win.read(WIN_OLD_CURSOR_LCOL)
                {
                    from = from.min(visual_pos.line);
                    to = to.max(visual_pos.line);
                }
                win.write(WIN_OLD_CURSOR_FCOL, first_column);
                win.write(WIN_OLD_CURSOR_LCOL, last_column);
            }
            (from, to)
        } else {
            let old_visual_line = win.read(win::OLD_VISUAL_LNUM);
            (
                old_cursor.min(old_visual_line),
                old_cursor.max(old_visual_line),
            )
        };
        (from, to) = clamp_visual_line_span(
            from,
            to,
            win.read(win::TOPLINE),
            win.read(win::VALID) & 32 != 0,
            win.read(win::BOTLINE),
        );
        if *middle_start > 0 {
            let valid_len = usize::try_from(win.read(win::LINES_VALID)).unwrap_or(0);
            let topline = win.read(win::TOPLINE);
            let view_height = win.as_ref().view_height();
            let (m_start, m_end) = visual_redraw_row_range(
                window_lines_mut(win, valid_len),
                topline,
                from,
                to,
                scrolled_down,
                top_end,
                view_height,
            );
            *middle_start = m_start;
            *middle_end = m_end;
        }
    }
    if visual_active && same_buf_as_curwin {
        let curwin = curwin.expect("visual_active implies live current_win");
        win.write(
            WIN_OLD_VISUAL_MODE,
            reovim_base::editor_globals::visual_mode() as u8,
        );
        win.write(win::OLD_CURSOR_LNUM, curwin.read(win::CURSOR).line);
        win.write(win::OLD_VISUAL_LNUM, visual_pos.line);
        win.write(WIN_OLD_VISUAL_COL, visual_pos.col);
        win.write(WIN_OLD_CURSWANT, curwin.read(win::CURSWANT));
    } else {
        win.write(WIN_OLD_VISUAL_MODE, 0);
        win.write(win::OLD_CURSOR_LNUM, 0);
        win.write(win::OLD_VISUAL_LNUM, 0);
        win.write(WIN_OLD_VISUAL_COL, 0);
    }
}

/// Prepares `win` for `win_update`, drawing separators and returning `false` if zero-sized.
fn win_update_prepare(win: &mut LiveWindowMut<'_>, redraw_type: i32) -> bool {
    if redraw_type >= 40 {
        win.write(win::REDR_STATUS, true);
        win.write(win::LINES_VALID, 0);
    }
    if win.as_ref().view_height() == 0 {
        draw_hsep_win(win.as_ref());
        win.write(win::REDRAW_TYPE, 0);
        return false;
    }
    if win.as_ref().view_width() == 0 {
        draw_vsep_win(win.as_ref());
        win.write(win::REDRAW_TYPE, 0);
        return false;
    }
    true
}

/// Aligns `w_skipcol` for wrapped lines in `win`.
pub(crate) fn reovim_win_update_skip_column(win: &mut LiveWindowMut<'_>) {
    let skip = win.read(win::SKIPCOL);
    if skip > 0 {
        let win_ptr = win.as_ptr();
        // SAFETY: `win_ptr` is a live `win_T` on the main editor thread.
        let (offset, offset2) = unsafe {
            (
                crate::cursor::viewport::reovim_win_col_off(win_ptr),
                crate::cursor::viewport::reovim_win_col_off2(win_ptr),
            )
        };
        let width_first = win.as_ref().view_width() - offset;
        if width_first > 0 {
            let width_next = width_first + offset2;
            win.write(
                win::SKIPCOL,
                align_skip_column(skip, width_first, width_next),
            );
        }
    }
}

/// Scrolls unchanged bottom lines when modified lines changed height during `win_update`.
pub(crate) fn reovim_win_update_modified_scroll(
    win: &mut LiveWindowMut<'_>,
    state: &mut UpdateRows,
) {
    let win_ptr = win.as_ptr();
    let line = state.line;
    let index = state.index;
    let row = state.row;
    let modified_bottom = &mut state.modified_bottom;
    let top_end = &mut state.top_end;
    let bottom_start = &mut state.bottom_start;
    let bottom_scroll_start = &mut state.bottom_scroll_start;
    let cursor_line = win.read(win::CURSOR).line;
    let view_height = win.as_ref().view_height();
    let valid_len = usize::try_from(win.read(win::LINES_VALID)).unwrap_or(0);
    let Some((source_usize, old_rows, old_cursor_height)) = find_modified_bottom_span(
        window_lines_mut(win, valid_len),
        usize::try_from(index).unwrap_or(0),
        *modified_bottom,
        cursor_line,
    ) else {
        *bottom_start = 0;
        *bottom_scroll_start = 0;
        return;
    };
    let source = source_usize as i32;
    let is_curwin = is_current_win(win.as_ref().raw());
    let mut new_rows = 0;
    let mut destination = index;
    let mut current_line = line;
    // SAFETY: `win_ptr` is live on the main editor thread for `plines` and `win_scroll_lines` FFI calls.
    unsafe {
        while current_line < *modified_bottom {
            if reovim_base::editor_globals::dollar_vcol() >= 0
                && is_curwin
                && old_cursor_height > 0
                && current_line == cursor_line
            {
                new_rows += old_cursor_height;
                destination += 1;
            } else {
                let count = crate::cursor::viewport::reovim_plines_correct_topline(
                    win_ptr,
                    current_line,
                    &mut current_line,
                    true,
                    core::ptr::null_mut(),
                );
                new_rows += count;
                destination += i32::from(count > 0);
            }
            if new_rows > view_height - row - 2 {
                new_rows = 9999;
                break;
            }
            current_line += 1;
        }
        let extra_rows = new_rows - old_rows;
        if extra_rows < 0 {
            if row - extra_rows >= view_height - 2 {
                *modified_bottom = i32::MAX;
            } else {
                reovim_win_scroll_lines(win_ptr, row, extra_rows);
                *bottom_start = view_height + extra_rows;
                *bottom_scroll_start = *bottom_start;
            }
        } else if extra_rows > 0 {
            if row + extra_rows >= view_height - 2 {
                *modified_bottom = i32::MAX;
            } else {
                reovim_win_scroll_lines(win_ptr, row + old_rows, extra_rows);
                *bottom_scroll_start = 0;
                if *top_end > row + old_rows {
                    *top_end += extra_rows;
                }
            }
        }
    }
    if *modified_bottom != i32::MAX && source != destination {
        if destination < source {
            let cur_valid = usize::try_from(win.read(win::LINES_VALID)).unwrap_or(0);
            let (end_row, new_valid) = compact_modified_window_lines(
                window_lines_mut(win, cur_valid),
                usize::try_from(source).unwrap_or(0),
                usize::try_from(destination).unwrap_or(0),
                row + new_rows,
                view_height,
            );
            win.write(win::LINES_VALID, new_valid);
            *bottom_start = (*bottom_start).min(end_row);
        } else {
            let shift = destination - source;
            let valid = (win.read(win::LINES_VALID) + shift).min(view_height);
            win.write(win::LINES_VALID, valid);
            let valid_usize = usize::try_from(valid).unwrap_or(0);
            let shift_usize = usize::try_from(shift).unwrap_or(0);
            let index_usize = usize::try_from(index).unwrap_or(0);
            // Native cache has an extra sentinel entry at lines_valid.
            let lines = window_lines_mut(win, valid_usize + 1);
            shift_window_lines_down(lines, valid_usize, shift_usize, index_usize, true);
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

fn restart_statuscolumn(win: &mut LiveWindowMut<'_>, state: &mut UpdateRows) {
    win.write(win::REDR_STATUSCOL, false);
    state.reset_for_statuscolumn(win.read(win::TOPLINE));
    win.write(win::LINES_VALID, 0);
    let valid = win.read(win::VALID) & !2;
    win.write(win::VALID, valid);
    let win_ptr = win.as_ptr();
    // SAFETY: `win_ptr` and `DECORATION_STATE` are live on the main editor thread.
    unsafe {
        crate::decoration::reovim_decor_redraw_reset(win_ptr, DECORATION_STATE);
        crate::decoration::reovim_decor_providers_invoke_win(win_ptr);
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

    fn begin(win_ref: LiveWindow<'_>, buf_ref: LiveBuffer<'_>) -> RenderPlanGuard {
        let win = win_ref.as_ptr();
        let has_statuscolumn = !win_ref.read_cstr_bytes(win::STATUSCOLUMN).is_empty();
        let has_dynamic_provider = crate::decoration::has_active_line_or_range_provider();
        let has_fold_expr = crate::fold::reovim_fold_method_expr(win);
        let plan = if has_dynamic_provider || has_statuscolumn || has_fold_expr {
            Self::ANY
        } else {
            let meta = |kind| buf_meta_total(buf_ref, kind) > 0;
            Self::from_facts(
                win,
                false,
                false,
                false,
                meta(1),
                meta(2) || meta(3),
                meta(4) || crate::decoration::has_active_conceal_line_provider(),
            )
        };
        RENDER_PLAN.with(|cell| cell.set(plan));
        RenderPlanGuard
    }

    pub(crate) fn end() {
        RENDER_PLAN.with(|cell| cell.set(Self::ANY));
    }
}

fn should_redraw_row_basic(
    state: &UpdateRows,
    cached_rows: Option<u16>,
    cursorline_row: i32,
    last_cursorline: i32,
) -> bool {
    state.row < state.top_end
        || (state.row >= state.middle_start && state.row < state.middle_end)
        || state.top_to_modification
        || cached_rows.is_none_or(|rows| state.row + i32::from(rows) > state.bottom_start)
        || state.line == cursorline_row
        || state.line == last_cursorline
}

fn win_update_rows(
    win: &mut LiveWindowMut<'_>,
    buffer: LiveBuffer<'_>,
    state: &mut UpdateRows,
    spell: &mut SpellVars,
    cursor_fold: FoldInfo,
    restart: bool,
) {
    let h = &Screen;
    let win_ptr = win.as_ptr();
    if restart {
        restart_statuscolumn(win, state);
    }
    // SAFETY: `win`, `buffer`, syntax, fold, decoration, search, and `w_lines` state are live on the main thread.
    unsafe {
        loop {
            let view_height = win.as_ref().view_height();
            let line_count = buffer.line_count();
            if state.row == view_height {
                state.did_line = true;
                break;
            }
            if state.line > line_count {
                state.eof = true;
                break;
            }
            let idx = usize::try_from(state.index).ok();
            state.start_row = state.row;
            let lines_valid = win.read(win::LINES_VALID);
            let cached_rows = idx
                .filter(|_| state.index < lines_valid)
                .and_then(|i| window_lines_mut(win, i + 1).get(i).map(|wl| wl.rows));
            let redraw = should_redraw_row_basic(
                state,
                cached_rows,
                win.read(win::CURSORLINE_ROW),
                win.read(win::LAST_CURSORLINE),
            ) || (state.modified_top != 0
                && (state.line == state.modified_top
                    || (state.line >= state.modified_top
                        && (state.line < state.modified_bottom
                            || state.did_update == 3
                            || (state.did_update == 2
                                && crate::syntax::reovim_syntax_present(win_ptr)
                                && ((crate::fold::reovim_fold_method_syntax(win_ptr)
                                    && crate::fold::reovim_fold_any(win_ptr) != 0)
                                    || crate::syntax::reovim_syntax_check_changed(state.line)))
                            || (!win.read(win::MATCH_HEAD).is_null()
                                && buffer.read(buf::MOD_SET)
                                && buffer.read(buf::MOD_XLINES) != 0)))));
            let cursor_lnum = win.read(win::CURSOR).line;
            if redraw {
                if state.line == state.modified_top {
                    state.top_to_modification = false;
                }
                let fold = if win.read(win::CURSORLINE) != 0 && state.line == cursor_lnum {
                    cursor_fold
                } else {
                    fold_info_direct(win.raw(), state.line)
                };
                if fold.lines > 0 {
                    // 'foldtext' runs code that may add marks.
                    RenderPlan::end();
                }
                let plan = RenderPlan::of(win_ptr);
                let concealed = plan.conceal_lines
                    && crate::decoration::reovim_decor_conceal_line(win_ptr, state.line - 1, false);
                if concealed && crate::cursor::plines::reovim_win_get_fill(win_ptr, state.line) == 0
                {
                    let count = if fold.lines != 0 { fold.lines } else { 1 };
                    if state.line == state.modified_top && state.line < state.modified_bottom {
                        state.modified_top += count;
                    }
                    state.line += count;
                    spell.capital_line = 0;
                    continue;
                }
                if !state.scrolled_for_modification
                    && state.modified_bottom != i32::MAX
                    && state.line >= state.modified_top
                    && state.line < state.modified_bottom.max(state.modified_top + 1)
                    && (!state.scrolled_down || state.row >= state.top_end)
                {
                    state.scrolled_for_modification = true;
                    reovim_win_update_modified_scroll(win, state);
                }
                if fold.lines == 0
                    && idx.is_some_and(|i| {
                        let topline = win.read(win::TOPLINE);
                        state.index < win.read(win::LINES_VALID)
                            && window_lines_mut(win, i + 1).get(i).is_some_and(|cached| {
                                cached.valid
                                    && cached.line == state.line
                                    && state.line > topline
                                    && (*h.display_flags() & (DISPLAY_LASTLINE | DISPLAY_TRUNCATE))
                                        == 0
                                    && state.start_row + i32::from(cached.rows) > view_height
                            })
                    })
                    && crate::cursor::plines::reovim_win_get_fill(win_ptr, state.line) == 0
                {
                    state.row = view_height + 1;
                } else {
                    crate::matches::prepare_search_hl(
                        win.raw(),
                        &mut *SEARCH_HIGHLIGHT,
                        state.line,
                    );
                    if state.syntax_last != 0
                        && state.syntax_last + 1 < state.line
                        && crate::syntax::reovim_syntax_present(win_ptr)
                    {
                        crate::syntax::reovim_syntax_end_parsing(win_ptr, state.syntax_last + 1);
                    }
                    let display_buffer_line = !concealed
                        && (fold.lines == 0
                            || win.as_ref().read_cstr_bytes(win::FOLDTEXT).is_empty());
                    state.row = retired::reovim_screen_draw_line(
                        win_ptr,
                        state.line,
                        state.start_row,
                        view_height,
                        0,
                        concealed,
                        ptr::from_mut(spell).cast(),
                        fold,
                        display_buffer_line,
                    );
                    if display_buffer_line {
                        state.syntax_last = state.line;
                    } else {
                        spell.capital_line = 0;
                    }
                    let mut last_line = state.line + fold.lines - i32::from(fold.lines > 0);
                    state.did_update = if fold.lines > 0 { 3 } else { 2 };
                    let plan = RenderPlan::of(win_ptr);
                    let virtual_below = plan.virt_lines
                        && crate::decoration::reovim_decor_virt_lines(
                            win_ptr,
                            last_line,
                            last_line + 1,
                            ptr::null_mut(),
                            ptr::null_mut(),
                            true,
                        ) > 0;
                    while !virtual_below
                        && plan.conceal_lines
                        && last_line < line_count
                        && crate::decoration::reovim_decor_conceal_line(win_ptr, last_line, false)
                    {
                        last_line += 1;
                        crate::fold::reovim_fold_has(
                            win_ptr,
                            last_line,
                            ptr::null_mut(),
                            &mut last_line,
                        );
                    }
                    if let Some(cached) =
                        idx.and_then(|i| window_lines_mut(win, i + 1).get_mut(i))
                    {
                        cached.folded = fold.lines > 0;
                        cached.fold_end = last_line;
                        cached.last_line = last_line;
                    }
                }
                if let Some(cached) = idx.and_then(|i| window_lines_mut(win, i + 1).get_mut(i)) {
                    cached.line = state.line;
                    cached.valid = true;
                }
                let cursor_line = is_current_win(win.as_ref().raw()) && state.line == cursor_lnum;
                if state.row > view_height {
                    if reovim_base::editor_globals::dollar_vcol() == -1 || !cursor_line {
                        let size =
                            crate::cursor::plines::reovim_plines_win(win_ptr, state.line, true)
                                as u16;
                        if let Some(cached) =
                            idx.and_then(|i| window_lines_mut(win, i + 1).get_mut(i))
                        {
                            cached.rows = size;
                        }
                    }
                    state.index += 1;
                    break;
                }
                if (reovim_base::editor_globals::dollar_vcol() == -1 || !cursor_line)
                    && let Some(cached) = idx.and_then(|i| window_lines_mut(win, i + 1).get_mut(i))
                {
                    cached.rows = (state.row - state.start_row) as u16;
                }
                state.line = idx
                    .and_then(|i| window_lines_mut(win, i + 1).get(i))
                    .map_or(state.line, |c| c.last_line)
                    + 1;
                state.index += 1;
            } else {
                if (win.read(win::NUMBER) != 0
                    && state.modified_top != 0
                    && state.line >= state.modified_bottom
                    && buffer.read(buf::MOD_SET)
                    && buffer.read(buf::MOD_XLINES) != 0)
                    || (win.read(win::RELATIVENUMBER) != 0
                        && win.read(win::LAST_CURSOR_LNUM_RNU) != cursor_lnum)
                {
                    let fold = if win.read(win::CURSORLINE) != 0 && state.line == cursor_lnum {
                        cursor_fold
                    } else {
                        fold_info_direct(win.raw(), state.line)
                    };
                    let cached_rows = idx
                        .and_then(|i| window_lines_mut(win, i + 1).get(i))
                        .map_or(0, |c| i32::from(c.rows));
                    retired::reovim_screen_draw_line(
                        win_ptr,
                        state.line,
                        state.start_row,
                        view_height,
                        cached_rows,
                        false,
                        ptr::from_mut(spell).cast(),
                        fold,
                        true,
                    );
                }
                let (rows, last_line) = idx
                    .and_then(|i| window_lines_mut(win, i + 1).get(i))
                    .map_or((0, state.line), |c| (i32::from(c.rows), c.last_line));
                state.row += rows;
                state.index += 1;
                if state.row > view_height {
                    break;
                }
                state.line = last_line + 1;
                state.did_update = 1;
                spell.capital_line = 0;
            }
            if win.read(win::REDR_STATUSCOL) {
                restart_statuscolumn(win, state);
                continue;
            }
            if state.line > line_count {
                state.eof = true;
                break;
            }
        }
    }
}

fn eob_draw_start_row(
    bottom_scroll_start: i32,
    middle_start: i32,
    middle_end: i32,
    row: i32,
    modified_bottom: i32,
    line_count: i32,
) -> i32 {
    let mut last_line = bottom_scroll_start;
    if middle_end >= row {
        last_line = last_line.min(middle_start);
    }
    if modified_bottom > line_count {
        last_line = 0;
    }
    last_line.max(row)
}

/// Finalizes bottom rows and empty-line fills for `win_update`; returns `true` to restart.
pub(crate) fn reovim_win_update_bottom(
    win: &mut LiveWindowMut<'_>,
    buffer: LiveBuffer<'_>,
    state: &mut UpdateRows,
    old_bottom: &mut i32,
) -> bool {
    let win_ptr = win.as_ptr();
    let h = &Screen;
    win.write(win::LAST_CURSORLINE, win.read(win::CURSORLINE_ROW));
    let last_rnu = if win.read(win::RELATIVENUMBER) != 0 {
        win.read(win::CURSOR).line
    } else {
        0
    };
    win.write(win::LAST_CURSOR_LNUM_RNU, last_rnu);
    let max_valid = win.read(win::LINES_VALID).max(state.index);
    win.write(win::LINES_VALID, max_valid);
    *old_bottom = win.read(win::BOTLINE);
    win.write(win::EMPTY_ROWS, 0);
    win.write(win::FILLER_ROWS, 0);
    let is_curwin = is_current_win(win.as_ref().raw());
    // SAFETY: `win`, `DISPLAY_TICK`, highlight, syntax, grid, and linebuf state are live on the main thread.
    unsafe {
        win.write(win::DISPLAY_TICK, *DISPLAY_TICK);
        if state.syntax_last != 0 && crate::syntax::reovim_syntax_present(win_ptr) {
            crate::syntax::reovim_syntax_end_parsing(win_ptr, state.syntax_last + 1);
        }
        let view_height = win.as_ref().view_height();
        let view_width = win.as_ref().view_width();
        if !state.eof && !state.did_line {
            let attribute = crate::highlight::core::abi::reovim_hlcore_hl_combine_attr(
                window_bg_attr(win.as_ref()),
                window_highlight(win.as_ref(), AT_HIGHLIGHT),
            );
            if state.line == win.read(win::TOPLINE) {
                win.write(win::BOTLINE, state.line + 1);
            } else if crate::cursor::plines::reovim_win_get_fill(win_ptr, state.line)
                >= view_height - state.start_row
            {
                win.write(win::BOTLINE, state.line);
                win.write(win::FILLER_ROWS, view_height - state.start_row);
            } else if *h.display_flags() & DISPLAY_TRUNCATE != 0 {
                start_window_grid_line(win.as_ref(), view_height - 1);
                crate::grid::controller::grid_line_fill(
                    0,
                    view_width.min(3),
                    win.read(win::FILL_LASTLINE),
                    attribute,
                );
                crate::grid::controller::grid_line_fill(3, view_width, SPACE, attribute);
                crate::grid::controller::grid_line_flush();
                h.set_empty_rows(win.raw(), state.start_row);
                win.write(win::BOTLINE, state.line);
            } else if *h.display_flags() & DISPLAY_LASTLINE != 0 {
                start_window_grid_line(win.as_ref(), view_height - 1);
                let width = if crate::grid::controller::abi::reovim_grid_grid_line_getchar(
                    (view_width - 3).max(0),
                    ptr::null_mut(),
                ) as i32
                    == 0
                {
                    4
                } else {
                    3
                };
                crate::grid::controller::grid_line_fill(
                    (view_width - width).max(0),
                    view_width,
                    win.read(win::FILL_LASTLINE),
                    attribute,
                );
                crate::grid::controller::grid_line_flush();
                h.set_empty_rows(win.raw(), state.start_row);
                win.write(win::BOTLINE, state.line);
            } else {
                win_draw_end_live(
                    win.as_ref(),
                    win.read(win::FILL_LASTLINE),
                    true,
                    state.start_row,
                    view_height,
                    AT_HIGHLIGHT,
                );
                h.set_empty_rows(win.raw(), state.start_row);
                win.write(win::BOTLINE, state.line);
            }
        } else {
            let line_count = buffer.line_count();
            if state.eof {
                win.write(win::BOTLINE, line_count + 1);
                let botline = win.read(win::BOTLINE);
                let fill = crate::cursor::plines::reovim_win_get_fill(win_ptr, botline);
                if fill > 0 && !win.read(win::BOTFILL) && state.row < view_height {
                    let fold = FoldInfo {
                        line: 0,
                        level: 0,
                        low_level: 0,
                        lines: 0,
                    };
                    state.row = retired::reovim_screen_draw_line(
                        win_ptr,
                        botline,
                        state.row,
                        view_height,
                        0,
                        false,
                        ptr::null_mut(),
                        fold,
                        false,
                    );
                    if win.read(win::REDR_STATUSCOL) {
                        state.eof = false;
                        return true;
                    }
                }
            } else if reovim_base::editor_globals::dollar_vcol() == -1 || !is_curwin {
                win.write(win::BOTLINE, state.line);
            }
            let eob_start = eob_draw_start_row(
                state.bottom_scroll_start,
                state.middle_start,
                state.middle_end,
                state.row,
                state.modified_bottom,
                line_count,
            );
            win_draw_end_live(
                win.as_ref(),
                win.read(win::FILL_EOB),
                false,
                eob_start,
                view_height,
                EOB_HIGHLIGHT,
            );
            h.set_empty_rows(win.raw(), state.row);
        }
        false
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowExtmark {
    pub namespace: i32,
    pub mark: u64,
    pub row: i32,
    pub column: i32,
}

std::thread_local! {
    static WINDOW_EXTMARKS: RefCell<Vec<WindowExtmark>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn push_window_extmark(namespace: i32, mark: u64, row: i32, column: i32) {
    WINDOW_EXTMARKS.with(|marks| {
        marks.borrow_mut().push(WindowExtmark {
            namespace,
            mark,
            row,
            column,
        });
    });
}

fn clear_window_extmarks() {
    WINDOW_EXTMARKS.with(|marks| marks.borrow_mut().clear());
}

fn drain_window_extmarks(mut f: impl FnMut(WindowExtmark)) {
    WINDOW_EXTMARKS.with(|marks| {
        for mark in marks.borrow_mut().drain(..) {
            f(mark);
        }
    });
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
pub fn reovim_win_update(win_ref: WindowRef) {
    let h = &Screen;
    // SAFETY: `win_ref` and screen/window/buffer/decoration globals are live on the main editor thread.
    unsafe {
        let mut win = win_ref.as_live_mut();
        let win_ptr = win.as_ptr();
        if win.read(WIN_GRIDVIEW).target == h.default_grid()
            && win.as_ref().col() >= host::columns_val()
        {
            return;
        }
        let mut rows = UpdateRows::initial();
        let mut redraw_type = win.read(win::REDRAW_TYPE);
        if !win_update_prepare(&mut win, redraw_type) {
            return;
        }
        let Some(buf_handle) = win.as_ref().buffer().map(LiveBuffer::raw) else {
            return;
        };
        let buf_ptr = buf_handle.as_ptr();
        let buf_ref = buf_handle.as_live();
        let saved_interrupt = *h.interrupted();
        *h.interrupted() = false;
        let mut timeout =
            crate::profile::reovim_profile_setlimit(*REDRAW_TIME, crate::os_time::reovim_os_hrtime);
        crate::syntax::reovim_syn_set_timeout(&mut timeout);
        clear_window_extmarks();
        crate::decoration::reovim_decor_redraw_reset(win_ptr, DECORATION_STATE);
        crate::decoration::reovim_decor_providers_invoke_win(win_ptr);
        let _render_plan_guard = RenderPlan::begin(win.as_ref(), buf_ref);
        let terminal = buf_ref.read(buf::TERMINAL);
        if !terminal.is_null() && retired::terminal_suspended(terminal) {
            let last = buf_ref.line_count() - 1;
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
        let mut window_cur = host::firstwin_live_mut();
        while let Some(mut other) = window_cur {
            if other.read(win::BUFFER) == buf_ptr && reovim_win_redraw_signcols(&mut other) {
                crate::cursor::viewport::reovim_changed_line_abv_curs_win(other.as_ptr());
                schedule(Some(&mut other), 40);
            }
            window_cur = other.into_next();
        }
        if let Some(mut buf_mut) = win.linked_mut::<BufferTag>(win::BUFFER) {
            let max = buf_mut.read(BUF_SIGN_MAX);
            buf_mut.write(buf::SIGNCOLS_LAST_MAX, max);
        }
        h.validate_virtual_column(win.raw());
        redraw_type = win.read(win::REDRAW_TYPE);
        crate::matches::init_search_hl(win.raw(), &mut *SEARCH_HIGHLIGHT);
        reovim_win_update_skip_column(&mut win);
        let number_width_before = win.read(win::NRWIDTH);
        reovim_win_update_modified_range(&mut win, buf_ref, &mut redraw_type, &mut rows);
        let concealed_topline =
            reovim_win_update_top_rows(&mut win, buf_ref, &mut redraw_type, &mut rows.top_end);
        reovim_win_update_scroll_cache(&mut win, &mut redraw_type, concealed_topline, &mut rows);
        reovim_win_update_visual(&mut win, buf_ref, redraw_type, &mut rows);
        let mut cursor_fold = FoldInfo {
            line: 0,
            level: 0,
            low_level: 0,
            lines: 0,
        };
        win_update_cursorline_live(&mut win, &mut cursor_fold);
        let is_curwin = is_current_win(win.as_ref().raw());
        if is_curwin {
            let used = conceal_cursor_live(win.as_ref());
            SCREEN_FLAGS.with(|f| f.conceal_cursor_used.set(used));
        }
        crate::highlight::core::abi::reovim_hlcore_win_check_ns_hl(win_ptr);
        let mut spell = SpellVars::default();
        rows.line = win.read(win::TOPLINE);
        if crate::spell::incoming::reovim_spell_window_direct(win_ptr) {
            spell.has_spell = true;
            spell.unchanged = rows.modified_top == 0;
        }
        let mut restart = false;
        let mut old_bottom = 0;
        loop {
            win_update_rows(
                &mut win,
                buf_ref,
                &mut rows,
                &mut spell,
                cursor_fold,
                restart,
            );
            if !reovim_win_update_bottom(&mut win, buf_ref, &mut rows, &mut old_bottom) {
                break;
            }
            restart = true;
        }
        if win.read(win::REDRAW_TYPE) >= 30 {
            draw_vsep_win(win.as_ref());
            draw_hsep_win(win.as_ref());
        }
        crate::syntax::reovim_syn_set_timeout(ptr::null_mut());
        win.write(win::REDRAW_TYPE, 0);
        win.write(win::OLD_TOPFILL, win.read(win::TOPFILL));
        win.write(win::OLD_BOTFILL, win.read(win::BOTFILL));
        let grid_handle = win.read(win::GRID_HANDLE);
        let win_handle = win.as_ref().handle();
        drain_window_extmarks(|mark| {
            retired::reovim_screen_send_window_extmark(
                grid_handle,
                win_handle,
                mark.namespace,
                mark.mark,
                mark.row,
                mark.column,
            );
        });
        if reovim_base::editor_globals::dollar_vcol() == -1 || !is_curwin {
            let valid = win.read(win::VALID) | 32;
            win.write(win::VALID, valid);
            win.write(win::VIEWPORT_INVALID, true);
            if is_curwin
                && win.read(win::BOTLINE) != old_bottom
                && let Some(_recursive_guard) = try_enter_recursive_update()
            {
                let valid = win.read(win::VALID) & !128;
                win.write(win::VALID, valid);
                h.update_topline(win.raw());
                if reovim_base::editor_globals::must_redraw() != 0 {
                    let mut cur_buf = host::curbuf_live_mut();
                    let modified = cur_buf.as_ref().is_some_and(|b| b.read(buf::MOD_SET));
                    if let Some(b) = cur_buf.as_mut() {
                        b.write(buf::MOD_SET, false);
                    }
                    let curwin_ref = host::curwin_live().map(LiveWindow::raw);
                    crate::cursor::viewport::scroll::reovim_curs_columns(
                        curwin_ref.map_or(ptr::null_mut(), WindowRef::as_ptr),
                        1,
                    );
                    if let Some(curwin_ref) = curwin_ref {
                        reovim_win_update(curwin_ref);
                    }
                    reovim_base::editor_globals::set_must_redraw(0);
                    if let Some(b) = cur_buf.as_mut() {
                        b.write(buf::MOD_SET, modified);
                    }
                }
            }
        }
        let terminal = buf_ref.read(buf::TERMINAL);
        if number_width_before != win.read(win::NRWIDTH) && !terminal.is_null() {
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
    if crate::ui::reovim_ui_has(4) {
        return false;
    }
    let h = &Screen;
    // SAFETY: Cmdline info and screen state globals are live on the main editor thread.
    unsafe {
        if (*h.state() & mode) == 0 {
            return false;
        }
        let cmdline_info = crate::completion::boundary::reovim_get_cmdline_info();
        if cmdline_info.is_null() {
            return false;
        }
        let offsets = core::slice::from_raw_parts(
            crate::options::host::cmdline_offsets(),
            CMDLINE_OFFSET_COUNT,
        );
        !(*field::<*mut bool>(cmdline_info, offsets[CMDLINE_MOUSE_USED_INDEX])).is_null()
    }
}
/// Positions the message cursor at the start of the mode line.
pub fn reovim_msg_pos_mode() {
    let h = &Screen;
    reovim_base::editor_globals::set_msg_col(0);
    let rows = host::rows_val();
    // SAFETY: `msg_row` global is live on the main editor thread.
    unsafe {
        *h.message_row() = rows - 1;
    }
}
/// Reports whether screen redrawing is currently permitted.
pub fn reovim_redrawing(lazy: i32, redraw: bool) -> bool {
    // SAFETY: Main-thread redrawing flag global is initialized.
    let disabled = unsafe { *Screen.redrawing_disabled() != 0 };
    !disabled && !(lazy != 0 && !redraw && has_pending_untyped_input())
}
/// Moves the cursor to the active position in the current window if redrawing.
pub fn reovim_setcursor() {
    if let Some(w) = host::curwin_live() {
        setcursor_mayforce_live(w, false);
    }
}
/// Schedules a statusline redraw for the current buffer.
pub fn reovim_status_redraw_curbuf() {
    if let Some(b) = host::curbuf_live() {
        reovim_status_redraw_buf(b.raw());
    }
}

fn check_size(minimum: i32, min_columns: i32, h: &Screen) {
    // SAFETY: Global `Rows` and `Columns` pointers are live on the main editor thread.
    unsafe {
        *h.rows().cast_mut() = (*h.rows()).max(minimum).min(1000);
        *h.columns().cast_mut() = (*h.columns()).clamp(min_columns, 10000);
    }
}

impl Screen {
    #[inline]
    pub(crate) fn ruler_enabled(&self) -> bool {
        // SAFETY: `'ruler'` option global is initialized on the main editor thread.
        unsafe { *self.ruler() != 0 }
    }
    #[inline]
    pub(crate) fn start_default_grid_line(&self, row: i32) {
        // SAFETY: Default grid view is live on the main editor thread.
        unsafe {
            crate::grid::controller::abi::reovim_grid_grid_line_start(
                self.default_view().cast_mut().cast(),
                row,
            );
        }
    }
    #[inline]
    pub(crate) fn cpo_contains(&self, flag: u8) -> bool {
        // SAFETY: `'cpoptions'` C-string global is initialized on the main editor thread.
        unsafe {
            core::ffi::CStr::from_ptr((*self.compatibility()).cast())
                .to_bytes()
                .contains(&flag)
        }
    }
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

    #[test]
    fn number_and_sign_width_helpers() {
        assert_eq!(super::decimal_digit_count(0), 1);
        assert_eq!(super::decimal_digit_count(9), 1);
        assert_eq!(super::decimal_digit_count(10), 2);
        assert_eq!(super::decimal_digit_count(999), 3);
        assert_eq!(super::decimal_digit_count(1000), 4);

        let counts = [1, 2, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(super::trim_trailing_zero_sign_width(9, &counts), 2);
        assert_eq!(super::trim_trailing_zero_sign_width(2, &counts), 2);
        assert_eq!(super::trim_trailing_zero_sign_width(0, &[0; 9]), 0);
        assert_eq!(super::trim_trailing_zero_sign_width(4, &[0; 9]), 0);
    }

    #[test]
    fn ruler_showcmd_and_rtl_column_calculations() {
        assert_eq!(
            super::compute_ruler_and_showcmd_cols(80, true, 0, true, false),
            (52, 62)
        );
        assert_eq!(
            super::compute_ruler_and_showcmd_cols(80, true, 10, true, true),
            (69, 69)
        );
        assert_eq!(
            super::compute_ruler_and_showcmd_cols(10, true, 17, false, false),
            (1, 1)
        );
        assert_eq!(super::compute_rtl_cursor_col(80, 5, 1), 74);
        assert_eq!(super::compute_rtl_cursor_col(80, 5, 2), 73);
    }

    #[test]
    fn cursor_info_snapshot_differs_detects_relevant_changes() {
        let base = super::CursorInfoSnapshot {
            position: reovim_base::Position {
                line: 10,
                col: 4,
                extra: 0,
            },
            virtcol: 5,
            topline: 1,
            line_count: 100,
            topfill: 0,
            empty: false,
            recording: 0,
            state: 1,
            visual_mode: 0,
            visual_pos: super::CursorPosition {
                line: 10,
                column: 4,
                additional: 0,
            },
        };
        assert!(!base.differs_from(&base, false, false));
        assert!(base.differs_from(&base, true, false));

        let mut moved = base;
        moved.virtcol = 6;
        assert!(moved.differs_from(&base, false, false));

        let mut vis_changed = base;
        vis_changed.visual_pos.line = 12;
        assert!(!vis_changed.differs_from(&base, false, false));
        assert!(vis_changed.differs_from(&base, false, true));
    }

    #[test]
    fn mode_and_visual_labels_match_state_flags() {
        assert_eq!(
            super::mode_label(0x80, true, 0, false),
            (false, Some(c" TERMINAL"))
        );
        assert_eq!(
            super::mode_label(0x200, true, 0, false),
            (false, Some(c" VREPLACE"))
        );
        assert_eq!(
            super::mode_label(0x100, true, 0, false),
            (false, Some(c" REPLACE"))
        );
        assert_eq!(
            super::mode_label(0x10, true, 0, false),
            (true, Some(c" INSERT"))
        );
        assert_eq!(
            super::mode_label(1, false, b'i' as i32, true),
            (false, Some(c" (terminal)"))
        );
        assert_eq!(
            super::mode_label(1, false, b'a' as i32, false),
            (false, Some(c" (insert)"))
        );
        assert_eq!(
            super::mode_label(1, false, b'R' as i32, false),
            (false, Some(c" (replace)"))
        );
        assert_eq!(
            super::mode_label(1, false, b'V' as i32, false),
            (false, Some(c" (vreplace)"))
        );
        assert_eq!(super::mode_label(1, false, 0, false), (false, None));

        assert_eq!(super::visual_mode_label(false, b'v' as i32), c" VISUAL");
        assert_eq!(
            super::visual_mode_label(false, b'V' as i32),
            c" VISUAL LINE"
        );
        assert_eq!(super::visual_mode_label(false, 22), c" VISUAL BLOCK");
        assert_eq!(super::visual_mode_label(true, b'v' as i32), c" SELECT");
        assert_eq!(super::visual_mode_label(true, b'V' as i32), c" SELECT LINE");
        assert_eq!(super::visual_mode_label(true, 22), c" SELECT BLOCK");
    }

    #[test]
    fn visual_line_span_and_clamp_helpers() {
        let same_mode = super::VisualSpanInput {
            visual_mode: b'v' as i32,
            old_visual_mode: b'v',
            redraw_type: 10,
            current_line: 12,
            visual_line: 8,
            visual_col: 2,
            old_cursor: 10,
            old_visual_line: 8,
            old_visual_col: 2,
        };
        assert_eq!(super::compute_visual_line_span(same_mode), (10, 12));

        let mode_switched = super::VisualSpanInput {
            visual_mode: b'V' as i32,
            ..same_mode
        };
        assert_eq!(super::compute_visual_line_span(mode_switched), (8, 12));

        assert_eq!(super::clamp_visual_line_span(3, 25, 5, true, 20), (5, 19));
        assert_eq!(super::clamp_visual_line_span(3, 25, 5, false, 20), (5, 25));
    }

    #[test]
    fn row_redraw_and_eob_start_helpers() {
        let mut state = super::UpdateRows::initial();
        state.row = 4;
        state.line = 10;
        assert!(super::should_redraw_row_basic(&state, None, 0, 0));
        assert!(!super::should_redraw_row_basic(&state, Some(1), 0, 0));
        assert!(super::should_redraw_row_basic(&state, Some(1), 10, 0));
        assert!(super::should_redraw_row_basic(&state, Some(1), 0, 10));

        assert_eq!(super::eob_draw_start_row(20, 5, 12, 10, 15, 30), 10);
        assert_eq!(super::eob_draw_start_row(20, 5, 12, 10, 35, 30), 10);
        assert_eq!(super::eob_draw_start_row(20, 5, 12, 4, 15, 30), 5);
    }

    #[test]
    fn window_extmarks_push_drain_and_clear() {
        super::clear_window_extmarks();
        super::push_window_extmark(3, 42, 10, 20);
        super::push_window_extmark(-1, 99, 11, 21);

        let mut drained = Vec::new();
        super::drain_window_extmarks(|mark| drained.push(mark));
        assert_eq!(
            drained,
            vec![
                super::WindowExtmark {
                    namespace: 3,
                    mark: 42,
                    row: 10,
                    column: 20,
                },
                super::WindowExtmark {
                    namespace: -1,
                    mark: 99,
                    row: 11,
                    column: 21,
                },
            ]
        );

        let mut after_drain = Vec::new();
        super::drain_window_extmarks(|mark| after_drain.push(mark));
        assert!(after_drain.is_empty());

        super::push_window_extmark(7, 1, 2, 3);
        super::clear_window_extmarks();
        let mut after_clear = Vec::new();
        super::drain_window_extmarks(|mark| after_clear.push(mark));
        assert!(after_clear.is_empty());
    }

    #[test]
    fn clamp_tab_cmdheight_respects_bounds() {
        assert_eq!(super::clamp_tab_cmdheight(0, 24, 5), None);
        assert_eq!(super::clamp_tab_cmdheight(3, 24, 5), None);
        assert_eq!(super::clamp_tab_cmdheight(20, 24, 5), None);
        assert_eq!(super::clamp_tab_cmdheight(21, 24, 5), Some(20));
        assert_eq!(super::clamp_tab_cmdheight(5, 3, 10), Some(1));
    }

    #[test]
    fn showmode_helpers_decide_visibility_and_fit() {
        assert!(!super::should_display_mode(false, 0, 0x10, 0, false));
        assert!(!super::should_display_mode(true, 1, 0x10, 0, false));
        assert!(super::should_display_mode(true, 0, 0x10, 0, false));
        assert!(super::should_display_mode(true, 0, 0x80, 0, false));
        assert!(super::should_display_mode(true, 0, 1, b'i' as i32, false));
        assert!(super::should_display_mode(true, 0, 1, 0, true));
        assert!(!super::should_display_mode(true, 0, 1, 0, false));

        assert_eq!(
            super::submode_extra_highlight(5, super::MODE_HIGHLIGHT),
            5
        );
        assert_eq!(
            super::submode_extra_highlight(super::HIGHLIGHT_COUNT, super::MODE_HIGHLIGHT),
            super::MODE_HIGHLIGHT
        );

        assert_eq!(super::submode_fits(40, 10, 4, 6), (34, true));
        assert_eq!(super::submode_fits(15, 10, 4, 6), (9, false));
        assert_eq!(super::submode_fits(5, 2, 1, 5), (0, false));
    }
}
