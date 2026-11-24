//! Retired `eval/window.c` (REOVIM_RUST_CORE): the `reovim_window_host` table, the 74 static
//! C callbacks it named (ported below in source order), and the 42 window builtins and helpers
//! the file exported, which now call the Rust kernels directly with this host.
#![allow(non_upper_case_globals, non_snake_case, clippy::missing_safety_doc)]

use super::{List, SwitchWin, Value, WindowHost};
use crate::decoration::ApiString;
#[cfg(any(target_os = "linux", target_os = "android"))]
use crate::ffi::libc_ext::__errno_location;
#[cfg(any(target_os = "macos", target_os = "ios", target_os = "freebsd"))]
use crate::ffi::libc_ext::__error;
use crate::ffi::libc_ext::{iconv, iconv_close, time};
use crate::maps::{Map, Set, reovim_set_destroy};
use crate::quickfix::retired::{copy_loclist_stack, qf_free_all};
use crate::storage::buffer_retired::{reovim_buffer_free_count, reovim_buffer_last_title_value};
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
pub(crate) const CMOD_FLAGS: usize = 0;
const CMOD_SPLIT: usize = 4;
const CMOD_TAB: usize = 8;
/// `kvec_t` member offsets (`size`, `capacity`, `items`), used for `aucmd_win_vec`,
/// `StringBuilder` and `buf_T.b_wininfo`.
pub(crate) const KV_SIZE: usize = 0;
const KV_CAPACITY: usize = 8;
pub(crate) const KV_ITEMS: usize = 16;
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
pub(crate) const HAS_FILE_XATTR: bool = cfg!(target_os = "linux");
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
pub(crate) use open_flags::{O_APPEND, O_CREAT, O_EXCL, O_NOFOLLOW, O_TRUNC, UV_ENOTSUP};
/// `O_WRONLY`.
const O_WRONLY: i32 = 1;
/// `O_CREAT|O_WRONLY|O_EXCL|O_NOFOLLOW` and `O_CREAT|O_EXCL|O_NOFOLLOW`.
pub(crate) const BACKUP_PROBE_OPEN_FLAGS: i32 = O_CREAT | O_WRONLY | O_EXCL | O_NOFOLLOW;
pub(crate) const PATCH_OPEN_FLAGS: i32 = O_CREAT | O_EXCL | O_NOFOLLOW;

