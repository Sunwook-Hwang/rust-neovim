//! Owned VimL expression parser state and highlight spans.
pub mod expressions;

use core::ffi::CStr;

/// Line and byte column in a parsed VimL expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Position {
    pub line: usize,
    pub column: usize,
}

/// Part of a line and the highlight group that the parser gave it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HighlightSpan {
    pub start: Position,
    pub end: usize,
    pub group: &'static CStr,
}

/// Single-line parser input cursor and optional highlight buffer.
pub(crate) struct State<'a> {
    source: &'a [u8],
    lines_read: u8,
    pub(crate) position: Position,
    pub(crate) colors: Option<Vec<HighlightSpan>>,
}

impl<'a> State<'a> {
    pub(crate) fn new(source: &'a [u8], highlight: bool) -> Self {
        Self {
            source,
            lines_read: 0,
            position: Position { line: 0, column: 0 },
            colors: highlight.then(Vec::new),
        }
    }

    pub(crate) fn line_bytes(&self, index: usize) -> Option<&'a [u8]> {
        if index == 0 && self.lines_read >= 1 {
            Some(self.source)
        } else {
            None
        }
    }

    pub(crate) fn last_line_len(&self) -> usize {
        if self.lines_read == 1 {
            self.source.len()
        } else {
            0
        }
    }

    pub(crate) fn has_colors(&self) -> bool {
        self.colors.is_some()
    }

    pub(crate) fn colors_mut(&mut self) -> Option<&mut [HighlightSpan]> {
        self.colors.as_deref_mut()
    }

    pub(crate) fn remaining_line(&mut self) -> Option<(&'a [u8], usize)> {
        if self.position.line == usize::from(self.lines_read) && self.lines_read < 2 {
            self.lines_read += 1;
        }
        let last_idx = usize::from(self.lines_read).checked_sub(1)?;
        let line = self.line_bytes(last_idx)?;
        let bytes = line.get(self.position.column..).unwrap_or(&[]);
        Some((bytes, line.len()))
    }

    pub(crate) fn advance(&mut self, line_size: usize, length: usize) {
        let column = self.position.column.wrapping_add(length);
        if column >= line_size {
            self.position.line = self.position.line.wrapping_add(1);
            self.position.column = 0;
        } else {
            self.position.column = column;
        }
    }

    pub(crate) fn highlight(&mut self, start: Position, length: usize, group: &'static CStr) {
        let Some(colors) = &mut self.colors else {
            return;
        };
        if length == 0 {
            return;
        }
        colors.push(HighlightSpan {
            start,
            end: start.column.wrapping_add(length),
            group,
        });
    }
}
