//! Matches that are found before the command that goes through the lines asks for them.
//!
//! A command such as `:substitute` or `/` asks [`Ahead::find`] instead of
//! [`MultiMatch::find`], line after line. At first that is the same, and it stays so while a match costs
//! little ([`WORTH`]). Otherwise the workers match the lines that the command will come to, in a
//! [`BufferSnapshot`]. What they find is kept and given out when it is asked for. The command stays as it is: it
//! alone changes the buffer, moves the cursor and gives messages, in its order.
//!
//! The command never waits for a worker. The lines that nobody has begun it matches itself, in the buffer. When
//! a worker is at its lines it does others meanwhile, and if there is still no result it matches these itself as
//! well. So it is not slower than alone, however busy the machine is.
//!
//! A result is that of the line only as long as all it was made from is the same, see [`Ahead::look_up`].
//! Whatever has no valid result is matched in the buffer at the moment it is asked for: a pattern that looks
//! at the state of the editor, a line that was changed, one that takes too long, or one with an error.
#![forbid(unsafe_code)]

use crate::{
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
    editor_globals::got_int,
    line_cache::text_generation,
    mbyte::cluster_len,
    text::has_dropped_tail,
    unicode::chartab_generation,
    worker_pool::{self, Pieces},
};
use std::{collections::VecDeque, sync::Arc, time::Instant};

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

/// How long a command goes through the lines alone. Before that workers would cost more than they save.
const ALONE: Duration = Duration::from_millis(1);

/// What the match of a line has to cost, in nanoseconds. To look a result up and to see that the line is still
/// the same takes up to 80; a search for plain text takes less.
const WORTH: u32 = 200;

/// When it costs less than this later on, the command goes on alone.
const STILL_WORTH: u32 = WORTH / 4 * 3;

/// No workers for less than this, all lines that are left together.
const ENOUGH: Duration = Duration::from_micros(500);

/// What a command does ahead, or for nothing, is at most this part of the time it has taken.
const SMALL_PART: u32 = 32;

/// How long the snapshot of a line takes, nearly.
const SNAPSHOT_LINE: Duration = Duration::from_nanos(1);

/// The most work at once, so that not much is lost when somebody changes the text.
const MOST_WORK: Duration = Duration::from_millis(200);

/// The cost of the lines is looked at first after so many of them, then each time after so many more: while they
/// all cost little, at first and later on, and otherwise. A text often has the same kind of line again after 2, 5
/// or 10 of them, so these are prime numbers.
const FIRST_LOOK: u32 = 5;
const CHEAP_LINES: u32 = 127;
const MANY_CHEAP_LINES: u32 = 1021;
const SOME_LINES: u32 = 17;

/// [`Ahead::quiet`] when it is switched off.
const ALWAYS: u32 = u32::MAX;

/// Of the timed lines, how far apart two that take long may be to be believed.
const NEAR_LONG_LINES: u32 = 32;

/// A command that goes further than this in one step does not go through the lines.
const NEAR: u32 = 4;

/// What one piece of the work takes, nearly.
const PIECE: Duration = Duration::from_micros(300);
const SMALLEST_PIECE: Duration = Duration::from_micros(20);

/// While a worker is at the lines of the command, it looks for the result this often.
const GLANCE: Duration = Duration::from_micros(2);

/// A piece with lines that take much longer than the others ends after so many times what it should have
/// taken, and what is left of it is divided anew when the command gets there.
const LONG_PIECE: u32 = 16;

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
    pieces: Pieces<Piece>,
    /// The next batch is begun when the command gets here.
    more_from: usize,
    /// The piece that was not ready when the command came, so that it does another one only once.
    awaited: Option<usize>,
}

/// What the lines cost a command that is alone. It times the matches of one line out of many.
#[derive(Default)]
struct Pace {
    /// When the first of these lines began, and when the last one was over.
    since: Option<Instant>,
    until: Option<Instant>,
    /// Whether the line that the command is at is one, and what its matches took.
    is_timed: bool,
    taken: Duration,
    /// The number of the last line that took much longer than those before.
    long_line: Option<u32>,
    /// The number of these lines, and what the match of a line costs in nanoseconds.
    lines: u32,
    cost: u32,
    /// Whether the last one alone cost enough.
    was_dear: bool,
}

