//! Retired `eval/window.c` (REOVIM_RUST_CORE): the `reovim_window_host` table, the 74 static
//! C callbacks it named (ported below in source order), and the 42 window builtins and helpers
//! the file exported, which now call the Rust kernels directly with this host.
#![allow(non_upper_case_globals, non_snake_case, clippy::missing_safety_doc)]

use super::{List, SwitchWin, Value};
pub use crate::ffi::libc_ext::{iconv, iconv_close, time};
pub use crate::maps::{Map, Set, reovim_set_destroy};
use crate::script::api_object::ApiString;
pub use crate::upcalls_features::{
    reovim_upcall_feat_qf_copy_loclist_stack as copy_loclist_stack,
    reovim_upcall_feat_qf_free_all as qf_free_all,
};
pub use crate::upcalls_l6_ui::{
    reovim_upcall_l6u_c_win_external_pos as ui_call_win_external_pos,
    reovim_upcall_l6u_c_win_float_pos as ui_call_win_float_pos,
    reovim_upcall_l6u_c_win_hide as ui_call_win_hide,
    reovim_upcall_l6u_c_win_pos as ui_call_win_pos,
    reovim_upcall_l6u_c_win_viewport as ui_call_win_viewport,
    reovim_upcall_l6u_c_win_viewport_margins as ui_call_win_viewport_margins,
};
use core::{
    ffi::c_void,
    mem::{offset_of, size_of},
    ptr,
};
use reovim_base::typed_refs::{
    LiveBufferMut, LiveFMark, LiveScreenGrid, LiveWindow, WindowRef, buf, fmark, screen_grid, win,
    win_config, wininfo,
};

/// C-compatible header of `cmdmod_T` (`cmod_flags`, `cmod_split`, `cmod_tab`).
#[repr(C)]
pub(crate) struct CmdModHeader {
    pub cmod_flags: i32,
    pub cmod_split: i32,
    pub cmod_tab: i32,
}

/// C-compatible layout of `kvec_t(T)` (`size`, `capacity`, `items`), used for
/// `aucmd_win_vec`, `StringBuilder`, and `buf_T.b_wininfo`.
#[repr(C)]
pub(crate) struct KVec<T> {
    pub size: usize,
    pub capacity: usize,
    pub items: *mut T,
}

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
    offset_of!(CmdModHeader, cmod_flags),
    offset_of!(CmdModHeader, cmod_split),
    offset_of!(CmdModHeader, cmod_tab),
    offset_of!(KVec<*mut c_void>, size),
    offset_of!(KVec<*mut c_void>, capacity),
    offset_of!(KVec<*mut c_void>, items),
    win::P_EIW.offset(),
    win::NS_SET.offset(),
    size_of::<Set>(),
    fmark::VIEW.offset(),
    size_of::<MarkView>(),
    size_of::<Pos>(),
    size_of::<crate::value::abi_types::Config>(),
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
    (offset_of!(crate::value::abi_types::Config, bufpos)
        + offset_of!(crate::value::abi_types::LinePosition, line)) as i64,
    offset_of!(crate::value::abi_types::Config, focusable) as i64,
    offset_of!(crate::value::abi_types::Config, mouse) as i64,
    offset_of!(crate::value::abi_types::Config, zindex) as i64,
    offset_of!(crate::value::abi_types::Config, cmdline_offset) as i64,
];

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

#[inline]
fn float_anchor_cstr(anchor_idx: i32) -> &'static core::ffi::CStr {
    match anchor_idx {
        0 => c"NW",
        1 => c"NE",
        2 => c"SW",
        3 => c"SE",
        _ => c"NW",
    }
}

// The 74 static callbacks of eval/window.c, in source order.

