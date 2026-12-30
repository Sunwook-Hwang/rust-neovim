//! The functions of the `lpeg` table and of the metatable of patterns.
//!
//! They work on the Lua stack as the C library does: a pattern is a userdata
//! with its encoded tree ([`super::encoded`]), and the Lua values its nodes
//! name are in the userdata's environment (the `ktable` of LPeg). Argument
//! checks and their order are those of LPeg 1.1, because its error messages
//! can be seen.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::CStr;
use std::hash::{BuildHasherDefault, Hasher};
use std::rc::Rc;

use super::capture::{Eval, Frame};
use super::compile::{self, Program};
use super::encoded::{self, Capture, Encoded, Op, Traits};
use super::stack::{MatchError, Stack, Type};
use super::tree::{
    self, Cap, CharSet, Grammar, GrammarErr, Key, MAX_BEHIND, MAX_RULES, Node, P, Resolver, Rule,
};
use super::vm::{self, MatchInput};
use super::{LpErr, StackScope};

/// Largest value accepted by `lpeg.setmaxstack`.
const MAX_STACK_LIMIT: i64 = 21_474_836;

/// Largest index of `lpeg.Carg` and of numbered captures.
const MAX_INDEX: i32 = 32767;

/// Largest number of Lua values in a pattern.
const MAX_KEYS: u32 = u16::MAX as u32;

/// Largest pattern, in bytes. A longer userdata does not fit into LuaJIT.
const MAX_BYTES: usize = 0x7fff_ff00;

const TOO_MANY_KEYS: &str = "too many Lua values in pattern";
const NO_DEBUG: &str = "function only implemented in debug mode";

/// The keys of [`PROGRAMS`] are numbers that count up.
#[derive(Default)]
struct IdHasher(u64);

impl Hasher for IdHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.write_u64(u64::from(byte));
        }
    }
    fn write_u64(&mut self, id: u64) {
        self.0 = (self.0 ^ id).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    }
}

type Programs = HashMap<u64, Rc<Program>, BuildHasherDefault<IdHasher>>;

thread_local! {
    /// The programs of the patterns that were used in a match, by the number of
    /// the pattern. The finalizer of a pattern takes its program out.
    static PROGRAMS: RefCell<Programs> = RefCell::default();
    /// The buffers of the last match, for the next one. A match in a function
    /// that a match calls has its own.
    static BUFFERS: Cell<Option<Box<vm::Buffers>>> = const { Cell::new(None) };
    /// The memory of the last pattern that was put together, for the next one.
    static SCRATCH: Cell<Vec<u8>> = const { Cell::new(Vec::new()) };
    /// Set by `lpeg.setmaxstack`.
    static MAX_STACK: Cell<usize> = const { Cell::new(vm::MIN_STACK) };
}

macro_rules! functions {
    ($($name:literal => $function:ident,)*) => {
        #[derive(Clone, Copy)]
        pub enum Function {
            $($function,)*
        }

        /// The functions and their names. The names with `__` go into the
        /// metatable of patterns, the others into the library table.
        pub const FUNCTIONS: &[(&CStr, Function)] = &[$(($name, Function::$function),)*];
    };
}

functions! {
    c"P" => P,
    c"R" => R,
    c"S" => S,
    c"utfR" => UtfR,
    c"V" => V,
    c"B" => B,
    c"C" => C,
    c"Ct" => Ct,
    c"Cs" => Cs,
    c"Carg" => Carg,
    c"Cb" => Cb,
    c"Cc" => Cc,
    c"Cf" => Cf,
    c"Cmt" => Cmt,
    c"Cg" => Cg,
    c"Cp" => Cp,
    c"type" => Type,
    c"setmaxstack" => SetMaxStack,
    c"locale" => Locale,
    c"pcode" => Pcode,
    c"ptree" => Ptree,
    c"__gc" => Gc,
    c"__add" => Add,
    c"__sub" => Sub,
    c"__mul" => Mul,
    c"__div" => Div,
    c"__mod" => Mod,
    c"__pow" => Pow,
    c"__unm" => Unm,
    c"__len" => Len,
}

type Outcome = Result<i32, MatchError>;

