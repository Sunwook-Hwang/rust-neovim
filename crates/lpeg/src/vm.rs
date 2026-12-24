//! The matching machine.
//!
//! A straightforward interpreter over [`Inst`]. The backtrack stack holds
//! choice points (resume address, position, capture-list length) and
//! return addresses. Its size is limited like LPeg's: the limit is the
//! value set by `lpeg.setmaxstack` (default 400), but never less than 400
//! entries, and the entry that ends the match counts.
//!
//! The stack, the capture list and the list of values produced by
//! match-time captures are reused between matches, so a match allocates
//! nothing per character.

use super::capture::{Entry, Eval, Frame, Kind};
use super::compile::{Inst, Program};
use super::stack::{MatchError, Stack, Type};
use super::tree::Cap;

/// Minimum capacity of the backtrack stack.
pub(crate) const MIN_STACK: usize = 400;

/// Index of the subject among the arguments.
pub(crate) const SUBJECT: i32 = 2;

/// `SHRT_MAX`: how many values one match-time capture may return.
const MAX_RUNTIME_RESULTS: i32 = 32767;

/// Marker for return-address frames.
const CALL: usize = usize::MAX;
/// Resume address of the bottom frame.
const GIVEUP: u32 = u32::MAX;

#[derive(Clone, Copy)]
struct Choice {
    pc: u32,
    caps: u32,
    pos: usize,
}

impl Choice {
    /// The entry that ends the match.
    const BOTTOM: Choice = Choice {
        pc: GIVEUP,
        caps: 0,
        pos: 0,
    };
}

impl Default for Choice {
    fn default() -> Choice {
        Choice::BOTTOM
    }
}

/// Reusable match buffers.
#[derive(Default)]
pub(crate) struct Buffers {
    /// The backtrack stack below its top entry is the first `depth` of these.
    stack: Vec<Choice>,
    depth: usize,
    /// The top entry of the backtrack stack, the only one that changes.
    top: Choice,
    pub caps: Vec<Entry>,
    /// (capture-list index, number of match-time values up to its last) for
    /// each `Dyn` entry, in list order. The values are on the Lua stack.
    dynmarks: Vec<(usize, i32)>,
}

impl Buffers {
    /// Puts `new` on the backtrack stack, unless that has `limit` entries.
    fn push(&mut self, new: Choice, limit: usize) -> bool {
        if self.depth == self.stack.len() && !self.grow(limit) {
            return false;
        }
        self.stack[self.depth] = std::mem::replace(&mut self.top, new);
        self.depth += 1;
        true
    }

    /// Makes room on the backtrack stack for up to `limit` entries.
    #[cold]
    fn grow(&mut self, limit: usize) -> bool {
        let most = limit - 1;
        let room = self.stack.len() < most;
        if room {
            let more = (self.stack.len() * 2).clamp(64, most);
            self.stack.resize(more, Choice::BOTTOM);
        }
        room
    }

    /// Takes the top entry off the backtrack stack.
    fn pop(&mut self) -> Choice {
        self.depth -= 1;
        std::mem::replace(&mut self.top, self.stack[self.depth])
    }

    /// Takes entries off the backtrack stack up to a choice point and drops
    /// the captures made since. `None` if there is no choice point.
    fn backtrack(&mut self) -> Option<Choice> {
        loop {
            if self.top.pc == GIVEUP {
                return None;
            }
            let entry = self.pop();
            if entry.pos != CALL {
                self.caps.truncate(entry.caps as usize);
                return Some(entry);
            }
        }
    }

    /// Takes the values of match-time captures that the machine has dropped
    /// off the Lua stack.
    fn settle_dynamic_values(&mut self, stack: impl Stack, frame: Frame) {
        // Only `run_time` makes `Dyn` entries, and it settles first: another
        // entry at the index of a dropped one is of another kind.
        let marks = self.dynmarks.len();
        while let Some(&(index, _)) = self.dynmarks.last()
            && self.caps.get(index).is_none_or(|e| e.kind != Kind::Dyn)
        {
            self.dynmarks.pop();
        }
        if self.dynmarks.len() < marks {
            let end = self.dynmarks.last().map_or(0, |&(_, end)| end);
            stack.set_top(frame.dynamic_base() + end);
        }
    }

