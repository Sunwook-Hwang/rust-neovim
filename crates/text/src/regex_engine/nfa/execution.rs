//! Ordered NFA thread execution, including recursive and postponed assertions.
use super::*;
use core::cell::RefCell;

#[inline]
fn negative(state: &State) -> bool {
    matches!(
        state.c,
        NFA_START_INVISIBLE_NEG
            | NFA_START_INVISIBLE_NEG_FIRST
            | NFA_START_INVISIBLE_BEFORE_NEG
            | NFA_START_INVISIBLE_BEFORE_NEG_FIRST
    )
}
fn copy_offsets(rex: &Rex<'_>, to: &mut Subs, from: &Subs) {
    copy_sub_off(&mut to.normal, &from.normal);
    if rex.zgroups != 0 {
        copy_sub_off(&mut to.syntax, &from.syntax);
    }
}
/// Gives the captures of a thread to the look-around that starts at it. A group that is open there has
/// no end, so a back-reference in the look-around takes it as unset: nvim keeps these captures apart
/// from those of the threads, in memory that starts out empty.
fn lend_captures(rex: &Rex<'_>, to: &mut Subs, from: &Subs) {
    copy_offsets(rex, to, from);
    if rex.open_ends_matter() {
        for group in &mut to.normal.positions {
            if group.end == Capture::NOT_ENDED {
                group.end = Pos::UNSET;
            }
        }
    }
}
/// Whether the composing characters in `state` and behind it are those of `cluster`, the text of the
/// character `current` with what is combined with it.
fn composing(rex: &Rex<'_>, first: Option<StateRef<'_>>, current: i32, cluster: &[u8]) -> bool {
    let Some(first) = first else {
        return false;
    };
    let mut state = Some(first);
    let mut len = if legacy_composing(first.c) {
        char_bytes(current)
    } else {
        0
    };
    if rex.icombine && len == 0 {
        return first.c == current;
    }
    if len == 0 {
        if current != first.c {
            return false;
        }
        len += char_bytes(current);
        state = first.next();
    }
    let mut chars = [0i32; 6];
    let mut count = 0;
    while len < cluster.len() {
        let c = utf8::decode_with_length_slice(&cluster[len..]).1;
        chars[count] = c;
        count += 1;
        len += char_bytes(c);
        if count == chars.len() {
            break;
        }
    }
    while let Some(st) = state {
        if st.c == NFA_END_COMPOSING {
            break;
        }
        if !chars[..count].contains(&st.c) {
            return false;
        }
        state = st.next();
    }
    true
}
fn ri(c: i32, flag: i16) -> bool {
    class_tab_has(c, flag)
}
/// Whether the class `state` matches: `c` is the character of the step, `at` the one at the input,
/// which is another one once a back-reference in the same step has gone on to a later line.
fn character_class(rex: &Rex<'_>, state: i32, c: i32, at: i32) -> bool {
    let digit = (48..=57).contains(&c);
    match state {
        NFA_IDENT => is_ident(c),
        NFA_SIDENT => !digit && is_ident(c),
        NFA_KWORD => rex.is_keyword(at),
        NFA_SKWORD => !digit && rex.is_keyword(at),
        NFA_FNAME => crate::regex_engine::reovim_regex_is_file(c),
        NFA_SFNAME => !digit && crate::regex_engine::reovim_regex_is_file(c),
        NFA_PRINT => is_print(at),
        NFA_SPRINT => !digit && is_print(at),
        _ => atom_matches(state, c, rex.ic),
    }
}
/// The character at the input with its length. It is `step`, that of the step, unless there is a
/// back-reference that may have gone on to a later line.
#[inline(always)]
fn at_input(rex: &Rex<'_>, line: &[u8], step: (usize, i32)) -> (usize, i32) {
    if rex.backref == 0 || !rex.multi {
        step
    } else {
        utf8::decode_with_length_slice(text_at(line, rex.col))
    }
}
/// Whether an atom like `\d` matches `c`.
#[inline]
fn atom_matches(atom: i32, c: i32, ignore_case: bool) -> bool {
    atom_class(atom).is_some_and(|(class, negated)| {
        let either_case = ignore_case && atom >= NFA_LOWER_IC;
        let class = if either_case { 64 | 128 } else { class };
        c != 0 && class_tab_has(c, class) != negated
    })
}
/// Whether a thread in `state` is certain to end at the ASCII character `at`, 0 at the end of the
/// line. Such a thread changes nothing, so it need not be added. False for `at` below 0, a
/// character that is not known yet.
#[inline(always)]
pub(super) fn ends_at(state: &State, at: i32, ignore_case: bool) -> bool {
    let c = state.c;
    if at < 0 {
        false
    } else if c > 0 {
        c != at && (!ignore_case || (c < 128 && !(c as u8).eq_ignore_ascii_case(&(at as u8))))
    } else if c == NFA_ANY {
        at == 0
    } else {
        (NFA_WHITE..=NFA_NUPPER_IC).contains(&c) && !atom_matches(c, at, ignore_case)
    }
}
/// What [`ends_at`] is told about the character that starts with `byte`.
#[inline(always)]
fn ascii_or_unknown(byte: u8) -> i32 {
    if byte < 128 { i32::from(byte) } else { -1 }
}
/// Whether the user interrupted the match or its time is over.
#[inline(always)]
fn given_up(rex: &mut Rex<'_>) -> bool {
    if reovim_base::editor_globals::got_int() {
        return true;
    }
    if rex.deadline.is_some() {
        rex.time_count += 1;
        if rex.time_count == 20 {
            rex.time_count = 0;
            return did_time_out(rex);
        }
    }
    false
}