/// Calls a function with the arguments in the frame of `stack`. Returns the
/// number of results on its top.
pub fn call<S: Stack>(function: Function, stack: S) -> Outcome {
    match function {
        Function::P => {
            if stack.top() == 0 {
                return Err(MatchError::argument(1, "value expected"));
            }
            operand(&stack, 1)?;
            stack.push_copy(1);
            Ok(1)
        }
        Function::R => range(stack),
        Function::S => {
            let mut set = CharSet::EMPTY;
            for &byte in stack.check_bytes(1) {
                set.insert(byte);
            }
            leaf(stack, Op::from_set(set))
        }
        Function::UtfR => utf_range(stack),
        Function::V => open_call(stack),
        Function::B => behind(stack),
        Function::C => capture(stack, Capture::Simple, 0),
        Function::Ct => capture(stack, Capture::Table, 0),
        Function::Cs => capture(stack, Capture::Subst, 0),
        Function::Carg => {
            // LPeg converts numbers to a C int.
            let index = stack.check_integer(1) as i32;
            if !(1..=MAX_INDEX).contains(&index) {
                return Err(MatchError::argument(1, "invalid argument index"));
            }
            empty_capture(stack, Capture::Arg, index as u32, NO_KEYS)
        }
        Function::Cb => {
            if stack.top() == 0 {
                return Err(MatchError::argument(1, "value expected"));
            }
            let (keys, key) = add_key(stack, None, 1)?;
            empty_capture(stack, Capture::Back, key.0.into(), keys)
        }
        Function::Cc => constants(stack),
        Function::Cf => {
            stack.check_type(2, Type::Function);
            keyed_capture(stack, Capture::Fold)
        }
        Function::Cmt => {
            stack.check_type(2, Type::Function);
            keyed_capture(stack, Capture::RunTime)
        }
        Function::Cg => match stack.type_at(2) {
            Type::None | Type::Nil => capture(stack, Capture::Group, 0),
            _ => keyed_capture(stack, Capture::Group),
        },
        Function::Cp => empty_capture(stack, Capture::Position, 0, NO_KEYS),
        Function::Type => {
            if stack.pattern_at(1).is_some() {
                stack.push_bytes(b"pattern");
            } else {
                stack.push_nil();
            }
            Ok(1)
        }
        Function::SetMaxStack => {
            let limit = stack.check_integer(1);
            if !(1..=MAX_STACK_LIMIT).contains(&limit) {
                return Err(MatchError::argument(1, "out of range"));
            }
            MAX_STACK.set(limit as usize);
            Ok(0)
        }
        Function::Locale => locale(stack),
        Function::Pcode => {
            pattern(&stack, 1)?;
            Err(NO_DEBUG.into())
        }
        Function::Ptree => {
            let pattern = operand(&stack, 1)?;
            if stack.bool_at(2) {
                compiled(stack, 1, &pattern)?;
            }
            Err(NO_DEBUG.into())
        }
        Function::Gc => {
            let id = pattern(&stack, 1)?.id;
            // The thread may be past the destruction of its locals.
            let _ = PROGRAMS.try_with(|programs| programs.borrow_mut().remove(&id));
            Ok(0)
        }
        Function::Add => choice(stack),
        Function::Sub => difference(stack),
        Function::Mul => sequence(stack),
        Function::Div => match stack.type_at(2) {
            Type::String => keyed_capture(stack, Capture::Str),
            Type::Table => keyed_capture(stack, Capture::Query),
            Type::Function => keyed_capture(stack, Capture::Func),
            Type::Number => {
                let number = stack.check_integer(2) as i32;
                operand(&stack, 1)?;
                if !(0..=MAX_INDEX).contains(&number) {
                    return Err(MatchError::argument(1, "invalid number"));
                }
                capture(stack, Capture::Num, number as u32)
            }
            other => Err(format!("unexpected {} as 2nd operand to LPeg '/'", other.name()).into()),
        },
        Function::Mod => keyed_capture(stack, Capture::Accumulator),
        Function::Pow => repeat(stack),
        Function::Unm => unary(stack, Op::Not, |_| Traits::PREDICATE),
        Function::Len => unary(stack, Op::And, |operand| Traits {
            nullable: true,
            ..operand
        }),
    }
}

/// The Lua values of a new pattern: how many, and the index of their table on
/// the stack.
#[derive(Clone, Copy)]
struct Keys {
    count: u32,
    table: i32,
}

const NO_KEYS: Keys = Keys { count: 0, table: 0 };

