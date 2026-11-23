//! Retired `popupmenu.c` (REOVIM_RUST_CORE): its C entry points, its file-scope popup
//! state (`static ReovimPumState reovim_pum_state`) and the `reovim_pum_host` table now
//! live here. Every scalar is the value of the original C initializer and every pointer
//! names the same object or function (checked by `tests/display_retired_popupmenu_statusline_verify.py`).
#![allow(non_upper_case_globals)]
use super::{Host, State as PumState, Want};
use crate::{
    compositor::Grid,
    decoration::{ApiArray, ApiObject, ApiString},
    input::complete::PopupItem,
    menu::ownership::Menu,
};
use core::{ffi::c_void, mem};

unsafe extern "C" {
    static reovim_mouse_host: u8;
    static reovim_complete_host: u8;
    static reovim_command_boundary_host: u8;
    static reovim_fuzzy_host: u8;
    static reovim_menu_execution_host: u8;
    static reovim_grid_host: u8;
    static reovim_ui_host: u8;
    static reovim_compositor_host: u8;
    static reovim_screen_host: u8;
    static reovim_storage_buffer_host: u8;
    static reovim_file_edit_host: u8;
    static reovim_printing_host: u8;

    static mut pum_want: u8;
    static mut pum_grid: u8;
    static Rows: u8;
    static mouse_grid: u8;
    static mouse_row: u8;
    static mouse_col: u8;
    static p_ph: u8;
    static p_pw: u8;
    static p_pmw: u8;
    static State: u8;
    static cmdline_row: u8;
    static Columns: u8;
    static opt_winborder_values: u8;
    static cia_flags: u8;
    static mut must_redraw_pum: u8;
    static cmdline_win: u8;
    static mut textlock: u8;
    static mut no_u_sync: u8;
    static VIsual_select: u8;
    static finish_op: u8;
    static p_mousemev: u8;
    static mut g_do_tagpreview: u8;
    static p_pvh: u8;
    static p_pb: u8;

    fn utf8proc_decompose_char(
        code: i32,
        dst: *mut i32,
        len: isize,
        options: i32,
        boundclass: *mut i32,
    ) -> isize;
    fn xmalloc(size: usize) -> *mut c_void;
    fn ui_call_win_float_pos(
        grid: i64,
        win: i64,
        anchor: ApiString,
        anchor_grid: i64,
        anchor_row: f64,
        anchor_col: f64,
        mouse_enabled: bool,
        zindex: i64,
        compindex: i64,
        screen_row: i64,
        screen_col: i64,
    );
    fn ui_call_popupmenu_hide();
    fn ui_call_win_close(grid: i64);
    fn ui_call_grid_destroy(grid: i64);
    fn ui_call_popupmenu_show(items: ApiArray, selected: i64, row: i64, col: i64, grid: i64);
    fn ui_call_popupmenu_select(selected: i64);
    fn ui_call_option_set(name: ApiString, value: ApiObject);
    fn block_autocmds();
    fn unblock_autocmds();
}

/// `static ReovimPumState reovim_pum_state;` (zero-initialized).
static mut PUM_STATE: PumState = unsafe { mem::zeroed() };

// SAFETY: the table is immutable; its pointers name process-lifetime Native objects.
unsafe impl Sync for Host {}

