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
    pub last_tab: *mut *mut c_void,
    pub current_buf: *mut *mut c_void,
    pub command_win: *mut *mut c_void,
    pub visual_active: *mut bool,
    pub win_next: usize,
    pub win_handle: usize,
    pub win_buffer: usize,
    pub win_hide: usize,
    pub win_focusable: usize,
    pub win_floating: usize,
    pub win_preview: usize,
    pub win_llist: usize,
    pub win_vars: usize,
    pub win_cursor: usize,
    pub win_height: usize,
    pub win_width: usize,
    pub win_view_height: usize,
    pub win_view_width: usize,
    pub win_status_height: usize,
    pub win_bar_height: usize,
    pub win_row: usize,
    pub win_col: usize,
    pub win_topline: usize,
    pub win_botline: usize,
    pub win_leftcol: usize,
    pub win_skipcol: usize,
    pub win_topfill: usize,
    pub win_curswant: usize,
    pub win_set_curswant: usize,
    pub win_wcol: usize,
    pub win_wrow: usize,
    pub tab_next: usize,
    pub tab_current: usize,
    pub tab_first: usize,
    pub tab_prev: usize,
    pub tab_vars: usize,
    pub tab_frame: usize,
    pub buf_number: usize,
    pub buf_lines: usize,
    pub frame_layout: usize,
    pub frame_win: usize,
    pub frame_child: usize,
    pub frame_next: usize,
    pub aucmd: unsafe extern "C" fn(*mut c_void) -> bool,
    pub end_visual: unsafe extern "C" fn(),
    pub block: unsafe extern "C" fn(bool),
    pub acd: *const i32,
    pub visual: *mut crate::value::mbyte::Position,
    pub cmdwin_type: *const i32,
    pub win_localdir: usize,
    pub tab_localdir: usize,
    pub buf_sfname: usize,
    pub buf_fname: usize,
    pub win_redr_status: usize,
    pub path_size: usize,
    pub topframe: *mut *mut c_void,
    pub win_frame: usize,
    pub win_prev: usize,
    pub win_fixheight: usize,
    pub win_fixbuf: usize,
    pub win_vsep: usize,
    pub win_hsep: usize,
    pub frame_parent: usize,
    pub frame_prev: usize,
    pub frame_height: usize,
    pub frame_width: usize,
    pub min_height: *const i64,
    pub wanted_height: *const i64,
    pub min_width: *const i64,
    pub wanted_width: *const i64,
    pub command_height: *const i64,
    pub show_tabline: *const i64,
    pub last_status: *const i64,
    pub rows: *const i32,
    pub winbar: *const *mut u8,
    pub columns: *const i32,
    pub cmdline_row: *mut i32,
    pub redraw_cmdline: *mut bool,
    pub win_config_height: usize,
    pub win_config_width: usize,
    pub win_localbar: usize,
    pub win_status_click: usize,
    pub win_status_click_size: usize,
    pub win_bar_click: usize,
    pub win_bar_click_size: usize,
    pub redraw_level: unsafe extern "C" fn(*mut c_void, i32),
    pub update_invalid: i32,
    pub win_valid: usize,
    pub split_below: *const i32,
    pub split_right: *const i32,
    pub lastused_tab: *mut *mut c_void,
    pub tabclose_flags: *const u32,
    pub win_row_offset: usize,
    pub win_foldcolumn: usize,
    pub skip_scroll_fix: *const bool,
    pub tab_move_disallowed: *const i32,
    pub redraw_tabline: *mut bool,
    pub win_scrollbind: usize,
    pub win_width_request: usize,
    pub win_height_request: usize,
    pub win_lines_valid: usize,
    pub win_border_adj: usize,
    pub win_col_offset: usize,
    pub win_scroll: usize,
    pub buf_terminal: usize,
    pub split_keep: *const *mut u8,
    pub exiting: *const bool,
    pub folding: unsafe extern "C" fn(*mut c_void, i32, *mut i32, *mut i32) -> bool,
    pub terminal_size: unsafe extern "C" fn(*mut c_void),
    pub skip_cursor_fix: *const bool,
    pub skip_update_topline: *mut bool,
    pub beep: unsafe extern "C" fn(),
    pub reset_visual: unsafe extern "C" fn(),
    pub win_conceal: usize,
    pub msg_scrolled: *const i32,
    pub redraw_line: unsafe extern "C" fn(*mut c_void, i32),
    pub win_grid: usize,
    pub tab_max: *const i64,
    pub restart_edit: *mut i32,
    pub mode_displayed: *const bool,
    pub clear_cmdline: *mut bool,
    pub stop_insert: *mut bool,
    pub state: *const i32,
    pub buf_prompt_insert: usize,
    pub starting: *const i32,
    pub diff_scrollbind: *mut bool,
    pub enter_autocmd: i32,
    pub leave_autocmd: i32,
    pub win_alist: usize,
    pub win_arg_index: usize,
    pub grid_handle: usize,
    pub cmdline_win: *mut *mut c_void,
    pub invalid_argument: *const u8,
    pub window_option: *mut i64,

    pub equal_always: *const i32,
    pub split_modifiers: *const i32,
    pub split_vertical: i32,
    pub buf_windows: usize,
    pub win_llist_ref: usize,
    pub equal_direction: *const *mut u8,
    pub first_buffer: *mut *mut c_void,
    pub cmdwin_old_win: *mut *mut c_void,
    pub cmdwin_result: *mut i32,
    pub buf_listed: usize,
    pub win_locked: usize,
    pub buffer_changed: unsafe extern "C" fn(*mut c_void) -> bool,
    pub has_event: unsafe extern "C" fn(i32) -> bool,
    pub switchbuf_flags: *const u32,
    pub switchbuf_useopen: u32,
    pub switchbuf_usetab: u32,
    pub tab_modifier: *mut i32,
    pub postponed_tab: *mut i32,
    pub redrawing_disabled: *mut i32,
    pub buffer_locked: usize,
    pub command_size: i32,
    pub global_dir: *mut *mut u8,
    pub last_chdir_reason: *mut *mut u8,
    pub cmdwin_buffer: *mut *mut c_void,
    pub aucmd_items: *mut *mut c_void,
    pub aucmd_count: *const usize,
    pub config_size: usize,
    pub config_cmdline_offset: usize,
    pub init_config: unsafe extern "C" fn(*mut c_void),
    pub win_winvar: usize,
    pub tab_winvar: usize,
    pub tab_handle: usize,
    pub tab_diff_invalid: usize,
    pub win_scbind_pos: usize,
    pub win_config: usize,
    pub win_viewport_invalid: usize,
    pub win_ns_hl: usize,
    pub win_scrolloff: usize,
    pub win_cursorbind: usize,
    pub global_alist: *mut c_void,
    pub win_onebuf_options: usize,
    pub win_lines: usize,
    pub win_statuscol_click: usize,
    pub win_statuscol_click_size: usize,
    pub buffer_next: usize,
    pub buffer_infos_size: usize,
    pub buffer_infos_items: usize,
    pub autocmd_busy: *const bool,
    pub pending_free_win: *mut *mut c_void,
    pub enter_undo: i32,
    pub event_winnew: i32,
    pub virtual_active: unsafe extern "C" fn(*mut c_void) -> bool,
    pub confirm: *const i32,
    pub write_enabled: *const i32,
    pub command_flags: *const i32,
    pub cmdline_row_mut: *mut i32,
    pub message_row: *mut i32,
    pub full_screen: *const bool,
    pub config_width: usize,
    pub config_height: usize,
    pub config_mouse: usize,
    pub win_empty_rows: usize,
    pub win_redraw_type: usize,
    pub win_diff: usize,
    pub ruler: *const i32,
    pub config_row: usize,
    pub config_col: usize,
    pub config_anchor: usize,
    pub config_hide: usize,
    pub win_gridview: usize,
    pub default_grid: *mut c_void,
    pub empty_option: *mut u8,
    pub win_statusline: usize,
    pub no_mapping: *mut i32,
    pub allow_keys: *mut i32,
    pub tag_preview: *mut i32,
    pub preview_height: *const i64,
    pub postponed_split: *mut i32,
    pub win_number: usize,
    pub win_relativenumber: usize,
    pub win_cursorline: usize,
    pub win_cursorcolumn: usize,
    pub win_list: usize,
    pub win_fill_eob: usize,
    pub win_statuscolumn: usize,
    pub win_border_redraw: usize,
    pub win_float_info: usize,
    pub win_wrap: usize,
    pub config_border: usize,
    pub config_border_hl: usize,
    pub config_border_chars: usize,
    pub config_border_char_size: usize,
    pub mouse_row: *const i32,
    pub mouse_col: *const i32,
    pub mouse_grid: *const i32,
    pub last_buffer: *mut *mut c_void,
    pub buffer_full_name: usize,
    pub buffer_memfile: usize,
    pub buffer_hidden: usize,
    pub fmark_position: usize,
    pub buffer_free_count: unsafe extern "C" fn() -> *mut i32,
    pub hidden_option: *const i32,
    pub start_of_line: *const i32,
    pub jump_options: *const u32,
    pub window_foldlevel: usize,
    pub foldlevel_start: *const i64,
    pub didset_window_options: unsafe extern "C" fn(*mut c_void, bool),
    pub buffer_flags: usize,
    pub buffer_last_used: usize,
    pub dummy_buffer_flag: i32,
    pub buffer_saving: usize,
    pub buffer_mlflags: usize,
    pub buffer_eof: usize,
    pub buffer_start_eof: usize,
    pub buffer_eol: usize,
    pub buffer_start_eol: usize,
    pub buffer_bom: usize,
    pub buffer_start_bom: usize,
    pub updating_screen: *const bool,
    pub empty_ml_flag: i32,
    pub buffer_binary: usize,
    pub buffer_noeol_line: usize,
    pub auto_chdir_option: *const i32,
    pub prep_buffer: unsafe extern "C" fn(*mut c_void, *mut c_void),
    pub restore_buffer: unsafe extern "C" fn(*mut c_void),
    pub buffer_vars: usize,
    pub buffer_tick_value: usize,
    pub cleanup_b_p_bt: usize,
    pub cleanup_b_p_sua: usize,
    pub cleanup_b_p_ar: usize,
    pub no_local_undo: i64,
    pub buffer_start_encoding: usize,
    pub modeline_lines: *const i64,
    pub readonly_mode: *const bool,
    pub text_host: *const crate::value::expression::text::TextHost,
    pub modeline_secure: *mut i32,
    pub modeline_context: *mut crate::value::expression::evaluator::parser::ScriptContext,
    pub read_mtime: usize,
    pub read_mtime_ns: usize,
    pub message_scroll: *mut i32,
    pub message_silent: *mut i32,
    pub io_buffer: *mut u8,
    pub file_ignore_case: *const i32,
    pub switchbuf_vsplit: u32,
    pub switchbuf_newtab: u32,
    pub apply_buffer_event: unsafe extern "C" fn(i32, *mut u8, *mut c_void) -> bool,
    pub buffer_additional: usize,
    pub buffer_last_cursor: usize,
    pub buffer_change_marks: usize,
    pub buffer_change_count: usize,
    pub pending_free_buffer: *mut *mut c_void,
    pub need_fileinfo: *mut bool,
    pub buffer_help: usize,
    pub buffer_filetype: usize,

    pub current_time: unsafe extern "C" fn() -> i64,
    pub keymap_init_flag: i16,
    pub visual_reselect: *mut i32,
    pub swap_action: *mut i32,
    pub swap_did_quit: *mut bool,
    pub swap_quit: i32,
    pub message_puts: unsafe extern "C" fn(*const u8),
    pub skip_help_commands: *const i32,
    pub force_buffer_flag: i32,
    pub dummy_creation_flags: i32,
    pub buffer_interrupt: *const bool,
    pub buffer_report: *const i64,
    pub buffer_readonly: usize,
    pub buffer_modified_set: usize,
    pub buffer_last_tick: usize,
    pub buffer_last_insert_tick: usize,
    pub buffer_check_readonly_flag: i32,
    pub memfile_dirty_yes: i32,
    pub memfile_dirty_nosync: i32,
    pub buffer_read_nofile: i32,
    pub buffer_cpoptions: *mut *mut u8,
    pub no_wait_return: *mut i32,
    pub lock_marks_flag: i32,
    pub buffer_new_flag: i32,
    pub buffer_operation_start: usize,
    pub buffer_operation_end: usize,
    pub buffer_changed_flag: usize,
    pub buffer_options_initialized: usize,
    pub dummy_buffer_creation_flag: i32,
    pub marks_host: *const crate::value::marks::MarkHost,
    pub title_enabled: *const i32,
    pub icon_enabled: *const i32,
    pub title_length: *const i64,
    pub title_format: *mut *mut u8,
    pub icon_format: *mut *mut u8,
    pub statusline_syntax: *const i32,
    pub need_title: *mut bool,
    pub last_title_value: unsafe extern "C" fn(bool) -> *mut *mut u8,
    pub buffer_no_enter: *mut i32,
    pub buffer_no_leave: *mut i32,
    pub window_virtual_column: usize,
    pub message_wait_return: *const bool,

    pub buffer_modifiable: usize,
    pub list_name_buffer: *mut u8,
    pub message_column: *const i32,
    pub terminal_running: unsafe extern "C" fn(*mut c_void) -> bool,
    pub autocommand_new_buffer: *mut c_void,
    pub completion_ignore_case: *const i32,
    pub backup_extension: *mut *mut u8,
    pub backup_directories: *mut *mut u8,
    pub keep_backup: *const i32,
    pub has_file_xattr: bool,
    pub backup_probe_open_flags: i32,
    pub file_info_modified_seconds: usize,
    pub buffer_undofile: usize,
    pub buffer_modified_seconds: usize,
    pub buffer_modified_nanoseconds: usize,
    pub write_open_append: i32,
    pub write_open_create: i32,
    pub write_open_truncate: i32,
    pub write_patch_open_flags: i32,
    pub write_sync_unsupported: i32,
    pub ex_no_reprint: *mut bool,
    pub write_backup_enabled: *const i32,
    pub write_patch_mode: *mut *mut u8,
    pub write_backup_skip: *mut *mut u8,
    pub write_charconvert: *mut *mut u8,
    pub write_fsync_enabled: *const i32,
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
            unsafe { $kernel(&reovim_window_host, $($arg),*) }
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
            unsafe { $kernel(&reovim_window_host, $($arg),*) }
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
            load(tp, h.tab_first)
        }
    }
}
unsafe fn win_has_winnr(h: &WindowHost, wp: *mut c_void, tp: *mut c_void) -> bool {
    unsafe {
        wp == if tp == *h.current_tab {
            *h.current_win
        } else {
            load(tp, h.tab_current)
        } || (!load::<bool>(wp, h.win_hide) && load::<bool>(wp, h.win_focusable))
    }
}
export!(reovim_win_has_winnr,win_has_winnr,(wp:*mut c_void,tp:*mut c_void)->bool);
unsafe fn win_getid(h: &WindowHost, args: *mut Value) -> i32 {
    unsafe {
        if (*args).kind == UNKNOWN {
            return load(*h.current_win, h.win_handle);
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
                tp = load(tp, h.tab_next)
            }
            if tp.is_null() {
                return -1;
            }
        }
        let mut wp = first(h, tp);
        while !wp.is_null() {
            n -= i32::from(win_has_winnr(h, wp, tp));
            if n == 0 {
                return load(wp, h.win_handle);
            }
            wp = load(wp, h.win_next)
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
                if load::<i32>(wp, h.win_handle) == id {
                    if !tpp.is_null() {
                        *tpp = tp
                    }
                    return wp;
                }
                wp = load(wp, h.win_next)
            }
            tp = load(tp, h.tab_next)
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
            if load::<i32>(wp, h.win_handle) == id {
                return if visible { n } else { 0 };
            }
            n += i32::from(visible);
            wp = load(wp, h.win_next)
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
                let buf = load(wp, h.win_buffer);
                if load::<i32>(buf, h.buf_number) == n {
                    reovim_tv_list_append_number(
                        h.values,
                        list,
                        i64::from(load::<i32>(wp, h.win_handle)),
                    );
                }
                wp = load(wp, h.win_next)
            }
            tp = load(tp, h.tab_next)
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
                if load::<i32>(wp, h.win_handle) == nr {
                    return wp;
                }
            } else {
                nr -= 1;
                if nr <= 0 {
                    return wp;
                }
            }
            wp = load(wp, h.win_next)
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
        let layout = load::<u8>(fr, h.frame_layout);
        if layout == 0 {
            let wp = load::<*mut c_void>(fr, h.frame_win);
            if !wp.is_null() {
                reovim_tv_list_append_string(h.values, target, c"leaf".as_ptr().cast(), 4);
                reovim_tv_list_append_number(
                    h.values,
                    target,
                    i64::from(load::<i32>(wp, h.win_handle)),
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
            let mut child = load::<*mut c_void>(fr, h.frame_child);
            while !child.is_null() {
                get_framelayout(h, child, children, false);
                child = load(child, h.frame_next)
            }
        }
    }
}
export!(reovim_get_framelayout,get_framelayout,(fr:*mut c_void,l:*mut List,outer:bool)->());
unsafe extern "C" {
    fn strtol(p: *const u8, end: *mut *mut u8, base: i32) -> core::ffi::c_long;
    pub(super) fn uv_strerror(status: i32) -> *const u8;
    pub(crate) static reovim_window_host: WindowHost;
    pub(super) static reovim_option_host: crate::options::OptionHost;
    pub(super) static reovim_option_string_host: crate::options::strings::StringHost;
    pub(super) static reovim_message_core_host: crate::message::Host;
    pub(super) static reovim_ui_host: crate::ui::UiHost;
    pub(super) static reovim_normal_mode_host: crate::value::normal_mode::NormalHost;
    pub(super) static reovim_fold_host: crate::fold::Host;
    pub(super) static reovim_fold_query_host: crate::fold::QueryHost;
    pub(super) static reovim_fold_mutation_host: crate::fold::MutationHost;
    pub(super) static reovim_storage_buffer_host: crate::storage::buffer::Host;
    pub(super) static reovim_storage_change_host: crate::storage::change::ChangeHost;
    pub(super) static reovim_storage_notify_host: crate::storage::change::notify::NotifyHost;
    pub(super) static reovim_storage_lifecycle_host:
        crate::storage::memline::lifecycle::LifecycleHost;
    pub(super) static reovim_storage_undo_host: crate::storage::undo::UndoHost;
    pub(super) static reovim_storage_update_host: crate::storage::updates::UpdateHost;
    pub(super) static reovim_memline_host: crate::storage::memline::Host;
    pub(super) static reovim_autocmd_dispatch_host: crate::autocmd::dispatch::DispatchHost;
    pub(super) static mut need_diff_redraw: bool;
    pub(super) static reovim_allocation_host: crate::allocation::AllocationHost;
    pub(super) static reovim_input_buffer_host: crate::input::buffer::BufferHost;
    pub(super) static reovim_os_input_host: crate::input::os::OsHost;
    pub(super) static reovim_insert_motion_host: crate::input::edit::motion::MotionHost;
    pub(super) static reovim_regex_host: crate::regex::RegexHost;
    pub(super) static reovim_extmark_host: crate::extmark::Host;
    pub(super) static reovim_ex_service_host: crate::command::services::ServiceHost;
    pub(super) static reovim_ex_cleanup_host: crate::ex_eval::cleanup::CleanupHost;
    pub(super) static reovim_decoration_host: crate::decoration::DecorationHost;
    pub(super) static reovim_ex_navigation_host: crate::command::navigation::NavigationHost;
    pub(super) static reovim_buffer_command_host:
        crate::command::buffer_commands::BufferCommandHost;
    pub(super) static reovim_regex_boundary_host: crate::regex::boundaries::BoundaryHost;
    pub(super) static reovim_complete_host: crate::input::complete::CompleteHost;
    pub(super) static reovim_mapping_host: crate::input::mapping::MappingHost;
    pub(super) static reovim_write_host: crate::command::write_commands::WriteHost;
    pub(super) static reovim_file_pattern_host: crate::fileio::patterns::PatternHost;
    #[cfg(unix)]
    fn getuid() -> u32;
    #[cfg(unix)]
    fn getgid() -> u32;
    fn qsort(
        base: *mut c_void,
        nel: usize,
        width: usize,
        compar: unsafe extern "C" fn(*const c_void, *const c_void) -> i32,
    );
}
unsafe fn get_winnr(h: &WindowHost, tp: *mut c_void, arg: *mut Value) -> i32 {
    unsafe {
        let mut nr = 1;
        let mut twin = if tp == *h.current_tab {
            *h.current_win
        } else {
            load(tp, h.tab_current)
        };
        if (*arg).kind != UNKNOWN {
            let mut buffer = [0u8; 65];
            let text = ((*h.values).string)(arg, buffer.as_mut_ptr(), true);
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
                        load(tp, h.tab_prev)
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
            wp = load(wp, h.win_next)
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
        crate::cursor::viewport::reovim_validate_botline_win(wp, (*h.mouse).viewport);
        dict_nr(h, d, c"tabnr", i64::from(tab));
        dict_nr(h, d, c"winnr", i64::from(win));
        for (key, off, add) in [
            (c"winid", h.win_handle, 0),
            (c"height", h.win_view_height, 0),
            (c"status_height", h.win_status_height, 0),
            (c"winrow", h.win_row, 1),
            (c"topline", h.win_topline, 0),
            (c"botline", h.win_botline, -1),
            (c"leftcol", h.win_leftcol, 0),
            (c"winbar", h.win_bar_height, 0),
            (c"width", h.win_view_width, 0),
            (c"wincol", h.win_col, 1),
        ] {
            dict_nr(h, d, key, i64::from(load::<i32>(wp, off) + add));
        }
        let buf = load(wp, h.win_buffer);
        let quick = h.buffer_type(buf, false);
        dict_nr(h, d, c"bufnr", i64::from(load::<i32>(buf, h.buf_number)));
        dict_nr(
            h,
            d,
            c"textoff",
            i64::from(crate::cursor::viewport::reovim_win_col_off(
                wp,
                (*h.mouse).viewport,
            )),
        );
        dict_nr(h, d, c"terminal", i64::from(h.buffer_type(buf, true)));
        dict_nr(h, d, c"quickfix", i64::from(quick));
        dict_nr(
            h,
            d,
            c"loclist",
            i64::from(quick && !load::<*mut c_void>(wp, h.win_llist).is_null()),
        );
        reovim_tv_dict_add_dict(
            h.values,
            d,
            c"variables".as_ptr().cast(),
            9,
            load(wp, h.win_vars),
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
            reovim_tv_list_append_number(h.values, l, i64::from(load::<i32>(wp, h.win_handle)));
            wp = load(wp, h.win_next)
        }
        reovim_tv_dict_add_list(h.values, d, c"windows".as_ptr().cast(), 7, l);
        reovim_tv_dict_add_dict(
            h.values,
            d,
            c"variables".as_ptr().cast(),
            9,
            load(tp, h.tab_vars),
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
            tp = load(tp, h.tab_next)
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
                if target.is_none_or(|id| load::<i32>(wp, h.win_handle) == id) {
                    let d = get_win_info(h, wp, tab, if visible { win } else { 0 });
                    reovim_tv_list_append_dict(h.values, list, d);
                    if target.is_some() {
                        return;
                    }
                }
                wp = load(wp, h.win_next)
            }
            tp = load(tp, h.tab_next)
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
            let text = ((*h.values).string)(a, buffer.as_mut_ptr(), true);
            if text.is_null() {
                0
            } else {
                match CStr::from_ptr(text.cast()).to_bytes() {
                    b"$" => tabpage_index(h, ptr::null_mut()) - 1,
                    b"#" => {
                        if frame::valid_tabpage(h, *h.last_tab) {
                            tabpage_index(h, *h.last_tab)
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
        if load::<i32>(*h.current_win, h.win_handle) == id {
            (*r).data.number = 1;
            return;
        }
        if h.locked() {
            return;
        }
        let mut tp = ptr::null_mut();
        let wp = win_id2wp_tp(h, id, &mut tp);
        if !wp.is_null() {
            if *h.visual_active && load::<*mut c_void>(wp, h.win_buffer) != *h.current_buf {
                (h.end_visual)()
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
        if wp.is_null() || load::<bool>(wp, h.win_floating) {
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
        for offset in [h.win_row, h.win_col] {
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
        } else if (h.aucmd)(wp) {
            Some(c"autocmd")
        } else if load::<i32>(wp, h.win_preview) != 0 {
            Some(c"preview")
        } else if load::<bool>(wp, h.win_floating) {
            Some(c"popup")
        } else if wp == *h.command_win {
            Some(c"command")
        } else if h.buffer_type(load(wp, h.win_buffer), false) {
            Some(if load::<*mut c_void>(wp, h.win_llist).is_null() {
                c"quickfix"
            } else {
                c"loclist"
            })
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
            let object = if buffer { load(wp, h.win_buffer) } else { wp };
            i64::from(load::<i32>(object, offset))
        }
    }
}
unsafe fn f_winbufnr(h: &WindowHost, a: *mut Value, r: *mut Value, _d: *mut c_void) {
    unsafe { window_number(h, a, r, h.buf_number, true) }
}
export!(reovim_f_winbufnr,f_winbufnr,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_winheight(h: &WindowHost, a: *mut Value, r: *mut Value, _d: *mut c_void) {
    unsafe { window_number(h, a, r, h.win_view_height, false) }
}
export!(reovim_f_winheight,f_winheight,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_winwidth(h: &WindowHost, a: *mut Value, r: *mut Value, _d: *mut c_void) {
    unsafe { window_number(h, a, r, h.win_view_width, false) }
}
export!(reovim_f_winwidth,f_winwidth,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_wincol(h: &WindowHost, _a: *mut Value, r: *mut Value, _d: *mut c_void) {
    unsafe {
        crate::cursor::viewport::reovim_validate_cursor(*h.current_win, (*h.mouse).viewport);
        (*r).data.number = i64::from(load::<i32>(*h.current_win, h.win_wcol) + 1)
    }
}
export!(reovim_f_wincol,f_wincol,(a:*mut Value,r:*mut Value,d:*mut c_void)->());
unsafe fn f_winline(h: &WindowHost, _a: *mut Value, r: *mut Value, _d: *mut c_void) {
    unsafe {
        crate::cursor::viewport::reovim_validate_cursor(*h.current_win, (*h.mouse).viewport);
        (*r).data.number = i64::from(load::<i32>(*h.current_win, h.win_wrow) + 1)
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
            get_framelayout(h, load(tp, h.tab_frame), l, true)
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
                append_window_number(&mut text, load::<i32>(wp, h.win_height));
                text.push_str("|vert ");
                append_window_number(&mut text, n);
                text.push_str("resize ");
                append_window_number(&mut text, load::<i32>(wp, h.win_width));
                text.push('|');
                n += 1;
            }
            wp = load(wp, h.win_next)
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
        crate::cursor::viewport::reovim_update_curswant((*h.mouse).viewport);
        for (key, o) in [
            (c"curswant", h.win_curswant),
            (c"topline", h.win_topline),
            (c"topfill", h.win_topfill),
            (c"leftcol", h.win_leftcol),
            (c"skipcol", h.win_skipcol),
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
            (c"curswant", h.win_curswant),
            (c"topline", h.win_topline),
            (c"topfill", h.win_topfill),
            (c"leftcol", h.win_leftcol),
            (c"skipcol", h.win_skipcol),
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
                    crate::cursor::viewport::reovim_set_topline(w, n, (*h.mouse).viewport)
                } else {
                    *field::<i32>(w, o) = n;
                    if key == c"curswant" {
                        *field::<i32>(w, h.win_set_curswant) = 0
                    }
                }
            }
        }
        crate::cursor::reovim_check_cursor(*h.current_win, (*(*h.mouse).viewport).cursor);
        win_new_height(h, *h.current_win, load(*h.current_win, h.win_height));
        win_new_width(h, *h.current_win, load(*h.current_win, h.win_width));
        crate::cursor::viewport::reovim_changed_window_setting(*h.current_win, (*h.mouse).viewport);
        let max = load::<i32>(*h.current_buf, h.buf_lines);
        let top = field::<i32>(*h.current_win, h.win_topline);
        if *top <= 0 {
            *top = 1
        }
        if *top > max {
            *top = max
        }
        crate::cursor::viewport::reovim_check_topfill(*h.current_win, true, (*h.mouse).viewport);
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
        *h.current_buf = load(w, h.win_buffer);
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
        (h.block)(true);
        switch_win_noblock(h, s, w, t, no_display)
    }
}
export!(reovim_switch_win,switch_win,(s:*mut SwitchWin,w:*mut c_void,t:*mut c_void,no_display:bool)->i32);
unsafe fn restore_win_noblock(h: &WindowHost, s: *mut SwitchWin, no_display: bool) {
    unsafe {
        if !(*s).tab.is_null() && frame::valid_tabpage(h, (*s).tab) {
            if no_display {
                let saved = load::<*mut c_void>(*h.current_tab, h.tab_current);
                unuse_tabpage(h, *h.current_tab);
                *field::<*mut c_void>(*h.current_tab, h.tab_current) = saved;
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
            *h.current_buf = load(*h.current_win, h.win_buffer)
        }
    }
}
export!(reovim_restore_win_noblock,restore_win_noblock,(s:*mut SwitchWin,no_display:bool)->());
unsafe fn restore_win(h: &WindowHost, s: *mut SwitchWin, no_display: bool) {
    unsafe {
        restore_win_noblock(h, s, no_display);
        (h.block)(false)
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
            && (!load::<*mut u8>(*h.current_win, h.win_localdir).is_null()
                || !load::<*mut u8>(wp, h.win_localdir).is_null()
                || (*h.current_tab != tp
                    && (!load::<*mut u8>(*h.current_tab, h.tab_localdir).is_null()
                        || !load::<*mut u8>(tp, h.tab_localdir).is_null()))
                || *h.acd != 0)
        {
            *field::<i32>(args, EXEC_STATUS) = h.dirname(cwd, h.path_size);
        }
        if load::<i32>(args, EXEC_STATUS) == 1 && *h.acd != 0 {
            let short = load::<*mut u8>(*h.current_buf, h.buf_sfname);
            if !short.is_null() && load::<*mut u8>(*h.current_buf, h.buf_fname) == short {
                *field::<*mut u8>(args, EXEC_SFNAME) = duplicate(
                    &*h.values,
                    short,
                    CStr::from_ptr(short.cast()).to_bytes().len(),
                );
            }
            h.autochdir();
            let mut autocwd = vec![0u8; h.path_size];
            if h.dirname(autocwd.as_mut_ptr(), h.path_size) == 1 {
                *field::<bool>(args, EXEC_ACD) =
                    CStr::from_ptr(cwd.cast()) == CStr::from_ptr(autocwd.as_ptr().cast());
            }
        }
        if switch_win_noblock(h, field(args, EXEC_SWITCH), wp, tp, true) == 1 {
            crate::cursor::reovim_check_cursor(*h.current_win, (*(*h.mouse).viewport).cursor);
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
            ((*h.values).free)(saved.cast());
            h.autochdir();
        } else if load::<i32>(args, EXEC_STATUS) == 1 {
            h.chdir(field(args, EXEC_CWD));
            if !saved.is_null() {
                ((*h.values).free)(load::<*mut u8>(*h.current_buf, h.buf_sfname).cast());
                *field::<*mut u8>(*h.current_buf, h.buf_sfname) = saved;
                *field::<*mut u8>(*h.current_buf, h.buf_fname) = saved;
            }
        }
        let wp = load::<*mut c_void>(args, EXEC_WIN);
        if tabpage_win_valid(h, *h.current_tab, wp) {
            let old = load::<Position>(args, EXEC_POS);
            let now = load::<Position>(wp, h.win_cursor);
            if (old.line, old.col, old.extra) != (now.line, now.col, now.extra) {
                *field::<bool>(wp, h.win_redr_status) = true;
            }
        }
        crate::cursor::reovim_check_cursor(*h.current_win, (*(*h.mouse).viewport).cursor);
        if *h.visual_active {
            crate::cursor::reovim_check_pos(*h.current_buf, h.visual, (*(*h.mouse).viewport).cursor)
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
        let args = if h.path_size == 4096 && EXEC_SIZE == core::mem::size_of::<ExecuteContext>() {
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
            || load::<bool>(target, h.win_floating)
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
        if (h.aucmd)(wp)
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
            wp = load(wp, h.win_next)
        }
        false
    }
}
export!(reovim_tabpage_win_valid,tabpage_win_valid,(tp:*mut c_void,win:*mut c_void)->bool);
unsafe fn win_find_by_handle(h: &WindowHost, id: i32) -> *mut c_void {
    unsafe {
        let mut wp = *h.first_win;
        while !wp.is_null() {
            if load::<i32>(wp, h.win_handle) == id {
                return wp;
            }
            wp = load(wp, h.win_next)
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
            wp = load(wp, h.win_next)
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
            load(tp, h.tab_first)
        };
        let next = load::<*mut c_void>(win, h.win_next);
        first == win && (next.is_null() || load::<bool>(next, h.win_floating))
    }
}
export!(reovim_one_window,one_window,(win:*mut c_void,tp:*mut c_void)->bool);
unsafe fn frame2win(h: &WindowHost, mut fr: *mut c_void) -> *mut c_void {
    unsafe {
        loop {
            let wp = load::<*mut c_void>(fr, h.frame_win);
            if !wp.is_null() {
                return wp;
            }
            fr = load(fr, h.frame_child)
        }
    }
}
export!(reovim_frame2win,frame2win,(fr:*mut c_void)->*mut c_void);
unsafe fn frame_has_win(h: &WindowHost, fr: *mut c_void, wp: *mut c_void) -> bool {
    unsafe {
        if load::<u8>(fr, h.frame_layout) == 0 {
            return load::<*mut c_void>(fr, h.frame_win) == wp;
        }
        let mut child = load::<*mut c_void>(fr, h.frame_child);
        while !child.is_null() {
            if frame_has_win(h, child, wp) {
                return true;
            }
            child = load(child, h.frame_next)
        }
        false
    }
}
export!(reovim_frame_has_win,frame_has_win,(fr:*mut c_void,wp:*mut c_void)->bool);
unsafe fn is_bottom_win(h: &WindowHost, wp: *mut c_void) -> bool {
    unsafe {
        let mut fr = load::<*mut c_void>(wp, h.win_frame);
        loop {
            let parent = load::<*mut c_void>(fr, h.frame_parent);
            if parent.is_null() {
                return true;
            }
            if load::<u8>(parent, h.frame_layout) == 2
                && !load::<*mut c_void>(fr, h.frame_next).is_null()
            {
                return false;
            }
            fr = parent
        }
    }
}
export!(reovim_is_bottom_win,is_bottom_win,(wp:*mut c_void)->bool);
unsafe fn fixed_frame<const HEIGHT: bool>(h: &WindowHost, fr: *mut c_void) -> bool {
    let height = HEIGHT;
    unsafe {
        let wp = load::<*mut c_void>(fr, h.frame_win);
        if !wp.is_null() {
            return load::<i32>(
                wp,
                if height {
                    h.win_fixheight
                } else {
                    WIN_FIXWIDTH
                },
            ) != 0;
        }
        let any = load::<u8>(fr, h.frame_layout) == if height { 1 } else { 2 };
        let mut child = load::<*mut c_void>(fr, h.frame_child);
        while !child.is_null() {
            let fixed = fixed_frame::<HEIGHT>(h, child);
            if fixed == any {
                return any;
            }
            child = load(child, h.frame_next)
        }
        !any
    }
}
unsafe fn frame_fixed_height(h: &WindowHost, fr: *mut c_void) -> bool {
    unsafe { fixed_frame::<true>(h, fr) }
}
export!(reovim_frame_fixed_height,frame_fixed_height,(fr:*mut c_void)->bool);
unsafe fn frame_fixed_width(h: &WindowHost, fr: *mut c_void) -> bool {
    unsafe { fixed_frame::<false>(h, fr) }
}
export!(reovim_frame_fixed_width,frame_fixed_width,(fr:*mut c_void)->bool);
unsafe fn frame_fix_width(h: &WindowHost, wp: *mut c_void) {
    unsafe {
        *field::<i32>(load(wp, h.win_frame), h.frame_width) =
            load::<i32>(wp, h.win_width) + load::<i32>(wp, h.win_vsep)
    }
}
export!(reovim_frame_fix_width,frame_fix_width,(wp:*mut c_void)->());
unsafe fn frame_fix_height(h: &WindowHost, wp: *mut c_void) {
    unsafe {
        *field::<i32>(load(wp, h.win_frame), h.frame_height) = load::<i32>(wp, h.win_height)
            + load::<i32>(wp, h.win_hsep)
            + load::<i32>(wp, h.win_status_height)
    }
}
export!(reovim_frame_fix_height,frame_fix_height,(wp:*mut c_void)->());
unsafe fn unuse_tabpage(h: &WindowHost, tp: *mut c_void) {
    unsafe {
        for (offset, value) in [
            (h.tab_frame, *h.topframe),
            (h.tab_first, *h.first_win),
            (TAB_LAST, *h.last_win),
            (h.tab_current, *h.current_win),
        ] {
            *field::<*mut c_void>(tp, offset) = value
        }
    }
}
export!(reovim_unuse_tabpage,unuse_tabpage,(tp:*mut c_void)->());
unsafe fn use_tabpage(h: &WindowHost, tp: *mut c_void) {
    unsafe {
        *h.current_tab = tp;
        *h.topframe = load(tp, h.tab_frame);
        *h.first_win = load(tp, h.tab_first);
        *h.last_win = load(tp, TAB_LAST);
        *h.current_win = load(tp, h.tab_current)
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
            tp = load(tp, h.tab_next)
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
            tp = load(tp, h.tab_next)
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
                wp = load(wp, h.win_next)
            }
            tp = load(tp, h.tab_next)
        }
        ptr::null_mut()
    }
}
export!(reovim_win_find_tabpage,win_find_tabpage,(target:*mut c_void)->*mut c_void);
unsafe fn frame_append(h: &WindowHost, after: *mut c_void, fr: *mut c_void) {
    unsafe {
        let next = load::<*mut c_void>(after, h.frame_next);
        *field::<*mut c_void>(fr, h.frame_next) = next;
        *field::<*mut c_void>(after, h.frame_next) = fr;
        if !next.is_null() {
            *field::<*mut c_void>(next, h.frame_prev) = fr
        }
        *field::<*mut c_void>(fr, h.frame_prev) = after
    }
}
export!(reovim_frame_append,frame_append,(after:*mut c_void,fr:*mut c_void)->());
unsafe fn frame_insert(h: &WindowHost, before: *mut c_void, fr: *mut c_void) {
    unsafe {
        let prev = load::<*mut c_void>(before, h.frame_prev);
        *field::<*mut c_void>(fr, h.frame_next) = before;
        *field::<*mut c_void>(fr, h.frame_prev) = prev;
        *field::<*mut c_void>(before, h.frame_prev) = fr;
        if !prev.is_null() {
            *field::<*mut c_void>(prev, h.frame_next) = fr
        } else {
            *field::<*mut c_void>(load(fr, h.frame_parent), h.frame_child) = fr
        }
    }
}
export!(reovim_frame_insert,frame_insert,(before:*mut c_void,fr:*mut c_void)->());
unsafe fn frame_remove(h: &WindowHost, fr: *mut c_void) {
    unsafe {
        let prev = load::<*mut c_void>(fr, h.frame_prev);
        let next = load::<*mut c_void>(fr, h.frame_next);
        if !prev.is_null() {
            *field::<*mut c_void>(prev, h.frame_next) = next
        } else {
            *field::<*mut c_void>(load(fr, h.frame_parent), h.frame_child) = next
        }
        if !next.is_null() {
            *field::<*mut c_void>(next, h.frame_prev) = prev
        }
    }
}
export!(reovim_frame_remove,frame_remove,(fr:*mut c_void)->());
unsafe fn set_fraction(h: &WindowHost, wp: *mut c_void) {
    unsafe {
        let height = load::<i32>(wp, h.win_view_height);
        if height > 1 {
            *field::<i32>(wp, WIN_FRACTION) =
                (load::<i32>(wp, h.win_wrow) * FRACTION_MULT + FRACTION_MULT / 2) / height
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
        while load::<bool>(wp, h.win_floating) {
            wp = load(wp, h.win_prev)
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
                if load::<i32>(wp, h.win_handle) == id {
                    if visible {
                        *tab = t;
                        *win = w
                    }
                    return;
                }
                w += i32::from(visible);
                wp = load(wp, h.win_next)
            }
            tp = load(tp, h.tab_next);
            t += 1
        }
    }
}
export!(reovim_win_get_tabwin,win_get_tabwin,(id:i32,tab:*mut i32,win:*mut i32)->());
unsafe fn check_can_set_curbuf_forceit(h: &WindowHost, force: i32) -> bool {
    unsafe {
        if force == 0 && load::<i32>(*h.current_win, h.win_fixbuf) != 0 {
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
        let copy = ((*h.values).calloc)(1, FRAME_SIZE);
        *out = copy;
        *field::<u8>(copy, h.frame_layout) = load(fr, h.frame_layout);
        *field::<i32>(copy, h.frame_width) = load(fr, h.frame_width);
        *field::<i32>(copy, h.frame_height) = load(fr, h.frame_height);
        let next = load::<*mut c_void>(fr, h.frame_next);
        if !next.is_null() {
            make_snapshot_rec(h, next, field(copy, h.frame_next))
        }
        let child = load::<*mut c_void>(fr, h.frame_child);
        if !child.is_null() {
            make_snapshot_rec(h, child, field(copy, h.frame_child))
        }
        if load::<u8>(fr, h.frame_layout) == 0
            && load::<*mut c_void>(fr, h.frame_win) == *h.current_win
        {
            *field::<*mut c_void>(copy, h.frame_win) = *h.current_win
        }
    }
}
export!(reovim_make_snapshot_rec,make_snapshot_rec,(fr:*mut c_void,out:*mut *mut c_void)->());
unsafe fn clear_snapshot_rec(h: &WindowHost, fr: *mut c_void) {
    unsafe {
        if !fr.is_null() {
            clear_snapshot_rec(h, load(fr, h.frame_next));
            clear_snapshot_rec(h, load(fr, h.frame_child));
            ((*h.values).free)(fr)
        }
    }
}
export!(reovim_clear_snapshot_rec,clear_snapshot_rec,(fr:*mut c_void)->());
unsafe fn get_snapshot_curwin_rec(h: &WindowHost, fr: *mut c_void) -> *mut c_void {
    unsafe {
        for off in [h.frame_next, h.frame_child] {
            let child = load::<*mut c_void>(fr, off);
            if !child.is_null() {
                let wp = get_snapshot_curwin_rec(h, child);
                if !wp.is_null() {
                    return wp;
                }
            }
        }
        load(fr, h.frame_win)
    }
}
export!(reovim_get_snapshot_curwin_rec,get_snapshot_curwin_rec,(fr:*mut c_void)->*mut c_void);
unsafe fn get_snapshot_curwin(h: &WindowHost, index: i32) -> *mut c_void {
    unsafe {
        let fr = *field::<*mut c_void>(*h.current_tab, TAB_SNAPSHOT).offset(index as isize);
        if fr.is_null() {
            ptr::null_mut()
        } else {
            get_snapshot_curwin_rec(h, fr)
        }
    }
}
export!(reovim_get_snapshot_curwin,get_snapshot_curwin,(index:i32)->*mut c_void);
unsafe fn check_snapshot_rec(h: &WindowHost, sn: *mut c_void, fr: *mut c_void) -> i32 {
    unsafe {
        if load::<u8>(sn, h.frame_layout) != load::<u8>(fr, h.frame_layout) {
            return 0;
        }
        for off in [h.frame_next, h.frame_child] {
            let a = load::<*mut c_void>(sn, off);
            let b = load::<*mut c_void>(fr, off);
            if a.is_null() != b.is_null() || (!a.is_null() && check_snapshot_rec(h, a, b) == 0) {
                return 0;
            }
        }
        let wp = load::<*mut c_void>(sn, h.frame_win);
        i32::from(wp.is_null() || tabpage_win_valid(h, *h.current_tab, wp))
    }
}
export!(reovim_check_snapshot_rec,check_snapshot_rec,(sn:*mut c_void,fr:*mut c_void)->i32);
unsafe fn frame_check_dimension(h: &WindowHost, fr: *mut c_void, value: i32, height: bool) -> bool {
    unsafe {
        let off = if height {
            h.frame_height
        } else {
            h.frame_width
        };
        if load::<i32>(fr, off) != value {
            return false;
        }
        if load::<u8>(fr, h.frame_layout) == if height { 1 } else { 2 } {
            let mut child = load::<*mut c_void>(fr, h.frame_child);
            while !child.is_null() {
                if load::<i32>(child, off) != value {
                    return false;
                }
                child = load(child, h.frame_next)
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
        let wp = load::<*mut c_void>(fr, h.frame_win);
        if !wp.is_null() {
            let min = if height { *h.min_height } else { *h.min_width };
            let wanted = if height {
                *h.wanted_height
            } else {
                *h.wanted_width
            };
            let extra = if height {
                load::<i32>(wp, h.win_bar_height)
                    + load::<i32>(wp, h.win_hsep)
                    + load::<i32>(wp, h.win_status_height)
            } else {
                load::<i32>(wp, h.win_vsep)
            };
            let mut value = (if wp == next { wanted } else { min }) as i32 + extra;
            if wp != next && wp == *h.current_win && next.is_null() && min == 0 {
                value += 1
            }
            return value;
        }
        let maximum = load::<u8>(fr, h.frame_layout) == if height { 1 } else { 2 };
        let mut value = 0;
        let mut child = load::<*mut c_void>(fr, h.frame_child);
        while !child.is_null() {
            let n = frame_minimum::<HEIGHT>(h, child, next);
            value = if maximum { value.max(n) } else { value + n };
            child = load(child, h.frame_next)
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
        if load::<i32>(wp, h.win_height) == height {
            return;
        }
        *field::<i32>(wp, h.win_height) = height;
        *field::<bool>(wp, WIN_POS_CHANGED) = true;
        crate::value::window::frame::reovim_win_set_inner_size(wp, true, h)
    }
}
export!(reovim_win_new_height,win_new_height,(wp:*mut c_void,height:i32)->());
unsafe fn win_new_width(h: &WindowHost, wp: *mut c_void, width: i32) {
    unsafe {
        *field::<i32>(wp, h.win_width) = width.max(0);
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
        let layout = load::<u8>(fr, h.frame_layout);
        if layout == 0 {
            let wp = load::<*mut c_void>(fr, h.frame_win);
            let mut current = fr;
            loop {
                let parent = load::<*mut c_void>(current, h.frame_parent);
                if parent.is_null() {
                    *field::<i32>(wp, h.win_vsep) = 0;
                    break;
                }
                if load::<u8>(parent, h.frame_layout) == 1
                    && !load::<*mut c_void>(current, h.frame_next).is_null()
                {
                    break;
                }
                current = parent
            }
            win_new_width(h, wp, width - load::<i32>(wp, h.win_vsep));
        } else if layout == 2 {
            loop {
                let mut child = load::<*mut c_void>(fr, h.frame_child);
                while !child.is_null() {
                    frame_new_width(h, child, width, leftfirst, fixed);
                    let actual = load::<i32>(child, h.frame_width);
                    if actual > width {
                        width = actual;
                        break;
                    }
                    child = load(child, h.frame_next)
                }
                if child.is_null() {
                    break;
                }
            }
        } else {
            let mut child = load::<*mut c_void>(fr, h.frame_child);
            if fixed {
                while frame_fixed_width(h, child) {
                    child = load(child, h.frame_next);
                    if child.is_null() {
                        return;
                    }
                }
            }
            if !leftfirst {
                while !load::<*mut c_void>(child, h.frame_next).is_null() {
                    child = load(child, h.frame_next)
                }
                if fixed {
                    while frame_fixed_width(h, child) {
                        child = load(child, h.frame_prev)
                    }
                }
            }
            let mut extra = width - load::<i32>(fr, h.frame_width);
            if extra < 0 {
                while !child.is_null() {
                    let minimum = frame_minwidth(h, child, ptr::null_mut());
                    let old = load::<i32>(child, h.frame_width);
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
                                h.frame_next
                            } else {
                                h.frame_prev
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
                    load::<i32>(child, h.frame_width) + extra,
                    leftfirst,
                    fixed,
                )
            }
        }
        *field::<i32>(fr, h.frame_width) = width;
    }
}
export!(reovim_frame_new_width,frame_new_width,(fr:*mut c_void,width:i32,leftfirst:bool,fixed:bool)->());
unsafe fn frame_add_edge(h: &WindowHost, fr: *mut c_void, status: bool) {
    unsafe {
        let layout = load::<u8>(fr, h.frame_layout);
        if layout == 0 {
            let wp = load::<*mut c_void>(fr, h.frame_win);
            *field::<i32>(
                wp,
                if status {
                    h.win_status_height
                } else {
                    h.win_hsep
                },
            ) = 1
        } else if layout == 1 {
            let mut child = load::<*mut c_void>(fr, h.frame_child);
            while !child.is_null() {
                frame_add_edge(h, child, status);
                child = load(child, h.frame_next)
            }
        } else {
            let mut child = load::<*mut c_void>(fr, h.frame_child);
            while !load::<*mut c_void>(child, h.frame_next).is_null() {
                child = load(child, h.frame_next)
            }
            frame_add_edge(h, child, status)
        }
    }
}
unsafe fn frame_add_statusline(h: &WindowHost, fr: *mut c_void) {
    unsafe { frame_add_edge(h, fr, true) }
}
export!(reovim_frame_add_statusline,frame_add_statusline,(fr:*mut c_void)->());
unsafe fn frame_add_hsep(h: &WindowHost, fr: *mut c_void) {
    unsafe { frame_add_edge(h, fr, false) }
}
export!(reovim_frame_add_hsep,frame_add_hsep,(fr:*mut c_void)->());
unsafe fn frame_set_vsep(h: &WindowHost, fr: *mut c_void, add: bool) {
    unsafe {
        let layout = load::<u8>(fr, h.frame_layout);
        if layout == 0 {
            let wp = load::<*mut c_void>(fr, h.frame_win);
            let width = load::<i32>(wp, h.win_width);
            let separator = load::<i32>(wp, h.win_vsep);
            if add && separator == 0 {
                if width > 0 {
                    win_new_width(h, wp, width - 1)
                }
                *field::<i32>(wp, h.win_vsep) = 1
            } else if !add && separator == 1 {
                win_new_width(h, wp, width + 1);
                *field::<i32>(wp, h.win_vsep) = 0
            }
        } else if layout == 2 {
            let mut child = load::<*mut c_void>(fr, h.frame_child);
            while !child.is_null() {
                frame_set_vsep(h, child, add);
                child = load(child, h.frame_next)
            }
        } else {
            let mut child = load::<*mut c_void>(fr, h.frame_child);
            while !load::<*mut c_void>(child, h.frame_next).is_null() {
                child = load(child, h.frame_next)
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
        match *h.show_tabline {
            0 => 0,
            1 => i32::from(!load::<*mut c_void>(*h.first_tab, h.tab_next).is_null()),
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
        if load::<*mut c_void>(fr, h.frame_parent).is_null() && set_ch {
            let min = retired::reovim_window_min_ch();
            let new = (*min).max(
                *h.command_height + i64::from(load::<i32>(fr, h.frame_height)) - i64::from(height),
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
        let wp = load::<*mut c_void>(fr, h.frame_win);
        if !wp.is_null() {
            if is_bottom_win(h, wp) {
                *field::<i32>(wp, h.win_hsep) = 0
            }
            win_new_height(
                h,
                wp,
                height - load::<i32>(wp, h.win_hsep) - load::<i32>(wp, h.win_status_height),
            );
        } else if load::<u8>(fr, h.frame_layout) == 1 {
            loop {
                let mut child = load::<*mut c_void>(fr, h.frame_child);
                while !child.is_null() {
                    frame_new_height(h, child, height, topfirst, fixed, set_ch);
                    let actual = load::<i32>(child, h.frame_height);
                    if actual > height {
                        height = actual;
                        break;
                    }
                    child = load(child, h.frame_next)
                }
                if child.is_null() {
                    break;
                }
            }
        } else {
            let mut child = load::<*mut c_void>(fr, h.frame_child);
            if fixed {
                while frame_fixed_height(h, child) {
                    child = load(child, h.frame_next);
                    if child.is_null() {
                        return;
                    }
                }
            }
            if !topfirst {
                while !load::<*mut c_void>(child, h.frame_next).is_null() {
                    child = load(child, h.frame_next)
                }
                if fixed {
                    while frame_fixed_height(h, child) {
                        child = load(child, h.frame_prev)
                    }
                }
            }
            let mut extra = height - load::<i32>(fr, h.frame_height);
            if extra < 0 {
                while !child.is_null() {
                    let minimum = frame_minheight(h, child, ptr::null_mut());
                    let old = load::<i32>(child, h.frame_height);
                    if old + extra < minimum {
                        extra += old - minimum;
                        frame_new_height(h, child, minimum, topfirst, fixed, set_ch)
                    } else {
                        frame_new_height(h, child, old + extra, topfirst, fixed, set_ch);
                        break;
                    }
                    loop {
                        child = load(child, if topfirst { h.frame_next } else { h.frame_prev });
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
                    load::<i32>(child, h.frame_height) + extra,
                    topfirst,
                    fixed,
                    set_ch,
                )
            }
        }
        *field::<i32>(fr, h.frame_height) = height;
    }
}
export!(reovim_frame_new_height,frame_new_height,(fr:*mut c_void,height:i32,topfirst:bool,fixed:bool,set_ch:bool)->());
unsafe fn frame_add_height(h: &WindowHost, mut fr: *mut c_void, n: i32) {
    unsafe {
        frame_new_height(
            h,
            fr,
            load::<i32>(fr, h.frame_height) + n,
            false,
            false,
            false,
        );
        loop {
            fr = load(fr, h.frame_parent);
            if fr.is_null() {
                break;
            }
            *field::<i32>(fr, h.frame_height) += n
        }
    }
}
export!(reovim_frame_add_height,frame_add_height,(fr:*mut c_void,n:i32)->());
unsafe fn frame_comp_pos(h: &WindowHost, fr: *mut c_void, row: *mut i32, col: *mut i32) {
    unsafe {
        let wp = load::<*mut c_void>(fr, h.frame_win);
        if !wp.is_null() {
            if load::<i32>(wp, h.win_row) != *row || load::<i32>(wp, h.win_col) != *col {
                *field::<i32>(wp, h.win_row) = *row;
                *field::<i32>(wp, h.win_col) = *col;
                h.redraw(wp);
                *field::<bool>(wp, h.win_redr_status) = true;
                *field::<bool>(wp, WIN_POS_CHANGED) = true
            }
            let height = load::<i32>(wp, h.win_height)
                + load::<i32>(wp, h.win_hsep)
                + load::<i32>(wp, h.win_status_height);
            *row += height.min(load(fr, h.frame_height));
            *col += load::<i32>(wp, h.win_width) + load::<i32>(wp, h.win_vsep)
        } else {
            let (startrow, startcol) = (*row, *col);
            let mut child = load::<*mut c_void>(fr, h.frame_child);
            while !child.is_null() {
                if load::<u8>(fr, h.frame_layout) == 1 {
                    *row = startrow
                } else {
                    *col = startcol
                }
                frame_comp_pos(h, child, row, col);
                child = load(child, h.frame_next)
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
        while !wp.is_null() && load::<bool>(wp, h.win_floating) {
            if load::<i32>(wp, WIN_RELATIVE) == RELATIVE_WINDOW {
                *field::<bool>(wp, WIN_POS_CHANGED) = true
            }
            wp = load(wp, h.win_prev)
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
            let mut n = frame_minheight(h, load(tp, h.tab_frame), ptr::null_mut());
            let ch = if tp == *h.current_tab {
                *h.command_height
            } else {
                load::<i64>(tp, TAB_CH_USED)
            };
            if ch > 0 {
                n += 1
            }
            total = total.max(n);
            tp = load(tp, h.tab_next)
        }
        total + tabline_height(h) + global_stl_height(h)
    }
}
export!(reovim_min_rows_for_all_tabpages,min_rows_for_all_tabpages,()->i32);
unsafe fn restore_snapshot_rec(h: &WindowHost, sn: *mut c_void, fr: *mut c_void) -> *mut c_void {
    unsafe {
        let mut wp = ptr::null_mut();
        let height = load::<i32>(sn, h.frame_height);
        let width = load::<i32>(sn, h.frame_width);
        *field::<i32>(fr, h.frame_height) = height;
        *field::<i32>(fr, h.frame_width) = width;
        if load::<u8>(fr, h.frame_layout) == 0 {
            frame_new_height(h, fr, height, false, false, false);
            frame_new_width(h, fr, width, false, false);
            wp = load(sn, h.frame_win)
        }
        for off in [h.frame_next, h.frame_child] {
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
            && load::<i32>(sn, h.frame_width) == load::<i32>(fr, h.frame_width)
            && load::<i32>(sn, h.frame_height) == load::<i32>(fr, h.frame_height)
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

/// # Safety
/// `out` has room for `capacity` usize values; it may be null only at capacity zero.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_window_layout(out: *mut usize, capacity: usize) -> usize {
    let values = [
        core::mem::size_of::<BufferRef>(),
        core::mem::align_of::<BufferRef>(),
        core::mem::offset_of!(BufferRef, buffer),
        core::mem::offset_of!(BufferRef, number),
        core::mem::offset_of!(BufferRef, free_count),
        core::mem::size_of::<ApiError>(),
        core::mem::align_of::<ApiError>(),
        core::mem::offset_of!(ApiError, kind),
        core::mem::offset_of!(ApiError, message),
        core::mem::size_of::<ExecuteContext>(),
        core::mem::align_of::<ExecuteContext>(),
        core::mem::offset_of!(ExecuteContext, window),
        core::mem::offset_of!(ExecuteContext, position),
        core::mem::offset_of!(ExecuteContext, cwd),
        core::mem::offset_of!(ExecuteContext, status),
        core::mem::offset_of!(ExecuteContext, acd),
        core::mem::offset_of!(ExecuteContext, short_name),
        core::mem::offset_of!(ExecuteContext, switch),
        core::mem::size_of::<WindowHost>(),
        core::mem::align_of::<WindowHost>(),
        core::mem::offset_of!(WindowHost, values),
        core::mem::offset_of!(WindowHost, mouse),
        core::mem::offset_of!(WindowHost, current_win),
        core::mem::offset_of!(WindowHost, first_win),
        core::mem::offset_of!(WindowHost, last_win),
        core::mem::offset_of!(WindowHost, prev_win),
        core::mem::offset_of!(WindowHost, current_tab),
        core::mem::offset_of!(WindowHost, first_tab),
        core::mem::offset_of!(WindowHost, last_tab),
        core::mem::offset_of!(WindowHost, current_buf),
        core::mem::offset_of!(WindowHost, command_win),
        core::mem::offset_of!(WindowHost, visual_active),
        core::mem::offset_of!(WindowHost, win_next),
        core::mem::offset_of!(WindowHost, win_handle),
        core::mem::offset_of!(WindowHost, win_buffer),
        core::mem::offset_of!(WindowHost, win_hide),
        core::mem::offset_of!(WindowHost, win_focusable),
        core::mem::offset_of!(WindowHost, win_floating),
        core::mem::offset_of!(WindowHost, win_preview),
        core::mem::offset_of!(WindowHost, win_llist),
        core::mem::offset_of!(WindowHost, win_vars),
        core::mem::offset_of!(WindowHost, win_cursor),
        core::mem::offset_of!(WindowHost, win_height),
        core::mem::offset_of!(WindowHost, win_width),
        core::mem::offset_of!(WindowHost, win_view_height),
        core::mem::offset_of!(WindowHost, win_view_width),
        core::mem::offset_of!(WindowHost, win_status_height),
        core::mem::offset_of!(WindowHost, win_bar_height),
        core::mem::offset_of!(WindowHost, win_row),
        core::mem::offset_of!(WindowHost, win_col),
        core::mem::offset_of!(WindowHost, win_topline),
        core::mem::offset_of!(WindowHost, win_botline),
        core::mem::offset_of!(WindowHost, win_leftcol),
        core::mem::offset_of!(WindowHost, win_skipcol),
        core::mem::offset_of!(WindowHost, win_topfill),
        core::mem::offset_of!(WindowHost, win_curswant),
        core::mem::offset_of!(WindowHost, win_set_curswant),
        core::mem::offset_of!(WindowHost, win_wcol),
        core::mem::offset_of!(WindowHost, win_wrow),
        core::mem::offset_of!(WindowHost, tab_next),
        core::mem::offset_of!(WindowHost, tab_current),
        core::mem::offset_of!(WindowHost, tab_first),
        core::mem::offset_of!(WindowHost, tab_prev),
        core::mem::offset_of!(WindowHost, tab_vars),
        core::mem::offset_of!(WindowHost, tab_frame),
        core::mem::offset_of!(WindowHost, buf_number),
        core::mem::offset_of!(WindowHost, buf_lines),
        core::mem::offset_of!(WindowHost, frame_layout),
        core::mem::offset_of!(WindowHost, frame_win),
        core::mem::offset_of!(WindowHost, frame_child),
        core::mem::offset_of!(WindowHost, frame_next),
        core::mem::offset_of!(WindowHost, aucmd),
        core::mem::offset_of!(WindowHost, end_visual),
        core::mem::offset_of!(WindowHost, block),
        core::mem::offset_of!(WindowHost, acd),
        core::mem::offset_of!(WindowHost, visual),
        core::mem::offset_of!(WindowHost, cmdwin_type),
        core::mem::offset_of!(WindowHost, win_localdir),
        core::mem::offset_of!(WindowHost, tab_localdir),
        core::mem::offset_of!(WindowHost, buf_sfname),
        core::mem::offset_of!(WindowHost, buf_fname),
        core::mem::offset_of!(WindowHost, win_redr_status),
        core::mem::offset_of!(WindowHost, path_size),
        core::mem::offset_of!(WindowHost, topframe),
        core::mem::offset_of!(WindowHost, win_frame),
        core::mem::offset_of!(WindowHost, win_prev),
        core::mem::offset_of!(WindowHost, win_fixheight),
        core::mem::offset_of!(WindowHost, win_fixbuf),
        core::mem::offset_of!(WindowHost, win_vsep),
        core::mem::offset_of!(WindowHost, win_hsep),
        core::mem::offset_of!(WindowHost, frame_parent),
        core::mem::offset_of!(WindowHost, frame_prev),
        core::mem::offset_of!(WindowHost, frame_height),
        core::mem::offset_of!(WindowHost, frame_width),
        core::mem::offset_of!(WindowHost, min_height),
        core::mem::offset_of!(WindowHost, wanted_height),
        core::mem::offset_of!(WindowHost, min_width),
        core::mem::offset_of!(WindowHost, wanted_width),
        core::mem::offset_of!(WindowHost, command_height),
        core::mem::offset_of!(WindowHost, show_tabline),
        core::mem::offset_of!(WindowHost, last_status),
        core::mem::offset_of!(WindowHost, rows),
        core::mem::offset_of!(WindowHost, winbar),
        core::mem::offset_of!(WindowHost, columns),
        core::mem::offset_of!(WindowHost, cmdline_row),
        core::mem::offset_of!(WindowHost, redraw_cmdline),
        core::mem::offset_of!(WindowHost, win_config_height),
        core::mem::offset_of!(WindowHost, win_config_width),
        core::mem::offset_of!(WindowHost, win_localbar),
        core::mem::offset_of!(WindowHost, win_status_click),
        core::mem::offset_of!(WindowHost, win_status_click_size),
        core::mem::offset_of!(WindowHost, win_bar_click),
        core::mem::offset_of!(WindowHost, win_bar_click_size),
        core::mem::offset_of!(WindowHost, redraw_level),
        core::mem::offset_of!(WindowHost, update_invalid),
        core::mem::offset_of!(WindowHost, win_valid),
        core::mem::offset_of!(WindowHost, split_below),
        core::mem::offset_of!(WindowHost, split_right),
        core::mem::offset_of!(WindowHost, lastused_tab),
        core::mem::offset_of!(WindowHost, tabclose_flags),
        core::mem::offset_of!(WindowHost, win_row_offset),
        core::mem::offset_of!(WindowHost, win_foldcolumn),
        core::mem::offset_of!(WindowHost, skip_scroll_fix),
        core::mem::offset_of!(WindowHost, tab_move_disallowed),
        core::mem::offset_of!(WindowHost, redraw_tabline),
        core::mem::offset_of!(WindowHost, win_scrollbind),
        core::mem::offset_of!(WindowHost, win_width_request),
        core::mem::offset_of!(WindowHost, win_height_request),
        core::mem::offset_of!(WindowHost, win_lines_valid),
        core::mem::offset_of!(WindowHost, win_border_adj),
        core::mem::offset_of!(WindowHost, win_col_offset),
        core::mem::offset_of!(WindowHost, win_scroll),
        core::mem::offset_of!(WindowHost, buf_terminal),
        core::mem::offset_of!(WindowHost, split_keep),
        core::mem::offset_of!(WindowHost, exiting),
        core::mem::offset_of!(WindowHost, folding),
        core::mem::offset_of!(WindowHost, terminal_size),
        core::mem::offset_of!(WindowHost, skip_cursor_fix),
        core::mem::offset_of!(WindowHost, skip_update_topline),
        core::mem::offset_of!(WindowHost, beep),
        core::mem::offset_of!(WindowHost, reset_visual),
        core::mem::offset_of!(WindowHost, win_conceal),
        core::mem::offset_of!(WindowHost, msg_scrolled),
        core::mem::offset_of!(WindowHost, redraw_line),
        core::mem::offset_of!(WindowHost, win_grid),
        core::mem::offset_of!(WindowHost, tab_max),
        core::mem::offset_of!(WindowHost, restart_edit),
        core::mem::offset_of!(WindowHost, mode_displayed),
        core::mem::offset_of!(WindowHost, clear_cmdline),
        core::mem::offset_of!(WindowHost, stop_insert),
        core::mem::offset_of!(WindowHost, state),
        core::mem::offset_of!(WindowHost, buf_prompt_insert),
        core::mem::offset_of!(WindowHost, starting),
        core::mem::offset_of!(WindowHost, diff_scrollbind),
        core::mem::offset_of!(WindowHost, enter_autocmd),
        core::mem::offset_of!(WindowHost, leave_autocmd),
        core::mem::offset_of!(WindowHost, win_alist),
        core::mem::offset_of!(WindowHost, win_arg_index),
        core::mem::offset_of!(WindowHost, grid_handle),
        core::mem::offset_of!(WindowHost, cmdline_win),
        core::mem::offset_of!(WindowHost, invalid_argument),
        core::mem::offset_of!(WindowHost, window_option),
        core::mem::offset_of!(WindowHost, equal_always),
        core::mem::offset_of!(WindowHost, split_modifiers),
        core::mem::offset_of!(WindowHost, split_vertical),
        core::mem::offset_of!(WindowHost, buf_windows),
        core::mem::offset_of!(WindowHost, win_llist_ref),
        core::mem::offset_of!(WindowHost, equal_direction),
        core::mem::offset_of!(WindowHost, first_buffer),
        core::mem::offset_of!(WindowHost, cmdwin_old_win),
        core::mem::offset_of!(WindowHost, cmdwin_result),
        core::mem::offset_of!(WindowHost, buf_listed),
        core::mem::offset_of!(WindowHost, win_locked),
        core::mem::offset_of!(WindowHost, buffer_changed),
        core::mem::offset_of!(WindowHost, has_event),
        core::mem::offset_of!(WindowHost, switchbuf_flags),
        core::mem::offset_of!(WindowHost, switchbuf_useopen),
        core::mem::offset_of!(WindowHost, switchbuf_usetab),
        core::mem::offset_of!(WindowHost, tab_modifier),
        core::mem::offset_of!(WindowHost, postponed_tab),
        core::mem::offset_of!(WindowHost, redrawing_disabled),
        core::mem::offset_of!(WindowHost, buffer_locked),
        core::mem::offset_of!(WindowHost, command_size),
        core::mem::offset_of!(WindowHost, global_dir),
        core::mem::offset_of!(WindowHost, last_chdir_reason),
        core::mem::offset_of!(WindowHost, cmdwin_buffer),
        core::mem::offset_of!(WindowHost, aucmd_items),
        core::mem::offset_of!(WindowHost, aucmd_count),
        core::mem::offset_of!(WindowHost, config_size),
        core::mem::offset_of!(WindowHost, config_cmdline_offset),
        core::mem::offset_of!(WindowHost, init_config),
        core::mem::offset_of!(WindowHost, win_winvar),
        core::mem::offset_of!(WindowHost, tab_winvar),
        core::mem::offset_of!(WindowHost, tab_handle),
        core::mem::offset_of!(WindowHost, tab_diff_invalid),
        core::mem::offset_of!(WindowHost, win_scbind_pos),
        core::mem::offset_of!(WindowHost, win_config),
        core::mem::offset_of!(WindowHost, win_viewport_invalid),
        core::mem::offset_of!(WindowHost, win_ns_hl),
        core::mem::offset_of!(WindowHost, win_scrolloff),
        core::mem::offset_of!(WindowHost, win_cursorbind),
        core::mem::offset_of!(WindowHost, global_alist),
        core::mem::offset_of!(WindowHost, win_onebuf_options),
        core::mem::offset_of!(WindowHost, win_lines),
        core::mem::offset_of!(WindowHost, win_statuscol_click),
        core::mem::offset_of!(WindowHost, win_statuscol_click_size),
        core::mem::offset_of!(WindowHost, buffer_next),
        core::mem::offset_of!(WindowHost, buffer_infos_size),
        core::mem::offset_of!(WindowHost, buffer_infos_items),
        core::mem::offset_of!(WindowHost, autocmd_busy),
        core::mem::offset_of!(WindowHost, pending_free_win),
        core::mem::offset_of!(WindowHost, enter_undo),
        core::mem::offset_of!(WindowHost, event_winnew),
        core::mem::offset_of!(WindowHost, virtual_active),
        core::mem::offset_of!(WindowHost, confirm),
        core::mem::offset_of!(WindowHost, write_enabled),
        core::mem::offset_of!(WindowHost, command_flags),
        core::mem::offset_of!(WindowHost, cmdline_row_mut),
        core::mem::offset_of!(WindowHost, message_row),
        core::mem::offset_of!(WindowHost, full_screen),
        core::mem::offset_of!(WindowHost, config_width),
        core::mem::offset_of!(WindowHost, config_height),
        core::mem::offset_of!(WindowHost, config_mouse),
        core::mem::offset_of!(WindowHost, win_empty_rows),
        core::mem::offset_of!(WindowHost, win_redraw_type),
        core::mem::offset_of!(WindowHost, win_diff),
        core::mem::offset_of!(WindowHost, ruler),
        core::mem::offset_of!(WindowHost, config_row),
        core::mem::offset_of!(WindowHost, config_col),
        core::mem::offset_of!(WindowHost, config_anchor),
        core::mem::offset_of!(WindowHost, config_hide),
        core::mem::offset_of!(WindowHost, win_gridview),
        core::mem::offset_of!(WindowHost, default_grid),
        core::mem::offset_of!(WindowHost, empty_option),
        core::mem::offset_of!(WindowHost, win_statusline),
        core::mem::offset_of!(WindowHost, no_mapping),
        core::mem::offset_of!(WindowHost, allow_keys),
        core::mem::offset_of!(WindowHost, tag_preview),
        core::mem::offset_of!(WindowHost, preview_height),
        core::mem::offset_of!(WindowHost, postponed_split),
        core::mem::offset_of!(WindowHost, win_number),
        core::mem::offset_of!(WindowHost, win_relativenumber),
        core::mem::offset_of!(WindowHost, win_cursorline),
        core::mem::offset_of!(WindowHost, win_cursorcolumn),
        core::mem::offset_of!(WindowHost, win_list),
        core::mem::offset_of!(WindowHost, win_fill_eob),
        core::mem::offset_of!(WindowHost, win_statuscolumn),
        core::mem::offset_of!(WindowHost, win_border_redraw),
        core::mem::offset_of!(WindowHost, win_float_info),
        core::mem::offset_of!(WindowHost, win_wrap),
        core::mem::offset_of!(WindowHost, config_border),
        core::mem::offset_of!(WindowHost, config_border_hl),
        core::mem::offset_of!(WindowHost, config_border_chars),
        core::mem::offset_of!(WindowHost, config_border_char_size),
        core::mem::offset_of!(WindowHost, mouse_row),
        core::mem::offset_of!(WindowHost, mouse_col),
        core::mem::offset_of!(WindowHost, mouse_grid),
        core::mem::offset_of!(WindowHost, last_buffer),
        core::mem::offset_of!(WindowHost, buffer_full_name),
        core::mem::offset_of!(WindowHost, buffer_memfile),
        core::mem::offset_of!(WindowHost, buffer_hidden),
        core::mem::offset_of!(WindowHost, fmark_position),
        core::mem::offset_of!(WindowHost, buffer_free_count),
        core::mem::offset_of!(WindowHost, hidden_option),
        core::mem::offset_of!(WindowHost, start_of_line),
        core::mem::offset_of!(WindowHost, jump_options),
        core::mem::offset_of!(WindowHost, window_foldlevel),
        core::mem::offset_of!(WindowHost, foldlevel_start),
        core::mem::offset_of!(WindowHost, didset_window_options),
        core::mem::offset_of!(WindowHost, buffer_flags),
        core::mem::offset_of!(WindowHost, buffer_last_used),
        core::mem::offset_of!(WindowHost, dummy_buffer_flag),
        core::mem::offset_of!(WindowHost, buffer_saving),
        core::mem::offset_of!(WindowHost, buffer_mlflags),
        core::mem::offset_of!(WindowHost, buffer_eof),
        core::mem::offset_of!(WindowHost, buffer_start_eof),
        core::mem::offset_of!(WindowHost, buffer_eol),
        core::mem::offset_of!(WindowHost, buffer_start_eol),
        core::mem::offset_of!(WindowHost, buffer_bom),
        core::mem::offset_of!(WindowHost, buffer_start_bom),
        core::mem::offset_of!(WindowHost, updating_screen),
        core::mem::offset_of!(WindowHost, empty_ml_flag),
        core::mem::offset_of!(WindowHost, buffer_binary),
        core::mem::offset_of!(WindowHost, buffer_noeol_line),
        core::mem::offset_of!(WindowHost, auto_chdir_option),
        core::mem::offset_of!(WindowHost, prep_buffer),
        core::mem::offset_of!(WindowHost, restore_buffer),
        core::mem::offset_of!(WindowHost, buffer_vars),
        core::mem::offset_of!(WindowHost, buffer_tick_value),
        core::mem::offset_of!(WindowHost, cleanup_b_p_bt),
        core::mem::offset_of!(WindowHost, cleanup_b_p_sua),
        core::mem::offset_of!(WindowHost, cleanup_b_p_ar),
        core::mem::offset_of!(WindowHost, no_local_undo),
        core::mem::offset_of!(WindowHost, buffer_start_encoding),
        core::mem::offset_of!(WindowHost, modeline_lines),
        core::mem::offset_of!(WindowHost, readonly_mode),
        core::mem::offset_of!(WindowHost, text_host),
        core::mem::offset_of!(WindowHost, modeline_secure),
        core::mem::offset_of!(WindowHost, modeline_context),
        core::mem::offset_of!(WindowHost, read_mtime),
        core::mem::offset_of!(WindowHost, read_mtime_ns),
        core::mem::offset_of!(WindowHost, message_scroll),
        core::mem::offset_of!(WindowHost, message_silent),
        core::mem::offset_of!(WindowHost, io_buffer),
        core::mem::offset_of!(WindowHost, file_ignore_case),
        core::mem::offset_of!(WindowHost, switchbuf_vsplit),
        core::mem::offset_of!(WindowHost, switchbuf_newtab),
        core::mem::offset_of!(WindowHost, apply_buffer_event),
        core::mem::offset_of!(WindowHost, buffer_additional),
        core::mem::offset_of!(WindowHost, buffer_last_cursor),
        core::mem::offset_of!(WindowHost, buffer_change_marks),
        core::mem::offset_of!(WindowHost, buffer_change_count),
        core::mem::offset_of!(WindowHost, pending_free_buffer),
        core::mem::offset_of!(WindowHost, need_fileinfo),
        core::mem::offset_of!(WindowHost, buffer_help),
        core::mem::offset_of!(WindowHost, buffer_filetype),
        core::mem::offset_of!(WindowHost, current_time),
        core::mem::offset_of!(WindowHost, keymap_init_flag),
        core::mem::offset_of!(WindowHost, visual_reselect),
        core::mem::offset_of!(WindowHost, swap_action),
        core::mem::offset_of!(WindowHost, swap_did_quit),
        core::mem::offset_of!(WindowHost, swap_quit),
        core::mem::offset_of!(WindowHost, message_puts),
        core::mem::offset_of!(WindowHost, skip_help_commands),
        core::mem::offset_of!(WindowHost, force_buffer_flag),
        core::mem::offset_of!(WindowHost, dummy_creation_flags),
        core::mem::offset_of!(WindowHost, buffer_interrupt),
        core::mem::offset_of!(WindowHost, buffer_report),
        core::mem::offset_of!(WindowHost, buffer_readonly),
        core::mem::offset_of!(WindowHost, buffer_modified_set),
        core::mem::offset_of!(WindowHost, buffer_last_tick),
        core::mem::offset_of!(WindowHost, buffer_last_insert_tick),
        core::mem::offset_of!(WindowHost, buffer_check_readonly_flag),
        core::mem::offset_of!(WindowHost, memfile_dirty_yes),
        core::mem::offset_of!(WindowHost, memfile_dirty_nosync),
        core::mem::offset_of!(WindowHost, buffer_read_nofile),
        core::mem::offset_of!(WindowHost, buffer_cpoptions),
        core::mem::offset_of!(WindowHost, no_wait_return),
        core::mem::offset_of!(WindowHost, lock_marks_flag),
        core::mem::offset_of!(WindowHost, buffer_new_flag),
        core::mem::offset_of!(WindowHost, buffer_operation_start),
        core::mem::offset_of!(WindowHost, buffer_operation_end),
        core::mem::offset_of!(WindowHost, buffer_changed_flag),
        core::mem::offset_of!(WindowHost, buffer_options_initialized),
        core::mem::offset_of!(WindowHost, dummy_buffer_creation_flag),
        core::mem::offset_of!(WindowHost, marks_host),
        core::mem::offset_of!(WindowHost, title_enabled),
        core::mem::offset_of!(WindowHost, icon_enabled),
        core::mem::offset_of!(WindowHost, title_length),
        core::mem::offset_of!(WindowHost, title_format),
        core::mem::offset_of!(WindowHost, icon_format),
        core::mem::offset_of!(WindowHost, statusline_syntax),
        core::mem::offset_of!(WindowHost, need_title),
        core::mem::offset_of!(WindowHost, last_title_value),
        core::mem::offset_of!(WindowHost, buffer_no_enter),
        core::mem::offset_of!(WindowHost, buffer_no_leave),
        core::mem::offset_of!(WindowHost, window_virtual_column),
        core::mem::offset_of!(WindowHost, message_wait_return),
        core::mem::offset_of!(WindowHost, buffer_modifiable),
        core::mem::offset_of!(WindowHost, list_name_buffer),
        core::mem::offset_of!(WindowHost, message_column),
        core::mem::offset_of!(WindowHost, terminal_running),
        core::mem::offset_of!(WindowHost, autocommand_new_buffer),
        core::mem::offset_of!(WindowHost, completion_ignore_case),
        core::mem::offset_of!(WindowHost, backup_extension),
        core::mem::offset_of!(WindowHost, backup_directories),
        core::mem::offset_of!(WindowHost, keep_backup),
        core::mem::offset_of!(WindowHost, has_file_xattr),
        core::mem::offset_of!(WindowHost, backup_probe_open_flags),
        core::mem::offset_of!(WindowHost, file_info_modified_seconds),
        core::mem::offset_of!(WindowHost, buffer_undofile),
        core::mem::offset_of!(WindowHost, buffer_modified_seconds),
        core::mem::offset_of!(WindowHost, buffer_modified_nanoseconds),
        core::mem::offset_of!(WindowHost, write_open_append),
        core::mem::offset_of!(WindowHost, write_open_create),
        core::mem::offset_of!(WindowHost, write_open_truncate),
        core::mem::offset_of!(WindowHost, write_patch_open_flags),
        core::mem::offset_of!(WindowHost, write_sync_unsupported),
        core::mem::offset_of!(WindowHost, ex_no_reprint),
        core::mem::offset_of!(WindowHost, write_backup_enabled),
        core::mem::offset_of!(WindowHost, write_patch_mode),
        core::mem::offset_of!(WindowHost, write_backup_skip),
        core::mem::offset_of!(WindowHost, write_charconvert),
        core::mem::offset_of!(WindowHost, write_fsync_enabled),
        core::mem::size_of::<SwitchWin>(),
        core::mem::align_of::<SwitchWin>(),
        core::mem::offset_of!(SwitchWin, window),
        core::mem::offset_of!(SwitchWin, tab),
        core::mem::offset_of!(SwitchWin, same),
        core::mem::offset_of!(SwitchWin, visual),
    ];
    if capacity >= values.len() {
        unsafe {
            ptr::copy_nonoverlapping(values.as_ptr(), out, values.len());
        }
    }
    values.len()
}

mod consts;
mod direct;
pub(crate) mod eval_retired;
pub(crate) mod frame;
pub(crate) mod retired;
pub(crate) use consts::*;
pub(crate) use frame::{
    reovim_buf_write, reovim_do_modelines, reovim_fileinfo, reovim_goto_tabpage_lastused,
    reovim_may_make_initial_scroll_size_snapshot, reovim_scroll_to_fraction,
};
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
            (*crate::api::helpers::reovim_api_helpers_host.evaluator).window_owner,
        )
    }
}

pub(crate) unsafe fn buf_valid_native(buf: *mut c_void) -> bool {
    unsafe {
        reovim_buf_valid(
            buf,
            (*crate::api::helpers::reovim_api_helpers_host.evaluator).window_owner,
        )
    }
}

pub(crate) unsafe fn buf_set_changedtick_native(buf: *mut c_void, tick: i64) {
    unsafe {
        reovim_buf_set_changedtick(
            buf,
            tick,
            (*crate::api::helpers::reovim_api_helpers_host.evaluator).window_owner,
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
        unsafe { crate::cursor::reovim_check_cursor_col(a0, (*(*self.mouse).viewport).cursor) }
    }
    #[inline]
    pub(crate) unsafe fn get_window_fill(&self, a0: *mut c_void, a1: i32) -> i32 {
        unsafe {
            crate::cursor::plines::reovim_win_get_fill(a0, a1, (*(*self.mouse).viewport).text)
        }
    }
    #[inline]
    pub(crate) unsafe fn scroll_halfway(&self, a0: *mut c_void) {
        unsafe {
            crate::cursor::viewport::scroll::reovim_scroll_cursor_halfway(
                a0,
                false,
                false,
                (*(*self.mouse).viewport).scroll,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn validate_virtual_column(&self, a0: *mut c_void) {
        unsafe { crate::cursor::viewport::reovim_validate_virtcol(a0, (*self.mouse).viewport) }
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