/// Pushes a new pattern with the nodes that `write` appends.
fn create<S: Stack>(
    stack: S,
    traits: Traits,
    keys: Keys,
    write: impl FnOnce(&mut Vec<u8>),
) -> Outcome {
    let mut bytes = SCRATCH.take();
    encoded::header(&mut bytes, traits, keys.count);
    write(&mut bytes);
    check_size(stack, bytes.len())?;
    stack.push_pattern(&bytes);
    // Not the memory of one large pattern for ever.
    if bytes.capacity() <= 1 << 16 {
        SCRATCH.set(bytes);
    }
    if keys.count > 0 {
        let pattern = stack.top();
        stack.push_copy(keys.table);
        stack.set_environment(pattern);
    }
    Ok(1)
}

/// LuaJIT's own error when a userdata of `size` bytes is too large.
fn check_size<S: Stack>(stack: S, size: usize) -> Result<(), MatchError> {
    if size > MAX_BYTES {
        stack.push_bytes(b"userdata length overflow");
        return Err(MatchError::Raised);
    }
    Ok(())
}

fn leaf<S: Stack>(stack: S, op: Op) -> Outcome {
    let traits = if matches!(op, Op::True) {
        Traits::SUCCEEDS
    } else {
        Traits::CONSUMES
    };
    create(stack, traits, NO_KEYS, |out| op.write(out))
}

/// The pattern at `index`, which has to be one.
fn pattern<S: Stack>(stack: &S, index: i32) -> Result<Encoded<'_>, MatchError> {
    stack
        .pattern_at(index)
        .and_then(Encoded::read)
        .ok_or_else(|| stack.no_pattern(index))
}

/// The pattern that the argument at `index` stands for; it takes its place.
fn operand<S: Stack>(stack: &S, index: i32) -> Result<Encoded<'_>, MatchError> {
    if let Some(pattern) = stack.pattern_at(index).and_then(Encoded::read) {
        return Ok(pattern);
    }
    convert(*stack, index)?;
    pattern(stack, index)
}

fn convert<S: Stack>(stack: S, index: i32) -> Result<(), MatchError> {
    let top = stack.top();
    match stack.type_at(index) {
        Type::String => leaf(
            stack,
            match stack.bytes_at(index) {
                [] => Op::True,
                [byte] => Op::Char(*byte),
                text => Op::Str(text),
            },
        ),
        Type::Number => match stack.check_integer(index) as i32 {
            0 => leaf(stack, Op::True),
            count @ 1.. => leaf(stack, Op::Any(count as u32)),
            count => create(stack, Traits::PREDICATE, NO_KEYS, |out| {
                Op::Any(count.unsigned_abs()).write(out);
                Op::Not.write(out);
            }),
        },
        Type::Boolean if stack.bool_at(index) => leaf(stack, Op::True),
        Type::Boolean => leaf(stack, Op::False),
        Type::Table => grammar(stack, index),
        Type::Function => {
            let (keys, key) = add_key(stack, None, index)?;
            empty_capture(stack, Capture::RunTime, key.0.into(), keys)
        }
        _ => Err(stack.no_pattern(index)),
    }?;
    stack.replace(index);
    stack.set_top(top);
    Ok(())
}

/// Pushes the table of the Lua values of a new pattern: those of the pattern at
/// `base`, if any, and the value at `value`. Nil needs no place.
fn add_key<S: Stack>(
    stack: S,
    base: Option<(i32, u32)>,
    value: i32,
) -> Result<(Keys, Key), MatchError> {
    let old = base.map_or(0, |(_, count)| count);
    let is_nil = matches!(stack.type_at(value), Type::Nil | Type::None);
    if old >= MAX_KEYS && !is_nil {
        return Err(TOO_MANY_KEYS.into());
    }
    stack.new_array(old + 1);
    let table = stack.top();
    if let Some((index, 1..)) = base {
        stack.push_environment(index);
        copy_values(stack, table + 1, old, table, 0);
        stack.set_top(table);
    }
    if is_nil {
        return Ok((Keys { count: old, table }, Key::NIL));
    }
    let count = old + 1;
    stack.push_copy(value);
    stack.raw_seti(table, count as i32);
    Ok((Keys { count, table }, Key(count as u16)))
}

