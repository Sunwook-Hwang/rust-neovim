//! Retired `grid.c` (REOVIM_RUST_CORE): its non-static C entry points, the
//! `reovim_grid_host` table, the file-scope state it pointed at (line buffer size, the
//! `grid_line_*` cursor, the glyph cache, the last grid handle) and the five glyph-cache
//! callbacks now live here. Every scalar host field is the value of the original C
//! initializer and every pointer names the same object or function (checked by
//! `tests/render_retired_grid_compositor_verify.py`).
#![allow(non_upper_case_globals)]
use super::controller::{Host, View, abi};
use crate::{
    compositor::Grid,
    decoration::ApiString,
    garray::ArrayHost,
    maps::{MapHash, Set},
};
use core::{
    ffi::{c_char, c_void},
    ptr,
};

// Declarations mirror the C prototypes; other modules spell some of the same symbols with
// other pointee types.
#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    static reovim_array_host: ArrayHost;
    static reovim_allocation_host: crate::allocation::AllocationHost;
    static reovim_option_host: crate::options::OptionHost;
    static reovim_regex_host: crate::regex::RegexHost;
    static reovim_highlight_core_host: crate::highlight::core::Host;
    static reovim_window_host: crate::value::window::WindowHost;
    static reovim_decoration_host: crate::decoration::DecorationHost;
    static reovim_ui_host: crate::ui::UiHost;
    static mut linebuf_char: *mut u32;
    static mut linebuf_attr: *mut i32;
    static mut linebuf_vcol: *mut i32;
    static mut linebuf_scratch: *mut c_void;
    static full_screen: bool;
    static rdb_flags: u32;
    static exmode_active: bool;
    static mut default_grid: Grid;
    static p_arshape: i32;
    static p_tbidi: i32;
    static resizing_screen: bool;
    static mut msg_grid: Grid;
    static mut hl_attr_active: *mut i32;
    fn ui_call_grid_scroll(
        grid: i64,
        top: i64,
        bot: i64,
        left: i64,
        right: i64,
        rows: i64,
        cols: i64,
    );
    fn ui_call_grid_resize(grid: i64, width: i64, height: i64);
    fn utf8proc_grapheme_break(c1: i32, c2: i32) -> bool;
}

// Values of the C constants named by the retired initializer.
/// `kOptRdbFlagInvalid`, `kOptRdbFlagNodelta`.
const RDB_INVALID: u32 = 4;
const RDB_NODELTA: u32 = 8;
/// `SLF_RIGHTLEFT`, `SLF_WRAP`, `SLF_INC_VCOL`.
const SLF_RIGHTLEFT: i32 = 1;
const SLF_WRAP: i32 = 2;
const SLF_INC_VCOL: i32 = 4;
/// `DEFAULT_GRID_HANDLE`.
const DEFAULT_GRID_HANDLE: i32 = 1;
/// `offsetof(win_T, w_grid)`, `w_grid_alloc`, `w_height_outer`, `w_width_outer`,
/// `w_lines_size`, `w_lines_valid`, `w_lines`, `w_config` + `offsetof(WinConfig, border)`,
/// `w_redr_border`, `w_winrow_off`, `w_wincol_off`.
const WIN_OFFSETS: [usize; 11] = [10304, 10320, 532, 536, 632, 620, 624, 10488, 701, 492, 496];
/// `offsetof(WinConfig, border_attr)`, `border_chars`, `title`, `title_width`, `title_pos`,
/// `title_chunks`, `footer`, `footer_width`, `footer_pos`, `footer_chunks`.
const CONFIG_OFFSETS: [usize; 10] = [356, 66, 388, 424, 392, 400, 428, 464, 432, 440];
/// `sizeof(wline_T)`.
const LINE_SIZE: usize = 16;
/// `HLF_BTITLE`, `HLF_BFOOTER`.
const BORDER_HL: [i32; 2] = [68, 69];

// File-scope state of the retired file.
static mut linebuf_size: usize = 0;
static mut glyph_cache: Set = Set {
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
};
static mut grid_line_grid: *mut Grid = ptr::null_mut();
static mut grid_line_row: i32 = -1;
static mut grid_line_coloff: i32 = 0;
static mut grid_line_maxcol: i32 = 0;
static mut grid_line_first: i32 = i32::MAX;
static mut grid_line_last: i32 = 0;
static mut grid_line_clear_to: i32 = 0;
static mut grid_line_bg_attr: i32 = 0;
static mut grid_line_clear_attr: i32 = 0;
static mut grid_line_flags: i32 = 0;
static mut reovim_grid_last_handle: i32 = DEFAULT_GRID_HANDLE;

