//! Pattern trees and their static analyses.
//!
//! A pattern is an immutable tree of [`Node`]s shared through `Rc`, so
//! combining patterns never copies their operands. Sequences and choices
//! are binary nodes; scripts build long chains of them (`p = p * x` in a
//! loop), so every analysis walks those spines iteratively and recurses only
//! into the other node kinds. That recursion is bounded by [`MAX_DEPTH`] and by a
//! limit on stack usage.
//!
//! The analyses follow the definitions of the LPeg paper (Ierusalimschy,
//! *A Text Pattern-Matching Tool based on Parsing Expression Grammars*,
//! 2009): whether a pattern can succeed without consuming input
//! ([`nullable`]), whether it can fail ([`nofail`]), whether it can only fail
//! on its first character ([`headfail`]), the set of characters that can
//! start a match ([`first`]) and the length of the strings it matches when
//! that length is fixed ([`fixed_len`]).

use std::collections::HashMap;
use std::rc::Rc;

use mlua::{Lua, Table, Value};

use super::constant::Constant;

use super::LpErr;

/// Maximum nesting of non-sequence, non-choice nodes (plus rule calls)
/// that the recursive algorithms accept. The stack guard
/// ([`crate::stack_ok`]) usually stops them earlier.
pub(crate) const MAX_DEPTH: u32 = 10_000;

/// Whether a recursive algorithm at nesting `depth` must give up.
pub(crate) fn too_deep_at(depth: u32) -> bool {
    depth > MAX_DEPTH || !super::stack_ok()
}

/// Maximum number of rules in a grammar.
pub(crate) const MAX_RULES: usize = 1000;

/// Maximum length of a look-behind pattern.
pub(crate) const MAX_BEHIND: u32 = 255;

/// A shared pattern tree.
pub(crate) type P = Rc<Node>;

/// A set of bytes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct CharSet(pub [u64; 4]);

impl CharSet {
    pub const EMPTY: CharSet = CharSet([0; 4]);
    pub const FULL: CharSet = CharSet([u64::MAX; 4]);

    pub fn single(c: u8) -> CharSet {
        let mut s = CharSet::EMPTY;
        s.insert(c);
        s
    }

    pub fn range(lo: u8, hi: u8) -> CharSet {
        let mut s = CharSet::EMPTY;
        for c in lo..=hi {
            s.insert(c);
        }
        s
    }

    #[inline(always)]
    pub fn has(&self, c: u8) -> bool {
        (self.0[(c >> 6) as usize] >> (c & 63)) & 1 != 0
    }

    pub fn insert(&mut self, c: u8) {
        self.0[(c >> 6) as usize] |= 1 << (c & 63);
    }

    pub fn union(&self, o: &CharSet) -> CharSet {
        let mut r = *self;
        for i in 0..4 {
            r.0[i] |= o.0[i];
        }
        r
    }

    pub fn minus(&self, o: &CharSet) -> CharSet {
        let mut r = *self;
        for i in 0..4 {
            r.0[i] &= !o.0[i];
        }
        r
    }

    pub fn intersect(&self, o: &CharSet) -> CharSet {
        let mut r = *self;
        for i in 0..4 {
            r.0[i] &= o.0[i];
        }
        r
    }

    pub fn complement(&self) -> CharSet {
        CharSet::FULL.minus(self)
    }

    pub fn disjoint(&self, o: &CharSet) -> bool {
        (0..4).all(|i| self.0[i] & o.0[i] == 0)
    }

    pub fn for_each(&self, mut f: impl FnMut(u8)) {
        for (i, mut word) in self.0.into_iter().enumerate() {
            while word != 0 {
                f((i as u32 * 64 + word.trailing_zeros()) as u8);
                word &= word - 1;
            }
        }
    }

    pub fn count(&self) -> u32 {
        self.0.iter().map(|w| w.count_ones()).sum()
    }

    pub fn is_full(&self) -> bool {
        *self == CharSet::FULL
    }

    /// The only element, if the set has exactly one.
    pub fn single_char(&self) -> Option<u8> {
        let word = self.0.iter().position(|&w| w != 0)?;
        (self.count() == 1).then(|| (word as u32 * 64 + self.0[word].trailing_zeros()) as u8)
    }
}

/// Capture kinds, with their data.
#[derive(Clone)]
pub(crate) enum Cap {
    /// `lpeg.C`: the matched substring, then the nested values.
    Simple,
    /// `lpeg.Cp`.
    Position,
    /// `lpeg.Cc` with at least one value.
    Const(Rc<[Constant]>),
    /// `lpeg.Carg(n)`, 1-based.
    Arg(u32),
    /// `lpeg.Cb(key)`.
    Back(Constant),
    /// `lpeg.Cg`, anonymous (`None`) or named.
    Group(Option<Constant>),
    /// `lpeg.Ct`.
    Table,
    /// `lpeg.Cs`.
    Subst,
    /// `lpeg.Cf` with its function.
    Fold(Constant),
    Accumulator(Constant),
    /// `patt / n`.
    Num(u32),
    /// `patt / "string"`.
    Str(Rc<[u8]>),
    /// `patt / table`.
    Query(Constant),
    /// `patt / function`.
    Func(Constant),
    /// `lpeg.Cmt` with its function (evaluated during the match).
    RunTime(Constant),
}