/// Copies `count` values from one table to another, `shift` places further.
fn copy_values<S: Stack>(stack: S, from: i32, count: u32, to: i32, shift: u32) {
    for key in 1..=count as i32 {
        stack.raw_geti(from, key);
        stack.raw_seti(to, key + shift as i32);
    }
}

/// The Lua values of a pattern of its two arguments, and how much further those of the
/// second one are in it. Patterns with the same values share their table.
fn join_keys<S: Stack>(
    stack: S,
    first: &Encoded,
    second: &Encoded,
) -> Result<(Keys, u32), MatchError> {
    check_size(stack, first.body.len() + second.body.len())?;
    let (first, first_count) = (1, first.keys);
    let (second, second_count) = (2, second.keys);
    if second_count == 0 {
        return Ok((same_keys(stack, first, first_count), 0));
    }
    if first_count == 0 {
        return Ok((same_keys(stack, second, second_count), 0));
    }
    let table = stack.top() + 1;
    stack.push_environment(first);
    stack.push_environment(second);
    if stack.raw_equal(table, table + 1) {
        let count = first_count;
        return Ok((Keys { count, table }, 0));
    }
    let count = first_count + second_count;
    if count > MAX_KEYS {
        return Err(TOO_MANY_KEYS.into());
    }
    stack.new_array(count);
    copy_values(stack, table, first_count, table + 2, 0);
    copy_values(stack, table + 1, second_count, table + 2, first_count);
    let table = table + 2;
    Ok((Keys { count, table }, first_count))
}

/// The `count` Lua values of the pattern at `index`, for another pattern.
fn same_keys<S: Stack>(stack: S, index: i32, count: u32) -> Keys {
    if count == 0 {
        return NO_KEYS;
    }
    stack.push_environment(index);
    let table = stack.top();
    Keys { count, table }
}

fn range<S: Stack>(stack: S) -> Outcome {
    let mut set = CharSet::EMPTY;
    for index in 1..=stack.top() {
        let &[low, high] = stack.check_bytes(index) else {
            let text = "range must have two characters";
            return Err(MatchError::argument(index, text));
        };
        if low <= high {
            set = set.union(&CharSet::range(low, high));
        }
    }
    leaf(stack, Op::from_set(set))
}

fn utf_range<S: Stack>(stack: S) -> Outcome {
    let low = stack.check_integer(1) as u64;
    let high = stack.check_integer(2) as u64;
    if low > high {
        return Err(MatchError::argument(2, "empty range"));
    }
    if high <= 0x7f {
        let set = CharSet::range(low as u8, high as u8);
        return leaf(stack, Op::from_set(set));
    }
    // LPeg goes on with C ints, and looks at the whole number only where the int needs four bytes.
    let is_wrong = |&end: &u64| end as i32 > 0xffff && end > 0x10ffff;
    if let Some(wrong) = [low, high].iter().position(is_wrong) {
        let argument = wrong as i32 + 1;
        return Err(MatchError::argument(argument, "invalid code point"));
    }
    leaf(stack, Op::UtfRange(low as u32, high as u32))
}

fn open_call<S: Stack>(stack: S) -> Outcome {
    let call = |keys, key| {
        create(stack, Traits::CONSUMES, keys, |out| {
            Op::Open(key).write(out)
        })
    };
    match stack.type_at(1) {
        Type::Nil => Err(MatchError::argument(1, "non-nil value expected")),
        // The original pushes the new pattern before it looks at the
        // argument, so without any the pattern is its own key.
        Type::None => {
            stack.new_array(1);
            let table = stack.top();
            call(Keys { count: 1, table }, Key(1))?;
            stack.push_copy(table + 1);
            stack.raw_seti(table, 1);
            Ok(1)
        }
        _ => {
            let (keys, key) = add_key(stack, None, 1)?;
            call(keys, key)
        }
    }
}

fn behind<S: Stack>(stack: S) -> Outcome {
    let _scope = StackScope::enter();
    let operand = operand(&stack, 1)?;
    let tree = tree_of(stack, 1, &operand)?;
    let error = |error| tree_error(stack, 1, error);
    let Some(len) = tree::fixed_len(&tree, None, &mut Vec::new(), 0).map_err(error)? else {
        let text = "pattern may not have fixed length";
        return Err(MatchError::argument(1, text));
    };
    if tree::has_captures(&tree, None, &mut Vec::new(), 0).map_err(error)? {
        return Err(MatchError::argument(1, "pattern have captures"));
    }
    if len > MAX_BEHIND {
        return Err(MatchError::argument(1, "pattern too long to look behind"));
    }
    unary(stack, Op::Behind(len), |_| Traits::PREDICATE)
}

