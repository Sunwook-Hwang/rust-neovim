//! Which lines differ between two texts, and how the changes of two sides go together.
#![forbid(unsafe_code)]

use super::text::{Facts, OwnedText, Text};
use crate::linematch::linematch_slices;
use std::ops::Range;

/// The lines `old` of one text are the lines `new` of the other one. Both have the same length, or one is empty.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub old: Range<usize>,
    pub new: Range<usize>,
}

/// Up to this many lines on both sides together, a changed place is looked at line by line, to find which old line
/// became which new one.
const MATCHED_LINES: usize = 80;

/// What makes the lines of `new` out of those of `old`, from the first line to the last. `None` when that could not be
/// found out, which should not happen: the changes are tried out here.
pub fn changes(old: &Text, new: &Text) -> Option<Vec<Change>> {
    let hunks = hunks(old, new)?;
    if !are_right(old, new, &hunks) {
        return None;
    }
    let mut changes = Vec::with_capacity(hunks.len());
    for hunk in hunks {
        pair_lines(old, new, hunk, &mut changes);
    }
    Some(changes)
}

/// The hunks as `xdiff` has them.
fn hunks(old: &Text, new: &Text) -> Option<Vec<Change>> {
    let (old_count, new_count) = (old.count(), new.count());
    let shorter = old_count.min(new_count);
    let before = (0..shorter)
        .take_while(|&at| old.line(at) == new.line(at))
        .count();
    let after = (1..=shorter - before)
        .take_while(|&back| old.line(old_count - back) == new.line(new_count - back))
        .count();
    let middle = Change {
        old: before..old_count - after,
        new: before..new_count - after,
    };
    if middle.old.is_empty() && middle.new.is_empty() {
        return Some(Vec::new());
    }
    if middle.old.is_empty() || middle.new.is_empty() {
        return Some(vec![middle]);
    }
    let params = xdiff::Params {
        flags: xdiff::XDF_INDENT_HEURISTIC,
        anchors: &[],
    };
    let mut hunks = Vec::new();
    let (old_bytes, new_bytes) = (
        joined(old, middle.old.clone()),
        joined(new, middle.new.clone()),
    );
    let index = |line: i32| usize::try_from(line).ok();
    let mut is_sound = true;
    xdiff::diff_hunks(
        &old_bytes,
        &new_bytes,
        &params,
        &xdiff::EmitConfig::default(),
        |old_start, old_len, new_start, new_len| {
            let hunk = (|| {
                let (old, new) = (index(old_start)? + before, index(new_start)? + before);
                Some(Change {
                    old: old..old + index(old_len)?,
                    new: new..new + index(new_len)?,
                })
            })();
            is_sound &= hunk.is_some();
            hunks.extend(hunk);
            0
        },
    )
    .ok()?;
    is_sound.then_some(hunks)
}

/// The lines with a line break behind each. A NUL is a NUL again, as a line can have it.
fn joined(text: &Text, lines: Range<usize>) -> Vec<u8> {
    let mut bytes = Vec::new();
    for at in lines {
        bytes.extend(
            text.line(at)
                .iter()
                .map(|&byte| if byte == b'\n' { 0 } else { byte }),
        );
        bytes.push(b'\n');
    }
    bytes
}

/// Whether `old` with the hunks applied is `new`: all lines outside of them are the same.
fn are_right(old: &Text, new: &Text, hunks: &[Change]) -> bool {
    let (mut old_at, mut new_at) = (0, 0);
    let end = Change {
        old: old.count()..old.count(),
        new: new.count()..new.count(),
    };
    for hunk in hunks.iter().chain([&end]) {
        let Some(same) = hunk.old.start.checked_sub(old_at) else {
            return false;
        };
        if hunk.new.start.checked_sub(new_at) != Some(same)
            || hunk.old.end > old.count()
            || hunk.new.end > new.count()
            || (0..same).any(|i| old.line(old_at + i) != new.line(new_at + i))
        {
            return false;
        }
        (old_at, new_at) = (hunk.old.end, hunk.new.end);
    }
    true
}

