//! Grid storage and buffered row controllers borrow Native-owned allocations.
use crate::compositor::Grid;
pub use crate::value::abi_types::GridView as View;
use core::{ffi::c_void, ptr};
const RDB_INVALID: u32 = 4;
const RDB_NODELTA: u32 = 8;
const SLF_RIGHTLEFT: i32 = 1;
const SLF_WRAP: i32 = 2;
const SLF_INC_VCOL: i32 = 4;
const WIN_OFFSETS: [usize; 11] = [10304, 10320, 532, 536, 632, 620, 624, 10488, 701, 492, 496];
const CONFIG_OFFSETS: [usize; 10] = [356, 66, 388, 424, 392, 400, 428, 464, 432, 440];
const LINE_SIZE: usize = 16;
const BORDER_HL: [i32; 2] = [68, 69];

pub struct GridCtl;

impl GridCtl {
    #[inline(always)]
    pub(crate) fn size(&self) -> *mut usize {
        &raw mut crate::grid::retired::linebuf_size
    }
    #[inline(always)]
    pub(crate) fn chars(&self) -> *mut *mut u32 {
        (&raw mut crate::startup::globals_retired::linebuf_char).cast()
    }
    #[inline(always)]
    pub(crate) fn attrs(&self) -> *mut *mut i32 {
        (&raw mut crate::startup::globals_retired::linebuf_attr).cast()
    }
    #[inline(always)]
    pub(crate) fn vcols(&self) -> *mut *mut i32 {
        (&raw mut crate::startup::globals_retired::linebuf_vcol).cast()
    }
    #[inline(always)]
    pub(crate) fn scratch(&self) -> *mut *mut c_void {
        (&raw mut crate::startup::globals_retired::linebuf_scratch).cast()
    }
    #[inline(always)]
    pub(crate) fn grid(&self) -> *mut *mut Grid {
        &raw mut crate::grid::retired::grid_line_grid
    }
    #[inline(always)]
    pub(crate) fn row(&self) -> *mut i32 {
        &raw mut crate::grid::retired::grid_line_row
    }
    #[inline(always)]
    pub(crate) fn col(&self) -> *mut i32 {
        &raw mut crate::grid::retired::grid_line_coloff
    }
    #[inline(always)]
    pub(crate) fn max(&self) -> *mut i32 {
        &raw mut crate::grid::retired::grid_line_maxcol
    }
    #[inline(always)]
    pub(crate) fn first(&self) -> *mut i32 {
        &raw mut crate::grid::retired::grid_line_first
    }
    #[inline(always)]
    pub(crate) fn last(&self) -> *mut i32 {
        &raw mut crate::grid::retired::grid_line_last
    }
    #[inline(always)]
    pub(crate) fn clear(&self) -> *mut i32 {
        &raw mut crate::grid::retired::grid_line_clear_to
    }
    #[inline(always)]
    pub(crate) fn bg(&self) -> *mut i32 {
        &raw mut crate::grid::retired::grid_line_bg_attr
    }
    #[inline(always)]
    pub(crate) fn clear_attr(&self) -> *mut i32 {
        &raw mut crate::grid::retired::grid_line_clear_attr
    }
    #[inline(always)]
    pub(crate) fn flags(&self) -> *mut i32 {
        &raw mut crate::grid::retired::grid_line_flags
    }
    #[inline(always)]
    pub(crate) fn full_screen(&self) -> *const bool {
        (&raw const crate::startup::globals_retired::full_screen).cast()
    }
    #[inline(always)]
    pub(crate) fn debug(&self) -> *const u32 {
        (&raw const crate::startup::globals_retired::rdb_flags).cast()
    }
    #[inline(always)]
    pub(crate) fn exmode(&self) -> *const bool {
        (&raw const crate::startup::globals_retired::exmode_active).cast()
    }
    #[inline(always)]
    pub(crate) fn default(&self) -> *mut Grid {
        (&raw mut crate::startup::globals_retired::default_grid).cast()
    }
    #[inline(always)]
    pub(crate) fn allocation(&self) -> *const crate::allocation::AllocationHost {
        &raw const crate::foundations::memory_retired::reovim_allocation_host
    }
    #[inline(always)]
    pub(crate) fn arabic(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::p_arshape).cast()
    }
    #[inline(always)]
    pub(crate) fn bidi(&self) -> *const i32 {
        (&raw const crate::startup::globals_retired::p_tbidi).cast()
    }
    #[inline(always)]
    pub fn options(&self) -> *const crate::options::OptionHost {
        (&raw const crate::value::expression::evaluator::funcs_retired::native::reovim_option_host)
            .cast()
    }
    #[inline(always)]
    pub(crate) fn last_handle(&self) -> *mut i32 {
        &raw mut crate::grid::retired::reovim_grid_last_handle
    }
    #[inline(always)]
    pub(crate) fn highlight(&self) -> *const crate::highlight::core::Host {
        &raw const crate::highlight::core::retired::reovim_highlight_core_host
    }
    #[inline(always)]
    pub(crate) fn windows(&self) -> *const crate::value::window::WindowHost {
        &raw const crate::value::window::reovim_window_host
    }
    #[inline(always)]
    pub(crate) fn resizing(&self) -> *const bool {
        (&raw const crate::startup::globals_retired::resizing_screen).cast()
    }
    #[inline(always)]
    pub(crate) fn message_grid(&self) -> *mut Grid {
        (&raw mut crate::startup::globals_retired::msg_grid).cast()
    }
    #[inline(always)]
    pub(crate) fn default_hl(&self) -> *mut *mut i32 {
        (&raw mut crate::startup::globals_retired::hl_attr_active).cast()
    }
    #[inline(always)]
    pub(crate) fn ui(&self) -> *const crate::ui::UiHost {
        &raw const crate::ui::retired::reovim_ui_host
    }
}
use crate::ffi::libc_ext::abort;
#[inline]
fn schar_high(sc: u32) -> bool {
    sc.to_ne_bytes()[0] == 255
}
#[inline]
fn ascii(sc: u8) -> u32 {
    u32::from_ne_bytes([sc, 0, 0, 0])
}
#[inline]
fn index(sc: u32) -> u32 {
    if cfg!(target_endian = "big") {
        sc & 0xffffff
    } else {
        sc >> 8
    }
}
pub(crate) unsafe fn schar_from_buf(buf: *const u8, len: usize, _h: &GridCtl) -> u32 {
    unsafe {
        assert!(len < 32);
        if len <= 4 {
            let mut sc = 0;
            ptr::copy_nonoverlapping(buf, (&mut sc as *mut u32).cast(), len);
            sc
        } else {
            let idx = super::retired::reovim_grid_glyph_insert(buf, len);
            assert!(idx < 0xffffff);
            if cfg!(target_endian = "big") {
                idx + (255 << 24)
            } else {
                255 + (idx << 8)
            }
        }
    }
}
unsafe fn schar_from_str(p: *const u8, h: &GridCtl) -> u32 {
    unsafe {
        if p.is_null() {
            0
        } else {
            schar_from_buf(p, crate::garray::string_len(p), h)
        }
    }
}
pub(crate) unsafe fn schar_get_adv(out: *mut *mut u8, sc: u32, _h: &GridCtl) -> usize {
    unsafe {
        let bytes = sc.to_ne_bytes();
        let p = if schar_high(sc) {
            super::retired::reovim_grid_glyph_at(index(sc))
        } else {
            bytes.as_ptr()
        };
        let len = if schar_high(sc) {
            crate::garray::string_len(p)
        } else {
            bytes.iter().position(|b| *b == 0).unwrap_or(4)
        };
        ptr::copy_nonoverlapping(p, *out, len);
        *out = (*out).add(len);
        len
    }
}
unsafe fn schar_get(out: *mut u8, sc: u32, h: &GridCtl) -> usize {
    unsafe {
        let mut p = out;
        let len = schar_get_adv(&mut p, sc, h);
        *p = 0;
        len
    }
}
pub(crate) unsafe fn schar_len(sc: u32, _h: &GridCtl) -> usize {
    unsafe {
        if schar_high(sc) {
            crate::garray::string_len(super::retired::reovim_grid_glyph_at(index(sc)))
        } else {
            sc.to_ne_bytes().iter().position(|b| *b == 0).unwrap_or(4)
        }
    }
}
unsafe fn schar_get_first_byte(sc: u32, _h: &GridCtl) -> i8 {
    unsafe {
        if schar_high(sc) {
            *super::retired::reovim_grid_glyph_at(index(sc)) as i8
        } else {
            sc.to_ne_bytes()[0] as i8
        }
    }
}
pub fn schar_get_ascii(sc: u32) -> i8 {
    let b = sc.to_ne_bytes();
    if b[0] < 128 && b[1..] == [0, 0, 0] {
        b[0] as i8
    } else {
        0
    }
}
unsafe fn schar_in_arabic_block(sc: u32, h: &GridCtl) -> bool {
    unsafe { (schar_get_first_byte(sc, h) as u8 & 254) == 216 }
}
unsafe fn glyph_with<T>(sc: u32, _h: &GridCtl, f: impl FnOnce(*const u8) -> T) -> T {
    unsafe {
        if schar_high(sc) {
            f(super::retired::reovim_grid_glyph_at(index(sc)))
        } else {
            let mut bytes = [0; 8];
            bytes[..4].copy_from_slice(&sc.to_ne_bytes());
            f(bytes.as_ptr())
        }
    }
}
pub(crate) unsafe fn schar_get_first_codepoint(sc: u32, h: &GridCtl) -> i32 {
    unsafe { glyph_with(sc, h, |p| crate::utf8::reovim_utf_ptr2char(p)) }
}
unsafe fn schar_get_first_two_codepoints(sc: u32, c0: *mut i32, c1: *mut i32, h: &GridCtl) {
    unsafe {
        glyph_with(sc, h, |p| {
            *c0 = crate::utf8::reovim_utf_ptr2char(p);
            let n = crate::utf8::reovim_utf_ptr2len(p);
            *c1 = if *c0 == 0 {
                0
            } else {
                crate::utf8::reovim_utf_ptr2char(p.add(n as usize))
            };
        });
    }
}
pub(crate) unsafe fn schar_from_char(mut c: i32, h: &GridCtl) -> u32 {
    unsafe {
        if c >= 0x200000 {
            c = 0xfffd;
        }
        let mut b = [0; 32];
        let len = crate::unicode::reovim_utf_char2bytes(c, b.as_mut_ptr());
        schar_from_buf(b.as_ptr(), len as usize, h)
    }
}
unsafe fn schar_cache_clear(h: &GridCtl) {
    unsafe {
        crate::decoration::reovim_decor_check_invalid_glyphs();
        super::retired::reovim_grid_glyph_clear();
        if !crate::options::reovim_check_chars_options(h.options()).is_null() {
            abort();
        }
    }
}
unsafe fn schar_cache_clear_if_full(h: &GridCtl) -> bool {
    unsafe {
        if super::retired::reovim_grid_glyph_count() > 1 << 21 {
            schar_cache_clear(h);
            true
        } else {
            false
        }
    }
}
pub(crate) unsafe fn grid_adjust(v: *mut View, row: *mut i32, col: *mut i32) -> *mut Grid {
    unsafe {
        *row += (*v).row;
        *col += (*v).col;
        (*v).target
    }
}
unsafe fn grid_clear_line(g: *mut Grid, off: usize, width: i32, valid: bool) {
    unsafe {
        let n = width as usize;
        core::slice::from_raw_parts_mut((*g).chars.add(off), n).fill(ascii(b' '));
        ptr::write_bytes((*g).attrs.add(off), if valid { 0 } else { 255 }, n);
        ptr::write_bytes((*g).vcols.add(off), 255, n);
    }
}