/// `keep_going` said no.
pub struct Stopped;

pub struct Ahead {
    /// Whether there are workers, and the pattern and the text can go to them.
    is_on: bool,
    follow: Follow,
    /// 1 or -1.
    step: i32,
    /// The last line that the command goes to.
    last: i32,
    /// For how many lines from this one on the command asks for no result and no clock.
    line: i32,
    quiet: u32,
    /// It has not come to the line from one near to it.
    has_jumped: bool,
    pace: Pace,
    /// How long the command goes alone the next time.
    patience: Duration,
    source: Option<Arc<Source>>,
    /// The block of the snapshot that the last line was in which was compared with the buffer.
    block: Cell<usize>,
    /// The first one has the line of the command. One that is for the rest of a piece goes before the others.
    batches: VecDeque<Batch>,
    /// How many lines in a row were not what they are in the snapshot.
    changes: u32,
    /// When the user was looked at last.
    looked: Option<Instant>,
}

/// Lends the lines of a snapshot. A match reads the same line several times.
struct SnapshotLines<'a> {
    snapshot: &'a BufferSnapshot,
    recent: Cell<Option<(i32, &'a [u8])>>,
    block: Cell<usize>,
}

impl HeldLines for SnapshotLines<'_> {
    #[inline]
    fn line(&self, number: i32) -> Option<&[u8]> {
        if let Some((recent, line)) = self.recent.get()
            && recent == number
        {
            return Some(line);
        }
        let line = self.snapshot.stored_line_near(number, &self.block)?;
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

    /// Whether the lines `reach` around `line` are in the buffer what they are in the snapshot. `block` is
    /// where the last such line was.
    fn is_text(
        &self,
        (line, number): (i32, i32),
        reach: (i32, i32),
        place: &Place<'_>,
        block: &Cell<usize>,
    ) -> bool {
        if self.generation == text_generation() {
            return true;
        }
        reach.1 - reach.0 < WIDEST
            && (reach.0..=reach.1).all(|at| {
                let held = self.snapshot.stored_line_near(number + at, block);
                let line = line + at;
                line >= 1
                    && line <= place.buf.line_count()
                    && with_stored_line(place.buf, line, |line| held == Some(line))
            })
    }

    /// Matches `count` lines from `first` on, in any thread.
    fn match_lines(
        &self,
        first: i32,
        count: usize,
        step: i32,
        follow: Follow,
        longest: Duration,
    ) -> Piece {
        let lines = SnapshotLines {
            snapshot: &self.snapshot,
            recent: Cell::new(None),
            block: Cell::new(0),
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
            let is_long = (searcher.next_line() || index % 16 == 15) && began.elapsed() > longest;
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
    /// What a line of it took, in nanoseconds.
    fn cost(&self) -> u32 {
        let time = self.time / self.reached.max(1) as u32;
        u32::try_from(time.as_nanos()).unwrap_or(u32::MAX)
    }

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

impl Pace {
    /// The timed line is over.
    fn add_line(&mut self) {
        let mut taken = u32::try_from(self.taken.as_nanos()).unwrap_or(u32::MAX);
        self.lines = self.lines.saturating_add(1);
        self.was_dear = taken >= WORTH;
        // The thread can lose its CPU in a line, but hardly in two of them that are near to each other.
        let most = self.cost.saturating_mul(4).saturating_add(400);
        if taken > most {
            let before = self.long_line.replace(self.lines);
            if before.is_none_or(|before| self.lines - before > NEAR_LONG_LINES) {
                taken = most;
            }
        }
        let weight = i64::from(self.lines.min(16));
        let more = (i64::from(taken) - i64::from(self.cost)) / weight;
        self.cost = self.cost.saturating_add_signed(more as i32);
        self.is_timed = false;
        self.taken = Duration::ZERO;
    }

    fn elapsed(&self) -> Duration {
        self.until
            .zip(self.since)
            .map_or(Duration::ZERO, |(until, since)| until - since)
    }

    /// How many lines go by until the next one is timed.
    fn lines_to_next(&self) -> u32 {
        match self.cost {
            _ if self.lines < 4 => FIRST_LOOK,
            0..WORTH if self.was_dear => SOME_LINES,
            0..WORTH if self.lines < 32 => CHEAP_LINES,
            0..WORTH => MANY_CHEAP_LINES,
            WORTH..20_000 => SOME_LINES,
            _ => 1,
        }
    }
}

/// How many lines that cost `cost` nanoseconds each are done in `time`, one at least.
fn lines_in(time: Duration, cost: u32) -> usize {
    (time.as_nanos() / u128::from(cost.max(1))).max(1) as usize
}

impl Batch {
    /// Has the workers begin with the `count` lines from `first` on. `elapsed` is how long a command has taken
    /// that can end at any line.
    fn new(
        source: &Arc<Source>,
        (first, count): (i32, usize),
        cost: u32,
        (step, follow): (i32, Follow),
        elapsed: Option<Duration>,
    ) -> Self {
        let pool = worker_pool::pool();
        let threads = pool.threads() as u32;
        let work = match elapsed {
            // As much as all do in half the time it has taken: little is lost when it ends at the next line.
            Some(elapsed) => (elapsed.saturating_mul(threads) / 2).min(MOST_WORK),
            None => MOST_WORK,
        };
        let count = count.min(lines_in(work, cost)).min(MOST_LINES);
        let all = Duration::from_nanos(count as u64 * u64::from(cost));
        let piece = elapsed
            .map_or(PIECE, |elapsed| (elapsed / SMALL_PART).min(PIECE))
            .min(all / (8 * threads))
            .max(SMALLEST_PIECE);
        let lines_a_piece = lines_in(piece, cost).min(1024).min(count);
        let longest = piece * LONG_PIECE;
        let source = Arc::clone(source);
        let pieces = Pieces::new(pool, count.div_ceil(lines_a_piece), move |piece| {
            let start = piece * lines_a_piece;
            let lines = lines_a_piece.min(count - start);
            let first = first + step * start as i32;
            source.match_lines(first, lines, step, follow, longest)
        });
        Self {
            first,
            count,
            lines_a_piece,
            pieces,
            more_from: count / 2,
            awaited: None,
        }
    }

    fn index_of(&self, number: i32, step: i32) -> Option<usize> {
        let index = usize::try_from((number - self.first) * step).ok()?;
        (index < self.count).then_some(index)
    }

    /// The piece of a line and the place of the line in it.
    #[inline]
    fn place_of(&self, index: usize) -> (usize, usize) {
        // Numbers of 32 bits are divided faster.
        let (index, lines) = (index as u32, self.lines_a_piece as u32);
        ((index / lines) as usize, (index % lines) as usize)
    }

    /// How many lines of its piece there are from a line on.
    fn rest_of_piece(&self, index: usize) -> usize {
        (self.lines_a_piece - self.place_of(index).1).min(self.count - index)
    }

    /// How many lines from `index` on in its piece, `most` at most, have no match.
    fn without_match(&self, index: usize, most: usize) -> usize {
        let (piece, line) = self.place_of(index);
        let lines = self.pieces.get(piece).map_or(&[][..], |piece| &piece.lines);
        let lines = lines[line.min(lines.len())..].iter().take(most);
        lines.take_while(|&&known| known == NO_MATCH).count()
    }

    /// What a line cost in the pieces that are done, in nanoseconds: that of the middle one, because a worker
    /// can lose its CPU in some of them.
    fn cost(&self) -> Option<u32> {
        let done = (0..self.count.div_ceil(self.lines_a_piece)).filter_map(|i| self.pieces.get(i));
        let mut costs: Vec<u32> = done.map(Piece::cost).collect();
        let middle = costs.len() / 2;
        (!costs.is_empty()).then(|| *costs.select_nth_unstable(middle).1)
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
    /// It is not in the batch, or there is none.
    Unknown,
    /// Its piece is not done. Its place in the batch.
    NotDone(usize),
    /// The piece of the line had no time for it. Its place in the batch and its number in the snapshot.
    NotReached(usize, i32),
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
            is_on: worker_pool::pool().threads() > 1,
            follow,
            step,
            last,
            line: 0,
            quiet: 0,
            has_jumped: false,
            pace: Pace::default(),
            patience: ALONE,
            source: None,
            block: Cell::new(0),
            batches: VecDeque::new(),
            changes: 0,
            looked: None,
        }
    }

    /// For one that does not go through the lines.
    pub fn off() -> Self {
        Self {
            is_on: false,
            quiet: ALWAYS,
            ..Self::new(0, 1, Follow::First)
        }
    }

    /// How far `line` is behind the start of the quiet lines. One before them is very far.
    #[inline]
    fn gone(&self, line: i32) -> u32 {
        line.wrapping_sub(self.line).wrapping_mul(self.step) as u32
    }

    /// Whether something is known already, or it is time to look ahead: the command is at the start of
    /// `line` now.
    #[inline]
    pub fn is_ready(&mut self, line: i32) -> bool {
        self.gone(line) >= self.quiet && self.look(line)
    }

    /// The quiet lines are over, or the command has gone elsewhere.
    #[inline(never)]
    fn look(&mut self, line: i32) -> bool {
        if !self.is_on {
            self.quiet = ALWAYS;
            return false;
        }
        let gone = self.gone(line);
        if self.pace.is_timed && gone == 0 {
            return false;
        }
        self.has_jumped = gone > self.quiet.saturating_add(NEAR);
        self.line = line;
        self.quiet = 0;
        if !self.batches.is_empty() {
            return true;
        }
        if self.has_jumped {
            self.pace = Pace::default();
            self.quiet = FIRST_LOOK;
            return false;
        }
        if !self.pace.is_timed {
            self.pace.is_timed = true;
            return false;
        }
        self.pace.add_line();
        if self.pace.lines >= 4 && self.pace.cost >= WORTH && self.pace.elapsed() >= self.patience {
            return true;
        }
        self.quiet = self.pace.lines_to_next();
        false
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
        // All that a command does for each line while it is alone: there are lines that take 30 ns.
        if self.gone(place.line) < self.quiet {
            return matched.find(place, deadline);
        }
        self.find_or_look(matched, place, deadline)
    }

    #[inline(never)]
    fn find_or_look(
        &mut self,
        matched: &mut MultiMatch,
        place: Place<'_>,
        deadline: Option<u64>,
    ) -> Found {
        let is_ready = if place.col == 0 {
            self.look(place.line)
        } else {
            !self.batches.is_empty()
        };
        if is_ready && let Some(lines) = self.find_ahead(matched, &place) {
            return Found {
                lines,
                timed_out: false,
            };
        }
        if self.pace.is_timed {
            return self.find_timed(matched, place, deadline);
        }
        matched.find(place, deadline)
    }

    #[cold]
    fn find_timed(
        &mut self,
        matched: &mut MultiMatch,
        place: Place<'_>,
        deadline: Option<u64>,
    ) -> Found {
        let began = Instant::now();
        let found = matched.find(place, deadline);
        let ended = Instant::now();
        let pace = &mut self.pace;
        pace.since.get_or_insert(began);
        pace.until = Some(ended);
        pace.taken += ended - began;
        found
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
            let Some(Answer::NoMatch(index)) = self.answer(matched, &at) else {
                break;
            };
            // Nothing happens on the way, so those behind it are as valid when the text is.
            let is_same = |source: &Arc<Source>| source.generation == text_generation();
            let wanted = (self.last - line) * self.step;
            let lines = match self.batches.front() {
                Some(batch) if self.source.as_ref().is_some_and(is_same) => {
                    batch.without_match(index, wanted as usize + 1) as i32
                }
                _ => 1,
            };
            line += self.step * lines;
            self.line = line;
            self.has_jumped = false;
            held::note_first_line(line - self.step);
            if self.is_time_for_user() {
                reovim_upcall_l5i_os_breakcheck();
                if got_int() || !keep_going() {
                    self.stop();
                    return Err(Stopped);
                }
            }
        }
        Ok(line)
    }

    /// Whether the user was not looked at for as long as a piece takes.
    fn is_time_for_user(&mut self) -> bool {
        let now = Instant::now();
        let is_time = self.looked.is_none_or(|looked| now - looked >= PIECE);
        if is_time {
            self.looked = Some(now);
        }
        is_time
    }

    fn find_ahead(&mut self, matched: &mut MultiMatch, place: &Place<'_>) -> Option<i32> {
        let answer = if place.col == 0 {
            self.answer(matched, place)?
        } else {
            self.look_up(matched, place)
        };
        let (index, first, number) = match answer {
            Answer::NoMatch(_) => {
                held::note_first_line(place.line);
                return Some(0);
            }
            Answer::Steps(index, first, number) => (index, first, number),
            _ => return None,
        };
        let batch = self.batches.front()?;
        let piece = batch.pieces.get(batch.place_of(index).0)?;
        let steps = &piece.steps[first as usize..];
        let last = steps.iter().position(|step| step.is_last)?;
        let step = steps[..=last].iter().find(|step| step.from == place.col)?;
        let source = self.source.as_ref()?;
        if !source.is_text((place.line, number), step.reach, place, &self.block) {
            self.see_change();
            return None;
        }
        self.changes = 0;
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

    /// What is known of the line of `place`, where the command has come to: a [`Answer::NoMatch`] or
    /// [`Answer::Steps`]. Otherwise the command matches it, and those that are [`Self::quiet`] behind it.
    fn answer(&mut self, matched: &MultiMatch, place: &Place<'_>) -> Option<Answer> {
        loop {
            let answer = self.look_up(matched, place);
            match answer {
                Answer::NoMatch(index) | Answer::Steps(index, ..) => {
                    if matches!(answer, Answer::NoMatch(_)) {
                        self.changes = 0;
                    }
                    self.begin_next(index, place);
                    return Some(answer);
                }
                Answer::NotDone(index) => {
                    self.begin_next(index, place);
                    if !self.is_done_now(index) {
                        return None;
                    }
                }
                Answer::NotReached(index, number) => {
                    if !self.divide_rest(index, number) {
                        return None;
                    }
                }
                Answer::Unknown => {
                    if let Some(batch) = self.batches.pop_front() {
                        self.pace.cost = batch.cost().unwrap_or(self.pace.cost);
                        if let Some(outer) = self.batches.front() {
                            outer.pieces.go_on();
                        }
                    } else if self.has_jumped {
                        self.stop();
                        return None;
                    } else if !self.begin(matched, place) {
                        self.quiet = self.pace.lines_to_next();
                        return None;
                    }
                }
                Answer::InBuffer => return None,
                Answer::Changed => {
                    self.see_change();
                    return None;
                }
                Answer::Stale => {
                    self.lose_patience();
                    return None;
                }
            }
        }
    }

    fn look_up(&self, matched: &MultiMatch, place: &Place<'_>) -> Answer {
        let (Some(source), Some(batch)) = (&self.source, self.batches.front()) else {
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
        let (piece, line) = batch.place_of(index);
        let Some(piece) = batch.pieces.get(piece) else {
            return Answer::NotDone(index);
        };
        let lines = (place.line, number);
        match piece.lines[line] {
            NO_MATCH if source.is_text(lines, (0, 0), place, &self.block) => Answer::NoMatch(index),
            NO_MATCH => Answer::Changed,
            IN_BUFFER => Answer::InBuffer,
            NOT_REACHED => Answer::NotReached(index, number),
            first => Answer::Steps(index, first, number),
        }
    }

    /// The piece of the line that the command is at has no result yet. Whether it has one now: the command does
    /// not wait, but it can do another piece. Otherwise it matches the next lines itself.
    fn is_done_now(&mut self, index: usize) -> bool {
        let Some(batch) = self.batches.front_mut() else {
            return false;
        };
        let (piece, _) = batch.place_of(index);
        let rest = batch.rest_of_piece(index) as u32;
        if batch.pieces.take(piece) {
            self.quiet = rest;
            return false;
        }
        if batch.awaited.replace(piece) != Some(piece) {
            batch.pieces.help();
        }
        if batch.pieces.get(piece).is_some() {
            return true;
        }
        if batch.pieces.has_panicked() {
            // The next batch would do so again.
            self.stop();
            self.is_on = false;
            return false;
        }
        self.quiet = rest.min(lines_in(GLANCE, self.pace.cost) as u32);
        false
    }

    /// A worker gave the piece of the line up, because its lines take much longer than those before. Whether
    /// the rest of it is worth a batch of its own.
    fn divide_rest(&mut self, index: usize, number: i32) -> bool {
        let (Some(source), Some(batch)) = (&self.source, self.batches.front()) else {
            return false;
        };
        let rest = batch.rest_of_piece(index);
        let cost = batch
            .pieces
            .get(batch.place_of(index).0)
            .map_or(0, Piece::cost);
        if Duration::from_nanos(rest as u64 * u64::from(cost)) < ENOUGH {
            self.quiet = rest as u32;
            return false;
        }
        batch.pieces.rest();
        let mut inner = Batch::new(source, (number, rest), cost, (self.step, self.follow), None);
        inner.more_from = usize::MAX;
        self.batches.push_front(inner);
        true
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

    /// The command is alone again.
    fn stop(&mut self) {
        self.source = None;
        self.batches.clear();
        self.changes = 0;
        self.pace = Pace::default();
        self.quiet = FIRST_LOOK;
    }

    /// What was found is of no use any more. That can go on.
    #[cold]
    fn lose_patience(&mut self) {
        self.stop();
        self.patience = self.patience.saturating_mul(4);
    }

    /// How many lines there are from line `number` of the snapshot on.
    fn lines_from(&self, number: i32, place: &Place<'_>) -> usize {
        let count = place.buf.line_count();
        let more = self
            .source
            .as_ref()
            .map_or(0, |source| source.snapshot.line_count() - count);
        let last = self.last.clamp(1, count) + more;
        usize::try_from((last - number) * self.step + 1).unwrap_or(0)
    }

    /// For a search, which can end at any line, how long it has taken.
    fn elapsed(&self) -> Option<Duration> {
        let since = self
            .pace
            .since
            .filter(|_| matches!(self.follow, Follow::Search { .. }))?;
        Some(since.elapsed())
    }

    fn is_enough(&self, lines: usize) -> bool {
        self.pace.cost >= STILL_WORTH
            && Duration::from_nanos(lines as u64 * u64::from(self.pace.cost)) >= ENOUGH
    }

    /// Has the workers begin at the line of `place`. `false` if the command is as fast alone, or the pattern or
    /// the text can not go to them.
    #[cold]
    fn begin(&mut self, matched: &MultiMatch, place: &Place<'_>) -> bool {
        let lines = place.buf.line_count();
        let left = usize::try_from((self.last - place.line) * self.step + 1).unwrap_or(0);
        if self.pace.cost < STILL_WORTH {
            self.lose_patience();
            return false;
        }
        if !self.is_enough(left) {
            return false;
        }
        if self.source.is_none() {
            let price = SNAPSHOT_LINE.saturating_mul(lines as u32);
            if self.pace.elapsed() < price.saturating_mul(SMALL_PART) {
                return false;
            }
            self.source = Source::of(matched, place).map(Arc::new);
        }
        let Some(source) = &self.source else {
            self.is_on = false;
            return false;
        };
        let Some(first) = source.number_of(place.line, place) else {
            self.lose_patience();
            return false;
        };
        let way = (self.step, self.follow);
        let batch = Batch::new(source, (first, left), self.pace.cost, way, self.elapsed());
        self.batches.push_back(batch);
        true
    }

    /// Has the workers begin with the lines behind the batch, when the command has come to line `index` of it,
    /// so that they do not run out of work.
    #[inline]
    fn begin_next(&mut self, index: usize, place: &Place<'_>) {
        if self.batches.len() == 1 && index >= self.batches[0].more_from {
            self.begin_behind(place);
        }
    }

    #[cold]
    fn begin_behind(&mut self, place: &Place<'_>) {
        let batch = &mut self.batches[0];
        batch.more_from = usize::MAX;
        let first = batch.first + self.step * batch.count as i32;
        self.pace.cost = batch.cost().unwrap_or(self.pace.cost);
        let left = self.lines_from(first, place);
        if let Some(source) = &self.source
            && self.is_enough(left)
        {
            let way = (self.step, self.follow);
            let batch = Batch::new(source, (first, left), self.pace.cost, way, self.elapsed());
            self.batches.push_back(batch);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the lines cost after timed ones that took so many nanoseconds.
    fn cost_after(taken: impl IntoIterator<Item = u64>) -> u32 {
        let mut pace = Pace::default();
        for taken in taken {
            pace.is_timed = true;
            pace.taken = Duration::from_nanos(taken);
            pace.add_line();
            assert!(!pace.is_timed && pace.taken.is_zero());
        }
        pace.cost
    }

    #[test]
    fn a_lost_cpu_does_not_make_cheap_lines_look_dear() {
        // The clock of the Mac goes in steps of 42 ns.
        let cheap = (0..40).map(|i| [0, 42, 42][i % 3]);
        assert!(cost_after(cheap.clone()) < WORTH / 2);
        assert!(cost_after(cheap.chain([10_000_000])) < WORTH);
        // One in ten has a match, and now and then the CPU is lost: `:%s` of plain text with 'ignorecase'.
        let text = (0..2000).map(|i| match i {
            _ if i % 40 == 7 => 10_000_000,
            _ if i % 10 == 0 => 250,
            _ => 60,
        });
        assert!(cost_after(text) < STILL_WORTH);
    }

    #[test]
    fn lines_that_cost_little_are_timed_seldom() {
        let pace = |lines, cost, was_dear| Pace {
            lines,
            cost,
            was_dear,
            ..Pace::default()
        };
        assert_eq!(pace(3, 0, false).lines_to_next(), FIRST_LOOK);
        assert_eq!(pace(4, 60, false).lines_to_next(), CHEAP_LINES);
        assert_eq!(pace(40, 60, false).lines_to_next(), MANY_CHEAP_LINES);
        assert_eq!(pace(40, 60, true).lines_to_next(), SOME_LINES);
        assert_eq!(pace(40, WORTH, false).lines_to_next(), SOME_LINES);
        assert_eq!(pace(40, 1_000_000, true).lines_to_next(), 1);
    }

    #[test]
    fn dear_lines_are_known_after_a_few() {
        assert!(cost_after([2_000; 4]) >= WORTH);
        assert!(cost_after([1_000_000; 12]) > 200_000);
        // Most lines are passed over, and the others are dear.
        assert!(cost_after((0..100).map(|i| if i % 10 == 0 { 5_000 } else { 0 })) >= WORTH);
        // One line in three.
        assert!(cost_after((0..60).map(|i| if i % 3 == 0 { 3_000 } else { 40 })) >= WORTH);
        let later = [40; 1000].into_iter().chain([5_000; 16]);
        assert!(cost_after(later) >= WORTH);
    }

    #[test]
    fn what_is_done_for_nothing_is_a_small_part() {
        assert_eq!(lines_in(PIECE, 100), 3000);
        assert_eq!(lines_in(PIECE, 0), 300_000);
        assert_eq!(lines_in(PIECE, u32::MAX), 1);
    }
}
