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
    screen::{self, ScreenHost},
    upcalls as executor,
    value::{
        mbyte::Position,
        window::{self, WindowHost},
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
#[repr(C)]
pub struct TabOptions {
    pub present: u64,
    pub after: i64,
}
unsafe fn field<T>(p: *mut c_void, o: usize) -> *mut T {
    unsafe { p.byte_add(o).cast() }
}
unsafe fn read<T: Copy>(p: *mut c_void, o: usize) -> T {
    unsafe { field::<T>(p, o).read() }
}
unsafe fn win(id: i32, e: *mut Error) -> *mut c_void {
    unsafe {
        helpers::reovim_api_find_window_by_handle(
            (&raw const crate::api::helpers::reovim_api_helpers_host),
            id,
            e,
        )
    }
}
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
        helpers::reovim_api_api_clear_error(
            &raw const helpers::reovim_api_helpers_host,
            &raw mut err,
        );
    }
}

unsafe fn tab(id: i32, e: *mut Error) -> *mut c_void {
    unsafe {
        helpers::reovim_api_find_tab_by_handle(
            (&raw const crate::api::helpers::reovim_api_helpers_host),
            id,
            e,
        )
    }
}
unsafe fn error(e: *mut Error, text: &[u8]) {
    unsafe { helpers::set_error(&crate::api::helpers::reovim_api_helpers_host, e, 0, text) }
}
unsafe fn invalid(e: *mut Error, text: &[u8]) {
    unsafe { helpers::set_error(&crate::api::helpers::reovim_api_helpers_host, e, 1, text) }
}
unsafe fn range(e: *mut Error, name: &CStr) {
    unsafe {
        helpers::reovim_api_api_err_invalid(
            (&raw const crate::api::helpers::reovim_api_helpers_host),
            e,
            name.as_ptr().cast(),
            c"out of range".as_ptr().cast(),
            0,
            false,
        )
    }
}
fn number(n: i64) -> Object {
    Object {
        kind: 2,
        data: ApiData { integer: n },
    }
}
unsafe fn pair(a: *mut Arena, x: i64, y: i64) -> Array {
    unsafe {
        let mut r = helpers::reovim_api_arena_array(
            (&raw const crate::api::helpers::reovim_api_helpers_host),
            a,
            2,
        );
        r.items.write(number(x));
        r.items.add(1).write(number(y));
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
            read(
                read(p, crate::value::window::WIN_BUFFER),
                crate::value::window::BUF_NUMBER,
            )
        }
    }
}