/// Larger buffers (roughly 690+ threads at one position) are freed rather than kept.
const SPARE_MAX_BYTES: usize = 512 * 1024;
const MAX_KEPT_THREAD_BUFS: usize = 6;
const MAX_KEPT_IDS_BUFS: usize = 4;

/// Thread-local scratch pool for NFA execution thread lists and recursive lookaround `ids`
/// snapshots.
struct NfaExecScratch {
    threads: Vec<ThreadList>,
    ids: Vec<Vec<i32>>,
    /// Working copies of a thread's captures and postponed look-around: one list of one slot per
    /// nesting level.
    copies: Vec<ThreadList>,
}

impl NfaExecScratch {
    const fn new() -> Self {
        Self {
            threads: Vec::new(),
            ids: Vec::new(),
            copies: Vec::new(),
        }
    }

    #[inline(always)]
    fn take_threads(&mut self) -> ThreadList {
        let mut threads = self.threads.pop().unwrap_or_default();
        threads.clear();
        threads
    }

    #[inline(always)]
    fn keep_threads(&mut self, mut threads: ThreadList) {
        let cap_bytes = threads.capacity() * size_of::<Thread>();
        threads.clear();
        if cap_bytes <= SPARE_MAX_BYTES && self.threads.len() < MAX_KEPT_THREAD_BUFS {
            self.threads.push(threads);
        }
    }

    #[inline(always)]
    fn take_ids(&mut self) -> Vec<i32> {
        let mut ids = self.ids.pop().unwrap_or_default();
        ids.clear();
        ids
    }

    #[inline(always)]
    fn keep_ids(&mut self, mut ids: Vec<i32>) {
        let cap_bytes = ids.capacity() * size_of::<i32>();
        ids.clear();
        if cap_bytes <= SPARE_MAX_BYTES && self.ids.len() < MAX_KEPT_IDS_BUFS {
            self.ids.push(ids);
        }
    }
}

std::thread_local! {
    static NFA_EXEC_SCRATCH: RefCell<NfaExecScratch> = const { RefCell::new(NfaExecScratch::new()) };
}

/// The character that a step looks at, and the thread that it has come to.
#[derive(Clone, Copy)]
struct Step {
    /// 0 at the end of the line.
    current: i32,
    /// Without what is combined with it.
    char_len: usize,
    /// With what is combined with it, unless a state looks at the character alone; 0 at the end of
    /// the line.
    clen: i32,
    idx: i32,
}
/// Where a thread goes on.
#[derive(Clone, Copy)]
struct Follow {
    add: StateId,
    here: bool,
    count: i32,
    off: i32,
}
impl Follow {
    const NOWHERE: Self = Self {
        add: StateId::NONE,
        here: false,
        count: 0,
        off: 0,
    };
}
/// What is known already of the thread that a step has come to.
#[derive(Clone, Copy, Default)]
enum Seen {
    #[default]
    Nothing,
    /// The look at what the user does is done.
    Polled,
    /// The answer to what the state of the thread asked for is there. `m` had this many groups.
    Answered { used: i32 },
    /// The result of the look-around that the thread had put off is there.
    Postponed(Follow),
}
/// Where `run` goes on.
#[derive(Clone, Copy)]
enum Phase {
    /// With the states that the pattern starts with.
    Begin,
    /// Behind a step, `polled` after the look at what the user does.
    Between { polled: bool },
    /// In a step.
    Thread(Step, Seen),
}
/// What `run` can not do while the line is lent to it, because it can read another line, run code
/// of the user or start another execution. The caller does it and runs on.
#[derive(Default)]
enum Need {
    /// Nothing: the execution is over.
    #[default]
    Nothing,
    /// A look at what the user does.
    Poll,
    /// The next line.
    NextLine,
    /// The result of the look-around at this state, which was put off at `from`.
    Around { state: StateId, from: Option<Pos> },
    /// The length of the text at the input that the back-reference at this state matches, or
    /// `OTHER_TEXT`. Its group is not only in this line.
    BackReference(StateId),
    /// Whether the input is where the state wants it to a mark.
    Mark(StateId),
    /// Whether the input is in this block.
    Block(VisualBlock),
}
/// An execution of the pattern from one state on.
struct Frame {
    start: StateId,
    /// The threads at the input and those behind it, which change places in each step.
    lists: [StateList; 2],
    /// Whether the threads at the input are in the second list.
    second: bool,
    /// The captures and the postponed look-around of the thread that is looked at.
    copy: ThreadList,
    /// The marks of the states while a look-around uses them.
    ids: Vec<i32>,
    /// A thread takes the end of the line.
    next_line: bool,
    phase: Phase,
    /// The answer to what `run` needed last.
    answer: i32,
}
impl Frame {
    fn new(rex: &Rex<'_>, prog: &NfaProgram, start: StateId) -> Self {
        let len = prog.states.count() as i32 + 1;
        let ends_matter = rex.open_ends_matter();
        NFA_EXEC_SCRATCH.with(|cell| {
            let mut pool = cell.borrow_mut();
            let mut copy = pool.copies.pop().unwrap_or_default();
            copy.clear();
            copy.start(ends_matter);
            copy.add(StateId::NONE);
            let mut list = |id| {
                let mut threads = pool.take_threads();
                threads.start(ends_matter);
                StateList {
                    threads,
                    len,
                    id,
                    has_pim: 0,
                    at: -1,
                    left_out: false,
                    current: None,
                }
            };
            Self {
                start,
                lists: [list(rex.listid + 1), list(0)],
                second: false,
                copy,
                ids: pool.take_ids(),
                next_line: false,
                phase: Phase::Begin,
                answer: 0,
            }
        })
    }

