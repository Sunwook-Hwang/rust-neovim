//! Matches that are found before the command that goes through the lines asks for them.
//!
//! A command such as `:substitute` or `/` asks [`Ahead::find`] instead of
//! [`MultiMatch::find`], line after line. Once it has done so for a while, all CPUs match the lines that
//! it will come to, in a [`BufferSnapshot`]. What they find is kept and given out when it is asked for. The
//! command stays as it is: it alone changes the buffer, moves the cursor and gives messages, in its order.
//!
//! A result is that of the line only as long as all it was made from is the same, see [`Ahead::is_valid`].
//! Whatever has no valid result is matched in the buffer at the moment it is asked for: a pattern that looks
//! at the state of the editor, a line that was changed, one that takes too long, or one with an error.
#![forbid(unsafe_code)]

use crate::{
    os_time::reovim_os_hrtime,
    regex::{
        Found, MultiMatch, Place, Pos, Program,
        held::{self, HeldLines, NoResult, Searcher, SharedProgram},
    },
    storage::{memline::with_stored_line, text_view::BufferSnapshot},
    upcalls_l5_input::reovim_upcall_l5i_os_breakcheck,
    value::mbyte::CharacterKey,
};
use core::{cell::Cell, ops::Range, time::Duration};
use reovim_base::{
    editor_globals::got_int, line_cache::text_generation, mbyte::cluster_len,
    text::has_dropped_tail, unicode::chartab_generation, worker_pool,
};
use std::time::Instant;

/// Which matches of a line a command asks for after the first one.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Follow {
    /// None.
    First,
    /// The next one of `:substitute`: from the end on, and a character further when it is empty and right
    /// behind the last one.
    Substitute,
    /// The next one of `:vimgrep`: from the end on, and a byte further when that is where it was searched from.
    Vimgrep,
    /// The next one of a search: from the character behind the start on, or with `c` in 'cpoptions' from
    /// the end on.
    Search { from_end: bool, backwards: bool },
}

/// How long a command goes through the lines alone. Before that threads would cost more than they save.
const ALONE: Duration = Duration::from_millis(1);

/// The most work at once, so that not much is lost when somebody changes the text.
const MOST_WORK: Duration = Duration::from_millis(200);

/// The clock is read once in this many lines.
const LINES_A_LOOK: u32 = 16;

/// A command that goes further than this in one step does not go through the lines.
const NEAR: i32 = 4;

/// What one piece of the work takes, nearly.
const PIECE: Duration = Duration::from_micros(300);

/// A piece with lines that take much longer than the others ends after this, and what is left of it is
/// divided anew when the command gets there.
const LONG_PIECE: Duration = Duration::from_millis(5);

/// The most lines that are matched at once, which bounds the memory for the results.
const MOST_LINES: usize = 1 << 16;

/// The most results of one piece.
const MOST_STEPS: usize = 1 << 14;

/// After so many lines that were changed a new snapshot is taken.
const MOST_CHANGES: u32 = 64;

/// A result that depends on more lines than this is not compared with the buffer.
const WIDEST: i32 = 8;

/// A search from byte `from` of a line on, and what it gave.
struct Step {
    from: i32,
    /// The lines of the match, 0 for none.
    lines: i32,
    /// [`MultiMatch::col`].
    col: i32,
    /// The groups of the match in [`Piece::groups`]. Those behind them did not take part.
    groups: Range<u32>,
    /// The lines it was made from, as seen from its line.
    reach: (i32, i32),
    /// No search in the same line follows.
    is_last: bool,
}

/// What is known of a line: the number of its first step in the piece, or one of these.
type Known = u32;
/// There is no match in it, and only the line itself was read.
const NO_MATCH: Known = u32::MAX;
/// It has to be matched in the buffer.
const IN_BUFFER: Known = u32::MAX - 1;
/// The piece had no time for it.
const NOT_REACHED: Known = u32::MAX - 2;

/// The results for some lines that follow each other in the direction of the command.
struct Piece {
    lines: Vec<Known>,
    steps: Vec<Step>,
    groups: Vec<(Pos, Pos)>,
    /// How many lines it got to, and how long that took.
    reached: usize,
    time: Duration,
}

