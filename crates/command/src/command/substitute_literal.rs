//! `:substitute` of a plain text by a plain text over the lines of the current buffer.
use super::{
    line_editing::{Extent, splice_marks},
    ranges::{live_buffer, live_buffer_mut},
    substitute_matches::Matches,
};
use crate::{
    storage::{
        memline::{replace_current_line, with_buf_line},
        parallel_search::{
            LineHit, ScanOutcome, SimplePatKind, SimplePattern, scan_matching_lines,
        },
        undo::reovim_undo_save_range,
    },
    upcalls_edit::reovim_upcall_l5i_os_line_breakcheck as line_breakcheck,
};
use reovim_base::{
    editor_globals,
    literal_replace::{LiteralReplace, ReplacedLine},
    text::stored_text,
};
use reovim_features::ex_eval::reovim_aborting;

/// Lines without a match in a row after which whole blocks are searched.
const MISSES_BEFORE_SCAN: u32 = 8;
/// Fewer lines than this are not worth a search in blocks.
const MIN_SCAN_LINES: i32 = 1024;
const SCAN_LINES: i32 = 65_536;

/// The lines that may hold a match, in order. It goes line by line while most lines match and
/// searches blocks of lines where they do not.
struct Candidates<'a> {
    pattern: SimplePattern<'a>,
    next: i32,
    last: i32,
    misses: u32,
    /// Whether the lines of this buffer can be searched in blocks.
    scannable: bool,
    hits: std::vec::IntoIter<LineHit>,
    /// Whether few lines of the block that `hits` comes from match.
    sparse: bool,
}

impl<'a> Candidates<'a> {
    fn new(replace: &LiteralReplace<'a>, first: i32, last: i32) -> Self {
        Self {
            pattern: SimplePattern {
                kind: SimplePatKind::Contains,
                needle: replace.old(),
                ignore_case: replace.ignores_case(),
            },
            next: first,
            last,
            misses: 0,
            scannable: true,
            hits: Vec::new().into_iter(),
            sparse: false,
        }
    }

    /// The next line to look at. `None` at the end or when the user interrupts the search.
    fn next(&mut self) -> Option<i32> {
        if let Some(hit) = self.hits.next() {
            return Some(hit.lnum);
        }
        if core::mem::take(&mut self.sparse) {
            self.misses = MISSES_BEFORE_SCAN;
        }
        while self.next <= self.last {
            if !self.scannable
                || self.misses < MISSES_BEFORE_SCAN
                || self.last - self.next < MIN_SCAN_LINES
            {
                self.next += 1;
                return Some(self.next - 1);
            }
            let first = self.next;
            let end = first.saturating_add(SCAN_LINES - 1).min(self.last);
            match scan_matching_lines(&mut live_buffer_mut(), first, end, self.pattern, None) {
                ScanOutcome::Interrupted => return None,
                ScanOutcome::Fallback => self.scannable = false,
                ScanOutcome::Done(hits) => {
                    self.next = end + 1;
                    self.sparse = hits.len() * 4 < (end - first + 1) as usize;
                    self.hits = hits.into_iter();
                    if let Some(hit) = self.hits.next() {
                        self.misses = 0;
                        return Some(hit.lnum);
                    }
                }
            }
        }
        None
    }

    fn found(&mut self, matched: bool) {
        self.misses = if matched { 0 } else { self.misses + 1 };
    }
}

/// Replaces the first match, or all, in the lines from `first` on, as `matches` says. It does the
/// lines that take the engine itself.
pub(super) fn substitute_text(replace: &LiteralReplace<'_>, first: i32, matches: &mut Matches<'_>) {
    let last = matches.last;
    let old = Extent::in_line(replace.old().len());
    let new = Extent::in_line(replace.new_text().len());
    let mut candidates = Candidates::new(replace, first, last);
    let mut out = ReplacedLine::default();
    while !reovim_aborting()
        && let Some(line) = candidates.next()
    {
        let buffer = live_buffer();
        // A listener can leave a shorter buffer current.
        if line > buffer.line_count() {
            break;
        }
        let mut replaced = false;
        let matched = with_buf_line(buffer, line, |text| {
            let text = stored_text(text);
            if replace.needs_engine(text) {
                return None;
            }
            Some(replace.replace(text, &mut out, || {
                // CTRL-C ends the line after the match that is found next, as in nvim.
                if replaced {
                    line_breakcheck();
                }
                replaced = true;
                matches.flags.do_all && !editor_globals::got_int()
            }))
        });
        let Some(matched) = matched else {
            matches.substitute_only(line);
            continue;
        };
        candidates.found(matched);
        if matched {
            matches.changes.matched_in(line);
            // As in nvim, a match counts even when undo refuses to save its line.
            editor_globals::add_sub_nsubs(out.columns.len() as i32);
            editor_globals::add_sub_nlines(1);
            // One entry per line, as in nvim: undo counts b:changedtick per entry.
            if reovim_undo_save_range(line, 1, 0) == 1 {
                replace_current_line(line, &out.text);
                for &column in &out.columns {
                    splice_marks((line - 1, column as i32), old, new);
                }
                matches.changes.changed(line);
            }
        }
        line_breakcheck();
    }
}
