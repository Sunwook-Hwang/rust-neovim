//! Retired `drawline.c` (REOVIM_RUST_CORE): its C entry points, its file-scope state
//! (`extra_buf`, `extra_buf_size`, the margin cache), and its native helper callbacks.
#![allow(non_upper_case_globals)]
use super::MarginCache;
use crate::screen::{FoldInfo, SpellVars};
use core::{ffi::c_void, mem::MaybeUninit, ptr};

#[allow(clashing_extern_declarations)]
unsafe extern "C" {
    pub(super) static reovim_window_host: u8;
    pub(super) static reovim_screen_host: u8;
    pub(super) static reovim_grid_host: u8;
    pub(super) static reovim_highlight_core_host: u8;
    pub(super) static reovim_cursor_host: u8;
    pub(super) static reovim_indent_edit_host: u8;
    pub(super) static reovim_text_host: u8;
    pub(super) static reovim_decor_provider_host: u8;
    pub(super) static reovim_memline_host: u8;
    pub(super) static reovim_complete_host: u8;
    pub(super) static reovim_syntax_host: u8;
    pub(super) static reovim_highlight_group_boundary_host: u8;

    pub(super) static mut linebuf_char: *mut u32;
    pub(super) static mut linebuf_attr: *mut i32;
    pub(super) static mut linebuf_vcol: *mut i32;
    pub(super) static p_cpo: *mut u8;
    pub(super) static mut decor_state: u8;
    pub(super) static highlight_match: bool;
    pub(super) static search_match_lines: i32;
    pub(super) static search_match_endcol: i32;
    pub(super) static hl_attr_active: *mut i32;
    pub(super) static ns_hl_fast: i32;
    pub(super) static mut did_emsg: i32;
    pub(super) static mut spell_redraw_lnum: i32;
    pub(super) static cmdwin_win: *mut c_void;
    pub(super) static highlight_attr: [i32; 0];
    pub(super) static mut screen_search_hl: u8;
    static mut win_extmark_arr: crate::decoration::NativeVec<WinExtmark>;

    fn snprintf(buffer: *mut u8, size: usize, format: *const u8, ...) -> i32;
    fn xrealloc(pointer: *mut c_void, size: usize) -> *mut c_void;
    pub(super) fn diff_check_with_linestatus(
        window: *mut c_void,
        line: i32,
        status: *mut i32,
    ) -> i32;
    pub(super) fn diff_find_change(
        window: *mut c_void,
        line: i32,
        diffline: *mut super::winline::DiffLine,
    ) -> bool;
    pub(super) fn diff_change_parse(
        diffline: *mut super::winline::DiffLine,
        change: *mut super::winline::DiffChange,
        start: *mut i32,
        end: *mut i32,
    ) -> bool;
    pub(super) fn terminal_get_line_attributes(
        terminal: *mut c_void,
        window: *mut c_void,
        line: i32,
        attributes: *mut i32,
    );
}

/// `typedef struct { NS ns_id; uint64_t mark_id; int win_row; int win_col; } WinExtmark;`
#[repr(C)]
pub struct WinExtmark {
    ns_id: i32,
    mark_id: u64,
    win_row: i32,
    win_col: i32,
}

// Placeholder symbol kept for `statusline/retired.rs` (`StatusHost.lines`).
#[unsafe(no_mangle)]
pub static reovim_line_host: super::LineDeps = super::LineDeps {
    cursor: (&raw const reovim_cursor_host).cast(),
    indent: (&raw const reovim_indent_edit_host).cast(),
};

// File-scope state of the retired file.
/// `static char *extra_buf = NULL;`
pub(super) static mut extra_buf: *mut u8 = ptr::null_mut();
/// `static size_t extra_buf_size = 0;`
pub(super) static mut extra_buf_size: usize = 0;
/// `static ReovimMarginCache reovim_line_margin_cache;`
pub(super) static mut MARGIN_CACHE: MarginCache = MarginCache {
    virtual_column: 0,
    window: ptr::null_mut(),
    width1: 0,
    width2: 0,
    left: 0,
    right: 0,
};

/// `CharsizeArg` scratch `win_line()` kept on its stack (`sizeof` 256, `_Alignof` 8).
#[repr(C, align(8))]
struct CharsizeScratch([u8; CHARSIZE_ARG_SIZE]);
const CHARSIZE_ARG_SIZE: usize = 256;

