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
    pub topline: unsafe extern "C" fn(*mut c_void),
    pub find_buffer: unsafe extern "C" fn(i32) -> *mut c_void,
    pub ensure_loaded: unsafe extern "C-unwind" fn(*mut c_void) -> bool,
    pub line: unsafe extern "C" fn(*mut c_void, i32) -> *mut u8,
    pub line_length: unsafe extern "C" fn(*mut c_void, i32) -> i32,
    pub format: unsafe extern "C" fn(*mut u8, usize, i32, i32, *const u8),
    pub replace: unsafe extern "C-unwind" fn(*mut c_void, i32, *const u8, bool, bool),
    pub append: unsafe extern "C-unwind" fn(*mut c_void, i32, *const u8, i32, bool) -> i32,
    pub log10: unsafe extern "C" fn(f64) -> f64,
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
        (h.topline)(*r.window);
        let preview = **h.inccommand == b's' && ((*e).line1 != old.line || (*e).line2 != old.line);
        let mut column_width = 0;
        let buffer = if preview {
            let buffer = (h.find_buffer)(preview_number);
            assert!(!buffer.is_null());
            if results.size > 0 {
                let last = *results.items.add(results.size - 1);
                let highest = last.start.row.max(last.end.row);
                assert!(highest > 0);
                column_width = (h.log10)(highest as f64) as i32 + 4;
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
                        let line = (h.line)(original, next);
                        line_size = (h.line_length)(original, next) + column_width + 1;
                        if line_size > capacity {
                            text = reovim_xrealloc(text.cast(), line_size as usize, alloc)
                                .cast::<u8>();
                            capacity = line_size;
                        }
                        line
                    };
                    (h.format)(text, line_size as usize, column_width - 3, next, line);
                    if preview_line == 0 {
                        (h.replace)(buffer, 1, text, true, false);
                    } else {
                        (h.append)(buffer, preview_line, text, line_size, false);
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
        topline,
        find_buffer,
        ensure_loaded,
        line,
        line_length,
        format,
        replace,
        append,
        log10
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
