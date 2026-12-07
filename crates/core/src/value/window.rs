//! Window and tab queries traverse borrowed editor objects inside Rust.
use super::*;
use core::ffi::CStr;
pub(crate) const WIN_CURSOR: usize = 136;
#[repr(C)]
pub struct BufferRef {
    pub buffer: *mut c_void,
    pub number: i32,
    pub free_count: i32,
}
#[repr(C)]
pub struct ApiError {
    kind: i32,
    message: *mut u8,
}
macro_rules! export {
    ($symbol:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Borrowed editor objects and value arguments satisfy the pinned C contract.
        #[allow(non_snake_case)]
        pub unsafe extern "C" fn $symbol($($arg: $ty),*) -> $ret {
            // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
            unsafe { $kernel($($arg),*) }
        }
    };
    (internal $helper:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Borrowed editor objects and value arguments satisfy the pinned C contract.
        pub unsafe fn $helper($($arg: $ty),*) -> $ret {
            // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
            unsafe { $kernel($($arg),*) }
        }
    };
    (entry $c_name:literal, $entry:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains Neovim's C window entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret {
            // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
            unsafe { $kernel($($arg),*) }
        }
    };
    (entry $c_name:literal, $entry:ident, $helper:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Borrowed editor objects and value arguments satisfy the pinned C contract.
        #[allow(clippy::too_many_arguments)]
        pub unsafe fn $helper($($arg: $ty),*) -> $ret {
            // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
            unsafe { $kernel($($arg),*) }
        }
        /// # Safety
        /// Retains Neovim's C window entry point contract.
        #[allow(clippy::too_many_arguments)]
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret {
            // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
            unsafe { $kernel($($arg),*) }
        }
    };
    (entry_custom $c_name:literal, $entry:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:block) => {
        /// # Safety
        /// Retains Neovim's C window entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret {
            // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
            unsafe { $body }
        }
    };
}
use crate::options::field;
use crate::options::load;
unsafe fn number(v: *mut Value) -> i64 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let mut error = false;
        reovim_tv_get_number_chk(v, &mut error)
    }
}
unsafe fn checked(v: *mut Value) -> i64 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe { reovim_tv_get_number_chk(v, ptr::null_mut()) }
}
use reovim_base::typed_refs::{TabpageRef, WindowRef};

fn is_window_numbered(is_current: bool, hidden: bool, focusable: bool) -> bool {
    is_current || (!hidden && focusable)
}

/// Pure Safe Rust lookup of the first window in `tp` (using `firstwin` when `tp == curtab`).
#[inline]
fn first_win_live<'a>(
    tp: reovim_base::typed_refs::LiveTabpage<'a>,
) -> Option<reovim_base::typed_refs::LiveWindow<'a>> {
    if host::curtab_live() == Some(tp) {
        host::firstwin_live()
    } else {
        tp.first_win()
    }
}

fn first_win_live_mut<'a>(
    tp: &'a mut reovim_base::typed_refs::LiveTabpageMut<'_>,
) -> Option<reovim_base::typed_refs::LiveWindowMut<'a>> {
    if Some(tp.as_ref()) == host::curtab_live() {
        host::firstwin_live_mut()
    } else {
        tp.first_win_mut()
    }
}

unsafe fn first(tp: *mut c_void) -> *mut c_void {
    let Some(tab) = TabpageRef::from_raw(tp) else {
        return ptr::null_mut();
    };
    // SAFETY: `tab` is non-null and caller guarantees it points to a live `tabpage_T`.
    unsafe { first_win_live(tab.as_live()).map_or(ptr::null_mut(), |w| w.as_ptr()) }
}

/// Pure Safe Rust check whether `wp` has a window number in `tp`.
fn win_has_winnr_live(
    wp: reovim_base::typed_refs::LiveWindow<'_>,
    tp: reovim_base::typed_refs::LiveTabpage<'_>,
) -> bool {
    use reovim_base::typed_refs::win;
    let current = if host::curtab_live() == Some(tp) {
        host::curwin_live()
    } else {
        tp.current_win()
    };
    let is_current = Some(wp) == current;
    let hidden = !is_current && wp.read(win::HIDE);
    let focusable = !is_current && !hidden && wp.read(win::FOCUSABLE);
    is_window_numbered(is_current, hidden, focusable)
}

unsafe fn win_has_winnr(wp: *mut c_void, tp: *mut c_void) -> bool {
    let (Some(win), Some(tab)) = (WindowRef::from_raw(wp), TabpageRef::from_raw(tp)) else {
        return false;
    };
    // SAFETY: `win` and `tab` are non-null live editor structs on the main thread.
    unsafe { win_has_winnr_live(win.as_live(), tab.as_live()) }
}
export!(reovim_win_has_winnr,win_has_winnr,(wp:*mut c_void,tp:*mut c_void)->bool);
unsafe fn win_getid(args: *mut Value) -> i32 {
    // SAFETY: Caller passes valid `typval_T` argument array on the main thread.
    unsafe {
        if (*args).kind == UNKNOWN {
            return host::curwin_live().map_or(0, |w| w.handle());
        }
        let mut n = number(args) as i32;
        if n <= 0 {
            return 0;
        }
        let tab = if (*args.add(1)).kind != UNKNOWN {
            let mut tabnr = number(args.add(1)) as i32;
            let mut tp = host::firsttab_live();
            while let Some(cur) = tp {
                tabnr -= 1;
                if tabnr == 0 {
                    break;
                }
                tp = cur.next();
            }
            let Some(found) = tp else {
                return -1;
            };
            found
        } else {
            let Some(cur) = host::curtab_live() else {
                return 0;
            };
            cur
        };
        let mut cur = first_win_live(tab);
        while let Some(win) = cur {
            n -= i32::from(win_has_winnr_live(win, tab));
            if n == 0 {
                return win.handle();
            }
            cur = win.next();
        }
        0
    }
}
export!(reovim_win_getid,win_getid,(args:*mut Value)->i32);

