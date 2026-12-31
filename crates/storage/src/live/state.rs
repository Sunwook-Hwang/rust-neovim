//! When a change of a file goes to its buffer, and when it is shown as a conflict.
//!
//! A [`FileState`] knows no editor, no clock and no file: it is told what was found and what the time is, and it says
//! what to do next.
#![forbid(unsafe_code)]

use super::look::{Found, Relation, Stamp};

/// Milliseconds of any clock that only goes forward.
pub type Millis = u64;

/// What the user is told about the file of a buffer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shown {
    #[default]
    Nothing,
    /// The buffer and the file have both changed.
    Conflict,
    /// The file is not there any more.
    Gone,
}

/// The buffer at the moment when a look ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BufferNow {
    pub is_modified: bool,
    /// It has the text that the look compared.
    pub is_as_compared: bool,
}

/// What to do after a look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// The buffer has what it should have.
    Nothing,
    /// Look again in so many milliseconds. Nothing is known yet.
    LookIn(Millis),
    /// The file has the text of the base again, or still: only the times are new.
    TakeStamp(Stamp),
    /// The file has the text of the buffer: they are in step.
    Agree(Stamp),
    /// Change the lines of the buffer.
    Apply(Stamp),
    /// Turn the file into lines with the reader of the editor, and ask again with [`FileState::looked`].
    Read(Stamp),
    /// Read the whole file again, and find out the encoding and the line endings if `detect`.
    Reload { stamp: Stamp, detect: bool },
    /// Keep the buffer and show what [`FileState::shown`] says now.
    Show { stamp: Option<Stamp> },
}

/// A look that began. It counts only as long as the base stays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ticket(u64);

/// A version that may be half written.
#[derive(Clone, Copy, Debug)]
struct Doubt {
    /// `None` when the file was not there.
    version: Option<Stamp>,
    since: Millis,
    /// When the first one of these versions was seen. The time without a file does not count.
    first: Millis,
}

#[derive(Debug, Default)]
pub struct FileState {
    shown: Shown,
    /// The version that a conflict was shown for.
    shown_for: Option<Stamp>,
    /// The bytes of the file when it was in step. `None` when there was no file.
    base_size: Option<u64>,
    doubt: Option<Doubt>,
    /// How many looks in a row the buffer changed under.
    missed: u32,
    base: u64,
    looking: bool,
    asked_again: bool,
}

/// How long a version that may be half written has to stay before it counts. The user waits for it at most 1 s.
pub const DOUBT: Millis = 600;
/// A file that is written again and again without such a pause is shown as it is after this, if it can be read.
const MAX_DOUBT: Millis = 900;
/// Like [`DOUBT`] for a file that was seen half written and now is as long as before.
const DOUBT_AFTER: Millis = 100;
const LOOK_EVERY: Millis = 50;
/// A file that was being written is read again after this.
const SOON: Millis = 20;
/// No event comes when the system can read files again.
const LATER: Millis = 500;
const MAX_MISSED: u32 = 5;

impl FileState {
    /// The buffer and the file are in step now, with a file of `size` bytes or none.
    pub fn new(size: Option<u64>) -> Self {
        let mut state = Self::default();
        state.moved(size);
        state
    }

    /// The base moved: the file was read or written by the editor, or a change of it is in the buffer.
    pub fn moved(&mut self, size: Option<u64>) {
        self.base += 1;
        self.base_size = size;
        self.shown = Shown::Nothing;
        self.shown_for = None;
        self.doubt = None;
        self.missed = 0;
    }

    pub fn shown(&self) -> Shown {
        self.shown
    }

    pub fn is_looking(&self) -> bool {
        self.looking
    }

    /// Whether a version that may be half written is watched.
    pub fn is_in_doubt(&self) -> bool {
        self.doubt.is_some()
    }

    /// Something happened to the file. Whether to look now: if not, a look runs, and another one comes after it.
    pub fn touched(&mut self) -> bool {
        self.asked_again |= self.looking;
        !self.looking
    }

    pub fn begin(&mut self) -> Ticket {
        self.looking = true;
        self.asked_again = false;
        Ticket(self.base)
    }

    /// A look ended. Whether to look once more after its step is done.
    pub fn end(&mut self) -> bool {
        self.looking = false;
        core::mem::take(&mut self.asked_again)
    }

