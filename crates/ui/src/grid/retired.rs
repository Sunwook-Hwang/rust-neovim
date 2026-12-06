//! Retired `grid.c` (REOVIM_RUST_CORE): its non-static C entry points, the
//! `reovim_grid_host` table, the file-scope state it pointed at (line buffer size, the
//! `grid_line_*` cursor, the glyph cache, the last grid handle) and the five glyph-cache
//! callbacks now live here. Every scalar host field is the value of the original C
//! initializer and every pointer names the same object or function (checked by
//! `tests/render_retired_grid_compositor_verify.py`).
#![allow(non_upper_case_globals)]
use super::controller::{View, abi};
use crate::{
    compositor::Grid,
    decoration::ApiString,
    maps::{MapHash, Set},
};
use core::{
    ffi::{c_char, c_void},
    ptr,
};
use reovim_base::SyncCell;

// Declarations mirror the C prototypes; other modules spell some of the same symbols with
// other pointee types.

/// `DEFAULT_GRID_HANDLE`.
const DEFAULT_GRID_HANDLE: i32 = 1;

// File-scope state of the retired file.
pub(crate) static linebuf_size: SyncCell<usize> = SyncCell::new(0);
static glyph_cache: SyncCell<Set> = SyncCell::new(Set {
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
});
pub(crate) static grid_line_grid: SyncCell<*mut Grid> = SyncCell::new(ptr::null_mut());
pub(crate) static grid_line_row: SyncCell<i32> = SyncCell::new(-1);
pub(crate) static grid_line_coloff: SyncCell<i32> = SyncCell::new(0);
pub(crate) static grid_line_maxcol: SyncCell<i32> = SyncCell::new(0);
pub(crate) static grid_line_first: SyncCell<i32> = SyncCell::new(i32::MAX);
pub(crate) static grid_line_last: SyncCell<i32> = SyncCell::new(0);
pub(crate) static grid_line_clear_to: SyncCell<i32> = SyncCell::new(0);
pub(crate) static grid_line_bg_attr: SyncCell<i32> = SyncCell::new(0);
pub(crate) static grid_line_clear_attr: SyncCell<i32> = SyncCell::new(0);
pub(crate) static grid_line_flags: SyncCell<i32> = SyncCell::new(0);
pub(crate) static reovim_grid_last_handle: SyncCell<i32> = SyncCell::new(DEFAULT_GRID_HANDLE);

// `static` C callbacks of the retired file, ported one to one.
pub(super) unsafe extern "C" fn reovim_grid_glyph_insert(buf: *const u8, len: usize) -> u32 {
    // `set_put_idx(glyph, &glyph_cache, s, &status)`
    let mut status = 0;
    let key = ApiString {
        data: buf.cast_mut(),
        size: len,
    };
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { crate::maps::reovim_mh_put_glyph(glyph_cache.get(), key, &mut status) }
}
pub(super) unsafe extern "C" fn reovim_grid_glyph_at(idx: u32) -> *const u8 {
    unsafe {
        debug_assert!(idx < (*glyph_cache.get()).hash.keys);
        (*glyph_cache.get()).keys.add(idx as usize)
    }
}
pub(super) unsafe extern "C" fn reovim_grid_glyph_count() -> usize {
    unsafe { (*glyph_cache.get()).hash.keys as usize }
}
pub(super) unsafe extern "C" fn reovim_grid_glyph_destroy() {
    unsafe { crate::maps::reovim_set_destroy(glyph_cache.get()) }
}
pub(super) unsafe extern "C" fn reovim_grid_glyph_clear() {
    unsafe { crate::maps::reovim_mh_clear(&raw mut (*glyph_cache.get()).hash) }
}

// C entry points of the retired file.
macro_rules! entry {($c:literal,$name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
 /// # Safety
 /// Retains the C entry point of the retired `grid.c`; same contract as the C function.
 #[unsafe(export_name = $c)] pub unsafe extern "C" fn $name($($arg:$ty),*)->$ret{unsafe{$body}}
}}
type Window = *mut c_void;
entry!("grid_adjust",entry_grid_adjust,(grid:*mut View,row_off:*mut i32,col_off:*mut i32)->*mut Grid,
    abi::reovim_grid_grid_adjust(grid,row_off,col_off));