unsafe fn grid_invalidate(g: *mut Grid) {
    unsafe { ptr::write_bytes((*g).attrs, 255, (*g).rows as usize * (*g).cols as usize) }
}
unsafe fn grid_invalid_row(g: *mut Grid, row: i32) -> bool {
    unsafe { *(*g).attrs.add(*(*g).line_offset.offset(row as isize)) < 0 }
}
unsafe fn grid_getchar(g: *mut Grid, row: i32, col: i32, attr: *mut i32) -> u32 {
    unsafe {
        if (*g).chars.is_null() || row >= (*g).rows || col >= (*g).cols {
            return 0;
        }
        let off = *(*g).line_offset.offset(row as isize) + col as usize;
        if !attr.is_null() {
            *attr = *(*g).attrs.add(off);
        }
        *(*g).chars.add(off)
    }
}
unsafe fn screengrid_line_start(g: *mut Grid, row: i32, col: i32, h: &GridCtl) {
    unsafe {
        *h.max() = (*g).cols;
        assert!((*h.grid()).is_null());
        *h.row() = row;
        *h.grid() = g;
        *h.col() = col;
        *h.first() = *h.size() as i32;
        *h.max() = (*h.max()).min((*g).cols - *h.col());
        *h.last() = 0;
        *h.clear() = 0;
        *h.bg() = 0;
        *h.clear_attr() = 0;
        *h.flags() = 0;
        assert!(*h.max() as usize <= *h.size());
        if *h.full_screen() && *h.debug() & RDB_INVALID != 0 {
            assert!(!(*h.chars()).is_null());
            ptr::write_bytes(*h.chars(), 255, *h.size());
            ptr::write_bytes(*h.attrs(), 255, *h.size());
        }
    }
}
unsafe fn grid_line_start(v: *mut View, mut row: i32, h: &GridCtl) {
    unsafe {
        let mut col = 0;
        let g = grid_adjust(v, &mut row, &mut col);
        screengrid_line_start(g, row, col, h);
    }
}
unsafe fn grid_line_getchar(mut col: i32, attr: *mut i32, h: &GridCtl) -> u32 {
    unsafe {
        if col < *h.max() {
            col += *h.col();
            let g = *h.grid();
            let off = *(*g).line_offset.offset(*h.row() as isize) + col as usize;
            if !attr.is_null() {
                *attr = *(*g).attrs.add(off);
            }
            *(*g).chars.add(off)
        } else {
            ascii(b' ')
        }
    }
}
unsafe fn grid_line_put_schar(col: i32, sc: u32, attr: i32, h: &GridCtl) {
    unsafe {
        assert!(!(*h.grid()).is_null());
        if col >= *h.max() {
            return;
        }
        *(*h.chars()).offset(col as isize) = sc;
        *(*h.attrs()).offset(col as isize) = attr;
        *(*h.vcols()).offset(col as isize) = -1;
        *h.first() = (*h.first()).min(col);
        *h.last() = (*h.last()).max(col + 1);
    }
}
unsafe fn grid_line_fill(start: i32, mut end: i32, sc: u32, attr: i32, h: &GridCtl) -> i32 {
    unsafe {
        end = end.min(*h.max());
        if start >= end {
            return end;
        }
        let n = (end - start) as usize;
        core::slice::from_raw_parts_mut((*h.chars()).offset(start as isize), n).fill(sc);
        core::slice::from_raw_parts_mut((*h.attrs()).offset(start as isize), n).fill(attr);
        ptr::write_bytes((*h.vcols()).offset(start as isize), 255, n);
        *h.first() = (*h.first()).min(start);
        *h.last() = (*h.last()).max(end);
        end
    }
}
unsafe fn grid_line_clear_end(start: i32, end: i32, bg: i32, clear: i32, h: &GridCtl) {
    unsafe {
        if *h.first() > start {
            *h.first() = start;
            *h.last() = start;
        }
        *h.clear() = end;
        *h.bg() = bg;
        *h.clear_attr() = clear;
    }
}
unsafe fn grid_line_cursor_goto(col: i32, h: &GridCtl) {
    unsafe {
        crate::ui::reovim_ui_grid_cursor_goto((**h.grid()).handle, *h.row(), col, h.ui());
    }
}
pub(crate) unsafe fn linebuf_mirror(
    first: *mut i32,
    last: *mut i32,
    clear: *mut i32,
    width: i32,
    h: &GridCtl,
) {
    unsafe {
        let f = *first;
        let l = *last;
        let n = (l - f) as usize;
        let mirror = width - 1;
        let scratch = (*h.scratch()).cast::<u32>();
        ptr::copy_nonoverlapping(
            (*h.chars()).offset(f as isize),
            scratch.offset(f as isize),
            n,
        );
        let mut c = f;
        while c < l {
            let rev = mirror - c;
            if c + 1 < l && *scratch.offset((c + 1) as isize) == 0 {
                *(*h.chars()).offset((rev - 1) as isize) = *scratch.offset(c as isize);
                *(*h.chars()).offset(rev as isize) = 0;
                c += 1;
            } else {
                *(*h.chars()).offset(rev as isize) = *scratch.offset(c as isize);
            }
            c += 1;
        }
        let scratch = scratch.cast::<i32>();
        ptr::copy_nonoverlapping(
            (*h.attrs()).offset(f as isize),
            scratch.offset(f as isize),
            n,
        );
        for c in f..l {
            *(*h.attrs()).offset((mirror - c) as isize) = *scratch.offset(c as isize);
        }
        ptr::copy_nonoverlapping(
            (*h.vcols()).offset(f as isize),
            scratch.offset(f as isize),
            n,
        );
        for c in f..l {
            *(*h.vcols()).offset((mirror - c) as isize) = *scratch.offset(c as isize);
        }
        *first = width - *clear;
        *clear = width - f;
        *last = width - l;
    }
}
unsafe fn grid_line_mirror(width: i32, h: &GridCtl) {
    unsafe {
        *h.clear() = (*h.last()).max(*h.clear());
        if *h.first() >= *h.clear() {
            return;
        }
        linebuf_mirror(h.first(), h.last(), h.clear(), width, h);
        *h.flags() |= SLF_RIGHTLEFT;
    }
}
unsafe fn grid_free(g: *mut Grid, h: &GridCtl) {
    unsafe {
        free(h, (*g).chars.cast());
        free(h, (*g).attrs.cast());
        free(h, (*g).vcols.cast());
        free(h, (*g).line_offset.cast());
        (*g).chars = ptr::null_mut();
        (*g).attrs = ptr::null_mut();
        (*g).vcols = ptr::null_mut();
        (*g).line_offset = ptr::null_mut();
    }
}
unsafe fn grid_alloc(g: *mut Grid, rows: i32, cols: i32, copy: bool, valid: bool, h: &GridCtl) {
    unsafe {
        assert!(rows >= 0 && cols >= 0);
        let mut n = ptr::read(g);
        let cells = rows as usize * cols as usize;
        n.chars = malloc(h, cells * 4).cast();
        n.attrs = malloc(h, cells * 4).cast();
        n.vcols = malloc(h, cells * 4).cast();
        n.line_offset = malloc(h, rows as usize * size_of::<usize>()).cast();
        n.rows = rows;
        n.cols = cols;
        for row in 0..rows {
            let dst = row as usize * cols as usize;
            *n.line_offset.offset(row as isize) = dst;
            grid_clear_line(&mut n, dst, cols, valid);
            if copy && row < (*g).rows && !(*g).chars.is_null() {
                let len = (*g).cols.min(cols) as usize;
                let src = *(*g).line_offset.offset(row as isize);
                ptr::copy((*g).chars.add(src), n.chars.add(dst), len);
                ptr::copy((*g).attrs.add(src), n.attrs.add(dst), len);
                ptr::copy((*g).vcols.add(src), n.vcols.add(dst), len);
            }
        }
        grid_free(g, h);
        ptr::write(g, n);
        if *h.size() < cols as usize {
            free(h, (*h.chars()).cast());
            free(h, (*h.attrs()).cast());
            free(h, (*h.vcols()).cast());
            free(h, *h.scratch());
            *h.chars() = malloc(h, cols as usize * 4).cast();
            *h.attrs() = malloc(h, cols as usize * 4).cast();
            *h.vcols() = malloc(h, cols as usize * 4).cast();
            *h.scratch() = malloc(h, cols as usize * 4);
            *h.size() = cols as usize;
        }
    }
}
unsafe fn linecopy(g: *mut Grid, to: i32, from: i32, col: i32, width: i32) {
    unsafe {
        let src = (*(*g).line_offset.offset(from as isize) + col as usize) as u32 as usize;
        let dst = (*(*g).line_offset.offset(to as isize) + col as usize) as u32 as usize;
        ptr::copy((*g).chars.add(src), (*g).chars.add(dst), width as usize);
        ptr::copy((*g).attrs.add(src), (*g).attrs.add(dst), width as usize);
        ptr::copy((*g).vcols.add(src), (*g).vcols.add(dst), width as usize);
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn scroll_lines(
    g: *mut Grid,
    row: i32,
    count: i32,
    end: i32,
    col: i32,
    width: i32,
    insert: bool,
    _h: &GridCtl,
) {
    unsafe {
        if count <= 0 {
            return;
        }
        for i in 0..count {
            let mut j = if insert { end - 1 - i } else { row + i };
            if width != (*g).cols {
                loop {
                    j += if insert { -count } else { count };
                    if if insert { j < row } else { j > end - 1 } {
                        break;
                    }
                    linecopy(g, j + if insert { count } else { -count }, j, col, width);
                }
                j += if insert { count } else { -count };
                grid_clear_line(
                    g,
                    *(*g).line_offset.offset(j as isize) + col as usize,
                    width,
                    false,
                );
            } else {
                let temp = *(*g).line_offset.offset(j as isize) as u32;
                loop {
                    j += if insert { -count } else { count };
                    if if insert { j < row } else { j > end - 1 } {
                        break;
                    }
                    *(*g)
                        .line_offset
                        .offset((j + if insert { count } else { -count }) as isize) =
                        *(*g).line_offset.offset(j as isize);
                }
                *(*g)
                    .line_offset
                    .offset((j + if insert { count } else { -count }) as isize) = temp as usize;
                grid_clear_line(g, temp as usize, (*g).cols, false);
            }
        }
        if !(*g).throttled {
            crate::ui::retired::ui_call_grid_scroll(
                (*g).handle as i64,
                row as i64,
                end as i64,
                col as i64,
                (col + width) as i64,
                if insert { -count as i64 } else { count as i64 },
                0,
            );
        }
    }
}
unsafe fn grid_ins_lines(
    g: *mut Grid,
    row: i32,
    count: i32,
    end: i32,
    col: i32,
    width: i32,
    h: &GridCtl,
) {
    unsafe {
        scroll_lines(g, row, count, end, col, width, true, h);
    }
}
unsafe fn grid_del_lines(
    g: *mut Grid,
    row: i32,
    count: i32,
    end: i32,
    col: i32,
    width: i32,
    h: &GridCtl,
) {
    unsafe {
        scroll_lines(g, row, count, end, col, width, false, h);
    }
}
#[inline(always)]
unsafe fn combine(a: i32, b: i32, h: &GridCtl) -> i32 {
    if a == 0 {
        b
    } else if b == 0 {
        a
    } else {
        unsafe { crate::highlight::core::hl_combine_attr(a, b, &*h.highlight()) }
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn grid_put_linebuf(
    g: *mut Grid,
    row: i32,
    coloff: i32,
    mut col: i32,
    mut end: i32,
    mut clear: i32,
    bg: i32,
    mut clear_attr: i32,
    mut last_vcol: i32,
    flags: i32,
    h: &GridCtl,
) {
    unsafe {
        debug_assert!(row >= 0 && row < (*g).rows);
        end = end.min((*g).cols);
        if (*g).chars.is_null() || row < 0 || row >= (*g).rows || coloff >= (*g).cols {
            return;
        }
        let invalid = g != h.default() && grid_invalid_row(g, row) && col == 0;
        let base = *(*g).line_offset.offset(row as isize);
        let off = base + coloff as usize;
        let max = base + (*g).cols as usize;
        if col > 0 && *(*g).chars.add(off + col as usize) == 0 {
            *(*h.chars()).offset((col - 1) as isize) = ascii(b'>');
            *(*h.attrs()).offset((col - 1) as isize) = *(*g).attrs.add(off + col as usize - 1);
            col -= 1;
        }
        let mut clear_start = end;
        if flags & SLF_RIGHTLEFT != 0 {
            clear_start = col;
            col = end;
            end = clear;
            clear = col;
        }
        if *h.arabic() != 0 && *h.bidi() == 0 && end > col {
            line_do_arabic_shape((*h.chars()).offset(col as isize), end - col, h);
        }
        if bg != 0 {
            let hl = &*h.highlight();
            let mut last_attr = 0i32;
            let mut last_combined = bg;
            let mut prev_attr = 0i32;
            let mut prev_combined = bg;
            let mut c = col;
            while c < end {
                let attrs = *h.attrs();
                let attr = *attrs.offset(c as isize);
                let mut next = c + 1;
                while next < end && *attrs.offset(next as isize) == attr {
                    next += 1;
                }
                let combined = if attr == last_attr {
                    last_combined
                } else if attr == prev_attr {
                    prev_combined
                } else {
                    let cached = crate::highlight::core::cached_combination(bg, attr, hl);
                    if cached > 0 {
                        prev_attr = last_attr;
                        prev_combined = last_combined;
                        last_attr = attr;
                        last_combined = cached;
                        cached
                    } else {
                        let computed = combine(bg, attr, h);
                        // A miss can allocate or reenter; reset older row cache entry defensively.
                        prev_attr = 0;
                        prev_combined = bg;
                        if computed > 0 {
                            last_attr = attr;
                            last_combined = computed;
                        } else {
                            last_attr = 0;
                            last_combined = bg;
                        }
                        // A miss can allocate or reenter; reload linebuf pointer before filling.
                        let attrs = *h.attrs();
                        core::slice::from_raw_parts_mut(
                            attrs.offset(c as isize),
                            (next - c) as usize,
                        )
                        .fill(computed);
                        c = next;
                        continue;
                    }
                };
                // Cache lookup, scan and fill cannot call back into Native.
                core::slice::from_raw_parts_mut(attrs.offset(c as isize), (next - c) as usize)
                    .fill(combined);
                c = next;
            }
        }
        let delta = super::reovim_grid_update(
            (*g).chars.add(off),
            (*g).attrs.add(off),
            (*g).vcols.add(off),
            max - off,
            *h.chars(),
            *h.attrs(),
            *h.vcols(),
            col as usize,
            end as usize,
            *h.exmode() || *h.debug() & RDB_NODELTA != 0,
        );
        let mut start_dirty = delta.start;
        let mut end_dirty = delta.end;
        col = end;
        if delta.clear_next {
            *(*g).chars.add(off + col as usize) = ascii(b' ');
            end_dirty += 1;
        }
        if off + (clear as usize) < max && *(*g).chars.add(off + clear as usize) == 0 {
            clear += 1;
        }
        let mut clear_dirty = -1;
        let mut clear_end = -1;
        if flags & SLF_RIGHTLEFT != 0 {
            for c in (clear_start..clear).rev() {
                if flags & SLF_INC_VCOL != 0 {
                    last_vcol += 1;
                }
                *(*g).vcols.add(off + c as usize) = last_vcol;
            }
        }
        clear_attr = combine(bg, clear_attr, h);
        for c in clear_start..clear {
            let i = off + c as usize;
            if *(*g).chars.add(i) != ascii(b' ')
                || *(*g).attrs.add(i) != clear_attr
                || *h.debug() & RDB_NODELTA != 0
            {
                *(*g).chars.add(i) = ascii(b' ');
                *(*g).attrs.add(i) = clear_attr;
                if clear_dirty == -1 {
                    clear_dirty = c;
                }
                clear_end = c + 1;
            }
            if flags & SLF_RIGHTLEFT == 0 {
                if flags & SLF_INC_VCOL != 0 {
                    last_vcol += 1;
                }
                *(*g).vcols.add(i) = last_vcol;
            }
        }
        if flags & SLF_RIGHTLEFT != 0 && start_dirty != -1 && clear_dirty != -1 {
            if (*g).throttled || clear_dirty >= start_dirty - 5 {
                start_dirty = clear_dirty;
            } else {
                crate::ui::reovim_ui_line(
                    g.cast(),
                    row,
                    invalid,
                    coloff + clear_dirty,
                    coloff + clear_dirty,
                    coloff + clear_end,
                    clear_attr,
                    flags & SLF_WRAP != 0,
                    h.ui(),
                );
            }
            clear_end = end_dirty;
        } else if start_dirty == -1 {
            start_dirty = clear_dirty;
            end_dirty = clear_dirty;
        } else if clear_end < end_dirty {
            clear_end = end_dirty;
        } else {
            end_dirty = end;
        }
        if clear_end > start_dirty {
            if !(*g).throttled {
                crate::ui::reovim_ui_line(
                    g.cast(),
                    row,
                    invalid,
                    coloff + start_dirty,
                    coloff + end_dirty,
                    coloff + clear_end,
                    clear_attr,
                    flags & SLF_WRAP != 0,
                    h.ui(),
                );
            } else if !(*g).dirty_col.is_null() {
                let p = (*g).dirty_col.offset(row as isize);
                *p = (*p).max(clear_end);
            }
        }
    }
}
unsafe fn grid_line_flush(h: &GridCtl) {
    unsafe {
        let g = *h.grid();
        *h.grid() = ptr::null_mut();
        *h.clear() = (*h.last()).max(*h.clear());
        assert!(*h.clear() <= *h.max());
        if *h.first() >= *h.clear() {
            return;
        }
        grid_put_linebuf(
            g,
            *h.row(),
            *h.col(),
            *h.first(),
            *h.last(),
            *h.clear(),
            *h.bg(),
            *h.clear_attr(),
            -1,
            *h.flags(),
            h,
        );
    }
}
unsafe fn grid_line_flush_if_valid_row(h: &GridCtl) {
    unsafe {
        if *h.row() < 0 || *h.row() >= (**h.grid()).rows {
            if *h.debug() & RDB_INVALID != 0 {
                abort();
            } else {
                *h.grid() = ptr::null_mut();
                return;
            }
        }
        grid_line_flush(h);
    }
}
unsafe fn grid_clear(
    v: *mut View,
    start_row: i32,
    end_row: i32,
    start_col: i32,
    mut end_col: i32,
    attr: i32,
    h: &GridCtl,
) {
    unsafe {
        for row in start_row..end_row {
            grid_line_start(v, row, h);
            end_col = end_col.min(*h.max());
            if *h.row() >= (**h.grid()).rows || start_col >= end_col {
                *h.grid() = ptr::null_mut();
                return;
            }
            grid_line_clear_end(start_col, end_col, attr, 0, h);
            grid_line_flush(h);
        }
    }
}
#[path = "abi.rs"]
pub mod abi;
pub(crate) unsafe fn schar_cells(sc: u32, h: &GridCtl) -> i32 {
    unsafe {
        if schar_get_ascii(sc) != 0 || sc == 0 {
            return 1;
        }
        let o = &*h.options();
        let w = crate::value::mbyte::retired::reovim_width_options();
        glyph_with(sc, h, |p| {
            crate::unicode::reovim_unicode_ptr2cells(p, &w, o.unicode_property())
        })
    }
}
unsafe fn grid_assign_handle(g: *mut Grid, h: &GridCtl) {
    unsafe {
        if (*g).handle == 0 {
            *h.last_handle() += 1;
            (*g).handle = *h.last_handle();
        }
    }
}
unsafe fn cluster(p: *const u8, len: i32, bounded: bool, h: &GridCtl) -> i32 {
    unsafe {
        crate::grapheme::reovim_cluster_len(
            p,
            len,
            bounded,
            crate::grapheme::utf8proc_grapheme_break_stateful,
            *h.arabic() != 0 && *h.bidi() == 0,
        )
    }
}
unsafe fn grid_line_puts(mut col: i32, text: *const u8, len: i32, attr: i32, h: &GridCtl) -> i32 {
    unsafe {
        assert!(!(*h.grid()).is_null());
        let start = col;
        let max = *h.max();
        let mut p = text;
        let chars = *h.chars();
        let attrs = *h.attrs();
        let vcols = *h.vcols();
        if col < max
            && len != 0
            && *p != 0
            && col > *h.first()
            && col < *h.last()
            && *chars.offset(col as isize) == 0
        {
            *chars.offset((col - 1) as isize) = ascii(b'>');
        }
        while col < max && (len < 0 || p.offset_from(text) < len as isize) && *p != 0 {
            let b = *p;
            // Fast path (`RS-005`): printable ASCII byte not followed by a UTF-8 continuation
            // or combining byte (`>= 0x80`) always forms a single-cell ASCII glyph.
            let next_is_ascii =
                (len >= 0 && p.offset_from(text) + 1 >= len as isize) || *p.add(1) < 0x80;
            if (0x20..0x7f).contains(&b) && next_is_ascii {
                *chars.offset(col as isize) = ascii(b);
                *attrs.offset(col as isize) = attr;
                *vcols.offset(col as isize) = -1;
                col += 1;
                p = p.add(1);
                continue;
            }
            let mut blen;
            if len >= 0 {
                let remaining = len - p.offset_from(text) as i32;
                blen = cluster(p, remaining, true, h);
                if blen > remaining {
                    blen = 1;
                }
            } else {
                blen = cluster(p, 0, false, h);
            }
            let mut first = 0;
            let mut glyph = crate::render::ptrlen2schar(
                p,
                blen,
                &mut first,
                |c| !crate::grapheme::utf8proc_grapheme_break(32, c),
                |a, b, state| {
                    crate::grapheme::composes(
                        a,
                        b,
                        state,
                        crate::grapheme::utf8proc_grapheme_break_stateful,
                        *h.arabic() != 0 && *h.bidi() == 0,
                    )
                },
                |p, n| schar_from_buf(p, n, h),
            );
            let o = &*h.options();
            let w = crate::value::mbyte::retired::reovim_width_options();
            let mut cells =
                crate::unicode::reovim_unicode_ptr2cells_len(p, blen, &w, o.unicode_property());
            if cells > 2 || glyph == 0 {
                cells = 1;
                glyph = schar_from_char(0xfffd, h);
            }
            if col + cells > max {
                glyph = ascii(b'>');
                cells = 1;
            }
            *chars.offset(col as isize) = glyph;
            *attrs.offset(col as isize) = attr;
            *vcols.offset(col as isize) = -1;
            if cells == 2 {
                *chars.offset((col + 1) as isize) = 0;
                *attrs.offset((col + 1) as isize) = attr;
                *vcols.offset((col + 1) as isize) = -1;
            }
            col += cells;
            p = p.add(blen as usize);
        }
        if col > start {
            *h.first() = (*h.first()).min(start);
            *h.last() = (*h.last()).max(col);
        }
        col - start
    }
}
unsafe fn line_do_arabic_shape(buf: *mut u32, cols: i32, h: &GridCtl) {
    unsafe {
        // SAFETY: the caller passes `cols` linebuf cells starting at `buf`.
        let cells = core::slice::from_raw_parts(buf, cols.max(0) as usize);
        // Branch-free (vectorizable) prescan: an all-ASCII row has nothing to shape.
        if cells.iter().fold(0, |acc, &c| acc | c) < 0x80 {
            return;
        }
        let mut i = 0;
        while i < cols {
            let c = *buf.offset(i as isize);
            // Single-byte ASCII cells (`< 0x80`) are never in the Arabic block.
            if c >= 0x80 && schar_in_arabic_block(c, h) {
                break;
            }
            i += 1;
        }
        if i == cols {
            return;
        }
        let mut previous = 0;
        let mut c0 = 0;
        let mut c1 = 0;
        schar_get_first_two_codepoints(*buf.offset(i as isize), &mut c0, &mut c1, h);
        while i < cols {
            let mut next = 0;
            let mut next1 = 0;
            schar_get_first_two_codepoints(
                if i + 1 < cols {
                    *buf.offset((i + 1) as isize)
                } else {
                    0
                },
                &mut next,
                &mut next1,
                h,
            );
            if c0 & 0xff00 == 0x0600 {
                let mut new1 = c1;
                let new0 = crate::regex::reovim_arabic_shape(
                    c0,
                    &mut new1,
                    next,
                    next1,
                    previous,
                    &raw const crate::regex::REOVIM_ARABIC_HOST,
                );
                if new0 != c0 || new1 != c1 {
                    let mut old = [0; 32];
                    schar_get(old.as_mut_ptr(), *buf.offset(i as isize), h);
                    let mut out = [0; 32];
                    let mut n =
                        crate::unicode::reovim_utf_char2bytes(new0, out.as_mut_ptr()) as usize;
                    if new1 != 0 {
                        n += crate::unicode::reovim_utf_char2bytes(new1, out.as_mut_ptr().add(n))
                            as usize;
                    }
                    let off = (crate::text_unicode::reovim_text_charlen(c0)
                        + if c1 != 0 {
                            crate::text_unicode::reovim_text_charlen(c1)
                        } else {
                            0
                        }) as usize;
                    let mut rest = crate::garray::string_len(old.as_ptr().add(off));
                    if rest + n + 1 > 32 {
                        let bounds = crate::text_unicode::reovim_text_cp_bounds(
                            old.as_ptr().add(off),
                            old.as_ptr().add(off + rest - 1),
                            1,
                        );
                        rest -= bounds.begin_off as usize + 1;
                    }
                    ptr::copy_nonoverlapping(old.as_ptr().add(off), out.as_mut_ptr().add(n), rest);
                    *buf.offset(i as isize) = schar_from_buf(out.as_ptr(), n + rest, h);
                }
            }
            previous = c0;
            c0 = next;
            c1 = next1;
            i += 1;
        }
    }
}
unsafe fn field<T>(p: *mut c_void, off: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(off).cast() }
}
unsafe fn win_grid_alloc(w: *mut c_void, h: &GridCtl) {
    unsafe {
        let o = &WIN_OFFSETS;
        let v = field::<View>(w, o[0]);
        let g = field::<Grid>(w, o[1]);
        let rows = *field::<i32>(w, o[2]);
        let cols = *field::<i32>(w, o[3]);
        let floating = *field::<bool>(w, crate::value::window::WIN_FLOATING);
        let want = crate::ui::reovim_ui_has(6, h.ui()) || floating;
        let has = !(*g).chars.is_null();
        let height = *field::<i32>(w, crate::value::window::WIN_VIEW_HEIGHT);
        if height > *field::<i32>(w, o[4]) {
            *field::<i32>(w, o[5]) = 0;
            let lines = field::<*mut c_void>(w, o[6]);
            free(h, *lines);
            *lines = calloc(h, height as usize + 1, LINE_SIZE);
            *field::<i32>(w, o[4]) = height;
        }
        let mut resized = false;
        if want && (!has || (*g).rows != rows || (*g).cols != cols) {
            grid_alloc(g, rows, cols, (*g).valid, false, h);
            (*g).valid = true;
            if floating && *field::<bool>(w, o[7]) {
                *field::<bool>(w, o[8]) = true;
            }
            resized = true;
        } else if !want && has {
            grid_free(g, h);
            (*g).valid = false;
            resized = true;
        } else if want && has && !(*g).valid {
            grid_invalidate(g);
            (*g).valid = true;
        }
        if want {
            (*v).target = g;
            (*v).row = *field::<i32>(w, o[9]);
            (*v).col = *field::<i32>(w, o[10]);
        } else {
            (*v).target = h.default();
            (*v).row = *field::<i32>(w, crate::value::window::WIN_ROW) + *field::<i32>(w, o[9]);
            (*v).col = *field::<i32>(w, crate::value::window::WIN_COL) + *field::<i32>(w, o[10]);
        }
        if (*h.resizing() || resized) && want {
            crate::ui::retired::ui_call_grid_resize(
                (*g).handle as i64,
                (*g).cols as i64,
                (*g).rows as i64,
            );
            crate::ui::reovim_ui_check_cursor_grid((*g).handle, h.ui());
        }
    }
}
pub(crate) unsafe fn get_win_by_grid_handle(handle: i32, h: &GridCtl) -> *mut c_void {
    unsafe {
        let wh = &*h.windows();
        let mut w = *wh.first_win();
        while !w.is_null() {
            if (*field::<Grid>(w, WIN_OFFSETS[1])).handle == handle {
                return w;
            }
            w = *field::<*mut c_void>(w, crate::value::window::WIN_NEXT);
        }
        ptr::null_mut()
    }
}
unsafe fn grid_free_all_mem(h: &GridCtl) {
    unsafe {
        grid_free(h.default(), h);
        grid_free(h.message_grid(), h);
        free(h, (*h.message_grid()).dirty_col.cast());
        (*h.message_grid()).dirty_col = ptr::null_mut();
        free(h, (*h.chars()).cast());
        free(h, (*h.attrs()).cast());
        free(h, (*h.vcols()).cast());
        free(h, *h.scratch());
        super::retired::reovim_grid_glyph_destroy();
    }
}
unsafe fn get_bordertext_col(total: i32, width: i32, align: i32, _h: &GridCtl) -> i32 {
    match align {
        0 => 1,
        1 => ((total - width) / 2 + 1).max(1),
        2 => (total - width + 1).max(1),
        _ => unreachable!(),
    }
}
unsafe fn string_cells(p: *const u8, h: &GridCtl) -> i32 {
    unsafe {
        let o = &*h.options();
        let w = crate::value::mbyte::retired::reovim_width_options();
        crate::unicode::reovim_string_cells(
            p,
            0,
            false,
            &w,
            o.unicode_property(),
            crate::grapheme::utf8proc_grapheme_break_stateful,
            *h.arabic() != 0 && *h.bidi() == 0,
        ) as i32
    }
}
unsafe fn grid_draw_bordertext(
    v: crate::decoration::NativeVec<crate::decoration::VirtChunk>,
    mut col: i32,
    winbl: i32,
    hl: *const i32,
    bt: i32,
    mut overflow: i32,
    h: &GridCtl,
) {
    unsafe {
        let default = *hl.offset(BORDER_HL[if bt == 0 { 0 } else { 1 }] as isize);
        if overflow > 0 {
            let attr = crate::highlight::core::abi::reovim_hlcore_hl_apply_winblend(
                winbl,
                default,
                h.highlight(),
            );
            grid_line_puts(1, c"<".as_ptr().cast(), -1, attr, h);
            col += 1;
            overflow += 1;
        }
        let mut i = 0;
        while i < v.size {
            let mut attr = -1;
            let mut text = crate::decoration::reovim_next_virt_text_chunk(v, &mut i, &mut attr);
            if text.is_null() {
                break;
            }
            if attr == -1 {
                attr = default;
            }
            if overflow > 0 {
                let cells = string_cells(text, h);
                if overflow >= cells {
                    overflow -= cells;
                    continue;
                }
                let o = &*h.options();
                while *text != 0 && overflow > 0 {
                    let w = crate::value::mbyte::retired::reovim_width_options();
                    overflow -=
                        crate::unicode::reovim_unicode_ptr2cells(text, &w, o.unicode_property());
                    text = text.add(cluster(text, 0, false, h) as usize);
                }
            }
            attr = crate::highlight::core::abi::reovim_hlcore_hl_apply_winblend(
                winbl,
                attr,
                h.highlight(),
            );
            col += grid_line_puts(col, text, -1, attr, h);
        }
    }
}
unsafe fn grid_draw_border(
    g: *mut Grid,
    config: *mut c_void,
    mut adj: *mut i32,
    winbl: i32,
    mut hl: *mut i32,
    h: &GridCtl,
) {
    unsafe {
        let o = &CONFIG_OFFSETS;
        let attrs = field::<i32>(config, o[0]);
        let mut default = [1; 4];
        if adj.is_null() {
            adj = default.as_mut_ptr();
        }
        if hl.is_null() {
            hl = *h.default_hl();
        }
        let mut chars = [0; 8];
        for (i, sc) in chars.iter_mut().enumerate() {
            *sc = schar_from_str(field::<u8>(config, o[1] + i * 32), h);
        }
        let a = core::slice::from_raw_parts(adj, 4);
        let rows = (*g).rows - a[0] - a[2];
        let cols = (*g).cols - a[1] - a[3];
        if a[0] != 0 {
            screengrid_line_start(g, 0, 0, h);
            if a[3] != 0 {
                grid_line_put_schar(0, chars[0], *attrs, h);
            }
            for i in 0..cols {
                grid_line_put_schar(i + a[3], chars[1], *attrs.add(1), h);
            }
            if *field::<bool>(config, o[2]) {
                let width = *field::<i32>(config, o[3]);
                let col = get_bordertext_col(cols, width, *field::<i32>(config, o[4]), h);
                grid_draw_bordertext(*field(config, o[5]), col, winbl, hl, 0, width - cols, h);
            }
            if a[1] != 0 {
                grid_line_put_schar(cols + a[3], chars[2], *attrs.add(2), h);
            }
            grid_line_flush(h);
        }
        for i in 0..rows {
            if a[3] != 0 {
                screengrid_line_start(g, i + a[0], 0, h);
                grid_line_put_schar(0, chars[7], *attrs.add(7), h);
                grid_line_flush(h);
            }
            if a[1] != 0 {
                let ic = if i == 0 && a[0] == 0 && chars[2] != 0 {
                    2
                } else {
                    3
                };
                screengrid_line_start(g, i + a[0], 0, h);
                grid_line_put_schar(cols + a[3], chars[ic], *attrs.add(ic), h);
                grid_line_flush(h);
            }
        }
        if a[2] != 0 {
            screengrid_line_start(g, rows + a[0], 0, h);
            if a[3] != 0 {
                grid_line_put_schar(0, chars[6], *attrs.add(6), h);
            }
            for i in 0..cols {
                let ic = if i == 0 && a[3] == 0 && chars[6] != 0 {
                    6
                } else {
                    5
                };
                grid_line_put_schar(i + a[3], chars[ic], *attrs.add(ic), h);
            }
            if *field::<bool>(config, o[6]) {
                let width = *field::<i32>(config, o[7]);
                let col = get_bordertext_col(cols, width, *field::<i32>(config, o[8]), h);
                grid_draw_bordertext(*field(config, o[9]), col, winbl, hl, 1, width - cols, h);
            }
            if a[1] != 0 {
                grid_line_put_schar(cols + a[3], chars[4], *attrs.add(4), h);
            }
            grid_line_flush(h);
        }
    }
}

unsafe fn malloc(h: &GridCtl, n: usize) -> *mut c_void {
    unsafe { crate::allocation::reovim_xmalloc(n, h.allocation()) }
}
unsafe fn free(h: &GridCtl, p: *mut c_void) {
    unsafe { crate::allocation::reovim_xfree(p, h.allocation()) }
}
unsafe fn calloc(h: &GridCtl, n: usize, size: usize) -> *mut c_void {
    unsafe { crate::allocation::reovim_xcalloc(n, size, h.allocation()) }
}

/// Borrowed API text uses the same glyph owner and composing policy as Native screen characters.
///
/// # Safety
/// Text is NUL terminated, `firstc` is writable and the Native glyph/Unicode owners remain live.
pub unsafe fn api_schar<T>(p: *const u8, firstc: *mut i32, _host: *const T) -> u32 {
    // SAFETY: caller guarantees `p` is NUL-terminated, `firstc` is writable, and `host` is live.
    unsafe {
        if *p < 0x80 && (*p == 0 || *p.add(1) < 0x80) {
            *firstc = i32::from(*p);
            return u32::from(*p);
        }
        let h = &GridCtl;
        let breaks = crate::grapheme::utf8proc_grapheme_break_stateful;
        let arabic = *h.arabic() != 0 && *h.bidi() == 0;
        crate::render::ptr2schar(
            p,
            firstc,
            |c| c >= 128 && !breaks(32, c, core::ptr::null_mut()),
            |a, b, state| crate::grapheme::composes(a, b, state, breaks, arabic),
            |p, n| schar_from_buf(p, n, h),
        )
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn rs_005_grid_line_puts_has_ascii_fast_path() {
        let src = include_str!("controller.rs")
            .split("mod tests {")
            .next()
            .unwrap();
        assert!(
            src.contains("next_is_ascii"),
            "RS-005: grid_line_puts must fast-path printable ASCII runs before grapheme clustering"
        );
    }
}
