//! Window and tab queries traverse borrowed editor objects inside Rust.
use super::*;
use core::ffi::CStr;
#[repr(C)]
pub struct WindowHost {
    pub values: *const ValueHost,
    pub mouse: *const crate::cursor::mouse::Host,
    pub current_win: *mut *mut c_void,
    pub first_win: *mut *mut c_void,
    pub last_win: *mut *mut c_void,
    pub prev_win: *mut *mut c_void,
    pub current_tab: *mut *mut c_void,
    pub first_tab: *mut *mut c_void,
    pub current_buf: *mut *mut c_void,
    pub command_win: *mut *mut c_void,
    pub visual_active: *mut bool,
    pub win_cursor: usize,
    pub acd: *const i32,
    pub visual: *mut crate::value::mbyte::Position,
    pub cmdwin_type: *const i32,
    pub topframe: *mut *mut c_void,
    pub min_height: *const i64,
    pub command_height: *const i64,
    pub last_status: *const i64,
    pub rows: *const i32,
    pub winbar: *const *mut u8,
    pub columns: *const i32,
    pub cmdline_row: *mut i32,
    pub redraw_cmdline: *mut bool,
    pub split_below: *const i32,
    pub split_right: *const i32,
    pub lastused_tab: *mut *mut c_void,
    pub tab_move_disallowed: *const i32,
    pub redraw_tabline: *mut bool,
    pub skip_cursor_fix: *const bool,
    pub skip_update_topline: *mut bool,
    pub msg_scrolled: *const i32,
    pub tab_max: *const i64,
    pub restart_edit: *mut i32,
    pub mode_displayed: *const bool,
    pub diff_scrollbind: *mut bool,
    pub cmdline_win: *mut *mut c_void,
    pub window_option: *mut i64,

    pub equal_always: *const i32,
    pub split_modifiers: *const i32,
    pub first_buffer: *mut *mut c_void,
    pub cmdwin_old_win: *mut *mut c_void,
    pub cmdwin_result: *mut i32,
    pub switchbuf_flags: *const u32,
    pub tab_modifier: *mut i32,
    pub redrawing_disabled: *mut i32,
    pub cmdwin_buffer: *mut *mut c_void,
    pub autocmd_busy: *const bool,
    pub message_row: *mut i32,
    pub ruler: *const i32,
    pub empty_option: *mut u8,
    pub tag_preview: *mut i32,
    pub postponed_split: *mut i32,
    pub mouse_row: *const i32,
    pub mouse_col: *const i32,
    pub start_of_line: *const i32,
    pub readonly_mode: *const bool,
    pub text_host: *const crate::value::expression::text::TextHost,
    pub message_scroll: *mut i32,
    pub message_silent: *mut i32,
    pub file_ignore_case: *const i32,
    pub need_fileinfo: *mut bool,

    pub visual_reselect: *mut i32,
    pub swap_action: *mut i32,
    pub buffer_interrupt: *const bool,
    pub buffer_cpoptions: *mut *mut u8,
    pub no_wait_return: *mut i32,
    pub marks_host: *const crate::value::marks::MarkHost,
    pub buffer_no_enter: *mut i32,
    pub buffer_no_leave: *mut i32,
    pub message_wait_return: *const bool,

