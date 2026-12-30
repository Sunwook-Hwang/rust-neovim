//! Compilation of pattern trees into instructions for the matching machine.
//!
//! The instruction set is the parsing machine of Medeiros and Ierusalimschy
//! (*A Parsing Machine for PEGs*, 2008), which the LPeg paper builds on: a
//! backtracking machine whose stack holds choice points and return
//! addresses. Ordered choice pushes a choice point, `Commit` drops it,
//! repetitions reuse one choice point through `PartialCommit`, and
//! predicates restore the position with `BackCommit` or fail twice.
//!
//! The stack has a limit that scripts can hit (`lpeg.setmaxstack`), so a
//! program must need exactly the entries LPeg 1.1's needs. The code follows
//! its generator: each pattern is compiled knowing the characters that may
//! follow it (`follow`), whether the choice point on top of the stack can be
//! reused (`reuse`) and which test has just succeeded (`tested`).
//!
//! * a choice whose first alternative can only fail on its first character,
//!   or whose alternatives start with disjoint characters, needs no choice
//!   point: a test instruction picks the alternative;
//! * otherwise a test of the first character still skips pushing a choice
//!   point when the first alternative cannot match;
//! * a repetition whose body starts with none of the characters that may
//!   follow it needs no choice point either;
//! * repetitions of single characters become `Span`;
//! * a call of a rule followed by a return becomes a jump (tail call).
//!
//! What needs no stack entry is free to differ from LPeg, and takes fewer
//! instructions than there:
//!
//! * tests that follow each other when they fail are one [`Inst::Switch`] on
//!   the next character;
//! * a test that is followed by the consumption of the character it has seen
//!   does both ([`Inst::NextSet`] and the like), and so does the jump back to
//!   the test of a loop ([`Inst::LoopSet`]);
//! * the update of a loop's choice point also consumes the character that the
//!   loop starts with ([`Inst::CommitSet`]);
//! * a literal that is an alternative or the operand of `-` matches or not as a
//!   whole, so [`Inst::Try`] takes the place of its choice point;
//! * a call of a rule whose code keeps nothing on the stack runs a copy of the
//!   rule at the call ([`Inst::Leaf`]), without the return address.

use std::rc::Rc;

use super::LpErr;
use super::tree::{self, Cap, CharSet, FirstCtx, Grammar, Key, Node, P, too_deep_at};

/// Largest program the compiler produces.
const MAX_CODE: usize = 1 << 26;

/// Tests that one [`Inst::Switch`] stands for. Each of them, and the default,
/// has up to two arms, which a byte counts.
const MAX_TESTS: usize = 126;

/// Longest rule that is copied to its calls.
const MAX_LEAF: usize = 16;

/// One machine instruction. Targets are instruction indices.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Inst {
    /// Consume one character.
    Any,
    /// Consume `n` characters.
    AnyN(u32),
    /// Consume the given character.
    Char(u8),
    /// Consume a character of set `n`.
    Set(u32),
    UtfRange(u32, u32),
    /// Consume the first `n` (1 to 8) of the given characters, the ones that
    /// a shift of a little-endian word by `64 - 8 * n` bits leaves.
    Word(u8, u8, [u8; 8]),
    /// Consume the characters, given like the ones of `Word`, or jump. The
    /// first character is known to be there. LPeg has a choice point here, so
    /// there must be room for one above the given number of entries.
    Try(u8, u8, [u8; 8], u8, u32),
    /// Consume literal `n`.
    Str(u32),
    /// Consume as many characters of set `n` as possible.
    Span(u32),
    /// Jump unless a character is available.
    TestAny(u32),
    /// Jump unless the next character is the given one.
    TestChar(u8, u32),
    /// Jump unless the next character is in set `n`.
    TestSet(u32, u32),
    /// Move back `n` characters (fail if impossible).
    Behind(u32),
    /// Return from a rule.
    Ret,
    /// Successful end of the match.
    End,
    /// The match fails: where the first entry of the backtrack stack leads.
    NoMatch,
    /// Consume a character, or jump if there is none.
    NextAny(u32),
    /// The same for the given character.
    NextChar(u8, u32),
    /// The same for a character of set `n`.
    NextSet(u32, u32),
    /// Consume a character of set `n` and jump, or go on if there is none.
    LoopSet(u32, u32),
    /// The same for the given character.
    LoopChar(u8, u32),
    /// Go where the next character leads in switch `n`, whose arms start at
    /// the given index.
    Switch(u32, u32),
    /// Push a choice point resuming at the target.
    Choice(u32),
    /// Jump.
    Jmp(u32),
    /// Call a rule.
    Call(u32),
    /// Jump to a copy of a rule that needs no return address, if a call
    /// had room for one.
    Leaf(u32),
    /// Drop the top choice point and jump.
    Commit(u32),
    /// Update the top choice point to the current state and jump.
    PartialCommit(u32),
    /// The same, then consume the given character.
    CommitChar(u8, u32),
    /// The same, then consume a character of set `n`.
    CommitSet(u32, u32),
    /// The same, then go where a [`Inst::Switch`] leads.
    CommitSwitch(u32, u32),
    /// Pop the top choice point, restoring its position, and jump.
    BackCommit(u32),
    /// Drop the top choice point and fail.
    FailTwice,
    /// Fail.
    Fail,
    /// Open capture with definition `n`.
    OpenCap(u32),
    /// Close the innermost open capture.
    CloseCap,
    /// A capture of definition `n` over the last `len` characters.
    FullCap(u32, u32),
    /// Close the innermost match-time capture and run its function.
    CloseRunTime,
}

