//! Shows the matches and replacements of `:substitute` for 'inccommand'.
use super::{
    ex_docmd_retired::set_string_option,
    printing::set_cursor_line_col,
    ranges::{cur_window, live_buffer},
};
use crate::{
    decoration::MarkPos,
    startup::globals_retired::p_shm,
    storage::memline::native::with_buf_line,
    value::{mbyte::Position, window::frame::direct::buflist_findnr},
};
use core::{cell::Cell, ops::RangeInclusive};
use reovim_base::{SyncCell, globals_retired::Align8, typed_refs::LiveBuffer};
use reovim_display::decoration::highlight_text;
use reovim_state::typed_refs::buf;
use std::ffi::{CStr, CString};

const OPT_INCCOMMAND: i32 = crate::options::ids::K_OPT_INCCOMMAND;
const OPT_SHORTMESS: i32 = crate::options::ids::K_OPT_SHORTMESS;

/// A match and what took its place.
#[derive(Clone, Copy)]
pub(super) struct SubResult {
    pub(super) start: MarkPos,
    pub(super) end: MarkPos,
    pub(super) pre_match: i32,
}

/// Where a preview goes: the namespace of its highlights and the buffer of the preview window.
#[derive(Clone, Copy)]
pub(super) struct Target {
    pub(super) namespace: i32,
    pub(super) buffer: i32,
}

/// The value of a global string option.
fn string_option(option: &SyncCell<Align8<8>>) -> CString {
    // SAFETY: The variable of a string option holds a pointer to its NUL-terminated value.
    unsafe { CStr::from_ptr(*option.get().cast_const().cast()).to_owned() }
}

/// Whether 'inccommand' asks for a preview.
pub(super) fn is_enabled() -> bool {
    reovim_base::option_values::INCCOMMAND.first_byte() != 0
}

/// Stops previews, because one took too long.
pub(super) fn disable() {
    set_string_option(OPT_INCCOMMAND, c"");
}

/// The highlight group of the replacements.
fn highlight_group() -> i32 {
    std::thread_local! {
        static GROUP: Cell<i32> = const { Cell::new(0) };
    }
    if GROUP.get() == 0 {
        let name = c"Substitute";
        // SAFETY: The name is a text of that length.
        GROUP.set(unsafe {
            crate::upcalls_l4_display::reovim_upcall_l4d_hg_syn_check_group(
                name.as_ptr().cast(),
                name.count_bytes(),
            )
        });
    }
    GROUP.get()
}

fn update_topline() {
    // SAFETY: The current window is live.
    unsafe { crate::upcalls_l5_cursor::reovim_upcall_l5c_update_topline(cur_window()) }
}

/// The text of the preview window: each line that has a replacement once, after its number.
struct PreviewText {
    /// The width of the "| number|" column and the space after it.
    column_width: usize,
    lines: i32,
    /// The last line of the buffer that is in the text.
    shown: i32,
}

impl PreviewText {
    fn new(results: &[SubResult]) -> Self {
        let highest = results
            .last()
            .map_or(1, |last| last.start.row.max(last.end.row));
        Self {
            column_width: highest.max(1).ilog10() as usize + 4,
            lines: 0,
            shown: 0,
        }
    }

    /// The lines `result` adds to the text, and where it is in the text then.
    fn place(&mut self, result: &SubResult) -> (RangeInclusive<i32>, (MarkPos, MarkPos)) {
        let mut first = if result.pre_match == 0 {
            result.start.row
        } else {
            result.pre_match
        };
        // A row that is not among the added lines is the last one there, or none.
        let mut before = 0;
        if first == self.shown {
            first += 1;
            before = self.lines;
        }
        let added = first..=result.end.row;
        let row = |line: i32| {
            if added.contains(&line) {
                self.lines + line - first + 1
            } else {
                before
            }
        };
        let at = |position: MarkPos| MarkPos {
            row: row(position.row),
            col: position.col,
        };
        let span = (at(result.start), at(result.end));
        self.lines += (result.end.row - first + 1).max(0);
        self.shown = result.end.row;
        (added, span)
    }

    fn format(&self, number: i32, text: &[u8]) -> CString {
        let width = self.column_width - 3;
        let mut line = format!("|{number:>width$}| ").into_bytes();
        line.extend_from_slice(text);
        CString::new(line).unwrap_or_default()
    }
}

