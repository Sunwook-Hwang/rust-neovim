//! The compiled pattern of a command that works on whole lines: `:global` and `:substitute`.
use super::{
    ex_cmds_retired::{re_multiline, search_regcomp, vim_regfree},
    ranges::{cur_buffer, cur_window, live_buffer},
};
use crate::{
    regex::{
        Matched, MultiMatch, Pos, Replacement, SubOptions, append_replacement,
        reovim_vim_regexec_multi,
    },
    storage::parallel_search::{ScanOutcome, parse_simple_pattern, scan_matching_lines},
};
use core::{ffi::CStr, ptr};
use std::ffi::CString;

/// The remembered pattern an empty pattern stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LastPattern {
    Search = 0,
    Substitute = 1,
    /// Whichever of the two was used last.
    Either = 2,
}

/// Which lines a command wants.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Wanted {
    Matching,
    NotMatching,
}

impl Wanted {
    pub(crate) fn accepts(self, matched: bool) -> bool {
        matched == (self == Self::Matching)
    }
}

/// The user interrupted the search.
pub(crate) struct Interrupted;

/// What a pattern is compiled for, which decides where it is remembered.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Purpose {
    Global,
    Substitute,
    /// `:substitute` while it is typed.
    Preview,
}

impl Purpose {
    /// Which last pattern it becomes: 1 for the substitute pattern, 2 for the search one as well.
    fn saved_as(self) -> i32 {
        match self {
            Self::Global => 2,
            Self::Substitute | Self::Preview => 1,
        }
    }

    /// 32 adds the pattern to the search history.
    fn options(self) -> i32 {
        if self == Self::Preview { 0 } else { 32 }
    }
}

/// When a search has to give up, for the preview. Zero is never.
pub(crate) struct Deadline {
    time: u64,
    passed: bool,
}

impl Deadline {
    pub(crate) fn new(time: u64) -> Self {
        Self {
            time,
            passed: false,
        }
    }

    pub(crate) fn time(&self) -> u64 {
        self.time
    }

    /// Whether a search gave up at it or ended after it.
    pub(crate) fn has_passed(&self) -> bool {
        self.passed
    }
}

/// A compiled pattern and the match it found last. It owns the program.
pub(crate) struct LinePattern {
    state: MultiMatch,
    text: CString,
    multiline: bool,
}

impl LinePattern {
    /// Compiles `pattern`, or `last` when it is empty, and remembers it as `purpose`
    /// says. `None` after the engine reported why it can not.
    pub(crate) fn compile(pattern: &CStr, last: LastPattern, purpose: Purpose) -> Option<Self> {
        let mut state = super::ex_docmd_retired::empty_multi_match();
        let mut used = ptr::null_mut();
        // SAFETY: `pattern` is NUL-terminated and only read. After a success `used` is `pattern` or
        // the remembered pattern, copied before anything can replace it, and `prog` is live.
        let (text, multiline) = unsafe {
            let source = pattern.as_ptr().cast_mut().cast();
            if search_regcomp(
                source,
                pattern.count_bytes(),
                &mut used,
                purpose.saved_as(),
                last as i32,
                purpose.options(),
                &raw mut state,
            ) == 0
            {
                return None;
            }
            (
                CStr::from_ptr(used.cast()).to_owned(),
                re_multiline(state.prog.cast()) != 0,
            )
        };
        Some(Self {
            state,
            text,
            multiline,
        })
    }

    /// The pattern as it was compiled: the remembered one for an empty pattern.
    pub(crate) fn text(&self) -> &CStr {
        &self.text
    }

    pub(crate) fn set_ignore_case(&mut self, ignore: bool) {
        self.state.ic = ignore.into();
    }

    pub(crate) fn ignores_case(&self) -> bool {
        self.state.ic != 0
    }

    /// Whether a match can reach into the next line.
    pub(crate) fn is_multiline(&self) -> bool {
        self.multiline
    }

    /// Where the last match starts and ends, in lines from the one it was searched in.
    pub(crate) fn span(&self) -> (Pos, Pos) {
        (self.state.start[0], self.state.end[0])
    }

    /// Whether the pattern matches in `line` of the current buffer. `None` when the engine gave the
    /// program up; it matches nothing from then on.
    pub(crate) fn matches(&mut self, line: i32) -> Option<bool> {
        let found = self.matches_at(line, 0, &mut Deadline::new(0));
        (!self.state.prog.is_null()).then_some(found != 0)
    }

