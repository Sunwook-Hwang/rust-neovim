//! Retired `grid.c` (REOVIM_RUST_CORE): its non-static C entry points, the
//! `reovim_grid_host` table, the file-scope state it pointed at (line buffer size, the
//! `grid_line_*` cursor, the glyph cache, the last grid handle) and the five glyph-cache
//! callbacks now live here. Every scalar host field is the value of the original C
//! initializer and every pointer names the same object or function (checked by
//! `tests/render_retired_grid_compositor_verify.py`).
#![allow(non_upper_case_globals)]
use super::controller::{View, abi};
use crate::compositor::Grid;
use core::{
    cell::RefCell,
    ffi::{c_char, c_void},
};
use std::collections::HashMap;

/// Inline NUL-terminated UTF-8 glyph entry (`len < 32`, zero per-glyph heap allocation).
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct GlyphEntry {
    buf: [u8; 32],
    len: u8,
}

impl GlyphEntry {
    fn from_bytes(bytes: &[u8]) -> Self {
        debug_assert!(bytes.len() < 32);
        let mut buf = [0u8; 32];
        buf[..bytes.len()].copy_from_slice(bytes);
        Self {
            buf,
            len: bytes.len() as u8,
        }
    }

    #[inline]
    fn as_bytes(&self) -> &[u8] {
        &self.buf[..usize::from(self.len)]
    }

    #[inline]
    fn as_cstr_bytes(&self) -> &[u8] {
        &self.buf[..usize::from(self.len) + 1]
    }
}

/// Safe Rust glyph interning cache, replacing `glyph_cache: SyncCell<Set>` + `reovim_mh_put_glyph`.
#[derive(Default)]
struct GlyphCache {
    entries: Vec<GlyphEntry>,
    index: HashMap<GlyphEntry, u32>,
    total_bytes: usize,
}

impl GlyphCache {
    fn insert(&mut self, bytes: &[u8]) -> u32 {
        let entry = GlyphEntry::from_bytes(bytes);
        if let Some(&id) = self.index.get(&entry) {
            return id;
        }
        let id = self.entries.len() as u32;
        self.total_bytes += bytes.len() + 1;
        self.entries.push(entry);
        self.index.insert(entry, id);
        id
    }

    #[inline]
    fn get(&self, idx: u32) -> &GlyphEntry {
        &self.entries[idx as usize]
    }

    #[inline]
    fn bytes_count(&self) -> usize {
        self.total_bytes
    }

    fn clear(&mut self) {
        self.entries.clear();
        self.index.clear();
        self.total_bytes = 0;
    }

    fn destroy(&mut self) {
        self.entries = Vec::new();
        self.index = HashMap::new();
        self.total_bytes = 0;
    }
}

thread_local! {
    static GLYPH_CACHE: RefCell<GlyphCache> = RefCell::new(GlyphCache::default());
}

pub(super) fn glyph_insert(bytes: &[u8]) -> u32 {
    GLYPH_CACHE.with(|c| c.borrow_mut().insert(bytes))
}

pub(super) fn glyph_with_bytes<T>(idx: u32, f: impl FnOnce(&[u8]) -> T) -> T {
    GLYPH_CACHE.with(|c| f(c.borrow().get(idx).as_bytes()))
}

pub(super) fn glyph_with_cstr<T>(idx: u32, f: impl FnOnce(&[u8]) -> T) -> T {
    GLYPH_CACHE.with(|c| f(c.borrow().get(idx).as_cstr_bytes()))
}

pub(super) fn glyph_len(idx: u32) -> usize {
    GLYPH_CACHE.with(|c| usize::from(c.borrow().get(idx).len))
}

pub(super) fn glyph_first_byte(idx: u32) -> u8 {
    GLYPH_CACHE.with(|c| c.borrow().get(idx).buf[0])
}

pub(super) fn glyph_bytes_count() -> usize {
    GLYPH_CACHE.with(|c| c.borrow().bytes_count())
}