    /// Shrinks oversized buffers.
    pub fn reset(&mut self) {
        if self.stack.capacity() > 4096 {
            self.stack = Vec::new();
        }
        if self.caps.capacity() > 1 << 16 {
            self.caps = Vec::new();
        }
    }
}

/// Inputs of a match besides the program.
pub(crate) struct MatchInput<'a, S> {
    pub stack: S,
    pub frame: Frame,
    pub bytes: &'a [u8],
    pub max_stack: usize,
}

fn overflow(max: usize) -> MatchError {
    format!("backtrack stack overflow (current limit is {max})").into()
}

/// Why the machine stopped.
enum Stop {
    /// The pattern matches up to the position.
    Match,
    /// The pattern does not match.
    NoMatch,
    /// A match-time capture is complete.
    RunTime,
    /// The backtrack stack is full.
    Overflow,
}

/// Where the machine is.
struct State {
    /// Index of the next instruction.
    pc: usize,
    pos: usize,
}

/// Runs `prog` from position `init`. Returns the end position of a
/// successful match; the captures are left in `buf.caps`.
pub(crate) fn run<S: Stack>(
    prog: &Program,
    inp: &MatchInput<S>,
    init: usize,
    buf: &mut Buffers,
) -> Result<Option<usize>, MatchError> {
    buf.caps.clear();
    buf.dynmarks.clear();
    buf.top = Choice::BOTTOM;
    let mut state = State { pc: 0, pos: init };
    let limit = inp.max_stack.max(MIN_STACK);
    buf.depth = 0;
    buf.stack.truncate(limit - 1);
    let end = loop {
        match advance(prog, inp.bytes, limit, &mut state, buf) {
            Stop::Match => break Some(state.pos),
            Stop::NoMatch => break None,
            Stop::Overflow => return Err(overflow(inp.max_stack)),
            Stop::RunTime => {
                if let Some(pos) = run_time(prog, inp, state.pos, buf)? {
                    state.pos = pos;
                } else if let Some(choice) = buf.backtrack() {
                    state.pos = choice.pos;
                    state.pc = choice.pc as usize;
                } else {
                    break None;
                }
            }
        }
    };
    buf.settle_dynamic_values(inp.stack, inp.frame);
    Ok(end)
}

