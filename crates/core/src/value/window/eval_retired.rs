//! Retired `eval/window.c` (REOVIM_RUST_CORE): the `reovim_window_host` table, the 74 static
//! C callbacks it named (ported below in source order), and the 42 window builtins and helpers
//! the file exported, which now call the Rust kernels directly with this host.
#![allow(non_upper_case_globals, non_snake_case, clippy::missing_safety_doc)]

use super::retired::{
    reovim_window_close_lock, reovim_window_command_frame, reovim_window_delete_tab_handle,
    reovim_window_frame_lock, reovim_window_initial_snapshot, reovim_window_last_win_id,
    reovim_window_min_ch, reovim_window_register_tab, reovim_window_register_window,
    reovim_window_split_lock, reovim_window_unregister_window,
};
use super::{List, SwitchWin, Value, WindowHost};
use crate::decoration::ApiString;
use crate::garray::ArrayHost;
use crate::maps::{Map, Set, reovim_set_destroy};
use crate::quickfix::retired::{copy_loclist_stack, qf_free_all, qf_stack_get_bufnr};
use crate::ui::retired::{
    ui_call_win_external_pos, ui_call_win_float_pos, ui_call_win_hide, ui_call_win_pos,
    ui_call_win_viewport, ui_call_win_viewport_margins,
};
use core::{ffi::c_void, ptr};

/// `#[repr(transparent)]` so C and the other Rust modules see a plain `ReovimWindowHost`.
#[repr(transparent)]
pub struct SyncHost(pub WindowHost);
unsafe impl Sync for SyncHost {}

/// `offsetof(cmdmod_T, cmod_flags / cmod_split / cmod_tab)`.
const CMOD_FLAGS: usize = 0;
const CMOD_SPLIT: usize = 4;
const CMOD_TAB: usize = 8;
/// `kvec_t` member offsets (`size`, `capacity`, `items`), used for `aucmd_win_vec`,
/// `StringBuilder` and `buf_T.b_wininfo`.
const KV_SIZE: usize = 0;
const KV_CAPACITY: usize = 8;
const KV_ITEMS: usize = 16;
/// `offsetof(win_T, w_p_eiw)` and `offsetof(win_T, w_ns_set)`.
const W_P_EIW: usize = 840;
const W_NS_SET: usize = 48;
/// `offsetof(fmark_T, view)` (`fmark_T.mark` is at offset 0).
const FMARK_VIEW: usize = 24;
/// `sizeof(WinConfig)` and the non-zero members of `WIN_CONFIG_INIT`: `bufpos.lnum` (-1),
/// `focusable` and `mouse` (true), `zindex` (`kZIndexFloatDefault`), `_cmdline_offset`
/// (`INT_MAX`). Every other member is zero (`kWinStyleUnused`, NULL, false).
const CONFIG_SIZE: usize = 480;
const CONFIG_BUFPOS_LNUM: usize = 4;
const CONFIG_FOCUSABLE: usize = 49;
const CONFIG_MOUSE: usize = 50;
const CONFIG_ZINDEX: usize = 56;
const CONFIG_CMDLINE_OFFSET: usize = 472;
const ZINDEX_FLOAT_DEFAULT: i32 = 50;
/// `kUIMessages`, `kUIMultigrid` (ui_defs.h).
const UI_MESSAGES: i32 = 4;
const UI_MULTIGRID: i32 = 6;
/// `EVENT_WINRESIZED`, `EVENT_WINSCROLLED` are the host's `event_winresized/_winscrolled`.
/// `kCdScopeWindow/Tabpage/Global`, `kCdCauseWindow`, `kCdCauseAuto` (vim_defs.h).
const CD_SCOPE_WINDOW: i32 = 0;
const CD_SCOPE_TABPAGE: i32 = 1;
const CD_SCOPE_GLOBAL: i32 = 2;
const CD_CAUSE_WINDOW: i32 = 1;
const CD_CAUSE_AUTO: i32 = 2;
/// `MAXLNUM` (pos_defs.h) and `READ_BUFFER` (fileio.h).
const MAXLNUM: i32 = 0x7fff_ffff;
const READ_BUFFER: i32 = 0x08;
/// `ICONV_EINVAL` is `EINVAL`.
const EINVAL: i32 = 22;
/// `EXITFREE` is the `exitfree` cargo feature (src/nvim/CMakeLists.txt passes it);
/// `CASE_INSENSITIVE_FILENAME` is set for macOS and Windows (top-level CMakeLists.txt).
const EXITFREE: bool = cfg!(feature = "exitfree");
const CASE_INSENSITIVE_FILENAME: bool = cfg!(any(target_os = "macos", windows));

/// `HAVE_XATTR` (config.h): only probed on Linux.
const HAS_FILE_XATTR: bool = cfg!(target_os = "linux");
/// `O_APPEND`, `O_CREAT`, `O_TRUNC`, `O_EXCL`, `O_NOFOLLOW` of the target C library and
/// `UV_ENOTSUP`.
#[cfg(any(target_os = "macos", target_os = "ios", target_os = "freebsd"))]
mod open_flags {
    pub const O_APPEND: i32 = 0x8;
    pub const O_CREAT: i32 = 0x200;
    pub const O_TRUNC: i32 = 0x400;
    pub const O_EXCL: i32 = 0x800;
    pub const O_NOFOLLOW: i32 = 0x100;
    pub const UV_ENOTSUP: i32 = -45;
}
#[cfg(any(target_os = "linux", target_os = "android"))]
mod open_flags {
    pub const O_APPEND: i32 = 0o2000;
    pub const O_CREAT: i32 = 0o100;
    pub const O_TRUNC: i32 = 0o1000;
    pub const O_EXCL: i32 = 0o200;
    #[cfg(any(target_arch = "aarch64", target_arch = "arm"))]
    pub const O_NOFOLLOW: i32 = 0o100000;
    #[cfg(not(any(target_arch = "aarch64", target_arch = "arm")))]
    pub const O_NOFOLLOW: i32 = 0o400000;
    pub const UV_ENOTSUP: i32 = -95;
}
use open_flags::{O_APPEND, O_CREAT, O_EXCL, O_NOFOLLOW, O_TRUNC, UV_ENOTSUP};
/// `O_WRONLY`.
const O_WRONLY: i32 = 1;
/// `O_CREAT|O_WRONLY|O_EXCL|O_NOFOLLOW` and `O_CREAT|O_EXCL|O_NOFOLLOW`.
const BACKUP_PROBE_OPEN_FLAGS: i32 = O_CREAT | O_WRONLY | O_EXCL | O_NOFOLLOW;
const PATCH_OPEN_FLAGS: i32 = O_CREAT | O_EXCL | O_NOFOLLOW;

/// `reovim_buffer_skip_help_commands`: `CMD_bnext, CMD_sbnext, CMD_bNext, CMD_bprevious,
/// CMD_sbNext, CMD_sbprevious`.
static SKIP_HELP_COMMANDS: [i32; 6] = [30, 394, 21, 32, 389, 395];

/// `pos_T` passed by value to `mark_view_make`.
#[repr(C)]
#[derive(Clone, Copy)]
struct Pos {
    lnum: i32,
    col: i32,
    coladd: i32,
}
/// `fmarkv_T` returned by value from `mark_view_make`.
#[repr(C)]
#[derive(Clone, Copy)]
struct MarkView {
    topline_offset: i32,
    skipcol: i32,
}

/// Struct offsets and constants the callback bodies use, for tests/eval_retired_window_verify.py.
#[unsafe(no_mangle)]
pub static reovim_eval_window_native_layout: [usize; 17] = [
    CMOD_FLAGS,
    CMOD_SPLIT,
    CMOD_TAB,
    KV_SIZE,
    KV_CAPACITY,
    KV_ITEMS,
    W_P_EIW,
    W_NS_SET,
    size_of::<Set>(),
    FMARK_VIEW,
    size_of::<MarkView>(),
    size_of::<Pos>(),
    CONFIG_SIZE,
    size_of::<ApiString>(),
    size_of::<usize>(),
    size_of::<*mut c_void>(),
    size_of::<i64>(),
];
#[unsafe(no_mangle)]
pub static reovim_eval_window_native_constants: [i64; 18] = [
    UI_MESSAGES as i64,
    UI_MULTIGRID as i64,
    CD_SCOPE_WINDOW as i64,
    CD_SCOPE_TABPAGE as i64,
    CD_SCOPE_GLOBAL as i64,
    CD_CAUSE_WINDOW as i64,
    CD_CAUSE_AUTO as i64,
    MAXLNUM as i64,
    READ_BUFFER as i64,
    EINVAL as i64,
    EXITFREE as i64,
    CASE_INSENSITIVE_FILENAME as i64,
    ZINDEX_FLOAT_DEFAULT as i64,
    CONFIG_BUFPOS_LNUM as i64,
    CONFIG_FOCUSABLE as i64,
    CONFIG_MOUSE as i64,
    CONFIG_ZINDEX as i64,
    CONFIG_CMDLINE_OFFSET as i64,
];

#[inline]
fn host() -> &'static WindowHost {
    &REOVIM_WINDOW_HOST.0
}
#[inline]
unsafe fn at<T>(base: *mut c_void, offset: usize) -> *mut T {
    unsafe { base.cast::<u8>().add(offset).cast() }
}

// The 74 static callbacks of eval/window.c, in source order.

