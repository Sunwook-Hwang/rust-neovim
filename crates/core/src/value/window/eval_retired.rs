//! Retired `eval/window.c` (REOVIM_RUST_CORE): the `reovim_window_host` table, the 74 static
//! C callbacks it named (ported below in source order), and the 42 window builtins and helpers
//! the file exported, which now call the Rust kernels directly with this host.
#![allow(non_upper_case_globals, non_snake_case, clippy::missing_safety_doc)]

use super::{List, SwitchWin, Value};
#[cfg(any(target_os = "linux", target_os = "android"))]
use crate::ffi::libc_ext::__errno_location;
#[cfg(any(target_os = "macos", target_os = "ios", target_os = "freebsd"))]
use crate::ffi::libc_ext::__error;
use crate::ffi::libc_ext::{iconv, iconv_close, time};
use crate::maps::{Map, Set, reovim_set_destroy};
use crate::script::api_object::ApiString;
use crate::upcalls_l3::{
    reovim_upcall_l3_copy_loclist_stack as copy_loclist_stack,
    reovim_upcall_l3_qf_free_all as qf_free_all,
};
use crate::upcalls_l6_ui::{
    reovim_upcall_l6u_c_win_external_pos as ui_call_win_external_pos,
    reovim_upcall_l6u_c_win_float_pos as ui_call_win_float_pos,
    reovim_upcall_l6u_c_win_hide as ui_call_win_hide,
    reovim_upcall_l6u_c_win_pos as ui_call_win_pos,
    reovim_upcall_l6u_c_win_viewport as ui_call_win_viewport,
    reovim_upcall_l6u_c_win_viewport_margins as ui_call_win_viewport_margins,
};
use core::{ffi::c_void, ptr};
use reovim_base::typed_refs::{BufferRef, WindowRef};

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
    pub skipcol: i32,
}

/// Struct offsets and constants the callback bodies use, for tests/eval_retired_window_verify.py.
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
unsafe fn at<T>(base: *mut c_void, offset: usize) -> *mut T {
    // SAFETY: Caller guarantees `base` is a valid C struct pointer with a `T` field at `offset`.
    unsafe { base.cast::<u8>().add(offset).cast() }
}

#[inline]
fn window_resize_event_id(resize: bool) -> i32 {
    if resize {
        super::EVENT_WINRESIZED
    } else {
        super::EVENT_WINSCROLLED
    }
}

#[inline]
fn dirchanged_scope(scope: i32) -> i32 {
    match scope {
        0 => CD_SCOPE_WINDOW,
        1 => CD_SCOPE_TABPAGE,
        _ => CD_SCOPE_GLOBAL,
    }
}

#[inline]
fn next_history_capacity(current: usize) -> usize {
    if current != 0 { current << 1 } else { 8 }
}

/// Computes the next `kv_roundup32`-aligned capacity when extending a byte builder.
/// Returns `None` if `current_cap` already holds `old_len + count`.
#[inline]
fn next_builder_capacity(current_cap: usize, old_len: usize, count: usize) -> Option<usize> {
    let needed = old_len + count;
    if current_cap >= needed || needed == 0 {
        return None;
    }
    let mut x = needed - 1;
    x |= x >> 1;
    x |= x >> 2;
    x |= x >> 4;
    x |= x >> 8;
    x |= x >> 16;
    Some(x.wrapping_add(1))
}

#[inline]
fn langmap_key_in_ascii_table(key: i32) -> Option<usize> {
    (0..256).contains(&key).then_some(key as usize)
}

// The 74 static callbacks of eval/window.c, in source order.

