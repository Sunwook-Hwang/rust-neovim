//! Retired `statusline.c` (REOVIM_RUST_CORE): its C entry points, its file-scope state
//! (`did_show_ext_ruler`, the busy flags, the ruler column, the item builder) and the
//! `reovim_status_host` table now live here. Every scalar is the value of the original C
//! initializer and every pointer names the same object or function (checked by
//! `tests/display_retired_popupmenu_statusline_verify.py`).
#![allow(non_upper_case_globals)]
use super::{
    BuilderState, ClickDefinition, ClickRecord, HighlightRecord, StatusColumn, StatusHost,
};
use crate::{decoration::ApiArray, startup::globals_retired};
use core::{ffi::c_void, ptr};

// File-scope state of the retired file.
/// `static bool did_show_ext_ruler = false;`
pub(super) static mut did_show_ext_ruler: bool = false;
/// `static bool reovim_status_busy, reovim_winbar_busy, reovim_custom_status_busy;`
pub(super) static mut STATUS_BUSY: bool = false;
pub(super) static mut WINBAR_BUSY: bool = false;
pub(super) static mut CUSTOM_STATUS_BUSY: bool = false;
/// `static bool reovim_status_render_busy;`
pub(super) static mut RENDER_BUSY: bool = false;
/// `static int reovim_status_ruler_column = -1;`
pub(super) static mut RULER_COLUMN: i32 = -1;
/// `static ReovimBuilderState reovim_status_builder = { .capacity = 20 };`
pub(super) static mut BUILDER: BuilderState = BuilderState {
    capacity: 20,
    items: ptr::null_mut(),
    groups: ptr::null_mut(),
    highlights: ptr::null_mut(),
    clicks: ptr::null_mut(),
    separators: ptr::null_mut(),
    current: 0,
};

/// `STL_ALL`: every 'statusline' item flag, in the order of the C compound literal.
pub(super) static STL_ALL: [u8; 45] = *b"fFtcvVlLnkoObBrRhHyYwWmMqpPaNSCs{=<*#$TX@TX@\0";

/// `N_("%" PRId64 ",")` for the target C library.
#[cfg(all(
    target_pointer_width = "64",
    not(any(target_vendor = "apple", windows))
))]
pub(super) static LINE_NUMBER_FORMAT: &[u8] = b"%ld,\0";
#[cfg(not(all(
    target_pointer_width = "64",
    not(any(target_vendor = "apple", windows))
)))]
pub(super) static LINE_NUMBER_FORMAT: &[u8] = b"%lld,\0";

/// `0 | 1 (UNIX) | 2 (BACKSLASH_IN_FILENAME) | 4 (MSWIN)`.
#[cfg(unix)]
pub(super) const PATH_FLAGS: u32 = 1;
#[cfg(windows)]
pub(super) const PATH_FLAGS: u32 = 2 | 4;
#[cfg(not(any(unix, windows)))]
pub(super) const PATH_FLAGS: u32 = 0;

// `static` C callbacks of the retired file, ported one to one. `_()` does not translate in
// this build (`ENABLE_LIBINTL=OFF`).
/// `(void)home_replace(buf, src, dst, size, one);`
pub(super) unsafe extern "C" fn reovim_status_home_replace(
    buf: *mut c_void,
    src: *const u8,
    dst: *mut u8,
    size: usize,
    one: bool,
) {
    unsafe {
        crate::environment::home::home_replace_c(buf.cast_const(), src, dst, size, one);
    }
}
/// `HL_ATTR(group)`
pub(super) unsafe extern "C" fn reovim_status_global_attribute(group: i32) -> i32 {
    unsafe {
        *(*(&raw const globals_retired::hl_attr_active).cast::<*const i32>()).offset(group as isize)
    }
}
/// `ui_call_tabline_update((Tabpage)tab, tabs, (Buffer)buffer, buffers);`
pub(super) unsafe extern "C" fn reovim_status_tabline_event(
    tab: i64,
    tabs: ApiArray,
    buffer: i64,
    buffers: ApiArray,
) {
    unsafe { crate::ui::retired::ui_call_tabline_update(tab as i32, tabs, buffer as i32, buffers) }
}
/// `local ? _(msg_loclist) : _(msg_qflist)`
pub(super) unsafe extern "C" fn reovim_status_quickfix_name(local: bool) -> *mut u8 {
    unsafe {
        if local {
            *(&raw const globals_retired::msg_loclist).cast::<*mut u8>()
        } else {
            *(&raw const globals_retired::msg_qflist).cast::<*mut u8>()
        }
    }
}
/// `_(text)`
pub(super) unsafe extern "C" fn reovim_status_translate_message(text: *const u8) -> *mut u8 {
    text.cast_mut()
}