/// A node around the first argument.
fn unary<S: Stack>(stack: S, op: Op, traits: fn(Traits) -> Traits) -> Outcome {
    let operand = operand(&stack, 1)?;
    let keys = same_keys(stack, 1, operand.keys);
    create(stack, traits(operand.traits), keys, |out| {
        encoded::append(out, operand.body, 0);
        op.write(out);
    })
}

/// A capture of the first argument without a Lua value.
fn capture<S: Stack>(stack: S, kind: Capture, number: u32) -> Outcome {
    unary(stack, Op::Capture(kind, number), |operand| operand)
}

/// A capture of the first argument with the second one as its Lua value.
fn keyed_capture<S: Stack>(stack: S, kind: Capture) -> Outcome {
    let operand = operand(&stack, 1)?;
    let (keys, key) = add_key(stack, Some((1, operand.keys)), 2)?;
    let traits = Traits {
        nofail: operand.traits.nofail && kind != Capture::RunTime,
        ..operand.traits
    };
    create(stack, traits, keys, |out| {
        encoded::append(out, operand.body, 0);
        Op::Capture(kind, key.0.into()).write(out);
    })
}

/// A capture that matches the empty string.
fn empty_capture<S: Stack>(stack: S, kind: Capture, number: u32, keys: Keys) -> Outcome {
    let traits = Traits {
        nullable: true,
        nofail: kind != Capture::RunTime,
    };
    create(stack, traits, keys, |out| {
        Op::True.write(out);
        Op::Capture(kind, number).write(out);
    })
}

fn constants<S: Stack>(stack: S) -> Outcome {
    let arguments = stack.top();
    if arguments == 0 {
        return leaf(stack, Op::True);
    }
    stack.new_array(arguments as u32);
    let table = stack.top();
    let mut count = 0u16;
    let mut list = Vec::with_capacity(arguments as usize * 2);
    for index in 1..=arguments {
        let key = if stack.type_at(index) == Type::Nil {
            Key::NIL
        } else {
            count += 1;
            stack.push_copy(index);
            stack.raw_seti(table, count.into());
            Key(count)
        };
        list.extend(key.0.to_le_bytes());
    }
    let count = count.into();
    create(stack, Traits::SUCCEEDS, Keys { count, table }, |out| {
        Op::True.write(out);
        Op::Const(&list).write(out);
    })
}

/// `a + b`. When `a` cannot fail, `b` is unreachable and LPeg drops it.
fn choice<S: Stack>(stack: S) -> Outcome {
    let first = operand(&stack, 1)?;
    let second = operand(&stack, 2)?;
    if let (Some(a), Some(b)) = (first.as_charset(), second.as_charset()) {
        return leaf(stack, Op::from_set(a.union(&b)));
    }
    if first.traits.nofail || second.is(Op::False) {
        stack.push_copy(1);
        return Ok(1);
    }
    if first.is(Op::False) {
        stack.push_copy(2);
        return Ok(1);
    }
    let (keys, shift) = join_keys(stack, &first, &second)?;
    let traits = Traits {
        nullable: first.traits.nullable || second.traits.nullable,
        nofail: second.traits.nofail,
    };
    create(stack, traits, keys, |out| {
        encoded::append(out, first.body, 0);
        encoded::append(out, second.body, shift);
        Op::Choice.write(out);
    })
}

/// `a * b`.
fn sequence<S: Stack>(stack: S) -> Outcome {
    let first = operand(&stack, 1)?;
    let second = operand(&stack, 2)?;
    if first.is(Op::False) || second.is(Op::True) {
        stack.push_copy(1);
        return Ok(1);
    }
    if first.is(Op::True) {
        stack.push_copy(2);
        return Ok(1);
    }
    let (keys, shift) = join_keys(stack, &first, &second)?;
    let traits = Traits {
        nullable: first.traits.nullable && second.traits.nullable,
        nofail: first.traits.nofail && second.traits.nofail,
    };
    create(stack, traits, keys, |out| {
        encoded::append(out, first.body, 0);
        encoded::append(out, second.body, shift);
        Op::Seq.write(out);
    })
}