pub(super) fn glyph_clear() {
    GLYPH_CACHE.with(|c| c.borrow_mut().clear());
}

pub(super) fn glyph_destroy() {
    GLYPH_CACHE.with(|c| c.borrow_mut().destroy());
}

// C entry points of the retired file.
macro_rules! entry {
    (safe $c:literal, $name:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:expr) => {
        /// # Safety
        /// Retains the C entry point of the retired `grid.c`; same contract as the C function.
        #[unsafe(export_name = $c)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            $body
        }
    };
    ($c:literal, $name:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:expr) => {
        /// # Safety
        /// Retains the C entry point of the retired `grid.c`; same contract as the C function.
        #[unsafe(export_name = $c)]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: Caller upholds the retired `grid.c` C ABI contract.
            unsafe { $body }
        }
    };
}
type Window = *mut c_void;
entry!("grid_adjust",entry_grid_adjust,(grid:*mut View,row_off:*mut i32,col_off:*mut i32)->*mut Grid,
    abi::reovim_grid_grid_adjust(grid,row_off,col_off));
entry!("schar_from_str",entry_schar_from_str,(s:*const u8)->u32,abi::reovim_grid_schar_from_str(s));
entry!("schar_from_buf",entry_schar_from_buf,(buf:*const u8,len:usize)->u32,
    abi::reovim_grid_schar_from_buf(buf,len));
entry!(safe "schar_cache_clear_if_full",entry_schar_cache_clear_if_full,()->bool,
    abi::reovim_grid_schar_cache_clear_if_full());
entry!(safe "schar_cache_clear",entry_schar_cache_clear,()->(),abi::reovim_grid_schar_cache_clear());
entry!(safe "schar_high",entry_schar_high,(sc:u32)->bool,abi::reovim_grid_schar_high(sc));
entry!("schar_get",entry_schar_get,(buf_out:*mut u8,sc:u32)->usize,abi::reovim_grid_schar_get(buf_out,sc));
entry!("schar_get_adv",entry_schar_get_adv,(buf_out:*mut *mut u8,sc:u32)->usize,
    abi::reovim_grid_schar_get_adv(buf_out,sc));
entry!(safe "schar_len",entry_schar_len,(sc:u32)->usize,abi::reovim_grid_schar_len(sc));
entry!(safe "schar_cells",entry_schar_cells,(sc:u32)->i32,abi::reovim_grid_schar_cells(sc));
entry!(safe "schar_get_first_codepoint",entry_schar_get_first_codepoint,(sc:u32)->i32,
    abi::reovim_grid_schar_get_first_codepoint(sc));
entry!(safe "schar_get_ascii",entry_schar_get_ascii,(sc:u32)->c_char,abi::reovim_grid_schar_get_ascii(sc) as c_char);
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
entry!(safe "grid_line_put_schar",entry_grid_line_put_schar,(col:i32,schar:u32,attr:i32)->(),
    abi::reovim_grid_grid_line_put_schar(col,schar,attr));
entry!("grid_line_puts",entry_grid_line_puts,(col:i32,text:*const u8,textlen:i32,attr:i32)->i32,
    abi::reovim_grid_grid_line_puts(col,text,textlen,attr));
entry!(safe "grid_line_fill",entry_grid_line_fill,(start_col:i32,end_col:i32,sc:u32,attr:i32)->i32,
    abi::reovim_grid_grid_line_fill(start_col,end_col,sc,attr));
entry!(safe "grid_line_clear_end",entry_grid_line_clear_end,(start_col:i32,end_col:i32,bg_attr:i32,clear_attr:i32)->(),
    abi::reovim_grid_grid_line_clear_end(start_col,end_col,bg_attr,clear_attr));
entry!(safe "grid_line_cursor_goto",entry_grid_line_cursor_goto,(col:i32)->(),
    abi::reovim_grid_grid_line_cursor_goto(col));
