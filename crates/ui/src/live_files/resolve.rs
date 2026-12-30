//! What the user chose about a conflict. The file is read again for it: it can have changed since it was shown.
#![forbid(unsafe_code)]

use super::{
    ByEditor, agree, applied, apply, move_base, note, read_as_editor, reload, request, show,
    text_of, with_live,
};
use crate::storage::live::{
    diff,
    look::{Found, Look, Stamp},
    state::Shown,
    text::Text,
};
use crate::storage::{change, undo};
use reovim_base::{buffer_store::BufferNumber, live_files, typed_refs::buf};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// The buffer stays as it is, and the next `:w` writes it without a question.
    Mine,
    /// The buffer gets the text of the file. Undo gives the own text back.
    File,
    /// Both changes, and marks where they are in the same lines.
    Merge,
}

const GONE: &str = "The file is not there any more";
const BUSY: &str = "The file is being written, try it again";
const NO_LINES: &str = "It has another encoding or line ending now: no merge";

/// Ends a conflict. The number of places that a merge left to the user.
pub fn resolve(number: BufferNumber, choice: Choice) -> Result<usize, &'static str> {
    if with_live(number, |live| live.state.shown() != Shown::Nothing) != Some(true) {
        return Err("There is no conflict");
    }
    let (file, stamp) = match read(number)? {
        Read::Missing if choice == Choice::Mine => {
            with_live(number, |live| {
                live.state.moved(None);
                live.base = None;
            });
            live_files::set_base_time(number, None);
            keep_modified(number);
            return Ok(0);
        }
        Read::Missing => return Err(GONE),
        Read::NoLines(stamp) => match choice {
            Choice::File => {
                reload(number, stamp, true);
                return Ok(0);
            }
            Choice::Mine => {
                move_base(number, stamp, None);
                with_live(number, |live| live.base = None);
                keep_modified(number);
                return Ok(0);
            }
            Choice::Merge => return Err(NO_LINES),
        },
        Read::Text(file, stamp) => (file, stamp),
    };
    let ends = with_live(number, |live| live.ends_with_newline).ok_or(BUSY)?;
    let mine = number
        .get()
        .and_then(|buffer| text_of(buffer, ends))
        .ok_or("The text cannot be read at the moment")?;
    match choice {
        Choice::Mine => {
            keep_base(number, stamp, file, &mine);
            Ok(0)
        }
        Choice::File => {
            put(number, &mine, &file)?;
            applied(number, stamp, file);
            Ok(0)
        }
        Choice::Merge => {
            let base = with_live(number, |live| live.base.clone())
                .flatten()
                .ok_or("The file is too long to be merged")?;
            let merged = diff::merge(&base, &mine, &file).ok_or("The merge failed")?;
            put(number, &mine, &merged.text)?;
            keep_base(number, stamp, file, &merged.text);
            Ok(merged.conflicts)
        }
    }
}

enum Read {
    Missing,
    Text(Arc<Text>, Stamp),
    /// It has to be read as if it were opened now.
    NoLines(Stamp),
}

fn read(number: BufferNumber) -> Result<Read, &'static str> {
    let buffer = number.get().ok_or(GONE)?;
    let request = request(number, buffer).ok_or(BUSY)?;
    let look = Look::at(&request);
    match (look.found, look.file) {
        (Found::Missing, _) => Ok(Read::Missing),
        (Found::Text(stamp, _), Some(file)) => Ok(Read::Text(file, stamp)),
        (Found::Reader(stamp), _) => match read_as_editor(buffer, stamp) {
            ByEditor::Text(file) => Ok(Read::Text(Arc::new(file), stamp)),
            ByEditor::Changed => Err(BUSY),
            ByEditor::Damaged => Ok(Read::NoLines(stamp)),
        },
        (Found::OtherFormat(stamp) | Found::Whole(stamp) | Found::Cut(stamp), _) => {
            Ok(Read::NoLines(stamp))
        }
        (Found::Unstable | Found::Unreadable | Found::Failed | Found::Text(..), _) => Err(BUSY),
    }
}

/// Puts `new` in the place of `old`, the text of the buffer, as one undo step.
fn put(number: BufferNumber, old: &Text, new: &Text) -> Result<(), &'static str> {
    let is_put = diff::changes(old, new)
        .is_some_and(|changes| apply::put(number, new, &changes, false).is_ok());
    if is_put {
        return Ok(());
    }
    note(
        number,
        "the text of a choice could not be put into the buffer",
    );
    Err("The text could not be changed, see the undo history")
}

/// The buffer has `text`, the user's, and comes from `file` from now on.
fn keep_base(number: BufferNumber, stamp: Stamp, file: Arc<Text>, text: &Text) {
    if text.is_same(&file) {
        agree(number, stamp, Some(file));
    } else {
        move_base(number, stamp, Some(file));
        keep_modified(number);
    }
}

/// The buffer does not have the text of its file, in no state of its undo history.
fn keep_modified(number: BufferNumber) {
    if let Some(mut buffer) = number.get_mut() {
        if buffer.read(buf::CHANGED) == 0 {
            change::reovim_change_internal(buffer.as_ptr());
        }
        undo::reovim_undo_unchanged(&mut buffer);
    }
    show::update(number, Shown::Nothing);
}
