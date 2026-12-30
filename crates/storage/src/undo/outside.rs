//! Undo steps for changes that the user did not make: the file of a buffer changed.
//!
//! They ask nobody whether the buffer may be changed ('modifiable', 'readonly'), as the reader of a file does not
//! either, and work on any buffer, not only on the current one.
#![forbid(unsafe_code)]
use super::{save, steps, undo_bottom, undo_level};
use reovim_base::typed_refs::{LiveBufferMut, buf};

/// A step that is joined again and again does not get longer than this.
const MAX_ENTRIES: usize = 1000;

/// Ends the open step of `buf`. With `join` the next lines go to the newest step once more, if it is the current one.
pub fn begin(buf: &mut LiveBufferMut<'_>, join: bool) {
    end(buf);
    let newest = buf.read(buf::U_NEWHEAD);
    let has_room =
        || steps::with_step_mut(newest, |step| step.entries.len() < MAX_ENTRIES).unwrap_or(false);
    if join
        && newest.is_some()
        && buf.read(buf::U_CURHEAD).is_none()
        && undo_level(buf.as_ref()) >= 0
        && has_room()
    {
        buf.write(buf::UNDO_SYNCED, false);
    }
}

/// Saves the lines between `top` and `bottom`. False when that failed: then the text must stay.
pub fn save(buf: &mut LiveBufferMut<'_>, top: i32, bottom: i32) -> bool {
    save::save_lines(buf, top, bottom, 0, false, false) == 1
}

/// What comes next is another step.
pub fn end(buf: &mut LiveBufferMut<'_>) {
    if buf.read(buf::UNDO_SYNCED) {
        return;
    }
    if undo_level(buf.as_ref()) < 0 {
        buf.write(buf::UNDO_SYNCED, true);
    } else {
        undo_bottom(buf);
        buf.write(buf::U_CURHEAD, None);
    }
}