unsafe extern "C" fn reovim_window_aucmd(w: *mut c_void) -> bool {
    unsafe { is_aucmd_win(w) }
}
unsafe extern "C" fn reovim_window_block(block: bool) {
    unsafe {
        if block {
            block_autocmds();
        } else {
            unblock_autocmds();
        }
    }
}
unsafe extern "C" fn reovim_window_redraw_level(p: *mut c_void, level: i32) {
    unsafe {
        if p.is_null() {
            redraw_all_later(level);
        } else {
            redraw_later(p, level);
        }
    }
}
unsafe extern "C" fn reovim_window_event_ignored(p: *mut c_void, resize: bool) -> bool {
    unsafe {
        let h = host();
        let event = if resize {
            h.event_winresized
        } else {
            h.event_winscrolled
        };
        event_ignored(event, *at::<*mut u8>(p, W_P_EIW))
    }
}
unsafe extern "C" fn reovim_window_folding(
    w: *mut c_void,
    line: i32,
    start: *mut i32,
    end: *mut i32,
) -> bool {
    unsafe { hasFolding(w, line, start, end) }
}
unsafe extern "C" fn reovim_window_terminal_size(terminal: *mut c_void) {
    unsafe { terminal_check_size(terminal) }
}
unsafe extern "C" fn reovim_window_viewport_margins(p: *mut c_void) {
    unsafe {
        if ui_has(UI_MULTIGRID) {
            let h = host();
            let adj = at::<i32>(p, h.win_border_adj);
            ui_call_win_viewport_margins(
                i64::from(*at::<i32>(p, h.grid_handle)),
                *at::<i32>(p, h.win_handle),
                i64::from(*at::<i32>(p, h.win_row_offset)),
                i64::from(*adj.add(2)),
                i64::from(*at::<i32>(p, h.win_col_offset)),
                i64::from(*adj.add(1)),
            );
        }
    }
}
unsafe extern "C" fn reovim_window_redraw_line(w: *mut c_void, line: i32) {
    unsafe { redrawWinline(w, line) }
}
unsafe extern "C" fn reovim_window_diff_clear(t: *mut c_void) {
    unsafe { diff_clear(t) }
}
unsafe extern "C" fn reovim_window_hide_grid(grid: i32) {
    unsafe { ui_call_win_hide(i64::from(grid)) }
}
unsafe extern "C" fn reovim_window_copy_loclist(old: *mut c_void, new: *mut c_void) {
    unsafe { copy_loclist_stack(old, new) }
}
unsafe extern "C" fn reovim_window_buffer_changed(b: *mut c_void) -> bool {
    unsafe { bufIsChanged(b) }
}
unsafe extern "C" fn reovim_window_set_buffer_ref(r: *mut c_void, b: *mut c_void) {
    unsafe { set_bufref(r, b) }
}
unsafe extern "C" fn reovim_window_has_event(event: i32) -> bool {
    unsafe { has_event(event) }
}
unsafe extern "C" fn reovim_window_path_compare(a: *const u8, b: *const u8) -> i32 {
    unsafe { pathcmp(a, b, -1) }
}
unsafe extern "C" fn reovim_window_dirchanged(dir: *mut u8, scope: i32, pre: bool) {
    let scope = match scope {
        0 => CD_SCOPE_WINDOW,
        1 => CD_SCOPE_TABPAGE,
        _ => CD_SCOPE_GLOBAL,
    };
    unsafe { do_autocmd_dirchanged(dir, scope, CD_CAUSE_WINDOW, pre) }
}
unsafe extern "C" fn reovim_window_shorten_names() {
    unsafe { shorten_fnames(1) }
}
unsafe extern "C" fn reovim_window_destroy_aucmd_vec() {
    unsafe {
        let v: *mut c_void = (&raw mut aucmd_win_vec).cast();
        xfree(*at::<*mut c_void>(v, KV_ITEMS));
        *at::<usize>(v, KV_SIZE) = 0;
        *at::<usize>(v, KV_CAPACITY) = 0;
        *at::<*mut c_void>(v, KV_ITEMS) = ptr::null_mut();
    }
}
unsafe extern "C" fn reovim_window_init_config(p: *mut c_void) {
    unsafe {
        p.cast::<u8>().write_bytes(0, CONFIG_SIZE);
        *at::<i32>(p, CONFIG_BUFPOS_LNUM) = -1;
        *at::<bool>(p, CONFIG_FOCUSABLE) = true;
        *at::<bool>(p, CONFIG_MOUSE) = true;
        *at::<i32>(p, CONFIG_ZINDEX) = ZINDEX_FLOAT_DEFAULT;
        *at::<i32>(p, CONFIG_CMDLINE_OFFSET) = i32::MAX;
    }
}
unsafe extern "C" fn reovim_window_init_namespace_set(p: *mut c_void) {
    unsafe { at::<Set>(p, W_NS_SET).write_bytes(0, 1) }
}
unsafe extern "C" fn reovim_window_unlink_alist(a: *mut c_void) {
    unsafe { alist_unlink(a) }
}
unsafe extern "C" fn reovim_window_destroy_namespace_set(p: *mut c_void) {
    unsafe { reovim_set_destroy(at::<Set>(p, W_NS_SET), &raw const reovim_array_host) }
}
unsafe extern "C" fn reovim_window_clear_tag_entry(p: *mut c_void) {
    unsafe { tagstack_clear_entry(p) }
}
unsafe extern "C" fn reovim_window_free_quickfix(p: *mut c_void) {
    unsafe { qf_free_all(p) }
}
unsafe extern "C" fn reovim_window_virtual_active(w: *mut c_void) -> bool {
    unsafe { virtual_active(w) }
}
unsafe extern "C" fn reovim_window_clear_command_area() {
    unsafe {
        let h = host();
        let mut grid: *mut c_void = (&raw mut default_gridview).cast();
        if !ui_has(UI_MESSAGES) {
            msg_grid_validate();
            grid = (&raw mut msg_grid_adj).cast();
        }
        grid_clear(grid, *h.cmdline_row, *h.rows, 0, *h.columns, 0);
    }
}
#[allow(clippy::too_many_arguments)]
unsafe extern "C" fn reovim_window_send_viewport(
    grid: i32,
    win: i32,
    top: i32,
    bottom: i32,
    line: i32,
    col: i32,
    count: i32,
    delta: i64,
) {
    unsafe {
        ui_call_win_viewport(
            i64::from(grid),
            win,
            i64::from(top),
            i64::from(bottom),
            i64::from(line),
            i64::from(col),
            i64::from(count),
            delta,
        )
    }
}
unsafe extern "C" fn reovim_window_help_buffer(b: *mut c_void) -> bool {
    unsafe { bt_help(b) }
}
unsafe extern "C" fn reovim_window_send_position(p: *mut c_void) {
    unsafe {
        let h = host();
        ui_call_win_pos(
            i64::from(*at::<i32>(p, h.grid_handle)),
            *at::<i32>(p, h.win_handle),
            i64::from(*at::<i32>(p, h.win_row)),
            i64::from(*at::<i32>(p, h.win_col)),
            i64::from(*at::<i32>(p, h.win_width)),
            i64::from(*at::<i32>(p, h.win_height)),
        );
    }
}
unsafe extern "C" fn reovim_window_send_float_position(
    p: *mut c_void,
    config: *mut c_void,
    g: *mut c_void,
    row: f64,
    col: f64,
) {
    unsafe {
        let h = host();
        let anchor = *at::<i32>(config, h.config_anchor);
        let anchor = cstr_as_string(
            *(&raw const float_anchor_str)
                .cast::<*const u8>()
                .add(anchor as usize),
        );
        let grid: *mut c_void = at(p, h.win_grid);
        ui_call_win_float_pos(
            i64::from(*at::<i32>(p, h.grid_handle)),
            *at::<i32>(p, h.win_handle),
            anchor,
            i64::from(*at::<i32>(g, h.screen_handle)),
            row,
            col,
            *at::<bool>(config, h.config_mouse),
            i64::from(*at::<i32>(grid, h.grid_zindex)),
            i64::from(*at::<usize>(grid, h.grid_comp_index) as i32),
            i64::from(*at::<i32>(p, h.win_row)),
            i64::from(*at::<i32>(p, h.win_col)),
        );
    }
}
unsafe extern "C" fn reovim_window_send_external_position(grid: i32, win: i32) {
    unsafe { ui_call_win_external_pos(i64::from(grid), win) }
}
unsafe extern "C" fn reovim_window_langmap_key(mut key: i32) -> i32 {
    unsafe {
        // LANGMAP_ADJUST(key, true)
        if *p_langmap != 0
            && (p_lrm != 0
                || if vgetc_busy != 0 {
                    typebuf_maplen() == 0
                } else {
                    KeyTyped
                })
            && KeyStuffed == 0
            && key >= 0
        {
            key = if key < 256 {
                i32::from(*(&raw const langmap_mapchar).cast::<u8>().add(key as usize))
            } else {
                langmap_adjust_mb(key)
            };
        }
        key
    }
}
unsafe extern "C" fn reovim_window_view_quickfix() {
    unsafe { qf_view_result(true) }
}
unsafe extern "C" fn reovim_buffer_lookup(number: i32) -> *mut c_void {
    unsafe { crate::maps::pmap_get_int((&raw mut buffer_handles).cast(), number) }
}
unsafe extern "C" fn reovim_buffer_replace_home(b: *mut c_void, name: *mut u8) -> *mut u8 {
    unsafe { home_replace_save(b, name) }
}
unsafe extern "C" fn reovim_buffer_history_push(b: *mut c_void) {
    unsafe {
        // kv_pushp(buf->b_wininfo); the new slot is left for the caller.
        let h = host();
        let size = at::<usize>(b, h.buffer_infos_size);
        let capacity = at::<usize>(b, h.buffer_infos_capacity);
        let items = at::<*mut c_void>(b, h.buffer_infos_items);
        if *size == *capacity {
            *capacity = if *capacity != 0 { *capacity << 1 } else { 8 };
            *items = xrealloc(*items, size_of::<*mut c_void>() * *capacity);
        }
        *size += 1;
    }
}
unsafe extern "C" fn reovim_buffer_history_view(i: *mut c_void, w: *mut c_void) {
    unsafe {
        let mark: *mut c_void = at(i, host().info_mark);
        *at::<MarkView>(mark, FMARK_VIEW) = mark_view_make(w, *mark.cast::<Pos>());
    }
}
unsafe extern "C" fn reovim_buffer_didset_options(w: *mut c_void, valid: bool) {
    unsafe { didset_window_options(w, valid) }
}
unsafe extern "C" fn reovim_buffer_iconv_native(
    fd: *mut c_void,
    from: *mut *const u8,
    fromlen: *mut usize,
    to: *mut *mut u8,
    tolen: *mut usize,
    incomplete: *mut bool,
) -> usize {
    unsafe {
        let result = iconv(fd, from, fromlen, to, tolen);
        *incomplete = *errno() == EINVAL;
        result
    }
}
unsafe extern "C" fn reovim_buffer_terminal_close(terminal: *mut *mut c_void) {
    unsafe { terminal_close(terminal, -1) }
}
unsafe extern "C" fn reovim_buffer_chdir_file(name: *mut u8) -> i32 {
    unsafe { vim_chdirfile(name, CD_CAUSE_AUTO) }
}
unsafe extern "C" fn reovim_buffer_resolve_shortcut(name: *mut u8) -> *mut u8 {
    #[cfg(windows)]
    unsafe {
        os_resolve_shortcut(name)
    }
    #[cfg(not(windows))]
    {
        let _ = name;
        ptr::null_mut()
    }
}
unsafe extern "C" fn reovim_buffer_check_arg_index(window: *mut c_void) {
    unsafe { check_arg_idx(window) }
}
unsafe extern "C" fn reovim_buffer_prep_buffer(context: *mut c_void, buffer: *mut c_void) {
    unsafe { aucmd_prepbuf(context, buffer) }
}
unsafe extern "C" fn reovim_buffer_restore_buffer(context: *mut c_void) {
    unsafe { aucmd_restbuf(context) }
}
unsafe extern "C" fn reovim_buffer_get_line(buffer: *mut c_void, line: i32) -> *mut u8 {
    unsafe { ml_get_buf(buffer, line) }
}
unsafe extern "C" fn reovim_buffer_get_line_len(buffer: *mut c_void, line: i32) -> i32 {
    unsafe { ml_get_buf_len(buffer, line) }
}
unsafe extern "C" fn reovim_buffer_builder_extend(builder: *mut c_void, count: usize) -> *mut u8 {
    unsafe {
        let size = at::<usize>(builder, KV_SIZE);
        let capacity = at::<usize>(builder, KV_CAPACITY);
        let items = at::<*mut u8>(builder, KV_ITEMS);
        let old = *size;
        // kv_ensure_space(*sb, count)
        if *capacity < old + count {
            // kv_roundup32 on the size_t capacity
            let mut x = old + count - 1;
            x |= x >> 1;
            x |= x >> 2;
            x |= x >> 4;
            x |= x >> 8;
            x |= x >> 16;
            *capacity = x.wrapping_add(1);
            *items = xrealloc((*items).cast(), *capacity).cast();
        }
        *size = old + count;
        (*items).add(old)
    }
}
unsafe extern "C" fn reovim_buffer_read_file(
    full: *mut u8,
    name: *mut u8,
    lines: i32,
    args: *mut c_void,
    flags: i32,
    silent: bool,
) -> i32 {
    unsafe {
        readfile(
            full,
            name,
            lines,
            0,
            MAXLNUM,
            args,
            flags | READ_BUFFER,
            silent,
        )
    }
}
unsafe extern "C" fn reovim_buffer_time_differs(info: *mut c_void, seconds: i64, ns: i64) -> bool {
    unsafe { time_differs(info, seconds, ns) }
}
unsafe extern "C" fn reovim_buffer_file_pattern(pattern: *const u8, end: *const u8) -> *mut u8 {
    unsafe { file_pat_to_reg_pat(pattern, end, ptr::null_mut(), 0) }
}
unsafe extern "C" fn reovim_buffer_apply_event(
    event: i32,
    name: *mut u8,
    buffer: *mut c_void,
) -> bool {
    unsafe { apply_autocmds(event, name, name, false, buffer) }
}
unsafe extern "C" fn reovim_buffer_unregister(number: i32) {
    unsafe {
        map_del_int_ptr_t(&raw mut buffer_handles, number, ptr::null_mut());
    }
}
unsafe extern "C" fn reovim_buffer_remove_local_autocommands(buffer: *mut c_void) {
    unsafe { aubuflocal_remove(buffer) }
}
unsafe extern "C" fn reovim_buffer_fix_filename_case(name: *mut u8) {
    if CASE_INSENSITIVE_FILENAME {
        unsafe { path_fix_case(name) }
    }
}
unsafe extern "C" fn reovim_buffer_may_end_visual() -> bool {
    #[cfg(feature = "exitfree")]
    unsafe {
        !entered_free_all_mem
    }
    #[cfg(not(feature = "exitfree"))]
    true
}
unsafe extern "C" fn reovim_buffer_check_timestamp(buffer: *mut c_void) {
    unsafe {
        buf_check_timestamp(buffer);
    }
}
unsafe extern "C" fn reovim_buffer_keymap_init() {
    unsafe {
        keymap_init();
    }
}
unsafe extern "C" fn reovim_buffer_parse_spell_language(window: *mut c_void) {
    unsafe {
        parse_spelllang(window);
    }
}
unsafe extern "C" fn reovim_buffer_current_time() -> i64 {
    unsafe { time(ptr::null_mut()) }
}
unsafe extern "C" fn reovim_buffer_recover() {
    unsafe { ml_recover(false) }
}
unsafe extern "C" fn reovim_buffer_prepare_read_arguments(args: *mut c_void, buffer: *mut c_void) {
    unsafe { prep_exarg(args, buffer) }
}
unsafe extern "C" fn reovim_buffer_open_memline(buffer: *mut c_void) -> i32 {
    unsafe { ml_open(buffer) }
}
unsafe extern "C" fn reovim_buffer_allocation_error(fatal: bool) {
    unsafe {
        if fatal {
            emsg(reovim_text_gettext(
                c"E82: Cannot allocate any buffer, exiting..."
                    .as_ptr()
                    .cast(),
            ));
            v_dying = 2;
            getout(2);
        } else {
            emsg(reovim_text_gettext(
                c"E83: Cannot allocate buffer, using other one..."
                    .as_ptr()
                    .cast(),
            ));
        }
    }
}
unsafe extern "C" fn reovim_buffer_autowrite(buffer: *mut c_void) -> i32 {
    unsafe { autowrite(buffer, false) }
}
unsafe extern "C" fn reovim_buffer_messages_ui() -> bool {
    unsafe { ui_has(UI_MESSAGES) }
}
unsafe extern "C" fn reovim_buffer_terminal_running(terminal: *mut c_void) -> bool {
    unsafe { terminal_running(terminal) }
}
unsafe extern "C" fn reovim_buffer_list_format_time(text: *mut u8, size: usize, used: i64) {
    unsafe { undo_fmt_time(text, size, used) }
}
unsafe extern "C" fn reovim_write_busy_message(buffer: *mut c_void, name: *mut u8) {
    unsafe { filemess(buffer, name, c"".as_ptr().cast_mut().cast()) }
}
unsafe extern "C" fn reovim_write_need_conversion(encoding: *mut u8) -> bool {
    unsafe { need_conversion(encoding) }
}
unsafe extern "C" fn reovim_write_iconv_close(descriptor: *mut c_void) {
    unsafe {
        iconv_close(descriptor);
    }
}
unsafe extern "C" fn reovim_write_quoted_name(size: usize, buffer: *mut c_void, name: *mut u8) {
    unsafe { add_quoted_fname(host().io_buffer, size, buffer, name) }
}
unsafe extern "C" fn reovim_write_message_counts(space: bool, lines: i32, chars: i32) {
    unsafe { msg_add_lines(i32::from(space), lines, i64::from(chars)) }
}
unsafe extern "C" fn reovim_write_store_file_info(buffer: *mut c_void, info: *mut c_void) {
    unsafe { buf_store_file_info(buffer, info) }
}

