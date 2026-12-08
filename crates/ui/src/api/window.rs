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
struct AutocmdBlockGuard {
    active: bool,
}

impl AutocmdBlockGuard {
    fn enter(active: bool) -> Self {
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
    reovim_api_find_tab_by_handle as tab, reovim_api_find_window_by_handle as win,
    set_exception as error, set_out_of_range as range, set_validation as invalid,
};
use crate::screen::{field, load as read};
/// Re-evaluate expression fold levels without resetting manually opened folds.
pub fn update_folds(id: i32, last: i32) {
    let mut err = Error {
        kind: -1,
        message: ptr::null_mut(),
    };
    // SAFETY: Called on the editor main thread, with window lookup before fold evaluation.
    unsafe {
        let window = win(id, &raw mut err);
        if !window.is_null() {
            reovim_features::reovim_upcall_feat_fold_update(window, 1, last);
        }
        helpers::reovim_api_api_clear_error(&raw mut err);
    }
}

fn number(n: i64) -> Object {
    Object {
        kind: 2,
        data: ApiData { integer: n },
    }
}
unsafe fn pair(a: *mut Arena, x: i64, y: i64) -> Array {
    // SAFETY: `reovim_api_arena_array(a, 2)` allocates writable capacity for 2 `Object`s.
    unsafe {
        let mut r = helpers::reovim_api_arena_array(a, 2);
        let slots = core::slice::from_raw_parts_mut(r.items, 2);
        slots[0] = number(x);
        slots[1] = number(y);
        r.size = 2;
        r
    }
}
unsafe fn get_buf(id: i32, e: *mut Error) -> i32 {
    unsafe {
        let p = win(id, e);
        if p.is_null() {
            0
        } else {
            reovim_state::typed_refs::BufferRef::from_raw_unchecked(read(
                p,
                crate::value::window::WIN_BUFFER,
            ))
            .read(reovim_state::typed_refs::buf::NUMBER)
        }
    }
}

unsafe fn set_buf(id: i32, bid: i32, e: *mut Error) {
    unsafe {
        let p = win(id, e);
        let b = helpers::reovim_api_find_buffer_by_handle(bid, e);
        if p.is_null() || b.is_null() {
            return;
        }
        if p == *crate::value::window::host::command_win()
            || p == *crate::value::window::host::cmdwin_old_win()
            || b == *crate::value::window::host::cmdwin_buffer()
        {
            error(
                e,
                helpers::bytes((&raw const crate::startup::globals_retired::e_cmdwin).cast()),
            );
            return;
        }
        window::reovim_win_set_buf(p, b, e.cast());
    }
}
unsafe fn get_cursor(id: i32, a: *mut Arena, e: *mut Error) -> Array {
    unsafe {
        let p = win(id, e);
        if p.is_null() {
            helpers::empty_array()
        } else {
            let pos = read::<Position>(p, crate::value::window::host::win_cursor());
            pair(a, pos.line as i64, pos.col as i64)
        }
    }
}
/// `nvim_win_get_cursor` for Rust callers: (1-based line, byte column).
#[cfg(not(test))]
pub(crate) fn cursor(id: i32) -> Result<(i64, i64), std::string::String> {
    let mut e = Error {
        kind: -1,
        message: ptr::null_mut(),
    };
    // SAFETY: main-thread lookup; `e` is local and cleared below.
    unsafe {
        let p = win(id, &mut e);
        if p.is_null() {
            let message = if e.message.is_null() {
                std::string::String::from("Invalid window id")
            } else {
                core::ffi::CStr::from_ptr(e.message.cast())
                    .to_string_lossy()
                    .into_owned()
            };
            helpers::reovim_api_api_clear_error(&mut e);
            return Err(message);
        }
        let pos = read::<Position>(p, crate::value::window::host::win_cursor());
        Ok((pos.line as i64, pos.col as i64))
    }
}
unsafe fn set_cursor(id: i32, pos: Array, e: *mut Error) {
    unsafe {
        let p = win(id, e);
        if p.is_null() {
            return;
        }
        let items = if pos.items.is_null() || pos.size == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(pos.items, pos.size)
        };
        let max_line = reovim_state::typed_refs::BufferRef::from_raw_unchecked(read(
            p,
            crate::value::window::WIN_BUFFER,
        ))
        .read(reovim_state::typed_refs::buf::LINES) as i64;
        let max_col = crate::api::helpers::helpers_hf::max_column();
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
        *field::<Position>(p, crate::value::window::host::win_cursor()) = Position {
            line: row,
            col,
            extra: 0,
        };
        cursor::reovim_check_cursor_col(p);
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
            .field(reovim_state::typed_refs::win::SET_CURSWANT) = 1;
        let mut saved = mem::zeroed();
        window::reovim_switch_win(&mut saved, p, ptr::null_mut(), true);
        cursor::viewport::scroll::reovim_update_topline(*crate::value::window::host::current_win());
        cursor::viewport::reovim_validate_cursor(*crate::value::window::host::current_win());
        window::reovim_restore_win(&mut saved, true);
        screen::reovim_redraw_later(p, 10i32);
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
            .field(reovim_state::typed_refs::win::REDR_STATUS) = true;
    }
}
unsafe fn dimension<const HEIGHT: bool>(id: i32, e: *mut Error) -> i64 {
    unsafe {
        let p = win(id, e);
        if p.is_null() {
            0
        } else {
            read::<i32>(
                p,
                if HEIGHT {
                    crate::value::window::WIN_HEIGHT
                } else {
                    crate::value::window::WIN_WIDTH
                },
            ) as i64
        }
    }
}
unsafe fn set_dimension<const HEIGHT: bool>(id: i32, n: i64, e: *mut Error) {
    unsafe {
        let p = win(id, e);
        if p.is_null() {
            return;
        }
        let mut saved = helpers::TryState::default();
        helpers::reovim_api_try_enter(&mut saved);
        if HEIGHT {
            window::reovim_win_setheight_win(n as i32, p)
        } else {
            window::reovim_win_setwidth_win(n as i32, p)
        }
        helpers::reovim_api_try_leave(&saved, e);
    }
}
unsafe fn get_height(id: i32, e: *mut Error) -> i64 {
    unsafe { dimension::<true>(id, e) }
}
unsafe fn get_width(id: i32, e: *mut Error) -> i64 {
    unsafe { dimension::<false>(id, e) }
}
unsafe fn set_height(id: i32, n: i64, e: *mut Error) {
    unsafe { set_dimension::<true>(id, n, e) }
}
unsafe fn set_width(id: i32, n: i64, e: *mut Error) {
    unsafe { set_dimension::<false>(id, n, e) }
}
unsafe fn vars<const TAB: bool>(id: i32, e: *mut Error) -> *mut crate::value::Dict {
    unsafe {
        let p = if TAB { tab(id, e) } else { win(id, e) };
        if p.is_null() {
            ptr::null_mut()
        } else {
            read(
                p,
                if TAB {
                    crate::value::window::TAB_VARS
                } else {
                    crate::value::window::WIN_VARS
                },
            )
        }
    }
}
unsafe fn get_var<const TAB: bool>(id: i32, n: String, a: *mut Arena, e: *mut Error) -> Object {
    unsafe {
        let d = vars::<TAB>(id, e);
        if d.is_null() {
            helpers::nil()
        } else {
            helpers::reovim_api_dict_get_value(d, n, a, e)
        }
    }
}
unsafe fn set_var<const TAB: bool, const DELETE: bool>(
    id: i32,
    n: String,
    v: Object,
    e: *mut Error,
) {
    unsafe {
        let d = vars::<TAB>(id, e);
        if !d.is_null() {
            helpers::reovim_api_dict_set_var(d, n, v, DELETE, false, ptr::null_mut(), e);
        }
    }
}
/// Non-erroring window variable lookup (zero allocations on miss).
///
/// # Safety
/// Runs on the main editor thread; `n` is a live `ApiString` and `a` is caller-owned.
pub unsafe fn try_win_get_var(id: i32, n: String, a: *mut Arena) -> Option<Object> {
    unsafe {
        let mut err = Error {
            kind: -1,
            message: ptr::null_mut(),
        };
        let d = vars::<false>(id, &mut err);
        if d.is_null() {
            if err.kind != -1 {
                helpers::api_clear_error(&mut err);
            }
            return None;
        }
        helpers::try_dict_get_value(d, n, a)
    }
}