impl Cap {
    /// [`Constant::settle`] for all values of the capture.
    pub fn settle_constants(
        &mut self,
        lua: &Lua,
        environment: &Table,
        slot: &mut i32,
    ) -> mlua::Result<()> {
        match self {
            Cap::Const(values) => {
                let mut settled = values.to_vec();
                for value in &mut settled {
                    value.settle(lua, environment, slot)?;
                }
                *values = settled.into();
                Ok(())
            }
            Cap::Back(value)
            | Cap::Group(Some(value))
            | Cap::Fold(value)
            | Cap::Accumulator(value)
            | Cap::Query(value)
            | Cap::Func(value)
            | Cap::RunTime(value) => value.settle(lua, environment, slot),
            Cap::Simple
            | Cap::Position
            | Cap::Arg(_)
            | Cap::Group(None)
            | Cap::Table
            | Cap::Subst
            | Cap::Num(_)
            | Cap::Str(_) => Ok(()),
        }
    }
}

/// A pattern tree node.
pub(crate) enum Node {
    /// Always succeeds without consuming input.
    True,
    /// Always fails.
    False,
    /// Exactly `n >= 1` characters.
    Any(u32),
    /// One character of the set, which is not empty.
    Set(CharSet),
    UtfRange(u32, u32),
    /// A literal of at least two bytes.
    Str(Rc<[u8]>),
    /// `a * b`.
    Seq(P, P),
    /// `a + b` (ordered choice).
    Choice(P, P),
    /// `p^0` (possessive).
    Rep(P),
    /// `p^-n` with `n >= 1`.
    RepMax(P, u32),
    /// `-p`.
    Not(P),
    /// `#p`.
    And(P),
    /// `lpeg.B(p)`, with the fixed length of `p`.
    Behind(P, u32),
    /// A capture around a pattern.
    Capture(Cap, P),
    /// `lpeg.V(key)` not yet bound to a grammar.
    Open(Constant),
    /// A call to rule `n` of the innermost enclosing grammar.
    Call(u32),
    /// A closed grammar.
    Grammar(Rc<Grammar>),
}

/// A grammar: rule 0 is the initial rule.
pub(crate) struct Grammar {
    pub rules: Vec<Rule>,
    pub keys: Vec<Constant>,
    /// Whether each rule can match the empty string.
    pub nullable: Vec<bool>,
}

/// A grammar rule.
pub(crate) struct Rule {
    pub body: P,
}

fn too_deep() -> LpErr {
    LpErr::Msg("pattern too complex".into())
}

/// Appends the operands of a chain of sequences (in order) to `out`.
pub(crate) fn flatten_seq<'a>(p: &'a Node, out: &mut Vec<&'a Node>) {
    let mut stack = vec![p];
    while let Some(n) = stack.pop() {
        if let Node::Seq(a, b) = n {
            stack.push(b);
            stack.push(a);
        } else {
            out.push(n);
        }
    }
}

/// How many of the first `items` match given characters, and these.
pub(crate) fn literal_run(items: &[&Node]) -> (usize, Vec<u8>) {
    let mut literal = Vec::new();
    let mut count = 0;
    for item in items {
        match item {
            Node::Str(s) => literal.extend_from_slice(s),
            Node::Set(s) if let Some(c) = s.single_char() => literal.push(c),
            _ => break,
        }
        count += 1;
    }
    (count, literal)
}

/// Appends the alternatives of a chain of choices (in order) to `out`.
pub(crate) fn flatten_choice<'a>(p: &'a Node, out: &mut Vec<&'a Node>) {
    let mut stack = vec![p];
    while let Some(n) = stack.pop() {
        if let Node::Choice(a, b) = n {
            stack.push(b);
            stack.push(a);
        } else {
            out.push(n);
        }
    }
}

/// The alternatives of `p + ""`, in order: the choices at the head of `p`,
/// also those inside `^-n`, are part of the same chain.
pub(crate) fn optional_alternatives(p: &P) -> Vec<P> {
    let mut out = Vec::new();
    let mut stack = vec![Rc::new(Node::True), p.clone()];
    while let Some(p) = stack.pop() {
        match &*p {
            Node::Choice(a, b) => stack.extend([b.clone(), a.clone()]),
            Node::RepMax(b, 1) => stack.extend([Rc::new(Node::True), b.clone()]),
            Node::RepMax(b, n) => {
                let rest = Rc::new(Node::RepMax(b.clone(), n - 1));
                out.push(Rc::new(Node::Seq(b.clone(), rest)));
                out.push(Rc::new(Node::True));
            }
            _ => out.push(p),
        }
    }
    out
}

// ---------------------------------------------------------------------
// Constructors with the algebraic simplifications LPeg documents.

/// The set matched by a single-character pattern. The pattern that always
/// fails counts as one, with the empty set.
pub(crate) fn as_charset(p: &Node) -> Option<CharSet> {
    match p {
        Node::Set(s) => Some(*s),
        Node::Any(1) => Some(CharSet::FULL),
        Node::False => Some(CharSet::EMPTY),
        _ => None,
    }
}

/// `a * b`.
pub(crate) fn seq(a: P, b: P) -> P {
    match (&*a, &*b) {
        (Node::False, _) => a,
        (Node::True, _) => b,
        (_, Node::True) => a,
        _ => Rc::new(Node::Seq(a, b)),
    }
}