/// `reovim_buffer_skip_help_commands`: `CMD_bnext, CMD_sbnext, CMD_bNext, CMD_bprevious,
/// CMD_sbNext, CMD_sbprevious`.
pub(crate) static SKIP_HELP_COMMANDS: [i32; 6] = [30, 394, 21, 32, 389, 395];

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
pub(crate) unsafe extern "C" fn reovim_window_event_ignored(p: *mut c_void, resize: bool) -> bool {
    unsafe {
        let event = if resize {
            super::EVENT_WINRESIZED
        } else {
            super::EVENT_WINSCROLLED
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
pub(crate) unsafe extern "C" fn reovim_window_viewport_margins(p: *mut c_void) {
    unsafe {
        if ui_has(UI_MULTIGRID) {
            let h = host();
            let adj = at::<i32>(p, h.win_border_adj);
            ui_call_win_viewport_margins(
                i64::from(*at::<i32>(p, super::GRID_HANDLE)),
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
pub(crate) unsafe extern "C" fn reovim_window_diff_clear(t: *mut c_void) {
    unsafe { diff_clear(t) }
}
pub(crate) unsafe extern "C" fn reovim_window_hide_grid(grid: i32) {
    unsafe { ui_call_win_hide(i64::from(grid)) }
}
pub(crate) unsafe extern "C" fn reovim_window_copy_loclist(old: *mut c_void, new: *mut c_void) {
    unsafe { copy_loclist_stack(old, new) }
}
unsafe extern "C" fn reovim_window_buffer_changed(b: *mut c_void) -> bool {
    unsafe { bufIsChanged(b) }
}
pub(crate) unsafe extern "C" fn reovim_window_set_buffer_ref(r: *mut c_void, b: *mut c_void) {
    unsafe { set_bufref(r, b) }
}
unsafe extern "C" fn reovim_window_has_event(event: i32) -> bool {
    unsafe { has_event(event) }
}
pub(crate) unsafe extern "C" fn reovim_window_path_compare(a: *const u8, b: *const u8) -> i32 {
    unsafe { pathcmp(a, b, -1) }
}
pub(crate) unsafe extern "C" fn reovim_window_dirchanged(dir: *mut u8, scope: i32, pre: bool) {
    let scope = match scope {
        0 => CD_SCOPE_WINDOW,
        1 => CD_SCOPE_TABPAGE,
        _ => CD_SCOPE_GLOBAL,
    };
    unsafe { do_autocmd_dirchanged(dir, scope, CD_CAUSE_WINDOW, pre) }
}
pub(crate) unsafe extern "C" fn reovim_window_shorten_names() {
    unsafe { shorten_fnames(1) }
}
pub(crate) unsafe extern "C" fn reovim_window_destroy_aucmd_vec() {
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
pub(crate) unsafe extern "C" fn reovim_window_init_namespace_set(p: *mut c_void) {
    unsafe { at::<Set>(p, W_NS_SET).write_bytes(0, 1) }
}
pub(crate) unsafe extern "C" fn reovim_window_unlink_alist(a: *mut c_void) {
    unsafe { alist_unlink(a) }
}
pub(crate) unsafe extern "C" fn reovim_window_destroy_namespace_set(p: *mut c_void) {
    unsafe { reovim_set_destroy(at::<Set>(p, W_NS_SET), &raw const reovim_array_host) }
}
pub(crate) unsafe extern "C" fn reovim_window_clear_tag_entry(p: *mut c_void) {
    unsafe { tagstack_clear_entry(p) }
}
pub(crate) unsafe extern "C" fn reovim_window_free_quickfix(p: *mut c_void) {
    unsafe { qf_free_all(p) }
}
unsafe extern "C" fn reovim_window_virtual_active(w: *mut c_void) -> bool {
    unsafe { virtual_active(w) }
}
pub(crate) unsafe extern "C" fn reovim_window_clear_command_area() {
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
pub(crate) unsafe extern "C" fn reovim_window_send_viewport(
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
pub(crate) unsafe extern "C" fn reovim_window_help_buffer(b: *mut c_void) -> bool {
    unsafe { bt_help(b) }
}
pub(crate) unsafe extern "C" fn reovim_window_send_position(p: *mut c_void) {
    unsafe {
        let h = host();
        ui_call_win_pos(
            i64::from(*at::<i32>(p, super::GRID_HANDLE)),
            *at::<i32>(p, h.win_handle),
            i64::from(*at::<i32>(p, h.win_row)),
            i64::from(*at::<i32>(p, h.win_col)),
            i64::from(*at::<i32>(p, h.win_width)),
            i64::from(*at::<i32>(p, h.win_height)),
        );
    }
}
pub(crate) unsafe extern "C" fn reovim_window_send_float_position(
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
            i64::from(*at::<i32>(p, super::GRID_HANDLE)),
            *at::<i32>(p, h.win_handle),
            anchor,
            i64::from(*at::<i32>(g, super::SCREEN_HANDLE)),
            row,
            col,
            *at::<bool>(config, h.config_mouse),
            i64::from(*at::<i32>(grid, super::GRID_ZINDEX)),
            i64::from(*at::<usize>(grid, super::GRID_COMP_INDEX) as i32),
            i64::from(*at::<i32>(p, h.win_row)),
            i64::from(*at::<i32>(p, h.win_col)),
        );
    }
}
pub(crate) unsafe extern "C" fn reovim_window_send_external_position(grid: i32, win: i32) {
    unsafe { ui_call_win_external_pos(i64::from(grid), win) }
}
pub(crate) unsafe extern "C" fn reovim_window_langmap_key(mut key: i32) -> i32 {
    unsafe {
        // LANGMAP_ADJUST(key, true)
        if **(&raw const p_langmap).cast::<*mut u8>() != 0
            && (*(&raw const p_lrm).cast::<i32>() != 0
                || if *(&raw const vgetc_busy).cast::<i32>() != 0 {
                    typebuf_maplen() == 0
                } else {
                    *(&raw const KeyTyped).cast::<bool>()
                })
            && *(&raw const KeyStuffed).cast::<i32>() == 0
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
pub(crate) unsafe extern "C" fn reovim_window_view_quickfix() {
    unsafe { qf_view_result(true) }
}
pub(crate) unsafe extern "C" fn reovim_buffer_lookup(number: i32) -> *mut c_void {
    unsafe { crate::maps::pmap_get_int((&raw mut buffer_handles).cast(), number) }
}
pub(crate) unsafe extern "C" fn reovim_buffer_replace_home(
    b: *mut c_void,
    name: *mut u8,
) -> *mut u8 {
    unsafe { home_replace_save(b, name) }
}
pub(crate) unsafe extern "C" fn reovim_buffer_history_push(b: *mut c_void) {
    unsafe {
        // kv_pushp(buf->b_wininfo); the new slot is left for the caller.
        let h = host();
        let size = at::<usize>(b, h.buffer_infos_size);
        let capacity = at::<usize>(b, super::BUFFER_INFOS_CAPACITY);
        let items = at::<*mut c_void>(b, h.buffer_infos_items);
        if *size == *capacity {
            *capacity = if *capacity != 0 { *capacity << 1 } else { 8 };
            *items = xrealloc(*items, size_of::<*mut c_void>() * *capacity);
        }
        *size += 1;
    }
}
pub(crate) unsafe extern "C" fn reovim_buffer_history_view(i: *mut c_void, w: *mut c_void) {
    unsafe {
        let mark: *mut c_void = at(i, super::INFO_MARK);
        *at::<MarkView>(mark, FMARK_VIEW) = mark_view_make(w, *mark.cast::<Pos>());
    }
}
unsafe extern "C" fn reovim_buffer_didset_options(w: *mut c_void, valid: bool) {
    unsafe { didset_window_options(w, valid) }
}
pub(crate) unsafe extern "C" fn reovim_buffer_iconv_native(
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
pub(crate) unsafe extern "C" fn reovim_buffer_terminal_close(terminal: *mut *mut c_void) {
    unsafe { terminal_close(terminal, -1) }
}
pub(crate) unsafe extern "C" fn reovim_buffer_chdir_file(name: *mut u8) -> i32 {
    unsafe { vim_chdirfile(name, CD_CAUSE_AUTO) }
}
pub(crate) unsafe extern "C" fn reovim_buffer_resolve_shortcut(name: *mut u8) -> *mut u8 {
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
pub(crate) unsafe extern "C" fn reovim_buffer_check_arg_index(window: *mut c_void) {
    unsafe { check_arg_idx(window) }
}
unsafe extern "C" fn reovim_buffer_prep_buffer(context: *mut c_void, buffer: *mut c_void) {
    unsafe { aucmd_prepbuf(context, buffer) }
}
unsafe extern "C" fn reovim_buffer_restore_buffer(context: *mut c_void) {
    unsafe { aucmd_restbuf(context) }
}
pub(crate) unsafe extern "C" fn reovim_buffer_get_line(buffer: *mut c_void, line: i32) -> *mut u8 {
    unsafe { ml_get_buf(buffer, line) }
}
pub(crate) unsafe extern "C" fn reovim_buffer_get_line_len(buffer: *mut c_void, line: i32) -> i32 {
    unsafe { ml_get_buf_len(buffer, line) }
}
pub(crate) unsafe extern "C" fn reovim_buffer_builder_extend(
    builder: *mut c_void,
    count: usize,
) -> *mut u8 {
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
pub(crate) unsafe extern "C" fn reovim_buffer_read_file(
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
pub(crate) unsafe extern "C" fn reovim_buffer_time_differs(
    info: *mut c_void,
    seconds: i64,
    ns: i64,
) -> bool {
    unsafe { time_differs(info, seconds, ns) }
}
pub(crate) unsafe extern "C" fn reovim_buffer_file_pattern(
    pattern: *const u8,
    end: *const u8,
) -> *mut u8 {
    unsafe { file_pat_to_reg_pat(pattern, end, ptr::null_mut(), 0) }
}
unsafe extern "C" fn reovim_buffer_apply_event(
    event: i32,
    name: *mut u8,
    buffer: *mut c_void,
) -> bool {
    unsafe { apply_autocmds(event, name, name, false, buffer) }
}
pub(crate) unsafe extern "C" fn reovim_buffer_unregister(number: i32) {
    unsafe {
        map_del_int_ptr_t((&raw mut buffer_handles).cast(), number, ptr::null_mut());
    }
}
pub(crate) unsafe extern "C" fn reovim_buffer_remove_local_autocommands(buffer: *mut c_void) {
    unsafe { aubuflocal_remove(buffer) }
}
pub(crate) unsafe extern "C" fn reovim_buffer_fix_filename_case(name: *mut u8) {
    if CASE_INSENSITIVE_FILENAME {
        unsafe { path_fix_case(name) }
    }
}
pub(crate) unsafe extern "C" fn reovim_buffer_may_end_visual() -> bool {
    #[cfg(feature = "exitfree")]
    unsafe {
        !entered_free_all_mem
    }
    #[cfg(not(feature = "exitfree"))]
    true
}
pub(crate) unsafe extern "C" fn reovim_buffer_check_timestamp(buffer: *mut c_void) {
    unsafe {
        buf_check_timestamp(buffer);
    }
}
pub(crate) unsafe extern "C" fn reovim_buffer_keymap_init() {
    unsafe {
        keymap_init();
    }
}
pub(crate) unsafe extern "C" fn reovim_buffer_parse_spell_language(window: *mut c_void) {
    unsafe {
        parse_spelllang(window);
    }
}
unsafe extern "C" fn reovim_buffer_current_time() -> i64 {
    unsafe { time(ptr::null_mut()) }
}
pub(crate) unsafe extern "C" fn reovim_buffer_recover() {
    unsafe { ml_recover(false) }
}
pub(crate) unsafe extern "C" fn reovim_buffer_prepare_read_arguments(
    args: *mut c_void,
    buffer: *mut c_void,
) {
    unsafe { prep_exarg(args, buffer) }
}
pub(crate) unsafe extern "C" fn reovim_buffer_open_memline(buffer: *mut c_void) -> i32 {
    unsafe { ml_open(buffer) }
}
pub(crate) unsafe extern "C" fn reovim_buffer_allocation_error(fatal: bool) {
    unsafe {
        if fatal {
            emsg(reovim_text_gettext(
                c"E82: Cannot allocate any buffer, exiting..."
                    .as_ptr()
                    .cast(),
            ));
            *(&raw mut v_dying).cast::<i32>() = 2;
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
pub(crate) unsafe extern "C" fn reovim_buffer_autowrite(buffer: *mut c_void) -> i32 {
    unsafe { autowrite(buffer, false) }
}
pub(crate) unsafe extern "C" fn reovim_buffer_messages_ui() -> bool {
    unsafe { ui_has(UI_MESSAGES) }
}
unsafe extern "C" fn reovim_buffer_terminal_running(terminal: *mut c_void) -> bool {
    unsafe { terminal_running(terminal) }
}
pub(crate) unsafe extern "C" fn reovim_buffer_list_format_time(
    text: *mut u8,
    size: usize,
    used: i64,
) {
    unsafe { undo_fmt_time(text, size, used) }
}
pub(crate) unsafe extern "C" fn reovim_write_busy_message(buffer: *mut c_void, name: *mut u8) {
    unsafe { filemess(buffer, name, c"".as_ptr().cast_mut().cast()) }
}
pub(crate) unsafe extern "C" fn reovim_write_need_conversion(encoding: *mut u8) -> bool {
    unsafe { need_conversion(encoding) }
}
pub(crate) unsafe extern "C" fn reovim_write_iconv_close(descriptor: *mut c_void) {
    unsafe {
        iconv_close(descriptor);
    }
}
pub(crate) unsafe extern "C" fn reovim_write_quoted_name(
    size: usize,
    buffer: *mut c_void,
    name: *mut u8,
) {
    unsafe { add_quoted_fname(super::IO_BUFFER, size, buffer, name) }
}
pub(crate) unsafe extern "C" fn reovim_write_message_counts(space: bool, lines: i32, chars: i32) {
    unsafe { msg_add_lines(i32::from(space), lines, i64::from(chars)) }
}
pub(crate) unsafe extern "C" fn reovim_write_store_file_info(
    buffer: *mut c_void,
    info: *mut c_void,
) {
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

use crate::cursor::mouse::retired::reovim_mouse_host;
use crate::foundations::garray_retired::reovim_array_host;
#[cfg(feature = "exitfree")]
use crate::foundations::memory_retired::entered_free_all_mem;
use crate::startup::globals_retired::Columns;
pub(crate) use crate::startup::globals_retired::IObuff;
use crate::startup::globals_retired::KeyStuffed;
use crate::startup::globals_retired::KeyTyped;
pub(crate) use crate::startup::globals_retired::NameBuff;
use crate::startup::globals_retired::RedrawingDisabled;
use crate::startup::globals_retired::Rows;
pub(crate) use crate::startup::globals_retired::State;
use crate::startup::globals_retired::VIsual;
use crate::startup::globals_retired::VIsual_active;
use crate::startup::globals_retired::VIsual_reselect;
pub(crate) use crate::startup::globals_retired::allow_keys;
pub(crate) use crate::startup::globals_retired::au_new_curbuf;
pub(crate) use crate::startup::globals_retired::au_pending_free_buf;
pub(crate) use crate::startup::globals_retired::au_pending_free_win;
pub(crate) use crate::startup::globals_retired::aucmd_win_vec;
use crate::startup::globals_retired::autocmd_busy;
use crate::startup::globals_retired::autocmd_no_enter;
use crate::startup::globals_retired::autocmd_no_leave;
use crate::startup::globals_retired::buffer_handles;
pub(crate) use crate::startup::globals_retired::clear_cmdline;
pub(crate) use crate::startup::globals_retired::cmdline_row;
use crate::startup::globals_retired::cmdline_win;
pub(crate) use crate::startup::globals_retired::cmdmod;
use crate::startup::globals_retired::cmdwin_buf;
use crate::startup::globals_retired::cmdwin_old_curwin;
use crate::startup::globals_retired::cmdwin_result;
use crate::startup::globals_retired::cmdwin_type;
use crate::startup::globals_retired::cmdwin_win;
use crate::startup::globals_retired::curbuf;
pub(crate) use crate::startup::globals_retired::current_sctx;
use crate::startup::globals_retired::curtab;
use crate::startup::globals_retired::curwin;
pub(crate) use crate::startup::globals_retired::default_grid;
use crate::startup::globals_retired::default_gridview;
use crate::startup::globals_retired::diff_need_scrollbind;
pub(crate) use crate::startup::globals_retired::e_invarg;
use crate::startup::globals_retired::empty_string_option;
use crate::startup::globals_retired::ex_no_reprint;
pub(crate) use crate::startup::globals_retired::exiting;
use crate::startup::globals_retired::first_tabpage;
use crate::startup::globals_retired::firstbuf;
use crate::startup::globals_retired::firstwin;
use crate::startup::globals_retired::float_anchor_str;
pub(crate) use crate::startup::globals_retired::full_screen;
use crate::startup::globals_retired::g_do_tagpreview;
pub(crate) use crate::startup::globals_retired::global_alist;
pub(crate) use crate::startup::globals_retired::globaldir;
use crate::startup::globals_retired::got_int;
pub(crate) use crate::startup::globals_retired::jop_flags;
use crate::startup::globals_retired::langmap_mapchar;
pub(crate) use crate::startup::globals_retired::last_chdir_reason;
pub(crate) use crate::startup::globals_retired::lastbuf;
pub(crate) use crate::startup::globals_retired::lastused_tabpage;
use crate::startup::globals_retired::lastwin;
use crate::startup::globals_retired::mode_displayed;
use crate::startup::globals_retired::mouse_col;
pub(crate) use crate::startup::globals_retired::mouse_grid;
use crate::startup::globals_retired::mouse_row;
use crate::startup::globals_retired::msg_col;
use crate::startup::globals_retired::msg_grid_adj;
use crate::startup::globals_retired::msg_row;
use crate::startup::globals_retired::msg_scroll;
use crate::startup::globals_retired::msg_scrolled;
use crate::startup::globals_retired::msg_silent;
use crate::startup::globals_retired::need_fileinfo;
pub(crate) use crate::startup::globals_retired::need_maketitle;
use crate::startup::globals_retired::need_wait_return;
pub(crate) use crate::startup::globals_retired::no_mapping;
use crate::startup::globals_retired::no_wait_return;
pub(crate) use crate::startup::globals_retired::p_acd;
pub(crate) use crate::startup::globals_retired::p_bdir;
pub(crate) use crate::startup::globals_retired::p_bex;
pub(crate) use crate::startup::globals_retired::p_bk;
pub(crate) use crate::startup::globals_retired::p_bsk;
pub(crate) use crate::startup::globals_retired::p_ccv;
use crate::startup::globals_retired::p_ch;
pub(crate) use crate::startup::globals_retired::p_confirm;
use crate::startup::globals_retired::p_cpo;
use crate::startup::globals_retired::p_ea;
pub(crate) use crate::startup::globals_retired::p_ead;
pub(crate) use crate::startup::globals_retired::p_fdls;
use crate::startup::globals_retired::p_fic;
pub(crate) use crate::startup::globals_retired::p_fs;
pub(crate) use crate::startup::globals_retired::p_hid;
pub(crate) use crate::startup::globals_retired::p_icon;
pub(crate) use crate::startup::globals_retired::p_iconstring;
use crate::startup::globals_retired::p_langmap;
use crate::startup::globals_retired::p_lrm;
use crate::startup::globals_retired::p_ls;
pub(crate) use crate::startup::globals_retired::p_mls;
pub(crate) use crate::startup::globals_retired::p_pm;
pub(crate) use crate::startup::globals_retired::p_pvh;
pub(crate) use crate::startup::globals_retired::p_report;
use crate::startup::globals_retired::p_ru;
use crate::startup::globals_retired::p_sb;
use crate::startup::globals_retired::p_sol;
pub(crate) use crate::startup::globals_retired::p_spk;
use crate::startup::globals_retired::p_spr;
pub(crate) use crate::startup::globals_retired::p_stal;
pub(crate) use crate::startup::globals_retired::p_title;
pub(crate) use crate::startup::globals_retired::p_titlelen;
pub(crate) use crate::startup::globals_retired::p_titlestring;
use crate::startup::globals_retired::p_tpm;
pub(crate) use crate::startup::globals_retired::p_wb;
use crate::startup::globals_retired::p_wbr;
pub(crate) use crate::startup::globals_retired::p_wh;
pub(crate) use crate::startup::globals_retired::p_wic;
use crate::startup::globals_retired::p_window;
pub(crate) use crate::startup::globals_retired::p_wiw;
use crate::startup::globals_retired::p_wmh;
pub(crate) use crate::startup::globals_retired::p_wmw;
pub(crate) use crate::startup::globals_retired::p_write;
use crate::startup::globals_retired::postponed_split;
pub(crate) use crate::startup::globals_retired::postponed_split_tab;
use crate::startup::globals_retired::prevwin;
use crate::startup::globals_retired::readonlymode;
use crate::startup::globals_retired::redraw_cmdline;
use crate::startup::globals_retired::redraw_tabline;
use crate::startup::globals_retired::restart_edit;
pub(crate) use crate::startup::globals_retired::secure;
use crate::startup::globals_retired::skip_update_topline;
use crate::startup::globals_retired::skip_win_fix_cursor;
pub(crate) use crate::startup::globals_retired::skip_win_fix_scroll;
pub(crate) use crate::startup::globals_retired::starting;
pub(crate) use crate::startup::globals_retired::stl_syntax;
pub(crate) use crate::startup::globals_retired::stop_insert_mode;
use crate::startup::globals_retired::swap_exists_action;
pub(crate) use crate::startup::globals_retired::swap_exists_did_quit;
use crate::startup::globals_retired::swb_flags;
use crate::startup::globals_retired::tabpage_move_disallowed;
pub(crate) use crate::startup::globals_retired::tcl_flags;
use crate::startup::globals_retired::topframe;
pub(crate) use crate::startup::globals_retired::updating_screen;
use crate::startup::globals_retired::v_dying;
use crate::startup::globals_retired::vgetc_busy;
use crate::startup::main_retired::getout;
use crate::storage::buffer_retired::bt_help;
use crate::value::expression::text::retired::reovim_text_host;
use crate::value::marks::retired::reovim_mark_host;
use crate::value::typval_retired::reovim_value_host;
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    fn msg_grid_validate();
    fn cstr_as_string(text: *const u8) -> ApiString;
    fn langmap_adjust_mb(c: i32) -> i32;
    fn mark_view_make(wp: *const c_void, pos: Pos) -> MarkView;
    fn map_del_int_ptr_t(map: *mut Map, key: i32, key_alloc: *mut i32) -> *mut c_void;
    fn keymap_init() -> *mut u8;
    fn msg_puts(_: *const u8);
    pub(crate) fn msg_start();
}
unsafe extern "C" fn redraw_later(a0: *mut c_void, a1: i32) {
    unsafe { crate::screen::retired::redraw_later(a0, a1) }
}
unsafe extern "C" fn redraw_all_later(a0: i32) {
    unsafe { crate::screen::retired::redraw_all_later(a0) }
}
unsafe extern "C" fn redrawWinline(a0: *mut c_void, a1: i32) {
    unsafe { crate::screen::retired::redrawWinline(a0, a1) }
}
unsafe extern "C" fn xfree(a0: *mut c_void) {
    unsafe { crate::allocation::xfree(a0) }
}
unsafe extern "C" fn xrealloc(a0: *mut c_void, a1: usize) -> *mut c_void {
    unsafe { crate::allocation::xrealloc(a0, a1) }
}
unsafe extern "C" fn ml_get_buf(a0: *mut c_void, a1: i32) -> *mut u8 {
    unsafe { crate::storage::memline::native::ml_get_buf(a0, a1) }
}
unsafe extern "C" fn ml_get_buf_len(a0: *mut c_void, a1: i32) -> i32 {
    unsafe { crate::storage::memline::native::ml_get_buf_len(a0, a1) }
}
unsafe extern "C" fn ml_recover(a0: bool) {
    unsafe { crate::storage::memline::native::ml_recover(a0) }
}
unsafe extern "C" fn ml_open(a0: *mut c_void) -> i32 {
    unsafe { crate::storage::memline::native::ml_open(a0) }
}
pub(crate) unsafe extern "C" fn reovim_api_indirect_reovim_window_create_preview_buffer(
    a0: *mut c_void,
) -> i32 {
    unsafe {
        crate::api::incoming::reovim_api_indirect_reovim_window_create_preview_buffer(a0.cast())
    }
}
pub(crate) unsafe extern "C" fn reovim_api_indirect_reovim_window_find_api_window(
    a0: i32,
) -> *mut c_void {
    unsafe { crate::api::incoming::reovim_api_indirect_reovim_window_find_api_window(a0) }
}
pub(crate) unsafe extern "C" fn reovim_api_indirect_reovim_window_find_for_float(
    a0: i32,
    a1: *mut c_void,
) -> *mut c_void {
    unsafe { crate::api::incoming::reovim_api_indirect_reovim_window_find_for_float(a0, a1.cast()) }
}
pub(crate) unsafe extern "C" fn reovim_api_indirect_reovim_window_find_preview_buffer(
    a0: i32,
    a1: *mut c_void,
) -> *mut c_void {
    unsafe {
        crate::api::incoming::reovim_api_indirect_reovim_window_find_preview_buffer(a0, a1.cast())
    }
}
pub(crate) unsafe extern "C" fn reovim_api_indirect_reovim_window_float_error(
    a0: *mut c_void,
    a1: bool,
) {
    unsafe { crate::api::incoming::reovim_api_indirect_reovim_window_float_error(a0.cast(), a1) }
}
pub(crate) unsafe extern "C" fn reovim_api_indirect_reovim_window_switch_error(
    a0: *mut c_void,
    a1: i32,
) {
    unsafe { crate::api::incoming::reovim_api_indirect_reovim_window_switch_error(a0.cast(), a1) }
}
pub(crate) unsafe extern "C" fn reovim_api_indirect_reovim_window_try_enter(a0: *mut c_void) {
    unsafe { crate::api::incoming::reovim_api_indirect_reovim_window_try_enter(a0) }
}
pub(crate) unsafe extern "C" fn reovim_api_indirect_reovim_window_try_leave(
    a0: *mut c_void,
    a1: *mut c_void,
) {
    unsafe { crate::api::incoming::reovim_api_indirect_reovim_window_try_leave(a0, a1.cast()) }
}
use crate::autocmd::retired::apply_autocmds;
unsafe extern "C" fn emsg(a0: *const u8) -> bool {
    unsafe { crate::message::emsg(a0) }
}
unsafe extern "C" fn is_aucmd_win(a0: *mut c_void) -> bool {
    unsafe { crate::autocmd::retired::is_aucmd_win(a0) }
}
unsafe extern "C" fn block_autocmds() {
    unsafe { crate::autocmd::retired::block_autocmds() }
}
unsafe extern "C" fn unblock_autocmds() {
    unsafe { crate::autocmd::retired::unblock_autocmds() }
}
unsafe extern "C" fn event_ignored(a0: i32, a1: *mut u8) -> bool {
    unsafe { crate::autocmd::retired::event_ignored(a0, a1) }
}
unsafe extern "C" fn hasFolding(a0: *mut c_void, a1: i32, a2: *mut i32, a3: *mut i32) -> bool {
    unsafe { crate::fold::retired::entry_hasFolding(a0, a1, a2, a3) }
}
use crate::terminal::retired::c_terminal_check_size as terminal_check_size;
unsafe extern "C" fn bufIsChanged(a0: *mut c_void) -> bool {
    unsafe { crate::storage::undo::retired::entry_bufIsChanged(a0) }
}
unsafe extern "C" fn has_event(a0: i32) -> bool {
    unsafe { crate::autocmd::retired::has_event(a0) }
}
unsafe extern "C" fn pathcmp(a0: *const u8, a1: *const u8, a2: i32) -> i32 {
    unsafe { crate::paths::retired::entry_pathcmp(a0, a1, a2) }
}
unsafe extern "C" fn virtual_active(a0: *mut c_void) -> bool {
    unsafe { crate::foundations::state_retired::entry_virtual_active(a0) }
}
unsafe extern "C" fn grid_clear(a0: *mut c_void, a1: i32, a2: i32, a3: i32, a4: i32, a5: i32) {
    unsafe { crate::grid::retired::entry_grid_clear(a0.cast(), a1, a2, a3, a4, a5) }
}
unsafe extern "C" fn aucmd_prepbuf(a0: *mut c_void, a1: *mut c_void) {
    unsafe { crate::autocmd::retired::aucmd_prepbuf(a0.cast(), a1) }
}
unsafe extern "C" fn aucmd_restbuf(a0: *mut c_void) {
    unsafe { crate::autocmd::retired::aucmd_restbuf(a0.cast()) }
}
unsafe extern "C" fn aubuflocal_remove(a0: *mut c_void) {
    unsafe { crate::autocmd::retired::aubuflocal_remove(a0) }
}
unsafe extern "C" fn path_fix_case(a0: *mut u8) {
    unsafe { crate::paths::retired::entry_path_fix_case(a0) }
}
unsafe extern "C" fn terminal_running(a0: *const c_void) -> bool {
    unsafe { crate::terminal::retired::c_terminal_running(a0.cast_mut().cast()) }
}
unsafe extern "C" fn undo_fmt_time(a0: *mut u8, a1: usize, a2: i64) {
    unsafe { crate::storage::undo::retired::entry_undo_fmt_time(a0, a1, a2) }
}
unsafe extern "C" fn end_visual_mode() {
    unsafe { crate::value::normal_mode::retired::entry_end_visual_mode() }
}
pub(crate) unsafe extern "C" fn fix_fname(a0: *const u8) -> *mut u8 {
    unsafe { crate::paths::retired::entry_fix_fname(a0) }
}
unsafe extern "C" fn reset_VIsual_and_resel() {
    unsafe { crate::value::normal_mode::retired::entry_reset_VIsual_and_resel() }
}
use crate::diff::retired::diff_clear;
use crate::ui::retired::ui_has;
unsafe extern "C" fn set_bufref(a0: *mut c_void, a1: *mut c_void) {
    unsafe { crate::storage::buffer_retired::set_bufref(a0.cast(), a1) }
}
unsafe extern "C" fn do_autocmd_dirchanged(a0: *mut u8, a1: i32, a2: i32, a3: bool) {
    unsafe { crate::paths::file_search::do_autocmd_dirchanged(a0, a1, a2, a3) }
}
unsafe extern "C" fn shorten_fnames(a0: i32) {
    unsafe { crate::fileio::retired::c_shorten_fnames(a0) }
}
unsafe extern "C" fn alist_unlink(a0: *mut c_void) {
    unsafe { crate::arglist::retired::alist_unlink(a0.cast()) }
}
unsafe extern "C" fn tagstack_clear_entry(a0: *mut c_void) {
    unsafe { crate::tag::retired::tagstack_clear_entry(a0.cast()) }
}
use crate::input::buffer::retired::typebuf_maplen;
unsafe extern "C" fn qf_view_result(a0: bool) {
    unsafe { crate::quickfix::retired::qf_view_result(a0) }
}
unsafe extern "C" fn home_replace_save(a0: *mut c_void, a1: *const u8) -> *mut u8 {
    unsafe { crate::environment::home::home_replace_save_c(a0.cast_const().cast(), a1) }
}
use crate::options::option_retired::c_didset_window_options as didset_window_options;
unsafe extern "C" fn terminal_close(a0: *mut *mut c_void, a1: i32) {
    unsafe { crate::terminal::retired::c_terminal_close(a0.cast(), a1) }
}
unsafe extern "C" fn vim_chdirfile(a0: *mut u8, a1: i32) -> i32 {
    unsafe { crate::paths::file_search::vim_chdirfile(a0.cast_const().cast(), a1) }
}
use crate::arglist::retired::check_arg_idx;
#[cfg(windows)]
use crate::filesystem::windows_links::os_resolve_shortcut;
#[allow(clippy::too_many_arguments)]
unsafe extern "C" fn readfile(
    a0: *mut u8,
    a1: *mut u8,
    a2: i32,
    a3: i32,
    a4: i32,
    a5: *mut c_void,
    a6: i32,
    a7: bool,
) -> i32 {
    unsafe { crate::fileio::retired::c_readfile(a0, a1, a2, a3, a4, a5.cast(), a6, a7) }
}
unsafe extern "C" fn time_differs(a0: *const c_void, a1: i64, a2: i64) -> bool {
    unsafe { crate::fileio::retired::c_time_differs(a0.cast(), a1, a2) }
}
unsafe extern "C" fn file_pat_to_reg_pat(
    a0: *const u8,
    a1: *const u8,
    a2: *mut u8,
    a3: i32,
) -> *mut u8 {
    unsafe { crate::fileio::retired::c_file_pat_to_reg_pat(a0, a1, a2, a3) }
}
unsafe extern "C" fn buf_check_timestamp(a0: *mut c_void) -> i32 {
    unsafe { crate::fileio::retired::c_buf_check_timestamp(a0) }
}
unsafe extern "C" fn parse_spelllang(a0: *mut c_void) -> *mut u8 {
    unsafe { crate::spell::retired::entry_parse_spelllang(a0) }
}
unsafe extern "C" fn prep_exarg(a0: *mut c_void, a1: *const c_void) {
    unsafe { crate::fileio::retired::c_prep_exarg(a0.cast(), a1) }
}
unsafe extern "C" fn reovim_text_gettext(a0: *const u8) -> *const u8 {
    unsafe {
        crate::text::strings_retired::reovim_text_gettext(a0)
            .cast_const()
            .cast()
    }
}
unsafe extern "C" fn autowrite(a0: *mut c_void, a1: bool) -> i32 {
    unsafe { crate::command::ex_cmds_retired::retired_autowrite(a0, a1) }
}
unsafe extern "C" fn filemess(a0: *mut c_void, a1: *mut u8, a2: *mut u8) {
    unsafe {
        crate::fileio::retired::c_filemess(a0, a1.cast_const().cast(), a2.cast_const().cast())
    }
}
use crate::fileio::retired::c_need_conversion as need_conversion;
unsafe extern "C" fn add_quoted_fname(a0: *mut u8, a1: usize, a2: *const c_void, a3: *const u8) {
    unsafe { crate::fileio::retired::c_add_quoted_fname(a0, a1, a2, a3) }
}
unsafe extern "C" fn msg_add_lines(a0: i32, a1: i32, a2: i64) {
    unsafe { crate::fileio::retired::c_msg_add_lines(a0, a1, a2) }
}
unsafe extern "C" fn buf_store_file_info(a0: *mut c_void, a1: *mut c_void) {
    unsafe { crate::fileio::retired::c_buf_store_file_info(a0, a1.cast_const().cast()) }
}
pub(crate) use crate::diff::retired::diffopt_closeoff;
pub(crate) use crate::diff::retired::diffopt_hiddenoff;
pub(crate) use crate::fileio::retired::c_get_fio_flags as get_fio_flags;
use crate::input::buffer::retired::beep_flush;
pub(crate) use crate::value::expression::evaluator::capture::capture_funcs_retired::execute_common;
pub(crate) unsafe extern "C" fn get_local_additions() {
    unsafe { crate::command::help::retired::get_local_additions() }
}
pub(crate) unsafe extern "C" fn grab_file_name(a0: i32, a1: *mut i32) -> *mut u8 {
    unsafe { crate::paths::file_search::grab_file_name(a0, a1) }
}
pub(crate) use crate::fileio::retired::c_modname as modname;
pub(crate) unsafe extern "C" fn msg_add_fileformat(a0: i32) -> bool {
    unsafe { crate::fileio::retired::c_msg_add_fileformat(a0) }
}
pub(crate) unsafe extern "C" fn set_rw_fname(a0: *mut u8, a1: *mut u8) -> i32 {
    unsafe {
        crate::fileio::retired::c_set_rw_fname(a0.cast_const().cast(), a1.cast_const().cast())
    }
}
pub(crate) use crate::completion::ex_getln_retired::c_text_locked_msg as text_locked_msg;
pub(crate) use crate::fileio::retired::c_vim_rename as vim_rename;
pub(crate) unsafe extern "C" fn vim_tempname() -> *mut u8 {
    unsafe { crate::fileio::retired::c_vim_tempname() }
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
    acd: (&raw const p_acd).cast(),
    visual: (&raw mut VIsual).cast(),
    cmdwin_type: (&raw const cmdwin_type).cast(),
    win_localdir: 792,    // offsetof(win_T,w_localdir)
    tab_localdir: 224,    // offsetof(tabpage_T,tp_localdir)
    buf_sfname: 168,      // offsetof(buf_T,b_sfname)
    buf_fname: 176,       // offsetof(buf_T,b_fname)
    win_redr_status: 700, // offsetof(win_T,w_redr_status)
    path_size: 4096,      // MAXPATHL
    topframe: (&raw mut topframe).cast(),
    win_frame: 128,     // offsetof(win_T,w_frame)
    win_prev: 104,      // offsetof(win_T,w_prev)
    win_fixheight: 988, // offsetof(win_T,w_p_wfh)
    win_fixbuf: 984,    // offsetof(win_T,w_p_wfb)
    win_vsep: 452,      // offsetof(win_T,w_vsep_width)
    win_hsep: 448,      // offsetof(win_T,w_hsep_height)
    frame_parent: 24,   // offsetof(frame_T,fr_parent)
    frame_height: 12,   // offsetof(frame_T,fr_height)
    frame_width: 4,     // offsetof(frame_T,fr_width)
    min_height: (&raw const p_wmh).cast(),
    command_height: (&raw const p_ch).cast(),
    last_status: (&raw const p_ls).cast(),
    rows: (&raw const Rows).cast(),
    winbar: (&raw const p_wbr).cast(),
    columns: (&raw const Columns).cast(),
    cmdline_row: (&raw mut cmdline_row).cast(),
    redraw_cmdline: (&raw mut redraw_cmdline).cast(),
    win_config_height: 10436,     // offsetof(win_T,w_config.height)
    win_config_width: 10440,      // offsetof(win_T,w_config.width)
    win_localbar: 1088,           // offsetof(win_T,w_p_wbr)
    win_status_click: 10944,      // offsetof(win_T,w_status_click_defs)
    win_status_click_size: 10952, // offsetof(win_T,w_status_click_defs_size)
    win_bar_click: 10960,         // offsetof(win_T,w_winbar_click_defs)
    win_bar_click_size: 10968,    // offsetof(win_T,w_winbar_click_defs_size)
    redraw_level: reovim_window_redraw_level,
    update_invalid: 40, // UPD_NOT_VALID
    win_valid: 540,     // offsetof(win_T,w_valid)
    split_below: (&raw const p_sb).cast(),
    split_right: (&raw const p_spr).cast(),
    lastused_tab: (&raw mut lastused_tabpage).cast(),
    win_row_offset: 492, // offsetof(win_T,w_winrow_off)
    win_foldcolumn: 832, // offsetof(win_T,w_p_fdc)
    tab_move_disallowed: (&raw const tabpage_move_disallowed).cast(),
    redraw_tabline: (&raw mut redraw_tabline).cast(),
    win_scrollbind: 1096,    // offsetof(win_T,w_p_scb)
    win_width_request: 512,  // offsetof(win_T,w_width_request)
    win_height_request: 508, // offsetof(win_T,w_height_request)
    win_lines_valid: 620,    // offsetof(win_T,w_lines_valid)
    win_border_adj: 516,     // offsetof(win_T,w_border_adj)
    win_col_offset: 496,     // offsetof(win_T,w_wincol_off)
    win_scroll: 1024,        // offsetof(win_T,w_p_scr)
    buf_terminal: 12480,     // offsetof(buf_T,terminal)
    folding: reovim_window_folding,
    terminal_size: reovim_window_terminal_size,
    skip_cursor_fix: (&raw const skip_win_fix_cursor).cast(),
    skip_update_topline: (&raw mut skip_update_topline).cast(),
    beep: beep_flush,
    reset_visual: reset_VIsual_and_resel,
    win_conceal: 1128, // offsetof(win_T,w_p_cole)
    msg_scrolled: (&raw const msg_scrolled).cast(),
    redraw_line: reovim_window_redraw_line,
    win_grid: 10320, // offsetof(win_T,w_grid_alloc)
    tab_max: (&raw const p_tpm).cast(),
    restart_edit: (&raw mut restart_edit).cast(),
    mode_displayed: (&raw const mode_displayed).cast(),
    buf_prompt_insert: 11220, // offsetof(buf_T,b_prompt_insert)
    diff_scrollbind: (&raw mut diff_need_scrollbind).cast(),
    enter_autocmd: 8,
    leave_autocmd: 16,
    win_alist: 776,     // offsetof(win_T,w_alist)
    win_arg_index: 784, // offsetof(win_T,w_arg_idx)
    cmdline_win: (&raw mut cmdline_win).cast(),
    window_option: (&raw mut p_window).cast(),
    equal_always: (&raw const p_ea).cast(),
    split_modifiers: (&raw const cmdmod).wrapping_byte_add(CMOD_SPLIT).cast(),
    split_vertical: 2,    // WSP_VERT
    buf_windows: 136,     // offsetof(buf_T,b_nwindows)
    win_llist_ref: 10936, // offsetof(win_T,w_llist_ref)
    first_buffer: (&raw mut firstbuf).cast(),
    cmdwin_old_win: (&raw mut cmdwin_old_curwin).cast(),
    cmdwin_result: (&raw mut cmdwin_result).cast(),
    buf_listed: 10172, // offsetof(buf_T,b_p_bl)
    win_locked: 120,   // offsetof(win_T,w_locked)
    buffer_changed: reovim_window_buffer_changed,
    has_event: reovim_window_has_event,
    switchbuf_flags: (&raw const swb_flags).cast(),
    switchbuf_useopen: 1, // kOptSwbFlagUseopen
    switchbuf_usetab: 2,  // kOptSwbFlagUsetab
    tab_modifier: (&raw mut cmdmod).wrapping_byte_add(CMOD_TAB).cast(),
    redrawing_disabled: (&raw mut RedrawingDisabled).cast(),
    buffer_locked: 144, // offsetof(buf_T,b_locked)
    command_size: 557,  // CMD_SIZE
    cmdwin_buffer: (&raw mut cmdwin_buf).cast(),
    config_size: 480,           // sizeof(WinConfig)
    config_cmdline_offset: 472, // offsetof(WinConfig,_cmdline_offset)
    init_config: reovim_window_init_config,
    win_winvar: 4128,                // offsetof(win_T,w_winvar)
    tab_winvar: 192,                 // offsetof(tabpage_T,tp_winvar)
    tab_handle: 0,                   // offsetof(tabpage_T,handle)
    tab_diff_invalid: 160,           // offsetof(tabpage_T,tp_diff_invalid)
    win_scbind_pos: 4120,            // offsetof(win_T,w_scbind_pos)
    win_config: 10424,               // offsetof(win_T,w_config)
    win_ns_hl: 24,                   // offsetof(win_T,w_ns_hl)
    win_scrolloff: 1160,             // offsetof(win_T,w_p_so)
    win_cursorbind: 1136,            // offsetof(win_T,w_p_crb)
    win_onebuf_options: 808,         // offsetof(win_T,w_onebuf_opt)
    win_lines: 624,                  // offsetof(win_T,w_lines)
    win_statuscol_click: 10976,      // offsetof(win_T,w_statuscol_click_defs)
    win_statuscol_click_size: 10984, // offsetof(win_T,w_statuscol_click_defs_size)
    buffer_next: 120,                // offsetof(buf_T,b_next)
    buffer_infos_size: 288,          // offsetof(buf_T,b_wininfo.size)
    buffer_infos_items: 304,         // offsetof(buf_T,b_wininfo.items)
    autocmd_busy: (&raw const autocmd_busy).cast(),
    enter_undo: 1,     // 0x01
    event_winnew: 141, // EVENT_WINNEW
    virtual_active: reovim_window_virtual_active,
    message_row: (&raw mut msg_row).cast(),
    config_width: 16,     // offsetof(WinConfig,width)
    config_height: 12,    // offsetof(WinConfig,height)
    config_mouse: 50,     // offsetof(WinConfig,mouse)
    win_redraw_type: 684, // offsetof(win_T,w_redr_type)
    win_diff: 824,        // offsetof(win_T,w_p_diff)
    ruler: (&raw const p_ru).cast(),
    config_row: 24,      // offsetof(WinConfig,row)
    config_col: 32,      // offsetof(WinConfig,col)
    config_anchor: 40,   // offsetof(WinConfig,anchor)
    config_hide: 470,    // offsetof(WinConfig,hide)
    win_gridview: 10304, // offsetof(win_T,w_grid)
    empty_option: (&raw mut empty_string_option).cast(),
    win_statusline: 1080, // offsetof(win_T,w_p_stl)
    tag_preview: (&raw mut g_do_tagpreview).cast(),
    postponed_split: (&raw mut postponed_split).cast(),
    win_number: 952,             // offsetof(win_T,w_p_nu)
    win_relativenumber: 956,     // offsetof(win_T,w_p_rnu)
    win_cursorline: 1044,        // offsetof(win_T,w_p_cul)
    win_cursorcolumn: 1040,      // offsetof(win_T,w_p_cuc)
    win_list: 948,               // offsetof(win_T,w_p_list)
    win_statuscolumn: 1072,      // offsetof(win_T,w_p_stc)
    win_float_info: 10418,       // offsetof(win_T,w_float_is_info)
    win_wrap: 1108,              // offsetof(win_T,w_p_wrap)
    config_border: 64,           // offsetof(WinConfig,border)
    config_border_hl: 324,       // offsetof(WinConfig,border_hl_ids)
    config_border_chars: 66,     // offsetof(WinConfig,border_chars)
    config_border_char_size: 32, // sizeof(((WinConfig *)0)->border_chars[0])
    mouse_row: (&raw const mouse_row).cast(),
    mouse_col: (&raw const mouse_col).cast(),
    buffer_full_name: 160, // offsetof(buf_T,b_ffname)
    buffer_memfile: 16,    // offsetof(buf_T,b_ml.ml_mfp)
    buffer_hidden: 10144,  // offsetof(buf_T,b_p_bh)
    fmark_position: 0,     // offsetof(fmark_T,mark)
    buffer_free_count: reovim_buffer_free_count,
    start_of_line: (&raw const p_sol).cast(),
    window_foldlevel: 872, // offsetof(win_T,w_p_fdl)
    didset_window_options: reovim_buffer_didset_options,
    buffer_flags: 140,        // offsetof(buf_T,b_flags)
    buffer_last_used: 376,    // offsetof(buf_T,b_last_used)
    dummy_buffer_flag: 128,   // BF_DUMMY
    buffer_saving: 272,       // offsetof(buf_T,b_saving)
    buffer_mlflags: 40,       // offsetof(buf_T,b_ml.ml_flags)
    buffer_eof: 10376,        // offsetof(buf_T,b_p_eof)
    buffer_start_eof: 11104,  // offsetof(buf_T,b_start_eof)
    buffer_eol: 10380,        // offsetof(buf_T,b_p_eol)
    buffer_start_eol: 11108,  // offsetof(buf_T,b_start_eol)
    buffer_bom: 10140,        // offsetof(buf_T,b_p_bomb)
    buffer_start_bom: 11132,  // offsetof(buf_T,b_start_bomb)
    empty_ml_flag: 1,         // ML_EMPTY
    buffer_binary: 10136,     // offsetof(buf_T,b_p_bin)
    buffer_noeol_line: 11100, // offsetof(buf_T,b_no_eol_lnum)
    prep_buffer: reovim_buffer_prep_buffer,
    restore_buffer: reovim_buffer_restore_buffer,
    buffer_vars: 11160,           // offsetof(buf_T,b_vars)
    buffer_tick_value: 216,       // offsetof(buf_T,changedtick_di.di_tv)
    cleanup_b_p_bt: 10152,        // offsetof(buf_T,b_p_bt)
    cleanup_b_p_sua: 10664,       // offsetof(buf_T,b_p_sua)
    cleanup_b_p_ar: 10848,        // offsetof(buf_T,b_p_ar)
    buffer_start_encoding: 11120, // offsetof(buf_T,b_start_fenc)
    readonly_mode: (&raw const readonlymode).cast(),
    text_host: (&raw const reovim_text_host).cast(),
    read_mtime: 344,    // offsetof(buf_T,b_mtime_read)
    read_mtime_ns: 352, // offsetof(buf_T,b_mtime_read_ns)
    message_scroll: (&raw mut msg_scroll).cast(),
    message_silent: (&raw mut msg_silent).cast(),
    file_ignore_case: (&raw const p_fic).cast(),
    switchbuf_vsplit: 16, // kOptSwbFlagVsplit
    switchbuf_newtab: 8,  // kOptSwbFlagNewtab
    apply_buffer_event: reovim_buffer_apply_event,
    buffer_additional: 12488,  // offsetof(buf_T,additional_data)
    buffer_last_cursor: 1464,  // offsetof(buf_T,b_last_cursor)
    buffer_change_marks: 1584, // offsetof(buf_T,b_changelist)
    buffer_change_count: 5584, // offsetof(buf_T,b_changelistlen)
    need_fileinfo: (&raw mut need_fileinfo).cast(),
    buffer_help: 11170,     // offsetof(buf_T,b_help)
    buffer_filetype: 10416, // offsetof(buf_T,b_p_ft)
    current_time: reovim_buffer_current_time,
    visual_reselect: (&raw mut VIsual_reselect).cast(),
    swap_action: (&raw mut swap_exists_action).cast(),
    swap_quit: 2, // SEA_QUIT
    message_puts: msg_puts,
    force_buffer_flag: 1,    // DOBUF_FORCEIT
    dummy_creation_flags: 4, // BLN_DUMMY
    buffer_interrupt: (&raw const got_int).cast(),
    buffer_readonly: 10616,        // offsetof(buf_T,b_p_ro)
    buffer_modified_set: 7741,     // offsetof(buf_T,b_modified_was_set)
    buffer_last_tick: 248,         // offsetof(buf_T,b_last_changedtick)
    buffer_last_insert_tick: 256,  // offsetof(buf_T,b_last_changedtick_i)
    buffer_check_readonly_flag: 2, // BF_CHECK_RO
    memfile_dirty_yes: 1,          // MF_DIRTY_YES
    memfile_dirty_nosync: 2,       // MF_DIRTY_YES_NOSYNC
    buffer_read_nofile: 256,       // READ_NOFILE
    buffer_cpoptions: (&raw mut p_cpo).cast(),
    no_wait_return: (&raw mut no_wait_return).cast(),
    lock_marks_flag: 2048,            // CMOD_LOCKMARKS
    buffer_new_flag: 16,              // BF_NEW
    buffer_operation_start: 7704,     // offsetof(buf_T,b_op_start)
    buffer_operation_end: 7728,       // offsetof(buf_T,b_op_end)
    buffer_changed_flag: 208,         // offsetof(buf_T,b_changed)
    buffer_options_initialized: 7888, // offsetof(buf_T,b_p_initialized)
    dummy_buffer_creation_flag: 4,    // BLN_DUMMY
    marks_host: (&raw const reovim_mark_host).cast(),
    last_title_value: reovim_buffer_last_title_value,
    buffer_no_enter: (&raw mut autocmd_no_enter).cast(),
    buffer_no_leave: (&raw mut autocmd_no_leave).cast(),
    window_virtual_column: 596, // offsetof(win_T,w_virtcol)
    message_wait_return: (&raw const need_wait_return).cast(),
    buffer_modifiable: 10584, // offsetof(buf_T,b_p_ma)
    message_column: (&raw const msg_col).cast(),
    terminal_running: reovim_buffer_terminal_running,
    file_info_modified_seconds: 112, // offsetof(FileInfo,stat.st_mtim.tv_sec)
    buffer_undofile: 10936,          // offsetof(buf_T,b_p_udf)
    buffer_modified_seconds: 328,    // offsetof(buf_T,b_mtime)
    buffer_modified_nanoseconds: 336, // offsetof(buf_T,b_mtime_ns)
    ex_no_reprint: (&raw mut ex_no_reprint).cast(),
});
