//! The rest of a compiled body, line by line: something looks at each line from here on, such as
//! 'verbose', a profile or a breakpoint.

use super::{OpenTry, block_of, command_of, opens_block};
use crate::value::conditionals::{Conditional, ConditionalStack, flag, pending};
use crate::value::expr_types::{BodyShell, Call};
use crate::value::expression::evaluator::userfunc::{
    FunctionSource, number_value, reovim_user_do_return,
};
use core::ffi::CStr;
use reovim_features::ex_eval::pending::Return;
use std::ffi::CString;

/// Where a compiled body is: behind a statement.
pub(super) struct Behind {
    /// The line of the statement, counted from 1.
    pub line: usize,
    /// What it gave when it is a condition; `None` when that could not be told.
    pub condition: Option<bool>,
    /// It was a `:return`, whose value is in the call.
    pub returning: bool,
    pub tries: Vec<OpenTry>,
}

/// A block that is open behind a line.
#[derive(Debug, PartialEq)]
struct Block {
    /// As from [`block_of`].
    kind: u8,
    /// The index of the line that opens it.
    first: usize,
    /// `:else` was seen.
    in_else: bool,
}

/// The blocks that are open behind the last one of `lines`, whose blocks are well formed, and whether
/// that line has the condition of the innermost one.
fn open_blocks<'a>(lines: impl Iterator<Item = &'a [u8]>) -> (Vec<Block>, bool) {
    let mut open: Vec<Block> = Vec::new();
    let mut is_condition = false;
    for (first, line) in lines.enumerate() {
        let command = command_of(line);
        let len = command
            .iter()
            .take_while(|b| b.is_ascii_alphabetic())
            .count();
        let name = &command[..len];
        let kind = block_of(name);
        is_condition = opens_block(name) && kind != b't' || name.starts_with(b"elsei");
        if opens_block(name) {
            open.push(Block {
                kind,
                first,
                in_else: false,
            });
        } else if kind != 0 && name.starts_with(b"en") {
            open.pop();
        } else if matches!(name, b"else" | b"el")
            && let Some(block) = open.last_mut()
        {
            block.in_else = true;
        }
    }
    (open, is_condition)
}

/// What the command loop would have of an open `:try`.
fn try_level(open: OpenTry) -> Conditional {
    let mut level = Conditional::new(flag::TRY | flag::ACTIVE | flag::TRUE);
    let Some(waiting) = open.pending else {
        return level;
    };
    level.flags |= flag::FINALLY;
    if open.returned.is_some() {
        level.pending = pending::RETURN;
        level.returned = open.returned;
        return level;
    }
    if waiting.errors != 0 {
        level.pending |= pending::ERROR;
    }
    if waiting.interrupted {
        level.pending |= pending::INTERRUPT;
    }
    if waiting.thrown {
        level.pending |= pending::THROW;
        level.flags |= flag::THROWN;
        level.exception = waiting.exception;
    }
    level
}

/// Runs the lines of the function of `call` behind the statement that just ran, up to the end of the
/// function, as if they had been read one by one from the start. `names` are those of the variables in
/// the slots.
#[cold]
#[inline(never)]
pub(super) fn go_on_with_lines(
    call: &Call,
    names: &[Box<[u8]>],
    body: &mut dyn BodyShell,
    behind: Behind,
) {
    for (name, slot) in names.iter().zip(&call.slots) {
        let value = slot.take();
        if value.kind() != super::UNKNOWN
            && let Err(mut value) = call.locals.add_item(name, value, 0)
        {
            value.clear();
        }
    }
    let source = FunctionSource::new(call);
    source.read.set(behind.line);
    let lines: &[Option<CString>] = &source.lines[..behind.line];
    let (blocks, is_condition) = open_blocks(
        lines
            .iter()
            .map(|line| line.as_deref().map_or(&[][..], CStr::to_bytes)),
    );
    let mut stack = ConditionalStack::default();
    let mut tries = behind.tries.into_iter();
    let mut outermost_loop = None;
    for block in &blocks {
        let level = match block.kind {
            b't' => {
                stack.try_level += 1;
                tries
                    .next()
                    .map_or_else(|| Conditional::new(flag::TRY), try_level)
            }
            b'w' => {
                stack.loop_level += 1;
                let outermost = *outermost_loop.get_or_insert(block.first);
                let mut level = Conditional::new(flag::WHILE | flag::ACTIVE | flag::TRUE);
                // Lines that continue another one are not kept.
                level.line = lines[outermost..block.first].iter().flatten().count() as i32;
                level
            }
            _ if block.in_else => Conditional::new(flag::ELSE | flag::ACTIVE),
            _ => Conditional::new(flag::ACTIVE | flag::TRUE),
        };
        stack.push(level);
    }
    if is_condition
        && behind.condition != Some(true)
        && let Some(level) = stack.top_mut()
    {
        let failed = behind.condition.is_none();
        let is_loop = level.is(flag::LOOP);
        level.flags &= !(flag::ACTIVE | flag::TRUE);
        // A failed `:if` skips the other parts too; a loop is at its end when nothing failed.
        if failed != is_loop {
            level.flags |= flag::TRUE;
        }
    }
    if behind.returning {
        call.state.finished.set(false);
        let value = call.result.replace(number_value(0));
        reovim_user_do_return(&mut stack, Return::Command(Some(value)));
    }
    let kept: Vec<(i32, &CStr)> = lines
        .iter()
        .enumerate()
        .skip(outermost_loop.unwrap_or(lines.len()))
        .filter_map(|(at, line)| Some((at as i32 + 1, line.as_deref()?)))
        .collect();
    body.go_on_with_lines(&source, stack, &kept);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(lines: &[&str]) -> (Vec<(u8, usize, bool)>, bool) {
        let (blocks, is_condition) = open_blocks(lines.iter().map(|line| line.as_bytes()));
        let blocks = blocks
            .iter()
            .map(|block| (block.kind, block.first, block.in_else));
        (blocks.collect(), is_condition)
    }

    #[test]
    fn the_blocks_behind_a_line_are_those_that_it_stands_in() {
        assert_eq!(open(&["let a = 1", "", "\" if"]), (vec![], false));
        assert_eq!(
            open(&["if a", "endif", " : while 1"]),
            (vec![(b'w', 2, false)], true)
        );
        assert_eq!(
            open(&["try", "if a", "elseif b"]),
            (vec![(b't', 0, false), (b'i', 1, false)], true)
        );
        assert_eq!(
            open(&["if a", "else", "try", "finally", "call F()"]),
            (vec![(b'i', 0, true), (b't', 2, false)], false)
        );
    }
}
