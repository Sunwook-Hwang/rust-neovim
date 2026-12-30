//! The undo steps of all buffers (nvim's `u_header_T`), their entries and the tree they form.
//!
//! A step has one owner, [`Steps`], and everybody else names it by its [`UndoStepId`]: the fields
//! `b_u_oldhead`, `b_u_newhead` and `b_u_curhead` of the buffer, and the links from step to step. An
//! ID whose step is gone finds nothing, so a tree that lost a step ends there.
//!
//! No borrow of the steps leaves this module but into a closure, and that closure must not come back
//! to the steps: whoever runs editor code copies or takes out first what it needs.
use super::{UndoObject, buf, lines::SavedLines};
use core::mem::ManuallyDrop;
use reovim_base::{
    Mark, Position, VisualArea,
    arena::{SlotArena, UndoStepId, UndoStepTag},
    typed_refs::{LiveBuffer, LiveBufferMut},
};
use std::cell::RefCell;

/// Lines that an undo step puts back (nvim's `u_entry_T`).
#[derive(Debug, Default)]
pub struct Entry {
    /// The line above the changed ones.
    pub top: i32,
    /// The line below them, 0 for the one behind the last line of the buffer.
    pub bottom: i32,
    /// The line count when the entry was saved, for `bottom` to be computed.
    pub line_count: i32,
    pub lines: SavedLines,
}

impl Entry {
    pub(crate) fn size(&self) -> i32 {
        self.lines.len() as i32
    }
}

/// One undo step. The next four are nvim's `uh_next`, `uh_prev`, `uh_alt_next` and `uh_alt_prev`.
#[derive(Default)]
pub struct Header {
    /// The step before this one.
    pub next: Option<UndoStepId>,
    /// The step after this one.
    pub previous: Option<UndoStepId>,
    /// Another step from the same text, made before this one.
    pub alternate: Option<UndoStepId>,
    pub alternate_previous: Option<UndoStepId>,
    pub sequence: i32,
    /// The mark of the last walk that came here.
    pub walk: i32,
    /// In the order in which they were saved: undo and redo begin with the last one.
    pub entries: Vec<Entry>,
    /// The entry whose `bottom` is not known yet (`uh_getbot_entry`).
    pub bottom_entry: Option<usize>,
    pub cursor: Position,
    pub cursor_column: i32,
    pub flags: i32,
    /// `'a` to `'z`, `None` when none of them was ever set.
    pub marks: Option<Box<[Mark; 26]>>,
    pub extmarks: Vec<UndoObject>,
    pub visual: VisualArea,
    pub time: i64,
    pub save_number: i32,
}

impl Header {
    /// Adds an entry, which is the first one that undo looks at. Most steps have one.
    pub(crate) fn push_entry(&mut self, entry: Entry) {
        if self.entries.is_empty() {
            self.entries.reserve_exact(1);
        }
        self.entries.push(entry);
    }
}

/// All undo steps, by ID.
pub struct Steps(SlotArena<UndoStepTag, Box<Header>>);

std::thread_local! {
    // Never dropped: the editor ends without freeing the undo history, as nvim does.
    static STEPS: ManuallyDrop<RefCell<Steps>> =
        const { ManuallyDrop::new(RefCell::new(Steps(SlotArena::new()))) };
}

/// Runs `access` on the steps, to read them.
pub fn with_steps<R>(access: impl FnOnce(&Steps) -> R) -> R {
    STEPS.with(|steps| access(&steps.borrow()))
}

pub(crate) fn with_steps_mut<R>(access: impl FnOnce(&mut Steps) -> R) -> R {
    STEPS.with(|steps| access(&mut steps.borrow_mut()))
}

impl Steps {
    #[inline]
    pub fn get(&self, id: Option<UndoStepId>) -> Option<&Header> {
        self.0.get(id?).map(|header| &**header)
    }

    #[inline]
    pub(crate) fn get_mut(&mut self, id: Option<UndoStepId>) -> Option<&mut Header> {
        self.0.get_mut(id?).map(|header| &mut **header)
    }

    pub(crate) fn insert(&mut self, header: Header) -> UndoStepId {
        self.0.insert(Box::new(header))
    }

    /// Drops a step that no tree holds; false when it is not there.
    pub(crate) fn discard(&mut self, id: UndoStepId) -> bool {
        self.0.discard(id)
    }

    /// The step that undo takes back next in `buf`.
    pub fn to_undo(&self, buf: LiveBuffer<'_>) -> Option<UndoStepId> {
        match buf.read(buf::U_CURHEAD) {
            None => buf.read(buf::U_NEWHEAD),
            current => self.get(current)?.next,
        }
    }