/// The ported callbacks in eval/window.c source order, for tests/eval_retired_window_verify.py.
#[unsafe(no_mangle)]
pub static reovim_eval_window_native_callbacks: SyncCallbacks = SyncCallbacks([
    reovim_window_aucmd as *const c_void,
    reovim_window_block as *const c_void,
    reovim_window_redraw_level as *const c_void,
    reovim_window_event_ignored as *const c_void,
    reovim_window_folding as *const c_void,
    reovim_window_terminal_size as *const c_void,
    reovim_window_viewport_margins as *const c_void,
    reovim_window_redraw_line as *const c_void,
    reovim_window_diff_clear as *const c_void,
    reovim_window_hide_grid as *const c_void,
    reovim_window_copy_loclist as *const c_void,
    reovim_window_buffer_changed as *const c_void,
    reovim_window_set_buffer_ref as *const c_void,
    reovim_window_has_event as *const c_void,
    reovim_window_path_compare as *const c_void,
    reovim_window_dirchanged as *const c_void,
    reovim_window_shorten_names as *const c_void,
    reovim_window_destroy_aucmd_vec as *const c_void,
    reovim_window_init_config as *const c_void,
    reovim_window_init_namespace_set as *const c_void,
    reovim_window_unlink_alist as *const c_void,
    reovim_window_destroy_namespace_set as *const c_void,
    reovim_window_clear_tag_entry as *const c_void,
    reovim_window_free_quickfix as *const c_void,
    reovim_window_virtual_active as *const c_void,
    reovim_window_clear_command_area as *const c_void,
    reovim_window_send_viewport as *const c_void,
    reovim_window_help_buffer as *const c_void,
    reovim_window_send_position as *const c_void,
    reovim_window_send_float_position as *const c_void,
    reovim_window_send_external_position as *const c_void,
    reovim_window_langmap_key as *const c_void,
    reovim_window_view_quickfix as *const c_void,
    reovim_buffer_lookup as *const c_void,
    reovim_buffer_replace_home as *const c_void,
    reovim_buffer_history_push as *const c_void,
    reovim_buffer_history_view as *const c_void,
    reovim_buffer_didset_options as *const c_void,
    reovim_buffer_iconv_native as *const c_void,
    reovim_buffer_terminal_close as *const c_void,
    reovim_buffer_chdir_file as *const c_void,
    reovim_buffer_resolve_shortcut as *const c_void,
    reovim_buffer_check_arg_index as *const c_void,
    reovim_buffer_prep_buffer as *const c_void,
    reovim_buffer_restore_buffer as *const c_void,
    reovim_buffer_get_line as *const c_void,
    reovim_buffer_get_line_len as *const c_void,
    reovim_buffer_builder_extend as *const c_void,
    reovim_buffer_read_file as *const c_void,
    reovim_buffer_time_differs as *const c_void,
    reovim_buffer_file_pattern as *const c_void,
    reovim_buffer_apply_event as *const c_void,
    reovim_buffer_unregister as *const c_void,
    reovim_buffer_remove_local_autocommands as *const c_void,
    reovim_buffer_fix_filename_case as *const c_void,
    reovim_buffer_may_end_visual as *const c_void,
    reovim_buffer_check_timestamp as *const c_void,
    reovim_buffer_keymap_init as *const c_void,
    reovim_buffer_parse_spell_language as *const c_void,
    reovim_buffer_current_time as *const c_void,
    reovim_buffer_recover as *const c_void,
    reovim_buffer_prepare_read_arguments as *const c_void,
    reovim_buffer_open_memline as *const c_void,
    reovim_buffer_allocation_error as *const c_void,
    reovim_buffer_autowrite as *const c_void,
    reovim_buffer_messages_ui as *const c_void,
    reovim_buffer_terminal_running as *const c_void,
    reovim_buffer_list_format_time as *const c_void,
    reovim_write_busy_message as *const c_void,
    reovim_write_need_conversion as *const c_void,
    reovim_write_iconv_close as *const c_void,
    reovim_write_quoted_name as *const c_void,
    reovim_write_message_counts as *const c_void,
    reovim_write_store_file_info as *const c_void,
]);
#[repr(transparent)]
pub struct SyncCallbacks(pub [*const c_void; 74]);
unsafe impl Sync for SyncCallbacks {}

unsafe fn errno() -> *mut i32 {
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "freebsd"))]
    unsafe {
        __error()
    }
    #[cfg(any(target_os = "linux", target_os = "android"))]
    unsafe {
        __errno_location()
    }
}

// The functions eval/window.c exported, bound to this host.

macro_rules! entry {
    ($($c_name:ident => $kernel:ident ($($arg:ident: $ty:ty),*) -> $ret:ty;)*) => {$(
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $c_name($($arg: $ty),*) -> $ret {
            unsafe { super::$kernel($($arg,)* &raw const REOVIM_WINDOW_HOST.0) }
        }
    )*};
}
macro_rules! builtins {
    ($($c_name:ident => $kernel:ident;)*) => {$(
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $c_name(a: *mut Value, r: *mut Value, d: *mut c_void) {
            unsafe { super::$kernel(a, r, d, &raw const REOVIM_WINDOW_HOST.0) }
        }
    )*};
}
entry! {
    win_has_winnr => reovim_win_has_winnr(wp: *mut c_void, tp: *mut c_void) -> bool;
    win_id2wp => reovim_win_id2wp(id: i32) -> *mut c_void;
    win_id2wp_tp => reovim_win_id2wp_tp(id: i32, tpp: *mut *mut c_void) -> *mut c_void;
    win_findbuf => reovim_win_findbuf(args: *mut Value, list: *mut List) -> ();
    find_win_by_nr => reovim_find_win_by_nr(arg: *mut Value, tp: *mut c_void) -> *mut c_void;
    find_win_by_nr_or_id => reovim_find_win_by_nr_or_id(arg: *mut Value) -> *mut c_void;
    find_tabwin => reovim_find_tabwin(w: *mut Value, t: *mut Value) -> *mut c_void;
    win_execute_before => reovim_win_execute_before(
        args: *mut c_void,
        wp: *mut c_void,
        tp: *mut c_void
    ) -> bool;
    win_execute_after => reovim_win_execute_after(args: *mut c_void) -> ();
    switch_win => reovim_switch_win(
        s: *mut SwitchWin,
        w: *mut c_void,
        t: *mut c_void,
        no_display: bool
    ) -> i32;
    switch_win_noblock => reovim_switch_win_noblock(
        s: *mut SwitchWin,
        w: *mut c_void,
        t: *mut c_void,
        no_display: bool
    ) -> i32;
    restore_win => reovim_restore_win(s: *mut SwitchWin, no_display: bool) -> ();
    restore_win_noblock => reovim_restore_win_noblock(s: *mut SwitchWin, no_display: bool) -> ();
}
builtins! {
    f_gettabinfo => reovim_f_gettabinfo;
    f_getwininfo => reovim_f_getwininfo;
    f_getwinpos => reovim_f_getwinpos;
    f_getwinposx => reovim_f_getwinposx;
    f_getwinposy => reovim_f_getwinposy;
    f_tabpagenr => reovim_f_tabpagenr;
    f_tabpagewinnr => reovim_f_tabpagewinnr;
    f_win_execute => reovim_f_win_execute;
    f_win_findbuf => reovim_f_win_findbuf;
    f_win_getid => reovim_f_win_getid;
    f_win_gotoid => reovim_f_win_gotoid;
    f_win_id2tabwin => reovim_f_win_id2tabwin;
    f_win_id2win => reovim_f_win_id2win;
    f_win_move_separator => reovim_f_win_move_separator;
    f_win_move_statusline => reovim_f_win_move_statusline;
    f_win_screenpos => reovim_f_win_screenpos;
    f_win_splitmove => reovim_f_win_splitmove;
    f_win_gettype => reovim_f_win_gettype;
    f_getcmdwintype => reovim_f_getcmdwintype;
    f_winbufnr => reovim_f_winbufnr;
    f_wincol => reovim_f_wincol;
    f_winheight => reovim_f_winheight;
    f_winlayout => reovim_f_winlayout;
    f_winline => reovim_f_winline;
    f_winnr => reovim_f_winnr;
    f_winrestcmd => reovim_f_winrestcmd;
    f_winrestview => reovim_f_winrestview;
    f_winsaveview => reovim_f_winsaveview;
    f_winwidth => reovim_f_winwidth;
}