pub use crate::autocmd::retired::is_aucmd_win as reovim_window_aucmd;
pub extern "C" fn reovim_window_block(block: bool) {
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
pub(crate) fn reovim_window_event_ignored(live_win: LiveWindow<'_>, resize: bool) -> bool {
    let eiw = live_win.read(win::P_EIW);
    // SAFETY: `live_win` is a live `win_T` whose `w_p_eiw` field is a valid NUL-terminated C string.
    unsafe { event_ignored(window_resize_event_id(resize), eiw) }
}
pub use hasFolding as reovim_window_folding;
pub unsafe extern "C" fn reovim_window_terminal_size(terminal: *mut c_void) {
    // SAFETY: Caller passes a valid `Terminal*`.
    unsafe { terminal_check_size(terminal) }
}
pub(crate) fn reovim_window_viewport_margins(live_win: LiveWindow<'_>) {
    // SAFETY: `live_win` is a live `win_T` with valid border adjustment and handle fields.
    unsafe {
        if ui_has(UI_MULTIGRID) {
            let adj = live_win.read(win::BORDER_ADJ);
            ui_call_win_viewport_margins(
                i64::from(live_win.read(win::GRID_HANDLE)),
                live_win.read(win::HANDLE),
                i64::from(live_win.read(win::ROW_OFFSET)),
                i64::from(adj[2]),
                i64::from(live_win.read(win::COL_OFFSET)),
                i64::from(adj[1]),
            );
        }
    }
}
pub(crate) use redrawWinline as reovim_window_redraw_line;
pub(crate) fn reovim_window_diff_clear(live_tab: Option<reovim_base::typed_refs::LiveTabpage<'_>>) {
    let tab = live_tab.map_or(
        ptr::null_mut(),
        reovim_base::typed_refs::LiveTabpage::as_ptr,
    );
    // SAFETY: `tab` is null or a live `tabpage_T*` on the editor main thread.
    unsafe { diff_clear(tab) }
}
pub(crate) extern "C" fn reovim_window_hide_grid(grid: i32) {
    // SAFETY: Emits UI `win_hide` event on the main thread.
    unsafe { ui_call_win_hide(i64::from(grid)) }
}
pub use crate::autocmd::retired::has_event as reovim_window_has_event;
pub use crate::upcalls_l2_storage::reovim_upcall_l2s_buf_is_changed as reovim_window_buffer_changed;
pub(crate) use copy_loclist_stack as reovim_window_copy_loclist;
pub use set_bufref as reovim_window_set_buffer_ref;
pub(crate) fn reovim_window_path_compare(a: &core::ffi::CStr, b: &core::ffi::CStr) -> i32 {
    // SAFETY: `a` and `b` are valid NUL-terminated path C strings on the editor main thread.
    unsafe { pathcmp(a.as_ptr().cast(), b.as_ptr().cast(), -1) }
}
pub(crate) fn reovim_window_dirchanged(dir: &core::ffi::CStr, scope: i32, pre: bool) {
    let scope = dirchanged_scope(scope);
    // SAFETY: `dir` is a valid NUL-terminated directory C string on the editor main thread.
    unsafe { do_autocmd_dirchanged(dir.as_ptr().cast_mut().cast(), scope, CD_CAUSE_WINDOW, pre) }
}
pub extern "C" fn reovim_window_shorten_names() {
    // SAFETY: Shortens buffer filenames on the main thread.
    unsafe { shorten_fnames(1) }
}
pub(crate) extern "C" fn reovim_window_destroy_aucmd_vec() {
    // SAFETY: `aucmd_win_vec` is a main-thread `KVec` whose `items` buffer is owned by `xmalloc`.
    unsafe {
        let vec = &mut *aucmd_win_vec.get().cast::<KVec<*mut c_void>>();
        xfree(vec.items.cast());
        vec.size = 0;
        vec.capacity = 0;
        vec.items = ptr::null_mut();
    }
}
pub unsafe extern "C" fn reovim_window_init_config(p: *mut c_void) {
    // SAFETY: Caller passes a writable `Config*` (`WinConfig*`).
    unsafe {
        p.cast::<crate::value::abi_types::Config>()
            .write(crate::value::abi_types::Config::default());
    }
}
const WIN_NS_SET_FIELD: reovim_base::typed_refs::FieldOffset<
    reovim_base::typed_refs::WindowTag,
    Set,
> = reovim_base::typed_refs::FieldOffset::new(win::NS_SET.offset());

pub(crate) fn reovim_window_init_namespace_set(
    live_win: &mut reovim_base::typed_refs::LiveWindowMut<'_>,
) {
    live_win.write(
        WIN_NS_SET_FIELD,
        Set {
            hash: crate::maps::MapHash {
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
    );
}
pub(crate) use alist_unlink as reovim_window_unlink_alist;
pub(crate) fn reovim_window_destroy_namespace_set(
    live_win: &mut reovim_base::typed_refs::LiveWindowMut<'_>,
) {
    // SAFETY: `live_win` is a live writable `win_T` with an initialized `Set` at `win::NS_SET`.
    unsafe {
        reovim_set_destroy(live_win.field_ptr(win::NS_SET).cast::<Set>());
    }
}
pub(crate) use crate::upcalls_l5_input::reovim_upcall_l5i_st_virtual_active as reovim_window_virtual_active;
pub(crate) use qf_free_all as reovim_window_free_quickfix;
pub(crate) use tagstack_clear_entry as reovim_window_clear_tag_entry;
pub(crate) extern "C" fn reovim_window_clear_command_area() {
    let cmd_row = super::host::cmdline_row_val();
    let rows = super::host::rows_val();
    let columns = super::host::columns_val();
    // SAFETY: Accesses main-thread screen grid globals and clears the command line area.
    unsafe {
        let mut grid: *mut c_void = default_gridview.get().cast();
        if !ui_has(UI_MESSAGES) {
            msg_grid_validate();
            grid = msg_grid_adj.get().cast();
        }
        grid_clear(grid.cast(), cmd_row, rows, 0, columns, 0);
    }
}
#[allow(clippy::too_many_arguments)]
pub(crate) extern "C" fn reovim_window_send_viewport(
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
pub use crate::upcalls_l2_storage::reovim_upcall_l2s_bt_help as reovim_window_help_buffer;
pub(crate) fn reovim_window_send_position(live_win: LiveWindow<'_>) {
    // SAFETY: `live_win` is a live `win_T` with valid geometry and handle fields.
    unsafe {
        ui_call_win_pos(
            i64::from(live_win.read(win::GRID_HANDLE)),
            live_win.read(win::HANDLE),
            i64::from(live_win.read(win::ROW)),
            i64::from(live_win.read(win::COL)),
            i64::from(live_win.read(win::WIDTH)),
            i64::from(live_win.read(win::HEIGHT)),
        );
    }
}
pub(crate) fn reovim_window_send_float_position(
    live_win: LiveWindow<'_>,
    config: reovim_base::typed_refs::LiveWinConfig<'_>,
    grid_ref: reovim_base::typed_refs::LiveScreenGrid<'_>,
    row: f64,
    col: f64,
) {
    let anchor = cstr_as_string(float_anchor_cstr(config.read(win_config::ANCHOR)));
    let mouse = config.read(win_config::MOUSE);
    let grid_handle = live_win.read(win::GRID_HANDLE);
    let win_handle = live_win.read(win::HANDLE);
    let win_row = live_win.read(win::ROW);
    let win_col = live_win.read(win::COL);
    let parent_grid_handle = grid_ref.read(screen_grid::HANDLE);
    let win_grid: LiveScreenGrid<'_> = live_win.sub_ref(win::GRID);
    let zindex = i64::from(win_grid.read(screen_grid::ZINDEX));
    let comp_index = i64::from(win_grid.read(screen_grid::COMP_INDEX) as i32);
    // SAFETY: `live_win`, `config`, and `grid_ref` are live editor objects on the main thread.
    unsafe {
        ui_call_win_float_pos(
            i64::from(grid_handle),
            win_handle,
            anchor,
            i64::from(parent_grid_handle),
            row,
            col,
            mouse,
            zindex,
            comp_index,
            i64::from(win_row),
            i64::from(win_col),
        );
    }
}
pub(crate) extern "C" fn reovim_window_send_external_position(grid: i32, win: i32) {
    // SAFETY: Emits UI `win_external_pos` event on the main thread.
    unsafe { ui_call_win_external_pos(i64::from(grid), win) }
}
pub(crate) extern "C" fn reovim_window_langmap_key(mut key: i32) -> i32 {
    // SAFETY: Reads main-thread langmap/input state globals; `langmap_mapchar` has 256 entries.
    unsafe {
        // LANGMAP_ADJUST(key, true)
        if **p_langmap.get().cast_const().cast::<*mut u8>() != 0
            && (*p_lrm.get().cast_const().cast::<i32>() != 0
                || if reovim_base::editor_globals::vgetc_busy() != 0 {
                    typebuf_maplen() == 0
                } else {
                    *KeyTyped.get().cast_const().cast::<bool>()
                })
            && !reovim_base::editor_globals::key_stuffed()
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
pub(crate) extern "C" fn reovim_window_view_quickfix() {
    // SAFETY: Displays quickfix result on the main thread.
    unsafe { qf_view_result(true) }
}
pub(crate) fn reovim_buffer_lookup(number: i32) -> *mut c_void {
    // SAFETY: `buffer_handles` is the main-thread global buffer handle map.
    unsafe { crate::maps::pmap_get_int(buffer_handles.get().cast(), number) }
}
pub use home_replace_save as reovim_buffer_replace_home;
pub(crate) fn reovim_buffer_history_push(live_buf: &mut LiveBufferMut<'_>) {
    // kv_pushp(buf->b_wininfo); the new slot is left for the caller.
    let size = live_buf.read(buf::INFOS_SIZE);
    let cap = live_buf.read(buf::INFOS_CAPACITY);
    if size == cap {
        let next_cap = next_history_capacity(cap);
        live_buf.write(buf::INFOS_CAPACITY, next_cap);
        let old_items = live_buf.read(buf::INFOS_ITEMS);
        // SAFETY: `b_wininfo.items` is owned by `xmalloc`/`xrealloc` on the editor main thread.
        let new_items = unsafe { xrealloc(old_items, size_of::<*mut c_void>() * next_cap) };
        live_buf.write(buf::INFOS_ITEMS, new_items);
    }
    live_buf.write(buf::INFOS_SIZE, size + 1);
}
pub(crate) fn reovim_buffer_history_view(
    info: &mut reovim_base::typed_refs::LiveWinInfoMut<'_>,
    live_win: LiveWindow<'_>,
) {
    let mark: LiveFMark<'_> = info.as_ref().sub_ref(wininfo::MARK);
    let pos = mark.read(fmark::POSITION);
    let view_slot = mark
        .field_ptr(fmark::VIEW)
        .cast::<crate::value::abi_types::MarkView>();
    // SAFETY: `info` and `live_win` are live editor objects on the main thread; `view_slot` is `info.w_mark.view`.
    unsafe {
        *view_slot = crate::upcalls_l5_edit::reovim_upcall_l5e_m_view_make(live_win.as_ptr(), pos);
    }
}
pub use didset_window_options as reovim_buffer_didset_options;
/// Input source for [`reovim_buffer_iconv_native`].
pub(crate) enum IconvInput<'a> {
    /// Reset iconv shift state (`from = NULL`).
    Reset,
    /// Convert from a disjoint source slice.
    Slice(&'a [u8]),
    /// Convert in-place from the first `len` bytes of `dst`.
    InPlace(usize),
}

pub(crate) fn reovim_buffer_iconv_native(
    fd: *mut c_void,
    input: IconvInput<'_>,
    dst: &mut [u8],
) -> (usize, usize, usize, bool) {
    let dst_base = dst.as_mut_ptr();
    let dst_cap = dst.len();
    let mut to = dst_base;
    let mut tolen = dst_cap;
    // SAFETY: `fd` is an open `iconv_t` descriptor and `input`/`dst` describe valid byte buffers.
    unsafe {
        let (result, consumed) = match input {
            IconvInput::Reset => {
                let res = iconv(fd, ptr::null_mut(), ptr::null_mut(), &mut to, &mut tolen);
                (res, 0)
            }
            IconvInput::Slice(src) => {
                let src_len = src.len();
                let mut from = src.as_ptr();
                let mut from_len = src_len;
                let res = iconv(fd, &mut from, &mut from_len, &mut to, &mut tolen);
                (res, src_len - from_len)
            }
            IconvInput::InPlace(src_len) => {
                let clamped = src_len.min(dst_cap);
                let mut from: *const u8 = dst_base;
                let mut from_len = clamped;
                let res = iconv(fd, &mut from, &mut from_len, &mut to, &mut tolen);
                (res, clamped - from_len)
            }
        };
        let written = if to.is_null() {
            0
        } else {
            to.offset_from(dst_base) as usize
        };
        (result, consumed, written, *errno() == EINVAL)
    }
}
pub(crate) fn reovim_buffer_terminal_close(live_buf: &mut LiveBufferMut<'_>) {
    // SAFETY: `live_buf` has a live `b_terminal` slot on the editor main thread.
    unsafe { terminal_close(live_buf.field_ptr(buf::TERMINAL).cast(), -1) }
}
pub(crate) fn reovim_buffer_chdir_file(name: &core::ffi::CStr) -> i32 {
    // SAFETY: `name` is a valid NUL-terminated file path C string on the editor main thread.
    unsafe { crate::paths::file_search::vim_chdirfile(name.as_ptr().cast(), CD_CAUSE_AUTO) }
}
pub(crate) fn reovim_buffer_resolve_shortcut(name: &core::ffi::CStr) -> *mut u8 {
    #[cfg(windows)]
    // SAFETY: `name` is a valid NUL-terminated path C string on the editor main thread.
    unsafe {
        os_resolve_shortcut(name.as_ptr().cast_mut().cast())
    }
    #[cfg(not(windows))]
    {
        let _ = name;
        ptr::null_mut()
    }
}
pub use crate::upcalls_l2_storage::reovim_upcall_l2s_ml_get_buf as reovim_buffer_get_line;
pub use crate::upcalls_l2_storage::reovim_upcall_l2s_ml_get_buf_len as reovim_buffer_get_line_len;
pub use aucmd_prepbuf as reovim_buffer_prep_buffer;
pub use aucmd_restbuf as reovim_buffer_restore_buffer;
pub(crate) use check_arg_idx as reovim_buffer_check_arg_index;
/// C-compatible layout of Neovim's `StringBuilder` (`kvec_t(char)`).
#[repr(C)]
pub(crate) struct StringBuilder {
    size: usize,
    capacity: usize,
    items: *mut u8,
}

pub(crate) fn reovim_buffer_builder_extend(builder: &mut StringBuilder, count: usize) -> &mut [u8] {
    let old = builder.size;
    // SAFETY: `builder.items` is owned by `xmalloc`/`xrealloc` with `builder.capacity` bytes.
    unsafe {
        if let Some(new_cap) = next_builder_capacity(builder.capacity, old, count) {
            builder.capacity = new_cap;
            builder.items = xrealloc(builder.items.cast(), new_cap).cast();
        }
        builder.size = old + count;
        if count == 0 {
            &mut []
        } else {
            core::slice::from_raw_parts_mut(builder.items.add(old), count)
        }
    }
}
pub(crate) fn reovim_buffer_read_file(
    full: Option<&core::ffi::CStr>,
    name: Option<&core::ffi::CStr>,
    lines: i32,
    args: Option<reovim_base::typed_refs::LiveExarg<'_>>,
    flags: i32,
    silent: bool,
) -> i32 {
    let full_ptr = full.map_or(ptr::null_mut(), |s| s.as_ptr().cast_mut().cast());
    let name_ptr = name.map_or(ptr::null_mut(), |s| s.as_ptr().cast_mut().cast());
    let args_ptr = args.map_or(ptr::null_mut(), reovim_base::typed_refs::LiveExarg::as_ptr);
    // SAFETY: `full_ptr`/`name_ptr` are null or valid NUL-terminated C strings and `args_ptr` is null or live.
    unsafe {
        readfile(
            full_ptr,
            name_ptr,
            lines,
            0,
            MAXLNUM,
            args_ptr.cast(),
            flags | READ_BUFFER,
            silent,
        )
    }
}
pub(crate) use time_differs as reovim_buffer_time_differs;
pub(crate) fn reovim_buffer_file_pattern(pattern: &[u8]) -> *mut u8 {
    let range = pattern.as_ptr_range();
    // SAFETY: `range.start..range.end` is a valid byte slice range.
    unsafe { file_pat_to_reg_pat(range.start, range.end, ptr::null_mut(), 0) }
}
pub unsafe extern "C" fn reovim_buffer_apply_event(
    event: i32,
    name: *mut u8,
    buffer: *mut c_void,
) -> bool {
    // SAFETY: Caller passes a valid (or NULL) `name` C string and `buf_T*`.
    unsafe { apply_autocmds(event, name, name, false, buffer) }
}
pub(crate) extern "C" fn reovim_buffer_unregister(number: i32) {
    // SAFETY: `buffer_handles` is the main-thread global buffer handle map.
    unsafe {
        crate::foundations::map_retired::int_key::v_ptr::map_del(
            buffer_handles.get().cast(),
            number,
            ptr::null_mut(),
        );
    }
}
pub(crate) use aubuflocal_remove as reovim_buffer_remove_local_autocommands;
pub(crate) fn reovim_buffer_fix_filename_case(name: &mut [u8]) {
    if CASE_INSENSITIVE_FILENAME && name.last() == Some(&0) {
        // SAFETY: `name` is a valid mutable NUL-terminated path slice.
        unsafe { path_fix_case(name.as_mut_ptr()) }
    }
}
pub(crate) extern "C" fn reovim_buffer_may_end_visual() -> bool {
    #[cfg(feature = "exitfree")]
    {
        !entered_free_all_mem.load(core::sync::atomic::Ordering::Acquire)
    }
    #[cfg(not(feature = "exitfree"))]
    true
}
pub(crate) use buf_check_timestamp as reovim_buffer_check_timestamp;
pub(crate) use keymap_init as reovim_buffer_keymap_init;
pub(crate) use parse_spelllang as reovim_buffer_parse_spell_language;
pub extern "C" fn reovim_buffer_current_time() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}
pub(crate) extern "C" fn reovim_buffer_recover() {
    // SAFETY: Runs swap-file recovery on the main thread.
    unsafe { ml_recover(false) }
}
pub use crate::upcalls_l2_storage::reovim_upcall_l2s_ml_open as reovim_buffer_open_memline;
pub(crate) use prep_exarg as reovim_buffer_prepare_read_arguments;
pub(crate) extern "C" fn reovim_buffer_allocation_error(fatal: bool) {
    if fatal {
        crate::message::emsg_cstr(c"E82: Cannot allocate any buffer, exiting...");
        reovim_base::editor_globals::set_v_dying(2);
        // SAFETY: Exits on fatal buffer allocation OOM on the editor main thread.
        unsafe { getout(2) }
    } else {
        crate::message::emsg_cstr(c"E83: Cannot allocate buffer, using other one...");
    }
}
pub unsafe extern "C" fn reovim_buffer_autowrite(buffer: *mut c_void) -> i32 {
    // SAFETY: Caller passes a live `buf_T*`.
    unsafe { autowrite(buffer, false) }
}
pub use crate::upcalls_l6_ui::ui_has_messages as reovim_buffer_messages_ui;
pub use terminal_running as reovim_buffer_terminal_running;
pub(crate) fn reovim_buffer_list_format_time(text: &mut [u8], used: i64) {
    // SAFETY: `text` provides `text.len()` writable bytes for `undo_fmt_time`.
    unsafe { undo_fmt_time(text.as_mut_ptr(), text.len(), used) }
}
pub(crate) fn reovim_write_busy_message(
    live_buf: reovim_base::typed_refs::LiveBuffer<'_>,
    name: &core::ffi::CStr,
) {
    // SAFETY: `live_buf` is a live `buf_T` and `name` is a valid NUL-terminated C string.
    unsafe {
        crate::upcalls_l2::reovim_upcall_l2_filemess(
            live_buf.as_ptr(),
            name.as_ptr().cast(),
            c"".as_ptr().cast(),
        )
    }
}
pub(crate) use crate::upcalls_l2::reovim_upcall_l2_need_conversion as reovim_write_need_conversion;
pub(crate) use iconv_close as reovim_write_iconv_close;
pub(crate) fn reovim_write_quoted_name(
    size: usize,
    live_buf: reovim_base::typed_refs::LiveBuffer<'_>,
    name: &core::ffi::CStr,
) {
    // SAFETY: `live_buf` is a live `buf_T` and `name` is a valid NUL-terminated path C string.
    unsafe {
        add_quoted_fname(
            super::IO_BUFFER,
            size,
            live_buf.as_ptr(),
            name.as_ptr().cast_mut().cast(),
        )
    }
}
pub(crate) extern "C" fn reovim_write_message_counts(space: bool, lines: i32, chars: i64) {
    // SAFETY: Appends line/char counts to the main-thread `IObuff` message buffer.
    unsafe { msg_add_lines(i32::from(space), lines, chars) }
}
pub(crate) use buf_store_file_info as reovim_write_store_file_info;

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

use reovim_storage::filesystem_buffered::errno_ptr as errno;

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
pub fn win_id2wp(id: i32) -> *mut c_void {
    super::reovim_win_id2wp(id)
}

entry! {
    win_has_winnr => reovim_win_has_winnr(wp: *mut c_void, tp: *mut c_void) -> bool;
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

use crate::message::reovim_msg_grid_validate as msg_grid_validate;
use crate::startup::globals_retired::Columns;
pub(crate) use crate::startup::globals_retired::IObuff;
use crate::startup::globals_retired::KeyTyped;
pub(crate) use crate::startup::globals_retired::NameBuff;
use crate::startup::globals_retired::RedrawingDisabled;
use crate::startup::globals_retired::Rows;
pub(crate) use crate::startup::globals_retired::State;
use crate::startup::globals_retired::VIsual;
use crate::startup::globals_retired::VIsual_active;
pub(crate) use crate::startup::globals_retired::allow_keys;
pub(crate) use crate::startup::globals_retired::au_new_curbuf;
pub(crate) use crate::startup::globals_retired::au_pending_free_buf;
pub(crate) use crate::startup::globals_retired::au_pending_free_win;
pub(crate) use crate::startup::globals_retired::aucmd_win_vec;
use crate::startup::globals_retired::buffer_handles;
pub(crate) use crate::startup::globals_retired::cmdline_row;
use crate::startup::globals_retired::cmdline_win;
pub(crate) use crate::startup::globals_retired::cmdmod;
use crate::startup::globals_retired::cmdwin_buf;
use crate::startup::globals_retired::cmdwin_old_curwin;
use crate::startup::globals_retired::cmdwin_win;
use crate::startup::globals_retired::curbuf;
pub(crate) use crate::startup::globals_retired::current_sctx;
use crate::startup::globals_retired::curtab;
use crate::startup::globals_retired::curwin;
pub(crate) use crate::startup::globals_retired::default_grid;
use crate::startup::globals_retired::default_gridview;
pub(crate) use crate::startup::globals_retired::e_invarg;
use crate::startup::globals_retired::empty_string_option;
pub(crate) use crate::startup::globals_retired::exiting;
use crate::startup::globals_retired::first_tabpage;
use crate::startup::globals_retired::firstbuf;
use crate::startup::globals_retired::firstwin;
pub(crate) use crate::startup::globals_retired::global_alist;
pub(crate) use crate::startup::globals_retired::globaldir;
use crate::startup::globals_retired::got_int;
pub(crate) use crate::startup::globals_retired::jop_flags;
use crate::startup::globals_retired::langmap_mapchar;
pub(crate) use crate::startup::globals_retired::last_chdir_reason;
pub(crate) use crate::startup::globals_retired::lastbuf;
pub(crate) use crate::startup::globals_retired::lastused_tabpage;
use crate::startup::globals_retired::lastwin;
use crate::startup::globals_retired::msg_grid_adj;
use crate::startup::globals_retired::msg_row;
use crate::startup::globals_retired::msg_scrolled;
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
use crate::startup::globals_retired::prevwin;
pub(crate) use crate::startup::globals_retired::secure;
pub(crate) use crate::startup::globals_retired::starting;
use crate::startup::globals_retired::swb_flags;
pub(crate) use crate::startup::globals_retired::tcl_flags;
use crate::startup::globals_retired::topframe;
use crate::startup::main_retired::getout;
#[cfg(feature = "exitfree")]
use crate::startup::shutdown::exitfree::entered_free_all_mem;
fn cstr_as_string(text: &core::ffi::CStr) -> ApiString {
    let bytes = text.to_bytes();
    ApiString {
        data: bytes.as_ptr().cast_mut(),
        size: bytes.len(),
    }
}
pub use crate::allocation::{xfree, xrealloc};
pub use crate::autocmd::retired::{
    apply_autocmds, aubuflocal_remove, block_autocmds, event_ignored, unblock_autocmds,
};
#[cfg(windows)]
use crate::filesystem::windows_links::os_resolve_shortcut;
pub use crate::message::reovim_msg_puts as msg_puts;
pub use crate::message::reovim_msg_start as msg_start;
pub use crate::options::option_retired::c_didset_window_options as didset_window_options;
use crate::paths::file_search::do_autocmd_dirchanged;
pub(crate) use crate::paths::file_search::grab_file_name;
pub use crate::paths::retired::entry_fix_fname as fix_fname;
pub use crate::paths::retired::{entry_path_fix_case as path_fix_case, entry_pathcmp as pathcmp};
pub use crate::upcalls_features::reovim_upcall_feat_cmp_text_locked_msg as text_locked_msg;
pub use crate::upcalls_features::reovim_upcall_feat_fold_has_folding as hasFolding;
pub use crate::upcalls_features::{
    reovim_upcall_feat_qf_view_result as qf_view_result,
    reovim_upcall_feat_tag_tagstack_clear_entry as tagstack_clear_entry,
};
pub use crate::upcalls_l2::{
    reovim_upcall_l2_add_quoted_fname as add_quoted_fname,
    reovim_upcall_l2_buf_check_timestamp as buf_check_timestamp,
    reovim_upcall_l2_file_pat_to_reg_pat as file_pat_to_reg_pat,
    reovim_upcall_l2_msg_add_lines as msg_add_lines,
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
pub use crate::upcalls_l2_storage::{
    reovim_upcall_l2s_ml_recover as ml_recover, reovim_upcall_l2s_undo_fmt_time as undo_fmt_time,
};
pub use crate::upcalls_l3::reovim_upcall_l3_parse_spelllang as parse_spelllang;
pub use crate::upcalls_l4_display::reovim_upcall_l4d_diff_clear as diff_clear;
pub use crate::upcalls_l4_eval::{
    reovim_upcall_l4e_alist_unlink as alist_unlink, reovim_upcall_l4e_autowrite as autowrite,
    reovim_upcall_l4e_check_arg_idx as check_arg_idx,
};
pub(crate) use crate::upcalls_l4_eval::{
    reovim_upcall_l4e_e_execute_common as execute_common,
    reovim_upcall_l4e_get_local_additions as get_local_additions,
};
pub use crate::upcalls_l5_input::{
    reovim_upcall_l5i_buf_typebuf_maplen as typebuf_maplen,
    reovim_upcall_l5i_dig_keymap_init as keymap_init,
    reovim_upcall_l5i_map_langmap_adjust_mb as langmap_adjust_mb,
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
pub use crate::upcalls_l6_screen::{
    reovim_upcall_l6s_redraw_all_later as redraw_all_later,
    reovim_upcall_l6s_redraw_later as redraw_later,
    reovim_upcall_l6s_redraw_winline as redrawWinline,
};
use crate::upcalls_l6_ui::reovim_upcall_l6u_has as ui_has;

pub(crate) use crate::upcalls_l6_api::{
    reovim_upcall_l6a_reovim_api_indirect_reovim_window_create_preview_buffer as reovim_api_indirect_reovim_window_create_preview_buffer,
    reovim_upcall_l6a_reovim_api_indirect_reovim_window_find_for_float as reovim_api_indirect_reovim_window_find_for_float,
    reovim_upcall_l6a_reovim_api_indirect_reovim_window_find_preview_buffer as reovim_api_indirect_reovim_window_find_preview_buffer,
    reovim_upcall_l6a_reovim_api_indirect_reovim_window_float_error as reovim_api_indirect_reovim_window_float_error,
    reovim_upcall_l6a_reovim_api_indirect_reovim_window_switch_error as reovim_api_indirect_reovim_window_switch_error,
    reovim_upcall_l6a_reovim_api_indirect_reovim_window_try_leave as reovim_api_indirect_reovim_window_try_leave,
};
use crate::upcalls_l6_grid::reovim_upcall_l6g_grid_clear as grid_clear;
pub unsafe extern "C" fn aucmd_prepbuf(a0: *mut c_void, a1: *mut c_void) {
    // SAFETY: Caller passes valid `aco_save_T*` and `buf_T*` pointers on the main thread.
    unsafe { crate::autocmd::retired::aucmd_prepbuf(a0.cast(), a1) }
}
pub unsafe extern "C" fn aucmd_restbuf(a0: *mut c_void) {
    // SAFETY: Caller passes a live `aco_save_T*` initialized by `aucmd_prepbuf`.
    unsafe { crate::autocmd::retired::aucmd_restbuf(a0.cast()) }
}
pub unsafe extern "C" fn terminal_running(a0: *const c_void) -> bool {
    // SAFETY: Caller passes a valid (or NULL) `Terminal*`.
    unsafe { crate::upcalls_l6_grid::reovim_upcall_l6g_terminal_running(a0.cast_mut().cast()) }
}
pub use crate::upcalls_l2_storage::reovim_upcall_l2s_set_bufref as set_bufref;
pub unsafe extern "C" fn home_replace_save(a0: *mut c_void, a1: *const u8) -> *mut u8 {
    // SAFETY: Caller passes a valid (or NULL) `buf_T*` and NUL-terminated path C string.
    unsafe { crate::environment::home::home_replace_save_c(a0.cast_const().cast(), a1) }
}
pub use crate::upcalls_l2::reovim_upcall_l2_prep_exarg as prep_exarg;
use crate::upcalls_l2::reovim_upcall_l2_readfile as readfile;
use crate::upcalls_l6_grid::reovim_upcall_l6g_terminal_close as terminal_close;
pub unsafe extern "C" fn buf_store_file_info(a0: *mut c_void, a1: *mut c_void) {
    // SAFETY: Caller passes live `buf_T*` and `FileInfo*` pointers.
    unsafe { crate::upcalls_l2::reovim_upcall_l2_buf_store_file_info(a0, a1.cast_const()) }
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
    pub fn msg_scrolled() -> *const i32 {
        super::msg_scrolled.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn tab_max() -> *const i64 {
        super::p_tpm.get().cast_const().cast()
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
            .wrapping_byte_add(offset_of!(CmdModHeader, cmod_split))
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
    pub fn switchbuf_flags() -> *const u32 {
        super::swb_flags.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn tab_modifier() -> *mut i32 {
        super::cmdmod
            .get()
            .wrapping_byte_add(offset_of!(CmdModHeader, cmod_tab))
            .cast()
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
    pub fn start_of_line() -> *const i32 {
        super::p_sol.get().cast_const().cast()
    }
    #[inline(always)]
    pub fn file_ignore_case() -> *const i32 {
        super::p_fic.get().cast_const().cast()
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
    pub fn message_wait_return() -> *const bool {
        super::need_wait_return.get().cast_const().cast()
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

    #[test]
    fn cstr_as_string_preserves_ptr_and_len() {
        for sample in [c"", c"NW", c"NE", c"SW", c"SE"] {
            let api = cstr_as_string(sample);
            assert_eq!(api.size, sample.to_bytes().len());
            assert_eq!(api.data.cast_const(), sample.as_ptr().cast());
        }
    }

    #[test]
    fn float_anchor_cstr_maps_indices_and_clamps_unknown() {
        assert_eq!(float_anchor_cstr(0), c"NW");
        assert_eq!(float_anchor_cstr(1), c"NE");
        assert_eq!(float_anchor_cstr(2), c"SW");
        assert_eq!(float_anchor_cstr(3), c"SE");
        assert_eq!(float_anchor_cstr(-1), c"NW");
        assert_eq!(float_anchor_cstr(99), c"NW");
    }

    #[test]
    fn win_ns_set_field_and_layout_match_zero_init_invariant() {
        assert_eq!(WIN_NS_SET_FIELD.offset(), win::NS_SET.offset());
        assert_eq!(
            size_of::<Set>(),
            size_of::<crate::maps::MapHash>() + size_of::<*mut u8>()
        );
        assert_eq!(
            size_of::<crate::maps::MapHash>(),
            6 * size_of::<u32>() + size_of::<*mut u32>()
        );
    }
}