/// All that a match depends on besides the pattern and the lines.
#[derive(PartialEq, Eq)]
struct Settings {
    keywords: [u64; 4],
    chartab: u64,
    characters: Option<CharacterKey>,
    maxmem: i64,
}

impl Settings {
    fn now(place: &Place<'_>) -> Self {
        Self {
            keywords: held::keywords(place.buf),
            chartab: chartab_generation(),
            characters: CharacterKey::now(),
            maxmem: reovim_base::option_values::MAXMEMPATTERN.get(),
        }
    }
}

/// The text and the pattern that the results come from.
struct Source {
    snapshot: BufferSnapshot,
    /// [`text_generation`] at the snapshot.
    generation: u64,
    program: SharedProgram,
    ignore_case: i32,
    maxcol: i32,
    settings: Settings,
}

/// The results for the lines from `first` on, in numbers of the snapshot.
struct Batch {
    first: i32,
    count: usize,
    lines_a_piece: usize,
    pieces: Vec<Piece>,
}

/// The command alone on its way through the lines.
#[derive(Default)]
struct Alone {
    since: Option<Instant>,
    lines: u32,
    line: i32,
}

/// `keep_going` said no.
pub struct Stopped;

pub struct Ahead {
    /// Whether there are threads, and the pattern and the text can go to them.
    is_on: bool,
    follow: Follow,
    /// 1 or -1.
    step: i32,
    /// The last line that the command goes to.
    last: i32,
    alone: Alone,
    /// How long the command goes alone the next time.
    patience: Duration,
    source: Option<Source>,
    /// Each one is for lines that the one before it had no time for.
    batches: Vec<Batch>,
    /// How many lines in a row were not what they are in the snapshot.
    changes: u32,
    /// How long the work for one line takes, and for how much of it the time was well spent so far.
    line_time: Duration,
    work: Duration,
}

/// Lends the lines of a snapshot. A match reads the same line several times.
struct SnapshotLines<'a> {
    snapshot: &'a BufferSnapshot,
    recent: Cell<Option<(i32, &'a [u8])>>,
}

impl HeldLines for SnapshotLines<'_> {
    #[inline]
    fn line(&self, number: i32) -> Option<&[u8]> {
        if let Some((recent, line)) = self.recent.get()
            && recent == number
        {
            return Some(line);
        }
        let line = self.snapshot.stored_line(number)?;
        self.recent.set(Some((number, line)));
        Some(line)
    }

    fn count(&self) -> i32 {
        self.snapshot.line_count()
    }
}

impl Follow {
    /// Where the command searches the line from after this match from `from` on, if it does.
    /// `previous_end` is where the match before ended.
    fn next(
        self,
        found: &MultiMatch,
        lines: i32,
        line: &[u8],
        from: i32,
        previous_end: Option<i32>,
    ) -> Option<i32> {
        let (start, end) = (found.start[0], found.end[0]);
        let length = line.len() as i32;
        let behind = |col: i32| {
            let rest = line.get(col.max(0) as usize..).unwrap_or_default();
            col + if rest.is_empty() {
                1
            } else {
                cluster_len(rest) as i32
            }
        };
        if start.line != 0 || end.line != 0 {
            return None;
        }
        match self {
            Self::First => None,
            Self::Substitute if previous_end == Some(from) && from == end.col => {
                (from < length).then(|| behind(from))
            }
            Self::Substitute => Some(end.col),
            Self::Vimgrep => {
                Some(end.col + i32::from(from == end.col)).filter(|&col| col <= length)
            }
            Self::Search {
                from_end,
                backwards,
            } => {
                let col = match (from_end, backwards) {
                    (true, _) if lines > 1 => return None,
                    (true, _) if end.col == start.col => behind(end.col),
                    (true, _) => end.col,
                    (false, false) => behind(found.col),
                    (false, true) => behind(start.col),
                };
                (col < length).then_some(col)
            }
        }
    }
}

impl Source {
    /// `None` when threads can not match this, now or at all.
    fn of(matched: &MultiMatch, place: &Place<'_>) -> Option<Self> {
        let settings = Settings::now(place);
        // Lines with bytes behind their end, and the case of the C library, are for the thread of the
        // editor.
        if has_dropped_tail() || settings.characters.is_none() {
            return None;
        }
        let program = matched.prog.as_ref()?.share()?;
        let snapshot = BufferSnapshot::of(place.buf)?;
        Some(Self {
            snapshot,
            generation: text_generation(),
            program,
            ignore_case: matched.ic,
            maxcol: matched.maxcol,
            settings,
        })
    }