/// Puts `text` below line `after` of the preview buffer, whose first line is there from the start.
fn put_line(buffer: LiveBuffer<'_>, after: i32, text: &CStr) {
    let (raw, line) = (buffer.as_ptr(), text.as_ptr().cast_mut().cast());
    // SAFETY: The buffer is live and loaded, and the text is copied.
    unsafe {
        if after == 0 {
            crate::storage::memline::ml_replace_buf(raw, 1, line, true, false);
        } else {
            crate::storage::memline::ml_append_buf(raw, after, line, 0, false);
        }
    }
}

/// The loaded buffer of the preview window.
fn preview_buffer<'a>(number: i32) -> LiveBuffer<'a> {
    let buffer = buflist_findnr(number);
    // SAFETY: A buffer from the buffer list is null or live; nothing deletes it during the preview.
    let live = unsafe {
        super::ex_cmds_retired::buf_ensure_loaded(buffer);
        LiveBuffer::from_raw(buffer)
    };
    live.expect("the preview buffer exists")
}

/// Highlights `results` of a `:substitute` over the lines `first` to `last`, and lists their lines in
/// the preview window when there may be more than the cursor line. Returns the kind of preview.
pub(super) fn show(
    results: &[SubResult],
    (first, last): (i32, i32),
    old_cursor: Position,
    target: Target,
) -> i32 {
    let shortmess = string_option(&p_shm);
    set_string_option(OPT_SHORTMESS, c"F");
    // The cursor goes to the nearest replacement below. With all of them above it is there already.
    if let Some(result) = results
        .iter()
        .find(|result| result.start.row >= old_cursor.line)
    {
        set_cursor_line_col(result.start.row, result.start.col);
    }
    update_topline();
    let highlight = highlight_group();
    let changed = live_buffer();
    let split = reovim_base::option_values::INCCOMMAND.first_byte() == b's'
        && (first, last) != (old_cursor.line, old_cursor.line);
    if split && !results.is_empty() {
        let buffer = preview_buffer(target.buffer);
        let mut text = PreviewText::new(results);
        for result in results {
            let above = text.lines;
            let (added, span) = text.place(result);
            for (row, number) in (above..).zip(added) {
                let line = if number > changed.read(buf::LINES) {
                    text.format(number, b"")
                } else {
                    with_buf_line(changed, number, |line| text.format(number, line))
                };
                put_line(buffer, row, &line);
            }
            let offset = text.column_width as i32;
            highlight_text(buffer, target.namespace, highlight, span, offset);
        }
    }
    for result in results {
        let span = (result.start, result.end);
        highlight_text(changed, target.namespace, highlight, span, 0);
    }
    set_string_option(OPT_SHORTMESS, &shortmess);
    if split { 2 } else { 1 }
}

#[cfg(test)]
mod tests {
    use super::{MarkPos, PreviewText, SubResult};

    fn result(pre_match: i32, start: (i32, i32), end: (i32, i32)) -> SubResult {
        let position = |(row, col)| MarkPos { row, col };
        SubResult {
            start: position(start),
            end: position(end),
            pre_match,
        }
    }

    fn placed(text: &mut PreviewText, result: &SubResult) -> (Vec<i32>, [i32; 4]) {
        let (added, (start, end)) = text.place(result);
        (added.collect(), [start.row, start.col, end.row, end.col])
    }

    #[test]
    fn each_line_is_listed_once() {
        let results = [
            result(0, (3, 1), (3, 2)),
            result(0, (3, 5), (3, 6)),
            result(0, (3, 8), (5, 1)),
            result(8, (9, 0), (9, 1)),
        ];
        let mut text = PreviewText::new(&results);
        assert_eq!(placed(&mut text, &results[0]), (vec![3], [1, 1, 1, 2]));
        assert_eq!(placed(&mut text, &results[1]), (vec![], [1, 5, 1, 6]));
        assert_eq!(placed(&mut text, &results[2]), (vec![4, 5], [1, 8, 3, 1]));
        assert_eq!(placed(&mut text, &results[3]), (vec![8, 9], [5, 0, 5, 1]));
    }

    #[test]
    fn numbers_are_as_wide_as_the_highest() {
        let text = PreviewText::new(&[result(0, (7, 0), (120, 0))]);
        assert_eq!(text.format(12, b"hello").to_bytes(), b"| 12| hello");
        assert_eq!(text.column_width, 6);
    }
}
