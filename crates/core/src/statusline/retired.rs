//! Retired `statusline.c` (REOVIM_RUST_CORE): its C entry points, its file-scope state
//! (`did_show_ext_ruler`, the busy flags, the ruler column, the item builder) and the
//! `reovim_status_host` table now live here. Every scalar is the value of the original C
//! initializer and every pointer names the same object or function (checked by
//! `tests/display_retired_popupmenu_statusline_verify.py`).
#![allow(non_upper_case_globals)]
use super::{
    BuilderState, ClickDefinition, ClickRecord, HighlightRecord, StatusColumn, StatusHost,
};
use crate::decoration::ApiArray;
use core::{ffi::c_void, ptr};

unsafe extern "C" {
    static reovim_storage_buffer_host: u8;
    static reovim_digraph_host: u8;
    static reovim_message_core_host: u8;
    static reovim_sign_host: u8;
    static reovim_window_host: u8;
    static reovim_screen_host: u8;
    static reovim_line_host: u8;

    static wild_menu_showing: u8;
    static mut NameBuff: u8;
    static p_tal: u8;
    static p_stl: u8;
    static p_ruf: u8;
    static mut msg_grid_adj: u8;
    static mut redraw_not_allowed: u8;
    static mut KeyTyped: u8;
    static did_emsg: u8;
    static mut redraw_tabline: u8;
    static t_colors: u8;
    static showcmd_buf: u8;
    static hl_attr_active: *const i32;
    static msg_loclist: *mut u8;
    static msg_qflist: *mut u8;

    fn isalpha(value: i32) -> i32;
    fn atoi(text: *const u8) -> i32;
    fn toupper(c: i32) -> i32;
    fn is_aucmd_win(win: *mut c_void) -> bool;
    fn home_replace(buf: *mut c_void, src: *const u8, dst: *mut u8, len: usize, one: bool)
    -> usize;
    fn ui_call_msg_ruler(content: ApiArray);
    fn ui_call_tabline_update(current: i32, tabs: ApiArray, current_buffer: i32, buffers: ApiArray);
}

// File-scope state of the retired file.
/// `static bool did_show_ext_ruler = false;`
static mut did_show_ext_ruler: bool = false;
/// `static bool reovim_status_busy, reovim_winbar_busy, reovim_custom_status_busy;`
static mut STATUS_BUSY: bool = false;
static mut WINBAR_BUSY: bool = false;
static mut CUSTOM_STATUS_BUSY: bool = false;
/// `static bool reovim_status_render_busy;`
static mut RENDER_BUSY: bool = false;
/// `static int reovim_status_ruler_column = -1;`
static mut RULER_COLUMN: i32 = -1;
/// `static ReovimBuilderState reovim_status_builder = { .capacity = 20 };`
static mut BUILDER: BuilderState = BuilderState {
    capacity: 20,
    items: ptr::null_mut(),
    groups: ptr::null_mut(),
    highlights: ptr::null_mut(),
    clicks: ptr::null_mut(),
    separators: ptr::null_mut(),
    current: 0,
};

/// `STL_ALL`: every 'statusline' item flag, in the order of the C compound literal.
static STL_ALL: [u8; 45] = *b"fFtcvVlLnkoObBrRhHyYwWmMqpPaNSCs{=<*#$TX@TX@\0";

/// `N_("%" PRId64 ",")` for the target C library.
#[cfg(all(
    target_pointer_width = "64",
    not(any(target_vendor = "apple", windows))
))]
static LINE_NUMBER_FORMAT: &[u8] = b"%ld,\0";
#[cfg(not(all(
    target_pointer_width = "64",
    not(any(target_vendor = "apple", windows))
)))]
static LINE_NUMBER_FORMAT: &[u8] = b"%lld,\0";

/// `0 | 1 (UNIX) | 2 (BACKSLASH_IN_FILENAME) | 4 (MSWIN)`.
#[cfg(unix)]
const PATH_FLAGS: u32 = 1;
#[cfg(windows)]
const PATH_FLAGS: u32 = 2 | 4;
#[cfg(not(any(unix, windows)))]
const PATH_FLAGS: u32 = 0;

// `static` C callbacks of the retired file, ported one to one. `_()` does not translate in
// this build (`ENABLE_LIBINTL=OFF`).
/// `(void)home_replace(buf, src, dst, size, one);`
unsafe extern "C" fn reovim_status_home_replace(
    buf: *mut c_void,
    src: *const u8,
    dst: *mut u8,
    size: usize,
    one: bool,
) {
    unsafe {
        home_replace(buf, src, dst, size, one);
    }
}
/// `HL_ATTR(group)`
unsafe extern "C" fn reovim_status_global_attribute(group: i32) -> i32 {
    unsafe { *hl_attr_active.offset(group as isize) }
}
/// `ui_call_tabline_update((Tabpage)tab, tabs, (Buffer)buffer, buffers);`
unsafe extern "C" fn reovim_status_tabline_event(
    tab: i64,
    tabs: ApiArray,
    buffer: i64,
    buffers: ApiArray,
) {
    unsafe { ui_call_tabline_update(tab as i32, tabs, buffer as i32, buffers) }
}
/// `local ? _(msg_loclist) : _(msg_qflist)`
unsafe extern "C" fn reovim_status_quickfix_name(local: bool) -> *mut u8 {
    unsafe { if local { msg_loclist } else { msg_qflist } }
}
/// `_(text)`
unsafe extern "C" fn reovim_status_translate_message(text: *const u8) -> *mut u8 {
    text.cast_mut()
}

