//! `:substitute` with a compiled pattern: every match, line by line, with the replacement built in
//! an owned line that then takes the place of the one in the buffer.
use super::{
    line_editing::{Extent, LineChange, after_change, append_line, delete_line, splice_marks},
    line_pattern::{Deadline, LinePattern},
    ranges::{lines, live_buffer, live_window},
    sub_preview::SubResult,
    substitute_confirm::{Decision, Question},
    substitute_controller::{Changes, evaluated_replacement, is_sub_expr},
    substitution::Flags,
};
use crate::{
    decoration::MarkPos,
    search::ahead::Follow,
    storage::{
        memline::{buf_line_len, replace_current_line, with_buf_line},
        undo::reovim_undo_save_range,
    },
    upcalls_edit::reovim_upcall_l5i_os_line_breakcheck as line_breakcheck,
};
use reovim_base::{
    editor_globals, grapheme, live_state::arabic_shaping, text::stored_text, utf8proc,
};
use reovim_features::ex_eval::reovim_aborting;
use reovim_state::typed_refs::{LiveBuffer, win};
use std::ffi::{CStr, CString};

/// The replacements found for 'inccommand'.
pub(super) struct Preview {
    pub(super) results: Vec<SubResult>,
    pub(super) lines_needed: i32,
    /// Whether the pattern is closed. Until then matches are only shown.
    replaces: bool,
}

impl Preview {
    pub(super) fn new(replaces: bool) -> Self {
        Self {
            results: Vec::new(),
            lines_needed: 0,
            replaces,
        }
    }

    fn push(&mut self, result: SubResult) {
        let shares_line = self
            .results
            .last()
            .is_some_and(|last| last.end.row == result.start.row);
        self.lines_needed += result.end.row - result.start.row + i32::from(!shares_line);
        self.results.push(result);
    }

    /// Whether the preview has room for matches from `line` on.
    fn has_room(&self, line: i32) -> bool {
        i64::from(self.lines_needed) <= reovim_base::option_values::CMDWINHEIGHT.get()
            || line <= live_window().read(win::BOTLINE)
    }
}

/// One `:substitute` over the current buffer.
pub(super) struct Matches<'a> {
    pub(super) pattern: &'a mut LinePattern,
    pub(super) new_text: &'a CStr,
    pub(super) flags: Flags,
    /// The last line to look at. It moves with the lines above it.
    pub(super) last: i32,
    pub(super) deadline: Deadline,
    pub(super) preview: Option<Preview>,
    pub(super) changes: &'a mut Changes,
    pub(super) quit: bool,
}

/// A replacement in a line that is not in the buffer yet, for the extended marks.
struct Splice {
    at: (i32, i32),
    old: Extent,
    new: Extent,
}

/// The line that is being replaced.
#[derive(Default)]
struct LineEdit {
    /// Where the edited line is in the buffer.
    line: i32,
    /// The line `text` comes from: the last one the match before reached into.
    source: i32,
    text: Vec<u8>,
    loaded: bool,
    /// The new line up to byte `copied` of `text`, once `replaced`.
    new_text: Vec<u8>,
    replaced: bool,
    copied: usize,
    /// Lines the match at hand touches.
    touched: i32,
    search_from: i32,
    previous_end: i32,
    /// Lines below that become part of this one.
    joined: i32,
    /// The rest of the text can not match.
    exhausted: bool,
    /// The match before ended in a line that is to be searched as well.
    again: bool,
    counted: bool,
    splices: Vec<Splice>,
}

pub(super) fn cluster_len(text: &[u8]) -> usize {
    reovim_base::mbyte::cluster_len(text)
}

pub(super) fn move_cursor(place: impl FnOnce(&mut reovim_base::Position)) {
    if let Some(mut window) = crate::value::window::host::curwin_live_mut() {
        let mut position = window.read(win::CURSOR);
        place(&mut position);
        window.write(win::CURSOR, position);
    }
}