/// `a + b`. When `a` cannot fail, `b` is unreachable and LPeg drops it
/// (observable through `lpeg.B` and grammar checks).
pub(crate) fn choice(a: P, b: P) -> P {
    if let (Some(x), Some(y)) = (as_charset(&a), as_charset(&b)) {
        return set_node(x.union(&y));
    }
    if nofail(&a, 0) {
        return a;
    }
    match (&*a, &*b) {
        (Node::False, _) => b,
        (_, Node::False) => a,
        _ => Rc::new(Node::Choice(a, b)),
    }
}

/// A one-character pattern. The one of the empty set is `false`, so no
/// [`Node::Set`] is empty.
pub(crate) fn set_node(s: CharSet) -> P {
    if s.is_full() {
        Rc::new(Node::Any(1))
    } else if s == CharSet::EMPTY {
        Rc::new(Node::False)
    } else {
        Rc::new(Node::Set(s))
    }
}

/// `a - b`.
pub(crate) fn diff(a: P, b: P) -> P {
    if let (Some(x), Some(y)) = (as_charset(&a), as_charset(&b)) {
        return set_node(x.minus(&y));
    }
    Rc::new(Node::Seq(Rc::new(Node::Not(b)), a))
}

/// The pattern for `lpeg.P(n)`.
pub(crate) fn any_n(n: i64) -> P {
    if n == 0 {
        Rc::new(Node::True)
    } else if n > 0 {
        Rc::new(Node::Any(n as u32))
    } else {
        let m = n.unsigned_abs().min(u32::MAX as u64) as u32;
        Rc::new(Node::Not(Rc::new(Node::Any(m))))
    }
}

/// The pattern for a literal string.
pub(crate) fn literal(s: &[u8]) -> P {
    match s.len() {
        0 => Rc::new(Node::True),
        1 => Rc::new(Node::Set(CharSet::single(s[0]))),
        _ => Rc::new(Node::Str(s.into())),
    }
}

/// `p^n`: at least `n` repetitions when `n >= 0`, at most `-n` otherwise.
pub(crate) fn repeat(p: P, n: i64) -> Result<P, LpErr> {
    if n >= 0 {
        if nullable(&p, &[], 0)? {
            return Err(LpErr::Msg("loop body may accept empty string".into()));
        }
        let mut r = Rc::new(Node::Rep(p.clone()));
        // The sequence as it is, not simplified as `*` simplifies it
        // (observed: lpeg.B(P(false)^1) has no fixed length in LPeg).
        for _ in 0..n {
            r = Rc::new(Node::Seq(p.clone(), r));
        }
        Ok(r)
    } else {
        let m = n.unsigned_abs().min(u32::MAX as u64) as u32;
        Ok(Rc::new(Node::RepMax(p, m)))
    }
}

// ---------------------------------------------------------------------
// Analyses.

/// Whether `p` can succeed without consuming input. `rules` gives the
/// answer for calls into the enclosing grammar. Open references count as
/// non-nullable (they are checked again when their grammar is built).
pub(crate) fn nullable(p: &Node, rules: &[bool], depth: u32) -> Result<bool, LpErr> {
    if too_deep_at(depth) {
        return Err(too_deep());
    }
    Ok(match p {
        Node::True => true,
        Node::False | Node::Any(_) | Node::Set(_) | Node::UtfRange(..) | Node::Str(_) => false,
        Node::Seq(..) => {
            let mut items = Vec::new();
            flatten_seq(p, &mut items);
            for it in items {
                if !nullable(it, rules, depth + 1)? {
                    return Ok(false);
                }
            }
            true
        }
        Node::Choice(..) => {
            let mut items = Vec::new();
            flatten_choice(p, &mut items);
            for it in items {
                if nullable(it, rules, depth + 1)? {
                    return Ok(true);
                }
            }
            false
        }
        Node::Rep(_) | Node::RepMax(..) | Node::Not(_) | Node::And(_) | Node::Behind(..) => true,
        Node::Capture(_, b) => nullable(b, rules, depth + 1)?,
        Node::Open(_) => false,
        Node::Call(i) => rules.get(*i as usize).copied().unwrap_or(false),
        Node::Grammar(g) => g.nullable[0],
    })
}

/// Whether `p` can never fail (conservatively, outside of grammars).
pub(crate) fn nofail(p: &Node, depth: u32) -> bool {
    nofail_in(p, None, &mut Vec::new(), depth)
}

/// Whether `p` can never fail; calls refer to rules of `g`.
fn nofail_in(p: &Node, g: Option<&Grammar>, visiting: &mut Vec<u32>, depth: u32) -> bool {
    if too_deep_at(depth) {
        return false;
    }
    match p {
        Node::True | Node::Rep(_) | Node::RepMax(..) => true,
        Node::Seq(..) => {
            let mut items = Vec::new();
            flatten_seq(p, &mut items);
            items.iter().all(|it| nofail_in(it, g, visiting, depth + 1))
        }
        Node::Choice(..) => {
            let mut items = Vec::new();
            flatten_choice(p, &mut items);
            items.iter().any(|it| nofail_in(it, g, visiting, depth + 1))
        }
        Node::And(b) => nofail_in(b, g, visiting, depth + 1),
        Node::Capture(Cap::RunTime(_), _) => false,
        Node::Capture(_, b) => nofail_in(b, g, visiting, depth + 1),
        Node::Call(i) => {
            let Some(g) = g else { return false };
            if visiting.contains(i) {
                return false;
            }
            visiting.push(*i);
            let r = nofail_in(&g.rules[*i as usize].body, Some(g), visiting, depth + 1);
            visiting.pop();
            r
        }
        Node::Grammar(gr) => nofail_in(&gr.rules[0].body, Some(gr), &mut Vec::new(), depth + 1),
        _ => false,
    }
}