#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static mut Columns: u8;
    static mut IObuff: u8;
    static mut NameBuff: u8;
    static mut RedrawingDisabled: u8;
    static mut Rows: u8;
    static mut State: u8;
    static mut VIsual: u8;
    static mut VIsual_active: u8;
    static mut VIsual_reselect: u8;
    static mut allow_keys: u8;
    static mut au_new_curbuf: u8;
    static mut au_pending_free_buf: u8;
    static mut au_pending_free_win: u8;
    static mut aucmd_win_vec: u8;
    static mut autocmd_busy: u8;
    static mut autocmd_no_enter: u8;
    static mut autocmd_no_leave: u8;
    static mut clear_cmdline: u8;
    static mut cmdline_row: u8;
    static mut cmdline_win: u8;
    static mut cmdmod: u8;
    static mut cmdwin_buf: u8;
    static mut cmdwin_old_curwin: u8;
    static mut cmdwin_result: u8;
    static mut cmdwin_type: u8;
    static mut cmdwin_win: u8;
    static mut curbuf: u8;
    static mut current_sctx: u8;
    static mut curtab: u8;
    static mut curwin: u8;
    static mut default_grid: u8;
    static mut diff_need_scrollbind: u8;
    static mut e_invarg: u8;
    static mut empty_string_option: u8;
    static mut ex_no_reprint: u8;
    static mut exiting: u8;
    static mut first_tabpage: u8;
    static mut firstbuf: u8;
    static mut firstwin: u8;
    static mut full_screen: u8;
    static mut g_do_tagpreview: u8;
    static mut global_alist: u8;
    static mut globaldir: u8;
    static mut got_int: u8;
    static mut jop_flags: u8;
    static mut last_chdir_reason: u8;
    static mut lastbuf: u8;
    static mut lastused_tabpage: u8;
    static mut lastwin: u8;
    static mut mode_displayed: u8;
    static mut mouse_col: u8;
    static mut mouse_grid: u8;
    static mut mouse_row: u8;
    static mut msg_col: u8;
    static mut msg_row: u8;
    static mut msg_scroll: u8;
    static mut msg_scrolled: u8;
    static mut msg_silent: u8;
    static mut need_fileinfo: u8;
    static mut need_maketitle: u8;
    static mut need_wait_return: u8;
    static mut no_mapping: u8;
    static mut no_wait_return: u8;
    static mut p_acd: u8;
    static mut p_bdir: u8;
    static mut p_bex: u8;
    static mut p_bk: u8;
    static mut p_bsk: u8;
    static mut p_ccv: u8;
    static mut p_ch: u8;
    static mut p_confirm: u8;
    static mut p_cpo: u8;
    static mut p_ea: u8;
    static mut p_ead: u8;
    static mut p_fdls: u8;
    static mut p_fic: u8;
    static mut p_fs: u8;
    static mut p_hid: u8;
    static mut p_icon: u8;
    static mut p_iconstring: u8;
    static mut p_ls: u8;
    static mut p_mls: u8;
    static mut p_pm: u8;
    static mut p_pvh: u8;
    static mut p_report: u8;
    static mut p_ru: u8;
    static mut p_sb: u8;
    static mut p_sol: u8;
    static mut p_spk: u8;
    static mut p_spr: u8;
    static mut p_stal: u8;
    static mut p_title: u8;
    static mut p_titlelen: u8;
    static mut p_titlestring: u8;
    static mut p_tpm: u8;
    static mut p_wb: u8;
    static mut p_wbr: u8;
    static mut p_wh: u8;
    static mut p_wic: u8;
    static mut p_window: u8;
    static mut p_wiw: u8;
    static mut p_wmh: u8;
    static mut p_wmw: u8;
    static mut p_write: u8;
    static mut postponed_split: u8;
    static mut postponed_split_tab: u8;
    static mut prevwin: u8;
    static mut readonlymode: u8;
    static mut redraw_cmdline: u8;
    static mut redraw_tabline: u8;
    static mut reovim_mark_host: u8;
    static mut reovim_mouse_host: u8;
    static mut reovim_text_host: u8;
    static mut reovim_value_host: u8;
    static mut restart_edit: u8;
    static mut secure: u8;
    static mut skip_update_topline: u8;
    static mut skip_win_fix_cursor: u8;
    static mut skip_win_fix_scroll: u8;
    static mut starting: u8;
    static mut stl_syntax: u8;
    static mut stop_insert_mode: u8;
    static mut swap_exists_action: u8;
    static mut swap_exists_did_quit: u8;
    static mut swb_flags: u8;
    static mut tabpage_move_disallowed: u8;
    static mut tcl_flags: u8;
    static mut topframe: u8;
    static mut updating_screen: u8;
    static mut buffer_handles: Map;
    static float_anchor_str: [*const u8; 4];
    static mut default_gridview: u8;
    static mut msg_grid_adj: u8;
    static p_langmap: *mut u8;
    static p_lrm: i32;
    static vgetc_busy: i32;
    static KeyTyped: bool;
    static KeyStuffed: i32;
    static langmap_mapchar: [u8; 256];
    static mut v_dying: i32;
    static reovim_array_host: ArrayHost;
    #[cfg(feature = "exitfree")]
    static entered_free_all_mem: bool;
    fn is_aucmd_win(win: *mut c_void) -> bool;
    fn block_autocmds();
    fn unblock_autocmds();
    fn redraw_later(wp: *mut c_void, kind: i32);
    fn redraw_all_later(kind: i32);
    fn event_ignored(event: i32, ei: *mut u8) -> bool;
    fn hasFolding(win: *mut c_void, lnum: i32, firstp: *mut i32, lastp: *mut i32) -> bool;
    fn terminal_check_size(term: *mut c_void);
    fn ui_has(ext: i32) -> bool;
    fn redrawWinline(wp: *mut c_void, lnum: i32);
    fn diff_clear(tp: *mut c_void);
    fn bufIsChanged(buf: *mut c_void) -> bool;
    fn set_bufref(bufref: *mut c_void, buf: *mut c_void);
    fn has_event(event: i32) -> bool;
    fn pathcmp(p: *const u8, q: *const u8, maxlen: i32) -> i32;
    fn do_autocmd_dirchanged(new_dir: *mut u8, scope: i32, cause: i32, pre: bool);
    fn shorten_fnames(force: i32);
    fn xfree(ptr: *mut c_void);
    fn xrealloc(ptr: *mut c_void, size: usize) -> *mut c_void;
    fn alist_unlink(al: *mut c_void);
    fn tagstack_clear_entry(item: *mut c_void);
    fn virtual_active(wp: *mut c_void) -> bool;
    fn msg_grid_validate();
    fn grid_clear(
        grid: *mut c_void,
        start_row: i32,
        end_row: i32,
        start_col: i32,
        end_col: i32,
        attr: i32,
    );
    fn bt_help(buf: *mut c_void) -> bool;
    fn cstr_as_string(text: *const u8) -> ApiString;
    fn typebuf_maplen() -> i32;
    fn langmap_adjust_mb(c: i32) -> i32;
    fn qf_view_result(split: bool);
    fn home_replace_save(buf: *mut c_void, src: *const u8) -> *mut u8;
    fn mark_view_make(wp: *const c_void, pos: Pos) -> MarkView;
    fn didset_window_options(wp: *mut c_void, valid_cursor: bool);
    fn iconv(
        cd: *mut c_void,
        inbuf: *mut *const u8,
        inbytesleft: *mut usize,
        outbuf: *mut *mut u8,
        outbytesleft: *mut usize,
    ) -> usize;
    fn iconv_close(cd: *mut c_void) -> i32;
    fn terminal_close(termpp: *mut *mut c_void, status: i32);
    fn vim_chdirfile(fname: *mut u8, cause: i32) -> i32;
    #[cfg(windows)]
    fn os_resolve_shortcut(fname: *const u8) -> *mut u8;
    fn check_arg_idx(win: *mut c_void);
    fn aucmd_prepbuf(aco: *mut c_void, buf: *mut c_void);
    fn aucmd_restbuf(aco: *mut c_void);
    fn ml_get_buf(buf: *mut c_void, lnum: i32) -> *mut u8;
    fn ml_get_buf_len(buf: *mut c_void, lnum: i32) -> i32;
    fn readfile(
        fname: *mut u8,
        sfname: *mut u8,
        from: i32,
        lines_to_skip: i32,
        lines_to_read: i32,
        eap: *mut c_void,
        flags: i32,
        silent: bool,
    ) -> i32;
    fn time_differs(file_info: *const c_void, mtime: i64, mtime_ns: i64) -> bool;
    fn file_pat_to_reg_pat(
        pat: *const u8,
        pat_end: *const u8,
        allow_dirs: *mut u8,
        no_bslash: i32,
    ) -> *mut u8;
    fn apply_autocmds(
        event: i32,
        fname: *mut u8,
        fname_io: *mut u8,
        force: bool,
        buf: *mut c_void,
    ) -> bool;
    fn map_del_int_ptr_t(map: *mut Map, key: i32, key_alloc: *mut i32) -> *mut c_void;
    fn aubuflocal_remove(buf: *mut c_void);
    fn path_fix_case(name: *mut u8);
    fn buf_check_timestamp(buf: *mut c_void) -> i32;
    fn keymap_init() -> *mut u8;
    fn parse_spelllang(wp: *mut c_void) -> *mut u8;
    fn time(tloc: *mut i64) -> i64;
    fn ml_recover(checkext: bool);
    fn prep_exarg(eap: *mut c_void, buf: *const c_void);
    fn ml_open(buf: *mut c_void) -> i32;
    fn emsg(s: *const u8) -> bool;
    fn reovim_text_gettext(message: *const u8) -> *const u8;
    fn getout(exitval: i32) -> !;
    fn autowrite(buf: *mut c_void, forceit: bool) -> i32;
    fn terminal_running(term: *const c_void) -> bool;
    fn undo_fmt_time(buf: *mut u8, buflen: usize, tt: i64);
    fn filemess(buf: *mut c_void, name: *mut u8, s: *mut u8);
    fn need_conversion(fenc: *const u8) -> bool;
    fn add_quoted_fname(ret_buf: *mut u8, buf_len: usize, buf: *const c_void, fname: *const u8);
    fn msg_add_lines(insert_space: i32, lnum: i32, nchars: i64);
    fn buf_store_file_info(buf: *mut c_void, file_info: *mut c_void);
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "freebsd"))]
    fn __error() -> *mut i32;
    #[cfg(any(target_os = "linux", target_os = "android"))]
    fn __errno_location() -> *mut i32;
    fn beep_flush();
    fn diffopt_closeoff() -> bool;
    fn diffopt_hiddenoff() -> bool;
    fn end_visual_mode();
    fn execute_common(_: *mut Value, _: *mut Value, _: i32);
    fn fix_fname(_: *const u8) -> *mut u8;
    fn get_fio_flags(_: *const u8) -> i32;
    fn get_local_additions();
    fn grab_file_name(_: i32, _: *mut i32) -> *mut u8;
    fn modname(_: *const u8, _: *const u8, _: bool) -> *mut u8;
    fn msg_add_fileformat(_: i32) -> bool;
    fn msg_puts(_: *const u8);
    fn msg_start();
    fn reovim_api_indirect_reovim_window_create_preview_buffer(_: *mut c_void) -> i32;
    fn reovim_api_indirect_reovim_window_find_api_window(_: i32) -> *mut c_void;
    fn reovim_api_indirect_reovim_window_find_for_float(_: i32, _: *mut c_void) -> *mut c_void;
    fn reovim_api_indirect_reovim_window_find_preview_buffer(_: i32, _: *mut c_void)
    -> *mut c_void;
    fn reovim_api_indirect_reovim_window_float_error(_: *mut c_void, _: bool);
    fn reovim_api_indirect_reovim_window_switch_error(_: *mut c_void, _: i32);
    fn reovim_api_indirect_reovim_window_try_enter(_: *mut c_void);
    fn reovim_api_indirect_reovim_window_try_leave(_: *mut c_void, _: *mut c_void);
    fn reovim_buffer_check_current();
    fn reovim_buffer_free_count() -> *mut i32;
    fn reovim_buffer_last_title_value(_: bool) -> *mut *mut u8;
    fn reovim_buffer_next_number() -> *mut i32;
    fn reovim_buffer_register(_: *mut c_void, _: i32);
    fn reset_VIsual_and_resel();
    fn set_rw_fname(_: *mut u8, _: *mut u8) -> i32;
    fn text_locked_msg();
    fn vim_rename(_: *const u8, _: *const u8) -> i32;
    fn vim_tempname() -> *mut u8;
}