entry!("schar_from_str",entry_schar_from_str,(s:*const u8)->u32,abi::reovim_grid_schar_from_str(s));
entry!("schar_from_buf",entry_schar_from_buf,(buf:*const u8,len:usize)->u32,
    abi::reovim_grid_schar_from_buf(buf,len));
entry!("schar_cache_clear_if_full",entry_schar_cache_clear_if_full,()->bool,
    abi::reovim_grid_schar_cache_clear_if_full());
entry!("schar_cache_clear",entry_schar_cache_clear,()->(),abi::reovim_grid_schar_cache_clear());
entry!("schar_high",entry_schar_high,(sc:u32)->bool,abi::reovim_grid_schar_high(sc));
entry!("schar_get",entry_schar_get,(buf_out:*mut u8,sc:u32)->usize,abi::reovim_grid_schar_get(buf_out,sc));
entry!("schar_get_adv",entry_schar_get_adv,(buf_out:*mut *mut u8,sc:u32)->usize,
    abi::reovim_grid_schar_get_adv(buf_out,sc));
entry!("schar_len",entry_schar_len,(sc:u32)->usize,abi::reovim_grid_schar_len(sc));
entry!("schar_cells",entry_schar_cells,(sc:u32)->i32,abi::reovim_grid_schar_cells(sc));
entry!("schar_get_first_codepoint",entry_schar_get_first_codepoint,(sc:u32)->i32,
    abi::reovim_grid_schar_get_first_codepoint(sc));
entry!("schar_get_ascii",entry_schar_get_ascii,(sc:u32)->c_char,abi::reovim_grid_schar_get_ascii(sc) as c_char);
entry!("line_do_arabic_shape",entry_line_do_arabic_shape,(buf:*mut u32,cols:i32)->(),
    abi::reovim_grid_line_do_arabic_shape(buf,cols));
entry!("grid_clear_line",entry_grid_clear_line,(grid:*mut Grid,off:usize,width:i32,valid:bool)->(),
    abi::reovim_grid_grid_clear_line(grid,off,width,valid));
entry!("grid_invalidate",entry_grid_invalidate,(grid:*mut Grid)->(),abi::reovim_grid_grid_invalidate(grid));
entry!("grid_getchar",entry_grid_getchar,(grid:*mut Grid,row:i32,col:i32,attrp:*mut i32)->u32,
    abi::reovim_grid_grid_getchar(grid,row,col,attrp));
entry!("grid_line_start",entry_grid_line_start,(view:*mut View,row:i32)->(),
    abi::reovim_grid_grid_line_start(view,row));
entry!("screengrid_line_start",entry_screengrid_line_start,(grid:*mut Grid,row:i32,col:i32)->(),
    abi::reovim_grid_screengrid_line_start(grid,row,col));
entry!("grid_line_getchar",entry_grid_line_getchar,(col:i32,attr:*mut i32)->u32,
    abi::reovim_grid_grid_line_getchar(col,attr));
entry!("grid_line_put_schar",entry_grid_line_put_schar,(col:i32,schar:u32,attr:i32)->(),
    abi::reovim_grid_grid_line_put_schar(col,schar,attr));
entry!("grid_line_puts",entry_grid_line_puts,(col:i32,text:*const u8,textlen:i32,attr:i32)->i32,
    abi::reovim_grid_grid_line_puts(col,text,textlen,attr));
entry!("grid_line_fill",entry_grid_line_fill,(start_col:i32,end_col:i32,sc:u32,attr:i32)->i32,
    abi::reovim_grid_grid_line_fill(start_col,end_col,sc,attr));
entry!("grid_line_clear_end",entry_grid_line_clear_end,(start_col:i32,end_col:i32,bg_attr:i32,clear_attr:i32)->(),
    abi::reovim_grid_grid_line_clear_end(start_col,end_col,bg_attr,clear_attr));
entry!("grid_line_cursor_goto",entry_grid_line_cursor_goto,(col:i32)->(),
    abi::reovim_grid_grid_line_cursor_goto(col));
