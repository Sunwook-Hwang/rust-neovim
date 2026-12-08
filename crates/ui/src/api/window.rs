//! Window/tab API contracts compose canonical window and cursor owners.
#![allow(clippy::too_many_arguments)]
use super::helpers;
use crate::{
    allocation::Arena,
    command::editing,
    cursor,
    decoration::{
        ApiArray as Array, ApiData, ApiDict as Dict, ApiError as Error, ApiObject as Object,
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

fn parse_and_validate_cursor_pos(
    items: &[Object],
    max_line: i64,
    max_col: i64,
) -> Result<(i32, i32), CursorPosError> {
    if items.len() != 2 || items[0].kind != 2 || items[1].kind != 2 {
        return Err(CursorPosError::InvalidShape);
    }
    // SAFETY: Checked `kind == 2` (Integer) on both elements above.
    let (row, col) = unsafe { (items[0].data.integer, items[1].data.integer) };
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
    LiveBuffer, LiveTabpage, LiveWindow, TabpageRef, WindowRef, tab as tab_fields,
    win as win_fields,
};

fn tab_windows_live<'a>(tab: LiveTabpage<'a>) -> impl Iterator<Item = LiveWindow<'a>> {
    let first = if crate::value::window::host::curtab_live()
        .is_some_and(|ct| ct.as_ptr() == tab.as_ptr())
    {
        crate::value::window::host::firstwin_live()
    } else {
        tab.first_win()
    };
    core::iter::successors(first, |w| w.next())
}

fn find_win_tabpage_live<'a>(win: LiveWindow<'_>) -> Option<LiveTabpage<'a>> {
    crate::value::window::host::tabpages_live_iter()
        .find(|&tp| tab_windows_live(tp).any(|w| w.raw() == win.raw()))
}

fn tabpage_has_win_live(tab: LiveTabpage<'_>, target: WindowRef) -> bool {
    window::reovim_valid_tabpage(tab.as_ptr())
        && tab_windows_live(tab).any(|win| win.raw() == target)
}

/// Re-evaluate expression fold levels without resetting manually opened folds.
pub fn update_folds(id: i32, last: i32) {
    let mut err = Error {
        kind: -1,
        message: ptr::null_mut(),
    };
    if let Some(w) = helpers::find_window_live(id, &mut err) {
        reovim_features::reovim_upcall_feat_fold_update(w.as_ptr(), 1, last);
    }
    helpers::clear_error_ref(&mut err);
}

