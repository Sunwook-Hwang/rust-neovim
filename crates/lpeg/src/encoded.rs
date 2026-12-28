//! Patterns as Lua holds them.
//!
//! The userdata of a pattern is a header and the nodes of its tree in postfix
//! order: the operands of a node come before it. So a new pattern is the bytes
//! of its operands and one node more, Lua's collector owns all of it, and
//! nothing on the Rust side has to be freed with it. The Lua values that the
//! nodes name by number ([`Key`]) are in the userdata's environment, a table
//! that patterns share as long as their values are the same.
//!
//! Reading accepts any bytes: what is no pattern gives `None`.

use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use super::tree::{Cap, CharSet, Grammar, Key, Node, P, Rule};

/// What analyses of the whole tree would tell, known from the operands.
#[derive(Clone, Copy)]
pub(crate) struct Traits {
    /// It can succeed without consuming input.
    pub nullable: bool,
    /// It can never fail.
    pub nofail: bool,
}

impl Traits {
    pub const CONSUMES: Traits = Traits {
        nullable: false,
        nofail: false,
    };
    pub const SUCCEEDS: Traits = Traits {
        nullable: true,
        nofail: true,
    };
    pub const PREDICATE: Traits = Traits {
        nullable: true,
        nofail: false,
    };
}

const MAGIC: [u8; 4] = *b"LPt\x01";
const HEADER: usize = 20;

/// A pattern in the memory of its userdata.
#[derive(Clone, Copy)]
pub(crate) struct Encoded<'a> {
    /// No other pattern of the process has it.
    pub id: u64,
    pub traits: Traits,
    /// Number of Lua values in the environment.
    pub keys: u32,
    pub body: &'a [u8],
}

/// Starts a pattern in `out`; the nodes follow.
pub(crate) fn header(out: &mut Vec<u8>, traits: Traits, keys: u32) {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let flags = u32::from(traits.nullable) | u32::from(traits.nofail) << 1;
    out.clear();
    out.extend(MAGIC);
    out.extend(flags.to_le_bytes());
    out.extend(NEXT.fetch_add(1, Ordering::Relaxed).to_le_bytes());
    out.extend(keys.to_le_bytes());
}

impl<'a> Encoded<'a> {
    #[inline]
    pub fn read(bytes: &'a [u8]) -> Option<Encoded<'a>> {
        let (header, body) = bytes.split_first_chunk::<HEADER>()?;
        let mut rest = &header[..];
        if take(&mut rest)? != MAGIC {
            return None;
        }
        let flags = u32::from_le_bytes(take(&mut rest)?);
        Some(Encoded {
            id: u64::from_le_bytes(take(&mut rest)?),
            traits: Traits {
                nullable: flags & 1 != 0,
                nofail: flags & 2 != 0,
            },
            keys: u32::from_le_bytes(take(&mut rest)?),
            body,
        })
    }

    /// Whether the pattern is only this node.
    pub fn is(&self, op: Op) -> bool {
        self.body == [op.tag()]
    }

    /// The set matched by a single-character pattern. The pattern that always
    /// fails counts as one, with the empty set.
    pub fn as_charset(&self) -> Option<CharSet> {
        let mut rest = self.body;
        let set = match Op::read(&mut rest)? {
            Op::False => CharSet::EMPTY,
            Op::Any(1) => CharSet::FULL,
            Op::Char(byte) => CharSet::single(byte),
            Op::Set(set) => set,
            _ => return None,
        };
        rest.is_empty().then_some(set)
    }
}

/// A node without its operands.
#[derive(Clone, Copy)]
pub(crate) enum Op<'a> {
    True,
    False,
    Any(u32),
    Char(u8),
    Set(CharSet),
    UtfRange(u32, u32),
    Str(&'a [u8]),
    Seq,
    Choice,
    Rep,
    RepMax(u32),
    Not,
    And,
    Behind(u32),
    Open(Key),
    Call(u32),
    /// Whether each rule is nullable, one byte for each.
    Grammar(&'a [u8]),
    /// `lpeg.Cc` with its keys, two bytes for each.
    Const(&'a [u8]),
    Capture(Capture, u32),
}

/// The captures with at most one number or key.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Capture {
    Simple,
    Position,
    Arg,
    Back,
    /// Without a name it has the key 0.
    Group,
    Table,
    Subst,
    Fold,
    Accumulator,
    Num,
    Str,
    Query,
    Func,
    RunTime,
}

const CAPTURES: [Capture; 14] = [
    Capture::Simple,
    Capture::Position,
    Capture::Arg,
    Capture::Back,
    Capture::Group,
    Capture::Table,
    Capture::Subst,
    Capture::Fold,
    Capture::Accumulator,
    Capture::Num,
    Capture::Str,
    Capture::Query,
    Capture::Func,
    Capture::RunTime,
];
/// Tag of the first of [`CAPTURES`].
const FIRST_CAPTURE: u8 = 32;

impl Capture {
    /// Whether its number is a key.
    fn has_key(self) -> bool {
        !matches!(
            self,
            Capture::Simple
                | Capture::Position
                | Capture::Arg
                | Capture::Table
                | Capture::Subst
                | Capture::Num
        )
    }
}

fn take<const N: usize>(rest: &mut &[u8]) -> Option<[u8; N]> {
    let (chunk, after) = rest.split_first_chunk::<N>()?;
    *rest = after;
    Some(*chunk)
}

fn take_u32(rest: &mut &[u8]) -> Option<u32> {
    take(rest).map(u32::from_le_bytes)
}

/// Bytes with their number in front.
fn take_bytes<'a>(rest: &mut &'a [u8]) -> Option<&'a [u8]> {
    let len = take_u32(rest)? as usize;
    let (bytes, after) = rest.split_at_checked(len)?;
    *rest = after;
    Some(bytes)
}