/// `a - b`: not `b`, then `a`.
fn difference<S: Stack>(stack: S) -> Outcome {
    let first = operand(&stack, 1)?;
    let second = operand(&stack, 2)?;
    if let (Some(a), Some(b)) = (first.as_charset(), second.as_charset()) {
        return leaf(stack, Op::from_set(a.minus(&b)));
    }
    let (keys, shift) = join_keys(stack, &first, &second)?;
    let traits = Traits {
        nullable: first.traits.nullable,
        nofail: false,
    };
    create(stack, traits, keys, |out| {
        encoded::append(out, second.body, shift);
        Op::Not.write(out);
        encoded::append(out, first.body, 0);
        Op::Seq.write(out);
    })
}

/// `p^n`: at least `n` repetitions when `n >= 0`, at most `-n` otherwise.
fn repeat<S: Stack>(stack: S) -> Outcome {
    let count = stack.check_integer(2) as i32;
    let operand = operand(&stack, 1)?;
    if count < 0 {
        let op = Op::RepMax(count.unsigned_abs());
        return unary(stack, op, |_| Traits::SUCCEEDS);
    }
    if operand.traits.nullable {
        return Err("loop body may accept empty string".into());
    }
    let copies = count as usize + 1;
    check_size(stack, (operand.body.len() + 1).saturating_mul(copies))?;
    let keys = same_keys(stack, 1, operand.keys);
    let traits = if count == 0 {
        Traits::SUCCEEDS
    } else {
        Traits::CONSUMES
    };
    // The sequence as it is, not simplified as `*` simplifies it.
    create(stack, traits, keys, |out| {
        for _ in 0..copies {
            encoded::append(out, operand.body, 0);
        }
        Op::Rep.write(out);
        for _ in 0..count {
            Op::Seq.write(out);
        }
    })
}

/// A name as error messages show it: a C string.
pub(crate) fn shown_name(name: &[u8]) -> &[u8] {
    name.split(|&byte| byte == 0).next().unwrap_or_default()
}

/// The name of a grammar rule at `index`, as error messages show it.
fn rule_name<S: Stack>(stack: S, index: i32) -> Vec<u8> {
    let kind = stack.type_at(index);
    if !matches!(kind, Type::String | Type::Number) {
        return format!("(a {})", kind.name()).into_bytes();
    }
    stack.push_copy(index);
    let copy = stack.top();
    let name = shown_name(stack.bytes_at(copy)).to_vec();
    stack.set_top(copy - 1);
    name
}

fn rule_error<S: Stack>(stack: S, start: &str, index: i32, end: &str) -> MatchError {
    let name = rule_name(stack, index);
    [start.as_bytes(), &name, end.as_bytes()].concat().into()
}

/// The error with the names from the pattern at `index`.
fn tree_error<S: Stack>(stack: S, index: i32, error: LpErr) -> MatchError {
    match error {
        LpErr::Text(text) => text.into(),
        LpErr::OpenCall(key) => {
            stack.push_environment(index);
            stack.raw_geti(stack.top(), key.0.into());
            rule_error(stack, "rule '", stack.top(), "' used outside a grammar")
        }
    }
}

/// The tree of the pattern at `index`.
fn tree_of<S: Stack>(stack: S, index: i32, pattern: &Encoded) -> Result<P, MatchError> {
    encoded::decode(pattern.body, 0).ok_or_else(|| stack.no_pattern(index))
}