    pub message_column: *const i32,
    pub ex_no_reprint: *mut bool,
}
#[repr(C)]
pub(crate) struct BufferRef {
    pub(crate) buffer: *mut c_void,
    pub(crate) number: i32,
    pub(crate) free_count: i32,
}
#[repr(C)]
pub(crate) struct ApiError {
    kind: i32,
    message: *mut u8,
}
macro_rules! export {
    ($symbol:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Borrowed editor objects and value arguments satisfy the pinned C contract.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $symbol($($arg: $ty,)* host: *const WindowHost) -> $ret {
            unsafe { $kernel(&*host, $($arg),*) }
        }
    };
    (internal $helper:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Borrowed editor objects and value arguments satisfy the pinned C contract.
        pub(crate) unsafe fn $helper($($arg: $ty,)* host: *const WindowHost) -> $ret {
            unsafe { $kernel(&*host, $($arg),*) }
        }
    };
    (entry $c_name:literal, $entry:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains Neovim's C window entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret {
            unsafe { $kernel(&eval_retired::REOVIM_WINDOW_HOST.0, $($arg),*) }
        }
    };
    (entry $c_name:literal, $entry:ident, $helper:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Borrowed editor objects and value arguments satisfy the pinned C contract.
        #[allow(clippy::too_many_arguments)]
        pub(crate) unsafe fn $helper($($arg: $ty,)* host: *const WindowHost) -> $ret {
            unsafe { $kernel(&*host, $($arg),*) }
        }
        /// # Safety
        /// Retains Neovim's C window entry point contract.
        #[allow(clippy::too_many_arguments)]
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret {
            unsafe { $kernel(&eval_retired::REOVIM_WINDOW_HOST.0, $($arg),*) }
        }
    };
    (entry_custom $c_name:literal, $entry:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:block) => {
        /// # Safety
        /// Retains Neovim's C window entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret {
            unsafe { $body }
        }
    };
}
unsafe fn field<T>(p: *mut c_void, o: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(o).cast() }
}
unsafe fn load<T: Copy>(p: *mut c_void, o: usize) -> T {
    unsafe { ptr::read(field(p, o)) }
}
unsafe fn number(h: &WindowHost, v: *mut Value) -> i64 {
    unsafe {
        let mut error = false;
        reovim_tv_get_number_chk(h.values, v, &mut error)
    }
}
unsafe fn checked(h: &WindowHost, v: *mut Value) -> i64 {
    unsafe { reovim_tv_get_number_chk(h.values, v, ptr::null_mut()) }
}
unsafe fn first(h: &WindowHost, tp: *mut c_void) -> *mut c_void {
    unsafe {
        if tp == *h.current_tab {
            *h.first_win
        } else {
            load(tp, crate::value::window::TAB_FIRST)
        }
    }
}
unsafe fn win_has_winnr(h: &WindowHost, wp: *mut c_void, tp: *mut c_void) -> bool {
    unsafe {
        wp == if tp == *h.current_tab {
            *h.current_win
        } else {
            load(tp, crate::value::window::TAB_CURRENT)
        } || (!load::<bool>(wp, crate::value::window::WIN_HIDE)
            && load::<bool>(wp, crate::value::window::WIN_FOCUSABLE))
    }
}
export!(reovim_win_has_winnr,win_has_winnr,(wp:*mut c_void,tp:*mut c_void)->bool);
unsafe fn win_getid(h: &WindowHost, args: *mut Value) -> i32 {
    unsafe {
        if (*args).kind == UNKNOWN {
            return load(*h.current_win, crate::value::window::WIN_HANDLE);
        }
        let mut n = number(h, args) as i32;
        if n <= 0 {
            return 0;
        }
        let mut tp = *h.current_tab;
        if (*args.add(1)).kind != UNKNOWN {
            let mut tabnr = number(h, args.add(1)) as i32;
            tp = *h.first_tab;
            while !tp.is_null() {
                tabnr -= 1;
                if tabnr == 0 {
                    break;
                }
                tp = load(tp, crate::value::window::TAB_NEXT)
            }
            if tp.is_null() {
                return -1;
            }
        }
        let mut wp = first(h, tp);
        while !wp.is_null() {
            n -= i32::from(win_has_winnr(h, wp, tp));
            if n == 0 {
                return load(wp, crate::value::window::WIN_HANDLE);
            }
            wp = load(wp, crate::value::window::WIN_NEXT)
        }
        0
    }
}
export!(reovim_win_getid,win_getid,(args:*mut Value)->i32);
unsafe fn win_id2wp_tp(h: &WindowHost, id: i32, tpp: *mut *mut c_void) -> *mut c_void {
    unsafe {
        let mut tp = *h.first_tab;
        while !tp.is_null() {
            let mut wp = first(h, tp);
            while !wp.is_null() {
                if load::<i32>(wp, crate::value::window::WIN_HANDLE) == id {
                    if !tpp.is_null() {
                        *tpp = tp
                    }
                    return wp;
                }
                wp = load(wp, crate::value::window::WIN_NEXT)
            }
            tp = load(tp, crate::value::window::TAB_NEXT)
        }
        ptr::null_mut()
    }
}
export!(reovim_win_id2wp_tp,win_id2wp_tp,(id:i32,tpp:*mut *mut c_void)->*mut c_void);
unsafe fn win_id2wp(h: &WindowHost, id: i32) -> *mut c_void {
    unsafe { win_id2wp_tp(h, id, ptr::null_mut()) }
}
export!(reovim_win_id2wp,win_id2wp,(id:i32)->*mut c_void);
unsafe fn win_id2win(h: &WindowHost, args: *mut Value) -> i32 {
    unsafe {
        let id = number(h, args) as i32;
        let mut n = 1;
        let tp = *h.current_tab;
        let mut wp = first(h, tp);
        while !wp.is_null() {
            let visible = win_has_winnr(h, wp, tp);
            if load::<i32>(wp, crate::value::window::WIN_HANDLE) == id {
                return if visible { n } else { 0 };
            }
            n += i32::from(visible);
            wp = load(wp, crate::value::window::WIN_NEXT)
        }
        0
    }
}
export!(reovim_win_id2win,win_id2win,(args:*mut Value)->i32);
unsafe fn win_id2tabwin(h: &WindowHost, args: *mut Value, ret: *mut Value) {
    unsafe {
        let id = number(h, args) as i32;
        let (mut tab, mut win) = (1, 1);
        win_get_tabwin(h, id, &mut tab, &mut win);
        let l = reovim_tv_list_alloc_ret(h.values, ret, 2);
        reovim_tv_list_append_number(h.values, l, i64::from(tab));
        reovim_tv_list_append_number(h.values, l, i64::from(win));
    }
}
export!(reovim_win_id2tabwin,win_id2tabwin,(args:*mut Value,ret:*mut Value)->());
unsafe fn win_findbuf(h: &WindowHost, args: *mut Value, list: *mut List) {
    unsafe {
        let n = number(h, args) as i32;
        let mut tp = *h.first_tab;
        while !tp.is_null() {
            let mut wp = first(h, tp);
            while !wp.is_null() {
                let buf = load(wp, crate::value::window::WIN_BUFFER);
                if load::<i32>(buf, crate::value::window::BUF_NUMBER) == n {
                    reovim_tv_list_append_number(
                        h.values,
                        list,
                        i64::from(load::<i32>(wp, crate::value::window::WIN_HANDLE)),
                    );
                }
                wp = load(wp, crate::value::window::WIN_NEXT)
            }
            tp = load(tp, crate::value::window::TAB_NEXT)
        }
    }
}
export!(reovim_win_findbuf,win_findbuf,(args:*mut Value,list:*mut List)->());
unsafe fn find_win_by_nr(h: &WindowHost, arg: *mut Value, mut tp: *mut c_void) -> *mut c_void {
    unsafe {
        let mut nr = checked(h, arg) as i32;
        if nr < 0 {
            return ptr::null_mut();
        }
        if nr == 0 {
            return *h.current_win;
        }
        if tp.is_null() {
            tp = *h.current_tab
        }
        let mut wp = first(h, tp);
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
unsafe fn find_win_by_nr_or_id(h: &WindowHost, arg: *mut Value) -> *mut c_void {
    unsafe {
        if checked(h, arg) as i32 >= 1000 {
            win_id2wp(h, number(h, arg) as i32)
        } else {
            find_win_by_nr(h, arg, ptr::null_mut())
        }
    }
}
export!(reovim_find_win_by_nr_or_id,find_win_by_nr_or_id,(arg:*mut Value)->*mut c_void);
unsafe fn find_tabwin(h: &WindowHost, w: *mut Value, t: *mut Value) -> *mut c_void {
    unsafe {
        if (*w).kind == UNKNOWN {
            return *h.current_win;
        }
        let tp = if (*t).kind == UNKNOWN {
            *h.current_tab
        } else {
            let n = number(h, t) as i32;
            if n < 0 {
                ptr::null_mut()
            } else {
                find_tabpage(h, n)
            }
        };
        if tp.is_null() {
            ptr::null_mut()
        } else {
            find_win_by_nr(h, w, tp)
        }
    }
}
export!(reovim_find_tabwin,find_tabwin,(w:*mut Value,t:*mut Value)->*mut c_void);
unsafe fn get_framelayout(h: &WindowHost, fr: *mut c_void, l: *mut List, outer: bool) {
    unsafe {
        if fr.is_null() {
            return;
        }
        let target = if outer {
            l
        } else {
            let inner = reovim_tv_list_alloc(h.values, 2);
            reovim_tv_list_append_list(h.values, l, inner);
            inner
        };
        let layout = load::<u8>(fr, crate::value::window::FRAME_LAYOUT);
        if layout == 0 {
            let wp = load::<*mut c_void>(fr, crate::value::window::FRAME_WIN);
            if !wp.is_null() {
                reovim_tv_list_append_string(h.values, target, c"leaf".as_ptr().cast(), 4);
                reovim_tv_list_append_number(
                    h.values,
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
            reovim_tv_list_append_string(h.values, target, label.as_ptr().cast(), 3);
            let children = reovim_tv_list_alloc(h.values, -1);
            reovim_tv_list_append_list(h.values, target, children);
            let mut child = load::<*mut c_void>(fr, crate::value::window::FRAME_CHILD);
            while !child.is_null() {
                get_framelayout(h, child, children, false);
                child = load(child, crate::value::window::FRAME_NEXT)
            }
        }
    }
}
export!(reovim_get_framelayout,get_framelayout,(fr:*mut c_void,l:*mut List,outer:bool)->());
pub(super) use crate::autocmd::retired::reovim_autocmd_dispatch_host;
pub(super) use crate::command::ex_cmds_retired::reovim_buffer_command_host;
pub(super) use crate::command::ex_cmds_retired::reovim_write_host;
pub(super) use crate::command::ex_docmd_retired::reovim_ex_navigation_host;
pub(super) use crate::command::ex_docmd_retired::reovim_ex_service_host;
pub(super) use crate::decoration_retired::reovim_decoration_host;
pub(super) use crate::ex_eval::retired::reovim_ex_cleanup_host;
#[cfg(unix)]
use crate::ffi::libc_ext::{getgid, getuid};
use crate::ffi::libc_ext::{qsort, strtol};
pub(super) use crate::ffi::libuv::uv_strerror;
pub(super) use crate::fileio::retired::reovim_file_pattern_host;
pub(super) use crate::fold::retired::reovim_fold_host;
pub(super) use crate::fold::retired::reovim_fold_mutation_host;
pub(super) use crate::fold::retired::reovim_fold_query_host;
pub(super) use crate::foundations::memory_retired::reovim_allocation_host;
pub(super) use crate::input::buffer::retired::reovim_input_buffer_host;
pub(super) use crate::input::complete::retired::reovim_complete_host;
pub(super) use crate::input::edit::retired::reovim_insert_motion_host;
pub(super) use crate::input::mapping::retired::reovim_mapping_host;
pub(super) use crate::input::os::retired::reovim_os_input_host;
pub(super) use crate::message::retired::reovim_message_core_host;
pub(super) use crate::regex::reovim_regex_boundary_host;
pub(super) use crate::regex::reovim_regex_host;
pub(super) use crate::startup::globals_retired::need_diff_redraw;
pub(super) use crate::storage::buffer_retired::reovim_storage_buffer_host;
pub(super) use crate::storage::change::retired::reovim_storage_change_host;
pub(super) use crate::storage::change::retired::reovim_storage_notify_host;
pub(super) use crate::storage::undo::retired::reovim_storage_undo_host;
pub(super) use crate::storage::updates::reovim_storage_update_host;
pub(super) use crate::ui::retired::reovim_ui_host;
pub(super) use crate::value::normal_mode::retired::reovim_normal_mode_host;
pub(crate) const BUFFER_FULL_NAME: usize = 160;
pub(crate) use eval_retired::REOVIM_WINDOW_HOST as reovim_window_host;
unsafe fn get_winnr(h: &WindowHost, tp: *mut c_void, arg: *mut Value) -> i32 {
    unsafe {
        let mut nr = 1;
        let mut twin = if tp == *h.current_tab {
            *h.current_win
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
                    twin = if tp == *h.current_tab {
                        *h.last_win
                    } else {
                        load(tp, TAB_LAST)
                    }
                } else if s == b"#" {
                    twin = if tp == *h.current_tab {
                        *h.prev_win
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
                                tp, twin, false, count, h,
                            )
                        }
                        b"k" => {
                            twin = crate::value::window::frame::reovim_win_vert_neighbor(
                                tp, twin, true, count, h,
                            )
                        }
                        b"h" => {
                            twin = crate::value::window::frame::reovim_win_horz_neighbor(
                                tp, twin, true, count, h,
                            )
                        }
                        b"l" => {
                            twin = crate::value::window::frame::reovim_win_horz_neighbor(
                                tp, twin, false, count, h,
                            )
                        }
                        _ => {
                            h.error(0, text);
                            nr = 0
                        }
                    }
                }
            }
        } else if !win_has_winnr(h, twin, tp) {
            nr = 0
        }
        if nr <= 0 {
            return 0;
        }
        nr = 0;
        let mut wp = first(h, tp);
        while !wp.is_null() {
            nr += i32::from(win_has_winnr(h, wp, tp));
            if wp == twin {
                return nr;
            }
            wp = load(wp, crate::value::window::WIN_NEXT)
        }
        0
    }
}
export!(reovim_get_winnr,get_winnr,(tp:*mut c_void,arg:*mut Value)->i32);
unsafe fn dict_nr(h: &WindowHost, d: *mut Dict, key: &CStr, value: i64) {
    unsafe {
        reovim_tv_dict_add_nr(
            h.values,
            d,
            key.as_ptr().cast(),
            key.to_bytes().len(),
            value,
        );
    }
}
unsafe fn get_win_info(h: &WindowHost, wp: *mut c_void, tab: i16, win: i16) -> *mut Dict {
    unsafe {
        let d = reovim_tv_dict_alloc(h.values);
        crate::cursor::viewport::reovim_validate_botline_win(
            wp,
            (&raw const crate::cursor::viewport::retired::reovim_viewport_host),
        );
        dict_nr(h, d, c"tabnr", i64::from(tab));
        dict_nr(h, d, c"winnr", i64::from(win));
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
            dict_nr(h, d, key, i64::from(load::<i32>(wp, off) + add));
        }
        let buf = load(wp, crate::value::window::WIN_BUFFER);
        let quick = h.buffer_type(buf, false);
        dict_nr(
            h,
            d,
            c"bufnr",
            i64::from(load::<i32>(buf, crate::value::window::BUF_NUMBER)),
        );
        dict_nr(
            h,
            d,
            c"textoff",
            i64::from(crate::cursor::viewport::reovim_win_col_off(
                wp,
                (&raw const crate::cursor::viewport::retired::reovim_viewport_host),
            )),
        );
        dict_nr(h, d, c"terminal", i64::from(h.buffer_type(buf, true)));
        dict_nr(h, d, c"quickfix", i64::from(quick));
        dict_nr(
            h,
            d,
            c"loclist",
            i64::from(quick && !load::<*mut c_void>(wp, crate::value::window::WIN_LLIST).is_null()),
        );
        reovim_tv_dict_add_dict(
            h.values,
            d,
            c"variables".as_ptr().cast(),
            9,
            load(wp, crate::value::window::WIN_VARS),
        );
        d
    }
}
export!(reovim_get_win_info,get_win_info,(wp:*mut c_void,tab:i16,win:i16)->*mut Dict);
unsafe fn get_tabpage_info(h: &WindowHost, tp: *mut c_void, index: i32) -> *mut Dict {
    unsafe {
        let d = reovim_tv_dict_alloc(h.values);
        dict_nr(h, d, c"tabnr", i64::from(index));
        let l = reovim_tv_list_alloc(h.values, -2);
        let mut wp = first(h, tp);
        while !wp.is_null() {
            reovim_tv_list_append_number(
                h.values,
                l,
                i64::from(load::<i32>(wp, crate::value::window::WIN_HANDLE)),
            );
            wp = load(wp, crate::value::window::WIN_NEXT)
        }
        reovim_tv_dict_add_list(h.values, d, c"windows".as_ptr().cast(), 7, l);
        reovim_tv_dict_add_dict(
            h.values,
            d,
            c"variables".as_ptr().cast(),
            9,
            load(tp, crate::value::window::TAB_VARS),
        );
        d
    }
}
export!(reovim_get_tabpage_info,get_tabpage_info,(tp:*mut c_void,index:i32)->*mut Dict);
unsafe fn f_gettabinfo(h: &WindowHost, a: *mut Value, r: *mut Value, _d: *mut c_void) {
    unsafe {
        let list = reovim_tv_list_alloc_ret(h.values, r, if (*a).kind == UNKNOWN { 1 } else { -2 });
        let target = if (*a).kind == UNKNOWN {
            ptr::null_mut()
        } else {
            let t = find_tabpage(h, checked(h, a) as i32);
            if t.is_null() {
                return;
            }
            t
        };
        let mut tp = *h.first_tab;
        let mut nr = 0;
        while !tp.is_null() {
            nr += 1;
            if target.is_null() || target == tp {
                let d = get_tabpage_info(h, tp, nr);
                reovim_tv_list_append_dict(h.values, list, d);
                if !target.is_null() {
                    return;
                }
            }
            tp = load(tp, crate::value::window::TAB_NEXT)
        }
    }
}
export!(reovim_f_gettabinfo,f_gettabinfo,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_getwininfo(h: &WindowHost, a: *mut Value, r: *mut Value, _d: *mut c_void) {
    unsafe {
        let list = reovim_tv_list_alloc_ret(h.values, r, -2);
        let target = if (*a).kind == UNKNOWN {
            None
        } else {
            Some(number(h, a) as i32)
        };
        let mut tp = *h.first_tab;
        let mut tab = 0i16;
        while !tp.is_null() {
            tab = tab.wrapping_add(1);
            let mut win = 0i16;
            let mut wp = first(h, tp);
            while !wp.is_null() {
                let visible = win_has_winnr(h, wp, tp);
                win = win.wrapping_add(i16::from(visible));
                if target.is_none_or(|id| load::<i32>(wp, crate::value::window::WIN_HANDLE) == id) {
                    let d = get_win_info(h, wp, tab, if visible { win } else { 0 });
                    reovim_tv_list_append_dict(h.values, list, d);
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
unsafe fn f_tabpagenr(h: &WindowHost, a: *mut Value, r: *mut Value, _d: *mut c_void) {
    unsafe {
        let n = if (*a).kind == UNKNOWN {
            tabpage_index(h, *h.current_tab)
        } else {
            let mut buffer = [0u8; 65];
            let text =
                crate::value::typval_retired::reovim_value_string(a, buffer.as_mut_ptr(), true);
            if text.is_null() {
                0
            } else {
                match CStr::from_ptr(text.cast()).to_bytes() {
                    b"$" => tabpage_index(h, ptr::null_mut()) - 1,
                    b"#" => {
                        if frame::valid_tabpage(h, *LAST_TAB) {
                            tabpage_index(h, *LAST_TAB)
                        } else {
                            0
                        }
                    }
                    _ => {
                        h.error(0, text);
                        0
                    }
                }
            }
        };
        (*r).data.number = i64::from(n)
    }
}
export!(reovim_f_tabpagenr,f_tabpagenr,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_tabpagewinnr(h: &WindowHost, a: *mut Value, r: *mut Value, _d: *mut c_void) {
    unsafe {
        let tp = find_tabpage(h, number(h, a) as i32);
        (*r).data.number = if tp.is_null() {
            0
        } else {
            i64::from(get_winnr(h, tp, a.add(1)))
        }
    }
}
export!(reovim_f_tabpagewinnr,f_tabpagewinnr,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_win_findbuf(h: &WindowHost, a: *mut Value, r: *mut Value, _d: *mut c_void) {
    unsafe {
        let list = reovim_tv_list_alloc_ret(h.values, r, -2);
        win_findbuf(h, a, list)
    }
}
export!(reovim_f_win_findbuf,f_win_findbuf,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_win_getid(h: &WindowHost, a: *mut Value, r: *mut Value, _d: *mut c_void) {
    unsafe { (*r).data.number = i64::from(win_getid(h, a)) }
}
export!(reovim_f_win_getid,f_win_getid,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_win_id2win(h: &WindowHost, a: *mut Value, r: *mut Value, _d: *mut c_void) {
    unsafe { (*r).data.number = i64::from(win_id2win(h, a)) }
}
export!(reovim_f_win_id2win,f_win_id2win,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_win_id2tabwin(h: &WindowHost, a: *mut Value, r: *mut Value, _d: *mut c_void) {
    unsafe { win_id2tabwin(h, a, r) }
}
export!(reovim_f_win_id2tabwin,f_win_id2tabwin,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_win_gotoid(h: &WindowHost, a: *mut Value, r: *mut Value, _d: *mut c_void) {
    unsafe {
        let id = number(h, a) as i32;
        if load::<i32>(*h.current_win, crate::value::window::WIN_HANDLE) == id {
            (*r).data.number = 1;
            return;
        }
        if h.locked() {
            return;
        }
        let mut tp = ptr::null_mut();
        let wp = win_id2wp_tp(h, id, &mut tp);
        if !wp.is_null() {
            if *h.visual_active
                && load::<*mut c_void>(wp, crate::value::window::WIN_BUFFER) != *h.current_buf
            {
                crate::value::window::eval_retired::end_visual_mode()
            }
            crate::value::window::frame::reovim_goto_tabpage_win(tp, wp, h);
            (*r).data.number = 1;
        }
    }
}
export!(reovim_f_win_gotoid,f_win_gotoid,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn drag(h: &WindowHost, a: *mut Value, r: *mut Value, status: bool) {
    unsafe {
        (*r).data.number = 0;
        let wp = find_win_by_nr_or_id(h, a);
        if wp.is_null() || load::<bool>(wp, crate::value::window::WIN_FLOATING) {
            return;
        }
        if !tabpage_win_valid(h, *h.current_tab, wp) {
            h.error(1, ptr::null());
            return;
        }
        let offset = number(h, a.add(1)) as i32;
        if status {
            frame::win_drag_status_line(h, wp, offset);
        } else {
            frame::win_drag_vsep_line(h, wp, offset);
        }
        (*r).data.number = 1;
    }
}
unsafe fn f_win_move_separator(h: &WindowHost, a: *mut Value, r: *mut Value, _d: *mut c_void) {
    unsafe { drag(h, a, r, false) }
}
export!(reovim_f_win_move_separator,f_win_move_separator,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_win_move_statusline(h: &WindowHost, a: *mut Value, r: *mut Value, _d: *mut c_void) {
    unsafe { drag(h, a, r, true) }
}
export!(reovim_f_win_move_statusline,f_win_move_statusline,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_win_screenpos(h: &WindowHost, a: *mut Value, r: *mut Value, _d: *mut c_void) {
    unsafe {
        let list = reovim_tv_list_alloc_ret(h.values, r, 2);
        let wp = find_win_by_nr_or_id(h, a);
        for offset in [crate::value::window::WIN_ROW, crate::value::window::WIN_COL] {
            reovim_tv_list_append_number(
                h.values,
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
unsafe fn f_win_gettype(h: &WindowHost, a: *mut Value, r: *mut Value, _d: *mut c_void) {
    unsafe {
        (*r).kind = STRING;
        (*r).data.string = ptr::null_mut();
        let wp = if (*a).kind == UNKNOWN {
            *h.current_win
        } else {
            find_win_by_nr_or_id(h, a)
        };
        let label = if wp.is_null() {
            Some(c"unknown")
        } else if crate::value::window::eval_retired::reovim_window_aucmd(wp) {
            Some(c"autocmd")
        } else if load::<i32>(wp, crate::value::window::WIN_PREVIEW) != 0 {
            Some(c"preview")
        } else if load::<bool>(wp, crate::value::window::WIN_FLOATING) {
            Some(c"popup")
        } else if wp == *h.command_win {
            Some(c"command")
        } else if h.buffer_type(load(wp, crate::value::window::WIN_BUFFER), false) {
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
            (*r).data.string = duplicate(&*h.values, s.as_ptr().cast(), s.to_bytes().len())
        }
    }
}
export!(reovim_f_win_gettype,f_win_gettype,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn window_number(h: &WindowHost, a: *mut Value, r: *mut Value, offset: usize, buffer: bool) {
    unsafe {
        let wp = find_win_by_nr_or_id(h, a);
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
unsafe fn f_winbufnr(h: &WindowHost, a: *mut Value, r: *mut Value, _d: *mut c_void) {
    unsafe { window_number(h, a, r, crate::value::window::BUF_NUMBER, true) }
}
export!(reovim_f_winbufnr,f_winbufnr,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_winheight(h: &WindowHost, a: *mut Value, r: *mut Value, _d: *mut c_void) {
    unsafe { window_number(h, a, r, crate::value::window::WIN_VIEW_HEIGHT, false) }
}
export!(reovim_f_winheight,f_winheight,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_winwidth(h: &WindowHost, a: *mut Value, r: *mut Value, _d: *mut c_void) {
    unsafe { window_number(h, a, r, crate::value::window::WIN_VIEW_WIDTH, false) }
}
export!(reovim_f_winwidth,f_winwidth,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_wincol(h: &WindowHost, _a: *mut Value, r: *mut Value, _d: *mut c_void) {
    unsafe {
        crate::cursor::viewport::reovim_validate_cursor(
            *h.current_win,
            (&raw const crate::cursor::viewport::retired::reovim_viewport_host),
        );
        (*r).data.number =
            i64::from(load::<i32>(*h.current_win, crate::value::window::WIN_WCOL) + 1)
    }
}
export!(reovim_f_wincol,f_wincol,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_winline(h: &WindowHost, _a: *mut Value, r: *mut Value, _d: *mut c_void) {
    unsafe {
        crate::cursor::viewport::reovim_validate_cursor(
            *h.current_win,
            (&raw const crate::cursor::viewport::retired::reovim_viewport_host),
        );
        (*r).data.number =
            i64::from(load::<i32>(*h.current_win, crate::value::window::WIN_WROW) + 1)
    }
}
export!(reovim_f_winline,f_winline,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_winnr(h: &WindowHost, a: *mut Value, r: *mut Value, _d: *mut c_void) {
    unsafe { (*r).data.number = i64::from(get_winnr(h, *h.current_tab, a)) }
}
export!(reovim_f_winnr,f_winnr,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_winlayout(h: &WindowHost, a: *mut Value, r: *mut Value, _d: *mut c_void) {
    unsafe {
        let l = reovim_tv_list_alloc_ret(h.values, r, 2);
        let tp = if (*a).kind == UNKNOWN {
            *h.current_tab
        } else {
            find_tabpage(h, number(h, a) as i32)
        };
        if !tp.is_null() {
            get_framelayout(h, load(tp, crate::value::window::TAB_FRAME), l, true)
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
    text.push_str(unsafe { core::str::from_utf8_unchecked(&digits[start..]) });
}
unsafe fn f_winrestcmd(h: &WindowHost, _a: *mut Value, r: *mut Value, _d: *mut c_void) {
    unsafe {
        let mut text = String::new();
        let mut n = 1;
        let mut wp = *h.first_win;
        while !wp.is_null() {
            if win_has_winnr(h, wp, *h.current_tab) {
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
        (*r).data.string = duplicate(&*h.values, text.as_ptr(), text.len());
    }
}
export!(reovim_f_winrestcmd,f_winrestcmd,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_winsaveview(h: &WindowHost, _a: *mut Value, r: *mut Value, _d: *mut c_void) {
    unsafe {
        reovim_tv_dict_alloc_ret(h.values, r);
        let d = (*r).data.dict;
        let p = load::<crate::value::mbyte::Position>(*h.current_win, h.win_cursor);
        dict_nr(h, d, c"lnum", i64::from(p.line));
        dict_nr(h, d, c"col", i64::from(p.col));
        dict_nr(h, d, c"coladd", i64::from(p.extra));
        crate::cursor::viewport::reovim_update_curswant(
            (&raw const crate::cursor::viewport::retired::reovim_viewport_host),
        );
        for (key, o) in [
            (c"curswant", crate::value::window::WIN_CURSWANT),
            (c"topline", crate::value::window::WIN_TOPLINE),
            (c"topfill", crate::value::window::WIN_TOPFILL),
            (c"leftcol", crate::value::window::WIN_LEFTCOL),
            (c"skipcol", crate::value::window::WIN_SKIPCOL),
        ] {
            dict_nr(h, d, key, i64::from(load::<i32>(*h.current_win, o)))
        }
    }
}
export!(reovim_f_winsaveview,f_winsaveview,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_winrestview(h: &WindowHost, a: *mut Value, _r: *mut Value, _d: *mut c_void) {
    unsafe {
        if h.check_dict(a, 0) == 0 {
            return;
        }
        let d = (*a).data.dict;
        let w = *h.current_win;
        for (key, o) in [
            (c"lnum", h.win_cursor),
            (
                c"col",
                h.win_cursor + core::mem::offset_of!(crate::value::mbyte::Position, col),
            ),
            (
                c"coladd",
                h.win_cursor + core::mem::offset_of!(crate::value::mbyte::Position, extra),
            ),
            (c"curswant", crate::value::window::WIN_CURSWANT),
            (c"topline", crate::value::window::WIN_TOPLINE),
            (c"topfill", crate::value::window::WIN_TOPFILL),
            (c"leftcol", crate::value::window::WIN_LEFTCOL),
            (c"skipcol", crate::value::window::WIN_SKIPCOL),
        ] {
            let item = reovim_tv_dict_find(
                h.values,
                d,
                key.as_ptr().cast(),
                key.to_bytes().len() as isize,
            );
            if !item.is_null() {
                let n = number(h, ptr::addr_of_mut!((*item).value)) as i32;
                if key == c"topline" {
                    crate::cursor::viewport::reovim_set_topline(
                        w,
                        n,
                        (&raw const crate::cursor::viewport::retired::reovim_viewport_host),
                    )
                } else {
                    *field::<i32>(w, o) = n;
                    if key == c"curswant" {
                        *field::<i32>(w, crate::value::window::WIN_SET_CURSWANT) = 0
                    }
                }
            }
        }
        crate::cursor::reovim_check_cursor(*h.current_win, crate::host_tables::cursor());
        win_new_height(
            h,
            *h.current_win,
            load(*h.current_win, crate::value::window::WIN_HEIGHT),
        );
        win_new_width(
            h,
            *h.current_win,
            load(*h.current_win, crate::value::window::WIN_WIDTH),
        );
        crate::cursor::viewport::reovim_changed_window_setting(
            *h.current_win,
            (&raw const crate::cursor::viewport::retired::reovim_viewport_host),
        );
        let max = load::<i32>(*h.current_buf, crate::value::window::BUF_LINES);
        let top = field::<i32>(*h.current_win, crate::value::window::WIN_TOPLINE);
        if *top <= 0 {
            *top = 1
        }
        if *top > max {
            *top = max
        }
        crate::cursor::viewport::reovim_check_topfill(
            *h.current_win,
            true,
            (&raw const crate::cursor::viewport::retired::reovim_viewport_host),
        );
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
    h: &WindowHost,
    s: *mut SwitchWin,
    w: *mut c_void,
    t: *mut c_void,
    no_display: bool,
) -> i32 {
    unsafe {
        ptr::write_bytes(s, 0, 1);
        (*s).window = *h.current_win;
        if w == *h.current_win {
            (*s).same = true
        } else {
            (*s).visual = *h.visual_active;
            *h.visual_active = false
        }
        if !t.is_null() {
            (*s).tab = *h.current_tab;
            if no_display {
                unuse_tabpage(h, *h.current_tab);
                use_tabpage(h, t)
            } else {
                crate::value::window::frame::reovim_goto_tabpage_tp(t, false, false, h)
            }
        }
        if !tabpage_win_valid(h, *h.current_tab, w) {
            return 0;
        }
        *h.current_win = w;
        *h.current_buf = load(w, crate::value::window::WIN_BUFFER);
        1
    }
}
export!(reovim_switch_win_noblock,switch_win_noblock,(s:*mut SwitchWin,w:*mut c_void,t:*mut c_void,no_display:bool)->i32);
unsafe fn switch_win(
    h: &WindowHost,
    s: *mut SwitchWin,
    w: *mut c_void,
    t: *mut c_void,
    no_display: bool,
) -> i32 {
    unsafe {
        crate::value::window::eval_retired::reovim_window_block(true);
        switch_win_noblock(h, s, w, t, no_display)
    }
}
export!(reovim_switch_win,switch_win,(s:*mut SwitchWin,w:*mut c_void,t:*mut c_void,no_display:bool)->i32);
unsafe fn restore_win_noblock(h: &WindowHost, s: *mut SwitchWin, no_display: bool) {
    unsafe {
        if !(*s).tab.is_null() && frame::valid_tabpage(h, (*s).tab) {
            if no_display {
                let saved = load::<*mut c_void>(*h.current_tab, crate::value::window::TAB_CURRENT);
                unuse_tabpage(h, *h.current_tab);
                *field::<*mut c_void>(*h.current_tab, crate::value::window::TAB_CURRENT) = saved;
                use_tabpage(h, (*s).tab)
            } else {
                crate::value::window::frame::reovim_goto_tabpage_tp((*s).tab, false, false, h)
            }
        }
        if !(*s).same {
            *h.visual_active = (*s).visual
        }
        if tabpage_win_valid(h, *h.current_tab, (*s).window) {
            *h.current_win = (*s).window;
            *h.current_buf = load(*h.current_win, crate::value::window::WIN_BUFFER)
        }
    }
}
export!(reovim_restore_win_noblock,restore_win_noblock,(s:*mut SwitchWin,no_display:bool)->());
unsafe fn restore_win(h: &WindowHost, s: *mut SwitchWin, no_display: bool) {
    unsafe {
        restore_win_noblock(h, s, no_display);
        crate::value::window::eval_retired::reovim_window_block(false)
    }
}
export!(reovim_restore_win,restore_win,(s:*mut SwitchWin,no_display:bool)->());
unsafe fn win_execute_before(
    h: &WindowHost,
    args: *mut c_void,
    wp: *mut c_void,
    tp: *mut c_void,
) -> bool {
    use crate::value::mbyte::Position;
    unsafe {
        *field::<*mut c_void>(args, EXEC_WIN) = wp;
        *field::<Position>(args, EXEC_POS) = load(wp, h.win_cursor);
        *field::<i32>(args, EXEC_STATUS) = 0;
        *field::<bool>(args, EXEC_ACD) = false;
        *field::<*mut u8>(args, EXEC_SFNAME) = ptr::null_mut();
        let cwd = field::<u8>(args, EXEC_CWD);
        if *h.current_win != wp
            && (!load::<*mut u8>(*h.current_win, crate::value::window::WIN_LOCALDIR).is_null()
                || !load::<*mut u8>(wp, crate::value::window::WIN_LOCALDIR).is_null()
                || (*h.current_tab != tp
                    && (!load::<*mut u8>(*h.current_tab, crate::value::window::TAB_LOCALDIR)
                        .is_null()
                        || !load::<*mut u8>(tp, crate::value::window::TAB_LOCALDIR).is_null()))
                || *h.acd != 0)
        {
            *field::<i32>(args, EXEC_STATUS) = h.dirname(cwd, crate::value::window::PATH_SIZE);
        }
        if load::<i32>(args, EXEC_STATUS) == 1 && *h.acd != 0 {
            let short = load::<*mut u8>(*h.current_buf, crate::value::window::BUF_SFNAME);
            if !short.is_null()
                && load::<*mut u8>(*h.current_buf, crate::value::window::BUF_FNAME) == short
            {
                *field::<*mut u8>(args, EXEC_SFNAME) = duplicate(
                    &*h.values,
                    short,
                    CStr::from_ptr(short.cast()).to_bytes().len(),
                );
            }
            h.autochdir();
            let mut autocwd = vec![0u8; crate::value::window::PATH_SIZE];
            if h.dirname(autocwd.as_mut_ptr(), crate::value::window::PATH_SIZE) == 1 {
                *field::<bool>(args, EXEC_ACD) =
                    CStr::from_ptr(cwd.cast()) == CStr::from_ptr(autocwd.as_ptr().cast());
            }
        }
        if switch_win_noblock(h, field(args, EXEC_SWITCH), wp, tp, true) == 1 {
            crate::cursor::reovim_check_cursor(*h.current_win, crate::host_tables::cursor());
            true
        } else {
            false
        }
    }
}
export!(reovim_win_execute_before,win_execute_before,(args:*mut c_void,wp:*mut c_void,tp:*mut c_void)->bool);
unsafe fn win_execute_after(h: &WindowHost, args: *mut c_void) {
    use crate::value::mbyte::Position;
    unsafe {
        restore_win_noblock(h, field(args, EXEC_SWITCH), true);
        let saved = load::<*mut u8>(args, EXEC_SFNAME);
        if load::<bool>(args, EXEC_ACD) {
            crate::allocation::xfree(saved.cast());
            h.autochdir();
        } else if load::<i32>(args, EXEC_STATUS) == 1 {
            h.chdir(field(args, EXEC_CWD));
            if !saved.is_null() {
                crate::allocation::xfree(
                    load::<*mut u8>(*h.current_buf, crate::value::window::BUF_SFNAME).cast(),
                );
                *field::<*mut u8>(*h.current_buf, crate::value::window::BUF_SFNAME) = saved;
                *field::<*mut u8>(*h.current_buf, crate::value::window::BUF_FNAME) = saved;
            }
        }
        let wp = load::<*mut c_void>(args, EXEC_WIN);
        if tabpage_win_valid(h, *h.current_tab, wp) {
            let old = load::<Position>(args, EXEC_POS);
            let now = load::<Position>(wp, h.win_cursor);
            if (old.line, old.col, old.extra) != (now.line, now.col, now.extra) {
                *field::<bool>(wp, crate::value::window::WIN_REDR_STATUS) = true;
            }
        }
        crate::cursor::reovim_check_cursor(*h.current_win, crate::host_tables::cursor());
        if *h.visual_active {
            crate::cursor::reovim_check_pos(*h.current_buf, h.visual, crate::host_tables::cursor())
        }
    }
}
export!(reovim_win_execute_after,win_execute_after,(args:*mut c_void)->());
unsafe fn f_win_execute(h: &WindowHost, a: *mut Value, r: *mut Value, _d: *mut c_void) {
    unsafe {
        (*r).kind = STRING;
        (*r).data.string = ptr::null_mut();
        let id = number(h, a) as i32;
        let mut tp = ptr::null_mut();
        let wp = win_id2wp_tp(h, id, &mut tp);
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
        if win_execute_before(h, args, wp, tp) {
            eval_retired::execute_common(a, r, 1)
        }
        win_execute_after(h, args);
    }
}
export!(reovim_f_win_execute,f_win_execute,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_win_splitmove(h: &WindowHost, a: *mut Value, r: *mut Value, _d: *mut c_void) {
    unsafe {
        let wp = find_win_by_nr_or_id(h, a);
        let target = find_win_by_nr_or_id(h, a.add(1));
        let old = *h.current_win;
        (*r).data.number = -1;
        if wp.is_null()
            || target.is_null()
            || wp == target
            || !tabpage_win_valid(h, *h.current_tab, wp)
            || !tabpage_win_valid(h, *h.current_tab, target)
            || load::<bool>(target, crate::value::window::WIN_FLOATING)
        {
            h.error(2, ptr::null());
            return;
        }
        let mut flags = 0;
        let mut size = 0;
        if (*a.add(2)).kind != UNKNOWN {
            if h.check_dict(a, 2) == 0 {
                return;
            }
            let d = (*a.add(2)).data.dict;
            if reovim_tv_dict_get_number_def(h.values, d, c"vertical".as_ptr().cast(), 0) != 0 {
                flags |= 2
            }
            let item = reovim_tv_dict_find(h.values, d, c"rightbelow".as_ptr().cast(), -1);
            if !item.is_null() {
                flags |= if number(h, ptr::addr_of_mut!((*item).value)) != 0 {
                    0x40
                } else {
                    0x80
                }
            }
            size = reovim_tv_dict_get_number_def(h.values, d, c"size".as_ptr().cast(), 0) as i32;
        }
        if crate::value::window::eval_retired::reovim_window_aucmd(wp)
            || h.locked()
            || crate::value::window::frame::reovim_check_split_disallowed(wp, h) == 0
        {
            return;
        }
        if *h.current_win != target {
            crate::value::window::frame::reovim_win_goto(target, h)
        }
        if *h.current_win == target && tabpage_win_valid(h, *h.current_tab, wp) {
            if crate::value::window::frame::reovim_win_splitmove(wp, size, flags, h) == 1 {
                (*r).data.number = 0
            }
        } else {
            h.error(3, ptr::null())
        }
        if old != *h.current_win && tabpage_win_valid(h, *h.current_tab, old) {
            crate::value::window::frame::reovim_win_goto(old, h)
        }
    }
}
export!(reovim_f_win_splitmove,f_win_splitmove,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_getcmdwintype(h: &WindowHost, _a: *mut Value, r: *mut Value, _d: *mut c_void) {
    unsafe {
        (*r).kind = STRING;
        let bytes = [*h.cmdwin_type as u8];
        (*r).data.string = duplicate(&*h.values, bytes.as_ptr(), 1)
    }
}
export!(reovim_f_getcmdwintype,f_getcmdwintype,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_getwinpos(h: &WindowHost, _a: *mut Value, r: *mut Value, _d: *mut c_void) {
    unsafe {
        let l = reovim_tv_list_alloc_ret(h.values, r, 2);
        reovim_tv_list_append_number(h.values, l, -1);
        reovim_tv_list_append_number(h.values, l, -1);
    }
}
export!(reovim_f_getwinpos,f_getwinpos,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_getwinposx(_h: &WindowHost, _a: *mut Value, r: *mut Value, _d: *mut c_void) {
    unsafe { (*r).data.number = -1 }
}
export!(reovim_f_getwinposx,f_getwinposx,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_getwinposy(_h: &WindowHost, _a: *mut Value, r: *mut Value, _d: *mut c_void) {
    unsafe { (*r).data.number = -1 }
}
export!(reovim_f_getwinposy,f_getwinposy,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn tabpage_win_valid(h: &WindowHost, tp: *mut c_void, win: *mut c_void) -> bool {
    unsafe {
        if win.is_null() {
            return false;
        }
        let mut wp = first(h, tp);
        while !wp.is_null() {
            if wp == win {
                return true;
            }
            wp = load(wp, crate::value::window::WIN_NEXT)
        }
        false
    }
}
export!(reovim_tabpage_win_valid,tabpage_win_valid,(tp:*mut c_void,win:*mut c_void)->bool);
unsafe fn win_find_by_handle(h: &WindowHost, id: i32) -> *mut c_void {
    unsafe {
        let mut wp = *h.first_win;
        while !wp.is_null() {
            if load::<i32>(wp, crate::value::window::WIN_HANDLE) == id {
                return wp;
            }
            wp = load(wp, crate::value::window::WIN_NEXT)
        }
        ptr::null_mut()
    }
}
export!(reovim_win_find_by_handle,win_find_by_handle,(id:i32)->*mut c_void);
unsafe fn win_count(h: &WindowHost) -> i32 {
    unsafe {
        let mut n = 0;
        let mut wp = *h.first_win;
        while !wp.is_null() {
            n += 1;
            wp = load(wp, crate::value::window::WIN_NEXT)
        }
        n
    }
}
export!(reovim_win_count,win_count,()->i32);
unsafe fn one_window(h: &WindowHost, win: *mut c_void, tp: *mut c_void) -> bool {
    unsafe {
        let first = if tp.is_null() {
            *h.first_win
        } else {
            load(tp, crate::value::window::TAB_FIRST)
        };
        let next = load::<*mut c_void>(win, crate::value::window::WIN_NEXT);
        first == win && (next.is_null() || load::<bool>(next, crate::value::window::WIN_FLOATING))
    }
}
export!(reovim_one_window,one_window,(win:*mut c_void,tp:*mut c_void)->bool);
unsafe fn frame2win(_h: &WindowHost, mut fr: *mut c_void) -> *mut c_void {
    unsafe {
        loop {
            let wp = load::<*mut c_void>(fr, crate::value::window::FRAME_WIN);
            if !wp.is_null() {
                return wp;
            }
            fr = load(fr, crate::value::window::FRAME_CHILD)
        }
    }
}
export!(reovim_frame2win,frame2win,(fr:*mut c_void)->*mut c_void);
unsafe fn frame_has_win(fr: *mut c_void, wp: *mut c_void) -> bool {
    unsafe {
        if load::<u8>(fr, crate::value::window::FRAME_LAYOUT) == 0 {
            return load::<*mut c_void>(fr, crate::value::window::FRAME_WIN) == wp;
        }
        let mut child = load::<*mut c_void>(fr, crate::value::window::FRAME_CHILD);
        while !child.is_null() {
            if frame_has_win(child, wp) {
                return true;
            }
            child = load(child, crate::value::window::FRAME_NEXT)
        }
        false
    }
}
unsafe fn frame_has_win_host(_h: &WindowHost, fr: *mut c_void, wp: *mut c_void) -> bool {
    unsafe { frame_has_win(fr, wp) }
}
export!(reovim_frame_has_win,frame_has_win_host,(fr:*mut c_void,wp:*mut c_void)->bool);
unsafe fn is_bottom_win(_h: &WindowHost, wp: *mut c_void) -> bool {
    unsafe {
        let mut fr = load::<*mut c_void>(wp, crate::value::window::WIN_FRAME);
        loop {
            let parent = load::<*mut c_void>(fr, crate::value::window::FRAME_PARENT);
            if parent.is_null() {
                return true;
            }
            if load::<u8>(parent, crate::value::window::FRAME_LAYOUT) == 2
                && !load::<*mut c_void>(fr, crate::value::window::FRAME_NEXT).is_null()
            {
                return false;
            }
            fr = parent
        }
    }
}
export!(reovim_is_bottom_win,is_bottom_win,(wp:*mut c_void)->bool);
unsafe fn fixed_frame<const HEIGHT: bool>(fr: *mut c_void) -> bool {
    let height = HEIGHT;
    unsafe {
        let wp = load::<*mut c_void>(fr, crate::value::window::FRAME_WIN);
        if !wp.is_null() {
            return load::<i32>(
                wp,
                if height {
                    crate::value::window::WIN_FIXHEIGHT
                } else {
                    WIN_FIXWIDTH
                },
            ) != 0;
        }
        let any = load::<u8>(fr, crate::value::window::FRAME_LAYOUT) == if height { 1 } else { 2 };
        let mut child = load::<*mut c_void>(fr, crate::value::window::FRAME_CHILD);
        while !child.is_null() {
            let fixed = fixed_frame::<HEIGHT>(child);
            if fixed == any {
                return any;
            }
            child = load(child, crate::value::window::FRAME_NEXT)
        }
        !any
    }
}
unsafe fn frame_fixed_height(_h: &WindowHost, fr: *mut c_void) -> bool {
    unsafe { fixed_frame::<true>(fr) }
}
export!(reovim_frame_fixed_height,frame_fixed_height,(fr:*mut c_void)->bool);
unsafe fn frame_fixed_width(_h: &WindowHost, fr: *mut c_void) -> bool {
    unsafe { fixed_frame::<false>(fr) }
}
export!(reovim_frame_fixed_width,frame_fixed_width,(fr:*mut c_void)->bool);
unsafe fn frame_fix_width(_h: &WindowHost, wp: *mut c_void) {
    unsafe {
        *field::<i32>(
            load(wp, crate::value::window::WIN_FRAME),
            crate::value::window::FRAME_WIDTH,
        ) = load::<i32>(wp, crate::value::window::WIN_WIDTH)
            + load::<i32>(wp, crate::value::window::WIN_VSEP)
    }
}
export!(reovim_frame_fix_width,frame_fix_width,(wp:*mut c_void)->());
unsafe fn frame_fix_height(_h: &WindowHost, wp: *mut c_void) {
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
unsafe fn unuse_tabpage(h: &WindowHost, tp: *mut c_void) {
    unsafe {
        for (offset, value) in [
            (crate::value::window::TAB_FRAME, *h.topframe),
            (crate::value::window::TAB_FIRST, *h.first_win),
            (TAB_LAST, *h.last_win),
            (crate::value::window::TAB_CURRENT, *h.current_win),
        ] {
            *field::<*mut c_void>(tp, offset) = value
        }
    }
}
export!(reovim_unuse_tabpage,unuse_tabpage,(tp:*mut c_void)->());
unsafe fn use_tabpage(h: &WindowHost, tp: *mut c_void) {
    unsafe {
        *h.current_tab = tp;
        *h.topframe = load(tp, crate::value::window::TAB_FRAME);
        *h.first_win = load(tp, crate::value::window::TAB_FIRST);
        *h.last_win = load(tp, TAB_LAST);
        *h.current_win = load(tp, crate::value::window::TAB_CURRENT)
    }
}
export!(reovim_use_tabpage,use_tabpage,(tp:*mut c_void)->());
unsafe fn find_tabpage(h: &WindowHost, n: i32) -> *mut c_void {
    unsafe {
        if n == 0 {
            return *h.current_tab;
        }
        let mut tp = *h.first_tab;
        let mut i = 1;
        while !tp.is_null() && i != n {
            i += 1;
            tp = load(tp, crate::value::window::TAB_NEXT)
        }
        tp
    }
}
export!(reovim_find_tabpage,find_tabpage,(n:i32)->*mut c_void);
unsafe fn tabpage_index(h: &WindowHost, target: *mut c_void) -> i32 {
    unsafe {
        let mut tp = *h.first_tab;
        let mut i = 1;
        while !tp.is_null() && tp != target {
            i += 1;
            tp = load(tp, crate::value::window::TAB_NEXT)
        }
        i
    }
}
export!(reovim_tabpage_index,tabpage_index,(target:*mut c_void)->i32);
unsafe fn win_find_tabpage(h: &WindowHost, target: *mut c_void) -> *mut c_void {
    unsafe {
        let mut tp = *h.first_tab;
        while !tp.is_null() {
            let mut wp = first(h, tp);
            while !wp.is_null() {
                if wp == target {
                    return tp;
                }
                wp = load(wp, crate::value::window::WIN_NEXT)
            }
            tp = load(tp, crate::value::window::TAB_NEXT)
        }
        ptr::null_mut()
    }
}
export!(reovim_win_find_tabpage,win_find_tabpage,(target:*mut c_void)->*mut c_void);
unsafe fn frame_append(_h: &WindowHost, after: *mut c_void, fr: *mut c_void) {
    unsafe {
        let next = load::<*mut c_void>(after, crate::value::window::FRAME_NEXT);
        *field::<*mut c_void>(fr, crate::value::window::FRAME_NEXT) = next;
        *field::<*mut c_void>(after, crate::value::window::FRAME_NEXT) = fr;
        if !next.is_null() {
            *field::<*mut c_void>(next, FRAME_PREV) = fr
        }
        *field::<*mut c_void>(fr, FRAME_PREV) = after
    }
}
export!(reovim_frame_append,frame_append,(after:*mut c_void,fr:*mut c_void)->());
unsafe fn frame_insert(_h: &WindowHost, before: *mut c_void, fr: *mut c_void) {
    unsafe {
        let prev = load::<*mut c_void>(before, FRAME_PREV);
        *field::<*mut c_void>(fr, crate::value::window::FRAME_NEXT) = before;
        *field::<*mut c_void>(fr, FRAME_PREV) = prev;
        *field::<*mut c_void>(before, FRAME_PREV) = fr;
        if !prev.is_null() {
            *field::<*mut c_void>(prev, crate::value::window::FRAME_NEXT) = fr
        } else {
            *field::<*mut c_void>(
                load(fr, crate::value::window::FRAME_PARENT),
                crate::value::window::FRAME_CHILD,
            ) = fr
        }
    }
}
export!(reovim_frame_insert,frame_insert,(before:*mut c_void,fr:*mut c_void)->());
unsafe fn frame_remove(_h: &WindowHost, fr: *mut c_void) {
    unsafe {
        let prev = load::<*mut c_void>(fr, FRAME_PREV);
        let next = load::<*mut c_void>(fr, crate::value::window::FRAME_NEXT);
        if !prev.is_null() {
            *field::<*mut c_void>(prev, crate::value::window::FRAME_NEXT) = next
        } else {
            *field::<*mut c_void>(
                load(fr, crate::value::window::FRAME_PARENT),
                crate::value::window::FRAME_CHILD,
            ) = next
        }
        if !next.is_null() {
            *field::<*mut c_void>(next, FRAME_PREV) = prev
        }
    }
}
export!(reovim_frame_remove,frame_remove,(fr:*mut c_void)->());
unsafe fn set_fraction(_h: &WindowHost, wp: *mut c_void) {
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
unsafe fn lastwin_nofloating(h: &WindowHost, tp: *mut c_void) -> *mut c_void {
    unsafe {
        let mut wp = if tp.is_null() {
            *h.last_win
        } else {
            load(tp, TAB_LAST)
        };
        while load::<bool>(wp, crate::value::window::WIN_FLOATING) {
            wp = load(wp, crate::value::window::WIN_PREV)
        }
        wp
    }
}
export!(reovim_lastwin_nofloating,lastwin_nofloating,(tp:*mut c_void)->*mut c_void);
unsafe fn win_get_tabwin(h: &WindowHost, id: i32, tab: *mut i32, win: *mut i32) {
    unsafe {
        *tab = 0;
        *win = 0;
        let mut tp = *h.first_tab;
        let mut t = 1;
        while !tp.is_null() {
            let mut wp = first(h, tp);
            let mut w = 1;
            while !wp.is_null() {
                let visible = win_has_winnr(h, wp, tp);
                if load::<i32>(wp, crate::value::window::WIN_HANDLE) == id {
                    if visible {
                        *tab = t;
                        *win = w
                    }
                    return;
                }
                w += i32::from(visible);
                wp = load(wp, crate::value::window::WIN_NEXT)
            }
            tp = load(tp, crate::value::window::TAB_NEXT);
            t += 1
        }
    }
}
export!(reovim_win_get_tabwin,win_get_tabwin,(id:i32,tab:*mut i32,win:*mut i32)->());
unsafe fn check_can_set_curbuf_forceit(h: &WindowHost, force: i32) -> bool {
    unsafe {
        if force == 0 && load::<i32>(*h.current_win, crate::value::window::WIN_FIXBUF) != 0 {
            h.error(4, ptr::null());
            false
        } else {
            true
        }
    }
}
export!(reovim_check_can_set_curbuf_forceit,check_can_set_curbuf_forceit,(force:i32)->bool);
unsafe fn check_can_set_curbuf_disabled(h: &WindowHost) -> bool {
    unsafe { check_can_set_curbuf_forceit(h, 0) }
}
export!(reovim_check_can_set_curbuf_disabled,check_can_set_curbuf_disabled,()->bool);
unsafe fn make_snapshot_rec(h: &WindowHost, fr: *mut c_void, out: *mut *mut c_void) {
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
            make_snapshot_rec(h, next, field(copy, crate::value::window::FRAME_NEXT))
        }
        let child = load::<*mut c_void>(fr, crate::value::window::FRAME_CHILD);
        if !child.is_null() {
            make_snapshot_rec(h, child, field(copy, crate::value::window::FRAME_CHILD))
        }
        if load::<u8>(fr, crate::value::window::FRAME_LAYOUT) == 0
            && load::<*mut c_void>(fr, crate::value::window::FRAME_WIN) == *h.current_win
        {
            *field::<*mut c_void>(copy, crate::value::window::FRAME_WIN) = *h.current_win
        }
    }
}
export!(reovim_make_snapshot_rec,make_snapshot_rec,(fr:*mut c_void,out:*mut *mut c_void)->());
#[allow(clippy::only_used_in_recursion)]
unsafe fn clear_snapshot_rec(h: &WindowHost, fr: *mut c_void) {
    unsafe {
        if !fr.is_null() {
            clear_snapshot_rec(h, load(fr, crate::value::window::FRAME_NEXT));
            clear_snapshot_rec(h, load(fr, crate::value::window::FRAME_CHILD));
            crate::allocation::xfree(fr)
        }
    }
}
export!(reovim_clear_snapshot_rec,clear_snapshot_rec,(fr:*mut c_void)->());
unsafe fn get_snapshot_curwin_rec(fr: *mut c_void) -> *mut c_void {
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
unsafe fn get_snapshot_curwin_rec_host(_h: &WindowHost, fr: *mut c_void) -> *mut c_void {
    unsafe { get_snapshot_curwin_rec(fr) }
}
export!(reovim_get_snapshot_curwin_rec,get_snapshot_curwin_rec_host,(fr:*mut c_void)->*mut c_void);
unsafe fn get_snapshot_curwin(h: &WindowHost, index: i32) -> *mut c_void {
    unsafe {
        let fr = *field::<*mut c_void>(*h.current_tab, TAB_SNAPSHOT).offset(index as isize);
        if fr.is_null() {
            ptr::null_mut()
        } else {
            get_snapshot_curwin_rec(fr)
        }
    }
}
export!(reovim_get_snapshot_curwin,get_snapshot_curwin,(index:i32)->*mut c_void);
unsafe fn check_snapshot_rec(h: &WindowHost, sn: *mut c_void, fr: *mut c_void) -> i32 {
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
            if a.is_null() != b.is_null() || (!a.is_null() && check_snapshot_rec(h, a, b) == 0) {
                return 0;
            }
        }
        let wp = load::<*mut c_void>(sn, crate::value::window::FRAME_WIN);
        i32::from(wp.is_null() || tabpage_win_valid(h, *h.current_tab, wp))
    }
}
export!(reovim_check_snapshot_rec,check_snapshot_rec,(sn:*mut c_void,fr:*mut c_void)->i32);
unsafe fn frame_check_dimension(
    _h: &WindowHost,
    fr: *mut c_void,
    value: i32,
    height: bool,
) -> bool {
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
unsafe fn frame_check_height(h: &WindowHost, fr: *mut c_void, value: i32) -> bool {
    unsafe { frame_check_dimension(h, fr, value, true) }
}
export!(reovim_frame_check_height,frame_check_height,(fr:*mut c_void,value:i32)->bool);
unsafe fn frame_check_width(h: &WindowHost, fr: *mut c_void, value: i32) -> bool {
    unsafe { frame_check_dimension(h, fr, value, false) }
}
export!(reovim_frame_check_width,frame_check_width,(fr:*mut c_void,value:i32)->bool);
unsafe fn frame_minimum<const HEIGHT: bool>(
    h: &WindowHost,
    fr: *mut c_void,
    next: *mut c_void,
) -> i32 {
    let height = HEIGHT;
    unsafe {
        let wp = load::<*mut c_void>(fr, crate::value::window::FRAME_WIN);
        if !wp.is_null() {
            let min = if height { *h.min_height } else { *MIN_WIDTH };
            let wanted = if height {
                *WANTED_HEIGHT
            } else {
                *WANTED_WIDTH
            };
            let extra = if height {
                load::<i32>(wp, crate::value::window::WIN_BAR_HEIGHT)
                    + load::<i32>(wp, crate::value::window::WIN_HSEP)
                    + load::<i32>(wp, crate::value::window::WIN_STATUS_HEIGHT)
            } else {
                load::<i32>(wp, crate::value::window::WIN_VSEP)
            };
            let mut value = (if wp == next { wanted } else { min }) as i32 + extra;
            if wp != next && wp == *h.current_win && next.is_null() && min == 0 {
                value += 1
            }
            return value;
        }
        let maximum =
            load::<u8>(fr, crate::value::window::FRAME_LAYOUT) == if height { 1 } else { 2 };
        let mut value = 0;
        let mut child = load::<*mut c_void>(fr, crate::value::window::FRAME_CHILD);
        while !child.is_null() {
            let n = frame_minimum::<HEIGHT>(h, child, next);
            value = if maximum { value.max(n) } else { value + n };
            child = load(child, crate::value::window::FRAME_NEXT)
        }
        value
    }
}
unsafe fn frame_minheight(h: &WindowHost, fr: *mut c_void, next: *mut c_void) -> i32 {
    unsafe { frame_minimum::<true>(h, fr, next) }
}
export!(reovim_frame_minheight,frame_minheight,(fr:*mut c_void,next:*mut c_void)->i32);
unsafe fn frame_minwidth(h: &WindowHost, fr: *mut c_void, next: *mut c_void) -> i32 {
    unsafe { frame_minimum::<false>(h, fr, next) }
}
export!(reovim_frame_minwidth,frame_minwidth,(fr:*mut c_void,next:*mut c_void)->i32);
unsafe fn win_new_height(h: &WindowHost, wp: *mut c_void, height: i32) {
    unsafe {
        let height = height.max(0);
        if load::<i32>(wp, crate::value::window::WIN_HEIGHT) == height {
            return;
        }
        *field::<i32>(wp, crate::value::window::WIN_HEIGHT) = height;
        *field::<bool>(wp, WIN_POS_CHANGED) = true;
        crate::value::window::frame::reovim_win_set_inner_size(wp, true, h)
    }
}
export!(reovim_win_new_height,win_new_height,(wp:*mut c_void,height:i32)->());
unsafe fn win_new_width(h: &WindowHost, wp: *mut c_void, width: i32) {
    unsafe {
        *field::<i32>(wp, crate::value::window::WIN_WIDTH) = width.max(0);
        *field::<bool>(wp, WIN_POS_CHANGED) = true;
        crate::value::window::frame::reovim_win_set_inner_size(wp, true, h)
    }
}
export!(reovim_win_new_width,win_new_width,(wp:*mut c_void,width:i32)->());
unsafe fn frame_new_width(
    h: &WindowHost,
    fr: *mut c_void,
    mut width: i32,
    leftfirst: bool,
    fixed: bool,
) {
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
            win_new_width(
                h,
                wp,
                width - load::<i32>(wp, crate::value::window::WIN_VSEP),
            );
        } else if layout == 2 {
            loop {
                let mut child = load::<*mut c_void>(fr, crate::value::window::FRAME_CHILD);
                while !child.is_null() {
                    frame_new_width(h, child, width, leftfirst, fixed);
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
                while frame_fixed_width(h, child) {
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
                    while frame_fixed_width(h, child) {
                        child = load(child, FRAME_PREV)
                    }
                }
            }
            let mut extra = width - load::<i32>(fr, crate::value::window::FRAME_WIDTH);
            if extra < 0 {
                while !child.is_null() {
                    let minimum = frame_minwidth(h, child, ptr::null_mut());
                    let old = load::<i32>(child, crate::value::window::FRAME_WIDTH);
                    if old + extra < minimum {
                        extra += old - minimum;
                        frame_new_width(h, child, minimum, leftfirst, fixed)
                    } else {
                        frame_new_width(h, child, old + extra, leftfirst, fixed);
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
                        if !fixed || child.is_null() || !frame_fixed_width(h, child) {
                            break;
                        }
                    }
                    if child.is_null() {
                        width -= extra
                    }
                }
            } else if extra > 0 {
                frame_new_width(
                    h,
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
unsafe fn frame_add_statusline(_h: &WindowHost, fr: *mut c_void) {
    unsafe { frame_add_edge(fr, true) }
}
export!(reovim_frame_add_statusline,frame_add_statusline,(fr:*mut c_void)->());
unsafe fn frame_add_hsep(_h: &WindowHost, fr: *mut c_void) {
    unsafe { frame_add_edge(fr, false) }
}
export!(reovim_frame_add_hsep,frame_add_hsep,(fr:*mut c_void)->());
unsafe fn frame_set_vsep(h: &WindowHost, fr: *mut c_void, add: bool) {
    unsafe {
        let layout = load::<u8>(fr, crate::value::window::FRAME_LAYOUT);
        if layout == 0 {
            let wp = load::<*mut c_void>(fr, crate::value::window::FRAME_WIN);
            let width = load::<i32>(wp, crate::value::window::WIN_WIDTH);
            let separator = load::<i32>(wp, crate::value::window::WIN_VSEP);
            if add && separator == 0 {
                if width > 0 {
                    win_new_width(h, wp, width - 1)
                }
                *field::<i32>(wp, crate::value::window::WIN_VSEP) = 1
            } else if !add && separator == 1 {
                win_new_width(h, wp, width + 1);
                *field::<i32>(wp, crate::value::window::WIN_VSEP) = 0
            }
        } else if layout == 2 {
            let mut child = load::<*mut c_void>(fr, crate::value::window::FRAME_CHILD);
            while !child.is_null() {
                frame_set_vsep(h, child, add);
                child = load(child, crate::value::window::FRAME_NEXT)
            }
        } else {
            let mut child = load::<*mut c_void>(fr, crate::value::window::FRAME_CHILD);
            while !load::<*mut c_void>(child, crate::value::window::FRAME_NEXT).is_null() {
                child = load(child, crate::value::window::FRAME_NEXT)
            }
            frame_set_vsep(h, child, add)
        }
    }
}
export!(reovim_frame_set_vsep,frame_set_vsep,(fr:*mut c_void,add:bool)->());
unsafe fn clear_snapshot(h: &WindowHost, tp: *mut c_void, index: i32) {
    unsafe {
        let slot = field::<*mut c_void>(tp, TAB_SNAPSHOT).offset(index as isize);
        clear_snapshot_rec(h, *slot);
        *slot = ptr::null_mut();
    }
}
export!(reovim_clear_snapshot,clear_snapshot,(tp:*mut c_void,index:i32)->());
unsafe fn make_snapshot(h: &WindowHost, index: i32) {
    unsafe {
        clear_snapshot(h, *h.current_tab, index);
        make_snapshot_rec(
            h,
            *h.topframe,
            field::<*mut c_void>(*h.current_tab, TAB_SNAPSHOT).offset(index as isize),
        );
    }
}
export!(reovim_make_snapshot,make_snapshot,(index:i32)->());
unsafe fn tabline_height(h: &WindowHost) -> i32 {
    unsafe {
        if h.ui_tabline() {
            return 0;
        }
        match *SHOW_TABLINE {
            0 => 0,
            1 => i32::from(
                !load::<*mut c_void>(*h.first_tab, crate::value::window::TAB_NEXT).is_null(),
            ),
            _ => 1,
        }
    }
}
export!(reovim_tabline_height,tabline_height,()->i32);
unsafe fn global_winbar_height(h: &WindowHost) -> i32 {
    unsafe { i32::from(**h.winbar != 0) }
}
export!(reovim_global_winbar_height,global_winbar_height,()->i32);
unsafe fn global_stl_height(h: &WindowHost) -> i32 {
    unsafe { i32::from(*h.last_status == 3) }
}
export!(reovim_global_stl_height,global_stl_height,()->i32);
unsafe fn last_stl_height(h: &WindowHost, more: bool) -> i32 {
    unsafe {
        i32::from(
            *h.last_status > 1
                || (*h.last_status == 1 && (more || !one_window(h, *h.first_win, ptr::null_mut()))),
        )
    }
}
export!(reovim_last_stl_height,last_stl_height,(more:bool)->i32);
unsafe fn frame_new_height(
    h: &WindowHost,
    fr: *mut c_void,
    mut height: i32,
    topfirst: bool,
    fixed: bool,
    set_ch: bool,
) {
    unsafe {
        if load::<*mut c_void>(fr, crate::value::window::FRAME_PARENT).is_null() && set_ch {
            let min = retired::reovim_window_min_ch();
            let new = (*min).max(
                *h.command_height + i64::from(load::<i32>(fr, crate::value::window::FRAME_HEIGHT))
                    - i64::from(height),
            );
            if new != *h.command_height {
                let saved = *min;
                h.set_ch(new);
                *min = saved;
            }
            let available = i64::from(*h.rows)
                - *h.command_height
                - i64::from(tabline_height(h) + global_stl_height(h));
            height = available.min(i64::from(height)) as i32;
        }
        let wp = load::<*mut c_void>(fr, crate::value::window::FRAME_WIN);
        if !wp.is_null() {
            if is_bottom_win(h, wp) {
                *field::<i32>(wp, crate::value::window::WIN_HSEP) = 0
            }
            win_new_height(
                h,
                wp,
                height
                    - load::<i32>(wp, crate::value::window::WIN_HSEP)
                    - load::<i32>(wp, crate::value::window::WIN_STATUS_HEIGHT),
            );
        } else if load::<u8>(fr, crate::value::window::FRAME_LAYOUT) == 1 {
            loop {
                let mut child = load::<*mut c_void>(fr, crate::value::window::FRAME_CHILD);
                while !child.is_null() {
                    frame_new_height(h, child, height, topfirst, fixed, set_ch);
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
                while frame_fixed_height(h, child) {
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
                    while frame_fixed_height(h, child) {
                        child = load(child, FRAME_PREV)
                    }
                }
            }
            let mut extra = height - load::<i32>(fr, crate::value::window::FRAME_HEIGHT);
            if extra < 0 {
                while !child.is_null() {
                    let minimum = frame_minheight(h, child, ptr::null_mut());
                    let old = load::<i32>(child, crate::value::window::FRAME_HEIGHT);
                    if old + extra < minimum {
                        extra += old - minimum;
                        frame_new_height(h, child, minimum, topfirst, fixed, set_ch)
                    } else {
                        frame_new_height(h, child, old + extra, topfirst, fixed, set_ch);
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
                        if !fixed || child.is_null() || !frame_fixed_height(h, child) {
                            break;
                        }
                    }
                    if child.is_null() {
                        height -= extra
                    }
                }
            } else if extra > 0 {
                frame_new_height(
                    h,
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
unsafe fn frame_add_height(h: &WindowHost, mut fr: *mut c_void, n: i32) {
    unsafe {
        frame_new_height(
            h,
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
unsafe fn frame_comp_pos(h: &WindowHost, fr: *mut c_void, row: *mut i32, col: *mut i32) {
    unsafe {
        let wp = load::<*mut c_void>(fr, crate::value::window::FRAME_WIN);
        if !wp.is_null() {
            if load::<i32>(wp, crate::value::window::WIN_ROW) != *row
                || load::<i32>(wp, crate::value::window::WIN_COL) != *col
            {
                *field::<i32>(wp, crate::value::window::WIN_ROW) = *row;
                *field::<i32>(wp, crate::value::window::WIN_COL) = *col;
                h.redraw(wp);
                *field::<bool>(wp, crate::value::window::WIN_REDR_STATUS) = true;
                *field::<bool>(wp, WIN_POS_CHANGED) = true
            }
            let height = load::<i32>(wp, crate::value::window::WIN_HEIGHT)
                + load::<i32>(wp, crate::value::window::WIN_HSEP)
                + load::<i32>(wp, crate::value::window::WIN_STATUS_HEIGHT);
            *row += height.min(load(fr, crate::value::window::FRAME_HEIGHT));
            *col += load::<i32>(wp, crate::value::window::WIN_WIDTH)
                + load::<i32>(wp, crate::value::window::WIN_VSEP)
        } else {
            let (startrow, startcol) = (*row, *col);
            let mut child = load::<*mut c_void>(fr, crate::value::window::FRAME_CHILD);
            while !child.is_null() {
                if load::<u8>(fr, crate::value::window::FRAME_LAYOUT) == 1 {
                    *row = startrow
                } else {
                    *col = startcol
                }
                frame_comp_pos(h, child, row, col);
                child = load(child, crate::value::window::FRAME_NEXT)
            }
        }
    }
}
export!(reovim_frame_comp_pos,frame_comp_pos,(fr:*mut c_void,row:*mut i32,col:*mut i32)->());
unsafe fn win_comp_pos(h: &WindowHost) -> i32 {
    unsafe {
        let mut row = tabline_height(h);
        let mut col = 0;
        frame_comp_pos(h, *h.topframe, &mut row, &mut col);
        let mut wp = *h.last_win;
        while !wp.is_null() && load::<bool>(wp, crate::value::window::WIN_FLOATING) {
            if load::<i32>(wp, WIN_RELATIVE) == RELATIVE_WINDOW {
                *field::<bool>(wp, WIN_POS_CHANGED) = true
            }
            wp = load(wp, crate::value::window::WIN_PREV)
        }
        row + global_stl_height(h)
    }
}
export!(reovim_win_comp_pos,win_comp_pos,()->i32);
pub(crate) unsafe fn min_rows_for_all_tabpages(h: &WindowHost) -> i32 {
    unsafe {
        if (*h.first_win).is_null() {
            return 2;
        }
        let mut total = 0;
        let mut tp = *h.first_tab;
        while !tp.is_null() {
            let mut n = frame_minheight(
                h,
                load(tp, crate::value::window::TAB_FRAME),
                ptr::null_mut(),
            );
            let ch = if tp == *h.current_tab {
                *h.command_height
            } else {
                load::<i64>(tp, TAB_CH_USED)
            };
            if ch > 0 {
                n += 1
            }
            total = total.max(n);
            tp = load(tp, crate::value::window::TAB_NEXT)
        }
        total + tabline_height(h) + global_stl_height(h)
    }
}
export!(reovim_min_rows_for_all_tabpages,min_rows_for_all_tabpages,()->i32);
unsafe fn restore_snapshot_rec(h: &WindowHost, sn: *mut c_void, fr: *mut c_void) -> *mut c_void {
    unsafe {
        let mut wp = ptr::null_mut();
        let height = load::<i32>(sn, crate::value::window::FRAME_HEIGHT);
        let width = load::<i32>(sn, crate::value::window::FRAME_WIDTH);
        *field::<i32>(fr, crate::value::window::FRAME_HEIGHT) = height;
        *field::<i32>(fr, crate::value::window::FRAME_WIDTH) = width;
        if load::<u8>(fr, crate::value::window::FRAME_LAYOUT) == 0 {
            frame_new_height(h, fr, height, false, false, false);
            frame_new_width(h, fr, width, false, false);
            wp = load(sn, crate::value::window::FRAME_WIN)
        }
        for off in [
            crate::value::window::FRAME_NEXT,
            crate::value::window::FRAME_CHILD,
        ] {
            let child = load::<*mut c_void>(sn, off);
            if !child.is_null() {
                let found = restore_snapshot_rec(h, child, load(fr, off));
                if !found.is_null() {
                    wp = found
                }
            }
        }
        wp
    }
}
export!(reovim_restore_snapshot_rec,restore_snapshot_rec,(sn:*mut c_void,fr:*mut c_void)->*mut c_void);
unsafe fn restore_snapshot(h: &WindowHost, index: i32, close: i32) {
    unsafe {
        let sn = *field::<*mut c_void>(*h.current_tab, TAB_SNAPSHOT).offset(index as isize);
        let fr = *h.topframe;
        if !sn.is_null()
            && load::<i32>(sn, crate::value::window::FRAME_WIDTH)
                == load::<i32>(fr, crate::value::window::FRAME_WIDTH)
            && load::<i32>(sn, crate::value::window::FRAME_HEIGHT)
                == load::<i32>(fr, crate::value::window::FRAME_HEIGHT)
            && check_snapshot_rec(h, sn, fr) == 1
        {
            let wp = restore_snapshot_rec(h, sn, fr);
            win_comp_pos(h);
            if !wp.is_null() && close != 0 {
                crate::value::window::frame::reovim_win_goto(wp, h)
            }
            h.redraw(ptr::null_mut())
        }
        clear_snapshot(h, *h.current_tab, index)
    }
}
export!(reovim_restore_snapshot,restore_snapshot,(index:i32,close:i32)->());

mod consts;
mod direct;
pub(crate) mod eval_retired;
pub(crate) mod frame;
pub(crate) mod retired;
pub(crate) use consts::*;
mod refs;
pub(crate) use frame::{
    reovim_buf_write, reovim_do_modelines, reovim_fileinfo, reovim_goto_tabpage_lastused,
    reovim_may_make_initial_scroll_size_snapshot, reovim_scroll_to_fraction,
};
pub(crate) use refs::*;
pub mod control;
pub(crate) use frame::reovim_win_comp_scroll;

pub use frame::reovim_win_fdccol_count;

pub(crate) use frame::{configure_float_copy, reovim_win_set_inner_size};

pub(crate) use frame::{reovim_append_arg_number, reovim_calc_percentage};

pub(crate) use frame::{reovim_last_status, reovim_set_winbar_win};

pub(crate) use frame::reovim_ExpandBufnames;

pub(crate) use frame::reovim_free_buf_options;

pub(crate) use frame::reovim_buf_valid;

pub(crate) use frame::{
    reovim_buf_clear, reovim_buf_set_name, reovim_buflist_add, reovim_buflist_findnr,
    reovim_buflist_findpat, reovim_buflist_name_nr, reovim_do_buffer_ext, reovim_getaltfname,
};
pub(crate) use frame::{
    reovim_close_windows, reovim_tabpage_move, reovim_win_drag_status_line,
    reovim_win_drag_vsep_line, reovim_win_enter_ext, reovim_win_split,
};

pub(crate) use frame::reovim_buf_set_changedtick;
pub(crate) use frame::{reovim_win_size_restore, reovim_win_size_save};

pub(crate) use frame::{
    reovim_buf_contents_changed, reovim_buf_open_scratch, reovim_bufref_valid, reovim_close_buffer,
};
pub(crate) use frame::{reovim_win_close, reovim_win_goto, reovim_win_move_after};

pub(crate) use frame::{reovim_buflist_findfmark, reovim_buflist_setfpos, reovim_otherfile_buf};

pub(crate) use frame::{bt_nofilename, reovim_bt_dontwrite};

pub(crate) use frame::reovim_buf_jump_open_win;

pub(crate) unsafe fn one_window_native(win: *mut c_void, tp: *mut c_void) -> bool {
    unsafe {
        reovim_one_window(
            win,
            tp,
            (*crate::api::helpers::helpers_hf::evaluator()).window_owner(),
        )
    }
}

pub(crate) unsafe fn buf_valid_native(buf: *mut c_void) -> bool {
    unsafe {
        reovim_buf_valid(
            buf,
            (*crate::api::helpers::helpers_hf::evaluator()).window_owner(),
        )
    }
}

pub(crate) unsafe fn buf_set_changedtick_native(buf: *mut c_void, tick: i64) {
    unsafe {
        reovim_buf_set_changedtick(
            buf,
            tick,
            (*crate::api::helpers::helpers_hf::evaluator()).window_owner(),
        );
    }
}

pub(crate) use frame::reovim_buflist_findname_exp;

pub(crate) use frame::reovim_win_config_float;

pub(crate) use frame::{reovim_win_float_create_preview, reovim_win_float_find_preview};

pub(crate) use frame::reovim_buflist_nr2name;
pub(crate) use frame::reovim_goto_tabpage_win;
pub(crate) use frame::{reovim_buf_close_terminal, reovim_buflist_new, reovim_read_buffer_into};
pub(crate) use frame::{reovim_goto_tabpage_tp, reovim_valid_tabpage, reovim_win_setheight_win};

pub(crate) use frame::reovim_win_ui_flush;

pub(crate) use frame::reovim_buf_spname;

pub(crate) use frame::{reovim_col_print, reovim_get_rel_pos};

pub(crate) use frame::reovim_win_new_screensize;

pub(crate) use frame::{reovim_buf_hide, reovim_curbuf_reusable, reovim_maketitle};

pub(crate) use frame::{reovim_goto_tabpage, reovim_may_trigger_win_scrolled_resized};

pub(crate) use frame::reovim_win_check_anchored_floats;

pub(crate) use frame::reovim_win_float_update_statusline;

pub(crate) use frame::{
    reovim_command_height, reovim_set_winbar, reovim_win_equal, reovim_win_new_screen_rows,
    reovim_win_setwidth_win,
};

impl WindowHost {
    #[inline]
    pub(crate) unsafe fn may_open_tab(&self) -> i32 {
        unsafe { frame::reovim_may_open_tabpage(self) }
    }
    #[inline]
    pub(crate) unsafe fn check_cursor_col(&self, a0: *mut c_void) {
        unsafe { crate::cursor::reovim_check_cursor_col(a0, crate::host_tables::cursor()) }
    }
    #[inline]
    pub(crate) unsafe fn get_window_fill(&self, a0: *mut c_void, a1: i32) -> i32 {
        unsafe { crate::cursor::plines::reovim_win_get_fill(a0, a1, crate::host_tables::plines()) }
    }
    #[inline]
    pub(crate) unsafe fn scroll_halfway(&self, a0: *mut c_void) {
        unsafe {
            crate::cursor::viewport::scroll::reovim_scroll_cursor_halfway(
                a0,
                false,
                false,
                crate::host_tables::scroll(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn validate_virtual_column(&self, a0: *mut c_void) {
        unsafe {
            crate::cursor::viewport::reovim_validate_virtcol(
                a0,
                (&raw const crate::cursor::viewport::retired::reovim_viewport_host),
            )
        }
    }
}

pub(crate) use frame::{reovim_check_colorcolumn, reovim_free_tabpage};

pub(crate) use frame::reovim_win_free_all;

pub(crate) use frame::reovim_buf_ensure_loaded;

pub(crate) use frame::{
    reovim_can_close_in_cmdwin, reovim_win_close_othertab, reovim_win_new_tabpage,
    reovim_win_set_buf,
};

pub(crate) use frame::{
    reovim_check_split_disallowed_err, reovim_clear_float_config, reovim_merge_win_config,
    reovim_win_append, reovim_win_float_find_altwin, reovim_win_new_float, reovim_win_remove,
    reovim_win_set_minimal_style, reovim_win_split_ins, reovim_win_valid_any_tab,
    reovim_window_layout_locked_err, reovim_winframe_find_altwin, reovim_winframe_remove,
    reovim_winframe_restore,
};

pub(crate) use frame::reovim_wipe_buffer;

pub(crate) use frame::reovim_swbuf_goto_win_with_buf;

pub(crate) use frame::reovim_buflist_getfile;

pub(crate) use frame::reovim_setfname;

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
}