// SAFETY: the table is immutable; its pointers name process-lifetime Native objects.
unsafe impl Sync for StatusHost {}

/// `reovim_status_host` of the retired `statusline.c`.
#[unsafe(no_mangle)]
pub static reovim_status_host: StatusHost = StatusHost {
    windows: (&raw const reovim_window_host).cast(),
    screen: (&raw const reovim_screen_host).cast(),
    status_busy: &raw mut STATUS_BUSY,
    winbar_busy: &raw mut WINBAR_BUSY,
    custom_busy: &raw mut CUSTOM_STATUS_BUSY,
    wildmenu_showing: (&raw const wild_menu_showing).cast(),
    name_buffer: &raw mut NameBuff,
    // MAXPATHL
    name_capacity: 4096,
    // offsetof(win_T, w_p_fcs_chars.stl / .stlnc / .vert)
    fill_active: 280,
    fill_inactive: 284,
    fill_vertical: 304,
    // HLF_S, HLF_SNC, HLF_C
    active_highlight: 19,
    inactive_highlight: 20,
    separator_highlight: 21,
    home_replace: reovim_status_home_replace,
    // VV_VIRTNUM, VV_LNUM, VV_RELNUM
    virtual_line_variable: 103,
    line_variable: 9,
    relative_line_variable: 102,
    // kOptStatuscolumn
    statuscolumn_option: 293,
    // OPT_LOCAL
    local_option: 2,
    render_busy: &raw mut RENDER_BUSY,
    tabline: (&raw const p_tal).cast(),
    statusline: (&raw const p_stl).cast(),
    ruler_format: (&raw const p_ruf).cast(),
    external_ruler: &raw mut did_show_ext_ruler,
    // offsetof(win_T, w_p_fcs_chars.wbr)
    winbar_character: 288,
    // kOptTabline, kOptWinbar, kOptRulerformat, kOptStatusline
    option_indices: [302, 355, 241, 294],
    // HLF_TPF, HLF_WBR, HLF_WBRNC, HLF_MSG
    groups: [54, 65, 66, 63],
    message_view: (&raw mut msg_grid_adj).cast(),
    global_attribute: reovim_status_global_attribute,
    atoi,
    ruler_event: ui_call_msg_ruler,
    builder: &raw mut BUILDER,
    redraw_forbidden: (&raw mut redraw_not_allowed).cast(),
    typed_key: (&raw mut KeyTyped).cast(),
    message_error_count: (&raw const did_emsg).cast(),
    lines: (&raw const reovim_line_host).cast(),
    // offsetof(buf_T, b_ffname)
    buffer_fullname: 160,
    // kOptInvalid
    invalid_option: -1,
    quickfix_name: reovim_status_quickfix_name,
    translate_message: reovim_status_translate_message,
    uppercase: toupper,
    allowed_items: STL_ALL.as_ptr(),
    // MAX_STCWIDTH
    maximum_status_width: 47,
    ruler_column_drawn: &raw mut RULER_COLUMN,
    // offsetof(win_T, w_p_lcs_chars.tab1)
    list_tab_character: 220,
    // offsetof(buf_T, b_ml.ml_flags)
    buffer_memline_flags: 40,
    autocmd_window: is_aucmd_win,
    redraw_tabline: (&raw mut redraw_tabline).cast(),
    terminal_colors: (&raw const t_colors).cast(),
    // HLF_TP, HLF_TPS, HLF_T
    tab_groups: [52, 53, 23],
    showcmd_buffer: &raw const showcmd_buf,
    // SAFETY: same C ABI argument and return types; only the unwind flavour differs.
    make_dict: unsafe {
        core::mem::transmute::<
            unsafe extern "C-unwind" fn(
                *mut crate::allocation::Arena,
                usize,
            ) -> crate::decoration::ApiDict,
            unsafe extern "C" fn(*mut crate::ui::Arena, usize) -> crate::decoration::ApiDict,
        >(crate::api::incoming::reovim_api_direct_arena_dict)
    },
    storage_buffer: (&raw const reovim_storage_buffer_host).cast(),
    digraph: (&raw const reovim_digraph_host).cast(),
    path_flags: PATH_FLAGS,
    path_alpha: isalpha,
    // SID_ERROR
    error_script_id: -5,
    line_number_format: LINE_NUMBER_FORMAT.as_ptr(),
    messages: (&raw const reovim_message_core_host).cast(),
    signs: (&raw const reovim_sign_host).cast(),
    tabline_event: reovim_status_tabline_event,
};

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