    /// The thread that the step has come to.
    fn thread(&self) -> Option<&Thread> {
        match self.phase {
            Phase::Thread(step, _) => {
                let list = &self.lists[usize::from(self.second)];
                list.threads.get(step.idx as usize)
            }
            _ => None,
        }
    }

    /// Hands the room of the lists back for the next execution.
    fn keep(self) {
        let [list0, list1] = self.lists;
        NFA_EXEC_SCRATCH.with(|cell| {
            let mut pool = cell.borrow_mut();
            pool.keep_threads(list0.threads);
            pool.keep_threads(list1.threads);
            pool.keep_ids(self.ids);
            if pool.copies.len() < MAX_KEPT_IDS_BUFS {
                pool.copies.push(self.copy);
            }
        });
    }
}

/// Executes `prog` from the state `start` on at the input: 1 for a match, whose captures are in
/// `submatch`, 0 for none, -1 when it was given up. `m` has the captures of a look-around.
pub(super) fn nfa_regmatch(
    rex: &mut Rex<'_>,
    prog: &NfaProgram,
    start: StateId,
    submatch: &mut Subs,
    m: &mut Subs,
) -> i32 {
    reg_breakcheck(rex);
    if reovim_base::editor_globals::got_int() || did_time_out(rex) || rex.is_given_up() {
        return 0;
    }
    rex.matched = 0;
    let mut frame = Frame::new(rex, prog, start);
    loop {
        let need = with_line(rex, |rex, line| {
            run(&mut frame, rex, line, prog, submatch, m)
        });
        match need {
            Need::Nothing => break,
            Need::Poll => poll(rex),
            Need::NextLine => to_next_line(rex),
            Need::Around { state, from } => {
                frame.answer =
                    recursive_regmatch(rex, state, from, prog, submatch, m, &mut frame.ids);
            }
            Need::BackReference(state) => {
                let group = prog.states[state].c;
                frame.answer = frame.thread().map_or(OTHER_TEXT, |thread| {
                    captured(&thread.subs.normal, group)
                        .and_then(|group| match_over_lines(rex, group.start, group.end))
                        .unwrap_or(OTHER_TEXT)
                });
            }
            Need::Mark(state) => frame.answer = i32::from(at_mark(rex, &prog.states[state])),
            Need::Block(block) => {
                let col = rex.col;
                frame.answer = i32::from(in_visual_block(rex, col, &block));
            }
        }
        if rex.is_given_up() {
            break;
        }
    }
    frame.keep();
    rex.matched
}

/// Whether the input is at, before or behind the mark, as the state wants it. Can read lines.
fn at_mark(rex: &Rex<'_>, node: &State) -> bool {
    let order = match node.c {
        NFA_MARK_GT => core::cmp::Ordering::Less,
        NFA_MARK_LT => core::cmp::Ordering::Greater,
        _ => core::cmp::Ordering::Equal,
    };
    mark_order(rex, node.val) == Some(order)
}

