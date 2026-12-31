//! Matches in a text that nobody changes, in any thread.
//!
//! [`Program::share`] gives a compiled pattern to other threads, and a [`Searcher`] runs it there with a
//! [`Room`] of its own. The lines come from [`HeldLines`]. Of the editor a match reads the options that
//! are single numbers or tables of them, and nothing else: each place in the engines that looks at the
//! cursor, the Visual area, a mark, a window or the groups of a syntax item, or that gives a message, asks
//! [`Rex::may_ask_editor`] first. Here that says no, and the match has no result ([`NoResult`]). The
//! thread of the editor then matches the line itself, with all that comes of it.
#![forbid(unsafe_code)]

use super::program::{Compiled, Room};
use super::{LastFirstLine, MultiMatch, Program, Rex, execute_code, int_length};
use core::{cell::Cell, sync::atomic::AtomicI32};
use reovim_base::typed_refs::LiveBuffer;
use std::sync::Arc;

/// The lines of a text that stays as it is.
pub trait HeldLines {
    /// Line `number`, counted from 1, with what `++bad=drop` left behind its text.
    fn line(&self, number: i32) -> Option<&[u8]>;
    fn count(&self) -> i32;
}

/// 'iskeyword' of `buffer`, a bit for each byte.
pub fn keywords(buffer: LiveBuffer<'_>) -> [u64; 4] {
    super::keywords_of(Some(buffer))
}

/// What a match that starts in `line` leaves behind for [`LastFirstLine`], when its result was known.
pub fn note_first_line(line: i32) {
    LastFirstLine::matched_from(line);
}

/// Why a match gave no result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoResult {
    /// It asked for what only the thread of the editor has, or needs the other engine.
    ForEditor,
    /// The line has taken long enough.
    TooLong,
}

/// How many times 10,000 steps a line may take, some 10 milliseconds: nobody looks at CTRL-C meanwhile.
const LOOKS: i32 = 200;

/// A compiled pattern for other threads.
pub struct SharedProgram {
    compiled: Arc<Compiled>,
    /// See [`Program::required`].
    required: i32,
}

const _: () = {
    const fn is_for_threads<T: Send + Sync>() {}
    is_for_threads::<SharedProgram>();
};

impl Program {
    /// The pattern for other threads, `None` when a match of it looks at the state of the editor.
    pub fn share(&self) -> Option<SharedProgram> {
        let compiled = self.compiled();
        // A match that never looks at CTRL-C could not end here.
        let is_free = !compiled.asks.editor && compiled.re_flags & 16 == 0;
        is_free.then(|| SharedProgram::of(self))
    }
}

impl SharedProgram {
    /// Also of a pattern that asks the editor: a match has [`NoResult`] then, when it comes to that.
    pub fn of(program: &Program) -> Self {
        Self {
            compiled: Arc::clone(program.compiled()),
            required: program.required.get(),
        }
    }

    /// Whether `program` gives the results of this one. It can have gone over to the other engine, or
    /// have learned from a match.
    pub fn is_that_of(&self, program: &Program) -> bool {
        Arc::ptr_eq(&self.compiled, program.compiled()) && self.required == program.required.get()
    }

    /// Whether a result holds only for a line with this number in a text of this many lines.
    pub fn depends_on_line_numbers(&self) -> bool {
        self.compiled.asks.line_numbers
    }
}

/// The text of a match that is not in the editor.
pub(crate) struct Held<'a> {
    lines: &'a dyn HeldLines,
    pub(super) keywords: [u64; 4],
    looks_left: Cell<i32>,
    /// The first and the last line that were read.
    reach: Cell<(i32, i32)>,
    no_result: Cell<Option<NoResult>>,
}

impl Held<'_> {
    /// The match asked the editor. Always false.
    #[cold]
    pub(super) fn refuse(&self) -> bool {
        self.no_result.set(Some(NoResult::ForEditor));
        false
    }

    #[inline(always)]
    pub(super) fn is_given_up(&self) -> bool {
        self.no_result.get().is_some()
    }

    /// The match has made 10,000 steps.
    #[cold]
    pub(super) fn has_taken_ticks(&self) {
        self.looks_left.set(self.looks_left.get() - 1);
        if self.looks_left.get() <= 0 && self.no_result.get().is_none() {
            self.no_result.set(Some(NoResult::TooLong));
        }
    }

    #[inline]
    pub(super) fn line(&self, number: i32) -> &[u8] {
        let (first, last) = self.reach.get();
        self.reach.set((first.min(number), last.max(number)));
        self.lines.line(number).unwrap_or_else(|| {
            self.refuse();
            b""
        })
    }
}

/// Runs a pattern in one thread.
pub struct Searcher<'a> {
    program: &'a SharedProgram,
    room: Room,
    held: Held<'a>,
    ticks: AtomicI32,
}

impl<'a> Searcher<'a> {
    /// `keywords` is 'iskeyword' of the buffer that `lines` come from.
    pub fn new(program: &'a SharedProgram, lines: &'a dyn HeldLines, keywords: [u64; 4]) -> Self {
        Self {
            program,
            room: Room::new(&program.compiled),
            held: Held {
                lines,
                keywords,
                looks_left: Cell::new(LOOKS),
                reach: Cell::new((0, 0)),
                no_result: Cell::new(None),
            },
            ticks: AtomicI32::new(0),
        }
    }

    /// [`MultiMatch::find`] from byte `col` of line `line` on: the number of lines of the match.
    pub fn find(&self, found: &mut MultiMatch, line: i32, col: i32) -> Result<i32, NoResult> {
        let Self {
            program,
            room,
            held,
            ticks,
        } = self;
        let rex = Rex {
            multi: true,
            first: line,
            maxline: held.lines.count() - line,
            maxcol: found.maxcol,
            held: Some(held),
            ticks,
            ..Rex::new(
                None,
                &program.compiled,
                room,
                found.ic != 0,
                &mut found.start,
                &mut found.end,
                &mut found.col,
            )
        };
        held.reach.set((line, line));
        let required = Cell::new(program.required);
        let lines = if col > 0 && col > int_length(held.line(line).len()) {
            0
        } else {
            execute_code(rex, &program.compiled.code, &required, col.max(0)).lines
        };
        if lines < 0 || required.get() != program.required {
            held.refuse();
        }
        held.no_result.take().map_or(Ok(lines), Err)
    }

    /// The next line comes. Whether the last one took more than 10,000 steps.
    pub fn next_line(&self) -> bool {
        self.held.looks_left.replace(LOOKS) != LOOKS
    }

    /// The first and the last line that the last match depends on.
    pub fn reach(&self) -> (i32, i32) {
        self.held.reach.get()
    }
}