fn put_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend((bytes.len() as u32).to_le_bytes());
    out.extend(bytes);
}

/// The keys of [`Op::Const`].
fn keys(bytes: &[u8]) -> impl Iterator<Item = Key> {
    bytes
        .as_chunks()
        .0
        .iter()
        .map(|key| Key(u16::from_le_bytes(*key)))
}

impl<'a> Op<'a> {
    fn tag(self) -> u8 {
        match self {
            Op::True => 0,
            Op::False => 1,
            Op::Any(_) => 2,
            Op::Char(_) => 3,
            Op::Set(_) => 4,
            Op::UtfRange(..) => 5,
            Op::Str(_) => 6,
            Op::Seq => 7,
            Op::Choice => 8,
            Op::Rep => 9,
            Op::RepMax(_) => 10,
            Op::Not => 11,
            Op::And => 12,
            Op::Behind(_) => 13,
            Op::Open(_) => 14,
            Op::Call(_) => 15,
            Op::Grammar(_) => 16,
            Op::Const(_) => 17,
            Op::Capture(capture, _) => FIRST_CAPTURE + capture as u8,
        }
    }

    fn read(rest: &mut &'a [u8]) -> Option<Op<'a>> {
        let [tag] = take(rest)?;
        Some(match tag {
            0 => Op::True,
            1 => Op::False,
            2 => Op::Any(take_u32(rest)?),
            3 => Op::Char(take::<1>(rest)?[0]),
            4 => {
                let mut set = CharSet::EMPTY;
                for word in &mut set.0 {
                    *word = u64::from_le_bytes(take(rest)?);
                }
                Op::Set(set)
            }
            5 => Op::UtfRange(take_u32(rest)?, take_u32(rest)?),
            6 => Op::Str(take_bytes(rest)?),
            7 => Op::Seq,
            8 => Op::Choice,
            9 => Op::Rep,
            10 => Op::RepMax(take_u32(rest)?),
            11 => Op::Not,
            12 => Op::And,
            13 => Op::Behind(take_u32(rest)?),
            14 => Op::Open(Key(take(rest).map(u16::from_le_bytes)?)),
            15 => Op::Call(take_u32(rest)?),
            16 => Op::Grammar(take_bytes(rest)?),
            17 => Op::Const(take_bytes(rest)?),
            _ => {
                let capture = CAPTURES.get(usize::from(tag.checked_sub(FIRST_CAPTURE)?))?;
                Op::Capture(*capture, take_u32(rest)?)
            }
        })
    }

    pub fn write(self, out: &mut Vec<u8>) {
        out.push(self.tag());
        match self {
            Op::Any(n) | Op::RepMax(n) | Op::Behind(n) | Op::Call(n) | Op::Capture(_, n) => {
                out.extend(n.to_le_bytes());
            }
            Op::Char(byte) => out.push(byte),
            Op::Set(set) => {
                for word in set.0 {
                    out.extend(word.to_le_bytes());
                }
            }
            Op::UtfRange(low, high) => {
                out.extend(low.to_le_bytes());
                out.extend(high.to_le_bytes());
            }
            Op::Str(bytes) | Op::Grammar(bytes) | Op::Const(bytes) => put_bytes(out, bytes),
            Op::Open(key) => out.extend(key.0.to_le_bytes()),
            Op::True | Op::False | Op::Seq | Op::Choice | Op::Rep | Op::Not | Op::And => {}
        }
    }
}

/// Appends the nodes of `body`, whose Lua values come `shift` places later in
/// the new pattern's environment.
pub(crate) fn append(out: &mut Vec<u8>, body: &[u8], shift: u32) {
    if shift == 0 {
        out.extend(body);
        return;
    }
    let mut rest = body;
    while let Some(op) = Op::read(&mut rest) {
        match op {
            Op::Open(key) => Op::Open(key.shifted(shift)).write(out),
            Op::Capture(capture, key) if capture.has_key() => {
                Op::Capture(capture, u32::from(Key(key as u16).shifted(shift).0)).write(out);
            }
            Op::Const(list) => {
                let list: Vec<u8> = keys(list)
                    .flat_map(|key| key.shifted(shift).0.to_le_bytes())
                    .collect();
                Op::Const(&list).write(out);
            }
            op => op.write(out),
        }
    }
}

/// The tree of a pattern whose Lua values are `shift` places further.
pub(crate) fn decode(body: &[u8], shift: u32) -> Option<P> {
    let mut rest = body;
    let mut done: Vec<P> = Vec::new();
    while !rest.is_empty() {
        let node = match Op::read(&mut rest)? {
            Op::True => Node::True,
            Op::False => Node::False,
            Op::Any(n) => Node::Any(n),
            Op::Char(byte) => Node::Set(CharSet::single(byte)),
            Op::Set(set) => Node::Set(set),
            Op::UtfRange(low, high) => Node::UtfRange(low, high),
            Op::Str(text) if !text.is_empty() => Node::Str(text.into()),
            Op::Str(_) => return None,
            Op::Seq => {
                let right = done.pop()?;
                Node::Seq(done.pop()?, right)
            }
            Op::Choice => {
                let right = done.pop()?;
                Node::Choice(done.pop()?, right)
            }
            Op::Rep => Node::Rep(done.pop()?),
            Op::RepMax(n) => Node::RepMax(done.pop()?, n),
            Op::Not => Node::Not(done.pop()?),
            Op::And => Node::And(done.pop()?),
            Op::Behind(n) => Node::Behind(done.pop()?, n),
            Op::Open(key) => Node::Open(key.shifted(shift)),
            Op::Call(rule) => Node::Call(rule),
            Op::Grammar(nullable) if !nullable.is_empty() => {
                let first = done.len().checked_sub(nullable.len())?;
                Node::Grammar(Rc::new(Grammar {
                    rules: done.drain(first..).map(|body| Rule { body }).collect(),
                    nullable: nullable.iter().map(|&rule| rule != 0).collect(),
                }))
            }
            Op::Grammar(_) => return None,
            Op::Const(list) => Node::Capture(
                Cap::Const(keys(list).map(|key| key.shifted(shift)).collect()),
                done.pop()?,
            ),
            Op::Capture(capture, n) => {
                let key = Key(n as u16).shifted(shift);
                let cap = match capture {
                    Capture::Simple => Cap::Simple,
                    Capture::Position => Cap::Position,
                    Capture::Arg => Cap::Arg(n),
                    Capture::Back => Cap::Back(key),
                    Capture::Group => Cap::Group((n != 0).then_some(key)),
                    Capture::Table => Cap::Table,
                    Capture::Subst => Cap::Subst,
                    Capture::Fold => Cap::Fold(key),
                    Capture::Accumulator => Cap::Accumulator(key),
                    Capture::Num => Cap::Num(n),
                    Capture::Str => Cap::Str(key),
                    Capture::Query => Cap::Query(key),
                    Capture::Func => Cap::Func(key),
                    Capture::RunTime => Cap::RunTime(key),
                };
                Node::Capture(cap, done.pop()?)
            }
        };
        done.push(Rc::new(node));
    }
    let tree = done.pop()?;
    done.is_empty().then_some(tree)
}

/// Appends the nodes of a tree. Chains of any length need no recursion.
pub(crate) fn encode(tree: &Node, out: &mut Vec<u8>) {
    let mut pending = vec![(tree, false)];
    while let Some((node, operands_done)) = pending.pop() {
        if !operands_done {
            pending.push((node, true));
            match node {
                Node::Seq(left, right) | Node::Choice(left, right) => {
                    pending.extend([(&**right, false), (&**left, false)]);
                }
                Node::Rep(body)
                | Node::RepMax(body, _)
                | Node::Not(body)
                | Node::And(body)
                | Node::Behind(body, _)
                | Node::Capture(_, body) => pending.push((body, false)),
                Node::Grammar(grammar) => {
                    pending.extend(grammar.rules.iter().rev().map(|rule| (&*rule.body, false)));
                }
                _ => {}
            }
            continue;
        }
        let capture = |capture, key: &Key| Op::Capture(capture, u32::from(key.0));
        match node {
            Node::True => Op::True,
            Node::False => Op::False,
            Node::Any(n) => Op::Any(*n),
            Node::Set(set) => Op::from_set(*set),
            Node::UtfRange(low, high) => Op::UtfRange(*low, *high),
            Node::Str(text) => Op::Str(text),
            Node::Seq(..) => Op::Seq,
            Node::Choice(..) => Op::Choice,
            Node::Rep(_) => Op::Rep,
            Node::RepMax(_, n) => Op::RepMax(*n),
            Node::Not(_) => Op::Not,
            Node::And(_) => Op::And,
            Node::Behind(_, n) => Op::Behind(*n),
            Node::Open(key) => Op::Open(*key),
            Node::Call(rule) => Op::Call(*rule),
            Node::Grammar(grammar) => {
                let nullable: Vec<u8> = grammar.nullable.iter().map(|&rule| rule.into()).collect();
                Op::Grammar(&nullable).write(out);
                continue;
            }
            Node::Capture(cap, _) => match cap {
                Cap::Simple => Op::Capture(Capture::Simple, 0),
                Cap::Position => Op::Capture(Capture::Position, 0),
                Cap::Const(list) => {
                    let list: Vec<u8> = list.iter().flat_map(|key| key.0.to_le_bytes()).collect();
                    Op::Const(&list).write(out);
                    continue;
                }
                Cap::Arg(n) => Op::Capture(Capture::Arg, *n),
                Cap::Back(key) => capture(Capture::Back, key),
                Cap::Group(key) => capture(Capture::Group, &key.unwrap_or(Key::NIL)),
                Cap::Table => Op::Capture(Capture::Table, 0),
                Cap::Subst => Op::Capture(Capture::Subst, 0),
                Cap::Fold(key) => capture(Capture::Fold, key),
                Cap::Accumulator(key) => capture(Capture::Accumulator, key),
                Cap::Num(n) => Op::Capture(Capture::Num, *n),
                Cap::Str(key) => capture(Capture::Str, key),
                Cap::Query(key) => capture(Capture::Query, key),
                Cap::Func(key) => capture(Capture::Func, key),
                Cap::RunTime(key) => capture(Capture::RunTime, key),
            },
        }
        .write(out);
    }
}

impl Op<'_> {
    /// A one-character pattern. The one of the empty set is `false`, so no
    /// [`Op::Set`] is empty.
    pub fn from_set(set: CharSet) -> Self {
        if set == CharSet::EMPTY {
            Op::False
        } else if set == CharSet::FULL {
            Op::Any(1)
        } else if let Some(byte) = set.single_char() {
            Op::Char(byte)
        } else {
            Op::Set(set)
        }
    }
}