/// Whether the input is at, before or behind the column of the screen that the state has.
fn at_screen_column(rex: &Rex<'_>, node: &State, line: &[u8]) -> bool {
    use reovim_base::typed_refs::buf;
    let op = node.c - NFA_VCOL;
    let col = rex.col;
    if op != 1 && col > node.val.wrapping_mul(21) {
        return false;
    }
    let Some((window, buffer)) = rex
        .live_window()
        .and_then(|window| Some((window, window.buffer()?)))
    else {
        return false;
    };
    if op == 1 && col - 1 > node.val && col > 100 {
        let tabstop = buffer.read(buf::TABSTOP_VALUE).max(4);
        if i64::from(col) > i64::from(node.val) * tabstop {
            return true;
        }
    }
    let cells = cells_before(rex, window, buffer, line);
    nfa_re_num_cmp(node.val as u64, op, cells as u64 + 1)
}

/// Whether the character `current`, which `cluster` starts with, is in the collection at `node`.
fn in_collection(
    rex: &Rex<'_>,
    states: &States,
    node: &State,
    current: i32,
    cluster: &[u8],
) -> bool {
    let positive = node.c == NFA_START_COLL;
    let mut item = node.out;
    loop {
        if states[item].c == NFA_COMPOSING {
            return composing(rex, states.get(states[node.out].out), current, cluster);
        }
        if states[item].c == NFA_END_COLL {
            return !positive;
        }
        let found = if states[item].c == NFA_RANGE_MIN {
            let low = states[item].val;
            item = states[item].out;
            let high = states[item].val;
            (low..=high).contains(&current) || (rex.ic && range_contains_folded(low, high, current))
        } else if states[item].c < 0 {
            check_char_class(rex, states[item].c, current) != 0
        } else {
            current == states[item].c
                || (rex.ic && literal_fold(current) == literal_fold(states[item].c))
        };
        if found {
            return positive;
        }
        item = states[item].out;
    }
}