    /// The number that line `line` of the buffer has in the snapshot, unless the pattern asks for
    /// numbers and they are others now. What the command changed is above the line it is at, so the
    /// lines are counted from the end.
    fn number_of(&self, line: i32, place: &Place<'_>) -> Option<i32> {
        let more = self.snapshot.line_count() - place.buf.line_count();
        (more == 0 || !self.program.depends_on_line_numbers()).then_some(line + more)
    }

    fn is_pattern(&self, matched: &MultiMatch, program: &Program, place: &Place<'_>) -> bool {
        self.program.is_that_of(program)
            && self.ignore_case == matched.ic
            && self.maxcol == matched.maxcol
            && self.settings == Settings::now(place)
    }

    /// Whether the lines `reach` around `line` are in the buffer what they are in the snapshot.
    fn is_text(&self, line: i32, number: i32, reach: (i32, i32), place: &Place<'_>) -> bool {
        if self.generation == text_generation() {
            return true;
        }
        reach.1 - reach.0 < WIDEST
            && (reach.0..=reach.1).all(|at| {
                let held = self.snapshot.stored_line(number + at);
                let line = line + at;
                line >= 1
                    && line <= place.buf.line_count()
                    && with_stored_line(place.buf, line, |line| held == Some(line))
            })
    }

    /// Matches `count` lines from `first` on, in any thread.
    fn match_lines(&self, first: i32, count: usize, step: i32, follow: Follow) -> Piece {
        let lines = SnapshotLines {
            snapshot: &self.snapshot,
            recent: Cell::new(None),
        };
        let searcher = Searcher::new(&self.program, &lines, self.settings.keywords);
        let mut found = MultiMatch::new(None, self.ignore_case);
        found.maxcol = self.maxcol;
        let mut piece = Piece {
            lines: Vec::with_capacity(count),
            steps: Vec::new(),
            groups: Vec::new(),
            reached: count,
            time: Duration::ZERO,
        };
        let began = Instant::now();
        for index in 0..count {
            let line = first + step * index as i32;
            let known = piece.match_line(&searcher, &lines, &mut found, line, follow);
            piece.lines.push(known);
            let is_long =
                (searcher.next_line() || index % 16 == 15) && began.elapsed() > LONG_PIECE;
            if is_long || piece.steps.len() >= MOST_STEPS {
                piece.reached = index + 1;
                break;
            }
        }
        piece.lines.resize(count, NOT_REACHED);
        piece.time = began.elapsed();
        piece
    }
}

impl Piece {
    /// What is known of `line` now.
    fn match_line(
        &mut self,
        searcher: &Searcher<'_>,
        lines: &SnapshotLines<'_>,
        found: &mut MultiMatch,
        line: i32,
        follow: Follow,
    ) -> Known {
        let first_step = self.steps.len();
        let mut from = 0;
        let mut previous_end = None;
        loop {
            let touched = match searcher.find(found, line, from) {
                Ok(touched) => touched,
                Err(NoResult::ForEditor | NoResult::TooLong) if self.steps.len() == first_step => {
                    return IN_BUFFER;
                }
                Err(_) => break,
            };
            let reach = searcher.reach();
            let reach = (reach.0 - line, reach.1 - line);
            if touched == 0 && from == 0 && reach == (0, 0) {
                return NO_MATCH;
            }
            let first_group = self.groups.len() as u32;
            let mut next = None;
            if touched != 0 {
                let is_set =
                    |i: &usize| found.start[*i] != Pos::UNSET || found.end[*i] != Pos::UNSET;
                let count = (0..10).rev().find(is_set).map_or(0, |last| last + 1);
                self.groups
                    .extend((0..count).map(|i| (found.start[i], found.end[i])));
                let text = lines.line(line).unwrap_or_default();
                next = follow
                    .next(found, touched, text, from, previous_end)
                    .filter(|_| self.steps.len() < MOST_STEPS);
            }
            self.steps.push(Step {
                from,
                lines: touched,
                col: found.col,
                groups: first_group..self.groups.len() as u32,
                reach,
                is_last: false,
            });
            let Some(col) = next else {
                break;
            };
            previous_end = Some(found.end[0].col);
            from = col;
        }
        if let Some(last) = self.steps.last_mut() {
            last.is_last = true;
        }
        first_step as Known
    }
}

