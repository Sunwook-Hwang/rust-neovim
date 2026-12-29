//! The functions behind the builtin functions, and the calls of them.
use super::userfunc::FuncCallError;
use super::*;
use crate::builtin_definitions::{COUNT, DEFINITIONS, Definition, find};
use crate::decoration::{ApiArray, ApiError};
use crate::event::unpacker::ApiReply;
use crate::value::shared::CallValues;
use crate::value::{EvalArgs, ValueMut};
use std::sync::OnceLock;

/// The function behind a builtin. It gets the arguments of the call, and as its result the Number 0.
#[derive(Clone, Copy)]
pub enum Body {
    /// Changes or takes its arguments.
    Takes(fn(&mut [Value], &mut Value)),
    Reads(fn(&[Value], &mut Value)),
    View(fn(EvalArgs<'_>, &mut ValueMut<'_>)),
    /// Has no use for arguments.
    Plain(fn(&mut Value)),
    /// Turns one Float into another.
    Math(fn(f64) -> f64),
    /// An API function whose reply owns or borrows its result.
    Api(ApiCall),
}

/// An API function as the RPC server calls it.
pub type ApiCall = fn(u64, &ApiArray, &mut crate::allocation::Arena, &mut ApiError) -> ApiReply;

/// The functions of `DEFINITIONS`, in its order. Many live in crates that this one does not depend
/// on, so the editor, which knows every crate, hands them over before it starts.
static BODIES: OnceLock<&'static [Body; COUNT]> = OnceLock::new();

pub fn set_builtin_bodies(bodies: &'static [Body; COUNT]) {
    BODIES.get_or_init(|| bodies);
}

/// The function behind the builtin at `place` of `DEFINITIONS`.
#[inline]
pub(super) fn body(place: usize) -> Body {
    BODIES.get().expect("main() sets the builtin functions")[place]
}

/// Runs a builtin with all of `args` but the last, which ends them for a C function. Every builtin call
/// comes through here: it is part of its three callers, and what needs a stack frame is in functions of
/// its own.
#[inline(always)]
pub(super) fn run(body: Body, args: &mut [Value], ret: &mut Value) {
    let count = args.len() - 1;
    // Some functions still hand their arguments on as a C array.
    args[count] = empty_value();
    match body {
        Body::Takes(body) => body(&mut args[..count], ret),
        Body::Reads(body) => body(&args[..count], ret),
        Body::View(body) => view(body, &args[..count], ret),
        Body::Plain(body) => body(ret),
        Body::Math(body) => math(body, &args[0], ret),
        Body::Api(call) => rpc_builtins::reovim_rpc_api(&mut args[..count], ret, call),
    }
}

#[inline(never)]
fn view(body: fn(EvalArgs<'_>, &mut ValueMut<'_>), args: &[Value], ret: &mut Value) {
    body(EvalArgs::new(args), &mut ValueMut::from_value(ret));
}

#[inline(never)]
fn math(body: fn(f64) -> f64, arg: &Value, ret: &mut Value) {
    let value = safe_tv::get_float_checked(arg).map_or(0.0, body);
    safe_tv::set_float(ret, value);
}

/// `Ok` when the builtin takes `count` arguments.
pub(super) fn check_count(definition: &Definition, count: usize) -> FuncCallError {
    if count < usize::from(definition.min) {
        FuncCallError::TooFewArgs
    } else if count > usize::from(definition.max) {
        FuncCallError::TooManyArgs
    } else {
        FuncCallError::Ok
    }
}

/// [`call_builtin`] for `crates/lua`, which lends texts to it.
pub fn call_function(name: &[u8], args: &mut [Value], ret: &mut Value) -> FuncCallError {
    crate::script::bridge_value::own_texts(args);
    call_builtin(name, args, ret)
}

/// Calls the builtin `name`, inside of a script (`own_work::Script`). The arguments are all of `args` but the last, which `run` needs.
pub(super) fn call_builtin(name: &[u8], args: &mut [Value], ret: &mut Value) -> FuncCallError {
    let Some(place) = find(name) else {
        return FuncCallError::Unknown;
    };
    let definition = &DEFINITIONS[place];
    let count = args.len() - 1;
    let outcome = check_count(definition, count);
    if outcome == FuncCallError::Ok {
        run(body(place), args, ret);
    }
    outcome
}

/// Calls the builtin `name` as a method of `base`, which is among the arguments until it is done, inside of a script (`own_work::Script`).
pub fn call_method(
    name: &[u8],
    args: &mut [Value],
    ret: &mut Value,
    base: &mut Value,
) -> FuncCallError {
    let Some(place) = find(name) else {
        return FuncCallError::Unknown;
    };
    let definition = &DEFINITIONS[place];
    if definition.base == 0 {
        return FuncCallError::CannotUseAsMethod;
    }
    let count = args.len() + 1;
    let outcome = check_count(definition, count);
    if outcome != FuncCallError::Ok {
        return outcome;
    }
    let index = match definition.base {
        u8::MAX => args.len(),
        base => usize::from(base) - 1,
    };
    let Some((before, after)) = args.split_at_mut_checked(index) else {
        return FuncCallError::TooFewArgs;
    };
    let mut argv = CallValues::new();
    let argv = argv.room_for(count);
    let mut swap = |argv: &mut [Value]| {
        argv[..index].swap_with_slice(before);
        core::mem::swap(&mut argv[index], base);
        argv[index + 1..count].swap_with_slice(after);
    };
    swap(argv);
    run(body(place), &mut argv[..=count], ret);
    swap(argv);
    FuncCallError::Ok
}
