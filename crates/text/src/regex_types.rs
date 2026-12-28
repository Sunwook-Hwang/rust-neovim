//! Shared regex ABI types (`Prog`) for L3 `reovim-text` (`R1a`).

pub use reovim_base::Position;

use crate::regex_engine::{Pos, Program};

/// A pattern and the last match of it in a string.
pub struct Match {
    pub prog: Option<Program>,
    pub(crate) start: [Pos; 10],
    pub(crate) end: [Pos; 10],
    /// The text of the last search, for `submatch()`, which has only the match.
    pub(crate) text: *const u8,
    pub col: i32,
    pub ic: bool,
}

impl Match {
    pub const fn new(prog: Option<Program>, ic: bool) -> Self {
        Self {
            prog,
            start: [Pos::UNSET; 10],
            end: [Pos::UNSET; 10],
            text: core::ptr::null(),
            col: 0,
            ic,
        }
    }

    /// Where capture group `n` starts and ends in the text of the last match, or `None` when it did
    /// not take part. The end can come before the start, see [`group_len`].
    #[inline]
    pub fn range(&self, n: usize) -> Option<(usize, usize)> {
        let (start, end) = (self.start[n], self.end[n]);
        (start.line >= 0 && end.line >= 0).then_some((start.col as usize, end.col as usize))
    }

    /// Capture group `n` of the last match, which was in `text`.
    #[inline]
    pub fn group<'t>(&self, n: usize, text: &'t [u8]) -> Option<&'t [u8]> {
        let (start, end) = self.range(n)?;
        let from = text.get(start..)?;
        from.get(..group_len(start, end, || from.len()))
    }
}

impl Default for Match {
    fn default() -> Self {
        Self::new(None, false)
    }
}

/// Length of the capture group `start..end`, both offsets in one line.
///
/// A group inside a look-around can end before it starts (`\(\w\@<!\)\@=`). Its text then runs
/// from its start to the end of the line, as in nvim; `rest` gives that length.
pub fn group_len(start: usize, end: usize, rest: impl FnOnce() -> usize) -> usize {
    end.checked_sub(start).unwrap_or_else(rest)
}
