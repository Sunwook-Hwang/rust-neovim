//! A compiled Vim regexp owned by Rust code.
use super::{Match, cache, recursive_error, vim_regcomp, vim_regexec_string};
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
}

impl Drop for CompiledRegex {
    fn drop(&mut self) {
        cache::release_or_free(self.m.prog);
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
