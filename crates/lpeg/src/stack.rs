//! The Lua stack as the matcher needs it.
//!
//! The library only names the operations; the crate that owns the Lua state
//! implements them, so no pointer to the state is used here. Captured values
//! live in the match function's own frame, like the original's: LuaJIT's
//! limit for one C function is the only limit on their number.

use std::borrow::Cow;
use std::ffi::CStr;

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
    /// Pops a value and stores it under `key`.
    fn raw_seti(self, table: i32, key: i32);
    /// Pops a value and its key and stores them.
    fn raw_set(self, table: i32);
    /// Calls the function below `arguments` values, keeping every result. Its error goes on to who
    /// called the library, through the frames here: nothing in them has to be done behind the call
    /// but to give back what they own. A message handler and a traceback see the whole stack so.
    fn call(self, arguments: i32);
    /// Whether the values are equal, with their metamethod. May raise a Lua error.
    fn equal(self, left: i32, right: i32) -> bool;
    /// Checks the subject and the initial position among the first `count`
    /// values and returns the position. May raise a Lua error.
    fn check_match_arguments(self, count: i32) -> i64;
    /// The bytes of the pattern at `index`; `None` for any other value.
    fn pattern_at(&self, index: i32) -> Option<&[u8]>;
    /// Pushes a userdata with these bytes and the metatable of patterns.
    fn push_pattern(self, bytes: &[u8]);
    /// Pushes the environment of the userdata at `index`.
    fn push_environment(self, index: i32);
    /// Pops a table and makes it the environment of the userdata at `index`.
    fn set_environment(self, index: i32);
    /// Pushes a table with room for `values` in its array part.
    fn new_array(self, values: u32);
    /// Replaces the key on the top by its value in the table at `table`, with
    /// its metamethods. May raise a Lua error.
    fn get(self, table: i32);
    /// Pops a value and stores it under `name`, with the metamethods of the
    /// table. May raise a Lua error.
    fn set_field(self, table: i32, name: &CStr);
    /// Replaces the key on the top by the next key of the table and its value;
    /// false (and nothing pushed) at the end.
    fn next(self, table: i32) -> bool;
    /// `luaL_checkinteger`.
    fn check_integer(self, index: i32) -> i64;
    /// `luaL_checklstring`.
    fn check_bytes(&self, index: i32) -> &[u8];
    /// `luaL_checktype`, for a table or a function.
    fn check_type(self, index: i32, expected: Type);
    /// Raises the Lua error for a value at `index` that is no pattern.
    fn no_pattern(self, index: i32) -> MatchError;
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

/// Why a function of the library stopped with an error. One word, so that a
/// result with a number in it stays in registers.
pub enum MatchError {
    Message(Box<Message>),
    /// The error value is on top of the stack.
    Raised,
}

pub struct Message {
    /// The argument that is wrong (`luaL_argerror`); 0 for a `luaL_error`
    /// message, to which the position of the caller is added.
    pub argument: i32,
    pub text: Cow<'static, [u8]>,
}

impl MatchError {
    pub(crate) fn argument(argument: i32, text: &'static str) -> Self {
        let text = text.as_bytes().into();
        MatchError::Message(Box::new(Message { argument, text }))
    }
}

impl From<Vec<u8>> for MatchError {
    fn from(text: Vec<u8>) -> Self {
        let text = text.into();
        MatchError::Message(Box::new(Message { argument: 0, text }))
    }
}

impl From<String> for MatchError {
    fn from(text: String) -> Self {
        text.into_bytes().into()
    }
}

impl From<&'static str> for MatchError {
    fn from(text: &'static str) -> Self {
        MatchError::argument(0, text)
    }
}