impl Batch {
    fn index_of(&self, number: i32, step: i32) -> Option<usize> {
        let index = usize::try_from((number - self.first) * step).ok()?;
        (index < self.count).then_some(index)
    }

    fn known(&self, index: usize) -> Known {
        self.pieces[index / self.lines_a_piece].lines[index % self.lines_a_piece]
    }

    /// How many lines from `index` on its piece did not get to, and what one before them took.
    fn not_reached(&self, index: usize) -> (usize, Duration) {
        let piece = &self.pieces[index / self.lines_a_piece];
        let left = piece.lines.len() - (index % self.lines_a_piece);
        (left, piece.time / piece.reached as u32)
    }

    /// How many lines from `index` on, `most` at most, have no match.
    fn without_match(&self, index: usize, most: usize) -> usize {
        (index..self.count)
            .take(most)
            .take_while(|&index| self.known(index) == NO_MATCH)
            .count()
    }
}

/// What [`Ahead::look_up`] tells of a line.
#[derive(Clone, Copy)]
enum Answer {
    /// Its place in the batch.
    NoMatch(usize),
    /// Its place in the batch, its first step and its number in the snapshot.
    Steps(usize, Known, i32),
    InBuffer,
    /// The results end before the line, or are none.
    Unknown,
    /// The piece of the line had no time for it. Its place in the batch.
    NotReached(usize),
    /// The text of the line is another one now.
    Changed,
    /// The pattern or an option is.
    Stale,
}

impl Ahead {
    /// For a command that goes from line to line up to `last`, forwards when `step` is 1 and backwards
    /// when it is -1.
    pub fn new(last: i32, step: i32, follow: Follow) -> Self {
        Self {
            is_on: worker_pool::pool().map_threads() > 1,
            follow,
            step,
            last,
            alone: Alone::default(),
            patience: ALONE,
            source: None,
            batches: Vec::new(),
            changes: 0,
            line_time: Duration::ZERO,
            work: Duration::ZERO,
        }
    }

    /// For one that does not go through the lines.
    pub fn off() -> Self {
        Self {
            is_on: false,
            ..Self::new(0, 1, Follow::First)
        }
    }

    /// Whether something is known already, or it is time to look ahead: the command is at the start of
    /// `line` now. All that a command does for each line while it is alone.
    #[inline]
    pub fn is_ready(&mut self, line: i32) -> bool {
        self.is_on && (!self.batches.is_empty() || self.is_time(line))
    }

    /// The last line has another number now.
    #[inline]
    pub fn moved_last(&mut self, last: i32) {
        self.last = last;
    }

    /// [`MultiMatch::find`], with a result that was found before if there is one.
    #[inline]
    pub fn find(
        &mut self,
        matched: &mut MultiMatch,
        place: Place<'_>,
        deadline: Option<u64>,
    ) -> Found {
        let is_ready = if place.col == 0 {
            self.is_ready(place.line)
        } else {
            !self.batches.is_empty()
        };
        if is_ready && let Some(lines) = self.find_ahead(matched, &place, deadline) {
            return Found {
                lines,
                timed_out: false,
            };
        }
        matched.find(place, deadline)
    }

    /// The first line from `place` on, up to the last one, that is not known to have no match: `last`
    /// and a step when none is left. A search goes there at once, when [`Self::is_ready`].
    pub fn first_candidate(
        &mut self,
        matched: &MultiMatch,
        place: Place<'_>,
        mut keep_going: impl FnMut() -> bool,
    ) -> Result<i32, Stopped> {
        let mut line = place.line;
        while self.is_on && (self.last - line) * self.step >= 0 {
            let at = Place { line, ..place };
            match self.answer(matched, &at, &mut keep_going) {
                Ok(Answer::NoMatch(index)) => {
                    // Nothing happens on the way, so those behind it are as valid when the text is.
                    let is_same = |source: &Source| source.generation == text_generation();
                    let wanted = (self.last - line) * self.step;
                    let lines = match self.batches.last() {
                        Some(batch) if self.source.as_ref().is_some_and(is_same) => {
                            batch.without_match(index, wanted as usize + 1) as i32
                        }
                        _ => 1,
                    };
                    line += self.step * lines;
                    self.alone.line = line;
                    held::note_first_line(line - self.step);
                }
                Ok(_) => break,
                Err(Stopped) => return Err(Stopped),
            }
        }
        Ok(line)
    }

