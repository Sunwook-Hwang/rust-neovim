//! Retired `drawline.c` (REOVIM_RUST_CORE): its C entry points, its file-scope state
//! (`extra_buf`, `extra_buf_size`, the margin cache), and its native helper callbacks.
#![allow(non_upper_case_globals)]
use super::MarginCache;
use crate::allocation::xrealloc;
use crate::screen::{FoldInfo, SpellVars};
use crate::startup::globals_retired as globals;
use core::{ffi::c_void, mem::MaybeUninit, ptr};

/// `linebuf_char`, `linebuf_attr` and `linebuf_vcol` (grid.h), read at every use.
pub(super) unsafe fn linebuf_char() -> *mut u32 {
    unsafe { *(&raw const globals::linebuf_char).cast() }
}
pub(super) unsafe fn linebuf_attr() -> *mut i32 {
    unsafe { *(&raw const globals::linebuf_attr).cast() }
}
pub(super) unsafe fn linebuf_vcol() -> *mut i32 {
    unsafe { *(&raw const globals::linebuf_vcol).cast() }
}
pub(super) use crate::terminal::retired::c_terminal_get_line_attributes as terminal_get_line_attributes;
pub(super) use crate::upcalls_l4_display::{
    reovim_upcall_l4d_diff_change_parse as diff_change_parse,
    reovim_upcall_l4d_diff_check_with_linestatus as diff_check_with_linestatus,
    reovim_upcall_l4d_diff_find_change as diff_find_change,
};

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
    cursor: (&raw const crate::cursor::retired::reovim_cursor_host).cast(),
    indent: (&raw const crate::value::indent::retired::reovim_indent_edit_host).cast(),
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

/// Pure-Rust line-number formatter matching `left ? "%-*d " : "%*d "` (`RS-004`).
pub(super) fn format_line_number(out: &mut [u8], left: bool, width: i32, value: i32) {
    if out.is_empty() {
        return;
    }
    let mut digits = [0u8; 16];
    let mut dpos = digits.len();
    let mut mag = value.unsigned_abs();
    if mag == 0 {
        dpos -= 1;
        digits[dpos] = b'0';
    } else {
        while mag != 0 {
            dpos -= 1;
            digits[dpos] = b'0' + (mag % 10) as u8;
            mag /= 10;
        }
    }
    if value < 0 {
        dpos -= 1;
        digits[dpos] = b'-';
    }
    let num = &digits[dpos..];
    let pad = (width.max(0) as usize).saturating_sub(num.len());
    let limit = out.len() - 1;
    let mut idx = 0;
    let push_spaces = |count: usize, buf: &mut [u8], idx: &mut usize| {
        let n = count.min(limit.saturating_sub(*idx));
        buf[*idx..*idx + n].fill(b' ');
        *idx += n;
    };
    let push_bytes = |bytes: &[u8], buf: &mut [u8], idx: &mut usize| {
        let n = bytes.len().min(limit.saturating_sub(*idx));
        buf[*idx..*idx + n].copy_from_slice(&bytes[..n]);
        *idx += n;
    };
    if left {
        push_bytes(num, out, &mut idx);
        push_spaces(pad + 1, out, &mut idx);
    } else {
        push_spaces(pad, out, &mut idx);
        push_bytes(num, out, &mut idx);
        push_spaces(1, out, &mut idx);
    }
    out[idx] = 0;
}

/// Formats a line number into `buffer[..size]` with trailing space and NUL (`RS-004`).
pub(super) unsafe fn reovim_line_format_number(
    buffer: *mut u8,
    size: usize,
    left: bool,
    width: i32,
    value: i32,
) {
    if size == 0 || buffer.is_null() {
        return;
    }
    // SAFETY: Caller passes a writable `buffer` of at least `size` bytes.
    let slice = unsafe { core::slice::from_raw_parts_mut(buffer, size) };
    format_line_number(slice, left, width, value);
}
/// `WinExtmark item = { (NS)ns, mark, row, col }; kv_push(win_extmark_arr, item);`
pub(super) unsafe fn reovim_line_push_watched(ns: u32, mark: u32, row: i32, col: i32) {
    unsafe {
        let v =
            (&raw mut globals::win_extmark_arr).cast::<crate::decoration::NativeVec<WinExtmark>>();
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
pub unsafe extern "C" fn drawline_free_all_mem() {
    unsafe { super::reovim_drawline_free_all_mem() }
}

#[cfg(test)]
mod tests {
    #[test]
    fn rs_004_line_number_format_avoids_snprintf() {
        let src = include_str!("retired.rs")
            .split("mod tests {")
            .next()
            .unwrap();
        assert!(
            !src.contains("snprintf("),
            "RS-004: drawline/retired.rs must format line numbers in pure Rust without varargs snprintf"
        );
    }

    #[test]
    fn format_line_number_matches_printf_semantics() {
        let mut buf = [0u8; 32];
        super::format_line_number(&mut buf, false, 4, 42);
        assert_eq!(&buf[..6], b"  42 \0");
        super::format_line_number(&mut buf, true, 4, 42);
        assert_eq!(&buf[..6], b"42   \0");
        super::format_line_number(&mut buf, false, 3, 10005);
        assert_eq!(&buf[..7], b"10005 \0");
        super::format_line_number(&mut buf, false, 4, 0);
        assert_eq!(&buf[..6], b"   0 \0");
        let mut small = [0u8; 4];
        super::format_line_number(&mut small, false, 4, 12345);
        assert_eq!(&small, b"123\0");
    }
}