// `static` C callbacks of the retired file, ported one to one.
/// `snprintf(buffer, size, left ? "%-*" PRIdLINENR " " : "%*" PRIdLINENR " ", width, value);`
pub(super) unsafe fn reovim_line_format_number(
    buffer: *mut u8,
    size: usize,
    left: bool,
    width: i32,
    value: i32,
) {
    let format: &[u8] = if left { b"%-*d \0" } else { b"%*d \0" };
    unsafe {
        snprintf(buffer, size, format.as_ptr(), width, value);
    }
}
/// `WinExtmark item = { (NS)ns, mark, row, col }; kv_push(win_extmark_arr, item);`
pub(super) unsafe fn reovim_line_push_watched(ns: u32, mark: u32, row: i32, col: i32) {
    unsafe {
        let v = &raw mut win_extmark_arr;
        if (*v).size == (*v).capacity {
            (*v).capacity = if (*v).capacity != 0 {
                (*v).capacity << 1
            } else {
                8
            };
            (*v).items =
                xrealloc((*v).items.cast(), size_of::<WinExtmark>() * (*v).capacity).cast();
        }
        (*v).items.add((*v).size).write(WinExtmark {
            ns_id: ns as i32,
            mark_id: u64::from(mark),
            win_row: row,
            win_col: col,
        });
        (*v).size += 1;
    }
}

/// `int win_line(win_T *wp, linenr_T lnum, int startrow, int endrow, int col_rows,
///   bool concealed, spellvars_T *spv, foldinfo_T foldinfo)`
///
/// # Safety
/// Retains the C entry point of the retired `drawline.c`; Native editor state is live.
#[unsafe(export_name = "win_line")]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C-unwind" fn win_line(
    wp: *mut c_void,
    lnum: i32,
    startrow: i32,
    endrow: i32,
    col_rows: i32,
    concealed: bool,
    spv: *mut SpellVars,
    foldinfo: FoldInfo,
) -> i32 {
    let mut viewport_size = MaybeUninit::<CharsizeScratch>::uninit();
    let mut check_size = MaybeUninit::<CharsizeScratch>::uninit();
    unsafe {
        super::winline::controller::reovim_win_line(
            wp,
            lnum,
            startrow,
            endrow,
            col_rows,
            concealed,
            spv,
            foldinfo,
            viewport_size.as_mut_ptr().cast(),
            check_size.as_mut_ptr().cast(),
        )
    }
}

/// `bool use_cursor_line_highlight(win_T *wp, linenr_T lnum)`
///
/// # Safety
/// Retains the C entry point of the retired `drawline.c`; Native editor state is live.
#[unsafe(export_name = "use_cursor_line_highlight")]
pub unsafe extern "C" fn use_cursor_line_highlight(wp: *mut c_void, lnum: i32) -> bool {
    unsafe { super::reovim_use_cursor_line_highlight(wp, lnum, ptr::null()) }
}

/// `void fill_foldcolumn(win_T *wp, foldinfo_T foldinfo, linenr_T lnum, int attr, int fdc,
///   bool is_virt, int *wlv_off, colnr_T *out_vcol, schar_T *out_buffer)`
///
/// # Safety
/// Retains the C entry point of the retired `drawline.c`; Native editor state is live.
#[unsafe(export_name = "fill_foldcolumn")]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn fill_foldcolumn(
    wp: *mut c_void,
    foldinfo: FoldInfo,
    lnum: i32,
    attr: i32,
    fdc: i32,
    is_virt: bool,
    wlv_off: *mut i32,
    out_vcol: *mut i32,
    out_buffer: *mut u32,
) {
    unsafe {
        super::reovim_fill_foldcolumn(
            wp, foldinfo, lnum, attr, fdc, is_virt, wlv_off, out_vcol, out_buffer,
        )
    }
}

/// `void drawline_free_all_mem(void)`: `#ifdef EXITFREE` in C; exported unconditionally
/// (only `foundations/memory_retired.rs` calls it, under the `exitfree` feature).
///
/// # Safety
/// Retains the C entry point of the retired `drawline.c`; called once at exit.
#[unsafe(export_name = "drawline_free_all_mem")]
pub unsafe extern "C" fn drawline_free_all_mem() {
    unsafe { super::reovim_drawline_free_all_mem() }
}
