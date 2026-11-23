//! Retired `ui.c` (REOVIM_RUST_CORE): its 112 exported symbols (`reovim_ui_host`,
//! `ui_cb_ext`, the 36 public C UI entry points, and all 74 `ui_call_*` / `ui_composed_call_*`
//! dispatchers from `ui_events_call.generated.h`), plus the file-scope state and static
//! callbacks now live here.
#![allow(non_upper_case_globals, non_snake_case, clippy::missing_safety_doc)]

use super::{
    Arena, EXT_COUNT, EventCallback, RemoteUi, ScreenGridPrefix, UiHost,
    reovim_do_autocmd_uienter_all, reovim_ui_active, reovim_ui_add_cb, reovim_ui_array,
    reovim_ui_attach_impl, reovim_ui_busy_start, reovim_ui_busy_stop, reovim_ui_call_event,
    reovim_ui_can_attach_more, reovim_ui_check_cursor_grid, reovim_ui_check_mouse,
    reovim_ui_current_col, reovim_ui_current_row, reovim_ui_cursor_goto, reovim_ui_cursor_shape,
    reovim_ui_cursor_shape_no_check_conceal, reovim_ui_default_colors_set, reovim_ui_detach_impl,
    reovim_ui_flush, reovim_ui_grid_cursor_goto, reovim_ui_grid_resize, reovim_ui_gui_attached,
    reovim_ui_has, reovim_ui_init, reovim_ui_line, reovim_ui_log, reovim_ui_mode_info_set,
    reovim_ui_mouse_has, reovim_ui_override, reovim_ui_pum_get_height, reovim_ui_pum_get_pos,
    reovim_ui_refresh, reovim_ui_remove_cb, reovim_ui_rgb_attached, reovim_ui_schedule_refresh,
    reovim_ui_set_ext_option, reovim_vim_beep,
};
use crate::cursor::shape::Host as CursorShapeHost;
use crate::decoration::{ApiArray, ApiData, ApiError, ApiObject, ApiString};
use crate::highlight::HlAttrs;
use crate::lua::converter::executor::RuntimeHost as LuaRuntimeHost;
use crate::maps::{Map, MapHash, Set};
use crate::message::Host as MessageHost;
use crate::value::window::WindowHost;
use core::{ffi::c_void, ptr};

const MAX_UI_COUNT: usize = 16;
/// `SHAPE_IDX_N` (`cursor_shape.h`), `DEFAULT_GRID_HANDLE` (`grid.h`).
const SHAPE_IDX_N: i32 = 0;
const DEFAULT_GRID_HANDLE: i32 = 1;
/// `MAXPATHL` (`os_defs.h`).
const MAXPATHL: usize = 4096;
/// `kOptRdbFlagLine`, `kOptRdbFlagFlush`, `kOptBoFlagAll` (`option_vars.h`).
const OPT_RDB_FLAG_LINE: u32 = 16;
const OPT_RDB_FLAG_FLUSH: u32 = 32;
const OPT_BO_FLAG_ALL: u32 = 1;
/// `offsetof(tabpage_T, tp_ch_used)`, `offsetof(win_T, w_p_rl)`, `offsetof(win_T, w_grid_alloc)`.
const TAB_CMDHEIGHT_OFFSET: usize = 72;
const WIN_RIGHTLEFT_OFFSET: usize = 1008;
const WIN_ALLOCATED_GRID_OFFSET: usize = 10320;
/// `LOGLVL_DBG`, `LOGLVL_ERR` (`log.h`).
const LOGLVL_DBG: i32 = 1;
const LOGLVL_ERR: i32 = 4;

/// `Event` (`event/defs.h`, verified via cc probe: size 88, align 8).
#[repr(C)]
struct NativeEvent {
    handler: unsafe extern "C" fn(*mut *mut c_void),
    argv: [*mut c_void; 10],
}

const _: () = assert!(size_of::<NativeEvent>() == 88 && align_of::<NativeEvent>() == 8);

