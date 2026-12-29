//! Pattern trees and their static analyses.
//!
//! A pattern is an immutable tree of [`Node`]s. It is made from the encoded
//! form that Lua holds ([`super::encoded`]) when a grammar is closed or a
//! pattern compiled. Sequences and choices are binary nodes; scripts build long
//! chains of them (`p = p * x` in a loop), so every analysis walks those spines
//! iteratively and recurses only into the other node kinds. That recursion is bounded by [`MAX_DEPTH`] and by a
//! limit on stack usage.
//!
//! The analyses follow the definitions of the LPeg paper (Ierusalimschy,
//! *A Text Pattern-Matching Tool based on Parsing Expression Grammars*,
//! 2009): whether a pattern can succeed without consuming input
//! ([`nullable`]), whether it can fail ([`nofail`]), whether it can only fail
//! on its first character ([`headfail`]), the set of characters that can
//! start a match ([`first`]) and the length of the strings it matches when
//! that length is fixed ([`fixed_len`]).

use std::rc::Rc;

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
///
/// A chain can have millions of nodes, each the operand of the next, and the
/// drop that Rust would derive calls itself for each of them. So whoever holds
/// a node holds it through this type, whose drop takes the tree apart in a loop.
#[derive(Clone)]
pub(crate) struct P(
    /// `None` only while it is dropped.
    Option<Rc<Node>>,
);

impl P {
    pub fn new(node: Node) -> P {
        P(Some(Rc::new(node)))
    }

    /// Whether both are the same node.
    pub fn same(&self, other: &P) -> bool {
        std::ptr::eq(&**self, &**other)
    }
}

impl std::ops::Deref for P {
    type Target = Node;

    #[inline]
    fn deref(&self) -> &Node {
        self.0
            .as_deref()
            .expect("a pattern is there until its drop")
    }
}

impl Drop for P {
    fn drop(&mut self) {
        let mut next = self.0.take();
        let mut pending = Vec::new();
        while let Some(node) = next.take().or_else(|| pending.pop()) {
            // Somebody else may still have the node.
            match Rc::into_inner(node) {
                Some(Node::Seq(mut left, mut right) | Node::Choice(mut left, mut right)) => {
                    next = left.0.take();
                    pending.extend(right.0.take());
                }
                Some(
                    Node::Rep(mut body)
                    | Node::RepMax(mut body, _)
                    | Node::Not(mut body)
                    | Node::And(mut body)
                    | Node::Behind(mut body, _)
                    | Node::Capture(_, mut body),
                ) => next = body.0.take(),
                Some(Node::Grammar(grammar)) => {
                    let rules = Rc::into_inner(grammar).map_or_else(Vec::new, |g| g.rules);
                    pending.extend(rules.into_iter().filter_map(|mut rule| rule.body.0.take()));
                }
                _ => {}
            }
        }
    }
}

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

/// A Lua value of a pattern: its place in the pattern's environment, 0 for nil.
#[derive(Clone, Copy)]
pub(crate) struct Key(pub u16);

impl Key {
    pub const NIL: Key = Key(0);

