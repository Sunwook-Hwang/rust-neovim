//! Window/tab API contracts compose canonical window and cursor owners.
#![allow(clippy::too_many_arguments)]
use super::helpers::{self, Host as HelpersHost};
use crate::{
    allocation::Arena,
    command::editing::{self, EditingHost},
    cursor,
    decoration::{
        ApiArray as Array, ApiData, ApiDict as Dict, ApiError as Error, ApiObject as Object,
        ApiPair as Pair, ApiString as String,
    },
    lua::converter::executor,
    screen::{self, ScreenHost},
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
#[repr(C)]
pub struct Host {
    pub helpers: *const HelpersHost,
    pub windows: *const WindowHost,
    pub lua: *const executor::RuntimeHost,
    pub screen: *const ScreenHost,
    pub editing: *const EditingHost,
    pub hl_needs_update: usize,
    pub height_bits: [u64; 5],
    pub after_bit: u64,
    pub redraw_valid: i32,
    pub redraw_invalid: i32,
    pub cmdwin_error: *const u8,
}
unsafe fn field<T>(p: *mut c_void, o: usize) -> *mut T {
    unsafe { p.byte_add(o).cast() }
}
unsafe fn read<T: Copy>(p: *mut c_void, o: usize) -> T {
    unsafe { field::<T>(p, o).read() }
}
unsafe fn win(h: &Host, id: i32, e: *mut Error) -> *mut c_void {
    unsafe { helpers::reovim_api_find_window_by_handle(h.helpers, id, e) }
}
unsafe fn tab(h: &Host, id: i32, e: *mut Error) -> *mut c_void {
    unsafe { helpers::reovim_api_find_tab_by_handle(h.helpers, id, e) }
}
unsafe fn error(h: &Host, e: *mut Error, text: &[u8]) {
    unsafe { helpers::set_error(&*h.helpers, e, 0, text) }
}
unsafe fn invalid(h: &Host, e: *mut Error, text: &[u8]) {
    unsafe { helpers::set_error(&*h.helpers, e, 1, text) }
}
unsafe fn range(h: &Host, e: *mut Error, name: &CStr) {
    unsafe {
        helpers::reovim_api_api_err_invalid(
            h.helpers,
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
unsafe fn pair(h: &Host, a: *mut Arena, x: i64, y: i64) -> Array {
    unsafe {
        let mut r = helpers::reovim_api_arena_array(h.helpers, a, 2);
        r.items.write(number(x));
        r.items.add(1).write(number(y));
        r.size = 2;
        r
    }
}
unsafe fn get_buf(h: &Host, id: i32, e: *mut Error) -> i32 {
    unsafe {
        let p = win(h, id, e);
        if p.is_null() {
            0
        } else {
            let w = &*h.windows;
            read(read(p, w.win_buffer), w.buf_number)
        }
    }
}
unsafe fn set_buf(h: &Host, id: i32, bid: i32, e: *mut Error) {
    unsafe {
        let p = win(h, id, e);
        let b = helpers::reovim_api_find_buffer_by_handle(h.helpers, bid, e);
        if p.is_null() || b.is_null() {
            return;
        }
        let w = &*h.windows;
        if p == *w.command_win || p == *w.cmdwin_old_win || b == *w.cmdwin_buffer {
            error(h, e, helpers::bytes(h.cmdwin_error));
            return;
        }
        window::reovim_win_set_buf(p, b, e.cast(), h.windows);
    }
}
unsafe fn get_cursor(h: &Host, id: i32, a: *mut Arena, e: *mut Error) -> Array {
    unsafe {
        let p = win(h, id, e);
        if p.is_null() {
            helpers::empty_array()
        } else {
            let pos = read::<Position>(p, (*h.windows).win_cursor);
            pair(h, a, pos.line as i64, pos.col as i64)
        }
    }
}
unsafe fn set_cursor(h: &Host, id: i32, pos: Array, e: *mut Error) {
    unsafe {
        let p = win(h, id, e);
        if p.is_null() {
            return;
        }
        if pos.size != 2 || (*pos.items).kind != 2 || (*pos.items.add(1)).kind != 2 {
            helpers::expected(
                &*h.helpers,
                e,
                c"pos".as_ptr().cast(),
                c"[row, col] array".as_ptr().cast(),
                ptr::null(),
            );
            return;
        }
        let row = (*pos.items).data.integer;
        let col = (*pos.items.add(1)).data.integer;
        let w = &*h.windows;
        if row <= 0 || row > read::<i32>(read(p, w.win_buffer), w.buf_lines) as i64 {
            range(h, e, c"cursor line");
            return;
        }
        if col < 0 || col > (*h.helpers).max_column {
            range(h, e, c"cursor column");
            return;
        }
        *field::<Position>(p, w.win_cursor) = Position {
            line: row as i32,
            col: col as i32,
            extra: 0,
        };
        let viewport = (*w.mouse).viewport;
        cursor::reovim_check_cursor_col(p, (*viewport).cursor);
        *field::<bool>(p, w.win_set_curswant) = true;
        let mut saved = mem::zeroed();
        window::reovim_switch_win(&mut saved, p, ptr::null_mut(), true, h.windows);
        cursor::viewport::scroll::reovim_update_topline(*w.current_win, (*viewport).scroll);
        cursor::viewport::reovim_validate_cursor(*w.current_win, viewport);
        window::reovim_restore_win(&mut saved, true, h.windows);
        screen::reovim_redraw_later(p, h.redraw_valid, h.screen);
        *field::<bool>(p, w.win_redr_status) = true;
    }
}
unsafe fn dimension<const HEIGHT: bool>(h: &Host, id: i32, e: *mut Error) -> i64 {
    unsafe {
        let p = win(h, id, e);
        if p.is_null() {
            0
        } else {
            read::<i32>(
                p,
                if HEIGHT {
                    (*h.windows).win_height
                } else {
                    (*h.windows).win_width
                },
            ) as i64
        }
    }
}
unsafe fn set_dimension<const HEIGHT: bool>(h: &Host, id: i32, n: i64, e: *mut Error) {
    unsafe {
        let p = win(h, id, e);
        if p.is_null() {
            return;
        }
        let mut saved = mem::zeroed();
        helpers::reovim_api_try_enter(h.helpers, &mut saved);
        if HEIGHT {
            window::reovim_win_setheight_win(n as i32, p, h.windows)
        } else {
            window::reovim_win_setwidth_win(n as i32, p, h.windows)
        }
        helpers::reovim_api_try_leave(h.helpers, &saved, e);
    }
}
unsafe fn get_height(h: &Host, id: i32, e: *mut Error) -> i64 {
    unsafe { dimension::<true>(h, id, e) }
}
unsafe fn get_width(h: &Host, id: i32, e: *mut Error) -> i64 {
    unsafe { dimension::<false>(h, id, e) }
}
unsafe fn set_height(h: &Host, id: i32, n: i64, e: *mut Error) {
    unsafe { set_dimension::<true>(h, id, n, e) }
}
unsafe fn set_width(h: &Host, id: i32, n: i64, e: *mut Error) {
    unsafe { set_dimension::<false>(h, id, n, e) }
}
unsafe fn vars<const TAB: bool>(h: &Host, id: i32, e: *mut Error) -> *mut crate::value::Dict {
    unsafe {
        let p = if TAB { tab(h, id, e) } else { win(h, id, e) };
        if p.is_null() {
            ptr::null_mut()
        } else {
            read(
                p,
                if TAB {
                    (*h.windows).tab_vars
                } else {
                    (*h.windows).win_vars
                },
            )
        }
    }
}
unsafe fn get_var<const TAB: bool>(
    h: &Host,
    id: i32,
    n: String,
    a: *mut Arena,
    e: *mut Error,
) -> Object {
    unsafe {
        let d = vars::<TAB>(h, id, e);
        if d.is_null() {
            helpers::nil()
        } else {
            helpers::reovim_api_dict_get_value(h.helpers, d, n, a, e)
        }
    }
}
unsafe fn set_var<const TAB: bool, const DELETE: bool>(
    h: &Host,
    id: i32,
    n: String,
    v: Object,
    e: *mut Error,
) {
    unsafe {
        let d = vars::<TAB>(h, id, e);
        if !d.is_null() {
            helpers::reovim_api_dict_set_var(h.helpers, d, n, v, DELETE, false, ptr::null_mut(), e);
        }
    }
}
unsafe fn win_get_var(h: &Host, id: i32, n: String, a: *mut Arena, e: *mut Error) -> Object {
    unsafe { get_var::<false>(h, id, n, a, e) }
}
unsafe fn win_set_var(h: &Host, id: i32, n: String, v: Object, e: *mut Error) {
    unsafe { set_var::<false, false>(h, id, n, v, e) }
}
unsafe fn win_del_var(h: &Host, id: i32, n: String, e: *mut Error) {
    unsafe { set_var::<false, true>(h, id, n, helpers::nil(), e) }
}
unsafe fn get_position(h: &Host, id: i32, a: *mut Arena, e: *mut Error) -> Array {
    unsafe {
        let p = win(h, id, e);
        if p.is_null() {
            helpers::empty_array()
        } else {
            pair(
                h,
                a,
                read::<i32>(p, (*h.windows).win_row) as i64,
                read::<i32>(p, (*h.windows).win_col) as i64,
            )
        }
    }
}
unsafe fn get_tabpage(h: &Host, id: i32, e: *mut Error) -> i32 {
    unsafe {
        let p = win(h, id, e);
        if p.is_null() {
            0
        } else {
            read(
                window::reovim_win_find_tabpage(p, h.windows),
                (*h.windows).tab_handle,
            )
        }
    }
}
unsafe fn get_number(h: &Host, id: i32, e: *mut Error) -> i64 {
    unsafe {
        let p = win(h, id, e);
        if p.is_null() {
            return 0;
        }
        let mut t = 0;
        let mut n = 0;
        window::reovim_win_get_tabwin(read(p, (*h.windows).win_handle), &mut t, &mut n, h.windows);
        n as i64
    }
}
unsafe fn valid<const TAB: bool>(h: &Host, id: i32) -> bool {
    unsafe {
        let mut e = Error {
            kind: -1,
            message: ptr::null_mut(),
        };
        let p = if TAB {
            tab(h, id, &mut e)
        } else {
            win(h, id, &mut e)
        };
        helpers::reovim_api_api_clear_error(h.helpers, &mut e);
        !p.is_null()
    }
}
unsafe fn is_valid(h: &Host, id: i32) -> bool {
    unsafe { valid::<false>(h, id) }
}
unsafe fn hide(h: &Host, id: i32, e: *mut Error) {
    unsafe {
        let p = win(h, id, e);
        if p.is_null() || !window::reovim_can_close_in_cmdwin(p, e.cast(), h.windows) {
            return;
        }
        let w = &*h.windows;
        let t = window::reovim_win_find_tabpage(p, h.windows);
        let mut saved = mem::zeroed();
        helpers::reovim_api_try_enter(h.helpers, &mut saved);
        if (w.aucmd)(p) {
            let editing = &*h.editing;
            ((*(*editing.normal).filename).error)((editing.error_text)(3));
        } else if t == *w.current_tab {
            window::reovim_win_close(p, false, false, h.windows);
        } else {
            window::reovim_win_close_othertab(p, 0, t, false, h.windows);
        }
        helpers::reovim_api_try_leave(h.helpers, &saved, e);
    }
}
unsafe fn close(h: &Host, id: i32, force: bool, e: *mut Error) {
    unsafe {
        let p = win(h, id, e);
        if p.is_null() || !window::reovim_can_close_in_cmdwin(p, e.cast(), h.windows) {
            return;
        }
        let t = window::reovim_win_find_tabpage(p, h.windows);
        let mut saved = mem::zeroed();
        helpers::reovim_api_try_enter(h.helpers, &mut saved);
        editing::reovim_ex_window_close(
            i32::from(force),
            p,
            if t == *(*h.windows).current_tab {
                ptr::null_mut()
            } else {
                t
            },
            h.editing,
        );
        helpers::reovim_api_try_leave(h.helpers, &saved, e);
    }
}
unsafe fn call(h: &Host, id: i32, fun: i32, e: *mut Error, scratch: *mut c_void) -> Object {
    unsafe {
        let p = win(h, id, e);
        if p.is_null() {
            return helpers::nil();
        }
        let t = window::reovim_win_find_tabpage(p, h.windows);
        let mut saved = mem::zeroed();
        helpers::reovim_api_try_enter(h.helpers, &mut saved);
        let mut result = helpers::nil();
        if window::reovim_win_execute_before(scratch, p, t, h.windows) {
            result = executor::reovim_lua_call_ref(
                fun,
                ptr::null(),
                helpers::empty_array(),
                2,
                ptr::null_mut(),
                e,
                h.lua,
            );
        }
        window::reovim_win_execute_after(scratch, h.windows);
        helpers::reovim_api_try_leave(h.helpers, &saved, e);
        result
    }
}
unsafe fn set_hl_ns(h: &Host, id: i32, ns: i64, e: *mut Error) {
    unsafe {
        let p = win(h, id, e);
        if p.is_null() {
            return;
        }
        if ns < -1 {
            helpers::reovim_api_api_err_invalid(
                h.helpers,
                e,
                c"namespace".as_ptr().cast(),
                c"".as_ptr().cast(),
                0,
                false,
            );
            return;
        }
        *field::<i32>(p, (*h.windows).win_ns_hl) = ns as i32;
        *field::<i32>(p, h.hl_needs_update) = 1;
        screen::reovim_redraw_later(p, h.redraw_invalid, h.screen);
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
unsafe fn text_height(
    h: &Host,
    id: i32,
    opts: *const HeightOptions,
    a: *mut Arena,
    e: *mut Error,
) -> Dict {
    unsafe {
        let mut r = helpers::reovim_api_arena_dict(h.helpers, a, 4);
        let p = win(h, id, e);
        if p.is_null() {
            return r;
        }
        let w = &*h.windows;
        let b = read(p, w.win_buffer);
        let count = read::<i32>(b, w.buf_lines);
        let o = &*opts;
        let has = |i: usize| o.present & h.height_bits[i] != 0;
        let mut start = 1;
        let mut end = count;
        let mut sc = -1;
        let mut ec = -1;
        let mut oob = false;
        if has(0) {
            start = helpers::reovim_api_normalize_index(h.helpers, b, o.start_row, false, &mut oob)
                as i32;
        }
        if has(1) {
            end = helpers::reovim_api_normalize_index(h.helpers, b, o.end_row, false, &mut oob)
                as i32;
        }
        if oob {
            invalid(h, e, b"Line index out of bounds");
            return r;
        }
        if start > end {
            invalid(h, e, b"'start_row' is higher than 'end_row'");
            return r;
        }
        if has(2) {
            if !has(0) {
                invalid(h, e, b"'start_vcol' specified without 'start_row'");
                return r;
            }
            sc = o.start_vcol;
            if sc < 0 || sc > (*h.helpers).max_column {
                range(h, e, c"start_vcol");
                return r;
            }
        }
        if has(3) {
            if !has(1) {
                invalid(h, e, b"'end_vcol' specified without 'end_row'");
                return r;
            }
            ec = o.end_vcol;
            if ec < 0 || ec > (*h.helpers).max_column {
                range(h, e, c"end_vcol");
                return r;
            }
        }
        let max = if has(4) {
            if o.max_height <= 0 {
                range(h, e, c"max_height");
                return r;
            }
            o.max_height
        } else {
            i64::MAX
        };
        if start == end && sc >= 0 && ec >= 0 && sc > ec {
            invalid(h, e, b"'start_vcol' is higher than 'end_vcol'");
            return r;
        }
        let text = (*(*w.mouse).viewport).text;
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
        if t == *h.current_tab {
            *h.first_win
        } else {
            read(t, h.tab_first)
        }
    }
}
unsafe fn list_wins(h: &Host, id: i32, a: *mut Arena, e: *mut Error) -> Array {
    unsafe {
        let t = tab(h, id, e);
        if t.is_null() || !window::reovim_valid_tabpage(t, h.windows) {
            return helpers::empty_array();
        }
        let w = &*h.windows;
        let mut p = first(w, t);
        let mut n = 0;
        while !p.is_null() {
            n += 1;
            p = read(p, w.win_next)
        }
        let mut r = helpers::reovim_api_arena_array(h.helpers, a, n);
        p = first(w, t);
        while !p.is_null() {
            r.items.add(r.size).write(Object {
                kind: WINDOW_KIND,
                data: ApiData {
                    integer: read::<i32>(p, w.win_handle) as i64,
                },
            });
            r.size += 1;
            p = read(p, w.win_next)
        }
        r
    }
}
unsafe fn tab_get_var(h: &Host, id: i32, n: String, a: *mut Arena, e: *mut Error) -> Object {
    unsafe { get_var::<true>(h, id, n, a, e) }
}
unsafe fn tab_set_var(h: &Host, id: i32, n: String, v: Object, e: *mut Error) {
    unsafe { set_var::<true, false>(h, id, n, v, e) }
}
unsafe fn tab_del_var(h: &Host, id: i32, n: String, e: *mut Error) {
    unsafe { set_var::<true, true>(h, id, n, helpers::nil(), e) }
}
unsafe fn tab_get_win(h: &Host, id: i32, e: *mut Error) -> i32 {
    unsafe {
        let t = tab(h, id, e);
        if t.is_null() || !window::reovim_valid_tabpage(t, h.windows) {
            return 0;
        }
        let w = &*h.windows;
        if t == *w.current_tab {
            return read(*w.current_win, w.win_handle);
        }
        let current = read::<*mut c_void>(t, w.tab_current);
        let mut p = first(w, t);
        while !p.is_null() {
            if p == current {
                return read(p, w.win_handle);
            }
            p = read(p, w.win_next)
        }
        abort()
    }
}
unsafe extern "C" {
    fn abort() -> !;
    static reovim_window_host: u8;
    static reovim_lua_runtime_host: u8;
    static reovim_screen_host: u8;
    static reovim_editing_host: u8;
    static e_cmdwin: u8;
}
unsafe fn tab_set_win(h: &Host, id: i32, wid: i32, e: *mut Error) {
    unsafe {
        let t = tab(h, id, e);
        if t.is_null() {
            return;
        }
        let p = win(h, wid, e);
        if p.is_null() {
            return;
        }
        let w = &*h.windows;
        if !window::reovim_tabpage_win_valid(t, p, h.windows) {
            let message = format!(
                "Window does not belong to tabpage {}",
                read::<i32>(t, w.tab_handle)
            );
            error(h, e, message.as_bytes());
            return;
        }
        if t == *w.current_tab {
            let mut saved = mem::zeroed();
            helpers::reovim_api_try_enter(h.helpers, &mut saved);
            window::reovim_win_goto(p, h.windows);
            helpers::reovim_api_try_leave(h.helpers, &saved, e);
        } else if read::<*mut c_void>(t, w.tab_current) != p {
            *field::<*mut c_void>(t, w.tab_prev) = read(t, w.tab_current);
            *field::<*mut c_void>(t, w.tab_current) = p;
        }
    }
}
unsafe fn tab_number(h: &Host, id: i32, e: *mut Error) -> i64 {
    unsafe {
        let t = tab(h, id, e);
        if t.is_null() {
            0
        } else {
            window::reovim_tabpage_index(t, h.windows) as i64
        }
    }
}
unsafe fn tab_valid(h: &Host, id: i32) -> bool {
    unsafe { valid::<true>(h, id) }
}
unsafe fn open_tab(h: &Host, bid: i32, enter: bool, opts: *const TabOptions, e: *mut Error) -> i32 {
    unsafe {
        let b = helpers::reovim_api_find_buffer_by_handle(h.helpers, bid, e);
        if b.is_null() {
            return 0;
        }
        let w = &*h.windows;
        if (*w.cmdwin_type != 0 && enter) || b == *w.cmdwin_buffer {
            error(h, e, helpers::bytes(h.cmdwin_error));
            return 0;
        }
        let after = if (*opts).present & h.after_bit != 0 {
            (*opts).after as i32
        } else {
            -1
        };
        let mut p = ptr::null_mut();
        let mut saved = mem::zeroed();
        helpers::reovim_api_try_enter(h.helpers, &mut saved);
        let t = window::reovim_win_new_tabpage(
            after.wrapping_add(1),
            ptr::null(),
            enter,
            &mut p,
            h.windows,
        );
        helpers::reovim_api_try_leave(h.helpers, &saved, e);
        if t.is_null() {
            if (*e).kind == -1 {
                error(h, e, b"Failed to create new tabpage")
            }
            return 0;
        }
        if !window::reovim_valid_tabpage(t, h.windows) {
            helpers::reovim_api_api_clear_error(h.helpers, e);
            error(h, e, b"Tabpage was closed immediately");
            return 0;
        }
        if window::reovim_tabpage_win_valid(t, p, h.windows)
            && read::<*mut c_void>(p, w.win_buffer) != b
        {
            let block = *w.current_win != p;
            if block {
                *w.buffer_no_enter += 1;
                *w.buffer_no_leave += 1
            }
            window::reovim_win_set_buf(p, b, e.cast(), h.windows);
            if block {
                *w.buffer_no_enter -= 1;
                *w.buffer_no_leave -= 1
            }
            if !window::reovim_valid_tabpage(t, h.windows) {
                helpers::reovim_api_api_clear_error(h.helpers, e);
                error(h, e, b"Tabpage was closed immediately");
                return 0;
            }
        }
        read(t, w.tab_handle)
    }
}
#[inline]
fn tabpage_host() -> Host {
    Host {
        helpers: &raw const helpers::reovim_api_helpers_host,
        windows: &raw const window::reovim_window_host,
        lua: ptr::null(),
        screen: ptr::null(),
        editing: ptr::null(),
        hl_needs_update: 0,
        height_bits: [0; 5],
        // `Dict(tabpage_config)` has a single optional key `after` (1-based optidx 1).
        after_bit: 1u64 << 1,
        redraw_valid: 0,
        redraw_invalid: 0,
        cmdwin_error: &raw const super::incoming::e_cmdwin,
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
            let h = tabpage_host();
            unsafe { $kernel(&h, $($arg),*) }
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

/// # Safety
/// `out` holds capacity entries and is null only at zero capacity.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_api_window_layout(out: *mut usize, capacity: usize) -> usize {
    let values = [
        WINDOW_KIND as usize,
        mem::size_of::<i32>(),
        mem::size_of::<bool>(),
        mem::size_of::<HeightOptions>(),
        mem::align_of::<HeightOptions>(),
        mem::offset_of!(HeightOptions, present),
        mem::offset_of!(HeightOptions, start_row),
        mem::offset_of!(HeightOptions, end_row),
        mem::offset_of!(HeightOptions, start_vcol),
        mem::offset_of!(HeightOptions, end_vcol),
        mem::offset_of!(HeightOptions, max_height),
        mem::size_of::<TabOptions>(),
        mem::align_of::<TabOptions>(),
        mem::offset_of!(TabOptions, present),
        mem::offset_of!(TabOptions, after),
        mem::size_of::<Host>(),
        mem::align_of::<Host>(),
        mem::offset_of!(Host, helpers),
        mem::offset_of!(Host, windows),
        mem::offset_of!(Host, lua),
        mem::offset_of!(Host, screen),
        mem::offset_of!(Host, editing),
        mem::offset_of!(Host, hl_needs_update),
        mem::offset_of!(Host, height_bits),
        mem::offset_of!(Host, after_bit),
        mem::offset_of!(Host, redraw_valid),
        mem::offset_of!(Host, redraw_invalid),
        mem::offset_of!(Host, cmdwin_error),
        mem::size_of::<window::SwitchWin>(),
        mem::align_of::<window::SwitchWin>(),
        mem::size_of::<window::ApiError>(),
        mem::align_of::<window::ApiError>(),
    ];
    if capacity >= values.len() {
        unsafe {
            ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
}

// Retired `api/window.c`: the host table and the C entry points now live here.
// SAFETY: the table is immutable; its pointers name process-lifetime Native objects.
unsafe impl Sync for Host {}
/// `reovim_api_window_host` from the retired `api/window.c`; every scalar is the
/// value of the original C initializer (checked by `tests/api_retired_buffer_verify.py`).
#[unsafe(no_mangle)]
#[allow(non_upper_case_globals)]
pub static reovim_api_window_host: Host = Host {
    helpers: (&raw const crate::api::helpers::reovim_api_helpers_host).cast(),
    windows: (&raw const reovim_window_host).cast(),
    lua: (&raw const reovim_lua_runtime_host).cast(),
    screen: (&raw const reovim_screen_host).cast(),
    editing: (&raw const reovim_editing_host).cast(),
    hl_needs_update: 100,
    height_bits: [1 << 3, 1 << 1, 1 << 5, 1 << 2, 1 << 4],
    after_bit: 1 << 1,
    redraw_valid: 10,
    redraw_invalid: 40,
    cmdwin_error: &raw const e_cmdwin,
};
/// Stack scratch with the `sizeof`/`_Alignof` of `win_execute_T` (4160/8).
#[repr(C, align(8))]
pub(crate) struct WinExecute(mem::MaybeUninit<[u8; 4160]>);
macro_rules! entry {($c:literal,$name:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
 /// # Safety
 /// Retains the C entry point of the retired `api/window.c`.
 #[unsafe(export_name = $c)] pub unsafe extern "C-unwind" fn $name($($arg:$ty),*)->$ret{unsafe{$kernel(&crate::api::window::reovim_api_window_host,$($arg),*)}}
}}
entry!("nvim_win_get_buf",entry_nvim_win_get_buf,get_buf,(id:i32,e:*mut Error)->i32);
entry!("nvim_win_set_buf",entry_nvim_win_set_buf,set_buf,(id:i32,bid:i32,e:*mut Error)->());
entry!("nvim_win_get_cursor",entry_nvim_win_get_cursor,get_cursor,(id:i32,a:*mut Arena,e:*mut Error)->Array);
entry!("nvim_win_set_cursor",entry_nvim_win_set_cursor,set_cursor,(id:i32,pos:Array,e:*mut Error)->());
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
entry!("nvim_win_set_hl_ns",entry_nvim_win_set_hl_ns,set_hl_ns,(id:i32,ns:i64,e:*mut Error)->());
entry!("nvim_win_text_height",entry_nvim_win_text_height,text_height,(id:i32,opts:*const HeightOptions,a:*mut Arena,e:*mut Error)->Dict);
/// # Safety
/// Retains the C entry point of the retired `api/window.c` (stack `win_execute_T` scratch).
#[unsafe(export_name = "nvim_win_call")]
pub unsafe extern "C-unwind" fn entry_nvim_win_call(id: i32, fun: i32, e: *mut Error) -> Object {
    let mut scratch = WinExecute(mem::MaybeUninit::uninit());
    unsafe {
        call(
            &crate::api::window::reovim_api_window_host,
            id,
            fun,
            e,
            (&raw mut scratch).cast(),
        )
    }
}