/// Pure Safe Rust lookup of `(WindowRef, TabpageRef)` by window handle `id`.
fn win_id_to_refs(id: i32) -> Option<(WindowRef, TabpageRef)> {
    let mut tab_cur = host::firsttab_live();
    while let Some(tab) = tab_cur {
        let mut win_cur = first_win_live(tab);
        while let Some(win) = win_cur {
            if win.handle() == id {
                return Some((win.raw(), tab.raw()));
            }
            win_cur = win.next();
        }
        tab_cur = tab.next();
    }
    None
}
unsafe fn win_id2wp_tp(id: i32, tpp: *mut *mut c_void) -> *mut c_void {
    let Some((win, tab)) = win_id_to_refs(id) else {
        return ptr::null_mut();
    };
    if !tpp.is_null() {
        // SAFETY: Caller guarantees non-null `tpp` is writable.
        unsafe {
            *tpp = tab.as_ptr();
        }
    }
    win.as_ptr()
}
export!(reovim_win_id2wp_tp,win_id2wp_tp,(id:i32,tpp:*mut *mut c_void)->*mut c_void);
fn win_id2wp(id: i32) -> *mut c_void {
    win_id_to_refs(id).map_or(ptr::null_mut(), |(win, _)| win.as_ptr())
}
pub fn reovim_win_id2wp(id: i32) -> *mut c_void {
    win_id2wp(id)
}
unsafe fn win_id2win(args: *mut Value) -> i32 {
    // SAFETY: Caller passes a valid `typval_T` argument on the main thread.
    unsafe {
        let id = number(args) as i32;
        let mut n = 1;
        let Some(tab) = host::curtab_live() else {
            return 0;
        };
        let mut cur = first_win_live(tab);
        while let Some(win) = cur {
            let visible = win_has_winnr_live(win, tab);
            if win.handle() == id {
                return if visible { n } else { 0 };
            }
            n += i32::from(visible);
            cur = win.next();
        }
        0
    }
}
export!(reovim_win_id2win,win_id2win,(args:*mut Value)->i32);
unsafe fn win_id2tabwin(args: *mut Value, ret: *mut Value) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let id = number(args) as i32;
        let (tab, win) = win_get_tabwin_live(id);
        let l = reovim_tv_list_alloc_ret(ret, 2);
        reovim_tv_list_append_number(l, i64::from(tab));
        reovim_tv_list_append_number(l, i64::from(win));
    }
}
export!(reovim_win_id2tabwin,win_id2tabwin,(args:*mut Value,ret:*mut Value)->());
unsafe fn win_findbuf(args: *mut Value, list: *mut List) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let n = number(args) as i32;
        let mut tp_cur = host::firsttab_live();
        while let Some(tp) = tp_cur {
            let mut wp_cur = first_win_live(tp);
            while let Some(wp) = wp_cur {
                if wp.buffer().is_some_and(|b| b.number() == n) {
                    reovim_tv_list_append_number(list, i64::from(wp.handle()));
                }
                wp_cur = wp.next();
            }
            tp_cur = tp.next();
        }
    }
}
export!(reovim_win_findbuf,win_findbuf,(args:*mut Value,list:*mut List)->());
unsafe fn find_win_by_nr(arg: *mut Value, mut tp: *mut c_void) -> *mut c_void {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let mut nr = checked(arg) as i32;
        if nr < 0 {
            return ptr::null_mut();
        }
        if nr == 0 {
            return *host::current_win();
        }
        if tp.is_null() {
            tp = *host::current_tab()
        }
        let mut wp = first(tp);
        while !wp.is_null() {
            if nr >= 1000 {
                if load::<i32>(wp, crate::value::window::WIN_HANDLE) == nr {
                    return wp;
                }
            } else {
                nr -= 1;
                if nr <= 0 {
                    return wp;
                }
            }
            wp = load(wp, crate::value::window::WIN_NEXT)
        }
        ptr::null_mut()
    }
}
export!(reovim_find_win_by_nr,find_win_by_nr,(arg:*mut Value,tp:*mut c_void)->*mut c_void);
unsafe fn find_win_by_nr_or_id(arg: *mut Value) -> *mut c_void {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        if checked(arg) as i32 >= 1000 {
            win_id2wp(number(arg) as i32)
        } else {
            find_win_by_nr(arg, ptr::null_mut())
        }
    }
}
export!(reovim_find_win_by_nr_or_id,find_win_by_nr_or_id,(arg:*mut Value)->*mut c_void);
unsafe fn find_tabwin(w: *mut Value, t: *mut Value) -> *mut c_void {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        if (*w).kind == UNKNOWN {
            return *host::current_win();
        }
        let tp = if (*t).kind == UNKNOWN {
            *host::current_tab()
        } else {
            let n = number(t) as i32;
            if n < 0 {
                ptr::null_mut()
            } else {
                find_tabpage(n)
            }
        };
        if tp.is_null() {
            ptr::null_mut()
        } else {
            find_win_by_nr(w, tp)
        }
    }
}
export!(reovim_find_tabwin,find_tabwin,(w:*mut Value,t:*mut Value)->*mut c_void);
unsafe fn get_framelayout(fr: *mut c_void, l: *mut List, outer: bool) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        if fr.is_null() {
            return;
        }
        let target = if outer {
            l
        } else {
            let inner = reovim_tv_list_alloc(2);
            reovim_tv_list_append_list(l, inner);
            inner
        };
        let layout = load::<u8>(fr, crate::value::window::FRAME_LAYOUT);
        if layout == 0 {
            let wp = load::<*mut c_void>(fr, crate::value::window::FRAME_WIN);
            if !wp.is_null() {
                reovim_tv_list_append_string(target, c"leaf".as_ptr().cast(), 4);
                reovim_tv_list_append_number(
                    target,
                    i64::from(load::<i32>(wp, crate::value::window::WIN_HANDLE)),
                );
            }
        } else {
            let label = if i32::from(layout) == FRAME_ROW {
                c"row"
            } else {
                c"col"
            };
            reovim_tv_list_append_string(target, label.as_ptr().cast(), 3);
            let children = reovim_tv_list_alloc(-1);
            reovim_tv_list_append_list(target, children);
            let mut child = load::<*mut c_void>(fr, crate::value::window::FRAME_CHILD);
            while !child.is_null() {
                get_framelayout(child, children, false);
                child = load(child, crate::value::window::FRAME_NEXT)
            }
        }
    }
}
export!(reovim_get_framelayout,get_framelayout,(fr:*mut c_void,l:*mut List,outer:bool)->());
#[cfg(unix)]
use crate::ffi::libc_ext::{getgid, getuid};
use crate::ffi::libc_ext::{qsort, strtol};
pub(super) use crate::startup::globals_retired::need_diff_redraw;
pub const BUFFER_FULL_NAME: usize = 160;
unsafe fn get_winnr(tp: *mut c_void, arg: *mut Value) -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let mut nr = 1;
        let mut twin = if tp == *host::current_tab() {
            *host::current_win()
        } else {
            load(tp, crate::value::window::TAB_CURRENT)
        };
        if (*arg).kind != UNKNOWN {
            let mut buffer = [0u8; 65];
            let text =
                crate::value::typval_retired::reovim_value_string(arg, buffer.as_mut_ptr(), true);
            if text.is_null() {
                nr = 0
            } else {
                let s = CStr::from_ptr(text.cast()).to_bytes();
                if s == b"$" {
                    twin = if tp == *host::current_tab() {
                        *host::last_win()
                    } else {
                        load(tp, TAB_LAST)
                    }
                } else if s == b"#" {
                    twin = if tp == *host::current_tab() {
                        *host::prev_win()
                    } else {
                        load(tp, crate::value::window::TAB_PREV)
                    };
                    if twin.is_null() {
                        nr = 0
                    }
                } else {
                    let mut end = ptr::null_mut();
                    let count = (strtol(text, &mut end, 10) as i32).max(1);
                    let tail = CStr::from_ptr(end.cast()).to_bytes();
                    match tail {
                        b"j" => {
                            twin = crate::value::window::frame::reovim_win_vert_neighbor(
                                tp, twin, false, count,
                            )
                        }
                        b"k" => {
                            twin = crate::value::window::frame::reovim_win_vert_neighbor(
                                tp, twin, true, count,
                            )
                        }
                        b"h" => {
                            twin = crate::value::window::frame::reovim_win_horz_neighbor(
                                tp, twin, true, count,
                            )
                        }
                        b"l" => {
                            twin = crate::value::window::frame::reovim_win_horz_neighbor(
                                tp, twin, false, count,
                            )
                        }
                        _ => {
                            host::error(
                                0,
                                if text.is_null() {
                                    ""
                                } else {
                                    CStr::from_ptr(text.cast()).to_str().unwrap_or("")
                                },
                            );
                            nr = 0
                        }
                    }
                }
            }
        } else if !win_has_winnr(twin, tp) {
            nr = 0
        }
        if nr <= 0 {
            return 0;
        }
        nr = 0;
        let mut wp = first(tp);
        while !wp.is_null() {
            nr += i32::from(win_has_winnr(wp, tp));
            if wp == twin {
                return nr;
            }
            wp = load(wp, crate::value::window::WIN_NEXT)
        }
        0
    }
}
export!(reovim_get_winnr,get_winnr,(tp:*mut c_void,arg:*mut Value)->i32);
unsafe fn dict_nr(d: *mut Dict, key: &CStr, value: i64) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        reovim_tv_dict_add_nr(d, key.as_ptr().cast(), key.to_bytes().len(), value);
    }
}
unsafe fn get_win_info(wp: *mut c_void, tab: i16, win: i16) -> *mut Dict {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let d = reovim_tv_dict_alloc();
        crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_botline_win(wp);
        dict_nr(d, c"tabnr", i64::from(tab));
        dict_nr(d, c"winnr", i64::from(win));
        for (key, off, add) in [
            (c"winid", crate::value::window::WIN_HANDLE, 0),
            (c"height", crate::value::window::WIN_VIEW_HEIGHT, 0),
            (c"status_height", crate::value::window::WIN_STATUS_HEIGHT, 0),
            (c"winrow", crate::value::window::WIN_ROW, 1),
            (c"topline", crate::value::window::WIN_TOPLINE, 0),
            (c"botline", crate::value::window::WIN_BOTLINE, -1),
            (c"leftcol", crate::value::window::WIN_LEFTCOL, 0),
            (c"winbar", crate::value::window::WIN_BAR_HEIGHT, 0),
            (c"width", crate::value::window::WIN_VIEW_WIDTH, 0),
            (c"wincol", crate::value::window::WIN_COL, 1),
        ] {
            dict_nr(d, key, i64::from(load::<i32>(wp, off) + add));
        }
        let buf = load(wp, crate::value::window::WIN_BUFFER);
        let quick = host::buffer_type(buf, false);
        dict_nr(
            d,
            c"bufnr",
            i64::from(load::<i32>(buf, crate::value::window::BUF_NUMBER)),
        );
        dict_nr(
            d,
            c"textoff",
            i64::from(crate::upcalls_l5_cursor::reovim_upcall_l5c_win_col_off(wp)),
        );
        dict_nr(d, c"terminal", i64::from(host::buffer_type(buf, true)));
        dict_nr(d, c"quickfix", i64::from(quick));
        dict_nr(
            d,
            c"loclist",
            i64::from(quick && !load::<*mut c_void>(wp, crate::value::window::WIN_LLIST).is_null()),
        );
        reovim_tv_dict_add_dict(
            d,
            c"variables".as_ptr().cast(),
            9,
            load(wp, crate::value::window::WIN_VARS),
        );
        d
    }
}
export!(reovim_get_win_info,get_win_info,(wp:*mut c_void,tab:i16,win:i16)->*mut Dict);
unsafe fn get_tabpage_info(tp: *mut c_void, index: i32) -> *mut Dict {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let d = reovim_tv_dict_alloc();
        dict_nr(d, c"tabnr", i64::from(index));
        let l = reovim_tv_list_alloc(-2);
        let mut wp = first(tp);
        while !wp.is_null() {
            reovim_tv_list_append_number(
                l,
                i64::from(load::<i32>(wp, crate::value::window::WIN_HANDLE)),
            );
            wp = load(wp, crate::value::window::WIN_NEXT)
        }
        reovim_tv_dict_add_list(d, c"windows".as_ptr().cast(), 7, l);
        reovim_tv_dict_add_dict(
            d,
            c"variables".as_ptr().cast(),
            9,
            load(tp, crate::value::window::TAB_VARS),
        );
        d
    }
}
export!(reovim_get_tabpage_info,get_tabpage_info,(tp:*mut c_void,index:i32)->*mut Dict);
unsafe fn f_gettabinfo(a: *mut Value, r: *mut Value, _d: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let list = reovim_tv_list_alloc_ret(r, if (*a).kind == UNKNOWN { 1 } else { -2 });
        let target = if (*a).kind == UNKNOWN {
            ptr::null_mut()
        } else {
            let t = find_tabpage(checked(a) as i32);
            if t.is_null() {
                return;
            }
            t
        };
        let mut tp = *host::first_tab();
        let mut nr = 0;
        while !tp.is_null() {
            nr += 1;
            if target.is_null() || target == tp {
                let d = get_tabpage_info(tp, nr);
                reovim_tv_list_append_dict(list, d);
                if !target.is_null() {
                    return;
                }
            }
            tp = load(tp, crate::value::window::TAB_NEXT)
        }
    }
}
export!(reovim_f_gettabinfo,f_gettabinfo,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_getwininfo(a: *mut Value, r: *mut Value, _d: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let list = reovim_tv_list_alloc_ret(r, -2);
        let target = if (*a).kind == UNKNOWN {
            None
        } else {
            Some(number(a) as i32)
        };
        let mut tp = *host::first_tab();
        let mut tab = 0i16;
        while !tp.is_null() {
            tab = tab.wrapping_add(1);
            let mut win = 0i16;
            let mut wp = first(tp);
            while !wp.is_null() {
                let visible = win_has_winnr(wp, tp);
                win = win.wrapping_add(i16::from(visible));
                if target.is_none_or(|id| load::<i32>(wp, crate::value::window::WIN_HANDLE) == id) {
                    let d = get_win_info(wp, tab, if visible { win } else { 0 });
                    reovim_tv_list_append_dict(list, d);
                    if target.is_some() {
                        return;
                    }
                }
                wp = load(wp, crate::value::window::WIN_NEXT)
            }
            tp = load(tp, crate::value::window::TAB_NEXT)
        }
    }
}
export!(reovim_f_getwininfo,f_getwininfo,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_tabpagenr(a: *mut Value, r: *mut Value, _d: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let n = if (*a).kind == UNKNOWN {
            tabpage_index(*host::current_tab())
        } else {
            let mut buffer = [0u8; 65];
            let text =
                crate::value::typval_retired::reovim_value_string(a, buffer.as_mut_ptr(), true);
            if text.is_null() {
                0
            } else {
                match CStr::from_ptr(text.cast()).to_bytes() {
                    b"$" => tabpage_index(ptr::null_mut()) - 1,
                    b"#" => {
                        if frame::valid_tabpage(*LAST_TAB) {
                            tabpage_index(*LAST_TAB)
                        } else {
                            0
                        }
                    }
                    _ => {
                        host::error(
                            0,
                            if text.is_null() {
                                ""
                            } else {
                                CStr::from_ptr(text.cast()).to_str().unwrap_or("")
                            },
                        );
                        0
                    }
                }
            }
        };
        (*r).data.number = i64::from(n)
    }
}
export!(reovim_f_tabpagenr,f_tabpagenr,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_tabpagewinnr(a: *mut Value, r: *mut Value, _d: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let tp = find_tabpage(number(a) as i32);
        (*r).data.number = if tp.is_null() {
            0
        } else {
            i64::from(get_winnr(tp, a.add(1)))
        }
    }
}
export!(reovim_f_tabpagewinnr,f_tabpagewinnr,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_win_findbuf(a: *mut Value, r: *mut Value, _d: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let list = reovim_tv_list_alloc_ret(r, -2);
        win_findbuf(a, list)
    }
}
export!(reovim_f_win_findbuf,f_win_findbuf,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_win_getid(a: *mut Value, r: *mut Value, _d: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe { (*r).data.number = i64::from(win_getid(a)) }
}
export!(reovim_f_win_getid,f_win_getid,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_win_id2win(a: *mut Value, r: *mut Value, _d: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe { (*r).data.number = i64::from(win_id2win(a)) }
}
export!(reovim_f_win_id2win,f_win_id2win,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_win_id2tabwin(a: *mut Value, r: *mut Value, _d: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe { win_id2tabwin(a, r) }
}
export!(reovim_f_win_id2tabwin,f_win_id2tabwin,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_win_gotoid(a: *mut Value, r: *mut Value, _d: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let id = number(a) as i32;
        if load::<i32>(*host::current_win(), crate::value::window::WIN_HANDLE) == id {
            (*r).data.number = 1;
            return;
        }
        if host::locked() {
            return;
        }
        let mut tp = ptr::null_mut();
        let wp = win_id2wp_tp(id, &mut tp);
        if !wp.is_null() {
            if *host::visual_active()
                && load::<*mut c_void>(wp, crate::value::window::WIN_BUFFER) != *host::current_buf()
            {
                crate::value::window::eval_retired::end_visual_mode()
            }
            crate::value::window::frame::reovim_goto_tabpage_win(tp, wp);
            (*r).data.number = 1;
        }
    }
}
export!(reovim_f_win_gotoid,f_win_gotoid,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn drag(a: *mut Value, r: *mut Value, status: bool) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        (*r).data.number = 0;
        let wp = find_win_by_nr_or_id(a);
        if wp.is_null() || load::<bool>(wp, crate::value::window::WIN_FLOATING) {
            return;
        }
        if !tabpage_win_valid(*host::current_tab(), wp) {
            host::error(1, "");
            return;
        }
        let offset = number(a.add(1)) as i32;
        if status {
            frame::win_drag_status_line(wp, offset);
        } else {
            frame::win_drag_vsep_line(wp, offset);
        }
        (*r).data.number = 1;
    }
}
unsafe fn f_win_move_separator(a: *mut Value, r: *mut Value, _d: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe { drag(a, r, false) }
}
export!(reovim_f_win_move_separator,f_win_move_separator,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_win_move_statusline(a: *mut Value, r: *mut Value, _d: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe { drag(a, r, true) }
}
export!(reovim_f_win_move_statusline,f_win_move_statusline,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_win_screenpos(a: *mut Value, r: *mut Value, _d: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let list = reovim_tv_list_alloc_ret(r, 2);
        let wp = find_win_by_nr_or_id(a);
        for offset in [crate::value::window::WIN_ROW, crate::value::window::WIN_COL] {
            reovim_tv_list_append_number(
                list,
                if wp.is_null() {
                    0
                } else {
                    i64::from(load::<i32>(wp, offset) + 1)
                },
            );
        }
    }
}
export!(reovim_f_win_screenpos,f_win_screenpos,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_win_gettype(a: *mut Value, r: *mut Value, _d: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        (*r).kind = STRING;
        (*r).data.string = ptr::null_mut();
        let wp = if (*a).kind == UNKNOWN {
            *host::current_win()
        } else {
            find_win_by_nr_or_id(a)
        };
        let label = if wp.is_null() {
            Some(c"unknown")
        } else if crate::value::window::eval_retired::reovim_window_aucmd(wp) {
            Some(c"autocmd")
        } else if load::<i32>(wp, crate::value::window::WIN_PREVIEW) != 0 {
            Some(c"preview")
        } else if load::<bool>(wp, crate::value::window::WIN_FLOATING) {
            Some(c"popup")
        } else if wp == *host::command_win() {
            Some(c"command")
        } else if host::buffer_type(load(wp, crate::value::window::WIN_BUFFER), false) {
            Some(
                if load::<*mut c_void>(wp, crate::value::window::WIN_LLIST).is_null() {
                    c"quickfix"
                } else {
                    c"loclist"
                },
            )
        } else {
            None
        };
        if let Some(s) = label {
            (*r).data.string = duplicate(s.as_ptr().cast(), s.to_bytes().len())
        }
    }
}
export!(reovim_f_win_gettype,f_win_gettype,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn window_number(a: *mut Value, r: *mut Value, offset: usize, buffer: bool) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let wp = find_win_by_nr_or_id(a);
        (*r).data.number = if wp.is_null() {
            -1
        } else {
            let object = if buffer {
                load(wp, crate::value::window::WIN_BUFFER)
            } else {
                wp
            };
            i64::from(load::<i32>(object, offset))
        }
    }
}
unsafe fn f_winbufnr(a: *mut Value, r: *mut Value, _d: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe { window_number(a, r, crate::value::window::BUF_NUMBER, true) }
}
export!(reovim_f_winbufnr,f_winbufnr,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_winheight(a: *mut Value, r: *mut Value, _d: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe { window_number(a, r, crate::value::window::WIN_VIEW_HEIGHT, false) }
}
export!(reovim_f_winheight,f_winheight,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_winwidth(a: *mut Value, r: *mut Value, _d: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe { window_number(a, r, crate::value::window::WIN_VIEW_WIDTH, false) }
}
export!(reovim_f_winwidth,f_winwidth,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_wincol(_a: *mut Value, r: *mut Value, _d: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_cursor(*host::current_win());
        (*r).data.number =
            i64::from(load::<i32>(*host::current_win(), crate::value::window::WIN_WCOL) + 1)
    }
}
export!(reovim_f_wincol,f_wincol,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_winline(_a: *mut Value, r: *mut Value, _d: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_cursor(*host::current_win());
        (*r).data.number =
            i64::from(load::<i32>(*host::current_win(), crate::value::window::WIN_WROW) + 1)
    }
}
export!(reovim_f_winline,f_winline,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_winnr(a: *mut Value, r: *mut Value, _d: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe { (*r).data.number = i64::from(get_winnr(*host::current_tab(), a)) }
}
export!(reovim_f_winnr,f_winnr,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_winlayout(a: *mut Value, r: *mut Value, _d: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let l = reovim_tv_list_alloc_ret(r, 2);
        let tp = if (*a).kind == UNKNOWN {
            *host::current_tab()
        } else {
            find_tabpage(number(a) as i32)
        };
        if !tp.is_null() {
            get_framelayout(load(tp, crate::value::window::TAB_FRAME), l, true)
        }
    }
}
export!(reovim_f_winlayout,f_winlayout,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
fn append_window_number(text: &mut String, value: i32) {
    let mut digits = [0u8; 11];
    let mut start = digits.len();
    let mut number = value.unsigned_abs();
    loop {
        start -= 1;
        digits[start] = b'0' + (number % 10) as u8;
        number /= 10;
        if number == 0 {
            break;
        }
    }
    if value < 0 {
        start -= 1;
        digits[start] = b'-';
    }
    // Only ASCII digits and a possible minus sign were written.
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    text.push_str(unsafe { core::str::from_utf8_unchecked(&digits[start..]) });
}
unsafe fn f_winrestcmd(_a: *mut Value, r: *mut Value, _d: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let mut text = String::new();
        let mut n = 1;
        let mut wp = *host::first_win();
        while !wp.is_null() {
            if win_has_winnr(wp, *host::current_tab()) {
                append_window_number(&mut text, n);
                text.push_str("resize ");
                append_window_number(&mut text, load::<i32>(wp, crate::value::window::WIN_HEIGHT));
                text.push_str("|vert ");
                append_window_number(&mut text, n);
                text.push_str("resize ");
                append_window_number(&mut text, load::<i32>(wp, crate::value::window::WIN_WIDTH));
                text.push('|');
                n += 1;
            }
            wp = load(wp, crate::value::window::WIN_NEXT)
        }
        text.extend_from_within(..);
        (*r).kind = STRING;
        (*r).data.string = duplicate(text.as_ptr(), text.len());
    }
}
export!(reovim_f_winrestcmd,f_winrestcmd,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_winsaveview(_a: *mut Value, r: *mut Value, _d: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        reovim_tv_dict_alloc_ret(r);
        let d = (*r).data.dict;
        let p = load::<crate::value::mbyte::Position>(*host::current_win(), host::win_cursor());
        dict_nr(d, c"lnum", i64::from(p.line));
        dict_nr(d, c"col", i64::from(p.col));
        dict_nr(d, c"coladd", i64::from(p.extra));
        crate::upcalls_l5_cursor::reovim_upcall_l5c_update_curswant();
        for (key, o) in [
            (c"curswant", crate::value::window::WIN_CURSWANT),
            (c"topline", crate::value::window::WIN_TOPLINE),
            (c"topfill", crate::value::window::WIN_TOPFILL),
            (c"leftcol", crate::value::window::WIN_LEFTCOL),
            (c"skipcol", crate::value::window::WIN_SKIPCOL),
        ] {
            dict_nr(d, key, i64::from(load::<i32>(*host::current_win(), o)))
        }
    }
}
export!(reovim_f_winsaveview,f_winsaveview,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_winrestview(a: *mut Value, _r: *mut Value, _d: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        if host::check_dict(a, 0) == 0 {
            return;
        }
        let d = (*a).data.dict;
        let w = *host::current_win();
        for (key, o) in [
            (c"lnum", host::win_cursor()),
            (
                c"col",
                host::win_cursor() + core::mem::offset_of!(crate::value::mbyte::Position, col),
            ),
            (
                c"coladd",
                host::win_cursor() + core::mem::offset_of!(crate::value::mbyte::Position, extra),
            ),
            (c"curswant", crate::value::window::WIN_CURSWANT),
            (c"topline", crate::value::window::WIN_TOPLINE),
            (c"topfill", crate::value::window::WIN_TOPFILL),
            (c"leftcol", crate::value::window::WIN_LEFTCOL),
            (c"skipcol", crate::value::window::WIN_SKIPCOL),
        ] {
            let item = reovim_tv_dict_find(d, key.as_ptr().cast(), key.to_bytes().len() as isize);
            if !item.is_null() {
                let n = number(ptr::addr_of_mut!((*item).value)) as i32;
                if key == c"topline" {
                    crate::upcalls_l5_cursor::reovim_upcall_l5c_set_topline(w, n)
                } else {
                    *field::<i32>(w, o) = n;
                    if key == c"curswant" {
                        *field::<i32>(w, crate::value::window::WIN_SET_CURSWANT) = 0
                    }
                }
            }
        }
        crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor(*host::current_win());
        win_new_height(
            *host::current_win(),
            load(*host::current_win(), crate::value::window::WIN_HEIGHT),
        );
        win_new_width(
            *host::current_win(),
            load(*host::current_win(), crate::value::window::WIN_WIDTH),
        );
        crate::upcalls_l5_cursor::reovim_upcall_l5c_changed_window_setting(*host::current_win());
        let max = load::<i32>(*host::current_buf(), crate::value::window::BUF_LINES);
        let top = field::<i32>(*host::current_win(), crate::value::window::WIN_TOPLINE);
        if *top <= 0 {
            *top = 1
        }
        if *top > max {
            *top = max
        }
        crate::upcalls_l5_cursor::reovim_upcall_l5c_check_topfill(*host::current_win(), true);
    }
}
export!(reovim_f_winrestview,f_winrestview,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
// DEFAULT_MAXPATHL in the pinned editor; unusual larger host paths use heap storage.
#[repr(C)]
struct ExecuteContext {
    window: *mut c_void,
    position: crate::value::mbyte::Position,
    cwd: [u8; 4096],
    status: i32,
    acd: bool,
    short_name: *mut u8,
    switch: SwitchWin,
}
#[repr(C)]
pub struct SwitchWin {
    window: *mut c_void,
    tab: *mut c_void,
    same: bool,
    visual: bool,
}
unsafe fn switch_win_noblock(
    s: *mut SwitchWin,
    w: *mut c_void,
    t: *mut c_void,
    no_display: bool,
) -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        ptr::write_bytes(s, 0, 1);
        (*s).window = *host::current_win();
        if w == *host::current_win() {
            (*s).same = true
        } else {
            (*s).visual = *host::visual_active();
            *host::visual_active() = false
        }
        if !t.is_null() {
            (*s).tab = *host::current_tab();
            if no_display {
                unuse_tabpage(*host::current_tab());
                use_tabpage(t)
            } else {
                crate::value::window::frame::reovim_goto_tabpage_tp(t, false, false)
            }
        }
        if !tabpage_win_valid(*host::current_tab(), w) {
            return 0;
        }
        *host::current_win() = w;
        *host::current_buf() = load(w, crate::value::window::WIN_BUFFER);
        1
    }
}
export!(reovim_switch_win_noblock,switch_win_noblock,(s:*mut SwitchWin,w:*mut c_void,t:*mut c_void,no_display:bool)->i32);
unsafe fn switch_win(s: *mut SwitchWin, w: *mut c_void, t: *mut c_void, no_display: bool) -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        crate::value::window::eval_retired::reovim_window_block(true);
        switch_win_noblock(s, w, t, no_display)
    }
}
export!(reovim_switch_win,switch_win,(s:*mut SwitchWin,w:*mut c_void,t:*mut c_void,no_display:bool)->i32);
unsafe fn restore_win_noblock(s: *mut SwitchWin, no_display: bool) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        if !(*s).tab.is_null() && frame::valid_tabpage((*s).tab) {
            if no_display {
                let saved =
                    load::<*mut c_void>(*host::current_tab(), crate::value::window::TAB_CURRENT);
                unuse_tabpage(*host::current_tab());
                *field::<*mut c_void>(*host::current_tab(), crate::value::window::TAB_CURRENT) =
                    saved;
                use_tabpage((*s).tab)
            } else {
                crate::value::window::frame::reovim_goto_tabpage_tp((*s).tab, false, false)
            }
        }
        if !(*s).same {
            *host::visual_active() = (*s).visual
        }
        if tabpage_win_valid(*host::current_tab(), (*s).window) {
            *host::current_win() = (*s).window;
            *host::current_buf() = load(*host::current_win(), crate::value::window::WIN_BUFFER)
        }
    }
}
export!(reovim_restore_win_noblock,restore_win_noblock,(s:*mut SwitchWin,no_display:bool)->());
unsafe fn restore_win(s: *mut SwitchWin, no_display: bool) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        restore_win_noblock(s, no_display);
        crate::value::window::eval_retired::reovim_window_block(false)
    }
}
export!(reovim_restore_win,restore_win,(s:*mut SwitchWin,no_display:bool)->());
unsafe fn win_execute_before(args: *mut c_void, wp: *mut c_void, tp: *mut c_void) -> bool {
    use crate::value::mbyte::Position;
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        *field::<*mut c_void>(args, EXEC_WIN) = wp;
        *field::<Position>(args, EXEC_POS) = load(wp, host::win_cursor());
        *field::<i32>(args, EXEC_STATUS) = 0;
        *field::<bool>(args, EXEC_ACD) = false;
        *field::<*mut u8>(args, EXEC_SFNAME) = ptr::null_mut();
        let cwd = field::<u8>(args, EXEC_CWD);
        if *host::current_win() != wp
            && (!load::<*mut u8>(*host::current_win(), crate::value::window::WIN_LOCALDIR)
                .is_null()
                || !load::<*mut u8>(wp, crate::value::window::WIN_LOCALDIR).is_null()
                || (*host::current_tab() != tp
                    && (!load::<*mut u8>(
                        *host::current_tab(),
                        crate::value::window::TAB_LOCALDIR,
                    )
                    .is_null()
                        || !load::<*mut u8>(tp, crate::value::window::TAB_LOCALDIR).is_null()))
                || *host::acd() != 0)
        {
            *field::<i32>(args, EXEC_STATUS) = host::dirname(cwd, crate::value::window::PATH_SIZE);
        }
        if load::<i32>(args, EXEC_STATUS) == 1 && *host::acd() != 0 {
            let short = load::<*mut u8>(*host::current_buf(), crate::value::window::BUF_SFNAME);
            if !short.is_null()
                && load::<*mut u8>(*host::current_buf(), crate::value::window::BUF_FNAME) == short
            {
                *field::<*mut u8>(args, EXEC_SFNAME) =
                    duplicate(short, CStr::from_ptr(short.cast()).to_bytes().len());
            }
            host::autochdir();
            let mut autocwd = vec![0u8; crate::value::window::PATH_SIZE];
            if host::dirname(autocwd.as_mut_ptr(), crate::value::window::PATH_SIZE) == 1 {
                *field::<bool>(args, EXEC_ACD) =
                    CStr::from_ptr(cwd.cast()) == CStr::from_ptr(autocwd.as_ptr().cast());
            }
        }
        if switch_win_noblock(field(args, EXEC_SWITCH), wp, tp, true) == 1 {
            crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor(*host::current_win());
            true
        } else {
            false
        }
    }
}
export!(reovim_win_execute_before,win_execute_before,(args:*mut c_void,wp:*mut c_void,tp:*mut c_void)->bool);
unsafe fn win_execute_after(args: *mut c_void) {
    use crate::value::mbyte::Position;
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        restore_win_noblock(field(args, EXEC_SWITCH), true);
        let saved = load::<*mut u8>(args, EXEC_SFNAME);
        if load::<bool>(args, EXEC_ACD) {
            crate::allocation::xfree(saved.cast());
            host::autochdir();
        } else if load::<i32>(args, EXEC_STATUS) == 1 {
            host::chdir(field(args, EXEC_CWD));
            if !saved.is_null() {
                crate::allocation::xfree(
                    load::<*mut u8>(*host::current_buf(), crate::value::window::BUF_SFNAME).cast(),
                );
                *field::<*mut u8>(*host::current_buf(), crate::value::window::BUF_SFNAME) = saved;
                *field::<*mut u8>(*host::current_buf(), crate::value::window::BUF_FNAME) = saved;
            }
        }
        let wp = load::<*mut c_void>(args, EXEC_WIN);
        if tabpage_win_valid(*host::current_tab(), wp) {
            let old = load::<Position>(args, EXEC_POS);
            let now = load::<Position>(wp, host::win_cursor());
            if (old.line, old.col, old.extra) != (now.line, now.col, now.extra) {
                *field::<bool>(wp, crate::value::window::WIN_REDR_STATUS) = true;
            }
        }
        crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor(*host::current_win());
        if *host::visual_active() {
            crate::upcalls_l5_cursor::reovim_upcall_l5c_check_pos(
                *host::current_buf(),
                host::visual(),
            )
        }
    }
}
export!(reovim_win_execute_after,win_execute_after,(args:*mut c_void)->());
unsafe fn f_win_execute(a: *mut Value, r: *mut Value, _d: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        (*r).kind = STRING;
        (*r).data.string = ptr::null_mut();
        let id = number(a) as i32;
        let mut tp = ptr::null_mut();
        let wp = win_id2wp_tp(id, &mut tp);
        if wp.is_null() || tp.is_null() {
            return;
        }
        let mut local = core::mem::MaybeUninit::<ExecuteContext>::uninit();
        let mut storage = Vec::new();
        let args = if crate::value::window::PATH_SIZE == 4096
            && EXEC_SIZE == core::mem::size_of::<ExecuteContext>()
        {
            local.as_mut_ptr().cast()
        } else {
            storage.resize(EXEC_SIZE.div_ceil(core::mem::size_of::<usize>()), 0usize);
            storage.as_mut_ptr().cast()
        };
        if win_execute_before(args, wp, tp) {
            eval_retired::execute_common(a, r, 1)
        }
        win_execute_after(args);
    }
}
export!(reovim_f_win_execute,f_win_execute,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_win_splitmove(a: *mut Value, r: *mut Value, _d: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let wp = find_win_by_nr_or_id(a);
        let target = find_win_by_nr_or_id(a.add(1));
        let old = *host::current_win();
        (*r).data.number = -1;
        if wp.is_null()
            || target.is_null()
            || wp == target
            || !tabpage_win_valid(*host::current_tab(), wp)
            || !tabpage_win_valid(*host::current_tab(), target)
            || load::<bool>(target, crate::value::window::WIN_FLOATING)
        {
            host::error(2, "");
            return;
        }
        let mut flags = 0;
        let mut size = 0;
        if (*a.add(2)).kind != UNKNOWN {
            if host::check_dict(a, 2) == 0 {
                return;
            }
            let d = (*a.add(2)).data.dict;
            if reovim_tv_dict_get_number_def(d, c"vertical".as_ptr().cast(), 0) != 0 {
                flags |= 2
            }
            let item = reovim_tv_dict_find(d, c"rightbelow".as_ptr().cast(), -1);
            if !item.is_null() {
                flags |= if number(ptr::addr_of_mut!((*item).value)) != 0 {
                    0x40
                } else {
                    0x80
                }
            }
            size = reovim_tv_dict_get_number_def(d, c"size".as_ptr().cast(), 0) as i32;
        }
        if crate::value::window::eval_retired::reovim_window_aucmd(wp)
            || host::locked()
            || crate::value::window::frame::reovim_check_split_disallowed(wp) == 0
        {
            return;
        }
        if *host::current_win() != target {
            crate::value::window::frame::reovim_win_goto(target)
        }
        if *host::current_win() == target && tabpage_win_valid(*host::current_tab(), wp) {
            if crate::value::window::frame::reovim_win_splitmove(wp, size, flags) == 1 {
                (*r).data.number = 0
            }
        } else {
            host::error(3, "")
        }
        if old != *host::current_win() && tabpage_win_valid(*host::current_tab(), old) {
            crate::value::window::frame::reovim_win_goto(old)
        }
    }
}
export!(reovim_f_win_splitmove,f_win_splitmove,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_getcmdwintype(_a: *mut Value, r: *mut Value, _d: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        (*r).kind = STRING;
        let bytes = [reovim_base::editor_globals::cmdwin_type() as u8];
        (*r).data.string = duplicate(bytes.as_ptr(), 1)
    }
}
export!(reovim_f_getcmdwintype,f_getcmdwintype,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_getwinpos(_a: *mut Value, r: *mut Value, _d: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let l = reovim_tv_list_alloc_ret(r, 2);
        reovim_tv_list_append_number(l, -1);
        reovim_tv_list_append_number(l, -1);
    }
}
export!(reovim_f_getwinpos,f_getwinpos,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_getwinposx(_a: *mut Value, r: *mut Value, _d: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe { (*r).data.number = -1 }
}
export!(reovim_f_getwinposx,f_getwinposx,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_getwinposy(_a: *mut Value, r: *mut Value, _d: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe { (*r).data.number = -1 }
}
export!(reovim_f_getwinposy,f_getwinposy,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn tabpage_win_valid(tp: *mut c_void, win: *mut c_void) -> bool {
    let Some(target_win) = WindowRef::from_raw(win) else {
        return false;
    };
    // SAFETY: Caller guarantees `tp` is a live `tabpage_T` on the main thread.
    let Some(live_tp) = (unsafe { reovim_base::typed_refs::LiveTabpage::from_raw(tp) }) else {
        return false;
    };
    let mut cur = first_win_live(live_tp);
    while let Some(wp) = cur {
        if wp.raw() == target_win {
            return true;
        }
        cur = wp.next();
    }
    false
}
export!(reovim_tabpage_win_valid,tabpage_win_valid,(tp:*mut c_void,win:*mut c_void)->bool);
fn win_find_by_handle(id: i32) -> *mut c_void {
    let mut cur = host::firstwin_live();
    while let Some(wp) = cur {
        if wp.handle() == id {
            return wp.as_ptr();
        }
        cur = wp.next();
    }
    ptr::null_mut()
}
pub fn reovim_win_find_by_handle(id: i32) -> *mut c_void {
    win_find_by_handle(id)
}
fn win_count() -> i32 {
    host::windows_iter().count() as i32
}
pub fn reovim_win_count() -> i32 {
    win_count()
}
fn one_window_live(
    live_win: reovim_base::typed_refs::LiveWindow<'_>,
    tp: Option<reovim_base::typed_refs::LiveTabpage<'_>>,
) -> bool {
    let first = match tp {
        None => host::firstwin_live(),
        Some(tab) => tab.first_win(),
    };
    first == Some(live_win)
        && live_win
            .next()
            .is_none_or(reovim_base::typed_refs::LiveWindow::is_floating)
}
unsafe fn one_window(win: *mut c_void, tp: *mut c_void) -> bool {
    // SAFETY: Caller guarantees `win` (and non-null `tp`) are live on the main thread.
    let Some(live_win) = (unsafe { reovim_base::typed_refs::LiveWindow::from_raw(win) }) else {
        return false;
    };
    let live_tp = if tp.is_null() {
        None
    } else {
        // SAFETY: Caller guarantees non-null `tp` is a live `tabpage_T`.
        unsafe { reovim_base::typed_refs::LiveTabpage::from_raw(tp) }
    };
    one_window_live(live_win, live_tp)
}
export!(reovim_one_window,one_window,(win:*mut c_void,tp:*mut c_void)->bool);
unsafe fn frame2win(fr: *mut c_void) -> *mut c_void {
    // SAFETY: Caller guarantees `fr` is a live `frame_T` on the main thread.
    let mut cur = unsafe { reovim_base::typed_refs::LiveFrame::from_raw(fr) };
    while let Some(frame) = cur {
        if let Some(wp) = frame.win() {
            return wp.as_ptr();
        }
        cur = frame.child();
    }
    ptr::null_mut()
}
export!(reovim_frame2win,frame2win,(fr:*mut c_void)->*mut c_void);
/// Pure Safe Rust recursive search for `target` inside a live frame subtree.
fn frame_has_win_live(fr: reovim_base::typed_refs::LiveFrame<'_>, target: WindowRef) -> bool {
    if fr.is_leaf() {
        return fr.win().map(reovim_base::typed_refs::LiveWindow::raw) == Some(target);
    }
    let mut child = fr.child();
    while let Some(c) = child {
        if frame_has_win_live(c, target) {
            return true;
        }
        child = c.next();
    }
    false
}

unsafe fn frame_has_win(fr: *mut c_void, wp: *mut c_void) -> bool {
    let Some(target) = WindowRef::from_raw(wp) else {
        return false;
    };
    // SAFETY: Caller guarantees `fr` is a live `frame_T` on the main thread.
    let Some(live_fr) = (unsafe { reovim_base::typed_refs::LiveFrame::from_raw(fr) }) else {
        return false;
    };
    frame_has_win_live(live_fr, target)
}
use frame_has_win as frame_has_win_host;
export!(reovim_frame_has_win,frame_has_win_host,(fr:*mut c_void,wp:*mut c_void)->bool);

/// Pure Safe Rust check whether `wp` sits at the bottom of its frame hierarchy.
fn is_bottom_win_live(wp: reovim_base::typed_refs::LiveWindow<'_>) -> bool {
    let Some(mut fr) = wp.frame() else {
        return true;
    };
    while let Some(parent) = fr.parent() {
        if parent.layout() == Some(reovim_base::typed_refs::FrameLayout::Col) && fr.next().is_some()
        {
            return false;
        }
        fr = parent;
    }
    true
}

unsafe fn is_bottom_win(wp: *mut c_void) -> bool {
    // SAFETY: Caller guarantees `wp` is a live `win_T` on the main thread.
    let Some(live_wp) = (unsafe { reovim_base::typed_refs::LiveWindow::from_raw(wp) }) else {
        return true;
    };
    is_bottom_win_live(live_wp)
}
export!(reovim_is_bottom_win,is_bottom_win,(wp:*mut c_void)->bool);

/// Pure Safe Rust check whether a frame subtree has fixed height (`HEIGHT = true`) or fixed width.
fn fixed_frame_live<const HEIGHT: bool>(fr: reovim_base::typed_refs::LiveFrame<'_>) -> bool {
    if let Some(wp) = fr.win() {
        return if HEIGHT {
            wp.fixheight()
        } else {
            wp.fixwidth()
        };
    }
    let any_layout = if HEIGHT {
        reovim_base::typed_refs::FrameLayout::Row
    } else {
        reovim_base::typed_refs::FrameLayout::Col
    };
    let any = fr.layout() == Some(any_layout);
    let mut child = fr.child();
    while let Some(c) = child {
        if fixed_frame_live::<HEIGHT>(c) == any {
            return any;
        }
        child = c.next();
    }
    !any
}

unsafe fn fixed_frame<const HEIGHT: bool>(fr: *mut c_void) -> bool {
    // SAFETY: Caller guarantees `fr` is a live `frame_T` on the main thread.
    let Some(live_fr) = (unsafe { reovim_base::typed_refs::LiveFrame::from_raw(fr) }) else {
        return false;
    };
    fixed_frame_live::<HEIGHT>(live_fr)
}
unsafe fn frame_fixed_height(fr: *mut c_void) -> bool {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe { fixed_frame::<true>(fr) }
}
export!(reovim_frame_fixed_height,frame_fixed_height,(fr:*mut c_void)->bool);
unsafe fn frame_fixed_width(fr: *mut c_void) -> bool {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe { fixed_frame::<false>(fr) }
}
export!(reovim_frame_fixed_width,frame_fixed_width,(fr:*mut c_void)->bool);
unsafe fn frame_fix_width(wp: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        *field::<i32>(
            load(wp, crate::value::window::WIN_FRAME),
            crate::value::window::FRAME_WIDTH,
        ) = load::<i32>(wp, crate::value::window::WIN_WIDTH)
            + load::<i32>(wp, crate::value::window::WIN_VSEP)
    }
}
export!(reovim_frame_fix_width,frame_fix_width,(wp:*mut c_void)->());
unsafe fn frame_fix_height(wp: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        *field::<i32>(
            load(wp, crate::value::window::WIN_FRAME),
            crate::value::window::FRAME_HEIGHT,
        ) = load::<i32>(wp, crate::value::window::WIN_HEIGHT)
            + load::<i32>(wp, crate::value::window::WIN_HSEP)
            + load::<i32>(wp, crate::value::window::WIN_STATUS_HEIGHT)
    }
}
export!(reovim_frame_fix_height,frame_fix_height,(wp:*mut c_void)->());
unsafe fn unuse_tabpage(tp: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        for (offset, value) in [
            (crate::value::window::TAB_FRAME, *host::topframe()),
            (crate::value::window::TAB_FIRST, *host::first_win()),
            (TAB_LAST, *host::last_win()),
            (crate::value::window::TAB_CURRENT, *host::current_win()),
        ] {
            *field::<*mut c_void>(tp, offset) = value
        }
    }
}
export!(reovim_unuse_tabpage,unuse_tabpage,(tp:*mut c_void)->());
unsafe fn use_tabpage(tp: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        *host::current_tab() = tp;
        *host::topframe() = load(tp, crate::value::window::TAB_FRAME);
        *host::first_win() = load(tp, crate::value::window::TAB_FIRST);
        *host::last_win() = load(tp, TAB_LAST);
        *host::current_win() = load(tp, crate::value::window::TAB_CURRENT)
    }
}
export!(reovim_use_tabpage,use_tabpage,(tp:*mut c_void)->());
fn find_tabpage(n: i32) -> *mut c_void {
    if n == 0 {
        return host::curtab_live().map_or(ptr::null_mut(), |tp| tp.as_ptr());
    }
    for (i, tp) in (1..).zip(host::tabpages_iter()) {
        if i == n {
            return tp.as_ptr();
        }
    }
    ptr::null_mut()
}
pub fn reovim_find_tabpage(n: i32) -> *mut c_void {
    find_tabpage(n)
}
fn tabpage_index(target: *mut c_void) -> i32 {
    let target_ref = TabpageRef::from_raw(target);
    let mut i = 1;
    for tp in host::tabpages_iter() {
        if Some(tp) == target_ref {
            return i;
        }
        i += 1;
    }
    i
}
pub fn reovim_tabpage_index(target: *mut c_void) -> i32 {
    tabpage_index(target)
}
fn win_find_tabpage(target: *mut c_void) -> *mut c_void {
    let Some(target_win) = WindowRef::from_raw(target) else {
        return ptr::null_mut();
    };
    let mut tab_cur = host::firsttab_live();
    while let Some(tp) = tab_cur {
        let mut win_cur = first_win_live(tp);
        while let Some(wp) = win_cur {
            if wp.raw() == target_win {
                return tp.as_ptr();
            }
            win_cur = wp.next();
        }
        tab_cur = tp.next();
    }
    ptr::null_mut()
}
pub fn reovim_win_find_tabpage(target: *mut c_void) -> *mut c_void {
    win_find_tabpage(target)
}
unsafe fn frame_append(after: *mut c_void, fr: *mut c_void) {
    use reovim_base::typed_refs::{LiveFrame, LiveFrameMut};
    // SAFETY: Caller guarantees `after` and `fr` are live `frame_T` on the main thread.
    unsafe {
        let (Some(mut after_mut), Some(mut fr_mut)) =
            (LiveFrameMut::from_raw(after), LiveFrameMut::from_raw(fr))
        else {
            return;
        };
        let next_ref = after_mut.as_ref().next().map(LiveFrame::raw);
        let fr_ref = fr_mut.raw();
        fr_mut.set_next(next_ref);
        after_mut.set_next(Some(fr_ref));
        if let Some(mut next_mut) = next_ref.map(|r| r.as_live_mut()) {
            next_mut.set_prev(Some(fr_ref));
        }
        fr_mut.set_prev(Some(after_mut.raw()));
    }
}
export!(reovim_frame_append,frame_append,(after:*mut c_void,fr:*mut c_void)->());
unsafe fn frame_insert(before: *mut c_void, fr: *mut c_void) {
    use reovim_base::typed_refs::{LiveFrame, LiveFrameMut};
    // SAFETY: Caller guarantees `before` and `fr` are live `frame_T` on the main thread.
    unsafe {
        let (Some(mut before_mut), Some(mut fr_mut)) =
            (LiveFrameMut::from_raw(before), LiveFrameMut::from_raw(fr))
        else {
            return;
        };
        let prev_ref = before_mut.as_ref().prev().map(LiveFrame::raw);
        let fr_ref = fr_mut.raw();
        fr_mut.set_next(Some(before_mut.raw()));
        fr_mut.set_prev(prev_ref);
        before_mut.set_prev(Some(fr_ref));
        if let Some(mut prev_mut) = prev_ref.map(|r| r.as_live_mut()) {
            prev_mut.set_next(Some(fr_ref));
        } else if let Some(mut parent_mut) = fr_mut.as_ref().parent().map(|p| p.raw().as_live_mut())
        {
            parent_mut.set_child(Some(fr_ref));
        }
    }
}
export!(reovim_frame_insert,frame_insert,(before:*mut c_void,fr:*mut c_void)->());
unsafe fn frame_remove(fr: *mut c_void) {
    use reovim_base::typed_refs::LiveFrame;
    // SAFETY: Caller guarantees `fr` is a live `frame_T` on the main thread.
    unsafe {
        let Some(live_fr) = LiveFrame::from_raw(fr) else {
            return;
        };
        let prev_ref = live_fr.prev().map(LiveFrame::raw);
        let next_ref = live_fr.next().map(LiveFrame::raw);
        if let Some(mut prev_mut) = prev_ref.map(|r| r.as_live_mut()) {
            prev_mut.set_next(next_ref);
        } else if let Some(mut parent_mut) = live_fr.parent().map(|p| p.raw().as_live_mut()) {
            parent_mut.set_child(next_ref);
        }
        if let Some(mut next_mut) = next_ref.map(|r| r.as_live_mut()) {
            next_mut.set_prev(prev_ref);
        }
    }
}
export!(reovim_frame_remove,frame_remove,(fr:*mut c_void)->());
unsafe fn set_fraction(wp: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let height = load::<i32>(wp, crate::value::window::WIN_VIEW_HEIGHT);
        if height > 1 {
            *field::<i32>(wp, WIN_FRACTION) = (load::<i32>(wp, crate::value::window::WIN_WROW)
                * FRACTION_MULT
                + FRACTION_MULT / 2)
                / height
        }
    }
}
export!(reovim_set_fraction,set_fraction,(wp:*mut c_void)->());
unsafe fn lastwin_nofloating(tp: *mut c_void) -> *mut c_void {
    let mut cur = if tp.is_null() {
        host::lastwin_live()
    } else {
        // SAFETY: Caller guarantees non-null `tp` is a live `tabpage_T` on the main thread.
        unsafe { reovim_base::typed_refs::LiveTabpage::from_raw(tp) }
            .and_then(reovim_base::typed_refs::LiveTabpage::last_win)
    };
    while let Some(wp) = cur {
        if !wp.is_floating() {
            return wp.as_ptr();
        }
        cur = wp.prev();
    }
    ptr::null_mut()
}
export!(reovim_lastwin_nofloating,lastwin_nofloating,(tp:*mut c_void)->*mut c_void);
/// Pure Safe Rust lookup of `(tabnr, winnr)` for window handle `id`.
fn win_get_tabwin_live(id: i32) -> (i32, i32) {
    let mut tab_cur = host::firsttab_live();
    let mut t = 1;
    while let Some(tp) = tab_cur {
        let mut win_cur = first_win_live(tp);
        let mut w = 1;
        while let Some(wp) = win_cur {
            let visible = win_has_winnr_live(wp, tp);
            if wp.handle() == id {
                return if visible { (t, w) } else { (0, 0) };
            }
            w += i32::from(visible);
            win_cur = wp.next();
        }
        tab_cur = tp.next();
        t += 1;
    }
    (0, 0)
}