/// Pushes the grammar of the table at `index`.
///
/// Above the table `positions` (rule names to numbers from 1) each rule has two
/// places on the stack, its name and its pattern.
fn grammar<S: Stack>(stack: S, index: i32) -> Outcome {
    let _scope = StackScope::enter();
    let positions = stack.top() + 1;
    let (first_key, first_rule) = (positions + 1, positions + 2);
    stack.new_table();
    stack.raw_geti(index, 1);
    // A string or a number is the name of the initial rule; anything else
    // is the rule itself.
    if matches!(stack.type_at(first_key), Type::String | Type::Number) {
        stack.push_copy(first_key);
        stack.get(index);
    } else {
        stack.push_number(1.0);
        stack.insert(first_key);
    }
    // For these LPeg shows the metatable, which it has just compared, in place of the name.
    let is_other_object =
        |value| stack.type_at(value) == Type::Userdata && stack.has_metatable(value);
    if stack.pattern_at(first_rule).is_none() {
        return Err(match stack.type_at(first_rule) {
            Type::Nil => "grammar has no initial rule".into(),
            _ if is_other_object(first_rule) => "initial rule '(null)' is not a pattern".into(),
            _ => rule_error(stack, "initial rule '", first_key, "' is not a pattern"),
        });
    }
    let place = |rule: i32| {
        stack.push_copy(first_key + 2 * rule);
        stack.push_number(f64::from(rule + 1));
        stack.raw_set(positions);
    };
    place(0);
    let mut count = 1;
    stack.push_nil();
    while stack.next(index) {
        let key = stack.top() - 1;
        if stack.number_at(key) == 1.0 || stack.raw_equal(key, first_key) {
            stack.set_top(key);
            continue;
        }
        if stack.pattern_at(key + 1).is_none() {
            if is_other_object(key + 1) {
                return Err("rule '(a table)' is not a pattern".into());
            }
            return Err(rule_error(stack, "rule '", key, "' is not a pattern"));
        }
        if !stack.reserve(20) {
            return Err("stack overflow (grammar has too many rules)".into());
        }
        place(count);
        stack.push_copy(key);
        count += 1;
    }
    if count as usize > MAX_RULES {
        return Err(MatchError::argument(index, "grammar has too many rules"));
    }

    // The values of all rules in one table, and the trees with their new keys.
    stack.new_table();
    let table = stack.top();
    let mut keys = Keys { count: 0, table };
    let mut trees = Vec::with_capacity(count as usize);
    for rule in (0..count).map(|rule| first_rule + 2 * rule) {
        let body = pattern(&stack, rule)?;
        let tree = encoded::decode(body.body, keys.count);
        trees.push(tree.ok_or_else(|| stack.no_pattern(rule))?);
        if body.keys > 0 {
            if keys.count + body.keys > MAX_KEYS {
                return Err(TOO_MANY_KEYS.into());
            }
            stack.push_environment(rule);
            copy_values(stack, table + 1, body.keys, table, keys.count);
            stack.set_top(table);
            keys.count += body.keys;
        }
    }

    let mut resolver = Resolver::new(trees.len(), |key: Key| {
        stack.raw_geti(table, key.0.into());
        stack.raw_get(positions);
        let rule = stack.number_at(table + 1) as usize;
        stack.set_top(table);
        rule.checked_sub(1)
    });
    let of_rule = |start, rule: u32, end| {
        let key = first_key + 2 * rule as i32;
        rule_error(stack, start, key, end)
    };
    let error = |error| match error {
        GrammarErr::Undefined(key) => {
            stack.raw_geti(table, key.0.into());
            rule_error(stack, "rule '", table + 1, "' undefined in given grammar")
        }
        GrammarErr::LeftRec(rule) => of_rule("rule '", rule, "' may be left recursive"),
        GrammarErr::TooManyLeftCalls => "too many left calls in grammar".into(),
        GrammarErr::EmptyLoop(rule) => of_rule("empty loop in rule '", rule, "'"),
        GrammarErr::Other(error) => tree_error(stack, index, error),
    };
    let mut rules = Vec::with_capacity(trees.len());
    for tree in &trees {
        let body = resolver.resolve(tree, 0).map_err(error)?;
        rules.push(Rule { body });
    }
    let mut called = resolver.called;
    // The initial rule keeps its name also when no rule calls it.
    if !std::mem::replace(&mut called[0], true) {
        keys.count += 1;
        stack.push_copy(first_key);
        stack.raw_seti(table, keys.count as i32);
    }
    let other = |other: LpErr| tree_error(stack, index, other);
    let nullable = tree::rules_nullable(&rules).map_err(other)?;
    let grammar = Grammar { rules, nullable };
    tree::check_left_recursion(&grammar, &called).map_err(error)?;
    tree::check_loops(&grammar, &called).map_err(error)?;
    let tree = Node::Grammar(Rc::new(grammar));
    let traits = Traits {
        nullable: tree::nullable(&tree, &[], 0).map_err(other)?,
        nofail: tree::nofail(&tree, 0),
    };
    create(stack, traits, keys, |out| encoded::encode(&tree, out))
}