impl LineEdit {
    /// Starts on `line`, where a match touches `touched` lines. Keeps the allocations.
    fn begin(&mut self, line: i32, touched: i32) {
        self.new_text.clear();
        self.splices.clear();
        *self = Self {
            line,
            source: line,
            text: core::mem::take(&mut self.text),
            new_text: core::mem::take(&mut self.new_text),
            touched,
            previous_end: i32::MAX,
            splices: core::mem::take(&mut self.splices),
            ..Self::default()
        };
    }

    fn load(&mut self, buffer: LiveBuffer<'_>) {
        let text = &mut self.text;
        with_buf_line(buffer, self.source, |line| {
            text.clear();
            text.extend_from_slice(stored_text(line));
        });
        self.loaded = true;
    }

    fn skip_rest(&mut self) {
        self.search_from = self.text.len() as i32;
        self.exhausted = true;
    }

    /// Whether only the end of the text is left to search.
    fn at_end(&self) -> bool {
        self.search_from as usize >= self.text.len()
    }

    /// Removes the backslashes that protect a character from `new_text[at..]` and splits the line
    /// at each CR. Returns the length of the inserted text.
    fn finish_replacement(&mut self, at: usize, mut on_split: impl FnMut(i32)) -> usize {
        // An overlong NUL in the match is a NUL in its copy, and a line ends there.
        if let Some(end) = memchr::memchr(0, &self.new_text[at..]) {
            self.new_text.truncate(at + end);
        }
        let inserted = &self.new_text[at..];
        if memchr::memchr2(b'\\', b'\r', inserted).is_none() {
            return inserted.len();
        }
        let inserted = self.new_text.split_off(at);
        let mut len = inserted.len();
        let mut bytes = inserted.into_iter();
        while let Some(byte) = bytes.next() {
            if byte == b'\\'
                && let Some(protected) = bytes.next()
            {
                len -= 1;
                self.new_text.push(protected);
            } else if byte == b'\r' && reovim_undo_save_range(self.line, 1, 1) == 1 {
                let above = CString::new(core::mem::take(&mut self.new_text)).unwrap_or_default();
                append_line(self.line - 1, &above);
                on_split(self.line);
                self.source += 1;
                self.line += 1;
            } else {
                self.new_text.push(byte);
            }
        }
        len
    }
}

