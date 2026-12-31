//! Puts the changes of a file into the lines of its buffer.
#![forbid(unsafe_code)]

use crate::storage::live::{
    diff::{Change, common_ends},
    text::Text,
};
use crate::{api::buffer, script::api_own::OwnedError, storage::undo::outside};
use reovim_base::{
    buffer_store::BufferNumber,
    typed_refs::{LiveBuffer, LiveBufferMut, buf},
};

/// Longer runs of changed lines are put as a whole: each part costs a call of all who listen.
const MAX_ALONE: usize = 200;

/// The buffer does not have the text that it should have. The whole file has to be read.
pub(super) struct Failed;

/// Makes the lines of `number` those of `new`, from the last change to the first. With `join` the changes belong to the
/// newest undo step.
pub(super) fn put(
    number: BufferNumber,
    new: &Text,
    changes: &[Change],
    join: bool,
) -> Result<(), Failed> {
    // No line and one empty line look the same, and are other files.
    let is_empty = number.get().ok_or(Failed)?.has_no_lines();
    if changes.is_empty() && is_empty == new.facts().is_empty {
        return Ok(());
    }
    outside::begin(&mut number.get_mut().ok_or(Failed)?, join);
    let is_put = put_all(number, new, changes);
    outside::end(&mut number.get_mut().ok_or(Failed)?);
    is_put.ok_or(Failed)
}

fn put_all(number: BufferNumber, new: &Text, changes: &[Change]) -> Option<()> {
    // Without a line the buffer would get an empty one, which no change knows of.
    let count = usize::try_from(number.get()?.line_count()).ok()?;
    if new.facts().is_empty
        || changes.is_empty()
        || changes.iter().any(|change| change.old.len() == count)
    {
        return put_everything(number, new, count);
    }
    for change in changes.iter().rev() {
        if change.old.len() == change.new.len() && change.old.len() <= MAX_ALONE {
            for (old, new_line) in change.old.clone().zip(change.new.clone()).rev() {
                put_line(number, old, new.line(new_line))?;
            }
        } else {
            let texts: Vec<&[u8]> = change.new.clone().map(|at| new.line(at)).collect();
            put_lines(number, change.old.clone(), &texts)?;
        }
    }
    Some(())
}

fn put_everything(number: BufferNumber, new: &Text, count: usize) -> Option<()> {
    let texts: Vec<&[u8]> = if new.facts().is_empty {
        Vec::new()
    } else {
        new.lines().collect()
    };
    put_lines(number, 0..count, &texts)
}

fn put_lines(number: BufferNumber, old: core::ops::Range<usize>, texts: &[&[u8]]) -> Option<()> {
    let (start, end) = (i32::try_from(old.start).ok()?, i32::try_from(old.end).ok()?);
    save(&mut number.get_mut()?, start, end + 1)?;
    let mut error = OwnedError::default();
    let (start, end) = (i64::from(start) + 1, i64::from(end) + 1);
    let is_put = buffer::put_lines(number.get()?, start, end, texts, error.slot());
    is_put.then_some(())
}

/// Changes only the bytes that differ, so that marks behind and before them stay.
fn put_line(number: BufferNumber, at: usize, text: &[u8]) -> Option<()> {
    let line = i32::try_from(at).ok()? + 1;
    let (head, end, tail) = line_ends(number.get()?, line, text);
    save(&mut number.get_mut()?, line - 1, line + 1)?;
    let mut error = OwnedError::default();
    let new = &text[head..text.len() - tail];
    let is_put = buffer::put_in_line(number.get()?, line.into(), head..end, new, error.slot());
    is_put.then_some(())
}

/// The columns of `line` that differ from `text`, and how many bytes are the same behind them.
fn line_ends(buffer: LiveBuffer<'_>, line: i32, text: &[u8]) -> (usize, usize, usize) {
    crate::storage::memline::with_buf_line(buffer, line, |old| {
        let (head, tail) = common_ends(old, text);
        (head, old.len() - tail, tail)
    })
}

fn save(buffer: &mut LiveBufferMut<'_>, top: i32, bottom: i32) -> Option<()> {
    outside::save(buffer, top, bottom).then_some(())
}

/// The facts of a file that are options of its buffer.
pub(super) fn take_facts(buffer: &mut LiveBufferMut<'_>, file: &Text) {
    let facts = file.facts();
    let (ends, bom) = (i32::from(facts.ends_with_newline), i32::from(facts.has_bom));
    buffer.write(buf::EOL, ends);
    buffer.write(buf::START_EOL, ends);
    buffer.write(buf::BOM, bom);
    buffer.write(buf::START_BOM, bom);
    let count = buffer.as_ref().line_count();
    let line = if facts.ends_with_newline { 0 } else { count };
    buffer.write(buf::NOEOL_LINE, line);
}
