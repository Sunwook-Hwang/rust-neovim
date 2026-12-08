//! Window/tab API contracts compose canonical window and cursor owners.
#![allow(clippy::too_many_arguments)]
use super::helpers;
use crate::{
    allocation::Arena,
    command::editing,
    cursor,
    decoration::{
        ApiArray as Array, ApiDict as Dict, ApiError as Error, ApiObject as Object,
        ApiPair as Pair, ApiString as String,
    },
    screen, upcalls as executor,
    value::{
        mbyte::Position,
        window::{self},
    },
};
const WINDOW_KIND: i32 = 9;
use core::{
    ffi::{CStr, c_void},
    mem, ptr,
};
#[repr(C)]
pub struct HeightOptions {
    pub present: u64,
    pub start_row: i64,
    pub end_row: i64,
    pub start_vcol: i64,
    pub end_vcol: i64,
    pub max_height: i64,
}

impl HeightOptions {
    const MASK_END_ROW: u64 = 1 << 1;
    const MASK_END_VCOL: u64 = 1 << 2;
    const MASK_START_ROW: u64 = 1 << 3;
    const MASK_MAX_HEIGHT: u64 = 1 << 4;
    const MASK_START_VCOL: u64 = 1 << 5;

    fn has_start_row(&self) -> bool {
        self.present & Self::MASK_START_ROW != 0
    }

    fn has_end_row(&self) -> bool {
        self.present & Self::MASK_END_ROW != 0
    }

    fn has_start_vcol(&self) -> bool {
        self.present & Self::MASK_START_VCOL != 0
    }

    fn has_end_vcol(&self) -> bool {
        self.present & Self::MASK_END_VCOL != 0
    }