#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static reovim_cursor_shape_host: CursorShapeHost;
    static reovim_lua_runtime_host: LuaRuntimeHost;
    static reovim_window_host: WindowHost;
    static reovim_message_core_host: MessageHost;

    static ui_ext_names: [*const u8; EXT_COUNT];
    static p_tgc: i32;
    static ui_client_channel_id: u64;
    static State: i32;
    static VIsual_active: bool;
    static p_mouse: *mut u8;
    static full_screen: bool;
    static ui_refresh_cmdheight: bool;
    static updating_screen: bool;
    static mut p_lz: i32;
    static exiting: bool;
    static default_grid: u8;
    static mut ui_event_ns_id: u32;
    static mut textlock: i32;
    static mut expr_map_lock: i32;
    static starting: i32;
    static p_guicursor: *mut u8;
    static p_wd: i64;
    static rdb_flags: u32;
    static normal_fg: i32;
    static normal_bg: i32;
    static normal_sp: i32;
    static cterm_normal_fg_color: i32;
    static cterm_normal_bg_color: i32;
    static mut called_vim_beep: bool;
    static emsg_silent: i32;
    static in_assert_fails: bool;
    static bo_flags: u32;
    static p_vb: i32;
    static p_debug: *mut u8;
    static mut resize_events: *mut c_void;

    fn do_autocmd_uienter(chanid: u64, attached: bool);
    fn multiqueue_put_event(queue: *mut c_void, event: NativeEvent);
    fn map_put_ref_uint32_t_ptr_t(
        map: *mut Map,
        key: u32,
        key_alloc: *mut *mut u32,
        new_item: *mut bool,
    ) -> *mut *mut c_void;
    fn map_ref_uint32_t_ptr_t(
        map: *mut Map,
        key: u32,
        key_alloc: *mut *mut u32,
    ) -> *mut *mut c_void;
    fn map_del_uint32_t_ptr_t(map: *mut Map, key: u32, key_alloc: *mut u32) -> *mut c_void;
    fn logmsg(
        level: i32,
        context: *const u8,
        func_name: *const u8,
        line_num: i32,
        eol: bool,
        fmt: *const u8,
        ...
    ) -> bool;

    // `ui_comp_*` entry points called by the 5 composited `ui_call_*` dispatchers.
    fn ui_comp_grid_cursor_goto(grid: i64, row: i64, col: i64);
    fn ui_comp_grid_resize(grid: i64, width: i64, height: i64);
    fn ui_comp_grid_scroll(
        grid: i64,
        top: i64,
        bot: i64,
        left: i64,
        right: i64,
        rows: i64,
        cols: i64,
    );
    fn ui_comp_msg_set_pos(
        grid: i64,
        row: i64,
        scrolled: bool,
        sep_char: ApiString,
        zindex: i64,
        compindex: i64,
    );
    fn ui_comp_raw_line(
        grid: i64,
        row: i64,
        startcol: i64,
        endcol: i64,
        clearcol: i64,
        clearattr: i64,
        flags: i32,
        chunk: *const u32,
        attrs: *const i32,
    );

    // `remote_ui_*` entry points called by `UI_CALL`.
    fn remote_ui_bell(ui: *mut RemoteUi);
    fn remote_ui_busy_start(ui: *mut RemoteUi);
    fn remote_ui_busy_stop(ui: *mut RemoteUi);
    fn remote_ui_chdir(ui: *mut RemoteUi, path: ApiString);
    fn remote_ui_default_colors_set(
        ui: *mut RemoteUi,
        rgb_fg: i64,
        rgb_bg: i64,
        rgb_sp: i64,
        cterm_fg: i64,
        cterm_bg: i64,
    );
    fn remote_ui_error_exit(ui: *mut RemoteUi, status: i64);
    fn remote_ui_flush(ui: *mut RemoteUi);
    fn remote_ui_grid_clear(ui: *mut RemoteUi, grid: i64);
    fn remote_ui_grid_cursor_goto(ui: *mut RemoteUi, grid: i64, row: i64, col: i64);
    fn remote_ui_grid_resize(ui: *mut RemoteUi, grid: i64, width: i64, height: i64);
    fn remote_ui_grid_scroll(
        ui: *mut RemoteUi,
        grid: i64,
        top: i64,
        bot: i64,
        left: i64,
        right: i64,
        rows: i64,
        cols: i64,
    );
    fn remote_ui_hl_attr_define(
        ui: *mut RemoteUi,
        id: i64,
        rgb_attrs: HlAttrs,
        cterm_attrs: HlAttrs,
        info: ApiArray,
    );
    fn remote_ui_hl_group_set(ui: *mut RemoteUi, name: ApiString, id: i64);
    fn remote_ui_mode_change(ui: *mut RemoteUi, mode: ApiString, mode_idx: i64);
    fn remote_ui_mode_info_set(ui: *mut RemoteUi, enabled: bool, cursor_styles: ApiArray);
    fn remote_ui_mouse_off(ui: *mut RemoteUi);
    fn remote_ui_mouse_on(ui: *mut RemoteUi);
    fn remote_ui_msg_set_pos(
        ui: *mut RemoteUi,
        grid: i64,
        row: i64,
        scrolled: bool,
        sep_char: ApiString,
        zindex: i64,
        compindex: i64,
    );
    fn remote_ui_option_set(ui: *mut RemoteUi, name: ApiString, value: ApiObject);
    fn remote_ui_raw_line(
        ui: *mut RemoteUi,
        grid: i64,
        row: i64,
        startcol: i64,
        endcol: i64,
        clearcol: i64,
        clearattr: i64,
        flags: i32,
        chunk: *const u32,
        attrs: *const i32,
    );
    fn remote_ui_screenshot(ui: *mut RemoteUi, path: ApiString);
    fn remote_ui_set_icon(ui: *mut RemoteUi, icon: ApiString);
    fn remote_ui_set_title(ui: *mut RemoteUi, title: ApiString);
    fn remote_ui_stop(ui: *mut RemoteUi);
    fn remote_ui_suspend(ui: *mut RemoteUi);
    fn remote_ui_ui_send(ui: *mut RemoteUi, content: ApiString);
    fn remote_ui_update_menu(ui: *mut RemoteUi);
    fn remote_ui_visual_bell(ui: *mut RemoteUi);
    fn remote_ui_win_viewport(
        ui: *mut RemoteUi,
        grid: i64,
        win: i32,
        topline: i64,
        botline: i64,
        curline: i64,
        curcol: i64,
        line_count: i64,
        scroll_delta: i64,
    );
    fn remote_ui_win_viewport_margins(
        ui: *mut RemoteUi,
        grid: i64,
        win: i32,
        top: i64,
        bottom: i64,
        left: i64,
        right: i64,
    );
}