    /// Searches from byte `column` of `line` of the current buffer. Returns the number of lines the
    /// match touches, 0 for none.
    pub(crate) fn matches_at(&mut self, line: i32, column: i32, deadline: &mut Deadline) -> i32 {
        if self.state.prog.is_null() {
            return 0;
        }
        let mut gave_up = 0;
        // SAFETY: `state` owns the live program; the current window and buffer are live.
        unsafe {
            let touched = reovim_vim_regexec_multi(
                &raw mut self.state,
                cur_window(),
                cur_buffer(),
                line,
                column,
                &mut deadline.time,
                &mut gave_up,
            );
            deadline.passed |= gave_up != 0
                || crate::profile::reovim_profile_passed_limit(
                    deadline.time,
                    crate::os_time::reovim_os_hrtime,
                );
            touched
        }
    }

    /// Appends the replacement for the last match, which was searched from line `searched`, to
    /// `out`: `source` as it stands in `:substitute`, with a backslash before each backslash and
    /// CR that is meant as it is. `false` after an error.
    pub(crate) fn append_replacement(
        &mut self,
        searched: i32,
        source: &CStr,
        out: &mut Vec<u8>,
    ) -> bool {
        if self.state.prog.is_null() {
            return false;
        }
        let matched = Matched::Lines {
            found: &mut self.state,
            first: searched,
            count: super::ranges::lines(),
        };
        // SAFETY: `state` owns the live program and holds its last match in the current buffer.
        unsafe {
            let options = SubOptions {
                magic: crate::options::magic_isset(),
                escape: true,
            };
            append_replacement(matched, Replacement::Source(source), options, out)
        }
    }

    /// The lines from `first` to `last` of the current buffer that `wanted` accepts, in order.
    pub(crate) fn select_lines(
        &mut self,
        first: i32,
        last: i32,
        wanted: Wanted,
    ) -> Result<Vec<i32>, Interrupted> {
        let selected = match self.scan_text(first, last) {
            ScanOutcome::Interrupted => return Err(Interrupted),
            ScanOutcome::Done(matching) if wanted == Wanted::Matching => matching,
            ScanOutcome::Done(matching) => lines_between(first, last, &matching),
            ScanOutcome::Fallback => self.select_one_by_one(first, last, wanted),
        };
        if reovim_base::editor_globals::got_int() {
            return Err(Interrupted);
        }
        Ok(selected)
    }

    /// Finds the matching lines by searching for the pattern's text in whole blocks. `Fallback`
    /// when the pattern is more than a piece of text.
    fn scan_text(&mut self, first: i32, last: i32) -> ScanOutcome<Vec<i32>> {
        let text = self.text.clone();
        let simple = (!self.multiline)
            .then(|| parse_simple_pattern(text.to_bytes(), self.state.ic != 0))
            .flatten();
        let Some(simple) = simple else {
            return ScanOutcome::Fallback;
        };
        match scan_matching_lines(live_buffer(), first, last, simple, None) {
            ScanOutcome::Done(hits) => ScanOutcome::Done(
                hits.into_iter()
                    .filter(|hit| {
                        !hit.needs_combining_verify || self.matches(hit.lnum) == Some(true)
                    })
                    .map(|hit| hit.lnum)
                    .collect(),
            ),
            ScanOutcome::Interrupted => ScanOutcome::Interrupted,
            ScanOutcome::Fallback => ScanOutcome::Fallback,
        }
    }

    fn select_one_by_one(&mut self, first: i32, last: i32, wanted: Wanted) -> Vec<i32> {
        let mut selected = Vec::new();
        for line in first..=last {
            if reovim_base::editor_globals::got_int() {
                break;
            }
            let Some(matched) = self.matches(line) else {
                break;
            };
            if wanted.accepts(matched) {
                selected.push(line);
            }
            crate::upcalls_edit::reovim_upcall_l5i_os_line_breakcheck();
        }
        selected
    }
}

impl Drop for LinePattern {
    fn drop(&mut self) {
        // SAFETY: The program came from `search_regcomp`, is null once the engine gave it up, and
        // is freed only here.
        unsafe { vim_regfree(self.state.prog.cast()) }
    }
}

/// The lines from `first` to `last` that are not in `taken`, which is in order.
fn lines_between(first: i32, last: i32, taken: &[i32]) -> Vec<i32> {
    let mut taken = taken.iter().peekable();
    (first..=last)
        .filter(|line| taken.next_if_eq(&line).is_none())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_between_skips_the_taken_lines() {
        assert_eq!(lines_between(2, 6, &[3, 6]), [2, 4, 5]);
        assert_eq!(lines_between(1, 3, &[]), [1, 2, 3]);
        assert!(lines_between(1, 2, &[1, 2]).is_empty());
        assert!(lines_between(3, 2, &[]).is_empty());
    }

    #[test]
    fn wanted_accepts_one_kind_of_line() {
        assert!(Wanted::Matching.accepts(true) && !Wanted::Matching.accepts(false));
        assert!(Wanted::NotMatching.accepts(false) && !Wanted::NotMatching.accepts(true));
    }
}
