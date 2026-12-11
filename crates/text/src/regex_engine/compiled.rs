//! A compiled Vim regexp owned by Rust code.
use super::{Match, cache, vim_regcomp, vim_regexec_string};
use core::ffi::CStr;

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
        vim_regexec_string(&mut self.m, line.as_ptr().cast(), 0, false)
    }
}

impl Drop for CompiledRegex {
    fn drop(&mut self) {
        cache::release_or_free(self.m.prog);
    }
}