    /// The step after `at` on a walk over the whole tree that marks with `mark` where it was.
    pub(crate) fn walk_on(&self, at: &Header, mark: i32) -> Option<UndoStepId> {
        let unseen = |link| self.get(link).is_some_and(|to| to.walk != mark);
        if unseen(at.previous) {
            at.previous
        } else if unseen(at.alternate) {
            at.alternate
        } else if at.alternate_previous.is_none() {
            at.next
        } else {
            at.alternate_previous
        }
    }

    /// Drops the step `id` of `buf`, which nothing links to any more (`u_freeentries()`).
    fn free_unlinked(&mut self, buf: &mut LiveBufferMut<'_>, id: UndoStepId) {
        for head in [buf::U_CURHEAD, buf::U_NEWHEAD, buf::U_OLDHEAD] {
            if buf.read(head) == Some(id) {
                buf.write(head, None);
            }
        }
        if self.discard(id) {
            let count = buf.read(buf::U_NUMHEAD);
            buf.write(buf::U_NUMHEAD, count - 1);
        }
    }

    /// Takes the first step `id` out of the tree of `buf`, with the steps that are only reached over it
    /// (`u_freeheader()`).
    pub(crate) fn free_step(&mut self, buf: &mut LiveBufferMut<'_>, id: UndoStepId) {
        // Nothing gets to the other steps from the same text any more.
        if let Some(alternate) = self.get(Some(id)).and_then(|header| header.alternate) {
            self.free_branch(buf, alternate);
        }
        let Some(&Header {
            next,
            previous,
            alternate_previous,
            ..
        }) = self.get(Some(id))
        else {
            // The callers go on until the tree has another first step.
            if buf.read(buf::U_OLDHEAD) == Some(id) {
                buf.write(buf::U_OLDHEAD, None);
            }
            return;
        };
        if let Some(header) = self.get_mut(alternate_previous) {
            header.alternate = None;
        }
        // After `:undo!` forgot the first step and kept another one from the same text, the buffer has
        // no first step, and the next one becomes it with that one before it. nvim frees the step here
        // and goes on with it.
        let before = core::iter::successors(next, |&at| self.get(Some(at))?.next)
            .filter(|&at| self.get(Some(at)).is_some())
            .last();
        buf.write(buf::U_OLDHEAD, before.or(previous));
        if let Some(header) = self.get_mut(next) {
            header.previous = previous;
        }
        if buf.read(buf::U_NEWHEAD) == Some(id) {
            buf.write(buf::U_NEWHEAD, next);
        }
        let mut at = previous;
        while let Some(header) = self.get_mut(at) {
            header.next = next;
            at = header.alternate;
        }
        self.free_unlinked(buf, id);
    }

    /// Drops the step `id` of `buf` and all that come after it (`u_freebranch()`).
    pub(crate) fn free_branch(&mut self, buf: &mut LiveBufferMut<'_>, id: UndoStepId) {
        // This is the whole tree when it begins with the oldest step.
        if buf.read(buf::U_OLDHEAD) == Some(id) {
            self.free_tree(buf);
            return;
        }
        let before = self
            .get(Some(id))
            .and_then(|header| header.alternate_previous);
        if let Some(header) = self.get_mut(before) {
            header.alternate = None;
        }
        let mut at = Some(id);
        while let (Some(id), Some(header)) = (at, self.get(at)) {
            at = header.previous;
            if let Some(alternate) = header.alternate {
                self.free_branch(buf, alternate);
            }
            self.free_unlinked(buf, id);
        }
    }

    /// Drops all steps of `buf`.
    pub(crate) fn free_tree(&mut self, buf: &mut LiveBufferMut<'_>) {
        while let Some(oldest) = buf.read(buf::U_OLDHEAD) {
            self.free_step(buf, oldest);
        }
    }

    /// Every state from `id` on counts as changed from the file (`u_unch_branch()`).
    pub(crate) fn mark_changed(&mut self, mut id: Option<UndoStepId>) {
        while let Some(header) = self.get_mut(id) {
            header.flags |= 1;
            id = header.previous;
            if let Some(alternate) = header.alternate {
                self.mark_changed(Some(alternate));
            }
        }
    }
}

/// Runs `access` on a step to change it; `None` when it is not there.
pub(crate) fn with_step_mut<R>(
    id: Option<UndoStepId>,
    access: impl FnOnce(&mut Header) -> R,
) -> Option<R> {
    with_steps_mut(|steps| steps.get_mut(id).map(access))
}

/// The numbers of the steps from the current one back to the oldest one.
pub fn sequences_back(buf: LiveBuffer<'_>) -> Vec<i32> {
    with_steps(|steps| {
        let newest = buf.read(buf::U_CURHEAD).or(buf.read(buf::U_NEWHEAD));
        core::iter::successors(steps.get(newest), |header| steps.get(header.next))
            .map(|header| header.sequence)
            .collect()
    })
}