/// `reovim_status_host` of the retired `statusline.c`.
pub static reovim_status_host: StatusHost = StatusHost(0);

const HOST: *const StatusHost = &raw const reovim_status_host;

// C entry points of the retired `statusline.c`, calling the Rust controllers directly.
macro_rules! entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)$(->$ret:ty)?,$body:expr)=>{
 /// # Safety
 /// Retains the C entry point of the retired `statusline.c`; Native editor state is live.
 #[unsafe(export_name = $c)] pub unsafe extern "C" fn $name($($arg:$ty),*)$(->$ret)?{unsafe{$body}}
}}
entry!("win_redr_status",win_redr_status,(wp:*mut c_void),super::reovim_win_redr_status(wp,HOST));
entry!("get_trans_bufname",get_trans_bufname,(buf:*mut c_void),super::reovim_get_trans_bufname(buf,HOST));
entry!("stl_connected",stl_connected,(wp:*mut c_void)->bool,super::reovim_stl_connected(wp,HOST));
entry!("stl_clear_click_defs",stl_clear_click_defs,(click_defs:*mut ClickDefinition,click_defs_size:usize),
    super::reovim_stl_clear_click_defs(click_defs,click_defs_size,HOST));
entry!("stl_alloc_click_defs",stl_alloc_click_defs,(cdp:*mut ClickDefinition,width:i32,size:*mut usize)->*mut ClickDefinition,
    super::reovim_stl_alloc_click_defs(cdp,width,size,HOST));
entry!("stl_fill_click_defs",stl_fill_click_defs,(click_defs:*mut ClickDefinition,click_recs:*mut ClickRecord,buf:*const u8,width:i32,tabline:bool),
    super::reovim_stl_fill_click_defs(click_defs,click_recs,buf,width,tabline,HOST));
entry!("win_redr_winbar",win_redr_winbar,(wp:*mut c_void),super::reovim_win_redr_winbar(wp,HOST));
entry!(
    "redraw_ruler",
    redraw_ruler,
    (),
    super::reovim_redraw_ruler(HOST)
);
entry!("fillchar_status",fillchar_status,(group:*mut i32,wp:*mut c_void)->u32,super::reovim_fillchar_status(group,wp,HOST));
entry!("redraw_custom_statusline",redraw_custom_statusline,(wp:*mut c_void),super::reovim_redraw_custom_statusline(wp,HOST));
entry!(
    "draw_tabline",
    draw_tabline,
    (),
    super::reovim_draw_tabline(HOST)
);
entry!("build_statuscol_str",build_statuscol_str,(wp:*mut c_void,lnum:i32,relnum:i32,buf:*mut u8,stcp:*mut StatusColumn)->i32,
    super::reovim_build_statuscol_str(wp,lnum,relnum,buf,stcp,HOST));
// `int build_stl_str_hl(win_T *wp, char *out, size_t outlen, char *fmt, OptIndex opt_idx,
//   int opt_scope, schar_T fillchar, int maxwidth, stl_hlrec_t **hltab, size_t *hltab_len,
//   StlClickRecord **tabtab, statuscol_T *stcp)`
entry!("build_stl_str_hl",build_stl_str_hl,(wp:*mut c_void,out:*mut u8,outlen:usize,fmt:*mut u8,opt_idx:i32,opt_scope:i32,
    fillchar:u32,maxwidth:i32,hltab:*mut *mut HighlightRecord,hltab_len:*mut usize,tabtab:*mut *mut ClickRecord,stcp:*mut StatusColumn)->i32,
    super::reovim_build_stl_str_hl(wp,out,outlen,fmt,opt_idx,opt_scope,fillchar,maxwidth,hltab,hltab_len,tabtab,stcp,HOST));
