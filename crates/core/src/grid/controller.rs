//! Grid storage and buffered row controllers borrow Native-owned allocations.
use crate::compositor::Grid;
use core::{ffi::c_void, ptr};
#[repr(C)]
pub struct View {
    pub target: *mut Grid,
    pub row: i32,
    pub col: i32,
}
#[repr(C)]
pub struct Host {
    pub size: *mut usize,
    pub chars: *mut *mut u32,
    pub attrs: *mut *mut i32,
    pub vcols: *mut *mut i32,
    pub scratch: *mut *mut c_void,
    pub grid: *mut *mut Grid,
    pub row: *mut i32,
    pub col: *mut i32,
    pub max: *mut i32,
    pub first: *mut i32,
    pub last: *mut i32,
    pub clear: *mut i32,
    pub bg: *mut i32,
    pub clear_attr: *mut i32,
    pub flags: *mut i32,
    pub full_screen: *const bool,
    pub debug: *const u32,
    pub invalid: u32,
    pub nodelta: u32,
    pub exmode: *const bool,
    pub rightleft: i32,
    pub wrap: i32,
    pub inc_vcol: i32,
    pub default: *mut Grid,
    pub allocation: *const crate::allocation::AllocationHost,
    pub glyph_insert: unsafe extern "C" fn(*const u8, usize) -> u32,
    pub glyph_at: unsafe extern "C" fn(u32) -> *const u8,
    pub glyph_count: unsafe extern "C" fn() -> usize,
    pub glyph_clear: unsafe extern "C" fn(),
    pub scroll: unsafe extern "C" fn(i64, i64, i64, i64, i64, i64, i64),
    pub arabic: *const i32,
    pub bidi: *const i32,
    pub options: *const crate::options::OptionHost,
    pub regex: *const crate::regex::RegexHost,
    pub arabic_host: *const crate::regex::ArabicHost,
    pub first_break: unsafe extern "C" fn(i32, i32) -> bool,
    pub last_handle: *mut i32,
    pub highlight: *const crate::highlight::core::Host,
    pub windows: *const crate::value::window::WindowHost,
    pub win_offsets: [usize; 11],
    pub config_offsets: [usize; 10],
    pub line_size: usize,
    pub resizing: *const bool,
    pub resize: unsafe extern "C" fn(i64, i64, i64),