/// A compiled pattern.
pub(crate) struct Program {
    pub code: Vec<Inst>,
    pub sets: Vec<CharSet>,
    pub strs: Vec<Rc<[u8]>>,
    pub caps: Vec<Cap>,
    /// The texts of [`Cap::Str`], by key.
    pub texts: Vec<Box<[u8]>>,
    /// For each switch, the arm of each character. Arm 0 is for the end of
    /// the subject.
    pub switches: Vec<[u8; 256]>,
    /// The arms of all switches.
    pub arms: Vec<Arm>,
    /// Address of a [`Inst::NoMatch`].
    pub no_match: u32,
    /// Address of a [`Inst::Fail`].
    pub fail: u32,
}

/// Where a switch leads for a character.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Arm {
    pub target: u32,
    /// The number of characters consumed on the way: 0 or 1.
    pub consumed: u8,
    /// Whether the choice point on top is updated on the way.
    pub commit: bool,
}

struct GramCtx {
    addr: Vec<u32>,
    calls: Vec<(usize, u32)>,
}

/// The targets of a switch: the characters that lead to each of some
/// addresses, and the address that the others and the end of the subject lead
/// to.
struct Targets {
    tests: Vec<(CharSet, u32)>,
    last: u32,
}

impl Targets {
    fn each(&mut self, mut f: impl FnMut(&mut u32)) {
        for (_, target) in &mut self.tests {
            f(target);
        }
        f(&mut self.last);
    }
}

impl Program {
    pub fn text(&self, key: Key) -> &[u8] {
        self.texts
            .get(usize::from(key.0))
            .map_or(&[], |text| &text[..])
    }
}

struct Gen {
    code: Vec<Inst>,
    sets: Vec<CharSet>,
    strs: Vec<Rc<[u8]>>,
    caps: Vec<Cap>,
    /// First and last instruction of each rule, in the order of the code but
    /// for nested grammars.
    rules: Vec<(u32, u32)>,
    grams: Vec<GramCtx>,
    firsts: Vec<FirstCtx>,
}

/// Compiles a pattern tree.
pub(crate) fn compile(p: &Node) -> Result<Program, LpErr> {
    let mut g = Gen {
        code: Vec::new(),
        sets: Vec::new(),
        strs: Vec::new(),
        caps: Vec::new(),
        rules: Vec::new(),
        grams: Vec::new(),
        firsts: vec![FirstCtx::new(None)],
    };
    g.emit_node(p, Place::ANY, 0)?;
    g.emit(Inst::End)?;
    let mut code = g.code;
    optimize(&mut code);
    g.rules.sort_unstable();
    copy_leaves(&mut code, &g.rules);
    // Every pass from here on may look at the instruction after another one.
    code.extend([Inst::NoMatch, Inst::Fail]);
    let mut switches = join_tests(&mut code, &g.sets);
    join_consumption(&mut code, &mut switches);
    let (switches, arms) = build_switches(&mut code, &g.sets, &switches);
    for pc in 0..code.len() {
        if let Inst::PartialCommit(t) = code[pc] {
            match code[t as usize] {
                Inst::Char(c) => code[pc] = Inst::CommitChar(c, t + 1),
                Inst::Set(i) => code[pc] = Inst::CommitSet(i, t + 1),
                Inst::Switch(n, start) => code[pc] = Inst::CommitSwitch(n, start),
                _ => {}
            }
        }
    }
    let no_match = code.len() as u32 - 2;
    Ok(Program {
        code,
        sets: g.sets,
        strs: g.strs,
        caps: g.caps,
        texts: Vec::new(),
        switches,
        arms,
        no_match,
        fail: no_match + 1,
    })
}

fn target(i: &Inst) -> Option<u32> {
    match *i {
        Inst::TestAny(t)
        | Inst::TestChar(_, t)
        | Inst::TestSet(_, t)
        | Inst::NextAny(t)
        | Inst::NextChar(_, t)
        | Inst::NextSet(_, t)
        | Inst::LoopChar(_, t)
        | Inst::LoopSet(_, t)
        | Inst::Try(.., t)
        | Inst::Choice(t)
        | Inst::Jmp(t)
        | Inst::Call(t)
        | Inst::Leaf(t)
        | Inst::Commit(t)
        | Inst::PartialCommit(t)
        | Inst::BackCommit(t) => Some(t),
        _ => None,
    }
}