    fn find_ahead(
        &mut self,
        matched: &mut MultiMatch,
        place: &Place<'_>,
        deadline: Option<u64>,
    ) -> Option<i32> {
        let keep_going = &mut || !has_passed(deadline);
        let answer = if place.col == 0 {
            self.answer(matched, place, keep_going).ok()?
        } else {
            self.look_up(matched, place)
        };
        let (piece, step) = match answer {
            Answer::NoMatch(_) => {
                held::note_first_line(place.line);
                return Some(0);
            }
            Answer::Steps(index, first, number) => {
                let batch = self.batches.last()?;
                let piece = &batch.pieces[index / batch.lines_a_piece];
                let steps = &piece.steps[first as usize..];
                let last = steps.iter().position(|step| step.is_last)?;
                let step = steps[..=last].iter().find(|step| step.from == place.col)?;
                let source = self.source.as_ref()?;
                if !source.is_text(place.line, number, step.reach, place) {
                    self.see_change();
                    return None;
                }
                self.changes = 0;
                (piece, step)
            }
            _ => return None,
        };
        held::note_first_line(place.line);
        if step.lines != 0 {
            matched.start = [Pos::UNSET; 10];
            matched.end = [Pos::UNSET; 10];
            let groups = &piece.groups[step.groups.start as usize..step.groups.end as usize];
            for (i, &(start, end)) in groups.iter().enumerate() {
                (matched.start[i], matched.end[i]) = (start, end);
            }
            matched.col = step.col;
        }
        Some(step.lines)
    }

    /// What is known of the line of `place`, where the command has come to. Finds more when nothing is.
    fn answer(
        &mut self,
        matched: &MultiMatch,
        place: &Place<'_>,
        keep_going: &mut dyn FnMut() -> bool,
    ) -> Result<Answer, Stopped> {
        if self.batches.is_empty() {
            self.find_more(matched, place, usize::MAX, keep_going)?;
            return Ok(self.look_up(matched, place));
        }
        let gone = (place.line - self.alone.line) * self.step;
        self.alone.line = place.line;
        loop {
            match self.look_up(matched, place) {
                Answer::Stale => self.lose_patience(),
                Answer::Changed => self.see_change(),
                Answer::NotReached(index) => {
                    let batch = &self.batches[self.batches.len() - 1];
                    let (lines, line_time) = batch.not_reached(index);
                    self.line_time = line_time;
                    self.find_more(matched, place, lines, keep_going)?;
                }
                Answer::Unknown => {
                    self.batches.pop();
                    if !self.batches.is_empty() {
                        continue;
                    }
                    if (0..=NEAR).contains(&gone) {
                        self.find_more(matched, place, usize::MAX, keep_going)?;
                    } else {
                        self.alone = Alone::default();
                    }
                }
                answer => {
                    if matches!(answer, Answer::NoMatch(_)) {
                        self.changes = 0;
                    }
                    return Ok(answer);
                }
            }
            return Ok(self.look_up(matched, place));
        }
    }

    fn look_up(&self, matched: &MultiMatch, place: &Place<'_>) -> Answer {
        let (Some(source), Some(batch)) = (&self.source, self.batches.last()) else {
            return Answer::Unknown;
        };
        let Some(program) = &matched.prog else {
            return Answer::Unknown;
        };
        if !source.is_pattern(matched, program, place) {
            return Answer::Stale;
        }
        let Some(number) = source.number_of(place.line, place) else {
            return Answer::Changed;
        };
        let Some(index) = batch.index_of(number, self.step) else {
            return Answer::Unknown;
        };
        match batch.known(index) {
            NO_MATCH if source.is_text(place.line, number, (0, 0), place) => Answer::NoMatch(index),
            NO_MATCH => Answer::Changed,
            IN_BUFFER => Answer::InBuffer,
            NOT_REACHED => Answer::NotReached(index),
            first => Answer::Steps(index, first, number),
        }
    }