    /// The key behind `count` values of another pattern.
    pub fn shifted(self, count: u32) -> Key {
        if self.0 == 0 {
            self
        } else {
            Key(self.0.wrapping_add(count as u16))
        }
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
    Const(Rc<[Key]>),
    /// `lpeg.Carg(n)`, 1-based.
    Arg(u32),
    /// `lpeg.Cb(key)`.
    Back(Key),
    /// `lpeg.Cg`, anonymous (`None`) or named.
    Group(Option<Key>),
    /// `lpeg.Ct`.
    Table,
    /// `lpeg.Cs`.
    Subst,
    /// `lpeg.Cf` with its function.
    Fold(Key),
    Accumulator(Key),
    /// `patt / n`.
    Num(u32),
    /// `patt / "string"`.
    Str(Key),
    /// `patt / table`.
    Query(Key),
    /// `patt / function`.
    Func(Key),
    /// `lpeg.Cmt` with its function (evaluated during the match).
    RunTime(Key),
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
    /// One character between two ends as LPeg takes them, C ints: see [`utf_bounds`].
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
    Open(Key),
    /// A call to rule `n` of the innermost enclosing grammar.
    Call(u32),
    /// A closed grammar.
    Grammar(Rc<Grammar>),
}

/// A grammar: rule 0 is the initial rule.
pub(crate) struct Grammar {
    pub rules: Vec<Rule>,
    /// Whether each rule can match the empty string.
    pub nullable: Vec<bool>,
}

/// A grammar rule.
pub(crate) struct Rule {
    pub body: P,
}

fn too_deep() -> LpErr {
    LpErr::Text("pattern too complex")
}

/// The operands of a chain of sequences or of a chain of choices, in order.
fn spine(chain: &Node) -> impl Iterator<Item = &Node> {
    let is_seq = matches!(chain, Node::Seq(..));
    let mut next = Some(chain);
    let mut pending: Vec<&Node> = Vec::new();
    std::iter::from_fn(move || {
        let mut node = next.take().or_else(|| pending.pop())?;
        while let (Node::Seq(left, right), true) | (Node::Choice(left, right), false) =
            (node, is_seq)
        {
            pending.push(right);
            node = left;
        }
        Some(node)
    })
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
    let mut stack = vec![P::new(Node::True), p.clone()];
    while let Some(p) = stack.pop() {
        match &*p {
            Node::Choice(a, b) => stack.extend([b.clone(), a.clone()]),
            Node::RepMax(b, 1) => stack.extend([P::new(Node::True), b.clone()]),
            Node::RepMax(b, n) => {
                let rest = P::new(Node::RepMax(b.clone(), n - 1));
                out.push(P::new(Node::Seq(b.clone(), rest)));
                out.push(P::new(Node::True));
            }
            _ => out.push(p),
        }
    }
    out
}

// ---------------------------------------------------------------------
// Analyses.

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
            for it in spine(p) {
                if !nullable(it, rules, depth + 1)? {
                    return Ok(false);
                }
            }
            true
        }
        Node::Choice(..) => {
            for it in spine(p) {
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
        Node::Seq(..) => spine(p).all(|it| nofail_in(it, g, visiting, depth + 1)),
        Node::Choice(..) => spine(p).any(|it| nofail_in(it, g, visiting, depth + 1)),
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
        Node::Choice(..) => spine(p).all(|it| headfail_rules(it, g, visiting, depth + 1)),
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
            utf_bounds(*lo, *hi).map_or(CharSet::EMPTY, |(lo, hi)| {
                CharSet::range(utf8_first_byte(lo), utf8_first_byte(hi))
            }),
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

/// The code points that a range matches, if any. The ends are C ints, and LPeg's instruction has room for
/// the lower 24 bits of the upper one, with their sign.
pub(crate) fn utf_bounds(low: u32, high: u32) -> Option<(u32, u32)> {
    let (low, high) = ((low as i32).max(0), (high as i32) << 8 >> 8);
    (low <= high).then_some((low as u32, high as u32))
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
            // An end below 0 has the width of a byte.
            let width = |n: u32| match n as i32 {
                ..=0x7f => 1,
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
    Undefined(Key),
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
pub(crate) struct Resolver<F> {
    /// The rule that a key names.
    rule: F,
    /// Whether each rule is called.
    pub called: Vec<bool>,
}

impl<F: Fn(Key) -> Option<usize>> Resolver<F> {
    pub fn new(rules: usize, rule: F) -> Resolver<F> {
        Resolver {
            rule,
            called: vec![false; rules],
        }
    }

    /// Replaces open references by calls.
    pub fn resolve(&mut self, p: &P, depth: u32) -> Result<P, GrammarErr> {
        if too_deep_at(depth) {
            return Err(too_deep().into());
        }
        Ok(match &**p {
            Node::Open(key) => match (self.rule)(*key) {
                Some(index) => {
                    self.called[index] = true;
                    P::new(Node::Call(index as u32))
                }
                None => return Err(GrammarErr::Undefined(*key)),
            },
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
                    changed |= !r.same(o);
                    new_ops.push(r);
                }
                if !changed {
                    p.clone()
                } else {
                    let mut it = new_ops.into_iter().rev();
                    let mut acc = it.next().unwrap_or_else(|| P::new(Node::True));
                    for o in it {
                        acc = P::new(if is_seq {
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
        })
    }

    fn rebuild(
        &mut self,
        p: &P,
        b: &P,
        depth: u32,
        f: impl FnOnce(P) -> Node,
    ) -> Result<P, GrammarErr> {
        let r = self.resolve(b, depth + 1)?;
        Ok(if r.same(b) { p.clone() } else { P::new(f(r)) })
    }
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
            for it in spine(p) {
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
