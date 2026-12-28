//! `lpeg.match` on the editor's Lua stack.

use reovim_lpeg::{MatchError, Stack, Type};

use super::stack::LuaStack;

const REGISTRY: i32 = -10000;
/// Upvalues of `match`: the function that makes the first argument a pattern
/// ready to match, and the metatable of patterns.
const PREPARE: i32 = -10003;
const METATABLE: i32 = -10004;

impl Stack for LuaStack<'_> {
    fn top(self) -> i32 {
        self.get_top()
    }
    fn set_top(self, index: i32) {
        self.set_top(index);
    }
    fn reserve(self, extra: i32) -> bool {
        self.check_stack(extra)
    }
    fn type_at(self, index: i32) -> Type {
        match self.type_at(index) {
            0 => Type::Nil,
            1 => Type::Boolean,
            3 => Type::Number,
            4 => Type::String,
            5 => Type::Table,
            6 => Type::Function,
            2 | 7 => Type::Userdata,
            8 => Type::Thread,
            10 => Type::Cdata,
            _ => Type::None,
        }
    }
    fn bool_at(self, index: i32) -> bool {
        self.to_bool(index)
    }
    fn number_at(self, index: i32) -> f64 {
        self.to_number(index)
    }
    fn bytes_at(&self, index: i32) -> &[u8] {
        self.bytes_at(index)
    }
    fn push_nil(self) {
        self.push_nil();
    }
    fn push_bool(self, value: bool) {
        self.push_bool(value);
    }
    fn push_number(self, value: f64) {
        self.push_number(value);
    }
    fn push_bytes(self, value: &[u8]) {
        self.push_bytes(value);
    }
    fn push_copy(self, index: i32) {
        self.push_value(index);
    }
    fn insert(self, index: i32) {
        self.insert(index);
    }
    fn replace(self, index: i32) {
        self.replace(index);
    }
    fn raw_equal(self, left: i32, right: i32) -> bool {
        self.raw_equal(left, right)
    }
    fn has_metatable(self, index: i32) -> bool {
        let found = self.get_metatable(index);
        if found {
            self.pop(1);
        }
        found
    }
    fn new_table(self) {
        self.create_table(0, 0);
    }
    fn raw_get(self, table: i32) {
        self.raw_get(table);
    }
    fn raw_geti(self, table: i32, key: i32) {
        self.raw_geti(table, key);
    }
    fn raw_get_address(self, table: i32, address: usize) {
        self.push_lightuserdata(core::ptr::without_provenance_mut(address));
        self.raw_get(table);
    }
    fn raw_seti(self, table: i32, key: i32) {
        self.raw_seti(table, key);
    }
    fn raw_set(self, table: i32) {
        self.raw_set(table);
    }
    fn call(self, arguments: i32) -> bool {
        self.pcall(arguments, -1, 0) == 0
    }
    fn check_match_arguments(self, count: i32) -> i64 {
        if count < 2 {
            self.set_top(count);
        }
        self.check_lstring(2);
        if count < 3 || self.type_at(3) == 0 {
            1
        } else {
            self.check_integer(3) as i64
        }
    }
    fn push_pattern_environment(self, index: i32) -> bool {
        if self.type_at(index) != 7 || !self.get_metatable(index) {
            return false;
        }
        let is_pattern = self.raw_equal(-1, METATABLE);
        self.pop(1);
        if is_pattern {
            self.get_fenv(index);
        }
        is_pattern
    }
}

/// Replaces the function `prepare` in the library table on the top of the
/// stack, under the name `match`, by the match function that uses it.
pub(super) fn install(lua: LuaStack) {
    lua.get_field(-1, c"match");
    lua.get_field(REGISTRY, c"lpeg-pattern");
    lua.push_cclosure(lpeg_match, 2);
    lua.set_field(-2, c"match");
}

extern "C-unwind" fn lpeg_match(lua: LuaStack) -> i32 {
    let mut outcome = reovim_lpeg::match_pattern(lua);
    if matches!(outcome, Ok(None)) {
        prepare(lua);
        outcome = reovim_lpeg::match_pattern(lua);
    }
    match outcome {
        Ok(Some(results)) => return results,
        Ok(None) => lua.raise_error("the pattern has no program"),
        Err(MatchError::Raised) => {}
        Err(MatchError::Message(message)) => {
            // The frame may be full.
            lua.set_top(0);
            lua.push_where(1);
            lua.push_bytes(message.as_bytes());
            drop(message);
            lua.concat(2);
        }
    }
    lua.rethrow_error()
}

/// Replaces the first argument by a pattern that has its program.
fn prepare(lua: LuaStack) {
    if lua.get_top() == 0 {
        lua.arg_error(1, c"lpeg-pattern expected, got no value");
    }
    let arguments = lua.get_top();
    lua.push_value(PREPARE);
    lua.push_value(1);
    lua.call(1, -1);
    if lua.type_at(arguments + 1) == 1 {
        let kind = lua.to_integer(arguments + 3);
        lua.set_top(arguments + 2);
        if kind < 0 {
            let message = std::ffi::CString::new(lua.bytes_at(-1)).unwrap_or_default();
            lua.arg_error(1, &message);
        }
        if kind > 0 {
            lua.push_where(1);
            lua.insert(-2);
            lua.concat(2);
        }
        lua.rethrow_error();
    }
    lua.replace(1);
}