pub unsafe extern "C" fn reovim_window_aucmd(w: *mut c_void) -> bool {
    // SAFETY: Caller passes a valid `win_T*` (or NULL, handled by `is_aucmd_win`).
    unsafe { is_aucmd_win(w) }
}
pub unsafe extern "C" fn reovim_window_block(block: bool) {
    // SAFETY: Toggles autocmd blocking on the main thread.
    unsafe {
        if block {
            block_autocmds();
        } else {
            unblock_autocmds();
        }
    }
}
pub unsafe extern "C" fn reovim_window_redraw_level(p: *mut c_void, level: i32) {
    // SAFETY: `p` is NULL (redraw all) or a live `win_T*`.
    unsafe {
        match WindowRef::from_raw(p) {
            None => redraw_all_later(level),
            Some(win_ref) => redraw_later(win_ref.as_ptr(), level),
        }
    }
}
pub(crate) unsafe extern "C" fn reovim_window_event_ignored(p: *mut c_void, resize: bool) -> bool {
    // SAFETY: Caller passes a live `win_T*`; `W_P_EIW` is its `w_p_eiw` C-string field.
    unsafe {
        let Some(win_ref) = WindowRef::from_raw(p) else {
            return false;
        };
        event_ignored(
            window_resize_event_id(resize),
            *at::<*mut u8>(win_ref.as_ptr(), W_P_EIW),
        )
    }
}
pub unsafe extern "C" fn reovim_window_folding(
    w: *mut c_void,
    line: i32,
    start: *mut i32,
    end: *mut i32,
) -> bool {
    // SAFETY: Caller passes a live `win_T*` and valid (or NULL) out-pointers `start`/`end`.
    unsafe { hasFolding(w, line, start, end) }
}
pub unsafe extern "C" fn reovim_window_terminal_size(terminal: *mut c_void) {
    // SAFETY: Caller passes a valid `Terminal*`.
    unsafe { terminal_check_size(terminal) }
}
pub(crate) unsafe extern "C" fn reovim_window_viewport_margins(p: *mut c_void) {
    // SAFETY: Caller passes a live `win_T*` with valid border adjustment and handle fields.
    unsafe {
        let Some(win_ref) = WindowRef::from_raw(p) else {
            return;
        };
        if ui_has(UI_MULTIGRID) {
            let wp = win_ref.as_ptr();
            let adj = at::<i32>(wp, crate::value::window::WIN_BORDER_ADJ);
            ui_call_win_viewport_margins(
                i64::from(*at::<i32>(wp, super::GRID_HANDLE)),
                *at::<i32>(wp, crate::value::window::WIN_HANDLE),
                i64::from(*at::<i32>(wp, crate::value::window::WIN_ROW_OFFSET)),
                i64::from(*adj.add(2)),
                i64::from(*at::<i32>(wp, crate::value::window::WIN_COL_OFFSET)),
                i64::from(*adj.add(1)),
            );
        }
    }
}
pub(crate) unsafe extern "C" fn reovim_window_redraw_line(w: *mut c_void, line: i32) {
    // SAFETY: Caller passes a live `win_T*`.
    unsafe { redrawWinline(w, line) }
}
pub(crate) unsafe extern "C" fn reovim_window_diff_clear(t: *mut c_void) {
    // SAFETY: Caller passes a live `tabpage_T*`.
    unsafe { diff_clear(t) }
}
pub(crate) unsafe extern "C" fn reovim_window_hide_grid(grid: i32) {
    // SAFETY: Emits UI `win_hide` event on the main thread.
    unsafe { ui_call_win_hide(i64::from(grid)) }
}
pub(crate) unsafe extern "C" fn reovim_window_copy_loclist(old: *mut c_void, new: *mut c_void) {
    // SAFETY: Caller passes live source and destination `win_T*` pointers.
    unsafe { copy_loclist_stack(old, new) }
}
pub unsafe extern "C" fn reovim_window_buffer_changed(b: *mut c_void) -> bool {
    // SAFETY: Caller passes a live `buf_T*`.
    unsafe { bufIsChanged(b) }
}
pub unsafe extern "C" fn reovim_window_set_buffer_ref(r: *mut c_void, b: *mut c_void) {
    // SAFETY: Caller passes a writable `bufref_T*` and a valid (or NULL) `buf_T*`.
    unsafe { set_bufref(r, b) }
}
pub unsafe extern "C" fn reovim_window_has_event(event: i32) -> bool {
    // SAFETY: Queries autocmd event registry on the main thread.
    unsafe { has_event(event) }
}
pub(crate) unsafe extern "C" fn reovim_window_path_compare(a: *const u8, b: *const u8) -> i32 {
    // SAFETY: Caller passes valid NUL-terminated path C strings.
    unsafe { pathcmp(a, b, -1) }
}
pub(crate) unsafe extern "C" fn reovim_window_dirchanged(dir: *mut u8, scope: i32, pre: bool) {
    let scope = dirchanged_scope(scope);
    // SAFETY: Caller passes a valid NUL-terminated directory C string.
    unsafe { do_autocmd_dirchanged(dir, scope, CD_CAUSE_WINDOW, pre) }
}
pub unsafe extern "C" fn reovim_window_shorten_names() {
    // SAFETY: Shortens buffer filenames on the main thread.
    unsafe { shorten_fnames(1) }
}
pub(crate) unsafe extern "C" fn reovim_window_destroy_aucmd_vec() {
    // SAFETY: `aucmd_win_vec` is a main-thread `kvec_t` whose `items` buffer is owned by `xmalloc`.
    unsafe {
        let v: *mut c_void = aucmd_win_vec.get().cast();
        xfree(*at::<*mut c_void>(v, KV_ITEMS));
        *at::<usize>(v, KV_SIZE) = 0;
        *at::<usize>(v, KV_CAPACITY) = 0;
        *at::<*mut c_void>(v, KV_ITEMS) = ptr::null_mut();
    }
}
pub unsafe extern "C" fn reovim_window_init_config(p: *mut c_void) {
    // SAFETY: Caller passes a writable `WinConfig*` of size `CONFIG_SIZE`.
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
    // SAFETY: Caller passes a live `win_T*` with `w_ns_set` at offset `W_NS_SET`.
    unsafe {
        if let Some(win_ref) = WindowRef::from_raw(p) {
            at::<Set>(win_ref.as_ptr(), W_NS_SET).write_bytes(0, 1);
        }
    }
}
pub(crate) unsafe extern "C" fn reovim_window_unlink_alist(a: *mut c_void) {
    // SAFETY: Caller passes a live `alist_T*`.
    unsafe { alist_unlink(a) }
}
pub(crate) unsafe extern "C" fn reovim_window_destroy_namespace_set(p: *mut c_void) {
    // SAFETY: Caller passes a live `win_T*` with an initialized `Set` at `W_NS_SET`.
    unsafe {
        if let Some(win_ref) = WindowRef::from_raw(p) {
            reovim_set_destroy(at::<Set>(win_ref.as_ptr(), W_NS_SET));
        }
    }
}
pub(crate) unsafe extern "C" fn reovim_window_clear_tag_entry(p: *mut c_void) {
    // SAFETY: Caller passes a live `taggy_T*`.
    unsafe { tagstack_clear_entry(p) }
}
pub(crate) unsafe extern "C" fn reovim_window_free_quickfix(p: *mut c_void) {
    // SAFETY: Caller passes a live `win_T*`.
    unsafe { qf_free_all(p) }
}
pub(crate) unsafe extern "C" fn reovim_window_virtual_active(w: *mut c_void) -> bool {
    // SAFETY: Caller passes a live `win_T*`.
    unsafe { virtual_active(w) }
}
pub(crate) unsafe extern "C" fn reovim_window_clear_command_area() {
    // SAFETY: Accesses main-thread screen grid globals and clears the command line area.
    unsafe {
        let mut grid: *mut c_void = default_gridview.get().cast();
        if !ui_has(UI_MESSAGES) {
            msg_grid_validate();
            grid = msg_grid_adj.get().cast();
        }
        grid_clear(
            grid,
            *super::host::cmdline_row(),
            *super::host::rows(),
            0,
            *super::host::columns(),
            0,
        );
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
    // SAFETY: Emits UI `win_viewport` event on the main thread.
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
pub unsafe extern "C" fn reovim_window_help_buffer(b: *mut c_void) -> bool {
    // SAFETY: Caller passes a valid (or NULL) `buf_T*`.
    unsafe { bt_help(b) }
}
pub(crate) unsafe extern "C" fn reovim_window_send_position(p: *mut c_void) {
    // SAFETY: Caller passes a live `win_T*` with valid geometry and handle fields.
    unsafe {
        let Some(win_ref) = WindowRef::from_raw(p) else {
            return;
        };
        let wp = win_ref.as_ptr();
        ui_call_win_pos(
            i64::from(*at::<i32>(wp, super::GRID_HANDLE)),
            *at::<i32>(wp, crate::value::window::WIN_HANDLE),
            i64::from(*at::<i32>(wp, crate::value::window::WIN_ROW)),
            i64::from(*at::<i32>(wp, crate::value::window::WIN_COL)),
            i64::from(*at::<i32>(wp, crate::value::window::WIN_WIDTH)),
            i64::from(*at::<i32>(wp, crate::value::window::WIN_HEIGHT)),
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
    // SAFETY: Caller passes live `win_T*`, `WinConfig*`, and `ScreenGrid*` pointers.
    unsafe {
        let anchor = *at::<i32>(config, crate::value::window::CONFIG_ANCHOR);
        let anchor = cstr_as_string(
            *(&raw const float_anchor_str)
                .cast::<*const u8>()
                .add(anchor as usize),
        );
        let grid: *mut c_void = at(p, crate::value::window::WIN_GRID);
        ui_call_win_float_pos(
            i64::from(*at::<i32>(p, super::GRID_HANDLE)),
            *at::<i32>(p, crate::value::window::WIN_HANDLE),
            anchor,
            i64::from(*at::<i32>(g, super::SCREEN_HANDLE)),
            row,
            col,
            *at::<bool>(config, crate::value::window::CONFIG_MOUSE),
            i64::from(*at::<i32>(grid, super::GRID_ZINDEX)),
            i64::from(*at::<usize>(grid, super::GRID_COMP_INDEX) as i32),
            i64::from(*at::<i32>(p, crate::value::window::WIN_ROW)),
            i64::from(*at::<i32>(p, crate::value::window::WIN_COL)),
        );
    }
}
pub(crate) unsafe extern "C" fn reovim_window_send_external_position(grid: i32, win: i32) {
    // SAFETY: Emits UI `win_external_pos` event on the main thread.
    unsafe { ui_call_win_external_pos(i64::from(grid), win) }
}
pub(crate) unsafe extern "C" fn reovim_window_langmap_key(mut key: i32) -> i32 {
    // SAFETY: Reads main-thread langmap/input state globals; `langmap_mapchar` has 256 entries.
    unsafe {
        // LANGMAP_ADJUST(key, true)
        if **p_langmap.get().cast_const().cast::<*mut u8>() != 0
            && (*p_lrm.get().cast_const().cast::<i32>() != 0
                || if *vgetc_busy.get().cast_const().cast::<i32>() != 0 {
                    typebuf_maplen() == 0
                } else {
                    *KeyTyped.get().cast_const().cast::<bool>()
                })
            && *KeyStuffed.get().cast_const().cast::<i32>() == 0
            && key >= 0
        {
            key = if let Some(idx) = langmap_key_in_ascii_table(key) {
                i32::from(*langmap_mapchar.get().cast_const().cast::<u8>().add(idx))
            } else {
                langmap_adjust_mb(key)
            };
        }
        key
    }
}
pub(crate) unsafe extern "C" fn reovim_window_view_quickfix() {
    // SAFETY: Displays quickfix result on the main thread.
    unsafe { qf_view_result(true) }
}
pub(crate) unsafe extern "C" fn reovim_buffer_lookup(number: i32) -> *mut c_void {
    // SAFETY: `buffer_handles` is the main-thread global buffer handle map.
    unsafe { crate::maps::pmap_get_int(buffer_handles.get().cast(), number) }
}
pub unsafe extern "C" fn reovim_buffer_replace_home(b: *mut c_void, name: *mut u8) -> *mut u8 {
    // SAFETY: Caller passes a valid (or NULL) `buf_T*` and NUL-terminated path C string.
    unsafe { home_replace_save(b, name) }
}
pub(crate) unsafe extern "C" fn reovim_buffer_history_push(b: *mut c_void) {
    // SAFETY: Caller passes a live `buf_T*` whose `b_wininfo` is a `kvec_t` owned by `xmalloc`.
    unsafe {
        let Some(buf_ref) = BufferRef::from_raw(b) else {
            return;
        };
        let bp = buf_ref.as_ptr();
        // kv_pushp(buf->b_wininfo); the new slot is left for the caller.
        let size = at::<usize>(bp, crate::value::window::BUFFER_INFOS_SIZE);
        let capacity = at::<usize>(bp, super::BUFFER_INFOS_CAPACITY);
        let items = at::<*mut c_void>(bp, crate::value::window::BUFFER_INFOS_ITEMS);
        if *size == *capacity {
            *capacity = next_history_capacity(*capacity);
            *items = xrealloc(*items, size_of::<*mut c_void>() * *capacity);
        }
        *size += 1;
    }
}
pub(crate) unsafe extern "C" fn reovim_buffer_history_view(i: *mut c_void, w: *mut c_void) {
    // SAFETY: Caller passes live `wininfo_T*` and `win_T*` pointers.
    unsafe {
        let mark: *mut c_void = at(i, super::INFO_MARK);
        let view = crate::upcalls_l5_edit::reovim_upcall_l5e_m_view_make(
            w,
            *mark.cast::<crate::value::mbyte::Position>(),
        );
        *at::<crate::value::abi_types::MarkView>(mark, FMARK_VIEW) = view;
    }
}
pub unsafe extern "C" fn reovim_buffer_didset_options(w: *mut c_void, valid: bool) {
    // SAFETY: Caller passes a live `win_T*`.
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
    // SAFETY: Caller passes a valid `iconv_t` descriptor and valid buffer/length/out-pointers.
    unsafe {
        let result = iconv(fd, from, fromlen, to, tolen);
        *incomplete = *errno() == EINVAL;
        result
    }
}
pub(crate) unsafe extern "C" fn reovim_buffer_terminal_close(terminal: *mut *mut c_void) {
    // SAFETY: Caller passes a valid pointer to a `Terminal*` slot.
    unsafe { terminal_close(terminal, -1) }
}
pub(crate) unsafe extern "C" fn reovim_buffer_chdir_file(name: *mut u8) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated file path C string.
    unsafe { vim_chdirfile(name, CD_CAUSE_AUTO) }
}
pub(crate) unsafe extern "C" fn reovim_buffer_resolve_shortcut(name: *mut u8) -> *mut u8 {
    #[cfg(windows)]
    // SAFETY: Caller passes a valid NUL-terminated path C string.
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
    // SAFETY: Caller passes a live `win_T*`.
    unsafe { check_arg_idx(window) }
}
pub unsafe extern "C" fn reovim_buffer_prep_buffer(context: *mut c_void, buffer: *mut c_void) {
    // SAFETY: Caller passes valid `aco_save_T*` and `buf_T*` pointers.
    unsafe { aucmd_prepbuf(context, buffer) }
}
pub unsafe extern "C" fn reovim_buffer_restore_buffer(context: *mut c_void) {
    // SAFETY: Caller passes a valid `aco_save_T*` prepared by `aucmd_prepbuf`.
    unsafe { aucmd_restbuf(context) }
}
pub unsafe extern "C" fn reovim_buffer_get_line(buffer: *mut c_void, line: i32) -> *mut u8 {
    // SAFETY: Caller passes a live `buf_T*` and valid 1-based line number.
    unsafe { ml_get_buf(buffer, line) }
}
pub unsafe extern "C" fn reovim_buffer_get_line_len(buffer: *mut c_void, line: i32) -> i32 {
    // SAFETY: Caller passes a live `buf_T*` and valid 1-based line number.
    unsafe { ml_get_buf_len(buffer, line) }
}
pub(crate) unsafe extern "C" fn reovim_buffer_builder_extend(
    builder: *mut c_void,
    count: usize,
) -> *mut u8 {
    // SAFETY: Caller passes a valid `StringBuilder` (`kvec_t(char)`) owned by `xmalloc`.
    unsafe {
        let size = at::<usize>(builder, KV_SIZE);
        let capacity = at::<usize>(builder, KV_CAPACITY);
        let items = at::<*mut u8>(builder, KV_ITEMS);
        let old = *size;
        if let Some(new_cap) = next_builder_capacity(*capacity, old, count) {
            *capacity = new_cap;
            *items = xrealloc((*items).cast(), new_cap).cast();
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
    // SAFETY: Caller passes valid path C strings (or NULL) and `exarg_T*` pointer.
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
    // SAFETY: Caller passes a valid `FileInfo*`.
    unsafe { time_differs(info, seconds, ns) }
}
pub(crate) unsafe extern "C" fn reovim_buffer_file_pattern(
    pattern: *const u8,
    end: *const u8,
) -> *mut u8 {
    // SAFETY: Caller passes valid `pattern..end` byte range pointers.
    unsafe { file_pat_to_reg_pat(pattern, end, ptr::null_mut(), 0) }
}
pub unsafe extern "C" fn reovim_buffer_apply_event(
    event: i32,
    name: *mut u8,
    buffer: *mut c_void,
) -> bool {
    // SAFETY: Caller passes a valid (or NULL) `name` C string and `buf_T*`.
    unsafe { apply_autocmds(event, name, name, false, buffer) }
}
pub(crate) unsafe extern "C" fn reovim_buffer_unregister(number: i32) {
    // SAFETY: `buffer_handles` is the main-thread global buffer handle map.
    unsafe {
        map_del_int_ptr_t(buffer_handles.get().cast(), number, ptr::null_mut());
    }
}
pub(crate) unsafe extern "C" fn reovim_buffer_remove_local_autocommands(buffer: *mut c_void) {
    // SAFETY: Caller passes a live `buf_T*`.
    unsafe { aubuflocal_remove(buffer) }
}
pub(crate) unsafe extern "C" fn reovim_buffer_fix_filename_case(name: *mut u8) {
    if CASE_INSENSITIVE_FILENAME {
        // SAFETY: Caller passes a valid mutable NUL-terminated path C string.
        unsafe { path_fix_case(name) }
    }
}
pub(crate) unsafe extern "C" fn reovim_buffer_may_end_visual() -> bool {
    #[cfg(feature = "exitfree")]
    {
        !entered_free_all_mem.load(core::sync::atomic::Ordering::Acquire)
    }
    #[cfg(not(feature = "exitfree"))]
    true
}
pub(crate) unsafe extern "C" fn reovim_buffer_check_timestamp(buffer: *mut c_void) {
    // SAFETY: Caller passes a live `buf_T*`.
    unsafe {
        buf_check_timestamp(buffer);
    }
}
pub(crate) unsafe extern "C" fn reovim_buffer_keymap_init() {
    // SAFETY: Initializes buffer keymap state on the main thread.
    unsafe {
        keymap_init();
    }
}
pub(crate) unsafe extern "C" fn reovim_buffer_parse_spell_language(window: *mut c_void) {
    // SAFETY: Caller passes a live `win_T*`.
    unsafe {
        parse_spelllang(window);
    }
}
pub unsafe extern "C" fn reovim_buffer_current_time() -> i64 {
    // SAFETY: `time(NULL)` has no memory preconditions.
    unsafe { time(ptr::null_mut()) }
}
pub(crate) unsafe extern "C" fn reovim_buffer_recover() {
    // SAFETY: Runs swap-file recovery on the main thread.
    unsafe { ml_recover(false) }
}
pub(crate) unsafe extern "C" fn reovim_buffer_prepare_read_arguments(
    args: *mut c_void,
    buffer: *mut c_void,
) {
    // SAFETY: Caller passes valid `exarg_T*` and `buf_T*` pointers.
    unsafe { prep_exarg(args, buffer) }
}
pub unsafe extern "C" fn reovim_buffer_open_memline(buffer: *mut c_void) -> i32 {
    // SAFETY: Caller passes a live `buf_T*`.
    unsafe { ml_open(buffer) }
}
pub(crate) unsafe extern "C" fn reovim_buffer_allocation_error(fatal: bool) {
    // SAFETY: Emits translated allocation error message and exits on fatal OOM on main thread.
    unsafe {
        if fatal {
            emsg(reovim_text_gettext(
                c"E82: Cannot allocate any buffer, exiting..."
                    .as_ptr()
                    .cast(),
            ));
            *v_dying.get().cast::<i32>() = 2;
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
pub unsafe extern "C" fn reovim_buffer_autowrite(buffer: *mut c_void) -> i32 {
    // SAFETY: Caller passes a live `buf_T*`.
    unsafe { autowrite(buffer, false) }
}
pub unsafe extern "C" fn reovim_buffer_messages_ui() -> bool {
    // SAFETY: Queries UI capability flag on the main thread.
    unsafe { ui_has(UI_MESSAGES) }
}
pub unsafe extern "C" fn reovim_buffer_terminal_running(terminal: *mut c_void) -> bool {
    // SAFETY: Caller passes a valid (or NULL) `Terminal*`.
    unsafe { terminal_running(terminal) }
}
pub(crate) unsafe extern "C" fn reovim_buffer_list_format_time(
    text: *mut u8,
    size: usize,
    used: i64,
) {
    // SAFETY: Caller passes a writable `text` buffer of at least `size` bytes.
    unsafe { undo_fmt_time(text, size, used) }
}
pub(crate) unsafe extern "C" fn reovim_write_busy_message(buffer: *mut c_void, name: *mut u8) {
    // SAFETY: Caller passes a live `buf_T*` and valid NUL-terminated path C string.
    unsafe { filemess(buffer, name, c"".as_ptr().cast_mut().cast()) }
}
pub(crate) unsafe extern "C" fn reovim_write_need_conversion(encoding: *mut u8) -> bool {
    // SAFETY: Caller passes a valid NUL-terminated encoding name C string.
    unsafe { need_conversion(encoding) }
}
pub(crate) unsafe extern "C" fn reovim_write_iconv_close(descriptor: *mut c_void) {
    // SAFETY: Caller passes a valid `iconv_t` descriptor.
    unsafe {
        iconv_close(descriptor);
    }
}
pub(crate) unsafe extern "C" fn reovim_write_quoted_name(
    size: usize,
    buffer: *mut c_void,
    name: *mut u8,
) {
    // SAFETY: Caller passes a live `buf_T*` and valid NUL-terminated path C string.
    unsafe { add_quoted_fname(super::IO_BUFFER, size, buffer, name) }
}
pub(crate) unsafe extern "C" fn reovim_write_message_counts(space: bool, lines: i32, chars: i64) {
    // SAFETY: Appends line/char counts to the main-thread `IObuff` message buffer.
    unsafe { msg_add_lines(i32::from(space), lines, chars) }
}
pub(crate) unsafe extern "C" fn reovim_write_store_file_info(
    buffer: *mut c_void,
    info: *mut c_void,
) {
    // SAFETY: Caller passes live `buf_T*` and `FileInfo*` pointers.
    unsafe { buf_store_file_info(buffer, info) }
}

/// The ported callbacks in eval/window.c source order, for tests/eval_retired_window_verify.py.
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
// SAFETY: Function pointers in `SyncCallbacks` are immutable static code addresses.
unsafe impl Sync for SyncCallbacks {}

unsafe fn errno() -> *mut i32 {
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "freebsd"))]
    // SAFETY: `__error()` returns the thread-local `errno` pointer on Apple/BSD targets.
    unsafe {
        __error()
    }
    #[cfg(any(target_os = "linux", target_os = "android"))]
    // SAFETY: `__errno_location()` returns the thread-local `errno` pointer on Linux/Android.
    unsafe {
        __errno_location()
    }
}

// The functions eval/window.c exported, bound to this host.

macro_rules! entry {
    ($($c_name:ident => $kernel:ident ($($arg:ident: $ty:ty),*) -> $ret:ty;)*) => {$(
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $c_name($($arg: $ty),*) -> $ret {
            // SAFETY: ABI shim forwarding validated C arguments to the Rust kernel.
            unsafe { super::$kernel($($arg),*) }
        }
    )*};
}
macro_rules! builtins {
    ($($c_name:ident => $kernel:ident;)*) => {$(
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $c_name(a: *mut Value, r: *mut Value, d: *mut c_void) {
            // SAFETY: ABI shim forwarding Vimscript builtin arguments to the Rust kernel.
            unsafe { super::$kernel(a, r, d) }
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
#[cfg(feature = "exitfree")]
use crate::startup::shutdown::exitfree::entered_free_all_mem;
use crate::upcalls_l2_storage::reovim_upcall_l2s_bt_help as bt_help;
unsafe fn map_del_int_ptr_t(map: *mut Map, key: i32, key_alloc: *mut i32) -> *mut c_void {
    // SAFETY: Caller passes a live `Map*` and optional `key_alloc` out-pointer.
    unsafe { crate::foundations::map_retired::int_key::v_ptr::map_del(map.cast(), key, key_alloc) }
}
use crate::message::reovim_msg_grid_validate as msg_grid_validate;
unsafe fn cstr_as_string(text: *const u8) -> ApiString {
    // SAFETY: Caller passes a valid NUL-terminated C string (or NULL).
    let s = unsafe { crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_cstr_as_string(text) };
    ApiString {
        data: s.data,
        size: s.size,
    }
}
use crate::allocation::{xfree, xrealloc};
use crate::autocmd::retired::{
    apply_autocmds, aubuflocal_remove, block_autocmds, event_ignored, has_event, is_aucmd_win,
    unblock_autocmds,
};
#[cfg(windows)]
use crate::filesystem::windows_links::os_resolve_shortcut;
use crate::message::emsg;
pub use crate::message::reovim_msg_puts as msg_puts;
pub use crate::message::reovim_msg_start as msg_start;
use crate::options::option_retired::c_didset_window_options as didset_window_options;
use crate::paths::file_search::do_autocmd_dirchanged;
pub(crate) use crate::paths::file_search::grab_file_name;
pub use crate::paths::retired::entry_fix_fname as fix_fname;
use crate::paths::retired::{entry_path_fix_case as path_fix_case, entry_pathcmp as pathcmp};
use crate::upcalls_l2::{
    reovim_upcall_l2_add_quoted_fname as add_quoted_fname,
    reovim_upcall_l2_buf_check_timestamp as buf_check_timestamp,
    reovim_upcall_l2_diff_clear as diff_clear,
    reovim_upcall_l2_file_pat_to_reg_pat as file_pat_to_reg_pat,
    reovim_upcall_l2_has_folding as hasFolding, reovim_upcall_l2_msg_add_lines as msg_add_lines,
    reovim_upcall_l2_need_conversion as need_conversion,
    reovim_upcall_l2_shorten_fnames as shorten_fnames,
    reovim_upcall_l2_time_differs as time_differs,
};
pub(crate) use crate::upcalls_l2::{
    reovim_upcall_l2_diffopt_closeoff as diffopt_closeoff,
    reovim_upcall_l2_diffopt_hiddenoff as diffopt_hiddenoff,
    reovim_upcall_l2_get_fio_flags as get_fio_flags, reovim_upcall_l2_modname as modname,
    reovim_upcall_l2_msg_add_fileformat as msg_add_fileformat,
    reovim_upcall_l2_vim_rename as vim_rename, reovim_upcall_l2_vim_tempname as vim_tempname,
};
use crate::upcalls_l2_storage::{
    reovim_upcall_l2s_buf_is_changed as bufIsChanged, reovim_upcall_l2s_ml_get_buf as ml_get_buf,
    reovim_upcall_l2s_ml_get_buf_len as ml_get_buf_len, reovim_upcall_l2s_ml_open as ml_open,
    reovim_upcall_l2s_ml_recover as ml_recover, reovim_upcall_l2s_undo_fmt_time as undo_fmt_time,
};
use crate::upcalls_l3::{
    reovim_upcall_l3_parse_spelllang as parse_spelllang,
    reovim_upcall_l3_qf_view_result as qf_view_result,
    reovim_upcall_l3_tagstack_clear_entry as tagstack_clear_entry,
};
pub use crate::upcalls_l4_eval::reovim_upcall_l4e_text_locked_msg as text_locked_msg;
use crate::upcalls_l4_eval::{
    reovim_upcall_l4e_alist_unlink as alist_unlink, reovim_upcall_l4e_autowrite as autowrite,
    reovim_upcall_l4e_check_arg_idx as check_arg_idx,
};
pub(crate) use crate::upcalls_l4_eval::{
    reovim_upcall_l4e_e_execute_common as execute_common,
    reovim_upcall_l4e_get_local_additions as get_local_additions,
};
use crate::upcalls_l5_input::{
    reovim_upcall_l5i_buf_typebuf_maplen as typebuf_maplen,
    reovim_upcall_l5i_dig_keymap_init as keymap_init,
    reovim_upcall_l5i_map_langmap_adjust_mb as langmap_adjust_mb,
    reovim_upcall_l5i_st_virtual_active as virtual_active,
};
pub use crate::upcalls_l5_input::{
    reovim_upcall_l5i_nm_end_visual_mode as end_visual_mode,
    reovim_upcall_l5i_nm_reset_visual_and_resel as reset_VIsual_and_resel,
};
pub(crate) use crate::upcalls_l6_api::{
    reovim_upcall_l6a_reovim_api_indirect_reovim_window_find_api_window as reovim_api_indirect_reovim_window_find_api_window,
    reovim_upcall_l6a_reovim_api_indirect_reovim_window_try_enter as reovim_api_indirect_reovim_window_try_enter,
};
use crate::upcalls_l6_grid::reovim_upcall_l6g_terminal_check_size as terminal_check_size;
use crate::upcalls_l6_screen::{
    reovim_upcall_l6s_redraw_all_later as redraw_all_later,
    reovim_upcall_l6s_redraw_later as redraw_later,
    reovim_upcall_l6s_redraw_winline as redrawWinline,
};
use crate::upcalls_l6_ui::reovim_upcall_l6u_has as ui_has;

pub(crate) unsafe extern "C" fn reovim_api_indirect_reovim_window_create_preview_buffer(
    a0: *mut c_void,
) -> i32 {
    // SAFETY: Caller passes a valid `Error*` pointer.
    unsafe {
        crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_window_create_preview_buffer(a0.cast())
    }
}
pub(crate) unsafe extern "C" fn reovim_api_indirect_reovim_window_find_for_float(
    a0: i32,
    a1: *mut c_void,
) -> *mut c_void {
    // SAFETY: Caller passes a window handle and valid `Error*` pointer.
    unsafe {
        crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_window_find_for_float(
            a0,
            a1.cast(),
        )
    }
}
pub(crate) unsafe extern "C" fn reovim_api_indirect_reovim_window_find_preview_buffer(
    a0: i32,
    a1: *mut c_void,
) -> *mut c_void {
    // SAFETY: Caller passes a buffer handle and valid `Error*` pointer.
    unsafe {
        crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_window_find_preview_buffer(a0, a1.cast())
    }
}
pub(crate) unsafe extern "C" fn reovim_api_indirect_reovim_window_float_error(
    a0: *mut c_void,
    a1: bool,
) {
    // SAFETY: Caller passes a valid `Error*` pointer.
    unsafe {
        crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_window_float_error(
            a0.cast(),
            a1,
        )
    }
}
pub(crate) unsafe extern "C" fn reovim_api_indirect_reovim_window_switch_error(
    a0: *mut c_void,
    a1: i32,
) {
    // SAFETY: Caller passes a valid `Error*` pointer.
    unsafe {
        crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_window_switch_error(
            a0.cast(),
            a1,
        )
    }
}
pub(crate) unsafe extern "C" fn reovim_api_indirect_reovim_window_try_leave(
    a0: *mut c_void,
    a1: *mut c_void,
) {
    // SAFETY: Caller passes valid `TryEnterState*` and `Error*` pointers.
    unsafe {
        crate::upcalls_l6_api::reovim_upcall_l6a_reovim_api_indirect_reovim_window_try_leave(
            a0,
            a1.cast(),
        )
    }
}
unsafe extern "C" fn grid_clear(a0: *mut c_void, a1: i32, a2: i32, a3: i32, a4: i32, a5: i32) {
    // SAFETY: Caller passes a live `ScreenGrid*` and valid clear bounds.
    unsafe { crate::upcalls_l6_grid::reovim_upcall_l6g_grid_clear(a0.cast(), a1, a2, a3, a4, a5) }
}
unsafe extern "C" fn aucmd_prepbuf(a0: *mut c_void, a1: *mut c_void) {
    // SAFETY: Caller passes valid `aco_save_T*` and `buf_T*` pointers.
    unsafe { crate::autocmd::retired::aucmd_prepbuf(a0.cast(), a1) }
}
unsafe extern "C" fn aucmd_restbuf(a0: *mut c_void) {
    // SAFETY: Caller passes a valid `aco_save_T*` prepared by `aucmd_prepbuf`.
    unsafe { crate::autocmd::retired::aucmd_restbuf(a0.cast()) }
}
unsafe extern "C" fn terminal_running(a0: *const c_void) -> bool {
    // SAFETY: Caller passes a valid (or NULL) `Terminal*`.
    unsafe { crate::upcalls_l6_grid::reovim_upcall_l6g_terminal_running(a0.cast_mut().cast()) }
}
unsafe extern "C" fn set_bufref(a0: *mut c_void, a1: *mut c_void) {
    // SAFETY: Caller passes a writable `bufref_T*` and valid (or NULL) `buf_T*`.
    unsafe { crate::upcalls_l2_storage::reovim_upcall_l2s_set_bufref(a0.cast(), a1) }
}
unsafe extern "C" fn home_replace_save(a0: *mut c_void, a1: *const u8) -> *mut u8 {
    // SAFETY: Caller passes a valid (or NULL) `buf_T*` and NUL-terminated path C string.
    unsafe { crate::environment::home::home_replace_save_c(a0.cast_const().cast(), a1) }
}
unsafe extern "C" fn terminal_close(a0: *mut *mut c_void, a1: i32) {
    // SAFETY: Caller passes a valid pointer to a `Terminal*` slot.
    unsafe { crate::upcalls_l6_grid::reovim_upcall_l6g_terminal_close(a0.cast(), a1) }
}
unsafe extern "C" fn vim_chdirfile(a0: *mut u8, a1: i32) -> i32 {
    // SAFETY: Caller passes a valid NUL-terminated path C string.
    unsafe { crate::paths::file_search::vim_chdirfile(a0.cast_const().cast(), a1) }
}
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
    // SAFETY: caller upholds `readfile` FFI pointer and flag preconditions.
    unsafe { crate::upcalls_l2::reovim_upcall_l2_readfile(a0, a1, a2, a3, a4, a5.cast(), a6, a7) }
}
unsafe extern "C" fn prep_exarg(a0: *mut c_void, a1: *const c_void) {
    // SAFETY: Caller passes valid `exarg_T*` and `buf_T*` pointers.
    unsafe { crate::upcalls_l2::reovim_upcall_l2_prep_exarg(a0.cast(), a1) }
}
unsafe extern "C" fn reovim_text_gettext(a0: *const u8) -> *const u8 {
    // SAFETY: Caller passes a valid NUL-terminated message C string.
    unsafe {
        crate::text::strings_retired::reovim_text_gettext(a0)
            .cast_const()
            .cast()
    }
}
unsafe extern "C" fn filemess(a0: *mut c_void, a1: *mut u8, a2: *mut u8) {
    // SAFETY: Caller passes a live `buf_T*` and valid NUL-terminated C strings.
    unsafe {
        crate::upcalls_l2::reovim_upcall_l2_filemess(
            a0,
            a1.cast_const().cast(),
            a2.cast_const().cast(),
        )
    }
}
unsafe extern "C" fn buf_store_file_info(a0: *mut c_void, a1: *mut c_void) {
    // SAFETY: Caller passes live `buf_T*` and `FileInfo*` pointers.
    unsafe { crate::upcalls_l2::reovim_upcall_l2_buf_store_file_info(a0, a1.cast_const()) }
}
pub(crate) unsafe extern "C" fn set_rw_fname(a0: *mut u8, a1: *mut u8) -> i32 {
    // SAFETY: Caller passes valid NUL-terminated filename C strings.
    unsafe {
        crate::upcalls_l2::reovim_upcall_l2_set_rw_fname(
            a0.cast_const().cast(),
            a1.cast_const().cast(),
        )
    }
}

pub mod host_fns {
    use super::*;
    #[inline(always)]
    pub const fn win_cursor() -> usize {
        crate::value::window::WIN_CURSOR
    }
    #[inline(always)]
    pub fn current_win() -> *mut *mut c_void {
        super::curwin.get().cast()
    }
    #[inline(always)]
    pub fn first_win() -> *mut *mut c_void {
        super::firstwin.get().cast()
    }
    #[inline(always)]
    pub fn last_win() -> *mut *mut c_void {
        super::lastwin.get().cast()
    }
    #[inline(always)]
    pub fn prev_win() -> *mut *mut c_void {
        super::prevwin.get().cast()
    }
    #[inline(always)]
    pub fn current_tab() -> *mut *mut c_void {
        super::curtab.get().cast()
    }
    #[inline(always)]
    pub fn first_tab() -> *mut *mut c_void {
        super::first_tabpage.get().cast()
    }
    #[inline(always)]
    pub fn current_buf() -> *mut *mut c_void {
        super::curbuf.get().cast()
    }
    #[inline(always)]
    pub fn command_win() -> *mut *mut c_void {
        super::cmdwin_win.get().cast()
    }
    #[inline(always)]
    pub fn visual_active() -> *mut bool {
        super::VIsual_active.get().cast()
    }
    #[inline(always)]
    pub fn acd() -> *const i32 {
        super::p_acd.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn visual() -> *mut crate::value::mbyte::Position {
        super::VIsual.get().cast()
    }
    #[inline(always)]
    pub fn cmdwin_type() -> *const i32 {
        super::cmdwin_type.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn topframe() -> *mut *mut c_void {
        super::topframe.get().cast()
    }
    #[inline(always)]
    pub fn min_height() -> *const i64 {
        super::p_wmh.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn command_height() -> *const i64 {
        super::p_ch.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn last_status() -> *const i64 {
        super::p_ls.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn rows() -> *const i32 {
        super::Rows.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn winbar() -> *const *mut u8 {
        super::p_wbr.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn columns() -> *const i32 {
        super::Columns.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn cmdline_row() -> *mut i32 {
        super::cmdline_row.get().cast()
    }
    #[inline(always)]
    pub fn redraw_cmdline() -> *mut bool {
        super::redraw_cmdline.get().cast()
    }
    #[inline(always)]
    pub fn split_below() -> *const i32 {
        super::p_sb.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn split_right() -> *const i32 {
        super::p_spr.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn lastused_tab() -> *mut *mut c_void {
        super::lastused_tabpage.get().cast()
    }
    #[inline(always)]
    pub fn tab_move_disallowed() -> *const i32 {
        super::tabpage_move_disallowed.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn redraw_tabline() -> *mut bool {
        super::redraw_tabline.get().cast()
    }
    #[inline(always)]
    pub fn skip_cursor_fix() -> *const bool {
        super::skip_win_fix_cursor.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn skip_update_topline() -> *mut bool {
        super::skip_update_topline.get().cast()
    }
    #[inline(always)]
    pub fn msg_scrolled() -> *const i32 {
        super::msg_scrolled.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn tab_max() -> *const i64 {
        super::p_tpm.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn restart_edit() -> *mut i32 {
        super::restart_edit.get().cast()
    }
    #[inline(always)]
    pub fn mode_displayed() -> *const bool {
        super::mode_displayed.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn diff_scrollbind() -> *mut bool {
        super::diff_need_scrollbind.get().cast()
    }
    #[inline(always)]
    pub fn cmdline_win() -> *mut *mut c_void {
        super::cmdline_win.get().cast()
    }
    #[inline(always)]
    pub fn window_option() -> *mut i64 {
        super::p_window.get().cast()
    }
    #[inline(always)]
    pub fn equal_always() -> *const i32 {
        super::p_ea.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn split_modifiers() -> *const i32 {
        super::cmdmod
            .get()
            .cast_const()
            .wrapping_byte_add(CMOD_SPLIT)
            .cast()
    }
    #[inline(always)]
    pub fn first_buffer() -> *mut *mut c_void {
        super::firstbuf.get().cast()
    }
    #[inline(always)]
    pub fn cmdwin_old_win() -> *mut *mut c_void {
        super::cmdwin_old_curwin.get().cast()
    }
    #[inline(always)]
    pub fn cmdwin_result() -> *mut i32 {
        super::cmdwin_result.get().cast()
    }
    #[inline(always)]
    pub fn switchbuf_flags() -> *const u32 {
        super::swb_flags.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn tab_modifier() -> *mut i32 {
        super::cmdmod.get().wrapping_byte_add(CMOD_TAB).cast()
    }
    #[inline(always)]
    pub fn redrawing_disabled() -> *mut i32 {
        super::RedrawingDisabled.get().cast()
    }
    #[inline(always)]
    pub fn cmdwin_buffer() -> *mut *mut c_void {
        super::cmdwin_buf.get().cast()
    }
    #[inline(always)]
    pub(crate) fn autocmd_busy() -> *const bool {
        super::autocmd_busy.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn message_row() -> *mut i32 {
        super::msg_row.get().cast()
    }
    #[inline(always)]
    pub fn ruler() -> *const i32 {
        super::p_ru.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn empty_option() -> *mut u8 {
        super::empty_string_option.get().cast()
    }
    #[inline(always)]
    pub fn tag_preview() -> *mut i32 {
        super::g_do_tagpreview.get().cast()
    }
    #[inline(always)]
    pub fn postponed_split() -> *mut i32 {
        super::postponed_split.get().cast()
    }
    #[inline(always)]
    pub fn mouse_row() -> *const i32 {
        super::mouse_row.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn mouse_col() -> *const i32 {
        super::mouse_col.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn start_of_line() -> *const i32 {
        super::p_sol.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn readonly_mode() -> *const bool {
        super::readonlymode.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn message_scroll() -> *mut i32 {
        super::msg_scroll.get().cast()
    }
    #[inline(always)]
    pub fn message_silent() -> *mut i32 {
        super::msg_silent.get().cast()
    }
    #[inline(always)]
    pub fn file_ignore_case() -> *const i32 {
        super::p_fic.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn need_fileinfo() -> *mut bool {
        super::need_fileinfo.get().cast()
    }
    #[inline(always)]
    pub fn visual_reselect() -> *mut i32 {
        super::VIsual_reselect.get().cast()
    }
    #[inline(always)]
    pub(crate) fn swap_action() -> *mut i32 {
        super::swap_exists_action.get().cast()
    }
    #[inline(always)]
    pub fn buffer_interrupt() -> *const bool {
        super::got_int.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn buffer_cpoptions() -> *mut *mut u8 {
        super::p_cpo.get().cast()
    }
    #[inline(always)]
    pub fn no_wait_return() -> *mut i32 {
        super::no_wait_return.get().cast()
    }
    #[inline(always)]
    pub fn buffer_no_enter() -> *mut i32 {
        super::autocmd_no_enter.get().cast()
    }
    #[inline(always)]
    pub fn buffer_no_leave() -> *mut i32 {
        super::autocmd_no_leave.get().cast()
    }
    #[inline(always)]
    pub fn message_wait_return() -> *const bool {
        super::need_wait_return.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn message_column() -> *const i32 {
        super::msg_col.get().cast_const().cast()
    }
    #[inline(always)]
    pub(crate) fn ex_no_reprint() -> *mut bool {
        super::ex_no_reprint.get().cast()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_event_and_dirchanged_scope_helpers() {
        assert_eq!(window_resize_event_id(true), super::super::EVENT_WINRESIZED);
        assert_eq!(
            window_resize_event_id(false),
            super::super::EVENT_WINSCROLLED
        );
        assert_eq!(dirchanged_scope(0), CD_SCOPE_WINDOW);
        assert_eq!(dirchanged_scope(1), CD_SCOPE_TABPAGE);
        assert_eq!(dirchanged_scope(2), CD_SCOPE_GLOBAL);
        assert_eq!(dirchanged_scope(-1), CD_SCOPE_GLOBAL);
    }

    #[test]
    fn kvec_growth_and_langmap_helpers() {
        assert_eq!(next_history_capacity(0), 8);
        assert_eq!(next_history_capacity(8), 16);
        assert_eq!(next_history_capacity(16), 32);

        assert_eq!(next_builder_capacity(0, 0, 0), None);
        assert_eq!(next_builder_capacity(16, 10, 6), None);
        assert_eq!(next_builder_capacity(0, 0, 1), Some(1));
        assert_eq!(next_builder_capacity(0, 0, 5), Some(8));
        assert_eq!(next_builder_capacity(8, 6, 5), Some(16));

        assert_eq!(langmap_key_in_ascii_table(-1), None);
        assert_eq!(langmap_key_in_ascii_table(0), Some(0));
        assert_eq!(langmap_key_in_ascii_table(255), Some(255));
        assert_eq!(langmap_key_in_ascii_table(256), None);
    }
}