    /// Whether the command has gone through lines for long enough. It is at `line` now.
    #[inline]
    fn is_time(&mut self, line: i32) -> bool {
        let alone = &mut self.alone;
        let gone = (line - alone.line) * self.step;
        alone.line = line;
        // It goes back for the next match in a line, and passes over some that can not have one.
        if !(0..=NEAR).contains(&gone) {
            *alone = Alone {
                line,
                ..Alone::default()
            };
            return false;
        }
        alone.lines += gone as u32;
        if alone.lines < LINES_A_LOOK {
            return false;
        }
        let lines = core::mem::take(&mut alone.lines);
        let Some(since) = alone.since else {
            alone.since = Some(Instant::now());
            self.work = Duration::ZERO;
            return false;
        };
        let taken = since.elapsed();
        self.line_time = taken.saturating_sub(self.work) / lines;
        self.work = taken;
        taken >= self.patience
    }

    /// The line is not the one of the snapshot. The command itself has changed it, or somebody else did,
    /// and then the others may be wrong as well.
    #[cold]
    fn see_change(&mut self) {
        self.changes += 1;
        if self.changes > MOST_CHANGES {
            self.lose_patience();
        }
    }

    /// What was found is of no use any more. That can go on.
    #[cold]
    fn lose_patience(&mut self) {
        self.source = None;
        self.batches.clear();
        self.changes = 0;
        self.alone = Alone::default();
        self.patience = self.patience.saturating_mul(4);
    }

    /// Matches the lines from that of `place` on in all threads, `most` at most. For a search the work is as much as they
    /// do in half the time it has taken, so that little is lost when it ends at the next line.
    #[cold]
    fn find_more(
        &mut self,
        matched: &MultiMatch,
        place: &Place<'_>,
        most: usize,
        keep_going: &mut dyn FnMut() -> bool,
    ) -> Result<(), Stopped> {
        if self.source.is_none() {
            self.source = Source::of(matched, place);
        }
        let Some(source) = &self.source else {
            self.is_on = false;
            return Ok(());
        };
        let Some(first) = source.number_of(place.line, place) else {
            self.lose_patience();
            return Ok(());
        };
        let pool = worker_pool::pool();
        let threads = pool.map_threads() as u32;
        let line_time = self.line_time.max(Duration::from_nanos(20)).as_nanos();
        let lines_in = |time: Duration| (time.as_nanos() / line_time).max(1) as usize;
        let left = if self.step > 0 {
            source.snapshot.line_count() - first
        } else {
            first - 1
        };
        let wanted = (self.last - place.line) * self.step;
        let left = usize::try_from(left.min(wanted)).map_or(0, |more| more + 1);
        let work = match self.follow {
            Follow::Search { .. } => (self.work.saturating_mul(threads) / 2).min(MOST_WORK),
            // These go to the last line in any case.
            _ => MOST_WORK,
        };
        let count = lines_in(work).min(MOST_LINES).min(most).min(left);
        if count == 0 {
            return Ok(());
        }
        let lines_a_piece = lines_in(PIECE).min(1024).min(count);
        let starts: Vec<usize> = (0..count).step_by(lines_a_piece).collect();
        let began = Instant::now();
        let (step, follow) = (self.step, self.follow);
        let pieces = pool.map(
            &starts,
            || {
                reovim_upcall_l5i_os_breakcheck();
                !got_int() && keep_going()
            },
            |&start| {
                let lines = lines_a_piece.min(count - start);
                source.match_lines(first + step * start as i32, lines, step, follow)
            },
        );
        match pieces {
            Ok(pieces) if !got_int() => {
                self.work += began.elapsed();
                let time: Duration = pieces.iter().map(|piece| piece.time).sum();
                let reached: usize = pieces.iter().map(|piece| piece.reached).sum();
                self.line_time = time / reached as u32;
                self.batches.push(Batch {
                    first,
                    count,
                    lines_a_piece,
                    pieces,
                });
                Ok(())
            }
            Err(worker_pool::Unfinished::Panicked) => {
                self.is_on = false;
                Ok(())
            }
            _ => {
                self.alone = Alone::default();
                Err(Stopped)
            }
        }
    }
}

fn has_passed(deadline: Option<u64>) -> bool {
    deadline.is_some_and(|limit| limit != 0 && reovim_os_hrtime() > limit)
}
