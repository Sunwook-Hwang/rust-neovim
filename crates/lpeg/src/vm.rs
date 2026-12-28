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
use super::compile::{Arm, Inst, Program};
use super::stack::{MatchError, Stack, Type};
use super::tree::Cap;

/// Minimum capacity of the backtrack stack.
pub(crate) const MIN_STACK: usize = 400;

/// Index of the subject among the arguments.
pub(crate) const SUBJECT: i32 = 2;

/// `SHRT_MAX`: how many values one match-time capture may return.
const MAX_RUNTIME_RESULTS: i32 = 32767;

/// The position of an entry that is a return address.
const CALL: usize = usize::MAX;

/// An entry of the backtrack stack.
#[derive(Clone, Copy, Default)]
struct Choice {
    pc: u32,
    caps: u32,
    pos: usize,
}

/// Reusable match buffers.
#[derive(Default)]
pub(crate) struct Buffers {
    /// The backtrack stack, and room for more of it.
    stack: Vec<Choice>,
    pub caps: Vec<Entry>,
    /// (capture-list index, number of match-time values up to its last) for
    /// each `Dyn` entry, in list order. The values are on the Lua stack.
    dynmarks: Vec<(usize, i32)>,
}

impl Buffers {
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

/// Where the machine is.
struct State {
    /// Index of the instruction.
    pc: usize,
    pos: usize,
    /// Index of the top entry of the backtrack stack.
    top: usize,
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
    let limit = inp.max_stack.max(MIN_STACK);
    buf.stack.truncate(limit);
    if buf.stack.is_empty() {
        buf.stack.resize(64, Choice::default());
    }
    // The entry that ends the match.
    buf.stack[0] = Choice {
        pc: prog.no_match,
        caps: 0,
        pos: init,
    };
    let mut state = State {
        pc: 0,
        pos: init,
        top: 0,
    };
    let end = loop {
        advance(prog, inp.bytes, &mut state, buf);
        match prog.code[state.pc] {
            Inst::End => break Some(state.pos),
            Inst::NoMatch => break None,
            Inst::CloseRunTime => match run_time(prog, inp, state.pos, buf)? {
                Some(pos) => {
                    state.pos = pos;
                    state.pc += 1;
                }
                None => state.pc = prog.fail as usize,
            },
            // No room on the backtrack stack.
            _ => {
                let room = buf.stack.len();
                if room == limit {
                    return Err(overflow(inp.max_stack));
                }
                buf.stack.resize((room * 2).min(limit), Choice::default());
            }
        }
    };
    buf.settle_dynamic_values(inp.stack, inp.frame);
    Ok(end)
}

/// Lets the machine run up to an instruction that it cannot handle itself, the
/// one at `state.pc`.
///
/// It needs nothing of Lua. Inlined into its caller, which does, the loop
/// loses the registers for the program and the position, and every instruction
/// loads them from the stack.
#[inline(never)]
fn advance(prog: &Program, s: &[u8], state: &mut State, buf: &mut Buffers) {
    let code = &prog.code[..];
    let len = s.len();
    let stack = &mut buf.stack[..];
    let caps = &mut buf.caps;
    let State {
        mut pc,
        mut pos,
        mut top,
    } = *state;
    loop {
        // Each arm either continues with the next instruction or falls
        // through to the failure code below.
        let inst = &code[pc];
        match *inst {
            Inst::Any => {
                if pos < len {
                    pos += 1;
                    pc += 1;
                    continue;
                }
            }
            Inst::AnyN(n) => {
                if len - pos >= n as usize {
                    pos += n as usize;
                    pc += 1;
                    continue;
                }
            }
            Inst::Char(c) => {
                if pos < len && s[pos] == c {
                    pos += 1;
                    pc += 1;
                    continue;
                }
            }
            Inst::Set(i) => {
                if pos < len && prog.sets[i as usize].has(s[pos]) {
                    pos += 1;
                    pc += 1;
                    continue;
                }
            }
            Inst::Word(n, shift, ref word) => {
                if starts_with(&s[pos..], n, shift, word) {
                    pos += n as usize;
                    pc += 1;
                    continue;
                }
            }
            Inst::Try(n, shift, ref word, entries, t) => {
                if top + 1 + entries as usize >= stack.len() {
                    break;
                }
                if starts_with(&s[pos..], n, shift, word) {
                    pos += n as usize;
                    pc += 1;
                } else {
                    pc = t as usize;
                }
                continue;
            }
            Inst::Str(i) => {
                let lit = &prog.strs[i as usize];
                if s[pos..].starts_with(lit) {
                    pos += lit.len();
                    pc += 1;
                    continue;
                }
            }
            Inst::UtfRange(lo, hi) => {
                if let Some((value, width)) = decode_utf_range(&s[pos..])
                    && (lo..=hi).contains(&value)
                {
                    pos += width;
                    pc += 1;
                    continue;
                }
            }
            Inst::Span(i) => {
                let set = &prog.sets[i as usize];
                while pos < len && set.has(s[pos]) {
                    pos += 1;
                }
                pc += 1;
                continue;
            }
            Inst::TestAny(t) => {
                if pos >= len {
                    pc = t as usize;
                } else {
                    pc += 1;
                }
                continue;
            }
            Inst::TestChar(c, t) => {
                if pos >= len || s[pos] != c {
                    pc = t as usize;
                } else {
                    pc += 1;
                }
                continue;
            }
            Inst::TestSet(i, t) => {
                if pos >= len || !prog.sets[i as usize].has(s[pos]) {
                    pc = t as usize;
                } else {
                    pc += 1;
                }
                continue;
            }
            Inst::NextAny(t) => {
                if pos < len {
                    pos += 1;
                    pc += 1;
                } else {
                    pc = t as usize;
                }
                continue;
            }
            Inst::NextChar(c, t) => {
                if pos < len && s[pos] == c {
                    pos += 1;
                    pc += 1;
                } else {
                    pc = t as usize;
                }
                continue;
            }
            Inst::NextSet(i, t) => {
                if pos < len && prog.sets[i as usize].has(s[pos]) {
                    pos += 1;
                    pc += 1;
                } else {
                    pc = t as usize;
                }
                continue;
            }
            Inst::LoopChar(c, t) => {
                if pos < len && s[pos] == c {
                    pos += 1;
                    pc = t as usize;
                } else {
                    pc += 1;
                }
                continue;
            }
            Inst::LoopSet(i, t) => {
                if pos < len && prog.sets[i as usize].has(s[pos]) {
                    pos += 1;
                    pc = t as usize;
                } else {
                    pc += 1;
                }
                continue;
            }
            Inst::Switch(n, start) => {
                let arm = arm(prog, n, start, s.get(pos));
                pc = arm.target as usize;
                pos += arm.consumed as usize;
                if arm.commit {
                    let entry = &mut stack[top];
                    entry.pos = pos;
                    entry.caps = caps.len() as u32;
                }
                continue;
            }
            Inst::Behind(n) => {
                if pos >= n as usize {
                    pos -= n as usize;
                    pc += 1;
                    continue;
                }
            }
            Inst::Ret => {
                pc = stack[top].pc as usize;
                top -= 1;
                continue;
            }
            Inst::End | Inst::NoMatch | Inst::CloseRunTime => break,
            Inst::Choice(t) => {
                let Some(entry) = stack.get_mut(top + 1) else {
                    break;
                };
                *entry = Choice {
                    pc: t,
                    caps: caps.len() as u32,
                    pos,
                };
                top += 1;
                pc += 1;
                continue;
            }
            Inst::Jmp(t) => {
                pc = t as usize;
                continue;
            }
            Inst::Call(t) => {
                let Some(entry) = stack.get_mut(top + 1) else {
                    break;
                };
                entry.pc = pc as u32 + 1;
                entry.pos = CALL;
                top += 1;
                pc = t as usize;
                continue;
            }
            Inst::Leaf(t) => {
                if top + 1 >= stack.len() {
                    break;
                }
                pc = t as usize;
                continue;
            }
            Inst::Commit(t) => {
                top -= 1;
                pc = t as usize;
                continue;
            }
            Inst::PartialCommit(t) => {
                let entry = &mut stack[top];
                entry.pos = pos;
                entry.caps = caps.len() as u32;
                pc = t as usize;
                continue;
            }
            Inst::CommitChar(c, t) => {
                let entry = &mut stack[top];
                entry.pos = pos;
                entry.caps = caps.len() as u32;
                if pos < len && s[pos] == c {
                    pos += 1;
                    pc = t as usize;
                    continue;
                }
            }
            Inst::CommitSwitch(n, start) => {
                let entry = &mut stack[top];
                entry.pos = pos;
                entry.caps = caps.len() as u32;
                let arm = arm(prog, n, start, s.get(pos));
                pc = arm.target as usize;
                pos += arm.consumed as usize;
                if arm.commit {
                    let entry = &mut stack[top];
                    entry.pos = pos;
                    entry.caps = caps.len() as u32;
                }
                continue;
            }
            Inst::CommitSet(i, t) => {
                let entry = &mut stack[top];
                entry.pos = pos;
                entry.caps = caps.len() as u32;
                if pos < len && prog.sets[i as usize].has(s[pos]) {
                    pos += 1;
                    pc = t as usize;
                    continue;
                }
            }
            Inst::BackCommit(t) => {
                let entry = stack[top];
                top -= 1;
                pos = entry.pos;
                caps.truncate(entry.caps as usize);
                pc = t as usize;
                continue;
            }
            Inst::FailTwice => top -= 1,
            Inst::Fail => {}
            Inst::OpenCap(d) => {
                caps.push(Entry {
                    kind: Kind::Open,
                    pos,
                    len: 0,
                    idx: d,
                    n: 0,
                });
                pc += 1;
                continue;
            }
            Inst::CloseCap => {
                // An open entry without nested captures becomes full.
                match caps.last_mut() {
                    Some(e) if e.kind == Kind::Open => {
                        e.kind = Kind::Full;
                        e.len = pos - e.pos;
                    }
                    _ => caps.push(Entry {
                        kind: Kind::Close,
                        pos,
                        len: 0,
                        idx: 0,
                        n: 0,
                    }),
                }
                pc += 1;
                continue;
            }
            Inst::FullCap(d, l) => {
                let l = l as usize;
                caps.push(Entry {
                    kind: Kind::Full,
                    pos: pos - l,
                    len: l,
                    idx: d,
                    n: 0,
                });
                pc += 1;
                continue;
            }
        }
        // Failure: back to the last choice point, without the captures made
        // since. The first entry of the stack is one.
        let mut entry;
        loop {
            entry = stack[top];
            // There is no entry left when the first one is taken.
            top = top.wrapping_sub(1);
            if entry.pos != CALL {
                break;
            }
        }
        pos = entry.pos;
        pc = entry.pc as usize;
        caps.truncate(entry.caps as usize);
    }
    *state = State { pc, pos, top };
}

/// Where switch `n`, whose arms start at `start`, leads for `character`.
fn arm<'a>(prog: &'a Program, n: u32, start: u32, character: Option<&u8>) -> &'a Arm {
    let arm = character.map_or(0, |&c| prog.switches[n as usize][c as usize]);
    &prog.arms[start as usize + arm as usize]
}

/// Whether `s` starts with the first `n` characters of `word`; `shift` is
/// `64 - 8 * n`.
fn starts_with(s: &[u8], n: u8, shift: u8, word: &[u8; 8]) -> bool {
    if let Some(characters) = s.first_chunk::<8>() {
        let differ = u64::from_le_bytes(*characters) ^ u64::from_le_bytes(*word);
        differ.wrapping_shl(shift.into()) == 0
    } else {
        s.starts_with(&word[..n as usize])
    }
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
        // LPeg lets it replace the position (it does not set the limit here).
        base: 0,
        accumulated: false,
        end: 0,
    };
    eval.push_constant(*f);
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
            let p = lua_integer(stack.number_at(function));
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

/// LuaJIT truncates finite numbers and gives `INT64_MIN` when one does not fit.
fn lua_integer(number: f64) -> i64 {
    const MIN: f64 = i64::MIN as f64;
    if (MIN..-MIN).contains(&number) {
        number as i64
    } else {
        i64::MIN
    }
}
