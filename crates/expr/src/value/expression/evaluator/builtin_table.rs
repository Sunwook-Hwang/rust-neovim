//! The functions behind the builtin functions, and the calls of them.
use super::*;
use crate::builtin_definitions::COUNT;
use crate::decoration::{ApiArray, ApiError, ApiObject};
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
    Api(ApiMethod),
    /// Still takes C pointers.
    Raw(RawBody),
}

/// A builtin that takes the arguments up to the first `UNKNOWN` one.
pub type RawBody =
    unsafe extern "C" fn(*mut Value, *mut Value, crate::value::abi_types::EvalFuncData);

/// An API function as the RPC server calls it.
#[derive(Clone, Copy)]
pub struct ApiMethod {
    pub call: unsafe extern "C" fn(
        u64,
        ApiArray,
        *mut crate::allocation::Arena,
        *mut ApiError,
    ) -> ApiObject,
    /// Whether the caller frees the result.
    pub return_allocated: bool,
}

/// The functions of `DEFINITIONS`, in its order. Many live in crates that this one does not depend
/// on, so the editor, which knows every crate, hands them over before it starts.
static BODIES: OnceLock<&'static [Body; COUNT]> = OnceLock::new();

pub fn set_builtin_bodies(bodies: &'static [Body; COUNT]) {
    BODIES.get_or_init(|| bodies);
}