// `static` C callbacks of the retired file, ported one to one.
unsafe extern "C" fn reovim_grid_glyph_insert(buf: *const u8, len: usize) -> u32 {
    // `set_put_idx(glyph, &glyph_cache, s, &status)`
    let mut status = 0;
    let key = ApiString {
        data: buf.cast_mut(),
        size: len,
    };
    unsafe {
        crate::maps::reovim_mh_put_glyph(
            &raw mut glyph_cache,
            key,
            &mut status,
            &raw const reovim_array_host,
        )
    }
}
unsafe extern "C" fn reovim_grid_glyph_at(idx: u32) -> *const u8 {
    unsafe {
        debug_assert!(idx < glyph_cache.hash.keys);
        glyph_cache.keys.add(idx as usize)
    }
}
unsafe extern "C" fn reovim_grid_glyph_count() -> usize {
    unsafe { glyph_cache.hash.keys as usize }
}
unsafe extern "C" fn reovim_grid_glyph_destroy() {
    unsafe { crate::maps::reovim_set_destroy(&raw mut glyph_cache, &raw const reovim_array_host) }
}
unsafe extern "C" fn reovim_grid_glyph_clear() {
    unsafe { crate::maps::reovim_mh_clear(&raw mut glyph_cache.hash, &raw const reovim_array_host) }
}

#[repr(transparent)]
pub struct NativeCallback(*const ());
// SAFETY: immutable list of function addresses.
unsafe impl Sync for NativeCallback {}
/// The ported static callbacks, in this order, for the verify test: insert, at, count,
/// clear, destroy.
#[unsafe(no_mangle)]
pub static reovim_grid_native_callbacks: [NativeCallback; 5] = [
    NativeCallback(reovim_grid_glyph_insert as *const ()),
    NativeCallback(reovim_grid_glyph_at as *const ()),
    NativeCallback(reovim_grid_glyph_count as *const ()),
    NativeCallback(reovim_grid_glyph_clear as *const ()),
    NativeCallback(reovim_grid_glyph_destroy as *const ()),
];

// SAFETY: the table is immutable; its pointers name process-lifetime objects.
unsafe impl Sync for Host {}

#[unsafe(no_mangle)]
pub static reovim_grid_host: Host = Host {
    size: &raw mut linebuf_size,
    chars: &raw mut linebuf_char,
    attrs: &raw mut linebuf_attr,
    vcols: &raw mut linebuf_vcol,
    scratch: &raw mut linebuf_scratch,
    grid: &raw mut grid_line_grid,
    row: &raw mut grid_line_row,
    col: &raw mut grid_line_coloff,
    max: &raw mut grid_line_maxcol,
    first: &raw mut grid_line_first,
    last: &raw mut grid_line_last,
    clear: &raw mut grid_line_clear_to,
    bg: &raw mut grid_line_bg_attr,
    clear_attr: &raw mut grid_line_clear_attr,
    flags: &raw mut grid_line_flags,
    full_screen: &raw const full_screen,
    debug: &raw const rdb_flags,
    invalid: RDB_INVALID,
    nodelta: RDB_NODELTA,
    exmode: &raw const exmode_active,
    rightleft: SLF_RIGHTLEFT,
    wrap: SLF_WRAP,
    inc_vcol: SLF_INC_VCOL,
    default: &raw mut default_grid,
    allocation: &raw const reovim_allocation_host,
    glyph_insert: reovim_grid_glyph_insert,
    glyph_at: reovim_grid_glyph_at,
    glyph_count: reovim_grid_glyph_count,
    glyph_clear: reovim_grid_glyph_clear,
    scroll: ui_call_grid_scroll,
    arabic: &raw const p_arshape,
    bidi: &raw const p_tbidi,
    options: &raw const reovim_option_host,
    regex: &raw const reovim_regex_host,
    arabic_host: &raw const crate::regex::REOVIM_ARABIC_HOST.0,
    first_break: utf8proc_grapheme_break,
    last_handle: &raw mut reovim_grid_last_handle,
    highlight: &raw const reovim_highlight_core_host,
    windows: &raw const reovim_window_host,
    win_offsets: WIN_OFFSETS,
    config_offsets: CONFIG_OFFSETS,
    line_size: LINE_SIZE,
    resizing: &raw const resizing_screen,
    resize: ui_call_grid_resize,
    message_grid: &raw mut msg_grid,
    glyph_destroy: reovim_grid_glyph_destroy,
    default_hl: &raw mut hl_attr_active,
    border_hl: BORDER_HL,
    decoration: &raw const reovim_decoration_host,
    ui: &raw const reovim_ui_host,
};