unsafe fn win_get_tabwin(id: i32, tab: *mut i32, win: *mut i32) {
    let (t, w) = win_get_tabwin_live(id);
    // SAFETY: Caller provides writable `tab` and `win` out-pointers.
    unsafe {
        *tab = t;
        *win = w;
    }
}
export!(reovim_win_get_tabwin,win_get_tabwin,(id:i32,tab:*mut i32,win:*mut i32)->());
fn check_can_set_curbuf_forceit(force: i32) -> bool {
    if force == 0
        && host::curwin_live().is_some_and(|w| w.read(reovim_base::typed_refs::win::FIXBUF) != 0)
    {
        host::winfixbuf_error();
        false
    } else {
        true
    }
}
pub fn reovim_check_can_set_curbuf_forceit(force: i32) -> bool {
    check_can_set_curbuf_forceit(force)
}
fn check_can_set_curbuf_disabled() -> bool {
    check_can_set_curbuf_forceit(0)
}
pub fn reovim_check_can_set_curbuf_disabled() -> bool {
    check_can_set_curbuf_disabled()
}
unsafe fn make_snapshot_rec(fr: *mut c_void, out: *mut *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let copy = crate::allocation::xcalloc(1, FRAME_SIZE);
        *out = copy;
        *field::<u8>(copy, crate::value::window::FRAME_LAYOUT) =
            load(fr, crate::value::window::FRAME_LAYOUT);
        *field::<i32>(copy, crate::value::window::FRAME_WIDTH) =
            load(fr, crate::value::window::FRAME_WIDTH);
        *field::<i32>(copy, crate::value::window::FRAME_HEIGHT) =
            load(fr, crate::value::window::FRAME_HEIGHT);
        let next = load::<*mut c_void>(fr, crate::value::window::FRAME_NEXT);
        if !next.is_null() {
            make_snapshot_rec(next, field(copy, crate::value::window::FRAME_NEXT))
        }
        let child = load::<*mut c_void>(fr, crate::value::window::FRAME_CHILD);
        if !child.is_null() {
            make_snapshot_rec(child, field(copy, crate::value::window::FRAME_CHILD))
        }
        if load::<u8>(fr, crate::value::window::FRAME_LAYOUT) == 0
            && load::<*mut c_void>(fr, crate::value::window::FRAME_WIN) == *host::current_win()
        {
            *field::<*mut c_void>(copy, crate::value::window::FRAME_WIN) = *host::current_win()
        }
    }
}
export!(reovim_make_snapshot_rec,make_snapshot_rec,(fr:*mut c_void,out:*mut *mut c_void)->());
#[allow(clippy::only_used_in_recursion)]
unsafe fn clear_snapshot_rec(fr: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        if !fr.is_null() {
            clear_snapshot_rec(load(fr, crate::value::window::FRAME_NEXT));
            clear_snapshot_rec(load(fr, crate::value::window::FRAME_CHILD));
            crate::allocation::xfree(fr)
        }
    }
}
export!(reovim_clear_snapshot_rec,clear_snapshot_rec,(fr:*mut c_void)->());
unsafe fn get_snapshot_curwin_rec(fr: *mut c_void) -> *mut c_void {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        for off in [
            crate::value::window::FRAME_NEXT,
            crate::value::window::FRAME_CHILD,
        ] {
            let child = load::<*mut c_void>(fr, off);
            if !child.is_null() {
                let wp = get_snapshot_curwin_rec(child);
                if !wp.is_null() {
                    return wp;
                }
            }
        }
        load(fr, crate::value::window::FRAME_WIN)
    }
}
use get_snapshot_curwin_rec as get_snapshot_curwin_rec_host;
export!(reovim_get_snapshot_curwin_rec,get_snapshot_curwin_rec_host,(fr:*mut c_void)->*mut c_void);
unsafe fn get_snapshot_curwin(index: i32) -> *mut c_void {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let fr = *field::<*mut c_void>(*host::current_tab(), TAB_SNAPSHOT).offset(index as isize);
        if fr.is_null() {
            ptr::null_mut()
        } else {
            get_snapshot_curwin_rec(fr)
        }
    }
}
export!(reovim_get_snapshot_curwin,get_snapshot_curwin,(index:i32)->*mut c_void);
unsafe fn check_snapshot_rec(sn: *mut c_void, fr: *mut c_void) -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        if load::<u8>(sn, crate::value::window::FRAME_LAYOUT)
            != load::<u8>(fr, crate::value::window::FRAME_LAYOUT)
        {
            return 0;
        }
        for off in [
            crate::value::window::FRAME_NEXT,
            crate::value::window::FRAME_CHILD,
        ] {
            let a = load::<*mut c_void>(sn, off);
            let b = load::<*mut c_void>(fr, off);
            if a.is_null() != b.is_null() || (!a.is_null() && check_snapshot_rec(a, b) == 0) {
                return 0;
            }
        }
        let wp = load::<*mut c_void>(sn, crate::value::window::FRAME_WIN);
        i32::from(wp.is_null() || tabpage_win_valid(*host::current_tab(), wp))
    }
}
export!(reovim_check_snapshot_rec,check_snapshot_rec,(sn:*mut c_void,fr:*mut c_void)->i32);
unsafe fn frame_check_dimension(fr: *mut c_void, value: i32, height: bool) -> bool {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let off = if height {
            crate::value::window::FRAME_HEIGHT
        } else {
            crate::value::window::FRAME_WIDTH
        };
        if load::<i32>(fr, off) != value {
            return false;
        }
        if load::<u8>(fr, crate::value::window::FRAME_LAYOUT) == if height { 1 } else { 2 } {
            let mut child = load::<*mut c_void>(fr, crate::value::window::FRAME_CHILD);
            while !child.is_null() {
                if load::<i32>(child, off) != value {
                    return false;
                }
                child = load(child, crate::value::window::FRAME_NEXT)
            }
        }
        true
    }
}
unsafe fn frame_check_height(fr: *mut c_void, value: i32) -> bool {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe { frame_check_dimension(fr, value, true) }
}
export!(reovim_frame_check_height,frame_check_height,(fr:*mut c_void,value:i32)->bool);
unsafe fn frame_check_width(fr: *mut c_void, value: i32) -> bool {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe { frame_check_dimension(fr, value, false) }
}
export!(reovim_frame_check_width,frame_check_width,(fr:*mut c_void,value:i32)->bool);
pub(super) fn frame_minimum_live<const HEIGHT: bool>(
    fr: reovim_base::typed_refs::LiveFrame<'_>,
    next: Option<reovim_base::typed_refs::LiveWindow<'_>>,
) -> i32 {
    if let Some(wp) = fr.win() {
        let min = if HEIGHT {
            host::min_height_val()
        } else {
            host::min_width_val()
        };
        let wanted = if HEIGHT {
            host::wanted_height_val()
        } else {
            host::wanted_width_val()
        };
        let extra = if HEIGHT {
            wp.bar_height() + wp.hsep() + wp.status_height()
        } else {
            wp.vsep()
        };
        let mut value = (if Some(wp) == next { wanted } else { min }) as i32 + extra;
        if Some(wp) != next && Some(wp) == host::curwin_live() && next.is_none() && min == 0 {
            value += 1;
        }
        return value;
    }
    let maximum = fr.layout_raw() == if HEIGHT { 1 } else { 2 };
    let mut value = 0;
    let mut child = fr.child();
    while let Some(cur) = child {
        let n = frame_minimum_live::<HEIGHT>(cur, next);
        value = if maximum { value.max(n) } else { value + n };
        child = cur.next();
    }
    value
}
unsafe fn frame_minimum<const HEIGHT: bool>(fr: *mut c_void, next: *mut c_void) -> i32 {
    // SAFETY: Caller guarantees `fr` (and non-null `next`) are live on the editor main thread.
    let Some(live_fr) = (unsafe { reovim_base::typed_refs::LiveFrame::from_raw(fr) }) else {
        return 0;
    };
    let live_next = if next.is_null() {
        None
    } else {
        // SAFETY: Caller guarantees non-null `next` is a live `win_T`.
        unsafe { reovim_base::typed_refs::LiveWindow::from_raw(next) }
    };
    frame_minimum_live::<HEIGHT>(live_fr, live_next)
}
unsafe fn frame_minheight(fr: *mut c_void, next: *mut c_void) -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe { frame_minimum::<true>(fr, next) }
}
export!(reovim_frame_minheight,frame_minheight,(fr:*mut c_void,next:*mut c_void)->i32);
unsafe fn frame_minwidth(fr: *mut c_void, next: *mut c_void) -> i32 {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe { frame_minimum::<false>(fr, next) }
}
export!(reovim_frame_minwidth,frame_minwidth,(fr:*mut c_void,next:*mut c_void)->i32);
unsafe fn win_new_height(wp: *mut c_void, height: i32) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let height = height.max(0);
        if load::<i32>(wp, crate::value::window::WIN_HEIGHT) == height {
            return;
        }
        *field::<i32>(wp, crate::value::window::WIN_HEIGHT) = height;
        *field::<bool>(wp, WIN_POS_CHANGED) = true;
        crate::value::window::frame::reovim_win_set_inner_size(wp, true)
    }
}
export!(reovim_win_new_height,win_new_height,(wp:*mut c_void,height:i32)->());
unsafe fn win_new_width(wp: *mut c_void, width: i32) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        *field::<i32>(wp, crate::value::window::WIN_WIDTH) = width.max(0);
        *field::<bool>(wp, WIN_POS_CHANGED) = true;
        crate::value::window::frame::reovim_win_set_inner_size(wp, true)
    }
}
export!(reovim_win_new_width,win_new_width,(wp:*mut c_void,width:i32)->());
unsafe fn frame_new_width(fr: *mut c_void, mut width: i32, leftfirst: bool, fixed: bool) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let layout = load::<u8>(fr, crate::value::window::FRAME_LAYOUT);
        if layout == 0 {
            let wp = load::<*mut c_void>(fr, crate::value::window::FRAME_WIN);
            let mut current = fr;
            loop {
                let parent = load::<*mut c_void>(current, crate::value::window::FRAME_PARENT);
                if parent.is_null() {
                    *field::<i32>(wp, crate::value::window::WIN_VSEP) = 0;
                    break;
                }
                if load::<u8>(parent, crate::value::window::FRAME_LAYOUT) == 1
                    && !load::<*mut c_void>(current, crate::value::window::FRAME_NEXT).is_null()
                {
                    break;
                }
                current = parent
            }
            win_new_width(wp, width - load::<i32>(wp, crate::value::window::WIN_VSEP));
        } else if layout == 2 {
            loop {
                let mut child = load::<*mut c_void>(fr, crate::value::window::FRAME_CHILD);
                while !child.is_null() {
                    frame_new_width(child, width, leftfirst, fixed);
                    let actual = load::<i32>(child, crate::value::window::FRAME_WIDTH);
                    if actual > width {
                        width = actual;
                        break;
                    }
                    child = load(child, crate::value::window::FRAME_NEXT)
                }
                if child.is_null() {
                    break;
                }
            }
        } else {
            let mut child = load::<*mut c_void>(fr, crate::value::window::FRAME_CHILD);
            if fixed {
                while frame_fixed_width(child) {
                    child = load(child, crate::value::window::FRAME_NEXT);
                    if child.is_null() {
                        return;
                    }
                }
            }
            if !leftfirst {
                while !load::<*mut c_void>(child, crate::value::window::FRAME_NEXT).is_null() {
                    child = load(child, crate::value::window::FRAME_NEXT)
                }
                if fixed {
                    while frame_fixed_width(child) {
                        child = load(child, FRAME_PREV)
                    }
                }
            }
            let mut extra = width - load::<i32>(fr, crate::value::window::FRAME_WIDTH);
            if extra < 0 {
                while !child.is_null() {
                    let minimum = frame_minwidth(child, ptr::null_mut());
                    let old = load::<i32>(child, crate::value::window::FRAME_WIDTH);
                    if old + extra < minimum {
                        extra += old - minimum;
                        frame_new_width(child, minimum, leftfirst, fixed)
                    } else {
                        frame_new_width(child, old + extra, leftfirst, fixed);
                        break;
                    }
                    loop {
                        child = load(
                            child,
                            if leftfirst {
                                crate::value::window::FRAME_NEXT
                            } else {
                                FRAME_PREV
                            },
                        );
                        if !fixed || child.is_null() || !frame_fixed_width(child) {
                            break;
                        }
                    }
                    if child.is_null() {
                        width -= extra
                    }
                }
            } else if extra > 0 {
                frame_new_width(
                    child,
                    load::<i32>(child, crate::value::window::FRAME_WIDTH) + extra,
                    leftfirst,
                    fixed,
                )
            }
        }
        *field::<i32>(fr, crate::value::window::FRAME_WIDTH) = width;
    }
}
export!(reovim_frame_new_width,frame_new_width,(fr:*mut c_void,width:i32,leftfirst:bool,fixed:bool)->());
unsafe fn frame_add_edge(fr: *mut c_void, status: bool) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let layout = load::<u8>(fr, crate::value::window::FRAME_LAYOUT);
        if layout == 0 {
            let wp = load::<*mut c_void>(fr, crate::value::window::FRAME_WIN);
            *field::<i32>(
                wp,
                if status {
                    crate::value::window::WIN_STATUS_HEIGHT
                } else {
                    crate::value::window::WIN_HSEP
                },
            ) = 1
        } else if layout == 1 {
            let mut child = load::<*mut c_void>(fr, crate::value::window::FRAME_CHILD);
            while !child.is_null() {
                frame_add_edge(child, status);
                child = load(child, crate::value::window::FRAME_NEXT)
            }
        } else {
            let mut child = load::<*mut c_void>(fr, crate::value::window::FRAME_CHILD);
            while !load::<*mut c_void>(child, crate::value::window::FRAME_NEXT).is_null() {
                child = load(child, crate::value::window::FRAME_NEXT)
            }
            frame_add_edge(child, status)
        }
    }
}
unsafe fn frame_add_statusline(fr: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe { frame_add_edge(fr, true) }
}
export!(reovim_frame_add_statusline,frame_add_statusline,(fr:*mut c_void)->());
unsafe fn frame_add_hsep(fr: *mut c_void) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe { frame_add_edge(fr, false) }
}
export!(reovim_frame_add_hsep,frame_add_hsep,(fr:*mut c_void)->());
unsafe fn frame_set_vsep(fr: *mut c_void, add: bool) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let layout = load::<u8>(fr, crate::value::window::FRAME_LAYOUT);
        if layout == 0 {
            let wp = load::<*mut c_void>(fr, crate::value::window::FRAME_WIN);
            let width = load::<i32>(wp, crate::value::window::WIN_WIDTH);
            let separator = load::<i32>(wp, crate::value::window::WIN_VSEP);
            if add && separator == 0 {
                if width > 0 {
                    win_new_width(wp, width - 1)
                }
                *field::<i32>(wp, crate::value::window::WIN_VSEP) = 1
            } else if !add && separator == 1 {
                win_new_width(wp, width + 1);
                *field::<i32>(wp, crate::value::window::WIN_VSEP) = 0
            }
        } else if layout == 2 {
            let mut child = load::<*mut c_void>(fr, crate::value::window::FRAME_CHILD);
            while !child.is_null() {
                frame_set_vsep(child, add);
                child = load(child, crate::value::window::FRAME_NEXT)
            }
        } else {
            let mut child = load::<*mut c_void>(fr, crate::value::window::FRAME_CHILD);
            while !load::<*mut c_void>(child, crate::value::window::FRAME_NEXT).is_null() {
                child = load(child, crate::value::window::FRAME_NEXT)
            }
            frame_set_vsep(child, add)
        }
    }
}
export!(reovim_frame_set_vsep,frame_set_vsep,(fr:*mut c_void,add:bool)->());
unsafe fn clear_snapshot(tp: *mut c_void, index: i32) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let slot = field::<*mut c_void>(tp, TAB_SNAPSHOT).offset(index as isize);
        clear_snapshot_rec(*slot);
        *slot = ptr::null_mut();
    }
}
export!(reovim_clear_snapshot,clear_snapshot,(tp:*mut c_void,index:i32)->());
unsafe fn make_snapshot(index: i32) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        clear_snapshot(*host::current_tab(), index);
        make_snapshot_rec(
            *host::topframe(),
            field::<*mut c_void>(*host::current_tab(), TAB_SNAPSHOT).offset(index as isize),
        );
    }
}
export!(reovim_make_snapshot,make_snapshot,(index:i32)->());
fn tabline_height() -> i32 {
    if host::ui_tabline() {
        return 0;
    }
    match host::show_tabline() {
        0 => 0,
        1 => i32::from(
            host::firsttab_live()
                .and_then(reovim_base::typed_refs::LiveTabpage::next)
                .is_some(),
        ),
        _ => 1,
    }
}
pub fn reovim_tabline_height() -> i32 {
    tabline_height()
}
fn global_winbar_height() -> i32 {
    i32::from(host::winbar_nonempty())
}
pub fn reovim_global_winbar_height() -> i32 {
    global_winbar_height()
}
fn global_stl_height() -> i32 {
    i32::from(host::last_status_val() == 3)
}
pub fn reovim_global_stl_height() -> i32 {
    global_stl_height()
}
fn last_stl_height(more: bool) -> i32 {
    let last_status = host::last_status_val();
    i32::from(
        last_status > 1
            || (last_status == 1
                && (more || !host::firstwin_live().is_some_and(|w| one_window_live(w, None)))),
    )
}
pub fn reovim_last_stl_height(more: bool) -> i32 {
    last_stl_height(more)
}
unsafe fn frame_new_height(
    fr: *mut c_void,
    mut height: i32,
    topfirst: bool,
    fixed: bool,
    set_ch: bool,
) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        if load::<*mut c_void>(fr, crate::value::window::FRAME_PARENT).is_null() && set_ch {
            let min = retired::reovim_window_min_ch();
            let new = (*min).max(
                *host::command_height()
                    + i64::from(load::<i32>(fr, crate::value::window::FRAME_HEIGHT))
                    - i64::from(height),
            );
            if new != *host::command_height() {
                let saved = *min;
                host::set_ch(new);
                *min = saved;
            }
            let available = i64::from(*host::rows())
                - *host::command_height()
                - i64::from(tabline_height() + global_stl_height());
            height = available.min(i64::from(height)) as i32;
        }
        let wp = load::<*mut c_void>(fr, crate::value::window::FRAME_WIN);
        if !wp.is_null() {
            if is_bottom_win(wp) {
                *field::<i32>(wp, crate::value::window::WIN_HSEP) = 0
            }
            win_new_height(
                wp,
                height
                    - load::<i32>(wp, crate::value::window::WIN_HSEP)
                    - load::<i32>(wp, crate::value::window::WIN_STATUS_HEIGHT),
            );
        } else if load::<u8>(fr, crate::value::window::FRAME_LAYOUT) == 1 {
            loop {
                let mut child = load::<*mut c_void>(fr, crate::value::window::FRAME_CHILD);
                while !child.is_null() {
                    frame_new_height(child, height, topfirst, fixed, set_ch);
                    let actual = load::<i32>(child, crate::value::window::FRAME_HEIGHT);
                    if actual > height {
                        height = actual;
                        break;
                    }
                    child = load(child, crate::value::window::FRAME_NEXT)
                }
                if child.is_null() {
                    break;
                }
            }
        } else {
            let mut child = load::<*mut c_void>(fr, crate::value::window::FRAME_CHILD);
            if fixed {
                while frame_fixed_height(child) {
                    child = load(child, crate::value::window::FRAME_NEXT);
                    if child.is_null() {
                        return;
                    }
                }
            }
            if !topfirst {
                while !load::<*mut c_void>(child, crate::value::window::FRAME_NEXT).is_null() {
                    child = load(child, crate::value::window::FRAME_NEXT)
                }
                if fixed {
                    while frame_fixed_height(child) {
                        child = load(child, FRAME_PREV)
                    }
                }
            }
            let mut extra = height - load::<i32>(fr, crate::value::window::FRAME_HEIGHT);
            if extra < 0 {
                while !child.is_null() {
                    let minimum = frame_minheight(child, ptr::null_mut());
                    let old = load::<i32>(child, crate::value::window::FRAME_HEIGHT);
                    if old + extra < minimum {
                        extra += old - minimum;
                        frame_new_height(child, minimum, topfirst, fixed, set_ch)
                    } else {
                        frame_new_height(child, old + extra, topfirst, fixed, set_ch);
                        break;
                    }
                    loop {
                        child = load(
                            child,
                            if topfirst {
                                crate::value::window::FRAME_NEXT
                            } else {
                                FRAME_PREV
                            },
                        );
                        if !fixed || child.is_null() || !frame_fixed_height(child) {
                            break;
                        }
                    }
                    if child.is_null() {
                        height -= extra
                    }
                }
            } else if extra > 0 {
                frame_new_height(
                    child,
                    load::<i32>(child, crate::value::window::FRAME_HEIGHT) + extra,
                    topfirst,
                    fixed,
                    set_ch,
                )
            }
        }
        *field::<i32>(fr, crate::value::window::FRAME_HEIGHT) = height;
    }
}
export!(reovim_frame_new_height,frame_new_height,(fr:*mut c_void,height:i32,topfirst:bool,fixed:bool,set_ch:bool)->());
unsafe fn frame_add_height(mut fr: *mut c_void, n: i32) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        frame_new_height(
            fr,
            load::<i32>(fr, crate::value::window::FRAME_HEIGHT) + n,
            false,
            false,
            false,
        );
        loop {
            fr = load(fr, crate::value::window::FRAME_PARENT);
            if fr.is_null() {
                break;
            }
            *field::<i32>(fr, crate::value::window::FRAME_HEIGHT) += n
        }
    }
}
export!(reovim_frame_add_height,frame_add_height,(fr:*mut c_void,n:i32)->());
fn frame_comp_pos_live(
    fr: &mut reovim_base::typed_refs::LiveFrameMut<'_>,
    row: &mut i32,
    col: &mut i32,
) {
    let fr_height = fr.as_ref().height();
    let fr_layout = fr.as_ref().layout_raw();
    if let Some(mut wp) = fr.win_mut() {
        if wp.as_ref().row() != *row || wp.as_ref().col() != *col {
            wp.set_row(*row);
            wp.set_col(*col);
            // SAFETY: `wp` is a live `win_T` on the editor main thread.
            unsafe {
                host::redraw(wp.as_ptr());
            }
            wp.set_redr_status(true);
            wp.write(reovim_base::typed_refs::win::POS_CHANGED, true);
        }
        let height = wp.as_ref().height() + wp.as_ref().hsep() + wp.as_ref().status_height();
        *row += height.min(fr_height);
        *col += wp.as_ref().width() + wp.as_ref().vsep();
    } else {
        let (startrow, startcol) = (*row, *col);
        let mut child = fr.child_mut();
        while let Some(mut c) = child {
            if fr_layout == 1 {
                *row = startrow;
            } else {
                *col = startcol;
            }
            frame_comp_pos_live(&mut c, row, col);
            child = c.into_next();
        }
    }
}
unsafe fn frame_comp_pos(fr: *mut c_void, row: *mut i32, col: *mut i32) {
    // SAFETY: Caller passes a live `frame_T` and valid writable `row`/`col` pointers.
    unsafe {
        if let Some(mut live_fr) = reovim_base::typed_refs::LiveFrameMut::from_raw(fr) {
            frame_comp_pos_live(&mut live_fr, &mut *row, &mut *col);
        }
    }
}
export!(reovim_frame_comp_pos,frame_comp_pos,(fr:*mut c_void,row:*mut i32,col:*mut i32)->());
fn win_comp_pos() -> i32 {
    let mut row = tabline_height();
    let mut col = 0;
    if let Some(mut top) = host::topframe_live_mut() {
        frame_comp_pos_live(&mut top, &mut row, &mut col);
    }
    let mut wp = host::lastwin_live_mut();
    while let Some(mut win) = wp {
        if !win.as_ref().is_floating() {
            break;
        }
        if win.read(reovim_base::typed_refs::win::RELATIVE) == RELATIVE_WINDOW {
            win.write(reovim_base::typed_refs::win::POS_CHANGED, true);
        }
        wp = win.into_prev();
    }
    row + global_stl_height()
}
#[allow(non_snake_case)]
pub extern "C" fn reovim_win_comp_pos() -> i32 {
    win_comp_pos()
}
pub(crate) fn min_rows_for_all_tabpages() -> i32 {
    if host::firstwin_live().is_none() {
        return 2;
    }
    let cur_tab = host::curtab_live();
    let mut total = 0;
    let mut tp = host::firsttab_live();
    while let Some(live_tp) = tp {
        let mut n = live_tp
            .frame()
            .map_or(0, |fr| frame_minimum_live::<true>(fr, None));
        let ch = if Some(live_tp) == cur_tab {
            host::command_height_val()
        } else {
            live_tp.read(reovim_base::typed_refs::tab::CH_USED)
        };
        if ch > 0 {
            n += 1;
        }
        total = total.max(n);
        tp = live_tp.next();
    }
    total + tabline_height() + global_stl_height()
}
pub extern "C" fn reovim_min_rows_for_all_tabpages() -> i32 {
    min_rows_for_all_tabpages()
}
unsafe fn restore_snapshot_rec(sn: *mut c_void, fr: *mut c_void) -> *mut c_void {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let mut wp = ptr::null_mut();
        let height = load::<i32>(sn, crate::value::window::FRAME_HEIGHT);
        let width = load::<i32>(sn, crate::value::window::FRAME_WIDTH);
        *field::<i32>(fr, crate::value::window::FRAME_HEIGHT) = height;
        *field::<i32>(fr, crate::value::window::FRAME_WIDTH) = width;
        if load::<u8>(fr, crate::value::window::FRAME_LAYOUT) == 0 {
            frame_new_height(fr, height, false, false, false);
            frame_new_width(fr, width, false, false);
            wp = load(sn, crate::value::window::FRAME_WIN)
        }
        for off in [
            crate::value::window::FRAME_NEXT,
            crate::value::window::FRAME_CHILD,
        ] {
            let child = load::<*mut c_void>(sn, off);
            if !child.is_null() {
                let found = restore_snapshot_rec(child, load(fr, off));
                if !found.is_null() {
                    wp = found
                }
            }
        }
        wp
    }
}
export!(reovim_restore_snapshot_rec,restore_snapshot_rec,(sn:*mut c_void,fr:*mut c_void)->*mut c_void);
unsafe fn restore_snapshot(index: i32, close: i32) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
    unsafe {
        let sn = *field::<*mut c_void>(*host::current_tab(), TAB_SNAPSHOT).offset(index as isize);
        let fr = *host::topframe();
        if !sn.is_null()
            && load::<i32>(sn, crate::value::window::FRAME_WIDTH)
                == load::<i32>(fr, crate::value::window::FRAME_WIDTH)
            && load::<i32>(sn, crate::value::window::FRAME_HEIGHT)
                == load::<i32>(fr, crate::value::window::FRAME_HEIGHT)
            && check_snapshot_rec(sn, fr) == 1
        {
            let wp = restore_snapshot_rec(sn, fr);
            win_comp_pos();
            if !wp.is_null() && close != 0 {
                crate::value::window::frame::reovim_win_goto(wp)
            }
            host::redraw(ptr::null_mut())
        }
        clear_snapshot(*host::current_tab(), index)
    }
}
export!(reovim_restore_snapshot,restore_snapshot,(index:i32,close:i32)->());