    fn has_max_height(&self) -> bool {
        self.present & Self::MASK_MAX_HEIGHT != 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ValidatedHeightRange {
    start_vcol: i64,
    end_vcol: i64,
    max_height: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HeightOptionError {
    LineOutOfBounds,
    StartHigherThanEnd,
    StartVcolWithoutStartRow,
    StartVcolOutOfRange,
    EndVcolWithoutEndRow,
    EndVcolOutOfRange,
    MaxHeightOutOfRange,
    StartVcolHigherThanEndVcol,
}

impl HeightOptionError {
    fn emit(self, e: &mut Error) {
        match self {
            Self::LineOutOfBounds => invalid(e, b"Line index out of bounds"),
            Self::StartHigherThanEnd => invalid(e, b"'start_row' is higher than 'end_row'"),
            Self::StartVcolWithoutStartRow => {
                invalid(e, b"'start_vcol' specified without 'start_row'")
            }
            Self::StartVcolOutOfRange => range(e, c"start_vcol"),
            Self::EndVcolWithoutEndRow => invalid(e, b"'end_vcol' specified without 'end_row'"),
            Self::EndVcolOutOfRange => range(e, c"end_vcol"),
            Self::MaxHeightOutOfRange => range(e, c"max_height"),
            Self::StartVcolHigherThanEndVcol => {
                invalid(e, b"'start_vcol' is higher than 'end_vcol'")
            }
        }
    }
}

fn validate_height_options(
    opts: &HeightOptions,
    start: i32,
    end: i32,
    oob: bool,
    max_col: i64,
) -> Result<ValidatedHeightRange, HeightOptionError> {
    if oob {
        return Err(HeightOptionError::LineOutOfBounds);
    }
    if start > end {
        return Err(HeightOptionError::StartHigherThanEnd);
    }
    let start_vcol = if opts.has_start_vcol() {
        if !opts.has_start_row() {
            return Err(HeightOptionError::StartVcolWithoutStartRow);
        }
        if opts.start_vcol < 0 || opts.start_vcol > max_col {
            return Err(HeightOptionError::StartVcolOutOfRange);
        }
        opts.start_vcol
    } else {
        -1
    };
    let end_vcol = if opts.has_end_vcol() {
        if !opts.has_end_row() {
            return Err(HeightOptionError::EndVcolWithoutEndRow);
        }
        if opts.end_vcol < 0 || opts.end_vcol > max_col {
            return Err(HeightOptionError::EndVcolOutOfRange);
        }
        opts.end_vcol
    } else {
        -1
    };
    let max_height = if opts.has_max_height() {
        if opts.max_height <= 0 {
            return Err(HeightOptionError::MaxHeightOutOfRange);
        }
        opts.max_height
    } else {
        i64::MAX
    };
    if start == end && start_vcol >= 0 && end_vcol >= 0 && start_vcol > end_vcol {
        return Err(HeightOptionError::StartVcolHigherThanEndVcol);
    }
    Ok(ValidatedHeightRange {
        start_vcol,
        end_vcol,
        max_height,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CursorPosError {
    InvalidShape,
    LineOutOfRange,
    ColOutOfRange,
}

impl CursorPosError {
    fn emit(self, e: &mut Error) {
        match self {
            Self::InvalidShape => helpers::expect_cstr_bytes(e, c"pos", b"[row, col] array", None),
            Self::LineOutOfRange => range(e, c"cursor line"),
            Self::ColOutOfRange => range(e, c"cursor column"),
        }
    }
}

fn validate_cursor_pos(
    coords: Option<(i64, i64)>,
    max_line: i64,
    max_col: i64,
) -> Result<(i32, i32), CursorPosError> {
    let Some((row, col)) = coords else {
        return Err(CursorPosError::InvalidShape);
    };
    if row <= 0 || row > max_line {
        return Err(CursorPosError::LineOutOfRange);
    }
    if col < 0 || col > max_col {
        return Err(CursorPosError::ColOutOfRange);
    }
    Ok((row as i32, col as i32))
}

#[repr(C)]
pub struct TabOptions {
    pub present: u64,
    pub after: i64,
}

impl TabOptions {
    const MASK_AFTER: u64 = 1 << 1;

    fn after_index(&self) -> i32 {
        if self.present & Self::MASK_AFTER != 0 {
            self.after as i32
        } else {
            -1
        }
    }
}

/// Unwind-safe RAII guard balancing `autocmd_no_enter`/`autocmd_no_leave` increments.
pub(super) struct AutocmdBlockGuard {
    active: bool,
}

impl AutocmdBlockGuard {
    pub(super) fn enter(active: bool) -> Self {
        if active {
            reovim_base::editor_globals::add_autocmd_no_enter(1);
            reovim_base::editor_globals::add_autocmd_no_leave(1);
        }
        Self { active }
    }
}

impl Drop for AutocmdBlockGuard {
    fn drop(&mut self) {
        if self.active {
            reovim_base::editor_globals::add_autocmd_no_enter(-1);
            reovim_base::editor_globals::add_autocmd_no_leave(-1);
        }
    }
}
use super::helpers::{
    set_exception as error, set_out_of_range as range, set_validation as invalid,
};
use reovim_state::typed_refs::{
    BufferRef, LiveBuffer, LiveTabpage, LiveTabpageMut, LiveWindow, LiveWindowMut, TabpageRef,
    WindowRef, tab as tab_fields, win as win_fields,
};

/// RAII owner for an API `Error` that clears any heap-allocated error message on drop.
struct OwnedError(Error);

impl OwnedError {
    fn new() -> Self {
        Self(Error {
            kind: -1,
            message: ptr::null_mut(),
        })
    }

    fn as_mut(&mut self) -> &mut Error {
        &mut self.0
    }

    fn has_error(&self) -> bool {
        self.0.kind != -1
    }

    fn take_message(&mut self, fallback: &str) -> std::string::String {
        helpers::take_error_message(&mut self.0, fallback)
    }
}

impl Drop for OwnedError {
    fn drop(&mut self) {
        helpers::clear_error_ref(&mut self.0);
    }
}

fn is_curtab(tab: LiveTabpage<'_>) -> bool {
    is_same_tab(
        window::host::curtab_live().map(LiveTabpage::raw),
        Some(tab.raw()),
    )
}

fn tab_windows_live<'a>(tab: LiveTabpage<'a>) -> impl Iterator<Item = LiveWindow<'a>> {
    let first = if is_curtab(tab) {
        window::host::firstwin_live()
    } else {
        tab.first_win()
    };
    core::iter::successors(first, |w| w.next())
}

fn find_win_tabpage_live<'a>(win: LiveWindow<'_>) -> Option<LiveTabpage<'a>> {
    crate::value::window::host::tabpages_live_iter()
        .find(|&tp| tab_windows_live(tp).any(|w| w.raw() == win.raw()))
}

fn find_tab_live_by_ptr<'a>(target: TabpageRef) -> Option<LiveTabpage<'a>> {
    crate::value::window::host::tabpages_live_iter().find(|tp| tp.raw() == target)
}

fn find_tab_mut_by_ptr<'a>(target: TabpageRef) -> Option<LiveTabpageMut<'a>> {
    let mut cur = crate::value::window::host::firsttab_live_mut();
    while let Some(tp) = cur {
        if tp.raw() == target {
            return Some(tp);
        }
        cur = tp.into_next();
    }
    None
}

fn find_window_live_mut<'a>(id: i32, err: &mut Error) -> Option<LiveWindowMut<'a>> {
    let w = helpers::find_window_live(id, err)?;
    // SAFETY: API window mutations run on the editor main thread with exclusive access to `w`.
    unsafe { LiveWindowMut::from_raw(w.as_ptr()) }
}

fn tabpage_has_win_live(tab: LiveTabpage<'_>, target: WindowRef) -> bool {
    window::reovim_valid_tabpage(tab.as_ptr())
        && tab_windows_live(tab).any(|win| win.raw() == target)
}

fn is_same_tab(curtab: Option<TabpageRef>, target: Option<TabpageRef>) -> bool {
    curtab.is_some_and(|ct| target.is_some_and(|tp| ct == tp))
}

fn with_try<R>(e: &mut Error, f: impl FnOnce() -> R) -> R {
    let mut saved = helpers::TryState::default();
    helpers::try_enter(&mut saved);
    let result = f();
    helpers::try_leave(&saved, e);
    result
}

fn arena_ptr(arena: Option<&mut Arena>) -> *mut Arena {
    arena.map_or(ptr::null_mut(), ptr::from_mut)
}

fn arena_array_slice(arena: Option<&mut Arena>, items: &[Object]) -> Array {
    // SAFETY: `arena` is `None` (null) or an exclusive writable `Arena` on the main thread.
    unsafe { helpers::arena_array_from_slice(arena_ptr(arena), items) }
}

fn window_object(handle: i32) -> Object {
    Object {
        kind: WINDOW_KIND,
        data: crate::decoration::ApiData {
            integer: i64::from(handle),
        },
    }
}

fn emit_cmdwin_error(e: &mut Error) {
    error(
        e,
        helpers::truncate_at_nul(&crate::startup::globals_retired::e_cmdwin.0),
    );
}

fn win_set_buf_live(win: LiveWindow<'_>, buf: LiveBuffer<'_>, e: &mut Error) {
    // SAFETY: `win` and `buf` are live window and buffer handles on the main thread.
    unsafe { window::reovim_win_set_buf(win.as_ptr(), buf.as_ptr(), ptr::from_mut(e).cast()) };
}

fn redraw_window_later(win: &mut LiveWindowMut<'_>, kind: i32) {
    screen::redraw_live_later(win, kind);
}

fn is_cmdwin_restricted(
    win: WindowRef,
    buf: BufferRef,
    cmdwin: Option<WindowRef>,
    cmdwin_old: Option<WindowRef>,
    cmdwin_buf: Option<BufferRef>,
) -> bool {
    Some(win) == cmdwin || Some(win) == cmdwin_old || Some(buf) == cmdwin_buf
}

fn should_block_open_tab(cmdwin_type: i32, enter: bool, is_cmdwin_buf: bool) -> bool {
    (cmdwin_type != 0 && enter) || is_cmdwin_buf
}

fn resolve_hl_ns(ns: i64) -> Option<i32> {
    (ns >= -1).then_some(ns as i32)
}

struct SwitchWinGuard {
    saved: mem::MaybeUninit<window::SwitchWin>,
}

impl SwitchWinGuard {
    fn enter(win: LiveWindow<'_>) -> Self {
        let mut saved = mem::MaybeUninit::<window::SwitchWin>::uninit();
        // SAFETY: `win` is live on the main thread; `saved` is initialized by `reovim_switch_win`.
        unsafe {
            window::reovim_switch_win(saved.as_mut_ptr(), win.as_ptr(), ptr::null_mut(), true);
        }
        Self { saved }
    }
}

impl Drop for SwitchWinGuard {
    fn drop(&mut self) {
        // SAFETY: `self.saved` was initialized by `reovim_switch_win` in `SwitchWinGuard::enter`.
        unsafe {
            window::reovim_restore_win(self.saved.as_mut_ptr(), true);
        }
    }
}

/// Re-evaluate expression fold levels without resetting manually opened folds.
pub fn update_folds(id: i32, last: i32) {
    let mut err = OwnedError::new();
    if let Some(w) = helpers::find_window_live(id, err.as_mut()) {
        reovim_features::reovim_upcall_feat_fold_update(w.as_ptr(), 1, last);
    }
}

use super::helpers::integer as number;
fn get_buf(id: i32, e: &mut Error) -> i32 {
    helpers::find_window_live(id, e)
        .and_then(LiveWindow::buffer)
        .map_or(0, LiveBuffer::number)
}

fn set_buf(id: i32, bid: i32, e: &mut Error) {
    let p = helpers::find_window_live(id, e);
    let b = helpers::find_buffer_live(bid, e);
    let (Some(p), Some(b)) = (p, b) else {
        return;
    };
    let cmdwin = WindowRef::from_raw(window::host::command_win_ptr());
    let cmdwin_old = WindowRef::from_raw(window::host::cmdwin_old_win_ptr());
    let cmdwin_buf = BufferRef::from_raw(window::host::cmdwin_buffer_ptr());
    if is_cmdwin_restricted(p.raw(), b.raw(), cmdwin, cmdwin_old, cmdwin_buf) {
        emit_cmdwin_error(e);
        return;
    }
    win_set_buf_live(p, b, e);
}
fn get_cursor(id: i32, a: Option<&mut Arena>, e: &mut Error) -> Array {
    let Some(w) = helpers::find_window_live(id, e) else {
        return helpers::empty_array();
    };
    let pos = w.read(win_fields::CURSOR);
    arena_array_slice(a, &[number(pos.line as i64), number(pos.col as i64)])
}
/// `nvim_win_get_cursor` for Rust callers: (1-based line, byte column).
#[cfg(not(test))]
pub(crate) fn cursor(id: i32) -> Result<(i64, i64), std::string::String> {
    let mut err = OwnedError::new();
    let Some(w) = helpers::find_window_live(id, err.as_mut()) else {
        return Err(err.take_message("Invalid window id"));
    };
    let pos = w.read(win_fields::CURSOR);
    Ok((pos.line as i64, pos.col as i64))
}
fn set_cursor(id: i32, coords: Option<(i64, i64)>, e: &mut Error) {
    let Some(mut w) = find_window_live_mut(id, e) else {
        return;
    };
    let max_line = w.as_ref().buffer().map_or(0, LiveBuffer::line_count) as i64;
    let max_col = helpers::helpers_hf::max_column();
    let (row, col) = match validate_cursor_pos(coords, max_line, max_col) {
        Ok(coords) => coords,
        Err(err) => {
            err.emit(e);
            return;
        }
    };
    w.write(
        win_fields::CURSOR,
        Position {
            line: row,
            col,
            extra: 0,
        },
    );
    // SAFETY: `w` is a live window on the main thread.
    unsafe { cursor::reovim_check_cursor_col(w.as_ptr()) };
    w.write(win_fields::SET_CURSWANT, 1);
    {
        let _switch_guard = SwitchWinGuard::enter(w.as_ref());
        let cur_win = window::host::curwin_live().map_or(ptr::null_mut(), LiveWindow::as_ptr);
        // SAFETY: `cur_win` is the active window switched into by `SwitchWinGuard`.
        unsafe {
            cursor::viewport::scroll::reovim_update_topline(cur_win);
            cursor::viewport::reovim_validate_cursor(cur_win);
        }
    }
    redraw_window_later(&mut w, 10);
    w.set_redr_status(true);
}
fn dimension<const HEIGHT: bool>(id: i32, e: &mut Error) -> i64 {
    let Some(w) = helpers::find_window_live(id, e) else {
        return 0;
    };
    if HEIGHT {
        w.height() as i64
    } else {
        w.width() as i64
    }
}
fn set_dimension<const HEIGHT: bool>(id: i32, n: i64, e: &mut Error) {
    let Some(w) = helpers::find_window_live(id, e) else {
        return;
    };
    with_try(e, || {
        // SAFETY: `w` is a live window on the main thread inside a try block.
        unsafe {
            if HEIGHT {
                window::reovim_win_setheight_win(n as i32, w.as_ptr())
            } else {
                window::reovim_win_setwidth_win(n as i32, w.as_ptr())
            }
        }
    });
}
fn get_height(id: i32, e: &mut Error) -> i64 {
    dimension::<true>(id, e)
}
fn get_width(id: i32, e: &mut Error) -> i64 {
    dimension::<false>(id, e)
}
fn set_height(id: i32, n: i64, e: &mut Error) {
    set_dimension::<true>(id, n, e)
}
fn set_width(id: i32, n: i64, e: &mut Error) {
    set_dimension::<false>(id, n, e)
}
fn vars<const TAB: bool>(id: i32, e: &mut Error) -> Option<ptr::NonNull<crate::value::Dict>> {
    let raw = if TAB {
        helpers::find_tab_live(id, e)?.read(tab_fields::VARS)
    } else {
        helpers::find_window_live(id, e)?.read(win_fields::VARS)
    };
    ptr::NonNull::new(raw.cast())
}
fn get_var<const TAB: bool>(id: i32, n: String, a: Option<&mut Arena>, e: &mut Error) -> Object {
    let Some(d) = vars::<TAB>(id, e) else {
        return helpers::nil();
    };
    // SAFETY: `d` is a live vars dict returned by `vars` and `a` is `None` or a valid exclusive `Arena`.
    unsafe { helpers::dict_get(d.as_ptr(), n, arena_ptr(a), e) }
}
fn set_var<const TAB: bool, const DELETE: bool>(id: i32, n: String, v: Object, e: &mut Error) {
    if let Some(d) = vars::<TAB>(id, e) {
        // SAFETY: `d` is a live vars dict returned by `vars` on the main thread.
        unsafe { helpers::dict_set(d.as_ptr(), n, v, DELETE, false, ptr::null_mut(), e) };
    }
}
/// Non-erroring window variable lookup (zero allocations on miss).
pub fn try_win_get_var(id: i32, n: String, a: Option<&mut Arena>) -> Option<Object> {
    let mut err = OwnedError::new();
    let d = vars::<false>(id, err.as_mut())?;
    // SAFETY: `d` is a live window vars dict and `n`/`a` follow the API lookup contract.
    unsafe { helpers::try_dict_get_value(d.as_ptr(), n, arena_ptr(a)) }
}

fn win_get_var(id: i32, n: String, a: Option<&mut Arena>, e: &mut Error) -> Object {
    get_var::<false>(id, n, a, e)
}
fn win_set_var(id: i32, n: String, v: Object, e: &mut Error) {
    set_var::<false, false>(id, n, v, e)
}
fn win_del_var(id: i32, n: String, e: &mut Error) {
    set_var::<false, true>(id, n, helpers::nil(), e)
}
fn get_position(id: i32, a: Option<&mut Arena>, e: &mut Error) -> Array {
    let Some(w) = helpers::find_window_live(id, e) else {
        return helpers::empty_array();
    };
    arena_array_slice(a, &[number(w.row() as i64), number(w.col() as i64)])
}
fn get_tabpage(id: i32, e: &mut Error) -> i32 {
    helpers::find_window_live(id, e)
        .and_then(find_win_tabpage_live)
        .map_or(0, LiveTabpage::handle)
}
fn resolve_window_number(
    windows: impl IntoIterator<Item = (WindowRef, bool)>,
    target: WindowRef,
) -> Option<i64> {
    let mut winnr = 1i64;
    for (win, visible) in windows {
        if win == target {
            return Some(if visible { winnr } else { 0 });
        }
        winnr += i64::from(visible);
    }
    None
}

fn window_number_in_tab(target: WindowRef) -> i64 {
    window::host::tabpages_live_iter()
        .find_map(|tp| {
            resolve_window_number(
                tab_windows_live(tp).map(|wp| (wp.raw(), window::win_has_winnr_live(wp, tp))),
                target,
            )
        })
        .unwrap_or(0)
}

fn get_number(id: i32, e: &mut Error) -> i64 {
    helpers::find_window_live(id, e).map_or(0, |w| window_number_in_tab(w.raw()))
}
fn valid<const TAB: bool>(id: i32) -> bool {
    let mut err = OwnedError::new();
    if TAB {
        helpers::find_tab_live(id, err.as_mut()).is_some()
    } else {
        helpers::find_window_live(id, err.as_mut()).is_some()
    }
}
fn is_valid(id: i32) -> bool {
    valid::<false>(id)
}

struct CloseTarget<'a> {
    win: LiveWindow<'a>,
    tab: Option<LiveTabpage<'a>>,
    in_curtab: bool,
}

impl CloseTarget<'_> {
    fn other_tab_ptr(&self) -> *mut c_void {
        if self.in_curtab {
            ptr::null_mut()
        } else {
            self.tab.map_or(ptr::null_mut(), LiveTabpage::as_ptr)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CmdwinCloseDecision {
    Allow,
    QuitCmdwin,
    BlockedOldWin,
}

fn check_cmdwin_close(
    win: WindowRef,
    cmdwin_type: i32,
    cmdwin: Option<WindowRef>,
    cmdwin_old: Option<WindowRef>,
) -> CmdwinCloseDecision {
    if cmdwin_type != 0 {
        if Some(win) == cmdwin {
            return CmdwinCloseDecision::QuitCmdwin;
        }
        if Some(win) == cmdwin_old {
            return CmdwinCloseDecision::BlockedOldWin;
        }
    }
    CmdwinCloseDecision::Allow
}

fn can_close_in_cmdwin_live(win: LiveWindow<'_>, e: &mut Error) -> bool {
    let cmdwin = WindowRef::from_raw(window::host::command_win_ptr());
    let cmdwin_old = WindowRef::from_raw(window::host::cmdwin_old_win_ptr());
    match check_cmdwin_close(
        win.raw(),
        reovim_base::editor_globals::cmdwin_type(),
        cmdwin,
        cmdwin_old,
    ) {
        CmdwinCloseDecision::Allow => true,
        CmdwinCloseDecision::QuitCmdwin => {
            reovim_base::editor_globals::set_cmdwin_result(window::CTRL_C);
            false
        }
        CmdwinCloseDecision::BlockedOldWin => {
            if e.kind == -1 {
                emit_cmdwin_error(e);
            }
            false
        }
    }
}

fn prepare_window_close<'a>(id: i32, e: &mut Error) -> Option<CloseTarget<'a>> {
    let win = helpers::find_window_live(id, e)?;
    if !can_close_in_cmdwin_live(win, e) {
        return None;
    }
    let tab = find_win_tabpage_live(win);
    let curtab = window::host::curtab_live().map(LiveTabpage::raw);
    let in_curtab = is_same_tab(curtab, tab.map(LiveTabpage::raw));
    Some(CloseTarget {
        win,
        tab,
        in_curtab,
    })
}

fn hide(id: i32, e: &mut Error) {
    let Some(target) = prepare_window_close(id, e) else {
        return;
    };
    with_try(e, || {
        if crate::value::window::host::is_window_aucmd(target.win) {
            // SAFETY: `reovim_editing_error_text` returns a valid error message pointer for `error`.
            unsafe {
                crate::command::ex_docmd_retired::filename_native::error(
                    crate::command::ex_docmd_retired::reovim_editing_error_text(3),
                );
            }
        } else if target.in_curtab {
            // SAFETY: `target.win` is a live window in the current tabpage on the main thread.
            unsafe { window::reovim_win_close(target.win.as_ptr(), false, false) };
        } else {
            let t_ptr = target.other_tab_ptr();
            // SAFETY: `target.win` is a live window in inactive tabpage `t_ptr` on the main thread.
            unsafe { window::reovim_win_close_othertab(target.win.as_ptr(), 0, t_ptr, false) };
        }
    });
}
fn close(id: i32, force: bool, e: &mut Error) {
    let Some(target) = prepare_window_close(id, e) else {
        return;
    };
    let t_arg = target.other_tab_ptr();
    with_try(e, || {
        // SAFETY: `target.win` and `t_arg` are valid on the main thread inside a try block.
        unsafe { editing::reovim_ex_window_close(i32::from(force), target.win.as_ptr(), t_arg) };
    });
}

struct WinCallGuard {
    scratch: WinExecute,
    saved: helpers::TryState,
    restored: bool,
}

impl WinCallGuard {
    fn enter(win: LiveWindow<'_>, tab: Option<LiveTabpage<'_>>) -> (Self, bool) {
        let mut guard = Self {
            scratch: WinExecute::new(),
            saved: helpers::TryState::default(),
            restored: false,
        };
        helpers::try_enter(&mut guard.saved);
        let tab_ptr = tab.map_or(ptr::null_mut(), LiveTabpage::as_ptr);
        // SAFETY: `scratch` has `win_execute_T` layout and lives in-place across the synchronous call on the main thread.
        let entered = unsafe {
            window::reovim_win_execute_before(
                (&raw mut guard.scratch).cast(),
                win.as_ptr(),
                tab_ptr,
            )
        };
        (guard, entered)
    }

    fn restore(&mut self, err: &mut Error) {
        // SAFETY: `scratch` was initialized via `reovim_win_execute_before` in `enter`.
        unsafe {
            window::reovim_win_execute_after((&raw mut self.scratch).cast());
        }
        helpers::try_leave(&self.saved, err);
    }

    fn finish(mut self, err: &mut Error) {
        self.restored = true;
        self.restore(err);
    }
}

impl Drop for WinCallGuard {
    fn drop(&mut self) {
        if !self.restored {
            let mut ignore_err = OwnedError::new();
            self.restore(ignore_err.as_mut());
        }
    }
}

fn call(id: i32, fun: i32, e: &mut Error) -> Object {
    let Some(w) = helpers::find_window_live(id, e) else {
        return helpers::nil();
    };
    let tab = find_win_tabpage_live(w);
    let (guard, entered) = WinCallGuard::enter(w, tab);
    let result = if entered {
        // SAFETY: `w` is active via `WinCallGuard` and `fun` is a live Lua ref on the main thread.
        unsafe {
            executor::reovim_lua_call_ref(
                fun,
                ptr::null(),
                helpers::empty_array(),
                2,
                ptr::null_mut(),
                ptr::from_mut(e).cast(),
            )
        }
    } else {
        helpers::nil()
    };
    guard.finish(e);
    result
}
fn set_hl_ns(id: i32, ns: i64, e: &mut Error) {
    let Some(mut w) = find_window_live_mut(id, e) else {
        return;
    };
    let Some(ns_val) = resolve_hl_ns(ns) else {
        helpers::set_invalid_bytes(e, b"namespace", Some(b""), 0, false);
        return;
    };
    w.write(win_fields::HIGHLIGHT_NAMESPACE, ns_val);
    w.write(win_fields::HIGHLIGHT_UPDATE, 1);
    redraw_window_later(&mut w, 40);
}
fn put(d: &mut Dict, key: &CStr, value: Object) {
    assert!(!d.items.is_null() && d.size < d.capacity);
    let idx = d.size;
    // SAFETY: `d.items` is non-null with capacity `d.capacity > d.size` checked above.
    let slots = unsafe { core::slice::from_raw_parts_mut(d.items, d.capacity) };
    slots[idx] = Pair {
        key: String {
            data: key.as_ptr().cast_mut().cast(),
            size: key.to_bytes().len(),
        },
        value,
    };
    d.size += 1;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TextHeightMetrics {
    all: i64,
    fill: i64,
    end_row: i64,
    end_vcol: i64,
}

impl TextHeightMetrics {
    fn from_raw(all: i64, fill: i64, fill_extra: i64, end_line: i32, end_vcol: i64) -> Self {
        Self {
            all: all + fill_extra,
            fill: fill + fill_extra,
            end_row: i64::from(end_line) - 1,
            end_vcol,
        }
    }

    fn to_entries(self) -> [(&'static CStr, Object); 4] {
        [
            (c"all", number(self.all)),
            (c"fill", number(self.fill)),
            (c"end_row", number(self.end_row)),
            (c"end_vcol", number(self.end_vcol)),
        ]
    }
}

fn text_height(id: i32, o: &HeightOptions, a: Option<&mut Arena>, e: &mut Error) -> Dict {
    let Some(w) = helpers::find_window_live(id, e) else {
        return helpers::empty_dict();
    };
    let Some(b) = w.buffer() else {
        return helpers::empty_dict();
    };
    let count = b.line_count();
    let mut start = 1;
    let mut end = count;
    let mut oob = false;
    if o.has_start_row() {
        start = helpers::normalize(b.raw(), o.start_row, false, &mut oob) as i32;
    }
    if o.has_end_row() {
        end = helpers::normalize(b.raw(), o.end_row, false, &mut oob) as i32;
    }
    let max_col = crate::api::helpers::helpers_hf::max_column();
    let validated = match validate_height_options(o, start, end, oob, max_col) {
        Ok(v) => v,
        Err(err) => {
            err.emit(e);
            return helpers::empty_dict();
        }
    };
    let sc = validated.start_vcol;
    let mut ec = validated.end_vcol;
    let max = validated.max_height;
    let mut fill = 0;
    // SAFETY: `a` is `None` or a valid exclusive `Arena`, `w` is a live window, and `start`/`end`/`ec`/`fill` are valid.
    let (mut r, all, fill_extra) = unsafe {
        let r = helpers::reovim_api_arena_dict(arena_ptr(a), 4);
        let all = cursor::plines::reovim_win_text_height(
            w.as_ptr(),
            start,
            sc,
            &mut end,
            &mut ec,
            &mut fill,
            max,
        );
        let fill_extra = if !o.has_end_row() {
            cursor::plines::reovim_win_get_fill(w.as_ptr(), count + 1) as i64
        } else {
            0
        };
        (r, all, fill_extra)
    };
    let metrics = TextHeightMetrics::from_raw(all, fill, fill_extra, end, ec);
    for (key, value) in metrics.to_entries() {
        put(&mut r, key, value);
    }
    r
}
fn list_wins(id: i32, a: Option<&mut Arena>, e: &mut Error) -> Array {
    let Some(t) = helpers::find_tab_live(id, e) else {
        return helpers::empty_array();
    };
    if !window::reovim_valid_tabpage(t.as_ptr()) {
        return helpers::empty_array();
    }
    let items: Vec<Object> = tab_windows_live(t)
        .map(|w| window_object(w.handle()))
        .collect();
    arena_array_slice(a, &items)
}
fn tab_get_var(id: i32, n: String, a: Option<&mut Arena>, e: &mut Error) -> Object {
    get_var::<true>(id, n, a, e)
}
fn tab_set_var(id: i32, n: String, v: Object, e: &mut Error) {
    set_var::<true, false>(id, n, v, e)
}
fn tab_del_var(id: i32, n: String, e: &mut Error) {
    set_var::<true, true>(id, n, helpers::nil(), e)
}
fn tab_get_win(id: i32, e: &mut Error) -> i32 {
    let Some(t) = helpers::find_tab_live(id, e) else {
        return 0;
    };
    if !window::reovim_valid_tabpage(t.as_ptr()) {
        return 0;
    }
    if is_curtab(t) {
        return window::host::curwin_live().map_or(0, LiveWindow::handle);
    }
    if let Some(current) = t.current_win()
        && let Some(found) = tab_windows_live(t).find(|w| w.raw() == current.raw())
    {
        return found.handle();
    }
    std::process::abort()
}
fn tab_set_win(id: i32, wid: i32, e: &mut Error) {
    let Some(t) = helpers::find_tab_live(id, e) else {
        return;
    };
    let Some(w) = helpers::find_window_live(wid, e) else {
        return;
    };
    if !tabpage_has_win_live(t, w.raw()) {
        let message = format!("Window does not belong to tabpage {}", t.handle());
        error(e, message.as_bytes());
        return;
    }
    if is_curtab(t) {
        with_try(e, || {
            // SAFETY: `w` is a live window in the current tabpage inside a try block.
            unsafe { window::reovim_win_goto(w.as_ptr()) };
        });
    } else if t.current_win().is_none_or(|cw| cw.raw() != w.raw())
        && let Some(mut tp_mut) = find_tab_mut_by_ptr(t.raw())
    {
        let prev = tp_mut.as_ref().current_win().map(LiveWindow::raw);
        tp_mut.set_prev_win(prev);
        tp_mut.set_current_win(Some(w.raw()));
    }
}
fn tab_number(id: i32, e: &mut Error) -> i64 {
    helpers::find_tab_live(id, e).map_or(0, |t| window::reovim_tabpage_index(t.as_ptr()) as i64)
}
fn tab_valid(id: i32) -> bool {
    valid::<true>(id)
}
fn open_tab(bid: i32, enter: bool, opts: &TabOptions, e: &mut Error) -> i32 {
    let Some(b) = helpers::find_buffer_live(bid, e) else {
        return 0;
    };
    let cmdwin_buf = BufferRef::from_raw(window::host::cmdwin_buffer_ptr());
    if should_block_open_tab(
        reovim_base::editor_globals::cmdwin_type(),
        enter,
        cmdwin_buf.is_some_and(|cb| cb == b.raw()),
    ) {
        emit_cmdwin_error(e);
        return 0;
    }
    let after = opts.after_index();
    let mut p = ptr::null_mut();
    let t = with_try(e, || {
        // SAFETY: `reovim_win_new_tabpage` runs on the main thread inside a try block.
        unsafe { window::reovim_win_new_tabpage(after.wrapping_add(1), ptr::null(), enter, &mut p) }
    });
    let Some(tref) = TabpageRef::from_raw(t) else {
        if e.kind == -1 {
            error(e, b"Failed to create new tabpage")
        }
        return 0;
    };
    let Some(live_tp) = find_tab_live_by_ptr(tref) else {
        helpers::clear_error_ref(e);
        error(e, b"Tabpage was closed immediately");
        return 0;
    };
    if let Some(target_win) = WindowRef::from_raw(p)
        && let Some(live_win) = tab_windows_live(live_tp).find(|w| w.raw() == target_win)
        && live_win.buffer().is_none_or(|wb| wb.raw() != b.raw())
    {
        let block =
            crate::value::window::host::curwin_live().is_none_or(|cw| cw.raw() != live_win.raw());
        {
            let _autocmd_guard = AutocmdBlockGuard::enter(block);
            win_set_buf_live(live_win, b, e);
        }
        if !window::reovim_valid_tabpage(live_tp.as_ptr()) {
            helpers::clear_error_ref(e);
            error(e, b"Tabpage was closed immediately");
            return 0;
        }
    }
    live_tp.handle()
}
macro_rules! entry_export {
    ($c:literal,$name:ident,safe,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr) => {
        /// # Safety
        /// Retains Neovim's C API entry point contract (`C-unwind` for LuaJIT/error unwinding).
        #[unsafe(export_name = $c)]
        pub unsafe extern "C-unwind" fn $name($($arg:$ty),*) -> $ret {
            $body
        }
    };
    ($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr) => {
        /// # Safety
        /// Retains Neovim's C API entry point contract (`C-unwind` for LuaJIT/error unwinding).
        #[unsafe(export_name = $c)]
        pub unsafe extern "C-unwind" fn $name($($arg:$ty),*) -> $ret {
            // SAFETY: Caller upholds the Neovim C API entry point contract.
            unsafe { $body }
        }
    };
}
entry_export!("nvim_tabpage_list_wins",entry_nvim_tabpage_list_wins,(tabpage:i32,arena:*mut Arena,err:*mut Error)->Array,list_wins(tabpage,arena.as_mut(),&mut *err));
entry_export!("nvim_tabpage_get_var",entry_nvim_tabpage_get_var,(tabpage:i32,name:String,arena:*mut Arena,err:*mut Error)->Object,tab_get_var(tabpage,name,arena.as_mut(),&mut *err));
entry_export!("nvim_tabpage_set_var",entry_nvim_tabpage_set_var,(tabpage:i32,name:String,value:Object,err:*mut Error)->(),tab_set_var(tabpage,name,value,&mut *err));
entry_export!("nvim_tabpage_del_var",entry_nvim_tabpage_del_var,(tabpage:i32,name:String,err:*mut Error)->(),tab_del_var(tabpage,name,&mut *err));
entry_export!("nvim_tabpage_get_win",entry_nvim_tabpage_get_win,(tabpage:i32,err:*mut Error)->i32,tab_get_win(tabpage,&mut *err));
entry_export!("nvim_tabpage_set_win",entry_nvim_tabpage_set_win,(tabpage:i32,win:i32,err:*mut Error)->(),tab_set_win(tabpage,win,&mut *err));
entry_export!("nvim_tabpage_get_number",entry_nvim_tabpage_get_number,(tabpage:i32,err:*mut Error)->i64,tab_number(tabpage,&mut *err));
entry_export!("nvim_tabpage_is_valid",entry_nvim_tabpage_is_valid,safe,(tabpage:i32)->bool,tab_valid(tabpage));
entry_export!("nvim_open_tabpage",entry_nvim_open_tabpage,(buf:i32,enter:bool,config:*const TabOptions,err:*mut Error)->i32,open_tab(buf,enter,&*config,&mut *err));

// Retired `api/window.c`: the host table and the C entry points now live here.
// SAFETY: the table is immutable; its pointers name process-lifetime Native objects.
/// Stack scratch with the `sizeof`/`_Alignof` of `win_execute_T` (4160/8).
#[repr(C, align(8))]
pub(crate) struct WinExecute([u8; 4160]);

impl WinExecute {
    const fn new() -> Self {
        Self([0u8; 4160])
    }
}
macro_rules! entry {
    ($c:literal,$name:ident,safe,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr) => {
        /// # Safety
        /// Retains the C entry point of the retired `api/window.c`.
        pub unsafe extern "C-unwind" fn $name($($arg:$ty),*) -> $ret {
            $body
        }
    };
    ($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr) => {
        /// # Safety
        /// Retains the C entry point of the retired `api/window.c`.
        pub unsafe extern "C-unwind" fn $name($($arg:$ty),*) -> $ret {
            // SAFETY: C API caller satisfies Neovim's `api/window.c` entry-point contract.
            unsafe { $body }
        }
    };
}
entry!("nvim_win_get_buf",entry_nvim_win_get_buf,(id:i32,e:*mut Error)->i32,get_buf(id,&mut *e));
entry!("nvim_win_set_buf",entry_nvim_win_set_buf,(id:i32,bid:i32,e:*mut Error)->(),set_buf(id,bid,&mut *e));
entry_export!("nvim_win_get_cursor",entry_nvim_win_get_cursor,(id:i32,a:*mut Arena,e:*mut Error)->Array,get_cursor(id,a.as_mut(),&mut *e));
entry_export!("nvim_win_set_cursor",entry_nvim_win_set_cursor,(id:i32,pos:Array,e:*mut Error)->(),{
    let items = if pos.items.is_null() || pos.size == 0 {
        &[][..]
    } else {
        core::slice::from_raw_parts(pos.items, pos.size)
    };
    let coords = match items {
        [row_obj, col_obj] if row_obj.kind == 2 && col_obj.kind == 2 => {
            Some((row_obj.data.integer, col_obj.data.integer))
        }
        _ => None,
    };
    set_cursor(id, coords, &mut *e)
});
entry!("nvim_win_get_height",entry_nvim_win_get_height,(id:i32,e:*mut Error)->i64,get_height(id,&mut *e));
entry!("nvim_win_set_height",entry_nvim_win_set_height,(id:i32,n:i64,e:*mut Error)->(),set_height(id,n,&mut *e));
entry!("nvim_win_get_width",entry_nvim_win_get_width,(id:i32,e:*mut Error)->i64,get_width(id,&mut *e));
entry!("nvim_win_set_width",entry_nvim_win_set_width,(id:i32,n:i64,e:*mut Error)->(),set_width(id,n,&mut *e));
entry!("nvim_win_get_var",entry_nvim_win_get_var,(id:i32,n:String,a:*mut Arena,e:*mut Error)->Object,win_get_var(id,n,a.as_mut(),&mut *e));
entry!("nvim_win_set_var",entry_nvim_win_set_var,(id:i32,n:String,v:Object,e:*mut Error)->(),win_set_var(id,n,v,&mut *e));
entry!("nvim_win_del_var",entry_nvim_win_del_var,(id:i32,n:String,e:*mut Error)->(),win_del_var(id,n,&mut *e));
entry!("nvim_win_get_position",entry_nvim_win_get_position,(id:i32,a:*mut Arena,e:*mut Error)->Array,get_position(id,a.as_mut(),&mut *e));
entry!("nvim_win_get_tabpage",entry_nvim_win_get_tabpage,(id:i32,e:*mut Error)->i32,get_tabpage(id,&mut *e));
entry!("nvim_win_get_number",entry_nvim_win_get_number,(id:i32,e:*mut Error)->i64,get_number(id,&mut *e));
entry!("nvim_win_is_valid",entry_nvim_win_is_valid,safe,(id:i32)->bool,is_valid(id));
entry!("nvim_win_hide",entry_nvim_win_hide,(id:i32,e:*mut Error)->(),hide(id,&mut *e));
entry!("nvim_win_close",entry_nvim_win_close,(id:i32,force:bool,e:*mut Error)->(),close(id,force,&mut *e));
entry_export!("nvim_win_set_hl_ns",entry_nvim_win_set_hl_ns,(id:i32,ns:i64,e:*mut Error)->(),set_hl_ns(id,ns,&mut *e));
entry!("nvim_win_text_height",entry_nvim_win_text_height,(id:i32,opts:*const HeightOptions,a:*mut Arena,e:*mut Error)->Dict,text_height(id,&*opts,a.as_mut(),&mut *e));
entry!("nvim_win_call",entry_nvim_win_call,(id:i32,fun:i32,e:*mut Error)->Object,call(id,fun,&mut *e));

#[allow(dead_code)]
fn api_error_message(err: &mut Error) -> std::string::String {
    helpers::take_error_message(err, "nvim_win_call failed")
}

/// Native Rust closure form of `nvim_win_call(win, f)` (E-11).
///
/// Switches the current window context to `win`, executes `f`, and restores the
/// previous window context on success, error, or panic.
#[allow(dead_code)]
pub fn win_call<T>(
    win_id: i32,
    f: impl FnOnce() -> Result<T, std::string::String>,
) -> Result<T, std::string::String> {
    let mut err = OwnedError::new();
    let Some(w) = helpers::find_window_live(win_id, err.as_mut()) else {
        return Err(api_error_message(err.as_mut()));
    };
    let t = find_win_tabpage_live(w);

    let (guard, entered) = WinCallGuard::enter(w, t);
    let result = if entered { Some(f()) } else { None };
    guard.finish(err.as_mut());

    match result {
        Some(Ok(val)) => {
            if err.has_error() {
                Err(api_error_message(err.as_mut()))
            } else {
                Ok(val)
            }
        }
        Some(Err(e)) => Err(e),
        None => Err(if err.has_error() {
            api_error_message(err.as_mut())
        } else {
            "nvim_win_call: failed to enter window context".to_owned()
        }),
    }
}

/// Engine-neutral `ScriptFn` form of `nvim_win_call(win, fn)` (E-11).
#[allow(dead_code)]
pub fn win_call_fn(
    win_id: i32,
    fun: &crate::script::ScriptFn,
) -> Result<crate::script::Object, std::string::String> {
    win_call(win_id, || fun.call(&[]).map_err(|e| e.message))
}

#[allow(non_upper_case_globals)]
pub static reovim_api_window_host: u8 = 0;

#[cfg(test)]
mod window_api_safe_tests {
    use super::{
        CmdwinCloseDecision, CursorPosError, HeightOptionError, HeightOptions, OwnedError,
        TabOptions, TextHeightMetrics, ValidatedHeightRange, WINDOW_KIND, WinExecute,
        check_cmdwin_close, is_cmdwin_restricted, is_same_tab, resolve_hl_ns,
        resolve_window_number, should_block_open_tab, validate_cursor_pos, validate_height_options,
        window_object,
    };
    use reovim_state::typed_refs::{BufferRef, TabpageRef, WindowRef};

    #[test]
    fn validate_cursor_pos_checks_shape_and_bounds() {
        assert_eq!(
            validate_cursor_pos(None, 10, 100),
            Err(CursorPosError::InvalidShape)
        );
        assert_eq!(
            validate_cursor_pos(Some((0, 0)), 10, 100),
            Err(CursorPosError::LineOutOfRange)
        );
        assert_eq!(
            validate_cursor_pos(Some((11, 0)), 10, 100),
            Err(CursorPosError::LineOutOfRange)
        );
        assert_eq!(
            validate_cursor_pos(Some((1, -1)), 10, 100),
            Err(CursorPosError::ColOutOfRange)
        );
        assert_eq!(
            validate_cursor_pos(Some((1, 101)), 10, 100),
            Err(CursorPosError::ColOutOfRange)
        );
        assert_eq!(
            validate_cursor_pos(Some((10, 100)), 10, 100),
            Ok((10, 100))
        );
    }

    #[test]
    fn validate_height_options_covers_all_masks_and_errors() {
        let empty = HeightOptions {
            present: 0,
            start_row: 0,
            end_row: 0,
            start_vcol: 0,
            end_vcol: 0,
            max_height: 0,
        };
        assert_eq!(
            validate_height_options(&empty, 1, 5, false, 1000),
            Ok(ValidatedHeightRange {
                start_vcol: -1,
                end_vcol: -1,
                max_height: i64::MAX,
            })
        );
        assert_eq!(
            validate_height_options(&empty, 1, 5, true, 1000),
            Err(HeightOptionError::LineOutOfBounds)
        );
        assert_eq!(
            validate_height_options(&empty, 6, 5, false, 1000),
            Err(HeightOptionError::StartHigherThanEnd)
        );

        let sv_no_sr = HeightOptions {
            present: HeightOptions::MASK_START_VCOL,
            start_vcol: 2,
            ..empty
        };
        assert_eq!(
            validate_height_options(&sv_no_sr, 1, 5, false, 1000),
            Err(HeightOptionError::StartVcolWithoutStartRow)
        );

        let ev_no_er = HeightOptions {
            present: HeightOptions::MASK_END_VCOL,
            end_vcol: 2,
            ..empty
        };
        assert_eq!(
            validate_height_options(&ev_no_er, 1, 5, false, 1000),
            Err(HeightOptionError::EndVcolWithoutEndRow)
        );

        let inverted_vcol = HeightOptions {
            present: HeightOptions::MASK_START_ROW
                | HeightOptions::MASK_END_ROW
                | HeightOptions::MASK_START_VCOL
                | HeightOptions::MASK_END_VCOL,
            start_vcol: 10,
            end_vcol: 5,
            ..empty
        };
        assert_eq!(
            validate_height_options(&inverted_vcol, 3, 3, false, 1000),
            Err(HeightOptionError::StartVcolHigherThanEndVcol)
        );

        let bad_max = HeightOptions {
            present: HeightOptions::MASK_MAX_HEIGHT,
            max_height: 0,
            ..empty
        };
        assert_eq!(
            validate_height_options(&bad_max, 1, 5, false, 1000),
            Err(HeightOptionError::MaxHeightOutOfRange)
        );

        let full = HeightOptions {
            present: HeightOptions::MASK_START_ROW
                | HeightOptions::MASK_END_ROW
                | HeightOptions::MASK_START_VCOL
                | HeightOptions::MASK_END_VCOL
                | HeightOptions::MASK_MAX_HEIGHT,
            start_row: 1,
            end_row: 1,
            start_vcol: 2,
            end_vcol: 8,
            max_height: 20,
        };
        assert_eq!(
            validate_height_options(&full, 1, 1, false, 1000),
            Ok(ValidatedHeightRange {
                start_vcol: 2,
                end_vcol: 8,
                max_height: 20,
            })
        );
    }

    #[test]
    fn tab_options_and_win_execute_layout() {
        assert_eq!(
            TabOptions {
                present: 0,
                after: 42
            }
            .after_index(),
            -1
        );
        assert_eq!(
            TabOptions {
                present: TabOptions::MASK_AFTER,
                after: 3
            }
            .after_index(),
            3
        );
        assert_eq!(core::mem::size_of::<WinExecute>(), 4160);
        assert_eq!(core::mem::align_of::<WinExecute>(), 8);
    }

    #[test]
    fn text_height_metrics_and_entries() {
        let metrics = TextHeightMetrics::from_raw(10, 2, 3, 5, 12);
        assert_eq!(
            metrics,
            TextHeightMetrics {
                all: 13,
                fill: 5,
                end_row: 4,
                end_vcol: 12,
            }
        );
        let entries = metrics.to_entries();
        assert_eq!(entries[0].0, c"all");
        assert_eq!(entries[1].0, c"fill");
        assert_eq!(entries[2].0, c"end_row");
        assert_eq!(entries[3].0, c"end_vcol");
        assert!(entries.iter().all(|(_, obj)| obj.kind == 2));
    }

    #[test]
    fn window_predicate_helpers_are_pure_safe_rust() {
        let mut w1 = 0u8;
        let mut w2 = 0u8;
        let mut b1 = 0u8;
        let mut b2 = 0u8;
        let mut t1 = 0u8;
        let mut t2 = 0u8;
        let win1 = WindowRef::from_raw(core::ptr::from_mut(&mut w1).cast()).unwrap();
        let win2 = WindowRef::from_raw(core::ptr::from_mut(&mut w2).cast()).unwrap();
        let buf1 = BufferRef::from_raw(core::ptr::from_mut(&mut b1).cast()).unwrap();
        let buf2 = BufferRef::from_raw(core::ptr::from_mut(&mut b2).cast()).unwrap();
        let tab1 = TabpageRef::from_raw(core::ptr::from_mut(&mut t1).cast()).unwrap();
        let tab2 = TabpageRef::from_raw(core::ptr::from_mut(&mut t2).cast()).unwrap();

        assert!(!is_same_tab(None, None));
        assert!(!is_same_tab(Some(tab1), None));
        assert!(!is_same_tab(None, Some(tab1)));
        assert!(!is_same_tab(Some(tab1), Some(tab2)));
        assert!(is_same_tab(Some(tab1), Some(tab1)));

        assert!(!is_cmdwin_restricted(win1, buf1, None, None, None));
        assert!(is_cmdwin_restricted(win1, buf1, Some(win1), None, None));
        assert!(is_cmdwin_restricted(win1, buf1, None, Some(win1), None));
        assert!(is_cmdwin_restricted(win1, buf1, None, None, Some(buf1)));
        assert!(!is_cmdwin_restricted(
            win1,
            buf1,
            Some(win2),
            Some(win2),
            Some(buf2)
        ));

        assert!(!should_block_open_tab(0, true, false));
        assert!(!should_block_open_tab(1, false, false));
        assert!(should_block_open_tab(1, true, false));
        assert!(should_block_open_tab(0, false, true));

        assert_eq!(resolve_hl_ns(-2), None);
        assert_eq!(resolve_hl_ns(-1), Some(-1));
        assert_eq!(resolve_hl_ns(42), Some(42));

        assert_eq!(window_object(1000).kind, WINDOW_KIND);
    }

    #[test]
    fn resolve_window_number_and_owned_error_are_pure_safe_rust() {
        let mut w1 = 0u8;
        let mut w2 = 0u8;
        let mut w3 = 0u8;
        let mut w4 = 0u8;
        let win1 = WindowRef::from_raw(core::ptr::from_mut(&mut w1).cast()).unwrap();
        let win2 = WindowRef::from_raw(core::ptr::from_mut(&mut w2).cast()).unwrap();
        let win3 = WindowRef::from_raw(core::ptr::from_mut(&mut w3).cast()).unwrap();
        let win4 = WindowRef::from_raw(core::ptr::from_mut(&mut w4).cast()).unwrap();

        let entries = [(win1, true), (win2, false), (win3, true)];
        assert_eq!(resolve_window_number(entries, win1), Some(1));
        assert_eq!(resolve_window_number(entries, win2), Some(0));
        assert_eq!(resolve_window_number(entries, win3), Some(2));
        assert_eq!(resolve_window_number(entries, win4), None);

        let mut err = OwnedError::new();
        assert!(!err.has_error());
        assert_eq!(err.take_message("fallback"), "fallback");
    }

    #[test]
    fn check_cmdwin_close_decisions_are_pure_safe_rust() {
        let mut w1 = 0u8;
        let mut w2 = 0u8;
        let mut w3 = 0u8;
        let win1 = WindowRef::from_raw(core::ptr::from_mut(&mut w1).cast()).unwrap();
        let win2 = WindowRef::from_raw(core::ptr::from_mut(&mut w2).cast()).unwrap();
        let win3 = WindowRef::from_raw(core::ptr::from_mut(&mut w3).cast()).unwrap();

        assert_eq!(
            check_cmdwin_close(win1, 0, Some(win1), Some(win2)),
            CmdwinCloseDecision::Allow
        );
        assert_eq!(
            check_cmdwin_close(win1, 1, Some(win1), Some(win2)),
            CmdwinCloseDecision::QuitCmdwin
        );
        assert_eq!(
            check_cmdwin_close(win2, 1, Some(win1), Some(win2)),
            CmdwinCloseDecision::BlockedOldWin
        );
        assert_eq!(
            check_cmdwin_close(win3, 1, Some(win1), Some(win2)),
            CmdwinCloseDecision::Allow
        );
    }
}
