//! Retired `ui_compositor.c` (REOVIM_RUST_CORE): its non-static C entry points, the
//! `reovim_compositor_host` table, the file-scope state it pointed at (the `layers` vector,
//! the compose line buffers, the message-row tracking and the redraw-debug highlight ids)
//! and the five `static` callbacks it named now live here. Every scalar host field is the
//! value of the original C initializer and every pointer names the same object or function
//! (checked by `tests/render_retired_grid_compositor_verify.py`).
#![allow(non_upper_case_globals)]
use super::{
    CompositorHost, Grid, Layers, reovim_ui_comp_attach, reovim_ui_comp_compose_grid,
    reovim_ui_comp_detach, reovim_ui_comp_free_all_mem, reovim_ui_comp_get_grid_at_coord,
    reovim_ui_comp_grid_cursor_goto, reovim_ui_comp_grid_resize, reovim_ui_comp_grid_scroll,
    reovim_ui_comp_init, reovim_ui_comp_layers_adjust, reovim_ui_comp_mouse_focus,
    reovim_ui_comp_msg_set_pos, reovim_ui_comp_put_grid, reovim_ui_comp_raise_grid,
    reovim_ui_comp_raw_line, reovim_ui_comp_remove_grid, reovim_ui_comp_set_grid,
    reovim_ui_comp_set_screen_valid, reovim_ui_comp_should_draw, reovim_ui_comp_syn_init,
};
use crate::{decoration::ApiString, ui::RemoteUi};
use core::{ffi::c_void, ptr};

// Declarations mirror the C prototypes; other modules spell some of the same symbols with
// other pointee types.
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static reovim_window_host: crate::value::window::WindowHost;
    static reovim_ui_host: crate::ui::UiHost;
    static reovim_highlight_group_boundary_host: crate::highlight_group::boundary::BoundaryHost;
    static reovim_highlight_group_host: crate::highlight_group::GroupHost;
    static reovim_grid_host: crate::grid::controller::Host;
    static mut default_grid: Grid;
    static mut msg_grid: Grid;
    static Rows: i32;
    static Columns: i32;
    static rdb_flags: u32;
    static p_wd: i64;
    static hl_attr_active: *const i32;
    fn ui_composed_call_grid_cursor_goto(grid: i64, row: i64, col: i64);
    fn ui_composed_call_raw_line(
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
    fn ui_composed_call_grid_scroll(
        grid: i64,
        top: i64,
        bot: i64,
        left: i64,
        right: i64,
        rows: i64,
        cols: i64,
    );
    fn ui_composed_call_grid_resize(grid: i64, width: i64, height: i64);
    fn ui_call_flush();
    fn xrealloc(ptr: *mut c_void, size: usize) -> *mut c_void;
    fn logmsg(
        level: i32,
        context: *const u8,
        func_name: *const u8,
        line_num: i32,
        eol: bool,
        fmt: *const u8,
        ...
    ) -> bool;
}

// Values of the C constants named by the retired initializer.
/// `kOptRdbFlagCompositor`, `kOptRdbFlagInvalid`.
const RDB_COMPOSITOR: u32 = 1;
const RDB_INVALID: u32 = 4;
/// `HLF_MSGSEP`.
const HLF_MSGSEP: usize = 61;
/// `schar_from_ascii(' ')`.
const SPACE: u32 = u32::from_ne_bytes([b' ', 0, 0, 0]);
/// U+2800 BRAILLE PATTERN BLANK as an schar (`0xe2a08000` big endian, `0x0080a0e2` little).
const BRAILLE_SPACE: u32 = if cfg!(target_endian = "big") {
    0xe2a0_8000
} else {
    0x0080_a0e2
};

// File-scope state of the retired file.
static mut composed_uis: i32 = 0;
/// `kvec_t(ScreenGrid *) layers` (non-static in C).
#[unsafe(no_mangle)]
pub static mut layers: Layers = Layers {
    size: 0,
    capacity: 0,
    items: ptr::null_mut(),
};
static mut bufsize: usize = 0;
static mut linebuf: *mut u32 = ptr::null_mut();
static mut attrbuf: *mut i32 = ptr::null_mut();
static mut chk_width: i32 = 0;
static mut chk_height: i32 = 0;
static mut curgrid: *mut Grid = ptr::null_mut();
static mut valid_screen: bool = true;
static mut msg_current_row: i32 = i32::MAX;
static mut msg_was_scrolled: bool = false;
static mut msg_sep_row: i32 = -1;
static mut msg_sep_char: u32 = SPACE;
static mut dbghl_normal: i32 = 0;
static mut dbghl_clear: i32 = 0;
static mut dbghl_composed: i32 = 0;
static mut dbghl_recompose: i32 = 0;