/// Whether `p` can fail only on its first character (so that a test of
/// that character decides failure).
/// Calls refer to the rules of `g` (a call is as its rule).
pub(crate) fn headfail_in(p: &Node, g: Option<&Grammar>, depth: u32) -> bool {
    headfail_rules(p, g, &mut Vec::new(), depth)
}

fn headfail_rules(p: &Node, g: Option<&Grammar>, visiting: &mut Vec<u32>, depth: u32) -> bool {
    if too_deep_at(depth) {
        return false;
    }
    match p {
        Node::Call(i) => {
            let Some(g) = g else { return false };
            if visiting.contains(i) {
                return false;
            }
            visiting.push(*i);
            let r = headfail_rules(&g.rules[*i as usize].body, Some(g), visiting, depth + 1);
            visiting.pop();
            r
        }
        Node::False | Node::Set(_) | Node::Any(1) => true,
        Node::Str(s) => s.len() == 1,
        Node::Seq(..) => {
            let mut items = Vec::new();
            flatten_seq(p, &mut items);
            headfail_rules(items[0], g, visiting, depth + 1)
                && items[1..]
                    .iter()
                    .all(|it| nofail_in(it, g, &mut Vec::new(), depth + 1))
        }
        Node::Choice(..) => {
            let mut items = Vec::new();
            flatten_choice(p, &mut items);
            items
                .iter()
                .all(|it| headfail_rules(it, g, visiting, depth + 1))
        }
        Node::Capture(Cap::RunTime(_), _) => false,
        Node::Capture(_, b) | Node::And(b) => headfail_rules(b, g, visiting, depth + 1),
        Node::Grammar(gr) => {
            headfail_rules(&gr.rules[0].body, Some(gr), &mut Vec::new(), depth + 1)
        }
        _ => false,
    }
}

/// How a pattern may succeed, for [`first`].
pub(crate) const NEEDS_CHAR: u8 = 0;
/// It may succeed without consuming input.
pub(crate) const MAY_BE_EMPTY: u8 = 1;
/// It may run a match-time capture without consuming input (with
/// [`MAY_BE_EMPTY`] or alone): no test of the character may come before it.
pub(crate) const RUNS_CODE: u8 = 2;

/// The first-character set of `p` when `follow` holds the characters that
/// may follow it: `(set, how)`. If `how` is [`NEEDS_CHAR`], `p` succeeds
/// only on a character in `set`; otherwise the set also holds what
/// `follow` lets through, and `how` says why it cannot decide. The rules are
/// those of LPeg 1.1: they decide how many backtrack entries a match needs
/// and which match-time captures a test skips.
pub(crate) fn first(
    p: &Node,
    follow: CharSet,
    ctx: &mut FirstCtx,
    depth: u32,
) -> Result<(CharSet, u8), LpErr> {
    if too_deep_at(depth) {
        return Err(too_deep());
    }
    Ok(match p {
        Node::True => (follow, MAY_BE_EMPTY),
        // The first bytes of the encodings of the range.
        Node::UtfRange(lo, hi) => (
            CharSet::range(utf8_first_byte(*lo), utf8_first_byte(*hi)),
            NEEDS_CHAR,
        ),
        Node::False => (CharSet::EMPTY, NEEDS_CHAR),
        Node::Any(_) => (CharSet::FULL, NEEDS_CHAR),
        Node::Set(s) => (*s, NEEDS_CHAR),
        Node::Str(s) => (CharSet::single(s[0]), NEEDS_CHAR),
        Node::Seq(..) => {
            let mut items = Vec::new();
            flatten_seq(p, &mut items);
            seq_first(&items, follow, ctx, depth + 1)?
        }
        Node::Choice(..) => {
            let mut items = Vec::new();
            flatten_choice(p, &mut items);
            let mut acc = (CharSet::EMPTY, NEEDS_CHAR);
            for it in items {
                let (s, e) = first(it, follow, ctx, depth + 1)?;
                acc = (acc.0.union(&s), acc.1 | e);
            }
            acc
        }
        Node::Rep(b) => {
            let (s, _) = first(b, follow, ctx, depth + 1)?;
            (s.union(&follow), MAY_BE_EMPTY)
        }
        // `(p (p ... + "") + "")`: what follows each `p` is the rest.
        Node::RepMax(b, n) => {
            let mut rest = (follow, MAY_BE_EMPTY);
            for _ in 0..*n {
                let (s, e) = first(b, rest.0, ctx, depth + 1)?;
                let next = (s.union(&follow), MAY_BE_EMPTY | ((e | rest.1) & RUNS_CODE));
                if next == rest {
                    break;
                }
                rest = next;
            }
            rest
        }
        Node::Not(b) => match as_charset(b) {
            Some(s) => (s.complement(), MAY_BE_EMPTY),
            None => first_of_predicate(b, follow, ctx, depth)?,
        },
        // It may call rules inside `#` or `-`, whose length is 0.
        Node::Behind(b, _) => first_of_predicate(b, follow, ctx, depth)?,
        Node::And(b) => {
            let (s, e) = first(b, follow, ctx, depth + 1)?;
            (s.intersect(&follow), e)
        }
        Node::Capture(Cap::RunTime(_), b) => {
            let (s, e) = first(b, CharSet::FULL, ctx, depth + 1)?;
            (s, if e == NEEDS_CHAR { e } else { RUNS_CODE })
        }
        Node::Capture(_, b) => first(b, follow, ctx, depth + 1)?,
        Node::Open(_) => (CharSet::FULL, MAY_BE_EMPTY | RUNS_CODE),
        Node::Call(i) => ctx.rule_first(*i, follow, depth)?,
        Node::Grammar(g) => {
            let mut sub = FirstCtx::new(Some(g.clone()));
            first(&g.rules[0].body, follow, &mut sub, depth + 1)?
        }
    })
}

