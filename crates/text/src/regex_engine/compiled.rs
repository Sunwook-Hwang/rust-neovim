//! A compiled Vim regexp owned by Rust code.
use super::{
    Match, Matched, Replacement, SubOptions, append_replacement, arabic_enabled, cluster_slice,
    recursive_error, vim_regcomp, vim_regexec_string,
};
use core::{cell::RefCell, ffi::CStr};
use std::{ffi::CString, rc::Rc};

/// `regmatch_T` with its own program: compiled by [`CompiledRegex::compile`], freed on drop.
pub struct CompiledRegex {
    m: Match,
}

impl CompiledRegex {
    /// Vim's `vim_regcomp(pattern, flags)`; `None` when the pattern does not compile (the
    /// error message has been given).
    pub fn compile(pattern: &CStr, flags: i32) -> Option<Self> {
        let prog = vim_regcomp(pattern.as_ptr().cast(), flags);
        (!prog.is_null()).then(|| Self {
            m: Match::for_prog(prog, false),
        })
    }

    /// Sets `regmatch.rm_ic`.
    pub fn set_ignorecase(&mut self, ic: bool) {
        self.m.ic = ic;
    }

    /// Vim's `vim_regexec(&regmatch, line, 0)`: true when the pattern matches in `line`.
    pub fn is_match(&mut self, line: &CStr) -> bool {
        !self.m.prog.is_null() && vim_regexec_string(&mut self.m, line.as_ptr().cast(), 0, false)
    }

    /// [`Self::is_match`] in the text at `line` without measuring it first: a word condition reads
    /// a few bytes of what can be a very long line.
    ///
    /// # Safety
    /// `line` is NUL-terminated.
    pub(crate) unsafe fn is_match_at(&mut self, line: *const u8) -> bool {
        !self.m.prog.is_null() && vim_regexec_string(&mut self.m, line, 0, false)
    }

    /// Vim's `do_string_sub()`: `text` with the first match, or every match when `all`, replaced by
    /// `new`. `None` when nothing matches or a replacement gives an error.
    pub fn substitute(&mut self, text: &CStr, new: Replacement<'_>, all: bool) -> Option<Vec<u8>> {
        let bytes = text.to_bytes_with_nul();
        let base = text.as_ptr().cast::<u8>();
        let mut out = Vec::new();
        let mut tail = 0;
        let mut empty_at = None;
        let mut found = false;
        while !self.m.prog.is_null()
            && vim_regexec_string(&mut self.m, base, super::int_length(tail), true)
        {
            let start = self.m.start[0].addr() - base.addr();
            let end = self.m.end[0].addr() - base.addr();
            if start == end {
                // Once at a place: the empty match there comes back until a character is skipped.
                if empty_at == Some(start) {
                    let len = cluster_slice(&bytes[tail..], arabic_enabled());
                    out.extend_from_slice(&bytes[tail..tail + len]);
                    tail += len;
                    continue;
                }
                empty_at = Some(start);
            }
            out.reserve(bytes.len() - tail);
            out.extend_from_slice(bytes.get(tail..start).unwrap_or_default());
            let options = SubOptions {
                magic: true,
                escape: false,
            };
            // SAFETY: the match was just made in `text`, which is borrowed here, with its live program.
            if !unsafe {
                append_replacement(Matched::Text(&mut self.m, text), new, options, &mut out)
            } {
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

impl Drop for CompiledRegex {
    fn drop(&mut self) {
        // SAFETY: the match owns its program and is dropped here.
        unsafe { super::boundaries::reovim_regex_free_program(self.m.prog) };
    }
}

struct SharedProgram {
    pattern: CString,
    flags: i32,
    /// `None` after an owner took the program with it.
    regex: RefCell<Option<CompiledRegex>>,
}

/// One compiled pattern used by several owners.
///
/// Execution can fall back to the other engine, which releases the program and compiles a new
/// one. Upstream gives each owner a program of its own, so the owner that fell back leaves with
/// the new program and the others compile the pattern again when they next need it.
#[derive(Clone)]
pub struct SharedRegex(Rc<SharedProgram>);

impl SharedRegex {
    /// See [`CompiledRegex::compile`].
    pub fn compile(pattern: &CStr, flags: i32) -> Option<Self> {
        let regex = CompiledRegex::compile(pattern, flags)?;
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
            *slot = CompiledRegex::compile(&self.0.pattern, self.0.flags);
        }
        let Some(regex) = slot.as_mut() else {
            return false;
        };
        let before = regex.m.prog;
        regex.set_ignorecase(ic);
        let matched = regex.is_match(line);
        if regex.m.prog != before {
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
