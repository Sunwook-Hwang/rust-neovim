//! Native entry adapters call grid controllers directly.
use super::*;
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_schar_from_char(c: i32) -> u32 {
    unsafe { schar_from_char(c, &GridCtl) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_grid_del_lines(
    grid: *mut Grid,
    row: i32,
    line_count: i32,
    end: i32,
    col: i32,
    width: i32,
) {
    // SAFETY: Caller guarantees `grid` and coordinates obey the native grid contract.
    unsafe { grid_del_lines(grid, row, line_count, end, col, width, &GridCtl) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_grid_ins_lines(
    grid: *mut Grid,
    row: i32,
    line_count: i32,
    end: i32,
    col: i32,
    width: i32,
) {
    // SAFETY: Caller guarantees `grid` and coordinates obey the native grid contract.
    unsafe { grid_ins_lines(grid, row, line_count, end, col, width, &GridCtl) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_grid_free(grid: *mut Grid) {
    unsafe { grid_free(grid, &GridCtl) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_grid_alloc(
    grid: *mut Grid,
    rows: i32,
    columns: i32,
    copy: bool,
    valid: bool,
) {
    // SAFETY: Caller guarantees `grid` and dimensions obey the native grid contract.
    unsafe { grid_alloc(grid, rows, columns, copy, valid, &GridCtl) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_grid_put_linebuf(
    grid: *mut Grid,
    row: i32,
    coloff: i32,
    col: i32,
    endcol: i32,
    clear_width: i32,
    bg_attr: i32,
    clear_attr: i32,
    last_vcol: i32,
    flags: i32,
) {
    unsafe {
        grid_put_linebuf(
            grid,
            row,
            coloff,
            col,
            endcol,
            clear_width,
            bg_attr,
            clear_attr,
            last_vcol,
            flags,
            &GridCtl,
        )
    }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_grid_clear(
    grid: *mut View,
    start_row: i32,
    end_row: i32,
    start_col: i32,
    end_col: i32,
    attr: i32,
) {
    // SAFETY: Caller guarantees `grid` and clear region obey the native grid contract.
    unsafe { grid_clear(grid, start_row, end_row, start_col, end_col, attr, &GridCtl) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_grid_line_flush_if_valid_row() {
    unsafe { grid_line_flush_if_valid_row(&GridCtl) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_grid_line_flush() {
    unsafe { grid_line_flush(&GridCtl) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_linebuf_mirror(
    firstp: *mut i32,
    lastp: *mut i32,
    clearp: *mut i32,
    width: i32,
) {
    unsafe { linebuf_mirror(firstp, lastp, clearp, width, &GridCtl) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_grid_line_mirror(width: i32) {
    unsafe { grid_line_mirror(width, &GridCtl) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_grid_line_cursor_goto(col: i32) {
    unsafe { grid_line_cursor_goto(col, &GridCtl) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_grid_line_clear_end(
    start_col: i32,
    end_col: i32,
    bg_attr: i32,
    clear_attr: i32,
) {
    unsafe { grid_line_clear_end(start_col, end_col, bg_attr, clear_attr, &GridCtl) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_grid_line_fill(
    start_col: i32,
    end_col: i32,
    sc: u32,
    attr: i32,
) -> i32 {
    unsafe { grid_line_fill(start_col, end_col, sc, attr, &GridCtl) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_grid_line_put_schar(col: i32, schar: u32, attr: i32) {
    unsafe { grid_line_put_schar(col, schar, attr, &GridCtl) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_grid_line_getchar(col: i32, attr: *mut i32) -> u32 {
    unsafe { grid_line_getchar(col, attr, &GridCtl) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_screengrid_line_start(grid: *mut Grid, row: i32, col: i32) {
    unsafe { screengrid_line_start(grid, row, col, &GridCtl) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_grid_line_start(view: *mut View, row: i32) {
    unsafe { grid_line_start(view, row, &GridCtl) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_grid_getchar(
    grid: *mut Grid,
    row: i32,
    col: i32,
    attrp: *mut i32,
) -> u32 {
    unsafe { grid_getchar(grid, row, col, attrp) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_grid_invalidate(grid: *mut Grid) {
    unsafe { grid_invalidate(grid) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_grid_clear_line(
    grid: *mut Grid,
    off: usize,
    width: i32,
    valid: bool,
) {
    unsafe { grid_clear_line(grid, off, width, valid) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_schar_get_ascii(sc: u32) -> i8 {
    schar_get_ascii(sc)
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_schar_get_first_codepoint(sc: u32) -> i32 {
    unsafe { schar_get_first_codepoint(sc, &GridCtl) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_schar_len(sc: u32) -> usize {
    unsafe { schar_len(sc, &GridCtl) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_schar_get_adv(buf_out: *mut *mut u8, sc: u32) -> usize {
    unsafe { schar_get_adv(buf_out, sc, &GridCtl) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_schar_get(buf_out: *mut u8, sc: u32) -> usize {
    unsafe { schar_get(buf_out, sc, &GridCtl) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_schar_high(sc: u32) -> bool {
    schar_high(sc)
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_schar_cache_clear() {
    unsafe { schar_cache_clear(&GridCtl) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_schar_cache_clear_if_full() -> bool {
    unsafe { schar_cache_clear_if_full(&GridCtl) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_schar_from_buf(buf: *const u8, len: usize) -> u32 {
    unsafe { schar_from_buf(buf, len, &GridCtl) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_schar_from_str(str: *const u8) -> u32 {
    unsafe { schar_from_str(str, &GridCtl) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_grid_adjust(
    grid: *mut View,
    row_off: *mut i32,
    col_off: *mut i32,
) -> *mut Grid {
    unsafe { grid_adjust(grid, row_off, col_off) }
}

/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_grid_assign_handle(grid: *mut Grid) {
    unsafe { grid_assign_handle(grid, &GridCtl) }
}

/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_grid_line_puts(
    col: i32,
    text: *const u8,
    textlen: i32,
    attr: i32,
) -> i32 {
    unsafe { grid_line_puts(col, text, textlen, attr, &GridCtl) }
}

/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_line_do_arabic_shape(buf: *mut u32, cols: i32) {
    unsafe { line_do_arabic_shape(buf, cols, &GridCtl) }
}

/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_schar_cells(sc: u32) -> i32 {
    unsafe { schar_cells(sc, &GridCtl) }
}

/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_get_win_by_grid_handle(handle: i32) -> *mut c_void {
    unsafe { get_win_by_grid_handle(handle, &GridCtl) }
}

/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_grid_draw_border(
    grid: *mut Grid,
    config: *mut c_void,
    adj: *mut i32,
    winbl: i32,
    hl_attr: *mut i32,
) {
    // SAFETY: Caller guarantees `grid`, `config`, `adj`, and `hl_attr` obey the native grid contract.
    unsafe { grid_draw_border(grid, config, adj, winbl, hl_attr, &GridCtl) }
}

/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_win_grid_alloc(wp: *mut c_void) {
    unsafe { win_grid_alloc(wp, &GridCtl) }
}

/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
pub unsafe extern "C" fn reovim_grid_grid_free_all_mem() {
    unsafe { grid_free_all_mem(&GridCtl) }
}

pub(crate) mod direct {
    use super::reovim_grid_schar_get_adv;

    pub(crate) unsafe fn schar_get_adv(buf_out: *mut *mut u8, sc: u32) -> usize {
        unsafe { reovim_grid_schar_get_adv(buf_out, sc) }
    }
}