/// `reovim_pum_host` of the retired `popupmenu.c`.
#[unsafe(no_mangle)]
pub static reovim_pum_host: Host = Host {
    mouse: (&raw const reovim_mouse_host).cast(),
    state: &raw mut PUM_STATE,
    menu_execution: (&raw const reovim_menu_execution_host).cast(),
    // sizeof(exarg_T)
    exarg_size: EXARG_SIZE,
    completion: (&raw const reovim_complete_host).cast(),
    command: (&raw const reovim_command_boundary_host).cast(),
    fuzzy: (&raw const reovim_fuzzy_host).cast(),
    // HLF_PSI, HLF_PNI, HLF_PMSI, HLF_PMNI
    text_highlights: [42, 41, 44, 43],
    // kOptCotFlagFuzzy
    fuzzy_flag: 128,
    // UTF8PROC_CASEFOLD
    case_fold: 1 << 10,
    decompose: utf8proc_decompose_char,
    want: (&raw mut pum_want).cast::<Want>(),
    grid: (&raw mut pum_grid).cast::<Grid>(),
    grids: (&raw const reovim_grid_host).cast(),
    ui: (&raw const reovim_ui_host).cast(),
    compositor: (&raw const reovim_compositor_host).cast(),
    rows: (&raw const Rows).cast(),
    mouse_grid: (&raw const mouse_grid).cast(),
    mouse_row: (&raw const mouse_row).cast(),
    mouse_col: (&raw const mouse_col).cast(),
    float_position: ui_call_win_float_pos,
    maximum_height: (&raw const p_ph).cast(),
    minimum_width: (&raw const p_pw).cast(),
    maximum_width: (&raw const p_pmw).cast(),
    mode: (&raw const State).cast(),
    // MODE_CMDLINE
    command_mode: 8,
    command_row: (&raw const cmdline_row).cast(),
    columns: (&raw const Columns).cast(),
    // offsetof(win_T, w_cline_row), offsetof(win_T, w_cline_height)
    window_cline: [592, 584],
    border_names: (&raw const opt_winborder_values).cast(),
    alignment: (&raw const cia_flags).cast(),
    redraw: (&raw mut must_redraw_pum).cast(),
    popup_hide: ui_call_popupmenu_hide,
    close_grid: ui_call_win_close,
    destroy_grid: ui_call_grid_destroy,
    screen: (&raw const reovim_screen_host).cast(),
    command_window: (&raw const cmdline_win).cast(),
    popup_show: ui_call_popupmenu_show,
    popup_select: ui_call_popupmenu_select,
    // kZIndexPopupMenu, kZIndexCmdlinePopupMenu
    popup_zindex: [100, 250],
    // offsetof(buf_T, b_p_ma), offsetof(buf_T, handle)
    preview_buffer: [10584, 0],
    textlock: (&raw mut textlock).cast(),
    // offsetof(buf_T, b_p_ts), offsetof(buf_T, b_p_vts_array),
    // offsetof(win_T, w_p_lcs_chars) + offsetof(lcs_chars_T, tab1)
    preview_width_offsets: [10696, 10784, 220],
    // SAFETY (both): the Rust callbacks have the field's C ABI argument and return types;
    // only the unwind flavour differs.
    buffer_set_lines: unsafe {
        mem::transmute::<
            unsafe extern "C-unwind" fn(
                u64,
                i32,
                i64,
                i64,
                bool,
                ApiArray,
                *mut crate::allocation::Arena,
                *mut crate::decoration::ApiError,
            ),
            unsafe extern "C" fn(
                u64,
                i32,
                i64,
                i64,
                bool,
                ApiArray,
                *mut crate::ui::Arena,
                *mut crate::decoration::ApiError,
            ),
        >(crate::api::incoming::reovim_api_direct_nvim_buf_set_lines)
    },
    free_array: unsafe {
        mem::transmute::<unsafe extern "C-unwind" fn(ApiArray), unsafe extern "C" fn(ApiArray)>(
            crate::api::incoming::reovim_api_direct_api_free_array,
        )
    },
    block_autocmds,
    unblock_autocmds,
    no_undo_sync: (&raw mut no_u_sync).cast(),
    // offsetof(win_T, w_p_wfb)
    window_fixed_buffer: 984,
    // UPD_NOT_VALID
    redraw_not_valid: 40,
    visual_select: (&raw const VIsual_select).cast(),
    finish_operator: (&raw const finish_op).cast(),
    mouse_events: (&raw const p_mousemev).cast(),
    option_event: ui_call_option_set,
    // K_UP, K_MOUSEUP, K_DOWN, K_MOUSEDOWN, K_RIGHTMOUSE, K_LEFTDRAG, K_RIGHTDRAG,
    // K_MOUSEMOVE, K_LEFTMOUSE, K_LEFTMOUSE_NM, K_RIGHTRELEASE
    keys: [
        -30059, -19709, -25707, -19453, -13053, -11773, -13309, -25853, -11517, -17917, -13565,
    ],
    storage_buffer: (&raw const reovim_storage_buffer_host).cast(),
    file_edit: (&raw const reovim_file_edit_host).cast(),
    // kOptCotFlagPreview, kOptCotFlagPopup
    preview_flags: [8, 16],
    tag_preview: (&raw mut g_do_tagpreview).cast(),
    preview_height: (&raw const p_pvh).cast(),
    printing: (&raw const reovim_printing_host).cast(),
    // kOptSwapfile, kOptBuflisted, kOptBuftype, kOptBufhidden, kOptDiff
    scratch_options: [297, 28, 29, 27, 70],
    // OPT_LOCAL
    local_option: 2,
    // UPD_SOME_VALID
    redraw_some_valid: 35,
    // HLF_PSB, HLF_PST, HLF_PNI, HLF_PNK, HLF_PNX, HLF_PSI, HLF_PSK, HLF_PSX, HLF_PBR
    render_highlights: [49, 50, 41, 45, 47, 42, 46, 48, 51],
    // offsetof(win_T, w_p_fcs_chars) + offsetof(fcs_chars_T, trunc / truncrl)
    truncation: [356, 360],
    // offsetof(WinConfig, shadow), offsetof(WinConfig, border_attr)
    border_shadow: 65,
    border_attributes: 356,
    popup_blend: (&raw const p_pb).cast(),
    // SAFETY: `(char *(*)(size_t))xmalloc`, the cast of the original initializer.
    text_alloc: unsafe {
        mem::transmute::<unsafe extern "C" fn(usize) -> *mut c_void, crate::text::Alloc>(xmalloc)
    },
};