/// Lets the machine run up to the next event that it cannot handle itself.
///
/// It needs nothing of Lua. Inlined into its caller, which does, the loop
/// loses the registers for the program and the position, and every instruction
/// loads them from the stack.
#[inline(never)]
fn advance(prog: &Program, s: &[u8], limit: usize, state: &mut State, buf: &mut Buffers) -> Stop {
    let code = &prog.code[..];
    let len = s.len();
    let State { mut pc, mut pos } = *state;
    let stop = loop {
        // Each arm either continues with the next instruction or falls
        // through to the failure code below.
        let inst = &code[pc];
        pc += 1;
        match *inst {
            Inst::Any => {
                if pos < len {
                    pos += 1;
                    continue;
                }
            }
            Inst::AnyN(n) => {
                if len - pos >= n as usize {
                    pos += n as usize;
                    continue;
                }
            }
            Inst::Char(c) => {
                if pos < len && s[pos] == c {
                    pos += 1;
                    continue;
                }
            }
            Inst::Set(i) => {
                if pos < len && prog.sets[i as usize].has(s[pos]) {
                    pos += 1;
                    continue;
                }
            }
            Inst::Word(n, shift, ref word) => {
                let next = &s[pos..];
                let equal = if let Some(characters) = next.first_chunk::<8>() {
                    let differ = u64::from_le_bytes(*characters) ^ u64::from_le_bytes(*word);
                    differ.wrapping_shl(shift.into()) == 0
                } else {
                    next.starts_with(&word[..n as usize])
                };
                if equal {
                    pos += n as usize;
                    continue;
                }
            }
            Inst::Str(i) => {
                let lit = &prog.strs[i as usize];
                if s[pos..].starts_with(lit) {
                    pos += lit.len();
                    continue;
                }
            }
            Inst::UtfRange(lo, hi) => {
                if let Some((value, width)) = decode_utf_range(&s[pos..])
                    && (lo..=hi).contains(&value)
                {
                    pos += width;
                    continue;
                }
            }
            Inst::Span(i) => {
                let set = &prog.sets[i as usize];
                while pos < len && set.has(s[pos]) {
                    pos += 1;
                }
                continue;
            }
            Inst::TestAny(t) => {
                if pos >= len {
                    pc = t as usize;
                }
                continue;
            }
            Inst::TestChar(c, t) => {
                if pos >= len || s[pos] != c {
                    pc = t as usize;
                }
                continue;
            }
            Inst::TestSet(i, t) => {
                if pos >= len || !prog.sets[i as usize].has(s[pos]) {
                    pc = t as usize;
                }
                continue;
            }
            Inst::Behind(n) => {
                if pos >= n as usize {
                    pos -= n as usize;
                    continue;
                }
            }
            Inst::Ret => {
                pc = buf.pop().pc as usize;
                continue;
            }
            Inst::End => break Stop::Match,
            Inst::Choice(t) => {
                let new = Choice {
                    pc: t,
                    caps: buf.caps.len() as u32,
                    pos,
                };
                if !buf.push(new, limit) {
                    break Stop::Overflow;
                }
                continue;
            }
            Inst::Jmp(t) => {
                pc = t as usize;
                continue;
            }
            Inst::Call(t) => {
                let new = Choice {
                    pc: pc as u32,
                    caps: 0,
                    pos: CALL,
                };
                if !buf.push(new, limit) {
                    break Stop::Overflow;
                }
                pc = t as usize;
                continue;
            }
            Inst::Commit(t) => {
                buf.pop();
                pc = t as usize;
                continue;
            }
            Inst::PartialCommit(t) => {
                buf.top.pos = pos;
                buf.top.caps = buf.caps.len() as u32;
                pc = t as usize;
                continue;
            }
            Inst::BackCommit(t) => {
                let f = buf.pop();
                pos = f.pos;
                buf.caps.truncate(f.caps as usize);
                pc = t as usize;
                continue;
            }
            Inst::FailTwice => {
                buf.pop();
            }
            Inst::Fail => {}
            Inst::OpenCap(d) => {
                buf.caps.push(Entry {
                    kind: Kind::Open,
                    pos,
                    len: 0,
                    idx: d,
                    n: 0,
                });
                continue;
            }
            Inst::CloseCap => {
                // An open entry without nested captures becomes full.
                match buf.caps.last_mut() {
                    Some(e) if e.kind == Kind::Open => {
                        e.kind = Kind::Full;
                        e.len = pos - e.pos;
                    }
                    _ => buf.caps.push(Entry {
                        kind: Kind::Close,
                        pos,
                        len: 0,
                        idx: 0,
                        n: 0,
                    }),
                }
                continue;
            }
            Inst::FullCap(d, l) => {
                let l = l as usize;
                buf.caps.push(Entry {
                    kind: Kind::Full,
                    pos: pos - l,
                    len: l,
                    idx: d,
                    n: 0,
                });
                continue;
            }
            Inst::CloseRunTime => {
                break Stop::RunTime;
            }
        }
        // Failure.
        let Some(choice) = buf.backtrack() else {
            break Stop::NoMatch;
        };
        pos = choice.pos;
        pc = choice.pc as usize;
    };
    *state = State { pc, pos };
    stop
}