fn set_target(i: &mut Inst, t: u32) {
    match i {
        Inst::TestAny(x)
        | Inst::TestChar(_, x)
        | Inst::TestSet(_, x)
        | Inst::NextAny(x)
        | Inst::NextChar(_, x)
        | Inst::NextSet(_, x)
        | Inst::LoopChar(_, x)
        | Inst::LoopSet(_, x)
        | Inst::Try(.., x)
        | Inst::Choice(x)
        | Inst::Jmp(x)
        | Inst::Call(x)
        | Inst::Leaf(x)
        | Inst::Commit(x)
        | Inst::PartialCommit(x)
        | Inst::BackCommit(x) => *x = t,
        _ => {}
    }
}

/// Where a chain of jumps starting at `t` ends.
fn final_target(code: &[Inst], mut t: u32) -> u32 {
    for _ in 0..code.len() {
        match code[t as usize] {
            Inst::Jmp(u) if u != t => t = u,
            _ => break,
        }
    }
    t
}

/// The instruction that does what a jump to `t` leads to: a jump to an
/// instruction that itself goes elsewhere becomes that instruction.
fn jump(code: &[Inst], t: u32) -> Inst {
    let t = final_target(code, t);
    let mut there = code[t as usize];
    match there {
        Inst::Ret | Inst::Fail | Inst::FailTwice | Inst::End => there,
        Inst::Commit(u) | Inst::PartialCommit(u) | Inst::BackCommit(u) => {
            set_target(&mut there, final_target(code, u));
            there
        }
        _ => Inst::Jmp(t),
    }
}

/// Jump threading.
fn optimize(code: &mut [Inst]) {
    for pc in 0..code.len() {
        let Some(t) = target(&code[pc]) else { continue };
        if matches!(code[pc], Inst::Jmp(_)) {
            code[pc] = jump(code, t);
        } else {
            let t = final_target(code, t);
            set_target(&mut code[pc], t);
        }
    }
}

/// Whether the rule at `start..=end` keeps nothing on the stack while it runs,
/// and is short.
fn is_leaf(code: &[Inst], start: u32, end: u32) -> bool {
    let inside = |t: u32| (start..=end).contains(&t);
    (end - start) < MAX_LEAF as u32
        && code[start as usize..=end as usize]
            .iter()
            .all(|i| match *i {
                Inst::Any
                | Inst::AnyN(_)
                | Inst::Char(_)
                | Inst::Set(_)
                | Inst::UtfRange(..)
                | Inst::Word(..)
                | Inst::Str(_)
                | Inst::Span(_)
                | Inst::Behind(_)
                | Inst::Ret
                | Inst::Fail
                | Inst::OpenCap(_)
                | Inst::CloseCap
                | Inst::FullCap(..) => true,
                Inst::TestAny(t)
                | Inst::TestChar(_, t)
                | Inst::TestSet(_, t)
                | Inst::Jmp(t)
                | Inst::Try(.., t) => inside(t),
                _ => false,
            })
}

/// Gives each call of a leaf rule a copy of the rule that goes on after the
/// call. `rules` is sorted.
fn copy_leaves(code: &mut Vec<Inst>, rules: &[(u32, u32)]) {
    for pc in 0..code.len() {
        let Inst::Call(rule) = code[pc] else { continue };
        let Ok(n) = rules.binary_search_by_key(&rule, |&(start, _)| start) else {
            continue;
        };
        let (start, end) = rules[n];
        if !is_leaf(code, start, end) {
            continue;
        }
        let copy = code.len() as u32;
        let moved = |t: u32| t - start + copy;
        let back = jump(code, pc as u32 + 1);
        for at in start..=end {
            let mut inst = code[at as usize];
            if matches!(inst, Inst::Ret) {
                inst = back;
            } else if let Inst::Try(.., entries, target) = &mut inst {
                // The return address that is not on the stack.
                *entries += 1;
                *target = moved(*target);
            } else if let Some(t) = target(&inst) {
                set_target(&mut inst, moved(t));
            }
            code.push(inst);
        }
        code[pc] = Inst::Leaf(copy);
    }
}

/// How many instructions lead to each one, but for the one before it.
fn references(code: &[Inst]) -> Vec<u32> {
    let mut counts = vec![0; code.len()];
    for t in code.iter().filter_map(target) {
        counts[t as usize] += 1;
    }
    counts
}

/// The characters that pass a test, and where the others lead.
fn test(inst: Inst, sets: &[CharSet]) -> Option<(CharSet, u32)> {
    match inst {
        Inst::TestAny(t) => Some((CharSet::FULL, t)),
        Inst::TestChar(c, t) => Some((CharSet::single(c), t)),
        Inst::TestSet(i, t) => Some((sets[i as usize], t)),
        _ => None,
    }
}