const H: *const Host = &raw const reovim_grid_host;

// C entry points of the retired file.
macro_rules! entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
 /// # Safety
 /// Retains the C entry point of the retired `grid.c`; same contract as the C function.
 #[unsafe(export_name = $c)] pub unsafe extern "C" fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
}}
type Window = *mut c_void;
entry!("grid_adjust",entry_grid_adjust,(grid:*mut View,row_off:*mut i32,col_off:*mut i32)->*mut Grid,
    abi::reovim_grid_grid_adjust(grid,row_off,col_off,H));
entry!("schar_from_str",entry_schar_from_str,(s:*const u8)->u32,abi::reovim_grid_schar_from_str(s,H));
entry!("schar_from_buf",entry_schar_from_buf,(buf:*const u8,len:usize)->u32,
    abi::reovim_grid_schar_from_buf(buf,len,H));
entry!("schar_cache_clear_if_full",entry_schar_cache_clear_if_full,()->bool,
    abi::reovim_grid_schar_cache_clear_if_full(H));
entry!("schar_cache_clear",entry_schar_cache_clear,()->(),abi::reovim_grid_schar_cache_clear(H));
entry!("schar_high",entry_schar_high,(sc:u32)->bool,abi::reovim_grid_schar_high(sc,H));
entry!("schar_get",entry_schar_get,(buf_out:*mut u8,sc:u32)->usize,abi::reovim_grid_schar_get(buf_out,sc,H));
entry!("schar_get_adv",entry_schar_get_adv,(buf_out:*mut *mut u8,sc:u32)->usize,
    abi::reovim_grid_schar_get_adv(buf_out,sc,H));
entry!("schar_len",entry_schar_len,(sc:u32)->usize,abi::reovim_grid_schar_len(sc,H));
entry!("schar_cells",entry_schar_cells,(sc:u32)->i32,abi::reovim_grid_schar_cells(sc,H));
entry!("schar_get_first_codepoint",entry_schar_get_first_codepoint,(sc:u32)->i32,
    abi::reovim_grid_schar_get_first_codepoint(sc,H));
entry!("schar_get_ascii",entry_schar_get_ascii,(sc:u32)->c_char,abi::reovim_grid_schar_get_ascii(sc,H));
entry!("line_do_arabic_shape",entry_line_do_arabic_shape,(buf:*mut u32,cols:i32)->(),
    abi::reovim_grid_line_do_arabic_shape(buf,cols,H));
entry!("grid_clear_line",entry_grid_clear_line,(grid:*mut Grid,off:usize,width:i32,valid:bool)->(),
    abi::reovim_grid_grid_clear_line(grid,off,width,valid,H));
entry!("grid_invalidate",entry_grid_invalidate,(grid:*mut Grid)->(),abi::reovim_grid_grid_invalidate(grid,H));
entry!("grid_getchar",entry_grid_getchar,(grid:*mut Grid,row:i32,col:i32,attrp:*mut i32)->u32,
    abi::reovim_grid_grid_getchar(grid,row,col,attrp,H));
entry!("grid_line_start",entry_grid_line_start,(view:*mut View,row:i32)->(),
    abi::reovim_grid_grid_line_start(view,row,H));
entry!("screengrid_line_start",entry_screengrid_line_start,(grid:*mut Grid,row:i32,col:i32)->(),
    abi::reovim_grid_screengrid_line_start(grid,row,col,H));
entry!("grid_line_getchar",entry_grid_line_getchar,(col:i32,attr:*mut i32)->u32,
    abi::reovim_grid_grid_line_getchar(col,attr,H));
entry!("grid_line_put_schar",entry_grid_line_put_schar,(col:i32,schar:u32,attr:i32)->(),
    abi::reovim_grid_grid_line_put_schar(col,schar,attr,H));