#[unsafe(export_name = "reovim_window_host")]
pub static REOVIM_WINDOW_HOST: SyncHost = SyncHost(WindowHost {
    values: (&raw const reovim_value_host).cast(),
    mouse: (&raw const reovim_mouse_host).cast(),
    current_win: (&raw mut curwin).cast(),
    first_win: (&raw mut firstwin).cast(),
    last_win: (&raw mut lastwin).cast(),
    prev_win: (&raw mut prevwin).cast(),
    current_tab: (&raw mut curtab).cast(),
    first_tab: (&raw mut first_tabpage).cast(),
    last_tab: (&raw mut lastused_tabpage).cast(),
    current_buf: (&raw mut curbuf).cast(),
    command_win: (&raw mut cmdwin_win).cast(),
    visual_active: (&raw mut VIsual_active).cast(),
    win_next: 112,          // offsetof(win_T, w_next)
    win_handle: 0,          // offsetof(win_T, handle)
    win_buffer: 8,          // offsetof(win_T, w_buffer)
    win_hide: 10894,        // offsetof(win_T, w_config.hide)
    win_focusable: 10473,   // offsetof(win_T, w_config.focusable)
    win_floating: 10417,    // offsetof(win_T, w_floating)
    win_preview: 996,       // offsetof(win_T, w_p_pvw)
    win_llist: 10936,       // offsetof(win_T, w_llist_ref)
    win_vars: 4152,         // offsetof(win_T, w_vars)
    win_cursor: 136,        // offsetof(win_T, w_cursor)
    win_height: 420,        // offsetof(win_T, w_height)
    win_width: 444,         // offsetof(win_T, w_width)
    win_view_height: 500,   // offsetof(win_T, w_view_height)
    win_view_width: 504,    // offsetof(win_T, w_view_width)
    win_status_height: 432, // offsetof(win_T, w_status_height)
    win_bar_height: 436,    // offsetof(win_T, w_winbar_height)
    win_row: 416,           // offsetof(win_T, w_winrow)
    win_col: 440,           // offsetof(win_T, w_wincol)
    win_topline: 364,       // offsetof(win_T, w_topline)
    win_botline: 608,       // offsetof(win_T, w_botline)
    win_leftcol: 384,       // offsetof(win_T, w_leftcol)
    win_skipcol: 388,       // offsetof(win_T, w_skipcol)
    win_topfill: 372,       // offsetof(win_T, w_topfill)
    win_curswant: 148,      // offsetof(win_T, w_curswant)
    win_set_curswant: 152,  // offsetof(win_T, w_set_curswant)
    win_wcol: 604,          // offsetof(win_T, w_wcol)
    win_wrow: 600,          // offsetof(win_T, w_wrow)
    tab_next: 8,            // offsetof(tabpage_T, tp_next)
    tab_current: 24,        // offsetof(tabpage_T, tp_curwin)
    tab_first: 40,          // offsetof(tabpage_T, tp_firstwin)
    tab_last: 48,           // offsetof(tabpage_T, tp_lastwin)
    tab_prev: 32,           // offsetof(tabpage_T, tp_prevwin)
    tab_vars: 216,          // offsetof(tabpage_T, tp_vars)
    tab_frame: 16,          // offsetof(tabpage_T, tp_topframe)
    buf_number: 0,          // offsetof(buf_T, b_fnum)
    buf_lines: 8,           // offsetof(buf_T, b_ml.ml_line_count)
    frame_layout: 0,        // offsetof(frame_T, fr_layout)
    frame_win: 56,          // offsetof(frame_T, fr_win)
    frame_child: 48,        // offsetof(frame_T, fr_child)
    frame_next: 32,         // offsetof(frame_T, fr_next)
    aucmd: reovim_window_aucmd,
    end_visual: end_visual_mode,
    block: reovim_window_block,
    frame_row: 1, // FR_ROW
    acd: (&raw const p_acd).cast(),
    visual: (&raw mut VIsual).cast(),
    cmdwin_type: (&raw const cmdwin_type).cast(),
    win_localdir: 792,    // offsetof(win_T,w_localdir)
    tab_localdir: 224,    // offsetof(tabpage_T,tp_localdir)
    buf_sfname: 168,      // offsetof(buf_T,b_sfname)
    buf_fname: 176,       // offsetof(buf_T,b_fname)
    win_redr_status: 700, // offsetof(win_T,w_redr_status)
    exec_win: 0,          // offsetof(win_execute_T,wp)
    exec_pos: 8,          // offsetof(win_execute_T,curpos)
    exec_cwd: 20,         // offsetof(win_execute_T,cwd)
    exec_status: 4116,    // offsetof(win_execute_T,cwd_status)
    exec_acd: 4120,       // offsetof(win_execute_T,apply_acd)
    exec_sfname: 4128,    // offsetof(win_execute_T,save_sfname)
    exec_switch: 4136,    // offsetof(win_execute_T,switchwin)
    exec_size: 4160,      // sizeof(win_execute_T)
    path_size: 4096,      // MAXPATHL
    execute: execute_common,
    topframe: (&raw mut topframe).cast(),
    win_frame: 128,      // offsetof(win_T,w_frame)
    win_prev: 104,       // offsetof(win_T,w_prev)
    win_fixheight: 988,  // offsetof(win_T,w_p_wfh)
    win_fixwidth: 992,   // offsetof(win_T,w_p_wfw)
    win_fixbuf: 984,     // offsetof(win_T,w_p_wfb)
    win_vsep: 452,       // offsetof(win_T,w_vsep_width)
    win_hsep: 448,       // offsetof(win_T,w_hsep_height)
    win_fraction: 10904, // offsetof(win_T,w_fraction)
    frame_parent: 24,    // offsetof(frame_T,fr_parent)
    frame_prev: 40,      // offsetof(frame_T,fr_prev)
    frame_height: 12,    // offsetof(frame_T,fr_height)
    frame_width: 4,      // offsetof(frame_T,fr_width)
    tab_snapshot: 168,   // offsetof(tabpage_T,tp_snapshot)
    frame_size: 64,      // sizeof(frame_T)
    fraction_mult: 16384,
    min_height: (&raw const p_wmh).cast(),
    wanted_height: (&raw const p_wh).cast(),
    min_width: (&raw const p_wmw).cast(),
    wanted_width: (&raw const p_wiw).cast(),
    win_pos_changed: 10416, // offsetof(win_T,w_pos_changed)
    command_height: (&raw const p_ch).cast(),
    show_tabline: (&raw const p_stal).cast(),
    last_status: (&raw const p_ls).cast(),
    rows: (&raw const Rows).cast(),
    winbar: (&raw const p_wbr).cast(),
    min_ch: reovim_window_min_ch,
    win_relative: 10468, // offsetof(win_T,w_config.relative)
    tab_ch_used: 72,     // offsetof(tabpage_T,tp_ch_used)
    relative_window: 1,  // kFloatRelativeWindow
    columns: (&raw const Columns).cast(),
    cmdline_row: (&raw mut cmdline_row).cast(),
    redraw_cmdline: (&raw mut redraw_cmdline).cast(),
    win_config_height: 10436,     // offsetof(win_T,w_config.height)
    win_config_width: 10440,      // offsetof(win_T,w_config.width)
    win_prev_height: 428,         // offsetof(win_T,w_prev_height)
    win_localbar: 1088,           // offsetof(win_T,w_p_wbr)
    win_status_click: 10944,      // offsetof(win_T,w_status_click_defs)
    win_status_click_size: 10952, // offsetof(win_T,w_status_click_defs_size)
    win_bar_click: 10960,         // offsetof(win_T,w_winbar_click_defs)
    win_bar_click_size: 10968,    // offsetof(win_T,w_winbar_click_defs_size)
    redraw_level: reovim_window_redraw_level,
    update_valid: 10,           // UPD_VALID
    update_some: 35,            // UPD_SOME_VALID
    update_invalid: 40,         // UPD_NOT_VALID
    notdone: 2,                 // NOTDONE
    win_saved_cursor: 464,      // offsetof(win_T,w_save_cursor.w_cursor_save)
    win_corrected_cursor: 476,  // offsetof(win_T,w_save_cursor.w_cursor_corr)
    win_saved_topline: 456,     // offsetof(win_T,w_save_cursor.w_topline_save)
    win_corrected_topline: 460, // offsetof(win_T,w_save_cursor.w_topline_corr)
    win_valid: 540,             // offsetof(win_T,w_valid)
    frame_lock: reovim_window_frame_lock,
    split_below: (&raw const p_sb).cast(),
    split_right: (&raw const p_spr).cast(),
    lastused_tab: (&raw mut lastused_tabpage).cast(),
    tabclose_flags: (&raw const tcl_flags).cast(),
    tabclose_uselast: 2,   // kOptTclFlagUselast
    tabclose_left: 1,      // kOptTclFlagLeft
    win_outer_height: 532, // offsetof(win_T,w_height_outer)
    win_outer_width: 536,  // offsetof(win_T,w_width_outer)
    win_row_offset: 492,   // offsetof(win_T,w_winrow_off)
    win_foldcolumn: 832,   // offsetof(win_T,w_p_fdc)
    win_last_topline: 392, // offsetof(win_T,w_last_topline)
    win_last_topfill: 396, // offsetof(win_T,w_last_topfill)
    win_last_leftcol: 400, // offsetof(win_T,w_last_leftcol)
    win_last_skipcol: 404, // offsetof(win_T,w_last_skipcol)
    win_last_width: 408,   // offsetof(win_T,w_last_width)
    win_last_height: 412,  // offsetof(win_T,w_last_height)
    skip_scroll_fix: (&raw const skip_win_fix_scroll).cast(),
    tab_move_disallowed: (&raw const tabpage_move_disallowed).cast(),
    redraw_tabline: (&raw mut redraw_tabline).cast(),
    event_ignored: reovim_window_event_ignored,
    win_scrollbind: 1096,         // offsetof(win_T,w_p_scb)
    win_prev_fraction_row: 10908, // offsetof(win_T,w_prev_fraction_row)
    win_width_request: 512,       // offsetof(win_T,w_width_request)
    win_height_request: 508,      // offsetof(win_T,w_height_request)
    win_lines_valid: 620,         // offsetof(win_T,w_lines_valid)
    win_border_adj: 516,          // offsetof(win_T,w_border_adj)
    win_col_offset: 496,          // offsetof(win_T,w_wincol_off)
    win_scroll: 1024,             // offsetof(win_T,w_p_scr)
    win_scroll_sid: 2016,         // offsetof(win_T,w_p_script_ctx[kWinOptScroll].sc_sid)
    win_scroll_lnum: 2024,        // offsetof(win_T,w_p_script_ctx[kWinOptScroll].sc_lnum)
    buf_terminal: 12480,          // offsetof(buf_T,terminal)
    split_keep: (&raw const p_spk).cast(),
    exiting: (&raw const exiting).cast(),
    layout_sid: -7, // SID_WINLAYOUT
    folding: reovim_window_folding,
    terminal_size: reovim_window_terminal_size,
    viewport_margins: reovim_window_viewport_margins,
    win_fix_cursor_pending: 488, // offsetof(win_T,w_do_win_fix_cursor)
    win_prev_row: 424,           // offsetof(win_T,w_prev_winrow)
    skip_cursor_fix: (&raw const skip_win_fix_cursor).cast(),
    skip_update_topline: (&raw mut skip_update_topline).cast(),
    valid_wcol: 2,     // VALID_WCOL
    valid_crow: 16,    // VALID_CROW
    normal_modes: 137, // MODE_NORMAL|MODE_CMDLINE|MODE_TERMINAL
    text_locked_msg,
    beep: beep_flush,
    reset_visual: reset_VIsual_and_resel,
    win_conceal: 1128, // offsetof(win_T,w_p_cole)
    msg_scrolled: (&raw const msg_scrolled).cast(),
    redraw_line: reovim_window_redraw_line,
    win_external: 10472, // offsetof(win_T,w_config.external)
    win_grid: 10320,     // offsetof(win_T,w_grid_alloc)
    tab_max: (&raw const p_tpm).cast(),
    restart_edit: (&raw mut restart_edit).cast(),
    mode_displayed: (&raw const mode_displayed).cast(),
    clear_cmdline: (&raw mut clear_cmdline).cast(),
    stop_insert: (&raw mut stop_insert_mode).cast(),
    state: (&raw const State).cast(),
    insert_mode: 16,          // MODE_INSERT
    tab_old_rows: 56,         // offsetof(tabpage_T,tp_old_Rows_avail)
    tab_old_columns: 64,      // offsetof(tabpage_T,tp_old_Columns)
    buf_prompt_insert: 11220, // offsetof(buf_T,b_prompt_insert)
    starting: (&raw const starting).cast(),
    diff_scrollbind: (&raw mut diff_need_scrollbind).cast(),
    enter_invalid: 2,
    enter_autocmd: 8,
    leave_autocmd: 16,
    event_bufleave: 7,   // EVENT_BUFLEAVE
    event_winleave: 140, // EVENT_WINLEAVE
    event_tableave: 114, // EVENT_TABLEAVE
    event_tabenter: 113, // EVENT_TABENTER
    event_bufenter: 3,   // EVENT_BUFENTER
    command_frame: reovim_window_command_frame,
    win_pcmark: 4160,      // offsetof(win_T,w_pcmark)
    win_prev_pcmark: 4172, // offsetof(win_T,w_prev_pcmark)
    win_syntax: 16,        // offsetof(win_T,w_s)
    buf_syntax: 11264,     // offsetof(buf_T,b_s)
    win_alist: 776,        // offsetof(win_T,w_alist)
    win_arg_index: 784,    // offsetof(win_T,w_arg_idx)
    alist_refs: 24,        // offsetof(alist_T,al_refcount)
    tab_prevdir: 232,      // offsetof(tabpage_T,tp_prevdir)
    info_optset: 48,       // offsetof(WinInfo,wi_optset)
    info_options: 56,      // offsetof(WinInfo,wi_opt)
    info_folds: 1704,      // offsetof(WinInfo,wi_folds)
    grid_handle: 10320,    // offsetof(win_T,w_grid_alloc.handle)
    grid_size: 96,         // sizeof(((win_T *)0)->w_grid_alloc)
    snapshot_count: 3,     // SNAP_COUNT
    cmdline_win: (&raw mut cmdline_win).cast(),
    delete_tab_handle: reovim_window_delete_tab_handle,
    diff_clear: reovim_window_diff_clear,
    win_colorcolumn: 1056,  // offsetof(win_T,w_p_cc)
    win_colorcolumns: 4088, // offsetof(win_T,w_p_cc_cols)
    buf_textwidth: 10704,   // offsetof(buf_T,b_p_tw)
    invalid_argument: (&raw const e_invarg).cast(),
    window_option: (&raw mut p_window).cast(),
    initial_snapshot: reovim_window_initial_snapshot,
    grid_pending: 10409, // offsetof(win_T,w_grid_alloc.pending_comp_index_update)
    grid_chars: 10328,   // offsetof(win_T,w_grid_alloc.chars)
    hide_grid: reovim_window_hide_grid,
    equal_always: (&raw const p_ea).cast(),
    split_modifiers: (&raw const cmdmod).wrapping_byte_add(CMOD_SPLIT).cast(),
    split_vertical: 2,          // WSP_VERT
    split_above: 128,           // WSP_ABOVE
    split_top: 8,               // WSP_TOP
    split_bottom: 16,           // WSP_BOT
    split_help: 32,             // WSP_HELP
    split_quickfix: 1024,       // WSP_QUICKFIX
    snapshot_help: 0,           // SNAP_HELP_IDX
    snapshot_quickfix: 2,       // SNAP_QUICKFIX_IDX
    buf_windows: 136,           // offsetof(buf_T,b_nwindows)
    win_llist_ref: 10936,       // offsetof(win_T,w_llist_ref)
    win_prevdir: 800,           // offsetof(win_T,w_prevdir)
    win_alt_fnum: 768,          // offsetof(win_T,w_alt_fnum)
    win_tagstack: 9016,         // offsetof(win_T,w_tagstack)
    win_tagstack_len: 10300,    // offsetof(win_T,w_tagstacklen)
    win_tagstack_index: 10296,  // offsetof(win_T,w_tagstackidx)
    win_changelist_index: 8992, // offsetof(win_T,w_changelistidx)
    tag_name: 0,                // offsetof(taggy_T,tagname)
    tag_user_data: 56,          // offsetof(taggy_T,user_data)
    tag_size: 64,               // sizeof(taggy_T)
    split_newloc: 256,          // WSP_NEWLOC
    copy_loclist: reovim_window_copy_loclist,
    split_lock: reovim_window_split_lock,
    close_lock: reovim_window_close_lock,
    buffer_split_lock: 148, // offsetof(buf_T,b_locked_split)
    command_tabnew: 462,    // CMD_tabnew
    error_none: -1,         // kErrorTypeNone
    frame_new_height: 16,   // offsetof(frame_T,fr_newheight)
    frame_new_width: 8,     // offsetof(frame_T,fr_newwidth)
    equal_direction: (&raw const p_ead).cast(),
    first_buffer: (&raw mut firstbuf).cast(),
    cmdwin_old_win: (&raw mut cmdwin_old_curwin).cast(),
    cmdwin_result: (&raw mut cmdwin_result).cast(),
    buf_listed: 10172, // offsetof(buf_T,b_p_bl)
    win_locked: 120,   // offsetof(win_T,w_locked)
    buffer_changed: reovim_window_buffer_changed,
    set_buffer_ref: reovim_window_set_buffer_ref,
    has_event: reovim_window_has_event,
    event_tabclosedpre: 112, // EVENT_TABCLOSEDPRE
    event_winclosed: 138,    // EVENT_WINCLOSED
    event_winnewpre: 142,    // EVENT_WINNEWPRE
    ctrl_c: 3,               // Ctrl_C
    switchbuf_flags: (&raw const swb_flags).cast(),
    switchbuf_useopen: 1, // kOptSwbFlagUseopen
    switchbuf_usetab: 2,  // kOptSwbFlagUsetab
    tab_modifier: (&raw mut cmdmod).wrapping_byte_add(CMOD_TAB).cast(),
    postponed_tab: (&raw mut postponed_split_tab).cast(),
    event_tabnewentered: 116, // EVENT_TABNEWENTERED
    event_winenter: 139,      // EVENT_WINENTER
    redrawing_disabled: (&raw mut RedrawingDisabled).cast(),
    buffer_locked: 144, // offsetof(buf_T,b_locked)
    command_size: 557,  // CMD_SIZE
    global_dir: (&raw mut globaldir).cast(),
    last_chdir_reason: (&raw mut last_chdir_reason).cast(),
    path_compare: reovim_window_path_compare,
    dirchanged: reovim_window_dirchanged,
    shorten_names: reovim_window_shorten_names,
    cmdwin_buffer: (&raw mut cmdwin_buf).cast(),
    aucmd_items: (&raw mut aucmd_win_vec).wrapping_byte_add(KV_ITEMS).cast(),
    aucmd_count: (&raw const aucmd_win_vec).wrapping_byte_add(KV_SIZE).cast(),
    aucmd_size: 16,  // sizeof(aucmdwin_T)
    aucmd_window: 0, // offsetof(aucmdwin_T,auc_win)
    destroy_aucmd_vec: reovim_window_destroy_aucmd_vec,
    config_size: 480,           // sizeof(WinConfig)
    config_title: 400,          // offsetof(WinConfig,title_chunks)
    config_footer: 440,         // offsetof(WinConfig,footer_chunks)
    config_style: 60,           // offsetof(WinConfig,style)
    config_cmdline_offset: 472, // offsetof(WinConfig,_cmdline_offset)
    text_items: 16,             // offsetof(VirtText,items)
    init_config: reovim_window_init_config,
    win_winvar: 4128,            // offsetof(win_T,w_winvar)
    tab_winvar: 192,             // offsetof(tabpage_T,tp_winvar)
    tab_handle: 0,               // offsetof(tabpage_T,handle)
    tab_diff_invalid: 160,       // offsetof(tabpage_T,tp_diff_invalid)
    grid_mouse: 10379,           // offsetof(win_T,w_grid_alloc.mouse_enabled)
    win_scbind_pos: 4120,        // offsetof(win_T,w_scbind_pos)
    win_config: 10424,           // offsetof(win_T,w_config)
    win_viewport_invalid: 564,   // offsetof(win_T,w_viewport_invalid)
    win_viewport_topline: 568,   // offsetof(win_T,w_viewport_last_topline)
    win_ns_hl: 24,               // offsetof(win_T,w_ns_hl)
    win_scrolloff: 1160,         // offsetof(win_T,w_p_so)
    win_all_scrolloff: 2800,     // offsetof(win_T,w_allbuf_opt.wo_so)
    win_sidescrolloff: 1152,     // offsetof(win_T,w_p_siso)
    win_all_sidescrolloff: 2792, // offsetof(win_T,w_allbuf_opt.wo_siso)
    win_next_match_id: 9008,     // offsetof(win_T,w_next_match_id)
    win_cursorbind: 1136,        // offsetof(win_T,w_p_crb)
    tab_size: 240,               // sizeof(tabpage_T)
    win_size: 10992,             // sizeof(win_T)
    global_alist: (&raw mut global_alist).cast(),
    last_win_id: reovim_window_last_win_id,
    register_window: reovim_window_register_window,
    register_tab: reovim_window_register_tab,
    init_namespace_set: reovim_window_init_namespace_set,
    win_onebuf_options: 808,         // offsetof(win_T,w_onebuf_opt)
    win_allbuf_options: 2448,        // offsetof(win_T,w_allbuf_opt)
    win_multispace: 256,             // offsetof(win_T,w_p_lcs_chars.multispace)
    win_leadmultispace: 264,         // offsetof(win_T,w_p_lcs_chars.leadmultispace)
    win_lines: 624,                  // offsetof(win_T,w_lines)
    win_statuscol_click: 10976,      // offsetof(win_T,w_statuscol_click_defs)
    win_statuscol_click_size: 10984, // offsetof(win_T,w_statuscol_click_defs_size)
    buffer_next: 120,                // offsetof(buf_T,b_next)
    buffer_infos_size: 288,          // offsetof(buf_T,b_wininfo.size)
    buffer_infos_items: 304,         // offsetof(buf_T,b_wininfo.items)
    info_window: 0,                  // offsetof(WinInfo,wi_win)
    minimal_style: 1,                // kWinStyleMinimal
    autocmd_busy: (&raw const autocmd_busy).cast(),
    pending_free_win: (&raw mut au_pending_free_win).cast(),
    unregister_window: reovim_window_unregister_window,
    unlink_alist: reovim_window_unlink_alist,
    destroy_namespace_set: reovim_window_destroy_namespace_set,
    clear_tag_entry: reovim_window_clear_tag_entry,
    free_quickfix: reovim_window_free_quickfix,
    enter_undo: 1,         // 0x01
    enter_new: 4,          // 0x04
    event_winnew: 141,     // EVENT_WINNEW
    event_tabnew: 115,     // EVENT_TABNEW
    win_normal_attr: 92,   // offsetof(win_T,w_hl_attr_normal)
    win_normalnc_attr: 96, // offsetof(win_T,w_hl_attr_normalnc)
    virtual_active: reovim_window_virtual_active,
    confirm: (&raw const p_confirm).cast(),
    write_enabled: (&raw const p_write).cast(),
    command_flags: (&raw const cmdmod).wrapping_byte_add(CMOD_FLAGS).cast(),
    confirm_flag: 128, // CMOD_CONFIRM
    cmdline_row_mut: (&raw mut cmdline_row).cast(),
    message_row: (&raw mut msg_row).cast(),
    full_screen: (&raw const full_screen).cast(),
    clear_command_area: reovim_window_clear_command_area,
    config_width: 16,          // offsetof(WinConfig,width)
    config_height: 12,         // offsetof(WinConfig,height)
    config_focusable: 49,      // offsetof(WinConfig,focusable)
    config_mouse: 50,          // offsetof(WinConfig,mouse)
    win_viewport_botline: 572, // offsetof(win_T,w_viewport_last_botline)
    win_viewport_topfill: 576, // offsetof(win_T,w_viewport_last_topfill)
    win_viewport_skipcol: 580, // offsetof(win_T,w_viewport_last_skipcol)
    win_empty_rows: 612,       // offsetof(win_T,w_empty_rows)
    win_redraw_type: 684,      // offsetof(win_T,w_redr_type)
    send_viewport: reovim_window_send_viewport,
    event_winresized: 143,  // EVENT_WINRESIZED
    event_winscrolled: 144, // EVENT_WINSCROLLED
    try_enter: reovim_api_indirect_reovim_window_try_enter,
    try_leave: reovim_api_indirect_reovim_window_try_leave,
    switch_error: reovim_api_indirect_reovim_window_switch_error,
    tab_closed_pre: 80, // offsetof(tabpage_T,tp_did_tabclosedpre)
    win_diff: 824,      // offsetof(win_T,w_p_diff)
    ruler: (&raw const p_ru).cast(),
    command_close: 79,    // CMD_close
    unload_buffer: 2,     // DOBUF_UNLOAD
    event_tabclosed: 111, // EVENT_TABCLOSED
    help_buffer: reovim_window_help_buffer,
    diff_closeoff: diffopt_closeoff,
    config_row: 24,      // offsetof(WinConfig,row)
    config_col: 32,      // offsetof(WinConfig,col)
    config_window: 0,    // offsetof(WinConfig,window)
    config_bufpos: 4,    // offsetof(WinConfig,bufpos)
    config_anchor: 40,   // offsetof(WinConfig,anchor)
    config_fixed: 469,   // offsetof(WinConfig,fixed)
    config_hide: 470,    // offsetof(WinConfig,hide)
    config_external: 48, // offsetof(WinConfig,external)
    config_relative: 44, // offsetof(WinConfig,relative)
    config_zindex: 56,   // offsetof(WinConfig,zindex)
    grid_comp_row: 64,   // offsetof(ScreenGrid,comp_row)
    grid_comp_col: 68,   // offsetof(ScreenGrid,comp_col)
    grid_comp_index: 80, // offsetof(ScreenGrid,comp_index)
    grid_zindex: 60,     // offsetof(ScreenGrid,zindex)
    grid_valid: 56,      // offsetof(ScreenGrid,valid)
    win_gridview: 10304, // offsetof(win_T,w_grid)
    default_grid: (&raw mut default_grid).cast(),
    relative_laststatus: 5, // kFloatRelativeLaststatus
    relative_tabline: 4,    // kFloatRelativeTabline
    anchor_east: 1,         // kFloatAnchorEast
    anchor_south: 2,        // kFloatAnchorSouth
    messages_zindex: 200,   // kZIndexMessages
    find_api_window: reovim_api_indirect_reovim_window_find_api_window,
    send_position: reovim_window_send_position,
    send_float_position: reovim_window_send_float_position,
    send_external_position: reovim_window_send_external_position,
    empty_option: (&raw mut empty_string_option).cast(),
    win_statusline: 1080, // offsetof(win_T,w_p_stl)
    float_error: reovim_api_indirect_reovim_window_float_error,
    find_window_for_float: reovim_api_indirect_reovim_window_find_for_float,
    split_room: 1,        // WSP_ROOM
    split_below_flag: 64, // WSP_BELOW
    split_noenter: 512,   // WSP_NOENTER
    no_mapping: (&raw mut no_mapping).cast(),
    allow_keys: (&raw mut allow_keys).cast(),
    tag_preview: (&raw mut g_do_tagpreview).cast(),
    preview_height: (&raw const p_pvh).cast(),
    postponed_split: (&raw mut postponed_split).cast(),
    split_horizontal: 4,   // WSP_HOR
    key_down: -25707,      // K_DOWN
    key_up: -30059,        // K_UP
    key_left: -27755,      // K_LEFT
    key_right: -29291,     // K_RIGHT
    key_backspace: -25195, // K_BS
    key_enter: -16715,     // K_KENTER
    grab_filename: grab_file_name,
    langmap_key: reovim_window_langmap_key,
    view_quickfix: reovim_window_view_quickfix,
    screen_handle: 0,            // offsetof(ScreenGrid,handle)
    screen_chars: 8,             // offsetof(ScreenGrid,chars)
    screen_mouse: 59,            // offsetof(ScreenGrid,mouse_enabled)
    win_number: 952,             // offsetof(win_T,w_p_nu)
    win_relativenumber: 956,     // offsetof(win_T,w_p_rnu)
    win_cursorline: 1044,        // offsetof(win_T,w_p_cul)
    win_cursorcolumn: 1040,      // offsetof(win_T,w_p_cuc)
    win_spell: 1036,             // offsetof(win_T,w_p_spell)
    win_list: 948,               // offsetof(win_T,w_p_list)
    win_fill_eob: 348,           // offsetof(win_T,w_p_fcs_chars.eob)
    win_fillchars: 1184,         // offsetof(win_T,w_p_fcs)
    win_highlights: 1168,        // offsetof(win_T,w_p_winhl)
    win_signcolumn: 1144,        // offsetof(win_T,w_p_scl)
    win_statuscolumn: 1072,      // offsetof(win_T,w_p_stc)
    win_highlight_update: 100,   // offsetof(win_T,w_hl_needs_update)
    win_border_redraw: 701,      // offsetof(win_T,w_redr_border)
    win_float_info: 10418,       // offsetof(win_T,w_float_is_info)
    win_wrap: 1108,              // offsetof(win_T,w_p_wrap)
    config_border: 64,           // offsetof(WinConfig,border)
    config_border_hl: 324,       // offsetof(WinConfig,border_hl_ids)
    config_border_chars: 66,     // offsetof(WinConfig,border_chars)
    config_noautocmd: 468,       // offsetof(WinConfig,noautocmd)
    config_border_char_size: 32, // sizeof(((WinConfig *)0)->border_chars[0])
    config_border_hl_size: 32,   // sizeof(((WinConfig *)0)->border_hl_ids)
    relative_cursor: 2,          // kFloatRelativeCursor
    relative_mouse: 3,           // kFloatRelativeMouse
    relative_editor: 0,          // kFloatRelativeEditor
    mouse_row: (&raw const mouse_row).cast(),
    mouse_col: (&raw const mouse_col).cast(),
    mouse_grid: (&raw const mouse_grid).cast(),
    create_preview_buffer: reovim_api_indirect_reovim_window_create_preview_buffer,
    find_preview_buffer: reovim_api_indirect_reovim_window_find_preview_buffer,
    last_buffer: (&raw mut lastbuf).cast(),
    buffer_prev: 128,      // offsetof(buf_T,b_prev)
    buffer_full_name: 160, // offsetof(buf_T,b_ffname)
    buffer_memfile: 16,    // offsetof(buf_T,b_ml.ml_mfp)
    buffer_hidden: 10144,  // offsetof(buf_T,b_p_bh)
    info_diff: 72,         // offsetof(WinInfo,wi_opt.wo_diff)
    info_mark: 8,          // offsetof(WinInfo,wi_mark)
    fmark_position: 0,     // offsetof(fmark_T,mark)
    buffer_free_count: reovim_buffer_free_count,
    lookup_buffer: reovim_buffer_lookup,
    hidden_option: (&raw const p_hid).cast(),
    hide_flag: 32, // CMOD_HIDE
    replace_home: reovim_buffer_replace_home,
    start_of_line: (&raw const p_sol).cast(),
    jump_options: (&raw const jop_flags).cast(),
    jump_view: 2,            // kOptJopFlagView
    buffer_buftype: 10152,   // offsetof(buf_T,b_p_bt)
    info_manual: 1696,       // offsetof(WinInfo,wi_fold_manual)
    info_change: 1728,       // offsetof(WinInfo,wi_changelistidx)
    window_manual: 664,      // offsetof(win_T,w_fold_manual)
    window_foldinvalid: 665, // offsetof(win_T,w_foldinvalid)
    window_folds: 640,       // offsetof(win_T,w_folds)
    window_foldlevel: 872,   // offsetof(win_T,w_p_fdl)
    info_size: 1736,         // sizeof(WinInfo)
    foldlevel_start: (&raw const p_fdls).cast(),
    history_push: reovim_buffer_history_push,
    history_view: reovim_buffer_history_view,
    didset_window_options: reovim_buffer_didset_options,
    event_bufadd: 0,    // EVENT_BUFADD
    event_bufdelete: 2, // EVENT_BUFDELETE
    quickfix_number: qf_stack_get_bufnr,
    fio_flags: get_fio_flags,
    iconv_native: reovim_buffer_iconv_native,
    buffer_flags: 140,         // offsetof(buf_T,b_flags)
    buffer_file_id: 192,       // offsetof(buf_T,file_id)
    buffer_file_id_valid: 184, // offsetof(buf_T,file_id_valid)
    buffer_last_used: 376,     // offsetof(buf_T,b_last_used)
    dummy_buffer_flag: 128,    // BF_DUMMY
    buffer_saving: 272,        // offsetof(buf_T,b_saving)
    buffer_mlflags: 40,        // offsetof(buf_T,b_ml.ml_flags)
    buffer_eof: 10376,         // offsetof(buf_T,b_p_eof)
    buffer_start_eof: 11104,   // offsetof(buf_T,b_start_eof)
    buffer_eol: 10380,         // offsetof(buf_T,b_p_eol)
    buffer_start_eol: 11108,   // offsetof(buf_T,b_start_eol)
    buffer_bom: 10140,         // offsetof(buf_T,b_p_bomb)
    buffer_start_bom: 11132,   // offsetof(buf_T,b_start_bomb)
    updating_screen: (&raw const updating_screen).cast(),
    empty_ml_flag: 1, // ML_EMPTY
    terminal_close_raw: reovim_buffer_terminal_close,
    buffer_binary: 10136,     // offsetof(buf_T,b_p_bin)
    buffer_fixeol: 10384,     // offsetof(buf_T,b_p_fixeol)
    buffer_noeol_line: 11100, // offsetof(buf_T,b_no_eol_lnum)
    auto_chdir_option: (&raw const p_acd).cast(),
    chdir_file: reovim_buffer_chdir_file,
    fix_filename: fix_fname,
    resolve_shortcut: reovim_buffer_resolve_shortcut,
    check_arg_index: reovim_buffer_check_arg_index,
    prep_buffer: reovim_buffer_prep_buffer,
    restore_buffer: reovim_buffer_restore_buffer,
    event_filepre: 5,       // EVENT_BUFFILEPRE
    event_filepost: 4,      // EVENT_BUFFILEPOST
    buffer_vars: 11160,     // offsetof(buf_T,b_vars)
    buffer_tick_value: 216, // offsetof(buf_T,changedtick_di.di_tv)
    buffer_tick_key: 233,   // offsetof(buf_T,changedtick_di.di_key)
    get_buffer_line: reovim_buffer_get_line,
    get_buffer_line_len: reovim_buffer_get_line_len,
    builder_extend: reovim_buffer_builder_extend,
    cleanup_b_p_fenc: 10400,         // offsetof(buf_T,b_p_fenc)
    cleanup_b_p_ff: 10408,           // offsetof(buf_T,b_p_ff)
    cleanup_b_p_bh: 10144,           // offsetof(buf_T,b_p_bh)
    cleanup_b_p_bt: 10152,           // offsetof(buf_T,b_p_bt)
    cleanup_b_p_def: 10456,          // offsetof(buf_T,b_p_def)
    cleanup_b_p_inc: 10464,          // offsetof(buf_T,b_p_inc)
    cleanup_b_p_inex: 10472,         // offsetof(buf_T,b_p_inex)
    cleanup_b_p_inde: 10488,         // offsetof(buf_T,b_p_inde)
    cleanup_b_p_indk: 10504,         // offsetof(buf_T,b_p_indk)
    cleanup_b_p_fp: 10512,           // offsetof(buf_T,b_p_fp)
    cleanup_b_p_fex: 10520,          // offsetof(buf_T,b_p_fex)
    cleanup_b_p_kp: 10536,           // offsetof(buf_T,b_p_kp)
    cleanup_b_p_mps: 10568,          // offsetof(buf_T,b_p_mps)
    cleanup_b_p_fo: 10424,           // offsetof(buf_T,b_p_fo)
    cleanup_b_p_flp: 10432,          // offsetof(buf_T,b_p_flp)
    cleanup_b_p_isk: 10448,          // offsetof(buf_T,b_p_isk)
    cleanup_b_p_vsts: 10752,         // offsetof(buf_T,b_p_vsts)
    cleanup_b_p_vsts_nopaste: 10768, // offsetof(buf_T,b_p_vsts_nopaste)
    cleanup_b_p_vsts_array: 10760,   // offsetof(buf_T,b_p_vsts_array)
    cleanup_b_p_vts: 10776,          // offsetof(buf_T,b_p_vts)
    cleanup_b_p_vts_array: 10784,    // offsetof(buf_T,b_p_vts_array)
    cleanup_b_p_keymap: 10792,       // offsetof(buf_T,b_p_keymap)
    cleanup_b_kmap_ga: 7864,         // offsetof(buf_T,b_kmap_ga)
    cleanup_b_p_com: 10224,          // offsetof(buf_T,b_p_com)
    cleanup_b_p_cms: 10232,          // offsetof(buf_T,b_p_cms)
    cleanup_b_p_nf: 10592,           // offsetof(buf_T,b_p_nf)
    cleanup_b_p_syn: 10688,          // offsetof(buf_T,b_p_syn)
    cleanup_b_s_b_syn_isk: 12424,    // offsetof(buf_T,b_s.b_syn_isk)
    cleanup_b_s_b_p_spc: 12344,      // offsetof(buf_T,b_s.b_p_spc)
    cleanup_b_s_b_p_spf: 12360,      // offsetof(buf_T,b_s.b_p_spf)
    cleanup_b_s_b_cap_prog: 12352,   // offsetof(buf_T,b_s.b_cap_prog)
    cleanup_b_s_b_p_spl: 12368,      // offsetof(buf_T,b_s.b_p_spl)
    cleanup_b_s_b_p_spo: 12376,      // offsetof(buf_T,b_s.b_p_spo)
    cleanup_b_p_sua: 10664,          // offsetof(buf_T,b_p_sua)
    cleanup_b_p_ft: 10416,           // offsetof(buf_T,b_p_ft)
    cleanup_b_p_cink: 10200,         // offsetof(buf_T,b_p_cink)
    cleanup_b_p_cino: 10192,         // offsetof(buf_T,b_p_cino)
    cleanup_b_p_lop: 10552,          // offsetof(buf_T,b_p_lop)
    cleanup_b_p_cinsd: 10216,        // offsetof(buf_T,b_p_cinsd)
    cleanup_b_p_cinw: 10208,         // offsetof(buf_T,b_p_cinw)
    cleanup_b_p_cot: 10240,          // offsetof(buf_T,b_p_cot)
    cleanup_b_p_cpt: 10256,          // offsetof(buf_T,b_p_cpt)
    cleanup_b_p_cfu: 10280,          // offsetof(buf_T,b_p_cfu)
    cleanup_b_cfu_cb: 10288,         // offsetof(buf_T,b_cfu_cb)
    cleanup_b_p_ofu: 10304,          // offsetof(buf_T,b_p_ofu)
    cleanup_b_ofu_cb: 10312,         // offsetof(buf_T,b_ofu_cb)
    cleanup_b_p_tsrfu: 10904,        // offsetof(buf_T,b_p_tsrfu)
    cleanup_b_tsrfu_cb: 10912,       // offsetof(buf_T,b_tsrfu_cb)
    cleanup_b_p_cpt_cb: 10264,       // offsetof(buf_T,b_p_cpt_cb)
    cleanup_b_p_cpt_count: 10272,    // offsetof(buf_T,b_p_cpt_count)
    cleanup_b_p_gefm: 10800,         // offsetof(buf_T,b_p_gefm)
    cleanup_b_p_gp: 10808,           // offsetof(buf_T,b_p_gp)
    cleanup_b_p_mp: 10816,           // offsetof(buf_T,b_p_mp)
    cleanup_b_p_efm: 10824,          // offsetof(buf_T,b_p_efm)
    cleanup_b_p_ep: 10832,           // offsetof(buf_T,b_p_ep)
    cleanup_b_p_path: 10840,         // offsetof(buf_T,b_p_path)
    cleanup_b_p_tags: 10856,         // offsetof(buf_T,b_p_tags)
    cleanup_b_p_tc: 10864,           // offsetof(buf_T,b_p_tc)
    cleanup_b_p_tfu: 10328,          // offsetof(buf_T,b_p_tfu)
    cleanup_b_tfu_cb: 10336,         // offsetof(buf_T,b_tfu_cb)
    cleanup_b_p_ffu: 10352,          // offsetof(buf_T,b_p_ffu)
    cleanup_b_ffu_cb: 10360,         // offsetof(buf_T,b_ffu_cb)
    cleanup_b_p_dict: 10880,         // offsetof(buf_T,b_p_dict)
    cleanup_b_p_dia: 10888,          // offsetof(buf_T,b_p_dia)
    cleanup_b_p_tsr: 10896,          // offsetof(buf_T,b_p_tsr)
    cleanup_b_p_qe: 10608,           // offsetof(buf_T,b_p_qe)
    cleanup_b_p_ac: 10104,           // offsetof(buf_T,b_p_ac)
    cleanup_b_p_ar: 10848,           // offsetof(buf_T,b_p_ar)
    cleanup_b_p_fs: 10532,           // offsetof(buf_T,b_p_fs)
    cleanup_b_p_ul: 10928,           // offsetof(buf_T,b_p_ul)
    cleanup_b_p_lw: 10944,           // offsetof(buf_T,b_p_lw)
    cleanup_b_p_bkc: 10120,          // offsetof(buf_T,b_p_bkc)
    cleanup_b_p_menc: 10560,         // offsetof(buf_T,b_p_menc)
    no_local_undo: -123456,          // NO_LOCAL_UNDOLEVEL
    buffer_languages: 12056,         // offsetof(buf_T,b_s.b_langp)
    buffer_user_commands: 7680,      // offsetof(buf_T,b_ucmds)
    buffer_start_encoding: 11120,    // offsetof(buf_T,b_start_fenc)
    buffer_channel: 10176,           // offsetof(buf_T,b_p_channel)
    wipe_action: 4,                  // DOBUF_WIPE
    buffer_modeline: 10576,          // offsetof(buf_T,b_p_ml)
    modeline_lines: (&raw const p_mls).cast(),
    readonly_mode: (&raw const readonlymode).cast(),
    read_buffer_file: reovim_buffer_read_file,
    text_host: (&raw const reovim_text_host).cast(),
    modeline_secure: (&raw mut secure).cast(),
    modeline_context: (&raw mut current_sctx).cast(),
    context_id: 0,         // offsetof(sctx_T,sc_sid)
    context_sequence: 4,   // offsetof(sctx_T,sc_seq)
    context_line: 8,       // offsetof(sctx_T,sc_lnum)
    modeline_sid: -1,      // SID_MODELINE
    modeline_set_flags: 6, // OPT_MODELINE|OPT_LOCAL
    node_other: 2,         // NODE_OTHER
    node_writable: 1,      // NODE_WRITABLE
    read_mtime: 344,       // offsetof(buf_T,b_mtime_read)
    read_mtime_ns: 352,    // offsetof(buf_T,b_mtime_read_ns)
    message_scroll: (&raw mut msg_scroll).cast(),
    message_silent: (&raw mut msg_silent).cast(),
    file_time_differs: reovim_buffer_time_differs,
    io_buffer: (&raw mut IObuff).cast(),
    modify_filename: modname,
    match_program: 0,       // offsetof(regmatch_T,regprog)
    match_ignore_case: 172, // offsetof(regmatch_T,rm_ic)
    file_ignore_case: (&raw const p_fic).cast(),
    file_pattern: reovim_buffer_file_pattern,
    getfile_alt: 2,       // GETF_ALT
    getfile_switch: 4,    // GETF_SWITCH
    getfile_setmark: 1,   // GETF_SETMARK
    switchbuf_split: 4,   // kOptSwbFlagSplit
    switchbuf_vsplit: 16, // kOptSwbFlagVsplit
    switchbuf_newtab: 8,  // kOptSwbFlagNewtab
    apply_buffer_event: reovim_buffer_apply_event,
    event_bufunload: 15,            // EVENT_BUFUNLOAD
    event_bufwipeout: 18,           // EVENT_BUFWIPEOUT
    read_error_flag: 64,            // BF_READERR
    buffer_additional: 12488,       // offsetof(buf_T,additional_data)
    buffer_prompt_text: 11176,      // offsetof(buf_T,b_prompt_text)
    buffer_prompt_callback: 11184,  // offsetof(buf_T,b_prompt_callback)
    buffer_prompt_interrupt: 11200, // offsetof(buf_T,b_prompt_interrupt)
    buffer_last_cursor: 1464,       // offsetof(buf_T,b_last_cursor)
    buffer_last_insert: 1504,       // offsetof(buf_T,b_last_insert)
    buffer_last_change: 1544,       // offsetof(buf_T,b_last_change)
    buffer_prompt_start: 11224,     // offsetof(buf_T,b_prompt_start)
    buffer_named_marks: 384,        // offsetof(buf_T,b_namedm)
    buffer_change_marks: 1584,      // offsetof(buf_T,b_changelist)
    buffer_change_count: 5584,      // offsetof(buf_T,b_changelistlen)
    buffer_infos_capacity: 296,     // offsetof(buf_T,b_wininfo.capacity)
    fmark_size: 40,                 // sizeof(fmark_T)
    fmark_additional: 32,           // offsetof(fmark_T,additional_data)
    named_marks_count: 26,          // NMARKS
    change_marks_bytes: 4000,       // sizeof(((buf_T *)0)->b_changelist)
    pending_free_buffer: (&raw mut au_pending_free_buf).cast(),
    dict_keep_threshold: 1073741823, // DO_NOT_FREE_CNT
    unregister_buffer: reovim_buffer_unregister,
    remove_local_autocommands: reovim_buffer_remove_local_autocommands,
    keep_alt_flag: 256, // CMOD_KEEPALT
    need_fileinfo: (&raw mut need_fileinfo).cast(),
    argument_count: 0,     // offsetof(alist_T,al_ga.ga_len)
    argument_invalid: 788, // offsetof(win_T,w_arg_idx_invalid)
    fix_filename_case: reovim_buffer_fix_filename_case,
    buffer_help: 11170,          // offsetof(buf_T,b_help)
    buffer_filetype: 10416,      // offsetof(buf_T,b_p_ft)
    buffer_did_filetype: 7742,   // offsetof(buf_T,b_did_filetype)
    buffer_keymap_state: 7856,   // offsetof(buf_T,b_kmap_state)
    window_topline_was_set: 368, // offsetof(win_T,w_topline_was_set)
    syntax_spell_language: 1104, // offsetof(synblock_T,b_p_spl)
    may_end_visual: reovim_buffer_may_end_visual,
    check_buffer_timestamp: reovim_buffer_check_timestamp,
    event_bufwinenter: 16, // EVENT_BUFWINENTER
    keymap_init: reovim_buffer_keymap_init,
    parse_spell_language: reovim_buffer_parse_spell_language,
    current_time: reovim_buffer_current_time,
    keymap_init_flag: 1, // KEYMAP_INIT
    visual_reselect: (&raw mut VIsual_reselect).cast(),
    delete_buffer_action: 3, // DOBUF_DEL
    goto_buffer_action: 0,   // DOBUF_GOTO
    swap_action: (&raw mut swap_exists_action).cast(),
    swap_did_quit: (&raw mut swap_exists_did_quit).cast(),
    swap_none: 0,    // SEA_NONE
    swap_quit: 2,    // SEA_QUIT
    swap_recover: 3, // SEA_RECOVER
    swap_dialog: 1,  // SEA_DIALOG
    recover_buffer: reovim_buffer_recover,
    message_puts: msg_puts,
    current_listed_flags: 3, // BLN_CURBUF|BLN_LISTED
    ex_command_id: 64,       // offsetof(exarg_T,cmdidx)
    ex_command_name: 40,     // offsetof(exarg_T,cmd)
    ex_command_force: 76,    // offsetof(exarg_T,forceit)
    skip_help_commands: (&raw const SKIP_HELP_COMMANDS).cast(),
    split_buffer_action: 1,  // DOBUF_SPLIT
    force_buffer_flag: 1,    // DOBUF_FORCEIT
    skip_help_flag: 4,       // DOBUF_SKIPHELP
    dummy_creation_flags: 4, // BLN_DUMMY
    prepare_read_arguments: reovim_buffer_prepare_read_arguments,
    open_memline: reovim_buffer_open_memline,
    buffer_interrupt: (&raw const got_int).cast(),
    buffer_report: (&raw const p_report).cast(),
    buffer_current_start: 0,       // DOBUF_CURRENT
    buffer_first_start: 1,         // DOBUF_FIRST
    buffer_forward: 1,             // FORWARD
    unload_buffer_action: 2,       // DOBUF_UNLOAD
    buffer_readonly: 10616,        // offsetof(buf_T,b_p_ro)
    buffer_modified_set: 7741,     // offsetof(buf_T,b_modified_was_set)
    buffer_last_tick: 248,         // offsetof(buf_T,b_last_changedtick)
    buffer_last_insert_tick: 256,  // offsetof(buf_T,b_last_changedtick_i)
    buffer_last_popup_tick: 264,   // offsetof(buf_T,b_last_changedtick_pum)
    memfile_dirty: 172,            // offsetof(memfile_T,mf_dirty)
    buffer_neverloaded_flag: 4,    // BF_NEVERLOADED
    buffer_check_readonly_flag: 2, // BF_CHECK_RO
    memfile_dirty_yes: 1,          // MF_DIRTY_YES
    memfile_dirty_nosync: 2,       // MF_DIRTY_YES_NOSYNC
    buffer_valid_topline: 128,     // VALID_TOPLINE
    buffer_read_nofile: 256,       // READ_NOFILE
    buffer_read_new: 1,            // READ_NEW
    buffer_read_fifo: 64,          // READ_FIFO
    buffer_read_stdin: 4,          // READ_STDIN
    buffer_read_nowinenter: 128,   // READ_NOWINENTER
    buffer_cpoptions: (&raw mut p_cpo).cast(),
    buffer_allocation_error: reovim_buffer_allocation_error,
    buffer_local_help: get_local_additions,
    no_wait_return: (&raw mut no_wait_return).cast(),
    lock_marks_flag: 2048,                   // CMOD_LOCKMARKS
    buffer_new_flag: 16,                     // BF_NEW
    buffer_write_mask: 88,                   // BF_WRITE_MASK
    buffer_operation_start: 7704,            // offsetof(buf_T,b_op_start)
    buffer_operation_end: 7728,              // offsetof(buf_T,b_op_end)
    buffer_changed_flag: 208,                // offsetof(buf_T,b_changed)
    event_fileappendcmd: 48,                 // EVENT_FILEAPPENDCMD
    event_fileappendpre: 50,                 // EVENT_FILEAPPENDPRE
    event_filterwritepre: 65,                // EVENT_FILTERWRITEPRE
    event_bufwritecmd: 20,                   // EVENT_BUFWRITECMD
    event_bufwritepre: 22,                   // EVENT_BUFWRITEPRE
    event_filewritecmd: 59,                  // EVENT_FILEWRITECMD
    event_filewritepre: 61,                  // EVENT_FILEWRITEPRE
    event_fileappendpost: 49,                // EVENT_FILEAPPENDPOST
    event_filterwritepost: 64,               // EVENT_FILTERWRITEPOST
    event_bufwritepost: 21,                  // EVENT_BUFWRITEPOST
    event_filewritepost: 60,                 // EVENT_FILEWRITEPOST
    buffer_scope_variable: 11136,            // offsetof(buf_T,b_bufvar)
    buffer_options_initialized: 7888,        // offsetof(buf_T,b_p_initialized)
    buffer_undo_synced: 7780,                // offsetof(buf_T,b_u_synced)
    buffer_keywords: 11264,                  // offsetof(buf_T,b_s.b_keywtab)
    buffer_keywords_ignore_case: 11560,      // offsetof(buf_T,b_s.b_keywtab_ic)
    buffer_prompt_append: 11216,             // offsetof(buf_T,b_prompt_append_new_line)
    buffer_update_channels_items: 12672,     // offsetof(buf_T,update_channels.items)
    buffer_update_channels_size: 12656,      // offsetof(buf_T,update_channels.size)
    buffer_update_channels_capacity: 12664,  // offsetof(buf_T,update_channels.capacity)
    buffer_update_callbacks_items: 12696,    // offsetof(buf_T,update_callbacks.items)
    buffer_update_callbacks_size: 12680,     // offsetof(buf_T,update_callbacks.size)
    buffer_update_callbacks_capacity: 12688, // offsetof(buf_T,update_callbacks.capacity)
    buffer_object_size: 12752,               // sizeof(buf_T)
    new_buffer_flag: 8,                      // BLN_NEW
    dummy_buffer_creation_flag: 4,           // BLN_DUMMY
    current_buffer_creation_flag: 1,         // BLN_CURBUF
    listed_buffer_creation_flag: 2,          // BLN_LISTED
    no_options_creation_flag: 16,            // BLN_NOOPT
    no_window_creation_flag: 128,            // BLN_NOCURWIN
    copy_options_enter_flag: 1,              // BCO_ENTER
    copy_options_always_flag: 2,             // BCO_ALWAYS
    event_bufnew: 9,                         // EVENT_BUFNEW
    buffer_next_number: reovim_buffer_next_number,
    register_buffer: reovim_buffer_register,
    callback_none_kind: 0, // kCallbackNone
    event_bufwinleave: 17, // EVENT_BUFWINLEAVE
    event_bufhidden: 6,    // EVENT_BUFHIDDEN
    buffer_check_current: reovim_buffer_check_current,
    diff_hiddenoff: diffopt_hiddenoff,
    marks_host: (&raw const reovim_mark_host).cast(),
    title_enabled: (&raw const p_title).cast(),
    icon_enabled: (&raw const p_icon).cast(),
    title_length: (&raw const p_titlelen).cast(),
    title_format: (&raw mut p_titlestring).cast(),
    icon_format: (&raw mut p_iconstring).cast(),
    statusline_syntax: (&raw const stl_syntax).cast(),
    statusline_in_title: 2, // STL_IN_TITLE
    statusline_in_icon: 1,  // STL_IN_ICON
    need_title: (&raw mut need_maketitle).cast(),
    last_title_value: reovim_buffer_last_title_value,
    ex_address_count: 80,      // offsetof(exarg_T,addr_count)
    ex_last_line: 88,          // offsetof(exarg_T,line2)
    unhide_command: 496,       // CMD_unhide
    split_unhide_command: 438, // CMD_sunhide
    buffer_no_enter: (&raw mut autocmd_no_enter).cast(),
    buffer_no_leave: (&raw mut autocmd_no_leave).cast(),
    jump_clean_flag: 4, // kOptJopFlagClean
    buffer_autowrite: reovim_buffer_autowrite,
    buffer_notedited_flag: 8,   // BF_NOTEDITED
    window_virtual_column: 596, // offsetof(win_T,w_virtcol)
    message_wait_return: (&raw const need_wait_return).cast(),
    start_message: msg_start,
    ex_argument: 0,           // offsetof(exarg_T,arg)
    buffer_modifiable: 10584, // offsetof(buf_T,b_p_ma)
    list_name_buffer: (&raw mut NameBuff).cast(),
    list_name_capacity: 4096, // MAXPATHL
    message_column: (&raw const msg_col).cast(),
    messages_ui: reovim_buffer_messages_ui,
    terminal_running: reovim_buffer_terminal_running,
    list_format_time: reovim_buffer_list_format_time,
    buffer_last_start: 2,     // DOBUF_LAST
    buffer_modified_start: 3, // DOBUF_MOD
    autocommand_new_buffer: (&raw mut au_new_curbuf).cast(),
    extended_mark_size: 48,       // sizeof(xfmark_T)
    extended_mark_number: 12,     // offsetof(xfmark_T,fmark.fnum)
    completion_diff_filter: 8192, // BUF_DIFF_FILTER
    completion_home_replace: 2,   // WILD_HOME_REPLACE
    completion_last_used: 4096,   // WILD_BUFLASTUSED
    completion_ignore_case: (&raw const p_wic).cast(),
    completion_fuzzy_none: -2147483648, // FUZZY_SCORE_NONE
    backupcopy_yes: 1,                  // kOptBkcFlagYes
    backupcopy_auto: 2,                 // kOptBkcFlagAuto
    backupcopy_break_symlink: 8,        // kOptBkcFlagBreaksymlink
    backupcopy_break_hardlink: 16,      // kOptBkcFlagBreakhardlink
    backup_extension: (&raw mut p_bex).cast(),
    backup_directories: (&raw mut p_bdir).cast(),
    keep_backup: (&raw const p_bk).cast(),
    rename_file: vim_rename,
    has_file_xattr: HAS_FILE_XATTR,
    backup_probe_open_flags: BACKUP_PROBE_OPEN_FLAGS,
    file_info_uid: 24,                // offsetof(FileInfo,stat.st_uid)
    file_info_gid: 32,                // offsetof(FileInfo,stat.st_gid)
    file_info_mode: 8,                // offsetof(FileInfo,stat.st_mode)
    file_info_access_seconds: 96,     // offsetof(FileInfo,stat.st_atim.tv_sec)
    file_info_modified_seconds: 112,  // offsetof(FileInfo,stat.st_mtim.tv_sec)
    write_ex_force_encoding: 148,     // offsetof(exarg_T,force_enc)
    write_ex_force_binary: 132,       // offsetof(exarg_T,force_bin)
    buffer_undofile: 10936,           // offsetof(buf_T,b_p_udf)
    buffer_modified_seconds: 328,     // offsetof(buf_T,b_mtime)
    buffer_modified_nanoseconds: 336, // offsetof(buf_T,b_mtime_ns)
    write_buffer_size: 8192,          // WRITEBUFSIZE
    write_force_binary: 1,            // FORCE_BIN
    write_iconv_multiplier: 8,        // ICONV_MULT
    write_eol_unix: 0,                // EOL_UNIX
    write_eol_dos: 1,                 // EOL_DOS
    write_eol_mac: 2,                 // EOL_MAC
    write_open_base: 1,               // O_WRONLY
    write_open_append: O_APPEND,
    write_open_create: O_CREAT,
    write_open_truncate: O_TRUNC,
    write_patch_open_flags: PATCH_OPEN_FLAGS,
    write_sync_unsupported: UV_ENOTSUP,
    ex_no_reprint: (&raw mut ex_no_reprint).cast(),
    write_backup_enabled: (&raw const p_wb).cast(),
    write_patch_mode: (&raw mut p_pm).cast(),
    write_backup_skip: (&raw mut p_bsk).cast(),
    write_charconvert: (&raw mut p_ccv).cast(),
    write_fsync_enabled: (&raw const p_fs).cast(),
    shortmess_overwrite_flag: 111,    // SHM_OVER
    shortmess_write_flag: 87,         // SHM_WRITE
    shortmess_abbreviation_flag: 119, // SHM_WRI
    write_set_filename: set_rw_fname,
    write_busy_message: reovim_write_busy_message,
    write_need_conversion: reovim_write_need_conversion,
    write_temporary_name: vim_tempname,
    write_iconv_close: reovim_write_iconv_close,
    write_quoted_name: reovim_write_quoted_name,
    write_message_file_format: msg_add_fileformat,
    write_message_counts: reovim_write_message_counts,
    write_store_file_info: reovim_write_store_file_info,
});