// `static` C callbacks of the retired file, ported one to one. `#ifndef NDEBUG` and
// `NVIM_LOG_DEBUG` (Debug builds) map to `debug_assertions`.
unsafe extern "C" fn reovim_compositor_reserve(count: usize) {
    unsafe {
        if count > layers.capacity {
            // kv_resize(layers, layers.capacity ? layers.capacity * 2 : 8)
            layers.capacity = if layers.capacity != 0 {
                layers.capacity * 2
            } else {
                8
            };
            layers.items = xrealloc(
                layers.items.cast(),
                size_of::<*mut Grid>() * layers.capacity,
            )
            .cast();
        }
    }
}
unsafe extern "C" fn reovim_compositor_separator_highlight() -> i32 {
    // HL_ATTR(HLF_MSGSEP)
    unsafe { *hl_attr_active.add(HLF_MSGSEP) }
}
unsafe extern "C" fn reovim_compositor_invalid_position(row: bool, value: i64, grid: i64) {
    if cfg!(debug_assertions) {
        let func = c"reovim_compositor_invalid_position";
        let fmt = if row {
            c"compositor: invalid row %lld on grid %lld"
        } else {
            c"compositor: invalid last column %lld on grid %lld"
        };
        unsafe {
            logmsg(
                1, // LOGLVL_DBG
                ptr::null(),
                func.as_ptr().cast(),
                line!() as i32,
                true,
                fmt.as_ptr().cast(),
                value,
                grid,
            );
        }
    }
}
unsafe extern "C" fn reovim_compositor_check_size(row: i64, endcol: i64) {
    if cfg!(debug_assertions) {
        unsafe {
            assert!(endcol <= chk_width as i64);
            assert!(row < chk_height as i64);
        }
    }
}
unsafe extern "C" fn reovim_compositor_resized(width: i32, height: i32) {
    if cfg!(debug_assertions) {
        unsafe {
            chk_width = width;
            chk_height = height;
        }
    }
}

#[repr(transparent)]
pub struct NativeCallback(*const ());
// SAFETY: immutable list of function addresses.
unsafe impl Sync for NativeCallback {}
/// The ported static callbacks, in this order, for the verify test: reserve, separator
/// highlight, invalid position, check size, resized.
#[unsafe(no_mangle)]
pub static reovim_compositor_native_callbacks: [NativeCallback; 5] = [
    NativeCallback(reovim_compositor_reserve as *const ()),
    NativeCallback(reovim_compositor_separator_highlight as *const ()),
    NativeCallback(reovim_compositor_invalid_position as *const ()),
    NativeCallback(reovim_compositor_check_size as *const ()),
    NativeCallback(reovim_compositor_resized as *const ()),
];

// SAFETY: the table is immutable; its pointers name process-lifetime objects.
unsafe impl Sync for CompositorHost {}

#[unsafe(no_mangle)]
pub static reovim_compositor_host: CompositorHost = CompositorHost {
    windows: &raw const reovim_window_host,
    layers: &raw mut layers,
    current: &raw mut curgrid,
    default_grid: &raw mut default_grid,
    message_grid: &raw mut msg_grid,
    composed_uis: &raw mut composed_uis,
    screen_valid: &raw mut valid_screen,
    message_row: &raw mut msg_current_row,
    message_scrolled: &raw mut msg_was_scrolled,
    separator_row: &raw mut msg_sep_row,
    separator_char: &raw mut msg_sep_char,
    buffer_size: &raw mut bufsize,
    chars: &raw mut linebuf,
    attrs: &raw mut attrbuf,
    rows: &raw const Rows,
    columns: &raw const Columns,
    debug_flags: &raw const rdb_flags,
    debug_compositor: RDB_COMPOSITOR,
    debug_invalid: RDB_INVALID,
    write_delay: &raw const p_wd,
    debug_normal: &raw const dbghl_normal,
    debug_clear: &raw const dbghl_clear,
    debug_composed: &raw const dbghl_composed,
    debug_recompose: &raw const dbghl_recompose,
    space: SPACE,
    braille_space: BRAILLE_SPACE,
    reserve_layers: reovim_compositor_reserve,
    cursor_event: ui_composed_call_grid_cursor_goto,
    raw_event: ui_composed_call_raw_line,
    scroll_event: ui_composed_call_grid_scroll,
    resize_event: ui_composed_call_grid_resize,
    flush: ui_call_flush,
    sleep: crate::os_time::entry_os_sleep,
    separator_highlight: reovim_compositor_separator_highlight,
    invalid_position: reovim_compositor_invalid_position,
    check_size: reovim_compositor_check_size,
    resized: reovim_compositor_resized,
    ui: &raw const reovim_ui_host,
    groups: &raw const reovim_highlight_group_boundary_host,
    grids: &raw const reovim_grid_host,
};

