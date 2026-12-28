//! Searches in a string, and a compiled pattern with several owners.
use super::{
    Code, Match, Matched, Program, Replacement, SubOptions, append_replacement, arabic_enabled,
    cluster_slice, recursive_error, vim_regexec_string,
};
use core::{cell::RefCell, ffi::CStr};
use std::{ffi::CString, rc::Rc};

impl Match {
    /// A match of `pattern`, compiled as Vim's `vim_regcomp(pattern, flags)` does; `None` when it
    /// does not compile (the error message has been given).
    pub fn compile(pattern: &CStr, flags: i32) -> Option<Self> {
        Program::compile(pattern, flags).map(|prog| Self::new(Some(prog), false))
    }

    /// Sets `regmatch.rm_ic`.
    pub fn set_ignorecase(&mut self, ic: bool) {
        self.ic = ic;
    }

    /// Vim's `vim_regexec(&regmatch, line, 0)`: true when the pattern matches in `line`.
    #[inline]
    pub fn is_match(&mut self, line: &CStr) -> bool {
        self.find(line, 0)
    }

    /// Vim's `vim_regexec(&regmatch, line, col)`.
    #[inline]
    pub fn find(&mut self, line: &CStr, col: usize) -> bool {
        self.find_in(line, col, false)
    }

    /// Vim's `vim_regexec_nl()`: `\n` in the pattern matches a line break in `text`.
    #[inline]
    pub fn find_newlines(&mut self, text: &CStr, col: usize) -> bool {
        self.find_in(text, col, true)
    }

    /// [`Self::is_match`] for a pattern that is kept elsewhere. `prog` is another program afterwards
    /// when the match went over to the other engine, `None` if that can not compile the pattern.
    #[inline]
    pub fn is_match_with(&mut self, prog: &mut Option<Program>, line: &CStr) -> bool {
        self.search(prog, line, 0, false)
    }

    #[inline]
    fn search(
        &mut self,
        prog: &mut Option<Program>,
        text: &CStr,
        col: usize,
        newlines: bool,
    ) -> bool {
        col <= text.count_bytes()
            && vim_regexec_string(self, prog, text, super::int_length(col), newlines)
    }

    fn find_in(&mut self, text: &CStr, col: usize, newlines: bool) -> bool {
        // The program is not in the match while the engine writes to that.
        let mut prog = self.prog.take();
        let found = self.search(&mut prog, text, col, newlines);
        self.prog = prog;
        found
    }

    /// Whether no text that begins with `byte` can match, which can be known when the pattern is
    /// bound to the start of the text. It costs less than to look for the end of a text.
    pub fn excludes_start(&self, byte: u8) -> bool {
        let Some(compiled) = self.prog.as_ref().map(Program::compiled) else {
            return false;
        };
        let Code::Nfa(nfa) = &compiled.code else {
            return false;
        };
        // `\Z` and combining characters are left to the engine.
        if !nfa.anchored || compiled.flags & 8 != 0 {
            return false;
        }
        let ic = compiled.flags & 1 != 0 || self.ic && compiled.flags & 2 == 0;
        if nfa.first == 0 {
            nfa.first_bytes.known() && !nfa.first_bytes.contains(byte, ic)
        } else {
            u8::try_from(nfa.first).is_ok_and(|first| {
                first.is_ascii()
                    && byte.is_ascii()
                    && byte != first
                    && !(ic && byte.eq_ignore_ascii_case(&first))
            })
        }
    }

    /// [`Self::is_match`] in `text`, which ends at its first NUL or where the slice ends. It is
    /// measured only when its first byte can start a match: a word condition reads a few bytes of
    /// what can be a very long line. A slice without a NUL is copied for that.
    pub(crate) fn is_match_start(&mut self, text: &[u8]) -> bool {
        if self.excludes_start(text.first().copied().unwrap_or(0)) {
            return false;
        }
        match CStr::from_bytes_until_nul(text) {
            Ok(text) => self.is_match(text),
            Err(_) => CString::new(text).is_ok_and(|text| self.is_match(&text)),
        }
    }

    /// Vim's `do_string_sub()`: `text` with the first match, or every match when `all`, replaced by
    /// `new`. `None` when nothing matches or a replacement gives an error.
    pub fn substitute(
        &mut self,
        text: &CStr,
        mut new: Replacement<'_>,
        all: bool,
    ) -> Option<Vec<u8>> {
        let bytes = text.to_bytes_with_nul();
        let mut out = Vec::new();
        let mut tail = 0;
        let mut empty_at = None;
        let mut found = false;
        while self.find_newlines(text, tail)
            && let Some((start, end)) = self.range(0)
        {
            // `\zs` in a look-behind can start a match before `tail`, or end it there.
            let empty_again = start == end && empty_at == Some(start);
            let (start, end) = (start.max(tail), end.max(tail));
            if start == end {
                // Once at a place: the empty match there comes back until a character is skipped.
                if empty_again || empty_at == Some(start) {
                    let len = cluster_slice(&bytes[tail..], arabic_enabled());
                    out.extend_from_slice(&bytes[tail..tail + len]);
                    tail += len;
                    continue;
                }
                empty_at = Some(start);
            }
            out.reserve(bytes.len() - tail);
            out.extend_from_slice(&bytes[tail..start]);
            let options = SubOptions {
                magic: true,
                escape: false,
            };
            if !append_replacement(Matched::Text(self, text), new.reborrow(), options, &mut out) {
                return None;
            }
            found = true;
            tail = end;
            if bytes[tail] == 0 || !all {
                break;
            }
        }
        found.then(|| {
            out.extend_from_slice(&bytes[tail..bytes.len() - 1]);
            out
        })
    }
}

struct SharedProgram {
    pattern: CString,
    flags: i32,
    /// `None` after an owner took the program with it.
    regex: RefCell<Option<Match>>,
}

/// One compiled pattern used by several owners.
///
/// Execution can fall back to the other engine, which releases the program and compiles a new
/// one. Upstream gives each owner a program of its own, so the owner that fell back leaves with
/// the new program and the others compile the pattern again when they next need it.
#[derive(Clone)]
pub struct SharedRegex(Rc<SharedProgram>);

impl SharedRegex {
    /// See [`Match::compile`].
    pub fn compile(pattern: &CStr, flags: i32) -> Option<Self> {
        let regex = Match::compile(pattern, flags)?;
        Some(Self(Rc::new(SharedProgram {
            pattern: pattern.to_owned(),
            flags,
            regex: RefCell::new(Some(regex)),
        })))
    }

    /// Whether another owner holds this program.
    pub fn is_shared(&self) -> bool {
        Rc::strong_count(&self.0) > 1
    }

    /// Whether the pattern matches in `line`, ignoring case when `ic` is set.
    pub fn is_match(&mut self, line: &CStr, ic: bool) -> bool {
        let Ok(mut slot) = self.0.regex.try_borrow_mut() else {
            recursive_error();
            return false;
        };
        if slot.is_none() {
            *slot = Match::compile(&self.0.pattern, self.0.flags);
        }
        let Some(regex) = slot.as_mut() else {
            return false;
        };
        let before = regex.prog.clone();
        regex.set_ignorecase(ic);
        let matched = regex.is_match(line);
        let replaced = match (&regex.prog, &before) {
            (Some(now), Some(before)) => !now.is(before),
            (now, before) => now.is_some() != before.is_some(),
        };
        if replaced {
            let replaced = SharedProgram {
                pattern: self.0.pattern.clone(),
                flags: self.0.flags,
                regex: RefCell::new(slot.take()),
            };
            drop(slot);
            self.0 = Rc::new(replaced);
        }
        matched
    }
}