/// Where a jump to `t` leads for all of `chars` without another test or
/// switch, as far as it is the same for them.
fn after_tests(
    code: &[Inst],
    sets: &[CharSet],
    switches: &[Targets],
    chars: &CharSet,
    mut t: u32,
) -> u32 {
    let within = |set: &CharSet| chars.minus(set) == CharSet::EMPTY;
    loop {
        t = final_target(code, t);
        if let Inst::Switch(n, _) = code[t as usize] {
            let Targets { tests, last } = &switches[n as usize];
            match tests.iter().find(|(set, _)| !chars.disjoint(set)) {
                Some((set, target)) if within(set) => t = *target,
                None => t = *last,
                _ => return t,
            }
            continue;
        }
        match test(code[t as usize], sets) {
            Some((passing, _)) if within(&passing) => t += 1,
            Some((passing, fail)) if chars.disjoint(&passing) => t = fail,
            _ => return t,
        }
    }
}

/// The characters that an instruction consumes, if it consumes one.
fn consumed(inst: Inst, sets: &[CharSet]) -> CharSet {
    match inst {
        Inst::Any => CharSet::FULL,
        Inst::Char(c) => CharSet::single(c),
        Inst::Set(i) => sets[i as usize],
        _ => CharSet::EMPTY,
    }
}

/// Makes a switch of tests that lead to another test or to the consumption of
/// the character when they fail.
fn join_tests(code: &mut [Inst], sets: &[CharSet]) -> Vec<Targets> {
    let references = references(code);
    let mut joined = vec![false; code.len()];
    let mut switches = Vec::new();
    for pc in 0..code.len() {
        if joined[pc] {
            continue;
        }
        let mut tests = Vec::new();
        let mut left = CharSet::FULL;
        let mut last = pc as u32;
        while tests.len() < MAX_TESTS
            && let Some((chars, fail)) = test(code[last as usize], sets)
        {
            let at = last as usize;
            // A test that nothing else leads to stays as it is.
            joined[at] = at > pc && references[at] == 1 && !goes_on(code[at - 1]);
            tests.push((chars.intersect(&left), last + 1));
            left = left.minus(&chars);
            last = fail;
        }
        let consumes = consumed(code[last as usize], sets) != CharSet::EMPTY;
        if tests.len() > 1 || tests.len() == 1 && consumes {
            code[pc] = Inst::Switch(switches.len() as u32, 0);
            switches.push(Targets { tests, last });
        }
    }
    switches
}

/// Whether the instruction after `inst` can be the next one.
fn goes_on(inst: Inst) -> bool {
    !matches!(
        inst,
        Inst::Ret
            | Inst::End
            | Inst::Fail
            | Inst::FailTwice
            | Inst::Jmp(_)
            | Inst::Commit(_)
            | Inst::PartialCommit(_)
            | Inst::BackCommit(_)
            | Inst::Switch(..)
    )
}

/// Joins the test of a character with its consumption, if only the test leads
/// there, and the jump back to such a test, or to a switch, with that.
fn join_consumption(code: &mut Vec<Inst>, switches: &mut [Targets]) {
    let mut references = references(code);
    for targets in &mut *switches {
        targets.each(|t| references[*t as usize] += 1);
    }
    // The address of each instruction without the ones that go.
    let mut address = Vec::with_capacity(code.len());
    let mut kept = 0;
    for pc in 0..code.len() {
        address.push(kept);
        kept += 1;
        let next = pc + 1;
        let consumes =
            next < code.len() && matches!(code[next], Inst::Any) && references[next] == 0;
        match code[pc] {
            Inst::TestAny(t) if consumes => code[pc] = Inst::NextAny(t),
            Inst::TestChar(c, t) if consumes => code[pc] = Inst::NextChar(c, t),
            Inst::TestSet(i, t) if consumes => code[pc] = Inst::NextSet(i, t),
            Inst::Any
                if pc > 0
                    && matches!(
                        code[pc - 1],
                        Inst::NextAny(_) | Inst::NextChar(..) | Inst::NextSet(..)
                    ) =>
            {
                kept -= 1;
            }
            Inst::Jmp(t) => {
                let exits = |exit: u32| exit == final_target(code, next as u32);
                match code[t as usize] {
                    Inst::NextChar(c, exit) if exits(exit) => code[pc] = Inst::LoopChar(c, t + 1),
                    Inst::NextSet(i, exit) if exits(exit) => code[pc] = Inst::LoopSet(i, t + 1),
                    switch @ Inst::Switch(..) => code[pc] = switch,
                    _ => {}
                }
            }
            _ => {}
        }
    }
    let mut pc = 0;
    code.retain(|_| {
        pc += 1;
        address.get(pc) != Some(&address[pc - 1])
    });
    for inst in code {
        if let Some(t) = target(inst) {
            set_target(inst, address[t as usize]);
        }
    }
    for targets in switches {
        targets.each(|t| *t = address[*t as usize]);
    }
}