const H: *const CompositorHost = &raw const reovim_compositor_host;

// C entry points of the retired file.
macro_rules! entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
 /// # Safety
 /// Retains the C entry point of the retired `ui_compositor.c`; same contract as the C function.
 #[unsafe(export_name = $c)] pub unsafe extern "C" fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
}}
entry!("ui_comp_init",entry_ui_comp_init,()->(),reovim_ui_comp_init(H));
// `#ifdef EXITFREE` in C; exported unconditionally (unused unless the C side defines EXITFREE).
entry!("ui_comp_free_all_mem",entry_ui_comp_free_all_mem,()->(),reovim_ui_comp_free_all_mem(H));
entry!("ui_comp_syn_init",entry_ui_comp_syn_init,()->(),
    reovim_ui_comp_syn_init(&raw const reovim_highlight_group_host,H));
entry!("ui_comp_attach",entry_ui_comp_attach,(ui:*mut RemoteUi)->(),reovim_ui_comp_attach(ui,H));
entry!("ui_comp_detach",entry_ui_comp_detach,(ui:*mut RemoteUi)->(),reovim_ui_comp_detach(ui,H));
entry!("ui_comp_should_draw",entry_ui_comp_should_draw,()->bool,reovim_ui_comp_should_draw(H));
entry!("ui_comp_layers_adjust",entry_ui_comp_layers_adjust,(layer_idx:usize,raise:bool)->(),
    reovim_ui_comp_layers_adjust(layer_idx,raise,H));
entry!("ui_comp_put_grid",entry_ui_comp_put_grid,(grid:*mut Grid,row:i32,col:i32,height:i32,width:i32,valid:bool,on_top:bool)->bool,
    reovim_ui_comp_put_grid(grid,row,col,height,width,valid,on_top,H));
entry!("ui_comp_remove_grid",entry_ui_comp_remove_grid,(grid:*mut Grid)->(),reovim_ui_comp_remove_grid(grid,H));
entry!("ui_comp_set_grid",entry_ui_comp_set_grid,(handle:i32)->bool,reovim_ui_comp_set_grid(handle,H));
entry!("ui_comp_raise_grid",entry_ui_comp_raise_grid,(grid:*mut Grid,new_index:usize)->(),
    reovim_ui_comp_raise_grid(grid,new_index,H));
entry!("ui_comp_grid_cursor_goto",entry_ui_comp_grid_cursor_goto,(grid_handle:i64,r:i64,c:i64)->(),
    reovim_ui_comp_grid_cursor_goto(grid_handle,r,c,H));
entry!("ui_comp_mouse_focus",entry_ui_comp_mouse_focus,(row:i32,col:i32)->*mut Grid,
    reovim_ui_comp_mouse_focus(row,col,H));
entry!("ui_comp_get_grid_at_coord",entry_ui_comp_get_grid_at_coord,(row:i32,col:i32)->*mut Grid,
    reovim_ui_comp_get_grid_at_coord(row,col,H));
entry!("ui_comp_compose_grid",entry_ui_comp_compose_grid,(grid:*mut Grid)->(),reovim_ui_comp_compose_grid(grid,H));
entry!("ui_comp_raw_line",entry_ui_comp_raw_line,(grid:i64,row:i64,startcol:i64,endcol:i64,clearcol:i64,
    clearattr:i64,flags:i32,chunk:*const u32,attrs:*const i32)->(),
    reovim_ui_comp_raw_line(grid,row,startcol,endcol,clearcol,clearattr,flags,chunk,attrs,H));
entry!("ui_comp_set_screen_valid",entry_ui_comp_set_screen_valid,(valid:bool)->bool,
    reovim_ui_comp_set_screen_valid(valid,H));
entry!("ui_comp_msg_set_pos",entry_ui_comp_msg_set_pos,(grid:i64,row:i64,scrolled:bool,sep_char:ApiString,
    zindex:i64,compindex:i64)->(),
    reovim_ui_comp_msg_set_pos(grid,row,scrolled,sep_char,zindex,compindex,H));
entry!("ui_comp_grid_scroll",entry_ui_comp_grid_scroll,(grid:i64,top:i64,bot:i64,left:i64,right:i64,rows:i64,cols:i64)->(),
    reovim_ui_comp_grid_scroll(grid,top,bot,left,right,rows,cols,H));
entry!("ui_comp_grid_resize",entry_ui_comp_grid_resize,(grid:i64,width:i64,height:i64)->(),
    reovim_ui_comp_grid_resize(grid,width,height,H));