mod consts;
mod direct;
pub mod eval_retired;
pub mod frame;
pub mod retired;
pub use consts::*;
mod refs;
pub use frame::{
    reovim_buf_write, reovim_do_modelines, reovim_fileinfo, reovim_goto_tabpage_lastused,
    reovim_may_make_initial_scroll_size_snapshot, reovim_scroll_to_fraction,
};
pub(crate) use refs::*;
pub mod control;
pub use frame::reovim_win_comp_scroll;

pub use frame::reovim_win_fdccol_count;

pub use frame::{configure_float_copy, reovim_win_set_inner_size};

pub use frame::{reovim_append_arg_number, reovim_calc_percentage};

pub use frame::{reovim_last_status, reovim_set_winbar_win};

pub use frame::reovim_ExpandBufnames;

pub use frame::reovim_free_buf_options;

pub use frame::reovim_buf_valid;

pub use frame::{
    reovim_buf_clear, reovim_buf_set_name, reovim_buflist_add, reovim_buflist_findnr,
    reovim_buflist_findpat, reovim_buflist_name_nr, reovim_do_buffer_ext, reovim_getaltfname,
};
pub use frame::{
    reovim_close_windows, reovim_tabpage_move, reovim_win_drag_status_line,
    reovim_win_drag_vsep_line, reovim_win_enter_ext, reovim_win_split,
};

