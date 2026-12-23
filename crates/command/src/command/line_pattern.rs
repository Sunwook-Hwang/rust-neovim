//! The compiled pattern of a command that works on whole lines: `:global` and `:substitute`.
use super::{
    ex_cmds_retired::{re_multiline, search_regcomp, vim_regfree},
    ranges::{cur_buffer, cur_window},
};
use crate::{
    regex::{MultiMatch, reovim_vim_regexec_multi},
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

/// Saves the pattern as both the last search and the last substitute pattern.
const SAVE_BOTH: i32 = 2;
/// Adds the pattern to the search history.
const TO_HISTORY: i32 = 32;

/// A compiled pattern and the match it found last. It owns the program.
pub(crate) struct LinePattern {
    state: MultiMatch,
    text: CString,
    multiline: bool,
}

impl LinePattern {
    /// Compiles `pattern`, or `last` when it is empty, and makes it the last search and substitute
    /// pattern. `None` after the engine reported why it can not.
    pub(crate) fn compile(pattern: &CStr, last: LastPattern) -> Option<Self> {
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
                SAVE_BOTH,
                last as i32,
                TO_HISTORY,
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

    /// Whether the pattern matches in `line` of the current buffer. `None` when the engine gave the
    /// program up; it matches nothing from then on.
    pub(crate) fn matches(&mut self, line: i32) -> Option<bool> {
        if self.state.prog.is_null() {
            return None;
        }
        // SAFETY: `state` owns the live program; the current window and buffer are live.
        let found = unsafe {
            reovim_vim_regexec_multi(
                &raw mut self.state,
                cur_window(),
                cur_buffer(),
                line,
                0,
                ptr::null_mut(),
                ptr::null_mut(),
            )
        };
        (!self.state.prog.is_null()).then_some(found != 0)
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
        let interrupt = crate::upcalls_edit::reovim_upcall_l5i_os_breakcheck;
        // SAFETY: The current buffer is live, and this is the main thread, which owns its lines.
        match unsafe { scan_matching_lines(cur_buffer(), first, last, simple, Some(interrupt)) } {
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