    pub message_grid: *mut Grid,
    pub glyph_destroy: unsafe extern "C" fn(),
    pub default_hl: *mut *mut i32,
    pub border_hl: [i32; 2],
    pub decoration: *const crate::decoration::DecorationHost,
    pub ui: *const crate::ui::UiHost,
}
unsafe extern "C" {
    fn abort() -> !;
}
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
pub(crate) unsafe fn schar_from_buf(buf: *const u8, len: usize, h: &Host) -> u32 {
    unsafe {
        assert!(len < 32);
        if len <= 4 {
            let mut sc = 0;
            ptr::copy_nonoverlapping(buf, (&mut sc as *mut u32).cast(), len);
            sc
        } else {
            let idx = (h.glyph_insert)(buf, len);
            assert!(idx < 0xffffff);
            if cfg!(target_endian = "big") {
                idx + (255 << 24)
            } else {
                255 + (idx << 8)
            }
        }
    }
}
unsafe fn schar_from_str(p: *const u8, h: &Host) -> u32 {
    unsafe {
        if p.is_null() {
            0
        } else {
            schar_from_buf(p, crate::garray::string_len(p), h)
        }
    }
}
pub(crate) unsafe fn schar_get_adv(out: *mut *mut u8, sc: u32, h: &Host) -> usize {
    unsafe {
        let bytes = sc.to_ne_bytes();
        let p = if schar_high(sc) {
            (h.glyph_at)(index(sc))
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
unsafe fn schar_get(out: *mut u8, sc: u32, h: &Host) -> usize {
    unsafe {
        let mut p = out;
        let len = schar_get_adv(&mut p, sc, h);
        *p = 0;
        len
    }
}
pub(crate) unsafe fn schar_len(sc: u32, h: &Host) -> usize {
    unsafe {
        if schar_high(sc) {
            crate::garray::string_len((h.glyph_at)(index(sc)))
        } else {
            sc.to_ne_bytes().iter().position(|b| *b == 0).unwrap_or(4)
        }
    }
}
unsafe fn schar_get_first_byte(sc: u32, h: &Host) -> i8 {
    unsafe {
        if schar_high(sc) {
            *(h.glyph_at)(index(sc)) as i8
        } else {
            sc.to_ne_bytes()[0] as i8
        }
    }
}
pub(crate) fn schar_get_ascii(sc: u32) -> i8 {
    let b = sc.to_ne_bytes();
    if b[0] < 128 && b[1..] == [0, 0, 0] {
        b[0] as i8
    } else {
        0
    }
}
unsafe fn schar_in_arabic_block(sc: u32, h: &Host) -> bool {
    unsafe { (schar_get_first_byte(sc, h) as u8 & 254) == 216 }
}
unsafe fn glyph_with<T>(sc: u32, h: &Host, f: impl FnOnce(*const u8) -> T) -> T {
    unsafe {
        if schar_high(sc) {
            f((h.glyph_at)(index(sc)))
        } else {
            let mut bytes = [0; 8];
            bytes[..4].copy_from_slice(&sc.to_ne_bytes());
            f(bytes.as_ptr())
        }
    }
}
pub(crate) unsafe fn schar_get_first_codepoint(sc: u32, h: &Host) -> i32 {
    unsafe { glyph_with(sc, h, |p| crate::utf8::reovim_utf_ptr2char(p)) }
}
unsafe fn schar_get_first_two_codepoints(sc: u32, c0: *mut i32, c1: *mut i32, h: &Host) {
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
pub(crate) unsafe fn schar_from_char(mut c: i32, h: &Host) -> u32 {
    unsafe {
        if c >= 0x200000 {
            c = 0xfffd;
        }
        let mut b = [0; 32];
        let len = crate::unicode::reovim_utf_char2bytes(c, b.as_mut_ptr());
        schar_from_buf(b.as_ptr(), len as usize, h)
    }
}
unsafe fn schar_cache_clear(h: &Host) {
    unsafe {
        crate::decoration::reovim_decor_check_invalid_glyphs(h.decoration);
        (h.glyph_clear)();
        if !crate::options::reovim_check_chars_options(h.options).is_null() {
            abort();
        }
    }
}
unsafe fn schar_cache_clear_if_full(h: &Host) -> bool {
    unsafe {
        if (h.glyph_count)() > 1 << 21 {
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
unsafe fn screengrid_line_start(g: *mut Grid, row: i32, col: i32, h: &Host) {
    unsafe {
        *h.max = (*g).cols;
        assert!((*h.grid).is_null());
        *h.row = row;
        *h.grid = g;
        *h.col = col;
        *h.first = *h.size as i32;
        *h.max = (*h.max).min((*g).cols - *h.col);
        *h.last = 0;
        *h.clear = 0;
        *h.bg = 0;
        *h.clear_attr = 0;
        *h.flags = 0;
        assert!(*h.max as usize <= *h.size);
        if *h.full_screen && *h.debug & h.invalid != 0 {
            assert!(!(*h.chars).is_null());
            ptr::write_bytes(*h.chars, 255, *h.size);
            ptr::write_bytes(*h.attrs, 255, *h.size);
        }
    }
}
unsafe fn grid_line_start(v: *mut View, mut row: i32, h: &Host) {
    unsafe {
        let mut col = 0;
        let g = grid_adjust(v, &mut row, &mut col);
        screengrid_line_start(g, row, col, h);
    }
}
unsafe fn grid_line_getchar(mut col: i32, attr: *mut i32, h: &Host) -> u32 {
    unsafe {
        if col < *h.max {
            col += *h.col;
            let g = *h.grid;
            let off = *(*g).line_offset.offset(*h.row as isize) + col as usize;
            if !attr.is_null() {
                *attr = *(*g).attrs.add(off);
            }
            *(*g).chars.add(off)
        } else {
            ascii(b' ')
        }
    }
}
unsafe fn grid_line_put_schar(col: i32, sc: u32, attr: i32, h: &Host) {
    unsafe {
        assert!(!(*h.grid).is_null());
        if col >= *h.max {
            return;
        }
        *(*h.chars).offset(col as isize) = sc;
        *(*h.attrs).offset(col as isize) = attr;
        *(*h.vcols).offset(col as isize) = -1;
        *h.first = (*h.first).min(col);
        *h.last = (*h.last).max(col + 1);
    }
}
unsafe fn grid_line_fill(start: i32, mut end: i32, sc: u32, attr: i32, h: &Host) -> i32 {
    unsafe {
        end = end.min(*h.max);
        if start >= end {
            return end;
        }
        let n = (end - start) as usize;
        core::slice::from_raw_parts_mut((*h.chars).offset(start as isize), n).fill(sc);
        core::slice::from_raw_parts_mut((*h.attrs).offset(start as isize), n).fill(attr);
        ptr::write_bytes((*h.vcols).offset(start as isize), 255, n);
        *h.first = (*h.first).min(start);
        *h.last = (*h.last).max(end);
        end
    }
}
unsafe fn grid_line_clear_end(start: i32, end: i32, bg: i32, clear: i32, h: &Host) {
    unsafe {
        if *h.first > start {
            *h.first = start;
            *h.last = start;
        }
        *h.clear = end;
        *h.bg = bg;
        *h.clear_attr = clear;
    }
}
unsafe fn grid_line_cursor_goto(col: i32, h: &Host) {
    unsafe {
        crate::ui::reovim_ui_grid_cursor_goto((**h.grid).handle, *h.row, col, h.ui);
    }
}
pub(crate) unsafe fn linebuf_mirror(
    first: *mut i32,
    last: *mut i32,
    clear: *mut i32,
    width: i32,
    h: &Host,
) {
    unsafe {
        let f = *first;
        let l = *last;
        let n = (l - f) as usize;
        let mirror = width - 1;
        let scratch = (*h.scratch).cast::<u32>();
        ptr::copy_nonoverlapping((*h.chars).offset(f as isize), scratch.offset(f as isize), n);
        let mut c = f;
        while c < l {
            let rev = mirror - c;
            if c + 1 < l && *scratch.offset((c + 1) as isize) == 0 {
                *(*h.chars).offset((rev - 1) as isize) = *scratch.offset(c as isize);
                *(*h.chars).offset(rev as isize) = 0;
                c += 1;
            } else {
                *(*h.chars).offset(rev as isize) = *scratch.offset(c as isize);
            }
            c += 1;
        }
        let scratch = scratch.cast::<i32>();
        ptr::copy_nonoverlapping((*h.attrs).offset(f as isize), scratch.offset(f as isize), n);
        for c in f..l {
            *(*h.attrs).offset((mirror - c) as isize) = *scratch.offset(c as isize);
        }
        ptr::copy_nonoverlapping((*h.vcols).offset(f as isize), scratch.offset(f as isize), n);
        for c in f..l {
            *(*h.vcols).offset((mirror - c) as isize) = *scratch.offset(c as isize);
        }
        *first = width - *clear;
        *clear = width - f;
        *last = width - l;
    }
}
unsafe fn grid_line_mirror(width: i32, h: &Host) {
    unsafe {
        *h.clear = (*h.last).max(*h.clear);
        if *h.first >= *h.clear {
            return;
        }
        linebuf_mirror(h.first, h.last, h.clear, width, h);
        *h.flags |= h.rightleft;
    }
}
unsafe fn grid_char_needs_redraw(g: *mut Grid, col: i32, off: usize, cols: i32, h: &Host) -> i32 {
    unsafe {
        i32::from(
            cols > 0
                && (*(*h.chars).offset(col as isize) != *(*g).chars.add(off)
                    || *(*h.attrs).offset(col as isize) != *(*g).attrs.add(off)
                    || (cols > 1
                        && *(*h.chars).offset((col + 1) as isize) == 0
                        && *(*h.chars).offset((col + 1) as isize) != *(*g).chars.add(off + 1))
                    || *h.exmode
                    || *h.debug & h.nodelta != 0),
        )
    }
}
unsafe fn grid_free(g: *mut Grid, h: &Host) {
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
unsafe fn grid_alloc(g: *mut Grid, rows: i32, cols: i32, copy: bool, valid: bool, h: &Host) {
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
        if *h.size < cols as usize {
            free(h, (*h.chars).cast());
            free(h, (*h.attrs).cast());
            free(h, (*h.vcols).cast());
            free(h, *h.scratch);
            *h.chars = malloc(h, cols as usize * 4).cast();
            *h.attrs = malloc(h, cols as usize * 4).cast();
            *h.vcols = malloc(h, cols as usize * 4).cast();
            *h.scratch = malloc(h, cols as usize * 4);
            *h.size = cols as usize;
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
    h: &Host,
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
            (h.scroll)(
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
    h: &Host,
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
    h: &Host,
) {
    unsafe {
        scroll_lines(g, row, count, end, col, width, false, h);
    }
}
unsafe fn combine(a: i32, b: i32, h: &Host) -> i32 {
    if a == 0 {
        b
    } else if b == 0 {
        a
    } else {
        unsafe { crate::highlight::core::abi::reovim_hlcore_hl_combine_attr(a, b, h.highlight) }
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
    h: &Host,
) {
    unsafe {
        debug_assert!(row >= 0 && row < (*g).rows);
        end = end.min((*g).cols);
        if (*g).chars.is_null() || row < 0 || row >= (*g).rows || coloff >= (*g).cols {
            return;
        }
        let invalid = g != h.default && grid_invalid_row(g, row) && col == 0;
        let base = *(*g).line_offset.offset(row as isize);
        let off = base + coloff as usize;
        let max = base + (*g).cols as usize;
        if col > 0 && *(*g).chars.add(off + col as usize) == 0 {
            *(*h.chars).offset((col - 1) as isize) = ascii(b'>');
            *(*h.attrs).offset((col - 1) as isize) = *(*g).attrs.add(off + col as usize - 1);
            col -= 1;
        }
        let mut clear_start = end;
        if flags & h.rightleft != 0 {
            clear_start = col;
            col = end;
            end = clear;
            clear = col;
        }
        if *h.arabic != 0 && *h.bidi == 0 && end > col {
            line_do_arabic_shape((*h.chars).offset(col as isize), end - col, h);
        }
        if bg != 0 {
            let mut c = col;
            while c < end {
                let attrs = *h.attrs;
                let attr = *attrs.offset(c as isize);
                let cached = if attr == 0 {
                    bg
                } else {
                    crate::highlight::core::cached_combination(bg, attr, &*h.highlight)
                };
                if cached > 0 {
                    let mut next = c + 1;
                    while next < end && *attrs.offset(next as isize) == attr {
                        next += 1;
                    }
                    // Cache lookup, scan and fill cannot call back into Native.
                    core::slice::from_raw_parts_mut(attrs.offset(c as isize), (next - c) as usize)
                        .fill(cached);
                    c = next;
                } else {
                    *attrs.offset(c as isize) = combine(bg, attr, h);
                    // A miss can allocate or reenter; reload pointers/cache next time.
                    c += 1;
                }
            }
        }
        let delta = super::reovim_grid_update(
            (*g).chars.add(off),
            (*g).attrs.add(off),
            (*g).vcols.add(off),
            max - off,
            *h.chars,
            *h.attrs,
            *h.vcols,
            col as usize,
            end as usize,
            *h.exmode || *h.debug & h.nodelta != 0,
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
        if flags & h.rightleft != 0 {
            for c in (clear_start..clear).rev() {
                if flags & h.inc_vcol != 0 {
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
                || *h.debug & h.nodelta != 0
            {
                *(*g).chars.add(i) = ascii(b' ');
                *(*g).attrs.add(i) = clear_attr;
                if clear_dirty == -1 {
                    clear_dirty = c;
                }
                clear_end = c + 1;
            }
            if flags & h.rightleft == 0 {
                if flags & h.inc_vcol != 0 {
                    last_vcol += 1;
                }
                *(*g).vcols.add(i) = last_vcol;
            }
        }
        if flags & h.rightleft != 0 && start_dirty != -1 && clear_dirty != -1 {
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
                    flags & h.wrap != 0,
                    h.ui,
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
                    flags & h.wrap != 0,
                    h.ui,
                );
            } else if !(*g).dirty_col.is_null() {
                let p = (*g).dirty_col.offset(row as isize);
                *p = (*p).max(clear_end);
            }
        }
    }
}
unsafe fn grid_line_flush(h: &Host) {
    unsafe {
        let g = *h.grid;
        *h.grid = ptr::null_mut();
        *h.clear = (*h.last).max(*h.clear);
        assert!(*h.clear <= *h.max);
        if *h.first >= *h.clear {
            return;
        }
        grid_put_linebuf(
            g,
            *h.row,
            *h.col,
            *h.first,
            *h.last,
            *h.clear,
            *h.bg,
            *h.clear_attr,
            -1,
            *h.flags,
            h,
        );
    }
}
unsafe fn grid_line_flush_if_valid_row(h: &Host) {
    unsafe {
        if *h.row < 0 || *h.row >= (**h.grid).rows {
            if *h.debug & h.invalid != 0 {
                abort();
            } else {
                *h.grid = ptr::null_mut();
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
    h: &Host,
) {
    unsafe {
        for row in start_row..end_row {
            grid_line_start(v, row, h);
            end_col = end_col.min(*h.max);
            if *h.row >= (**h.grid).rows || start_col >= end_col {
                *h.grid = ptr::null_mut();
                return;
            }
            grid_line_clear_end(start_col, end_col, attr, 0, h);
            grid_line_flush(h);
        }
    }
}
#[path = "abi.rs"]
pub(crate) mod abi;
pub(crate) unsafe fn schar_cells(sc: u32, h: &Host) -> i32 {
    unsafe {
        if schar_get_ascii(sc) != 0 || sc == 0 {
            return 1;
        }
        let o = &*h.options;
        let w = (o.unicode_width_options)();
        glyph_with(sc, h, |p| {
            crate::unicode::reovim_unicode_ptr2cells(p, &w, o.unicode_property)
        })
    }
}
unsafe fn grid_assign_handle(g: *mut Grid, h: &Host) {
    unsafe {
        if (*g).handle == 0 {
            *h.last_handle += 1;
            (*g).handle = *h.last_handle;
        }
    }
}
unsafe fn cluster(p: *const u8, len: i32, bounded: bool, h: &Host) -> i32 {
    unsafe {
        let r = &*h.regex;
        crate::grapheme::reovim_cluster_len(
            p,
            len,
            bounded,
            r.grapheme_break,
            *h.arabic != 0 && *h.bidi == 0,
        )
    }
}
unsafe fn grid_line_puts(mut col: i32, text: *const u8, len: i32, attr: i32, h: &Host) -> i32 {
    unsafe {
        assert!(!(*h.grid).is_null());
        let start = col;
        let max = *h.max;
        let mut p = text;
        while col < max && (len < 0 || p.offset_from(text) < len as isize) && *p != 0 {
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
            let r = &*h.regex;
            let mut glyph = crate::render::ptrlen2schar(
                p,
                blen,
                &mut first,
                |c| !(h.first_break)(32, c),
                |a, b, state| {
                    crate::grapheme::composes(
                        a,
                        b,
                        state,
                        r.grapheme_break,
                        *h.arabic != 0 && *h.bidi == 0,
                    )
                },
                |p, n| schar_from_buf(p, n, h),
            );
            let o = &*h.options;
            let w = (o.unicode_width_options)();
            let mut cells =
                crate::unicode::reovim_unicode_ptr2cells_len(p, blen, &w, o.unicode_property);
            if cells > 2 || glyph == 0 {
                cells = 1;
                glyph = schar_from_char(0xfffd, h);
            }
            if col + cells > max {
                glyph = ascii(b'>');
                cells = 1;
            }
            if p == text && col > *h.first && col < *h.last && *(*h.chars).offset(col as isize) == 0
            {
                *(*h.chars).offset((col - 1) as isize) = ascii(b'>');
            }
            *(*h.chars).offset(col as isize) = glyph;
            *(*h.attrs).offset(col as isize) = attr;
            *(*h.vcols).offset(col as isize) = -1;
            if cells == 2 {
                *(*h.chars).offset((col + 1) as isize) = 0;
                *(*h.attrs).offset((col + 1) as isize) = attr;
                *(*h.vcols).offset((col + 1) as isize) = -1;
            }
            col += cells;
            p = p.add(blen as usize);
        }
        if col > start {
            *h.first = (*h.first).min(start);
            *h.last = (*h.last).max(col);
        }
        col - start
    }
}
unsafe fn line_do_arabic_shape(buf: *mut u32, cols: i32, h: &Host) {
    unsafe {
        let mut i = 0;
        while i < cols && !schar_in_arabic_block(*buf.offset(i as isize), h) {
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
                    h.arabic_host,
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
unsafe fn win_grid_alloc(w: *mut c_void, h: &Host) {
    unsafe {
        let o = &h.win_offsets;
        let wh = &*h.windows;
        let v = field::<View>(w, o[0]);
        let g = field::<Grid>(w, o[1]);
        let rows = *field::<i32>(w, o[2]);
        let cols = *field::<i32>(w, o[3]);
        let floating = *field::<bool>(w, wh.win_floating);
        let want = crate::ui::reovim_ui_has(6, h.ui) || floating;
        let has = !(*g).chars.is_null();
        let height = *field::<i32>(w, wh.win_view_height);
        if height > *field::<i32>(w, o[4]) {
            *field::<i32>(w, o[5]) = 0;
            let lines = field::<*mut c_void>(w, o[6]);
            free(h, *lines);
            *lines = calloc(h, height as usize + 1, h.line_size);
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
            (*v).target = h.default;
            (*v).row = *field::<i32>(w, wh.win_row) + *field::<i32>(w, o[9]);
            (*v).col = *field::<i32>(w, wh.win_col) + *field::<i32>(w, o[10]);
        }
        if (*h.resizing || resized) && want {
            (h.resize)((*g).handle as i64, (*g).cols as i64, (*g).rows as i64);
            crate::ui::reovim_ui_check_cursor_grid((*g).handle, h.ui);
        }
    }
}
pub(crate) unsafe fn get_win_by_grid_handle(handle: i32, h: &Host) -> *mut c_void {
    unsafe {
        let wh = &*h.windows;
        let mut w = *wh.first_win;
        while !w.is_null() {
            if (*field::<Grid>(w, h.win_offsets[1])).handle == handle {
                return w;
            }
            w = *field::<*mut c_void>(w, wh.win_next);
        }
        ptr::null_mut()
    }
}
unsafe fn grid_free_all_mem(h: &Host) {
    unsafe {
        grid_free(h.default, h);
        grid_free(h.message_grid, h);
        free(h, (*h.message_grid).dirty_col.cast());
        (*h.message_grid).dirty_col = ptr::null_mut();
        free(h, (*h.chars).cast());
        free(h, (*h.attrs).cast());
        free(h, (*h.vcols).cast());
        free(h, *h.scratch);
        (h.glyph_destroy)();
    }
}
unsafe fn get_bordertext_col(total: i32, width: i32, align: i32, _h: &Host) -> i32 {
    match align {
        0 => 1,
        1 => ((total - width) / 2 + 1).max(1),
        2 => (total - width + 1).max(1),
        _ => unreachable!(),
    }
}
unsafe fn string_cells(p: *const u8, h: &Host) -> i32 {
    unsafe {
        let o = &*h.options;
        let w = (o.unicode_width_options)();
        crate::unicode::reovim_string_cells(
            p,
            0,
            false,
            &w,
            o.unicode_property,
            (*h.regex).grapheme_break,
            *h.arabic != 0 && *h.bidi == 0,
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
    h: &Host,
) {
    unsafe {
        let default = *hl.offset(h.border_hl[if bt == 0 { 0 } else { 1 }] as isize);
        if overflow > 0 {
            let attr = crate::highlight::core::abi::reovim_hlcore_hl_apply_winblend(
                winbl,
                default,
                h.highlight,
            );
            grid_line_puts(1, c"<".as_ptr().cast(), -1, attr, h);
            col += 1;
            overflow += 1;
        }
        let mut i = 0;
        while i < v.size {
            let mut attr = -1;
            let mut text =
                crate::decoration::reovim_next_virt_text_chunk(v, &mut i, &mut attr, h.decoration);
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
                let o = &*h.options;
                while *text != 0 && overflow > 0 {
                    let w = (o.unicode_width_options)();
                    overflow -=
                        crate::unicode::reovim_unicode_ptr2cells(text, &w, o.unicode_property);
                    text = text.add(cluster(text, 0, false, h) as usize);
                }
            }
            attr = crate::highlight::core::abi::reovim_hlcore_hl_apply_winblend(
                winbl,
                attr,
                h.highlight,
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
    h: &Host,
) {
    unsafe {
        let o = &h.config_offsets;
        let attrs = field::<i32>(config, o[0]);
        let mut default = [1; 4];
        if adj.is_null() {
            adj = default.as_mut_ptr();
        }
        if hl.is_null() {
            hl = *h.default_hl;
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

unsafe fn malloc(h: &Host, n: usize) -> *mut c_void {
    unsafe { crate::allocation::reovim_xmalloc(n, h.allocation) }
}
unsafe fn free(h: &Host, p: *mut c_void) {
    unsafe { crate::allocation::reovim_xfree(p, h.allocation) }
}
unsafe fn calloc(h: &Host, n: usize, size: usize) -> *mut c_void {
    unsafe { crate::allocation::reovim_xcalloc(n, size, h.allocation) }
}