    /// What to do about what a look found.
    pub fn looked(&mut self, ticket: Ticket, found: Found, buffer: BufferNow, now: Millis) -> Step {
        if ticket.0 != self.base {
            return Step::LookIn(0);
        }
        match found {
            Found::Unreadable => Step::Nothing,
            Found::Unstable => Step::LookIn(SOON),
            Found::Failed => Step::LookIn(LATER),
            Found::Missing => self.missing(now),
            Found::Cut(stamp) => match self.wait(Some(stamp), DOUBT, now) {
                Some(step) => step,
                // It really has such bytes. They are read like those of any encoding.
                None => self.other(stamp, true, buffer),
            },
            Found::OtherFormat(stamp) => match self.wait(Some(stamp), DOUBT, now) {
                Some(step) => step,
                None => self.other(stamp, true, buffer),
            },
            Found::Whole(stamp) => match self.wait_if_shorter(stamp, now) {
                Some(step) => step,
                None => self.other(stamp, false, buffer),
            },
            Found::Reader(stamp) => match self.wait_if_shorter(stamp, now) {
                Some(step) => step,
                None => Step::Read(stamp),
            },
            Found::Text(stamp, relation) => self.text(stamp, relation, buffer, now),
        }
    }

    fn missing(&mut self, now: Millis) -> Step {
        if self.base_size.is_none() || self.shown == Shown::Gone {
            self.doubt = None;
            return Step::Nothing;
        }
        if let Some(step) = self.wait(None, DOUBT, now) {
            return step;
        }
        self.doubt = None;
        self.shown = Shown::Gone;
        self.shown_for = None;
        Step::Show { stamp: None }
    }

    fn text(&mut self, stamp: Stamp, relation: Relation, buffer: BufferNow, now: Millis) -> Step {
        if relation.file_is_base {
            (self.doubt, self.missed) = (None, 0);
            self.shown = Shown::Nothing;
            self.shown_for = None;
            return Step::TakeStamp(stamp);
        }
        if relation.file_is_buffer && buffer.is_as_compared {
            return Step::Agree(stamp);
        }
        if let Some(step) = self.wait_if_shorter(stamp, now) {
            return step;
        }
        if !buffer.is_as_compared && (!buffer.is_modified || self.missed < MAX_MISSED) {
            self.missed += 1;
            return Step::LookIn(if buffer.is_modified { LOOK_EVERY } else { 0 });
        }
        self.missed = 0;
        if buffer.is_modified || !relation.buffer_is_base {
            return self.conflict(stamp);
        }
        self.doubt = None;
        Step::Apply(stamp)
    }

    /// The text of the file is not known, only that the whole file is to be read again.
    fn other(&mut self, stamp: Stamp, detect: bool, buffer: BufferNow) -> Step {
        if buffer.is_modified {
            return self.conflict(stamp);
        }
        self.doubt = None;
        Step::Reload { stamp, detect }
    }

    fn conflict(&mut self, stamp: Stamp) -> Step {
        self.doubt = None;
        if self.shown == Shown::Conflict && self.shown_for == Some(stamp) {
            return Step::Nothing;
        }
        self.shown = Shown::Conflict;
        self.shown_for = Some(stamp);
        Step::Show { stamp: Some(stamp) }
    }

    /// A file that is shorter than before can be one that is written from the start again.
    fn wait_if_shorter(&mut self, stamp: Stamp, now: Millis) -> Option<Step> {
        if self.is_long_in_doubt(now) {
            None
        } else if self.base_size.is_some_and(|size| stamp.size < size) {
            self.wait(Some(stamp), DOUBT, now)
        } else if self.doubt.is_some() {
            self.wait(Some(stamp), DOUBT_AFTER, now)
        } else {
            None
        }
    }

    /// The step while `version` has not stayed for `long`.
    fn wait(&mut self, version: Option<Stamp>, long: Millis, now: Millis) -> Option<Step> {
        // What was decided about this very version stays decided.
        if version.is_some() && self.shown == Shown::Conflict && self.shown_for == version {
            return None;
        }
        let doubt = match self.doubt {
            Some(doubt) if doubt.version == version => doubt,
            _ => Doubt {
                version,
                since: now,
                first: (self.doubt.filter(|doubt| doubt.version.is_some()))
                    .map_or(now, |doubt| doubt.first),
            },
        };
        self.doubt = Some(doubt);
        let left = (doubt.since + long).saturating_sub(now);
        (left > 0).then(|| Step::LookIn(left.min(LOOK_EVERY)))
    }

    fn is_long_in_doubt(&self, now: Millis) -> bool {
        self.doubt
            .is_some_and(|doubt| now.saturating_sub(doubt.first) >= MAX_DOUBT)
    }
}