pub use frame::reovim_buf_set_changedtick;
pub use frame::{reovim_win_size_restore, reovim_win_size_save};

pub use frame::{
    reovim_buf_contents_changed, reovim_buf_open_scratch, reovim_bufref_valid, reovim_close_buffer,
};
pub use frame::{reovim_win_close, reovim_win_goto, reovim_win_move_after};

pub use frame::{reovim_buflist_findfmark, reovim_buflist_setfpos, reovim_otherfile_buf};

pub use frame::{bt_nofilename, reovim_bt_dontwrite};

pub use frame::reovim_buf_jump_open_win;

pub(crate) use reovim_buf_set_changedtick as buf_set_changedtick_native;
pub(crate) use reovim_buf_valid as buf_valid_native;
pub use reovim_one_window as one_window_native;

pub use frame::reovim_buflist_findname_exp;

pub use frame::reovim_win_config_float;

pub use frame::{reovim_win_float_create_preview, reovim_win_float_find_preview};

pub use frame::reovim_buflist_nr2name;
pub use frame::reovim_goto_tabpage_win;
pub use frame::{reovim_buf_close_terminal, reovim_buflist_new, reovim_read_buffer_into};
pub use frame::{reovim_goto_tabpage_tp, reovim_valid_tabpage, reovim_win_setheight_win};