fn number(n: i64) -> Object {
    Object {
        kind: 2,
        data: ApiData { integer: n },
    }
}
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
    if p.as_ptr() == crate::value::window::host::command_win_ptr()
        || p.as_ptr() == crate::value::window::host::cmdwin_old_win_ptr()
        || b.as_ptr() == crate::value::window::host::cmdwin_buffer_ptr()
    {
        error(
            e,
            helpers::truncate_at_nul(&crate::startup::globals_retired::e_cmdwin.0),
        );
        return;
    }
    // SAFETY: `p` and `b` are live window and buffer handles on the main thread.
    unsafe { window::reovim_win_set_buf(p.as_ptr(), b.as_ptr(), ptr::from_mut(e).cast()) };
}
fn get_cursor(id: i32, a: *mut Arena, e: &mut Error) -> Array {
    let Some(w) = helpers::find_window_live(id, e) else {
        return helpers::empty_array();
    };
    let pos = w.read(win_fields::CURSOR);
    // SAFETY: `a` is null or a valid writable `Arena` on the main thread.
    unsafe {
        helpers::arena_array_from_slice(a, &[number(pos.line as i64), number(pos.col as i64)])
    }
}
/// `nvim_win_get_cursor` for Rust callers: (1-based line, byte column).
#[cfg(not(test))]
pub(crate) fn cursor(id: i32) -> Result<(i64, i64), std::string::String> {
    let mut e = Error {
        kind: -1,
        message: ptr::null_mut(),
    };
    let Some(w) = helpers::find_window_live(id, &mut e) else {
        return Err(helpers::take_error_message(&mut e, "Invalid window id"));
    };
    let pos = w.read(win_fields::CURSOR);
    Ok((pos.line as i64, pos.col as i64))
}
fn set_cursor(id: i32, pos: Array, e: &mut Error) {
    let Some(w) = helpers::find_window_live(id, e) else {
        return;
    };
    let p = w.as_ptr();
    let max_line = w.buffer().map_or(0, LiveBuffer::line_count) as i64;
    let max_col = crate::api::helpers::helpers_hf::max_column();
    // SAFETY: `pos.items` has `pos.size` initialized `Object`s when non-null; cursor updates and switch run on the main thread.
    unsafe {
        let items = if pos.items.is_null() || pos.size == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(pos.items, pos.size)
        };
        let (row, col) = match parse_and_validate_cursor_pos(items, max_line, max_col) {
            Ok(coords) => coords,
            Err(CursorPosError::InvalidShape) => {
                helpers::expected(
                    e,
                    c"pos".as_ptr().cast(),
                    c"[row, col] array".as_ptr().cast(),
                    ptr::null(),
                );
                return;
            }
            Err(CursorPosError::LineOutOfRange) => {
                range(e, c"cursor line");
                return;
            }
            Err(CursorPosError::ColOutOfRange) => {
                range(e, c"cursor column");
                return;
            }
        };
        *w.raw().field(win_fields::CURSOR) = Position {
            line: row,
            col,
            extra: 0,
        };
        cursor::reovim_check_cursor_col(p);
        *w.raw().field(win_fields::SET_CURSWANT) = 1;
        let mut saved = mem::MaybeUninit::<window::SwitchWin>::uninit();
        window::reovim_switch_win(saved.as_mut_ptr(), p, ptr::null_mut(), true);
        cursor::viewport::scroll::reovim_update_topline(*crate::value::window::host::current_win());
        cursor::viewport::reovim_validate_cursor(*crate::value::window::host::current_win());
        window::reovim_restore_win(saved.as_mut_ptr(), true);
        screen::reovim_redraw_later(p, 10i32);
        *w.raw().field(win_fields::REDR_STATUS) = true;
    }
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
    let mut saved = helpers::TryState::default();
    helpers::try_enter(&mut saved);
    // SAFETY: `w` is a live window on the main thread inside a try block.
    unsafe {
        if HEIGHT {
            window::reovim_win_setheight_win(n as i32, w.as_ptr())
        } else {
            window::reovim_win_setwidth_win(n as i32, w.as_ptr())
        }
    }
    helpers::try_leave(&saved, e);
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
fn vars<const TAB: bool>(id: i32, e: &mut Error) -> *mut crate::value::Dict {
    if TAB {
        helpers::find_tab_live(id, e).map_or(ptr::null_mut(), |t| t.read(tab_fields::VARS).cast())
    } else {
        helpers::find_window_live(id, e)
            .map_or(ptr::null_mut(), |w| w.read(win_fields::VARS).cast())
    }
}
fn get_var<const TAB: bool>(id: i32, n: String, a: *mut Arena, e: &mut Error) -> Object {
    let d = vars::<TAB>(id, e);
    if d.is_null() {
        helpers::nil()
    } else {
        // SAFETY: `d` is a live vars dict returned by `vars` and `a` is a valid/null arena.
        unsafe { helpers::dict_get(d, n, a, e) }
    }
}
fn set_var<const TAB: bool, const DELETE: bool>(id: i32, n: String, v: Object, e: &mut Error) {
    let d = vars::<TAB>(id, e);
    if !d.is_null() {
        // SAFETY: `d` is a live vars dict returned by `vars` on the main thread.
        unsafe { helpers::dict_set(d, n, v, DELETE, false, ptr::null_mut(), e) };
    }
}
/// Non-erroring window variable lookup (zero allocations on miss).
pub fn try_win_get_var(id: i32, n: String, a: Option<&mut Arena>) -> Option<Object> {
    let mut err = Error {
        kind: -1,
        message: ptr::null_mut(),
    };
    let d = vars::<false>(id, &mut err);
    if d.is_null() {
        helpers::clear_error_ref(&mut err);
        return None;
    }
    let arena = a.map_or(ptr::null_mut(), ptr::from_mut);
    // SAFETY: `d` is a live window vars dict and `n`/`arena` follow the API lookup contract.
    unsafe { helpers::try_dict_get_value(d, n, arena) }
}