unsafe fn win_get_var(id: i32, n: String, a: *mut Arena, e: *mut Error) -> Object {
    unsafe { get_var::<false>(id, n, a, e) }
}
unsafe fn win_set_var(id: i32, n: String, v: Object, e: *mut Error) {
    unsafe { set_var::<false, false>(id, n, v, e) }
}
unsafe fn win_del_var(id: i32, n: String, e: *mut Error) {
    unsafe { set_var::<false, true>(id, n, helpers::nil(), e) }
}
unsafe fn get_position(id: i32, a: *mut Arena, e: *mut Error) -> Array {
    unsafe {
        let p = win(id, e);
        if p.is_null() {
            helpers::empty_array()
        } else {
            pair(
                a,
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
                    .read(reovim_state::typed_refs::win::ROW) as i64,
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
                    .read(reovim_state::typed_refs::win::COL) as i64,
            )
        }
    }
}
unsafe fn get_tabpage(id: i32, e: *mut Error) -> i32 {
    unsafe {
        let p = win(id, e);
        if p.is_null() {
            0
        } else {
            reovim_state::typed_refs::TabpageRef::from_raw_unchecked(
                window::reovim_win_find_tabpage(p),
            )
            .read(reovim_state::typed_refs::tab::HANDLE)
        }
    }
}
unsafe fn get_number(id: i32, e: *mut Error) -> i64 {
    unsafe {
        let p = win(id, e);
        if p.is_null() {
            return 0;
        }
        let mut t = 0;
        let mut n = 0;
        window::reovim_win_get_tabwin(
            reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
                .read(reovim_state::typed_refs::win::HANDLE),
            &mut t,
            &mut n,
        );
        n as i64
    }
}
unsafe fn valid<const TAB: bool>(id: i32) -> bool {
    unsafe {
        let mut e = Error {
            kind: -1,
            message: ptr::null_mut(),
        };
        let p = if TAB {
            tab(id, &mut e)
        } else {
            win(id, &mut e)
        };
        helpers::reovim_api_api_clear_error(&mut e);
        !p.is_null()
    }
}
unsafe fn is_valid(id: i32) -> bool {
    unsafe { valid::<false>(id) }
}
unsafe fn hide(id: i32, e: *mut Error) {
    unsafe {
        let p = win(id, e);
        if p.is_null() || !window::reovim_can_close_in_cmdwin(p, e.cast()) {
            return;
        }
        let t = window::reovim_win_find_tabpage(p);
        let mut saved = helpers::TryState::default();
        helpers::reovim_api_try_enter(&mut saved);
        if crate::value::window::eval_retired::reovim_window_aucmd(p) {
            crate::command::ex_docmd_retired::filename_native::error(
                crate::command::ex_docmd_retired::reovim_editing_error_text(3),
            );
        } else if t == *crate::value::window::host::current_tab() {
            window::reovim_win_close(p, false, false);
        } else {
            window::reovim_win_close_othertab(p, 0, t, false);
        }
        helpers::reovim_api_try_leave(&saved, e);
    }
}
unsafe fn close(id: i32, force: bool, e: *mut Error) {
    unsafe {
        let p = win(id, e);
        if p.is_null() || !window::reovim_can_close_in_cmdwin(p, e.cast()) {
            return;
        }
        let t = window::reovim_win_find_tabpage(p);
        let mut saved = helpers::TryState::default();
        helpers::reovim_api_try_enter(&mut saved);
        editing::reovim_ex_window_close(
            i32::from(force),
            p,
            if t == *crate::value::window::host::current_tab() {
                ptr::null_mut()
            } else {
                t
            },
        );
        helpers::reovim_api_try_leave(&saved, e);
    }
}
unsafe fn call(id: i32, fun: i32, e: *mut Error, scratch: *mut c_void) -> Object {
    unsafe {
        let p = win(id, e);
        if p.is_null() {
            return helpers::nil();
        }
        let t = window::reovim_win_find_tabpage(p);
        let mut saved = helpers::TryState::default();
        helpers::reovim_api_try_enter(&mut saved);
        let mut result = helpers::nil();
        if window::reovim_win_execute_before(scratch, p, t) {
            result = executor::reovim_lua_call_ref(
                fun,
                ptr::null(),
                helpers::empty_array(),
                2,
                ptr::null_mut(),
                e.cast(),
            );
        }
        window::reovim_win_execute_after(scratch);
        helpers::reovim_api_try_leave(&saved, e);
        result
    }
}
unsafe fn set_hl_ns(id: i32, ns: i64, e: *mut Error) {
    unsafe {
        let p = win(id, e);
        if p.is_null() {
            return;
        }
        if ns < -1 {
            helpers::reovim_api_api_err_invalid(
                e,
                c"namespace".as_ptr().cast(),
                c"".as_ptr().cast(),
                0,
                false,
            );
            return;
        }
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
            .field(reovim_state::typed_refs::win::HIGHLIGHT_NAMESPACE) = ns as i32;
        *field::<i32>(p, 100usize) = 1;
        screen::reovim_redraw_later(p, 40i32);
    }
}
unsafe fn put(d: *mut Dict, key: &CStr, value: Object) {
    unsafe {
        (*d).items.add((*d).size).write(Pair {
            key: String {
                data: key.as_ptr().cast_mut().cast(),
                size: key.to_bytes().len(),
            },
            value,
        });
        (*d).size += 1
    }
}
unsafe fn text_height(id: i32, opts: *const HeightOptions, a: *mut Arena, e: *mut Error) -> Dict {
    unsafe {
        let mut r = helpers::reovim_api_arena_dict(a, 4);
        let p = win(id, e);
        if p.is_null() {
            return r;
        }
        let b = reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
            .read(reovim_state::typed_refs::win::BUFFER)
            .cast();
        let count = reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
            .read(reovim_state::typed_refs::buf::LINES);
        let o = &*opts;
        let mut start = 1;
        let mut end = count;
        let mut oob = false;
        if o.has_start_row() {
            start = helpers::reovim_api_normalize_index(b, o.start_row, false, &mut oob) as i32;
        }
        if o.has_end_row() {
            end = helpers::reovim_api_normalize_index(b, o.end_row, false, &mut oob) as i32;
        }
        let max_col = crate::api::helpers::helpers_hf::max_column();
        let validated = match validate_height_options(o, start, end, oob, max_col) {
            Ok(v) => v,
            Err(HeightOptionError::LineOutOfBounds) => {
                invalid(e, b"Line index out of bounds");
                return r;
            }
            Err(HeightOptionError::StartHigherThanEnd) => {
                invalid(e, b"'start_row' is higher than 'end_row'");
                return r;
            }
            Err(HeightOptionError::StartVcolWithoutStartRow) => {
                invalid(e, b"'start_vcol' specified without 'start_row'");
                return r;
            }
            Err(HeightOptionError::StartVcolOutOfRange) => {
                range(e, c"start_vcol");
                return r;
            }
            Err(HeightOptionError::EndVcolWithoutEndRow) => {
                invalid(e, b"'end_vcol' specified without 'end_row'");
                return r;
            }
            Err(HeightOptionError::EndVcolOutOfRange) => {
                range(e, c"end_vcol");
                return r;
            }
            Err(HeightOptionError::MaxHeightOutOfRange) => {
                range(e, c"max_height");
                return r;
            }
            Err(HeightOptionError::StartVcolHigherThanEndVcol) => {
                invalid(e, b"'start_vcol' is higher than 'end_vcol'");
                return r;
            }
        };
        let sc = validated.start_vcol;
        let mut ec = validated.end_vcol;
        let max = validated.max_height;
        let mut fill = 0;
        let mut all =
            cursor::plines::reovim_win_text_height(p, start, sc, &mut end, &mut ec, &mut fill, max);
        if !o.has_end_row() {
            let extra = cursor::plines::reovim_win_get_fill(p, count + 1) as i64;
            fill += extra;
            all += extra;
        }
        put(&mut r, c"all", number(all));
        put(&mut r, c"fill", number(fill));
        put(&mut r, c"end_row", number(end as i64 - 1));
        put(&mut r, c"end_vcol", number(ec));
        r
    }
}
unsafe fn first(t: *mut c_void) -> *mut c_void {
    unsafe {
        if t == *crate::value::window::host::current_tab() {
            *crate::value::window::host::first_win()
        } else {
            reovim_state::typed_refs::TabpageRef::from_raw_unchecked(t)
                .read(reovim_state::typed_refs::tab::FIRST)
                .cast()
        }
    }
}
unsafe fn list_wins(id: i32, a: *mut Arena, e: *mut Error) -> Array {
    unsafe {
        let t = tab(id, e);
        if t.is_null() || !window::reovim_valid_tabpage(t) {
            return helpers::empty_array();
        }
        let mut p = first(t);
        let mut n = 0;
        while !p.is_null() {
            n += 1;
            p = reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
                .read(reovim_state::typed_refs::win::NEXT)
                .cast()
        }
        let mut r = helpers::reovim_api_arena_array(a, n);
        if n > 0 {
            let slots = core::slice::from_raw_parts_mut(r.items, n);
            p = first(t);
            for slot in slots {
                *slot = Object {
                    kind: WINDOW_KIND,
                    data: ApiData {
                        integer: reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
                            .read(reovim_state::typed_refs::win::HANDLE)
                            as i64,
                    },
                };
                p = reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
                    .read(reovim_state::typed_refs::win::NEXT)
                    .cast();
            }
            r.size = n;
        }
        r
    }
}
unsafe fn tab_get_var(id: i32, n: String, a: *mut Arena, e: *mut Error) -> Object {
    unsafe { get_var::<true>(id, n, a, e) }
}
unsafe fn tab_set_var(id: i32, n: String, v: Object, e: *mut Error) {
    unsafe { set_var::<true, false>(id, n, v, e) }
}
unsafe fn tab_del_var(id: i32, n: String, e: *mut Error) {
    unsafe { set_var::<true, true>(id, n, helpers::nil(), e) }
}
unsafe fn tab_get_win(id: i32, e: *mut Error) -> i32 {
    unsafe {
        let t = tab(id, e);
        if t.is_null() || !window::reovim_valid_tabpage(t) {
            return 0;
        }
        if t == *crate::value::window::host::current_tab() {
            return reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                *crate::value::window::host::current_win(),
            )
            .read(reovim_state::typed_refs::win::HANDLE);
        }
        let current = reovim_state::typed_refs::TabpageRef::from_raw_unchecked(t)
            .read(reovim_state::typed_refs::tab::CURRENT);
        let mut p = first(t);
        while !p.is_null() {
            if p == current {
                return reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
                    .read(reovim_state::typed_refs::win::HANDLE);
            }
            p = reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
                .read(reovim_state::typed_refs::win::NEXT)
                .cast()
        }
        abort()
    }
}
use crate::ffi::libc_ext::abort;
unsafe fn tab_set_win(id: i32, wid: i32, e: *mut Error) {
    unsafe {
        let t = tab(id, e);
        if t.is_null() {
            return;
        }
        let p = win(wid, e);
        if p.is_null() {
            return;
        }
        if !window::reovim_tabpage_win_valid(t, p) {
            let message = format!(
                "Window does not belong to tabpage {}",
                reovim_state::typed_refs::TabpageRef::from_raw_unchecked(t)
                    .read(reovim_state::typed_refs::tab::HANDLE)
            );
            error(e, message.as_bytes());
            return;
        }
        if t == *crate::value::window::host::current_tab() {
            let mut saved = helpers::TryState::default();
            helpers::reovim_api_try_enter(&mut saved);
            window::reovim_win_goto(p);
            helpers::reovim_api_try_leave(&saved, e);
        } else if reovim_state::typed_refs::TabpageRef::from_raw_unchecked(t)
            .read(reovim_state::typed_refs::tab::CURRENT)
            != p
        {
            *reovim_state::typed_refs::TabpageRef::from_raw_unchecked(t)
                .field(reovim_state::typed_refs::tab::PREV) =
                reovim_state::typed_refs::TabpageRef::from_raw_unchecked(t)
                    .read(reovim_state::typed_refs::tab::CURRENT)
                    .cast();
            *reovim_state::typed_refs::TabpageRef::from_raw_unchecked(t)
                .field(reovim_state::typed_refs::tab::CURRENT) = p;
        }
    }
}
unsafe fn tab_number(id: i32, e: *mut Error) -> i64 {
    unsafe {
        let t = tab(id, e);
        if t.is_null() {
            0
        } else {
            window::reovim_tabpage_index(t) as i64
        }
    }
}
unsafe fn tab_valid(id: i32) -> bool {
    unsafe { valid::<true>(id) }
}
unsafe fn open_tab(bid: i32, enter: bool, opts: *const TabOptions, e: *mut Error) -> i32 {
    unsafe {
        let b = helpers::reovim_api_find_buffer_by_handle(bid, e);
        if b.is_null() {
            return 0;
        }
        if (reovim_base::editor_globals::cmdwin_type() != 0 && enter)
            || b == *crate::value::window::host::cmdwin_buffer()
        {
            error(
                e,
                helpers::bytes((&raw const crate::startup::globals_retired::e_cmdwin).cast()),
            );
            return 0;
        }
        let after = (*opts).after_index();
        let mut p = ptr::null_mut();
        let mut saved = helpers::TryState::default();
        helpers::reovim_api_try_enter(&mut saved);
        let t = window::reovim_win_new_tabpage(after.wrapping_add(1), ptr::null(), enter, &mut p);
        helpers::reovim_api_try_leave(&saved, e);
        if t.is_null() {
            if (*e).kind == -1 {
                error(e, b"Failed to create new tabpage")
            }
            return 0;
        }
        if !window::reovim_valid_tabpage(t) {
            helpers::reovim_api_api_clear_error(e);
            error(e, b"Tabpage was closed immediately");
            return 0;
        }
        if window::reovim_tabpage_win_valid(t, p)
            && reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
                .read(reovim_state::typed_refs::win::BUFFER)
                != b
        {
            let block = *crate::value::window::host::current_win() != p;
            {
                let _autocmd_guard = AutocmdBlockGuard::enter(block);
                window::reovim_win_set_buf(p, b, e.cast());
            }
            if !window::reovim_valid_tabpage(t) {
                helpers::reovim_api_api_clear_error(e);
                error(e, b"Tabpage was closed immediately");
                return 0;
            }
        }
        reovim_state::typed_refs::TabpageRef::from_raw_unchecked(t)
            .read(reovim_state::typed_refs::tab::HANDLE)
    }
}
macro_rules! export {
    (entry $c_name:literal, $entry:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains Neovim's C tabpage API entry point contract (`C-unwind` for LuaJIT/error unwinding).
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C-unwind" fn $entry($($arg: $ty),*) -> $ret {
            // SAFETY: Caller upholds the Neovim C tabpage API entry point contract.
            unsafe { $kernel($($arg),*) }
        }
    };
}
export!(entry "nvim_tabpage_list_wins", entry_nvim_tabpage_list_wins, list_wins, (tabpage: i32, arena: *mut Arena, err: *mut Error) -> Array);
export!(entry "nvim_tabpage_get_var", entry_nvim_tabpage_get_var, tab_get_var, (tabpage: i32, name: String, arena: *mut Arena, err: *mut Error) -> Object);
export!(entry "nvim_tabpage_set_var", entry_nvim_tabpage_set_var, tab_set_var, (tabpage: i32, name: String, value: Object, err: *mut Error) -> ());
export!(entry "nvim_tabpage_del_var", entry_nvim_tabpage_del_var, tab_del_var, (tabpage: i32, name: String, err: *mut Error) -> ());
export!(entry "nvim_tabpage_get_win", entry_nvim_tabpage_get_win, tab_get_win, (tabpage: i32, err: *mut Error) -> i32);
export!(entry "nvim_tabpage_set_win", entry_nvim_tabpage_set_win, tab_set_win, (tabpage: i32, win: i32, err: *mut Error) -> ());
export!(entry "nvim_tabpage_get_number", entry_nvim_tabpage_get_number, tab_number, (tabpage: i32, err: *mut Error) -> i64);
export!(entry "nvim_tabpage_is_valid", entry_nvim_tabpage_is_valid, tab_valid, (tabpage: i32) -> bool);
export!(entry "nvim_open_tabpage", entry_nvim_open_tabpage, open_tab, (buf: i32, enter: bool, config: *const TabOptions, err: *mut Error) -> i32);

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
macro_rules! entry {($c:literal,$name:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Retains the C entry point of the retired `api/window.c`.
 pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)->$ret{unsafe{$kernel($($arg),*)}}
}}
macro_rules! entry_export {($c:literal,$name:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Retains the C entry point of the retired `api/window.c`.
 #[unsafe(export_name = $c)] pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)->$ret{unsafe{$kernel($($arg),*)}}
}}
entry!("nvim_win_get_buf",entry_nvim_win_get_buf,get_buf,(id:i32,e:*mut Error)->i32);
entry!("nvim_win_set_buf",entry_nvim_win_set_buf,set_buf,(id:i32,bid:i32,e:*mut Error)->());
entry_export!("nvim_win_get_cursor",entry_nvim_win_get_cursor,get_cursor,(id:i32,a:*mut Arena,e:*mut Error)->Array);
entry_export!("nvim_win_set_cursor",entry_nvim_win_set_cursor,set_cursor,(id:i32,pos:Array,e:*mut Error)->());
entry!("nvim_win_get_height",entry_nvim_win_get_height,get_height,(id:i32,e:*mut Error)->i64);
entry!("nvim_win_set_height",entry_nvim_win_set_height,set_height,(id:i32,n:i64,e:*mut Error)->());
entry!("nvim_win_get_width",entry_nvim_win_get_width,get_width,(id:i32,e:*mut Error)->i64);
entry!("nvim_win_set_width",entry_nvim_win_set_width,set_width,(id:i32,n:i64,e:*mut Error)->());
entry!("nvim_win_get_var",entry_nvim_win_get_var,win_get_var,(id:i32,n:String,a:*mut Arena,e:*mut Error)->Object);
entry!("nvim_win_set_var",entry_nvim_win_set_var,win_set_var,(id:i32,n:String,v:Object,e:*mut Error)->());
entry!("nvim_win_del_var",entry_nvim_win_del_var,win_del_var,(id:i32,n:String,e:*mut Error)->());
entry!("nvim_win_get_position",entry_nvim_win_get_position,get_position,(id:i32,a:*mut Arena,e:*mut Error)->Array);
entry!("nvim_win_get_tabpage",entry_nvim_win_get_tabpage,get_tabpage,(id:i32,e:*mut Error)->i32);
entry!("nvim_win_get_number",entry_nvim_win_get_number,get_number,(id:i32,e:*mut Error)->i64);
entry!("nvim_win_is_valid",entry_nvim_win_is_valid,is_valid,(id:i32)->bool);
entry!("nvim_win_hide",entry_nvim_win_hide,hide,(id:i32,e:*mut Error)->());
entry!("nvim_win_close",entry_nvim_win_close,close,(id:i32,force:bool,e:*mut Error)->());
entry_export!("nvim_win_set_hl_ns",entry_nvim_win_set_hl_ns,set_hl_ns,(id:i32,ns:i64,e:*mut Error)->());
entry!("nvim_win_text_height",entry_nvim_win_text_height,text_height,(id:i32,opts:*const HeightOptions,a:*mut Arena,e:*mut Error)->Dict);
/// # Safety
/// Retains the C entry point of the retired `api/window.c` (stack `win_execute_T` scratch).
pub unsafe extern "C-unwind" fn entry_nvim_win_call(id: i32, fun: i32, e: *mut Error) -> Object {
    let mut scratch = WinExecute::new();
    // SAFETY: `scratch` is stack-owned with `win_execute_T` layout; caller upholds C-unwind ABI.
    unsafe { call(id, fun, e, (&raw mut scratch).cast()) }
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
                // SAFETY: `scratch` and `saved` were initialized before constructing this guard.
                unsafe {
                    window::reovim_win_execute_after((&raw mut self.scratch).cast());
                    helpers::reovim_api_try_leave(&self.saved, &mut ignore_err);
                    if ignore_err.kind != -1 {
                        helpers::api_clear_error(&mut ignore_err);
                    }
                }
            }
        }
    }

    let mut err = Error {
        kind: -1,
        message: ptr::null_mut(),
    };
    // SAFETY: `win` validates the window handle and sets `err` on failure.
    let p = unsafe { win(win_id, &mut err) };
    if p.is_null() {
        return Err(api_error_message(&mut err));
    }
    // SAFETY: `p` is a live window pointer.
    let t = window::reovim_win_find_tabpage(p);

    let mut guard = WinCallGuard {
        scratch: WinExecute::new(),
        saved: helpers::TryState::default(),
        restored: false,
    };
    // SAFETY: `saved` and `scratch` are exclusively owned on stack; `p` and `t` are live.
    let entered = unsafe {
        helpers::reovim_api_try_enter(&mut guard.saved);
        window::reovim_win_execute_before((&raw mut guard.scratch).cast(), p, t)
    };

    let result = if entered { Some(f()) } else { None };

    guard.restored = true;
    // SAFETY: Mirrors `call()` restoration order (`reovim_win_execute_after` then `reovim_api_try_leave`).
    unsafe {
        window::reovim_win_execute_after((&raw mut guard.scratch).cast());
        helpers::reovim_api_try_leave(&guard.saved, &mut err);
    }

    match result {
        Some(Ok(val)) => {
            if err.kind != -1 {
                Err(api_error_message(&mut err))
            } else {
                Ok(val)
            }
        }
        Some(Err(e)) => {
            if err.kind != -1 {
                // SAFETY: `err` is caller-owned.
                unsafe { helpers::api_clear_error(&mut err) };
            }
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