pub use frame::reovim_win_ui_flush;

pub use frame::reovim_buf_spname;

pub use frame::{reovim_col_print, reovim_get_rel_pos};

pub use frame::reovim_win_new_screensize;

pub use frame::{reovim_buf_hide, reovim_curbuf_reusable, reovim_maketitle};

pub use frame::{reovim_goto_tabpage, reovim_may_trigger_win_scrolled_resized};

pub use frame::reovim_win_check_anchored_floats;

pub use frame::reovim_win_float_update_statusline;

pub use frame::{
    reovim_command_height, reovim_set_winbar, reovim_win_equal, reovim_win_new_screen_rows,
    reovim_win_setwidth_win,
};

pub mod host {
    pub use super::direct::host_fns::*;
    pub use super::eval_retired::host_fns::*;
    pub(crate) use super::frame::reovim_may_open_tabpage as may_open_tab;
    use super::*;
    pub use crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor_col as check_cursor_col;
    pub use crate::upcalls_l5_cursor::reovim_upcall_l5c_win_get_fill as get_window_fill;
    #[inline]
    pub(crate) unsafe fn scroll_halfway(a0: *mut c_void) {
        // SAFETY: Caller upholds the enclosing `unsafe fn` contract and editor main-thread invariants.
        unsafe {
            crate::upcalls_l5_cursor::reovim_upcall_l5c_scroll_cursor_halfway(a0, false, false)
        }
    }
    pub use crate::upcalls_l5_cursor::reovim_upcall_l5c_validate_virtcol as validate_virtual_column;