/// [`first`] of a predicate that tells nothing about the next character. Only
/// the match-time captures in its pattern `p` matter.
fn first_of_predicate(
    p: &Node,
    follow: CharSet,
    ctx: &mut FirstCtx,
    depth: u32,
) -> Result<(CharSet, u8), LpErr> {
    let (_, how) = first(p, follow, ctx, depth + 1)?;
    Ok((follow, MAY_BE_EMPTY | (how & RUNS_CODE)))
}

/// [`first`] of the sequence `items`.
pub(crate) fn seq_first(
    items: &[&Node],
    follow: CharSet,
    ctx: &mut FirstCtx,
    depth: u32,
) -> Result<(CharSet, u8), LpErr> {
    // What comes after an item that needs input has nothing to contribute
    // (and may call the rule this set is computed for).
    let mut end = 0;
    let mut acc = (follow, MAY_BE_EMPTY);
    for it in items {
        end += 1;
        if !nullable(it, ctx.nullable_rules(), depth)? {
            acc = first(it, CharSet::FULL, ctx, depth)?;
            end -= 1;
            break;
        }
    }
    for it in items[..end].iter().rev() {
        let (s, e) = first(it, acc.0, ctx, depth)?;
        let how = if e == NEEDS_CHAR {
            NEEDS_CHAR
        } else if (e | acc.1) & RUNS_CODE != 0 {
            RUNS_CODE
        } else {
            acc.1
        };
        acc = (s, how);
    }
    Ok(acc)
}

/// The first byte of the UTF-8 encoding of `c`.
fn utf8_first_byte(c: u32) -> u8 {
    let (lead, shift) = match c {
        0..=0x7f => (0, 0),
        0x80..=0x7ff => (0xc0, 6),
        0x800..=0xffff => (0xe0, 12),
        _ => (0xf0, 18),
    };
    lead | (c >> shift) as u8
}

/// Whether the code of `p` depends on the characters that may follow it.
pub(crate) fn needs_follow(p: &Node) -> bool {
    let mut p = p;
    loop {
        match p {
            Node::Choice(..) | Node::Rep(_) | Node::RepMax(..) => return true,
            Node::Capture(Cap::RunTime(_), _) => return false,
            Node::Capture(_, b) | Node::Seq(_, b) => p = b,
            _ => return false,
        }
    }
}

/// A rule's [`first`] for one follow set (None while being computed).
type FirstMemo = (CharSet, Option<(CharSet, u8)>);

/// Grammar context and memo for [`first`].
pub(crate) struct FirstCtx {
    pub(crate) grammar: Option<Rc<Grammar>>,
    memo: Vec<Vec<FirstMemo>>,
}

impl FirstCtx {
    pub fn new(grammar: Option<Rc<Grammar>>) -> FirstCtx {
        let n = grammar.as_ref().map_or(0, |g| g.rules.len());
        FirstCtx {
            grammar,
            memo: vec![Vec::new(); n],
        }
    }

    fn nullable_rules(&self) -> &[bool] {
        self.grammar.as_ref().map_or(&[], |g| &g.nullable)
    }

    fn rule_first(&mut self, i: u32, follow: CharSet, depth: u32) -> Result<(CharSet, u8), LpErr> {
        let i = i as usize;
        let Some(g) = self.grammar.clone() else {
            return Ok((CharSet::FULL, MAY_BE_EMPTY | RUNS_CODE));
        };
        let Some(memo) = self.memo.get(i) else {
            return Ok((CharSet::FULL, MAY_BE_EMPTY | RUNS_CODE));
        };
        match memo.iter().find(|(f, _)| *f == follow) {
            Some((_, Some(r))) => return Ok(*r),
            // Being computed (a rule reached again without input
            // consumed): undecided.
            Some((_, None)) => return Ok((CharSet::FULL, MAY_BE_EMPTY | RUNS_CODE)),
            None => {}
        }
        self.memo[i].push((follow, None));
        let r = first(&g.rules[i].body, follow, self, depth + 1);
        if let Some(slot) = self.memo[i].iter_mut().find(|(f, _)| *f == follow) {
            slot.1 = r.as_ref().ok().copied();
        }
        r
    }
}