// File-scope state of retired `ui.c`.
static mut uis: [*mut RemoteUi; MAX_UI_COUNT] = [ptr::null_mut(); MAX_UI_COUNT];
static mut ui_ext: [bool; EXT_COUNT] = [false; EXT_COUNT];
static mut ui_count: usize = 0;
static mut ui_mode_idx: i32 = SHAPE_IDX_N;
static mut cursor_row: i32 = 0;
static mut cursor_col: i32 = 0;
static mut pending_cursor_update: bool = false;
static mut busy: i32 = 0;
static mut pending_mode_info_update: bool = false;
static mut pending_mode_update: bool = false;
static mut cursor_grid_handle: i32 = DEFAULT_GRID_HANDLE;
static mut ui_event_cbs: Map = Map {
    set: Set {
        hash: MapHash {
            buckets: 0,
            size: 0,
            occupied: 0,
            upper: 0,
            keys: 0,
            capacity: 0,
            hash: ptr::null_mut(),
        },
        keys: ptr::null_mut(),
    },
    values: ptr::null_mut(),
};
/// Internalized UI capabilities (`bool ui_cb_ext[kUIExtCount]`, non-static in C).
#[unsafe(no_mangle)]
pub static mut ui_cb_ext: [bool; EXT_COUNT] = [false; EXT_COUNT];

static mut has_mouse: bool = false;
static mut pending_has_mouse: i32 = -1;
static mut pending_default_colors: bool = false;
static mut reovim_flush_was_busy: bool = false;
static mut reovim_flush_cursor_obscured: bool = false;
static mut reovim_beep_count: i32 = 0;
static mut reovim_beep_start: u64 = 0;
#[allow(dead_code)]
static mut uilog_seen: usize = 0;
#[allow(dead_code)]
static mut uilog_last_event: *const u8 = ptr::null();

// Static C callbacks of retired `ui.c`.
unsafe extern "C" fn reovim_ui_callback_put(ns: u32) -> *mut *mut EventCallback {
    unsafe {
        map_put_ref_uint32_t_ptr_t(&raw mut ui_event_cbs, ns, ptr::null_mut(), ptr::null_mut())
            .cast()
    }
}
unsafe extern "C" fn reovim_ui_callback_get(ns: u32) -> *mut EventCallback {
    unsafe {
        let slot = map_ref_uint32_t_ptr_t(&raw mut ui_event_cbs, ns, ptr::null_mut());
        if slot.is_null() {
            ptr::null_mut()
        } else {
            (*slot).cast()
        }
    }
}
unsafe extern "C" fn reovim_ui_callback_delete(ns: u32) {
    unsafe {
        map_del_uint32_t_ptr_t(&raw mut ui_event_cbs, ns, ptr::null_mut());
    }
}
unsafe extern "C" fn reovim_ui_cursor_event(grid: i32, row: i32, column: i32) {
    unsafe { ui_call_grid_cursor_goto(grid as i64, row as i64, column as i64) }
}
unsafe extern "C" fn reovim_ui_mode_event(mode: ApiString, index: i32) {
    unsafe { ui_call_mode_change(mode, index as i64) }
}
unsafe extern "C" fn reovim_ui_raw_line(
    grid: i32,
    row: i32,
    start: i32,
    end: i32,
    clear: i32,
    attr: i32,
    flags: i32,
    chars: *const u32,
    attrs: *const i32,
) {
    unsafe {
        ui_call_raw_line(
            grid as i64,
            row as i64,
            start as i64,
            end as i64,
            clear as i64,
            attr as i64,
            flags,
            chars,
            attrs,
        )
    }
}
unsafe extern "C" fn reovim_ui_log_repeated(name: *const u8, count: usize) {
    if cfg!(debug_assertions) {
        unsafe {
            logmsg(
                LOGLVL_DBG,
                c"UI: ".as_ptr().cast(),
                ptr::null(),
                -1,
                true,
                c"%s (+%zu times...)".as_ptr().cast(),
                name,
                count,
            );
        }
    }
}
unsafe extern "C" fn reovim_ui_log_single(name: *const u8) {
    if cfg!(debug_assertions) {
        unsafe {
            logmsg(
                LOGLVL_DBG,
                c"UI: ".as_ptr().cast(),
                ptr::null(),
                -1,
                true,
                c"%s".as_ptr().cast(),
                name,
            );
        }
    }
}
unsafe extern "C" fn reovim_ui_destroy_callbacks() {}
unsafe extern "C" fn reovim_ui_free_resize_events() {}
unsafe extern "C" fn reovim_ui_callback_log(name: *const u8, ns: *const u8, msg: *const u8) {
    unsafe {
        logmsg(
            LOGLVL_ERR,
            ptr::null(),
            c"reovim_ui_callback_log".as_ptr().cast(),
            line!() as i32,
            true,
            c"Error in \"%s\" UI event handler (ns=%s):\n%s"
                .as_ptr()
                .cast(),
            name,
            ns,
            msg,
        );
    }
}
unsafe extern "C" fn reovim_ui_enqueue_refresh(
    callback: unsafe extern "C" fn(*mut *mut c_void),
    context: *mut c_void,
) {
    unsafe {
        let mut argv = [ptr::null_mut(); 10];
        argv[0] = context;
        multiqueue_put_event(
            resize_events,
            NativeEvent {
                handler: callback,
                argv,
            },
        );
    }
}

// SAFETY: the table is immutable; its pointers name process-lifetime objects and callbacks.
unsafe impl Sync for UiHost {}

