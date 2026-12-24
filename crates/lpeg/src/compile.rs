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

use std::rc::Rc;

use mlua::Lua;

use super::LpErr;
use super::tree::{self, Cap, CharSet, FirstCtx, Grammar, Node, P, too_deep_at};

/// Largest program the compiler produces.
const MAX_CODE: usize = 1 << 26;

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
    /// Push a choice point resuming at the target.
    Choice(u32),
    /// Jump.
    Jmp(u32),
    /// Call a rule.
    Call(u32),
    /// Drop the top choice point and jump.
    Commit(u32),
    /// Update the top choice point to the current state and jump.
    PartialCommit(u32),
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
}

struct GramCtx {
    addr: Vec<u32>,
    calls: Vec<(usize, u32)>,
}

struct Gen<'a> {
    lua: &'a Lua,
    code: Vec<Inst>,
    sets: Vec<CharSet>,
    strs: Vec<Rc<[u8]>>,
    caps: Vec<Cap>,
    grams: Vec<GramCtx>,
    firsts: Vec<FirstCtx>,
}

/// Compiles a pattern tree.
pub(crate) fn compile(lua: &Lua, p: &Node) -> Result<Program, LpErr> {
    let mut g = Gen {
        lua,
        code: Vec::new(),
        sets: Vec::new(),
        strs: Vec::new(),
        caps: Vec::new(),
        grams: Vec::new(),
        firsts: vec![FirstCtx::new(None)],
    };
    g.emit_node(p, Place::ANY, 0)?;
    g.emit(Inst::End)?;
    let mut code = g.code;
    optimize(&mut code);
    Ok(Program {
        code,
        sets: g.sets,
        strs: g.strs,
        caps: g.caps,
    })
}

fn target(i: &Inst) -> Option<u32> {
    match *i {
        Inst::TestAny(t)
        | Inst::TestChar(_, t)
        | Inst::TestSet(_, t)
        | Inst::Choice(t)
        | Inst::Jmp(t)
        | Inst::Call(t)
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
        | Inst::Choice(x)
        | Inst::Jmp(x)
        | Inst::Call(x)
        | Inst::Commit(x)
        | Inst::PartialCommit(x)
        | Inst::BackCommit(x) => *x = t,
        _ => {}
    }
}

/// Where a chain of jumps starting at `t` ends.
fn final_target(code: &[Inst], mut t: u32) -> u32 {
    for _ in 0..100 {
        match code[t as usize] {
            Inst::Jmp(u) if u != t => t = u,
            _ => break,
        }
    }
    t
}

/// Jump threading: a jump to an instruction that itself goes elsewhere
/// becomes that instruction.
fn optimize(code: &mut [Inst]) {
    for pc in 0..code.len() {
        let Some(t) = target(&code[pc]) else { continue };
        let t = final_target(code, t);
        set_target(&mut code[pc], t);
        if !matches!(code[pc], Inst::Jmp(_)) {
            continue;
        }
        let mut there = code[t as usize];
        match there {
            Inst::Ret | Inst::Fail | Inst::FailTwice | Inst::End => code[pc] = there,
            Inst::Commit(u) | Inst::PartialCommit(u) | Inst::BackCommit(u) => {
                set_target(&mut there, final_target(code, u));
                code[pc] = there;
            }
            _ => {}
        }
    }
}

/// What a pattern is compiled for.
#[derive(Clone, Copy)]
struct Place {
    /// The choice point on top of the stack may be reused: nothing after the
    /// pattern needs the state it holds.
    reuse: bool,
    /// The test that succeeded on the character the pattern starts at.
    tested: Option<usize>,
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

    fn after_test(tested: Option<usize>, follow: CharSet) -> Place {
        Place {
            reuse: false,
            tested,
            follow,
        }
    }
}

impl Gen<'_> {
    fn here(&self) -> u32 {
        self.code.len() as u32
    }

    fn emit(&mut self, i: Inst) -> Result<usize, LpErr> {
        if self.code.len() >= MAX_CODE {
            return Err(LpErr::Msg("pattern too big".into()));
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
    /// character is in `s`.
    fn emit_test(&mut self, s: CharSet) -> Result<usize, LpErr> {
        let i = if s.is_full() {
            Inst::TestAny(0)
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

    fn gen_set(&mut self, s: CharSet, tested: Option<usize>) -> Result<(), LpErr> {
        let i = if s.is_full() {
            Inst::Any
        } else if s == CharSet::EMPTY {
            Inst::Fail
        } else if let Some(c) = s.single_char() {
            match tested.map(|t| self.code[t]) {
                Some(Inst::TestChar(known, _)) if known == c => Inst::Any,
                _ => Inst::Char(c),
            }
        } else {
            let set = self.set_index(s);
            match tested.map(|t| self.code[t]) {
                Some(Inst::TestSet(known, _)) if known == set => Inst::Any,
                _ => Inst::Set(set),
            }
        };
        self.emit(i)?;
        Ok(())
    }

    /// The characters `s` one after the other.
    fn gen_literal(&mut self, s: &[u8]) -> Result<(), LpErr> {
        let mut word = [0; 8];
        if let Some(start) = word.get_mut(..s.len()) {
            start.copy_from_slice(s);
            self.emit(Inst::Word(s.len() as u8, 64 - 8 * s.len() as u8, word))?;
        } else {
            self.strs.push(s.into());
            self.emit(Inst::Str((self.strs.len() - 1) as u32))?;
        }
        Ok(())
    }

    fn emit_node(&mut self, p: &Node, place: Place, depth: u32) -> Result<(), LpErr> {
        if too_deep_at(depth) {
            return Err(LpErr::Msg("pattern too complex".into()));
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
                self.emit(Inst::UtfRange(*lo, *hi))?;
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
            Node::Open(k) => {
                let name = super::rule_name(self.lua, &k.get(self.lua)?);
                return Err(LpErr::Msg(format!("rule '{name}' used outside a grammar")));
            }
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
                self.emit_node(a, Place::after_test(Some(t), place.follow), depth + 1)?;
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
                let choice = self.emit(Inst::Choice(0))?;
                let inner = Place {
                    reuse: last_is_empty,
                    ..Place::after_test(test, CharSet::FULL)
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
            let i = self.set_index(s);
            self.emit(Inst::Span(i))?;
            return Ok(());
        }
        let (f, empty) = self.first(&[b], CharSet::FULL)?;
        if self.headfail(b) || (!empty && f.disjoint(&place.follow)) {
            // A failure in the body would only lead to one after the loop.
            let test = self.emit_test(f)?;
            self.emit_node(b, Place::after_test(Some(test), CharSet::FULL), depth + 1)?;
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
            return Err(LpErr::Msg("pattern too big".into()));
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
            // `b` needs a character, so what follows it (`b` again or what
            // follows the repetition) is the same for all but the last.
            let more = f.union(&place.follow);
            let mut tests = Vec::new();
            for k in 0..n {
                if one_choice && k + 1 == n {
                    let last = Place::after_test(None, place.follow);
                    self.gen_alternatives(&innermost, last, depth)?;
                    break;
                }
                let t = self.emit_test(f)?;
                tests.push(t);
                let follow = if k + 1 < n { more } else { place.follow };
                self.emit_node(b, Place::after_test(Some(t), follow), depth + 1)?;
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
                tested: if k == 0 { test } else { None },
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
            self.emit(Inst::Ret)?;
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