entry!("grid_line_puts",entry_grid_line_puts,(col:i32,text:*const u8,textlen:i32,attr:i32)->i32,
    abi::reovim_grid_grid_line_puts(col,text,textlen,attr,H));
entry!("grid_line_fill",entry_grid_line_fill,(start_col:i32,end_col:i32,sc:u32,attr:i32)->i32,
    abi::reovim_grid_grid_line_fill(start_col,end_col,sc,attr,H));
entry!("grid_line_clear_end",entry_grid_line_clear_end,(start_col:i32,end_col:i32,bg_attr:i32,clear_attr:i32)->(),
    abi::reovim_grid_grid_line_clear_end(start_col,end_col,bg_attr,clear_attr,H));
entry!("grid_line_cursor_goto",entry_grid_line_cursor_goto,(col:i32)->(),
    abi::reovim_grid_grid_line_cursor_goto(col,H));
entry!("grid_line_mirror",entry_grid_line_mirror,(width:i32)->(),abi::reovim_grid_grid_line_mirror(width,H));
entry!("linebuf_mirror",entry_linebuf_mirror,(firstp:*mut i32,lastp:*mut i32,clearp:*mut i32,width:i32)->(),
    abi::reovim_grid_linebuf_mirror(firstp,lastp,clearp,width,H));
entry!("grid_line_flush",entry_grid_line_flush,()->(),abi::reovim_grid_grid_line_flush(H));
entry!("grid_line_flush_if_valid_row",entry_grid_line_flush_if_valid_row,()->(),
    abi::reovim_grid_grid_line_flush_if_valid_row(H));
entry!("grid_clear",entry_grid_clear,(grid:*mut View,start_row:i32,end_row:i32,start_col:i32,end_col:i32,attr:i32)->(),
    abi::reovim_grid_grid_clear(grid,start_row,end_row,start_col,end_col,attr,H));
entry!("grid_put_linebuf",entry_grid_put_linebuf,(grid:*mut Grid,row:i32,coloff:i32,col:i32,endcol:i32,
    clear_width:i32,bg_attr:i32,clear_attr:i32,last_vcol:i32,flags:i32)->(),
    abi::reovim_grid_grid_put_linebuf(grid,row,coloff,col,endcol,clear_width,bg_attr,clear_attr,last_vcol,flags,H));
entry!("grid_alloc",entry_grid_alloc,(grid:*mut Grid,rows:i32,columns:i32,copy:bool,valid:bool)->(),
    abi::reovim_grid_grid_alloc(grid,rows,columns,copy,valid,H));
entry!("grid_free",entry_grid_free,(grid:*mut Grid)->(),abi::reovim_grid_grid_free(grid,H));
// `#ifdef EXITFREE` in C; exported unconditionally (unused unless the C side defines EXITFREE).
entry!("grid_free_all_mem",entry_grid_free_all_mem,()->(),abi::reovim_grid_grid_free_all_mem(H));
entry!("win_grid_alloc",entry_win_grid_alloc,(wp:Window)->(),abi::reovim_grid_win_grid_alloc(wp,H));
entry!("grid_assign_handle",entry_grid_assign_handle,(grid:*mut Grid)->(),
    abi::reovim_grid_grid_assign_handle(grid,H));
entry!("grid_ins_lines",entry_grid_ins_lines,(grid:*mut Grid,row:i32,line_count:i32,end:i32,col:i32,width:i32)->(),
    abi::reovim_grid_grid_ins_lines(grid,row,line_count,end,col,width,H));
entry!("grid_del_lines",entry_grid_del_lines,(grid:*mut Grid,row:i32,line_count:i32,end:i32,col:i32,width:i32)->(),
    abi::reovim_grid_grid_del_lines(grid,row,line_count,end,col,width,H));
entry!("grid_draw_border",entry_grid_draw_border,(grid:*mut Grid,config:*mut c_void,adj:*mut i32,winbl:i32,hl_attr:*mut i32)->(),
    abi::reovim_grid_grid_draw_border(grid,config,adj,winbl,hl_attr,H));
entry!("get_win_by_grid_handle",entry_get_win_by_grid_handle,(handle:i32)->Window,
    abi::reovim_grid_get_win_by_grid_handle(handle,H));
entry!("schar_from_char",entry_schar_from_char,(c:i32)->u32,abi::reovim_grid_schar_from_char(c,H));