entry!("grid_line_mirror",entry_grid_line_mirror,(width:i32)->(),abi::reovim_grid_grid_line_mirror(width));
entry!("linebuf_mirror",entry_linebuf_mirror,(firstp:*mut i32,lastp:*mut i32,clearp:*mut i32,width:i32)->(),
    abi::reovim_grid_linebuf_mirror(firstp,lastp,clearp,width));
entry!("grid_line_flush",entry_grid_line_flush,()->(),abi::reovim_grid_grid_line_flush());
entry!("grid_line_flush_if_valid_row",entry_grid_line_flush_if_valid_row,()->(),
    abi::reovim_grid_grid_line_flush_if_valid_row());
entry!("grid_clear",entry_grid_clear,(grid:*mut View,start_row:i32,end_row:i32,start_col:i32,end_col:i32,attr:i32)->(),
    abi::reovim_grid_grid_clear(grid,start_row,end_row,start_col,end_col,attr));
entry!("grid_put_linebuf",entry_grid_put_linebuf,(grid:*mut Grid,row:i32,coloff:i32,col:i32,endcol:i32,
    clear_width:i32,bg_attr:i32,clear_attr:i32,last_vcol:i32,flags:i32)->(),
    abi::reovim_grid_grid_put_linebuf(grid,row,coloff,col,endcol,clear_width,bg_attr,clear_attr,last_vcol,flags));
entry!("grid_alloc",entry_grid_alloc,(grid:*mut Grid,rows:i32,columns:i32,copy:bool,valid:bool)->(),
    abi::reovim_grid_grid_alloc(grid,rows,columns,copy,valid));
entry!("grid_free",entry_grid_free,(grid:*mut Grid)->(),abi::reovim_grid_grid_free(grid));
// `#ifdef EXITFREE` in C; exported unconditionally (unused unless the C side defines EXITFREE).
entry!("grid_free_all_mem",entry_grid_free_all_mem,()->(),abi::reovim_grid_grid_free_all_mem());
entry!("win_grid_alloc",entry_win_grid_alloc,(wp:Window)->(),abi::reovim_grid_win_grid_alloc(wp));
entry!("grid_assign_handle",entry_grid_assign_handle,(grid:*mut Grid)->(),
    abi::reovim_grid_grid_assign_handle(grid));
entry!("grid_ins_lines",entry_grid_ins_lines,(grid:*mut Grid,row:i32,line_count:i32,end:i32,col:i32,width:i32)->(),
    abi::reovim_grid_grid_ins_lines(grid,row,line_count,end,col,width));
entry!("grid_del_lines",entry_grid_del_lines,(grid:*mut Grid,row:i32,line_count:i32,end:i32,col:i32,width:i32)->(),
    abi::reovim_grid_grid_del_lines(grid,row,line_count,end,col,width));
entry!("grid_draw_border",entry_grid_draw_border,(grid:*mut Grid,config:*mut c_void,adj:*mut i32,winbl:i32,hl_attr:*mut i32)->(),
    abi::reovim_grid_grid_draw_border(grid,config,adj,winbl,hl_attr));
entry!("get_win_by_grid_handle",entry_get_win_by_grid_handle,(handle:i32)->Window,
    abi::reovim_grid_get_win_by_grid_handle(handle));
entry!("schar_from_char",entry_schar_from_char,(c:i32)->u32,abi::reovim_grid_schar_from_char(c));

#[cfg(test)]
mod tests {
    use super::entry_schar_get_ascii;
    use core::ffi::c_char;

    #[test]
    fn entry_schar_get_ascii_returns_platform_c_char() {
        for b in 1u8..128 {
            let sc = u32::from_ne_bytes([b, 0, 0, 0]);
            // SAFETY: `entry_schar_get_ascii` is pure and ignores the host table.
            let got: c_char = unsafe { entry_schar_get_ascii(sc) };
            assert_eq!(got, b as c_char);
        }
        // SAFETY: `entry_schar_get_ascii` is pure and ignores the host table.
        assert_eq!(unsafe { entry_schar_get_ascii(0) }, 0 as c_char);
        let non_ascii = u32::from_ne_bytes([0xc3, 0xa9, 0, 0]);
        // SAFETY: `entry_schar_get_ascii` is pure and ignores the host table.
        assert_eq!(unsafe { entry_schar_get_ascii(non_ascii) }, 0 as c_char);
    }
}