impl Matches<'_> {
    /// Replaces the matches from line `first` on.
    pub(super) fn substitute(&mut self, first: i32) {
        let follow = if self.flags.do_all {
            Follow::Substitute
        } else {
            Follow::First
        };
        self.pattern.look_ahead(self.last, follow);
        let mut edit = LineEdit::default();
        let mut line = first;
        while line <= self.last
            && !self.quit
            && !reovim_aborting()
            && self.preview.as_ref().is_none_or(|p| p.has_room(line))
        {
            self.pattern.moved_last(self.last);
            let touched = self.pattern.matches_at(line, 0, &mut self.deadline);
            if touched != 0 {
                edit.begin(line, touched);
                self.changes.found();
                self.substitute_line(&mut edit);
                line = edit.line;
                if edit.counted {
                    editor_globals::add_sub_nlines(1);
                }
            }
            line_breakcheck();
            if self.deadline.has_passed() {
                self.quit = true;
            }
            line += 1;
        }
    }

    /// Replaces the matches in `line`. The new text has no line break, so no line comes to it.
    pub(super) fn substitute_only(&mut self, line: i32) {
        let last = core::mem::replace(&mut self.last, line);
        self.substitute(line);
        self.last = last;
    }

    fn search(&mut self, edit: &LineEdit) -> i32 {
        self.pattern
            .matches_at(edit.source, edit.search_from, &mut self.deadline)
    }

    /// Replaces the match that was found in the line and those that follow it.
    fn substitute_line(&mut self, edit: &mut LineEdit) {
        loop {
            let mut found = SubResult {
                start: MarkPos { row: 0, col: 0 },
                end: MarkPos { row: 0, col: 0 },
                pre_match: 0,
            };
            let skipped = self.pattern.span().0.line;
            if skipped > 0 {
                found.pre_match = edit.line;
                edit.line += skipped;
                edit.source += skipped;
                edit.touched -= skipped;
                edit.loaded = false;
            }
            found.start.row = edit.source;
            let view = self.pattern.view();
            if edit.line > view.buffer.line_count() {
                return;
            }
            if !edit.loaded {
                edit.load(view.buffer);
            }
            let mut window = view.window.to_mut();
            window.set_cursor(reovim_base::Position {
                line: edit.line,
                ..view.window.cursor()
            });
            edit.again = false;
            self.replace_match(edit, &mut found);

            let last = edit.exhausted
                || editor_globals::got_int()
                || self.quit
                || edit.line > self.last
                || !(self.flags.do_all || edit.again)
                || (edit.at_end() && edit.touched <= 1 && !self.pattern.is_multiline());
            edit.touched = -1;
            let flush = last
                || edit.joined > 0
                || {
                    edit.touched = self.search(edit);
                    edit.touched == 0
                }
                || self.pattern.span().0.line > 0;
            if flush {
                if edit.replaced && !self.flush(edit) {
                    return;
                }
                if edit.touched == -1 && !last {
                    edit.touched = self.search(edit);
                }
            }
            let done = flush && edit.touched <= 0;
            if done && edit.touched == -1 {
                edit.line -= self.pattern.span().0.line;
            }
            if let Some(preview) = &mut self.preview {
                preview.push(found);
            }
            if done {
                return;
            }
            line_breakcheck();
        }
    }

    /// Puts the replacement of one match into the new line, unless the user or the flags say no.
    fn replace_match(&mut self, edit: &mut LineEdit, found: &mut SubResult) {
        let (start, end) = self.pattern.span();
        // FileChangedRO has put a longer line in the buffer: this match is not in the line at hand.
        if start.col as usize > edit.text.len() {
            edit.skip_rest();
            return;
        }
        // An empty match right behind the match before.
        if edit.search_from == edit.previous_end && end.line == 0 && edit.search_from == end.col {
            if edit.at_end() {
                edit.exhausted = true;
            } else {
                edit.search_from += cluster_len(&edit.text[edit.search_from as usize..]) as i32;
            }
            found.start.col = edit.search_from;
            found.end = MarkPos {
                row: edit.source,
                col: edit.search_from,
            };
            return;
        }
        edit.search_from = end.col;
        edit.previous_end = end.col;
        if self.flags.do_count {
            if edit.touched > 1 {
                edit.skip_rest();
                edit.touched = 1;
            }
            editor_globals::add_sub_nsubs(1);
            edit.counted = true;
            if !is_sub_expr(self.new_text.to_bytes()) {
                return;
            }
        }
        if self.flags.do_ask && self.preview.is_none() {
            let question = Question {
                line: edit.line,
                start,
                end,
                so_far: edit
                    .replaced
                    .then(|| [&edit.new_text, &edit.text[edit.copied..]].concat()),
                new_text: self.new_text.to_bytes(),
                flags: self.flags,
            };
            match question.ask() {
                Decision::Yes => {}
                Decision::All => self.flags.do_ask = false,
                Decision::Last => {
                    self.flags.do_all = false;
                    self.last = edit.line;
                }
                Decision::No => {
                    if edit.touched > 1 {
                        edit.skip_rest();
                    }
                    return;
                }
                Decision::Quit => {
                    self.quit = true;
                    return;
                }
            }
        }
        move_cursor(|cursor| cursor.col = start.col);
        let below = lines() - edit.source + 1;
        if edit.touched > below {
            edit.touched = below;
            found.end.row = edit.source + below;
            edit.exhausted = true;
            if below < 0 {
                return;
            }
        }
        if self.preview.as_ref().is_some_and(|p| !p.replaces) {
            found.start.col = start.col;
            if found.end.row == 0 {
                found.end.row = edit.source + edit.touched - 1;
            }
            found.end.col = end.col;
            self.advance(edit);
            edit.line += edit.touched - 1;
            return;
        }

        let kept = edit.new_text.len();
        let before = edit
            .text
            .get(edit.copied..start.col as usize)
            .unwrap_or_default();
        edit.new_text.extend_from_slice(before);
        let at = edit.new_text.len();
        let made = evaluated_replacement(self.flags.do_count, || {
            self.pattern.append_replacement(
                edit.source - start.line,
                self.new_text,
                &mut edit.new_text,
            )
        });
        if !made || reovim_aborting() || self.flags.do_count {
            edit.new_text.truncate(kept);
            return;
        }
        edit.replaced = true;
        edit.joined += edit.touched - 1;
        editor_globals::add_sub_nsubs(1);
        edit.counted = true;
        move_cursor(|cursor| cursor.col = 0);
        edit.copied = end.col as usize;
        let first = edit.line;
        self.advance(edit);
        let old_bytes = (first..first + edit.touched - 1)
            .map(|line| with_buf_line(live_buffer(), line, <[u8]>::len) as isize + 1)
            .sum::<isize>()
            + (end.col - start.col) as isize;
        let asks = self.flags.do_ask;
        let Self { last, changes, .. } = self;
        let new_bytes = edit.finish_replacement(at, |line| {
            after_change(LineChange::Added(line), asks);
            if !asks {
                changes.changed(line);
            }
            *last += 1;
            move_cursor(|cursor| cursor.line += 1);
        });
        let end_col = edit.new_text.len() as i32;
        *found = SubResult {
            start: MarkPos {
                row: found.start.row,
                col: at as i32,
            },
            end: MarkPos {
                row: edit.line,
                col: end_col,
            },
            pre_match: found.pre_match,
        };
        changes.save_cursor_line();
        edit.splices.push(Splice {
            at: (first - 1, at as i32),
            old: Extent {
                lines: end.line - start.line,
                columns: end.col - if end.line == start.line { start.col } else { 0 },
                bytes: old_bytes,
            },
            new: Extent {
                lines: edit.line - first,
                columns: end_col - if edit.line == first { at as i32 } else { 0 },
                bytes: new_bytes as isize,
            },
        });
    }

    /// Goes on with the line in which the match ends.
    fn advance(&mut self, edit: &mut LineEdit) {
        if edit.touched > 1 {
            edit.source += edit.touched - 1;
            edit.load(self.pattern.view().buffer);
            if edit.source <= self.last {
                edit.again = true;
            } else {
                self.flags.do_all = false;
            }
        }
        if edit.exhausted {
            edit.text.clear();
            edit.copied = 0;
        }
    }

    /// Puts the new line into the buffer in place of the lines it was made from. `false` when undo
    /// can not save them.
    fn flush(&mut self, edit: &mut LineEdit) -> bool {
        let rest = edit.text.get(edit.copied..).unwrap_or_default();
        edit.new_text.extend_from_slice(rest);
        // Counted from the end, the columns hold for the new line as well.
        let old_len = edit.text.len() as i32;
        let new_len = edit.new_text.len() as i32;
        edit.search_from = new_len - (old_len - edit.search_from);
        edit.previous_end = new_len - (old_len - edit.previous_end);
        if reovim_undo_save_range(edit.line, 1, 0) != 1 {
            return false;
        }
        replace_current_line(edit.line, &edit.new_text);
        for splice in edit.splices.drain(..) {
            splice_marks(splice.at, splice.old, splice.new);
        }
        if edit.joined > 0 {
            let below = edit.line + 1;
            if reovim_undo_save_range(below, edit.joined, 2) != 1 {
                return false;
            }
            for _ in 0..edit.joined {
                delete_line(below);
            }
            after_change(LineChange::Removed(below, edit.joined), self.flags.do_ask);
            self.last -= edit.joined;
            edit.joined = 0;
        }
        if self.flags.do_ask {
            after_change(LineChange::Text(edit.line), true);
        } else {
            self.changes.changed(edit.line);
        }
        edit.source = edit.line;
        core::mem::swap(&mut edit.text, &mut edit.new_text);
        edit.new_text.clear();
        edit.replaced = false;
        edit.copied = 0;
        true
    }
}
