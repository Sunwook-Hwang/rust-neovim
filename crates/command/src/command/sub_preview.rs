//! Substitute preview assembly and highlight placement borrow Native buffer storage.
use super::{operations::cursor, ranges::Exarg};
use crate::{
    allocation::{reovim_xfree, reovim_xrealloc, reovim_xstrdup},
    decoration::{ApiString, MarkPos},
    garray::string_len,
    value::mbyte::Position,
};
use core::ptr;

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
pub(super) struct OptVal {
    pub(super) kind: i32,
    pub(super) data: ApiString,
}

const OPT_VAL_STRING: i32 = 2;
const OPT_SHORTMESS: i32 = crate::options::ids::K_OPT_SHORTMESS;
const SID_NONE: i32 = -6;

use super::ex_cmds_retired::{buf_ensure_loaded, set_option_direct};
fn set_shortmess(text: *const u8) {
    // SAFETY: `text` is a valid NUL-terminated `'shortmess'` string on the editor main thread.
    let size = unsafe { string_len(text) };
    set_option_direct(
        OPT_SHORTMESS,
        OptVal {
            kind: OPT_VAL_STRING,
            data: ApiString {
                data: text.cast_mut(),
                size,
            },
        },
        0,
        SID_NONE,
    );
}

struct BoundedSliceWriter<'a> {
    buf: &'a mut [u8],
    len: usize,
}

impl<'a> BoundedSliceWriter<'a> {
    fn new(buf: &'a mut [u8]) -> Self {
        Self { buf, len: 0 }
    }

    fn push_bytes(&mut self, bytes: &[u8]) {
        let avail = self.buf.len().saturating_sub(self.len);
        let n = bytes.len().min(avail);
        self.buf[self.len..self.len + n].copy_from_slice(&bytes[..n]);
        self.len += n;
    }
}

impl core::fmt::Write for BoundedSliceWriter<'_> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        self.push_bytes(s.as_bytes());
        Ok(())
    }
}

fn format_preview_line_into(out: &mut [u8], width: i32, number: i32, line: &[u8]) -> usize {
    if out.is_empty() {
        return 0;
    }
    let max_len = out.len() - 1;
    let written = {
        let mut writer = BoundedSliceWriter::new(&mut out[..max_len]);
        let w = width.max(0) as usize;
        let _ = core::fmt::Write::write_fmt(&mut writer, format_args!("|{number:>w$}| "));
        writer.push_bytes(line);
        writer.len
    };
    out[written] = 0;
    written
}

/// # Safety
/// Result storage is borrowed for the synchronous preview; buffer pointers and callbacks obey Native contracts.
pub(crate) unsafe extern "C-unwind" fn reovim_show_sub(
    e: *const Exarg,
    old: Position,
    preview_lines: *const PreviewLines,
    highlight: i32,
    namespace: i32,
    preview_number: i32,
) -> i32 {
    unsafe {
        let saved = reovim_xstrdup(
            *crate::startup::globals_retired::p_shm
                .get()
                .cast_const()
                .cast::<*mut u8>(),
        );
        let original = super::ranges::cur_buffer();
        let results = &(*preview_lines).results;
        set_shortmess(c"F".as_ptr().cast());
        for i in 0..results.size {
            let result = *results.items.add(i);
            if result.start.row >= old.line {
                let position = cursor();
                (*position).line = result.start.row;
                (*position).col = result.start.col;
                break;
            }
        }
        crate::upcalls_l5_cursor::reovim_upcall_l5c_update_topline(super::ranges::cur_window());
        let preview = **crate::startup::globals_retired::p_icm
            .get()
            .cast_const()
            .cast::<*mut u8>()
            == b's'
            && ((*e).line1 != old.line || (*e).line2 != old.line);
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
                buf_ensure_loaded(buffer);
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
                    let line = if next
                        == reovim_state::typed_refs::BufferRef::from_raw_unchecked(original)
                            .read(reovim_state::typed_refs::buf::LINES)
                            + 1
                    {
                        c"".as_ptr().cast()
                    } else {
                        let line = crate::storage::memline::reovim_ml_get_buf(original, next);
                        line_size = crate::storage::memline::reovim_ml_get_length(original, next)
                            + column_width
                            + 1;
                        if line_size > capacity {
                            text = reovim_xrealloc(text.cast(), line_size as usize).cast::<u8>();
                            capacity = line_size;
                        }
                        line
                    };
                    if line_size > 0 {
                        let out_slice = core::slice::from_raw_parts_mut(text, line_size as usize);
                        let line_bytes = core::ffi::CStr::from_ptr(line.cast()).to_bytes();
                        format_preview_line_into(out_slice, column_width - 3, next, line_bytes);
                    }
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
                reovim_display::decoration::reovim_bufhl_add_hl_pos_offset(
                    buffer,
                    namespace,
                    highlight,
                    start,
                    end,
                    column_width,
                );
            }
            reovim_display::decoration::reovim_bufhl_add_hl_pos_offset(
                original,
                namespace,
                highlight,
                result.start,
                result.end,
                0,
            );
        }
        reovim_xfree(text.cast());
        set_shortmess(saved);
        reovim_xfree(saved.cast());
        if preview { 2 } else { 1 }
    }
}

#[cfg(test)]
mod tests {
    use super::format_preview_line_into;

    #[test]
    fn format_preview_line_into_formats_and_truncates_without_alloc() {
        let mut buf = [0xFFu8; 32];
        let n = format_preview_line_into(&mut buf, 4, 12, b"hello world");
        assert_eq!(&buf[..n], b"|  12| hello world");
        assert_eq!(buf[n], 0);

        let mut tiny = [0xFFu8; 10];
        let n_tiny = format_preview_line_into(&mut tiny, 3, 7, b"abcdef");
        assert_eq!(&tiny[..n_tiny], b"|  7| abc");
        assert_eq!(tiny[n_tiny], 0);

        assert_eq!(format_preview_line_into(&mut [], 3, 1, b"x"), 0);
    }
}
