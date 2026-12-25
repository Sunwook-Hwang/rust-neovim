//! The Lua stack as the matcher needs it.
//!
//! The library only names the operations; the crate that owns the Lua state
//! implements them, so no pointer to the state is used here. Captured values
//! live in the match function's own frame, like the original's: LuaJIT's
//! limit for one C function is the only limit on their number.

use std::borrow::Cow;

/// A Lua C function's stack frame. Indexes are absolute (from 1).
pub trait Stack: Copy {
    fn top(self) -> i32;
    fn set_top(self, index: i32);
    /// Makes room for `extra` more values; false when the frame is full.
    fn reserve(self, extra: i32) -> bool;
    fn type_at(self, index: i32) -> Type;
    fn bool_at(self, index: i32) -> bool;
    fn number_at(self, index: i32) -> f64;
    /// The bytes of a string; a number is converted in place.
    fn bytes_at(&self, index: i32) -> &[u8];
    fn push_nil(self);
    fn push_bool(self, value: bool);
    fn push_number(self, value: f64);
    fn push_bytes(self, value: &[u8]);
    fn push_copy(self, index: i32);
    /// Moves the top value down to `index`.
    fn insert(self, index: i32);
    /// Pops the top value into `index`.
    fn replace(self, index: i32);
    fn raw_equal(self, left: i32, right: i32) -> bool;
    fn has_metatable(self, index: i32) -> bool;
    fn new_table(self);
    /// Replaces the key on the top by its raw value in the table at `table`.
    fn raw_get(self, table: i32);
    fn raw_geti(self, table: i32, key: i32);
    /// Pushes the raw value stored under a light userdata key.
    fn raw_get_address(self, table: i32, address: usize);
    /// Pops a value and stores it under `key`.
    fn raw_seti(self, table: i32, key: i32);
    /// Pops a value and its key and stores them.
    fn raw_set(self, table: i32);
    /// Calls the function below `arguments` values, keeping every result.
    /// On false the error value is the only result.
    fn call(self, arguments: i32) -> bool;
    /// Checks the subject and the initial position among the first `count`
    /// values and returns the position. May raise a Lua error.
    fn check_match_arguments(self, count: i32) -> i64;
    /// Pushes the environment of a pattern; false (nothing pushed) for any
    /// other value.
    fn push_pattern_environment(self, index: i32) -> bool;
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Type {
    None,
    Nil,
    Boolean,
    Number,
    String,
    Table,
    Function,
    Thread,
    Userdata,
    Cdata,
}

impl Type {
    /// `luaL_typename`.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Type::None => "no value",
            Type::Nil => "nil",
            Type::Boolean => "boolean",
            Type::Number => "number",
            Type::String => "string",
            Type::Table => "table",
            Type::Function => "function",
            Type::Thread => "thread",
            Type::Userdata => "userdata",
            Type::Cdata => "cdata",
        }
    }
}

/// Why a match stopped with an error. One word, so that a result with a
/// number in it stays in registers.
pub enum MatchError {
    /// A `luaL_error` message (the position of the caller is added).
    Message(Box<Cow<'static, str>>),
    /// The error value of a Lua function, on top of the stack.
    Raised,
}

impl From<String> for MatchError {
    fn from(message: String) -> Self {
        MatchError::Message(Box::new(message.into()))
    }
}

impl From<&'static str> for MatchError {
    fn from(message: &'static str) -> Self {
        MatchError::Message(Box::new(message.into()))
    }
}