    #[inline]
    fn live_global<'a, Tag>(
        slot: *const *mut c_void,
    ) -> Option<reovim_base::typed_refs::LiveRef<'a, Tag>> {
        // SAFETY: Editor global pointer slots (`curwin`, `curbuf`, `firstwin`, `firstbuf`,
        // `lastbuf`, `curtab`, `firsttab`) always hold null or a live native struct on the main thread.
        unsafe { reovim_base::typed_refs::LiveRef::from_raw(*slot) }
    }

    #[inline]
    fn iter_global<Tag: reovim_base::typed_refs::LinkedListTag>(
        slot: *const *mut c_void,
    ) -> reovim_base::typed_refs::ListIter<Tag> {
        // SAFETY: Editor global list heads always point to a live, non-cyclic intrusive list on the main thread.
        unsafe { reovim_base::typed_refs::ListIter::from_raw(*slot) }
    }

    #[inline]
    fn live_global_mut<'a, Tag>(
        slot: *const *mut c_void,
    ) -> Option<reovim_base::typed_refs::LiveRefMut<'a, Tag>> {
        // SAFETY: Editor global pointer slots always hold null or a live native struct on the main thread.
        unsafe { reovim_base::typed_refs::LiveRefMut::from_raw(*slot) }
    }

    #[inline]
    fn read_global<T: Copy>(slot: *const T) -> T {
        // SAFETY: Editor scalar globals are always initialized and readable on the main thread.
        unsafe { *slot }
    }

    #[inline]
    fn write_global<T: Copy>(slot: *mut T, value: T) {
        // SAFETY: Editor scalar globals are always initialized and writable on the main thread.
        unsafe { *slot = value }
    }

    #[inline]
    pub fn curwin_live<'a>() -> Option<reovim_base::typed_refs::LiveWindow<'a>> {
        live_global(current_win())
    }

    #[inline]
    pub fn curwin_live_mut<'a>() -> Option<reovim_base::typed_refs::LiveWindowMut<'a>> {
        live_global_mut(current_win())
    }

    #[inline]
    pub fn curbuf_live<'a>() -> Option<reovim_base::typed_refs::LiveBuffer<'a>> {
        live_global(current_buf())
    }

    #[inline]
    pub fn curbuf_live_mut<'a>() -> Option<reovim_base::typed_refs::LiveBufferMut<'a>> {
        live_global_mut(current_buf())
    }

    #[inline]
    pub fn firstwin_live<'a>() -> Option<reovim_base::typed_refs::LiveWindow<'a>> {
        live_global(first_win())
    }

    #[inline]
    pub fn firstwin_live_mut<'a>() -> Option<reovim_base::typed_refs::LiveWindowMut<'a>> {
        live_global_mut(first_win())
    }

    #[inline]
    pub fn lastwin_live<'a>() -> Option<reovim_base::typed_refs::LiveWindow<'a>> {
        live_global(last_win())
    }

    #[inline]
    pub fn lastwin_live_mut<'a>() -> Option<reovim_base::typed_refs::LiveWindowMut<'a>> {
        live_global_mut(last_win())
    }

    #[inline]
    pub fn prevwin_live<'a>() -> Option<reovim_base::typed_refs::LiveWindow<'a>> {
        live_global(prev_win())
    }

    #[inline]
    pub fn firstbuf_live<'a>() -> Option<reovim_base::typed_refs::LiveBuffer<'a>> {
        live_global(first_buffer())
    }

    #[inline]
    pub fn lastbuf_live<'a>() -> Option<reovim_base::typed_refs::LiveBuffer<'a>> {
        live_global(super::LAST_BUFFER)
    }

    #[inline]
    pub fn curtab_live<'a>() -> Option<reovim_base::typed_refs::LiveTabpage<'a>> {
        live_global(current_tab())
    }

    #[inline]
    pub fn curtab_live_mut<'a>() -> Option<reovim_base::typed_refs::LiveTabpageMut<'a>> {
        live_global_mut(current_tab())
    }

    #[inline]
    pub fn firsttab_live<'a>() -> Option<reovim_base::typed_refs::LiveTabpage<'a>> {
        live_global(first_tab())
    }

    #[inline]
    pub fn firsttab_live_mut<'a>() -> Option<reovim_base::typed_refs::LiveTabpageMut<'a>> {
        live_global_mut(first_tab())
    }

    #[inline]
    pub fn lastused_tab_live<'a>() -> Option<reovim_base::typed_refs::LiveTabpage<'a>> {
        live_global(lastused_tab())
    }

    #[inline]
    pub fn topframe_live<'a>() -> Option<reovim_base::typed_refs::LiveFrame<'a>> {
        live_global(topframe())
    }

    #[inline]
    pub fn topframe_live_mut<'a>() -> Option<reovim_base::typed_refs::LiveFrameMut<'a>> {
        live_global_mut(topframe())
    }

    #[inline]
    pub fn show_tabline() -> i64 {
        read_global(super::SHOW_TABLINE)
    }

    #[inline]
    pub fn last_status_val() -> i64 {
        read_global(last_status())
    }

    #[inline]
    pub fn rows_val() -> i32 {
        read_global(rows())
    }

    #[inline]
    pub fn columns_val() -> i32 {
        read_global(columns())
    }

    #[inline]
    pub fn command_height_val() -> i64 {
        read_global(command_height())
    }

    #[inline]
    pub fn tabclose_flags() -> u32 {
        read_global(super::TABCLOSE_FLAGS)
    }

    #[inline]
    pub fn winbar_nonempty() -> bool {
        let ptr = read_global(winbar());
        !ptr.is_null() && read_global(ptr) != 0
    }

    #[inline]
    pub fn min_height_val() -> i64 {
        read_global(min_height())
    }

    #[inline]
    pub fn min_width_val() -> i64 {
        read_global(super::MIN_WIDTH)
    }

    #[inline]
    pub fn wanted_height_val() -> i64 {
        read_global(super::WANTED_HEIGHT)
    }

    #[inline]
    pub fn wanted_width_val() -> i64 {
        read_global(super::WANTED_WIDTH)
    }

    #[inline]
    pub fn frame_lock_val() -> i32 {
        read_global(super::retired::reovim_window_frame_lock())
    }

    #[inline]
    pub fn last_win_id_val() -> i32 {
        read_global(super::retired::reovim_window_last_win_id())
    }

    #[inline]
    pub fn split_lock_inc(delta: i32) {
        let slot = super::retired::reovim_window_split_lock();
        write_global(slot, read_global(slot) + delta);
    }

    #[inline]
    pub fn close_lock_inc(delta: i32) {
        let slot = super::retired::reovim_window_close_lock();
        write_global(slot, read_global(slot) + delta);
    }

    #[inline]
    pub fn take_initial_snapshot() -> bool {
        let slot = super::retired::reovim_window_initial_snapshot();
        if read_global(slot) {
            false
        } else {
            write_global(slot, true);
            true
        }
    }

    #[inline]
    pub fn tabpages_iter() -> reovim_base::typed_refs::TabpageIter {
        iter_global(first_tab())
    }

    #[inline]
    pub fn windows_iter() -> reovim_base::typed_refs::WindowIter {
        iter_global(first_win())
    }

    #[inline]
    pub fn buffers_iter() -> reovim_base::typed_refs::BufferIter {
        iter_global(first_buffer())
    }
}

