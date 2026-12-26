//! References to Lua functions, and calls of Lua code with API values.
use super::{ApiOwned, OwnedObject};
use crate::allocation::Arena;
use crate::script::api_object::{ApiError, ApiObject};
use crate::upcalls::{reovim_lua_call_ref, reovim_lua_exec};
use crate::value::abi_types::ScriptContext;
use core::ffi::CStr;
use core::mem;

/// No function (`LUA_NOREF` of lauxlib.h).
pub const LUA_NOREF: i32 = -2;

/// What is kept of the values that Lua returns (`LuaRetMode`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keep {
    /// The first value.
    First,
    /// Whether the first value is true; nil stays nil.
    Truth,
    /// The first value as a new reference.
    Reference,
    /// All values, as an array.
    All,
}

/// A user command whose function is a Lua one.
pub struct LuaCommand<'a> {
    pub reference: i32,
    pub name: &'a CStr,
    /// The `EX_` flags that it was made with.
    pub flags: u32,
    /// The count when none is given.
    pub default: i64,
}

/// Makes `script` the running one again when it goes.
pub struct RestoredScript(ScriptContext);

impl RestoredScript {
    pub const fn of(script: ScriptContext) -> Self {
        Self(script)
    }
}

impl Drop for RestoredScript {
    fn drop(&mut self) {
        let slot = &reovim_base::globals_retired::current_sctx;
        slot.set_int(0, self.0.id);
        slot.set_int(4, self.0.sequence);
        slot.set_int(8, self.0.line);
        slot.set_long(16, self.0.channel as i64);
    }
}

/// How a Lua function or chunk is called.
pub struct Call<'a> {
    /// The first argument of a function, or the name of a chunk.
    pub name: Option<&'a CStr>,
    pub args: &'a [ApiObject],
    pub keep: Keep,
    /// The function runs as in a luv callback: most of the API is closed to it.
    pub fast: bool,
}

impl<'a> Call<'a> {
    pub const fn new(args: &'a [ApiObject], keep: Keep) -> Self {
        Self {
            name: None,
            args,
            keep,
            fast: false,
        }
    }

    pub const fn named(name: &'a CStr, args: &'a [ApiObject], keep: Keep) -> Self {
        Self {
            name: Some(name),
            args,
            keep,
            fast: false,
        }
    }

    /// Calls the function `reference`; the result belongs to the caller. An error that has no
    /// `error` to go to is shown.
    pub fn function(&self, reference: i32, error: Option<&mut ApiError>) -> OwnedObject {
        ApiOwned(reovim_lua_call_ref(reference, self, None, error))
    }

    /// Calls the function `reference`; the result is in `arena`, or on the heap without one.
    pub fn function_in(
        &self,
        reference: i32,
        arena: Option<&mut Arena>,
        error: &mut ApiError,
    ) -> ApiObject {
        reovim_lua_call_ref(reference, self, arena, Some(error))
    }

    /// Calls the function `reference` and tells whether it returned true.
    pub fn is_true(&self, reference: i32, error: Option<&mut ApiError>) -> bool {
        self.function(reference, error).is_true()
    }

    /// Runs the text `code`; the result belongs to the caller.
    pub fn chunk(&self, code: &[u8], error: &mut ApiError) -> OwnedObject {
        ApiOwned(reovim_lua_exec(code, self, None, error))
    }

    /// Runs the text `code`; the result is in `arena`, or on the heap without one.
    pub fn chunk_in(
        &self,
        code: &[u8],
        arena: Option<&mut Arena>,
        error: &mut ApiError,
    ) -> ApiObject {
        reovim_lua_exec(code, self, arena, error)
    }
}

/// A Lua function that the editor keeps, released when dropped.
///
/// Lua holds the function itself while it runs: a callback that drops its own reference runs to its
/// end.
#[derive(Debug, PartialEq, Eq)]
pub struct LuaCallback(i32);

impl LuaCallback {
    /// Takes the reference out of `slot`, if there is one.
    pub fn take(slot: &mut i32) -> Option<Self> {
        Self::owned(mem::replace(slot, LUA_NOREF))
    }

    /// The owner of `reference`, which nobody else releases.
    pub fn owned(reference: i32) -> Option<Self> {
        (reference != LUA_NOREF).then_some(Self(reference))
    }

    /// Another reference to the function of `reference`.
    pub fn copy_of(reference: i32) -> Self {
        Self(crate::upcalls::reovim_lua_copy_ref(reference))
    }

    pub const fn reference(&self) -> i32 {
        self.0
    }

    /// Gives the reference to the caller, who releases it.
    pub fn into_reference(self) -> i32 {
        mem::ManuallyDrop::new(self).0
    }
}

impl Clone for LuaCallback {
    fn clone(&self) -> Self {
        Self::copy_of(self.0)
    }
}

impl Drop for LuaCallback {
    fn drop(&mut self) {
        crate::upcalls::reovim_lua_free_ref(self.0);
    }
}
