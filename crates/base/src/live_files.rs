//! What the crates below the editor's screens know of the files whose changes go to their buffers at once
//! (`docs/notes/v051-live-files.md`). The work is done in `reovim_ui::live_files`.
//!
//! All of this belongs to the main thread.
#![forbid(unsafe_code)]

use crate::buffer_store::BufferNumber;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

/// What happened to a buffer, for `reovim_ui::live_files::event`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// The buffer has the text of its file, which was just read.
    Read(BufferNumber),
    /// The file has the text of the buffer, all of which was just written.
    Written(BufferNumber),
    /// The buffer is for a file that is not there yet.
    NewFile(BufferNumber),
    /// Its text goes.
    Unloading(BufferNumber),
    /// `:checktime`, or another moment when the editor compares the times of the file.
    Check(BufferNumber),
    Exiting,
}

/// Seconds and nanoseconds of the last change of a file.
pub type FileTime = (i64, i64);

thread_local! {
    static ALLOWED: Cell<bool> = const { Cell::new(false) };
    static BASE_TIMES: RefCell<BTreeMap<i32, FileTime>> = const { RefCell::new(BTreeMap::new()) };
}

/// Says that this editor takes changes from outside at once. One started with `--clean` or `-u NONE` does not: it is
/// like nvim.
pub fn allow() {
    ALLOWED.set(true);
}

pub fn is_allowed() -> bool {
    ALLOWED.get()
}

/// The time of the file that the text of `buffer` comes from. `b_mtime_read` is that one too, but it becomes the time of
/// the file as it is now when the swap file is made, so that `:w` would not see a change from outside.
pub fn base_time(buffer: BufferNumber) -> Option<FileTime> {
    BASE_TIMES.with_borrow(|times| times.get(&i32::from(buffer)).copied())
}

pub fn set_base_time(buffer: BufferNumber, time: Option<FileTime>) {
    BASE_TIMES.with_borrow_mut(|times| match time {
        Some(time) => times.insert(buffer.into(), time),
        None => times.remove(&i32::from(buffer)),
    });
}