pub use frame::{reovim_check_colorcolumn, reovim_free_tabpage};

pub(crate) use frame::reovim_win_free_all;

pub use frame::reovim_buf_ensure_loaded;

pub use frame::{
    reovim_can_close_in_cmdwin, reovim_win_close_othertab, reovim_win_new_tabpage,
    reovim_win_set_buf,
};

pub use frame::{
    reovim_check_split_disallowed_err, reovim_clear_float_config, reovim_merge_win_config,
    reovim_win_append, reovim_win_float_find_altwin, reovim_win_new_float, reovim_win_remove,
    reovim_win_set_minimal_style, reovim_win_split_ins, reovim_win_valid_any_tab,
    reovim_window_layout_locked_err, reovim_winframe_find_altwin, reovim_winframe_remove,
    reovim_winframe_restore,
};

pub use frame::reovim_wipe_buffer;

pub use frame::reovim_swbuf_goto_win_with_buf;

pub use frame::reovim_buflist_getfile;

pub use frame::reovim_setfname;

/// Retired `tests/window_layout.c`: the Rust mirrors keep the pinned native layouts
/// (`bufref_T`, `Error`, `win_execute_T`, `switchwin_T`).
#[cfg(test)]
mod window_layout_tests {
    use super::*;
    use core::mem::{align_of, offset_of, size_of};

    #[test]
    fn native_window_layouts() {
        assert_eq!([size_of::<BufferRef>(), align_of::<BufferRef>()], [16, 8]);
        assert_eq!(
            [
                offset_of!(BufferRef, buffer),
                offset_of!(BufferRef, number),
                offset_of!(BufferRef, free_count)
            ],
            [0, 8, 12]
        );
        assert_eq!(
            [
                size_of::<ApiError>(),
                align_of::<ApiError>(),
                offset_of!(ApiError, kind),
                offset_of!(ApiError, message)
            ],
            [16, 8, 0, 8]
        );
        assert_eq!(
            [
                size_of::<SwitchWin>(),
                align_of::<SwitchWin>(),
                offset_of!(SwitchWin, window),
                offset_of!(SwitchWin, tab),
                offset_of!(SwitchWin, same),
                offset_of!(SwitchWin, visual)
            ],
            [24, 8, 0, 8, 16, 17]
        );
    }

    #[test]
    fn execute_context_matches_offset_consts() {
        assert_eq!(align_of::<ExecuteContext>(), 8);
        assert_eq!(
            [
                size_of::<ExecuteContext>(),
                offset_of!(ExecuteContext, window),
                offset_of!(ExecuteContext, position),
                offset_of!(ExecuteContext, cwd),
                offset_of!(ExecuteContext, status),
                offset_of!(ExecuteContext, acd),
                offset_of!(ExecuteContext, short_name),
                offset_of!(ExecuteContext, switch)
            ],
            [
                EXEC_SIZE,
                EXEC_WIN,
                EXEC_POS,
                EXEC_CWD,
                EXEC_STATUS,
                EXEC_ACD,
                EXEC_SFNAME,
                EXEC_SWITCH
            ]
        );
        assert_eq!(
            [
                EXEC_SIZE,
                EXEC_WIN,
                EXEC_POS,
                EXEC_CWD,
                EXEC_STATUS,
                EXEC_ACD,
                EXEC_SFNAME,
                EXEC_SWITCH
            ],
            [4160, 0, 8, 20, 4116, 4120, 4128, 4136]
        );
    }

    #[test]
    fn window_numbering_predicate_respects_current_hidden_and_focusable() {
        assert!(is_window_numbered(true, true, false));
        assert!(is_window_numbered(false, false, true));
        assert!(!is_window_numbered(false, true, true));
        assert!(!is_window_numbered(false, false, false));
    }
}