/// The length of every string `p` matches, if it is fixed.
pub(crate) fn fixed_len(
    p: &Node,
    g: Option<&Grammar>,
    visiting: &mut Vec<u32>,
    depth: u32,
) -> Result<Option<u32>, LpErr> {
    if too_deep_at(depth) {
        return Err(too_deep());
    }
    Ok(match p {
        Node::True | Node::False | Node::Not(_) | Node::And(_) | Node::Behind(..) => Some(0),
        Node::Any(n) => Some(*n),
        Node::Set(_) => Some(1),
        Node::UtfRange(lo, hi) => {
            let width = |n| match n {
                0..=0x7f => 1,
                0x80..=0x7ff => 2,
                0x800..=0xffff => 3,
                _ => 4,
            };
            (width(*lo) == width(*hi)).then_some(width(*lo))
        }
        Node::Str(s) => Some(s.len() as u32),
        Node::Seq(..) => {
            let mut items = Vec::new();
            flatten_seq(p, &mut items);
            let mut total: u32 = 0;
            for it in items {
                match fixed_len(it, g, visiting, depth + 1)? {
                    Some(n) => total = total.saturating_add(n),
                    None => return Ok(None),
                }
            }
            Some(total)
        }
        Node::Choice(..) => {
            let mut items = Vec::new();
            flatten_choice(p, &mut items);
            let mut len = None;
            for it in items {
                let Some(n) = fixed_len(it, g, visiting, depth + 1)? else {
                    return Ok(None);
                };
                if len.is_some_and(|l| l != n) {
                    return Ok(None);
                }
                len = Some(n);
            }
            len
        }
        // `p^-n` is a nest of optional `p`s: fixed only if `p` matches
        // the empty string.
        Node::RepMax(b, _) => match fixed_len(b, g, visiting, depth + 1)? {
            Some(0) => Some(0),
            _ => None,
        },
        Node::Rep(_) | Node::Open(_) => None,
        Node::Capture(Cap::RunTime(_), _) => None,
        Node::Capture(_, b) => fixed_len(b, g, visiting, depth + 1)?,
        Node::Call(i) => {
            let Some(g) = g else { return Ok(None) };
            if visiting.contains(i) {
                return Ok(None);
            }
            visiting.push(*i);
            let r = fixed_len(&g.rules[*i as usize].body, Some(g), visiting, depth + 1)?;
            visiting.pop();
            r
        }
        Node::Grammar(gr) => fixed_len(&gr.rules[0].body, Some(gr), &mut Vec::new(), depth + 1)?,
    })
}

/// Whether `p` contains captures (following calls).
pub(crate) fn has_captures(
    p: &Node,
    g: Option<&Grammar>,
    visiting: &mut Vec<u32>,
    depth: u32,
) -> Result<bool, LpErr> {
    if too_deep_at(depth) {
        return Err(too_deep());
    }
    Ok(match p {
        Node::Capture(..) => true,
        Node::Seq(..) | Node::Choice(..) => {
            let mut items = Vec::new();
            if matches!(p, Node::Seq(..)) {
                flatten_seq(p, &mut items);
            } else {
                flatten_choice(p, &mut items);
            }
            for it in items {
                if has_captures(it, g, visiting, depth + 1)? {
                    return Ok(true);
                }
            }
            false
        }
        Node::Rep(b) | Node::RepMax(b, _) | Node::Not(b) | Node::And(b) | Node::Behind(b, _) => {
            has_captures(b, g, visiting, depth + 1)?
        }
        Node::Call(i) => {
            let Some(g) = g else { return Ok(false) };
            if visiting.contains(i) {
                return Ok(false);
            }
            visiting.push(*i);
            let r = has_captures(&g.rules[*i as usize].body, Some(g), visiting, depth + 1)?;
            visiting.pop();
            r
        }
        // The rules the initial rule reaches (observed: a capture in a rule
        // no other rule calls does not count for lpeg.B).
        Node::Grammar(gr) => has_captures(&gr.rules[0].body, Some(gr), &mut vec![0], depth + 1)?,
        _ => false,
    })
}

/// Whether `p` contains capture nodes, without following calls (for the
/// code generator, which only needs local information).
pub(crate) fn has_local_captures(p: &Node, depth: u32) -> bool {
    if too_deep_at(depth) {
        return true;
    }
    match p {
        Node::Capture(..) => true,
        Node::Seq(..) | Node::Choice(..) => {
            let mut items = Vec::new();
            if matches!(p, Node::Seq(..)) {
                flatten_seq(p, &mut items);
            } else {
                flatten_choice(p, &mut items);
            }
            items.iter().any(|it| has_local_captures(it, depth + 1))
        }
        Node::Rep(b) | Node::RepMax(b, _) | Node::Not(b) | Node::And(b) | Node::Behind(b, _) => {
            has_local_captures(b, depth + 1)
        }
        // Calls may reach captures; be conservative.
        Node::Call(_) | Node::Grammar(_) | Node::Open(_) => true,
        _ => false,
    }
}

// ---------------------------------------------------------------------
// Grammars.

/// Errors found while closing a grammar.
pub(crate) enum GrammarErr {
    Undefined(Value),
    LeftRec(u32),
    TooManyLeftCalls,
    EmptyLoop(u32),
    Other(LpErr),
}

impl From<LpErr> for GrammarErr {
    fn from(e: LpErr) -> Self {
        GrammarErr::Other(e)
    }
}

/// Closes the rules of a grammar.
pub(crate) struct Resolver<'a> {
    lua: &'a Lua,
    /// The rules' names.
    keys: &'a [Value],
    /// Whether each rule is called, the initial one by the grammar.
    pub called: Vec<bool>,
    memo: HashMap<*const Node, P>,
}