/// Makes the tables of all switches. What a target starts with, the consumption
/// of the character and the update of the choice point, is done on the way.
fn build_switches(
    code: &mut [Inst],
    sets: &[CharSet],
    switches: &[Targets],
) -> (Vec<[u8; 256]>, Vec<Arm>) {
    let mut arms: Vec<Arm> = Vec::new();
    let mut starts = Vec::with_capacity(switches.len());
    let mut tables = Vec::with_capacity(switches.len());
    let arm = |t: u32, consumed: u8| {
        let t = final_target(code, t);
        let (target, commit) = match code[t as usize] {
            Inst::PartialCommit(next) => (next, true),
            _ => (t, false),
        };
        Arm {
            target,
            consumed,
            commit,
        }
    };
    for targets in switches {
        let start = arms.len();
        let mut table = [0; 256];
        // Tests fail at the end of the subject.
        let mut end = targets.last;
        while let Some((_, fail)) = test(code[end as usize], sets) {
            end = fail;
        }
        arms.push(arm(end, 0));
        let mut rest = CharSet::FULL;
        for (chars, _) in &targets.tests {
            rest = rest.minus(chars);
        }
        for &(chars, t) in targets.tests.iter().chain([&(rest, targets.last)]) {
            if chars == CharSet::EMPTY {
                continue;
            }
            let t = after_tests(code, sets, switches, &chars, t);
            let consumed = consumed(code[t as usize], sets).intersect(&chars);
            let kept = chars.minus(&consumed);
            for (chars, consumed) in [(consumed, 1), (kept, 0)] {
                if chars == CharSet::EMPTY {
                    continue;
                }
                let arm = arm(t + u32::from(consumed), consumed);
                if arm != arms[start] {
                    let n = (arms.len() - start) as u8;
                    chars.for_each(|c| table[c as usize] = n);
                    arms.push(arm);
                }
            }
        }
        starts.push(start as u32);
        tables.push(table);
    }
    for inst in code {
        if let Inst::Switch(n, start) = inst {
            *start = starts[*n as usize];
        }
    }
    (tables, arms)
}

/// What a pattern is compiled for.
#[derive(Clone, Copy)]
struct Place {
    /// The choice point on top of the stack may be reused: nothing after the
    /// pattern needs the state it holds.
    reuse: bool,
    /// The character the pattern starts at is known to be one of these.
    tested: Option<CharSet>,
    /// The characters that may follow the pattern.
    follow: CharSet,
}

impl Place {
    /// Nothing is known about the place.
    const ANY: Place = Place {
        reuse: false,
        tested: None,
        follow: CharSet::FULL,
    };

    fn after_test(tested: Option<CharSet>, follow: CharSet) -> Place {
        Place {
            reuse: false,
            tested,
            follow,
        }
    }
}

/// The operands of [`Inst::Word`] for 1 to 8 characters.
fn word(s: &[u8]) -> Option<(u8, u8, [u8; 8])> {
    let mut word = [0; 8];
    word.get_mut(..s.len())?.copy_from_slice(s);
    Some((s.len() as u8, 64 - 8 * s.len() as u8, word))
}

/// [`Inst::Try`] for a pattern that is a literal of a few characters.
fn try_literal(p: &Node) -> Option<Inst> {
    let Node::Str(s) = p else { return None };
    word(s).map(|(length, shift, word)| Inst::Try(length, shift, word, 0, 0))
}

impl Gen {
    fn here(&self) -> u32 {
        self.code.len() as u32
    }

    fn emit(&mut self, i: Inst) -> Result<usize, LpErr> {
        if self.code.len() >= MAX_CODE {
            return Err(LpErr::Text("pattern too big"));
        }
        self.code.push(i);
        Ok(self.code.len() - 1)
    }

    fn patch_here(&mut self, at: usize) {
        let h = self.here();
        set_target(&mut self.code[at], h);
    }

    fn set_index(&mut self, s: CharSet) -> u32 {
        if let Some(i) = self.sets.iter().position(|x| *x == s) {
            return i as u32;
        }
        self.sets.push(s);
        (self.sets.len() - 1) as u32
    }

    /// Emits a test that jumps (to a target patched later) unless the next
    /// character is in `s`. The one of the empty set is a jump: a call before
    /// it may be a tail call.
    fn emit_test(&mut self, s: CharSet) -> Result<usize, LpErr> {
        let i = if s.is_full() {
            Inst::TestAny(0)
        } else if s == CharSet::EMPTY {
            Inst::Jmp(0)
        } else if let Some(c) = s.single_char() {
            Inst::TestChar(c, 0)
        } else {
            Inst::TestSet(self.set_index(s), 0)
        };
        self.emit(i)
    }

    /// The test of a pattern's first set, unless the pattern may succeed
    /// without a character of it.
    fn emit_test_unless(&mut self, s: CharSet, empty: bool) -> Result<Option<usize>, LpErr> {
        if empty {
            Ok(None)
        } else {
            self.emit_test(s).map(Some)
        }
    }

    fn grammar(&self) -> Option<&Grammar> {
        self.firsts.last().and_then(|c| c.grammar.as_deref())
    }

    /// [`tree::headfail_in`] in the grammar being compiled.
    fn headfail(&self, p: &Node) -> bool {
        tree::headfail_in(p, self.grammar(), 0)
    }