/// Steps through `line`, the one of the input, until the execution is over or needs what can not be
/// had while the line is lent.
fn run(
    frame: &mut Frame,
    rex: &mut Rex<'_>,
    line: &[u8],
    prog: &NfaProgram,
    submatch: &mut Subs,
    m: &mut Subs,
) -> Need {
    let states = &prog.states;
    let ends_matter = rex.open_ends_matter();
    let known_at = |byte: u8| {
        if prog.independent {
            ascii_or_unknown(byte)
        } else {
            -1
        }
    };
    let Frame {
        start,
        answer,
        lists: [list0, list1],
        second,
        copy,
        next_line,
        phase: frame_phase,
        ..
    } = frame;
    let (start, answer) = (*start, *answer);
    let top = states[start].c == NFA_MOPEN;
    let first_bytes = Some(&prog.first_bytes).filter(|set| top && set.known() && !rex.icombine);
    let Some(copy) = copy.first_mut() else {
        return Need::Nothing;
    };
    let (mut this, mut next) = if *second {
        (list1, list0)
    } else {
        (list0, list1)
    };
    let mut phase = *frame_phase;
    loop {
        let (step, mut seen) = match phase {
            Phase::Thread(step, seen) => (step, seen),
            Phase::Begin | Phase::Between { .. } => {
                if let Phase::Between { polled } = phase {
                    if !polled && poll_due(rex) {
                        *frame_phase = Phase::Between { polled: true };
                        return Need::Poll;
                    }
                    if given_up(rex) {
                        return Need::Nothing;
                    }
                    core::mem::swap(&mut this, &mut next);
                    *second = !*second;
                } else {
                    this.at = known_at(byte_at(line, rex.col));
                    let first = if top {
                        let here = rex.place();
                        m.normal.positions[0].start = here;
                        m.normal.original_col = here.col;
                        m.normal.used = 1;
                        states[start].out
                    } else {
                        start
                    };
                    if !addstate(rex, this, states.at(first), m, None, 0) {
                        rex.matched = -1;
                        return Need::Nothing;
                    }
                }
                next.threads.clear();
                next.has_pim = 0;
                next.left_out = false;
                rex.listid += 1;
                if prog.automatic && rex.listid - rex.room.used_lists.get() >= 100000 {
                    rex.matched = -1;
                    return Need::Nothing;
                }
                this.id = rex.listid;
                next.id = rex.listid + 1;
                if this.threads.is_empty() && !this.left_out {
                    return Need::Nothing;
                }
                let text = text_at(line, rex.col);
                let (char_len, current) = match text.first() {
                    Some(&byte) if byte < 128 => (1, i32::from(byte)),
                    _ => utf8::decode_with_length_slice(text),
                };
                let clen = if current == 0 {
                    0
                } else {
                    cluster_len(text, (char_len, current))
                };
                // Where a character with others combined with it ends depends on the state.
                next.at = if clen > 0 && clen == char_len {
                    known_at(text.get(char_len).copied().unwrap_or(0))
                } else {
                    -1
                };
                if current == 0 {
                    *next_line = false;
                }
                let step = Step {
                    current,
                    char_len,
                    clen: clen as i32,
                    idx: 0,
                };
                (step, Seen::Nothing)
            }
        };
        let Step {
            current,
            char_len,
            mut clen,
            mut idx,
        } = step;
        // Leaves the line for what is needed; the thread is looked at again after it.
        macro_rules! ask {
            ($seen:expr, $need:expr) => {{
                let step = Step {
                    current,
                    char_len,
                    clen,
                    idx,
                };
                *frame_phase = Phase::Thread(step, $seen);
                return $need;
            }};
        }
        let mut finished = false;
        while idx < this.threads.len() as i32 {
            let seen = core::mem::take(&mut seen);
            if matches!(seen, Seen::Nothing | Seen::Polled) {
                if matches!(seen, Seen::Nothing) && poll_due(rex) {
                    ask!(Seen::Polled, Need::Poll);
                }
                if given_up(rex) {
                    break;
                }
            }
            let state = this.threads[idx as usize].state;
            let node = &states[state];
            let c = node.c;
            let mut follow = match seen {
                Seen::Postponed(known) => known,
                _ => Follow::NOWHERE,
            };
            let Follow {
                add,
                here,
                count,
                off,
            } = &mut follow;
            match c {
                _ if matches!(seen, Seen::Postponed(_)) => {}
                NFA_MATCH => {
                    if !rex.icombine && rex.col != 0 && legacy_composing(current) {
                        idx += 1;
                        continue;
                    }
                    rex.matched = 1;
                    let subs = &this.threads[idx as usize].subs;
                    copy_sub(&mut submatch.normal, &subs.normal);
                    if rex.zgroups != 0 {
                        copy_sub(&mut submatch.syntax, &subs.syntax);
                    }
                    if next.threads.is_empty() {
                        clen = 0;
                    }
                    finished = true;
                    break;
                }
                NFA_END_INVISIBLE | NFA_END_INVISIBLE_NEG | NFA_END_PATTERN => {
                    if rex.end_position.is_some_and(|end| rex.place() != end) {
                        idx += 1;
                        continue;
                    }
                    if c != NFA_END_INVISIBLE_NEG {
                        let subs = &this.threads[idx as usize].subs;
                        copy_sub(&mut m.normal, &subs.normal);
                        if rex.zgroups != 0 {
                            copy_sub(&mut m.syntax, &subs.syntax);
                        }
                    }
                    rex.matched = 1;
                    if next.threads.is_empty() {
                        clen = 0;
                    }
                    finished = true;
                    break;
                }
                NFA_START_INVISIBLE..=NFA_START_INVISIBLE_BEFORE_NEG_FIRST => {
                    let thread = &mut this.threads[idx as usize];
                    if thread.pim.result != 0
                        || matches!(
                            c,
                            NFA_START_INVISIBLE_FIRST
                                | NFA_START_INVISIBLE_NEG_FIRST
                                | NFA_START_INVISIBLE_BEFORE_FIRST
                                | NFA_START_INVISIBLE_BEFORE_NEG_FIRST
                        )
                    {
                        let Seen::Answered { used } = seen else {
                            let used = m.normal.used;
                            lend_captures(rex, m, &thread.subs);
                            ask!(Seen::Answered { used }, Need::Around { state, from: None });
                        };
                        if answer == -1 {
                            rex.matched = -1;
                            return Need::Nothing;
                        }
                        if answer != i32::from(negative(node)) {
                            copy_offsets(rex, &mut thread.subs, m);
                            copy_ze_off(rex, &mut thread.subs.normal, &m.normal);
                            *here = true;
                            *add = states[node.out1].out;
                        }
                        m.normal.used = used;
                    } else {
                        copy.pim.state = state;
                        copy.pim.result = 1;
                        copy.pim.end = rex.place();
                        copy.pim.subs.normal.reset();
                        copy.pim.subs.syntax.reset();
                        let local_subs = &mut copy.subs;
                        local_subs.follow(&thread.subs, ends_matter, rex.zgroups != 0);
                        if !addstate_here(
                            rex,
                            this,
                            states.at(states[node.out1].out),
                            local_subs,
                            Some(&copy.pim),
                            &mut idx,
                        ) {
                            rex.matched = -1;
                            return Need::Nothing;
                        }
                    }
                }
                NFA_START_PATTERN => {
                    let skip = states[node.out1].out;
                    if !matches!(seen, Seen::Answered { .. }) {
                        let subs = &this.threads[idx as usize].subs;
                        let behind = states.at(states[skip].out);
                        if state_in_list(rex, next, states.at(skip), subs)
                            || state_in_list(rex, next, behind, subs)
                            || state_in_list(rex, this, behind, subs)
                        {
                            idx += 1;
                            continue;
                        }
                        lend_captures(rex, m, subs);
                        ask!(
                            Seen::Answered { used: 0 },
                            Need::Around { state, from: None }
                        );
                    }
                    if answer == -1 {
                        rex.matched = -1;
                        return Need::Nothing;
                    }
                    if answer != 0 {
                        copy_offsets(rex, &mut this.threads[idx as usize].subs, m);
                        let n = m.normal.positions[0].end.col - rex.col;
                        if n == 0 {
                            *here = true;
                            *add = states[skip].out;
                        } else if n <= clen {
                            *add = states[skip].out;
                            *off = clen;
                        } else {
                            *add = skip;
                            *off = n;
                            *count = n - clen;
                        }
                    }
                }
                NFA_BOL => {
                    if rex.col == 0 {
                        *here = true;
                        *add = node.out;
                    }
                }
                NFA_EOL => {
                    if current == 0 {
                        *here = true;
                        *add = node.out;
                    }
                }
                NFA_BOW => {
                    if current != 0 {
                        let class = rex.class(text_at(line, rex.col));
                        if class > 1 && previous_class(rex, line) != class {
                            *here = true;
                            *add = node.out;
                        }
                    }
                }
                NFA_EOW => {
                    if rex.col != 0 {
                        let class = rex.class(text_at(line, rex.col));
                        let prev = previous_class(rex, line);
                        if class != prev && prev > 1 {
                            *here = true;
                            *add = node.out;
                        }
                    }
                }
                NFA_BOF => {
                    if rex.line_number == 0 && rex.col == 0 && (!rex.multi || rex.first == 1) {
                        *here = true;
                        *add = node.out;
                    }
                }
                NFA_EOF => {
                    if rex.line_number == rex.maxline && current == 0 {
                        *here = true;
                        *add = node.out;
                    }
                }
                NFA_COMPOSING => {
                    let cluster = cluster_at(line, rex.col, clen);
                    if composing(rex, states.get(node.out), current, cluster) {
                        *add = states[node.out1].out;
                        *off = clen;
                    }
                }
                NFA_NEWL => {
                    if current == 0 && !rex.linebreak && rex.multi && rex.line_number <= rex.maxline
                    {
                        *next_line = true;
                        *add = node.out;
                        *off = -1;
                    } else if current == 10 && rex.linebreak {
                        *add = node.out;
                        *off = 1;
                    }
                }
                NFA_START_COLL | NFA_START_NEG_COLL => {
                    let cluster = cluster_at(line, rex.col, clen);
                    if current != 0 && in_collection(rex, states, node, current, cluster) {
                        *add = states[node.out1].out;
                        *off = clen;
                    }
                }
                NFA_ANY => {
                    if current > 0 {
                        *add = node.out;
                        *off = clen;
                    }
                }
                NFA_ANY_COMPOSING => {
                    if legacy_composing(current) {
                        *off = clen;
                    } else {
                        *here = true;
                    }
                    *add = node.out;
                }
                NFA_IDENT..=NFA_NUPPER_IC => {
                    let (_, at) = at_input(rex, line, (char_len, current));
                    if character_class(rex, c, current, at) {
                        *add = node.out;
                        *off = clen;
                    }
                }
                NFA_BACKREF1..=NFA_ZREF9 => {
                    let length = if matches!(seen, Seen::Answered { .. }) {
                        answer
                    } else {
                        let subs = &this.threads[idx as usize].subs;
                        match match_group(rex, c, &subs.normal, line) {
                            Some(length) => length,
                            None => {
                                ask!(Seen::Answered { used: 0 }, Need::BackReference(state))
                            }
                        }
                    };
                    match length {
                        OTHER_TEXT => {}
                        0 => {
                            *here = true;
                            *add = states[node.out].out;
                        }
                        n if n <= clen => {
                            *add = states[node.out].out;
                            *off = clen;
                        }
                        n => {
                            *add = node.out;
                            *off = n;
                            *count = n - clen;
                        }
                    }
                }
                NFA_SKIP => {
                    let rem = this.threads[idx as usize].count - clen;
                    if rem <= 0 {
                        *add = node.out;
                        *off = clen;
                    } else {
                        *add = state;
                        *count = rem;
                    }
                }
                NFA_LNUM..=NFA_LNUM_LT => {
                    if rex.multi
                        && nfa_re_num_cmp(
                            node.val as u64,
                            c - NFA_LNUM,
                            (rex.line_number as u64).wrapping_add(rex.first as u64),
                        )
                    {
                        *here = true;
                        *add = node.out;
                    }
                }
                NFA_COL..=NFA_COL_LT => {
                    if nfa_re_num_cmp(node.val as u64, c - NFA_COL, rex.col as u64 + 1) {
                        *here = true;
                        *add = node.out;
                    }
                }
                NFA_VCOL..=NFA_VCOL_LT => {
                    if at_screen_column(rex, node, line) {
                        *here = true;
                        *add = node.out;
                    }
                }
                NFA_MARK..=NFA_MARK_LT => {
                    if !matches!(seen, Seen::Answered { .. }) {
                        ask!(Seen::Answered { used: 0 }, Need::Mark(state));
                    }
                    if answer != 0 {
                        *here = true;
                        *add = node.out;
                    }
                }
                NFA_CURSOR => {
                    if let Some(cursor) = rex.cursor()
                        && rex.line_number + rex.first == cursor.line
                        && rex.col == cursor.col
                    {
                        *here = true;
                        *add = node.out;
                    }
                }
                NFA_VISUAL => {
                    let inside = if matches!(seen, Seen::Answered { .. }) {
                        answer != 0
                    } else {
                        match visual_place(rex, rex.col) {
                            VisualPlace::Outside => false,
                            VisualPlace::Inside => true,
                            VisualPlace::Block(block) => {
                                ask!(Seen::Answered { used: 0 }, Need::Block(block))
                            }
                        }
                    };
                    if inside {
                        *here = true;
                        *add = node.out;
                    }
                }
                NFA_MOPEN1..=NFA_MOPEN9 | NFA_ZOPEN..=NFA_ZOPEN9 | NFA_NOPEN | NFA_ZSTART => {}
                _ => {
                    let found =
                        c == current || (rex.ic && literal_fold(c) == literal_fold(current));
                    if found {
                        if !rex.icombine {
                            let (len, at) = at_input(rex, line, (char_len, current));
                            clen = if at == 0 { 0 } else { len as i32 };
                        }
                        *add = node.out;
                        *off = clen;
                    }
                }
            }
            let Follow {
                add,
                here,
                count,
                off,
            } = follow;
            if add != StateId::NONE {
                let thread = &mut this.threads[idx as usize];
                let mut has_pim = thread.pim.result != 0;
                if has_pim && (clen == 0 || match_follows(states.get(add), 0)) {
                    let unwanted = i32::from(negative(&states[thread.pim.state]));
                    let result = if thread.pim.result == 1 {
                        if !matches!(seen, Seen::Postponed(_)) {
                            ask!(
                                Seen::Postponed(follow),
                                Need::Around {
                                    state: thread.pim.state,
                                    from: Some(thread.pim.end)
                                }
                            );
                        }
                        thread.pim.result = if answer != 0 { 2 } else { 3 };
                        if answer != unwanted {
                            copy_offsets(rex, &mut thread.pim.subs, m);
                        }
                        answer
                    } else {
                        i32::from(thread.pim.result == 2)
                    };
                    if result == unwanted {
                        idx += 1;
                        continue;
                    }
                    let pim_subs = &mut copy.subs;
                    pim_subs.follow(&thread.pim.subs, ends_matter, rex.zgroups != 0);
                    copy_offsets(rex, &mut thread.subs, pim_subs);
                    has_pim = false;
                }
                let pim = if has_pim {
                    copy_pim(rex, &mut copy.pim, &thread.pim);
                    Some(&copy.pim)
                } else {
                    None
                };
                let ok = if here {
                    let local_subs = &mut copy.subs;
                    local_subs.follow(&thread.subs, ends_matter, rex.zgroups != 0);
                    addstate_here(rex, this, states.at(add), local_subs, pim, &mut idx)
                } else {
                    let ok = addstate(rex, next, states.at(add), &mut thread.subs, pim, off);
                    if ok
                        && count > 0
                        && let Some(last) = next.threads.last_mut()
                    {
                        last.count = count;
                    }
                    ok
                };
                if !ok {
                    rex.matched = -1;
                    return Need::Nothing;
                }
            }
            idx += 1;
        }
        if !finished {
            let col = rex.col;
            let before_end = rex.end_position.is_some_and(|end| {
                rex.line_number < end.line || (rex.line_number == end.line && col < end.col)
            });
            if rex.matched == 0
                && ((top
                    && rex.line_number == 0
                    && clen != 0
                    && (rex.maxcol == 0 || col < rex.maxcol))
                    || before_end)
            {
                if top {
                    let mut add = true;
                    if prog.first != 0 && clen != 0 {
                        if next.threads.is_empty() {
                            let mut from = col + clen;
                            let mut found = find_start(rex, line, prog.first, from);
                            if next.left_out && found.is_some_and(|start| start > from) {
                                // The thread that was left out ends at the character here, and only
                                // behind that one is there no thread: a start that is combined with
                                // it is not seen.
                                let text = text_at(line, from);
                                from +=
                                    cluster_len(text, utf8::decode_with_length_slice(text)) as i32;
                                if found.is_some_and(|start| start < from) {
                                    found = find_start(rex, line, prog.first, from);
                                }
                            }
                            let Some(start) = found else {
                                return Need::Nothing;
                            };
                            rex.col = start - clen;
                        } else {
                            let text = text_at(line, col + clen);
                            let c = utf8::decode_with_length_slice(text).1;
                            if c != prog.first
                                && (!rex.ic || literal_fold(c) != literal_fold(prog.first))
                            {
                                add = false;
                            }
                        }
                    } else if let Some(set) = first_bytes
                        && clen != 0
                    {
                        if next.threads.is_empty() {
                            let Some(start) = next_start(rex, line, set, col + clen) else {
                                return Need::Nothing;
                            };
                            rex.col = start - clen;
                        } else if prog.independent {
                            add = set.contains(byte_at(line, col + clen), rex.ic);
                        }
                    }
                    if add {
                        if next.left_out && next.threads.is_empty() {
                            // The start may have moved on: what was marked in this list
                            // was marked for another character.
                            rex.listid += 1;
                            next.id = rex.listid + 1;
                        }
                        if clen != 0 {
                            next.at = known_at(byte_at(line, rex.col + clen));
                        }
                        let start_col = rex.col + clen;
                        m.normal.positions[0].start.col = start_col;
                        m.normal.original_col = start_col;
                        if !addstate(rex, next, states.at(states[start].out), m, None, clen) {
                            rex.matched = -1;
                            return Need::Nothing;
                        }
                    }
                } else if !addstate(rex, next, states.at(start), m, None, clen) {
                    rex.matched = -1;
                    return Need::Nothing;
                }
            }
        }
        phase = Phase::Between { polled: false };
        if clen != 0 {
            rex.col += clen;
        } else if *next_line
            || rex
                .end_position
                .is_some_and(|end| rex.line_number < end.line)
        {
            *frame_phase = phase;
            return Need::NextLine;
        } else {
            return Need::Nothing;
        }
    }
}