#[unsafe(no_mangle)]
pub static reovim_ui_host: UiHost = UiHost {
    shape: &raw const reovim_cursor_shape_host,
    log_seen: if cfg!(debug_assertions) {
        &raw mut uilog_seen
    } else {
        ptr::null_mut()
    },
    last_log_event: if cfg!(debug_assertions) {
        &raw mut uilog_last_event
    } else {
        ptr::null_mut()
    },
    entered_cleanup: ptr::null(),
    log_repeated: reovim_ui_log_repeated,
    log_single: reovim_ui_log_single,
    destroy_callbacks: reovim_ui_destroy_callbacks,
    free_resize_events: reovim_ui_free_resize_events,
    clients: (&raw mut uis).cast(),
    count: &raw mut ui_count,
    extensions: (&raw mut ui_ext).cast(),
    callback_extensions: (&raw const ui_cb_ext).cast(),
    extension_names: (&raw const ui_ext_names).cast(),
    windows: &raw const reovim_window_host,
    termguicolors: &raw const p_tgc,
    client_channel: &raw const ui_client_channel_id,
    cursor_row: &raw mut cursor_row,
    cursor_col: &raw mut cursor_col,
    cursor_grid: &raw mut cursor_grid_handle,
    pending_cursor: &raw mut pending_cursor_update,
    pending_mode: &raw mut pending_mode_update,
    pending_mouse: &raw mut pending_has_mouse,
    mode_index: &raw mut ui_mode_idx,
    has_mouse: &raw mut has_mouse,
    state: &raw const State,
    visual_active: &raw const VIsual_active,
    mouse: &raw const p_mouse,
    full_screen: &raw const full_screen,
    refresh_cmdheight: &raw const ui_refresh_cmdheight,
    updating_screen: &raw const updating_screen,
    lazyredraw: &raw mut p_lz,
    exiting: &raw const exiting,
    tab_cmdheight: TAB_CMDHEIGHT_OFFSET,
    win_rightleft: WIN_RIGHTLEFT_OFFSET,
    default_grid: (&raw const default_grid).cast(),
    win_allocated_grid: WIN_ALLOCATED_GRID_OFFSET,
    options: ui_call_option_set,
    remote_option: remote_ui_option_set,
    path_size: MAXPATHL,
    chdir_event: ui_call_chdir,
    enter: do_autocmd_uienter,
    callback_count: unsafe { &raw mut ui_event_cbs.set.hash.keys },
    callback_keys: unsafe { (&raw mut ui_event_cbs.set.keys).cast() },
    callback_values: unsafe { (&raw mut ui_event_cbs.values).cast() },
    event_namespace: &raw mut ui_event_ns_id,
    text_lock: &raw mut textlock,
    expression_lock: &raw mut expr_map_lock,
    callback_put: reovim_ui_callback_put,
    callback_get: reovim_ui_callback_get,
    callback_delete: reovim_ui_callback_delete,
    flush_was_busy: &raw mut reovim_flush_was_busy,
    flush_cursor_obscured: &raw mut reovim_flush_cursor_obscured,
    pending_mode_info: &raw mut pending_mode_info_update,
    starting: &raw const starting,
    guicursor: &raw const p_guicursor,
    write_delay: &raw const p_wd,
    redraw_debug: &raw const rdb_flags,
    debug_line: OPT_RDB_FLAG_LINE,
    debug_flush: OPT_RDB_FLAG_FLUSH,
    busy_start: ui_call_busy_start,
    busy_stop: ui_call_busy_stop,
    cursor_event: reovim_ui_cursor_event,
    mode_info_event: ui_call_mode_info_set,
    mode_event: reovim_ui_mode_event,
    mouse_on: ui_call_mouse_on,
    mouse_off: ui_call_mouse_off,
    flush_event: ui_call_flush,
    called_beep: &raw mut called_vim_beep,
    silent_errors: &raw const emsg_silent,
    assert_fails: &raw const in_assert_fails,
    bell_flags: &raw const bo_flags,
    bell_all: OPT_BO_FLAG_ALL,
    visual_bell: &raw const p_vb,
    debug: &raw const p_debug,
    beep_count: &raw mut reovim_beep_count,
    beep_start: &raw mut reovim_beep_start,
    bell: ui_call_bell,
    visual_bell_event: ui_call_visual_bell,
    raw_line: reovim_ui_raw_line,
    lua_runtime: &raw const reovim_lua_runtime_host,
    messages: &raw const reovim_message_core_host,
    busy: &raw mut busy,
    pending_colors: &raw mut pending_default_colors,
    colors: [
        &raw const normal_fg,
        &raw const normal_bg,
        &raw const normal_sp,
        &raw const cterm_normal_fg_color,
        &raw const cterm_normal_bg_color,
    ],
    default_colors: ui_call_default_colors_set,
    max_clients: MAX_UI_COUNT,
    callback_log: reovim_ui_callback_log,
    enqueue_refresh: reovim_ui_enqueue_refresh,
};