fn locale<S: Stack>(stack: S) -> Outcome {
    match stack.type_at(1) {
        Type::None | Type::Nil => {
            stack.set_top(0);
            stack.new_table();
        }
        _ => stack.check_type(1, Type::Table),
    }
    stack.set_top(1);
    type Predicate = unsafe extern "C" fn(libc::c_int) -> libc::c_int;
    let classes: [(&CStr, Predicate); 11] = [
        (c"alnum", libc::isalnum),
        (c"alpha", libc::isalpha),
        (c"cntrl", libc::iscntrl),
        (c"digit", libc::isdigit),
        (c"graph", libc::isgraph),
        (c"lower", libc::islower),
        (c"print", libc::isprint),
        (c"punct", libc::ispunct),
        (c"space", libc::isspace),
        (c"upper", libc::isupper),
        (c"xdigit", libc::isxdigit),
    ];
    for (name, predicate) in classes {
        let mut set = CharSet::EMPTY;
        for byte in 0..=u8::MAX {
            // The C locale predicates accept each unsigned byte.
            if unsafe { predicate(i32::from(byte)) } != 0 {
                set.insert(byte);
            }
        }
        leaf(stack, Op::from_set(set))?;
        stack.set_field(1, name);
    }
    Ok(1)
}

/// Compiles the pattern at `index`.
fn compiled<S: Stack>(stack: S, index: i32, pattern: &Encoded) -> Result<Rc<Program>, MatchError> {
    let _scope = StackScope::enter();
    let top = stack.top();
    let tree = tree_of(stack, index, pattern)?;
    let mut program = compile::compile(&tree).map_err(|error| tree_error(stack, index, error))?;
    stack.push_environment(index);
    for cap in &program.caps {
        if let Cap::Str(key) = cap {
            let place = usize::from(key.0);
            if place >= program.texts.len() {
                program.texts.resize(place + 1, Box::default());
            }
            stack.raw_geti(top + 1, key.0.into());
            program.texts[place] = stack.bytes_at(top + 2).into();
            stack.set_top(top + 1);
        }
    }
    stack.set_top(top);
    let program = Rc::new(program);
    PROGRAMS.with(|programs| programs.borrow_mut().insert(pattern.id, program.clone()));
    Ok(program)
}

/// `lpeg.match(pattern, subject [, init [, ...]])` for the arguments in the
/// frame of `stack`. Returns the number of results on its top.
pub fn match_pattern<S: Stack>(stack: S) -> Outcome {
    let arguments = stack.top();
    let frame = Frame { arguments };
    if !stack.reserve(8) {
        return Err("stack overflow (too many captures)".into());
    }
    let pattern = operand(&stack, 1)?;
    let known = PROGRAMS.with(|programs| programs.borrow().get(&pattern.id).cloned());
    let program = match known {
        Some(program) => program,
        None => compiled(stack, 1, &pattern)?,
    };
    let init = stack.check_match_arguments(arguments);
    stack.push_environment(1);
    stack.set_top(frame.dynamic_base());
    let subject = stack.bytes_at(vm::SUBJECT);
    let len = subject.len();
    let start = if init > 0 {
        ((init - 1) as u64).min(len as u64) as usize
    } else {
        len.saturating_sub(init.unsigned_abs().min(len as u64 + 1) as usize)
    };
    let mut buffers = BUFFERS.take().unwrap_or_default();
    let input = MatchInput {
        stack,
        frame,
        bytes: subject,
        max_stack: MAX_STACK.get(),
    };
    let result = run(&program, &input, start, &mut buffers);
    buffers.reset();
    BUFFERS.set(Some(buffers));
    result
}

fn run<S: Stack>(
    program: &Program,
    input: &MatchInput<S>,
    start: usize,
    buffers: &mut vm::Buffers,
) -> Result<i32, MatchError> {
    let stack = input.stack;
    let Some(end) = vm::run(program, input, start, buffers)? else {
        stack.push_nil();
        return Ok(1);
    };
    if buffers.caps.is_empty() {
        stack.push_number((end + 1) as f64);
        return Ok(1);
    }
    let _scope = StackScope::enter();
    let base = stack.top();
    Eval {
        stack,
        frame: input.frame,
        caps: &buffers.caps,
        subject: input.bytes,
        prog: program,
        depth: 0,
        base,
        accumulated: false,
        end: 0,
    }
    .eval_range(0, buffers.caps.len())?;
    if stack.top() == base {
        stack.push_number((end + 1) as f64);
    }
    Ok(stack.top() - base)
}
