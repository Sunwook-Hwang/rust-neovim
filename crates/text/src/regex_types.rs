//! Shared regex ABI types (`Prog`) for L3 `reovim-text` (`R1a`).

pub use reovim_base::Position;

use crate::regex_engine::Program;

/// A pattern and the last match of it in a string.
#[derive(Default)]
pub struct Match {
    pub prog: Option<Program>,
    pub(crate) start: [*mut u8; 10],
    pub(crate) end: [*mut u8; 10],
    /// Where the text of the last search was, for the groups to be measured from.
    pub(crate) text: usize,
    pub col: i32,
    pub ic: bool,
}

impl Match {
    pub const fn new(prog: Option<Program>, ic: bool) -> Self {
        Self {
            prog,
            start: [core::ptr::null_mut(); 10],
            end: [core::ptr::null_mut(); 10],
            text: 0,
            col: 0,
            ic,
        }
    }

    /// Where capture group `n` starts and ends in the text of the last match, or `None` when it did
    /// not take part. The end can come before the start, see [`group_len`].
    #[inline]
    pub fn range(&self, n: usize) -> Option<(usize, usize)> {
        let (start, end) = (self.start[n], self.end[n]);
        (!start.is_null() && !end.is_null()).then(|| {
            (
                start.addr().wrapping_sub(self.text),
                end.addr().wrapping_sub(self.text),
            )
        })
    }

    /// Capture group `n` of the last match, which was in `text`.
    #[inline]
    pub fn group<'t>(&self, n: usize, text: &'t [u8]) -> Option<&'t [u8]> {
        let (start, end) = self.range(n)?;
        let from = text.get(start..)?;
        from.get(..group_len(start, end, || from.len()))
    }

    /// Length of the text of capture group `n`, which begins at `start[n]`, or `None` when the
    /// group did not take part in the match. `rest` measures from a group's start to its line end.
    pub(crate) fn group_len(
        &self,
        n: usize,
        rest: impl FnOnce(*const u8) -> usize,
    ) -> Option<usize> {
        let (start, end) = self.range(n)?;
        Some(group_len(start, end, || rest(self.start[n])))
    }
}

/// Length of the capture group `start..end`, both offsets in one line.
///
/// A group inside a look-around can end before it starts (`\(\w\@<!\)\@=`). Its text then runs
/// from its start to the end of the line, as in nvim; `rest` gives that length.
pub fn group_len(start: usize, end: usize, rest: impl FnOnce() -> usize) -> usize {
    end.checked_sub(start).unwrap_or_else(rest)
}
