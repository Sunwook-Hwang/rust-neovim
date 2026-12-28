//! Retired `grid.c` (REOVIM_RUST_CORE): its non-static C entry points, the
//! `reovim_grid_host` table, the file-scope state it pointed at (line buffer size, the
//! `grid_line_*` cursor, the glyph cache, the last grid handle) and the five glyph-cache
//! callbacks now live here. Every scalar host field is the value of the original C
//! initializer and every pointer names the same object or function (checked by
//! `tests/render_retired_grid_compositor_verify.py`).
#![allow(non_upper_case_globals)]
use super::controller::{self, abi};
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
        /// Retains the C entry point of the retired `grid.c`.
        #[unsafe(export_name = $c)]
        pub extern "C" fn $name($($arg: $ty),*) -> $ret {
            $body
        }
    };
}
entry!(
    safe "schar_from_str",
    entry_schar_from_str,
    (s: Option<reovim_base::cstr_arg::CStrArg<'_>>) -> u32,
    s.map_or(0, |s| controller::schar_from_slice(s.text().to_bytes()))
);

/// # Safety
/// `buf` points to at least `len` readable bytes (when `len > 0`), with `len < 32`.
#[unsafe(export_name = "schar_from_buf")]
pub unsafe extern "C" fn entry_schar_from_buf(buf: *const u8, len: usize) -> u32 {
    assert!(len < 32);
    let bytes = if len == 0 {
        &[]
    } else {
        // SAFETY: Caller passes a valid slice of `len < 32` bytes starting at `buf`.
        unsafe { core::slice::from_raw_parts(buf, len) }
    };
    controller::schar_from_slice(bytes)
}

entry!(safe "schar_cache_clear_if_full",entry_schar_cache_clear_if_full,()->bool,
    abi::reovim_grid_schar_cache_clear_if_full());
entry!(safe "schar_cache_clear",entry_schar_cache_clear,()->(),abi::reovim_grid_schar_cache_clear());
entry!(safe "schar_high",entry_schar_high,(sc:u32)->bool,abi::reovim_grid_schar_high(sc));

/// # Safety
/// `buf_out` points to at least `schar_len(sc) + 1` writable bytes.
#[unsafe(export_name = "schar_get")]
pub unsafe extern "C" fn entry_schar_get(buf_out: *mut u8, sc: u32) -> usize {
    let len = controller::schar_len(sc);
    // SAFETY: Caller supplies a writable buffer of at least `len + 1` bytes.
    let dst = unsafe { core::slice::from_raw_parts_mut(buf_out, len + 1) };
    let written = if len == 0 {
        0
    } else {
        controller::schar_write_into(sc, &mut dst[..len])
    };
    dst[written] = 0;
    written
}

/// # Safety
/// `buf_out` points to a writable pointer into a buffer with at least `schar_len(sc)` bytes.
#[unsafe(export_name = "schar_get_adv")]
pub unsafe extern "C" fn entry_schar_get_adv(buf_out: *mut *mut u8, sc: u32) -> usize {
    let len = controller::schar_len(sc);
    if len == 0 {
        return 0;
    }
    // SAFETY: Caller provides a writable `*buf_out` buffer of at least `len` bytes.
    unsafe {
        let dst = core::slice::from_raw_parts_mut(*buf_out, len);
        let written = controller::schar_write_into(sc, dst);
        *buf_out = (*buf_out).add(written);
        written
    }
}

entry!(safe "schar_len",entry_schar_len,(sc:u32)->usize,abi::reovim_grid_schar_len(sc));
entry!(safe "schar_cells",entry_schar_cells,(sc:u32)->i32,abi::reovim_grid_schar_cells(sc));
entry!(safe "schar_get_first_codepoint",entry_schar_get_first_codepoint,(sc:u32)->i32,
    abi::reovim_grid_schar_get_first_codepoint(sc));
entry!(safe "schar_get_ascii",entry_schar_get_ascii,(sc:u32)->c_char,abi::reovim_grid_schar_get_ascii(sc) as c_char);

/// # Safety
/// When `cols > 0`, `buf` points to at least `cols as usize` writable `u32` screen cells.
#[unsafe(export_name = "line_do_arabic_shape")]
pub unsafe extern "C" fn entry_line_do_arabic_shape(buf: *mut u32, cols: i32) {
    if cols > 0 {
        // SAFETY: Caller guarantees `buf` holds `cols` writable `u32` cells.
        let cells = unsafe { core::slice::from_raw_parts_mut(buf, cols as usize) };
        controller::line_do_arabic_shape(cells);
    }
}

entry!(safe "grid_line_put_schar",entry_grid_line_put_schar,(col:i32,schar:u32,attr:i32)->(),
    abi::reovim_grid_grid_line_put_schar(col,schar,attr));

/// # Safety
/// `text` points to `textlen` readable bytes (when `textlen > 0`) or a NUL-terminated string.
#[unsafe(export_name = "grid_line_puts")]
pub unsafe extern "C" fn entry_grid_line_puts(
    col: i32,
    text: *const u8,
    textlen: i32,
    attr: i32,
) -> i32 {
    if textlen == 0 {
        return 0;
    }
    // SAFETY: Caller passes valid `text` bytes (`textlen` bytes if `textlen > 0`, or NUL-terminated if `textlen < 0`).
    let bytes = unsafe {
        if textlen > 0 {
            let raw = core::slice::from_raw_parts(text, textlen as usize);
            let nul = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
            &raw[..nul]
        } else {
            core::ffi::CStr::from_ptr(text.cast()).to_bytes()
        }
    };
    controller::grid_line_puts_slice(col, bytes, textlen >= 0, attr)
}

entry!(safe "grid_line_fill",entry_grid_line_fill,(start_col:i32,end_col:i32,sc:u32,attr:i32)->i32,
    abi::reovim_grid_grid_line_fill(start_col,end_col,sc,attr));
entry!(safe "grid_line_clear_end",entry_grid_line_clear_end,(start_col:i32,end_col:i32,bg_attr:i32,clear_attr:i32)->(),
    abi::reovim_grid_grid_line_clear_end(start_col,end_col,bg_attr,clear_attr));
entry!(safe "grid_line_cursor_goto",entry_grid_line_cursor_goto,(col:i32)->(),
    abi::reovim_grid_grid_line_cursor_goto(col));
entry!(safe "grid_line_mirror",entry_grid_line_mirror,(width:i32)->(),abi::reovim_grid_grid_line_mirror(width));
entry!(
    safe "linebuf_mirror",
    entry_linebuf_mirror,
    (firstp: &mut i32, lastp: &mut i32, clearp: &mut i32, width: i32) -> (),
    controller::linebuf_mirror(firstp, lastp, clearp, width)
);
entry!(safe "grid_line_flush",entry_grid_line_flush,()->(),abi::reovim_grid_grid_line_flush());
entry!(safe "grid_line_flush_if_valid_row",entry_grid_line_flush_if_valid_row,()->(),
    abi::reovim_grid_grid_line_flush_if_valid_row());
// `#ifdef EXITFREE` in C; exported unconditionally (unused unless the C side defines EXITFREE).
entry!(safe "grid_free_all_mem",entry_grid_free_all_mem,()->(),abi::reovim_grid_grid_free_all_mem());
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