impl<'a> Resolver<'a> {
    pub fn new(lua: &'a Lua, keys: &'a [Value]) -> Resolver<'a> {
        let mut called = vec![false; keys.len()];
        called[0] = true;
        Resolver {
            lua,
            keys,
            called,
            memo: HashMap::new(),
        }
    }

    /// Replaces open references by calls. Shared subtrees stay shared.
    pub fn resolve(&mut self, p: &P, depth: u32) -> Result<P, GrammarErr> {
        if too_deep_at(depth) {
            return Err(too_deep().into());
        }
        let ptr = Rc::as_ptr(p);
        if let Some(r) = self.memo.get(&ptr) {
            return Ok(r.clone());
        }
        let r = match &**p {
            Node::Open(key) => {
                let key = key.get(self.lua).map_err(LpErr::from)?;
                match self
                    .keys
                    .iter()
                    .position(|candidate| key_eq(candidate, &key))
                {
                    Some(index) => {
                        self.called[index] = true;
                        Rc::new(Node::Call(index as u32))
                    }
                    None => return Err(GrammarErr::Undefined(key)),
                }
            }
            Node::Seq(..) | Node::Choice(..) => {
                let is_seq = matches!(&**p, Node::Seq(..));
                // Rebuild the chain from its operands (right-nested).
                let mut ops: Vec<P> = Vec::new();
                let mut stack: Vec<&P> = vec![p];
                while let Some(n) = stack.pop() {
                    match (&**n, is_seq) {
                        (Node::Seq(a, b), true) | (Node::Choice(a, b), false) => {
                            stack.push(b);
                            stack.push(a);
                        }
                        _ => ops.push(n.clone()),
                    }
                }
                let mut changed = false;
                let mut new_ops = Vec::with_capacity(ops.len());
                for o in &ops {
                    let r = self.resolve(o, depth + 1)?;
                    changed |= !Rc::ptr_eq(&r, o);
                    new_ops.push(r);
                }
                if !changed {
                    p.clone()
                } else {
                    let mut it = new_ops.into_iter().rev();
                    let mut acc = it.next().unwrap_or_else(|| Rc::new(Node::True));
                    for o in it {
                        acc = Rc::new(if is_seq {
                            Node::Seq(o, acc)
                        } else {
                            Node::Choice(o, acc)
                        });
                    }
                    acc
                }
            }
            Node::Rep(b) => self.rebuild(p, b, depth, Node::Rep)?,
            Node::RepMax(b, n) => {
                let n = *n;
                self.rebuild(p, b, depth, move |x| Node::RepMax(x, n))?
            }
            Node::Not(b) => self.rebuild(p, b, depth, Node::Not)?,
            Node::And(b) => self.rebuild(p, b, depth, Node::And)?,
            Node::Behind(b, n) => {
                let n = *n;
                self.rebuild(p, b, depth, move |x| Node::Behind(x, n))?
            }
            Node::Capture(c, b) => {
                let c = c.clone();
                self.rebuild(p, b, depth, move |x| Node::Capture(c, x))?
            }
            _ => p.clone(),
        };
        self.memo.insert(ptr, r.clone());
        Ok(r)
    }

    fn rebuild(
        &mut self,
        p: &P,
        b: &P,
        depth: u32,
        f: impl FnOnce(P) -> Node,
    ) -> Result<P, GrammarErr> {
        let r = self.resolve(b, depth + 1)?;
        Ok(if Rc::ptr_eq(&r, b) {
            p.clone()
        } else {
            Rc::new(f(r))
        })
    }
}

/// Raw equality of table keys (floats with integral values are the same
/// key as the integer).
pub(crate) fn key_eq(a: &Value, b: &Value) -> bool {
    a == b
}

/// Computes which rules are nullable (least fixed point).
pub(crate) fn rules_nullable(rules: &[Rule]) -> Result<Vec<bool>, LpErr> {
    let mut v = vec![false; rules.len()];
    loop {
        let mut changed = false;
        for (i, r) in rules.iter().enumerate() {
            if !v[i] && nullable(&r.body, &v, 0)? {
                v[i] = true;
                changed = true;
            }
        }
        if !changed {
            return Ok(v);
        }
    }
}

/// Checks cycles through rule calls that can run before input is consumed, for
/// the rules that are `called`. LPeg follows such calls until it has made
/// [`MAX_RULES`] of them, and reports the last one if it was made before.
pub(crate) fn check_left_recursion(g: &Grammar, called: &[bool]) -> Result<(), GrammarErr> {
    let mut done = vec![false; g.rules.len()];
    let mut position = vec![None; g.rules.len()];
    let mut path = Vec::new();
    for start in (0..g.rules.len()).filter(|&rule| called[rule]) {
        let mut pending = vec![(start, false)];
        while let Some((index, exiting)) = pending.pop() {
            if exiting {
                path.pop();
                position[index] = None;
                done[index] = true;
                continue;
            }
            if done[index] {
                continue;
            }
            if let Some(cycle_start) = position[index] {
                // The start of the path is no call.
                let cycle = path.len() - cycle_start;
                return Err(if cycle == MAX_RULES {
                    GrammarErr::TooManyLeftCalls
                } else {
                    GrammarErr::LeftRec(path[cycle_start + (MAX_RULES - cycle_start) % cycle])
                });
            }

            position[index] = Some(path.len());
            path.push(index as u32);
            pending.push((index, true));
            let mut calls = Vec::new();
            left_calls(&g.rules[index].body, &g.nullable, &mut calls, 0)?;
            pending.extend(calls.into_iter().rev().map(|rule| (rule, false)));
        }
    }
    Ok(())
}