#[cfg(test)]
mod spare_list_tests {
    use super::*;

    #[test]
    fn take_keep_reuses_and_hands_back_buffers() {
        let mut pool = NfaExecScratch::new();
        assert!(pool.take_threads().is_empty());

        let mut outer = ThreadList::new();
        outer.slots.reserve(20);
        outer.add(StateId::NONE).count = 3;
        let outer_cap = outer.capacity();
        let mut nested = ThreadList::new();
        nested.slots.reserve(10);
        nested.add(StateId::NONE);
        let nested_cap = nested.capacity();

        // Both nested and outer buffers are kept in the TLS stack without freeing.
        pool.keep_threads(nested);
        pool.keep_threads(outer);
        let reused_outer = pool.take_threads();
        assert!(reused_outer.is_empty());
        assert_eq!(reused_outer.capacity(), outer_cap);
        let reused_nested = pool.take_threads();
        assert!(reused_nested.is_empty());
        assert_eq!(reused_nested.capacity(), nested_cap);
        assert_eq!(
            pool.take_threads().capacity(),
            0,
            "a taken buffer is not handed out twice"
        );

        // Buffers above the cap are dropped rather than retained.
        let too_many = SPARE_MAX_BYTES / size_of::<Thread>() + 1;
        let mut oversized = ThreadList::new();
        oversized.slots.reserve(too_many);
        pool.keep_threads(oversized);
        assert_eq!(pool.take_threads().capacity(), 0);

        // `ids` pool reuses and evicts oversized buffers identically.
        assert_eq!(pool.take_ids().capacity(), 0);
        let mut ids_buf = Vec::with_capacity(16);
        ids_buf.push(42);
        let ids_cap = ids_buf.capacity();
        pool.keep_ids(ids_buf);
        let reused_ids = pool.take_ids();
        assert!(reused_ids.is_empty());
        assert_eq!(reused_ids.capacity(), ids_cap);
        let too_many_ids = SPARE_MAX_BYTES / size_of::<i32>() + 1;
        pool.keep_ids(Vec::with_capacity(too_many_ids));
        assert_eq!(pool.take_ids().capacity(), 0);
    }

    #[test]
    fn replaced_thread_makes_room_for_the_last_ones_in_order() {
        let counts = |list: &ThreadList| list.iter().map(|t| t.count).collect::<Vec<_>>();
        for (tail, expected) in [(1, vec![0, 5, 2, 3, 4]), (3, vec![0, 3, 4, 5, 2])] {
            let mut list = ThreadList::new();
            for count in 0..6 {
                list.add(StateId::NONE).count = count;
            }
            list.replace_with_last(1, tail);
            assert_eq!(counts(&list), expected);
        }

        // A reused slot starts without what the thread before it left there.
        let mut list = ThreadList::new();
        let thread = list.add(StateId::NONE);
        thread.subs.normal.used = 3;
        thread.pim.result = 1;
        list.clear();
        assert!(list.is_empty());
        let thread = list.add(StateId::NONE);
        assert_eq!(
            (thread.count, thread.pim.result, thread.subs.normal.used),
            (0, 0, 0)
        );
    }
}
