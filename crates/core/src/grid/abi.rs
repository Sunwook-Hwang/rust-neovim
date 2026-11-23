//! Native entry adapters call grid controllers directly.
use super::*;
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_schar_from_char(c: i32, host: *const Host) -> u32 {
    unsafe { schar_from_char(c, &*host) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_linecopy(
    grid: *mut Grid,
    to: i32,
    from: i32,
    col: i32,
    width: i32,
    _host: *const Host,
) {
    unsafe { linecopy(grid, to, from, col, width) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_grid_del_lines(
    grid: *mut Grid,
    row: i32,
    line_count: i32,
    end: i32,
    col: i32,
    width: i32,
    host: *const Host,
) {
    unsafe { grid_del_lines(grid, row, line_count, end, col, width, &*host) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_grid_ins_lines(
    grid: *mut Grid,
    row: i32,
    line_count: i32,
    end: i32,
    col: i32,
    width: i32,
    host: *const Host,
) {
    unsafe { grid_ins_lines(grid, row, line_count, end, col, width, &*host) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_grid_free(grid: *mut Grid, host: *const Host) {
    unsafe { grid_free(grid, &*host) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_grid_alloc(
    grid: *mut Grid,
    rows: i32,
    columns: i32,
    copy: bool,
    valid: bool,
    host: *const Host,
) {
    unsafe { grid_alloc(grid, rows, columns, copy, valid, &*host) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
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
    host: *const Host,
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
            &*host,
        )
    }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_grid_char_needs_redraw(
    grid: *mut Grid,
    col: i32,
    off_to: usize,
    cols: i32,
    host: *const Host,
) -> i32 {
    unsafe { grid_char_needs_redraw(grid, col, off_to, cols, &*host) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_grid_clear(
    grid: *mut View,
    start_row: i32,
    end_row: i32,
    start_col: i32,
    end_col: i32,
    attr: i32,
    host: *const Host,
) {
    unsafe { grid_clear(grid, start_row, end_row, start_col, end_col, attr, &*host) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_grid_line_flush_if_valid_row(host: *const Host) {
    unsafe { grid_line_flush_if_valid_row(&*host) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_grid_line_flush(host: *const Host) {
    unsafe { grid_line_flush(&*host) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_linebuf_mirror(
    firstp: *mut i32,
    lastp: *mut i32,
    clearp: *mut i32,
    width: i32,
    host: *const Host,
) {
    unsafe { linebuf_mirror(firstp, lastp, clearp, width, &*host) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_grid_line_mirror(width: i32, host: *const Host) {
    unsafe { grid_line_mirror(width, &*host) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_grid_line_cursor_goto(col: i32, host: *const Host) {
    unsafe { grid_line_cursor_goto(col, &*host) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_grid_line_clear_end(
    start_col: i32,
    end_col: i32,
    bg_attr: i32,
    clear_attr: i32,
    host: *const Host,
) {
    unsafe { grid_line_clear_end(start_col, end_col, bg_attr, clear_attr, &*host) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_grid_line_fill(
    start_col: i32,
    end_col: i32,
    sc: u32,
    attr: i32,
    host: *const Host,
) -> i32 {
    unsafe { grid_line_fill(start_col, end_col, sc, attr, &*host) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_grid_line_put_schar(
    col: i32,
    schar: u32,
    attr: i32,
    host: *const Host,
) {
    unsafe { grid_line_put_schar(col, schar, attr, &*host) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_grid_line_getchar(
    col: i32,
    attr: *mut i32,
    host: *const Host,
) -> u32 {
    unsafe { grid_line_getchar(col, attr, &*host) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_screengrid_line_start(
    grid: *mut Grid,
    row: i32,
    col: i32,
    host: *const Host,
) {
    unsafe { screengrid_line_start(grid, row, col, &*host) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_grid_line_start(view: *mut View, row: i32, host: *const Host) {
    unsafe { grid_line_start(view, row, &*host) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_grid_getchar(
    grid: *mut Grid,
    row: i32,
    col: i32,
    attrp: *mut i32,
    _host: *const Host,
) -> u32 {
    unsafe { grid_getchar(grid, row, col, attrp) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_grid_invalid_row(
    grid: *mut Grid,
    row: i32,
    _host: *const Host,
) -> bool {
    unsafe { grid_invalid_row(grid, row) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_grid_invalidate(grid: *mut Grid, _host: *const Host) {
    unsafe { grid_invalidate(grid) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_grid_clear_line(
    grid: *mut Grid,
    off: usize,
    width: i32,
    valid: bool,
    _host: *const Host,
) {
    unsafe { grid_clear_line(grid, off, width, valid) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_schar_get_first_two_codepoints(
    sc: u32,
    c0: *mut i32,
    c1: *mut i32,
    host: *const Host,
) {
    unsafe { schar_get_first_two_codepoints(sc, c0, c1, &*host) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_schar_in_arabic_block(sc: u32, host: *const Host) -> bool {
    unsafe { schar_in_arabic_block(sc, &*host) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_schar_get_ascii(sc: u32, _host: *const Host) -> i8 {
    schar_get_ascii(sc)
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_schar_get_first_codepoint(sc: u32, host: *const Host) -> i32 {
    unsafe { schar_get_first_codepoint(sc, &*host) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_schar_get_first_byte(sc: u32, host: *const Host) -> i8 {
    unsafe { schar_get_first_byte(sc, &*host) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_schar_len(sc: u32, host: *const Host) -> usize {
    unsafe { schar_len(sc, &*host) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_schar_get_adv(
    buf_out: *mut *mut u8,
    sc: u32,
    host: *const Host,
) -> usize {
    unsafe { schar_get_adv(buf_out, sc, &*host) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_schar_get(
    buf_out: *mut u8,
    sc: u32,
    host: *const Host,
) -> usize {
    unsafe { schar_get(buf_out, sc, &*host) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_schar_high(sc: u32, _host: *const Host) -> bool {
    schar_high(sc)
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_schar_cache_clear(host: *const Host) {
    unsafe { schar_cache_clear(&*host) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_schar_cache_clear_if_full(host: *const Host) -> bool {
    unsafe { schar_cache_clear_if_full(&*host) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_schar_from_buf(
    buf: *const u8,
    len: usize,
    host: *const Host,
) -> u32 {
    unsafe { schar_from_buf(buf, len, &*host) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_schar_from_str(str: *const u8, host: *const Host) -> u32 {
    unsafe { schar_from_str(str, &*host) }
}
/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_grid_adjust(
    grid: *mut View,
    row_off: *mut i32,
    col_off: *mut i32,
    _host: *const Host,
) -> *mut Grid {
    unsafe { grid_adjust(grid, row_off, col_off) }
}

/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_grid_assign_handle(grid: *mut Grid, host: *const Host) {
    unsafe { grid_assign_handle(grid, &*host) }
}

/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_grid_line_puts(
    col: i32,
    text: *const u8,
    textlen: i32,
    attr: i32,
    host: *const Host,
) -> i32 {
    unsafe { grid_line_puts(col, text, textlen, attr, &*host) }
}

/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_line_do_arabic_shape(
    buf: *mut u32,
    cols: i32,
    host: *const Host,
) {
    unsafe { line_do_arabic_shape(buf, cols, &*host) }
}

/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_schar_cells(sc: u32, host: *const Host) -> i32 {
    unsafe { schar_cells(sc, &*host) }
}

/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_get_win_by_grid_handle(
    handle: i32,
    host: *const Host,
) -> *mut c_void {
    unsafe { get_win_by_grid_handle(handle, &*host) }
}

/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_grid_draw_border(
    grid: *mut Grid,
    config: *mut c_void,
    adj: *mut i32,
    winbl: i32,
    hl_attr: *mut i32,
    host: *const Host,
) {
    unsafe { grid_draw_border(grid, config, adj, winbl, hl_attr, &*host) }
}

/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_get_bordertext_col(
    total_col: i32,
    text_width: i32,
    align: i32,
    host: *const Host,
) -> i32 {
    unsafe { get_bordertext_col(total_col, text_width, align, &*host) }
}

/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_grid_draw_bordertext(
    vt: crate::decoration::NativeVec<crate::decoration::VirtChunk>,
    col: i32,
    winbl: i32,
    hl_attr: *const i32,
    bt: i32,
    overflow: i32,
    host: *const Host,
) {
    unsafe { grid_draw_bordertext(vt, col, winbl, hl_attr, bt, overflow, &*host) }
}

/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_win_grid_alloc(wp: *mut c_void, host: *const Host) {
    unsafe { win_grid_alloc(wp, &*host) }
}

/// # Safety
/// Arguments and state obey the corresponding Native grid contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_grid_grid_free_all_mem(host: *const Host) {
    unsafe { grid_free_all_mem(&*host) }
}

pub(crate) mod direct {
    use super::reovim_grid_schar_get_adv;

    pub(crate) unsafe fn schar_get_adv(buf_out: *mut *mut u8, sc: u32) -> usize {
        unsafe { reovim_grid_schar_get_adv(buf_out, sc, crate::host_tables::grid()) }
    }
}
