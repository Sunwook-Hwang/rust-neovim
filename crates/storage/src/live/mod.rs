//! What a buffer shows of the changes that other programs make to its file.
//!
//! Here is everything about it that needs neither the editor nor a file system: the text of the file as lines
//! ([`text`]), what changed and how two sets of changes go together ([`diff`]), and what to do when ([`state`]). See
//! `docs/notes/v051-live-files.md`.
#![forbid(unsafe_code)]

pub mod diff;
pub mod look;
pub mod state;
pub mod text;