fn win_get_var(id: i32, n: String, a: *mut Arena, e: &mut Error) -> Object {
    get_var::<false>(id, n, a, e)
}
fn win_set_var(id: i32, n: String, v: Object, e: &mut Error) {
    set_var::<false, false>(id, n, v, e)
}
fn win_del_var(id: i32, n: String, e: &mut Error) {
    set_var::<false, true>(id, n, helpers::nil(), e)
}
fn get_position(id: i32, a: *mut Arena, e: &mut Error) -> Array {
    let Some(w) = helpers::find_window_live(id, e) else {
        return helpers::empty_array();
    };
    // SAFETY: `a` is null or a valid writable `Arena` on the main thread.
    unsafe { helpers::arena_array_from_slice(a, &[number(w.row() as i64), number(w.col() as i64)]) }
}
fn get_tabpage(id: i32, e: &mut Error) -> i32 {
    helpers::find_window_live(id, e)
        .and_then(find_win_tabpage_live)
        .map_or(0, LiveTabpage::handle)
}
fn get_number(id: i32, e: &mut Error) -> i64 {
    let Some(w) = helpers::find_window_live(id, e) else {
        return 0;
    };
    let mut t = 0;
    let mut n = 0;
    // SAFETY: `w.handle()` is a valid window handle on the main thread.
    unsafe { window::reovim_win_get_tabwin(w.handle(), &mut t, &mut n) };
    n as i64
}
fn valid<const TAB: bool>(id: i32) -> bool {
    let mut e = Error {
        kind: -1,
        message: ptr::null_mut(),
    };
    let found = if TAB {
        helpers::find_tab_live(id, &mut e).is_some()
    } else {
        helpers::find_window_live(id, &mut e).is_some()
    };
    helpers::clear_error_ref(&mut e);
    found
}
fn is_valid(id: i32) -> bool {
    valid::<false>(id)
}
fn hide(id: i32, e: &mut Error) {
    let Some(w) = helpers::find_window_live(id, e) else {
        return;
    };
    // SAFETY: `w` is a live window on the main thread.
    let can_close =
        unsafe { window::reovim_can_close_in_cmdwin(w.as_ptr(), ptr::from_mut(e).cast()) };
    if !can_close {
        return;
    }
    let t = find_win_tabpage_live(w);
    let t_ptr = t.map_or(ptr::null_mut(), LiveTabpage::as_ptr);
    let is_curtab = crate::value::window::host::curtab_live()
        .is_some_and(|ct| t.is_some_and(|tp| ct.as_ptr() == tp.as_ptr()));
    let mut saved = helpers::TryState::default();
    helpers::try_enter(&mut saved);
    if crate::value::window::host::is_window_aucmd(w) {
        // SAFETY: `reovim_editing_error_text` returns a valid error message pointer for `error`.
        unsafe {
            crate::command::ex_docmd_retired::filename_native::error(
                crate::command::ex_docmd_retired::reovim_editing_error_text(3),
            );
        }
    } else if is_curtab {
        // SAFETY: `w` is a live window in the current tabpage on the main thread.
        unsafe { window::reovim_win_close(w.as_ptr(), false, false) };
    } else {
        // SAFETY: `w` is a live window in inactive tabpage `t_ptr` on the main thread.
        unsafe { window::reovim_win_close_othertab(w.as_ptr(), 0, t_ptr, false) };
    }
    helpers::try_leave(&saved, e);
}
fn close(id: i32, force: bool, e: &mut Error) {
    let Some(w) = helpers::find_window_live(id, e) else {
        return;
    };
    // SAFETY: `w` is a live window on the main thread.
    let can_close =
        unsafe { window::reovim_can_close_in_cmdwin(w.as_ptr(), ptr::from_mut(e).cast()) };
    if !can_close {
        return;
    }
    let t = find_win_tabpage_live(w);
    let is_curtab = crate::value::window::host::curtab_live()
        .is_some_and(|ct| t.is_some_and(|tp| ct.as_ptr() == tp.as_ptr()));
    let t_arg = if is_curtab {
        ptr::null_mut()
    } else {
        t.map_or(ptr::null_mut(), LiveTabpage::as_ptr)
    };
    let mut saved = helpers::TryState::default();
    helpers::try_enter(&mut saved);
    // SAFETY: `w` and `t_arg` are valid on the main thread inside a try block.
    unsafe { editing::reovim_ex_window_close(i32::from(force), w.as_ptr(), t_arg) };
    helpers::try_leave(&saved, e);
}
fn call(id: i32, fun: i32, e: &mut Error, scratch: &mut WinExecute) -> Object {
    let Some(w) = helpers::find_window_live(id, e) else {
        return helpers::nil();
    };
    let t_ptr = find_win_tabpage_live(w).map_or(ptr::null_mut(), LiveTabpage::as_ptr);
    let scratch_ptr: *mut c_void = ptr::from_mut(scratch).cast();
    let mut saved = helpers::TryState::default();
    helpers::try_enter(&mut saved);
    // SAFETY: `scratch` has `win_execute_T` layout and lives across the synchronous call on the main thread.
    let result = unsafe {
        let mut result = helpers::nil();
        if window::reovim_win_execute_before(scratch_ptr, w.as_ptr(), t_ptr) {
            result = executor::reovim_lua_call_ref(
                fun,
                ptr::null(),
                helpers::empty_array(),
                2,
                ptr::null_mut(),
                ptr::from_mut(e).cast(),
            );
        }
        window::reovim_win_execute_after(scratch_ptr);
        result
    };
    helpers::try_leave(&saved, e);
    result
}
fn set_hl_ns(id: i32, ns: i64, e: &mut Error) {
    let Some(w) = helpers::find_window_live(id, e) else {
        return;
    };
    if ns < -1 {
        helpers::set_invalid_bytes(e, b"namespace", Some(b""), 0, false);
        return;
    }
    // SAFETY: `w` is a live window on the main thread; highlight namespace fields and redraw scheduling run on main thread.
    unsafe {
        *w.raw().field(win_fields::HIGHLIGHT_NAMESPACE) = ns as i32;
        *w.raw().field(win_fields::HIGHLIGHT_UPDATE) = 1;
        screen::reovim_redraw_later(w.as_ptr(), 40i32);
    }
}
fn put(d: &mut Dict, key: &CStr, value: Object) {
    assert!(!d.items.is_null() && d.size < d.capacity);
    // SAFETY: `d.items` is non-null and `d.size < d.capacity` is checked above.
    unsafe {
        d.items.add(d.size).write(Pair {
            key: String {
                data: key.as_ptr().cast_mut().cast(),
                size: key.to_bytes().len(),
            },
            value,
        });
        d.size += 1
    }
}
fn text_height(id: i32, o: &HeightOptions, a: *mut Arena, e: &mut Error) -> Dict {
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
        Err(HeightOptionError::LineOutOfBounds) => {
            invalid(e, b"Line index out of bounds");
            return helpers::empty_dict();
        }
        Err(HeightOptionError::StartHigherThanEnd) => {
            invalid(e, b"'start_row' is higher than 'end_row'");
            return helpers::empty_dict();
        }
        Err(HeightOptionError::StartVcolWithoutStartRow) => {
            invalid(e, b"'start_vcol' specified without 'start_row'");
            return helpers::empty_dict();
        }
        Err(HeightOptionError::StartVcolOutOfRange) => {
            range(e, c"start_vcol");
            return helpers::empty_dict();
        }
        Err(HeightOptionError::EndVcolWithoutEndRow) => {
            invalid(e, b"'end_vcol' specified without 'end_row'");
            return helpers::empty_dict();
        }
        Err(HeightOptionError::EndVcolOutOfRange) => {
            range(e, c"end_vcol");
            return helpers::empty_dict();
        }
        Err(HeightOptionError::MaxHeightOutOfRange) => {
            range(e, c"max_height");
            return helpers::empty_dict();
        }
        Err(HeightOptionError::StartVcolHigherThanEndVcol) => {
            invalid(e, b"'start_vcol' is higher than 'end_vcol'");
            return helpers::empty_dict();
        }
    };
    let sc = validated.start_vcol;
    let mut ec = validated.end_vcol;
    let max = validated.max_height;
    let mut fill = 0;
    // SAFETY: `a` is null or a valid writable `Arena`, `w` is a live window, and `start`/`end`/`ec`/`fill` are valid.
    let (mut r, mut all, fill_extra) = unsafe {
        let r = helpers::reovim_api_arena_dict(a, 4);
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
    fill += fill_extra;
    all += fill_extra;
    put(&mut r, c"all", number(all));
    put(&mut r, c"fill", number(fill));
    put(&mut r, c"end_row", number(end as i64 - 1));
    put(&mut r, c"end_vcol", number(ec));
    r
}
fn list_wins(id: i32, a: *mut Arena, e: &mut Error) -> Array {
    let Some(t) = helpers::find_tab_live(id, e) else {
        return helpers::empty_array();
    };
    if !window::reovim_valid_tabpage(t.as_ptr()) {
        return helpers::empty_array();
    }
    let n = tab_windows_live(t).count();
    // SAFETY: `a` is null or valid writable on the main thread; `r.items` has capacity `n`.
    unsafe {
        let mut r = helpers::arena_array(a, n);
        if n > 0 {
            let slots = core::slice::from_raw_parts_mut(r.items, n);
            for (slot, w) in slots.iter_mut().zip(tab_windows_live(t)) {
                *slot = Object {
                    kind: WINDOW_KIND,
                    data: ApiData {
                        integer: w.handle() as i64,
                    },
                };
            }
            r.size = n;
        }
        r
    }
}
fn tab_get_var(id: i32, n: String, a: *mut Arena, e: &mut Error) -> Object {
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
    if crate::value::window::host::curtab_live().is_some_and(|ct| ct.as_ptr() == t.as_ptr()) {
        return crate::value::window::host::curwin_live().map_or(0, LiveWindow::handle);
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
    if crate::value::window::host::curtab_live().is_some_and(|ct| ct.as_ptr() == t.as_ptr()) {
        let mut saved = helpers::TryState::default();
        helpers::try_enter(&mut saved);
        // SAFETY: `w` is a live window in the current tabpage inside a try block.
        unsafe { window::reovim_win_goto(w.as_ptr()) };
        helpers::try_leave(&saved, e);
    } else if t.current_win().is_none_or(|cw| cw.raw() != w.raw()) {
        // SAFETY: `t` is a live inactive tabpage and `w` is validated to belong to `t`.
        unsafe {
            *t.raw().field(tab_fields::PREV) = t.read(tab_fields::CURRENT);
            *t.raw().field(tab_fields::CURRENT) = w.as_ptr();
        }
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
    if (reovim_base::editor_globals::cmdwin_type() != 0 && enter)
        || b.as_ptr() == crate::value::window::host::cmdwin_buffer_ptr()
    {
        error(
            e,
            helpers::truncate_at_nul(&crate::startup::globals_retired::e_cmdwin.0),
        );
        return 0;
    }
    let after = opts.after_index();
    let mut p = ptr::null_mut();
    let mut saved = helpers::TryState::default();
    helpers::try_enter(&mut saved);
    // SAFETY: `reovim_win_new_tabpage` runs on the main thread inside a try block.
    let t = unsafe {
        window::reovim_win_new_tabpage(after.wrapping_add(1), ptr::null(), enter, &mut p)
    };
    helpers::try_leave(&saved, e);
    let Some(tref) = TabpageRef::from_raw(t) else {
        if e.kind == -1 {
            error(e, b"Failed to create new tabpage")
        }
        return 0;
    };
    if !window::reovim_valid_tabpage(t) {
        helpers::clear_error_ref(e);
        error(e, b"Tabpage was closed immediately");
        return 0;
    }
    // SAFETY: `t` is a valid tabpage, `p` was initialized by `reovim_win_new_tabpage`, and `b` is a live buffer.
    unsafe {
        if window::reovim_tabpage_win_valid(t, p)
            && WindowRef::from_raw_unchecked(p).read(win_fields::BUFFER) != b.as_ptr()
        {
            let block = crate::value::window::host::curwin_live().is_none_or(|cw| cw.as_ptr() != p);
            {
                let _autocmd_guard = AutocmdBlockGuard::enter(block);
                window::reovim_win_set_buf(p, b.as_ptr(), ptr::from_mut(e).cast());
            }
            if !window::reovim_valid_tabpage(t) {
                helpers::clear_error_ref(e);
                error(e, b"Tabpage was closed immediately");
                return 0;
            }
        }
        tref.read(tab_fields::HANDLE)
    }
}
macro_rules! export {
    (entry $c_name:literal, $entry:ident, safe, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:expr) => {
        /// # Safety
        /// Retains Neovim's C tabpage API entry point contract (`C-unwind` for LuaJIT/error unwinding).
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C-unwind" fn $entry($($arg: $ty),*) -> $ret {
            $body
        }
    };
    (entry $c_name:literal, $entry:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:expr) => {
        /// # Safety
        /// Retains Neovim's C tabpage API entry point contract (`C-unwind` for LuaJIT/error unwinding).
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C-unwind" fn $entry($($arg: $ty),*) -> $ret {
            // SAFETY: Caller upholds the Neovim C tabpage API entry point contract.
            unsafe { $body }
        }
    };
}
export!(entry "nvim_tabpage_list_wins", entry_nvim_tabpage_list_wins, (tabpage: i32, arena: *mut Arena, err: *mut Error) -> Array, list_wins(tabpage, arena, &mut *err));
export!(entry "nvim_tabpage_get_var", entry_nvim_tabpage_get_var, (tabpage: i32, name: String, arena: *mut Arena, err: *mut Error) -> Object, tab_get_var(tabpage, name, arena, &mut *err));
export!(entry "nvim_tabpage_set_var", entry_nvim_tabpage_set_var, (tabpage: i32, name: String, value: Object, err: *mut Error) -> (), tab_set_var(tabpage, name, value, &mut *err));
export!(entry "nvim_tabpage_del_var", entry_nvim_tabpage_del_var, (tabpage: i32, name: String, err: *mut Error) -> (), tab_del_var(tabpage, name, &mut *err));
export!(entry "nvim_tabpage_get_win", entry_nvim_tabpage_get_win, (tabpage: i32, err: *mut Error) -> i32, tab_get_win(tabpage, &mut *err));
export!(entry "nvim_tabpage_set_win", entry_nvim_tabpage_set_win, (tabpage: i32, win: i32, err: *mut Error) -> (), tab_set_win(tabpage, win, &mut *err));
export!(entry "nvim_tabpage_get_number", entry_nvim_tabpage_get_number, (tabpage: i32, err: *mut Error) -> i64, tab_number(tabpage, &mut *err));
export!(entry "nvim_tabpage_is_valid", entry_nvim_tabpage_is_valid, safe, (tabpage: i32) -> bool, tab_valid(tabpage));
export!(entry "nvim_open_tabpage", entry_nvim_open_tabpage, (buf: i32, enter: bool, config: *const TabOptions, err: *mut Error) -> i32, open_tab(buf, enter, &*config, &mut *err));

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
macro_rules! entry_export {
    ($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr) => {
        /// # Safety
        /// Retains the C entry point of the retired `api/window.c`.
        #[unsafe(export_name = $c)]
        pub unsafe extern "C-unwind" fn $name($($arg:$ty),*) -> $ret {
            // SAFETY: C API caller satisfies Neovim's `api/window.c` entry-point contract.
            unsafe { $body }
        }
    };
}
entry!("nvim_win_get_buf",entry_nvim_win_get_buf,(id:i32,e:*mut Error)->i32,get_buf(id,&mut *e));
entry!("nvim_win_set_buf",entry_nvim_win_set_buf,(id:i32,bid:i32,e:*mut Error)->(),set_buf(id,bid,&mut *e));
entry_export!("nvim_win_get_cursor",entry_nvim_win_get_cursor,(id:i32,a:*mut Arena,e:*mut Error)->Array,get_cursor(id,a,&mut *e));
entry_export!("nvim_win_set_cursor",entry_nvim_win_set_cursor,(id:i32,pos:Array,e:*mut Error)->(),set_cursor(id,pos,&mut *e));
entry!("nvim_win_get_height",entry_nvim_win_get_height,(id:i32,e:*mut Error)->i64,get_height(id,&mut *e));
entry!("nvim_win_set_height",entry_nvim_win_set_height,(id:i32,n:i64,e:*mut Error)->(),set_height(id,n,&mut *e));
entry!("nvim_win_get_width",entry_nvim_win_get_width,(id:i32,e:*mut Error)->i64,get_width(id,&mut *e));
entry!("nvim_win_set_width",entry_nvim_win_set_width,(id:i32,n:i64,e:*mut Error)->(),set_width(id,n,&mut *e));
entry!("nvim_win_get_var",entry_nvim_win_get_var,(id:i32,n:String,a:*mut Arena,e:*mut Error)->Object,win_get_var(id,n,a,&mut *e));
entry!("nvim_win_set_var",entry_nvim_win_set_var,(id:i32,n:String,v:Object,e:*mut Error)->(),win_set_var(id,n,v,&mut *e));
entry!("nvim_win_del_var",entry_nvim_win_del_var,(id:i32,n:String,e:*mut Error)->(),win_del_var(id,n,&mut *e));
entry!("nvim_win_get_position",entry_nvim_win_get_position,(id:i32,a:*mut Arena,e:*mut Error)->Array,get_position(id,a,&mut *e));
entry!("nvim_win_get_tabpage",entry_nvim_win_get_tabpage,(id:i32,e:*mut Error)->i32,get_tabpage(id,&mut *e));
entry!("nvim_win_get_number",entry_nvim_win_get_number,(id:i32,e:*mut Error)->i64,get_number(id,&mut *e));
entry!("nvim_win_is_valid",entry_nvim_win_is_valid,safe,(id:i32)->bool,is_valid(id));
entry!("nvim_win_hide",entry_nvim_win_hide,(id:i32,e:*mut Error)->(),hide(id,&mut *e));
entry!("nvim_win_close",entry_nvim_win_close,(id:i32,force:bool,e:*mut Error)->(),close(id,force,&mut *e));
entry_export!("nvim_win_set_hl_ns",entry_nvim_win_set_hl_ns,(id:i32,ns:i64,e:*mut Error)->(),set_hl_ns(id,ns,&mut *e));
entry!("nvim_win_text_height",entry_nvim_win_text_height,(id:i32,opts:*const HeightOptions,a:*mut Arena,e:*mut Error)->Dict,text_height(id,&*opts,a,&mut *e));
/// # Safety
/// Retains the C entry point of the retired `api/window.c` (stack `win_execute_T` scratch).
pub unsafe extern "C-unwind" fn entry_nvim_win_call(id: i32, fun: i32, e: *mut Error) -> Object {
    let mut scratch = WinExecute::new();
    // SAFETY: `scratch` is stack-owned with `win_execute_T` layout; caller upholds C-unwind ABI.
    unsafe { call(id, fun, &mut *e, &mut scratch) }
}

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
    struct WinCallGuard {
        scratch: WinExecute,
        saved: helpers::TryState,
        restored: bool,
    }
    impl Drop for WinCallGuard {
        fn drop(&mut self) {
            if !self.restored {
                let mut ignore_err = Error {
                    kind: -1,
                    message: ptr::null_mut(),
                };
                // SAFETY: `scratch` was initialized via `reovim_win_execute_before` before constructing this guard.
                unsafe {
                    window::reovim_win_execute_after((&raw mut self.scratch).cast());
                }
                helpers::try_leave(&self.saved, &mut ignore_err);
                helpers::clear_error_ref(&mut ignore_err);
            }
        }
    }

    let mut err = Error {
        kind: -1,
        message: ptr::null_mut(),
    };
    let Some(w) = helpers::find_window_live(win_id, &mut err) else {
        return Err(api_error_message(&mut err));
    };
    let t = find_win_tabpage_live(w).map_or(ptr::null_mut(), LiveTabpage::as_ptr);

    let mut guard = WinCallGuard {
        scratch: WinExecute::new(),
        saved: helpers::TryState::default(),
        restored: false,
    };
    helpers::try_enter(&mut guard.saved);
    // SAFETY: `scratch` is exclusively owned on stack; `w` and `t` are live on the main thread.
    let entered = unsafe {
        window::reovim_win_execute_before((&raw mut guard.scratch).cast(), w.as_ptr(), t)
    };

    let result = if entered { Some(f()) } else { None };

    guard.restored = true;
    // SAFETY: Mirrors `call()` restoration order (`reovim_win_execute_after` then `try_leave`).
    unsafe {
        window::reovim_win_execute_after((&raw mut guard.scratch).cast());
    }
    helpers::try_leave(&guard.saved, &mut err);

    match result {
        Some(Ok(val)) => {
            if err.kind != -1 {
                Err(api_error_message(&mut err))
            } else {
                Ok(val)
            }
        }
        Some(Err(e)) => {
            helpers::clear_error_ref(&mut err);
            Err(e)
        }
        None => Err(if err.kind != -1 {
            api_error_message(&mut err)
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
        CursorPosError, HeightOptionError, HeightOptions, TabOptions, ValidatedHeightRange,
        WinExecute, number, parse_and_validate_cursor_pos, validate_height_options,
    };
    use crate::decoration::{ApiData, ApiObject as Object};

    #[test]
    fn parse_and_validate_cursor_pos_checks_shape_and_bounds() {
        let non_int = Object {
            kind: 1,
            data: ApiData { boolean: true },
        };
        assert_eq!(
            parse_and_validate_cursor_pos(&[], 10, 100),
            Err(CursorPosError::InvalidShape)
        );
        assert_eq!(
            parse_and_validate_cursor_pos(&[number(1), non_int], 10, 100),
            Err(CursorPosError::InvalidShape)
        );
        assert_eq!(
            parse_and_validate_cursor_pos(&[number(0), number(0)], 10, 100),
            Err(CursorPosError::LineOutOfRange)
        );
        assert_eq!(
            parse_and_validate_cursor_pos(&[number(11), number(0)], 10, 100),
            Err(CursorPosError::LineOutOfRange)
        );
        assert_eq!(
            parse_and_validate_cursor_pos(&[number(1), number(-1)], 10, 100),
            Err(CursorPosError::ColOutOfRange)
        );
        assert_eq!(
            parse_and_validate_cursor_pos(&[number(1), number(101)], 10, 100),
            Err(CursorPosError::ColOutOfRange)
        );
        assert_eq!(
            parse_and_validate_cursor_pos(&[number(10), number(100)], 10, 100),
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
}