    /// The first set of the sequence `items`, and whether it may succeed
    /// without a character of it.
    fn first(&mut self, items: &[&Node], follow: CharSet) -> Result<(CharSet, bool), LpErr> {
        let mut ctx = self.firsts.pop().unwrap_or_else(|| FirstCtx::new(None));
        let r = tree::seq_first(items, follow, &mut ctx, 0);
        self.firsts.push(ctx);
        r.map(|(s, e)| (s, e != tree::NEEDS_CHAR))
    }

    /// The length of `p` if it is fixed.
    fn fixed_len(&self, p: &Node) -> Result<Option<u32>, LpErr> {
        tree::fixed_len(p, self.grammar(), &mut Vec::new(), 0)
    }

    fn gen_set(&mut self, s: CharSet, tested: Option<CharSet>) -> Result<(), LpErr> {
        let i = if s.is_full() || tested.is_some_and(|known| known.minus(&s) == CharSet::EMPTY) {
            Inst::Any
        } else if let Some(c) = s.single_char() {
            Inst::Char(c)
        } else {
            Inst::Set(self.set_index(s))
        };
        self.emit(i)?;
        Ok(())
    }

    /// The characters `s` one after the other.
    fn gen_literal(&mut self, s: &[u8]) -> Result<(), LpErr> {
        if let Some((length, shift, word)) = word(s) {
            self.emit(Inst::Word(length, shift, word))?;
        } else {
            self.strs.push(s.into());
            self.emit(Inst::Str((self.strs.len() - 1) as u32))?;
        }
        Ok(())
    }

    fn emit_node(&mut self, p: &Node, place: Place, depth: u32) -> Result<(), LpErr> {
        if too_deep_at(depth) {
            return Err(LpErr::Text("pattern too complex"));
        }
        match p {
            Node::True => {}
            Node::False => {
                self.emit(Inst::Fail)?;
            }
            Node::Any(1) => {
                self.emit(Inst::Any)?;
            }
            Node::Any(n) => {
                self.emit(Inst::AnyN(*n))?;
            }
            Node::Set(s) => self.gen_set(*s, place.tested)?,
            Node::UtfRange(lo, hi) => {
                let (low, high) = tree::utf_bounds(*lo, *hi).unwrap_or((1, 0));
                self.emit(Inst::UtfRange(low, high))?;
            }
            Node::Str(s) => self.gen_literal(s)?,
            Node::Seq(..) => self.gen_seq(p, place, depth)?,
            Node::Choice(..) => self.gen_choice(p, place, depth)?,
            Node::Rep(b) => self.gen_rep(b, place, depth)?,
            Node::RepMax(b, n) => self.gen_rep_max(b, *n, place, depth)?,
            Node::Not(b) => {
                let (f, empty) = self.first(&[b], CharSet::FULL)?;
                let test = self.emit_test_unless(f, empty)?;
                if self.headfail(b) {
                    self.emit(Inst::Fail)?;
                } else if let Some(inst) = try_literal(b) {
                    let at = self.emit(inst)?;
                    self.emit(Inst::Fail)?;
                    self.patch_here(at);
                } else {
                    let choice = self.emit(Inst::Choice(0))?;
                    self.emit_node(b, Place::ANY, depth + 1)?;
                    self.emit(Inst::FailTwice)?;
                    self.patch_here(choice);
                }
                if let Some(t) = test {
                    self.patch_here(t);
                }
            }
            Node::And(b) => {
                let inner = Place::after_test(place.tested, CharSet::FULL);
                let len = self.fixed_len(b)?.filter(|&n| n <= tree::MAX_BEHIND);
                if let Some(n) = len
                    && !tree::has_captures(b, self.grammar(), &mut Vec::new(), 0)?
                {
                    self.emit_node(b, inner, depth + 1)?;
                    if n > 0 {
                        self.emit(Inst::Behind(n))?;
                    }
                } else {
                    let c = self.emit(Inst::Choice(0))?;
                    self.emit_node(b, inner, depth + 1)?;
                    let bc = self.emit(Inst::BackCommit(0))?;
                    self.patch_here(c);
                    self.emit(Inst::Fail)?;
                    self.patch_here(bc);
                }
            }
            // The fixed length brings the position back.
            Node::Behind(b, n) => {
                if *n > 0 {
                    self.emit(Inst::Behind(*n))?;
                }
                self.emit_node(b, Place::ANY, depth + 1)?;
            }
            Node::Capture(..) => {
                let mut child = p;
                let mut closes = Vec::new();
                let mut inner = Place {
                    reuse: false,
                    ..place
                };
                while let Node::Capture(cap, next) = child {
                    self.caps.push(cap.clone());
                    let def = (self.caps.len() - 1) as u32;
                    let close = if matches!(cap, Cap::RunTime(_)) {
                        self.emit(Inst::OpenCap(def))?;
                        inner.follow = CharSet::FULL;
                        Inst::CloseRunTime
                    } else if !tree::has_local_captures(next, 0)
                        && let Some(len) = tree::fixed_len(next, None, &mut Vec::new(), 0)?
                    {
                        Inst::FullCap(def, len)
                    } else {
                        self.emit(Inst::OpenCap(def))?;
                        Inst::CloseCap
                    };
                    closes.push(close);
                    child = next;
                }
                self.emit_node(child, inner, depth + 1)?;
                for close in closes.into_iter().rev() {
                    self.emit(close)?;
                }
            }
            Node::Open(key) => return Err(LpErr::OpenCall(*key)),
            Node::Call(i) => {
                let at = self.emit(Inst::Call(0))?;
                if let Some(g) = self.grams.last_mut() {
                    g.calls.push((at, *i));
                }
            }
            Node::Grammar(g) => self.gen_grammar(g, depth)?,
        }
        Ok(())
    }