/// Splits a hunk into lines that were replaced, added and deleted, so that marks stay on a line that was only edited.
fn pair_lines(old: &Text, new: &Text, hunk: Change, changes: &mut Vec<Change>) {
    let (old_len, new_len) = (hunk.old.len(), hunk.new.len());
    if old_len == new_len || old_len == 0 || new_len == 0 {
        changes.push(hunk);
        return;
    }
    let decisions = if old_len + new_len <= MATCHED_LINES {
        let texts = [joined(old, hunk.old.clone()), joined(new, hunk.new.clone())];
        linematch_slices(
            &[Some(&texts[0]), Some(&texts[1])],
            &[old_len as i32, new_len as i32],
            false,
        )
    } else {
        Vec::new()
    };
    // 1 is a line that only the old text has, 2 one that only the new text has, 3 a pair.
    let count = |bit: i32| decisions.iter().filter(|&&d| d & bit != 0).count();
    let decisions = if (count(1), count(2)) == (old_len, new_len) {
        decisions
    } else {
        let rest = if old_len > new_len { 1 } else { 2 };
        let mut pairs = vec![3; old_len.min(new_len)];
        pairs.resize(old_len.max(new_len), rest);
        pairs
    };
    let (mut old_at, mut new_at) = (hunk.old.start, hunk.new.start);
    for run in decisions.chunk_by(|a, b| a == b) {
        let old_len = if run[0] & 1 != 0 { run.len() } else { 0 };
        let new_len = if run[0] & 2 != 0 { run.len() } else { 0 };
        changes.push(Change {
            old: old_at..old_at + old_len,
            new: new_at..new_at + new_len,
        });
        old_at += old_len;
        new_at += new_len;
    }
}

/// How many bytes two lines have in common at their start and at their end, without cutting a UTF-8 character.
pub fn common_ends(old: &[u8], new: &[u8]) -> (usize, usize) {
    let is_inside = |line: &[u8], at: usize| line.get(at).is_some_and(|byte| byte & 0xc0 == 0x80);
    let mut before = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    while before > 0 && (is_inside(old, before) || is_inside(new, before)) {
        before -= 1;
    }
    let (old_rest, new_rest) = (&old[before..], &new[before..]);
    let mut after = (old_rest.iter().rev())
        .zip(new_rest.iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    while after > 0 && is_inside(old, old.len() - after) {
        after -= 1;
    }
    (before, after)
}

/// Two sets of changes to one text, put together.
pub struct Merged {
    pub text: Text,
    /// The places where both sides changed the same lines in other ways. They have the marks of Git.
    pub conflicts: usize,
}

/// `mine` and `file` with what each changed in `base`. `None` when a diff failed.
pub fn merge(base: &Text, mine: &Text, file: &Text) -> Option<Merged> {
    let sides = [mine, file];
    let hunks = [hunks(base, mine)?, hunks(base, file)?];
    if !(are_right(base, mine, &hunks[0]) && are_right(base, file, &hunks[1])) {
        return None;
    }
    let mut next = [0, 0];
    let mut base_at = 0;
    let mut lines: Vec<&[u8]> = Vec::new();
    let mut conflicts = 0;
    loop {
        let starts =
            [0, 1].map(|side: usize| hunks[side].get(next[side]).map(|hunk| hunk.old.start));
        let Some(start) = starts.into_iter().flatten().min() else {
            break;
        };
        lines.extend((base_at..start).map(|at| base.line(at)));
        // All hunks of both sides that touch each other are one place.
        let first = next;
        let mut end = start;
        loop {
            let grown = [0, 1].into_iter().find(|&side: &usize| {
                hunks[side]
                    .get(next[side])
                    .is_some_and(|hunk| hunk.old.start <= end)
            });
            let Some(side) = grown else {
                break;
            };
            end = end.max(hunks[side][next[side]].old.end);
            next[side] += 1;
        }
        let place = |side: usize| -> Vec<&[u8]> {
            let hunks = &hunks[side][first[side]..next[side]];
            let mut lines = Vec::new();
            let mut at = start;
            for hunk in hunks {
                lines.extend((at..hunk.old.start).map(|at| base.line(at)));
                lines.extend(hunk.new.clone().map(|at| sides[side].line(at)));
                at = hunk.old.end;
            }
            lines.extend((at..end).map(|at| base.line(at)));
            lines
        };
        let [is_mine, is_file] = [0, 1].map(|side: usize| next[side] > first[side]);
        let (mine, file) = (place(0), place(1));
        if !is_file || mine == file {
            lines.extend(mine);
        } else if !is_mine {
            lines.extend(file);
        } else {
            conflicts += 1;
            lines.push(b"<<<<<<< buffer");
            lines.extend(mine);
            lines.push(b"=======");
            lines.extend(file);
            lines.push(b">>>>>>> file");
        }
        base_at = end;
    }
    lines.extend((base_at..base.count()).map(|at| base.line(at)));
    let (was, mine, file) = (base.facts(), mine.facts(), file.facts());
    let either = |was: bool, mine: bool, file: bool| if mine == was { file } else { mine };
    let facts = Facts {
        ends_with_newline: either(
            was.ends_with_newline,
            mine.ends_with_newline,
            file.ends_with_newline,
        ),
        has_bom: either(was.has_bom, mine.has_bom, file.has_bom),
        is_empty: lines.is_empty() || (mine.is_empty && file.is_empty),
    };
    Some(Merged {
        text: Text::Owned(OwnedText::from_lines(lines, facts)),
        conflicts,
    })
}