// 36 public C entry points retired from `ui.c`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_init() {
    unsafe { reovim_ui_init(&raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_rgb_attached() -> bool {
    unsafe { reovim_ui_rgb_attached(&raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_gui_attached() -> bool {
    unsafe { reovim_ui_gui_attached(&raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_override() -> bool {
    unsafe { reovim_ui_override(&raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_active() -> usize {
    unsafe { reovim_ui_active(&raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_refresh() {
    unsafe { reovim_ui_refresh(&raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_pum_get_height() -> i32 {
    unsafe { reovim_ui_pum_get_height(&raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_pum_get_pos(
    pwidth: *mut f64,
    pheight: *mut f64,
    prow: *mut f64,
    pcol: *mut f64,
) -> bool {
    unsafe { reovim_ui_pum_get_pos(pwidth, pheight, prow, pcol, &raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_schedule_refresh() {
    unsafe { reovim_ui_schedule_refresh(&raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_default_colors_set() {
    unsafe { reovim_ui_default_colors_set(&raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_busy_start() {
    unsafe { reovim_ui_busy_start(&raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_busy_stop() {
    unsafe { reovim_ui_busy_stop(&raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vim_beep(val: u32) {
    unsafe { reovim_vim_beep(val, &raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn do_autocmd_uienter_all() {
    unsafe { reovim_do_autocmd_uienter_all(&raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_can_attach_more() -> bool {
    unsafe { reovim_ui_can_attach_more(&raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_attach_impl(ui: *mut RemoteUi, chanid: u64) {
    unsafe { reovim_ui_attach_impl(ui, chanid, &raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_detach_impl(ui: *mut RemoteUi, chanid: u64) {
    unsafe { reovim_ui_detach_impl(ui, chanid, &raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_set_ext_option(ui: *mut RemoteUi, ext: i32, active: bool) {
    unsafe { reovim_ui_set_ext_option(ui, ext, active, &raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_line(
    grid: *mut ScreenGridPrefix,
    row: i32,
    invalid_row: bool,
    startcol: i32,
    endcol: i32,
    clearcol: i32,
    clearattr: i32,
    wrap: bool,
) {
    unsafe {
        reovim_ui_line(
            grid,
            row,
            invalid_row,
            startcol,
            endcol,
            clearcol,
            clearattr,
            wrap,
            &raw const reovim_ui_host,
        )
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_cursor_goto(new_row: i32, new_col: i32) {
    unsafe { reovim_ui_cursor_goto(new_row, new_col, &raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_grid_cursor_goto(grid_handle: i32, new_row: i32, new_col: i32) {
    unsafe { reovim_ui_grid_cursor_goto(grid_handle, new_row, new_col, &raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_check_cursor_grid(grid_handle: i32) {
    unsafe { reovim_ui_check_cursor_grid(grid_handle, &raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_mode_info_set() {
    unsafe { reovim_ui_mode_info_set(&raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_current_row() -> i32 {
    unsafe { reovim_ui_current_row(&raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_current_col() -> i32 {
    unsafe { reovim_ui_current_col(&raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_flush() {
    unsafe { reovim_ui_flush(&raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_check_mouse() {
    unsafe { reovim_ui_check_mouse(&raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_mouse_has(mode: i32) -> bool {
    unsafe { reovim_ui_mouse_has(mode, &raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_cursor_shape_no_check_conceal() {
    unsafe { reovim_ui_cursor_shape_no_check_conceal(&raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_cursor_shape() {
    unsafe { reovim_ui_cursor_shape(&raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_has(ext: i32) -> bool {
    unsafe { reovim_ui_has(ext, &raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_array(arena: *mut Arena) -> ApiArray {
    unsafe { reovim_ui_array(arena, &raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_grid_resize(
    grid_handle: i32,
    width: i32,
    height: i32,
    err: *mut ApiError,
) {
    unsafe { reovim_ui_grid_resize(grid_handle, width, height, err, &raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_event(name: *mut u8, args: ApiArray) {
    unsafe { reovim_ui_call_event(name, args, &raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_add_cb(ns_id: u32, cb: i32, ext_widgets: *const bool) {
    unsafe { reovim_ui_add_cb(ns_id, cb, ext_widgets, &raw const reovim_ui_host) }
}
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_remove_cb(ns_id: u32, checkerr: bool) {
    unsafe { reovim_ui_remove_cb(ns_id, checkerr, &raw const reovim_ui_host) }
}

// 74 generated `ui_call_*` / `ui_composed_call_*` dispatchers from `ui_events_call.generated.h`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_mode_info_set(enabled: bool, cursor_styles: ApiArray) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_mode_info_set(ui, enabled, cursor_styles);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"mode_info_set".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_update_menu() {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_update_menu(ui);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"update_menu".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_busy_start() {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_busy_start(ui);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"busy_start".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_busy_stop() {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_busy_stop(ui);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"busy_stop".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_mouse_on() {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_mouse_on(ui);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"mouse_on".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_mouse_off() {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_mouse_off(ui);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"mouse_off".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_mode_change(mode: ApiString, mode_idx: i64) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_mode_change(ui, mode, mode_idx);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"mode_change".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_bell() {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_bell(ui);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"bell".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_visual_bell() {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_visual_bell(ui);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"visual_bell".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_flush() {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_flush(ui);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"flush".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_restart(listen_addr: ApiString) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 1] = [ApiObject {
            kind: 4,
            data: ApiData {
                string: listen_addr,
            },
        }];
        ui_call_event(
            c"restart".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 1,
                capacity: 1,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_suspend() {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_suspend(ui);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"suspend".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_set_title(title: ApiString) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_set_title(ui, title);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"set_title".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_set_icon(icon: ApiString) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_set_icon(ui, icon);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"set_icon".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_screenshot(path: ApiString) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_screenshot(ui, path);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"screenshot".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_option_set(name: ApiString, value: ApiObject) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_option_set(ui, name, value);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"option_set".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_chdir(path: ApiString) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_chdir(ui, path);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"chdir".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_stop() {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_stop(ui);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"stop".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_ui_send(content: ApiString) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_ui_send(ui, content);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"ui_send".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_update_fg(fg: i64) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 1] = [ApiObject {
            kind: 2,
            data: ApiData { integer: fg },
        }];
        ui_call_event(
            c"update_fg".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 1,
                capacity: 1,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_update_bg(bg: i64) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 1] = [ApiObject {
            kind: 2,
            data: ApiData { integer: bg },
        }];
        ui_call_event(
            c"update_bg".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 1,
                capacity: 1,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_update_sp(sp: i64) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 1] = [ApiObject {
            kind: 2,
            data: ApiData { integer: sp },
        }];
        ui_call_event(
            c"update_sp".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 1,
                capacity: 1,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_resize(width: i64, height: i64) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 2] = [
            ApiObject {
                kind: 2,
                data: ApiData { integer: width },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: height },
            },
        ];
        ui_call_event(
            c"resize".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 2,
                capacity: 2,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_clear() {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        ui_call_event(
            c"clear".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 0,
                capacity: 0,
                items: ptr::null_mut(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_eol_clear() {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        ui_call_event(
            c"eol_clear".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 0,
                capacity: 0,
                items: ptr::null_mut(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_cursor_goto(row: i64, col: i64) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 2] = [
            ApiObject {
                kind: 2,
                data: ApiData { integer: row },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: col },
            },
        ];
        ui_call_event(
            c"cursor_goto".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 2,
                capacity: 2,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_put(str: ApiString) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 1] = [ApiObject {
            kind: 4,
            data: ApiData { string: str },
        }];
        ui_call_event(
            c"put".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 1,
                capacity: 1,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_set_scroll_region(top: i64, bot: i64, left: i64, right: i64) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 4] = [
            ApiObject {
                kind: 2,
                data: ApiData { integer: top },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: bot },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: left },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: right },
            },
        ];
        ui_call_event(
            c"set_scroll_region".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 4,
                capacity: 4,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_scroll(count: i64) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 1] = [ApiObject {
            kind: 2,
            data: ApiData { integer: count },
        }];
        ui_call_event(
            c"scroll".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 1,
                capacity: 1,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_default_colors_set(
    rgb_fg: i64,
    rgb_bg: i64,
    rgb_sp: i64,
    cterm_fg: i64,
    cterm_bg: i64,
) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_default_colors_set(ui, rgb_fg, rgb_bg, rgb_sp, cterm_fg, cterm_bg);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(
                c"default_colors_set".as_ptr().cast(),
                &raw const reovim_ui_host,
            );
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_hl_attr_define(
    id: i64,
    rgb_attrs: HlAttrs,
    cterm_attrs: HlAttrs,
    info: ApiArray,
) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_hl_attr_define(ui, id, rgb_attrs, cterm_attrs, info);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"hl_attr_define".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_hl_group_set(name: ApiString, id: i64) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_hl_group_set(ui, name, id);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"hl_group_set".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_grid_resize(grid: i64, width: i64, height: i64) {
    unsafe {
        ui_comp_grid_resize(grid, width, height);
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if !(*ui).composed {
                remote_ui_grid_resize(ui, grid, width, height);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"grid_resize".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_composed_call_grid_resize(grid: i64, width: i64, height: i64) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if (*ui).composed {
                remote_ui_grid_resize(ui, grid, width, height);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"grid_resize".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_grid_clear(grid: i64) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_grid_clear(ui, grid);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"grid_clear".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_grid_cursor_goto(grid: i64, row: i64, col: i64) {
    unsafe {
        ui_comp_grid_cursor_goto(grid, row, col);
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if !(*ui).composed {
                remote_ui_grid_cursor_goto(ui, grid, row, col);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(
                c"grid_cursor_goto".as_ptr().cast(),
                &raw const reovim_ui_host,
            );
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_composed_call_grid_cursor_goto(grid: i64, row: i64, col: i64) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if (*ui).composed {
                remote_ui_grid_cursor_goto(ui, grid, row, col);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(
                c"grid_cursor_goto".as_ptr().cast(),
                &raw const reovim_ui_host,
            );
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_grid_line(
    grid: i64,
    row: i64,
    col_start: i64,
    data: ApiArray,
    wrap: bool,
) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 5] = [
            ApiObject {
                kind: 2,
                data: ApiData { integer: grid },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: row },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: col_start },
            },
            ApiObject {
                kind: 5,
                data: ApiData { array: data },
            },
            ApiObject {
                kind: 1,
                data: ApiData { boolean: wrap },
            },
        ];
        ui_call_event(
            c"grid_line".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 5,
                capacity: 5,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_grid_scroll(
    grid: i64,
    top: i64,
    bot: i64,
    left: i64,
    right: i64,
    rows: i64,
    cols: i64,
) {
    unsafe {
        ui_comp_grid_scroll(grid, top, bot, left, right, rows, cols);
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if !(*ui).composed {
                remote_ui_grid_scroll(ui, grid, top, bot, left, right, rows, cols);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"grid_scroll".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_composed_call_grid_scroll(
    grid: i64,
    top: i64,
    bot: i64,
    left: i64,
    right: i64,
    rows: i64,
    cols: i64,
) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if (*ui).composed {
                remote_ui_grid_scroll(ui, grid, top, bot, left, right, rows, cols);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"grid_scroll".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_grid_destroy(grid: i64) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 1] = [ApiObject {
            kind: 2,
            data: ApiData { integer: grid },
        }];
        ui_call_event(
            c"grid_destroy".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 1,
                capacity: 1,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_raw_line(
    grid: i64,
    row: i64,
    startcol: i64,
    endcol: i64,
    clearcol: i64,
    clearattr: i64,
    flags: i32,
    chunk: *const u32,
    attrs: *const i32,
) {
    unsafe {
        ui_comp_raw_line(
            grid, row, startcol, endcol, clearcol, clearattr, flags, chunk, attrs,
        );
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if !(*ui).composed {
                remote_ui_raw_line(
                    ui, grid, row, startcol, endcol, clearcol, clearattr, flags, chunk, attrs,
                );
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"raw_line".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_composed_call_raw_line(
    grid: i64,
    row: i64,
    startcol: i64,
    endcol: i64,
    clearcol: i64,
    clearattr: i64,
    flags: i32,
    chunk: *const u32,
    attrs: *const i32,
) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if (*ui).composed {
                remote_ui_raw_line(
                    ui, grid, row, startcol, endcol, clearcol, clearattr, flags, chunk, attrs,
                );
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"raw_line".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_win_pos(
    grid: i64,
    win: i32,
    startrow: i64,
    startcol: i64,
    width: i64,
    height: i64,
) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 6] = [
            ApiObject {
                kind: 2,
                data: ApiData { integer: grid },
            },
            ApiObject {
                kind: 9,
                data: ApiData {
                    integer: win as i64,
                },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: startrow },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: startcol },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: width },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: height },
            },
        ];
        ui_call_event(
            c"win_pos".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 6,
                capacity: 6,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_win_float_pos(
    grid: i64,
    win: i32,
    anchor: ApiString,
    anchor_grid: i64,
    anchor_row: f64,
    anchor_col: f64,
    mouse_enabled: bool,
    zindex: i64,
    compindex: i64,
    screen_row: i64,
    screen_col: i64,
) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 11] = [
            ApiObject {
                kind: 2,
                data: ApiData { integer: grid },
            },
            ApiObject {
                kind: 9,
                data: ApiData {
                    integer: win as i64,
                },
            },
            ApiObject {
                kind: 4,
                data: ApiData { string: anchor },
            },
            ApiObject {
                kind: 2,
                data: ApiData {
                    integer: anchor_grid,
                },
            },
            ApiObject {
                kind: 3,
                data: ApiData {
                    floating: anchor_row,
                },
            },
            ApiObject {
                kind: 3,
                data: ApiData {
                    floating: anchor_col,
                },
            },
            ApiObject {
                kind: 1,
                data: ApiData {
                    boolean: mouse_enabled,
                },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: zindex },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: compindex },
            },
            ApiObject {
                kind: 2,
                data: ApiData {
                    integer: screen_row,
                },
            },
            ApiObject {
                kind: 2,
                data: ApiData {
                    integer: screen_col,
                },
            },
        ];
        ui_call_event(
            c"win_float_pos".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 11,
                capacity: 11,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_win_external_pos(grid: i64, win: i32) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 2] = [
            ApiObject {
                kind: 2,
                data: ApiData { integer: grid },
            },
            ApiObject {
                kind: 9,
                data: ApiData {
                    integer: win as i64,
                },
            },
        ];
        ui_call_event(
            c"win_external_pos".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 2,
                capacity: 2,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_win_hide(grid: i64) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 1] = [ApiObject {
            kind: 2,
            data: ApiData { integer: grid },
        }];
        ui_call_event(
            c"win_hide".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 1,
                capacity: 1,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_win_close(grid: i64) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 1] = [ApiObject {
            kind: 2,
            data: ApiData { integer: grid },
        }];
        ui_call_event(
            c"win_close".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 1,
                capacity: 1,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_msg_set_pos(
    grid: i64,
    row: i64,
    scrolled: bool,
    sep_char: ApiString,
    zindex: i64,
    compindex: i64,
) {
    unsafe {
        ui_comp_msg_set_pos(grid, row, scrolled, sep_char, zindex, compindex);
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if !(*ui).composed {
                remote_ui_msg_set_pos(ui, grid, row, scrolled, sep_char, zindex, compindex);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"msg_set_pos".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_composed_call_msg_set_pos(
    grid: i64,
    row: i64,
    scrolled: bool,
    sep_char: ApiString,
    zindex: i64,
    compindex: i64,
) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if (*ui).composed {
                remote_ui_msg_set_pos(ui, grid, row, scrolled, sep_char, zindex, compindex);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"msg_set_pos".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_win_viewport(
    grid: i64,
    win: i32,
    topline: i64,
    botline: i64,
    curline: i64,
    curcol: i64,
    line_count: i64,
    scroll_delta: i64,
) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_win_viewport(
                    ui,
                    grid,
                    win,
                    topline,
                    botline,
                    curline,
                    curcol,
                    line_count,
                    scroll_delta,
                );
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"win_viewport".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_win_viewport_margins(
    grid: i64,
    win: i32,
    top: i64,
    bottom: i64,
    left: i64,
    right: i64,
) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_win_viewport_margins(ui, grid, win, top, bottom, left, right);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(
                c"win_viewport_margins".as_ptr().cast(),
                &raw const reovim_ui_host,
            );
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_win_extmark(
    grid: i64,
    win: i32,
    ns_id: i64,
    mark_id: i64,
    row: i64,
    col: i64,
) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 6] = [
            ApiObject {
                kind: 2,
                data: ApiData { integer: grid },
            },
            ApiObject {
                kind: 9,
                data: ApiData {
                    integer: win as i64,
                },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: ns_id },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: mark_id },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: row },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: col },
            },
        ];
        ui_call_event(
            c"win_extmark".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 6,
                capacity: 6,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_popupmenu_show(
    items: ApiArray,
    selected: i64,
    row: i64,
    col: i64,
    grid: i64,
) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 5] = [
            ApiObject {
                kind: 5,
                data: ApiData { array: items },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: selected },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: row },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: col },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: grid },
            },
        ];
        ui_call_event(
            c"popupmenu_show".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 5,
                capacity: 5,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_popupmenu_hide() {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        ui_call_event(
            c"popupmenu_hide".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 0,
                capacity: 0,
                items: ptr::null_mut(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_popupmenu_select(selected: i64) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 1] = [ApiObject {
            kind: 2,
            data: ApiData { integer: selected },
        }];
        ui_call_event(
            c"popupmenu_select".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 1,
                capacity: 1,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_tabline_update(
    current: i32,
    tabs: ApiArray,
    current_buffer: i32,
    buffers: ApiArray,
) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 4] = [
            ApiObject {
                kind: 10,
                data: ApiData {
                    integer: current as i64,
                },
            },
            ApiObject {
                kind: 5,
                data: ApiData { array: tabs },
            },
            ApiObject {
                kind: 8,
                data: ApiData {
                    integer: current_buffer as i64,
                },
            },
            ApiObject {
                kind: 5,
                data: ApiData { array: buffers },
            },
        ];
        ui_call_event(
            c"tabline_update".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 4,
                capacity: 4,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_cmdline_show(
    content: ApiArray,
    pos: i64,
    firstc: ApiString,
    prompt: ApiString,
    indent: i64,
    level: i64,
    hl_id: i64,
) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 7] = [
            ApiObject {
                kind: 5,
                data: ApiData { array: content },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: pos },
            },
            ApiObject {
                kind: 4,
                data: ApiData { string: firstc },
            },
            ApiObject {
                kind: 4,
                data: ApiData { string: prompt },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: indent },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: level },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: hl_id },
            },
        ];
        ui_call_event(
            c"cmdline_show".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 7,
                capacity: 7,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_cmdline_pos(pos: i64, level: i64) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 2] = [
            ApiObject {
                kind: 2,
                data: ApiData { integer: pos },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: level },
            },
        ];
        ui_call_event(
            c"cmdline_pos".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 2,
                capacity: 2,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_cmdline_special_char(c: ApiString, shift: bool, level: i64) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 3] = [
            ApiObject {
                kind: 4,
                data: ApiData { string: c },
            },
            ApiObject {
                kind: 1,
                data: ApiData { boolean: shift },
            },
            ApiObject {
                kind: 2,
                data: ApiData { integer: level },
            },
        ];
        ui_call_event(
            c"cmdline_special_char".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 3,
                capacity: 3,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_cmdline_hide(level: i64, abort: bool) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 2] = [
            ApiObject {
                kind: 2,
                data: ApiData { integer: level },
            },
            ApiObject {
                kind: 1,
                data: ApiData { boolean: abort },
            },
        ];
        ui_call_event(
            c"cmdline_hide".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 2,
                capacity: 2,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_cmdline_block_show(lines: ApiArray) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 1] = [ApiObject {
            kind: 5,
            data: ApiData { array: lines },
        }];
        ui_call_event(
            c"cmdline_block_show".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 1,
                capacity: 1,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_cmdline_block_append(lines: ApiArray) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 1] = [ApiObject {
            kind: 5,
            data: ApiData { array: lines },
        }];
        ui_call_event(
            c"cmdline_block_append".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 1,
                capacity: 1,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_cmdline_block_hide() {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        ui_call_event(
            c"cmdline_block_hide".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 0,
                capacity: 0,
                items: ptr::null_mut(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_wildmenu_show(items: ApiArray) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 1] = [ApiObject {
            kind: 5,
            data: ApiData { array: items },
        }];
        ui_call_event(
            c"wildmenu_show".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 1,
                capacity: 1,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_wildmenu_select(selected: i64) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 1] = [ApiObject {
            kind: 2,
            data: ApiData { integer: selected },
        }];
        ui_call_event(
            c"wildmenu_select".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 1,
                capacity: 1,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_wildmenu_hide() {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        ui_call_event(
            c"wildmenu_hide".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 0,
                capacity: 0,
                items: ptr::null_mut(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_msg_show(
    kind: ApiString,
    content: ApiArray,
    replace_last: bool,
    history: bool,
    append: bool,
    id: ApiObject,
    trigger: ApiString,
) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 7] = [
            ApiObject {
                kind: 4,
                data: ApiData { string: kind },
            },
            ApiObject {
                kind: 5,
                data: ApiData { array: content },
            },
            ApiObject {
                kind: 1,
                data: ApiData {
                    boolean: replace_last,
                },
            },
            ApiObject {
                kind: 1,
                data: ApiData { boolean: history },
            },
            ApiObject {
                kind: 1,
                data: ApiData { boolean: append },
            },
            id,
            ApiObject {
                kind: 4,
                data: ApiData { string: trigger },
            },
        ];
        ui_call_event(
            c"msg_show".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 7,
                capacity: 7,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_msg_clear() {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        ui_call_event(
            c"msg_clear".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 0,
                capacity: 0,
                items: ptr::null_mut(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_msg_showcmd(content: ApiArray) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 1] = [ApiObject {
            kind: 5,
            data: ApiData { array: content },
        }];
        ui_call_event(
            c"msg_showcmd".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 1,
                capacity: 1,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_msg_showmode(content: ApiArray) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 1] = [ApiObject {
            kind: 5,
            data: ApiData { array: content },
        }];
        ui_call_event(
            c"msg_showmode".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 1,
                capacity: 1,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_msg_ruler(content: ApiArray) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 1] = [ApiObject {
            kind: 5,
            data: ApiData { array: content },
        }];
        ui_call_event(
            c"msg_ruler".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 1,
                capacity: 1,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_msg_history_show(entries: ApiArray, prev_cmd: bool) {
    static mut ENTERED: bool = false;
    unsafe {
        if ENTERED {
            return;
        }
        ENTERED = true;
        let mut items: [ApiObject; 2] = [
            ApiObject {
                kind: 5,
                data: ApiData { array: entries },
            },
            ApiObject {
                kind: 1,
                data: ApiData { boolean: prev_cmd },
            },
        ];
        ui_call_event(
            c"msg_history_show".as_ptr().cast_mut().cast(),
            ApiArray {
                size: 2,
                capacity: 2,
                items: items.as_mut_ptr(),
            },
        );
        ENTERED = false;
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ui_call_error_exit(status: i64) {
    unsafe {
        let mut any_call = false;
        let mut i = 0usize;
        while i < ui_count {
            let ui = uis[i];
            if true {
                remote_ui_error_exit(ui, status);
                any_call = true;
            }
            i += 1;
        }
        if any_call {
            reovim_ui_log(c"error_exit".as_ptr().cast(), &raw const reovim_ui_host);
        }
    }
}