/// Returns `(bufnr, row_0based, col_0based)` for window `id` (`0` = current window)
/// without arena allocation or Lua entry.
#[cfg(not(test))]
pub unsafe fn win_buf_and_cursor(id: i32) -> Option<(i32, u32, u32)> {
    // SAFETY: Caller invokes on the editor main thread with initialized window/buffer hosts.
    unsafe {
        let mut err = Error {
            kind: -1,
            message: ptr::null_mut(),
        };
        let p = win(id, &raw mut err);
        if p.is_null() || err.kind != -1 {
            return None;
        }
        let bufnr: i32 = read(
            read(p, crate::value::window::WIN_BUFFER),
            crate::value::window::BUF_NUMBER,
        );
        let pos = read::<Position>(
            p,
            (*(&raw const reovim_window_host).cast::<WindowHost>()).win_cursor(),
        );
        let row = pos.line.saturating_sub(1).max(0) as u32;
        let col = pos.col.max(0) as u32;
        Some((bufnr, row, col))
    }
}
unsafe fn set_buf(id: i32, bid: i32, e: *mut Error) {
    unsafe {
        let p = win(id, e);
        let b = helpers::reovim_api_find_buffer_by_handle(
            (&raw const crate::api::helpers::reovim_api_helpers_host),
            bid,
            e,
        );
        if p.is_null() || b.is_null() {
            return;
        }
        let w = &*(&raw const reovim_window_host).cast::<WindowHost>();
        if p == *w.command_win() || p == *w.cmdwin_old_win() || b == *w.cmdwin_buffer() {
            error(
                e,
                helpers::bytes((&raw const crate::startup::globals_retired::e_cmdwin).cast()),
            );
            return;
        }
        if read::<*mut c_void>(p, crate::value::window::WIN_BUFFER) == b {
            return;
        }
        window::reovim_win_set_buf(
            p,
            b,
            e.cast(),
            (&raw const reovim_window_host).cast::<WindowHost>(),
        );
    }
}
unsafe fn get_cursor(id: i32, a: *mut Arena, e: *mut Error) -> Array {
    unsafe {
        let p = win(id, e);
        if p.is_null() {
            helpers::empty_array()
        } else {
            let pos = read::<Position>(
                p,
                (*(&raw const reovim_window_host).cast::<WindowHost>()).win_cursor(),
            );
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
            helpers::reovim_api_api_clear_error(
                &raw const helpers::reovim_api_helpers_host,
                &mut e,
            );
            return Err(message);
        }
        let pos = read::<Position>(
            p,
            (*(&raw const reovim_window_host).cast::<WindowHost>()).win_cursor(),
        );
        Ok((pos.line as i64, pos.col as i64))
    }
}
unsafe fn set_cursor(id: i32, pos: Array, e: *mut Error) {
    unsafe {
        let p = win(id, e);
        if p.is_null() {
            return;
        }
        if pos.size != 2 || (*pos.items).kind != 2 || (*pos.items.add(1)).kind != 2 {
            helpers::expected(
                &crate::api::helpers::reovim_api_helpers_host,
                e,
                c"pos".as_ptr().cast(),
                c"[row, col] array".as_ptr().cast(),
                ptr::null(),
            );
            return;
        }
        let row = (*pos.items).data.integer;
        let col = (*pos.items.add(1)).data.integer;
        let w = &*(&raw const reovim_window_host).cast::<WindowHost>();
        if row <= 0
            || row
                > read::<i32>(
                    read(p, crate::value::window::WIN_BUFFER),
                    crate::value::window::BUF_LINES,
                ) as i64
        {
            range(e, c"cursor line");
            return;
        }
        if col < 0 || col > crate::api::helpers::helpers_hf::max_column() {
            range(e, c"cursor column");
            return;
        }
        *field::<Position>(p, w.win_cursor()) = Position {
            line: row as i32,
            col: col as i32,
            extra: 0,
        };
        let viewport = (&raw const crate::cursor::viewport::retired::reovim_viewport_host);
        cursor::reovim_check_cursor_col(p, crate::cursor::hosts::cursor());
        *field::<bool>(p, crate::value::window::WIN_SET_CURSWANT) = true;
        let mut saved = mem::zeroed();
        window::reovim_switch_win(
            &mut saved,
            p,
            ptr::null_mut(),
            true,
            (&raw const reovim_window_host).cast::<WindowHost>(),
        );
        cursor::viewport::scroll::reovim_update_topline(
            *w.current_win(),
            crate::cursor::hosts::scroll(),
        );
        cursor::viewport::reovim_validate_cursor(*w.current_win(), viewport);
        window::reovim_restore_win(
            &mut saved,
            true,
            (&raw const reovim_window_host).cast::<WindowHost>(),
        );
        screen::reovim_redraw_later(
            p,
            10i32,
            (&raw const reovim_screen_host).cast::<ScreenHost>(),
        );
        *field::<bool>(p, crate::value::window::WIN_REDR_STATUS) = true;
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
        let mut saved = mem::zeroed();
        helpers::reovim_api_try_enter(
            (&raw const crate::api::helpers::reovim_api_helpers_host),
            &mut saved,
        );
        if HEIGHT {
            window::reovim_win_setheight_win(
                n as i32,
                p,
                (&raw const reovim_window_host).cast::<WindowHost>(),
            )
        } else {
            window::reovim_win_setwidth_win(
                n as i32,
                p,
                (&raw const reovim_window_host).cast::<WindowHost>(),
            )
        }
        helpers::reovim_api_try_leave(
            (&raw const crate::api::helpers::reovim_api_helpers_host),
            &saved,
            e,
        );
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
            helpers::reovim_api_dict_get_value(
                (&raw const crate::api::helpers::reovim_api_helpers_host),
                d,
                n,
                a,
                e,
            )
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
            helpers::reovim_api_dict_set_var(
                (&raw const crate::api::helpers::reovim_api_helpers_host),
                d,
                n,
                v,
                DELETE,
                false,
                ptr::null_mut(),
                e,
            );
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
                read::<i32>(p, crate::value::window::WIN_ROW) as i64,
                read::<i32>(p, crate::value::window::WIN_COL) as i64,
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
            read(
                window::reovim_win_find_tabpage(
                    p,
                    (&raw const reovim_window_host).cast::<WindowHost>(),
                ),
                crate::value::window::TAB_HANDLE,
            )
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
            read(p, crate::value::window::WIN_HANDLE),
            &mut t,
            &mut n,
            (&raw const reovim_window_host).cast::<WindowHost>(),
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
        helpers::reovim_api_api_clear_error(
            (&raw const crate::api::helpers::reovim_api_helpers_host),
            &mut e,
        );
        !p.is_null()
    }
}
unsafe fn is_valid(id: i32) -> bool {
    unsafe { valid::<false>(id) }
}
unsafe fn hide(id: i32, e: *mut Error) {
    unsafe {
        let p = win(id, e);
        if p.is_null()
            || !window::reovim_can_close_in_cmdwin(
                p,
                e.cast(),
                (&raw const reovim_window_host).cast::<WindowHost>(),
            )
        {
            return;
        }
        let w = &*(&raw const reovim_window_host).cast::<WindowHost>();
        let t = window::reovim_win_find_tabpage(
            p,
            (&raw const reovim_window_host).cast::<WindowHost>(),
        );
        let mut saved = mem::zeroed();
        helpers::reovim_api_try_enter(
            (&raw const crate::api::helpers::reovim_api_helpers_host),
            &mut saved,
        );
        if crate::value::window::eval_retired::reovim_window_aucmd(p) {
            crate::command::ex_docmd_retired::filename_native::error(
                crate::command::ex_docmd_retired::reovim_editing_error_text(3),
            );
        } else if t == *w.current_tab() {
            window::reovim_win_close(
                p,
                false,
                false,
                (&raw const reovim_window_host).cast::<WindowHost>(),
            );
        } else {
            window::reovim_win_close_othertab(
                p,
                0,
                t,
                false,
                (&raw const reovim_window_host).cast::<WindowHost>(),
            );
        }
        helpers::reovim_api_try_leave(
            (&raw const crate::api::helpers::reovim_api_helpers_host),
            &saved,
            e,
        );
    }
}
unsafe fn close(id: i32, force: bool, e: *mut Error) {
    unsafe {
        let p = win(id, e);
        if p.is_null()
            || !window::reovim_can_close_in_cmdwin(
                p,
                e.cast(),
                (&raw const reovim_window_host).cast::<WindowHost>(),
            )
        {
            return;
        }
        let t = window::reovim_win_find_tabpage(
            p,
            (&raw const reovim_window_host).cast::<WindowHost>(),
        );
        let mut saved = mem::zeroed();
        helpers::reovim_api_try_enter(
            (&raw const crate::api::helpers::reovim_api_helpers_host),
            &mut saved,
        );
        editing::reovim_ex_window_close(
            i32::from(force),
            p,
            if t == *(*(&raw const reovim_window_host).cast::<WindowHost>()).current_tab() {
                ptr::null_mut()
            } else {
                t
            },
        );
        helpers::reovim_api_try_leave(
            (&raw const crate::api::helpers::reovim_api_helpers_host),
            &saved,
            e,
        );
    }
}
unsafe fn call(id: i32, fun: i32, e: *mut Error, scratch: *mut c_void) -> Object {
    unsafe {
        let p = win(id, e);
        if p.is_null() {
            return helpers::nil();
        }
        let t = window::reovim_win_find_tabpage(
            p,
            (&raw const reovim_window_host).cast::<WindowHost>(),
        );
        let mut saved = mem::zeroed();
        helpers::reovim_api_try_enter(
            (&raw const crate::api::helpers::reovim_api_helpers_host),
            &mut saved,
        );
        let mut result = helpers::nil();
        if window::reovim_win_execute_before(
            scratch,
            p,
            t,
            (&raw const reovim_window_host).cast::<WindowHost>(),
        ) {
            result = executor::reovim_lua_call_ref(
                fun,
                ptr::null(),
                helpers::empty_array(),
                2,
                ptr::null_mut(),
                e,
                crate::host_tables::lua_runtime().cast(),
            );
        }
        window::reovim_win_execute_after(
            scratch,
            (&raw const reovim_window_host).cast::<WindowHost>(),
        );
        helpers::reovim_api_try_leave(
            (&raw const crate::api::helpers::reovim_api_helpers_host),
            &saved,
            e,
        );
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
                (&raw const crate::api::helpers::reovim_api_helpers_host),
                e,
                c"namespace".as_ptr().cast(),
                c"".as_ptr().cast(),
                0,
                false,
            );
            return;
        }
        *field::<i32>(p, crate::value::window::WIN_NS_HL) = ns as i32;
        *field::<i32>(p, 100usize) = 1;
        screen::reovim_redraw_later(
            p,
            40i32,
            (&raw const reovim_screen_host).cast::<ScreenHost>(),
        );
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
        let mut r = helpers::reovim_api_arena_dict(
            (&raw const crate::api::helpers::reovim_api_helpers_host),
            a,
            4,
        );
        let p = win(id, e);
        if p.is_null() {
            return r;
        }
        let _w = &*(&raw const reovim_window_host).cast::<WindowHost>();
        let b = read(p, crate::value::window::WIN_BUFFER);
        let count = read::<i32>(b, crate::value::window::BUF_LINES);
        let o = &*opts;
        let has = |i: usize| o.present & [1u64 << 3, 1 << 1, 1 << 5, 1 << 2, 1 << 4][i] != 0;
        let mut start = 1;
        let mut end = count;
        let mut sc = -1;
        let mut ec = -1;
        let mut oob = false;
        if has(0) {
            start = helpers::reovim_api_normalize_index(
                (&raw const crate::api::helpers::reovim_api_helpers_host),
                b,
                o.start_row,
                false,
                &mut oob,
            ) as i32;
        }
        if has(1) {
            end = helpers::reovim_api_normalize_index(
                (&raw const crate::api::helpers::reovim_api_helpers_host),
                b,
                o.end_row,
                false,
                &mut oob,
            ) as i32;
        }
        if oob {
            invalid(e, b"Line index out of bounds");
            return r;
        }
        if start > end {
            invalid(e, b"'start_row' is higher than 'end_row'");
            return r;
        }
        if has(2) {
            if !has(0) {
                invalid(e, b"'start_vcol' specified without 'start_row'");
                return r;
            }
            sc = o.start_vcol;
            if sc < 0 || sc > crate::api::helpers::helpers_hf::max_column() {
                range(e, c"start_vcol");
                return r;
            }
        }
        if has(3) {
            if !has(1) {
                invalid(e, b"'end_vcol' specified without 'end_row'");
                return r;
            }
            ec = o.end_vcol;
            if ec < 0 || ec > crate::api::helpers::helpers_hf::max_column() {
                range(e, c"end_vcol");
                return r;
            }
        }
        let max = if has(4) {
            if o.max_height <= 0 {
                range(e, c"max_height");
                return r;
            }
            o.max_height
        } else {
            i64::MAX
        };
        if start == end && sc >= 0 && ec >= 0 && sc > ec {
            invalid(e, b"'start_vcol' is higher than 'end_vcol'");
            return r;
        }
        let text = crate::cursor::hosts::plines();
        let mut fill = 0;
        let mut all = cursor::plines::reovim_win_text_height(
            p, start, sc, &mut end, &mut ec, &mut fill, max, text,
        );
        if !has(1) {
            let extra = cursor::plines::reovim_win_get_fill(p, count + 1, text) as i64;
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
unsafe fn first(h: &WindowHost, t: *mut c_void) -> *mut c_void {
    unsafe {
        if t == *h.current_tab() {
            *h.first_win()
        } else {
            read(t, crate::value::window::TAB_FIRST)
        }
    }
}
unsafe fn list_wins(id: i32, a: *mut Arena, e: *mut Error) -> Array {
    unsafe {
        let t = tab(id, e);
        if t.is_null()
            || !window::reovim_valid_tabpage(
                t,
                (&raw const reovim_window_host).cast::<WindowHost>(),
            )
        {
            return helpers::empty_array();
        }
        let w = &*(&raw const reovim_window_host).cast::<WindowHost>();
        let mut p = first(w, t);
        let mut n = 0;
        while !p.is_null() {
            n += 1;
            p = read(p, crate::value::window::WIN_NEXT)
        }
        let mut r = helpers::reovim_api_arena_array(
            (&raw const crate::api::helpers::reovim_api_helpers_host),
            a,
            n,
        );
        p = first(w, t);
        while !p.is_null() {
            r.items.add(r.size).write(Object {
                kind: WINDOW_KIND,
                data: ApiData {
                    integer: read::<i32>(p, crate::value::window::WIN_HANDLE) as i64,
                },
            });
            r.size += 1;
            p = read(p, crate::value::window::WIN_NEXT)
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
        if t.is_null()
            || !window::reovim_valid_tabpage(
                t,
                (&raw const reovim_window_host).cast::<WindowHost>(),
            )
        {
            return 0;
        }
        let w = &*(&raw const reovim_window_host).cast::<WindowHost>();
        if t == *w.current_tab() {
            return read(*w.current_win(), crate::value::window::WIN_HANDLE);
        }
        let current = read::<*mut c_void>(t, crate::value::window::TAB_CURRENT);
        let mut p = first(w, t);
        while !p.is_null() {
            if p == current {
                return read(p, crate::value::window::WIN_HANDLE);
            }
            p = read(p, crate::value::window::WIN_NEXT)
        }
        abort()
    }
}
use crate::ffi::libc_ext::abort;
pub(super) use crate::screen::retired::reovim_screen_host;
pub(super) use crate::value::window::eval_retired::REOVIM_WINDOW_HOST as reovim_window_host;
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
        let w = &*(&raw const reovim_window_host).cast::<WindowHost>();
        if !window::reovim_tabpage_win_valid(
            t,
            p,
            (&raw const reovim_window_host).cast::<WindowHost>(),
        ) {
            let message = format!(
                "Window does not belong to tabpage {}",
                read::<i32>(t, crate::value::window::TAB_HANDLE)
            );
            error(e, message.as_bytes());
            return;
        }
        if t == *w.current_tab() {
            let mut saved = mem::zeroed();
            helpers::reovim_api_try_enter(
                (&raw const crate::api::helpers::reovim_api_helpers_host),
                &mut saved,
            );
            window::reovim_win_goto(p, (&raw const reovim_window_host).cast::<WindowHost>());
            helpers::reovim_api_try_leave(
                (&raw const crate::api::helpers::reovim_api_helpers_host),
                &saved,
                e,
            );
        } else if read::<*mut c_void>(t, crate::value::window::TAB_CURRENT) != p {
            *field::<*mut c_void>(t, crate::value::window::TAB_PREV) =
                read(t, crate::value::window::TAB_CURRENT);
            *field::<*mut c_void>(t, crate::value::window::TAB_CURRENT) = p;
        }
    }
}
unsafe fn tab_number(id: i32, e: *mut Error) -> i64 {
    unsafe {
        let t = tab(id, e);
        if t.is_null() {
            0
        } else {
            window::reovim_tabpage_index(t, (&raw const reovim_window_host).cast::<WindowHost>())
                as i64
        }
    }
}
unsafe fn tab_valid(id: i32) -> bool {
    unsafe { valid::<true>(id) }
}
unsafe fn open_tab(bid: i32, enter: bool, opts: *const TabOptions, e: *mut Error) -> i32 {
    unsafe {
        let b = helpers::reovim_api_find_buffer_by_handle(
            (&raw const crate::api::helpers::reovim_api_helpers_host),
            bid,
            e,
        );
        if b.is_null() {
            return 0;
        }
        let w = &*(&raw const reovim_window_host).cast::<WindowHost>();
        if (*w.cmdwin_type() != 0 && enter) || b == *w.cmdwin_buffer() {
            error(
                e,
                helpers::bytes((&raw const crate::startup::globals_retired::e_cmdwin).cast()),
            );
            return 0;
        }
        let after = if (*opts).present & (1u64 << 1) != 0 {
            (*opts).after as i32
        } else {
            -1
        };
        let mut p = ptr::null_mut();
        let mut saved = mem::zeroed();
        helpers::reovim_api_try_enter(
            (&raw const crate::api::helpers::reovim_api_helpers_host),
            &mut saved,
        );
        let t = window::reovim_win_new_tabpage(
            after.wrapping_add(1),
            ptr::null(),
            enter,
            &mut p,
            (&raw const reovim_window_host).cast::<WindowHost>(),
        );
        helpers::reovim_api_try_leave(
            (&raw const crate::api::helpers::reovim_api_helpers_host),
            &saved,
            e,
        );
        if t.is_null() {
            if (*e).kind == -1 {
                error(e, b"Failed to create new tabpage")
            }
            return 0;
        }
        if !window::reovim_valid_tabpage(t, (&raw const reovim_window_host).cast::<WindowHost>()) {
            helpers::reovim_api_api_clear_error(
                (&raw const crate::api::helpers::reovim_api_helpers_host),
                e,
            );
            error(e, b"Tabpage was closed immediately");
            return 0;
        }
        if window::reovim_tabpage_win_valid(
            t,
            p,
            (&raw const reovim_window_host).cast::<WindowHost>(),
        ) && read::<*mut c_void>(p, crate::value::window::WIN_BUFFER) != b
        {
            let block = *w.current_win() != p;
            if block {
                *w.buffer_no_enter() += 1;
                *w.buffer_no_leave() += 1
            }
            window::reovim_win_set_buf(
                p,
                b,
                e.cast(),
                (&raw const reovim_window_host).cast::<WindowHost>(),
            );
            if block {
                *w.buffer_no_enter() -= 1;
                *w.buffer_no_leave() -= 1
            }
            if !window::reovim_valid_tabpage(
                t,
                (&raw const reovim_window_host).cast::<WindowHost>(),
            ) {
                helpers::reovim_api_api_clear_error(
                    (&raw const crate::api::helpers::reovim_api_helpers_host),
                    e,
                );
                error(e, b"Tabpage was closed immediately");
                return 0;
            }
        }
        read(t, crate::value::window::TAB_HANDLE)
    }
}
macro_rules! export {
    ($name:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Actual Native Host and API values must retain their original ownership/ABI.
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $name(h: *const Host, $($arg: $ty),*) -> $ret {
            unsafe { $kernel(&*h, $($arg),*) }
        }
    };
    (entry $c_name:literal, $entry:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains Neovim's C tabpage API entry point contract (`C-unwind` for LuaJIT/error unwinding).
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C-unwind" fn $entry($($arg: $ty),*) -> $ret {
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
pub(crate) struct WinExecute(mem::MaybeUninit<[u8; 4160]>);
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
    let mut scratch = WinExecute(mem::MaybeUninit::uninit());
    unsafe { call(id, fun, e, (&raw mut scratch).cast()) }
}

#[allow(dead_code)]
fn api_error_message(err: &mut Error) -> std::string::String {
    let msg = if !err.message.is_null() {
        // SAFETY: `err.message` is NUL-terminated when non-null per Neovim `Error` contract.
        unsafe { CStr::from_ptr(err.message.cast()) }
            .to_string_lossy()
            .into_owned()
    } else {
        "nvim_win_call failed".to_owned()
    };
    // SAFETY: `err` is caller-owned.
    unsafe { helpers::api_clear_error(err) };
    msg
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
                    window::reovim_win_execute_after(
                        (&raw mut self.scratch).cast(),
                        (&raw const reovim_window_host).cast::<WindowHost>(),
                    );
                    helpers::reovim_api_try_leave(
                        &raw const crate::api::helpers::reovim_api_helpers_host,
                        &self.saved,
                        &mut ignore_err,
                    );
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
    let t = unsafe {
        window::reovim_win_find_tabpage(p, (&raw const reovim_window_host).cast::<WindowHost>())
    };

    let mut guard = WinCallGuard {
        scratch: WinExecute(mem::MaybeUninit::uninit()),
        // SAFETY: `TryState` is a plain C struct initialized by `reovim_api_try_enter`.
        saved: unsafe { mem::zeroed() },
        restored: false,
    };
    // SAFETY: `saved` and `scratch` are exclusively owned on stack; `p` and `t` are live.
    let entered = unsafe {
        helpers::reovim_api_try_enter(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            &mut guard.saved,
        );
        window::reovim_win_execute_before(
            (&raw mut guard.scratch).cast(),
            p,
            t,
            (&raw const reovim_window_host).cast::<WindowHost>(),
        )
    };

    let result = if entered { Some(f()) } else { None };

    guard.restored = true;
    // SAFETY: Mirrors `call()` restoration order (`reovim_win_execute_after` then `reovim_api_try_leave`).
    unsafe {
        window::reovim_win_execute_after(
            (&raw mut guard.scratch).cast(),
            (&raw const reovim_window_host).cast::<WindowHost>(),
        );
        helpers::reovim_api_try_leave(
            &raw const crate::api::helpers::reovim_api_helpers_host,
            &guard.saved,
            &mut err,
        );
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