const HOST: *const Host = &raw const reovim_pum_host;

/// `sizeof(exarg_T)`: the `exarg_T ea;` scratch of the entry points and `exarg_size`.
const EXARG_SIZE: usize = 192;
/// `sizeof(save_state_T)`: the `save_state_T saved;` scratch.
const SAVE_STATE_SIZE: usize = 224;
/// `sizeof(WinConfig)`: the `WinConfig config;` scratch.
const WIN_CONFIG_SIZE: usize = 480;

/// Uninitialized stack storage with the size and alignment (8) of a C local.
#[repr(C, align(8))]
struct Scratch<const N: usize>(mem::MaybeUninit<[u8; N]>);
impl<const N: usize> Scratch<N> {
    fn new() -> Self {
        Self(mem::MaybeUninit::uninit())
    }
    fn as_ptr(&mut self) -> *mut c_void {
        self.0.as_mut_ptr().cast()
    }
}

pub(super) unsafe fn redraw_with_host(h: *const Host) {
    unsafe { super::reovim_pum_redraw(Scratch::<WIN_CONFIG_SIZE>::new().as_ptr(), h) }
}

// C entry points of the retired `popupmenu.c`, calling the Rust controllers directly.
macro_rules! entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)$(->$ret:ty)?,$body:expr)=>{
 /// # Safety
 /// Retains the C entry point of the retired `popupmenu.c`; Native editor state is live.
 #[unsafe(export_name = $c)] pub unsafe extern "C" fn $name($($arg:$ty),*)$(->$ret)?{unsafe{$body}}
}}
entry!("pum_display",pum_display,(array:*mut PopupItem,size:i32,selected:i32,array_changed:bool,cmd_startcol:i32),
    super::reovim_pum_display(array,size,selected,array_changed,cmd_startcol,Scratch::<WIN_CONFIG_SIZE>::new().as_ptr(),HOST));
entry!(
    "pum_redraw",
    pum_redraw,
    (),
    super::reovim_pum_redraw(Scratch::<WIN_CONFIG_SIZE>::new().as_ptr(), HOST)
);
entry!("pum_set_info",pum_set_info,(selected:i32,info:*mut u8)->*mut c_void,
    super::reovim_pum_set_info(selected,info,Scratch::<WIN_CONFIG_SIZE>::new().as_ptr(),HOST));
entry!("pum_undisplay",pum_undisplay,(immediate:bool),super::reovim_pum_undisplay(immediate,HOST));
entry!(
    "pum_check_clear",
    pum_check_clear,
    (),
    super::reovim_pum_check_clear(HOST)
);
entry!("pum_clear", pum_clear, (), super::reovim_pum_clear(HOST));
entry!("pum_visible",pum_visible,()->bool,super::reovim_pum_visible(HOST));
entry!("pum_drawn",pum_drawn,()->bool,super::reovim_pum_drawn(HOST));
entry!(
    "pum_invalidate",
    pum_invalidate,
    (),
    super::reovim_pum_invalidate(HOST)
);
entry!(
    "pum_recompose",
    pum_recompose,
    (),
    super::reovim_pum_recompose(HOST)
);
entry!("pum_ext_select_item",pum_ext_select_item,(item:i32,insert:bool,finish:bool),
    super::reovim_pum_ext_select_item(item,insert,finish,HOST));
entry!("pum_get_height",pum_get_height,()->i32,super::reovim_pum_get_height(HOST));
entry!("pum_set_event_info",pum_set_event_info,(dict:*mut crate::value::Dict),super::reovim_pum_set_event_info(dict,HOST));
entry!("pum_show_popupmenu",pum_show_popupmenu,(menu:*mut Menu),
    super::reovim_pum_show_popupmenu(menu,Scratch::<EXARG_SIZE>::new().as_ptr(),Scratch::<SAVE_STATE_SIZE>::new().as_ptr(),
        Scratch::<WIN_CONFIG_SIZE>::new().as_ptr(),HOST));
entry!("pum_make_popup",pum_make_popup,(path_name:*const u8,use_mouse_pos:i32),
    super::reovim_pum_make_popup(path_name,use_mouse_pos,Scratch::<EXARG_SIZE>::new().as_ptr(),
        Scratch::<SAVE_STATE_SIZE>::new().as_ptr(),Scratch::<WIN_CONFIG_SIZE>::new().as_ptr(),HOST));
entry!(
    "pum_ui_flush",
    pum_ui_flush,
    (),
    super::reovim_pum_ui_flush(HOST)
);
