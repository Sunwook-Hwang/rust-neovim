//! Substitute preview assembly and highlight placement borrow Native buffer storage.
use super::{
    operations::{OperationHost, cursor},
    ranges::{Exarg, RangeHost, read},
};
use crate::{
    allocation::{reovim_xfree, reovim_xrealloc, reovim_xstrdup},
    decoration::{DecorationHost, MarkPos, reovim_bufhl_add_hl_pos_offset},
    value::mbyte::Position,
};
use core::{ffi::c_void, ptr};
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SubResult {
    pub start: MarkPos,
    pub end: MarkPos,
    pub pre_match: i32,
}
#[repr(C)]
pub struct Results {
    pub size: usize,
    pub capacity: usize,
    pub items: *mut SubResult,
}
#[repr(C)]
pub struct PreviewLines {
    pub results: Results,
    pub lines_needed: i32,
}
#[repr(C)]
pub struct PreviewHost {
    pub range: *const RangeHost,
    pub operations: *const OperationHost,
    pub decoration: *const DecorationHost,
    pub shortmess: *const *mut u8,
    pub inccommand: *const *mut u8,
    pub set_shortmess: unsafe extern "C" fn(*const u8),
    pub ensure_loaded: unsafe extern "C-unwind" fn(*mut c_void) -> bool,
}
unsafe fn format_preview_line(out: *mut u8, size: usize, width: i32, number: i32, line: *const u8) {
    unsafe {
        if size == 0 {
            return;
        }
        let mut buf = Vec::with_capacity(size);
        let w = width.max(0) as usize;
        let _ = std::io::Write::write_fmt(&mut buf, format_args!("|{number:>w$}| "));
        let mut p = line;
        while *p != 0 && buf.len() + 1 < size {
            buf.push(*p);
            p = p.add(1);
        }
        let n = buf.len().min(size - 1);
        ptr::copy_nonoverlapping(buf.as_ptr(), out, n);
        *out.add(n) = 0;
    }
}
/// # Safety
/// Result storage is borrowed for the synchronous preview; buffer pointers and callbacks obey Native contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_show_sub(
    e: *const Exarg,
    old: Position,
    preview_lines: *const PreviewLines,
    highlight: i32,
    namespace: i32,
    preview_number: i32,
    host: *const PreviewHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let r = &*h.range;
        let alloc = (*(*r.lookup).arguments).allocation;
        let saved = reovim_xstrdup(*h.shortmess, alloc);
        let original = *r.buffer;
        let results = &(*preview_lines).results;
        (h.set_shortmess)(c"F".as_ptr().cast());
        for i in 0..results.size {
            let result = *results.items.add(i);
            if result.start.row >= old.line {
                let position = cursor(&*h.operations);
                (*position).line = result.start.row;
                (*position).col = result.start.col;
                break;
            }
        }
        (*crate::host_tables::screen()).update_topline(*r.window);
        let preview = **h.inccommand == b's' && ((*e).line1 != old.line || (*e).line2 != old.line);
        let mut column_width = 0;
        let buffer = if preview {
            let buffer = crate::value::window::frame::direct::buflist_findnr(preview_number);
            assert!(!buffer.is_null());
            if results.size > 0 {
                let last = *results.items.add(results.size - 1);
                let highest = last.start.row.max(last.end.row);
                assert!(highest > 0);
                column_width = (highest as f64).log10() as i32 + 4;
            }
            buffer
        } else {
            ptr::null_mut()
        };
        let mut text: *mut u8 = ptr::null_mut();
        let mut capacity = 0;
        let mut line_size = 0;
        let mut preview_line = 0;
        let mut original_line = 0;
        for i in 0..results.size {
            let result = *results.items.add(i);
            if !buffer.is_null() {
                let mut start = MarkPos {
                    row: 0,
                    col: result.start.col,
                };
                let mut end = MarkPos {
                    row: 0,
                    col: result.end.col,
                };
                (h.ensure_loaded)(buffer);
                let mut next = if result.pre_match == 0 {
                    result.start.row
                } else {
                    result.pre_match
                };
                if next == original_line {
                    next += 1;
                    start.row = preview_line;
                    end.row = preview_line;
                }
                while next <= result.end.row {
                    if next == result.start.row {
                        start.row = preview_line + 1;
                    }
                    if next == result.end.row {
                        end.row = preview_line + 1;
                    }
                    let line = if next == read::<i32>(original, 4, r) + 1 {
                        c"".as_ptr().cast()
                    } else {
                        let ml = crate::host_tables::memline();
                        let line = crate::storage::memline::reovim_ml_get_buf(original, next, ml);
                        line_size =
                            crate::storage::memline::reovim_ml_get_length(original, next, ml)
                                + column_width
                                + 1;
                        if line_size > capacity {
                            text = reovim_xrealloc(text.cast(), line_size as usize, alloc)
                                .cast::<u8>();
                            capacity = line_size;
                        }
                        line
                    };
                    format_preview_line(text, line_size as usize, column_width - 3, next, line);
                    if preview_line == 0 {
                        crate::storage::memline::ml_replace_buf(buffer, 1, text, true, false);
                    } else {
                        crate::storage::memline::ml_append_buf(
                            buffer,
                            preview_line,
                            text,
                            line_size,
                            false,
                        );
                    }
                    preview_line += 1;
                    next += 1;
                }
                original_line = result.end.row;
                reovim_bufhl_add_hl_pos_offset(
                    buffer,
                    namespace,
                    highlight,
                    start,
                    end,
                    column_width,
                    h.decoration,
                );
            }
            reovim_bufhl_add_hl_pos_offset(
                original,
                namespace,
                highlight,
                result.start,
                result.end,
                0,
                h.decoration,
            );
        }
        reovim_xfree(text.cast(), alloc);
        (h.set_shortmess)(saved);
        reovim_xfree(saved.cast(), alloc);
        if preview { 2 } else { 1 }
    }
}
crate::foundations::layout!(
    reovim_command_preview_host_layout,
    PreviewHost {
        range,
        operations,
        decoration,
        shortmess,
        inccommand,
        set_shortmess,
        ensure_loaded
    }
);
crate::foundations::layout!(
    reovim_sub_result_layout,
    SubResult {
        start,
        end,
        pre_match
    }
);
crate::foundations::layout!(
    reovim_preview_lines_layout,
    PreviewLines {
        results,
        lines_needed
    }
);