entry!(safe "grid_line_mirror",entry_grid_line_mirror,(width:i32)->(),abi::reovim_grid_grid_line_mirror(width));
entry!("linebuf_mirror",entry_linebuf_mirror,(firstp:*mut i32,lastp:*mut i32,clearp:*mut i32,width:i32)->(),
    abi::reovim_grid_linebuf_mirror(firstp,lastp,clearp,width));
entry!(safe "grid_line_flush",entry_grid_line_flush,()->(),abi::reovim_grid_grid_line_flush());
entry!(safe "grid_line_flush_if_valid_row",entry_grid_line_flush_if_valid_row,()->(),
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
entry!(safe "grid_free_all_mem",entry_grid_free_all_mem,()->(),abi::reovim_grid_grid_free_all_mem());
entry!("win_grid_alloc",entry_win_grid_alloc,(wp:Window)->(),abi::reovim_grid_win_grid_alloc(wp));
entry!("grid_assign_handle",entry_grid_assign_handle,(grid:*mut Grid)->(),
    abi::reovim_grid_grid_assign_handle(grid));
entry!("grid_ins_lines",entry_grid_ins_lines,(grid:*mut Grid,row:i32,line_count:i32,end:i32,col:i32,width:i32)->(),
    abi::reovim_grid_grid_ins_lines(grid,row,line_count,end,col,width));
entry!("grid_del_lines",entry_grid_del_lines,(grid:*mut Grid,row:i32,line_count:i32,end:i32,col:i32,width:i32)->(),
    abi::reovim_grid_grid_del_lines(grid,row,line_count,end,col,width));
entry!("grid_draw_border",entry_grid_draw_border,(grid:*mut Grid,config:*mut c_void,adj:*mut i32,winbl:i32,hl_attr:*mut i32)->(),
    abi::reovim_grid_grid_draw_border(grid,config,adj,winbl,hl_attr));
entry!(safe "get_win_by_grid_handle",entry_get_win_by_grid_handle,(handle:i32)->Window,
    abi::reovim_grid_get_win_by_grid_handle(handle));
entry!(safe "schar_from_char",entry_schar_from_char,(c:i32)->u32,abi::reovim_grid_schar_from_char(c));

#[cfg(test)]
mod tests {
    use super::entry_schar_get_ascii;
    use core::ffi::c_char;

    #[test]
    fn entry_schar_get_ascii_returns_platform_c_char() {
        for b in 1u8..128 {
            let sc = u32::from_ne_bytes([b, 0, 0, 0]);
            let got: c_char = crate::grid::controller::schar_get_ascii(sc) as c_char;
            assert_eq!(got, b as c_char);
        }
        assert_eq!(
            crate::grid::controller::schar_get_ascii(0) as c_char,
            0 as c_char
        );
        let non_ascii = u32::from_ne_bytes([0xc3, 0xa9, 0, 0]);
        assert_eq!(
            crate::grid::controller::schar_get_ascii(non_ascii) as c_char,
            0 as c_char
        );
    }

    #[test]
    fn glyph_cache_interns_deduplicates_nul_terminates_and_clears() {
        let mut cache = super::GlyphCache::default();
        assert_eq!(cache.bytes_count(), 0);

        let emoji = "👨‍👩‍👧‍👦".as_bytes();
        let combined = "e\u{0301}\u{0302}\u{0303}".as_bytes();
        let id1 = cache.insert(emoji);
        let id2 = cache.insert(combined);
        let id1_dup = cache.insert(emoji);

        assert_eq!(id1, 0);
        assert_eq!(id2, 1);
        assert_eq!(id1_dup, 0);
        assert_eq!(cache.get(id1).as_bytes(), emoji);
        assert_eq!(cache.get(id1).as_cstr_bytes().last(), Some(&0));
        assert_eq!(cache.get(id2).as_bytes(), combined);
        assert_eq!(
            cache.bytes_count(),
            (emoji.len() + 1) + (combined.len() + 1)
        );

        cache.clear();
        assert_eq!(cache.bytes_count(), 0);
        assert_eq!(cache.insert(combined), 0);

        cache.destroy();
        assert_eq!(cache.bytes_count(), 0);
    }
}