/// Closes a match-time capture: evaluates its nested captures, calls its
/// function and interprets the result. Returns the new position, or
/// `None` if the match fails here.
fn run_time<S: Stack>(
    prog: &Program,
    inp: &MatchInput<S>,
    pos: usize,
    buf: &mut Buffers,
) -> Result<Option<usize>, MatchError> {
    // Find the open entry.
    let mut depth = 0usize;
    let mut open = buf.caps.len();
    loop {
        if open == 0 {
            return Err("internal error: unbalanced captures".into());
        }
        open -= 1;
        match buf.caps[open].kind {
            Kind::Close => depth += 1,
            Kind::Open => {
                if depth == 0 {
                    break;
                }
                depth -= 1;
            }
            _ => {}
        }
    }
    let entry = buf.caps[open];
    let Cap::RunTime(f) = &prog.caps[entry.idx as usize] else {
        return Err("internal error: bad match-time capture".into());
    };
    let (stack, frame) = (inp.stack, inp.frame);
    buf.settle_dynamic_values(stack, frame);
    let _scope = super::StackScope::enter();
    let function = stack.top() + 1;
    if !stack.reserve(4) {
        return Err("stack overflow (too many runtime captures)".into());
    }
    let mut eval = Eval {
        stack,
        frame,
        caps: &buf.caps,
        subject: inp.bytes,
        prog,
        depth: 0,
        base: function + 2,
        accumulated: false,
    };
    eval.push_constant(f);
    stack.push_copy(SUBJECT);
    stack.push_number((pos + 1) as f64);
    eval.eval_range(open + 1, buf.caps.len())?;
    // Without nested values the function gets the whole match.
    if stack.top() == function + 2 {
        stack.push_bytes(&inp.bytes[entry.pos..pos]);
    }
    let results = eval.call(function)?;
    let newpos = match stack.type_at(function) {
        Type::None | Type::Nil => None,
        Type::Boolean => stack.bool_at(function).then_some(pos),
        _ => {
            let p = super::api::lua_integer(stack.number_at(function));
            if p <= pos as i64 || p > inp.bytes.len() as i64 + 1 {
                return Err("invalid position returned by match-time capture".into());
            }
            Some((p - 1) as usize)
        }
    };
    let Some(newpos) = newpos else {
        stack.set_top(function - 1);
        return Ok(None);
    };
    // The extra results take the place of the values of nested captures.
    let extra = (results - 1).max(0);
    if extra > MAX_RUNTIME_RESULTS {
        return Err("too many results in match-time capture".into());
    }
    buf.caps.truncate(open);
    while buf.dynmarks.last().is_some_and(|&(index, _)| index >= open) {
        buf.dynmarks.pop();
    }
    let start = buf.dynmarks.last().map_or(0, |&(_, end)| end);
    let first = frame.dynamic_base() + 1 + start;
    for k in 0..extra {
        stack.push_copy(function + 1 + k);
        stack.replace(first + k);
    }
    stack.set_top(first + extra - 1);
    if extra > 0 {
        buf.caps.push(Entry {
            kind: Kind::Dyn,
            pos: entry.pos,
            len: newpos - entry.pos,
            idx: start as u32,
            n: extra as u32,
        });
        buf.dynmarks.push((open, start + extra));
    }
    Ok(Some(newpos))
}

// LPeg matches structurally valid UTF-8 encodings, including surrogate code points.
fn decode_utf_range(bytes: &[u8]) -> Option<(u32, usize)> {
    let first = *bytes.first()?;
    let (width, mask, minimum) = match first {
        0x00..=0x7f => return Some((first.into(), 1)),
        0xc2..=0xdf => (2, 0x1f, 0x80),
        0xe0..=0xef => (3, 0x0f, 0x800),
        0xf0..=0xf4 => (4, 0x07, 0x10000),
        _ => return None,
    };
    let mut value = u32::from(first & mask);
    for &byte in bytes.get(1..width)? {
        if byte & 0xc0 != 0x80 {
            return None;
        }
        value = (value << 6) | u32::from(byte & 0x3f);
    }
    (minimum..=0x10ffff)
        .contains(&value)
        .then_some((value, width))
}