    fn gen_seq(&mut self, p: &Node, place: Place, depth: u32) -> Result<(), LpErr> {
        let mut items = Vec::new();
        tree::flatten_seq(p, &mut items);
        let mut tested = place.tested;
        let mut rest = &items[..];
        while let [it, after @ ..] = rest {
            let (count, literal) = tree::literal_run(rest);
            if count > 1 {
                self.gen_literal(&literal)?;
                tested = None;
                rest = &rest[count..];
                continue;
            }
            rest = after;
            if rest.is_empty() {
                return self.emit_node(it, Place { tested, ..place }, depth + 1);
            }
            let follow = if tree::needs_follow(it) {
                self.first(rest, place.follow)?.0
            } else {
                CharSet::FULL
            };
            self.emit_node(it, Place::after_test(tested, follow), depth + 1)?;
            if tested.is_some() && self.fixed_len(it)? != Some(0) {
                tested = None;
            }
        }
        Ok(())
    }

    fn gen_choice(&mut self, p: &Node, place: Place, depth: u32) -> Result<(), LpErr> {
        let mut alts = Vec::new();
        tree::flatten_choice(p, &mut alts);
        self.gen_alternatives(&alts, place, depth)
    }

    fn gen_alternatives(&mut self, alts: &[&Node], place: Place, depth: u32) -> Result<(), LpErr> {
        let Some((last, alts)) = alts.split_last() else {
            return Ok(());
        };
        // First set of the alternatives after each one.
        let mut later = vec![self.first(&[last], place.follow)?.0; alts.len()];
        for k in (1..alts.len()).rev() {
            let (f, _) = self.first(&[alts[k]], place.follow)?;
            later[k - 1] = later[k].union(&f);
        }
        let mut ends = Vec::new();
        for (k, a) in alts.iter().enumerate() {
            let last_is_empty = k + 1 == alts.len() && matches!(last, Node::True);
            let (f, empty) = self.first(&[a], CharSet::FULL)?;
            if self.headfail(a) || (!empty && f.disjoint(&later[k])) {
                let t = self.emit_test(f)?;
                self.emit_node(a, Place::after_test(Some(f), place.follow), depth + 1)?;
                if !last_is_empty {
                    ends.push(self.emit(Inst::Jmp(0))?);
                }
                self.patch_here(t);
            } else if place.reuse && last_is_empty {
                let next = self.here() + 1;
                self.emit(Inst::PartialCommit(next))?;
                let inner = Place {
                    reuse: true,
                    ..Place::ANY
                };
                self.emit_node(a, inner, depth + 1)?;
            } else {
                let test = self.emit_test_unless(f, empty)?;
                if let Some(test) = test
                    && let Some(inst) = try_literal(a)
                {
                    let at = self.emit(inst)?;
                    ends.push(self.emit(Inst::Jmp(0))?);
                    self.patch_here(at);
                    self.patch_here(test);
                    continue;
                }
                let choice = self.emit(Inst::Choice(0))?;
                let inner = Place {
                    reuse: last_is_empty,
                    ..Place::after_test(test.map(|_| f), CharSet::FULL)
                };
                self.emit_node(a, inner, depth + 1)?;
                ends.push(self.emit(Inst::Commit(0))?);
                self.patch_here(choice);
                if let Some(t) = test {
                    self.patch_here(t);
                }
            }
        }
        let place = Place {
            tested: None,
            ..place
        };
        self.emit_node(last, place, depth + 1)?;
        for e in ends {
            self.patch_here(e);
        }
        Ok(())
    }

