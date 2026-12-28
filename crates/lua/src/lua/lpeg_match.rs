//! `vim.lpeg` on the editor's Lua stack.

use reovim_lpeg::{Helper, MatchError, Stack, Type};

use std::ffi::{CStr, CString};

use super::stack::LuaStack;

const GLOBALS: i32 = -10002;
/// The first upvalue of every function: the metatable of patterns.
const METATABLE: i32 = -10003;
/// Upvalue of the functions but `match`: the place in [`reovim_lpeg::FUNCTIONS`].
const FUNCTION: i32 = -10004;
/// Upvalues of `match`: the Lua functions that it calls.
const EQUAL: i32 = -10004;
const INDEX: i32 = -10005;
/// The name of the metatable, which is the type in error messages.
const PATTERN: &CStr = c"lpeg-pattern";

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
    fn pattern_at(&self, index: i32) -> Option<&[u8]> {
        if self.type_at(index) != 7 || !self.get_metatable(index) {
            return None;
        }
        let is_pattern = self.raw_equal(-1, METATABLE);
        self.pop(1);
        if is_pattern {
            self.userdata_bytes(index)
        } else {
            None
        }
    }
    fn push_pattern(self, bytes: &[u8]) {
        self.push_userdata_bytes(bytes);
        self.push_value(METATABLE);
        self.set_metatable(-2);
    }
    fn push_environment(self, index: i32) {
        self.get_fenv(index);
    }
    fn set_environment(self, index: i32) {
        self.pop_fenv(index);
    }
    fn new_array(self, values: u32) {
        self.create_table(values as i32, 0);
    }
    fn get(self, table: i32) {
        self.get_table(table);
    }
    fn set_field(self, table: i32, name: &CStr) {
        self.set_field(table, name);
    }
    fn next(self, table: i32) -> bool {
        self.next(table)
    }
    fn check_integer(self, index: i32) -> i64 {
        self.check_integer(index) as i64
    }
    fn check_bytes(&self, index: i32) -> &[u8] {
        self.check_lstring(index)
    }
    fn check_type(self, index: i32, expected: Type) {
        self.check_type(index, if expected == Type::Table { 5 } else { 6 });
    }
    fn no_pattern(self, index: i32) -> MatchError {
        self.check_udata(index, PATTERN);
        "malformed pattern".into()
    }
    fn push_helper(self, helper: Helper) {
        self.push_value(match helper {
            Helper::Equal => EQUAL,
            Helper::Index => INDEX,
        });
    }
}

/// Pushes the library table and enters it as the global `lpeg`.
pub(super) fn open(lua: LuaStack) {
    if let Some(floor) = reovim_base::main_stack::floor() {
        reovim_lpeg::set_stack_floor(floor);
    }
    let library = lua.get_top() + 1;
    let metatable = library + 1;
    lua.create_table(0, 24);
    lua.new_metatable(PATTERN);
    for (place, (name, _)) in reovim_lpeg::FUNCTIONS.iter().enumerate() {
        lua.push_value(metatable);
        lua.push_integer(place as isize);
        lua.push_cclosure(function, 2);
        let in_metatable = name.to_bytes().starts_with(b"__");
        lua.set_field(if in_metatable { metatable } else { library }, name);
    }
    lua.push_value(metatable);
    for helper in [
        &b"local a, b = ... return a == b"[..],
        b"local t, k = ... return t[k]",
    ] {
        lua.load_buffer(helper, c"=lpeg");
    }
    lua.push_cclosure(lpeg_match, 3);
    lua.set_field(library, c"match");
    lua.push_bytes(b"LPeg 1.1.0");
    lua.set_field(library, c"version");
    lua.push_value(library);
    lua.set_field(metatable, c"__index");
    lua.set_top(library);
    lua.push_value(library);
    lua.set_field(GLOBALS, c"lpeg");
}

extern "C-unwind" fn function(lua: LuaStack) -> i32 {
    let place = lua.to_integer(FUNCTION) as usize;
    let Some((_, function)) = reovim_lpeg::FUNCTIONS.get(place) else {
        return 0;
    };
    finish(lua, reovim_lpeg::call(*function, lua))
}

extern "C-unwind" fn lpeg_match(lua: LuaStack) -> i32 {
    finish(lua, reovim_lpeg::match_pattern(lua))
}

#[inline(always)]
fn finish(lua: LuaStack, outcome: Result<i32, MatchError>) -> i32 {
    match outcome {
        Ok(results) => return results,
        Err(MatchError::Raised) => {}
        Err(MatchError::Message(message)) if message.argument != 0 => {
            let argument = message.argument;
            let text = CString::new(message.text.into_owned()).unwrap_or_default();
            return lua.arg_error(argument, &text);
        }
        Err(MatchError::Message(message)) => {
            // The frame may be full.
            lua.set_top(0);
            lua.push_where(1);
            lua.push_bytes(&message.text);
            drop(message);
            lua.concat(2);
        }
    }
    lua.rethrow_error()
}
