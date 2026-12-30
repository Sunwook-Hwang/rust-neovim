//! A compiled pattern: what both engines share and the code of the engine that compiled it.

use super::{StateId, States, nfa::FirstBytes};
use core::cell::{Cell, OnceCell};
use memchr::memmem::Finder;
use reovim_base::text_scan::Engine;
use std::{
    ffi::{CStr, CString},
    rc::Rc,
};

pub(crate) struct Compiled {
    pub flags: u32,
    /// The `'regexpengine'` the pattern was compiled with: 0 when the engine was chosen for it.
    pub engine_number: i32,
    pub re_flags: i32,
    /// Set while the program is matched. It can not be used again before that ends (E956).
    pub in_use: Cell<bool>,
    pub code: Code,
}

impl Compiled {
    /// What the program holds, nearly.
    pub fn bytes(&self) -> usize {
        size_of::<Self>()
            + match &self.code {
                Code::Nfa(nfa) => nfa.states.bytes() + nfa.pattern.count_bytes(),
                Code::Bt(bt) => bt.code.len(),
            }
    }
}

pub(crate) enum Code {
    Nfa(NfaProgram),
    Bt(BtProgram),
}

pub(crate) struct NfaProgram {
    pub states: States,
    pub start: StateId,
    pub anchored: bool,
    /// The character a match starts with, 0 when there is not one such character.
    pub first: i32,
    /// What follows `first`, when the whole pattern is literal text.
    pub text: Option<CString>,
    /// `first` and `text` in one piece, made for the first buffer line that is searched.
    pub whole: OnceCell<Option<Box<Finder<'static>>>>,
    pub zend: i32,
    pub backref: i32,
    pub zgroups: bool,
    pub pattern: CString,
    /// Whether an execution that gets too expensive is given up for the other engine.
    pub automatic: bool,
    /// Every list id a state was marked with in earlier executions is at most this.
    pub used_lists: Cell<i32>,
    pub first_bytes: FirstBytes,
    /// Whether what a thread does depends only on that thread, so that one that is certain to end
    /// can be left out. Back-references and look-arounds look at which threads there are.
    pub independent: bool,
}

impl NfaProgram {
    /// The whole pattern when it is ASCII text. An ASCII line has it only where its bytes are; in
    /// other lines a character can be stored with more bytes than it needs.
    pub fn ascii_literal(&self) -> Option<&Finder<'static>> {
        let find = || {
            let first = u8::try_from(self.first).ok()?;
            let needle = [&[first], self.text.as_ref()?.to_bytes()].concat();
            (needle.is_ascii()).then(|| Box::new(Finder::new(&needle).into_owned()))
        };
        self.whole.get_or_init(find).as_deref()
    }
}

pub(crate) struct BtProgram {
    pub code: Box<[u8]>,
    /// The character a match starts with, 0 when it is not known.
    pub start: i32,
    pub anchored: bool,
    /// Where in `code` the longest literal text is that every match has.
    pub must: Option<usize>,
    /// The length of that text; see [`Program::required`].
    pub must_length: i32,
    pub zgroups: bool,
}

/// One owner of a compiled pattern. The cache and every user of the pattern have their own.
///
/// The owners share what was compiled, which no run changes in a way that shows. What a run leaves for
/// the next one is here, in the owner: in nvim each of them has compiled the pattern for itself.
pub struct Program {
    compiled: Rc<Compiled>,
    /// How much of the text that every match has is looked for. A comparison that ignores case can change
    /// it, and it stays so for the later runs of this owner.
    pub(super) required: Cell<i32>,
}

impl Clone for Program {
    /// Another owner, as if it had compiled the pattern just now.
    fn clone(&self) -> Self {
        Self::of(Rc::clone(&self.compiled))
    }
}

impl Program {
    pub(crate) fn new(compiled: Compiled) -> Self {
        Self::of(Rc::new(compiled))
    }

    fn of(compiled: Rc<Compiled>) -> Self {
        let required = match &compiled.code {
            Code::Nfa(_) => 0,
            Code::Bt(bt) => bt.must_length,
        };
        Self {
            compiled,
            required: Cell::new(required),
        }
    }

    pub(crate) fn compiled(&self) -> &Compiled {
        &self.compiled
    }

    /// Whether this is the only owner.
    pub(crate) fn is_last(&self) -> bool {
        Rc::strong_count(&self.compiled) == 1
    }

    /// Vim's `vim_regcomp()`: `None` when the pattern does not compile (the error message has been
    /// given).
    pub fn compile(pattern: &CStr, flags: i32) -> Option<Self> {
        super::vim_regcomp(pattern, flags)
    }

    /// Whether the pattern can match across lines.
    #[inline]
    pub fn is_multiline(&self) -> bool {
        self.compiled.flags & 4 != 0
    }

    /// The engine that runs it.
    #[inline]
    pub fn engine(&self) -> Engine {
        match self.compiled.code {
            Code::Nfa(_) => Engine::Automaton,
            Code::Bt(_) => Engine::Backtracking,
        }
    }

    /// Whether both own the same compiled pattern.
    #[inline]
    pub fn is(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.compiled, &other.compiled)
    }
}