    /// `b^0`.
    fn gen_rep(&mut self, b: &Node, place: Place, depth: u32) -> Result<(), LpErr> {
        if let Some(s) = tree::as_charset(b) {
            if s != CharSet::EMPTY {
                let i = self.set_index(s);
                self.emit(Inst::Span(i))?;
            }
            return Ok(());
        }
        let (f, empty) = self.first(&[b], CharSet::FULL)?;
        if self.headfail(b) || (!empty && f.disjoint(&place.follow)) {
            // A failure in the body would only lead to one after the loop.
            let test = self.emit_test(f)?;
            self.emit_node(b, Place::after_test(Some(f), CharSet::FULL), depth + 1)?;
            self.emit(Inst::Jmp(test as u32))?;
            self.patch_here(test);
            return Ok(());
        }
        let test = self.emit_test_unless(f, empty)?;
        let body = self.here() + 1;
        let choice = if place.reuse {
            self.emit(Inst::PartialCommit(body))?;
            None
        } else {
            Some(self.emit(Inst::Choice(0))?)
        };
        self.emit_node(b, Place::ANY, depth + 1)?;
        self.emit(Inst::PartialCommit(body))?;
        for at in [choice, test].into_iter().flatten() {
            self.patch_here(at);
        }
        Ok(())
    }

    /// `b^-n`: the code of `(b (b ... + "") + "")`.
    fn gen_rep_max(&mut self, b: &P, n: u32, place: Place, depth: u32) -> Result<(), LpErr> {
        if n as usize > MAX_CODE {
            return Err(LpErr::Text("pattern too big"));
        }
        // Choices associate to the right, so in the innermost `b + ""` the
        // alternatives of `b` and the empty one form one choice.
        let innermost = tree::optional_alternatives(b);
        let innermost: Vec<&Node> = innermost.iter().map(|p| &**p).collect();
        let one_choice = innermost.len() > 2;
        if one_choice && n == 1 {
            return self.gen_alternatives(&innermost, place, depth);
        }
        let (f, empty) = self.first(&[b], CharSet::FULL)?;
        if self.headfail(b) || (!empty && f.disjoint(&place.follow)) {
            // What may follow a `b`, by the number of `b`s after it as far as
            // that makes a difference.
            let mut follows = vec![place.follow];
            while follows.len() < n as usize {
                let last = follows[follows.len() - 1];
                let next = self.first(&[b], last)?.0.union(&place.follow);
                if next == last {
                    break;
                }
                follows.push(next);
            }
            let mut tests = Vec::new();
            for k in 0..n {
                if one_choice && k + 1 == n {
                    let last = Place::after_test(None, place.follow);
                    self.gen_alternatives(&innermost, last, depth)?;
                    break;
                }
                let t = self.emit_test(f)?;
                tests.push(t);
                let follow = follows[follows.len().min((n - k) as usize) - 1];
                self.emit_node(b, Place::after_test(Some(f), follow), depth + 1)?;
            }
            for t in tests {
                self.patch_here(t);
            }
            return Ok(());
        }
        let (test, choice) = if place.reuse {
            let next = self.here() + 1;
            self.emit(Inst::PartialCommit(next))?;
            (None, None)
        } else {
            let test = self.emit_test_unless(f, empty)?;
            (test, Some(self.emit(Inst::Choice(0))?))
        };
        for k in 0..n {
            if one_choice && k + 1 == n {
                let last = Place {
                    reuse: true,
                    ..Place::ANY
                };
                self.gen_alternatives(&innermost, last, depth)?;
                break;
            }
            if k > 0 {
                let next = self.here() + 1;
                self.emit(Inst::PartialCommit(next))?;
            }
            // The last `b` ends the pattern, so it may reuse the choice point.
            let inner = Place {
                reuse: k + 1 == n,
                tested: if k == 0 { test.map(|_| f) } else { None },
                follow: CharSet::FULL,
            };
            self.emit_node(b, inner, depth + 1)?;
        }
        if let Some(choice) = choice {
            let end = self.here() + 1;
            self.emit(Inst::Commit(end))?;
            self.patch_here(choice);
        }
        if let Some(t) = test {
            self.patch_here(t);
        }
        Ok(())
    }

    fn gen_grammar(&mut self, g: &Rc<Grammar>, depth: u32) -> Result<(), LpErr> {
        self.grams.push(GramCtx {
            addr: vec![0; g.rules.len()],
            calls: Vec::new(),
        });
        self.firsts.push(FirstCtx::new(Some(g.clone())));
        let call = self.emit(Inst::Call(0))?;
        let jmp = self.emit(Inst::Jmp(0))?;
        for (i, r) in g.rules.iter().enumerate() {
            let h = self.here();
            if let Some(ctx) = self.grams.last_mut() {
                ctx.addr[i] = h;
            }
            self.emit_node(&r.body, Place::ANY, depth + 1)?;
            let end = self.emit(Inst::Ret)?;
            self.rules.push((h, end as u32));
        }
        self.patch_here(jmp);
        self.firsts.pop();
        let ctx = self.grams.pop().unwrap_or(GramCtx {
            addr: vec![0],
            calls: Vec::new(),
        });
        set_target(&mut self.code[call], ctx.addr[0]);
        for (at, rule) in ctx.calls {
            let rule = ctx.addr[rule as usize];
            let next = final_target(&self.code, at as u32 + 1);
            self.code[at] = match self.code[next as usize] {
                Inst::Ret => Inst::Jmp(rule),
                _ => Inst::Call(rule),
            };
        }
        Ok(())
    }
}