fn left_calls(
    p: &Node,
    nullable_rules: &[bool],
    calls: &mut Vec<usize>,
    depth: u32,
) -> Result<bool, LpErr> {
    if too_deep_at(depth) {
        return Err(too_deep());
    }
    Ok(match p {
        Node::True | Node::Behind(..) => true,
        Node::Seq(..) => {
            let mut items = Vec::new();
            flatten_seq(p, &mut items);
            for it in items {
                if !left_calls(it, nullable_rules, calls, depth + 1)? {
                    return Ok(false);
                }
            }
            true
        }
        Node::Choice(..) => {
            let mut items = Vec::new();
            flatten_choice(p, &mut items);
            let mut any = false;
            for it in items {
                any |= left_calls(it, nullable_rules, calls, depth + 1)?;
            }
            any
        }
        Node::Rep(b) | Node::RepMax(b, _) | Node::Not(b) | Node::And(b) => {
            left_calls(b, nullable_rules, calls, depth + 1)?;
            true
        }
        Node::Capture(_, b) => left_calls(b, nullable_rules, calls, depth + 1)?,
        Node::Call(i) => {
            let index = *i as usize;
            calls.push(index);
            nullable_rules[index]
        }
        Node::Grammar(gr) => gr.nullable[0],
        Node::False
        | Node::Any(_)
        | Node::Set(_)
        | Node::UtfRange(..)
        | Node::Str(_)
        | Node::Open(_) => false,
    })
}

/// Checks the loops of the rules that are `called`, by whichever rule.
pub(crate) fn check_loops(g: &Grammar, called: &[bool]) -> Result<(), GrammarErr> {
    for (index, rule) in g.rules.iter().enumerate() {
        if called[index] && has_empty_loop(&rule.body, &g.nullable, 0)? {
            return Err(GrammarErr::EmptyLoop(index as u32));
        }
    }
    Ok(())
}

/// Whether `p` has a loop whose body is nullable.
fn has_empty_loop(p: &Node, nullable_rules: &[bool], depth: u32) -> Result<bool, LpErr> {
    if too_deep_at(depth) {
        return Err(too_deep());
    }
    match p {
        Node::Seq(..) | Node::Choice(..) => {
            let mut items = Vec::new();
            if matches!(p, Node::Seq(..)) {
                flatten_seq(p, &mut items);
            } else {
                flatten_choice(p, &mut items);
            }
            for it in items {
                if has_empty_loop(it, nullable_rules, depth + 1)? {
                    return Ok(true);
                }
            }
            Ok(false)
        }
        Node::Rep(b) if nullable(b, nullable_rules, 0)? => Ok(true),
        Node::Rep(b)
        | Node::RepMax(b, _)
        | Node::Not(b)
        | Node::And(b)
        | Node::Behind(b, _)
        | Node::Capture(_, b) => has_empty_loop(b, nullable_rules, depth + 1),
        _ => Ok(false),
    }
}

// Lua values stored alongside a pattern. This limit is observable during composition.
pub(crate) fn constant_count(root: &Node) -> usize {
    let mut stack = vec![root];
    let mut count = 0;
    while let Some(node) = stack.pop() {
        match node {
            Node::Seq(left, right) | Node::Choice(left, right) => {
                stack.push(left);
                stack.push(right);
            }
            Node::Rep(child)
            | Node::RepMax(child, _)
            | Node::Not(child)
            | Node::And(child)
            | Node::Behind(child, _) => stack.push(child),
            Node::Capture(capture, child) => {
                stack.push(child);
                count += match capture {
                    Cap::Const(values) => values.iter().filter(|value| !value.is_nil()).count(),
                    Cap::Group(Some(_))
                    | Cap::Back(_)
                    | Cap::Fold(_)
                    | Cap::Accumulator(_)
                    | Cap::Str(_)
                    | Cap::Query(_)
                    | Cap::Func(_)
                    | Cap::RunTime(_) => 1,
                    _ => 0,
                };
            }
            Node::Grammar(grammar) => {
                count += grammar.rules.len();
                stack.extend(grammar.rules.iter().map(|rule| rule.body.as_ref()));
            }
            Node::Open(_) => count += 1,
            _ => (),
        }
        if count > usize::from(u16::MAX) {
            break;
        }
    }
    count
}

/// Copy the Lua values used by a shared tree into the new userdata's Lua roots.
pub(crate) fn root_constants(root: &Node, environment: &Table) -> mlua::Result<()> {
    let mut pending = vec![root];
    let mut seen = std::collections::HashSet::new();
    while let Some(node) = pending.pop() {
        if !seen.insert(node as *const Node) {
            continue;
        }
        match node {
            Node::Seq(left, right) | Node::Choice(left, right) => {
                pending.extend([left.as_ref(), right.as_ref()])
            }
            Node::Rep(child)
            | Node::RepMax(child, _)
            | Node::Not(child)
            | Node::And(child)
            | Node::Behind(child, _) => pending.push(child),
            Node::Capture(capture, child) => {
                pending.push(child);
                match capture {
                    Cap::Const(values) => {
                        for value in values.iter() {
                            value.root(environment)?;
                        }
                    }
                    Cap::Group(Some(value))
                    | Cap::Back(value)
                    | Cap::Fold(value)
                    | Cap::Accumulator(value)
                    | Cap::Query(value)
                    | Cap::Func(value)
                    | Cap::RunTime(value) => value.root(environment)?,
                    _ => {}
                }
            }
            Node::Grammar(grammar) => {
                for key in &grammar.keys {
                    key.root(environment)?;
                }
                pending.extend(grammar.rules.iter().map(|rule| rule.body.as_ref()));
            }
            Node::Open(key) => key.root(environment)?,
            _ => {}
        }
    }
    Ok(())
}
